//! W3-3 3D Grid-to-NavMesh builder, agent-radius inflation, deterministic A* pathfinding,
//! line-of-sight string-pulling smoothing, and waypoint agent steering.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};

use crate::assets::ModelData;

use super::lighting_env::{InstancedLitBatch, InstancedLitItem, LightingEnvError};
use super::procedural::{generate_primitive, PrimitiveKind, PrimitiveSpec};

pub const MAX_NAVMESH_GRID_CELLS: usize = 16_384;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavMeshPreset {
    Arena,
    Maze,
    Courtyard,
    Custom,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NavObstacleSpec {
    pub center: [f32; 3],
    pub half_extents: [f32; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct NavMeshSpec {
    pub width: f32,
    pub depth: f32,
    pub cell_size: f32,
    pub agent_radius: f32,
    pub preset: NavMeshPreset,
    pub custom_obstacles: Vec<NavObstacleSpec>,
    pub seed: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NavAgentSpec {
    pub start: [f32; 3],
    pub goal: [f32; 3],
    pub speed: f32,
    pub radius: f32,
    pub color: [f32; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct NavAgentStats {
    pub walkable_cells: usize,
    pub blocked_cells: usize,
    pub path_waypoints: usize,
    pub path_length: f32,
    pub agent_pos: [f32; 3],
    pub reached: bool,
}

#[derive(Clone)]
pub struct NavMeshGrid {
    pub width: f32,
    pub depth: f32,
    pub cell_size: f32,
    pub cols: usize,
    pub rows: usize,
    pub blocked: Vec<bool>,
    pub obstacles: Vec<NavObstacleSpec>,
    pub walkable_cells: usize,
    pub blocked_cells: usize,
    obstacle_model: Arc<ModelData>,
    obstacle_key: (String, String),
    floor_model: Arc<ModelData>,
    floor_key: (String, String),
}

impl NavMeshGrid {
    pub fn build(spec: &NavMeshSpec) -> Result<Self, LightingEnvError> {
        if !spec.width.is_finite()
            || !spec.depth.is_finite()
            || !spec.cell_size.is_finite()
            || !spec.agent_radius.is_finite()
            || spec.width < 2.0
            || spec.depth < 2.0
            || spec.cell_size < 0.1
            || spec.agent_radius < 0.05
        {
            return Err(LightingEnvError::Invalid("navMesh3d invalid dimensions"));
        }
        let cols = (spec.width / spec.cell_size).ceil() as usize;
        let rows = (spec.depth / spec.cell_size).ceil() as usize;
        if cols == 0 || rows == 0 || cols.saturating_mul(rows) > MAX_NAVMESH_GRID_CELLS {
            return Err(LightingEnvError::Budget("navMesh3d exceeds 16384 grid cells"));
        }

        let mut obstacles = match spec.preset {
            NavMeshPreset::Custom => Vec::new(),
            NavMeshPreset::Arena => vec![
                NavObstacleSpec { center: [0.0, 0.75, 0.0], half_extents: [1.8, 0.75, 1.8] },
                NavObstacleSpec { center: [-4.5, 0.75, 2.5], half_extents: [1.1, 0.75, 2.6] },
                NavObstacleSpec { center: [4.5, 0.75, -2.5], half_extents: [1.1, 0.75, 2.6] },
            ],
            NavMeshPreset::Maze => vec![
                NavObstacleSpec { center: [-3.2, 0.85, -1.5], half_extents: [0.8, 0.85, 5.2] },
                NavObstacleSpec { center: [0.0, 0.85, 1.5], half_extents: [0.8, 0.85, 5.2] },
                NavObstacleSpec { center: [3.2, 0.85, -1.5], half_extents: [0.8, 0.85, 5.2] },
            ],
            NavMeshPreset::Courtyard => vec![
                NavObstacleSpec { center: [-3.0, 0.75, -3.0], half_extents: [1.3, 0.75, 1.3] },
                NavObstacleSpec { center: [3.0, 0.75, -3.0], half_extents: [1.3, 0.75, 1.3] },
                NavObstacleSpec { center: [-3.0, 0.75, 3.0], half_extents: [1.3, 0.75, 1.3] },
                NavObstacleSpec { center: [3.0, 0.75, 3.0], half_extents: [1.3, 0.75, 1.3] },
            ],
        };
        obstacles.extend(spec.custom_obstacles.iter().cloned());

        let mut blocked = vec![false; cols * rows];
        let mut blocked_cells = 0usize;
        for rz in 0..rows {
            for cx in 0..cols {
                let p = cell_center(cx, rz, cols, rows, spec.cell_size);
                let is_blocked = obstacles.iter().any(|ob| {
                    (p.x - ob.center[0]).abs() <= ob.half_extents[0] + spec.agent_radius
                        && (p.z - ob.center[2]).abs() <= ob.half_extents[2] + spec.agent_radius
                });
                if is_blocked {
                    blocked[rz * cols + cx] = true;
                    blocked_cells += 1;
                }
            }
        }
        let walkable_cells = (cols * rows).saturating_sub(blocked_cells);

        let obstacle_model = Arc::new(
            generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_box()))
                .map_err(|_| LightingEnvError::Invalid("navmesh box generation failed"))?,
        );
        let obstacle_key = (
            obstacle_model.source_sha256.clone(),
            obstacle_model.meshes[0].name.clone(),
        );
        let floor_model = Arc::new(
            generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Plane {
                width: spec.width,
                height: spec.depth,
                width_segments: 8,
                height_segments: 8,
            }))
            .map_err(|_| LightingEnvError::Invalid("navmesh plane generation failed"))?,
        );
        let floor_key = (
            floor_model.source_sha256.clone(),
            floor_model.meshes[0].name.clone(),
        );

        Ok(Self {
            width: spec.width,
            depth: spec.depth,
            cell_size: spec.cell_size,
            cols,
            rows,
            blocked,
            obstacles,
            walkable_cells,
            blocked_cells,
            obstacle_model,
            obstacle_key,
            floor_model,
            floor_key,
        })
    }

    pub fn model_uploads(&self) -> [((String, String), &Arc<ModelData>); 2] {
        [
            (self.floor_key.clone(), &self.floor_model),
            (self.obstacle_key.clone(), &self.obstacle_model),
        ]
    }

    pub fn is_walkable(&self, cx: usize, rz: usize) -> bool {
        cx < self.cols && rz < self.rows && !self.blocked[rz * self.cols + cx]
    }

    pub fn world_to_nearest_cell(&self, p: Vec3) -> Option<(usize, usize)> {
        let half_w = (self.cols as f32 * self.cell_size) * 0.5;
        let half_d = (self.rows as f32 * self.cell_size) * 0.5;
        let gx = ((p.x + half_w) / self.cell_size).floor() as isize;
        let gz = ((p.z + half_d) / self.cell_size).floor() as isize;
        let sx = gx.clamp(0, self.cols as isize - 1) as usize;
        let sz = gz.clamp(0, self.rows as isize - 1) as usize;
        if self.is_walkable(sx, sz) {
            return Some((sx, sz));
        }
        // Spiral out to find nearest walkable cell if endpoint touches obstacle boundary.
        for radius in 1..=(self.cols.max(self.rows) as isize) {
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    if dx.abs().max(dz.abs()) != radius {
                        continue;
                    }
                    let nx = sx as isize + dx;
                    let nz = sz as isize + dz;
                    if nx >= 0 && nz >= 0 {
                        let ux = nx as usize;
                        let uz = nz as usize;
                        if self.is_walkable(ux, uz) {
                            return Some((ux, uz));
                        }
                    }
                }
            }
        }
        None
    }

    pub fn cell_to_world(&self, cx: usize, rz: usize) -> Vec3 {
        cell_center(cx, rz, self.cols, self.rows, self.cell_size)
    }

    pub fn find_path(&self, start: Vec3, goal: Vec3) -> Vec<Vec3> {
        let (Some(sc), Some(gc)) = (
            self.world_to_nearest_cell(start),
            self.world_to_nearest_cell(goal),
        ) else {
            return vec![start];
        };
        if sc == gc {
            return vec![start, Vec3::new(goal.x, 0.0, goal.z)];
        }
        let s_idx = sc.1 * self.cols + sc.0;
        let g_idx = gc.1 * self.cols + gc.0;

        #[derive(Copy, Clone, Eq, PartialEq)]
        struct Node {
            f_mm: i64,
            g_mm: i64,
            idx: usize,
        }
        impl Ord for Node {
            fn cmp(&self, other: &Self) -> Ordering {
                other
                    .f_mm
                    .cmp(&self.f_mm)
                    .then_with(|| other.idx.cmp(&self.idx))
            }
        }
        impl PartialOrd for Node {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }

        let heuristic = |a: usize, b: usize| -> i64 {
            let ax = (a % self.cols) as f32;
            let az = (a / self.cols) as f32;
            let bx = (b % self.cols) as f32;
            let bz = (b / self.cols) as f32;
            (((ax - bx).hypot(az - bz)) * 1000.0) as i64
        };

        let mut open = BinaryHeap::new();
        let mut g_score: HashMap<usize, i64> = HashMap::new();
        let mut came_from: HashMap<usize, usize> = HashMap::new();

        g_score.insert(s_idx, 0);
        open.push(Node {
            f_mm: heuristic(s_idx, g_idx),
            g_mm: 0,
            idx: s_idx,
        });

        let dirs: [(isize, isize, i64); 8] = [
            (1, 0, 1000),
            (-1, 0, 1000),
            (0, 1, 1000),
            (0, -1, 1000),
            (1, 1, 1414),
            (1, -1, 1414),
            (-1, 1, 1414),
            (-1, -1, 1414),
        ];

        let mut found = false;
        while let Some(cur) = open.pop() {
            if cur.idx == g_idx {
                found = true;
                break;
            }
            if cur.g_mm > *g_score.get(&cur.idx).unwrap_or(&i64::MAX) {
                continue;
            }
            let cx = (cur.idx % self.cols) as isize;
            let cz = (cur.idx / self.cols) as isize;
            for &(dx, dz, cost) in &dirs {
                let nx = cx + dx;
                let nz = cz + dz;
                if nx < 0 || nz < 0 {
                    continue;
                }
                let (ux, uz) = (nx as usize, nz as usize);
                if !self.is_walkable(ux, uz) {
                    continue;
                }
                // Avoid corner clipping across diagonal obstacle corners.
                if dx != 0 && dz != 0 && (!self.is_walkable(ux, cz as usize) || !self.is_walkable(cx as usize, uz)) {
                    continue;
                }
                let n_idx = uz * self.cols + ux;
                let tentative = cur.g_mm + cost;
                if tentative < *g_score.get(&n_idx).unwrap_or(&i64::MAX) {
                    came_from.insert(n_idx, cur.idx);
                    g_score.insert(n_idx, tentative);
                    open.push(Node {
                        f_mm: tentative + heuristic(n_idx, g_idx),
                        g_mm: tentative,
                        idx: n_idx,
                    });
                }
            }
        }

        if !found {
            return vec![start];
        }

        let mut raw = Vec::new();
        let mut trace = g_idx;
        raw.push(Vec3::new(goal.x, 0.0, goal.z));
        while trace != s_idx {
            let cx = trace % self.cols;
            let cz = trace / self.cols;
            raw.push(self.cell_to_world(cx, cz));
            trace = came_from[&trace];
        }
        raw.push(Vec3::new(start.x, 0.0, start.z));
        raw.reverse();

        // String-pulling line-of-sight simplification across grid.
        let mut smooth = vec![raw[0]];
        let mut anchor = 0usize;
        while anchor + 1 < raw.len() {
            let mut farthest = anchor + 1;
            for probe in (anchor + 2)..raw.len() {
                if self.line_of_sight(raw[anchor], raw[probe]) {
                    farthest = probe;
                }
            }
            smooth.push(raw[farthest]);
            anchor = farthest;
        }
        smooth
    }

    fn line_of_sight(&self, a: Vec3, b: Vec3) -> bool {
        let dist = (b - a).length();
        let steps = (dist / (self.cell_size * 0.35)).ceil().max(1.0) as usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let p = a.lerp(b, t);
            let half_w = (self.cols as f32 * self.cell_size) * 0.5;
            let half_d = (self.rows as f32 * self.cell_size) * 0.5;
            let gx = ((p.x + half_w) / self.cell_size).floor() as isize;
            let gz = ((p.z + half_d) / self.cell_size).floor() as isize;
            if gx < 0 || gz < 0 || !self.is_walkable(gx as usize, gz as usize) {
                return false;
            }
        }
        true
    }

    pub fn render_batches(&self) -> Result<Vec<InstancedLitBatch>, LightingEnvError> {
        let mut out = vec![InstancedLitBatch::admit(
            self.floor_key.clone(),
            vec![InstancedLitItem {
                model: Mat4::from_translation(Vec3::new(0.0, -0.02, 0.0)),
                color: [0.22, 0.25, 0.30, 1.0],
                metallic: 0.1,
                roughness: 0.78,
                normal_scale: 1.0,
                emissive: [0.0; 3],
                ..Default::default()
            }],
        )?];
        if !self.obstacles.is_empty() {
            let items: Vec<InstancedLitItem> = self
                .obstacles
                .iter()
                .map(|ob| InstancedLitItem {
                    model: Mat4::from_scale_rotation_translation(
                        Vec3::from_array(ob.half_extents) * 2.0,
                        Quat::IDENTITY,
                        Vec3::from_array(ob.center),
                    ),
                    color: [0.34, 0.38, 0.46, 1.0],
                    metallic: 0.25,
                    roughness: 0.55,
                    normal_scale: 1.0,
                    emissive: [0.0; 3],
                    ..Default::default()
                })
                .collect();
            out.push(InstancedLitBatch::admit(self.obstacle_key.clone(), items)?);
        }
        Ok(out)
    }
}

#[derive(Clone)]
pub struct NavAgentState {
    pub navmesh_id: String,
    pub speed: f32,
    pub radius: f32,
    pub color: [f32; 3],
    pub pos: Vec3,
    pub goal: Vec3,
    pub path: Vec<Vec3>,
    next_waypoint: usize,
    agent_model: Arc<ModelData>,
    agent_key: (String, String),
}

impl NavAgentState {
    pub fn new(navmesh_id: String, spec: &NavAgentSpec, grid: &NavMeshGrid) -> Result<Self, LightingEnvError> {
        let start = Vec3::from_array(spec.start);
        let goal = Vec3::from_array(spec.goal);
        let path = grid.find_path(start, goal);
        let pos = *path.first().unwrap_or(&start);
        let agent_model = Arc::new(
            generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_sphere()))
                .map_err(|_| LightingEnvError::Invalid("nav agent sphere failed"))?,
        );
        let agent_key = (
            agent_model.source_sha256.clone(),
            agent_model.meshes[0].name.clone(),
        );
        Ok(Self {
            navmesh_id,
            speed: spec.speed,
            radius: spec.radius,
            color: spec.color,
            pos,
            goal,
            path,
            next_waypoint: 1,
            agent_model,
            agent_key,
        })
    }

    pub fn set_goal(&mut self, goal: [f32; 3], grid: &NavMeshGrid) {
        self.goal = Vec3::from_array(goal);
        self.path = grid.find_path(self.pos, self.goal);
        self.next_waypoint = 1;
    }

    pub fn step(&mut self, dt: f32) {
        if dt <= 0.0 || self.speed <= 0.0 || self.next_waypoint >= self.path.len() {
            return;
        }
        let mut budget = self.speed * dt;
        while budget > 1e-5 && self.next_waypoint < self.path.len() {
            let wp = self.path[self.next_waypoint];
            let delta = wp - self.pos;
            let dist = delta.length();
            if dist <= budget {
                self.pos = wp;
                budget -= dist;
                self.next_waypoint += 1;
            } else {
                self.pos += delta * (budget / dist);
                break;
            }
        }
    }

    pub fn stats(&self, grid: &NavMeshGrid) -> NavAgentStats {
        let path_length = self
            .path
            .windows(2)
            .map(|w| w[0].distance(w[1]))
            .sum::<f32>();
        let reached = self.next_waypoint >= self.path.len() || self.pos.distance(self.goal) < 0.05;
        NavAgentStats {
            walkable_cells: grid.walkable_cells,
            blocked_cells: grid.blocked_cells,
            path_waypoints: self.path.len(),
            path_length,
            agent_pos: self.pos.to_array(),
            reached,
        }
    }

    pub fn model_upload(&self) -> ((String, String), &Arc<ModelData>) {
        (self.agent_key.clone(), &self.agent_model)
    }

    pub fn render_batch(&self) -> Result<InstancedLitBatch, LightingEnvError> {
        let scale = self.radius * 2.0;
        let mut items = vec![InstancedLitItem {
            model: Mat4::from_scale_rotation_translation(
                Vec3::splat(scale),
                Quat::IDENTITY,
                self.pos + Vec3::new(0.0, self.radius + 0.05, 0.0),
            ),
            color: [self.color[0], self.color[1], self.color[2], 1.0],
            metallic: 0.2,
            roughness: 0.35,
            normal_scale: 1.0,
            emissive: [self.color[0] * 0.25, self.color[1] * 0.25, self.color[2] * 0.25],
            ..Default::default()
        }];
        // Waypoint breadcrumbs for path visibility
        for wp in &self.path {
            items.push(InstancedLitItem {
                model: Mat4::from_scale_rotation_translation(
                    Vec3::splat(0.18),
                    Quat::IDENTITY,
                    *wp + Vec3::new(0.0, 0.08, 0.0),
                ),
                color: [1.0, 0.85, 0.25, 1.0],
                metallic: 0.0,
                roughness: 0.5,
                normal_scale: 1.0,
                emissive: [0.4, 0.32, 0.05],
                ..Default::default()
            });
        }
        InstancedLitBatch::admit(self.agent_key.clone(), items)
    }
}

fn cell_center(cx: usize, rz: usize, cols: usize, rows: usize, cell_size: f32) -> Vec3 {
    let half_w = (cols as f32 * cell_size) * 0.5;
    let half_d = (rows as f32 * cell_size) * 0.5;
    Vec3::new(
        (cx as f32 + 0.5) * cell_size - half_w,
        0.0,
        (rz as f32 + 0.5) * cell_size - half_d,
    )
}
