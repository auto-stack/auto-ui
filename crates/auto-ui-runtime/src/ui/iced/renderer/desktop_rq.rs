//! The desktop owns all geometry. Each slot lives for exactly one child process.
//! Only the first accepted DisplayList marks a virtual window as docked.
use super::*;
use iced::{Color, Point, Rectangle};
use rqhost::{RqClient, RqEvent, RqIds};
use std::time::Instant;

const BAR: f32 = 32.;
const CONTROL: f32 = 38.;

pub(super) struct VirtualWindow {
    slot: u64,
    pub(super) rect: Rectangle,
    pub(super) restore: Option<Rectangle>,
    pub(super) floating_rect: Option<Rectangle>,
    pub(super) minimized: bool,
    closing: Option<Instant>,
    incoming: Option<mpsc::Receiver<RqClient>>,
    pub(super) client: Option<RqClient>,
    ids: RqIds,
    replay: std::cell::RefCell<Option<Replay>>,
    group: cache::Group,
    last_visible_sent: Option<bool>,
    last_scale_sent: Option<f32>,
    bm_realloc_gen: u32,
    pub(super) pending_bus: Vec<String>,
}

fn workspace(view: Size, bar: Option<Rectangle>) -> Rectangle {
    // Keep a titlebar and one content pixel even on very small viewports.
    let bottom = bar.map_or(view.height - SHELL_BAND_H, |r| r.y);
    Rectangle::new(
        Point::ORIGIN,
        Size::new(view.width, bottom.min(view.height).max(BAR + 1.)),
    )
}

impl Drop for VirtualWindow {
    fn drop(&mut self) {
        self.retire();
        // try_wait can observe a process exit before we read transport EOF.
        if metrics() {
            eprintln!(
                "[rq-release] slot={} cached={} bitmap_keys={}",
                self.slot,
                self.replay.get_mut().is_some(),
                self.client.as_ref().map_or(0, |c| c
                    .inner
                    .bitmap_keys
                    .values()
                    .map(Vec::len)
                    .sum::<usize>())
            );
        }
        if let Some(client) = &mut self.client {
            client.release_bitmaps();
        }
    }
}

impl VirtualWindow {
    pub(super) fn new(slot: u64, view: Size, area: Rectangle, app: &str) -> Self {
        let (w, h) = match app {
            "011-calculator" => (392., 498.),
            "012-clock" => (510., 590.),
            _ => (view.width * 0.68, view.height * 0.72),
        };
        let offset = ((slot - 1) % 6) as f32 * 38.;
        let mut win = Self {
            slot,
            rect: Rectangle {
                x: 52. + offset,
                y: 36. + offset,
                width: w,
                height: h + BAR,
            },
            restore: None,
            floating_rect: None,
            minimized: false,
            closing: None,
            client: None,
            incoming: None,
            ids: RqIds::for_slot(slot),
            replay: Default::default(),
            group: cache::Group::unique(),
            last_visible_sent: None,
            last_scale_sent: None,
            bm_realloc_gen: 0,
            pending_bus: Vec::new(),
        };
        win.fit(area);
        win
    }

    pub(super) fn place_beside(&mut self, front: &Self, area: Rectangle) {
        let left = front.rect.x + front.rect.width + 20.;
        if left + self.rect.width <= area.width - 12. {
            self.rect.x = left;
            self.rect.y = front.rect.y;
        } else if front.rect.x >= self.rect.width + 32. {
            self.rect.x = front.rect.x - self.rect.width - 20.;
            self.rect.y = front.rect.y;
        }
        self.fit(area);
    }

    pub(super) fn prepare(
        &self,
        cmd: &mut std::process::Command,
        pipe: &str,
        app: &str,
        title: &str,
    ) {
        cmd.env("AUTO_OS_RQ_ENDPOINT", pipe)
            .env("AUTO_OS_RQ_ROUTE", self.slot.to_string())
            .env("AUTO_OS_RQ_APP", app)
            .env("AUTO_VM_TITLE", title)
            .env(
                "AUTO_VM_WINDOW",
                format!("{}x{}", self.rect.width, self.rect.height - BAR),
            );
    }

    fn fit(&mut self, area: Rectangle) {
        self.fit_with_scale(area, self.last_scale_sent.unwrap_or(1.0));
    }

    pub(super) fn content_origin(&self) -> (f32, f32) {
        (self.rect.x, self.rect.y + BAR)
    }

    pub(super) fn fit_with_scale(&mut self, area: Rectangle, scale: f32) {
        let r = &mut self.rect;
        if self.restore.is_some() {
            *r = area;
        }
        r.width = r.width.round().max(280.).min(area.width);
        r.height = r.height.round().max(BAR + 200.).min(area.height);
        let min_x = area.x;
        let max_x = (area.x + area.width - r.width).max(min_x);
        let min_y = area.y;
        let max_y = (area.y + area.height - r.height).max(min_y);
        r.x = r.x.round().clamp(min_x, max_x);
        r.y = r.y.round().clamp(min_y, max_y);
        let (width, height) = (r.width, r.height - BAR);
        if self.client.is_some() {
            self.sync_bm_shm_for_size(width, height, scale);
        }
        if let Some(c) = &mut self.client {
            if (width, height) != (c.width, c.height) {
                if let Some(surface) = c.inner.endpoint.surface {
                    let _ = c.inner.end.send(&ProtocolMsg::Frame(FrameMsg::Resize {
                        surface,
                        width,
                        height,
                    }));
                    c.width = width;
                    c.height = height;
                }
            }
        }
    }

    /// PLAN-289: compute required bitmap shm slot bytes for a physical surface.
    /// Capped at 64 MiB per slot to avoid unbounded allocations.
    pub(super) fn required_bm_slot_size(width: f32, height: f32, scale: f32) -> u32 {
        const MAX_SLOT_BYTES: u32 = 64 * 1024 * 1024;
        let s = if scale.is_finite() && scale > 1.0 {
            scale
        } else {
            1.0
        };
        let pw = (width * s).ceil().max(1.0) as u32;
        let ph = (height * s).ceil().max(1.0) as u32;
        pw.saturating_mul(ph)
            .saturating_mul(4)
            .saturating_add(4)
            .min(MAX_SLOT_BYTES)
    }

    pub(super) fn sync_bm_shm_for_size(&mut self, width: f32, height: f32, scale: f32) {
        let required = Self::required_bm_slot_size(width, height, scale);
        let Some(c) = &mut self.client else {
            return;
        };
        let Some(surface) = c.inner.endpoint.surface else {
            return;
        };
        let current = c
            .inner
            .bm_shm
            .get(&surface)
            .map(crate::ui::desktop_protocol::shm::SharedFrameBuffer::slot_size)
            .unwrap_or(0);
        if current >= required {
            return;
        }
        self.bm_realloc_gen = self.bm_realloc_gen.wrapping_add(1);
        let alloc_size = required
            .saturating_mul(2)
            .min(64 * 1024 * 1024)
            .max(required);
        let bm_name = format!(
            "autodesk-shm-{}-{surface}-bm-r{}",
            std::process::id(),
            self.bm_realloc_gen
        );
        let Ok(seg) =
            crate::ui::desktop_protocol::shm::SharedFrameBuffer::create(&bm_name, 2, alloc_size)
        else {
            return;
        };
        c.inner.bm_shm.insert(surface, seg);
        let _ = c.inner.end.send(&ProtocolMsg::Frame(FrameMsg::BufferAlloc {
            surface,
            slots: 2,
            width,
            height,
            shm: None,
            bm: Some(crate::ui::desktop_protocol::message::BitmapBuffer {
                shm: bm_name,
                slots: 2,
                slot_size: alloc_size,
            }),
        }));
    }

    pub(super) fn send_visibility(&mut self, visible: bool) {
        if self.last_visible_sent == Some(visible) {
            return;
        }
        let Some(c) = &mut self.client else {
            return;
        };
        if !c
            .inner
            .endpoint
            .app_caps
            .supports(crate::ui::desktop_protocol::message::CAP_WINDOW_VISIBILITY)
        {
            return;
        }
        if let Some(wid) = c.inner.wid {
            let _ = c
                .inner
                .end
                .send(&ProtocolMsg::Control(ControlMsg::Visibility {
                    wid: wid.0,
                    visible,
                }));
            self.last_visible_sent = Some(visible);
        }
    }

    pub(super) fn send_scale(&mut self, scale: f32) {
        if !scale.is_finite() || scale <= 0.0 || self.last_scale_sent == Some(scale) {
            return;
        }
        let (width, height) = (self.rect.width, self.rect.height - BAR);
        if self.client.is_some() {
            self.sync_bm_shm_for_size(width, height, scale);
        }
        let Some(c) = &mut self.client else {
            return;
        };
        if !c
            .inner
            .endpoint
            .app_caps
            .supports(crate::ui::desktop_protocol::message::CAP_WINDOW_SCALE)
        {
            return;
        }
        if let Some(wid) = c.inner.wid {
            let _ = c
                .inner
                .end
                .send(&ProtocolMsg::Control(ControlMsg::ScaleChanged {
                    wid: wid.0,
                    scale,
                }));
            self.last_scale_sent = Some(scale);
        }
    }

    fn accepts_route(&self, slot: u64) -> bool {
        slot == self.slot
            && self.client.is_none()
            && self.incoming.is_none()
            && self.closing.is_none()
    }

    fn retire(&mut self) {
        if self.closing.is_none() {
            #[cfg(feature = "desktop-rq-present")]
            iced_wgpu::desktop::retire(self.slot, metrics());
            self.closing = Some(Instant::now());
        }
    }

    fn close(&mut self) {
        if self.closing.is_some() {
            return;
        }
        if let Some(c) = &mut self.client {
            if let Some(wid) = c.inner.wid {
                let _ = c
                    .inner
                    .end
                    .send(&ProtocolMsg::Control(ControlMsg::Close { wid: wid.0 }));
            }
        }
        self.retire();
    }

    pub(super) fn poll(&mut self, record: &mut AceAppRecord, child: &mut Child) -> bool {
        if self
            .closing
            .is_some_and(|t| t.elapsed() > Duration::from_secs(3))
        {
            let _ = child.kill();
            return false;
        }
        // A cold ACE launch can still be compiling the app backend. Let the
        // caller bound a probe, and keep the in-progress window closable.
        if let Some(rx) = &self.incoming {
            match rx.try_recv() {
                Ok(c) => {
                    self.incoming = None;
                    self.client = Some(c);
                }
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(_) => {
                    eprintln!("[desktop-rq] handshake failed app={}", record.app);
                    self.incoming = None;
                    self.close();
                    return false;
                }
            }
        }
        let Some(c) = &mut self.client else {
            return false;
        };
        let previous = c.frames;
        let (events, alive) = rqhost::pump_client(c, &mut self.ids);
        if metrics() && c.frames != previous {
            eprintln!(
                "[rq-frame] slot={} frames={} rev={}",
                self.slot, c.frames, c.visual_revision
            );
        }
        let mut ended = !alive;
        for event in events {
            match event {
                RqEvent::SetCursor { kind } => c.cursor_kind = kind,
                RqEvent::ImeRequest { enabled } => c.ime_applied = enabled,
                RqEvent::Reclaimed { .. } => ended = true,
                RqEvent::DesktopBus { record, .. } => self.pending_bus.push(record),
                _ => {}
            }
        }
        if ended {
            c.release_bitmaps();
            self.client = None;
            self.retire();
            return false;
        }
        if record.state == AceAppState::Starting && rqhost::composed_v2(c).is_some() {
            record.rq_surface = c.inner.endpoint.surface;
            record.state = AceAppState::Docked;
            eprintln!(
                "[desktop-rq] first frame app={} pid={} slot={} surface={:?} rect={:?}",
                record.app, record.pid, self.slot, c.inner.endpoint.surface, self.rect
            );
            return true;
        }
        false
    }
}

impl SpawnedApp {
    pub(super) fn available(&self) -> bool {
        self.window.as_ref().is_none_or(|w| w.closing.is_none())
    }

    pub(super) fn visible(&self, ws: &Workspaces) -> bool {
        self.window.as_ref().is_none_or(|w| {
            (self.workspace == ws.current || self.all_workspaces)
                && !ws.show_desktop
                && !w.minimized
                && w.closing.is_none()
        })
    }
}

#[derive(Clone, Copy)]
pub(super) enum Capture {
    Drag(u64, f32, f32),
    /// F-03: Titlebar press on a maximized/snapped window waits for >= 6px
    /// pointer movement before restoring, so single click stays maximized and
    /// double-click cleanly toggles maximize/restore.
    PendingGrabRestore(u64, f32, f32),
    Resize(u64, f32, f32),
    Content(u64, MouseButton),
    Chrome,
}

impl DesktopHostState {
    pub(super) fn attach_application(&mut self, inc: Incubation) {
        let Ok(slot) = inc.name.parse::<u64>() else {
            return;
        };
        let Some(item) = self
            .spawned
            .iter_mut()
            .find(|s| s.record.slot == Some(slot))
        else {
            return;
        };
        let Some(win) = &mut item.window else { return };
        if !win.accepts_route(slot) {
            return;
        }
        let app = item.record.app.clone();
        let ws = item.workspace;
        let (tx, rx) = mpsc::channel();
        win.incoming = Some(rx);
        self.widgets_host.hub.on_window_docked(&app, slot, ws);
        // Never wait for the client's Hello on the desktop event thread.
        std::thread::spawn(move || {
            let mut ids = RqIds::for_slot(slot);
            if let Some((c, _)) = rqhost::adopt_one(app.clone(), inc.end, &mut ids, 5000) {
                if c.app_name == app {
                    let _ = tx.send(c);
                }
            }
        });
    }

    pub(super) fn focus_slot(&self) -> Option<u64> {
        if !self.ws.active || self.has_panel() {
            return None;
        }
        self.spawned
            .iter()
            .rev()
            .find(|s| s.visible(&self.ws))
            .and_then(|s| s.record.slot)
    }
    pub(super) fn win(&mut self, slot: u64) -> Option<&mut VirtualWindow> {
        self.spawned
            .iter_mut()
            .find(|s| s.record.slot == Some(slot))?
            .window
            .as_mut()
    }
    pub(super) fn has_trusted_modal(&self) -> bool {
        self.spawned.iter().any(|s| {
            s.trusted_modal_open
                && s.available()
                && s.visible(&self.ws)
        })
    }

    pub(super) fn raise_slot(&mut self, slot: u64) {
        if self.has_trusted_modal() && self.focus_slot() != Some(slot) {
            return;
        }
        let Some(i) = self
            .spawned
            .iter()
            .position(|s| s.record.slot == Some(slot) && s.available())
        else {
            return;
        };
        if let Some(h) = self.spawned[i].record.hwnd {
            native_dock::win32::focus_window(NativeHwnd(h));
            return;
        }
        if self.focus_slot() != Some(slot) {
            let t0 = self.ws.elapsed_ms();
            let mut app = self.spawned.remove(i);
            let old_ws = self.ws.current;
            if !app.all_workspaces {
                self.ws.current = app.workspace;
            }
            self.ws.show_desktop = false;
            if let Some(w) = &mut app.window {
                w.minimized = false;
            }
            self.spawned.push(app);
            let kind = if old_ws != self.ws.current {
                crate::ui::desktop_ux04::TransitionKind::WorkspaceSwitch
            } else {
                crate::ui::desktop_ux04::TransitionKind::WindowSwitch
            };
            let tid = self.ws.transition.start(kind, old_ws, self.ws.current, Some(slot));
            self.ws.pending_motion_present = Some((tid, t0, Some(slot)));
            self.ws.pending_key_ready = Some((tid, t0, Some(slot)));
            let t1 = self.ws.elapsed_ms();
            if metrics() || self.trace_ux {
                eprintln!(
                    "[ux-motion] {}",
                    serde_json::json!({
                        "action": "window_focus",
                        "tid": tid,
                        "slot": slot,
                        "from_ws": old_ws,
                        "to_ws": self.ws.current,
                        "duration_ms": self.ws.transition.duration_ms,
                        "reduced_motion": self.ws.transition.reduced_motion,
                        "t_input_ms": t0,
                        "t_compose_ms": t1,
                    })
                );
            }
        }
        self.sync_shell_projection(false);
    }

    /// PLAN-120 §5.2: Taskbar click on currently focused front window minimizes it;
    /// otherwise raises/restores it without reordering the taskbar.
    pub(super) fn focus_or_toggle_taskbar_slot(&mut self, slot: u64) {
        if self.focus_slot() == Some(slot) {
            self.minimize_slot(slot);
        } else {
            self.raise_slot(slot);
        }
    }

    /// PLAN-120 §5.3: Apply real pixel-rounded Grid / Master-Stack / Free layout
    /// to visible windows in the current workspace, preserving & restoring floating_rect.
    pub(super) fn apply_workspace_layout(&mut self, mode_str: &str) {
        let Some(mode) = crate::ui::desktop_ux04::LayoutMode::parse(mode_str) else {
            return;
        };
        let area = self.window_area();
        let area_f = crate::ui::desktop_ux04::RectF::new(area.x, area.y, area.width, area.height);
        let cur_ws = self.ws.current;
        self.ws.ux04_workspaces.set_layout_mode(cur_ws, mode, None);
        self.layout = mode.as_str().to_string();

        if mode == crate::ui::desktop_ux04::LayoutMode::Free {
            for item in &mut self.spawned {
                if !item.visible(&self.ws) {
                    continue;
                }
                if let Some(w) = item.window.as_mut() {
                    w.restore = None;
                    if let Some(saved) = w.floating_rect.take() {
                        w.rect = saved;
                        w.fit(area);
                    }
                }
            }
        } else {
            let slots: Vec<u64> = self
                .spawned
                .iter()
                .filter(|s| s.visible(&self.ws))
                .filter_map(|s| s.record.slot)
                .collect();
            let ratio = self
                .ws
                .ux04_workspaces
                .meta(cur_ws)
                .map_or(0.55, |m| m.master_ratio);
            let rects = crate::ui::desktop_ux04::compute_tiling_rects(area_f, &slots, mode, ratio);
            for (slot, rf) in rects {
                if let Some(w) = self.win(slot) {
                    if w.floating_rect.is_none() {
                        w.floating_rect = Some(w.restore.unwrap_or(w.rect));
                    }
                    w.restore = None;
                    w.rect = Rectangle {
                        x: rf.x,
                        y: rf.y,
                        width: rf.width,
                        height: rf.height,
                    };
                    w.fit(area);
                }
            }
        }
        if self.trace_ux || metrics() {
            eprintln!(
                "[ux-motion] {}",
                serde_json::json!({
                    "action": "layout_apply",
                    "ws": cur_ws,
                    "layout": self.layout,
                })
            );
        }
        self.sync_shell_projection(false);
    }

    pub(super) fn snap_slot(&mut self, slot: u64, zone_name: &str) {
        let area = self.window_area();
        let area_f = crate::ui::desktop_ux04::RectF::new(area.x, area.y, area.width, area.height);
        let Some(w) = self.win(slot) else {
            return;
        };
        match zone_name {
            "free" | "restore" => {
                if let Some(old) = w.restore.take().or_else(|| w.floating_rect.take()) {
                    w.rect = old;
                    w.fit(area);
                }
            }
            "left" | "right" | "max" | "maximize" => {
                let zone = match zone_name {
                    "left" => crate::ui::desktop_ux04::SnapZone::LeftHalf,
                    "right" => crate::ui::desktop_ux04::SnapZone::RightHalf,
                    _ => crate::ui::desktop_ux04::SnapZone::Maximize,
                };
                if w.restore.is_none() {
                    w.restore = Some(w.rect);
                }
                let r = crate::ui::desktop_ux04::compute_snap_rect(area_f, zone);
                w.rect = Rectangle {
                    x: r.x,
                    y: r.y,
                    width: r.width,
                    height: r.height,
                };
                if zone != crate::ui::desktop_ux04::SnapZone::Maximize {
                    // Keep `restore` only for maximize fit() semantics; store snapped restore in floating_rect
                    w.floating_rect = w.restore.take();
                }
                w.fit(area);
            }
            _ => {}
        }
        self.sync_shell_projection(false);
    }

    pub(super) fn minimize_slot(&mut self, slot: u64) {
        let Some(w) = self.win(slot) else { return };
        if w.closing.is_some() || w.minimized {
            return;
        }
        w.minimized = true;
        self.sync_shell_projection(false);
    }
    pub(super) fn close_slot(&mut self, slot: u64) {
        self.close_slot_checked(slot, false);
    }

    pub(super) fn close_slot_checked(&mut self, slot: u64, confirmed_unsaved: bool) -> bool {
        let mut closed_app = None;
        if let Some(item) = self
            .spawned
            .iter_mut()
            .find(|s| s.record.slot == Some(slot))
        {
            if item.unsaved && !confirmed_unsaved {
                if self.trace_ux {
                    eprintln!(
                        "[ux-motion] {}",
                        serde_json::json!({
                            "action": "close_blocked_unsaved",
                            "slot": slot,
                            "app": item.record.app,
                        })
                    );
                }
                return false;
            }
            closed_app = Some(item.record.app.clone());
            if let Some(w) = &mut item.window {
                w.close();
            } else if let Some(h) = item.record.hwnd {
                let _ = native_dock::win32::request_close(NativeHwnd(h));
            }
        }
        if let Some(app) = closed_app {
            self.widgets_host.hub.on_window_closed(&app);
        }
        self.sync_shell_projection(false);
        true
    }
    pub(super) fn window_area(&self) -> Rectangle {
        let tb = self.taskbar();
        if self.variants.active_variant_id() == crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID
        {
            let a = crate::ui::desktop_variants::compute_variant_work_area(
                self.variants.active_variant_id(),
                self.viewport.width,
                self.viewport.height,
                56.0,
            );
            return Rectangle::new(Point::new(a.x, a.y), Size::new(a.width, a.height));
        }
        match self.config.dock_position.as_str() {
            "top" => Rectangle::new(
                Point::new(0.0, 56.0),
                Size::new(self.viewport.width, (self.viewport.height - 56.0).max(1.0)),
            ),
            "left" => Rectangle::new(
                Point::new(64.0, 0.0),
                Size::new((self.viewport.width - 64.0).max(1.0), self.viewport.height),
            ),
            "right" => Rectangle::new(
                Point::new(0.0, 0.0),
                Size::new((self.viewport.width - 64.0).max(1.0), self.viewport.height),
            ),
            _ => {
                // Guard against transitional split-variant top-bar frames (r.y < vh/2) or oversized frames.
                let safe_tb = tb.filter(|r| r.y > self.viewport.height * 0.5 && r.height <= 96.0);
                workspace(self.viewport, safe_tb)
            }
        }
    }

    pub(super) fn hit_window(&self) -> Option<u64> {
        let (x, y) = self.cursor;
        if self.has_panel() || !self.ws.active || self.on_taskbar(x, y) {
            return None;
        }
        self.spawned
            .iter()
            .rev()
            .filter(|s| s.visible(&self.ws))
            .filter_map(|s| s.window.as_ref())
            .find(|w| w.rect.contains(Point::new(x, y)))
            .map(|w| w.slot)
    }
    pub(super) fn live(&mut self, input: &rqhost::LiveInput) {
        // Keyboard events require per-press ownership in keyboard().
        if matches!(
            input,
            rqhost::LiveInput::KeyPressed { .. }
                | rqhost::LiveInput::KeyReleased { .. }
                | rqhost::LiveInput::Chars { .. }
        ) || self.ws.discard_old_ime(input)
            || !self.ws.active
            || self.has_panel()
        {
            return;
        }
        let slot = if matches!(input, rqhost::LiveInput::Wheel { .. }) {
            self.hit_window()
        } else {
            self.focus_slot()
        };
        if self.trace_ux && !matches!(input, rqhost::LiveInput::Wheel { .. }) {
            let dest = slot.filter(|s| self.win(*s).is_some_and(|w| w.client.is_some()));
            eprintln!(
                "[ux-input] {}",
                serde_json::json!({"ws": self.ws.current, "slot": dest})
            );
        }
        self.forward_live(slot, input);
    }

    pub(super) fn forward_live(&mut self, slot: Option<u64>, input: &rqhost::LiveInput) {
        if let Some(c) = slot
            .and_then(|s| self.win(s))
            .and_then(|w| w.client.as_mut())
        {
            if let Some(wid) = c.inner.wid {
                for msg in rqhost::live_input_msgs(wid.0, input) {
                    let _ = c.inner.end.send(&ProtocolMsg::Input(msg));
                }
            }
        }
    }
    /// PLAN-050: forward Iced window file drag-and-drop events to the app
    /// window under the cursor (falling back to the focused app window).
    pub(super) fn forward_file_dnd(&mut self, make_msg: impl Fn(u64) -> InputMsg) {
        let slot = self.hit_window().or_else(|| self.focus_slot());
        if let Some(c) = slot
            .and_then(|s| self.win(s))
            .and_then(|w| w.client.as_mut())
        {
            if let Some(wid) = c.inner.wid {
                let _ = c.inner.end.send(&ProtocolMsg::Input(make_msg(wid.0)));
            }
        }
    }
    pub(super) fn pointer(&mut self, event: Option<(MouseButton, bool)>) -> bool {
        if let Some((button, pressed)) = event {
            if self.ws.take_release(button) && !pressed {
                return true;
            }
            // The projector acts on press. A panel dismissal or a taskbar
            // activation can expose a new client before the matching release.
            if pressed && (self.has_panel() || self.on_taskbar(self.cursor.0, self.cursor.1)) {
                self.ws.consume_release(button);
                return false;
            }
        }
        if self.has_panel() {
            return false;
        }
        let (px, py) = self.cursor;
        let area = self.window_area();
        let modifiers = self.modifiers;
        let capture = self.capture;
        if matches!(event, Some((_, false))) {
            self.capture = None;
        }
        let slot = match capture {
            Some(Capture::PendingGrabRestore(slot, sx, sy)) => {
                if matches!(event, Some((_, false))) {
                    // Released without crossing >= 6px threshold: keep maximized/snapped!
                    return true;
                }
                let dist = ((px - sx).powi(2) + (py - sy).powi(2)).sqrt();
                if dist >= 6.0 {
                    let area_f = crate::ui::desktop_ux04::RectF::new(
                        area.x,
                        area.y,
                        area.width,
                        area.height,
                    );
                    let next_cap = if let Some(w) = self.win(slot) {
                        let r = w.rect;
                        if let Some(saved) = w.restore.take().or_else(|| w.floating_rect.take()) {
                            let cur_f =
                                crate::ui::desktop_ux04::RectF::new(r.x, r.y, r.width, r.height);
                            let saved_f = crate::ui::desktop_ux04::RectF::new(
                                saved.x,
                                saved.y,
                                saved.width,
                                saved.height,
                            );
                            let (restored, ndx, ndy) = crate::ui::desktop_ux04::grab_restore_rect(
                                cur_f, saved_f, px, py, area_f,
                            );
                            w.rect = Rectangle {
                                x: restored.x,
                                y: restored.y,
                                width: restored.width,
                                height: restored.height,
                            };
                            w.fit(area);
                            Capture::Drag(slot, ndx, ndy)
                        } else {
                            Capture::Drag(slot, px - r.x, py - r.y)
                        }
                    } else {
                        Capture::Chrome
                    };
                    self.capture = Some(next_cap);
                }
                return true;
            }
            Some(Capture::Drag(slot, dx, dy)) => {
                let area_f = crate::ui::desktop_ux04::RectF::new(
                    area.x,
                    area.y,
                    area.width,
                    area.height,
                );
                if matches!(event, Some((_, false))) {
                    // Commit edge snap preview on release if hovering snap zone (§5.3).
                    if let Some(zone) = self.snap_preview.take() {
                        let zone_name = match zone {
                            crate::ui::desktop_ux04::SnapZone::LeftHalf => "left",
                            crate::ui::desktop_ux04::SnapZone::RightHalf => "right",
                            crate::ui::desktop_ux04::SnapZone::Maximize => "max",
                        };
                        self.snap_slot(slot, zone_name);
                    }
                    return true;
                }
                if let Some(w) = self.win(slot) {
                    w.rect.x = px - dx;
                    w.rect.y = py - dy;
                    w.fit(area);
                }
                self.snap_preview = crate::ui::desktop_ux04::detect_snap_zone(area_f, px, py);
                return true;
            }
            Some(Capture::Resize(slot, dx, dy)) => {
                if let Some(w) = self.win(slot) {
                    w.rect.width = (px + dx - w.rect.x).min(area.width - w.rect.x);
                    w.rect.height = (py + dy - w.rect.y).min(area.height - w.rect.y);
                    w.fit(area);
                }
                return true;
            }
            Some(Capture::Chrome) => return true,
            Some(Capture::Content(slot, _)) => slot,
            None => match self.hit_window() {
                Some(s) => s,
                None => return false,
            },
        };
        let pressed = matches!(event, Some((_, true)));
        if pressed {
            self.raise_slot(slot);
        }
        let Some(w) = self.win(slot) else { return true };
        let r = w.rect;
        let (x, y) = (px - r.x, py - r.y - BAR);
        if capture.is_none() && y < 0. {
            if matches!(event, Some((MouseButton::Left, true))) {
                let right = r.width - x;
                if right <= CONTROL {
                    self.close_slot(slot);
                } else if right <= 2. * CONTROL {
                    if let Some(old) = w.restore.take() {
                        w.rect = old;
                    } else {
                        w.restore = Some(r);
                    }
                    w.fit(area);
                } else if right <= 3. * CONTROL {
                    self.minimize_slot(slot);
                } else {
                    // PLAN-120 §5.3: Titlebar double-click toggles maximize/restore;
                    // dragging a maximized/snapped window restores while preserving grab point.
                    let now = Instant::now();
                    let is_dbl = self
                        .last_title_click
                        .is_some_and(|(prev_slot, prev_at)| {
                            prev_slot == slot && now.duration_since(prev_at).as_millis() <= 450
                        });
                    if is_dbl {
                        if let Some(w) = self.win(slot) {
                            if let Some(old) = w.restore.take().or_else(|| w.floating_rect.take()) {
                                w.rect = old;
                            } else {
                                w.restore = Some(r);
                            }
                            w.fit(area);
                        }
                        self.last_title_click = None;
                        self.capture = Some(Capture::Chrome);
                    } else {
                        let is_max_or_snapped = self
                            .win(slot)
                            .is_some_and(|w| w.restore.is_some() || w.floating_rect.is_some());
                        self.last_title_click = Some((slot, now));
                        self.capture = Some(if is_max_or_snapped {
                            Capture::PendingGrabRestore(slot, px, py)
                        } else {
                            Capture::Drag(slot, x, py - r.y)
                        });
                        return true;
                    }
                }
                self.capture = Some(Capture::Chrome);
            }
            return true;
        }
        if capture.is_none()
            && w.restore.is_none()
            && r.width - x < 16.
            && r.height - BAR - y < 16.
            && matches!(event, Some((MouseButton::Left, true)))
        {
            self.capture = Some(Capture::Resize(slot, r.width - x, r.height - BAR - y));
            return true;
        }
        if let Some(c) = &mut w.client {
            c.forward_input(|wid| match event {
                None => InputMsg::PointerMoved { wid, x, y },
                Some((button, true)) => InputMsg::PointerPressed {
                    wid,
                    x,
                    y,
                    button,
                    modifiers,
                },
                Some((button, false)) => InputMsg::PointerReleased {
                    wid,
                    x,
                    y,
                    button,
                    modifiers,
                },
            });
        }
        if let Some((button, true)) = event {
            self.capture = Some(Capture::Content(slot, button));
        }
        true
    }
}

// Our frames have opaque backplates. Only these rectangles may occlude lower
// content. Shell overlays and shadows must never enter this subtraction.
// The panel shader anti-aliases its outside edges. At fractional DPI, an
// edge can cut through a physical pixel. Its background is still required
// there, as well as under the offset shadow outside the panel.
fn opaque_panel(rect: Rectangle) -> Rectangle {
    Rectangle {
        x: rect.x + 1.,
        y: rect.y + 1.,
        width: (rect.width - 2.).max(0.),
        height: (rect.height - 2.).max(0.),
    }
}

fn visible_parts(body: Rectangle, covers: impl Iterator<Item = Rectangle>) -> Vec<Rectangle> {
    // Opt-in reference path for pixel and submission comparisons on the
    // same binary. Ignore the override outside the diagnostic session.
    static REFERENCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *REFERENCE.get_or_init(|| metrics() && std::env::var_os("AUTO_OS_RQ_NO_CULL").is_some()) {
        return vec![body];
    }
    let mut parts = vec![body];
    for cover in covers {
        if parts.is_empty() {
            break;
        }
        let mut next = Vec::new();
        for p in parts {
            let Some(c) = p.intersection(&cover) else {
                next.push(p);
                continue;
            };
            for (x, y, width, height) in [
                (p.x, p.y, p.width, c.y - p.y),
                (
                    p.x,
                    c.y + c.height,
                    p.width,
                    p.y + p.height - c.y - c.height,
                ),
                (p.x, c.y, c.x - p.x, c.height),
                (c.x + c.width, c.y, p.x + p.width - c.x - c.width, c.height),
            ] {
                if width > 0. && height > 0. {
                    next.push(Rectangle {
                        x,
                        y,
                        width,
                        height,
                    });
                }
            }
        }
        parts = next;
    }
    parts
}

use crate::ui::desktop_protocol::message::{DisplayList, DisplayOp};
use iced::advanced::graphics::cache::{self, Cached};

type Geometry = <iced::Renderer as iced::advanced::graphics::geometry::Renderer>::Geometry;
struct Replay {
    revision: u64,
    size: Size,
    scale: f32,
    layers: Vec<<Geometry as Cached>::Cache>,
}

fn metrics() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("AUTO_OS_RQ_METRICS").is_some())
}

fn continuous(list: &DisplayList) -> bool {
    // Asynchronous network image completion and external scenes can change
    // independently of the command stream.
    list.ops.iter().any(|op| match op {
        DisplayOp::AgeScene(_) => true,
        DisplayOp::Image { src, .. } => src.starts_with("http://") || src.starts_with("https://"),
        _ => false,
    })
}

use iced::advanced::{layout, renderer, widget::Tree, Layout, Widget};

struct Body<'a> {
    window: &'a VirtualWindow,
    revision: u64,
    list: &'a DisplayList,
    parts: Vec<Rectangle>,
    scale: f32,
}
impl Widget<DesktopHostMsg, iced::Theme, iced::Renderer> for Body<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(
        &mut self,
        _: &mut Tree,
        _: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }
    fn draw(
        &self,
        _: &Tree,
        renderer: &mut iced::Renderer,
        _: &iced::Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: iced::mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::{graphics::geometry::Renderer as _, Renderer as _};
        let b = layout.bounds();
        if self.parts.is_empty() {
            self.window.replay.borrow_mut().take();
            return;
        }
        let mut replay = self.window.replay.borrow_mut();
        if replay.as_ref().is_none_or(|r| {
            r.revision != self.revision
                || r.size != b.size()
                || r.scale != self.scale
                || continuous(self.list)
        }) {
            let mut previous = replay
                .take()
                .map(|r| r.layers)
                .unwrap_or_default()
                .into_iter();
            let layers = crate::ui::iced::broker_surface::paint_display_list(
                renderer,
                self.list,
                b.size(),
                self.scale,
            )
            .into_iter()
            .map(|g| g.cache(self.window.group, previous.next()))
            .collect();
            *replay = Some(Replay {
                revision: self.revision,
                size: b.size(),
                scale: self.scale,
                layers,
            });
            if metrics() {
                let pixels: f32 = self.parts.iter().map(|p| p.width * p.height).sum();
                eprintln!(
                    "[rq-replay] slot={} rev={} clips={} area={pixels}",
                    self.window.slot,
                    self.revision,
                    self.parts.len()
                );
            }
        }
        let Some(replay) = replay.as_ref() else {
            return;
        };
        for part in &self.parts {
            if let Some(clip) = part.intersection(viewport).and_then(|c| c.intersection(&b)) {
                renderer.with_layer(clip, |renderer| {
                    renderer.with_translation(iced::Vector::new(b.x, b.y), |renderer| {
                        let mut draw = || {
                            for layer in &replay.layers {
                                renderer.draw_geometry(Geometry::load(layer));
                            }
                        };
                        #[cfg(feature = "desktop-rq-present")]
                        if metrics() {
                            return iced_wgpu::desktop::trace_slot(self.window.slot, draw);
                        }
                        draw();
                    });
                });
            }
        }
    }
}

impl DesktopHostState {
    // Called after pumping *all* clients. Only exposed content participates
    // in scheduling. Moving a cover or restoring a window invalidates through
    // the input/shell path and replays the latest acknowledged list.
    pub(super) fn visible_changes(&mut self) -> bool {
        let mut covers = Vec::new();
        let mut revisions = Vec::new();
        let mut dynamic = false;
        let mut vis_updates = Vec::new();
        for item in self.spawned.iter().rev() {
            let Some(w) = &item.window else { continue };
            if !item.visible(&self.ws) {
                w.replay.borrow_mut().take();
                vis_updates.push((w.slot, false));
                continue;
            }
            let body = Rectangle {
                y: w.rect.y + BAR,
                height: w.rect.height - BAR,
                ..w.rect
            };
            let exposed = !visible_parts(body, covers.iter().copied()).is_empty();
            covers.push(opaque_panel(w.rect));
            vis_updates.push((w.slot, exposed));
            if !exposed {
                w.replay.borrow_mut().take();
                continue;
            }
            let client = w.client.as_ref();
            revisions.push((w.slot, client.map_or(0, |c| c.visual_revision)));
            dynamic |= client.and_then(rqhost::composed_v2).is_some_and(continuous);
        }
        for (slot, exposed) in vis_updates {
            if let Some(w) = self.win(slot) {
                w.send_visibility(exposed);
            }
        }
        let dirty = revisions != self.visible_revisions;
        self.visible_revisions = revisions;
        dynamic || dirty
    }

    pub(super) fn window_layers<'a>(&'a self, layers: &mut Vec<Element<'a, DesktopHostMsg>>) {
        use iced::widget::{column, mouse_area, row, text};
        let visible: Vec<_> = self
            .spawned
            .iter()
            .filter(|s| s.visible(&self.ws))
            .filter_map(|s| Some((&s.record, s.window.as_ref()?)))
            .collect();
        for (i, (record, w)) in visible.iter().enumerate() {
            let r = w.rect;
            let body = Rectangle {
                y: r.y + BAR,
                height: r.height - BAR,
                ..r
            };
            let covers = || visible[i + 1..].iter().map(|(_, w)| opaque_panel(w.rect));
            if visible_parts(r, covers()).is_empty() {
                continue;
            }
            let focused = self.focus_slot() == Some(w.slot);
            let dark = self.config.dark_theme;
            let title = container(text(record.title.as_str()).size(13))
                .width(Length::Fill)
                .padding(iced::Padding::default().left(12))
                .clip(true);
            let control = |label: &'static str, idx: f32| {
                let dx = r.x + r.width - self.cursor.0;
                let hover = focused
                    && self.cursor.1 >= r.y
                    && self.cursor.1 < r.y + BAR
                    && dx > idx * CONTROL
                    && dx <= (idx + 1.) * CONTROL;
                container(text(label).size(16))
                    .center_x(CONTROL)
                    .center_y(BAR)
                    .style(move |_| container::Style {
                        background: hover.then(|| {
                            if idx == 0. {
                                Color::from_rgb8(193, 52, 66).into()
                            } else {
                                Color::from_rgb8(69, 91, 135).into()
                            }
                        }),
                        ..Default::default()
                    })
            };
            let header = container(
                row![
                    title,
                    control("−", 2.),
                    control(if w.restore.is_some() { "❐" } else { "□" }, 1.),
                    control("×", 0.)
                ]
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(BAR)
            .style(move |_| container::Style {
                text_color: Some(Color::WHITE),
                background: Some(
                    if focused {
                        Color::from_rgb8(36, 55, 91)
                    } else {
                        Color::from_rgb8(66, 75, 94)
                    }
                    .into(),
                ),
                ..Default::default()
            });
            let content: Element<'a, DesktopHostMsg> =
                if let Some(list) = w.client.as_ref().and_then(rqhost::composed_v2) {
                    Element::new(Body {
                        window: w,
                        revision: w.client.as_ref().unwrap().visual_revision,
                        list,
                        parts: visible_parts(body, covers()),
                        scale: self.scale,
                    })
                } else {
                    container(text("正在启动…").size(14))
                        .center(Length::Fill)
                        .into()
                };
            let interaction = if w.restore.is_none()
                && self.cursor.0 >= r.x + r.width - 16.
                && self.cursor.1 >= r.y + r.height - 16.
            {
                iced::mouse::Interaction::ResizingDiagonallyDown
            } else {
                crate::ui::desktop_protocol::headless::cursor_kind_icon(
                    w.client.as_ref().map_or(0, |c| c.cursor_kind),
                )
            };
            let content = mouse_area(content).interaction(interaction);
            let panel = container(column![header, content])
                .width(r.width)
                .height(r.height)
                .clip(true)
                .style(move |_| container::Style {
                    background: Some(
                        if dark {
                            Color::from_rgb8(17, 24, 39)
                        } else {
                            Color::WHITE
                        }
                        .into(),
                    ),
                    shadow: iced::Shadow {
                        color: Color::from_rgba8(0, 0, 0, if focused { 0.25 } else { 0.13 }),
                        offset: iced::Vector::new(2., 3.),
                        blur_radius: 0.,
                    },
                    ..Default::default()
                });
            layers.push(
                container(panel)
                    .padding(iced::Padding::default().left(r.x).top(r.y))
                    .into(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn covered_surfaces_reappear_without_overdraw() {
        let r = Rectangle::new(Point::ORIGIN, Size::new(400., 300.));
        let center = Rectangle {
            x: 50.,
            y: 30.,
            width: 200.,
            height: 180.,
        };
        let right = Rectangle { x: 160., ..r };
        let visible = visible_parts(r, [center, right].into_iter());
        assert_eq!(
            visible.iter().map(|p| p.width * p.height).sum::<f32>(),
            160. * 300. - 110. * 180.
        );
        for (i, p) in visible.iter().enumerate() {
            assert!(p.intersection(&center).is_none() && p.intersection(&right).is_none());
            assert!(visible[..i].iter().all(|q| p.intersection(q).is_none()));
        }
        assert!(visible_parts(r, [r].into_iter()).is_empty());
        assert_eq!(visible_parts(r, std::iter::empty()), vec![r]);
    }
    #[test]
    fn partial_cover_keeps_the_fractional_edge_background() {
        let body = Rectangle::new(Point::new(464., 68.), Size::new(510., 590.));
        let panel = Rectangle::new(Point::new(297., 80.), Size::new(392., 530.));
        let parts = visible_parts(body, [opaque_panel(panel)].into_iter());
        // Center of the bottom-edge pixel at 225% scale.
        assert!(parts
            .iter()
            .any(|p| p.contains(Point::new(600., 1372.5 / 2.25))));
        assert!(!parts.iter().any(|p| p.contains(Point::new(600., 608.))));
        let full = Rectangle::new(Point::ORIGIN, Size::new(1200., 744.));
        assert!(visible_parts(body, [opaque_panel(full)].into_iter()).is_empty());
    }

    #[test]
    fn stale_routes_never_bind_to_a_reopened_window() {
        let view = Size::new(1200., 800.);
        let mut old = VirtualWindow::new(6, view, workspace(view, None), "012-clock");
        assert!(old.accepts_route(6));
        old.close();
        assert!(!old.accepts_route(6));
        let mut next = VirtualWindow::new(7, view, workspace(view, None), "012-clock");
        assert!(!next.accepts_route(6));
        assert!(next.accepts_route(7));
        let (_tx, rx) = mpsc::channel();
        next.incoming = Some(rx);
        assert!(!next.accepts_route(7));
    }

    #[test]
    fn resize_keeps_titlebar_and_controls_in_workspace() {
        let view = Size::new(640., 460.);
        let mut win = VirtualWindow::new(7, view, workspace(view, None), "011-calculator");
        win.rect.x = 2000.;
        win.rect.y = -800.;
        win.fit(workspace(view, None));
        assert_eq!(win.rect.x + win.rect.width, view.width);
        assert_eq!(win.rect.y, 0.);
        assert!(win.rect.height <= view.height - SHELL_BAND_H);
    }

    // Feed a real FrameReady through the host pump, and record only the
    // pointer traffic it returns to the Shell. An open menu paints above
    // the plate and must never enlarge the workspace reservation.
    fn present_bar(host: &mut DesktopHostState, plate: WRect) -> mpsc::Receiver<InputMsg> {
        use crate::ui::desktop_protocol::{
            message::{DrawOp, Rgba8},
            CodecError, TransportError,
        };
        struct Wire(Option<ProtocolMsg>, mpsc::Sender<InputMsg>);
        impl Transport for Wire {
            fn try_recv(&mut self) -> Option<Result<ProtocolMsg, CodecError>> {
                self.0.take().map(Ok)
            }
            fn pending(&self) -> usize {
                usize::from(self.0.is_some())
            }
            fn send(&mut self, msg: &ProtocolMsg) -> Result<(), TransportError> {
                if let ProtocolMsg::Input(input) = msg {
                    self.1.send(input.clone()).unwrap();
                }
                Ok(())
            }
        }
        let quad = |rect| DrawOp::Quad {
            rect,
            color: Rgba8::new(10, 20, 30, 255),
        };
        let frame = FrameMsg::FrameReady {
            wid: CHROME_WID,
            frame_id: 1,
            slot: 1,
            damage: None,
            revision: 1,
            payload: DrawList {
                clear: None,
                ops: vec![quad(plate), quad(WRect::new(220., 500., 180., 60.))],
            },
        };
        let (tx, rx) = mpsc::channel();
        let end = Box::new(Wire(Some(ProtocolMsg::Frame(frame)), tx));
        if let Some(conn) = &mut host.shell {
            conn.end = end;
        } else {
            let mut surfaces = SurfaceStore::new();
            let id = surfaces.alloc(host.viewport.width, host.viewport.height);
            host.shell = Some(ShellConn {
                end,
                surfaces,
                wid_to_surface: BTreeMap::from([(CHROME_WID, (id, shell_face::SHELL))]),
                dashboard_visible: false,
                notes_visible: false,
                last_proj_fp: None,
                last_clock_min: None,
            });
        }
        assert!(host.pump_shell().1);
        rx
    }

    #[test]
    fn taskbar_edges_block_covered_clients_and_own_both_button_releases() {
        let mut host = DesktopHostState::test_host();
        host.test_app(2, "011-calculator");
        let old = Rectangle::new(Point::new(90., 214.), Size::new(392., 530.));
        host.win(2).unwrap().rect = old;
        assert!(host.taskbar().is_none());
        let inputs = present_bar(&mut host, WRect::new(10., 727., 1260., 55.));
        let fitted = host.win(2).unwrap().rect;
        assert_eq!(fitted.y + fitted.height, 727.);
        // Keep the review's overflowing window as a second line of defence:
        // an old application rectangle must not win over current chrome.
        host.win(2).unwrap().rect = old;
        for button in [MouseButton::Left, MouseButton::Right] {
            for (x, y) in [
                (268., 727.),
                (268., 737.),
                (320., 737.),
                (320., 750.),
                (268., 781.),
            ] {
                host.cursor = (x, y);
                assert_eq!(host.hit_window(), None);
                let _ = host.update(DesktopHostMsg::PointerPressed(button));
                assert!(host.capture.is_none() && !host.context_pending);
                host.cursor = (850., 260.);
                let _ = host.update(DesktopHostMsg::PointerReleased(button));
                assert_eq!(
                    inputs.try_iter().collect::<Vec<_>>(),
                    [InputMsg::PointerPressed {
                        wid: CHROME_WID,
                        x,
                        y,
                        button,
                        modifiers: 0,
                    }]
                );
                assert!(!host.ws.take_release(button));
            }
            host.cursor = (268., 726.);
            assert_eq!(host.hit_window(), Some(2));
            assert!(host.pointer(Some((button, true))));
            assert!(matches!(host.capture, Some(Capture::Content(2, b)) if b == button));
            assert!(host.pointer(Some((button, false))));
        }
    }

    #[test]
    fn taskbar_follows_front_frame_across_resize_scale_and_overlays() {
        let mut host = DesktopHostState::test_host();
        let _ = present_bar(&mut host, WRect::new(10., 727., 1260., 55.));
        let _ = host.update(DesktopHostMsg::Scale(1.25));
        let _ = host.update(DesktopHostMsg::Resized(1360., 880.));
        assert!(host.on_taskbar(320., 737.)); // old front still on screen
        let inputs = present_bar(&mut host, WRect::new(10., 807., 1340., 55.));
        assert_eq!(host.window_area().height, 807.);
        let x = 400. / host.scale;
        let y = 1020. / host.scale;
        for (px, py) in [(x, 737.), (x, 806.4), (x, 862.4), (9.6, y), (1350.4, y)] {
            assert_eq!(host.shell_routes(px, py), [(BG_WID, px, py)]);
        }
        assert_eq!(host.shell_routes(x, y), [(CHROME_WID, x, y)]);
        host.shell.as_mut().unwrap().notes_visible = true;
        assert_eq!(host.shell_routes(x, y), [(NOTES_WID, x, y)]);
        host.shell.as_mut().unwrap().notes_visible = false;
        host.ws.chrome_open = true;
        assert_eq!(host.shell_routes(320., 520.), [(CHROME_WID, 320., 520.)]);
        host.ws.chrome_open = false;
        host.popover_start = Some(1);
        assert_eq!(host.shell_routes(x, y), [(BG_WID, x, y)]);
        host.popover_start = None;
        // Enable the real background-menu handshake on an empty workspace.
        host.shell_child = Some(DesktopHostState::test_child());
        for (py, target) in [(y, CHROME_WID), (862.4, BG_WID)] {
            host.cursor = (x, py);
            let _ = host.update(DesktopHostMsg::PointerPressed(MouseButton::Right));
            let _ = host.update(DesktopHostMsg::PointerReleased(MouseButton::Right));
            assert_eq!(host.context_pending, target == BG_WID);
            assert!(matches!(
                inputs.try_recv(),
                Ok(InputMsg::PointerPressed { wid, .. }) if wid == target
            ));
            assert!(inputs.try_recv().is_err());
        }
    }

    #[test]
    fn required_bm_slot_size_scales_and_caps() {
        let s1 = VirtualWindow::required_bm_slot_size(100., 50., 1.0);
        assert_eq!(s1, 100 * 50 * 4 + 4);
        let s2 = VirtualWindow::required_bm_slot_size(100., 50., 2.0);
        assert_eq!(s2, 200 * 100 * 4 + 4);
        let capped = VirtualWindow::required_bm_slot_size(10000., 10000., 2.0);
        assert_eq!(capped, 64 * 1024 * 1024);
    }
}
