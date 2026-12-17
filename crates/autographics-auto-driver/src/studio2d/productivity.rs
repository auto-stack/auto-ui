//! Phase 16 (`AGE Studio 9.0`) productivity modules:
//! - Multi-tab / multi-document scene switcher (`DocumentTabManager`)
//! - Unified Undo/Redo history stack (`UndoHistoryLog`)
//! - Content-hashed asset thumbnail cache & 4x4 color mosaic (`AssetThumbnailCache`)
//! - Incremental hot-reload summary (`HotReloadSummary`)

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use agp::assets::decode_png_bytes;
use agp::render2d::tileset::resolve_safe_relative;
use agp::renderer::capture::sha256_hex;
use agp::scene2d::SceneDoc2D;
use serde::{Deserialize, Serialize};

use super::scene_editor::SceneEditor2d;

/// Lightweight asset metadata record shared across Studio asset scanning and thumbnail cache.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioAssetEntry {
    pub rel_path: String,
    pub kind: String,
    pub bytes: u64,
}

/// Snapshot state persisted for an individual open 2D scene document tab.
#[derive(Clone, Debug)]
pub struct SceneDocumentTab {
    pub id: String,
    pub title: String,
    pub rel_path: Option<String>,
    pub dirty: bool,
    pub scene_doc: SceneDoc2D,
    pub selected_paths: Vec<String>,
    pub viewport_pan: [f32; 2],
    pub viewport_zoom: f32,
    pub snap_grid: f32,
    pub snap_rot_deg: f32,
    pub snap_scale: f32,
}

/// Multi-document tab coordinator keeping scene trees, selections, and cameras isolated per tab.
#[derive(Clone, Debug, Default)]
pub struct DocumentTabManager {
    pub tabs: Vec<SceneDocumentTab>,
    pub active_idx: usize,
}

impl DocumentTabManager {
    pub fn init_with_editor(id: &str, title: &str, rel_path: Option<String>, ed: &SceneEditor2d) -> Self {
        Self {
            tabs: vec![SceneDocumentTab {
                id: id.to_string(),
                title: title.to_string(),
                rel_path,
                dirty: false,
                scene_doc: ed.to_scene_doc(),
                selected_paths: ed.selected_paths(),
                viewport_pan: ed.viewport_pan,
                viewport_zoom: ed.viewport_zoom,
                snap_grid: ed.snap_grid,
                snap_rot_deg: ed.gizmo_snap_rot_deg,
                snap_scale: ed.gizmo_snap_scale,
            }],
            active_idx: 0,
        }
    }

    pub fn active_tab(&self) -> Option<&SceneDocumentTab> {
        self.tabs.get(self.active_idx)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut SceneDocumentTab> {
        self.tabs.get_mut(self.active_idx)
    }

    pub fn mark_active_dirty(&mut self) {
        if let Some(t) = self.tabs.get_mut(self.active_idx) {
            t.dirty = true;
        }
    }

    pub fn save_active_from(&mut self, ed: &SceneEditor2d) {
        if let Some(t) = self.tabs.get_mut(self.active_idx) {
            t.scene_doc = ed.to_scene_doc();
            t.selected_paths = ed.selected_paths();
            t.viewport_pan = ed.viewport_pan;
            t.viewport_zoom = ed.viewport_zoom;
            t.snap_grid = ed.snap_grid;
            t.snap_rot_deg = ed.gizmo_snap_rot_deg;
            t.snap_scale = ed.gizmo_snap_scale;
        }
    }

    pub fn restore_active_into(&self, ed: &mut SceneEditor2d) -> Result<(), String> {
        let Some(t) = self.tabs.get(self.active_idx) else {
            return Err("doc_tab: no active tab".into());
        };
        ed.load_scene_doc(&t.scene_doc)?;
        ed.set_viewport(t.viewport_pan, t.viewport_zoom, t.snap_grid);
        ed.set_snap_settings(t.snap_grid, t.snap_rot_deg, t.snap_scale);
        if !t.selected_paths.is_empty() {
            let valid: Vec<String> = t
                .selected_paths
                .iter()
                .filter(|p| ed.tree.find_by_path(p).is_some())
                .cloned()
                .collect();
            if !valid.is_empty() {
                let _ = ed.select_multi(&valid);
            }
        }
        Ok(())
    }

    pub fn open_or_switch(
        &mut self,
        id: &str,
        title: &str,
        rel_path: Option<String>,
        doc: Option<SceneDoc2D>,
        ed: &mut SceneEditor2d,
    ) -> Result<String, String> {
        self.save_active_from(ed);
        if let Some(idx) = self.tabs.iter().position(|t| t.id == id) {
            self.active_idx = idx;
            self.restore_active_into(ed)?;
            return Ok(self.tabs[idx].id.clone());
        }
        let next_doc = match doc {
            Some(d) => d,
            None => {
                let fresh = SceneEditor2d::new()?;
                fresh.to_scene_doc()
            }
        };
        self.tabs.push(SceneDocumentTab {
            id: id.to_string(),
            title: title.to_string(),
            rel_path,
            dirty: false,
            scene_doc: next_doc,
            selected_paths: Vec::new(),
            viewport_pan: [0.0, 0.0],
            viewport_zoom: 1.0,
            snap_grid: ed.snap_grid,
            snap_rot_deg: ed.gizmo_snap_rot_deg,
            snap_scale: ed.gizmo_snap_scale,
        });
        self.active_idx = self.tabs.len() - 1;
        self.restore_active_into(ed)?;
        Ok(id.to_string())
    }

    pub fn switch_to(&mut self, id: &str, ed: &mut SceneEditor2d) -> Result<String, String> {
        let Some(idx) = self.tabs.iter().position(|t| t.id == id) else {
            return Err(format!("doc_tab: unknown tab {id:?}"));
        };
        if idx != self.active_idx {
            self.save_active_from(ed);
            self.active_idx = idx;
            self.restore_active_into(ed)?;
        }
        Ok(id.to_string())
    }

    pub fn close_tab(&mut self, id: &str, ed: &mut SceneEditor2d) -> Result<bool, String> {
        if self.tabs.len() <= 1 {
            return Ok(false);
        }
        let Some(idx) = self.tabs.iter().position(|t| t.id == id) else {
            return Err(format!("doc_tab: unknown tab {id:?}"));
        };
        self.save_active_from(ed);
        self.tabs.remove(idx);
        if self.active_idx >= self.tabs.len() {
            self.active_idx = self.tabs.len() - 1;
        } else if idx < self.active_idx {
            self.active_idx = self.active_idx.saturating_sub(1);
        }
        self.restore_active_into(ed)?;
        Ok(true)
    }

    pub fn summary_rows(&self) -> Vec<(String, String, bool, bool)> {
        self.tabs
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id.clone(), t.title.clone(), t.dirty, i == self.active_idx))
            .collect()
    }
}

/// Editor domain owning an undoable operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryDomain {
    Scene,
    TileMap,
    Inspector,
}

impl HistoryDomain {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Scene => "Scene",
            Self::TileMap => "TileMap",
            Self::Inspector => "Inspector",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntryRecord {
    pub seq: u64,
    pub domain: HistoryDomain,
    pub label: String,
}

/// Unified linear Undo/Redo log tracking labeled commands across Scene, TileMap, and Inspector.
#[derive(Clone, Debug, Default)]
pub struct UndoHistoryLog {
    next_seq: u64,
    pub undo_entries: Vec<HistoryEntryRecord>,
    pub redo_entries: Vec<HistoryEntryRecord>,
}

impl UndoHistoryLog {
    pub fn clear(&mut self) {
        self.undo_entries.clear();
        self.redo_entries.clear();
    }

    pub fn record(&mut self, domain: HistoryDomain, label: impl Into<String>) -> u64 {
        self.next_seq += 1;
        self.undo_entries.push(HistoryEntryRecord {
            seq: self.next_seq,
            domain,
            label: label.into(),
        });
        self.redo_entries.clear();
        self.next_seq
    }

    pub fn pop_undo(&mut self) -> Option<HistoryEntryRecord> {
        let entry = self.undo_entries.pop()?;
        self.redo_entries.push(entry.clone());
        Some(entry)
    }

    pub fn pop_redo(&mut self) -> Option<HistoryEntryRecord> {
        let entry = self.redo_entries.pop()?;
        self.undo_entries.push(entry.clone());
        Some(entry)
    }

    pub fn cursor(&self) -> usize {
        self.undo_entries.len()
    }

    pub fn total_len(&self) -> usize {
        self.undo_entries.len() + self.redo_entries.len()
    }

    /// Returns `(cursor_index_after_step, display_label, is_active_cursor)` for UI display.
    pub fn display_rows(&self) -> Vec<(usize, String, bool)> {
        let mut rows = Vec::with_capacity(1 + self.total_len());
        rows.push((0, "00 Init State".to_string(), self.cursor() == 0));
        for (idx, e) in self.undo_entries.iter().enumerate() {
            let cur = idx + 1;
            rows.push((
                cur,
                format!("{:02} [{}] {}", cur, e.domain.tag(), e.label),
                cur == self.cursor(),
            ));
        }
        for (rev_i, e) in self.redo_entries.iter().rev().enumerate() {
            let cur = self.undo_entries.len() + 1 + rev_i;
            rows.push((
                cur,
                format!("{:02} [{}] {} (redo)", cur, e.domain.tag(), e.label),
                false,
            ));
        }
        rows
    }
}

/// Content-hashed asset thumbnail entry with decoded dimensions and 4x4 color mosaic swatches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetThumbInfo {
    pub rel_path: String,
    pub kind: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub sha256_prefix: String,
    pub avg_rgba: [u8; 4],
    pub mosaic_4x4: Vec<[u8; 4]>,
    pub cache_hit: bool,
}

/// Reusable thumbnail cache keyed by normalized relative path + SHA-256 fingerprint.
#[derive(Clone, Debug, Default)]
pub struct AssetThumbnailCache {
    pub entries: BTreeMap<String, AssetThumbInfo>,
    pub cache_hits: usize,
    pub cache_misses: usize,
}

impl AssetThumbnailCache {
    pub fn invalidate_paths(&mut self, rel_paths: &[String]) {
        for rel in rel_paths {
            self.entries.remove(rel);
        }
    }

    pub fn refresh_from_dir(&mut self, root: &Path, assets: &[StudioAssetEntry]) {
        for asset in assets {
            let Ok(abs) = resolve_safe_relative(root, &asset.rel_path) else {
                continue;
            };
            let Ok(raw) = fs::read(&abs) else {
                continue;
            };
            let hash_full = sha256_hex(&raw);
            let prefix: String = hash_full.chars().take(16).collect();
            let byte_len = raw.len() as u64;

            if let Some(existing) = self.entries.get_mut(&asset.rel_path) {
                if existing.bytes == byte_len && existing.sha256_prefix == prefix {
                    existing.cache_hit = true;
                    self.cache_hits += 1;
                    continue;
                }
            }

            self.cache_misses += 1;
            let (width, height, avg_rgba, mosaic_4x4) = if asset.rel_path.ends_with(".png") {
                if let Ok(img) = decode_png_bytes(&raw, &hash_full) {
                    compute_png_mosaic(&img.rgba, img.width, img.height)
                } else {
                    (0, 0, [140, 80, 80, 255], vec![[140, 80, 80, 255]; 16])
                }
            } else {
                let swatch = match asset.kind.as_str() {
                    "script" => [84, 186, 255, 255],
                    "json" | "tileset" | "tilemap" | "scene" | "prefab" => [246, 198, 78, 255],
                    "audio" => [130, 224, 138, 255],
                    _ => [168, 178, 198, 255],
                };
                let mosaic = deterministic_badge_mosaic(swatch, raw.first().copied().unwrap_or(0));
                (16, 16, swatch, mosaic)
            };

            self.entries.insert(
                asset.rel_path.clone(),
                AssetThumbInfo {
                    rel_path: asset.rel_path.clone(),
                    kind: asset.kind.clone(),
                    width,
                    height,
                    bytes: byte_len,
                    sha256_prefix: prefix,
                    avg_rgba,
                    mosaic_4x4,
                    cache_hit: false,
                },
            );
        }
    }
}

fn compute_png_mosaic(rgba: &[u8], width: u32, height: u32) -> (u32, u32, [u8; 4], Vec<[u8; 4]>) {
    if width == 0 || height == 0 || rgba.len() < 4 {
        return (width, height, [120, 120, 130, 255], vec![[120, 120, 130, 255]; 16]);
    }
    let mut mosaic = Vec::with_capacity(16);
    let mut total_r = 0u64;
    let mut total_g = 0u64;
    let mut total_b = 0u64;
    let mut total_a = 0u64;
    let mut total_cnt = 0u64;

    for gy in 0..4u32 {
        let y0 = (gy * height) / 4;
        let y1 = (((gy + 1) * height) / 4).max(y0 + 1).min(height);
        for gx in 0..4u32 {
            let x0 = (gx * width) / 4;
            let x1 = (((gx + 1) * width) / 4).max(x0 + 1).min(width);
            let mut r = 0u64;
            let mut g = 0u64;
            let mut b = 0u64;
            let mut a = 0u64;
            let mut cnt = 0u64;
            let step_y = ((y1 - y0) / 4).max(1);
            let step_x = ((x1 - x0) / 4).max(1);
            let mut y = y0;
            while y < y1 {
                let mut x = x0;
                while x < x1 {
                    let idx = ((y * width + x) * 4) as usize;
                    if idx + 3 < rgba.len() {
                        r += rgba[idx] as u64;
                        g += rgba[idx + 1] as u64;
                        b += rgba[idx + 2] as u64;
                        a += rgba[idx + 3] as u64;
                        cnt += 1;
                    }
                    x += step_x;
                }
                y += step_y;
            }
            let cell = if cnt > 0 {
                total_r += r;
                total_g += g;
                total_b += b;
                total_a += a;
                total_cnt += cnt;
                [
                    (r / cnt) as u8,
                    (g / cnt) as u8,
                    (b / cnt) as u8,
                    (a / cnt).max(64) as u8,
                ]
            } else {
                [64, 72, 88, 255]
            };
            mosaic.push(cell);
        }
    }
    let avg = if total_cnt > 0 {
        [
            (total_r / total_cnt) as u8,
            (total_g / total_cnt) as u8,
            (total_b / total_cnt) as u8,
            (total_a / total_cnt).max(64) as u8,
        ]
    } else {
        [120, 120, 130, 255]
    };
    (width, height, avg, mosaic)
}

fn deterministic_badge_mosaic(base: [u8; 4], seed: u8) -> Vec<[u8; 4]> {
    let mut out = Vec::with_capacity(16);
    for i in 0..16u8 {
        let on_diag = (i / 4 == i % 4) || ((i / 4) + (i % 4) == 3);
        let boost = if on_diag { 28i16 } else { -18i16 };
        let tint = ((seed.wrapping_add(i * 17)) & 0x0f) as i16 - 8;
        out.push([
            (base[0] as i16 + boost + tint).clamp(24, 255) as u8,
            (base[1] as i16 + boost).clamp(24, 255) as u8,
            (base[2] as i16 + boost - tint).clamp(24, 255) as u8,
            255,
        ]);
    }
    out
}

/// Summary returned by incremental `HotReloadWatcher` polling in Studio 9.0.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotReloadSummary {
    pub changed_scripts: Vec<String>,
    pub changed_textures: Vec<String>,
    pub changed_json: Vec<String>,
    pub total_changed: usize,
}
