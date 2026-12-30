//! PLAN-119 (UX-03): Live host-side bridge for interactive desktop widgets
//! (`012-clock`, `013-todo`, `020-music-player`, `025-sys-monitor`), Activity
//! Island chrome, occlusion/workspace visibility gating, z-order-accurate
//! hit-testing, and `[ux-widget]` / `[ux-island]` trace lines.

use super::*;
use crate::ui::desktop_layout::{
    self, DesktopObject, GridMetrics, ObjectConfig, ObjectKind, Placement, SpanBounds,
};
use crate::ui::desktop_widgets::{
    self, IslandPresentation, MiniViewDescriptor, OpenOrPromoteAction, ViewSurface, WidgetHub,
    MINI_PROTOCOL_VERSION,
};
use std::collections::BTreeSet;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const DOUBLE_CLICK_MS: u128 = 450;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WidgetHit {
    Action(String, String, Option<String>),
    Open(String),
    Retry(String),
    BlankConsumed(String),
}

pub(super) struct DesktopWidgetsHost {
    pub(super) hub: WidgetHub,
    pub(super) descriptors: Vec<MiniViewDescriptor>,
    pub(super) rejected_sources: Vec<(String, String)>,
    pub(super) last_tick: Instant,
    pub(super) req_seq: u64,
    pub(super) visible_on_desktop: bool,
    last_blank_click: Option<(String, Instant)>,
}

impl DesktopWidgetsHost {
    pub(super) fn boot(
        registry: &[AppRegistryEntry],
        dark_theme: bool,
        workspace_id: usize,
        fullscreen: bool,
    ) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        // F-01: Use real system local timezone offset (never hardcoded UTC+8).
        let tz_offset = desktop_widgets::local_tz_offset_secs();
        let todo_path = resolve_todo_store_path();
        if let Some(ref p) = todo_path {
            std::env::set_var("AUTO_TODO_WORK_ITEMS_FILE", p);
            if let Some(dir) = p.parent() {
                let music_session = dir.join("music-session.json");
                std::env::set_var("AUTO_MUSIC_SESSION_FILE", &music_session);
            }
        }
        let mut hub = WidgetHub::new(todo_path, now, tz_offset);
        hub.island.flags.fullscreen = fullscreen;

        let reg_ids: BTreeSet<String> = registry.iter().map(|e| e.id.clone()).collect();
        let mut descriptors = Vec::new();
        let mut rejected_sources = Vec::new();

        for entry in registry {
            if !matches!(
                entry.id.as_str(),
                "012-clock" | "013-todo" | "020-music-player" | "025-sys-monitor"
            ) {
                continue;
            }
            match desktop_widgets::validate_mini_view_source(
                &entry.id,
                &reg_ids,
                &entry.entry,
                MINI_PROTOCOL_VERSION,
                true,
            ) {
                Ok(desc) => {
                    hub.mount_view(
                        &format!("desk:{}", desc.app_id),
                        &desc.app_id,
                        ViewSurface::DesktopWidget,
                        workspace_id,
                        dark_theme,
                    );
                    descriptors.push(desc);
                }
                Err(reason) => {
                    rejected_sources.push((entry.id.clone(), format!("{reason:?}")));
                }
            }
        }

        // Fallback descriptors for headless unit tests when registry is empty.
        if descriptors.is_empty() && registry.is_empty() {
            for (app_id, title, tab, span_w) in [
                ("012-clock", "时钟", "main", 3usize),
                ("013-todo", "待办", "main", 3usize),
                ("020-music-player", "音乐", "main", 2usize),
                ("025-sys-monitor", "系统监视器", "system", 2usize),
            ] {
                hub.mount_view(
                    &format!("desk:{app_id}"),
                    app_id,
                    ViewSurface::DesktopWidget,
                    workspace_id,
                    dark_theme,
                );
                descriptors.push(MiniViewDescriptor {
                    app_id: app_id.into(),
                    title: title.into(),
                    tab: tab.into(),
                    span_w,
                    span_h: 2,
                    protocol_version: MINI_PROTOCOL_VERSION,
                    source_path: PathBuf::new(),
                    declared_actions: Vec::new(),
                    backend_available: true,
                });
            }
        }

        descriptors.sort_by(|a, b| a.app_id.cmp(&b.app_id));
        eprintln!(
            "[session] live mini widgets validated: {} (rejected={})",
            descriptors.len(),
            rejected_sources.len()
        );

        Self {
            hub,
            descriptors,
            rejected_sources,
            last_tick: Instant::now(),
            req_seq: 1,
            visible_on_desktop: true,
            last_blank_click: None,
        }
    }

    pub(super) fn next_req_id(&mut self, prefix: &str) -> String {
        let id = format!("{prefix}-{}", self.req_seq);
        self.req_seq += 1;
        id
    }

    pub(super) fn on_tick(
        &mut self,
        active_ws: usize,
        dark_theme: bool,
        occluding_rects: &[iced::Rectangle],
        metrics: &GridMetrics,
        scale: f32,
        grid: &super::desktop_grid::DesktopGridState,
    ) -> bool {
        if self.last_tick.elapsed() < Duration::from_millis(1000) {
            return false;
        }
        self.last_tick = Instant::now();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        let rects = self.widget_rects_all(metrics, scale, grid);
        let mut any_changed = false;
        for (app_id, rect) in &rects {
            let occluded = !self.visible_on_desktop
                || occluding_rects
                    .iter()
                    .any(|w| rect_fully_covered(*rect, *w));
            let inst = format!("desk:{app_id}");
            if self
                .hub
                .sync_mount_visibility(&inst, active_ws, occluded, dark_theme)
            {
                any_changed = true;
            }
        }
        let rev_before = self.total_rev();
        self.hub.tick(now, 1, true);
        any_changed || self.total_rev() != rev_before
    }

    pub(super) fn sync_context(
        &mut self,
        active_ws: usize,
        dark_theme: bool,
        occluding_rects: &[iced::Rectangle],
        metrics: &GridMetrics,
        scale: f32,
        grid: &super::desktop_grid::DesktopGridState,
        trace: bool,
    ) {
        let rects = self.widget_rects_all(metrics, scale, grid);
        for (app_id, rect) in &rects {
            let occluded = !self.visible_on_desktop
                || occluding_rects
                    .iter()
                    .any(|w| rect_fully_covered(*rect, *w));
            let inst = format!("desk:{app_id}");
            self.hub
                .sync_mount_visibility(&inst, active_ws, occluded, dark_theme);
        }
        self.trace_widget("visibility_sync", "all", active_ws, trace);
    }

    pub(super) fn dispatch_widget_action(
        &mut self,
        app_id: &str,
        action: &str,
        arg: Option<&str>,
        active_ws: usize,
        trace: bool,
    ) {
        let inst = format!("desk:{app_id}");
        let mount_gen = self.hub.mounts.get(&inst).map_or(0, |m| m.mount_gen);
        let req_id = self.next_req_id("live");
        let receipt = self.hub.dispatch_action(
            if mount_gen > 0 { Some(&inst) } else { None },
            mount_gen,
            &req_id,
            app_id,
            action,
            arg,
            None,
        );
        self.trace_widget(
            &format!("action:{action}:{:?}", receipt.status),
            app_id,
            active_ws,
            trace,
        );
        if app_id == "020-music-player" || app_id == "012-clock" {
            self.trace_island("provider_action", active_ws, trace);
        }
    }

    pub(super) fn retry_disconnected(&mut self, app_id: &str, active_ws: usize, trace: bool) {
        let inst = format!("desk:{app_id}");
        self.hub.mark_disconnected(&inst, false);
        self.trace_widget("widget_retry", app_id, active_ws, trace);
    }

    pub(super) fn set_disconnected(
        &mut self,
        app_id: &str,
        disconnected: bool,
        active_ws: usize,
        trace: bool,
    ) {
        let inst = format!("desk:{app_id}");
        self.hub.mark_disconnected(&inst, disconnected);
        self.trace_widget(
            if disconnected {
                "widget_disconnected"
            } else {
                "widget_reconnected"
            },
            app_id,
            active_ws,
            trace,
        );
    }

    pub(super) fn unmount_widget(&mut self, app_id: &str, active_ws: usize, trace: bool) {
        let inst = format!("desk:{app_id}");
        if self.hub.unmount_view(&inst) {
            self.trace_widget("widget_unmount", app_id, active_ws, trace);
        }
    }

    pub(super) fn toggle_island(
        &mut self,
        focus_slot: Option<u64>,
        active_ws: usize,
        trace: bool,
    ) -> Option<u64> {
        let next = !self.hub.island.expanded;
        if next && self.hub.island.items.is_empty() {
            self.hub.island.idle_pinned = true;
        }
        let restored = self.hub.island.set_expanded(next, focus_slot);
        self.trace_island(
            if next {
                "island_expand"
            } else {
                "island_collapse"
            },
            active_ws,
            trace,
        );
        restored
    }

    pub(super) fn dismiss_island(&mut self, active_ws: usize, trace: bool) -> Option<u64> {
        if !self.hub.island.expanded {
            return None;
        }
        let restored = self.hub.island.dismiss();
        self.trace_island("island_dismiss", active_ws, trace);
        restored
    }

    pub(super) fn cycle_island(&mut self, forward: bool, active_ws: usize, trace: bool) {
        if self.hub.island.cycle_keyboard(forward).is_some() {
            self.trace_island("island_cycle", active_ws, trace);
        }
    }

    pub(super) fn set_privacy_flag(&mut self, flag: &str, on: bool, active_ws: usize, trace: bool) {
        match flag {
            "fullscreen" => self.hub.island.flags.fullscreen = on,
            "share" | "screen_sharing" => self.hub.island.flags.screen_sharing = on,
            "lock" | "locked" => self.hub.island.flags.locked = on,
            "reduced" | "reduced_motion" => self.hub.island.flags.reduced_motion = on,
            _ => return,
        }
        self.trace_island(&format!("island_privacy:{flag}:{on}"), active_ws, trace);
    }

    /// Copy active Activity Island provider onto the unified desktop grid.
    /// If no free 2×2 slot exists on the current sheet, guides user into edit
    /// mode with an explicit notice (§5.3).
    pub(super) fn copy_active_island_to_grid_live(
        &mut self,
        grid: &mut super::desktop_grid::DesktopGridState,
        ws_id: usize,
        wallpaper: &str,
        trace: bool,
    ) -> desktop_widgets::CopyToGridResult {
        let Some(active_id) = self.hub.island.selected_id.clone() else {
            return desktop_widgets::CopyToGridResult::NoActiveActivity;
        };
        let Some(provider_id) = self
            .hub
            .island
            .items
            .iter()
            .find(|i| i.id == active_id)
            .map(|i| i.task_identity.provider_id.clone())
        else {
            return desktop_widgets::CopyToGridResult::NoActiveActivity;
        };
        let cols = grid.metrics.cols;
        let rows = grid.metrics.rows;
        let key = grid.active_key(ws_id, wallpaper);
        let sheet_key = key.encode();
        let free_pos = grid.doc.sheets.get(&sheet_key).and_then(|sheet| {
            if cols < 2 || rows < 2 {
                return None;
            }
            for r in 0..=rows - 2 {
                for c in 0..=cols - 2 {
                    let overlaps = sheet.placements.iter().any(|p| {
                        c < p.col + p.w && c + 2 > p.col && r < p.row + p.h && r + 2 > p.row
                    });
                    if !overlaps {
                        return Some((c, r));
                    }
                }
            }
            None
        });

        let result = self.hub.copy_active_island_to_grid(free_pos.is_some());
        match (result, free_pos) {
            (desktop_widgets::CopyToGridResult::Copied, Some((c, r))) => {
                let mut cand = grid.doc.clone();
                let oid = format!("widget:{provider_id}:island-copy");
                cand.objects.insert(
                    oid.clone(),
                    DesktopObject {
                        id: oid.clone(),
                        kind: ObjectKind::Widget,
                        source_ref: provider_id.clone(),
                        instance_id: format!("inst-{oid}"),
                        config: ObjectConfig {
                            title: provider_id.clone(),
                            bounds: SpanBounds {
                                min_w: 2,
                                min_h: 2,
                                pref_w: 2,
                                pref_h: 2,
                                max_w: 3,
                                max_h: 2,
                            },
                            ..Default::default()
                        },
                        grant_ref: None,
                        all_workspaces: false,
                    },
                );
                if let Some(sheet) = cand.sheets.get_mut(&sheet_key) {
                    if let Some(existing) = sheet.placements.iter_mut().find(|p| p.object_id == oid) {
                        existing.col = c;
                        existing.row = r;
                    } else {
                        sheet.placements.push(Placement {
                            object_id: oid,
                            col: c,
                            row: r,
                            w: 2,
                            h: 2,
                            locked: false,
                            collapsed: false,
                        });
                    }
                }
                if let Some(store) = grid.store.as_ref() {
                    if let Ok(saved) =
                        store.save_checked(&grid.doc, &cand, desktop_layout::WriteFault::None)
                    {
                        grid.doc = saved;
                    }
                } else {
                    grid.doc = cand;
                }
                grid.refresh_adapted(ws_id, wallpaper);
                self.trace_island("island_copy_to_grid", ws_id, trace);
            }
            (desktop_widgets::CopyToGridResult::GridFullGuideEdit, _) => {
                grid.notice = Some("桌面网格已满，请先整理桌面或释放空位后再钉入小组件".into());
                grid.enter_edit(ws_id, wallpaper, trace);
                self.trace_island("island_copy_grid_full_guide", ws_id, trace);
            }
            _ => {}
        }
        result
    }

    pub(super) fn dispatch_island_action(
        &mut self,
        action_id: &str,
        active_ws: usize,
        trace: bool,
    ) {
        match action_id {
            "music:play_pause" => {
                self.dispatch_widget_action("020-music-player", "play_pause", None, active_ws, trace);
            }
            "music:prev_track" => {
                self.dispatch_widget_action("020-music-player", "prev_track", None, active_ws, trace);
            }
            "music:next_track" => {
                self.dispatch_widget_action("020-music-player", "next_track", None, active_ws, trace);
            }
            "clock:timer_toggle" => {
                self.dispatch_widget_action("012-clock", "timer_toggle", None, active_ws, trace);
            }
            "clock:timer_reset" => {
                self.dispatch_widget_action("012-clock", "timer_reset", None, active_ws, trace);
            }
            _ => {}
        }
    }

    pub(super) fn open_or_promote(&mut self, app_id: &str) -> OpenOrPromoteAction {
        self.hub.open_or_promote(app_id)
    }

    /// Z-order-accurate hit-testing for desktop widgets (§5.3: hit order
    /// matches layer order; windows above a widget strictly block clicks;
    /// inner action buttons take priority over blank-area double-click open).
    pub(super) fn hit_widget_button(
        &mut self,
        x: f32,
        y: f32,
        metrics: &GridMetrics,
        scale: f32,
        grid: &super::desktop_grid::DesktopGridState,
        occluding_rects: &[iced::Rectangle],
    ) -> Option<WidgetHit> {
        // Any visible application window covering (x, y) owns the click.
        if occluding_rects
            .iter()
            .any(|w| x >= w.x && x <= w.x + w.width && y >= w.y && y <= w.y + w.height)
        {
            return None;
        }
        let rects = self.widget_rects(metrics, scale, grid);
        for (app_id, r) in rects {
            if !(x >= r.x && x <= r.x + r.width && y >= r.y && y <= r.y + r.height) {
                continue;
            }
            let inst = format!("desk:{app_id}");
            let disconnected = self
                .hub
                .mounts
                .get(&inst)
                .map_or(false, |m| m.disconnected);
            let rx = x - r.x;
            let ry = y - r.y;

            if disconnected {
                if ry >= 52.0 {
                    return Some(WidgetHit::Retry(app_id));
                }
                return Some(WidgetHit::BlankConsumed(app_id));
            }

            // Top-right corner (open / promote main window button "↗")
            if rx >= r.width - 36.0 && ry <= 34.0 {
                self.last_blank_click = None;
                return Some(WidgetHit::Open(app_id));
            }
            match app_id.as_str() {
                "012-clock" => {
                    // Header row (y in 8..34): timer button sits right of "时钟" label (rx >= 46..r.width-36).
                    if ry <= 36.0 && rx >= 46.0 {
                        self.last_blank_click = None;
                        return Some(WidgetHit::Action(
                            "012-clock".into(),
                            "timer_toggle".into(),
                            None,
                        ));
                    }
                }
                "013-todo" => {
                    // Header row is fixed 28px + top padding 10px = 38px; each item row is 32px tall.
                    if ry >= 38.0 {
                        let idx = ((ry - 38.0) / 32.0).floor() as usize;
                        if idx < 3 {
                            if let Some(item) = self.hub.todo.doc.items.get(idx) {
                                self.last_blank_click = None;
                                return Some(WidgetHit::Action(
                                    "013-todo".into(),
                                    "toggle_done".into(),
                                    Some(item.id.clone()),
                                ));
                            }
                        }
                    }
                }
                "020-music-player" => {
                    // Bottom control row (height 44px): prev / play_pause / next
                    if ry >= r.height - 52.0 {
                        self.last_blank_click = None;
                        let third = r.width / 3.0;
                        let act = if rx < third {
                            "prev_track"
                        } else if rx < 2.0 * third {
                            "play_pause"
                        } else {
                            "next_track"
                        };
                        return Some(WidgetHit::Action(
                            "020-music-player".into(),
                            act.into(),
                            None,
                        ));
                    }
                }
                "025-sys-monitor" => {
                    if ry <= 36.0 && rx >= 72.0 {
                        self.last_blank_click = None;
                        return Some(WidgetHit::Action(
                            "025-sys-monitor".into(),
                            "refresh".into(),
                            None,
                        ));
                    }
                }
                _ => {}
            }

            // Blank area inside widget card: double-click opens/promotes window;
            // single-click is consumed so it never leaks to desktop icons beneath.
            let now = Instant::now();
            if let Some((ref prev_app, prev_t)) = self.last_blank_click {
                if prev_app == &app_id && now.duration_since(prev_t).as_millis() <= DOUBLE_CLICK_MS {
                    self.last_blank_click = None;
                    return Some(WidgetHit::Open(app_id));
                }
            }
            self.last_blank_click = Some((app_id.clone(), now));
            return Some(WidgetHit::BlankConsumed(app_id));
        }
        None
    }

    pub(super) fn island_contains(&self, x: f32, y: f32, viewport_w: f32) -> bool {
        let proj = self.hub.island.project();
        if matches!(
            proj.presentation,
            IslandPresentation::Hidden | IslandPresentation::TrayFolded
        ) {
            return false;
        }
        let w = proj.width_lpx as f32;
        let h = if proj.presentation == IslandPresentation::Expanded {
            124.0
        } else {
            proj.height_lpx as f32 + 12.0
        };
        let left = (viewport_w - w) * 0.5;
        x >= left && x <= left + w && y >= 4.0 && y <= 8.0 + h
    }

    /// All mounted widget rectangles (ignoring per-workspace visibility) used
    /// for occlusion / workspace sync bookkeeping.
    fn widget_rects_all(
        &self,
        metrics: &GridMetrics,
        scale: f32,
        grid: &super::desktop_grid::DesktopGridState,
    ) -> Vec<(String, iced::Rectangle)> {
        if metrics.cols == 0 || metrics.rows == 0 {
            return Vec::new();
        }
        let s = scale.max(0.5);
        let doc = grid.active_doc();
        let mut placed = Vec::new();
        let mut seen = BTreeSet::new();

        for p in &grid.adapted.visible {
            if let Some(obj) = doc.objects.get(&p.object_id) {
                if obj.kind == ObjectKind::Widget {
                    let phys = metrics.physical_rect(p.col, p.row, p.w, p.h, s);
                    let r = iced::Rectangle {
                        x: phys.left as f32 / s,
                        y: phys.top as f32 / s,
                        width: ((phys.right - phys.left) as f32 / s).max(1.0),
                        height: ((phys.bottom - phys.top) as f32 / s).max(1.0),
                    };
                    seen.insert(obj.source_ref.clone());
                    placed.push((obj.source_ref.clone(), r));
                }
            }
        }
        if !placed.is_empty() || doc.migrated_from_legacy {
            return placed;
        }

        let cols = metrics.cols;
        let rows = metrics.rows;
        let mut cur_row = 0usize;
        for desc in &self.descriptors {
            if seen.contains(&desc.app_id) {
                continue;
            }
            let w = desc.span_w.min(cols).max(1);
            let h = desc.span_h.min(rows).max(1);
            if cur_row + h > rows {
                break;
            }
            let col = cols.saturating_sub(w);
            let phys = metrics.physical_rect(col, cur_row, w, h, s);
            placed.push((
                desc.app_id.clone(),
                iced::Rectangle {
                    x: phys.left as f32 / s,
                    y: phys.top as f32 / s,
                    width: ((phys.right - phys.left) as f32 / s).max(1.0),
                    height: ((phys.bottom - phys.top) as f32 / s).max(1.0),
                },
            ));
            cur_row += h;
        }
        placed
    }

    /// Visible widget rectangles on the active workspace (F-03: filters out
    /// hidden/unmounted widgets so switching to another workspace does not
    /// render frozen workspace-1 widgets).
    pub(super) fn widget_rects(
        &self,
        metrics: &GridMetrics,
        scale: f32,
        grid: &super::desktop_grid::DesktopGridState,
    ) -> Vec<(String, iced::Rectangle)> {
        if !self.visible_on_desktop {
            return Vec::new();
        }
        self.widget_rects_all(metrics, scale, grid)
            .into_iter()
            .filter(|(app_id, _)| {
                let inst = format!("desk:{app_id}");
                self.hub.mounts.get(&inst).map_or(false, |m| m.visible)
            })
            .collect()
    }

    /// Render the 4 live interactive desktop widgets in the desktop layer
    /// (ABOVE wallpaper/icons and BELOW application windows — §5.3 / DEBT-024).
    /// Explicit fixed row heights align pixel-for-pixel with `hit_widget_button`.
    pub(super) fn desktop_widgets_view(
        &self,
        metrics: &GridMetrics,
        scale: f32,
        grid: &super::desktop_grid::DesktopGridState,
        dark: bool,
    ) -> Option<Element<'static, DesktopHostMsg>> {
        let rects = self.widget_rects(metrics, scale, grid);
        if rects.is_empty() {
            return None;
        }
        let card_bg = if dark {
            iced::Color::from_rgba8(14, 24, 34, 0.74)
        } else {
            iced::Color::from_rgba8(248, 250, 252, 0.88)
        };
        let border_col = if dark {
            iced::Color::from_rgba8(255, 255, 255, 0.16)
        } else {
            iced::Color::from_rgba8(15, 23, 42, 0.14)
        };
        let fg_primary = if dark {
            iced::Color::from_rgb8(244, 248, 252)
        } else {
            iced::Color::from_rgb8(15, 23, 42)
        };
        let fg_muted = if dark {
            iced::Color::from_rgb8(156, 182, 194)
        } else {
            iced::Color::from_rgb8(100, 116, 139)
        };
        let emerald = iced::Color::from_rgb8(52, 211, 153);
        let sky = iced::Color::from_rgb8(56, 189, 248);
        let indigo = iced::Color::from_rgb8(129, 140, 248);
        let amber = iced::Color::from_rgb8(251, 191, 36);
        let track_bg = if dark {
            iced::Color::from_rgba8(255, 255, 255, 0.11)
        } else {
            iced::Color::from_rgba8(15, 23, 42, 0.10)
        };
        let pill_bg = if dark {
            iced::Color::from_rgba8(255, 255, 255, 0.08)
        } else {
            iced::Color::from_rgba8(15, 23, 42, 0.07)
        };
        let progress_bar = |pct: f32, fill_color: iced::Color| -> Element<'static, DesktopHostMsg> {
            let p = pct.clamp(0.0, 100.0);
            let fill_portion = (p.round() as u16).max(if p > 0.5 { 2 } else { 0 }).min(100);
            let rem_portion = 100u16.saturating_sub(fill_portion);
            let mut bar = iced::widget::Row::new().width(Length::Fill).height(Length::Fixed(6.0));
            if fill_portion > 0 {
                bar = bar.push(
                    container(iced::widget::Space::new())
                        .width(Length::FillPortion(fill_portion))
                        .height(Length::Fixed(6.0))
                        .style(move |_: &iced::Theme| container::Style {
                            background: Some(fill_color.into()),
                            border: iced::Border {
                                radius: 999.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                );
            }
            if rem_portion > 0 {
                bar = bar.push(
                    iced::widget::Space::new().width(Length::FillPortion(rem_portion)),
                );
            }
            container(bar)
                .width(Length::Fill)
                .height(Length::Fixed(6.0))
                .style(move |_: &iced::Theme| container::Style {
                    background: Some(track_bg.into()),
                    border: iced::Border {
                        radius: 999.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .into()
        };

        let mut layers: Vec<Element<'static, DesktopHostMsg>> = Vec::new();
        for (app_id, rect) in rects {
            let inst = format!("desk:{app_id}");
            let disconnected = self
                .hub
                .mounts
                .get(&inst)
                .map_or(false, |m| m.disconnected);

            let content: Element<'static, DesktopHostMsg> = if disconnected {
                let updated = self
                    .hub
                    .mounts
                    .get(&inst)
                    .map_or(0, |m| m.last_updated_epoch_s);
                iced::widget::Column::new()
                    .spacing(6.0)
                    .push(iced::widget::text(format!("{app_id} · 连接断开")).size(12).color(fg_primary))
                    .push(iced::widget::text(format!("上次更新: {updated}")).size(10).color(fg_muted))
                    .push(
                        container(iced::widget::text("[重试]").size(11).color(emerald))
                            .height(Length::Fixed(28.0)),
                    )
                    .into()
            } else {
                match app_id.as_str() {
                    "012-clock" => {
                        let snap = self.hub.clock.snapshot();
                        let timer_lbl = if snap.timer_running {
                            format!(
                                "⏸ {:02}:{:02}",
                                snap.timer_remaining_s / 60,
                                snap.timer_remaining_s % 60
                            )
                        } else {
                            "⏱ 计时".to_string()
                        };
                        let timer_pill = container(
                            iced::widget::text(timer_lbl).size(10).color(emerald),
                        )
                        .padding(iced::Padding {
                            top: 2.0,
                            bottom: 2.0,
                            left: 7.0,
                            right: 7.0,
                        })
                        .style(move |_: &iced::Theme| container::Style {
                            background: Some(pill_bg.into()),
                            border: iced::Border {
                                radius: 999.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        });
                        iced::widget::Column::new()
                            .spacing(4.0)
                            .push(
                                container(
                                    iced::widget::Row::new()
                                        .spacing(8.0)
                                        .align_y(Alignment::Center)
                                        .push(iced::widget::text("时钟").size(11).color(fg_muted))
                                        .push(timer_pill)
                                        .push(iced::widget::Space::new().width(Length::Fill))
                                        .push(iced::widget::text("↗").size(11).color(fg_muted)),
                                )
                                .height(Length::Fixed(24.0)),
                            )
                            .push(iced::widget::Space::new().height(Length::Fixed(4.0)))
                            .push(iced::widget::text(snap.time_hms).size(32).color(fg_primary))
                            .push(iced::widget::text(snap.date_label).size(12).color(fg_muted))
                            .into()
                    }
                    "013-todo" => {
                        let rem = self.hub.todo.incomplete_count();
                        let badge = container(
                            iced::widget::text(format!("{rem} 待完成")).size(10).color(indigo),
                        )
                        .padding(iced::Padding {
                            top: 2.0,
                            bottom: 2.0,
                            left: 7.0,
                            right: 7.0,
                        })
                        .style(move |_: &iced::Theme| container::Style {
                            background: Some(iced::Color::from_rgba8(129, 140, 248, 0.16).into()),
                            border: iced::Border {
                                radius: 999.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        });
                        let mut col = iced::widget::Column::new().spacing(0.0).push(
                            container(
                                iced::widget::Row::new()
                                    .spacing(6.0)
                                    .align_y(Alignment::Center)
                                    .push(iced::widget::text("今日待办").size(11).color(fg_muted))
                                    .push(badge)
                                    .push(iced::widget::Space::new().width(Length::Fill))
                                    .push(iced::widget::text("↗").size(11).color(fg_muted)),
                            )
                            .height(Length::Fixed(28.0)),
                        );
                        let dot_colors = [emerald, sky, amber];
                        for (idx, item) in self.hub.todo.doc.items.iter().take(3).enumerate() {
                            let mark = if item.done { "☑" } else { "○" };
                            let dot_col = if item.done { fg_muted } else { dot_colors[idx % dot_colors.len()] };
                            let row_el = iced::widget::Row::new()
                                .spacing(6.0)
                                .align_y(Alignment::Center)
                                .push(iced::widget::text(mark).size(11).color(dot_col))
                                .push(
                                    iced::widget::text(item.title.clone())
                                        .size(11)
                                        .color(if item.done { fg_muted } else { fg_primary }),
                                );
                            col = col.push(
                                container(row_el)
                                    .height(Length::Fixed(32.0))
                                    .align_y(iced::alignment::Vertical::Center),
                            );
                        }
                        col.into()
                    }
                    "020-music-player" => {
                        let snap = self.hub.music.snapshot();
                        let play_lbl = if snap.playing { "⏸" } else { "▶" };
                        let time_str = format!(
                            "{:02}:{:02} / {:02}:{:02}",
                            snap.position_s / 60,
                            snap.position_s % 60,
                            snap.duration_s / 60,
                            snap.duration_s % 60
                        );
                        let pct = if snap.duration_s > 0 {
                            (snap.position_s as f32 / snap.duration_s as f32 * 100.0).clamp(0.0, 100.0)
                        } else {
                            28.0
                        };
                        let cover = container(
                            iced::widget::text("♫").size(15).color(emerald),
                        )
                        .width(Length::Fixed(32.0))
                        .height(Length::Fixed(32.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(move |_: &iced::Theme| container::Style {
                            background: Some(iced::Color::from_rgba8(16, 185, 129, 0.22).into()),
                            border: iced::Border {
                                color: iced::Color::from_rgba8(52, 211, 153, 0.35),
                                width: 1.0,
                                radius: 8.0.into(),
                            },
                            ..Default::default()
                        });
                        let play_pill = container(
                            iced::widget::text(play_lbl).size(13).color(iced::Color::from_rgb8(12, 22, 30)),
                        )
                        .width(Length::Fixed(30.0))
                        .height(Length::Fixed(30.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(move |_: &iced::Theme| container::Style {
                            background: Some(fg_primary.into()),
                            border: iced::Border {
                                radius: 999.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        });
                        iced::widget::Column::new()
                            .spacing(5.0)
                            .push(
                                container(
                                    iced::widget::Row::new()
                                        .spacing(8.0)
                                        .align_y(Alignment::Center)
                                        .push(cover)
                                        .push(
                                            iced::widget::Column::new()
                                                .spacing(1.0)
                                                .push(iced::widget::text(snap.title).size(11).color(fg_primary))
                                                .push(iced::widget::text(snap.artist).size(10).color(fg_muted)),
                                        )
                                        .push(iced::widget::Space::new().width(Length::Fill))
                                        .push(iced::widget::text("↗").size(11).color(fg_muted)),
                                )
                                .height(Length::Fixed(34.0)),
                            )
                            .push(progress_bar(pct.max(12.0), emerald))
                            .push(iced::widget::text(time_str).size(9).color(fg_muted))
                            .push(iced::widget::Space::new().height(Length::Fill))
                            .push(
                                container(
                                    iced::widget::Row::new()
                                        .width(Length::Fill)
                                        .align_y(Alignment::Center)
                                        .push(
                                            container(iced::widget::text("⏮").size(13).color(fg_muted))
                                                .width(Length::Fill)
                                                .align_x(Alignment::Center),
                                        )
                                        .push(
                                            container(play_pill)
                                                .width(Length::Fill)
                                                .align_x(Alignment::Center),
                                        )
                                        .push(
                                            container(iced::widget::text("⏭").size(13).color(fg_muted))
                                                .width(Length::Fill)
                                                .align_x(Alignment::Center),
                                        ),
                                )
                                .height(Length::Fixed(40.0)),
                            )
                            .into()
                    }
                    "025-sys-monitor" => {
                        let snap = self.hub.monitor.snapshot();
                        iced::widget::Column::new()
                            .spacing(8.0)
                            .push(
                                container(
                                    iced::widget::Row::new()
                                        .spacing(6.0)
                                        .align_y(Alignment::Center)
                                        .push(iced::widget::text("系统监视器").size(11).color(fg_muted))
                                        .push(iced::widget::text("↻").size(11).color(fg_muted))
                                        .push(iced::widget::Space::new().width(Length::Fill))
                                        .push(iced::widget::text("● 流畅").size(10).color(emerald))
                                        .push(iced::widget::text("↗").size(11).color(fg_muted)),
                                )
                                .height(Length::Fixed(24.0)),
                            )
                            .push(
                                iced::widget::Column::new()
                                    .spacing(4.0)
                                    .push(
                                        iced::widget::Row::new()
                                            .push(iced::widget::text("CPU").size(11).color(fg_muted))
                                            .push(iced::widget::Space::new().width(Length::Fill))
                                            .push(iced::widget::text(format!("{:.1}%", snap.cpu_pct)).size(12).color(emerald)),
                                    )
                                    .push(progress_bar(snap.cpu_pct, emerald)),
                            )
                            .push(
                                iced::widget::Column::new()
                                    .spacing(4.0)
                                    .push(
                                        iced::widget::Row::new()
                                            .push(iced::widget::text("内存").size(11).color(fg_muted))
                                            .push(iced::widget::Space::new().width(Length::Fill))
                                            .push(iced::widget::text(format!("{:.1}%", snap.mem_pct)).size(12).color(sky)),
                                    )
                                    .push(progress_bar(snap.mem_pct, sky)),
                            )
                            .into()
                    }
                    _ => iced::widget::text(app_id.clone()).size(12).color(fg_primary).into(),
                }
            };

            let card = container(content)
                .width(Length::Fixed(rect.width))
                .height(Length::Fixed(rect.height))
                .padding(12)
                .style(move |_: &iced::Theme| container::Style {
                    background: Some(card_bg.into()),
                    border: iced::Border {
                        color: border_col,
                        width: 1.0,
                        radius: 16.0.into(),
                    },
                    shadow: iced::Shadow {
                        color: iced::Color::from_rgba8(0, 0, 0, 0.34),
                        offset: iced::Vector::new(0.0, 8.0),
                        blur_radius: 20.0,
                    },
                    ..Default::default()
                });

            layers.push(
                container(card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(iced::Padding {
                        top: rect.y.max(0.0),
                        left: rect.x.max(0.0),
                        right: 0.0,
                        bottom: 0.0,
                    })
                    .into(),
            );
        }

        Some(
            Stack::with_children(layers)
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        )
    }

    /// Render the Activity Island pill (`~200×42` collapsed / `~384px` expanded,
    /// max 3 actions, overflow count, pin, copy-to-grid & dismiss controls) (§5.3).
    pub(super) fn island_view(&self, dark: bool) -> Option<Element<'static, DesktopHostMsg>> {
        let proj = self.hub.island.project();
        if matches!(
            proj.presentation,
            IslandPresentation::Hidden | IslandPresentation::TrayFolded
        ) {
            return None;
        }
        let bg = if dark {
            iced::Color::from_rgba8(18, 24, 38, 0.94)
        } else {
            iced::Color::from_rgba8(255, 255, 255, 0.95)
        };
        let border = if proj.selection_frozen {
            iced::Color::from_rgb8(96, 165, 250)
        } else {
            iced::Color::from_rgba8(255, 255, 255, 0.22)
        };

        let mut header = iced::widget::Row::new()
            .spacing(8.0)
            .align_y(Alignment::Center)
            .push(
                iced::widget::button(iced::widget::text(proj.display_title.clone()).size(12))
                    .on_press(DesktopHostMsg::IslandToggle),
            );
        if proj.overflow_count > 0 {
            header = header.push(iced::widget::text(format!("+{}", proj.overflow_count)).size(11));
        }

        let body: Element<'static, DesktopHostMsg> =
            if proj.presentation == IslandPresentation::Expanded {
                let mut acts = iced::widget::Row::new().spacing(6.0);
                for act in proj.actions {
                    acts = acts.push(
                        iced::widget::button(iced::widget::text(act.label).size(11))
                            .on_press(DesktopHostMsg::IslandAction(act.id)),
                    );
                }
                acts = acts
                    .push(
                        iced::widget::button(iced::widget::text("钉住").size(11))
                            .on_press(DesktopHostMsg::IslandPinActive),
                    )
                    .push(
                        iced::widget::button(iced::widget::text("钉到桌面").size(11))
                            .on_press(DesktopHostMsg::IslandCopyToGrid),
                    )
                    .push(
                        iced::widget::button(iced::widget::text("×").size(11))
                            .on_press(DesktopHostMsg::IslandDismiss),
                    );
                iced::widget::Column::new()
                    .spacing(6.0)
                    .push(header)
                    .push(iced::widget::text(proj.display_subtitle).size(11))
                    .push(acts)
                    .into()
            } else {
                for act in proj.actions.into_iter().take(1) {
                    header = header.push(
                        iced::widget::button(iced::widget::text(act.label).size(11))
                            .on_press(DesktopHostMsg::IslandAction(act.id)),
                    );
                }
                header.into()
            };

        let pill = container(body)
            .width(Length::Fixed(proj.width_lpx as f32))
            .padding([6, 12])
            .style(move |_: &iced::Theme| container::Style {
                background: Some(bg.into()),
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: 18.0.into(),
                },
                ..Default::default()
            });

        Some(
            container(pill)
                .width(Length::Fill)
                .padding([8, 0])
                .align_x(Alignment::Center)
                .into(),
        )
    }

    fn total_rev(&self) -> u64 {
        self.hub.clock.revision
            + self.hub.todo.doc.revision
            + self.hub.music.revision
            + self.hub.monitor.revision
    }

    pub(super) fn trace_widget(&self, action: &str, app_id: &str, ws_id: usize, enabled: bool) {
        if !enabled {
            return;
        }
        eprintln!(
            "[ux-widget] {}",
            serde_json::json!({
                "action": action,
                "app": app_id,
                "ws": ws_id,
                "clock_rev": self.hub.clock.revision,
                "todo_rev": self.hub.todo.doc.revision,
                "todo_incomplete": self.hub.todo.incomplete_count(),
                "music_rev": self.hub.music.revision,
                "music_playing": self.hub.music.playing,
                "music_instances": self.hub.music.playback_instance_count,
                "monitor_rev": self.hub.monitor.revision,
                "active_subs": self.hub.active_subscription_count(),
                "exclusive_surfaces": self.hub.gpu_exclusive_surfaces_allocated,
            })
        );
    }

    pub(super) fn trace_island(&self, action: &str, ws_id: usize, enabled: bool) {
        if !enabled {
            return;
        }
        let proj = self.hub.island.project();
        eprintln!(
            "[ux-island] {}",
            serde_json::json!({
                "action": action,
                "ws": ws_id,
                "presentation": proj.presentation,
                "active_id": proj.active_id,
                "overflow": proj.overflow_count,
                "frozen": proj.selection_frozen,
                "anim_ms": proj.anim_duration_ms,
            })
        );
    }
}

fn rect_fully_covered(inner: iced::Rectangle, cover: iced::Rectangle) -> bool {
    cover.x <= inner.x
        && cover.y <= inner.y
        && cover.x + cover.width >= inner.x + inner.width
        && cover.y + cover.height >= inner.y + inner.height
}

fn resolve_todo_store_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("AUTO_TODO_WORK_ITEMS_FILE") {
        return Some(PathBuf::from(p));
    }
    if let Some(st) = std::env::var_os("AUTO_VM_STORAGE_FILE") {
        let p = PathBuf::from(st);
        if let Some(parent) = p.parent() {
            return Some(parent.join("todo-work-items.json"));
        }
    }
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|h| {
            PathBuf::from(h)
                .join(".config")
                .join("autoos")
                .join("todo-work-items.json")
        })
}
