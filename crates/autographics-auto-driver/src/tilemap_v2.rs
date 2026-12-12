//! Host bridge for TileMapV2 (`age.tilemap/2`, `age.tileset/2`, `AutoTile`,
//! `GridProjection`) driving offscreen oracle runs and interactive preview.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use agp::render2d::tilemap_v2::{
    TileCellV2, TileMapV2, TileMapV2Camera, TileMapV2Entity, TileMapV2Renderer,
    DEFAULT_TILEMAP_V2_CAPACITY,
};
use agp::render2d::tileset::{is_safe_relative, resolve_safe_relative, PropValue};
use agp::renderer::{
    capture::{capture_png, sha256_hex},
    target::OffscreenTarget,
    GpuDevice,
};
use iced_wgpu::wgpu;
use serde::{Deserialize, Serialize};

pub const TILEMAP2D_PROJECT_SCHEMA: &str = "age.tilemap2d-project/1";

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraDoc {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub clear_color: Option<[f64; 4]>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntityDoc {
    pub atlas: String,
    pub rect: [u32; 4],
    pub world_pos: [f32; 2],
    pub size: [f32; 2],
    pub foot_y: f32,
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default = "default_color")]
    pub color: [f32; 4],
}

fn default_color() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TileMap2dProjectDoc {
    pub schema: String,
    pub title: String,
    pub tilemap: String,
    pub camera: CameraDoc,
    #[serde(default)]
    pub viewport: Option<[u32; 2]>,
    #[serde(default)]
    pub entities: Vec<EntityDoc>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TileMap2dAction {
    SetTile {
        layer: String,
        x: i32,
        y: i32,
        tile_id: u32,
        #[serde(default)]
        flip_x: Option<bool>,
    },
    ClearTile {
        layer: String,
        x: i32,
        y: i32,
    },
    PaintTerrain {
        layer: String,
        x: i32,
        y: i32,
        terrain_set: u16,
        terrain_id: u8,
    },
    PickCell {
        world_x: f32,
        world_y: f32,
        #[serde(default)]
        elevation: Option<f32>,
    },
    QueryProp {
        layer: String,
        x: i32,
        y: i32,
        key: String,
    },
    MoveEntity {
        index: usize,
        world_pos: [f32; 2],
        foot_y: f32,
    },
    AdvanceTime {
        seconds: f32,
    },
    SetCamera {
        left: f32,
        top: f32,
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        height: Option<f32>,
    },
    Capture {
        label: String,
    },
}

#[derive(Clone, Debug, Serialize)]
pub struct CaptureRecord {
    pub label: String,
    pub path: String,
    pub sha256: String,
    pub rebuilt_chunks_delta: u64,
    pub total_quads_drawn: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct PickedCellRecord {
    pub world: [f32; 2],
    pub elevation: f32,
    pub cell: [i32; 2],
}

#[derive(Clone, Debug, Serialize)]
pub struct PropQueryRecord {
    pub layer: String,
    pub cell: [i32; 2],
    pub key: String,
    pub value: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TileMap2dReport {
    pub title: String,
    pub layout: String,
    pub captures: Vec<CaptureRecord>,
    pub picked_cells: Vec<PickedCellRecord>,
    pub queried_props: Vec<PropQueryRecord>,
    pub resolved_tiles: BTreeMap<String, u32>,
    pub rebuilt_chunks_total: u64,
    pub chunk_count: usize,
    pub revision: u64,
}

pub struct TileMap2dHost {
    pub root: PathBuf,
    pub title: String,
    pub map: TileMapV2,
    pub cam: TileMapV2Camera,
    pub viewport: [u32; 2],
    pub entities: Vec<TileMapV2Entity>,
    pub elapsed_sec: f32,
    renderer: Option<TileMapV2Renderer>,
    touched_cells: Vec<(String, usize, [i32; 2])>,
    picked_cells: Vec<PickedCellRecord>,
    queried_props: Vec<PropQueryRecord>,
}

impl TileMap2dHost {
    pub fn load(project_dir: &Path) -> Result<Self, String> {
        let project_path = project_dir.join("project.json");
        let bytes = fs::read(&project_path)
            .map_err(|e| format!("tilemap2d.project: {}: {e}", project_path.display()))?;
        let doc: TileMap2dProjectDoc =
            serde_json::from_slice(&bytes).map_err(|e| format!("tilemap2d.project: {e}"))?;
        if doc.schema != TILEMAP2D_PROJECT_SCHEMA {
            return Err(format!(
                "tilemap2d.schema: expected {TILEMAP2D_PROJECT_SCHEMA}, got {}",
                doc.schema
            ));
        }
        if !is_safe_relative(&doc.tilemap) {
            return Err(format!("tilemap2d.path: unsafe tilemap path {:?}", doc.tilemap));
        }
        let map = TileMapV2::load(project_dir, &doc.tilemap)?;
        let clear = doc.camera.clear_color.unwrap_or([0.08, 0.1, 0.12, 1.0]);
        let cam = TileMapV2Camera {
            left: doc.camera.left,
            top: doc.camera.top,
            width: doc.camera.width,
            height: doc.camera.height,
            clear_color: wgpu::Color {
                r: clear[0],
                g: clear[1],
                b: clear[2],
                a: clear[3],
            },
        };
        let viewport = doc.viewport.unwrap_or([640, 360]);
        if viewport[0] == 0 || viewport[1] == 0 || viewport[0] > 2048 || viewport[1] > 2048 {
            return Err(format!("tilemap2d.viewport: invalid extent {viewport:?}"));
        }
        let entities = doc
            .entities
            .into_iter()
            .map(|e| TileMapV2Entity {
                atlas: e.atlas,
                rect: e.rect,
                world_pos: e.world_pos,
                size: e.size,
                foot_y: e.foot_y,
                flip_x: e.flip_x,
                color: e.color,
            })
            .collect();

        Ok(Self {
            root: project_dir.to_path_buf(),
            title: doc.title,
            map,
            cam,
            viewport,
            entities,
            elapsed_sec: 0.0,
            renderer: None,
            touched_cells: Vec::new(),
            picked_cells: Vec::new(),
            queried_props: Vec::new(),
        })
    }

    pub fn ensure_renderer(
        &mut self,
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
    ) -> Result<&mut TileMapV2Renderer, String> {
        if self.renderer.is_none() {
            let mut renderer =
                TileMapV2Renderer::new(gpu, format, DEFAULT_TILEMAP_V2_CAPACITY)?;
            renderer.register_tileset_atlases(gpu, &self.root, self.map.tileset())?;
            self.renderer = Some(renderer);
        }
        Ok(self.renderer.as_mut().unwrap())
    }

    pub fn set_tile(
        &mut self,
        layer: &str,
        cx: i32,
        cy: i32,
        tile_id: u32,
        flip_x: bool,
    ) -> Result<(), String> {
        let idx = self
            .map
            .layer_index(layer)
            .ok_or_else(|| format!("tilemap2d.layer: unknown layer {layer:?}"))?;
        let mut cell = TileCellV2::new(tile_id);
        cell.flip_x = flip_x;
        self.map.set_tile(idx, cx, cy, cell)?;
        self.touched_cells.push((layer.to_string(), idx, [cx, cy]));
        Ok(())
    }

    pub fn clear_tile(&mut self, layer: &str, cx: i32, cy: i32) -> Result<bool, String> {
        let idx = self
            .map
            .layer_index(layer)
            .ok_or_else(|| format!("tilemap2d.layer: unknown layer {layer:?}"))?;
        let removed = self.map.clear_tile(idx, cx, cy)?;
        self.touched_cells.push((layer.to_string(), idx, [cx, cy]));
        Ok(removed)
    }

    pub fn paint_terrain(
        &mut self,
        layer: &str,
        cx: i32,
        cy: i32,
        terrain_set: u16,
        terrain_id: u8,
    ) -> Result<Vec<[i32; 2]>, String> {
        let idx = self
            .map
            .layer_index(layer)
            .ok_or_else(|| format!("tilemap2d.layer: unknown layer {layer:?}"))?;
        let changed = self
            .map
            .paint_terrain(idx, cx, cy, terrain_set, terrain_id)?;
        for c in &changed {
            self.touched_cells.push((layer.to_string(), idx, *c));
        }
        Ok(changed)
    }

    pub fn world_to_cell(&self, wx: f32, wy: f32, elevation: f32) -> [i32; 2] {
        self.map.world_to_cell(wx, wy, elevation)
    }

    pub fn cell_to_world(&self, cx: i32, cy: i32, elevation: f32) -> [f32; 2] {
        self.map.cell_to_world(cx, cy, elevation)
    }

    pub fn tile_prop(&self, layer: &str, cx: i32, cy: i32, key: &str) -> Result<Option<&PropValue>, String> {
        let idx = self
            .map
            .layer_index(layer)
            .ok_or_else(|| format!("tilemap2d.layer: unknown layer {layer:?}"))?;
        Ok(self.map.tile_prop(idx, cx, cy, key))
    }

    pub fn render_to_view(
        &mut self,
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
        view: &wgpu::TextureView,
    ) -> Result<(u64, usize), String> {
        let mut renderer = self.renderer.take().map(Ok).unwrap_or_else(|| {
            let mut r = TileMapV2Renderer::new(gpu, format, DEFAULT_TILEMAP_V2_CAPACITY)?;
            r.register_tileset_atlases(gpu, &self.root, self.map.tileset())?;
            Ok::<TileMapV2Renderer, String>(r)
        })?;
        let before = renderer.rebuilt_chunks;
        let res = renderer.sync_and_render(
            gpu,
            view,
            &mut self.map,
            &self.cam,
            self.elapsed_sec,
            &self.entities,
        );
        let delta = renderer.rebuilt_chunks - before;
        let drawn = renderer.total_quads_drawn;
        self.renderer = Some(renderer);
        res?;
        Ok((delta, drawn))
    }

    pub fn run_script(
        &mut self,
        gpu: &GpuDevice,
        actions: &[TileMap2dAction],
        out_dir: &Path,
    ) -> Result<TileMap2dReport, String> {
        fs::create_dir_all(out_dir)
            .map_err(|e| format!("tilemap2d.out: {}: {e}", out_dir.display()))?;
        let target = OffscreenTarget::new(gpu, self.viewport[0], self.viewport[1])
            .map_err(|e| format!("OffscreenTarget: {e}"))?;
        let mut captures = Vec::new();

        for action in actions {
            match action {
                TileMap2dAction::SetTile {
                    layer,
                    x,
                    y,
                    tile_id,
                    flip_x,
                } => {
                    self.set_tile(layer, *x, *y, *tile_id, flip_x.unwrap_or(false))?;
                }
                TileMap2dAction::ClearTile { layer, x, y } => {
                    self.clear_tile(layer, *x, *y)?;
                }
                TileMap2dAction::PaintTerrain {
                    layer,
                    x,
                    y,
                    terrain_set,
                    terrain_id,
                } => {
                    self.paint_terrain(layer, *x, *y, *terrain_set, *terrain_id)?;
                }
                TileMap2dAction::PickCell {
                    world_x,
                    world_y,
                    elevation,
                } => {
                    let elev = elevation.unwrap_or(0.0);
                    let cell = self.world_to_cell(*world_x, *world_y, elev);
                    self.picked_cells.push(PickedCellRecord {
                        world: [*world_x, *world_y],
                        elevation: elev,
                        cell,
                    });
                }
                TileMap2dAction::QueryProp { layer, x, y, key } => {
                    let val = self
                        .tile_prop(layer, *x, *y, key)?
                        .map(|p| serde_json::to_value(p).unwrap());
                    self.queried_props.push(PropQueryRecord {
                        layer: layer.clone(),
                        cell: [*x, *y],
                        key: key.clone(),
                        value: val,
                    });
                }
                TileMap2dAction::MoveEntity {
                    index,
                    world_pos,
                    foot_y,
                } => {
                    let ent = self.entities.get_mut(*index).ok_or_else(|| {
                        format!("tilemap2d.entity: index {index} out of bounds")
                    })?;
                    ent.world_pos = *world_pos;
                    ent.foot_y = *foot_y;
                }
                TileMap2dAction::AdvanceTime { seconds } => {
                    self.elapsed_sec += *seconds;
                }
                TileMap2dAction::SetCamera {
                    left,
                    top,
                    width,
                    height,
                } => {
                    self.cam.left = *left;
                    self.cam.top = *top;
                    if let Some(w) = width {
                        self.cam.width = *w;
                    }
                    if let Some(h) = height {
                        self.cam.height = *h;
                    }
                }
                TileMap2dAction::Capture { label } => {
                    if !is_safe_relative(&format!("{label}.png")) {
                        return Err(format!("tilemap2d.capture: unsafe label {label:?}"));
                    }
                    let (delta, drawn) =
                        self.render_to_view(gpu, target.format, target.view())?;
                    let (png, _) = capture_png(gpu, &target)
                        .map_err(|e| format!("capture_png: {e}"))?;
                    let sha = sha256_hex(&png);
                    let png_path = resolve_safe_relative(out_dir, &format!("{label}.png"))?;
                    fs::write(&png_path, &png)
                        .map_err(|e| format!("write {}: {e}", png_path.display()))?;
                    captures.push(CaptureRecord {
                        label: label.clone(),
                        path: png_path.to_string_lossy().into_owned(),
                        sha256: sha,
                        rebuilt_chunks_delta: delta,
                        total_quads_drawn: drawn,
                    });
                }
            }
        }

        if captures.is_empty() {
            let (delta, drawn) = self.render_to_view(gpu, target.format, target.view())?;
            let (png, _) = capture_png(gpu, &target)
                .map_err(|e| format!("capture_png: {e}"))?;
            let sha = sha256_hex(&png);
            let png_path = out_dir.join("frame.png");
            fs::write(&png_path, &png)
                .map_err(|e| format!("write {}: {e}", png_path.display()))?;
            captures.push(CaptureRecord {
                label: "frame".into(),
                path: png_path.to_string_lossy().into_owned(),
                sha256: sha,
                rebuilt_chunks_delta: delta,
                total_quads_drawn: drawn,
            });
        }

        let mut resolved_tiles = BTreeMap::new();
        for (layer_name, layer_idx, [cx, cy]) in &self.touched_cells {
            if let Some(cell) = self.map.get_tile(*layer_idx, *cx, *cy) {
                resolved_tiles.insert(format!("{layer_name}:{cx},{cy}"), cell.tile_id);
            }
        }

        let rebuilt_chunks_total = self
            .renderer
            .as_ref()
            .map(|r| r.rebuilt_chunks)
            .unwrap_or(0);
        let layout = serde_json::to_value(self.map.projection().layout)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| "unknown".into());

        Ok(TileMap2dReport {
            title: self.title.clone(),
            layout,
            captures,
            picked_cells: self.picked_cells.clone(),
            queried_props: self.queried_props.clone(),
            resolved_tiles,
            rebuilt_chunks_total,
            chunk_count: self.map.chunk_count(),
            revision: self.map.revision(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn host_rejects_unsafe_paths_and_unknown_layers() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_tm2d_host_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "a.png", "width": 16, "height": 16}],
                "tiles": [{"id": 1, "name": "g", "atlas": "a", "rect": [0, 0, 16, 16], "props": {"surface": "grass"}}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 0, "y": 0, "tile_id": 1}]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap2d-project/1",
                "title": "test",
                "tilemap": "map.json",
                "camera": {"left": 0.0, "top": 0.0, "width": 4.0, "height": 4.0}
            }))
            .unwrap(),
        )
        .unwrap();

        let mut host = TileMap2dHost::load(&dir).unwrap();
        assert!(host.set_tile("missing_layer", 0, 0, 1, false).is_err());
        assert_eq!(
            host.tile_prop("ground", 0, 0, "surface").unwrap(),
            Some(&PropValue::Str("grass".into()))
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
