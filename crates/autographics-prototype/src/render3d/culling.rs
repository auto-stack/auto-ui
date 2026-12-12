//! W3-1 Frustum culling, 3-tier LOD batching, and binary AABB BVH raycasting
//! (`age3d.large-scene-perf.v1`).

use std::sync::Arc;

use glam::{Mat4, Vec3, Vec4};

use crate::assets::{MeshData, ModelData};

use super::lighting_env::{InstancedLitBatch, InstancedLitItem, LightingEnvError};
use super::procedural::{generate_primitive, PrimitiveKind, PrimitiveSpec};
use super::raycast::{PickMesh, RaycastError, RaycastHit, RaycastQuery, ScreenRay};

pub const MAX_BATCHED_LOD_INSTANCES: usize = 32_768;
const MAX_BATCH_SLICE: usize = super::instancing::MAX_INSTANCED_BATCH;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrustumPlanes {
    pub planes: [Vec4; 6],
}

impl FrustumPlanes {
    /// Extract 6 normalized Gribb-Hartmann frustum planes for wgpu clip space (`z in [0, 1]`).
    pub fn from_view_proj(vp: Mat4) -> Self {
        let r0 = vp.row(0);
        let r1 = vp.row(1);
        let r2 = vp.row(2);
        let r3 = vp.row(3);
        let raw = [
            r3 + r0, // left
            r3 - r0, // right
            r3 + r1, // bottom
            r3 - r1, // top
            r2,      // near (wgpu z >= 0)
            r3 - r2, // far  (wgpu z <= w)
        ];
        let planes = raw.map(|p| {
            let len = p.truncate().length();
            if len > 1e-8 {
                p / len
            } else {
                Vec4::ZERO
            }
        });
        Self { planes }
    }

    pub fn intersects_sphere(&self, center: Vec3, radius: f32) -> bool {
        self.planes
            .iter()
            .all(|p| p.truncate().dot(center) + p.w >= -radius)
    }

    pub fn intersects_aabb(&self, min: Vec3, max: Vec3) -> bool {
        self.planes.iter().all(|p| {
            let n = p.truncate();
            let positive = Vec3::new(
                if n.x >= 0.0 { max.x } else { min.x },
                if n.y >= 0.0 { max.y } else { min.y },
                if n.z >= 0.0 { max.z } else { min.z },
            );
            n.dot(positive) + p.w >= 0.0
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LodLevels {
    pub lod0_max: f32,
    pub lod1_max: f32,
}

pub fn select_lod(distance: f32, levels: LodLevels) -> u8 {
    if distance <= levels.lod0_max {
        0
    } else if distance <= levels.lod1_max {
        1
    } else {
        2
    }
}

#[derive(Clone, Debug)]
struct BvhNode {
    min: Vec3,
    max: Vec3,
    left: u32,
    right: u32,
    instance_id: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct InstanceBvh {
    nodes: Vec<BvhNode>,
}

impl InstanceBvh {
    pub fn build(entries: &[(u32, Vec3, Vec3)]) -> Self {
        let mut items = entries.to_vec();
        let mut nodes = Vec::with_capacity(items.len() * 2);
        if !items.is_empty() {
            Self::build_node(&mut nodes, &mut items);
        }
        Self { nodes }
    }

    fn build_node(nodes: &mut Vec<BvhNode>, slice: &mut [(u32, Vec3, Vec3)]) -> u32 {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for &(_, bmin, bmax) in slice.iter() {
            min = min.min(bmin);
            max = max.max(bmax);
        }
        let idx = nodes.len() as u32;
        if slice.len() == 1 {
            nodes.push(BvhNode {
                min,
                max,
                left: 0,
                right: 0,
                instance_id: Some(slice[0].0),
            });
            return idx;
        }
        let extent = max - min;
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };
        let mid = slice.len() / 2;
        slice.select_nth_unstable_by(mid, |a, b| {
            let ca = (a.1[axis] + a.2[axis]) * 0.5;
            let cb = (b.1[axis] + b.2[axis]) * 0.5;
            ca.total_cmp(&cb)
        });
        nodes.push(BvhNode {
            min,
            max,
            left: 0,
            right: 0,
            instance_id: None,
        });
        let (left_slice, right_slice) = slice.split_at_mut(mid);
        let left = Self::build_node(nodes, left_slice);
        let right = Self::build_node(nodes, right_slice);
        nodes[idx as usize].left = left;
        nodes[idx as usize].right = right;
        idx
    }

    /// Return candidate instance indices intersecting the ray along with visited BVH node count.
    pub fn query_ray(&self, origin: Vec3, direction: Vec3, near: f32, far: f32) -> (Vec<u32>, usize) {
        if self.nodes.is_empty() {
            return (Vec::new(), 0);
        }
        let mut hits = Vec::new();
        let mut stack = Vec::with_capacity(64);
        stack.push(0u32);
        let mut visited = 0usize;
        while let Some(idx) = stack.pop() {
            visited += 1;
            let node = &self.nodes[idx as usize];
            if !aabb_hit(origin, direction, node.min, node.max, near, far) {
                continue;
            }
            if let Some(id) = node.instance_id {
                hits.push(id);
            } else {
                stack.push(node.left);
                stack.push(node.right);
            }
        }
        (hits, visited)
    }
}

fn aabb_hit(origin: Vec3, direction: Vec3, min: Vec3, max: Vec3, mut near: f32, mut far: f32) -> bool {
    for axis in 0..3 {
        if direction[axis].abs() <= 1e-12 {
            if origin[axis] < min[axis] || origin[axis] > max[axis] {
                return false;
            }
            continue;
        }
        let inv = 1.0 / direction[axis];
        let a = (min[axis] - origin[axis]) * inv;
        let b = (max[axis] - origin[axis]) * inv;
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return false;
        }
    }
    true
}

#[derive(Clone, Debug, PartialEq)]
pub struct BatchedLodSpec {
    pub kind: String,
    pub count: u32,
    pub spread: f32,
    pub scale: f32,
    pub lod_distances: [f32; 2],
    pub frustum_culling: bool,
    pub use_lod: bool,
    pub use_bvh: bool,
    pub pickable: bool,
    pub seed: i32,
    pub color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub position: [f32; 3],
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct BatchedLodStats {
    pub total_instances: usize,
    pub visible_instances: usize,
    pub culled_instances: usize,
    pub lod0_count: usize,
    pub lod1_count: usize,
    pub lod2_count: usize,
    pub draw_calls: usize,
    pub bvh_nodes_visited: usize,
}

#[derive(Clone, Debug)]
struct InstanceEntry {
    id: u32,
    center: Vec3,
    radius: f32,
    item: InstancedLitItem,
}

#[derive(Clone)]
pub struct BatchedLodState {
    pub id: String,
    pub spec: BatchedLodSpec,
    pub mesh_keys: [(String, String); 3],
    pub models: [Arc<ModelData>; 3],
    instances: Vec<InstanceEntry>,
    bvh: InstanceBvh,
    pub last_bvh_nodes_visited: usize,
}

impl BatchedLodState {
    pub fn build(id: impl Into<String>, spec: BatchedLodSpec) -> Result<Self, LightingEnvError> {
        let id = id.into();
        if spec.count == 0 || spec.count as usize > MAX_BATCHED_LOD_INSTANCES {
            return Err(LightingEnvError::Budget(
                "batchedMesh3d count must be in [1, 32768]",
            ));
        }
        if !spec.spread.is_finite()
            || spec.spread <= 0.0
            || !spec.scale.is_finite()
            || spec.scale <= 0.0
            || !(spec.lod_distances[0] > 0.0 && spec.lod_distances[0] < spec.lod_distances[1])
        {
            return Err(LightingEnvError::Invalid(
                "batchedMesh3d spread, scale, and lod_distances must be positive and increasing",
            ));
        }
        let lod_kinds = lod_variants(&spec.kind)?;
        let models = [
            Arc::new(generate_lod_model(lod_kinds[0])?),
            Arc::new(generate_lod_model(lod_kinds[1])?),
            Arc::new(generate_lod_model(lod_kinds[2])?),
        ];
        let mesh_keys = [
            (models[0].source_sha256.clone(), models[0].meshes[0].name.clone()),
            (models[1].source_sha256.clone(), models[1].meshes[0].name.clone()),
            (models[2].source_sha256.clone(), models[2].meshes[0].name.clone()),
        ];
        let (local_min, local_max) = mesh_aabb(&models[0].meshes[0]);
        let local_radius = ((local_max - local_min).length() * 0.5).max(0.25);

        let mut instances = Vec::with_capacity(spec.count as usize);
        let mut bvh_entries = Vec::with_capacity(spec.count as usize);
        let base_pos = Vec3::from_array(spec.position);
        for idx in 0..spec.count {
            let rx = rand01(spec.seed, idx * 6) - 0.5;
            let ry = rand01(spec.seed, idx * 6 + 1) - 0.5;
            let rz = rand01(spec.seed, idx * 6 + 2) - 0.5;
            let yaw = rand01(spec.seed, idx * 6 + 3) * std::f32::consts::TAU;
            let pitch = (rand01(spec.seed, idx * 6 + 4) - 0.5) * 1.4;
            let s = spec.scale * (0.75 + 0.5 * rand01(spec.seed, idx * 6 + 5));
            let pos = base_pos + Vec3::new(rx * spec.spread, ry * (spec.spread * 0.45), rz * spec.spread);
            let rot = glam::Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0);
            let model = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, pos);
            let tint = [
                (spec.color[0] * (0.75 + 0.25 * rand01(spec.seed + 11, idx * 3))).clamp(0.0, 1.0),
                (spec.color[1] * (0.75 + 0.25 * rand01(spec.seed + 17, idx * 3 + 1))).clamp(0.0, 1.0),
                (spec.color[2] * (0.75 + 0.25 * rand01(spec.seed + 23, idx * 3 + 2))).clamp(0.0, 1.0),
                1.0,
            ];
            let item = InstancedLitItem::admit(
                model,
                tint,
                spec.metallic,
                spec.roughness,
                [0.0; 3],
            )?;
            let radius = local_radius * s;
            let bmin = pos - Vec3::splat(radius);
            let bmax = pos + Vec3::splat(radius);
            instances.push(InstanceEntry {
                id: idx,
                center: pos,
                radius,
                item,
            });
            bvh_entries.push((idx, bmin, bmax));
        }
        let bvh = InstanceBvh::build(&bvh_entries);
        Ok(Self {
            id,
            spec,
            mesh_keys,
            models,
            instances,
            bvh,
            last_bvh_nodes_visited: 0,
        })
    }

    pub fn evaluate_batches(
        &self,
        eye: Vec3,
        vp: Mat4,
        selected_instance: Option<u32>,
    ) -> Result<(Vec<InstancedLitBatch>, BatchedLodStats), LightingEnvError> {
        let frustum = FrustumPlanes::from_view_proj(vp);
        let levels = LodLevels {
            lod0_max: self.spec.lod_distances[0],
            lod1_max: self.spec.lod_distances[1],
        };
        let mut buckets: [Vec<InstancedLitItem>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        for entry in &self.instances {
            if self.spec.frustum_culling && !frustum.intersects_sphere(entry.center, entry.radius) {
                continue;
            }
            let tier = if self.spec.use_lod {
                select_lod((entry.center - eye).length(), levels) as usize
            } else {
                0
            };
            let mut item = entry.item;
            if selected_instance == Some(entry.id) {
                item.color = [1.0, 0.28, 0.16, 1.0];
                item.emissive = [0.65, 0.18, 0.08];
            }
            buckets[tier].push(item);
        }
        let lod0_count = buckets[0].len();
        let lod1_count = buckets[1].len();
        let lod2_count = buckets[2].len();
        let visible_instances = lod0_count + lod1_count + lod2_count;
        let total_instances = self.instances.len();
        let culled_instances = total_instances.saturating_sub(visible_instances);
        let mut batches = Vec::new();
        for (tier, items) in buckets.into_iter().enumerate() {
            for chunk in items.chunks(MAX_BATCH_SLICE) {
                batches.push(InstancedLitBatch::admit(
                    self.mesh_keys[tier].clone(),
                    chunk.to_vec(),
                )?);
            }
        }
        let draw_calls = batches.len();
        Ok((
            batches,
            BatchedLodStats {
                total_instances,
                visible_instances,
                culled_instances,
                lod0_count,
                lod1_count,
                lod2_count,
                draw_calls,
                bvh_nodes_visited: self.last_bvh_nodes_visited,
            },
        ))
    }

    pub fn raycast<'a>(
        &mut self,
        ray: ScreenRay,
        node_id: &'a str,
    ) -> Result<(Option<RaycastHit<'a>>, usize), RaycastError> {
        let pick_mesh = PickMesh::new(&self.models[0].meshes[0])?;
        let mut query = RaycastQuery::new(ray);
        let visited = if self.spec.use_bvh {
            let (candidates, nodes_visited) =
                self.bvh
                    .query_ray(ray.origin(), ray.direction(), ray.near(), ray.far());
            for inst_id in candidates {
                if let Some(entry) = self.instances.get(inst_id as usize) {
                    query.test_mesh(node_id, Some(entry.id), &pick_mesh, entry.item.model)?;
                }
            }
            nodes_visited
        } else {
            for entry in &self.instances {
                query.test_mesh(node_id, Some(entry.id), &pick_mesh, entry.item.model)?;
            }
            self.instances.len()
        };
        self.last_bvh_nodes_visited = visited;
        Ok((query.finish(), visited))
    }

    pub fn model_uploads(&self) -> impl Iterator<Item = ((String, String), &Arc<ModelData>)> {
        self.mesh_keys
            .iter()
            .cloned()
            .zip(self.models.iter())
    }
}

fn generate_lod_model(kind: PrimitiveKind) -> Result<ModelData, LightingEnvError> {
    generate_primitive(&PrimitiveSpec::new(kind))
        .map_err(|_| LightingEnvError::Invalid("invalid batchedMesh3d primitive spec"))
}

fn lod_variants(kind: &str) -> Result<[PrimitiveKind; 3], LightingEnvError> {
    match kind {
        "box" => Ok([
            PrimitiveKind::Box { width: 1.0, height: 1.0, depth: 1.0 },
            PrimitiveKind::Box { width: 1.0, height: 1.0, depth: 1.0 },
            PrimitiveKind::Box { width: 1.0, height: 1.0, depth: 1.0 },
        ]),
        "sphere" => Ok([
            PrimitiveKind::Sphere { radius: 0.5, width_segments: 24, height_segments: 16 },
            PrimitiveKind::Sphere { radius: 0.5, width_segments: 12, height_segments: 8 },
            PrimitiveKind::Sphere { radius: 0.5, width_segments: 6, height_segments: 4 },
        ]),
        "cylinder" => Ok([
            PrimitiveKind::Cylinder { radius_top: 0.5, radius_bottom: 0.5, height: 1.0, radial_segments: 24 },
            PrimitiveKind::Cylinder { radius_top: 0.5, radius_bottom: 0.5, height: 1.0, radial_segments: 12 },
            PrimitiveKind::Cylinder { radius_top: 0.5, radius_bottom: 0.5, height: 1.0, radial_segments: 6 },
        ]),
        "cone" => Ok([
            PrimitiveKind::Cone { radius: 0.5, height: 1.0, radial_segments: 24 },
            PrimitiveKind::Cone { radius: 0.5, height: 1.0, radial_segments: 12 },
            PrimitiveKind::Cone { radius: 0.5, height: 1.0, radial_segments: 6 },
        ]),
        "capsule" => Ok([
            PrimitiveKind::Capsule { radius: 0.25, length: 0.5, cap_segments: 8, radial_segments: 24 },
            PrimitiveKind::Capsule { radius: 0.25, length: 0.5, cap_segments: 4, radial_segments: 12 },
            PrimitiveKind::Capsule { radius: 0.25, length: 0.5, cap_segments: 2, radial_segments: 6 },
        ]),
        "plane" => Ok([
            PrimitiveKind::Plane { width: 1.0, height: 1.0, width_segments: 4, height_segments: 4 },
            PrimitiveKind::Plane { width: 1.0, height: 1.0, width_segments: 2, height_segments: 2 },
            PrimitiveKind::Plane { width: 1.0, height: 1.0, width_segments: 1, height_segments: 1 },
        ]),
        "torus" => Ok([
            PrimitiveKind::Torus { radius: 0.45, tube: 0.16, radial_segments: 14, tubular_segments: 24 },
            PrimitiveKind::Torus { radius: 0.45, tube: 0.16, radial_segments: 8, tubular_segments: 14 },
            PrimitiveKind::Torus { radius: 0.45, tube: 0.16, radial_segments: 5, tubular_segments: 8 },
        ]),
        _ => Err(LightingEnvError::Invalid("unsupported batchedMesh3d kind")),
    }
}

fn mesh_aabb(mesh: &MeshData) -> (Vec3, Vec3) {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for &p in &mesh.positions {
        let v = Vec3::from_array(p);
        min = min.min(v);
        max = max.max(v);
    }
    (min, max)
}

pub(crate) fn hash_u32(seed: i32, index: u32) -> u32 {
    let mut x = (seed as u32) ^ index.wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^ (x >> 16)
}

pub(crate) fn rand01(seed: i32, index: u32) -> f32 {
    (hash_u32(seed, index) >> 8) as f32 * (1.0 / 16_777_216.0)
}
