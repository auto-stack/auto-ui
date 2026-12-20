//! Read-only geometry diagnostics in mesh-local coordinates. Primitives are
//! independent, including when they share accessors or touch at material seams.
//! Counts are per source primitive, never multiplied by scene instances.

use crate::assets::glb::{MAX_MORPH_TARGETS, MAX_SKIN_JOINTS};
use glam::DVec3;
use gltf::{Glb, Primitive, Semantic};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Inspect an embedded GLB without loading images, adjusting skin weights,
/// or rebuilding the mesh. Structural failures are errors. Findings are
/// advisory and appear both per primitive and as a deduplicated warning list.
///
/// `by_index` preserves seams. `by_position` groups exactly equal coordinates
/// and supplies the primitive's duplicate count. Components use vertex
/// adjacency on unique, nonzero-area faces. UV statistics describe the first
/// available coordinate set. Tiling or mirrored parts can trigger reuse hints.
pub fn inspect(bytes: &[u8]) -> Result<Value, String> {
    if bytes.len() > 128 << 20 {
        return Err("GLB exceeds 128 MiB".into());
    }
    if bytes.len() < 20 || bytes[8..12] != (bytes.len() as u32).to_le_bytes() {
        return Err("invalid GLB header length".into());
    }
    let glb = Glb::from_slice(bytes).map_err(|e| format!("invalid GLB: {e}"))?;
    let bin = glb.bin.as_deref().ok_or("missing GLB BIN chunk")?;
    if glb.json.len() > 4 << 20
        || glb.json.len() % 4 != 0
        || bin.len() % 4 != 0
        || 28 + glb.json.len() + bin.len() != bytes.len()
    {
        return Err("expected aligned GLB chunks, one JSON up to 4 MiB and one BIN".into());
    }
    let mut raw: Value = serde_json::from_slice(&glb.json).map_err(|e| format!("GLB JSON: {e}"))?;
    if raw["asset"]["version"] != "2.0" {
        return Err("expected glTF 2.0".into());
    }
    if let Some(required) = raw.get_mut("extensionsRequired") {
        let list = required
            .as_array_mut()
            .ok_or("invalid extensionsRequired")?;
        if list
            .iter()
            .any(|s| s != "KHR_texture_transform" && s != "KHR_materials_emissive_strength")
        {
            return Err("unsupported required glTF extension".into());
        }
        // The importer handles these two material extensions outside gltf-rs.
        list.clear();
    }
    let doc = super::import::document(&mut raw)?;
    let bindings = raw["meshes"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, m)| {
            m["extras"]
                .get("age_binding_v1")
                .map(|v| json!({"mesh":i,"hints":v}))
        })
        .collect::<Vec<_>>();
    drop(raw);
    let buffer = doc.buffers().next().ok_or("missing buffer")?;
    if doc.buffers().len() != 1
        || !matches!(buffer.source(), gltf::buffer::Source::Bin)
        || buffer.length() == 0
        || bin
            .len()
            .checked_sub(buffer.length())
            .is_none_or(|pad| pad > 3)
        || doc
            .images()
            .any(|i| matches!(i.source(), gltf::image::Source::Uri { .. }))
    {
        return Err("expected one embedded BIN with matching length and no external URIs".into());
    }
    for view in doc.views() {
        if view.length() == 0
            || view
                .offset()
                .checked_add(view.length())
                .is_none_or(|n| n > buffer.length())
        {
            return Err(format!(
                "buffer view {} exceeds BIN or is empty",
                view.index()
            ));
        }
    }
    // Validate all ranges and the aggregate 1M vertex / 3M index budgets
    // before any accessor reader or geometry-sized allocation is used.
    super::import::check_layout(&doc)?;
    let mut limits = vec![None; doc.meshes().len()];
    for node in doc.nodes() {
        if let (Some(mesh), Some(skin)) = (node.mesh(), node.skin()) {
            let n = skin.joints().len();
            if !(1..=MAX_SKIN_JOINTS).contains(&n) {
                return Err(format!(
                    "skin {} needs 1..={MAX_SKIN_JOINTS} joints",
                    skin.index()
                ));
            }
            let limit = &mut limits[mesh.index()];
            *limit = Some(limit.map_or(n, |v: usize| v.min(n)));
        }
    }
    let (mut vertices, mut triangles) = (0, 0);
    let mut primitives = Vec::new();
    let mut warnings = BTreeSet::new();
    for mesh in doc.meshes() {
        let mut morph_count = None;
        for p in mesh.primitives() {
            let count = p.morph_targets().len();
            if count > MAX_MORPH_TARGETS || morph_count.is_some_and(|n| n != count) {
                return Err(format!(
                    "mesh {} requires a common morph count up to {MAX_MORPH_TARGETS}",
                    mesh.index()
                ));
            }
            morph_count = Some(count);
            let i = mesh.index();
            let (v, t, report, codes) = audit(i, &p, bin, limits[i])
                .map_err(|e| format!("mesh {i} primitive {}: {e}", p.index()))?;
            vertices += v;
            triangles += t;
            primitives.push(report);
            warnings.extend(codes);
        }
    }
    if primitives.is_empty() {
        return Err("GLB has no mesh primitives".into());
    }
    Ok(
        json!({"format":"age.mesh-audit.v1","meshes":doc.meshes().len(),"bindings":bindings,
        "vertices":vertices,"triangles":triangles,"primitives":primitives,"warnings":warnings}),
    )
}

type Face = [u32; 3];
type Findings = (usize, usize, Value, Vec<&'static str>);

fn audit(
    mesh: usize,
    p: &Primitive<'_>,
    bin: &[u8],
    limit: Option<usize>,
) -> Result<Findings, String> {
    let reader = p.reader(|_| Some(bin));
    let positions: Vec<_> = reader
        .read_positions()
        .ok_or("unreadable POSITION")?
        .collect();
    let n = positions.len();
    if positions.iter().flatten().any(|v| !v.is_finite()) {
        return Err("non-finite POSITION".into());
    }
    let indices = if p.indices().is_some() {
        reader
            .read_indices()
            .ok_or("unreadable indices")?
            .into_u32()
            .collect::<Vec<_>>()
    } else {
        (0..n as u32).collect()
    };
    let triangles = indices.len() / 3;
    let mut used = vec![false; n];
    let mut faces = Vec::with_capacity(triangles);
    for (i, tri) in indices.chunks_exact(3).enumerate() {
        let face = [tri[0], tri[1], tri[2]];
        for v in face {
            *used
                .get_mut(v as usize)
                .ok_or_else(|| format!("triangle {i} index {v} outside {n} vertices"))? = true;
        }
        // f64 avoids overflow and underflow for triangles at extreme f32 scales.
        let [a, b, c] = face.map(|j| DVec3::from_array(positions[j as usize].map(f64::from)));
        if (b - a).cross(c - a) != DVec3::ZERO {
            faces.push(face);
        }
    }
    drop(indices);
    let unused = used.into_iter().filter(|v| !v).count();
    let valid = faces.len();
    let uv = uv_report(p, bin, &faces)?;
    let weights = weight_report(p, bin, limit, n)?;
    let (groups, remap) = group_positions(&positions);
    drop(positions);
    let by_index = topology(&mut faces, n, valid);
    let by_position = if groups == n {
        by_index
    } else {
        for face in &mut faces {
            *face = face.map(|i| remap[i as usize]);
        }
        topology(&mut faces, groups, valid)
    };
    let warnings: Vec<_> = [
        (unused > 0, "unused_vertices"),
        (valid < triangles, "degenerate_triangles"),
        (by_position.duplicate_triangles > 0, "duplicate_triangles"),
        (
            by_position.non_manifold_edges > 0 || by_index.non_manifold_edges > 0,
            "non_manifold_edges",
        ),
        (by_position.boundary_edges > 0, "boundary_edges"),
        (uv.missing, "missing_uv"),
        (uv.zero_area_triangles > 0, "zero_area_uv"),
        (uv.reuse_hint, "uv_reuse_hint"),
        (weights.abnormal_vertices > 0, "abnormal_weights"),
    ]
    .into_iter()
    .filter_map(|(flag, code)| flag.then_some(code))
    .collect();
    let report = json!({
        "mesh":mesh, "primitive":p.index(), "vertices":n, "triangles":triangles,
        "indexed":p.indices().is_some(), "unused_vertices":unused,
        "degenerate_triangles":triangles-valid, "duplicate_triangles":by_position.duplicate_triangles,
        "by_index":by_index, "by_position":by_position, "uv":uv, "weights":weights, "warnings":warnings
    });
    Ok((n, triangles, report, warnings))
}

// Exact grouping intentionally avoids a distance tolerance that might weld
// adjacent shells. Both signs of zero represent the same point.
fn key(x: f32) -> u32 {
    if x == 0. {
        0
    } else {
        x.to_bits()
    }
}

fn group_positions(points: &[[f32; 3]]) -> (usize, Vec<u32>) {
    let mut sorted: Vec<_> = points
        .iter()
        .enumerate()
        .map(|(i, p)| (p.map(key), i as u32))
        .collect();
    sorted.sort_unstable_by_key(|v| v.0);
    let mut remap = vec![0; points.len()];
    let mut groups = 0;
    for group in sorted.chunk_by(|a, b| a.0 == b.0) {
        for &(_, i) in group {
            remap[i as usize] = groups as u32;
        }
        groups += 1;
    }
    (groups, remap)
}

#[derive(Clone, Copy, Default, Serialize)]
struct Topology {
    vertices: usize,
    components: usize,
    edges: usize,
    boundary_edges: usize,
    non_manifold_edges: usize,
    unique_triangles: usize,
    duplicate_triangles: usize,
}

// Negative root entries hold component sizes. Unused/degenerate-only
// vertices remain singletons and do not count as surface components.
fn root(links: &mut [i32], mut i: usize) -> usize {
    while links[i] >= 0 {
        let parent = links[i] as usize;
        if links[parent] >= 0 {
            links[i] = links[parent];
        }
        i = parent;
    }
    i
}

/// Undirected, vertex-connected topology after removing duplicate faces of
/// either winding. Sorted packed edges cost at most 24 MB for 1M triangles.
fn topology(faces: &mut Vec<Face>, vertices: usize, valid: usize) -> Topology {
    for face in &mut *faces {
        face.sort_unstable();
    }
    faces.sort_unstable();
    faces.dedup();
    let mut t = Topology {
        vertices,
        unique_triangles: faces.len(),
        duplicate_triangles: valid - faces.len(),
        ..Default::default()
    };
    let mut edges = Vec::with_capacity(faces.len() * 3);
    for &[a, b, c] in faces.iter() {
        for (x, y) in [(a, b), (b, c), (a, c)] {
            edges.push((u64::from(x) << 32) | u64::from(y));
        }
    }
    edges.sort_unstable();
    let mut links = vec![-1; vertices];
    for group in edges.chunk_by(|a, b| a == b) {
        t.edges += 1;
        t.boundary_edges += usize::from(group.len() == 1);
        t.non_manifold_edges += usize::from(group.len() > 2);
        let mut a = root(&mut links, (group[0] >> 32) as usize);
        let mut b = root(&mut links, group[0] as u32 as usize);
        if a != b {
            if links[a] > links[b] {
                std::mem::swap(&mut a, &mut b);
            }
            links[a] += links[b];
            links[b] = a as i32;
        }
    }
    t.components = links.iter().filter(|&&v| v < -1).count();
    t
}

#[derive(Default, Serialize)]
struct Uv {
    set: Option<u32>,
    missing: bool,
    area: f64,
    bounds_area: f64,
    outside_unit_vertices: usize,
    zero_area_triangles: usize,
    repeated_triangles: usize,
    reuse_hint: bool,
}

/// Inspect the lowest-numbered raw TEXCOORD set, before any material
/// transform or tiling. Reuse is a hint, not an atlas intersection test.
fn uv_report(p: &Primitive<'_>, bin: &[u8], faces: &[Face]) -> Result<Uv, String> {
    let set = p
        .attributes()
        .filter_map(|(k, _)| match k {
            Semantic::TexCoords(i) => Some(i),
            _ => None,
        })
        .min();
    let Some(i) = set else {
        return Ok(Uv {
            missing: true,
            ..Default::default()
        });
    };
    let coords: Vec<_> = p
        .reader(|_| Some(bin))
        .read_tex_coords(i)
        .ok_or("unreadable texture coordinates")?
        .into_f32()
        .collect();
    let mut uv = Uv {
        set,
        ..Default::default()
    };
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for &pair in &coords {
        if !pair.iter().all(|x| x.is_finite()) {
            return Err(format!("non-finite TEXCOORD_{i}"));
        }
        if pair.iter().any(|x| !(0.0..=1.0).contains(x)) {
            uv.outside_unit_vertices += 1;
        }
        for k in 0..2 {
            lo[k] = lo[k].min(f64::from(pair[k]));
            hi[k] = hi[k].max(f64::from(pair[k]));
        }
    }
    uv.bounds_area = (hi[0] - lo[0]) * (hi[1] - lo[1]);
    let mut mapped = Vec::with_capacity(faces.len());
    for face in faces {
        let points = face.map(|j| coords[j as usize]);
        let [[a, b], [c, d], [e, f]] = points.map(|p| p.map(f64::from));
        let area = ((c - a) * (f - b) - (d - b) * (e - a)).abs() * 0.5;
        if area == 0. {
            uv.zero_area_triangles += 1;
            continue;
        }
        uv.area += area;
        let mut tri = points.map(|p| p.map(key));
        tri.sort_unstable();
        mapped.push(tri);
    }
    mapped.sort_unstable();
    uv.repeated_triangles = mapped.windows(2).filter(|pair| pair[0] == pair[1]).count();
    uv.reuse_hint = uv.repeated_triangles > 0 || uv.area > uv.bounds_area.min(1.) * (1. + 1e-6);
    Ok(uv)
}

#[derive(Default, Serialize)]
struct Weights {
    skinned: bool,
    has_joints: bool,
    has_weights: bool,
    missing_attributes: bool,
    joint_limit: Option<usize>,
    invalid_joint_vertices: usize,
    non_finite_vertices: usize,
    out_of_range_vertices: usize,
    zero_sum_vertices: usize,
    non_unit_vertices: usize,
    abnormal_vertices: usize,
}

// Inspect raw values before DeformAsset normalizes weights or substitutes
// the default joint for zero rows. Counters can overlap, the total cannot.
fn weight_report(
    p: &Primitive<'_>,
    bin: &[u8],
    limit: Option<usize>,
    n: usize,
) -> Result<Weights, String> {
    let has_joints = p.get(&Semantic::Joints(0)).is_some();
    let has_weights = p.get(&Semantic::Weights(0)).is_some();
    let mut out = Weights {
        skinned: limit.is_some(),
        has_joints,
        has_weights,
        joint_limit: limit,
        ..Default::default()
    };
    if !has_joints && !has_weights && limit.is_none() {
        return Ok(out);
    }
    if !has_joints || !has_weights {
        out.missing_attributes = true;
        out.abnormal_vertices = n;
        return Ok(out);
    }
    let reader = p.reader(|_| Some(bin));
    let joints = reader
        .read_joints(0)
        .ok_or("unreadable JOINTS_0")?
        .into_u16();
    let weights = reader
        .read_weights(0)
        .ok_or("unreadable WEIGHTS_0")?
        .into_f32();
    for (js, ws) in joints.zip(weights) {
        let bad_joint = js
            .iter()
            .any(|&i| usize::from(i) >= limit.unwrap_or(MAX_SKIN_JOINTS));
        let non_finite = ws.iter().any(|v| !v.is_finite());
        let out_of_range = ws.iter().any(|v| v.is_finite() && !(0.0..=1.0).contains(v));
        let sum = ws.map(f64::from).into_iter().sum::<f64>();
        let non_unit = !non_finite && (sum - 1.).abs() > 1e-4;
        out.invalid_joint_vertices += usize::from(bad_joint);
        out.non_finite_vertices += usize::from(non_finite);
        out.out_of_range_vertices += usize::from(out_of_range);
        out.zero_sum_vertices += usize::from(sum == 0.);
        out.non_unit_vertices += usize::from(non_unit);
        out.abnormal_vertices += usize::from(bad_joint || non_finite || out_of_range || non_unit);
    }
    Ok(out)
}
