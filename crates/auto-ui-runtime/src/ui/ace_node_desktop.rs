//! PLAN-980 NATIVE r13（B-NATIVE-I/V，MIN-A-UI）：通用 Node 桌面入口。
//!
//! 数据流（§5 合同）：原 Node/普通模块源 → 活动 AGE Schema/CST/唯一 verify →
//! AV 业务与绑定求值 → **967 auto binding/shim 受检 UI 调用**（`ui980`
//! provider，FFI 实际承载 UI 创建/提交/更新/关闭效果）→ UI-owned 更新/
//! typed 事件队列 → 现有 Iced 投影（`run_app` 泛型宿主，与 HELLO/r11 同链）。
//!
//! 接面（B-NATIVE-I 有界决定；967 冻结 AV 外呼可调用域 = view + 2 个 i32
//! 标量（`ViewI32I32ToI32`），view 物理帧首位）：
//! - `ui_open(op, instances, 0) -> session`（显式开 session，返回句柄）；
//! - `ui_apply_text(text, instance*1000+leaf, 0)` / `ui_apply_str(value,
//!   instance*1000+slot, 0)`——view 即载荷，按**当前 session**（单活动窗
//!   纪律；过期/未开 -2 具名拒）；
//! - `ui_apply_int(op, instance*1000+slot, value)` / `ui_apply_bool(op,
//!   instance*1000+slot, 0|1)`——同上（事件热路径）；
//! - `ui_poll_event(op, session, 0)` / `ui_close(op, session, 0)`——显式
//!   句柄（未知句柄 -1 具名拒）。
//!
//! 事件回 AV：窗口点击 → typed 队列（UI session 所有，世代纪律）→ tick 受控
//! 调用点 AV 外调 `ui_poll_event` 取事件 → `AceStateEngine::dispatch`（场景
//! 重放，全部求值在 AV；计数/业务绝不在 Rust）→ 状态差量经 AV 外调
//! `ui_apply_*` 提交实际 UI 更新。不能以独立 `text_byte_len` 调用充 UI
//! dispatch（反例 `p980_node_desktop_byte_len_lane_is_not_ui_dispatch`）。
//!
//! 与 r11 `ace_native` 的边界：r11 = 宿主直读 AV 快照（001 主题翻转面，保留
//! 自己的测试/exe）；本模块 = r13 新范围（通用项目入口 + 实际 UI-FFI 效果与
//! typed 事件）。001/002 完整主题/选择/全部组件与 Widgets 归 W1 B-AV。

use super::ace_route::{
    front_package_units, front_route_modules, package_candidates, route_candidates, RouteAction,
    RouteModulePaths, RouteNavigation, RouteTable,
};
use super::ace_route_desktop::{route_links, DesktopRoutes, RouteHandlers, RouteLink};
/// PLAN-118：canvas 笔事件阶段（脚本 `pen:` 步与视图回调共用）。
pub use crate::ui::ace_package_bridge::PenPhase;
use crate::ui::ace_package_bridge::{
    MediaKey, PackageEventInput, PackageFocusNotice, PackageFrame, PackageQueuedAction,
    PackageStateEngine,
};
use crate::ui::ace_state_bridge::EventTerminal;
use crate::ui::ace_state_bridge::{
    AceStateEngine, AceStateValue, DispatchOutcome, DropReason, EngineExecutionAudit,
};
use crate::ui::iced::image_surface_input::ImageSurfaceCarry;
use crate::ui::{Component, View};
use ace_av::age_component::ComponentFieldValue;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use ace_av::age_component::InitialValue as EngineInitialValue;
use ace_av::age_component::{
    compile_component_scenario_with_initials, observe_component_states_and_texts_flat,
    observe_component_texts, project_component_candidates, ComponentInitials, ComponentScenario,
    LegacyWidgetAlias,
};
use ace_core::source::packages::PackageModuleInput;

mod design;
mod package_images;
mod package_view;
pub(super) mod prepared_routes;
pub use prepared_routes::prepare_av_routes;
pub(crate) mod package_viewport;
pub(in crate::ui) mod widgets;
pub use widgets::Action as WidgetAction;

/// PLAN-980 ④-A #2b：桥的后端面——组件面单源引擎 / AGE 包闭包引擎。
pub(super) enum BridgeEngine {
    Component(AceStateEngine),
    Package(PackageStateEngine),
    /// PLAN-1097 T-02: the same component source as AC machine code
    /// (`AUTO_UI_ENGINE=ac`). Windows, scripts and evidence are the
    /// host's exactly as for the AV arm; only mount/read/dispatch differ.
    #[cfg(windows)]
    Ac(super::ace_ac_guest::AcGuestEngine),
    /// PLAN-1074 T-02 (W3): the same component source as generated Rust
    /// (`AUTO_UI_ENGINE=a2r`). Same host, same ABI shape; the producer is
    /// `ace-a2x-rust` instead of machine code.
    #[cfg(windows)]
    A2r(super::ace_a2r_guest::A2rGuestEngine),
    /// PLAN-299 / PLAN-300 (AACE-U1 / AACE-U2): Pure-Auto AACE AAV engine backed by
    /// verified `m8.aace-sdk/1` (`bin/aac1053-compile.exe` + `bin/aav age-dispatch`).
    AaceAav(super::aace_aav_engine::AaceAavEngine),
}

impl BridgeEngine {
    fn mount(
        &mut self,
        identity: &str,
        initials: Vec<(String, EngineInitialValue)>,
    ) -> Result<u64, String> {
        match self {
            Self::Component(e) => e.mount(identity, initials),
            Self::Package(e) => e.mount(identity, initials),
            #[cfg(windows)]
            Self::Ac(e) => e.mount(identity, initials),
            #[cfg(windows)]
            Self::A2r(e) => e.mount(identity, initials),
            Self::AaceAav(e) => {
                let _ = initials;
                e.mount(identity)
            }
        }
    }

    pub(super) fn read_all(&self, identity: &str) -> Option<Vec<(String, AceStateValue)>> {
        match self {
            Self::Component(e) => e.read_all(identity),
            Self::Package(e) => e.read_all(identity),
            #[cfg(windows)]
            Self::Ac(e) => e.read_all(identity),
            #[cfg(windows)]
            Self::A2r(e) => e.read_all(identity),
            Self::AaceAav(e) => e.read_all_bridge(identity),
        }
    }

    pub(super) fn dispatch(
        &mut self,
        identity: &str,
        msg: &str,
        args: Option<&[AceStateValue]>,
    ) -> Result<(DispatchOutcome, Option<Vec<String>>), String> {
        match self {
            Self::Component(e) => match args {
                Some(args) => e.dispatch_with_args(identity, msg, args),
                None => e.dispatch(identity, msg),
            }
            .map(|outcome| (outcome, None)),
            Self::Package(e) if e.has_checked_view() => match args {
                Some(args) => e.dispatch_with_args(identity, msg, args),
                None => e.dispatch(identity, msg),
            }
            .map(|outcome| (outcome, None)),
            Self::Package(e) => e.dispatch_snapshot(identity, msg, args).map(|snapshot| {
                (
                    DispatchOutcome::Delivered(snapshot.states),
                    Some(snapshot.texts),
                )
            }),
            // The handler runs in machine code; state and texts are read
            // back from the mapped module after it returns.
            #[cfg(windows)]
            Self::Ac(e) => e.dispatch(identity, msg, args),
            #[cfg(windows)]
            Self::A2r(e) => e.dispatch(identity, msg, args),
            Self::AaceAav(e) => {
                if args.is_some_and(|a| !a.is_empty()) {
                    return Err(
                        "aace.aav/payload-args-unsupported: parameterized AACE AAV event payloads are pending Wave 2"
                            .to_string(),
                    );
                }
                e.dispatch_bridge(identity, msg)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// ui980 provider：hooks trampoline（AV 侧受检车道；宿主侧状态由本 crate 持有）
// ---------------------------------------------------------------------------

/// UI-FFI 具名状态码（provider 文档与本模块共用；负值=具名拒绝）。
pub mod ui980_status {
    pub const OK: i32 = 0;
    pub const UNKNOWN_HANDLE: i32 = -1;
    pub const SESSION_CLOSED: i32 = -2;
    pub const BAD_SLOT: i32 = -3;
    pub const BAD_BYTES: i32 = -4;
    pub const BAD_OP: i32 = -5;
    pub const HOOKS_MISSING: i32 = -100;
    pub const HOOKS_DOUBLE_INSTALL: i32 = -101;
}

/// `ui980` provider 源（依赖无关；`ace_abi::rust_provider::build_source` 构建，
/// 注解即元数据）。宿主经 `ui980_install` 安装 hooks——同一 DLL 模块经
/// LoadLibraryW 引用计数共享，AV 受检调用与宿主读写同一份 statics。
///
/// 车道纪律（967 冻结）：AV 外呼域 = 1 个 view + ≤3 标量，view 在物理帧
/// 首位——text/str 的 view 即载荷，其余函数的 view 为车道标签（宿主逐符号
/// 校验，错标签具名拒 BAD_OP）。
pub const UI980_PROVIDER_SOURCE: &str = r#"//! auto-ffi provider ui980_native/1 target=x86_64-pc-windows-msvc profile=ui-native.v1
//!
//! PLAN-980 NATIVE (B-NATIVE-I) MIN-A-UI provider. A hooks trampoline: the
//! UI session state lives in the HOST process (auto-ui-runtime); the
//! annotated functions below are the AV-facing checked lane (967
//! auto-ffi domain: one borrowed UTF-8 view FIRST on the physical wire
//! plus up to three i32/bool scalars).

/// Host hook table (installed once per process via `ui980_install`).
#[repr(C)]
pub struct Ui980Hooks {
    pub open: unsafe extern "C" fn(op: *const u8, op_len: i32, instances: i32, reserved: i32) -> i32,
    pub apply_text: unsafe extern "C" fn(data: *const u8, byte_len: i32, instance_leaf: i32, reserved: i32) -> i32,
    pub apply_int: unsafe extern "C" fn(op: *const u8, op_len: i32, instance_slot: i32, value: i32) -> i32,
    pub apply_bool: unsafe extern "C" fn(op: *const u8, op_len: i32, instance_slot: i32, value: i32) -> i32,
    pub apply_str: unsafe extern "C" fn(data: *const u8, byte_len: i32, instance_slot: i32, reserved: i32) -> i32,
    pub poll_event: unsafe extern "C" fn(op: *const u8, op_len: i32, session: i32, reserved: i32) -> i32,
    pub close: unsafe extern "C" fn(op: *const u8, op_len: i32, session: i32, reserved: i32) -> i32,
}

static UI980_HOOKS: std::sync::RwLock<Option<Ui980Hooks>> = std::sync::RwLock::new(None);

/// Install the host hooks (host side only). 0 = installed; -100 = already
/// installed (uninstall first); -101 = null table.
#[no_mangle]
pub extern "C" fn ui980_install(hooks: *const Ui980Hooks) -> i32 {
    if hooks.is_null() {
        return -101;
    }
    let Ok(mut cell) = UI980_HOOKS.write() else { return -100 };
    if cell.is_some() {
        return -100;
    }
    unsafe { *cell = Some(std::ptr::read_unaligned(hooks)) };
    0
}

/// Drop the installed hooks (host session teardown). -100 = none installed.
#[no_mangle]
pub extern "C" fn ui980_uninstall() -> i32 {
    let Ok(mut cell) = UI980_HOOKS.write() else { return -100 };
    if cell.is_none() {
        return -100;
    }
    *cell = None;
    0
}

fn with_hooks(f: impl FnOnce(&Ui980Hooks) -> i32) -> i32 {
    match UI980_HOOKS.read() {
        Ok(guard) => match guard.as_ref() {
            Some(h) => f(h),
            None => -100,
        },
        Err(_) => -100,
    }
}

/// Open a UI session for `instances` component instances. Returns the
/// session handle (>= 1) or a negative named status.
// auto-ffi fn ui_open symbol=ui980.open.v1 form=pure ret=i32
pub fn ui_open(op: &str, instances: i32, reserved: i32) -> i32 {
    with_hooks(|h| unsafe { (h.open)(op.as_ptr(), op.len() as i32, instances, reserved) })
}

/// Apply one text-LEAF update to the CURRENT session (leaf table in
/// declaration order; bytes are copied to UI ownership before the
/// provider returns). `instance_leaf` = instance*1000 + leaf.
// auto-ffi fn ui_apply_text symbol=ui980.apply_text.v1 form=pure ret=i32
pub fn ui_apply_text(text: &str, instance_leaf: i32, reserved: i32) -> i32 {
    with_hooks(|h| unsafe {
        (h.apply_text)(text.as_ptr(), text.len() as i32, instance_leaf, reserved)
    })
}

/// Apply one int state-SLOT update to the CURRENT session (event hot
/// path; single active-window discipline). `instance_slot` =
/// instance*1000 + slot.
// auto-ffi fn ui_apply_int symbol=ui980.apply_int.v1 form=pure ret=i32
pub fn ui_apply_int(op: &str, instance_slot: i32, value: i32) -> i32 {
    with_hooks(|h| unsafe { (h.apply_int)(op.as_ptr(), op.len() as i32, instance_slot, value) })
}

/// Apply one bool state-SLOT update to the CURRENT session (value rides
/// as 0/1). `instance_slot` = instance*1000 + slot.
// auto-ffi fn ui_apply_bool symbol=ui980.apply_bool.v1 form=pure ret=i32
// PLAN-104：value 走 **i32 标量**（0/1）而不是 bool——ABI 的 bool 参与调用时
// packed 槽位实参错位（真窗实证：调用串 slot=6，hook 实收 instance_slot=48），
// 与桥内 hook 表的 i32 签名也对齐；hook 侧按 `value != 0` 解释。
pub fn ui_apply_bool(op: &str, instance_slot: i32, value: i32) -> i32 {
    with_hooks(|h| unsafe { (h.apply_bool)(op.as_ptr(), op.len() as i32, instance_slot, value) })
}

/// Apply one str state-SLOT update to the CURRENT session (field table;
/// distinct lane from text leaves). `instance_slot` = instance*1000 + slot.
// auto-ffi fn ui_apply_str symbol=ui980.apply_str.v1 form=pure ret=i32
pub fn ui_apply_str(value: &str, instance_slot: i32, reserved: i32) -> i32 {
    with_hooks(|h| unsafe {
        (h.apply_str)(value.as_ptr(), value.len() as i32, instance_slot, reserved)
    })
}

/// Poll one typed event from the session: 0 = none; > 0 =
/// (instance+1)*1000 + (target+1); negative = named refusal (stale or
/// closed sessions refuse before dequeue).
// auto-ffi fn ui_poll_event symbol=ui980.poll_event.v1 form=pure ret=i32
pub fn ui_poll_event(op: &str, session: i32, reserved: i32) -> i32 {
    with_hooks(|h| unsafe { (h.poll_event)(op.as_ptr(), op.len() as i32, session, reserved) })
}

/// Close the session: later apply/poll refuse with the stale status and
/// late events never revive it. 0 = closed; negative = named refusal.
// auto-ffi fn ui_close symbol=ui980.close.v1 form=pure ret=i32
pub fn ui_close(op: &str, session: i32, reserved: i32) -> i32 {
    with_hooks(|h| unsafe { (h.close)(op.as_ptr(), op.len() as i32, session, reserved) })
}
"#;

/// ui980 provider 的注册名（E0 请求 `provider` 字段使用）。
pub const UI980_PROVIDER_NAME: &str = "p980_ui980_native";

/// ui980 构建根（同 HELLO F0 纪律：环境显式指定，否则本仓 target/ 下；
/// 首次构建后走 build_source 新鲜度缓存，测试/子进程零 rustc）。
pub fn stable_ui980_root() -> PathBuf {
    if let Ok(p) = std::env::var("ACE_NODE_DESKTOP_ROOT") {
        return PathBuf::from(p);
    }
    let mut p = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    while p.file_name().map(|n| n != "target").unwrap_or(true) && p.pop() {}
    p.join("ace-node-desktop")
}

/// Returns the process's registered provider, preparing it once when needed.
static UI980_PROVIDER_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn ensure_ui980_provider() -> Result<PathBuf, String> {
    let mut cached = UI980_PROVIDER_PATH
        .lock()
        .map_err(|_| "ui980 provider path lock was poisoned".to_string())?;
    if let Some(path) = cached.as_ref() {
        return Ok(path.clone());
    }
    auto_lang_ace_host::install().map_err(|e| format!("ace host install: {e}"))?;
    let source = UI980_PROVIDER_SOURCE.replacen(
        "target=x86_64-pc-windows-msvc",
        &format!("target={}", ace_abi::rust_provider::host_rust_target()),
        1,
    );
    if !auto_lang_ace_host::provider_is_admitted(UI980_PROVIDER_NAME) {
        auto_lang_ace_host::register_inproc_source_provider(
            UI980_PROVIDER_NAME,
            &source,
            ui980_inproc_resolver(),
        )?;
    }
    let path = PathBuf::from("inproc://ui980_native");
    *cached = Some(path.clone());
    Ok(path)
}

/// Validates and registers the ui980 provider against `root` without silently falling back to a
/// live compiler when a prepared identity is required or empty (PLAN-250 V-01).
pub fn ensure_ui980_provider_at(
    root: &std::path::Path,
    prepared_rustc: Option<&str>,
    allow_live_build: bool,
) -> Result<PathBuf, String> {
    auto_lang_ace_host::install().map_err(|e| format!("ace host install: {e}"))?;
    let source = UI980_PROVIDER_SOURCE.replacen(
        "target=x86_64-pc-windows-msvc",
        &format!("target={}", ace_abi::rust_provider::host_rust_target()),
        1,
    );
    match prepared_rustc {
        Some(rustc) => {
            if rustc.trim().is_empty() {
                return Err(format!(
                    "prepared ui980 provider identity ACE_NODE_DESKTOP_PREPARED_RUSTC is empty (root={})",
                    root.display()
                ));
            }
            auto_lang_ace_host::register_prepared_source_provider(
                UI980_PROVIDER_NAME,
                root,
                &source,
                rustc,
            )
        }
        None => {
            if !allow_live_build {
                return Err(format!(
                    "prepared ui980 provider required at `{}` (set ACE_NODE_DESKTOP_ROOT and ACE_NODE_DESKTOP_PREPARED_RUSTC; live rustc compilation is disabled)",
                    root.display()
                ));
            }
            // Multiple desktop children can enter with the same cold provider root.
            // Hold the file lock through cache validation, compilation and registration.
            std::fs::create_dir_all(root).map_err(|error| error.to_string())?;
            let lock_path = root.join("ui980-build.lock");
            let lock = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&lock_path)
                .map_err(|error| format!("ui980 provider lock {}: {error}", lock_path.display()))?;
            lock.lock()
                .map_err(|error| format!("ui980 provider lock {}: {error}", lock_path.display()))?;
            auto_lang_ace_host::register_source_provider(
                UI980_PROVIDER_NAME,
                root,
                &source,
            )
        }
    }
}

/// Validates a prepared ui980 provider directory against the host contract without mutating the
/// global provider table (used by preflight checks and V-01 negative controls).
pub fn check_prepared_ui980_provider_at(
    root: &std::path::Path,
    prepared_rustc: Option<&str>,
) -> Result<ace_abi::rust_provider::RustProviderBuild, String> {
    let rustc = prepared_rustc.ok_or_else(|| {
        format!(
            "prepared ui980 provider required at `{}` (missing ACE_NODE_DESKTOP_PREPARED_RUSTC)",
            root.display()
        )
    })?;
    if rustc.trim().is_empty() {
        return Err(format!(
            "prepared ui980 provider identity is empty at `{}`",
            root.display()
        ));
    }
    let source = UI980_PROVIDER_SOURCE.replacen(
        "target=x86_64-pc-windows-msvc",
        &format!("target={}", ace_abi::rust_provider::host_rust_target()),
        1,
    );
    ace_abi::rust_provider::load_prepared_source(root, &source, rustc)
}

// ---------------------------------------------------------------------------
// UI session host：显示模型 + typed 事件队列 + 证据（UI 所有，世代纪律）
// ---------------------------------------------------------------------------

/// 一次实际 UI 提交的证据行。
#[derive(Clone, Debug)]
pub struct AppliedUpdate {
    pub instance: usize,
    pub kind: &'static str,
    pub slot: usize,
    pub value: String,
}

/// 一个 UI session 的宿主侧状态（窗口渲染与证据的直接来源）。
#[derive(Debug, Default)]
pub struct HostSession {
    pub id: i32,
    pub generation: u64,
    pub instances: usize,
    /// 每实例文本叶（叶声明序）。
    pub texts: Vec<Vec<String>>,
    /// 每实例状态槽（字段声明序）。
    pub states: Vec<Vec<(String, String)>>,
    /// PLAN-104：每实例、每文本叶的可见性（条件分支求值；叶序与 texts 一致）。
    pub visibility: Vec<Vec<bool>>,
    /// PLAN-104：元素 label 展示行（`h2 .title` / `span "✓"` 族；仅显示）。
    pub labels: Vec<Vec<String>>,
    /// 事件目标（声明序）：(label, msg)。
    pub buttons: Vec<(String, String)>,
    /// PLAN-980 B-AV U01（输入组件面）：文本输入目标（声明序，接 buttons
    /// 之后编号）：(绑定字段名, 数值型？)。渲染值取该实例状态行——受控单
    /// 向数据流（键入→typed 事件→AV 重放→apply→回显）。
    pub inputs: Vec<(String, bool)>,
    widget_tree: Option<Arc<[ace_core::source::age_component::ComponentViewItem]>>,
    widget_instances: Vec<widgets::State>,
    widget_values: Vec<Arc<[(String, AceStateValue)]>>,
    package_frames: Vec<Arc<PackageFrame>>,
    recent_package_frames: Vec<VecDeque<Arc<PackageFrame>>>,
    package_images: Option<Arc<package_images::PackageImages>>,
    focus_epoch: Arc<AtomicU64>,
    focus_request: Option<crate::ui::component::FocusRequest>,
    package_events: VecDeque<QueuedPackageEvent>,
    package_workers_pending: Vec<bool>,
    package_focus_notices: VecDeque<(usize, u64, PackageFocusNotice)>,
    queue: VecDeque<(usize, usize, bool)>,
    closed: bool,
    /// 证据：实际 UI 提交计数/轨迹、poll 计数、late/stale 拒绝计数。
    pub applies: u64,
    pub applied: Vec<AppliedUpdate>,
    pub polled: u64,
    consumed_events: usize,
    taken_awaited_events: usize,
    pub late_dropped: u64,
    pub stale_rejected: u64,
    /// PLAN-005：文本叶提交轨迹（每次 `ui_apply_text` 后该实例的整行文本，
    /// 有界）。`texts` 只留终态，关窗时也不清——真窗验证据此读出逐次
    /// 交互后的显示轨迹，而不是只看最后一帧。
    pub text_history: Vec<Vec<String>>,
}

/// `HostSession::text_history` 的保留上限（最早的先丢）。
const TEXT_HISTORY_CAP: usize = 64;

#[derive(Debug)]
struct QueuedPackageEvent {
    instance: usize,
    revision: u64,
    target: usize,
    action: Option<PackageQueuedAction>,
    input: PackageEventInput,
    typed: Option<(String, Vec<AceStateValue>)>,
    media: Option<QueuedMedia>,
    /// The payload of a media report.
    payload: Option<AceStateValue>,
    /// The event structure of the frame the event was prepared for.
    structure: u64,
    origin: PackageEventOrigin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PackageEventOrigin {
    Live,
    Script,
    AwaitedScript,
}

#[derive(Debug)]
struct QueuedMedia {
    path: Vec<usize>,
    key: MediaKey,
    generation: u64,
}

impl QueuedMedia {
    fn target(&self, frame: &PackageFrame) -> Option<usize> {
        frame.media_target(&self.path, self.key, self.generation)
    }
}

/// What the package lane took from a session's queue for one step.
enum Taken {
    /// An event of the frame's view; `target` is its checked action.
    Frame {
        target: usize,
        input: PackageEventInput,
    },
    /// A typed event the script sent by name; it is not bound to a target.
    Typed {
        message: String,
        args: Vec<AceStateValue>,
    },
    /// A media report of a controlled element; `target` is its binding.
    Media {
        target: usize,
        payload: Option<AceStateValue>,
    },
}

impl HostSession {
    fn new(id: i32, generation: u64, instances: usize) -> Self {
        Self {
            id,
            generation,
            instances,
            texts: vec![Vec::new(); instances],
            states: vec![Vec::new(); instances],
            visibility: vec![Vec::new(); instances],
            labels: vec![Vec::new(); instances],
            buttons: Vec::new(),
            inputs: Vec::new(),
            widget_tree: None,
            widget_instances: Vec::new(),
            widget_values: Vec::new(),
            package_frames: Vec::new(),
            recent_package_frames: Vec::new(),
            package_images: None,
            focus_epoch: Arc::new(AtomicU64::new(0)),
            focus_request: None,
            package_events: VecDeque::new(),
            package_workers_pending: vec![false; instances],
            package_focus_notices: VecDeque::new(),
            queue: VecDeque::new(),
            closed: false,
            applies: 0,
            applied: Vec::new(),
            polled: 0,
            consumed_events: 0,
            taken_awaited_events: 0,
            late_dropped: 0,
            stale_rejected: 0,
            text_history: Vec::new(),
        }
    }

    /// Checked view and click targets for the currently published revision.
    pub fn package_frame(&self, instance: usize) -> Option<&PackageFrame> {
        self.package_frames.get(instance).map(Arc::as_ref)
    }

    fn publish_focus(&mut self, target: Option<String>) {
        let expected = self
            .focus_epoch
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        self.focus_request = target.map(|target| {
            crate::ui::component::FocusRequest::new(target, Arc::clone(&self.focus_epoch), expected)
        });
    }
}

/// 宿主全局：session 表 + 当前 session + 晚到事件靶与无处路由计数。
struct NodeDesktopHost {
    sessions: Vec<HostSession>,
    next_session: i32,
    next_generation: u64,
    current: Option<i32>,
    /// 关闭 session 后保留其 id（late 事件的定向靶）。
    stale_targets: Vec<i32>,
    /// 无 session 可路由的事件（尚未 open 或已全关）。
    no_session_events: u64,
}

impl NodeDesktopHost {
    fn new() -> Self {
        Self {
            sessions: Vec::new(),
            next_session: 1,
            next_generation: 1,
            current: None,
            stale_targets: Vec::new(),
            no_session_events: 0,
        }
    }

    fn get(&mut self, id: i32) -> Option<&mut HostSession> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }
}

static HOST: OnceLock<RwLock<NodeDesktopHost>> = OnceLock::new();
/// 窗口渲染帧计数（真实渲染观察面）。
pub static NODE_DESKTOP_FRAMES: AtomicUsize = AtomicUsize::new(0);

/// PLAN-1134（T-04，AC-04）：输入到绘制的采样口。在**输入注入点**记时刻（连同
/// 当时的门闩状态），在 `view()`（真实绘制边界）把上一枚输入的时延结账入表。
/// 只由测试/验收入口开启（生产路径零开销）。
///
/// **量度边界（勿过度解读）**：本口量的是「输入被注入 → 下一帧建帧」的时延，
/// 即帧循环在门闩期间仍在转。它**不**证明该输入已被处理或可见提交——包车道在
/// 请求在途期间把输入**排队到在途结束后**才派发（见 `step_package_lane` 的
/// `ready` 门），所以门闩期样本对应的输入此刻尚未提交。输入是否真的被派发以
/// 证据 JSON 的 `dispatch_log` 为准。
pub static INPUT_DRAW_SAMPLES: std::sync::OnceLock<
    std::sync::Mutex<Vec<(std::time::Duration, bool)>>,
> = std::sync::OnceLock::new();
/// 最近一次注入输入的时刻与当时的门闩状态（`None` = 没有待结账输入）。
/// 门闩 = 该实例有在途 Http 请求（AC-04 要求"门闩期间"的真实输入）。
pub static INPUT_DRAW_PENDING: std::sync::OnceLock<
    std::sync::Mutex<Option<(std::time::Instant, bool)>>,
> = std::sync::OnceLock::new();

/// PLAN-1134（T-04）：打开采样口（验收入口调用；同进程幂等）。
pub fn enable_input_draw_sampling() {
    let _ = INPUT_DRAW_SAMPLES.set(std::sync::Mutex::new(Vec::new()));
    let _ = INPUT_DRAW_PENDING.set(std::sync::Mutex::new(None));
    let _ = UI_LAST_DRAW.set(std::sync::Mutex::new(None));
}

/// 采样口是否开启。
pub fn input_draw_sampling_on() -> bool {
    INPUT_DRAW_SAMPLES.get().is_some()
}

/// PLAN-1134（T-04）：首个输入注入的时刻（`WM_NULL` 探测据此区分"采样窗口内"
/// 与窗口启动/收尾阶段的超时）。
pub static SAMPLING_STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// PLAN-1134（T-04）：采样窗口起点（无采样时 `None`）。
pub fn sampling_started() -> Option<std::time::Instant> {
    SAMPLING_STARTED.get().copied()
}

/// PLAN-1134（T-04）：UI 线程停顿定位——`step()` 进/出计数与最近一次建帧时刻。
/// `WM_NULL` 超时的瞬间读这组值：`step_in_progress=true` = 卡在我们的事件步
/// 里；`false` 且距上次建帧很久 = 卡在 iced/winit/GPU 一侧。
pub static UI_STEP_ENTERED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static UI_STEP_EXITED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static UI_LAST_DRAW: std::sync::OnceLock<std::sync::Mutex<Option<std::time::Instant>>> =
    std::sync::OnceLock::new();

/// `step()` 是否正在执行（进/出计数不等）。
pub fn ui_step_in_progress() -> bool {
    UI_STEP_ENTERED.load(Ordering::Relaxed) != UI_STEP_EXITED.load(Ordering::Relaxed)
}

// PLAN-1134（D-1134-01）：`view()` 的耗时（布局 + 建帧）。`WM_NULL` 的诊断需要
// 区分"卡在事件步"（`ui_step_in_progress`）与"卡在建帧"（这里）——两者都不是
// iced/wgpu 的呈现路径。计数单位为微秒。
pub static UI_VIEW_ENTERED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static UI_VIEW_EXITED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static UI_VIEW_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static UI_VIEW_MICROS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static UI_VIEW_MAX_MICROS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// `view()` 是否正在执行（进/出计数不等）。
pub fn ui_view_in_progress() -> bool {
    UI_VIEW_ENTERED.load(Ordering::Relaxed) != UI_VIEW_EXITED.load(Ordering::Relaxed)
}

/// 建帧耗时汇总：`(次数, 合计微秒, 单次最大微秒)`。
pub fn ui_view_stats() -> (u64, u64, u64) {
    (
        UI_VIEW_COUNT.load(Ordering::Relaxed),
        UI_VIEW_MICROS.load(Ordering::Relaxed),
        UI_VIEW_MAX_MICROS.load(Ordering::Relaxed),
    )
}

/// `view()` 的计时代理：建帧的每条退出路径都会记账。
pub struct ViewScope(std::time::Instant);

impl ViewScope {
    pub fn enter() -> Self {
        UI_VIEW_ENTERED.fetch_add(1, Ordering::Relaxed);
        Self(std::time::Instant::now())
    }
}

impl Drop for ViewScope {
    fn drop(&mut self) {
        let micros = self.0.elapsed().as_micros() as u64;
        UI_VIEW_EXITED.fetch_add(1, Ordering::Relaxed);
        UI_VIEW_COUNT.fetch_add(1, Ordering::Relaxed);
        UI_VIEW_MICROS.fetch_add(micros, Ordering::Relaxed);
        UI_VIEW_MAX_MICROS.fetch_max(micros, Ordering::Relaxed);
    }
}

/// 距最近一次建帧的毫秒数（尚未建帧 = `None`）。
pub fn ms_since_last_draw() -> Option<f64> {
    UI_LAST_DRAW
        .get()?
        .lock()
        .ok()?
        .map(|at| at.elapsed().as_secs_f64() * 1000.0)
}

// ---------------------------------------------------------------------------
// PLAN-1134（D-1134-07）：后端完成唤醒
// ---------------------------------------------------------------------------

/// 完成信号（`notify_one` 会在无等待者时留一个许可，不会丢；多枚完成合并成一次唤醒）。
static BACKEND_WAKE: std::sync::OnceLock<std::sync::Arc<tokio::sync::Notify>> =
    std::sync::OnceLock::new();
/// 累计唤醒次数（证据面；空闲宿主据此与 `frames_rendered` 对账）。
pub static BACKEND_WAKES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// 唤醒源的共享句柄（iced 订阅持有一个）。
pub fn backend_wake_handle() -> std::sync::Arc<tokio::sync::Notify> {
    BACKEND_WAKE
        .get_or_init(|| std::sync::Arc::new(tokio::sync::Notify::new()))
        .clone()
}

/// 一次在途请求/事件落地：显式叫醒空闲宿主（不依赖下一次 `step()` 轮询）。
/// 任意线程可调；无人订阅时只是计数。
pub fn notify_backend_completion() {
    BACKEND_WAKES.fetch_add(1, Ordering::Relaxed);
    backend_wake_handle().notify_one();
}

/// 已发出的唤醒次数（证据 JSON 用）。
pub fn backend_wake_count() -> u64 {
    BACKEND_WAKES.load(Ordering::Relaxed)
}

/// 验收 seam：`AUTO_UI_TICK_INTERVAL_MS` 覆盖桌面宿主的步进周期（默认 20 ms =
/// 生产值）。把周期调大后，"完成 → 呈现"若仍远快于该周期，就只可能来自完成
/// 唤醒而不是计时器步进（D-1134-07 的关闭证据）。
pub fn tick_interval_override_ms() -> Option<u32> {
    std::env::var("AUTO_UI_TICK_INTERVAL_MS")
        .ok()
        .and_then(|value| value.trim().parse::<u32>().ok())
        .filter(|ms| *ms > 0)
}

/// PLAN-1134（T-04）：在**输入注入点**记时刻与门闩状态（`latch_held` =
/// 该实例此刻有在途 Http 请求）。
pub fn mark_input_injected(latch_held: bool) {
    let _ = SAMPLING_STARTED.set(std::time::Instant::now());
    let Some(pending) = INPUT_DRAW_PENDING.get() else {
        return;
    };
    if let Ok(mut pending) = pending.lock() {
        *pending = Some((std::time::Instant::now(), latch_held));
    }
}

/// PLAN-1134（T-04）：在**绘制边界**结账上一枚输入（无待结账则空操作）。
pub fn settle_input_draw_sample() {
    let (Some(samples), Some(pending)) = (INPUT_DRAW_SAMPLES.get(), INPUT_DRAW_PENDING.get())
    else {
        return;
    };
    let Some((started, latch_held)) = pending.lock().ok().and_then(|mut p| p.take()) else {
        return;
    };
    if let Ok(mut samples) = samples.lock() {
        samples.push((started.elapsed(), latch_held));
    }
}

/// PLAN-1134（T-04）：取走已采样的时延（毫秒, 门闩是否保持）。
pub fn take_input_draw_samples() -> Vec<(f64, bool)> {
    INPUT_DRAW_SAMPLES
        .get()
        .and_then(|samples| samples.lock().ok().map(|mut s| std::mem::take(&mut *s)))
        .unwrap_or_default()
        .into_iter()
        .map(|(d, latch)| (d.as_secs_f64() * 1000.0, latch))
        .collect()
}

fn host() -> &'static RwLock<NodeDesktopHost> {
    HOST.get_or_init(|| RwLock::new(NodeDesktopHost::new()))
}

thread_local! {
    static CURRENT_SESSION_TLS: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
}

fn current_session_id_of(h: &NodeDesktopHost) -> Option<i32> {
    CURRENT_SESSION_TLS
        .get()
        .filter(|&id| h.sessions.iter().any(|session| session.id == id && !session.closed))
        .or(h.current)
}

/// 当前 session 的只读快照（窗口 view 消费）。
pub fn current_session<R>(f: impl FnOnce(&HostSession) -> R) -> Option<R> {
    let h = host().read().ok()?;
    let id = current_session_id_of(&h)?;
    h.sessions.iter().find(|s| s.id == id).map(f)
}

fn select_host_session(id: i32) {
    let mut host = host().write().unwrap();
    if host.get(id).is_some_and(|session| !session.closed) {
        host.current = Some(id);
        CURRENT_SESSION_TLS.set(Some(id));
    }
}

pub fn push_session_event(id: i32, instance: usize, target: usize) {
    queue_session_event(id, instance, target, false);
}

fn queue_session_event(id: i32, instance: usize, target: usize, scripted: bool) {
    let mut host = host().write().unwrap();
    if let Some(session) = host.get(id) {
        if session.closed {
            session.late_dropped += 1;
        } else {
            session.queue.push_back((instance, target, scripted));
        }
    }
}

/// A scripted typed event enters the same queue as a scripted click, so the
/// lane takes it in order with the script's clicks and never while an
/// operation is in flight. It needs a published frame for the instance. A
/// message a media element binds is delivered as that element's report (what
/// a pointer on a seek bar produces), with the argument as the payload.
fn push_script_package_event(id: i32, instance: usize, message: String, args: Vec<AceStateValue>) {
    let mut host = host().write().unwrap();
    let Some(session) = host.get(id) else {
        return;
    };
    if session.closed {
        session.late_dropped += 1;
        return;
    }
    let Some(frame) = session.package_frame(instance) else {
        return;
    };
    let revision = frame.revision;
    if let Some((target, path, key, generation)) = frame.media_binding(&message) {
        session.package_events.push_back(QueuedPackageEvent {
            instance,
            revision,
            target,
            action: None,
            input: PackageEventInput::Activation,
            typed: None,
            media: Some(QueuedMedia {
                path,
                key,
                generation,
            }),
            payload: args.into_iter().next(),
            structure: frame.structure(),
            origin: PackageEventOrigin::Script,
        });
        return;
    }
    session.package_events.push_back(QueuedPackageEvent {
        instance,
        revision,
        target: 0,
        action: None,
        input: PackageEventInput::Activation,
        typed: Some((message, args)),
        media: None,
        payload: None,
        structure: frame.structure(),
        origin: PackageEventOrigin::Script,
    });
}

/// A media report enters the same revisioned queue as a pointer click, bound
/// to the element and key the author declared. The lane takes it only while
/// the current frame still binds that key on that element.
fn push_package_media(
    id: i32,
    instance: usize,
    media: QueuedMedia,
    payload: Option<AceStateValue>,
) {
    let mut host = host().write().unwrap();
    let Some(session) = host.get(id) else {
        return;
    };
    if session.closed {
        session.late_dropped += 1;
        return;
    }
    let bound = session.package_frame(instance).and_then(|frame| {
        let target = media.target(frame)?;
        Some((frame.revision, target, frame.structure()))
    });
    match bound {
        Some((revision, target, structure)) => {
            session.package_events.push_back(QueuedPackageEvent {
                instance,
                revision,
                target,
                action: None,
                input: PackageEventInput::Activation,
                typed: None,
                media: Some(media),
                payload,
                structure,
                origin: PackageEventOrigin::Live,
            })
        }
        None => session.stale_rejected += 1,
    }
}

/// A scripted event the host takes at once (delivered or refused) counts as
/// consumed, like one taken from a queue.
fn count_taken_event(id: Option<i32>) {
    if let Ok(mut host) = host().write() {
        if let Some(front) = id.and_then(|id| host.get(id)) {
            front.consumed_events += 1;
        }
    }
}

fn push_package_event(
    id: i32,
    instance: usize,
    revision: u64,
    target: usize,
    input: PackageEventInput,
) {
    queue_package_event(
        id,
        instance,
        revision,
        target,
        input,
        PackageEventOrigin::Live,
    );
}

fn queue_package_event(
    id: i32,
    instance: usize,
    revision: u64,
    target: usize,
    input: PackageEventInput,
    origin: PackageEventOrigin,
) -> bool {
    queue_checked_package_event(id, instance, Some((revision, target)), None, input, origin)
}

fn is_rq_session() -> bool {
    std::env::var_os("AUTO_OS_RQ_ENDPOINT").is_some()
        || std::env::var("AUTO_UI_AV_WINDOW")
            .is_ok_and(|value| value.trim().eq_ignore_ascii_case("rq"))
}

fn allows_revision_revalidation(action_key: &str, rq_session: bool) -> bool {
    action_key == "ondblclick"
        || action_key.starts_with("onkeydown.")
        || (rq_session && action_key == "onclick")
}

fn queue_checked_package_event(
    id: i32,
    instance: usize,
    current: Option<(u64, usize)>,
    terminal: Option<&PackageQueuedAction>,
    input: PackageEventInput,
    origin: PackageEventOrigin,
) -> bool {
    let mut host = host().write().unwrap();
    if let Some(session) = host.get(id) {
        if session.closed {
            session.late_dropped += 1;
        } else if let Some((frame, target)) = session.package_frame(instance).and_then(|frame| {
            let target = match terminal {
                Some(binding) => frame.queued_action_target(binding)?,
                None => {
                    let (revision, target) = current?;
                    if frame.revision == revision {
                        target
                    } else {
                        // A background Tick or focus handler may advance the frame
                        // revision while FocusTarget/MouseArea/RqProjector still
                        // carries a recent revision's target. Revalidate only checked
                        // ondblclick / onkeydown.* (and onclick in RQ mode).
                        let prev = session
                            .recent_package_frames
                            .get(instance)
                            .and_then(|frames| frames.iter().rev().find(|prev| prev.revision == revision))?;
                        let action_key = prev.actions().get(target)?.source.key.to_ascii_lowercase();
                        if !allows_revision_revalidation(&action_key, is_rq_session()) {
                            return None;
                        }
                        let queued = prev.queued_action(target)?;
                        frame.queued_action_target(&queued)?
                    }
                }
            };
            frame.accepts_target(target, &input).then_some((frame, target))
        }) {
            let revision = frame.revision;
            // RQ batches may contain several clicks before the worker wakes.
            // Carry only a checked action, revalidated by queued_action_target
            // after a revision change. Local pre-worker clicks stay frame-only.
            let action = frame.queued_action(target).filter(|_| {
                origin == PackageEventOrigin::AwaitedScript
                    || session.package_workers_pending[instance]
                    || is_rq_session()
                    || !frame.actions()[target]
                        .source
                        .key
                        .eq_ignore_ascii_case("onclick")
            });
            session.package_events.push_back(QueuedPackageEvent {
                instance,
                revision,
                target,
                action,
                input,
                typed: None,
                media: None,
                payload: None,
                structure: frame.structure(),
                origin,
            });
            return true;
        } else {
            session.stale_rejected += 1;
        }
    }
    false
}

fn push_package_focus(id: i32, instance: usize, revision: u64, control: String, gained: bool) {
    let mut host = host().write().unwrap();
    let Some(session) = host.get(id) else { return };
    if session.closed {
        session.late_dropped += 1;
        return;
    }
    let notice = session
        .package_frame(instance)
        .filter(|frame| frame.revision == revision)
        .and_then(|frame| frame.focus_notice(control, gained));
    if let Some(notice) = notice {
        session
            .package_focus_notices
            .push_back((instance, revision, notice));
    } else {
        session.stale_rejected += 1;
    }
}

fn push_script_text(id: i32, instance: usize, target: usize, text: &str) -> bool {
    let resolved = host().write().unwrap().get(id).and_then(|session| {
        let frame = session.package_frame(instance)?;
        let input = PackageEventInput::Text(text.to_string());
        frame
            .accepts_target(target, &input)
            .then_some(frame.revision)
    });
    if let Some(revision) = resolved {
        queue_package_event(
            id,
            instance,
            revision,
            target,
            PackageEventInput::Text(text.to_string()),
            PackageEventOrigin::Script,
        );
        true
    } else {
        false
    }
}

fn push_script_tap(id: i32, instance: usize, target: usize, x: f32, y: f32) {
    let resolved = host().write().unwrap().get(id).and_then(|session| {
        let frame = session.package_frame(instance)?;
        Some((frame.revision, frame.hit_id_at(target, x, y)))
    });
    if let Some((revision, Some(hit))) = resolved {
        queue_package_event(
            id,
            instance,
            revision,
            target,
            PackageEventInput::Hit(hit),
            PackageEventOrigin::Script,
        );
    }
}

fn push_script_pen(
    id: i32,
    instance: usize,
    target: usize,
    x: f32,
    y: f32,
    phase: crate::ui::ace_package_bridge::PenPhase,
) {
    let revision = host()
        .write()
        .unwrap()
        .get(id)
        .and_then(|session| session.package_frame(instance))
        .map(|frame| frame.revision);
    if let Some(revision) = revision {
        queue_package_event(
            id,
            instance,
            revision,
            target,
            PackageEventInput::Pen { x, y, phase },
            PackageEventOrigin::Script,
        );
    }
}

/// 按消息名点击：取当前帧动作表里第一个消息相同且可用的 target。
fn push_script_click_message(id: i32, instance: usize, message: &str) -> bool {
    let resolved = host()
        .write()
        .unwrap()
        .get(id)
        .and_then(|session| session.package_frame(instance))
        .map(|frame| {
            (
                frame.revision,
                frame
                    .action_rows()
                    .iter()
                    .find(|row| row.message == message && !row.disabled)
                    .map(|row| row.target),
            )
        });
    match resolved {
        Some((revision, Some(target))) => {
            queue_package_event(
                id,
                instance,
                revision,
                target,
                PackageEventInput::Activation,
                PackageEventOrigin::Script,
            )
        }
        Some((revision, None)) => {
            // 命中不到：记进诊断（不静默吞），脚本作者据此把步距拉开。
            eprintln!(
                "ace.desktop.script: no enabled action `{message}` yet (revision {revision})"
            );
            false
        }
        None => false,
    }
}

/// PLAN-120（T-15）：脚本步的受检编辑器内容变化——与 Iced 编辑器
/// `on_change` 发出的 `PackageEditorChange` 同一条队列事件。
fn push_script_editor_change(id: i32, instance: usize, target: usize) {
    let revision = host()
        .write()
        .unwrap()
        .get(id)
        .and_then(|session| session.package_frame(instance))
        .map(|frame| frame.revision);
    if let Some(revision) = revision {
        queue_package_event(
            id,
            instance,
            revision,
            target,
            PackageEventInput::EditorChange,
            PackageEventOrigin::Script,
        );
    }
}

/// PLAN-120（T-15）：受检编辑器的内容变化（CPU 测试/宿主观察面）——与 Iced
/// 编辑器 `on_change`、脚本步 `edit` 同一条队列事件；目标取帧里 `oninput` 的
/// 受检事件编号。
pub fn push_editor_change(instance: usize, target: usize) {
    let current = host().read().ok().and_then(|host| current_session_id_of(&host));
    if let Some(id) = current {
        push_script_editor_change(id, instance, target);
    }
}

fn push_script_click(id: i32, instance: usize, target: usize) {
    let revision = host()
        .write()
        .unwrap()
        .get(id)
        .and_then(|session| session.package_frame(instance))
        .map(|frame| frame.revision);
    if let Some(revision) = revision {
        queue_package_event(
            id,
            instance,
            revision,
            target,
            PackageEventInput::Activation,
            PackageEventOrigin::Script,
        );
    } else {
        queue_session_event(id, instance, target, true);
    }
}

/// Admit package input through the same revisioned queue in both desktop hosts.
pub(crate) fn queue_package_message(message: NodeDesktopMsg) -> bool {
    match message {
        NodeDesktopMsg::PackageClick {
            session,
            instance,
            revision,
            target,
        } => {
            // PLAN-120：任一受检点击都收起该实例打开的菜单。
            crate::ui::ace_node_desktop::package_view::menubar_close_instance(session, instance);
            push_package_event(
                session,
                instance,
                revision,
                target,
                PackageEventInput::Activation,
            );
        }
        NodeDesktopMsg::PackageEditorChange {
            session,
            instance,
            revision,
            target,
        } => {
            push_package_event(
                session,
                instance,
                revision,
                target,
                PackageEventInput::EditorChange,
            );
        }
        NodeDesktopMsg::PackageEditorText {
            session,
            instance,
            revision,
            target,
            text_key,
        } => {
            let text = crate::ui::autodown_editor::autodown_editor_text(&text_key)
                .unwrap_or_default();
            push_package_event(
                session,
                instance,
                revision,
                target,
                PackageEventInput::EditorText(text),
            );
        }
        NodeDesktopMsg::PackageSourceText {
            session,
            instance,
            revision,
            target,
            text_key,
        } => {
            let text = crate::ui::code_editor::code_editor_text(&text_key).unwrap_or_default();
            push_package_event(
                session,
                instance,
                revision,
                target,
                PackageEventInput::EditorText(text),
            );
        }
        NodeDesktopMsg::PackageEditorLink {
            session,
            instance,
            revision,
            target,
            target_name,
            anchor,
        } => {
            push_package_event(
                session,
                instance,
                revision,
                target,
                PackageEventInput::EditorLink { target: target_name, anchor },
            );
        }
        NodeDesktopMsg::PackageDocLink {
            session,
            instance,
            revision,
            target,
            href,
        } => {
            push_package_event(
                session,
                instance,
                revision,
                target,
                PackageEventInput::DocLink { href },
            );
        }
        NodeDesktopMsg::PackagePointer {
            session,
            instance,
            revision,
            target,
            x,
            y,
        } => {
            push_package_event(
                session,
                instance,
                revision,
                target,
                PackageEventInput::Pointer { x, y },
            );
        }
        NodeDesktopMsg::PackageHit {
            session,
            instance,
            revision,
            target,
            id,
        } => {
            push_package_event(
                session,
                instance,
                revision,
                target,
                PackageEventInput::Hit(id),
            );
        }
        NodeDesktopMsg::PackagePen {
            session,
            instance,
            revision,
            target,
            x,
            y,
            phase,
        } => {
            push_package_event(
                session,
                instance,
                revision,
                target,
                PackageEventInput::Pen { x, y, phase },
            );
        }
        NodeDesktopMsg::PackageTerminalInput { session, instance, binding, key } => {
            // One notification corresponds to one VT fragment. Never drain a
            // different pane, or treat terminal input as a replaceable field.
            let Some(text) = crate::ui::terminal::terminal_core(&key)
                .and_then(crate::ui::terminal::terminal_drain_input)
            else {
                return false;
            };
            // A refresh between painting and delivery may have changed the
            // revision. Check the authored action and pane again under lock.
            return queue_checked_package_event(
                session, instance, None, Some(&binding), PackageEventInput::Text(text),
                PackageEventOrigin::Live,
            );
        }
        NodeDesktopMsg::PackageText {
            session,
            instance,
            revision,
            target,
            text,
        } => {
            push_package_event(
                session,
                instance,
                revision,
                target,
                PackageEventInput::Text(text),
            );
        }
        NodeDesktopMsg::PackageImageSurface {
            session,
            instance,
            revision,
            target,
            carry,
        } => {
            push_package_event(
                session,
                instance,
                revision,
                target,
                PackageEventInput::ImageSurface(carry),
            );
        }
        NodeDesktopMsg::PackageMedia {
            session,
            instance,
            path,
            key,
            generation,
            payload,
            ..
        } => {
            push_package_media(
                session,
                instance,
                QueuedMedia {
                    path,
                    key,
                    generation,
                },
                payload,
            );
        }
        NodeDesktopMsg::PackageFocus {
            session,
            instance,
            revision,
            control,
            gained,
        } => {
            push_package_focus(session, instance, revision, control, gained);
        }
        _ => return false,
    }
    true
}

/// Projects the selected package session into an embeddable view.
/// Forward its messages through the session host to preserve input ownership.
pub fn selected_package_view() -> Option<View<NodeDesktopMsg>> {
    let frame = current_session(|session| {
        (!session.package_frames.is_empty()).then(|| host_frame(session))
    })
    .flatten()?;
    let mut dialogs = Vec::new();
    let content = render_host_frame(frame, None, false, &mut dialogs);
    Some(View::col().child(content).children(dialogs).build())
}

/// 向当前 session 推入 typed 事件（窗口点击/脚本注入的同一队列边界）。
/// 无活动 session 或已关闭 → 丢弃并计数（不复活、不静默成功）。
pub fn push_event(instance: usize, target: usize) {
    queue_current_event(instance, target, false);
}

fn queue_current_event(instance: usize, target: usize, scripted: bool) {
    if let Ok(mut h) = host().write() {
        let cur_id = current_session_id_of(&h);
        let routed = cur_id.is_some_and(|id| {
            h.get(id).is_some_and(|s| {
                if s.closed {
                    false
                } else {
                    s.queue.push_back((instance, target, scripted));
                    true
                }
            })
        });
        if !routed {
            let stale = h.stale_targets.last().copied();
            match stale {
                Some(id) => {
                    if let Some(s) = h.get(id) {
                        s.late_dropped += 1;
                    }
                }
                None => h.no_session_events += 1,
            }
        }
    }
}

/// 向指定（旧代）session 推 late 事件：须被丢弃并计数（世代纪律反例靶）。
pub fn push_late_event(stale_id: i32) {
    if let Ok(mut h) = host().write() {
        match h.get(stale_id) {
            Some(s) => s.late_dropped += 1,
            None => h.no_session_events += 1,
        }
    }
}

/// 最近一个已关闭 session 的 id（late 事件脚本用）。
pub fn last_closed_session() -> Option<i32> {
    let h = host().read().ok()?;
    h.stale_targets.last().copied()
}

/// 单个 session 的证据快照（CPU 测试/宿主观察面；不含队列内部）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostSessionStats {
    pub id: i32,
    pub generation: u64,
    pub closed: bool,
    pub applies: u64,
    pub polled: u64,
    pub late_dropped: u64,
    pub stale_rejected: u64,
}

/// 读取指定 session 的证据快照（不存在 → None）。
pub fn host_session_stats(id: i32) -> Option<HostSessionStats> {
    let h = host().read().ok()?;
    h.sessions
        .iter()
        .find(|s| s.id == id)
        .map(|s| HostSessionStats {
            id: s.id,
            generation: s.generation,
            closed: s.closed,
            applies: s.applies,
            polled: s.polled,
            late_dropped: s.late_dropped,
            stale_rejected: s.stale_rejected,
        })
}

/// 读取指定 session 的显示模型（texts+states；窗口渲染同源数据）。
pub fn host_session_display(id: i32) -> Option<(Vec<Vec<String>>, Vec<Vec<(String, String)>>)> {
    let h = host().read().ok()?;
    h.sessions
        .iter()
        .find(|s| s.id == id)
        .map(|s| (s.texts.clone(), s.states.clone()))
}

pub(crate) fn host_session_text_applies(id: i32) -> Vec<String> {
    let Ok(host) = host().read() else {
        return Vec::new();
    };
    host.sessions
        .iter()
        .find(|s| s.id == id)
        .into_iter()
        .flat_map(|s| &s.applied)
        .filter(|apply| apply.kind == "text")
        .map(|apply| apply.value.clone())
        .collect()
}

// --- hooks 实现（provider DLL 经函数指针回调；签名与 Ui980Hooks 逐一同型）---

fn tag_matches(op: *const u8, op_len: i32, expected: &[u8]) -> bool {
    if op_len < 0 || op_len as usize != expected.len() {
        return false;
    }
    unsafe { std::slice::from_raw_parts(op, op_len as usize) == expected }
}

unsafe extern "C" fn hook_open(op: *const u8, op_len: i32, instances: i32, _reserved: i32) -> i32 {
    if !tag_matches(op, op_len, b"open") {
        return ui980_status::BAD_OP;
    }
    let n = if instances < 1 { 1 } else { instances as usize };
    let mut h = host().write().unwrap();
    let id = h.next_session;
    h.next_session += 1;
    let generation = h.next_generation;
    h.next_generation += 1;
    h.sessions.push(HostSession::new(id, generation, n));
    h.current = Some(id);
    CURRENT_SESSION_TLS.set(Some(id));
    id
}

fn utf8_payload(data: *const u8, byte_len: i32) -> Result<String, i32> {
    if byte_len < 0 {
        return Err(ui980_status::BAD_BYTES);
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, byte_len as usize) };
    std::str::from_utf8(bytes)
        .map(|t| t.to_string())
        .map_err(|_| ui980_status::BAD_BYTES)
}

/// 打包位解码：instance*1000 + slot/leaf（MIN-A 界：实例 ≤4、槽 <1000）。
fn unpack(a: i32) -> Result<(usize, usize), i32> {
    if a < 0 {
        return Err(ui980_status::BAD_SLOT);
    }
    let v = a as usize;
    Ok((v / 1000, v % 1000))
}

/// 当前 session 槽（热路径/文本/str 车道共用；句柄语义=当前活动 session）。
fn current_or_refuse(h: &mut NodeDesktopHost) -> Result<i32, i32> {
    let current = current_session_id_of(h);
    match current {
        Some(id) => {
            if h.get(id).is_some_and(|s| !s.closed) {
                Ok(id)
            } else {
                if let Some(s) = h.get(id) {
                    s.stale_rejected += 1;
                }
                Err(ui980_status::SESSION_CLOSED)
            }
        }
        None => Err(ui980_status::SESSION_CLOSED),
    }
}

unsafe extern "C" fn hook_apply_text(
    data: *const u8,
    byte_len: i32,
    instance_leaf: i32,
    _reserved: i32,
) -> i32 {
    let text = match utf8_payload(data, byte_len) {
        Ok(t) => t,
        Err(code) => return code,
    };
    let (i, leaf) = match unpack(instance_leaf) {
        Ok(x) => x,
        Err(code) => return code,
    };
    let mut h = host().write().unwrap();
    let id = match current_or_refuse(&mut h) {
        Ok(id) => id,
        Err(code) => return code,
    };
    let Some(s) = h.get(id) else {
        return ui980_status::UNKNOWN_HANDLE;
    };
    if i >= s.instances || leaf >= s.texts[i].len() {
        return ui980_status::BAD_SLOT;
    }
    s.texts[i][leaf] = text.clone();
    s.applies += 1;
    s.applied.push(AppliedUpdate {
        instance: i,
        kind: "text",
        slot: leaf,
        value: text,
    });
    if s.text_history.len() >= TEXT_HISTORY_CAP {
        s.text_history.remove(0);
    }
    s.text_history.push(s.texts[i].clone());
    ui980_status::OK
}

/// 当前 session 的 int 槽提交（事件热路径；句柄语义=当前活动 session）。
unsafe extern "C" fn hook_apply_int(
    op: *const u8,
    op_len: i32,
    instance_slot: i32,
    value: i32,
) -> i32 {
    if !tag_matches(op, op_len, b"apply-int") {
        return ui980_status::BAD_OP;
    }
    let (i, slot) = match unpack(instance_slot) {
        Ok(x) => x,
        Err(code) => return code,
    };
    let mut h = host().write().unwrap();
    let id = match current_or_refuse(&mut h) {
        Ok(id) => id,
        Err(code) => return code,
    };
    let Some(s) = h.get(id) else {
        return ui980_status::UNKNOWN_HANDLE;
    };
    if i >= s.instances || i >= s.states.len() || slot >= s.states[i].len() {
        return ui980_status::BAD_SLOT;
    }
    s.states[i][slot].1 = value.to_string();
    s.applies += 1;
    s.applied.push(AppliedUpdate {
        instance: i,
        kind: "int",
        slot,
        value: value.to_string(),
    });
    ui980_status::OK
}

unsafe extern "C" fn hook_apply_bool(
    op: *const u8,
    op_len: i32,
    instance_slot: i32,
    value: i32,
) -> i32 {
    if !tag_matches(op, op_len, b"apply-bool") {
        return ui980_status::BAD_OP;
    }
    let (i, slot) = match unpack(instance_slot) {
        Ok(x) => x,
        Err(code) => return code,
    };
    let mut h = host().write().unwrap();
    let id = match current_or_refuse(&mut h) {
        Ok(id) => id,
        Err(code) => return code,
    };
    let Some(s) = h.get(id) else {
        return ui980_status::UNKNOWN_HANDLE;
    };
    if i >= s.instances || i >= s.states.len() || slot >= s.states[i].len() {
        return ui980_status::BAD_SLOT;
    }
    let shown = if value != 0 { "true" } else { "false" };
    s.states[i][slot].1 = shown.to_string();
    s.applies += 1;
    s.applied.push(AppliedUpdate {
        instance: i,
        kind: "bool",
        slot,
        value: shown.to_string(),
    });
    ui980_status::OK
}

unsafe extern "C" fn hook_apply_str(
    data: *const u8,
    byte_len: i32,
    instance_slot: i32,
    _reserved: i32,
) -> i32 {
    let text = match utf8_payload(data, byte_len) {
        Ok(t) => t,
        Err(code) => return code,
    };
    let (i, slot) = match unpack(instance_slot) {
        Ok(x) => x,
        Err(code) => return code,
    };
    let mut h = host().write().unwrap();
    let id = match current_or_refuse(&mut h) {
        Ok(id) => id,
        Err(code) => return code,
    };
    let Some(s) = h.get(id) else {
        return ui980_status::UNKNOWN_HANDLE;
    };
    if i >= s.instances || i >= s.states.len() || slot >= s.states[i].len() {
        return ui980_status::BAD_SLOT;
    }
    s.states[i][slot].1 = text.clone();
    s.applies += 1;
    s.applied.push(AppliedUpdate {
        instance: i,
        kind: "str",
        slot,
        value: text,
    });
    ui980_status::OK
}

unsafe extern "C" fn hook_poll_event(
    op: *const u8,
    op_len: i32,
    session: i32,
    _reserved: i32,
) -> i32 {
    if !tag_matches(op, op_len, b"poll") {
        return ui980_status::BAD_OP;
    }
    let mut h = host().write().unwrap();
    let Some(s) = h.get(session) else {
        return ui980_status::UNKNOWN_HANDLE;
    };
    if s.closed {
        s.stale_rejected += 1;
        return ui980_status::SESSION_CLOSED;
    }
    s.polled += 1;
    match s.queue.pop_front() {
        Some((instance, target, scripted)) => {
            if scripted {
                s.consumed_events += 1;
            }
            ((instance + 1) * 1000 + (target + 1)) as i32
        }
        None => 0,
    }
}

unsafe extern "C" fn hook_close(op: *const u8, op_len: i32, session: i32, _reserved: i32) -> i32 {
    if !tag_matches(op, op_len, b"close") {
        return ui980_status::BAD_OP;
    }
    close_host_session(session)
}

fn close_host_session(session: i32) -> i32 {
    let mut h = host().write().unwrap();
    let Some(s) = h.get(session) else {
        return ui980_status::UNKNOWN_HANDLE;
    };
    if s.closed {
        s.stale_rejected += 1;
        return ui980_status::SESSION_CLOSED;
    }
    s.closed = true;
    s.queue.clear();
    if let Some(tree) = s.widget_tree.take() {
        widgets::State::release_session(session, &tree, &mut s.widget_instances);
    }
    s.widget_values.clear();
    s.package_frames.clear();
    s.recent_package_frames.clear();
    s.package_images = None;
    s.publish_focus(None);
    s.package_events.clear();
    s.package_focus_notices.clear();
    if h.current == Some(session) {
        h.current = None;
        h.stale_targets.push(session);
    }
    if CURRENT_SESSION_TLS.get() == Some(session) {
        CURRENT_SESSION_TLS.set(None);
    }
    ui980_status::OK
}

static UI980_INPROC_PANIC_FLAG: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);

extern "C" fn ui980_inproc_panic_flag() -> *mut u32 {
    &UI980_INPROC_PANIC_FLAG as *const _ as *mut u32
}

fn ui980_inproc_view(data: *const u8, byte_len: u64) -> &'static str {
    let bytes = unsafe { std::slice::from_raw_parts(data, byte_len as usize) };
    match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(_) => panic!("auto-ffi f0: caller must guarantee UTF-8 (foreign.utf8)"),
    }
}

macro_rules! define_ui980_inproc_shim {
    ($fn_name:ident, $hook:ident) => {
        unsafe extern "C" fn $fn_name(data: *const u8, byte_len: u64, p0: i32, p1: i32) -> i32 {
            match std::panic::catch_unwind(|| {
                let s = ui980_inproc_view(data, byte_len);
                $hook(s.as_ptr(), s.len() as i32, p0, p1)
            }) {
                Ok(v) => v,
                Err(_) => {
                    UI980_INPROC_PANIC_FLAG.store(1, Ordering::SeqCst);
                    0
                }
            }
        }
    };
}

define_ui980_inproc_shim!(ui980_inproc_open, hook_open);
define_ui980_inproc_shim!(ui980_inproc_apply_text, hook_apply_text);
define_ui980_inproc_shim!(ui980_inproc_apply_int, hook_apply_int);
define_ui980_inproc_shim!(ui980_inproc_apply_bool, hook_apply_bool);
define_ui980_inproc_shim!(ui980_inproc_apply_str, hook_apply_str);
define_ui980_inproc_shim!(ui980_inproc_poll_event, hook_poll_event);
define_ui980_inproc_shim!(ui980_inproc_close, hook_close);

fn ui980_inproc_resolver() -> ace_abi::rust_provider::InprocSymbolResolver {
    std::sync::Arc::new(|name| match name {
        "f0_panic_flag" => Some(ui980_inproc_panic_flag as *const core::ffi::c_void),
        "ui980_open_v1" => Some(ui980_inproc_open as *const core::ffi::c_void),
        "ui980_apply_text_v1" => Some(ui980_inproc_apply_text as *const core::ffi::c_void),
        "ui980_apply_int_v1" => Some(ui980_inproc_apply_int as *const core::ffi::c_void),
        "ui980_apply_bool_v1" => Some(ui980_inproc_apply_bool as *const core::ffi::c_void),
        "ui980_apply_str_v1" => Some(ui980_inproc_apply_str as *const core::ffi::c_void),
        "ui980_poll_event_v1" => Some(ui980_inproc_poll_event as *const core::ffi::c_void),
        "ui980_close_v1" => Some(ui980_inproc_close as *const core::ffi::c_void),
        _ => None,
    })
}

static HOOKS_INSTALLED: AtomicU64 = AtomicU64::new(0);

/// 注册进程内 ui980 provider 并激活宿主 hooks（幂等；零 rustc、零外部 `.so`/`.dll`）。
pub fn install_ui980_lane() -> Result<(), String> {
    if HOOKS_INSTALLED.load(Ordering::SeqCst) == 1 {
        return Ok(());
    }
    ensure_ui980_provider()?;
    HOOKS_INSTALLED.store(1, Ordering::SeqCst);
    Ok(())
}

// ---------------------------------------------------------------------------
// 桥：装载（Schema/verify/AV 真值）→ open → 受控事件循环（poll→AV 重放→apply）
// ---------------------------------------------------------------------------

/// 事件目标（按钮）规格：label + msg 名（view 树投影提取）。
#[derive(Clone, Debug)]
pub struct ButtonSpec {
    pub label: String,
    pub msg: String,
    payload: Option<Vec<ButtonPayload>>,
}

#[derive(Clone, Debug)]
enum ButtonPayload {
    Value(AceStateValue),
    State(String),
}

impl ButtonPayload {
    fn from_arg(arg: &ace_core::source::ast::Arg) -> Result<Self, String> {
        use ace_core::source::ast::{Arg, ExprKind};
        let Arg::Pos(expr) = arg else {
            return Err("ace.desktop.event-payload: expected a positional argument".into());
        };
        let value = match &expr.kind {
            ExprKind::StrLit(value) => AceStateValue::Str(value.clone()),
            ExprKind::IntLit(value) => AceStateValue::Int(*value),
            ExprKind::BoolLit(value) => AceStateValue::Bool(*value),
            ExprKind::Var(name) => return Ok(Self::State(name.name.clone())),
            ExprKind::Field { base, name } if matches!(&base.kind, ExprKind::Var(id) if id.name == "self") =>
            {
                return Ok(Self::State(name.name.clone()));
            }
            _ => {
                return Err(format!(
                    "ace.desktop.event-payload: cannot evaluate button argument @{}..{}",
                    expr.span.start, expr.span.end,
                ))
            }
        };
        Ok(Self::Value(value))
    }

    fn read(&self, state: &[(String, AceStateValue)]) -> Result<AceStateValue, String> {
        match self {
            Self::Value(value) => Ok(value.clone()),
            Self::State(field) => state
                .iter()
                .find(|(name, _)| name == field)
                .map(|(_, value)| value.clone())
                .ok_or_else(|| format!("ace.desktop.event-payload: no current state `{field}`")),
        }
    }
}

/// PLAN-980 B-AV U01：**文本输入目标**规格——`input (value: .field)
/// { oninput: .Msg }`（值绑定=受控回显源；oninput=typed 事件消息）。
/// 载荷类型由绑定字段初值决定（int=数值输入：键入文本在桥面解析，
/// 非数值=具名拒零效果；str=文本输入原样入队）。
#[derive(Clone, Debug)]
pub struct InputSpec {
    pub field: String,
    pub msg: String,
    pub numeric: bool,
}

/// PLAN-110（Q8）：宿主流订阅（SSE）在读线程与桥之间共享的状态。
#[derive(Default)]
pub struct StreamHub {
    stop: AtomicBool,
    queue: Mutex<VecDeque<(usize, String, serde_json::Value)>>,
    status: Mutex<Vec<StreamStatus>>,
}

/// One subscribed endpoint's observation (evidence for "the stream is connected").
#[derive(Debug)]
pub struct StreamStatus {
    pub path: String,
    pub connected: AtomicBool,
    pub events: AtomicUsize,
    /// T-04 R-07：收到但没有显式路由、因此未派发的事件数。
    pub skipped: AtomicUsize,
    pub reconnects: AtomicUsize,
    pub last_error: Mutex<String>,
}

impl StreamStatus {
    fn new(path: &str) -> Self {
        Self {
            path: path.to_owned(),
            connected: AtomicBool::new(false),
            events: AtomicUsize::new(0),
            skipped: AtomicUsize::new(0),
            reconnects: AtomicUsize::new(0),
            last_error: Mutex::new(String::new()),
        }
    }
}

/// A stream variant routed to the root message whose record payload carries it.
#[derive(Clone)]
struct StreamRoute {
    endpoint: usize,
    tag: String,
    message: String,
    fields: Vec<String>,
}

fn stream_origin(origin: &str) -> Option<(String, u16)> {
    let rest = origin.trim_end_matches('/').strip_prefix("http://")?;
    let (host, port) = match rest.rfind(':') {
        Some(at) => (rest[..at].to_owned(), rest[at + 1..].parse().ok()?),
        None => (rest.to_owned(), 80),
    };
    Some((host, port))
}

/// Refill the body buffer; `Ok(false)` means the read timed out (the caller re-checks the stop flag).
fn refill_body(
    reader: &mut std::io::BufReader<std::net::TcpStream>,
    body: &mut Vec<u8>,
    chunked: bool,
) -> std::io::Result<bool> {
    use std::io::{BufRead, Read};
    if !chunked {
        let mut line = Vec::new();
        return match reader.read_until(b'\n', &mut line) {
            Ok(0) => Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "stream closed",
            )),
            Ok(_) => {
                body.extend_from_slice(&line);
                Ok(true)
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Ok(false)
            }
            Err(error) => Err(error),
        };
    }
    let mut size = String::new();
    // A zero-size chunk ends a chunked body; an idle read times out first.
    match reader.read_line(&mut size) {
        Ok(0) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "stream closed",
            ))
        }
        Ok(_) => {}
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) =>
        {
            return Ok(false)
        }
        Err(error) => return Err(error),
    }
    let length = usize::from_str_radix(size.trim().split(';').next().unwrap_or(""), 16)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    if length == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "stream ended",
        ));
    }
    let mut data = vec![0u8; length + 2];
    reader.read_exact(&mut data)?;
    data.truncate(length);
    body.extend_from_slice(&data);
    Ok(true)
}

/// Read one SSE connection to its end; every complete event's data goes to `on_event`.
fn read_event_stream(
    stream: std::net::TcpStream,
    stop: &AtomicBool,
    mut on_event: impl FnMut(&str),
) -> std::io::Result<()> {
    use std::io::{BufRead, BufReader, Read};
    stream.set_read_timeout(Some(std::time::Duration::from_millis(500)))?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    if !line.contains(" 200 ") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("stream refused: {}", line.trim()),
        ));
    }
    let mut chunked = false;
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "stream closed in its head",
            ));
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("transfer-encoding:") && lower.contains("chunked") {
            chunked = true;
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
    }
    let mut body = Vec::new();
    let mut scanned = 0usize;
    let mut data: Vec<String> = Vec::new();
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let Some(end) = body[scanned..].iter().position(|&byte| byte == b'\n') else {
            if !refill_body(&mut reader, &mut body, chunked)? {
                continue;
            }
            if body.len() == scanned && !chunked {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "stream closed",
                ));
            }
            continue;
        };
        let text = String::from_utf8_lossy(&body[scanned..scanned + end])
            .trim_end_matches('\r')
            .to_owned();
        scanned += end + 1;
        if text.is_empty() {
            if !data.is_empty() {
                on_event(&data.join("\n"));
                data.clear();
            }
        } else if let Some(value) = text.strip_prefix("data:") {
            data.push(value.strip_prefix(' ').unwrap_or(value).to_owned());
        }
    }
}

/// One endpoint reader: connects, reads until the stream ends, reconnects until stopped.
fn spawn_stream_reader(
    hub: Arc<StreamHub>,
    endpoint: usize,
    origin: &str,
    path: &str,
    discriminator: String,
) {
    let Some((host, port)) = stream_origin(origin) else {
        return;
    };
    let path = path.to_owned();
    std::thread::Builder::new()
        .name("ace-stream".into())
        .spawn(move || loop {
            if hub.stop.load(Ordering::Relaxed) {
                return;
            }
            let request = format!(
                "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: text/event-stream\r\nCache-Control: no-cache\r\n\r\n"
            );
            let outcome = std::net::TcpStream::connect((host.as_str(), port))
                .map_err(std::io::Error::from)
                .and_then(|mut stream| {
                    stream.set_nodelay(true)?;
                    {
                        use std::io::Write;
                        stream.write_all(request.as_bytes())?;
                    }
                    hub.status.lock().map(|status| status[endpoint].connected.store(true, Ordering::Relaxed)).map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "stream status unavailable"))?;
                    let _ = stream.set_write_timeout(None);
                    read_event_stream(stream, &hub.stop, |data| {
                        let (Ok(event), Some(tag)) = (
                            serde_json::from_str::<serde_json::Value>(data),
                            serde_json::from_str::<serde_json::Value>(data).ok().and_then(|event| event.get(&discriminator)?.as_str().map(str::to_owned)),
                        ) else { return };
                        if let (Ok(mut queue), Ok(status)) = (hub.queue.lock(), hub.status.lock()) {
                            queue.push_back((endpoint, tag, event));
                            status[endpoint].events.fetch_add(1, Ordering::Relaxed);
                        }
                    })
                });
            if let Ok(status) = hub.status.lock() {
                status[endpoint].connected.store(false, Ordering::Relaxed);
                if let (Err(error), Ok(mut slot)) = (&outcome, status[endpoint].last_error.lock()) {
                    *slot = error.to_string();
                }
            }
            for _ in 0..10 {
                if hub.stop.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if let Ok(status) = hub.status.lock() {
                status[endpoint].reconnects.fetch_add(1, Ordering::Relaxed);
            }
        })
        .ok();
}

/// 一步的结果（测试/证据消费）。
#[derive(Clone, Debug, PartialEq)]
pub enum StepOutcome {
    Idle,
    Dispatched {
        instance: usize,
        msg: String,
        states: Vec<(String, String)>,
    },
    DispatchRefused(String),
    LaneError(String),
}

/// 事件脚本条目（e2e/CPU 驱动同一受控边界；tick 从 1 计）。
#[derive(Clone, Debug)]
pub enum ScriptStep {
    Click {
        instance: usize,
        target: usize,
    },
    ClickPage {
        instance: usize,
        target: usize,
    },
    /// PLAN-1134（T-04，AC-04）：按**消息名**点击当前帧里第一个该消息的可用动作。
    /// 目标编号会随帧变化（打开对话框、行数变化都会重排），脚本要驱动
    /// "选中行 → 结束进程 → 确认/取消"这类多帧流程时只能用消息名定位。
    ClickMessage {
        instance: usize,
        message: String,
    },
    /// As for clickmsg, but resolved on the current routed page's own frame.
    ClickPageMessage {
        instance: usize,
        message: String,
    },
    /// One final page click, released by the verification process after
    /// observing an external surface. The input cannot select a new action.
    AwaitPage {
        instance: usize,
        message: String,
        released: Arc<OnceLock<bool>>,
        queued: Option<(i32, usize)>,
    },
    /// Run an ordered script action when its current frame exposes the binding.
    AwaitAction {
        instance: usize,
        message: String,
        text: Option<String>,
    },

    /// PLAN-120（T-15）：受检编辑器内容变化（目标=编辑器 `oninput` 的受检
    /// 事件编号；不带文本载荷——处理器读注册表）。与 Iced 编辑器 `on_change`
    /// 发的是同一条消息。
    Edit {
        instance: usize,
        target: usize,
    },
    Navigate {
        path: String,
    },
    /// PLAN-118：canvas tap 脚本步（逻辑坐标 → 场景 hit_test → onhit 载荷）。
    Tap {
        instance: usize,
        target: usize,
        x: f32,
        y: f32,
    },
    /// PLAN-118：canvas 笔事件脚本步（start/move/end + 逻辑坐标）。
    Pen {
        instance: usize,
        target: usize,
        x: f32,
        y: f32,
        phase: crate::ui::ace_package_bridge::PenPhase,
    },
    /// PLAN-980 B-AV U01：文本输入事件（键入全文；目标=输入目标编号，
    /// 接 buttons 之后）。真实键入（窗口）与脚本注入同一边界。
    TypeText {
        instance: usize,
        target: usize,
        text: String,
    },
    TypePageText {
        instance: usize,
        target: usize,
        text: String,
    },
    /// PLAN-116 T-03：typed 宿主事件（入口实例的消息 + 一个数值载荷）。宿主元素
    /// 的上行事件（进度条拖动 → `SeekFraction(ratio)`）没有按钮，真实指针与脚本
    /// 注入同一边界。
    Send {
        instance: usize,
        message: String,
        value: SendValue,
    },
    Close,
    Reopen,
    /// 向最近关闭的 session 定向晚到事件（世代纪律反例靶）。
    LateClick,
    /// PLAN-131：按序号激活 widget tree 上的第 N 个控件（与键盘/指针同一条
    /// 派发路径：取该控件的 `Action` 应用到实例状态）。
    Control {
        instance: usize,
        index: usize,
    },
    /// PLAN-131 P5：向第 N 个输入控件键入全文（与真实键入同一条 `Action::Input` 路径）。
    TypeControl {
        instance: usize,
        index: usize,
        text: String,
    },
    /// PLAN-115：操作 `<video controls>` 的原生控件条（playpause / seek / mute）——
    /// 与真实点击同一条通道（`VideoHostBridge` → GPU 准备阶段应用到引擎）。
    /// 只在 `mpv-widget` 构建里存在（控件条依赖该 feature 的运行时通道）。
    #[cfg(feature = "mpv-widget")]
    Media {
        command: crate::ui::mpv::VideoHostCommand,
    },
}

/// A scripted event's payload (unit, numeric, or text).
#[derive(Clone, Debug)]
pub enum SendValue {
    /// PLAN-144: explicit zero-argument event (`tick:send:inst:Msg`).
    Unit,
    Int(i64),
    Float(f64),
    /// PLAN-120（T-15）：文本载荷（`TreeSelect(str)`/`TreeToggle(str)` 这类
    /// 树节点消息）——脚本里非数值的值位一律按文本理解。
    Text(String),
}

fn route_navigation(
    request: &ace_av::age_package::live_session::WidgetNavigationRequest,
) -> RouteNavigation {
    use ace_av::age_package::live_session::WidgetNavigationRequest;
    match request {
        WidgetNavigationRequest::Push(path) => RouteNavigation::Push(path.clone()),
        WidgetNavigationRequest::Back => RouteNavigation::Back,
    }
}

pub struct NodeDesktopBridge {
    path: String,
    node_name: String,
    /// None = 静态面（无 model/msg 的 Hello 类源：文本经静态观察面，无事件）。
    pub(super) engine: Option<BridgeEngine>,
    identities: Vec<String>,
    pub session: Option<i32>,
    owned_sessions: Vec<i32>,
    instances: usize,
    buttons: Vec<ButtonSpec>,
    /// PLAN-980 B-AV U01：输入目标（目标编号=buttons.len() 起）。
    inputs: Vec<InputSpec>,
    /// 输入事件的键入全文（FIFO，与 provider 事件队列 (instance, target)
    /// 一一配对——poll 取码、桥面取文）。
    pending_texts: VecDeque<(usize, usize, String)>,
    deferred_snapshot: bool,
    text_leaf_count: usize,
    last_texts: Vec<Vec<String>>,
    last_states: Vec<Vec<(String, AceStateValue)>>,
    /// PLAN-1155：受检 `__toast` 通道的每实例消费水位线（已入队的字节数）。
    /// 追加赋值使载荷只增；桥只把**新增尾巴**解析成通知记录入队，避免重复
    /// 投递（事件道没有 legacy 的宿主清空回写）。
    checked_toast_watermark: std::collections::BTreeMap<usize, usize>,
    /// PLAN-121 (UX-05): Per-instance byte watermark for `__desktop_cmd`
    /// uplinks (`notify\t...`, `log\t...`) drained via `Component::drain_desktop_commands`.
    desktop_cmd_watermark: std::collections::BTreeMap<usize, usize>,
    field_names: Vec<String>,
    /// 证据：dispatch 轨迹（instance, msg, 状态快照）与错误。
    pub dispatch_log: Vec<(usize, String, Vec<(String, String)>)>,
    /// PLAN-108：组件 Tick 合成的每实例毫秒累积（BridgeTick 20ms 拍）。
    tick_accum_ms: Vec<u32>,
    pub errors: Vec<String>,
    script: Vec<(usize, ScriptStep)>,
    awaited_script_actions: VecDeque<(usize, String, Option<String>)>,
    enqueued_awaited_events: usize,
    tick_no: usize,
    surface: Option<surface_client::SurfaceClient>,
    /// PLAN-110（Q8）：宿主流订阅（SSE）——读线程共享态与「变体 → 根消息」路由。
    streams: Option<Arc<StreamHub>>,
    stream_routes: Vec<StreamRoute>,
    /// PLAN-104：装载时的 view 树（条件可见性求值用；叶序与 texts 一致）。
    view_items: Vec<ace_core::source::age_component::ComponentViewItem>,
    widget_initial_bools: std::collections::BTreeMap<String, bool>,
    design: Option<design::BoundDesign>,
    public_assets: Option<Arc<std::path::PathBuf>>,
    /// PLAN-104：文本叶来自循环体模板展开（视图数据，非状态派生）——不参与
    /// 状态驱动的叶刷新。（PLAN-1106 T-05：源串与场景 op 历史随增量会话
    /// 接线退役——文本叶改由会话纯读 `AceStateEngine::read_texts`。）
    expanded_static: bool,
    literal_navigation_menu: bool,
    routes: Option<Box<DesktopRoutes>>,
    route_actions: std::collections::BTreeMap<usize, RouteAction>,
    route_button_spans: Vec<usize>,
    /// PLAN-131：`control` 步里走 AV 事件队列的次数（settle 要等这些事件被取走）。
    control_events: usize,
    package_route_handlers: Option<RouteHandlers>,
    shortcuts: std::collections::BTreeMap<String, String>,
    /// PLAN-120：`actions` 注册表（工具栏合成与 `enabled_if` 的来源）。
    actions: super::ace_actions::Registry,
    pending_shortcuts: VecDeque<String>,
    route_requests: VecDeque<RouteNavigation>,
    route_activation: Option<(usize, PackageQueuedAction)>,
    /// PLAN-113 T-03：真实 SQLite 宿主桥（V-03 冻结合同；opt-in，测试入口
    /// `--sqlite-db` 安装；默认 None 零行为变化）。
    sqlite_bridge: Option<crate::ui::ace_sqlite_bridge::SqliteHostBridge>,
    /// PLAN-1074: the package graph the bridge was built from (entry + units),
    /// kept so an explicit A2R adoption can build/verify the package module.
    package_units: Option<Vec<PackageModuleInput>>,
    package_entry: Option<String>,
    /// PLAN-1074: the A2R module overlaid on a package view — the package
    /// engine keeps the full view/text projection, the module answers state
    /// and handlers.
    #[cfg(windows)]
    a2r_overlay: Option<super::ace_a2r_guest::A2rGuestEngine>,
    /// PLAN-1190 (W2 027): checked `on_host` file protocol (`file:root` /
    /// `file:list` / `file:mutate` / `file:open`) for root-mode AC widgets.
    #[cfg(windows)]
    ac_file_bindings: Option<AcFileBindings>,
    /// PLAN-145: whether this bridge was loaded from a checked package view
    /// before `adopt_ac_guest_package` replaced `self.engine` with
    /// `BridgeEngine::Ac`. Lets routed shell checks recognize AC checked
    /// packages without altering `has_checked_package_view()`'s AV queue arm.
    #[cfg(windows)]
    checked_package_view_source: bool,
}

#[cfg(windows)]
struct AcFileBindings {
    sessions: Vec<auto_host_runtime::file_session::FileSession>,
    root_reply: Option<String>,
    directory: Option<super::ace_package_bridge::file_directory::FileDirectoryBinding>,
    mutation: Option<super::ace_package_bridge::file_mutation::FileMutationBinding>,
    open: Option<super::ace_package_bridge::file_open::FileOpenBinding>,
}

/// view 树投影：文本叶计数 + 按钮目标（label=StrLit、onclick=.Msg）+
/// 输入目标（value 绑定字段 + oninput 消息）。
/// PLAN-024: 可随纯 ABC 字节码束一同分发的精简 AGE 视图描述符（零 `.at` 源码）。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub enum BytecodeButtonArg {
    Int(i32),
    Bool(bool),
    Str(String),
    F32(f32),
    F64(f64),
    State(String),
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct BytecodeButtonSpec {
    pub label: String,
    pub msg: String,
    pub args: Option<Vec<BytecodeButtonArg>>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct BytecodeInputSpec {
    pub field: String,
    pub msg: String,
    pub numeric: bool,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct BytecodeViewDescriptor {
    pub node_name: String,
    pub text_leaf_count: usize,
    pub buttons: Vec<BytecodeButtonSpec>,
    pub inputs: Vec<BytecodeInputSpec>,
}

/// Producer 侧从组件源导出零源码纯描述 [`BytecodeViewDescriptor`]。
pub fn export_bytecode_view_descriptor(src: &str) -> Result<BytecodeViewDescriptor, String> {
    let standalone_source = super::ace_widget_packages::normalize_event_placeholders(src, false);
    let src = standalone_source.as_str();
    let candidates = match project_component_candidates(src) {
        Ok(c) => c,
        Err(ds) => {
            let style_only = ds.iter().all(|d| d.code == "source.age.style-call");
            if style_only {
                project_component_candidates(&blank_style_surface(src)).map_err(|ds| diags(&ds))?
            } else {
                return Err(diags(&ds));
            }
        }
    };
    let node = candidates
        .first()
        .ok_or_else(|| "no AGE node candidate in source".to_string())?;
    let mut shape = ViewShape::default();
    project_view_shape(&node.view.tree, &mut shape, false, &mut 0)?;
    let buttons = shape
        .buttons
        .into_iter()
        .map(|b| {
            let args = b
                .payload
                .map(|items| {
                    items
                        .into_iter()
                        .map(|item| match item {
                            ButtonPayload::State(name) => Ok(BytecodeButtonArg::State(name)),
                            ButtonPayload::Value(AceStateValue::Int(v)) => Ok(BytecodeButtonArg::Int(v)),
                            ButtonPayload::Value(AceStateValue::Bool(v)) => Ok(BytecodeButtonArg::Bool(v)),
                            ButtonPayload::Value(AceStateValue::Str(v)) => Ok(BytecodeButtonArg::Str(v)),
                            ButtonPayload::Value(AceStateValue::F32(v)) => Ok(BytecodeButtonArg::F32(v)),
                            ButtonPayload::Value(AceStateValue::F64(v)) => Ok(BytecodeButtonArg::F64(v)),
                            ButtonPayload::Value(other) => Err(format!(
                                "unsupported bytecode button arg variant `{other:?}`"
                            )),
                        })
                        .collect::<Result<Vec<_>, _>>()
                })
                .transpose()?;
            Ok(BytecodeButtonSpec {
                label: b.label,
                msg: b.msg,
                args,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let inputs = shape
        .inputs
        .into_iter()
        .map(|i| BytecodeInputSpec {
            field: i.field,
            msg: i.msg,
            numeric: i.numeric,
        })
        .collect();
    Ok(BytecodeViewDescriptor {
        node_name: node.name.name.clone(),
        text_leaf_count: shape.text_leaf_count,
        buttons,
        inputs,
    })
}

#[derive(Default)]
struct ViewShape {
    text_leaf_count: usize,
    buttons: Vec<ButtonSpec>,
    inputs: Vec<InputSpec>,
    button_spans: Vec<usize>,
}

/// PLAN-131 T-22：事件位上的内联 lambda（`oninput: () => {…}`，语句面完整）。
fn is_event_lambda(item: &ace_core::source::age_component::ComponentViewItem) -> bool {
    matches!(
        item,
        ace_core::source::age_component::ComponentViewItem::Entry(entry)
            if entry.is_event
                && matches!(
                    entry.value,
                    ace_core::source::age_component::ComponentEntryValue::Lambda { foreign: false, .. }
                )
    )
}

/// PLAN-131 T-22（复审 B1）：子树里的 lambda 总数（与 auto-lang `view_lambda_entries`
/// 的遍历同一口径：Entry lambda 计 1，元素/循环/条件两支都下探）。
fn count_event_lambdas(items: &[ace_core::source::age_component::ComponentViewItem]) -> usize {
    use ace_core::source::age_component::ComponentViewItem as V;
    items
        .iter()
        .map(|sub| match sub {
            V::Entry(_) => usize::from(is_event_lambda(sub)),
            V::Element(e) => count_event_lambdas(&e.items),
            V::For(f) => count_event_lambdas(&f.items),
            V::Cond(c) => count_event_lambdas(&c.then_items) + count_event_lambdas(&c.else_items),
            V::Text(_) => 0,
        })
        .sum()
}

fn project_view_shape(
    items: &[ace_core::source::age_component::ComponentViewItem],
    shape: &mut ViewShape,
    in_loop: bool,
    lambdas: &mut usize,
) -> Result<(), String> {
    use ace_core::source::age_component::ComponentViewItem;
    use ace_core::source::ast::ExprKind;
    for item in items {
        match item {
            ComponentViewItem::Text(_) => shape.text_leaf_count += 1,
            ComponentViewItem::Entry(_) => {}
            // PLAN-104：条件两支的叶都计入（与 AV flat 观察的平铺序一致）；
            // 可见性在 `mark_leaf_visibility` 按实例状态求值。
            ComponentViewItem::Cond(c) => {
                project_view_shape(&c.then_items, shape, in_loop, lambdas)?;
                project_view_shape(&c.else_items, shape, in_loop, lambdas)?;
            }
            ComponentViewItem::For(f) => {
                project_view_shape(&f.items, shape, true, lambdas)?;
            }
            ComponentViewItem::Element(el) => {
                // PLAN-131 T-22：本元素的直接 lambda 占一段连续序号（先于嵌套元素里的，
                // 与 auto-lang `view_lambda_entries` 的遍历序一致）。
                let lambda_base = *lambdas;
                let direct = el.items.iter().filter(|sub| is_event_lambda(sub)).count();
                *lambdas += direct;
                // auto-lang 会下探每种元素；宿主的 `text`/`input`/`button`/`checkbox`
                // 四个分支不下探，它们子树里其余的 lambda（总数减去直接子项）在这里
                // 一次计入。
                if matches!(el.tag.as_str(), "text" | "input" | "button" | "checkbox") {
                    *lambdas += count_event_lambdas(&el.items).saturating_sub(direct);
                }
                if el.tag == "text" {
                    shape.text_leaf_count += usize::from(el.label.is_some());
                } else if el.tag == "input" {
                    // PLAN-980 B-AV U01：`input (value: .field)
                    // { oninput: .Msg }`——值绑定（Entry key="value"，Expr
                    // = .field 字段引用）+ 事件绑定（key 前缀 on）。numeric
                    // 由字段初值定（load 阶段补）。
                    let mut field = None;
                    let mut msg = None;
                    for sub in &el.items {
                        if let ComponentViewItem::Entry(entry) = sub {
                            if let ace_core::source::age_component::ComponentEntryValue::Expr(
                                expr,
                            ) = &entry.value
                            {
                                if let ExprKind::Field { base, name } = &expr.kind {
                                    if matches!(&base.kind, ExprKind::Var(v) if v.name == "self") {
                                        if entry.is_event {
                                            msg = Some(name.name.clone());
                                        } else if entry.key == "value" {
                                            field = Some(name.name.clone());
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if let (Some(field), Some(msg)) = (field.clone(), msg) {
                        shape.inputs.push(InputSpec {
                            field,
                            msg,
                            numeric: false,
                        });
                    } else if let Some(field) = field {
                        // PLAN-131 T-22：`input (value: .field) { oninput: () => {…} }`——
                        // 入口 lambda 在事件车道上是隐藏 handler（auto-lang
                        // `view_lambda_message`，序号＝视图遍历序）；键入文本按绑定字段的
                        // 类型解析后作为载荷，隐藏 handler 先把它写进字段再跑 lambda 体。
                        let pos = el
                            .items
                            .iter()
                            .filter(|sub| is_event_lambda(sub))
                            .position(|sub| matches!(sub, ComponentViewItem::Entry(entry) if entry.key.eq_ignore_ascii_case("oninput")));
                        if let Some(pos) = pos {
                            let msg = ace_core::source::age_component::view_lambda_message(
                                lambda_base + pos,
                            );
                            shape.inputs.push(InputSpec {
                                field,
                                msg,
                                numeric: false,
                            });
                        }
                    }
                } else if el.tag == "button" {
                    // PLAN-131：`button (text: "…")` 的文字来自 `text:` 字面量。
                    let label = el
                        .label
                        .as_ref()
                        .and_then(|e| match &e.kind {
                            ExprKind::StrLit(s) => Some(s.clone()),
                            _ => None,
                        })
                        .or_else(|| first_text_literal(&el.items))
                        .unwrap_or_default();
                    let mut msg = None;
                    let mut payload = None;
                    for sub in &el.items {
                        if let ComponentViewItem::Entry(entry) = sub {
                            if entry.is_event && entry.key.eq_ignore_ascii_case("onclick") {
                                if let Some((name, args)) = entry.message_call() {
                                    // PLAN-113（026 真语料）：循环体内带载荷的
                                    // 按钮/复选框（表格删除行 `.DeleteRow(i)`）——
                                    // 载荷是逐行动态值，桥面平铺形状无法静态承载。
                                    // 跳过该目标（不整体拒绝装载）：渲染不受影响，
                                    // 仅该交互不可脚本化；行为证据经场景派发/A2Vue。
                                    if in_loop && !args.is_empty() {
                                        continue;
                                    }
                                    msg = Some(name.name.clone());
                                    payload =
                                        Some(
                                            args.iter()
                                                .map(ButtonPayload::from_arg)
                                                .collect::<Result<Vec<_>, _>>()?,
                                        );
                                    continue;
                                }
                                if let ace_core::source::age_component::ComponentEntryValue::Expr(
                                    expr,
                                ) = &entry.value
                                {
                                    if let ExprKind::Field { base, name } = &expr.kind {
                                        if matches!(&base.kind, ExprKind::Var(v) if v.name == "self")
                                        {
                                            msg = Some(name.name.clone());
                                            payload = None;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if msg.is_none() {
                        // PLAN-1074: an inline `onclick: () => {…}` is a
                        // hidden view-lambda handler (the 002 count buttons);
                        // its sequence is the view traversal order.
                        if let Some(pos) = el
                            .items
                            .iter()
                            .filter(|sub| is_event_lambda(sub))
                            .position(|sub| matches!(sub, ComponentViewItem::Entry(entry) if entry.key.eq_ignore_ascii_case("onclick")))
                        {
                            msg = Some(ace_core::source::age_component::view_lambda_message(lambda_base + pos));
                            payload = None;
                        }
                    }
                    if let Some(msg) = msg {
                        shape.buttons.push(ButtonSpec {
                            label,
                            msg,
                            payload,
                        });
                        shape.button_spans.push(el.span.start);
                    }
                } else if el.tag == "checkbox" {
                    // PLAN-105 W107：`checkbox { onclick: .Msg }` 与 button 同为
                    // 可点击事件目标（013 的 ToggleAll 全选框）——此前落入通用
                    // 递归，checkbox 事件在脚本面不可达。
                    let mut msg = None;
                    let mut payload = None;
                    for sub in &el.items {
                        if let ComponentViewItem::Entry(entry) = sub {
                            if entry.is_event && entry.key.eq_ignore_ascii_case("onclick") {
                                if let Some((name, args)) = entry.message_call() {
                                    // PLAN-113（026 真语料）：循环体内带载荷的
                                    // 按钮/复选框（表格删除行 `.DeleteRow(i)`）——
                                    // 载荷是逐行动态值，桥面平铺形状无法静态承载。
                                    // 跳过该目标（不整体拒绝装载）：渲染不受影响，
                                    // 仅该交互不可脚本化；行为证据经场景派发/A2Vue。
                                    if in_loop && !args.is_empty() {
                                        continue;
                                    }
                                    msg = Some(name.name.clone());
                                    payload =
                                        Some(
                                            args.iter()
                                                .map(ButtonPayload::from_arg)
                                                .collect::<Result<Vec<_>, _>>()?,
                                        );
                                    continue;
                                }
                                if let ace_core::source::age_component::ComponentEntryValue::Expr(
                                    expr,
                                ) = &entry.value
                                {
                                    if let ExprKind::Field { base, name } = &expr.kind {
                                        if matches!(&base.kind, ExprKind::Var(v) if v.name == "self")
                                        {
                                            msg = Some(name.name.clone());
                                            payload = None;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if msg.is_none() {
                        if let Some(pos) = el
                            .items
                            .iter()
                            .filter(|sub| is_event_lambda(sub))
                            .position(|sub| matches!(sub, ComponentViewItem::Entry(entry) if entry.key.eq_ignore_ascii_case("onclick")))
                        {
                            msg = Some(ace_core::source::age_component::view_lambda_message(lambda_base + pos));
                            payload = None;
                        }
                    }
                    if let Some(msg) = msg {
                        shape.buttons.push(ButtonSpec {
                            label: "checkbox".to_string(),
                            msg,
                            payload,
                        });
                        shape.button_spans.push(el.span.start);
                    }
                } else {
                    // PLAN-131：任意标签上的 authored `onclick`（`command-item`、
                    // `sidebar_menu_button`、`collapsible-trigger`…）同为可点击事件目标；
                    // 键名不分大小写（画廊页写 `onClick`）。
                    let mut msg = None;
                    let mut payload = None;
                    for sub in &el.items {
                        if let ComponentViewItem::Entry(entry) = sub {
                            if entry.is_event && entry.key.eq_ignore_ascii_case("onclick") {
                                if let Some((name, args)) = entry.message_call() {
                                    if in_loop && !args.is_empty() {
                                        continue;
                                    }
                                    msg = Some(name.name.clone());
                                    payload =
                                        Some(
                                            args.iter()
                                                .map(ButtonPayload::from_arg)
                                                .collect::<Result<Vec<_>, _>>()?,
                                        );
                                    continue;
                                }
                                if let ace_core::source::age_component::ComponentEntryValue::Expr(
                                    expr,
                                ) = &entry.value
                                {
                                    if let ExprKind::Field { base, name } = &expr.kind {
                                        if matches!(&base.kind, ExprKind::Var(v) if v.name == "self")
                                        {
                                            msg = Some(name.name.clone());
                                            payload = None;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if let Some(msg) = msg {
                        let label = el
                            .label
                            .as_ref()
                            .and_then(|e| match &e.kind {
                                ExprKind::StrLit(s) => Some(s.clone()),
                                _ => None,
                            })
                            .or_else(|| {
                                el.items.iter().find_map(|item| match item {
                                    ComponentViewItem::Entry(entry)
                                        if entry.key == "text" =>
                                    {
                                        match &entry.value {
                                            ace_core::source::age_component::ComponentEntryValue::Expr(
                                                expr,
                                            ) => match &expr.kind {
                                                ExprKind::StrLit(s) => Some(s.clone()),
                                                _ => None,
                                            },
                                            _ => None,
                                        }
                                    }
                                    _ => None,
                                })
                            })
                            .unwrap_or_else(|| el.tag.clone());
                        shape.buttons.push(ButtonSpec {
                            label,
                            msg,
                            payload,
                        });
                        shape.button_spans.push(el.span.start);
                    }
                    project_view_shape(&el.items, shape, in_loop, lambdas)?;
                }
            }
        }
    }
    Ok(())
}

/// PLAN-131：子树里第一个可显示的文字（`text: "…"` 字面量或裸文本叶），只看不消费。
fn first_text_literal(
    items: &[ace_core::source::age_component::ComponentViewItem],
) -> Option<String> {
    use ace_core::source::age_component::{ComponentEntryValue, ComponentViewItem};
    use ace_core::source::ast::ExprKind;
    for item in items {
        match item {
            ComponentViewItem::Text(leaf) => {
                if let ExprKind::StrLit(value) = &leaf.expr.kind {
                    return Some(value.clone());
                }
            }
            ComponentViewItem::Element(element) => {
                let own = element.items.iter().find_map(|sub| match sub {
                    ComponentViewItem::Entry(entry) if entry.key == "text" => match &entry.value {
                        ComponentEntryValue::Expr(expr) => match &expr.kind {
                            ExprKind::StrLit(value) => Some(value.clone()),
                            _ => None,
                        },
                        _ => None,
                    },
                    _ => None,
                });
                if own.is_some() {
                    return own;
                }
                if let Some(found) = first_text_literal(&element.items) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

/// PLAN-104：循环体**模板叶**展开（010 `for i, f in .faqs { span f.q … }`）。
///
/// 视图数据源=`ComponentViewDataField.literal`（仅视图数据、惰性原始文本，1071
/// 边界）；本 harness 按最小字面量语法（`[ { k: "v", … }, … ]`）解析并在展开
/// 时把 `f.<field>` / `i` 代入叶表达式。不支持的形状具名拒——不静默丢项。
fn expand_view_for_leaves(
    node: &ace_core::source::age_component::ComponentNode,
) -> Result<Vec<String>, String> {
    use ace_core::source::age_component::{ComponentViewFor, ComponentViewItem};
    use ace_core::source::ast::ExprKind;

    fn eval_item_expr(
        expr: &ace_core::source::ast::Expr,
        index_name: Option<&str>,
        value_name: &str,
        idx: usize,
        item: &[(String, String)],
    ) -> Result<String, String> {
        match &expr.kind {
            ExprKind::StrLit(s) => Ok(s.clone()),
            ExprKind::IntLit(i) => Ok(i.to_string()),
            ExprKind::Var(id) if Some(id.name.as_str()) == index_name => Ok(idx.to_string()),
            ExprKind::Field { base, name } => match &base.kind {
                ExprKind::Var(v) if v.name == value_name => item
                    .iter()
                    .find(|(k, _)| k == &name.name)
                    .map(|(_, v)| v.clone())
                    .ok_or_else(|| {
                        format!(
                            "ace.desktop.view-for-unsupported: item has no field `{}`",
                            name.name
                        )
                    }),
                _ => Err(
                    "ace.desktop.view-for-unsupported: only `<value>.<field>` item reads".into(),
                ),
            },
            _ => Err(format!(
                "ace.desktop.view-for-unsupported: expression shape {:?}",
                expr.kind
            )),
        }
    }

    fn collect_leaves(
        items: &[ComponentViewItem],
        index_name: Option<&str>,
        value_name: &str,
        idx: usize,
        item: &[(String, String)],
        out: &mut Vec<String>,
    ) -> Result<(), String> {
        for it in items {
            match it {
                ComponentViewItem::Text(leaf) => {
                    out.push(eval_item_expr(
                        &leaf.expr, index_name, value_name, idx, item,
                    )?);
                }
                ComponentViewItem::Element(el) => {
                    if let Some(label) = &el.label {
                        out.push(eval_item_expr(label, index_name, value_name, idx, item)?);
                    }
                    collect_leaves(&el.items, index_name, value_name, idx, item, out)?;
                }
                ComponentViewItem::Cond(c) => {
                    let hit = expr_truthy(&c.cond, index_name, value_name, idx, item)?;
                    let branch = if hit { &c.then_items } else { &c.else_items };
                    collect_leaves(branch, index_name, value_name, idx, item, out)?;
                }
                ComponentViewItem::For(_) => {
                    return Err(
                        "ace.desktop.view-for-unsupported: nested `for` is outside this slice"
                            .into(),
                    )
                }
                ComponentViewItem::Entry(_) => {}
            }
        }
        Ok(())
    }

    fn expr_truthy(
        expr: &ace_core::source::ast::Expr,
        index_name: Option<&str>,
        value_name: &str,
        idx: usize,
        item: &[(String, String)],
    ) -> Result<bool, String> {
        use ace_core::source::ast::{BinOp, ExprKind};
        match &expr.kind {
            ExprKind::Binary { op, lhs, rhs } => {
                let l = eval_item_expr(lhs, index_name, value_name, idx, item)?;
                let r = eval_item_expr(rhs, index_name, value_name, idx, item)?;
                let (li, ri) = (l.parse::<i64>().ok(), r.parse::<i64>().ok());
                match (op, li, ri) {
                    (BinOp::Lt, Some(a), Some(b)) => Ok(a < b),
                    (BinOp::Le, Some(a), Some(b)) => Ok(a <= b),
                    (BinOp::Gt, Some(a), Some(b)) => Ok(a > b),
                    (BinOp::Ge, Some(a), Some(b)) => Ok(a >= b),
                    (BinOp::Eq, _, _) => Ok(l == r),
                    (BinOp::Ne, _, _) => Ok(l != r),
                    _ => Err("ace.desktop.view-for-unsupported: condition shape".into()),
                }
            }
            ExprKind::Field { base, name } => match &base.kind {
                ExprKind::Var(v) if v.name == value_name => Ok(item
                    .iter()
                    .find(|(k, _)| k == &name.name)
                    .map(|(_, v)| !v.is_empty())
                    .unwrap_or(false)),
                _ => Err("ace.desktop.view-for-unsupported: condition field".into()),
            },
            ExprKind::BoolLit(b) => Ok(*b),
            _ => Err("ace.desktop.view-for-unsupported: condition expression".into()),
        }
    }

    fn find_for<'a>(items: &'a [ComponentViewItem]) -> Option<&'a ComponentViewFor> {
        for it in items {
            match it {
                ComponentViewItem::For(f) => return Some(f),
                ComponentViewItem::Element(el) => {
                    if let Some(f) = find_for(&el.items) {
                        return Some(f);
                    }
                }
                ComponentViewItem::Cond(c) => {
                    if let Some(f) = find_for(&c.then_items).or_else(|| find_for(&c.else_items)) {
                        return Some(f);
                    }
                }
                _ => {}
            }
        }
        None
    }

    let Some(f) = find_for(&node.view.tree) else {
        return Ok(Vec::new());
    };
    // 数据源：`<iter>` 必须是 `.field`（仅视图数据字段）。
    let data_name = match &f.iter.kind {
        ExprKind::Field { base, name } if matches!(&base.kind, ExprKind::Var(v) if v.name == "self") => {
            name.name.clone()
        }
        _ => {
            return Err(
                "ace.desktop.view-for-unsupported: iteration source must be `.viewDataField`"
                    .into(),
            )
        }
    };
    let Some(field) = node.view_data.iter().find(|d| d.name == data_name) else {
        return Err(format!(
            "ace.desktop.view-for-unsupported: no view-data field `{data_name}`"
        ));
    };
    let items = parse_view_data_literal(&field.literal)?;
    let mut out = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        collect_leaves(&f.items, f.index.as_deref(), &f.value, idx, item, &mut out)?;
    }
    Ok(out)
}

pub(super) fn discover_and_append_front_packages(
    app_at: &std::path::Path,
    units: &mut Vec<PackageModuleInput>,
    paths: &RouteModulePaths,
    cache_dir: Option<&std::path::Path>,
) -> Result<BTreeMap<String, std::path::PathBuf>, String> {
    let diag = std::env::var_os("AUTO_AV_CACHE_DIAG").is_some();
    let t_imp = std::time::Instant::now();
    let importers: Vec<(
        std::path::PathBuf,
        String,
        Vec<ace_core::source::age_component::ComponentNode>,
    )> = units
        .iter()
        .filter(|unit| {
            unit.package == "app" && super::ace_route::may_have_package_use_block(&unit.source)
        })
        .filter_map(|unit| {
            let relevant = super::ace_route::relevant_units_for(unit, units);
            let nodes = super::ace_route::route_candidates_skeleton(unit, &relevant).ok()?;
            let path = paths
                .get(&format!("app::{}", unit.id))
                .cloned()
                .unwrap_or_else(|| app_at.to_path_buf());
            Some((path, unit.source.clone(), nodes))
        })
        .collect();
    let importers_ms = t_imp.elapsed().as_millis();
    let t_pkg = std::time::Instant::now();
    let mut package_paths = BTreeMap::new();
    let mut pkg_dirs = BTreeMap::new();
    for (path, source, nodes) in &importers {
        let appended = super::ace_widget_packages::append_widget_packages_for_unit(
            path,
            source,
            nodes,
            units,
            &mut pkg_dirs,
        )?;
        package_paths.extend(appended);
    }
    let pkg_ms = t_pkg.elapsed().as_millis();
    let t_deps = std::time::Instant::now();
    let parent = app_at.parent().unwrap_or_else(|| std::path::Path::new("."));
    super::ace_widget_packages::append_project_dependencies_in(parent, units, &pkg_dirs, cache_dir)?;
    if diag {
        eprintln!(
            "[ace-phase-discover] importers_ms={importers_ms} pkg_ms={pkg_ms} deps_ms={}",
            t_deps.elapsed().as_millis()
        );
    }
    Ok(package_paths)
}

fn back_dir_at_files(app_at: &std::path::Path) -> Vec<std::path::PathBuf> {
    let root = super::ace_source_prep::project_root_of(app_at).join("src/back");
    if !root.is_dir() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|s| s.to_str()) == Some("at") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
#[test]
fn desktop_view_loop_keeps_item_order_and_optional_index() {
    let source = r#"widget ListPage {
    model {
        items = [
            { label: "first" },
            { label: "second" },
        ]
    }
    view {
        for item in .items {
            text item.label {}
        }
    }
}
"#;
    let indexed = source.replace("for item", "for index, item").replace(
        "text item.label {}",
        "if index == 0 { text \"index=0\" {} }\n            text item.label {}",
    );
    for (source, expected) in [
        (source, vec!["first", "second"]),
        (indexed.as_str(), vec!["index=0", "first", "second"]),
    ] {
        let bridge = NodeDesktopBridge::load(source, "list-page.at", 1).expect("load view");
        assert_eq!(bridge.last_texts[0], expected);
    }
}

/// PLAN-104：视图数据字面量的最小解析（`[ { k: "v", … }, … ]`）。
fn parse_view_data_literal(src: &str) -> Result<Vec<Vec<(String, String)>>, String> {
    let mut chars = src.chars().peekable();
    let mut out: Vec<Vec<(String, String)>> = Vec::new();
    let skip_ws = |c: &mut std::iter::Peekable<std::str::Chars<'_>>| {
        while c.peek().is_some_and(|ch| ch.is_whitespace()) {
            c.next();
        }
    };
    skip_ws(&mut chars);
    if chars.next() != Some('[') {
        return Err("ace.desktop.view-for-unsupported: view data is not a list literal".into());
    }
    loop {
        skip_ws(&mut chars);
        match chars.peek() {
            Some(']') => {
                chars.next();
                break;
            }
            Some(',') => {
                chars.next();
                continue;
            }
            Some('{') => {
                chars.next();
            }
            _ => return Err("ace.desktop.view-for-unsupported: view data item shape".into()),
        }
        let mut item: Vec<(String, String)> = Vec::new();
        loop {
            skip_ws(&mut chars);
            match chars.peek() {
                Some('}') => {
                    chars.next();
                    break;
                }
                Some(',') => {
                    chars.next();
                    continue;
                }
                _ => {}
            }
            // key
            let mut key = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_alphanumeric() || ch == '_' {
                    key.push(ch);
                    chars.next();
                } else {
                    break;
                }
            }
            if key.is_empty() {
                return Err("ace.desktop.view-for-unsupported: item key".into());
            }
            skip_ws(&mut chars);
            if chars.next() != Some(':') {
                return Err("ace.desktop.view-for-unsupported: item key separator".into());
            }
            skip_ws(&mut chars);
            if chars.next() != Some('"') {
                return Err("ace.desktop.view-for-unsupported: item value must be a string".into());
            }
            let mut value = String::new();
            let mut escaped = false;
            for ch in chars.by_ref() {
                if escaped {
                    value.push(ch);
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    break;
                } else {
                    value.push(ch);
                }
            }
            item.push((key, value));
        }
        out.push(item);
    }
    Ok(out)
}

/// PLAN-104：**harness 不消费 style 面**——`style …` 声明行与 `style:` 条目行
/// （含跨行 `if … { … } else { … }` 继续行）按原**字节**长度空白化，span 不漂移；
/// 样式由 A2Vue（1072 生产链）覆盖。
///
/// 行宽保持包含行尾 `\r`（CRLF 源：`\r` 也替换成空格，字节数不变）；花括号
/// 计数忽略字符串字面量内的括号（Tailwind 任意值可能含 `{}`）。
pub(crate) fn blank_style_surface(src: &str) -> String {
    /// 行内花括号净差（跳过字符串）。
    fn depth_delta(s: &str) -> i32 {
        let mut d = 0i32;
        let mut in_str = false;
        let mut esc = false;
        for ch in s.chars() {
            if in_str {
                if esc {
                    esc = false;
                } else if ch == '\\' {
                    esc = true;
                } else if ch == '"' {
                    in_str = false;
                }
            } else if ch == '"' {
                in_str = true;
            } else if ch == '{' {
                d += 1;
            } else if ch == '}' {
                d -= 1;
            }
        }
        d
    }

    /// 在一行里找 `style:` 条目（字符串外）并给出**值区间**的起止与净开括号数。
    /// 值在 `,`/`}`（同层）/行尾结束；多行条件样式返回净开括号数供续行空白化。
    fn style_entry_span(body: &str) -> Option<(usize, usize, i32)> {
        let mut in_str = false;
        let mut esc = false;
        for (i, ch) in body.char_indices() {
            if in_str {
                if esc {
                    esc = false;
                } else if ch == '\\' {
                    esc = true;
                } else if ch == '"' {
                    in_str = false;
                }
                continue;
            }
            if ch == '"' {
                in_str = true;
                continue;
            }
            if body[i..].starts_with("style:") {
                // 值区间：从 `style:` 后到同层 `,`/`}` 或行尾。
                let start = i;
                // 同层 `,` 先截断（同一条目行上的后续 entry 不受影响）；
                // 否则取本行**最后一个** `}` 之前（元素自身的收尾大括号保留；
                // 值内的条件分支大括号随之消失——整段样式语法块消失）。
                let mut j = i + "style:".len();
                let mut d = 0i32;
                let mut in_s = false;
                let mut es = false;
                let mut comma_at: Option<usize> = None;
                let mut first_close: Option<usize> = None;
                let mut last_close: Option<usize> = None;
                while j < body.len() {
                    let c = body.as_bytes()[j] as char;
                    if in_s {
                        if es {
                            es = false;
                        } else if c == '\\' {
                            es = true;
                        } else if c == '"' {
                            in_s = false;
                        }
                    } else if c == '"' {
                        in_s = true;
                    } else if c == '{' {
                        d += 1;
                    } else if c == '}' {
                        if d == 0 {
                            if first_close.is_none() {
                                first_close = Some(j);
                            }
                            last_close = Some(j);
                        } else {
                            d -= 1;
                        }
                    } else if c == ',' && d == 0 {
                        comma_at = Some(j);
                        break;
                    }
                    j += 1;
                }
                let (end, opens) = if let Some(c) = comma_at {
                    (c, 0)
                } else if d > 0 && last_close.is_none() {
                    // 值在本行未收口（多行条件样式）——本行尾整段空白化，
                    // 续行按深度整行空白化。
                    (body.len(), d)
                } else if body[start..].contains(" else ") {
                    // 单行条件样式 `if … { … } else { … }`：值到本行最后一个 `}`
                    // 之前（保留外层元素的收尾括号）。
                    (last_close.unwrap_or(body.len()), 0)
                } else {
                    // 普通条目：到第一个同层 `}` 之前（嵌套单行元素只带走自己的
                    // 收尾括号，不越界吃外层）。
                    (first_close.unwrap_or(body.len()), 0)
                };
                return Some((start, end, opens));
            }
            // (char_indices 自增——无手工 i += 1)
        }
        None
    }

    let mut out = String::with_capacity(src.len());
    // Some(depth>0) = 跨行样式值未收口（继续整行空白化）。
    let mut depth: Option<i32> = None;
    for seg in src.split_inclusive('\n') {
        let (body, nl) = match seg.strip_suffix('\n') {
            Some(b) => (b, "\n"),
            None => (seg, ""),
        };
        if let Some(d) = depth {
            let nd = d + depth_delta(body);
            // 多行样式值的续行整行空白化（含花括号——整个语法块消失，
            // 不留匿名块）。
            out.push_str(&" ".repeat(body.len()));
            out.push_str(nl);
            depth = if nd > 0 { Some(nd) } else { None };
            continue;
        }
        // 独立 style 声明（`style name = …`）整行空白化。
        let trim = body.trim_start();
        if trim.starts_with("style ") {
            out.push_str(&" ".repeat(body.len()));
            out.push_str(nl);
            continue;
        }
        // 行内 entry 形（`text "x" { style: ref }`）——只空白化值区间。
        if let Some((start, end, opens)) = style_entry_span(body) {
            let mut s = String::with_capacity(body.len());
            if opens > 0 {
                // 多行条件样式：本行尾部整段空白化（含 `{`），续行整行空白化。
                s.push_str(&body[..start]);
                s.push_str(&" ".repeat(body.len() - start));
                out.push_str(&s);
                out.push_str(nl);
                depth = Some(opens);
                continue;
            }
            s.push_str(&body[..start]);
            s.push_str(&" ".repeat(end - start));
            s.push_str(&body[end..]);
            out.push_str(&s);
            out.push_str(nl);
            continue;
        }
        out.push_str(seg);
    }
    out
}
/// PLAN-104：**元素 label 展示**（`h2 .dashboard_title` / `span "✓"` 族）——
/// 这些不是 `text` 叶（不进 AV 叶表），但 harness 显示面需要；按实例状态求值
/// 成展示行（仅显示，不参与 FFI 叶编号）。
fn collect_element_labels(
    items: &[ace_core::source::age_component::ComponentViewItem],
    states: &[(String, AceStateValue)],
    out: &mut Vec<String>,
) {
    use ace_core::source::age_component::ComponentViewItem;
    use ace_core::source::ast::ExprKind;
    for item in items {
        match item {
            ComponentViewItem::Element(el) => {
                if let Some(label) = &el.label {
                    let shown = match &label.kind {
                        ExprKind::StrLit(s) => Some(s.clone()),
                        ExprKind::IntLit(i) => Some(i.to_string()),
                        ExprKind::Field { base, name } if matches!(&base.kind, ExprKind::Var(v) if v.name == "self") => {
                            states
                                .iter()
                                .find(|(n, _)| n == &name.name)
                                .map(|(_, v)| state_display(v))
                        }
                        _ => None,
                    };
                    if let Some(s) = shown {
                        out.push(format!("{}: {s}", el.tag));
                    }
                }
                collect_element_labels(&el.items, states, out);
            }
            ComponentViewItem::Cond(c) => {
                collect_element_labels(&c.then_items, states, out);
                collect_element_labels(&c.else_items, states, out);
            }
            // 循环体已在模板叶展开（含 label）。
            ComponentViewItem::For(_)
            | ComponentViewItem::Text(_)
            | ComponentViewItem::Entry(_) => {}
        }
    }
}

/// PLAN-104：条件表达式求值（`.field` / `.field ==/!= 字面量` / `!expr`）。
/// 桌面 harness 的语料形；其他形状具名拒（渲染刀后续）。
fn eval_view_cond(
    expr: &ace_core::source::ast::Expr,
    states: &[(String, AceStateValue)],
) -> Result<bool, String> {
    use ace_core::source::ast::{BinOp, ExprKind, UnaryOp};
    match &expr.kind {
        ExprKind::BoolLit(value) => Ok(*value),
        ExprKind::Field { base, name } => {
            if matches!(&base.kind, ExprKind::Var(v) if v.name == "self") {
                match states.iter().find(|(n, _)| n == &name.name).map(|(_, v)| v) {
                    Some(AceStateValue::Bool(b)) => Ok(*b),
                    Some(AceStateValue::Int(v)) => Ok(*v != 0),
                    other => Err(format!(
                        "ace.desktop.view-cond-unsupported-expr: condition field `{}` is not a live bool/int state ({other:?})",
                        name.name
                    )),
                }
            } else {
                Err("ace.desktop.view-cond-unsupported-expr: nested field condition".into())
            }
        }
        ExprKind::Unary {
            op: UnaryOp::Not,
            operand,
        } => Ok(!eval_view_cond(operand, states)?),
        ExprKind::Binary {
            op: BinOp::And,
            lhs,
            rhs,
        } => Ok(eval_view_cond(lhs, states)? && eval_view_cond(rhs, states)?),
        ExprKind::Binary {
            op: BinOp::Or,
            lhs,
            rhs,
        } => Ok(eval_view_cond(lhs, states)? || eval_view_cond(rhs, states)?),
        ExprKind::Binary { op, lhs, rhs } => {
            let l = cond_atom(lhs, states)?;
            let r = cond_atom(rhs, states)?;
            match (op, l, r) {
                (BinOp::Eq, Some(l), Some(r)) => Ok(cond_atom_eq(&l, &r)),
                (BinOp::Ne, Some(l), Some(r)) => Ok(!cond_atom_eq(&l, &r)),
                _ => {
                    Err("ace.desktop.view-cond-unsupported-expr: only `field ==/!= literal`".into())
                }
            }
        }
        _ => Err("ace.desktop.view-cond-unsupported-expr: expression shape".into()),
    }
}

fn unsupported_widget_condition(
    items: &[ace_core::source::age_component::ComponentViewItem],
    inside_svg: bool,
) -> Option<ace_core::atom_text::Span> {
    use ace_core::source::age_component::ComponentViewItem;
    items.iter().find_map(|item| match item {
        ComponentViewItem::Cond(condition) if !inside_svg => Some(condition.span),
        ComponentViewItem::Cond(condition) => {
            unsupported_widget_condition(&condition.then_items, true)
                .or_else(|| unsupported_widget_condition(&condition.else_items, true))
        }
        ComponentViewItem::Element(element) => {
            unsupported_widget_condition(&element.items, inside_svg || element.tag == "svg")
        }
        ComponentViewItem::For(each) => unsupported_widget_condition(&each.items, inside_svg),
        _ => None,
    })
}

fn view_needs_package_lane(items: &[ace_core::source::age_component::ComponentViewItem]) -> bool {
    use ace_core::source::age_component::{ComponentEntryValue, ComponentViewItem};
    items.iter().any(|item| match item {
        ComponentViewItem::For(_) => true,
        ComponentViewItem::Cond(condition) => {
            view_needs_package_lane(&condition.then_items)
                || view_needs_package_lane(&condition.else_items)
        }
        ComponentViewItem::Element(element) => {
            matches!(element.tag.as_str(), "input" | "textarea")
                || element.items.iter().any(|child| {
                    matches!(
                        child,
                        ComponentViewItem::Entry(entry)
                            if matches!(entry.value, ComponentEntryValue::If { .. })
                    )
                })
                || view_needs_package_lane(&element.items)
        }
        _ => false,
    })
}

fn cond_atom(
    expr: &ace_core::source::ast::Expr,
    states: &[(String, AceStateValue)],
) -> Result<Option<AceStateValue>, String> {
    use ace_core::source::ast::ExprKind;
    match &expr.kind {
        ExprKind::Field { base, name } => {
            if matches!(&base.kind, ExprKind::Var(v) if v.name == "self") {
                Ok(states
                    .iter()
                    .find(|(n, _)| n == &name.name)
                    .map(|(_, v)| v.clone()))
            } else {
                Ok(None)
            }
        }
        ExprKind::StrLit(s) => Ok(Some(AceStateValue::Str(s.clone()))),
        ExprKind::IntLit(i) => Ok(Some(AceStateValue::Int(*i as i32))),
        ExprKind::BoolLit(b) => Ok(Some(AceStateValue::Bool(*b))),
        _ => Ok(None),
    }
}

fn cond_atom_eq(l: &AceStateValue, r: &AceStateValue) -> bool {
    match (l, r) {
        (AceStateValue::Str(a), AceStateValue::Str(b)) => a == b,
        (AceStateValue::Int(a), AceStateValue::Int(b)) => a == b,
        (AceStateValue::Bool(a), AceStateValue::Bool(b)) => a == b,
        _ => false,
    }
}

/// PLAN-104：按 view 树声明序遍历文本叶，标记可见性（叶序与
/// `project_view_shape` 完全一致）。
fn mark_leaf_visibility(
    items: &[ace_core::source::age_component::ComponentViewItem],
    states: &[(String, AceStateValue)],
    active: bool,
    out: &mut Vec<bool>,
) -> Result<(), String> {
    use ace_core::source::age_component::ComponentViewItem;
    for item in items {
        match item {
            ComponentViewItem::Text(_) => out.push(active),
            ComponentViewItem::Entry(_) => {}
            ComponentViewItem::Cond(c) => {
                let hit = active && eval_view_cond(&c.cond, states)?;
                mark_leaf_visibility(&c.then_items, states, active && hit, out)?;
                mark_leaf_visibility(&c.else_items, states, active && !hit, out)?;
            }
            ComponentViewItem::For(f) => {
                mark_leaf_visibility(&f.items, states, active, out)?;
            }
            ComponentViewItem::Element(el) => {
                if el.tag == "text" {
                    if el.label.is_some() {
                        out.push(active);
                    }
                } else if el.tag == "input" || el.tag == "button" {
                    // input/button 自身 label 不计文本叶（与 shape 一致）。
                } else {
                    mark_leaf_visibility(&el.items, states, active, out)?;
                }
            }
        }
    }
    Ok(())
}

/// AV 外调执行器：`use.rs ui980_native` 前门 + run_ace（同步、调用者线程）。
fn av_call(body: &str) -> Result<i32, String> {
    let src = format!("use.rs ui980_native\nfn main() int {{ return {body} }}");
    let mut request = auto_host_runtime::AceRequest::simple(&src);
    request.provider = Some(UI980_PROVIDER_NAME);
    let report = auto_host_runtime::run_ace(auto_host_runtime::AceEngineChoice::AceAV, &request);
    match &report.outcome {
        auto_host_runtime::AceOutcome::Success {
            value: auto_host_runtime::AceValue::I32(n),
            ..
        } => Ok(*n),
        other => Err(format!("ui980 av call `{body}` failed: {other:?}")),
    }
}

/// Auto 源字符串字面量转义（复用 HELLO 冻结口径）。
fn escape(s: &str) -> String {
    crate::ui::ace_hello::escape_auto_string_for_source(s)
}

fn diags(ds: &[ace_core::atom_text::Diagnostic]) -> String {
    ds.iter()
        .map(|d| format!("{}: {} @{:?}", d.code, d.message, d.span))
        .collect::<Vec<_>>()
        .join("; ")
}

fn on_widget_stack<T: Send>(
    label: &str,
    task: impl FnOnce() -> Result<T, String> + Send,
) -> Result<T, String> {
    // Package compilation can require more stack than the window thread
    // reserves. Keep the window on its owning thread.
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name(format!("ace-widget-{label}"))
            .stack_size(16 * 1024 * 1024)
            .spawn_scoped(scope, task)
            .map_err(|error| format!("start widget {label}: {error}"))?
            .join()
            .map_err(|_| format!("widget {label} thread panicked"))?
    })
}

/// PLAN-1166 T-05: a source with `use` imports (or route members) is loaded
/// through the package lane, whose bridge adopts the AC engine with the units
/// the host resolved.
fn source_uses_packages(src: &str) -> bool {
    // The same placeholder normalization `load_source` applies: the raw UI
    // source's backtick/event spellings are not the ACE projection input.
    let normalized = super::ace_widget_packages::normalize_package_module_placeholders(src);
    let Ok(candidates) = package_candidates(&normalized) else {
        return false;
    };
    candidates
        .iter()
        .any(|node| !node.package_imports.is_empty())
        || candidates.first().is_some_and(|node| {
            node.members
                .iter()
                .any(|row| row.role == "route" || row.role == "timer")
        })
}

/// PLAN-1134（T-02）：引擎借用仍在时也可调用的在途标记写入（owner 回收用）。
fn set_package_worker_pending(session: Option<i32>, instance: usize, pending: bool) {
    if let Some(session) = session {
        if let Some(front) = host().write().unwrap().get(session) {
            front.package_workers_pending[instance] = pending;
        }
    }
}

fn require_guest_platform() -> Result<(), String> {
    #[cfg(not(windows))]
    if let Ok(engine) = std::env::var("AUTO_UI_ENGINE") {
        if matches!(engine.as_str(), "ac" | "a2r") {
            return Err(format!("ace.desktop: {engine} guest requires Windows"));
        }
    }
    Ok(())
}

// The fast cache restores rewritten code before it reads any source units.
// Include a full HTTP call so each proxy origin contributes to the cache key.
const APP_FAST_REWRITE_PROBE: &str = "Http.get_json(\"/api/__ace_cache_probe__\")\n\
    Http.get_json(\"auto:back:/api/__ace_cache_probe__\")";

impl NodeDesktopBridge {
    /// 装载：投影 view 形状（文本叶/按钮目标）+ 文本叶 AV 真值（静态观察面）
    /// + states-only 引擎挂载（keyed 实例、世代纪律；无 model/msg 的 Hello 类
    /// 源为静态面——事件面缺席具名可辨）。
    pub fn load(src: &str, path: &str, instances: usize) -> Result<Self, String> {
        require_guest_platform()?;
        let mut bridge = on_widget_stack("compile", || Self::load_source(src, path, instances))?;
        // A source with `use`/route members was already loaded through the
        // package lane, which adopts the AC engine there (T-05).
        #[cfg(windows)]
        if super::ace_ac_guest::engine_selected() && !source_uses_packages(src) {
            bridge.adopt_ac_guest(
                src,
                instances,
                None,
                super::ace_ac_guest::SourceBinding::Require,
            )?;
        }
        #[cfg(windows)]
        if super::ace_a2r_guest::engine_selected() && !source_uses_packages(src) {
            bridge.adopt_a2r_guest(src, instances, None)?;
        }
        bridge.set_source_assets(std::path::Path::new(path));
        Ok(bridge)
    }

    /// PLAN-1097 T-02: load with the AC guest arm whatever the environment
    /// says. `module_dir` names the directory holding the source pair
    /// (`None`: `AUTO_UI_ACMOD_DIR`, else build).
    #[cfg(windows)]
    pub fn load_ac(
        src: &str,
        path: &str,
        instances: usize,
        module_dir: Option<&std::path::Path>,
    ) -> Result<Self, String> {
        let mut bridge = on_widget_stack("compile", || Self::load_source(src, path, instances))?;
        bridge.adopt_ac_guest(
            src,
            instances,
            module_dir,
            super::ace_ac_guest::SourceBinding::Require,
        )?;
        bridge.set_source_assets(std::path::Path::new(path));
        Ok(bridge)
    }

    /// Test-only: `load_ac` without binding the module to `src`. Exists so a
    /// case can pair a module built from a different source with the view of
    /// this one and show that every state comes from the module. Product
    /// code must call `load_ac`.
    #[cfg(windows)]
    pub fn load_ac_unbound_module(
        src: &str,
        path: &str,
        instances: usize,
        module_dir: Option<&std::path::Path>,
    ) -> Result<Self, String> {
        let mut bridge = on_widget_stack("compile", || Self::load_source(src, path, instances))?;
        bridge.adopt_ac_guest(
            src,
            instances,
            module_dir,
            super::ace_ac_guest::SourceBinding::Any,
        )?;
        bridge.set_source_assets(std::path::Path::new(path));
        Ok(bridge)
    }

    /// PLAN-1074 T-02 (W3): load with the A2R guest arm whatever the
    /// environment says. `module_dir` names the directory holding the source
    /// pair (`None`: `AUTO_UI_A2RMOD_DIR`, else build).
    #[cfg(windows)]
    pub fn load_a2r(
        src: &str,
        path: &str,
        instances: usize,
        module_dir: Option<&std::path::Path>,
    ) -> Result<Self, String> {
        let mut bridge = on_widget_stack("compile", || Self::load_source(src, path, instances))?;
        bridge.adopt_a2r_guest(src, instances, module_dir)?;
        bridge.set_source_assets(std::path::Path::new(path));
        Ok(bridge)
    }

    /// Test-only: `load_a2r` without binding the module to `src`.
    #[cfg(windows)]
    pub fn load_a2r_unbound_module(
        src: &str,
        path: &str,
        instances: usize,
        module_dir: Option<&std::path::Path>,
    ) -> Result<Self, String> {
        let mut bridge = on_widget_stack("compile", || Self::load_source(src, path, instances))?;
        bridge.adopt_a2r_guest_unbound(src, instances, module_dir)?;
        bridge.set_source_assets(std::path::Path::new(path));
        Ok(bridge)
    }

    /// PLAN-1074 T-02 (W3): hand the bridge to the A2R guest arm. The
    /// loader still projects the view through the AV front door (parsing,
    /// not business); from here on state and texts come from the module.
    #[cfg(windows)]
    fn adopt_a2r_guest(
        &mut self,
        src: &str,
        instances: usize,
        module_dir: Option<&std::path::Path>,
    ) -> Result<(), String> {
        self.adopt_a2r_guest_with(
            src,
            instances,
            module_dir,
            super::ace_a2r_guest::SourceBinding::Require,
        )
    }

    #[cfg(windows)]
    fn adopt_a2r_guest_unbound(
        &mut self,
        src: &str,
        instances: usize,
        module_dir: Option<&std::path::Path>,
    ) -> Result<(), String> {
        self.adopt_a2r_guest_with(
            src,
            instances,
            module_dir,
            super::ace_a2r_guest::SourceBinding::Any,
        )
    }

    #[cfg(windows)]
    fn adopt_a2r_guest_with(
        &mut self,
        src: &str,
        instances: usize,
        module_dir: Option<&std::path::Path>,
        binding: super::ace_a2r_guest::SourceBinding,
    ) -> Result<(), String> {
        let engine = super::ace_a2r_guest::A2rGuestEngine::load(
            src, &self.path, instances, module_dir, binding,
        )?;
        self.adopt_a2r_engine(engine, instances, None)
    }

    /// Adopt a package entry (the original 002 shape): the module is built
    /// from the entry unit plus its `use`d units.
    #[cfg(windows)]
    fn adopt_a2r_guest_package(
        &mut self,
        units: &[PackageModuleInput],
        entry: &str,
        instances: usize,
    ) -> Result<(), String> {
        // The package engine already projects the page's full view (texts,
        // list view data); keep that snapshot when the A2R module replaces
        // it, so only the module's own scalar cells/leaves override it.
        let host = match self.engine.as_ref() {
            Some(BridgeEngine::Package(package)) => {
                let ids: Vec<String> = (0..instances).map(|i| format!("i{i}")).collect();
                Some((
                    ids.iter()
                        .map(|id| package.read_all(id).unwrap_or_default())
                        .collect::<Vec<_>>(),
                    ids.iter()
                        .map(|id| package.texts(id).unwrap_or_default())
                        .collect::<Vec<_>>(),
                ))
            }
            _ => None,
        };
        let engine = super::ace_a2r_guest::A2rGuestEngine::load_package(
            units,
            entry,
            instances,
            None,
            super::ace_a2r_guest::SourceBinding::Require,
        )?;
        self.adopt_a2r_engine(engine, instances, host)
    }

    #[cfg(windows)]
    fn adopt_a2r_engine(
        &mut self,
        engine: super::ace_a2r_guest::A2rGuestEngine,
        instances: usize,
        host: Option<(
            Vec<Vec<(String, super::ace_state_bridge::AceStateValue)>>,
            Vec<Vec<String>>,
        )>,
    ) -> Result<(), String> {
        if let Some((states, texts)) = host {
            for (index, row) in states.into_iter().enumerate() {
                if index < self.last_states.len() || self.last_states.len() < instances {
                    while self.last_states.len() <= index {
                        self.last_states.push(Vec::new());
                    }
                    self.last_states[index] = row;
                }
            }
            for (index, row) in texts.into_iter().enumerate() {
                while self.last_texts.len() <= index {
                    self.last_texts.push(Vec::new());
                }
                self.last_texts[index] = row;
            }
        }
        if self.identities.is_empty() {
            self.identities = (0..instances).map(|i| format!("i{i}")).collect();
            self.last_states = vec![Vec::new(); instances];
            self.last_texts = vec![Vec::new(); instances];
        }
        if self.last_states.len() < self.identities.len() {
            self.last_states.resize(self.identities.len(), Vec::new());
        }
        if self.last_texts.len() < self.identities.len() {
            self.last_texts.resize(self.identities.len(), Vec::new());
        }
        for (index, identity) in self.identities.iter().enumerate() {
            let states = engine.read_all(identity).ok_or_else(|| {
                format!("a2r.module: state of `{identity}` could not be read back")
            })?;
            // View-data fields the module does not serve (list/record values)
            // keep the loader's projected value; the module's scalar cells
            // override their own fields.
            let mut merged = self.last_states[index].clone();
            for (name, value) in states {
                if let Some(slot) = merged.iter_mut().find(|(n, _)| *n == name) {
                    *slot = (name, value);
                } else {
                    merged.push((name, value));
                }
            }
            self.last_states[index] = merged;
            if self.text_leaf_count > 0 {
                let texts = engine.read_texts(identity).ok_or_else(|| {
                    format!("a2r.module: texts of `{identity}` could not be read back")
                })?;
                if texts.len() == self.text_leaf_count {
                    self.last_texts[index] = texts;
                } else if self.last_texts[index].is_empty() {
                    return Err(format!(
                        "a2r.module: the module has {} text leaf/thunks, the view projects {}",
                        texts.len(),
                        self.text_leaf_count
                    ));
                }
                // View-data / loop-expanded leaves keep the loader's texts;
                // the module's own leaves override when they match the view.
            }
        }
        self.engine = Some(BridgeEngine::A2r(engine));
        Ok(())
    }

    /// PLAN-1097 T-02: hand the bridge to the AC guest arm.
    ///
    /// The loader above still projects the view (leaves, buttons, inputs)
    /// through the AV front door — that is parsing, not business. From here
    /// on no state or text comes from the AV engine: the module is loaded,
    /// its `init` runs on every instance, and the initial state and texts
    /// are read back from machine code. A module the loader refuses, or one
    /// whose text leaves do not match the projected view, is a named load
    /// failure — never a silent fallback to the AV arm.
    #[cfg(windows)]
    fn adopt_ac_guest(
        &mut self,
        src: &str,
        instances: usize,
        module_dir: Option<&std::path::Path>,
        binding: super::ace_ac_guest::SourceBinding,
    ) -> Result<(), String> {
        if self.expanded_static {
            // The loader expanded loop-body leaves through the AV scenario
            // and `refresh_texts` never revisits them: served as they are,
            // they would be AV values wearing a machine label.
            return Err(
                "ace.desktop.ac-module: acmod.call.rejected: the view's text leaves are expanded from loop bodies; this arm cannot refresh them"
                    .to_string(),
            );
        }
        let engine = super::ace_ac_guest::AcGuestEngine::load(
            src,
            &self.path.clone(),
            instances,
            module_dir,
            binding,
        )?;
        self.adopt_engine(engine, instances)
    }

    /// PLAN-1166 T-05: adopt a **package** entry — the units the host already
    /// resolved (the entry plus its `use` modules) build the AC module.
    #[cfg(windows)]
    fn adopt_ac_guest_package(
        &mut self,
        units: &[ace_core::source::packages::PackageModuleInput],
        entry: &str,
        instances: usize,
    ) -> Result<(), String> {
        if self.expanded_static {
            return Err(
                "ace.desktop.ac-module: acmod.call.rejected: the view's text leaves are expanded from loop bodies; this arm cannot refresh them"
                    .to_string(),
            );
        }
        let engine = super::ace_ac_guest::AcGuestEngine::load_package(
            units,
            entry,
            instances,
            None,
            super::ace_ac_guest::SourceBinding::Require,
        )?;
        self.adopt_engine(engine, instances)
    }

    /// The shared engine adoption: identities, init, and the initial state and
    /// text read-back every AC arm must pass before the bridge serves.
    #[cfg(windows)]
    fn adopt_engine(
        &mut self,
        mut engine: super::ace_ac_guest::AcGuestEngine,
        instances: usize,
    ) -> Result<(), String> {
        // A stateless component (no `model`) gets no identities from the AV
        // loader — it renders as a static face there — but AC machine code
        // still evaluates its text leaves, one instance each.
        if self.identities.is_empty() {
            self.identities = (0..instances).map(|i| format!("i{i}")).collect();
            self.last_states = vec![Vec::new(); instances];
            self.last_texts = vec![Vec::new(); instances];
        }
        // PLAN-1172: the host's services are offered before `init`, which
        // binds every instance's root.
        let staged = Self::take_staged_ac_host().or_else(|| {
            engine.needs_host().then(|| {
                (
                    Box::new(super::ace_ac_host::UiAcHostProvider::new())
                        as Box<dyn super::ace_ac_host::AcHostProvider>,
                    super::ace_ac_host::default_grants(),
                )
            })
        });
        if let Some((provider, grants)) = staged {
            engine.set_host_provider(provider, &grants)?;
        }
        engine.run_init()?;
        // PLAN-1097 r36: `identities` can already be populated by the AV
        // loader while `last_states` is still empty — the package lane returns
        // its snapshot vector empty for a checked view (`if checked { break }`
        // in `load_source`). Indexing `last_states[index]` then panicked
        // (`index out of bounds: len is 0 but index is 0`) instead of
        // refusing by name. Resize to the identity count first: a stateless
        // source legitimately starts from an empty per-instance row.
        if self.last_states.len() < self.identities.len() {
            self.last_states.resize(self.identities.len(), Vec::new());
        }
        if self.last_texts.len() < self.identities.len() {
            self.last_texts.resize(self.identities.len(), Vec::new());
        }
        for (index, identity) in self.identities.iter().enumerate() {
            let states = engine.read_all(identity).ok_or_else(|| {
                format!("ace.desktop.ac-module: state of `{identity}` could not be read back")
            })?;
            self.last_states[index] = states;
            if self.text_leaf_count > 0 {
                let texts = engine.read_texts(identity).ok_or_else(|| {
                    format!("ace.desktop.ac-module: texts of `{identity}` could not be read back")
                })?;
                if texts.len() != self.text_leaf_count {
                    return Err(format!(
                        "ace.desktop.ac-module: the module has {} text leaf/thunks, the view projects {}",
                        texts.len(), self.text_leaf_count
                    ));
                }
                self.last_texts[index] = texts;
            }
        }
        self.engine = Some(BridgeEngine::Ac(engine));
        Ok(())
    }

    /// Open the component lane used by the opt-in SQLite message mirror.
    pub fn load_sqlite_component(src: &str, path: &str, instances: usize) -> Result<Self, String> {
        let mut bridge = on_widget_stack("compile", || {
            Self::load_component_source(src, path, instances)
        })?;
        bridge.set_source_assets(std::path::Path::new(path));
        Ok(bridge)
    }

    fn load_source(src: &str, path: &str, instances: usize) -> Result<Self, String> {
        use ace_core::source::age_package::{
            FILE_LIST_BINDING, FILE_MUTATE_BINDING, FILE_OPEN_BINDING,
        };
        // PLAN-1273（D-1254-01）：依赖应用自己后端的源走包面的 merged 拓扑——
        // 与 `--project` 同一条装载路径（`back::api` 合同单元 + 进程内后端会话，
        // 零 TCP）。组件面（回放车道）没有后端提供方，也不承载记录列表上的
        // 所有权读写；此前这类源在 `--source` 上一律装载失败。split 拓扑下相对
        // `/api/…` 字面量指向本进程起的回环代理——与示例的 `--project` 分支同一改写
        // （媒体根改写需要示例的专属参数，不在库里重复）。
        if super::ace_back_api::source_uses_app_backend(std::path::Path::new(path), src)? {
            let rewrite: Box<dyn Fn(&str) -> String + Sync> =
                match super::ace_state_bridge::checked_back_split_base() {
                    Some(base) => {
                        let base = base.trim_end_matches('/').to_string();
                        Box::new(move |source| {
                            source
                                .replace("\"/api/", &format!("\"{base}/api/"))
                                .replace("'/api/", &format!("'{base}/api/"))
                        })
                    }
                    None => Box::new(|source| source.to_string()),
                };
            return Self::load_app(std::path::Path::new(path), instances, rewrite.as_ref());
        }
        // Preserve typed child-event bindings on the package front door.
        let package_source = super::ace_widget_packages::normalize_package_module_placeholders(src);
        let package_src = package_source.as_str();
        if let Ok(candidates) = package_candidates(package_src) {
            if candidates
                .first()
                .is_some_and(|node| node.members.iter().any(|row| row.role == "route"))
            {
                let app = std::path::Path::new(path);
                let (units, paths) =
                    front_package_units(app, package_src, &front_route_modules(app)?)?;
                return Self::load_front_package(
                    app,
                    units,
                    instances,
                    paths,
                    &(str::to_string as fn(&str) -> String),
                );
            }
            if candidates
                .iter()
                .any(|node| !node.package_imports.is_empty())
                || candidates.first().is_some_and(|node| {
                    node.members.iter().any(|row| {
                        row.role == "timer"
                            || (row.role == "bind"
                                && matches!(
                                    row.name.as_str(),
                                    FILE_LIST_BINDING | FILE_MUTATE_BINDING | FILE_OPEN_BINDING
                                ))
                    })
                })
            {
                let mut units = vec![ace_core::source::packages::PackageModuleInput {
                    package: "app".into(),
                    version: "1.0.0".into(),
                    id: "app".into(),
                    source: package_src.into(),
                    provider: None,
                }];
                super::ace_widget_packages::append_widget_packages(
                    std::path::Path::new(path),
                    package_src,
                    &candidates,
                    &mut units,
                )?;
                let source = std::path::Path::new(path);
                let backend = super::ace_back_api::append_contract(
                    source,
                    &mut units,
                    super::ace_back_api::BackendTarget::Scoped,
                )?;
                let mut bridge = Self::load_package_paths(
                    units,
                    "app::app",
                    instances,
                    RouteModulePaths::new(),
                )?;
                if let Some(back_entry) = backend {
                    let Some(BridgeEngine::Package(engine)) = bridge.engine.as_mut() else {
                        return Err("checked backend requires a live desktop package".into());
                    };
                    // PLAN-1134（T-03）：split 下同一 `checked-desktop` 会话在
                    // 回环代理上运行，这里不挂进程内会话。
                    if super::ace_state_bridge::checked_back_split_base().is_none() {
                        let spec = crate::native_proxy::SessionSpec {
                            app_id: "checked-desktop".into(),
                            back_entry,
                        };
                        engine.set_file_backend(
                            spec,
                            source.parent().unwrap_or(std::path::Path::new(".")),
                        );
                    }
                }
                return Ok(bridge);
            }
        }
        if ace_core::source::age_component::project_component_candidates(src)
            .is_ok_and(|nodes| {
                nodes.iter().any(ace_core::source::age_component::node_needs_package_view_data_lane)
            })
        {
            return Self::load_front_package_single(package_src, path, instances);
        }
        Self::load_component_source(src, path, instances)
    }

    fn load_front_package_single(package_src: &str, path: &str, instances: usize) -> Result<Self, String> {
        let units = vec![ace_core::source::packages::PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: package_src.into(),
            provider: None,
        }];
        Self::load_front_package(
            std::path::Path::new(path),
            units,
            instances,
            RouteModulePaths::new(),
            &(str::to_string as fn(&str) -> String),
        )
    }

    fn load_single_file_app_package(src: &str, path: &str, instances: usize) -> Result<Self, String> {
        let package_source = super::ace_widget_packages::normalize_package_module_placeholders(src);
        Self::load_front_package_single(package_source.as_str(), path, instances)
    }

    fn load_component_source(src: &str, path: &str, instances: usize) -> Result<Self, String> {
        super::ace_app_storage::bind(std::path::Path::new(path));
        let standalone_source =
            super::ace_widget_packages::normalize_event_placeholders(src, false);
        let src = standalone_source.as_str();
        // PLAN-104：harness 不消费 style 面（A2Vue 覆盖样式）；空白化保字节长。
        // PLAN-105 T-02：**先用原源**投影（本地/内联样式可解析），仅当原源投影
        // 失败才退回空白化（104 既有语料语义不变；真实工程源不再因样式引用被
        // 误伤）。
        let candidates = match project_component_candidates(src) {
            Ok(c) => c,
            Err(ds) => {
                // 只有样式解析类失败才退回空白化；其它具名拒（store/结构/语法）
                // 必须原样透出——否则会被空白化路径的次生错误掩盖。
                let style_only = ds.iter().all(|d| d.code == "source.age.style-call");
                if style_only {
                    project_component_candidates(&blank_style_surface(src))
                        .map_err(|ds| diags(&ds))?
                } else {
                    return Err(diags(&ds));
                }
            }
        };
        let node = candidates
            .first()
            .ok_or_else(|| "no AGE node candidate in source".to_string())?;
        // PLAN-104：view 条件项由本 harness 消费——flat 观察 + 桥侧按实例状态
        // 求值可见性（见 `mark_leaf_visibility`），不再在装载点整例拒绝。
        // PLAN-104：循环项（010 `for i, f in .faqs { … }`）——循环体是**模板叶**，
        // 不进 `view.texts`（投影只收集模块作用域叶）。全例只有循环体文本时，
        // 本 harness 走 states-only 面（无文本叶可观察），列表渲染归后续刀。
        let mut shape = ViewShape::default();
        project_view_shape(&node.view.tree, &mut shape, false, &mut 0)?;

        // 文本叶 AV 真值。两段面（B-NATIVE-I 有界决定）：
        // ① 免驱动 full 车道（带 model 的源，含 on-handler 场景面）；
        // ② 静态观察面（Hello 类：无 model 字段可观察——①具名拒后的回退）。
        // f-string 文本叶在两条车道都具名拒——KNOWN-DEBT 边界，完整 W1 义务。
        let caps = ["ac.runtime.text.v1".to_string()];
        let trial = ComponentScenario {
            instances: 1,
            ops: Vec::new(),
        };
        let trial_initials = ComponentInitials {
            per_instance: vec![Vec::new()],
        };
        // 事件引擎：有 model 的源挂 N 实例；Hello 类（无 model 字段可观察）
        // 为静态面（engine=None——点击/键入无从产生，事件面缺席具名可辨）。
        let mut engine = None;
        let mut identities = Vec::new();
        let mut last_states = Vec::new();
        let mut field_names = Vec::new();
        match AceStateEngine::new(src, path, LegacyWidgetAlias::Accept) {
            Ok(mut e) => {
                identities = (0..instances).map(|i| format!("i{i}")).collect();
                for id in &identities {
                    e.mount(id, Vec::new())?;
                    last_states.push(e.read_all(id).unwrap_or_default());
                }
                field_names = last_states
                    .first()
                    .map(|row| row.iter().map(|(n, _)| n.clone()).collect())
                    .unwrap_or_default();
                // B-AV U01：输入载荷类型按绑定字段初值定（Int=数值输入，
                // 键入文本桥面解析；Str=文本输入原样）。绑定字段不在状态行
                // =投影/状态面失配，装载期具名拒。
                for spec in &mut shape.inputs {
                    let kind = last_states
                        .first()
                        .and_then(|row| row.iter().find(|(n, _)| *n == spec.field).map(|(_, v)| v));
                    match kind {
                        Some(AceStateValue::Int(_)) => spec.numeric = true,
                        Some(AceStateValue::Str(_)) => {}
                        // PLAN-131 T-22：入口 lambda 输入可绑定数值字段（键入值按
                        // 字段类型解析后作为隐藏 handler 的载荷）。带名消息的输入保持
                        // 原规则（复审 S2）。
                        Some(AceStateValue::F64(_) | AceStateValue::F32(_))
                            if spec.msg.starts_with(
                                ace_core::source::age_component::VIEW_LAMBDA_MSG_PREFIX,
                            ) => {}
                        Some(AceStateValue::Bool(_)) => {}
                        _ => {
                            return Err(format!(
                                "input target binds field `{}` which is not a live str/int state",
                                spec.field
                            ))
                        }
                    }
                }
                // PLAN-108（T-03c M2）：宿主 HTTP provider 注入（含 Http 效应
                // 的程序派发整体路由 worker 线程；UI 线程不等待）。
                e.set_http_provider(std::sync::Arc::new(std::sync::Mutex::new(
                    super::ace_state_bridge::UiHttpProvider::new(),
                )));
                // PLAN-120 (T-14)：控件内建（编辑器/控制台/文件）读回通道。
                e.set_widget_host_provider(super::ace_widget_host::UiWidgetHostProvider::shared());
                engine = Some(BridgeEngine::Component(e));
            }
            Err(e) if e.contains("requires at least one") => {
                if !shape.buttons.is_empty() || !shape.inputs.is_empty() {
                    return Err(format!(
                        "event targets need a model/msg surface, but the state face refused: {e}"
                    ));
                }
            }
            Err(e) => return Err(e),
        }

        // PLAN-131 T-20：事件程序的文本叶函数覆盖全部视图（含 `view <name>` 命名
        // 视图——013 的 `view mini`），而 `shape` 只数主视图。叶数等于投影叶数时
        // 同样复用会话文本并采纳观测叶数（与下方场景回退同一口径），不再落到
        // 场景车道。
        let mut session_texts = match engine.as_mut() {
            Some(BridgeEngine::Component(engine)) if !node.view.texts.is_empty() => identities
                .first()
                .and_then(|id| engine.read_texts(id).ok())
                .filter(|texts| {
                    // PLAN-131 T-22（复审 B3）：主视图带循环体叶时（叶数 > 投影叶数）
                    // 仍走下面的场景回退去展开循环行；只有"多出的叶全部来自命名
                    // 视图"时才复用会话文本。
                    texts.len() == shape.text_leaf_count
                        || (texts.len() == node.view.texts.len()
                            && shape.text_leaf_count <= node.view.texts.len())
                }),
            _ => None,
        };
        if let Some(texts) = &session_texts {
            shape.text_leaf_count = texts.len();
        }
        // Reuse the live checked program and its initial state for text leaves.
        // Preserve the observation fallback for static and legacy sources.
        let per_node_texts = if let Some(texts) = session_texts {
            vec![texts]
        } else {
            if node.view.texts.is_empty() {
                // PLAN-104：无模块作用域文本叶（循环体模板叶）——按视图数据把
                // 循环体展开为具体叶值（010 的 FAQ 列表）；states-only 面照常。
                let expanded = expand_view_for_leaves(node)?;
                if expanded.is_empty() {
                    vec![vec![String::new(); 0]]
                } else {
                    shape.text_leaf_count = expanded.len();
                    vec![expanded]
                }
            } else {
                match compile_component_scenario_with_initials(
                    src,
                    path,
                    LegacyWidgetAlias::Accept,
                    &caps,
                    &trial,
                    None,
                    &trial_initials,
                ) {
                    Ok(compiled) => {
                        // 状态真值经事件引擎（mount 后 read_all）取；此处只消费文本叶。
                        let (_states0, texts0) =
                            observe_component_states_and_texts_flat(&compiled)?;
                        let observed_leaves = texts0.first().map(|t| t.len()).unwrap_or(0);
                        if observed_leaves != shape.text_leaf_count {
                            // The scenario may expand loop leaves or observe
                            // just the active branch of a dynamic list view.
                            let expected = match expand_view_for_leaves(node) {
                                Ok(expanded) => Some(node.view.texts.len() + expanded.len()),
                                Err(error) if error.contains("view-for-unsupported") => None,
                                Err(error) => return Err(error),
                            };
                            if expected.is_some_and(|count| count != observed_leaves) {
                                return Err(format!(
                                    "text leaf mismatch: view tree has {}, AV observed {observed_leaves}",
                                    shape.text_leaf_count
                                ));
                            }
                            shape.text_leaf_count = observed_leaves;
                        }
                        texts0
                    }
                    Err(ds)
                        if ds
                            .iter()
                            .any(|d| d.message.contains("requires at least one")) =>
                    {
                        // Hello 类（无 model 字段）：静态观察面（带 on 的源在此被
                        // 具名拒——`on` handler 属场景面，不属静态面）。
                        let texts0 = observe_component_texts(src, path, LegacyWidgetAlias::Accept)?;
                        let observed_leaves = texts0.first().map(|t| t.len()).unwrap_or(0);
                        if observed_leaves != shape.text_leaf_count {
                            return Err(format!(
                                "text leaf mismatch: view tree has {}, AV observed {observed_leaves}",
                                shape.text_leaf_count
                            ));
                        }
                        texts0
                    }
                    Err(ds) => return Err(diags(&ds)),
                }
            }
        };

        let expanded_static = node.view.texts.is_empty()
            && !per_node_texts.first().map(|r| r.is_empty()).unwrap_or(true);
        Ok(Self {
            path: path.to_string(),
            node_name: node.name.name.clone(),
            engine,
            identities,
            session: None,
            owned_sessions: Vec::new(),
            instances,
            buttons: shape.buttons,
            inputs: shape.inputs,
            pending_texts: VecDeque::new(),
            deferred_snapshot: false,
            text_leaf_count: shape.text_leaf_count,
            last_texts: vec![per_node_texts.first().cloned().unwrap_or_default(); instances],
            last_states,
            checked_toast_watermark: std::collections::BTreeMap::new(),
            desktop_cmd_watermark: std::collections::BTreeMap::new(),
            field_names,
            dispatch_log: Vec::new(),
            tick_accum_ms: Vec::new(),
            errors: Vec::new(),
            script: Vec::new(),
            awaited_script_actions: VecDeque::new(),
            enqueued_awaited_events: 0,
            tick_no: 0,
            surface: None,
            streams: None,
            stream_routes: Vec::new(),
            view_items: node.view.tree.clone(),
            widget_initial_bools: widgets::initial_bools(&node.fields),
            design: design::BoundDesign::load(path, &node.design)?,
            public_assets: None,
            expanded_static,
            literal_navigation_menu: false,
            routes: None,
            route_actions: Default::default(),
            route_button_spans: Vec::new(),
            control_events: 0,
            package_route_handlers: None,
            shortcuts: super::ace_shortcuts::widget_shortcuts(&node.members, &node.messages),
            actions: node
                .members
                .iter()
                .find(|row| row.role == "actions")
                .and_then(|row| row.text.as_deref())
                .map(super::ace_actions::parse)
                .unwrap_or_default(),
            pending_shortcuts: VecDeque::new(),
            route_requests: VecDeque::new(),
            route_activation: None,
            sqlite_bridge: None,
            package_units: None,
            package_entry: None,
            #[cfg(windows)]
            a2r_overlay: None,
            #[cfg(windows)]
            ac_file_bindings: None,
            #[cfg(windows)]
            checked_package_view_source: false,
        })
    }

    /// PLAN-024：从已通过 `admit_bytes` 校验的纯 ABC [`ComponentEventSessionProgram`] 与
    /// [`BytecodeViewDescriptor`] 直接构造桌面桥（零源码编译、`compile_count == 0`）。
    pub fn load_bytecode(
        program: ace_av::component_event_sessions::ComponentEventSessionProgram,
        view: &BytecodeViewDescriptor,
        path: &str,
        instances: usize,
    ) -> Result<Self, String> {
        super::ace_app_storage::bind(std::path::Path::new(path));
        if instances == 0 {
            return Err("instances must be >= 1".to_string());
        }
        let buttons: Vec<ButtonSpec> = view
            .buttons
            .iter()
            .map(|b| ButtonSpec {
                label: b.label.clone(),
                msg: b.msg.clone(),
                payload: b.args.as_ref().map(|items| {
                    items
                        .iter()
                        .map(|arg| match arg {
                            BytecodeButtonArg::Int(v) => ButtonPayload::Value(AceStateValue::Int(*v)),
                            BytecodeButtonArg::Bool(v) => ButtonPayload::Value(AceStateValue::Bool(*v)),
                            BytecodeButtonArg::Str(v) => {
                                ButtonPayload::Value(AceStateValue::Str(v.clone()))
                            }
                            BytecodeButtonArg::F32(v) => ButtonPayload::Value(AceStateValue::F32(*v)),
                            BytecodeButtonArg::F64(v) => ButtonPayload::Value(AceStateValue::F64(*v)),
                            BytecodeButtonArg::State(name) => ButtonPayload::State(name.clone()),
                        })
                        .collect()
                }),
            })
            .collect();
        let mut inputs: Vec<InputSpec> = view
            .inputs
            .iter()
            .map(|i| InputSpec {
                field: i.field.clone(),
                msg: i.msg.clone(),
                numeric: i.numeric,
            })
            .collect();

        let texts_available = program.texts_available;
        let mut e = AceStateEngine::from_program(program);
        let identities: Vec<String> = (0..instances).map(|i| format!("i{i}")).collect();
        let mut last_states = Vec::with_capacity(instances);
        for id in &identities {
            e.mount(id, Vec::new())?;
            last_states.push(e.read_all(id).unwrap_or_default());
        }
        let field_names = last_states
            .first()
            .map(|row| row.iter().map(|(n, _)| n.clone()).collect())
            .unwrap_or_default();
        for spec in &mut inputs {
            let kind = last_states
                .first()
                .and_then(|row| row.iter().find(|(n, _)| *n == spec.field).map(|(_, v)| v));
            match kind {
                Some(AceStateValue::Int(_)) => spec.numeric = true,
                Some(AceStateValue::Str(_)) | Some(AceStateValue::Bool(_)) => {}
                _ => {
                    return Err(format!(
                        "input target binds field `{}` which is not a live str/int state",
                        spec.field
                    ))
                }
            }
        }
        e.set_http_provider(std::sync::Arc::new(std::sync::Mutex::new(
            super::ace_state_bridge::UiHttpProvider::new(),
        )));
        e.set_widget_host_provider(super::ace_widget_host::UiWidgetHostProvider::shared());
        let initial_texts = if texts_available {
            e.read_texts(&identities[0]).unwrap_or_default()
        } else {
            vec![String::new(); view.text_leaf_count]
        };
        let text_leaf_count = if initial_texts.is_empty() {
            view.text_leaf_count
        } else {
            initial_texts.len()
        };
        Ok(Self {
            path: path.to_string(),
            node_name: view.node_name.clone(),
            engine: Some(BridgeEngine::Component(e)),
            identities,
            session: None,
            owned_sessions: Vec::new(),
            instances,
            buttons,
            inputs,
            pending_texts: VecDeque::new(),
            deferred_snapshot: false,
            text_leaf_count,
            last_texts: vec![initial_texts; instances],
            last_states,
            checked_toast_watermark: std::collections::BTreeMap::new(),
            desktop_cmd_watermark: std::collections::BTreeMap::new(),
            field_names,
            dispatch_log: Vec::new(),
            tick_accum_ms: Vec::new(),
            errors: Vec::new(),
            script: Vec::new(),
            awaited_script_actions: VecDeque::new(),
            enqueued_awaited_events: 0,
            tick_no: 0,
            surface: None,
            streams: None,
            stream_routes: Vec::new(),
            view_items: Vec::new(),
            widget_initial_bools: Default::default(),
            design: None,
            public_assets: None,
            expanded_static: false,
            literal_navigation_menu: false,
            routes: None,
            route_actions: Default::default(),
            route_button_spans: Vec::new(),
            control_events: 0,
            package_route_handlers: None,
            shortcuts: Default::default(),
            actions: Default::default(),
            pending_shortcuts: VecDeque::new(),
            route_requests: VecDeque::new(),
            route_activation: None,
            sqlite_bridge: None,
            package_units: None,
            package_entry: None,
            #[cfg(windows)]
            a2r_overlay: None,
            #[cfg(windows)]
            ac_file_bindings: None,
            #[cfg(windows)]
            checked_package_view_source: false,
        })
    }

    /// PLAN-300 (AACE-U2): Load a widget source directly on pure-Auto AACE AAV
    /// (`bin/aac1053-compile.exe` + `bin/aav age-dispatch`) with ZERO RACE invocations
    /// (`race_invocations == 0`, zero `ace_core`/`ace_av`/`ui980` DLL compilation).
    pub fn load_aace_aav(
        sdk: auto_host_runtime::aace_cli::ValidatedAaceSdk,
        entry_path: &std::path::Path,
        cache_dir: &std::path::Path,
        instances: usize,
    ) -> Result<Self, String> {
        super::ace_app_storage::bind(entry_path);
        if instances == 0 {
            return Err("instances must be >= 1".to_string());
        }
        let mut aav = super::aace_aav_engine::AaceAavEngine::compile_with_validated_sdk(
            sdk,
            entry_path,
            cache_dir,
        )?;
        let src = std::fs::read_to_string(entry_path)
            .map_err(|e| format!("aace.aav/read-source {}: {e}", entry_path.display()))?;
        let fallback_name = entry_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("App");
        let (node_name, buttons) = extract_aace_view_descriptor(&src, fallback_name);

        let identities: Vec<String> = (0..instances).map(|i| format!("i{i}")).collect();
        let mut last_states = Vec::with_capacity(instances);
        let mut last_texts = Vec::with_capacity(instances);
        for id in &identities {
            aav.mount(id)?;
            last_states.push(aav.read_all_bridge(id).unwrap_or_default());
            last_texts.push(aav.render_texts(id).unwrap_or_default());
        }
        let field_names = last_states
            .first()
            .map(|row| row.iter().map(|(n, _)| n.clone()).collect())
            .unwrap_or_default();
        let text_leaf_count = aav.text_template_count();
        Ok(Self {
            path: entry_path.display().to_string(),
            node_name,
            engine: Some(BridgeEngine::AaceAav(aav)),
            identities,
            session: None,
            owned_sessions: Vec::new(),
            instances,
            buttons,
            inputs: Vec::new(),
            pending_texts: VecDeque::new(),
            deferred_snapshot: false,
            text_leaf_count,
            last_texts,
            last_states,
            checked_toast_watermark: std::collections::BTreeMap::new(),
            desktop_cmd_watermark: std::collections::BTreeMap::new(),
            field_names,
            dispatch_log: Vec::new(),
            tick_accum_ms: Vec::new(),
            errors: Vec::new(),
            script: Vec::new(),
            awaited_script_actions: VecDeque::new(),
            enqueued_awaited_events: 0,
            tick_no: 0,
            surface: None,
            streams: None,
            stream_routes: Vec::new(),
            view_items: Vec::new(),
            widget_initial_bools: Default::default(),
            design: None,
            public_assets: None,
            expanded_static: false,
            literal_navigation_menu: false,
            routes: None,
            route_actions: Default::default(),
            route_button_spans: Vec::new(),
            control_events: 0,
            package_route_handlers: None,
            shortcuts: Default::default(),
            actions: Default::default(),
            pending_shortcuts: VecDeque::new(),
            route_requests: VecDeque::new(),
            route_activation: None,
            sqlite_bridge: None,
            package_units: None,
            package_entry: None,
            #[cfg(windows)]
            a2r_overlay: None,
            #[cfg(windows)]
            ac_file_bindings: None,
            #[cfg(windows)]
            checked_package_view_source: false,
        })
    }

    /// PLAN-300: Execution receipt for an active pure-Auto AACE AAV bridge (`race_invocations == 0`).
    pub fn aace_aav_receipt(&self) -> Option<super::aace_aav_engine::AaceAavExecutionReceipt> {
        match &self.engine {
            Some(BridgeEngine::AaceAav(e)) => Some(e.receipt()),
            _ => None,
        }
    }

    fn is_aace_aav(&self) -> bool {
        matches!(self.engine, Some(BridgeEngine::AaceAav(_)))
    }

    fn lane_open(&self) -> Result<i32, String> {
        if self.is_aace_aav() {
            Ok(unsafe { hook_open(b"open".as_ptr(), 4, self.instances as i32, 0) })
        } else {
            av_call(&format!("ui_open(\"open\", {}, 0)", self.instances))
        }
    }

    fn lane_apply_text(&self, text: &str, packed: usize) -> Result<i32, String> {
        if self.is_aace_aav() {
            Ok(unsafe {
                hook_apply_text(text.as_ptr(), text.len() as i32, packed as i32, 0)
            })
        } else {
            av_call(&format!("ui_apply_text({}, {packed}, 0)", escape(text)))
        }
    }

    fn lane_apply_int(&self, packed: usize, value: i32) -> Result<i32, String> {
        if self.is_aace_aav() {
            Ok(unsafe {
                hook_apply_int(
                    b"apply-int".as_ptr(),
                    b"apply-int".len() as i32,
                    packed as i32,
                    value,
                )
            })
        } else {
            av_call(&format!("ui_apply_int(\"apply-int\", {packed}, {value})"))
        }
    }

    fn lane_apply_bool(&self, packed: usize, value: bool) -> Result<i32, String> {
        if self.is_aace_aav() {
            Ok(unsafe {
                hook_apply_bool(
                    b"apply-bool".as_ptr(),
                    b"apply-bool".len() as i32,
                    packed as i32,
                    value as i32,
                )
            })
        } else {
            av_call(&format!(
                "ui_apply_bool(\"apply-bool\", {packed}, {})",
                value as i32
            ))
        }
    }

    fn lane_apply_str(&self, packed: usize, value: &str) -> Result<i32, String> {
        if self.is_aace_aav() {
            Ok(unsafe {
                hook_apply_str(value.as_ptr(), value.len() as i32, packed as i32, 0)
            })
        } else {
            av_call(&format!("ui_apply_str({}, {packed}, 0)", escape(value)))
        }
    }

    fn lane_poll_event(&self, session: i32) -> Result<i32, String> {
        if self.is_aace_aav() {
            Ok(unsafe { hook_poll_event(b"poll".as_ptr(), 4, session, 0) })
        } else {
            av_call(&format!("ui_poll_event(\"poll\", {session}, 0)"))
        }
    }

    fn lane_close(&self, session: i32) -> Result<i32, String> {
        if self.is_aace_aav() {
            Ok(unsafe { hook_close(b"close".as_ptr(), 5, session, 0) })
        } else {
            av_call(&format!("ui_close(\"close\", {session}, 0)"))
        }
    }

    /// 事件引擎面（静态面源 → false——Hello 类无事件）。
    pub fn engine_face(&self) -> bool {
        self.engine.is_some()
    }

    /// PLAN-980 ④-A #2b：**AGE 包闭包**装载（多单元 + 入口）。view 形状取入口
    /// unit 的组件面投影；状态/事件走 [`PackageStateEngine`]（AV 包观察链）。
    /// 边界（具名）：包面场景无 props/initials——实例种子为空；状态只含 int
    /// 字段；带载荷 dispatch 本片未接线；非 int 输入绑定在装载期具名拒。
    pub fn load_package(
        units: Vec<PackageModuleInput>,
        entry: &str,
        instances: usize,
    ) -> Result<Self, String> {
        on_widget_stack("compile", || {
            Self::load_package_paths(units, entry, instances, RouteModulePaths::new())
        })
    }

    /// Load a multi-unit application the way the product builds it: the entry
    /// `app.at` together with its sibling units under `src/front`, each passed
    /// through the package prep. `rewrite` sees every unit's raw source first
    /// (in memory; the corpus on disk is never changed) — the desktop uses it to
    /// prefix relative HTTP addresses before the back proxy's port is known to
    /// the program.
    pub fn load_app(
        app_at: &std::path::Path,
        instances: usize,
        rewrite: &(dyn Fn(&str) -> String + Sync),
    ) -> Result<Self, String> {
        let dir = super::ace_package_bridge::cache::resolve_cache_dir();
        Self::load_app_in(app_at, instances, rewrite, dir.as_deref())
    }

    pub(super) fn load_app_in(
        app_at: &std::path::Path,
        instances: usize,
        rewrite: &(dyn Fn(&str) -> String + Sync),
        cache_dir: Option<&std::path::Path>,
    ) -> Result<Self, String> {
        // LAUNCHER-005: `storage.get/set` of this app persist under the user state dir.
        super::ace_app_storage::bind(app_at);
        on_widget_stack("compile", || {
            #[cfg(windows)]
            let guest_active =
                super::ace_ac_guest::engine_selected() || super::ace_a2r_guest::engine_selected();
            require_guest_platform()?;
            #[cfg(not(windows))]
            let guest_active = false;
            let modules = front_route_modules(app_at)?;
            let back_files = back_dir_at_files(app_at);
            let rewrite_probe = rewrite(APP_FAST_REWRITE_PROBE);
            if std::env::var_os("AUTO_UI_AV_ROUTES_SHA256").is_some() {
                return prepared_routes::restore(app_at, instances, &rewrite_probe, &modules, &back_files);
            }
            if let Some(dir) = cache_dir.filter(|_| !guest_active) {
                if let Some((restored, backend)) = super::ace_package_bridge::cache::try_restore_app_fast_at(
                    dir,
                    app_at,
                    &rewrite_probe,
                    &modules,
                    &back_files,
                ) {
                    let (engine, node) = PackageStateEngine::from_restored(
                        "app::app",
                        LegacyWidgetAlias::Accept,
                        restored,
                    );
                    let mut bridge = Self::from_package_engine(engine, node, "app::app", instances, None)?;
                    Self::attach_app_backend(&mut bridge, backend)?;
                    return Ok(bridge);
                }
            }

            let diag = std::env::var_os("AUTO_AV_CACHE_DIAG").is_some();
            let t_front = std::time::Instant::now();
            let read_guard = super::ace_package_bridge::cache::begin_app_read_recording();
            let source = crate::ui::ace_package_bridge::cache::read_watched_string(app_at)
                .map_err(|error| format!("ace.app.source: {}: {error}", app_at.display()))?;
            let (units, paths) =
                super::ace_route::front_package_units_with(app_at, &source, &modules, rewrite)?;
            let front_units_ms = t_front.elapsed().as_millis();
            if diag {
                eprintln!("[ace-phase-prep] front_units_ms={front_units_ms} units={}", units.len());
            }
            let (bridge, backend) =
                Self::load_front_package_in(app_at, units, instances, paths, rewrite, cache_dir)?;
            let watched_paths = read_guard.finish();

            if let Some(dir) = cache_dir.filter(|_| !guest_active && bridge.routes.is_none()) {
                if let Some(BridgeEngine::Package(engine)) = bridge.engine.as_ref() {
                    if engine.has_checked_view() && engine.has_live_package() {
                        if let Some(pkg_key) = engine.cache_key() {
                            super::ace_package_bridge::cache::save_app_fast_at(
                                dir,
                                app_at,
                                &rewrite_probe,
                                "app::app",
                                pkg_key,
                                backend.as_deref(),
                                &modules,
                                &back_files,
                                &watched_paths,
                            );
                        }
                    }
                }
            }
            Ok(bridge)
        })
    }

    fn load_front_package(
        app_at: &std::path::Path,
        units: Vec<PackageModuleInput>,
        instances: usize,
        paths: RouteModulePaths,
        rewrite: &(dyn Fn(&str) -> String + Sync),
    ) -> Result<Self, String> {
        let dir = super::ace_package_bridge::cache::resolve_cache_dir();
        Self::load_front_package_in(app_at, units, instances, paths, rewrite, dir.as_deref())
            .map(|(bridge, _)| bridge)
    }

    fn load_front_package_in(
        app_at: &std::path::Path,
        mut units: Vec<PackageModuleInput>,
        instances: usize,
        mut paths: RouteModulePaths,
        rewrite: &(dyn Fn(&str) -> String + Sync),
        cache_dir: Option<&std::path::Path>,
    ) -> Result<(Self, Option<std::path::PathBuf>), String> {
        let diag = std::env::var_os("AUTO_AV_CACHE_DIAG").is_some();
        let t0 = std::time::Instant::now();
        super::ace_source_prep::resolve_useweb_in_package_units(
            app_at,
            &mut units,
            &mut paths,
            rewrite,
        )?;
        let useweb_ms = t0.elapsed().as_millis();
        let t1 = std::time::Instant::now();
        let mut units = super::ace_source_prep::prepare_store_units(units);
        let store_prep_ms = t1.elapsed().as_millis();
        let t2 = std::time::Instant::now();
        // PLAN-116 R-23 / PLAN-1155（T-04 复验）：load_app 的单元链只过
        // `prepare_store_units`（纯 store 仿真），不过带 `rewrite_vm_natives`
        // 的 `prepare_package_source`——030 的 `dialog_open`/`file_basename`
        // 因此漏改写、整包停在 `unknown function dialog_open`。这里按
        // 116 合同补上（幂等：已改写的单元二次通过无操作）。
        for unit in &mut units {
            unit.source = super::ace_source_prep::rewrite_vm_natives(&unit.source);
            unit.source = super::ace_source_prep::copy_reused_list_stores(&unit.source);
        }
        let natives_ms = t2.elapsed().as_millis();
        let t3 = std::time::Instant::now();
        // PLAN-120：无路由应用的包控件也要装配。路由外壳在 `load_package_paths`
        // 里做这一步；这里的整应用此前只看入口单元。
        // PLAN-1146：`use { package: … }` 可以声明在任一兄弟单元里（015 的
        // `editor.at` 导入 `tag_input`），逐个应用单元收集；解析不出候选的
        // 单元（纯 store）没有视图，跳过。
        let mut package_paths =
            discover_and_append_front_packages(app_at, &mut units, &paths, cache_dir)?;
        let _ = &mut package_paths;
        let discover_ms = t3.elapsed().as_millis();
        let t4 = std::time::Instant::now();
        // PLAN-1174: project bare `var xs = []` store fields whose assignments
        // uniquely match a checked `GET -> []Record` contract in `src/back/api.at`.
        super::ace_back_api::project_store_http_lists(app_at, &mut units);
        let backend = match super::ace_back_api::append_contract(
            app_at,
            &mut units,
            super::ace_back_api::BackendTarget::Scoped,
        )? {
            Some(path) => {
                // PLAN-1146（015）：生成的后端绑定也是一个单元，宿主的地址改写
                // （`--back-origin` 把 `auto:back:` 前缀换成真实后端）同样作用到它。
                if let Some(binding) = units.last_mut() {
                    binding.source = rewrite(&binding.source);
                }
                Some(path)
            }
            // PLAN-115 r2：合同已被 prep 内联（`use back.api` 被空白化），
            // `append_contract` 看不到导入；仍按工程入口挂上受检后端会话。
            None => super::ace_back_api_legacy::back_api_entry(app_at),
        };
        let back_api_ms = t4.elapsed().as_millis();
        let t5 = std::time::Instant::now();
        let mut bridge =
            Self::load_prepared_package_paths_in(units, "app::app", instances, paths, cache_dir)?;
        let bridge_ms = t5.elapsed().as_millis();
        if diag {
            eprintln!(
                "[ace-phase-prep] useweb_ms={useweb_ms} store_prep_ms={store_prep_ms} natives_ms={natives_ms} discover_ms={discover_ms} back_api_ms={back_api_ms} bridge_ms={bridge_ms}"
            );
        }
        Self::attach_app_backend(&mut bridge, backend.clone())?;
        Ok((bridge, backend))
    }

    fn attach_app_backend(
        bridge: &mut Self,
        backend: Option<std::path::PathBuf>,
    ) -> Result<(), String> {
        if let Some(back_entry) = backend {
            let spec = crate::native_proxy::SessionSpec {
                app_id: "checked-desktop".into(),
                back_entry,
            };
            // PLAN-1134（T-03）：split 拓扑不挂进程内会话——启动器已把同一
            // `checked-desktop` 会话跑在受检 back proxy 上，provider 走真实
            // 回环 HTTP（`AUTO_UI_CHECKED_BACK_SPLIT` 是唯一开关）。
            // PLAN-1173：AC 臂同用受检后端会话，走 `UiAcHostProvider` 的同一
            // `UiHttpProvider` 投递 `auto:back:`。
            match bridge.engine.as_mut() {
                Some(BridgeEngine::Package(engine)) => {
                    if super::ace_state_bridge::checked_back_split_base().is_none() {
                        engine.set_app_backend(spec.clone());
                    }
                }
                #[cfg(windows)]
                Some(BridgeEngine::Ac(engine)) => {
                    if super::ace_state_bridge::checked_back_split_base().is_none() {
                        engine.set_app_backend(spec.clone())?;
                    }
                }
                _ => return Err("checked backend requires a desktop package".into()),
            }
            #[cfg(windows)]
            if super::ace_state_bridge::checked_back_split_base().is_none() {
                if let Some(overlay) = bridge.a2r_overlay.as_mut() {
                    overlay.set_app_backend(spec)?;
                }
            }
        } else if super::ace_state_bridge::checked_back_split_base().is_none()
            && crate::native_proxy::has_checked_photos("checked-desktop")
        {
            // PLAN-146：仅声明 `photo_root`（无 `src/back/api.at`）的包在 merged 拓扑下
            // 仍挂接进程内照片会话，使 `/api/photos/*` 直达同一受检照片身份（零 TCP）。
            match bridge.engine.as_mut() {
                Some(BridgeEngine::Package(engine)) => {
                    engine.set_photo_backend("checked-desktop");
                }
                #[cfg(windows)]
                Some(BridgeEngine::Ac(engine)) => {
                    engine.set_photo_backend("checked-desktop")?;
                }
                _ => {}
            }
            #[cfg(windows)]
            if let Some(overlay) = bridge.a2r_overlay.as_mut() {
                overlay.set_photo_backend("checked-desktop")?;
            }
        }
        Ok(())
    }

    fn load_package_paths(
        units: Vec<PackageModuleInput>,
        entry: &str,
        instances: usize,
        paths: RouteModulePaths,
    ) -> Result<Self, String> {
        // PLAN-112：纯 store 单元装载前归一——model 形态（方括号列表 → `List<T>`、
        // 无类型空列表按 push 点推断）与 `storage.get/set` 的宿主服务仿真（与组件面
        // prep 同一映射）；否则受检 AGE 停在 model 形态或
        // `storage calls require the owning host`。
        let units = super::ace_source_prep::prepare_store_units(units);
        let dir = super::ace_package_bridge::cache::resolve_cache_dir();
        Self::load_prepared_package_paths_in(units, entry, instances, paths, dir.as_deref())
    }

    pub(super) fn load_prepared_package_paths(
        units: Vec<PackageModuleInput>,
        entry: &str,
        instances: usize,
        paths: RouteModulePaths,
    ) -> Result<Self, String> {
        let dir = super::ace_package_bridge::cache::resolve_cache_dir();
        Self::load_prepared_package_paths_in(units, entry, instances, paths, dir.as_deref())
    }

    pub(super) fn load_prepared_package_paths_in(
        units: Vec<PackageModuleInput>,
        entry: &str,
        instances: usize,
        paths: RouteModulePaths,
        cache_dir: Option<&std::path::Path>,
    ) -> Result<Self, String> {
        let unit = units
            .iter()
            .find(|unit| format!("{}::{}", unit.package, unit.id) == entry)
            .ok_or_else(|| format!("entry module `{entry}` is not in the package units"))?;
        let candidates = super::ace_route::route_candidates_skeleton(unit, &units)?;
        let node = candidates
            .first()
            .ok_or_else(|| "no AGE node candidate in the entry module".to_string())?;
        // A desktop session admits only the page it is about to mount.
        let Some(table) = RouteTable::from_root(node, &units, unit, false)? else {
            return Self::load_package_leaf_in(units, entry, instances, cache_dir);
        };
        let candidates = route_candidates(unit, &units)?;
        let node = candidates
            .first()
            .ok_or_else(|| "no AGE node candidate in the entry module".to_string())?;
        let prepared =
            super::ace_route::prepare_page(&unit.source, &candidates, Some(&Default::default()))?;
        let mut shell_units = table.entry_units(&units, entry);
        shell_units[0].source = prepared.source;
        if let Some(path) = paths.get(entry) {
            let source = shell_units[0].source.clone();
            let nodes = route_candidates(&shell_units[0], &shell_units)?;
            super::ace_widget_packages::append_widget_packages(
                path,
                &source,
                &nodes,
                &mut shell_units,
            )?;
        }
        let mut bridge = Self::load_package_leaf_in(shell_units, entry, instances, cache_dir)?;
        let links = if bridge.uses_checked_package_view_projection() {
            Vec::new()
        } else {
            if let Some(span) = ace_core::source::age_component::view_contains_cond(&node.view.tree)
            {
                return Err(format!(
                    "ace.desktop.view-cond-unsupported: conditional routed shell at byte {}",
                    span.start
                ));
            }
            route_links(node)?
        };
        bridge.set_route_controls(prepared.commands, links);
        bridge.routes = Some(Box::new(DesktopRoutes::new(table, units, paths)));
        Ok(bridge)
    }

    pub(super) fn load_package_leaf(
        units: Vec<PackageModuleInput>,
        entry: &str,
        instances: usize,
    ) -> Result<Self, String> {
        let dir = super::ace_package_bridge::cache::resolve_cache_dir();
        Self::load_package_leaf_in(units, entry, instances, dir.as_deref())
    }

    pub(super) fn load_package_leaf_in(
        units: Vec<PackageModuleInput>,
        entry: &str,
        instances: usize,
        cache_dir: Option<&std::path::Path>,
    ) -> Result<Self, String> {
        if instances == 0 {
            return Err("a package bridge needs at least one instance".to_string());
        }
        let ac_units = units.clone();
        let (engine, node) =
            PackageStateEngine::new_with_root_in(units, entry, LegacyWidgetAlias::Accept, cache_dir)?;
        Self::from_package_engine(engine, node, entry, instances, Some(ac_units))
    }

    fn from_package_engine(
        mut engine: PackageStateEngine,
        node: super::ace_package_bridge::RootNodeMeta,
        entry: &str,
        instances: usize,
        ac_units: Option<Vec<PackageModuleInput>>,
    ) -> Result<Self, String> {
        require_guest_platform()?;
        if instances == 0 {
            return Err("a package bridge needs at least one instance".to_string());
        }
        let checked = engine.has_checked_view();
        let mut shape = ViewShape::default();
        if !checked {
            project_view_shape(&node.view_items, &mut shape, false, &mut 0)?;
            let rejected_condition = if shape.inputs.is_empty() {
                unsupported_widget_condition(&node.view_items, false)
            } else {
                ace_core::source::age_component::view_contains_cond(&node.view_items)
            };
            if let Some(sp) = rejected_condition {
                return Err(format!(
                "ace.desktop.view-cond-unsupported: view 条件项 @{}..{} 本腿未承载（桌面渲染语义待后续刀；不静默展开）",
                sp.start, sp.end
            ));
            }
        }
        let identities: Vec<String> = (0..instances).map(|i| format!("i{i}")).collect();
        let mut last_states = Vec::new();
        let mut last_texts = Vec::with_capacity(instances);
        for id in &identities {
            if checked {
                break;
            }
            engine.mount(id, Vec::new())?;
            let snapshot = engine.read_snapshot(id).unwrap_or_default();
            if snapshot.texts.len() != shape.text_leaf_count {
                return Err(format!(
                    "text leaf mismatch: view tree has {}, AV observed {}",
                    shape.text_leaf_count,
                    snapshot.texts.len()
                ));
            }
            let mut visibility = Vec::new();
            mark_leaf_visibility(&node.view_items, &snapshot.states, true, &mut visibility)?;
            last_states.push(snapshot.states);
            last_texts.push(snapshot.texts);
        }
        let field_names = last_states
            .first()
            .map(|row| row.iter().map(|(n, _)| n.clone()).collect())
            .unwrap_or_default();
        for spec in &mut shape.inputs {
            let kind = last_states
                .first()
                .and_then(|row| row.iter().find(|(n, _)| *n == spec.field).map(|(_, v)| v));
            match kind {
                Some(AceStateValue::Int(_)) => spec.numeric = true,
                _ => {
                    return Err(format!(
                        "input target binds field `{}` which is not a live int state on the \
                         package face",
                        spec.field
                    ))
                }
            }
        }
        #[cfg(windows)]
        let (ac_file_dir, ac_file_mut, ac_file_open) = engine.file_bindings();
        #[cfg(windows)]
        let ac_file_root = node.file_root.clone();
        #[cfg(windows)]
        let ac_file_bindings = (ac_file_root.is_some()
            || ac_file_dir.is_some()
            || ac_file_mut.is_some()
            || ac_file_open.is_some())
        .then(|| AcFileBindings {
            sessions: (0..instances)
                .map(|_| auto_host_runtime::file_session::FileSession::default())
                .collect(),
            root_reply: ac_file_root,
            directory: ac_file_dir,
            mutation: ac_file_mut,
            open: ac_file_open,
        });
        let mut bridge = Self {
            path: entry.to_string(),
            node_name: node.name.clone(),
            engine: Some(BridgeEngine::Package(engine)),
            identities,
            session: None,
            owned_sessions: Vec::new(),
            instances,
            buttons: shape.buttons,
            inputs: shape.inputs,
            pending_texts: VecDeque::new(),
            deferred_snapshot: false,
            text_leaf_count: shape.text_leaf_count,
            last_texts,
            last_states,
            checked_toast_watermark: std::collections::BTreeMap::new(),
            desktop_cmd_watermark: std::collections::BTreeMap::new(),
            field_names,
            dispatch_log: Vec::new(),
            tick_accum_ms: Vec::new(),
            errors: Vec::new(),
            script: Vec::new(),
            awaited_script_actions: VecDeque::new(),
            enqueued_awaited_events: 0,
            tick_no: 0,
            surface: None,
            streams: None,
            stream_routes: Vec::new(),
            view_items: node.view_items,
            widget_initial_bools: node.widget_initial_bools,
            design: None,
            public_assets: None,
            expanded_static: false,
            literal_navigation_menu: node.literal_navigation_menu,
            routes: None,
            route_actions: Default::default(),
            route_button_spans: Vec::new(),
            control_events: 0,
            package_route_handlers: None,
            shortcuts: node.shortcuts,
            actions: node.actions,
            pending_shortcuts: VecDeque::new(),
            route_requests: VecDeque::new(),
            route_activation: None,
            sqlite_bridge: None,
            package_units: ac_units.clone(),
            package_entry: Some(entry.to_string()),
            #[cfg(windows)]
            a2r_overlay: None,
            #[cfg(windows)]
            ac_file_bindings,
            #[cfg(windows)]
            checked_package_view_source: checked,
        };
        #[cfg(windows)]
        if let Some(ac_units) = ac_units {
            if super::ace_ac_guest::engine_selected() {
                bridge.adopt_ac_guest_package(&ac_units, entry, instances)?;
            } else if super::ace_a2r_guest::engine_selected() {
                // Keep the package engine (full view/text projection) and layer
                // the A2R module on top for state/handlers.
                let overlay = super::ace_a2r_guest::A2rGuestEngine::load_package(
                    &ac_units,
                    entry,
                    instances,
                    None,
                    super::ace_a2r_guest::SourceBinding::Require,
                )?;
                bridge.a2r_overlay = Some(overlay);
            }
        }
        Ok(bridge)
    }

    /// PLAN-120：按当前根状态判断动作是否可派发（`enabled_if` 为假或读不到
    /// 字段时为否）。字段按合并根状态匹配：`.store.x` 与 `x` 同义，导入的
    /// store 字段在状态里以 `st_` 前缀出现。
    pub(super) fn action_enabled(&self, handler: &str) -> bool {
        let field = |name: &str| -> Option<super::ace_condition::Value> {
            let name = name.trim_start_matches("store.").trim_start_matches('.');
            // 受检会话的 `last_states` 在装载时为空，读当前真值。
            self.states(0)?
                .iter()
                .find(|(key, _)| {
                    key == name
                        || *key == format!("st_{name}")
                        || key.strip_prefix("st_") == Some(name)
                })
                .and_then(|(_, value)| match value {
                    AceStateValue::Int(value) => Some(super::ace_condition::Value::Int(*value)),
                    AceStateValue::Bool(value) => Some(super::ace_condition::Value::Bool(*value)),
                    AceStateValue::Str(value) => {
                        Some(super::ace_condition::Value::Str(value.clone()))
                    }
                    AceStateValue::F32(_)
                    | AceStateValue::F64(_)
                    | AceStateValue::I64(_)
                    | AceStateValue::U64(_)
                    | AceStateValue::List(_)
                    | AceStateValue::Record(_) => None,
                })
        };
        super::ace_condition::action_enabled(&self.actions, handler, &field)
    }

    pub(super) fn set_source_assets(&mut self, source: &std::path::Path) {
        self.public_assets = widgets::public_assets(source).map(Arc::new);
    }

    pub(super) fn take_route_activation(&mut self) -> Option<(usize, PackageQueuedAction)> {
        self.route_activation.take()
    }

    pub(super) fn restore_route_activation(
        &self,
        instance: usize,
        action: &PackageQueuedAction,
    ) -> bool {
        let Some(session) = self.session else {
            return false;
        };
        let mut host = host().write().unwrap();
        let Some(front) = host.get(session) else {
            return false;
        };
        let Some(frame) = front.package_frame(instance) else {
            return false;
        };
        let Some(focus) = frame
            .queued_action_target(action)
            .and_then(|target| frame.activation_focus(target))
        else {
            return false;
        };
        front.publish_focus(Some(package_view::focus_id(session, instance, &focus)));
        true
    }

    pub(super) fn set_routed_backends(
        &mut self,
        backends: BTreeMap<String, Arc<crate::native_proxy::FileBackendSession>>,
    ) {
        if let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() {
            engine.set_routed_backends(backends);
        }
    }

    pub(super) fn set_routed_store_owner(
        &mut self,
        owner: Option<Arc<ace_av::age_package::live_session::WidgetStoreOwner>>,
    ) {
        if let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() {
            engine.set_routed_store_owner(owner);
        }
    }

    pub(super) fn set_route_controls(&mut self, handlers: RouteHandlers, links: Vec<RouteLink>) {
        if self.has_checked_package_view() {
            self.package_route_handlers = Some(handlers);
            return;
        }
        for (index, button) in self.buttons.iter().enumerate() {
            if let Some(action) = handlers.get(&button.msg) {
                self.route_actions.insert(index, action.clone());
            }
        }
        for link in links {
            self.route_actions
                .insert(self.buttons.len(), RouteAction::literal(link.destination));
            self.buttons.push(ButtonSpec {
                label: link.label,
                msg: "navigate".into(),
                payload: None,
            });
            self.route_button_spans.push(link.span_start);
        }
    }

    pub(super) fn has_checked_package_view(&self) -> bool {
        matches!(&self.engine, Some(BridgeEngine::Package(engine)) if engine.has_checked_view())
    }

    /// Whether this checked package declares `bind { "service:todo" -> ... }`.
    pub fn needs_todo_service(&self) -> bool {
        matches!(self.engine.as_ref(), Some(BridgeEngine::Package(e)) if e.needs_todo_service())
    }

    pub(super) fn uses_checked_package_view_projection(&self) -> bool {
        #[cfg(windows)]
        if self.checked_package_view_source && matches!(self.engine, Some(BridgeEngine::Ac(_))) {
            return true;
        }
        self.has_checked_package_view()
    }

    /// Bind a checked package to a local service before its first mount.
    pub fn install_todo_service(
        &mut self,
        binding: ase_m0::todo_service::ServiceBinding,
        realm: ase_m0::todo_service::RealmId,
    ) -> Result<(), String> {
        let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() else {
            return Err("ace.desktop.todo-binding: expected a checked package".into());
        };
        engine.install_todo_service(binding, realm)
    }

    pub(crate) fn step_todo_service(&mut self) -> StepOutcome {
        let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() else {
            return StepOutcome::Idle;
        };
        for (instance, identity) in self.identities.iter().enumerate() {
            match engine.poll_todo_service(identity) {
                Ok(Some((message, states))) => {
                    return self.publish_package_frame(instance, &message, states);
                }
                Ok(None) => {}
                Err(error) => {
                    self.errors.push(error.clone());
                    return StepOutcome::DispatchRefused(error);
                }
            }
        }
        StepOutcome::Idle
    }

    pub(super) fn initialize_route_page(&mut self) -> Result<(), String> {
        for instance in 0..self.instances {
            match self.dispatch_event(instance, "Init", None) {
                StepOutcome::Dispatched { .. } => {}
                StepOutcome::DispatchRefused(error) | StepOutcome::LaneError(error) => {
                    return Err(error)
                }
                StepOutcome::Idle => return Err("page Init did not dispatch".into()),
            }
        }
        Ok(())
    }

    /// 事件目标清单（声明序；测试/证据消费）。
    pub fn buttons(&self) -> &[ButtonSpec] {
        &self.buttons
    }

    /// B-AV U01：输入目标清单（声明序；目标编号=buttons.len() 起）。
    pub fn inputs(&self) -> &[InputSpec] {
        &self.inputs
    }

    /// B-AV U01：文本输入事件注入（真实键入与脚本同一边界）——provider
    /// 队列取 (instance, target) 码、桥面 FIFO 配对键入全文。
    pub fn inject_text(&mut self, instance: usize, target: usize, text: &str) {
        self.queue_text(instance, target, text, false);
    }

    fn queue_text(&mut self, instance: usize, target: usize, text: &str, scripted: bool) {
        if let Some(session) = self.session {
            queue_session_event(session, instance, target, scripted);
        }
        self.pending_texts
            .push_back((instance, target, text.to_string()));
    }

    /// open：AV `ui_open` → session；就位显示模型并提交文本叶与状态初值
    /// （FFI 实效果——UI 创建/提交效果经 provider 车道承载）。
    pub fn open(&mut self) -> Result<i32, String> {
        self.require_closed_lane()?;
        if let Some(routes) = self.routes.as_mut() {
            let owner = routes.begin_store_mount();
            self.set_routed_store_owner(Some(owner));
        }
        let shell = match self.open_lane(false) {
            Ok(shell) => shell,
            Err(error) => {
                if let Some(routes) = self.routes.as_mut() {
                    let _ = routes.close();
                    self.set_routed_store_owner(None);
                }
                return Err(error);
            }
        };
        if let Some(routes) = self.routes.as_mut() {
            if let Some(BridgeEngine::Package(engine)) = self.engine.as_ref() {
                routes.set_backends(engine.app_backends());
            }
            let result = routes.navigate(RouteNavigation::Push("/".to_string()), self.instances);
            select_host_session(shell);
            if let Err(error) = result {
                let _ = self.close_for_shutdown();
                return Err(error);
            }
            self.refresh_routed_store_frames();
        }
        Ok(shell)
    }

    /// Open a fresh session with file access supplied by the trusted window host.
    pub fn open_with_file_access(
        &mut self,
        root: &std::path::Path,
        writes: auto_host_runtime::file_session::FileWritePermissions,
    ) -> Result<i32, String> {
        let session = self.open()?;
        for instance in 0..self.instances {
            let grant = match self.engine.as_mut() {
                #[cfg(windows)]
                Some(BridgeEngine::Ac(engine)) => {
                    if engine.needs_host() {
                        engine.host_grant_file_writes(&format!("i{instance}"), root, writes)?;
                    }
                    if let Some(bindings) = self.ac_file_bindings.as_mut() {
                        let slot = bindings
                            .sessions
                            .get(instance)
                            .ok_or("ace.desktop.file-session: unknown instance")?;
                        slot.grant(root, writes).map_err(|error| error.to_string())?;
                        if let Some(reply) = bindings.root_reply.clone() {
                            let canonical = std::fs::canonicalize(root)
                                .unwrap_or_else(|_| root.to_path_buf())
                                .to_string_lossy()
                                .into_owned();
                            let _ = self.dispatch_event(
                                instance,
                                &reply,
                                Some(&[AceStateValue::Str(canonical)]),
                            );
                        }
                        self.pump_ac_file_bindings(instance);
                        Ok(())
                    } else if engine.needs_host() {
                        Ok(())
                    } else {
                        Err("ace.desktop.file-session: no checked file binding on AC widget".into())
                    }
                }
                _ => self.grant_file_access(instance, root, writes),
            };
            if let Err(error) = grant {
                let _ = self.close_for_shutdown();
                return Err(format!("ace.desktop.file-grant: {error}"));
            }
        }
        Ok(session)
    }

    /// Open the frame layout and defer its values until a fresh event arrives.
    pub(crate) fn open_awaiting_event(&mut self) -> Result<i32, String> {
        self.require_closed_lane()?;
        self.open_lane(true)
    }

    fn require_closed_lane(&self) -> Result<(), String> {
        if let Some(session) = self.session {
            return Err(format!(
                "ace.desktop.session-already-open: session {session} is still open"
            ));
        }
        Ok(())
    }

    fn open_lane(&mut self, deferred_snapshot: bool) -> Result<i32, String> {
        if !self.is_aace_aav() {
            install_ui980_lane()?;
        }
        let (frames, mounted_here) = self.mount_package_views()?;
        let mut initial_navigation = VecDeque::new();
        if mounted_here && self.package_route_handlers.is_some() {
            initial_navigation.extend(
                frames
                    .iter()
                    .flat_map(|frame| frame.navigation_requests.iter().map(route_navigation)),
            );
        }
        let session = match self.lane_open() {
            Ok(session) => session,
            Err(error) => {
                if mounted_here {
                    self.release_package_views();
                }
                return Err(error);
            }
        };
        if session < 1 {
            if mounted_here {
                self.release_package_views();
            }
            return Err(format!("ui_open refused: {session}"));
        }
        self.session = Some(session);
        if !self.owned_sessions.contains(&session) {
            self.owned_sessions.push(session);
        }
        self.deferred_snapshot = deferred_snapshot;
        {
            let mut h = host().write().unwrap();
            if let Some(s) = h.get(session) {
                let instances = s.instances;
                s.texts = vec![vec![String::new(); self.text_leaf_count]; instances];
                s.states = self
                    .last_states
                    .iter()
                    .map(|row| {
                        row.iter()
                            .map(|(n, v)| {
                                let value = if deferred_snapshot {
                                    String::new()
                                } else {
                                    state_display(v)
                                };
                                (n.clone(), value)
                            })
                            .collect()
                    })
                    .collect();
                // PLAN-104：可见性按各实例状态在开窗时求值（叶序与 texts 一致）。
                // PLAN-024：纯 ABC 字节码挂载无 AST `view_items`，可见性按文本叶数默认全可见。
                s.visibility = self
                    .last_states
                    .iter()
                    .map(|row| {
                        let mut vis = Vec::new();
                        if self.view_items.is_empty() && self.text_leaf_count > 0 {
                            vis.resize(self.text_leaf_count, true);
                        } else {
                            mark_leaf_visibility(&self.view_items, row, true, &mut vis)
                                .unwrap_or_default();
                        }
                        vis
                    })
                    .collect();
                s.buttons = self
                    .buttons
                    .iter()
                    .map(|b| (b.label.clone(), b.msg.clone()))
                    .collect();
                // PLAN-104：元素 label 展示行（元素标签不是 text 叶）。
                s.labels = self
                    .last_states
                    .iter()
                    .map(|row| {
                        let mut labels = Vec::new();
                        collect_element_labels(&self.view_items, row, &mut labels);
                        labels
                    })
                    .collect();
                s.inputs = self
                    .inputs
                    .iter()
                    .map(|i| (i.field.clone(), i.numeric))
                    .collect();
                let focus = frames
                    .iter()
                    .enumerate()
                    .rev()
                    .find_map(|(instance, frame)| {
                        frame
                            .focus_target()
                            .map(|target| package_view::focus_id(session, instance, target))
                    });
                s.package_frames = frames;
                s.recent_package_frames = vec![VecDeque::new(); s.package_frames.len()];
                if !s.package_frames.is_empty() {
                    s.package_images = Some(Arc::new(package_images::PackageImages::new(
                        self.public_assets.clone(),
                    )));
                }
                s.publish_focus(focus);
                // PLAN-131：带 authored 按钮的预览页也走控件视图——按钮在控件树里
                // 按 `button_targets` 派发，不再退回文本转储。
                let flat_widget_view = !self.view_items.is_empty()
                    && s.package_frames.is_empty()
                    && self.inputs.is_empty()
                    && (widgets::contains_media(&self.view_items)
                        // 纯文本/布局页（无媒体）同样走控件视图：样式由适配器投影，
                        // 不再退回逐行文本转储。
                        || unsupported_widget_condition(&self.view_items, false).is_none());
                // Literal menu pages use the native widget adapter for focus and
                // disclosure, with their checked package session still mounted.
                if self.routes.is_none() && (self.literal_navigation_menu || flat_widget_view) {
                    let mut shape = ViewShape::default();
                    project_view_shape(&self.view_items, &mut shape, false, &mut 0)
                        .expect("view shape was checked during load");
                    let bindings = Arc::new(
                        shape
                            .button_spans
                            .into_iter()
                            .chain(self.route_button_spans.iter().copied())
                            .enumerate()
                            .map(|(target, span)| (span, target))
                            .collect(),
                    );
                    s.widget_tree = Some(self.view_items.clone().into());
                    s.widget_instances = vec![
                        widgets::State::new(self.widget_initial_bools.clone())
                            .bind_buttons(bindings)
                            .with_public_assets(self.public_assets.clone());
                        instances
                    ];
                    s.widget_values = self
                        .last_states
                        .iter()
                        .map(|row| Arc::from(row.as_slice()))
                        .collect();
                }
            }
        }
        if !deferred_snapshot {
            if let Err(error) = self.apply_initial_snapshot() {
                let _ = self.close_lane(mounted_here);
                return Err(error);
            }
        }
        if let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() {
            engine.start_timers(std::time::Instant::now());
        }
        self.route_requests.append(&mut initial_navigation);
        Ok(session)
    }

    fn mount_package_views(&mut self) -> Result<(Vec<Arc<PackageFrame>>, bool), String> {
        let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() else {
            return Ok((Vec::new(), false));
        };
        if !engine.has_checked_view() {
            return Ok((Vec::new(), false));
        }
        let retained = self
            .identities
            .iter()
            .filter_map(|id| engine.package_frame(id))
            .collect::<Vec<_>>();
        if !retained.is_empty() {
            if retained.len() != self.identities.len() {
                return Err("checked package has an incomplete retained mount".into());
            }
            return Ok((retained, false));
        }
        let mut frames = Vec::new();
        for id in &self.identities {
            if let Err(error) = engine.mount(id, Vec::new()) {
                for mounted in &self.identities[..frames.len()] {
                    engine.unmount(mounted);
                }
                return Err(error);
            }
            frames.push(engine.package_frame(id).expect("mounted package frame"));
        }
        Ok((frames, true))
    }

    fn release_package_views(&mut self) {
        if let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() {
            if engine.has_checked_view() {
                for id in &self.identities {
                    engine.unmount(id);
                }
            }
        }
    }

    fn apply_initial_snapshot(&self) -> Result<(), String> {
        if let Some(session) = self.session {
            select_host_session(session);
        }
        // 文本叶（AV 真值）逐实例逐叶提交（view 即载荷，显式句柄）。
        for i in 0..self.instances {
            for leaf in 0..self.text_leaf_count {
                let text = self
                    .last_texts
                    .get(i)
                    .and_then(|row| row.get(leaf))
                    .map_or("", String::as_str);
                let rc = self.lane_apply_text(text, i * 1000 + leaf)?;
                if rc != ui980_status::OK {
                    return Err(format!("initial text apply leaf {leaf} refused: {rc}"));
                }
            }
        }
        // 状态初值提交（每实例每字段；int/bool 走当前 session 热路径）。
        for (i, row) in self.last_states.iter().enumerate() {
            for (slot, (_, v)) in row.iter().enumerate() {
                self.apply_value(i, slot, v)?;
            }
        }
        Ok(())
    }

    fn apply_value(
        &self,
        instance: usize,
        slot: usize,
        value: &AceStateValue,
    ) -> Result<(), String> {
        let packed = instance * 1000 + slot;
        let (rc, body) = match value {
            AceStateValue::Int(v) => (
                self.lane_apply_int(packed, *v)?,
                format!("ui_apply_int(\"apply-int\", {packed}, {v})"),
            ),
            AceStateValue::Bool(v) => (
                // 0/1 标量（provider 面也是 i32；见上方 provider 声明注释）。
                self.lane_apply_bool(packed, *v)?,
                format!("ui_apply_bool(\"apply-bool\", {packed}, {})", *v as i32),
            ),
            AceStateValue::Str(v) => (
                self.lane_apply_str(packed, v)?,
                format!("ui_apply_str({}, {packed}, 0)", escape(v)),
            ),
            // PLAN-1167: lists and record elements are state, not provider
            // scalars — the provider display channel has neither form.
            AceStateValue::List(_) | AceStateValue::Record(_) => return Ok(()),
            // PLAN-981 F32 消费同窗：呈现=Rust f32 Display（可往返、与地区无关）；
            // 宿主显示模型只有 str 车道，故 F32 以格式化串提交（值语义仍在引擎）。
            AceStateValue::F32(v) => {
                let s = format!("{v}");
                (
                    self.lane_apply_str(packed, &s)?,
                    format!("ui_apply_str({}, {packed}, 0)", escape(&s)),
                )
            }
            // PLAN-131 T-18：f64 同走显示车道（宿主显示模型只有 str 车道），
            // 值语义仍在引擎里按 f64 执行。
            AceStateValue::F64(v) => {
                let s = format!("{v}");
                (
                    self.lane_apply_str(packed, &s)?,
                    format!("ui_apply_str({}, {packed}, 0)", escape(&s)),
                )
            }
            AceStateValue::I64(v) => {
                let s = format!("{v}");
                (
                    self.lane_apply_str(packed, &s)?,
                    format!("ui_apply_str({}, {packed}, 0)", escape(&s)),
                )
            }
            AceStateValue::U64(v) => {
                let s = format!("{v}");
                (
                    self.lane_apply_str(packed, &s)?,
                    format!("ui_apply_str({}, {packed}, 0)", escape(&s)),
                )
            }
        };
        if rc != ui980_status::OK {
            return Err(format!("apply `{body}` refused: {rc}"));
        }
        if let (Some(id), Ok(mut host)) = (self.session, host().write()) {
            if let Some(row) = host
                .get(id)
                .and_then(|session| session.widget_values.get_mut(instance))
            {
                if let Some((_, published)) = Arc::make_mut(row).get_mut(slot) {
                    *published = value.clone();
                }
            }
        }
        Ok(())
    }

    /// 受控事件步：注入到期脚本 → AV poll → AV 重放 dispatch → 差量 apply。
    pub fn step(&mut self) -> StepOutcome {
        UI_STEP_ENTERED.fetch_add(1, Ordering::Relaxed);
        if self.tick_no == 0 {
            self.surface = surface_client::SurfaceClient::connect();
        }
        if let Some(body) = self.surface.as_ref().and_then(|s| s.receive()) {
            self.dispatch_typed(0, "HostSnapshot", &[AceStateValue::Str(body)]);
        }
        // LAUNCHER-005 / PLAN-006: `id\tstatus\tdetail[\tseq]` -> `LaunchResult("id|status|detail[|seq]")`.
        while let Some(payload) = self.surface.as_ref().and_then(|s| s.receive_receipt()) {
            self.dispatch_typed(0, "LaunchResult", &[AceStateValue::Str(payload)]);
        }
        let outcome = self.step_inner();
        UI_STEP_EXITED.fetch_add(1, Ordering::Relaxed);
        outcome
    }

    fn step_inner(&mut self) -> StepOutcome {
        self.tick_no += 1;
        self.run_due_script();
        // PLAN-110（Q8）：取一条已到达的流事件；它占用这一步的派发位。
        if let Some(outcome) = self.pump_streams() {
            return outcome;
        }
        // PLAN-108（T-03c M2）：收取在途 Http 派发（不阻塞）；完成/迟到
        // 落账或丢弃（世代核对——卸载后迟到结果隔离）。
        if let Some(BridgeEngine::Component(engine)) = self.engine.as_mut() {
            // PLAN-1134（T-02）：每拍先续一段已让出的长计算，再收 Http 完成
            // ——两者同一结算面（让出点零提交，完成才 diff/apply）。
            let completions = engine
                .pump_slice_completions()
                .into_iter()
                .chain(engine.poll_http_completions());
            let mut completions: Vec<_> = completions.collect();
            completions.sort_by_key(|completion| completion.generation);
            for completion in completions {
                let Some(instance) = self
                    .identities
                    .iter()
                    .position(|id| id == &completion.identity)
                else {
                    continue;
                };
                match completion.result {
                    Ok(states) => {
                        let snapshot: Vec<(String, String)> = states
                            .iter()
                            .map(|(n, v)| (n.clone(), state_display(v)))
                            .collect();
                        self.dispatch_log
                            .push((instance, completion.msg.clone(), snapshot));
                        let _ = self.diff_and_apply(instance, &states);
                    }
                    Err(reason) => {
                        // 迟到丢弃 / worker 失败：具名记录（取消与迟到隔离面）。
                        self.dispatch_log
                            .push((instance, completion.msg.clone(), Vec::new()));
                        self.errors
                            .push(format!("http completion dropped: {reason}"));
                    }
                }
            }
        }
        #[cfg(windows)]
        self.step_ac_host();
        self.step_component_ticks();
        let shell_outcome = self.step_lane();
        let Some(routes) = self.routes.as_mut() else {
            return shell_outcome;
        };
        let Some(shell_session) = self.session else {
            return shell_outcome;
        };
        let (outcome, actions) = if !self.route_requests.is_empty() {
            (shell_outcome, std::mem::take(&mut self.route_requests))
        } else if let (StepOutcome::Idle, Some(page)) = (&shell_outcome, routes.page_mut()) {
            if let Some(session) = page.session {
                select_host_session(session);
            }
            let outcome = page.step_lane();
            (outcome, std::mem::take(&mut page.route_requests))
        } else {
            (shell_outcome, VecDeque::new())
        };
        let result = actions
            .into_iter()
            .try_for_each(|action| routes.navigate(action, self.instances));
        if let Some(page) = routes.page_mut() {
            page.refresh_routed_store_frames();
        }
        select_host_session(shell_session);
        if let Err(error) = result {
            self.errors.push(error.clone());
            return StepOutcome::LaneError(error);
        }
        self.refresh_routed_store_frames();
        outcome
    }

    /// PLAN-1172: offer the AC arm its host services. A module is adopted
    /// (and its `init` runs) inside its `load*`, so the offer is staged on
    /// this thread and the next AC adoption takes it; one already adopted
    /// and not yet initialized cannot take one. Checked before any handler:
    /// a service the module calls but the host neither serves, signs or
    /// granted is a named refusal of the load.
    #[cfg(windows)]
    pub fn stage_ac_host(provider: Box<dyn super::ace_ac_host::AcHostProvider>, grants: &[String]) {
        STAGED_AC_HOST.with(|slot| {
            *slot.borrow_mut() = Some((provider, grants.to_vec()));
        });
    }

    /// PLAN-1172: revoke the AC arm's host services (one instance, or all).
    /// In-flight dispatches are dropped; later calls are refused by name.
    pub fn revoke_ac_host(&mut self, instance: Option<usize>) -> Result<usize, String> {
        match self.engine.as_mut() {
            #[cfg(windows)]
            Some(BridgeEngine::Ac(engine)) => {
                let identity = instance.map(|index| format!("i{index}"));
                engine.revoke_host_services(identity.as_deref())
            }
            _ => Ok(0),
        }
    }

    /// PLAN-1172: let the AC instance read files below `root` (the checked
    /// file grant of the AV arm); writes and revocation follow the same way.
    pub fn grant_ac_file_read(
        &mut self,
        instance: usize,
        root: &std::path::Path,
    ) -> Result<(), String> {
        match self.engine.as_mut() {
            #[cfg(windows)]
            Some(BridgeEngine::Ac(engine)) => {
                engine.host_grant_file_read(&format!("i{instance}"), root)
            }
            _ => Err("ace.desktop: no AC engine".to_string()),
        }
    }

    pub fn grant_ac_file_writes(
        &mut self,
        instance: usize,
        root: &std::path::Path,
        writes: auto_host_runtime::file_session::FileWritePermissions,
    ) -> Result<(), String> {
        match self.engine.as_mut() {
            #[cfg(windows)]
            Some(BridgeEngine::Ac(engine)) => {
                engine.host_grant_file_writes(&format!("i{instance}"), root, writes)
            }
            _ => Err("ace.desktop: no AC engine".to_string()),
        }
    }

    pub fn revoke_ac_file(&mut self, instance: usize) -> Result<(), String> {
        match self.engine.as_mut() {
            #[cfg(windows)]
            Some(BridgeEngine::Ac(engine)) => engine.host_revoke_file(&format!("i{instance}")),
            _ => Err("ace.desktop: no AC engine".to_string()),
        }
    }

    /// Restore them for one instance.
    pub fn grant_ac_host(&mut self, instance: usize) -> Result<(), String> {
        match self.engine.as_mut() {
            #[cfg(windows)]
            Some(BridgeEngine::Ac(engine)) => engine.grant_host_services(&format!("i{instance}")),
            _ => Ok(()),
        }
    }

    /// The staged offer, taken by the next AC adoption.
    #[cfg(windows)]
    fn take_staged_ac_host() -> Option<(Box<dyn super::ace_ac_host::AcHostProvider>, Vec<String>)> {
        STAGED_AC_HOST.with(|slot| slot.borrow_mut().take())
    }
}

#[cfg(windows)]
thread_local! {
    /// PLAN-1172: the host services offered to the next AC adoption.
    static STAGED_AC_HOST: std::cell::RefCell<
        Option<(Box<dyn super::ace_ac_host::AcHostProvider>, Vec<String>)>,
    > = const { std::cell::RefCell::new(None) };
}

impl NodeDesktopBridge {
    /// PLAN-1172: settle the AC arm's host jobs and replay what is ready.
    /// A commit publishes exactly as a direct dispatch does; a failure is
    /// recorded by name. A late result has no journal to land in.
    #[cfg(windows)]
    fn step_ac_host(&mut self) {
        let (completions, failures) = match self.engine.as_mut() {
            #[cfg(windows)]
            Some(BridgeEngine::Ac(engine)) => engine.poll_host(),
            _ => return,
        };
        for failure in failures {
            let Some(instance) = self
                .identities
                .iter()
                .position(|id| id == &failure.identity)
            else {
                continue;
            };
            self.dispatch_log
                .push((instance, failure.msg.clone(), Vec::new()));
            self.errors.push(failure.error);
        }
        for completion in completions {
            let Some(instance) = self
                .identities
                .iter()
                .position(|id| id == &completion.identity)
            else {
                continue;
            };
            let snapshot: Vec<(String, String)> = completion
                .states
                .iter()
                .map(|(n, v)| (n.clone(), state_display(v)))
                .collect();
            self.dispatch_log
                .push((instance, completion.msg.clone(), snapshot));
            if let Err(e) = self.refresh_texts(instance, completion.texts) {
                self.errors.push(format!("text refresh: {e}"));
            }
            let _ = self.diff_and_apply(instance, &completion.states);
        }
    }

    /// PLAN-108：组件面 Tick 合成——程序含 `.Tick`+`interval` 时按间隔
    /// （250ms 语义）派发 Tick；挂起期照常（M3 park/resume：非 http 派发
    /// 同步提交）——032 探针的挂起期可交互见证面。
    fn step_component_ticks(&mut self) {
        // PLAN-1167 D-1167-05: both component lanes tick — the AC engine
        // answers the same interval and live set, and its Tick handler is a
        // real `acmod.call` entry.
        let (interval, lives) = match self.engine.as_ref() {
            Some(BridgeEngine::Component(e)) => (e.tick_interval_ms(), e.live_identities()),
            #[cfg(windows)]
            Some(BridgeEngine::Ac(e)) => (e.tick_interval_ms(), e.live_identities()),
            _ => (None, Vec::new()),
        };
        let Some(interval) = interval else { return };
        let live: Vec<usize> = lives
            .iter()
            .filter_map(|id| self.identities.iter().position(|x| x == id))
            .collect();
        // The AC Tick entry carries the AV component payload (`int`, the
        // host's tick ordinal); the AV arm synthesizes it inside the session.
        #[cfg(windows)]
        let tick_args_owned;
        #[cfg(windows)]
        let tick_args: Option<&[AceStateValue]> = match self.engine.as_ref() {
            // PLAN-1172: only when the Tick handler's frame takes it — a
            // payload-less handler refused every tick before.
            #[cfg(windows)]
            Some(BridgeEngine::Ac(engine)) if engine.handler_takes_payload("Tick") => {
                tick_args_owned = [AceStateValue::Int(0)];
                Some(&tick_args_owned[..])
            }
            _ => None,
        };
        #[cfg(not(windows))]
        let tick_args = None;
        for instance in live {
            // 宿主会话须已挂该实例的 widget 面（close 后/reopen 重发布前的
            // 窗口跳过——对新会话发 apply 会 SESSION_CLOSED/-2 噪音）。
            // close→reopen 窗口跳过（宿主会话已关；对新会话的 apply 会
            // SESSION_CLOSED 噪音）。post-reopen 的 provider 侧重绑缺口
            // 见 PLAN-108 §9 已知项（显示层，模型语义不受影响）。
            let mounted = self.session.is_some_and(|session| {
                host().read().is_ok_and(|host| {
                    host.sessions
                        .iter()
                        .find(|s| s.id == session)
                        .is_some_and(|s| !s.closed)
                })
            });
            if !mounted {
                continue;
            }
            while self.tick_accum_ms.len() <= instance {
                self.tick_accum_ms.push(0);
            }
            let acc = &mut self.tick_accum_ms[instance];
            *acc += 20;
            if *acc >= interval {
                *acc = 0;
                self.dispatch_event(instance, "Tick", tick_args);
            }
        }
    }

    fn step_lane(&mut self) -> StepOutcome {
        let Some(session) = self.session else {
            return StepOutcome::Idle;
        };
        select_host_session(session);
        if self.has_checked_package_view() {
            return self.step_package_lane(session);
        }
        if let Some(message) = self.pending_shortcuts.pop_front() {
            return self.dispatch_event(0, &message, None);
        }
        let code = match self.lane_poll_event(session) {
            Ok(c) => c,
            Err(e) => {
                self.errors.push(e);
                return StepOutcome::LaneError("poll failed".into());
            }
        };
        if code == 0 {
            return StepOutcome::Idle;
        }
        if code < 0 {
            let msg = format!("ui_poll_event refused: {code}");
            self.errors.push(msg.clone());
            return StepOutcome::LaneError(msg);
        }
        let instance = (code / 1000) as usize - 1;
        let target = (code % 1000) as usize - 1;
        if let Some(action) = self.route_actions.get(&target) {
            let Some(state) = self.last_states.get(instance) else {
                return StepOutcome::DispatchRefused(format!(
                    "ace.route.event: unknown instance {instance}"
                ));
            };
            return match action.native(state) {
                Ok(navigation) => {
                    self.route_requests.push_back(navigation);
                    StepOutcome::Idle
                }
                Err(error) => StepOutcome::DispatchRefused(error),
            };
        }
        // B-AV U01：目标编号统一解析——buttons 段（0..buttons.len()）走
        // unit 点击；inputs 段（buttons.len() 起）走 typed 键入（载荷=桥面
        // FIFO 配对的键入全文；int 绑定桥面解析，非数值=非法输入具名拒零
        // 效果）。先解析全部 owned 数据再借引擎，避免借用交叠。
        enum Plan {
            Unit {
                msg: String,
            },
            Typed {
                msg: String,
                args: Vec<AceStateValue>,
            },
        }
        let plan = if let Some(button) = self.buttons.get(target) {
            let msg = button.msg.clone();
            match &button.payload {
                Some(payload) => {
                    let Some(state) = self.last_states.get(instance) else {
                        return StepOutcome::DispatchRefused(format!(
                            "unknown instance {instance}"
                        ));
                    };
                    match payload
                        .iter()
                        .map(|arg| arg.read(state))
                        .collect::<Result<_, _>>()
                    {
                        Ok(args) => Plan::Typed { msg, args },
                        Err(error) => return StepOutcome::DispatchRefused(error),
                    }
                }
                None => Plan::Unit { msg },
            }
        } else {
            let Some(spec) = target
                .checked_sub(self.buttons.len())
                .and_then(|i| self.inputs.get(i))
                .cloned()
            else {
                let msg = format!("event target {target} has no button/input binding");
                self.errors.push(msg.clone());
                return StepOutcome::LaneError(msg);
            };
            // 配对取文：与 push 同序 FIFO（同 (instance, target) 多次键入
            // 依序消费；无配对文本=协议断裂，具名拒）。
            let pos = self
                .pending_texts
                .iter()
                .position(|(i, t, _)| *i == instance && *t == target);
            let Some(pos) = pos else {
                let msg = format!("input event target {target} has no paired typed text");
                self.errors.push(msg.clone());
                return StepOutcome::LaneError(msg);
            };
            let (_, _, text) = self.pending_texts.remove(pos).unwrap();
            // PLAN-131 T-22：入口 lambda 输入——键入文本按**绑定字段的类型**解析后
            // 作为载荷送达（隐藏 handler 先把它写进字段再跑 lambda 体）。解析失败是
            // 具名拒绝，字段与事件状态都不变。带名消息的输入保持原规则（复审 S2）。
            let entry_lambda = spec
                .msg
                .starts_with(ace_core::source::age_component::VIEW_LAMBDA_MSG_PREFIX);
            let field_kind = self
                .last_states
                .first()
                .and_then(|row| row.iter().find(|(n, _)| *n == spec.field))
                .map(|(_, v)| v.clone())
                .filter(|_| entry_lambda);
            let refuse = |this: &mut Self, what: &str| {
                let msg = format!("invalid {what} input for `{}`: {text:?}", spec.field);
                this.errors.push(msg.clone());
                StepOutcome::DispatchRefused(msg)
            };
            let arg = if let Some(kind) = field_kind {
                match kind {
                    AceStateValue::F64(_) => match text.trim().parse::<f64>() {
                        Ok(v) if v.is_finite() => AceStateValue::F64(v),
                        _ => return refuse(self, "numeric"),
                    },
                    AceStateValue::F32(_) => match text.trim().parse::<f32>() {
                        Ok(v) if v.is_finite() => AceStateValue::F32(v),
                        _ => return refuse(self, "numeric"),
                    },
                    AceStateValue::Bool(_) => match text.trim() {
                        "true" | "1" => AceStateValue::Bool(true),
                        "false" | "0" => AceStateValue::Bool(false),
                        _ => return refuse(self, "boolean"),
                    },
                    _ => AceStateValue::Str(text),
                }
            } else if spec.numeric {
                match text.trim().parse::<i32>() {
                    Ok(v) => AceStateValue::Int(v),
                    Err(_) => {
                        let msg = format!("invalid numeric input for `{}`: {text:?}", spec.field);
                        self.errors.push(msg.clone());
                        return StepOutcome::DispatchRefused(msg);
                    }
                }
            } else {
                AceStateValue::Str(text)
            };
            Plan::Typed {
                msg: spec.msg,
                args: vec![arg],
            }
        };
        match plan {
            Plan::Unit { msg } => self.dispatch_event(instance, &msg, None),
            Plan::Typed { msg, args } => self.dispatch_event(instance, &msg, Some(&args)),
        }
    }

    fn step_package_lane(&mut self, session: i32) -> StepOutcome {
        let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() else {
            unreachable!("package lane has a package engine");
        };
        // PLAN-1134（T-02，D-1134-03）：实例 owner 的结果先回写——在途期间提交的
        // 独立输入在这里提前出帧；失败/超时/取消进错误面（终态已入包车道台账）。
        // 已退出的 owner 先回收：最后一帧发布时该实例即不再在途。
        loop {
            for instance in engine.reap_http_owners() {
                set_package_worker_pending(self.session, instance, false);
            }
            let Some((instance, message, terminal, result)) = engine.poll_http_progress() else {
                break;
            };
            // 实例已换代/卸载的迟到帧不再发布（台账已记 `Closed`）。
            if terminal == EventTerminal::Closed {
                continue;
            }
            // PLAN-110：该次更新可能夹带子→父根转发，统一重放（master 侧语义，
            // 与 owner 的提前出帧并存：转发重放优先发布它自己的终态）。
            let replay = engine.replay_root_forwards(instance);
            self.errors.extend(replay.errors);
            if replay.replayed > 0 && result.is_ok() {
                return match replay.states {
                    Some(states) => self.publish_package_frame(instance, &message, states),
                    None => StepOutcome::Idle,
                };
            }
            return match result {
                Ok(states) => self.publish_package_frame(instance, &message, states),
                Err(error) => {
                    self.errors.push(error.clone());
                    StepOutcome::DispatchRefused(error)
                }
            };
        }
        // 实例 owner 在途期间同实例的事件入队、由 owner 在挂起段之间执行（超限
        // `Overloaded`，均入台账），所以这里不再按在途状态拦输入。
        let ready = |_: usize| true;
        if ready(0) {
            if let Some(message) = self.pending_shortcuts.pop_front() {
                return self.dispatch_typed(0, &message, &[]);
            }
        }
        let Some((instance, revision, taken)) = ({
            let mut host = host().write().unwrap();
            host.get(session).and_then(|front| {
                if let Some(position) = front
                    .package_events
                    .iter()
                    .position(|event| ready(event.instance))
                {
                    let event = front
                        .package_events
                        .remove(position)
                        .expect("ready package event");
                    front.polled += 1;
                    if event.origin == PackageEventOrigin::Script {
                        front.consumed_events += 1;
                    }
                    let frame = front.package_frame(event.instance);
                    let taken = match (event.typed, event.media, event.payload) {
                        // A typed event is not bound to a target of the frame.
                        (Some((message, args)), _, _) => {
                            frame.map(|_| Taken::Typed { message, args })
                        }
                        // A media report follows its binding across revisions.
                        (None, Some(media), payload) => frame.and_then(|frame| {
                            media
                                .target(frame)
                                .map(|target| Taken::Media { target, payload })
                        }),
                        (None, None, _) => frame.and_then(|frame| {
                            // A scripted click is checked against the events of the frame, so
                            // a frame that only moved the model on (a media report) does not
                            // retire it. Other events use the normal queued-action validation.
                            let target = if frame.revision == event.revision
                                || (event.origin == PackageEventOrigin::Script
                                    && matches!(&event.input, PackageEventInput::Activation)
                                    && frame.structure() == event.structure)
                            {
                                event.target
                            } else {
                                frame.queued_action_target(event.action.as_ref()?)?
                            };
                            Some(Taken::Frame {
                                target,
                                input: event.input,
                            })
                        }),
                    };
                    let Some(taken) = taken else {
                        front.stale_rejected += 1;
                        return None;
                    };
                    let revision = frame?.revision;
                    if event.origin == PackageEventOrigin::AwaitedScript {
                        front.taken_awaited_events += 1;
                    }
                    return Some((event.instance, revision, taken));
                }
                let first = front
                    .package_focus_notices
                    .iter()
                    .position(|(instance, _, _)| ready(*instance));
                let Some(first) = first else {
                    let (instance, revision, target) =
                        front
                            .package_images
                            .as_ref()?
                            .next_event(|instance, notice| {
                                if !ready(instance) {
                                    return None;
                                }
                                let frame = front.package_frame(instance)?;
                                frame
                                    .queued_action_target(notice)
                                    .map(|target| (frame.revision, target))
                            })?;
                    front.polled += 1;
                    return Some((
                        instance,
                        revision,
                        Taken::Frame {
                            target,
                            input: PackageEventInput::Activation,
                        },
                    ));
                };
                let (instance, revision, _) = &front.package_focus_notices[first];
                let position = front
                    .package_focus_notices
                    .iter()
                    .skip(first)
                    .take_while(|(root, frame, _)| root == instance && frame == revision)
                    .position(|(_, _, notice)| !notice.gained())
                    .map_or(first, |offset| first + offset);
                let (instance, _, notice) = front.package_focus_notices.remove(position)?;
                front.polled += 1;
                let target = front.package_frame(instance).and_then(|frame| {
                    frame.focus_notice_target(&notice).map(|target| {
                        (
                            instance,
                            frame.revision,
                            Taken::Frame {
                                target,
                                input: PackageEventInput::Activation,
                            },
                        )
                    })
                });
                if target.is_none() {
                    front.stale_rejected += 1;
                }
                target
            })
        }) else {
            return self.step_package_timers();
        };
        let id = &self.identities[instance];
        let (target, input) = match taken {
            Taken::Typed { message, args } => {
                return self.dispatch_event(instance, &message, Some(&args));
            }
            Taken::Media { target, payload } => {
                return match engine.dispatch_media(id, revision, target, payload) {
                    Ok((message, DispatchOutcome::Delivered(states))) => {
                        self.publish_package_frame(instance, &message, states)
                    }
                    Ok((_, DispatchOutcome::InFlight)) => {
                        self.set_package_worker_pending(instance, true);
                        StepOutcome::Idle
                    }
                    Ok((_, DispatchOutcome::Dropped(reason))) => {
                        StepOutcome::DispatchRefused(format!("{reason:?}"))
                    }
                    Err(error) => {
                        self.errors.push(error.clone());
                        StepOutcome::DispatchRefused(error)
                    }
                };
            }
            Taken::Frame { target, input } => (target, input),
        };
        if let Some(frame) = engine.package_frame(id) {
            if self.package_route_handlers.is_some()
                && matches!(input, PackageEventInput::Activation)
            {
                self.route_activation =
                    frame.queued_action(target).map(|action| (instance, action));
            }
            if let Some(path) = frame.navigation_target(target) {
                if self.package_route_handlers.is_some() {
                    self.route_requests
                        .push_back(RouteNavigation::Push(path.to_owned()));
                }
                return StepOutcome::Idle;
            }
            if let Some(action) = frame
                .action_message(target)
                .and_then(|message| self.package_route_handlers.as_ref()?.get(message))
            {
                return match action.native(frame.model_values()) {
                    Ok(navigation) => {
                        self.route_requests.push_back(navigation);
                        StepOutcome::Idle
                    }
                    Err(error) => StepOutcome::DispatchRefused(error),
                };
            }
        }
        #[cfg(windows)]
        if matches!(input, PackageEventInput::Activation) {
            if let Some((message, action)) = engine.root_guest_action(id, revision, target) {
                if self
                    .a2r_overlay
                    .as_ref()
                    .is_some_and(|overlay| overlay.has_handler(message))
                {
                    let message = message.to_owned();
                    return match input.arguments(action) {
                        Ok(args) => self.dispatch_event(instance, &message, Some(&args)),
                        Err(error) => StepOutcome::DispatchRefused(error),
                    };
                }
            }
        }
        match engine.dispatch_frame(id, revision, target, input) {
            Ok((message, DispatchOutcome::Delivered(states))) => {
                self.publish_package_frame(instance, &message, states)
            }
            Ok((_, DispatchOutcome::InFlight)) => {
                self.set_package_worker_pending(instance, true);
                StepOutcome::Idle
            }
            Ok((_, DispatchOutcome::Dropped(reason))) => {
                // PLAN-111：拒绝原因要留在证据里（此前只返回 StepOutcome，脚本/验收
                // 只能看到"事件被消费但无效果"）。
                let message = format!("{reason:?}");
                self.errors.push(message.clone());
                StepOutcome::DispatchRefused(message)
            }
            Err(error) => {
                self.errors.push(error.clone());
                StepOutcome::DispatchRefused(error)
            }
        }
    }

    pub(crate) fn apply_package_fixture(
        &mut self,
        patches: &[(String, ace_av::age_component::ComponentFieldValue)],
        trigger: Option<(&str, &[AceStateValue])>,
    ) -> Result<Vec<String>, String> {
        let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() else {
            return Err("autoui_fixture is only supported on checked package sessions".into());
        };
        let Some(id) = self.identities.first().cloned() else {
            return Err("no active package instance".into());
        };
        let outcome = engine.dispatch_fixture(&id, patches, trigger)?;
        match outcome {
            DispatchOutcome::Delivered(states) => {
                let msg = trigger.map(|(m, _)| m).unwrap_or("");
                self.publish_package_frame(0, msg, states);
            }
            DispatchOutcome::InFlight => {
                self.set_package_worker_pending(0, true);
            }
            DispatchOutcome::Dropped(reason) => {
                return Err(format!("fixture dropped: {reason:?}"));
            }
        }
        Ok(patches.iter().map(|(k, _)| k.clone()).collect())
    }

    fn step_package_timers(&mut self) -> StepOutcome {
        let service = self.step_todo_service();
        if !matches!(service, StepOutcome::Idle) {
            return service;
        }
        let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() else {
            unreachable!("package timers require a package engine");
        };
        let Some((instance, message, outcome)) =
            engine.dispatch_due_timer(std::time::Instant::now())
        else {
            return StepOutcome::Idle;
        };
        match outcome {
            Ok(DispatchOutcome::Delivered(states)) => {
                self.publish_package_frame(instance, &message, states)
            }
            Ok(DispatchOutcome::InFlight) => {
                self.set_package_worker_pending(instance, true);
                StepOutcome::Idle
            }
            Ok(DispatchOutcome::Dropped(reason)) => {
                StepOutcome::DispatchRefused(format!("{reason:?}"))
            }
            Err(error) => {
                self.errors.push(error.clone());
                StepOutcome::DispatchRefused(error)
            }
        }
    }

    /// auto-jade PLAN-045：把宿主窗口关闭请求作为根会话的 `CloseRequest`
    /// 派发（与流路由 `route.message` 同口：根身份 + 无载荷消息）；已派发
    /// 则发布状态让确认层立即可见。`false` = 无在途会话或根会话未声明
    /// 该消息（不吞掉关窗）。
    fn deliver_close_request(&mut self) -> bool {
        if self.session.is_none() {
            return false;
        }
        let dispatched = {
            let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() else {
                return false;
            };
            let identity = &self.identities[0];
            engine.dispatch(identity, "CloseRequest")
        };
        match dispatched {
            Ok(DispatchOutcome::Delivered(states)) => {
                self.publish_package_frame(0, "CloseRequest", states);
                true
            }
            // 过渡在途/被节流：消息未被拒收，窗口保持——用户可再次关闭。
            Ok(_) => true,
            Err(_) => false,
        }
    }

    fn publish_package_frame(
        &mut self,
        instance: usize,
        message: &str,
        states: Vec<(String, AceStateValue)>,
    ) -> StepOutcome {
        let Some(BridgeEngine::Package(engine)) = self.engine.as_ref() else {
            unreachable!("publishing a package frame requires a package engine");
        };
        let frame = engine
            .package_frame(&self.identities[instance])
            .expect("checked dispatch produced a frame");
        if instance == 0 {
            if let Some(surface) = self.surface.as_mut() {
                surface.publish(&states);
            }
        }
        let states: Vec<_> = states
            .iter()
            .map(|(name, value)| (name.clone(), state_display(value)))
            .collect();
        self.replace_package_frame(instance, frame);
        self.dispatch_log
            .push((instance, message.to_owned(), states.clone()));
        StepOutcome::Dispatched {
            instance,
            msg: message.to_owned(),
            states,
        }
    }

    fn refresh_routed_store_frames(&mut self) {
        let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() else {
            return;
        };
        for (instance, result) in engine.refresh_routed_stores() {
            match result {
                Ok(frame) => self.replace_package_frame(instance, frame),
                Err(error) => self.errors.push(error),
            }
        }
    }

    fn replace_package_frame(&mut self, instance: usize, frame: Arc<PackageFrame>) {
        if let Some(session) = self.session {
            let mut host = host().write().unwrap();
            if let Some(front) = host.get(session) {
                let editor = frame.legacy_input_focus();
                let previous_editor = front
                    .package_frame(instance)
                    .and_then(PackageFrame::legacy_input_focus);
                let same_editor = editor.is_some() && editor == previous_editor;
                let focus = frame
                    .focus_target()
                    .map(|target| package_view::focus_id(session, instance, target))
                    .or_else(|| {
                        editor
                            .filter(|_| !same_editor)
                            .map(|(_, target)| target.to_owned())
                    });
                let pending_before = front.package_focus_notices.len();
                front.package_focus_notices.retain(|(root, _, notice)| {
                    *root != instance || frame.focus_notice_target(notice).is_some()
                });
                front.stale_rejected += (pending_before - front.package_focus_notices.len()) as u64;
                let pending_before = front.package_events.len();
                front.package_events.retain(|event| {
                    event.instance != instance
                        || match (&event.action, &event.media) {
                            (Some(notice), _) => frame.queued_action_target(notice).is_some(),
                            (_, Some(media)) => media.target(&frame).is_some(),
                            _ => true,
                        }
                });
                front.stale_rejected += (pending_before - front.package_events.len()) as u64;
                if self.package_route_handlers.is_some() {
                    self.route_requests
                        .extend(frame.navigation_requests.iter().map(route_navigation));
                }
                if front.recent_package_frames.len() < front.package_frames.len() {
                    front
                        .recent_package_frames
                        .resize_with(front.package_frames.len(), VecDeque::new);
                }
                let previous = std::mem::replace(&mut front.package_frames[instance], frame);
                let history = &mut front.recent_package_frames[instance];
                history.push_back(previous);
                while history.len() > 4 {
                    history.pop_front();
                }
                if focus.is_some() || !same_editor {
                    front.publish_focus(focus);
                }
                front.applies += 1;
            }
        }
    }

    fn set_package_worker_pending(&self, instance: usize, pending: bool) {
        set_package_worker_pending(self.session, instance, pending);
    }

    /// Dispatch a typed host event to its current lane using the normal AV and frame path.
    pub fn dispatch_typed(
        &mut self,
        instance: usize,
        msg: &str,
        args: &[AceStateValue],
    ) -> StepOutcome {
        if let Some(session) = self.session {
            select_host_session(session);
        }
        if !self.can_dispatch_to_current_lane() {
            return StepOutcome::LaneError("typed event refused: no current display lane".into());
        }
        self.dispatch_event(instance, msg, Some(args))
    }

    /// PLAN-1135: deliver a host-computed visible range to a child's viewport handler.
    /// PLAN-1135: hand a mounted child's handler one `str`, as the renderer's
    /// read-back does for the visible range.
    pub fn dispatch_child_viewport(
        &mut self,
        instance: usize,
        node: usize,
        position: &[usize],
        handler: &str,
        payload: &str,
    ) -> Result<u64, String> {
        self.dispatch_child(
            instance,
            node,
            position,
            handler,
            &[AceStateValue::Str(payload.to_owned())],
        )
    }

    /// PLAN-1135: hand a mounted child's handler its arguments, the way a
    /// key or a click inside the child does (headless callers have no input).
    pub fn dispatch_child(
        &mut self,
        instance: usize,
        node: usize,
        position: &[usize],
        handler: &str,
        args: &[AceStateValue],
    ) -> Result<u64, String> {
        if !self.can_dispatch_to_current_lane() {
            return Err("no current display lane".into());
        }
        let identity = self
            .identities
            .get(instance)
            .ok_or_else(|| format!("unknown instance {instance}"))?;
        let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() else {
            return Err("the child event path needs the package lane".into());
        };
        match engine.dispatch_child_message(identity, node, position, handler, args)? {
            // Like a click: the frame the delivery produced goes to the host session.
            DispatchOutcome::Delivered(states) => {
                self.publish_package_frame(instance, handler, states);
            }
            // An instance owner publishes the frame when the event settles.
            DispatchOutcome::InFlight => {}
            DispatchOutcome::Dropped(reason) => {
                return Err(format!("child message dropped: {reason:?}"))
            }
        }
        // The revision the delivery left behind, for the caller's change detection.
        Ok(self.package_revision(instance).unwrap_or(0))
    }

    /// PLAN-1135: register the viewport children of an instance's current frame.
    /// The projector does this for every frame it builds; headless callers do it
    /// themselves before feeding a read-back.
    pub fn publish_viewport_targets(instance: usize) {
        if let Some(Some((id, targets))) = current_session(|session| {
            session
                .package_frame(instance)
                .map(|frame| (session.id, package_viewport::resolve(frame)))
        }) {
            package_viewport::publish(id, instance, targets);
        }
    }

    /// PLAN-1135: feed one scroll geometry read-back to the viewport children.
    pub fn deliver_viewport_geometry(json: &str) {
        package_viewport::measured(json);
    }

    /// The revision of an instance's current checked frame.
    pub fn package_revision(&mut self, instance: usize) -> Option<u64> {
        let identity = self.identities.get(instance)?;
        match self.engine.as_ref()? {
            BridgeEngine::Package(engine) => {
                engine.package_frame(identity).map(|frame| frame.revision)
            }
            _ => None,
        }
    }

    /// Grant a directory to one mounted checked widget instance.
    pub fn grant_file_read(&self, instance: usize, root: &std::path::Path) -> Result<(), String> {
        let (engine, identity) = self.file_instance(instance)?;
        engine.grant_file_read(identity, root)
    }

    /// Grant the trusted host's selected operations to a mounted instance.
    pub fn grant_file_access(
        &self,
        instance: usize,
        root: &std::path::Path,
        writes: auto_host_runtime::file_session::FileWritePermissions,
    ) -> Result<(), String> {
        let (engine, identity) = self.file_instance(instance)?;
        engine.grant_file_access(identity, root, writes)
    }

    pub fn revoke_file_read(&self, instance: usize) -> Result<(), String> {
        let (engine, identity) = self.file_instance(instance)?;
        engine.revoke_file_read(identity)
    }

    fn file_instance(&self, instance: usize) -> Result<(&PackageStateEngine, &str), String> {
        let Some(BridgeEngine::Package(engine)) = self.engine.as_ref() else {
            return Err("ace.desktop.file-session: no checked widget package is mounted".into());
        };
        let identity = self
            .identities
            .get(instance)
            .ok_or("ace.desktop.file-session: unknown instance")?;
        Ok((engine, identity))
    }

    pub(crate) fn can_dispatch_to_current_lane(&self) -> bool {
        self.session.is_some()
            && current_session(|s| s.id) == self.session
            && (self.is_aace_aav()
                || auto_lang_ace_host::provider_is_admitted(UI980_PROVIDER_NAME))
    }

    fn dispatch_event(
        &mut self,
        instance: usize,
        msg_name: &str,
        args: Option<&[AceStateValue]>,
    ) -> StepOutcome {
        let Some(identity) = self.identities.get(instance) else {
            return StepOutcome::DispatchRefused(format!("unknown instance {instance}"));
        };
        // PLAN-1153：包面会话不维护 `last_states`（装载时为空），快照读引擎当前真值，
        // 否则宿主桥拿不到状态、整条消息静默不镜像。
        let states_snapshot = self
            .last_states
            .get(instance)
            .cloned()
            .or_else(|| self.states(instance));
        #[cfg(windows)]
        let overlay_dispatch = self.a2r_overlay.as_ref().is_some_and(|overlay| {
            overlay.has_handler(msg_name)
                && match self.engine.as_ref() {
                    Some(BridgeEngine::Package(engine)) => {
                        engine.allows_guest_message(msg_name)
                            && (!engine.has_checked_view() || engine.projects_guest_state(identity))
                    }
                    _ => true,
                }
        });
        let package_checked =
            matches!(self.engine.as_ref(), Some(BridgeEngine::Package(e)) if e.has_checked_view());
        let package_any = matches!(self.engine.as_ref(), Some(BridgeEngine::Package(_)));
        #[cfg(windows)]
        let project_guest = overlay_dispatch && package_checked;
        #[cfg(windows)]
        let guest_before = if project_guest {
            if matches!(self.engine.as_ref(), Some(BridgeEngine::Package(e)) if e.http_pending(identity)) {
                return StepOutcome::DispatchRefused(format!(
                    "{:?}",
                    super::ace_state_bridge::DropReason::HttpBusy
                ));
            }
            self.a2r_overlay.as_ref().and_then(|overlay| overlay.read_all(identity))
        } else {
            None
        };
        // The checked mount may have run Init or received a captured input.
        // A private Rust cell that predates this update cannot own the next
        // local action. Keep HTTP's independent request contract unchanged.
        #[cfg(windows)]
        let overlay_dispatch = overlay_dispatch
            && match self.engine.as_ref() {
                Some(BridgeEngine::Package(engine)) if package_checked && !engine.uses_http() => {
                    guest_before.as_ref().is_some_and(|guest| {
                        engine.package_frame(identity).is_some_and(|frame| {
                            let model = frame.model_values();
                            guest.len() == model.len() && model.iter().all(|v| guest.contains(v))
                        })
                    })
                }
                _ => true,
            };
        // PLAN-113 T-03：宿主桥在引擎派发**之前**镜像消息（app 面惰性
        if let (Some(bridge), Some(states)) =
            (self.sqlite_bridge.as_mut(), states_snapshot.as_ref())
        {
            bridge.notify(msg_name, states);
        }
        #[cfg(windows)]
        let guest_result = overlay_dispatch.then(|| {
            self.a2r_overlay
                .as_mut()
                .expect("overlay handler checked above")
                .dispatch(identity, msg_name, args)
        });
        #[cfg(not(windows))]
        let (guest_result, overlay_dispatch) = (None, false);
        let dispatch_result = if let Some(result) = guest_result {
            result
        } else {
            let Some(engine) = self.engine.as_mut() else {
                let msg = "static-face source has no event engine".to_string();
                self.errors.push(msg.clone());
                return StepOutcome::LaneError(msg);
            };
            engine.dispatch(identity, msg_name, args)
        };
        match dispatch_result {
            #[cfg(windows)]
            Ok((DispatchOutcome::Delivered(states), _)) if overlay_dispatch && project_guest => {
                let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() else {
                    unreachable!("the guest projects a checked package frame");
                };
                let patches = states
                    .iter()
                    .filter(|state| !guest_before.as_ref().is_some_and(|row| row.contains(state)))
                    .filter_map(|(name, value)| Some((name.clone(), value.to_field_value()?)))
                    .collect::<Vec<_>>();
                match engine.project_guest_state(identity, &patches) {
                    Ok(states) => self.publish_package_frame(instance, msg_name, states),
                    Err(error) => {
                        self.errors.push(error.clone());
                        StepOutcome::DispatchRefused(error)
                    }
                }
            }
            Ok((DispatchOutcome::Delivered(states), _)) if package_checked && !overlay_dispatch => {
                self.publish_package_frame(instance, msg_name, states)
            }
            Ok((DispatchOutcome::Delivered(states), texts)) => {
                if let Err(e) = self.refresh_texts(instance, texts) {
                    self.errors.push(format!("text refresh: {e}"));
                }
                let snapshot: Vec<(String, String)> = states
                    .iter()
                    .map(|(n, v)| (n.clone(), state_display(v)))
                    .collect();
                self.dispatch_log
                    .push((instance, msg_name.to_owned(), snapshot.clone()));
                let states = if self.last_states.is_empty() {
                    snapshot
                } else {
                    self.diff_and_apply(instance, &states)
                };
                self.deferred_snapshot = false;
                #[cfg(windows)]
                if matches!(self.engine, Some(BridgeEngine::Ac(_))) && self.ac_file_bindings.is_some()
                {
                    self.pump_ac_file_bindings(instance);
                }
                StepOutcome::Dispatched {
                    instance,
                    msg: msg_name.to_owned(),
                    states,
                }
            }
            Ok((DispatchOutcome::InFlight, _)) => {
                if package_any {
                    self.set_package_worker_pending(instance, true);
                }
                // PLAN-108：Http 效应派发已上 worker 线程在途——本拍不阻塞；
                // 完成经 step() 的 poll_http_completions 回写（dispatch_log
                // 与状态发布在 completion 臂统一发生，证据不提前）。
                StepOutcome::Idle
            }
            // PLAN-108：HttpBusy=同实例派发worker在途的正常背压（Tick 拍
            // 期间恒见）——静默，不记错误。
            Ok((DispatchOutcome::Dropped(DropReason::HttpBusy), _)) => StepOutcome::Idle,
            Ok((DispatchOutcome::Dropped(reason), _)) => {
                let msg = format!("event dropped: {reason:?}");
                self.errors.push(msg.clone());
                StepOutcome::DispatchRefused(msg)
            }
            // 未声明消息等：ACE 面具名拒（引擎已回滚，不被毒化）——无 UI 效果。
            Err(e) => {
                self.errors.push(e.clone());
                StepOutcome::DispatchRefused(e)
            }
        }
    }

    /// PLAN-1190 (W2 027): service checked `on_host` file bindings (`file:mutate`,
    /// `file:open`, `file:list`) on root-mode AC widgets using the same
    /// `FileSession` and binding validators as the AV arm.
    #[cfg(windows)]
    fn pump_ac_file_bindings(&mut self, instance: usize) {
        use super::ace_package_bridge::file_directory::FileDirectoryBinding;
        use super::ace_package_bridge::file_open::{self, DENIED, OPENED, UNAVAILABLE};
        let Some(identity) = self.identities.get(instance).cloned() else {
            return;
        };
        for _ in 0..4 {
            let current = match self.engine.as_ref() {
                #[cfg(windows)]
                Some(BridgeEngine::Ac(engine)) => match engine.read_all(&identity) {
                    Some(states) => states,
                    None => return,
                },
                _ => return,
            };
            let action = {
                let Some(bindings) = self.ac_file_bindings.as_ref() else {
                    return;
                };
                let Some(session) = bindings.sessions.get(instance) else {
                    return;
                };
                if let Some(binding) = bindings.mutation.as_ref() {
                    match binding.pending_request(&current) {
                        Ok(Some(req)) => {
                            let ok = req.execute(session);
                            Some((
                                binding.reply_name().to_string(),
                                vec![AceStateValue::Bool(ok)],
                            ))
                        }
                        Ok(None) => None,
                        Err(e) => {
                            self.errors.push(e);
                            return;
                        }
                    }
                } else {
                    None
                }
                .or_else(|| {
                    let binding = bindings.open.as_ref()?;
                    match binding.pending_path(&current) {
                        Ok(Some(path)) => {
                            let status = if !cfg!(windows) {
                                UNAVAILABLE
                            } else if file_open::open_document(session, path) {
                                OPENED
                            } else {
                                DENIED
                            };
                            Some((
                                binding.reply_name().to_string(),
                                vec![AceStateValue::Int(status)],
                            ))
                        }
                        Ok(None) => None,
                        Err(e) => {
                            self.errors.push(e);
                            None
                        }
                    }
                })
                .or_else(|| {
                    let binding = bindings.directory.as_ref()?;
                    match binding.pending_path(&current) {
                        Ok(Some(path)) => {
                            let listing = FileDirectoryBinding::list(session, path);
                            let ok = listing.is_some();
                            let (dir_path, entries) = match listing {
                                Some(dir) => (dir.path, dir.entries),
                                None => (String::new(), Vec::new()),
                            };
                            let entries_val: Vec<AceStateValue> = entries
                                .into_iter()
                                .map(|entry| {
                                    let mut fields = vec![
                                        ("name".to_string(), AceStateValue::Str(entry.name)),
                                        ("path".to_string(), AceStateValue::Str(entry.path)),
                                        ("is_dir".to_string(), AceStateValue::Bool(entry.is_dir)),
                                        ("size".to_string(), AceStateValue::U64(entry.size)),
                                        ("mtime".to_string(), AceStateValue::I64(entry.mtime)),
                                    ];
                                    if binding.include_extension {
                                        fields.push((
                                            "extension".to_string(),
                                            AceStateValue::Str(entry.extension),
                                        ));
                                    }
                                    AceStateValue::Record(fields)
                                })
                                .collect();
                            let payload = AceStateValue::Record(vec![
                                ("ok".to_string(), AceStateValue::Bool(ok)),
                                ("path".to_string(), AceStateValue::Str(dir_path)),
                                ("entries".to_string(), AceStateValue::List(entries_val)),
                            ]);
                            Some((binding.reply_name().to_string(), vec![payload]))
                        }
                        Ok(None) => None,
                        Err(e) => {
                            self.errors.push(e);
                            None
                        }
                    }
                })
            };
            let Some((reply_msg, reply_args)) = action else {
                break;
            };
            let dispatched = match self.engine.as_mut() {
                #[cfg(windows)]
                Some(BridgeEngine::Ac(engine)) => {
                    engine.dispatch(&identity, &reply_msg, Some(&reply_args))
                }
                _ => return,
            };
            match dispatched {
                Ok((DispatchOutcome::Delivered(states), texts)) => {
                    if let Err(e) = self.refresh_texts(instance, texts) {
                        self.errors.push(format!("text refresh: {e}"));
                    }
                    let snapshot: Vec<(String, String)> = states
                        .iter()
                        .map(|(n, v)| (n.clone(), state_display(v)))
                        .collect();
                    self.dispatch_log
                        .push((instance, reply_msg, snapshot));
                    if !self.last_states.is_empty() {
                        let _ = self.diff_and_apply(instance, &states);
                    }
                }
                Ok(_) => break,
                Err(e) => {
                    self.errors.push(e);
                    break;
                }
            }
        }
    }

    /// Apply changed text slots. Package dispatch has already evaluated its
    /// text row. The component session reads its current text without replay.
    fn refresh_texts(&mut self, instance: usize, texts: Option<Vec<String>>) -> Result<(), String> {
        if self.text_leaf_count == 0 || self.expanded_static {
            // PLAN-104：无模块作用域文本叶（循环体模板叶）——states-only 面，
            // 没有可刷新的叶。
            return Ok(());
        }
        let row = match (texts, self.engine.as_mut()) {
            (Some(row), _) => row,
            (None, Some(BridgeEngine::Component(engine))) => {
                engine.read_texts(&self.identities[instance])?
            }
            (None, _) => return Ok(()),
        };
        // Diff against the rendered session, which may still have deferred text.
        let current: Vec<String> = host()
            .read()
            .ok()
            .and_then(|h| {
                current_session_id_of(&h).and_then(|id| {
                    h.sessions
                        .iter()
                        .find(|s| s.id == id)
                        .and_then(|s| s.texts.get(instance).cloned())
                })
            })
            .unwrap_or_default();
        for (leaf, text) in row.iter().enumerate() {
            let same = current.get(leaf).map(|c| c == text).unwrap_or(false);
            if same {
                continue;
            }
            let rc = self.lane_apply_text(text, instance * 1000 + leaf)?;
            if rc != ui980_status::OK {
                return Err(format!("refresh text leaf {leaf} refused: {rc}"));
            }
        }
        self.last_texts[instance] = row;
        Ok(())
    }

    /// 差量提交：只对变化的 (实例, 字段) 发 AV apply（实际 UI 效果载体）。
    /// PLAN-1155：解析受检 `__toast` 载荷里水位线之后的**新增记录**并入队
    /// （legacy `__toast` 通道格式：`\u{1E}` 分隔记录，每记录
    /// `kind\u{1F}msg\u{1F}position\u{1F}duration_ms` 四段）。载荷中途被
    /// 改写变短（不应发生：prep 只生成追加赋值）时水位线重置，避免漏投。
    fn consume_checked_toast_tail(&mut self, instance: usize, payload: &str) {
        let watermark = self
            .checked_toast_watermark
            .get(&instance)
            .copied()
            .unwrap_or(0);
        if payload.len() < watermark {
            self.checked_toast_watermark.insert(instance, 0);
            return;
        }
        let tail = &payload[watermark..];
        if tail.is_empty() {
            return;
        }
        self.checked_toast_watermark.insert(instance, payload.len());
        for rec in tail.split('\u{1e}') {
            if rec.is_empty() {
                continue;
            }
            let parts: Vec<&str> = rec.split('\u{1f}').collect();
            if parts.len() != 4 || parts[1].is_empty() {
                continue;
            }
            let duration_ms: u64 = parts[3].parse().unwrap_or(4000);
            // legacy 消费同款下限（host.rs 解码对 handler 写入记录同样钳制）。
            let duration_ms = duration_ms.max(200);
            super::ace_widget_host::enqueue_checked_toast(
                super::ace_widget_host::CheckedToastNotify {
                    kind: parts[0].to_string(),
                    msg: parts[1].to_string(),
                    position: parts[2].to_string(),
                    duration_ms,
                },
            );
        }
    }

    fn diff_and_apply(
        &mut self,
        instance: usize,
        states: &[(String, AceStateValue)],
    ) -> Vec<(String, String)> {
        let mut shown = Vec::new();
        let row: Vec<(String, AceStateValue)> = states.to_vec();
        for (slot, (name, value)) in row.iter().enumerate() {
            let changed = self
                .last_states
                .get(instance)
                .and_then(|prev| prev.get(slot))
                .map(|(pn, pv)| pn == name && pv != value)
                .unwrap_or(true);
            if changed || self.deferred_snapshot {
                // PLAN-1155：受检 `__toast` 通知通道——载荷只增，按水位线取
                // 新增尾巴解析入队（legacy 通道同款记录格式；宿主清空回写
                // 不存在于事件道，故用追加+水位线代替）。
                if name == "__toast" {
                    if let AceStateValue::Str(payload) = value {
                        self.consume_checked_toast_tail(instance, payload);
                    }
                }
                if let Err(e) = self.apply_value(instance, slot, value) {
                    self.errors.push(e);
                }
            }
            shown.push((name.clone(), state_display(value)));
        }
        // 全行写回（含未变化槽——保持 last 与引擎一致）。
        if let Some(prev) = self.last_states.get_mut(instance) {
            *prev = row;
        }
        // PLAN-104：状态变化后重算该实例的条件可见性与元素 label 展示行。
        if let Some(row) = self.last_states.get(instance).cloned() {
            let mut vis = Vec::new();
            if self.view_items.is_empty() && self.text_leaf_count > 0 {
                vis.resize(self.text_leaf_count, true);
            } else {
                let _ = mark_leaf_visibility(&self.view_items, &row, true, &mut vis);
            }
            let mut labels = Vec::new();
            collect_element_labels(&self.view_items, &row, &mut labels);
            if let Ok(mut h) = host().write() {
                if let Some(id) = self.session {
                    if let Some(s) = h.get(id) {
                        if s.visibility.len() <= instance {
                            s.visibility.resize(instance + 1, Vec::new());
                        }
                        s.visibility[instance] = vis;
                        if s.labels.len() <= instance {
                            s.labels.resize(instance + 1, Vec::new());
                        }
                        s.labels[instance] = labels;
                    }
                }
            }
        }
        shown
    }

    /// 关闭当前 session（AV `ui_close`）；后续 apply/poll 具名拒、late 事件丢弃。
    pub fn close_session(&mut self) -> Result<(), String> {
        // PLAN-120：会话关闭即释放其 menubar 开合状态。
        if let Some(session) = self.session {
            crate::ui::ace_node_desktop::package_view::menubar_release_session(session);
        }
        self.close_lane(true)
    }

    /// ASE switches withdraw the output lane while the checked mount stays live.
    pub(crate) fn hide_ase_session(&mut self) -> Result<(), String> {
        self.close_lane(false)
    }

    fn close_lane(&mut self, release_mount: bool) -> Result<(), String> {
        let Some(session) = self.session else {
            if release_mount {
                self.release_package_views();
            }
            return Ok(());
        };
        let route_result = self.routes.as_mut().map_or(Ok(()), |routes| routes.close());
        if self.routes.is_some() {
            self.set_routed_store_owner(None);
        }
        self.route_requests.clear();
        self.route_activation = None;
        let rc = self.lane_close(session)?;
        if rc != ui980_status::OK {
            return Err(format!("ui_close refused: {rc}"));
        }
        self.session = None;
        // PLAN-1172: a closed lane cancels what the AC guest has in flight;
        // the answers of the old session have no journal to land in.
        #[cfg(windows)]
        if let Some(BridgeEngine::Ac(engine)) = self.engine.as_mut() {
            engine.cancel_in_flight();
        }
        if release_mount {
            self.release_package_views();
        }
        // B-AV U01：键入配对随 session 关闭一并丢弃（provider 队列已清，
        // 残留文本会成为无码孤儿）。
        self.pending_texts.clear();
        self.pending_shortcuts.clear();
        route_result
    }

    /// Release the host-owned copy at shutdown even when its provider refuses closure.
    pub(crate) fn close_for_shutdown(&mut self) -> Result<(), String> {
        let result = self.close_session();
        if result.is_err() {
            if let Some(session) = self.session.take() {
                close_host_session(session);
            }
            self.pending_texts.clear();
            self.pending_shortcuts.clear();
            self.release_package_views();
        }
        result
    }

    /// 重开：新 session（新世代），按当前业务状态重新提交显示模型。
    pub fn reopen(&mut self) -> Result<i32, String> {
        self.open()
    }

    /// 安装事件脚本（tick 从 1 起；CPU 测试与 e2e exe 同一边界）。
    pub fn install_script(&mut self, script: Vec<(usize, ScriptStep)>) {
        self.script = script;
        self.awaited_script_actions.clear();
        self.enqueued_awaited_events = 0;
        if let (Some(id), Ok(mut host)) = (self.session, host().write()) {
            if let Some(session) = host.get(id) {
                session.taken_awaited_events = 0;
                session
                    .package_events
                    .retain(|event| event.origin != PackageEventOrigin::AwaitedScript);
            }
        }
    }

    /// PLAN-113 T-03：安装真实 SQLite 宿主桥（V-03 opt-in 入口）。
    pub fn install_sqlite_bridge(
        &mut self,
        bridge: crate::ui::ace_sqlite_bridge::SqliteHostBridge,
    ) {
        self.sqlite_bridge = Some(bridge);
    }

    fn run_due_script(&mut self) {
        let due: Vec<ScriptStep> = self
            .script
            .iter()
            .filter(|(t, _)| *t == self.tick_no)
            .map(|(_, s)| s.clone())
            .collect();
        for step in due {
            // PLAN-1134（T-04）：脚本步 = 真实输入注入点；同时记门闩状态
            //（该实例此刻是否有在途 Http 请求）。
            if !matches!(&step, ScriptStep::AwaitAction { .. } | ScriptStep::AwaitPage { .. }) {
                mark_input_injected(self.package_http_in_flight());
            }
            match step {
                ScriptStep::AwaitPage { .. } => {} // Poll below, also on later ticks.
                ScriptStep::AwaitAction { instance, message, text } => {
                    self.awaited_script_actions.push_back((instance, message, text));
                }
                ScriptStep::ClickMessage { instance, message } => {
                    // 在当前帧的动作表里按消息名取 target（子部件消息也在表里，
                    // 派发沿用 target 的既有路由）；多帧流程的目标编号会重排，
                    // 所以脚本只能靠消息名定位。
                    if let Some(session) = self.session {
                        push_script_click_message(session, instance, &message);
                    }
                }
                ScriptStep::ClickPageMessage { instance, message } => {
                    let page = self.routes.as_deref().and_then(DesktopRoutes::page_session);
                    if !page.is_some_and(|id| push_script_click_message(id, instance, &message)) {
                        self.errors.push(format!("clickpagemsg: no enabled page action `{message}`"));
                    }
                }
                ScriptStep::Click { instance, target } => {
                    if let Some(session) = self.session {
                        push_script_click(session, instance, target);
                    } else {
                        queue_current_event(instance, target, true);
                    }
                }
                ScriptStep::Edit { instance, target } => {
                    if let Some(session) = self.session {
                        push_script_editor_change(session, instance, target);
                    }
                }
                #[cfg(feature = "mpv-widget")]
                ScriptStep::Media { command } => {
                    if !crate::ui::mpv::send_host_command(command) {
                        self.errors
                            .push(format!("media {command:?}: no video control is mounted"));
                    }
                }
                ScriptStep::ClickPage { instance, target } => {
                    if let Some(session) = self
                        .routes
                        .as_ref()
                        .and_then(|routes| routes.page_session())
                    {
                        push_script_click(session, instance, target);
                    }
                }
                ScriptStep::Navigate { path } => {
                    if self.routes.is_some() && self.session.is_some() {
                        self.route_requests.push_back(RouteNavigation::Push(path));
                    }
                }
                ScriptStep::Tap {
                    instance,
                    target,
                    x,
                    y,
                } => {
                    if let Some(session) = self.session {
                        push_script_tap(session, instance, target, x, y);
                    }
                }
                ScriptStep::Pen {
                    instance,
                    target,
                    x,
                    y,
                    phase,
                } => {
                    if let Some(session) = self.session {
                        push_script_pen(session, instance, target, x, y, phase);
                    }
                }
                ScriptStep::TypeText {
                    instance,
                    target,
                    text,
                } => {
                    // PLAN-118：包面/checked 帧的文本输入走 PackageText（input 位
                    // 动作），形状道才落 pending_texts。
                    let mut routed = false;
                    if let Some(session) = self.session {
                        routed = push_script_text(session, instance, target, &text);
                    }
                    if !routed {
                        self.queue_text(instance, target, &text, true);
                    }
                }
                ScriptStep::TypePageText {
                    instance,
                    target,
                    text,
                } => {
                    if let Some(session) = self
                        .routes
                        .as_ref()
                        .and_then(|routes| routes.page_session())
                    {
                        push_script_text(session, instance, target, &text);
                    }
                }
                ScriptStep::Send {
                    instance,
                    message,
                    value,
                } => {
                    // PLAN-120（T-15）/ PLAN-144：unit 消息（`SendValue::Unit` 或
                    // Package 侧 0 元消息）不塞实参，避免入口以 `entry expects 0 args`
                    // 或 `acmod.call.rejected` 拒收；AC 侧带非空载荷仍保持严格 arity 校验。
                    let unit_message = matches!(&self.engine, Some(BridgeEngine::Package(engine))
                        if engine.message_arity(&message) == Some(0));
                    let expects_f64 = match &self.engine {
                        #[cfg(windows)]
                        Some(BridgeEngine::Ac(engine)) => engine.handler_expects_f64(&message),
                        Some(BridgeEngine::Package(_)) => {
                            message.starts_with(
                                ace_core::source::age_component::VIEW_LAMBDA_MSG_PREFIX,
                            )
                        }
                        _ => false,
                    };
                    let args = if unit_message || matches!(value, SendValue::Unit) {
                        Vec::new()
                    } else {
                        vec![match value {
                            SendValue::Unit => unreachable!(),
                            SendValue::Int(value) => AceStateValue::Int(value as i32),
                            SendValue::Float(value) if expects_f64 => AceStateValue::F64(value),
                            SendValue::Float(value) => AceStateValue::F32(value as f32),
                            SendValue::Text(value) => AceStateValue::Str(value.clone()),
                        }]
                    };
                    // A checked package view only reads its revisioned queue.
                    if let (true, Some(session)) = (self.has_checked_package_view(), self.session) {
                        push_script_package_event(session, instance, message, args);
                    } else {
                        count_taken_event(self.session);
                        if let StepOutcome::DispatchRefused(reason)
                        | StepOutcome::LaneError(reason) =
                            self.dispatch_typed(instance, &message, &args)
                        {
                            self.errors
                                .push(format!("scripted event `{message}` was refused: {reason}"));
                        }
                    }
                }
                ScriptStep::Close => {
                    if let Err(e) = self.close_session() {
                        self.errors.push(e);
                    }
                }
                ScriptStep::Reopen => {
                    if let Err(e) = self.reopen() {
                        self.errors.push(e);
                    }
                }
                ScriptStep::Control { instance, index } => {
                    let found = self.session.and_then(|session| {
                        let host = host().read().ok()?;
                        let target = host.sessions.iter().find(|entry| entry.id == session)?;
                        let tree = target.widget_tree.as_deref()?;
                        let state = target.widget_instances.get(instance)?;
                        let texts = target
                            .texts
                            .get(instance)
                            .map(Vec::as_slice)
                            .unwrap_or_default();
                        let values = target
                            .widget_values
                            .get(instance)
                            .map(AsRef::as_ref)
                            .unwrap_or_default();
                        widgets::control_action(tree, texts, values, state, index)
                    });
                    match found {
                        Some(widgets::Action::DispatchButton(target)) => {
                            if let Some(session) = self.session {
                                queue_session_event(session, instance, target, true);
                                self.control_events += 1;
                            }
                        }
                        Some(action) => {
                            if let Some(session) = self.session {
                                let mut host = host().write().unwrap();
                                if let Some(target) =
                                    host.sessions.iter_mut().find(|entry| entry.id == session)
                                {
                                    if let Some(state) = target.widget_instances.get_mut(instance) {
                                        state.apply(action);
                                    }
                                }
                            }
                        }
                        None => self.errors.push(format!(
                            "script control {instance}:{index} has no dispatching target"
                        )),
                    }
                }
                ScriptStep::TypeControl {
                    instance,
                    index,
                    text,
                } => {
                    let found = self.session.and_then(|session| {
                        let host = host().read().ok()?;
                        let target = host.sessions.iter().find(|entry| entry.id == session)?;
                        let tree = target.widget_tree.as_deref()?;
                        let state = target.widget_instances.get(instance)?;
                        let texts = target
                            .texts
                            .get(instance)
                            .map(Vec::as_slice)
                            .unwrap_or_default();
                        let values = target
                            .widget_values
                            .get(instance)
                            .map(AsRef::as_ref)
                            .unwrap_or_default();
                        widgets::control_input_key(tree, texts, values, state, index)
                    });
                    match found {
                        Some(key) => {
                            if let Some(session) = self.session {
                                let mut host = host().write().unwrap();
                                if let Some(target) =
                                    host.sessions.iter_mut().find(|entry| entry.id == session)
                                {
                                    if let Some(state) = target.widget_instances.get_mut(instance) {
                                        state.apply(widgets::Action::Input { key, text });
                                    }
                                }
                            }
                        }
                        None => self.errors.push(format!(
                            "script typecontrol {instance}:{index} is not an input control"
                        )),
                    }
                }
                ScriptStep::LateClick => {
                    if let Some(stale) = last_closed_session() {
                        push_late_event(stale);
                    }
                }
            }
        }
        self.run_awaited_script_action();
        self.run_awaited_page_click();
    }

    fn run_awaited_page_click(&mut self) {
        let Some((tick, ScriptStep::AwaitPage { released, queued: None, .. })) = self.script.last()
        else { return };
        if self.tick_no < *tick || released.get() != Some(&true)
            || !self.awaited_script_actions.is_empty() || self.package_http_in_flight()
        {
            return;
        }
        let Some(id) = self.routes.as_deref().and_then(DesktopRoutes::page_session) else { return };
        let Some((_, ScriptStep::AwaitPage { instance, message, queued, .. })) = self.script.last_mut()
        else { return };
        let input = PackageEventInput::Activation;
        let resolved = host().write().unwrap().get(id).and_then(|session| {
            if session.closed || !session.package_events.is_empty() {
                return None;
            }
            let frame = session.package_frame(*instance)?;
            frame.action_rows().iter().find(|row| {
                row.message == *message && row.key == "onclick" && !row.disabled
                    && frame.accepts_target(row.target, &input)
            }).map(|row| (frame.revision, row.target, session.taken_awaited_events))
        });
        let Some((revision, target, taken)) = resolved else { return };
        if queue_package_event(id, *instance, revision, target, input, PackageEventOrigin::AwaitedScript) {
            mark_input_injected(false);
            *queued = Some((id, taken + 1));
        }
    }

    fn run_awaited_script_action(&mut self) {
        let Some((instance, message, text)) = self.awaited_script_actions.front() else {
            return;
        };
        let Some(id) = self.session else { return };
        if self.package_http_in_flight() {
            return;
        }
        let input = text.as_ref().map_or(PackageEventInput::Activation, |text| {
            PackageEventInput::Text(text.clone())
        });
        let binding = if text.is_some() { "oninput" } else { "onclick" };
        let resolved = host().write().unwrap().get(id).and_then(|session| {
            // A frame can invalidate a queued action before dispatch. Its
            // successor must not run and the script must remain incomplete.
            if session.taken_awaited_events != self.enqueued_awaited_events
                || session
                    .package_events
                    .iter()
                    .any(|event| event.origin != PackageEventOrigin::Live)
            {
                return None;
            }
            let frame = session.package_frame(*instance)?;
            frame
                .action_rows()
                .iter()
                .find(|row| {
                    row.message == *message
                        && row.key == binding
                        && !row.disabled
                        && frame.accepts_target(row.target, &input)
                })
                .map(|row| (frame.revision, row.target))
        });
        let Some((revision, target)) = resolved else {
            return;
        };
        if queue_package_event(
            id,
            *instance,
            revision,
            target,
            input,
            PackageEventOrigin::AwaitedScript,
        ) {
            mark_input_injected(false);
            self.awaited_script_actions.pop_front();
            self.enqueued_awaited_events += 1;
        }
    }

    pub(crate) fn accepts_clock_tick(&self) -> bool {
        matches!(&self.engine, Some(BridgeEngine::Component(engine)) if engine.accepts_clock_tick())
    }

    pub(crate) fn close_engine(&mut self) -> Option<EngineExecutionAudit> {
        self.release_package_views();
        let Some(BridgeEngine::Component(engine)) = self.engine.as_mut() else {
            return None;
        };
        for identity in &self.identities {
            engine.unmount(identity);
        }
        Some(engine.execution_audit())
    }

    pub fn execution_audit(&self) -> Option<EngineExecutionAudit> {
        match &self.engine {
            Some(BridgeEngine::Component(engine)) => Some(engine.execution_audit()),
            _ => None,
        }
    }

    /// 当前各实例业务状态（AV 真值；证据/断言消费）。
    pub fn states(&self, instance: usize) -> Option<Vec<(String, AceStateValue)>> {
        let identity = self.identities.get(instance)?;
        let engine = self.engine.as_ref()?;
        let mut states = engine.read_all(identity)?;
        if matches!(engine, BridgeEngine::Package(package) if package.owns_imported_store()) {
            return Some(states);
        }
        #[cfg(windows)]
        if let Some(overlay) = self.a2r_overlay.as_ref() {
            if let Some(own) = overlay.read_all(identity) {
                for (name, value) in own {
                    if let Some(slot) = states.iter_mut().find(|(n, _)| *n == name) {
                        *slot = (name, value);
                    } else {
                        states.push((name, value));
                    }
                }
            }
        }
        Some(states)
    }

    /// 脚本是否已全部注入（e2e 收口观察面之一）。
    pub fn script_done(&self) -> bool {
        self.script.iter().all(|(t, _)| *t <= self.tick_no)
    }

    fn page_release_denied(&self) -> bool {
        matches!(self.script.last(), Some((_, ScriptStep::AwaitPage { released, .. }))
            if released.get() == Some(&false))
    }

    fn expected_awaited_events(&self) -> usize {
        self.script
            .iter()
            .filter(|(_, step)| matches!(step, ScriptStep::AwaitAction { .. }))
            .count()
    }

    /// Returns all host session IDs opened by this bridge and any routed child pages.
    pub(super) fn all_owned_sessions(&self) -> Vec<i32> {
        let mut ids = self.owned_sessions.clone();
        if let Some(id) = self.session {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if let Some(routes) = self.routes.as_deref() {
            for id in routes.all_owned_sessions() {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        ids
    }

    pub(super) fn owns_session(&self, id: i32) -> bool {
        self.owned_sessions.contains(&id)
            || self.session == Some(id)
            || self
                .routes
                .as_deref()
                .is_some_and(|routes| routes.owns_session(id))
    }

    /// A refused input still finishes once the host has taken it from the queue.
    pub fn script_settled(&self) -> bool {
        let expected_events = self
            .script
            .iter()
            .filter(|(_, step)| {
                matches!(
                    step,
                    ScriptStep::Click { .. }
                        | ScriptStep::ClickPage { .. }
                        | ScriptStep::Edit { .. }
                        | ScriptStep::TypeText { .. }
                        | ScriptStep::TypePageText { .. }
                        | ScriptStep::Pen { .. }
                        | ScriptStep::Tap { .. }
                        | ScriptStep::Send { .. }
                )
            })
            .count()
            + self.control_events;
        let expected_awaited_events = self.expected_awaited_events();
        self.script_done()
            && self.awaited_script_actions.is_empty()
            && !self.package_http_in_flight()
            && host().read().is_ok_and(|host| {
                if let Some((_, ScriptStep::AwaitPage { queued, .. })) = self.script.last() {
                    // Navigation can close the originating page in the same
                    // tick. Its host ledger retains the actual consumption.
                    if !queued.is_some_and(|(id, count)| host.sessions.iter().any(|s|
                        s.id == id && s.taken_awaited_events == count
                    )) {
                        return false;
                    }
                }
                if expected_awaited_events > 0
                    && !host.sessions.iter().any(|session| {
                        Some(session.id) == self.session
                            && session.taken_awaited_events == expected_awaited_events
                            && !session
                                .package_events
                                .iter()
                                .any(|event| event.origin != PackageEventOrigin::Live)
                    })
                {
                    return false;
                }
                host.sessions
                    .iter()
                    .filter(|s| self.owns_session(s.id))
                    .map(|s| s.consumed_events)
                    .sum::<usize>()
                    >= expected_events
            })
    }

    /// Whether a live package event is waiting for its HTTP worker.
    pub fn package_http_in_flight(&self) -> bool {
        matches!(&self.engine, Some(BridgeEngine::Package(engine))
            if self.identities.iter().any(|identity| engine.http_pending(identity)))
            || self
                .routes
                .as_deref()
                .and_then(DesktopRoutes::page)
                .is_some_and(Self::package_http_in_flight)
    }

    /// PLAN-1134（T-02）：包车道事件台账（序号、消息、终态），仅当前引擎。
    pub fn package_event_log(&self) -> Vec<(u64, String, String)> {
        self.package_event_ledger()
            .into_iter()
            .map(|(seq, msg, terminal, _)| (seq, msg, terminal))
            .collect()
    }

    /// PLAN-1134（AC-01）：同上，另带 `latched`（派发时该实例已有请求在途）——
    /// `latched=true` 且终态 `Ok` 即"门闩释放前提交"的直接证据。
    pub fn package_event_ledger(&self) -> Vec<(u64, String, String, bool)> {
        self.package_event_rows()
            .into_iter()
            .map(|row| (row.seq, row.msg, row.terminal, row.latched))
            .collect()
    }

    /// PLAN-1134（AC-01）：台账行（含实例标识、门闩状态与派发/结算时刻）。
    pub fn package_event_rows(&self) -> Vec<crate::ui::ace_package_bridge::LedgerRow> {
        match &self.engine {
            Some(BridgeEngine::Package(engine)) => engine.event_rows_snapshot(),
            _ => Vec::new(),
        }
    }

    /// 宿主侧全部证据（JSON 面；exe/test 消费）。

    /// PLAN-110（Q8）：订阅后端的 `~Stream` 端点。**流事件只在显式路由时派发**：
    /// `变体=根消息`（T-04 R-07——自动匹配记录载荷 handler 是不安全的：把记录
    /// push 进 json 动态列表的 handler 会让会话此后每次过渡都 trap，017 的
    /// `NewMessage` 正是如此）。目标带记录载荷时按字段派发，否则是单元消息；
    /// 没有路由的变体计入 `skipped`，不派发、不记错。
    pub fn subscribe_streams(
        &mut self,
        origin: &str,
        endpoints: &[auto_ui_compiler::aura::StreamEndpoint],
        overrides: &[(String, String)],
    ) {
        let Some(BridgeEngine::Package(engine)) = &self.engine else {
            self.errors
                .push("ace.desktop.stream: streams need the checked package lane".into());
            return;
        };
        let messages = self
            .identities
            .first()
            .map(|identity| engine.payload_messages(identity))
            .unwrap_or_default();
        let hub = StreamHub {
            status: Mutex::new(
                endpoints
                    .iter()
                    .map(|endpoint| StreamStatus::new(&endpoint.path))
                    .collect(),
            ),
            ..StreamHub::default()
        };
        let mut routes = Vec::new();
        for (index, endpoint) in endpoints.iter().enumerate() {
            for (tag, action) in &endpoint.variants {
                let Some(target) = overrides
                    .iter()
                    .find(|(variant, _)| variant == action || variant == tag)
                    .map(|(_, message)| message.clone())
                else {
                    continue;
                };
                let fields = messages
                    .iter()
                    .find(|(message, _)| *message == target)
                    .map(|(_, fields)| fields.clone())
                    .unwrap_or_default();
                routes.push(StreamRoute {
                    endpoint: index,
                    tag: tag.clone(),
                    message: target,
                    fields,
                });
            }
        }
        let hub = Arc::new(hub);
        for (index, endpoint) in endpoints.iter().enumerate() {
            spawn_stream_reader(
                hub.clone(),
                index,
                origin,
                &endpoint.path,
                endpoint.discriminator.clone(),
            );
        }
        self.streams = Some(hub);
        self.stream_routes = routes;
    }

    /// Deliver the next queued stream event to its root message, when the lane is free.
    fn pump_streams(&mut self) -> Option<StepOutcome> {
        let hub = self.streams.clone()?;
        let (endpoint, tag, data) = hub.queue.lock().ok()?.pop_front()?;
        let Some(route) = self
            .stream_routes
            .iter()
            .find(|route| route.endpoint == endpoint && route.tag == tag)
            .cloned()
        else {
            hub.status.lock().ok()?[endpoint]
                .skipped
                .fetch_add(1, Ordering::Relaxed);
            return None;
        };
        if self.session.is_none() {
            hub.queue.lock().ok()?.push_front((endpoint, tag, data));
            return None;
        }
        let fields: Result<Vec<ComponentFieldValue>, String> = route
            .fields
            .iter()
            .map(|field| stream_field(field, &data))
            .collect::<Result<_, _>>();
        let dispatch = fields.and_then(|fields| {
            let Some(BridgeEngine::Package(engine)) = self.engine.as_mut() else {
                return Err("ace.desktop.stream: streams need the checked package lane".to_owned());
            };
            let identity = &self.identities[0];
            if route.fields.is_empty() {
                engine.dispatch(identity, &route.message)
            } else {
                engine.dispatch_root_record(identity, &route.message, &fields)
            }
        });
        match dispatch {
            Ok(DispatchOutcome::Delivered(states)) => {
                Some(self.publish_package_frame(0, &route.message, states))
            }
            Ok(DispatchOutcome::InFlight) => {
                self.set_package_worker_pending(0, true);
                Some(StepOutcome::Idle)
            }
            // T-04 R-01：上一条事件的过渡还在途——事件放回队首，等 worker 完成后再派，
            // 不消耗、不静默丢弃。
            Ok(DispatchOutcome::Dropped(DropReason::HttpBusy)) => {
                if let Ok(mut queue) = hub.queue.lock() {
                    queue.push_front((endpoint, tag, data));
                }
                None
            }
            Ok(DispatchOutcome::Dropped(reason)) => {
                let error = format!(
                    "ace.desktop.stream: event `{tag}` to `{}` was dropped: {reason:?}",
                    route.message
                );
                self.errors.push(error.clone());
                Some(StepOutcome::DispatchRefused(error))
            }
            Err(error) => {
                self.errors.push(error.clone());
                Some(StepOutcome::DispatchRefused(error))
            }
        }
    }

    fn stream_evidence(&self) -> serde_json::Value {
        let Some(hub) = &self.streams else {
            return serde_json::Value::Null;
        };
        let Ok(status) = hub.status.lock() else {
            return serde_json::Value::Null;
        };
        serde_json::Value::Array(status.iter().map(|status| serde_json::json!({
            "path": status.path,
            "connected": status.connected.load(Ordering::Relaxed),
            "events": status.events.load(Ordering::Relaxed),
            "skipped": status.skipped.load(Ordering::Relaxed),
            "reconnects": status.reconnects.load(Ordering::Relaxed),
            "last_error": status.last_error.lock().map(|slot| slot.clone()).unwrap_or_default(),
        })).collect())
    }

    pub fn evidence(&self) -> serde_json::Value {
        let sessions = host()
            .read()
            .map(|h| {
                h.sessions
                    .iter()
                    .filter(|s| self.owns_session(s.id))
                    .map(|s| {
                        serde_json::json!({
                            "id": s.id,
                            "generation": s.generation,
                            "closed": s.closed,
                            "applies": s.applies,
                            "polled": s.polled,
                            "late_dropped": s.late_dropped,
                            "stale_rejected": s.stale_rejected,
                            // PLAN-131：文本游标收尾——渲染一遍后还有多少 AV 文本没被消费。
                            "text_cursor": s.widget_tree.as_deref().and_then(|tree| {
                                let state = s.widget_instances.first()?;
                                let texts = s.texts.first().map(Vec::as_slice).unwrap_or_default();
                                let values = s.widget_values.first().map(AsRef::as_ref).unwrap_or_default();
                                let (provided, taken, calls) = widgets::text_cursor_report(tree, texts, values, state);
                                let leaves = widgets::text_leaf_count(tree);
                                // ok：少消费（taken < leaves）与重复消费（calls > leaves）都判失败；
                                // 含 `for` 的页面数不出叶数，只判“不剩”。
                                let ok = leaves.map(|leaves| calls == leaves && taken == leaves)
                                    .unwrap_or(taken == provided);
                                Some(serde_json::json!({
                                    "provided": provided, "taken": taken, "calls": calls,
                                    "leaves": leaves, "ok": ok,
                                }))
                            }),
                            "texts": s.texts,
                            "text_history": s.text_history,
                            "labels": s.labels,
                            "states": s.states,
                            // The model of each instance's current frame, typed,
                            // for packages whose state lives outside the host
                            // cells (the per-dispatch history is dispatch_log).
                            "package_states": (0..s.instances).map(|instance| {
                                s.package_frame(instance).map(|frame| {
                                    frame.model_values().iter()
                                        .map(|(name, value)| (name.clone(), state_json(value)))
                                        .collect::<Vec<_>>()
                                }).unwrap_or_default()
                            }).collect::<Vec<_>>(),
                            "widget_state": s.widget_instances.iter().map(widgets::State::evidence).collect::<Vec<_>>(),
                            "applied": s.applied.iter().map(|a| serde_json::json!({
                                "instance": a.instance, "kind": a.kind,
                                "slot": a.slot, "value": a.value,
                            })).collect::<Vec<_>>(),
                            // The checked events the published frame offers, by
                            // target index: what a script's click resolves to.
                            "package_actions": (0..s.instances).map(|instance| {
                                s.package_frame(instance).map(|frame| {
                                    frame.action_rows().iter().map(|row| serde_json::json!({
                                        "target": row.target, "key": row.key,
                                        "message": row.message, "node": row.node,
                                        "instance": row.instance, "disabled": row.disabled,
                                    })).collect::<Vec<_>>()
                                }).unwrap_or_default()
                            }).collect::<Vec<_>>(),
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        // PLAN-118（T-03）：checked/包面道的帧证据——每个实例的视图文本叶、
        // 标量状态与可点击动作（脚本 `click:inst:target` 的 target 即动作序）。
        let frame_rows: Vec<serde_json::Value> = host()
            .read()
            .map(|h| {
                let target = self.session.and_then(|id| h.sessions.iter().find(|s| s.id == id));
                target
                    .map(|s| {
                        s.package_frames
                            .iter()
                            .enumerate()
                            .map(|(instance, frame)| {
                                let mut texts = Vec::new();
                                let mut labels = Vec::new();
                                let mut elements = 0usize;
                                let mut stack: Vec<&ace_av::age_package::WidgetViewItem> =
                                    frame.view().iter().collect();
                                while let Some(item) = stack.pop() {
                                    match item {
                                        ace_av::age_package::WidgetViewItem::Text(text) => {
                                            texts.push(text.clone())
                                        }
                                        ace_av::age_package::WidgetViewItem::Element(element) => {
                                            elements += 1;
                                            if let Some(label) = &element.label {
                                                labels.push(label.clone());
                                            }
                                            stack.extend(element.children.iter());
                                        }
                                        ace_av::age_package::WidgetViewItem::Timer(_) => {}
                                    }
                                }
                                serde_json::json!({
                                    "instance": instance,
                                    "revision": frame.revision,
                                    "texts": texts,
                                    "labels": labels,
                                    "elements": elements,
                                    "states": frame.states().iter().map(|(name, value)| {
                                        serde_json::json!([name, state_display(value)])
                                    }).collect::<Vec<_>>(),
                                    "actions": frame.actions().iter().map(|action| serde_json::json!({
                                        "key": action.key(),
                                        "message": action.message(),
                                    })).collect::<Vec<_>>(),
                                })
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        let engine_name = match &self.engine {
            #[cfg(windows)]
            _ if self.a2r_overlay.is_some() => "a2r",
            #[cfg(windows)]
            Some(BridgeEngine::Ac(_)) => "ac",
            #[cfg(windows)]
            Some(BridgeEngine::A2r(_)) => "a2r",
            Some(BridgeEngine::Component(_)) => "av",
            Some(BridgeEngine::Package(_)) => "package",
            Some(BridgeEngine::AaceAav(_)) => "aace-aav",
            None => "static",
        };
        #[cfg(windows)]
        let (module_sha256, machine_dispatches, guest_dispatches) = {
            const NULL: serde_json::Value = serde_json::Value::Null;
            let (module, machine, guest) = match &self.engine {
                Some(BridgeEngine::Ac(engine)) => (
                    serde_json::json!(engine.fingerprint()),
                    serde_json::json!(engine.machine_dispatches),
                    NULL,
                ),
                Some(BridgeEngine::A2r(engine)) => (
                    serde_json::json!(engine.fingerprint()),
                    NULL,
                    serde_json::json!(engine.guest_dispatches),
                ),
                _ => (NULL, NULL, NULL),
            };
            if let Some(overlay) = &self.a2r_overlay {
                (
                    serde_json::json!(overlay.fingerprint()),
                    machine,
                    serde_json::json!(overlay.guest_dispatches),
                )
            } else {
                (module, machine, guest)
            }
        };
        #[cfg(not(windows))]
        let (module_sha256, machine_dispatches, guest_dispatches) =
            (serde_json::Value::Null, serde_json::Value::Null, serde_json::Value::Null);
        serde_json::json!({
            "source_path": self.path,
            "session": self.session,
            "node": self.node_name,
            "frames": frame_rows,
            "buttons": self.buttons.iter().map(|b| serde_json::json!({
                "label": b.label, "msg": b.msg,
            })).collect::<Vec<_>>(),
            "field_names": self.field_names,
            "dispatch_log": self.dispatch_log.iter().map(|(i, m, st)| serde_json::json!({
                "instance": i, "msg": m, "states": st,
            })).collect::<Vec<_>>(),
            "errors": self.errors,
            // PLAN-1134（AC-01）：包车道事件台账——`latched` = 派发时该实例已有请求在途。
            "package_events": self.package_event_rows().iter().map(|row| serde_json::json!({
                "seq": row.seq, "instance": row.identity, "msg": row.msg, "terminal": row.terminal,
                "latched": row.latched, "dispatched_ms": row.dispatched_ms, "settled_ms": row.settled_ms,
            })).collect::<Vec<_>>(),
            "sessions": sessions,
            // PLAN-1097 T-02: which arm answered, and — for the AC arm — the
            // module's fingerprint and how many handler calls really ran
            // in machine code.
            "engine": engine_name,
            "module_sha256": module_sha256,
            "machine_dispatches": machine_dispatches,
            "guest_dispatches": guest_dispatches,
            "frames_rendered": NODE_DESKTOP_FRAMES.load(Ordering::Relaxed),
            "streams": self.stream_evidence(),
            "routes": self.routes.as_ref().map(|routes| routes.evidence()),
            "sqlite_bridge": self.sqlite_bridge.as_ref().map(|b| b.evidence()),
            // PLAN-1155：受检通知生命周期日志（push/expire 配对）与当前展示栈。
            "checked_toasts": super::ace_widget_host::checked_toast_log(),
            "checked_toast_stack": super::ace_widget_host::checked_toast_stack_snapshot(),
        })
    }
}

/// PLAN-110（Q8）：流事件的一个字段（按载荷记录的声明序取值）。
fn stream_field(field: &str, data: &serde_json::Value) -> Result<ComponentFieldValue, String> {
    let value = data
        .get(field)
        .ok_or_else(|| format!("ace.desktop.stream: event has no field `{field}`"))?;
    Ok(match value {
        serde_json::Value::Null => {
            return Err(format!("ace.desktop.stream: field `{field}` is null"))
        }
        serde_json::Value::Bool(value) => ComponentFieldValue::Bool(*value),
        serde_json::Value::Number(number) if number.is_i64() || number.is_u64() => {
            ComponentFieldValue::Int(
                number
                    .as_i64()
                    .and_then(|value| i32::try_from(value).ok())
                    .ok_or_else(|| {
                        format!("ace.desktop.stream: field `{field}` is out of int range")
                    })?,
            )
        }
        serde_json::Value::Number(number) => {
            ComponentFieldValue::F32(number.as_f64().unwrap_or_default() as f32)
        }
        serde_json::Value::String(value) => ComponentFieldValue::Str(value.clone()),
        serde_json::Value::Array(_) | serde_json::Value::Object(_) => {
            return Err(format!(
                "ace.desktop.stream: field `{field}` is not a scalar"
            ))
        }
    })
}

/// PLAN-110（Q8）：宿主 SSE 读取与流事件字段化的回归（回环 mock，不依赖后端）。
#[cfg(test)]
mod plan110_stream_tests {
    /// PLAN-131 T-22（复审 B1）：宿主给入口 lambda 的编号必须与 auto-lang
    /// `view_lambda_entries` 的序一致——两仓是两套遍历（宿主的
    /// `text`/`input`/`button`/`checkbox` 分支不下探）。对每个源断言：宿主数出的
    /// lambda 总数等于 auto-lang 的条数；对 003 断言两个输入框依次映射到 0、1。
    #[test]
    fn plan131_entry_lambda_numbering_matches_the_language_side() {
        use super::{project_view_shape, ViewShape};
        use ace_core::source::age_component::{project_component_candidates, view_lambda_entries};
        use std::path::Path;
        let ui_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui");
        // 嵌套形状：`button` 里再放一个带 lambda 的输入框，后面跟普通输入框。
        let nested = "widget App {
    model { var n int = 0
 var q str = \"\"
 var b str = \"\" }
    view {
        col {
            button \"b\" {
                onclick: () => { .n = 1 }
                input (value: .q) { oninput: () => { .n = 2 } }
            }
            if .n > 0 {
                input (value: .b) { oninput: () => { .n = 3 } }
            } else {
                input (value: .b) { oninput: () => { .n = 4 } }
            }
            text \"x\" {}
            input (value: .q) { oninput: () => { .n = 5 } }
        }
    }
}
";
        let mut sources = vec![
            ("nested", nested.to_string()),
            (
                "003",
                std::fs::read_to_string(ui_root.join("003-converter/src/front/app.at")).unwrap(),
            ),
            (
                "010",
                std::fs::read_to_string(ui_root.join("010-contact-form/src/front/app.at")).unwrap(),
            ),
        ];
        let gallery = Path::new("D:/autostack/auto-os/widgets-gallery/src/front/pages");
        for name in ["dialog.at", "tabs.at", "form.at", "menubar.at"] {
            if let Ok(src) = std::fs::read_to_string(gallery.join(name)) {
                sources.push((name, src));
            }
        }
        for (name, src) in &sources {
            let node =
                project_component_candidates(src).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let node = &node[0];
            let expected = view_lambda_entries(node).len();
            let mut shape = ViewShape::default();
            project_view_shape(&node.view.tree, &mut shape, false, &mut 0).expect("view shape");
            let mut counted = 0usize;
            project_view_shape(
                &node.view.tree,
                &mut ViewShape::default(),
                false,
                &mut counted,
            )
            .expect("view shape");
            assert_eq!(counted, expected, "{name}: lambda total");
            if *name == "003" {
                let msgs: Vec<&str> = shape.inputs.iter().map(|i| i.msg.as_str()).collect();
                assert_eq!(
                    msgs,
                    ["__age_view_lambda_0", "__age_view_lambda_1"],
                    "each 003 input maps to its own lambda"
                );
                assert_eq!(shape.inputs[0].field, "celsius");
                assert_eq!(shape.inputs[1].field, "fahrenheit");
            }
            if *name == "nested" {
                let fields: Vec<&str> = shape.inputs.iter().map(|i| i.field.as_str()).collect();
                let msgs: Vec<&str> = shape.inputs.iter().map(|i| i.msg.as_str()).collect();
                // `button` 分支不下探：嵌在按钮里的输入框不是键入目标（与复审前一致），
                // 但它的 lambda 占一个序号——后面的输入框必须顺延而不是前移。
                assert_eq!(fields, ["b", "b", "q"], "nested: inputs found");
                assert_eq!(
                    msgs,
                    [
                        "__age_view_lambda_2",
                        "__age_view_lambda_3",
                        "__age_view_lambda_4"
                    ],
                    "nested: each input maps to its own lambda"
                );
            }
        }
    }

    use super::{read_event_stream, stream_field, StreamStatus};
    use ace_av::age_component::ComponentFieldValue;
    use std::io::{Read, Write};
    use std::sync::atomic::AtomicBool;

    /// 回环 mock：读走整份请求头后回固定响应，再关闭连接（与真实服务端同序）。
    fn serve(reply: Vec<u8>) -> std::net::TcpStream {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("loopback listener");
        let client = std::net::TcpStream::connect(listener.local_addr().expect("bound address"))
            .expect("client");
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("one connection");
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.windows(4).any(|window| window == b"\r\n\r\n") {
                if stream.read_exact(&mut byte).is_err() {
                    break;
                }
                head.push(byte[0]);
            }
            stream.write_all(&reply).expect("reply");
            stream.shutdown(std::net::Shutdown::Both).ok();
        });
        client
    }

    fn request(mut stream: std::net::TcpStream) -> std::net::TcpStream {
        stream
            .write_all(b"GET /api/stream HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .expect("request");
        stream
    }

    fn read(client: std::net::TcpStream) -> (std::io::Result<()>, Vec<String>) {
        let stop = AtomicBool::new(false);
        let mut events = Vec::new();
        let ended = read_event_stream(client, &stop, |data| events.push(data.to_owned()));
        (ended, events)
    }

    #[test]
    fn reader_delivers_events_from_a_plain_body_and_stops_at_eof() {
        let mut reply = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n".to_vec();
        reply.extend_from_slice(b"data: {\"event\":\"Typing\",\"name\":\"Ann\"}\r\n\r\n");
        reply.extend_from_slice(b": keepalive\r\n");
        reply.extend_from_slice(b"data: {\"event\":\"Typing\",\r\ndata: \"name\":\"Bo\"}\n\n");
        let (ended, events) = read(request(serve(reply)));
        assert_eq!(
            ended.unwrap_err().kind(),
            std::io::ErrorKind::UnexpectedEof,
            "a closed stream ends the reader; events {events:?}"
        );
        assert_eq!(
            events,
            [
                "{\"event\":\"Typing\",\"name\":\"Ann\"}".to_owned(),
                // 注释行被跳过；多行 data 以换行拼接。
                "{\"event\":\"Typing\",\n\"name\":\"Bo\"}".to_owned(),
            ]
        );
    }

    #[test]
    fn reader_delivers_events_from_a_chunked_body() {
        let body = "data: {\"event\":\"NewMessage\",\"text\":\"hi\"}\n\n";
        let reply = format!(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
            body.len(),
            body
        );
        let (ended, events) = read(request(serve(reply.into_bytes())));
        assert_eq!(ended.unwrap_err().kind(), std::io::ErrorKind::UnexpectedEof);
        assert_eq!(events, ["{\"event\":\"NewMessage\",\"text\":\"hi\"}"]);
    }

    #[test]
    fn reader_refuses_a_non_200_response() {
        let (ended, events) = read(request(serve(
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(),
        )));
        let refused = ended.unwrap_err().to_string();
        assert!(
            refused.contains("stream refused: HTTP/1.1 404"),
            "{refused}"
        );
        assert!(events.is_empty());
    }

    #[test]
    fn stream_fields_follow_the_record_declaration_order() {
        let data: serde_json::Value = serde_json::from_str(
            "{\"event\":\"NewMessage\",\"id\":7,\"sender\":\"Ann\",\"text\":\"hi\",\"mine\":true,\"ratio\":1.5}",
        )
        .expect("event");
        let fields = ["id", "sender", "text", "mine", "ratio", "missing", "event"]
            .iter()
            .map(|field| stream_field(field, &data))
            .collect::<Vec<_>>();
        assert_eq!(fields[0], Ok(ComponentFieldValue::Int(7)));
        assert_eq!(fields[1], Ok(ComponentFieldValue::Str("Ann".into())));
        assert_eq!(fields[2], Ok(ComponentFieldValue::Str("hi".into())));
        assert_eq!(fields[3], Ok(ComponentFieldValue::Bool(true)));
        assert!(matches!(fields[4], Ok(ComponentFieldValue::F32(_))));
        assert!(fields[5]
            .as_ref()
            .unwrap_err()
            .contains("no field `missing`"));
        assert!(StreamStatus::new("/api/stream").path == "/api/stream");
    }
}

impl Drop for NodeDesktopBridge {
    fn drop(&mut self) {
        // PLAN-110（Q8）：读线程随桥停止（它们只持有共享态，不碰会话）。
        if let Some(hub) = &self.streams {
            hub.stop.store(true, Ordering::Relaxed);
        }
    }
}

/// One model value as evidence JSON (a value with no JSON form, such as
/// NaN, is written as null).
fn state_json(value: &AceStateValue) -> serde_json::Value {
    match value {
        AceStateValue::Int(v) => serde_json::json!(v),
        AceStateValue::Bool(v) => serde_json::json!(v),
        AceStateValue::Str(v) => serde_json::json!(v),
        AceStateValue::F32(v) => serde_json::Number::from_f64(*v as f64)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        // PLAN-131 T-18：f64 状态按原值进 JSON（不经 f32 中转）。
        AceStateValue::F64(v) => serde_json::Number::from_f64(*v)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        AceStateValue::I64(v) => serde_json::json!(v),
        AceStateValue::U64(v) => serde_json::json!(v),
        // PLAN-1167: lists are evidence as JSON arrays (element order kept);
        // a record element is an object in field declaration order.
        AceStateValue::List(values) => {
            serde_json::Value::Array(values.iter().map(state_json).collect())
        }
        AceStateValue::Record(fields) => serde_json::Value::Object(
            fields
                .iter()
                .map(|(name, value)| (name.clone(), state_json(value)))
                .collect(),
        ),
    }
}

/// 状态值显示串（宿主显示模型；业务值仍来自 AV）。
fn state_display(v: &AceStateValue) -> String {
    match v {
        AceStateValue::Int(i) => i.to_string(),
        AceStateValue::Bool(b) => b.to_string(),
        AceStateValue::Str(s) => s.clone(),
        AceStateValue::F32(f) => format!("{f}"),
        AceStateValue::F64(f) => format!("{f}"),
        AceStateValue::I64(i) => i.to_string(),
        AceStateValue::U64(u) => u.to_string(),
        // PLAN-1167: the display channel is a string; a list renders its
        // elements deterministically (`[a, b]`).
        AceStateValue::List(values) => format!(
            "[{}]",
            values
                .iter()
                .map(state_display)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        // A record element renders its fields in declaration order.
        AceStateValue::Record(fields) => format!(
            "{{{}}}",
            fields
                .iter()
                .map(|(name, value)| format!("{name}: {}", state_display(value)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

// ---------------------------------------------------------------------------
// 窗口组件（run_app 泛型宿主；tick 受控调用点驱动桥）
// ---------------------------------------------------------------------------

static BRIDGE: OnceLock<RwLock<Option<NodeDesktopBridge>>> = OnceLock::new();

pub fn install_bridge(bridge: NodeDesktopBridge) {
    let cell = BRIDGE.get_or_init(|| RwLock::new(None));
    let mut guard = cell.write().unwrap_or_else(|err| {
        cell.clear_poison();
        err.into_inner()
    });
    *guard = Some(bridge);
}

/// auto-jade PLAN-045：宿主窗口关闭请求交给在途根会话的 `CloseRequest`。
/// 真实关窗（窗口管理器关闭钮 / `WM_DELETE_WINDOW`）不再直接结束进程：
/// 应用可以先提示未保存、被取消，或稍后自行退出。返回 `false` = 没有声明
/// 该处理器的在途根会话（调用方照旧关闭窗口）。
pub fn window_close_request() -> bool {
    with_bridge(NodeDesktopBridge::deliver_close_request).unwrap_or(false)
}

pub fn with_bridge<R>(f: impl FnOnce(&mut NodeDesktopBridge) -> R) -> Option<R> {
    let cell = BRIDGE.get()?;
    let mut guard = cell.write().ok()?;
    guard.as_mut().map(f)
}

/// Removes and returns the currently installed desktop bridge for clean shutdown or test teardown.
pub fn take_bridge() -> Option<NodeDesktopBridge> {
    let cell = BRIDGE.get()?;
    let mut guard = cell.write().ok()?;
    guard.take()
}

#[derive(Clone, Debug)]
pub enum NodeDesktopMsg {
    Click {
        instance: usize,
        target: usize,
    },
    /// B-AV U01：文本输入事件（键入全文经 iced INPUT_TEXT 线程局部暂存，
    /// on() 处理时读取——与 View::Input on_change 的既有机制同口）。
    Type {
        instance: usize,
        target: usize,
    },
    SessionClick {
        session: i32,
        instance: usize,
        target: usize,
    },
    SessionType {
        session: i32,
        instance: usize,
        target: usize,
    },
    Pointer {
        session: i32,
        instance: usize,
        message: String,
        coordinates: Option<(f32, f32)>,
    },
    MediaEvent {
        session: i32,
        instance: usize,
        message: String,
        arg: Option<AceStateValue>,
    },
    PackageClick {
        session: i32,
        instance: usize,
        revision: u64,
        target: usize,
    },
    /// PLAN-120（T-15）：受检编辑器内容变化（`oninput` 目标；不带文本载荷）。
    PackageEditorChange {
        session: i32,
        instance: usize,
        revision: u64,
        target: usize,
    },
    /// PLAN-041: `autodown_editor` content change; text is read from the
    /// editor registry by `text_key` when the event is queued.
    PackageEditorText {
        session: i32,
        instance: usize,
        revision: u64,
        target: usize,
        text_key: String,
    },
    /// PLAN-043 (jade): `code_editor` content change; the text is read from
    /// the code editor registry by `text_key` when the event is queued.
    PackageSourceText {
        session: i32,
        instance: usize,
        revision: u64,
        target: usize,
        text_key: String,
    },
    /// PLAN-041: `autodown_editor` `on "open-wiki-link"` activation.
    PackageEditorLink {
        session: i32,
        instance: usize,
        revision: u64,
        target: usize,
        target_name: String,
        anchor: String,
    },
    /// PLAN-046 (auto-jade): `autodown` `on "open-doc-link"` activation.
    PackageDocLink {
        session: i32,
        instance: usize,
        revision: u64,
        target: usize,
        href: String,
    },
    /// PLAN-120：menubar 的开合。`target` 为空时切换菜单，否则收起。
    MenubarAction {
        session: i32,
        instance: usize,
        revision: u64,
        menu: Vec<usize>,
        target: Option<usize>,
    },
    /// PLAN-132：sheet 的开合（宿主侧状态，按元素路径）。触发器与关闭钮都发它。
    SheetToggle {
        session: i32,
        instance: usize,
        key: Vec<usize>,
    },
    PackagePointer {
        session: i32,
        instance: usize,
        revision: u64,
        target: usize,
        x: f32,
        y: f32,
    },
    /// PLAN-118：canvas tap 命中（onhit 载荷 = 命中元素 id）。
    PackageHit {
        session: i32,
        instance: usize,
        revision: u64,
        target: usize,
        id: String,
    },
    /// PLAN-118：canvas 笔事件（onpenstart/move/end，逻辑坐标）。
    PackagePen {
        session: i32,
        instance: usize,
        revision: u64,
        target: usize,
        x: f32,
        y: f32,
        phase: crate::ui::ace_package_bridge::PenPhase,
    },
    PackageTerminalInput {
        session: i32,
        instance: usize,
        binding: PackageQueuedAction,
        key: String,
    },
    PackageText {
        session: i32,
        instance: usize,
        revision: u64,
        target: usize,
        text: String,
    },
    PackageImageSurface {
        session: i32,
        instance: usize,
        revision: u64,
        target: usize,
        carry: ImageSurfaceCarry,
    },
    PackageFocus {
        session: i32,
        instance: usize,
        revision: u64,
        control: String,
        gained: bool,
    },
    PackageShortcut {
        session: i32,
        message: String,
    },
    /// A controlled media element or seek bar of a checked package reports
    /// (time, duration, play state, end, error, seek position).
    PackageMedia {
        session: i32,
        instance: usize,
        revision: u64,
        target: usize,
        path: Vec<usize>,
        key: MediaKey,
        generation: u64,
        payload: Option<AceStateValue>,
    },
    Widget {
        session: i32,
        instance: usize,
        action: WidgetAction,
    },
    BridgeTick,
}

/// MIN-A-UI 桌面窗口：显示模型渲染自 UI session（AV→FFI 提交的真实值），
/// 点击入 typed 队列，tick 步进桥（poll→AV 重放→apply——全部主线程受控点）。
#[derive(Debug, Default)]
pub struct AceNodeDesktopWindow;

impl Component for AceNodeDesktopWindow {
    type Msg = NodeDesktopMsg;

    fn on_file_hovered(&mut self, path: &std::path::Path) -> bool {
        let value = path.to_string_lossy();
        self.dispatch_named("FileHovered", Some(&value))
    }

    fn on_file_dropped(&mut self, path: &std::path::Path) -> bool {
        let value = path.to_string_lossy();
        self.dispatch_named("FileDropped", Some(&value))
    }

    fn on_files_hovered_left(&mut self) -> bool {
        self.dispatch_named("FilesHoveredLeft", None)
    }

    fn uses_generic_surface_client(&self) -> bool {
        false
    }

    fn drain_desktop_commands(&mut self) -> Vec<String> {
        with_bridge(|bridge| {
            let mut out = Vec::new();
            let count = bridge
                .identities
                .len()
                .max(bridge.last_states.len())
                .max(bridge.instances);
            for instance in 0..count {
                let row = bridge
                    .states(instance)
                    .or_else(|| bridge.last_states.get(instance).cloned())
                    .unwrap_or_default();
                let Some((_, AceStateValue::Str(payload))) =
                    row.iter().find(|(k, _)| k == "__desktop_cmd")
                else {
                    continue;
                };
                if payload.is_empty() {
                    bridge.desktop_cmd_watermark.insert(instance, 0);
                    continue;
                }
                let wm = bridge
                    .desktop_cmd_watermark
                    .get(&instance)
                    .copied()
                    .unwrap_or(0);
                // F-03: Guard UTF-8 char boundary before slicing by byte watermark.
                let tail = if payload.len() >= wm && payload.is_char_boundary(wm) {
                    &payload[wm..]
                } else {
                    payload.as_str()
                };
                if !tail.is_empty() {
                    bridge
                        .desktop_cmd_watermark
                        .insert(instance, payload.len());
                    for line in tail.lines() {
                        let rec = line.trim();
                        if !rec.is_empty() {
                            out.push(rec.to_string());
                        }
                    }
                }
            }
            out
        })
        .unwrap_or_default()
    }

    fn take_focus_request(&mut self) -> Option<crate::ui::component::FocusRequest> {
        let page = with_bridge(|bridge| {
            bridge
                .routes
                .as_deref()
                .and_then(DesktopRoutes::page_session)
        })
        .flatten();
        let mut host = host().write().ok()?;
        let current = current_session_id_of(&host);
        page.into_iter().chain(current).find_map(|session| {
            let front = host.get(session)?;
            if front.closed {
                return None;
            }
            front.focus_request.take()
        })
    }

    fn key_bindings(&self) -> std::collections::HashMap<String, String> {
        let mut bindings = with_bridge(|bridge| {
            bridge
                .shortcuts
                .clone()
                .into_iter()
                .collect::<std::collections::HashMap<_, _>>()
        })
        .unwrap_or_default();
        if widget_keyboard_session().is_some() {
            for key in widgets::KEYS {
                bindings
                    .entry(key.to_string())
                    .or_insert_with(|| key.to_string());
            }
        }
        bindings
    }

    fn key_message(&self, key: &str) -> Option<Self::Msg> {
        with_widget_view(|session, tree, texts, values, state| {
            let action = widgets::keyboard_action(tree, texts, values, state, key)?;
            Some(NodeDesktopMsg::Widget {
                session,
                instance: 0,
                action,
            })
        })
        .flatten()
        .or_else(|| {
            with_bridge(|bridge| {
                let session = bridge.session?;
                let message = lookup_shortcut(&bridge.shortcuts, key)?.clone();
                // PLAN-120：动作声明了 `enabled_if` 且当前为假时不派发。
                bridge
                    .action_enabled(&message)
                    .then(|| NodeDesktopMsg::PackageShortcut { session, message })
            })
            .flatten()
        })
    }

    #[cfg(windows)]
    fn native_accessibility_enabled() -> bool {
        // A routed shell can mount a native control page after the first frame.
        // Windows requires its accessibility adapter before the window is visible.
        widget_keyboard_session().is_some()
            || with_bridge(|bridge| bridge.routes.is_some()).unwrap_or(false)
    }

    #[cfg(windows)]
    fn native_accessibility_tree(&self) -> Option<accesskit::TreeUpdate> {
        with_widget_view(widgets::accessibility_tree)
    }

    #[cfg(windows)]
    fn native_accessibility_message(&self, request: accesskit::ActionRequest) -> Option<Self::Msg> {
        with_widget_view(|session, tree, texts, values, state| {
            let action =
                widgets::accessibility_action(session, tree, texts, values, state, request)?;
            Some(NodeDesktopMsg::Widget {
                session,
                instance: 0,
                action,
            })
        })
        .flatten()
    }

    fn on(&mut self, msg: Self::Msg) {
        match msg {
            NodeDesktopMsg::Click { instance, target } => push_event(instance, target),
            NodeDesktopMsg::Type { instance, target } => {
                // 真实键入全文（iced on_input 暂存）→ 桥注入（push_event
                // + 配对文本，与脚本 TypeText 同一边界）。
                let text = crate::ui::iced::renderer::last_input_text();
                with_bridge(|b| b.inject_text(instance, target, &text));
            }
            NodeDesktopMsg::SessionClick {
                session,
                instance,
                target,
            } => {
                push_session_event(session, instance, target);
            }
            NodeDesktopMsg::SessionType {
                session,
                instance,
                target,
            } => {
                let text = crate::ui::iced::renderer::last_input_text();
                with_bridge(|bridge| {
                    if bridge.session == Some(session) {
                        bridge.inject_text(instance, target, &text);
                    } else if let Some(page) =
                        bridge.routes.as_mut().and_then(|routes| routes.page_mut())
                    {
                        if page.session == Some(session) {
                            page.inject_text(instance, target, &text);
                        }
                    }
                });
            }
            NodeDesktopMsg::Pointer {
                session,
                instance,
                message,
                coordinates,
            } => {
                let args = coordinates.map(|(x, y)| [AceStateValue::F32(x), AceStateValue::F32(y)]);
                with_bridge(|bridge| {
                    bridge.dispatch_host_event(
                        session,
                        instance,
                        &message,
                        args.as_ref().map(|a| a.as_slice()),
                        "ace.desktop.pointer",
                    )
                });
            }
            NodeDesktopMsg::MediaEvent {
                session,
                instance,
                message,
                arg,
            } => {
                with_bridge(|bridge| {
                    bridge.dispatch_host_event(
                        session,
                        instance,
                        &message,
                        arg.as_ref().map(std::slice::from_ref),
                        "ace.desktop.media",
                    )
                });
            }
            NodeDesktopMsg::BridgeTick => {
                // PLAN-1155：受检通知的宿主编排——压栈、到期清扫（node 桌面
                // Component 应用无 desktop shell 的 toast 栈，本拍即其宿主腿）。
                #[cfg(feature = "ace-bridge")]
                {
                    crate::ui::ace_widget_host::checked_toast_step();
                }
                with_bridge(|b| b.step());
            }
            message @ (NodeDesktopMsg::PackageClick { .. }
            | NodeDesktopMsg::PackageEditorChange { .. }
            | NodeDesktopMsg::PackageEditorText { .. }
            | NodeDesktopMsg::PackageSourceText { .. }
            | NodeDesktopMsg::PackageEditorLink { .. }
            | NodeDesktopMsg::PackageDocLink { .. }
            | NodeDesktopMsg::PackagePointer { .. }
            | NodeDesktopMsg::PackageHit { .. }
            | NodeDesktopMsg::PackagePen { .. }
            | NodeDesktopMsg::PackageTerminalInput { .. }
            | NodeDesktopMsg::PackageText { .. }
            | NodeDesktopMsg::PackageImageSurface { .. }
            | NodeDesktopMsg::PackageFocus { .. }
            | NodeDesktopMsg::PackageMedia { .. }) => {
                queue_package_message(message);
            }
            // PLAN-120：menubar 的开合只改宿主侧状态，只对当前会话生效。
            NodeDesktopMsg::MenubarAction {
                session,
                instance,
                menu,
                target,
                ..
            } => {
                with_bridge(|bridge| {
                    if bridge.session == Some(session) {
                        package_view::menubar_toggle(session, instance, &menu, target);
                    }
                });
            }
            // PLAN-132：sheet 开合只改宿主侧状态。状态本身按 (会话, 实例, 元素路径)
            // 键控；不能要求它就是宿主当前选中的会话——路由页有自己的会话，否则切换
            // 被静默丢弃（真窗实测：点击送达但面板不开）。
            NodeDesktopMsg::SheetToggle {
                session,
                instance,
                key,
            } => {
                package_view::sheet_toggle(session, instance, &key);
            }
            NodeDesktopMsg::PackageShortcut { session, message } => {
                with_bridge(|bridge| {
                    if bridge.session == Some(session)
                        && bridge.shortcuts.values().any(|handler| handler == &message)
                        && !bridge.pending_shortcuts.contains(&message)
                    {
                        bridge.pending_shortcuts.push_back(message);
                    }
                });
            }
            NodeDesktopMsg::Widget {
                session,
                instance,
                action,
            } => {
                if let WidgetAction::DispatchButton(target) = action {
                    push_session_event(session, instance, target);
                    return;
                }
                let mut host = host().write().unwrap();
                if let Some(target) = host.get(session) {
                    if target.closed {
                        target.stale_rejected += 1;
                    } else if let Some(state) = target.widget_instances.get_mut(instance) {
                        // PLAN-136（AC-04）：组件面的浮层（sheet/dialog/popover 族）
                        // 关闭后把焦点交还给触发器；三条关闭路径（遮罩、Esc、
                        // 关闭钮）都落到这一个关闭动作上。
                        match &action {
                            widgets::Action::Overlay { key, open: false }
                            | widgets::Action::Collapsible {
                                key,
                                open: false,
                                field: None,
                            } => {
                                package_view::focus_back(session, instance, &[*key]);
                            }
                            _ => {}
                        }
                        state.apply(action);
                    }
                }
            }
        }
    }

    fn tick_interval_ms(&self) -> Option<u32> {
        #[cfg(target_os = "linux")]
        let default_ms = 16;
        #[cfg(not(target_os = "linux"))]
        let default_ms = 20;
        Some(tick_interval_override_ms().unwrap_or(default_ms))
    }

    fn tick_msg(&self) -> Option<Self::Msg> {
        Some(NodeDesktopMsg::BridgeTick)
    }

    fn supports_mcp_fixture(&self) -> bool {
        true
    }

    fn apply_mcp_fixture(&mut self, payload_json: &str) -> crate::ui::mcp_server::FixtureAck {
        let parsed: serde_json::Value = match serde_json::from_str(payload_json) {
            Ok(v) => v,
            Err(e) => {
                return crate::ui::mcp_server::FixtureAck::Error {
                    code: "invalid_schema".into(),
                    message: format!("invalid fixture payload: {e}"),
                };
            }
        };
        let mut patches: Vec<(String, ace_av::age_component::ComponentFieldValue)> = Vec::new();
        if let Some(obj) = parsed.get("state").and_then(|v| v.as_object()) {
            for (k, v) in obj {
                let cv = match v {
                    serde_json::Value::Bool(b) => ace_av::age_component::ComponentFieldValue::Bool(*b),
                    serde_json::Value::Number(n) => {
                        if let Some(i) = n.as_i64() {
                            ace_av::age_component::ComponentFieldValue::Int(i as i32)
                        } else if let Some(f) = n.as_f64() {
                            ace_av::age_component::ComponentFieldValue::F64(f)
                        } else {
                            continue;
                        }
                    }
                    serde_json::Value::String(s) => ace_av::age_component::ComponentFieldValue::Str(s.clone()),
                    _ => continue,
                };
                patches.push((k.clone(), cv));
            }
        }
        let mut trig_name: Option<String> = None;
        let mut trig_args: Vec<AceStateValue> = Vec::new();
        if let Some(ev) = parsed
            .get("trigger")
            .and_then(|t| t.get("event"))
            .and_then(|v| v.as_str())
        {
            let ev = ev.trim();
            if let Some(open) = ev.find('(') {
                if ev.ends_with(')') {
                    trig_name = Some(ev[..open].trim().to_string());
                    let inner = ev[open + 1..ev.len() - 1].trim();
                    if !inner.is_empty() {
                        for part in inner.split(',') {
                            let p = part.trim();
                            if p == "true" {
                                trig_args.push(AceStateValue::Bool(true));
                            } else if p == "false" {
                                trig_args.push(AceStateValue::Bool(false));
                            } else if let Ok(i) = p.parse::<i32>() {
                                trig_args.push(AceStateValue::Int(i));
                            } else if (p.starts_with('"') && p.ends_with('"')) || (p.starts_with('\'') && p.ends_with('\'')) {
                                trig_args.push(AceStateValue::Str(p[1..p.len() - 1].to_string()));
                            } else {
                                trig_args.push(AceStateValue::Str(p.to_string()));
                            }
                        }
                    }
                } else {
                    trig_name = Some(ev.to_string());
                }
            } else if !ev.is_empty() {
                trig_name = Some(ev.to_string());
            }
        }
        let res = with_bridge(|b| {
            let trig = trig_name.as_deref().map(|n| (n, trig_args.as_slice()));
            b.apply_package_fixture(&patches, trig)
        });
        match res {
            Some(Ok(changed)) => crate::ui::mcp_server::FixtureAck::Applied {
                changed,
                trigger: trig_name,
            },
            Some(Err(message)) => crate::ui::mcp_server::FixtureAck::Error {
                code: "fixture_failed".into(),
                message,
            },
            None => crate::ui::mcp_server::FixtureAck::Error {
                code: "backend_unsupported".into(),
                message: "node desktop bridge is not initialized".into(),
            },
        }
    }

    fn state_snapshot(&self) -> std::collections::HashMap<String, auto_val::Value> {
        let mut out = std::collections::HashMap::new();
        if let Ok(h) = host().read() {
            if let Some(session_id) = current_session_id_of(&h) {
                if let Some(s) = h.sessions.iter().find(|s| s.id == session_id && !s.closed) {
                    out.insert(
                        "__ace_applies".to_string(),
                        auto_val::Value::Int(s.applies as i32),
                    );
                    if let Some(frame) = s.package_frame(0) {
                        for (name, val) in frame.model_values() {
                            let mapped = match val {
                                AceStateValue::Int(v) => Some(auto_val::Value::Int(*v)),
                                AceStateValue::I64(v) => Some(auto_val::Value::Int(*v as i32)),
                                AceStateValue::F32(v) => Some(auto_val::Value::Float(*v as f64)),
                                AceStateValue::F64(v) => Some(auto_val::Value::Double(*v)),
                                AceStateValue::Bool(v) => Some(auto_val::Value::Bool(*v)),
                                AceStateValue::Str(v) => Some(auto_val::Value::str(v)),
                                _ => None,
                            };
                            if let Some(v) = mapped {
                                if let Some(bare) = name.strip_prefix("st_") {
                                    out.entry(bare.to_string()).or_insert_with(|| v.clone());
                                }
                                out.insert(name.clone(), v);
                            }
                        }
                    }
                }
            }
        }
        out
    }

    fn view(&self) -> View<Self::Msg> {
        let _view_scope = ViewScope::enter();
        NODE_DESKTOP_FRAMES.fetch_add(1, Ordering::Relaxed);
        // PLAN-1134（T-04，AC-04）：真实绘制边界——把上一枚输入结账。
        settle_input_draw_sample();
        if let Some(slot) = UI_LAST_DRAW.get() {
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(std::time::Instant::now());
            }
        }
        let mounted = with_bridge(|bridge| {
            // Select on the rendering thread before resolving any semantic classes.
            if let (Some(design), Some(states)) = (&bridge.design, bridge.last_states.first()) {
                if let Err(error) = design.publish(states) {
                    if bridge.errors.last() != Some(&error) {
                        bridge.errors.push(error);
                    }
                }
            }
            bridge.routes.as_ref().map(|routes| {
                (
                    routes.outlet_after(),
                    routes.page_session(),
                    routes.error().map(str::to_owned),
                )
            })
        })
        .flatten();
        let Some(shell) = current_session(host_frame) else {
            return View::col()
                .padding(30)
                .child(View::text("ace-node-desktop: no session"))
                .build();
        };
        let mut dialogs = Vec::new();
        let outlet = mounted.map(|(after, page_id, diagnostic)| {
            let page = page_id.and_then(|id| {
                let host = host().read().ok()?;
                host.sessions
                    .iter()
                    .find(|session| session.id == id && !session.closed)
                    .map(host_frame)
            });
            let view = page
                .map(|frame| render_host_frame(frame, None, true, &mut dialogs))
                .or_else(|| diagnostic.map(View::text))
                .unwrap_or_else(View::empty);
            (after, view)
        });
        let routed = outlet.is_some();
        let _ = shell.package_frames.as_slice();
        let content = render_host_frame(shell, outlet, routed, &mut dialogs);
        // PLAN-132（AC-09）：独立窗口的根画布默认覆盖整个客户区——宿主不再
        // 外加留边（页面自带内边距照常生效），主题背景由根画布铺满。
        // 模态弹层是同一棵树的子节点，遮罩按窗口客户区绘制（见 `iced::popover`）。
        View::col()
            .style("w-full h-full bg-background text-foreground")
            .child(content)
            .children(dialogs)
            .build()
    }
}

impl NodeDesktopBridge {
    fn dispatch_host_event(
        &mut self,
        session: i32,
        instance: usize,
        message: &str,
        args: Option<&[AceStateValue]>,
        origin: &str,
    ) {
        if self.session == Some(session) {
            self.apply_host_event(instance, message, args, origin);
            return;
        }
        if let Some(page) = self.routes.as_deref_mut().and_then(DesktopRoutes::page_mut) {
            if page.session == Some(session) {
                select_host_session(session);
                page.apply_host_event(instance, message, args, origin);
                if let Some(shell) = self.session {
                    select_host_session(shell);
                }
                return;
            }
        }
        if let Ok(mut host) = host().write() {
            if let Some(stale) = host.get(session).filter(|session| session.closed) {
                stale.late_dropped += 1;
            }
        }
    }

    fn apply_host_event(
        &mut self,
        instance: usize,
        message: &str,
        args: Option<&[AceStateValue]>,
        origin: &str,
    ) {
        if !self.can_dispatch_to_current_lane() {
            self.errors.push(format!(
                "{origin}: message `{message}` refused without an admitted display lane"
            ));
            return;
        }
        self.dispatch_event(instance, message, args);
    }
}

fn widget_keyboard_session() -> Option<i32> {
    let page = with_bridge(|bridge| {
        bridge
            .routes
            .as_deref()
            .and_then(DesktopRoutes::page_session)
    })
    .flatten();
    let host = host().read().ok()?;
    let session = page.or(current_session_id_of(&host))?;
    host.sessions
        .iter()
        .any(|entry| entry.id == session && !entry.closed && entry.widget_tree.is_some())
        .then_some(session)
}

fn with_widget_view<R>(
    f: impl FnOnce(
        i32,
        &[ace_core::source::age_component::ComponentViewItem],
        &[String],
        &[(String, AceStateValue)],
        &widgets::State,
    ) -> R,
) -> Option<R> {
    let session = widget_keyboard_session()?;
    let host = host().read().ok()?;
    let target = host
        .sessions
        .iter()
        .find(|entry| entry.id == session && !entry.closed)?;
    let tree = target.widget_tree.as_deref()?;
    let state = target.widget_instances.first()?;
    let texts = target.texts.first().map(Vec::as_slice).unwrap_or_default();
    let values = target
        .widget_values
        .first()
        .map(AsRef::as_ref)
        .unwrap_or_default();
    Some(f(session, tree, texts, values, state))
}

struct HostFrame {
    id: i32,
    generation: u64,
    texts: Vec<Vec<String>>,
    states: Vec<Vec<(String, String)>>,
    buttons: Vec<(String, String)>,
    inputs: Vec<(String, bool)>,
    visibility: Vec<Vec<bool>>,
    labels: Vec<Vec<String>>,
    widget_tree: Option<Arc<[ace_core::source::age_component::ComponentViewItem]>>,
    widget_instances: Vec<widgets::State>,
    widget_values: Vec<Arc<[(String, AceStateValue)]>>,
    package_frames: Vec<Arc<PackageFrame>>,
    package_images: Option<Arc<package_images::PackageImages>>,
}

fn host_frame(session: &HostSession) -> HostFrame {
    HostFrame {
        id: session.id,
        generation: session.generation,
        texts: session.texts.clone(),
        states: session.states.clone(),
        buttons: session.buttons.clone(),
        inputs: session.inputs.clone(),
        visibility: session.visibility.clone(),
        labels: session.labels.clone(),
        widget_tree: session.widget_tree.clone(),
        widget_instances: session.widget_instances.clone(),
        widget_values: session.widget_values.clone(),
        package_frames: session.package_frames.clone(),
        package_images: session.package_images.clone(),
    }
}

fn render_host_frame(
    frame: HostFrame,
    mut outlet: Option<(usize, View<NodeDesktopMsg>)>,
    routed: bool,
    dialogs: &mut Vec<View<NodeDesktopMsg>>,
) -> View<NodeDesktopMsg> {
    let HostFrame {
        id,
        generation,
        texts,
        states,
        buttons,
        inputs,
        visibility,
        labels,
        widget_tree,
        widget_instances,
        widget_values,
        package_frames,
        package_images,
    } = frame;
    if widget_tree.is_none() && !package_frames.is_empty() {
        let actions = with_bridge(|bridge| bridge.actions.clone()).unwrap_or_default();
        if let [frame] = package_frames.as_slice() {
            if (!routed || outlet.is_some()) && package_view::owns_viewport(frame) {
                let page = outlet.as_ref().map(|(_, page)| page);
                return package_view::view(
                    id,
                    0,
                    frame,
                    package_images.as_deref(),
                    page,
                    routed,
                    dialogs,
                    &actions,
                )
                .with_selection_instance(View::<NodeDesktopMsg>::selection_instance_hash(
                    &format!("ace-pkg:{id}:0"),
                ));
            }
        }
        let views = package_frames.iter().enumerate().map(|(index, frame)| {
            let page = if index == 0 {
                outlet.take().map(|(_, page)| page)
            } else {
                None
            };
            package_view::view(
                id,
                index,
                frame,
                package_images.as_deref(),
                page.as_ref(),
                routed,
                dialogs,
                &actions,
            )
            .with_selection_instance(View::<NodeDesktopMsg>::selection_instance_hash(
                &format!("ace-pkg:{id}:{index}"),
            ))
        });
        let content = View::col().children(views).build();
        return if routed {
            content
        } else {
            View::scrollable(content).build()
        };
    }
    if let Some(tree) = widget_tree {
        let children =
            widget_instances
                .iter()
                .enumerate()
                .map(|(instance, widget_state)| {
                    let text = texts.get(instance).map(Vec::as_slice).unwrap_or_default();
                    let values = widget_values
                        .get(instance)
                        .map(AsRef::as_ref)
                        .unwrap_or_default();
                    let rendered = widgets::view(id, instance, &tree, text, values, widget_state)
                        .with_selection_instance(View::<NodeDesktopMsg>::selection_instance_hash(
                            &format!("ace-widget:{id}:{instance}"),
                        ));
                    let source_buttons = widget_state.source_button_count();
                    if source_buttons == buttons.len() {
                        return rendered;
                    }
                    let extra = buttons.iter().enumerate().skip(source_buttons).map(
                        |(target, (label, _))| {
                            View::button_styled(
                                label.clone(),
                                NodeDesktopMsg::SessionClick {
                                    session: id,
                                    instance,
                                    target,
                                },
                                "px-3 py-1.5 rounded-lg bg-primary text-primary-foreground",
                            )
                        },
                    );
                    View::col().child(rendered).children(extra).build()
                });
        return View::scrollable(View::col().children(children).build()).build();
    }
    let mut root = View::col().spacing(10).child(View::text_styled(
        &format!("session generation {generation}"),
        "text-sm",
    ));
    for i in 0..texts.len().max(states.len()) {
        let mut col = View::col().spacing(6);
        col = col.child(View::text_styled(
            &format!("instance {i}"),
            "text-lg font-semibold",
        ));
        for (leaf, text) in texts.get(i).into_iter().flatten().enumerate() {
            if outlet.as_ref().is_some_and(|(after, _)| *after == leaf) {
                col = col.child(outlet.take().expect("outlet present").1);
            }
            // PLAN-104：条件分支的隐藏叶不渲染（可见性按实例状态求值）。
            let shown = visibility
                .get(i)
                .and_then(|row| row.get(leaf))
                .copied()
                .unwrap_or(true);
            if shown {
                col = col.child(View::text(format!("t{leaf}: {text}")));
            }
        }
        for (_slot, (name, value)) in states.get(i).into_iter().flatten().enumerate() {
            col = col.child(View::text(format!("{name} = {value}")));
        }
        // PLAN-104：元素 label（`h2 .title` / `span "✓"` 族）展示行——仅显示。
        for label in labels.get(i).into_iter().flatten() {
            col = col.child(View::text(format!("· {label}")));
        }
        // B-AV U01：输入目标（受控单向数据流——显示值=该实例状态行，
        // 键入→Type 消息→typed 队列→AV 重放→apply→回显）。
        for (idx, (field, _numeric)) in inputs.iter().enumerate() {
            let value = states
                .get(i)
                .and_then(|row| row.iter().find(|(n, _)| n == field).map(|(_, v)| v.clone()))
                .unwrap_or_default();
            col = col.child(
                View::input(format!("{field}:"))
                    .value(value)
                    .on_change(NodeDesktopMsg::SessionType {
                        session: id,
                        instance: i,
                        target: buttons.len() + idx,
                    })
                    .build(),
            );
        }
        let mut row = View::row().spacing(8);
        for (target, (label, _msg)) in buttons.iter().enumerate() {
            row = row.child(View::button_styled(
                label.clone(),
                NodeDesktopMsg::SessionClick {
                    session: id,
                    instance: i,
                    target,
                },
                "px-3 py-1.5 rounded-lg bg-primary text-primary-foreground",
            ));
        }
        col = col.child(row.build());
        if let Some((_, page)) = outlet.take() {
            col = col.child(page);
        }
        root = root.child(col.build());
    }
    root.build()
}

/// PLAN-300 (AACE-U2): Lightweight zero-RACE view descriptor extractor for AACE AAV
/// widget sources. Extracts the top-level widget/node/app name and `button "..." { ... onclick: Msg ... }`
/// specs inside `view { ... }` without touching any RACE compiler crate.
fn extract_aace_view_descriptor(src: &str, fallback_name: &str) -> (String, Vec<ButtonSpec>) {
    let mut node_name = fallback_name.to_string();
    for line in src.lines() {
        let trimmed = line.trim();
        for kw in ["widget ", "node ", "app "] {
            if let Some(rest) = trimmed.strip_prefix(kw) {
                let ident: String = rest
                    .trim_start()
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if !ident.is_empty() {
                    node_name = ident;
                    break;
                }
            }
        }
        if node_name != fallback_name {
            break;
        }
    }

    let mut buttons = Vec::new();
    let mut in_view = false;
    let mut view_depth: i32 = 0;
    let mut pending_button_label: Option<String> = None;
    let mut button_depth: i32 = 0;

    for raw_line in src.lines() {
        let line = raw_line.split("//").next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let opens = line.chars().filter(|&c| c == '{').count() as i32;
        let closes = line.chars().filter(|&c| c == '}').count() as i32;

        if !in_view {
            if (line.starts_with("fn view") || line.starts_with("view ") || line.starts_with("view{"))
                && opens > 0
            {
                in_view = true;
                view_depth = opens - closes;
            }
            continue;
        }

        if let Some(rest) = line
            .strip_prefix("button ")
            .or_else(|| line.strip_prefix("button("))
        {
            let label = extract_first_quoted_string(rest).unwrap_or_default();
            if let Some(msg) = extract_onclick_message(rest) {
                buttons.push(ButtonSpec {
                    label,
                    msg,
                    payload: None,
                });
            } else if opens > closes {
                pending_button_label = Some(label);
                button_depth = opens - closes;
            }
        } else if let Some(label) = pending_button_label.clone() {
            if let Some(msg) = extract_onclick_message(line) {
                buttons.push(ButtonSpec {
                    label,
                    msg,
                    payload: None,
                });
                pending_button_label = None;
                button_depth = 0;
            } else {
                button_depth += opens - closes;
                if button_depth <= 0 {
                    pending_button_label = None;
                    button_depth = 0;
                }
            }
        }

        view_depth += opens - closes;
        if view_depth <= 0 {
            in_view = false;
            pending_button_label = None;
            button_depth = 0;
        }
    }

    (node_name, buttons)
}

fn extract_first_quoted_string(input: &str) -> Option<String> {
    let start = input.find('"')?;
    let mut out = String::new();
    let mut escaped = false;
    for ch in input[start + 1..].chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn extract_onclick_message(input: &str) -> Option<String> {
    let idx = input.find("onclick")?;
    let after = input[idx + "onclick".len()..].trim_start();
    let after = after.strip_prefix(':')?.trim_start();
    let after = after.strip_prefix('.').unwrap_or(after);
    let msg: String = after
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    (!msg.is_empty()).then_some(msg)
}

/// PLAN-300 (AACE-U2): Pure-Auto AACE AAV desktop window entry (`AUTO_UI_IMPL=auto`,
/// `AUTO_UI_ENGINE=ace`). Compiles & mounts via `NodeDesktopBridge::load_aace_aav` and
/// runs the shared Iced window loop with ZERO RACE invocations.
pub fn run_ace_node_desktop_aace_aav_ui(
    sdk: auto_host_runtime::aace_cli::ValidatedAaceSdk,
    entry_path: &std::path::Path,
    cache_dir: &std::path::Path,
    instances: usize,
) -> Result<(), String> {
    let effective_instances = std::env::var("AUTO_UI_INSTANCES")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(instances);
    let bridge =
        NodeDesktopBridge::load_aace_aav(sdk, entry_path, cache_dir, effective_instances)?;
    run_node_desktop_window(bridge, None)
}

/// MIN-A-UI 入口（`AUTO_UI_ENGINE=ace` 消费）：装载→open（FFI 实效果）→
/// run_app 真窗（tick 驱动受控事件循环）。窗口阻塞至关闭。
pub fn run_ace_node_desktop_ui(src: &str, path: &str, instances: usize) -> Result<(), String> {
    run_ace_node_desktop_ui_with_access(src, path, instances, None)
}

pub(crate) fn run_ace_node_desktop_ui_with_access(
    src: &str,
    path: &str,
    instances: usize,
    access: Option<(
        &std::path::Path,
        auto_host_runtime::file_session::FileWritePermissions,
    )>,
) -> Result<(), String> {
    // Prepare real project sources (e.g. `use themes.themes:` in 001/002/005/010)
    // using the nearest `pac.at` root; preparation errors are surfaced as named
    // failures rather than silently falling back to unprepared source.
    let effective_instances = std::env::var("AUTO_UI_INSTANCES")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(instances);
    let imports_backend =
        super::ace_source_prep::source_imports_app_backend(std::path::Path::new(path), src)?;
    let single_file_app_pkg = !imports_backend
        && ace_core::source::age_component::project_component_candidates(src).is_ok_and(|nodes| {
            nodes.first().is_some_and(|n| n.name.name == "App")
                && nodes.iter().any(|n| {
                    unsupported_widget_condition(&n.view.tree, false).is_some()
                        || view_needs_package_lane(&n.view.tree)
                        || n.fields.iter().any(|f| f.name == "interval")
                })
        });
    let bridge = if single_file_app_pkg {
        NodeDesktopBridge::load_single_file_app_package(src, path, effective_instances)?
    } else {
        let prepared = if imports_backend {
            src.to_string()
        } else if let Some(root) = std::path::Path::new(path)
            .ancestors()
            .find(|p| p.join("pac.at").is_file())
        {
            crate::ui::ace_source_prep::prepare_component_source(root, src)
                .map_err(|e| format!("ace.desktop/source-prep: {e}"))?
                .source
        } else {
            src.to_string()
        };
        NodeDesktopBridge::load(&prepared, path, effective_instances)?
    };
    run_node_desktop_window(bridge, access)
}

/// Parse minimal tick-script steps (`tick:click:inst:target`, `tick:clickmsg:inst:msg`,
/// `tick:type:inst:target:text`, `tick:send:inst:msg[:value]`, `tick:close`,
/// `tick:late`, `tick:reopen`) for automated CLI window verification (`AUTO_UI_SCRIPT`).
/// `await-click:inst:msg` and `await-type:inst:msg:text` run in order after
/// the previous scripted input settles and the named binding is enabled.
/// A final `await-page:inst:msg` also requires the exact message plus LF
/// followed by EOF on a redirected verification stdin.
fn parse_env_script(spec: &str) -> Result<Vec<(usize, ScriptStep)>, String> {
    let parse_u = |raw: Option<&str>, label: &str, part: &str| -> Result<usize, String> {
        raw.ok_or_else(|| format!("AUTO_UI_SCRIPT: missing {label} in `{part}`"))?
            .parse::<usize>()
            .map_err(|_| format!("AUTO_UI_SCRIPT: invalid {label} in `{part}`"))
    };
    let mut out = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let mut fields = part.split(':');
        let tick = parse_u(fields.next(), "tick", part)?;
        let action = fields.next().unwrap_or("");
        if matches!(out.last(), Some((_, ScriptStep::AwaitPage { .. }))) {
            return Err("AUTO_UI_SCRIPT: await-page must be the final step".into());
        }
        let step = match action {
            "await-page" => {
                let instance = parse_u(fields.next(), "instance", part)?;
                let message = fields.next().unwrap_or("");
                if tick == 0 || out.iter().any(|(t, _)| *t >= tick)
                    || fields.next().is_some() || message.is_empty() || message.len() > 128
                    || !message.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    return Err("AUTO_UI_SCRIPT: invalid await-page tick or message".into());
                }
                ScriptStep::AwaitPage {
                    instance, message: message.into(), released: Arc::new(OnceLock::new()), queued: None,
                }
            }
            "click" => {
                let instance = parse_u(fields.next(), "instance", part)?;
                let target = parse_u(fields.next(), "target", part)?;
                ScriptStep::Click { instance, target }
            }
            "clickmsg" | "clickpagemsg" => {
                let instance = parse_u(fields.next(), "instance", part)?;
                let message = fields.collect::<Vec<_>>().join(":");
                if message.is_empty() {
                    return Err(format!("AUTO_UI_SCRIPT: {action} needs a message name"));
                }
                if action == "clickpagemsg" {
                    ScriptStep::ClickPageMessage { instance, message }
                } else {
                    ScriptStep::ClickMessage { instance, message }
                }
            }
            "type" => {
                let instance = parse_u(fields.next(), "instance", part)?;
                let target = parse_u(fields.next(), "target", part)?;
                let text = fields.collect::<Vec<_>>().join(":");
                ScriptStep::TypeText {
                    instance,
                    target,
                    text,
                }
            }
            "await-click" | "await-type" => {
                let instance = parse_u(fields.next(), "instance", part)?;
                let message = fields.next().filter(|m| !m.is_empty())
                    .ok_or_else(|| format!("AUTO_UI_SCRIPT: missing message in `{part}`"))?;
                let text = (action == "await-type").then(|| fields.collect::<Vec<_>>().join(":"));
                ScriptStep::AwaitAction { instance, message: message.to_string(), text }
            }
            "send" => {
                // `tick:send:instance:Message[:value]`：向该实例的受控入口送消息。
                // 无值 = unit；整数 = int；有限浮点 = float；其余 = str（保留含冒号文本）。
                let instance = parse_u(fields.next(), "instance", part)?;
                let message = fields
                    .next()
                    .filter(|m| !m.is_empty())
                    .ok_or_else(|| format!("AUTO_UI_SCRIPT: missing message in `{part}`"))?;
                let raw = fields.collect::<Vec<_>>().join(":");
                let value = if raw.is_empty() {
                    SendValue::Unit
                } else if let Ok(num) = raw.parse::<i64>() {
                    SendValue::Int(num)
                } else if let Ok(num) = raw.parse::<f64>() {
                    if num.is_finite() {
                        SendValue::Float(num)
                    } else {
                        SendValue::Text(raw)
                    }
                } else {
                    SendValue::Text(raw)
                };
                ScriptStep::Send {
                    instance,
                    message: message.to_string(),
                    value,
                }
            }
            "close" => ScriptStep::Close,
            "late" => ScriptStep::LateClick,
            "reopen" => ScriptStep::Reopen,
            other => {
                return Err(format!("AUTO_UI_SCRIPT: unknown action `{other}`"));
            }
        };
        out.push((tick, step));
    }
    Ok(out)
}

fn page_confirmation(input: impl std::io::Read, expected: &str) -> bool {
    use std::io::Read;
    let mut bytes = Vec::new();
    input.take(expected.len() as u64 + 2).read_to_end(&mut bytes).is_ok()
        && bytes.strip_suffix(b"\n") == Some(expected.as_bytes())
}

/// The tool's ordinary quit/surface stream and the bounded confirmation
/// cannot race for stdin. Only an explicitly scripted evidence process
/// reserves this stream.
pub fn verification_owns_stdin() -> bool {
    std::env::var("AUTO_UI_EVIDENCE_PATH").is_ok_and(|path| !path.trim().is_empty())
        && std::env::var("AUTO_UI_SCRIPT").is_ok_and(|spec| {
            parse_env_script(&spec).is_ok_and(|steps| {
                matches!(steps.last(), Some((_, ScriptStep::AwaitPage { .. })))
            })
        })
}

fn arm_page_confirmation(steps: &[(usize, ScriptStep)]) -> Result<bool, String> {
    use std::io::IsTerminal;
    let Some((_, ScriptStep::AwaitPage { message, released, .. })) = steps.last()
    else { return Ok(false) };
    if std::env::var("AUTO_UI_EVIDENCE_PATH").map_or(true, |path| path.trim().is_empty())
        || std::io::stdin().is_terminal()
    {
        return Err("AUTO_UI_SCRIPT: await-page needs evidence and redirected stdin".into());
    }
    let expected = message.clone();
    let release = Arc::clone(released);
    std::thread::spawn(move || {
        let _ = release.set(page_confirmation(std::io::stdin().lock(), &expected));
    });
    Ok(true)
}

/// 解析 `pac.at` 单行标量值：支持成对 `"..."` / `'...'` 引号串或非空白裸路径；
/// 未闭合引号返回 `None`（避免静默截断）。
fn parse_pac_scalar_value(raw: &str) -> Option<String> {
    let val = raw.trim();
    if let Some(rest) = val.strip_prefix('"') {
        let end = rest.find('"')?;
        return Some(rest[..end].to_string());
    }
    if let Some(rest) = val.strip_prefix('\'') {
        let end = rest.find('\'')?;
        return Some(rest[..end].to_string());
    }
    // 裸值：剥离行尾注释并拒非字符串字面量（如 `false`/`true`）。
    let without_slash = val.split_once("//").map_or(val, |(head, _)| head);
    let bare = without_slash
        .split_once('#')
        .map_or(without_slash, |(head, _)| head)
        .trim();
    if bare.is_empty() || matches!(bare, "true" | "false" | "null" | "nil") {
        return None;
    }
    Some(bare.to_string())
}

/// PLAN-064 A20：读取项目 `pac.at` 顶层 `media_root:` 声明。先按当前目录解析相对
/// `app_at` 路径再向上定位 `pac.at`；仅当 `pac.at` 显式声明合法字符串 `media_root:`
/// 时返回 `Some((app_id, pac_root))`（空串 → `None`）；非媒体项目返回 `None`（零行为变化）。
fn resolve_pac_media_decl(app_at: &std::path::Path) -> Option<(String, Option<String>)> {
    let abs_app = if app_at.is_absolute() {
        app_at.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(app_at)
    };
    let project = abs_app.ancestors().find(|p| p.join("pac.at").is_file())?;
    let pac = std::fs::read_to_string(project.join("pac.at")).ok()?;
    let mut name: Option<String> = None;
    let mut media_root: Option<Option<String>> = None;
    let mut in_block_comment = false;
    for (idx, raw_line) in pac.lines().enumerate() {
        let raw = if idx == 0 {
            raw_line.strip_prefix('\u{feff}').unwrap_or(raw_line)
        } else {
            raw_line
        };
        if in_block_comment {
            if raw.contains("*/") {
                in_block_comment = false;
            }
            continue;
        }
        if raw.starts_with(char::is_whitespace) {
            continue;
        }
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        if line.starts_with("/*") {
            if !line.contains("*/") {
                in_block_comment = true;
            }
            continue;
        }
        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let Some(parsed) = parse_pac_scalar_value(val) else {
            continue;
        };
        match key {
            "name" if !parsed.is_empty() => name = Some(parsed),
            "media_root" => {
                let root = (!parsed.trim().is_empty()).then_some(parsed);
                media_root = Some(root);
            }
            _ => {}
        }
    }
    let root = media_root?;
    let app_id = name
        .or_else(|| {
            project
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "media-app".to_string());
    Some((app_id, root))
}

/// PLAN-064 A20：受检回环媒体代理守卫——Drop 时调用 `remove_app(&app_id)` 摘除
/// 媒体路由，防止长驻进程或早退路径继续对外提供陈旧媒体索引。
struct PacMediaProxyGuard {
    proxy: crate::native_proxy::RunningProxy,
    app_id: String,
}

impl Drop for PacMediaProxyGuard {
    fn drop(&mut self) {
        self.proxy.remove_app(&self.app_id);
    }
}

/// PLAN-064 A20：为声明了 `media_root:` 的项目启动临时端口回环媒体代理并构造
/// `/api/` 前缀重写器。根解析严格遵循 `AUTO_MEDIA_ROOT` 优先 → `pac.at` `media_root`
/// → 诚实空（与 `030-video-player/SPEC.md` 一致）；非媒体项目返回 `Ok(None)`。
fn start_pac_media_proxy(
    app_at: &std::path::Path,
) -> Result<Option<(PacMediaProxyGuard, Box<dyn Fn(&str) -> String + Sync>)>, String> {
    let env_root = std::env::var("AUTO_MEDIA_ROOT").ok();
    start_pac_media_proxy_with_env_root(app_at, env_root.as_deref())
}

fn start_pac_media_proxy_with_env_root(
    app_at: &std::path::Path,
    env_root: Option<&str>,
) -> Result<Option<(PacMediaProxyGuard, Box<dyn Fn(&str) -> String + Sync>)>, String> {
    let Some((app_id, pac_media_root)) = resolve_pac_media_decl(app_at) else {
        return Ok(None);
    };
    let effective_root = env_root
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .or(pac_media_root);
    // 分配 OS 临时端口，避免占用 DEFAULT_PROXY_PORT (3358)。
    let ephemeral_port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map(|addr| addr.port())
        .unwrap_or(0);
    let proxy = crate::native_proxy::start(crate::native_proxy::BackProxyConfig {
        lazy_sessions: false,
        port: ephemeral_port,
        sessions: Vec::new(),
        native_media: vec![crate::native_proxy::NativeMediaApp {
            app_id: app_id.clone(),
            media_root: effective_root,
        }],
        native_photos: Vec::new(),
    })
    .map_err(|error| format!("ace media back proxy start failed: {error}"))?;
    let origin = format!("http://127.0.0.1:{}", proxy.port);
    eprintln!(
        "[ace-desktop] media proxy for `{app_id}` at {}",
        proxy.base_url_for(&app_id)
    );
    let rewrite_app_id = app_id.clone();
    let rewrite: Box<dyn Fn(&str) -> String + Sync> = Box::new(move |source| {
        auto_host_runtime::back_prefix::prefix_api_url_literals(source, &origin, &rewrite_app_id)
    });
    Ok(Some((PacMediaProxyGuard { proxy, app_id }, rewrite)))
}

/// PLAN-1134（T-03，G-01）：**产品多单元**入口——`auto run` 对带兄弟单元的
/// 工程走 `load_app`（入口 + `src/front` 兄弟单元 + store 预处理 + 后端契约），
/// 而不是单源 `load`。单文件源仍走 `load`；两条路都不静默回退旧 VM。
/// PLAN-064 A20：仅对 `pac.at` 声明 `media_root:` 的项目启临时端口回环媒体代理
/// 并按 `prefix_api_url_literals` 前缀化 `Http.*` 相对 `/api/`；其余非媒体应用
/// 保持恒等重写（继续沿 `UiHttpProvider` 的受检 split/merged 路由，零行为变化）。
pub(crate) fn run_ace_node_desktop_app_ui_with_access(
    app_at: &std::path::Path,
    instances: usize,
    access: Option<(
        &std::path::Path,
        auto_host_runtime::file_session::FileWritePermissions,
    )>,
) -> Result<(), String> {
    let effective_instances = std::env::var("AUTO_UI_INSTANCES")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(instances);
    let (_media_proxy_guard, rewrite): (
        Option<PacMediaProxyGuard>,
        Box<dyn Fn(&str) -> String + Sync>,
    ) = match start_pac_media_proxy(app_at)? {
        Some((guard, rewrite)) => (Some(guard), rewrite),
        None => (None, Box::new(|source| source.to_string())),
    };
    let mut bridge = NodeDesktopBridge::load_app(app_at, effective_instances, rewrite.as_ref())?;
    if bridge.needs_todo_service() {
        if let Some(project) = app_at
            .ancestors()
            .find(|dir| dir.join("src/back/api.at").is_file())
        {
            use ase_m0::todo_service::{RealmId, ServiceBinding, TODO_APP, TODO_VERSION};
            use ase_m0::{Registry, RegistryApp};
            let registry = Registry {
                dir: project.to_path_buf(),
                apps: vec![RegistryApp {
                    identity: TODO_APP.into(),
                    version: TODO_VERSION.into(),
                    package: "todo".into(),
                    root: "src/back".into(),
                    entry: "api".into(),
                    sources: vec!["api.at".into(), "db.at".into()],
                    capabilities: Vec::new(),
                }],
            };
            let code_root = std::env::temp_dir()
                .join(format!("ace-desktop-todo-code-{}", std::process::id()));
            let service = ServiceBinding::new(registry, code_root);
            bridge.install_todo_service(service, RealmId(1))?;
        }
    }
    run_node_desktop_window(bridge, access)
}

/// A desktop launch must never fall back to a local window on transport failure.
fn run_desktop_rq(endpoint: std::ffi::OsString) -> Result<(), String> {
    use super::desktop_protocol::client_entry::{ClientOpts, ClientTarget};
    use super::desktop_protocol::message::FrameMode;

    let required = |key| std::env::var(key).ok().filter(|s| !s.is_empty())
        .ok_or_else(|| format!("desktop RQ: missing {key}"));
    let endpoint = endpoint.into_string().ok().filter(|s| !s.is_empty())
        .ok_or("desktop RQ: invalid endpoint")?;
    let app_name = required("AUTO_OS_RQ_APP")?;
    let route = required("AUTO_OS_RQ_ROUTE")?;
    let size = crate::ui::iced::renderer::startup_window_size();
    let opts = ClientOpts {
        title: std::env::var("AUTO_VM_TITLE").unwrap_or_else(|_| app_name.clone()),
        app_name,
        width: size.width,
        height: size.height,
        frame_mode: FrameMode::Commands,
        auto_downgraded: false,
        remote: true,
    };
    run_node_desktop_rq_with_target(
        opts,
        ClientTarget::Desktop {
            endpoint,
            app_name: route,
        },
    )
}

/// Standalone RQ client seam for checked AV sessions (`auto run -r av --av-window rq`).
/// Never creates or falls back to a local Iced window if the RQ host is unreachable.
fn run_standalone_rq_av() -> Result<(), String> {
    use super::desktop_protocol::client_entry::{ClientOpts, ClientTarget};
    use super::desktop_protocol::message::FrameMode;

    let app_name = std::env::var("AUTO_OS_RQ_APP")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            with_bridge(|b| {
                let n = b.node_name.trim();
                (!n.is_empty()).then(|| n.to_string())
            })
            .flatten()
        })
        .unwrap_or_else(|| "auto-av".to_string());
    let size = crate::ui::iced::renderer::startup_window_size();
    let opts = ClientOpts {
        title: std::env::var("AUTO_VM_TITLE").unwrap_or_else(|_| app_name.clone()),
        app_name: app_name.clone(),
        width: size.width,
        height: size.height,
        frame_mode: FrameMode::Commands,
        auto_downgraded: false,
        remote: true,
    };
    let target = ClientTarget::Rqhost {
        wellknown: super::desktop_protocol::rqhost::wellknown_pipe(),
        app_name,
    };
    run_node_desktop_rq_with_target(opts, target)
}

/// Runs the currently installed checked AV desktop session against an explicit RQ target
/// (`ClientTarget::Rqhost` or `ClientTarget::Desktop` or test pipe) using DisplayList v2
/// (`remote: true`), without opening any local window.
pub fn run_node_desktop_rq_with_target(
    opts: super::desktop_protocol::client_entry::ClientOpts,
    target: super::desktop_protocol::client_entry::ClientTarget,
) -> Result<(), String> {
    super::desktop_protocol::client_entry::run_native_client(AceNodeDesktopWindow, opts, target)
}

/// 装载完成后的公共收尾：打开会话、运行、关闭。
fn run_node_desktop_window(
    mut bridge: NodeDesktopBridge,
    access: Option<(
        &std::path::Path,
        auto_host_runtime::file_session::FileWritePermissions,
    )>,
) -> Result<(), String> {
    if let Ok(spec) = std::env::var("AUTO_UI_SCRIPT") {
        if !spec.trim().is_empty() {
            bridge.install_script(parse_env_script(&spec)?);
        }
    }
    let awaits_page = arm_page_confirmation(&bridge.script)?;
    match access {
        Some((root, writes)) => bridge.open_with_file_access(root, writes)?,
        None => bridge.open()?,
    };
    // Keep the selection local to this window through Iced conversion and RQ drawing.
    let _scope = bridge.design.as_ref().map(|_| {
        use super::style::theme::{install_theme_scope, ThemeScope};
        install_theme_scope(ThemeScope::capture())
    });
    let requires_script_completion = bridge.expected_awaited_events() > 0;
    install_bridge(bridge);
    use crate::ui::iced::renderer::{host_exit_window_begin, run_app_with_theme, shadcn_theme};
    use crate::ui::style::theme::{dark_mode, set_dark_mode, theme_pref_from_env};
    // Establish host-exit baseline and reset frame counter BEFORE spawning any
    // evidence watcher so `request_host_exit()` can never race ahead of
    // `host_exit_window_begin()`.
    NODE_DESKTOP_FRAMES.store(0, std::sync::atomic::Ordering::SeqCst);
    host_exit_window_begin();
    let window_exited = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let evidence_watcher = std::env::var("AUTO_UI_EVIDENCE_PATH")
        .ok()
        .filter(|p| !p.trim().is_empty())
        .map(|evidence_path| {
            let hold_ms = std::env::var("AUTO_UI_HOLD_MS")
                .ok()
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(10_000)
                .max(1000);
            let min_frames = std::env::var("AUTO_UI_MIN_FRAMES")
                .ok()
                .and_then(|v| v.trim().parse::<usize>().ok())
                .unwrap_or(4);
            let exited_flag = std::sync::Arc::clone(&window_exited);
            std::thread::spawn(move || -> Result<(), String> {
                let deadline =
                    std::time::Instant::now() + std::time::Duration::from_millis(hold_ms);
                let (completed, exited_early) = loop {
                    let exited_early = exited_flag.load(std::sync::atomic::Ordering::SeqCst);
                    if awaits_page && with_bridge(|b| b.page_release_denied()).unwrap_or(false) {
                        crate::ui::iced::renderer::request_host_exit();
                        return Err("AUTO_UI_SCRIPT: rejected await-page confirmation".into());
                    }
                    let frames = NODE_DESKTOP_FRAMES.load(std::sync::atomic::Ordering::Relaxed);
                    let settled = (!exited_early || requires_script_completion || awaits_page)
                        && with_bridge(|b| b.script_settled()).unwrap_or(false);
                    if settled && frames >= min_frames {
                        break (true, exited_early);
                    }
                    if exited_early || std::time::Instant::now() >= deadline {
                        break (false, exited_early);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(40));
                };
                if completed && awaits_page {
                    // A confirmation already waits for real input consumption.
                    // Observe a subsequent stable draw when available, keeping
                    // the existing grace period for an idle window.
                    let first = NODE_DESKTOP_FRAMES.load(std::sync::atomic::Ordering::Relaxed);
                    let grace = std::time::Instant::now() + std::time::Duration::from_millis(250);
                    while std::time::Instant::now() < grace {
                        if NODE_DESKTOP_FRAMES.load(std::sync::atomic::Ordering::Relaxed) > first
                            && with_bridge(|b| b.route_requests.is_empty() && b.script_settled())
                                .unwrap_or(false)
                        {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                } else if completed {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
                let json = with_bridge(|b| b.evidence())
                    .unwrap_or_else(|| serde_json::json!({"error": "bridge gone"}));
                let write_res = std::fs::write(
                    &evidence_path,
                    serde_json::to_string_pretty(&json).unwrap_or_default(),
                )
                .map_err(|e| format!("write evidence `{evidence_path}`: {e}"));
                if !exited_early {
                    crate::ui::iced::renderer::request_host_exit();
                }
                write_res?;
                if !completed && exited_early && (requires_script_completion || awaits_page) {
                    return Err("node desktop window closed before the script settled".into());
                }
                if !completed && !exited_early {
                    let frames = NODE_DESKTOP_FRAMES.load(std::sync::atomic::Ordering::Relaxed);
                    return Err(format!(
                        "node desktop verification deadline reached (frames={frames}, min_frames={min_frames}, script_settled={})",
                        with_bridge(|b| b.script_settled()).unwrap_or(false)
                    ));
                }
                Ok(())
            })
        });
    #[cfg(windows)]
    let _pointer_clock = std::env::var_os("AUTO_OS_RQ_ENDPOINT").is_none()
        .then(crate::ui::iced::native_pointer_time::Capture::start);
    let previous_dark = dark_mode();
    let dark = match theme_pref_from_env() {
        "light" => false,
        "system" => crate::ui::system_theme::system_prefers_dark().unwrap_or(previous_dark),
        _ => true,
    };
    set_dark_mode(dark);
    let result = if let Some(endpoint) = std::env::var_os("AUTO_OS_RQ_ENDPOINT") {
        run_desktop_rq(endpoint)
    } else if let Some(mode) = std::env::var_os("AUTO_UI_AV_WINDOW") {
        let mode_str = mode.to_string_lossy();
        match mode_str.trim().to_ascii_lowercase().as_str() {
            "" | "independent" => run_app_with_theme::<AceNodeDesktopWindow>(shadcn_theme(dark))
                .map_err(|e| format!("node desktop window: {e:?}")),
            "rq" => {
                if cfg!(target_os = "linux") || std::env::var_os("AUTO_UI_ALLOW_RQ_AV_TEST").is_some() {
                    run_standalone_rq_av()
                } else {
                    Err("AUTO_UI_AV_WINDOW=rq is supported only on Linux AV sessions".into())
                }
            }
            other => Err(format!(
                "invalid AUTO_UI_AV_WINDOW `{other}` (expected `independent` or `rq`)"
            )),
        }
    } else {
        run_app_with_theme::<AceNodeDesktopWindow>(shadcn_theme(dark))
            .map_err(|e| format!("node desktop window: {e:?}"))
    };
    set_dark_mode(previous_dark);
    // Signal early exit and join watcher BEFORE taking `BRIDGE`, so a manual
    // window close snapshots live bridge evidence and exits promptly.
    window_exited.store(true, std::sync::atomic::Ordering::SeqCst);
    let watcher_res = match evidence_watcher {
        Some(handle) => match handle.join() {
            Ok(r) => r,
            Err(_) => Err("evidence watcher thread panicked".into()),
        },
        None => Ok(()),
    };
    let bridge = BRIDGE
        .get()
        .expect("installed desktop bridge")
        .write()
        .unwrap()
        .take();
    let close = bridge.map_or(Ok(()), |mut bridge| bridge.close_for_shutdown());
    result.and(close).and(watcher_res)
}

/// A window shortcut name → the handler bound to it.
///
/// The keyboard subscription names Ctrl-letter keys in upper case
/// (`component_shortcut_key`: "Ctrl+E", PLAN-1118) while the table keeps the
/// authored, normalized form (`ace_shortcuts`: "Ctrl+e"). Exact match first
/// (bind names such as "ArrowUp" are case-sensitive), then the normalized form.
pub(crate) fn lookup_shortcut<'a>(
    shortcuts: &'a std::collections::BTreeMap<String, String>,
    key: &str,
) -> Option<&'a String> {
    shortcuts
        .get(key)
        .or_else(|| shortcuts.get(&super::ace_actions::normalize_shortcut(key)))
}

#[cfg(test)]
mod shortcut_lookup_tests {
    use super::lookup_shortcut;
    use std::collections::BTreeMap;

    /// PLAN-043: a real Ctrl+E key press arrives as "Ctrl+E"; the action
    /// table (normalized) holds "Ctrl+e". Both spellings name one handler.
    #[test]
    fn plan043_ctrl_letter_shortcut_matches_the_normalized_table_entry() {
        let table: BTreeMap<String, String> = [
            ("Ctrl+e".to_string(), "ActSrcMode".to_string()),
            ("Ctrl+Alt+n".to_string(), "ActDaily".to_string()),
            ("ArrowUp".to_string(), "Inc".to_string()),
        ]
        .into_iter()
        .collect();
        assert_eq!(lookup_shortcut(&table, "Ctrl+E").map(String::as_str), Some("ActSrcMode"));
        assert_eq!(lookup_shortcut(&table, "Ctrl+e").map(String::as_str), Some("ActSrcMode"));
        assert_eq!(lookup_shortcut(&table, "Ctrl+Alt+N").map(String::as_str), Some("ActDaily"));
        assert_eq!(lookup_shortcut(&table, "ArrowUp").map(String::as_str), Some("Inc"));
        assert_eq!(lookup_shortcut(&table, "Arrowup"), None, "named keys stay case-sensitive");
        assert_eq!(lookup_shortcut(&table, "Ctrl+Q"), None);
    }
}

#[cfg(test)]
mod style_blank_tests {
    use super::blank_style_surface;

    #[test]
    fn blank_single_line_style_keeps_width() {
        let src = "widget App {\n    view { col {\n        style: \"a b\"\n    } }\n}\n";
        let out = blank_style_surface(src);
        assert_eq!(out.len(), src.len());
        assert!(!out.contains("style"));
        assert!(out.contains("view { col {"));
    }

    #[test]
    fn blank_multiline_style_until_brace_closes() {
        let src = "view { col {\n    style: if .dark {\n        \"a\"\n    } else {\n        \"b\"\n    }\n    text \"x\"\n} }\n";
        let out = blank_style_surface(src);
        assert_eq!(out.len(), src.len());
        assert!(!out.contains("style"));
        assert!(!out.contains("else"));
        assert!(out.contains("text \"x\""));
    }

    #[test]
    fn blank_handles_crlf_lines() {
        let src = "widget App {\r\n    view { col {\r\n        style: \"a\"\r\n    } }\r\n}\r\n";
        let out = blank_style_surface(src);
        assert_eq!(out.len(), src.len(), "byte width must be preserved");
        assert!(!out.contains("style"));
    }

    #[test]
    fn blank_handles_missing_trailing_newline() {
        let src = "widget App {\n    view { col {\n        style: \"a\"\n    } }";
        let out = blank_style_surface(src);
        assert_eq!(out.len(), src.len());
        assert!(!out.contains("style"));
    }

    #[test]
    fn blanked_real_006_source_projects() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        for app in ["006-hero-section", "010-contact-form", "007-stats-board"] {
            let p = root.join("examples/ui").join(app).join("src/front/app.at");
            let src = std::fs::read_to_string(&p).unwrap();
            let blanked = blank_style_surface(&src);
            assert_eq!(blanked.len(), src.len(), "{app}: width preserved");
            let r = ace_core::source::age_component::project_component_candidates(&blanked);
            assert!(
                r.is_ok(),
                "{app} must project after blanking: {:?}",
                r.err().map(|ds| ds
                    .iter()
                    .map(|d| format!("{}: {}", d.code, d.message))
                    .collect::<Vec<_>>())
            );
            // 编译面同源（窗口 load 的第二阶段）：确认空白化后场景编译也通过。
            let caps = ["ac.runtime.text.v1".to_string()];
            let scenario = ace_av::age_component::ComponentScenario {
                instances: 1,
                ops: Vec::new(),
            };
            let initials = ace_av::age_component::ComponentInitials {
                per_instance: vec![Vec::new()],
            };
            if let Err(ds) = ace_av::age_component::compile_component_scenario_with_initials(
                &blanked,
                "fixture.at",
                ace_av::age_component::LegacyWidgetAlias::Accept,
                &caps,
                &scenario,
                None,
                &initials,
            ) {
                let msgs: Vec<String> = ds
                    .iter()
                    .map(|d| format!("{}: {}", d.code, d.message))
                    .collect();
                // 006/010 的视图叶全在元素 label 上（无 `text` 叶）时，文本车道
                // 会以 "requires at least one text leaf" 具名拒——这是载入分支
                // 已处理的既有边界，不算空白化失败。
                if !msgs.iter().any(|m| m.contains("requires at least one")) {
                    panic!("{app}: compile after blanking failed: {msgs:?}");
                }
            }
        }
    }
}
#[test]
fn blank_inline_entry_keeps_braces() {
    let src = "widget App {\n    view { col {\n        text \"x\" { style: settings_label }\n    } }\n}\n";
    let out = blank_style_surface(src);
    assert_eq!(out.len(), src.len(), "width preserved");
    assert!(!out.contains("settings_label"), "inline style ref blanked");
    assert_eq!(out.matches('{').count(), src.matches('{').count());
    assert_eq!(out.matches('}').count(), src.matches('}').count());
}

#[test]
fn blank_multiline_conditional_style() {
    let src = "widget App {\n    button \"b\" {\n        style: if .a {\n            active_style\n        } else {\n            idle_style\n        }\n    }\n}\n";
    let out = blank_style_surface(src);
    assert_eq!(out.len(), src.len(), "width preserved");
    assert!(!out.contains("active_style"), "then arm blanked");
    assert!(!out.contains("idle_style"), "else arm blanked");
    assert!(
        !out.contains("if .a"),
        "the conditional block disappears whole"
    );
    // 条件块的两个 `{`/`}` 一并消失；元素自身的大括号保留。
    assert_eq!(out.matches('{').count(), src.matches('{').count() - 2);
    assert_eq!(out.matches('}').count(), src.matches('}').count() - 2);
}

#[cfg(test)]
mod p064_a20_media_proxy_tests {
    use super::{
        parse_env_script, resolve_pac_media_decl, start_pac_media_proxy_with_env_root, ScriptStep,
        SendValue,
    };
    use std::io::{Read, Write};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

    struct TempDirGuard(PathBuf);
    impl TempDirGuard {
        fn new(tag: &str) -> Self {
            let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "p064-a20-{tag}-{}-{n}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn resolve_pac_media_decl_handles_quotes_bom_comments_and_ignores_non_media() {
        let tmp = TempDirGuard::new("pac-media");
        let front = tmp.0.join("src/front");
        std::fs::create_dir_all(&front).unwrap();
        let app_at = front.join("app.at");
        std::fs::write(&app_at, "widget App {}\n").unwrap();

        // 非媒体项目（无 media_root 键）→ None（零行为变化）。
        std::fs::write(tmp.0.join("pac.at"), "name: \"calculator\"\nscene: \"ui\"\n").unwrap();
        assert_eq!(resolve_pac_media_decl(&app_at), None);

        // 非字符串字面量或未闭合引号不激活媒体代理。
        std::fs::write(tmp.0.join("pac.at"), "name: \"bad\"\nmedia_root: false\n").unwrap();
        assert_eq!(resolve_pac_media_decl(&app_at), None);
        std::fs::write(tmp.0.join("pac.at"), "name: \"bad\"\nmedia_root: \"unclosed\n").unwrap();
        assert_eq!(resolve_pac_media_decl(&app_at), None);

        // UTF-8 BOM + 块注释 + 空串 media_root → Some(("video-player", None))。
        std::fs::write(
            tmp.0.join("pac.at"),
            "\u{feff}/* header\ncomment */\nname: \"video-player\"\nmedia_root: \"\"\n",
        )
        .unwrap();
        assert_eq!(
            resolve_pac_media_decl(&app_at),
            Some(("video-player".to_string(), None))
        );

        // 单引号 / 裸路径均正确解析。
        std::fs::write(
            tmp.0.join("pac.at"),
            "name: 'video-player'\nmedia_root: 'D:/Clips'\n",
        )
        .unwrap();
        assert_eq!(
            resolve_pac_media_decl(&app_at),
            Some(("video-player".to_string(), Some("D:/Clips".to_string())))
        );
        std::fs::write(
            tmp.0.join("pac.at"),
            "name: video-player\nmedia_root: D:/BareClips // trailing\n",
        )
        .unwrap();
        assert_eq!(
            resolve_pac_media_decl(&app_at),
            Some(("video-player".to_string(), Some("D:/BareClips".to_string())))
        );
    }

    #[test]
    fn start_pac_media_proxy_rewrites_serves_scan_and_unregisters_on_drop() {
        let proj = TempDirGuard::new("proj");
        let media = TempDirGuard::new("media");
        let front = proj.0.join("src/front");
        std::fs::create_dir_all(&front).unwrap();
        let app_at = front.join("app.at");
        std::fs::write(&app_at, "widget App {}\n").unwrap();
        std::fs::write(media.0.join("clip.mp4"), b"synthetic-mp4-bytes").unwrap();

        // 非媒体项目：返回 None，不启代理。
        std::fs::write(proj.0.join("pac.at"), "name: \"calc\"\nscene: \"ui\"\n").unwrap();
        assert!(start_pac_media_proxy_with_env_root(&app_at, None)
            .unwrap()
            .is_none());

        // 媒体项目：经生产函数启动临时端口代理、前缀化重写并服务扫描（不受宿主环境 AUTO_MEDIA_ROOT 干扰）。
        let media_str = media.0.to_string_lossy().replace('\\', "/");
        std::fs::write(
            proj.0.join("pac.at"),
            format!("name: \"video-player\"\nmedia_root: \"{media_str}\"\n"),
        )
        .unwrap();
        let (guard, rewrite) = start_pac_media_proxy_with_env_root(&app_at, None)
            .expect("start media proxy")
            .expect("media app activates proxy");
        let port = guard.proxy.port;
        assert_ne!(port, 3358, "should bind an ephemeral port rather than default 3358");

        let rewritten = rewrite("let data = Http.get_json(\"/api/media/scan\")");
        let expected_url = format!("http://127.0.0.1:{port}/apps/video-player/api/media/scan");
        assert!(
            rewritten.contains(&expected_url),
            "unexpected rewrite: {rewritten}"
        );
        // 确认未双写 `/apps/video-player/apps/video-player`。
        assert!(!rewritten.contains("/apps/video-player/apps/video-player"));
        // 非 Http 字面量保持原样。
        assert_eq!(rewrite("text \"/api/label\" {}"), "text \"/api/label\" {}");

        let fetch_scan = |p: u16| -> String {
            let mut stream = std::net::TcpStream::connect(("127.0.0.1", p)).expect("connect");
            stream
                .write_all(
                    b"GET /apps/video-player/api/media/scan HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
            let mut resp = String::new();
            stream.read_to_string(&mut resp).unwrap();
            resp
        };
        let resp = fetch_scan(port);
        assert!(resp.starts_with("HTTP/1.1 200"), "resp: {resp}");
        assert!(resp.contains("clip.mp4"), "scan body missing clip.mp4: {resp}");

        // Drop 守卫后该 app 路由被摘除（不再返回 200）。
        drop(guard);
        let after = fetch_scan(port);
        assert!(
            !after.starts_with("HTTP/1.1 200"),
            "media route must be unregistered after guard drop: {after}"
        );

        // 显式 env_root (AUTO_MEDIA_ROOT) 优先于 pac.at 非空 media_root。
        let override_dir = TempDirGuard::new("override");
        std::fs::write(override_dir.0.join("override.mp4"), b"override-bytes").unwrap();
        let override_str = override_dir.0.to_string_lossy().replace('\\', "/");
        let (guard2, _) = start_pac_media_proxy_with_env_root(&app_at, Some(&override_str))
            .expect("start override proxy")
            .expect("override proxy activates");
        let resp2 = fetch_scan(guard2.proxy.port);
        assert!(resp2.starts_with("HTTP/1.1 200"), "resp2: {resp2}");
        assert!(
            resp2.contains("override.mp4") && !resp2.contains("clip.mp4"),
            "AUTO_MEDIA_ROOT must override pac.at media_root: {resp2}"
        );
        drop(guard2);
    }

    #[test]
    fn awaited_page_signals_are_bounded_and_cannot_choose_another_action() {
        let steps = parse_env_script("1:clickpagemsg:0:Open,2:await-page:0:Leave").unwrap();
        assert!(matches!(&steps[1], (2, ScriptStep::AwaitPage {
            message, instance: 0, released, queued: None
        }) if message == "Leave" && released.get().is_none()));
        for invalid in [
            "0:await-page:0:Leave", "1:await-page:0:", "1:await-page:0:Leave:payload",
            "1:await-page:0:Leave Next", "3:clickmsg:0:Open,2:await-page:0:Leave",
            "1:await-page:0:Leave,2:close", "1:await-page:0:Leave,2:await-page:0:Leave",
        ] {
            assert!(parse_env_script(invalid).is_err(), "{invalid}");
        }
        assert!(super::page_confirmation(&b"Leave\n"[..], "Leave"));
        for invalid in ["", "Other\n", "Leave", "Leave\r\n", "Leave\nOther\n", "Leave\n\0"] {
            assert!(!super::page_confirmation(invalid.as_bytes(), "Leave"));
        }
    }

    #[test]
    fn parse_env_script_supports_send_variants_and_rejects_malformed() {
        let steps = parse_env_script(
            "2:send:0:TogglePlay,3:send:0:SeekFraction:0.5,4:send:0:SelectIndex:-2,5:send:0:OnMediaError:err:decode,6:send:0:Label:NaN,7:send:0:Delta:-0.25",
        )
        .expect("parse send steps");
        assert_eq!(steps.len(), 6);
        assert!(matches!(
            &steps[0],
            (2, ScriptStep::Send { instance: 0, message, value: SendValue::Unit }) if message == "TogglePlay"
        ));
        assert!(matches!(
            &steps[1],
            (3, ScriptStep::Send { instance: 0, message, value: SendValue::Float(v) }) if message == "SeekFraction" && (*v - 0.5).abs() < 1e-9
        ));
        assert!(matches!(
            &steps[2],
            (4, ScriptStep::Send { instance: 0, message, value: SendValue::Int(-2) }) if message == "SelectIndex"
        ));
        assert!(matches!(
            &steps[3],
            (5, ScriptStep::Send { instance: 0, message, value: SendValue::Text(t) }) if message == "OnMediaError" && t == "err:decode"
        ));
        assert!(matches!(
            &steps[4],
            (6, ScriptStep::Send { instance: 0, message, value: SendValue::Text(t) }) if message == "Label" && t == "NaN"
        ));
        assert!(matches!(
            &steps[5],
            (7, ScriptStep::Send { instance: 0, message, value: SendValue::Float(v) }) if message == "Delta" && (*v + 0.25).abs() < 1e-9
        ));
        assert!(parse_env_script("2:send:0:").is_err());
        assert!(parse_env_script("2:send:0").is_err());
        assert!(parse_env_script("2:send").is_err());
    }

    #[test]
    fn single_file_mutable_list_routes_to_package_lane() {
        let list_src = r#"widget ListWidget {
    msg { Add }
    model {
        var rows = []
        var count int = 0
    }
    view {
        col {
            text .count {}
            for r in .rows {
                text r {}
            }
        }
    }
    on {
        .Add -> {
            .rows.push("row1")
            .count = .rows.len()
        }
    }
}
"#;
        let bridge = super::NodeDesktopBridge::load_source(list_src, "app.at", 1)
            .expect("single-file widget with mutable list loads on package lane");
        assert!(
            matches!(bridge.engine, Some(super::BridgeEngine::Package(_))),
            "expected Package engine for mutable-list widget"
        );

        let scalar_src = r#"widget ScalarWidget {
    msg { Inc }
    model {
        var count int = 0
        var label str = "0"
    }
    view { col { text .label {} } }
    on { .Inc -> { .count = .count + 1 } }
}
"#;
        let scalar_bridge = super::NodeDesktopBridge::load_source(scalar_src, "app.at", 1)
            .expect("scalar single-file widget loads on component/ac lane");
        assert!(
            !matches!(scalar_bridge.engine, Some(super::BridgeEngine::Package(_))),
            "expected non-Package engine for scalar widget"
        );
    }

    #[test]
    fn u2_load_front_package_96_units_with_15_stores_finishes_under_2s() {
        use ace_core::source::packages::PackageModuleInput;

        let mut units = Vec::with_capacity(96);
        let mut paths = super::super::ace_route::RouteModulePaths::new();
        let app_at = std::path::PathBuf::from("synthetic_app/src/front/app.at");
        for i in 0..15 {
            let id = format!("s{i}_store");
            let store_src = format!(
                "store S{i}Store {{\n    msg {{ Inc }}\n    model {{ var count int = {i} }}\n    on {{ .Inc -> {{ .count += 1 }} }}\n}}\n"
            );
            paths.insert(
                format!("app::{id}"),
                std::path::PathBuf::from(format!("synthetic_app/src/front/{id}.at")),
            );
            units.push(PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id,
                source: store_src,
                provider: None,
            });
        }
        for i in 0..80 {
            let store_idx = i % 15;
            let id = format!("page_{i}");
            let page_src = format!(
                "use s{store_idx}_store: S{store_idx}Store\nwidget Page{i} {{\n    view {{ text(\"p{i}\") }}\n}}\n"
            );
            paths.insert(
                format!("app::{id}"),
                std::path::PathBuf::from(format!("synthetic_app/src/front/pages/{id}.at")),
            );
            units.push(PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id,
                source: page_src,
                provider: None,
            });
        }
        paths.insert("app::app".into(), app_at.clone());
        units.push(PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: "use s0_store: S0Store\nwidget App {\n    view { text(\"app\") }\n}\n".into(),
            provider: None,
        });
        assert_eq!(units.len(), 96);

        let started = std::time::Instant::now();
        let appended = super::discover_and_append_front_packages(&app_at, &mut units, &paths, None)
            .expect("96-unit importer discovery succeeds");
        let elapsed = started.elapsed();
        assert!(appended.is_empty());
        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "discover_and_append_front_packages took {:?}, expected < 2s",
            elapsed
        );
    }

    #[test]
    fn load_bytecode_mounts_pure_abc_without_source_compilation() {
        let src = r#"
node BytecodeCounter {
    model { var count int = 0 }
    msg { Inc }
    view {
        col {
            text "ASE M0 Counter A"
            button "+" { onclick: .Inc }
        }
    }
    on {
        .Inc -> { .count = .count + 1 }
    }
}
"#;
        let compiled = ace_av::component_event_sessions::ComponentEventSessionProgram::compile(
            src,
            "counter/main.at",
            ace_av::age_component::LegacyWidgetAlias::Reject,
        )
        .expect("compile source");
        let bundle = compiled.to_abc_bundle().expect("export abc bundle");
        let view = super::export_bytecode_view_descriptor(src).expect("export view descriptor");

        let admitted = ace_av::component_event_sessions::ComponentEventSessionProgram::from_abc_bundle(
            &bundle,
        )
        .expect("admit pure abc bundle");
        let mut bridge = super::NodeDesktopBridge::load_bytecode(admitted, &view, "counter/main.at", 1)
            .expect("load_bytecode");
        assert_eq!(
            bridge.execution_audit().expect("audit").compile_count,
            0
        );
        let session = bridge.open().expect("open");
        super::push_event(0, 0);
        let outcome = bridge.step();
        assert!(
            matches!(outcome, super::StepOutcome::Dispatched { .. }),
            "unexpected outcome: {outcome:?}, errors: {:?}",
            bridge.errors
        );
        let states = bridge.states(0).expect("states");
        assert!(matches!(
            states.iter().find(|(k, _)| k == "count").map(|(_, v)| v),
            Some(super::AceStateValue::Int(1))
        ));
        bridge.close_session().expect("close_session");
        assert!(super::host_session_stats(session).expect("stats").closed);
    }

    #[test]
    fn terminal_input_survives_refresh_but_never_rebinds_to_another_pane() {
        use super::{BridgeEngine, NodeDesktopBridge, PackageEventInput, PackageModuleInput};

        let frame = |key: &str| {
            let units = vec![PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: "app".into(),
                source: r#"
node Probe {
    model { var text str = "" }
    msg { Key(str) }
    view { terminal { key: "PANE" oninput: .Key } }
    on { .Key(s) -> { .text = s } }
}
"#
                .replace("PANE", key),
                provider: None,
            }];
            let mut bridge = NodeDesktopBridge::load_package_leaf_in(units, "app::app", 1, None)
                .expect("terminal package");
            bridge.open().expect("mount");
            let Some(BridgeEngine::Package(engine)) = bridge.engine.as_ref() else {
                panic!("expected checked package");
            };
            let frame = engine.package_frame(&bridge.identities[0]).expect("frame");
            bridge.close_session().expect("close");
            frame
        };
        let first = frame("pane-a");
        let input = first.control(&[0]).unwrap().input.unwrap();
        assert!(first.accepts_target(input, &PackageEventInput::Text("中文".into())));
        assert!(!first.accepts_target(input, &PackageEventInput::Activation));
        let notice = first.queued_action(input).unwrap();
        assert_eq!(frame("pane-a").queued_action_target(&notice), Some(input));
        assert_eq!(frame("pane-b").queued_action_target(&notice), None);
    }

    #[test]
    fn checked_local_guest_reprojects_scalar_actions_without_http() {
        use super::{BridgeEngine, NodeDesktopBridge, PackageModuleInput};

        let units = vec![PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: r#"
node Probe {
    model { var count int = 0 }
    msg { Add(int) }
    view {
        col {
            button "Add" { onclick: .Add(2) }
            button "Captured" { onclick: .Add(.count) }
        }
    }
    on { .Add(n) -> { .count = .count + n } }
}
"#
            .into(),
            provider: None,
        }];
        let mut bridge = NodeDesktopBridge::load_package_leaf_in(units, "app::app", 1, None)
            .expect("local package");
        bridge.open().expect("mount");
        let Some(BridgeEngine::Package(engine)) = bridge.engine.as_ref() else {
            panic!("expected checked package");
        };
        assert!(!engine.uses_http());
        let identity = &bridge.identities[0];
        let revision = engine.package_frame(identity).expect("frame").revision;
        let action = engine.root_guest_action(identity, revision, 0);
        assert_eq!(action.map(|(message, _)| message), Some("Add"));
        assert!(engine.root_guest_action(identity, revision, 1).is_none());
        assert!(engine.root_guest_action(identity, revision + 1, 0).is_none());
        bridge.close_session().expect("close");
    }

    #[test]
    fn checked_local_lists_keep_the_initialized_model() {
        use super::{BridgeEngine, NodeDesktopBridge, PackageModuleInput};

        let units = vec![PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: r#"
widget App {
    model {
        var rows = []
        var count int = 0
    }
    msg { Init, Add, Fetch }
    view { col { button "Add" { onclick: .Add } } }
    on {
        .Fetch -> {
            let number int = Http.get_json("auto:back:/api/inc?n=40")
            .count = number
        }
        .Init -> {
            .rows.push("seed")
            .count = .rows.len()
        }
        .Add -> {
            .rows.push("new")
            .count = .rows.len()
        }
    }
}
"#
            .into(),
            provider: None,
        }];
        let mut bridge = NodeDesktopBridge::load_package_leaf_in(units, "app::app", 1, None)
            .expect("local package");
        bridge.open().expect("mount");
        let Some(BridgeEngine::Package(engine)) = bridge.engine.as_ref() else {
            panic!("expected checked package");
        };
        let identity = &bridge.identities[0];
        let revision = engine.package_frame(identity).expect("frame").revision;
        assert!(engine.uses_http());
        assert!(!engine.projects_guest_state(identity));
        assert!(engine.root_guest_action(identity, revision, 0).is_none());
        bridge.close_session().expect("close");
    }

    #[test]
    fn checked_http_root_action_keeps_captured_arguments_in_the_rendering_session() {
        use super::{BridgeEngine, NodeDesktopBridge, PackageModuleInput};

        let units = vec![PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: r#"
node Probe {
    model {
        var out int = 0
        var labels List<str> = ["first", "second"]
    }
    msg { Fetch, Select(int) }
    view {
        col {
            button "Fetch" { onclick: .Fetch }
            button "Literal" { onclick: .Select(0) }
            for i, label in .labels {
                button (text: label) { onclick: .Select(i) }
            }
        }
    }
    on {
        .Fetch -> {
            let number int = Http.get_json("auto:back:/api/inc?n=40")
            .out = number
        }
        .Select(i) -> {
            .out = .labels[i].len()
        }
    }
}
"#.into(),
            provider: None,
        }];
        let mut bridge = NodeDesktopBridge::load_package_leaf_in(units, "app::app", 1, None)
            .expect("checked HTTP package");
        bridge.open().expect("open checked window");
        let Some(BridgeEngine::Package(engine)) = bridge.engine.as_ref() else {
            panic!("expected checked package");
        };
        let identity = &bridge.identities[0];
        let frame = engine.package_frame(identity).expect("mounted frame");
        assert_eq!(
            engine.root_guest_action(identity, frame.revision, 0).map(|(msg, _)| msg),
            Some("Fetch"),
        );
        assert_eq!(
            engine.root_guest_action(identity, frame.revision, 1).map(|(msg, _)| msg),
            Some("Select"),
        );
        assert_eq!(frame.actions()[2].message(), "Select");
        assert!(frame.actions()[2].source.captures_view);
        assert!(engine.root_guest_action(identity, frame.revision, 2).is_none());
        assert!(engine.root_guest_action(identity, frame.revision + 1, 0).is_none());
        assert!(engine.root_guest_action(identity, frame.revision, usize::MAX).is_none());
        bridge.close_session().expect("close checked window");
    }

    #[test]
    fn checked_http_commands_use_the_imported_stores_current_state() {
        use super::{AceStateValue, BridgeEngine, NodeDesktopBridge, PackageModuleInput};

        let units = [("app", r#"
use editor_store: EditorStore
widget App {
    model { var status int = 0 }
    msg { Edit(str), Apply, Fetch }
    view {
        col {
            input { oninput: .Edit($event) }
            button "Apply" { onclick: .Apply }
            text .store.applied
        }
    }
    on {
        .Edit(text) -> { store.Edit(text) }
        .Apply -> { store.Apply() }
        .Fetch -> { .status = Http.get_json("auto:back:/api/status") }
    }
}
"#), ("editor_store", r#"
store EditorStore {
    model {
        var input str = ""
        var applied str = ""
    }
    msg { Edit(str), Apply }
    on {
        .Edit(text) -> { .input = text }
        .Apply -> { .applied = .input }
    }
}
"#)].into_iter().map(|(id, source)| PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: id.into(),
            source: source.into(),
            provider: None,
        }).collect();
        let mut bridge = NodeDesktopBridge::load_package_leaf_in(units, "app::app", 1, None)
            .expect("checked HTTP package with a store");
        bridge.open().expect("open checked window");
        let identity = &bridge.identities[0];
        let Some(BridgeEngine::Package(engine)) = bridge.engine.as_mut() else {
            panic!("expected checked package");
        };
        assert!(engine.uses_http());
        assert!(!engine.allows_guest_message("Edit"));
        assert!(!engine.allows_guest_message("Apply"));
        assert!(!engine.allows_guest_message("Fetch"));
        let frame = engine.package_frame(identity).expect("mounted frame");
        let target = frame.actions().iter().position(|action| action.message() == "Apply").unwrap();
        let revision = frame.revision;
        assert!(engine.root_guest_action(identity, revision, target).is_none());
        let draft = AceStateValue::Str("edited after mount".into());
        assert!(matches!(engine.dispatch_with_args(identity, "Edit", &[draft.clone()])
            .expect("edit store"), super::DispatchOutcome::InFlight));
        let (_, outcome) = engine.dispatch_frame(
            identity, revision, target, super::PackageEventInput::Activation,
        ).expect("apply through checked frame");
        assert!(matches!(outcome, super::DispatchOutcome::InFlight));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let applied = loop {
            if let Some((_, message, _, result)) = engine.poll_http_progress() {
                let states = result.expect("store transition committed");
                if message == "Apply" {
                    break states;
                }
            }
            assert!(std::time::Instant::now() < deadline, "store command did not commit");
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert!(applied.contains(&("st_applied".into(), draft)));
        bridge.close_session().expect("close checked window");
    }

    #[test]
    fn app_fast_cache_hits_and_invalidates_on_proxy_or_source_change() {
        use std::path::PathBuf;

        let uniq = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let proj = std::env::temp_dir().join(format!("auto-ui-fast-proj-{uniq}"));
        let cache = std::env::temp_dir().join(format!("auto-ui-fast-cache-{uniq}"));
        let front = proj.join("src/front");
        std::fs::create_dir_all(&front).unwrap();
        std::fs::create_dir_all(&cache).unwrap();

        std::fs::write(proj.join("pac.at"), "name: \"fast-demo\"\nversion: \"1.0.0\"\n").unwrap();
        let store_path = front.join("counter_store.at");
        std::fs::write(
            &store_path,
            r#"
store CounterStore {
    model { var count int = 10 }
    msg { Inc }
    on { .Inc -> { .count += 1 } }
}
"#,
        )
        .unwrap();
        let app_at = front.join("app.at");
        std::fs::write(
            &app_at,
            r#"
use counter_store: CounterStore
widget App {
    msg { Tick }
    model { var interval int = 100 }
    on { .Tick -> { store.Inc() } }
    view { text f"count:${.store.count}" {} }
}
"#,
        )
        .unwrap();

        let media_rewrite = |s: &str| {
            auto_host_runtime::back_prefix::prefix_api_url_literals(
                s,
                "http://127.0.0.1:40001",
                "fast-demo",
            )
        };
        let rewrite_probe = media_rewrite(super::APP_FAST_REWRITE_PROBE);
        let modules = super::front_route_modules(&app_at).unwrap();
        let back_files: Vec<PathBuf> = Vec::new();
        assert!(crate::ui::ace_package_bridge::cache::try_restore_app_fast_at(
            &cache,
            &app_at,
            &rewrite_probe,
            &modules,
            &back_files,
        )
        .is_none());

        // 1. Cold load populates both ManagedStore and AppFastManifest.
        let mut cold = super::NodeDesktopBridge::load_app_in(&app_at, 1, &media_rewrite, Some(&cache))
            .expect("cold load_app_in");
        cold.open().unwrap();
        let cold_states = cold.states(0).unwrap();
        cold.close_session().unwrap();
        assert!(cold_states.iter().any(|(k, v)| k.ends_with("count") && v == &super::AceStateValue::Int(10)));

        // 2. Fast manifest now hits cleanly before warm load_app_in.
        assert!(crate::ui::ace_package_bridge::cache::try_restore_app_fast_at(
            &cache,
            &app_at,
            &rewrite_probe,
            &modules,
            &back_files,
        )
        .is_some());

        // A proxy restart uses a new port even when the source is unchanged.
        let restarted_probe = auto_host_runtime::back_prefix::prefix_api_url_literals(
            super::APP_FAST_REWRITE_PROBE,
            "http://127.0.0.1:40002",
            "fast-demo",
        );
        assert!(crate::ui::ace_package_bridge::cache::try_restore_app_fast_at(
            &cache,
            &app_at,
            &restarted_probe,
            &modules,
            &back_files,
        )
        .is_none());

        let mut warm = super::NodeDesktopBridge::load_app_in(&app_at, 1, &media_rewrite, Some(&cache))
            .expect("warm load_app_in");
        warm.open().unwrap();
        assert_eq!(warm.states(0).unwrap(), cold_states);
        warm.close_session().unwrap();

        // 3. Editing a watched front store file invalidates AppFastManifest and recompiles new state.
        std::fs::write(
            &store_path,
            r#"
store CounterStore {
    model { var count int = 42 }
    msg { Inc }
    on { .Inc -> { .count += 1 } }
}
"#,
        )
        .unwrap();
        assert!(crate::ui::ace_package_bridge::cache::try_restore_app_fast_at(
            &cache,
            &app_at,
            &rewrite_probe,
            &modules,
            &back_files,
        )
        .is_none());
        let mut edited = super::NodeDesktopBridge::load_app_in(&app_at, 1, &media_rewrite, Some(&cache))
            .expect("edited load_app_in");
        edited.open().unwrap();
        assert!(edited.states(0).unwrap().iter().any(|(k, v)| k.ends_with("count") && v == &super::AceStateValue::Int(42)));
        edited.close_session().unwrap();

        // 4. Adding a brand-new .at file under src/front invalidates AppFastManifest immediately.
        std::fs::write(front.join("extra.at"), "pub fn helper() int { 1 }\n").unwrap();
        let modules_after = super::front_route_modules(&app_at).unwrap();
        assert!(crate::ui::ace_package_bridge::cache::try_restore_app_fast_at(
            &cache,
            &app_at,
            &rewrite_probe,
            &modules_after,
            &back_files,
        )
        .is_none());

        let _ = std::fs::remove_dir_all(&proj);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn single_file_counter_exposes_and_dispatches_bind_shortcuts() {
        let app_at = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/ui/002-counter/src/front/app.at");
        let src = std::fs::read_to_string(&app_at).expect("read 002-counter app.at");
        let path_str = app_at.to_string_lossy();
        let mut bridge = super::NodeDesktopBridge::load(&src, &path_str, 1)
            .expect("load 002-counter via single_file lane");
        assert_eq!(bridge.shortcuts.get("ArrowUp").map(String::as_str), Some("Inc"));
        assert_eq!(bridge.shortcuts.get("ArrowDown").map(String::as_str), Some("Dec"));
        assert_eq!(bridge.shortcuts.get("Home").map(String::as_str), Some("Reset"));
        bridge.open().expect("open session");
        assert_eq!(
            bridge.last_texts.first().and_then(|t| t.first()).map(String::as_str),
            Some("Counter: 0")
        );
        bridge.pending_shortcuts.push_back("Inc".to_string());
        let outcome = bridge.step();
        assert!(
            matches!(outcome, super::StepOutcome::Dispatched { ref msg, .. } if msg == "Inc"),
            "expected Dispatched(Inc) after Inc shortcut, got {outcome:?}"
        );
        assert_eq!(
            bridge.last_texts.first().and_then(|t| t.first()).map(String::as_str),
            Some("Counter: 1")
        );
        bridge.close_session().expect("close session");
    }
}

mod surface_client;
pub use surface_client::accept_surface_caps;
pub use surface_client::accept_surface_receipt;
pub use surface_client::accept_surface_snapshot;


#[cfg(test)]
mod ui980_tls_isolation_tests {
    use super::*;

    #[test]
    fn concurrent_apply_hooks_write_to_calling_threads_session() {
        let threads = 4;
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(threads));
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    let id = unsafe {
                        hook_open(b"open".as_ptr(), 4, 1, 0)
                    };
                    assert!(id > 0);
                    assert_eq!(CURRENT_SESSION_TLS.get(), Some(id));
                    {
                        let mut h = host().write().unwrap();
                        let s = h.sessions.iter_mut().find(|s| s.id == id).unwrap();
                        s.texts = vec![vec![String::new(); 2]; 1];
                        s.states = vec![vec![("count".to_string(), "0".to_string())]; 1];
                    }
                    barrier.wait();

                    for iter in 0..64 {
                        let value = ((t + 1) * 10_000 + iter) as i32;
                        let rc = unsafe { hook_apply_int(b"apply-int".as_ptr(), b"apply-int".len() as i32, 0, value) };
                        assert_eq!(rc, ui980_status::OK, "thread {t} iter {iter} apply refused");
                        std::thread::yield_now();
                    }

                    let expected = format!("{}", (t + 1) * 10_000 + 63);
                    let actual = {
                        let h = host().read().unwrap();
                        h.sessions
                            .iter()
                            .find(|s| s.id == id)
                            .unwrap()
                            .states[0][0]
                            .1
                            .clone()
                    };
                    assert_eq!(actual, expected, "session {id} was overwritten by another thread");
                    assert_eq!(close_host_session(id), ui980_status::OK);
                    assert_eq!(CURRENT_SESSION_TLS.get(), None);
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
    }

    #[test]
    fn plan1445_allows_revision_revalidation_gates_onclick_to_rq_sessions() {
        assert!(allows_revision_revalidation("ondblclick", false));
        assert!(allows_revision_revalidation("onkeydown.down", false));
        assert!(!allows_revision_revalidation("onclick", false));

        assert!(allows_revision_revalidation("ondblclick", true));
        assert!(allows_revision_revalidation("onkeydown.down", true));
        assert!(allows_revision_revalidation("onclick", true));
        assert!(!allows_revision_revalidation("oninput", true));
    }

    #[test]
    fn plan300_extract_aace_view_descriptor_parses_single_and_multiline_buttons() {
        let src = r#"
widget Counter {
    model { var count int = 0 }
    view {
        col {
            text f"Counter: ${.count}" {}
            row {
                button "+" { onclick: .Inc }
                button "-" {
                    onclick: .Dec
                }
                button "Reset" { style: "btn", onclick: Reset }
            }
        }
    }
}
"#;
        let (name, buttons) = extract_aace_view_descriptor(src, "fallback");
        assert_eq!(name, "Counter");
        assert_eq!(buttons.len(), 3);
        assert_eq!((buttons[0].label.as_str(), buttons[0].msg.as_str()), ("+", "Inc"));
        assert_eq!((buttons[1].label.as_str(), buttons[1].msg.as_str()), ("-", "Dec"));
        assert_eq!((buttons[2].label.as_str(), buttons[2].msg.as_str()), ("Reset", "Reset"));
    }

    #[test]
    fn plan300_node_desktop_bridge_aace_aav_open_click_refresh_close_zero_race() {
        let Some(sdk_root) = std::env::var_os("AUTO_AACE_SDK_ROOT") else {
            eprintln!("skipping live AACE AAV bridge test: AUTO_AACE_SDK_ROOT unset");
            return;
        };
        let sdk = auto_host_runtime::aace_cli::validate_sdk_manifest(std::path::Path::new(
            &sdk_root,
        ))
        .expect("validate frozen M8.5 AACE SDK");

        let uniq = format!(
            "plan300-bridge-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let dir = std::env::temp_dir().join(uniq);
        std::fs::create_dir_all(&dir).unwrap();
        let entry = dir.join("counter.at");
        let cache_dir = dir.join("cache");
        let src = r#"widget Counter {
    msg { Inc, Dec, Reset, UseAuto, UseSolarized, ToggleMode }
    model {
        var count int = 0
        var theme_name str = "Auto"
        var dark_mode bool = false
    }
    view {
        col {
            text f"Counter: ${.count}" {}
            text f"Theme: ${.theme_name}" {}
            row {
                button "+" { onclick: .Inc }
                button "-" { onclick: .Dec }
                button "Reset" { onclick: .Reset }
                button "Mode" { onclick: .ToggleMode }
                button "Solarized" { onclick: .UseSolarized }
            }
        }
    }
    on {
        .Inc -> { .count += 1 }
        .Dec -> { .count -= 1 }
        .Reset -> { .count = 0 }
        .UseAuto -> { .theme_name = "Auto" }
        .UseSolarized -> { .theme_name = "Solarized" }
        .ToggleMode -> { .dark_mode = !.dark_mode }
    }
}
"#;
        std::fs::write(&entry, src).unwrap();

        let mut bridge = NodeDesktopBridge::load_aace_aav(sdk, &entry, &cache_dir, 1)
            .expect("load_aace_aav");
        assert!(bridge.is_aace_aav());
        assert_eq!(bridge.node_name, "Counter");
        assert_eq!(bridge.buttons.len(), 5);
        assert_eq!(bridge.text_leaf_count, 2);

        let session = bridge.open().expect("open zero-RACE AACE AAV session");
        assert!(session > 0);
        assert!(bridge.can_dispatch_to_current_lane());
        assert_eq!(bridge.evidence()["engine"], "aace-aav");
        let (texts0, states0) = host_session_display(session).expect("initial host display");
        assert_eq!(texts0, vec![vec!["Counter: 0".to_string(), "Theme: Auto".to_string()]]);
        assert!(states0[0].contains(&("count".to_string(), "0".to_string())));
        assert!(states0[0].contains(&("dark_mode".to_string(), "false".to_string())));
        assert!(states0[0].contains(&("theme_name".to_string(), "Auto".to_string())));

        // Click "+", "+", "Mode", "Solarized", "Reset" via real host event queue + bridge.step().
        let expected_sequence: &[(usize, &str, &str)] = &[
            (0, "Counter: 1", "Theme: Auto"),
            (0, "Counter: 2", "Theme: Auto"),
            (3, "Counter: 2", "Theme: Auto"),
            (4, "Counter: 2", "Theme: Solarized"),
            (2, "Counter: 0", "Theme: Solarized"),
        ];
        for &(btn_idx, exp_t0, exp_t1) in expected_sequence {
            push_event(0, btn_idx);
            let outcome = bridge.step();
            assert!(
                matches!(outcome, StepOutcome::Dispatched { .. }),
                "expected Dispatched for btn {btn_idx}, got {outcome:?}"
            );
            let (texts, _) = host_session_display(session).expect("post-click host display");
            assert_eq!(
                texts[0],
                vec![exp_t0.to_string(), exp_t1.to_string()],
                "live text mismatch after btn {btn_idx}"
            );
        }

        let (_, states_final) = host_session_display(session).expect("final host display");
        assert!(states_final[0].contains(&("count".to_string(), "0".to_string())));
        assert!(states_final[0].contains(&("dark_mode".to_string(), "true".to_string())));
        assert!(states_final[0].contains(&("theme_name".to_string(), "Solarized".to_string())));

        let receipt = bridge.aace_aav_receipt().expect("aace aav receipt");
        assert_eq!(receipt.race_invocations, 0);
        assert_eq!(receipt.live_allocs, 0);
        assert!(receipt.abc_bytes > 0);
        assert!(receipt.steps > 0);

        bridge.close_session().expect("close zero-RACE AACE AAV session");
        let stats = host_session_stats(session).expect("session stats");
        assert!(stats.closed);
        assert!(stats.applies > 0);
        assert!(stats.polled >= expected_sequence.len() as u64);
        assert!(bridge.errors.is_empty(), "unexpected errors: {:?}", bridge.errors);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
