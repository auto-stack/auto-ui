//! 2D A* grid pathfinding integrated directly with `TileMapV2` solidity and
//! `nav_cost` tile properties.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use crate::render2d::{PropValue, TileMapV2};

const DEFAULT_CENTI_COST: u32 = 100;

/// 2D integer-grid A* pathfinder with configurable bounds, obstacles, and cell costs.
#[derive(Clone, Debug)]
pub struct AStarGrid2d {
    min: [i32; 2],
    max: [i32; 2],
    diagonal: bool,
    blocked: HashSet<[i32; 2]>,
    costs: HashMap<[i32; 2], u32>,
    min_centi_cost: u32,
}

impl AStarGrid2d {
    pub fn new(min: [i32; 2], max: [i32; 2], diagonal: bool) -> Self {
        Self {
            min: [min[0].min(max[0]), min[1].min(max[1])],
            max: [min[0].max(max[0]), min[1].max(max[1])],
            diagonal,
            blocked: HashSet::new(),
            costs: HashMap::new(),
            min_centi_cost: DEFAULT_CENTI_COST,
        }
    }

    /// Builds a navigation grid over `[min..=max]` from a [`TileMapV2`].
    /// Higher layers override lower layers' `solid` and `nav_cost` semantics so
    /// bridges over water become walkable while foreground walls stay solid.
    pub fn from_tilemap_v2(
        map: &TileMapV2,
        min: [i32; 2],
        max: [i32; 2],
        diagonal: bool,
    ) -> Self {
        let mut grid = Self::new(min, max, diagonal);
        let ts = map.tileset();
        for cy in grid.min[1]..=grid.max[1] {
            for cx in grid.min[0]..=grid.max[0] {
                let mut cell_solid = false;
                let mut cell_cost = DEFAULT_CENTI_COST;
                for layer_idx in 0..map.layers().len() {
                    if let Some(cell) = map.get_tile(layer_idx, cx, cy) {
                        if let Some(def) = ts.tile(cell.tile_id) {
                            cell_solid = def.solid;
                            if let Some(prop) = def.props.get("nav_cost") {
                                let factor = match prop {
                                    PropValue::Float(v) => *v,
                                    PropValue::Int(v) => *v as f32,
                                    _ => 1.0,
                                };
                                if factor.is_finite() && factor > 0.05 {
                                    cell_cost = (factor * 100.0).round().max(10.0) as u32;
                                }
                            } else {
                                cell_cost = DEFAULT_CENTI_COST;
                            }
                        }
                    }
                }
                if cell_solid {
                    grid.set_blocked([cx, cy], true);
                }
                if cell_cost != DEFAULT_CENTI_COST {
                    grid.set_centi_cost([cx, cy], cell_cost);
                }
            }
        }
        grid
    }

    pub fn in_bounds(&self, cell: [i32; 2]) -> bool {
        cell[0] >= self.min[0]
            && cell[0] <= self.max[0]
            && cell[1] >= self.min[1]
            && cell[1] <= self.max[1]
    }

    pub fn set_blocked(&mut self, cell: [i32; 2], solid: bool) {
        if solid {
            self.blocked.insert(cell);
        } else {
            self.blocked.remove(&cell);
        }
    }

    pub fn set_cost(&mut self, cell: [i32; 2], cost: f32) {
        let centi = (cost.max(0.1) * 100.0).round() as u32;
        self.set_centi_cost(cell, centi);
    }

    fn set_centi_cost(&mut self, cell: [i32; 2], centi: u32) {
        let clamped = centi.max(10);
        self.costs.insert(cell, clamped);
        self.min_centi_cost = self.min_centi_cost.min(clamped);
    }

    pub fn cell_cost(&self, cell: [i32; 2]) -> f32 {
        self.centi_cost(cell) as f32 / 100.0
    }

    fn centi_cost(&self, cell: [i32; 2]) -> u32 {
        self.costs.get(&cell).copied().unwrap_or(DEFAULT_CENTI_COST)
    }

    pub fn is_walkable(&self, cell: [i32; 2]) -> bool {
        self.in_bounds(cell) && !self.blocked.contains(&cell)
    }

    fn heuristic(&self, a: [i32; 2], b: [i32; 2]) -> u32 {
        let dx = (a[0] - b[0]).unsigned_abs();
        let dy = (a[1] - b[1]).unsigned_abs();
        let base = if self.diagonal {
            let (lo, hi) = (dx.min(dy), dx.max(dy));
            lo * 141 + (hi - lo) * 100
        } else {
            (dx + dy) * 100
        };
        (base * self.min_centi_cost) / 100
    }

    /// Finds a minimum-cost grid path from `start` to `goal` (inclusive).
    pub fn find_path(&self, start: [i32; 2], goal: [i32; 2]) -> Option<Vec<[i32; 2]>> {
        if !self.is_walkable(start) || !self.is_walkable(goal) {
            return None;
        }
        if start == goal {
            return Some(vec![start]);
        }

        const ORTHO: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];
        const DIAG: [[i32; 2]; 4] = [[1, 1], [1, -1], [-1, 1], [-1, -1]];

        let mut open: BinaryHeap<Reverse<(u32, u32, [i32; 2])>> = BinaryHeap::new();
        let mut g_score: HashMap<[i32; 2], u32> = HashMap::new();
        let mut came_from: HashMap<[i32; 2], [i32; 2]> = HashMap::new();

        g_score.insert(start, 0);
        open.push(Reverse((self.heuristic(start, goal), 0, start)));

        while let Some(Reverse((_, g, cur))) = open.pop() {
            if cur == goal {
                let mut rev = vec![goal];
                let mut p = goal;
                while let Some(&prev) = came_from.get(&p) {
                    rev.push(prev);
                    p = prev;
                }
                rev.reverse();
                return Some(rev);
            }
            if g > *g_score.get(&cur).unwrap_or(&u32::MAX) {
                continue;
            }

            for d in ORTHO {
                let nb = [cur[0] + d[0], cur[1] + d[1]];
                if !self.is_walkable(nb) {
                    continue;
                }
                let ng = g.saturating_add(self.centi_cost(nb));
                if ng < *g_score.get(&nb).unwrap_or(&u32::MAX) {
                    g_score.insert(nb, ng);
                    came_from.insert(nb, cur);
                    open.push(Reverse((ng.saturating_add(self.heuristic(nb, goal)), ng, nb)));
                }
            }

            if self.diagonal {
                for d in DIAG {
                    let nb = [cur[0] + d[0], cur[1] + d[1]];
                    if !self.is_walkable(nb) {
                        continue;
                    }
                    // Disallow cutting across corners of blocked orthogonal cells.
                    if !self.is_walkable([cur[0] + d[0], cur[1]])
                        || !self.is_walkable([cur[0], cur[1] + d[1]])
                    {
                        continue;
                    }
                    let step = (self.centi_cost(nb) * 141 + 50) / 100;
                    let ng = g.saturating_add(step);
                    if ng < *g_score.get(&nb).unwrap_or(&u32::MAX) {
                        g_score.insert(nb, ng);
                        came_from.insert(nb, cur);
                        open.push(Reverse((ng.saturating_add(self.heuristic(nb, goal)), ng, nb)));
                    }
                }
            }
        }
        None
    }

    pub fn path_cost(&self, path: &[[i32; 2]]) -> f32 {
        if path.len() <= 1 {
            return 0.0;
        }
        let mut total = 0u32;
        for w in path.windows(2) {
            let dx = (w[1][0] - w[0][0]).abs();
            let dy = (w[1][1] - w[0][1]).abs();
            let base = self.centi_cost(w[1]);
            total += if dx == 1 && dy == 1 {
                (base * 141 + 50) / 100
            } else {
                base
            };
        }
        total as f32 / 100.0
    }
}
