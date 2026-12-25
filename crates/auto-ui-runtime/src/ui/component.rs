// Component abstraction - improved version aligned with Auto language

use super::view::View;
use std::fmt::Debug;

/// Core component trait - simplified and aligned with Auto's `fn on` syntax
///
/// # Example
/// ```rust
/// struct Counter { count: i64 }
///
/// #[derive(Clone)]
/// enum Msg { Inc, Dec }
///
/// impl Component for Counter {
///     type Msg = Msg;
///
///     fn on(&mut self, msg: Self::Msg) {
///         match msg {
///             Msg::Inc => self.count += 1,
///             Msg::Dec => self.count -= 1,
///         }
///     }
///
///     fn view(&self) -> View<Self::Msg> {
///         View::col()
///             .spacing(10)
///             .child(View::button("+", Msg::Inc))
///             .child(View::text(self.count.to_string()))
///             .child(View::button("-", Msg::Dec))
///     }
/// }
/// ```
pub trait Component: Sized + Debug {
    /// Message type - must be cloneable for event handling
    type Msg: Clone + Debug + 'static;

    /// Construct a Tick message from the tick interval timer.
    /// Plan 407: allows run_app to create Tick messages generically
    /// without needing to know the Msg enum's variant names.
    fn tick_msg(&self) -> Option<Self::Msg> {
        None
    }

    /// Declarative keyboard bindings emitted from AutoUI `bind` blocks.
    /// The native Rust runner uses this map together with `key_message`.
    fn key_bindings(&self) -> std::collections::HashMap<String, String> {
        std::collections::HashMap::new()
    }

    /// Resolve a normalized key into the component's typed message.
    fn key_message(&self, _key: &str) -> Option<Self::Msg> {
        None
    }

    /// A one-shot focus operation owned by the current published frame.
    fn take_focus_request(&mut self) -> Option<FocusRequest> {
        None
    }

    #[cfg(windows)]
    fn native_accessibility_enabled() -> bool {
        false
    }

    #[cfg(windows)]
    fn native_accessibility_tree(&self) -> Option<accesskit::TreeUpdate> {
        None
    }

    #[cfg(windows)]
    fn native_accessibility_message(&self, _request: accesskit::ActionRequest) -> Option<Self::Msg> {
        None
    }

    /// PLAN-060 扩展：按名字派发一条组件消息（桌面协议 `InputMsg::Action`
    /// 的 child 侧入口；默认不消费——只有动态组件实现）。
    fn dispatch_named(&mut self, _name: &str, _arg: Option<&str>) -> bool {
        if std::env::var_os("AUTO_PLAN060_DIAG").is_some() {
            eprintln!(
                "[plan060] dispatch_named DEFAULT (not implemented) name={}",
                _name
            );
        }
        false
    }

    /// Notify component when an OS file drag hovers over the window (PLAN-261 / B06).
    fn on_file_hovered(&mut self, _path: &std::path::Path) -> bool {
        false
    }

    /// Notify component when dragged files are dropped on the window (PLAN-261 / B06).
    fn on_file_dropped(&mut self, _path: &std::path::Path) -> bool {
        false
    }

    /// Notify component when a file drag leaves the window without dropping (PLAN-261 / B06).
    fn on_files_hovered_left(&mut self) -> bool {
        false
    }

    /// PLAN-006: whether generic desktop runners (`DevToolsWrapper` /
    /// `HeadlessFrameSource`) should drive `DesktopSurfaceClient` on this
    /// component. `AceNodeDesktopWindow` overrides to `false` because
    /// `NodeDesktopBridge::step` already owns the surface client.
    fn uses_generic_surface_client(&self) -> bool {
        true
    }

    fn supports_mcp_fixture(&self) -> bool {
        false
    }

    fn apply_mcp_fixture(&mut self, _payload_json: &str) -> crate::ui::mcp_server::FixtureAck {
        crate::ui::mcp_server::FixtureAck::Error {
            code: "backend_unsupported".into(),
            message: "autoui_fixture is VM-only".into(),
        }
    }

    /// Handle messages - Auto's equivalent of `fn on(ev Msg)`
    ///
    /// This is where state mutations happen based on incoming messages.
    fn on(&mut self, msg: Self::Msg);

    /// Render the view - Auto's equivalent of `fn view() View`
    ///
    /// Returns the abstract view tree that will be adapted to specific backends.
    fn view(&self) -> View<Self::Msg>;

    /// Optional periodic tick interval in milliseconds (e.g., `.Tick` handlers).
    ///
    /// Plan 365 W1 follow-up: this replaces the former `subscription()` method
    /// which leaked `iced::Subscription` into this backend-neutral trait. The
    /// iced backend reads this value and builds `iced::time::every(...)` from it;
    /// other backends ignore it. Default: no ticking.
    fn tick_interval_ms(&self) -> Option<u32> {
        None
    }

    /// Additional periodic messages for generated Rust/Iced components.
    /// Each entry is `(interval milliseconds, message)`. The primary
    /// [`Component::tick_interval_ms`] / [`Component::tick_msg`] channel keeps
    /// its historical single-timer contract; timers declared alongside a main
    /// `Tick` use this list so both can run independently.
    fn extra_timers(&self) -> Vec<(u32, Self::Msg)> {
        Vec::new()
    }

    /// PLAN-033 T-03②（D2=B）：多 timer 声明驱动的组件（VM 轨）周期泵——
    /// 到期条目逐条派发（`when` 门控在组件内求值，与 renderer 订阅轨的
    /// fire_timer 同门）。返回 true = 本拍有派发（消费端据此前进
    /// revision）。缺省 false——a2r 编译结构体沿用单通道
    /// [`Component::tick_interval_ms`]/[`Component::tick_msg`] 配方，零影响。
    fn fire_due_timers(&mut self) -> bool {
        false
    }

    /// PLAN-033 T-03③（D3）：`__desktop_cmd` 命令读走（read_state + 清空 +
    /// `'\n'` 分行——shell_client c4 语义 child 化泛化到任意投影臂）。缺省
    /// 空——无命令面的组件零实现负担。
    fn drain_desktop_commands(&mut self) -> Vec<String> {
        Vec::new()
    }

    /// PLAN-034 T-05（D3）：位图上传读走（`FrameSource::drain_bitmap_
    /// uploads` 的组件面转发点）。缺省空——无位图生产面的组件零负担；
    /// canvas 快照（VM 轨）/合成位图生产者实现。
    ///
    /// 门控对齐 `desktop_protocol` 模块自身的 `ui-iced` cfg：返回类型
    /// `BitmapUpload` 定义在该门控模块内，实现者/调用者全在门控侧；
    /// 无门控消费者（如生成的 back server，features = ui + image-pipeline）
    /// 编译本 trait 时不得牵引 iced 类型（Plan 365 `subscription()`
    /// 泄漏前科的同类收口）。（PLAN-025 期独立同修,合并取 master 注释版）
    fn drain_bitmap_uploads(&mut self) -> Vec<crate::ui::desktop_protocol::endpoint::BitmapUpload> {
        Vec::new()
    }

    /// PLAN-053 T-03：是否具备主题策略采纳能力（031 scope 在场 = 官方包
    /// `dep themes` 采纳者）。缺省 false——宿主据此决定是否向该会话推送
    /// 策略（Hello caps 门 + 旧客户端零推免未知帧）。
    fn theme_capable(&self) -> bool {
        false
    }

    /// PLAN-053 T-03：宿主主题策略快照应用（031 `set_host_theme_inputs`
    /// 端口；失败保旧由 publish 层保证）。`Err` = 具名不支持/拒绝原因
    /// （无 scope 组件恒不支持——legacy 支持面走旧 dark/light 词）。
    fn on_theme_policy(
        &mut self,
        _snap: &crate::ui::theme_policy::PolicySnapshot,
    ) -> Result<(), String> {
        Err("unsupported: 组件无主题作用域（legacy 支持面）".to_string())
    }

    /// PLAN-053 T-03：策略推送后的帧内读回 `(status, reason)`——applied/
    /// rejected 由 eval 注册表 + scope 状态判定（宿主不把发送成功当渲染
    /// 成功）。`None` = 无可读回结果。
    fn theme_policy_status(&self) -> Option<(String, String)> {
        None
    }

    /// PLAN-033 T-04：L3 v2a 快照注入（融合态 → child 状态迁移落点）——
    /// 逐字段写回 + 续接快照 revision。返回 false = 组件无状态写回路径
    ///（a2r typed 结构体缺省；消费端维持 not-yet 留痕）。
    fn apply_state_snapshot(
        &mut self,
        _revision: u64,
        _fields: &[(String, auto_val::Value)],
    ) -> bool {
        false
    }

    /// PLAN-289：虚拟桌面可见性变更通知（最小化 / 切工作区 / 全遮挡）。
    /// 返回 true = 状态改变需重绘。
    fn on_desktop_visibility(&mut self, _visible: bool) -> bool {
        false
    }

    /// PLAN-289：虚拟桌面宿主 OS DPI/缩放比变更通知。
    /// 返回 true = 状态改变需重绘。
    fn on_desktop_scale(&mut self, _scale: f32) -> bool {
        false
    }

    /// PLAN-289：虚拟桌面逻辑视口尺寸变更通知。
    /// 返回 true = 状态改变需重绘。
    fn on_desktop_viewport_size(&mut self, _width: f32, _height: f32) -> bool {
        false
    }

    /// PLAN-289：虚拟桌面原始输入拦截钩子（用于把指针/键盘/滚轮/IME 转发到
    /// 外部表面如离屏 WebView2）。返回 true = 已消费，跳过默认 Iced 事件派发。
    fn on_desktop_raw_input(
        &mut self,
        _input: &crate::ui::desktop_protocol::message::InputMsg,
    ) -> bool {
        false
    }

    /// PLAN-289：外部表面当前的 IME 请求（无 Iced text_input 聚焦时回落至此）。
    fn desktop_ime_request(&self) -> Option<crate::ui::desktop_protocol::message::ImeReq> {
        None
    }

    /// Snapshot of this component's scalar state fields, keyed by field name.
    ///
    /// Used by the rust-mode MCP `autoui_state` tool (Plan 371 Task 21): in
    /// rust mode there is no VM heap to read state from, so the DevTools layer
    /// calls this each frame and pushes the result into `SharedState.state`.
    ///
    /// The default returns an empty map -- VM mode never reads this (it reads
    /// state directly off the VM heap), so existing `impl Component for` sites
    /// are unaffected. The a2r generator overrides this per-struct to emit the
    /// scalar fields it knows about (`String`/`i32`/`bool`/`f64`/...), skipping
    /// collections and nested components.
    fn state_snapshot(&self) -> std::collections::HashMap<String, auto_val::Value> {
        std::collections::HashMap::new()
    }
}

/// A native focus effect whose frame can be replaced before Iced visits its widgets.
#[derive(Debug)]
pub struct FocusRequest {
    target: String,
    epoch: std::sync::Arc<std::sync::atomic::AtomicU64>,
    expected: u64,
    select_all: bool,
}

impl FocusRequest {
    /// Request focus on `target` while the shared frame epoch equals `expected`.
    pub fn new(
        target: String,
        epoch: std::sync::Arc<std::sync::atomic::AtomicU64>,
        expected: u64,
    ) -> Self {
        Self {
            target,
            epoch,
            expected,
            select_all: false,
        }
    }

    /// Also select all text in `target` after focusing, under the same frame epoch guard.
    pub fn with_select_all(mut self) -> Self {
        self.select_all = true;
        self
    }

    /// Whether this focus request also selects all text in the target input.
    pub fn select_all(&self) -> bool {
        self.select_all
    }

    pub fn operation<T>(self) -> impl iced::advanced::widget::Operation<T> {
        crate::ui::iced::focus_target::guarded_focus(
            iced::widget::Id::from(self.target),
            self.epoch,
            self.expected,
        )
    }

    pub fn select_all_operation<T>(&self) -> Option<impl iced::advanced::widget::Operation<T>> {
        self.select_all.then(|| {
            crate::ui::iced::focus_target::guarded_select_all(
                iced::widget::Id::from(self.target.clone()),
                std::sync::Arc::clone(&self.epoch),
                self.expected,
            )
        })
    }
}
