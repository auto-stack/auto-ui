//! Offline retopology of static triangle lists. Geometry and landmarks use
//! mesh coordinates. Nodes, transforms and material bindings remain in GLB.
mod anatomy;
mod atlas;
mod output;
pub use anatomy::infer_landmarks;

use super::topology::{self, glb};
use glam::DVec3;
use gltf::Semantic;
use serde_json::{json, Value};
use std::{collections::BTreeSet, ops::Range};

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Split all polygons consistently if an unpaired triangle remains.
    pub all_quads: bool,
    /// Distance from a chart to the edge of its packing rectangle in UV units.
    pub padding: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            all_quads: false,
            padding: 0.002,
        }
    }
}

#[derive(Debug)]
pub struct Product {
    pub glb: Vec<u8>,
    pub obj: Vec<u8>,
    pub landmarks: Value,
    pub report: Value,
}

const NONE: u32 = u32::MAX;
const MAX_INPUT: usize = 200_000;
#[derive(Clone, Copy)]
struct Polygon([u32; 4]);
impl Polygon {
    fn ids(&self) -> &[u32] {
        if self.0[3] == NONE {
            &self.0[..3]
        } else {
            &self.0
        }
    }
    fn normal(self, p: &[DVec3]) -> DVec3 {
        let [a, b, c, d] = self.0;
        let at = |i: u32| p[i as usize];
        let n = (at(b) - at(a)).cross(at(c) - at(a));
        let other = if d == NONE {
            DVec3::ZERO
        } else {
            (at(c) - at(a)).cross(at(d) - at(a))
        };
        (n + other).normalize()
    }
}

struct Piece {
    mesh: usize,
    primitive: usize,
    points: Vec<DVec3>,
    polygons: Vec<Polygon>,
    charts: Range<usize>,
}

// Only exact shared indices with opposite winding are eligible. Borders,
// nonmanifold edges, material splits, hard edges and original seams remain.
fn adjacent(polygons: &[Polygon], mut visit: impl FnMut(usize, usize, usize, usize)) {
    let mut edges = Vec::with_capacity(polygons.len() * 4);
    for (f, poly) in polygons.iter().enumerate() {
        let ids = poly.ids();
        for (k, &a) in ids.iter().enumerate() {
            let b = ids[(k + 1) % ids.len()];
            edges.push((
                (u64::from(a.min(b)) << 32) | u64::from(a.max(b)),
                (f * 4 + k) as u32,
            ));
        }
    }
    edges.sort_unstable();
    for edge in edges.chunk_by(|a, b| a.0 == b.0) {
        if let &[(_, i), (_, j)] = edge {
            let (a, u) = (i as usize / 4, i as usize % 4);
            let (b, v) = (j as usize / 4, j as usize % 4);
            if polygons[a].0[u] != polygons[b].0[v] {
                visit(a, u, b, v);
            }
        }
    }
}

fn pair(points: &[DVec3], triangles: &[Polygon]) -> Vec<Polygon> {
    let mut candidates = vec![];
    adjacent(triangles, |i, u, j, v| {
        let a = triangles[i];
        let b = triangles[j];
        let normal = a.normal(points);
        let alignment = normal.dot(b.normal(points));
        if alignment < 0.97 {
            return;
        }
        let q = Polygon([a.0[u], b.0[(v + 2) % 3], a.0[(u + 1) % 3], a.0[(u + 2) % 3]]);
        let p = q.0.map(|k| points[k as usize]);
        let mut sine = 1f64;
        let (mut lo, mut hi) = (f64::INFINITY, 0f64);
        for k in 0..4 {
            let x = p[(k + 1) % 4] - p[k];
            let y = p[(k + 3) % 4] - p[k];
            let angle = x.normalize().cross(y.normalize()).dot(normal);
            if angle < 0.24 {
                return;
            }
            sine = sine.min(angle);
            lo = lo.min(x.length());
            hi = hi.max(x.length());
        }
        if lo < hi * 0.06 {
            return;
        }
        candidates.push((sine + alignment + lo / hi, i, j, q));
    });
    candidates.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut taken = vec![false; triangles.len()];
    let mut result = vec![];
    for (_, a, b, q) in candidates {
        if !taken[a] && !taken[b] {
            result.push(q);
            taken[a] = true;
            taken[b] = true;
        }
    }
    result.extend(
        triangles
            .iter()
            .zip(taken)
            .filter_map(|(&p, used)| (!used).then_some(p)),
    );
    result
}

/// Build a globally disjoint UV atlas and a polygonal OBJ. The GLB uses
/// diagonal 0–2 of each quad, retaining the original diagonal of each pair.
/// UV0 is chosen when absent. Existing coordinate sets are never overwritten.
pub fn process_glb(bytes: &[u8], options: Options) -> Result<Product, String> {
    if !(0.00001..=0.05).contains(&options.padding) {
        return Err("retopo padding must be 0.00001..=0.05 in UV units".into());
    }
    let (mut raw, doc, bin, mut out) = glb::begin(bytes)?;
    let mut uv_sets = BTreeSet::new();
    let mut charts = vec![];
    let mut pieces = vec![];
    let mut samples = vec![];
    let (mut input, mut paired, mut singles) = (0usize, 0usize, 0usize);
    for mesh in doc.meshes() {
        for p in mesh.primitives() {
            let meta = &raw["meshes"][mesh.index()]["primitives"][p.index()];
            if meta.get("extensions").is_some()
                || p.attributes().len() >= 16
                || meta["attributes"]
                    .as_object()
                    .is_none_or(|v| v.len() != p.attributes().len())
            {
                return Err(
                    "retopo requires standard static primitives with up to 15 attributes".into(),
                );
            }
            let count = p
                .get(&Semantic::Positions)
                .ok_or("missing POSITION")?
                .count();
            input += p.indices().map_or(count, |a| a.count()) / 3;
            if input > MAX_INPUT {
                return Err(format!(
                    "retopo supports up to {MAX_INPUT} input triangles, simplify the asset first"
                ));
            }
            for (key, _) in p.attributes() {
                if let Semantic::TexCoords(i) = key {
                    uv_sets.insert(i);
                }
            }
            let (clean, positions) = glb::primitive(&p, bin, topology::Options::default())
                .map_err(|e| format!("mesh {} primitive {}: {e}", mesh.index(), p.index()))?;
            if doc.meshes().len() == 1 {
                samples.extend(clean.source_vertices.iter().map(|&i| positions[i as usize]));
            }
            let points: Vec<_> = positions
                .into_iter()
                .map(|p| DVec3::from_array(p.map(f64::from)))
                .collect();
            let triangles: Vec<_> = clean
                .indices
                .chunks_exact(3)
                .map(|t| {
                    let v = |i: usize| clean.source_vertices[t[i] as usize];
                    Polygon([v(0), v(1), v(2), NONE])
                })
                .collect();
            let polygons = pair(&points, &triangles);
            paired += triangles.len() - polygons.len();
            singles += 2 * polygons.len() - triangles.len();
            let start = charts.len();
            atlas::partition(&points, &polygons, &mut charts)?;
            pieces.push(Piece {
                mesh: mesh.index(),
                primitive: p.index(),
                points,
                polygons,
                charts: start..charts.len(),
            });
        }
    }
    let subdivided = options.all_quads && singles != 0;
    let quads = if subdivided {
        paired * 4 + singles * 3
    } else {
        paired
    };
    let triangles = if subdivided { 0 } else { singles };
    if quads * 2 + triangles > 1_000_000 {
        return Err("retopo output exceeds one million triangles, simplify first".into());
    }
    let uv_set = (0u32..16)
        .find(|i| !uv_sets.contains(i))
        .ok_or("no free UV set below 16")?;
    let utilization = atlas::pack(&mut charts, options.padding as f64)?;
    let (landmarks, anatomy) = if doc.meshes().len() == 1 {
        infer_landmarks(&samples)?
    } else {
        anatomy::unsupported("landmarks require one mesh in a shared local coordinate system")
    };
    drop(samples);
    let mut export = output::Export::new(uv_set, subdivided);
    let accessors: Vec<_> = doc.accessors().collect();
    for piece in pieces {
        export
            .write(
                &piece,
                &charts[piece.charts.clone()],
                &accessors,
                bin,
                &mut raw,
                &mut out,
            )
            .map_err(|e| format!("mesh {} primitive {}: {e}", piece.mesh, piece.primitive))?;
    }
    let mut dropped = vec![];
    for m in doc.meshes() {
        if let Some(extras) = raw["meshes"][m.index()]
            .get_mut("extras")
            .and_then(Value::as_object_mut)
        {
            let hints = extras.remove("age_binding_v1").is_some();
            let human = extras.remove("age_human_v1").is_some();
            if hints || human {
                dropped.push(m.index());
            }
        }
    }
    let glb = out.finish(raw)?;
    let report = json!({
        "format":"age.retopo.v1","input_triangles":input,"clean_triangles":2*paired+singles,
        "output_triangles":2*quads+triangles,"output_vertices":export.vertices,
        "paired_quads":paired,"unpaired_triangles":singles,"quads":quads,"triangles":triangles,
        "all_quads":triangles==0,"subdivided":subdivided,"diagonal":[0,2],
        "charts":charts.len(),"padding":options.padding,"uv_set":uv_set,"uv_area":utilization,
        "dropped_binding_hints":dropped,"obj_space":"mesh_local","anatomy":anatomy,
        "glb_bytes":glb.len(),"obj_bytes":export.obj.len()
    });
    Ok(Product {
        glb,
        obj: export.obj,
        landmarks,
        report,
    })
}
