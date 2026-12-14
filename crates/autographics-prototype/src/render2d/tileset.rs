//! Versioned TileSet v2 asset model supporting up to 2048x2048 atlases,
//! animated tiles, weighted random variants, custom properties, and AutoTile
//! terrain sets (`age.tileset/2`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

use crate::assets::{AssetSource, DirAssetSource};

pub const TILESET_V2_SCHEMA: &str = "age.tileset/2";
pub const MAX_TILESET_ATLAS_EDGE: u32 = 2048;
pub const MAX_TILESET_JSON_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TileSetAtlas {
    pub id: String,
    pub path: String,
    #[serde(default)]
    pub sha256: Option<String>,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TileAnim {
    pub frames: Vec<[u32; 4]>,
    pub fps: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TileVariant {
    pub rect: [u32; 4],
    #[serde(default = "default_weight")]
    pub weight: u32,
}

fn default_weight() -> u32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum PropValue {
    Bool(bool),
    Int(i32),
    Float(f32),
    Str(String),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AutoTileMode {
    Cardinal4,
    Blob47,
    TerrainPeering,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TerrainDef {
    pub id: u8,
    pub name: String,
    pub default_tile: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AutoTileRule {
    pub terrain: u8,
    #[serde(default)]
    pub mask: Option<u8>,
    /// Optional 8-neighbor peering bits `[N, NE, E, SE, S, SW, W, NW]` where
    /// `None` acts as wildcard.
    #[serde(default)]
    pub peering: Option<[Option<u8>; 8]>,
    pub tile_id: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TerrainSetDef {
    pub id: u16,
    pub name: String,
    pub mode: AutoTileMode,
    pub terrains: Vec<TerrainDef>,
    pub rules: Vec<AutoTileRule>,
}

fn default_anchor() -> [f32; 2] {
    [0.5, 0.5]
}

fn default_white4() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

/// Alternate transform/tint/collision variant sharing a base tile's atlas rect (`W2D-15`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TileAlternative {
    pub id: u16,
    #[serde(default)]
    pub flip_h: bool,
    #[serde(default)]
    pub flip_v: bool,
    #[serde(default)]
    pub transpose: bool,
    #[serde(default = "default_white4")]
    pub modulate: [f32; 4],
    #[serde(default)]
    pub physics_override: Option<Vec<Vec<[f32; 2]>>>,
}

/// Scene-tile entry inside `ScenesCollectionSource` (`W2D-15`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SceneTileDef {
    pub id: u32,
    pub name: String,
    pub scene_path: String,
    #[serde(default)]
    pub offset: [f32; 2],
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TileDef {
    pub id: u32,
    pub name: String,
    pub atlas: String,
    pub rect: [u32; 4],
    #[serde(default)]
    pub size_world: Option<[f32; 2]>,
    #[serde(default = "default_anchor")]
    pub anchor: [f32; 2],
    #[serde(default)]
    pub anim: Option<TileAnim>,
    #[serde(default)]
    pub variants: Vec<TileVariant>,
    #[serde(default)]
    pub solid: bool,
    #[serde(default)]
    pub collider_height: f32,
    #[serde(default)]
    pub bump: Option<super::autobump::BumpShape>,
    #[serde(default)]
    pub bump_locked: bool,
    #[serde(default)]
    pub elevation: i8,
    #[serde(default)]
    pub y_sort_origin: f32,
    #[serde(default)]
    pub props: BTreeMap<String, PropValue>,
    #[serde(default)]
    pub physics_polygons: Vec<Vec<[f32; 2]>>,
    #[serde(default)]
    pub nav_polygons: Vec<Vec<[f32; 2]>>,
    #[serde(default)]
    pub occluder_polygons: Vec<Vec<[f32; 2]>>,
    #[serde(default)]
    pub alternatives: Vec<TileAlternative>,
}

impl TileDef {
    pub fn new(
        id: u32,
        name: impl Into<String>,
        atlas: impl Into<String>,
        rect: [u32; 4],
    ) -> Self {
        Self {
            id,
            name: name.into(),
            atlas: atlas.into(),
            rect,
            size_world: None,
            anchor: default_anchor(),
            anim: None,
            variants: Vec::new(),
            solid: false,
            collider_height: 0.0,
            bump: None,
            bump_locked: false,
            elevation: 0,
            y_sort_origin: 0.0,
            props: BTreeMap::new(),
            physics_polygons: Vec::new(),
            nav_polygons: Vec::new(),
            occluder_polygons: Vec::new(),
            alternatives: Vec::new(),
        }
    }

    pub fn alternative(&self, alt_id: u16) -> Option<&TileAlternative> {
        self.alternatives.iter().find(|a| a.id == alt_id)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct TileSetDoc {
    schema: String,
    #[serde(default)]
    tile_px: Option<u32>,
    atlases: Vec<TileSetAtlas>,
    tiles: Vec<TileDef>,
    #[serde(default)]
    terrain_sets: Vec<TerrainSetDef>,
    #[serde(default)]
    scene_collection: Vec<SceneTileDef>,
}

/// Validated TileSet v2 catalog shared across runtime, AutoTile solver, and editor.
#[derive(Clone, Debug, PartialEq)]
pub struct TileSetV2 {
    pub tile_px: Option<u32>,
    atlases: Vec<TileSetAtlas>,
    atlas_by_id: BTreeMap<String, usize>,
    tiles: Vec<TileDef>,
    tile_by_id: BTreeMap<u32, usize>,
    tile_by_name: BTreeMap<String, u32>,
    terrain_sets: Vec<TerrainSetDef>,
    terrain_by_id: BTreeMap<u16, usize>,
    scene_collection: Vec<SceneTileDef>,
    scene_by_id: BTreeMap<u32, usize>,
}

impl TileSetV2 {
    pub fn load(asset_root: &Path, rel_path: &str) -> Result<Self, String> {
        let src = DirAssetSource::new(asset_root);
        Self::load_from_source(&src, rel_path)
    }

    pub fn load_from_source(source: &dyn AssetSource, rel_path: &str) -> Result<Self, String> {
        let bytes = source.read_bytes(rel_path)?;
        if bytes.len() > MAX_TILESET_JSON_BYTES {
            return Err(format!(
                "tileset.budget: {} exceeds {} bytes",
                rel_path, MAX_TILESET_JSON_BYTES
            ));
        }
        Self::from_json_bytes(&bytes)
    }

    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_TILESET_JSON_BYTES {
            return Err("tileset.budget: metadata exceeds 4MiB".into());
        }
        let doc: TileSetDoc =
            serde_json::from_slice(bytes).map_err(|e| format!("tileset.format: {e}"))?;
        if doc.schema != TILESET_V2_SCHEMA {
            return Err(format!("tileset.schema: expected {TILESET_V2_SCHEMA}, got {}", doc.schema));
        }
        if doc.atlases.is_empty() {
            return Err("tileset.atlases: at least one atlas is required".into());
        }

        let mut atlas_by_id = BTreeMap::new();
        for (idx, atlas) in doc.atlases.iter().enumerate() {
            if atlas.id.trim().is_empty() {
                return Err("tileset.atlas: empty id".into());
            }
            if !is_safe_relative(&atlas.path) {
                return Err(format!("tileset.atlas-path: unsafe path {:?}", atlas.path));
            }
            if atlas.width == 0
                || atlas.height == 0
                || atlas.width > MAX_TILESET_ATLAS_EDGE
                || atlas.height > MAX_TILESET_ATLAS_EDGE
            {
                return Err(format!(
                    "tileset.atlas-extent: {}x{} outside 1..={MAX_TILESET_ATLAS_EDGE}",
                    atlas.width, atlas.height
                ));
            }
            if let Some(sha) = &atlas.sha256 {
                if sha.len() != 64
                    || !sha
                        .bytes()
                        .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                {
                    return Err(format!("tileset.atlas-sha256: invalid digest for {}", atlas.id));
                }
            }
            if atlas_by_id.insert(atlas.id.clone(), idx).is_some() {
                return Err(format!("tileset.atlas-duplicate: {}", atlas.id));
            }
        }

        let mut tile_by_id = BTreeMap::new();
        let mut tile_by_name = BTreeMap::new();
        for (idx, tile) in doc.tiles.iter().enumerate() {
            let Some(&atlas_idx) = atlas_by_id.get(&tile.atlas) else {
                return Err(format!(
                    "tileset.tile-atlas: tile {} references unknown atlas {}",
                    tile.id, tile.atlas
                ));
            };
            let atlas = &doc.atlases[atlas_idx];
            validate_rect(tile.rect, atlas.width, atlas.height, tile.id)?;
            if let Some([w, h]) = tile.size_world {
                if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
                    return Err(format!("tileset.tile-size: invalid world size on tile {}", tile.id));
                }
            }
            if !tile.anchor[0].is_finite()
                || !tile.anchor[1].is_finite()
                || !tile.y_sort_origin.is_finite()
            {
                return Err(format!("tileset.tile-float: non-finite geometry on tile {}", tile.id));
            }
            if let Some(anim) = &tile.anim {
                if anim.frames.is_empty() || !anim.fps.is_finite() || anim.fps <= 0.0 {
                    return Err(format!("tileset.tile-anim: invalid anim on tile {}", tile.id));
                }
                for &frame in &anim.frames {
                    validate_rect(frame, atlas.width, atlas.height, tile.id)?;
                }
            }
            for variant in &tile.variants {
                if variant.weight == 0 {
                    return Err(format!("tileset.tile-variant: zero weight on tile {}", tile.id));
                }
                validate_rect(variant.rect, atlas.width, atlas.height, tile.id)?;
            }
            if tile_by_id.insert(tile.id, idx).is_some() {
                return Err(format!("tileset.tile-duplicate: id {}", tile.id));
            }
            if !tile.name.is_empty() && tile_by_name.insert(tile.name.clone(), tile.id).is_some() {
                return Err(format!("tileset.tile-name-duplicate: {}", tile.name));
            }
        }

        let mut terrain_by_id = BTreeMap::new();
        for (idx, set) in doc.terrain_sets.iter().enumerate() {
            if terrain_by_id.insert(set.id, idx).is_some() {
                return Err(format!("tileset.terrain-set-duplicate: {}", set.id));
            }
            let mut terrain_ids = BTreeSet::new();
            for t in &set.terrains {
                if !terrain_ids.insert(t.id) {
                    return Err(format!(
                        "tileset.terrain-duplicate: set {} terrain {}",
                        set.id, t.id
                    ));
                }
                if !tile_by_id.contains_key(&t.default_tile) {
                    return Err(format!(
                        "tileset.terrain-tile: missing default_tile {} in set {}",
                        t.default_tile, set.id
                    ));
                }
            }
            for rule in &set.rules {
                if !terrain_ids.contains(&rule.terrain) {
                    return Err(format!(
                        "tileset.rule-terrain: unknown terrain {} in set {}",
                        rule.terrain, set.id
                    ));
                }
                if !tile_by_id.contains_key(&rule.tile_id) {
                    return Err(format!(
                        "tileset.rule-tile: missing tile {} in set {}",
                        rule.tile_id, set.id
                    ));
                }
                match set.mode {
                    AutoTileMode::Cardinal4 => {
                        let m = rule.mask.ok_or_else(|| {
                            format!("tileset.rule-mask: Cardinal4 rule missing mask in set {}", set.id)
                        })?;
                        if m > 15 {
                            return Err(format!("tileset.rule-mask: Cardinal4 mask {m} > 15"));
                        }
                    }
                    AutoTileMode::Blob47 => {
                        if rule.mask.is_none() {
                            return Err(format!(
                                "tileset.rule-mask: Blob47 rule missing mask in set {}",
                                set.id
                            ));
                        }
                    }
                    AutoTileMode::TerrainPeering => {
                        if rule.peering.is_none() {
                            return Err(format!(
                                "tileset.rule-peering: TerrainPeering rule missing peering in set {}",
                                set.id
                            ));
                        }
                    }
                }
            }
        }

        let mut scene_by_id = BTreeMap::new();
        for (idx, sc) in doc.scene_collection.iter().enumerate() {
            if !is_safe_relative(&sc.scene_path) {
                return Err(format!("tileset.scene-path: unsafe path {:?}", sc.scene_path));
            }
            if tile_by_id.contains_key(&sc.id) || scene_by_id.insert(sc.id, idx).is_some() {
                return Err(format!("tileset.scene-duplicate: id {}", sc.id));
            }
        }

        Ok(Self {
            tile_px: doc.tile_px,
            atlases: doc.atlases,
            atlas_by_id,
            tiles: doc.tiles,
            tile_by_id,
            tile_by_name,
            terrain_sets: doc.terrain_sets,
            terrain_by_id,
            scene_collection: doc.scene_collection,
            scene_by_id,
        })
    }

    pub fn empty() -> Self {
        Self {
            tile_px: None,
            atlases: Vec::new(),
            atlas_by_id: BTreeMap::new(),
            tiles: Vec::new(),
            tile_by_id: BTreeMap::new(),
            tile_by_name: BTreeMap::new(),
            terrain_sets: Vec::new(),
            terrain_by_id: BTreeMap::new(),
            scene_collection: Vec::new(),
            scene_by_id: BTreeMap::new(),
        }
    }

    pub fn add_atlas(&mut self, atlas: TileSetAtlas) -> Result<(), String> {
        if atlas.id.trim().is_empty() || !is_safe_relative(&atlas.path) {
            return Err(format!("tileset.atlas: invalid id/path {:?}", atlas.id));
        }
        if atlas.width == 0
            || atlas.height == 0
            || atlas.width > MAX_TILESET_ATLAS_EDGE
            || atlas.height > MAX_TILESET_ATLAS_EDGE
        {
            return Err(format!("tileset.atlas-extent: {}x{}", atlas.width, atlas.height));
        }
        if let Some(&idx) = self.atlas_by_id.get(&atlas.id) {
            self.atlases[idx] = atlas;
        } else {
            let idx = self.atlases.len();
            self.atlas_by_id.insert(atlas.id.clone(), idx);
            self.atlases.push(atlas);
        }
        Ok(())
    }

    pub fn upsert_tile(&mut self, tile: TileDef) -> Result<(), String> {
        let Some(&atlas_idx) = self.atlas_by_id.get(&tile.atlas) else {
            return Err(format!("tileset.tile-atlas: unknown atlas {:?}", tile.atlas));
        };
        let atlas = &self.atlases[atlas_idx];
        validate_rect(tile.rect, atlas.width, atlas.height, tile.id)?;
        if let Some(&idx) = self.tile_by_id.get(&tile.id) {
            let old_name = self.tiles[idx].name.clone();
            if !old_name.is_empty() {
                self.tile_by_name.remove(&old_name);
            }
            if !tile.name.is_empty() {
                self.tile_by_name.insert(tile.name.clone(), tile.id);
            }
            self.tiles[idx] = tile;
        } else {
            let idx = self.tiles.len();
            self.tile_by_id.insert(tile.id, idx);
            if !tile.name.is_empty() {
                self.tile_by_name.insert(tile.name.clone(), tile.id);
            }
            self.tiles.push(tile);
        }
        Ok(())
    }

    pub fn tile_mut(&mut self, id: u32) -> Option<&mut TileDef> {
        self.tile_by_id.get(&id).copied().map(|idx| &mut self.tiles[idx])
    }

    pub fn upsert_terrain_set(&mut self, set: TerrainSetDef) {
        if let Some(&idx) = self.terrain_by_id.get(&set.id) {
            self.terrain_sets[idx] = set;
        } else {
            let idx = self.terrain_sets.len();
            self.terrain_by_id.insert(set.id, idx);
            self.terrain_sets.push(set);
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        let doc = TileSetDoc {
            schema: TILESET_V2_SCHEMA.to_string(),
            tile_px: self.tile_px,
            atlases: self.atlases.clone(),
            tiles: self.tiles.clone(),
            terrain_sets: self.terrain_sets.clone(),
            scene_collection: self.scene_collection.clone(),
        };
        serde_json::to_string_pretty(&doc).map_err(|e| format!("tileset.serialize: {e}"))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let json = self.to_json_pretty()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("tileset.mkdir: {e}"))?;
        }
        fs::write(path, json).map_err(|e| format!("tileset.write: {e}"))
    }

    pub fn atlases(&self) -> &[TileSetAtlas] {
        &self.atlases
    }

    pub fn tiles(&self) -> &[TileDef] {
        &self.tiles
    }

    pub fn terrain_sets(&self) -> &[TerrainSetDef] {
        &self.terrain_sets
    }

    pub fn scene_collection(&self) -> &[SceneTileDef] {
        &self.scene_collection
    }

    pub fn scene_tile(&self, id: u32) -> Option<&SceneTileDef> {
        self.scene_by_id
            .get(&id)
            .map(|&idx| &self.scene_collection[idx])
    }

    pub fn tile(&self, id: u32) -> Option<&TileDef> {
        self.tile_by_id.get(&id).map(|&idx| &self.tiles[idx])
    }

    pub fn tile_by_name(&self, name: &str) -> Option<&TileDef> {
        self.tile_by_name
            .get(name)
            .and_then(|&id| self.tile(id))
    }

    pub fn terrain_set(&self, id: u16) -> Option<&TerrainSetDef> {
        self.terrain_by_id
            .get(&id)
            .map(|&idx| &self.terrain_sets[idx])
    }

    pub fn tile_prop(&self, id: u32, key: &str) -> Option<&PropValue> {
        self.tile(id).and_then(|t| t.props.get(key))
    }

    /// Resolve `(atlas_id, source_rect)` for a tile at cell `(cx, cy)` and
    /// `elapsed_sec`, handling animated tiles and deterministic coordinate-hashed
    /// weighted variants.
    pub fn resolve_rect(
        &self,
        tile_id: u32,
        cx: i32,
        cy: i32,
        elapsed_sec: f32,
    ) -> Option<(&str, [u32; 4])> {
        let def = self.tile(tile_id)?;
        if let Some(anim) = &def.anim {
            let t = if elapsed_sec.is_finite() && elapsed_sec > 0.0 {
                elapsed_sec
            } else {
                0.0
            };
            let idx = (t * anim.fps).floor() as usize % anim.frames.len();
            return Some((def.atlas.as_str(), anim.frames[idx]));
        }
        if !def.variants.is_empty() {
            let total: u64 = def.variants.iter().map(|v| u64::from(v.weight)).sum();
            if total > 0 {
                let mut pick = cell_hash(cx, cy, tile_id) % total;
                for v in &def.variants {
                    let w = u64::from(v.weight);
                    if pick < w {
                        return Some((def.atlas.as_str(), v.rect));
                    }
                    pick -= w;
                }
            }
        }
        Some((def.atlas.as_str(), def.rect))
    }
}

fn cell_hash(cx: i32, cy: i32, tile_id: u32) -> u64 {
    let mut x = (cx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (cy as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ u64::from(tile_id).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x
}

fn validate_rect(rect: [u32; 4], aw: u32, ah: u32, tile_id: u32) -> Result<(), String> {
    let [x, y, w, h] = rect;
    if w == 0 || h == 0 || w > aw || h > ah || x > aw - w || y > ah - h {
        return Err(format!(
            "tileset.tile-rect: tile {tile_id} rect {rect:?} outside {aw}x{ah}"
        ));
    }
    Ok(())
}

pub fn is_safe_relative(rel: &str) -> bool {
    if rel.is_empty() || rel.contains('\\') {
        return false;
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return false;
    }
    path.components()
        .all(|c| matches!(c, Component::Normal(_)))
}

pub fn resolve_safe_relative(root: &Path, rel: &str) -> Result<std::path::PathBuf, String> {
    if !is_safe_relative(rel) {
        return Err(format!("tileset.path: unsafe relative path {rel:?}"));
    }
    Ok(root.join(rel))
}
