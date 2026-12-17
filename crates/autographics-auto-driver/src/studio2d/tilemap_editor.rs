//! TileMapV2 level editor supporting multi-layer painting, Square/Isometric
//! layout switching, AutoTile terrain brush with 3x3 neighborhood recompute,
//! entity/spawn/warp placement, and Undo/Redo history.

use agp::gameplay2d::WarpPortal;
use agp::render2d::autotile::{dirty_neighborhood, solve_cell};
use agp::render2d::{GridProjection, LayerPass, TileCellV2, TileMapV2, TileSetV2};
use serde::{Deserialize, Serialize};

use crate::window2d::PropDoc;

/// Non-mutating 3x3 preview sample produced before stamping an AutoTile brush.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoTilePreviewCell {
    pub x: i32,
    pub y: i32,
    pub old_tile_id: Option<u32>,
    pub new_tile_id: u32,
    pub is_center: bool,
}

#[derive(Clone, Debug)]
pub struct TileMapSnapshot {
    pub map: TileMapV2,
    pub spawn: [f32; 2],
    pub props: Vec<PropDoc>,
    pub warps: Vec<WarpPortal>,
}

/// Stateful TileMapV2 level editor with Undo/Redo snapshots.
#[derive(Clone, Debug)]
pub struct TileMapEditor {
    pub map: TileMapV2,
    pub spawn: [f32; 2],
    pub props: Vec<PropDoc>,
    pub warps: Vec<WarpPortal>,
    undo_stack: Vec<TileMapSnapshot>,
    redo_stack: Vec<TileMapSnapshot>,
}

impl TileMapEditor {
    pub fn new(projection: GridProjection, tileset: TileSetV2) -> Result<Self, String> {
        let map = TileMapV2::new(projection, tileset)?;
        Ok(Self {
            map,
            spawn: [1.5, 1.5],
            props: Vec::new(),
            warps: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        })
    }

    fn snapshot(&self) -> TileMapSnapshot {
        TileMapSnapshot {
            map: self.map.clone(),
            spawn: self.spawn,
            props: self.props.clone(),
            warps: self.warps.clone(),
        }
    }

    fn restore(&mut self, snap: TileMapSnapshot) {
        self.map = snap.map;
        self.spawn = snap.spawn;
        self.props = snap.props;
        self.warps = snap.warps;
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.snapshot());
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            let cur = self.snapshot();
            self.redo_stack.push(cur);
            self.restore(prev);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            let cur = self.snapshot();
            self.undo_stack.push(cur);
            self.restore(next);
            true
        } else {
            false
        }
    }

    pub fn sync_tileset(&mut self, ts: TileSetV2) {
        self.map.set_tileset(ts);
    }

    pub fn set_projection(&mut self, proj: GridProjection) -> Result<(), String> {
        self.push_undo();
        self.map.set_projection(proj)
    }

    pub fn ensure_layer(
        &mut self,
        name: &str,
        pass: LayerPass,
        order: i32,
        elevation: i8,
    ) -> usize {
        if let Some(idx) = self.map.layer_index(name) {
            return idx;
        }
        self.push_undo();
        self.map.add_layer(name, pass, order, elevation)
    }

    pub fn paint_tile(
        &mut self,
        layer: usize,
        cx: i32,
        cy: i32,
        cell: TileCellV2,
    ) -> Result<(), String> {
        self.push_undo();
        self.map.set_tile(layer, cx, cy, cell)
    }

    pub fn erase_tile(&mut self, layer: usize, cx: i32, cy: i32) -> Result<bool, String> {
        self.push_undo();
        self.map.clear_tile(layer, cx, cy)
    }

    /// Paints `terrain_id` from `terrain_set` at `(cx, cy)` and resolves all
    /// affected 3x3 neighbors via `agp::render2d::autotile::solve_cell`.
    pub fn paint_terrain_brush(
        &mut self,
        layer: usize,
        cx: i32,
        cy: i32,
        terrain_set: u16,
        terrain_id: u8,
    ) -> Result<usize, String> {
        if layer >= self.map.layers().len() {
            return Err(format!("tilemap_editor: invalid layer {layer}"));
        }
        let default_tile = self
            .map
            .tileset()
            .terrain_set(terrain_set)
            .and_then(|ts| ts.terrains.iter().find(|t| t.id == terrain_id))
            .map(|t| t.default_tile)
            .ok_or_else(|| {
                format!("tilemap_editor: unknown terrain ({terrain_set}, {terrain_id})")
            })?;

        self.push_undo();
        self.map.set_tile(
            layer,
            cx,
            cy,
            TileCellV2 {
                tile_id: default_tile,
                flip_x: false,
                tint: [1.0; 4],
                terrain: Some((terrain_set, terrain_id)),
                alternative_id: 0,
            },
        )?;

        let mut updated = 0usize;
        for [nx, ny] in dirty_neighborhood(cx, cy) {
            let cur = self.map.get_tile(layer, nx, ny);
            let Some(cell) = cur else {
                continue;
            };
            let Some((set_id, t_id)) = cell.terrain else {
                continue;
            };
            if set_id != terrain_set {
                continue;
            }
            let ts = self.map.tileset().clone();
            if let Some(resolved_id) = solve_cell(
                &ts,
                terrain_set,
                |qx, qy| {
                    self.map
                        .get_tile(layer, qx, qy)
                        .and_then(|c| c.terrain)
                        .and_then(|(s, t)| (s == terrain_set).then_some(t))
                },
                nx,
                ny,
            ) {
                self.map.set_tile(
                    layer,
                    nx,
                    ny,
                    TileCellV2 {
                        tile_id: resolved_id,
                        flip_x: cell.flip_x,
                        tint: cell.tint,
                        terrain: Some((terrain_set, t_id)),
                        alternative_id: cell.alternative_id,
                    },
                )?;
                updated += 1;
            }
        }
        Ok(updated)
    }

    /// Simulates painting `(terrain_set, terrain_id)` at `(cx, cy)` without mutating the map or Undo stack.
    pub fn preview_terrain_brush(
        &self,
        layer: usize,
        cx: i32,
        cy: i32,
        terrain_set: u16,
        terrain_id: u8,
    ) -> Result<Vec<AutoTilePreviewCell>, String> {
        if layer >= self.map.layers().len() {
            return Err(format!("tilemap_editor: invalid layer {layer}"));
        }
        let ts = self.map.tileset();
        let default_tile = ts
            .terrain_set(terrain_set)
            .and_then(|tset| tset.terrains.iter().find(|t| t.id == terrain_id))
            .map(|t| t.default_tile)
            .ok_or_else(|| {
                format!("tilemap_editor: unknown terrain ({terrain_set}, {terrain_id})")
            })?;

        let mut out = Vec::new();
        for [nx, ny] in dirty_neighborhood(cx, cy) {
            let is_center = nx == cx && ny == cy;
            let existing = self.map.get_tile(layer, nx, ny);
            let old_tile_id = existing.map(|c| c.tile_id);
            let neighbor_terrain = if is_center {
                Some(terrain_id)
            } else {
                existing
                    .and_then(|c| c.terrain)
                    .and_then(|(s, t)| (s == terrain_set).then_some(t))
            };
            if neighbor_terrain.is_none() {
                continue;
            }
            let new_tile_id = solve_cell(
                ts,
                terrain_set,
                |qx, qy| {
                    if qx == cx && qy == cy {
                        Some(terrain_id)
                    } else {
                        self.map
                            .get_tile(layer, qx, qy)
                            .and_then(|c| c.terrain)
                            .and_then(|(s, t)| (s == terrain_set).then_some(t))
                    }
                },
                nx,
                ny,
            )
            .unwrap_or(default_tile);
            if is_center || old_tile_id != Some(new_tile_id) {
                out.push(AutoTilePreviewCell {
                    x: nx,
                    y: ny,
                    old_tile_id,
                    new_tile_id,
                    is_center,
                });
            }
        }
        Ok(out)
    }

    pub fn place_spawn(&mut self, pos: [f32; 2]) {
        self.push_undo();
        self.spawn = pos;
    }

    pub fn place_prop(&mut self, prop: PropDoc) {
        self.push_undo();
        self.props.push(prop);
    }

    pub fn place_warp(&mut self, warp: WarpPortal) {
        self.push_undo();
        self.warps.push(warp);
    }

    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        if self.map.layers().is_empty() {
            issues.push("TileMapV2 has no layers".into());
        }
        if !self.spawn[0].is_finite() || !self.spawn[1].is_finite() {
            issues.push("Non-finite player spawn".into());
        }
        issues
    }
}
