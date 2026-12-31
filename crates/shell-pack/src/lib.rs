// Auto-generated from Auto language by a2rust-ui（shell pack 无窗组件库）
// DO NOT EDIT - changes will be overwritten
// PLAN-036 T-02（D7 定案）：源 = auto-os/shell 五件（入库产物——freshness
// 门 `test_shell_pack_lib_freshness` 对拍钉住；pack 改动后跑 regen_shell_pack
//（#[ignore] 测试）重生成 + 提交）。
#![allow(dead_code, non_snake_case, non_camel_case_types, unused_imports, unused_variables, unused_mut, clippy::all)]

use auto_ui_runtime::ui::{Component, View};
use auto_ui_runtime::ui::desktop_protocol::shell_client::{FaceProjector, ShellStateAccess, ShellSurface};

#[allow(dead_code)]
trait __AtNumValue {
    fn __at_num_value(&self) -> i32;
}
impl __AtNumValue for serde_json::Value {
    fn __at_num_value(&self) -> i32 {
        match self {
            Self::String(text) => text.__at_num_value(),
            _ => self.as_i64().unwrap_or(0) as i32,
        }
    }
}
impl __AtNumValue for i32 {
    fn __at_num_value(&self) -> i32 { *self }
}
impl __AtNumValue for i64 {
    fn __at_num_value(&self) -> i32 { *self as i32 }
}
impl __AtNumValue for u32 {
    fn __at_num_value(&self) -> i32 { *self as i32 }
}
impl __AtNumValue for u64 {
    fn __at_num_value(&self) -> i32 { *self as i32 }
}
impl __AtNumValue for f32 {
    fn __at_num_value(&self) -> i32 { *self as i32 }
}
impl __AtNumValue for f64 {
    fn __at_num_value(&self) -> i32 { *self as i32 }
}
impl __AtNumValue for bool {
    fn __at_num_value(&self) -> i32 { *self as i32 }
}
impl __AtNumValue for str {
    fn __at_num_value(&self) -> i32 { self.parse().unwrap_or(0) }
}
impl __AtNumValue for String {
    fn __at_num_value(&self) -> i32 { self.parse().unwrap_or(0) }
}
impl<T: __AtNumValue + ?Sized> __AtNumValue for &T {
    fn __at_num_value(&self) -> i32 { (**self).__at_num_value() }
}
#[allow(dead_code)]
fn __at_num<T: __AtNumValue + ?Sized>(v: &T) -> i32 {
    v.__at_num_value()
}
trait __AtLength { fn __len(&self) -> i32; }
impl<T> __AtLength for Vec<T> { fn __len(&self) -> i32 { self.len() as i32 } }
impl __AtLength for String { fn __len(&self) -> i32 { self.chars().count() as i32 } }
impl __AtLength for str { fn __len(&self) -> i32 { self.chars().count() as i32 } }
impl<T: __AtLength + ?Sized> __AtLength for &T { fn __len(&self) -> i32 { (**self).__len() } }
impl __AtLength for serde_json::Value {
    fn __len(&self) -> i32 {
        match self {
            Self::Array(a) => a.len() as i32,
            Self::String(s) => s.chars().count() as i32,
            _ => self.as_i64().unwrap_or_default() as i32,
        }
    }
}
#[allow(dead_code)]
fn __at_len<T: __AtLength + ?Sized>(v: &T) -> i32 { v.__len() }
#[allow(dead_code)]
fn __at_slice_v(v: &serde_json::Value, a: i32, b: i32) -> String {
    let s = v.as_str().unwrap_or_default();
    s.chars().skip(a.max(0) as usize).take((b - a).max(0) as usize).collect()
}
#[allow(dead_code)]
fn __at_slice(s: &str, a: i32, b: i32) -> String {
    s.chars().skip(a.max(0) as usize).take((b - a).max(0) as usize).collect()
}
trait __AtStrValue {
    fn __at_str_value(&self) -> String;
}
impl __AtStrValue for serde_json::Value {
    fn __at_str_value(&self) -> String {
        match self.as_str() {
            Some(s) => s.to_string(),
            None => self.to_string(),
        }
    }
}
impl __AtStrValue for String {
    fn __at_str_value(&self) -> String {
        self.clone()
    }
}
impl __AtStrValue for str {
    fn __at_str_value(&self) -> String {
        self.to_string()
    }
}
impl<T: __AtStrValue + ?Sized> __AtStrValue for &T {
    fn __at_str_value(&self) -> String {
        (**self).__at_str_value()
    }
}
#[allow(dead_code)]
fn __at_str<T: __AtStrValue + ?Sized>(v: &T) -> String {
    v.__at_str_value()
}
#[allow(dead_code)]
fn __at_lower(v: &serde_json::Value) -> String {
    v.as_str().unwrap_or_default().to_lowercase()
}
#[allow(dead_code)]
fn __at_upper(v: &serde_json::Value) -> String {
    v.as_str().unwrap_or_default().to_uppercase()
}
#[allow(dead_code)]
fn __at_trim(v: &serde_json::Value) -> String {
    v.as_str().unwrap_or_default().trim().to_string()
}
// PLAN-060：数组索引的 VM 宽松语义——越界/负索引返回缺省值而不是 panic
// （VM 轨 `arr[-1]`/`arr[oob]` = undefined；native 轨原发 `arr[i as usize]`
// 会在负索引回绕成 usize::MAX 时 index out of bounds 崩溃：calendar
// `dim[(mm - 1) as usize]` 首帧 mm=0 实录）。T: Clone + Default 由调用点
// 推断；不可 Clone/Default 的元素类型保留原发射（生成文件编译门兜底）。
#[allow(dead_code)]
fn __at_idx<T: Clone + Default>(v: &[T], i: i64) -> T {
    if i < 0 {
        return T::default();
    }
    v.get(i as usize).cloned().unwrap_or_default()
}
// Auto-generated from Auto language
// DO NOT EDIT - changes will be overwritten


#[derive(Clone, Debug, PartialEq)]
pub enum DesktopMsg {
    SummonLauncher,
    SendCmd(String),
    LayoutGrid,
    LayoutStack,
    LayoutFree,
    WinFocus(String),
    WinClose(String),
    WinMin(String),
    ActivateApp(String),
    SetWorkspace(String),
    IconClick(String),
    WorkspaceAdd,
    WorkspaceTemplate(String),
    WorkspaceDuplicate(String),
    WorkspaceDelete(String),
    WorkspaceDeleteConfirm,
    WorkspaceDeleteCancel,
    WorkspaceMenu,
    MoveWindow(String, String),
    NotificationToggle,
    NativeFocus(String),
    NativeClose(String),
    OpenSettingsPanel,
    DesktopEditToggle,
    IslandToggle,
    TrayToggle,
    TrayInputCycle,
    TrayClockToggle,
    SwitcherToggle,
    WinMenu(String),
    PinMenu(String),
    WinMenuClose,
    DockPin(String),
    DockUnpin(String),
    ShutdownRequest,
    ShutdownCancel,
    ShutdownConfirm,
    HoverWin(String),
    HoverLeave,
    ShowDesktopToggle,
    SliverHover,
    SliverUnhover,
    Init,
    DashboardToggle,
}

#[derive(Clone, Debug)]
pub struct Desktop {
    pub __desktop_cmd: String,
    pub __wm_wins: Vec<serde_json::Value>,
    pub __wm_workspaces: Vec<serde_json::Value>,
    pub __wm_running: String,
    pub __wm_focused_app: String,
    pub __wm_notes_visible: String,
    pub __wm_tray_input: String,
    pub __wm_tray_status: String,
    pub __wm_tray_privacy: String,
    pub __wm_tray_open: String,
    pub __wm_tray_battery: String,
    pub __wm_variant_id: String,
    pub __wm_variant_trial_secs: String,
    pub __wm_variant_safe_mode: String,
    pub __wm_dashboard: String,
    pub __wm_meta: String,
    pub __wm_fp: String,
    pub __wm_notes: Vec<serde_json::Value>,
    pub __wm_notes_unread: String,
    pub __wm_notes_badge: String,
    pub __dock_pinned_csv: String,
    pub __dock_pinned: Vec<serde_json::Value>,
    pub __wm_settings_open: String,
    pub __wm_showdesk: String,
    pub __wm_layout: String,
    pub __dock_position: String,
    pub __dock_enabled: String,
    pub __dock_root_align: String,
    pub __dock_border: String,
    pub __dock_pop_place: String,
    pub __dock_pop_start: String,
    pub __wm_clock: String,
    pub __wm_date: String,
    pub dock_hover: String,
    pub sliver_hover: String,
    pub __sliver_tip_x: f32,
    pub __sliver_tip_y: f32,
    pub win_menu: String,
    pub shutdown_ask: String,
    pub workspace_open: String,
}

impl Desktop {
    #[allow(dead_code)]
    pub fn __new_uninit() -> Self {
        Self {
            __desktop_cmd: "".to_string(),
            __wm_wins: vec![],
            __wm_workspaces: vec![],
            __wm_running: "".to_string(),
            __wm_focused_app: "".to_string(),
            __wm_notes_visible: "".to_string(),
            __wm_tray_input: "US".to_string(),
            __wm_tray_status: "".to_string(),
            __wm_tray_privacy: "".to_string(),
            __wm_tray_open: "".to_string(),
            __wm_tray_battery: "".to_string(),
            __wm_variant_id: "bottom_dock_bar".to_string(),
            __wm_variant_trial_secs: "".to_string(),
            __wm_variant_safe_mode: "".to_string(),
            __wm_dashboard: "".to_string(),
            __wm_meta: "".to_string(),
            __wm_fp: "".to_string(),
            __wm_notes: vec![],
            __wm_notes_unread: "".to_string(),
            __wm_notes_badge: "".to_string(),
            __dock_pinned_csv: "".to_string(),
            __dock_pinned: vec![],
            __wm_settings_open: "".to_string(),
            __wm_showdesk: "".to_string(),
            __wm_layout: "free".to_string(),
            __dock_position: "bottom".to_string(),
            __dock_enabled: "1".to_string(),
            __dock_root_align: "flex-col-reverse".to_string(),
            __dock_border: "border-t border-white/15".to_string(),
            __dock_pop_place: "top".to_string(),
            __dock_pop_start: "top-start".to_string(),
            __wm_clock: "".to_string(),
            __wm_date: "".to_string(),
            dock_hover: "".to_string(),
            sliver_hover: "".to_string(),
            __sliver_tip_x: 0.0,
            __sliver_tip_y: 0.0,
            win_menu: "".to_string(),
            shutdown_ask: "".to_string(),
            workspace_open: "".to_string(),
        }
    }
    #[allow(dead_code)]
    pub fn __init_after_sync(&mut self) {
        self.on(DesktopMsg::Init);
    }
    pub fn new() -> Self {
        let mut __self = Self::__new_uninit();
        __self.__init_after_sync();
        __self
    }
}
impl Default for Desktop {
    fn default() -> Self { Self::new() }
}

impl Component for Desktop {
    type Msg = DesktopMsg;

    fn on(&mut self, msg: Self::Msg) {
        match msg {
            DesktopMsg::ActivateApp(app) => {
                self.on(DesktopMsg::SendCmd(format!("{}{}", "activate\t", app)));
            }
            DesktopMsg::DashboardToggle => {
                self.on(DesktopMsg::SendCmd("dashboard_toggle".to_string()));
            }
            DesktopMsg::DesktopEditToggle => {
                self.on(DesktopMsg::SendCmd("desktop_edit_toggle".to_string()));
            }
            DesktopMsg::DockPin(app) => {
                self.on(DesktopMsg::WinMenuClose);
                self.on(DesktopMsg::SendCmd(format!("{}{}", "dock_pin\t", app)));
            }
            DesktopMsg::DockUnpin(app) => {
                self.on(DesktopMsg::WinMenuClose);
                self.on(DesktopMsg::SendCmd(format!("{}{}", "dock_unpin\t", app)));
            }
            DesktopMsg::HoverLeave => {
                self.dock_hover = "".to_string();
            }
            DesktopMsg::HoverWin(wid) => {
                self.dock_hover = wid.clone();
            }
            DesktopMsg::IconClick(wid) => {
                if (self.win_menu.as_str()) == ("".to_string().as_str()) { self.on(DesktopMsg::SendCmd(format!("{}{}", "focus\t", wid))); };
                self.on(DesktopMsg::WinMenuClose);
            }
            DesktopMsg::IslandToggle => {
                self.on(DesktopMsg::SendCmd("island_toggle".to_string()));
            }
            DesktopMsg::LayoutFree => {
                self.on(DesktopMsg::SendCmd("layout\tfree".to_string()));
            }
            DesktopMsg::LayoutGrid => {
                self.on(DesktopMsg::SendCmd("layout_toggle\tgrid".to_string()));
            }
            DesktopMsg::LayoutStack => {
                self.on(DesktopMsg::SendCmd("layout_toggle\tmaster-stack".to_string()));
            }
            DesktopMsg::MoveWindow(wid, id) => {
                self.on(DesktopMsg::WinMenuClose);
                self.on(DesktopMsg::SendCmd(format!("{}{}", format!("{}{}", format!("{}{}", "send_to\t", wid), "\t"), id)));
            }
            DesktopMsg::NativeClose(wid) => {
                self.on(DesktopMsg::WinMenuClose);
                self.on(DesktopMsg::SendCmd(format!("{}{}", "close_native\t", wid)));
            }
            DesktopMsg::NativeFocus(wid) => {
                self.on(DesktopMsg::WinMenuClose);
                self.on(DesktopMsg::SendCmd(format!("{}{}", "focus_native\t", wid)));
            }
            DesktopMsg::NotificationToggle => {
                self.on(DesktopMsg::SendCmd("notes_toggle".to_string()));
            }
            DesktopMsg::OpenSettingsPanel => {
                self.on(DesktopMsg::WinMenuClose);
                self.on(DesktopMsg::SendCmd("open_settings".to_string()));
            }
            DesktopMsg::PinMenu(app) => {
                self.on(DesktopMsg::WinMenu(format!("{}{}", "app:", app)));
            }
            DesktopMsg::SendCmd(rec) => {
                if (self.__desktop_cmd.as_str()) != ("".to_string().as_str()) { self.__desktop_cmd = format!("{}{}", self.__desktop_cmd, "\n"); };
                self.__desktop_cmd = format!("{}{}", self.__desktop_cmd, rec);
            }
            DesktopMsg::SetWorkspace(id) => {
                self.on(DesktopMsg::WinMenuClose);
                self.on(DesktopMsg::SendCmd(format!("{}{}", "workspace\t", id)));
            }
            DesktopMsg::ShowDesktopToggle => {
                if (self.__wm_showdesk.as_str()) == ("1".to_string().as_str()) { self.on(DesktopMsg::SendCmd("showdesk_return".to_string())); } else { self.on(DesktopMsg::SendCmd("show_desktop".to_string())); };
            }
            DesktopMsg::ShutdownCancel => {
                self.on(DesktopMsg::WinMenuClose);
            }
            DesktopMsg::ShutdownConfirm => {
                self.on(DesktopMsg::WinMenuClose);
                self.on(DesktopMsg::SendCmd("shutdown".to_string()));
            }
            DesktopMsg::ShutdownRequest => {
                self.shutdown_ask = "1".to_string();
                self.on(DesktopMsg::SendCmd("chrome_open".to_string()));
            }
            DesktopMsg::SliverHover => {
                self.sliver_hover = "1".to_string();
            }
            DesktopMsg::SliverUnhover => {
                self.sliver_hover = "".to_string();
            }
            DesktopMsg::SummonLauncher => {
                self.on(DesktopMsg::SendCmd("summon\tlauncher".to_string()));
            }
            DesktopMsg::SwitcherToggle => {
                self.on(DesktopMsg::WinMenuClose);
                self.on(DesktopMsg::SendCmd("switcher_toggle".to_string()));
            }
            DesktopMsg::TrayClockToggle => {
                self.on(DesktopMsg::SendCmd("tray_clock_toggle".to_string()));
            }
            DesktopMsg::TrayInputCycle => {
                self.on(DesktopMsg::SendCmd("tray_input_cycle".to_string()));
            }
            DesktopMsg::TrayToggle => {
                self.on(DesktopMsg::SendCmd("tray_toggle".to_string()));
            }
            DesktopMsg::WinClose(wid) => {
                self.on(DesktopMsg::WinMenuClose);
                self.on(DesktopMsg::SendCmd(format!("{}{}", "close\t", wid)));
            }
            DesktopMsg::WinFocus(wid) => {
                self.on(DesktopMsg::WinMenuClose);
                self.on(DesktopMsg::SendCmd(format!("{}{}", "focus\t", wid)));
            }
            DesktopMsg::WinMenu(wid) => {
                self.win_menu = wid.clone();
                self.workspace_open = "".to_string();
                self.shutdown_ask = "".to_string();
                self.on(DesktopMsg::SendCmd("chrome_open".to_string()));
            }
            DesktopMsg::WinMenuClose => {
                if (self.win_menu.as_str()) != ("".to_string().as_str()) || (self.workspace_open.as_str()) == ("1".to_string().as_str()) || (self.shutdown_ask.as_str()) == ("1".to_string().as_str()) { self.on(DesktopMsg::SendCmd("chrome_close".to_string())); };
                self.win_menu = "".to_string();
                self.dock_hover = "".to_string();
                self.workspace_open = "".to_string();
                self.shutdown_ask = "".to_string();
            }
            DesktopMsg::WinMin(wid) => {
                self.on(DesktopMsg::WinMenuClose);
                self.on(DesktopMsg::SendCmd(format!("{}{}", "win_min\t", wid)));
            }
            DesktopMsg::WorkspaceAdd => {
                self.on(DesktopMsg::SendCmd("workspace_add".to_string()));
                if (self.workspace_open.as_str()) == ("".to_string().as_str()) { if ((self.__wm_workspaces).len() as i32) > 0 { self.on(DesktopMsg::WorkspaceMenu); }; };
            }
            DesktopMsg::WorkspaceDelete(id) => {
                self.on(DesktopMsg::SendCmd(format!("{}{}", "workspace_delete\t", id)));
            }
            DesktopMsg::WorkspaceDeleteCancel => {
                self.on(DesktopMsg::SendCmd("workspace_delete_cancel".to_string()));
            }
            DesktopMsg::WorkspaceDeleteConfirm => {
                self.on(DesktopMsg::WinMenuClose);
                self.on(DesktopMsg::SendCmd("workspace_delete_confirm".to_string()));
            }
            DesktopMsg::WorkspaceDuplicate(id) => {
                self.on(DesktopMsg::SendCmd(format!("{}{}", "workspace_duplicate\t", id)));
            }
            DesktopMsg::WorkspaceMenu => {
                if (self.workspace_open.as_str()) == ("1".to_string().as_str()) { self.on(DesktopMsg::WinMenuClose); } else { self.workspace_open = "1".to_string(); self.shutdown_ask = "".to_string(); self.win_menu = "".to_string(); self.on(DesktopMsg::SendCmd("chrome_open".to_string())); };
            }
            DesktopMsg::WorkspaceTemplate(tpl) => {
                self.on(DesktopMsg::SendCmd(format!("{}{}", "workspace_template\t", tpl)));
            }
            DesktopMsg::Init => {
                let mut pos = auto_host_runtime::host_runtime::storage::shim_storage_get(("shell.dock.position".to_string()).to_string());
                if pos == ("top".to_string().as_str()) { self.__dock_position = "top".to_string(); self.__dock_root_align = "".to_string(); self.__dock_border = "border-b border-white/15".to_string(); self.__dock_pop_place = "bottom".to_string(); self.__dock_pop_start = "bottom-start".to_string(); };
                if pos == ("left".to_string().as_str()) { self.__dock_position = "left".to_string(); self.__dock_root_align = "".to_string(); self.__dock_border = "border-r border-white/15".to_string(); self.__dock_pop_place = "right".to_string(); self.__dock_pop_start = "right".to_string(); };
                if pos == ("right".to_string().as_str()) { self.__dock_position = "right".to_string(); self.__dock_root_align = "flex-row-reverse".to_string(); self.__dock_border = "border-l border-white/15".to_string(); self.__dock_pop_place = "left".to_string(); self.__dock_pop_start = "left".to_string(); };
                let mut en = auto_host_runtime::host_runtime::storage::shim_storage_get(("shell.dock.enabled".to_string()).to_string());
                if en == ("false".to_string().as_str()) { self.__dock_enabled = "0".to_string(); };
            }
        }
    }


    fn dispatch_named(&mut self, name: &str, arg: Option<&str>) -> bool {
        match name {
            "SummonLauncher" => { self.on(DesktopMsg::SummonLauncher); true }
            "SendCmd" => match arg { Some(a) => { self.on(DesktopMsg::SendCmd(a.to_string())); true }, None => false }
            "LayoutGrid" => { self.on(DesktopMsg::LayoutGrid); true }
            "LayoutStack" => { self.on(DesktopMsg::LayoutStack); true }
            "LayoutFree" => { self.on(DesktopMsg::LayoutFree); true }
            "WinFocus" => match arg { Some(a) => { self.on(DesktopMsg::WinFocus(a.to_string())); true }, None => false }
            "WinClose" => match arg { Some(a) => { self.on(DesktopMsg::WinClose(a.to_string())); true }, None => false }
            "WinMin" => match arg { Some(a) => { self.on(DesktopMsg::WinMin(a.to_string())); true }, None => false }
            "ActivateApp" => match arg { Some(a) => { self.on(DesktopMsg::ActivateApp(a.to_string())); true }, None => false }
            "SetWorkspace" => match arg { Some(a) => { self.on(DesktopMsg::SetWorkspace(a.to_string())); true }, None => false }
            "IconClick" => match arg { Some(a) => { self.on(DesktopMsg::IconClick(a.to_string())); true }, None => false }
            "WorkspaceAdd" => { self.on(DesktopMsg::WorkspaceAdd); true }
            "WorkspaceTemplate" => match arg { Some(a) => { self.on(DesktopMsg::WorkspaceTemplate(a.to_string())); true }, None => false }
            "WorkspaceDuplicate" => match arg { Some(a) => { self.on(DesktopMsg::WorkspaceDuplicate(a.to_string())); true }, None => false }
            "WorkspaceDelete" => match arg { Some(a) => { self.on(DesktopMsg::WorkspaceDelete(a.to_string())); true }, None => false }
            "WorkspaceDeleteConfirm" => { self.on(DesktopMsg::WorkspaceDeleteConfirm); true }
            "WorkspaceDeleteCancel" => { self.on(DesktopMsg::WorkspaceDeleteCancel); true }
            "WorkspaceMenu" => { self.on(DesktopMsg::WorkspaceMenu); true }
            "NotificationToggle" => { self.on(DesktopMsg::NotificationToggle); true }
            "NativeFocus" => match arg { Some(a) => { self.on(DesktopMsg::NativeFocus(a.to_string())); true }, None => false }
            "NativeClose" => match arg { Some(a) => { self.on(DesktopMsg::NativeClose(a.to_string())); true }, None => false }
            "OpenSettingsPanel" => { self.on(DesktopMsg::OpenSettingsPanel); true }
            "DesktopEditToggle" => { self.on(DesktopMsg::DesktopEditToggle); true }
            "IslandToggle" => { self.on(DesktopMsg::IslandToggle); true }
            "TrayToggle" => { self.on(DesktopMsg::TrayToggle); true }
            "TrayInputCycle" => { self.on(DesktopMsg::TrayInputCycle); true }
            "TrayClockToggle" => { self.on(DesktopMsg::TrayClockToggle); true }
            "SwitcherToggle" => { self.on(DesktopMsg::SwitcherToggle); true }
            "WinMenu" => match arg { Some(a) => { self.on(DesktopMsg::WinMenu(a.to_string())); true }, None => false }
            "PinMenu" => match arg { Some(a) => { self.on(DesktopMsg::PinMenu(a.to_string())); true }, None => false }
            "WinMenuClose" => { self.on(DesktopMsg::WinMenuClose); true }
            "DockPin" => match arg { Some(a) => { self.on(DesktopMsg::DockPin(a.to_string())); true }, None => false }
            "DockUnpin" => match arg { Some(a) => { self.on(DesktopMsg::DockUnpin(a.to_string())); true }, None => false }
            "ShutdownRequest" => { self.on(DesktopMsg::ShutdownRequest); true }
            "ShutdownCancel" => { self.on(DesktopMsg::ShutdownCancel); true }
            "ShutdownConfirm" => { self.on(DesktopMsg::ShutdownConfirm); true }
            "HoverWin" => match arg { Some(a) => { self.on(DesktopMsg::HoverWin(a.to_string())); true }, None => false }
            "HoverLeave" => { self.on(DesktopMsg::HoverLeave); true }
            "ShowDesktopToggle" => { self.on(DesktopMsg::ShowDesktopToggle); true }
            "SliverHover" => { self.on(DesktopMsg::SliverHover); true }
            "SliverUnhover" => { self.on(DesktopMsg::SliverUnhover); true }
            "Init" => { self.on(DesktopMsg::Init); true }
            "DashboardToggle" => { self.on(DesktopMsg::DashboardToggle); true }
            _ => false,
        }
    }
    fn view(&self) -> View<Self::Msg> {
        View::col().style(format!("{}{}", "w-screen h-screen gap-0 ", self.__dock_root_align).as_str()).child(if self.__dock_enabled == "1" { if self.__wm_variant_id != "split_top_bar_dock" && ( self.__dock_position == "left" || self.__dock_position == "right" ) { View::col().style(format!("{}{}", "w-16 h-screen items-center gap-1 pt-2 bg-[#111a24]/88 ", self.__dock_border).as_str()).child(View::button("\u{EE01}iconfile:launcher\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/50").on_click(|_| DesktopMsg::SummonLauncher).build()).child(View::col().children(self.__wm_workspaces.iter().map(|active| { if active["current"].as_str().unwrap_or_default() == "1" { View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::col().style("relative w-11 h-11").child(View::button("\u{EE01}iconfile:desktop-switch\u{EE02}".to_string()).style(if (self.workspace_open.as_str()) == ("1".to_string().as_str()) { "h-11 w-11 px-0 text-4xl rounded-xl bg-white/50 text-foreground hover:bg-white/50".to_string() } else { "h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/50".to_string() }.as_str()).on_click(|_| DesktopMsg::WorkspaceMenu).build()).child(View::text_styled(format!("{}", active["label"].as_str().unwrap_or_default().to_string()), "absolute bottom-0 left-7 h-4 w-4 px-0 rounded-full bg-[#818cf8] text-[#0f172a] text-[10px] font-semibold text-center")).build().with_overflow_scroll())), content: Box::new(View::col().child(View::col().style("w-96 gap-2").child(View::row().style("w-96 items-center justify-between").child(View::text_styled("虚拟桌面切换".to_string(), "text-sm font-medium text-foreground")).child(View::text_styled("Ctrl+Alt+←/→".to_string(), "text-xs text-muted-foreground")).build().with_overflow_scroll()).child(View::row().style("w-96 gap-2 items-center").children(self.__wm_workspaces.iter().map(|ws| { View::button(format!("{}", ws["name"].as_str().unwrap_or_default().to_string())).style(if ws["current"].as_str().unwrap_or_default().to_string() == ("1".to_string().as_str()) { "w-28 h-12 rounded-xl bg-primary text-primary-foreground text-sm font-medium".to_string() } else { "w-28 h-12 rounded-xl bg-muted/60 text-foreground hover:bg-primary/15 text-sm".to_string() }.as_str()).on_click(|_| DesktopMsg::SetWorkspace(ws["id"].as_str().unwrap_or_default().to_string())).build() }).collect::<Vec<_>>()).child(View::button("＋ 新建桌面").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-28 h-12 rounded-xl bg-muted text-foreground hover:bg-primary/20 text-xs font-medium").on_click(|_| DesktopMsg::WorkspaceAdd).build()).build().with_overflow_scroll()).child(View::row().style("w-96 gap-1").child(View::button("窗口切换").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-8 rounded-lg bg-muted/60 text-foreground hover:bg-primary/20 text-xs").on_click(|_| DesktopMsg::SwitcherToggle).build()).child(View::button("工作模板").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-8 rounded-lg bg-muted/60 text-foreground hover:bg-primary/20 text-xs").on_click(|_| DesktopMsg::WorkspaceTemplate("work".to_string())).build()).child(View::button("休闲模板").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-8 rounded-lg bg-muted/60 text-foreground hover:bg-primary/20 text-xs").on_click(|_| DesktopMsg::WorkspaceTemplate("leisure".to_string())).build()).child(View::button("复制布局").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-8 rounded-lg bg-muted/60 text-foreground hover:bg-primary/15 text-xs").on_click(|_| DesktopMsg::WorkspaceDuplicate(active["id"].as_str().unwrap_or_default().to_string())).build()).child(View::button("删除当前区").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-8 rounded-lg bg-muted/60 text-foreground hover:bg-destructive/20 text-xs").on_click(|_| DesktopMsg::WorkspaceDelete(active["id"].as_str().unwrap_or_default().to_string())).build()).build().with_overflow_scroll()).child(View::row().style("w-96 gap-1").child(View::button("确认迁移删除").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-7 rounded-lg bg-muted/40 text-foreground hover:bg-destructive/20 text-xs").on_click(|_| DesktopMsg::WorkspaceDeleteConfirm).build()).child(View::button("取消删除").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-7 rounded-lg bg-muted/40 text-foreground hover:bg-primary/10 text-xs").on_click(|_| DesktopMsg::WorkspaceDeleteCancel).build()).build().with_overflow_scroll()).child(View::text_styled("Ctrl+Alt+N 新建  ·  Ctrl+Alt+D 显示桌面  ·  Alt+Tab 窗口切换".to_string(), "text-xs text-muted-foreground")).build().with_overflow_scroll()).style("p-3 border rounded-xl bg-card w-auto").build()), placement: match self.__dock_pop_start.to_ascii_lowercase().as_str() { "bottom" => auto_ui_runtime::ui::view::PopoverPlacement::Bottom, "bottom-start" => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, "bottom-end" => auto_ui_runtime::ui::view::PopoverPlacement::BottomEnd, "top" => auto_ui_runtime::ui::view::PopoverPlacement::Top, "top-start" => auto_ui_runtime::ui::view::PopoverPlacement::TopStart, "top-end" => auto_ui_runtime::ui::view::PopoverPlacement::TopEnd, "left" => auto_ui_runtime::ui::view::PopoverPlacement::Left, "right" => auto_ui_runtime::ui::view::PopoverPlacement::Right, "pointer" => auto_ui_runtime::ui::view::PopoverPlacement::Pointer, _ => auto_ui_runtime::ui::view::PopoverPlacement::Bottom }, open: (self.workspace_open.as_str()) == ("1".to_string().as_str()), on_dismiss: Some(DesktopMsg::WinMenuClose) } } else { View::Empty } }).collect::<Vec<_>>()).build()).child(View::col().children(self.__dock_pinned.iter().map(|p| { View::row().style("w-14 h-11 items-center gap-1").child(if self.__dock_position == "left" { if self.__wm_focused_app == p["id"].as_str().unwrap_or_default() { View::col().style("w-1 h-7 rounded-full bg-primary").build().with_overflow_scroll() } else { if p["running"].as_str().unwrap_or_default() == "1" { View::col().style("w-1 h-5 rounded-full bg-muted-foreground/60").build().with_overflow_scroll() } else { View::col().style("w-1 h-4").build().with_overflow_scroll() } } } else { View::Empty }).child(View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::button(format!("\u{EE01}{}\u{EE02}{}", p["icon"].as_str().unwrap_or_default().to_string(), "")).style(if (self.__wm_focused_app.as_str()) == (format!("{}{}", "", __at_str(&(p["id"]))).as_str()) { "h-11 w-11 px-0 text-4xl rounded-xl bg-white/50 text-foreground hover:bg-white/50".to_string() } else { "h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/50".to_string() }.as_str()).on_click(|_| DesktopMsg::ActivateApp(p["id"].as_str().unwrap_or_default().to_string())).on_right_click(|_| DesktopMsg::PinMenu(p["id"].as_str().unwrap_or_default().to_string())).build())), content: Box::new(View::col().child(View::col().style("w-40 gap-1").child(View::button("取消固定").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-foreground hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::DockUnpin(p["id"].as_str().unwrap_or_default().to_string())).build()).child(View::col().children(self.__wm_wins.iter().map(|w| { if w["app"].as_str().unwrap_or_default() == p["id"].as_str().unwrap_or_default() { View::col().child(View::button(format!("{}", format!("{}{}", "聚焦 ", __at_str(&(w["title"]))))).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-foreground hover:bg-primary/10 text-left truncate max-w-full").on_click(|_| DesktopMsg::WinFocus(w["wid"].as_str().unwrap_or_default().to_string())).build()).child(View::button(format!("{}", format!("{}{}", "关闭 ", __at_str(&(w["title"]))))).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-error hover:bg-primary/10 text-left truncate max-w-full").on_click(|_| DesktopMsg::WinClose(w["wid"].as_str().unwrap_or_default().to_string())).build()).build() } else { View::Empty } }).collect::<Vec<_>>()).build()).build().with_overflow_scroll()).style("p-1 border rounded bg-card w-auto").build()), placement: match self.__dock_pop_place.to_ascii_lowercase().as_str() { "bottom" => auto_ui_runtime::ui::view::PopoverPlacement::Bottom, "bottom-start" => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, "bottom-end" => auto_ui_runtime::ui::view::PopoverPlacement::BottomEnd, "top" => auto_ui_runtime::ui::view::PopoverPlacement::Top, "top-start" => auto_ui_runtime::ui::view::PopoverPlacement::TopStart, "top-end" => auto_ui_runtime::ui::view::PopoverPlacement::TopEnd, "left" => auto_ui_runtime::ui::view::PopoverPlacement::Left, "right" => auto_ui_runtime::ui::view::PopoverPlacement::Right, "pointer" => auto_ui_runtime::ui::view::PopoverPlacement::Pointer, _ => auto_ui_runtime::ui::view::PopoverPlacement::Bottom }, open: (self.win_menu.as_str()) == (format!("{}{}", "app:", __at_str(&(p["id"]))).as_str()), on_dismiss: Some(DesktopMsg::WinMenuClose) }).child(if self.__dock_position == "right" { if self.__wm_focused_app == p["id"].as_str().unwrap_or_default() { View::col().style("w-1 h-7 rounded-full bg-primary").build().with_overflow_scroll() } else { if p["running"].as_str().unwrap_or_default() == "1" { View::col().style("w-1 h-5 rounded-full bg-muted-foreground/60").build().with_overflow_scroll() } else { View::col().style("w-1 h-4").build().with_overflow_scroll() } } } else { View::Empty }).build().with_overflow_scroll() }).collect::<Vec<_>>()).build()).child(View::col().children(self.__wm_wins.iter().map(|w| { if w["native"].as_str().unwrap_or_default() == "1" { View::MouseArea { content: Box::new(View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::button(format!("{}", w["title"].as_str().unwrap_or_default().to_string())).style("h-10 w-12 truncate px-1 text-xs rounded-xl bg-transparent text-foreground hover:bg-white/50").on_click(|_| DesktopMsg::NativeFocus(w["wid"].as_str().unwrap_or_default().to_string())).on_right_click(|_| DesktopMsg::WinMenu(w["wid"].as_str().unwrap_or_default().to_string())).build())), content: Box::new(View::col().child(View::col().style("w-36 gap-1").child(View::button("聚焦").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-foreground hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::NativeFocus(w["wid"].as_str().unwrap_or_default().to_string())).build()).child(View::button("关闭").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-error hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::NativeClose(w["wid"].as_str().unwrap_or_default().to_string())).build()).build().with_overflow_scroll()).style("p-1 border rounded bg-card w-auto").build()), placement: match self.__dock_pop_place.to_ascii_lowercase().as_str() { "bottom" => auto_ui_runtime::ui::view::PopoverPlacement::Bottom, "bottom-start" => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, "bottom-end" => auto_ui_runtime::ui::view::PopoverPlacement::BottomEnd, "top" => auto_ui_runtime::ui::view::PopoverPlacement::Top, "top-start" => auto_ui_runtime::ui::view::PopoverPlacement::TopStart, "top-end" => auto_ui_runtime::ui::view::PopoverPlacement::TopEnd, "left" => auto_ui_runtime::ui::view::PopoverPlacement::Left, "right" => auto_ui_runtime::ui::view::PopoverPlacement::Right, "pointer" => auto_ui_runtime::ui::view::PopoverPlacement::Pointer, _ => auto_ui_runtime::ui::view::PopoverPlacement::Bottom }, open: (self.win_menu) == (__at_str(&(w["wid"]))), on_dismiss: Some(DesktopMsg::WinMenuClose) }), on_enter: None, on_exit: None, on_double_click: None, on_click: None, on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None } } else { if w["pinned"].as_str().unwrap_or_default() == "1" || w["dup_app"].as_str().unwrap_or_default() == "1" { View::col().build() } else { View::row().style("w-14 h-11 items-center gap-1").child(if self.__dock_position == "left" { if w["focused"].as_str().unwrap_or_default() == "1" { View::col().style("w-1 h-7 rounded-full bg-primary").build().with_overflow_scroll() } else { View::col().style("w-1 h-5 rounded-full bg-muted-foreground/60").build().with_overflow_scroll() } } else { View::Empty }).child(View::MouseArea { content: Box::new(View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::button(format!("\u{EE01}{}\u{EE02}{}", w["icon"].as_str().unwrap_or_default().to_string(), "")).style(if (w["focused"].as_str().unwrap_or_default().to_string()) == ("1".to_string()) { "h-11 w-11 px-0 text-4xl rounded-xl bg-white/50 text-foreground hover:bg-white/50".to_string() } else { "h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/50".to_string() }.as_str()).on_click(|_| DesktopMsg::IconClick(w["wid"].as_str().unwrap_or_default().to_string())).on_right_click(|_| DesktopMsg::WinMenu(w["wid"].as_str().unwrap_or_default().to_string())).build())), content: Box::new(View::col().child(if self.win_menu == w["wid"].as_str().unwrap_or_default() { View::col().style("w-36 gap-1").child(View::button("聚焦").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-foreground hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::WinFocus(w["wid"].as_str().unwrap_or_default().to_string())).build()).child(View::button("最小化").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-foreground hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::WinMin(w["wid"].as_str().unwrap_or_default().to_string())).build()).child(View::button("关闭").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-error hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::WinClose(w["wid"].as_str().unwrap_or_default().to_string())).build()).child(if w["app"].as_str().unwrap_or_default() != "" { View::button("固定到任务栏").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-foreground hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::DockPin(w["app"].as_str().unwrap_or_default().to_string())).build() } else { View::Empty }).build().with_overflow_scroll() } else { View::col().style("gap-1").child(View::col().children(self.__wm_wins.iter().map(|win| { if win["app"].as_str().unwrap_or_default() == w["app"].as_str().unwrap_or_default() { View::MouseArea { content: Box::new(View::WindowThumbnail { wid: win["wid"].as_str().unwrap_or_default().to_string(), fallback_icon: win["icon"].as_str().unwrap_or_default().to_string(), style: auto_ui_runtime::ui::style::Style::parse("w-48 h-28 rounded").ok() }), on_enter: None, on_exit: None, on_double_click: None, on_click: Some(DesktopMsg::WinFocus(win["wid"].as_str().unwrap_or_default().to_string())), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None } } else { View::Empty } }).collect::<Vec<_>>()).build()).build().with_overflow_scroll() }).style("p-1 border rounded bg-card w-auto").build()), placement: match self.__dock_pop_place.to_ascii_lowercase().as_str() { "bottom" => auto_ui_runtime::ui::view::PopoverPlacement::Bottom, "bottom-start" => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, "bottom-end" => auto_ui_runtime::ui::view::PopoverPlacement::BottomEnd, "top" => auto_ui_runtime::ui::view::PopoverPlacement::Top, "top-start" => auto_ui_runtime::ui::view::PopoverPlacement::TopStart, "top-end" => auto_ui_runtime::ui::view::PopoverPlacement::TopEnd, "left" => auto_ui_runtime::ui::view::PopoverPlacement::Left, "right" => auto_ui_runtime::ui::view::PopoverPlacement::Right, "pointer" => auto_ui_runtime::ui::view::PopoverPlacement::Pointer, _ => auto_ui_runtime::ui::view::PopoverPlacement::Bottom }, open: (self.dock_hover) == (__at_str(&(w["wid"]))) && (self.win_menu.as_str()) == ("".to_string().as_str()) || (self.win_menu) == (__at_str(&(w["wid"]))), on_dismiss: Some(DesktopMsg::WinMenuClose) }), on_enter: Some(DesktopMsg::HoverWin(w["wid"].as_str().unwrap_or_default().to_string())), on_exit: None, on_double_click: None, on_click: Some(DesktopMsg::IconClick(w["wid"].as_str().unwrap_or_default().to_string())), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None }).child(if self.__dock_position == "right" { if w["focused"].as_str().unwrap_or_default() == "1" { View::col().style("w-1 h-7 rounded-full bg-primary").build().with_overflow_scroll() } else { View::col().style("w-1 h-5 rounded-full bg-muted-foreground/60").build().with_overflow_scroll() } } else { View::Empty }).build().with_overflow_scroll() } } }).collect::<Vec<_>>()).build()).child(View::container(View::Empty).style("flex-1 w-8").build()).child(View::button("\u{EE01}iconfile:layout-grid\u{EE02}".to_string()).style(if (self.__wm_layout.as_str()) == ("grid".to_string().as_str()) { "h-11 w-11 px-0 text-4xl rounded-xl bg-white/50 text-foreground hover:bg-white/50".to_string() } else { "h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/50".to_string() }.as_str()).on_click(|_| DesktopMsg::LayoutGrid).build()).child(View::button("\u{EE01}iconfile:layout-stack\u{EE02}".to_string()).style(if (self.__wm_layout.as_str()) == ("master-stack".to_string().as_str()) { "h-11 w-11 px-0 text-4xl rounded-xl bg-white/50 text-foreground hover:bg-white/50".to_string() } else { "h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/50".to_string() }.as_str()).on_click(|_| DesktopMsg::LayoutStack).build()).child(View::col().style("w-14 gap-1 p-1 rounded-xl bg-white/5 border border-white/10").child(View::row().style("items-center gap-1").child(View::button("\u{EE01}lucide:shield#6ee7b7\u{EE02}".to_string()).style(if (self.__wm_tray_open.as_str()) == ("1".to_string().as_str()) { "w-[22px] h-6 px-0 text-sm rounded-md bg-primary/30 text-primary-foreground".to_string() } else { "w-[22px] h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20".to_string() }.as_str()).on_click(|_| DesktopMsg::TrayToggle).build()).child(View::button("\u{EE01}lucide:wifi#7dd3fc\u{EE02}".to_string()).style(if (self.__wm_tray_privacy.as_str()) == ("1".to_string().as_str()) { "w-[22px] h-6 px-0 text-sm rounded-md bg-error/25 text-error".to_string() } else { "w-[22px] h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20".to_string() }.as_str()).on_click(|_| DesktopMsg::TrayToggle).build()).build().with_overflow_scroll()).child(View::row().style("items-center gap-1").child(View::button("\u{EE01}lucide:volume-2#e2e8f0\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-[22px] h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20").on_click(|_| DesktopMsg::TrayToggle).build()).child(View::button(format!("{}", self.__wm_tray_input)).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-[22px] h-6 px-0 text-[10px] font-semibold rounded-md bg-white/10 text-[#c7ceff] border border-white/20 hover:bg-primary/25").on_click(|_| DesktopMsg::TrayInputCycle).build()).build().with_overflow_scroll()).child(View::row().style("items-center gap-1").child(View::button("\u{EE01}lucide:pencil#cbd5e1\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-[22px] h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20").on_click(|_| DesktopMsg::DesktopEditToggle).build()).child(View::button("\u{EE01}lucide:sparkles#fcd34d\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-[22px] h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20").on_click(|_| DesktopMsg::IslandToggle).build()).build().with_overflow_scroll()).child(View::row().style("items-center gap-1").child(View::button("\u{EE01}lucide:layout-dashboard#a5b4fc\u{EE02}".to_string()).style(if (self.__wm_dashboard.as_str()) == ("1".to_string().as_str()) { "w-[22px] h-6 px-0 text-sm rounded-md bg-white/25 text-foreground hover:bg-white/25".to_string() } else { "w-[22px] h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20".to_string() }.as_str()).on_click(|_| DesktopMsg::DashboardToggle).build()).child(View::col().style("relative w-[22px] h-6").child(View::button("\u{EE01}lucide:bell#fdba74\u{EE02}".to_string()).style(if (self.__wm_notes_visible.as_str()) == ("1".to_string().as_str()) { "w-[22px] h-6 px-0 text-sm rounded-md bg-white/25 text-foreground hover:bg-white/25".to_string() } else { "w-[22px] h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20".to_string() }.as_str()).on_click(|_| DesktopMsg::NotificationToggle).build()).child(if self.__wm_notes_badge != "" { View::text_styled(format!("{}", self.__wm_notes_badge), "absolute -top-1 -right-1 h-4 w-4 px-0 rounded-full bg-error text-white text-[10px] font-semibold text-center") } else { View::Empty }).build().with_overflow_scroll()).build().with_overflow_scroll()).child(View::row().style("items-center gap-1").child(if self.__wm_tray_battery == "1" { View::button("\u{EE01}lucide:battery#6ee7b7\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-[22px] h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20").on_click(|_| DesktopMsg::TrayToggle).build() } else { View::button("\u{EE01}lucide:sliders#cbd5e1\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-[22px] h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20").on_click(|_| DesktopMsg::TrayToggle).build() }).child(View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::button("\u{EE01}lucide:power#fca5a5\u{EE02}".to_string()).style(if (self.shutdown_ask.as_str()) == ("1".to_string().as_str()) { "w-[22px] h-6 px-0 text-sm rounded-md bg-white/25 text-foreground hover:bg-white/25".to_string() } else { "w-[22px] h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20".to_string() }.as_str()).on_click(|_| DesktopMsg::ShutdownRequest).build())), content: Box::new(View::col().child(View::col().style("w-52 gap-2").child(View::text_styled("系统与会话".to_string(), "text-sm font-medium text-foreground")).child(View::button("⚙ 系统设置").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-52 h-8 px-3 text-sm rounded-md bg-muted/60 text-foreground hover:bg-primary/20 text-left").on_click(|_| DesktopMsg::OpenSettingsPanel).build()).child(View::text_styled("退出 Auto 桌面？".to_string(), "text-xs text-muted-foreground")).child(View::row().style("gap-2").child(View::button("取消").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-3 text-sm rounded-md bg-transparent text-foreground hover:bg-white/50").on_click(|_| DesktopMsg::ShutdownCancel).build()).child(View::button("退出").style("bg-primary text-primary-foreground font-medium rounded-md hover:bg-primary/90 h-8 px-3 text-sm rounded-md bg-primary text-primary-foreground hover:bg-primary/90").on_click(|_| DesktopMsg::ShutdownConfirm).build()).build().with_overflow_scroll()).build().with_overflow_scroll()).style("p-3 border rounded-xl bg-card w-auto").build()), placement: match self.__dock_pop_place.to_ascii_lowercase().as_str() { "bottom" => auto_ui_runtime::ui::view::PopoverPlacement::Bottom, "bottom-start" => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, "bottom-end" => auto_ui_runtime::ui::view::PopoverPlacement::BottomEnd, "top" => auto_ui_runtime::ui::view::PopoverPlacement::Top, "top-start" => auto_ui_runtime::ui::view::PopoverPlacement::TopStart, "top-end" => auto_ui_runtime::ui::view::PopoverPlacement::TopEnd, "left" => auto_ui_runtime::ui::view::PopoverPlacement::Left, "right" => auto_ui_runtime::ui::view::PopoverPlacement::Right, "pointer" => auto_ui_runtime::ui::view::PopoverPlacement::Pointer, _ => auto_ui_runtime::ui::view::PopoverPlacement::Bottom }, open: (self.shutdown_ask.as_str()) == ("1".to_string().as_str()), on_dismiss: Some(DesktopMsg::ShutdownCancel) }).build().with_overflow_scroll()).build().with_overflow_scroll()).child(View::MouseArea { content: Box::new(View::col().style("w-14 items-center px-0 cursor-pointer gap-0").child(View::text_styled(format!("{}", self.__wm_clock), "text-xs font-semibold text-white tabular-nums leading-tight text-center")).child(View::text_styled(format!("{}", self.__wm_date), "text-[10px] text-white/60 tabular-nums leading-tight text-center")).build().with_overflow_scroll()), on_enter: None, on_exit: None, on_double_click: None, on_click: Some(DesktopMsg::TrayClockToggle), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None }).child(View::MouseArea { content: Box::new(View::col().style(if (self.sliver_hover.as_str()) == ("1".to_string().as_str()) { "w-16 h-2 border-t border-border bg-foreground/10".to_string() } else { "w-16 h-2 border-t border-border".to_string() }.as_str()).build().with_overflow_scroll()), on_enter: Some(DesktopMsg::SliverHover), on_exit: Some(DesktopMsg::SliverUnhover), on_double_click: None, on_click: Some(DesktopMsg::ShowDesktopToggle), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None }).build().with_overflow_scroll() } else { View::row().style(if (self.__wm_variant_id.as_str()) == ("split_top_bar_dock".to_string().as_str()) { "h-14 w-full flex items-center gap-2 pl-2 bg-[#0e1720]/84 border-b border-white/15".to_string() } else { format!("{}{}", "h-14 w-full flex items-center gap-2 pl-2 bg-[#111a24]/88 ", self.__dock_border) }.as_str()).child(View::button("\u{EE01}iconfile:launcher\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/50").on_click(|_| DesktopMsg::SummonLauncher).build()).child(View::row().style("items-center gap-0").children(self.__wm_workspaces.iter().map(|active| { if active["current"].as_str().unwrap_or_default() == "1" { View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::col().style("relative w-11 h-11").child(View::button("\u{EE01}iconfile:desktop-switch\u{EE02}".to_string()).style(if (self.workspace_open.as_str()) == ("1".to_string().as_str()) { "h-11 w-11 px-0 text-4xl rounded-xl bg-white/50 text-foreground hover:bg-white/50".to_string() } else { "h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/50".to_string() }.as_str()).on_click(|_| DesktopMsg::WorkspaceMenu).build()).child(View::text_styled(format!("{}", active["label"].as_str().unwrap_or_default().to_string()), "absolute bottom-0 left-7 h-4 w-4 px-0 rounded-full bg-[#818cf8] text-[#0f172a] text-[10px] font-semibold text-center")).build().with_overflow_scroll())), content: Box::new(View::col().child(View::col().style("w-96 gap-2").child(View::row().style("w-96 items-center justify-between").child(View::text_styled("虚拟桌面切换".to_string(), "text-sm font-medium text-foreground")).child(View::text_styled("Ctrl+Alt+←/→".to_string(), "text-xs text-muted-foreground")).build().with_overflow_scroll()).child(View::row().style("w-96 gap-2 items-center").children(self.__wm_workspaces.iter().map(|ws| { View::button(format!("{}", ws["name"].as_str().unwrap_or_default().to_string())).style(if ws["current"].as_str().unwrap_or_default().to_string() == ("1".to_string().as_str()) { "w-28 h-12 rounded-xl bg-primary text-primary-foreground text-sm font-medium".to_string() } else { "w-28 h-12 rounded-xl bg-muted/60 text-foreground hover:bg-primary/15 text-sm".to_string() }.as_str()).on_click(|_| DesktopMsg::SetWorkspace(ws["id"].as_str().unwrap_or_default().to_string())).build() }).collect::<Vec<_>>()).child(View::button("＋ 新建桌面").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-28 h-12 rounded-xl bg-muted text-foreground hover:bg-primary/20 text-xs font-medium").on_click(|_| DesktopMsg::WorkspaceAdd).build()).build().with_overflow_scroll()).child(View::row().style("w-96 gap-1").child(View::button("窗口切换").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-8 rounded-lg bg-muted/60 text-foreground hover:bg-primary/20 text-xs").on_click(|_| DesktopMsg::SwitcherToggle).build()).child(View::button("工作模板").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-8 rounded-lg bg-muted/60 text-foreground hover:bg-primary/20 text-xs").on_click(|_| DesktopMsg::WorkspaceTemplate("work".to_string())).build()).child(View::button("休闲模板").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-8 rounded-lg bg-muted/60 text-foreground hover:bg-primary/20 text-xs").on_click(|_| DesktopMsg::WorkspaceTemplate("leisure".to_string())).build()).child(View::button("复制布局").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-8 rounded-lg bg-muted/60 text-foreground hover:bg-primary/15 text-xs").on_click(|_| DesktopMsg::WorkspaceDuplicate(active["id"].as_str().unwrap_or_default().to_string())).build()).child(View::button("删除当前区").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-8 rounded-lg bg-muted/60 text-foreground hover:bg-destructive/20 text-xs").on_click(|_| DesktopMsg::WorkspaceDelete(active["id"].as_str().unwrap_or_default().to_string())).build()).build().with_overflow_scroll()).child(View::row().style("w-96 gap-1").child(View::button("确认迁移删除").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-7 rounded-lg bg-muted/40 text-foreground hover:bg-destructive/20 text-xs").on_click(|_| DesktopMsg::WorkspaceDeleteConfirm).build()).child(View::button("取消删除").style("rounded-md hover:bg-secondary hover:text-secondary-foreground flex-1 h-7 rounded-lg bg-muted/40 text-foreground hover:bg-primary/10 text-xs").on_click(|_| DesktopMsg::WorkspaceDeleteCancel).build()).build().with_overflow_scroll()).child(View::text_styled("Ctrl+Alt+N 新建  ·  Ctrl+Alt+D 显示桌面  ·  Alt+Tab 窗口切换".to_string(), "text-xs text-muted-foreground")).build().with_overflow_scroll()).style("p-3 border rounded-xl bg-card w-auto").build()), placement: match self.__dock_pop_start.to_ascii_lowercase().as_str() { "bottom" => auto_ui_runtime::ui::view::PopoverPlacement::Bottom, "bottom-start" => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, "bottom-end" => auto_ui_runtime::ui::view::PopoverPlacement::BottomEnd, "top" => auto_ui_runtime::ui::view::PopoverPlacement::Top, "top-start" => auto_ui_runtime::ui::view::PopoverPlacement::TopStart, "top-end" => auto_ui_runtime::ui::view::PopoverPlacement::TopEnd, "left" => auto_ui_runtime::ui::view::PopoverPlacement::Left, "right" => auto_ui_runtime::ui::view::PopoverPlacement::Right, "pointer" => auto_ui_runtime::ui::view::PopoverPlacement::Pointer, _ => auto_ui_runtime::ui::view::PopoverPlacement::Bottom }, open: (self.workspace_open.as_str()) == ("1".to_string().as_str()), on_dismiss: Some(DesktopMsg::WinMenuClose) } } else { View::Empty } }).collect::<Vec<_>>()).build().with_overflow_scroll()).children(self.__dock_pinned.iter().map(|p| { View::col().style("w-12 h-14 justify-start pt-1.5").child(View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::button(format!("\u{EE01}{}\u{EE02}{}", p["icon"].as_str().unwrap_or_default().to_string(), "")).style(if (self.__wm_focused_app.as_str()) == (format!("{}{}", "", __at_str(&(p["id"]))).as_str()) { "h-11 w-11 px-0 text-4xl rounded-xl bg-white/50 text-foreground hover:bg-white/50".to_string() } else { "h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/50".to_string() }.as_str()).on_click(|_| DesktopMsg::ActivateApp(p["id"].as_str().unwrap_or_default().to_string())).on_right_click(|_| DesktopMsg::PinMenu(p["id"].as_str().unwrap_or_default().to_string())).build())), content: Box::new(View::col().child(View::col().style("w-40 gap-1").child(View::button("取消固定").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-foreground hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::DockUnpin(p["id"].as_str().unwrap_or_default().to_string())).build()).child(View::col().children(self.__wm_wins.iter().map(|w| { if w["app"].as_str().unwrap_or_default() == p["id"].as_str().unwrap_or_default() { View::col().child(View::button(format!("{}", format!("{}{}", "聚焦 ", __at_str(&(w["title"]))))).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-foreground hover:bg-primary/10 text-left truncate max-w-full").on_click(|_| DesktopMsg::WinFocus(w["wid"].as_str().unwrap_or_default().to_string())).build()).child(View::col().children(self.__wm_workspaces.iter().map(|ws| { if ws["id"].as_str().unwrap_or_default() != w["workspace"].as_str().unwrap_or_default() { View::button(format!("{}", format!("{}{}", "移至桌面 ", __at_str(&(ws["label"]))))).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-40 h-9 rounded-md text-sm bg-muted text-foreground hover:bg-primary/20").on_click(|_| DesktopMsg::MoveWindow(w["wid"].as_str().unwrap_or_default().to_string(), ws["id"].as_str().unwrap_or_default().to_string())).build() } else { View::Empty } }).collect::<Vec<_>>()).build()).child(View::button(format!("{}", format!("{}{}", "关闭 ", __at_str(&(w["title"]))))).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-error hover:bg-primary/10 text-left truncate max-w-full").on_click(|_| DesktopMsg::WinClose(w["wid"].as_str().unwrap_or_default().to_string())).build()).build() } else { View::Empty } }).collect::<Vec<_>>()).build()).build().with_overflow_scroll()).style("p-1 border rounded bg-card w-auto").build()), placement: match self.__dock_pop_place.to_ascii_lowercase().as_str() { "bottom" => auto_ui_runtime::ui::view::PopoverPlacement::Bottom, "bottom-start" => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, "bottom-end" => auto_ui_runtime::ui::view::PopoverPlacement::BottomEnd, "top" => auto_ui_runtime::ui::view::PopoverPlacement::Top, "top-start" => auto_ui_runtime::ui::view::PopoverPlacement::TopStart, "top-end" => auto_ui_runtime::ui::view::PopoverPlacement::TopEnd, "left" => auto_ui_runtime::ui::view::PopoverPlacement::Left, "right" => auto_ui_runtime::ui::view::PopoverPlacement::Right, "pointer" => auto_ui_runtime::ui::view::PopoverPlacement::Pointer, _ => auto_ui_runtime::ui::view::PopoverPlacement::Bottom }, open: (self.win_menu.as_str()) == (format!("{}{}", "app:", __at_str(&(p["id"]))).as_str()), on_dismiss: Some(DesktopMsg::WinMenuClose) }).child(if self.__wm_focused_app == p["id"].as_str().unwrap_or_default() { View::col().style("h-1 w-11 rounded-full bg-primary mt-[3px]").build().with_overflow_scroll() } else { if p["running"].as_str().unwrap_or_default() == "1" { View::col().style("h-1 w-11 rounded-full bg-muted-foreground/60 mt-[3px]").build().with_overflow_scroll() } else { View::col().style("h-1 w-6 mt-[3px]").build().with_overflow_scroll() } }).build().with_overflow_scroll() }).collect::<Vec<_>>()).children(self.__wm_wins.iter().map(|w| { if w["native"].as_str().unwrap_or_default() == "1" { View::row().style("items-center gap-1").child(View::MouseArea { content: Box::new(View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::button(format!("{}", w["title"].as_str().unwrap_or_default().to_string())).style("h-10 max-w-32 truncate px-2 text-sm rounded-xl bg-transparent text-foreground hover:bg-white/50").on_click(|_| DesktopMsg::NativeFocus(w["wid"].as_str().unwrap_or_default().to_string())).on_right_click(|_| DesktopMsg::WinMenu(w["wid"].as_str().unwrap_or_default().to_string())).build())), content: Box::new(View::col().child(View::col().style("w-36 gap-1").child(View::button("聚焦").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-foreground hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::NativeFocus(w["wid"].as_str().unwrap_or_default().to_string())).build()).child(View::button("关闭").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-error hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::NativeClose(w["wid"].as_str().unwrap_or_default().to_string())).build()).build().with_overflow_scroll()).style("p-1 border rounded bg-card w-auto").build()), placement: match self.__dock_pop_place.to_ascii_lowercase().as_str() { "bottom" => auto_ui_runtime::ui::view::PopoverPlacement::Bottom, "bottom-start" => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, "bottom-end" => auto_ui_runtime::ui::view::PopoverPlacement::BottomEnd, "top" => auto_ui_runtime::ui::view::PopoverPlacement::Top, "top-start" => auto_ui_runtime::ui::view::PopoverPlacement::TopStart, "top-end" => auto_ui_runtime::ui::view::PopoverPlacement::TopEnd, "left" => auto_ui_runtime::ui::view::PopoverPlacement::Left, "right" => auto_ui_runtime::ui::view::PopoverPlacement::Right, "pointer" => auto_ui_runtime::ui::view::PopoverPlacement::Pointer, _ => auto_ui_runtime::ui::view::PopoverPlacement::Bottom }, open: (self.win_menu) == (__at_str(&(w["wid"]))), on_dismiss: Some(DesktopMsg::WinMenuClose) }), on_enter: None, on_exit: None, on_double_click: None, on_click: None, on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None }).build().with_overflow_scroll() } else { if w["pinned"].as_str().unwrap_or_default() == "1" || w["dup_app"].as_str().unwrap_or_default() == "1" { View::col().build() } else { View::col().style("w-12 h-14 justify-start pt-1.5").child(View::MouseArea { content: Box::new(View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::button(format!("\u{EE01}{}\u{EE02}{}", w["icon"].as_str().unwrap_or_default().to_string(), "")).style(if (w["focused"].as_str().unwrap_or_default().to_string()) == ("1".to_string()) { "h-11 w-11 px-0 text-4xl rounded-xl bg-white/50 text-foreground hover:bg-white/50".to_string() } else { "h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/50".to_string() }.as_str()).on_click(|_| DesktopMsg::IconClick(w["wid"].as_str().unwrap_or_default().to_string())).on_right_click(|_| DesktopMsg::WinMenu(w["wid"].as_str().unwrap_or_default().to_string())).build())), content: Box::new(View::col().child(if self.win_menu == w["wid"].as_str().unwrap_or_default() { View::col().style("w-36 gap-1").child(View::button("聚焦").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-foreground hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::WinFocus(w["wid"].as_str().unwrap_or_default().to_string())).build()).child(View::button("最小化").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-foreground hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::WinMin(w["wid"].as_str().unwrap_or_default().to_string())).build()).child(View::col().children(self.__wm_workspaces.iter().map(|ws| { if ws["id"].as_str().unwrap_or_default() != w["workspace"].as_str().unwrap_or_default() { View::button(format!("{}", format!("{}{}", "移至桌面 ", __at_str(&(ws["label"]))))).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-36 h-9 rounded-md text-sm bg-muted text-foreground hover:bg-primary/20").on_click(|_| DesktopMsg::MoveWindow(w["wid"].as_str().unwrap_or_default().to_string(), ws["id"].as_str().unwrap_or_default().to_string())).build() } else { View::Empty } }).collect::<Vec<_>>()).build()).child(View::button("关闭").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-error hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::WinClose(w["wid"].as_str().unwrap_or_default().to_string())).build()).child(if w["app"].as_str().unwrap_or_default() != "" { View::button("固定到任务栏").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-2 text-sm rounded-md bg-transparent text-foreground hover:bg-primary/10 text-left").on_click(|_| DesktopMsg::DockPin(w["app"].as_str().unwrap_or_default().to_string())).build() } else { View::Empty }).build().with_overflow_scroll() } else { View::col().style("gap-1").child(View::col().children(self.__wm_wins.iter().map(|win| { if win["app"].as_str().unwrap_or_default() == w["app"].as_str().unwrap_or_default() { View::MouseArea { content: Box::new(View::WindowThumbnail { wid: win["wid"].as_str().unwrap_or_default().to_string(), fallback_icon: win["icon"].as_str().unwrap_or_default().to_string(), style: auto_ui_runtime::ui::style::Style::parse("w-48 h-28 rounded").ok() }), on_enter: None, on_exit: None, on_double_click: None, on_click: Some(DesktopMsg::WinFocus(win["wid"].as_str().unwrap_or_default().to_string())), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None } } else { View::Empty } }).collect::<Vec<_>>()).build()).build().with_overflow_scroll() }).style("p-1 border rounded bg-card w-auto").build()), placement: match self.__dock_pop_place.to_ascii_lowercase().as_str() { "bottom" => auto_ui_runtime::ui::view::PopoverPlacement::Bottom, "bottom-start" => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, "bottom-end" => auto_ui_runtime::ui::view::PopoverPlacement::BottomEnd, "top" => auto_ui_runtime::ui::view::PopoverPlacement::Top, "top-start" => auto_ui_runtime::ui::view::PopoverPlacement::TopStart, "top-end" => auto_ui_runtime::ui::view::PopoverPlacement::TopEnd, "left" => auto_ui_runtime::ui::view::PopoverPlacement::Left, "right" => auto_ui_runtime::ui::view::PopoverPlacement::Right, "pointer" => auto_ui_runtime::ui::view::PopoverPlacement::Pointer, _ => auto_ui_runtime::ui::view::PopoverPlacement::Bottom }, open: (self.dock_hover) == (__at_str(&(w["wid"]))) && (self.win_menu.as_str()) == ("".to_string().as_str()) || (self.win_menu) == (__at_str(&(w["wid"]))), on_dismiss: Some(DesktopMsg::WinMenuClose) }), on_enter: Some(DesktopMsg::HoverWin(w["wid"].as_str().unwrap_or_default().to_string())), on_exit: None, on_double_click: None, on_click: Some(DesktopMsg::IconClick(w["wid"].as_str().unwrap_or_default().to_string())), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None }).child(if w["focused"].as_str().unwrap_or_default() == "1" { View::col().style("h-1 w-11 rounded-full bg-primary mt-[3px]").build().with_overflow_scroll() } else { View::col().style("h-1 w-11 rounded-full bg-muted-foreground/60 mt-[3px]").build().with_overflow_scroll() }).build().with_overflow_scroll() } } }).collect::<Vec<_>>()).child(View::container(View::Empty).style("flex-1 h-8").build()).child(View::button("\u{EE01}iconfile:layout-grid\u{EE02}".to_string()).style(if (self.__wm_layout.as_str()) == ("grid".to_string().as_str()) { "h-11 w-11 px-0 text-4xl rounded-xl bg-white/50 text-foreground hover:bg-white/50".to_string() } else { "h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/50".to_string() }.as_str()).on_click(|_| DesktopMsg::LayoutGrid).build()).child(View::button("\u{EE01}iconfile:layout-stack\u{EE02}".to_string()).style(if (self.__wm_layout.as_str()) == ("master-stack".to_string().as_str()) { "h-11 w-11 px-0 text-4xl rounded-xl bg-white/50 text-foreground hover:bg-white/50".to_string() } else { "h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/50".to_string() }.as_str()).on_click(|_| DesktopMsg::LayoutStack).build()).child(View::col().style("w-44 gap-1 px-2 py-0 rounded-xl bg-white/5 border border-white/10").child(View::row().style("items-center gap-1").child(View::button("\u{EE01}lucide:shield#6ee7b7\u{EE02}".to_string()).style(if (self.__wm_tray_open.as_str()) == ("1".to_string().as_str()) { "w-7 h-6 px-0 text-sm rounded-md bg-primary/30 text-primary-foreground".to_string() } else { "w-7 h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20".to_string() }.as_str()).on_click(|_| DesktopMsg::TrayToggle).build()).child(View::button("\u{EE01}lucide:wifi#7dd3fc\u{EE02}".to_string()).style(if (self.__wm_tray_privacy.as_str()) == ("1".to_string().as_str()) { "w-7 h-6 px-0 text-sm rounded-md bg-error/25 text-error".to_string() } else { "w-7 h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20".to_string() }.as_str()).on_click(|_| DesktopMsg::TrayToggle).build()).child(View::button("\u{EE01}lucide:volume-2#e2e8f0\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-7 h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20").on_click(|_| DesktopMsg::TrayToggle).build()).child(View::button(format!("{}", self.__wm_tray_input)).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-7 h-6 px-0 text-[10px] font-semibold rounded-md bg-white/10 text-[#c7ceff] border border-white/20 hover:bg-primary/25").on_click(|_| DesktopMsg::TrayInputCycle).build()).child(if self.__wm_tray_battery == "1" { View::button("\u{EE01}lucide:battery#6ee7b7\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-7 h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20").on_click(|_| DesktopMsg::TrayToggle).build() } else { View::button("\u{EE01}lucide:sliders#cbd5e1\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-7 h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20").on_click(|_| DesktopMsg::TrayToggle).build() }).build().with_overflow_scroll()).child(View::row().style("items-center gap-1").child(View::button("\u{EE01}lucide:pencil#cbd5e1\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-7 h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20").on_click(|_| DesktopMsg::DesktopEditToggle).build()).child(View::button("\u{EE01}lucide:sparkles#fcd34d\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-7 h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20").on_click(|_| DesktopMsg::IslandToggle).build()).child(View::button("\u{EE01}lucide:layout-dashboard#a5b4fc\u{EE02}".to_string()).style(if (self.__wm_dashboard.as_str()) == ("1".to_string().as_str()) { "w-7 h-6 px-0 text-sm rounded-md bg-white/25 text-foreground hover:bg-white/25".to_string() } else { "w-7 h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20".to_string() }.as_str()).on_click(|_| DesktopMsg::DashboardToggle).build()).child(View::col().style("relative w-7 h-6").child(View::button("\u{EE01}lucide:bell#fdba74\u{EE02}".to_string()).style(if (self.__wm_notes_visible.as_str()) == ("1".to_string().as_str()) { "w-7 h-6 px-0 text-sm rounded-md bg-white/25 text-foreground hover:bg-white/25".to_string() } else { "w-7 h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20".to_string() }.as_str()).on_click(|_| DesktopMsg::NotificationToggle).build()).child(if self.__wm_notes_badge != "" { View::text_styled(format!("{}", self.__wm_notes_badge), "absolute -top-1 -right-1 h-4 w-4 px-0 rounded-full bg-error text-white text-[10px] font-semibold text-center") } else { View::Empty }).build().with_overflow_scroll()).child(View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::button("\u{EE01}lucide:power#fca5a5\u{EE02}".to_string()).style(if (self.shutdown_ask.as_str()) == ("1".to_string().as_str()) { "w-7 h-6 px-0 text-sm rounded-md bg-white/25 text-foreground hover:bg-white/25".to_string() } else { "w-7 h-6 px-0 text-sm rounded-md bg-transparent text-foreground hover:bg-white/20".to_string() }.as_str()).on_click(|_| DesktopMsg::ShutdownRequest).build())), content: Box::new(View::col().child(View::col().style("w-52 gap-2").child(View::text_styled("系统与会话".to_string(), "text-sm font-medium text-foreground")).child(View::button("⚙ 系统设置").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-52 h-8 px-3 text-sm rounded-md bg-muted/60 text-foreground hover:bg-primary/20 text-left").on_click(|_| DesktopMsg::OpenSettingsPanel).build()).child(View::text_styled("退出 Auto 桌面？".to_string(), "text-xs text-muted-foreground")).child(View::row().style("gap-2").child(View::button("取消").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 px-3 text-sm rounded-md bg-transparent text-foreground hover:bg-white/50").on_click(|_| DesktopMsg::ShutdownCancel).build()).child(View::button("退出").style("bg-primary text-primary-foreground font-medium rounded-md hover:bg-primary/90 h-8 px-3 text-sm rounded-md bg-primary text-primary-foreground hover:bg-primary/90").on_click(|_| DesktopMsg::ShutdownConfirm).build()).build().with_overflow_scroll()).build().with_overflow_scroll()).style("p-3 border rounded-xl bg-card w-auto").build()), placement: match self.__dock_pop_place.to_ascii_lowercase().as_str() { "bottom" => auto_ui_runtime::ui::view::PopoverPlacement::Bottom, "bottom-start" => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, "bottom-end" => auto_ui_runtime::ui::view::PopoverPlacement::BottomEnd, "top" => auto_ui_runtime::ui::view::PopoverPlacement::Top, "top-start" => auto_ui_runtime::ui::view::PopoverPlacement::TopStart, "top-end" => auto_ui_runtime::ui::view::PopoverPlacement::TopEnd, "left" => auto_ui_runtime::ui::view::PopoverPlacement::Left, "right" => auto_ui_runtime::ui::view::PopoverPlacement::Right, "pointer" => auto_ui_runtime::ui::view::PopoverPlacement::Pointer, _ => auto_ui_runtime::ui::view::PopoverPlacement::Bottom }, open: (self.shutdown_ask.as_str()) == ("1".to_string().as_str()), on_dismiss: Some(DesktopMsg::ShutdownCancel) }).build().with_overflow_scroll()).build().with_overflow_scroll()).child(View::MouseArea { content: Box::new(View::col().style("items-center px-2 cursor-pointer gap-0").child(View::text_styled(format!("{}", self.__wm_clock), "text-sm font-semibold text-white tabular-nums leading-tight")).child(View::text_styled(format!("{}", self.__wm_date), "text-[10px] text-white/60 tabular-nums leading-tight")).build().with_overflow_scroll()), on_enter: None, on_exit: None, on_double_click: None, on_click: Some(DesktopMsg::TrayClockToggle), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None }).child(View::MouseArea { content: Box::new(View::col().style(if (self.sliver_hover.as_str()) == ("1".to_string().as_str()) { "w-2 h-full border-l border-border bg-foreground/10".to_string() } else { "w-2 h-full border-l border-border".to_string() }.as_str()).build().with_overflow_scroll()), on_enter: Some(DesktopMsg::SliverHover), on_exit: Some(DesktopMsg::SliverUnhover), on_double_click: None, on_click: Some(DesktopMsg::ShowDesktopToggle), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None }).child(View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Point { x: (self.__sliver_tip_x ) as f32, y: (self.__sliver_tip_y ) as f32 }, content: Box::new(View::col().child(if self.__wm_showdesk == "1" { View::text_styled("恢复桌面".to_string(), "text-xs text-muted-foreground") } else { View::text_styled("显示桌面".to_string(), "text-xs text-muted-foreground") }).style("px-2 py-1 rounded bg-card border w-auto").build()), placement: auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, open: (self.sliver_hover.as_str()) == ("1".to_string().as_str()), on_dismiss: None }).build().with_overflow_scroll() } } else { View::Empty }).child(if self.__wm_variant_id == "split_top_bar_dock" { View::row().style("w-full h-16 flex items-center justify-center pb-2").child(View::row().style("h-14 px-3 items-center gap-2 rounded-2xl bg-[#111a24]/86 border border-white/15").child(View::button("\u{EE01}iconfile:launcher\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/25").on_click(|_| DesktopMsg::SummonLauncher).build()).child(View::button("\u{EE01}iconfile:desktop-switch\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/25").on_click(|_| DesktopMsg::SwitcherToggle).build()).children(self.__dock_pinned.iter().map(|p| { View::button(format!("\u{EE01}{}\u{EE02}{}", p["icon"].as_str().unwrap_or_default().to_string(), "")).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/25").on_click(|_| DesktopMsg::ActivateApp(p["id"].as_str().unwrap_or_default().to_string())).build() }).collect::<Vec<_>>()).children(self.__wm_wins.iter().map(|w| { View::button(format!("{}", w["title"].as_str().unwrap_or_default().to_string())).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-9 px-3 text-xs font-medium rounded-xl bg-white/10 text-white hover:bg-primary/30").on_click(|_| DesktopMsg::WinFocus(w["wid"].as_str().unwrap_or_default().to_string())).build() }).collect::<Vec<_>>()).child(View::button("\u{EE01}iconfile:layout-grid\u{EE02}".to_string()).style(if (self.__wm_layout.as_str()) == ("grid".to_string().as_str()) { "h-11 w-11 px-0 text-4xl rounded-xl bg-white/25 text-foreground hover:bg-white/25".to_string() } else { "h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/25".to_string() }.as_str()).on_click(|_| DesktopMsg::LayoutGrid).build()).child(View::button("\u{EE01}iconfile:layout-stack\u{EE02}".to_string()).style(if (self.__wm_layout.as_str()) == ("master-stack".to_string().as_str()) { "h-11 w-11 px-0 text-4xl rounded-xl bg-white/25 text-foreground hover:bg-white/25".to_string() } else { "h-11 w-11 px-0 text-4xl rounded-xl bg-transparent text-foreground hover:bg-white/25".to_string() }.as_str()).on_click(|_| DesktopMsg::LayoutStack).build()).build().with_overflow_scroll()).build().with_overflow_scroll() } else { View::Empty }).build().with_overflow_scroll()
    }

    fn key_bindings(&self) -> std::collections::HashMap<String, String> {
        let mut bindings = std::collections::HashMap::new();
        bindings.insert("Escape".to_string(), ".WinMenuClose".to_string());
        bindings
    }

    fn key_message(&self, key: &str) -> Option<Self::Msg> {
        match key {
            "Escape" => Some(DesktopMsg::WinMenuClose),
            _ => None,
        }
    }

    fn state_snapshot(&self) -> std::collections::HashMap<String, auto_ui_runtime::ui::auto_val::Value> {
        let mut m = std::collections::HashMap::new();
        m.insert("__desktop_cmd".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__desktop_cmd));
        m.insert("__wm_running".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_running));
        m.insert("__wm_focused_app".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_focused_app));
        m.insert("__wm_notes_visible".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_notes_visible));
        m.insert("__wm_tray_input".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_tray_input));
        m.insert("__wm_tray_status".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_tray_status));
        m.insert("__wm_tray_privacy".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_tray_privacy));
        m.insert("__wm_tray_open".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_tray_open));
        m.insert("__wm_tray_battery".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_tray_battery));
        m.insert("__wm_variant_id".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_variant_id));
        m.insert("__wm_variant_trial_secs".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_variant_trial_secs));
        m.insert("__wm_variant_safe_mode".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_variant_safe_mode));
        m.insert("__wm_dashboard".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_dashboard));
        m.insert("__wm_meta".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_meta));
        m.insert("__wm_fp".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_fp));
        m.insert("__wm_notes_unread".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_notes_unread));
        m.insert("__wm_notes_badge".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_notes_badge));
        m.insert("__dock_pinned_csv".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__dock_pinned_csv));
        m.insert("__wm_settings_open".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_settings_open));
        m.insert("__wm_showdesk".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_showdesk));
        m.insert("__wm_layout".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_layout));
        m.insert("__dock_position".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__dock_position));
        m.insert("__dock_enabled".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__dock_enabled));
        m.insert("__dock_root_align".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__dock_root_align));
        m.insert("__dock_border".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__dock_border));
        m.insert("__dock_pop_place".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__dock_pop_place));
        m.insert("__dock_pop_start".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__dock_pop_start));
        m.insert("__wm_clock".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_clock));
        m.insert("__wm_date".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_date));
        m.insert("dock_hover".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.dock_hover));
        m.insert("sliver_hover".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.sliver_hover));
        m.insert("__sliver_tip_x".to_string(), auto_ui_runtime::ui::auto_val::Value::Float(self.__sliver_tip_x as f64));
        m.insert("__sliver_tip_y".to_string(), auto_ui_runtime::ui::auto_val::Value::Float(self.__sliver_tip_y as f64));
        m.insert("win_menu".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.win_menu));
        m.insert("shutdown_ask".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.shutdown_ask));
        m.insert("workspace_open".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.workspace_open));
        m
    }
}


// Auto-generated from Auto language
// DO NOT EDIT - changes will be overwritten


#[derive(Clone, Debug, PartialEq)]
pub enum DesktopSurfaceMsg {
    Init,
    ActivateApp(String),
    IconMenu(String),
    IconPress(String),
    BlankPress,
    BlankDrop,
    MenuOpen,
    MenuRemove,
    MenuWallpaper,
    BlankMenu,
    PickerApply(String),
    ToggleDashboardBlank,
    EditDesktopBlank,
    PickerPreview(String),
    PickerBack,
    PickerNav(String),
    PickerBrowse,
    PickerDismiss,
    ResetIconsBlank,
    SendCmd(String),
    BlankClose,
    MenuClose,
    MenuWallpaperBlank,
    OpenSettingsBlank,
    RunningSync,
    ThemeAutoDark,
    ThemeAutoLight,
    ThemeAutoSystem,
    ThemeDarkBlank,
    ThemeLightBlank,
    ThemeSolarizedDark,
    ThemeSolarizedLight,
    ThemeSolarizedSystem,
}

#[derive(Clone, Debug)]
pub struct DesktopSurface {
    pub __desktop_cmd: String,
    pub __desktop_bg: String,
    pub __desktop_icons: Vec<serde_json::Value>,
    pub __desktop_hidden: String,
    pub __desktop_cells: Vec<serde_json::Value>,
    pub __desktop_cell_ids: Vec<serde_json::Value>,
    pub __desktop_cell_cs: Vec<serde_json::Value>,
    pub __desktop_cell_rs: Vec<serde_json::Value>,
    pub menu_id: String,
    pub drag_id: String,
    pub drag_icon: String,
    pub drop_c: String,
    pub drop_r: String,
    pub drag_moved: String,
    pub __desktop_label_dark: String,
    pub blank_menu: String,
    pub __theme_family: String,
    pub __theme_mode: String,
    pub __theme_status: String,
    pub __theme_error: String,
    pub __desktop_cursor_x: f32,
    pub __desktop_cursor_y: f32,
    pub sel_id: String,
    pub launching: String,
    pub __wm_running: String,
    pub __wm_dashboard: String,
    pub __wp_picker: String,
    pub __wp_preview: String,
    pub __wp_dir: String,
    pub __wp_current: String,
    pub __wp_items: Vec<serde_json::Value>,
    pub __wp_visible: Vec<serde_json::Value>,
    pub __wp_x: f32,
    pub __wp_y: f32,
    pub wp_paths: Vec<serde_json::Value>,
    pub __dock_position: String,
    pub __desktop_inset_pad: String,
}

impl DesktopSurface {
    #[allow(dead_code)]
    pub fn __new_uninit() -> Self {
        Self {
            __desktop_cmd: "".to_string(),
            __desktop_bg: "".to_string(),
            __desktop_icons: vec![],
            __desktop_hidden: "".to_string(),
            __desktop_cells: vec![],
            __desktop_cell_ids: vec![],
            __desktop_cell_cs: vec![],
            __desktop_cell_rs: vec![],
            menu_id: "".to_string(),
            drag_id: "".to_string(),
            drag_icon: "".to_string(),
            drop_c: "".to_string(),
            drop_r: "".to_string(),
            drag_moved: "".to_string(),
            __desktop_label_dark: "".to_string(),
            blank_menu: "".to_string(),
            __theme_family: "".to_string(),
            __theme_mode: "".to_string(),
            __theme_status: "".to_string(),
            __theme_error: "".to_string(),
            __desktop_cursor_x: 0.0,
            __desktop_cursor_y: 0.0,
            sel_id: "".to_string(),
            launching: "".to_string(),
            __wm_running: "".to_string(),
            __wm_dashboard: "".to_string(),
            __wp_picker: "".to_string(),
            __wp_preview: "".to_string(),
            __wp_dir: "".to_string(),
            __wp_current: "".to_string(),
            __wp_items: vec![],
            __wp_visible: vec![],
            __wp_x: 0.0,
            __wp_y: 0.0,
            wp_paths: vec![],
            __dock_position: "bottom".to_string(),
            __desktop_inset_pad: "p-4".to_string(),
        }
    }
    #[allow(dead_code)]
    pub fn __init_after_sync(&mut self) {
        self.on(DesktopSurfaceMsg::Init);
    }
    pub fn new() -> Self {
        let mut __self = Self::__new_uninit();
        __self.__init_after_sync();
        __self
    }
}
impl Default for DesktopSurface {
    fn default() -> Self { Self::new() }
}

impl Component for DesktopSurface {
    type Msg = DesktopSurfaceMsg;

    fn on(&mut self, msg: Self::Msg) {
        match msg {
            DesktopSurfaceMsg::ActivateApp(app) => {
                self.on(DesktopSurfaceMsg::SendCmd(format!("{}{}", "activate\t", app)));
                if (self.__wm_running).contains(&"__editing__".to_string()) == false { self.launching = app.clone(); };
            }
            DesktopSurfaceMsg::BlankClose => {
                self.blank_menu = "".to_string();
            }
            DesktopSurfaceMsg::BlankDrop => {
                if (self.drag_id.as_str()) != ("".to_string().as_str()) { self.on(DesktopSurfaceMsg::SendCmd(format!("{}{}", "desktop_icon_drop_at\t", self.drag_id))); self.drag_id = "".to_string(); };
            }
            DesktopSurfaceMsg::BlankMenu => {
                self.blank_menu = "1".to_string();
            }
            DesktopSurfaceMsg::BlankPress => {
                self.menu_id = "".to_string();
                self.blank_menu = "".to_string();
                self.sel_id = "".to_string();
            }
            DesktopSurfaceMsg::EditDesktopBlank => {
                self.blank_menu = "".to_string();
                self.menu_id = "".to_string();
                self.launching = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("desktop_edit_toggle".to_string()));
            }
            DesktopSurfaceMsg::IconMenu(id) => {
                self.menu_id = id.clone();
            }
            DesktopSurfaceMsg::IconPress(id) => {
                self.sel_id = id.clone();
                if (self.drag_id.as_str()) == ("".to_string().as_str()) { self.drag_id = id.clone(); self.on(DesktopSurfaceMsg::SendCmd(format!("{}{}", "desktop_icon_drag_start\t", id))); };
            }
            DesktopSurfaceMsg::MenuClose => {
                self.menu_id = "".to_string();
            }
            DesktopSurfaceMsg::MenuOpen => {
                if (self.menu_id.as_str()) != ("".to_string().as_str()) { self.on(DesktopSurfaceMsg::SendCmd(format!("{}{}", "activate\t", self.menu_id))); self.menu_id = "".to_string(); };
            }
            DesktopSurfaceMsg::MenuRemove => {
                if (self.menu_id.as_str()) != ("".to_string().as_str()) { self.on(DesktopSurfaceMsg::SendCmd(format!("{}{}", "desktop_icon_remove\t", self.menu_id))); self.menu_id = "".to_string(); };
            }
            DesktopSurfaceMsg::MenuWallpaper => {
                self.menu_id = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("wallpaper_pick".to_string()));
            }
            DesktopSurfaceMsg::MenuWallpaperBlank => {
                self.blank_menu = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("wallpaper_pick".to_string()));
            }
            DesktopSurfaceMsg::OpenSettingsBlank => {
                self.blank_menu = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("open_settings".to_string()));
            }
            DesktopSurfaceMsg::PickerApply(path) => {
                self.on(DesktopSurfaceMsg::SendCmd(format!("{}{}", "set_wallpaper\t", path)));
            }
            DesktopSurfaceMsg::PickerBack => {
                self.on(DesktopSurfaceMsg::SendCmd("wallpaper_preview\t".to_string()));
            }
            DesktopSurfaceMsg::PickerBrowse => {
                self.on(DesktopSurfaceMsg::SendCmd("wallpaper_browse_dir".to_string()));
            }
            DesktopSurfaceMsg::PickerDismiss => {
                self.on(DesktopSurfaceMsg::SendCmd("wallpaper_close".to_string()));
            }
            DesktopSurfaceMsg::PickerNav(dir) => {
                self.on(DesktopSurfaceMsg::SendCmd(format!("{}{}", "wallpaper_nav\t", dir)));
            }
            DesktopSurfaceMsg::PickerPreview(path) => {
                self.on(DesktopSurfaceMsg::SendCmd(format!("{}{}", "wallpaper_preview\t", path)));
            }
            DesktopSurfaceMsg::ResetIconsBlank => {
                self.blank_menu = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("desktop_icons_reset".to_string()));
            }
            DesktopSurfaceMsg::RunningSync => {
                if (self.launching.as_str()) != ("".to_string().as_str()) { if (self.__wm_running).contains(&format!("{}{}", format!("{}{}", ",", self.launching), ",")) { self.launching = "".to_string(); }; };
            }
            DesktopSurfaceMsg::SendCmd(rec) => {
                if (self.__desktop_cmd.as_str()) != ("".to_string().as_str()) { self.__desktop_cmd = format!("{}{}", self.__desktop_cmd, "\n"); };
                self.__desktop_cmd = format!("{}{}", self.__desktop_cmd, rec);
            }
            DesktopSurfaceMsg::ThemeAutoDark => {
                self.blank_menu = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("set_theme_policy\tAuto\tdark".to_string()));
            }
            DesktopSurfaceMsg::ThemeAutoLight => {
                self.blank_menu = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("set_theme_policy\tAuto\tlight".to_string()));
            }
            DesktopSurfaceMsg::ThemeAutoSystem => {
                self.blank_menu = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("set_theme_policy\tAuto\tsystem".to_string()));
            }
            DesktopSurfaceMsg::ThemeDarkBlank => {
                self.blank_menu = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("set_theme\tdark".to_string()));
            }
            DesktopSurfaceMsg::ThemeLightBlank => {
                self.blank_menu = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("set_theme\tlight".to_string()));
            }
            DesktopSurfaceMsg::ThemeSolarizedDark => {
                self.blank_menu = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("set_theme_policy\tSolarized\tdark".to_string()));
            }
            DesktopSurfaceMsg::ThemeSolarizedLight => {
                self.blank_menu = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("set_theme_policy\tSolarized\tlight".to_string()));
            }
            DesktopSurfaceMsg::ThemeSolarizedSystem => {
                self.blank_menu = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("set_theme_policy\tSolarized\tsystem".to_string()));
            }
            DesktopSurfaceMsg::ToggleDashboardBlank => {
                self.blank_menu = "".to_string();
                self.on(DesktopSurfaceMsg::SendCmd("dashboard_toggle".to_string()));
            }
            DesktopSurfaceMsg::Init => {
                self.menu_id = "".to_string();
                self.blank_menu = "".to_string();
                if (self.launching.as_str()) != ("".to_string().as_str()) { if (self.__wm_running).contains(&format!("{}{}", format!("{}{}", ",", self.launching), ",")) == false { self.launching = "".to_string(); }; };
            }
        }
    }


    fn dispatch_named(&mut self, name: &str, arg: Option<&str>) -> bool {
        match name {
            "Init" => { self.on(DesktopSurfaceMsg::Init); true }
            "ActivateApp" => match arg { Some(a) => { self.on(DesktopSurfaceMsg::ActivateApp(a.to_string())); true }, None => false }
            "IconMenu" => match arg { Some(a) => { self.on(DesktopSurfaceMsg::IconMenu(a.to_string())); true }, None => false }
            "IconPress" => match arg { Some(a) => { self.on(DesktopSurfaceMsg::IconPress(a.to_string())); true }, None => false }
            "BlankPress" => { self.on(DesktopSurfaceMsg::BlankPress); true }
            "BlankDrop" => { self.on(DesktopSurfaceMsg::BlankDrop); true }
            "MenuOpen" => { self.on(DesktopSurfaceMsg::MenuOpen); true }
            "MenuRemove" => { self.on(DesktopSurfaceMsg::MenuRemove); true }
            "MenuWallpaper" => { self.on(DesktopSurfaceMsg::MenuWallpaper); true }
            "BlankMenu" => { self.on(DesktopSurfaceMsg::BlankMenu); true }
            "PickerApply" => match arg { Some(a) => { self.on(DesktopSurfaceMsg::PickerApply(a.to_string())); true }, None => false }
            "ToggleDashboardBlank" => { self.on(DesktopSurfaceMsg::ToggleDashboardBlank); true }
            "EditDesktopBlank" => { self.on(DesktopSurfaceMsg::EditDesktopBlank); true }
            "PickerPreview" => match arg { Some(a) => { self.on(DesktopSurfaceMsg::PickerPreview(a.to_string())); true }, None => false }
            "PickerBack" => { self.on(DesktopSurfaceMsg::PickerBack); true }
            "PickerNav" => match arg { Some(a) => { self.on(DesktopSurfaceMsg::PickerNav(a.to_string())); true }, None => false }
            "PickerBrowse" => { self.on(DesktopSurfaceMsg::PickerBrowse); true }
            "PickerDismiss" => { self.on(DesktopSurfaceMsg::PickerDismiss); true }
            "ResetIconsBlank" => { self.on(DesktopSurfaceMsg::ResetIconsBlank); true }
            "SendCmd" => match arg { Some(a) => { self.on(DesktopSurfaceMsg::SendCmd(a.to_string())); true }, None => false }
            "BlankClose" => { self.on(DesktopSurfaceMsg::BlankClose); true }
            "MenuClose" => { self.on(DesktopSurfaceMsg::MenuClose); true }
            "MenuWallpaperBlank" => { self.on(DesktopSurfaceMsg::MenuWallpaperBlank); true }
            "OpenSettingsBlank" => { self.on(DesktopSurfaceMsg::OpenSettingsBlank); true }
            "RunningSync" => { self.on(DesktopSurfaceMsg::RunningSync); true }
            "ThemeAutoDark" => { self.on(DesktopSurfaceMsg::ThemeAutoDark); true }
            "ThemeAutoLight" => { self.on(DesktopSurfaceMsg::ThemeAutoLight); true }
            "ThemeAutoSystem" => { self.on(DesktopSurfaceMsg::ThemeAutoSystem); true }
            "ThemeDarkBlank" => { self.on(DesktopSurfaceMsg::ThemeDarkBlank); true }
            "ThemeLightBlank" => { self.on(DesktopSurfaceMsg::ThemeLightBlank); true }
            "ThemeSolarizedDark" => { self.on(DesktopSurfaceMsg::ThemeSolarizedDark); true }
            "ThemeSolarizedLight" => { self.on(DesktopSurfaceMsg::ThemeSolarizedLight); true }
            "ThemeSolarizedSystem" => { self.on(DesktopSurfaceMsg::ThemeSolarizedSystem); true }
            _ => false,
        }
    }
    fn view(&self) -> View<Self::Msg> {
        View::col().style(format!("{}{}", format!("{}{}", format!("{}{}", "w-screen h-screen ", self.__desktop_inset_pad), " "), self.__desktop_bg).as_str()).child(View::MouseArea { content: Box::new(View::col().style("w-full h-full").child(View::grid().cols(8).spacing(8).children(self.__desktop_cells.iter().map(|e| { if e["spacer"].as_str().unwrap_or_default() == "1" { View::col().style("w-20 h-[72px]").build().with_overflow_scroll() } else { View::MouseArea { content: Box::new(View::col().style(if (self.sel_id) == (__at_str(&(e["id"]))) { "w-20 h-[72px] items-center justify-center gap-1 rounded-lg bg-white/20".to_string() } else { "w-20 h-[72px] items-center justify-center gap-1 hover:bg-white/10".to_string() }.as_str()).child(View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(if e["full"].as_str().unwrap_or_default() == "1" { View::col().style("w-12 h-12").child(View::image_styled({ let n = format!("{}", e["icon"].as_str().unwrap_or_default().to_string()); if n.starts_with("iconfile:") || n.starts_with("hicon:") || n.starts_with("lucide:") { n } else { format!("lucide:{}", n) } }, "w-full h-full")).build().with_overflow_scroll() } else { View::col().style(format!("{}{}", format!("{}{}", "h-12 w-12 p-3 items-center justify-center rounded-xl bg-[", __at_str(&(e["color"]))), "] border border-white/20").as_str()).child(View::image_styled({ let n = format!("{}", e["icon"].as_str().unwrap_or_default().to_string()); if n.starts_with("iconfile:") || n.starts_with("hicon:") || n.starts_with("lucide:") { n } else { format!("lucide:{}", n) } }, "w-6 h-6 text-white")).build().with_overflow_scroll() })), content: Box::new(View::col().child(if self.menu_id == e["id"].as_str().unwrap_or_default() { View::col().style("w-44 gap-1").child(View::button("打开").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-full h-8 px-2 text-sm text-left rounded-md bg-transparent text-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::MenuOpen).build()).child(View::button("从桌面移除").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-full h-8 px-2 text-sm text-left rounded-md bg-transparent text-muted-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::MenuRemove).build()).child(View::button("整理桌面").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-full h-8 px-2 text-sm text-left rounded-md bg-transparent text-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::EditDesktopBlank).build()).child(View::button("更换壁纸…").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-full h-8 px-2 text-sm text-left rounded-md bg-transparent text-muted-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::MenuWallpaper).build()).build().with_overflow_scroll() } else { View::Empty }).style("p-1 border rounded bg-card w-auto").build()), placement: auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, open: (self.menu_id) == (__at_str(&(e["id"]))), on_dismiss: Some(DesktopSurfaceMsg::MenuClose) }).child(View::text_styled(format!("{}", e["label"].as_str().unwrap_or_default().to_string()), (if (self.__desktop_bg.as_str()) == ("".to_string().as_str()) { "text-xs text-white truncate w-full text-center px-1 py-0 rounded-md bg-black/16".to_string() } else { if (self.__desktop_label_dark.as_str()) == ("1".to_string().as_str()) { "text-xs text-white truncate w-full text-center".to_string() } else { "text-xs text-foreground truncate w-full text-center".to_string() } }).as_str())).child(if self.launching == e["id"].as_str().unwrap_or_default() { View::col().style("absolute top-0.5 right-1 w-1.5 h-1.5 rounded-full bg-muted-foreground").build().with_overflow_scroll() } else { View::Empty }).on_right_click(|_| DesktopSurfaceMsg::IconMenu(e["id"].as_str().unwrap_or_default().to_string())).build().with_overflow_scroll()), on_enter: None, on_exit: None, on_double_click: Some(DesktopSurfaceMsg::ActivateApp(e["id"].as_str().unwrap_or_default().to_string())), on_click: Some(DesktopSurfaceMsg::IconPress(e["id"].as_str().unwrap_or_default().to_string())), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None } } }).collect::<Vec<_>>()).style("w-[696px]").build()).child(View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Point { x: (self.__desktop_cursor_x ) as f32, y: (self.__desktop_cursor_y ) as f32 }, content: Box::new(View::col().child(if self.drag_moved == "1" { View::col().style("w-12 h-12 opacity-60").child(View::image_styled({ let n = format!("{}", self.drag_icon); if n.starts_with("iconfile:") || n.starts_with("hicon:") || n.starts_with("lucide:") { n } else { format!("lucide:{}", n) } }, "w-full h-full")).build().with_overflow_scroll() } else { View::Empty }).style("p-0 bg-transparent w-auto").build()), placement: auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, open: (self.drag_moved.as_str()) == ("1".to_string().as_str()), on_dismiss: None }).build().with_overflow_scroll()), on_enter: None, on_exit: None, on_double_click: None, on_click: Some(DesktopSurfaceMsg::BlankPress), on_context_menu: Some(DesktopSurfaceMsg::BlankMenu), on_release: Some(DesktopSurfaceMsg::BlankDrop), on_move: None, logical_extent: None, style: auto_ui_runtime::ui::style::Style::parse("w-screen h-screen").ok() }).child(View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::col().style("w-0 h-0").build().with_overflow_scroll())), content: Box::new(View::col().child(if self.blank_menu != "" { View::col().style("w-44 gap-1").child(View::row().style("items-center gap-2 px-2 h-8").child(View::Checkbox { is_checked: (self.__wm_dashboard.as_str()) == ("1".to_string().as_str()), label: "".to_string(), on_toggle: Some(DesktopSurfaceMsg::ToggleDashboardBlank), style: Some(auto_ui_runtime::ui::style::Style::parse("w-4 h-4").unwrap()) }).child(View::text_styled("桌面小组件".to_string(), "text-sm text-foreground")).build().with_overflow_scroll()).child(View::button("整理桌面").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-full h-8 px-2 text-sm text-left rounded-md bg-transparent text-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::EditDesktopBlank).build()).child(View::button("更换壁纸…").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-full h-8 px-2 text-sm text-left rounded-md bg-transparent text-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::MenuWallpaperBlank).build()).child(View::button("显示设置").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-full h-8 px-2 text-sm text-left rounded-md bg-transparent text-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::OpenSettingsBlank).build()).child(View::button("深色主题").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-full h-8 px-2 text-sm text-left rounded-md bg-transparent text-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::ThemeDarkBlank).build()).child(View::button("浅色主题").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-full h-8 px-2 text-sm text-left rounded-md bg-transparent text-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::ThemeLightBlank).build()).child(View::text_styled("主题包（跟随/覆盖）".to_string(), "text-xs text-muted-foreground px-2 pt-1")).child(View::row().style("gap-1 px-1").child(View::button("Auto 浅").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-7 px-2 text-xs rounded-md bg-transparent text-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::ThemeAutoLight).build()).child(View::button("Auto 深").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-7 px-2 text-xs rounded-md bg-transparent text-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::ThemeAutoDark).build()).child(View::button("Auto 系统").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-7 px-2 text-xs rounded-md bg-transparent text-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::ThemeAutoSystem).build()).build().with_overflow_scroll()).child(View::row().style("gap-1 px-1").child(View::button("Solarized 浅").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-7 px-2 text-xs rounded-md bg-transparent text-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::ThemeSolarizedLight).build()).child(View::button("Solarized 深").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-7 px-2 text-xs rounded-md bg-transparent text-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::ThemeSolarizedDark).build()).child(View::button("Solarized 系统").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-7 px-2 text-xs rounded-md bg-transparent text-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::ThemeSolarizedSystem).build()).build().with_overflow_scroll()).child(if self.__theme_status != "" { View::text_styled(format!("{}", self.__theme_status), "text-xs text-muted-foreground px-2 pt-1") } else { View::Empty }).child(if self.__theme_error != "" { View::text_styled(format!("{}", self.__theme_error), "text-xs text-destructive px-2 pb-1") } else { View::Empty }).child(View::button("恢复默认图标").style("rounded-md hover:bg-secondary hover:text-secondary-foreground w-full h-8 px-2 text-sm text-left rounded-md bg-transparent text-muted-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::ResetIconsBlank).build()).build().with_overflow_scroll() } else { View::Empty }).style("p-1 border rounded bg-card w-auto").build()), placement: auto_ui_runtime::ui::view::PopoverPlacement::Pointer, open: (self.blank_menu.as_str()) != ("".to_string().as_str()), on_dismiss: Some(DesktopSurfaceMsg::BlankClose) }).child(View::Popover { anchor: auto_ui_runtime::ui::view::PopoverAnchor::Point { x: (self.__wp_x ) as f32, y: (self.__wp_y ) as f32 }, content: Box::new(View::col().child(if self.__wp_picker == "1" { View::col().child(View::row().style("w-full items-center gap-2").child(View::image_styled("lucide:image".to_string(), "w-4 h-4 text-muted-foreground")).child(View::text_styled(format!("{}", self.__wp_dir), "text-xs text-muted-foreground flex-1 truncate")).child(View::button("浏览…").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-7 px-3 text-xs rounded-lg bg-muted text-muted-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::PickerBrowse).build()).child(View::button("\u{EE01}x\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-7 w-7 px-0 rounded-lg text-muted-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::PickerDismiss).build()).build().with_overflow_scroll()).child(if self.__wp_preview == "" { View::row().style("w-full items-center gap-2").child(View::button("\u{EE01}chevron-left\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 w-8 px-0 rounded-lg hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::PickerNav("prev".to_string())).build()).children(self.__wp_visible.iter().map(|e| { View::col().style("gap-1").child(View::MouseArea { content: Box::new(View::col().style(if (__at_str(&(e["path"]))) == (self.__wp_current) { "w-[120px] h-[68px] rounded-lg border-2 border-primary".to_string() } else { "w-[120px] h-[68px] rounded-lg border-2 border-transparent".to_string() }.as_str()).child(View::image_styled(format!("{}", e["path"].as_str().unwrap_or_default().to_string()), "w-full h-full rounded-lg")).build().with_overflow_scroll()), on_enter: None, on_exit: None, on_double_click: None, on_click: Some(DesktopSurfaceMsg::PickerApply(e["path"].as_str().unwrap_or_default().to_string())), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None }).child(View::row().style("w-[120px] items-center justify-between").child(View::text_styled(format!("{}", e["name"].as_str().unwrap_or_default().to_string()), "text-[10px] text-muted-foreground truncate")).child(View::button("预览").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-5 px-1 text-[10px] rounded-md bg-transparent text-muted-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::PickerPreview(e["path"].as_str().unwrap_or_default().to_string())).build()).build().with_overflow_scroll()).build().with_overflow_scroll() }).collect::<Vec<_>>()).child(View::button("\u{EE01}chevron-right\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 w-8 px-0 rounded-lg hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::PickerNav("next".to_string())).build()).build().with_overflow_scroll() } else { View::col().style("w-full gap-2 items-center").child(View::image_styled(format!("{}", self.__wp_preview), "w-full h-[440px] rounded-lg bg-black/40")).child(View::row().style("items-center gap-2").child(View::button("\u{EE01}chevron-left\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 w-8 px-0 rounded-lg hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::PickerNav("prev".to_string())).build()).child(View::button("返回").style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-7 px-3 text-xs rounded-lg bg-muted text-muted-foreground hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::PickerBack).build()).child(View::button("\u{EE01}chevron-right\u{EE02}".to_string()).style("rounded-md hover:bg-secondary hover:text-secondary-foreground h-8 w-8 px-0 rounded-lg hover:bg-primary/10").on_click(|_| DesktopSurfaceMsg::PickerNav("next".to_string())).build()).build().with_overflow_scroll()).build().with_overflow_scroll() }).build() } else { View::Empty }).style("p-4 border rounded-xl bg-card w-[720px] gap-3").build()), placement: auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, open: (self.__wp_picker.as_str()) == ("1".to_string().as_str()), on_dismiss: Some(DesktopSurfaceMsg::PickerDismiss) }).build().with_overflow_scroll()
    }

    fn state_snapshot(&self) -> std::collections::HashMap<String, auto_ui_runtime::ui::auto_val::Value> {
        let mut m = std::collections::HashMap::new();
        m.insert("__desktop_cmd".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__desktop_cmd));
        m.insert("__desktop_bg".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__desktop_bg));
        m.insert("__desktop_hidden".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__desktop_hidden));
        m.insert("menu_id".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.menu_id));
        m.insert("drag_id".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.drag_id));
        m.insert("drag_icon".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.drag_icon));
        m.insert("drop_c".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.drop_c));
        m.insert("drop_r".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.drop_r));
        m.insert("drag_moved".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.drag_moved));
        m.insert("__desktop_label_dark".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__desktop_label_dark));
        m.insert("blank_menu".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.blank_menu));
        m.insert("__theme_family".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__theme_family));
        m.insert("__theme_mode".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__theme_mode));
        m.insert("__theme_status".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__theme_status));
        m.insert("__theme_error".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__theme_error));
        m.insert("__desktop_cursor_x".to_string(), auto_ui_runtime::ui::auto_val::Value::Float(self.__desktop_cursor_x as f64));
        m.insert("__desktop_cursor_y".to_string(), auto_ui_runtime::ui::auto_val::Value::Float(self.__desktop_cursor_y as f64));
        m.insert("sel_id".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.sel_id));
        m.insert("launching".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.launching));
        m.insert("__wm_running".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_running));
        m.insert("__wm_dashboard".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_dashboard));
        m.insert("__wp_picker".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wp_picker));
        m.insert("__wp_preview".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wp_preview));
        m.insert("__wp_dir".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wp_dir));
        m.insert("__wp_current".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wp_current));
        m.insert("__wp_x".to_string(), auto_ui_runtime::ui::auto_val::Value::Float(self.__wp_x as f64));
        m.insert("__wp_y".to_string(), auto_ui_runtime::ui::auto_val::Value::Float(self.__wp_y as f64));
        m.insert("__dock_position".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__dock_position));
        m.insert("__desktop_inset_pad".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__desktop_inset_pad));
        m
    }
}


// Auto-generated from Auto language
// DO NOT EDIT - changes will be overwritten


#[derive(Clone, Debug, PartialEq)]
pub enum SwitcherMsg {
    Init,
    RebuildMru,
    Advance,
    Back,
    Pick,
    Focus(String),
    Escape,
    Dismiss,
    KeepOpen,
    SendCmd(String),
    HoverSel(i32),
}

#[derive(Clone, Debug)]
pub struct Switcher {
    pub visible: String,
    pub hosted: String,
    pub __desktop_cmd: String,
    pub __wm_mru: Vec<serde_json::Value>,
    pub mru_wids: Vec<serde_json::Value>,
    pub mru_titles: Vec<serde_json::Value>,
    pub mru_icons: Vec<serde_json::Value>,
    pub mru_thumbs: Vec<serde_json::Value>,
    pub sel: i32,
    pub rows: Vec<serde_json::Value>,
    pub nres: i32,
}

impl Switcher {
    #[allow(dead_code)]
    pub fn __new_uninit() -> Self {
        Self {
            visible: "0".to_string(),
            hosted: "0".to_string(),
            __desktop_cmd: "".to_string(),
            __wm_mru: vec![],
            mru_wids: vec![],
            mru_titles: vec![],
            mru_icons: vec![],
            mru_thumbs: vec![],
            sel: 0,
            rows: vec![],
            nres: 0,
        }
    }
    #[allow(dead_code)]
    pub fn __init_after_sync(&mut self) {
        self.on(SwitcherMsg::Init);
    }
    pub fn new() -> Self {
        let mut __self = Self::__new_uninit();
        __self.__init_after_sync();
        __self
    }
}
impl Default for Switcher {
    fn default() -> Self { Self::new() }
}

impl Component for Switcher {
    type Msg = SwitcherMsg;

    fn on(&mut self, msg: Self::Msg) {
        match msg {
            SwitcherMsg::Advance => {
                if (self.visible.as_str()) == ("1".to_string().as_str()) { if self.nres > 0 { if self.sel < self.nres - 1 { self.sel = self.sel + 1; } else { self.sel = 0; }; }; };
            }
            SwitcherMsg::Back => {
                if (self.visible.as_str()) == ("1".to_string().as_str()) { if self.nres > 0 { if self.sel > 0 { self.sel = self.sel - 1; } else { self.sel = self.nres - 1; }; }; };
            }
            SwitcherMsg::Dismiss => {
                if (self.visible.as_str()) == ("1".to_string().as_str()) { self.on(SwitcherMsg::SendCmd("switcher_toggle".to_string())); self.on(SwitcherMsg::Escape); };
            }
            SwitcherMsg::Escape => {
                if (self.visible.as_str()) == ("1".to_string().as_str()) { self.visible = "0".to_string(); };
            }
            SwitcherMsg::Focus(wid) => {
                self.on(SwitcherMsg::SendCmd(format!("{}{}", "focus\t", wid)));
                self.visible = "0".to_string();
            }
            SwitcherMsg::HoverSel(i) => {
                if (self.visible.as_str()) == ("1".to_string().as_str()) { self.sel = i; };
            }
            SwitcherMsg::KeepOpen => {
                self.visible = "1".to_string();
            }
            SwitcherMsg::Pick => {
                if (self.visible.as_str()) == ("1".to_string().as_str()) { if self.nres > 0 { if self.sel < self.nres { self.on(SwitcherMsg::Focus(self.rows[(self.sel) as usize]["wid"].as_str().unwrap_or_default().to_string())); }; }; };
            }
            SwitcherMsg::RebuildMru => {
                self.rows = vec![];
                self.nres = 0;
                self.sel = 0;
                let mut idx = 0;
                while idx < ((self.mru_wids).len() as i32) { let mut row = serde_json::json!({"i": idx, "key": format!("{}{}", "", idx), "wid": __at_idx(&(self.mru_wids), (idx) as i64), "title": __at_idx(&(self.mru_titles), (idx) as i64), "icon": __at_idx(&(self.mru_icons), (idx) as i64), "thumb": __at_idx(&(self.mru_thumbs), (idx) as i64)}); (self.rows).push(serde_json::json!(row.clone())); idx = idx + 1; };
                self.nres = ((self.rows).len() as i32);
                if self.nres > 1 { self.sel = 1; };
            }
            SwitcherMsg::SendCmd(rec) => {
                if (self.__desktop_cmd.as_str()) != ("".to_string().as_str()) { self.__desktop_cmd = format!("{}{}", self.__desktop_cmd, "\n"); };
                self.__desktop_cmd = format!("{}{}", self.__desktop_cmd, rec);
            }
            SwitcherMsg::Init => {
                self.visible = "0".to_string();
                self.sel = 0;
                self.on(SwitcherMsg::RebuildMru);
            }
        }
    }


    fn dispatch_named(&mut self, name: &str, arg: Option<&str>) -> bool {
        match name {
            "Init" => { self.on(SwitcherMsg::Init); true }
            "RebuildMru" => { self.on(SwitcherMsg::RebuildMru); true }
            "Advance" => { self.on(SwitcherMsg::Advance); true }
            "Back" => { self.on(SwitcherMsg::Back); true }
            "Pick" => { self.on(SwitcherMsg::Pick); true }
            "Focus" => match arg { Some(a) => { self.on(SwitcherMsg::Focus(a.to_string())); true }, None => false }
            "Escape" => { self.on(SwitcherMsg::Escape); true }
            "Dismiss" => { self.on(SwitcherMsg::Dismiss); true }
            "KeepOpen" => { self.on(SwitcherMsg::KeepOpen); true }
            "SendCmd" => match arg { Some(a) => { self.on(SwitcherMsg::SendCmd(a.to_string())); true }, None => false }
            _ => false,
        }
    }
    fn view(&self) -> View<Self::Msg> {
        if self.visible == "1" { View::MouseArea { content: Box::new(View::col().style("w-full h-full flex flex-col items-center").child(View::container(View::Empty).style("h-20 w-full").build()).child(View::MouseArea { content: Box::new(View::col().style("w-full max-w-lg bg-card border rounded-2xl shadow-xl overflow-hidden").child(View::row().style("items-center gap-3 px-4 py-3 bg-card rounded-xl").child(View::text_styled("切换窗口".to_string(), "text-foreground text-base font-medium")).child(View::text_styled("当前桌面 · 最近使用".to_string(), "text-muted-foreground text-xs")).build().with_overflow_scroll()).child(View::col().style("w-full gap-1 px-2").child(if self.nres == 0 { View::text_styled("当前桌面没有打开的窗口".to_string(), "text-muted-foreground text-sm py-6") } else { View::Empty }).child(View::col().children(self.rows.iter().map(|r| { View::MouseArea { content: Box::new(View::row().style(if (self.sel) == (__at_num(&(r["key"]))) { "w-full gap-3 px-4 py-2 rounded-lg bg-muted border border-primary cursor-pointer".to_string() } else { "w-full gap-3 px-4 py-2 rounded-lg hover:bg-primary/10 cursor-pointer".to_string() }.as_str()).child(if r["thumb"].as_str().unwrap_or_default().to_string() == "1" { View::WindowThumbnail { wid: r["wid"].as_str().unwrap_or_default().to_string(), fallback_icon: "app-window".to_string(), style: auto_ui_runtime::ui::style::Style::parse("w-16 h-10 rounded").ok() } } else { View::image_styled({ let n = format!("{}", r["icon"].as_str().unwrap_or_default().to_string()); if n.starts_with("iconfile:") || n.starts_with("hicon:") || n.starts_with("lucide:") { n } else { format!("lucide:{}", n) } }, "w-10 h-10") }).child(View::text_styled(format!("{}", r["title"].as_str().unwrap_or_default().to_string()), "text-foreground text-sm font-medium truncate mt-2")).child(View::container(View::Empty).style("flex-1").build()).build().with_overflow_scroll()), on_enter: Some(SwitcherMsg::HoverSel(r["i"].as_i64().unwrap_or(0) as i32)), on_exit: None, on_double_click: None, on_click: Some(SwitcherMsg::Focus(r["wid"].as_str().unwrap_or_default().to_string())), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None } }).collect::<Vec<_>>()).build()).build().with_overflow_scroll()).child(View::row().style("items-center gap-4 px-4 py-3 bg-card rounded-xl").child(View::text_styled("Tab / ← → 选择".to_string(), "text-xs text-muted-foreground")).child(View::text_styled("Enter 切换".to_string(), "text-xs text-muted-foreground")).child(View::text_styled("Esc 取消".to_string(), "text-xs text-muted-foreground")).build().with_overflow_scroll()).build().with_overflow_scroll()), on_enter: None, on_exit: None, on_double_click: None, on_click: Some(SwitcherMsg::KeepOpen), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: auto_ui_runtime::ui::style::Style::parse("w-96").ok() }).child(View::container(View::Empty).style("h-20 w-full").build()).build().with_overflow_scroll()), on_enter: None, on_exit: None, on_double_click: None, on_click: Some(SwitcherMsg::Dismiss), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: auto_ui_runtime::ui::style::Style::parse("w-screen h-screen").ok() } } else { View::col().style("w-full h-full").build().with_overflow_scroll() }
    }

    fn key_bindings(&self) -> std::collections::HashMap<String, String> {
        let mut bindings = std::collections::HashMap::new();
        bindings.insert("ArrowLeft".to_string(), ".Back".to_string());
        bindings.insert("ArrowRight".to_string(), ".Advance".to_string());
        bindings.insert("Enter".to_string(), ".Pick".to_string());
        bindings.insert("Escape".to_string(), ".Escape".to_string());
        bindings
    }

    fn key_message(&self, key: &str) -> Option<Self::Msg> {
        match key {
            "ArrowLeft" => Some(SwitcherMsg::Back),
            "ArrowRight" => Some(SwitcherMsg::Advance),
            "Enter" => Some(SwitcherMsg::Pick),
            "Escape" => Some(SwitcherMsg::Escape),
            _ => None,
        }
    }

    fn state_snapshot(&self) -> std::collections::HashMap<String, auto_ui_runtime::ui::auto_val::Value> {
        let mut m = std::collections::HashMap::new();
        m.insert("visible".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.visible));
        m.insert("hosted".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.hosted));
        m.insert("__desktop_cmd".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__desktop_cmd));
        m.insert("sel".to_string(), auto_ui_runtime::ui::auto_val::Value::Int(self.sel));
        m.insert("nres".to_string(), auto_ui_runtime::ui::auto_val::Value::Int(self.nres));
        m
    }
}


// Auto-generated from Auto language
// DO NOT EDIT - changes will be overwritten


#[derive(Clone, Debug, PartialEq)]
pub enum NotificationCenterMsg {
    Init,
    RebuildNotes,
    Escape,
    Close,
    Dismiss(String),
    ClearAll,
    UndoClear,
    FilterAll,
    FilterUnread,
    OpenSource(String),
    RowAction(String, String),
    SendCmd(String),
}

#[derive(Clone, Debug)]
pub struct NotificationCenter {
    pub visible: String,
    pub hosted: String,
    pub __desktop_cmd: String,
    pub __wm_notes: Vec<serde_json::Value>,
    pub __wm_notes_unread: String,
    pub __panel_max_h: i32,
    pub __panel_notice: String,
    pub note_ids: Vec<serde_json::Value>,
    pub note_kinds: Vec<serde_json::Value>,
    pub note_msgs: Vec<serde_json::Value>,
    pub note_ats: Vec<serde_json::Value>,
    pub note_apps: Vec<serde_json::Value>,
    pub note_act1_ids: Vec<serde_json::Value>,
    pub note_act1_labels: Vec<serde_json::Value>,
    pub note_act2_ids: Vec<serde_json::Value>,
    pub note_act2_labels: Vec<serde_json::Value>,
    pub note_selected_id: String,
    pub note_focused_action: String,
    pub rows: Vec<serde_json::Value>,
    pub nrows: i32,
}

impl NotificationCenter {
    #[allow(dead_code)]
    pub fn __new_uninit() -> Self {
        Self {
            visible: "0".to_string(),
            hosted: "0".to_string(),
            __desktop_cmd: "".to_string(),
            __wm_notes: vec![],
            __wm_notes_unread: "".to_string(),
            __panel_max_h: 560,
            __panel_notice: "".to_string(),
            note_ids: vec![],
            note_kinds: vec![],
            note_msgs: vec![],
            note_ats: vec![],
            note_apps: vec![],
            note_act1_ids: vec![],
            note_act1_labels: vec![],
            note_act2_ids: vec![],
            note_act2_labels: vec![],
            note_selected_id: "".to_string(),
            note_focused_action: "".to_string(),
            rows: vec![],
            nrows: 0,
        }
    }
    #[allow(dead_code)]
    pub fn __init_after_sync(&mut self) {
        self.on(NotificationCenterMsg::Init);
    }
    pub fn new() -> Self {
        let mut __self = Self::__new_uninit();
        __self.__init_after_sync();
        __self
    }
}
impl Default for NotificationCenter {
    fn default() -> Self { Self::new() }
}

impl Component for NotificationCenter {
    type Msg = NotificationCenterMsg;

    fn on(&mut self, msg: Self::Msg) {
        match msg {
            NotificationCenterMsg::ClearAll => {
                self.on(NotificationCenterMsg::SendCmd("notes_clear".to_string()));
            }
            NotificationCenterMsg::Close => {
                if (self.visible.as_str()) == ("1".to_string().as_str()) { self.visible = "0".to_string(); self.on(NotificationCenterMsg::SendCmd("notes_close".to_string())); };
            }
            NotificationCenterMsg::Dismiss(id) => {
                self.on(NotificationCenterMsg::SendCmd(format!("{}{}", "notes_dismiss\t", id)));
            }
            NotificationCenterMsg::Escape => {
                self.on(NotificationCenterMsg::Close);
            }
            NotificationCenterMsg::FilterAll => {
                self.on(NotificationCenterMsg::SendCmd("notes_filter\tall".to_string()));
            }
            NotificationCenterMsg::FilterUnread => {
                self.on(NotificationCenterMsg::SendCmd("notes_filter\tunread".to_string()));
            }
            NotificationCenterMsg::OpenSource(id) => {
                if id != ("".to_string().as_str()) { self.on(NotificationCenterMsg::SendCmd(format!("{}{}", "notes_open\t", id))); };
                self.on(NotificationCenterMsg::Close);
            }
            NotificationCenterMsg::RebuildNotes => {
                self.rows = vec![];
                self.nrows = 0;
                let mut idx = 0;
                while idx < ((self.note_ids).len() as i32) { let mut id = __at_str(&(__at_idx(&(self.note_ids), (idx) as i64))); let mut src = "".to_string(); if idx < ((self.note_apps).len() as i32) { let mut t_src = __at_str(&(__at_idx(&(self.note_apps), (idx) as i64))); src = t_src.clone(); }; let mut a1_id = "".to_string(); if idx < ((self.note_act1_ids).len() as i32) { let mut t_a1i = __at_str(&(__at_idx(&(self.note_act1_ids), (idx) as i64))); a1_id = t_a1i.clone(); }; let mut a1_lbl = "".to_string(); if idx < ((self.note_act1_labels).len() as i32) { let mut t_a1l = __at_str(&(__at_idx(&(self.note_act1_labels), (idx) as i64))); a1_lbl = t_a1l.clone(); }; let mut a2_id = "".to_string(); if idx < ((self.note_act2_ids).len() as i32) { let mut t_a2i = __at_str(&(__at_idx(&(self.note_act2_ids), (idx) as i64))); a2_id = t_a2i.clone(); }; let mut a2_lbl = "".to_string(); if idx < ((self.note_act2_labels).len() as i32) { let mut t_a2l = __at_str(&(__at_idx(&(self.note_act2_labels), (idx) as i64))); a2_lbl = t_a2l.clone(); }; let mut sel = "0".to_string(); if (self.note_selected_id.as_str()) != ("".to_string().as_str()) && id == (self.note_selected_id.as_str()) { sel = "1".to_string(); }; let mut a1_foc = "0".to_string(); let mut a2_foc = "0".to_string(); if sel == ("1".to_string().as_str()) && (self.note_focused_action.as_str()) == ("1".to_string().as_str()) { a1_foc = "1".to_string(); }; if sel == ("1".to_string().as_str()) && (self.note_focused_action.as_str()) == ("2".to_string().as_str()) { a2_foc = "1".to_string(); }; let mut row = serde_json::json!({"i": idx, "id": id, "kind": __at_idx(&(self.note_kinds), (idx) as i64), "msg": __at_idx(&(self.note_msgs), (idx) as i64), "at": __at_idx(&(self.note_ats), (idx) as i64), "app": src, "selected": sel, "act1_id": a1_id, "act1_label": a1_lbl, "act1_focused": a1_foc, "act2_id": a2_id, "act2_label": a2_lbl, "act2_focused": a2_foc}); (self.rows).push(serde_json::json!(row.clone())); idx = idx + 1; };
                self.nrows = ((self.rows).len() as i32);
            }
            NotificationCenterMsg::RowAction(id, act) => {
                if id != ("".to_string().as_str()) && act != ("".to_string().as_str()) { self.on(NotificationCenterMsg::SendCmd(format!("{}{}", format!("{}{}", format!("{}{}", "notes_action\t", id), "\t"), act))); };
            }
            NotificationCenterMsg::SendCmd(rec) => {
                if (self.__desktop_cmd.as_str()) != ("".to_string().as_str()) { self.__desktop_cmd = format!("{}{}", self.__desktop_cmd, "\n"); };
                self.__desktop_cmd = format!("{}{}", self.__desktop_cmd, rec);
            }
            NotificationCenterMsg::UndoClear => {
                self.on(NotificationCenterMsg::SendCmd("notes_undo".to_string()));
            }
            NotificationCenterMsg::Init => {
                self.visible = "0".to_string();
                self.on(NotificationCenterMsg::RebuildNotes);
            }
        }
    }


    fn dispatch_named(&mut self, name: &str, arg: Option<&str>) -> bool {
        match name {
            "Init" => { self.on(NotificationCenterMsg::Init); true }
            "RebuildNotes" => { self.on(NotificationCenterMsg::RebuildNotes); true }
            "Escape" => { self.on(NotificationCenterMsg::Escape); true }
            "Close" => { self.on(NotificationCenterMsg::Close); true }
            "Dismiss" => match arg { Some(a) => { self.on(NotificationCenterMsg::Dismiss(a.to_string())); true }, None => false }
            "ClearAll" => { self.on(NotificationCenterMsg::ClearAll); true }
            "UndoClear" => { self.on(NotificationCenterMsg::UndoClear); true }
            "FilterAll" => { self.on(NotificationCenterMsg::FilterAll); true }
            "FilterUnread" => { self.on(NotificationCenterMsg::FilterUnread); true }
            "OpenSource" => match arg { Some(a) => { self.on(NotificationCenterMsg::OpenSource(a.to_string())); true }, None => false }
            "SendCmd" => match arg { Some(a) => { self.on(NotificationCenterMsg::SendCmd(a.to_string())); true }, None => false }
            _ => false,
        }
    }
    fn view(&self) -> View<Self::Msg> {
        if self.visible == "1" { View::MouseArea { content: Box::new(View::col().style("w-full h-full").child(View::row().style("w-full flex").child(View::container(View::Empty).style("flex-1 h-4").build()).child(View::col().style("w-80 pt-3 pr-3").child(View::MouseArea { content: Box::new(View::col().style("w-80 bg-card/90 border rounded-xl shadow-xl overflow-hidden").child(View::row().style("flex items-center px-4 py-3 border-b").child(View::text_styled("通知".to_string(), "text-foreground text-sm font-semibold")).child(View::button("\u{EE01}x\u{EE02}".to_string()).style("ml-auto h-7 w-7 px-0 text-xs text-muted-foreground rounded hover:bg-primary/10").on_click(|_| NotificationCenterMsg::Close).build()).build().with_overflow_scroll()).child(View::row().style("flex items-center gap-1 px-3 py-1.5 border-b bg-muted/30").child(View::button("全部").style("h-7 px-2 text-xs text-muted-foreground rounded hover:bg-primary/10").on_click(|_| NotificationCenterMsg::FilterAll).build()).child(View::button("未读").style("h-7 px-2 text-xs text-muted-foreground rounded hover:bg-primary/10").on_click(|_| NotificationCenterMsg::FilterUnread).build()).child(View::button("撤销").style("ml-auto h-7 px-2 text-xs text-muted-foreground rounded hover:bg-primary/10").on_click(|_| NotificationCenterMsg::UndoClear).build()).child(View::button("全部清除").style("h-7 px-2 text-xs text-muted-foreground rounded hover:bg-primary/10").on_click(|_| NotificationCenterMsg::ClearAll).build()).build().with_overflow_scroll()).child(if self.__panel_notice != "" { View::row().style("w-full px-4 py-2 border-b bg-primary/10").child(View::text_styled(format!("{}", self.__panel_notice), "text-foreground text-xs")).build().with_overflow_scroll() } else { View::Empty }).child(View::col().style(if self.nrows == 0 { "w-full".to_string() } else { "w-full max-h-[${.__panel_max_h}px] overflow-y-auto".to_string() }.as_str()).child(if self.nrows == 0 { View::col().style("w-full flex flex-col items-center py-5 bg-card rounded-xl").child(View::text_styled("暂无通知".to_string(), "text-muted-foreground text-sm")).build().with_overflow_scroll() } else { View::Empty }).child(View::col().children(self.rows.iter().map(|r| { View::col().style(if r["selected"].as_str().unwrap_or_default().to_string() == ("1".to_string().as_str()) { "w-full border-b bg-primary/15 border-l-2 border-primary".to_string() } else { "w-full border-b".to_string() }.as_str()).child(View::MouseArea { content: Box::new(View::row().style("flex items-center gap-3 px-4 py-2 cursor-pointer").child(if r["kind"].as_str().unwrap_or_default().to_string() == "success" { View::image_styled("lucide:check".to_string(), "h-4 w-4 text-success") } else { if r["kind"].as_str().unwrap_or_default().to_string() == "error" { View::image_styled("lucide:circle-alert".to_string(), "h-4 w-4 text-error") } else { View::image_styled("lucide:info".to_string(), "h-4 w-4 text-muted-foreground") } }).child(View::col().style("flex-1 gap-0").child(View::text_styled(format!("{}", r["msg"].as_str().unwrap_or_default().to_string()), "text-foreground text-sm")).child(View::text_styled(format!("{}", r["at"].as_str().unwrap_or_default().to_string()), "text-muted-foreground text-xs")).build().with_overflow_scroll()).child(View::button("×").style("h-7 w-7 px-0 text-xs text-muted-foreground rounded hover:bg-primary/10").on_click(|_| NotificationCenterMsg::Dismiss(r["id"].as_str().unwrap_or_default().to_string())).build()).build().with_overflow_scroll()), on_enter: None, on_exit: None, on_double_click: None, on_click: Some(NotificationCenterMsg::OpenSource(r["id"].as_str().unwrap_or_default().to_string())), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None }).child(if r["act1_label"].as_str().unwrap_or_default().to_string() != "" { View::row().style("flex items-center gap-2 px-10 pb-2").child(View::button(format!("{}", r["act1_label"].as_str().unwrap_or_default().to_string())).style(if r["act1_focused"].as_str().unwrap_or_default().to_string() == ("1".to_string().as_str()) { "h-6 px-2 text-xs rounded bg-primary text-primary-foreground".to_string() } else { "h-6 px-2 text-xs rounded bg-muted text-foreground hover:bg-primary/20".to_string() }.as_str()).on_click(|_| NotificationCenterMsg::RowAction(r["id"].as_str().unwrap_or_default().to_string(), r["act1_id"].as_str().unwrap_or_default().to_string())).build()).child(if r["act2_label"].as_str().unwrap_or_default().to_string() != "" { View::button(format!("{}", r["act2_label"].as_str().unwrap_or_default().to_string())).style(if r["act2_focused"].as_str().unwrap_or_default().to_string() == ("1".to_string().as_str()) { "h-6 px-2 text-xs rounded bg-primary text-primary-foreground".to_string() } else { "h-6 px-2 text-xs rounded bg-muted text-foreground hover:bg-primary/20".to_string() }.as_str()).on_click(|_| NotificationCenterMsg::RowAction(r["id"].as_str().unwrap_or_default().to_string(), r["act2_id"].as_str().unwrap_or_default().to_string())).build() } else { View::Empty }).build().with_overflow_scroll() } else { View::Empty }).build().with_overflow_scroll() }).collect::<Vec<_>>()).build()).build().with_overflow_scroll()).build().with_overflow_scroll()), on_enter: None, on_exit: None, on_double_click: None, on_click: Some(NotificationCenterMsg::RebuildNotes), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: auto_ui_runtime::ui::style::Style::parse("w-80").ok() }).build().with_overflow_scroll()).build().with_overflow_scroll()).build().with_overflow_scroll()), on_enter: None, on_exit: None, on_double_click: None, on_click: Some(NotificationCenterMsg::Close), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: auto_ui_runtime::ui::style::Style::parse("w-screen h-screen").ok() } } else { View::col().style("w-full h-full").build().with_overflow_scroll() }
    }

    fn key_bindings(&self) -> std::collections::HashMap<String, String> {
        let mut bindings = std::collections::HashMap::new();
        bindings.insert("Escape".to_string(), ".Escape".to_string());
        bindings
    }

    fn key_message(&self, key: &str) -> Option<Self::Msg> {
        match key {
            "Escape" => Some(NotificationCenterMsg::Escape),
            _ => None,
        }
    }

    fn state_snapshot(&self) -> std::collections::HashMap<String, auto_ui_runtime::ui::auto_val::Value> {
        let mut m = std::collections::HashMap::new();
        m.insert("visible".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.visible));
        m.insert("hosted".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.hosted));
        m.insert("__desktop_cmd".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__desktop_cmd));
        m.insert("__wm_notes_unread".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__wm_notes_unread));
        m.insert("__panel_max_h".to_string(), auto_ui_runtime::ui::auto_val::Value::Int(self.__panel_max_h));
        m.insert("__panel_notice".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__panel_notice));
        m.insert("note_selected_id".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.note_selected_id));
        m.insert("note_focused_action".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.note_focused_action));
        m.insert("nrows".to_string(), auto_ui_runtime::ui::auto_val::Value::Int(self.nrows));
        m
    }
}


// Auto-generated from Auto language
// DO NOT EDIT - changes will be overwritten


#[derive(Clone, Debug, PartialEq)]
pub enum DashboardPanelMsg {
    Init,
    Escape,
    Close,
    SelectTab(String),
    ShowClose,
    HideClose,
    RebuildFaces,
}

#[derive(Clone, Debug)]
pub struct DashboardPanel {
    pub visible: String,
    pub hosted: String,
    pub __dashboard_cmd: String,
    pub __dashboard_faces: Vec<serde_json::Value>,
    pub __panel_w: i32,
    pub __panel_h: i32,
    pub __panel_top: i32,
    pub __dash_dark: String,
    pub face_ids: Vec<serde_json::Value>,
    pub face_titles: Vec<serde_json::Value>,
    pub face_icons: Vec<serde_json::Value>,
    pub face_statuses: Vec<serde_json::Value>,
    pub face_spans: Vec<serde_json::Value>,
    pub face_tabs: Vec<serde_json::Value>,
    pub active_tab: String,
    pub show_close: String,
    pub rows: Vec<serde_json::Value>,
    pub nrows: i32,
}

impl DashboardPanel {
    #[allow(dead_code)]
    pub fn __new_uninit() -> Self {
        Self {
            visible: "0".to_string(),
            hosted: "0".to_string(),
            __dashboard_cmd: "".to_string(),
            __dashboard_faces: vec![],
            __panel_w: 720,
            __panel_h: 176,
            __panel_top: 64,
            __dash_dark: "1".to_string(),
            face_ids: vec![],
            face_titles: vec![],
            face_icons: vec![],
            face_statuses: vec![],
            face_spans: vec![],
            face_tabs: vec![],
            active_tab: "main".to_string(),
            show_close: "0".to_string(),
            rows: vec![],
            nrows: 0,
        }
    }
    #[allow(dead_code)]
    pub fn __init_after_sync(&mut self) {
        self.on(DashboardPanelMsg::Init);
    }
    pub fn new() -> Self {
        let mut __self = Self::__new_uninit();
        __self.__init_after_sync();
        __self
    }
}
impl Default for DashboardPanel {
    fn default() -> Self { Self::new() }
}

impl Component for DashboardPanel {
    type Msg = DashboardPanelMsg;

    fn on(&mut self, msg: Self::Msg) {
        match msg {
            DashboardPanelMsg::Close => {
                self.__dashboard_cmd = format!("{}{}", self.__dashboard_cmd, "dashboard_close\n");
                self.visible = "0".to_string();
            }
            DashboardPanelMsg::Escape => {
                self.__dashboard_cmd = format!("{}{}", self.__dashboard_cmd, "dashboard_close\n");
                self.visible = "0".to_string();
            }
            DashboardPanelMsg::HideClose => {
                self.show_close = "0".to_string();
            }
            DashboardPanelMsg::RebuildFaces => {
                self.nrows = ((self.face_ids).len() as i32);
            }
            DashboardPanelMsg::SelectTab(t) => {
                self.active_tab = t.clone();
            }
            DashboardPanelMsg::ShowClose => {
                self.show_close = "1".to_string();
            }
            DashboardPanelMsg::Init => {
                self.hosted = "1".to_string();
                self.visible = "0".to_string();
            }
        }
    }


    fn dispatch_named(&mut self, name: &str, arg: Option<&str>) -> bool {
        match name {
            "Init" => { self.on(DashboardPanelMsg::Init); true }
            "Escape" => { self.on(DashboardPanelMsg::Escape); true }
            "Close" => { self.on(DashboardPanelMsg::Close); true }
            "SelectTab" => match arg { Some(a) => { self.on(DashboardPanelMsg::SelectTab(a.to_string())); true }, None => false }
            "ShowClose" => { self.on(DashboardPanelMsg::ShowClose); true }
            "HideClose" => { self.on(DashboardPanelMsg::HideClose); true }
            "RebuildFaces" => { self.on(DashboardPanelMsg::RebuildFaces); true }
            _ => false,
        }
    }
    fn view(&self) -> View<Self::Msg> {
        if self.visible == "1" { View::col().style("w-full h-full").child(View::MouseArea { content: Box::new(View::col().style("w-full h-full").child(View::col().style("w-full h-[176px] p-3 rounded-xl overflow-hidden").child(View::col().style("w-full h-full items-center justify-center").child(if self.nrows == 0 { View::text_styled("No widgets".to_string(), "text-muted-foreground text-sm") } else { View::Empty }).build().with_overflow_scroll()).child(View::MouseArea { content: Box::new(if self.show_close == "1" { View::text("×".to_string()) } else { View::Empty }), on_enter: None, on_exit: None, on_double_click: None, on_click: Some(DashboardPanelMsg::Close), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: auto_ui_runtime::ui::style::Style::parse("absolute top-2 right-2 h-6 w-8 items-center justify-center rounded-lg hover:bg-accent z-10").ok() }).build().with_overflow_scroll()).child(View::row().style("absolute top-[176px] left-0 w-full h-7 items-center justify-center gap-2 z-10").child(if self.show_close == "1" { View::col().child(View::button("小组件").style(if (self.active_tab.as_str()) == ("main".to_string().as_str()) { "h-6 px-2.5 text-xs rounded-full bg-primary/15 border border-primary/40 text-primary".to_string() } else { "h-6 px-2.5 text-xs rounded-full bg-card/80 border text-muted-foreground hover:bg-accent".to_string() }.as_str()).on_click(|_| DashboardPanelMsg::SelectTab("main".to_string())).build()).child(View::button("系统").style(if (self.active_tab.as_str()) == ("system".to_string().as_str()) { "h-6 px-2.5 text-xs rounded-full bg-primary/15 border border-primary/40 text-primary".to_string() } else { "h-6 px-2.5 text-xs rounded-full bg-card/80 border text-muted-foreground hover:bg-accent".to_string() }.as_str()).on_click(|_| DashboardPanelMsg::SelectTab("system".to_string())).build()).build() } else { View::Empty }).build().with_overflow_scroll()).build().with_overflow_scroll()), on_enter: Some(DashboardPanelMsg::ShowClose), on_exit: Some(DashboardPanelMsg::HideClose), on_double_click: None, on_click: None, on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: None }).build().with_overflow_scroll() } else { View::Empty }
    }

    fn state_snapshot(&self) -> std::collections::HashMap<String, auto_ui_runtime::ui::auto_val::Value> {
        let mut m = std::collections::HashMap::new();
        m.insert("visible".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.visible));
        m.insert("hosted".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.hosted));
        m.insert("__dashboard_cmd".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__dashboard_cmd));
        m.insert("__panel_w".to_string(), auto_ui_runtime::ui::auto_val::Value::Int(self.__panel_w));
        m.insert("__panel_h".to_string(), auto_ui_runtime::ui::auto_val::Value::Int(self.__panel_h));
        m.insert("__panel_top".to_string(), auto_ui_runtime::ui::auto_val::Value::Int(self.__panel_top));
        m.insert("__dash_dark".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.__dash_dark));
        m.insert("active_tab".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.active_tab));
        m.insert("show_close".to_string(), auto_ui_runtime::ui::auto_val::Value::str(&self.show_close));
        m.insert("nrows".to_string(), auto_ui_runtime::ui::auto_val::Value::Int(self.nrows));
        m
    }
}
// —— SHELL_MANIFEST（shell_projection 同形装配清单——D5）——
pub use auto_ui_runtime::ui::shell_projection::{ShellFace, ShellManifest, ShellMount};

pub const SHELL_MANIFEST: ShellManifest = ShellManifest {
    crate_name: "shell-pack",
    faces: &[
        ShellFace { id: "shell", widget: "Desktop", mount: ShellMount::ResidentBoot },
        ShellFace { id: "desktop", widget: "DesktopSurface", mount: ShellMount::ResidentBoot },
        ShellFace { id: "switcher", widget: "Switcher", mount: ShellMount::LazyOverlay },
        ShellFace { id: "notification_center", widget: "NotificationCenter", mount: ShellMount::LazyOverlay },
        ShellFace { id: "dashboard", widget: "DashboardPanel", mount: ShellMount::LazyOverlay },
    ],
};

impl ShellStateAccess for Desktop {
    fn shell_write(&mut self, key: &str, value: auto_ui_runtime::ui::auto_val::Value) -> bool {
        match key {
            "__desktop_cmd" => { if let Ok(v) = value.deserialize_into::<String>() { self.__desktop_cmd = v; } true }
            "__wm_wins" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__wm_wins = v; } true }
            "__wm_workspaces" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__wm_workspaces = v; } true }
            "__wm_running" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_running = v; } true }
            "__wm_focused_app" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_focused_app = v; } true }
            "__wm_notes_visible" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_notes_visible = v; } true }
            "__wm_tray_input" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_tray_input = v; } true }
            "__wm_tray_status" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_tray_status = v; } true }
            "__wm_tray_privacy" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_tray_privacy = v; } true }
            "__wm_tray_open" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_tray_open = v; } true }
            "__wm_tray_battery" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_tray_battery = v; } true }
            "__wm_variant_id" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_variant_id = v; } true }
            "__wm_variant_trial_secs" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_variant_trial_secs = v; } true }
            "__wm_variant_safe_mode" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_variant_safe_mode = v; } true }
            "__wm_dashboard" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_dashboard = v; } true }
            "__wm_meta" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_meta = v; } true }
            "__wm_fp" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_fp = v; } true }
            "__wm_notes" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__wm_notes = v; } true }
            "__wm_notes_unread" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_notes_unread = v; } true }
            "__wm_notes_badge" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_notes_badge = v; } true }
            "__dock_pinned_csv" => { if let Ok(v) = value.deserialize_into::<String>() { self.__dock_pinned_csv = v; } true }
            "__dock_pinned" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__dock_pinned = v; } true }
            "__wm_settings_open" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_settings_open = v; } true }
            "__wm_showdesk" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_showdesk = v; } true }
            "__wm_layout" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_layout = v; } true }
            "__dock_position" => { if let Ok(v) = value.deserialize_into::<String>() { self.__dock_position = v; } true }
            "__dock_enabled" => { if let Ok(v) = value.deserialize_into::<String>() { self.__dock_enabled = v; } true }
            "__dock_root_align" => { if let Ok(v) = value.deserialize_into::<String>() { self.__dock_root_align = v; } true }
            "__dock_border" => { if let Ok(v) = value.deserialize_into::<String>() { self.__dock_border = v; } true }
            "__dock_pop_place" => { if let Ok(v) = value.deserialize_into::<String>() { self.__dock_pop_place = v; } true }
            "__dock_pop_start" => { if let Ok(v) = value.deserialize_into::<String>() { self.__dock_pop_start = v; } true }
            "__wm_clock" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_clock = v; } true }
            "__wm_date" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_date = v; } true }
            "dock_hover" => { if let Ok(v) = value.deserialize_into::<String>() { self.dock_hover = v; } true }
            "sliver_hover" => { if let Ok(v) = value.deserialize_into::<String>() { self.sliver_hover = v; } true }
            "__sliver_tip_x" => { if let Ok(v) = value.deserialize_into::<f32>() { self.__sliver_tip_x = v; } true }
            "__sliver_tip_y" => { if let Ok(v) = value.deserialize_into::<f32>() { self.__sliver_tip_y = v; } true }
            "win_menu" => { if let Ok(v) = value.deserialize_into::<String>() { self.win_menu = v; } true }
            "shutdown_ask" => { if let Ok(v) = value.deserialize_into::<String>() { self.shutdown_ask = v; } true }
            "workspace_open" => { if let Ok(v) = value.deserialize_into::<String>() { self.workspace_open = v; } true }
            _ => false,
        }
    }
    fn shell_write_vec(&mut self, key: &str, values: Vec<auto_ui_runtime::ui::auto_val::Value>) -> bool {
        match key {
            "__wm_wins" => { self.__wm_wins = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "__wm_workspaces" => { self.__wm_workspaces = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "__wm_notes" => { self.__wm_notes = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "__dock_pinned" => { self.__dock_pinned = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            _ => false,
        }
    }
    fn shell_dispatch(&mut self, event: &str) {
        match event {
            _ => {}
        }
    }
    fn shell_read_str(&self, key: &str) -> Option<String> {
        match key {
            "__desktop_cmd" => Some(self.__desktop_cmd.clone()),
            "__wm_running" => Some(self.__wm_running.clone()),
            "__wm_focused_app" => Some(self.__wm_focused_app.clone()),
            "__wm_notes_visible" => Some(self.__wm_notes_visible.clone()),
            "__wm_tray_input" => Some(self.__wm_tray_input.clone()),
            "__wm_tray_status" => Some(self.__wm_tray_status.clone()),
            "__wm_tray_privacy" => Some(self.__wm_tray_privacy.clone()),
            "__wm_tray_open" => Some(self.__wm_tray_open.clone()),
            "__wm_tray_battery" => Some(self.__wm_tray_battery.clone()),
            "__wm_variant_id" => Some(self.__wm_variant_id.clone()),
            "__wm_variant_trial_secs" => Some(self.__wm_variant_trial_secs.clone()),
            "__wm_variant_safe_mode" => Some(self.__wm_variant_safe_mode.clone()),
            "__wm_dashboard" => Some(self.__wm_dashboard.clone()),
            "__wm_meta" => Some(self.__wm_meta.clone()),
            "__wm_fp" => Some(self.__wm_fp.clone()),
            "__wm_notes_unread" => Some(self.__wm_notes_unread.clone()),
            "__wm_notes_badge" => Some(self.__wm_notes_badge.clone()),
            "__dock_pinned_csv" => Some(self.__dock_pinned_csv.clone()),
            "__wm_settings_open" => Some(self.__wm_settings_open.clone()),
            "__wm_showdesk" => Some(self.__wm_showdesk.clone()),
            "__wm_layout" => Some(self.__wm_layout.clone()),
            "__dock_position" => Some(self.__dock_position.clone()),
            "__dock_enabled" => Some(self.__dock_enabled.clone()),
            "__dock_root_align" => Some(self.__dock_root_align.clone()),
            "__dock_border" => Some(self.__dock_border.clone()),
            "__dock_pop_place" => Some(self.__dock_pop_place.clone()),
            "__dock_pop_start" => Some(self.__dock_pop_start.clone()),
            "__wm_clock" => Some(self.__wm_clock.clone()),
            "__wm_date" => Some(self.__wm_date.clone()),
            "dock_hover" => Some(self.dock_hover.clone()),
            "sliver_hover" => Some(self.sliver_hover.clone()),
            "win_menu" => Some(self.win_menu.clone()),
            "shutdown_ask" => Some(self.shutdown_ask.clone()),
            "workspace_open" => Some(self.workspace_open.clone()),
            _ => None,
        }
    }
}

impl ShellStateAccess for DesktopSurface {
    fn shell_write(&mut self, key: &str, value: auto_ui_runtime::ui::auto_val::Value) -> bool {
        match key {
            "__desktop_cmd" => { if let Ok(v) = value.deserialize_into::<String>() { self.__desktop_cmd = v; } true }
            "__desktop_bg" => { if let Ok(v) = value.deserialize_into::<String>() { self.__desktop_bg = v; } true }
            "__desktop_icons" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__desktop_icons = v; } true }
            "__desktop_hidden" => { if let Ok(v) = value.deserialize_into::<String>() { self.__desktop_hidden = v; } true }
            "__desktop_cells" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__desktop_cells = v; } true }
            "__desktop_cell_ids" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__desktop_cell_ids = v; } true }
            "__desktop_cell_cs" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__desktop_cell_cs = v; } true }
            "__desktop_cell_rs" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__desktop_cell_rs = v; } true }
            "menu_id" => { if let Ok(v) = value.deserialize_into::<String>() { self.menu_id = v; } true }
            "drag_id" => { if let Ok(v) = value.deserialize_into::<String>() { self.drag_id = v; } true }
            "drag_icon" => { if let Ok(v) = value.deserialize_into::<String>() { self.drag_icon = v; } true }
            "drop_c" => { if let Ok(v) = value.deserialize_into::<String>() { self.drop_c = v; } true }
            "drop_r" => { if let Ok(v) = value.deserialize_into::<String>() { self.drop_r = v; } true }
            "drag_moved" => { if let Ok(v) = value.deserialize_into::<String>() { self.drag_moved = v; } true }
            "__desktop_label_dark" => { if let Ok(v) = value.deserialize_into::<String>() { self.__desktop_label_dark = v; } true }
            "blank_menu" => { if let Ok(v) = value.deserialize_into::<String>() { self.blank_menu = v; } true }
            "__theme_family" => { if let Ok(v) = value.deserialize_into::<String>() { self.__theme_family = v; } true }
            "__theme_mode" => { if let Ok(v) = value.deserialize_into::<String>() { self.__theme_mode = v; } true }
            "__theme_status" => { if let Ok(v) = value.deserialize_into::<String>() { self.__theme_status = v; } true }
            "__theme_error" => { if let Ok(v) = value.deserialize_into::<String>() { self.__theme_error = v; } true }
            "__desktop_cursor_x" => { if let Ok(v) = value.deserialize_into::<f32>() { self.__desktop_cursor_x = v; } true }
            "__desktop_cursor_y" => { if let Ok(v) = value.deserialize_into::<f32>() { self.__desktop_cursor_y = v; } true }
            "sel_id" => { if let Ok(v) = value.deserialize_into::<String>() { self.sel_id = v; } true }
            "launching" => { if let Ok(v) = value.deserialize_into::<String>() { self.launching = v; } true }
            "__wm_running" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_running = v; } true }
            "__wm_dashboard" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_dashboard = v; } true }
            "__wp_picker" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wp_picker = v; } true }
            "__wp_preview" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wp_preview = v; } true }
            "__wp_dir" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wp_dir = v; } true }
            "__wp_current" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wp_current = v; } true }
            "__wp_items" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__wp_items = v; } true }
            "__wp_visible" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__wp_visible = v; } true }
            "__wp_x" => { if let Ok(v) = value.deserialize_into::<f32>() { self.__wp_x = v; } true }
            "__wp_y" => { if let Ok(v) = value.deserialize_into::<f32>() { self.__wp_y = v; } true }
            "wp_paths" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.wp_paths = v; } true }
            "__dock_position" => { if let Ok(v) = value.deserialize_into::<String>() { self.__dock_position = v; } true }
            "__desktop_inset_pad" => { if let Ok(v) = value.deserialize_into::<String>() { self.__desktop_inset_pad = v; } true }
            _ => false,
        }
    }
    fn shell_write_vec(&mut self, key: &str, values: Vec<auto_ui_runtime::ui::auto_val::Value>) -> bool {
        match key {
            "__desktop_icons" => { self.__desktop_icons = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "__desktop_cells" => { self.__desktop_cells = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "__desktop_cell_ids" => { self.__desktop_cell_ids = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "__desktop_cell_cs" => { self.__desktop_cell_cs = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "__desktop_cell_rs" => { self.__desktop_cell_rs = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "__wp_items" => { self.__wp_items = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "__wp_visible" => { self.__wp_visible = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "wp_paths" => { self.wp_paths = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            _ => false,
        }
    }
    fn shell_dispatch(&mut self, event: &str) {
        match event {
            _ => {}
        }
    }
    fn shell_read_str(&self, key: &str) -> Option<String> {
        match key {
            "__desktop_cmd" => Some(self.__desktop_cmd.clone()),
            "__desktop_bg" => Some(self.__desktop_bg.clone()),
            "__desktop_hidden" => Some(self.__desktop_hidden.clone()),
            "menu_id" => Some(self.menu_id.clone()),
            "drag_id" => Some(self.drag_id.clone()),
            "drag_icon" => Some(self.drag_icon.clone()),
            "drop_c" => Some(self.drop_c.clone()),
            "drop_r" => Some(self.drop_r.clone()),
            "drag_moved" => Some(self.drag_moved.clone()),
            "__desktop_label_dark" => Some(self.__desktop_label_dark.clone()),
            "blank_menu" => Some(self.blank_menu.clone()),
            "__theme_family" => Some(self.__theme_family.clone()),
            "__theme_mode" => Some(self.__theme_mode.clone()),
            "__theme_status" => Some(self.__theme_status.clone()),
            "__theme_error" => Some(self.__theme_error.clone()),
            "sel_id" => Some(self.sel_id.clone()),
            "launching" => Some(self.launching.clone()),
            "__wm_running" => Some(self.__wm_running.clone()),
            "__wm_dashboard" => Some(self.__wm_dashboard.clone()),
            "__wp_picker" => Some(self.__wp_picker.clone()),
            "__wp_preview" => Some(self.__wp_preview.clone()),
            "__wp_dir" => Some(self.__wp_dir.clone()),
            "__wp_current" => Some(self.__wp_current.clone()),
            "__dock_position" => Some(self.__dock_position.clone()),
            "__desktop_inset_pad" => Some(self.__desktop_inset_pad.clone()),
            _ => None,
        }
    }
}

impl ShellStateAccess for Switcher {
    fn shell_write(&mut self, key: &str, value: auto_ui_runtime::ui::auto_val::Value) -> bool {
        match key {
            "visible" => { if let Ok(v) = value.deserialize_into::<String>() { self.visible = v; } true }
            "hosted" => { if let Ok(v) = value.deserialize_into::<String>() { self.hosted = v; } true }
            "__desktop_cmd" => { if let Ok(v) = value.deserialize_into::<String>() { self.__desktop_cmd = v; } true }
            "__wm_mru" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__wm_mru = v; } true }
            "mru_wids" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.mru_wids = v; } true }
            "mru_titles" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.mru_titles = v; } true }
            "mru_icons" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.mru_icons = v; } true }
            "mru_thumbs" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.mru_thumbs = v; } true }
            "sel" => { if let Ok(v) = value.deserialize_into::<i32>() { self.sel = v; } true }
            "rows" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.rows = v; } true }
            "nres" => { if let Ok(v) = value.deserialize_into::<i32>() { self.nres = v; } true }
            _ => false,
        }
    }
    fn shell_write_vec(&mut self, key: &str, values: Vec<auto_ui_runtime::ui::auto_val::Value>) -> bool {
        match key {
            "__wm_mru" => { self.__wm_mru = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "mru_wids" => { self.mru_wids = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "mru_titles" => { self.mru_titles = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "mru_icons" => { self.mru_icons = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "mru_thumbs" => { self.mru_thumbs = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "rows" => { self.rows = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            _ => false,
        }
    }
    fn shell_dispatch(&mut self, event: &str) {
        match event {
            "RebuildMru" => self.on(SwitcherMsg::RebuildMru),
            "Advance" => self.on(SwitcherMsg::Advance),
            "Back" => self.on(SwitcherMsg::Back),
            "Pick" => self.on(SwitcherMsg::Pick),
            "Escape" => self.on(SwitcherMsg::Escape),
            _ => {}
        }
    }
    fn shell_read_str(&self, key: &str) -> Option<String> {
        match key {
            "visible" => Some(self.visible.clone()),
            "hosted" => Some(self.hosted.clone()),
            "__desktop_cmd" => Some(self.__desktop_cmd.clone()),
            _ => None,
        }
    }
}

impl ShellStateAccess for NotificationCenter {
    fn shell_write(&mut self, key: &str, value: auto_ui_runtime::ui::auto_val::Value) -> bool {
        match key {
            "visible" => { if let Ok(v) = value.deserialize_into::<String>() { self.visible = v; } true }
            "hosted" => { if let Ok(v) = value.deserialize_into::<String>() { self.hosted = v; } true }
            "__desktop_cmd" => { if let Ok(v) = value.deserialize_into::<String>() { self.__desktop_cmd = v; } true }
            "__wm_notes" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__wm_notes = v; } true }
            "__wm_notes_unread" => { if let Ok(v) = value.deserialize_into::<String>() { self.__wm_notes_unread = v; } true }
            "__panel_max_h" => { if let Ok(v) = value.deserialize_into::<i32>() { self.__panel_max_h = v; } true }
            "__panel_notice" => { if let Ok(v) = value.deserialize_into::<String>() { self.__panel_notice = v; } true }
            "note_ids" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.note_ids = v; } true }
            "note_kinds" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.note_kinds = v; } true }
            "note_msgs" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.note_msgs = v; } true }
            "note_ats" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.note_ats = v; } true }
            "note_apps" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.note_apps = v; } true }
            "note_act1_ids" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.note_act1_ids = v; } true }
            "note_act1_labels" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.note_act1_labels = v; } true }
            "note_act2_ids" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.note_act2_ids = v; } true }
            "note_act2_labels" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.note_act2_labels = v; } true }
            "note_selected_id" => { if let Ok(v) = value.deserialize_into::<String>() { self.note_selected_id = v; } true }
            "note_focused_action" => { if let Ok(v) = value.deserialize_into::<String>() { self.note_focused_action = v; } true }
            "rows" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.rows = v; } true }
            "nrows" => { if let Ok(v) = value.deserialize_into::<i32>() { self.nrows = v; } true }
            _ => false,
        }
    }
    fn shell_write_vec(&mut self, key: &str, values: Vec<auto_ui_runtime::ui::auto_val::Value>) -> bool {
        match key {
            "__wm_notes" => { self.__wm_notes = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "note_ids" => { self.note_ids = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "note_kinds" => { self.note_kinds = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "note_msgs" => { self.note_msgs = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "note_ats" => { self.note_ats = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "note_apps" => { self.note_apps = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "note_act1_ids" => { self.note_act1_ids = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "note_act1_labels" => { self.note_act1_labels = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "note_act2_ids" => { self.note_act2_ids = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "note_act2_labels" => { self.note_act2_labels = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "rows" => { self.rows = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            _ => false,
        }
    }
    fn shell_dispatch(&mut self, event: &str) {
        match event {
            "RebuildNotes" => self.on(NotificationCenterMsg::RebuildNotes),
            "Escape" => self.on(NotificationCenterMsg::Escape),
            _ => {}
        }
    }
    fn shell_read_str(&self, key: &str) -> Option<String> {
        match key {
            "visible" => Some(self.visible.clone()),
            "hosted" => Some(self.hosted.clone()),
            "__desktop_cmd" => Some(self.__desktop_cmd.clone()),
            "__wm_notes_unread" => Some(self.__wm_notes_unread.clone()),
            "__panel_notice" => Some(self.__panel_notice.clone()),
            "note_selected_id" => Some(self.note_selected_id.clone()),
            "note_focused_action" => Some(self.note_focused_action.clone()),
            _ => None,
        }
    }
}

impl ShellStateAccess for DashboardPanel {
    fn shell_write(&mut self, key: &str, value: auto_ui_runtime::ui::auto_val::Value) -> bool {
        match key {
            "visible" => { if let Ok(v) = value.deserialize_into::<String>() { self.visible = v; } true }
            "hosted" => { if let Ok(v) = value.deserialize_into::<String>() { self.hosted = v; } true }
            "__dashboard_cmd" => { if let Ok(v) = value.deserialize_into::<String>() { self.__dashboard_cmd = v; } true }
            "__dashboard_faces" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.__dashboard_faces = v; } true }
            "__panel_w" => { if let Ok(v) = value.deserialize_into::<i32>() { self.__panel_w = v; } true }
            "__panel_h" => { if let Ok(v) = value.deserialize_into::<i32>() { self.__panel_h = v; } true }
            "__panel_top" => { if let Ok(v) = value.deserialize_into::<i32>() { self.__panel_top = v; } true }
            "__dash_dark" => { if let Ok(v) = value.deserialize_into::<String>() { self.__dash_dark = v; } true }
            "face_ids" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.face_ids = v; } true }
            "face_titles" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.face_titles = v; } true }
            "face_icons" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.face_icons = v; } true }
            "face_statuses" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.face_statuses = v; } true }
            "face_spans" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.face_spans = v; } true }
            "face_tabs" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.face_tabs = v; } true }
            "active_tab" => { if let Ok(v) = value.deserialize_into::<String>() { self.active_tab = v; } true }
            "show_close" => { if let Ok(v) = value.deserialize_into::<String>() { self.show_close = v; } true }
            "rows" => { if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() { self.rows = v; } true }
            "nrows" => { if let Ok(v) = value.deserialize_into::<i32>() { self.nrows = v; } true }
            _ => false,
        }
    }
    fn shell_write_vec(&mut self, key: &str, values: Vec<auto_ui_runtime::ui::auto_val::Value>) -> bool {
        match key {
            "__dashboard_faces" => { self.__dashboard_faces = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "face_ids" => { self.face_ids = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "face_titles" => { self.face_titles = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "face_icons" => { self.face_icons = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "face_statuses" => { self.face_statuses = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "face_spans" => { self.face_spans = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "face_tabs" => { self.face_tabs = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            "rows" => { self.rows = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }
            _ => false,
        }
    }
    fn shell_dispatch(&mut self, event: &str) {
        match event {
            "Escape" => self.on(DashboardPanelMsg::Escape),
            "RebuildFaces" => self.on(DashboardPanelMsg::RebuildFaces),
            _ => {}
        }
    }
    fn shell_read_str(&self, key: &str) -> Option<String> {
        match key {
            "visible" => Some(self.visible.clone()),
            "hosted" => Some(self.hosted.clone()),
            "__dashboard_cmd" => Some(self.__dashboard_cmd.clone()),
            "__dash_dark" => Some(self.__dash_dark.clone()),
            "active_tab" => Some(self.active_tab.clone()),
            "show_close" => Some(self.show_close.clone()),
            _ => None,
        }
    }
}

fn mount<C: Component + ShellStateAccess + Default + 'static>(
    width: f32,
    height: f32,
) -> Option<Box<dyn ShellSurface>> {
    let face = FaceProjector::new(C::default(), width, height);
    face.ensure_covered().ok()?;
    Some(Box::new(face))
}

/// 面装配工厂（id = SHELL_MANIFEST 面 id；尺寸 = 面局部 viewport）。
pub fn mount_face(id: &str, width: f32, height: f32) -> Option<Box<dyn ShellSurface>> {
    match id {
        "shell" => mount::<Desktop>(width, height),
        "desktop" => mount::<DesktopSurface>(width, height),
        "switcher" => mount::<Switcher>(width, height),
        "notification_center" => mount::<NotificationCenter>(width, height),
        "dashboard" => mount::<DashboardPanel>(width, height),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
