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
    aggregate_scan, badge_color_for, host_extra_roots, manifest_daemon_lookup_in_root,
    AppRegistryEntry, ScanOptions,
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
use crate::ui::iced::icon_file;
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
    DashboardFace, DashboardSnapshot, DesktopCellEntry, DesktopIconEntry, DesktopSurfaceSnapshot,
    DockPin, NotesSnapshot, ShellEvent, ShellProjection, ShellWin, ShellWorkspace,
};
use crate::ui::theme_policy;
use crate::AppResult;

#[path = "desktop_wallpaper.rs"]
mod desktop_wallpaper;
use desktop_wallpaper::WallpaperPicker;

#[path = "desktop_grid.rs"]
mod desktop_grid;
#[path = "desktop_widgets_host.rs"]
mod desktop_widgets_host;
use desktop_grid::DesktopGridState;
use desktop_widgets_host::DesktopWidgetsHost;

// Shell h-14 is a startup hint only. Its projector insets the whole row.
const SHELL_BAND_H: f32 = 56.0;
const SHELL_SIDE_W: f32 = 64.0;
const BG_WID: u64 = 1;
const CHROME_WID: u64 = 2;
const SWITCHER_WID: u64 = 3;
const NOTES_WID: u64 = 4;
const DASHBOARD_WID: u64 = 5;
/// Where the dashboard face sits on the viewport (720×204 panel centred, 40 px
/// down).
fn dashboard_rect() -> WRect {
    WRect::new(0.0, 40.0, 720.0, 204.0)
}

#[derive(Debug, Clone)]
pub(super) enum DesktopHostMsg {
    Tick,
    WindowOpened(iced::window::Id),
    Resized(f32, f32),
    Scale(f32),
    Modifiers(u8),
    Live(rqhost::LiveInput),
    Keyboard(iced::keyboard::Event),
    PickWallpaper(usize),
    DismissPicker,
    PickerInterior,
    EditCommit,
    EditCancel,
    EditUndo,
    EditRedo,
    WidgetAction(String, String, Option<String>),
    WidgetOpen(String),
    IslandToggle,
    IslandDismiss,
    IslandAction(String),
    IslandPinActive,
    IslandCopyToGrid,
    TrayDismiss,
    TrayInputCycle,
    TrayOpenSettings(String),
    TrayPrivacyStop(String),
    TrayToggleMute,
    TrayConfirmDisplay,
    TrayRevertDisplay,
    VariantStartTrial(String),
    VariantConfirm,
    VariantRevert,
    VariantSafeMode,
    VariantReenableCustom,
    VariantStudioToggle,
    VariantStudioCopyBuiltin,
    VariantStudioValidate,
    VariantStudioPreview,
    VariantStudioTrialCopy,
    SetDockPosition(String),
    Focus(bool),
    #[cfg(all(target_os = "linux", feature = "linux-x11"))]
    KeysReleasedAway(u64, BTreeSet<u64>),
    PointerMoved(f32, f32),
    PointerPressed(MouseButton),
    PointerReleased(MouseButton),
    FileHovered(std::path::PathBuf),
    FileDropped(std::path::PathBuf),
    FilesHoveredLeft,
    CloseRequested,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DesktopBusCmd {
    Activate(String),
    WallpaperPick,
    FocusWid(u64),
    CloseWid(u64),
    Minimize(u64),
    DockPin(String),
    DockUnpin(String),
    DashboardToggle,
    /// The dashboard's own close control (`dashboard_close`).
    DashboardClose,
    NotesToggle,
    NotesDismiss(u64),
    NotesClear,
    NotesUndo,
    NotesMarkRead(u64),
    NotesMarkAllRead,
    NotesOpen(u64),
    NotesFilter(String),
    NotesEnabled(bool),
    NotesPrivacy(String, bool),
    NotesAction(u64, String),
    AcsTaskJson(String),
    AcsGrantJson(String),
    ReminderJson(String),
    Shutdown,
    /// The shell changed the desktop icon list or layout and asks for a re-push.
    RefreshDesktopIcons,
    /// Bar launcher button (`summon\tlauncher`).
    SummonLauncher,
    /// Bar layout buttons (`layout_toggle\t<kind>`).
    LayoutToggle(String),
    /// Bar settings button / desktop menu (`open_settings`).
    OpenSettings,
    WorkspaceAdd,
    WorkspaceTemplate(String),
    WorkspaceRename(usize, String),
    WorkspaceIcon(usize, String),
    WorkspaceReorder(usize, usize),
    WorkspaceDuplicate(usize),
    WorkspaceDelete(usize),
    WorkspaceDeleteConfirm,
    WorkspaceDeleteCancel,
    WorkspaceSkipOnboarding,
    WorkspaceDnd(usize, String),
    ActivateNew(String),
    ActivateMove(String),
    WinPinAll(u64, bool),
    WinSnap(u64, String),
    WinSetMeta(u64, String, String),
    SwipeGesture(String, i32, i32),
    LauncherSearch(String),
    SessionSave,
    SessionRestore(String),
    MotionReduced(bool),
    Workspace(usize),
    MoveTo(u64, usize),
    ShowDesktop(bool),
    Chrome(bool),
    Switcher,
    NotesClose,
    DesktopEditToggle,
    DesktopEditCommit,
    DesktopEditCancel,
    DesktopEditUndo,
    DesktopEditRedo,
    DesktopIconDragStart(String),
    DesktopIconDropAt(String),
    DesktopIconRemove(String),
    DesktopIconsReset,
    IslandToggle,
    IslandAction(String),
    IslandPrivacy(String, bool),
    WidgetUnmount(String),
    WidgetDisconnect(String, bool),
    TrayToggle,
    TrayInputCycle,
    TrayClockToggle,
    TrayClose,
    VariantTrial(String),
    VariantConfirm,
    VariantRevert,
    VariantSafeMode,
    SetDockPosition(String),
    Other,
}

pub(crate) fn parse_desktop_bus_cmd(record: &str) -> DesktopBusCmd {
    // The decimal slot is unique for the lifetime of the broker. Do not
    // accept a prefix, a partial record or a missing destination as a target.
    let positive = |s: &str| {
        s.parse::<usize>()
            .ok()
            .filter(|&n| n > 0 && s.bytes().all(|c| c.is_ascii_digit()))
    };
    match record {
        "wallpaper_pick" => return DesktopBusCmd::WallpaperPick,
        "workspace_add" => return DesktopBusCmd::WorkspaceAdd,
        "switcher_toggle" => return DesktopBusCmd::Switcher,
        "chrome_open" => return DesktopBusCmd::Chrome(true),
        "chrome_close" => return DesktopBusCmd::Chrome(false),
        "show_desktop" => return DesktopBusCmd::ShowDesktop(true),
        "showdesk_return" => return DesktopBusCmd::ShowDesktop(false),
        "notes_close" => return DesktopBusCmd::NotesClose,
        "notes_clear" => return DesktopBusCmd::NotesClear,
        "notes_undo" => return DesktopBusCmd::NotesUndo,
        "notes_mark_all_read" => return DesktopBusCmd::NotesMarkAllRead,
        "desktop_edit_toggle" => return DesktopBusCmd::DesktopEditToggle,
        "desktop_edit_commit" => return DesktopBusCmd::DesktopEditCommit,
        "desktop_edit_cancel" => return DesktopBusCmd::DesktopEditCancel,
        "desktop_edit_undo" => return DesktopBusCmd::DesktopEditUndo,
        "desktop_edit_redo" => return DesktopBusCmd::DesktopEditRedo,
        "desktop_icons_reset" => return DesktopBusCmd::DesktopIconsReset,
        "island_toggle" => return DesktopBusCmd::IslandToggle,
        "workspace_delete_confirm" => return DesktopBusCmd::WorkspaceDeleteConfirm,
        "workspace_delete_cancel" => return DesktopBusCmd::WorkspaceDeleteCancel,
        "workspace_skip_onboarding" => return DesktopBusCmd::WorkspaceSkipOnboarding,
        "session_save" => return DesktopBusCmd::SessionSave,
        "tray_toggle" => return DesktopBusCmd::TrayToggle,
        "tray_input_cycle" => return DesktopBusCmd::TrayInputCycle,
        "tray_clock_toggle" => return DesktopBusCmd::TrayClockToggle,
        "tray_close" => return DesktopBusCmd::TrayClose,
        "variant_confirm" => return DesktopBusCmd::VariantConfirm,
        "variant_revert" => return DesktopBusCmd::VariantRevert,
        "variant_safe_mode" => return DesktopBusCmd::VariantSafeMode,
        _ => {}
    }
    if let Some(ws) = record.strip_prefix("workspace\t") {
        return positive(ws)
            .map(DesktopBusCmd::Workspace)
            .unwrap_or(DesktopBusCmd::Other);
    }
    if let Some(vid) = record.strip_prefix("variant_trial\t") {
        if !vid.trim().is_empty() {
            return DesktopBusCmd::VariantTrial(vid.trim().to_string());
        }
    }
    if let Some((slot, ws)) = record
        .strip_prefix("send_to\t")
        .and_then(|s| s.split_once('\t'))
    {
        return positive(slot)
            .zip(positive(ws))
            .map(|(slot, ws)| DesktopBusCmd::MoveTo(slot as u64, ws))
            .unwrap_or(DesktopBusCmd::Other);
    }
    let mut parts = record.split('\t');
    match (parts.next(), parts.next()) {
        (Some("activate"), Some(id)) if !id.is_empty() => DesktopBusCmd::Activate(id.to_string()),
        (
            Some(verb @ ("focus" | "focus_native" | "close" | "close_native" | "win_min")),
            Some(w),
        ) if parts.next().is_none() => {
            let Some(id) = positive(w.strip_prefix('N').unwrap_or(w)) else {
                return DesktopBusCmd::Other;
            };
            match verb {
                "win_min" => DesktopBusCmd::Minimize(id as u64),
                "close" | "close_native" => DesktopBusCmd::CloseWid(id as u64),
                _ => DesktopBusCmd::FocusWid(id as u64),
            }
        }
        (Some("dock_pin"), Some(id)) if !id.is_empty() => DesktopBusCmd::DockPin(id.to_string()),
        (Some("dock_unpin"), Some(id)) if !id.is_empty() => {
            DesktopBusCmd::DockUnpin(id.to_string())
        }
        (Some("dashboard_toggle"), _) => DesktopBusCmd::DashboardToggle,
        (Some("dashboard_close"), _) => DesktopBusCmd::DashboardClose,
        (Some("notes_toggle"), _) => DesktopBusCmd::NotesToggle,
        (Some("notes_dismiss"), Some(id)) => id
            .parse::<u64>()
            .map(DesktopBusCmd::NotesDismiss)
            .unwrap_or(DesktopBusCmd::Other),
        (Some("notes_mark_read"), Some(id)) => id
            .parse::<u64>()
            .map(DesktopBusCmd::NotesMarkRead)
            .unwrap_or(DesktopBusCmd::Other),
        (Some("notes_open"), Some(id)) => id
            .parse::<u64>()
            .map(DesktopBusCmd::NotesOpen)
            .unwrap_or(DesktopBusCmd::Other),
        (Some("notes_filter"), Some(mode)) => DesktopBusCmd::NotesFilter(mode.to_string()),
        (Some("notes_enabled"), Some(val)) => {
            DesktopBusCmd::NotesEnabled(val == "1" || val == "true")
        }
        (Some("notes_privacy"), Some(flag)) => {
            let on = parts
                .next()
                .is_some_and(|v| v == "1" || v == "true");
            DesktopBusCmd::NotesPrivacy(flag.to_string(), on)
        }
        (Some("notes_action"), Some(id)) => {
            if let (Ok(nid), Some(act)) = (id.parse::<u64>(), parts.next()) {
                DesktopBusCmd::NotesAction(nid, act.to_string())
            } else {
                DesktopBusCmd::Other
            }
        }
        (Some("acs_task_json"), Some(payload)) if !payload.is_empty() => {
            DesktopBusCmd::AcsTaskJson(payload.to_string())
        }
        (Some("acs_grant_json"), Some(payload)) if !payload.is_empty() => {
            DesktopBusCmd::AcsGrantJson(payload.to_string())
        }
        (Some("reminder_trigger_json"), Some(payload)) if !payload.is_empty() => {
            DesktopBusCmd::ReminderJson(payload.to_string())
        }
        (Some("refresh_desktop_icons"), _) => DesktopBusCmd::RefreshDesktopIcons,
        (Some("shutdown"), _) => DesktopBusCmd::Shutdown,
        (Some("summon"), Some("launcher")) => DesktopBusCmd::SummonLauncher,
        (Some("layout_toggle"), Some(kind)) | (Some("layout"), Some(kind)) if !kind.is_empty() => {
            DesktopBusCmd::LayoutToggle(kind.to_string())
        }
        (Some("workspace_template"), Some(tpl)) if !tpl.is_empty() => {
            DesktopBusCmd::WorkspaceTemplate(tpl.to_string())
        }
        (Some("workspace_rename"), Some(ws)) => {
            if let (Some(id), Some(name)) = (positive(ws), parts.next()) {
                DesktopBusCmd::WorkspaceRename(id, name.to_string())
            } else {
                DesktopBusCmd::Other
            }
        }
        (Some("workspace_icon"), Some(ws)) => {
            if let (Some(id), Some(icon)) = (positive(ws), parts.next()) {
                DesktopBusCmd::WorkspaceIcon(id, icon.to_string())
            } else {
                DesktopBusCmd::Other
            }
        }
        (Some("workspace_reorder"), Some(ws)) => {
            if let (Some(id), Some(idx)) = (positive(ws), parts.next().and_then(|s| s.parse().ok()))
            {
                DesktopBusCmd::WorkspaceReorder(id, idx)
            } else {
                DesktopBusCmd::Other
            }
        }
        (Some("workspace_duplicate"), Some(ws)) => positive(ws)
            .map(DesktopBusCmd::WorkspaceDuplicate)
            .unwrap_or(DesktopBusCmd::Other),
        (Some("workspace_delete"), Some(ws)) => positive(ws)
            .map(DesktopBusCmd::WorkspaceDelete)
            .unwrap_or(DesktopBusCmd::Other),
        (Some("workspace_dnd"), Some(ws)) => {
            if let (Some(id), Some(pref)) = (positive(ws), parts.next()) {
                DesktopBusCmd::WorkspaceDnd(id, pref.to_string())
            } else {
                DesktopBusCmd::Other
            }
        }
        (Some("activate_new"), Some(id)) if !id.is_empty() => {
            DesktopBusCmd::ActivateNew(id.to_string())
        }
        (Some("activate_move"), Some(id)) if !id.is_empty() => {
            DesktopBusCmd::ActivateMove(id.to_string())
        }
        (Some("win_pin_all"), Some(w)) => {
            if let (Some(id), Some(flag)) = (positive(w), parts.next()) {
                DesktopBusCmd::WinPinAll(id as u64, flag == "1" || flag == "true")
            } else {
                DesktopBusCmd::Other
            }
        }
        (Some("win_snap"), Some(w)) => {
            if let (Some(id), Some(zone)) = (positive(w), parts.next()) {
                DesktopBusCmd::WinSnap(id as u64, zone.to_string())
            } else {
                DesktopBusCmd::Other
            }
        }
        (Some("win_set_meta"), Some(w)) => {
            if let (Some(id), Some(k), Some(v)) = (positive(w), parts.next(), parts.next()) {
                DesktopBusCmd::WinSetMeta(id as u64, k.to_string(), v.to_string())
            } else {
                DesktopBusCmd::Other
            }
        }
        (Some("swipe_gesture"), Some(phase)) => {
            let dx = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            let vel = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            DesktopBusCmd::SwipeGesture(phase.to_string(), dx, vel)
        }
        (Some("launcher_search"), Some(q)) => DesktopBusCmd::LauncherSearch(q.to_string()),
        (Some("session_restore"), Some(id)) if !id.is_empty() => {
            DesktopBusCmd::SessionRestore(id.to_string())
        }
        (Some("motion_reduced"), Some(v)) => {
            DesktopBusCmd::MotionReduced(v == "1" || v == "true")
        }
        (Some("open_settings"), _) => DesktopBusCmd::OpenSettings,
        (Some("desktop_icon_drag_start"), Some(id)) if !id.is_empty() => {
            DesktopBusCmd::DesktopIconDragStart(id.to_string())
        }
        (Some("desktop_icon_drop_at"), Some(id)) if !id.is_empty() => {
            DesktopBusCmd::DesktopIconDropAt(id.to_string())
        }
        (Some("desktop_icon_remove"), Some(id)) if !id.is_empty() => {
            DesktopBusCmd::DesktopIconRemove(id.to_string())
        }
        (Some("island_action"), Some(act)) if !act.is_empty() => {
            DesktopBusCmd::IslandAction(act.to_string())
        }
        (Some("island_privacy"), Some(spec)) => {
            if let Some((flag, val)) = spec.split_once(':') {
                DesktopBusCmd::IslandPrivacy(flag.to_string(), val == "1" || val == "true")
            } else {
                DesktopBusCmd::Other
            }
        }
        (Some("widget_unmount"), Some(id)) if !id.is_empty() => {
            DesktopBusCmd::WidgetUnmount(id.to_string())
        }
        (Some("widget_disconnect"), Some(spec)) => {
            if let Some((id, val)) = spec.split_once(':') {
                DesktopBusCmd::WidgetDisconnect(id.to_string(), val == "1" || val == "true")
            } else {
                DesktopBusCmd::Other
            }
        }
        (Some("set_dock_position"), Some(pos))
            if matches!(pos, "bottom" | "top" | "left" | "right") =>
        {
            DesktopBusCmd::SetDockPosition(pos.to_string())
        }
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

/// Env naming the UI tool binary; the ACE launcher of the desktop host reads the
/// same variable for app dispatch, so the shell and the apps share one lookup.
const TOOL_ENV: &str = "AUTO_UI_TOOL_BIN";

fn tool_bin_name() -> &'static str {
    if cfg!(windows) {
        "auto-ui-tool.exe"
    } else {
        "auto-ui-tool"
    }
}

/// Locate the UI tool for a given env override and executable directory
/// (PLAN-278 / DEBT-023). `None` carries the reason for the startup log.
///
/// The compiled shell-pack outproc shell is an internal mode of `auto-ui-tool`
/// (`--internal-desktop-shell`). The former `auto run --autodesk-shell` entry
/// was removed with AutoMan 80527ac, so the shell no longer goes through AutoMan.
/// Lookup order matches app dispatch: a non-empty `AUTO_UI_TOOL_BIN` that names
/// an existing file, else the tool beside this executable (the candidate layout
/// ships `ui-desktop` and `auto-ui-tool` in one directory). No walk upwards and
/// no implicit checkout fallback: a miss is a named miss.
fn shell_tool_in(env_override: Option<&str>, exe_dir: &Path) -> Result<PathBuf, String> {
    if let Some(raw) = env_override.map(str::trim).filter(|v| !v.is_empty()) {
        let path = PathBuf::from(raw);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!(
            "{} names no existing file ({}) — desktop shell (icons, bar) is disabled",
            TOOL_ENV,
            path.display()
        ));
    }
    let bin_name = tool_bin_name();
    let candidate = exe_dir.join(bin_name);
    if candidate.is_file() {
        return Ok(candidate);
    }
    Err(format!(
        "no {} beside this executable ({}) and {} unset — desktop shell (icons, bar) is disabled; build `auto-ui-tool` and set {} or place it beside the desktop host",
        bin_name,
        exe_dir.display(),
        TOOL_ENV,
        TOOL_ENV
    ))
}

fn resolve_shell_tool() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let dir = exe
        .parent()
        .ok_or_else(|| format!("current_exe has no parent directory: {}", exe.display()))?
        .to_path_buf();
    shell_tool_in(std::env::var(TOOL_ENV).ok().as_deref(), &dir)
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

    /// Size of face `wid` for a `vw`×`vh` viewport: the desktop, bar and
    /// overlay faces are the full viewport, the dashboard keeps its panel.
    fn face_size(wid: u64, vw: f32, vh: f32) -> (f32, f32) {
        if wid == DASHBOARD_WID {
            (dashboard_rect().w, dashboard_rect().h)
        } else {
            (vw, vh)
        }
    }

    /// Bring every face to the viewport size (attach and window resize): the
    /// child lays its faces out for the size it was started with, so a smaller
    /// window left the bar's right end off-screen.
    fn resize_all(&mut self, vw: f32, vh: f32) {
        let routes: Vec<(u64, u64)> = self
            .wid_to_surface
            .iter()
            .map(|(wid, (surf, _))| (*wid, *surf))
            .collect();
        for (wid, surf) in routes {
            let (w, h) = Self::face_size(wid, vw, vh);
            self.surfaces.resize(surf, w, h);
            let _ = self.end.send(&ProtocolMsg::Control(ControlMsg::Resize {
                wid,
                width: w,
                height: h,
            }));
        }
    }

    fn send_projection_push(&mut self, face: u8, payload: Vec<u8>) {
        let result = self
            .end
            .send(&ProtocolMsg::Control(ControlMsg::ShellProjectionPush {
                face,
                payload,
            }));
        if std::env::var("AUTO030_TRACE").is_ok() {
            eprintln!("[p030-host] projection push face={face} result={result:?}");
        }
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
#[path = "desktop_workspaces.rs"]
mod desktop_workspaces;
use crate::ui::desktop_protocol::rqhost;
use desktop_rq::{Capture, VirtualWindow};
use desktop_workspaces::Workspaces;

struct SpawnedApp {
    workspace: usize,
    all_workspaces: bool,
    doc_title: Option<String>,
    unsaved: bool,
    private: bool,
    trusted_modal_open: bool,
    window: Option<VirtualWindow>,
    surface: Option<surface_io::Surface>,
    record: AceAppRecord,
    child: Child,
}

pub(crate) struct DesktopHostState {
    opts: DesktopOptions,
    ws: Workspaces,
    trace_ux: bool,
    window_id: Option<iced::window::Id>,
    viewport: Size,
    cursor: (f32, f32),
    capture: Option<Capture>,
    scale: f32,
    modifiers: u8,
    last_ime_applied: Option<crate::ui::desktop_protocol::message::ImeReq>,
    config: DesktopConfig,
    config_mtime: Option<std::time::SystemTime>,
    config_poll: std::time::Instant,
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
    /// Window layout the bar's layout buttons selected (reflected by the bar).
    layout: String,
    /// Dashboard (widget) cards: the registry apps that declare a mini view,
    /// resolved once at boot (status is filled in when the cards are drawn).
    widgets: Vec<DashboardFace>,
    /// Wallpaper image shown under the desktop face (`None` = solid colour).
    wallpaper: Option<String>,
    grid: DesktopGridState,
    widgets_host: DesktopWidgetsHost,
    notifications: crate::ui::desktop_notifications::NotificationCenterHost,
    pre_notes_focus: Option<u64>,
    tray: crate::ui::desktop_tray::DesktopTrayHost,
    pre_tray_focus: Option<u64>,
    pub(super) variants: crate::ui::desktop_variants::VariantTrialManager,
    variant_studio_open: bool,
    variant_studio_status: String,
    variant_studio_dir: Option<PathBuf>,
    variant_studio_preview_digest: Option<String>,
    last_retention_check_s: u64,
    pending_cancel_confirm: Option<(u64, String)>,
    launcher_search: crate::ui::desktop_ux04::LauncherSearchEngine,
    last_title_click: Option<(u64, std::time::Instant)>,
    snap_preview: Option<crate::ui::desktop_ux04::SnapZone>,
    picker: Option<WallpaperPicker>,
    picker_pending: bool,
    context_pending: bool,
    popover_frame: Option<(u64, usize)>,
    popover_start: Option<usize>,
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
        let config_mtime = crate::ui::desktop_config::config_mtime();
        let config = load_desktop_config();
        ensure_desktop_icons_seeded();
        let dock_pinned = config.dock_pinned.clone();
        let apps_dir = resolve_apps_dir(&opts);
        let manifest_root = resolve_manifest_root(&apps_dir);
        let extra = host_extra_roots();
        let mut registry = aggregate_scan(&apps_dir, &extra, &ScanOptions::default());
        let visible_count = registry.iter().filter(|e| e.desktop_visible).count();
        // Desktop icons and dock pins as bitmap assets: `assets/icons/mapping.json`
        // rewrites the icon of the ids it lists to `iconfile:<stem>`, and the
        // renderer resolves that under the same root. Absent root = lucide glyphs.
        if let Some(root) = icon_file::icon_root() {
            icon_file::apply_icon_mapping(&mut registry, &root);
            std::env::set_var("AUTO_OS_ICON_ROOT", &root);
        }
        let widgets: Vec<DashboardFace> = registry
            .iter()
            .filter(|e| e.desktop_visible)
            .filter(|e| app_declares_mini(&e.entry))
            .map(|e| {
                // F-02: Honor actual `// dashboard span: N` declared in the app's
                // resolved `app.at` source (e.g. 012-clock & 013-todo = 3).
                let resolved = crate::ui::desktop_widgets::resolve_mini_source_path(&e.entry);
                let declared_span = std::fs::read_to_string(&resolved)
                    .ok()
                    .and_then(|src| crate::ui::desktop_widgets::parse_declared_span(&src))
                    .unwrap_or(2);
                DashboardFace {
                    id: e.id.clone(),
                    title: e.display_title().to_string(),
                    icon: e.icon.clone(),
                    status: String::new(),
                    span: declared_span.to_string(),
                    tab: if e.category == "system" {
                        "system"
                    } else {
                        "main"
                    }
                    .to_string(),
                }
            })
            .collect();
        eprintln!("[session] dashboard widgets: {}", widgets.len());
        let wallpaper = resolve_wallpaper(&config, &manifest_root);
        if let Some(path) = wallpaper.as_deref() {
            eprintln!("[session] wallpaper: {path}");
        }
        let mut grid = DesktopGridState::boot(viewport, 1.0, &config, &registry, &widgets);
        let ws = Workspaces::default();
        let widgets_host =
            DesktopWidgetsHost::boot(&registry, config.dark_theme, ws.current, opts.fullscreen);
        let mut notifications = crate::ui::desktop_notifications::NotificationCenterHost::load_or_init(
            crate::ui::desktop_notifications::default_notifications_path(),
        );
        let tray = crate::ui::desktop_tray::DesktopTrayHost::boot(viewport.width);
        let variants = crate::ui::desktop_variants::VariantTrialManager::load_or_init(
            crate::ui::desktop_variants::default_variant_state_path(),
        );
        let (boot_top, boot_bottom, boot_left, boot_right) = if variants.active_variant_id()
            == crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID
        {
            let boot_wa = crate::ui::desktop_variants::compute_variant_work_area(
                variants.active_variant_id(),
                viewport.width,
                viewport.height,
                SHELL_BAND_H,
            );
            (boot_wa.top_inset, boot_wa.bottom_inset, 0.0, 0.0)
        } else {
            match config.dock_position.as_str() {
                "top" => (SHELL_BAND_H, 0.0, 0.0, 0.0),
                "left" => (0.0, 0.0, SHELL_SIDE_W, 0.0),
                "right" => (0.0, 0.0, 0.0, SHELL_SIDE_W),
                _ => (0.0, SHELL_BAND_H, 0.0, 0.0),
            }
        };
        grid.sync_dock_insets(
            viewport,
            1.0,
            boot_top,
            boot_bottom,
            boot_left,
            boot_right,
            ws.current,
            &config.wallpaper_path,
        );
        for w in &ws.ux04_workspaces.doc.workspaces {
            notifications.set_workspace_dnd(
                w.id,
                crate::ui::desktop_notifications::WorkspaceDndPref::parse_str(&w.dnd_pref),
            );
        }
        let mut launcher_search = crate::ui::desktop_ux04::LauncherSearchEngine::with_defaults();
        for e in &registry {
            if !launcher_search.entries.iter().any(|x| x.id == e.id) {
                launcher_search
                    .entries
                    .push(crate::ui::desktop_ux04::LauncherCatalogEntry {
                        id: e.id.clone(),
                        kind: crate::ui::desktop_ux04::SearchEntryKind::App,
                        title_zh: e.title_zh.clone().unwrap_or_else(|| e.title.clone()),
                        title_en: e.title.clone(),
                        keywords: vec![e.category.clone()],
                        multi_instance: matches!(e.id.as_str(), "015-notes" | "auto-term"),
                        use_count: 0,
                        recent_rank: None,
                    });
            }
        }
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
            ws,
            trace_ux: std::env::var_os("AUTO_OS_UX_TRACE").is_some(),
            window_id: None,
            viewport,
            cursor: (0.0, 0.0),
            capture: None,
            scale: 1.,
            modifiers: 0,
            last_ime_applied: None,
            config,
            config_mtime,
            config_poll: std::time::Instant::now(),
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
            layout: String::new(),
            widgets,
            wallpaper,
            grid,
            widgets_host,
            notifications,
            pre_notes_focus: None,
            tray,
            pre_tray_focus: None,
            variants,
            variant_studio_open: false,
            variant_studio_status: String::new(),
            variant_studio_dir: None,
            variant_studio_preview_digest: None,
            last_retention_check_s: 0,
            pending_cancel_confirm: None,
            launcher_search,
            last_title_click: None,
            snap_preview: None,
            picker: None,
            picker_pending: false,
            context_pending: false,
            popover_frame: None,
            popover_start: None,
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
        self.capture_live_session_windows();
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
        #[cfg(target_os = "linux")]
        if iced_wgpu::window::compositor::desktop_output_failed() {
            self.shutting_down = true;
            self.cleanup_processes();
            return iced::exit();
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
                eprintln!("[session] resize event {w}x{h}");
                if w >= 100.0 && h >= 100.0 {
                    let changed = (self.viewport.width - w).abs() > 0.5
                        || (self.viewport.height - h).abs() > 0.5;
                    self.viewport = Size::new(w, h);
                    self.tray.set_viewport_width(w);
                    self.grid.sync_viewport(
                        self.viewport,
                        self.scale,
                        self.ws.current,
                        &self.config.wallpaper_path,
                    );
                    self.fit_windows();
                    if changed {
                        self.resize_shell();
                        self.push_desktop_surface();
                    }
                    return self
                        .window_id
                        .map(|id| {
                            iced::window::scale_factor(id).map(|s| DesktopHostMsg::Scale(s as f32))
                        })
                        .unwrap_or_else(Task::none);
                }
            }
            DesktopHostMsg::Scale(scale) => {
                eprintln!("[session] window scale factor {scale}");
                self.scale = scale;
                self.grid.sync_viewport(
                    self.viewport,
                    self.scale,
                    self.ws.current,
                    &self.config.wallpaper_path,
                );
                for window in self.spawned.iter_mut().filter_map(|s| s.window.as_mut()) {
                    window.send_scale(scale);
                }
            }
            DesktopHostMsg::Modifiers(modifiers) => self.modifiers = modifiers,
            DesktopHostMsg::Focus(active) => {
                if !active {
                    self.cancel_capture();
                    self.grid.on_focus_loss();
                    self.modifiers = 0;
                }
                let keys = self.ws.set_host_focus(active, self.window_id);
                self.sync_shell_projection(false);
                return Task::batch([keys, self.sync_focused_ime()]);
            }
            #[cfg(all(target_os = "linux", feature = "linux-x11"))]
            DesktopHostMsg::KeysReleasedAway(generation, released) => {
                self.ws.keys_released_away(generation, &released);
                return Task::none();
            }
            DesktopHostMsg::Keyboard(kb) => {
                if self.grid.handle_key(
                    &kb,
                    self.ws.current,
                    &self.config.wallpaper_path,
                    self.trace_ux,
                ) {
                    self.push_desktop_surface();
                    return self.sync_focused_ime();
                }
                if let iced::keyboard::Event::KeyPressed { key, modifiers, .. } = &kb {
                    // PLAN-123 (AC-05): Unbindable safe-desktop recovery shortcut (Ctrl+Alt+Shift+R).
                    // ALWAYS reachable regardless of active variant, popovers, or keybind conflicts!
                    if modifiers.control()
                        && modifiers.alt()
                        && modifiers.shift()
                        && matches!(
                            key,
                            iced::keyboard::Key::Character(c) if c.as_str().eq_ignore_ascii_case("r")
                        )
                    {
                        self.enter_variant_safe_mode("recovery_hotkey");
                        return self.sync_focused_ime();
                    }
                    if self.tray.panel_open {
                        let cap_count = self.tray.capabilities.len().max(1);
                        match key {
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown) => {
                                self.tray.selected_section =
                                    (self.tray.selected_section + 1) % cap_count;
                                self.emit_tray_trace("key_nav", Some("down"));
                                return self.sync_focused_ime();
                            }
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowUp) => {
                                self.tray.selected_section = if self.tray.selected_section == 0 {
                                    cap_count - 1
                                } else {
                                    self.tray.selected_section - 1
                                };
                                self.emit_tray_trace("key_nav", Some("up"));
                                return self.sync_focused_ime();
                            }
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter) => {
                                let target = self
                                    .tray
                                    .capabilities
                                    .values()
                                    .nth(self.tray.selected_section)
                                    .map(|c| c.settings_target.clone())
                                    .unwrap_or_else(|| "os-config".into());
                                self.close_tray_panels("key_enter");
                                self.launch_named(&["os-config", "auto-os-config-front"], &target);
                                self.emit_tray_trace("settings_deeplink", Some(&target));
                                return self.sync_focused_ime();
                            }
                            _ => {}
                        }
                    }
                    if conn_notes_visible(self) {
                        let t0 = std::time::Instant::now();
                        let now_s = chrono::Utc::now().timestamp().max(0) as u64;
                        match key {
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown) => {
                                let sel = self.notifications.move_selection(1, now_s);
                                self.push_notes_surface();
                                self.emit_notify_trace_timed("key_nav", sel, Some("down"), t0);
                                return self.sync_focused_ime();
                            }
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowUp) => {
                                let sel = self.notifications.move_selection(-1, now_s);
                                self.push_notes_surface();
                                self.emit_notify_trace_timed("key_nav", sel, Some("up"), t0);
                                return self.sync_focused_ime();
                            }
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab) => {
                                let act = self.notifications.cycle_selected_action(now_s);
                                self.push_notes_surface();
                                self.emit_notify_trace_timed(
                                    "key_tab",
                                    act.as_ref().map(|(id, _)| *id),
                                    act.as_ref().map(|(_, a)| a.as_str()),
                                    t0,
                                );
                                return self.sync_focused_ime();
                            }
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::Delete) => {
                                if let Some(sel_id) = self.notifications.selected_item_id(now_s) {
                                    if self.notifications.dismiss_item(sel_id, now_s) {
                                        self.push_notes_surface();
                                        self.sync_shell_projection(false);
                                        self.emit_notify_trace_timed("key_delete", Some(sel_id), None, t0);
                                    }
                                }
                                return self.sync_focused_ime();
                            }
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter) => {
                                if let Some((act_item, act_id)) = self.notifications.focused_action(now_s) {
                                    let _ = self.dispatch_notification_action(act_item, &act_id, false, false);
                                } else if let Some(sel_id) = self.notifications.selected_item_id(now_s) {
                                    self.open_notification_item(sel_id);
                                }
                                return self.sync_focused_ime();
                            }
                            _ => {}
                        }
                    }
                    if matches!(key, iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape))
                        && self.widgets_host.hub.island.expanded
                    {
                        if let Some(slot) =
                            self.widgets_host.dismiss_island(self.ws.current, self.trace_ux)
                        {
                            self.raise_slot(slot);
                        }
                        self.widgets_host.hub.island.hovered = self
                            .widgets_host
                            .island_contains(self.cursor.0, self.cursor.1, self.viewport.width);
                        return self.sync_focused_ime();
                    }
                    if let Some(action) =
                        island_shortcut_action(key, *modifiers, &self.widgets_host.hub.island)
                    {
                        match action {
                            IslandShortcut::Toggle => {
                                let focus = self.focus_slot();
                                if let Some(slot) = self.widgets_host.toggle_island(
                                    focus,
                                    self.ws.current,
                                    self.trace_ux,
                                ) {
                                    self.raise_slot(slot);
                                }
                            }
                            IslandShortcut::CycleForward => {
                                self.widgets_host
                                    .cycle_island(true, self.ws.current, self.trace_ux);
                            }
                            IslandShortcut::CycleBackward => {
                                self.widgets_host
                                    .cycle_island(false, self.ws.current, self.trace_ux);
                            }
                        }
                        return self.sync_focused_ime();
                    }
                }
                self.keyboard(&kb);
                return self.sync_focused_ime();
            }
            DesktopHostMsg::PickWallpaper(index) => self.apply_wallpaper(index),
            DesktopHostMsg::DismissPicker => {
                if self.picker.is_some() {
                    self.dismiss_panel();
                    return self.sync_focused_ime();
                }
            }
            DesktopHostMsg::PickerInterior => {}
            DesktopHostMsg::EditCommit => {
                self.grid
                    .commit_edit(self.ws.current, &self.config.wallpaper_path, self.trace_ux);
                self.push_desktop_surface();
                return self.sync_focused_ime();
            }
            DesktopHostMsg::EditCancel => {
                self.grid
                    .cancel_edit(self.ws.current, &self.config.wallpaper_path, self.trace_ux);
                self.push_desktop_surface();
                return self.sync_focused_ime();
            }
            DesktopHostMsg::EditUndo => {
                self.grid
                    .undo(self.ws.current, &self.config.wallpaper_path, self.trace_ux);
                self.push_desktop_surface();
                return self.sync_focused_ime();
            }
            DesktopHostMsg::EditRedo => {
                self.grid
                    .redo(self.ws.current, &self.config.wallpaper_path, self.trace_ux);
                self.push_desktop_surface();
                return self.sync_focused_ime();
            }
            DesktopHostMsg::WidgetAction(app, action, arg) => {
                if self.grid.is_editing() {
                    self.grid.record_suppressed_business_click(
                        &app,
                        self.ws.current,
                        &self.config.wallpaper_path,
                        self.trace_ux,
                    );
                } else {
                    self.widgets_host.dispatch_widget_action(
                        &app,
                        &action,
                        arg.as_deref(),
                        self.ws.current,
                        self.trace_ux,
                    );
                }
                return self.sync_focused_ime();
            }
            DesktopHostMsg::WidgetOpen(app) => {
                if self.grid.is_editing() {
                    self.grid.record_suppressed_business_click(
                        &app,
                        self.ws.current,
                        &self.config.wallpaper_path,
                        self.trace_ux,
                    );
                } else {
                    match self.widgets_host.open_or_promote(&app) {
                        crate::ui::desktop_widgets::OpenOrPromoteAction::FocusExistingWindow {
                            slot,
                            workspace,
                        } => {
                            if workspace != self.ws.current {
                                self.select_workspace(workspace, false);
                            }
                            self.raise_slot(slot);
                        }
                        crate::ui::desktop_widgets::OpenOrPromoteAction::CoalescedPendingLaunch => {}
                        _ => {
                            let _ = self.launch_or_activate(&app);
                        }
                    }
                }
                return self.sync_focused_ime();
            }
            DesktopHostMsg::IslandToggle => {
                let focus = self.focus_slot();
                if let Some(slot) =
                    self.widgets_host
                        .toggle_island(focus, self.ws.current, self.trace_ux)
                {
                    self.raise_slot(slot);
                }
                return self.sync_focused_ime();
            }
            DesktopHostMsg::IslandDismiss => {
                if let Some(slot) = self.widgets_host.dismiss_island(self.ws.current, self.trace_ux)
                {
                    self.raise_slot(slot);
                }
                self.widgets_host.hub.island.hovered = self
                    .widgets_host
                    .island_contains(self.cursor.0, self.cursor.1, self.viewport.width);
                return self.sync_focused_ime();
            }
            DesktopHostMsg::IslandAction(act) => {
                self.widgets_host
                    .dispatch_island_action(&act, self.ws.current, self.trace_ux);
                return self.sync_focused_ime();
            }
            DesktopHostMsg::IslandPinActive => {
                if let Some(active) = self.widgets_host.hub.island.selected_id.clone() {
                    let cur_pinned = self
                        .widgets_host
                        .hub
                        .island
                        .items
                        .iter()
                        .find(|i| i.id == active)
                        .map_or(false, |i| i.pinned);
                    self.widgets_host.hub.island.pin(&active, !cur_pinned);
                    self.widgets_host
                        .trace_island("island_pin_toggle", self.ws.current, self.trace_ux);
                }
                return self.sync_focused_ime();
            }
            DesktopHostMsg::IslandCopyToGrid => {
                let _ = self.widgets_host.copy_active_island_to_grid_live(
                    &mut self.grid,
                    self.ws.current,
                    &self.config.wallpaper_path,
                    self.trace_ux,
                );
                self.push_desktop_surface();
                return self.sync_focused_ime();
            }
            DesktopHostMsg::TrayDismiss => {
                self.close_tray_panels("button");
                return self.sync_focused_ime();
            }
            DesktopHostMsg::TrayInputCycle => {
                self.handle_tray_input_cycle();
                return self.sync_focused_ime();
            }
            DesktopHostMsg::TrayOpenSettings(target) => {
                self.close_tray_panels("settings_deeplink");
                self.launch_named(&["os-config", "auto-os-config-front"], &target);
                self.emit_tray_trace("settings_deeplink", Some(&target));
                return self.sync_focused_ime();
            }
            DesktopHostMsg::TrayPrivacyStop(kind) => {
                let stopped = self.tray.stop_privacy_consumer(&kind);
                if matches!(kind.as_str(), "screen_share" | "screen_sharing" | "share" | "sharing") {
                    self.notifications
                        .set_privacy_flag("screen_sharing", false, self.ws.current);
                    self.widgets_host
                        .set_privacy_flag("screen_sharing", false, self.ws.current, self.trace_ux);
                    if conn_notes_visible(self) {
                        self.push_notes_surface();
                    }
                }
                if stopped > 0
                    || matches!(kind.as_str(), "screen_share" | "screen_sharing" | "share" | "sharing")
                {
                    if let Some(conn) = self.shell.as_mut() {
                        conn.last_proj_fp = None;
                    }
                    self.sync_shell_projection(false);
                }
                self.emit_tray_trace("privacy_stop", Some(&kind));
                return self.sync_focused_ime();
            }
            DesktopHostMsg::TrayToggleMute => {
                match self.tray.try_toggle_mute() {
                    Ok(muted) => {
                        if let Some(conn) = self.shell.as_mut() {
                            conn.last_proj_fp = None;
                        }
                        self.sync_shell_projection(false);
                        self.emit_tray_trace(
                            "audio_mute_toggle",
                            Some(if muted { "muted" } else { "unmuted" }),
                        );
                    }
                    Err(reason) => {
                        self.emit_tray_trace("audio_mute_denied", Some(reason));
                    }
                }
                return self.sync_focused_ime();
            }
            DesktopHostMsg::TrayConfirmDisplay => {
                self.tray.confirm_display_change();
                self.emit_tray_trace("display_confirm", None);
                return self.sync_focused_ime();
            }
            DesktopHostMsg::TrayRevertDisplay => {
                self.tray.revert_display_change();
                self.emit_tray_trace("display_revert", None);
                return self.sync_focused_ime();
            }
            DesktopHostMsg::VariantStartTrial(id) => {
                self.start_builtin_variant_trial(&id);
                return self.sync_focused_ime();
            }
            DesktopHostMsg::SetDockPosition(pos) => {
                self.set_dock_position(&pos);
                return self.sync_focused_ime();
            }
            DesktopHostMsg::VariantConfirm => {
                if self.variants.confirm_trial().is_ok() {
                    self.sync_variant_layout();
                    if let Some(conn) = self.shell.as_mut() {
                        conn.last_proj_fp = None;
                    }
                    self.sync_shell_projection(false);
                    self.emit_variant_trace("trial_confirm", Some(self.variants.active_variant_id()));
                }
                return self.sync_focused_ime();
            }
            DesktopHostMsg::VariantRevert => {
                self.variants.revert_trial("user_revert");
                self.sync_variant_layout();
                if let Some(conn) = self.shell.as_mut() {
                    conn.last_proj_fp = None;
                }
                self.sync_shell_projection(false);
                self.emit_variant_trace("trial_revert", Some(self.variants.active_variant_id()));
                return self.sync_focused_ime();
            }
            DesktopHostMsg::VariantSafeMode => {
                self.enter_variant_safe_mode("user_action");
                return self.sync_focused_ime();
            }
            DesktopHostMsg::VariantReenableCustom => {
                self.variants.reenable_custom_variants();
                if let Some(conn) = self.shell.as_mut() {
                    conn.last_proj_fp = None;
                }
                self.sync_shell_projection(false);
                self.emit_variant_trace("safe_mode_cleared", None);
                return self.sync_focused_ime();
            }
            DesktopHostMsg::VariantStudioToggle => {
                self.variant_studio_open = !self.variant_studio_open;
                if self.variant_studio_open {
                    self.close_tray_panels("variant_studio");
                }
                self.emit_variant_trace(
                    if self.variant_studio_open {
                        "studio_open"
                    } else {
                        "studio_close"
                    },
                    None,
                );
                return self.sync_focused_ime();
            }
            DesktopHostMsg::VariantStudioCopyBuiltin => {
                self.variant_studio_copy_builtin();
                return self.sync_focused_ime();
            }
            DesktopHostMsg::VariantStudioValidate => {
                self.variant_studio_validate();
                return self.sync_focused_ime();
            }
            DesktopHostMsg::VariantStudioPreview => {
                self.variant_studio_preview_isolated();
                return self.sync_focused_ime();
            }
            DesktopHostMsg::VariantStudioTrialCopy => {
                self.variant_studio_start_trial();
                return self.sync_focused_ime();
            }
            DesktopHostMsg::Live(input) => {
                self.live(&input);
                return self.sync_focused_ime();
            }
            DesktopHostMsg::PointerMoved(x, y) => {
                self.cursor = (x, y);
                // F-03: Hovering over the Activity Island freezes selection live.
                self.widgets_host.hub.island.hovered =
                    self.widgets_host.island_contains(x, y, self.viewport.width);
                // PLAN-121 F-02: Hovering over active notification banner pauses its TTL live.
                let banner_hov = self.notifications.banner_contains(x, y, self.viewport.width);
                if banner_hov != self.notifications.privacy.banner_hovered {
                    self.notifications
                        .set_privacy_flag("banner_hovered", banner_hov, self.ws.current);
                }
                if self.grid.has_active_drag() {
                    let _ = self.grid.update_drag_pointer(
                        x,
                        y,
                        self.ws.current,
                        &self.config.wallpaper_path,
                        self.trace_ux,
                    );
                }
                if self.pointer(None) {
                    return Task::none();
                }
                self.send_pointer(|wid, x, y| InputMsg::PointerMoved { wid, x, y }, x, y);
            }
            DesktopHostMsg::PointerPressed(button) => {
                if self.pointer(Some((button, true))) {
                    return self.sync_focused_ime();
                }
                // F-02: Clicks INSIDE the Activity Island (collapsed or expanded)
                // belong exclusively to the island's top-layer Iced buttons and
                // MUST NEVER fall through to underlying widgets or BG_WID!
                if self
                    .widgets_host
                    .island_contains(self.cursor.0, self.cursor.1, self.viewport.width)
                {
                    return self.sync_focused_ime();
                }
                // PLAN-123 R2 (F-01): Clicks inside the trusted Variant Trial/Safe Banner or
                // Variant Studio sheet belong strictly to Iced overlay controls and MUST NEVER
                // fall through to underlying desktop widgets (e.g. 013-todo) or BG_WID!
                if self.variant_banner_contains(self.cursor.0, self.cursor.1)
                    || self.variant_studio_contains(self.cursor.0, self.cursor.1)
                {
                    self.ws.consume_release(button);
                    return self.sync_focused_ime();
                }
                if self.widgets_host.hub.island.expanded {
                    if let Some(slot) =
                        self.widgets_host.dismiss_island(self.ws.current, self.trace_ux)
                    {
                        self.raise_slot(slot);
                    }
                    self.widgets_host.hub.island.hovered = self
                        .widgets_host
                        .island_contains(self.cursor.0, self.cursor.1, self.viewport.width);
                    self.ws.consume_release(button);
                    return self.sync_focused_ime();
                }
                if conn_dashboard_visible(self)
                    && !self.dashboard_contains(self.cursor.0, self.cursor.1)
                {
                    self.dismiss_panel();
                    self.ws.consume_release(button);
                    return self.sync_focused_ime();
                }
                if self.tray.panel_open || self.tray.clock_popover_open {
                    if self.tray_card_contains(self.cursor.0, self.cursor.1) {
                        return self.sync_focused_ime();
                    }
                    self.close_tray_panels("outside_click");
                    self.ws.consume_release(button);
                    return self.sync_focused_ime();
                }
                if matches!(button, MouseButton::Left) {
                    if !self.has_panel() && self.hit_window().is_none() {
                        let occ = self.occluding_window_rects();
                        if let Some(hit) = self.widgets_host.hit_widget_button(
                            self.cursor.0,
                            self.cursor.1,
                            &self.grid.metrics,
                            self.scale,
                            &self.grid,
                            &occ,
                        ) {
                            if self.grid.is_editing() {
                                let app = match &hit {
                                    desktop_widgets_host::WidgetHit::Action(a, _, _)
                                    | desktop_widgets_host::WidgetHit::Open(a)
                                    | desktop_widgets_host::WidgetHit::Retry(a)
                                    | desktop_widgets_host::WidgetHit::BlankConsumed(a) => {
                                        a.as_str()
                                    }
                                };
                                // F-02: Freeze business clicks during edit mode,
                                // while allowing >=6px widget drag pickup on the grid.
                                self.grid.record_suppressed_business_click(
                                    app,
                                    self.ws.current,
                                    &self.config.wallpaper_path,
                                    self.trace_ux,
                                );
                                self.grid.begin_drag(
                                    format!("widget:{app}"),
                                    self.cursor.0,
                                    self.cursor.1,
                                );
                            } else {
                                match hit {
                                    desktop_widgets_host::WidgetHit::Action(app, act, arg) => {
                                        self.widgets_host.dispatch_widget_action(
                                            &app,
                                            &act,
                                            arg.as_deref(),
                                            self.ws.current,
                                            self.trace_ux,
                                        );
                                    }
                                    desktop_widgets_host::WidgetHit::Retry(app) => {
                                        self.widgets_host.retry_disconnected(
                                            &app,
                                            self.ws.current,
                                            self.trace_ux,
                                        );
                                    }
                                    desktop_widgets_host::WidgetHit::Open(app) => {
                                        match self.widgets_host.open_or_promote(&app) {
                                            crate::ui::desktop_widgets::OpenOrPromoteAction::FocusExistingWindow {
                                                slot,
                                                workspace,
                                            } => {
                                                if workspace != self.ws.current {
                                                    self.select_workspace(workspace, false);
                                                }
                                                self.raise_slot(slot);
                                            }
                                            crate::ui::desktop_widgets::OpenOrPromoteAction::CoalescedPendingLaunch => {}
                                            _ => {
                                                let (status, _) = self.launch_or_activate(&app);
                                                if status != "ok" && status != "focused" {
                                                    self.widgets_host.hub.on_launch_failed(&app);
                                                }
                                            }
                                        }
                                    }
                                    desktop_widgets_host::WidgetHit::BlankConsumed(_) => {}
                                }
                            }
                            self.ws.consume_release(button);
                            return self.sync_focused_ime();
                        }
                    }
                }
                if button == MouseButton::Right && self.desktop_menu() {
                    self.dismiss_panel();
                    return self.sync_focused_ime();
                }
                if button == MouseButton::Right
                    && self.shell.is_some()
                    && self.shell_child.is_some()
                    && !self.has_panel()
                    && self
                        .shell_routes(self.cursor.0, self.cursor.1)
                        .iter()
                        .any(|r| r.0 == BG_WID)
                {
                    // Hold input from the press until the matching Shell response.
                    // An immediate key must not slip through the IPC round trip.
                    self.context_pending = true;
                    self.ws.consume_release(button);
                    self.sync_shell_projection(false);
                }
                self.send_pointer(
                    |wid, x, y| InputMsg::PointerPressed {
                        wid,
                        button,
                        x,
                        y,
                        modifiers: 0,
                    },
                    self.cursor.0,
                    self.cursor.1,
                );
            }
            DesktopHostMsg::PointerReleased(button) => {
                if matches!(button, MouseButton::Left) && self.grid.has_active_drag() {
                    if let Some((ref drag_id, _, _, _)) = self.grid.drag_origin {
                        if drag_id.starts_with("widget:") {
                            let id_owned = drag_id.clone();
                            if self.grid.drop_at(
                                &id_owned,
                                self.cursor.0,
                                self.cursor.1,
                                self.ws.current,
                                &self.config.wallpaper_path,
                                self.trace_ux,
                            ) {
                                self.push_desktop_surface();
                            }
                            self.ws.take_release(button);
                            return Task::none();
                        }
                    }
                }
                if self.pointer(Some((button, false))) {
                    return Task::none();
                }
                self.send_pointer(
                    |wid, x, y| InputMsg::PointerReleased {
                        wid,
                        button,
                        x,
                        y,
                        modifiers: 0,
                    },
                    self.cursor.0,
                    self.cursor.1,
                );
            }
            DesktopHostMsg::FileHovered(path) => {
                let value = path.to_string_lossy().into_owned();
                self.forward_file_dnd(|wid| InputMsg::FileHovered {
                    wid,
                    path: value.clone(),
                });
            }
            DesktopHostMsg::FileDropped(path) => {
                let value = path.to_string_lossy().into_owned();
                self.forward_file_dnd(|wid| InputMsg::FileDropped {
                    wid,
                    path: value.clone(),
                });
            }
            DesktopHostMsg::FilesHoveredLeft => {
                self.forward_file_dnd(|wid| InputMsg::FilesHoveredLeft { wid });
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

                // 0. A shell child that died leaves a desktop without icons or
                //    bar; say so once instead of failing silently (DEBT-023).
                let shell_exited = self.shell_child.as_mut().and_then(shell_child_exit);
                if let Some(status) = shell_exited {
                    eprintln!(
                            "[session] shell outproc exited early ({status}) — desktop shell (icons, bar) is gone; rerun with AUTO_OUTPROC_STDERR=1 to see its stderr"
                        );
                    self.shell_child = None;
                    self.context_pending = false;
                    self.popover_start = None;
                    self.popover_frame = None;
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

                // 3b. PLAN-119 (UX-03): Live desktop widget & Activity Island tick
                // with occlusion/workspace gating (0 redraws while hidden).
                let occ = self.occluding_window_rects();
                if self.widgets_host.on_tick(
                    self.ws.current,
                    self.config.dark_theme,
                    &occ,
                    &self.grid.metrics,
                    self.scale,
                    &self.grid,
                ) {
                    #[cfg(feature = "desktop-rq-present")]
                    iced_wgpu::window::compositor::desktop_redraw(true);
                }

                for slot in crate::ui::session::take_pending_closes() {
                    self.close_slot(slot);
                }
                // Advance application surfaces even while hidden to return frame credits.
                let appearance_changed = self.poll_appearance();
                let changed = self.poll_ace_children() || appearance_changed;
                self.drain_ime_uplinks();

                // 5. Pump attached outproc shell frames + DesktopBus commands.
                let (should_shutdown, shell_changed) = self.pump_shell();
                if should_shutdown {
                    self.shutting_down = true;
                    self.cleanup_processes();
                    return iced::exit();
                }

                // Popover and Chrome dismissal are acknowledged by Shell frames.
                if self.picker_pending {
                    self.open_picker();
                }

                // 6. Push updated shell projection + clock when needed.
                self.sync_shell_projection(changed);
                let now_ms = self.ws.elapsed_ms();
                let dt_ms = self
                    .ws
                    .last_tick_ms
                    .map(|prev| (now_ms - prev).max(0.0))
                    .unwrap_or(16.0);
                self.ws.last_tick_ms = Some(now_ms);
                let mut anim_redraw = false;
                if self.ws.transition.advance(dt_ms as f32) {
                    anim_redraw = true;
                    if dt_ms > 50.0 {
                        self.ws.transition.degrade_step();
                    }
                    if self.ws.transition.progress >= 1.0 {
                        let tid = self.ws.transition.active_id;
                        self.ws.transition.complete_callback(tid);
                    }
                }
                // PLAN-121 F-02: Advance active banner TTL (paused while hovered/focused/screen-reader)
                // and periodically enforce retention caps (items & age) with watermark persistence.
                if self.notifications.tick_banner(dt_ms.round() as u64) {
                    anim_redraw = true;
                }
                if self.tray.tick(dt_ms.round() as u64) {
                    if let Some(conn) = self.shell.as_mut() {
                        conn.last_proj_fp = None;
                    }
                    anim_redraw = true;
                }
                if self.variants.tick(dt_ms.round() as u64) {
                    self.sync_variant_layout();
                    if let Some(conn) = self.shell.as_mut() {
                        conn.last_proj_fp = None;
                    }
                    self.emit_variant_trace(
                        "trial_auto_revert",
                        Some(self.variants.active_variant_id()),
                    );
                    anim_redraw = true;
                }
                let now_epoch_s = chrono::Utc::now().timestamp().max(0) as u64;
                if now_epoch_s >= self.last_retention_check_s.saturating_add(5) {
                    self.last_retention_check_s = now_epoch_s;
                    if self.notifications.enforce_retention(now_epoch_s) > 0 {
                        let _ = self.notifications.persist();
                        if conn_notes_visible(self) {
                            self.push_notes_surface();
                        }
                        if let Some(conn) = self.shell.as_mut() {
                            conn.last_proj_fp = None;
                        }
                        anim_redraw = true;
                    }
                }
                let _redraw = self.visible_changes() || shell_changed || changed || anim_redraw;
                if let Some((tid, t_in, slot)) = self.ws.pending_motion_present.take() {
                    let t_pres = self.ws.elapsed_ms();
                    if self.trace_ux || std::env::var_os("AUTO_OS_RQ_METRICS").is_some() {
                        eprintln!(
                            "[ux-motion] {}",
                            serde_json::json!({
                                "action": "frame_present",
                                "tid": tid,
                                "slot": slot,
                                "t_input_ms": t_in,
                                "t_present_ms": t_pres,
                                "frame_interval_ms": dt_ms,
                                "degrade": self.ws.transition.degrade,
                                "no_cull": std::env::var_os("AUTO_OS_RQ_NO_CULL").is_some(),
                            })
                        );
                    }
                }
                #[cfg(feature = "desktop-rq-present")]
                iced_wgpu::window::compositor::desktop_redraw(_redraw);
                #[cfg(all(target_os = "linux", feature = "linux-x11"))]
                if let Some(keys) = self.ws.check_away_release(self.window_id) {
                    return Task::batch([keys, self.sync_focused_ime()]);
                }
                return self.sync_focused_ime();
            }
        }
        Task::none()
    }

    // Polling is read-only. Only an explicit picker selection writes a setting.
    fn poll_appearance(&mut self) -> bool {
        if self.config_poll.elapsed() < Duration::from_millis(400) {
            return false;
        }
        self.config_poll = std::time::Instant::now();
        let mtime = crate::ui::desktop_config::config_mtime();
        if mtime.is_none() {
            self.config_mtime = None;
            return false;
        }
        if mtime == self.config_mtime {
            return false;
        }
        let Ok(next) = crate::ui::desktop_config::reload(&self.config) else {
            self.config_mtime = None;
            return false;
        };
        self.config_mtime = mtime;
        let dock_changed = next.dock_position != self.config.dock_position;
        let changed = next.dark_theme != self.config.dark_theme
            || next.wallpaper_path != self.config.wallpaper_path
            || next.wallpapers_dir != self.config.wallpapers_dir;
        if changed {
            // An empty target slot also keeps an implicit directory default.
            if !next.wallpaper_path.is_empty()
                || !self.config.wallpaper_path.is_empty()
                || next.wallpapers_dir != self.config.wallpapers_dir
            {
                self.wallpaper = resolve_wallpaper(&next, &self.manifest_root);
            }
            if self.trace_ux {
                eprintln!(
                    "[ux-appearance] dark={} image={}",
                    next.dark_theme,
                    self.wallpaper.is_some()
                );
            }
        }
        let requested = !next.wallpaper_request.is_empty()
            && next.wallpaper_request != self.config.wallpaper_request;
        self.config = next;
        if dock_changed {
            self.sync_variant_layout();
            if let Some(conn) = self.shell.as_mut() {
                conn.last_proj_fp = None;
            }
            self.sync_shell_projection(false);
        }
        if changed {
            self.grid.sync_context(
                self.ws.current,
                &self.config.wallpaper_path,
                self.trace_ux,
            );
            let occ = self.occluding_window_rects();
            self.widgets_host.sync_context(
                self.ws.current,
                self.config.dark_theme,
                &occ,
                &self.grid.metrics,
                self.scale,
                &self.grid,
                self.trace_ux,
            );
            self.push_desktop_surface();
        }
        if requested {
            self.open_picker();
        }
        changed || dock_changed || requested
    }

    pub(super) fn occluding_window_rects(&self) -> Vec<iced::Rectangle> {
        if self.ws.show_desktop {
            return Vec::new();
        }
        self.spawned
            .iter()
            .filter(|s| s.workspace == self.ws.current && s.available())
            .filter_map(|s| s.window.as_ref())
            .filter(|w| !w.minimized)
            .map(|w| w.rect)
            .collect()
    }

    fn desktop_menu(&self) -> bool {
        self.context_pending || self.popover_start.is_some()
    }

    fn focused_ime_request(&self) -> Option<crate::ui::desktop_protocol::message::ImeReq> {
        let slot = self.focus_slot()?;
        let app = self.spawned.iter().find(|s| s.record.slot == Some(slot))?;
        let win = app.window.as_ref()?;
        let mut req = win.client.as_ref()?.ime_applied.clone()?;
        let (ox, oy) = win.content_origin();
        req.cursor.x += ox;
        req.cursor.y += oy;
        Some(req)
    }

    #[cfg(not(target_os = "linux"))]
    fn sync_focused_ime(&mut self) -> Task<DesktopHostMsg> {
        use crate::ui::desktop_protocol::win_ime;
        let desired = self.focused_ime_request();
        if desired == self.last_ime_applied {
            return Task::none();
        }
        self.last_ime_applied = desired.clone();
        let Some(win_id) = self.window_id else {
            return Task::none();
        };
        let scale = self.scale as f64;
        match desired {
            Some(req) => iced::window::run(win_id, move |w| {
                win_ime::enable(w, &req, scale, " desktop", win_id);
            })
            .map(|_| DesktopHostMsg::Tick),
            None => iced::window::run(win_id, move |w| {
                win_ime::disable(w, " desktop");
            })
            .map(|_| DesktopHostMsg::Tick),
        }
    }

    #[cfg(target_os = "linux")]
    fn sync_focused_ime(&mut self) -> Task<DesktopHostMsg> {
        // A client can move the caret or drop focus without changing its display list.
        if !self.opts.native_windows {
            let desired = self.focused_ime_request();
            if desired != self.last_ime_applied {
                self.last_ime_applied = desired;
                #[cfg(feature = "desktop-rq-present")]
                iced_wgpu::window::compositor::desktop_redraw(true);
            }
        }
        Task::none()
    }

    fn drain_ime_uplinks(&mut self) {
        #[cfg(not(target_os = "linux"))]
        {
            for ev in crate::ui::desktop_protocol::win_ime::drain_uplinks() {
                if Some(ev.window) != self.window_id {
                    continue;
                }
                let input = match (ev.commit, ev.preedit) {
                    (Some(text), _) => Some(rqhost::LiveInput::ImeCommit { text }),
                    (None, Some((text, pos))) => {
                        let selection = (pos >= 0).then(|| (pos as usize, pos as usize));
                        Some(rqhost::LiveInput::ImePreedit { text, selection })
                    }
                    (None, None) => None,
                };
                if let Some(input) = input {
                    self.live(&input);
                }
            }
        }
    }

    fn dashboard_contains(&self, x: f32, y: f32) -> bool {
        let r = dashboard_rect();
        let left = ((self.viewport.width - r.w) * 0.5).max(0.);
        (left..=left + r.w).contains(&x) && (r.y..=r.y + r.h).contains(&y)
    }

    /// The compiled Shell paints its taskbar background first, then buttons
    /// and popovers. Read the same front buffer as view_desktop (including
    /// during a resize). Both Iced pointer events and RQ ops are logical px.
    fn taskbar(&self) -> Option<iced::Rectangle> {
        use crate::ui::desktop_protocol::message::DrawOp;
        let frame = self.shell.as_ref()?.face_drawlist(CHROME_WID)?;
        let rect = match frame.ops.first()? {
            DrawOp::Quad { rect, .. } | DrawOp::QuadR { rect, .. } => rect,
            _ => return None,
        };
        Some(iced::Rectangle::new(
            iced::Point::new(rect.x, rect.y),
            Size::new(rect.w, rect.h),
        ))
    }

    fn on_taskbar(&self, x: f32, y: f32) -> bool {
        if self.variants.active_variant_id()
            == crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID
            && y >= self.viewport.height - 64.0
        {
            return true;
        }
        self.taskbar()
            .is_some_and(|r| r.contains(iced::Point::new(x, y)))
    }

    fn fit_windows(&mut self) {
        let area = self.window_area();
        for window in self.spawned.iter_mut().filter_map(|s| s.window.as_mut()) {
            window.fit_with_scale(area, self.scale);
        }
    }

    /// Only the front face receives the event. Open popovers also own
    /// outside clicks, even when the click lands on the taskbar itself.
    fn shell_routes(&self, x: f32, y: f32) -> Vec<(u64, f32, f32)> {
        if self.picker.is_some() {
            return Vec::new();
        }
        if self.desktop_menu() {
            return vec![(BG_WID, x, y)];
        }
        if self.ws.switcher.is_some() {
            return vec![(SWITCHER_WID, x, y)];
        }
        if conn_notes_visible(self) {
            return vec![(NOTES_WID, x, y)];
        }
        if conn_dashboard_visible(self) {
            let r = dashboard_rect();
            return if self.dashboard_contains(x, y) {
                vec![(
                    DASHBOARD_WID,
                    x - ((self.viewport.width - r.w) * 0.5).max(0.),
                    y - r.y,
                )]
            } else {
                Vec::new()
            };
        }
        if self.ws.chrome_open || self.on_taskbar(x, y) {
            vec![(CHROME_WID, x, y)]
        } else {
            vec![(BG_WID, x, y)]
        }
    }

    /// Send a pointer event to the shell faces under the cursor.
    fn send_pointer(&mut self, event: impl Fn(u64, f32, f32) -> InputMsg, x: f32, y: f32) {
        let routes = self.shell_routes(x, y);
        if let Some(conn) = self.shell.as_mut() {
            for (wid, lx, ly) in routes {
                let _ = conn.end.send(&ProtocolMsg::Input(event(wid, lx, ly)));
            }
        }
    }

    /// Faces follow the viewport (window resize): surface sizes, the child's
    /// layout, and the desktop grid whose row count depends on the height.
    fn resize_shell(&mut self) {
        let (vw, vh) = (self.viewport.width, self.viewport.height);
        if let Some(conn) = self.shell.as_mut() {
            conn.resize_all(vw, vh);
        }
        eprintln!("[session] shell faces resized to {vw}x{vh}");
        self.push_desktop_surface();
        self.sync_shell_projection(true);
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
                // The bar face is the full viewport: the bar sits at its
                // bottom and its popovers (shutdown confirmation, workspaces,
                // dock menus) open upwards inside it.
                (
                    CHROME_WID,
                    shell_face::SHELL,
                    vw,
                    vh,
                    WRect::new(0.0, 0.0, vw, vh),
                )
            } else if decl.role == surface_role::DASHBOARD {
                let r = dashboard_rect();
                (
                    DASHBOARD_WID,
                    shell_face::DASHBOARD,
                    r.w,
                    r.h,
                    WRect::new(((vw - r.w) * 0.5).max(0.0), r.y, r.w, r.h),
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
        if let Some(conn) = self.shell.as_mut() {
            conn.resize_all(vw, vh);
        }
        eprintln!("[session] shell attached at viewport {vw}x{vh}");
        self.push_desktop_surface();
        self.sync_shell_projection(true);
        if std::env::var("AUTO030_TRACE").is_ok() {
            eprintln!(
                "[p030-host] shell routes bg={BG_WID} chrome={CHROME_WID} routes={}",
                self.shell.as_ref().map_or(0, |c| c.wid_to_surface.len())
            );
        }
    }

    /// Start the first registry app whose id is one of `ids` (or ends with
    /// `-<ids[0]>`), or raise it when already running; says so when none is
    /// registered instead of failing silently.
    fn launch_named(&mut self, ids: &[&str], what: &str) {
        let suffix = format!("-{}", ids[0]);
        let found = self
            .registry
            .iter()
            .find(|e| ids.contains(&e.id.as_str()) || e.id.ends_with(&suffix))
            .map(|e| e.id.clone());
        match found {
            Some(id) => {
                self.launch_or_activate(&id);
            }
            None => eprintln!("[session] {what} not started: no app {ids:?} in the registry"),
        }
    }

    /// Show or hide the dashboard: the face gets a fresh card list with the
    /// new visibility, and the bar button follows it.
    fn set_dashboard_visible(&mut self, visible: bool) {
        if let Some(conn) = self.shell.as_mut() {
            conn.dashboard_visible = visible;
            conn.last_proj_fp = None;
        }
        self.push_dashboard_surface();
    }

    /// Notification-centre content: single-source projection from `self.notifications`.
    /// Opening the panel NEVER clears unread count (PLAN-121 AC-02).
    fn push_notes_surface(&mut self) {
        let visible = self.shell.as_ref().map_or(false, |c| c.notes_visible);
        let now_s = chrono::Utc::now().timestamp().max(0) as u64;
        let panel_max_h = (self.window_area().height - 48.0).max(160.0) as u32;
        let snap = self
            .notifications
            .build_notes_snapshot(visible, panel_max_h, now_s);
        let mut buf = Vec::new();
        snap.wire_encode(&mut buf);
        if let Some(conn) = self.shell.as_mut() {
            conn.send_projection_push(shell_face::NOTIFICATION_CENTER, buf);
        }
    }

    pub(super) fn emit_notify_trace(
        &self,
        action: &str,
        item_id: Option<u64>,
        detail: Option<&str>,
    ) {
        self.emit_notify_trace_ms(action, item_id, detail, None);
    }

    pub(super) fn emit_notify_trace_timed(
        &self,
        action: &str,
        item_id: Option<u64>,
        detail: Option<&str>,
        started: std::time::Instant,
    ) {
        let op_ms = started.elapsed().as_secs_f64() * 1000.0;
        self.emit_notify_trace_ms(action, item_id, detail, Some(op_ms));
    }

    fn emit_notify_trace_ms(
        &self,
        action: &str,
        item_id: Option<u64>,
        detail: Option<&str>,
        host_op_ms: Option<f64>,
    ) {
        if !self.trace_ux {
            return;
        }
        let visible = conn_notes_visible(self);
        eprintln!(
            "[ux-notify] {}",
            serde_json::json!({
                "action": action,
                "item_id": item_id,
                "detail": detail,
                "visible": visible,
                "bell_highlighted": visible,
                "unread": self.notifications.unread_count(),
                "badge": self.notifications.badge_text(),
                "count": self.notifications.doc.items.len(),
                "focus": self.focus_slot(),
                "ws": self.ws.current,
                "expand_ms": self.notifications.panel_expand_ms(),
                "host_op_ms": host_op_ms,
                "banner_active": self.notifications.active_banner.is_some(),
                "elapsed_ms": self.ws.elapsed_ms(),
            })
        );
    }

    /// PLAN-121 F-01: Live host ACS task ingestion with immediate Activity Island reconciliation.
    pub(crate) fn ingest_acs_task_update(
        &mut self,
        ev: crate::ui::desktop_notifications::AcsTaskEvent,
    ) -> Result<Option<u64>, String> {
        let t0 = std::time::Instant::now();
        let provider = ev.provider_id.clone();
        let res = self.notifications.ingest_acs_task_event(ev, self.ws.current);
        if let Ok(nid) = res {
            self.notifications
                .sync_tasks_to_island(&mut self.widgets_host.hub.island);
            if conn_notes_visible(self) {
                self.push_notes_surface();
            }
            if let Some(conn) = self.shell.as_mut() {
                conn.last_proj_fp = None;
            }
            self.emit_notify_trace_timed("acs_task", nid, Some(&provider), t0);
        }
        res
    }

    /// PLAN-121 F-01: Install/update scoped ACS action grant on live host and refresh island/panel.
    pub(crate) fn set_acs_grant(
        &mut self,
        grant: crate::ui::desktop_notifications::AcsActionGrant,
    ) {
        self.notifications.set_acs_grant(grant);
        self.notifications
            .sync_tasks_to_island(&mut self.widgets_host.hub.island);
        if conn_notes_visible(self) {
            self.push_notes_surface();
        }
    }

    /// PLAN-121 F-01: Consume external reminder trigger receipt on live host.
    pub(crate) fn consume_external_reminder(
        &mut self,
        receipt: crate::ui::desktop_notifications::ReminderTriggerReceipt,
    ) -> Result<Option<u64>, String> {
        let t0 = std::time::Instant::now();
        let provider = receipt.provider_id.clone();
        let res = self
            .notifications
            .consume_reminder_trigger(receipt, self.ws.current);
        if let Ok(Some(nid)) = res {
            if conn_notes_visible(self) {
                self.push_notes_surface();
            }
            if let Some(conn) = self.shell.as_mut() {
                conn.last_proj_fp = None;
            }
            self.emit_notify_trace_timed("reminder_trigger", Some(nid), Some(&provider), t0);
        }
        res
    }

    /// PLAN-121 F-01: Dispatch per-notification action button (`notes_action\t<id>\t<act>`)
    /// to ACS task action (with grant/confirmation/requery) or external reminder provider forwarding.
    pub(crate) fn dispatch_notification_action(
        &mut self,
        id: u64,
        action: &str,
        confirmed: bool,
        receipt_lost: bool,
    ) -> String {
        let t0 = std::time::Instant::now();
        let now_s = chrono::Utc::now().timestamp().max(0) as u64;
        let item_opt = self
            .notifications
            .doc
            .items
            .iter()
            .find(|i| i.id == id)
            .cloned();
        let Some(item) = item_opt else {
            return "not_found".to_string();
        };

        let outcome = if let Some(tk) = item.task_key {
            let principal = self
                .notifications
                .acs_tasks
                .get(&tk)
                .map(|r| r.principal.clone())
                .unwrap_or_default();
            let auto_confirmed = confirmed
                || self
                    .pending_cancel_confirm
                    .as_ref()
                    .is_some_and(|(pid, pact)| *pid == id && pact == action);
            let req_id = format!("host-{id}-{action}-{now_s}");
            let res = self.notifications.request_acs_action(
                &principal,
                &tk.provider_id,
                &tk.task_id,
                action,
                &req_id,
                auto_confirmed,
                receipt_lost,
                now_s,
            );
            match res {
                crate::ui::desktop_notifications::AcsActionResult::Accepted { .. } => {
                    self.pending_cancel_confirm = None;
                    self.notifications.panel_notice =
                        Some(format!("已向 {} 提交 {} 操作", tk.provider_id, action));
                    "accepted".to_string()
                }
                crate::ui::desktop_notifications::AcsActionResult::ConfirmationRequired { .. } => {
                    self.pending_cancel_confirm = Some((id, action.to_string()));
                    self.notifications.panel_notice =
                        Some(format!("请再次点击「{}」确认执行", action));
                    "confirmation_required".to_string()
                }
                crate::ui::desktop_notifications::AcsActionResult::PendingRequery { .. } => {
                    self.pending_cancel_confirm = None;
                    self.notifications.panel_notice =
                        Some(format!("{} 回执超时，正在重查任务状态", tk.provider_id));
                    "pending_requery".to_string()
                }
                crate::ui::desktop_notifications::AcsActionResult::Denied { code, .. } => {
                    self.pending_cancel_confirm = None;
                    self.notifications.panel_notice =
                        Some(format!("操作已拒绝（{}）", code));
                    format!("denied:{code}")
                }
            }
        } else if item.reminder_key.is_some() {
            let new_ts = if action.starts_with("snooze") {
                Some(now_s.saturating_add(600))
            } else {
                None
            };
            match self
                .notifications
                .forward_reminder_intent(id, action, new_ts)
            {
                Ok(fwd) => {
                    self.notifications.panel_notice = Some(format!(
                        "已将提醒「{}」转发至 {}",
                        fwd.intent, fwd.provider_id
                    ));
                    format!("reminder_forwarded:{}", fwd.provider_id)
                }
                Err(e) => {
                    self.notifications.panel_notice = Some(format!("提醒操作失败（{e}）"));
                    format!("reminder_error:{e}")
                }
            }
        } else {
            "unsupported".to_string()
        };

        self.notifications
            .sync_tasks_to_island(&mut self.widgets_host.hub.island);
        self.push_notes_surface();
        if let Some(conn) = self.shell.as_mut() {
            conn.last_proj_fp = None;
        }
        self.emit_notify_trace_timed("action", Some(id), Some(&outcome), t0);
        outcome
    }

    pub(super) fn close_notes_panel(&mut self, reason: &str) {
        let t0 = std::time::Instant::now();
        let was_visible = conn_notes_visible(self);
        if !was_visible {
            // Idempotent close: repeated/stale notes_close NEVER re-opens the panel!
            self.emit_notify_trace_timed("close_idempotent_noop", None, Some(reason), t0);
            return;
        }
        if let Some(conn) = self.shell.as_mut() {
            conn.notes_visible = false;
            conn.last_proj_fp = None;
        }
        self.notifications.selected_action_slot = None;
        self.push_notes_surface();
        if let Some(prev_slot) = self.pre_notes_focus.take() {
            if self
                .spawned
                .iter()
                .any(|s| s.record.slot == Some(prev_slot) && s.available())
            {
                self.raise_slot(prev_slot);
            }
        }
        self.sync_shell_projection(false);
        self.emit_notify_trace_timed("close", None, Some(reason), t0);
    }

    fn tray_card_contains(&self, x: f32, y: f32) -> bool {
        let vw = self.viewport.width;
        let vh = self.viewport.height;
        let card_w = 348.0_f32.min((vw - 24.0).max(240.0));
        let card_h = if self.tray.clock_popover_open {
            116.0
        } else {
            let mut h = 396.0_f32;
            h += (self.tray.privacy_consumers.len() as f32) * 28.0;
            if self.tray.pending_display_revert.is_some() {
                h += 32.0;
            }
            if self.tray.last_status_notice.is_some() {
                h += 28.0;
            }
            h.min((vh - 72.0).max(160.0))
        };
        let is_split = self.variants.active_variant_id()
            == crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID;
        let pos = if is_split {
            "split"
        } else {
            self.config.dock_position.as_str()
        };
        match pos {
            "split" => {
                let left = (vw - card_w - 12.0).max(8.0);
                let right = left + card_w;
                let top = 72.0_f32;
                let bottom = (top + card_h).min(vh - 72.0);
                x >= left && x <= right && y >= top && y <= bottom
            }
            "top" => {
                let left = (vw - card_w - 12.0).max(8.0);
                let right = left + card_w;
                let top = 64.0_f32;
                let bottom = (top + card_h).min(vh - 12.0);
                x >= left && x <= right && y >= top && y <= bottom
            }
            "left" => {
                let left = 72.0_f32;
                let right = (left + card_w).min(vw - 8.0);
                let bottom = (vh - 12.0).max(60.0);
                let top = (bottom - card_h).max(8.0);
                x >= left && x <= right && y >= top && y <= bottom
            }
            "right" => {
                let left = (vw - card_w - 72.0).max(8.0);
                let right = left + card_w;
                let bottom = (vh - 12.0).max(60.0);
                let top = (bottom - card_h).max(8.0);
                x >= left && x <= right && y >= top && y <= bottom
            }
            _ => {
                let left = (vw - card_w - 12.0).max(8.0);
                let right = left + card_w;
                let bottom = (vh - 64.0).max(60.0);
                let top = (bottom - card_h).max(8.0);
                x >= left && x <= right && y >= top && y <= bottom
            }
        }
    }

    fn variant_banner_contains(&self, x: f32, y: f32) -> bool {
        if self.variants.state.pending_trial.is_none() && !self.variants.state.safe_mode {
            return false;
        }
        let is_split = self.variants.active_variant_id()
            == crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID;
        let top = if is_split { 72.0_f32 } else { 14.0_f32 };
        let cx = self.viewport.width * 0.5;
        x >= (cx - 340.0).max(0.0)
            && x <= (cx + 340.0).min(self.viewport.width)
            && y >= (top - 4.0).max(0.0)
            && y <= top + 52.0
    }

    fn variant_studio_contains(&self, x: f32, y: f32) -> bool {
        if !self.variant_studio_open {
            return false;
        }
        let w = 480.0_f32.min((self.viewport.width - 32.0).max(320.0));
        let h = 340.0_f32;
        let left = ((self.viewport.width - w) * 0.5).max(8.0);
        let top = ((self.viewport.height - h) * 0.5).max(76.0);
        x >= left && x <= left + w && y >= top && y <= top + h
    }

    fn effective_dock_insets(&self) -> (f32, f32, f32, f32) {
        if self.variants.active_variant_id()
            == crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID
        {
            let wa = crate::ui::desktop_variants::compute_variant_work_area(
                self.variants.active_variant_id(),
                self.viewport.width,
                self.viewport.height,
                SHELL_BAND_H,
            );
            return (wa.top_inset, wa.bottom_inset, 0.0, 0.0);
        }
        match self.config.dock_position.as_str() {
            "top" => (SHELL_BAND_H, 0.0, 0.0, 0.0),
            "left" => (0.0, 0.0, SHELL_SIDE_W, 0.0),
            "right" => (0.0, 0.0, 0.0, SHELL_SIDE_W),
            _ => (0.0, SHELL_BAND_H, 0.0, 0.0),
        }
    }

    fn set_dock_position(&mut self, pos: &str) {
        if !matches!(pos, "bottom" | "top" | "left" | "right") {
            return;
        }
        // Selecting an explicit 4-edge single bar exits split-bar trial/variant back to single bar.
        if self.variants.active_variant_id()
            == crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID
        {
            self.start_builtin_variant_trial(
                crate::ui::desktop_variants::BUILTIN_SAFE_VARIANT_ID,
            );
            let _ = self.variants.confirm_trial();
        }
        if self.config.dock_position != pos {
            self.config.dock_position = pos.to_string();
            let _ = crate::ui::desktop_config::save(&self.config);
            self.config_mtime = crate::ui::desktop_config::config_mtime();
        }
        self.sync_variant_layout();
        if let Some(conn) = self.shell.as_mut() {
            conn.last_proj_fp = None;
        }
        self.sync_shell_projection(false);
    }

    fn sync_variant_layout(&mut self) {
        let (bar_top, bar_bottom, bar_left, bar_right) = self.effective_dock_insets();
        self.grid.sync_dock_insets(
            self.viewport,
            self.scale,
            bar_top,
            bar_bottom,
            bar_left,
            bar_right,
            self.ws.current,
            &self.config.wallpaper_path,
        );
        self.push_desktop_surface();
        self.fit_windows();
    }

    fn variant_studio_target_dir(&self) -> PathBuf {
        if let Some(ref p) = self.variant_studio_dir {
            return p.clone();
        }
        let base = crate::ui::desktop_variants::default_variant_state_path()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| std::env::temp_dir().join("autoos_variants"));
        base.join("variants").join("user-copy")
    }

    fn variant_studio_copy_builtin(&mut self) {
        let dir = self.variant_studio_target_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.variant_studio_status = format!("创建用户变体目录失败: {e}");
            return;
        }
        let manifest = crate::ui::desktop_variants::VariantPackageManifest {
            id: "user-copy".into(),
            name: "用户自定义变体副本".into(),
            dock_position: "top".into(),
            ..Default::default()
        };
        let sample_at = "widget Desktop {\n    state {\n        var __wm_variant_id str = \"split_top_bar_dock\"\n    }\n    view {\n        col {\n            text \"User Auto Variant\"\n        }\n    }\n}\n";
        let _ = std::fs::write(
            dir.join("variant.json"),
            serde_json::to_vec_pretty(&manifest).unwrap_or_default(),
        );
        let _ = std::fs::write(dir.join("shell.at"), sample_at);
        self.variant_studio_dir = Some(dir.clone());
        self.variant_studio_preview_digest = None;
        self.variant_studio_status = format!("已复制内置模板至 {}", dir.display());
        self.emit_variant_trace("studio_copy", Some(&dir.to_string_lossy()));
    }

    fn variant_studio_validate(&mut self) {
        let dir = self.variant_studio_target_dir();
        let Ok(manifest_raw) = std::fs::read_to_string(dir.join("variant.json")) else {
            self.variant_studio_status = "请先点击「复制内置源码」生成用户变体包".into();
            return;
        };
        let Ok(manifest) = serde_json::from_str::<
            crate::ui::desktop_variants::VariantPackageManifest,
        >(&manifest_raw) else {
            self.variant_studio_status = "variant.json 解析失败".into();
            return;
        };
        let Ok(sources) = crate::ui::desktop_variants::load_package_sources(&dir) else {
            self.variant_studio_status = "读取 .at 源码失败".into();
            return;
        };
        let mut assets = BTreeSet::new();
        for a in &manifest.assets {
            if dir.join(a).is_file() {
                assets.insert(a.clone());
            }
        }
        let rep = crate::ui::desktop_variants::validate_variant_package(
            &manifest,
            &sources,
            &assets,
            std::env::var_os("AUTO_SHELL_PACK").is_some(),
            self.viewport.width.round() as i32,
            self.viewport.height.round() as i32,
        );
        if rep.admitted {
            self.variant_studio_status = format!(
                "真实 AutoUI 解析与准入通过 · digest={}..",
                &rep.package_digest[..12.min(rep.package_digest.len())]
            );
            self.emit_variant_trace("studio_validate_ok", Some(&rep.package_digest));
        } else {
            let first = rep
                .diagnostics
                .first()
                .map(|d| format!("{}:{} [{}] {}", d.file, d.line, d.code, d.message))
                .unwrap_or_else(|| "准入失败".into());
            self.variant_studio_status = format!("准入拒绝 ({} 项): {first}", rep.diagnostics.len());
            self.emit_variant_trace("studio_validate_err", Some(&first));
        }
    }

    fn variant_studio_preview_isolated(&mut self) {
        let dir = self.variant_studio_target_dir();
        if !dir.join("variant.json").is_file() {
            self.variant_studio_status = "请先点击「复制内置源码」".into();
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            self.variant_studio_status = "无法定位宿主可执行文件".into();
            return;
        };
        let out = std::process::Command::new(exe)
            .env_clear()
            .args(["--internal-variant-preview", &dir.to_string_lossy()])
            .output();
        match out {
            Ok(o) if o.status.success() => {
                let txt = String::from_utf8_lossy(&o.stdout);
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(txt.trim()) {
                    if v["admitted"].as_bool() == Some(true) {
                        let dig = v["package_digest"].as_str().unwrap_or("").to_string();
                        self.variant_studio_preview_digest = Some(dig.clone());
                        self.variant_studio_status = format!(
                            "隔离预览子进程通过 (pid={}, real_calls=0, digest={}..)",
                            v["pid"],
                            &dig[..12.min(dig.len())]
                        );
                        self.emit_variant_trace("studio_preview_ok", Some(&dig));
                    } else {
                        self.variant_studio_preview_digest = None;
                        self.variant_studio_status = "隔离预览拒绝：存在未修复诊断".into();
                        self.emit_variant_trace("studio_preview_err", None);
                    }
                } else {
                    self.variant_studio_status = "隔离预览输出解析失败".into();
                }
            }
            _ => {
                self.variant_studio_status = "隔离预览子进程执行失败".into();
            }
        }
    }

    fn variant_studio_start_trial(&mut self) {
        let Some(ref preview_dig) = self.variant_studio_preview_digest.clone() else {
            self.variant_studio_status = "须先通过「隔离预览」才可试用".into();
            return;
        };
        let dir = self.variant_studio_target_dir();
        let Ok(manifest_raw) = std::fs::read_to_string(dir.join("variant.json")) else {
            return;
        };
        let Ok(manifest) = serde_json::from_str::<
            crate::ui::desktop_variants::VariantPackageManifest,
        >(&manifest_raw) else {
            return;
        };
        let Ok(sources) = crate::ui::desktop_variants::load_package_sources(&dir) else {
            return;
        };
        let cur_dig = crate::ui::desktop_variants::compute_package_digest(&manifest, &sources);
        match self.variants.start_trial(&manifest.id, &cur_dig, preview_dig) {
            Ok(()) => {
                self.variant_studio_open = false;
                self.sync_variant_layout();
                if let Some(conn) = self.shell.as_mut() {
                    conn.last_proj_fp = None;
                }
                self.sync_shell_projection(false);
                self.emit_variant_trace("studio_trial_start", Some(&manifest.id));
            }
            Err(e) => {
                self.variant_studio_status = format!("拒绝试用 ({e})：请重新检查并预览");
                self.emit_variant_trace("studio_trial_err", Some(&e));
            }
        }
    }

    fn handle_tray_input_cycle(&mut self) {
        match self.tray.try_cycle_input_source() {
            Ok(label) => {
                if let Some(conn) = self.shell.as_mut() {
                    conn.last_proj_fp = None;
                }
                self.sync_shell_projection(false);
                self.emit_tray_trace("input_cycle", Some(label));
            }
            Err(reason) => {
                self.emit_tray_trace("input_cycle_readonly", Some(reason));
            }
        }
    }

    fn sync_privacy_flag_across_surfaces(&mut self, flag: &str, on: bool) {
        self.notifications
            .set_privacy_flag(flag, on, self.ws.current);
        self.widgets_host
            .set_privacy_flag(flag, on, self.ws.current, self.trace_ux);
        match flag {
            "share" | "screen_share" | "screen_sharing" | "sharing" => {
                if on {
                    self.tray
                        .set_privacy_consumer("screen_share", "host", "屏幕共享");
                } else {
                    let _ = self.tray.stop_privacy_consumer("screen_share");
                }
            }
            "lock" | "locked" => {
                self.tray.set_locked(on);
            }
            _ => {}
        }
        if conn_notes_visible(self) {
            self.push_notes_surface();
        }
        if let Some(conn) = self.shell.as_mut() {
            conn.last_proj_fp = None;
        }
        self.sync_shell_projection(false);
    }

    fn emit_tray_trace(&self, action: &str, detail: Option<&str>) {
        if self.trace_ux {
            eprintln!(
                "[ux-tray] {}",
                serde_json::json!({
                    "action": action,
                    "detail": detail,
                    "panel_open": self.tray.panel_open,
                    "clock_open": self.tray.clock_popover_open,
                    "input_scheme": self.tray.ime.scheme.short_label(),
                    "status_summary": self.tray.tray_status_summary(),
                    "has_battery": self.tray.has_battery,
                    "narrow_mode": self.tray.narrow_mode,
                    "privacy_count": self.tray.privacy_consumers.len(),
                    "session_mode": self.tray.session_mode,
                    "selected_section": self.tray.selected_section,
                    "focus": self.focus_slot(),
                })
            );
        }
    }

    pub(super) fn close_tray_panels(&mut self, reason: &str) {
        if !self.tray.panel_open && !self.tray.clock_popover_open {
            return;
        }
        self.tray.panel_open = false;
        self.tray.clock_popover_open = false;
        self.tray.bump();
        if let Some(conn) = self.shell.as_mut() {
            conn.last_proj_fp = None;
        }
        if let Some(prev_slot) = self.pre_tray_focus.take() {
            if self
                .spawned
                .iter()
                .any(|s| s.record.slot == Some(prev_slot) && s.available())
            {
                self.raise_slot(prev_slot);
            }
        }
        self.sync_shell_projection(false);
        self.emit_tray_trace("close", Some(reason));
    }

    fn emit_variant_trace(&self, action: &str, detail: Option<&str>) {
        if self.trace_ux {
            eprintln!(
                "[ux-variant] {}",
                serde_json::json!({
                    "action": action,
                    "detail": detail,
                    "variant_id": self.variants.active_variant_id(),
                    "trial_secs": self.variants.trial_remaining_secs(),
                    "safe_mode": self.variants.state.safe_mode,
                    "custom_disabled": self.variants.state.custom_variants_disabled,
                    "windows_count": self.spawned.iter().filter(|s| s.available()).count(),
                    "focus": self.focus_slot(),
                    "dark_theme": self.config.dark_theme,
                })
            );
        }
    }

    fn start_builtin_variant_trial(&mut self, id: &str) {
        let digest = format!("builtin:{id}:v1");
        if self.variants.start_trial(id, &digest, &digest).is_ok() {
            self.close_tray_panels("variant_trial");
            self.sync_variant_layout();
            if let Some(conn) = self.shell.as_mut() {
                conn.last_proj_fp = None;
            }
            self.sync_shell_projection(false);
            self.emit_variant_trace("trial_start", Some(id));
        }
    }

    fn enter_variant_safe_mode(&mut self, reason: &str) {
        self.close_tray_panels("safe_mode");
        self.variant_studio_open = false;
        self.variants.enter_safe_mode(reason, true);
        self.sync_variant_layout();
        if let Some(conn) = self.shell.as_mut() {
            conn.last_proj_fp = None;
        }
        self.sync_shell_projection(false);
        self.emit_variant_trace("safe_mode", Some(reason));
    }

    fn open_notification_item(&mut self, id: u64) {
        let live_windows: Vec<crate::ui::desktop_notifications::LiveWindowRef> = self
            .spawned
            .iter()
            .filter(|s| s.available())
            .filter_map(|s| {
                let slot = s.record.slot?;
                Some(crate::ui::desktop_notifications::LiveWindowRef {
                    app_id: s.record.app.clone(),
                    slot,
                    generation: u64::from(s.record.generation),
                    workspace_id: s.workspace,
                    doc_ref: s.doc_title.clone(),
                })
            })
            .collect();
        let reg_apps: BTreeSet<String> = self.registry.iter().map(|e| e.id.clone()).collect();
        let resolution = self.notifications.open_item(id, &live_windows, &reg_apps);
        // Clear pre_notes_focus before closing if we are intentionally jumping to another target.
        let jumped = matches!(
            resolution,
            Some(
                crate::ui::desktop_notifications::JumpResolution::FocusWindow { .. }
                    | crate::ui::desktop_notifications::JumpResolution::LaunchApp { .. }
            )
        );
        if jumped {
            self.pre_notes_focus = None;
        }
        self.close_notes_panel("open_source");
        match resolution {
            Some(crate::ui::desktop_notifications::JumpResolution::FocusWindow {
                workspace_id,
                slot,
                ..
            }) => {
                if workspace_id != self.ws.current {
                    self.select_workspace(workspace_id, false);
                }
                self.raise_slot(slot);
                self.emit_notify_trace("jump_focus", Some(id), Some(&format!("ws={workspace_id},slot={slot}")));
            }
            Some(crate::ui::desktop_notifications::JumpResolution::LaunchApp {
                app_id,
                workspace_id,
                ..
            }) => {
                if workspace_id != self.ws.current {
                    self.select_workspace(workspace_id, false);
                }
                let (status, detail) = self.launch_or_activate(&app_id);
                self.launcher_receipt(&app_id, status, &detail, None);
                self.emit_notify_trace("jump_launch", Some(id), Some(&app_id));
            }
            Some(crate::ui::desktop_notifications::JumpResolution::MissingSource {
                explanation,
                ..
            }) => {
                // F-02: Surface missing-source explanation visibly as a non-focus-stealing top-right banner too!
                self.notifications.active_banner = Some(
                    crate::ui::desktop_notifications::ActiveBanner {
                        item_id: id,
                        title: "无法跳转原来源".to_string(),
                        msg: explanation.clone(),
                        source_app: "system".to_string(),
                        workspace_id: self.ws.current,
                        remaining_ms: crate::ui::desktop_notifications::DEFAULT_BANNER_TTL_MS,
                        paused: self.notifications.privacy.banner_paused(),
                        redacted: false,
                    },
                );
                self.emit_notify_trace("jump_missing_source", Some(id), Some(&explanation));
            }
            None => {}
        }
        self.push_notes_surface();
        self.sync_shell_projection(false);
    }

    /// Dashboard (desktop widgets) content: one card per registry app that
    /// declares a mini view. The mini-session host is retired, so a card shows
    /// the app's state (running or placeholder) and opens the app on click.
    fn dashboard_faces(&self) -> Vec<DashboardFace> {
        let migrated = self.grid.migrated_widget_spans();
        self.widgets
            .iter()
            .filter_map(|w| {
                let span = if let Some(ref map) = migrated {
                    let s = map.get(&w.id)?;
                    s.to_string()
                } else {
                    let parsed = w.span.parse::<usize>().unwrap_or(2);
                    if parsed == 3 { "3" } else { "2" }.to_string()
                };
                Some(DashboardFace {
                    status: if self.spawned.iter().any(|s| s.record.app == w.id) {
                        "running"
                    } else {
                        "placeholder"
                    }
                    .to_string(),
                    span,
                    ..w.clone()
                })
            })
            .collect()
    }

    /// The dashboard cards' rectangles for this viewport: id + placement.
    /// Shared by the drawing and the host's own pointer routing.
    fn dashboard_card_rects(&self) -> Vec<(String, WRect)> {
        let r = dashboard_rect();
        let pad = 12.0;
        let gap = 8.0;
        let n = self.widgets.len();
        if n == 0 {
            return Vec::new();
        }
        let card_w = ((r.w - 2.0 * pad - gap * n.saturating_sub(1) as f32) / n as f32).min(168.0);
        let row_w = card_w * n as f32 + gap * n.saturating_sub(1) as f32;
        let left = ((self.viewport.width - r.w) * 0.5).max(0.0) + pad;
        self.widgets
            .iter()
            .enumerate()
            .map(|(i, w)| {
                (
                    w.id.clone(),
                    WRect::new(
                        left + i as f32 * (card_w + gap),
                        r.y + pad,
                        card_w,
                        r.h - 2.0 * pad,
                    ),
                )
            })
            .collect()
    }

    /// The widget under a viewport point when the dashboard is showing.
    fn dashboard_card_at(&self, x: f32, y: f32) -> Option<String> {
        if !conn_dashboard_visible(self) {
            return None;
        }
        self.dashboard_card_rects()
            .into_iter()
            .find(|(_, r)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
            .map(|(id, _)| id)
    }

    /// The dashboard's cards, drawn by the host over the shell's panel frame:
    /// icon, title and state. Clicks are routed by the host's pointer handler
    /// ([`Self::dashboard_card_at`]) and start (or raise) the app.
    fn dashboard_cards(&self) -> Element<'static, DesktopHostMsg> {
        let dark = self.config.dark_theme;
        let gap = 8.0;
        let pad = 12.0;
        let n = self.widgets.len().max(1);
        let r = dashboard_rect();
        let card_w = ((r.w - 2.0 * pad - gap * n.saturating_sub(1) as f32) / n as f32).min(168.0);
        let mut row: iced::widget::Row<DesktopHostMsg> = iced::widget::Row::new().spacing(gap);
        for face in self.dashboard_faces() {
            let mut col: iced::widget::Column<DesktopHostMsg> = iced::widget::Column::new()
                .spacing(6.0)
                .align_x(Alignment::Center);
            if let Some(handle) = icon_file::load_sized(&face.icon, dark, 40.0) {
                col = col.push(
                    iced::widget::image(handle)
                        .width(Length::Fixed(40.0))
                        .height(Length::Fixed(40.0)),
                );
            }
            col = col.push(iced::widget::text(face.title.clone()).size(13));
            col = col.push(
                iced::widget::text(if face.status == "running" {
                    "运行中"
                } else {
                    "点击打开"
                })
                .size(11),
            );
            let card = container(col)
                .style(|_: &iced::Theme| container::Style {
                    background: Some(iced::Color::from_rgba8(30, 41, 59, 0.8).into()),
                    border: iced::border::rounded(10.0),
                    ..Default::default()
                })
                .width(Length::Fixed(card_w))
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(iced::alignment::Vertical::Center)
                .padding(8);
            row = row.push(card);
        }
        container(row)
            .width(Length::Fill)
            .height(Length::Fixed(r.h))
            .padding(pad)
            .align_x(Alignment::Center)
            .align_y(iced::alignment::Vertical::Center)
            .into()
    }

    fn push_dashboard_surface(&mut self) {
        let visible = self.shell.as_ref().map_or(false, |c| c.dashboard_visible);
        let faces = self.dashboard_faces();
        let snap = DashboardSnapshot {
            hosted: true,
            visible,
            panel_w: dashboard_rect().w as u32,
            panel_h: dashboard_rect().h as u32,
            panel_top: dashboard_rect().y as u32,
            faces,
            // The face builds its card rows on this event, after the lists.
            events: vec![ShellEvent::RebuildFaces],
        };
        let mut buf = Vec::new();
        snap.wire_encode(&mut buf);
        if let Some(conn) = self.shell.as_mut() {
            conn.send_projection_push(shell_face::DASHBOARD, buf);
        }
    }

    /// Build and push the desktop icon surface (attach, icon-list refresh and
    /// running-set changes all come through here).
    fn push_desktop_surface(&mut self) {
        let snap = self.desktop_surface_snapshot();
        let mut buf = Vec::new();
        snap.wire_encode(&mut buf);
        if let Some(conn) = self.shell.as_mut() {
            conn.send_projection_push(shell_face::DESKTOP_SURFACE, buf);
        }
    }

    /// Desktop face payload (DEBT-023 follow-up): icons are the storage list
    /// `shell.desktop.icons` minus `shell.desktop.hidden`, resolved against the
    /// registry, and the host assigns every icon a grid cell — the compiled
    /// `desktop.at` renders `__desktop_cells`, not `__desktop_icons`. Ported
    /// from the retired interpreted desktop host (`build_desktop_surface_snapshot`
    /// and `desktop_icon_cells`).
    fn desktop_surface_snapshot(&self) -> DesktopSurfaceSnapshot {
        // PLAN-118 (UX-02): Unified grid (`self.grid` / `desktop-layout.json`)
        // is the single source of truth for visible icons, positions, hidden
        // exclusions, and edit-mode state. Legacy `desktop-storage.json` is
        // only read once at boot migration, never during live rendering.
        let (icons, cells, cell_ids, cell_cs, cell_rs, hidden, grid_fp) =
            self.grid.build_surface_cells(&self.registry);
        let wallpaper = self.config.wallpaper_path.as_str();
        let base_running = self.running_csv();
        let running_csv = if self.grid.is_editing() {
            format!("{base_running}__editing__,")
        } else {
            base_running
        };
        let bg = if wallpaper.starts_with('#') {
            format!("bg-[{wallpaper}]")
        } else {
            String::new()
        };
        let dock_position = if self.variants.active_variant_id()
            == crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID
        {
            "split".to_string()
        } else {
            self.config.dock_position.clone()
        };
        let fp = format!("{running_csv}|{grid_fp}|{bg}|{dock_position}");
        DesktopSurfaceSnapshot {
            icons,
            cells,
            cell_ids,
            cell_cs,
            cell_rs,
            bg,
            label_dark: wallpaper_luma_dark(wallpaper).unwrap_or(self.config.dark_theme),
            hidden,
            running_csv,
            dock_position,
            events: Vec::new(),
            fp,
        }
    }

    fn pump_shell(&mut self) -> (bool, bool) {
        let mut bus_cmds = Vec::new();
        let mut any_frame = false;
        let previous_area = self.window_area();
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
                            if wid == BG_WID {
                                let split = self
                                    .popover_frame
                                    .take()
                                    .filter(|(id, first)| {
                                        *id == frame_id && *first < payload.ops.len()
                                    })
                                    .map(|(_, first)| first);
                                any_frame |= self.popover_start != split;
                                self.popover_start = split;
                            }
                            any_frame |= conn.surfaces.front(surf_id) != Some(&payload);
                            conn.surfaces.compose(surf_id, slot, payload);
                            let _ = conn.end.send(&ProtocolMsg::Frame(FrameMsg::FrameAck {
                                wid,
                                frame_id,
                                slot,
                            }));
                        }
                    }
                    ProtocolMsg::Control(ControlMsg::DesktopBus { wid, record }) => {
                        if wid == BG_WID && record == "desktop_context_done" {
                            self.context_pending = false;
                            any_frame = true;
                        } else if wid == BG_WID && record.starts_with("desktop_popover\t") {
                            self.popover_frame = record["desktop_popover\t".len()..]
                                .split_once('\t')
                                .and_then(|(id, first)| {
                                    Some((id.parse().ok()?, first.parse().ok()?))
                                });
                        } else {
                            bus_cmds.push((wid, parse_desktop_bus_cmd(&record)));
                        }
                    }
                    _ => {}
                }
            }
        }
        if self.window_area() != previous_area {
            self.fit_windows();
            self.push_desktop_surface();
            if conn_notes_visible(self) {
                self.push_notes_surface();
            }
        }
        let mut should_shutdown = false;
        any_frame |= !bus_cmds.is_empty();
        for (source, cmd) in bus_cmds {
            if source == SWITCHER_WID {
                if let DesktopBusCmd::FocusWid(slot) = cmd {
                    self.finish_switcher(Some(slot));
                } else if cmd == DesktopBusCmd::Switcher {
                    self.finish_switcher(None);
                }
                continue;
            }
            match cmd {
                DesktopBusCmd::WorkspaceAdd => self.add_workspace(),
                DesktopBusCmd::WorkspaceTemplate(tpl) => {
                    let t = match tpl.as_str() {
                        "work" => crate::ui::desktop_ux04::WorkspaceTemplate::Work,
                        "leisure" => crate::ui::desktop_ux04::WorkspaceTemplate::Leisure,
                        _ => crate::ui::desktop_ux04::WorkspaceTemplate::Blank,
                    };
                    self.create_workspace_template(t, None);
                }
                DesktopBusCmd::WorkspaceRename(id, name) => self.rename_workspace(id, &name),
                DesktopBusCmd::WorkspaceIcon(id, icon) => self.set_workspace_icon(id, &icon),
                DesktopBusCmd::WorkspaceReorder(id, idx) => self.reorder_workspace(id, idx),
                DesktopBusCmd::WorkspaceDuplicate(id) => self.duplicate_workspace(id),
                DesktopBusCmd::WorkspaceDelete(id) => {
                    let _ = self.request_delete_workspace(id);
                }
                DesktopBusCmd::WorkspaceDeleteConfirm => {
                    let _ = self.confirm_delete_workspace();
                }
                DesktopBusCmd::WorkspaceDeleteCancel => {
                    let _ = self.cancel_delete_workspace();
                }
                DesktopBusCmd::WorkspaceSkipOnboarding => {
                    self.ws.ux04_workspaces.skip_onboarding();
                    self.sync_shell_projection(false);
                }
                DesktopBusCmd::WorkspaceDnd(id, pref) => {
                    if self.ws.ux04_workspaces.set_dnd_pref(id, &pref) {
                        let parsed =
                            crate::ui::desktop_notifications::WorkspaceDndPref::parse_str(&pref);
                        self.notifications.set_workspace_dnd(id, parsed);
                    }
                }
                DesktopBusCmd::ActivateNew(id) => {
                    let multi = self.launcher_search.can_open_new_instance(&id);
                    let (status, detail) = self.launch_or_activate_mode(&id, multi, false);
                    self.launcher_receipt(&id, status, &detail, None);
                }
                DesktopBusCmd::ActivateMove(id) => {
                    let (status, detail) = self.launch_or_activate_mode(&id, false, true);
                    self.launcher_receipt(&id, status, &detail, None);
                }
                DesktopBusCmd::WinPinAll(slot, on) => self.pin_slot_all_workspaces(slot, on),
                DesktopBusCmd::WinSnap(slot, zone) => self.snap_slot(slot, &zone),
                DesktopBusCmd::WinSetMeta(slot, key, val) => {
                    if let Some(item) = self
                        .spawned
                        .iter_mut()
                        .find(|s| s.record.slot == Some(slot) && s.available())
                    {
                        match key.as_str() {
                            "doc" => item.doc_title = Some(val),
                            "unsaved" => item.unsaved = val == "1" || val == "true",
                            "private" => item.private = val == "1" || val == "true",
                            "modal" => item.trusted_modal_open = val == "1" || val == "true",
                            _ => {}
                        }
                        self.sync_shell_projection(false);
                    }
                }
                DesktopBusCmd::SwipeGesture(phase, dx, vel) => {
                    self.handle_swipe_gesture(&phase, dx as f32, vel as f32);
                }
                DesktopBusCmd::LauncherSearch(q) => {
                    let hits: Vec<String> = self
                        .launcher_search
                        .search(&q)
                        .into_iter()
                        .map(|e| e.id.clone())
                        .collect();
                    if self.trace_ux {
                        eprintln!(
                            "[ux-motion] {}",
                            serde_json::json!({
                                "action": "launcher_search",
                                "query": self.launcher_search.last_query,
                                "hits": hits,
                            })
                        );
                    }
                }
                DesktopBusCmd::SessionSave => self.capture_live_session_windows(),
                DesktopBusCmd::SessionRestore(id) => {
                    let _ = self.restore_session_item(&id);
                }
                DesktopBusCmd::MotionReduced(on) => {
                    self.ws.transition.reduced_motion = on;
                    self.widgets_host
                        .set_privacy_flag("reduced", on, self.ws.current, self.trace_ux);
                    self.notifications
                        .set_privacy_flag("reduced", on, self.ws.current);
                }
                DesktopBusCmd::Workspace(id) => self.select_workspace(id, false),
                DesktopBusCmd::MoveTo(slot, id) => self.move_slot(slot, id),
                DesktopBusCmd::ShowDesktop(show) => self.select_workspace(self.ws.current, show),
                DesktopBusCmd::Chrome(open) => self.ws.chrome_open = open,
                DesktopBusCmd::Switcher => self.summon_switcher(),
                DesktopBusCmd::NotesClose => {
                    self.close_notes_panel("bus_notes_close");
                }
                DesktopBusCmd::NotesDismiss(id) => {
                    let now_s = chrono::Utc::now().timestamp().max(0) as u64;
                    if self.notifications.dismiss_item(id, now_s) {
                        self.push_notes_surface();
                        if let Some(conn) = self.shell.as_mut() {
                            conn.last_proj_fp = None;
                        }
                        self.emit_notify_trace("dismiss", Some(id), None);
                    }
                }
                DesktopBusCmd::NotesClear => {
                    let now_s = chrono::Utc::now().timestamp().max(0) as u64;
                    let removed = self.notifications.clear_filtered_snapshot(now_s);
                    self.push_notes_surface();
                    if let Some(conn) = self.shell.as_mut() {
                        conn.last_proj_fp = None;
                    }
                    self.emit_notify_trace(
                        "clear",
                        None,
                        Some(&format!("removed={}", removed.len())),
                    );
                }
                DesktopBusCmd::NotesUndo => {
                    let now_s = chrono::Utc::now().timestamp().max(0) as u64;
                    let restored = self.notifications.undo_clear(now_s);
                    self.push_notes_surface();
                    if let Some(conn) = self.shell.as_mut() {
                        conn.last_proj_fp = None;
                    }
                    self.emit_notify_trace("undo", None, Some(&format!("restored={restored}")));
                }
                DesktopBusCmd::NotesMarkRead(id) => {
                    if self.notifications.mark_read(id) {
                        self.push_notes_surface();
                        if let Some(conn) = self.shell.as_mut() {
                            conn.last_proj_fp = None;
                        }
                        self.emit_notify_trace("mark_read", Some(id), None);
                    }
                }
                DesktopBusCmd::NotesMarkAllRead => {
                    let marked = self.notifications.mark_all_read();
                    self.push_notes_surface();
                    if let Some(conn) = self.shell.as_mut() {
                        conn.last_proj_fp = None;
                    }
                    self.emit_notify_trace("mark_all_read", None, Some(&format!("marked={marked}")));
                }
                DesktopBusCmd::NotesOpen(id) => {
                    self.open_notification_item(id);
                }
                DesktopBusCmd::NotesFilter(mode) => {
                    match mode.as_str() {
                        "all" => {
                            self.notifications.filter = Default::default();
                        }
                        "unread" => {
                            self.notifications.filter.unread_only = true;
                        }
                        _ if mode.starts_with("source:") => {
                            let s = mode["source:".len()..].trim().to_string();
                            self.notifications.filter.source = if s.is_empty() { None } else { Some(s) };
                        }
                        _ if mode.starts_with("ws:") => {
                            self.notifications.filter.workspace_id =
                                mode["ws:".len()..].trim().parse::<usize>().ok();
                        }
                        _ => {}
                    }
                    self.push_notes_surface();
                    self.emit_notify_trace("filter", None, Some(&mode));
                }
                DesktopBusCmd::NotesEnabled(on) => {
                    self.notifications.set_notes_enabled(on);
                    self.push_notes_surface();
                    self.emit_notify_trace("notes_enabled", None, Some(if on { "1" } else { "0" }));
                }
                DesktopBusCmd::NotesPrivacy(flag, on) => {
                    self.sync_privacy_flag_across_surfaces(&flag, on);
                    self.emit_notify_trace("privacy", None, Some(&format!("{flag}={on}")));
                }
                DesktopBusCmd::NotesAction(id, act) => {
                    let _ = self.dispatch_notification_action(id, &act, false, false);
                }
                DesktopBusCmd::AcsTaskJson(payload) => {
                    if let Ok(ev) = serde_json::from_str::<
                        crate::ui::desktop_notifications::AcsTaskEvent,
                    >(&payload)
                    {
                        let _ = self.ingest_acs_task_update(ev);
                    }
                }
                DesktopBusCmd::AcsGrantJson(payload) => {
                    if let Ok(grant) = serde_json::from_str::<
                        crate::ui::desktop_notifications::AcsActionGrant,
                    >(&payload)
                    {
                        self.set_acs_grant(grant);
                    }
                }
                DesktopBusCmd::ReminderJson(payload) => {
                    if let Ok(receipt) = serde_json::from_str::<
                        crate::ui::desktop_notifications::ReminderTriggerReceipt,
                    >(&payload)
                    {
                        let _ = self.consume_external_reminder(receipt);
                    }
                }
                DesktopBusCmd::Activate(id) => {
                    if source == BG_WID && self.grid.is_editing() {
                        self.grid.record_suppressed_business_click(
                            &id,
                            self.ws.current,
                            &self.config.wallpaper_path,
                            self.trace_ux,
                        );
                        self.push_desktop_surface();
                    } else {
                        let (status, detail) = self.launch_or_activate(&id);
                        self.launcher_receipt(&id, status, &detail, None);
                    }
                }
                DesktopBusCmd::FocusWid(wid) => {
                    if source == CHROME_WID {
                        self.focus_or_toggle_taskbar_slot(wid);
                    } else {
                        self.raise_slot(wid);
                    }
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
                DesktopBusCmd::DashboardClose => {
                    self.widgets_host.visible_on_desktop = false;
                    self.set_dashboard_visible(false);
                }
                DesktopBusCmd::DashboardToggle => {
                    self.widgets_host.visible_on_desktop = !self.widgets_host.visible_on_desktop;
                    self.set_dashboard_visible(false);
                }
                DesktopBusCmd::RefreshDesktopIcons => {
                    self.push_desktop_surface();
                }
                DesktopBusCmd::NotesToggle => {
                    let t0 = std::time::Instant::now();
                    let currently_open = conn_notes_visible(self);
                    if currently_open {
                        self.close_notes_panel("bell_toggle");
                    } else {
                        self.pre_notes_focus = self.focus_slot();
                        if let Some(conn) = self.shell.as_mut() {
                            conn.notes_visible = true;
                            conn.last_proj_fp = None;
                        }
                        self.push_notes_surface();
                        self.emit_notify_trace_timed("open", None, Some("bell_toggle"), t0);
                    }
                }
                DesktopBusCmd::SummonLauncher => {
                    self.launch_named(&["launcher", "028-launcher"], "launcher");
                }
                DesktopBusCmd::LayoutToggle(kind) => {
                    self.apply_workspace_layout(&kind);
                    if let Some(conn) = self.shell.as_mut() {
                        conn.last_proj_fp = None;
                    }
                }
                DesktopBusCmd::OpenSettings => {
                    self.launch_named(&["os-config", "auto-os-config-front"], "settings");
                }
                DesktopBusCmd::Shutdown => {
                    should_shutdown = true;
                }
                DesktopBusCmd::WallpaperPick if source == BG_WID => self.open_picker(),
                DesktopBusCmd::DesktopEditToggle => {
                    self.grid
                        .toggle_edit(self.ws.current, &self.config.wallpaper_path, self.trace_ux);
                    self.push_desktop_surface();
                }
                DesktopBusCmd::DesktopEditCommit => {
                    self.grid
                        .commit_edit(self.ws.current, &self.config.wallpaper_path, self.trace_ux);
                    self.push_desktop_surface();
                }
                DesktopBusCmd::DesktopEditCancel => {
                    self.grid
                        .cancel_edit(self.ws.current, &self.config.wallpaper_path, self.trace_ux);
                    self.push_desktop_surface();
                }
                DesktopBusCmd::DesktopEditUndo => {
                    self.grid
                        .undo(self.ws.current, &self.config.wallpaper_path, self.trace_ux);
                    self.push_desktop_surface();
                }
                DesktopBusCmd::DesktopEditRedo => {
                    self.grid
                        .redo(self.ws.current, &self.config.wallpaper_path, self.trace_ux);
                    self.push_desktop_surface();
                }
                DesktopBusCmd::DesktopIconDragStart(id) if source == BG_WID => {
                    self.grid.begin_drag(id, self.cursor.0, self.cursor.1);
                }
                DesktopBusCmd::DesktopIconDropAt(id) if source == BG_WID => {
                    if self.grid.drop_at(
                        &id,
                        self.cursor.0,
                        self.cursor.1,
                        self.ws.current,
                        &self.config.wallpaper_path,
                        self.trace_ux,
                    ) {
                        self.push_desktop_surface();
                    }
                }
                DesktopBusCmd::DesktopIconRemove(id) if source == BG_WID => {
                    self.grid.remove_shortcut_reference(
                        &id,
                        self.ws.current,
                        &self.config.wallpaper_path,
                        self.trace_ux,
                    );
                    self.push_desktop_surface();
                }
                DesktopBusCmd::DesktopIconsReset if source == BG_WID => {
                    self.grid.reset_hidden_shortcuts(
                        &self.registry,
                        self.ws.current,
                        &self.config.wallpaper_path,
                        self.trace_ux,
                    );
                    self.push_desktop_surface();
                }
                DesktopBusCmd::IslandToggle => {
                    let focus = self.focus_slot();
                    if let Some(slot) =
                        self.widgets_host
                            .toggle_island(focus, self.ws.current, self.trace_ux)
                    {
                        self.raise_slot(slot);
                    }
                }
                DesktopBusCmd::IslandAction(act) => {
                    self.widgets_host
                        .dispatch_island_action(&act, self.ws.current, self.trace_ux);
                }
                DesktopBusCmd::IslandPrivacy(flag, on) => {
                    self.sync_privacy_flag_across_surfaces(&flag, on);
                }
                DesktopBusCmd::WidgetUnmount(id) => {
                    self.widgets_host
                        .unmount_widget(&id, self.ws.current, self.trace_ux);
                }
                DesktopBusCmd::WidgetDisconnect(id, disc) => {
                    self.widgets_host
                        .set_disconnected(&id, disc, self.ws.current, self.trace_ux);
                }
                DesktopBusCmd::TrayToggle => {
                    if self.tray.panel_open {
                        self.close_tray_panels("tray_toggle");
                    } else {
                        if !self.tray.clock_popover_open {
                            self.pre_tray_focus = self.focus_slot();
                        }
                        if conn_notes_visible(self) {
                            self.close_notes_panel("tray_open");
                        }
                        self.tray.clock_popover_open = false;
                        self.tray.panel_open = true;
                        self.tray.bump();
                        if let Some(conn) = self.shell.as_mut() {
                            conn.last_proj_fp = None;
                        }
                        self.emit_tray_trace("open", Some("tray_toggle"));
                    }
                }
                DesktopBusCmd::TrayInputCycle => {
                    self.handle_tray_input_cycle();
                }
                DesktopBusCmd::TrayClockToggle => {
                    if self.tray.clock_popover_open {
                        self.close_tray_panels("clock_toggle");
                    } else {
                        if !self.tray.panel_open {
                            self.pre_tray_focus = self.focus_slot();
                        }
                        if conn_notes_visible(self) {
                            self.close_notes_panel("clock_open");
                        }
                        self.tray.panel_open = false;
                        self.tray.clock_popover_open = true;
                        self.tray.bump();
                        if let Some(conn) = self.shell.as_mut() {
                            conn.last_proj_fp = None;
                        }
                        self.emit_tray_trace("clock_open", Some("clock_toggle"));
                    }
                }
                DesktopBusCmd::TrayClose => {
                    self.close_tray_panels("tray_close");
                }
                DesktopBusCmd::VariantTrial(id) => {
                    self.start_builtin_variant_trial(&id);
                }
                DesktopBusCmd::VariantConfirm => {
                    if self.variants.confirm_trial().is_ok() {
                        self.sync_variant_layout();
                        if let Some(conn) = self.shell.as_mut() {
                            conn.last_proj_fp = None;
                        }
                        self.emit_variant_trace(
                            "trial_confirm",
                            Some(self.variants.active_variant_id()),
                        );
                    }
                }
                DesktopBusCmd::VariantRevert => {
                    self.variants.revert_trial("bus_revert");
                    self.sync_variant_layout();
                    if let Some(conn) = self.shell.as_mut() {
                        conn.last_proj_fp = None;
                    }
                    self.emit_variant_trace(
                        "trial_revert",
                        Some(self.variants.active_variant_id()),
                    );
                }
                DesktopBusCmd::VariantSafeMode => {
                    self.enter_variant_safe_mode("bus_safe_mode");
                }
                DesktopBusCmd::SetDockPosition(pos) => {
                    self.set_dock_position(&pos);
                }
                DesktopBusCmd::WallpaperPick
                | DesktopBusCmd::DesktopIconDragStart(_)
                | DesktopBusCmd::DesktopIconDropAt(_)
                | DesktopBusCmd::DesktopIconRemove(_)
                | DesktopBusCmd::DesktopIconsReset
                | DesktopBusCmd::Other => {}
            }
        }
        (should_shutdown, any_frame)
    }

    fn running_csv(&self) -> String {
        let mut ids: Vec<&str> = self
            .spawned
            .iter()
            .filter(|s| s.available())
            .map(|s| s.record.app.as_str())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            String::new()
        } else {
            format!(",{},", ids.join(","))
        }
    }

    fn project_window(&self, item: &SpawnedApp) -> ShellWin {
        let record = &item.record;
        let base_title = item.doc_title.as_deref().unwrap_or(&record.title);
        let title = if item.unsaved {
            format!("● {base_title}")
        } else {
            base_title.to_string()
        };
        ShellWin {
            wid: record.slot.expect("live slot").to_string(),
            title,
            focused: record.slot == self.focus_slot(),
            workspace: Some(item.workspace),
            native: false,
            app: record.app.clone(),
            icon: self
                .registry
                .iter()
                .find(|e| e.id == record.app)
                .map(|e| e.icon.clone())
                .unwrap_or_else(|| "app-window".into()),
            pager: true,
            pinned: self.dock_pinned.contains(&record.app),
            dup_app: false,
        }
    }

    /// F-02: Per-workspace MRU includes minimized & `all_workspaces` windows so
    /// Ctrl+Tab switcher can restore minimized windows (AC-02).
    fn window_mru(&self) -> Vec<ShellWin> {
        self.spawned
            .iter()
            .rev()
            .filter(|s| s.available() && (s.workspace == self.ws.current || s.all_workspaces))
            .map(|s| self.project_window(s))
            .collect()
    }

    /// F-01: Persist approved live windows (excluding private windows) into `desktop-workspaces.json`.
    pub(super) fn capture_live_session_windows(&mut self) {
        let focus = self.focus_slot();
        let metas: Vec<crate::ui::desktop_ux04::WindowMeta> = self
            .spawned
            .iter()
            .filter(|s| s.available())
            .filter_map(|s| {
                let slot = s.record.slot?;
                let w = s.window.as_ref()?;
                let r = crate::ui::desktop_ux04::RectF::new(
                    w.rect.x,
                    w.rect.y,
                    w.rect.width,
                    w.rect.height,
                );
                Some(crate::ui::desktop_ux04::WindowMeta {
                    slot,
                    generation: u64::from(s.record.generation),
                    app_id: s.record.app.clone(),
                    doc_title: s.doc_title.clone().unwrap_or_else(|| s.record.title.clone()),
                    icon: "app-window".into(),
                    workspace_id: s.workspace,
                    rect: r,
                    floating_rect: w.floating_rect.map(|f| {
                        crate::ui::desktop_ux04::RectF::new(f.x, f.y, f.width, f.height)
                    }),
                    tile_state: crate::ui::desktop_ux04::TileState::Floating,
                    minimized: w.minimized,
                    focused: Some(slot) == focus,
                    unsaved: s.unsaved,
                    all_workspaces: s.all_workspaces,
                    private: s.private,
                    has_thumbnail: !s.private,
                    single_instance: !self.launcher_search.can_open_new_instance(&s.record.app),
                    trusted_modal_open: s.trusted_modal_open,
                    alive: true,
                })
            })
            .collect();
        self.ws
            .ux04_workspaces
            .capture_session_windows(&metas, self.ws.current);
    }

    pub(super) fn restore_session_item(
        &mut self,
        restore_id: &str,
    ) -> crate::ui::desktop_ux04::RestoreItemStatus {
        let Some(item) = self
            .ws
            .ux04_workspaces
            .doc
            .approved_windows
            .iter()
            .find(|w| w.restore_id == restore_id)
            .cloned()
        else {
            return crate::ui::desktop_ux04::RestoreItemStatus::RejectedPrivate;
        };
        let (status, detail) = self.launch_or_activate(&item.app_id);
        self.ws.ux04_workspaces.restore_item(restore_id, |_| {
            if status == "ok" || status == "focus" {
                let slot = self
                    .spawned
                    .iter()
                    .rev()
                    .find(|s| s.record.app == item.app_id && s.available())
                    .and_then(|s| s.record.slot)
                    .unwrap_or(0);
                Ok(slot)
            } else {
                Err(detail.clone())
            }
        })
    }

    fn sync_shell_projection(&mut self, force: bool) {
        self.reconcile_focus();
        let running_csv = self.running_csv();
        let running_set: BTreeSet<&str> = self
            .spawned
            .iter()
            .filter(|s| s.available())
            .map(|s| s.record.app.as_str())
            .collect();
        let focus = self.focus_slot();
        let focused_app = self
            .spawned
            .iter()
            .find(|s| s.record.slot == focus)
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
            .iter()
            .filter(|s| s.available())
            .map(|s| self.project_window(s))
            .collect();
        let mru = self.window_mru();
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
        // Include the filtered stack order, not just the number of children.
        let identities = self
            .spawned
            .iter()
            .map(|s| {
                (
                    s.record.slot,
                    s.record.generation,
                    s.workspace,
                    s.available(),
                    s.window.as_ref().is_some_and(|w| w.minimized),
                )
            })
            .collect::<Vec<_>>();
        let fp = format!(
            "{:?}|{}|{}|{}|{}|{:?}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{:?}|{}|{}|{}|{}|{}|{}|{}",
            identities,
            self.ws.current,
            self.ws.count,
            self.ws.ux04_workspaces.doc.revision,
            self.ws.ux04_workspaces.pending_delete.is_some(),
            focus,
            self.ws.show_desktop,
            self.ws.switcher.is_some(),
            self.ws.chrome_open,
            running_csv,
            dock_pinned_csv,
            self.layout,
            conn_dashboard_visible(self),
            conn_notes_visible(self),
            self.notifications.revision(),
            self.notifications.unread_count(),
            (self.context_pending, self.popover_start.is_some()),
            self.picker.is_some(),
            self.ws.active,
            self.tray.revision,
            self.tray.panel_open || self.tray.clock_popover_open,
            self.variants.revision,
            self.variants.trial_remaining_secs(),
            self.config.dock_position
        );
        let workspaces = self.ws.entries();
        if self.trace_ux
            && (force
                || self
                    .shell
                    .as_ref()
                    .is_some_and(|c| c.last_proj_fp.as_ref() != Some(&fp)))
        {
            let windows = by_launch.iter().filter_map(|s| {
                let w = s.window.as_ref()?;
                Some(serde_json::json!({"slot": s.record.slot, "gen": s.record.generation,
                  "pid":s.record.pid,"app":s.record.app,"ws":s.workspace,"available":s.available(),"visible":s.visible(&self.ws),
                  "min":w.minimized,"focused":s.record.slot==focus,"ready":s.record.rq_surface.is_some(),
                  "rect":[w.rect.x,w.rect.y,w.rect.width,w.rect.height]}))
            }).collect::<Vec<_>>();
            eprintln!(
                "[ux-state] {}",
                serde_json::json!({"ws":self.ws.current, "count": self.ws.count,
                "desktop":self.ws.show_desktop,"active":self.ws.active,"panel":self.has_panel(),"focus":focus,
                "menu":self.popover_start.is_some(),"picker":self.picker.is_some(),
                "switcher":self.ws.switcher.is_some(),"layout":self.layout,"windows":windows,
                "mru":mru.iter().map(|w| &w.wid).collect::<Vec<_>>(),
                "bar":wins.iter().map(|w| &w.wid).collect::<Vec<_>>() })
            );
        }

        // The bar clock shows local time; it is re-pushed when the minute changes.
        let now = chrono::Local::now();
        let (time, date) = (
            now.format("%H:%M").to_string(),
            now.format("%m/%d").to_string(),
        );
        let min_bucket = (now.timestamp().max(0) / 60) as u64;

        let now_epoch_s = now.timestamp().max(0) as u64;
        let shell_notes = self.notifications.shell_notes(now_epoch_s);
        let notes_unread = self.notifications.unread_count();
        let notes_badge = self.notifications.badge_text();

        let Some(conn) = self.shell.as_mut() else {
            return;
        };
        // The desktop face carries `__wm_running` too (launching badge), so a
        // changed running set re-pushes it with the shell projection.
        let mut repush_desktop = force;
        if force || conn.last_proj_fp.as_deref() != Some(&fp) {
            conn.last_proj_fp = Some(fp.clone());
            let proj = ShellProjection {
                wins,
                workspaces,
                mru,
                notes: shell_notes,
                meta: format!(
                    "{}\t{}",
                    if self.layout.is_empty() {
                        "free"
                    } else {
                        &self.layout
                    },
                    focus.map(|slot| slot.to_string()).unwrap_or_default()
                ),
                running_csv,
                focused_app,
                notes_unread,
                notes_badge,
                notes_visible: conn.notes_visible,
                dock_pinned_csv,
                dock_pinned: dock_pins,
                settings_open: false,
                showdesk: self.ws.show_desktop,
                dashboard_visible: conn.dashboard_visible,
                layout: if self.layout.is_empty() {
                    "free".to_string()
                } else {
                    self.layout.clone()
                },
                tray_input_label: self.tray.ime.scheme.short_label().to_string(),
                tray_status_summary: self.tray.tray_status_summary(),
                tray_privacy_active: !self.tray.privacy_consumers.is_empty(),
                tray_open: self.tray.panel_open,
                tray_has_battery: self.tray.has_battery,
                variant_id: self.variants.active_variant_id().to_string(),
                variant_trial_secs: self.variants.trial_remaining_secs(),
                variant_safe_mode: self.variants.state.safe_mode,
                dock_position: self.config.dock_position.clone(),
                fp,
            };
            let mut buf = Vec::new();
            proj.wire_encode(&mut buf);
            conn.send_projection_push(shell_face::SHELL, buf);
            repush_desktop = true;
        }
        if conn.last_clock_min != Some(min_bucket) {
            conn.last_clock_min = Some(min_bucket);
            conn.push_clock(&time, &date);
        }
        if repush_desktop {
            self.push_desktop_surface();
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
        self.launch_or_activate_mode(id, false, false)
    }

    fn launch_or_activate_mode(
        &mut self,
        id: &str,
        force_new: bool,
        move_here: bool,
    ) -> (&'static str, String) {
        eprintln!("[session] launch_app(ace) {id}");
        if !force_new {
            if let Some(existing) = self
                .spawned
                .iter_mut()
                .find(|s| s.record.app == id && s.available())
            {
                existing.record.activations += 1;
                let slot = existing.record.slot;
                let orig_ws = existing.workspace;
                if let Some(slot) = slot {
                    if move_here && orig_ws != self.ws.current {
                        self.move_slot(slot, self.ws.current);
                    }
                    // One focus transaction, even on a different workspace.
                    if self.trace_ux && self.ws.show_desktop {
                        eprintln!(
                            "[ux-activation] {}",
                            serde_json::json!({
                                "slot": slot, "ws": if move_here { self.ws.current } else { orig_ws }
                            })
                        );
                    }
                    self.raise_slot(slot);
                }
                self.publish_ledger();
                return ("focus", format!("window slot {}", slot.unwrap_or(0)));
            }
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
            let area = self.window_area();
            let mut window = VirtualWindow::new(self.next_slot + 1, self.viewport, area, id);
            if let Some(front) = self
                .spawned
                .iter()
                .rev()
                .find(|s| s.visible(&self.ws))
                .and_then(|s| s.window.as_ref())
            {
                window.place_beside(front, area);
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
        self.ws.show_desktop = false;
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
        self.spawned.push(SpawnedApp {
            workspace: self.ws.current,
            all_workspaces: false,
            doc_title: None,
            unsaved: false,
            private: false,
            trusted_modal_open: false,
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
        self.reconcile_focus();
        self.publish_ledger();
        ("ok", format!("pid {pid}"))
    }

    /// LAUNCHER-005 / PLAN-006: report how a launch intent from the launcher
    /// ended, so the launcher records history only for `ok` and `focus`.
    fn launcher_receipt(&self, id: &str, status: &str, detail: &str, seq: Option<u64>) {
        if let Some(surface) = self
            .spawned
            .iter()
            .find(|s| s.available() && s.record.app == surface_io::LAUNCHER_ID)
            .and_then(|s| s.surface.as_ref())
        {
            surface.receipt(id, status, detail, seq);
        }
    }

    fn poll_ace_children(&mut self) -> bool {
        self.reaping_children
            .retain_mut(|c| !matches!(c.try_wait(), Ok(Some(_))));
        let mut changed = false;
        let mut launches = Vec::new();
        let mut app_bus_records: Vec<(crate::ui::desktop_notifications::AppSenderIdentity, String)> =
            Vec::new();
        let mut still_running = Vec::with_capacity(self.spawned.len());
        #[cfg(windows)]
        let mut idx = 0usize;
        let old_focus = self.focus_slot();
        let area = self.window_area();
        for mut item in self.spawned.drain(..) {
            let proc_exited = matches!(item.child.try_wait(), Ok(Some(_)));
            let hwnd_gone = item
                .record
                .hwnd
                .is_some_and(|h| !native_dock::win32::is_alive(NativeHwnd(h)));
            if !proc_exited {
                if let Some(window) = item.window.as_mut() {
                    if window.poll(&mut item.record, &mut item.child) {
                        window.fit_with_scale(area, self.scale);
                        window.send_scale(self.scale);
                        if let Some(c) = &mut window.client {
                            c.forward_focus(item.record.slot == old_focus);
                        }
                        changed = true;
                    }
                    if !window.pending_bus.is_empty() {
                        let sender = crate::ui::desktop_notifications::AppSenderIdentity {
                            app_id: item.record.app.clone(),
                            slot: item.record.slot.unwrap_or(0),
                            generation: u64::from(item.record.generation),
                            workspace_id: item.workspace,
                            trusted_surface: false,
                        };
                        for rec in window.pending_bus.drain(..) {
                            app_bus_records.push((sender.clone(), rec));
                        }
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
                    let h = (area.height * 0.72).max(280.0) as i32;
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
                if let Some(req) = surface.poll(&self.registry) {
                    launches.push(req);
                }
            }
            still_running.push(item);
        }

        self.spawned = still_running;
        if !app_bus_records.is_empty() {
            let now_s = chrono::Utc::now().timestamp().max(0) as u64;
            let mut notes_changed = false;
            for (sender, record) in app_bus_records {
                match self
                    .notifications
                    .ingest_app_bus(&sender, &record, self.ws.current, now_s)
                {
                    Ok(Some(nid)) => {
                        notes_changed = true;
                        self.emit_notify_trace("app_notify", Some(nid), Some(&sender.app_id));
                    }
                    Ok(None) => {}
                    Err(reason) => {
                        self.emit_notify_trace("app_notify_rejected", None, Some(&reason));
                    }
                }
            }
            if notes_changed {
                if conn_notes_visible(self) {
                    self.push_notes_surface();
                }
                if let Some(conn) = self.shell.as_mut() {
                    conn.last_proj_fp = None;
                }
                changed = true;
            }
        }
        if changed && self.ws.switcher.is_some() {
            self.finish_switcher(None);
        }
        self.reconcile_focus();
        for (id, seq) in launches {
            let (status, detail) = self.launch_or_activate(&id);
            self.launcher_receipt(&id, status, &detail, seq);
            changed = true;
        }
        if changed {
            self.publish_ledger();
        }
        changed
    }
}

/// Desktop id list from storage (`"a,b,c"`; blank segments dropped, missing
/// key = empty list).
fn load_desktop_id_list(key: &str) -> Vec<String> {
    auto_host_runtime::host_runtime::storage::storage_host_read(key)
        .map(|raw| {
            raw.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// `shell.desktop.positions` csv, `"id=c:r,id=c:r"` (append-written by the
/// shell, so a later segment for the same id wins).
fn parse_positions_csv(raw: &str) -> Vec<(String, (usize, usize))> {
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
            out.retain(|(existing, _)| existing != id.trim());
            out.push((id.trim().to_string(), (c, r)));
        }
    }
    out
}

fn conn_dashboard_visible(state: &DesktopHostState) -> bool {
    state.shell.as_ref().map_or(false, |c| c.dashboard_visible)
}

fn conn_notes_visible(state: &DesktopHostState) -> bool {
    state.shell.as_ref().map_or(false, |c| c.notes_visible)
}

/// A shell face's draw list without its background fill (the wallpaper or the
/// layers beneath show through).
fn shell_layer(list: &DrawList, drop_clear: bool) -> DrawList {
    let mut list = list.clone();
    if drop_clear {
        list.clear = None;
    }
    list
}

/// Wallpaper shown under the desktop icons: the configured path when it is an
/// image file, else the per-theme default of the stella-os wallpaper directory
/// (dark `purple.png`, light `songyu.png`), else the AutoOS basalt-tide
/// asset. A configured colour (`#hex`) or nothing at all means no image.
fn resolve_wallpaper(cfg: &DesktopConfig, manifest_root: &Path) -> Option<String> {
    let configured = cfg.wallpaper_path.trim();
    if !configured.is_empty()
        && !configured.starts_with('#')
        && !configured.starts_with("builtin:")
        && Path::new(configured).is_file()
    {
        return Some(configured.to_string());
    }
    let dir = if cfg.wallpapers_dir.trim().is_empty() {
        Path::new(r"D:\Down\stella-os\wallpapers")
    } else {
        Path::new(cfg.wallpapers_dir.trim())
    };
    let theme_default = dir.join(if cfg.dark_theme {
        "purple.png"
    } else {
        "songyu.png"
    });
    std::iter::once(theme_default)
        .chain(std::iter::once(
            manifest_root
                .join("assets")
                .join("aunix")
                .join("basalt-tide-wallpaper-v1.png"),
        ))
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().to_string())
}

/// Whether the app behind a registry entry declares a mini (widget) view.
/// The entry is the app source (`<app>/src/front/app.at`) or, for a package
/// manifest, the source beside it (`src/front/app.at`, else any `.at` under
/// `src/` up to three levels deep).
fn app_declares_mini(entry: &Path) -> bool {
    let has_mini = |path: &Path| {
        std::fs::read_to_string(path)
            .map(|src| src.contains("view mini"))
            .unwrap_or(false)
    };
    if has_mini(entry) {
        return true;
    }
    let Some(src_root) = entry.parent().map(|p| p.join("src")) else {
        return false;
    };
    let front = src_root.join("front").join("app.at");
    if front.is_file() {
        return has_mini(&front);
    }
    fn scan(dir: &Path, depth: u32, has_mini: &dyn Fn(&Path) -> bool) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth > 0 && scan(&path, depth - 1, has_mini) {
                    return true;
                }
            } else if path.extension().is_some_and(|e| e == "at") && has_mini(&path) {
                return true;
            }
        }
        false
    }
    scan(&src_root, 3, &has_mini)
}

/// Positions for a wallpaper layout key, falling back to the default sheet.
fn load_desktop_positions_for(key: Option<&str>) -> Vec<(String, (usize, usize))> {
    let read = |k: &str| auto_host_runtime::host_runtime::storage::storage_host_read(k);
    parse_positions_csv(
        &key.and_then(read)
            .or_else(|| read("shell.desktop.positions"))
            .unwrap_or_default(),
    )
}

/// Layout key for an image wallpaper (normalised path, FNV-1a 64). Solid
/// colours and built-ins have no layout context and use the default sheet.
fn wallpaper_layout_key_for(wallpaper: &str) -> Option<String> {
    if wallpaper.is_empty() || wallpaper.starts_with('#') || wallpaper.starts_with("builtin:") {
        return None;
    }
    let norm: String = wallpaper
        .trim()
        .chars()
        .map(|c| {
            if c == '\\' {
                '/'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in norm.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    Some(format!("shell.desktop.positions.wp/{hash:016x}"))
}

/// Rec.601 luma of a `#rrggbb` wallpaper (dark below 128; u32 intermediates,
/// bright channels overflow u16); `None` otherwise.
fn wallpaper_luma_dark(wallpaper: &str) -> Option<bool> {
    let hex = wallpaper.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let (r, g, b) = (
        u8::from_str_radix(&hex[0..2], 16).ok()?,
        u8::from_str_radix(&hex[2..4], 16).ok()?,
        u8::from_str_radix(&hex[4..6], 16).ok()?,
    );
    let luma = (r as u32 * 299 + g as u32 * 587 + b as u32 * 114) / 1000;
    Some(luma < 128)
}

/// Grid assignment for the desktop icons (8 columns). Positioned icons keep
/// their `(c, r)`; the rest fill the first free slot column by column; the
/// result is emitted row by row with spacers for empty slots. Returns the
/// cells plus the parallel id / column / row lists the shell reads by index.
fn desktop_icon_cells(
    order: &[String],
    hidden: &[String],
    registry: &[AppRegistryEntry],
    positions: &[(String, (usize, usize))],
    rows: usize,
) -> (Vec<DesktopCellEntry>, Vec<String>, Vec<String>, Vec<String>) {
    const COLS: usize = 8;
    let visible: Vec<&String> = order.iter().filter(|id| !hidden.contains(id)).collect();
    let mut placed: Vec<(usize, usize, &String)> = Vec::new();
    let mut free: Vec<&String> = Vec::new();
    for id in &visible {
        match positions.iter().rev().find(|(pid, _)| pid == *id) {
            Some((_, (c, r))) => placed.push((*c, *r, id)),
            None => free.push(id),
        }
    }
    let rows = rows.max((visible.len() + COLS - 1) / COLS).max(1);
    let mut taken: BTreeSet<usize> = placed.iter().map(|&(c, r, _)| r * COLS + c).collect();
    for id in &free {
        let mut k = 0usize;
        loop {
            let (c, r) = (k / rows, k % rows);
            let linear = r * COLS + c;
            if !taken.contains(&linear) {
                taken.insert(linear);
                placed.push((c, r, id));
                break;
            }
            k += 1;
        }
    }
    placed.sort_by_key(|&(c, r, _)| (r, c));
    let mut cells = Vec::new();
    let mut ids = Vec::new();
    let mut cs = Vec::new();
    let mut rs = Vec::new();
    let mut cursor = 0usize;
    for (c, r, id) in placed {
        let linear = r * COLS + c;
        let reg = registry.iter().find(|e| e.id == *id);
        let icon = reg
            .map(|e| e.icon.clone())
            .unwrap_or_else(|| "app-window".to_string());
        while cursor < linear {
            cells.push(DesktopCellEntry {
                spacer: true,
                c: cursor % COLS,
                r: cursor / COLS,
                ..Default::default()
            });
            ids.push(String::new());
            cs.push((cursor % COLS).to_string());
            rs.push((cursor / COLS).to_string());
            cursor += 1;
        }
        cells.push(DesktopCellEntry {
            spacer: false,
            id: id.clone(),
            full: icon.starts_with("iconfile:"),
            icon,
            label: reg
                .map(|e| e.display_title().to_string())
                .unwrap_or_else(|| id.clone()),
            src: "custom".to_string(),
            color: badge_color_for(id).to_string(),
            c,
            r,
        });
        ids.push(id.clone());
        cs.push(c.to_string());
        rs.push(r.to_string());
        cursor = linear + 1;
    }
    (cells, ids, cs, rs)
}

/// Spawn the desktop shell child. Every way this can fail leaves a named line
/// on the host's stderr; a desktop without its shell shows no icons or bar.
fn spawn_compiled_shell_child(broker_pipe: &str, viewport: Size) -> Option<Child> {
    let exe = match resolve_shell_tool() {
        Ok(path) => path,
        Err(reason) => {
            eprintln!("[session] shell outproc not started: {reason}");
            return None;
        }
    };
    let mut cmd = Command::new(&exe);
    cmd.args([
        "--internal-desktop-shell",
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
        Ok(child) => {
            eprintln!(
                "[session] shell outproc started pid={} exe={}",
                child.id(),
                exe.display()
            );
            Some(child)
        }
        Err(err) => {
            eprintln!(
                "[session] shell outproc spawn failed ({}): {err} — desktop shell (icons, bar) is disabled",
                exe.display()
            );
            None
        }
    }
}

/// Detect a shell child that exits while the desktop keeps running (DEBT-023:
/// this used to be invisible — the child's stderr is discarded by default).
fn shell_child_exit(child: &mut Child) -> Option<std::process::ExitStatus> {
    child.try_wait().ok().flatten()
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
        Event::Window(win_ev) => map_window_dnd_event(win_ev),
        Event::Keyboard(iced::keyboard::Event::ModifiersChanged(m)) => {
            Some(DesktopHostMsg::Modifiers(rqhost::wire_modifiers(&m)))
        }
        Event::Keyboard(kb) => Some(DesktopHostMsg::Keyboard(kb)),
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

fn map_window_dnd_event(event: iced::window::Event) -> Option<DesktopHostMsg> {
    match event {
        iced::window::Event::FileHovered(path) => Some(DesktopHostMsg::FileHovered(path)),
        iced::window::Event::FileDropped(path) => Some(DesktopHostMsg::FileDropped(path)),
        iced::window::Event::FilesHoveredLeft => Some(DesktopHostMsg::FilesHoveredLeft),
        _ => None,
    }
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

    if let Some(path) = state.wallpaper.as_deref() {
        layers.push(
            iced::widget::image(iced::widget::image::Handle::from_path(path))
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(iced::ContentFit::Cover)
                .into(),
        );
    }
    let over_image = state.wallpaper.is_some();
    if let Some(conn) = &state.shell {
        if let Some(bg_list) = conn.face_drawlist(BG_WID) {
            let mut icons = shell_layer(bg_list, over_image);
            if let Some(first) = state.popover_start {
                icons.ops.truncate(first);
            }
            layers.push(drawlist_element(&icons));
        }
    }
    if let Some(grid_objs) = state
        .grid
        .desktop_objects_view(&state.registry, state.config.dark_theme)
    {
        layers.push(grid_objs);
    }
    // PLAN-119 (UX-03 / DEBT-024): Independent live desktop widgets render
    // ABOVE wallpaper & desktop icons and BELOW application windows so windows
    // naturally occlude them and hit-testing matches layer order.
    if let Some(live_widgets) = state.widgets_host.desktop_widgets_view(
        &state.grid.metrics,
        state.scale,
        &state.grid,
        state.config.dark_theme,
    ) {
        layers.push(live_widgets);
    }
    state.window_layers(&mut layers);
    if let Some(conn) = &state.shell {
        if let Some(chrome_list) = conn.face_drawlist(CHROME_WID) {
            // Full viewport, above the windows: the bar and the popovers it
            // opens upwards. No clear — it would cover everything beneath.
            layers.push(drawlist_element(&shell_layer(chrome_list, true)));
        }
        if let (Some(first), Some(bg)) = (state.popover_start, conn.face_drawlist(BG_WID)) {
            if let Some(ops) = bg.ops.get(first..) {
                layers.push(drawlist_element(&DrawList {
                    clear: None,
                    ops: ops.to_vec(),
                }));
            }
        }
        // PLAN-119 (F-01 / DEBT-024): Retired legacy above-window static
        // `dashboard_cards()` overlay. Independent live widgets render strictly
        // in the desktop layer below `window_layers`.
        if state.ws.switcher.is_some() {
            if let Some(list) = conn.face_drawlist(SWITCHER_WID) {
                layers.push(drawlist_element(&shell_layer(list, true)));
            }
        }
        if conn.notes_visible {
            if let Some(notes_list) = conn.face_drawlist(NOTES_WID) {
                layers.push(drawlist_element(&shell_layer(notes_list, true)));
            }
        }
    }

    #[cfg(target_os = "linux")]
    if !state.opts.native_windows {
        // Keep the listener mounted even when no window owns IME: the next
        // redraw then disables composition for panels, empty desktops and blur.
        layers.push(rqhost::ime_listener(state.focused_ime_request()));
    }

    if let Some(zone) = state.snap_preview {
        let area = state.window_area();
        let area_f = crate::ui::desktop_ux04::RectF::new(area.x, area.y, area.width, area.height);
        let r = crate::ui::desktop_ux04::compute_snap_rect(area_f, zone);
        let snap_box = container(iced::widget::Space::new().width(r.width).height(r.height))
            .style(|_| container::Style {
                background: Some(iced::Background::Color(iced::Color::from_rgba(
                    0.25, 0.56, 0.98, 0.22,
                ))),
                border: iced::Border {
                    color: iced::Color::from_rgba(0.35, 0.68, 1.0, 0.75),
                    width: 2.0,
                    radius: 10.0.into(),
                },
                ..Default::default()
            });
        layers.push(
            container(snap_box)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: r.y.max(0.0),
                    right: 0.0,
                    bottom: 0.0,
                    left: r.x.max(0.0),
                })
                .into(),
        );
    }
    if let Some(island) = state.widgets_host.island_view(state.config.dark_theme) {
        layers.push(island);
    }
    // PLAN-121 F-02: Non-focus-stealing top-right notification banner (max 1 expanded;
    // pauses TTL on hover/focus/screen-reader; redacted on lockscreen/screen-sharing).
    if !conn_notes_visible(state) {
        if let Some(ref banner) = state.notifications.active_banner {
            let (bx, by, bw, _bh) =
                crate::ui::desktop_notifications::NotificationCenterHost::banner_rect(
                    state.viewport.width,
                );
            let dark = state.config.dark_theme;
            let bg = if dark {
                iced::Color::from_rgba(0.11, 0.14, 0.22, 0.94)
            } else {
                iced::Color::from_rgba(0.98, 0.99, 1.0, 0.96)
            };
            let fg = if dark {
                iced::Color::from_rgb8(241, 245, 249)
            } else {
                iced::Color::from_rgb8(15, 23, 42)
            };
            let sub = if dark {
                iced::Color::from_rgb8(148, 163, 184)
            } else {
                iced::Color::from_rgb8(71, 85, 105)
            };
            let title_text = if banner.paused {
                format!("{} · 已暂停", banner.title)
            } else {
                banner.title.clone()
            };
            let card = container(
                iced::widget::column![
                    iced::widget::text(title_text).size(13).color(fg),
                    iced::widget::text(banner.msg.clone()).size(12).color(sub),
                ]
                .spacing(4),
            )
            .width(Length::Fixed(bw))
            .padding(12)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(bg)),
                border: iced::Border {
                    color: iced::Color::from_rgba(0.45, 0.55, 0.75, 0.45),
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..Default::default()
            });
            layers.push(
                container(card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(iced::Padding {
                        top: by,
                        right: 0.0,
                        bottom: 0.0,
                        left: bx,
                    })
                    .into(),
            );
        }
    }
    // PLAN-122 (UX-06): System Tray Control Center & Clock/Calendar Popover (bottom-right above taskbar).
    if state.tray.panel_open || state.tray.clock_popover_open {
        let dark = state.config.dark_theme;
        let bg = if dark {
            iced::Color::from_rgba8(14, 23, 33, 0.90)
        } else {
            iced::Color::from_rgba8(248, 250, 252, 0.96)
        };
        let fg = if dark {
            iced::Color::from_rgb8(244, 248, 252)
        } else {
            iced::Color::from_rgb8(15, 23, 42)
        };
        let sub = if dark {
            iced::Color::from_rgb8(156, 182, 194)
        } else {
            iced::Color::from_rgb8(71, 85, 105)
        };
        let accent = iced::Color::from_rgb8(129, 140, 248);
        let emerald = iced::Color::from_rgb8(52, 211, 153);
        let tile_bg = if dark {
            iced::Color::from_rgba8(255, 255, 255, 0.07)
        } else {
            iced::Color::from_rgba8(15, 23, 42, 0.06)
        };
        let tile_active_indigo = iced::Color::from_rgba8(129, 140, 248, 0.28);
        let tile_active_emerald = iced::Color::from_rgba8(16, 185, 129, 0.26);
        let card_w = 360.0_f32.min((state.viewport.width - 24.0).max(260.0));

        let mut body = iced::widget::Column::new().spacing(10);
        if state.tray.clock_popover_open {
            let now = chrono::Local::now();
            body = body.push(
                iced::widget::row![
                    iced::widget::text(format!("{}", now.format("%H:%M")))
                        .size(26)
                        .color(fg),
                    iced::widget::column![
                        iced::widget::text(format!("{}", now.format("%Y年%m月%d日")))
                            .size(12)
                            .color(fg),
                        iced::widget::text(format!("{} · {} 条未读提醒", now.format("%Z"), state.notifications.unread_count()))
                            .size(11)
                            .color(sub),
                    ]
                    .spacing(2),
                    iced::widget::Space::new().width(Length::Fill),
                    iced::widget::button(iced::widget::text("关闭").size(11))
                        .on_press(DesktopHostMsg::TrayDismiss),
                ]
                .spacing(10)
                .align_y(iced::Alignment::Center),
            );
        } else {
            let mode_label = match state.tray.session_mode {
                crate::ui::desktop_tray::SessionMode::HostEmbeddedLinux => "Linux 宿主会话",
                crate::ui::desktop_tray::SessionMode::HostEmbeddedWindows => "Windows 宿主会话",
                crate::ui::desktop_tray::SessionMode::CosmicClient => "COSMIC 客户端",
                crate::ui::desktop_tray::SessionMode::AunixStandalone => "Aunix 独立会话",
            };
            let mode_pill = container(iced::widget::text(mode_label).size(10).color(sub))
                .padding(iced::Padding { top: 2.0, bottom: 2.0, left: 8.0, right: 8.0 })
                .style(move |_| container::Style {
                    background: Some(tile_bg.into()),
                    border: iced::Border { radius: 999.0.into(), ..Default::default() },
                    ..Default::default()
                });
            body = body.push(
                iced::widget::row![
                    iced::widget::text("控制中心").size(14).color(fg),
                    mode_pill,
                    iced::widget::Space::new().width(Length::Fill),
                    iced::widget::button(iced::widget::text("关闭").size(11))
                        .on_press(DesktopHostMsg::TrayDismiss),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            );

            let audio_ctrl = state
                .tray
                .capabilities
                .get("audio")
                .is_some_and(|c| c.ownership == crate::ui::desktop_tray::CapabilityOwnership::Controllable);
            let input_ctrl = state
                .tray
                .capabilities
                .get("input_source")
                .is_some_and(|c| c.ownership == crate::ui::desktop_tray::CapabilityOwnership::Controllable);
            let net_sub = state
                .tray
                .network
                .active_ssid
                .clone()
                .unwrap_or_else(|| format!("{:?}", state.tray.network.state));
            let vpn_on = state.tray.network.vpn_active;
            let net_owner = state
                .tray
                .capabilities
                .get("network")
                .map(|c| c.ownership.label_zh())
                .unwrap_or("只读");

            let tile_btn_style = move |fill: iced::Color, border_col: iced::Color, text_col: iced::Color| {
                move |_theme: &iced::Theme, status: iced::widget::button::Status| {
                    let hovered = matches!(status, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed);
                    let bg_col = if hovered {
                        iced::Color {
                            a: (fill.a + 0.12).min(0.95),
                            ..fill
                        }
                    } else {
                        fill
                    };
                    iced::widget::button::Style {
                        background: Some(iced::Background::Color(bg_col)),
                        text_color: text_col,
                        border: iced::Border {
                            color: border_col,
                            width: 1.0,
                            radius: 12.0.into(),
                        },
                        ..Default::default()
                    }
                }
            };
            let pill_btn_style = move |active: bool| {
                let fill = if active {
                    iced::Color::from_rgba8(129, 140, 248, 0.34)
                } else {
                    tile_bg
                };
                let bcol = if active {
                    iced::Color::from_rgba8(129, 140, 248, 0.65)
                } else {
                    iced::Color::from_rgba8(255, 255, 255, 0.12)
                };
                tile_btn_style(fill, bcol, fg)
            };

            // Reference B: 2x2 Visual Quick-Toggle Tiles (Wi-Fi / Proxy-VPN / Input / Audio)
            let wifi_tile = iced::widget::button(
                iced::widget::column![
                    iced::widget::text("📶  网络 / Wi-Fi").size(12).color(fg),
                    iced::widget::text(format!("{net_sub} · {net_owner}")).size(10).color(iced::Color::from_rgb8(199, 210, 254)),
                ]
                .spacing(2),
            )
            .padding(iced::Padding { top: 8.0, bottom: 8.0, left: 10.0, right: 10.0 })
            .width(Length::FillPortion(1))
            .style(tile_btn_style(
                tile_active_indigo,
                iced::Color::from_rgba8(129, 140, 248, 0.50),
                fg,
            ))
            .on_press(DesktopHostMsg::TrayOpenSettings("os-config:network".into()));

            let vpn_tile = iced::widget::button(
                iced::widget::column![
                    iced::widget::text("🛡  代理 / VPN").size(12).color(fg),
                    iced::widget::text(if vpn_on { "已开启 · 实时" } else { "直连 · 宿主机" })
                        .size(10)
                        .color(if vpn_on { emerald } else { sub }),
                ]
                .spacing(2),
            )
            .padding(iced::Padding { top: 8.0, bottom: 8.0, left: 10.0, right: 10.0 })
            .width(Length::FillPortion(1))
            .style(tile_btn_style(
                if vpn_on { tile_active_emerald } else { tile_bg },
                if vpn_on {
                    iced::Color::from_rgba8(52, 211, 153, 0.50)
                } else {
                    iced::Color::from_rgba8(255, 255, 255, 0.12)
                },
                fg,
            ))
            .on_press(DesktopHostMsg::TrayOpenSettings("os-config:network".into()));

            let input_tile = iced::widget::button(
                iced::widget::column![
                    iced::widget::text(format!("⌨  输入源 · {}", state.tray.ime.scheme.short_label()))
                        .size(12)
                        .color(fg),
                    iced::widget::text(if input_ctrl { "点击切换" } else { "宿主托管 (只读)" })
                        .size(10)
                        .color(sub),
                ]
                .spacing(2),
            )
            .padding(iced::Padding { top: 8.0, bottom: 8.0, left: 10.0, right: 10.0 })
            .width(Length::FillPortion(1))
            .style(tile_btn_style(
                tile_bg,
                iced::Color::from_rgba8(255, 255, 255, 0.12),
                fg,
            ))
            .on_press(DesktopHostMsg::TrayInputCycle);

            let audio_tile = iced::widget::button(
                iced::widget::column![
                    iced::widget::text(if state.tray.audio.muted {
                        "🔇  已静音".to_string()
                    } else {
                        format!("🔊  音量 {}%", state.tray.audio.volume_pct)
                    })
                    .size(12)
                    .color(fg),
                    iced::widget::text(if audio_ctrl { "点击静音切换" } else { "PipeWire (只读)" })
                        .size(10)
                        .color(sub),
                ]
                .spacing(2),
            )
            .padding(iced::Padding { top: 8.0, bottom: 8.0, left: 10.0, right: 10.0 })
            .width(Length::FillPortion(1))
            .style(tile_btn_style(
                tile_bg,
                iced::Color::from_rgba8(255, 255, 255, 0.12),
                fg,
            ))
            .on_press(DesktopHostMsg::TrayToggleMute);

            body = body.push(
                iced::widget::row![wifi_tile, vpn_tile].spacing(8).width(Length::Fill),
            );
            body = body.push(
                iced::widget::row![input_tile, audio_tile].spacing(8).width(Length::Fill),
            );

            // Visual Volume Progress Strip (Reference B)
            let vol_pct = if state.tray.audio.muted { 0 } else { state.tray.audio.volume_pct.min(100) } as u16;
            let vol_rem = 100u16.saturating_sub(vol_pct);
            let mut vol_track = iced::widget::Row::new().width(Length::Fill).height(Length::Fixed(6.0));
            if vol_pct > 0 {
                vol_track = vol_track.push(
                    container(iced::widget::Space::new())
                        .width(Length::FillPortion(vol_pct))
                        .height(Length::Fixed(6.0))
                        .style(move |_| container::Style {
                            background: Some(accent.into()),
                            border: iced::Border { radius: 999.0.into(), ..Default::default() },
                            ..Default::default()
                        }),
                );
            }
            if vol_rem > 0 {
                vol_track = vol_track.push(iced::widget::Space::new().width(Length::FillPortion(vol_rem)));
            }
            body = body.push(
                container(
                    iced::widget::column![
                        iced::widget::row![
                            iced::widget::text("音频输出").size(11).color(sub),
                            iced::widget::Space::new().width(Length::Fill),
                            iced::widget::text(format!("{}%", state.tray.audio.volume_pct)).size(11).color(fg),
                        ],
                        container(vol_track)
                            .width(Length::Fill)
                            .height(Length::Fixed(6.0))
                            .style(move |_| container::Style {
                                background: Some(iced::Color::from_rgba8(255, 255, 255, 0.12).into()),
                                border: iced::Border { radius: 999.0.into(), ..Default::default() },
                                ..Default::default()
                            }),
                    ]
                    .spacing(6),
                )
                .padding(10)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(tile_bg.into()),
                    border: iced::Border {
                        color: iced::Color::from_rgba8(255, 255, 255, 0.08),
                        width: 1.0,
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                }),
            );

            // 4-Edge Flush Taskbar Position Quick Switcher (⬇ 底部 | ⬆ 顶部 | ⬅ 左侧 | ➡ 右侧)
            let is_split = state.variants.active_variant_id()
                == crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID;
            let cur_edge = if is_split {
                ""
            } else {
                state.config.dock_position.as_str()
            };
            let edge_btn = |label: &'static str, edge: &'static str| {
                let active = cur_edge == edge;
                iced::widget::button(
                    iced::widget::text(label)
                        .size(11)
                        .color(fg)
                        .align_x(iced::alignment::Horizontal::Center),
                )
                .width(Length::FillPortion(1))
                .padding(iced::Padding {
                    top: 6.0,
                    bottom: 6.0,
                    left: 4.0,
                    right: 4.0,
                })
                .style(pill_btn_style(active))
                .on_press(DesktopHostMsg::SetDockPosition(edge.into()))
            };
            body = body.push(
                container(
                    iced::widget::column![
                        iced::widget::row![
                            iced::widget::text("任务栏停靠位置 · 贴边全宽").size(11).color(sub),
                            iced::widget::Space::new().width(Length::Fill),
                            iced::widget::text(match cur_edge {
                                "top" => "顶部",
                                "left" => "左侧",
                                "right" => "右侧",
                                "bottom" => "底部",
                                _ => "分栏模式",
                            })
                            .size(10)
                            .color(accent),
                        ],
                        iced::widget::row![
                            edge_btn("⬇ 底部", "bottom"),
                            edge_btn("⬆ 顶部", "top"),
                            edge_btn("⬅ 左侧", "left"),
                            edge_btn("➡ 右侧", "right"),
                        ]
                        .spacing(5)
                        .width(Length::Fill),
                    ]
                    .spacing(6),
                )
                .padding(9)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(tile_bg.into()),
                    border: iced::Border {
                        color: iced::Color::from_rgba8(255, 255, 255, 0.08),
                        width: 1.0,
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                }),
            );

            // PLAN-123 (UX-07): Checked built-in Auto desktop layout variant switcher + Settings.
            body = body.push(
                iced::widget::row![
                    iced::widget::button(
                        iced::widget::text(if !is_split { "● 默认底栏" } else { "默认底栏" }).size(11).color(fg),
                    )
                    .padding(iced::Padding { top: 5.0, bottom: 5.0, left: 9.0, right: 9.0 })
                    .style(pill_btn_style(!is_split))
                    .on_press(DesktopHostMsg::VariantStartTrial(
                        crate::ui::desktop_variants::BUILTIN_SAFE_VARIANT_ID.into(),
                    )),
                    iced::widget::button(
                        iced::widget::text(if is_split { "● 顶栏+底坞" } else { "顶栏+底坞" }).size(11).color(fg),
                    )
                    .padding(iced::Padding { top: 5.0, bottom: 5.0, left: 9.0, right: 9.0 })
                    .style(pill_btn_style(is_split))
                    .on_press(DesktopHostMsg::VariantStartTrial(
                        crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID.into(),
                    )),
                    iced::widget::button(iced::widget::text("变体工坊").size(11).color(fg))
                        .padding(iced::Padding { top: 5.0, bottom: 5.0, left: 9.0, right: 9.0 })
                        .style(pill_btn_style(false))
                        .on_press(DesktopHostMsg::VariantStudioToggle),
                    iced::widget::Space::new().width(Length::Fill),
                    iced::widget::button(iced::widget::text("⚙ 设置").size(11).color(fg))
                        .padding(iced::Padding { top: 5.0, bottom: 5.0, left: 9.0, right: 9.0 })
                        .style(pill_btn_style(false))
                        .on_press(DesktopHostMsg::TrayOpenSettings("os-config".into())),
                ]
                .spacing(6)
                .align_y(iced::Alignment::Center),
            );
            if !state.tray.privacy_consumers.is_empty() {
                for consumer in &state.tray.privacy_consumers {
                    body = body.push(
                        iced::widget::row![
                            iced::widget::text(format!(
                                "● 正在采集 {}: {} ({})",
                                consumer.kind, consumer.label, consumer.app_id
                            ))
                            .size(11)
                            .color(iced::Color::from_rgb8(248, 113, 113)),
                            iced::widget::Space::new().width(Length::Fill),
                            iced::widget::button(iced::widget::text("停止").size(11))
                                .on_press(DesktopHostMsg::TrayPrivacyStop(consumer.kind.clone())),
                        ]
                        .align_y(iced::Alignment::Center),
                    );
                }
            }
            if let Some(ref pend) = state.tray.pending_display_revert {
                let secs = (pend.remaining_ms + 999) / 1000;
                body = body.push(
                    iced::widget::row![
                        iced::widget::text(format!("显示变更确认 ({secs}s 后自动回退)"))
                            .size(11)
                            .color(accent),
                        iced::widget::Space::new().width(Length::Fill),
                        iced::widget::button(iced::widget::text("保留").size(11))
                            .on_press(DesktopHostMsg::TrayConfirmDisplay),
                        iced::widget::button(iced::widget::text("回退").size(11))
                            .on_press(DesktopHostMsg::TrayRevertDisplay),
                    ]
                    .spacing(6)
                    .align_y(iced::Alignment::Center),
                );
            }
            // Concise single-line active capability footer (replaces old 7-line debug log wall).
            if let Some(cap) = state.tray.capabilities.values().nth(state.tray.selected_section) {
                body = body.push(
                    iced::widget::text(format!(
                        "{} [{}] · {}",
                        cap.title,
                        cap.ownership.label_zh(),
                        cap.reason
                    ))
                    .size(10)
                    .color(sub),
                );
            }
            if let Some(ref notice) = state.tray.last_status_notice {
                body = body.push(iced::widget::text(notice.clone()).size(10).color(accent));
            }
        }
        let tray_card = container(body)
            .width(Length::Fixed(card_w))
            .padding(14)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(bg)),
                border: iced::Border {
                    color: iced::Color::from_rgba8(255, 255, 255, 0.16),
                    width: 1.0,
                    radius: 16.0.into(),
                },
                shadow: iced::Shadow {
                    color: iced::Color::from_rgba8(0, 0, 0, 0.45),
                    offset: iced::Vector::new(0.0, 12.0),
                    blur_radius: 28.0,
                },
                ..Default::default()
            });
        let split_top_anchor = state.variants.active_variant_id()
            == crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID;
        let dock_pos = if split_top_anchor {
            "split"
        } else {
            state.config.dock_position.as_str()
        };
        let (align_x, align_y, pad) = match dock_pos {
            "split" => (
                iced::alignment::Horizontal::Right,
                iced::alignment::Vertical::Top,
                iced::Padding {
                    top: 72.0,
                    right: 12.0,
                    bottom: 72.0,
                    left: 8.0,
                },
            ),
            "top" => (
                iced::alignment::Horizontal::Right,
                iced::alignment::Vertical::Top,
                iced::Padding {
                    top: 64.0,
                    right: 12.0,
                    bottom: 12.0,
                    left: 8.0,
                },
            ),
            "left" => (
                iced::alignment::Horizontal::Left,
                iced::alignment::Vertical::Bottom,
                iced::Padding {
                    top: 8.0,
                    right: 12.0,
                    bottom: 12.0,
                    left: 72.0,
                },
            ),
            "right" => (
                iced::alignment::Horizontal::Right,
                iced::alignment::Vertical::Bottom,
                iced::Padding {
                    top: 8.0,
                    right: 72.0,
                    bottom: 12.0,
                    left: 8.0,
                },
            ),
            _ => (
                iced::alignment::Horizontal::Right,
                iced::alignment::Vertical::Bottom,
                iced::Padding {
                    top: 8.0,
                    right: 12.0,
                    bottom: 64.0,
                    left: 8.0,
                },
            ),
        };
        layers.push(
            container(tray_card)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(align_x)
                .align_y(align_y)
                .padding(pad)
                .into(),
        );
    }
    // PLAN-123 (UX-07): Trusted top-center Variant Trial Countdown / Safe Desktop Banner.
    // Rendered above user shell layers so user variants NEVER occlude confirm/revert/recovery!
    let banner_top_pad = if state.variants.active_variant_id()
        == crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID
    {
        72.0
    } else {
        14.0
    };
    if let Some(ref trial) = state.variants.state.pending_trial {
        let secs = state.variants.trial_remaining_secs();
        let banner = container(
            iced::widget::row![
                iced::widget::text(format!(
                    "正在试用桌面变体 {} · {}s 后自动回退（保留全部窗口与主题）",
                    trial.candidate_id, secs
                ))
                .size(12)
                .color(iced::Color::from_rgb8(241, 245, 249)),
                iced::widget::button(iced::widget::text("保留").size(11))
                    .on_press(DesktopHostMsg::VariantConfirm),
                iced::widget::button(iced::widget::text("回退").size(11))
                    .on_press(DesktopHostMsg::VariantRevert),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        )
        .padding(10)
        .style(|_| container::Style {
            background: Some(iced::Background::Color(iced::Color::from_rgba(
                0.08, 0.14, 0.28, 0.96,
            ))),
            border: iced::Border {
                color: iced::Color::from_rgb8(59, 130, 246),
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        });
        layers.push(
            container(banner)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Top)
                .padding(iced::Padding {
                    top: banner_top_pad,
                    right: 12.0,
                    bottom: 0.0,
                    left: 12.0,
                })
                .into(),
        );
    } else if state.variants.state.safe_mode {
        let banner = container(
            iced::widget::row![
                iced::widget::text(
                    "内置安全桌面模式（bottom_dock_bar · Ctrl+Alt+Shift+R 恢复，自定义变体已停用）",
                )
                .size(12)
                .color(iced::Color::from_rgb8(254, 242, 242)),
                iced::widget::button(iced::widget::text("重新启用").size(11))
                    .on_press(DesktopHostMsg::VariantReenableCustom),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        )
        .padding(10)
        .style(|_| container::Style {
            background: Some(iced::Background::Color(iced::Color::from_rgba(
                0.35, 0.08, 0.10, 0.95,
            ))),
            border: iced::Border {
                color: iced::Color::from_rgb8(239, 68, 68),
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        });
        layers.push(
            container(banner)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Top)
                .padding(iced::Padding {
                    top: banner_top_pad,
                    right: 12.0,
                    bottom: 0.0,
                    left: 12.0,
                })
                .into(),
        );
    }
    if state.variant_studio_open {
        let dark = state.config.dark_theme;
        let bg = if dark {
            iced::Color::from_rgba(0.10, 0.13, 0.21, 0.97)
        } else {
            iced::Color::from_rgba(0.98, 0.99, 1.0, 0.98)
        };
        let fg = if dark {
            iced::Color::from_rgb8(241, 245, 249)
        } else {
            iced::Color::from_rgb8(15, 23, 42)
        };
        let sub = if dark {
            iced::Color::from_rgb8(148, 163, 184)
        } else {
            iced::Color::from_rgb8(71, 85, 105)
        };
        let studio = container(
            iced::widget::column![
                iced::widget::row![
                    iced::widget::text("Auto 桌面变体工坊 · 复制 / 检查 / 隔离预览 / 15s 试用")
                        .size(14)
                        .color(fg),
                    iced::widget::Space::new().width(Length::Fill),
                    iced::widget::button(iced::widget::text("关闭").size(12))
                        .on_press(DesktopHostMsg::VariantStudioToggle),
                ]
                .align_y(iced::Alignment::Center),
                iced::widget::text(format!(
                    "当前激活: {} · 上次可用: {} · 安全模式: {}",
                    state.variants.active_variant_id(),
                    state.variants.state.last_good_variant_id,
                    if state.variants.state.safe_mode { "开启" } else { "关闭" }
                ))
                .size(12)
                .color(sub),
                iced::widget::row![
                    iced::widget::button(iced::widget::text("1. 复制内置源码").size(12))
                        .on_press(DesktopHostMsg::VariantStudioCopyBuiltin),
                    iced::widget::button(iced::widget::text("2. 检查源码").size(12))
                        .on_press(DesktopHostMsg::VariantStudioValidate),
                    iced::widget::button(iced::widget::text("3. 隔离预览").size(12))
                        .on_press(DesktopHostMsg::VariantStudioPreview),
                    iced::widget::button(iced::widget::text("4. 试用 15s").size(12))
                        .on_press(DesktopHostMsg::VariantStudioTrialCopy),
                ]
                .spacing(6),
                iced::widget::row![
                    iced::widget::button(iced::widget::text("切默认底栏").size(11))
                        .on_press(DesktopHostMsg::VariantStartTrial(
                            crate::ui::desktop_variants::BUILTIN_SAFE_VARIANT_ID.into(),
                        )),
                    iced::widget::button(iced::widget::text("切顶栏+底坞").size(11))
                        .on_press(DesktopHostMsg::VariantStartTrial(
                            crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID.into(),
                        )),
                    iced::widget::button(iced::widget::text("进入安全桌面").size(11))
                        .on_press(DesktopHostMsg::VariantSafeMode),
                ]
                .spacing(6),
                iced::widget::text(if state.variant_studio_status.is_empty() {
                    "提示：先复制内置模板，经真实 AutoUI 解析检查与隔离预览子进程校验后，再执行 15s 试用。".to_string()
                } else {
                    state.variant_studio_status.clone()
                })
                .size(12)
                .color(iced::Color::from_rgb8(96, 165, 250)),
            ]
            .spacing(10),
        )
        .width(Length::Fixed(480.0))
        .padding(14)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(bg)),
            border: iced::Border {
                color: iced::Color::from_rgb8(59, 130, 246),
                width: 1.0,
                radius: 12.0.into(),
            },
            ..Default::default()
        });
        layers.push(
            container(studio)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center)
                .into(),
        );
    }
    if let Some(grid_overlay) = state.grid.overlay_view() {
        layers.push(grid_overlay);
    }
    if let Some(picker) = &state.picker {
        layers.push(picker.view(state.wallpaper.as_deref(), state.viewport.width));
    }
    crate::ui::iced::text_pickup_overlay::wrap_display_text_root(
        Stack::with_children(layers)
            .width(Length::Fill)
            .height(Length::Fill),
    )
}

/// Entry point for [`crate::ui::iced::renderer::run_desktop_with_options`]:
/// zero-AutoVM desktop host with compiled `shell-pack` outproc shell and
/// out-of-process `launch:"ace"` child dispatch with shared desktop presentation.
pub fn run_desktop(opts: DesktopOptions) -> AppResult<String> {
    let _ = theme_policy::init_catalog_from_discovery();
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
    .theme(|state: &DesktopHostState| shadcn_theme(state.config.dark_theme))
    .run()
    .map(|()| "Desktop closed".to_string())
    .map_err(|e| e.into());
    #[cfg(feature = "desktop-rq-present")]
    #[cfg(target_os = "linux")]
    let output_failed = iced_wgpu::window::compositor::desktop_output_failed();
    #[cfg(feature = "desktop-rq-present")]
    iced_wgpu::window::compositor::desktop_end();
    host_exit_window_end();
    #[cfg(all(target_os = "linux", feature = "desktop-rq-present"))]
    if output_failed {
        return Err("desktop output configuration failed".into());
    }
    res
}

#[cfg(test)]
impl DesktopHostState {
    // Input tests must not start a broker, discover user apps, or launch Shell.
    fn test_host() -> Self {
        Self {
            opts: DesktopOptions::default(),
            ws: Workspaces::default(),
            trace_ux: false,
            window_id: None,
            viewport: Size::new(1280., 800.),
            cursor: (0., 0.),
            capture: None,
            scale: 1.,
            modifiers: 0,
            last_ime_applied: None,
            config: DesktopConfig::default(),
            config_mtime: None,
            config_poll: std::time::Instant::now(),
            apps_dir: PathBuf::new(),
            manifest_root: PathBuf::new(),
            registry: Vec::new(),
            boot_launched: true,
            visible_revisions: Vec::new(),
            shutting_down: false,
            next_slot: 0,
            generations: BTreeMap::new(),
            spawned: Vec::new(),
            reaping_children: Vec::new(),
            exited_records: Vec::new(),
            dock_pinned: Vec::new(),
            layout: String::new(),
            widgets: Vec::new(),
            wallpaper: None,
            grid: DesktopGridState::for_test(Size::new(1280., 800.)),
            widgets_host: DesktopWidgetsHost::boot(&[], true, 1, false),
            notifications: crate::ui::desktop_notifications::NotificationCenterHost::new_in_memory(),
            pre_notes_focus: None,
            tray: crate::ui::desktop_tray::DesktopTrayHost::default(),
            pre_tray_focus: None,
            variants: crate::ui::desktop_variants::VariantTrialManager::new_in_memory(),
            variant_studio_open: false,
            variant_studio_status: String::new(),
            variant_studio_dir: None,
            variant_studio_preview_digest: None,
            last_retention_check_s: 0,
            pending_cancel_confirm: None,
            launcher_search: crate::ui::desktop_ux04::LauncherSearchEngine::with_defaults(),
            last_title_click: None,
            snap_preview: None,
            picker: None,
            picker_pending: false,
            context_pending: false,
            popover_frame: None,
            popover_start: None,
            broker_pipe: String::new(),
            broker_stop: Arc::new(AtomicBool::new(true)),
            broker_rx: mpsc::channel().1,
            shell_child: None,
            shell: None,
        }
    }

    // Both Shell and SpawnedApp own a Child. Reap the placeholder first
    // so the fixture has no live process or background I/O.
    fn test_child() -> Child {
        #[cfg(windows)]
        let mut child = Command::new("cmd")
            .args(["/D", "/C", "exit 0"])
            .spawn()
            .unwrap();
        #[cfg(not(windows))]
        let mut child = Command::new("/bin/true").spawn().unwrap();
        assert!(child.wait().unwrap().success());
        child
    }

    fn test_app(&mut self, slot: u64, id: &str) {
        let child = Self::test_child();
        self.next_slot = self.next_slot.max(slot);
        let window = VirtualWindow::new(slot, self.viewport, self.window_area(), id);
        self.spawned.push(SpawnedApp {
            workspace: self.ws.current,
            all_workspaces: false,
            doc_title: None,
            unsaved: false,
            private: false,
            trusted_modal_open: false,
            window: Some(window),
            surface: None,
            record: AceAppRecord {
                app: id.into(),
                pid: child.id(),
                slot: Some(slot),
                hwnd: None,
                rq_surface: Some(slot),
                title: id.into(),
                state: AceAppState::Docked,
                generation: 1,
                activations: 1,
                daemon_url: None,
            },
            child,
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IslandShortcut {
    Toggle,
    CycleForward,
    CycleBackward,
}

/// R2-01: Strictly match Activity Island keyboard shortcuts without ever
/// hijacking PLAN-117 workspace shortcuts (`Ctrl+Alt+ArrowLeft/Right` or
/// `Ctrl+Alt+Shift+ArrowLeft/Right`).
fn island_shortcut_action(
    key: &iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
    island: &crate::ui::desktop_widgets::ActivityIslandState,
) -> Option<IslandShortcut> {
    let pure_alt =
        modifiers.alt() && !modifiers.control() && !modifiers.shift() && !modifiers.logo();
    if modifiers.alt()
        && !modifiers.control()
        && !modifiers.logo()
        && matches!(key, iced::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("i"))
    {
        return Some(IslandShortcut::Toggle);
    }
    if pure_alt && (island.expanded || island.keyboard_active) && !island.items.is_empty() {
        match key {
            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowRight) => {
                return Some(IslandShortcut::CycleForward);
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowLeft) => {
                return Some(IslandShortcut::CycleBackward);
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    fn reg(id: &str, icon: &str) -> AppRegistryEntry {
        AppRegistryEntry {
            id: id.to_string(),
            icon: icon.to_string(),
            title: format!("{id} title"),
            title_zh: None,
            name: None,
            category: String::new(),
            entry: PathBuf::new(),
            render: String::new(),
            daemon: None,
            desktop_exe: None,
            desktop_render: None,
            back_root: None,
            fit: false,
            desktop_visible: true,
            opens: Vec::new(),
            media_root: None,
            photo_root: None,
            back_entry: None,
        }
    }

    /// Dashboard cards tile the panel row with equal width and stay inside
    /// the panel; while the dashboard is hidden nothing is under the pointer.
    #[test]
    fn dashboard_cards_tile_the_panel_and_hit_only_when_visible() {
        let mut state = DesktopHostState::boot(DesktopOptions::default());
        state.widgets = ["a", "b", "c"]
            .iter()
            .map(|id| DashboardFace {
                id: id.to_string(),
                title: id.to_string(),
                icon: String::new(),
                status: String::new(),
                span: "2".to_string(),
                tab: "main".to_string(),
            })
            .collect();
        let rects = state.dashboard_card_rects();
        assert_eq!(rects.len(), 3);
        let panel = dashboard_rect();
        let left = ((state.viewport.width - panel.w) * 0.5).max(0.0) + 12.0;
        let r0 = rects[0].1;
        assert!(
            (r0.x - left).abs() < 0.5 && (r0.w - 168.0).abs() < 0.5,
            "{r0:?}"
        );
        assert!(
            (rects[1].1.x - (r0.x + r0.w + 8.0)).abs() < 0.5,
            "{:?}",
            rects[1].1
        );
        assert!(rects
            .iter()
            .all(|(_, r)| r.y >= panel.y && r.y + r.h <= panel.y + panel.h));
        let (cx, cy) = (rects[1].1.x + 10.0, rects[1].1.y + 10.0);
        assert_eq!(
            state.dashboard_card_at(cx, cy),
            None,
            "dashboard hidden (no shell attached): no card under the pointer"
        );
    }

    /// Position csv: blank segments and malformed entries are skipped, and a
    /// later segment for the same id wins (the shell appends on drop).
    #[test]
    fn positions_csv_last_wins_and_skips_noise() {
        let p = parse_positions_csv("a=0:0, b=1:2,,x, c=3, d=:4, a=2:1,");
        assert_eq!(
            p,
            vec![("b".to_string(), (1, 2)), ("a".to_string(), (2, 1))]
        );
    }

    /// Grid: positioned icons keep their cell, the rest fill column by column,
    /// hidden ids are dropped, and the row-major output pads gaps with spacers.
    #[test]
    fn desktop_icon_cells_places_free_ids_column_major() {
        let order: Vec<String> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let hidden = vec!["d".to_string()];
        let registry = vec![reg("a", "lucide:x"), reg("c", "iconfile:c.png")];
        let positions = vec![("b".to_string(), (2usize, 0usize))];
        // rows = 2, 8 columns: free ids a, c, e take (0,0), (0,1), (1,0); b is
        // pinned at (2,0). Row-major output: a, e, b, five spacers, c.
        let (cells, ids, cs, rs) = desktop_icon_cells(&order, &hidden, &registry, &positions, 2);
        let solid: Vec<(&str, usize, usize)> = cells
            .iter()
            .filter(|c| !c.spacer)
            .map(|c| (c.id.as_str(), c.c, c.r))
            .collect();
        assert_eq!(
            solid,
            vec![("a", 0, 0), ("e", 1, 0), ("b", 2, 0), ("c", 0, 1)]
        );
        assert_eq!(ids, vec!["a", "e", "b", "", "", "", "", "", "c"]);
        assert_eq!(cs, vec!["0", "1", "2", "3", "4", "5", "6", "7", "0"]);
        assert_eq!(rs, vec!["0", "0", "0", "0", "0", "0", "0", "0", "1"]);
        assert_eq!(cells.iter().filter(|c| c.spacer).count(), 5);
        let c = cells.iter().find(|c| c.id == "c").unwrap();
        assert!(c.full, "iconfile renders as a full tile");
        assert_eq!(c.label, "c title", "label is the registry display title");
        assert_eq!(
            cells[1].label, "e",
            "unknown registry entry falls back to the id"
        );
        assert_eq!(cells[1].icon, "app-window");
    }

    /// Layout keys only exist for image wallpapers; colours and built-ins use
    /// the default sheet. The key is path-separator and case insensitive.
    #[test]
    fn wallpaper_layout_key_only_for_images() {
        assert!(wallpaper_layout_key_for("").is_none());
        assert!(wallpaper_layout_key_for("#0b1120").is_none());
        assert!(wallpaper_layout_key_for("builtin:aurora").is_none());
        assert_eq!(
            wallpaper_layout_key_for(r"C:\Wall\A.JPG"),
            wallpaper_layout_key_for("c:/wall/a.jpg")
        );
        assert!(wallpaper_layout_key_for(r"C:\Wall\B.JPG")
            .unwrap()
            .starts_with("shell.desktop.positions.wp/"));
    }

    #[test]
    fn wallpaper_luma_dark_reads_hex_only() {
        assert_eq!(wallpaper_luma_dark("#000000"), Some(true));
        assert_eq!(wallpaper_luma_dark("#e2e8f0"), Some(false));
        assert_eq!(wallpaper_luma_dark("#0b1120"), Some(true));
        assert_eq!(wallpaper_luma_dark("builtin:x"), None);
        assert_eq!(wallpaper_luma_dark("#abc"), None);
    }

    /// DEBT-023: the shell tool lookup mirrors app dispatch — env override
    /// wins, a stale override is a named miss (never a silent fallback), an
    /// empty override counts as unset, and otherwise the tool must sit beside
    /// the host executable.
    #[test]
    fn shell_tool_in_follows_env_then_beside_host() {
        let dir = std::env::temp_dir().join(format!(
            "ui278-shell-tool-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let bin_name = tool_bin_name();

        // Nothing beside the host and no override: named miss.
        let miss = shell_tool_in(None, &dir).unwrap_err();
        assert!(
            miss.contains(bin_name) && miss.contains("AUTO_UI_TOOL_BIN"),
            "{miss}"
        );

        // Tool beside the host is found.
        let beside = dir.join(bin_name);
        std::fs::write(&beside, b"").unwrap();
        assert_eq!(shell_tool_in(None, &dir).unwrap(), beside);

        // An empty or blank override counts as unset.
        assert_eq!(shell_tool_in(Some(""), &dir).unwrap(), beside);
        assert_eq!(shell_tool_in(Some("  "), &dir).unwrap(), beside);

        // An override naming another existing file wins.
        let other = dir.join("other-tool");
        std::fs::write(&other, b"").unwrap();
        assert_eq!(
            shell_tool_in(Some(other.to_str().unwrap()), &dir).unwrap(),
            other
        );

        // An override naming a missing file is a named miss, not a fallback.
        let missing = dir.join("missing-tool");
        let err = shell_tool_in(Some(missing.to_str().unwrap()), &dir).unwrap_err();
        assert!(
            err.contains("AUTO_UI_TOOL_BIN") && err.contains("missing-tool"),
            "{err}"
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }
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
        assert_eq!(
            parse_desktop_bus_cmd("summon\tlauncher"),
            DesktopBusCmd::SummonLauncher
        );
        assert_eq!(
            parse_desktop_bus_cmd("layout_toggle\tgrid"),
            DesktopBusCmd::LayoutToggle("grid".to_string())
        );
        assert_eq!(
            parse_desktop_bus_cmd("open_settings"),
            DesktopBusCmd::OpenSettings
        );
        assert_eq!(
            parse_desktop_bus_cmd("dashboard_close"),
            DesktopBusCmd::DashboardClose
        );
        assert_eq!(
            parse_desktop_bus_cmd("desktop_edit_toggle"),
            DesktopBusCmd::DesktopEditToggle
        );
        assert_eq!(
            parse_desktop_bus_cmd("desktop_edit_commit"),
            DesktopBusCmd::DesktopEditCommit
        );
        assert_eq!(
            parse_desktop_bus_cmd("desktop_edit_cancel"),
            DesktopBusCmd::DesktopEditCancel
        );
        assert_eq!(
            parse_desktop_bus_cmd("desktop_edit_undo"),
            DesktopBusCmd::DesktopEditUndo
        );
        assert_eq!(
            parse_desktop_bus_cmd("desktop_edit_redo"),
            DesktopBusCmd::DesktopEditRedo
        );
        assert_eq!(
            parse_desktop_bus_cmd("desktop_icon_drag_start\t015-notes"),
            DesktopBusCmd::DesktopIconDragStart("015-notes".to_string())
        );
        assert_eq!(
            parse_desktop_bus_cmd("desktop_icon_drop_at\t015-notes"),
            DesktopBusCmd::DesktopIconDropAt("015-notes".to_string())
        );
        assert_eq!(
            parse_desktop_bus_cmd("desktop_icon_remove\t015-notes"),
            DesktopBusCmd::DesktopIconRemove("015-notes".to_string())
        );
        assert_eq!(
            parse_desktop_bus_cmd("desktop_icons_reset"),
            DesktopBusCmd::DesktopIconsReset
        );
        assert_eq!(
            parse_desktop_bus_cmd("island_toggle"),
            DesktopBusCmd::IslandToggle
        );
        assert_eq!(
            parse_desktop_bus_cmd("island_action\tmusic:play_pause"),
            DesktopBusCmd::IslandAction("music:play_pause".to_string())
        );
    }

    #[test]
    fn widgets_host_live_views_island_and_occlusion_gating() {
        let mut grid = DesktopGridState::for_test(Size::new(1280.0, 800.0));
        let mut wh = DesktopWidgetsHost::boot(&[], true, 1, false);
        assert_eq!(wh.descriptors.len(), 4);
        assert!(wh
            .desktop_widgets_view(&grid.metrics, 1.0, &grid, true)
            .is_some());
        // Toggle music play via widget -> island activates!
        wh.dispatch_widget_action("020-music-player", "play", None, 1, false);
        assert!(wh.hub.music.playing);
        assert!(wh.island_view(true).is_some());
        // Expand island holding focus slot 5 -> dismiss restores slot 5.
        assert_eq!(wh.toggle_island(Some(5), 1, false), None);
        assert!(wh.hub.island.expanded);
        // F-02: Island contains checks expanded bounds strictly.
        assert!(wh.island_contains(640.0, 62.0, 1280.0));
        assert_eq!(wh.dismiss_island(1, false), Some(5));
        // F-03: Paused timer stays in island & preserves pinned flag across ticks.
        wh.dispatch_widget_action("012-clock", "timer_toggle", None, 1, false);
        wh.hub.island.pin("activity:clock-timer", true);
        wh.dispatch_widget_action("012-clock", "timer_toggle", None, 1, false);
        let t_item = wh
            .hub
            .island
            .items
            .iter()
            .find(|i| i.id == "activity:clock-timer")
            .expect("paused timer must remain in island");
        assert!(t_item.paused);
        assert!(t_item.pinned);
        // Occlude all widgets by a full-viewport window -> tick subscriptions drop to 0.
        let cover = [iced::Rectangle::new(iced::Point::ORIGIN, Size::new(1280.0, 800.0))];
        wh.sync_context(1, true, &cover, &grid.metrics, 1.0, &grid, false);
        assert_eq!(wh.hub.active_subscription_count(), 0);
        // Workspace 2 hides workspace-1 widgets cleanly (`widget_rects` empty!).
        wh.sync_context(2, true, &[], &grid.metrics, 1.0, &grid, false);
        assert!(wh.widget_rects(&grid.metrics, 1.0, &grid).is_empty());
        // Uncover on workspace 1 + flip theme -> all 4 resubscribe with fresh rev!
        wh.sync_context(1, false, &[], &grid.metrics, 1.0, &grid, false);
        assert_eq!(wh.hub.active_subscription_count(), 4);
        // Z-order hit-testing parity: uncovered hits Todo toggle, occluded returns None,
        // blank double-click opens window, disconnected click retries.
        let rects = wh.widget_rects(&grid.metrics, 1.0, &grid);
        let (_, todo_rect) = rects.iter().find(|(id, _)| id == "013-todo").unwrap();
        assert!(matches!(
            wh.hit_widget_button(todo_rect.x + 24.0, todo_rect.y + 44.0, &grid.metrics, 1.0, &grid, &[]),
            Some(desktop_widgets_host::WidgetHit::Action(ref a, ref act, _))
                if a == "013-todo" && act == "toggle_done"
        ));
        assert!(wh
            .hit_widget_button(
                todo_rect.x + 24.0,
                todo_rect.y + 44.0,
                &grid.metrics,
                1.0,
                &grid,
                &cover,
            )
            .is_none());
        let (_, clk_rect) = rects.iter().find(|(id, _)| id == "012-clock").unwrap();
        assert!(matches!(
            wh.hit_widget_button(clk_rect.x + 20.0, clk_rect.y + 90.0, &grid.metrics, 1.0, &grid, &[]),
            Some(desktop_widgets_host::WidgetHit::BlankConsumed(ref a)) if a == "012-clock"
        ));
        assert!(matches!(
            wh.hit_widget_button(clk_rect.x + 20.0, clk_rect.y + 90.0, &grid.metrics, 1.0, &grid, &[]),
            Some(desktop_widgets_host::WidgetHit::Open(ref a)) if a == "012-clock"
        ));
        wh.set_disconnected("012-clock", true, 1, false);
        assert!(matches!(
            wh.hit_widget_button(clk_rect.x + 20.0, clk_rect.y + 70.0, &grid.metrics, 1.0, &grid, &[]),
            Some(desktop_widgets_host::WidgetHit::Retry(ref a)) if a == "012-clock"
        ));
        // F-03: Copy active island activity to grid.
        let k1 = grid.active_key(1, "");
        grid.doc.ensure_sheet(&k1, None);
        assert_eq!(
            wh.copy_active_island_to_grid_live(&mut grid, 1, "", false),
            crate::ui::desktop_widgets::CopyToGridResult::Copied
        );
    }

    #[test]
    fn grid_state_live_surface_drag_ghost_showcases_and_context_sync() {
        let tmp = tempfile::tempdir().unwrap();
        let desktop_dir = tmp.path().join("Desktop");
        let docs_dir = tmp.path().join("Docs");
        std::fs::create_dir_all(&desktop_dir).unwrap();
        std::fs::create_dir_all(&docs_dir).unwrap();
        std::fs::write(docs_dir.join("readme.md"), b"hello").unwrap();

        let mut grid = DesktopGridState::for_test(Size::new(1280.0, 800.0));
        grid.store = Some(crate::ui::desktop_layout::LayoutStore::new(
            tmp.path().join("desktop-layout.json"),
        ));
        grid.doc = crate::ui::desktop_layout::DesktopLayoutDoc::default();
        let k1 = grid.active_key(1, "");
        grid.doc.ensure_sheet(&k1, None);
        let oid_a = "shortcut:011-calculator".to_string();
        grid.doc.objects.insert(
            oid_a.clone(),
            crate::ui::desktop_layout::DesktopObject {
                id: oid_a.clone(),
                kind: crate::ui::desktop_layout::ObjectKind::Shortcut,
                source_ref: "011-calculator".into(),
                instance_id: "i1".into(),
                config: crate::ui::desktop_layout::ObjectConfig {
                    title: "Calc".into(),
                    bounds: crate::ui::desktop_layout::SpanBounds::shortcut(),
                    ..Default::default()
                },
                grant_ref: None,
                all_workspaces: false,
            },
        );
        grid.doc
            .sheets
            .get_mut(&k1.encode())
            .unwrap()
            .placements
            .push(crate::ui::desktop_layout::Placement {
                object_id: oid_a.clone(),
                col: 0,
                row: 0,
                w: 1,
                h: 1,
                locked: false,
                collapsed: false,
            });
        grid.refresh_adapted(1, "");

        // F-01: surface cells consume self.grid directly.
        let (icons, cells, _, _, _, _, _) = grid.build_surface_cells(&[]);
        assert_eq!(icons.len(), 1);
        assert_eq!(icons[0].id, "011-calculator");
        assert!(cells.iter().any(|c| !c.spacer && c.id == "011-calculator"));

        // F-02: live PointerMoved 6px gate -> 5px no ghost, 6px+ spawns drag_preview.
        grid.enter_edit(1, "", false);
        let origin_x = grid.metrics.origin_x + 40.0;
        let origin_y = grid.metrics.origin_y + 36.0;
        grid.begin_drag("011-calculator".into(), origin_x, origin_y);
        assert!(!grid.update_drag_pointer(origin_x + 5.0, origin_y, 1, "", false));
        assert!(grid.drag_preview.is_none());
        assert!(grid.update_drag_pointer(origin_x + 90.0, origin_y, 1, "", false));
        assert!(grid.drag_preview.is_some());
        assert!(grid.overlay_view().is_some());
        assert!(grid.drop_at("011-calculator", origin_x + 90.0, origin_y, 1, "", false));
        grid.commit_edit(1, "", false);
        assert!(grid.doc.revision >= 1);

        // F-02: remove shortcut reference updates grid without writing legacy storage.
        grid.remove_shortcut_reference("011-calculator", 1, "", false);
        let (icons_after, _, _, _, _, hidden_csv, _) = grid.build_surface_cells(&[]);
        assert!(icons_after.is_empty());
        assert_eq!(hidden_csv, "011-calculator");
        grid.reset_hidden_shortcuts(&[], 1, "", false);
        let (icons_restored, _, _, _, _, _, _) = grid.build_surface_cells(&[]);
        assert_eq!(icons_restored.len(), 1);

        // F-03: live AppShowcase + FolderShowcase (Seam B) + revoke.
        let sc = grid
            .create_app_showcase_live(
                "Tools",
                vec!["012-clock".into(), "013-todo".into()],
                2,
                0,
                4,
                4,
                1,
                "",
                false,
            )
            .expect("create showcase");
        assert!(grid.desktop_objects_view(&[], true).is_some());
        assert!(grid.dissolve_showcase_live(&sc, 1, "", false));
        let folder_oid = grid
            .attach_folder_showcase_live(
                "g-docs",
                &docs_dir,
                &desktop_dir,
                "Docs",
                4,
                0,
                4,
                2,
                1,
                "",
                false,
            )
            .expect("attach folder");
        assert_eq!(folder_oid, "folder:g-docs");
        assert!(grid.desktop_objects_view(&[], true).is_some());
        assert!(grid.revoke_folder_grant_live("g-docs", 1, "", false));
        assert_eq!(
            grid.doc.folder_grants.get("g-docs").unwrap().status,
            crate::ui::desktop_layout::FolderGrantStatus::Revoked
        );

        // F-04: sync_context inherits sheet once for workspace 2 / wallpaper B.
        grid.sync_context(2, "/wp/b.png", false);
        assert_eq!(grid.active_ws, 2);
        assert_eq!(grid.active_wallpaper, "/wp/b.png");
        assert!(!grid.adapted.visible.is_empty());

        // R2-01: resize viewport (new output_profile) -> enter_edit preserves
        // items via LayoutKey::decode fallback, and cancel_edit leaves
        // `grid.doc.sheets` strictly unmodified.
        let sheets_before = grid.doc.sheets.len();
        let visible_before = grid.adapted.visible.len();
        grid.sync_viewport(Size::new(1100.0, 700.0), 1.0, 2, "/wp/b.png");
        assert_eq!(grid.adapted.visible.len() + grid.adapted.staged.len(), visible_before);
        grid.enter_edit(2, "/wp/b.png", false);
        assert_eq!(grid.adapted.visible.len() + grid.adapted.staged.len(), visible_before);
        assert_eq!(grid.doc.sheets.len(), sheets_before);
        grid.cancel_edit(2, "/wp/b.png", false);
        assert_eq!(grid.doc.sheets.len(), sheets_before);
        assert_eq!(grid.adapted.visible.len() + grid.adapted.staged.len(), visible_before);
        // Context sync on resized output also preserves all objects.
        grid.sync_context(2, "/wp/b.png", false);
        assert_eq!(grid.adapted.visible.len() + grid.adapted.staged.len(), visible_before);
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

    #[test]
    fn r2_island_shortcuts_do_not_hijack_workspace_keys_and_widget_drag_clears_release() {
        use iced::keyboard::{key::Named, Key, Modifiers};
        let mut island = crate::ui::desktop_widgets::ActivityIslandState::default();
        island.upsert(crate::ui::desktop_widgets::ActivityItem {
            id: "activity:music".into(),
            task_identity: crate::ui::desktop_widgets::TaskActivityIdentity {
                provider_id: "020-music-player".into(),
                task_id: "m1".into(),
            },
            kind: crate::ui::desktop_widgets::ActivityKind::Media,
            title: "Track".into(),
            subtitle: "Artist".into(),
            progress_pct: Some(25),
            pinned: false,
            paused: false,
            private_title: false,
            authorized_on_lockscreen: true,
            actions: Vec::new(),
            updated_rev: 1,
        });

        // Collapsed & unfocused: Alt+ArrowRight must NOT be intercepted.
        assert_eq!(
            island_shortcut_action(&Key::Named(Named::ArrowRight), Modifiers::ALT, &island),
            None
        );
        // Expanded: Ctrl+Alt+ArrowRight & Ctrl+Alt+Shift+ArrowRight (PLAN-117 workspace
        // switching / cross-workspace move) MUST NOT be hijacked!
        island.set_expanded(true, None);
        assert_eq!(
            island_shortcut_action(
                &Key::Named(Named::ArrowRight),
                Modifiers::CTRL | Modifiers::ALT,
                &island
            ),
            None
        );
        assert_eq!(
            island_shortcut_action(
                &Key::Named(Named::ArrowLeft),
                Modifiers::CTRL | Modifiers::ALT | Modifiers::SHIFT,
                &island
            ),
            None
        );
        // Pure Alt+ArrowRight while expanded & non-empty cycles island.
        assert_eq!(
            island_shortcut_action(&Key::Named(Named::ArrowRight), Modifiers::ALT, &island),
            Some(IslandShortcut::CycleForward)
        );
        assert_eq!(
            island_shortcut_action(&Key::Named(Named::ArrowLeft), Modifiers::ALT, &island),
            Some(IslandShortcut::CycleBackward)
        );
        // Pure Alt+I toggles island; Ctrl+Alt+I is ignored.
        assert_eq!(
            island_shortcut_action(&Key::Character("i".into()), Modifiers::ALT, &island),
            Some(IslandShortcut::Toggle)
        );
        assert_eq!(
            island_shortcut_action(
                &Key::Character("i".into()),
                Modifiers::CTRL | Modifiers::ALT,
                &island
            ),
            None
        );
        // R2-02: Widget drag consume_release -> take_release leaves pending_releases empty.
        let mut state = DesktopHostState::boot(DesktopOptions::default());
        state.ws.consume_release(MouseButton::Left);
        assert!(state.ws.take_release(MouseButton::Left));
        assert!(!state.ws.take_release(MouseButton::Left));
    }

    #[test]
    fn ux04_host_tiling_snap_grab_restore_workspace_lifecycle_and_taskbar_toggle() {
        let mut host = DesktopHostState::test_host();
        host.test_app(1, "011-calculator");
        host.test_app(2, "015-notes");
        host.test_app(3, "012-clock");

        // Apply real grid layout -> all 3 windows repositioned non-overlapping inside area
        host.apply_workspace_layout("grid");
        assert_eq!(host.layout, "grid");
        let r1 = host.win(1).unwrap().rect;
        let r2 = host.win(2).unwrap().rect;
        assert!(r1.x + r1.width <= r2.x + 1.0 || r1.y + r1.height <= r2.y + 1.0);

        // Apply master-stack -> master wider than stack
        host.apply_workspace_layout("master-stack");
        assert_eq!(host.layout, "master-stack");
        let m = host.win(1).unwrap().rect;
        let s = host.win(2).unwrap().rect;
        assert!(m.width > s.width);

        // Restore free layout recovers floating rects
        host.apply_workspace_layout("free");
        assert_eq!(host.layout, "free");

        // Edge snap left/right & taskbar click-front-minimizes
        host.snap_slot(1, "left");
        assert_eq!(host.win(1).unwrap().rect.width, 640.0);
        host.raise_slot(1);
        assert_eq!(host.focus_slot(), Some(1));
        host.focus_or_toggle_taskbar_slot(1);
        assert!(host.win(1).unwrap().minimized);
        host.focus_or_toggle_taskbar_slot(1);
        assert!(!host.win(1).unwrap().minimized);

        // Workspace template, rename, duplicate (no window clone!), pin-all-workspaces, safe delete
        host.create_workspace_template(
            crate::ui::desktop_ux04::WorkspaceTemplate::Work,
            Some("工作现场"),
        );
        assert_eq!(host.ws.count, 2);
        host.pin_slot_all_workspaces(1, true);
        host.select_workspace(2, false);
        assert!(host.spawned.iter().find(|a| a.record.slot == Some(1)).unwrap().visible(&host.ws));
        host.duplicate_workspace(2);
        assert_eq!(host.ws.count, 3);
        assert_eq!(host.spawned.len(), 3); // duplicate NEVER cloned windows!
        host.move_slot(2, 2);
        // F-01: Non-empty workspace delete requires explicit confirm or cancel!
        let plan = host.request_delete_workspace(2);
        assert!(matches!(
            plan,
            crate::ui::desktop_ux04::DeleteWorkspacePlan::ConfirmMigrate { workspace_id: 2, .. }
        ));
        assert!(host.cancel_delete_workspace());
        assert_eq!(host.ws.count, 3);
        let _ = host.request_delete_workspace(2);
        assert!(host.confirm_delete_workspace());
        assert_eq!(host.ws.count, 2);
        assert!(host.spawned.iter().any(|a| a.record.slot == Some(2) && a.workspace != 2));
    }

    #[test]
    fn r2_non_contiguous_ws_maximized_dblclick_grab_restore_and_switcher_guards() {
        // F-01: Non-contiguous persisted workspace `[id=3]` boots cleanly to `ws.current == 3`
        let mut reg = crate::ui::desktop_ux04::WorkspaceRegistry::open(None);
        let _w2 = reg.create_workspace(crate::ui::desktop_ux04::WorkspaceTemplate::Blank, None);
        let w3 = reg.create_workspace(crate::ui::desktop_ux04::WorkspaceTemplate::Work, Some("专注区"));
        assert_eq!(w3, 3);
        let _ = reg.plan_delete(1, &[]);
        let _ = reg.plan_delete(2, &[]);
        reg.doc.active_workspace_id = 3;
        let ws = Workspaces::from_registry(reg);
        assert_eq!(ws.current, 3);
        assert_eq!(ws.count, 1);
        assert_eq!(ws.entries()[0].id, 3);
        assert_eq!(ws.entries()[0].name, "专注区");

        // F-02: Minimized windows stay in `window_mru`, `all_workspaces` confirms across ws,
        // stale generation rejected, unsaved close blocked, trusted modal blocks focus!
        let mut host = DesktopHostState::test_host();
        host.test_app(1, "015-notes");
        host.test_app(2, "011-calculator");
        host.minimize_slot(1);
        assert!(host.window_mru().iter().any(|w| w.wid == "1"));
        host.create_workspace_template(crate::ui::desktop_ux04::WorkspaceTemplate::Blank, None);
        host.pin_slot_all_workspaces(2, true);
        host.select_workspace(2, false);
        assert!(host.window_mru().iter().any(|w| w.wid == "2"));
        // Stale generation confirm rejected:
        host.ws.switcher = Some(crate::ui::shell_projection::SwitcherSnapshot {
            visible: true,
            hosted: true,
            mru_wids: vec!["2".into()],
            mru_titles: vec!["Calc".into()],
            mru_icons: vec!["calc".into()],
            mru_thumbs: vec![String::new()],
            wm_mru: Vec::new(),
            events: Vec::new(),
        });
        host.ws.switcher_gens.insert(2, 999); // stale gen != actual
        host.finish_switcher(Some(2));
        // Unsaved close blocked until confirmed:
        host.spawned.iter_mut().find(|s| s.record.slot == Some(1)).unwrap().unsaved = true;
        assert!(!host.close_slot_checked(1, false));
        assert!(host.spawned.iter().find(|s| s.record.slot == Some(1)).unwrap().available());
        assert!(host.close_slot_checked(1, true));

        // F-03: Maximized titlebar press at 0px does NOT shrink; double-click restores cleanly;
        // >= 6px drag triggers grab-point restore; `cancel_capture` clears `snap_preview`!
        let mut h3 = DesktopHostState::test_host();
        h3.test_app(1, "011-calculator");
        let orig = h3.win(1).unwrap().rect;
        h3.snap_slot(1, "max");
        let max_rect = h3.win(1).unwrap().rect;
        assert!(max_rect.width > orig.width);
        // Click 1 at 0px movement: must stay maximized!
        h3.cursor = (max_rect.x + 200.0, max_rect.y + 12.0);
        assert!(h3.pointer(Some((MouseButton::Left, true))));
        assert_eq!(h3.win(1).unwrap().rect.width, max_rect.width);
        assert!(h3.pointer(Some((MouseButton::Left, false))));
        assert_eq!(h3.win(1).unwrap().rect.width, max_rect.width);
        // Click 2 within 450ms (double-click): cleanly restores original rect!
        assert!(h3.pointer(Some((MouseButton::Left, true))));
        assert_eq!(h3.win(1).unwrap().rect.width, orig.width);
        assert!(h3.pointer(Some((MouseButton::Left, false))));
        // Re-maximize then drag >= 6px -> grab-point restore!
        h3.snap_slot(1, "max");
        h3.last_title_click = None;
        h3.cursor = (max_rect.x + 640.0, max_rect.y + 12.0);
        assert!(h3.pointer(Some((MouseButton::Left, true))));
        assert_eq!(h3.win(1).unwrap().rect.width, max_rect.width);
        h3.cursor = (max_rect.x + 660.0, max_rect.y + 20.0);
        assert!(h3.pointer(None));
        assert_eq!(h3.win(1).unwrap().rect.width, orig.width);
        // cancel_capture clears snap_preview!
        h3.snap_preview = Some(crate::ui::desktop_ux04::SnapZone::LeftHalf);
        h3.cancel_capture();
        assert!(h3.snap_preview.is_none());
    }

    #[test]
    fn map_window_dnd_event_forwards_hover_drop_and_cancel() {
        let p = std::path::PathBuf::from("/tmp/中文 甲.md");
        assert!(matches!(
            map_window_dnd_event(iced::window::Event::FileHovered(p.clone())),
            Some(DesktopHostMsg::FileHovered(got)) if got == p
        ));
        assert!(matches!(
            map_window_dnd_event(iced::window::Event::FileDropped(p.clone())),
            Some(DesktopHostMsg::FileDropped(got)) if got == p
        ));
        assert!(matches!(
            map_window_dnd_event(iced::window::Event::FilesHoveredLeft),
            Some(DesktopHostMsg::FilesHoveredLeft)
        ));
        assert!(map_window_dnd_event(iced::window::Event::Focused).is_none());
    }

    #[test]
    fn ux05_host_acs_task_island_sync_grants_requery_and_zero_cancel_on_clear() {
        use crate::ui::desktop_notifications::{
            AcsActionGrant, AcsTaskEvent, AcsTaskState, ReminderProviderStatus,
            ReminderTriggerReceipt,
        };
        let mut h = DesktopHostState::test_host();
        let now = chrono::Utc::now().timestamp().max(0) as u64;

        // 1. Ingest same local task_id "t-1" for auto-get & auto-man -> 2 distinct island items!
        let nid_get = h
            .ingest_acs_task_update(AcsTaskEvent {
                provider_id: "auto-get".into(),
                task_id: "t-1".into(),
                principal: "auto-get-center".into(),
                service_instance_id: "inst-get".into(),
                title: "model.gguf".into(),
                state: AcsTaskState::Running,
                progress_pct: 50,
                event_seq: 1,
                workspace_id: 1,
                doc_ref: None,
                detail: "3 MB/s".into(),
                epoch_s: now,
            })
            .unwrap()
            .unwrap();
        let _nid_man = h
            .ingest_acs_task_update(AcsTaskEvent {
                provider_id: "auto-man".into(),
                task_id: "t-1".into(),
                principal: "auto-man-ui".into(),
                service_instance_id: "inst-man".into(),
                title: "notes@1.0".into(),
                state: AcsTaskState::Running,
                progress_pct: 20,
                event_seq: 1,
                workspace_id: 1,
                doc_ref: None,
                detail: "installing".into(),
                epoch_s: now,
            })
            .unwrap()
            .unwrap();
        assert_eq!(h.widgets_host.hub.island.items.len(), 2);

        // 2. Without grant, dispatch_notification_action denies cancel with visible panel_notice!
        let denied = h.dispatch_notification_action(nid_get, "cancel", false, false);
        assert_eq!(denied, "denied:permission_denied");
        assert!(h
            .notifications
            .panel_notice
            .as_deref()
            .unwrap_or("")
            .contains("permission_denied"));

        // 3. Grant pause & cancel -> cancel asks confirmation first; lost receipt triggers requery!
        h.set_acs_grant(AcsActionGrant {
            principal: "auto-get-center".into(),
            provider_id: "auto-get".into(),
            service_instance_id: "inst-get".into(),
            allowed_actions: ["pause".into(), "cancel".into()].into_iter().collect(),
            grant_rev: 1,
            expires_epoch_s: now + 3600,
            requires_confirmation: false,
        });
        assert_eq!(
            h.dispatch_notification_action(nid_get, "cancel", false, false),
            "confirmation_required"
        );
        assert_eq!(
            h.dispatch_notification_action(nid_get, "pause", true, true),
            "pending_requery"
        );
        assert_eq!(h.notifications.acs_requery_invocations, 1);

        // 4. Clearing notifications NEVER cancels tasks!
        let _ = h.notifications.clear_filtered_snapshot(now + 1);
        assert_eq!(h.notifications.acs_cancel_invocations, 0);

        // 5. External reminder consumption + action forwarding via live host method.
        h.notifications
            .set_reminder_provider_status("012-clock", ReminderProviderStatus::Delivered);
        let rem_id = h
            .consume_external_reminder(ReminderTriggerReceipt {
                provider_id: "012-clock".into(),
                object_id: "alarm-1".into(),
                object_rev: 1,
                trigger_epoch_s: now,
                title: "Alarm".into(),
                body: "07:00".into(),
                workspace_id: 1,
                doc_ref: None,
                timezone_offset_min: 480,
                wakeup_catchup: false,
                object_deleted: false,
                expired: false,
                received_epoch_s: now,
            })
            .unwrap()
            .unwrap();
        assert_eq!(
            h.dispatch_notification_action(rem_id, "snooze_10m", false, false),
            "reminder_forwarded:012-clock"
        );
    }

    #[test]
    fn ux05_host_banner_hover_pause_dnd_summary_and_missing_source_notice() {
        use crate::ui::desktop_notifications::{
            NotificationCenterHost, NotificationGroup, NotificationKind, WorkspaceDndPref,
        };
        let mut h = DesktopHostState::test_host();
        let now = chrono::Utc::now().timestamp().max(0) as u64;

        // Legacy no-source item click populates visible active_banner & panel_notice!
        let legacy_id = h
            .notifications
            .push_notification(
                NotificationGroup::Recent,
                NotificationKind::Info,
                "Legacy".into(),
                "旧记录".into(),
                String::new(),
                None,
                None,
                1,
                String::new(),
                None,
                None,
                vec![],
                true,
                false,
                1,
                now,
                None,
                None,
            )
            .unwrap();
        h.notifications.active_banner = None;
        h.open_notification_item(legacy_id);
        let banner = h
            .notifications
            .active_banner
            .as_ref()
            .expect("missing-source click must surface visible banner explanation");
        assert!(banner.msg.contains("无可用来源应用"));

        // Hovering inside banner_rect pauses TTL so 6s tick does not expire banner.
        let (bx, by, _, _) = NotificationCenterHost::banner_rect(h.viewport.width);
        assert!(h.notifications.banner_contains(bx + 10.0, by + 10.0, h.viewport.width));
        h.notifications.set_privacy_flag("banner_hovered", true, 1);
        assert!(!h.notifications.tick_banner(6_000));
        assert!(h.notifications.active_banner.is_some());
        h.notifications.set_privacy_flag("banner_hovered", false, 1);
        assert!(h.notifications.tick_banner(6_000));
        assert!(h.notifications.active_banner.is_none());

        // Workspace DND suppresses banner & exiting DND produces visible summary banner.
        h.notifications.set_workspace_dnd(1, WorkspaceDndPref::Dnd);
        let _ = h.notifications.push_notification(
            NotificationGroup::Recent,
            NotificationKind::Info,
            "Chat".into(),
            "hello".into(),
            "017-chat".into(),
            None,
            None,
            1,
            "s".into(),
            None,
            None,
            vec![],
            false,
            false,
            1,
            now + 1,
            None,
            None,
        );
        assert!(h.notifications.active_banner.is_none());
        h.notifications.set_workspace_dnd(1, WorkspaceDndPref::Default);
        let sum_banner = h
            .notifications
            .active_banner
            .as_ref()
            .expect("exiting DND must display summary banner");
        assert!(sum_banner.msg.contains("免打扰期间收到 1 条通知"));
    }

    #[test]
    fn ux05_host_keyboard_selection_tab_action_and_snapshot_projection() {
        use crate::ui::desktop_notifications::{
            AcsActionGrant, AcsTaskEvent, AcsTaskState, NotificationGroup, NotificationKind,
        };
        let mut h = DesktopHostState::test_host();
        let now = chrono::Utc::now().timestamp().max(0) as u64;
        h.set_acs_grant(AcsActionGrant {
            principal: "auto-get-center".into(),
            provider_id: "auto-get".into(),
            service_instance_id: "inst-1".into(),
            allowed_actions: ["pause".into(), "cancel".into()].into_iter().collect(),
            grant_rev: 1,
            expires_epoch_s: now + 3600,
            requires_confirmation: false,
        });
        let tid = h
            .ingest_acs_task_update(AcsTaskEvent {
                provider_id: "auto-get".into(),
                task_id: "dl-1".into(),
                principal: "auto-get-center".into(),
                service_instance_id: "inst-1".into(),
                title: "iso".into(),
                state: AcsTaskState::Running,
                progress_pct: 30,
                event_seq: 1,
                workspace_id: 1,
                doc_ref: None,
                detail: String::new(),
                epoch_s: now,
            })
            .unwrap()
            .unwrap();
        let rid = h
            .notifications
            .push_notification(
                NotificationGroup::Recent,
                NotificationKind::Info,
                "Music".into(),
                "empty".into(),
                "020-music-player".into(),
                None,
                None,
                1,
                "m".into(),
                None,
                None,
                vec![],
                false,
                false,
                1,
                now + 1,
                None,
                None,
            )
            .unwrap();

        // Snapshot projects selected_id, up to 2 valid actions, and Tab focus slot!
        let snap1 = h.notifications.build_notes_snapshot(true, 400, now + 2);
        assert_eq!(snap1.note_selected_id, tid.to_string());
        assert_eq!(snap1.note_act1_ids[0], "pause");
        assert_eq!(snap1.note_act2_ids[0], "cancel");
        assert_eq!(snap1.note_focused_action, "");

        let tab1 = h.notifications.cycle_selected_action(now + 2);
        assert_eq!(tab1, Some((tid, "pause".into())));
        let snap2 = h.notifications.build_notes_snapshot(true, 400, now + 2);
        assert_eq!(snap2.note_focused_action, "1");

        // ArrowDown moves selection to second row and resets focused action.
        assert_eq!(h.notifications.move_selection(1, now + 2), Some(rid));
        let snap3 = h.notifications.build_notes_snapshot(true, 400, now + 2);
        assert_eq!(snap3.note_selected_id, rid.to_string());
        assert_eq!(snap3.note_focused_action, "");
    }

    #[test]
    fn tray_toggle_clock_input_cycle_and_focus_restore() {
        let mut h = DesktopHostState::test_host();
        h.test_app(1, "011-calculator");
        h.raise_slot(1);
        assert_eq!(h.focus_slot(), Some(1));
        assert_eq!(h.tray.ime.scheme.short_label(), "US");
        // SD-01 §1: bluetooth capability MUST be present alongside the 6 other capabilities (7 total).
        assert!(h.tray.capabilities.contains_key("bluetooth"));
        assert_eq!(h.tray.capabilities.len(), 7);

        // F-02: Under HostEmbeddedLinux with fcitx5_available == false (ReadOnly),
        // TrayInputCycle MUST NOT fabricate US -> 拼!
        let _ = h.update(DesktopHostMsg::TrayInputCycle);
        assert_eq!(h.tray.ime.scheme.short_label(), "US");
        assert!(h.tray.last_status_notice.as_deref().unwrap_or("").contains("只读"));

        // F-01: Under ReadOnly / Unavailable audio, TrayToggleMute MUST NOT mutate muted state!
        let before_muted = h.tray.audio.muted;
        let _ = h.update(DesktopHostMsg::TrayToggleMute);
        assert_eq!(h.tray.audio.muted, before_muted);

        // When AunixStandalone (Controllable), both input cycle and audio toggle succeed honestly!
        h.tray.session_mode = crate::ui::desktop_tray::SessionMode::AunixStandalone;
        h.tray.audio.service_online = true;
        h.tray.rebuild_capability_matrix();
        let _ = h.update(DesktopHostMsg::TrayInputCycle);
        assert_eq!(h.tray.ime.scheme.short_label(), "拼");
        let _ = h.update(DesktopHostMsg::TrayToggleMute);
        assert_eq!(h.tray.audio.muted, !before_muted);

        // Open control center captures focus; ArrowDown navigates; Escape / dismiss restores focus to slot 1!
        h.pre_tray_focus = h.focus_slot();
        h.tray.panel_open = true;
        assert!(h.has_panel());
        let _ = h.update(DesktopHostMsg::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown),
            modified_key: iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown),
            physical_key: iced::keyboard::key::Physical::Code(
                iced::keyboard::key::Code::ArrowDown,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        }));
        assert_eq!(h.tray.selected_section, 1);
        h.dismiss_panel();
        assert!(!h.tray.panel_open);
        assert_eq!(h.focus_slot(), Some(1));

        // F-03: Clock popover open MUST NOT process ArrowDown (selected_section stays 1),
        // and clicking above the compact clock card dismisses & restores focus!
        h.pre_tray_focus = h.focus_slot();
        h.tray.clock_popover_open = true;
        let _ = h.update(DesktopHostMsg::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown),
            modified_key: iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown),
            physical_key: iced::keyboard::key::Physical::Code(
                iced::keyboard::key::Code::ArrowDown,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        }));
        assert_eq!(h.tray.selected_section, 1);
        // Point right above the compact clock card (y = 580 on 800px screen) is OUTSIDE!
        assert!(!h.tray_card_contains(1100.0, 580.0));
        h.cursor = (1100.0, 580.0);
        let _ = h.update(DesktopHostMsg::PointerPressed(MouseButton::Left));
        assert!(!h.tray.clock_popover_open);
        assert_eq!(h.focus_slot(), Some(1));

        // F-03: Bidirectional privacy & lockscreen cross-sync across Tray + PLAN-121 + PLAN-119!
        h.sync_privacy_flag_across_surfaces("share", true);
        assert!(h.tray.privacy_consumers.iter().any(|c| c.kind == "screen_share"));
        assert!(h.notifications.privacy.screen_sharing);
        assert!(h.widgets_host.hub.island.flags.screen_sharing);
        let _ = h.update(DesktopHostMsg::TrayPrivacyStop("screen_share".into()));
        assert!(h.tray.privacy_consumers.is_empty());
        assert!(!h.notifications.privacy.screen_sharing);
        assert!(!h.widgets_host.hub.island.flags.screen_sharing);

        // Lockscreen sync cancels active IME composition and closes panels!
        let _ = h.tray.ime.process_key(1, "n");
        assert!(!h.tray.ime.preedit.is_empty());
        h.tray.panel_open = true;
        h.sync_privacy_flag_across_surfaces("lock", true);
        assert!(h.tray.lockscreen.locked);
        assert!(!h.tray.panel_open);
        assert!(h.tray.ime.preedit.is_empty());
        assert!(h.notifications.privacy.locked);
        assert!(h.widgets_host.hub.island.flags.locked);
    }

    #[test]
    fn ux07_variant_trial_confirm_timeout_safe_hotkey_preserves_windows_and_theme() {
        let mut h = DesktopHostState::test_host();
        h.config.dark_theme = true;
        h.test_app(1, "011-calculator");
        h.raise_slot(1);
        assert_eq!(
            h.variants.active_variant_id(),
            crate::ui::desktop_variants::BUILTIN_SAFE_VARIANT_ID
        );

        // Start trial of split_top_bar_dock: work area reserves top bar (46px) & bottom dock (60px),
        // while existing 011-calculator window and dark theme stay intact!
        let _ = h.update(DesktopHostMsg::VariantStartTrial(
            crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID.into(),
        ));
        assert_eq!(
            h.variants.active_variant_id(),
            crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID
        );
        assert!(h.variants.state.pending_trial.is_some());
        assert_eq!(h.window_area().y, 68.0);
        assert_eq!(h.grid.insets.bar_top, 68.0);
        assert!(h.spawned[0].window.as_ref().unwrap().rect.y >= 68.0);
        assert!(h.spawned[0].window.as_ref().unwrap().rect.height >= 400.0);
        // F-01: Top-center trial banner hit guard prevents click-through to underlying desktop widgets!
        assert!(h.variant_banner_contains(640.0, 90.0));
        // F-01: In split_top_bar_dock, tray control center anchors at TOP-RIGHT (y ~ 120), not bottom!
        h.tray.panel_open = true;
        assert!(h.tray_card_contains(1100.0, 140.0));
        assert!(!h.tray_card_contains(1100.0, 680.0));
        h.tray.panel_open = false;
        assert!(h.config.dark_theme);
        assert_eq!(h.spawned.len(), 1);
        assert_eq!(h.focus_slot(), Some(1));

        // Confirm locks in split_top_bar_dock as active & last_good!
        let _ = h.update(DesktopHostMsg::VariantConfirm);
        assert!(h.variants.state.pending_trial.is_none());
        assert_eq!(
            h.variants.state.last_good_variant_id,
            crate::ui::desktop_variants::BUILTIN_SPLIT_VARIANT_ID
        );

        // Unbindable recovery shortcut (Ctrl+Alt+Shift+R) enters safe mode immediately
        // without killing 011-calculator or clearing focus!
        let _ = h.update(DesktopHostMsg::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Character("r".into()),
            modified_key: iced::keyboard::Key::Character("R".into()),
            physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::KeyR),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::CTRL
                | iced::keyboard::Modifiers::ALT
                | iced::keyboard::Modifiers::SHIFT,
            text: None,
            repeat: false,
        }));
        assert!(h.variants.state.safe_mode);
        assert_eq!(
            h.variants.active_variant_id(),
            crate::ui::desktop_variants::BUILTIN_SAFE_VARIANT_ID
        );
        assert_eq!(h.spawned.len(), 1);
        assert_eq!(h.focus_slot(), Some(1));
    }
}
