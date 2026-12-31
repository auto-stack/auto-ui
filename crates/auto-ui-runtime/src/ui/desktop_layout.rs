//! PLAN-118 (UX-02): Unified desktop grid geometry, edit transactions,
//! app/folder showcases, read-only Explorer directory proxy, legacy migration
//! dry-run, output adaptation/staging, and revision-checked atomic persistence.
//!
//! Single source of truth consumed by both `auto-ui-runtime` (`desktop_host.rs`)
//! and `auto-os` (`host/desktop/src/desktop_layout.rs`) so drawing, hit-testing,
//! drag ghosts, accessibility bounds, and persistence never diverge.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

/// Logical cell dimensions and pitch (Design 13 §4, PLAN-118 §5.1).
pub const CELL_W: f32 = 80.0;
pub const CELL_H: f32 = 72.0;
pub const CELL_GAP: f32 = 8.0;
pub const STEP_X: f32 = CELL_W + CELL_GAP; // 88.0
pub const STEP_Y: f32 = CELL_H + CELL_GAP; // 80.0
pub const DRAG_THRESHOLD_LPX: f32 = 6.0;
pub const LAYOUT_SCHEMA_VERSION: u32 = 2;

// ---------------------------------------------------------------------------
// 1. Unified Grid Geometry & Shared Physical Rounding (§5.1 / V-01 / AC-01)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GridInsets {
    pub bar_top: f32,
    pub bar_bottom: f32,
    pub bar_left: f32,
    pub bar_right: f32,
    pub island_top: f32,
    pub safe_top: f32,
    pub safe_bottom: f32,
    pub safe_left: f32,
    pub safe_right: f32,
    pub margin: f32,
}

impl Default for GridInsets {
    fn default() -> Self {
        Self {
            bar_top: 0.0,
            bar_bottom: 56.0,
            bar_left: 0.0,
            bar_right: 0.0,
            island_top: 0.0,
            safe_top: 0.0,
            safe_bottom: 0.0,
            safe_left: 0.0,
            safe_right: 0.0,
            margin: 12.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LogicalRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl LogicalRect {
    pub fn contains(self, x: f32, y: f32) -> bool {
        self.w > 0.0
            && self.h > 0.0
            && x >= self.x
            && x < self.x + self.w
            && y >= self.y
            && y < self.y + self.h
    }
}

/// Physical pixel rectangle derived from shared boundary rounding so adjacent
/// cells and spans share the exact integer boundary across 100%..200% DPI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PhysicalRect {
    pub fn width(self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    pub fn contains(self, px: i32, py: i32) -> bool {
        px >= self.left && px < self.right && py >= self.top && py < self.bottom
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GridMetrics {
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub usable_x: f32,
    pub usable_y: f32,
    pub usable_w: f32,
    pub usable_h: f32,
    pub cols: usize,
    pub rows: usize,
    pub origin_x: f32,
    pub origin_y: f32,
    pub grid_w: f32,
    pub grid_h: f32,
}

impl GridMetrics {
    /// Compute centered whole-cell grid after deducting bar, island, safe area,
    /// and outer margins. Formula: `cols = floor((W + 8) / 88)`,
    /// `rows = floor((H + 8) / 80)`, clamped at `>= 0`.
    pub fn compute(viewport_w: f32, viewport_h: f32, insets: GridInsets) -> Self {
        let left = insets.bar_left + insets.safe_left + insets.margin;
        let right = insets.bar_right + insets.safe_right + insets.margin;
        let top = insets.bar_top + insets.island_top + insets.safe_top + insets.margin;
        let bottom = insets.bar_bottom + insets.safe_bottom + insets.margin;
        let usable_w = (viewport_w - left - right).max(0.0);
        let usable_h = (viewport_h - top - bottom).max(0.0);
        let cols = if usable_w < CELL_W {
            0
        } else {
            ((usable_w + CELL_GAP) / STEP_X).floor().max(0.0) as usize
        };
        let rows = if usable_h < CELL_H {
            0
        } else {
            ((usable_h + CELL_GAP) / STEP_Y).floor().max(0.0) as usize
        };
        let grid_w = if cols == 0 {
            0.0
        } else {
            cols as f32 * STEP_X - CELL_GAP
        };
        let grid_h = if rows == 0 {
            0.0
        } else {
            rows as f32 * STEP_Y - CELL_GAP
        };
        let origin_x = left + ((usable_w - grid_w) * 0.5).max(0.0);
        let origin_y = top + ((usable_h - grid_h) * 0.5).max(0.0);
        Self {
            viewport_w,
            viewport_h,
            usable_x: left,
            usable_y: top,
            usable_w,
            usable_h,
            cols,
            rows,
            origin_x,
            origin_y,
            grid_w,
            grid_h,
        }
    }

    /// Logical content rectangle for zero-based `(col, row)` with span `(w, h)`:
    /// width = `88*w - 8`, height = `80*h - 8`.
    pub fn cell_rect(&self, col: usize, row: usize, w: usize, h: usize) -> LogicalRect {
        if w == 0 || h == 0 {
            return LogicalRect {
                x: self.origin_x,
                y: self.origin_y,
                w: 0.0,
                h: 0.0,
            };
        }
        LogicalRect {
            x: self.origin_x + col as f32 * STEP_X,
            y: self.origin_y + row as f32 * STEP_Y,
            w: w as f32 * STEP_X - CELL_GAP,
            h: h as f32 * STEP_Y - CELL_GAP,
        }
    }

    /// Physical pixel rectangle with shared single-pass boundary rounding.
    /// Adjacent cells `(c, r)` and `(c+1, r)` use the exact same edge grid
    /// coordinates multiplied by `scale` and rounded once.
    pub fn physical_rect(
        &self,
        col: usize,
        row: usize,
        w: usize,
        h: usize,
        scale: f32,
    ) -> PhysicalRect {
        let lr = self.cell_rect(col, row, w, h);
        let s = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        PhysicalRect {
            left: (lr.x * s).round() as i32,
            top: (lr.y * s).round() as i32,
            right: ((lr.x + lr.w) * s).round() as i32,
            bottom: ((lr.y + lr.h) * s).round() as i32,
        }
    }

    /// Map a logical viewport coordinate `(lx, ly)` to the grid cell `(col, row)`
    /// if inside the active cell content (not inside the 8px inter-cell gap).
    pub fn hit_cell_logical(&self, lx: f32, ly: f32) -> Option<(usize, usize)> {
        if self.cols == 0 || self.rows == 0 {
            return None;
        }
        let dx = lx - self.origin_x;
        let dy = ly - self.origin_y;
        if dx < 0.0 || dy < 0.0 || dx >= self.grid_w || dy >= self.grid_h {
            return None;
        }
        let col = (dx / STEP_X).floor() as usize;
        let row = (dy / STEP_Y).floor() as usize;
        if col >= self.cols || row >= self.rows {
            return None;
        }
        let in_x = dx - col as f32 * STEP_X;
        let in_y = dy - row as f32 * STEP_Y;
        if in_x < CELL_W && in_y < CELL_H {
            Some((col, row))
        } else {
            None
        }
    }

    /// Snap any logical cursor coordinate to the nearest valid cell anchor for a
    /// dragged span `(w, h)` inside the current grid.
    pub fn snap_anchor_logical(&self, lx: f32, ly: f32, w: usize, h: usize) -> Option<(usize, usize)> {
        if w == 0 || h == 0 || self.cols < w || self.rows < h {
            return None;
        }
        let max_c = self.cols - w;
        let max_r = self.rows - h;
        let c = (((lx - self.origin_x) / STEP_X).floor() as isize).clamp(0, max_c as isize) as usize;
        let r = (((ly - self.origin_y) / STEP_Y).floor() as isize).clamp(0, max_r as isize) as usize;
        Some((c, r))
    }

    /// Hit-test a physical pixel coordinate `(px, py)` at `scale` against a
    /// slice of placed items using the exact same `physical_rect` used by
    /// rendering and accessibility.
    pub fn hit_item_physical<'a>(
        &self,
        px: i32,
        py: i32,
        scale: f32,
        placements: &'a [AdaptedPlacement],
    ) -> Option<&'a AdaptedPlacement> {
        placements.iter().find(|p| {
            self.physical_rect(p.col, p.row, p.w, p.h, scale)
                .contains(px, py)
        })
    }
}

/// True iff pointer displacement meets or exceeds the 6 logical px pickup gate.
pub fn drag_exceeds_threshold(start_x: f32, start_y: f32, cur_x: f32, cur_y: f32) -> bool {
    let dx = cur_x - start_x;
    let dy = cur_y - start_y;
    (dx * dx + dy * dy).sqrt() >= DRAG_THRESHOLD_LPX
}

/// Canonical wallpaper layout key (PLAN-118 §5.4 / showdesk-wallpaper SD-04):
/// slashes normalized to `/`, ASCII-lowercased, FNV-1a 64-bit -> `wp/<16hex>`.
/// Empty, `#hex` solid colors, and `builtin:*` return `"default"`.
pub fn wallpaper_key_for(wallpaper: &str) -> String {
    let trimmed = wallpaper.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("builtin:") {
        return "default".to_string();
    }
    let norm: String = trimmed
        .chars()
        .map(|c| if c == '\\' { '/' } else { c.to_ascii_lowercase() })
        .collect();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in norm.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("wp/{hash:016x}")
}

/// Legacy storage key for per-wallpaper CSV positions.
pub fn legacy_positions_storage_key(wallpaper: &str) -> Option<String> {
    let key = wallpaper_key_for(wallpaper);
    if key == "default" {
        None
    } else {
        Some(format!("shell.desktop.positions.{key}"))
    }
}

// ---------------------------------------------------------------------------
// 2. Object Catalog, Showcases & Layout Keys (§5.3, §5.4)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectKind {
    Shortcut,
    AppShowcase,
    FolderShowcase,
    Widget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShowcaseSort {
    Manual,
    Name,
    Recent,
}

impl Default for ShowcaseSort {
    fn default() -> Self {
        Self::Manual
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpanBounds {
    pub min_w: usize,
    pub min_h: usize,
    pub pref_w: usize,
    pub pref_h: usize,
    pub max_w: usize,
    pub max_h: usize,
}

impl Default for SpanBounds {
    fn default() -> Self {
        Self::shortcut()
    }
}

impl SpanBounds {
    pub fn shortcut() -> Self {
        Self {
            min_w: 1,
            min_h: 1,
            pref_w: 1,
            pref_h: 1,
            max_w: 1,
            max_h: 1,
        }
    }

    pub fn app_showcase() -> Self {
        Self {
            min_w: 2,
            min_h: 2,
            pref_w: 4,
            pref_h: 4,
            max_w: 8,
            max_h: 4,
        }
    }

    pub fn folder_showcase() -> Self {
        Self {
            min_w: 4,
            min_h: 2,
            pref_w: 4,
            pref_h: 2,
            max_w: 8,
            max_h: 4,
        }
    }

    pub fn widget_for_span(pref_w: usize) -> Self {
        let pw = pref_w.clamp(2, 4);
        Self {
            min_w: 2,
            min_h: 2,
            pref_w: pw,
            pref_h: 2,
            max_w: 4,
            max_h: 4,
        }
    }

    pub fn allows(&self, w: usize, h: usize) -> bool {
        w >= self.min_w && w <= self.max_w && h >= self.min_h && h <= self.max_h
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ObjectConfig {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Member app IDs for `AppShowcase`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    #[serde(default)]
    pub sort: ShowcaseSort,
    /// Widget tab (`"main"` | `"system"`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tab: String,
    /// True when the backing app is uninstalled -> repairable placeholder.
    #[serde(default)]
    pub missing_app: bool,
    /// Explicit declared span bounds.
    #[serde(default = "SpanBounds::shortcut")]
    pub bounds: SpanBounds,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopObject {
    pub id: String,
    pub kind: ObjectKind,
    /// Registry app ID for `Shortcut`/`Widget`, `"showcase"` for `AppShowcase`,
    /// or opaque `grant_id` for `FolderShowcase`.
    pub source_ref: String,
    pub instance_id: String,
    #[serde(default)]
    pub config: ObjectConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grant_ref: Option<String>,
    /// True only when explicitly pinned to all workspaces.
    #[serde(default)]
    pub all_workspaces: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LayoutKey {
    pub user: String,
    pub workspace_id: usize,
    pub output_profile: String,
    pub wallpaper_key: String,
}

impl LayoutKey {
    pub fn new(
        user: impl Into<String>,
        workspace_id: usize,
        output_profile: impl Into<String>,
        wallpaper: &str,
    ) -> Self {
        Self {
            user: user.into(),
            workspace_id: workspace_id.max(1),
            output_profile: output_profile.into(),
            wallpaper_key: wallpaper_key_for(wallpaper),
        }
    }

    pub fn encode(&self) -> String {
        format!(
            "{}|ws:{}|out:{}|{}",
            self.user, self.workspace_id, self.output_profile, self.wallpaper_key
        )
    }

    pub fn decode(encoded: &str) -> Option<Self> {
        let mut parts = encoded.splitn(4, '|');
        let user = parts.next()?.to_string();
        let ws_raw = parts.next()?.strip_prefix("ws:")?;
        let workspace_id = ws_raw.parse::<usize>().ok()?;
        let output_profile = parts.next()?.strip_prefix("out:")?.to_string();
        let wallpaper_key = parts.next()?.to_string();
        Some(Self {
            user,
            workspace_id,
            output_profile,
            wallpaper_key,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub object_id: String,
    pub col: usize,
    pub row: usize,
    pub w: usize,
    pub h: usize,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub collapsed: bool,
}

impl Placement {
    pub fn cells(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::with_capacity(self.w * self.h);
        for dr in 0..self.h {
            for dc in 0..self.w {
                out.push((self.col + dc, self.row + dr));
            }
        }
        out
    }

    pub fn overlaps(&self, col: usize, row: usize, w: usize, h: usize) -> bool {
        self.col < col + w && col < self.col + self.w && self.row < row + h && row < self.row + self.h
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LayoutSheet {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherited_from: Option<String>,
    #[serde(default)]
    pub placements: Vec<Placement>,
}

impl LayoutSheet {
    pub fn find(&self, object_id: &str) -> Option<&Placement> {
        self.placements.iter().find(|p| p.object_id == object_id)
    }

    pub fn find_mut(&mut self, object_id: &str) -> Option<&mut Placement> {
        self.placements.iter_mut().find(|p| p.object_id == object_id)
    }

    pub fn collisions(
        &self,
        col: usize,
        row: usize,
        w: usize,
        h: usize,
        ignore: &BTreeSet<String>,
    ) -> Vec<String> {
        self.placements
            .iter()
            .filter(|p| !ignore.contains(&p.object_id) && p.overlaps(col, row, w, h))
            .map(|p| p.object_id.clone())
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WallpaperSlots {
    #[serde(default)]
    pub dark: String,
    #[serde(default)]
    pub light: String,
    #[serde(default)]
    pub active: String,
    #[serde(default)]
    pub dark_theme: bool,
}

impl Default for WallpaperSlots {
    fn default() -> Self {
        Self {
            dark: String::new(),
            light: String::new(),
            active: String::new(),
            dark_theme: true,
        }
    }
}

impl WallpaperSlots {
    /// Active wallpaper path follows `dark`/`light` slot, preserving single-value
    /// seed when the themed slot is empty.
    pub fn effective_active(&self) -> &str {
        let slot = if self.dark_theme {
            self.dark.trim()
        } else {
            self.light.trim()
        };
        if !slot.is_empty() {
            slot
        } else {
            self.active.trim()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopLayoutDoc {
    pub schema_version: u32,
    pub revision: u64,
    #[serde(default)]
    pub migrated_from_legacy: bool,
    #[serde(default)]
    pub migration_count: u32,
    #[serde(default)]
    pub keep_legacy_order_used: bool,
    #[serde(default)]
    pub single_click_open: bool,
    #[serde(default)]
    pub wallpaper_slots: WallpaperSlots,
    /// Kept strictly separate from desktop objects (`shell.dock.pinned`).
    #[serde(default)]
    pub dock_pinned: Vec<String>,
    /// Legacy `shell.desktop.hidden` preserved for restore-defaults.
    #[serde(default)]
    pub hidden_ids: Vec<String>,
    #[serde(default)]
    pub objects: BTreeMap<String, DesktopObject>,
    #[serde(default)]
    pub sheets: BTreeMap<String, LayoutSheet>,
    /// Host-owned read-only folder grants referenced by `FolderShowcase` objects.
    #[serde(default)]
    pub folder_grants: BTreeMap<String, FolderGrant>,
}

impl Default for DesktopLayoutDoc {
    fn default() -> Self {
        Self {
            schema_version: LAYOUT_SCHEMA_VERSION,
            revision: 0,
            migrated_from_legacy: false,
            migration_count: 0,
            keep_legacy_order_used: false,
            single_click_open: false,
            wallpaper_slots: WallpaperSlots::default(),
            dock_pinned: Vec::new(),
            hidden_ids: Vec::new(),
            objects: BTreeMap::new(),
            sheets: BTreeMap::new(),
            folder_grants: BTreeMap::new(),
        }
    }
}

impl DesktopLayoutDoc {
    /// Ensure a `LayoutSheet` exists for `key`. On first entry to a new
    /// workspace or new wallpaper, inherits once from `fallback_key` (or copies
    /// only `all_workspaces` objects if no fallback); subsequent visits never
    /// re-inherit and edits stay independent.
    pub fn ensure_sheet(&mut self, key: &LayoutKey, fallback_key: Option<&LayoutKey>) -> &mut LayoutSheet {
        let encoded = key.encode();
        if !self.sheets.contains_key(&encoded) {
            let (inherited_from, placements) = if let Some(fb) = fallback_key {
                let fb_enc = fb.encode();
                if let Some(src) = self.sheets.get(&fb_enc) {
                    (Some(fb_enc), src.placements.clone())
                } else {
                    (None, Vec::new())
                }
            } else {
                // Collect any all_workspaces objects from existing sheets.
                let mut shared = Vec::new();
                let mut seen = BTreeSet::new();
                for sheet in self.sheets.values() {
                    for p in &sheet.placements {
                        if seen.insert(p.object_id.clone())
                            && self
                                .objects
                                .get(&p.object_id)
                                .is_some_and(|o| o.all_workspaces)
                        {
                            shared.push(p.clone());
                        }
                    }
                }
                (None, shared)
            };
            self.sheets.insert(
                encoded.clone(),
                LayoutSheet {
                    key: encoded.clone(),
                    inherited_from,
                    placements,
                },
            );
        }
        self.sheets.get_mut(&encoded).unwrap()
    }

    /// Remove a reference from the given sheet (and from `objects` if no other
    /// sheet references it). Never touches disk files or uninstalls apps.
    pub fn remove_object_from_sheet(&mut self, sheet_key: &str, object_id: &str) -> bool {
        let Some(sheet) = self.sheets.get_mut(sheet_key) else {
            return false;
        };
        let before = sheet.placements.len();
        sheet.placements.retain(|p| p.object_id != object_id);
        if sheet.placements.len() == before {
            return false;
        }
        let still_used = self
            .sheets
            .values()
            .any(|s| s.placements.iter().any(|p| p.object_id == object_id));
        if !still_used {
            self.objects.remove(object_id);
        }
        true
    }
}

/// First-install suggested layout (Design 13 §3, PLAN-118 §5.1).
/// Skippable and allows an empty desktop; Tea House reserves right calligraphy
/// columns (`cols - 2 .. cols`), keeping center open.
pub fn build_first_install_sheet(
    key: &LayoutKey,
    cols: usize,
    rows: usize,
    tea_house_preset: bool,
    allow_empty: bool,
) -> (BTreeMap<String, DesktopObject>, LayoutSheet) {
    let mut objects = BTreeMap::new();
    let mut placements = Vec::new();
    if allow_empty || cols < 4 || rows < 4 {
        return (
            objects,
            LayoutSheet {
                key: key.encode(),
                inherited_from: None,
                placements,
            },
        );
    }
    // Left side: clock widget (3x2) + common shortcuts below.
    objects.insert(
        "widget:012-clock".to_string(),
        DesktopObject {
            id: "widget:012-clock".to_string(),
            kind: ObjectKind::Widget,
            source_ref: "012-clock".to_string(),
            instance_id: "inst-clock-1".to_string(),
            config: ObjectConfig {
                title: "Clock".to_string(),
                tab: "main".to_string(),
                bounds: SpanBounds::widget_for_span(3),
                ..Default::default()
            },
            grant_ref: None,
            all_workspaces: false,
        },
    );
    placements.push(Placement {
        object_id: "widget:012-clock".to_string(),
        col: 0,
        row: 0,
        w: 3,
        h: 2,
        locked: false,
        collapsed: false,
    });
    for (idx, app_id) in ["015-notes", "011-calculator"].iter().enumerate() {
        let oid = format!("shortcut:{app_id}");
        objects.insert(
            oid.clone(),
            DesktopObject {
                id: oid.clone(),
                kind: ObjectKind::Shortcut,
                source_ref: (*app_id).to_string(),
                instance_id: format!("inst-{app_id}-1"),
                config: ObjectConfig {
                    title: (*app_id).to_string(),
                    bounds: SpanBounds::shortcut(),
                    ..Default::default()
                },
                grant_ref: None,
                all_workspaces: false,
            },
        );
        placements.push(Placement {
            object_id: oid,
            col: idx,
            row: 2,
            w: 1,
            h: 1,
            locked: false,
            collapsed: false,
        });
    }
    // Right side: todo widget (2x2); Tea House insets inward by 2 columns for calligraphy.
    let right_margin_cols = if tea_house_preset && cols >= 8 { 2 } else { 0 };
    if cols >= 6 + right_margin_cols {
        let col = cols - right_margin_cols - 2;
        objects.insert(
            "widget:013-todo".to_string(),
            DesktopObject {
                id: "widget:013-todo".to_string(),
                kind: ObjectKind::Widget,
                source_ref: "013-todo".to_string(),
                instance_id: "inst-todo-1".to_string(),
                config: ObjectConfig {
                    title: "Todo".to_string(),
                    tab: "main".to_string(),
                    bounds: SpanBounds::widget_for_span(2),
                    ..Default::default()
                },
                grant_ref: None,
                all_workspaces: false,
            },
        );
        placements.push(Placement {
            object_id: "widget:013-todo".to_string(),
            col,
            row: 0,
            w: 2,
            h: 2,
            locked: false,
            collapsed: false,
        });
    }
    (
        objects,
        LayoutSheet {
            key: key.encode(),
            inherited_from: None,
            placements,
        },
    )
}

// ---------------------------------------------------------------------------
// 3. Output / Resize Adaptation & Staging (§5.5 / V-01 / AC-01)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdaptedPlacement {
    pub object_id: String,
    pub col: usize,
    pub row: usize,
    pub w: usize,
    pub h: usize,
    pub orig_col: usize,
    pub orig_row: usize,
    pub relocated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagedEntry {
    pub object_id: String,
    pub orig_col: usize,
    pub orig_row: usize,
    pub w: usize,
    pub h: usize,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AdaptedGridView {
    pub cols: usize,
    pub rows: usize,
    pub visible: Vec<AdaptedPlacement>,
    pub staged: Vec<StagedEntry>,
}

/// Pure read-only adaptation of `sheet` to a target `(cols, rows)` grid.
/// Never mutates or overwrites the stored sheet!
/// Rule: try original `(col, row)` first -> nearest free cell by Manhattan
/// distance, breaking ties by row ascending then col ascending -> stage with
/// explicit reason (including `cols == 0 || rows == 0`).
pub fn adapt_sheet_for_grid(sheet: &LayoutSheet, cols: usize, rows: usize) -> AdaptedGridView {
    let mut visible: Vec<AdaptedPlacement> = Vec::new();
    let mut staged: Vec<StagedEntry> = Vec::new();
    let mut occupied: BTreeSet<(usize, usize)> = BTreeSet::new();

    let can_place = |occ: &BTreeSet<(usize, usize)>, c: usize, r: usize, w: usize, h: usize| -> bool {
        if w == 0 || h == 0 || c + w > cols || r + h > rows {
            return false;
        }
        for dr in 0..h {
            for dc in 0..w {
                if occ.contains(&(c + dc, r + dr)) {
                    return false;
                }
            }
        }
        true
    };
    let mark = |occ: &mut BTreeSet<(usize, usize)>, c: usize, r: usize, w: usize, h: usize| {
        for dr in 0..h {
            for dc in 0..w {
                occ.insert((c + dc, r + dr));
            }
        }
    };

    for p in &sheet.placements {
        if cols == 0 || rows == 0 {
            staged.push(StagedEntry {
                object_id: p.object_id.clone(),
                orig_col: p.col,
                orig_row: p.row,
                w: p.w,
                h: p.h,
                reason: "zero_available_cells".to_string(),
            });
            continue;
        }
        if can_place(&occupied, p.col, p.row, p.w, p.h) {
            mark(&mut occupied, p.col, p.row, p.w, p.h);
            visible.push(AdaptedPlacement {
                object_id: p.object_id.clone(),
                col: p.col,
                row: p.row,
                w: p.w,
                h: p.h,
                orig_col: p.col,
                orig_row: p.row,
                relocated: false,
            });
            continue;
        }
        let mut best: Option<(usize, usize, usize)> = None; // (dist, row, col)
        if p.w <= cols && p.h <= rows {
            for r in 0..=(rows - p.h) {
                for c in 0..=(cols - p.w) {
                    if !can_place(&occupied, c, r, p.w, p.h) {
                        continue;
                    }
                    let dist = c.abs_diff(p.col) + r.abs_diff(p.row);
                    let cand = (dist, r, c);
                    if best.is_none_or(|b| cand < b) {
                        best = Some(cand);
                    }
                }
            }
        }
        if let Some((_, nr, nc)) = best {
            mark(&mut occupied, nc, nr, p.w, p.h);
            visible.push(AdaptedPlacement {
                object_id: p.object_id.clone(),
                col: nc,
                row: nr,
                w: p.w,
                h: p.h,
                orig_col: p.col,
                orig_row: p.row,
                relocated: true,
            });
        } else {
            staged.push(StagedEntry {
                object_id: p.object_id.clone(),
                orig_col: p.col,
                orig_row: p.row,
                w: p.w,
                h: p.h,
                reason: if p.w > cols || p.h > rows {
                    "span_exceeds_grid".to_string()
                } else {
                    "insufficient_free_cells".to_string()
                },
            });
        }
    }

    AdaptedGridView {
        cols,
        rows,
        visible,
        staged,
    }
}

// ---------------------------------------------------------------------------
// 4. Transactional Edit Session (§5.2, §5.3 / V-02 / AC-02)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKey {
    Left,
    Right,
    Up,
    Down,
    ShiftLeft,
    ShiftRight,
    ShiftUp,
    ShiftDown,
    Enter,
    Delete,
    Undo,
    Redo,
    Escape,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DragGesture {
    pub ids: Vec<String>,
    pub start_x_tenths: i32,
    pub start_y_tenths: i32,
    pub picked_up: bool,
    pub preview_dc: isize,
    pub preview_dr: isize,
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DissolvePreview {
    pub showcase_id: String,
    pub placed: Vec<(String, usize, usize)>,
    pub staged: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    NotFound(String),
    Locked(String),
    OutOfBounds,
    SpanOutOfRange,
    Conflict(Vec<String>),
    UnequalSizeSwap,
    InvalidTargetKind,
    EmptySelection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EscapeResult {
    CancelledGesture,
    DiscardedSession,
}

#[derive(Debug, Clone)]
pub struct EditSession {
    pub sheet_key: String,
    pub cols: usize,
    pub rows: usize,
    original: DesktopLayoutDoc,
    pub draft: DesktopLayoutDoc,
    pub selected: BTreeSet<String>,
    pub gesture: Option<DragGesture>,
    undo_stack: Vec<DesktopLayoutDoc>,
    redo_stack: Vec<DesktopLayoutDoc>,
    pub business_clicks_suppressed: u64,
    pub editing_object: Option<String>,
}

impl EditSession {
    pub fn start(doc: &DesktopLayoutDoc, sheet_key: String, cols: usize, rows: usize) -> Self {
        Self::start_with_draft(doc, doc.clone(), sheet_key, cols, rows)
    }

    pub fn start_with_draft(
        original: &DesktopLayoutDoc,
        draft: DesktopLayoutDoc,
        sheet_key: String,
        cols: usize,
        rows: usize,
    ) -> Self {
        Self {
            sheet_key,
            cols,
            rows,
            original: original.clone(),
            draft,
            selected: BTreeSet::new(),
            gesture: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            business_clicks_suppressed: 0,
            editing_object: None,
        }
    }

    /// Business clicks are strictly frozen while in edit mode (AC-02).
    pub fn attempt_business_activate(&mut self, _object_id: &str) -> bool {
        self.business_clicks_suppressed += 1;
        false
    }

    pub fn is_dirty(&self) -> bool {
        self.draft != self.original
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.draft.clone());
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.draft.clone());
            self.draft = prev;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.draft.clone());
            self.draft = next;
            true
        } else {
            false
        }
    }

    pub fn select_single(&mut self, id: &str) {
        self.selected.clear();
        self.selected.insert(id.to_string());
    }

    pub fn toggle_select(&mut self, id: &str) {
        if !self.selected.remove(id) {
            self.selected.insert(id.to_string());
        }
    }

    pub fn set_locked(&mut self, id: &str, locked: bool) -> Result<(), EditError> {
        let Some(sheet) = self.draft.sheets.get(&self.sheet_key) else {
            return Err(EditError::NotFound(id.to_string()));
        };
        if sheet.find(id).is_none() {
            return Err(EditError::NotFound(id.to_string()));
        }
        self.push_undo();
        if let Some(p) = self
            .draft
            .sheets
            .get_mut(&self.sheet_key)
            .and_then(|s| s.find_mut(id))
        {
            p.locked = locked;
        }
        Ok(())
    }

    pub fn begin_drag(&mut self, ids: Vec<String>, start_x: f32, start_y: f32) -> Result<(), EditError> {
        if ids.is_empty() {
            return Err(EditError::EmptySelection);
        }
        let Some(sheet) = self.draft.sheets.get(&self.sheet_key) else {
            return Err(EditError::NotFound(ids[0].clone()));
        };
        for id in &ids {
            let p = sheet
                .find(id)
                .ok_or_else(|| EditError::NotFound(id.clone()))?;
            if p.locked {
                return Err(EditError::Locked(id.clone()));
            }
        }
        self.gesture = Some(DragGesture {
            ids,
            start_x_tenths: (start_x * 10.0).round() as i32,
            start_y_tenths: (start_y * 10.0).round() as i32,
            picked_up: false,
            preview_dc: 0,
            preview_dr: 0,
            conflicts: Vec::new(),
        });
        Ok(())
    }

    /// Update pointer position during drag. Returns `true` iff the 6px threshold
    /// has been crossed and a drag ghost is active.
    pub fn update_drag(&mut self, cur_x: f32, cur_y: f32, dc: isize, dr: isize) -> bool {
        let ids = {
            let Some(g) = self.gesture.as_mut() else {
                return false;
            };
            if !g.picked_up {
                let sx = g.start_x_tenths as f32 / 10.0;
                let sy = g.start_y_tenths as f32 / 10.0;
                if !drag_exceeds_threshold(sx, sy, cur_x, cur_y) {
                    return false;
                }
                g.picked_up = true;
            }
            g.preview_dc = dc;
            g.preview_dr = dr;
            g.ids.clone()
        };
        let conflicts = self
            .validate_group_move(&ids, dc, dr)
            .err()
            .map(|e| match e {
                EditError::Conflict(c) => c,
                _ => Vec::new(),
            })
            .unwrap_or_default();
        if let Some(g) = self.gesture.as_mut() {
            g.conflicts = conflicts;
        }
        true
    }

    /// Complete the active drag gesture. Below-threshold releases are no-ops.
    pub fn end_drag(&mut self) -> Result<bool, EditError> {
        let Some(g) = self.gesture.take() else {
            return Ok(false);
        };
        if !g.picked_up || (g.preview_dc == 0 && g.preview_dr == 0) {
            return Ok(false);
        }
        self.move_items(&g.ids, g.preview_dc, g.preview_dr)?;
        Ok(true)
    }

    pub fn cancel_gesture(&mut self) -> bool {
        self.gesture.take().is_some()
    }

    pub fn on_focus_loss(&mut self) {
        self.gesture = None;
    }

    fn validate_group_move(
        &self,
        ids: &[String],
        dc: isize,
        dr: isize,
    ) -> Result<Vec<(String, usize, usize)>, EditError> {
        if ids.is_empty() {
            return Err(EditError::EmptySelection);
        }
        let sheet = self
            .draft
            .sheets
            .get(&self.sheet_key)
            .ok_or_else(|| EditError::NotFound(ids[0].clone()))?;
        let moving: BTreeSet<String> = ids.iter().cloned().collect();
        let mut targets = Vec::with_capacity(ids.len());
        let mut all_conflicts = BTreeSet::new();
        for id in ids {
            let p = sheet
                .find(id)
                .ok_or_else(|| EditError::NotFound(id.clone()))?;
            if p.locked {
                return Err(EditError::Locked(id.clone()));
            }
            let nc = p.col as isize + dc;
            let nr = p.row as isize + dr;
            if nc < 0
                || nr < 0
                || (nc as usize) + p.w > self.cols
                || (nr as usize) + p.h > self.rows
            {
                return Err(EditError::OutOfBounds);
            }
            for c in sheet.collisions(nc as usize, nr as usize, p.w, p.h, &moving) {
                all_conflicts.insert(c);
            }
            targets.push((id.clone(), nc as usize, nr as usize));
        }
        if !all_conflicts.is_empty() {
            return Err(EditError::Conflict(all_conflicts.into_iter().collect()));
        }
        Ok(targets)
    }

    /// Atomic all-or-nothing move for single or multi-selection.
    pub fn move_items(&mut self, ids: &[String], dc: isize, dr: isize) -> Result<(), EditError> {
        let targets = self.validate_group_move(ids, dc, dr)?;
        self.push_undo();
        let sheet = self.draft.sheets.get_mut(&self.sheet_key).unwrap();
        for (id, nc, nr) in targets {
            if let Some(p) = sheet.find_mut(&id) {
                p.col = nc;
                p.row = nr;
            }
        }
        Ok(())
    }

    /// Explicit equal-dimension swap between two unlocked objects.
    pub fn swap_equal_size(&mut self, id_a: &str, id_b: &str) -> Result<(), EditError> {
        let sheet = self
            .draft
            .sheets
            .get(&self.sheet_key)
            .ok_or_else(|| EditError::NotFound(id_a.to_string()))?;
        let a = sheet
            .find(id_a)
            .ok_or_else(|| EditError::NotFound(id_a.to_string()))?
            .clone();
        let b = sheet
            .find(id_b)
            .ok_or_else(|| EditError::NotFound(id_b.to_string()))?
            .clone();
        if a.locked {
            return Err(EditError::Locked(a.object_id));
        }
        if b.locked {
            return Err(EditError::Locked(b.object_id));
        }
        if a.w != b.w || a.h != b.h {
            return Err(EditError::UnequalSizeSwap);
        }
        self.push_undo();
        let sheet = self.draft.sheets.get_mut(&self.sheet_key).unwrap();
        if let Some(pa) = sheet.find_mut(id_a) {
            pa.col = b.col;
            pa.row = b.row;
        }
        if let Some(pb) = sheet.find_mut(id_b) {
            pb.col = a.col;
            pb.row = a.row;
        }
        Ok(())
    }

    /// Resize an unlocked object respecting its `SpanBounds`, grid bounds, and
    /// zero collisions.
    pub fn resize_item(&mut self, id: &str, new_w: usize, new_h: usize) -> Result<(), EditError> {
        let obj = self
            .draft
            .objects
            .get(id)
            .ok_or_else(|| EditError::NotFound(id.to_string()))?;
        if !obj.config.bounds.allows(new_w, new_h) {
            return Err(EditError::SpanOutOfRange);
        }
        let sheet = self
            .draft
            .sheets
            .get(&self.sheet_key)
            .ok_or_else(|| EditError::NotFound(id.to_string()))?;
        let p = sheet
            .find(id)
            .ok_or_else(|| EditError::NotFound(id.to_string()))?
            .clone();
        if p.locked {
            return Err(EditError::Locked(id.to_string()));
        }
        if p.col + new_w > self.cols || p.row + new_h > self.rows {
            return Err(EditError::OutOfBounds);
        }
        let ignore = BTreeSet::from([id.to_string()]);
        let conflicts = sheet.collisions(p.col, p.row, new_w, new_h, &ignore);
        if !conflicts.is_empty() {
            return Err(EditError::Conflict(conflicts));
        }
        self.push_undo();
        if let Some(pm) = self
            .draft
            .sheets
            .get_mut(&self.sheet_key)
            .and_then(|s| s.find_mut(id))
        {
            pm.w = new_w;
            pm.h = new_h;
        }
        Ok(())
    }

    /// Create an App Showcase at `(col, row, w, h)` (e.g. via marquee selection).
    pub fn create_app_showcase(
        &mut self,
        id: String,
        title: String,
        col: usize,
        row: usize,
        w: usize,
        h: usize,
        members: Vec<String>,
    ) -> Result<(), EditError> {
        let bounds = SpanBounds::app_showcase();
        if !bounds.allows(w, h) {
            return Err(EditError::SpanOutOfRange);
        }
        if col + w > self.cols || row + h > self.rows {
            return Err(EditError::OutOfBounds);
        }
        let sheet = self
            .draft
            .sheets
            .get(&self.sheet_key)
            .ok_or_else(|| EditError::NotFound(self.sheet_key.clone()))?;
        let conflicts = sheet.collisions(col, row, w, h, &BTreeSet::new());
        if !conflicts.is_empty() {
            return Err(EditError::Conflict(conflicts));
        }
        self.push_undo();
        self.draft.objects.insert(
            id.clone(),
            DesktopObject {
                id: id.clone(),
                kind: ObjectKind::AppShowcase,
                source_ref: "app_showcase".to_string(),
                instance_id: format!("inst-{id}"),
                config: ObjectConfig {
                    title,
                    members,
                    sort: ShowcaseSort::Manual,
                    bounds,
                    ..Default::default()
                },
                grant_ref: None,
                all_workspaces: false,
            },
        );
        self.draft
            .sheets
            .get_mut(&self.sheet_key)
            .unwrap()
            .placements
            .push(Placement {
                object_id: id,
                col,
                row,
                w,
                h,
                locked: false,
                collapsed: false,
            });
        Ok(())
    }

    /// Explicitly move or copy a shortcut into an `AppShowcase`.
    pub fn drop_into_showcase(
        &mut self,
        shortcut_id: &str,
        showcase_id: &str,
        copy: bool,
    ) -> Result<(), EditError> {
        let sc = self
            .draft
            .objects
            .get(shortcut_id)
            .ok_or_else(|| EditError::NotFound(shortcut_id.to_string()))?
            .clone();
        if sc.kind != ObjectKind::Shortcut {
            return Err(EditError::InvalidTargetKind);
        }
        let target = self
            .draft
            .objects
            .get(showcase_id)
            .ok_or_else(|| EditError::NotFound(showcase_id.to_string()))?;
        if target.kind != ObjectKind::AppShowcase {
            return Err(EditError::InvalidTargetKind);
        }
        if !copy {
            if let Some(p) = self
                .draft
                .sheets
                .get(&self.sheet_key)
                .and_then(|s| s.find(shortcut_id))
            {
                if p.locked {
                    return Err(EditError::Locked(shortcut_id.to_string()));
                }
            }
        }
        self.push_undo();
        if let Some(sh) = self.draft.objects.get_mut(showcase_id) {
            if !sh.config.members.contains(&sc.source_ref) {
                sh.config.members.push(sc.source_ref.clone());
            }
        }
        if !copy {
            self.draft
                .remove_object_from_sheet(&self.sheet_key, shortcut_id);
        }
        Ok(())
    }

    /// Preview dissolving an `AppShowcase` back into individual 1×1 shortcuts
    /// without mutating state. Excess items route to staging cleanly.
    pub fn preview_dissolve(&self, showcase_id: &str) -> Result<DissolvePreview, EditError> {
        let obj = self
            .draft
            .objects
            .get(showcase_id)
            .ok_or_else(|| EditError::NotFound(showcase_id.to_string()))?;
        if obj.kind != ObjectKind::AppShowcase {
            return Err(EditError::InvalidTargetKind);
        }
        let sheet = self
            .draft
            .sheets
            .get(&self.sheet_key)
            .ok_or_else(|| EditError::NotFound(self.sheet_key.clone()))?;
        let p = sheet
            .find(showcase_id)
            .ok_or_else(|| EditError::NotFound(showcase_id.to_string()))?;
        if p.locked {
            return Err(EditError::Locked(showcase_id.to_string()));
        }
        let mut occupied: BTreeSet<(usize, usize)> = BTreeSet::new();
        for other in &sheet.placements {
            if other.object_id != showcase_id {
                for cell in other.cells() {
                    occupied.insert(cell);
                }
            }
        }
        let mut placed = Vec::new();
        let mut staged = Vec::new();
        // Prefer cells inside the former showcase footprint first, then nearest free cells.
        let mut candidates: Vec<(usize, usize)> = Vec::new();
        for r in p.row..(p.row + p.h).min(self.rows) {
            for c in p.col..(p.col + p.w).min(self.cols) {
                candidates.push((c, r));
            }
        }
        let mut extra: Vec<(usize, usize, usize)> = Vec::new();
        for r in 0..self.rows {
            for c in 0..self.cols {
                if c >= p.col && c < p.col + p.w && r >= p.row && r < p.row + p.h {
                    continue;
                }
                let dist = c.abs_diff(p.col) + r.abs_diff(p.row);
                extra.push((dist, r, c));
            }
        }
        extra.sort();
        for (_, r, c) in extra {
            candidates.push((c, r));
        }

        for app_id in &obj.config.members {
            if let Some(&(c, r)) = candidates.iter().find(|cell| !occupied.contains(*cell)) {
                occupied.insert((c, r));
                placed.push((app_id.clone(), c, r));
            } else {
                staged.push(app_id.clone());
            }
        }
        Ok(DissolvePreview {
            showcase_id: showcase_id.to_string(),
            placed,
            staged,
        })
    }

    pub fn commit_dissolve(&mut self, showcase_id: &str) -> Result<DissolvePreview, EditError> {
        let preview = self.preview_dissolve(showcase_id)?;
        self.push_undo();
        self.draft
            .remove_object_from_sheet(&self.sheet_key, showcase_id);
        for (app_id, c, r) in &preview.placed {
            let mut oid = format!("shortcut:{app_id}");
            let mut suffix = 2usize;
            while self.draft.objects.contains_key(&oid) {
                oid = format!("shortcut:{app_id}#{suffix}");
                suffix += 1;
            }
            self.draft.objects.insert(
                oid.clone(),
                DesktopObject {
                    id: oid.clone(),
                    kind: ObjectKind::Shortcut,
                    source_ref: app_id.clone(),
                    instance_id: format!("inst-{oid}"),
                    config: ObjectConfig {
                        title: app_id.clone(),
                        bounds: SpanBounds::shortcut(),
                        ..Default::default()
                    },
                    grant_ref: None,
                    all_workspaces: false,
                },
            );
            self.draft
                .sheets
                .get_mut(&self.sheet_key)
                .unwrap()
                .placements
                .push(Placement {
                    object_id: oid,
                    col: *c,
                    row: *r,
                    w: 1,
                    h: 1,
                    locked: false,
                    collapsed: false,
                });
        }
        // AC-03: Never drop members that did not fit on the current viewport;
        // materialize them as Shortcut objects at deterministic overflow slots
        // so `adapt_sheet_for_grid` preserves them in `staged` and restores
        // them cleanly once grid space is available.
        let overflow_base_col = self.cols.max(1);
        for (idx, app_id) in preview.staged.iter().enumerate() {
            let mut oid = format!("shortcut:{app_id}");
            let mut suffix = 2usize;
            while self.draft.objects.contains_key(&oid) {
                oid = format!("shortcut:{app_id}#{suffix}");
                suffix += 1;
            }
            self.draft.objects.insert(
                oid.clone(),
                DesktopObject {
                    id: oid.clone(),
                    kind: ObjectKind::Shortcut,
                    source_ref: app_id.clone(),
                    instance_id: format!("inst-{oid}"),
                    config: ObjectConfig {
                        title: app_id.clone(),
                        bounds: SpanBounds::shortcut(),
                        ..Default::default()
                    },
                    grant_ref: None,
                    all_workspaces: false,
                },
            );
            self.draft
                .sheets
                .get_mut(&self.sheet_key)
                .unwrap()
                .placements
                .push(Placement {
                    object_id: oid,
                    col: overflow_base_col + idx,
                    row: 0,
                    w: 1,
                    h: 1,
                    locked: false,
                    collapsed: false,
                });
        }
        Ok(preview)
    }

    pub fn remove_selected(&mut self) -> Result<Vec<String>, EditError> {
        if self.selected.is_empty() {
            return Err(EditError::EmptySelection);
        }
        let ids: Vec<String> = self.selected.iter().cloned().collect();
        let sheet = self
            .draft
            .sheets
            .get(&self.sheet_key)
            .ok_or_else(|| EditError::NotFound(self.sheet_key.clone()))?;
        for id in &ids {
            if let Some(p) = sheet.find(id) {
                if p.locked {
                    return Err(EditError::Locked(id.clone()));
                }
            }
        }
        self.push_undo();
        let mut removed = Vec::new();
        for id in ids {
            if self.draft.remove_object_from_sheet(&self.sheet_key, &id) {
                self.selected.remove(&id);
                removed.push(id);
            }
        }
        Ok(removed)
    }

    /// Keyboard editing parity (PLAN-118 §5.2 / V-02): Arrow move, Shift+Arrow
    /// resize, Enter edit, Delete remove, Ctrl+Z undo, Ctrl+Y redo, Esc cancel.
    pub fn handle_key(&mut self, key: EditKey) -> Result<Option<EscapeResult>, EditError> {
        match key {
            EditKey::Undo => {
                self.undo();
                Ok(None)
            }
            EditKey::Redo => {
                self.redo();
                Ok(None)
            }
            EditKey::Escape => {
                if self.cancel_gesture() {
                    Ok(Some(EscapeResult::CancelledGesture))
                } else {
                    self.draft = self.original.clone();
                    self.undo_stack.clear();
                    self.redo_stack.clear();
                    self.editing_object = None;
                    Ok(Some(EscapeResult::DiscardedSession))
                }
            }
            EditKey::Enter => {
                if let Some(first) = self.selected.iter().next().cloned() {
                    self.editing_object = Some(first);
                    Ok(None)
                } else {
                    Err(EditError::EmptySelection)
                }
            }
            EditKey::Delete => {
                self.remove_selected()?;
                Ok(None)
            }
            EditKey::Left | EditKey::Right | EditKey::Up | EditKey::Down => {
                let ids: Vec<String> = self.selected.iter().cloned().collect();
                let (dc, dr) = match key {
                    EditKey::Left => (-1, 0),
                    EditKey::Right => (1, 0),
                    EditKey::Up => (0, -1),
                    EditKey::Down => (0, 1),
                    _ => (0, 0),
                };
                self.move_items(&ids, dc, dr)?;
                Ok(None)
            }
            EditKey::ShiftLeft | EditKey::ShiftRight | EditKey::ShiftUp | EditKey::ShiftDown => {
                let id = self
                    .selected
                    .iter()
                    .next()
                    .cloned()
                    .ok_or(EditError::EmptySelection)?;
                let p = self
                    .draft
                    .sheets
                    .get(&self.sheet_key)
                    .and_then(|s| s.find(&id))
                    .ok_or_else(|| EditError::NotFound(id.clone()))?;
                let (dw, dh): (isize, isize) = match key {
                    EditKey::ShiftLeft => (-1, 0),
                    EditKey::ShiftRight => (1, 0),
                    EditKey::ShiftUp => (0, -1),
                    EditKey::ShiftDown => (0, 1),
                    _ => (0, 0),
                };
                let nw = p.w as isize + dw;
                let nh = p.h as isize + dh;
                if nw <= 0 || nh <= 0 {
                    return Err(EditError::SpanOutOfRange);
                }
                self.resize_item(&id, nw as usize, nh as usize)?;
                Ok(None)
            }
        }
    }

    /// Finish edit mode: returns `Some(draft)` if changed so caller persists
    /// exactly one revision, or `None` if nothing changed.
    pub fn finish(self) -> Option<DesktopLayoutDoc> {
        if self.draft == self.original {
            None
        } else {
            Some(self.draft)
        }
    }
}

// ---------------------------------------------------------------------------
// 5. Explorer Read-Only Folder Showcase Authorization Proxy (§5.3 / V-03)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderGrantStatus {
    Active,
    Revoked,
    Disconnected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderGrant {
    pub grant_id: String,
    pub display_name: String,
    pub canonical_root: String,
    #[serde(default)]
    pub dev: u64,
    #[serde(default)]
    pub ino: u64,
    pub status: FolderGrantStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderEntry {
    pub rel_path: String,
    pub name: String,
    pub is_dir: bool,
    pub ext: String,
    pub icon: String,
    pub size_bytes: u64,
    pub size_label: String,
    pub has_thumbnail: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderListing {
    pub grant_id: String,
    pub status: FolderGrantStatus,
    pub display_name: String,
    pub entries: Vec<FolderEntry>,
    pub thumbnails_visible: usize,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderProxyError {
    DesktopDirForbidden,
    PathEscapeForbidden,
    IdentityMismatch,
    NotADirectory,
    GrantNotFound,
    Io(String),
}

/// Explorer `file_icon.at` shared icon mapping (Seam B).
pub fn explorer_icon_for(is_dir: bool, ext: &str) -> &'static str {
    if is_dir {
        return "folder";
    }
    match ext.to_ascii_lowercase().as_str() {
        "md" | "txt" | "log" | "pdf" | "doc" | "docx" => "file-text",
        "toml" | "json" | "rs" | "at" | "js" | "ts" | "py" | "sh" | "yaml" | "yml" | "html"
        | "css" | "env" => "file-code",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" => "file-image",
        "zip" | "gz" | "tar" | "rar" | "7z" => "file-archive",
        "csv" | "xlsx" | "xls" => "file-spreadsheet",
        "mp3" | "wav" | "flac" | "ogg" => "file-audio",
        "mp4" | "mkv" | "avi" | "mov" | "webm" => "file-video",
        _ => "file",
    }
}

/// Explorer `fs_util.at` shared size formatter (Seam B).
pub fn explorer_format_size(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1_048_576 {
        let t = n * 10 / 1024;
        format!("{}.{} KB", t / 10, t % 10)
    } else if n < 1_073_741_824 {
        let t = n * 10 / 1_048_576;
        format!("{}.{} MB", t / 10, t % 10)
    } else {
        let t = n * 10 / 1_073_741_824;
        format!("{}.{} GB", t / 10, t % 10)
    }
}

fn dir_identity(path: &Path) -> Result<(u64, u64), FolderProxyError> {
    let meta = fs::metadata(path).map_err(|e| FolderProxyError::Io(e.to_string()))?;
    if !meta.is_dir() {
        return Err(FolderProxyError::NotADirectory);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok((meta.dev(), meta.ino()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows::Win32::{
            Foundation::HANDLE,
            Storage::FileSystem::{
                GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS,
            },
        };

        // Directory length is commonly zero on Windows. Track the volume and
        // file index so replacing a folder at the same path invalidates its grant.
        let directory = fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(path)
            .map_err(|e| FolderProxyError::Io(e.to_string()))?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: directory owns the handle during the call and info is writable.
        unsafe { GetFileInformationByHandle(HANDLE(directory.as_raw_handle()), &mut info) }
            .map_err(|e| FolderProxyError::Io(e.to_string()))?;
        let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
        Ok((u64::from(info.dwVolumeSerialNumber), index))
    }
    #[cfg(not(any(unix, windows)))]
    {
        Ok((0, meta.len()))
    }
}

fn contains_parent_dir(p: &Path) -> bool {
    p.components().any(|c| matches!(c, Component::ParentDir))
}

/// Authorize a user-selected non-desktop directory for a read-only Folder Showcase.
pub fn authorize_folder_grant(
    grant_id: String,
    selected: &Path,
    desktop_dir: &Path,
) -> Result<FolderGrant, FolderProxyError> {
    if contains_parent_dir(selected) {
        return Err(FolderProxyError::PathEscapeForbidden);
    }
    if !selected.is_dir() {
        return Err(FolderProxyError::NotADirectory);
    }
    let canon = fs::canonicalize(selected).map_err(|e| FolderProxyError::Io(e.to_string()))?;
    if let Ok(canon_desk) = fs::canonicalize(desktop_dir) {
        if canon == canon_desk || canon.starts_with(&canon_desk) {
            return Err(FolderProxyError::DesktopDirForbidden);
        }
    } else if selected == desktop_dir {
        return Err(FolderProxyError::DesktopDirForbidden);
    }
    let (dev, ino) = dir_identity(&canon)?;
    let display_name = canon
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| canon.display().to_string());
    Ok(FolderGrant {
        grant_id,
        display_name,
        canonical_root: canon.to_string_lossy().to_string(),
        dev,
        ino,
        status: FolderGrantStatus::Active,
    })
}

/// Revoke a folder grant (masks content & thumbnails immediately, keeps ref).
pub fn revoke_folder_grant(grant: &mut FolderGrant) {
    grant.status = FolderGrantStatus::Revoked;
}

/// Re-authorize an existing grant (e.g. after revoke or disk reconnect).
pub fn reselect_folder_grant(
    grant: &mut FolderGrant,
    new_dir: &Path,
    desktop_dir: &Path,
) -> Result<(), FolderProxyError> {
    let fresh = authorize_folder_grant(grant.grant_id.clone(), new_dir, desktop_dir)?;
    *grant = fresh;
    Ok(())
}

/// Verify identity & authorization on every access, returning a read-only
/// listing (including nested subdirectories and duplicate filenames by relative
/// path) or an empty masked listing when disconnected/revoked.
pub fn read_folder_showcase(grant: &mut FolderGrant, max_depth: usize) -> FolderListing {
    if grant.status == FolderGrantStatus::Revoked {
        return FolderListing {
            grant_id: grant.grant_id.clone(),
            status: FolderGrantStatus::Revoked,
            display_name: grant.display_name.clone(),
            entries: Vec::new(),
            thumbnails_visible: 0,
            message: "Directory authorization revoked; choose folder again".to_string(),
        };
    }
    let root = PathBuf::from(&grant.canonical_root);
    let Ok(canon) = fs::canonicalize(&root) else {
        grant.status = FolderGrantStatus::Disconnected;
        return FolderListing {
            grant_id: grant.grant_id.clone(),
            status: FolderGrantStatus::Disconnected,
            display_name: grant.display_name.clone(),
            entries: Vec::new(),
            thumbnails_visible: 0,
            message: "Directory unavailable or unmounted; reference preserved".to_string(),
        };
    };
    let Ok((dev, ino)) = dir_identity(&canon) else {
        grant.status = FolderGrantStatus::Disconnected;
        return FolderListing {
            grant_id: grant.grant_id.clone(),
            status: FolderGrantStatus::Disconnected,
            display_name: grant.display_name.clone(),
            entries: Vec::new(),
            thumbnails_visible: 0,
            message: "Directory identity check failed; reference preserved".to_string(),
        };
    };
    if (grant.dev != 0 || grant.ino != 0) && (dev != grant.dev || ino != grant.ino) {
        grant.status = FolderGrantStatus::Disconnected;
        return FolderListing {
            grant_id: grant.grant_id.clone(),
            status: FolderGrantStatus::Disconnected,
            display_name: grant.display_name.clone(),
            entries: Vec::new(),
            thumbnails_visible: 0,
            message: "Directory identity changed; re-authorization required".to_string(),
        };
    }
    grant.status = FolderGrantStatus::Active;

    let mut entries = Vec::new();
    let mut thumbs = 0usize;
    fn walk(
        root: &Path,
        cur: &Path,
        depth: usize,
        max_depth: usize,
        out: &mut Vec<FolderEntry>,
        thumbs: &mut usize,
    ) {
        let Ok(rd) = fs::read_dir(cur) else { return };
        let mut children: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        children.sort();
        for child in children {
            // Never follow symlinks escaping the authorized root.
            let Ok(lmeta) = fs::symlink_metadata(&child) else {
                continue;
            };
            if lmeta.file_type().is_symlink() {
                let Ok(resolved) = fs::canonicalize(&child) else {
                    continue;
                };
                if !resolved.starts_with(root) {
                    continue;
                }
            }
            let Ok(meta) = fs::metadata(&child) else {
                continue;
            };
            let is_dir = meta.is_dir();
            let rel = child
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            let name = child
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let ext = if is_dir {
                String::new()
            } else {
                child
                    .extension()
                    .map(|s| s.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default()
            };
            let icon = explorer_icon_for(is_dir, &ext).to_string();
            let has_thumb = !is_dir && icon == "file-image";
            if has_thumb {
                *thumbs += 1;
            }
            let size_bytes = if is_dir { 0 } else { meta.len() };
            out.push(FolderEntry {
                rel_path: rel,
                name,
                is_dir,
                ext,
                icon,
                size_bytes,
                size_label: if is_dir {
                    "--".to_string()
                } else {
                    explorer_format_size(size_bytes)
                },
                has_thumbnail: has_thumb,
            });
            if is_dir && depth < max_depth {
                walk(root, &child, depth + 1, max_depth, out, thumbs);
            }
        }
    }
    walk(&canon, &canon, 0, max_depth, &mut entries, &mut thumbs);
    FolderListing {
        grant_id: grant.grant_id.clone(),
        status: FolderGrantStatus::Active,
        display_name: grant.display_name.clone(),
        entries,
        thumbnails_visible: thumbs,
        message: String::new(),
    }
}

/// Resolve an entry inside a granted folder for read-only open-with handoff.
/// Strictly refuses `..`, absolute paths, revoked/disconnected grants, and
/// symlink escapes outside `canonical_root`.
pub fn resolve_folder_entry_readonly(
    grant: &FolderGrant,
    rel_path: &str,
) -> Result<PathBuf, FolderProxyError> {
    if grant.status != FolderGrantStatus::Active {
        return Err(FolderProxyError::PathEscapeForbidden);
    }
    let rel = Path::new(rel_path);
    if rel.is_absolute() || contains_parent_dir(rel) {
        return Err(FolderProxyError::PathEscapeForbidden);
    }
    let root = fs::canonicalize(&grant.canonical_root)
        .map_err(|e| FolderProxyError::Io(e.to_string()))?;
    // §5.3: Re-verify directory identity (dev, ino) & readability on every access.
    if grant.dev != 0 || grant.ino != 0 {
        let (dev, ino) = dir_identity(&root)?;
        if dev != grant.dev || ino != grant.ino {
            return Err(FolderProxyError::IdentityMismatch);
        }
    }
    let candidate = root.join(rel);
    let canon = fs::canonicalize(&candidate).map_err(|e| FolderProxyError::Io(e.to_string()))?;
    if !canon.starts_with(&root) {
        return Err(FolderProxyError::PathEscapeForbidden);
    }
    Ok(canon)
}

// ---------------------------------------------------------------------------
// 6. Legacy Migration Dry-Run & Idempotent Import (§5.4, §5.5 / V-04 / AC-04)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyWidgetCandidate {
    pub app_id: String,
    pub title: String,
    pub tab: String, // "main" | "system"
    pub declared_span: Option<usize>,
    pub installed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LegacyInputs {
    pub user: String,
    pub output_profile: String,
    pub cols: usize,
    pub rows: usize,
    pub wallpaper_slots: WallpaperSlots,
    /// Raw storage key-value map (from `desktop-storage.json`, AFTER `entry_migration.rs`).
    pub storage: BTreeMap<String, String>,
    /// Installed registry app IDs (for detecting missing apps).
    pub installed_apps: BTreeSet<String>,
    /// Discovered `view mini` candidates.
    pub widget_candidates: Vec<LegacyWidgetCandidate>,
    /// One-time option preserving legacy panel order.
    pub keep_legacy_order: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationItem {
    pub id: String,
    pub category: String, // "migrated" | "staged" | "missing" | "ignored"
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationPreview {
    pub items: Vec<MigrationItem>,
    pub candidate_doc: DesktopLayoutDoc,
}

fn parse_csv_ids(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for seg in raw.split(',') {
        let id = seg.trim();
        if id.is_empty() {
            continue;
        }
        // Respect entry_migration kanban -> 013-todo even if raw storage wasn't migrated yet.
        let mapped = if id == "kanban" { "013-todo" } else { id };
        if seen.insert(mapped.to_string()) {
            out.push(mapped.to_string());
        }
    }
    out
}

/// Parse legacy `"id=c:r,id=c:r"` CSV with last-wins semantics for duplicate IDs.
pub fn parse_legacy_positions(raw: &str) -> Vec<(String, (usize, usize))> {
    let mut out: Vec<(String, (usize, usize))> = Vec::new();
    for seg in raw.split(',') {
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        let Some((id, pos)) = seg.split_once('=') else {
            continue;
        };
        let Some((c, r)) = pos.split_once(':') else {
            continue;
        };
        if let (Ok(c), Ok(r)) = (c.trim().parse::<usize>(), r.trim().parse::<usize>()) {
            let mapped = if id.trim() == "kanban" {
                "013-todo"
            } else {
                id.trim()
            };
            out.retain(|(existing, _)| existing != mapped);
            out.push((mapped.to_string(), (c, r)));
        }
    }
    out
}

/// Parse legacy `shell.dashboard.span.<app>` (PLAN-118 §5.5):
/// `"1"` or `"2"` -> `2`, `"3"` -> `3`, invalid/missing -> declared span (2 or 3) -> `2`.
pub fn resolve_legacy_widget_span(raw_override: Option<&str>, declared: Option<usize>) -> usize {
    if let Some(raw) = raw_override {
        match raw.trim() {
            "1" | "2" => return 2,
            "3" => return 3,
            _ => {}
        }
    }
    match declared {
        Some(3) => 3,
        Some(2) | Some(1) => 2,
        _ => 2,
    }
}

/// Read-only dry-run migration from legacy desktop storage & config to a
/// versioned `DesktopLayoutDoc`. Never modifies legacy files.
pub fn preview_legacy_migration(input: &LegacyInputs) -> MigrationPreview {
    let mut items = Vec::new();
    let mut doc = DesktopLayoutDoc {
        schema_version: LAYOUT_SCHEMA_VERSION,
        revision: 1,
        migrated_from_legacy: true,
        migration_count: 1,
        keep_legacy_order_used: input.keep_legacy_order,
        wallpaper_slots: input.wallpaper_slots.clone(),
        dock_pinned: input
            .storage
            .get("shell.dock.pinned")
            .map(|s| parse_csv_ids(s))
            .unwrap_or_default(),
        hidden_ids: input
            .storage
            .get("shell.desktop.hidden")
            .map(|s| parse_csv_ids(s))
            .unwrap_or_default(),
        ..Default::default()
    };

    let hidden_set: BTreeSet<String> = doc.hidden_ids.iter().cloned().collect();
    let icons = input
        .storage
        .get("shell.desktop.icons")
        .map(|s| parse_csv_ids(s))
        .unwrap_or_default();

    for hid in &doc.hidden_ids {
        items.push(MigrationItem {
            id: hid.clone(),
            category: "ignored".to_string(),
            detail: "hidden_in_legacy_shell_desktop_hidden".to_string(),
        });
    }

    // Collect all wallpaper keys present in legacy storage + active wallpaper.
    let mut wp_keys: BTreeSet<String> = BTreeSet::new();
    wp_keys.insert("default".to_string());
    wp_keys.insert(wallpaper_key_for(input.wallpaper_slots.effective_active()));
    if !input.wallpaper_slots.dark.trim().is_empty() {
        wp_keys.insert(wallpaper_key_for(&input.wallpaper_slots.dark));
    }
    if !input.wallpaper_slots.light.trim().is_empty() {
        wp_keys.insert(wallpaper_key_for(&input.wallpaper_slots.light));
    }
    for k in input.storage.keys() {
        if let Some(suffix) = k.strip_prefix("shell.desktop.positions.") {
            if suffix.starts_with("wp/") {
                wp_keys.insert(suffix.to_string());
            }
        }
    }

    let default_positions = input
        .storage
        .get("shell.desktop.positions")
        .map(|s| parse_legacy_positions(s))
        .unwrap_or_default();

    let visible_icons: Vec<String> = icons
        .into_iter()
        .filter(|id| !hidden_set.contains(id))
        .collect();

    // Register shortcut objects (including repairable placeholder when missing).
    for app_id in &visible_icons {
        let missing = !input.installed_apps.contains(app_id);
        let oid = format!("shortcut:{app_id}");
        doc.objects.insert(
            oid.clone(),
            DesktopObject {
                id: oid.clone(),
                kind: ObjectKind::Shortcut,
                source_ref: app_id.clone(),
                instance_id: format!("mig-shortcut-{app_id}"),
                config: ObjectConfig {
                    title: app_id.clone(),
                    missing_app: missing,
                    bounds: SpanBounds::shortcut(),
                    ..Default::default()
                },
                grant_ref: None,
                all_workspaces: false,
            },
        );
        if missing {
            items.push(MigrationItem {
                id: oid,
                category: "missing".to_string(),
                detail: format!("app {app_id} not installed; created repairable placeholder"),
            });
        } else {
            items.push(MigrationItem {
                id: oid,
                category: "migrated".to_string(),
                detail: "legacy_shortcut".to_string(),
            });
        }
    }

    // Resolve dashboard widgets: missing `shell.dashboard.enabled` discovers all;
    // explicit empty string `""` keeps empty!
    let enabled_widgets: Vec<String> = match input.storage.get("shell.dashboard.enabled") {
        None => input
            .widget_candidates
            .iter()
            .map(|c| c.app_id.clone())
            .collect(),
        Some(raw) if raw.trim().is_empty() => {
            items.push(MigrationItem {
                id: "shell.dashboard.enabled".to_string(),
                category: "ignored".to_string(),
                detail: "explicit_empty_dashboard_preserved".to_string(),
            });
            Vec::new()
        }
        Some(raw) => parse_csv_ids(raw),
    };

    let mut widget_specs: Vec<(String, usize)> = Vec::new();
    for app_id in &enabled_widgets {
        let cand = input.widget_candidates.iter().find(|c| c.app_id == *app_id);
        let span_key = format!("shell.dashboard.span.{app_id}");
        let span_w = resolve_legacy_widget_span(
            input.storage.get(&span_key).map(String::as_str),
            cand.and_then(|c| c.declared_span),
        );
        let missing = cand.map_or(!input.installed_apps.contains(app_id), |c| !c.installed);
        let tab = cand
            .map(|c| c.tab.clone())
            .unwrap_or_else(|| "main".to_string());
        let title = cand
            .map(|c| c.title.clone())
            .unwrap_or_else(|| app_id.clone());
        let oid = format!("widget:{app_id}");
        doc.objects.insert(
            oid.clone(),
            DesktopObject {
                id: oid.clone(),
                kind: ObjectKind::Widget,
                source_ref: app_id.clone(),
                instance_id: format!("mig-widget-{app_id}"),
                config: ObjectConfig {
                    title,
                    tab,
                    missing_app: missing,
                    bounds: SpanBounds::widget_for_span(span_w),
                    ..Default::default()
                },
                grant_ref: None,
                all_workspaces: false,
            },
        );
        widget_specs.push((oid.clone(), span_w));
        if missing {
            items.push(MigrationItem {
                id: oid,
                category: "missing".to_string(),
                detail: format!("widget app {app_id} not installed; span={span_w}x2 placeholder"),
            });
        } else {
            items.push(MigrationItem {
                id: oid,
                category: "migrated".to_string(),
                detail: format!("legacy_widget span={span_w}x2"),
            });
        }
    }

    let cols = input.cols.max(8);
    let rows = input.rows.max(4);

    // Populate one independent sheet per wallpaper key.
    for wp_key in wp_keys {
        let specific_storage_key = format!("shell.desktop.positions.{wp_key}");
        let positions = if wp_key != "default" {
            input
                .storage
                .get(&specific_storage_key)
                .map(|s| parse_legacy_positions(s))
                .unwrap_or_else(|| default_positions.clone())
        } else {
            default_positions.clone()
        };

        let mut placements: Vec<Placement> = Vec::new();
        let mut occupied: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut free_icons: Vec<String> = Vec::new();

        // Positioned icons claim their exact slots first (last-wins already applied).
        for app_id in &visible_icons {
            if let Some((_, (c, r))) = positions.iter().find(|(pid, _)| pid == app_id) {
                if !occupied.contains(&(*c, *r)) {
                    occupied.insert((*c, *r));
                    placements.push(Placement {
                        object_id: format!("shortcut:{app_id}"),
                        col: *c,
                        row: *r,
                        w: 1,
                        h: 1,
                        locked: false,
                        collapsed: false,
                    });
                    continue;
                }
            }
            free_icons.push(app_id.clone());
        }

        // Remaining icons fill column-major with bottom taskbar clearance
        // (cap at `rows - 2` on tall viewports >= 8 rows so bottom icons are never clipped).
        let icon_rows = if rows >= 8 { rows - 2 } else { rows.max(1) };
        for app_id in free_icons {
            let mut k = 0usize;
            loop {
                let c = k / icon_rows;
                let r = k % icon_rows;
                if !occupied.contains(&(c, r)) {
                    occupied.insert((c, r));
                    placements.push(Placement {
                        object_id: format!("shortcut:{app_id}"),
                        col: c,
                        row: r,
                        w: 1,
                        h: 1,
                        locked: false,
                        collapsed: false,
                    });
                    break;
                }
                k += 1;
            }
        }

        // Place widgets in legacy order without colliding with claimed icons.
        for (oid, span_w) in &widget_specs {
            let mut placed = false;
            'search: for r in 0..=rows.saturating_sub(2) {
                for c in 0..=cols.saturating_sub(*span_w) {
                    let mut fits = true;
                    for dr in 0..2 {
                        for dc in 0..*span_w {
                            if occupied.contains(&(c + dc, r + dr)) {
                                fits = false;
                                break;
                            }
                        }
                    }
                    if fits {
                        for dr in 0..2 {
                            for dc in 0..*span_w {
                                occupied.insert((c + dc, r + dr));
                            }
                        }
                        placements.push(Placement {
                            object_id: oid.clone(),
                            col: c,
                            row: r,
                            w: *span_w,
                            h: 2,
                            locked: false,
                            collapsed: false,
                        });
                        placed = true;
                        break 'search;
                    }
                }
            }
            if !placed {
                // Keep placement beyond grid so adapt_sheet_for_grid cleanly stages it.
                placements.push(Placement {
                    object_id: oid.clone(),
                    col: cols,
                    row: 0,
                    w: *span_w,
                    h: 2,
                    locked: false,
                    collapsed: false,
                });
                items.push(MigrationItem {
                    id: oid.clone(),
                    category: "staged".to_string(),
                    detail: format!("no_free_slot_on_{wp_key}"),
                });
            }
        }

        let lk = LayoutKey {
            user: input.user.clone(),
            workspace_id: 1,
            output_profile: input.output_profile.clone(),
            wallpaper_key: wp_key,
        };
        let encoded = lk.encode();
        doc.sheets.insert(
            encoded.clone(),
            LayoutSheet {
                key: encoded,
                inherited_from: None,
                placements,
            },
        );
    }

    MigrationPreview {
        items,
        candidate_doc: doc,
    }
}

// ---------------------------------------------------------------------------
// 7. Revision-Checked Atomic Persistence & Recovery (§5.6 / V-05 / AC-05)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersistError {
    RevisionConflict { expected: u64, actual: u64 },
    SimulatedPowerCutBeforeRename,
    Io(String),
    CorruptReadback(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteFault {
    None,
    FailBeforeRename,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome {
    Loaded(DesktopLayoutDoc),
    RecoveredFromBackup {
        doc: DesktopLayoutDoc,
        corrupt_backup: PathBuf,
        reason: String,
    },
    FallbackLegacy {
        corrupt_backup: Option<PathBuf>,
        reason: String,
    },
}

pub struct LayoutStore {
    pub path: PathBuf,
}

impl LayoutStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn backup_path(&self) -> PathBuf {
        let mut os = self.path.as_os_str().to_os_string();
        os.push(".bak");
        PathBuf::from(os)
    }

    pub fn corrupt_backup_path(&self) -> PathBuf {
        let mut os = self.path.as_os_str().to_os_string();
        os.push(".corrupt.bak");
        PathBuf::from(os)
    }

    fn parse_doc(bytes: &[u8]) -> Result<DesktopLayoutDoc, String> {
        let doc: DesktopLayoutDoc =
            serde_json::from_slice(bytes).map_err(|e| format!("invalid layout json: {e}"))?;
        if doc.schema_version != LAYOUT_SCHEMA_VERSION {
            return Err(format!(
                "unsupported schema_version {} (expected {})",
                doc.schema_version, LAYOUT_SCHEMA_VERSION
            ));
        }
        Ok(doc)
    }

    /// Load layout document with automatic `.bak` / legacy fallback if primary
    /// file is corrupted or unsupported. Quarantines corrupt bytes to
    /// `.corrupt.bak` without losing evidence.
    pub fn load_or_recover(&self) -> LoadOutcome {
        if !self.path.exists() {
            return LoadOutcome::FallbackLegacy {
                corrupt_backup: None,
                reason: "layout_file_absent".to_string(),
            };
        }
        match fs::read(&self.path).and_then(|b| {
            Self::parse_doc(&b).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
        }) {
            Ok(doc) => LoadOutcome::Loaded(doc),
            Err(err) => {
                let corrupt_bak = self.corrupt_backup_path();
                if let Ok(raw) = fs::read(&self.path) {
                    let _ = auto_host_runtime::state_file::atomic_write(&corrupt_bak, &raw);
                }
                let bak = self.backup_path();
                if let Ok(bak_bytes) = fs::read(&bak) {
                    if let Ok(doc) = Self::parse_doc(&bak_bytes) {
                        return LoadOutcome::RecoveredFromBackup {
                            doc,
                            corrupt_backup: corrupt_bak,
                            reason: err.to_string(),
                        };
                    }
                }
                LoadOutcome::FallbackLegacy {
                    corrupt_backup: Some(corrupt_bak),
                    reason: err.to_string(),
                }
            }
        }
    }

    /// Idempotent legacy migration commit: if a valid migrated v2 snapshot
    /// already exists on disk, returns it without re-importing or bumping
    /// `migration_count`.
    pub fn commit_legacy_migration_once(
        &self,
        input: &LegacyInputs,
    ) -> Result<(DesktopLayoutDoc, bool), PersistError> {
        auto_host_runtime::state_file::with_lock(
            &self.path,
            auto_host_runtime::state_file::LOCK_TIMEOUT,
            || {
                if let Ok(raw) = fs::read(&self.path) {
                    if let Ok(existing) = Self::parse_doc(&raw) {
                        if existing.migrated_from_legacy {
                            return Ok((existing, false));
                        }
                    }
                }
                let preview = preview_legacy_migration(input);
                self.write_atomic_checked(&preview.candidate_doc, WriteFault::None)?;
                Ok((preview.candidate_doc, true))
            },
        )
        .into_inner()
    }

    /// Lock-held read -> revision/merge check -> backup -> same-dir atomic temp
    /// + sync + rename -> readback verify.
    ///
    /// - If disk revision matches `base.revision`, writes `candidate` at `revision + 1`.
    /// - If disk revision advanced, computes changed sheet/object keys relative to
    ///   `base`: if strictly disjoint from disk changes since `base`, merges both
    ///   cleanly; if any same key changed on both sides, rejects with
    ///   `PersistError::RevisionConflict` without touching disk!
    pub fn save_checked(
        &self,
        base: &DesktopLayoutDoc,
        candidate: &DesktopLayoutDoc,
        fault: WriteFault,
    ) -> Result<DesktopLayoutDoc, PersistError> {
        auto_host_runtime::state_file::with_lock(
            &self.path,
            auto_host_runtime::state_file::LOCK_TIMEOUT,
            || {
                let mut next = candidate.clone();
                if let Ok(raw) = fs::read(&self.path) {
                    if let Ok(disk) = Self::parse_doc(&raw) {
                        if disk.revision != base.revision {
                            next = merge_disjoint_or_conflict(base, &disk, candidate)?;
                        }
                        next.revision = disk.revision + 1;
                    } else {
                        next.revision = base.revision + 1;
                    }
                } else {
                    next.revision = base.revision + 1;
                }
                self.write_atomic_checked(&next, fault)?;
                Ok(next)
            },
        )
        .into_inner()
    }

    fn write_atomic_checked(
        &self,
        doc: &DesktopLayoutDoc,
        fault: WriteFault,
    ) -> Result<(), PersistError> {
        let dir = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(dir).map_err(|e| PersistError::Io(e.to_string()))?;

        let bytes =
            serde_json::to_vec_pretty(doc).map_err(|e| PersistError::Io(e.to_string()))?;

        // Backup existing valid file atomically before replacing.
        if let Ok(existing) = fs::read(&self.path) {
            if Self::parse_doc(&existing).is_ok() {
                auto_host_runtime::state_file::atomic_write(&self.backup_path(), &existing)
                    .map_err(|e| PersistError::Io(format!("backup write: {e}")))?;
            }
        }

        // Same-directory temp file + sync_all.
        let file_name = self
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("desktop-layout.json");
        let tmp = dir.join(format!(
            ".{file_name}.tmp-{}-{}",
            std::process::id(),
            doc.revision
        ));
        {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp)
                .map_err(|e| PersistError::Io(format!("open temp {}: {e}", tmp.display())))?;
            f.write_all(&bytes)
                .map_err(|e| PersistError::Io(format!("write temp: {e}")))?;
            f.sync_all()
                .map_err(|e| PersistError::Io(format!("sync temp: {e}")))?;
        }

        if fault == WriteFault::FailBeforeRename {
            let _ = fs::remove_file(&tmp);
            return Err(PersistError::SimulatedPowerCutBeforeRename);
        }

        fs::rename(&tmp, &self.path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            PersistError::Io(format!("rename: {e}"))
        })?;

        // Mandatory post-rename readback verification before confirming.
        let readback = fs::read(&self.path)
            .map_err(|e| PersistError::CorruptReadback(format!("readback io: {e}")))?;
        let parsed = Self::parse_doc(&readback)
            .map_err(|e| PersistError::CorruptReadback(format!("readback parse: {e}")))?;
        if parsed.revision != doc.revision {
            return Err(PersistError::CorruptReadback(format!(
                "readback revision mismatch {} != {}",
                parsed.revision, doc.revision
            )));
        }
        Ok(())
    }
}

fn merge_disjoint_or_conflict(
    base: &DesktopLayoutDoc,
    disk: &DesktopLayoutDoc,
    cand: &DesktopLayoutDoc,
) -> Result<DesktopLayoutDoc, PersistError> {
    let mut merged = disk.clone();

    // Check top-level scalar conflicts.
    if cand.wallpaper_slots != base.wallpaper_slots {
        if disk.wallpaper_slots != base.wallpaper_slots && disk.wallpaper_slots != cand.wallpaper_slots {
            return Err(PersistError::RevisionConflict {
                expected: base.revision,
                actual: disk.revision,
            });
        }
        merged.wallpaper_slots = cand.wallpaper_slots.clone();
    }
    if cand.dock_pinned != base.dock_pinned {
        if disk.dock_pinned != base.dock_pinned && disk.dock_pinned != cand.dock_pinned {
            return Err(PersistError::RevisionConflict {
                expected: base.revision,
                actual: disk.revision,
            });
        }
        merged.dock_pinned = cand.dock_pinned.clone();
    }
    if cand.single_click_open != base.single_click_open {
        if disk.single_click_open != base.single_click_open
            && disk.single_click_open != cand.single_click_open
        {
            return Err(PersistError::RevisionConflict {
                expected: base.revision,
                actual: disk.revision,
            });
        }
        merged.single_click_open = cand.single_click_open;
    }
    if cand.hidden_ids != base.hidden_ids {
        if disk.hidden_ids != base.hidden_ids && disk.hidden_ids != cand.hidden_ids {
            return Err(PersistError::RevisionConflict {
                expected: base.revision,
                actual: disk.revision,
            });
        }
        merged.hidden_ids = cand.hidden_ids.clone();
    }
    if cand.keep_legacy_order_used != base.keep_legacy_order_used {
        if disk.keep_legacy_order_used != base.keep_legacy_order_used
            && disk.keep_legacy_order_used != cand.keep_legacy_order_used
        {
            return Err(PersistError::RevisionConflict {
                expected: base.revision,
                actual: disk.revision,
            });
        }
        merged.keep_legacy_order_used = cand.keep_legacy_order_used;
    }

    // Merge objects key-by-key.
    let all_obj_keys: BTreeSet<String> = base
        .objects
        .keys()
        .chain(disk.objects.keys())
        .chain(cand.objects.keys())
        .cloned()
        .collect();
    for k in all_obj_keys {
        let b = base.objects.get(&k);
        let d = disk.objects.get(&k);
        let c = cand.objects.get(&k);
        if c != b {
            if d != b && d != c {
                return Err(PersistError::RevisionConflict {
                    expected: base.revision,
                    actual: disk.revision,
                });
            }
            match c {
                Some(v) => {
                    merged.objects.insert(k, v.clone());
                }
                None => {
                    merged.objects.remove(&k);
                }
            }
        }
    }

    // Merge sheets key-by-key.
    let all_sheet_keys: BTreeSet<String> = base
        .sheets
        .keys()
        .chain(disk.sheets.keys())
        .chain(cand.sheets.keys())
        .cloned()
        .collect();
    for k in all_sheet_keys {
        let b = base.sheets.get(&k);
        let d = disk.sheets.get(&k);
        let c = cand.sheets.get(&k);
        if c != b {
            if d != b && d != c {
                return Err(PersistError::RevisionConflict {
                    expected: base.revision,
                    actual: disk.revision,
                });
            }
            match c {
                Some(v) => {
                    merged.sheets.insert(k, v.clone());
                }
                None => {
                    merged.sheets.remove(&k);
                }
            }
        }
    }

    // Merge folder grants key-by-key.
    let all_grant_keys: BTreeSet<String> = base
        .folder_grants
        .keys()
        .chain(disk.folder_grants.keys())
        .chain(cand.folder_grants.keys())
        .cloned()
        .collect();
    for k in all_grant_keys {
        let b = base.folder_grants.get(&k);
        let d = disk.folder_grants.get(&k);
        let c = cand.folder_grants.get(&k);
        if c != b {
            if d != b && d != c {
                return Err(PersistError::RevisionConflict {
                    expected: base.revision,
                    actual: disk.revision,
                });
            }
            match c {
                Some(v) => {
                    merged.folder_grants.insert(k, v.clone());
                }
                None => {
                    merged.folder_grants.remove(&k);
                }
            }
        }
    }

    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v01_grid_dimensions_spans_shared_rounding_and_zero_collapse() {
        let insets = GridInsets::default();
        let m = GridMetrics::compute(1600.0, 1000.0, insets);
        assert_eq!(m.cols, ((1600.0_f32 - 24.0 + 8.0) / 88.0).floor() as usize);
        assert_eq!(
            m.rows,
            ((1000.0_f32 - 56.0 - 24.0 + 8.0) / 80.0).floor() as usize
        );

        // Exact logical span sizes (PLAN-118 V-01).
        let r1 = m.cell_rect(0, 0, 1, 1);
        assert_eq!((r1.w, r1.h), (80.0, 72.0));
        let r4x4 = m.cell_rect(0, 0, 4, 4);
        assert_eq!((r4x4.w, r4x4.h), (344.0, 312.0));
        let r8x3 = m.cell_rect(0, 0, 8, 3);
        assert_eq!((r8x3.w, r8x3.h), (696.0, 232.0));
        let r4x2 = m.cell_rect(0, 0, 4, 2);
        assert_eq!((r4x2.w, r4x2.h), (344.0, 152.0));
        let r8x4 = m.cell_rect(0, 0, 8, 4);
        assert_eq!((r8x4.w, r8x4.h), (696.0, 312.0));
        let r3x2 = m.cell_rect(0, 0, 3, 2);
        assert_eq!((r3x2.w, r3x2.h), (256.0, 152.0));

        // Shared physical rounding across 125%, 150%, 175%, 200%: zero overlap,
        // exact corner hit, and gap stays outside both neighbors.
        let placements = vec![
            AdaptedPlacement {
                object_id: "a".into(),
                col: 0,
                row: 0,
                w: 4,
                h: 4,
                orig_col: 0,
                orig_row: 0,
                relocated: false,
            },
            AdaptedPlacement {
                object_id: "b".into(),
                col: 4,
                row: 0,
                w: 3,
                h: 2,
                orig_col: 4,
                orig_row: 0,
                relocated: false,
            },
        ];
        for scale in [1.25_f32, 1.5, 1.75, 2.0] {
            let pa = m.physical_rect(0, 0, 4, 4, scale);
            let pb = m.physical_rect(4, 0, 3, 2, scale);
            assert!(pa.right < pb.left, "scale={scale} gap collapsed");
            // Four corners hit inside `a`.
            assert_eq!(
                m.hit_item_physical(pa.left, pa.top, scale, &placements)
                    .map(|p| p.object_id.as_str()),
                Some("a")
            );
            assert_eq!(
                m.hit_item_physical(pa.right - 1, pa.bottom - 1, scale, &placements)
                    .map(|p| p.object_id.as_str()),
                Some("a")
            );
            // Gap pixel hits neither.
            let gap_x = pa.right;
            assert!(m.hit_item_physical(gap_x, pa.top, scale, &placements).is_none());
            // Neighbor left edge hits `b`.
            assert_eq!(
                m.hit_item_physical(pb.left, pb.top, scale, &placements)
                    .map(|p| p.object_id.as_str()),
                Some("b")
            );
        }

        // Collapse to zero available cells and restore without losing placements.
        let zero = GridMetrics::compute(60.0, 60.0, insets);
        assert_eq!((zero.cols, zero.rows), (0, 0));
        let sheet = LayoutSheet {
            key: "u|ws:1|out:a|default".into(),
            inherited_from: None,
            placements: vec![Placement {
                object_id: "s1".into(),
                col: 2,
                row: 1,
                w: 4,
                h: 4,
                locked: false,
                collapsed: false,
            }],
        };
        let collapsed = adapt_sheet_for_grid(&sheet, zero.cols, zero.rows);
        assert!(collapsed.visible.is_empty());
        assert_eq!(collapsed.staged.len(), 1);
        assert_eq!(collapsed.staged[0].reason, "zero_available_cells");
        let restored = adapt_sheet_for_grid(&sheet, m.cols, m.rows);
        assert!(restored.staged.is_empty());
        assert_eq!((restored.visible[0].col, restored.visible[0].row), (2, 1));
    }

    #[test]
    fn v02_edit_threshold_locking_conflict_undo_redo_keyboard_and_esc() {
        assert!(!drag_exceeds_threshold(10.0, 10.0, 15.0, 10.0)); // 5 lpx -> no pickup
        assert!(drag_exceeds_threshold(10.0, 10.0, 16.0, 10.0)); // 6 lpx -> pickup

        let mut doc = DesktopLayoutDoc::default();
        let key = LayoutKey::new("u", 1, "main", "");
        let kstr = key.encode();
        for (id, c, r, locked) in [("a", 0, 0, false), ("b", 1, 0, false), ("lock", 2, 0, true)] {
            doc.objects.insert(
                id.into(),
                DesktopObject {
                    id: id.into(),
                    kind: ObjectKind::Shortcut,
                    source_ref: id.into(),
                    instance_id: id.into(),
                    config: ObjectConfig {
                        title: id.into(),
                        bounds: SpanBounds::shortcut(),
                        ..Default::default()
                    },
                    grant_ref: None,
                    all_workspaces: false,
                },
            );
            doc.ensure_sheet(&key, None).placements.push(Placement {
                object_id: id.into(),
                col: c,
                row: r,
                w: 1,
                h: 1,
                locked,
                collapsed: false,
            });
        }

        let mut sess = EditSession::start(&doc, kstr.clone(), 8, 6);
        assert!(!sess.attempt_business_activate("a"));
        assert_eq!(sess.business_clicks_suppressed, 1);

        // Locked item rejects drag.
        assert_eq!(
            sess.begin_drag(vec!["lock".into()], 0.0, 0.0),
            Err(EditError::Locked("lock".into()))
        );

        // Multi-select move colliding with `lock` fails atomically.
        assert_eq!(
            sess.move_items(&["a".into(), "b".into()], 1, 0),
            Err(EditError::Conflict(vec!["lock".into()]))
        );

        // Drag below 6px is no-op; >=6px moves cleanly.
        sess.begin_drag(vec!["a".into()], 10.0, 10.0).unwrap();
        assert!(!sess.update_drag(14.9, 10.0, 0, 1));
        assert!(!sess.end_drag().unwrap());
        assert_eq!(sess.draft.sheets[&kstr].find("a").unwrap().row, 0);

        sess.begin_drag(vec!["a".into()], 10.0, 10.0).unwrap();
        assert!(sess.update_drag(16.0, 10.0, 0, 1));
        // Esc during drag cancels gesture first without discarding session.
        assert_eq!(
            sess.handle_key(EditKey::Escape).unwrap(),
            Some(EscapeResult::CancelledGesture)
        );
        assert!(sess.gesture.is_none());

        // Keyboard parity: arrow move + undo + redo.
        sess.select_single("a");
        sess.handle_key(EditKey::Down).unwrap();
        assert_eq!(sess.draft.sheets[&kstr].find("a").unwrap().row, 1);
        sess.handle_key(EditKey::Undo).unwrap();
        assert_eq!(sess.draft.sheets[&kstr].find("a").unwrap().row, 0);
        sess.handle_key(EditKey::Redo).unwrap();
        assert_eq!(sess.draft.sheets[&kstr].find("a").unwrap().row, 1);

        // Equal-size swap works.
        sess.swap_equal_size("a", "b").unwrap();
        assert_eq!(
            (
                sess.draft.sheets[&kstr].find("a").unwrap().col,
                sess.draft.sheets[&kstr].find("b").unwrap().row
            ),
            (1, 1)
        );

        // Idle Esc discards entire draft with zero persistence side effects.
        assert_eq!(
            sess.handle_key(EditKey::Escape).unwrap(),
            Some(EscapeResult::DiscardedSession)
        );
        assert!(sess.finish().is_none());
    }

    #[test]
    fn v03_folder_showcase_readonly_desktop_reject_revoke_and_dissolve() {
        let dir = tempfile::tempdir().unwrap();
        let desktop = dir.path().join("Desktop");
        let docs = dir.path().join("Docs");
        let sub = docs.join("sub");
        fs::create_dir_all(&desktop).unwrap();
        fs::create_dir_all(&sub).unwrap();
        fs::write(docs.join("dup.txt"), b"root-file").unwrap();
        fs::write(sub.join("dup.txt"), b"sub-file").unwrap();
        fs::write(docs.join("pic.png"), b"\x89PNG").unwrap();

        // Reject selecting Desktop itself.
        assert_eq!(
            authorize_folder_grant("g0".into(), &desktop, &desktop),
            Err(FolderProxyError::DesktopDirForbidden)
        );
        // Reject parent traversal.
        assert_eq!(
            authorize_folder_grant("g1".into(), &docs.join("..").join("Docs"), &desktop),
            Err(FolderProxyError::PathEscapeForbidden)
        );

        // Authorize non-desktop directory.
        let mut grant = authorize_folder_grant("g-docs".into(), &docs, &desktop).unwrap();
        let listing = read_folder_showcase(&mut grant, 2);
        assert_eq!(listing.status, FolderGrantStatus::Active);
        assert_eq!(listing.thumbnails_visible, 1);
        let rels: Vec<&str> = listing.entries.iter().map(|e| e.rel_path.as_str()).collect();
        assert!(rels.contains(&"dup.txt"));
        assert!(rels.contains(&"sub/dup.txt"));
        assert!(rels.contains(&"pic.png"));

        // Escape read rejected.
        assert_eq!(
            resolve_folder_entry_readonly(&grant, "../Desktop"),
            Err(FolderProxyError::PathEscapeForbidden)
        );

        // Revoke hides all entries and thumbnails immediately.
        revoke_folder_grant(&mut grant);
        let revoked = read_folder_showcase(&mut grant, 2);
        assert_eq!(revoked.status, FolderGrantStatus::Revoked);
        assert!(revoked.entries.is_empty());
        assert_eq!(revoked.thumbnails_visible, 0);

        // Re-select restores access; removing showcase never touches files.
        reselect_folder_grant(&mut grant, &docs, &desktop).unwrap();
        let restored = read_folder_showcase(&mut grant, 2);
        assert_eq!(restored.status, FolderGrantStatus::Active);
        assert_eq!(fs::read(docs.join("dup.txt")).unwrap(), b"root-file");
        assert_eq!(fs::read(sub.join("dup.txt")).unwrap(), b"sub-file");
    }

    #[test]
    fn v04_and_v05_legacy_migration_idempotency_conflict_powercut_and_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let store = LayoutStore::new(dir.path().join("desktop-layout.json"));
        let mut storage = BTreeMap::new();
        storage.insert(
            "shell.desktop.icons".into(),
            "015-notes,kanban,011-calculator,removed-app".into(),
        );
        storage.insert("shell.desktop.hidden".into(), "011-calculator".into());
        storage.insert("shell.dock.pinned".into(), "015-notes".into());
        storage.insert(
            "shell.desktop.positions".into(),
            "015-notes=0:0,015-notes=2:1".into(), // last-wins -> (2, 1)
        );
        storage.insert("shell.dashboard.enabled".into(), "012-clock,013-todo".into());
        storage.insert("shell.dashboard.span.012-clock".into(), "3".into());
        storage.insert("shell.dashboard.span.013-todo".into(), "1".into()); // 1 -> 2

        let wp_a = "/wallpapers/A.png";
        let wp_a_key = legacy_positions_storage_key(wp_a).unwrap();
        storage.insert(wp_a_key, "015-notes=3:2".into());

        let input = LegacyInputs {
            user: "zpm".into(),
            output_profile: "1920x1200@1.25".into(),
            cols: 12,
            rows: 8,
            wallpaper_slots: WallpaperSlots {
                dark: wp_a.into(),
                light: "/wallpapers/B.png".into(),
                active: wp_a.into(),
                dark_theme: true,
            },
            storage,
            installed_apps: BTreeSet::from([
                "015-notes".into(),
                "013-todo".into(),
                "012-clock".into(),
            ]),
            widget_candidates: vec![
                LegacyWidgetCandidate {
                    app_id: "012-clock".into(),
                    title: "Clock".into(),
                    tab: "main".into(),
                    declared_span: Some(3),
                    installed: true,
                },
                LegacyWidgetCandidate {
                    app_id: "013-todo".into(),
                    title: "Todo".into(),
                    tab: "main".into(),
                    declared_span: Some(2),
                    installed: true,
                },
            ],
            keep_legacy_order: true,
        };

        let (doc1, first) = store.commit_legacy_migration_once(&input).unwrap();
        assert!(first);
        assert_eq!(doc1.migration_count, 1);
        assert_eq!(doc1.dock_pinned, vec!["015-notes"]);
        assert!(doc1.objects["shortcut:removed-app"].config.missing_app);
        assert!(doc1.objects.contains_key("shortcut:013-todo")); // kanban -> 013-todo
        assert!(!doc1.objects.contains_key("shortcut:011-calculator")); // hidden excluded
        assert_eq!(doc1.objects["widget:012-clock"].config.bounds.pref_w, 3);
        assert_eq!(doc1.objects["widget:013-todo"].config.bounds.pref_w, 2);

        // Idempotent second run does not re-import.
        let (doc2, second) = store.commit_legacy_migration_once(&input).unwrap();
        assert!(!second);
        assert_eq!(doc2.migration_count, 1);

        // Disjoint concurrent updates merge cleanly; same-key concurrent update conflicts.
        let k_a = LayoutKey::new("zpm", 1, "1920x1200@1.25", wp_a).encode();
        let k_b = LayoutKey::new("zpm", 1, "1920x1200@1.25", "/wallpapers/B.png").encode();
        let mut writer1 = doc1.clone();
        writer1.sheets.get_mut(&k_a).unwrap().placements[0].col = 5;
        let saved1 = store.save_checked(&doc1, &writer1, WriteFault::None).unwrap();
        assert_eq!(saved1.revision, 2);

        // Writer 2 touches unrelated wallpaper B from old base revision 1 -> merges cleanly!
        let mut writer2 = doc1.clone();
        writer2.sheets.get_mut(&k_b).unwrap().placements[0].col = 6;
        let saved2 = store.save_checked(&doc1, &writer2, WriteFault::None).unwrap();
        assert_eq!(saved2.revision, 3);
        assert_eq!(saved2.sheets[&k_a].placements[0].col, 5);
        assert_eq!(saved2.sheets[&k_b].placements[0].col, 6);

        // Writer 3 touches same key k_a from stale revision 1 -> RevisionConflict!
        let mut writer3 = doc1.clone();
        writer3.sheets.get_mut(&k_a).unwrap().placements[0].col = 7;
        assert_eq!(
            store.save_checked(&doc1, &writer3, WriteFault::None),
            Err(PersistError::RevisionConflict {
                expected: 1,
                actual: 3
            })
        );

        // Simulated power-cut before rename leaves target bytes untouched.
        let before_bytes = fs::read(&store.path).unwrap();
        let mut writer4 = saved2.clone();
        writer4.single_click_open = true;
        assert_eq!(
            store.save_checked(&saved2, &writer4, WriteFault::FailBeforeRename),
            Err(PersistError::SimulatedPowerCutBeforeRename)
        );
        assert_eq!(fs::read(&store.path).unwrap(), before_bytes);

        // Corrupt primary file -> quarantines to .corrupt.bak and recovers .bak!
        fs::write(&store.path, b"{truncated").unwrap();
        match store.load_or_recover() {
            LoadOutcome::RecoveredFromBackup { doc, corrupt_backup, .. } => {
                assert!(corrupt_backup.is_file());
                assert_eq!(doc.revision, 3);
            }
            other => panic!("expected backup recovery, got {other:?}"),
        }
    }

    #[test]
    fn f03_dissolve_on_crowded_grid_preserves_staged_members() {
        let mut doc = DesktopLayoutDoc::default();
        let key = LayoutKey::new("u", 1, "narrow", "");
        doc.ensure_sheet(&key, None);
        let sheet_key = key.encode();
        let mut sess = EditSession::start(&doc, sheet_key.clone(), 2, 2);
        let showcase_id = "showcase:crowded".to_string();
        sess.create_app_showcase(
            showcase_id.clone(),
            "Crowded".into(),
            0,
            0,
            2,
            2,
            vec![
                "011-calculator".into(),
                "012-clock".into(),
                "013-todo".into(),
                "015-notes".into(),
                "014-weather".into(),
                "020-music-player".into(),
            ],
        )
        .expect("create showcase");
        let preview = sess.commit_dissolve(&showcase_id).expect("dissolve");
        assert_eq!(preview.placed.len(), 4);
        assert_eq!(preview.staged.len(), 2);
        let committed = sess.finish().expect("finish");
        let sheet = committed.sheets.get(&sheet_key).unwrap();
        // All 6 members must exist as shortcuts — zero lost!
        assert_eq!(sheet.placements.len(), 6);
        let narrow = adapt_sheet_for_grid(sheet, 2, 2);
        assert_eq!(narrow.visible.len(), 4);
        assert_eq!(narrow.staged.len(), 2);
        let wide = adapt_sheet_for_grid(sheet, 10, 4);
        assert_eq!(wide.visible.len(), 6);
        assert_eq!(wide.staged.len(), 0);
    }

    #[test]
    fn f03_resolve_folder_entry_rejects_inode_swap() {
        let tmp = tempfile::tempdir().unwrap();
        let desktop = tmp.path().join("Desktop");
        let folder = tmp.path().join("Docs");
        let replacement = tmp.path().join("DocsNew");
        fs::create_dir_all(&desktop).unwrap();
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.txt"), b"orig").unwrap();

        let grant = authorize_folder_grant("g1".into(), &folder, &desktop).unwrap();
        assert!(resolve_folder_entry_readonly(&grant, "a.txt").is_ok());

        // Swap directory at same path -> new inode must be rejected.
        fs::rename(&folder, &replacement).unwrap();
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.txt"), b"swapped").unwrap();
        let err = resolve_folder_entry_readonly(&grant, "a.txt");
        assert_eq!(err, Err(FolderProxyError::IdentityMismatch));
    }

    #[test]
    fn f04_merge_disjoint_preserves_and_conflicts_top_level_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let store = LayoutStore::new(tmp.path().join("desktop-layout.json"));
        let base = store
            .save_checked(
                &DesktopLayoutDoc::default(),
                &DesktopLayoutDoc::default(),
                WriteFault::None,
            )
            .unwrap();

        let mut w1 = base.clone();
        w1.single_click_open = true;
        let rev2 = store.save_checked(&base, &w1, WriteFault::None).unwrap();
        assert!(rev2.single_click_open);

        // Disjoint concurrent edit to hidden_ids + keep_legacy_order_used against stale base merges cleanly.
        let mut w2 = base.clone();
        w2.hidden_ids.push("015-notes".into());
        w2.keep_legacy_order_used = true;
        let rev3 = store.save_checked(&base, &w2, WriteFault::None).unwrap();
        assert!(rev3.single_click_open);
        assert_eq!(rev3.hidden_ids, vec!["015-notes".to_string()]);
        assert!(rev3.keep_legacy_order_used);

        // Conflicting concurrent edit to hidden_ids against stale base is rejected.
        let mut w3 = base.clone();
        w3.hidden_ids.push("011-calculator".into());
        assert_eq!(
            store.save_checked(&base, &w3, WriteFault::None),
            Err(PersistError::RevisionConflict {
                expected: base.revision,
                actual: rev3.revision,
            })
        );
    }

    #[test]
    fn r2_01_layout_key_decode_roundtrip() {
        let key = LayoutKey::new("alice", 3, "1280x800@1.00", "/wp/tea.png");
        let encoded = key.encode();
        let decoded = LayoutKey::decode(&encoded).expect("decode valid LayoutKey");
        assert_eq!(decoded, key);
        assert_eq!(decoded.encode(), encoded);
        assert!(LayoutKey::decode("alice|3|1280x800@1.00|default").is_none());
    }
}
