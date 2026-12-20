//! Pure VM-free outproc compiled-shell desktop host (Stage 3 / post-PLAN-1319).
//!
//! Replaces the retired in-process `DynamicComponent` / `AutoVM` desktop session
//! with:
//! - Out-of-process compiled `shell-pack` (`auto.exe run --autodesk-shell`)
//!   connected over the typed `Broker` IPC channel and rendered via
//!   [`crate::ui::iced::broker_surface::drawlist_element`];
//! - Out-of-process `launch:"ace"` child dispatch via [`AceLauncher`],
//!   loopback `/api/health` daemon discovery, desktop RQ or explicit native windows, and
//!   the process-wide ACE dispatch ledger (`publish_ace_ledger`).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use iced::widget::{container, Stack};
use iced::{Alignment, Element, Event, Length, Size, Task};

use crate::ui::app_registry::{
    aggregate_scan, host_extra_roots, manifest_daemon_lookup_in_root, AppRegistryEntry, ScanOptions,
};
use crate::ui::desktop_config::{
    ensure_desktop_icons_seeded, load as load_desktop_config, DesktopConfig,
};
use crate::ui::desktop_protocol::broker::{Broker, Incubation};
use crate::ui::desktop_protocol::host::SurfaceStore;
use crate::ui::desktop_protocol::message::{
    shell_face, surface_role, ControlMsg, DrawList, FrameMode, FrameMsg, HandshakeMsg, InputMsg,
    MouseButton, ProtocolMsg, WRect, WelcomeSurface,
};
use crate::ui::desktop_protocol::transport::{self, Transport};
use crate::ui::iced::broker_surface::drawlist_element;
use crate::ui::iced::renderer::{
    current_host_exit_since, host_exit_generation, host_exit_window_begin, host_exit_window_end,
    shadcn_theme, startup_window_size, DesktopOptions, INTER_FONT, INTER_FONT_MEDIUM,
    INTER_FONT_REGULAR, INTER_FONT_SEMIBOLD,
};
use crate::ui::native_dock::{self, NativeHwnd, Rect as DockRect};
use crate::ui::session::{
    publish_ace_ledger, take_pending_ace_launches, AceAppRecord, AceAppState, AceLaunch,
    ACE_DISPATCH_ERROR_PREFIX,
};
use crate::ui::shell_projection::{
    DesktopIconEntry, DesktopSurfaceSnapshot, DockPin, ShellProjection, ShellWin, ShellWorkspace,
};
use crate::ui::theme_policy;
use crate::AppResult;

const SHELL_BAND_H: f32 = 56.0;
const BG_WID: u64 = 1;
const CHROME_WID: u64 = 2;
const SWITCHER_WID: u64 = 3;
const NOTES_WID: u64 = 4;
const DASHBOARD_WID: u64 = 5;

#[derive(Debug, Clone)]
pub(super) enum DesktopHostMsg {
    Tick,
    WindowOpened(iced::window::Id),
    Resized(f32, f32),
    Scale(f32),
    Modifiers(u8),
    Live(rqhost::LiveInput),
    Focus(bool),
    PointerMoved(f32, f32),
    PointerPressed(MouseButton),
    PointerReleased(MouseButton),
    CloseRequested,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DesktopBusCmd {
    Activate(String),
    FocusWid(u64),
    CloseWid(u64),
    Minimize(u64),
    DockPin(String),
    DockUnpin(String),
    DashboardToggle,
    NotesToggle,
    Shutdown,
    Other,
}

pub(crate) fn parse_desktop_bus_cmd(record: &str) -> DesktopBusCmd {
    let mut parts = record.split('\t');
    match (parts.next(), parts.next()) {
        (Some("activate"), Some(id)) if !id.is_empty() => DesktopBusCmd::Activate(id.to_string()),
        (Some("focus") | Some("focus_native"), Some(w)) => w
            .trim_start_matches('N')
            .parse::<u64>()
            .map(DesktopBusCmd::FocusWid)
            .unwrap_or(DesktopBusCmd::Other),
        (Some("close") | Some("close_native"), Some(w)) => w
            .trim_start_matches('N')
            .parse::<u64>()
            .map(DesktopBusCmd::CloseWid)
            .unwrap_or(DesktopBusCmd::Other),
        (Some("win_min"), Some(w)) => w
            .parse()
            .map(DesktopBusCmd::Minimize)
            .unwrap_or(DesktopBusCmd::Other),
        (Some("dock_pin"), Some(id)) if !id.is_empty() => DesktopBusCmd::DockPin(id.to_string()),
        (Some("dock_unpin"), Some(id)) if !id.is_empty() => {
            DesktopBusCmd::DockUnpin(id.to_string())
        }
        (Some("dashboard_toggle"), _) => DesktopBusCmd::DashboardToggle,
        (Some("notes_toggle"), _) => DesktopBusCmd::NotesToggle,
        (Some("shutdown"), _) => DesktopBusCmd::Shutdown,
        _ => DesktopBusCmd::Other,
    }
}

pub(crate) fn default_broker_pipe_for_pid(pid: u32) -> String {
    if let Ok(explicit) = std::env::var("AUTO_DESK_BROKER_PIPE") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    format!("autodesk-broker-{pid}")
}

fn daemon_env_key(name: &str) -> String {
    let upper: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("{upper}_DAEMON")
}

fn resolve_auto_binary() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("AUTO_BIN") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    let exe = std::env::current_exe().ok()?;
    let bin_name = if cfg!(windows) { "auto.exe" } else { "auto" };
    let mut dir = exe.parent();
    for _ in 0..4 {
        let Some(d) = dir else { break };
        let candidate = d.join(bin_name);
        if candidate.is_file() {
            return Some(candidate);
        }
        dir = d.parent();
    }
    None
}

fn probe_loopback_health(port: u16) -> Option<String> {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(500)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    stream
        .write_all(b"GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .ok()?;
    let mut buf = [0u8; 256];
    let n = stream.read(&mut buf).ok()?;
    let head = String::from_utf8_lossy(&buf[..n]);
    let status_line = head.lines().next().unwrap_or("");
    if status_line.starts_with("HTTP/1.1 2") || status_line.starts_with("HTTP/1.0 2") {
        Some(format!("http://127.0.0.1:{port}"))
    } else {
        None
    }
}

fn resolve_apps_dir(opts: &DesktopOptions) -> PathBuf {
    if let Some(dir) = &opts.apps_dir {
        return dir.clone();
    }
    if let Some(root) = std::env::var_os("AUTO_OS_ROOT") {
        return PathBuf::from(root).join("apps");
    }
    PathBuf::from("apps")
}

fn resolve_manifest_root(apps_dir: &Path) -> PathBuf {
    if let Some(parent) = apps_dir.parent() {
        if parent.join("apps.manifest").is_file() {
            return parent.to_path_buf();
        }
    }
    if let Some(root) = std::env::var_os("AUTO_OS_ROOT") {
        let p = PathBuf::from(root);
        if p.join("apps.manifest").is_file() {
            return p;
        }
    }
    PathBuf::from(".")
}

struct ShellConn {
    end: Box<dyn Transport + Send>,
    surfaces: SurfaceStore,
    wid_to_surface: BTreeMap<u64, (u64, u8)>,
    dashboard_visible: bool,
    notes_visible: bool,
    last_proj_fp: Option<String>,
    last_clock_min: Option<u64>,
}

impl ShellConn {
    fn face_drawlist(&self, wid: u64) -> Option<&DrawList> {
        let (surf, _) = self.wid_to_surface.get(&wid)?;
        self.surfaces.front(*surf)
    }

    fn send_projection_push(&mut self, face: u8, payload: Vec<u8>) {
        let _ = self
            .end
            .send(&ProtocolMsg::Control(ControlMsg::ShellProjectionPush {
                face,
                payload,
            }));
    }

    fn push_clock(&mut self, time: &str, date: &str) {
        let _ = self
            .end
            .send(&ProtocolMsg::Control(ControlMsg::ShellClockTick {
                face: shell_face::SHELL,
                time: time.to_string(),
                date: date.to_string(),
            }));
    }
}

#[path = "desktop_surface_io.rs"]
mod surface_io;

#[path = "desktop_rq.rs"]
mod desktop_rq;
use crate::ui::desktop_protocol::rqhost;
use desktop_rq::{Capture, VirtualWindow};

struct SpawnedApp {
    window: Option<VirtualWindow>,
    surface: Option<surface_io::Surface>,
    record: AceAppRecord,
    child: Child,
}

pub(crate) struct DesktopHostState {
    opts: DesktopOptions,
    window_id: Option<iced::window::Id>,
    viewport: Size,
    cursor: (f32, f32),
    capture: Option<Capture>,
    scale: f32,
    modifiers: u8,
    config: DesktopConfig,
    apps_dir: PathBuf,
    manifest_root: PathBuf,
    registry: Vec<AppRegistryEntry>,
    boot_launched: bool,
    visible_revisions: Vec<(u64, u64)>,
    shutting_down: bool,
    next_slot: u64,
    generations: BTreeMap<String, u32>,
    spawned: Vec<SpawnedApp>,
    reaping_children: Vec<Child>,
    exited_records: Vec<AceAppRecord>,
    dock_pinned: Vec<String>,
    // Broker + compiled outproc shell state
    broker_pipe: String,
    broker_stop: Arc<AtomicBool>,
    broker_rx: mpsc::Receiver<Incubation>,
    shell_child: Option<Child>,
    shell: Option<ShellConn>,
}

impl Drop for DesktopHostState {
    fn drop(&mut self) {
        self.cleanup_processes();
    }
}

impl DesktopHostState {
    fn boot(opts: DesktopOptions) -> Self {
        let viewport = startup_window_size();
        let config = load_desktop_config();
        ensure_desktop_icons_seeded();
        let dock_pinned = config.dock_pinned.clone();
        let apps_dir = resolve_apps_dir(&opts);
        let manifest_root = resolve_manifest_root(&apps_dir);
        let extra = host_extra_roots();
        let registry = aggregate_scan(&apps_dir, &extra, &ScanOptions::default());
        let visible_count = registry.iter().filter(|e| e.desktop_visible).count();
        crate::syslog!(
            crate::ui::syslog::SyslogLevel::Info,
            "host",
            "[session] app registry: {} entries ({} desktop-visible) from {}",
            registry.len(),
            visible_count,
            apps_dir.display()
        );

        let broker_pipe = default_broker_pipe_for_pid(std::process::id());
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let pipe_bg = broker_pipe.clone();
        let _ = std::thread::Builder::new()
            .name("autodesk-broker-serve".into())
            .spawn(move || {
                let mut broker = Broker::on_pipe(pipe_bg);
                while !stop_bg.load(Ordering::Relaxed) {
                    match broker.serve_once() {
                        Ok(Some(inc)) => {
                            if tx.send(inc).is_err() {
                                break;
                            }
                        }
                        Ok(None) => {}
                        Err(_) => {
                            if stop_bg.load(Ordering::Relaxed) {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                }
            });

        let shell_child = spawn_compiled_shell_child(&broker_pipe, viewport);

        Self {
            opts,
            window_id: None,
            viewport,
            cursor: (0.0, 0.0),
            capture: None,
            scale: 1.,
            modifiers: 0,
            config,
            apps_dir,
            manifest_root,
            registry,
            boot_launched: false,
            visible_revisions: Vec::new(),
            shutting_down: false,
            next_slot: 0,
            generations: BTreeMap::new(),
            spawned: Vec::new(),
            reaping_children: Vec::new(),
            exited_records: Vec::new(),
            dock_pinned,
            broker_pipe,
            broker_stop: stop,
            broker_rx: rx,
            shell_child,
            shell: None,
        }
    }

    fn cleanup_processes(&mut self) {
        if self.broker_stop.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = transport::connect(&self.broker_pipe, 30);
        if let Some(conn) = self.shell.as_mut() {
            let _ = conn
                .end
                .send(&ProtocolMsg::Control(ControlMsg::Close { wid: BG_WID }));
        }
        self.shell = None;
        if let Some(mut child) = self.shell_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        for app in &mut self.spawned {
            let _ = app.child.kill();
            let _ = app.child.wait();
        }
        self.spawned.clear();
        for mut child in self.reaping_children.drain(..) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn update(&mut self, msg: DesktopHostMsg) -> Task<DesktopHostMsg> {
        if self.shutting_down {
            return Task::none();
        }
        #[cfg(feature = "desktop-rq-present")]
        if !matches!(msg, DesktopHostMsg::Tick) {
            iced_wgpu::window::compositor::desktop_redraw(true);
        }
        match msg {
            DesktopHostMsg::WindowOpened(win_id) => {
                self.window_id = Some(win_id);
                let scale =
                    iced::window::scale_factor(win_id).map(|s| DesktopHostMsg::Scale(s as f32));
                return if self.opts.fullscreen {
                    Task::batch([
                        scale,
                        iced::window::set_mode(win_id, iced::window::Mode::Fullscreen),
                    ])
                } else {
                    scale
                };
            }
            DesktopHostMsg::Resized(w, h) => {
                if w >= 100.0 && h >= 100.0 {
                    self.viewport = Size::new(w, h);
                    for window in self.spawned.iter_mut().filter_map(|s| s.window.as_mut()) {
                        window.fit(self.viewport);
                    }
                    return self
                        .window_id
                        .map(|id| {
                            iced::window::scale_factor(id).map(|s| DesktopHostMsg::Scale(s as f32))
                        })
                        .unwrap_or_else(Task::none);
                }
            }
            DesktopHostMsg::Scale(scale) => self.scale = scale,
            DesktopHostMsg::Modifiers(modifiers) => self.modifiers = modifiers,
            DesktopHostMsg::Focus(active) => {
                if !active {
                    self.capture = None;
                    self.modifiers = 0;
                }
                self.notify_focus(active);
            }
            DesktopHostMsg::Live(input) => self.live(&input),
            DesktopHostMsg::PointerMoved(x, y) => {
                self.cursor = (x, y);
                if self.pointer(None) {
                    return Task::none();
                }
                let (wid, lx, ly) = self.hit_surface(x, y);
                if let Some(conn) = self.shell.as_mut() {
                    let _ = conn.end.send(&ProtocolMsg::Input(InputMsg::PointerMoved {
                        wid,
                        x: lx,
                        y: ly,
                    }));
                }
            }
            DesktopHostMsg::PointerPressed(button) => {
                if self.pointer(Some((button, true))) {
                    return Task::none();
                }
                let (wid, lx, ly) = self.hit_surface(self.cursor.0, self.cursor.1);
                if let Some(conn) = self.shell.as_mut() {
                    let _ = conn.end.send(&ProtocolMsg::Input(InputMsg::PointerPressed {
                        wid,
                        button,
                        x: lx,
                        y: ly,
                        modifiers: 0,
                    }));
                }
            }
            DesktopHostMsg::PointerReleased(button) => {
                if self.pointer(Some((button, false))) {
                    return Task::none();
                }
                let (wid, lx, ly) = self.hit_surface(self.cursor.0, self.cursor.1);
                if let Some(conn) = self.shell.as_mut() {
                    let _ = conn
                        .end
                        .send(&ProtocolMsg::Input(InputMsg::PointerReleased {
                            wid,
                            button,
                            x: lx,
                            y: ly,
                            modifiers: 0,
                        }));
                }
            }
            DesktopHostMsg::CloseRequested => {
                self.shutting_down = true;
                self.cleanup_processes();
                return iced::exit();
            }
            DesktopHostMsg::Tick => {
                if host_exit_generation() > current_host_exit_since() {
                    eprintln!(
                        "[session] host exit requested — closing the session (PLAN-815 T-05)"
                    );
                    self.shutting_down = true;
                    self.cleanup_processes();
                    return iced::exit();
                }

                // 1. Accept outproc compiled shell when broker hands it over.
                while let Ok(inc) = self.broker_rx.try_recv() {
                    if inc.adopt {
                        self.attach_application(inc);
                    } else {
                        self.attach_shell_incubation(inc);
                    }
                }

                // 2. Dispatch boot apps once.
                if !self.boot_launched {
                    self.boot_launched = true;
                    let boot_ids = self.opts.boot_launch.clone();
                    for id in boot_ids {
                        self.launch_or_activate(&id);
                    }
                }

                // 3. Drain runtime ACE launch requests (`request_ace_launch`).
                for id in take_pending_ace_launches() {
                    self.launch_or_activate(&id);
                }

                for slot in crate::ui::session::take_pending_closes() {
                    self.close_slot(slot);
                }
                // Advance application surfaces even while hidden to return frame credits.
                let changed = self.poll_ace_children();

                // 5. Pump attached outproc shell frames + DesktopBus commands.
                let (should_shutdown, shell_changed) = self.pump_shell();
                if should_shutdown {
                    self.shutting_down = true;
                    self.cleanup_processes();
                    return iced::exit();
                }

                // 6. Push updated shell projection + clock when needed.
                self.sync_shell_projection(changed);
                let _redraw = self.visible_changes() || shell_changed || changed;
                #[cfg(feature = "desktop-rq-present")]
                iced_wgpu::window::compositor::desktop_redraw(_redraw);
            }
        }
        Task::none()
    }

    fn hit_surface(&self, x: f32, y: f32) -> (u64, f32, f32) {
        let chrome_top = (self.viewport.height - SHELL_BAND_H).max(0.0);
        if y >= chrome_top {
            (CHROME_WID, x, y - chrome_top)
        } else {
            (BG_WID, x, y)
        }
    }

    fn attach_shell_incubation(&mut self, mut inc: Incubation) {
        let Some(Ok(ProtocolMsg::Handshake(HandshakeMsg::Hello { surfaces, .. }))) =
            inc.end.recv_wait(5000)
        else {
            return;
        };
        let mut store = SurfaceStore::new();
        let vw = self.viewport.width.max(320.0);
        let vh = self.viewport.height.max(240.0);
        let bg_surf = store.alloc(vw, vh);
        let mut wid_to_surface = BTreeMap::new();
        wid_to_surface.insert(BG_WID, (bg_surf, shell_face::DESKTOP_SURFACE));

        let mut extra_surfaces = Vec::new();
        let mut overlay_count = 0usize;
        for decl in surfaces.into_iter().skip(1) {
            let (wid, face, w, h, rect) = if decl.role == surface_role::CHROME {
                (
                    CHROME_WID,
                    shell_face::SHELL,
                    vw,
                    SHELL_BAND_H,
                    WRect::new(0.0, (vh - SHELL_BAND_H).max(0.0), vw, SHELL_BAND_H),
                )
            } else if decl.role == surface_role::DASHBOARD {
                (
                    DASHBOARD_WID,
                    shell_face::DASHBOARD,
                    720.0,
                    204.0,
                    WRect::new(((vw - 720.0) * 0.5).max(0.0), 40.0, 720.0, 204.0),
                )
            } else {
                overlay_count += 1;
                let (wid, face) = match overlay_count {
                    1 => (SWITCHER_WID, shell_face::SWITCHER),
                    _ => (NOTES_WID, shell_face::NOTIFICATION_CENTER),
                };
                (wid, face, vw, vh, WRect::new(0.0, 0.0, vw, vh))
            };
            let surf_id = store.alloc(w, h);
            wid_to_surface.insert(wid, (surf_id, face));
            extra_surfaces.push(WelcomeSurface {
                role: decl.role,
                wid,
                surface: surf_id,
                rect,
            });
        }

        let welcome = ProtocolMsg::Handshake(HandshakeMsg::Welcome {
            app_id: 0,
            wid: BG_WID,
            surface: bg_surf,
            rect: WRect::new(0.0, 0.0, vw, vh),
            frame_mode: FrameMode::Commands,
            extra_surfaces,
        });
        if inc.end.send(&welcome).is_err() {
            return;
        }
        eprintln!(
            "[autodesk-broker] shell attached (dual-surface bg={BG_WID} chrome={CHROME_WID} overlays={overlay_count})"
        );
        self.shell = Some(ShellConn {
            end: inc.end,
            surfaces: store,
            wid_to_surface,
            dashboard_visible: false,
            notes_visible: false,
            last_proj_fp: None,
            last_clock_min: None,
        });
        self.push_initial_desktop_surface();
        self.sync_shell_projection(true);
    }

    fn push_initial_desktop_surface(&mut self) {
        let icons: Vec<DesktopIconEntry> = self
            .registry
            .iter()
            .filter(|e| e.desktop_visible)
            .take(16)
            .map(|e| DesktopIconEntry {
                id: e.id.clone(),
                icon: e.icon.clone(),
                label: e.title_zh.clone().unwrap_or_else(|| e.title.clone()),
                src: "custom".to_string(),
                color: String::new(),
            })
            .collect();
        let snap = DesktopSurfaceSnapshot {
            icons,
            bg: if self.config.dark_theme {
                "#0b1120".to_string()
            } else {
                "#e2e8f0".to_string()
            },
            label_dark: self.config.dark_theme,
            running_csv: self.running_csv(),
            fp: "init".to_string(),
            ..Default::default()
        };
        let mut buf = Vec::new();
        snap.wire_encode(&mut buf);
        if let Some(conn) = self.shell.as_mut() {
            conn.send_projection_push(shell_face::DESKTOP_SURFACE, buf);
        }
    }

    fn pump_shell(&mut self) -> (bool, bool) {
        let mut bus_cmds = Vec::new();
        let mut any_frame = false;
        {
            let Some(conn) = self.shell.as_mut() else {
                return (false, false);
            };
            while let Some(item) = conn.end.try_recv() {
                let Ok(msg) = item else {
                    break;
                };
                match msg {
                    ProtocolMsg::Frame(FrameMsg::FrameReady {
                        wid,
                        frame_id,
                        slot,
                        payload,
                        ..
                    }) => {
                        if let Some((surf_id, _)) = conn.wid_to_surface.get(&wid).copied() {
                            any_frame |= conn.surfaces.front(surf_id) != Some(&payload);
                            conn.surfaces.compose(surf_id, slot, payload);
                            let _ = conn.end.send(&ProtocolMsg::Frame(FrameMsg::FrameAck {
                                wid,
                                frame_id,
                                slot,
                            }));
                        }
                    }
                    ProtocolMsg::Control(ControlMsg::DesktopBus { record, .. }) => {
                        bus_cmds.push(parse_desktop_bus_cmd(&record));
                    }
                    _ => {}
                }
            }
        }
        let mut should_shutdown = false;
        any_frame |= !bus_cmds.is_empty();
        for cmd in bus_cmds {
            match cmd {
                DesktopBusCmd::Activate(id) => {
                    let (status, detail) = self.launch_or_activate(&id);
                    self.launcher_receipt(&id, status, &detail);
                }
                DesktopBusCmd::FocusWid(wid) => {
                    self.raise_slot(wid);
                }
                DesktopBusCmd::CloseWid(wid) => {
                    self.close_slot(wid);
                }
                DesktopBusCmd::Minimize(wid) => {
                    self.minimize_slot(wid);
                }
                DesktopBusCmd::DockPin(id) => {
                    if !self.dock_pinned.iter().any(|x| x == &id) {
                        self.dock_pinned.push(id);
                    }
                }
                DesktopBusCmd::DockUnpin(id) => {
                    self.dock_pinned.retain(|x| x != &id);
                }
                DesktopBusCmd::DashboardToggle => {
                    if let Some(conn) = self.shell.as_mut() {
                        conn.dashboard_visible = !conn.dashboard_visible;
                    }
                }
                DesktopBusCmd::NotesToggle => {
                    if let Some(conn) = self.shell.as_mut() {
                        conn.notes_visible = !conn.notes_visible;
                    }
                }
                DesktopBusCmd::Shutdown => {
                    should_shutdown = true;
                }
                DesktopBusCmd::Other => {}
            }
        }
        (should_shutdown, any_frame)
    }

    fn running_csv(&self) -> String {
        let mut ids: Vec<&str> = self.spawned.iter().map(|s| s.record.app.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            String::new()
        } else {
            format!(",{},", ids.join(","))
        }
    }

    fn sync_shell_projection(&mut self, force: bool) {
        let running_csv = self.running_csv();
        let running_set: BTreeSet<&str> =
            self.spawned.iter().map(|s| s.record.app.as_str()).collect();
        let focused_app = self
            .spawned
            .iter()
            .rev()
            .find(|s| s.visible())
            .map(|s| s.record.app.clone())
            .unwrap_or_default();
        let dock_pinned_csv = if self.dock_pinned.is_empty() {
            String::new()
        } else {
            format!(",{},", self.dock_pinned.join(","))
        };
        // Raising a window must not rearrange the dock under the pointer.
        let mut by_launch: Vec<_> = self.spawned.iter().collect();
        by_launch.sort_by_key(|s| s.record.slot);
        let wins: Vec<ShellWin> = by_launch
            .into_iter()
            .map(|s| {
                let is_focused = s.record.app == focused_app;
                let pinned = self.dock_pinned.iter().any(|p| p == &s.record.app);
                ShellWin {
                    wid: s
                        .record
                        .slot
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| s.record.pid.to_string()),
                    title: s.record.title.clone(),
                    focused: is_focused,
                    workspace: Some(1),
                    native: false,
                    app: s.record.app.clone(),
                    icon: self
                        .registry
                        .iter()
                        .find(|e| e.id == s.record.app)
                        .map(|e| e.icon.clone())
                        .unwrap_or_else(|| "app-window".to_string()),
                    pager: true,
                    pinned,
                    dup_app: false,
                }
            })
            .collect();
        let dock_pins: Vec<DockPin> = self
            .dock_pinned
            .iter()
            .map(|id| DockPin {
                id: id.clone(),
                icon: self
                    .registry
                    .iter()
                    .find(|e| &e.id == id)
                    .map(|e| e.icon.clone())
                    .unwrap_or_else(|| "app-window".to_string()),
                running: running_set.contains(id.as_str()),
            })
            .collect();
        let fp = format!(
            "{}|{}|{}|{}",
            wins.len(),
            running_csv,
            focused_app,
            dock_pinned_csv
        );

        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let min_bucket = secs / 60;

        let Some(conn) = self.shell.as_mut() else {
            return;
        };
        if force || conn.last_proj_fp.as_deref() != Some(&fp) {
            conn.last_proj_fp = Some(fp.clone());
            let proj = ShellProjection {
                wins,
                workspaces: vec![ShellWorkspace {
                    id: 1,
                    name: "1".to_string(),
                    current: true,
                    label: "1".to_string(),
                    more: String::new(),
                }],
                mru: Vec::new(),
                notes: Vec::new(),
                meta: "free\t".to_string(),
                running_csv,
                focused_app,
                notes_unread: 0,
                notes_badge: String::new(),
                notes_visible: conn.notes_visible,
                dock_pinned_csv,
                dock_pinned: dock_pins,
                settings_open: false,
                showdesk: false,
                dashboard_visible: conn.dashboard_visible,
                layout: "free".to_string(),
                fp,
            };
            let mut buf = Vec::new();
            proj.wire_encode(&mut buf);
            conn.send_projection_push(shell_face::SHELL, buf);
        }
        if conn.last_clock_min != Some(min_bucket) {
            conn.last_clock_min = Some(min_bucket);
            let hh = (min_bucket / 60) % 24;
            let mm = min_bucket % 60;
            conn.push_clock(&format!("{hh:02}:{mm:02}"), "Desktop");
        }
    }

    fn publish_ledger(&self) {
        let mut records: Vec<AceAppRecord> =
            Vec::with_capacity(self.exited_records.len() + self.spawned.len());
        records.extend(self.exited_records.iter().cloned());
        for item in &self.spawned {
            records.push(item.record.clone());
        }
        publish_ace_ledger(&records);
    }

    /// Starts `id` or raises its running window. Returns the launch receipt for
    /// the launcher (`status`, `detail`), see `launcher_receipt`.
    fn launch_or_activate(&mut self, id: &str) -> (&'static str, String) {
        eprintln!("[session] launch_app(ace) {id}");
        if let Some(existing) = self.spawned.iter_mut().find(|s| s.record.app == id) {
            existing.record.activations += 1;
            let slot = existing.record.slot;
            if let Some(slot) = slot {
                self.raise_slot(slot);
            }
            self.publish_ledger();
            return ("focus", format!("window slot {}", slot.unwrap_or(0)));
        }
        let Some(launcher) = self.opts.ace_launcher.clone() else {
            eprintln!("{ACE_DISPATCH_ERROR_PREFIX} {id}: no ace_launcher configured");
            return ("fail", "no ace_launcher configured".to_string());
        };
        let entry = self.registry.iter().find(|e| e.id == id);
        let title = entry
            .map(|e| e.title.clone())
            .unwrap_or_else(|| id.to_string());
        let entry_path = entry.map(|e| e.entry.clone());
        let daemon_name = entry.and_then(|e| e.daemon.clone());

        let launch_req = AceLaunch {
            app: id.to_string(),
            child_name: id.to_string(),
            title: title.clone(),
            entry: entry_path,
        };
        let mut cmd = match launcher(&launch_req) {
            Ok(cmd) => cmd,
            Err(reason) => {
                eprintln!("{ACE_DISPATCH_ERROR_PREFIX} {id}: {reason}");
                return ("fail", reason.to_string());
            }
        };

        let mut daemon_url: Option<String> = None;
        if let Some(dname) = daemon_name.as_deref() {
            match manifest_daemon_lookup_in_root(&self.manifest_root, dname) {
                Ok(Some((_dir, def))) => {
                    if let Some(url) = probe_loopback_health(def.port) {
                        cmd.env(daemon_env_key(dname), &url);
                        if let Some(port_key) = &def.env_port {
                            cmd.env(port_key, def.port.to_string());
                        }
                        daemon_url = Some(url);
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    eprintln!("[session] daemon lookup warning ({id}/{dname}): {err}");
                }
            }
        }

        let window = if self.opts.native_windows {
            cmd.env_remove("AUTO_OS_RQ_ENDPOINT");
            None
        } else {
            let mut window = VirtualWindow::new(self.next_slot + 1, self.viewport, id);
            if let Some(front) = self
                .spawned
                .iter()
                .rev()
                .find(|s| s.visible())
                .and_then(|s| s.window.as_ref())
            {
                window.place_beside(front, self.viewport);
            }
            window.prepare(&mut cmd, &self.broker_pipe, id, &title);
            Some(window)
        };
        surface_io::prepare(&mut cmd, id);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                eprintln!("{ACE_DISPATCH_ERROR_PREFIX} {id}: spawn failed: {err}");
                return ("fail", format!("spawn failed: {err}"));
            }
        };
        let pid = child.id();
        self.next_slot += 1;
        let slot = self.next_slot;
        let gen = self
            .generations
            .entry(id.to_string())
            .and_modify(|g| *g += 1)
            .or_insert(1);
        let gen_val = *gen;
        let entry_display = launch_req
            .entry
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "-".to_string());
        eprintln!("[session] ace dispatched app={id} pid={pid} slot={slot} entry={entry_display}");
        self.notify_focus(false);
        self.spawned.push(SpawnedApp {
            window,
            surface: surface_io::Surface::attach(&mut child, id, &self.registry),
            record: AceAppRecord {
                app: id.to_string(),
                pid,
                slot: Some(slot),
                hwnd: None,
                rq_surface: None,
                title,
                state: AceAppState::Starting,
                generation: gen_val,
                activations: 1,
                daemon_url,
            },
            child,
        });
        self.publish_ledger();
        ("ok", format!("pid {pid}"))
    }

    /// LAUNCHER-005: report how a launch intent from the launcher ended, so the
    /// launcher records history only for `ok` and `focus`.
    fn launcher_receipt(&self, id: &str, status: &str, detail: &str) {
        if let Some(surface) = self
            .spawned
            .iter()
            .find(|s| s.record.app == surface_io::LAUNCHER_ID)
            .and_then(|s| s.surface.as_ref())
        {
            surface.receipt(id, status, detail);
        }
    }

    fn poll_ace_children(&mut self) -> bool {
        self.reaping_children
            .retain_mut(|c| !matches!(c.try_wait(), Ok(Some(_))));
        let mut changed = false;
        let mut launches = Vec::new();
        let mut still_running = Vec::with_capacity(self.spawned.len());
        #[cfg(windows)]
        let mut idx = 0usize;
        let old_focus = self.focus_slot();
        for mut item in self.spawned.drain(..) {
            let proc_exited = matches!(item.child.try_wait(), Ok(Some(_)));
            let hwnd_gone = item
                .record
                .hwnd
                .is_some_and(|h| !native_dock::win32::is_alive(NativeHwnd(h)));
            if !proc_exited {
                if let Some(window) = item.window.as_mut() {
                    if window.poll(&mut item.record, &mut item.child) {
                        window.fit(self.viewport);
                        if let Some(c) = &mut window.client {
                            c.forward_focus(item.record.slot == old_focus);
                        }
                        changed = true;
                    }
                }
            }
            if proc_exited || hwnd_gone {
                eprintln!(
                    "[session] ace reclaimed app={} pid={} slot={:?}",
                    item.record.app, item.record.pid, item.record.slot
                );
                item.record.state = AceAppState::Exited;
                item.record.slot = None;
                item.record.hwnd = None;
                self.exited_records.push(item.record);
                if !proc_exited {
                    self.reaping_children.push(item.child);
                }
                changed = true;
                continue;
            }

            #[cfg(windows)]
            if item.window.is_none() && item.record.hwnd.is_none() {
                if let Some(hwnd) = native_dock::win32::find_top_level_by_pid(item.record.pid) {
                    let (ox, oy) = native_dock::win32::find_largest_own_window()
                        .and_then(native_dock::win32::client_origin)
                        .unwrap_or((80, 80));
                    let offset = (idx as i32) * 36;
                    let w = ((self.viewport.width * 0.6).max(360.0)) as i32;
                    let h = ((self.viewport.height - SHELL_BAND_H) * 0.72).max(280.0) as i32;
                    let _ = native_dock::win32::set_bounds(
                        hwnd,
                        DockRect::new(ox + 48 + offset, oy + 40 + offset, w, h),
                    );
                    item.record.hwnd = Some(hwnd.0);
                    item.record.state = AceAppState::Docked;
                    changed = true;
                }
            }
            #[cfg(windows)]
            {
                idx += 1;
            }
            if let Some(surface) = item.surface.as_mut() {
                if let Some(id) = surface.poll(&self.registry) {
                    launches.push(id);
                }
            }
            still_running.push(item);
        }

        self.spawned = still_running;
        if old_focus != self.focus_slot() {
            self.capture = None;
            self.notify_focus(true);
        }
        for id in launches {
            let (status, detail) = self.launch_or_activate(&id);
            self.launcher_receipt(&id, status, &detail);
            changed = true;
        }
        if changed {
            self.publish_ledger();
        }
        changed
    }
}

fn spawn_compiled_shell_child(broker_pipe: &str, viewport: Size) -> Option<Child> {
    let exe = resolve_auto_binary()?;
    let mut cmd = Command::new(&exe);
    cmd.args([
        "run",
        "--autodesk-shell",
        &format!("--autodesk-broker={broker_pipe}"),
    ]);
    cmd.env(
        "AUTO_SHELL_GEOM",
        format!("{}x{}x{}", viewport.width, viewport.height, SHELL_BAND_H),
    );
    cmd.env_remove("AUTO_SHELL_PACK");
    for (k, _) in std::env::vars() {
        if k.starts_with("NEXTEST_") {
            cmd.env_remove(k);
        }
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::null());
    if std::env::var_os("AUTO_OUTPROC_STDERR").is_some() {
        cmd.stderr(Stdio::inherit());
    } else {
        cmd.stderr(Stdio::null());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.spawn() {
        Ok(child) => Some(child),
        Err(err) => {
            eprintln!("[session] shell outproc spawn failed: {err}");
            None
        }
    }
}

fn desktop_subscription(_state: &DesktopHostState) -> iced::Subscription<DesktopHostMsg> {
    let tick = iced::time::every(Duration::from_millis(30)).map(|_| DesktopHostMsg::Tick);
    let events = iced::event::listen_with(|event, _status, window_id| match event {
        iced::Event::Window(iced::window::Event::Opened { .. }) => {
            Some(DesktopHostMsg::WindowOpened(window_id))
        }
        iced::Event::Window(iced::window::Event::CloseRequested) => {
            Some(DesktopHostMsg::CloseRequested)
        }
        iced::Event::Window(iced::window::Event::Resized(size)) => {
            Some(DesktopHostMsg::Resized(size.width, size.height))
        }
        Event::Window(iced::window::Event::Focused) => Some(DesktopHostMsg::Focus(true)),
        Event::Window(iced::window::Event::Unfocused) => Some(DesktopHostMsg::Focus(false)),
        Event::Keyboard(iced::keyboard::Event::ModifiersChanged(m)) => {
            Some(DesktopHostMsg::Modifiers(rqhost::wire_modifiers(&m)))
        }
        Event::Keyboard(kb) => rqhost::live_inputs_from_keyboard(&kb)
            .into_iter()
            .next()
            .map(DesktopHostMsg::Live),
        Event::InputMethod(im) => {
            rqhost::live_input_from_input_method(&im).map(DesktopHostMsg::Live)
        }
        Event::Mouse(iced::mouse::Event::WheelScrolled { delta }) => {
            rqhost::live_input_from_wheel(&delta).map(DesktopHostMsg::Live)
        }
        Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(DesktopHostMsg::PointerMoved(position.x, position.y))
        }
        Event::Mouse(iced::mouse::Event::ButtonPressed(btn)) => match btn {
            iced::mouse::Button::Left => Some(DesktopHostMsg::PointerPressed(MouseButton::Left)),
            iced::mouse::Button::Right => Some(DesktopHostMsg::PointerPressed(MouseButton::Right)),
            iced::mouse::Button::Middle => {
                Some(DesktopHostMsg::PointerPressed(MouseButton::Middle))
            }
            _ => None,
        },
        Event::Mouse(iced::mouse::Event::ButtonReleased(btn)) => match btn {
            iced::mouse::Button::Left => Some(DesktopHostMsg::PointerReleased(MouseButton::Left)),
            iced::mouse::Button::Right => Some(DesktopHostMsg::PointerReleased(MouseButton::Right)),
            iced::mouse::Button::Middle => {
                Some(DesktopHostMsg::PointerReleased(MouseButton::Middle))
            }
            _ => None,
        },
        _ => None,
    });
    iced::Subscription::batch([tick, events])
}

fn title_fn(t: String) -> impl Fn(&DesktopHostState) -> String {
    move |_| t.clone()
}

fn view_desktop<'a>(state: &'a DesktopHostState) -> Element<'a, DesktopHostMsg> {
    let bg_color = if state.config.dark_theme {
        iced::Color::from_rgb8(11, 17, 32)
    } else {
        iced::Color::from_rgb8(226, 232, 240)
    };
    let backdrop: Element<'a, DesktopHostMsg> = container(iced::widget::Space::new())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(bg_color.into()),
            ..Default::default()
        })
        .into();

    let mut layers: Vec<Element<'a, DesktopHostMsg>> = vec![backdrop];

    if let Some(conn) = &state.shell {
        if let Some(bg_list) = conn.face_drawlist(BG_WID) {
            layers.push(drawlist_element(bg_list));
        }
    }
    state.window_layers(&mut layers);
    if let Some(conn) = &state.shell {
        if let Some(chrome_list) = conn.face_drawlist(CHROME_WID) {
            let chrome = container(
                container(drawlist_element(chrome_list))
                    .width(Length::Fill)
                    .height(Length::Fixed(SHELL_BAND_H)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Bottom);
            layers.push(chrome.into());
        }
        if conn.dashboard_visible {
            if let Some(dash_list) = conn.face_drawlist(DASHBOARD_WID) {
                let dash = container(
                    container(drawlist_element(dash_list))
                        .width(Length::Fixed(720.0))
                        .height(Length::Fixed(204.0)),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(iced::alignment::Vertical::Top);
                layers.push(dash.into());
            }
        }
        if conn.notes_visible {
            if let Some(notes_list) = conn.face_drawlist(NOTES_WID) {
                layers.push(drawlist_element(notes_list));
            }
        }
    }

    Stack::with_children(layers)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Entry point for [`crate::ui::iced::renderer::run_desktop_with_options`]:
/// zero-AutoVM desktop host with compiled `shell-pack` outproc shell and
/// out-of-process `launch:"ace"` child dispatch with shared desktop presentation.
pub fn run_desktop(opts: DesktopOptions) -> AppResult<String> {
    let _ = theme_policy::init_catalog_from_discovery();
    let dark = load_desktop_config().dark_theme;
    #[cfg(feature = "desktop-rq-present")]
    iced_wgpu::window::compositor::desktop_redraw(true);
    let seed = startup_window_size();
    let boot_opts = opts.clone();

    host_exit_window_begin();
    let res = iced::application(
        move || DesktopHostState::boot(boot_opts.clone()),
        DesktopHostState::update,
        view_desktop,
    )
    .subscription(desktop_subscription)
    .window(iced::window::Settings {
        size: seed,
        ..Default::default()
    })
    .font(INTER_FONT_REGULAR)
    .font(INTER_FONT_MEDIUM)
    .font(INTER_FONT_SEMIBOLD)
    .default_font(INTER_FONT)
    .title(title_fn("AutoOS Desktop".to_string()))
    .theme(move |_: &DesktopHostState| shadcn_theme(dark))
    .run()
    .map(|()| "Desktop closed".to_string())
    .map_err(|e| e.into());
    #[cfg(feature = "desktop-rq-present")]
    iced_wgpu::window::compositor::desktop_end();
    host_exit_window_end();
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_desktop_bus_cmds_roundtrip() {
        assert_eq!(
            parse_desktop_bus_cmd("activate\t011-calculator"),
            DesktopBusCmd::Activate("011-calculator".to_string())
        );
        assert_eq!(
            parse_desktop_bus_cmd("focus\tN12"),
            DesktopBusCmd::FocusWid(12)
        );
        assert_eq!(
            parse_desktop_bus_cmd("close\t3"),
            DesktopBusCmd::CloseWid(3)
        );
        assert_eq!(
            parse_desktop_bus_cmd("dock_pin\t012-clock"),
            DesktopBusCmd::DockPin("012-clock".to_string())
        );
        assert_eq!(
            parse_desktop_bus_cmd("dashboard_toggle"),
            DesktopBusCmd::DashboardToggle
        );
        assert_eq!(parse_desktop_bus_cmd("shutdown"), DesktopBusCmd::Shutdown);
        assert_eq!(parse_desktop_bus_cmd("unknown"), DesktopBusCmd::Other);
    }

    #[test]
    fn broker_pipe_defaults_to_pid_scoped_name() {
        assert_eq!(default_broker_pipe_for_pid(4242), "autodesk-broker-4242");
    }

    #[test]
    fn daemon_env_key_formats_upper_snake() {
        assert_eq!(daemon_env_key("ace-hello"), "ACE_HELLO_DAEMON");
        assert_eq!(daemon_env_key("auto_kanban"), "AUTO_KANBAN_DAEMON");
    }
}
