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
    rect: Rectangle,
    restore: Option<Rectangle>,
    minimized: bool,
    /// Overlay form (the launcher): the full viewport, no title bar, no
    /// backplate and never a cover for the windows beneath — the app paints
    /// its own translucent scrim and centred panel.
    overlay: bool,
    closing: Option<Instant>,
    incoming: Option<mpsc::Receiver<RqClient>>,
    pub(super) client: Option<RqClient>,
    ids: RqIds,
    replay: std::cell::RefCell<Option<Replay>>,
    group: cache::Group,
}

fn workspace(view: Size) -> Rectangle {
    Rectangle::new(
        Point::ORIGIN,
        Size::new(view.width, (view.height - SHELL_BAND_H).max(BAR + 1.)),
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
    pub(super) fn new(slot: u64, view: Size, app: &str) -> Self {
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
            minimized: false,
            overlay: app == surface_io::LAUNCHER_ID,
            closing: None,
            client: None,
            incoming: None,
            ids: RqIds::for_slot(slot),
            replay: Default::default(),
            group: cache::Group::unique(),
        };
        win.fit(view);
        win
    }

    pub(super) fn place_beside(&mut self, front: &Self, view: Size) {
        let left = front.rect.x + front.rect.width + 20.;
        if left + self.rect.width <= view.width - 12. {
            self.rect.x = left;
            self.rect.y = front.rect.y;
        } else if front.rect.x >= self.rect.width + 32. {
            self.rect.x = front.rect.x - self.rect.width - 20.;
            self.rect.y = front.rect.y;
        }
        self.fit(view);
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
                format!("{}x{}", self.rect.width, self.body_h()),
            );
    }

    /// Height of the app surface inside the window (the title bar is host
    /// chrome; an overlay has none).
    fn body_h(&self) -> f32 {
        if self.overlay {
            self.rect.height
        } else {
            self.rect.height - BAR
        }
    }

    fn resize_client(&mut self) {
        let (width, height) = (self.rect.width, self.body_h());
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

    pub(super) fn fit(&mut self, view: Size) {
        if self.overlay {
            self.rect = Rectangle::new(Point::ORIGIN, view);
            self.resize_client();
            return;
        }
        let area = workspace(view);
        let r = &mut self.rect;
        if self.restore.is_some() {
            *r = area;
        }
        r.width = r.width.round().max(280.).min(area.width);
        r.height = r.height.round().max(BAR + 200.).min(area.height);
        r.x = r.x.round().clamp(0., area.width - r.width);
        r.y = r.y.round().clamp(0., area.height - r.height);
        self.resize_client();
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
    /// The launcher overlay form (full viewport, above every window).
    pub(super) fn is_overlay(&self) -> bool {
        self.window.as_ref().is_some_and(|w| w.overlay)
    }

    pub(super) fn visible(&self) -> bool {
        self.window
            .as_ref()
            .is_none_or(|w| !w.minimized && w.closing.is_none())
    }
}

#[derive(Clone, Copy)]
pub(super) enum Capture {
    Drag(u64, f32, f32),
    Resize(u64, f32, f32),
    Content(u64),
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
        let (tx, rx) = mpsc::channel();
        win.incoming = Some(rx);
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

    /// Stacking order of the spawned apps, back to front: ordinary windows
    /// in their raise order, then the overlay forms on top.
    pub(super) fn z_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.spawned.len()).collect();
        order.sort_by_key(|&i| self.spawned[i].is_overlay());
        order
    }

    pub(super) fn focus_slot(&self) -> Option<u64> {
        self.z_order()
            .into_iter()
            .rev()
            .map(|i| &self.spawned[i])
            .find(|s| s.visible())
            .and_then(|s| s.record.slot)
    }
    fn win(&mut self, slot: u64) -> Option<&mut VirtualWindow> {
        self.spawned
            .iter_mut()
            .find(|s| s.record.slot == Some(slot))?
            .window
            .as_mut()
    }
    pub(super) fn notify_focus(&mut self, focus: bool) {
        if let Some(c) = self
            .focus_slot()
            .and_then(|s| self.win(s))
            .and_then(|w| w.client.as_mut())
        {
            c.forward_focus(focus);
        }
    }
    pub(super) fn raise_slot(&mut self, slot: u64) {
        let Some(i) = self
            .spawned
            .iter()
            .position(|s| s.record.slot == Some(slot))
        else {
            return;
        };
        if let Some(h) = self.spawned[i].record.hwnd {
            native_dock::win32::focus_window(NativeHwnd(h));
            return;
        }
        if self.focus_slot() == Some(slot) {
            return;
        }
        self.notify_focus(false);
        let mut app = self.spawned.remove(i);
        if let Some(w) = &mut app.window {
            w.minimized = false;
        }
        self.spawned.push(app);
        self.notify_focus(true);
        self.sync_shell_projection(true);
    }
    pub(super) fn minimize_slot(&mut self, slot: u64) {
        let Some(w) = self.win(slot) else { return };
        if let Some(c) = &mut w.client {
            c.forward_focus(false);
        }
        w.minimized = true;
        self.notify_focus(true);
        self.sync_shell_projection(true);
    }
    pub(super) fn close_slot(&mut self, slot: u64) {
        if let Some(item) = self
            .spawned
            .iter_mut()
            .find(|s| s.record.slot == Some(slot))
        {
            if let Some(w) = &mut item.window {
                w.close();
            } else if let Some(h) = item.record.hwnd {
                let _ = native_dock::win32::request_close(NativeHwnd(h));
            }
        }
        self.notify_focus(true);
        self.sync_shell_projection(true);
    }
    fn hit_window(&self) -> Option<u64> {
        let (x, y) = self.cursor;
        if self.shell.as_ref().is_some_and(|s| {
            s.notes_visible
                || (s.dashboard_visible && y < 204. && (x - self.viewport.width / 2.).abs() < 360.)
        }) {
            return None;
        }
        // An overlay yields the taskbar band to the bar: its panel sits mid
        // screen, so the bar's launcher button can toggle it closed.
        let bar_top = self.viewport.height - SHELL_BAND_H;
        self.z_order()
            .into_iter()
            .rev()
            .map(|i| &self.spawned[i])
            .filter(|s| s.visible())
            .filter_map(|s| s.window.as_ref())
            .find(|w| w.rect.contains(Point::new(x, y)) && (!w.overlay || y < bar_top))
            .map(|w| w.slot)
    }

    /// The visible launcher overlay, if any (Esc arbitration and summon
    /// toggling read it).
    fn launcher_slot(&self) -> Option<u64> {
        self.spawned
            .iter()
            .find(|s| s.is_overlay() && s.visible())
            .and_then(|s| s.record.slot)
    }

    /// Summon is a two-state toggle for the launcher (switcher parity): a
    /// visible overlay closes, a hidden one reopens.
    pub(super) fn toggle_launcher(&mut self) {
        let Some(item) = self
            .spawned
            .iter()
            .find(|s| s.record.app == surface_io::LAUNCHER_ID && s.window.is_some())
        else {
            return;
        };
        let Some(slot) = item.record.slot else { return };
        if item.visible() {
            eprintln!("[session] launcher overlay hidden (summon toggle)");
            self.minimize_slot(slot);
        } else {
            eprintln!("[session] launcher overlay shown (summon toggle)");
            self.raise_slot(slot);
        }
    }

    /// Hide the launcher overlay (it has launched something, or Esc).
    pub(super) fn dismiss_launcher(&mut self) {
        if let Some(slot) = self.launcher_slot() {
            self.minimize_slot(slot);
            self.sync_shell_projection(true);
        }
    }
    pub(super) fn live(&mut self, input: &rqhost::LiveInput) {
        // Esc closes the launcher overlay before the key reaches any app.
        if let rqhost::LiveInput::KeyPressed { key: 0x1B, .. } = input {
            if self.launcher_slot().is_some() {
                self.dismiss_launcher();
                return;
            }
        }
        let slot = if matches!(input, rqhost::LiveInput::Wheel { .. }) {
            self.hit_window()
        } else {
            self.focus_slot()
        };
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
    pub(super) fn pointer(&mut self, event: Option<(MouseButton, bool)>) -> bool {
        let (px, py) = self.cursor;
        let view = self.viewport;
        let modifiers = self.modifiers;
        let capture = self.capture;
        if matches!(event, Some((_, false))) {
            self.capture = None;
        }
        let slot = match capture {
            Some(Capture::Drag(slot, dx, dy)) => {
                if let Some(w) = self.win(slot) {
                    w.rect.x = px - dx;
                    w.rect.y = py - dy;
                    w.fit(view);
                }
                return true;
            }
            Some(Capture::Resize(slot, dx, dy)) => {
                if let Some(w) = self.win(slot) {
                    w.rect.width = (px + dx - w.rect.x).min(view.width - w.rect.x);
                    w.rect.height = (py + dy - w.rect.y).min(workspace(view).height - w.rect.y);
                    w.fit(view);
                }
                return true;
            }
            Some(Capture::Chrome) => return true,
            Some(Capture::Content(slot)) => slot,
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
        let (x, y) = (px - r.x, py - r.y - if w.overlay { 0. } else { BAR });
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
                    w.fit(view);
                } else if right <= 3. * CONTROL {
                    self.minimize_slot(slot);
                } else if w.restore.is_none() {
                    self.capture = Some(Capture::Drag(slot, x, py - r.y));
                    return true;
                }
                self.capture = Some(Capture::Chrome);
            }
            return true;
        }
        if capture.is_none()
            && !w.overlay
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
        if pressed {
            self.capture = Some(Capture::Content(slot));
        }
        true
    }
}

// Our frames have opaque backplates. Only these rectangles may occlude lower
// content. Shell overlays and shadows must never enter this subtraction.
// The panel shader anti-aliases its outside edges. At fractional DPI, an
// edge can cut through a physical pixel. Its background is still required
// there, as well as under the offset shadow outside the panel.
/// Title bar height of a window (none for the overlay form).
fn r_bar(w: &VirtualWindow) -> f32 {
    if w.overlay {
        0.
    } else {
        BAR
    }
}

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
    /// Overlay form: skip the list's opaque background clear so the desktop
    /// shows through the app's translucent scrim.
    drop_clear: bool,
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
            let stripped;
            let list = if self.drop_clear {
                stripped = {
                    let mut l = self.list.clone();
                    l.clear = None;
                    // The client prefixes every frame with an opaque
                    // full-size backplate (the tiled compositor relies on
                    // it). An overlay must not paint it, or it hides the
                    // desktop its scrim is meant to dim.
                    let full = l.ops.first().is_some_and(|op| {
                        matches!(
                            op,
                            DisplayOp::Quad {
                                rect,
                                fill: crate::ui::desktop_protocol::message::Fill::Color(c),
                                ..
                            }
                                if c.a == 255
                                    && rect.x <= 0.
                                    && rect.y <= 0.
                                    && rect.w >= b.size().width
                                    && rect.h >= b.size().height
                        )
                    });
                    if full {
                        l.ops.remove(0);
                    }
                    l
                };
                &stripped
            } else {
                self.list
            };
            let layers = crate::ui::iced::broker_surface::paint_display_list(
                renderer,
                list,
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
        for item in self.z_order().into_iter().rev().map(|i| &self.spawned[i]) {
            let Some(w) = &item.window else { continue };
            if !item.visible() {
                w.replay.borrow_mut().take();
                continue;
            }
            let body = Rectangle {
                y: w.rect.y + r_bar(w),
                height: w.rect.height - r_bar(w),
                ..w.rect
            };
            let exposed = !visible_parts(body, covers.iter().copied()).is_empty();
            // An overlay is translucent: it never hides what is beneath.
            if !w.overlay {
                covers.push(opaque_panel(w.rect));
            }
            if !exposed {
                w.replay.borrow_mut().take();
                continue;
            }
            let client = w.client.as_ref();
            revisions.push((w.slot, client.map_or(0, |c| c.visual_revision)));
            dynamic |= client.and_then(rqhost::composed_v2).is_some_and(continuous);
        }
        let dirty = revisions != self.visible_revisions;
        self.visible_revisions = revisions;
        dynamic || dirty
    }

    pub(super) fn window_layers<'a>(&'a self, layers: &mut Vec<Element<'a, DesktopHostMsg>>) {
        use iced::widget::{column, mouse_area, row, text};
        let visible: Vec<_> = self
            .z_order()
            .into_iter()
            .filter_map(|i| Some((&self.spawned[i].record, self.spawned[i].window.as_ref()?)))
            .filter(|(record, _)| {
                self.spawned
                    .iter()
                    .find(|s| s.record.slot == record.slot)
                    .is_some_and(|s| s.visible())
            })
            .collect();
        for (i, (record, w)) in visible.iter().enumerate() {
            let r = w.rect;
            let bar = r_bar(w);
            let body = Rectangle {
                y: r.y + bar,
                height: r.height - bar,
                ..r
            };
            let covers = || {
                visible[i + 1..]
                    .iter()
                    .filter(|(_, w)| !w.overlay)
                    .map(|(_, w)| opaque_panel(w.rect))
            };
            if visible_parts(r, covers()).is_empty() {
                continue;
            }
            let focused = i + 1 == visible.len();
            // Overlay form: the app surface alone, at the viewport, without
            // title bar, backplate or shadow (it paints its own scrim).
            if w.overlay {
                if let Some(list) = w.client.as_ref().and_then(rqhost::composed_v2) {
                    layers.push(
                        Element::new(Body {
                            window: w,
                            revision: w.client.as_ref().unwrap().visual_revision,
                            list,
                            parts: vec![body],
                            scale: self.scale,
                            drop_clear: true,
                        })
                        .into(),
                    );
                }
                continue;
            }
            let dark = self.config.dark_theme;
            let icon_handle = self
                .registry
                .iter()
                .find(|e| e.id == record.app)
                .and_then(|e| icon_file::load_sized(&e.icon, true, 18.0));
            let mut title_row: iced::widget::Row<'a, DesktopHostMsg> =
                iced::widget::Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center);
            if let Some(handle) = icon_handle {
                title_row = title_row.push(
                    iced::widget::image(handle)
                        .width(Length::Fixed(18.0))
                        .height(Length::Fixed(18.0)),
                );
            }
            title_row = title_row.push(text(record.title.as_str()).size(13));
            let title = container(title_row)
                .width(Length::Fill)
                .padding(iced::Padding::default().left(10))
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
                        drop_clear: false,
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
        assert!(parts.iter().any(|p| p.contains(Point::new(600., 1372.5 / 2.25))));
        assert!(!parts.iter().any(|p| p.contains(Point::new(600., 608.))));
        let full = Rectangle::new(Point::ORIGIN, Size::new(1200., 744.));
        assert!(visible_parts(body, [opaque_panel(full)].into_iter()).is_empty());
    }

    #[test]
    fn stale_routes_never_bind_to_a_reopened_window() {
        let view = Size::new(1200., 800.);
        let mut old = VirtualWindow::new(6, view, "012-clock");
        assert!(old.accepts_route(6));
        old.close();
        assert!(!old.accepts_route(6));
        let mut next = VirtualWindow::new(7, view, "012-clock");
        assert!(!next.accepts_route(6));
        assert!(next.accepts_route(7));
        let (_tx, rx) = mpsc::channel();
        next.incoming = Some(rx);
        assert!(!next.accepts_route(7));
    }

    #[test]
    fn resize_keeps_titlebar_and_controls_in_workspace() {
        let view = Size::new(640., 460.);
        let mut win = VirtualWindow::new(7, view, "011-calculator");
        win.rect.x = 2000.;
        win.rect.y = -800.;
        win.fit(view);
        assert_eq!(win.rect.x + win.rect.width, view.width);
        assert_eq!(win.rect.y, 0.);
        assert!(win.rect.height <= view.height - SHELL_BAND_H);
    }
}
