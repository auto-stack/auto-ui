//! PLAN-120 (UX-04): Virtual Desktops, Workspace Lifecycle, Window Management,
//! Tiling & Edge Snap, Launcher Search, 3-Finger Swipe Gestures, Interruptible
//! Motion, Degradation Ladder & Monotonic Present/Input Timing Telemetry.
//!
//! Contracts enforced here:
//! - AC-01 (V-01): Named workspaces (`work` / `leisure` / `blank` templates),
//!   rename/icon/reorder, layout-only duplicate (no window cloning), delete with
//!   explicit migration plan or cancel (last workspace blocked), Show Desktop
//!   round-trip independent of workspace numbering, per-workspace DND preference
//!   key for UX-05, privacy-safe atomic session persistence & per-item restore
//!   with retry (private windows strictly excluded from content/preview/restore).
//! - AC-02 (V-02): Frozen per-workspace MRU switcher snapshot with doc title,
//!   unsaved indicator & icon fallback; zero focus commit during preview; new
//!   windows never cut into preview; closed targets skipped; empty list returns
//!   to desktop; confirm validates `(workspace, slot, generation)` once and
//!   rejects stale-generation injections; `Esc` / cancel leaves MRU untouched;
//!   all-workspaces visibility without cloning; single-instance focus-back vs
//!   explicit move-here; taskbar click-focused-minimizes; trusted modal &
//!   unsaved-close guards.
//! - AC-03 (V-03): Bilingual zh/en Launcher search (apps + actions + settings,
//!   frequent/recent/all, zero-result query preservation, single/multi-instance
//!   gate, cold-launch coalescing, single explicit timeout retry); exact pixel
//!   Grid & Master-Stack tiling + Half-screen/Maximize edge snap preview &
//!   commit + grab-point-preserving drag restore + floating restore; 3-finger
//!   swipe gesture (30% width / frozen flick threshold, cancelable, edge
//!   damping, optional wrap, interruptible mid-flight reversal).
//! - AC-04 (V-04): Interruptible motion timings (normal window 90..120ms,
//!   workspace 180..240ms; reduced motion immediate focus + fade <=80ms);
//!   animation completion NEVER restores old focus; progressive degradation
//!   ladder (Full -> NoBlurParallax -> ShortFade -> InstantNoPreview);
//!   monotonic sample validation (detects out-of-order timestamps & missing
//!   samples), P50/P95/P99 & `>2x refresh` ratio calculation.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub const WORKSPACES_SCHEMA_VERSION: u32 = 1;
pub const WINDOW_SWITCH_NORMAL_MS: u32 = 105; // 90..120 ms contract (AC-04)
pub const WORKSPACE_SWITCH_NORMAL_MS: u32 = 210; // 180..240 ms contract (AC-04)
pub const REDUCED_MOTION_FADE_MS: u32 = 60; // <= 80 ms contract (AC-04)
pub const SWIPE_COMMIT_RATIO: f32 = 0.30; // 30% viewport width
pub const SWIPE_FLICK_VELOCITY_PX_S: f32 = 650.0; // frozen flick threshold
pub const SWIPE_EDGE_DAMPING: f32 = 0.28;
pub const SNAP_EDGE_THRESHOLD_PX: f32 = 12.0;

// ---------------------------------------------------------------------------
// 1. Geometry & Tiling Engine (AC-03 / V-03)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.width && py >= self.y && py <= self.y + self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LayoutMode {
    Free,
    Grid,
    MasterStack,
}

impl LayoutMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "free" | "float" | "floating" => Some(Self::Free),
            "grid" => Some(Self::Grid),
            "master-stack" | "stack" | "master_stack" => Some(Self::MasterStack),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Grid => "grid",
            Self::MasterStack => "master-stack",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapZone {
    LeftHalf,
    RightHalf,
    Maximize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileState {
    Floating,
    LeftHalf,
    RightHalf,
    Maximized,
    Grid,
    MasterStack,
}

/// Detect whether pointer `(px, py)` during titlebar drag hovers an edge snap zone.
pub fn detect_snap_zone(area: RectF, px: f32, py: f32) -> Option<SnapZone> {
    if py <= area.y + SNAP_EDGE_THRESHOLD_PX && px > area.x + SNAP_EDGE_THRESHOLD_PX
        && px < area.x + area.width - SNAP_EDGE_THRESHOLD_PX
    {
        return Some(SnapZone::Maximize);
    }
    if px <= area.x + SNAP_EDGE_THRESHOLD_PX {
        return Some(SnapZone::LeftHalf);
    }
    if px >= area.x + area.width - SNAP_EDGE_THRESHOLD_PX {
        return Some(SnapZone::RightHalf);
    }
    None
}

/// Pixel-rounded snap geometry strictly inside `area`.
pub fn compute_snap_rect(area: RectF, zone: SnapZone) -> RectF {
    let half_w = (area.width * 0.5).floor();
    let right_w = (area.width - half_w).max(1.0);
    match zone {
        SnapZone::LeftHalf => RectF::new(area.x.round(), area.y.round(), half_w, area.height.round()),
        SnapZone::RightHalf => RectF::new(
            (area.x + half_w).round(),
            area.y.round(),
            right_w,
            area.height.round(),
        ),
        SnapZone::Maximize => RectF::new(
            area.x.round(),
            area.y.round(),
            area.width.round(),
            area.height.round(),
        ),
    }
}

/// Restore a maximized/snapped window when dragged from its titlebar while
/// preserving the horizontal cursor grab point (`grab_ratio`).
pub fn grab_restore_rect(
    current: RectF,
    floating_saved: RectF,
    px: f32,
    py: f32,
    area: RectF,
) -> (RectF, f32, f32) {
    let ratio = if current.width > 1.0 {
        ((px - current.x) / current.width).clamp(0.1, 0.9)
    } else {
        0.5
    };
    let w = floating_saved.width.clamp(280.0, area.width);
    let h = floating_saved.height.clamp(232.0, area.height);
    let new_x = (px - w * ratio).round().clamp(area.x, (area.x + area.width - w).max(area.x));
    let drag_dy = (py - current.y).clamp(4.0, 28.0);
    let new_y = (py - drag_dy).round().clamp(area.y, (area.y + area.height - h).max(area.y));
    let rect = RectF::new(new_x, new_y, w, h);
    (rect, px - rect.x, py - rect.y)
}

/// Deterministic pixel-rounded Grid or Master-Stack tiling layout for `slots`.
/// Guarantees non-overlapping bounds inside `area` with 8 px inter-window gap.
pub fn compute_tiling_rects(
    area: RectF,
    slots: &[u64],
    mode: LayoutMode,
    master_ratio: f32,
) -> Vec<(u64, RectF)> {
    let n = slots.len();
    if n == 0 || mode == LayoutMode::Free {
        return Vec::new();
    }
    let gap = 8.0f32;
    let pad = 8.0f32;
    let inner_x = area.x + pad;
    let inner_y = area.y + pad;
    let inner_w = (area.width - pad * 2.0).max(280.0);
    let inner_h = (area.height - pad * 2.0).max(232.0);

    if n == 1 {
        return vec![(
            slots[0],
            RectF::new(inner_x.round(), inner_y.round(), inner_w.round(), inner_h.round()),
        )];
    }

    match mode {
        LayoutMode::Free => Vec::new(),
        LayoutMode::Grid => {
            let cols = (n as f32).sqrt().ceil() as usize;
            let rows = n.div_ceil(cols);
            let cell_w = ((inner_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32).floor();
            let cell_h = ((inner_h - gap * (rows.saturating_sub(1) as f32)) / rows as f32).floor();
            slots
                .iter()
                .enumerate()
                .map(|(idx, &slot)| {
                    let r = idx / cols;
                    let c = idx % cols;
                    let x = inner_x + c as f32 * (cell_w + gap);
                    let y = inner_y + r as f32 * (cell_h + gap);
                    // Stretch last row's last item cleanly if uneven? Keep uniform grid width for crisp alignment.
                    let w = if c + 1 == cols {
                        (inner_x + inner_w - x).max(cell_w)
                    } else {
                        cell_w
                    };
                    let h = if r + 1 == rows {
                        (inner_y + inner_h - y).max(cell_h)
                    } else {
                        cell_h
                    };
                    (slot, RectF::new(x.round(), y.round(), w.round(), h.round()))
                })
                .collect()
        }
        LayoutMode::MasterStack => {
            let ratio = master_ratio.clamp(0.35, 0.75);
            let master_w = ((inner_w - gap) * ratio).floor();
            let stack_x = inner_x + master_w + gap;
            let stack_w = (inner_w - master_w - gap).max(200.0);
            let stack_n = n - 1;
            let stack_h =
                ((inner_h - gap * (stack_n.saturating_sub(1) as f32)) / stack_n as f32).floor();
            let mut out = Vec::with_capacity(n);
            out.push((
                slots[0],
                RectF::new(inner_x.round(), inner_y.round(), master_w.round(), inner_h.round()),
            ));
            for (i, &slot) in slots[1..].iter().enumerate() {
                let y = inner_y + i as f32 * (stack_h + gap);
                let h = if i + 1 == stack_n {
                    (inner_y + inner_h - y).max(stack_h)
                } else {
                    stack_h
                };
                out.push((
                    slot,
                    RectF::new(stack_x.round(), y.round(), stack_w.round(), h.round()),
                ));
            }
            out
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Workspace Lifecycle, Persistence & Privacy-Safe Restore (AC-01 / V-01)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceTemplate {
    Work,
    Leisure,
    Blank,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceMeta {
    pub id: usize,
    pub name: String,
    pub icon: String,
    pub template: WorkspaceTemplate,
    pub order: usize,
    pub layout_mode: LayoutMode,
    pub master_ratio: f32,
    /// Per-workspace notification preference key delivered to UX-05 (PLAN-121):
    /// `"default"` | `"dnd"` | `"priority"`.
    pub dnd_pref: String,
    pub pinned_overrides: Vec<String>,
    pub wallpaper_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeleteWorkspacePlan {
    LastWorkspaceBlocked,
    EmptyImmediate { workspace_id: usize },
    ConfirmMigrate {
        workspace_id: usize,
        target_workspace_id: usize,
        window_slots: Vec<u64>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RestorableWindowRef {
    pub restore_id: String,
    pub app_id: String,
    pub doc_title: String,
    pub workspace_id: usize,
    pub rect: RectF,
    pub z_order: usize,
    pub layout_mode: LayoutMode,
    pub master_ratio: f32,
    pub minimized: bool,
    pub all_workspaces: bool,
    pub last_focused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RestoreItemStatus {
    Pending,
    Restored { slot: u64 },
    Failed { reason: String, retries: u32 },
    RejectedPrivate,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceSessionDoc {
    pub schema_version: u32,
    pub revision: u64,
    pub active_workspace_id: usize,
    pub next_workspace_id: usize,
    pub onboarding_skipped: bool,
    pub wrap_navigation: bool,
    pub workspaces: Vec<WorkspaceMeta>,
    pub approved_windows: Vec<RestorableWindowRef>,
    /// Explicit audit counter proving private windows are never persisted.
    pub private_windows_excluded: u64,
}

impl Default for WorkspaceSessionDoc {
    fn default() -> Self {
        Self {
            schema_version: WORKSPACES_SCHEMA_VERSION,
            revision: 1,
            active_workspace_id: 1,
            next_workspace_id: 2,
            onboarding_skipped: false,
            wrap_navigation: false,
            workspaces: vec![WorkspaceMeta {
                id: 1,
                name: "桌面 1".into(),
                icon: "layout-grid".into(),
                template: WorkspaceTemplate::Blank,
                order: 0,
                layout_mode: LayoutMode::Free,
                master_ratio: 0.55,
                dnd_pref: "default".into(),
                pinned_overrides: Vec::new(),
                wallpaper_ref: None,
            }],
            approved_windows: Vec::new(),
            private_windows_excluded: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct WorkspaceRegistry {
    pub doc: WorkspaceSessionDoc,
    pub store_path: Option<PathBuf>,
    pub pending_delete: Option<DeleteWorkspacePlan>,
    pub corrupt_recovered: bool,
    pub restore_statuses: BTreeMap<String, RestoreItemStatus>,
}

impl WorkspaceRegistry {
    pub fn open(store_path: Option<PathBuf>) -> Self {
        let mut corrupt_recovered = false;
        let doc = if let Some(ref p) = store_path {
            if let Ok(raw) = fs::read_to_string(p) {
                match serde_json::from_str::<WorkspaceSessionDoc>(&raw) {
                    Ok(parsed)
                        if parsed.schema_version == WORKSPACES_SCHEMA_VERSION
                            && !parsed.workspaces.is_empty() =>
                    {
                        parsed
                    }
                    _ => {
                        // Quarantine corrupt file and fall back cleanly (§5.5).
                        let quarantine = p.with_extension("corrupt.json");
                        let _ = fs::rename(p, &quarantine);
                        corrupt_recovered = true;
                        let fresh = WorkspaceSessionDoc::default();
                        let _ = write_json_atomic(p, &fresh);
                        fresh
                    }
                }
            } else {
                let fresh = WorkspaceSessionDoc::default();
                let _ = write_json_atomic(p, &fresh);
                fresh
            }
        } else {
            WorkspaceSessionDoc::default()
        };
        let mut reg = Self {
            doc,
            store_path,
            pending_delete: None,
            corrupt_recovered,
            restore_statuses: BTreeMap::new(),
        };
        reg.normalize_orders();
        reg
    }

    pub fn save(&mut self) -> Result<(), String> {
        self.doc.revision += 1;
        if let Some(ref p) = self.store_path {
            write_json_atomic(p, &self.doc)?;
        }
        Ok(())
    }

    fn normalize_orders(&mut self) {
        self.doc.workspaces.sort_by_key(|w| (w.order, w.id));
        for (i, ws) in self.doc.workspaces.iter_mut().enumerate() {
            ws.order = i;
        }
        let max_id = self.doc.workspaces.iter().map(|w| w.id).max().unwrap_or(1);
        if self.doc.next_workspace_id <= max_id {
            self.doc.next_workspace_id = max_id + 1;
        }
        if !self.doc.workspaces.iter().any(|w| w.id == self.doc.active_workspace_id) {
            self.doc.active_workspace_id = self.doc.workspaces[0].id;
        }
    }

    pub fn ensure_workspace_count(&mut self, count: usize) {
        while self.doc.workspaces.len() < count {
            let _ = self.create_workspace(WorkspaceTemplate::Blank, None);
        }
    }

    pub fn create_workspace(
        &mut self,
        template: WorkspaceTemplate,
        custom_name: Option<&str>,
    ) -> usize {
        let id = self.doc.next_workspace_id;
        self.doc.next_workspace_id += 1;
        let (default_name, icon, layout_mode, dnd_pref) = match template {
            WorkspaceTemplate::Work => (format!("工作 {id}"), "briefcase", LayoutMode::MasterStack, "priority"),
            WorkspaceTemplate::Leisure => (format!("休闲 {id}"), "coffee", LayoutMode::Free, "default"),
            WorkspaceTemplate::Blank => (format!("桌面 {id}"), "layout-grid", LayoutMode::Free, "default"),
        };
        let name = custom_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or(default_name);
        let order = self.doc.workspaces.len();
        self.doc.workspaces.push(WorkspaceMeta {
            id,
            name,
            icon: icon.into(),
            template,
            order,
            layout_mode,
            master_ratio: 0.55,
            dnd_pref: dnd_pref.into(),
            pinned_overrides: Vec::new(),
            wallpaper_ref: None,
        });
        let _ = self.save();
        id
    }

    pub fn skip_onboarding(&mut self) {
        self.doc.onboarding_skipped = true;
        let _ = self.save();
    }

    pub fn rename(&mut self, id: usize, new_name: &str) -> bool {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(ws) = self.doc.workspaces.iter_mut().find(|w| w.id == id) else {
            return false;
        };
        ws.name = trimmed.to_string();
        let _ = self.save();
        true
    }

    pub fn set_icon(&mut self, id: usize, icon: &str) -> bool {
        let trimmed = icon.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(ws) = self.doc.workspaces.iter_mut().find(|w| w.id == id) else {
            return false;
        };
        ws.icon = trimmed.to_string();
        let _ = self.save();
        true
    }

    pub fn set_dnd_pref(&mut self, id: usize, pref: &str) -> bool {
        if !matches!(pref, "default" | "dnd" | "priority") {
            return false;
        }
        let Some(ws) = self.doc.workspaces.iter_mut().find(|w| w.id == id) else {
            return false;
        };
        ws.dnd_pref = pref.to_string();
        let _ = self.save();
        true
    }

    pub fn set_layout_mode(&mut self, id: usize, mode: LayoutMode, master_ratio: Option<f32>) -> bool {
        let Some(ws) = self.doc.workspaces.iter_mut().find(|w| w.id == id) else {
            return false;
        };
        ws.layout_mode = mode;
        if let Some(r) = master_ratio {
            ws.master_ratio = r.clamp(0.35, 0.75);
        }
        let _ = self.save();
        true
    }

    pub fn set_pinned_overrides(&mut self, id: usize, pins: Vec<String>) -> bool {
        let Some(ws) = self.doc.workspaces.iter_mut().find(|w| w.id == id) else {
            return false;
        };
        ws.pinned_overrides = pins;
        let _ = self.save();
        true
    }

    pub fn reorder(&mut self, id: usize, new_index: usize) -> bool {
        let Some(old_pos) = self.doc.workspaces.iter().position(|w| w.id == id) else {
            return false;
        };
        let target = new_index.min(self.doc.workspaces.len().saturating_sub(1));
        let item = self.doc.workspaces.remove(old_pos);
        self.doc.workspaces.insert(target, item);
        for (i, ws) in self.doc.workspaces.iter_mut().enumerate() {
            ws.order = i;
        }
        let _ = self.save();
        true
    }

    /// Duplicate ONLY workspace layout & preferences — NEVER clones windows (§5.1).
    pub fn duplicate_layout_only(&mut self, source_id: usize) -> Option<usize> {
        let src = self.doc.workspaces.iter().find(|w| w.id == source_id)?.clone();
        let new_id = self.doc.next_workspace_id;
        self.doc.next_workspace_id += 1;
        let order = self.doc.workspaces.len();
        self.doc.workspaces.push(WorkspaceMeta {
            id: new_id,
            name: format!("{} 副本", src.name),
            icon: src.icon,
            template: src.template,
            order,
            layout_mode: src.layout_mode,
            master_ratio: src.master_ratio,
            dnd_pref: src.dnd_pref,
            pinned_overrides: src.pinned_overrides,
            wallpaper_ref: src.wallpaper_ref,
        });
        let _ = self.save();
        Some(new_id)
    }

    /// Step 1 of safe deletion: block last workspace, immediately delete empty
    /// workspace, or return explicit `ConfirmMigrate` listing target & all windows.
    pub fn plan_delete(&mut self, id: usize, window_slots: &[u64]) -> DeleteWorkspacePlan {
        if self.doc.workspaces.len() <= 1
            || !self.doc.workspaces.iter().any(|w| w.id == id)
        {
            self.pending_delete = None;
            return DeleteWorkspacePlan::LastWorkspaceBlocked;
        }
        if window_slots.is_empty() {
            self.doc.workspaces.retain(|w| w.id != id);
            self.normalize_orders();
            self.pending_delete = None;
            let _ = self.save();
            return DeleteWorkspacePlan::EmptyImmediate { workspace_id: id };
        }
        let pos = self.doc.workspaces.iter().position(|w| w.id == id).unwrap_or(0);
        let target_ws = if pos > 0 {
            self.doc.workspaces[pos - 1].id
        } else {
            self.doc.workspaces[1].id
        };
        let plan = DeleteWorkspacePlan::ConfirmMigrate {
            workspace_id: id,
            target_workspace_id: target_ws,
            window_slots: window_slots.to_vec(),
        };
        self.pending_delete = Some(plan.clone());
        plan
    }

    pub fn cancel_delete(&mut self) -> bool {
        self.pending_delete.take().is_some()
    }

    /// Step 2 of safe deletion: returns `(deleted_ws_id, target_ws_id, slots_to_migrate)`.
    pub fn confirm_delete(&mut self) -> Option<(usize, usize, Vec<u64>)> {
        let Some(DeleteWorkspacePlan::ConfirmMigrate {
            workspace_id,
            target_workspace_id,
            window_slots,
        }) = self.pending_delete.take()
        else {
            return None;
        };
        if self.doc.workspaces.len() <= 1 {
            return None;
        }
        self.doc.workspaces.retain(|w| w.id != workspace_id);
        if self.doc.active_workspace_id == workspace_id {
            self.doc.active_workspace_id = target_workspace_id;
        }
        self.normalize_orders();
        let _ = self.save();
        Some((workspace_id, target_workspace_id, window_slots))
    }

    /// Ordered neighbor navigation in workspace visual order (respecting optional wrap).
    pub fn neighbor_id(&self, current_id: usize, right: bool) -> Option<usize> {
        let pos = self.doc.workspaces.iter().position(|w| w.id == current_id)?;
        let len = self.doc.workspaces.len();
        if len <= 1 {
            return None;
        }
        if right {
            if pos + 1 < len {
                Some(self.doc.workspaces[pos + 1].id)
            } else if self.doc.wrap_navigation {
                Some(self.doc.workspaces[0].id)
            } else {
                None
            }
        } else if pos > 0 {
            Some(self.doc.workspaces[pos - 1].id)
        } else if self.doc.wrap_navigation {
            Some(self.doc.workspaces[len - 1].id)
        } else {
            None
        }
    }

    /// Capture approved windows for session restore, strictly excluding private
    /// windows (never storing private content, preview, or restore reference).
    pub fn capture_session_windows(&mut self, windows: &[WindowMeta], active_ws: usize) {
        self.doc.active_workspace_id = active_ws;
        let mut approved = Vec::new();
        let mut excluded = 0u64;
        for (idx, w) in windows.iter().enumerate() {
            if w.private {
                excluded += 1;
                continue;
            }
            let ws_meta = self.doc.workspaces.iter().find(|ws| ws.id == w.workspace_id);
            approved.push(RestorableWindowRef {
                restore_id: format!("rst-{}-{}", w.app_id, w.slot),
                app_id: w.app_id.clone(),
                doc_title: w.doc_title.clone(),
                workspace_id: w.workspace_id,
                rect: w.floating_rect.unwrap_or(w.rect),
                z_order: idx,
                layout_mode: ws_meta.map_or(LayoutMode::Free, |m| m.layout_mode),
                master_ratio: ws_meta.map_or(0.55, |m| m.master_ratio),
                minimized: w.minimized,
                all_workspaces: w.all_workspaces,
                last_focused: w.focused,
            });
        }
        self.doc.approved_windows = approved;
        self.doc.private_windows_excluded = excluded;
        let _ = self.save();
    }

    /// Restore one approved item via caller callback, isolating failures and
    /// supporting per-item retry.
    pub fn restore_item<F>(&mut self, restore_id: &str, mut launcher: F) -> RestoreItemStatus
    where
        F: FnMut(&RestorableWindowRef) -> Result<u64, String>,
    {
        let Some(item) = self
            .doc
            .approved_windows
            .iter()
            .find(|w| w.restore_id == restore_id)
            .cloned()
        else {
            return RestoreItemStatus::RejectedPrivate;
        };
        let prev_retries = match self.restore_statuses.get(restore_id) {
            Some(RestoreItemStatus::Failed { retries, .. }) => *retries,
            _ => 0,
        };
        let status = match launcher(&item) {
            Ok(slot) => RestoreItemStatus::Restored { slot },
            Err(reason) => RestoreItemStatus::Failed {
                reason,
                retries: prev_retries + 1,
            },
        };
        self.restore_statuses
            .insert(restore_id.to_string(), status.clone());
        status
    }

    pub fn meta(&self, id: usize) -> Option<&WorkspaceMeta> {
        self.doc.workspaces.iter().find(|w| w.id == id)
    }
}

// ---------------------------------------------------------------------------
// 3. Window Manager, Multi-Doc & Generation-Safe Switcher (AC-02 / V-02)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowMeta {
    pub slot: u64,
    pub generation: u64,
    pub app_id: String,
    pub doc_title: String,
    pub icon: String,
    pub workspace_id: usize,
    pub rect: RectF,
    pub floating_rect: Option<RectF>,
    pub tile_state: TileState,
    pub minimized: bool,
    pub focused: bool,
    pub unsaved: bool,
    pub all_workspaces: bool,
    pub private: bool,
    pub has_thumbnail: bool,
    pub single_instance: bool,
    pub trusted_modal_open: bool,
    pub alive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitcherEntry {
    pub slot: u64,
    pub generation: u64,
    pub app_id: String,
    pub display_title: String,
    pub unsaved: bool,
    pub icon: String,
    pub use_thumbnail: bool,
    pub workspace_id: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrozenSwitcher {
    pub workspace_id: usize,
    pub entries: Vec<SwitcherEntry>,
    pub selected_index: usize,
    pub focus_commits_during_preview: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitcherConfirmResult {
    Committed { slot: u64, generation: u64, restored_minimized: bool },
    SkippedDeadOrStale,
    BlockedByTrustedModal,
    ReturnedToDesktop,
    NoActiveSwitcher,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseWindowOutcome {
    Closed { slot: u64 },
    BlockedUnsavedConfirm { slot: u64, doc_title: String },
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskbarClickOutcome {
    MinimizedFront { slot: u64 },
    Focused { slot: u64, workspace_id: usize, restored_minimized: bool },
    BlockedByTrustedModal,
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivateAppDirective {
    FocusExisting { slot: u64, workspace_id: usize },
    MovedExistingHere { slot: u64, workspace_id: usize },
    OpenNewInstance { app_id: String, workspace_id: usize },
}

#[derive(Debug, Default, Clone)]
pub struct WindowManagerState {
    /// Ordered back-to-front (last visible entry in a workspace is top MRU).
    pub windows: Vec<WindowMeta>,
    /// Stable taskbar launch order (never reordered on focus, §5.2).
    pub taskbar_order: Vec<u64>,
    pub next_generation: u64,
    pub switcher: Option<FrozenSwitcher>,
    pub ime_cancel_count: u64,
    pub stale_confirm_rejects: u64,
    pub mru_commit_count: u64,
}

impl WindowManagerState {
    pub fn open_window(&mut self, mut meta: WindowMeta) -> (u64, u64) {
        self.next_generation += 1;
        meta.generation = self.next_generation;
        meta.alive = true;
        let slot = meta.slot;
        let gen = meta.generation;
        for w in &mut self.windows {
            if w.workspace_id == meta.workspace_id {
                w.focused = false;
            }
        }
        meta.focused = true;
        self.windows.push(meta);
        if !self.taskbar_order.contains(&slot) {
            self.taskbar_order.push(slot);
        }
        // NOTE: If `self.switcher` is open, DO NOT mutate `self.switcher.entries`!
        // ("新窗不插队", §5.2 / AC-02)
        (slot, gen)
    }

    pub fn close_window(&mut self, slot: u64, confirmed_unsaved: bool) -> CloseWindowOutcome {
        let Some(pos) = self.windows.iter().position(|w| w.slot == slot && w.alive) else {
            return CloseWindowOutcome::NotFound;
        };
        if self.windows[pos].unsaved && !confirmed_unsaved {
            return CloseWindowOutcome::BlockedUnsavedConfirm {
                slot,
                doc_title: self.windows[pos].doc_title.clone(),
            };
        }
        self.windows[pos].alive = false;
        self.windows[pos].focused = false;
        self.taskbar_order.retain(|&s| s != slot);
        CloseWindowOutcome::Closed { slot }
    }

    pub fn has_trusted_modal(&self, ws_id: usize) -> bool {
        self.windows
            .iter()
            .any(|w| w.alive && !w.minimized && (w.workspace_id == ws_id || w.all_workspaces) && w.trusted_modal_open)
    }

    /// Frozen MRU snapshot for `ws_id` (most recent first).
    pub fn mru_for_workspace(&self, ws_id: usize) -> Vec<u64> {
        self.windows
            .iter()
            .rev()
            .filter(|w| w.alive && (w.workspace_id == ws_id || w.all_workspaces))
            .map(|w| w.slot)
            .collect()
    }

    pub fn summon_switcher(&mut self, ws_id: usize) -> Option<&FrozenSwitcher> {
        let entries: Vec<SwitcherEntry> = self
            .windows
            .iter()
            .rev()
            .filter(|w| w.alive && (w.workspace_id == ws_id || w.all_workspaces))
            .map(|w| {
                let display_title = if w.unsaved {
                    format!("● {}", w.doc_title)
                } else {
                    w.doc_title.clone()
                };
                SwitcherEntry {
                    slot: w.slot,
                    generation: w.generation,
                    app_id: w.app_id.clone(),
                    display_title,
                    unsaved: w.unsaved,
                    icon: w.icon.clone(),
                    // Private windows NEVER show thumbnail preview (AC-02).
                    use_thumbnail: w.has_thumbnail && !w.private,
                    workspace_id: w.workspace_id,
                }
            })
            .collect();
        let selected_index = if entries.len() > 1 { 1 } else { 0 };
        self.switcher = Some(FrozenSwitcher {
            workspace_id: ws_id,
            entries,
            selected_index,
            focus_commits_during_preview: 0,
        });
        self.switcher.as_ref()
    }

    /// Advance/back/hover inside preview — strictly ZERO focus commits.
    pub fn switcher_step(&mut self, forward: bool) -> Option<usize> {
        let sw = self.switcher.as_mut()?;
        let n = sw.entries.len();
        if n == 0 {
            return None;
        }
        // Skip entries whose window died while switcher stayed open (§5.2).
        for _ in 0..n {
            sw.selected_index = if forward {
                (sw.selected_index + 1) % n
            } else if sw.selected_index == 0 {
                n - 1
            } else {
                sw.selected_index - 1
            };
            let entry = &sw.entries[sw.selected_index];
            if self
                .windows
                .iter()
                .any(|w| w.alive && w.slot == entry.slot && w.generation == entry.generation)
            {
                return Some(sw.selected_index);
            }
        }
        None
    }

    pub fn switcher_hover(&mut self, index: usize) -> bool {
        let Some(sw) = self.switcher.as_mut() else {
            return false;
        };
        if index < sw.entries.len() {
            sw.selected_index = index;
            true
        } else {
            false
        }
    }

    pub fn cancel_switcher(&mut self) -> bool {
        self.switcher.take().is_some()
    }

    /// Confirm switcher selection (or injected `(slot, generation)`).
    /// Validates workspace, liveness, exact generation, and trusted modal guard.
    pub fn confirm_switcher(&mut self, explicit: Option<(u64, u64)>) -> SwitcherConfirmResult {
        let Some(sw) = self.switcher.take() else {
            return SwitcherConfirmResult::NoActiveSwitcher;
        };
        if self.has_trusted_modal(sw.workspace_id) {
            return SwitcherConfirmResult::BlockedByTrustedModal;
        }
        if sw.entries.is_empty() {
            return SwitcherConfirmResult::ReturnedToDesktop;
        }
        let (target_slot, target_gen) = match explicit {
            Some(pair) => pair,
            None => {
                let Some(entry) = sw.entries.get(sw.selected_index) else {
                    return SwitcherConfirmResult::ReturnedToDesktop;
                };
                (entry.slot, entry.generation)
            }
        };
        let in_snapshot = sw
            .entries
            .iter()
            .any(|e| e.slot == target_slot && e.generation == target_gen);
        let Some(pos) = self.windows.iter().position(|w| {
            w.alive
                && w.slot == target_slot
                && w.generation == target_gen
                && (w.workspace_id == sw.workspace_id || w.all_workspaces)
        }) else {
            self.stale_confirm_rejects += 1;
            // If every entry in snapshot has died, return to desktop cleanly.
            let any_alive = sw.entries.iter().any(|e| {
                self.windows
                    .iter()
                    .any(|w| w.alive && w.slot == e.slot && w.generation == e.generation)
            });
            return if !any_alive {
                SwitcherConfirmResult::ReturnedToDesktop
            } else {
                SwitcherConfirmResult::SkippedDeadOrStale
            };
        };
        if !in_snapshot {
            self.stale_confirm_rejects += 1;
            return SwitcherConfirmResult::SkippedDeadOrStale;
        }
        let mut win = self.windows.remove(pos);
        let restored_minimized = win.minimized;
        win.minimized = false;
        for w in &mut self.windows {
            if w.workspace_id == sw.workspace_id {
                w.focused = false;
            }
        }
        win.focused = true;
        self.windows.push(win);
        self.mru_commit_count += 1;
        SwitcherConfirmResult::Committed {
            slot: target_slot,
            generation: target_gen,
            restored_minimized,
        }
    }

    /// Taskbar click semantics (§5.2): focusing never reorders `taskbar_order`;
    /// clicking the currently focused front window minimizes it.
    pub fn click_taskbar_item(&mut self, slot: u64, active_ws: usize) -> TaskbarClickOutcome {
        if self.has_trusted_modal(active_ws) {
            return TaskbarClickOutcome::BlockedByTrustedModal;
        }
        let Some(pos) = self.windows.iter().position(|w| w.alive && w.slot == slot) else {
            return TaskbarClickOutcome::NotFound;
        };
        let is_front_focused = self.windows[pos].focused
            && !self.windows[pos].minimized
            && (self.windows[pos].workspace_id == active_ws || self.windows[pos].all_workspaces);
        if is_front_focused {
            self.windows[pos].minimized = true;
            self.windows[pos].focused = false;
            // Promote next visible window on active_ws if any.
            if let Some(next) = self
                .windows
                .iter_mut()
                .rev()
                .find(|w| w.alive && !w.minimized && (w.workspace_id == active_ws || w.all_workspaces))
            {
                next.focused = true;
            }
            return TaskbarClickOutcome::MinimizedFront { slot };
        }
        let mut win = self.windows.remove(pos);
        let restored_minimized = win.minimized;
        let ws_id = win.workspace_id;
        win.minimized = false;
        for w in &mut self.windows {
            if w.workspace_id == ws_id {
                w.focused = false;
            }
        }
        win.focused = true;
        self.windows.push(win);
        self.mru_commit_count += 1;
        TaskbarClickOutcome::Focused {
            slot,
            workspace_id: ws_id,
            restored_minimized,
        }
    }

    /// Move window to target workspace without cloning, cancelling active IME first.
    pub fn move_window_to_workspace(&mut self, slot: u64, target_ws: usize) -> bool {
        let Some(pos) = self.windows.iter().position(|w| w.alive && w.slot == slot) else {
            return false;
        };
        if self.windows[pos].workspace_id == target_ws {
            return false;
        }
        self.ime_cancel_count += 1;
        let mut win = self.windows.remove(pos);
        win.workspace_id = target_ws;
        self.windows.push(win);
        true
    }

    pub fn set_all_workspaces(&mut self, slot: u64, all_ws: bool) -> bool {
        let Some(w) = self.windows.iter_mut().find(|w| w.alive && w.slot == slot) else {
            return false;
        };
        w.all_workspaces = all_ws;
        true
    }

    /// Single-instance activation defaults to jumping back to original workspace;
    /// explicit `move_here` relocates it; multi-instance apps can open new windows.
    pub fn activate_app(
        &mut self,
        app_id: &str,
        current_ws: usize,
        single_instance: bool,
        move_here: bool,
        request_new_instance: bool,
    ) -> ActivateAppDirective {
        if request_new_instance && !single_instance {
            return ActivateAppDirective::OpenNewInstance {
                app_id: app_id.into(),
                workspace_id: current_ws,
            };
        }
        if let Some(existing) = self
            .windows
            .iter()
            .rev()
            .find(|w| w.alive && w.app_id == app_id)
            .cloned()
        {
            if move_here && existing.workspace_id != current_ws {
                let _ = self.move_window_to_workspace(existing.slot, current_ws);
                return ActivateAppDirective::MovedExistingHere {
                    slot: existing.slot,
                    workspace_id: current_ws,
                };
            }
            return ActivateAppDirective::FocusExisting {
                slot: existing.slot,
                workspace_id: existing.workspace_id,
            };
        }
        ActivateAppDirective::OpenNewInstance {
            app_id: app_id.into(),
            workspace_id: current_ws,
        }
    }
}

// ---------------------------------------------------------------------------
// 4. Launcher Search & Cold-Launch Coalescing (AC-03 / V-03)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchEntryKind {
    App,
    Action,
    Setting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LauncherCatalogEntry {
    pub id: String,
    pub kind: SearchEntryKind,
    pub title_zh: String,
    pub title_en: String,
    pub keywords: Vec<String>,
    pub multi_instance: bool,
    pub use_count: u32,
    pub recent_rank: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColdLaunchDecision {
    Started { id: String },
    CoalescedPending { id: String },
    RetriedOnce { id: String },
    RetryExhausted { id: String },
}

#[derive(Debug, Default, Clone)]
pub struct LauncherSearchEngine {
    pub entries: Vec<LauncherCatalogEntry>,
    pub last_query: String,
    pub pending_cold_launches: BTreeSet<String>,
    pub timed_out_retries: BTreeMap<String, u32>,
}

impl LauncherSearchEngine {
    pub fn with_defaults() -> Self {
        Self {
            entries: vec![
                LauncherCatalogEntry {
                    id: "011-calculator".into(),
                    kind: SearchEntryKind::App,
                    title_zh: "计算器".into(),
                    title_en: "Calculator".into(),
                    keywords: vec!["calc".into(), "math".into()],
                    multi_instance: false,
                    use_count: 8,
                    recent_rank: Some(1),
                },
                LauncherCatalogEntry {
                    id: "015-notes".into(),
                    kind: SearchEntryKind::App,
                    title_zh: "便笺".into(),
                    title_en: "Notes".into(),
                    keywords: vec!["note".into(), "markdown".into(), "doc".into()],
                    multi_instance: true,
                    use_count: 12,
                    recent_rank: Some(0),
                },
                LauncherCatalogEntry {
                    id: "013-todo".into(),
                    kind: SearchEntryKind::App,
                    title_zh: "待办".into(),
                    title_en: "AutoTodo".into(),
                    keywords: vec!["task".into(), "todo".into()],
                    multi_instance: false,
                    use_count: 5,
                    recent_rank: Some(2),
                },
                LauncherCatalogEntry {
                    id: "action:workspace_new".into(),
                    kind: SearchEntryKind::Action,
                    title_zh: "新建桌面".into(),
                    title_en: "New Workspace".into(),
                    keywords: vec!["workspace".into(), "desktop".into()],
                    multi_instance: false,
                    use_count: 3,
                    recent_rank: None,
                },
                LauncherCatalogEntry {
                    id: "action:layout_grid".into(),
                    kind: SearchEntryKind::Action,
                    title_zh: "网格平铺窗口".into(),
                    title_en: "Tile Grid".into(),
                    keywords: vec!["tile".into(), "grid".into()],
                    multi_instance: false,
                    use_count: 2,
                    recent_rank: None,
                },
                LauncherCatalogEntry {
                    id: "setting:wallpaper".into(),
                    kind: SearchEntryKind::Setting,
                    title_zh: "壁纸与外观".into(),
                    title_en: "Wallpaper Settings".into(),
                    keywords: vec!["theme".into(), "wallpaper".into()],
                    multi_instance: false,
                    use_count: 4,
                    recent_rank: None,
                },
                LauncherCatalogEntry {
                    id: "setting:reduced_motion".into(),
                    kind: SearchEntryKind::Setting,
                    title_zh: "减少动态效果".into(),
                    title_en: "Reduced Motion".into(),
                    keywords: vec!["motion".into(), "accessibility".into()],
                    multi_instance: false,
                    use_count: 1,
                    recent_rank: None,
                },
            ],
            last_query: String::new(),
            pending_cold_launches: BTreeSet::new(),
            timed_out_retries: BTreeMap::new(),
        }
    }

    /// Search Chinese/English names, actions, settings; preserves `last_query`
    /// even when 0 matches are returned (§5.3).
    pub fn search(&mut self, query: &str) -> Vec<&LauncherCatalogEntry> {
        self.last_query = query.to_string();
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.entries.iter().collect();
        }
        self.entries
            .iter()
            .filter(|e| {
                e.id.to_ascii_lowercase().contains(&q)
                    || e.title_en.to_ascii_lowercase().contains(&q)
                    || e.title_zh.contains(query.trim())
                    || e.keywords.iter().any(|k| k.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }

    pub fn frequent_entries(&self, limit: usize) -> Vec<&LauncherCatalogEntry> {
        let mut list: Vec<_> = self.entries.iter().filter(|e| e.use_count > 0).collect();
        list.sort_by(|a, b| b.use_count.cmp(&a.use_count).then(a.id.cmp(&b.id)));
        list.truncate(limit);
        list
    }

    pub fn recent_entries(&self, limit: usize) -> Vec<&LauncherCatalogEntry> {
        let mut list: Vec<_> = self.entries.iter().filter(|e| e.recent_rank.is_some()).collect();
        list.sort_by_key(|e| e.recent_rank.unwrap_or(u32::MAX));
        list.truncate(limit);
        list
    }

    pub fn can_open_new_instance(&self, id: &str) -> bool {
        self.entries
            .iter()
            .find(|e| e.id == id)
            .is_some_and(|e| e.multi_instance)
    }

    pub fn request_cold_launch(&mut self, id: &str) -> ColdLaunchDecision {
        if self.pending_cold_launches.contains(id) {
            return ColdLaunchDecision::CoalescedPending { id: id.into() };
        }
        self.pending_cold_launches.insert(id.into());
        ColdLaunchDecision::Started { id: id.into() }
    }

    pub fn on_launch_settled(&mut self, id: &str) {
        self.pending_cold_launches.remove(id);
        self.timed_out_retries.remove(id);
    }

    /// Timeout allows explicit retry AT MOST ONCE (§5.3).
    pub fn on_launch_timeout_retry(&mut self, id: &str) -> ColdLaunchDecision {
        self.pending_cold_launches.remove(id);
        let retries = self.timed_out_retries.entry(id.into()).or_insert(0);
        if *retries >= 1 {
            return ColdLaunchDecision::RetryExhausted { id: id.into() };
        }
        *retries += 1;
        self.pending_cold_launches.insert(id.into());
        ColdLaunchDecision::RetriedOnce { id: id.into() }
    }
}

// ---------------------------------------------------------------------------
// 5. 3-Finger Swipe Gesture, Interruptible Motion & Degradation (AC-03 / AC-04)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwipeGestureState {
    pub active: bool,
    pub start_ws: usize,
    pub raw_dx: f32,
    pub visual_offset: f32,
    pub velocity_px_s: f32,
    pub damped_boundary: bool,
}

impl Default for SwipeGestureState {
    fn default() -> Self {
        Self {
            active: false,
            start_ws: 1,
            raw_dx: 0.0,
            visual_offset: 0.0,
            velocity_px_s: 0.0,
            damped_boundary: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwipeEndOutcome {
    Committed { target_ws: usize, by_flick: bool },
    Cancelled { stay_ws: usize },
}

impl SwipeGestureState {
    pub fn begin(&mut self, current_ws: usize) {
        self.active = true;
        self.start_ws = current_ws;
        self.raw_dx = 0.0;
        self.visual_offset = 0.0;
        self.velocity_px_s = 0.0;
        self.damped_boundary = false;
    }

    /// Positive `dx` swipes toward previous workspace (left); negative `dx`
    /// swipes toward next workspace (right).
    pub fn update(
        &mut self,
        dx: f32,
        velocity_px_s: f32,
        has_left: bool,
        has_right: bool,
    ) {
        if !self.active {
            return;
        }
        self.raw_dx = dx;
        self.velocity_px_s = velocity_px_s;
        let blocked = (dx > 0.0 && !has_left) || (dx < 0.0 && !has_right);
        self.damped_boundary = blocked;
        self.visual_offset = if blocked {
            dx * SWIPE_EDGE_DAMPING
        } else {
            dx
        };
    }

    pub fn end(
        &mut self,
        viewport_w: f32,
        left_ws: Option<usize>,
        right_ws: Option<usize>,
    ) -> SwipeEndOutcome {
        self.active = false;
        let threshold_px = viewport_w.max(320.0) * SWIPE_COMMIT_RATIO;
        let by_distance = self.raw_dx.abs() >= threshold_px;
        let by_flick = self.velocity_px_s.abs() >= SWIPE_FLICK_VELOCITY_PX_S
            && self.raw_dx.signum() == self.velocity_px_s.signum();
        let target = if self.raw_dx < 0.0 {
            right_ws
        } else if self.raw_dx > 0.0 {
            left_ws
        } else {
            None
        };
        let stay = self.start_ws;
        self.raw_dx = 0.0;
        self.visual_offset = 0.0;
        self.velocity_px_s = 0.0;
        self.damped_boundary = false;
        if (by_distance || by_flick) && target.is_some() {
            SwipeEndOutcome::Committed {
                target_ws: target.unwrap(),
                by_flick: !by_distance && by_flick,
            }
        } else {
            SwipeEndOutcome::Cancelled { stay_ws: stay }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    WindowSwitch,
    WorkspaceSwitch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DegradeTier {
    Full,
    NoBlurParallax,
    ShortFade,
    InstantNoPreview,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransitionState {
    pub active_id: u64,
    pub kind: Option<TransitionKind>,
    pub from_ws: usize,
    pub to_ws: usize,
    pub target_slot: Option<u64>,
    pub progress: f32,
    pub duration_ms: u32,
    pub reduced_motion: bool,
    pub degrade: DegradeTier,
    pub stale_completions_ignored: u64,
}

impl Default for TransitionState {
    fn default() -> Self {
        Self {
            active_id: 0,
            kind: None,
            from_ws: 1,
            to_ws: 1,
            target_slot: None,
            progress: 1.0,
            duration_ms: 0,
            reduced_motion: false,
            degrade: DegradeTier::Full,
            stale_completions_ignored: 0,
        }
    }
}

impl TransitionState {
    pub fn planned_duration_ms(&self, kind: TransitionKind) -> u32 {
        if self.degrade == DegradeTier::InstantNoPreview {
            return 0;
        }
        if self.reduced_motion || self.degrade == DegradeTier::ShortFade {
            return REDUCED_MOTION_FADE_MS;
        }
        match kind {
            TransitionKind::WindowSwitch => WINDOW_SWITCH_NORMAL_MS,
            TransitionKind::WorkspaceSwitch => WORKSPACE_SWITCH_NORMAL_MS,
        }
    }

    /// Start or interrupt an in-flight transition from its current progress,
    /// keeping ONLY the latest committed target (§5.4 / §5.5).
    pub fn start(
        &mut self,
        kind: TransitionKind,
        from_ws: usize,
        to_ws: usize,
        target_slot: Option<u64>,
    ) -> u64 {
        let interrupted_reverse = self.kind.is_some() && self.progress < 1.0 && self.to_ws == from_ws;
        self.active_id += 1;
        self.kind = Some(kind);
        self.from_ws = from_ws;
        self.to_ws = to_ws;
        self.target_slot = target_slot;
        self.duration_ms = self.planned_duration_ms(kind);
        self.progress = if self.duration_ms == 0 {
            1.0
        } else if interrupted_reverse {
            // Take over smoothly from current remaining progress on reversal.
            (1.0 - self.progress).clamp(0.0, 0.95)
        } else {
            0.0
        };
        self.active_id
    }

    pub fn advance(&mut self, dt_ms: f32) -> bool {
        if self.kind.is_none() || self.progress >= 1.0 {
            return false;
        }
        if self.duration_ms == 0 {
            self.progress = 1.0;
            return true;
        }
        self.progress = (self.progress + dt_ms / self.duration_ms as f32).min(1.0);
        true
    }

    /// Animation completion callback: MUST NEVER restore old focus or touch a
    /// newer transition (§5.5).
    pub fn complete_callback(&mut self, transition_id: u64) -> bool {
        if transition_id != self.active_id {
            self.stale_completions_ignored += 1;
            return false;
        }
        self.progress = 1.0;
        self.kind = None;
        true
    }

    /// Progressive degradation ladder when frame drops occur (§5.5).
    pub fn degrade_step(&mut self) -> DegradeTier {
        self.degrade = match self.degrade {
            DegradeTier::Full => DegradeTier::NoBlurParallax,
            DegradeTier::NoBlurParallax => DegradeTier::ShortFade,
            DegradeTier::ShortFade | DegradeTier::InstantNoPreview => DegradeTier::InstantNoPreview,
        };
        self.degrade
    }

    pub fn blur_and_parallax_enabled(&self) -> bool {
        self.degrade == DegradeTier::Full && !self.reduced_motion
    }
}

// ---------------------------------------------------------------------------
// 6. Monotonic Switch Timing Telemetry & Audit (AC-04 / V-04)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwitchSample {
    pub seq: u64,
    pub window_count: usize,
    pub direction: String, // "forward" | "backward" | "roundtrip"
    pub profile: String,   // "warm" | "cold" | "remote" | "low_power"
    pub no_cull: bool,
    pub t_input_ms: f64,
    pub t_first_compose_ms: f64,
    pub t_present_ms: f64,
    pub t_target_key_ready_ms: f64,
    pub frame_interval_ms: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SampleAuditError {
    OutOfOrderTimestamp { seq: u64, field: String },
    MissingSequence { expected: u64, found: u64 },
    NegativeDuration { seq: u64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwitchMetricsSummary {
    pub count: usize,
    pub input_to_visible_p50_ms: f64,
    pub input_to_visible_p95_ms: f64,
    pub input_to_visible_p99_ms: f64,
    pub confirm_to_key_ready_p50_ms: f64,
    pub confirm_to_key_ready_p95_ms: f64,
    pub confirm_to_key_ready_p99_ms: f64,
    pub frame_interval_p50_ms: f64,
    pub frame_interval_p95_ms: f64,
    pub frame_interval_p99_ms: f64,
    pub over_2x_60hz_ratio: f64,
    pub over_2x_120hz_ratio: f64,
    pub ac04_warm_60hz_pass: bool,
}

pub fn validate_switch_samples(samples: &[SwitchSample]) -> Result<(), SampleAuditError> {
    let mut prev_seq = 0u64;
    let mut prev_input_ms = -1.0f64;
    for s in samples {
        let expected = prev_seq + 1;
        if s.seq != expected {
            return Err(SampleAuditError::MissingSequence {
                expected,
                found: s.seq,
            });
        }
        prev_seq = s.seq;
        if s.t_input_ms < prev_input_ms {
            return Err(SampleAuditError::OutOfOrderTimestamp {
                seq: s.seq,
                field: "t_input_ms".into(),
            });
        }
        prev_input_ms = s.t_input_ms;
        if s.t_first_compose_ms < s.t_input_ms {
            return Err(SampleAuditError::OutOfOrderTimestamp {
                seq: s.seq,
                field: "t_first_compose_ms".into(),
            });
        }
        if s.t_present_ms < s.t_first_compose_ms {
            return Err(SampleAuditError::OutOfOrderTimestamp {
                seq: s.seq,
                field: "t_present_ms".into(),
            });
        }
        if s.t_target_key_ready_ms < s.t_present_ms {
            return Err(SampleAuditError::OutOfOrderTimestamp {
                seq: s.seq,
                field: "t_target_key_ready_ms".into(),
            });
        }
        if s.frame_interval_ms < 0.0 {
            return Err(SampleAuditError::NegativeDuration { seq: s.seq });
        }
    }
    Ok(())
}

pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = (((sorted.len() as f64) * p).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[idx]
}

pub fn summarize_switch_samples(samples: &[SwitchSample]) -> SwitchMetricsSummary {
    let n = samples.len();
    if n == 0 {
        return SwitchMetricsSummary {
            count: 0,
            input_to_visible_p50_ms: 0.0,
            input_to_visible_p95_ms: 0.0,
            input_to_visible_p99_ms: 0.0,
            confirm_to_key_ready_p50_ms: 0.0,
            confirm_to_key_ready_p95_ms: 0.0,
            confirm_to_key_ready_p99_ms: 0.0,
            frame_interval_p50_ms: 0.0,
            frame_interval_p95_ms: 0.0,
            frame_interval_p99_ms: 0.0,
            over_2x_60hz_ratio: 0.0,
            over_2x_120hz_ratio: 0.0,
            ac04_warm_60hz_pass: false,
        };
    }
    let mut vis: Vec<f64> = samples.iter().map(|s| s.t_present_ms - s.t_input_ms).collect();
    let mut key: Vec<f64> = samples
        .iter()
        .map(|s| s.t_target_key_ready_ms - s.t_input_ms)
        .collect();
    let mut fi: Vec<f64> = samples.iter().map(|s| s.frame_interval_ms).collect();
    vis.sort_by(|a, b| a.total_cmp(b));
    key.sort_by(|a, b| a.total_cmp(b));
    fi.sort_by(|a, b| a.total_cmp(b));

    let over_60 = fi.iter().filter(|&&x| x > 33.4).count() as f64 / n as f64;
    let over_120 = fi.iter().filter(|&&x| x > 16.6).count() as f64 / n as f64;
    let vis_p95 = percentile(&vis, 0.95);
    let key_p95 = percentile(&key, 0.95);
    SwitchMetricsSummary {
        count: n,
        input_to_visible_p50_ms: percentile(&vis, 0.50),
        input_to_visible_p95_ms: vis_p95,
        input_to_visible_p99_ms: percentile(&vis, 0.99),
        confirm_to_key_ready_p50_ms: percentile(&key, 0.50),
        confirm_to_key_ready_p95_ms: key_p95,
        confirm_to_key_ready_p99_ms: percentile(&key, 0.99),
        frame_interval_p50_ms: percentile(&fi, 0.50),
        frame_interval_p95_ms: percentile(&fi, 0.95),
        frame_interval_p99_ms: percentile(&fi, 0.99),
        over_2x_60hz_ratio: over_60,
        over_2x_120hz_ratio: over_120,
        ac04_warm_60hz_pass: vis_p95 <= 50.0 && key_p95 <= 120.0 && over_60 < 0.01,
    }
}

fn write_json_atomic<T: Serialize>(path: &Path, val: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    let bytes = serde_json::to_vec_pretty(val).map_err(|e| e.to_string())?;
    fs::write(&tmp, bytes).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("rename {}: {e}", path.display()))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// 7. Unit Tests (V-01..V-04 / AC-01..AC-04)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_win(slot: u64, app: &str, doc: &str, ws: usize) -> WindowMeta {
        WindowMeta {
            slot,
            generation: 0,
            app_id: app.into(),
            doc_title: doc.into(),
            icon: "app-window".into(),
            workspace_id: ws,
            rect: RectF::new(40.0, 40.0, 640.0, 480.0),
            floating_rect: Some(RectF::new(40.0, 40.0, 640.0, 480.0)),
            tile_state: TileState::Floating,
            minimized: false,
            focused: false,
            unsaved: false,
            all_workspaces: false,
            private: false,
            has_thumbnail: true,
            single_instance: app != "015-notes",
            trusted_modal_open: false,
            alive: true,
        }
    }

    #[test]
    fn v01_workspaces_lifecycle_duplicate_delete_restore_and_privacy() {
        let dir = std::env::temp_dir().join(format!("ux04-v01-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = dir.join("desktop-workspaces.json");

        let mut reg = WorkspaceRegistry::open(Some(store.clone()));
        assert_eq!(reg.doc.workspaces.len(), 1);
        // Last workspace cannot be deleted
        assert_eq!(reg.plan_delete(1, &[]), DeleteWorkspacePlan::LastWorkspaceBlocked);

        // Create Work + Leisure workspaces, rename, icon, reorder, DND pref
        let ws_work = reg.create_workspace(WorkspaceTemplate::Work, Some("开发工作区"));
        let ws_leis = reg.create_workspace(WorkspaceTemplate::Leisure, None);
        assert!(reg.rename(ws_leis, "影音休闲"));
        assert!(reg.set_icon(ws_work, "code"));
        assert!(reg.set_dnd_pref(ws_work, "dnd"));
        assert!(reg.reorder(ws_work, 0));
        assert_eq!(reg.doc.workspaces[0].id, ws_work);

        // Duplicate copies layout only (no windows cloned)
        let dup_id = reg.duplicate_layout_only(ws_work).expect("duplicate");
        assert_eq!(reg.meta(dup_id).unwrap().layout_mode, LayoutMode::MasterStack);
        assert_eq!(reg.meta(dup_id).unwrap().dnd_pref, "dnd");

        // Delete non-empty workspace: plan -> cancel -> plan -> confirm migrates all windows
        let plan = reg.plan_delete(ws_work, &[10, 11]);
        assert!(matches!(
            plan,
            DeleteWorkspacePlan::ConfirmMigrate { workspace_id, ref window_slots, .. }
            if workspace_id == ws_work && window_slots == &[10, 11]
        ));
        assert!(reg.cancel_delete());
        assert!(reg.meta(ws_work).is_some());

        let _ = reg.plan_delete(ws_work, &[10, 11]);
        let (deleted, target, moved) = reg.confirm_delete().expect("confirm delete");
        assert_eq!(deleted, ws_work);
        assert_ne!(target, ws_work);
        assert_eq!(moved, vec![10, 11]);
        assert!(reg.meta(ws_work).is_none());

        // Capture session windows: private window strictly excluded!
        let mut w_pub = mk_win(10, "015-notes", "Plan.md", target);
        w_pub.focused = true;
        let mut w_priv = mk_win(12, "auto-scape", "Private Tab", target);
        w_priv.private = true;
        reg.capture_session_windows(&[w_pub, w_priv], target);
        assert_eq!(reg.doc.approved_windows.len(), 1);
        assert_eq!(reg.doc.private_windows_excluded, 1);

        // Cold restart reloads persisted state & private window is absent on disk
        let raw = fs::read_to_string(&store).unwrap();
        assert!(!raw.contains("Private Tab"));
        let mut reloaded = WorkspaceRegistry::open(Some(store.clone()));
        assert_eq!(reloaded.doc.approved_windows.len(), 1);
        assert_eq!(
            reloaded.restore_item("rst-auto-scape-12", |_| Ok(99)),
            RestoreItemStatus::RejectedPrivate
        );
        // Per-item restore failure + explicit retry succeeds
        let fail = reloaded.restore_item("rst-015-notes-10", |_| Err("timeout".into()));
        assert!(matches!(fail, RestoreItemStatus::Failed { retries: 1, .. }));
        let ok = reloaded.restore_item("rst-015-notes-10", |_| Ok(42));
        assert_eq!(ok, RestoreItemStatus::Restored { slot: 42 });

        // Corrupt store recovery quarantines bad file and restores safe default
        fs::write(&store, "{broken json").unwrap();
        let recovered = WorkspaceRegistry::open(Some(store));
        assert!(recovered.corrupt_recovered);
        assert_eq!(recovered.doc.workspaces.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn v02_switcher_multidoc_stale_generation_and_guards() {
        let mut wm = WindowManagerState::default();
        // True multi-doc app: two 015-notes windows with same/distinct doc names
        let (s1, g1) = wm.open_window(mk_win(1, "015-notes", "Draft.md", 1));
        let mut w2 = mk_win(2, "015-notes", "Draft.md", 1);
        w2.unsaved = true;
        let (s2, g2) = wm.open_window(w2);
        let (s3, _g3) = wm.open_window(mk_win(3, "011-calculator", "Calculator", 1));
        assert_eq!(wm.taskbar_order, vec![s1, s2, s3]);

        // Summon switcher: freezes MRU [3, 2, 1], preselects index 1 (slot 2)
        let sw = wm.summon_switcher(1).unwrap();
        assert_eq!(sw.entries.len(), 3);
        assert_eq!(sw.entries[1].slot, s2);
        assert!(sw.entries[1].display_title.contains("●"));
        assert_eq!(sw.focus_commits_during_preview, 0);

        // Opening a new window during preview MUST NOT cut into frozen list
        let (_s4, _g4) = wm.open_window(mk_win(4, "012-clock", "Clock", 1));
        assert_eq!(wm.switcher.as_ref().unwrap().entries.len(), 3);

        // Preview step + Esc leaves MRU untouched
        let mru_before = wm.mru_for_workspace(1);
        wm.switcher_step(true);
        assert!(wm.cancel_switcher());
        assert_eq!(wm.mru_for_workspace(1), mru_before);
        assert_eq!(wm.mru_commit_count, 0);

        // Unsaved close guard blocks silent close until confirmed
        assert!(matches!(
            wm.close_window(s2, false),
            CloseWindowOutcome::BlockedUnsavedConfirm { slot, .. } if slot == s2
        ));
        assert_eq!(wm.close_window(s2, true), CloseWindowOutcome::Closed { slot: s2 });

        // Injecting closed slot's stale generation into confirm is rejected with 0 effect!
        wm.summon_switcher(1);
        assert_eq!(
            wm.confirm_switcher(Some((s2, g2))),
            SwitcherConfirmResult::SkippedDeadOrStale
        );
        assert_eq!(wm.stale_confirm_rejects, 1);

        // Single-instance vs multi-instance & pin-all-workspaces
        assert!(wm.set_all_workspaces(s3, true));
        assert!(wm.mru_for_workspace(2).contains(&s3));
        assert_eq!(
            wm.activate_app("011-calculator", 2, true, false, false),
            ActivateAppDirective::FocusExisting { slot: s3, workspace_id: 1 }
        );
        assert_eq!(
            wm.activate_app("015-notes", 2, false, false, true),
            ActivateAppDirective::OpenNewInstance { app_id: "015-notes".into(), workspace_id: 2 }
        );

        // Taskbar click on focused front window minimizes it without reordering taskbar
        let _ = wm.click_taskbar_item(s1, 1);
        let order_before = wm.taskbar_order.clone();
        assert_eq!(
            wm.click_taskbar_item(s1, 1),
            TaskbarClickOutcome::MinimizedFront { slot: s1 }
        );
        assert_eq!(wm.taskbar_order, order_before);
        let _ = g1;
    }

    #[test]
    fn v03_launcher_tiling_snap_grab_restore_and_gestures() {
        // Launcher bilingual search + actions + settings + zero-result query preserved + coalescing
        let mut l = LauncherSearchEngine::with_defaults();
        assert!(l.search("便笺").iter().any(|e| e.id == "015-notes"));
        assert!(l.search("Grid").iter().any(|e| e.id == "action:layout_grid"));
        assert!(l.search("壁纸").iter().any(|e| e.id == "setting:wallpaper"));
        assert!(l.search("zzz_no_match").is_empty());
        assert_eq!(l.last_query, "zzz_no_match");
        assert!(l.can_open_new_instance("015-notes"));
        assert!(!l.can_open_new_instance("011-calculator"));
        assert_eq!(
            l.request_cold_launch("015-notes"),
            ColdLaunchDecision::Started { id: "015-notes".into() }
        );
        assert_eq!(
            l.request_cold_launch("015-notes"),
            ColdLaunchDecision::CoalescedPending { id: "015-notes".into() }
        );
        assert_eq!(
            l.on_launch_timeout_retry("015-notes"),
            ColdLaunchDecision::RetriedOnce { id: "015-notes".into() }
        );
        assert_eq!(
            l.on_launch_timeout_retry("015-notes"),
            ColdLaunchDecision::RetryExhausted { id: "015-notes".into() }
        );

        // Tiling & edge snap + grab-point restore
        let area = RectF::new(0.0, 0.0, 1280.0, 744.0);
        let grid = compute_tiling_rects(area, &[1, 2, 3, 4], LayoutMode::Grid, 0.55);
        assert_eq!(grid.len(), 4);
        assert!(grid[0].1.x + grid[0].1.width <= grid[1].1.x);
        let ms = compute_tiling_rects(area, &[1, 2, 3], LayoutMode::MasterStack, 0.6);
        assert_eq!(ms.len(), 3);
        assert!(ms[0].1.width > ms[1].1.width);
        assert_eq!(detect_snap_zone(area, 4.0, 200.0), Some(SnapZone::LeftHalf));
        assert_eq!(detect_snap_zone(area, 1276.0, 200.0), Some(SnapZone::RightHalf));
        assert_eq!(detect_snap_zone(area, 640.0, 4.0), Some(SnapZone::Maximize));
        let left = compute_snap_rect(area, SnapZone::LeftHalf);
        assert_eq!(left.width, 640.0);
        let (restored, dx, _dy) =
            grab_restore_rect(area, RectF::new(100.0, 80.0, 600.0, 400.0), 640.0, 14.0, area);
        assert_eq!(restored.width, 600.0);
        assert!((dx - 300.0).abs() <= 2.0);

        // 3-finger swipe: slow below 30% cancels, above 30% commits, flick commits, edge dampens
        let mut g = SwipeGestureState::default();
        g.begin(1);
        g.update(-200.0, -100.0, false, true); // 15.6% < 30%
        assert_eq!(g.end(1280.0, None, Some(2)), SwipeEndOutcome::Cancelled { stay_ws: 1 });

        g.begin(1);
        g.update(-420.0, -120.0, false, true); // 32.8% >= 30%
        assert_eq!(
            g.end(1280.0, None, Some(2)),
            SwipeEndOutcome::Committed { target_ws: 2, by_flick: false }
        );

        g.begin(1);
        g.update(-120.0, -800.0, false, true); // fast flick >= 650 px/s
        assert_eq!(
            g.end(1280.0, None, Some(2)),
            SwipeEndOutcome::Committed { target_ws: 2, by_flick: true }
        );

        g.begin(1);
        g.update(200.0, 100.0, false, true); // left boundary damped
        assert!(g.damped_boundary);
        assert!((g.visual_offset - 56.0).abs() < 0.1);
    }

    #[test]
    fn v04_motion_interrupt_degrade_and_switch_metrics_audit() {
        let mut tr = TransitionState::default();
        assert!((90..=120).contains(&tr.planned_duration_ms(TransitionKind::WindowSwitch)));
        assert!((180..=240).contains(&tr.planned_duration_ms(TransitionKind::WorkspaceSwitch)));

        let id1 = tr.start(TransitionKind::WorkspaceSwitch, 1, 2, Some(10));
        tr.advance(105.0); // 50% progress
        let id2 = tr.start(TransitionKind::WorkspaceSwitch, 2, 1, Some(11)); // interrupt reverse!
        assert!(tr.progress >= 0.45 && tr.progress <= 0.55);
        // Stale completion from id1 MUST NOT touch id2
        assert!(!tr.complete_callback(id1));
        assert_eq!(tr.stale_completions_ignored, 1);
        assert!(tr.complete_callback(id2));

        // Reduced motion <= 80ms; degradation drops blur/parallax first
        tr.reduced_motion = true;
        assert!(tr.planned_duration_ms(TransitionKind::WorkspaceSwitch) <= 80);
        assert!(!tr.blur_and_parallax_enabled());
        tr.reduced_motion = false;
        assert_eq!(tr.degrade_step(), DegradeTier::NoBlurParallax);
        assert!(!tr.blur_and_parallax_enabled());
        assert_eq!(tr.degrade_step(), DegradeTier::ShortFade);
        assert_eq!(tr.degrade_step(), DegradeTier::InstantNoPreview);
        assert_eq!(tr.planned_duration_ms(TransitionKind::WorkspaceSwitch), 0);

        // Monotonic sample audit detects out-of-order & missing samples
        let mut samples = Vec::new();
        for i in 1..=100u64 {
            let base = i as f64 * 20.0;
            samples.push(SwitchSample {
                seq: i,
                window_count: 4,
                direction: "forward".into(),
                profile: "warm".into(),
                no_cull: false,
                t_input_ms: base,
                t_first_compose_ms: base + 4.0,
                t_present_ms: base + 12.0,
                t_target_key_ready_ms: base + 18.0,
                frame_interval_ms: 16.6,
            });
        }
        assert!(validate_switch_samples(&samples).is_ok());
        let sum = summarize_switch_samples(&samples);
        assert!(sum.ac04_warm_60hz_pass);

        let mut bad_order = samples.clone();
        bad_order[5].t_present_ms = bad_order[5].t_first_compose_ms - 1.0;
        assert!(matches!(
            validate_switch_samples(&bad_order),
            Err(SampleAuditError::OutOfOrderTimestamp { seq: 6, .. })
        ));
        let mut missing = samples;
        missing.remove(10);
        assert!(matches!(
            validate_switch_samples(&missing),
            Err(SampleAuditError::MissingSequence { expected: 11, found: 12 })
        ));
    }
}
