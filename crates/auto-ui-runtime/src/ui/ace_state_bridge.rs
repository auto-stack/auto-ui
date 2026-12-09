//! PLAN-980 B-STATE：ACE 状态执行桥。
//!
//! PLAN-1106 T-05 起内部改接 **AV 增量事件会话**
//! （`ace_av::component_event_sessions`）：源在 `new` 时经共享前门与唯一
//! verify **编译一次**；每个挂载实例 = 一个独立会话（独立全局 cell 状态根，
//! 共享已验代码 `Arc`）；每个被接纳事件 = 恰一次目标 handler 真实派发
//! （不再按累计历史重编/重放）；状态读取 = cell 纯观察（零派发）；卸载 =
//! 关闭会话（状态根释放）。公共 API 面（mount/unmount/dispatch/read/
//! spawn_async 与全部枚举）保持 980/981 冻结形状。
//!
//! - 实例生命周期：keyed mount / unmount / 重挂新鲜 / 晚到事件丢弃（世代纪律，
//!   与 `vm_bridge` 的 ChildInstanceRecord 世代语义同构）；
//! - props：mount 时按实例种子初始字段值（`ComponentInitials` 语义 → 会话
//!   seed 覆盖）；
//! - 异步（MIX-03 无 HTTP 版）：ticket 在 ACE scheduler（968 面）真实执行到
//!   静止，完成回写只落在**存活且同世代**的实例上（对齐 CompletionPorts 的
//!   DropLate 语义）。
//!
//! 观察口（PLAN-1106 AC-06 的执行层 oracle）：[`EngineExecutionAudit`] 在
//! 真实调用边界计量——`handler_entries` 汇总会话审计（只在真实执行器派发
//! 成功后增长）、`replay_compiles` 只在负控车道真实调用旧场景 producer 时
//! 增长。`debug_force_replay_lane` 是 **V-06 负控专用**开关：开启后 dispatch
//! 改走旧场景重放道（真实 `observe_component_scenario_states` 调用——保留
//! 为显式离线 oracle 的同一 producer），外层计数/最终数字不变而执行层证据
//! 必然背离（`events_delivered > handler_entries` 且 `replay_compiles` 增长）
//! ——生产路径恒关，不构成在线 fallback。
//!
//! 边界（具名，不冒完整 STATE 面）：多单元源（host/store 内嵌跨引用）等
//! IF-981-MODULE；旧 bytecode 路径全面退役归 PLAN-987。本桥不解释 guest
//! 逻辑——状态/事件求值全部在 ACE 共享 verify + AV 内完成。

use ace_av::age_component::{
    self, ComponentFieldValue, ComponentInitials, ComponentScenario, InitialValue,
    LegacyWidgetAlias, ScenarioOp,
};
use ace_av::component_event_sessions::{
    ComponentEventSession, ComponentEventSessionProgram, HttpFailure,
};

// 消费者（含集成测试）经本模块取面配置类型，不必直接依赖 ace-av。
pub use ace_av::age_component::{InitialValue as AceInitialValue, LegacyWidgetAlias as AceAlias};

/// UI 侧状态值（与组件面观察值同构）。
///
/// PLAN-981 F32 消费同窗（D-981-F32-CONSUMER-WINDOW）：F32 按**位相等**
/// （与 981 ComponentFieldValue::F32 同一策略：NaN payload 可判别、
/// -0.0 ≠ 0.0），故 PartialEq/Eq 手写而不是 derive（f32 无 Eq）。
#[derive(Clone, Debug)]
pub enum AceStateValue {
    Int(i32),
    Bool(bool),
    Str(String),
    F32(f32),
    /// PLAN-131 T-18：`double`/`f64` 状态字段。与 `F32` 同一按位判等规则
    ///（`-0.0 ≠ 0.0`、NaN payload 可判别），不经 f32 中转。
    F64(f64),
    /// PLAN-1190: lossless 64-bit integer scalar/record-field host values.
    I64(i64),
    U64(u64),
    /// PLAN-1167 T-02：AC 根车道的 `List` 状态（元素为标量/`str`）。
    List(Vec<AceStateValue>),
    /// PLAN-1167 T-02b：记录列表元素的宿主值型——字段按**声明序**成对
    ///（与回执 `elements.fields` 同序），标量/`str` 叶为值，嵌套记录/集合
    /// 叶仍不是值型（装载期具名拒，绝不静默丢字段）。
    Record(Vec<(String, AceStateValue)>),
}

impl PartialEq for AceStateValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::F32(a), Self::F32(b)) => a.to_bits() == b.to_bits(),
            (Self::F64(a), Self::F64(b)) => a.to_bits() == b.to_bits(),
            (Self::I64(a), Self::I64(b)) => a == b,
            (Self::U64(a), Self::U64(b)) => a == b,
            (Self::List(a), Self::List(b)) => a == b,
            (Self::Record(a), Self::Record(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for AceStateValue {}

impl From<&ComponentFieldValue> for AceStateValue {
    fn from(v: &ComponentFieldValue) -> Self {
        match v {
            ComponentFieldValue::Int(i) => AceStateValue::Int(*i),
            ComponentFieldValue::Bool(b) => AceStateValue::Bool(*b),
            ComponentFieldValue::Str(s) => AceStateValue::Str(s.clone()),
            ComponentFieldValue::F32(f) => AceStateValue::F32(*f),
            ComponentFieldValue::F64(f) => AceStateValue::F64(*f),
        }
    }
}

impl AceStateValue {
    /// 桥值 → 会话载荷值（同一值域拷贝；int 域检查在 mount 侧）。
    pub(crate) fn to_field_value(&self) -> Option<ComponentFieldValue> {
        match self {
            AceStateValue::Int(i) => Some(ComponentFieldValue::Int(*i)),
            AceStateValue::Bool(b) => Some(ComponentFieldValue::Bool(*b)),
            AceStateValue::Str(s) => Some(ComponentFieldValue::Str(s.clone())),
            AceStateValue::F32(f) => Some(ComponentFieldValue::F32(*f)),
            AceStateValue::F64(f) => Some(ComponentFieldValue::F64(*f)),
            AceStateValue::I64(_) | AceStateValue::U64(_) => None,
            // PLAN-1167: a list has no payload value form; dropping it here is
            // fail-closed (the payload ABI carries scalars and `str` only).
            AceStateValue::List(_) => None,
            // T-02b: a record element has no payload value form either.
            AceStateValue::Record(_) => None,
        }
    }
}

/// 丢弃原因（可区分 oracle：晚到 ≠ 未挂 ≠ 世代过期）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropReason {
    UnknownIdentity,
    InstanceReleased,
    StaleGeneration,
    /// PLAN-108：同实例已有 Http 派发worker在途（重入拒绝；完成后再派）。
    HttpBusy,
    /// PLAN-1134（T-02，§5 按键）：同键的在途**读**被新读取代——旧事件以
    /// `superseded` 丢弃、零发布（新读接管该键）。与 `HttpBusy` 的区别：
    /// `HttpBusy` 是键不同但实例忙，`Superseded` 是同键自我取代。
    Superseded,
    /// PLAN-1134（T-02）：本实例在途事件已达 `EVENT_INFLIGHT_CAP`（过载）。
    Overloaded,
}

/// 定向事件结果。
#[derive(Debug, PartialEq)]
pub enum DispatchOutcome {
    Delivered(Vec<(String, AceStateValue)>),
    Dropped(DropReason),
    /// PLAN-108（T-03c M2）：Http 效应派发已上 worker 线程在途；完成经
    /// [`AceStateEngine::poll_http_completions`] 回写（世代/存活核对，
    /// 迟到完成丢弃=卸载后迟到结果隔离）。本返回值不含状态。
    InFlight,
}

/// PLAN-108（T-03c M3）：在途 Http 挂起派发（park/resume——会话不离开
/// UI 线程；真实请求在 provider 的 job 线程上，完成经逐步 poll resume）。
struct HttpPending {
    identity: String,
    generation: u64,
    msg: String,
    /// PLAN-1134（T-02）：台账序号——完成时结算这一行的终态。
    seq: u64,
}

/// PLAN-108：Http 派发完成（桥逐步循环消费回写）。
#[derive(Debug)]
pub struct HttpCompletion {
    pub identity: String,
    pub generation: u64,
    pub msg: String,
    pub result: Result<Vec<(String, AceStateValue)>, String>,
    /// PLAN-1134（T-02）：本事件的终态（`Ok`/`Conflict`/`Stale`/`Error`/
    /// `Dropped`）；`result` 只承载状态面。
    pub terminal: EventTerminal,
}

/// 卸载结果（返回被释放实例的世代）。
#[derive(Debug)]
pub enum UnmountOutcome {
    Released(u64),
    NotMounted,
}

/// 异步 ticket：spawn 时钉住 (identity, mount generation)。
#[derive(Clone, Debug)]
pub struct AsyncTicket {
    identity: String,
    generation: u64,
    completion_msg: String,
    task_src: String,
}

/// 异步完成结果。
#[derive(Debug, PartialEq)]
pub enum AsyncOutcome {
    Completed(Vec<(String, AceStateValue)>),
    Dropped(DropReason),
}

/// spawn 拒绝（异步必须在实例存活时启动）。
#[derive(Debug)]
pub enum AsyncSpawnError {
    UnknownIdentity,
    InstanceReleased,
}

/// 执行层观察口（真实调用边界计量；V-02/V-06..08 的 oracle）。
///
/// **有效域（复审 F-2 冻结）**：`incremental_invariant_holds` 在**生产道
/// 全程**（含 unmount/关开）可对账——`handler_entries` 为存活会话入口数 +
/// 已卸载会话折入的 `retired_handler_entries` 累计；负控诊断注入道开启
/// 期间的 delivered 计数在旋钮关闭时重定基到真实入口数。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EngineExecutionAudit {
    /// 引擎已交付的事件数（含负控车道）。
    pub events_delivered: u64,
    /// 会话侧真实 handler 入口数（存活会话 + 已折入的卸载会话累计）。
    pub handler_entries: u64,
    /// 已卸载/被替换会话折入的真实入口数（不再出现在存活会话审计里）。
    pub retired_handler_entries: u64,
    /// 会话链接数（每 mount +1；事件/读取/切换不得增长）。
    pub links: u64,
    /// Real init entries on all mounted sessions.
    pub init_runs: u64,
    /// State roots released through the production unmount path.
    pub released_roots: u64,
    /// 程序编译次数（new 时 1；事件不得增长）。
    pub compile_count: u64,
    /// 负控车道对旧场景 producer 的真实调用次数（生产路径恒 0）。
    pub replay_compiles: u64,
    /// V-07 负控车道的真实重编次数（生产路径恒 0）。
    pub rebuild_compiles: u64,
}

impl EngineExecutionAudit {
    /// 增量不变量：每个交付事件恰一次真实 handler 入口。
    pub fn incremental_invariant_holds(&self) -> bool {
        self.events_delivered == self.handler_entries
    }
}

/// 会话的单线程纪律包装（与本文件族 `HeldLibrary` 的 unsafe Send/Sync 先例
/// 同族）：`ProgramSnapshot` 的内部可变性（全局 cell 表/init 位）与 str 值
/// 携带的非原子 arena 引用，只在**宿主静态 `RwLock` 串行化**的访问下触碰
/// （`BRIDGE` / `ASE_SESSIONS_HOST` 的写锁；窗口 tick 单线程）。跨线程从无
/// 并发引用——本包装只把该既有纪律声明给类型系统，不引入新的跨线程使用。
struct SyncSession(ComponentEventSession);
unsafe impl Send for SyncSession {}
unsafe impl Sync for SyncSession {}

struct AceStateSlot {
    identity: String,
    live: bool,
    /// mount 世代（每次 mount 取新值；重挂后旧 ticket 不再匹配）。
    generation: u64,
    /// 本实例的增量会话（独立状态根；live 期间常驻）。
    session: Option<SyncSession>,
    /// 最近一次观察到的状态（字段声明序；读取零派发）。
    states: Vec<(String, AceStateValue)>,
}

/// PLAN-1134（T-02）：一个被接纳事件的终态。每个派发调用取一个序号，终态
/// 恰好一次（投递成功 / 在途 / 具名错误 / 丢弃原因）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventTerminal {
    /// handler 真实派发并提交。
    Ok,
    /// Http 效应挂起在途（完成经 `poll_http_completions` 结算）。
    InFlight,
    /// PLAN-1134（T-02）：续跑时同字段被并发写——冲突字段零提交（并发者胜出）。
    Conflict(Vec<String>),
    /// PLAN-1134（T-02）：续跑时读依赖被并发改写——输入意图过期，零提交。
    Stale(Vec<String>),
    /// PLAN-1134（T-02）：本实例在途事件已达上限，事件未被接纳。
    Overloaded,
    /// PLAN-1134（T-02）：请求等待超时（`http_wall`/provider 超时）——与一般
    /// 执行错误分开，调用方按可重试的传输终态处理。
    Timeout(String),
    /// PLAN-1134（T-02）：事件在途时被取消（宿主撤销或调用方放弃等待）；
    /// 服务端实际终态仍保留在事件台账。
    Cancelled,
    /// PLAN-1134（T-02）：实例卸载使该实例全部在途事件以此结束（§5 回收）。
    Closed,
    /// 派发在会话面被具名拒绝（未声明消息/载荷错/执行失败）。
    Error(String),
    /// 未接纳（未知身份/已释放/世代过期/同消息在途/过载）。
    Dropped(DropReason),
}

/// PLAN-1134（T-02）：宿主把一次传输失败分到 `timeout` 还是普通 `error`。
fn is_timeout_failure(reason: &str) -> bool {
    let lower = reason.to_ascii_lowercase();
    lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("exceeded wall budget")
}

/// PLAN-1134（T-02）：每实例在途 Http 事件上限（有界队列；超出即 `overloaded`）。
pub const EVENT_INFLIGHT_CAP: usize = 8;

/// PLAN-1134（T-02）：一个已让出的事件（每拍继续一小段）。
#[derive(Clone, Debug)]
struct SlicePending {
    identity: String,
    generation: u64,
    seq: u64,
}

/// PLAN-1134（T-02）：事件台账的一行（序号 + 归属 + 终态）。
#[derive(Clone, Debug)]
pub struct EventRecord {
    pub seq: u64,
    pub identity: String,
    pub generation: u64,
    pub msg: String,
    pub terminal: EventTerminal,
}

/// PLAN-1134（T-02）：单个引擎的事件台账上限（有界，不累积业务历史）。
const EVENT_LOG_CAP: usize = 256;

/// 单个组件源的状态执行引擎（每 engine = 一个组件定义；双 App = 双 engine））
///
/// PLAN-1106：内部持有**一次编译**的增量事件程序；每挂载实例一个会话。
pub struct AceStateEngine {
    src: String,
    module_path: String,
    alias: LegacyWidgetAlias,
    program: ComponentEventSessionProgram,
    slots: Vec<AceStateSlot>,
    /// PLAN-110：控件宿主通道（编辑器/媒体等宿主效应），随 attach 下发给每个会话。
    widget_host_provider: Option<
        std::sync::Arc<std::sync::Mutex<dyn ace_av::component_event_sessions::WidgetHostProvider>>,
    >,
    /// PLAN-1134（T-02）：事件台账（序号 → 终态；有界）。
    event_log: std::collections::VecDeque<EventRecord>,
    /// PLAN-1134（T-02）：下一个事件序号（单调，含被拒绝者）。
    next_event_seq: u64,
    /// V-06 负控：强制在线走旧场景重放道（生产路径恒关）。
    force_replay: bool,
    /// V-06 负控基线：开启时的当前状态（场景 initials）——重放道外层数字
    /// 与增量道保持一致的前提。
    replay_baseline: Vec<(String, Vec<(String, InitialValue)>)>,
    /// V-07 负控：每事件重编重建 + seed 补数道（生产路径恒关）。
    force_rebuild: bool,
    /// V-08 负控：读取/文本刷新意外触发业务 handler 派发（生产路径恒关）。
    force_getter_dispatch: bool,
    /// 负控车道的累计历史（identity → ops；只在 force_replay 开启时累积）。
    replay_history: Vec<(String, Vec<(String, Option<Vec<AceStateValue>>)>)>,
    /// 观察口计数。
    audit: EngineExecutionAudit,
    /// PLAN-108（T-03c M2）：宿主 HTTP provider（UI 桥注入；None=HttpCall
    /// 具名 fail-closed）。`SyncSession` 已 Send/Sync，派发可上 worker。
    http_provider: Option<
        std::sync::Arc<std::sync::Mutex<dyn ace_av::component_event_sessions::HttpProvider>>,
    >,
    /// PLAN-108：本程序含 Http 效应（派发整体路由 worker 线程）。
    program_has_http: bool,
    /// PLAN-108：本程序含 `.Tick` handler + `interval` model 字段——组件面
    /// Tick 合成（032 探针挂起期可交互见证面；间隔=interval 语义默认 250ms，
    /// 与 VM 轨合成一致）。
    tick_interval_ms: Option<u32>,
    /// PLAN-108：在途 Http 派发（每 identity 至多一个）。
    http_pending: Vec<HttpPending>,
    /// PLAN-1134（T-02）：已让出、等待下一拍继续的长计算事件。
    slice_pending: Vec<SlicePending>,
    /// PLAN-1134（T-02）：每执行段步数预算（None = 不限）。
    slice_steps: Option<u64>,
}

/// 组件面单场景实例上限（256^i 打包编码的可区分域；面级常量）。
const MAX_INSTANCES: usize = 4;

impl AceStateEngine {
    /// 一次真实编译（共享前门 + 唯一 verify + lower/admit/link 前探）校验
    /// 源形状，错误带具名诊断码。
    pub fn new(src: &str, module_path: &str, alias: LegacyWidgetAlias) -> Result<Self, String> {
        let program = ComponentEventSessionProgram::compile(src, module_path, alias)?;
        Ok(Self::from_compiled(src, module_path, alias, program))
    }

    /// PLAN-024：从已通过 `wire::admit_bytes` + `FunctionCode::admit_unit` 校验的
    /// 纯 ABC [`ComponentEventSessionProgram`] 直接构建状态执行引擎（零源码编译，
    /// `audit.compile_count == 0`）。
    pub fn from_program(program: ComponentEventSessionProgram) -> Self {
        let module_path = program.module_path().to_string();
        Self::from_compiled("", &module_path, LegacyWidgetAlias::Reject, program)
    }

    fn from_compiled(
        src: &str,
        module_path: &str,
        alias: LegacyWidgetAlias,
        program: ComponentEventSessionProgram,
    ) -> Self {
        let compile_count = program.compile_count;
        let program_has_http = program.has_http_effects();
        let tick_interval_ms = {
            let has_tick = program.handlers().iter().any(|h| h.msg == "Tick");
            let has_interval = program.fields().iter().any(|(n, _)| n == "interval");
            if has_tick && has_interval {
                Some(250u32)
            } else {
                None
            }
        };
        Self {
            src: src.to_string(),
            module_path: module_path.to_string(),
            alias,
            program,
            program_has_http,
            tick_interval_ms,
            http_provider: None,
            http_pending: Vec::new(),
            slice_pending: Vec::new(),
            slice_steps: None,
            slots: Vec::new(),
            widget_host_provider: None,
            event_log: std::collections::VecDeque::new(),
            next_event_seq: 0,
            force_replay: false,
            replay_baseline: Vec::new(),
            force_rebuild: false,
            force_getter_dispatch: false,
            replay_history: Vec::new(),
            audit: EngineExecutionAudit {
                compile_count,
                ..Default::default()
            },
        }
    }

    pub(crate) fn accepts_clock_tick(&self) -> bool {
        self.program.handlers().iter().any(|handler| {
            handler.msg == "Tick"
                && matches!(handler.payload.as_slice(), [spelling] if matches!(spelling.as_str(), "int" | "i32"))
        })
    }

    fn live_count(&self) -> usize {
        self.slots.iter().filter(|s| s.live).count()
    }

    fn slot(&self, identity: &str) -> Option<&AceStateSlot> {
        self.slots.iter().find(|s| s.identity == identity)
    }

    fn slot_mut(&mut self, identity: &str) -> Option<&mut AceStateSlot> {
        self.slots.iter_mut().find(|s| s.identity == identity)
    }

    /// 挂载一个 keyed 实例（props = 初始字段值）。重挂已释放身份 = 全新实例
    /// （新世代、新会话）；已挂载身份重复挂载是契约错误。初值非法时回滚
    /// 挂载（引擎不被坏输入毒化——会话不开启）。
    pub fn mount(
        &mut self,
        identity: &str,
        initials: Vec<(String, InitialValue)>,
    ) -> Result<u64, String> {
        if let Some(slot) = self.slot(identity) {
            if slot.live {
                return Err(format!("instance `{identity}` is already mounted"));
            }
        }
        if self.live_count() >= MAX_INSTANCES {
            return Err(format!(
                "the component face holds at most {MAX_INSTANCES} live instances per engine"
            ));
        }
        // 初值 → 会话种子（int 域/类型由会话先验核对）。
        let mut seeds = Vec::with_capacity(initials.len());
        for (name, v) in &initials {
            let fv = match v {
                InitialValue::Int(i) => {
                    let Ok(small) = i32::try_from(*i) else {
                        return Err(format!(
                            "initial for `{name}` ({i}) is outside the i32 state domain"
                        ));
                    };
                    ComponentFieldValue::Int(small)
                }
                InitialValue::Bool(b) => ComponentFieldValue::Bool(*b),
                InitialValue::Str(s) => ComponentFieldValue::Str(s.clone()),
                InitialValue::Float(f) => ComponentFieldValue::F32(*f),
                InitialValue::Double(f) => ComponentFieldValue::F64(*f),
            };
            seeds.push((name.clone(), fv));
        }
        // 开会话（link + init + 可选 seed）：失败即不挂载（干净回滚）。
        let mut session = self.program.open_session(&seeds)?;
        // PLAN-108：Http provider 随会话（worker 派发时随会话上 worker 线程）。
        if let Some(provider) = self.http_provider.clone() {
            session.set_http_provider(provider);
        }
        session.set_slice_steps(self.slice_steps);
        let generation = session.generation();
        self.audit.init_runs += session.audit().init_runs;
        let states = session
            .last_committed_states()
            .iter()
            .map(|(n, v)| (n.clone(), AceStateValue::from(v)))
            .collect();
        let session = SyncSession(session);
        match self.slot_mut(identity) {
            Some(slot) => {
                slot.live = true;
                slot.generation = generation;
                slot.session = Some(session);
                slot.states = states;
            }
            None => self.slots.push(AceStateSlot {
                identity: identity.to_string(),
                live: true,
                generation,
                session: Some(session),
                states,
            }),
        }
        self.audit.links += 1;
        // 负控车道历史同步清零（重挂 = 全新实例）。
        if let Some((_, ops)) = self
            .replay_history
            .iter_mut()
            .find(|(id, _)| id == identity)
        {
            ops.clear();
        }
        Ok(generation)
    }

    /// 卸载实例：关闭会话（释放状态根）；晚到事件/旧世代完成不再可见。
    ///
    /// PLAN-1134（T-02，§5 回收）：卸载使该实例**全部在途事件以 `closed`
    /// 结束**（在途 Http 与已让出的长计算都在内），晚回包随后零发布。
    pub fn unmount(&mut self, identity: &str) -> UnmountOutcome {
        let mut retired = 0u64;
        let mut released = false;
        let outcome = match self.slot_mut(identity) {
            Some(slot) if slot.live => {
                if let Some(mut session) = slot.session.take() {
                    retired += session.0.audit().handler_entries;
                    session.0.close();
                    released = session.0.audit().released;
                }
                slot.live = false;
                slot.states.clear();
                UnmountOutcome::Released(slot.generation)
            }
            _ => UnmountOutcome::NotMounted,
        };
        if matches!(outcome, UnmountOutcome::Released(_)) {
            // 在途事件以 `closed` 结算（不是通用 drop：§5 的终态名）。
            let closed: Vec<u64> = self
                .http_pending
                .iter()
                .filter(|p| p.identity == identity)
                .map(|p| p.seq)
                .chain(
                    self.slice_pending
                        .iter()
                        .filter(|p| p.identity == identity)
                        .map(|p| p.seq),
                )
                .collect();
            for seq in closed {
                self.settle_event(seq, EventTerminal::Closed);
            }
            self.http_pending.retain(|p| p.identity != identity);
            self.slice_pending.retain(|p| p.identity != identity);
        }
        // 卸载把该会话的真实入口数折入累计账（增量不变量在关开全程可对账）。
        self.audit.retired_handler_entries += retired;
        self.audit.released_roots += u64::from(released);
        outcome
    }

    /// PLAN-1134（T-02，§5 终态）：取消某实例的在途事件（调用方放弃等待）。
    /// 该事件以 `cancelled` 结束、零发布；服务端实际终态不回滚（外部副作用
    /// 不重试）。返回被取消的事件序号（无在途则空）。
    pub fn cancel_events(&mut self, identity: &str) -> Vec<u64> {
        let cancelled: Vec<u64> = self
            .http_pending
            .iter()
            .filter(|p| p.identity == identity)
            .map(|p| p.seq)
            .chain(
                self.slice_pending
                    .iter()
                    .filter(|p| p.identity == identity)
                    .map(|p| p.seq),
            )
            .collect();
        for seq in &cancelled {
            self.settle_event(*seq, EventTerminal::Cancelled);
        }
        self.http_pending.retain(|p| p.identity != identity);
        self.slice_pending.retain(|p| p.identity != identity);
        cancelled
    }

    /// 定向事件：一次被接纳事件 = 恰一次目标 handler 真实派发（全部求值在
    /// ACE 内；桥只路由消息）。已释放/未知身份 → 丢弃（不复活、不重定向、
    /// 不诊断）。未声明消息/载荷错在会话面先验具名拒（零效果）。
    ///
    /// PLAN-1134（T-02）：每次调用取一个台账序号，终态记入 `event_log`。
    pub fn dispatch(&mut self, identity: &str, msg: &str) -> Result<DispatchOutcome, String> {
        self.dispatch_impl(identity, msg.to_string(), None)
    }

    /// PLAN-981 B-W1（IF-981-EVENT-PAYLOAD-B）：带载荷的定向事件——typed 值
    /// 按声明绑定到会话入口实参（唯一 verify 过的签名；错 type/arity 在效果
    /// 前拒）。已释放/未知身份照旧丢弃（世代/所有权纪律不变）。
    pub fn dispatch_with_args(
        &mut self,
        identity: &str,
        msg: &str,
        args: &[AceStateValue],
    ) -> Result<DispatchOutcome, String> {
        self.dispatch_impl(identity, msg.to_string(), Some(args.to_vec()))
    }

    /// PLAN-1134（T-02）：本引擎的事件台账（序号递增；上限 256，溢出丢最旧）。
    pub fn event_log(&self) -> &std::collections::VecDeque<EventRecord> {
        &self.event_log
    }

    /// PLAN-1134（T-02）：按序号查台账一行（终态查询口）。
    pub fn event_record(&self, seq: u64) -> Option<&EventRecord> {
        self.event_log.iter().rev().find(|record| record.seq == seq)
    }

    fn settle_event(&mut self, seq: u64, terminal: EventTerminal) {
        if let Some(record) = self.event_log.iter_mut().find(|record| record.seq == seq) {
            record.terminal = terminal;
        }
    }

    /// PLAN-108（T-03c M2）：注入宿主 HTTP provider（UI 桥开窗时调用）；
    /// 已挂载的存活会话即时补注（worker 派发随会话携带）。
    /// PLAN-108：当前存活实例的 identity 清单（Tick 合成的派发目标）。
    pub fn live_identities(&self) -> Vec<String> {
        self.slots
            .iter()
            .filter(|s| s.live)
            .map(|s| s.identity.clone())
            .collect()
    }

    /// PLAN-108：本程序的 Tick 合成间隔（None=无 .Tick/interval）。
    pub fn tick_interval_ms(&self) -> Option<u32> {
        self.tick_interval_ms
    }

    /// PLAN-110：把控件宿主通道转给每个 live 会话（编辑器/媒体等宿主效应）。
    pub fn set_widget_host_provider(
        &mut self,
        provider: std::sync::Arc<
            std::sync::Mutex<dyn ace_av::component_event_sessions::WidgetHostProvider>,
        >,
    ) {
        self.widget_host_provider = Some(provider.clone());
        for slot in self.slots.iter_mut() {
            if slot.live {
                if let Some(session) = slot.session.as_mut() {
                    session.0.set_widget_host_provider(provider.clone());
                }
            }
        }
    }

    pub fn set_http_provider(
        &mut self,
        provider: std::sync::Arc<
            std::sync::Mutex<dyn ace_av::component_event_sessions::HttpProvider>,
        >,
    ) {
        self.http_provider = Some(provider.clone());
        for slot in self.slots.iter_mut() {
            if slot.live {
                if let Some(session) = slot.session.as_mut() {
                    session.0.set_http_provider(provider.clone());
                }
            }
        }
    }

    /// PLAN-1134（T-02）：继续已让出的长计算（每拍一段）。返回本拍结算完的
    /// 完成项；仍是让出态的留在队列等下一拍——**UI 每拍只花一个预算段**。
    pub fn pump_slice_completions(&mut self) -> Vec<HttpCompletion> {
        let pending = std::mem::take(&mut self.slice_pending);
        let mut out = Vec::new();
        let mut still = Vec::new();
        for p in pending {
            let accepted = matches!(
                self.slot(&p.identity),
                Some(slot) if slot.live && slot.generation == p.generation
            );
            if !accepted {
                self.settle_event(p.seq, EventTerminal::Dropped(DropReason::InstanceReleased));
                out.push(HttpCompletion {
                    identity: p.identity,
                    generation: p.generation,
                    msg: String::new(),
                    terminal: EventTerminal::Dropped(DropReason::InstanceReleased),
                    result: Err(
                        "dropped: instance released before the sliced run completed".to_string()
                    ),
                });
                continue;
            }
            let resumed = {
                let slot = self.slot_mut(&p.identity).expect("checked above");
                let session = slot.session.as_mut().expect("live slot holds a session");
                session.0.resume_slice()
            };
            match resumed {
                None => still.push(p),
                Some(Ok(states)) => {
                    let states: Vec<(String, AceStateValue)> = states
                        .iter()
                        .map(|(n, v)| (n.clone(), AceStateValue::from(v)))
                        .collect();
                    let slot = self.slot_mut(&p.identity).unwrap();
                    slot.states = states.clone();
                    self.audit.events_delivered += 1;
                    self.settle_event(p.seq, EventTerminal::Ok);
                    out.push(HttpCompletion {
                        identity: p.identity,
                        generation: p.generation,
                        msg: String::new(),
                        terminal: EventTerminal::Ok,
                        result: Ok(states),
                    });
                }
                Some(Err(reason)) => {
                    let terminal = if is_timeout_failure(&reason) {
                        EventTerminal::Timeout(reason.clone())
                    } else {
                        EventTerminal::Error(reason.clone())
                    };
                    self.settle_event(p.seq, terminal.clone());
                    out.push(HttpCompletion {
                        identity: p.identity,
                        generation: p.generation,
                        msg: String::new(),
                        terminal,
                        result: Err(reason),
                    });
                }
            }
        }
        self.slice_pending = still;
        out
    }

    /// PLAN-1134（T-02，§5 按键）：该消息是否为**写**（源级赋值过模型字段）。
    /// 写按键串行（先到者执行，后到者 `HttpBusy`）；读才允许同键取代。
    fn handler_writes_model(&self, identity: &str, msg: &str) -> bool {
        let Some(slot) = self.slot(identity) else {
            return true;
        };
        let Some(session) = slot.session.as_ref() else {
            return true;
        };
        session.0.handler_assigns(msg)
    }

    /// PLAN-1134（T-02）：设置每执行段步数预算（`None` = 一次跑完，旧语义）。
    pub fn set_slice_steps(&mut self, steps: Option<u64>) {
        self.slice_steps = steps;
        for slot in self.slots.iter_mut() {
            if slot.live {
                if let Some(session) = slot.session.as_mut() {
                    session.0.set_slice_steps(steps);
                }
            }
        }
    }

    /// PLAN-1134（T-02）：是否还有已让出待继续的长计算。
    pub fn has_pending_slices(&self) -> bool {
        !self.slice_pending.is_empty()
    }

    /// PLAN-108（T-03c M3）：收取在途 Http 挂起派发——provider job 完成时
    /// resume 同一会话并落账；仍在途保持挂起；实例已释放/重挂则丢弃（迟到
    /// 结果隔离）。每步可调（poll 非阻塞）。
    pub fn poll_http_completions(&mut self) -> Vec<HttpCompletion> {
        let pending = std::mem::take(&mut self.http_pending);
        let mut out = Vec::new();
        let mut still = Vec::new();
        for p in pending {
            let accepted = matches!(
                self.slot(&p.identity),
                Some(slot) if slot.live && slot.generation == p.generation
            );
            if !accepted {
                // PLAN-1134（T-02）：晚到结果隔离 = 该事件终态 Dropped。
                self.settle_event(p.seq, EventTerminal::Dropped(DropReason::InstanceReleased));
                out.push(HttpCompletion {
                    identity: p.identity,
                    generation: p.generation,
                    msg: p.msg,
                    result: Err(
                        "dropped: instance released or remounted before http completion (late result isolated)"
                            .to_string(),
                    ),
                    terminal: EventTerminal::Dropped(DropReason::InstanceReleased),
                });
                continue;
            }
            let (resumed, conflict, stale) = {
                let slot = self.slot_mut(&p.identity).expect("checked above");
                let session = slot.session.as_mut().expect("live slot holds a session");
                let resumed = session.0.resume_http();
                let conflict = session.0.take_conflict();
                let stale = session.0.take_stale();
                (resumed, conflict, stale)
            };
            match resumed {
                None => still.push(p),
                Some(Ok(states)) => {
                    let states: Vec<(String, AceStateValue)> = states
                        .iter()
                        .map(|(n, v)| (n.clone(), AceStateValue::from(v)))
                        .collect();
                    let slot = self.slot_mut(&p.identity).unwrap();
                    slot.states = states.clone();
                    self.audit.events_delivered += 1;
                    let terminal = if let Some(stale) = stale {
                        EventTerminal::Stale(stale)
                    } else {
                        conflict
                            .map(EventTerminal::Conflict)
                            .unwrap_or(EventTerminal::Ok)
                    };
                    self.settle_event(p.seq, terminal.clone());
                    // PLAN-1134（T-02，§5）：`stale` 的**可合并读**由框架按最新
                    // 意图重发一次——同键、同实例、当前世代；旧结果零发布。
                    // 重发本身是一次新事件（新序号、新台账行），失败只记该行。
                    if matches!(terminal, EventTerminal::Stale(_)) {
                        let identity = p.identity.clone();
                        let msg = p.msg.clone();
                        let _ = self.dispatch_impl(&identity, msg, None);
                    }
                    out.push(HttpCompletion {
                        identity: p.identity,
                        generation: p.generation,
                        msg: p.msg,
                        result: Ok(states),
                        terminal,
                    });
                }
                Some(Err(reason)) => {
                    let terminal = if is_timeout_failure(&reason) {
                        EventTerminal::Timeout(reason.clone())
                    } else {
                        EventTerminal::Error(reason.clone())
                    };
                    self.settle_event(p.seq, terminal.clone());
                    out.push(HttpCompletion {
                        identity: p.identity,
                        generation: p.generation,
                        msg: p.msg,
                        terminal,
                        result: Err(reason),
                    });
                }
            }
        }
        self.http_pending = still;
        out
    }

    fn dispatch_impl(
        &mut self,
        identity: &str,
        msg: String,
        args: Option<Vec<AceStateValue>>,
    ) -> Result<DispatchOutcome, String> {
        // PLAN-1134（T-02）：先取序号与世代，再进原有派发核；终态一次落账。
        let generation = self.slot(identity).map(|slot| slot.generation).unwrap_or(0);
        let seq = self.next_event_seq;
        self.next_event_seq += 1;
        let outcome = self.dispatch_core(identity, msg.clone(), args, seq);
        let terminal = match &outcome {
            Ok(DispatchOutcome::Delivered(_)) => EventTerminal::Ok,
            Ok(DispatchOutcome::InFlight) => EventTerminal::InFlight,
            Ok(DispatchOutcome::Dropped(DropReason::Overloaded)) => EventTerminal::Overloaded,
            Ok(DispatchOutcome::Dropped(reason)) => EventTerminal::Dropped(reason.clone()),
            Err(error) => EventTerminal::Error(error.clone()),
        };
        self.event_log.push_back(EventRecord {
            seq,
            identity: identity.to_string(),
            generation,
            msg,
            terminal,
        });
        while self.event_log.len() > EVENT_LOG_CAP {
            self.event_log.pop_front();
        }
        outcome
    }

    fn dispatch_core(
        &mut self,
        identity: &str,
        msg: String,
        args: Option<Vec<AceStateValue>>,
        seq: u64,
    ) -> Result<DispatchOutcome, String> {
        {
            let Some(slot) = self.slot(identity) else {
                return Ok(DispatchOutcome::Dropped(DropReason::UnknownIdentity));
            };
            if !slot.live {
                return Ok(DispatchOutcome::Dropped(DropReason::InstanceReleased));
            }
        }
        // V-06 负控车道：强制走旧场景重放（真实 producer 调用；外层结果
        // 形状一致，执行层证据背离由观察口暴露）。
        if self.force_replay {
            return self.replay_dispatch(identity.to_string(), msg, args);
        }
        // V-07 负控车道：每事件重编重建 + seed 补数（数字一致、真实编译/链接
        // 增长——prepare/init 证据必红）。
        if self.force_rebuild {
            return self.rebuild_dispatch(identity, msg, args);
        }
        let payload: Vec<ComponentFieldValue> = match &args {
            None => Vec::new(),
            Some(values) => values.iter().filter_map(|v| v.to_field_value()).collect(),
        };
        // PLAN-108（T-03c M3）：含 Http 效应的程序——派发经 job 式 provider
        // park/resume：会话不离开 UI 线程，挂起期间其它派发照常（提交在
        // handler 体尾）；真实请求在 provider job 线程。同 msg 重入=pending
        // 门忽略（对齐 VM 轨 T-04）。
        if self.program_has_http && self.http_provider.is_some() {
            // PLAN-1134（T-02，§5 按键）：**读按请求键合并**——同键在途时新读
            // 取代旧者，旧者以 `superseded` 结束且零发布。读 = 不写字段的
            // handler（写集为空）；写按键串行仍走 `HttpBusy` 拒绝（不叠写）。
            let same_key: Vec<usize> = self
                .http_pending
                .iter()
                .enumerate()
                .filter(|(_, p)| p.identity == identity && p.msg == msg)
                .map(|(i, _)| i)
                .collect();
            if !same_key.is_empty() {
                if self.handler_writes_model(identity, &msg) {
                    return Ok(DispatchOutcome::Dropped(DropReason::HttpBusy));
                }
                let mut superseded = Vec::new();
                for index in same_key.into_iter().rev() {
                    superseded.push(self.http_pending.remove(index).seq);
                }
                for seq in superseded {
                    self.settle_event(seq, EventTerminal::Dropped(DropReason::Superseded));
                }
            }
            // PLAN-1134（T-02）：有界在途队列——每实例上限固定，满了即
            // `overloaded`（入队立即返回，不阻塞 UI）。
            if self
                .http_pending
                .iter()
                .filter(|p| p.identity == identity)
                .count()
                >= EVENT_INFLIGHT_CAP
            {
                return Ok(DispatchOutcome::Dropped(DropReason::Overloaded));
            }
            let slot = self.slot_mut(identity).expect("live checked above");
            let result = {
                let session = slot.session.as_mut().expect("live slot holds a session");
                session
                    .0
                    .dispatch_state(&msg, &payload)
                    .map(|(_, state)| state)
            };
            match result {
                Ok(ace_av::component_event_sessions::DispatchState::SuspendedHttp) => {
                    let generation = slot.generation;
                    self.http_pending.push(HttpPending {
                        identity: identity.to_string(),
                        generation,
                        msg,
                        seq,
                    });
                    return Ok(DispatchOutcome::InFlight);
                }
                Ok(ace_av::component_event_sessions::DispatchState::Sliced) => {
                    // PLAN-1134（T-02）：长计算用完本拍预算——本拍不阻塞，
                    // 下一拍经 `resume_slice` 继续（让出点零提交）。
                    let generation = slot.generation;
                    self.slice_pending.push(SlicePending {
                        identity: identity.to_string(),
                        generation,
                        seq,
                    });
                    return Ok(DispatchOutcome::InFlight);
                }
                Ok(ace_av::component_event_sessions::DispatchState::Settled) => {
                    let states: Vec<(String, AceStateValue)> = {
                        let session = slot.session.as_mut().expect("live slot holds a session");
                        session
                            .0
                            .last_committed_states()
                            .iter()
                            .map(|(n, v)| (n.clone(), AceStateValue::from(v)))
                            .collect()
                    };
                    slot.states = states.clone();
                    self.audit.events_delivered += 1;
                    return Ok(DispatchOutcome::Delivered(states));
                }
                Err(e) => return Err(e),
            }
        }
        if self.slice_steps.is_some() {
            // PLAN-1134（T-02）：无 Http 的长计算也走状态派发，好让步数预算
            // 段的让出可见（让出点零提交，桥记 `InFlight` 并在下一拍继续）。
            let (result, generation) = {
                let slot = self.slot_mut(identity).expect("live checked above");
                let generation = slot.generation;
                let session = slot.session.as_mut().expect("live slot holds a session");
                (
                    session
                        .0
                        .dispatch_state(&msg, &payload)
                        .map(|(_, state)| state),
                    generation,
                )
            };
            return match result {
                Ok(ace_av::component_event_sessions::DispatchState::Sliced) => {
                    self.slice_pending.push(SlicePending {
                        identity: identity.to_string(),
                        generation,
                        seq,
                    });
                    Ok(DispatchOutcome::InFlight)
                }
                Ok(ace_av::component_event_sessions::DispatchState::Settled) => {
                    let states: Vec<(String, AceStateValue)> = {
                        let slot = self.slot_mut(identity).unwrap();
                        let session = slot.session.as_mut().expect("live slot holds a session");
                        session
                            .0
                            .last_committed_states()
                            .iter()
                            .map(|(n, v)| (n.clone(), AceStateValue::from(v)))
                            .collect()
                    };
                    self.audit.events_delivered += 1;
                    self.slot_mut(identity).unwrap().states = states.clone();
                    Ok(DispatchOutcome::Delivered(states))
                }
                // Http 挂起在无 provider 的派发里不可能出现；具名拒绝。
                Ok(ace_av::component_event_sessions::DispatchState::SuspendedHttp) => {
                    Err("http.client: the handler suspended without a provider lane".to_string())
                }
                Err(e) => Err(e),
            };
        }
        let result = {
            let slot = self.slot_mut(identity).expect("live checked above");
            let session = slot.session.as_mut().expect("live slot holds a session");
            session.0.dispatch(&msg, &payload).map(|_| {
                session
                    .0
                    .last_committed_states()
                    .iter()
                    .map(|(n, v)| (n.clone(), AceStateValue::from(v)))
                    .collect::<Vec<(String, AceStateValue)>>()
            })
        };
        match result {
            Ok(states) => {
                self.audit.events_delivered += 1;
                self.slot_mut(identity).unwrap().states = states.clone();
                Ok(DispatchOutcome::Delivered(states))
            }
            Err(e) => Err(e),
        }
    }

    /// V-06 负控：旧场景重放道（`observe_component_scenario_states` 真实调用
    /// ——与离线 oracle 同一 producer）。保持外层结果形状（Delivered(states)）
    /// 与最终数字一致；观察口计 `replay_compiles`（每 dispatch 一次真实编译）
    /// 且**不**增 handler_entries——增量不变量在此必红。
    fn replay_dispatch(
        &mut self,
        identity: String,
        msg: String,
        args: Option<Vec<AceStateValue>>,
    ) -> Result<DispatchOutcome, String> {
        let live: Vec<String> = self
            .slots
            .iter()
            .filter(|s| s.live)
            .map(|s| s.identity.clone())
            .collect();
        if let Some(entry) = self
            .replay_history
            .iter_mut()
            .find(|(id, _)| *id == identity)
        {
            entry.1.push((msg, args));
        } else {
            self.replay_history
                .push((identity.clone(), vec![(msg, args)]));
        }
        let anchor = ace_core::atom_text::Span {
            start: 0,
            end: self.src.len(),
        };
        let mut ops = Vec::new();
        for (new_idx, id) in live.iter().enumerate() {
            let Some((_, history)) = self.replay_history.iter().find(|(hid, _)| hid == id) else {
                continue;
            };
            for (m, a) in history {
                ops.push(match a {
                    None => ScenarioOp::Send {
                        instance: new_idx,
                        msg: m.clone(),
                    },
                    Some(values) => ScenarioOp::send_args_from_values(
                        new_idx,
                        m.clone(),
                        &values.iter().filter_map(initial_of).collect::<Vec<_>>(),
                        anchor,
                    ),
                });
            }
        }
        let scenario = ComponentScenario {
            instances: live.len(),
            ops,
        };
        let initials = ComponentInitials {
            per_instance: live
                .iter()
                .map(|id| {
                    self.replay_baseline
                        .iter()
                        .find(|(bid, _)| bid == id)
                        .map(|(_, vals)| vals.clone())
                        .unwrap_or_default()
                })
                .collect(),
        };
        // 真实旧 producer 调用（每事件一次整源重编 + 全历史重放）。
        self.audit.replay_compiles += 1;
        let observed = age_component::observe_component_scenario_states(
            &self.src,
            &self.module_path,
            self.alias,
            &scenario,
            &initials,
        )?;
        self.audit.events_delivered += 1;
        for (row_idx, id) in live.iter().enumerate() {
            if let Some(slot) = self.slot_mut(id) {
                slot.states = observed.per_instance[row_idx]
                    .iter()
                    .map(|(n, v)| (n.clone(), AceStateValue::from(v)))
                    .collect();
            }
        }
        let states = self
            .slot(&identity)
            .map(|s| s.states.clone())
            .unwrap_or_default();
        Ok(DispatchOutcome::Delivered(states))
    }

    /// V-07 负控：每事件重编重建 + seed 补数道。**真实 producer 调用**
    /// （`ComponentEventSessionProgram::compile` + `open_session`，seed=当前
    /// 状态补数）——最终数字与增量道一致，但每事件一次编译+链接+init：
    /// `rebuild_compiles`/`links` 增长、状态根身份每事件更换，执行层证据
    /// 必红（增量不变量 events == handler_entries 同样破裂——重建道不执行
    /// handler）。
    fn rebuild_dispatch(
        &mut self,
        identity: &str,
        msg: String,
        args: Option<Vec<AceStateValue>>,
    ) -> Result<DispatchOutcome, String> {
        // 先按正常道执行一次拿目标终态（数字正确性由真实语义保证），再
        // 把该终态作为 seed 重建（重编+重链+重 init——真实 producer 调用）。
        let target = {
            let payload: Vec<ComponentFieldValue> = match &args {
                None => Vec::new(),
                Some(values) => values.iter().filter_map(|v| v.to_field_value()).collect(),
            };
            let slot = self.slot_mut(identity).expect("live checked above");
            let session = slot.session.as_mut().expect("live slot holds a session");
            session.0.dispatch(&msg, &payload).map(|_| {
                session
                    .0
                    .last_committed_states()
                    .iter()
                    .map(|(n, v)| (n.clone(), v.clone()))
                    .collect::<Vec<(String, ComponentFieldValue)>>()
            })?
        };
        let program =
            ComponentEventSessionProgram::compile(&self.src, &self.module_path, self.alias)?;
        self.audit.rebuild_compiles += 1;
        let mut rebuilt = program.open_session(&target)?;
        if let Some(provider) = self.http_provider.clone() {
            rebuilt.set_http_provider(provider);
        }
        self.audit.links += 1;
        // 状态根替换（旧会话关闭——重建道的可观察事实就是身份更换）。
        let mut retired = 0u64;
        let delivered_states: Vec<(String, AceStateValue)> = {
            let slot = self.slot_mut(identity).unwrap();
            if let Some(mut old) = slot.session.take() {
                retired += old.0.audit().handler_entries;
                old.0.close();
            }
            slot.session = Some(SyncSession(rebuilt));
            slot.states = target
                .iter()
                .map(|(n, v)| (n.clone(), AceStateValue::from(v)))
                .collect();
            slot.states.clone()
        };
        self.audit.events_delivered += 1;
        self.audit.retired_handler_entries += retired;
        Ok(DispatchOutcome::Delivered(delivered_states))
    }

    /// 读单个字段（最近观察值；已释放实例读不到）。
    pub fn read_state(&self, identity: &str, field: &str) -> Option<AceStateValue> {
        let slot = self.slot(identity)?;
        if !slot.live {
            return None;
        }
        slot.states
            .iter()
            .find(|(n, _)| n == field)
            .map(|(_, v)| v.clone())
    }

    /// 读整行状态（字段声明序；已释放实例读不到）。纯观察：零派发。
    pub fn read_all(&self, identity: &str) -> Option<Vec<(String, AceStateValue)>> {
        let slot = self.slot(identity)?;
        if !slot.live {
            return None;
        }
        Some(slot.states.clone())
    }

    /// 文本叶求值（纯读：每叶一次派发、不执行业务 handler；会话文本面）。
    /// states-only 边界内的源（f-string 叶）具名不可用。
    pub fn read_texts(&mut self, identity: &str) -> Result<Vec<String>, String> {
        // V-08 负控：读取意外触发业务 handler（真实派发——静态画面背后的
        // 业务重跑在 handler_entries 上必红）。
        if self.force_getter_dispatch {
            let slot = self
                .slot_mut(identity)
                .filter(|s| s.live)
                .ok_or_else(|| format!("instance `{identity}` is not mounted"))?;
            let session = slot.session.as_mut().expect("live slot holds a session");
            let handlers = session.0.program_handlers_for_debug();
            if let Some(first) = handlers.first() {
                let payload: Vec<ComponentFieldValue> = first
                    .1
                    .iter()
                    .map(|spelling| match spelling.as_str() {
                        "int" | "i32" => ComponentFieldValue::Int(0),
                        "bool" => ComponentFieldValue::Bool(false),
                        "f32" | "float" => ComponentFieldValue::F32(0.0),
                        _ => ComponentFieldValue::Str(String::new()),
                    })
                    .collect();
                session.0.dispatch(&first.0, &payload)?;
                let states: Vec<(String, AceStateValue)> = session
                    .0
                    .last_committed_states()
                    .iter()
                    .map(|(n, v)| (n.clone(), AceStateValue::from(v)))
                    .collect();
                slot.states = states;
            }
        }
        let slot = self
            .slot_mut(identity)
            .filter(|s| s.live)
            .ok_or_else(|| format!("instance `{identity}` is not mounted"))?;
        let session = slot.session.as_mut().expect("live slot holds a session");
        session.0.read_texts()
    }

    /// 实例当前世代（存活时）。
    pub fn generation_of(&self, identity: &str) -> Option<u64> {
        self.slot(identity).filter(|s| s.live).map(|s| s.generation)
    }

    /// 执行层观察口（会话审计汇总 + 引擎级计数）。
    pub fn execution_audit(&self) -> EngineExecutionAudit {
        let mut audit = self.audit.clone();
        audit.handler_entries = self.current_real_handler_entries();
        audit.compile_count = self.program.compile_count;
        audit
    }

    /// 当前真实 handler 入口总数：存活会话 + 已折入的卸载/被替换会话累计
    /// （增量不变量在生产道全程——含 unmount/关开——可对账的口径）。
    fn current_real_handler_entries(&self) -> u64 {
        let live: u64 = self
            .slots
            .iter()
            .filter(|s| s.live)
            .map(|s| {
                s.session
                    .as_ref()
                    .map(|x| x.0.audit().handler_entries)
                    .unwrap_or(0)
            })
            .sum();
        live + self.audit.retired_handler_entries
    }

    /// V-06 负控开关：强制在线走旧场景重放道（真实 producer 调用）。
    /// **仅测试负控使用**——生产路径恒关；开启本身不改任何外层语义。
    #[doc(hidden)]
    pub fn debug_force_replay_lane(&mut self, on: bool) {
        self.force_replay = on;
        // 基线 = 开启瞬间的当前状态（作为场景 initials）——负控的外层数字
        // 一致性由此保持；关闭即清。
        self.replay_baseline = if on {
            self.slots
                .iter()
                .filter(|s| s.live)
                .map(|s| {
                    (
                        s.identity.clone(),
                        s.states
                            .iter()
                            .filter_map(|(n, v)| {
                                let initial = match v {
                                    AceStateValue::Int(i) => InitialValue::Int(*i as i64),
                                    AceStateValue::Bool(b) => InitialValue::Bool(*b),
                                    AceStateValue::Str(t) => InitialValue::Str(t.clone()),
                                    AceStateValue::F32(f) => InitialValue::Float(*f),
                                    AceStateValue::F64(f) => InitialValue::Double(*f),
                                    AceStateValue::I64(i) => InitialValue::Int(*i),
                                    AceStateValue::U64(_) => return None,
                                    // A list/record has no component-initial form.
                                    AceStateValue::List(_) | AceStateValue::Record(_) => {
                                        return None
                                    }
                                };
                                Some((n.clone(), initial))
                            })
                            .collect(),
                    )
                })
                .collect()
        } else {
            Vec::new()
        };
        self.replay_history.clear();
        if !on {
            // 诊断注入车道的事件不计入生产计数：关闭时重定基到**累计**真实
            // 入口数（存活 + 已折入——增量不变量描述生产道全程的账）。
            self.audit.events_delivered = self.current_real_handler_entries();
        }
    }

    /// V-07 负控开关：每事件重编重建 + seed 补数道（真实 producer 调用）。
    #[doc(hidden)]
    pub fn debug_force_rebuild_lane(&mut self, on: bool) {
        self.force_rebuild = on;
        if !on {
            self.audit.events_delivered = self.current_real_handler_entries();
        }
    }

    /// V-08 负控开关：读取/文本刷新意外触发业务 handler 派发。
    #[doc(hidden)]
    pub fn debug_force_getter_dispatch_lane(&mut self, on: bool) {
        self.force_getter_dispatch = on;
    }

    /// 启动异步：记录完成消息与任务源，钉住当前世代（对齐"异步任务返回只写
    /// 仍存活实例"的完成端口语义）。身份必须存活。
    pub fn spawn_async(
        &mut self,
        identity: &str,
        completion_msg: &str,
        task_src: &str,
    ) -> Result<AsyncTicket, AsyncSpawnError> {
        match self.slot(identity) {
            None => Err(AsyncSpawnError::UnknownIdentity),
            Some(slot) if !slot.live => Err(AsyncSpawnError::InstanceReleased),
            Some(slot) => Ok(AsyncTicket {
                identity: identity.to_string(),
                generation: slot.generation,
                completion_msg: completion_msg.to_string(),
                task_src: task_src.to_string(),
            }),
        }
    }

    /// 等待异步完成：任务源先在 ACE scheduler 真实执行到静止（968 面：task/
    /// go/await/sleep、虚拟时钟），随后按世代纪律回写——只有存活且同世代的
    /// 实例收到完成消息。
    pub fn await_async(&mut self, ticket: AsyncTicket) -> Result<AsyncOutcome, String> {
        // 真实异步执行先行（无论回写是否会被丢弃，任务本身必须真实跑过）。
        let task_path = format!("{}.task.at", self.module_path);
        let run = ace_av::scheduler_run::run_task_source(&ticket.task_src, &task_path)?;
        if !run.success {
            return Err(format!(
                "async task did not succeed: {} (stdout: {})",
                run.outcome_debug, run.stdout
            ));
        }
        let dropped = match self.slot(&ticket.identity) {
            None => Some(DropReason::UnknownIdentity),
            Some(slot) if !slot.live => Some(DropReason::InstanceReleased),
            Some(slot) if slot.generation != ticket.generation => Some(DropReason::StaleGeneration),
            _ => None,
        };
        if let Some(reason) = dropped {
            return Ok(AsyncOutcome::Dropped(reason));
        }
        Ok(
            match self.dispatch(&ticket.identity, &ticket.completion_msg)? {
                DispatchOutcome::Delivered(states) => AsyncOutcome::Completed(states),
                DispatchOutcome::Dropped(reason) => AsyncOutcome::Dropped(reason),
                // PLAN-108：http 程序的完成消息落入 worker 车道——ticket 语义
                // 为同步回写，InFlight 视为 busy 丢弃（完成经逐步 poll 落账）。
                DispatchOutcome::InFlight => AsyncOutcome::Dropped(DropReason::HttpBusy),
            },
        )
    }
}

/// 桥值 → 场景初值域（负控车道沿用；同一 int/bool/str 值域的拷贝映射）。
pub(super) fn initial_of(v: &AceStateValue) -> Option<InitialValue> {
    Some(match v {
        AceStateValue::Int(i) => InitialValue::Int(*i as i64),
        AceStateValue::Bool(b) => InitialValue::Bool(*b),
        AceStateValue::Str(s) => InitialValue::Str(s.clone()),
        AceStateValue::F32(f) => InitialValue::Float(*f),
        AceStateValue::F64(f) => InitialValue::Double(*f),
        AceStateValue::I64(i) => InitialValue::Int(*i),
        AceStateValue::U64(_) | AceStateValue::List(_) | AceStateValue::Record(_) => return None,
    })
}

/// PLAN-108（T-03c M2）：宿主 HTTP provider（reqwest blocking）。**阻塞语义**：
/// 只在 worker 线程上调用（含 Http 效应的程序派发整体路由 worker——
/// `AceStateEngine` 的 http_pending 车道）；UI 线程不等待。
pub struct UiHttpProvider {
    next_job: u64,
    jobs: std::collections::HashMap<u64, std::thread::JoinHandle<Result<String, HttpFailure>>>,
    backend: Option<std::sync::Arc<crate::back_proxy::FileBackendSession>>,
    /// PLAN-1134（T-03）：split 拓扑的受检回环代理基址（`<base>/apps/<id>`）；
    /// 与进程内 `backend` 互斥（merged 恒走 native_json，零 TCP）。
    split_base: Option<String>,
    /// PLAN-1134（T-03）：拓扑观察见证（§5 判据：merged 服务线程 ≠ UI 线程
    /// 且零 TCP；split 走真实回环）。全部在执行边界真实计数/取值。
    witness: TopologyWitness,
    /// 每个在途 job 的服务线程见证槽（poll 时合并）。
    witness_sinks: std::collections::HashMap<u64, std::sync::Arc<std::sync::Mutex<Option<String>>>>,
}

/// PLAN-1134（T-03）：拓扑观察见证——**值不是开关名**。
#[derive(Clone, Debug, Default)]
pub struct TopologyWitness {
    /// 本 provider 见过的 `auto:back:` 请求数（merged 与 split 都计）。
    pub scoped_requests: u64,
    /// 走进程内 `native_json` 的请求数（merged；零 TCP）。
    pub in_process_requests: u64,
    /// 走真实回环 TCP 的请求数（split）。
    pub loopback_requests: u64,
    /// 发起请求的调用线程 id（UI 事件线程）。
    pub caller_thread: Option<String>,
    /// 服务侧执行线程 id（merged=进程内会话线程；split=代理会话线程）。
    pub service_thread: Option<String>,
}

impl TopologyWitness {
    /// merged 判据：服务线程与调用线程**不同**且没有走 TCP。
    pub fn merged_isolated_from_ui_thread(&self) -> bool {
        match (&self.caller_thread, &self.service_thread) {
            (Some(a), Some(b)) => a != b && self.loopback_requests == 0,
            _ => false,
        }
    }
}

/// PLAN-1134（T-03）：split 拓扑基址环境变量（启动器写入并打印；运行时装
/// 配 provider 与桌面桥共读这一个开关）。
pub const CHECKED_BACK_SPLIT_ENV: &str = "AUTO_UI_CHECKED_BACK_SPLIT";

/// PLAN-1134（T-04，AC-04）：受检请求的**确定性门闩保持**（毫秒）。accepted 的
/// 请求会在 provider job 里先睡这么久再落结果，让验收在"门闩保持至少 1 秒"
/// 的窗口内注入真实输入。生产默认 0（逐字节旧行为）。
pub const CHECKED_LATCH_HOLD_MS_ENV: &str = "AUTO_UI_CHECKED_LATCH_HOLD_MS";

/// PLAN-1134（AC-03，复审 T-05）：在途请求的等待上限（默认 30 s = 生产值）。
/// 验收 `AUTO_UI_CHECKED_TIMEOUT_MS` 可调小，以便在真窗/进程内触发并观察
/// `EventTerminal::Timeout` 终态。
pub fn checked_http_timeout() -> std::time::Duration {
    std::env::var("AUTO_UI_CHECKED_TIMEOUT_MS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .map(std::time::Duration::from_millis)
        .unwrap_or_else(|| std::time::Duration::from_secs(30))
}

fn latch_hold() -> std::time::Duration {
    std::env::var(CHECKED_LATCH_HOLD_MS_ENV)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .map(std::time::Duration::from_millis)
        .unwrap_or_default()
}

/// 当前 split 基址（未设置 = merged 进程内）。
pub fn checked_back_split_base() -> Option<String> {
    std::env::var(CHECKED_BACK_SPLIT_ENV)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

impl UiHttpProvider {
    pub fn new() -> Self {
        Self::with_backend(None)
    }

    pub fn with_backend(
        backend: Option<std::sync::Arc<crate::back_proxy::FileBackendSession>>,
    ) -> Self {
        let split_base = backend.is_none().then(checked_back_split_base).flatten();
        Self {
            next_job: 1,
            jobs: std::collections::HashMap::new(),
            backend,
            split_base,
            witness: TopologyWitness::default(),
            witness_sinks: std::collections::HashMap::new(),
        }
    }

    /// PLAN-1173: attach (or detach) the in-process checked backend session
    /// for `auto:back:` requests on an already-constructed provider (AC host).
    pub(crate) fn set_backend(
        &mut self,
        backend: Option<std::sync::Arc<crate::back_proxy::FileBackendSession>>,
    ) {
        self.split_base = backend.is_none().then(checked_back_split_base).flatten();
        self.backend = backend;
    }

    /// PLAN-1134（T-03）：当前拓扑见证（工具箱/测试读取；生产路径只写不读）。
    pub fn topology_witness(&self) -> &TopologyWitness {
        &self.witness
    }

    /// 显式 split 基址（单位测试与启动器接线用；优先于环境变量）。
    #[cfg(test)]
    fn with_split_base(base: String) -> Self {
        Self {
            next_job: 1,
            jobs: std::collections::HashMap::new(),
            backend: None,
            split_base: Some(base),
            witness: TopologyWitness::default(),
            witness_sinks: std::collections::HashMap::new(),
        }
    }
}

impl ace_av::component_event_sessions::HttpProvider for UiHttpProvider {
    fn http_start(&mut self, verb: &str, url: &str, body: Option<&str>) -> u64 {
        // job 线程承载阻塞请求（执行器/会话不等待）；poll 收编。
        let verb = verb.to_string();
        let scoped = url.starts_with(super::ace_back_api::SCOPED_URL);
        let mut url = if scoped {
            url.to_owned()
        } else {
            auto_lang_core::host_runtime::http_shims::resolve_http_base_url(url)
        };
        // PLAN-1156 (029 `ReloadDir`): a path that is still relative names the
        // page's own backend. The VM lane resolves it against the base above;
        // on a checked lane the backend is the checked session, which the
        // scoped form reaches (merged: in process, split: the loopback proxy).
        let scoped = scoped || {
            let own_backend =
                url.starts_with('/') && (self.backend.is_some() || self.split_base.is_some());
            if own_backend {
                url = format!("{}{url}", super::ace_back_api::SCOPED_URL);
            }
            own_backend
        };
        // PLAN-1134（T-03）：拓扑见证——调用线程在此取值（UI 事件线程）。
        self.witness.caller_thread = Some(format!("{:?}", std::thread::current().id()));
        if scoped {
            self.witness.scoped_requests += 1;
            if self.backend.is_some() {
                self.witness.in_process_requests += 1;
            } else if self.split_base.is_some() {
                self.witness.loopback_requests += 1;
            }
        }
        let body = body.map(str::to_string);
        let backend = self.backend.clone();
        let split_base = self.split_base.clone();
        // 服务侧执行线程：merged 的 `native_json` 在 back-proxy 会话线程上跑，
        // split 的代理也在其会话线程上跑——两路都取**那个**线程的 id。
        let witness_sink = std::sync::Arc::new(std::sync::Mutex::new(None));
        let witness_for_job = witness_sink.clone();
        let handle = std::thread::spawn(move || {
            // PLAN-1134（D-1134-07）：请求落地即显式唤醒空闲宿主，不管这一趟
            // 成功、失败还是被拒（唤醒只表示"有结果可收"，不表示成功）。
            if let Some(target) = url.strip_prefix(super::ace_back_api::SCOPED_URL) {
                // PLAN-1134（T-04）：确定性门闩保持（默认 0 = 旧行为）。
                let hold = latch_hold();
                // PLAN-1135: the deterministic gate of the in-flight tests (a
                // request that matches a rule is held until released, or fails).
                let gate = request_gate::admit(target, body.as_deref());
                let gate = match gate {
                    request_gate::Ticket::Pass(arrival) => Some(arrival),
                    request_gate::Ticket::Fail(_) => {
                        crate::ui::ace_node_desktop::notify_backend_completion();
                        return Err(HttpFailure::Rejected(request_gate::FAILURE.to_owned()));
                    }
                    request_gate::Ticket::Hold(_, arrival, wait) => {
                        let _ = wait.recv();
                        Some(arrival)
                    }
                };
                let run = || {
                    if let Some(backend) = backend {
                        // 进程内：请求线程在此同步进入代理会话（native_json →
                        // route_request → 会话线程），记录服务侧线程 id。
                        let result = backend
                            .native_json(&verb, target, body.as_deref())
                            .map_err(HttpFailure::Rejected);
                        *witness_for_job.lock().unwrap() =
                            crate::back_proxy::last_service_thread_id();
                        if !hold.is_zero() {
                            std::thread::sleep(hold);
                        }
                        return result;
                    }
                    // PLAN-1134（T-03）：split——真实回环 HTTP 打到受检 back proxy，
                    // 参数校验/授权门与 merged 走同一 route_request 决策边。
                    if let Some(base) = split_base {
                        let url = format!("{}{}", base.trim_end_matches('/'), target);
                        let result = plain_http_request(&verb, &url, body.as_deref());
                        if !hold.is_zero() {
                            std::thread::sleep(hold);
                        }
                        return result;
                    }
                    Err(HttpFailure::Rejected(
                        "checked backend session unavailable".into(),
                    ))
                };
                let result = run();
                request_gate::done(gate);
                crate::ui::ace_node_desktop::notify_backend_completion();
                return result;
            }
            let result = plain_http_request(&verb, &url, body.as_deref());
            crate::ui::ace_node_desktop::notify_backend_completion();
            result
        });
        let job = self.next_job;
        self.next_job += 1;
        self.jobs.insert(job, handle);
        self.witness_sinks.insert(job, witness_sink);
        job
    }

    fn http_poll(&mut self, job: u64) -> Option<Result<String, HttpFailure>> {
        let handle = self.jobs.get(&job)?;
        if !handle.is_finished() {
            return None;
        }
        let handle = self.jobs.remove(&job).expect("checked above");
        let joined = handle
            .join()
            .unwrap_or_else(|_| Err(HttpFailure::Rejected("http job thread panicked".into())));
        // PLAN-1134（T-03）：合并服务侧线程见证（merged 在进程内会话线程上
        // 执行；split 在代理会话线程上执行）。
        if let Some(sink) = self.witness_sinks.remove(&job) {
            if let Ok(value) = sink.lock() {
                if value.is_some() {
                    self.witness.service_thread = value.clone();
                }
            }
        }
        Some(joined)
    }
}

/// PLAN-108：极简 HTTP/1.1 客户端（std::net::TcpStream；无代理/TLS——
/// M2 闭合域=组件面探针的明文 http 慢端点；生产广度客户端另行立项）。
/// 阻塞语义：只在 worker 线程调用。
fn plain_http_request(verb: &str, url: &str, body: Option<&str>) -> Result<String, HttpFailure> {
    let method = match verb {
        "auto.http.get.v1" | "auto.http.get-json.v1" => "GET",
        "auto.http.delete.v1" => "DELETE",
        "auto.http.put.v1" | "auto.http.put-json.v1" => "PUT",
        "auto.http.patch.v1" | "auto.http.patch-json.v1" => "PATCH",
        _ => "POST",
    };
    let rest = url.strip_prefix("http://").ok_or_else(|| {
        HttpFailure::Rejected(format!("unsupported url scheme (plain http only): {url}"))
    })?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rfind(':') {
        Some(i) => (
            &authority[..i],
            authority[i + 1..]
                .parse::<u16>()
                .map_err(|e| HttpFailure::Rejected(format!("bad port: {e}")))?,
        ),
        None => (authority, 80u16),
    };
    let body = body.unwrap_or("");
    let content_type = if verb.ends_with("-json.v1") {
        "application/json"
    } else {
        "text/plain; charset=utf-8"
    };
    let mut stream = std::net::TcpStream::connect((host, port))
        .map_err(|e| HttpFailure::Request(format!("connect {host}:{port} failed: {e}")))?;
    std::net::TcpStream::set_read_timeout(&stream, Some(std::time::Duration::from_secs(120)))
        .map_err(|e| HttpFailure::Rejected(format!("set_read_timeout failed: {e}")))?;
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\
         Content-Type: {content_type}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len(),
    );
    use std::io::{Read, Write};
    stream
        .write_all(request.as_bytes())
        .map_err(|e| HttpFailure::Request(format!("request write failed: {e}")))?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| HttpFailure::Request(format!("response read failed: {e}")))?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let Some(header_end) = text.find("\r\n\r\n") else {
        return Err(HttpFailure::Request(format!(
            "malformed response (no header terminator): {text:.120}"
        )));
    };
    let header = &text[..header_end];
    let status: u32 = header
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| HttpFailure::Request(format!("malformed status line: {header}")))?;
    let body_out = text[header_end + 4..].to_string();
    if (200..300).contains(&status) {
        Ok(body_out)
    } else {
        Err(HttpFailure::Request(format!(
            "HTTP {status}: {body_out:.200}"
        )))
    }
}

#[cfg(test)]
mod plan1134_split_tests {
    use super::*;
    use ace_av::component_event_sessions::HttpProvider;

    /// PLAN-1134（T-03）：split 拓扑的 `auto:back:` 请求走**真实回环 HTTP**
    /// 到受检 back proxy（同一 `route_request` 决策边）；provider 无进程内
    /// 会话，结果从代理执行 `api.at` 返回。
    #[test]
    fn p1134_split_provider_reaches_the_loopback_checked_backend() {
        let root = tempfile::tempdir().expect("tempdir");
        let entry = root.path().join("api.at");
        std::fs::write(
            &entry,
            "#[api(method = \"GET\", path = \"/api/ping\")]\npub fn ping() int { return 7 }\n",
        )
        .unwrap();
        let proxy = crate::back_proxy::start(crate::back_proxy::BackProxyConfig {
            sessions: vec![crate::back_proxy::SessionSpec {
                app_id: "split-test".into(),
                back_entry: entry,
            }],
            ..Default::default()
        })
        .expect("checked back proxy starts");
        let mut provider = UiHttpProvider::with_split_base(format!(
            "http://127.0.0.1:{}/apps/split-test",
            proxy.port
        ));
        let job = provider.http_start("auto.http.get-json.v1", "auto:back:/api/ping", None);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let result = loop {
            if let Some(result) = provider.http_poll(job) {
                break result;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "split request never completed"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        let body = result.expect("split request must succeed");
        assert_eq!(
            body, "7",
            "the proxy executed api.at and returned its value"
        );
    }

    /// PLAN-1134（D-1134-07）：在途请求落地时 provider 发出**显式唤醒**——
    /// 测试期间一次都不 poll、不 step，宿主仍然知道"有结果可收"；随后的
    /// 一次 poll 立刻取到结果，说明唤醒对应真实可收的完成，不是空信号。
    #[test]
    fn p1134_provider_completion_wakes_the_idle_host_without_a_poll() {
        let root = tempfile::tempdir().expect("tempdir");
        let entry = root.path().join("api.at");
        std::fs::write(
            &entry,
            "#[api(method = \"GET\", path = \"/api/ping\")]\npub fn ping() int { return 11 }\n",
        )
        .unwrap();
        let proxy = crate::back_proxy::start(crate::back_proxy::BackProxyConfig {
            sessions: vec![crate::back_proxy::SessionSpec {
                app_id: "wake-test".into(),
                back_entry: entry,
            }],
            ..Default::default()
        })
        .expect("checked back proxy starts");
        let mut provider = UiHttpProvider::with_split_base(format!(
            "http://127.0.0.1:{}/apps/wake-test",
            proxy.port
        ));
        let baseline = crate::ui::ace_node_desktop::backend_wake_count();
        let job = provider.http_start("auto.http.get-json.v1", "auto:back:/api/ping", None);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while crate::ui::ace_node_desktop::backend_wake_count() == baseline {
            assert!(
                std::time::Instant::now() < deadline,
                "the completion never woke the host (the request landed but nobody was told)"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let result = provider
            .http_poll(job)
            .expect("the woke host collects the finished job in one poll");
        assert_eq!(result.expect("the request succeeds"), "11");
    }

    /// PLAN-1134（T-03，§5 merged 判据的**可测**形态）：进程内后端由 back-proxy
    /// 会话线程执行，而不是调用方（UI 事件）线程——线程 id 不同，且零 TCP。
    #[test]
    fn p1134_merged_runs_on_a_session_thread_not_the_caller() {
        let root = tempfile::tempdir().expect("tempdir");
        let entry = root.path().join("api.at");
        std::fs::write(
            &entry,
            "#[api(method = \"GET\", path = \"/api/ping\")]
pub fn ping() int { return 11 }
",
        )
        .unwrap();
        let proxy = crate::back_proxy::start(crate::back_proxy::BackProxyConfig {
            sessions: Vec::new(),
            ..Default::default()
        })
        .expect("proxy starts");
        // 进程内（merged）会话：与桌面 `set_app_backend` 走同一条 open 路径。
        let backend = std::sync::Arc::new(
            proxy
                .open_file_session(crate::back_proxy::SessionSpec {
                    app_id: "checked-desktop".into(),
                    back_entry: entry,
                })
                .expect("in-process backend"),
        );
        let mut provider = UiHttpProvider::with_backend(Some(backend));
        // `native_json` 的 GET 形要求 target 带 JSON query 段（桌面的生成
        // 客户端恒带 `?{}`）。
        let job = provider.http_start("auto.http.get-json.v1", "auto:back:/api/ping?{}", None);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let result = loop {
            if let Some(result) = provider.http_poll(job) {
                break result;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "merged request never completed"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(result.expect("merged request succeeds"), "11");
        let witness = provider.topology_witness().clone();
        assert_eq!(witness.in_process_requests, 1, "{witness:?}");
        assert_eq!(
            witness.loopback_requests, 0,
            "merged must not use TCP: {witness:?}"
        );
        assert!(
            witness.service_thread.is_some(),
            "the service-side thread must be observed: {witness:?}"
        );
        assert!(
            witness.merged_isolated_from_ui_thread(),
            "the service thread must differ from the caller thread: {witness:?}"
        );
    }

    /// merged 语义负控：既无进程内会话也无 split 基址时，`auto:back:` 具名
    /// 拒绝（不静默落到某处）。
    #[test]
    fn p1134_scoped_request_without_a_backend_is_named_rejected() {
        let mut provider = UiHttpProvider::with_backend(None);
        provider.split_base = None;
        let job = provider.http_start("auto.http.get-json.v1", "auto:back:/api/ping", None);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let result = loop {
            if let Some(result) = provider.http_poll(job) {
                break result;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the rejected request never settled"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert!(
            matches!(&result, Err(HttpFailure::Rejected(reason)) if reason.contains("checked backend session unavailable")),
            "expected a named rejection, got {result:?}"
        );
    }
}

#[cfg(test)]
mod plan1134_structured_transport_tests {
    use super::*;
    use ace_av::component_event_sessions::HttpProvider;

    /// PLAN-1134（T-03/V-02）：结构化请求体经 split 回环传输到受检后端，
    /// 服务的记录形参在真实 `api.at` 执行里被绑定（不是只生成文本）。
    #[test]
    fn p1134_record_body_reaches_the_loopback_backend() {
        let root = tempfile::tempdir().expect("tempdir");
        let entry = root.path().join("api.at");
        std::fs::write(
            &entry,
            concat!(
                "pub type Query { start int, limit int }\n",
                "#[api(method = \"POST\", path = \"/api/window\")]\n",
                "pub fn query_window(q Query) int {\n    return q.start + q.limit\n}\n",
            ),
        )
        .unwrap();
        let proxy = crate::back_proxy::start(crate::back_proxy::BackProxyConfig {
            sessions: vec![crate::back_proxy::SessionSpec {
                app_id: "structured".into(),
                back_entry: entry,
            }],
            ..Default::default()
        })
        .expect("checked back proxy starts");
        let mut provider = UiHttpProvider::with_split_base(format!(
            "http://127.0.0.1:{}/apps/structured",
            proxy.port
        ));
        let job = provider.http_start(
            "auto.http.post-json.v1",
            "auto:back:/api/window",
            Some(r#"{"q":{"start":4,"limit":6}}"#),
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let result = loop {
            if let Some(result) = provider.http_poll(job) {
                break result;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "structured request never completed"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        let body = result.expect("the structured body must be accepted");
        assert_eq!(
            body, "10",
            "the record parameter was bound from the JSON body"
        );
    }
}

/// PLAN-1135: a deterministic gate for tests of requests in flight.
///
/// The scoped requests of the checked lanes pass here on both topologies (the
/// in-process session and the loopback proxy), on the request thread. A test
/// arms rules by a text the request's address or body contains: a matching
/// request is held until released, or fails. The gate also keeps what a test
/// of the in-flight limit needs: the order of arrivals and completions, and
/// how many requests were in flight at once (held ones count from their
/// release, a failing one never).
pub mod request_gate {
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use std::sync::mpsc::{Receiver, Sender, channel};

    /// What a matching request does.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Plan {
        /// Wait until the test releases it.
        Hold,
        /// Fail with [`FAILURE`].
        Fail,
    }

    /// How a request found the gate.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Arrival {
        Passed,
        Held,
        Failed,
    }

    /// The failure an armed request fails with.
    pub const FAILURE: &str = "gate: the read failed";

    /// What a request got at the gate, with the number of its arrival
    /// (1 for the first request that reached the gate).
    pub(crate) enum Ticket {
        Pass(usize),
        Hold(String, usize, Receiver<()>),
        Fail(usize),
    }

    /// A rule: the text a request must contain, what it does, and which
    /// matching request it is for (`None`: every one).
    struct Rule {
        tag: String,
        plan: Plan,
        nth: Option<usize>,
        seen: usize,
    }

    struct State {
        rules: Vec<Rule>,
        held: VecDeque<(String, Sender<()>)>,
        arrivals: Vec<(String, Arrival)>,
        /// What each arrival carried (its address and body), in arrival order.
        bodies: Vec<String>,
        completions: Vec<usize>,
        in_flight: usize,
        peak: usize,
    }

    fn state() -> &'static Mutex<State> {
        static STATE: Mutex<State> = Mutex::new(State {
            rules: Vec::new(),
            held: VecDeque::new(),
            arrivals: Vec::new(),
            bodies: Vec::new(),
            completions: Vec::new(),
            in_flight: 0,
            peak: 0,
        });
        &STATE
    }

    fn lock() -> std::sync::MutexGuard<'static, State> {
        state().lock().unwrap_or_else(|error| error.into_inner())
    }

    /// Requests whose address or body contains `tag` follow `plan`; the rule
    /// armed last wins when several match.
    pub fn arm(tag: &str, plan: Plan) {
        arm_nth(tag, plan, None);
    }

    /// As `arm`, for the `nth` request (from the first) that contains `tag`.
    pub fn arm_nth(tag: &str, plan: Plan, nth: Option<usize>) {
        lock().rules.push(Rule {
            tag: tag.to_owned(),
            plan,
            nth,
            seen: 0,
        });
    }

    pub fn disarm() {
        lock().rules.clear();
    }

    /// Release the oldest held request that carries `tag`; `false` when none is.
    pub fn release(tag: &str) -> bool {
        let mut state = lock();
        let Some(at) = state.held.iter().position(|(held, _)| held == tag) else {
            return false;
        };
        // The release half travels with the held entry; dropping it releases.
        state.held.remove(at).expect("checked above");
        state.in_flight += 1;
        state.peak = state.peak.max(state.in_flight);
        true
    }

    /// Release the newest held request that carries `tag`; `false` when none is.
    pub fn release_last(tag: &str) -> bool {
        let mut state = lock();
        let Some(at) = state.held.iter().rposition(|(held, _)| held == tag) else {
            return false;
        };
        state.held.remove(at).expect("checked above");
        state.in_flight += 1;
        state.peak = state.peak.max(state.in_flight);
        true
    }

    /// Release every held request at once: they run concurrently.
    pub fn release_all() -> usize {
        let mut state = lock();
        let released = state.held.len();
        state.held.clear();
        state.in_flight += released;
        state.peak = state.peak.max(state.in_flight);
        released
    }

    pub(crate) fn admit(target: &str, body: Option<&str>) -> Ticket {
        let text = format!("{target} {}", body.unwrap_or(""));
        let mut state = lock();
        state.bodies.push(text.clone());
        let rule = {
            let mut found = None;
            for rule in state.rules.iter_mut().rev() {
                if !text.contains(rule.tag.as_str()) {
                    continue;
                }
                rule.seen += 1;
                if rule.nth.is_none_or(|nth| nth == rule.seen) && found.is_none() {
                    found = Some((rule.tag.clone(), rule.plan));
                }
            }
            found
        };
        match rule {
            Some((tag, Plan::Hold)) => {
                let (release, wait) = channel();
                state.held.push_back((tag.clone(), release));
                state.arrivals.push((tag.clone(), Arrival::Held));
                Ticket::Hold(tag, state.arrivals.len(), wait)
            }
            Some((tag, Plan::Fail)) => {
                state.arrivals.push((tag, Arrival::Failed));
                Ticket::Fail(state.arrivals.len())
            }
            None => {
                state.arrivals.push((String::new(), Arrival::Passed));
                state.in_flight += 1;
                state.peak = state.peak.max(state.in_flight);
                Ticket::Pass(state.arrivals.len())
            }
        }
    }

    pub(crate) fn done(arrival: Option<usize>) {
        let mut state = lock();
        state.completions.push(arrival.unwrap_or(0));
        state.in_flight = state.in_flight.saturating_sub(1);
    }

    /// What each arrival carried (its address and body), in arrival order.
    pub fn bodies() -> Vec<String> {
        lock().bodies.clone()
    }

    /// Every request that reached the gate, in order: its tag and what it did.
    pub fn arrivals() -> Vec<(String, Arrival)> {
        lock().arrivals.clone()
    }

    /// The arrivals (by number) that finished, in the order they finished.
    pub fn completions() -> Vec<usize> {
        lock().completions.clone()
    }

    /// Tags of the requests held now, oldest first.
    pub fn held() -> Vec<String> {
        lock().held.iter().map(|(tag, _)| tag.clone()).collect()
    }

    pub fn in_flight() -> usize {
        lock().in_flight
    }

    /// The most requests in flight at once since the gate was last cleared.
    pub fn peak() -> usize {
        lock().peak
    }

    /// Forget the rules and the record (a test starts clean).
    pub fn clear() {
        let mut state = lock();
        state.rules.clear();
        state.held.clear();
        state.arrivals.clear();
        state.bodies.clear();
        state.completions.clear();
        state.in_flight = 0;
        state.peak = 0;
    }
}
