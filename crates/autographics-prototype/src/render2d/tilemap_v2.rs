//! Dynamic sparse multi-layer TileMap v2 with dirty-chunk GPU batch updates
//! and unified Square / Isometric projection + Y-sort entity interleaving.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::assets::{decode_png_bytes, AssetSource, DirAssetSource, ImageData};
use crate::gameplay2d::NavPolygon2d;
use crate::renderer::{
    capture::sha256_hex,
    sprite::{frame_uv, SpriteCmd, SpritePipeline, SpriteStore},
    GpuDevice,
};

use super::autotile::{dirty_neighborhood, solve_cell};
use super::projection::GridProjection;
use super::tileset::{PropValue, TileAlternative, TileSetV2, MAX_TILESET_JSON_BYTES};

pub const V2_CHUNK_EDGE: i32 = 16;
pub const TILEMAP_V2_SCHEMA: &str = "age.tilemap/2";
pub const DEFAULT_TILEMAP_V2_CAPACITY: usize = 16384;

/// Render pass assignment for each tilemap layer.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum LayerPass {
    #[default]
    Ground,
    Overlay,
    YSort,
    Canopy,
    Overhead,
}

impl LayerPass {
    pub fn rank(self) -> u8 {
        match self {
            Self::Ground => 0,
            Self::Overlay => 1,
            Self::YSort => 2,
            Self::Canopy => 3,
            Self::Overhead => 4,
        }
    }
}

fn default_tint() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TileCellV2 {
    pub tile_id: u32,
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default = "default_tint")]
    pub tint: [f32; 4],
    #[serde(default)]
    pub terrain: Option<(u16, u8)>,
    #[serde(default)]
    pub alternative_id: u16,
}

impl TileCellV2 {
    pub fn new(tile_id: u32) -> Self {
        Self {
            tile_id,
            flip_x: false,
            tint: [1.0, 1.0, 1.0, 1.0],
            terrain: None,
            alternative_id: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SparseChunk {
    cells: Vec<Option<TileCellV2>>,
}

impl Default for SparseChunk {
    fn default() -> Self {
        Self {
            cells: vec![None; (V2_CHUNK_EDGE * V2_CHUNK_EDGE) as usize],
        }
    }
}

impl SparseChunk {
    fn index(lx: i32, ly: i32) -> usize {
        (ly * V2_CHUNK_EDGE + lx) as usize
    }

    pub fn get(&self, lx: i32, ly: i32) -> Option<TileCellV2> {
        self.cells[Self::index(lx, ly)]
    }

    pub fn set(&mut self, lx: i32, ly: i32, cell: Option<TileCellV2>) {
        self.cells[Self::index(lx, ly)] = cell;
    }

    pub fn is_empty(&self) -> bool {
        self.cells.iter().all(Option::is_none)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TileLayerV2 {
    pub name: String,
    pub pass: LayerPass,
    pub order: i32,
    pub elevation: i8,
    pub visible: bool,
    chunks: BTreeMap<(i32, i32), SparseChunk>,
}

impl TileLayerV2 {
    pub fn new(name: impl Into<String>, pass: LayerPass, order: i32, elevation: i8) -> Self {
        Self {
            name: name.into(),
            pass,
            order,
            elevation,
            visible: true,
            chunks: BTreeMap::new(),
        }
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }
}

pub fn v2_chunk_of(cell: [i32; 2]) -> ((i32, i32), [i32; 2]) {
    let cx = cell[0].div_euclid(V2_CHUNK_EDGE);
    let cy = cell[1].div_euclid(V2_CHUNK_EDGE);
    let lx = cell[0].rem_euclid(V2_CHUNK_EDGE);
    let ly = cell[1].rem_euclid(V2_CHUNK_EDGE);
    ((cx, cy), [lx, ly])
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TileMapPlacementDoc {
    x: i32,
    y: i32,
    tile_id: u32,
    #[serde(default)]
    flip_x: bool,
    #[serde(default = "default_tint")]
    tint: [f32; 4],
    #[serde(default)]
    terrain: Option<(u16, u8)>,
    #[serde(default)]
    alternative_id: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TileLayerDoc {
    name: String,
    #[serde(default)]
    pass: LayerPass,
    #[serde(default)]
    order: i32,
    #[serde(default)]
    elevation: i8,
    #[serde(default = "default_true")]
    visible: bool,
    #[serde(default)]
    cells: Vec<TileMapPlacementDoc>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TileMapDoc {
    schema: String,
    projection: GridProjection,
    #[serde(default)]
    tileset: Option<String>,
    layers: Vec<TileLayerDoc>,
}

/// Dynamic multi-layer sparse tilemap paired with a validated `TileSetV2`.
#[derive(Clone, Debug)]
pub struct TileMapV2 {
    projection: GridProjection,
    tileset: TileSetV2,
    tileset_ref: Option<String>,
    layers: Vec<TileLayerV2>,
    dirty_chunks: BTreeSet<(usize, (i32, i32))>,
    revision: u64,
}

impl TileMapV2 {
    pub fn new(projection: GridProjection, tileset: TileSetV2) -> Result<Self, String> {
        projection.validate()?;
        Ok(Self {
            projection,
            tileset,
            tileset_ref: None,
            layers: Vec::new(),
            dirty_chunks: BTreeSet::new(),
            revision: 0,
        })
    }

    pub fn load(asset_root: &Path, rel_path: &str) -> Result<Self, String> {
        let src = DirAssetSource::new(asset_root);
        Self::load_from_source(&src, rel_path)
    }

    pub fn load_from_source(source: &dyn AssetSource, rel_path: &str) -> Result<Self, String> {
        let bytes = source.read_bytes(rel_path)?;
        if bytes.len() > MAX_TILESET_JSON_BYTES {
            return Err(format!("tilemap_v2.budget: {} exceeds 4MiB", rel_path));
        }
        let doc: TileMapDoc =
            serde_json::from_slice(&bytes).map_err(|e| format!("tilemap_v2.format: {e}"))?;
        let ts_rel = doc
            .tileset
            .as_deref()
            .ok_or_else(|| "tilemap_v2.tileset: missing tileset path".to_string())?;
        let tileset = TileSetV2::load_from_source(source, ts_rel)?;
        Self::from_doc(doc, tileset)
    }

    pub fn from_json_bytes(bytes: &[u8], tileset: TileSetV2) -> Result<Self, String> {
        if bytes.len() > MAX_TILESET_JSON_BYTES {
            return Err("tilemap_v2.budget: metadata exceeds 4MiB".into());
        }
        let doc: TileMapDoc =
            serde_json::from_slice(bytes).map_err(|e| format!("tilemap_v2.format: {e}"))?;
        Self::from_doc(doc, tileset)
    }

    fn from_doc(doc: TileMapDoc, tileset: TileSetV2) -> Result<Self, String> {
        if doc.schema != TILEMAP_V2_SCHEMA {
            return Err(format!(
                "tilemap_v2.schema: expected {TILEMAP_V2_SCHEMA}, got {}",
                doc.schema
            ));
        }
        let mut map = Self::new(doc.projection, tileset)?;
        map.tileset_ref = doc.tileset;
        for layer_doc in doc.layers {
            let idx = map.add_layer(
                layer_doc.name,
                layer_doc.pass,
                layer_doc.order,
                layer_doc.elevation,
            );
            map.layers[idx].visible = layer_doc.visible;
            for c in layer_doc.cells {
                map.set_tile(
                    idx,
                    c.x,
                    c.y,
                    TileCellV2 {
                        tile_id: c.tile_id,
                        flip_x: c.flip_x,
                        tint: c.tint,
                        terrain: c.terrain,
                        alternative_id: c.alternative_id,
                    },
                )?;
            }
        }
        Ok(map)
    }

    pub fn to_json_string(&self, tileset_rel: Option<&str>) -> Result<String, String> {
        let mut layers = Vec::with_capacity(self.layers.len());
        for layer in &self.layers {
            let mut cells = Vec::new();
            for (&(chunk_x, chunk_y), chunk) in &layer.chunks {
                for ly in 0..V2_CHUNK_EDGE {
                    for lx in 0..V2_CHUNK_EDGE {
                        if let Some(cell) = chunk.get(lx, ly) {
                            cells.push(TileMapPlacementDoc {
                                x: chunk_x * V2_CHUNK_EDGE + lx,
                                y: chunk_y * V2_CHUNK_EDGE + ly,
                                tile_id: cell.tile_id,
                                flip_x: cell.flip_x,
                                tint: cell.tint,
                                terrain: cell.terrain,
                                alternative_id: cell.alternative_id,
                            });
                        }
                    }
                }
            }
            layers.push(TileLayerDoc {
                name: layer.name.clone(),
                pass: layer.pass,
                order: layer.order,
                elevation: layer.elevation,
                visible: layer.visible,
                cells,
            });
        }
        let doc = TileMapDoc {
            schema: TILEMAP_V2_SCHEMA.to_string(),
            projection: self.projection,
            tileset: tileset_rel
                .map(str::to_string)
                .or_else(|| self.tileset_ref.clone()),
            layers,
        };
        serde_json::to_string_pretty(&doc).map_err(|e| format!("tilemap_v2.serialize: {e}"))
    }

    pub fn projection(&self) -> &GridProjection {
        &self.projection
    }

    pub fn tileset(&self) -> &TileSetV2 {
        &self.tileset
    }

    pub fn set_tileset(&mut self, tileset: TileSetV2) {
        self.tileset = tileset;
        self.mark_all_dirty();
    }

    pub fn set_projection(&mut self, proj: GridProjection) -> Result<(), String> {
        proj.validate()?;
        self.projection = proj;
        self.mark_all_dirty();
        Ok(())
    }

    pub fn save(&self, path: &Path, tileset_rel: Option<&str>) -> Result<(), String> {
        let json = self.to_json_string(tileset_rel)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("tilemap_v2.mkdir: {e}"))?;
        }
        fs::write(path, json).map_err(|e| format!("tilemap_v2.write: {e}"))
    }

    pub fn layers(&self) -> &[TileLayerV2] {
        &self.layers
    }

    pub fn set_layer_visible(&mut self, layer: usize, visible: bool) -> Result<(), String> {
        let l = self
            .layers
            .get_mut(layer)
            .ok_or_else(|| format!("tilemap_v2.layer: invalid layer index {layer}"))?;
        l.visible = visible;
        Ok(())
    }

    pub fn layer_index(&self, name: &str) -> Option<usize> {
        self.layers.iter().position(|l| l.name == name)
    }

    pub fn add_layer(
        &mut self,
        name: impl Into<String>,
        pass: LayerPass,
        order: i32,
        elevation: i8,
    ) -> usize {
        let idx = self.layers.len();
        self.layers
            .push(TileLayerV2::new(name, pass, order, elevation));
        idx
    }

    pub fn set_tile(
        &mut self,
        layer: usize,
        cx: i32,
        cy: i32,
        cell: TileCellV2,
    ) -> Result<(), String> {
        if layer >= self.layers.len() {
            return Err(format!("tilemap_v2.layer: invalid layer index {layer}"));
        }
        if self.tileset.tile(cell.tile_id).is_none()
            && self.tileset.scene_tile(cell.tile_id).is_none()
        {
            return Err(format!("tilemap_v2.tile: unknown tile_id {}", cell.tile_id));
        }
        let (chunk_coord, [lx, ly]) = v2_chunk_of([cx, cy]);
        let chunk = self.layers[layer]
            .chunks
            .entry(chunk_coord)
            .or_default();
        chunk.set(lx, ly, Some(cell));
        self.dirty_chunks.insert((layer, chunk_coord));
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    pub fn clear_tile(&mut self, layer: usize, cx: i32, cy: i32) -> Result<bool, String> {
        if layer >= self.layers.len() {
            return Err(format!("tilemap_v2.layer: invalid layer index {layer}"));
        }
        let (chunk_coord, [lx, ly]) = v2_chunk_of([cx, cy]);
        let Some(chunk) = self.layers[layer].chunks.get_mut(&chunk_coord) else {
            return Ok(false);
        };
        let existed = chunk.get(lx, ly).is_some();
        if existed {
            chunk.set(lx, ly, None);
            if chunk.is_empty() {
                self.layers[layer].chunks.remove(&chunk_coord);
            }
            self.dirty_chunks.insert((layer, chunk_coord));
            self.revision = self.revision.saturating_add(1);
        }
        Ok(existed)
    }

    /// Paint a terrain cell at `(cx, cy)` and automatically recompute the 3x3
    /// neighborhood via `AutoTile`, returning all updated `[x, y]` coordinates.
    pub fn paint_terrain(
        &mut self,
        layer: usize,
        cx: i32,
        cy: i32,
        terrain_set_id: u16,
        terrain_id: u8,
    ) -> Result<Vec<[i32; 2]>, String> {
        if layer >= self.layers.len() {
            return Err(format!("tilemap_v2.layer: invalid layer index {layer}"));
        }
        let set = self
            .tileset
            .terrain_set(terrain_set_id)
            .ok_or_else(|| format!("tilemap_v2.terrain-set: unknown set {terrain_set_id}"))?;
        let terrain_def = set
            .terrains
            .iter()
            .find(|t| t.id == terrain_id)
            .ok_or_else(|| {
                format!("tilemap_v2.terrain: unknown terrain {terrain_id} in set {terrain_set_id}")
            })?;
        let default_tile = terrain_def.default_tile;

        self.set_tile(
            layer,
            cx,
            cy,
            TileCellV2 {
                tile_id: default_tile,
                flip_x: false,
                tint: [1.0; 4],
                terrain: Some((terrain_set_id, terrain_id)),
                alternative_id: 0,
            },
        )?;

        let mut updated = Vec::new();
        let neighborhood = dirty_neighborhood(cx, cy);
        for [nx, ny] in neighborhood {
            let Some(cur) = self.get_tile(layer, nx, ny) else {
                continue;
            };
            let Some((cell_set, cell_terrain)) = cur.terrain else {
                continue;
            };
            if cell_set != terrain_set_id {
                continue;
            }
            if let Some(resolved_id) = solve_cell(
                &self.tileset,
                terrain_set_id,
                |qx, qy| {
                    self.get_tile(layer, qx, qy)
                        .and_then(|c| c.terrain)
                        .filter(|&(s, _)| s == terrain_set_id)
                        .map(|(_, t)| t)
                },
                nx,
                ny,
            ) {
                if resolved_id != cur.tile_id || [nx, ny] == [cx, cy] {
                    self.set_tile(
                        layer,
                        nx,
                        ny,
                        TileCellV2 {
                            tile_id: resolved_id,
                            flip_x: cur.flip_x,
                            tint: cur.tint,
                            terrain: Some((cell_set, cell_terrain)),
                            alternative_id: cur.alternative_id,
                        },
                    )?;
                    updated.push([nx, ny]);
                }
            }
        }
        Ok(updated)
    }

    pub fn get_tile(&self, layer: usize, cx: i32, cy: i32) -> Option<TileCellV2> {
        let l = self.layers.get(layer)?;
        let (chunk_coord, [lx, ly]) = v2_chunk_of([cx, cy]);
        l.chunks.get(&chunk_coord)?.get(lx, ly)
    }

    pub fn tile_prop(&self, layer: usize, cx: i32, cy: i32, key: &str) -> Option<&PropValue> {
        let cell = self.get_tile(layer, cx, cy)?;
        self.tileset.tile_prop(cell.tile_id, key)
    }

    pub fn world_to_cell(&self, wx: f32, wy: f32, elevation: f32) -> [i32; 2] {
        self.projection.world_to_cell(wx, wy, elevation)
    }

    pub fn cell_to_world(&self, cx: i32, cy: i32, elevation: f32) -> [f32; 2] {
        self.projection.cell_to_world(cx, cy, elevation)
    }

    pub fn chunk_count(&self) -> usize {
        self.layers.iter().map(|l| l.chunk_count()).sum()
    }

    pub fn dirty_chunk_count(&self) -> usize {
        self.dirty_chunks.len()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn take_dirty_chunks(&mut self) -> BTreeSet<(usize, (i32, i32))> {
        std::mem::take(&mut self.dirty_chunks)
    }

    pub fn mark_all_dirty(&mut self) {
        for (layer_idx, layer) in self.layers.iter().enumerate() {
            for &coord in layer.chunks.keys() {
                self.dirty_chunks.insert((layer_idx, coord));
            }
        }
    }

    fn transform_local_poly(
        pts: &[[f32; 2]],
        alt: Option<&TileAlternative>,
        world_tl: [f32; 2],
        tile_w: f32,
        tile_h: f32,
    ) -> Vec<[f32; 2]> {
        pts.iter()
            .map(|&[mut u, mut v]| {
                if let Some(a) = alt {
                    if a.transpose {
                        std::mem::swap(&mut u, &mut v);
                    }
                    if a.flip_h {
                        u = 1.0 - u;
                    }
                    if a.flip_v {
                        v = 1.0 - v;
                    }
                }
                [world_tl[0] + u * tile_w, world_tl[1] + v * tile_h]
            })
            .collect()
    }

    fn for_each_visible_cell<F: FnMut(i32, i32, &TileLayerV2, TileCellV2)>(&self, mut f: F) {
        for layer in &self.layers {
            if !layer.visible {
                continue;
            }
            for (&(chunk_x, chunk_y), chunk) in &layer.chunks {
                for ly in 0..V2_CHUNK_EDGE {
                    for lx in 0..V2_CHUNK_EDGE {
                        if let Some(cell) = chunk.get(lx, ly) {
                            f(
                                chunk_x * V2_CHUNK_EDGE + lx,
                                chunk_y * V2_CHUNK_EDGE + ly,
                                layer,
                                cell,
                            );
                        }
                    }
                }
            }
        }
    }

    /// Bakes authored local `[0..1, 0..1]` collision polygons from placed tiles (and `TileAlternative` overrides) into world coordinates.
    pub fn bake_physics_polygons(&self) -> Vec<Vec<[f32; 2]>> {
        let mut out = Vec::new();
        let proj = &self.projection;
        self.for_each_visible_cell(|cx, cy, layer, cell| {
            let Some(def) = self.tileset.tile(cell.tile_id) else {
                return;
            };
            let alt = (cell.alternative_id != 0)
                .then(|| def.alternative(cell.alternative_id))
                .flatten();
            let src_polys = alt
                .and_then(|a| a.physics_override.as_ref())
                .unwrap_or(&def.physics_polygons);
            if src_polys.is_empty() {
                return;
            }
            let center = proj.cell_to_world(cx, cy, f32::from(layer.elevation));
            let tl = [center[0] - proj.tile_w * 0.5, center[1] - proj.tile_h * 0.5];
            for poly in src_polys {
                if poly.len() >= 3 {
                    out.push(Self::transform_local_poly(
                        poly,
                        alt,
                        tl,
                        proj.tile_w,
                        proj.tile_h,
                    ));
                }
            }
        });
        out
    }

    /// Bakes authored tile navigation polygons into [`NavPolygon2d`] world regions.
    pub fn bake_nav_polygons(&self) -> Vec<NavPolygon2d> {
        let mut out = Vec::new();
        let proj = &self.projection;
        self.for_each_visible_cell(|cx, cy, layer, cell| {
            let Some(def) = self.tileset.tile(cell.tile_id) else {
                return;
            };
            if def.nav_polygons.is_empty() {
                return;
            }
            let alt = (cell.alternative_id != 0)
                .then(|| def.alternative(cell.alternative_id))
                .flatten();
            let center = proj.cell_to_world(cx, cy, f32::from(layer.elevation));
            let tl = [center[0] - proj.tile_w * 0.5, center[1] - proj.tile_h * 0.5];
            for poly in &def.nav_polygons {
                if poly.len() >= 3 {
                    out.push(NavPolygon2d {
                        vertices: Self::transform_local_poly(
                            poly,
                            alt,
                            tl,
                            proj.tile_w,
                            proj.tile_h,
                        ),
                        holes: Vec::new(),
                        navigation_layers: 1,
                    });
                }
            }
        });
        out
    }

    /// Bakes authored light occluder polygons from placed tiles into world polygons.
    pub fn bake_occluder_polygons(&self) -> Vec<Vec<[f32; 2]>> {
        let mut out = Vec::new();
        let proj = &self.projection;
        self.for_each_visible_cell(|cx, cy, layer, cell| {
            let Some(def) = self.tileset.tile(cell.tile_id) else {
                return;
            };
            if def.occluder_polygons.is_empty() {
                return;
            }
            let alt = (cell.alternative_id != 0)
                .then(|| def.alternative(cell.alternative_id))
                .flatten();
            let center = proj.cell_to_world(cx, cy, f32::from(layer.elevation));
            let tl = [center[0] - proj.tile_w * 0.5, center[1] - proj.tile_h * 0.5];
            for poly in &def.occluder_polygons {
                if poly.len() >= 3 {
                    out.push(Self::transform_local_poly(
                        poly,
                        alt,
                        tl,
                        proj.tile_w,
                        proj.tile_h,
                    ));
                }
            }
        });
        out
    }

    /// Collects `(scene_path, world_pos)` instances placed from `ScenesCollectionSource`.
    pub fn collect_scene_instances(&self) -> Vec<(String, [f32; 2])> {
        let mut out = Vec::new();
        let proj = &self.projection;
        self.for_each_visible_cell(|cx, cy, layer, cell| {
            let Some(sc) = self.tileset.scene_tile(cell.tile_id) else {
                return;
            };
            let world = proj.cell_to_world(cx, cy, f32::from(layer.elevation));
            out.push((
                sc.scene_path.clone(),
                [world[0] + sc.offset[0], world[1] + sc.offset[1]],
            ));
        });
        out
    }
}

/// Dynamic world entity drawn in the `YSort` pass alongside `YSort` layer tiles.
#[derive(Clone, Debug)]
pub struct TileMapV2Entity {
    pub atlas: String,
    pub rect: [u32; 4],
    pub world_pos: [f32; 2],
    pub size: [f32; 2],
    pub foot_y: f32,
    pub flip_x: bool,
    pub color: [f32; 4],
}

/// Camera and clear state for `TileMapV2Renderer`.
#[derive(Clone, Copy, Debug)]
pub struct TileMapV2Camera {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub clear_color: wgpu::Color,
}

#[derive(Clone, Debug)]
struct CachedQuad {
    cmd: SpriteCmd,
    foot_y: f32,
}

#[derive(Clone, Debug)]
struct CachedChunk {
    quads: Vec<CachedQuad>,
    has_anim: bool,
    max_fps: f32,
    last_anim_bucket: u64,
}

/// Stateful GPU renderer for `TileMapV2` that caches per-chunk `SpriteCmd`s
/// and rebuilds only dirty or animated visible chunks.
pub struct TileMapV2Renderer {
    pipeline: SpritePipeline,
    store: SpriteStore,
    atlas_sizes: HashMap<String, [u32; 2]>,
    tile_skin: Option<(String, String)>,
    chunk_cache: BTreeMap<(usize, (i32, i32)), CachedChunk>,
    pub rebuilt_chunks: u64,
    pub total_quads_drawn: usize,
}

impl TileMapV2Renderer {
    pub fn new(
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
        capacity: usize,
    ) -> Result<Self, String> {
        let pipeline = SpritePipeline::new_with_capacity(gpu, format, capacity)
            .map_err(|e| format!("TileMapV2Renderer pipeline: {e}"))?;
        Ok(Self {
            pipeline,
            store: SpriteStore::default(),
            atlas_sizes: HashMap::new(),
            tile_skin: None,
            chunk_cache: BTreeMap::new(),
            rebuilt_chunks: 0,
            total_quads_drawn: 0,
        })
    }

    pub fn store(&self) -> &SpriteStore {
        &self.store
    }

    /// Swap a tileset's artwork without changing map cells, collision data or
    /// entity textures. Source and replacement share the same tile layout.
    pub fn set_tile_skin(&mut self, skin: Option<(&str, &str)>) -> Result<(), String> {
        if self.tile_skin.as_ref().map(|(a, b)| (a.as_str(), b.as_str())) == skin {
            return Ok(());
        }
        if let Some((source, target)) = skin {
            if !self.atlas_sizes.contains_key(source)
                || self.atlas_sizes.get(source) != self.atlas_sizes.get(target)
            {
                return Err(format!("incompatible or missing tile atlases: {source}, {target}"));
            }
        }
        self.tile_skin = skin.map(|(a, b)| (a.to_owned(), b.to_owned()));
        self.chunk_cache.clear();
        Ok(())
    }

    pub fn atlas_sizes(&self) -> &HashMap<String, [u32; 2]> {
        &self.atlas_sizes
    }

    pub fn register_atlas_image(
        &mut self,
        gpu: &GpuDevice,
        id: &str,
        image: &ImageData,
    ) -> Result<[u32; 2], String> {
        let dims = [image.width, image.height];
        self.store
            .get_or_upload(gpu, id, image)
            .map_err(|e| format!("upload atlas {id}: {e}"))?;
        self.atlas_sizes.insert(id.to_string(), dims);
        Ok(dims)
    }

    pub fn register_tileset_atlases(
        &mut self,
        gpu: &GpuDevice,
        asset_root: &Path,
        tileset: &TileSetV2,
    ) -> Result<(), String> {
        let src = DirAssetSource::new(asset_root);
        self.register_tileset_atlases_from_source(gpu, &src, tileset)
    }

    pub fn register_tileset_atlases_from_source(
        &mut self,
        gpu: &GpuDevice,
        source: &dyn AssetSource,
        tileset: &TileSetV2,
    ) -> Result<(), String> {
        for atlas in tileset.atlases() {
            let bytes = source.read_bytes(&atlas.path)?;
            let sha = sha256_hex(&bytes);
            if let Some(expected) = &atlas.sha256 {
                if &sha != expected {
                    return Err(format!(
                        "atlas sha256 mismatch for {}: {sha} != {expected}",
                        atlas.id
                    ));
                }
            }
            let img = decode_png_bytes(&bytes, &sha)
                .map_err(|e| format!("decode atlas {}: {e}", atlas.id))?;
            if [img.width, img.height] != [atlas.width, atlas.height] {
                return Err(format!(
                    "atlas dimensions mismatch for {}: {}x{} != {}x{}",
                    atlas.id, img.width, img.height, atlas.width, atlas.height
                ));
            }
            self.register_atlas_image(gpu, &atlas.id, &img)?;
        }
        Ok(())
    }

    pub fn clear_cache(&mut self) {
        self.chunk_cache.clear();
    }

    fn build_chunk(
        &self,
        map: &TileMapV2,
        layer_idx: usize,
        chunk_coord: (i32, i32),
        elapsed_sec: f32,
    ) -> Result<Option<CachedChunk>, String> {
        let Some(layer) = map.layers.get(layer_idx) else {
            return Ok(None);
        };
        let Some(chunk) = layer.chunks.get(&chunk_coord) else {
            return Ok(None);
        };
        let proj = map.projection();
        let tileset = map.tileset();
        let mut quads = Vec::new();
        let mut has_anim = false;
        let mut max_fps = 1.0f32;

        for ly in 0..V2_CHUNK_EDGE {
            for lx in 0..V2_CHUNK_EDGE {
                let Some(cell) = chunk.get(lx, ly) else {
                    continue;
                };
                let cx = chunk_coord.0 * V2_CHUNK_EDGE + lx;
                let cy = chunk_coord.1 * V2_CHUNK_EDGE + ly;
                let Some(def) = tileset.tile(cell.tile_id) else {
                    continue;
                };
                if let Some(anim) = &def.anim {
                    has_anim = true;
                    max_fps = max_fps.max(anim.fps);
                }
                let Some((atlas_id, rect)) =
                    tileset.resolve_rect(cell.tile_id, cx, cy, elapsed_sec)
                else {
                    continue;
                };
                let atlas_id = match &self.tile_skin {
                    Some((source, target)) if source == atlas_id => target.as_str(),
                    _ => atlas_id,
                };
                let Some(&[aw, ah]) = self.atlas_sizes.get(atlas_id) else {
                    return Err(format!("tileset atlas {atlas_id:?} not registered on GPU"));
                };
                let alt = (cell.alternative_id != 0)
                    .then(|| def.alternative(cell.alternative_id))
                    .flatten();
                let flip_h = cell.flip_x ^ alt.is_some_and(|a| a.flip_h);
                let mut uv = frame_uv(rect, aw, ah, flip_h)?;
                // At fractional zoom a pixel centre can land exactly on a tile
                // boundary. Keep nearest sampling inside this atlas frame.
                for axis in 0..2 {
                    let inset = (uv[axis + 2] - uv[axis]).signum() * 0.01 / [aw, ah][axis] as f32;
                    uv[axis] += inset;
                    uv[axis + 2] -= inset;
                }
                if alt.is_some_and(|a| a.flip_v) {
                    uv = [uv[0], uv[3], uv[2], uv[1]];
                }
                let color = if let Some(a) = alt {
                    [
                        cell.tint[0] * a.modulate[0],
                        cell.tint[1] * a.modulate[1],
                        cell.tint[2] * a.modulate[2],
                        cell.tint[3] * a.modulate[3],
                    ]
                } else {
                    cell.tint
                };
                let size = def.size_world.unwrap_or([proj.tile_w, proj.tile_h]);
                let elev = f32::from(layer.elevation) + f32::from(def.elevation);
                let world = proj.cell_to_world(cx, cy, elev);
                let center = [
                    world[0] + (0.5 - def.anchor[0]) * size[0],
                    world[1] + (0.5 - def.anchor[1]) * size[1],
                ];
                let foot_y = world[1] + def.y_sort_origin;
                quads.push(CachedQuad {
                    cmd: SpriteCmd {
                        center,
                        size,
                        uv,
                        color,
                        texture: atlas_id.to_string(),
                    },
                    foot_y,
                });
            }
        }
        // Pre-sort tiles within the chunk by painter's depth for isometric/overlap fidelity.
        quads.sort_by(|a, b| a.foot_y.total_cmp(&b.foot_y));
        let bucket = if has_anim {
            (elapsed_sec.max(0.0) * max_fps).floor() as u64
        } else {
            0
        };
        Ok(Some(CachedChunk {
            quads,
            has_anim,
            max_fps,
            last_anim_bucket: bucket,
        }))
    }

    pub fn sync_and_render(
        &mut self,
        gpu: &GpuDevice,
        view: &wgpu::TextureView,
        map: &mut TileMapV2,
        cam: &TileMapV2Camera,
        elapsed_sec: f32,
        entities: &[TileMapV2Entity],
    ) -> Result<(), String> {
        self.sync_and_render_with_ground(gpu, view, map, cam, elapsed_sec, entities, None)
    }

    /// Draw ground effects after terrain/overlays and before the first sorted
    /// sprite. With no effects the entire map still goes through one batch.
    #[allow(clippy::too_many_arguments)]
    pub fn sync_and_render_with_ground(
        &mut self,
        gpu: &GpuDevice,
        view: &wgpu::TextureView,
        map: &mut TileMapV2,
        cam: &TileMapV2Camera,
        elapsed_sec: f32,
        entities: &[TileMapV2Entity],
        ground: Option<&mut dyn FnMut(&SpriteStore) -> Result<(), String>>,
    ) -> Result<(), String> {
        // 1. Rebuild only chunks dirtied by TileMapV2 mutations.
        let dirty = map.take_dirty_chunks();
        for key in dirty {
            match self.build_chunk(map, key.0, key.1, elapsed_sec)? {
                Some(cached) => {
                    self.chunk_cache.insert(key, cached);
                }
                None => {
                    self.chunk_cache.remove(&key);
                }
            }
            self.rebuilt_chunks += 1;
        }

        // 2. Determine visible chunks using GridProjection bounds.
        let ([min_cx, min_cy], [max_cx, max_cy]) =
            map.projection
                .visible_cell_bounds(cam.left, cam.top, cam.width, cam.height, 2);
        let cmin_x = min_cx.div_euclid(V2_CHUNK_EDGE);
        let cmax_x = max_cx.div_euclid(V2_CHUNK_EDGE);
        let cmin_y = min_cy.div_euclid(V2_CHUNK_EDGE);
        let cmax_y = max_cy.div_euclid(V2_CHUNK_EDGE);

        // Rebuild any visible animated chunk whose animation bucket changed.
        let mut anim_dirty = Vec::new();
        for (layer_idx, layer) in map.layers.iter().enumerate() {
            if !layer.visible {
                continue;
            }
            for (&coord, _) in &layer.chunks {
                if coord.0 < cmin_x || coord.0 > cmax_x || coord.1 < cmin_y || coord.1 > cmax_y {
                    continue;
                }
                let key = (layer_idx, coord);
                match self.chunk_cache.get(&key) {
                    None => anim_dirty.push(key),
                    Some(cached) if cached.has_anim => {
                        let bucket = (elapsed_sec.max(0.0) * cached.max_fps).floor() as u64;
                        if bucket != cached.last_anim_bucket {
                            anim_dirty.push(key);
                        }
                    }
                    _ => {}
                }
            }
        }
        for key in anim_dirty {
            if let Some(cached) = self.build_chunk(map, key.0, key.1, elapsed_sec)? {
                self.chunk_cache.insert(key, cached);
                self.rebuilt_chunks += 1;
            }
        }

        // 3. Clear target view.
        {
            let mut encoder = gpu
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("agp tilemap_v2 clear"),
                });
            {
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("agp tilemap_v2 clear pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(cam.clear_color),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
            }
            gpu.queue().submit([encoder.finish()]);
        }

        // 4. Configure 2D ortho camera (+Y down).
        self.pipeline.set_ortho_camera_with(
            gpu.queue(),
            cam.left,
            cam.left + cam.width,
            cam.top + cam.height,
            cam.top,
        );

        // 5. Collect commands across the 5 ordered passes.
        let mut layer_indices: Vec<usize> = (0..map.layers.len())
            .filter(|&i| map.layers[i].visible)
            .collect();
        layer_indices.sort_by_key(|&i| (map.layers[i].pass.rank(), map.layers[i].order, i));

        let mut cmds = Vec::new();
        let mut y_sort_items: Vec<(f32, SpriteCmd)> = Vec::new();
        let mut ground_end = None;

        let mut flush_ysort = |cmds: &mut Vec<SpriteCmd>, y_sort_items: &mut Vec<(f32, SpriteCmd)>| {
            if ground_end.is_none() {
                ground_end = Some(cmds.len());
                for ent in entities {
                    if let Some(&[aw, ah]) = self.atlas_sizes.get(&ent.atlas) {
                        if let Ok(uv) = frame_uv(ent.rect, aw, ah, ent.flip_x) {
                            y_sort_items.push((
                                ent.foot_y,
                                SpriteCmd {
                                    center: ent.world_pos,
                                    size: ent.size,
                                    uv,
                                    color: ent.color,
                                    texture: ent.atlas.clone(),
                                },
                            ));
                        }
                    }
                }
                y_sort_items.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (_, cmd) in y_sort_items.drain(..) {
                    cmds.push(cmd);
                }
            }
        };

        for layer_idx in layer_indices {
            let pass = map.layers[layer_idx].pass;
            if pass > LayerPass::YSort {
                flush_ysort(&mut cmds, &mut y_sort_items);
            }
            let mut layer_quads: Vec<SpriteCmd> = Vec::new();
            for (&coord, _) in &map.layers[layer_idx].chunks {
                if coord.0 < cmin_x || coord.0 > cmax_x || coord.1 < cmin_y || coord.1 > cmax_y {
                    continue;
                }
                if let Some(cached) = self.chunk_cache.get(&(layer_idx, coord)) {
                    if pass == LayerPass::YSort {
                        for q in &cached.quads {
                            y_sort_items.push((q.foot_y, q.cmd.clone()));
                        }
                    } else {
                        for q in &cached.quads {
                            layer_quads.push(q.cmd.clone());
                        }
                    }
                }
            }
            if pass != LayerPass::YSort && !layer_quads.is_empty() {
                // Group quads within the layer by atlas id to minimize GPU bind-group switches across multi-atlas tilesets.
                layer_quads.sort_by(|a, b| a.texture.cmp(&b.texture));
                cmds.extend(layer_quads);
            }
        }
        flush_ysort(&mut cmds, &mut y_sort_items);

        self.total_quads_drawn = cmds.len();
        let draw = |batch: &[SpriteCmd]| {
            self.pipeline
                .render_with(gpu.device(), gpu.queue(), view, batch, &self.store)
                .map_err(|e| format!("tilemap_v2 render_with: {e}"))
        };
        if let Some(draw_ground) = ground {
            let (terrain, actors) = cmds.split_at(ground_end.unwrap_or(cmds.len()));
            draw(terrain)?;
            draw_ground(&self.store)?;
            draw(actors)
        } else {
            draw(&cmds)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::vfs::{AGE_PCK_MAGIC, PckAssetSource};

    #[test]
    fn tileset_bakes_physics_nav_occluder_with_alternatives_and_scene_collection() {
        let ts = TileSetV2::from_json_bytes(
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [
                    {"id": "a", "path": "a.png", "width": 64, "height": 32},
                    {"id": "b", "path": "b.png", "width": 64, "height": 32}
                ],
                "tiles": [{
                    "id": 1,
                    "name": "wall_edge",
                    "atlas": "a",
                    "rect": [0, 0, 32, 32],
                    "physics_polygons": [[[0.0, 0.0], [0.5, 0.0], [0.5, 1.0], [0.0, 1.0]]],
                    "nav_polygons": [[[0.5, 0.0], [1.0, 0.0], [1.0, 1.0], [0.5, 1.0]]],
                    "occluder_polygons": [[[0.0, 0.2], [0.4, 0.2], [0.4, 0.8], [0.0, 0.8]]],
                    "alternatives": [{
                        "id": 1,
                        "flip_h": true,
                        "modulate": [0.8, 0.9, 1.0, 1.0]
                    }]
                }],
                "scene_collection": [{
                    "id": 100,
                    "name": "torch_stand",
                    "scene_path": "prefabs/torch.scene2d.json",
                    "offset": [0.25, -0.1]
                }]
            }))
            .unwrap()
            .as_slice(),
        )
        .unwrap();

        let tm = TileMapV2::from_json_bytes(
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 2.0, "tile_h": 2.0},
                "layers": [{
                    "name": "ground",
                    "pass": "ground",
                    "cells": [
                        {"x": 1, "y": 1, "tile_id": 1, "alternative_id": 0},
                        {"x": 2, "y": 1, "tile_id": 1, "alternative_id": 1},
                        {"x": 3, "y": 2, "tile_id": 100}
                    ]
                }]
            }))
            .unwrap()
            .as_slice(),
            ts,
        )
        .unwrap();

        let phys = tm.bake_physics_polygons();
        assert_eq!(phys.len(), 2);
        // Cell (2,1) flipped_h puts local x=[0..0.5] onto right half of tile [2..3] -> [4..6] world x: [5.0..6.0]
        let flipped_xs: Vec<f32> = phys[1].iter().map(|p| p[0]).collect();
        assert!(flipped_xs.iter().all(|&x| x >= 5.0 - 1e-4 && x <= 6.0 + 1e-4));

        assert_eq!(tm.bake_nav_polygons().len(), 2);
        assert_eq!(tm.bake_occluder_polygons().len(), 2);
        let scenes = tm.collect_scene_instances();
        assert_eq!(scenes.len(), 1);
        assert_eq!(scenes[0].0, "prefabs/torch.scene2d.json");
    }

    #[test]
    fn tilemap_v2_loads_from_pck_vfs_and_batches_multi_atlas() {
        let ts_bytes = serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [
                {"id": "a", "path": "a.png", "width": 32, "height": 32},
                {"id": "b", "path": "b.png", "width": 32, "height": 32}
            ],
            "tiles": [
                {"id": 1, "name": "t_a", "atlas": "a", "rect": [0, 0, 16, 16]},
                {"id": 2, "name": "t_b", "atlas": "b", "rect": [0, 0, 16, 16]}
            ]
        }))
        .unwrap();
        let tm_bytes = serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "ts.json",
            "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 0, "y": 0, "tile_id": 1}, {"x": 1, "y": 0, "tile_id": 2}]}]
        }))
        .unwrap();

        let files: Vec<(&str, &[u8])> = vec![("tm.json", &tm_bytes), ("ts.json", &ts_bytes)];
        let mut pck = Vec::from(*AGE_PCK_MAGIC);
        pck.extend_from_slice(&(files.len() as u32).to_le_bytes());
        let mut idx_sz = pck.len();
        for (n, _) in &files {
            idx_sz += 2 + n.len() + 16;
        }
        let mut cur = idx_sz as u64;
        let mut payload = Vec::new();
        for (n, b) in &files {
            pck.extend_from_slice(&(n.len() as u16).to_le_bytes());
            pck.extend_from_slice(n.as_bytes());
            pck.extend_from_slice(&cur.to_le_bytes());
            pck.extend_from_slice(&(b.len() as u64).to_le_bytes());
            payload.extend_from_slice(b);
            cur += b.len() as u64;
        }
        pck.extend_from_slice(&payload);

        let src = PckAssetSource::from_bytes(&pck).unwrap();
        let map = TileMapV2::load_from_source(&src, "tm.json").unwrap();
        assert_eq!(map.tileset().atlases().len(), 2);
        assert_eq!(map.get_tile(0, 1, 0).unwrap().tile_id, 2);
    }
}
