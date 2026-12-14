//! 2D Polygon Navigation Mesh (`NavigationRegion2D` via ear-clipping + portal A* +
//! Funnel shortest-path smoothing) & ORCA/RVO multi-agent crowd avoidance (`W2D-9`).

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use serde::{Deserialize, Serialize};

fn default_nav_layers() -> u32 {
    1
}

/// Authored walkable 2D polygon boundary in CCW or CW order, plus optional interior holes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NavPolygon2d {
    pub vertices: Vec<[f32; 2]>,
    #[serde(default)]
    pub holes: Vec<Vec<[f32; 2]>>,
    #[serde(default = "default_nav_layers")]
    pub navigation_layers: u32,
}

fn signed_area(pts: &[[f32; 2]]) -> f32 {
    let mut a = 0.0f32;
    for i in 0..pts.len() {
        let j = (i + 1) % pts.len();
        a += pts[i][0] * pts[j][1] - pts[j][0] * pts[i][1];
    }
    a * 0.5
}

/// Splices CW interior holes into a CCW outer boundary using rightmost-vertex ray bridging
/// so standard [`ear_clip_triangulate`] produces a watertight holed navigation mesh.
pub fn stitch_polygon_holes(outer: &[[f32; 2]], holes: &[Vec<[f32; 2]>]) -> Vec<[f32; 2]> {
    if outer.len() < 3 || holes.is_empty() {
        return outer.to_vec();
    }
    let mut ring = outer.to_vec();
    if signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    let mut sorted_holes: Vec<Vec<[f32; 2]>> = holes
        .iter()
        .filter(|h| h.len() >= 3)
        .map(|h| {
            let mut hh = h.clone();
            if signed_area(&hh) > 0.0 {
                hh.reverse();
            }
            hh
        })
        .collect();
    // Process from rightmost hole to leftmost so prior bridges stay strictly left of remaining holes.
    sorted_holes.sort_by(|a, b| {
        let ma = a.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
        let mb = b.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
        mb.total_cmp(&ma)
    });

    for hole in sorted_holes {
        let (m_idx, &m_pt) = hole
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a[0].total_cmp(&b[0]))
            .unwrap();
        // Raycast +X from `m_pt` against current ring to find closest visible edge and endpoint.
        let mut best_ix = f32::INFINITY;
        let mut best_edge_end = 0usize;
        let rlen = ring.len();
        for i in 0..rlen {
            let a = ring[i];
            let b = ring[(i + 1) % rlen];
            let crosses_y = (a[1] <= m_pt[1] && b[1] > m_pt[1]) || (b[1] <= m_pt[1] && a[1] > m_pt[1]);
            if !crosses_y {
                continue;
            }
            let t = (m_pt[1] - a[1]) / (b[1] - a[1]);
            let ix = a[0] + t * (b[0] - a[0]);
            if ix >= m_pt[0] && ix < best_ix {
                best_ix = ix;
                let end_i = if a[0] >= b[0] { i } else { (i + 1) % rlen };
                best_edge_end = end_i;
            }
        }
        if !best_ix.is_finite() {
            // Fallback: pick nearest vertex in `ring`
            best_edge_end = (0..rlen)
                .min_by(|&ia, &ib| dist2(ring[ia], m_pt).total_cmp(&dist2(ring[ib], m_pt)))
                .unwrap_or(0);
        } else {
            // Refine if any reflex ring vertex lies inside triangle `(m_pt, (best_ix, m_pt.y), ring[best_edge_end])`
            let i_pt = [best_ix, m_pt[1]];
            let p_pt = ring[best_edge_end];
            let mut best_cos = -2.0f32;
            let mut chosen = best_edge_end;
            let base_d = dist(m_pt, p_pt).max(1e-5);
            let p_cos = (p_pt[0] - m_pt[0]) / base_d;
            best_cos = best_cos.max(p_cos);
            for (k, &vk) in ring.iter().enumerate() {
                if k == best_edge_end || vk[0] < m_pt[0] {
                    continue;
                }
                if point_in_tri(vk, m_pt, i_pt, p_pt) {
                    let dk = dist(m_pt, vk).max(1e-5);
                    let c = (vk[0] - m_pt[0]) / dk;
                    if c > best_cos {
                        best_cos = c;
                        chosen = k;
                    }
                }
            }
            best_edge_end = chosen;
        }

        // Exact Eberly keyhole splice between `ring[best_edge_end]` and `hole[m_idx]`.
        let mut next_ring = Vec::with_capacity(rlen + hole.len() + 2);
        for &p in &ring[..=best_edge_end] {
            next_ring.push(p);
        }
        for k in 0..=hole.len() {
            next_ring.push(hole[(m_idx + k) % hole.len()]);
        }
        for &p in &ring[best_edge_end..] {
            next_ring.push(p);
        }
        ring = next_ring;
    }
    ring
}

fn point_in_tri_strict(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let cross = |o: [f32; 2], u: [f32; 2], v: [f32; 2]| {
        (u[0] - o[0]) * (v[1] - o[1]) - (u[1] - o[1]) * (v[0] - o[0])
    };
    let d1 = cross(p, a, b);
    let d2 = cross(p, b, c);
    let d3 = cross(p, c, a);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

fn triangulate_nav_ring(points: &[[f32; 2]]) -> Vec<[usize; 3]> {
    let n = points.len();
    if n < 3 {
        return Vec::new();
    }
    if n == 3 {
        return vec![[0, 1, 2]];
    }
    let mut area = 0.0f32;
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        area += a[0] * b[1] - b[0] * a[1];
    }
    let mut indices: Vec<usize> = (0..n).collect();
    if area < 0.0 {
        indices.reverse();
    }

    let mut tris = Vec::with_capacity(n.saturating_sub(2));
    let mut guard = 0usize;
    let max_iters = n * n * 3;
    while indices.len() > 3 && guard < max_iters {
        guard += 1;
        let m = indices.len();
        let mut clipped = false;
        for i in 0..m {
            let ia = indices[(i + m - 1) % m];
            let ib = indices[i];
            let ic = indices[(i + 1) % m];
            let a = points[ia];
            let b = points[ib];
            let c = points[ic];
            let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if cross <= 1e-6 {
                continue;
            }
            let contains_other = indices.iter().any(|&ik| {
                if ik == ia || ik == ib || ik == ic {
                    return false;
                }
                let p = points[ik];
                // Keyhole bridge duplicates ring/hole endpoint coords; skip coincident corners.
                if dist2(p, a) < 1e-8 || dist2(p, b) < 1e-8 || dist2(p, c) < 1e-8 {
                    return false;
                }
                point_in_tri_strict(p, a, b, c)
            });
            if !contains_other {
                tris.push([ia, ib, ic]);
                indices.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if indices.len() == 3 {
        tris.push([indices[0], indices[1], indices[2]]);
    }
    tris
}

/// One triangle inside a [`NavigationRegion2d`], with up to 3 portal edge neighbors.
#[derive(Clone, Debug, PartialEq)]
pub struct NavTri2d {
    pub vertices: [[f32; 2]; 3],
    pub center: [f32; 2],
    /// `neighbors[e]` is `Some(other_tri)` across edge `e -> (e+1)%3`.
    pub neighbors: [Option<usize>; 3],
}

/// Triangulated walkable polygon region supporting shortest-path A* + funnel smoothing.
#[derive(Clone, Debug, PartialEq)]
pub struct NavigationRegion2d {
    pub boundary: Vec<[f32; 2]>,
    pub triangles: Vec<NavTri2d>,
}

impl NavigationRegion2d {
    pub fn from_nav_polygon(poly: &NavPolygon2d) -> Result<Self, String> {
        let stitched = stitch_polygon_holes(&poly.vertices, &poly.holes);
        Self::from_polygon(&stitched)
    }

    pub fn from_polygon(vertices: &[[f32; 2]]) -> Result<Self, String> {
        if vertices.len() < 3 {
            return Err("navmesh2d: polygon needs at least 3 vertices".into());
        }
        let tris_idx = triangulate_nav_ring(vertices);
        if tris_idx.is_empty() {
            return Err("navmesh2d: ear-clip triangulation produced zero triangles".into());
        }
        let mut triangles: Vec<NavTri2d> = tris_idx
            .into_iter()
            .map(|[a, b, c]| {
                let mut va = vertices[a];
                let mut vb = vertices[b];
                let mut vc = vertices[c];
                // Ensure consistent CCW winding (`cross > 0`) for funnel left/right tests.
                if cross2(va, vb, vc) < 0.0 {
                    std::mem::swap(&mut vb, &mut vc);
                    va = vertices[a];
                }
                let center = [
                    (va[0] + vb[0] + vc[0]) / 3.0,
                    (va[1] + vb[1] + vc[1]) / 3.0,
                ];
                NavTri2d {
                    vertices: [va, vb, vc],
                    center,
                    neighbors: [None, None, None],
                }
            })
            .collect();

        // Build shared-edge portal graph using quantized endpoint keys
        let quant = |p: [f32; 2]| -> (i64, i64) {
            ((p[0] * 1000.0).round() as i64, (p[1] * 1000.0).round() as i64)
        };
        let mut edge_map: HashMap<((i64, i64), (i64, i64)), (usize, usize)> = HashMap::new();
        for (ti, tri) in triangles.iter().enumerate() {
            for e in 0..3 {
                let k0 = quant(tri.vertices[e]);
                let k1 = quant(tri.vertices[(e + 1) % 3]);
                edge_map.insert((k0, k1), (ti, e));
            }
        }
        for ti in 0..triangles.len() {
            for e in 0..3 {
                let k0 = quant(triangles[ti].vertices[e]);
                let k1 = quant(triangles[ti].vertices[(e + 1) % 3]);
                if let Some(&(other, _)) = edge_map.get(&(k1, k0)) {
                    if other != ti {
                        triangles[ti].neighbors[e] = Some(other);
                    }
                }
            }
        }

        Ok(Self {
            boundary: vertices.to_vec(),
            triangles,
        })
    }

    pub fn contains_point(&self, p: [f32; 2]) -> Option<usize> {
        for (idx, t) in self.triangles.iter().enumerate() {
            if point_in_tri(p, t.vertices[0], t.vertices[1], t.vertices[2]) {
                return Some(idx);
            }
        }
        None
    }

    pub fn clamp_point(&self, p: [f32; 2]) -> (usize, [f32; 2]) {
        if let Some(ti) = self.contains_point(p) {
            return (ti, p);
        }
        let mut best_ti = 0;
        let mut best_pt = self.triangles[0].center;
        let mut best_d2 = f32::MAX;
        for (ti, t) in self.triangles.iter().enumerate() {
            for e in 0..3 {
                let q = closest_point_on_segment(p, t.vertices[e], t.vertices[(e + 1) % 3]);
                let d2 = dist2(p, q);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_ti = ti;
                    best_pt = q;
                }
            }
        }
        (best_ti, best_pt)
    }

    /// Computes a shortest corner-hugging polyline from `start` to `goal` via triangle A* + funnel.
    pub fn find_path(&self, start: [f32; 2], goal: [f32; 2]) -> Vec<[f32; 2]> {
        if self.triangles.is_empty() {
            return Vec::new();
        }
        let (start_ti, start_pt) = self.clamp_point(start);
        let (goal_ti, goal_pt) = self.clamp_point(goal);
        if start_ti == goal_ti {
            return vec![start_pt, goal_pt];
        }
        let Some(tri_chain) = self.astar_triangles(start_ti, goal_ti, goal_pt) else {
            return Vec::new();
        };
        if tri_chain.len() <= 1 {
            return vec![start_pt, goal_pt];
        }

        // Collect portal edges along triangle chain
        let mut portals: Vec<([f32; 2], [f32; 2])> = Vec::with_capacity(tri_chain.len() + 1);
        portals.push((start_pt, start_pt));
        for win in tri_chain.windows(2) {
            let a = &self.triangles[win[0]];
            let b_idx = win[1];
            for e in 0..3 {
                if a.neighbors[e] == Some(b_idx) {
                    // Since triangles are CCW, traveling out edge (e -> e+1) puts v[e] on RIGHT and v[e+1] on LEFT
                    let right = a.vertices[e];
                    let left = a.vertices[(e + 1) % 3];
                    portals.push((left, right));
                    break;
                }
            }
        }
        portals.push((goal_pt, goal_pt));
        funnel_smooth(&portals)
    }

    fn astar_triangles(&self, start_ti: usize, goal_ti: usize, goal_pt: [f32; 2]) -> Option<Vec<usize>> {
        let n = self.triangles.len();
        let mut g_score = vec![f32::INFINITY; n];
        let mut came_from = vec![None::<usize>; n];
        let mut heap = BinaryHeap::new();

        g_score[start_ti] = 0.0;
        heap.push(TriHeapItem {
            f: dist(self.triangles[start_ti].center, goal_pt),
            idx: start_ti,
        });

        while let Some(TriHeapItem { idx, .. }) = heap.pop() {
            if idx == goal_ti {
                let mut chain = vec![goal_ti];
                let mut cur = goal_ti;
                while let Some(prev) = came_from[cur] {
                    chain.push(prev);
                    cur = prev;
                }
                chain.reverse();
                return Some(chain);
            }
            for &nb_opt in &self.triangles[idx].neighbors {
                let Some(nb) = nb_opt else { continue };
                let step = dist(self.triangles[idx].center, self.triangles[nb].center);
                let tent_g = g_score[idx] + step;
                if tent_g < g_score[nb] {
                    came_from[nb] = Some(idx);
                    g_score[nb] = tent_g;
                    let f = tent_g + dist(self.triangles[nb].center, goal_pt);
                    heap.push(TriHeapItem { f, idx: nb });
                }
            }
        }
        None
    }
}

#[derive(Clone, Copy, PartialEq)]
struct TriHeapItem {
    f: f32,
    idx: usize,
}

impl Eq for TriHeapItem {}

impl Ord for TriHeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.partial_cmp(&self.f).unwrap_or(Ordering::Equal)
    }
}

impl PartialOrd for TriHeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn cross2(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn dist2(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    dx * dx + dy * dy
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    dist2(a, b).sqrt()
}

fn same_pt(a: [f32; 2], b: [f32; 2]) -> bool {
    dist2(a, b) < 1e-6
}

fn point_in_tri(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let c1 = cross2(a, b, p);
    let c2 = cross2(b, c, p);
    let c3 = cross2(c, a, p);
    let has_neg = (c1 < -1e-4) || (c2 < -1e-4) || (c3 < -1e-4);
    let has_pos = (c1 > 1e-4) || (c2 > 1e-4) || (c3 > 1e-4);
    !(has_neg && has_pos)
}

fn closest_point_on_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    let abx = b[0] - a[0];
    let aby = b[1] - a[1];
    let denom = abx * abx + aby * aby;
    if denom < 1e-8 {
        return a;
    }
    let t = (((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / denom).clamp(0.0, 1.0);
    [a[0] + abx * t, a[1] + aby * t]
}

fn funnel_smooth(portals: &[([f32; 2], [f32; 2])]) -> Vec<[f32; 2]> {
    if portals.len() < 2 {
        return portals.iter().map(|p| p.0).collect();
    }
    let mut path = Vec::new();
    let mut apex = portals[0].0;
    let mut left = portals[0].0;
    let mut right = portals[0].1;
    let mut left_i = 0usize;
    let mut right_i = 0usize;
    path.push(apex);

    let mut i = 1usize;
    while i < portals.len() {
        let (p_left, p_right) = portals[i];

        // Update right vertex
        if cross2(apex, right, p_right) >= -1e-5 {
            if same_pt(apex, right) || cross2(apex, left, p_right) <= 1e-5 {
                right = p_right;
                right_i = i;
            } else {
                path.push(left);
                apex = left;
                right = apex;
                right_i = left_i;
                i = left_i + 1;
                continue;
            }
        }

        // Update left vertex
        if cross2(apex, left, p_left) <= 1e-5 {
            if same_pt(apex, left) || cross2(apex, right, p_left) >= -1e-5 {
                left = p_left;
                left_i = i;
            } else {
                path.push(right);
                apex = right;
                left = apex;
                left_i = right_i;
                i = right_i + 1;
                continue;
            }
        }
        i += 1;
    }

    let goal = portals[portals.len() - 1].0;
    if !same_pt(*path.last().unwrap(), goal) {
        path.push(goal);
    }
    path
}

/// Ramer-Douglas-Peucker polyline path simplification preserving endpoints within `epsilon`.
pub fn simplify_path_rdp(pts: &[[f32; 2]], epsilon: f32) -> Vec<[f32; 2]> {
    if pts.len() <= 2 || epsilon <= 0.0 {
        return pts.to_vec();
    }
    let first = pts[0];
    let last = *pts.last().unwrap();
    let mut max_d = 0.0f32;
    let mut idx = 0usize;
    for (i, &p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let proj = closest_point_on_segment(p, first, last);
        let d = dist(p, proj);
        if d > max_d {
            max_d = d;
            idx = i;
        }
    }
    if max_d > epsilon {
        let mut left = simplify_path_rdp(&pts[..=idx], epsilon);
        let right = simplify_path_rdp(&pts[idx..], epsilon);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![first, last]
    }
}

/// Off-mesh jump/bridge/portal traversal edge (`Godot NavigationLink2D`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NavigationLink2D {
    pub id: String,
    pub start: [f32; 2],
    pub end: [f32; 2],
    #[serde(default = "default_true")]
    pub bidirectional: bool,
    #[serde(default = "default_link_cost")]
    pub cost: f32,
    #[serde(default = "default_nav_layers")]
    pub navigation_layers: u32,
}

fn default_true() -> bool {
    true
}
fn default_link_cost() -> f32 {
    1.0
}

/// Dynamic or static disk/polygon obstacle (`Godot NavigationObstacle2D`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NavigationObstacle2D {
    pub id: String,
    pub pos: [f32; 2],
    #[serde(default = "default_obs_radius")]
    pub radius: f32,
    #[serde(default)]
    pub vertices: Vec<[f32; 2]>,
    #[serde(default = "default_true")]
    pub active: bool,
}

fn default_obs_radius() -> f32 {
    0.45
}

/// Multi-region navigation map welding shared boundaries + traversing [`NavigationLink2D`]s
/// with [`navigation_layers`] bitmask filtering (`W2D-14`).
#[derive(Clone, Debug, Default)]
pub struct NavigationMap2d {
    pub regions: Vec<(u32, NavigationRegion2d)>,
    pub links: Vec<NavigationLink2D>,
    pub obstacles: Vec<NavigationObstacle2D>,
}

impl NavigationMap2d {
    pub fn from_docs(
        polygons: &[NavPolygon2d],
        links: Vec<NavigationLink2D>,
        obstacles: Vec<NavigationObstacle2D>,
    ) -> Result<Self, String> {
        let mut regions = Vec::with_capacity(polygons.len());
        for p in polygons {
            let r = NavigationRegion2d::from_nav_polygon(p)?;
            regions.push((p.navigation_layers, r));
        }
        Ok(Self {
            regions,
            links,
            obstacles,
        })
    }

    pub fn first_region(&self) -> Option<&NavigationRegion2d> {
        self.regions.first().map(|(_, r)| r)
    }

    pub fn clamp_point(&self, p: [f32; 2], layer_mask: u32) -> (usize, [f32; 2]) {
        let mut best_ri = 0usize;
        let mut best_pt = p;
        let mut best_d2 = f32::MAX;
        for (ri, (layers, reg)) in self.regions.iter().enumerate() {
            if (*layers & layer_mask) == 0 {
                continue;
            }
            let (_, cp) = reg.clamp_point(p);
            let d2 = dist2(p, cp);
            if d2 < best_d2 {
                best_d2 = d2;
                best_ri = ri;
                best_pt = cp;
            }
        }
        (best_ri, best_pt)
    }

    /// Routes from `start` to `goal` across welded adjacent regions and active [`NavigationLink2D`]s.
    pub fn find_path(&self, start: [f32; 2], goal: [f32; 2], layer_mask: u32) -> Vec<[f32; 2]> {
        let active_regs: Vec<(usize, &NavigationRegion2d)> = self
            .regions
            .iter()
            .enumerate()
            .filter(|(_, (l, _))| (*l & layer_mask) != 0)
            .map(|(i, (_, r))| (i, r))
            .collect();
        if active_regs.is_empty() {
            return vec![start, goal];
        }
        let (sr_idx, s_pt) = self.clamp_point(start, layer_mask);
        let (gr_idx, g_pt) = self.clamp_point(goal, layer_mask);
        if sr_idx == gr_idx {
            let mut p = self.regions[sr_idx].1.find_path(s_pt, g_pt);
            if p.len() >= 3 {
                p = simplify_path_rdp(&p, 0.02);
            }
            return p;
        }

        // Build compact waypoint graph connecting start/goal and active link/seam portals across regions
        let mut portals: Vec<(usize, [f32; 2])> = vec![(sr_idx, s_pt), (gr_idx, g_pt)];
        for &(ri, reg) in &active_regs {
            for tri in &reg.triangles {
                for e in 0..3 {
                    if tri.neighbors[e].is_none() {
                        let a = tri.vertices[e];
                        let b = tri.vertices[(e + 1) % 3];
                        let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
                        for &(rj, other) in &active_regs {
                            if rj <= ri {
                                continue;
                            }
                            let (_, cp) = other.clamp_point(mid);
                            if dist(mid, cp) < 0.08 {
                                portals.push((ri, mid));
                                portals.push((rj, cp));
                            }
                        }
                    }
                }
            }
        }
        let n_base = portals.len();
        let mut edges: Vec<Vec<(usize, f32)>> = vec![Vec::new(); n_base + self.links.len() * 2];
        for i in 0..n_base {
            for j in (i + 1)..n_base {
                let (ri, pi) = portals[i];
                let (rj, pj) = portals[j];
                if ri == rj {
                    let sub = self.regions[ri].1.find_path(pi, pj);
                    let w: f32 = sub.windows(2).map(|w| dist(w[0], w[1])).sum();
                    edges[i].push((j, w));
                    edges[j].push((i, w));
                } else if dist(pi, pj) < 0.1 {
                    edges[i].push((j, 0.05));
                    edges[j].push((i, 0.05));
                }
            }
        }
        for link in &self.links {
            if (link.navigation_layers & layer_mask) == 0 {
                continue;
            }
            let (ra, pa) = self.clamp_point(link.start, layer_mask);
            let (rb, pb) = self.clamp_point(link.end, layer_mask);
            if dist(pa, link.start) > 1.2 || dist(pb, link.end) > 1.2 {
                continue;
            }
            let ia = portals.len();
            portals.push((ra, pa));
            let ib = portals.len();
            portals.push((rb, pb));
            for i in 0..ia {
                if portals[i].0 == ra {
                    let sub = self.regions[ra].1.find_path(portals[i].1, pa);
                    let w: f32 = sub.windows(2).map(|w| dist(w[0], w[1])).sum();
                    edges[i].push((ia, w));
                    edges[ia].push((i, w));
                }
                if portals[i].0 == rb {
                    let sub = self.regions[rb].1.find_path(portals[i].1, pb);
                    let w: f32 = sub.windows(2).map(|w| dist(w[0], w[1])).sum();
                    edges[i].push((ib, w));
                    edges[ib].push((i, w));
                }
            }
            let c = dist(pa, pb) * link.cost.max(0.1);
            edges[ia].push((ib, c));
            if link.bidirectional {
                edges[ib].push((ia, c));
            }
        }

        // Dijkstra from node 0 (start) to node 1 (goal)
        let nn = portals.len();
        let mut g_cost = vec![f32::MAX; nn];
        let mut parent = vec![None::<usize>; nn];
        let mut pq = BinaryHeap::new();
        g_cost[0] = 0.0;
        pq.push(TriHeapItem { f: 0.0, idx: 0 });
        while let Some(cur) = pq.pop() {
            if cur.idx == 1 {
                break;
            }
            if cur.f > g_cost[cur.idx] + 1e-4 {
                continue;
            }
            for &(nxt, w) in &edges[cur.idx] {
                let nc = g_cost[cur.idx] + w;
                if nc < g_cost[nxt] {
                    g_cost[nxt] = nc;
                    parent[nxt] = Some(cur.idx);
                    pq.push(TriHeapItem { f: nc, idx: nxt });
                }
            }
        }
        if parent[1].is_none() {
            return vec![s_pt, g_pt];
        }
        let mut chain = Vec::new();
        let mut cur = Some(1usize);
        while let Some(i) = cur {
            chain.push(i);
            cur = parent[i];
        }
        chain.reverse();
        let mut full = Vec::new();
        for w in chain.windows(2) {
            let (ra, pa) = portals[w[0]];
            let (rb, pb) = portals[w[1]];
            let mut seg = if ra == rb {
                self.regions[ra].1.find_path(pa, pb)
            } else {
                vec![pa, pb]
            };
            if !full.is_empty() && !seg.is_empty() && dist(*full.last().unwrap(), seg[0]) < 1e-3 {
                seg.remove(0);
            }
            full.extend(seg);
        }
        simplify_path_rdp(&full, 0.02)
    }
}

/// Crowd agent using NavMesh waypoint steering + reciprocal velocity obstacle avoidance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RvoAgent2d {
    pub id: String,
    pub pos: [f32; 2],
    #[serde(default)]
    pub vel: [f32; 2],
    pub goal: [f32; 2],
    #[serde(default = "default_radius")]
    pub radius: f32,
    #[serde(default = "default_speed")]
    pub max_speed: f32,
}

fn default_radius() -> f32 {
    0.35
}
fn default_speed() -> f32 {
    2.4
}

/// Multi-agent reciprocal collision avoidance simulator (`ORCA/RVO-style`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RvoCrowd2d {
    pub agents: Vec<RvoAgent2d>,
    pub neighbor_dist: f32,
    pub time_horizon: f32,
}

impl Default for RvoCrowd2d {
    fn default() -> Self {
        Self {
            agents: Vec::new(),
            neighbor_dist: 3.5,
            time_horizon: 1.5,
        }
    }
}

/// 2D ORCA half-plane `point + t * dir`, constraining velocity `(v - point) dot (-perp(dir)) >= 0`.
#[derive(Clone, Copy, Debug)]
pub struct OrcaLine2d {
    pub point: [f32; 2],
    pub dir: [f32; 2], // normalized direction; allowed half-plane is to the LEFT of `dir` (`det(dir, v - point) >= 0`)
}

fn det2(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

fn solve_orca_1d(
    lines: &[OrcaLine2d],
    line_no: usize,
    radius: f32,
    opt_vel: [f32; 2],
    direction_opt: bool,
) -> Option<[f32; 2]> {
    let l = lines[line_no];
    let dot_p = l.point[0] * l.dir[0] + l.point[1] * l.dir[1];
    let disc = dot_p * dot_p + radius * radius - (l.point[0] * l.point[0] + l.point[1] * l.point[1]);
    if disc < 0.0 {
        return None;
    }
    let sqrt_d = disc.sqrt();
    let mut t_left = -dot_p - sqrt_d;
    let mut t_right = -dot_p + sqrt_d;

    for &other in lines.iter().take(line_no) {
        let denom = det2(l.dir, other.dir);
        let diff = [l.point[0] - other.point[0], l.point[1] - other.point[1]];
        let num = det2(other.dir, diff);
        if denom.abs() <= 1e-5 {
            if num < 0.0 {
                return None;
            }
            continue;
        }
        let t = num / denom;
        if denom >= 0.0 {
            t_right = t_right.min(t);
        } else {
            t_left = t_left.max(t);
        }
        if t_left > t_right {
            return None;
        }
    }
    let t = if direction_opt {
        if opt_vel[0] * l.dir[0] + opt_vel[1] * l.dir[1] > 0.0 {
            t_right
        } else {
            t_left
        }
    } else {
        ((opt_vel[0] - l.point[0]) * l.dir[0] + (opt_vel[1] - l.point[1]) * l.dir[1])
            .clamp(t_left, t_right)
    };
    Some([l.point[0] + t * l.dir[0], l.point[1] + t * l.dir[1]])
}

fn solve_orca_2d(
    lines: &[OrcaLine2d],
    radius: f32,
    opt_vel: [f32; 2],
    direction_opt: bool,
) -> (usize, [f32; 2]) {
    let mut res = if direction_opt {
        [opt_vel[0] * radius, opt_vel[1] * radius]
    } else {
        let spd = opt_vel[0].hypot(opt_vel[1]);
        if spd > radius {
            [opt_vel[0] / spd * radius, opt_vel[1] / spd * radius]
        } else {
            opt_vel
        }
    };
    for i in 0..lines.len() {
        let l = lines[i];
        let diff = [l.point[0] - res[0], l.point[1] - res[1]];
        if det2(l.dir, diff) > 0.0 {
            let Some(cand) = solve_orca_1d(lines, i, radius, opt_vel, direction_opt) else {
                return (i, res);
            };
            res = cand;
        }
    }
    (lines.len(), res)
}

fn solve_orca_3d(
    lines: &[OrcaLine2d],
    num_obst_lines: usize,
    begin_line: usize,
    radius: f32,
    mut res: [f32; 2],
) -> [f32; 2] {
    let mut distance = 0.0f32;
    for i in begin_line..lines.len() {
        let diff_cur = [lines[i].point[0] - res[0], lines[i].point[1] - res[1]];
        if det2(lines[i].dir, diff_cur) > distance {
            let mut proj_lines = Vec::with_capacity(i);
            proj_lines.extend_from_slice(&lines[..num_obst_lines]);
            for j in num_obst_lines..i {
                let determinant = det2(lines[i].dir, lines[j].dir);
                let point = if determinant.abs() <= 1e-5 {
                    if lines[i].dir[0] * lines[j].dir[0] + lines[i].dir[1] * lines[j].dir[1] > 0.0 {
                        continue;
                    }
                    [
                        0.5 * (lines[i].point[0] + lines[j].point[0]),
                        0.5 * (lines[i].point[1] + lines[j].point[1]),
                    ]
                } else {
                    let diff_ij = [
                        lines[i].point[0] - lines[j].point[0],
                        lines[i].point[1] - lines[j].point[1],
                    ];
                    let factor = det2(lines[j].dir, diff_ij) / determinant;
                    [
                        lines[i].point[0] + factor * lines[i].dir[0],
                        lines[i].point[1] + factor * lines[i].dir[1],
                    ]
                };
                let dx = lines[j].dir[0] - lines[i].dir[0];
                let dy = lines[j].dir[1] - lines[i].dir[1];
                let dlen = dx.hypot(dy);
                if dlen <= 1e-6 {
                    continue;
                }
                proj_lines.push(OrcaLine2d {
                    point,
                    dir: [dx / dlen, dy / dlen],
                });
            }
            let temp = res;
            let opt_dir = [-lines[i].dir[1], lines[i].dir[0]];
            let (fail, cand) = solve_orca_2d(&proj_lines, radius, opt_dir, true);
            if fail >= proj_lines.len() {
                res = cand;
            } else {
                res = temp;
            }
            distance = det2(lines[i].dir, [lines[i].point[0] - res[0], lines[i].point[1] - res[1]]);
        }
    }
    res
}

pub fn solve_orca_velocity_with_obstacles(
    lines: &[OrcaLine2d],
    num_obst_lines: usize,
    max_speed: f32,
    pref: [f32; 2],
) -> [f32; 2] {
    let (fail, res) = solve_orca_2d(lines, max_speed, pref, false);
    if fail < lines.len() {
        solve_orca_3d(lines, num_obst_lines, fail, max_speed, res)
    } else {
        res
    }
}

pub fn solve_orca_velocity(
    lines: &[OrcaLine2d],
    max_speed: f32,
    pref: [f32; 2],
) -> [f32; 2] {
    solve_orca_velocity_with_obstacles(lines, 0, max_speed, pref)
}

fn compute_circle_vo_line(
    ag_pos: [f32; 2],
    ag_vel: [f32; 2],
    other_pos: [f32; 2],
    other_vel: [f32; 2],
    combined_r: f32,
    inv_tau: f32,
    inv_dt: f32,
    responsibility: f32,
) -> OrcaLine2d {
    let rel_pos = [other_pos[0] - ag_pos[0], other_pos[1] - ag_pos[1]];
    let rel_vel = [ag_vel[0] - other_vel[0], ag_vel[1] - other_vel[1]];
    let d2 = rel_pos[0] * rel_pos[0] + rel_pos[1] * rel_pos[1];
    let combined_r2 = combined_r * combined_r;
    let (u, dir) = if d2 > combined_r2 {
        let w = [
            rel_vel[0] - inv_tau * rel_pos[0],
            rel_vel[1] - inv_tau * rel_pos[1],
        ];
        let wlen2 = w[0] * w[0] + w[1] * w[1];
        let dot_w = w[0] * rel_pos[0] + w[1] * rel_pos[1];
        if dot_w < 0.0 && dot_w * dot_w > combined_r2 * wlen2 {
            let wlen = wlen2.sqrt().max(1e-5);
            let uw = [w[0] / wlen, w[1] / wlen];
            let dir = [uw[1], -uw[0]];
            let mag = combined_r * inv_tau - wlen;
            ([uw[0] * mag, uw[1] * mag], dir)
        } else {
            let leg = (d2 - combined_r2).sqrt().max(1e-5);
            let det_w = det2(rel_pos, w);
            let dir = if det_w > 0.0 {
                [
                    (rel_pos[0] * leg - rel_pos[1] * combined_r) / d2,
                    (rel_pos[0] * combined_r + rel_pos[1] * leg) / d2,
                ]
            } else {
                [
                    -(rel_pos[0] * leg + rel_pos[1] * combined_r) / d2,
                    -(-rel_pos[0] * combined_r + rel_pos[1] * leg) / d2,
                ]
            };
            let dlen = dir[0].hypot(dir[1]).max(1e-5);
            let dir_n = [dir[0] / dlen, dir[1] / dlen];
            let dot_rv = rel_vel[0] * dir_n[0] + rel_vel[1] * dir_n[1];
            let u = [
                dot_rv * dir_n[0] - rel_vel[0],
                dot_rv * dir_n[1] - rel_vel[1],
            ];
            (u, dir_n)
        }
    } else {
        let w = [
            rel_vel[0] - inv_dt * rel_pos[0],
            rel_vel[1] - inv_dt * rel_pos[1],
        ];
        let wlen = w[0].hypot(w[1]).max(1e-5);
        let uw = [w[0] / wlen, w[1] / wlen];
        (
            [
                uw[0] * (combined_r * inv_dt - wlen),
                uw[1] * (combined_r * inv_dt - wlen),
            ],
            [uw[1], -uw[0]],
        )
    };
    OrcaLine2d {
        point: [
            ag_vel[0] + responsibility * u[0],
            ag_vel[1] + responsibility * u[1],
        ],
        dir,
    }
}

impl RvoCrowd2d {
    pub fn step(&mut self, dt: f32, nav: Option<&NavigationRegion2d>) {
        self.step_with_obstacles(dt, nav, &[]);
    }

    pub fn step_with_obstacles(
        &mut self,
        dt: f32,
        nav: Option<&NavigationRegion2d>,
        obstacles: &[NavigationObstacle2D],
    ) {
        let dt = dt.clamp(1e-4, 0.1);
        let inv_tau = 1.0 / self.time_horizon.max(0.25);
        let n = self.agents.len();
        let mut next_vels = vec![[0.0f32; 2]; n];

        for i in 0..n {
            let ag = &self.agents[i];
            let target = if let Some(region) = nav {
                let path = region.find_path(ag.pos, ag.goal);
                if path.len() >= 2 && dist(ag.pos, path[1]) > 0.05 {
                    path[1]
                } else {
                    ag.goal
                }
            } else {
                ag.goal
            };

            let dx = target[0] - ag.pos[0];
            let dy = target[1] - ag.pos[1];
            let d = dx.hypot(dy);
            let pref_dir = if d >= 0.05 { [dx / d, dy / d] } else { [0.0, 0.0] };
            let right = [pref_dir[1], -pref_dir[0]];
            let mut pref = if d < 0.05 {
                [0.0, 0.0]
            } else {
                let spd = ag.max_speed.min(d / dt);
                [pref_dir[0] * spd, pref_dir[1] * spd]
            };

            let mut orca_lines: Vec<OrcaLine2d> = Vec::new();
            let inv_tau_obs = 1.0 / (self.time_horizon * 0.8).max(0.25);
            let inv_dt = 1.0 / dt;

            // Static / dynamic NavigationObstacle2D circular Velocity Obstacles (full responsibility = 1.0)
            for obs in obstacles {
                if !obs.active {
                    continue;
                }
                let rel_pos = [obs.pos[0] - ag.pos[0], obs.pos[1] - ag.pos[1]];
                let d2 = rel_pos[0] * rel_pos[0] + rel_pos[1] * rel_pos[1];
                if d2 > (self.neighbor_dist + obs.radius).powi(2) {
                    continue;
                }
                orca_lines.push(compute_circle_vo_line(
                    ag.pos,
                    ag.vel,
                    obs.pos,
                    [0.0, 0.0],
                    ag.radius + obs.radius + 0.04,
                    inv_tau_obs,
                    inv_dt,
                    1.0,
                ));
            }
            let num_obst_lines = orca_lines.len();

            // Closest 10 agent neighbors (matching Godot NavigationAgent2D::max_neighbors)
            let mut neighbors: Vec<(f32, usize)> = Vec::new();
            let max_nd2 = self.neighbor_dist * self.neighbor_dist;
            for j in 0..n {
                if i == j {
                    continue;
                }
                let other = &self.agents[j];
                let rel_pos = [other.pos[0] - ag.pos[0], other.pos[1] - ag.pos[1]];
                let d2 = rel_pos[0] * rel_pos[0] + rel_pos[1] * rel_pos[1];
                if d2 <= max_nd2 {
                    neighbors.push((d2, j));
                }
            }
            neighbors.sort_by(|a, b| a.0.total_cmp(&b.0));
            neighbors.truncate(10);

            for &(_, j) in &neighbors {
                let other = &self.agents[j];
                orca_lines.push(compute_circle_vo_line(
                    ag.pos,
                    ag.vel,
                    other.pos,
                    other.vel,
                    ag.radius + other.radius + 0.04,
                    inv_tau,
                    inv_dt,
                    0.5,
                ));
            }

            if !orca_lines.is_empty() && d > 0.6 {
                let target_spd = ag.max_speed.min(d / dt);
                let fade = ((d - 0.6) / 1.4).min(1.0);
                let nudge = target_spd * 0.42 * fade;
                pref[0] += right[0] * nudge;
                pref[1] += right[1] * nudge;
                let plen = pref[0].hypot(pref[1]).max(1e-5);
                pref[0] = pref[0] / plen * target_spd;
                pref[1] = pref[1] / plen * target_spd;
            }

            next_vels[i] = solve_orca_velocity_with_obstacles(
                &orca_lines,
                num_obst_lines,
                ag.max_speed,
                pref,
            );
        }

        for i in 0..n {
            self.agents[i].vel = next_vels[i];
            self.agents[i].pos[0] += next_vels[i][0] * dt;
            self.agents[i].pos[1] += next_vels[i][1] * dt;
        }

        // Positional non-overlap enforcement (agents + obstacles) & NavMesh clamp
        for _ in 0..2 {
            for i in 0..n {
                for j in (i + 1)..n {
                    let dx = self.agents[j].pos[0] - self.agents[i].pos[0];
                    let dy = self.agents[j].pos[1] - self.agents[i].pos[1];
                    let d = dx.hypot(dy).max(1e-5);
                    let min_sep = self.agents[i].radius + self.agents[j].radius;
                    if d < min_sep {
                        let corr = 0.5 * (min_sep - d);
                        let nx = dx / d;
                        let ny = dy / d;
                        self.agents[i].pos[0] -= nx * corr;
                        self.agents[i].pos[1] -= ny * corr;
                        self.agents[j].pos[0] += nx * corr;
                        self.agents[j].pos[1] += ny * corr;
                    }
                }
                for obs in obstacles {
                    if !obs.active {
                        continue;
                    }
                    let dx = self.agents[i].pos[0] - obs.pos[0];
                    let dy = self.agents[i].pos[1] - obs.pos[1];
                    let d = dx.hypot(dy).max(1e-5);
                    let min_sep = self.agents[i].radius + obs.radius;
                    if d < min_sep {
                        let push = min_sep - d;
                        self.agents[i].pos[0] += (dx / d) * push;
                        self.agents[i].pos[1] += (dy / d) * push;
                    }
                }
            }
            if let Some(region) = nav {
                for ag in &mut self.agents {
                    ag.pos = region.clamp_point(ag.pos).1;
                }
            }
        }
    }

    /// Minimum center-distance clearance `dist - (r_i + r_j)` across all distinct pairs.
    pub fn min_pairwise_clearance(&self) -> f32 {
        let mut best = f32::MAX;
        for i in 0..self.agents.len() {
            for j in (i + 1)..self.agents.len() {
                let d = dist(self.agents[i].pos, self.agents[j].pos);
                let c = d - (self.agents[i].radius + self.agents[j].radius);
                if c < best {
                    best = c;
                }
            }
        }
        if best == f32::MAX {
            0.0
        } else {
            best
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concave_l_navmesh_builds_portals_and_funnel_hugs_corner() {
        let l_poly = [
            [0.0, 0.0],
            [6.0, 0.0],
            [6.0, 2.0],
            [2.0, 2.0],
            [2.0, 6.0],
            [0.0, 6.0],
        ];
        let nav = NavigationRegion2d::from_polygon(&l_poly).unwrap();
        assert_eq!(nav.triangles.len(), 4);

        let path = nav.find_path([5.4, 1.0], [1.0, 5.4]);
        assert!(path.len() >= 3, "expected bent corner path, got {path:?}");
        for p in &path {
            assert!(
                nav.contains_point(*p).is_some(),
                "funnel waypoint {p:?} escaped L polygon"
            );
        }
    }

    #[test]
    fn navmesh_clamps_outside_goals_back_onto_walkable_region() {
        let rect = [[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [0.0, 2.0]];
        let nav = NavigationRegion2d::from_polygon(&rect).unwrap();
        let (_, clamped) = nav.clamp_point([2.0, 5.0]);
        assert!((clamped[0] - 2.0).abs() < 1e-4);
        assert!((clamped[1] - 2.0).abs() < 1e-4);
    }

    #[test]
    fn rvo_crowd_swaps_head_on_agents_without_overlapping() {
        let mut crowd = RvoCrowd2d {
            agents: vec![
                RvoAgent2d {
                    id: "a".into(),
                    pos: [1.0, 2.0],
                    vel: [0.0, 0.0],
                    goal: [5.0, 2.0],
                    radius: 0.35,
                    max_speed: 2.5,
                },
                RvoAgent2d {
                    id: "b".into(),
                    pos: [5.0, 2.0],
                    vel: [0.0, 0.0],
                    goal: [1.0, 2.0],
                    radius: 0.35,
                    max_speed: 2.5,
                },
            ],
            ..Default::default()
        };
        let mut min_seen = f32::MAX;
        for _ in 0..140 {
            crowd.step(0.03, None);
            min_seen = min_seen.min(crowd.min_pairwise_clearance());
        }
        assert!(min_seen >= -0.02, "agents overlapped: clearance={min_seen}");
        assert!(crowd.agents[0].pos[0] > 4.2, "a={:?}", crowd.agents[0].pos);
        assert!(crowd.agents[1].pos[0] < 1.8, "b={:?}", crowd.agents[1].pos);
    }

    #[test]
    fn holed_polygon_navmesh_routes_around_interior_pillars() {
        let plaza = NavPolygon2d {
            vertices: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 6.0], [0.0, 6.0]],
            holes: vec![
                vec![[3.0, 2.0], [4.5, 2.0], [4.5, 4.0], [3.0, 4.0]],
                vec![[6.0, 1.5], [7.5, 1.5], [7.5, 4.5], [6.0, 4.5]],
            ],
            navigation_layers: 1,
        };
        let nav = NavigationRegion2d::from_nav_polygon(&plaza).unwrap();
        assert!(nav.triangles.len() >= 10);
        // Pillar interior must NOT be walkable
        assert!(nav.contains_point([3.75, 3.0]).is_none());
        assert!(nav.contains_point([6.75, 3.0]).is_none());
        let path = nav.find_path([1.0, 3.0], [9.0, 3.0]);
        assert!(path.len() >= 3);
        for p in &path {
            assert!(nav.contains_point(*p).is_some(), "path waypoint {p:?} entered hole");
        }
    }

    #[test]
    fn multi_region_navmap_bridges_regions_and_links_with_layer_mask() {
        let map = NavigationMap2d::from_docs(
            &[
                NavPolygon2d {
                    vertices: vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]],
                    holes: Vec::new(),
                    navigation_layers: 1,
                },
                NavPolygon2d {
                    vertices: vec![[6.0, 0.0], [10.0, 0.0], [10.0, 4.0], [6.0, 4.0]],
                    holes: Vec::new(),
                    navigation_layers: 1,
                },
            ],
            vec![NavigationLink2D {
                id: "bridge".into(),
                start: [3.8, 2.0],
                end: [6.2, 2.0],
                bidirectional: true,
                cost: 1.0,
                navigation_layers: 1,
            }],
            Vec::new(),
        )
        .unwrap();
        let path = map.find_path([1.0, 1.0], [9.0, 3.0], 1);
        assert!(path.len() >= 3 && dist(*path.last().unwrap(), [9.0, 3.0]) < 0.05);
        assert!(path.iter().any(|p| p[0] > 3.5 && p[0] < 6.5));
    }

    #[test]
    fn orca_crowd_20_agents_cross_without_overlap_or_deadlock() {
        let mut agents = Vec::with_capacity(20);
        for i in 0..20 {
            let ang = std::f32::consts::TAU * (i as f32 / 20.0);
            let r = 6.0;
            agents.push(RvoAgent2d {
                id: format!("ag_{i}"),
                pos: [8.0 + r * ang.cos(), 8.0 + r * ang.sin()],
                vel: [0.0, 0.0],
                goal: [8.0 - r * ang.cos(), 8.0 - r * ang.sin()],
                radius: 0.30,
                max_speed: 2.8,
            });
        }
        let mut crowd = RvoCrowd2d {
            agents,
            neighbor_dist: 4.5,
            time_horizon: 1.5,
        };
        let obs = [NavigationObstacle2D {
            id: "statue".into(),
            pos: [8.0, 8.0],
            radius: 0.75,
            vertices: Vec::new(),
            active: true,
        }];
        let mut min_clr = f32::MAX;
        for _ in 0..320 {
            crowd.step_with_obstacles(0.03, None, &obs);
            min_clr = min_clr.min(crowd.min_pairwise_clearance());
        }
        assert!(min_clr >= -0.02, "ORCA 20 agents overlapped: {min_clr}");
        for a in &crowd.agents {
            let od = dist(a.pos, [8.0, 8.0]);
            assert!(
                od >= 0.75 + 0.30 - 0.02,
                "agent {} clipped into central statue obstacle: dist={od}",
                a.id
            );
        }
        let reached = crowd
            .agents
            .iter()
            .filter(|a| dist(a.pos, a.goal) < 1.2)
            .count();
        assert!(reached >= 18, "expected >= 18/20 agents reached antipodal goals, got {reached}");
    }
}
