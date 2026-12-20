//! Endpoint collapse, ordered by local plane error with a short-edge bias.
//! Only disjoint one-rings are modified in each pass. This keeps the link
//! and orientation tests valid until all chosen edges have been committed.

use super::{Face, Surface};
use glam::{DVec2, DVec3};

// Pin unusual high-valence vertices instead of spending quadratic time
// inspecting a fan authored with thousands of incident triangles.
const MAX_VALENCE: usize = 32;

#[derive(Default)]
pub(super) struct Budget {
    passes: usize,
    visits: usize,
    exhausted: bool,
}

struct Adjacency {
    offsets: Vec<u32>,
    incident: Vec<u32>,
    normals: Vec<DVec3>,
}

fn opposite([a, b, c]: Face, v: u32) -> [u32; 2] {
    if v == a {
        [b, c]
    } else if v == b {
        [c, a]
    } else {
        [a, b]
    }
}

#[derive(Clone, Copy, Default)]
struct Corner {
    first: u32,
    last: u32,
    face: u32,
}

impl Adjacency {
    fn new(mesh: &Surface<'_>, faces: &[Face]) -> Self {
        let mut offsets = vec![0u32; mesh.positions.len() + 1];
        let mut normals = Vec::with_capacity(faces.len());
        for &f in faces {
            for i in f {
                offsets[i as usize] += 1;
            }
            let [a, b, c] = f.map(|i| mesh.point(i));
            normals.push((b - a).cross(c - a).normalize());
        }
        let mut count = 0;
        for n in &mut offsets {
            count += *n;
            *n = count;
        }
        let mut incident = vec![0u32; count as usize];
        for (i, f) in faces.iter().enumerate() {
            for &v in f {
                let end = &mut offsets[v as usize];
                *end -= 1;
                incident[*end as usize] = i as u32;
            }
        }
        Self {
            offsets,
            incident,
            normals,
        }
    }

    fn at(&self, v: u32) -> &[u32] {
        let i = v as usize;
        &self.incident[self.offsets[i] as usize..self.offsets[i + 1] as usize]
    }

    // A removable vertex must have one oriented circular fan. Open
    // boundaries, bow ties, inconsistent winding and sharp creases stay put.
    fn fan<'a>(
        &self,
        faces: &[Face],
        v: u32,
        buf: &'a mut [Corner; MAX_VALENCE],
    ) -> Option<&'a [Corner]> {
        let incident = self.at(v);
        if !(3..=MAX_VALENCE).contains(&incident.len()) {
            return None;
        }
        let ring = &mut buf[..incident.len()];
        for (c, &face) in ring.iter_mut().zip(incident) {
            let [first, last] = opposite(faces[face as usize], v);
            *c = Corner { first, last, face };
        }
        for i in 1..ring.len() {
            let next = ring[i - 1].last;
            if ring[..i].iter().any(|c| c.first == next) {
                return None;
            }
            let j = ring[i..].iter().position(|c| c.first == next)?;
            ring.swap(i, i + j);
        }
        let mut prev = ring.last()?;
        if prev.last != ring[0].first {
            return None;
        }
        for c in ring.iter() {
            if self.normals[c.face as usize].dot(self.normals[prev.face as usize]) < 0.5 {
                return None;
            }
            prev = c;
        }
        Some(ring)
    }

    fn valid(
        &self,
        mesh: &Surface<'_>,
        faces: &[Face],
        src: u32,
        ring: &[Corner],
        j: usize,
    ) -> bool {
        let dst = ring[j].first;
        let left = ring[(j + ring.len() - 1) % ring.len()].first;
        let right = ring[j].last;
        // The intersection of the vertex links must be exactly the two
        // vertices opposite this edge. An existing face between them would
        // create a duplicate, e.g. collapsing a tetrahedron.
        for &f in self.at(dst) {
            let [a, b] = opposite(faces[f as usize], dst);
            if a == src || b == src {
                continue;
            }
            if (a == left && b == right) || (a == right && b == left) {
                return false;
            }
            for i in [a, b] {
                if i != left && i != right && ring.iter().any(|c| c.first == i) {
                    return false;
                }
            }
        }
        let p = mesh.point(dst);
        for c in ring {
            if c.first == dst || c.last == dst {
                continue;
            }
            let a = mesh.point(c.first) - p;
            let b = mesh.point(c.last) - p;
            let area = a.cross(b);
            let projected = area.dot(self.normals[c.face as usize]);
            if projected <= 0.
                || projected * projected < area.length_squared() * 0.04
                || projected < a.length_squared().max(b.length_squared()) * 1e-6
            {
                return false;
            }
            if let Some(uv) = mesh.uv {
                let get = |i: u32| DVec2::from_array(uv[i as usize].map(f64::from));
                let first = get(c.first);
                let edge = get(c.last) - first;
                let old = edge.perp_dot(get(src) - first);
                let new = edge.perp_dot(get(dst) - first);
                if old != 0. && old * new <= 0. {
                    return false;
                }
            }
        }
        true
    }

    fn best(
        &self,
        mesh: &Surface<'_>,
        faces: &[Face],
        src: u32,
        ring: &[Corner],
    ) -> Option<Candidate> {
        let a = src as usize;
        let p = mesh.point(src);
        // Collapsing along a constant-colour edge can still stretch a
        // neighbouring stripe into a long triangle. Keep both sides of
        // high-contrast painted seams fixed on animated meshes.
        if let (Some(colors), Some(_)) = (mesh.colors, mesh.weights) {
            if ring.iter().any(|c| {
                colors[a]
                    .iter()
                    .zip(colors[c.first as usize])
                    .any(|(x, y)| (*x - y).abs() > 0.18)
            }) {
                return None;
            }
        }
        let mut best = None;
        let mut score = f64::INFINITY;
        for (j, c) in ring.iter().enumerate() {
            let dst = c.first;
            let b = dst as usize;
            if self.at(dst).len() > MAX_VALENCE {
                continue;
            }
            let delta = mesh.point(dst) - p;
            let length = delta.length_squared();
            let mut cost = 0.025 * length;
            if cost >= score {
                continue;
            }
            // Sum squared distance to the current incident face planes.
            for corner in ring {
                let d = delta.dot(self.normals[corner.face as usize]);
                cost += d * d;
            }
            if !mesh.normals.is_empty() {
                let x = DVec3::from_array(mesh.normals[a].map(f64::from));
                let y = DVec3::from_array(mesh.normals[b].map(f64::from));
                if x.dot(y) < 0. {
                    continue;
                }
                cost += length * (x - y).length_squared() * 0.3;
            }
            if let Some(colors) = mesh.colors {
                let shade = colors[a]
                    .iter()
                    .zip(colors[b])
                    .map(|(&x, y)| (f64::from(x) - f64::from(y)).abs())
                    .sum::<f64>();
                cost += length * shade * 0.15;
            }
            if let Some(weights) = mesh.weights {
                let (s, t) = (weights[a], weights[b]);
                let mut overlap = 0.;
                for (joint, w) in s.joints.into_iter().zip(s.weights) {
                    if w > 0. {
                        if let Some(i) = t.joints.iter().position(|&k| k == joint) {
                            overlap += w.min(t.weights[i]);
                        }
                    }
                }
                if overlap <= 0. {
                    continue;
                }
                cost += length * f64::from(1. - overlap.min(1.)).powi(2) * 2.;
            }
            if cost < score && self.valid(mesh, faces, src, ring, j) {
                score = cost;
                best = Some(Candidate { src, dst, cost });
            }
        }
        best
    }
}

struct Candidate {
    src: u32,
    dst: u32,
    cost: f64,
}

fn pass(mesh: &Surface<'_>, faces: &mut Vec<Face>, locked: &[bool], limit: usize) -> bool {
    let adj = Adjacency::new(mesh, faces);
    let mut moves = Vec::new();
    let mut buf = [Corner::default(); MAX_VALENCE];
    for (i, &pin) in locked.iter().enumerate() {
        if pin {
            continue;
        }
        let Some(ring) = adj.fan(faces, i as u32, &mut buf) else {
            continue;
        };
        if let Some(m) = adj.best(mesh, faces, i as u32, ring) {
            moves.push(m);
        }
    }
    moves.sort_unstable_by(|a, b| a.cost.total_cmp(&b.cost).then(a.src.cmp(&b.src)));
    let mut busy = vec![false; locked.len()];
    let mut mapping: Vec<u32> = (0..locked.len() as u32).collect();
    let mut chosen = 0;
    for m in moves {
        let ring = adj.at(m.src);
        if ring
            .iter()
            .any(|&f| faces[f as usize].iter().any(|&i| busy[i as usize]))
        {
            continue;
        }
        for &f in ring {
            for i in faces[f as usize] {
                busy[i as usize] = true;
            }
        }
        mapping[m.src as usize] = m.dst;
        chosen += 1;
        if chosen == limit {
            break;
        }
    }
    if chosen == 0 {
        return false;
    }
    let before = faces.len();
    faces.retain_mut(|f| {
        *f = f.map(|i| mapping[i as usize]);
        let [a, b, c] = *f;
        a != b && b != c && c != a
    });
    debug_assert_eq!(before - faces.len(), 2 * chosen);
    true
}

pub(super) fn reduce(
    mesh: &Surface<'_>,
    faces: &mut Vec<Face>,
    locked: &[bool],
    target: usize,
    budget: &mut Budget,
) -> &'static str {
    while faces.len() > target + 1 {
        if budget.exhausted {
            return "constraints";
        }
        let visits = 3 * faces.len() + locked.len();
        if budget.passes >= 64 || budget.visits + visits > 64_000_000 {
            return "work_budget";
        }
        budget.passes += 1;
        budget.visits += visits;
        if !pass(mesh, faces, locked, (faces.len() - target) / 2) {
            budget.exhausted = true;
            return "constraints";
        }
    }
    if faces.len() == target {
        "target"
    } else {
        "triangle_pair"
    }
}
