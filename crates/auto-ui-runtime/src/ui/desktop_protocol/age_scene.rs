//! Versioned command for one retained, untextured AGE mesh on a surface.
use std::sync::Arc;

use super::codec::{put_bool, put_f32, put_u32, put_u64, CodecError, Reader};
use super::message::WRect;

pub const CAP_AGE_SCENE: &str = "age/static-scene/1";
pub(crate) const AGE_DISPLAY_LIST: u8 = 4;
pub(crate) const AGE_SCENE_OP: u8 = 10;
const MAX_VERTICES: usize = 1024;
const MAX_INDICES: usize = 4096;

#[derive(Debug, Clone, PartialEq)]
pub struct AgeMesh {
    pub vertices: Vec<[f32; 6]>,
    pub indices: Vec<u32>,
    pub color: [f32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgeScene {
    pub viewport: WRect,
    pub mesh_generation: u64,
    /// Absent on a camera-only update. Accepted fronts retain the resolved mesh.
    pub mesh: Option<Arc<AgeMesh>>,
    pub transform: [f32; 16],
    pub view_projection: [f32; 16],
}

fn put_values<const N: usize>(out: &mut Vec<u8>, values: [f32; N]) {
    for value in values {
        put_f32(out, value);
    }
}

fn read_values<const N: usize>(reader: &mut Reader<'_>) -> Result<[f32; N], CodecError> {
    let mut values = [0.0; N];
    for value in &mut values {
        *value = reader.f32()?;
    }
    Ok(values)
}

impl AgeMesh {
    fn encode(&self, out: &mut Vec<u8>) {
        put_u32(out, self.vertices.len() as u32);
        for vertex in &self.vertices {
            put_values(out, *vertex);
        }
        put_u32(out, self.indices.len() as u32);
        for index in &self.indices {
            put_u32(out, *index);
        }
        put_values(out, self.color);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, CodecError> {
        let vertex_count = reader.u32()? as usize;
        if vertex_count > MAX_VERTICES {
            return Err(CodecError::InvalidPayload("AGE vertex count exceeds limit"));
        }
        let vertices = (0..vertex_count)
            .map(|_| read_values(reader))
            .collect::<Result<_, _>>()?;
        let index_count = reader.u32()? as usize;
        if index_count > MAX_INDICES {
            return Err(CodecError::InvalidPayload("AGE index count exceeds limit"));
        }
        let indices = (0..index_count)
            .map(|_| reader.u32())
            .collect::<Result<_, _>>()?;
        let color = read_values(reader)?;
        Ok(Self {
            vertices,
            indices,
            color,
        })
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.vertices.is_empty()
            || self.vertices.len() > MAX_VERTICES
            || self
                .vertices
                .iter()
                .flatten()
                .any(|value| !value.is_finite())
        {
            return Err("invalid AGE vertices");
        }
        if self.indices.is_empty()
            || self.indices.len() > MAX_INDICES
            || self.indices.len() % 3 != 0
            || self
                .indices
                .iter()
                .any(|index| *index as usize >= self.vertices.len())
        {
            return Err("invalid AGE mesh indices");
        }
        if self.color.iter().any(|value| !(0.0..=1.0).contains(value)) {
            return Err("invalid AGE mesh color");
        }
        Ok(())
    }
}

impl AgeScene {
    pub(crate) fn encode(&self, out: &mut Vec<u8>) {
        self.viewport.encode(out);
        put_u64(out, self.mesh_generation);
        put_bool(out, self.mesh.is_some());
        if let Some(mesh) = &self.mesh {
            mesh.encode(out);
        }
        put_values(out, self.transform);
        put_values(out, self.view_projection);
    }

    pub(crate) fn decode(reader: &mut Reader<'_>) -> Result<Self, CodecError> {
        let viewport = WRect::decode(reader)?;
        let mesh_generation = reader.u64()?;
        let mesh = if reader.bool()? {
            Some(Arc::new(AgeMesh::decode(reader)?))
        } else {
            None
        };
        let transform = read_values(reader)?;
        let view_projection = read_values(reader)?;
        Ok(Self {
            viewport,
            mesh_generation,
            mesh,
            transform,
            view_projection,
        })
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        let r = self.viewport;
        if ![r.x, r.y, r.w, r.h].into_iter().all(f32::is_finite)
            || r.x < 0.0
            || r.y < 0.0
            || r.w < 1.0
            || r.h < 1.0
            || r.w > 4096.0
            || r.h > 4096.0
            || !(r.x + r.w).is_finite()
            || !(r.y + r.h).is_finite()
        {
            return Err("invalid AGE viewport");
        }
        if self.mesh_generation == 0 {
            return Err("invalid AGE mesh generation");
        }
        if self
            .transform
            .iter()
            .chain(&self.view_projection)
            .any(|value| !value.is_finite())
        {
            return Err("invalid AGE transform or camera");
        }
        if let Some(mesh) = &self.mesh {
            mesh.validate()?;
        }
        Ok(())
    }

    pub(crate) fn resolve_mesh(&mut self, prior: Option<&Self>) -> Result<(), &'static str> {
        if let Some(prior) = prior {
            match self.mesh_generation.cmp(&prior.mesh_generation) {
                std::cmp::Ordering::Less => return Err("stale AGE mesh generation"),
                std::cmp::Ordering::Equal => {
                    if self.mesh.is_some() && self.mesh != prior.mesh {
                        return Err("AGE mesh generation already defined");
                    }
                    self.mesh.clone_from(&prior.mesh);
                }
                std::cmp::Ordering::Greater => {}
            }
        }
        self.mesh
            .as_ref()
            .map(|_| ())
            .ok_or("undefined AGE mesh generation")
    }
}
