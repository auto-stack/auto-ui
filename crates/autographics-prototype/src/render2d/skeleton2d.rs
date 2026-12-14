//! 2D Skeletal animation, Forward Kinematics, 2-bone analytic IK, FABRIK chain IK,
//! and CPU linear-blend vertex skinning (`W2D-9`).

use serde::{Deserialize, Serialize};
use wgpu::util::DeviceExt;

use crate::renderer::{pipeline::pop_error_scope_blocking, sprite::SpriteStore, GpuDevice};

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
    #[serde(default)]
    pub min_angle: Option<f32>,
    #[serde(default)]
    pub max_angle: Option<f32>,
}

impl Bone2d {
    pub fn clamp_local_rot(&mut self) {
        let a = self.local_angle_rad;
        let lo = self.min_angle.unwrap_or(f32::NEG_INFINITY);
        let hi = self.max_angle.unwrap_or(f32::INFINITY);
        self.local_angle_rad = a.clamp(lo.min(hi), lo.max(hi));
    }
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

/// Cyclic Coordinate Descent 2D IK solver honoring per-bone `min_angle` / `max_angle` constraints.
pub struct CcdIk2d;

impl CcdIk2d {
    pub fn apply_to_chain(
        skel: &mut Skeleton2d,
        chain_indices: &[usize],
        target: [f32; 2],
        max_iters: usize,
    ) -> f32 {
        if chain_indices.is_empty()
            || chain_indices.iter().any(|&i| i >= skel.bones.len())
        {
            return 0.0;
        }
        let tip_idx = *chain_indices.last().unwrap();
        for _ in 0..max_iters.max(1) {
            for &bi in chain_indices.iter().rev() {
                let poses = skel.world_poses();
                let pivot = poses[bi].origin;
                let cur_tip = poses[tip_idx].tip;
                let a_cur = (cur_tip[1] - pivot[1]).atan2(cur_tip[0] - pivot[0]);
                let a_tgt = (target[1] - pivot[1]).atan2(target[0] - pivot[0]);
                let mut delta = a_tgt - a_cur;
                while delta > std::f32::consts::PI {
                    delta -= std::f32::consts::TAU;
                }
                while delta < -std::f32::consts::PI {
                    delta += std::f32::consts::TAU;
                }
                skel.bones[bi].local_angle_rad += delta;
                skel.bones[bi].clamp_local_rot();
            }
            if let Some(tip) = skel.end_effector(tip_idx) {
                if (tip[0] - target[0]).hypot(tip[1] - target[1]) < 1e-3 {
                    break;
                }
            }
        }
        skel.end_effector(tip_idx)
            .map_or(0.0, |t| (t[0] - target[0]).hypot(t[1] - target[1]))
    }
}

/// Aims a single bone toward a world target position respecting `[min_angle, max_angle]`.
pub struct LookAtIk2d;

impl LookAtIk2d {
    pub fn apply_to_bone(
        skel: &mut Skeleton2d,
        bone_idx: usize,
        target: [f32; 2],
        weight: f32,
    ) {
        if bone_idx >= skel.bones.len() {
            return;
        }
        let poses = skel.world_poses();
        let origin = poses[bone_idx].origin;
        let parent_world = poses[bone_idx].world_angle_rad - skel.bones[bone_idx].local_angle_rad;
        let desired_world = (target[1] - origin[1]).atan2(target[0] - origin[0]);
        let desired_local = desired_world - parent_world;
        let mut diff = desired_local - skel.bones[bone_idx].local_angle_rad;
        while diff > std::f32::consts::PI {
            diff -= std::f32::consts::TAU;
        }
        while diff < -std::f32::consts::PI {
            diff += std::f32::consts::TAU;
        }
        skel.bones[bone_idx].local_angle_rad += diff * weight.clamp(0.0, 1.0);
        skel.bones[bone_idx].clamp_local_rot();
    }
}

/// Spring/Verlet secondary-motion bone node for capes, ribbons, scarves, and tails.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JiggleNode2d {
    pub pos: [f32; 2],
    #[serde(default)]
    pub vel: [f32; 2],
    #[serde(default = "default_jiggle_seg")]
    pub rest_length: f32,
}

fn default_jiggle_seg() -> f32 {
    0.35
}
fn default_stiffness() -> f32 {
    18.0
}
fn default_damping() -> f32 {
    6.5
}
fn default_gravity2() -> [f32; 2] {
    [0.0, 4.5]
}
fn default_jiggle_width() -> f32 {
    0.16
}
fn default_jiggle_color() -> [f32; 4] {
    [0.92, 0.24, 0.28, 0.96]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JiggleChain2d {
    pub id: String,
    pub anchor: [f32; 2],
    pub nodes: Vec<JiggleNode2d>,
    #[serde(default = "default_stiffness")]
    pub stiffness: f32,
    #[serde(default = "default_damping")]
    pub damping: f32,
    #[serde(default = "default_gravity2")]
    pub gravity: [f32; 2],
    #[serde(default = "default_jiggle_width")]
    pub width: f32,
    #[serde(default = "default_jiggle_color")]
    pub color: [f32; 4],
}

impl JiggleChain2d {
    pub fn new(id: impl Into<String>, anchor: [f32; 2], seg_count: usize, seg_len: f32) -> Self {
        let mut nodes = Vec::with_capacity(seg_count.max(1));
        for i in 1..=seg_count.max(1) {
            nodes.push(JiggleNode2d {
                pos: [anchor[0], anchor[1] + seg_len * i as f32],
                vel: [0.0, 0.0],
                rest_length: seg_len,
            });
        }
        Self {
            id: id.into(),
            anchor,
            nodes,
            stiffness: 18.0,
            damping: 6.5,
            gravity: [0.0, 4.5],
            width: 0.16,
            color: [0.92, 0.24, 0.28, 0.96],
        }
    }

    pub fn step(&mut self, dt: f32, wind: [f32; 2]) {
        let dt = dt.clamp(0.0, 0.05);
        if dt <= 1e-6 {
            return;
        }
        let mut prev_pos = self.anchor;
        for node in &mut self.nodes {
            let dx = node.pos[0] - prev_pos[0];
            let dy = node.pos[1] - prev_pos[1];
            let d = dx.hypot(dy).max(1e-4);
            let target_x = prev_pos[0] + (dx / d) * node.rest_length;
            let target_y = prev_pos[1] + (dy / d) * node.rest_length;
            let ax = (target_x - node.pos[0]) * self.stiffness + wind[0] + self.gravity[0];
            let ay = (target_y - node.pos[1]) * self.stiffness + wind[1] + self.gravity[1];
            let damp = (1.0 - self.damping * dt).clamp(0.0, 1.0);
            node.vel[0] = (node.vel[0] + ax * dt) * damp;
            node.vel[1] = (node.vel[1] + ay * dt) * damp;
            node.pos[0] += node.vel[0] * dt;
            node.pos[1] += node.vel[1] * dt;

            // Enforce rigid segment tether so chain never stretches indefinitely
            let nx = node.pos[0] - prev_pos[0];
            let ny = node.pos[1] - prev_pos[1];
            let nd = nx.hypot(ny).max(1e-5);
            node.pos = [
                prev_pos[0] + (nx / nd) * node.rest_length,
                prev_pos[1] + (ny / nd) * node.rest_length,
            ];
            prev_pos = node.pos;
        }
    }

    pub fn points_with_anchor(&self) -> Vec<[f32; 2]> {
        let mut pts = Vec::with_capacity(self.nodes.len() + 1);
        pts.push(self.anchor);
        pts.extend(self.nodes.iter().map(|n| n.pos));
        pts
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SkinnedVert2d {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub col: [f32; 4],
}

const SKINNED_MESH_2D_SHADER: &str = r#"
struct CameraU {
    mat: mat4x4<f32>,
};

@group(0) @binding(0)
var<uniform> cam: CameraU;

@group(1) @binding(0)
var skin_tex: texture_2d<f32>;

@group(1) @binding(1)
var skin_sampler: sampler;

struct VsIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) col: vec4<f32>,
};

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) col: vec4<f32>,
};

@vertex
fn vs_main(vin: VsIn) -> VsOut {
    var out: VsOut;
    out.position = cam.mat * vec4<f32>(vin.pos, 0.0, 1.0);
    out.uv = vin.uv;
    out.col = vin.col;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let texel = textureSampleLevel(skin_tex, skin_sampler, in.uv, 0.0);
    let c = texel * in.col;
    if c.a < 0.01 {
        discard;
    }
    return c;
}
"#;

/// GPU textured triangle-list pipeline rendering [`SkeletonMeshDeformer2d`] deformed geometry.
pub struct SkinnedMesh2dPipeline {
    pipeline: wgpu::RenderPipeline,
    cam_buf: wgpu::Buffer,
    cam_bg: wgpu::BindGroup,
    tex_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    _fallback_tex: wgpu::Texture,
    fallback_bg: wgpu::BindGroup,
}

impl SkinnedMesh2dPipeline {
    pub fn new(
        gpu: &GpuDevice,
        target_format: wgpu::TextureFormat,
    ) -> Result<Self, crate::renderer::error::RendererError> {
        let device = gpu.device();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp skinned_mesh2d"),
            source: wgpu::ShaderSource::Wgsl(SKINNED_MESH_2D_SHADER.into()),
        });
        let cam_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp skinned_mesh2d cam"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cam_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp skinned_mesh2d cam bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let cam_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp skinned_mesh2d cam bg"),
            layout: &cam_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: cam_buf.as_entire_binding(),
            }],
        });
        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp skinned_mesh2d tex bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp skinned_mesh2d sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let fallback_tex = device.create_texture_with_data(
            gpu.queue(),
            &wgpu::TextureDescriptor {
                label: Some("agp skinned_mesh2d fallback"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &[255, 255, 255, 255],
        );
        let fallback_view = fallback_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let fallback_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp skinned_mesh2d fallback bg"),
            layout: &tex_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&fallback_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp skinned_mesh2d pl"),
            bind_group_layouts: &[&cam_bgl, &tex_bgl],
            push_constant_ranges: &[],
        });
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        crate::renderer::record_pipeline_creation();
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp skinned_mesh2d pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<SkinnedVert2d>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            offset: 0,
                            shader_location: 0,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                        wgpu::VertexAttribute {
                            offset: 8,
                            shader_location: 1,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                        wgpu::VertexAttribute {
                            offset: 16,
                            shader_location: 2,
                            format: wgpu::VertexFormat::Float32x4,
                        },
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        if let Some(message) = pop_error_scope_blocking(device) {
            return Err(crate::renderer::error::RendererError::BadShader {
                stage: "skinned_mesh2d",
                message,
            });
        }
        Ok(Self {
            pipeline,
            cam_buf,
            cam_bg,
            tex_bgl,
            sampler,
            _fallback_tex: fallback_tex,
            fallback_bg,
        })
    }

    pub fn render_triangles(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        cam_rect: [f32; 4],
        verts: &[SkinnedVert2d],
        indices: &[u32],
        store: Option<&SpriteStore>,
        texture_key: Option<&str>,
    ) {
        if verts.is_empty() || indices.is_empty() {
            return;
        }
        let [left, top, cw, ch] = cam_rect;
        let w = cw.max(1e-4);
        let h = ch.max(1e-4);
        let right = left + w;
        let bottom = top + h;
        let mat: [f32; 16] = [
            2.0 / w,
            0.0,
            0.0,
            0.0,
            0.0,
            -2.0 / h,
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            -(right + left) / w,
            (bottom + top) / h,
            0.0,
            1.0,
        ];
        let mut cam_bytes = Vec::with_capacity(64);
        for f in mat {
            cam_bytes.extend_from_slice(&f.to_ne_bytes());
        }
        gpu.queue().write_buffer(&self.cam_buf, 0, &cam_bytes);

        let mut vbytes = Vec::with_capacity(verts.len() * 32);
        for v in verts {
            for f in [v.pos[0], v.pos[1], v.uv[0], v.uv[1], v.col[0], v.col[1], v.col[2], v.col[3]] {
                vbytes.extend_from_slice(&f.to_ne_bytes());
            }
        }
        let mut ibytes = Vec::with_capacity(indices.len() * 4);
        for idx in indices {
            ibytes.extend_from_slice(&idx.to_ne_bytes());
        }
        let vbuf = gpu
            .device()
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("agp skinned_mesh2d vb"),
                contents: &vbytes,
                usage: wgpu::BufferUsages::VERTEX,
            });
        let ibuf = gpu
            .device()
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("agp skinned_mesh2d ib"),
                contents: &ibytes,
                usage: wgpu::BufferUsages::INDEX,
            });
        let custom_bg = texture_key
            .and_then(|k| store.and_then(|s| s.get(k)))
            .map(|t| {
                gpu.device().create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("agp skinned_mesh2d tex bg"),
                    layout: &self.tex_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&t.view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                    ],
                })
            });
        let bg = custom_bg.as_ref().unwrap_or(&self.fallback_bg);
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp skinned_mesh2d enc"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp skinned_mesh2d pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.cam_bg, &[]);
            pass.set_bind_group(1, bg, &[]);
            pass.set_vertex_buffer(0, vbuf.slice(..));
            pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
        }
        gpu.queue().submit([enc.finish()]);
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
                    min_angle: None,
                    max_angle: None,
                },
                Bone2d {
                    name: "lower".into(),
                    parent: Some(0),
                    local_pos: [1.5, 0.0],
                    local_angle_rad: 0.0,
                    length: 1.2,
                    rest_pos: [1.5, 0.0],
                    rest_angle_rad: 0.0,
                    min_angle: None,
                    max_angle: None,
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

    #[test]
    fn ccd_ik_respects_joint_limits_and_look_at_aims_target() {
        let mut skel = sample_two_bone_arm();
        skel.bones[1].min_angle = Some(-0.6);
        skel.bones[1].max_angle = Some(0.6);
        let _err = CcdIk2d::apply_to_chain(&mut skel, &[0, 1], [1.8, 3.6], 24);
        assert!(
            skel.bones[1].local_angle_rad >= -0.6001 && skel.bones[1].local_angle_rad <= 0.6001,
            "joint angle escaped constraint: {}",
            skel.bones[1].local_angle_rad
        );
        LookAtIk2d::apply_to_bone(&mut skel, 0, [1.0, 5.0], 1.0);
        let poses = skel.world_poses();
        assert!((poses[0].world_angle_rad - std::f32::consts::FRAC_PI_2).abs() < 1e-3);
    }

    #[test]
    fn jiggle_chain_sways_with_wind_and_root_motion() {
        let mut jc = JiggleChain2d::new("cape", [2.0, 2.0], 4, 0.4);
        let initial_tip_x = jc.nodes.last().unwrap().pos[0];
        for _ in 0..25 {
            jc.step(0.016, [8.5, 0.0]);
        }
        let tip = jc.nodes.last().unwrap().pos;
        assert!(tip[0] > initial_tip_x + 0.15, "expected rightward wind sway, tip={tip:?}");
    }

    #[test]
    fn skinned_mesh2d_pipeline_renders_deformed_textured_mesh() {
        let gpu = GpuDevice::new().expect("gpu");
        let target = crate::renderer::target::OffscreenTarget::new(&gpu, 64, 64).unwrap();
        let pipe = SkinnedMesh2dPipeline::new(&gpu, crate::renderer::target::OffscreenTarget::FORMAT).unwrap();
        let mut skel = sample_two_bone_arm();
        let bind_poses = skel.world_poses();
        let rest_quad = vec![
            SkinVertex2d { rest_pos: [1.0, 1.5], bone_indices: [0, 0], weights: [1.0, 0.0] },
            SkinVertex2d { rest_pos: [3.7, 1.5], bone_indices: [1, 0], weights: [1.0, 0.0] },
            SkinVertex2d { rest_pos: [3.7, 2.5], bone_indices: [1, 0], weights: [1.0, 0.0] },
            SkinVertex2d { rest_pos: [1.0, 2.5], bone_indices: [0, 0], weights: [1.0, 0.0] },
        ];
        let deformer = SkeletonMeshDeformer2d { vertices: rest_quad, bind_poses };
        TwoBoneIk2d::apply_to_skeleton(&mut skel, 0, 1, [2.6, 3.4], 1.0);
        let deformed = deformer.deform(&skel.world_poses());
        let verts: Vec<SkinnedVert2d> = deformed
            .into_iter()
            .zip([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])
            .map(|(p, uv)| SkinnedVert2d { pos: p, uv, col: [0.3, 0.9, 0.95, 1.0] })
            .collect();
        pipe.render_triangles(&gpu, target.view(), [0.0, 0.0, 5.0, 5.0], &verts, &[0, 1, 2, 0, 2, 3], None, None);
        let (png, _) = crate::renderer::capture::capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        let lit = im.pixels().filter(|p| p[1] > 120 && p[2] > 120).count();
        assert!(lit > 40, "expected rendered skinned mesh pixels, got {lit}");
    }
}
