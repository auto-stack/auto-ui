//! 2D Skeletal animation, Forward Kinematics, 2-bone analytic IK, FABRIK chain IK,
//! and CPU linear-blend vertex skinning (`W2D-9`).

use serde::{Deserialize, Serialize};

/// Single 2D bone inside a hierarchical [`Skeleton2d`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bone2d {
    pub name: String,
    #[serde(default)]
    pub parent: Option<usize>,
    #[serde(default)]
    pub local_pos: [f32; 2],
    #[serde(default)]
    pub local_angle_rad: f32,
    #[serde(default = "default_len")]
    pub length: f32,
    #[serde(default)]
    pub rest_pos: [f32; 2],
    #[serde(default)]
    pub rest_angle_rad: f32,
}

fn default_len() -> f32 {
    1.0
}

/// World-space computed pose for one bone (`origin -> tip`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoneWorldPose {
    pub origin: [f32; 2],
    pub tip: [f32; 2],
    pub world_angle_rad: f32,
}

/// Hierarchical 2D skeleton supporting forward kinematics & IK helpers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skeleton2d {
    pub id: String,
    #[serde(default)]
    pub root_pos: [f32; 2],
    pub bones: Vec<Bone2d>,
}

impl Skeleton2d {
    /// Evaluates hierarchical FK transforms assuming `parent < i` (topological order)
    /// or falling back safely if parents appear out of order.
    pub fn world_poses(&self) -> Vec<BoneWorldPose> {
        let n = self.bones.len();
        let mut poses = vec![
            BoneWorldPose {
                origin: self.root_pos,
                tip: self.root_pos,
                world_angle_rad: 0.0,
            };
            n
        ];
        let mut resolved = vec![false; n];
        for _pass in 0..=n {
            let mut progress = false;
            for i in 0..n {
                if resolved[i] {
                    continue;
                }
                let b = &self.bones[i];
                let (p_origin, p_angle) = match b.parent {
                    None => (self.root_pos, 0.0),
                    Some(pi) if pi < n && resolved[pi] => {
                        // Child anchored at parent origin + rotated local_pos (default tip or offset)
                        let pp = poses[pi];
                        let (s, c) = pp.world_angle_rad.sin_cos();
                        let ox = pp.origin[0] + b.local_pos[0] * c - b.local_pos[1] * s;
                        let oy = pp.origin[1] + b.local_pos[0] * s + b.local_pos[1] * c;
                        ([ox, oy], pp.world_angle_rad)
                    }
                    Some(pi) if pi < n => continue,
                    Some(_) => (self.root_pos, 0.0),
                };
                let (ps, pc) = p_angle.sin_cos();
                let origin = if b.parent.is_none() {
                    [
                        p_origin[0] + b.local_pos[0] * pc - b.local_pos[1] * ps,
                        p_origin[1] + b.local_pos[0] * ps + b.local_pos[1] * pc,
                    ]
                } else {
                    p_origin
                };
                let world_angle = p_angle + b.local_angle_rad;
                let (ws, wc) = world_angle.sin_cos();
                let tip = [origin[0] + b.length * wc, origin[1] + b.length * ws];
                poses[i] = BoneWorldPose {
                    origin,
                    tip,
                    world_angle_rad: world_angle,
                };
                resolved[i] = true;
                progress = true;
            }
            if !progress {
                break;
            }
        }
        poses
    }

    pub fn end_effector(&self, bone_idx: usize) -> Option<[f32; 2]> {
        self.world_poses().get(bone_idx).map(|p| p.tip)
    }
}

/// Closed-form analytic 2-bone IK solver (`law of cosines`).
pub struct TwoBoneIk2d;

impl TwoBoneIk2d {
    /// Solves world angle `theta1` and relative bend angle `theta2` for a 2-link arm rooted at `root`.
    /// `bend_sign` should be `+1.0` or `-1.0` to choose elbow orientation.
    pub fn solve(
        root: [f32; 2],
        len1: f32,
        len2: f32,
        target: [f32; 2],
        bend_sign: f32,
    ) -> (f32, f32) {
        let l1 = len1.max(1e-4);
        let l2 = len2.max(1e-4);
        let dx = target[0] - root[0];
        let dy = target[1] - root[1];
        let min_d = (l1 - l2).abs() + 1e-4;
        let max_d = (l1 + l2 - 1e-4).max(min_d);
        let d = dx.hypot(dy).clamp(min_d, max_d);

        let base_angle = dy.atan2(dx);
        let cos_alpha = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
        let alpha = cos_alpha.acos();
        let cos_beta = ((l1 * l1 + l2 * l2 - d * d) / (2.0 * l1 * l2)).clamp(-1.0, 1.0);
        let interior_beta = cos_beta.acos();

        let sign = if bend_sign >= 0.0 { 1.0 } else { -1.0 };
        let theta1 = base_angle - sign * alpha;
        let theta2 = sign * (std::f32::consts::PI - interior_beta);
        (theta1, theta2)
    }

    /// Applies analytic 2-bone IK directly onto `(upper_idx, lower_idx)` inside `skel`.
    pub fn apply_to_skeleton(
        skel: &mut Skeleton2d,
        upper_idx: usize,
        lower_idx: usize,
        target: [f32; 2],
        bend_sign: f32,
    ) {
        let poses = skel.world_poses();
        let (Some(up_pose), Some(up_bone), Some(lo_bone)) = (
            poses.get(upper_idx).copied(),
            skel.bones.get(upper_idx).cloned(),
            skel.bones.get(lower_idx).cloned(),
        ) else {
            return;
        };
        let parent_world_angle = up_pose.world_angle_rad - up_bone.local_angle_rad;
        let (w1, rel2) = Self::solve(up_pose.origin, up_bone.length, lo_bone.length, target, bend_sign);
        skel.bones[upper_idx].local_angle_rad = w1 - parent_world_angle;
        skel.bones[lower_idx].local_angle_rad = rel2;
    }
}

/// Multi-bone FABRIK (Forward And Backward Reaching Inverse Kinematics) solver.
pub struct FabrikIk2d;

impl FabrikIk2d {
    /// Iteratively moves chain joints (`points.len() >= 2`) toward `target`, preserving segment lengths.
    /// Returns final distance from end effector to `target`.
    pub fn solve(points: &mut [[f32; 2]], target: [f32; 2], tolerance: f32, max_iters: usize) -> f32 {
        if points.len() < 2 {
            return 0.0;
        }
        let n = points.len();
        let root = points[0];
        let mut lengths = Vec::with_capacity(n - 1);
        for i in 0..n - 1 {
            lengths.push((points[i + 1][0] - points[i][0]).hypot(points[i + 1][1] - points[i][1]).max(1e-4));
        }

        for _ in 0..max_iters.max(1) {
            let err = (points[n - 1][0] - target[0]).hypot(points[n - 1][1] - target[1]);
            if err <= tolerance {
                return err;
            }
            // Forward pass (tip -> root)
            points[n - 1] = target;
            for i in (0..n - 1).rev() {
                let dx = points[i][0] - points[i + 1][0];
                let dy = points[i][1] - points[i + 1][1];
                let d = dx.hypot(dy).max(1e-6);
                let s = lengths[i] / d;
                points[i] = [points[i + 1][0] + dx * s, points[i + 1][1] + dy * s];
            }
            // Backward pass (root -> tip)
            points[0] = root;
            for i in 0..n - 1 {
                let dx = points[i + 1][0] - points[i][0];
                let dy = points[i + 1][1] - points[i][1];
                let d = dx.hypot(dy).max(1e-6);
                let s = lengths[i] / d;
                points[i + 1] = [points[i][0] + dx * s, points[i][1] + dy * s];
            }
        }
        (points[n - 1][0] - target[0]).hypot(points[n - 1][1] - target[1])
    }

    /// Runs FABRIK across an ordered chain of bone indices and updates `local_angle_rad`.
    pub fn apply_to_chain(
        skel: &mut Skeleton2d,
        chain_indices: &[usize],
        target: [f32; 2],
        max_iters: usize,
    ) -> f32 {
        if chain_indices.is_empty() {
            return 0.0;
        }
        let poses = skel.world_poses();
        let mut pts = Vec::with_capacity(chain_indices.len() + 1);
        for &idx in chain_indices {
            if let Some(p) = poses.get(idx) {
                pts.push(p.origin);
            } else {
                return 0.0;
            }
        }
        pts.push(poses[*chain_indices.last().unwrap()].tip);
        let err = Self::solve(&mut pts, target, 1e-3, max_iters);

        let first = chain_indices[0];
        let mut prev_world_angle = poses[first].world_angle_rad - skel.bones[first].local_angle_rad;
        for (k, &idx) in chain_indices.iter().enumerate() {
            let world_angle = (pts[k + 1][1] - pts[k][1]).atan2(pts[k + 1][0] - pts[k][0]);
            skel.bones[idx].local_angle_rad = world_angle - prev_world_angle;
            prev_world_angle = world_angle;
        }
        err
    }
}

/// Vertex bound to at most 2 skeleton bones for linear-blend 2D skinning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkinVertex2d {
    pub rest_pos: [f32; 2],
    pub bone_indices: [usize; 2],
    pub weights: [f32; 2],
}

/// CPU linear-blend skinning deformer against rest-pose bone transforms.
#[derive(Clone, Debug)]
pub struct SkeletonMeshDeformer2d {
    pub vertices: Vec<SkinVertex2d>,
    pub bind_poses: Vec<BoneWorldPose>,
}

impl SkeletonMeshDeformer2d {
    pub fn deform(&self, current_poses: &[BoneWorldPose]) -> Vec<[f32; 2]> {
        self.vertices
            .iter()
            .map(|v| {
                let mut acc = [0.0f32; 2];
                for lane in 0..2 {
                    let w = v.weights[lane];
                    if w <= 1e-6 {
                        continue;
                    }
                    let bi = v.bone_indices[lane];
                    let (Some(bind), Some(cur)) = (self.bind_poses.get(bi), current_poses.get(bi))
                    else {
                        acc[0] += v.rest_pos[0] * w;
                        acc[1] += v.rest_pos[1] * w;
                        continue;
                    };
                    // Rigid 2D delta from bind bone space -> current bone world space
                    let rx = v.rest_pos[0] - bind.origin[0];
                    let ry = v.rest_pos[1] - bind.origin[1];
                    let (bs, bc) = bind.world_angle_rad.sin_cos();
                    let local_x = rx * bc + ry * bs;
                    let local_y = -rx * bs + ry * bc;
                    let (cs, cc) = cur.world_angle_rad.sin_cos();
                    let wx = cur.origin[0] + local_x * cc - local_y * cs;
                    let wy = cur.origin[1] + local_x * cs + local_y * cc;
                    acc[0] += wx * w;
                    acc[1] += wy * w;
                }
                acc
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_two_bone_arm() -> Skeleton2d {
        Skeleton2d {
            id: "arm".into(),
            root_pos: [1.0, 2.0],
            bones: vec![
                Bone2d {
                    name: "upper".into(),
                    parent: None,
                    local_pos: [0.0, 0.0],
                    local_angle_rad: 0.0,
                    length: 1.5,
                    rest_pos: [0.0, 0.0],
                    rest_angle_rad: 0.0,
                },
                Bone2d {
                    name: "lower".into(),
                    parent: Some(0),
                    local_pos: [1.5, 0.0],
                    local_angle_rad: 0.0,
                    length: 1.2,
                    rest_pos: [1.5, 0.0],
                    rest_angle_rad: 0.0,
                },
            ],
        }
    }

    #[test]
    fn fk_evaluates_hierarchical_tips_cleanly() {
        let mut skel = sample_two_bone_arm();
        skel.bones[0].local_angle_rad = std::f32::consts::FRAC_PI_2;
        let tip = skel.end_effector(1).unwrap();
        assert!((tip[0] - 1.0).abs() < 1e-4);
        assert!((tip[1] - 4.7).abs() < 1e-4);
    }

    #[test]
    fn two_bone_ik_reaches_target_with_both_bend_signs() {
        let mut skel_pos = sample_two_bone_arm();
        let target = [2.6, 3.1];
        TwoBoneIk2d::apply_to_skeleton(&mut skel_pos, 0, 1, target, 1.0);
        let tip_pos = skel_pos.end_effector(1).unwrap();
        assert!(
            (tip_pos[0] - target[0]).hypot(tip_pos[1] - target[1]) < 1e-3,
            "tip={tip_pos:?}"
        );

        let mut skel_neg = sample_two_bone_arm();
        TwoBoneIk2d::apply_to_skeleton(&mut skel_neg, 0, 1, target, -1.0);
        let tip_neg = skel_neg.end_effector(1).unwrap();
        assert!((tip_neg[0] - target[0]).hypot(tip_neg[1] - target[1]) < 1e-3);
        assert!(
            (skel_pos.bones[1].local_angle_rad + skel_neg.bones[1].local_angle_rad).abs() < 1e-3
        );
    }

    #[test]
    fn fabrik_chain_and_mesh_deformer_preserve_lengths_and_skin_vertices() {
        let mut pts = vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [3.0, 0.0]];
        let err = FabrikIk2d::solve(&mut pts, [1.8, 1.6], 1e-3, 32);
        assert!(err < 2e-3, "fabrik err={err}");
        for i in 0..3 {
            let len = (pts[i + 1][0] - pts[i][0]).hypot(pts[i + 1][1] - pts[i][1]);
            assert!((len - 1.0).abs() < 1e-3);
        }

        let mut skel = sample_two_bone_arm();
        let bind_poses = skel.world_poses();
        let deformer = SkeletonMeshDeformer2d {
            vertices: vec![SkinVertex2d {
                rest_pos: [3.7, 2.0],
                bone_indices: [1, 0],
                weights: [1.0, 0.0],
            }],
            bind_poses,
        };
        TwoBoneIk2d::apply_to_skeleton(&mut skel, 0, 1, [2.4, 2.8], 1.0);
        let posed = skel.world_poses();
        let deformed = deformer.deform(&posed);
        let tip = posed[1].tip;
        assert!((deformed[0][0] - tip[0]).hypot(deformed[0][1] - tip[1]) < 1e-3);
    }
}
