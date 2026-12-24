//! PLAN-980 ④-A 首片 #2b：**AGE 包闭包的桌面桥引擎**。
//!
//! 组件面引擎（`AceStateEngine`）只吃单源；本引擎把"编译单元集合 + 入口"作为
//! 输入。普通入口挂载经过校验的 AV 程序，并以当前模型处理单个事件。
//! 场景观察和有状态子组件仍走原包场景链，两条入口都由 AV 求值。
//!
//! 首版边界（具名）：只观察 `int/i32` model 字段（`observe_age_package` 的
//! 状态面即该域）；包面场景**无 initials 面**，非空 props 种子具名拒；
//! Payload events are directed to the entry component and checked by the package front door.
use ace_av::age_component::{ComponentFieldValue, ComponentScenario, InitialValue, LegacyWidgetAlias, ScenarioOp};
use ace_av::age_package::{ExecLimits, WidgetViewItem};
use ace_core::atom_text::Span;
use ace_core::source::age_package::{
    compile_age_package_with_scenario, widget_timer_interval_ms, widget_view_fn_name_at,
    AgePackageCompilation, ImageSurfaceEventPayload, TODO_SERVICE_BINDING,
};
use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};

use crate::ui::ace_state_bridge::{initial_of, AceStateValue, DispatchOutcome, DropReason};
use crate::native_proxy::{FileBackendSession, SessionSpec};
use crate::ui::iced::image_surface_input::ImageSurfaceCarry;
use std::{collections::{BTreeMap, BTreeSet, VecDeque}, sync::{Arc, Mutex}};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub(in crate::ui) mod cache;
mod frame;
mod live;

use live::{OwnedEvent, OwnerHandle, OwnerProgress};
use crate::ui::ace_state_bridge::{EventRecord, EventTerminal};
mod file_dialog_io;
mod scene;
pub(crate) mod file_directory;
pub(crate) mod file_mutation;
pub(crate) mod file_open;
pub(crate) mod preferences;
mod todo_service;
pub use frame::{PackageAction, PackageFrame, PackageViewport};
pub(crate) use file_dialog_io::CheckedFileDialogIo;
pub(crate) use frame::{MediaKey, PackageFocusNotice, PackageQueuedAction};
use auto_host_runtime::file_session::{FileSession, FileWritePermissions};
use file_directory::FileDirectoryBinding;
use file_mutation::{FileMutationBinding, MutationRequest};
use file_open::FileOpenBinding;
use ace_av::age_package::live_session::{WidgetStoreLease, WidgetStoreOwner};
use live::{LiveBindings, LiveEvent, LivePackage, MountedWidget};
use std::path::{Path, PathBuf};
use ase_m0::todo_service::{RealmId, ServiceBinding};
use todo_service::TodoTab;

#[derive(Debug)]
pub(crate) enum PackageEventInput {
    Activation,
    /// PLAN-120（T-15）：受检编辑器内容变化。`oninput` 的 AGE 语义是"内容
    /// 变了"，处理器经 `code_editor_text(key)` 读注册表——不带文本载荷。
    EditorChange,
    /// PLAN-041: `autodown_editor` content change with the emitted text read
    /// from the editor registry at event time.
    EditorText(String),
    /// PLAN-041: `on "open-wiki-link"` from `autodown_editor` (target, anchor).
    EditorLink { target: String, anchor: String },
    Text(String),
    Pointer { x: f32, y: f32 },
    ContextMenu { x: f32, y: f32 },
    /// PLAN-118：canvas 笔事件（onpenstart/move/end，携带逻辑坐标）。
    Pen { x: f32, y: f32, phase: PenPhase },
    /// PLAN-118：canvas tap 命中（onhit；载荷 = 命中元素 id）。
    Hit(String),
    ImageSurface(ImageSurfaceCarry),
}

/// PLAN-118：canvas 笔事件阶段（与 `onpen*` 事件键一一对应）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PenPhase {
    Start,
    Move,
    End,
}

impl PenPhase {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Move => "move",
            Self::End => "end",
        }
    }
}

impl PackageEventInput {
    fn surface_payload(&self) -> Option<ImageSurfaceEventPayload> {
        match self {
            Self::ImageSurface(ImageSurfaceCarry::Wheel { .. }) => Some(ImageSurfaceEventPayload::Wheel),
            Self::ImageSurface(ImageSurfaceCarry::Pan { .. }) => Some(ImageSurfaceEventPayload::Pan),
            _ => None,
        }
    }

    fn matches_surface(&self, action: &PackageAction) -> bool {
        let required = action.source.image_surface_payload;
        match self {
            Self::ImageSurface(_) => required.is_some() && self.surface_payload() == required,
            _ => required.is_none(),
        }
    }

    pub(super) fn arguments(self, action: &PackageAction) -> Result<Vec<AceStateValue>, String> {
        let refused = || String::from("ace.desktop.widget-input: invalid host event payload");
        if !self.matches_surface(action) {
            return Err(refused());
        }
        let motion = action.source.key.eq_ignore_ascii_case("onmousemove");
        let pen_key = action.source.key.to_ascii_lowercase();
        Ok(match self {
            Self::Pointer { x, y } if motion && x.is_finite() && y.is_finite() => {
                vec![AceStateValue::F32(x), AceStateValue::F32(y)]
            }
            // A right-click delivers the pointer position to a handler that
            // declares it (`.EditorCtx(x, y)` has no captured args). A handler
            // that captures view scope (a tab's `.TabCtxMenu(i)`) keeps its
            // authored call args, exactly like its click binding.
            Self::ContextMenu { .. } if !action.source.args.is_empty()
                && action.source.key.eq_ignore_ascii_case("oncontextmenu") => {
                action.source.args.iter().map(AceStateValue::from).collect()
            }
            Self::ContextMenu { x, y } if action.source.key.eq_ignore_ascii_case("oncontextmenu") && x.is_finite() && y.is_finite() => {
                vec![AceStateValue::F32(x), AceStateValue::F32(y)]
            }
            Self::Pen { x, y, .. } if pen_key.starts_with("onpen") && x.is_finite() && y.is_finite() => {
                vec![AceStateValue::F32(x), AceStateValue::F32(y)]
            }
            Self::Hit(id) if action.source.key.eq_ignore_ascii_case("onhit") => {
                vec![AceStateValue::Str(id)]
            }
            Self::Text(text) => {
                let position = action.input_value.ok_or_else(refused)?;
                let mut args: Vec<_> = action.source.args.iter().map(AceStateValue::from).collect();
                if position == args.len() {
                    args.push(AceStateValue::Str(text));
                } else {
                    *args.get_mut(position).ok_or_else(refused)? = AceStateValue::Str(text);
                }
                args
            }
            Self::Activation if !motion && action.input_value.is_none() => {
                action.source.args.iter().map(AceStateValue::from).collect()
            }
            // PLAN-984 B-EDIT: code_editor `oninput` (e.g. `.SrcChanged(i)`) carries
            // its authored call args (like tab index `i`) and no text payload.
            Self::EditorChange if action.editor_change && action.input_value.is_none() => {
                action.source.args.iter().map(AceStateValue::from).collect()
            }
            Self::EditorText(text) if action.editor_change => {
                let mut args: Vec<_> = action.source.args.iter().map(AceStateValue::from).collect();
                if let Some(position) = action.input_value {
                    if position == args.len() {
                        args.push(AceStateValue::Str(text));
                    } else if let Some(slot) = args.get_mut(position) {
                        *slot = AceStateValue::Str(text);
                    } else {
                        return Err(refused());
                    }
                } else if args.is_empty() {
                    args.push(AceStateValue::Str(text));
                }
                args
            }
            Self::EditorLink { target, anchor } => {
                vec![AceStateValue::Str(target), AceStateValue::Str(anchor)]
            }
            Self::ImageSurface(ImageSurfaceCarry::Wheel { delta_y, .. }) if delta_y.is_finite() => {
                vec![AceStateValue::F32(delta_y)]
            }
            Self::ImageSurface(ImageSurfaceCarry::Pan { dx, dy, phase }) if dx.is_finite() && dy.is_finite() => {
                vec![AceStateValue::F32(dx), AceStateValue::F32(dy), AceStateValue::Str(phase.as_str().into())]
            }
            _ => return Err(refused()),
        })
    }
}

/// Live slot data one desktop instance may hold. The AV ledger charges a
/// scanned media entry (17 fields, about 750 bytes of JSON) about 21 KB, so
/// the 8 MiB probe default admits fewer than 400 tracks: 020 with a real
/// library of 393 stopped at `live slot data would reach 8492851 bytes`.
/// 64 MiB admits about 3,000 tracks, but multi-call desktop `Tick` frames
/// sharing large `Rc` lists (such as 600-row diff views) are charged across
/// multiple live frame slots by `deep_size`, so allow 256 MiB on desktop.
const SLOT_BYTES: usize = 256 * 1024 * 1024;

fn frame_limits() -> ExecLimits {
    // A checked frame can replay and materialize a full file listing or tree.
    // Give each entry time to use the existing instruction budget on desktop.
    //
    // PLAN-118（T-03 真窗）：重模型应用（031-paint × 088 ColorPicker：入口
    // 模型重放 + 24×24 画布列表）单帧重放约 6–8s、~6M 步；4s 墙在真窗上
    // 直接判死。桌面帧预算按重模型抬到 20s / 60M 步（仍是具名资源拒绝，
    // 不是无限预算）。
    ExecLimits {
        max_steps: 60_000_000,
        wall: Duration::from_secs(20),
        max_slot_bytes: SLOT_BYTES,
        ..Default::default()
    }
}

/// 一个实例槽（keyed identity + 该实例的定向 op 历史）。
#[derive(Clone)]
struct Slot {
    identity: String,
    live: bool,
    generation: u64,
    ops: Vec<ScenarioOp>,
    frame: Option<Arc<PackageFrame>>,
    widget: Option<Arc<Mutex<MountedWidget>>>,
    store_leases: Vec<Arc<WidgetStoreLease>>,
    initialized: BTreeSet<usize>,
    timer_due: Vec<Instant>,
    child_timer_due: BTreeMap<frame::ChildTimerKey, Instant>,
    file_session: Option<Arc<FileSession>>,
    file_backend: Option<Arc<FileBackendSession>>,
    owns_file_backend: bool,
}

impl Slot {
    fn publish_frame(&mut self, mut frame: PackageFrame, now: Instant) {
        #[cfg(all(windows, feature = "doc-surface"))]
        if let Some(backend) = &self.file_backend {
            frame.document_backend = Arc::downgrade(backend);
        }
        frame.inherit_media_generations(self.frame.as_deref());
        let mut due = BTreeMap::new();
        for timer in &frame.child_timers {
            let key = &timer.key;
            let deadline = self.child_timer_due.get(key).copied().unwrap_or_else(|| {
                now + Duration::from_millis(u64::from(key.every_ms))
            });
            due.insert(key.clone(), deadline);
        }
        self.child_timer_due = due;
        self.frame = Some(Arc::new(frame));
    }
}

struct PackageTimer {
    interval: Duration,
    message: String,
}

/// PLAN-1134（T-02）：一个实例的在途工作 = 它的 owner 线程 + 待处理队列。
struct PackageHttpWork {
    generation: u64,
    cancel: Arc<AtomicBool>,
    owner: OwnerHandle,
}

impl Drop for PackageHttpWork {
    fn drop(&mut self) {
        // 卸载/释放 owner：线程在下一轮把排队与挂起的事件结算为 `Cancelled` 后退出。
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// PLAN-1134（AC-01）：台账行的时间与门闩状态（见 [`PackageStateEngine::event_rows_snapshot`]）。
/// PLAN-1134（AC-01）：包车道台账的一行（见 [`PackageStateEngine::event_rows_snapshot`]）。
pub struct LedgerRow {
    pub seq: u64,
    pub identity: String,
    pub msg: String,
    pub terminal: String,
    /// 派发时该实例已有请求在途。
    pub latched: bool,
    pub dispatched_ms: u128,
    /// 未结算为 `None`。
    pub settled_ms: Option<u128>,
}

#[derive(Clone, Copy)]
struct EventMeta {
    latched: bool,
    dispatched_ms: u128,
    settled_ms: Option<u128>,
}

/// PLAN-1134（T-02）：单个实例 owner 的待处理事件上限（超出 = `Overloaded`，不接纳）。
const OWNER_QUEUE_CAP: usize = 16;

/// PLAN-1134（T-02）：包车道事件台账上限（与组件车道同值）。
const OWNER_EVENT_LOG_CAP: usize = 256;

#[derive(Default)]
pub(super) struct PackageSnapshot {
    pub states: Vec<(String, AceStateValue)>,
    pub texts: Vec<String>,
}

/// AGE 包闭包的状态执行引擎（每 engine = 一个包工程；实例 = keyed 槽）。
pub struct PackageStateEngine {
    units: Vec<PackageModuleInput>,
    entry: String,
    entry_node: usize,
    event_anchor: Span,
    alias: LegacyWidgetAlias,
    message_spans: BTreeMap<String, Span>,
    slots: Vec<Slot>,
    next_generation: u64,
    checked_views: bool,
    startup_handlers: BTreeSet<usize>,
    live_package: Option<Arc<LivePackage>>,
    http_work: BTreeMap<usize, PackageHttpWork>,
    /// PLAN-1134（T-02）：包车道事件台账（含 `Dropped(HttpBusy/Overloaded/Superseded)`）。
    event_log: VecDeque<EventRecord>,
    /// PLAN-1134（T-02）：owner 已回收、尚未发布的结果（实例下标、世代、结果）。
    pending_progress: VecDeque<(usize, u64, OwnerProgress)>,
    next_event_seq: u64,
    current_event_seq: Option<u64>,
    /// PLAN-1134（AC-01）：派发时该实例已有请求在途的事件序号（台账配对的门闩状态）。
    event_meta: BTreeMap<u64, EventMeta>,
    /// 台账时间的零点（引擎创建时刻）。
    created: Instant,
    timers: Vec<PackageTimer>,
    file_directory: Option<FileDirectoryBinding>,
    file_mutation: Option<FileMutationBinding>,
    file_open: Option<FileOpenBinding>,
    file_backend: Option<(SessionSpec, Option<PathBuf>)>,
    photo_backend_app: Option<String>,
    routed_backends: BTreeMap<String, Arc<FileBackendSession>>,
    routed_store_owner: Option<Arc<WidgetStoreOwner>>,
    preferences: Vec<auto_ui_dialect::preferences::PreferenceBinding>,
    todo_reply: Option<String>,
    todo_service: Option<(ServiceBinding, RealmId)>,
    todo_tabs: BTreeMap<String, TodoTab>,
    /// PLAN-120（T-15）：`msg` 声明的载荷元数（脚本化 `send` / 流事件用）。
    message_arities: BTreeMap<String, usize>,
    cache_key: Option<String>,
}

/// The outcome of replaying child-to-parent root forwards drained by one update.
#[derive(Default)]
pub(crate) struct RootReplay {
    pub replayed: usize,
    /// The root states of the last replayed forward that completed synchronously;
    /// `None` while a replayed HTTP transition is still in flight or was refused.
    pub states: Option<Vec<(String, AceStateValue)>>,
    pub errors: Vec<String>,
}

#[derive(Clone)]
pub(in crate::ui) struct RootNodeMeta {
    pub(super) name: String,
    pub(super) file_root: Option<String>,
    pub(super) shortcuts: BTreeMap<String, String>,
    pub(super) actions: super::ace_actions::Registry,
    pub(super) widget_initial_bools: BTreeMap<String, bool>,
    pub(super) literal_navigation_menu: bool,
    pub(super) view_items: Vec<ace_core::source::age_component::ComponentViewItem>,
}

impl PackageStateEngine {
    /// PLAN-110：排空子→父转发进来的根消息，并按 checked dispatch 重放。
    pub(crate) fn replay_root_forwards(&mut self, index: usize) -> RootReplay {
        let mut replay = RootReplay::default();
        let Some(live) = self.live_package.clone() else { return replay };
        let forwards = live.take_root_forwards();
        if forwards.is_empty() {
            return replay;
        }
        replay.replayed = forwards.len();
        let entry_node = self.entry_node;
        for (message, args) in forwards {
            let values: Vec<AceStateValue> = args.iter().map(AceStateValue::from).collect();
            match self.dispatch_checked(
                index,
                entry_node,
                // A forwarded message targets the root, not the child site it came from.
                &[],
                &message,
                &values,
                Span { start: 0, end: 0 },
            ) {
                Ok(DispatchOutcome::Delivered(states)) => replay.states = Some(states),
                Ok(_) => replay.states = None,
                Err(error) => {
                    replay.states = None;
                    replay.errors.push(error);
                }
            }
        }
        replay
    }

    /// PLAN-120（T-15）：`msg` 声明的载荷元数（脚本化 `send` 用）。
    pub(super) fn message_arity(&self, message: &str) -> Option<usize> {
        self.message_arities.get(message).copied()
    }

    /// PLAN-110（Q8）：可带记录载荷的根消息（流事件的路由面）。
    pub fn payload_messages(&self, _identity: &str) -> Vec<(String, Vec<String>)> {
        self.live_package.as_ref().map(|live| live.payload_messages()).unwrap_or_default()
    }

    /// PLAN-110：按记录字段派发一条根消息（流事件的目标带载荷时用）。
    pub(crate) fn dispatch_root_record(
        &mut self,
        identity: &str,
        message: &str,
        fields: &[ComponentFieldValue],
    ) -> Result<DispatchOutcome, String> {
        let index = self.slot(identity).ok_or("checked view is not mounted")?;
        self.dispatch_checked_input(
            index, self.entry_node, &[], message, &[], Span { start: 0, end: 0 }, None, Some(fields),
        )
    }

    /// 以一次试验编译（1 实例、零 op）校验工程形状；错误带具名诊断码。
    pub fn new(
        units: Vec<PackageModuleInput>,
        entry: &str,
        alias: LegacyWidgetAlias,
    ) -> Result<Self, String> {
        Self::new_with_root(units, entry, alias).map(|(engine, _)| engine)
    }

    pub(super) fn new_with_root(
        units: Vec<PackageModuleInput>,
        entry: &str,
        alias: LegacyWidgetAlias,
    ) -> Result<(Self, RootNodeMeta), String> {
        let dir = cache::resolve_cache_dir();
        Self::new_with_root_in(units, entry, alias, dir.as_deref())
    }

    pub(in crate::ui) fn from_restored(
        entry: &str,
        alias: LegacyWidgetAlias,
        restored: cache::RestoredBridge,
    ) -> (Self, RootNodeMeta) {
        let timers = restored
            .timers
            .into_iter()
            .map(|(ms, message)| PackageTimer {
                interval: Duration::from_millis(ms),
                message,
            })
            .collect();
        let engine = Self {
            units: Vec::new(),
            entry: entry.to_string(),
            entry_node: restored.entry_node,
            event_anchor: restored.event_anchor,
            alias,
            message_spans: restored.message_spans,
            message_arities: restored.message_arities,
            slots: Vec::new(),
            next_generation: 1,
            checked_views: true,
            startup_handlers: BTreeSet::new(),
            live_package: Some(restored.live_package),
            http_work: BTreeMap::new(),
            event_log: VecDeque::new(),
            pending_progress: VecDeque::new(),
            next_event_seq: 1,
            current_event_seq: None,
            event_meta: BTreeMap::new(),
            created: Instant::now(),
            timers,
            file_directory: restored.file_directory,
            file_mutation: restored.file_mutation,
            file_open: restored.file_open,
            file_backend: None,
            photo_backend_app: None,
            routed_backends: BTreeMap::new(),
            routed_store_owner: None,
            preferences: restored.preferences,
            todo_reply: restored.todo_reply,
            todo_service: None,
            todo_tabs: BTreeMap::new(),
            cache_key: Some(restored.pkg_key),
        };
        (engine, restored.root_meta)
    }

    pub(in crate::ui) fn cache_key(&self) -> Option<&str> {
        self.cache_key.as_deref()
    }

    pub(in crate::ui) fn has_live_package(&self) -> bool {
        self.live_package.is_some()
    }

    fn lazy_widget_enabled() -> bool {
        !matches!(
            std::env::var("AUTO_AV_LAZY").ok().as_deref(),
            Some("0" | "false" | "FALSE" | "no")
        )
    }

    pub(in crate::ui) fn new_with_root_in(
        units: Vec<PackageModuleInput>,
        entry: &str,
        alias: LegacyWidgetAlias,
        cache_dir: Option<&Path>,
    ) -> Result<(Self, RootNodeMeta), String> {
        let live_caps = [PACKAGES_CAPABILITY.to_string(), "av.text.scan/1".to_string()];
        if let Some(dir) = cache_dir {
            if let Some(restored) = cache::try_restore_bridge_at(dir, &units, entry, alias, &live_caps) {
                return Ok(Self::from_restored(entry, alias, restored));
            }
        }

        let use_lazy = Self::lazy_widget_enabled();
        let permit = cache_dir.and_then(|dir| cache::cold_compile_permit(dir, units.len()));
        let compile_start = Instant::now();
        let compile_result = if use_lazy {
            let lazy_res = ace_core::source::age_package::compile_age_package_widget_runtime_lazy(
                &units,
                entry,
                alias,
                &live_caps,
                &ace_core::source::age_package::WidgetLazyMode::LazyStartup,
            );
            match lazy_res {
                Err(diagnostics)
                    if diagnostics.iter().any(|d| {
                        d.code == "source.module-symbol"
                            && d.message.contains("__age_store_call_")
                    }) =>
                {
                    ace_core::source::age_package::compile_age_package_widget_runtime(
                        &units,
                        entry,
                        alias,
                        &live_caps,
                    )
                }
                other => other,
            }
        } else {
            ace_core::source::age_package::compile_age_package_widget_runtime(
                &units,
                entry,
                alias,
                &live_caps,
            )
        };
        let (compiled, has_widget_runtime) = match compile_result {
            Ok(compiled) => (compiled, true),
            Err(diagnostics)
                if diagnostics.iter().all(|diagnostic| {
                    diagnostic.code.starts_with("source.age.widget-runtime-")
                }) =>
            {
                (compile_package(&units, entry, alias, 1, Vec::new())?, false)
            }
            Err(diagnostics) => {
                if std::env::var_os("AUTO_UI_PACKAGE_DIAG").is_some() {
                    for (index, unit) in units.iter().enumerate() {
                        eprintln!(
                            "[package-diag] unit {index} {}::{} bytes={}",
                            unit.package,
                            unit.id,
                            unit.source.len()
                        );
                    }
                    for diagnostic in &diagnostics {
                        eprintln!(
                            "[package-diag] {}: {} @{}..{}",
                            diagnostic.code,
                            diagnostic.message,
                            diagnostic.span.start,
                            diagnostic.span.end
                        );
                    }
                }
                return Err(package_diagnostic(&diagnostics));
            }
        };
        drop(permit);
        let (entry_node, component) = compiled
            .description
            .components
            .iter()
            .enumerate()
            .find(|(_, component)| component.module == entry)
            .ok_or_else(|| format!("entry module `{entry}` declares no component"))?;
        let has_entry_view = compiled.symbol_of_in(entry, &widget_view_fn_name_at(entry_node, 0)).is_some()
            || compiled.widget_runtime.iter().any(|rt| {
                rt.node == entry_node && compiled.symbol_of_in(entry, &rt.view).is_some()
            });
        if !has_entry_view && component.members.iter().any(|row| row.role == "timer") {
            return Err("ace.desktop.timer-view: timers require an ordinary checked entry view".into());
        }
        let mut timers: Vec<_> = component.members.iter().filter(|row| row.role == "timer")
            .map(|row| PackageTimer {
                interval: Duration::from_millis(
                    row.num.and_then(widget_timer_interval_ms).expect("checked timer interval").into(),
                ),
                message: row.name.clone(),
            })
            .collect();
        // PLAN-984 B-EDIT: legacy `.Tick` + `var interval int = <ms>` contract
        // (mirrors AceComponentBridge::tick_interval_ms; drives auto-edit's
        // deferred `RunPendingLoad` + `ConsumeOpen` tick loop on Package lane).
        if timers.is_empty()
            && has_entry_view
            && component.handler_msgs.iter().any(|name| name == "Tick")
            && component
                .fields
                .iter()
                .any(|(f, _)| matches!(f.as_str(), "interval" | "st_interval"))
        {
            let parse_interval = |src: &str| {
                src.lines().find_map(|line| {
                    let t = line.trim();
                    let rest = t
                        .strip_prefix("var interval int =")
                        .or_else(|| t.strip_prefix("var interval ="))?;
                    rest.split("//")
                        .next()?
                        .trim()
                        .parse::<u64>()
                        .ok()
                        .filter(|&v| v > 0)
                })
            };
            let ms = units
                .iter()
                .find(|u| format!("{}::{}", u.package, u.id) == entry)
                .and_then(|u| parse_interval(&u.source))
                .or_else(|| units.iter().find_map(|u| parse_interval(&u.source)))
                .unwrap_or(100);
            timers.push(PackageTimer {
                interval: Duration::from_millis(ms.max(20)),
                message: "Tick".into(),
            });
        }
        let checked_views = compiled.first_widget_ref().is_some() || has_entry_view;
        let file_directory = FileDirectoryBinding::from_package(&compiled, component)?;
        let file_mutation = FileMutationBinding::from_component(component)?;
        let file_open = FileOpenBinding::from_component(component)?;
        let preferences = preferences::checked_bindings(component)?;
        let todo_reply = component.members.iter()
            .find(|row| row.role == "bind" && row.name == TODO_SERVICE_BINDING)
            .and_then(|row| row.text.clone());
        if !preferences.is_empty() && !has_entry_view {
            return Err("ace.desktop.storage-binding: storage requires a checked entry view".into());
        }
        if (file_directory.is_some() || file_mutation.is_some() || file_open.is_some()) && !has_entry_view {
            return Err("ace.desktop.file-binding: file requests require a checked entry view".into());
        }
        let live_package = if has_entry_view && has_widget_runtime {
            if use_lazy {
                let lazy_cfg = ace_av::age_package::live_session::WidgetLazyConfig {
                    inputs: units.clone(),
                    entry: entry.to_owned(),
                    alias,
                    capabilities: live_caps.to_vec(),
                    package_key: cache::package_cache_key(&units, entry, alias, &live_caps),
                    cache_dir: cache_dir.map(Path::to_path_buf),
                };
                LivePackage::prepare_from_compiled_lazy(&compiled, entry, component, lazy_cfg)?
                    .map(Arc::new)
            } else {
                LivePackage::prepare_from_compiled(&compiled, entry, component)?.map(Arc::new)
            }
        } else {
            None
        };
        if std::env::var_os("AUTO_AV_CACHE_DIAG").is_some() {
            if let Some(lp) = live_package.as_ref() {
                if let Some(stats) = lp.lazy_stats() {
                    eprintln!(
                        "[ace-lazy] STARTUP entry={} total_handlers={} eager={} lazy_stubs={} untouched_pct={:.1}% compile_ms={}",
                        entry,
                        stats.total_handlers,
                        stats.eager_handlers,
                        stats.lazy_stubs,
                        stats.untouched_pct(),
                        compile_start.elapsed().as_millis(),
                    );
                }
            }
        }
        if todo_reply.is_some() && live_package.is_none() {
            return Err("ace.desktop.todo-binding: a checked live entry view is required".into());
        }
        let startup_handlers = if checked_views && live_package.is_none() {
            Self::initial_widget_handlers(&compiled, entry_node)?
        } else {
            BTreeSet::new()
        };
        let event_anchor = component.head_span;
        let message_spans: BTreeMap<String, Span> = component.messages.iter()
            .map(|message| (message.name.clone(), message.span)).collect();
        let message_arities: BTreeMap<String, usize> = component.messages.iter()
            .map(|message| (message.name.clone(), message.payload.len())).collect();
        let timer_specs: Vec<(u64, String)> = timers
            .iter()
            .map(|timer| (timer.interval.as_millis() as u64, timer.message.clone()))
            .collect();
        let mut engine = Self {
            units,
            entry: entry.to_string(),
            entry_node,
            event_anchor,
            alias,
            message_spans,
            message_arities,
            slots: Vec::new(),
            next_generation: 1,
            checked_views,
            startup_handlers,
            live_package,
            http_work: BTreeMap::new(),
            event_log: VecDeque::new(),
            pending_progress: VecDeque::new(),
            next_event_seq: 1,
            current_event_seq: None,
            event_meta: BTreeMap::new(),
            created: Instant::now(),
            timers,
            file_directory,
            file_mutation,
            file_open,
            file_backend: None,
            photo_backend_app: None,
            routed_backends: BTreeMap::new(),
            routed_store_owner: None,
            preferences,
            todo_reply,
            todo_service: None,
            todo_tabs: BTreeMap::new(),
            cache_key: None,
        };
        // Verify that both reply constructors match the package before a host can
        // authorize any access. This compilation never runs the filesystem.
        if let Some(binding) = &engine.file_directory {
            engine.compile(1, binding.check_replies(entry_node))?;
        }
        let node = compiled.entry_node().ok_or_else(|| format!("entry module `{entry}` declares no component"))?;
        let actions_text = node
            .members
            .iter()
            .filter(|row| row.role == "actions")
            .find_map(|row| row.text.as_deref());
        let file_root = node
            .members
            .iter()
            .find(|row| row.role == "bind" && row.name == "file:root")
            .and_then(|row| row.text.clone());
        let root_meta = RootNodeMeta {
            name: node.name.name.clone(),
            file_root,
            shortcuts: if checked_views {
                super::ace_shortcuts::widget_shortcuts(&node.members, &node.messages)
            } else {
                Default::default()
            },
            actions: actions_text.map(super::ace_actions::parse).unwrap_or_default(),
            widget_initial_bools: super::ace_node_desktop::widgets::initial_bools(&node.fields),
            literal_navigation_menu: super::ace_node_desktop::widgets::literal_navigation_menu_page(node),
            view_items: node.view.tree.clone(),
        };
        if checked_views {
            if let (Some(dir), Some(live)) = (cache_dir, engine.live_package.as_ref()) {
                engine.cache_key = cache::save_bridge_at(
                    dir,
                    cache::SaveBridgeInput {
                        units: &engine.units,
                        entry: &engine.entry,
                        alias: engine.alias,
                        capabilities: &live_caps,
                        entry_node: engine.entry_node,
                        event_anchor: engine.event_anchor,
                        message_spans: &engine.message_spans,
                        message_arities: &engine.message_arities,
                        timers: &timer_specs,
                        file_directory: engine.file_directory.as_ref(),
                        file_mutation: engine.file_mutation.as_ref(),
                        file_open: engine.file_open.as_ref(),
                        preferences: &engine.preferences,
                        todo_reply: engine.todo_reply.as_deref(),
                        actions_text,
                        root_meta: &root_meta,
                        live,
                        compile_ms: compile_start.elapsed().as_millis() as u64,
                    },
                );
            }
        }
        Ok((engine, root_meta))
    }

    pub(crate) fn has_checked_view(&self) -> bool {
        self.checked_views
    }

    pub(super) fn set_file_backend(&mut self, spec: SessionSpec, source_dir: &Path) {
        self.file_backend = Some((spec, Some(source_dir.to_path_buf())));
    }

    pub(super) fn set_app_backend(&mut self, spec: SessionSpec) {
        self.file_backend = Some((spec, None));
    }

    pub(super) fn set_photo_backend(&mut self, app_id: impl Into<String>) {
        self.photo_backend_app = Some(app_id.into());
    }

    pub(super) fn set_routed_backends(&mut self, backends: BTreeMap<String, Arc<FileBackendSession>>) {
        self.routed_backends = backends;
    }

    pub(super) fn set_routed_store_owner(&mut self, owner: Option<Arc<WidgetStoreOwner>>) {
        self.routed_store_owner = owner;
    }

    pub(super) fn refresh_routed_stores(&mut self) -> Vec<(usize, Result<Arc<PackageFrame>, String>)> {
        let Some(live) = self.live_package.as_ref() else { return Vec::new() };
        let directory = self.file_directory.as_ref();
        let mutation = self.file_mutation.as_ref();
        let open = self.file_open.as_ref();
        self.slots.iter_mut().enumerate().filter_map(|(index, slot)| {
            if slot.store_leases.is_empty() || self.http_work.contains_key(&index) {
                return None;
            }
            let mount = slot.widget.as_deref()?;
            let previous = slot.frame.as_ref()?;
            let bindings = LiveBindings { file: slot.file_session.as_deref(), directory, mutation, open };
            match live.refresh_store(mount, previous.revision + 1, bindings) {
                Ok(None) => None,
                Ok(Some(frame)) => {
                    preferences::save_changes(&self.preferences, &previous.states, &frame.states);
                    slot.publish_frame(frame, Instant::now());
                    Some((index, Ok(slot.frame.as_ref().expect("published frame").clone())))
                }
                Err(error) => Some((index, Err(error))),
            }
        }).collect()
    }

    pub(super) fn app_backends(&self) -> BTreeMap<String, Arc<FileBackendSession>> {
        self.slots.iter().filter_map(|slot| {
            slot.file_backend.as_ref().filter(|_| slot.live).map(|backend| {
                (slot.identity.clone(), backend.clone())
            })
        }).collect()
    }

    pub(crate) fn needs_todo_service(&self) -> bool {
        self.todo_reply.is_some()
    }

    pub(crate) fn install_todo_service(&mut self, binding: ServiceBinding, realm: RealmId) -> Result<(), String> {
        if self.todo_reply.is_none() || self.slots.iter().any(|slot| slot.live) {
            return Err("ace.desktop.todo-binding: install a service on a checked, unmounted Todo package".into());
        }
        self.todo_service = Some((binding, realm));
        Ok(())
    }

    pub(crate) fn poll_todo_service(&mut self, identity: &str) -> Result<Option<(String, Vec<(String, AceStateValue)>)>, String> {
        let Some(index) = self.slot(identity).filter(|&index| self.slots[index].live) else {
            return Ok(None);
        };
        let Some(tab) = self.todo_tabs.get_mut(identity) else {
            return Ok(None);
        };
        let slot = &mut self.slots[index];
        let frame = slot.frame.as_ref().ok_or("Todo service has no checked frame")?;
        let payload = match tab.poll() {
            Some(payload) => Some(payload),
            None => {
                use todo_service::{DONE_FIELD, ID_FIELD, OPERATION_FIELD, REQUEST_FIELD, TEXT_FIELD};
                let state = |name| frame.states.iter().find(|(field, _)| {
                    field.strip_prefix("st_").unwrap_or(field) == name
                }).map(|(_, value)| value);
                let (Some(AceStateValue::Int(sequence)), Some(AceStateValue::Str(operation)),
                    Some(AceStateValue::Int(id)), Some(AceStateValue::Str(text)),
                    Some(AceStateValue::Bool(done))) =
                    (state(REQUEST_FIELD), state(OPERATION_FIELD), state(ID_FIELD), state(TEXT_FIELD), state(DONE_FIELD))
                else {
                    return Err("ace.desktop.todo-binding: invalid checked Todo request fields".into());
                };
                tab.observe(*sequence, operation, *id, text, *done)
            }
        };
        let Some(payload) = payload else { return Ok(None) };
        let live = self.live_package.as_ref().ok_or("Todo service has no live package")?;
        let mount = slot.widget.as_deref().ok_or("Todo service mount was released")?;
        let message = self.todo_reply.as_deref().ok_or("Todo service has no checked reply")?;
        let mut next = live.todo_reply(mount, frame.revision + 1, message, payload)?;
        next.inherit_media_generations(Some(frame));
        let states = next.states.clone();
        slot.frame = Some(Arc::new(next));
        Ok(Some((message.to_owned(), states)))
    }

    /// 试验/重放共用：按场景编译一次包闭包。
    fn compile(
        &self,
        instances: usize,
        ops: Vec<ScenarioOp>,
    ) -> Result<ace_core::source::age_package::AgePackageCompilation, String> {
        compile_package(&self.units, &self.entry, self.alias, instances, ops)
    }

    fn slot(&self, identity: &str) -> Option<usize> {
        self.slots.iter().position(|s| s.identity == identity)
    }

    /// 挂载 keyed 实例。包面场景**没有** props/initials 面：非空种子具名拒
    /// （不静默丢种子、也不假装已承接）。
    pub fn mount(
        &mut self,
        identity: &str,
        initials: Vec<(String, InitialValue)>,
    ) -> Result<u64, String> {
        if !initials.is_empty() {
            return Err(
                "the AGE package scenario has no props/initials surface yet; seed the model \
                 in source (package initials are a named pending surface)"
                    .to_string(),
            );
        }
        if let Some(i) = self.slot(identity) {
            if self.slots[i].live {
                return Err(format!("instance `{identity}` is already mounted"));
            }
        }
        let generation = self.next_generation;
        let file_backend = match &self.file_backend {
            Some((spec, Some(source))) => Some(Arc::new(crate::native_proxy::native_files::open(spec, source)?)),
            Some((spec, None)) => Some(Arc::new(crate::native_proxy::native_files::open_app(spec)?)),
            None => match &self.photo_backend_app {
                Some(app_id) => Some(Arc::new(crate::native_proxy::native_files::open_photo_only(app_id)?)),
                None => self.routed_backends.get(identity).cloned(),
            },
        };
        let file_session = file_backend.as_ref().map(|backend| backend.file_access())
            .or_else(|| {
                (self.file_directory.is_some() || self.file_mutation.is_some() || self.file_open.is_some())
                    .then(|| Arc::new(FileSession::default()))
            });
        let todo = if self.todo_reply.is_some() {
            let (binding, realm) = self.todo_service.as_ref()
                .ok_or("ace.desktop.todo-binding: host has not granted the local Todo service")?;
            Some(TodoTab::open(binding, *realm).map_err(|error| format!("Todo lease: {error:?}"))?)
        } else {
            None
        };
        let mut slot = Slot {
            identity: identity.to_string(), live: true, generation,
            ops: Vec::new(), frame: None, initialized: BTreeSet::new(), timer_due: Vec::new(),
                child_timer_due: BTreeMap::new(),
            widget: None,
            store_leases: Vec::new(),
            file_session,
            file_backend,
            owns_file_backend: self.file_backend.is_some() || self.photo_backend_app.is_some(),
        };
        if let Some(live) = &self.live_package {
            let store = self.routed_store_owner.as_deref().map(|owner| (owner, identity));
            let (mount, store_leases, frame) = live.mount(
                generation, &self.preferences, slot.file_backend.clone(), store,
                LiveBindings {
                    file: slot.file_session.as_deref(), directory: self.file_directory.as_ref(),
                    mutation: self.file_mutation.as_ref(), open: self.file_open.as_ref(),
                },
            )?;
            slot.publish_frame(frame, Instant::now());
            slot.widget = Some(mount);
            slot.store_leases = store_leases;
        } else if self.checked_views {
            slot.initialized = self.startup_handlers.clone();
            slot.ops.extend(self.startup_handlers.iter().copied().map(Self::init_op));
            for (message, value) in preferences::restore(&self.preferences) {
                slot.ops.push(ScenarioOp::ForNode {
                    node: self.entry_node,
                    op: Box::new(ScenarioOp::send_args_from_values(
                        0, message, &[InitialValue::Str(value)], self.event_anchor,
                    )),
                });
            }
            self.refresh_frame(&mut slot)?;
            self.resolve_frame_requests(&mut slot)?;
        }
        self.next_generation += 1;
        if let Some(i) = self.slot(identity) {
            self.slots[i] = slot;
        } else {
            self.slots.push(slot);
        }
        if let Some(tab) = todo {
            self.todo_tabs.insert(identity.to_owned(), tab);
        }
        Ok(generation)
    }

    pub(crate) fn unmount(&mut self, identity: &str) {
        self.todo_tabs.remove(identity);
        if let Some(i) = self.slot(identity) {
            self.settle_terminal(identity, |terminal| matches!(terminal, EventTerminal::InFlight), |_record| EventTerminal::Closed);
            let slot = &mut self.slots[i];
            for lease in slot.store_leases.drain(..) {
                lease.close();
            }
            self.http_work.remove(&i);
            slot.live = false;
            slot.frame = None;
            slot.widget = None;
            slot.ops.clear();
            slot.initialized.clear();
            slot.timer_due.clear();
            slot.child_timer_due.clear();
            let access = slot.file_session.take();
            if let Some(backend) = slot.file_backend.take() {
                if slot.owns_file_backend {
                    backend.close();
                }
            } else if let Some(session) = access {
                session.close();
            }
        }
    }

    pub(crate) fn grant_file_read(&self, identity: &str, root: &Path) -> Result<(), String> {
        self.grant_file_access(identity, root, FileWritePermissions::default())
    }

    pub(crate) fn file_bindings(
        &self,
    ) -> (
        Option<FileDirectoryBinding>,
        Option<FileMutationBinding>,
        Option<FileOpenBinding>,
    ) {
        (
            self.file_directory.clone(),
            self.file_mutation.clone(),
            self.file_open.clone(),
        )
    }

    pub(crate) fn grant_file_access(&self, identity: &str, root: &Path, writes: FileWritePermissions) -> Result<(), String> {
        self.file_session(identity)?.grant(root, writes).map_err(|error| error.to_string())
    }

    pub(crate) fn revoke_file_read(&self, identity: &str) -> Result<(), String> {
        self.file_session(identity)?.revoke();
        Ok(())
    }

    fn file_session(&self, identity: &str) -> Result<&FileSession, String> {
        self.slot(identity)
            .and_then(|index| self.slots.get(index))
            .filter(|slot| slot.live)
            .and_then(|slot| slot.file_session.as_deref())
            .ok_or_else(|| "ace.desktop.file-session: no live file binding for the instance".into())
    }

    pub(crate) fn start_timers(&mut self, now: Instant) {
        for slot in self.slots.iter_mut().filter(|slot| slot.live) {
            slot.timer_due = self.timers.iter().map(|timer| now + timer.interval).collect();
            for (key, due) in &mut slot.child_timer_due {
                *due = now + Duration::from_millis(u64::from(key.every_ms));
            }
        }
    }

    pub(crate) fn dispatch_due_timer(
        &mut self,
        now: Instant,
    ) -> Option<(usize, String, Result<DispatchOutcome, String>)> {
        let mut due = None;
        for (instance, slot) in self.slots.iter_mut().enumerate() {
            if self.http_work.contains_key(&instance) {
                continue;
            }
            let Some(frame) = &slot.frame else { continue };
            for (timer, time) in slot.timer_due.iter_mut().enumerate() {
                if *time > now {
                    continue;
                }
                if !frame.timer_enabled[timer] {
                    *time = now + self.timers[timer].interval;
                    continue;
                }
                if due.is_none_or(|(earliest, _, _)| *time < earliest) {
                    due = Some((*time, instance, timer));
                }
            }
        }
        let child = self.slots.iter().enumerate()
            .filter_map(|(index, slot)| {
                if !slot.live || self.http_work.contains_key(&index) {
                    return None;
                }
                let (key, deadline) = slot.child_timer_due.iter()
                    .filter(|(_, due)| **due <= now)
                    .min_by_key(|(_, due)| **due)?;
                let timer = slot.frame.as_ref()?.child_timers.iter().find(|timer| timer.key == *key)?;
                Some((*deadline, index, timer))
            })
            .min_by_key(|(deadline, _, _)| *deadline);
        if let Some((_, index, timer)) =
            child.filter(|(deadline, _, _)| due.is_none_or(|(root, _, _)| *deadline < root))
        {
            let timer = timer.clone();
            self.slots[index].child_timer_due.insert(
                timer.key.clone(),
                now + Duration::from_millis(u64::from(timer.key.every_ms)),
            );
            let anchor = Span { start: timer.anchor, end: timer.anchor };
            let message = timer.key.message;
            let result = self.dispatch_checked(index, timer.node, &timer.instance, &message, &[], anchor);
            return Some((index, message, result));
        }
        let (_, instance, index) = due?;
        let timer = &self.timers[index];
        self.slots[instance].timer_due[index] = now + timer.interval;
        let message = timer.message.clone();
        let result = self.dispatch_checked(instance, self.entry_node, &[], &message, &[], self.event_anchor);
        Some((instance, message, result))
    }

    pub fn package_frame(&self, identity: &str) -> Option<Arc<PackageFrame>> {
        self.slots.get(self.slot(identity)?)?.frame.clone()
    }

    fn initial_widget_handlers(compiled: &AgePackageCompilation, entry: usize) -> Result<BTreeSet<usize>, String> {
        if !compiled.description.components.iter().any(|node| node.handler_msgs.iter().any(|msg| msg == "Init")) {
            return Ok(BTreeSet::new());
        }
        let root = &compiled.description.components[entry];
        let syntax = compiled.bound.units.get(&root.module)
            .and_then(|unit| unit.age_components.iter().find(|(node, _, _)| node.name.name == root.name))
            .map(|(node, _, _)| &node.view);
        let unconditional = syntax.is_some_and(|view| {
            use ace_core::source::age_component::{view_contains_cond, view_contains_for};
            view.named_trees.is_empty()
                && view_contains_cond(&view.tree).is_none()
                && view_contains_for(&view.tree).is_none()
        });
        let mut visible = BTreeSet::from([entry]);
        if unconditional {
            let sites = compiled.widget_refs.get(&(root.module.clone(), root.name.clone()));
            visible.extend(sites.into_iter().flatten().filter_map(|site| {
                compiled.description.components.iter().position(|node| node.module == site.module && node.name == site.node)
            }));
        } else {
            // The checked entry decides which children mounted in a conditional
            // or repeated view. Inactive branches do not run Init.
            //
            // PLAN-118（T-03 真窗）：预 Init 求值可能读尚未种下的列表元素
            // （031-paint 的视图叶 `.px[42]`，而 `.px` 由 `.Init` 填 256 项）——
            // 求值失败不得让装载失败：退回「入口 + 全部站点」的可见集，
            // Init 补齐状态后按真实帧重算。
            match ace_av::age_package::evaluate_package_entry_view(compiled, 0, &frame_limits()) {
                Ok(items) => {
                    let mut pending: Vec<_> = items.iter().collect();
                    while let Some(item) = pending.pop() {
                        let WidgetViewItem::Element(element) = item else { continue };
                        if let Some(site) = frame::child_site(&compiled.description, &compiled.widget_refs, entry, element) {
                            if let Some(index) = compiled.description.components.iter()
                                .position(|node| node.module == site.module && node.name == site.node)
                            {
                                visible.insert(index);
                            }
                        } else {
                            pending.extend(&element.children);
                        }
                    }
                }
                Err(_) => {
                    let sites = compiled.widget_refs.get(&(root.module.clone(), root.name.clone()));
                    visible.extend(sites.into_iter().flatten().filter_map(|site| {
                        compiled.description.components.iter().position(|node| node.module == site.module && node.name == site.node)
                    }));
                }
            }
        }
        visible.retain(|&index| compiled.description.components[index].handler_msgs.iter().any(|msg| msg == "Init"));
        Ok(visible)
    }

    fn init_op(node: usize) -> ScenarioOp {
        ScenarioOp::ForNode {
            node,
            op: Box::new(ScenarioOp::Send { instance: 0, msg: "Init".into() }),
        }
    }

    fn init_visible(compiled: &AgePackageCompilation, visible: BTreeSet<usize>, slot: &mut Slot) -> bool {
        let before = slot.ops.len();
        for index in visible {
            if compiled.description.components[index].handler_msgs.iter().any(|msg| msg == "Init")
                && slot.initialized.insert(index)
            {
                slot.ops.push(Self::init_op(index));
            }
        }
        before != slot.ops.len()
    }

    fn refresh_frame(&self, slot: &mut Slot) -> Result<(), String> {
        self.refresh_frame_from(slot, None)
    }

    fn refresh_frame_from(&self, slot: &mut Slot, mut first: Option<AgePackageCompilation>) -> Result<(), String> {
        let revision = slot.frame.as_ref().map_or(1, |frame| frame.revision + 1);
        loop {
            let compiled = match first.take() {
                Some(compiled) => compiled,
                None => self.compile(1, slot.ops.clone())?,
            };
            let frame = frame::render(&compiled, self.entry_node, revision)?;
            if !Self::init_visible(&compiled, frame.mounted.clone(), slot) {
                slot.publish_frame(frame, Instant::now());
                return Ok(());
            }
        }
    }

    fn resolve_directory_request(&self, trial: &mut Slot) -> Result<(), String> {
        let Some(binding) = &self.file_directory else { return Ok(()) };
        let frame = trial.frame.as_ref().expect("checked frame before file effects");
        let Some(path) = binding.pending_path(&frame.states)?.map(str::to_owned) else { return Ok(()) };
        self.complete_directory_request(trial, binding, &path)
    }

    fn complete_directory_request(&self, trial: &mut Slot, binding: &FileDirectoryBinding, path: &str)
        -> Result<(), String>
    {
        let access = trial.file_session.as_ref().expect("file binding owns a session");
        // Only this event commit executes I/O. Replays receive its typed reply
        // from the scenario and never ask the filesystem again.
        let listing = FileDirectoryBinding::list(access, path);
        trial.ops.push(binding.reply(self.entry_node, listing));
        self.refresh_frame(trial)?;
        let frame = trial.frame.as_ref().expect("checked reply frame");
        if binding.pending_path(&frame.states)?.is_some() {
            return Err("ace.desktop.file-reply: directory reply must clear the pending request".into());
        }
        Ok(())
    }

    fn refresh_after_event(&self, trial: &mut Slot) -> Result<(), String> {
        let mut fields = Vec::new();
        if self.file_directory.is_some() { fields.extend_from_slice(file_directory::REQUEST_FIELDS); }
        if self.file_mutation.is_some() { fields.extend_from_slice(file_mutation::REQUEST_FIELDS); }
        if self.file_open.is_some() { fields.extend_from_slice(file_open::REQUEST_FIELDS); }
        if fields.is_empty() { return self.refresh_frame(trial); }
        let compiled = self.compile(1, trial.ops.clone())?;
        // Inspect the checked intent before rendering any intermediate view.
        let request: Vec<_> = ace_av::age_package::observe_package_scalar_fields(
            &compiled, self.entry_node, 0, Some(&fields), &frame_limits(),
        )?.into_iter().map(|(name, value)| (name, AceStateValue::from(&value))).collect();
        if let Some(binding) = &self.file_mutation {
            if let Some(action) = binding.pending_request(&request)? {
                return self.complete_mutation_request(trial, binding, action);
            }
        }
        if let Some(binding) = &self.file_directory {
            if let Some(path) = binding.pending_path(&request)? {
                return self.complete_directory_request(trial, binding, path);
            }
        }
        if let Some(binding) = &self.file_open {
            if let Some(path) = binding.pending_path(&request)? {
                return self.complete_open_request(trial, binding, path);
            }
        }
        self.refresh_frame_from(trial, Some(compiled))?;
        self.resolve_frame_requests(trial)
    }

    fn resolve_frame_requests(&self, trial: &mut Slot) -> Result<(), String> {
        if let Some(binding) = &self.file_mutation {
            let frame = trial.frame.as_ref().expect("checked frame before file effects").clone();
            if let Some(action) = binding.pending_request(&frame.states)? {
                return self.complete_mutation_request(trial, binding, action);
            }
        }
        if let Some(binding) = &self.file_open {
            let frame = trial.frame.as_ref().expect("checked frame before file effects").clone();
            if let Some(path) = binding.pending_path(&frame.states)? {
                return self.complete_open_request(trial, binding, path);
            }
        }
        self.resolve_directory_request(trial)
    }

    fn complete_open_request(
        &self, trial: &mut Slot, binding: &FileOpenBinding, path: &str,
    ) -> Result<(), String> {
        let prepare = |status| {
            let mut reply = trial.clone();
            reply.ops.push(binding.reply(self.entry_node, status));
            self.refresh_frame(&mut reply)?;
            let frame = reply.frame.as_ref().expect("checked file open reply frame");
            if binding.pending_path(&frame.states)?.is_some() {
                return Err("ace.desktop.file-reply: open reply must clear the pending request".into());
            }
            Ok::<_, String>(reply)
        };
        if !cfg!(any(windows, target_os = "linux")) {
            *trial = prepare(file_open::UNAVAILABLE)?;
            return Ok(());
        }
        let opened = prepare(file_open::OPENED)?;
        let refused = prepare(file_open::DENIED)?;
        let access = trial.file_session.as_ref().expect("file binding owns a session");
        *trial = if file_open::open_document(access, path) { opened } else { refused };
        Ok(())
    }

    fn complete_mutation_request(
        &self, trial: &mut Slot, binding: &FileMutationBinding, action: MutationRequest<'_>,
    ) -> Result<(), String> {
        // Prepare both replies before touching the disk. A failed reply or
        // invalid view therefore cannot leave an uncommitted write behind.
        let prepare = |ok| {
            let mut reply = trial.clone();
            reply.ops.push(binding.reply(self.entry_node, ok));
            self.refresh_frame(&mut reply)?;
            let frame = reply.frame.as_ref().expect("checked mutation reply frame");
            if binding.pending_request(&frame.states)?.is_some() {
                return Err("ace.desktop.file-reply: mutation reply must clear the pending request".into());
            }
            Ok::<_, String>(reply)
        };
        let accepted = prepare(true)?;
        let refused = prepare(false)?;
        let access = trial.file_session.as_ref().expect("file binding owns a session");
        *trial = if action.execute(access) { accepted } else { refused };

        // The write has committed. If rendering a follow-up read fails, keep
        // the checked mutation reply so the next dispatch cannot repeat I/O.
        let mut refreshed = trial.clone();
        match self.resolve_directory_request(&mut refreshed) {
            Ok(()) => *trial = refreshed,
            Err(error) => log::warn!("ace.desktop.file-reply: mutation refresh failed: {error}"),
        }
        Ok(())
    }

    /// 逐次重放：所有存活槽的 op 按槽序扁平化后编译场景，返回该实例的状态行
    /// （标量字段声明序，与 AV 的实际状态值一致）。
    pub fn read_all(&self, identity: &str) -> Option<Vec<(String, AceStateValue)>> {
        let inst = self.slot(identity)?;
        if !self.slots[inst].live {
            return None;
        }
        if self.checked_views {
            return self.slots[inst].frame.as_ref().map(|frame| frame.states.clone());
        }
        self.read_snapshot(identity).map(|snapshot| snapshot.states)
    }

    /// 该实例按声明顺序排列的文本叶值，包含未显示分支的槽位。
    pub fn texts(&self, identity: &str) -> Option<Vec<String>> {
        self.read_snapshot(identity).map(|snapshot| snapshot.texts)
    }

    pub(super) fn read_snapshot(&self, identity: &str) -> Option<PackageSnapshot> {
        let inst = self.slot(identity)?;
        if !self.slots[inst].live {
            return None;
        }
        if self.slots[inst].widget.is_some() {
            return self.slots[inst].frame.as_ref().map(|frame| {
                // PLAN-131：`text (text: <expr>) {}`（属性形式）在受检帧里是
                // `Element { tag: "text", label: Some(文本) }`，不是 `Text(..)` 项——
                // 标签本身是一枚文本叶，随后仍是它的子项。此前只收 `Text(..)`，带该
                // 形式的页在这里读出空表，而帧的渲染能显示，两边不一致。
                fn collect(items: &[WidgetViewItem], output: &mut Vec<String>) {
                    for item in items {
                        match item {
                            WidgetViewItem::Text(text) => output.push(text.clone()),
                            WidgetViewItem::Element(element) => {
                                if element.tag == "text" {
                                    if let Some(label) = &element.label {
                                        output.push(label.clone());
                                    }
                                }
                                collect(&element.children, output);
                            }
                            WidgetViewItem::Timer(_) => {}
                        }
                    }
                }
                let mut texts = Vec::new();
                collect(&frame.view, &mut texts);
                PackageSnapshot { states: frame.states.clone(), texts }
            });
        }
        let ops = self.flatten_ops();
        let compiled = self.compile(self.slots.len().max(1), ops).ok()?;
        self.snapshot_for(&compiled, inst).ok()
    }

    /// 定向 unit 消息：追加 op → 重编译 → 观察（失败即具名拒，槽不被毒化：
    /// op 先入临时表，编译成功才提交）。
    pub fn dispatch(&mut self, identity: &str, msg: &str) -> Result<DispatchOutcome, String> {
        self.dispatch_event(identity, msg, None)
    }

    pub fn dispatch_with_args(
        &mut self,
        identity: &str,
        msg: &str,
        args: &[AceStateValue],
    ) -> Result<DispatchOutcome, String> {
        self.dispatch_event(identity, msg, Some(args))
    }

    pub(crate) fn dispatch_frame(
        &mut self,
        identity: &str,
        revision: u64,
        target: usize,
        input: PackageEventInput,
    ) -> Result<(String, DispatchOutcome), String> {
        let frame = self.package_frame(identity).ok_or("checked view is not mounted")?;
        if revision != frame.revision {
            return Err("ace.desktop.widget-event-stale: view revision has changed".into());
        }
        let action = frame.enabled_action(target).ok_or("unknown or disabled checked view event target")?;
        let args = input.arguments(action)?;
        let index = self.slot(identity).expect("frame has a mounted slot");
        let outcome = self.dispatch_checked(index, action.node, &action.instance, &action.message, &args, action.anchor)?;
        Ok((action.message.clone(), outcome))
    }

    pub(super) fn uses_http(&self) -> bool {
        self.live_package.as_ref().is_some_and(|live| live.uses_http())
    }

    /// Root Init runs on the checked mount. Never let an overlay with a
    /// private, uninitialized list replace that model, even when an unrelated
    /// action uses HTTP. Static HTTP models retain their existing contract.
    pub(super) fn projects_guest_state(&self, identity: &str) -> bool {
        let Some(live) = &self.live_package else { return false };
        if live.uses_http() && !live.has_root_init() {
            return true;
        }
        self.package_frame(identity).is_some_and(|frame| {
            live.exposes_root_model(&frame) && frame.states.iter().all(|(_, value)| {
                matches!(
                    value,
                    AceStateValue::Int(_)
                        | AceStateValue::Bool(_)
                        | AceStateValue::Str(_)
                        | AceStateValue::F32(_)
                        | AceStateValue::F64(_)
                )
            })
        })
    }

    pub(super) fn owns_imported_store(&self) -> bool {
        self.live_package.as_ref().is_some_and(|live| live.owns_imported_store())
    }

    pub(super) fn allows_guest_message(&self, message: &str) -> bool {
        // The checked session leases imported stores to their consumers. The
        // Rust guest's private cells cannot participate in that store lifetime.
        !self.owns_imported_store() && !self.is_host_only_message(message)
    }

    pub(super) fn root_guest_action(
        &self,
        identity: &str,
        revision: u64,
        target: usize,
    ) -> Option<(&str, &PackageAction)> {
        let frame = self.slots[self.slot(identity)?].frame.as_deref()?;
        let action = frame.enabled_action(target)?;
        let message = action.message.as_str();
        // A captured argument (such as a tab index) refers to the model that
        // produced this frame. The overlay has its own cells and cannot accept
        // the checked session's live lists or records.
        (self.projects_guest_state(identity)
            && frame.revision == revision
            && action.node == self.entry_node
            && action.instance.is_empty()
            && !action.source.captures_view
            && self.allows_guest_message(message))
        .then_some((message, action))
    }

    fn is_host_only_message(&self, message: &str) -> bool {
        self.preferences.iter().any(|binding| binding.restore == message)
            || self.file_open.as_ref().is_some_and(|binding| binding.reply_name() == message)
            || self.file_mutation.as_ref().is_some_and(|binding| binding.reply_name() == message)
            || self.file_directory.as_ref().is_some_and(|binding| binding.reply_name() == message)
    }

    /// Reproject scalars changed by a Rust handler through the checked view.
    /// The empty message applies the state without dispatching an AV handler.
    pub(super) fn project_guest_state(
        &mut self,
        identity: &str,
        patches: &[(String, ComponentFieldValue)],
    ) -> Result<Vec<(String, AceStateValue)>, String> {
        let index = self.slot(identity).ok_or("checked view is not mounted")?;
        self.update_live_frame(
            index,
            LiveEvent { instance: &[], message: "", args: &[], input: None, record: None, fixture_patches: patches },
        )
    }

    /// A report of a controlled media element or of a seek bar, for the checked
    /// event the element bound. The report's payload is the argument.
    pub(crate) fn dispatch_media(
        &mut self,
        identity: &str,
        revision: u64,
        target: usize,
        payload: Option<AceStateValue>,
    ) -> Result<(String, DispatchOutcome), String> {
        let frame = self.package_frame(identity).ok_or("checked view is not mounted")?;
        if revision != frame.revision {
            return Err("ace.desktop.widget-event-stale: view revision has changed".into());
        }
        let action = frame.enabled_action(target).ok_or("unknown or disabled checked view event target")?;
        if MediaKey::from_binding(&action.source.key).is_none() {
            return Err("ace.desktop.media: the target is not a media binding".into());
        }
        let args: Vec<AceStateValue> = payload.into_iter().collect();
        let index = self.slot(identity).expect("frame has a mounted slot");
        let outcome = self.dispatch_checked(index, action.node, &action.instance, &action.message, &args, action.anchor)?;
        Ok((action.message.clone(), outcome))
    }

    /// PLAN-1134（T-02）：派发入口统一记账；终态先按本次返回值登记，在途项由
    /// `poll_http_progress` / 卸载时结算。
    /// PLAN-1135: one host message for a mounted child instance (a single str payload).
    pub(crate) fn dispatch_child_message(&mut self, identity: &str, node: usize, position: &[usize], message: &str, args: &[AceStateValue]) -> Result<DispatchOutcome, String> {
        let inst = self.slot(identity).ok_or_else(|| format!("instance `{identity}` is not mounted"))?;
        if !self.slots[inst].live {
            return Err(format!("instance `{identity}` is released"));
        }
        let anchor = Span { start: self.event_anchor.start, end: self.event_anchor.start };
        self.dispatch_checked(inst, node, position, message, args, anchor)
    }

    fn dispatch_checked(&mut self, index: usize, node: usize, instance: &[usize], message: &str, args: &[AceStateValue], anchor: Span)
        -> Result<DispatchOutcome, String>
    {
        self.dispatch_checked_input(index, node, instance, message, args, anchor, None, None)
    }

    pub(crate) fn dispatch_fixture(
        &mut self,
        identity: &str,
        patches: &[(String, ComponentFieldValue)],
        trigger: Option<(&str, &[AceStateValue])>,
    ) -> Result<DispatchOutcome, String> {
        let index = self.slot(identity).ok_or_else(|| format!("instance `{identity}` is not mounted"))?;
        let (message, args): (&str, &[AceStateValue]) = match trigger {
            Some((msg, args)) => (msg, args),
            None => ("", &[]),
        };
        let anchor = Span { start: self.event_anchor.start, end: self.event_anchor.start };
        self.dispatch_checked_fixture(index, self.entry_node, &[], message, args, anchor, None, None, patches)
    }

    fn dispatch_checked_input(&mut self, index: usize, node: usize, instance: &[usize], message: &str, args: &[AceStateValue], anchor: Span, input: Option<(&str, &str)>, record: Option<&[ComponentFieldValue]>)
        -> Result<DispatchOutcome, String>
    {
        self.dispatch_checked_fixture(index, node, instance, message, args, anchor, input, record, &[])
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_checked_fixture(&mut self, index: usize, node: usize, instance: &[usize], message: &str, args: &[AceStateValue], anchor: Span, input: Option<(&str, &str)>, record: Option<&[ComponentFieldValue]>, fixture_patches: &[(String, ComponentFieldValue)])
        -> Result<DispatchOutcome, String>
    {
        let (identity, generation) = (self.slots[index].identity.clone(), self.slots[index].generation);
        let seq = self.next_event_seq;
        self.next_event_seq += 1;
        self.current_event_seq = Some(seq);
        self.event_meta.insert(seq, EventMeta { latched: self.http_work.contains_key(&index), dispatched_ms: self.elapsed_ms(), settled_ms: None });
        let result = self.dispatch_checked_inner(index, node, instance, message, args, anchor, input, record, fixture_patches);
        self.current_event_seq = None;
        let terminal = match &result {
            Ok(DispatchOutcome::Delivered(_)) => EventTerminal::Ok,
            Ok(DispatchOutcome::InFlight) => EventTerminal::InFlight,
            Ok(DispatchOutcome::Dropped(reason)) => EventTerminal::Dropped(reason.clone()),
            Err(error) => EventTerminal::Error(error.clone()),
        };
        self.push_event(seq, identity, generation, message, terminal);
        result
    }

    fn push_event(&mut self, seq: u64, identity: String, generation: u64, msg: &str, terminal: EventTerminal) {
        self.event_log.push_back(EventRecord { seq, identity, generation, msg: msg.to_owned(), terminal });
        while self.event_log.len() > OWNER_EVENT_LOG_CAP {
            if let Some(dropped) = self.event_log.pop_front() {
                self.event_meta.remove(&dropped.seq);
            }
        }
    }

    /// PLAN-1134（T-02）：按条件改写台账里已登记项的终态（仅尚未结算的项）。
    fn settle_terminal(&mut self, identity: &str, keep: impl Fn(&EventTerminal) -> bool, replace: impl Fn(&EventRecord) -> EventTerminal) {
        let now = self.elapsed_ms();
        for record in self.event_log.iter_mut().filter(|record| record.identity == identity && keep(&record.terminal)) {
            let next = replace(record);
            if next != record.terminal {
                record.terminal = next;
                if let Some(meta) = self.event_meta.get_mut(&record.seq) {
                    meta.settled_ms = Some(now);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_checked_inner(&mut self, index: usize, node: usize, instance: &[usize], message: &str, args: &[AceStateValue], anchor: Span, input: Option<(&str, &str)>, record: Option<&[ComponentFieldValue]>, fixture_patches: &[(String, ComponentFieldValue)])
        -> Result<DispatchOutcome, String>
    {
        if node == self.entry_node && self.preferences.iter().any(|binding| binding.restore == message) {
            return Err("ace.desktop.storage-binding: only the storage host can restore preferences".into());
        }
        if node == self.entry_node && self.file_open.as_ref().is_some_and(|binding| binding.reply_name() == message) {
            return Err("ace.desktop.file-reply: only the file binding can deliver its reply".into());
        }
        if let Some(live) = &self.live_package {
            let event = LiveEvent { instance, message, args, input, record, fixture_patches };
            if live.uses_http() {
                return self.start_http_update(index, event);
            }
            return self.update_live_frame(index, event).map(DispatchOutcome::Delivered);
        }
        let mut trial = self.slots[index].clone();
        let values: Vec<_> = args.iter().filter_map(initial_of).collect();
        trial.ops.push(ScenarioOp::ForNode {
            node,
            op: Box::new(ScenarioOp::send_args_from_values(
                0, message, &values, Span { start: anchor.start, end: anchor.start },
            )),
        });
        self.refresh_after_event(&mut trial)?;
        let states = trial.frame.as_ref().expect("successful render produced a frame").states.clone();
        if let Some(previous) = &self.slots[index].frame {
            preferences::save_changes(&self.preferences, &previous.states, &states);
        }
        self.slots[index] = trial;
        Ok(DispatchOutcome::Delivered(states))
    }

    fn update_live_frame(
        &mut self,
        index: usize,
        event: LiveEvent<'_>,
    ) -> Result<Vec<(String, AceStateValue)>, String> {
        let live = self.live_package.as_ref().ok_or("checked live view is unavailable")?;
        let slot = &mut self.slots[index];
        let mount = slot.widget.as_deref().ok_or("checked widget is not mounted")?;
        let previous = slot.frame.as_ref().ok_or("missing checked widget frame")?;
        let revision = previous.revision + 1;
        let frame = live.update(
            mount, revision, Some(event),
            LiveBindings {
                file: slot.file_session.as_deref(), directory: self.file_directory.as_ref(),
                mutation: self.file_mutation.as_ref(), open: self.file_open.as_ref(),
            }, None,
        )?;
        let states = frame.states.clone();
        preferences::save_changes(&self.preferences, &previous.states, &states);
        slot.publish_frame(frame, Instant::now());
        Ok(states)
    }

    /// PLAN-1134（T-02）：`uses_http` 包的每个事件都交给该实例的 owner：首个事件
    /// 起 owner 线程；在途期间后到的事件**入队**（超出上限 = `Overloaded`，不按消息
    /// 合并——同消息的两次点击是两个意图），由 owner 在挂起事件的段之间执行并提前建帧。
    fn start_http_update(&mut self, index: usize, event: LiveEvent<'_>) -> Result<DispatchOutcome, String> {
        let seq = self.current_event_seq.unwrap_or(0);
        if self.http_work.contains_key(&index) {
            let queue = Arc::clone(&self.http_work[&index].owner.queue);
            let owned = {
                let queue = queue.lock().unwrap_or_else(|error| error.into_inner());
                if queue.len() >= OWNER_QUEUE_CAP {
                    return Ok(DispatchOutcome::Dropped(DropReason::Overloaded));
                }
                OwnedEvent {
                    instance: event.instance.to_vec(), message: event.message.to_owned(), args: event.args.to_vec(), seq,
                    input: event.input.map(|(field, text)| (field.to_owned(), text.to_owned())),
                    record: event.record.map(<[ComponentFieldValue]>::to_vec),
                    fixture_patches: event.fixture_patches.to_vec(),
                }
            };
            queue.lock().unwrap_or_else(|error| error.into_inner()).push_back(owned);
            return Ok(DispatchOutcome::InFlight);
        }
        let owned = OwnedEvent {
            instance: event.instance.to_vec(), message: event.message.to_owned(), args: event.args.to_vec(), seq,
            input: event.input.map(|(field, text)| (field.to_owned(), text.to_owned())),
            record: event.record.map(<[ComponentFieldValue]>::to_vec),
            fixture_patches: event.fixture_patches.to_vec(),
        };
        self.spawn_owner(index, vec![owned])?;
        Ok(DispatchOutcome::InFlight)
    }

    /// 为实例起一个 owner 线程，`initial` 是它开工前的队列内容（回收时转交的残留
    /// 事件走同一入口）。
    fn spawn_owner(&mut self, index: usize, initial: Vec<OwnedEvent>) -> Result<(), String> {
        let live = Arc::clone(self.live_package.as_ref().expect("HTTP requires a live package"));
        let slot = &self.slots[index];
        let mount = slot.widget.clone().ok_or("checked widget is not mounted")?;
        let revision = slot.frame.as_ref().ok_or("missing checked widget frame")?.revision + 1;
        let file = slot.file_session.clone();
        let directory = self.file_directory.clone();
        let mutation = self.file_mutation.clone();
        let open = self.file_open.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        // `initial` 在**派发线程**上、起线程之前入队：执行顺序 = 派发顺序。若留到线程
        // 里再压，线程启动前派发的后续事件会排到它前面（复审 R1 的形态：先派的
        // `Reload` 后执行，覆盖了后派的 `Bump`，且没有并发可言、不报 `Conflict`）。
        queue.lock().unwrap_or_else(|error| error.into_inner()).extend(initial);
        let outbox = Arc::new(Mutex::new(VecDeque::new()));
        let owner_queue = Arc::clone(&queue);
        let owner_outbox = Arc::clone(&outbox);
        let parked = Arc::new(AtomicUsize::new(0));
        let owner_parked = Arc::clone(&parked);
        let owner_backend = slot.file_backend.clone();
        let first_revision = revision + 1;
        let generation = slot.generation;
        let worker = std::thread::Builder::new()
            .name("ace-package-owner".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                live.run_owner(
                    mount, owner_backend, worker_cancel, crate::ui::ace_state_bridge::checked_http_timeout(), first_revision, owner_queue, owner_outbox,
                    owner_parked, file, directory, mutation, open,
                )
            })
            .map_err(|error| format!("start checked package owner thread: {error}"))?;
        self.http_work.insert(index, PackageHttpWork { generation, cancel, owner: OwnerHandle { queue, outbox, parked, worker: Some(worker) } });
        Ok(())
    }

    pub(crate) fn http_pending(&self, identity: &str) -> bool {
        self.slot(identity).is_some_and(|index| self.http_work.contains_key(&index))
    }

    /// PLAN-1134（T-02）：取走一项 owner 结果——事件终态 + （提交时）提前发布的帧。
    /// 帧只在实例仍是同一世代时发布；终态总能进台账。
    ///
    /// 取到的是**最后一项**时（队列为空），就地等 owner 压入退出标记并回收它，再返回
    /// 这一项：结果不会因先回收而丢失，且"最后一帧已发布"与"该实例不再在途"同时成立。
    pub(crate) fn poll_http_progress(
        &mut self,
    ) -> Option<(usize, String, EventTerminal, Result<Vec<(String, AceStateValue)>, String>)> {
        loop {
            if let Some((index, generation, progress)) = self.pending_progress.pop_front() {
                return self.publish_progress(index, generation, progress);
            }
            let index = self.http_work.iter()
                .find(|(_, work)| !work.owner.outbox.lock().unwrap_or_else(|error| error.into_inner()).is_empty())
                .map(|(&index, _)| index)?;
            let progress = self.http_work[&index].owner.outbox.lock().unwrap_or_else(|error| error.into_inner()).pop_front()?;
            if matches!(progress, OwnerProgress::Exit) {
                self.reap_owner(index);
                continue;
            }
            let generation = if self.owner_settled(index) {
                self.reap_owner(index)
            } else {
                self.http_work[&index].generation
            };
            return self.publish_progress(index, generation, progress);
        }
    }

    /// owner 是否已到最后一项结果之后。只有在它**不忙**（无挂起事件、队列空、没有
    /// 正在执行的段）时才等它的退出标记——那之后它几微秒内就会退出；上限 50ms，
    /// 低于宿主消息探针的阈值，长 handler 执行期间不会在这里空等。
    fn owner_settled(&self, index: usize) -> bool {
        let work = &self.http_work[&index];
        let (outbox, queue) = (&work.owner.outbox, &work.owner.queue);
        if outbox.lock().unwrap_or_else(|error| error.into_inner()).front().is_some_and(|progress| matches!(progress, OwnerProgress::Exit)) {
            return true;
        }
        let deadline = Instant::now() + Duration::from_millis(50);
        loop {
            if work.owner.parked.load(Ordering::Relaxed) > 0
                || !queue.lock().unwrap_or_else(|error| error.into_inner()).is_empty()
            {
                // owner 还活着（忙、或有新事件）：不算 settled。
                return false;
            }
            let front_is_exit = outbox.lock().unwrap_or_else(|error| error.into_inner()).front()
                .is_some_and(|progress| matches!(progress, OwnerProgress::Exit));
            // 只有退出标记（或线程已结束）算 settled：发件箱里的其它结果不算。
            if front_is_exit || work.owner.worker.as_ref().is_none_or(|worker| worker.is_finished()) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// 回收一个 owner 线程：残留的结果转入待发布队列（退出标记除外），线程崩溃时
    /// 把它名下未结算的事件记为错误。返回该实例的世代。
    fn reap_owner(&mut self, index: usize) -> u64 {
        let mut work = self.http_work.remove(&index).expect("live owner");
        let generation = work.generation;
        let identity = self.slots[index].identity.clone();
        // 竞态补全：owner 最后一次清空队列之后、回收之前入队的事件，转交给新 owner
        // （台账序号不变，终态照常结算）——否则它们会停在一个再没人读的队列里。
        let leftover_queue: Vec<OwnedEvent> = work.owner.queue.lock().unwrap_or_else(|error| error.into_inner()).drain(..).collect();
        let leftover: Vec<OwnerProgress> = work.owner.outbox.lock().unwrap_or_else(|error| error.into_inner()).drain(..).collect();
        self.pending_progress.extend(leftover.into_iter()
            .filter(|progress| !matches!(progress, OwnerProgress::Exit))
            .map(|progress| (index, generation, progress)));
        if work.owner.worker.take().is_some_and(|worker| worker.join().is_err()) {
            let error = "checked package owner thread panicked".to_string();
            self.settle_terminal(&identity, |terminal| matches!(terminal, EventTerminal::InFlight), |_| EventTerminal::Error(error.clone()));
        }
        if !leftover_queue.is_empty() {
            if self.slots[index].live && self.spawn_owner(index, leftover_queue).is_err() {
                let error = "checked package owner could not be restarted for queued events".to_string();
                self.settle_terminal(&identity, |terminal| matches!(terminal, EventTerminal::InFlight), |_| EventTerminal::Error(error.clone()));
            }
        }
        generation
    }

    /// 发布一项 owner 结果（事件终态 + 提交时的帧）。帧只在实例仍是同一世代时发布；
    /// 终态总能进台账。
    fn publish_progress(
        &mut self,
        index: usize,
        generation: u64,
        progress: OwnerProgress,
    ) -> Option<(usize, String, EventTerminal, Result<Vec<(String, AceStateValue)>, String>)> {
        let slot = &mut self.slots[index];
        let identity = slot.identity.clone();
        let (message, seq, terminal, result) = match progress {
            OwnerProgress::Exit => unreachable!("the exit marker is handled by the caller"),
            OwnerProgress::Committed { message, seq, frame, conflicts } => {
                let terminal = if conflicts.is_empty() { EventTerminal::Ok } else { EventTerminal::Conflict(conflicts) };
                if !slot.live || slot.generation != generation {
                    let states = frame.states.clone();
                    (message, seq, EventTerminal::Closed, Ok(states))
                } else {
                    let previous_states = slot.frame.as_ref().map(|previous| previous.states.clone());
                    if let Some(previous) = &previous_states {
                        preferences::save_changes(&self.preferences, previous, &frame.states);
                    }
                    let states = frame.states.clone();
                    slot.publish_frame(frame, Instant::now());
                    (message, seq, terminal, Ok(states))
                }
            }
            OwnerProgress::Failed { message, seq, error } => {
                let terminal = if error.contains("timed out") { EventTerminal::Timeout(error.clone()) } else if error.starts_with("cancelled") { EventTerminal::Cancelled } else { EventTerminal::Error(error.clone()) };
                (message, seq, terminal, Err(error))
            }
        };
        self.settle_terminal(&identity, |current| matches!(current, EventTerminal::InFlight), |record| if record.seq == seq { terminal.clone() } else { record.terminal.clone() });
        Some((index, message, terminal, result))
    }

    /// PLAN-1134（T-02）：回收已退出的 owner 线程（未带退出标记就结束的那类，如线程
    /// 崩溃），返回因此不再在途的实例。残留结果转入待发布队列，不丢。
    pub(crate) fn reap_http_owners(&mut self) -> Vec<usize> {
        let finished: Vec<usize> = self.http_work.iter()
            .filter(|(_, work)| work.owner.worker.as_ref().is_some_and(|worker| worker.is_finished()))
            .map(|(&index, _)| index).collect();
        for &index in &finished {
            self.reap_owner(index);
        }
        finished
    }

    fn elapsed_ms(&self) -> u128 {
        self.created.elapsed().as_millis()
    }

    /// PLAN-1134（AC-01）：台账行（含实例标识、门闩状态与时间）。台账是引擎级的，
    /// 多实例的行交错排列。
    pub(crate) fn event_rows_snapshot(&self) -> Vec<LedgerRow> {
        self.event_log.iter().map(|record| {
            let meta = self.event_meta.get(&record.seq).copied().unwrap_or(EventMeta { latched: false, dispatched_ms: 0, settled_ms: None });
            LedgerRow {
                seq: record.seq,
                identity: record.identity.clone(),
                msg: record.msg.clone(),
                terminal: format!("{:?}", record.terminal),
                latched: meta.latched,
                dispatched_ms: meta.dispatched_ms,
                settled_ms: meta.settled_ms,
            }
        }).collect()
    }

    fn dispatch_event(
        &mut self,
        identity: &str,
        msg: &str,
        args: Option<&[AceStateValue]>,
    ) -> Result<DispatchOutcome, String> {
        if !self.checked_views {
            return self.dispatch_snapshot(identity, msg, args)
                .map(|snapshot| DispatchOutcome::Delivered(snapshot.states));
        }
        let inst = self
            .slot(identity)
            .ok_or_else(|| format!("instance `{identity}` is not mounted"))?;
        if !self.slots[inst].live {
            return Err(format!("instance `{identity}` is released"));
        }
        self.dispatch_checked(inst, self.entry_node, &[], msg, args.unwrap_or_default(), self.event_anchor)
    }

    pub(super) fn dispatch_snapshot(
        &mut self,
        identity: &str,
        msg: &str,
        args: Option<&[AceStateValue]>,
    ) -> Result<PackageSnapshot, String> {
        let inst = self.slot(identity).filter(|&inst| self.slots[inst].live)
            .ok_or_else(|| format!("instance `{identity}` is not mounted"))?;
        if args.into_iter().flatten()
            .any(|value| matches!(value, AceStateValue::F32(value) if !value.is_finite()))
        {
            return Err(format!("source.age.component-event: message `{msg}` carries a non-finite float"));
        }
        let op = match args {
            Some(values) => ScenarioOp::send_args_from_values(
                inst,
                msg,
                &values.iter().filter_map(initial_of).collect::<Vec<_>>(),
                self.message_spans.get(msg).copied().unwrap_or(self.event_anchor),
            ),
            None => ScenarioOp::Send {
                instance: inst,
                msg: msg.to_string(),
            },
        };
        let directed = ScenarioOp::ForNode {
            node: self.entry_node,
            op: Box::new(op),
        };
        let mut ops = self.flatten_ops();
        ops.push(directed.clone());
        let compiled = self.compile(self.slots.len().max(1), ops)?;
        let snapshot = self.snapshot_for(&compiled, inst)?;
        // 只有在整条观察链成功后才把 op 提交进槽。
        self.slots[inst].ops.push(directed);
        Ok(snapshot)
    }

    fn flatten_ops(&self) -> Vec<ScenarioOp> {
        self.slots
            .iter()
            .filter(|s| s.live)
            .flat_map(|s| s.ops.iter().cloned())
            .collect()
    }

    fn snapshot_for(
        &self,
        compiled: &ace_core::source::age_package::AgePackageCompilation,
        inst: usize,
    ) -> Result<PackageSnapshot, String> {
        let mut observed = ace_av::age_package::observe_age_package_layout_inputs(
            compiled, self.slots.len().max(1),
        )?;
        let component = observed.components.get_mut(self.entry_node)
            .ok_or_else(|| "package observation produced no entry component".to_string())?;
        let row = component.instance_scalar_states.get_mut(inst)
            .ok_or_else(|| "package observation produced no state row".to_string())?;
        let states = std::mem::take(row).into_iter()
            .map(|(name, value)| (name, AceStateValue::from(&value))).collect();
        let texts = component.instance_texts.get_mut(inst).map(std::mem::take)
            .ok_or_else(|| "package observation produced no text row".to_string())?;
        Ok(PackageSnapshot { states, texts })
    }
}

fn compile_package(
    units: &[PackageModuleInput],
    entry: &str,
    alias: LegacyWidgetAlias,
    instances: usize,
    ops: Vec<ScenarioOp>,
) -> Result<AgePackageCompilation, String> {
    let caps = [PACKAGES_CAPABILITY.to_string()];
    let scenario = ComponentScenario { instances, ops };
    compile_age_package_with_scenario(units, entry, alias, &caps, &scenario)
        .map_err(|diagnostics| package_diagnostic(&diagnostics))
}

fn package_diagnostic(diagnostics: &[ace_core::atom_text::Diagnostic]) -> String {
    diagnostics
        .first()
        .map(|diagnostic| format!("{}: {} @{:?}", diagnostic.code, diagnostic.message, diagnostic.span))
        .unwrap_or_else(|| "package scene refused".to_string())
}
