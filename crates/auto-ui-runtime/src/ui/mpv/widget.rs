//! `video` 元素的 iced 渲染面（PLAN-617 **T-19**）：把 T-16/T-17/T-18 的引擎、
//! 帧上屏通道与受控契约接成**一个 iced widget**，从而把 `video` 从 `fallback`
//! 提升为可用（此前 VM 端渲染成空容器）。
//!
//! # 为什么是自定义 shader widget，而不是 iced 的图像通道
//!
//! 见 [Design 30 §4.5]：`Handle::from_rgba` 每帧 mint 新的 `Id::unique()`
//! （`Id` 构造器私有，无法复用），同 id 命中缓存即不再上传（只剩陈旧帧），
//! 且真实帧尺寸全部超过 `MAX_SYNC_SIZE`(2MB) 必走异步 worker、4K 更超过 atlas
//! 的 2048 上限——那条路正是 `renderer.rs:2889` 记录的闪烁机理。
//! 故这里走 `iced_widget::shader::Program`：管线自持纹理，
//! **纹理只建一次、每帧原地更新**（T-17 已把这条钉成类型不变量）。
//!
//! [Design 30 §4.5]: ../../../../docs/design/autoui/030-video-player.md
//!
//! # 三段职责的接法
//!
//! ```text
//! Program::draw   ──▶ Primitive{ id, 目标尺寸, 本帧下行值 }        （纯数据，Send+Sync）
//! Primitive::prepare ──▶ [thread_local 取引擎] apply 下行 / poll 上行
//!                        ──▶ channel.with_frame(mpv 渲染)          （每帧一帧）
//! Primitive::draw  ──▶ 用管线里那张持久纹理画满 bounds
//! ```
//!
//! # 非 Send 的 mpv 引擎放哪
//!
//! `Primitive` 与 `Pipeline` 都要求 `MaybeSend + MaybeSync`（native 上就是
//! `Send + Sync`），而 [`MpvEngine`] 含裸指针、**刻意**是 `!Send + !Sync`
//! （T-16 的保守选择：`mpv_wait_event` 只允许一个线程调用）。
//! 解法是**不把它塞进 Primitive/Pipeline**，而是放进 **thread-local 注册表**，
//! 由 widget id 索引——widget 与渲染都在 iced 主线程上，正是引擎被创建与使用的
//! 那个线程。这样 `Primitive` 只剩纯数据，Send/Sync 自然成立；
//! 万一真被换线程调用，表现是「查不到运行时 → 不画」，**降级而非 UB**。
//!
//! # 帧由谁驱动（AC-19 的剩余一段）
//!
//! iced 只在有重绘时调用 `prepare`，而视频需要持续出帧。本 widget **不自带定时器**
//! ——它复用应用既有的 tick 机制（`tick_interval_ms()` → `iced::time::every`，
//! 见 `run_app_with_title`）。即：`.at` 应用声明一个 tick（如 16ms），
//! 每次 tick 触发重绘 → `prepare` 推进一帧。**若应用不声明 tick，视频会停在
//! 首帧**——这一条写进了 `video` 的规范注记，不是隐藏行为。
//!
//! 上行事件（`ontimeupdate` 等）由 `prepare` 采集进 thread-local 队列，
//! 经 [`drain_events`] 取走；`.at` 侧如何把它们分发到应用的
//! `OnTime`/`OnDuration`… handler 属 AC-19 的接线（见计划 §9.18）。

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use iced::advanced::graphics::Viewport;
use iced::mouse;
use iced::widget::shader;
use iced::Rectangle;

use super::channel::{stride_for, VideoFrameChannel};
use super::contract::{MediaContract, VideoContractDown, VideoContractEvent};
use super::engine::{MpvEngine, MpvUnavailable};
use super::present::VideoPresenter;

/// widget 的稳定标识（每次 `Program::State::default()` 分配一个新值，
/// 由 iced 持久化，故同一 widget 在其生命周期内 id 稳定）。
static NEXT_WIDGET_ID: AtomicU64 = AtomicU64::new(1);

/// 分配一个新的 widget id。
pub fn next_widget_id() -> u64 {
    NEXT_WIDGET_ID.fetch_add(1, Ordering::Relaxed)
}

/// 媒体引擎稳定键（2026-10-10 小组件独立播放配套）：会话域 ns + 作者声明的
/// `key:` 合成跨挂载稳定的运行时键——同会话同 key 的 `video`（mini/main
/// 两个视图面、面板反复开关的卸载/重挂）共享同一个 mpv 引擎，播放无缝
/// 交接、零双声。哈希值强制最高位为 1，与顺序分配的 `next_widget_id`
/// （低位空间）天然隔离，杜绝撞号。
pub fn stable_runtime_key(ns: u64, key: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in ns.to_le_bytes().iter().chain(key.as_bytes()) {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash | (1 << 63)
}

// ───────────────────────── 线程本地运行时（非 Send 的 mpv 引擎的家） ─────────────────────────

/// 一个 video widget 的播放运行时。
struct VideoRuntime {
    engine: Option<MpvEngine>,
    contract: MediaContract,
    /// 不可用原因（缺库/初始化失败）。`Some` 时 widget 不绘制，
    /// 由上层渲染诚实降级面板（AC-10/AC-11）。
    unavailable: Option<String>,
    /// 上行事件队列：`prepare` 采集，[`drain_events_for_source`] 取走。
    pending: Vec<VideoContractEvent>,
    observation: Option<serde_json::Value>,
}

impl VideoRuntime {
    fn new() -> Self {
        let probe = crate::ui::sched_diag::media_diag();
        match MpvEngine::new() {
            Ok(mut engine) => {
                // **render context 必须在这里就建**（在第一次 `apply` 触发
                // loadfile 之前）——`render.h:111`：context 未建时 video 初始化会
                // 失败或退回自建窗口的 VO；而没有 context，`has_new_frame()`
                // 恒假、`render_sw_frame()` 恒报错 ⇒ 画面永远不动。
                // （这个坑是 T-20 实机验证时用诊断打印抓到的：mpv 明明在播
                //   time-pos 在走、duration 已解析，就是没有帧。）
                if probe {
                    eprintln!("[p115 media] mpv engine created (lib={:?})", super::loader::resolve_library());
                }
                if let Err(e) = engine.create_sw_render_context() {
                    return Self {
                        engine: None,
                        contract: MediaContract::new(),
                        unavailable: Some(format!("建 SW render context 失败：{e}")),
                        pending: Vec::new(),
                    observation: None,
                    };
                }
                Self {
                    engine: Some(engine),
                    contract: MediaContract::new(),
                    unavailable: None,
                    pending: Vec::new(),
                    observation: None,
                }
            }
            Err(error @ MpvUnavailable::NoLibrary) => {
                if probe {
                    eprintln!("[p115 media] mpv engine unavailable: {error}");
                }
                Self {
                engine: None,
                contract: MediaContract::new(),
                unavailable: Some("本后端没有 libmpv（未安装运行库），暂无视频解码能力".into()),
                pending: Vec::new(),
                    observation: None,
            }},
            Err(e) => {
                if probe {
                    eprintln!("[p115 media] mpv engine failed: {e}");
                }
                Self {
                engine: None,
                contract: MediaContract::new(),
                unavailable: Some(format!("libmpv 不可用：{e}")),
                pending: Vec::new(),
                    observation: None,
            }}
        }
    }
}

thread_local! {
    /// 按 widget id 索引的运行时。引擎**只在这里**——见模块文档「非 Send 的 mpv 引擎放哪」。
    static RUNTIMES: RefCell<HashMap<u64, VideoRuntime>> = RefCell::new(HashMap::new());
}

thread_local! {
    /// 活动控件状态 -> （运行时 id，是否稳定键）。PLAN-115（V-03 "会话退出后释放
    /// 播放资源"）：`RUNTIMES` 原先没有任何释放路径——每挂载一个视频控件就建一个
    /// mpv 引擎，页面切走、会话关闭后都留着。控件树状态被 iced 丢弃（卸载）时，
    /// `VideoWidgetState::drop` 据此把不再被任何活动状态引用的非稳定键运行时移除
    /// （引擎随之按正确顺序析构）；稳定键运行时按设计跨挂载共享，不在此释放。
    static STATE_BINDINGS: RefCell<HashMap<u64, (u64, bool)>> = RefCell::new(HashMap::new());
}

/// An authored session crosses view rebuilds. The program and iced state
/// both retain the lease while the next widget tree is being constructed.
#[derive(Debug)]
struct VideoRuntimeLease;

thread_local! {
    static SHARED_LEASES: RefCell<HashMap<u64, (u64, Weak<VideoRuntimeLease>)>> = RefCell::new(HashMap::new());
}

impl VideoRuntimeLease {
    fn for_key(scope: u64, id: u64) -> Rc<Self> {
        SHARED_LEASES.with(|leases| {
            let mut leases = leases.borrow_mut();
            if let Some(lease) = leases.get(&id).and_then(|(_, weak)| weak.upgrade()) {
                return lease;
            }
            let lease = Rc::new(Self);
            leases.insert(id, (scope, Rc::downgrade(&lease)));
            lease
        })
    }
}

/// The App owns the scope even during Iced's gap between discarding a tree
/// and building its replacement. Drop releases all its media sessions.
#[derive(Default)]
pub(crate) struct VideoScope(std::cell::Cell<Option<u64>>);

impl VideoScope {
    pub(crate) fn reconcile(&self, scope: u64) {
        self.0.set(Some(scope));
        release_video_leases(scope, false);
    }
}

impl Drop for VideoScope {
    fn drop(&mut self) {
        if let Some(scope) = self.0.get() {
            release_video_leases(scope, true);
        }
    }
}

fn release_video_leases(scope: u64, close: bool) {
    let _ = SHARED_LEASES.try_with(|leases| {
        let _ = RUNTIMES.try_with(|runtimes| {
            let mut runtimes = runtimes.borrow_mut();
            leases.borrow_mut().retain(|id, (owner, weak)| {
                if *owner != scope || (!close && weak.strong_count() > 0) {
                    return true;
                }
                runtimes.remove(id);
                false
            });
        });
    });
}

/// 登记一次"该控件状态绘制到了该运行时"（幂等）。
fn bind_state(state_id: u64, runtime_id: u64, stable: bool) {
    let released = STATE_BINDINGS.with(|bindings| {
        let mut bindings = bindings.borrow_mut();
        let (old_id, persistent) = bindings.insert(state_id, (runtime_id, stable))?;
        let still_used = bindings.values().any(|(id, _)| *id == old_id);
        (!persistent && !still_used).then_some(old_id)
    });
    if let Some(old_id) = released {
        RUNTIMES.with(|runtimes| {
            runtimes.borrow_mut().remove(&old_id);
        });
    }
}

/// 取（或建）某 widget 的运行时。
fn with_runtime<R>(id: u64, f: impl FnOnce(&mut VideoRuntime) -> R) -> Option<R> {
    RUNTIMES.with(|m| {
        let mut m = m.borrow_mut();
        let rt = m.entry(id).or_insert_with(|| {
            if crate::ui::sched_diag::media_diag() {
                eprintln!("[media-player] allocate runtime: {id}");
            }
            VideoRuntime::new()
        });
        Some(f(rt))
    })
}

/// 取走某 widget 挂起的上行事件（由调用方分发给应用的 handler）。
///
/// 返回空 `Vec` 表示「目前没有新事件」——**这是常态**，不是错误。
pub(crate) fn drain_events_for_source(id: u64, source: Option<&str>) -> Vec<VideoContractEvent> {
    let Some(source) = source.filter(|src| !src.is_empty()) else {
        return Vec::new();
    };
    RUNTIMES.with(|runtimes| {
        let mut runtimes = runtimes.borrow_mut();
        let Some(runtime) = runtimes.get_mut(&id) else { return Vec::new() };
        if runtime.contract.applied().src.as_deref() == Some(source) {
            std::mem::take(&mut runtime.pending)
        } else {
            Vec::new()
        }
    })
}

pub(crate) fn observation_for_source(
    id: u64,
    source: Option<&str>,
    identity: &[String; 2],
) -> Option<String> {
    RUNTIMES.with(|runtimes| {
        let runtimes = runtimes.borrow();
        let observation = runtimes.get(&id)?.observation.as_ref()?;
        if observation["source"].as_str() == source
            && observation["resourceId"].as_str() == Some(&identity[0])
            && observation["resourceRevision"].as_str() == Some(&identity[1])
        {
            Some(observation.to_string())
        } else {
            None
        }
    })
}

/// 某 widget 当前是否因缺库/初始化失败而不可用；`Some(原因)` 供上层显示降级文案。

/// 某 widget 是否已经拿到引擎（可播）。

/// 释放某 widget 的运行时（Drop 会把 mpv 按
/// 「先 render context 后 core」的正确顺序拆掉，见 T-16）。

// ───────────────────────── Program / Primitive / Pipeline ─────────────────────────

/// PLAN-115（`<video controls>`）：宿主控件条发给引擎的命令。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VideoHostCommand {
    TogglePause,
    /// 绝对位置（秒）。
    Seek(f64),
    ToggleMute,
}

/// 宿主控件条的显示快照。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct VideoSnapshot {
    pub time: f64,
    pub duration: f64,
    pub playing: bool,
    pub muted: bool,
}

/// 控件条与 GPU 准备阶段之间的通道：引擎只住在线程局部的运行时里，`prepare` 是唯一
/// 拿得到它的地方——控件条把命令放进通道，`prepare` 消费并回写快照。
#[derive(Debug, Default)]
struct VideoHostShared {
    pending: std::sync::Mutex<Vec<VideoHostCommand>>,
    snapshot: std::sync::Mutex<VideoSnapshot>,
}

#[derive(Debug, Clone, Default)]
pub struct VideoHostBridge(std::sync::Arc<VideoHostShared>);

impl VideoHostBridge {
    pub fn push(&self, command: VideoHostCommand) {
        if let Ok(mut pending) = self.0.pending.lock() {
            pending.push(command);
        }
    }

    pub fn snapshot(&self) -> VideoSnapshot {
        self.0.snapshot.lock().map(|s| *s).unwrap_or_default()
    }

    pub(crate) fn take_pending(&self) -> Vec<VideoHostCommand> {
        self.0.pending.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default()
    }

    pub(crate) fn publish(&self, snapshot: VideoSnapshot) {
        if let Ok(mut slot) = self.0.snapshot.lock() {
            *slot = snapshot;
        }
    }
}

thread_local! {
    /// 带控件的视频的宿主通道，按**稳定键**缓存（作者 `key:`，否则片源）。视图每帧
    /// 重建：通道若随帧新建，推进第 N 帧通道的命令永远等不到下一次准备（第 N+1 帧
    /// 已是另一条通道）——真实点击与脚本命令都会丢。这里保持同一个对象。
    static HOST_CHANNELS: RefCell<std::collections::BTreeMap<String, VideoHostBridge>> =
        RefCell::new(std::collections::BTreeMap::new());
}

/// 取（或建）某个键的宿主通道；顺带清掉只剩注册表自己引用的旧条目。
pub fn host_channel(key: &str) -> VideoHostBridge {
    HOST_CHANNELS.with(|channels| {
        let mut channels = channels.borrow_mut();
        channels.retain(|_, bridge| std::sync::Arc::strong_count(&bridge.0) > 1);
        channels
            .entry(key.to_string())
            .or_insert_with(VideoHostBridge::default)
            .clone()
    })
}

/// 把一条宿主命令发给一个带控件的视频通道。返回 `false` = 当前没有带控件的视频
/// （窗口脚本的 `media` 步骤用它报告"没有可操作的对象"）。
pub fn send_host_command(command: VideoHostCommand) -> bool {
    HOST_CHANNELS.with(|channels| {
        let mut channels = channels.borrow_mut();
        channels.retain(|_, bridge| std::sync::Arc::strong_count(&bridge.0) > 1);
        match channels.values().next() {
            Some(bridge) => {
                bridge.push(command);
                true
            }
            None => false,
        }
    })
}

/// `.at` 侧对 `video` 声明的受控下行 + 目标尺寸（每帧由视图构建器给出）。
#[derive(Debug, Clone, Default)]
pub struct VideoWidgetProps {
    /// 受控下行（§2.3）。
    pub down: VideoContractDown,
    /// 上屏尺寸（逻辑像素；本 widget 用物理像素近似，见 `prepare`）。
    pub width: u32,
    pub height: u32,
}

/// `video` 的 iced shader widget 程序。
#[derive(Debug)]
pub struct VideoProgram {
    props: VideoWidgetProps,
    /// 稳定运行时键（`Some` = 跨挂载共享引擎，见 [`stable_runtime_key`]；
    /// `None` = 旧行为，运行时键 = 每实例分配的 state id）。
    runtime_key: Option<u64>,
    lease: Option<Rc<VideoRuntimeLease>>,
    /// PLAN-115：`<video controls>` 的宿主通道（`None` = 无控件）。
    host: Option<VideoHostBridge>,
}

impl VideoProgram {
    pub fn new(props: VideoWidgetProps) -> Self {
        Self {
            props,
            runtime_key: None,
            lease: None,
            host: None,
        }
    }

    /// PLAN-115：挂宿主控件通道（`render_video` 在 `controls` 为真时挂）。
    pub fn with_host_bridge(mut self, host: Option<VideoHostBridge>) -> Self {
        self.host = host;
        self
    }

    /// 挂稳定运行时键（`render_video` 在解析 `key:` 属性后调用）。
    pub fn with_runtime_key(mut self, key: Option<u64>, tracked_scope: Option<u64>) -> Self {
        self.runtime_key = key;
        self.lease = tracked_scope.zip(key).map(|(scope, id)| VideoRuntimeLease::for_key(scope, id));
        self
    }

    /// 本实例的运行时键：稳定键优先，缺省回落每实例 state id。
    pub fn resolve_runtime_id(&self, state_id: u64) -> u64 {
        self.runtime_key.unwrap_or(state_id)
    }
}

/// 每个 widget 的持久状态（iced 会在 widget 生命周期内保留它）。
#[derive(Debug)]
pub struct VideoWidgetState {
    id: u64,
    lease: RefCell<Option<Rc<VideoRuntimeLease>>>,
}

impl VideoWidgetState {
    /// 本 widget 的运行时 id（PLAN-712：上行事件泵 wrapper 用它定位
    /// thread-local 运行时；与 `draw` 交给 `VideoPrimitive` 的是同一个值）。
    pub fn id(&self) -> u64 {
        self.id
    }
}

impl Default for VideoWidgetState {
    fn default() -> Self {
        Self {
            id: next_widget_id(),
            lease: RefCell::new(None),
        }
    }
}

impl Drop for VideoWidgetState {
    fn drop(&mut self) {
        // PLAN-115：控件卸载（iced 丢弃其树状态）→ 该状态对运行时的引用解除。
        let released = STATE_BINDINGS.with(|bindings| {
            let mut bindings = bindings.borrow_mut();
            let Some((runtime_id, stable)) = bindings.remove(&self.id) else {
                return None;
            };
            let still_used = bindings.values().any(|(id, _)| *id == runtime_id);
            (!stable && !still_used).then_some(runtime_id)
        });
        if let Some(runtime_id) = released {
            RUNTIMES.with(|runtimes| {
                runtimes.borrow_mut().remove(&runtime_id);
            });
        }
    }
}

impl<Message: 'static> shader::Program<Message> for VideoProgram {
    type State = VideoWidgetState;
    type Primitive = VideoPrimitive;

    fn draw(
        &self,
        state: &Self::State,
        _cursor: mouse::Cursor,
        _bounds: Rectangle,
    ) -> Self::Primitive {
        let runtime_id = self.resolve_runtime_id(state.id);
        *state.lease.borrow_mut() = self.lease.clone();
        // Legacy keys are persistent. Tracked shared keys release via their lease.
        bind_state(state.id, runtime_id, self.runtime_key.is_some());
        VideoPrimitive {
            // 稳定键优先（跨挂载共享引擎），缺省回落每实例 id（旧行为）。
            id: runtime_id,
            down: self.props.down.clone(),
            width: self.props.width,
            height: self.props.height,
            host: self.host.clone(),
        }
    }
}

/// 交给 iced 的图元：**纯数据**，故天然 `Send + Sync`。
#[derive(Debug, Clone)]
pub struct VideoPrimitive {
    id: u64,
    down: VideoContractDown,
    width: u32,
    height: u32,
    /// PLAN-115：宿主控件通道（`None` = 无控件）。
    host: Option<VideoHostBridge>,
}

impl VideoPrimitive {
    /// 这次绘制想要的目标纹理尺寸（至少 1×1，避免 0 尺寸纹理）。
    fn target_size(&self) -> (u32, u32) {
        (self.width.max(1), self.height.max(1))
    }
}

impl iced_wgpu::primitive::Primitive for VideoPrimitive {
    type Pipeline = VideoPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &iced_wgpu::wgpu::Device,
        queue: &iced_wgpu::wgpu::Queue,
        bounds: &Rectangle,
        _viewport: &Viewport,
    ) {
        // 尺寸以 bounds 为准（布局最终说了算），props 只作兜底。
        let (mut w, mut h) = self.target_size();
        if bounds.width >= 1.0 && bounds.height >= 1.0 {
            w = bounds.width.round().max(1.0) as u32;
            h = bounds.height.round().max(1.0) as u32;
        }

        // ① 驱动播放：下行同步 + 上行采集 + 渲染一帧到我们的纹理。
        //
        // 注意顺序：**先 apply/poll 再由 channel 取帧**，这样 seek/暂停这一类
        // 下行在同一帧内就生效，不会多显示一帧旧状态。
        let drained = with_runtime(self.id, |rt| {
            let Some(engine) = rt.engine.as_ref() else {
                if let Some([resource_id, resource_revision]) = &self.down.identity {
                    let source = self.down.src.as_deref().unwrap_or_default();
                    let mut observation = serde_json::json!({
                        "resourceId": resource_id,
                        "resourceRevision": resource_revision,
                        "source": source,
                        "state": "idle",
                    });
                    if !source.is_empty() {
                        observation["state"] = "unavailable".into();
                        observation["code"] = "backend_unavailable".into();
                        observation["message"] = rt.unavailable.as_deref().unwrap_or_default().into();
                    }
                    rt.observation = Some(observation);
                }
                return Vec::new();
            };
            let previous_source = rt.contract.applied().src.clone();
            let previous_identity = rt.contract.applied().identity.clone();
            let previous_generation = rt.contract.generation();
            rt.contract.apply(engine, &self.down);
            // PLAN-115：宿主控件命令——在下行之后应用，保证本帧的作者面值先落盘。
            if let Some(host) = &self.host {
                for command in host.take_pending() {
                    let result = rt.contract.host_control(engine, command);
                    if crate::ui::sched_diag::media_diag() {
                        let snapshot = rt.contract.host_snapshot(engine);
                        eprintln!(
                            "[p115 media] host command {:?} -> {:?} (time={:.2}s duration={:.2}s playing={} muted={})",
                            command, result, snapshot.time, snapshot.duration, snapshot.playing, snapshot.muted
                        );
                    }
                }
            }
            if previous_source != rt.contract.applied().src || previous_identity != rt.contract.applied().identity {
                rt.pending.clear();
                pipeline.targets.remove(&self.id);
            } else if rt.contract.applied().identity.is_some()
                && previous_generation != rt.contract.generation()
            {
                rt.pending.clear();
                pipeline.targets.remove(&self.id);
            }
            let events = rt.contract.poll(engine);
            rt.observation = rt.contract.applied().identity.as_ref().map(|_| rt.contract.observation(engine));
            if let Some(host) = &self.host {
                host.publish(rt.contract.host_snapshot(engine));
            }
            if rt.contract.applied().src.as_deref() == Some("") {
                engine.discard_frame();
                pipeline.targets.remove(&self.id);
                return Vec::new();
            }
            rt.pending.extend(events);
            // 只在这帧真有新帧可渲染时才推进（`has_new_frame` 来自
            // ADVANCED_CONTROL，是 T-15 实测的生产形状）。
            if rt.contract.applied().identity.is_some() && !rt.contract.has_current_frame_source() {
                engine.discard_frame();
                return Vec::new();
            }
            if engine.has_new_frame() {
                // PLAN-115 diagnostic (off by default): a decoded frame reached the surface.
                if crate::ui::sched_diag::media_diag() {
                    eprintln!("[p115 media] new frame presented");
                }
                let (gw, gh) = (w, h);
                pipeline.ensure_target(device, queue, self.id, gw, gh);
                if let Some(targets) = pipeline.targets.get_mut(&self.id) {
                    let gen = rt.contract.generation();
                    let seq = targets.seq;
                    // **必须先 advance**：通道内部的 `VideoLatestWins` 门只放行
                    // 与「当前登记值」完全一致的 (generation, seq)。忘了这一步的
                    // 表现是每帧都被判为过期帧（DroppedStale）→ 纹理永远停在初始
                    // 内容（全零=黑），而 mpv 那边完全正常（time-pos 在走）——
                    // T-20 实机验证时就是这么黑了 5 秒才定位到。
                    targets.channel.advance(gen, seq);
                    let out = targets
                        .channel
                        .with_frame(gen, seq, |t| engine.render_sw_frame(&t));
                    targets.seq = seq.wrapping_add(1);
                    // 失败不是常态，但也不能静默：只报第一次，避免每帧刷屏。
                    if let super::channel::FrameOutcome::RenderFailed(msg) = &out {
                        if targets.failures == 0 {
                            log::warn!("video: 上屏失败（后续相同失败不再重复报告）：{msg}");
                        }
                        targets.failures += 1;
                    }
                    targets.last_outcome = Some(out);
                }
            }
            rt.pending.clone()
        });
        let _ = drained;
    }

    fn draw(
        &self,
        pipeline: &Self::Pipeline,
        render_pass: &mut iced_wgpu::wgpu::RenderPass<'_>,
    ) -> bool {
        if self.down.src.as_deref() == Some("") {
            return false;
        }
        let Some(targets) = pipeline.targets.get(&self.id) else {
            // 还没建目标（首帧前 / 无引擎）→ 不画，让上层背景显示。
            return false;
        };
        let Some(bind_group) = targets.bind_group.as_ref() else {
            return false;
        };
        render_pass.set_pipeline(&pipeline.render_pipeline);
        render_pass.set_bind_group(0, bind_group, &[]);
        render_pass.draw(0..3, 0..1);
        true
    }
}

/// 一个 video widget 的 GPU 资源（持久纹理 + staging 环 + bind group）。
struct VideoTargets {
    size: (u32, u32),
    channel: VideoFrameChannel,
    bind_group: Option<iced_wgpu::wgpu::BindGroup>,
    /// 帧序号（配合契约的 generation 喂给 `VideoLatestWins`）。
    seq: u64,
    last_outcome: Option<super::channel::FrameOutcome>,
    /// 上屏失败计数（只报第一次，避免每帧刷屏）。
    failures: u64,
}

/// `video` 的渲染管线。iced 每种 `Primitive` 类型只建一次。
pub struct VideoPipeline {
    device: iced_wgpu::wgpu::Device,
    render_pipeline: iced_wgpu::wgpu::RenderPipeline,
    layout: iced_wgpu::wgpu::BindGroupLayout,
    sampler: iced_wgpu::wgpu::Sampler,
    targets: HashMap<u64, VideoTargets>,
    /// 只用于诊断/测试：管线建过几次目标（应等于 widget 数，不随帧数增长）。
    targets_created: u32,
}

impl VideoPipeline {
    /// 建目标（纹理 + ring + bind group）。**只在尺寸变化时重建**——
    /// 每帧重建纹理就是 T-15 认定的闪烁成因。
    fn ensure_target(
        &mut self,
        device: &iced_wgpu::wgpu::Device,
        queue: &iced_wgpu::wgpu::Queue,
        id: u64,
        width: u32,
        height: u32,
    ) {
        let need = match self.targets.get(&id) {
            Some(t) => t.size != (width, height),
            None => true,
        };
        if !need {
            return;
        }
        let channel = VideoFrameChannel::new(device, queue, width, height);
        let view = channel.view();
        let bind_group = device.create_bind_group(&iced_wgpu::wgpu::BindGroupDescriptor {
            label: Some("video widget bind group"),
            layout: &self.layout,
            entries: &[
                iced_wgpu::wgpu::BindGroupEntry {
                    binding: 0,
                    resource: iced_wgpu::wgpu::BindingResource::TextureView(view),
                },
                iced_wgpu::wgpu::BindGroupEntry {
                    binding: 1,
                    resource: iced_wgpu::wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        self.targets_created += 1;
        self.targets.insert(
            id,
            VideoTargets {
                size: (width, height),
                channel,
                bind_group: Some(bind_group),
                seq: 0,
                last_outcome: None,
                failures: 0,
            },
        );
    }

    /// 建过的目标数（诊断/测试：应等于 widget 数，**不随帧数增长**）。
    pub fn targets_created(&self) -> u32 {
        self.targets_created
    }

    /// 某 widget 最近一帧的上屏结果（诊断/测试）。
    pub fn last_outcome(&self, id: u64) -> Option<&super::channel::FrameOutcome> {
        self.targets.get(&id).and_then(|t| t.last_outcome.as_ref())
    }

    /// 某 widget 的通道统计（AC-18/AC-19 的实测来源）。
    pub fn stats(&self, id: u64) -> Option<&super::channel::FrameChannelStats> {
        self.targets.get(&id).map(|t| t.channel.stats())
    }
}

impl iced_wgpu::primitive::Pipeline for VideoPipeline {
    fn new(
        device: &iced_wgpu::wgpu::Device,
        _queue: &iced_wgpu::wgpu::Queue,
        format: iced_wgpu::wgpu::TextureFormat,
    ) -> Self {
        use iced_wgpu::wgpu;

        // 复用 T-17 的 WGSL：全屏三角形 + 强制 alpha=1（mpv 的 "rgb0" 第 4 字节是垃圾）。
        let presenter = VideoPresenter::new(device, format);
        let (render_pipeline, layout, sampler) = presenter.into_parts();
        Self {
            device: device.clone(),
            render_pipeline,
            layout,
            sampler,
            targets: HashMap::new(),
            targets_created: 0,
        }
    }
}

impl std::fmt::Debug for VideoPipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoPipeline")
            .field("targets", &self.targets.len())
            .field("targets_created", &self.targets_created)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime_without_engine() -> VideoRuntime {
        VideoRuntime {
            engine: None,
            contract: MediaContract::new(),
            unavailable: None,
            pending: Vec::new(),
                    observation: None,
        }
    }

    fn runtime_exists(id: u64) -> bool {
        RUNTIMES.with(|runtimes| runtimes.borrow().contains_key(&id))
    }

    /// PLAN-115（V-03 "会话退出后释放播放资源"）：`RUNTIMES` 原先没有任何释放路径。
    /// 控件树状态被丢弃（卸载/会话关闭）时，不再被任何活动状态引用的非稳定键运行时
    /// 必须移除（引擎随之析构）。
    #[test]
    fn plan115_dropped_widget_states_release_their_unshared_runtime() {
        RUNTIMES.with(|runtimes| runtimes.borrow_mut().clear());
        STATE_BINDINGS.with(|bindings| bindings.borrow_mut().clear());

        RUNTIMES.with(|runtimes| {
            runtimes.borrow_mut().insert(7_001, runtime_without_engine());
            runtimes.borrow_mut().insert(7_002, runtime_without_engine());
        });
        bind_state(1, 7_001, false);
        bind_state(2, 7_001, false);
        bind_state(3, 7_002, false);
        assert!(runtime_exists(7_001) && runtime_exists(7_002));

        // 仍被另一个活动状态引用：保留。
        drop(VideoWidgetState { id: 1, ..Default::default() });
        assert!(runtime_exists(7_001), "a runtime still referenced by a live state must survive");

        // 最后一个引用解除：移除。
        drop(VideoWidgetState { id: 2, ..Default::default() });
        assert!(!runtime_exists(7_001), "the last dropped state must release the runtime");

        // 从未登记过的状态：不影响任何运行时。
        drop(VideoWidgetState { id: 99, ..Default::default() });
        assert!(runtime_exists(7_002));

        drop(VideoWidgetState { id: 3, ..Default::default() });
        assert!(!runtime_exists(7_002));
    }

    /// 稳定键运行时按设计跨挂载共享，不随单个控件状态的丢弃而释放。
    #[test]
    fn plan115_stable_key_runtimes_survive_state_drops() {
        RUNTIMES.with(|runtimes| runtimes.borrow_mut().clear());
        STATE_BINDINGS.with(|bindings| bindings.borrow_mut().clear());
        RUNTIMES.with(|runtimes| {
            runtimes.borrow_mut().insert(8_001, runtime_without_engine());
        });
        bind_state(11, 8_001, true);
        drop(VideoWidgetState { id: 11, ..Default::default() });
        assert!(runtime_exists(8_001), "a stable-key runtime is shared across mounts");
    }
}
