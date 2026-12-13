//! W3-3 Procedural Inverse Kinematics solvers: Analytical Two-Bone IK and iterative CCD IK.

use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};

use crate::assets::ModelData;

use super::lighting_env::{InstancedLitBatch, InstancedLitItem, LightingEnvError};
use super::procedural::{generate_primitive, PrimitiveKind, PrimitiveSpec};

pub const MAX_IK_JOINTS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IkSolverKind {
    TwoBone,
    Ccd,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IkChainSpec {
    pub solver: IkSolverKind,
    pub root: [f32; 3],
    pub target: [f32; 3],
    pub pole: [f32; 3],
    pub lengths: Vec<f32>,
    pub max_iterations: u32,
    pub tolerance: f32,
    pub color: [f32; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct IkChainStats {
    pub solver: &'static str,
    pub joint_count: usize,
    pub effector_pos: [f32; 3],
    pub target_pos: [f32; 3],
    pub effector_error: f32,
    pub iterations: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IkSolution {
    pub joints: Vec<Vec3>,
    pub iterations: u32,
    pub effector_error: f32,
}

pub fn solve_two_bone(
    root: Vec3,
    target: Vec3,
    pole: Vec3,
    len_a: f32,
    len_b: f32,
) -> IkSolution {
    let min_reach = (len_a - len_b).abs() + 1e-4;
    let max_reach = (len_a + len_b - 1e-4).max(min_reach);
    let to_target = target - root;
    let raw_dist = to_target.length();
    let dir = to_target.try_normalize().unwrap_or(Vec3::X);
    let d = raw_dist.clamp(min_reach, max_reach);

    // Compute bend plane normal from pole vector orthogonalized against dir.
    let pole_dir = pole - dir * pole.dot(dir);
    let bend_dir = pole_dir
        .try_normalize()
        .or_else(|| dir.cross(Vec3::Z).try_normalize())
        .unwrap_or(Vec3::Y);

    let cos_angle = ((len_a * len_a + d * d - len_b * len_b) / (2.0 * len_a * d)).clamp(-1.0, 1.0);
    let sin_angle = (1.0 - cos_angle * cos_angle).max(0.0).sqrt();

    let mid = root + dir * (len_a * cos_angle) + bend_dir * (len_a * sin_angle);
    let eff = mid + ((root + dir * d) - mid).try_normalize().unwrap_or(dir) * len_b;
    let error = eff.distance(target);

    IkSolution {
        joints: vec![root, mid, eff],
        iterations: 1,
        effector_error: error,
    }
}

pub fn solve_ccd(
    root: Vec3,
    target: Vec3,
    lengths: &[f32],
    max_iterations: u32,
    tolerance: f32,
) -> IkSolution {
    let mut joints = Vec::with_capacity(lengths.len() + 1);
    let mut cur = root;
    joints.push(cur);
    let init_dir = Vec3::new(0.0, 1.0, 0.25).normalize();
    for &len in lengths {
        cur += init_dir * len;
        joints.push(cur);
    }

    let mut iterations = 0u32;
    let eff_idx = joints.len() - 1;
    for iter in 0..max_iterations.max(1) {
        iterations = iter + 1;
        if joints[eff_idx].distance(target) <= tolerance {
            break;
        }
        for i in (0..lengths.len()).rev() {
            let pivot = joints[i];
            let to_eff = (joints[eff_idx] - pivot).try_normalize();
            let to_tgt = (target - pivot).try_normalize();
            let (Some(v_eff), Some(v_tgt)) = (to_eff, to_tgt) else {
                continue;
            };
            let rot = Quat::from_rotation_arc(v_eff, v_tgt);
            for j in (i + 1)..joints.len() {
                joints[j] = pivot + rot * (joints[j] - pivot);
            }
            // Enforce exact root anchor & segment length invariants cleanly
            let mut anchor = root;
            joints[0] = anchor;
            for k in 0..lengths.len() {
                let d = (joints[k + 1] - anchor).try_normalize().unwrap_or(Vec3::Y);
                anchor += d * lengths[k];
                joints[k + 1] = anchor;
            }
        }
    }

    IkSolution {
        effector_error: joints[eff_idx].distance(target),
        joints,
        iterations,
    }
}

#[derive(Clone)]
pub struct IkChainState {
    pub spec: IkChainSpec,
    pub last: IkSolution,
    bone_model: Arc<ModelData>,
    bone_key: (String, String),
    joint_model: Arc<ModelData>,
    joint_key: (String, String),
}

impl IkChainState {
    pub fn new(spec: IkChainSpec) -> Result<Self, LightingEnvError> {
        if spec.lengths.len() < 2 || spec.lengths.len() > MAX_IK_JOINTS {
            return Err(LightingEnvError::Budget("ikChain3d lengths must be 2..=16"));
        }
        let bone_model = Arc::new(
            generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_cylinder()))
                .map_err(|_| LightingEnvError::Invalid("ik bone cylinder failed"))?,
        );
        let bone_key = (bone_model.source_sha256.clone(), bone_model.meshes[0].name.clone());
        let joint_model = Arc::new(
            generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_sphere()))
                .map_err(|_| LightingEnvError::Invalid("ik joint sphere failed"))?,
        );
        let joint_key = (joint_model.source_sha256.clone(), joint_model.meshes[0].name.clone());
        let mut state = Self {
            spec,
            last: IkSolution {
                joints: Vec::new(),
                iterations: 0,
                effector_error: 0.0,
            },
            bone_model,
            bone_key,
            joint_model,
            joint_key,
        };
        state.solve();
        Ok(state)
    }

    pub fn solve(&mut self) -> &IkSolution {
        let root = Vec3::from_array(self.spec.root);
        let target = Vec3::from_array(self.spec.target);
        let pole = Vec3::from_array(self.spec.pole);
        self.last = match self.spec.solver {
            IkSolverKind::TwoBone => solve_two_bone(
                root,
                target,
                pole,
                self.spec.lengths[0],
                self.spec.lengths[1],
            ),
            IkSolverKind::Ccd => solve_ccd(
                root,
                target,
                &self.spec.lengths,
                self.spec.max_iterations,
                self.spec.tolerance,
            ),
        };
        &self.last
    }

    pub fn stats(&self) -> IkChainStats {
        let effector = self
            .last
            .joints
            .last()
            .copied()
            .unwrap_or_else(|| Vec3::from_array(self.spec.root));
        IkChainStats {
            solver: match self.spec.solver {
                IkSolverKind::TwoBone => "two_bone",
                IkSolverKind::Ccd => "ccd",
            },
            joint_count: self.last.joints.len(),
            effector_pos: effector.to_array(),
            target_pos: self.spec.target,
            effector_error: self.last.effector_error,
            iterations: self.last.iterations,
        }
    }

    pub fn model_uploads(&self) -> [((String, String), &Arc<ModelData>); 2] {
        [
            (self.bone_key.clone(), &self.bone_model),
            (self.joint_key.clone(), &self.joint_model),
        ]
    }

    pub fn render_batches(&self) -> Result<Vec<InstancedLitBatch>, LightingEnvError> {
        let mut bone_items = Vec::with_capacity(self.last.joints.len().saturating_sub(1));
        for seg in self.last.joints.windows(2) {
            let a = seg[0];
            let b = seg[1];
            let delta = b - a;
            let len = delta.length().max(0.01);
            let rot = Quat::from_rotation_arc(Vec3::Y, delta / len);
            let center = (a + b) * 0.5;
            bone_items.push(InstancedLitItem {
                model: Mat4::from_scale_rotation_translation(
                    Vec3::new(0.24, len, 0.24),
                    rot,
                    center,
                ),
                color: [self.spec.color[0], self.spec.color[1], self.spec.color[2], 1.0],
                metallic: 0.4,
                roughness: 0.35,
                normal_scale: 1.0,
                emissive: [0.05; 3],
                ..Default::default()
            });
        }
        let mut joint_items: Vec<InstancedLitItem> = self
            .last
            .joints
            .iter()
            .map(|&j| InstancedLitItem {
                model: Mat4::from_scale_rotation_translation(Vec3::splat(0.32), Quat::IDENTITY, j),
                color: [0.95, 0.92, 0.85, 1.0],
                metallic: 0.5,
                roughness: 0.28,
                normal_scale: 1.0,
                emissive: [0.08; 3],
                ..Default::default()
            })
            .collect();
        // Highlight IK target marker in bright cyan
        joint_items.push(InstancedLitItem {
            model: Mat4::from_scale_rotation_translation(
                Vec3::splat(0.26),
                Quat::IDENTITY,
                Vec3::from_array(self.spec.target),
            ),
            color: [0.2, 0.95, 1.0, 1.0],
            metallic: 0.1,
            roughness: 0.2,
            normal_scale: 1.0,
            emissive: [0.15, 0.65, 0.8],
            ..Default::default()
        });
        Ok(vec![
            InstancedLitBatch::admit(self.bone_key.clone(), bone_items)?,
            InstancedLitBatch::admit(self.joint_key.clone(), joint_items)?,
        ])
    }
}
