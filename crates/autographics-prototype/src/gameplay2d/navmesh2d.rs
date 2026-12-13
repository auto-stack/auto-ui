//! 2D Polygon Navigation Mesh (`NavigationRegion2D` via ear-clipping + portal A* +
//! Funnel shortest-path smoothing) & ORCA/RVO multi-agent crowd avoidance (`W2D-9`).

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use serde::{Deserialize, Serialize};

use crate::render2d::primitives2d::ear_clip_triangulate;

/// Authored walkable 2D polygon boundary in CCW or CW order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NavPolygon2d {
    pub vertices: Vec<[f32; 2]>,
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
    pub fn from_polygon(vertices: &[[f32; 2]]) -> Result<Self, String> {
        if vertices.len() < 3 {
            return Err("navmesh2d: polygon needs at least 3 vertices".into());
        }
        let tris_idx = ear_clip_triangulate(vertices);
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

impl RvoCrowd2d {
    pub fn step(&mut self, dt: f32, nav: Option<&NavigationRegion2d>) {
        let dt = dt.clamp(1e-4, 0.1);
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
            let pref = if d < 0.05 {
                [0.0, 0.0]
            } else {
                let spd = ag.max_speed.min(d / dt);
                [dx / d * spd, dy / d * spd]
            };

            // ORCA / RVO pairwise repulsive velocity steering + symmetry-breaking swirl
            let mut steer = pref;
            for j in 0..n {
                if i == j {
                    continue;
                }
                let other = &self.agents[j];
                let rx = other.pos[0] - ag.pos[0];
                let ry = other.pos[1] - ag.pos[1];
                let r_dist = rx.hypot(ry).max(1e-4);
                if r_dist > self.neighbor_dist {
                    continue;
                }
                let combined_r = ag.radius + other.radius + 0.06;
                let nx = rx / r_dist;
                let ny = ry / r_dist;
                // Lateral tangent to break exact head-on deadlocks deterministically
                let tx = -ny;
                let ty = nx;
                let approach = steer[0] * nx + steer[1] * ny;
                if approach > 0.0 {
                    let t_c = ((r_dist - combined_r) / self.time_horizon.max(0.2)).max(0.0);
                    let urgency = (1.0 - r_dist / self.neighbor_dist).clamp(0.0, 1.0);
                    let side_bias = ag.max_speed * (0.45 + 0.55 * urgency);
                    if r_dist < combined_r * 2.4 || t_c < approach {
                        steer[0] -= nx * approach * 0.55 - tx * side_bias * 0.65;
                        steer[1] -= ny * approach * 0.55 - ty * side_bias * 0.65;
                    }
                }
                if r_dist < combined_r {
                    let push = (combined_r - r_dist) / dt * 0.5;
                    steer[0] -= nx * push;
                    steer[1] -= ny * push;
                }
            }
            let sp = steer[0].hypot(steer[1]);
            if sp > ag.max_speed {
                steer[0] = steer[0] / sp * ag.max_speed;
                steer[1] = steer[1] / sp * ag.max_speed;
            }
            next_vels[i] = steer;
        }

        for i in 0..n {
            self.agents[i].vel = next_vels[i];
            self.agents[i].pos[0] += next_vels[i][0] * dt;
            self.agents[i].pos[1] += next_vels[i][1] * dt;
        }

        // Positional non-overlap enforcement + NavMesh boundary clamp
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
}
