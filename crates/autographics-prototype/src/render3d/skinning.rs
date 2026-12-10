//! Retained deformation attributes and per-frame joint palettes for the lighting pass.

use std::sync::Arc;

use glam::Mat4;

use crate::assets::glb::{DeformPrimitive, MAX_MORPH_TARGETS, MAX_SKIN_JOINTS};
use crate::renderer::UploadCounters;

use super::lighting_env::LightingEnvError;

const RECORD_ROWS: usize = 3;
const ROW_BYTES: usize = 16;

#[derive(Debug, Clone, PartialEq)]
pub struct DeformDraw {
    geometry: Arc<DeformPrimitive>,
    palette: Vec<Mat4>,
    weights: Vec<f32>,
}

impl DeformDraw {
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
        let mut vertex_rows = 0usize;
        for draw in draws {
            let Some(draw) = draw else {
                indices.push(None);
                continue;
            };
            let base = if let Some((_, base)) = geometry
                .iter()
                .find(|(entry, _)| Arc::ptr_eq(entry, &draw.geometry))
            {
                *base
            } else {
                let base = vertex_rows;
                let stride = 2 + draw.geometry.targets.len() * 2;
                vertex_rows = draw
                    .geometry
                    .vertex_count
                    .checked_mul(stride)
                    .and_then(|rows| rows.checked_add(vertex_rows))
                    .ok_or(LightingEnvError::Budget(
                        "deformation.geometry: vertex row count overflow",
                    ))?;
                geometry.push((Arc::clone(&draw.geometry), base));
                base
            };
            indices.push(Some((inputs.len() * RECORD_ROWS) as u32));
            inputs.push((draw, base));
        }
        if inputs.is_empty() {
            return Ok((indices, false));
        }
        let limit = u64::from(device.limits().max_storage_buffer_binding_size)
            .min(device.limits().max_buffer_size);
        let pose_rows = inputs.len() * RECORD_ROWS
            + inputs
                .iter()
                .map(|(draw, _)| draw.palette.len() * 4)
                .sum::<usize>();
        let geometry_size = checked_bytes(vertex_rows, limit)?;
        let pose_size = checked_bytes(pose_rows, limit)?;
        let rewrite_geometry = geometry.len() != self.geometry.len()
            || geometry
                .iter()
                .zip(&self.geometry)
                .any(|((a, _), (b, _))| !Arc::ptr_eq(a, b));
        let static_bytes = if rewrite_geometry {
            Some(pack_geometry(&geometry, geometry_size as usize)?)
        } else {
            None
        };
        let mut pose_bytes = Vec::with_capacity(pose_size as usize);
        let mut palette_base = inputs.len() * RECORD_ROWS;
        for (draw, geometry_base) in &inputs {
            let dimensions = [
                *geometry_base as f32,
                palette_base as f32,
                draw.palette.len() as f32,
                draw.weights.len() as f32,
            ];
            push_row(&mut pose_bytes, dimensions);
            let mut weights = [0.0; MAX_MORPH_TARGETS];
            weights[..draw.weights.len()].copy_from_slice(&draw.weights);
            let [a, b, c, d, e, f, g, h] = weights;
            push_row(&mut pose_bytes, [a, b, c, d]);
            push_row(&mut pose_bytes, [e, f, g, h]);
            palette_base += draw.palette.len() * 4;
        }
        for (draw, _) in inputs {
            for matrix in &draw.palette {
                for row in matrix.to_cols_array_2d() {
                    push_row(&mut pose_bytes, row);
                }
            }
        }

        let mut replace = false;
        if let Some(bytes) = static_bytes {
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

fn pack_geometry(
    geometry: &[(Arc<DeformPrimitive>, usize)],
    bytes: usize,
) -> Result<Vec<u8>, LightingEnvError> {
    let mut packed = Vec::with_capacity(bytes);
    for (entry, _) in geometry {
        if entry.vertex_count == 0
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
        for i in 0..entry.vertex_count {
            if let Some(items) = &entry.influences {
                let item = items[i];
                push_row(&mut packed, item.joints.map(f32::from));
                push_row(&mut packed, item.weights);
            } else {
                push_row(&mut packed, [0.0; 4]);
                push_row(&mut packed, [0.0; 4]);
            }
            for target in &entry.targets {
                for layer in [&target.positions, &target.normals] {
                    let [x, y, z] = layer.as_ref().map_or([0.0; 3], |deltas| deltas[i]);
                    push_row(&mut packed, [x, y, z, 0.0]);
                }
            }
        }
    }
    Ok(packed)
}

fn push_row(bytes: &mut Vec<u8>, row: [f32; 4]) {
    for component in row {
        bytes.extend_from_slice(&component.to_le_bytes());
    }
}
