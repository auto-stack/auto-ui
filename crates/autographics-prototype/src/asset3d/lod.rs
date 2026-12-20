//! Distance LODs use a shared rest rig and remap every per-vertex stream together.
use super::topology;
use crate::assets::{
    glb::{DeformPrimitive, MorphTarget},
    ModelData,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Lod {
    pub distances: [f32; 2],
    pub ratios: [f32; 2],
    pub hysteresis: f32,
}
impl Default for Lod {
    fn default() -> Self {
        Self {
            distances: [4., 10.],
            ratios: [0.52, 0.22],
            hysteresis: 0.08,
        }
    }
}
impl Lod {
    pub fn validate(self) -> Result<(), String> {
        let [a, b] = self.distances;
        let [m, f] = self.ratios;
        if !(0. < a
            && a < b
            && b <= 10000.
            && 0.05 <= f
            && f < m
            && m < 1.
            && (0.0..=0.25).contains(&self.hysteresis))
        {
            return Err("lod needs ascending distances in (0,10000], descending ratios in [0.05,1) and hysteresis in 0..0.25".into());
        }
        Ok(())
    }
    pub fn select(self, distance: f32, previous: Option<usize>) -> usize {
        let Some(mut level) = previous else {
            return self.distances.partition_point(|&d| distance >= d);
        };
        level = level.min(2);
        while level < 2 && distance >= self.distances[level] * (1. + self.hysteresis) {
            level += 1;
        }
        while level > 0 && distance < self.distances[level - 1] * (1. - self.hysteresis) {
            level -= 1;
        }
        level
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct Selection {
    pub batch: usize,
    pub level: usize,
    pub vertices: usize,
    pub triangles: usize,
    pub full_triangles: usize,
}
pub(super) struct Level {
    pub source: Vec<u32>,
    pub model: ModelData,
    pub geometry: Arc<DeformPrimitive>,
}
fn pick<T: Copy>(values: &[T], rows: &[u32]) -> Vec<T> {
    rows.iter().map(|&i| values[i as usize]).collect()
}
pub(super) fn build(
    model: &ModelData,
    geometry: &DeformPrimitive,
    lod: Lod,
) -> Result<Vec<Level>, String> {
    let source = &model.meshes[0];
    let mut levels = Vec::new();
    for reduced in topology::lods(source, geometry.influences.as_deref(), &lod.ratios)? {
        let rows = &reduced.source_vertices;
        let mut model = model.clone();
        let m = &mut model.meshes[0];
        m.positions = pick(&source.positions, rows);
        m.normals = pick(&source.normals, rows);
        m.indices = reduced.indices;
        if let Some(visual) = &mut m.visual {
            visual.uv = pick(&visual.uv, rows);
            if let Some(c) = &mut visual.vertex_colors {
                *c = pick(c, rows);
            }
        }
        let mut sha = Sha256::new();
        sha.update(model.source_sha256.as_bytes());
        sha.update(b"age.lod.v1");
        sha.update((rows.len() as u64).to_le_bytes());
        for i in rows.iter().chain(&m.indices) {
            sha.update(i.to_le_bytes());
        }
        model.source_sha256 = format!("{:x}", sha.finalize());
        let targets = geometry
            .targets
            .iter()
            .map(|t| MorphTarget {
                positions: t.positions.as_ref().map(|p| pick(p, rows)),
                normals: t.normals.as_ref().map(|n| pick(n, rows)),
            })
            .collect();
        let geometry = Arc::new(DeformPrimitive {
            vertex_count: rows.len(),
            influences: geometry.influences.as_ref().map(|w| pick(w, rows)),
            targets,
        });
        levels.push(Level {
            model,
            geometry,
            source: reduced.source_vertices,
        });
    }
    Ok(levels)
}
