//! W3-1 Deterministic fBm heightmap terrain mesh and exact grid-DDA / triangle raycasting
//! (`age3d.large-scene-perf.v1`).

use std::sync::Arc;

use glam::{Mat4, Vec3};
use sha2::{Digest, Sha256};

use crate::assets::textured::{MeshVisual, Sampling};
use crate::assets::{MaterialDef, MeshData, ModelData};

use super::lighting_env::{InstancedLitBatch, InstancedLitItem, LightingEnvError};

pub const MAX_TERRAIN_GRID_SIZE: u32 = 256;

#[derive(Clone, Debug, PartialEq)]
pub struct TerrainSpec {
    pub width: f32,
    pub depth: f32,
    pub segments_x: u32,
    pub segments_z: u32,
    pub height_scale: f32,
    pub noise_freq: f32,
    pub octaves: u32,
    pub seed: i32,
    pub position: [f32; 3],
    pub color_low: [f32; 3],
    pub color_high: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub pickable: bool,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct TerrainHit {
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub distance: f32,
    pub grid_x: u32,
    pub grid_z: u32,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct TerrainStats {
    pub id: String,
    pub vertices: usize,
    pub triangles: usize,
    pub min_height: f32,
    pub max_height: f32,
}

#[derive(Clone)]
pub struct TerrainMesh {
    pub id: String,
    pub spec: TerrainSpec,
    pub mesh_key: (String, String),
    pub model: Arc<ModelData>,
    heights: Vec<f32>,
    min_bounds: Vec3,
    max_bounds: Vec3,
    pub stats: TerrainStats,
}

impl TerrainMesh {
    pub fn build(id: impl Into<String>, spec: TerrainSpec) -> Result<Self, LightingEnvError> {
        let id = id.into();
        if !(2..=MAX_TERRAIN_GRID_SIZE).contains(&spec.segments_x)
            || !(2..=MAX_TERRAIN_GRID_SIZE).contains(&spec.segments_z)
        {
            return Err(LightingEnvError::Budget(
                "terrain3d segments must be in [2, 256]",
            ));
        }
        if !spec.width.is_finite()
            || spec.width <= 0.0
            || !spec.depth.is_finite()
            || spec.depth <= 0.0
            || !spec.height_scale.is_finite()
            || spec.height_scale < 0.0
            || !spec.noise_freq.is_finite()
            || spec.noise_freq <= 0.0
            || !(1..=8).contains(&spec.octaves)
        {
            return Err(LightingEnvError::Invalid("invalid terrain3d parameters"));
        }
        let cols = spec.segments_x as usize + 1;
        let rows = spec.segments_z as usize + 1;
        let mut heights = Vec::with_capacity(cols * rows);
        let mut positions = Vec::with_capacity(cols * rows);
        let mut normals = Vec::with_capacity(cols * rows);
        let mut uvs = Vec::with_capacity(cols * rows);
        let mut colors = Vec::with_capacity(cols * rows);
        let mut min_h = f32::INFINITY;
        let mut max_h = f32::NEG_INFINITY;

        for gz in 0..rows {
            let tz = gz as f32 / spec.segments_z as f32;
            let lz = (tz - 0.5) * spec.depth;
            for gx in 0..cols {
                let tx = gx as f32 / spec.segments_x as f32;
                let lx = (tx - 0.5) * spec.width;
                let h = sample_height(&spec, lx, lz);
                min_h = min_h.min(h);
                max_h = max_h.max(h);
                heights.push(h);
                positions.push([lx, h, lz]);
                uvs.push([tx, tz]);
            }
        }
        let span_h = (max_h - min_h).max(1e-4);
        for gz in 0..rows {
            let tz = gz as f32 / spec.segments_z as f32;
            let lz = (tz - 0.5) * spec.depth;
            for gx in 0..cols {
                let tx = gx as f32 / spec.segments_x as f32;
                let lx = (tx - 0.5) * spec.width;
                let n = sample_normal(&spec, lx, lz);
                normals.push(n.to_array());
                let h = heights[gz * cols + gx];
                let t = ((h - min_h) / span_h).clamp(0.0, 1.0);
                let col = [
                    spec.color_low[0] + (spec.color_high[0] - spec.color_low[0]) * t,
                    spec.color_low[1] + (spec.color_high[1] - spec.color_low[1]) * t,
                    spec.color_low[2] + (spec.color_high[2] - spec.color_low[2]) * t,
                    1.0,
                ];
                colors.push(col);
            }
        }
        let mut indices = Vec::with_capacity(spec.segments_x as usize * spec.segments_z as usize * 6);
        for gz in 0..spec.segments_z {
            for gx in 0..spec.segments_x {
                let i00 = gz * cols as u32 + gx;
                let i10 = i00 + 1;
                let i01 = i00 + cols as u32;
                let i11 = i01 + 1;
                indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
            }
        }
        let material = MaterialDef {
            name: format!("{id}_mat"),
            base_color: [1.0; 4],
            metallic: spec.metallic,
            roughness: spec.roughness,
        };
        let triangles = indices.len() / 3;
        let vertices = positions.len();
        let mesh_name = format!("{id}_terrain");
        let mut hasher = Sha256::new();
        hasher.update(mesh_name.as_bytes());
        for &h in &heights {
            hasher.update(h.to_le_bytes());
        }
        let source_sha256 = format!("{:x}", hasher.finalize());
        let mesh = MeshData {
            name: mesh_name.clone(),
            positions,
            normals,
            indices,
            material,
            visual: Some(MeshVisual {
                uv: uvs,
                vertex_colors: Some(colors),
                image: None,
                normal_image: None,
                normal_scale: 1.0,
                metallic_roughness_image: None,
                occlusion_in_mr: false,
                emissive_image: None,
                emissive_factor: [0.0; 3],
                alpha_mode: Default::default(),
                sampling: Sampling::default(),
                double_sided: false,
                node_index: 0,
                mesh_index: 0,
                primitive_index: 0,
                world: Mat4::IDENTITY.to_cols_array_2d(),
            }),
        };
        let model = Arc::new(ModelData {
            source_sha256: source_sha256.clone(),
            meshes: vec![mesh],
        });
        let origin = Vec3::from_array(spec.position);
        let min_bounds = origin + Vec3::new(-spec.width * 0.5, min_h, -spec.depth * 0.5);
        let max_bounds = origin + Vec3::new(spec.width * 0.5, max_h, spec.depth * 0.5);
        let stats = TerrainStats {
            id: id.clone(),
            vertices,
            triangles,
            min_height: origin.y + min_h,
            max_height: origin.y + max_h,
        };
        Ok(Self {
            id,
            spec,
            mesh_key: (source_sha256, mesh_name),
            model,
            heights,
            min_bounds,
            max_bounds,
            stats,
        })
    }

    pub fn batch(&self) -> Result<InstancedLitBatch, LightingEnvError> {
        let model = Mat4::from_translation(Vec3::from_array(self.spec.position));
        let item = InstancedLitItem::admit(
            model,
            [1.0; 4],
            self.spec.metallic,
            self.spec.roughness,
            [0.0; 3],
        )?;
        InstancedLitBatch::admit(self.mesh_key.clone(), vec![item])
    }

    pub fn sample_world_height(&self, world_x: f32, world_z: f32) -> f32 {
        let lx = world_x - self.spec.position[0];
        let lz = world_z - self.spec.position[2];
        self.spec.position[1] + sample_height(&self.spec, lx, lz)
    }

    pub fn raycast(&self, origin: Vec3, dir: Vec3, near: f32, far: f32) -> Option<TerrainHit> {
        let (t_min, t_max) = slab_interval(origin, dir, self.min_bounds, self.max_bounds, near, far)?;
        let pos_offset = Vec3::from_array(self.spec.position);
        let local_origin = origin - pos_offset;
        let cell_w = self.spec.width / self.spec.segments_x as f32;
        let cell_d = self.spec.depth / self.spec.segments_z as f32;
        let cols = self.spec.segments_x as usize + 1;

        let mut best: Option<TerrainHit> = None;
        let mut best_t = t_max;

        // Walk XZ cells intersected along the slab interval with 2D DDA.
        let p_start = local_origin + dir * t_min;
        let p_end = local_origin + dir * t_max;
        let to_gx = |x: f32| -> i32 {
            (((x + self.spec.width * 0.5) / cell_w).floor() as i32)
                .clamp(0, self.spec.segments_x as i32 - 1)
        };
        let to_gz = |z: f32| -> i32 {
            (((z + self.spec.depth * 0.5) / cell_d).floor() as i32)
                .clamp(0, self.spec.segments_z as i32 - 1)
        };
        let mut gx = to_gx(p_start.x);
        let mut gz = to_gz(p_start.z);
        let end_gx = to_gx(p_end.x);
        let end_gz = to_gz(p_end.z);
        let step_x = if dir.x > 0.0 { 1 } else { -1 };
        let step_z = if dir.z > 0.0 { 1 } else { -1 };

        let max_steps = (self.spec.segments_x + self.spec.segments_z + 4) as usize;
        for _ in 0..max_steps {
            // Test the 2 triangles of cell (gx, gz)
            let ux = gx as usize;
            let uz = gz as usize;
            let x0 = -self.spec.width * 0.5 + gx as f32 * cell_w;
            let x1 = x0 + cell_w;
            let z0 = -self.spec.depth * 0.5 + gz as f32 * cell_d;
            let z1 = z0 + cell_d;
            let v00 = Vec3::new(x0, self.heights[uz * cols + ux], z0);
            let v10 = Vec3::new(x1, self.heights[uz * cols + ux + 1], z0);
            let v01 = Vec3::new(x0, self.heights[(uz + 1) * cols + ux], z1);
            let v11 = Vec3::new(x1, self.heights[(uz + 1) * cols + ux + 1], z1);

            for (a, b, c) in [(v00, v01, v10), (v10, v01, v11)] {
                if let Some((t, normal)) = intersect_triangle(local_origin, dir, a, b, c) {
                    if (near..=best_t).contains(&t) {
                        best_t = t;
                        let point = origin + dir * t;
                        best = Some(TerrainHit {
                            point: point.to_array(),
                            normal: normal.to_array(),
                            distance: t,
                            grid_x: gx as u32,
                            grid_z: gz as u32,
                        });
                    }
                }
            }
            if best.is_some() || (gx == end_gx && gz == end_gz) {
                break;
            }
            let next_x_world = if step_x > 0 { x1 } else { x0 };
            let next_z_world = if step_z > 0 { z1 } else { z0 };
            let tx = if dir.x.abs() > 1e-8 {
                (next_x_world - local_origin.x) / dir.x
            } else {
                f32::INFINITY
            };
            let tz = if dir.z.abs() > 1e-8 {
                (next_z_world - local_origin.z) / dir.z
            } else {
                f32::INFINITY
            };
            if tx < tz {
                gx += step_x;
            } else {
                gz += step_z;
            }
            if gx < 0 || gz < 0 || gx >= self.spec.segments_x as i32 || gz >= self.spec.segments_z as i32 {
                break;
            }
        }
        best
    }
}

pub fn sample_height(spec: &TerrainSpec, local_x: f32, local_z: f32) -> f32 {
    let f = spec.noise_freq;
    let base = fbm2(local_x * f, local_z * f, spec.seed, spec.octaves);
    let ridge = 1.0 - (fbm2(local_x * f * 0.55 + 13.7, local_z * f * 0.55 - 7.3, spec.seed + 31, 3) * 2.0 - 1.0).abs();
    (base * 0.65 + ridge * 0.35) * spec.height_scale
}

pub fn sample_normal(spec: &TerrainSpec, local_x: f32, local_z: f32) -> Vec3 {
    let eps = (spec.width / spec.segments_x as f32).min(spec.depth / spec.segments_z as f32) * 0.5;
    let hx0 = sample_height(spec, local_x - eps, local_z);
    let hx1 = sample_height(spec, local_x + eps, local_z);
    let hz0 = sample_height(spec, local_x, local_z - eps);
    let hz1 = sample_height(spec, local_x, local_z + eps);
    Vec3::new(hx0 - hx1, 2.0 * eps, hz0 - hz1).normalize_or(Vec3::Y)
}

pub(crate) fn fbm2(x: f32, z: f32, seed: i32, octaves: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut freq = 1.0f32;
    let mut norm = 0.0f32;
    for oct in 0..octaves.clamp(1, 8) {
        sum += amp * value_noise2(x * freq, z * freq, seed.wrapping_add((oct as i32) * 101));
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    if norm > 0.0 {
        sum / norm
    } else {
        0.0
    }
}

fn value_noise2(x: f32, z: f32, seed: i32) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fz = z - iz as f32;
    let u = fx * fx * (3.0 - 2.0 * fx);
    let v = fz * fz * (3.0 - 2.0 * fz);
    let n00 = hash2(seed, ix, iz);
    let n10 = hash2(seed, ix + 1, iz);
    let n01 = hash2(seed, ix, iz + 1);
    let n11 = hash2(seed, ix + 1, iz + 1);
    let nx0 = n00 + (n10 - n00) * u;
    let nx1 = n01 + (n11 - n01) * u;
    nx0 + (nx1 - nx0) * v
}

fn hash2(seed: i32, x: i32, z: i32) -> f32 {
    let mut h = (seed as u32)
        ^ (x as u32).wrapping_mul(0x27D4_EB2D)
        ^ (z as u32).wrapping_mul(0x1656_67B1);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

fn slab_interval(
    origin: Vec3,
    dir: Vec3,
    min: Vec3,
    max: Vec3,
    mut near: f32,
    mut far: f32,
) -> Option<(f32, f32)> {
    for axis in 0..3 {
        if dir[axis].abs() <= 1e-12 {
            if origin[axis] < min[axis] || origin[axis] > max[axis] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / dir[axis];
        let a = (min[axis] - origin[axis]) * inv;
        let b = (max[axis] - origin[axis]) * inv;
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return None;
        }
    }
    Some((near, far))
}

fn intersect_triangle(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<(f32, Vec3)> {
    let ab = b - a;
    let ac = c - a;
    let pvec = dir.cross(ac);
    let det = ab.dot(pvec);
    if det.abs() <= 1e-10 || !det.is_finite() {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - a;
    let u = tvec.dot(pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = tvec.cross(ab);
    let v = dir.dot(qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = ac.dot(qvec) * inv_det;
    let n = ab.cross(ac).normalize_or(Vec3::Y);
    Some((t, n))
}
