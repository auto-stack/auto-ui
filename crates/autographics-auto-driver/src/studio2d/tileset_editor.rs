//! TileSet v2 editor state with grid slicing, AutoTile rules, AutoBump calibration,
//! manual polygon override + lock, property editing, and Undo/Redo history.

use agp::assets::ImageData;
use agp::render2d::autobump::{autobump_rect, AutoBumpConfig, BumpShape};
use agp::render2d::{
    AutoTileMode, AutoTileRule, PropValue, TerrainDef, TerrainSetDef, TileDef, TileSetAtlas,
    TileSetV2,
};

/// Stateful TileSet v2 editor with full snapshot Undo/Redo stacks.
#[derive(Clone, Debug)]
pub struct TileSetEditor {
    pub tileset: TileSetV2,
    undo_stack: Vec<TileSetV2>,
    redo_stack: Vec<TileSetV2>,
    pub autobump_skipped_locked: usize,
}

impl TileSetEditor {
    pub fn new(tileset: TileSetV2) -> Self {
        Self {
            tileset,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            autobump_skipped_locked: 0,
        }
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.tileset.clone());
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.tileset.clone());
            self.tileset = prev;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.tileset.clone());
            self.tileset = next;
            true
        } else {
            false
        }
    }

    pub fn add_atlas(&mut self, atlas: TileSetAtlas) -> Result<(), String> {
        self.push_undo();
        self.tileset.add_atlas(atlas)
    }

    /// Slices an atlas into uniform `(cell_w, cell_h)` tiles starting at `start_id`.
    /// Returns the created tile IDs in row-major order.
    pub fn slice_grid(
        &mut self,
        atlas_id: &str,
        cell_w: u32,
        cell_h: u32,
        start_id: u32,
    ) -> Result<Vec<u32>, String> {
        let Some(atlas) = self.tileset.atlases().iter().find(|a| a.id == atlas_id).cloned() else {
            return Err(format!("tileset_editor.slice: unknown atlas {atlas_id:?}"));
        };
        if cell_w == 0 || cell_h == 0 {
            return Err("tileset_editor.slice: cell size must be > 0".into());
        }
        let cols = atlas.width / cell_w;
        let rows = atlas.height / cell_h;
        if cols == 0 || rows == 0 {
            return Err("tileset_editor.slice: atlas smaller than cell size".into());
        }
        self.push_undo();
        let mut ids = Vec::with_capacity((cols * rows) as usize);
        let mut next_id = start_id;
        for row in 0..rows {
            for col in 0..cols {
                let id = next_id;
                next_id += 1;
                let mut def = TileDef::new(
                    id,
                    format!("{atlas_id}_{col}_{row}"),
                    atlas_id,
                    [col * cell_w, row * cell_h, cell_w, cell_h],
                );
                def.anchor = [0.5, 0.5];
                self.tileset.upsert_tile(def)?;
                ids.push(id);
            }
        }
        Ok(ids)
    }

    pub fn upsert_tile(&mut self, tile: TileDef) -> Result<(), String> {
        self.push_undo();
        self.tileset.upsert_tile(tile)
    }

    pub fn set_tile_collision(
        &mut self,
        tile_id: u32,
        solid: bool,
        collider_height: f32,
    ) -> Result<(), String> {
        self.push_undo();
        let Some(t) = self.tileset.tile_mut(tile_id) else {
            return Err(format!("tileset_editor: unknown tile {tile_id}"));
        };
        t.solid = solid;
        t.collider_height = collider_height;
        Ok(())
    }

    pub fn set_tile_prop(
        &mut self,
        tile_id: u32,
        key: impl Into<String>,
        val: PropValue,
    ) -> Result<(), String> {
        self.push_undo();
        let Some(t) = self.tileset.tile_mut(tile_id) else {
            return Err(format!("tileset_editor: unknown tile {tile_id}"));
        };
        t.props.insert(key.into(), val);
        Ok(())
    }

    pub fn configure_terrain_set(
        &mut self,
        id: u16,
        name: impl Into<String>,
        mode: AutoTileMode,
        terrains: Vec<TerrainDef>,
        rules: Vec<AutoTileRule>,
    ) {
        self.push_undo();
        self.tileset.upsert_terrain_set(TerrainSetDef {
            id,
            name: name.into(),
            mode,
            terrains,
            rules,
        });
    }

    /// Runs AutoBump on `tile_id`. Respects `bump_locked == true` so manual edits
    /// are never overwritten by batch runs.
    pub fn run_autobump(
        &mut self,
        tile_id: u32,
        img: &ImageData,
        cfg: &AutoBumpConfig,
    ) -> Result<bool, String> {
        let Some(cur) = self.tileset.tile(tile_id).cloned() else {
            return Err(format!("tileset_editor: unknown tile {tile_id}"));
        };
        if cur.bump_locked {
            self.autobump_skipped_locked += 1;
            return Ok(false);
        }
        let res = autobump_rect(img, cur.rect, cfg)?;
        self.push_undo();
        let t = self.tileset.tile_mut(tile_id).expect("checked");
        t.solid = true;
        t.bump = Some(res.shape);
        t.y_sort_origin = res.y_sort_origin_norm;
        Ok(true)
    }

    pub fn set_manual_bump_polygon(
        &mut self,
        tile_id: u32,
        vertices: Vec<[f32; 2]>,
        lock: bool,
    ) -> Result<(), String> {
        if vertices.len() < 3 {
            return Err("manual bump polygon requires >= 3 vertices".into());
        }
        self.push_undo();
        let Some(t) = self.tileset.tile_mut(tile_id) else {
            return Err(format!("tileset_editor: unknown tile {tile_id}"));
        };
        t.solid = true;
        t.bump = Some(BumpShape::ConvexPolygon { points: vertices });
        t.bump_locked = lock;
        Ok(())
    }

    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        if self.tileset.atlases().is_empty() {
            issues.push("No atlases registered in TileSetV2".into());
        }
        if self.tileset.tiles().is_empty() {
            issues.push("No tiles defined in TileSetV2".into());
        }
        issues
    }
}
