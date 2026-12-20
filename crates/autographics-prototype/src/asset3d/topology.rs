//! Deterministic triangle cleanup and endpoint-only edge collapses. Each LOD
//! references original source rows so callers can copy complete attributes,
//! including skin weights, without interpolation or a spatial search.
mod collapse;
pub(super) mod glb;
pub use glb::process_glb;

use crate::assets::{glb::VertexInfluence, MeshData};
use glam::DVec3;
use serde_json::{json, Value};
use std::{cmp::Ordering, collections::HashSet};

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Desired fraction of clean triangles to retain, in (0, 1].
    pub ratio: f32,
    /// Coalesce exact position matches only when all attributes agree.
    pub weld: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            ratio: 1.,
            weld: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Reduced {
    /// source_vertices[new_vertex] indexes the input mesh. Strictly increasing.
    pub source_vertices: Vec<u32>,
    /// Triangle list indexing the compacted vertex rows.
    pub indices: Vec<u32>,
    pub report: Value,
}

pub fn simplify(
    mesh: &MeshData,
    weights: Option<&[VertexInfluence]>,
    options: Options,
) -> Result<Reduced, String> {
    let mut levels = Surface::new(mesh, weights).reduce(&[options.ratio], options.weld)?;
    Ok(levels.remove(0))
}

/// At most eight progressively coarser levels, with exact welding enabled.
/// Each level uses the previous level's surface and original source indices.
pub fn lods(
    mesh: &MeshData,
    weights: Option<&[VertexInfluence]>,
    ratios: &[f32],
) -> Result<Vec<Reduced>, String> {
    Surface::new(mesh, weights).reduce(ratios, true)
}

type Face = [u32; 3];

// Undecoded attributes such as tangents and secondary UV sets must also
// agree before a static GLB can weld two coincident points.
pub(super) struct Rows<'a> {
    bytes: &'a [u8],
    stride: usize,
    size: usize,
}
impl Rows<'_> {
    pub(super) fn row(&self, i: usize) -> &[u8] {
        let start = i * self.stride;
        &self.bytes[start..start + self.size]
    }
}

struct Surface<'a> {
    positions: &'a [[f32; 3]],
    normals: &'a [[f32; 3]],
    uv: Option<&'a [[f32; 2]]>,
    colors: Option<&'a [[f32; 4]]>,
    weights: Option<&'a [VertexInfluence]>,
    more: Vec<Rows<'a>>,
    indices: &'a [u32],
}

fn bits<const N: usize>(v: [f32; N]) -> [u32; N] {
    v.map(|f| if f == 0. { 0 } else { f.to_bits() })
}

impl<'a> Surface<'a> {
    fn new(mesh: &'a MeshData, weights: Option<&'a [VertexInfluence]>) -> Self {
        Self {
            positions: &mesh.positions,
            normals: &mesh.normals,
            uv: mesh.visual.as_ref().map(|v| v.uv.as_slice()),
            colors: mesh
                .visual
                .as_ref()
                .and_then(|v| v.vertex_colors.as_deref()),
            weights,
            more: vec![],
            indices: &mesh.indices,
        }
    }

    fn validate(&self) -> Result<(), String> {
        let n = self.positions.len();
        if !(3..=1_000_000).contains(&n)
            || self.indices.is_empty()
            || self.indices.len() > 3_000_000
            || self.indices.len() % 3 != 0
        {
            return Err("expected triangle list with 3..=1M vertices and 3..=3M indices".into());
        }
        if self.indices.iter().any(|&v| v as usize >= n) {
            return Err("triangle index outside vertex array".into());
        }
        fn check<const N: usize>(items: &[[f32; N]], n: usize, name: &str) -> Result<(), String> {
            if items.len() != n || items.iter().flatten().any(|x| !x.is_finite()) {
                return Err(format!("{name} requires {n} finite rows"));
            }
            Ok(())
        }
        check(self.positions, n, "positions")?;
        if !self.normals.is_empty() {
            check(self.normals, n, "normals")?;
        }
        if let Some(uv) = self.uv {
            check(uv, n, "UV")?;
        }
        if let Some(c) = self.colors {
            check(c, n, "colors")?;
        }
        if let Some(rows) = self.weights {
            if rows.len() != n
                || rows.iter().any(|row| {
                    row.weights.iter().any(|&w| !w.is_finite() || w < 0.)
                        || (row.weights.iter().sum::<f32>() - 1.).abs() > 1e-4
                })
            {
                return Err(format!("expected {n} normalized, nonnegative skin rows"));
            }
        }
        Ok(())
    }

    fn point(&self, v: u32) -> DVec3 {
        DVec3::from_array(self.positions[v as usize].map(f64::from))
    }

    fn attributes(&self, i: usize, j: usize) -> Ordering {
        if !self.normals.is_empty() {
            let ord = bits(self.normals[i]).cmp(&bits(self.normals[j]));
            if ord != Ordering::Equal {
                return ord;
            }
        }
        if let Some(uv) = self.uv {
            let ord = bits(uv[i]).cmp(&bits(uv[j]));
            if ord != Ordering::Equal {
                return ord;
            }
        }
        if let Some(c) = self.colors {
            let ord = bits(c[i]).cmp(&bits(c[j]));
            if ord != Ordering::Equal {
                return ord;
            }
        }
        if let Some(w) = self.weights {
            let ord = w[i]
                .joints
                .cmp(&w[j].joints)
                .then_with(|| bits(w[i].weights).cmp(&bits(w[j].weights)));
            if ord != Ordering::Equal {
                return ord;
            }
        }
        for rows in &self.more {
            let ord = rows.row(i).cmp(rows.row(j));
            if ord != Ordering::Equal {
                return ord;
            }
        }
        Ordering::Equal
    }

    fn clean(&self, weld: bool) -> Result<Clean, String> {
        let n = self.positions.len();
        let mut canonical: Vec<_> = (0..n as u32).collect();
        let mut locked = vec![false; n];
        let mut welded = 0;
        let mut duplicates = 0;
        let mut degenerate = 0;
        let mut faces = Vec::with_capacity(self.indices.len() / 3);
        // Process only referenced vertices. An unused copy with a different
        // UV or normal must not pin an unrelated part of the surface.
        let mut used = vec![false; n];
        for &i in self.indices {
            used[i as usize] = true;
        }
        let mut order: Vec<_> = canonical
            .iter()
            .copied()
            .filter(|&i| used[i as usize])
            .collect();
        let unused = n - order.len();
        drop(used);
        let key = |i: u32| bits(self.positions[i as usize]);
        order.sort_unstable_by_key(|&v| key(v));
        for group in order.chunk_by_mut(|&a, &b| key(a) == key(b)) {
            if group.len() == 1 {
                continue;
            }
            group
                .sort_unstable_by(|&a, &b| self.attributes(a as usize, b as usize).then(a.cmp(&b)));
            let mut first = group[0];
            let mut seam = false;
            for &i in &group[1..] {
                if weld && self.attributes(first as usize, i as usize) == Ordering::Equal {
                    canonical[i as usize] = first;
                    welded += 1;
                } else {
                    first = i;
                    seam = true;
                }
            }
            if seam {
                for &i in group.iter() {
                    locked[i as usize] = true;
                }
            }
        }
        drop(order);
        let mut seen = HashSet::with_capacity(self.indices.len() / 3);
        for t in self.indices.chunks_exact(3) {
            let f = [t[0], t[1], t[2]].map(|i| canonical[i as usize]);
            let [a, b, c] = f.map(|i| self.point(i));
            if (b - a).cross(c - a) == DVec3::ZERO {
                degenerate += 1;
                continue;
            }
            let mut key = f;
            key.sort_unstable();
            if !seen.insert(key) {
                duplicates += 1;
                continue;
            }
            faces.push(f);
        }
        if faces.is_empty() {
            return Err("no nondegenerate triangles remain".into());
        }
        let triangles = faces.len();
        Ok(Clean {
            faces,
            locked,
            triangles,
            welded,
            unused,
            degenerate,
            duplicates,
        })
    }

    fn reduce(&self, ratios: &[f32], weld: bool) -> Result<Vec<Reduced>, String> {
        if !(1..=8).contains(&ratios.len())
            || ratios.iter().any(|&r| !(r > 0. && r <= 1.))
            || ratios.windows(2).any(|r| r[1] >= r[0])
        {
            return Err("expected 1..=8 strictly decreasing retention ratios in (0, 1]".into());
        }
        self.validate()?;
        let mut clean = self.clean(weld)?;
        let mut levels = Vec::with_capacity(ratios.len());
        let mut budget = collapse::Budget::default();
        for &ratio in ratios {
            let target = ((f64::from(ratio) * clean.triangles as f64).round() as usize).max(1);
            let reason =
                collapse::reduce(self, &mut clean.faces, &clean.locked, target, &mut budget);
            let mut remap = vec![u32::MAX; self.positions.len()];
            for &i in clean.faces.iter().flatten() {
                remap[i as usize] = 0;
            }
            let mut source_vertices = vec![];
            for (i, v) in remap.iter_mut().enumerate() {
                if *v == 0 {
                    *v = source_vertices.len() as u32;
                    source_vertices.push(i as u32);
                }
            }
            let indices = clean
                .faces
                .iter()
                .flatten()
                .map(|&i| remap[i as usize])
                .collect();
            let report = json!({
                "input_vertices":self.positions.len(),"input_triangles":self.indices.len()/3,
                "unused_vertices":clean.unused,"welded_vertices":clean.welded,
                "degenerate_triangles":clean.degenerate,"duplicate_triangles":clean.duplicates,
                "clean_triangles":clean.triangles,"target_triangles":target,"ratio":ratio,
                "output_vertices":source_vertices.len(),"output_triangles":clean.faces.len(),
                "retained_ratio":clean.faces.len() as f64/clean.triangles as f64,
                "edge_collapses":(clean.triangles-clean.faces.len())/2,"stop":reason
            });
            levels.push(Reduced {
                source_vertices,
                indices,
                report,
            });
        }
        Ok(levels)
    }
}

struct Clean {
    faces: Vec<Face>,
    locked: Vec<bool>,
    triangles: usize,
    welded: usize,
    unused: usize,
    degenerate: usize,
    duplicates: usize,
}
