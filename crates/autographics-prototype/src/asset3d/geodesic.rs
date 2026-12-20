//! Offline, deterministic graph-geodesic initialization. Distances follow
//! triangle edges; voxel mode also admits paths through enclosed cells.
//! Neither method requires a per-vertex by per-bone distance matrix.
mod voxel;
use super::{
    binding::{bounds, Region, Regions, SkinBinding},
    rig::Rig,
};
use crate::assets::glb::VertexInfluence;
use glam::{DVec3, Vec3};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    Surface,
    Voxel,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Stats {
    pub method: Method,
    pub vertices: usize,
    pub welded_vertices: usize,
    pub components: usize,
    pub pinned_vertices: usize,
    pub seeds: usize,
    pub fallback_components: usize,
    pub fallback_vertices: usize,
    pub voxel_components: usize,
    pub voxel_cells: usize,
    pub interior_voxels: usize,
    pub mixed_vertices: usize,
    pub max_influences: usize,
}

const MAX_VERTICES: usize = 300_000;
const MAX_INDICES: usize = 1_500_000;
const MAX_GRAPH: usize = 450_000;
const MAX_QUEUE: usize = 2_000_000;
const MAX_PROJECTIONS: usize = 96_000_000;

pub fn bind(
    rig: &Rig,
    positions: &[[f32; 3]],
    indices: &[u32],
    regions: &[Region],
    method: Method,
) -> Result<SkinBinding, String> {
    bind_with_stats(rig, positions, indices, regions, method).map(|p| p.0)
}

/// All coordinates are in the same rest space. Pass BindingHints.regions
/// directly; a single permitted bone always overrides graph weighting.
pub fn bind_with_stats(
    rig: &Rig,
    positions: &[[f32; 3]],
    indices: &[u32],
    regions: &[Region],
    method: Method,
) -> Result<(SkinBinding, Stats), String> {
    if positions.len() > MAX_VERTICES
        || indices.is_empty()
        || indices.len() > MAX_INDICES
        || indices.len() % 3 != 0
        || indices.iter().any(|&v| v as usize >= positions.len())
    {
        return Err(
            "geodesic binding needs valid triangles, at most 300000 vertices and 1500000 indices"
                .into(),
        );
    }
    // Validate every source row, but use only real triangles for adjacency,
    // seam matching, region checks and scale. An unreferenced outlier can
    // otherwise collapse the useful UV weld tolerance or the voxel grid.
    bounds(positions)?;
    let mut surface = Vec::with_capacity(indices.len());
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for t in indices.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from_array(positions[i as usize]));
        if !has_area(a, b, c) {
            continue;
        }
        lo = lo.min(a).min(b).min(c);
        hi = hi.max(a).max(b).max(c);
        surface.extend_from_slice(t);
    }
    if surface.is_empty() {
        return Err("geodesic binding needs nondegenerate triangles".into());
    }
    let span = (hi - lo).max_element();
    if !span.is_finite() || span <= 0. {
        return Err("invalid or collapsed geodesic bounds".into());
    }
    let rest = rig.sample("", 0.)?;
    let origins: Vec<_> = rest
        .iter()
        .map(|m| (m.w_axis.truncate() - lo) / span)
        .collect();
    if origins
        .iter()
        .any(|p| !p.is_finite() || p.abs().max_element() > 1e6)
    {
        return Err("geodesic rig is out of range for mesh bounds".into());
    }
    let groups = Regions::check(rig, regions, positions.len(), &surface)?;
    let points: Vec<_> = positions
        .iter()
        // Only unused rows can be outside these bounds. Keep their local
        // fallback coordinates finite even at the extremes of f32.
        .map(|&p| (Vec3::from_array(p).clamp(lo, hi) - lo) / span)
        .collect();
    let remap = weld(&points, &surface, &groups.owner);
    let mut graph = Graph::default();
    let mut nodes = vec![usize::MAX; positions.len()];
    let mut pinned = 0;
    for (i, &root) in remap.iter().enumerate() {
        let group = groups.owner[i];
        if groups.bones[group].len() == 1 {
            pinned += 1;
        }
        if root == i {
            graph.add(points[i], group, usize::MAX);
        }
        nodes[i] = if root == i {
            graph.points.len() - 1
        } else {
            nodes[root]
        };
    }
    let mut faces = Vec::with_capacity(surface.len() / 3);
    for t in surface.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| nodes[i as usize]);
        // Quantized seam welding may also collapse a very thin triangle.
        if !has_area(graph.points[a], graph.points[b], graph.points[c]) {
            continue;
        }
        graph.link(a, b);
        graph.link(b, c);
        graph.link(c, a);
        faces.push([a, b, c]);
    }
    drop(surface);
    if faces.is_empty() {
        return Err("no geodesic surface remains after welding".into());
    }
    let parts = graph.partition();
    let mut stats = Stats {
        method,
        vertices: positions.len(),
        welded_vertices: positions.len() - graph.points.len(),
        components: parts.len(),
        pinned_vertices: pinned,
        seeds: 0,
        fallback_components: 0,
        fallback_vertices: 0,
        voxel_components: 0,
        voxel_cells: 0,
        interior_voxels: 0,
        mixed_vertices: 0,
        max_influences: 0,
    };
    if method == Method::Voxel {
        voxel::augment(&mut graph, &parts, &faces, &groups, &mut stats)?;
    }
    drop(faces);
    let mut distances = Distances::new(graph.points.len());
    let mut seeded = vec![false; parts.len()];
    let mut sites = vec![Vec::new(); groups.bones.len()];
    for (i, &group) in graph.group.iter().enumerate() {
        // Isolated rows still need valid output weights, but must never
        // capture a station intended for the visible surface.
        if groups.bones[group].len() != 1 && !graph.links[i].is_empty() {
            sites[group].push(i);
        }
    }
    let mut work = 0usize;
    let mut anchors = Vec::new();
    for (group, bones) in groups.bones.iter().enumerate() {
        let segments = segments(rig, &origins, bones);
        let candidates = &sites[group];
        if !candidates.is_empty() {
            for s in &segments {
                // Interior stations keep adjacent links from both seeding the
                // joint itself on every segment. A point anchor serves a leaf.
                let count = (s.delta.length() * 16.).ceil().clamp(1., 6.) as usize;
                work += count * candidates.len();
                if work > MAX_PROJECTIONS {
                    return Err("geodesic seed projection budget exceeded".into());
                }
                for k in 0..count {
                    let p = s.a + s.delta * ((k as f32 + 0.5) / count as f32);
                    let mut nearest = f32::INFINITY;
                    let mut seeds = Vec::new();
                    for &v in candidates {
                        let d = graph.points[v].distance_squared(p);
                        if d < nearest {
                            if d + 1e-8 < nearest {
                                seeds.clear();
                            }
                            nearest = d;
                        }
                        if d <= nearest + 1e-8 {
                            seeds.push((v, d));
                        }
                    }
                    // Resolve radial ties together on symmetrical rings.
                    for (v, d) in seeds {
                        if d > nearest + 1e-8 {
                            continue;
                        }
                        let distance = s.distance_squared(graph.points[v]).sqrt();
                        if distances.offer(v, s.bone, distance)? {
                            seeded[graph.part[v]] = true;
                            stats.seeds += 1;
                        }
                    }
                }
            }
        }
        anchors.push(segments);
    }
    // A detached piece may receive no projected stations. Assign one permitted
    // bone to the entire piece; never bridge empty space to a different piece.
    let mut fixed = vec![None; parts.len()];
    for (id, part) in parts.iter().enumerate() {
        let group = graph.group[part.first];
        if let &[bone] = groups.bones[group].as_slice() {
            fixed[id] = Some(bone);
        } else if !seeded[id] {
            let center = (part.min + part.max) * 0.5;
            let nearest = anchors[group]
                .iter()
                .min_by(|a, b| {
                    a.distance_squared(center)
                        .total_cmp(&b.distance_squared(center))
                        .then(a.bone.cmp(&b.bone))
                })
                .ok_or("no bone anchor for geodesic fallback")?;
            fixed[id] = Some(nearest.bone);
            stats.fallback_components += 1;
        }
    }
    distances.propagate(&graph)?;
    let mut rows = Vec::with_capacity(nodes.len());
    for v in nodes {
        let row = if let Some(bone) = fixed[graph.part[v]] {
            stats.fallback_vertices += usize::from(groups.bones[graph.group[v]].len() != 1);
            VertexInfluence {
                joints: [bone as u16, 0, 0, 0],
                weights: [1., 0., 0., 0.],
            }
        } else {
            distances.weights(v)?
        };
        stats.max_influences = stats
            .max_influences
            .max(row.weights.iter().filter(|&&w| w > 0.).count());
        rows.push(row);
    }
    let binding = SkinBinding::from_weights(rest, rows)?;
    stats.mixed_vertices = binding.mixed_vertices;
    Ok((binding, stats))
}

fn has_area(a: Vec3, b: Vec3, c: Vec3) -> bool {
    let [a, b, c] = [a, b, c].map(|p| p.as_dvec3());
    (b - a).cross(c - a) != DVec3::ZERO
}

// Join duplicate UV/hard-normal vertices only across a matching, two-sided
// geometric edge. A shared point alone, or separate ownership, is insufficient.
fn weld(points: &[Vec3], indices: &[u32], owner: &[usize]) -> Vec<usize> {
    fn root(links: &mut [usize], mut i: usize) -> usize {
        while links[i] != i {
            links[i] = links[links[i]];
            i = links[i];
        }
        i
    }
    let mut keys = BTreeMap::new();
    let ids: Vec<_> = points
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let key = (owner[i], (p * 1_000_000.).round().as_ivec3().to_array());
            *keys.entry(key).or_insert(i as u32)
        })
        .collect();
    drop(keys);
    let mut links: Vec<_> = (0..points.len()).collect();
    let mut edges = Vec::with_capacity(indices.len());
    for f in indices.chunks_exact(3) {
        for (a, b) in [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])] {
            let (x, y) = (ids[a as usize], ids[b as usize]);
            if x < y {
                edges.push((x, y, a, b));
            }
            if y < x {
                edges.push((y, x, b, a));
            }
        }
    }
    edges.sort_unstable();
    for group in edges.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1) {
        if let &[(_, _, a, b), (_, _, c, d)] = group {
            for (a, b) in [(a, c), (b, d)] {
                let i = root(&mut links, a as usize);
                let j = root(&mut links, b as usize);
                links[i.max(j)] = i.min(j);
            }
        }
    }
    (0..points.len()).map(|i| root(&mut links, i)).collect()
}

#[derive(Default)]
struct Graph {
    points: Vec<Vec3>,
    links: Vec<Vec<u32>>,
    group: Vec<usize>,
    part: Vec<usize>,
}
struct Part {
    first: usize,
    min: Vec3,
    max: Vec3,
}
impl Graph {
    fn add(&mut self, p: Vec3, group: usize, part: usize) -> usize {
        self.points.push(p);
        self.group.push(group);
        self.part.push(part);
        self.links.push(Vec::new());
        self.points.len() - 1
    }
    fn link(&mut self, a: usize, b: usize) {
        if a != b {
            self.links[a].push(b as u32);
            self.links[b].push(a as u32);
        }
    }
    fn partition(&mut self) -> Vec<Part> {
        let mut parts = Vec::new();
        let mut pending = Vec::new();
        for i in 0..self.points.len() {
            if self.part[i] != usize::MAX {
                continue;
            }
            let mut p = Part {
                first: i,
                min: self.points[i],
                max: self.points[i],
            };
            pending.push(i);
            self.part[i] = parts.len();
            while let Some(v) = pending.pop() {
                p.min = p.min.min(self.points[v]);
                p.max = p.max.max(self.points[v]);
                self.links[v].sort_unstable();
                self.links[v].dedup();
                for &n in &self.links[v] {
                    if self.part[n as usize] == usize::MAX {
                        self.part[n as usize] = parts.len();
                        pending.push(n as usize);
                    }
                }
            }
            parts.push(p);
        }
        parts
    }
}

struct Segment {
    bone: usize,
    a: Vec3,
    delta: Vec3,
}
impl Segment {
    fn distance_squared(&self, p: Vec3) -> f32 {
        let t =
            ((p - self.a).dot(self.delta) / self.delta.length_squared().max(1e-20)).clamp(0., 1.);
        p.distance_squared(self.a + self.delta * t)
    }
}
fn segments(rig: &Rig, origins: &[Vec3], allowed: &[usize]) -> Vec<Segment> {
    let mut out = Vec::new();
    for (child, &p) in origins.iter().enumerate() {
        if let Some(bone) = rig.parent_index(child) {
            let a = origins[bone];
            if (allowed.is_empty() || allowed.contains(&bone)) && p != a {
                out.push(Segment {
                    bone,
                    a,
                    delta: p - a,
                });
            }
        }
    }
    // Never give a generic tip helper influence unless it is explicitly
    // requested. Point-only rigs have no segment and use their joint origins.
    let points_only = out.is_empty();
    for (bone, &a) in origins.iter().enumerate() {
        if (allowed.contains(&bone) || (allowed.is_empty() && points_only))
            && !out.iter().any(|s| s.bone == bone)
        {
            out.push(Segment {
                bone,
                a,
                delta: Vec3::ZERO,
            });
        }
    }
    out
}

// K-nearest multi-source Dijkstra. At any vertex a fifth label cannot beat
// the four cheaper labels by following the same remaining edges. Nonnegative
// distances sort by IEEE-754 bits, with bone and vertex IDs breaking ties.
type Label = (u32, u16);
struct Distances {
    best: Vec<[Label; 4]>,
    queue: BinaryHeap<Reverse<(Label, u32)>>,
}
impl Distances {
    fn new(n: usize) -> Self {
        Self {
            best: vec![[(u32::MAX, u16::MAX); 4]; n],
            queue: BinaryHeap::new(),
        }
    }
    fn offer(&mut self, v: usize, bone: usize, cost: f32) -> Result<bool, String> {
        let label = (cost.to_bits(), bone as u16);
        let row = &mut self.best[v];
        if label >= row[3] {
            return Ok(false);
        }
        let slot = row.iter().position(|x| x.1 == label.1).unwrap_or(3);
        if label >= row[slot] {
            return Ok(false);
        }
        row[slot] = label;
        row.sort_unstable();
        if self.queue.len() >= MAX_QUEUE {
            return Err("geodesic frontier budget exceeded".into());
        }
        self.queue.push(Reverse((label, v as u32)));
        Ok(true)
    }
    fn propagate(&mut self, g: &Graph) -> Result<(), String> {
        while let Some(Reverse((label, i))) = self.queue.pop() {
            let i = i as usize;
            if !self.best[i].contains(&label) {
                continue;
            }
            for &j in &g.links[i] {
                let j = j as usize;
                let d = f32::from_bits(label.0) + g.points[i].distance(g.points[j]);
                self.offer(j, label.1 as usize, d)?;
            }
        }
        Ok(())
    }
    fn weights(&self, v: usize) -> Result<VertexInfluence, String> {
        let labels = self.best[v];
        let nearest = f32::from_bits(labels[0].0);
        if !nearest.is_finite() {
            return Err("unreachable geodesic surface".into());
        }
        let mut row = VertexInfluence {
            joints: [0; 4],
            weights: [0.; 4],
        };
        // Compact support in units of the longest bounding-box side. Only
        // the distance difference matters far from the nearest anchor.
        for (i, (bits, bone)) in labels.into_iter().enumerate() {
            if bits == u32::MAX {
                break;
            }
            let x = (f32::from_bits(bits) - nearest) / 0.12;
            if x >= 1. {
                break;
            }
            row.joints[i] = bone;
            row.weights[i] = (1. - x * x).powi(3);
        }
        let sum = row.weights.iter().sum::<f32>();
        row.weights = row.weights.map(|w| w / sum);
        Ok(row)
    }
}
