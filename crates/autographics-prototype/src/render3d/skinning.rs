//! Retained deformation attributes and per-frame joint palettes for the lighting pass.

use std::sync::Arc;

use glam::Mat4;

use crate::assets::glb::{DeformPrimitive, MAX_MORPH_TARGETS, MAX_SKIN_JOINTS};
use crate::renderer::UploadCounters;

use super::lighting_env::LightingEnvError;

const RECORD_ROWS: usize = 1 + MAX_MORPH_TARGETS.div_ceil(4) + 2;
const ROW_BYTES: usize = 16;
// Keep in sync with deform_vertex in skinning.wgsl.
const DENSE_TARGETS: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct DeformDraw {
    geometry: Arc<DeformPrimitive>,
    palette: Vec<Mat4>,
    weights: Vec<f32>,
    patches: [Option<(usize, Arc<Vec<[[f32; 3]; 2]>>)>; 2],
}

impl DeformDraw {
    /// Per-instance, post-skin mesh-local positions and normals. The rest
    /// geometry remains shared even when two actors have different wind.
    pub fn patch(&self, index: usize) -> Option<(usize, &[[[f32; 3]; 2]])> {
        self.patches
            .get(index)?
            .as_ref()
            .map(|(i, rows)| (*i, rows.as_slice()))
    }
    pub(crate) fn set_patch(
        &mut self,
        slot: usize,
        first: usize,
        values: Vec<[[f32; 3]; 2]>,
    ) -> Result<(), String> {
        if slot >= 2
            || first > self.geometry.vertex_count
            || values.len() > self.geometry.vertex_count - first
            || values.iter().flatten().flatten().any(|v| !v.is_finite())
        {
            return Err("invalid secondary surface range or coordinates".into());
        }
        self.patches[slot] = (!values.is_empty()).then(|| (first, Arc::new(values)));
        Ok(())
    }
    pub fn morph_weights(&self) -> &[f32] {
        &self.weights
    }

    pub fn geometry(&self) -> &DeformPrimitive {
        &self.geometry
    }

    pub fn admit(
        geometry: Arc<DeformPrimitive>,
        palette: Vec<Mat4>,
        weights: Vec<f32>,
    ) -> Result<Self, LightingEnvError> {
        if palette.len() > MAX_SKIN_JOINTS
            || !palette.iter().all(|matrix| matrix.is_finite())
            || (!palette.is_empty() && geometry.influences.is_none())
            || geometry.targets.len() > MAX_MORPH_TARGETS
            || weights.len() != geometry.targets.len()
            || !weights.iter().all(|weight| weight.is_finite())
        {
            return Err(LightingEnvError::Invalid(
                "deformation.draw: invalid palette or Morph Target weights",
            ));
        }
        Ok(Self {
            geometry,
            palette,
            weights,
            patches: [None, None],
        })
    }
}

pub(super) struct SkinningGpu {
    pub vertices: wgpu::Buffer,
    pub poses: wgpu::Buffer,
    geometry: Vec<(Arc<DeformPrimitive>, usize)>,
}

impl SkinningGpu {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        Self {
            vertices: storage(
                device,
                "agp3d static deformation vertices",
                ROW_BYTES as u64,
            ),
            poses: storage(
                device,
                "agp3d dynamic deformation draws and poses",
                ROW_BYTES as u64,
            ),
            geometry: Vec::new(),
        }
    }

    pub(super) fn buffer_bytes(&self) -> u64 {
        self.vertices.size() + self.poses.size()
    }

    pub(super) fn stage<'a>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        draws: impl Iterator<Item = Option<&'a DeformDraw>>,
        uploads: &UploadCounters,
    ) -> Result<(Vec<Option<u32>>, bool), LightingEnvError> {
        let mut inputs = Vec::new();
        let mut indices = Vec::new();
        let mut geometry = Vec::<(Arc<DeformPrimitive>, usize)>::new();
        for draw in draws {
            let Some(draw) = draw else {
                indices.push(None);
                continue;
            };
            let slot = if let Some(slot) = geometry
                .iter()
                .position(|(entry, _)| Arc::ptr_eq(entry, &draw.geometry))
            {
                slot
            } else {
                geometry.push((Arc::clone(&draw.geometry), 0));
                geometry.len() - 1
            };
            indices.push(Some((inputs.len() * RECORD_ROWS) as u32));
            inputs.push((draw, slot));
        }
        if inputs.is_empty() {
            return Ok((indices, false));
        }
        let limit = u64::from(device.limits().max_storage_buffer_binding_size)
            .min(device.limits().max_buffer_size);
        let pose_rows = inputs.len() * RECORD_ROWS
            + inputs
                .iter()
                .map(|(draw, _)| {
                    draw.palette.len() * 4
                        + draw
                            .patches
                            .iter()
                            .flatten()
                            .map(|(_, v)| 2 * v.len())
                            .sum::<usize>()
                })
                .sum::<usize>();
        let pose_size = checked_bytes(pose_rows, limit)?;
        let rewrite_geometry = !reuse_geometry(&mut geometry, &self.geometry);
        let static_bytes = if rewrite_geometry {
            Some(pack_geometry(&mut geometry, limit)?)
        } else {
            None
        };
        let mut pose_bytes = Vec::with_capacity(pose_size as usize);
        let mut palette_base = inputs.len() * RECORD_ROWS;
        for (draw, slot) in &inputs {
            let dimensions = [
                geometry[*slot].1 as f32,
                palette_base as f32,
                draw.palette.len() as f32,
                draw.weights.len() as f32,
            ];
            push_row(&mut pose_bytes, dimensions);
            let mut weights = [0.0; MAX_MORPH_TARGETS];
            weights[..draw.weights.len()].copy_from_slice(&draw.weights);
            for row in weights.chunks_exact(4) {
                push_row(&mut pose_bytes, [row[0], row[1], row[2], row[3]]);
            }
            palette_base += draw.palette.len() * 4;
            for patch in &draw.patches {
                if let Some((first, rows)) = patch {
                    push_row(
                        &mut pose_bytes,
                        [*first as f32, rows.len() as f32, palette_base as f32, 0.],
                    );
                    palette_base += rows.len() * 2;
                } else {
                    push_row(&mut pose_bytes, [0.; 4]);
                }
            }
        }
        for (draw, _) in inputs {
            for matrix in &draw.palette {
                for row in matrix.to_cols_array_2d() {
                    push_row(&mut pose_bytes, row);
                }
            }
            for (_, rows) in draw.patches.iter().flatten() {
                for row in rows.iter().flatten() {
                    push_row(&mut pose_bytes, [row[0], row[1], row[2], 0.]);
                }
            }
        }
        debug_assert_eq!(pose_bytes.len(), pose_size as usize);

        let mut replace = false;
        if let Some(bytes) = static_bytes {
            let geometry_size = bytes.len() as u64;
            if self.vertices.size() < geometry_size {
                self.vertices = storage(device, "agp3d static deformation vertices", geometry_size);
                replace = true;
            }
            if !bytes.is_empty() {
                queue.write_buffer(&self.vertices, 0, &bytes);
                uploads.record(bytes.len() as u64);
            }
            self.geometry = geometry;
        }
        if self.poses.size() < pose_size {
            self.poses = storage(
                device,
                "agp3d dynamic deformation draws and poses",
                pose_size,
            );
            replace = true;
        }
        queue.write_buffer(&self.poses, 0, &pose_bytes);
        uploads.record(pose_bytes.len() as u64);
        Ok((indices, replace))
    }
}

fn storage(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn checked_bytes(rows: usize, limit: u64) -> Result<u64, LightingEnvError> {
    rows.checked_mul(ROW_BYTES)
        .and_then(|bytes| u64::try_from(bytes).ok())
        .filter(|bytes| *bytes <= limit && rows < 1 << 24)
        .ok_or(LightingEnvError::Budget(
            "deformation.gpu: storage binding exceeds the device limit",
        ))
}

// Sparse offsets persist with the retained Arc set. Pose changes and draw
// reordering reuse the existing payload without traversing vertex rows.
fn reuse_geometry(
    incoming: &mut [(Arc<DeformPrimitive>, usize)],
    retained: &[(Arc<DeformPrimitive>, usize)],
) -> bool {
    if incoming.len() != retained.len() {
        return false;
    }
    for (slot, (entry, base)) in incoming.iter_mut().enumerate() {
        if Arc::ptr_eq(entry, &retained[slot].0) {
            *base = retained[slot].1;
        } else if let Some((_, offset)) = retained.iter().find(|(v, _)| Arc::ptr_eq(entry, v)) {
            *base = *offset;
        } else {
            return false;
        }
    }
    true
}

fn pack_geometry(
    geometry: &mut [(Arc<DeformPrimitive>, usize)],
    limit: u64,
) -> Result<Vec<u8>, LightingEnvError> {
    let mut packed = Vec::new();
    for (entry, base) in geometry {
        if entry.vertex_count == 0
            || entry.targets.len() > MAX_MORPH_TARGETS
            || entry
                .influences
                .as_ref()
                .is_some_and(|items| items.len() != entry.vertex_count)
            || entry.targets.iter().any(|target| {
                [&target.positions, &target.normals]
                    .into_iter()
                    .flatten()
                    .any(|deltas| deltas.len() != entry.vertex_count)
            })
        {
            return Err(LightingEnvError::Invalid(
                "deformation.geometry: mismatched vertex attributes",
            ));
        }
        *base = packed.len() / ROW_BYTES;
        let sparse = entry.targets.len() > DENSE_TARGETS;
        let stride = if sparse {
            3
        } else {
            2 + 2 * entry.targets.len()
        };
        let end = entry
            .vertex_count
            .checked_mul(stride)
            .and_then(|rows| rows.checked_add(*base))
            .ok_or(LightingEnvError::Budget(
                "deformation.geometry: vertex row count overflow",
            ))?;
        let end = checked_bytes(end, limit)? as usize;
        packed.reserve(end - packed.len());
        // Sparse mode leaves room for an offset/count row beside each
        // joint pair. The payload follows the complete mesh header.
        let mut payload = Vec::new();
        for i in 0..entry.vertex_count {
            if let Some(items) = &entry.influences {
                let item = items[i];
                push_row(&mut packed, item.joints.map(f32::from));
                push_row(&mut packed, item.weights);
            } else {
                push_row(&mut packed, [0.0; 4]);
                push_row(&mut packed, [0.0; 4]);
            }
            if sparse {
                let start = (end + payload.len()) / ROW_BYTES;
                let mut count = 0usize;
                for (channel, target) in entry.targets.iter().enumerate() {
                    let p = target.positions.as_ref().map_or([0.; 3], |v| v[i]);
                    let n = target.normals.as_ref().map_or([0.; 3], |v| v[i]);
                    if p == [0.; 3] && n == [0.; 3] {
                        continue;
                    }
                    count += 1;
                    checked_bytes(start + 2 * count, limit)?;
                    push_row(&mut payload, [p[0], p[1], p[2], channel as f32]);
                    push_row(&mut payload, [n[0], n[1], n[2], 0.]);
                }
                push_row(&mut packed, [start as f32, count as f32, 0., 0.]);
            } else {
                for target in &entry.targets {
                    for layer in [&target.positions, &target.normals] {
                        let [x, y, z] = layer.as_ref().map_or([0.0; 3], |deltas| deltas[i]);
                        push_row(&mut packed, [x, y, z, 0.0]);
                    }
                }
            }
        }
        debug_assert_eq!(packed.len(), end);
        packed.append(&mut payload);
    }
    Ok(packed)
}

fn push_row(bytes: &mut Vec<u8>, row: [f32; 4]) {
    for component in row {
        bytes.extend_from_slice(&component.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::glb::{MorphTarget, VertexInfluence};

    fn mesh(vertices: usize, channels: usize) -> DeformPrimitive {
        DeformPrimitive {
            vertex_count: vertices,
            influences: Some(vec![
                VertexInfluence {
                    joints: [3, 2, 0, 0],
                    weights: [0.8, 0.2, 0., 0.]
                };
                vertices
            ]),
            targets: vec![
                MorphTarget {
                    positions: Some(vec![[0.; 3]; vertices]),
                    normals: None
                };
                channels
            ],
        }
    }

    fn row(bytes: &[u8], index: usize) -> [f32; 4] {
        std::array::from_fn(|k| {
            let i = index * ROW_BYTES + k * 4;
            f32::from_le_bytes(bytes[i..i + 4].try_into().unwrap())
        })
    }

    #[test]
    fn sparse_payload_preserves_dense_neighbors_and_normal_only_channels() {
        let mut p2 = mesh(1, 3);
        p2.targets[2].positions = Some(vec![[0., 2., 0.]]);
        let p2 = Arc::new(p2);
        let mut p3 = mesh(3, 16);
        p3.targets[0].positions.as_mut().unwrap()[0] = [1., 0., 0.];
        p3.targets[15] = MorphTarget {
            positions: None,
            normals: Some(vec![[0., 0.5, 0.], [0.; 3], [0.; 3]]),
        };
        p3.targets[11].positions.as_mut().unwrap()[2] = [0., 0., -0.5];
        p3.targets[11].normals = Some(vec![[0.; 3], [0.; 3], [0., 1., 0.]]);
        let mut meshes = vec![(p2.clone(), 0), (Arc::new(p3), 0), (p2, 0)];
        let data = pack_geometry(&mut meshes, 31 * 16).unwrap();
        assert_eq!(data.len(), 31 * 16);
        assert_eq!((meshes[0].1, meshes[1].1, meshes[2].1), (0, 8, 23));
        assert_eq!(row(&data, 6), [0., 2., 0., 0.]);
        assert_eq!(row(&data, 8), [3., 2., 0., 0.]);
        assert_eq!(row(&data, 9), [0.8, 0.2, 0., 0.]);
        assert_eq!(row(&data, 10), [17., 2., 0., 0.]);
        assert_eq!(row(&data, 13), [21., 0., 0., 0.]);
        assert_eq!(row(&data, 16), [21., 1., 0., 0.]);
        assert_eq!(row(&data, 17), [1., 0., 0., 0.]);
        assert_eq!(row(&data, 18), [0.; 4]);
        assert_eq!(row(&data, 19), [0., 0., 0., 15.]);
        assert_eq!(row(&data, 20), [0., 0.5, 0., 0.]);
        assert_eq!(row(&data, 21), [0., 0., -0.5, 11.]);
        assert_eq!(row(&data, 22), [0., 1., 0., 0.]);
        assert_eq!(row(&data, 29), row(&data, 6));
    }

    #[test]
    fn reordered_draws_reuse_offsets_until_a_static_mesh_changes() {
        let a = Arc::new(mesh(3, 16));
        let b = Arc::new(mesh(4, 3));
        let old = [(a.clone(), 0), (b.clone(), 9)];
        let mut current = [(b, 0), (a, 0)];
        assert!(reuse_geometry(&mut current, &old));
        assert_eq!((current[0].1, current[1].1), (9, 0));
        current[0].0 = Arc::new(mesh(4, 3));
        assert!(!reuse_geometry(&mut current, &old));
    }

    #[test]
    fn sparse_payload_checks_bounds_before_upload() {
        let mut m = mesh(3, 16);
        let mut empty = [(Arc::new(m.clone()), 0)];
        assert_eq!(pack_geometry(&mut empty, 9 * 16).unwrap().len(), 9 * 16);
        m.targets[15].normals = Some(vec![[0.; 3], [0.; 3], [0., 0., 1.]]);
        assert!(pack_geometry(&mut [(Arc::new(m.clone()), 0)], 11 * 16 - 1).is_err());
        m.targets[0].positions = Some(vec![[0.; 3]; 2]);
        assert!(pack_geometry(&mut [(Arc::new(m), 0)], u64::MAX).is_err());
        let mut huge = mesh(1, 0);
        huge.influences = None;
        huge.vertex_count = usize::MAX;
        assert!(pack_geometry(&mut [(Arc::new(huge), 0)], u64::MAX).is_err());
    }
}
