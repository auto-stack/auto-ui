//! W3-1 Voxel chunk with Greedy Meshing, 3-neighbor corner Voxel AO, and 3D DDA raycasting
//! (`age3d.large-scene-perf.v1`).

use std::sync::Arc;

use glam::{Mat4, Vec3};
use sha2::{Digest, Sha256};

use crate::assets::textured::{MeshVisual, Sampling};
use crate::assets::{MaterialDef, MeshData, ModelData};

use super::lighting_env::{InstancedLitBatch, InstancedLitItem, LightingEnvError};
use super::terrain::fbm2;

pub const MAX_VOXEL_CHUNK_DIM: u32 = 32;
pub const MAX_VOXEL_CHUNK_CELLS: usize = 32_768;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoxelPreset {
    Hills,
    Arch,
    Flat,
    Empty,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VoxelChunkSpec {
    pub dim_x: u32,
    pub dim_y: u32,
    pub dim_z: u32,
    pub voxel_size: f32,
    pub position: [f32; 3],
    pub preset: VoxelPreset,
    pub greedy: bool,
    pub ao_strength: f32,
    pub seed: i32,
    pub pickable: bool,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct VoxelMeshStats {
    pub id: String,
    pub solid_voxels: usize,
    pub naive_quads: usize,
    pub emitted_quads: usize,
    pub reduction_ratio: f32,
    pub triangles: usize,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct VoxelHit {
    pub voxel: [u32; 3],
    pub normal: [i32; 3],
    pub block: u8,
    pub point: [f32; 3],
    pub distance: f32,
}

#[derive(Clone)]
pub struct VoxelChunk {
    pub id: String,
    pub spec: VoxelChunkSpec,
    pub mesh_key: (String, String),
    blocks: Vec<u8>,
    pub model: Arc<ModelData>,
    pub stats: VoxelMeshStats,
}

impl VoxelChunk {
    pub fn build(id: impl Into<String>, spec: VoxelChunkSpec) -> Result<Self, LightingEnvError> {
        let id = id.into();
        if !(1..=MAX_VOXEL_CHUNK_DIM).contains(&spec.dim_x)
            || !(1..=MAX_VOXEL_CHUNK_DIM).contains(&spec.dim_y)
            || !(1..=MAX_VOXEL_CHUNK_DIM).contains(&spec.dim_z)
        {
            return Err(LightingEnvError::Budget(
                "voxelChunk3d dimensions must be in [1, 32]",
            ));
        }
        let cells = spec.dim_x as usize * spec.dim_y as usize * spec.dim_z as usize;
        if cells > MAX_VOXEL_CHUNK_CELLS {
            return Err(LightingEnvError::Budget(
                "voxelChunk3d total cell count exceeds 32768",
            ));
        }
        if !spec.voxel_size.is_finite()
            || spec.voxel_size <= 0.0
            || !(0.0..=1.0).contains(&spec.ao_strength)
        {
            return Err(LightingEnvError::Invalid("invalid voxelChunk3d parameters"));
        }

        let mut blocks = vec![0u8; cells];
        for y in 0..spec.dim_y {
            for z in 0..spec.dim_z {
                for x in 0..spec.dim_x {
                    let block = match spec.preset {
                        VoxelPreset::Empty => 0,
                        VoxelPreset::Flat => {
                            if y <= (spec.dim_y / 4).max(1) {
                                if y == (spec.dim_y / 4).max(1) { 1 } else { 2 }
                            } else {
                                0
                            }
                        }
                        VoxelPreset::Hills => {
                            let h_norm = fbm2(x as f32 * 0.14, z as f32 * 0.14, spec.seed, 3);
                            let col_h = ((h_norm * (spec.dim_y as f32 * 0.78)).round() as u32).max(1);
                            if y < col_h {
                                if y + 1 == col_h { 1 } else { 2 }
                            } else {
                                0
                            }
                        }
                        VoxelPreset::Arch => {
                            let cx = x as f32 - (spec.dim_x as f32 - 1.0) * 0.5;
                            let cz = z as f32 - (spec.dim_z as f32 - 1.0) * 0.5;
                            let base_h = (spec.dim_y / 4).max(2);
                            let arch_span = cx.abs() < (spec.dim_x as f32 * 0.28)
                                && cz.abs() < (spec.dim_z as f32 * 0.28)
                                && y >= base_h
                                && y < spec.dim_y.saturating_sub(2);
                            if y < base_h {
                                2
                            } else if !arch_span
                                && (cx.abs() < spec.dim_x as f32 * 0.36 && cz.abs() < spec.dim_z as f32 * 0.18)
                                && y < spec.dim_y - 1
                            {
                                3
                            } else {
                                0
                            }
                        }
                    };
                    blocks[index_of(x, y, z, spec.dim_x, spec.dim_y)] = block;
                }
            }
        }
        let empty = Arc::new(empty_voxel_model(&id));
        let mut chunk = Self {
            id: id.clone(),
            spec,
            mesh_key: (empty.source_sha256.clone(), empty.meshes[0].name.clone()),
            blocks,
            model: empty,
            stats: VoxelMeshStats {
                id,
                solid_voxels: 0,
                naive_quads: 0,
                emitted_quads: 0,
                reduction_ratio: 0.0,
                triangles: 0,
            },
        };
        chunk.rebuild_mesh();
        Ok(chunk)
    }

    pub fn get_voxel(&self, x: i32, y: i32, z: i32) -> u8 {
        if x < 0
            || y < 0
            || z < 0
            || x >= self.spec.dim_x as i32
            || y >= self.spec.dim_y as i32
            || z >= self.spec.dim_z as i32
        {
            return 0;
        }
        self.blocks[index_of(x as u32, y as u32, z as u32, self.spec.dim_x, self.spec.dim_y)]
    }

    pub fn set_voxel(&mut self, x: u32, y: u32, z: u32, block: u8) -> Result<bool, LightingEnvError> {
        if x >= self.spec.dim_x || y >= self.spec.dim_y || z >= self.spec.dim_z {
            return Err(LightingEnvError::Invalid("voxel coordinates out of chunk bounds"));
        }
        let idx = index_of(x, y, z, self.spec.dim_x, self.spec.dim_y);
        let changed = self.blocks[idx] != block;
        self.blocks[idx] = block;
        if changed {
            self.rebuild_mesh();
        }
        Ok(changed)
    }

    pub fn rebuild_mesh(&mut self) {
        let sx = self.spec.dim_x as i32;
        let sy = self.spec.dim_y as i32;
        let sz = self.spec.dim_z as i32;
        let vs = self.spec.voxel_size;
        let solid_voxels = self.blocks.iter().filter(|&&b| b != 0).count();

        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut uvs = Vec::new();
        let mut colors = Vec::new();
        let mut indices = Vec::new();
        let mut naive_quads = 0usize;
        let mut emitted_quads = 0usize;

        // Six axis-aligned face directions: (axis, sign, u_axis, v_axis, normal)
        let dirs: [(usize, i32, usize, usize, [f32; 3]); 6] = [
            (0, 1, 2, 1, [1.0, 0.0, 0.0]),
            (0, -1, 2, 1, [-1.0, 0.0, 0.0]),
            (1, 1, 0, 2, [0.0, 1.0, 0.0]),
            (1, -1, 0, 2, [0.0, -1.0, 0.0]),
            (2, 1, 0, 1, [0.0, 0.0, 1.0]),
            (2, -1, 0, 1, [0.0, 0.0, -1.0]),
        ];
        let dims = [sx, sy, sz];

        for &(axis, sign, u_ax, v_ax, nrm) in &dirs {
            let d_len = dims[axis];
            let u_len = dims[u_ax] as usize;
            let v_len = dims[v_ax] as usize;
            let mut mask: Vec<Option<(u8, [u8; 4])>> = vec![None; u_len * v_len];

            for d in 0..d_len {
                mask.fill(None);
                for v in 0..v_len {
                    for u in 0..u_len {
                        let mut p = [0i32; 3];
                        p[axis] = d;
                        p[u_ax] = u as i32;
                        p[v_ax] = v as i32;
                        let block = self.get_voxel(p[0], p[1], p[2]);
                        if block == 0 {
                            continue;
                        }
                        let mut nb = p;
                        nb[axis] += sign;
                        if self.get_voxel(nb[0], nb[1], nb[2]) != 0 {
                            continue;
                        }
                        naive_quads += 1;
                        let ao = self.face_ao(nb, u_ax, v_ax);
                        mask[v * u_len + u] = Some((block, ao));
                    }
                }

                for v in 0..v_len {
                    let mut u = 0usize;
                    while u < u_len {
                        let Some(cell) = mask[v * u_len + u] else {
                            u += 1;
                            continue;
                        };
                        let (w, h) = if self.spec.greedy {
                            let mut w = 1usize;
                            while u + w < u_len && mask[v * u_len + u + w] == Some(cell) {
                                w += 1;
                            }
                            let mut h = 1usize;
                            'grow_h: while v + h < v_len {
                                for k in 0..w {
                                    if mask[(v + h) * u_len + u + k] != Some(cell) {
                                        break 'grow_h;
                                    }
                                }
                                h += 1;
                            }
                            for dv in 0..h {
                                for du in 0..w {
                                    mask[(v + dv) * u_len + u + du] = None;
                                }
                            }
                            (w, h)
                        } else {
                            mask[v * u_len + u] = None;
                            (1, 1)
                        };

                        let slice_plane = (d + if sign > 0 { 1 } else { 0 }) as f32 * vs;
                        let mut p00 = [0.0f32; 3];
                        p00[axis] = slice_plane;
                        p00[u_ax] = u as f32 * vs;
                        p00[v_ax] = v as f32 * vs;

                        let mut du_vec = [0.0f32; 3];
                        du_vec[u_ax] = w as f32 * vs;
                        let mut dv_vec = [0.0f32; 3];
                        dv_vec[v_ax] = h as f32 * vs;

                        let p10 = [p00[0] + du_vec[0], p00[1] + du_vec[1], p00[2] + du_vec[2]];
                        let p11 = [p10[0] + dv_vec[0], p10[1] + dv_vec[1], p10[2] + dv_vec[2]];
                        let p01 = [p00[0] + dv_vec[0], p00[1] + dv_vec[1], p00[2] + dv_vec[2]];

                        let base_col = block_color(cell.0);
                        let ao_vals = cell.1.map(|level| {
                            1.0 - (3 - level) as f32 * (self.spec.ao_strength / 3.0)
                        });
                        let base_v = positions.len() as u32;
                        positions.extend_from_slice(&[p00, p10, p11, p01]);
                        normals.extend_from_slice(&[nrm; 4]);
                        uvs.extend_from_slice(&[
                            [0.0, 0.0],
                            [w as f32, 0.0],
                            [w as f32, h as f32],
                            [0.0, h as f32],
                        ]);
                        for &ao in &ao_vals {
                            colors.push([
                                base_col[0] * ao,
                                base_col[1] * ao,
                                base_col[2] * ao,
                                1.0,
                            ]);
                        }
                        // Ensure CCW winding facing `nrm` and flip diagonal when needed for AO.
                        let edge_u = Vec3::from_array(du_vec);
                        let edge_v = Vec3::from_array(dv_vec);
                        let ccw_matches = edge_u.cross(edge_v).dot(Vec3::from_array(nrm)) > 0.0;
                        let flip = ao_vals[0] + ao_vals[2] < ao_vals[1] + ao_vals[3];
                        let quad = match (ccw_matches, flip) {
                            (true, false) => [base_v, base_v + 1, base_v + 2, base_v, base_v + 2, base_v + 3],
                            (true, true) => [base_v + 1, base_v + 2, base_v + 3, base_v + 1, base_v + 3, base_v],
                            (false, false) => [base_v, base_v + 2, base_v + 1, base_v, base_v + 3, base_v + 2],
                            (false, true) => [base_v + 1, base_v + 3, base_v + 2, base_v + 1, base_v, base_v + 3],
                        };
                        indices.extend_from_slice(&quad);
                        emitted_quads += 1;
                        u += w;
                    }
                }
            }
        }

        let triangles = indices.len() / 3;
        let reduction_ratio = if naive_quads > 0 {
            1.0 - (emitted_quads as f32 / naive_quads as f32)
        } else {
            0.0
        };
        let material = MaterialDef {
            name: format!("{}_mat", self.id),
            base_color: [1.0; 4],
            metallic: 0.05,
            roughness: 0.82,
        };
        let mut hasher = Sha256::new();
        hasher.update(self.id.as_bytes());
        hasher.update(&self.blocks);
        hasher.update([u8::from(self.spec.greedy)]);
        hasher.update(self.spec.ao_strength.to_le_bytes());
        let source_sha256 = format!("{:x}", hasher.finalize());
        if positions.is_empty() {
            let empty = empty_voxel_model(&self.id);
            self.mesh_key = (empty.source_sha256.clone(), empty.meshes[0].name.clone());
            self.model = Arc::new(empty);
        } else {
            let mesh_name = format!("{}_voxel", self.id);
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
            self.mesh_key = (source_sha256.clone(), mesh_name);
            self.model = Arc::new(ModelData {
                source_sha256,
                meshes: vec![mesh],
            });
        }
        self.stats = VoxelMeshStats {
            id: self.id.clone(),
            solid_voxels,
            naive_quads,
            emitted_quads,
            reduction_ratio,
            triangles,
        };
    }

    fn face_ao(&self, air_cell: [i32; 3], u_ax: usize, v_ax: usize) -> [u8; 4] {
        let sample = |su: i32, sv: i32| -> bool {
            let mut p = air_cell;
            p[u_ax] += su;
            p[v_ax] += sv;
            self.get_voxel(p[0], p[1], p[2]) != 0
        };
        let corner = |su: i32, sv: i32| -> u8 {
            let s1 = sample(su, 0);
            let s2 = sample(0, sv);
            let c = sample(su, sv);
            if s1 && s2 {
                0
            } else {
                3 - (u8::from(s1) + u8::from(s2) + u8::from(c))
            }
        };
        [corner(-1, -1), corner(1, -1), corner(1, 1), corner(-1, 1)]
    }

    pub fn batch(&self) -> Result<InstancedLitBatch, LightingEnvError> {
        let model = Mat4::from_translation(Vec3::from_array(self.spec.position));
        let item = InstancedLitItem::admit(model, [1.0; 4], 0.05, 0.82, [0.0; 3])?;
        InstancedLitBatch::admit(self.mesh_key.clone(), vec![item])
    }

    /// 3D Amanatides-Woo DDA traversal against solid voxels in this chunk.
    pub fn raycast(&self, origin: Vec3, dir: Vec3, near: f32, far: f32) -> Option<VoxelHit> {
        let vs = self.spec.voxel_size;
        let offset = Vec3::from_array(self.spec.position);
        let min = offset;
        let max = offset
            + Vec3::new(
                self.spec.dim_x as f32 * vs,
                self.spec.dim_y as f32 * vs,
                self.spec.dim_z as f32 * vs,
            );
        let (t_enter, t_exit) = slab(origin, dir, min, max, near, far)?;
        let start = origin + dir * (t_enter + 1e-5) - offset;
        let mut x = (start.x / vs).floor() as i32;
        let mut y = (start.y / vs).floor() as i32;
        let mut z = (start.z / vs).floor() as i32;
        let step_x = if dir.x >= 0.0 { 1 } else { -1 };
        let step_y = if dir.y >= 0.0 { 1 } else { -1 };
        let step_z = if dir.z >= 0.0 { 1 } else { -1 };

        let next_boundary = |cell: i32, step: i32, orig: f32, d: f32| -> (f32, f32) {
            if d.abs() <= 1e-12 {
                (f32::INFINITY, f32::INFINITY)
            } else {
                let bound = (cell + i32::from(step > 0)) as f32 * vs;
                ((bound - orig) / d, vs / d.abs())
            }
        };
        let local_orig = origin - offset;
        let (mut t_max_x, dt_x) = next_boundary(x, step_x, local_orig.x, dir.x);
        let (mut t_max_y, dt_y) = next_boundary(y, step_y, local_orig.y, dir.y);
        let (mut t_max_z, dt_z) = next_boundary(z, step_z, local_orig.z, dir.z);

        let mut hit_normal = [0i32; 3];
        let mut t = t_enter;
        let limit = (self.spec.dim_x + self.spec.dim_y + self.spec.dim_z) as usize * 3;
        for _ in 0..limit {
            if x >= 0
                && y >= 0
                && z >= 0
                && x < self.spec.dim_x as i32
                && y < self.spec.dim_y as i32
                && z < self.spec.dim_z as i32
            {
                let block = self.get_voxel(x, y, z);
                if block != 0 {
                    let point = origin + dir * t;
                    return Some(VoxelHit {
                        voxel: [x as u32, y as u32, z as u32],
                        normal: hit_normal,
                        block,
                        point: point.to_array(),
                        distance: t,
                    });
                }
            }
            if t > t_exit {
                break;
            }
            if t_max_x < t_max_y && t_max_x < t_max_z {
                t = t_max_x;
                t_max_x += dt_x;
                x += step_x;
                hit_normal = [-step_x, 0, 0];
            } else if t_max_y < t_max_z {
                t = t_max_y;
                t_max_y += dt_y;
                y += step_y;
                hit_normal = [0, -step_y, 0];
            } else {
                t = t_max_z;
                t_max_z += dt_z;
                z += step_z;
                hit_normal = [0, 0, -step_z];
            }
        }
        None
    }
}

fn index_of(x: u32, y: u32, z: u32, dx: u32, dy: u32) -> usize {
    (z as usize * dy as usize + y as usize) * dx as usize + x as usize
}

fn block_color(block: u8) -> [f32; 3] {
    match block {
        1 => [0.34, 0.68, 0.30],
        2 => [0.50, 0.44, 0.36],
        3 => [0.76, 0.66, 0.44],
        4 => [0.28, 0.62, 0.88],
        _ => [0.85, 0.42, 0.24],
    }
}

fn empty_voxel_model(id: &str) -> ModelData {
    let name = format!("{id}_empty");
    ModelData {
        source_sha256: format!("empty_voxel_{id}"),
        meshes: vec![MeshData {
            name: name.clone(),
            positions: vec![[0.0; 3], [0.0; 3], [0.0; 3]],
            normals: vec![[0.0, 1.0, 0.0]; 3],
            indices: vec![0, 1, 2],
            material: MaterialDef {
                name,
                base_color: [0.0; 4],
                metallic: 0.0,
                roughness: 1.0,
            },
            visual: None,
        }],
    }
}

fn slab(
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
