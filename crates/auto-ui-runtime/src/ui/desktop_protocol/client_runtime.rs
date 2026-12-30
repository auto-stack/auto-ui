// Plan 480 S1 —— 通用 client 运行时（child 进程侧；Stage 2
// `dual_mode::dual_mode_child_body` 的产品化）。
//
// 两件套：
// - [`AppProjector`]：[`DynamicComponent`] 的 AuraNode view → [`DrawList`]
//   投影器 v1.3（Plan 500 步骤 7 爬坡：§1.3.1 清单全集 + 块流布局 +
//   widget 交互区表输入闭环）。
// - [`ClientPump`] / [`run_client`]：协议主循环——握手 → Active →
//   （输入 → handler → shm 产帧 → L2 处理）；host 断连（EOF）按
//   [`ReconnectPolicy`] 等待重连（S7 弹性：VM 状态在 projector 内原地
//   保持，revision 不归零）。

use std::collections::HashMap;

use crate::ui::desktop_protocol::endpoint::{AppEndpoint, AppState, FrameSource};
use crate::ui::desktop_protocol::message::{
    ControlMsg, DrawList, DrawOp, FrameMsg, ImageFit, InputMsg, MouseButton, ProtocolMsg, Rgba8,
    WRect,
};
use crate::ui::desktop_protocol::shm::SharedFrameBuffer;
use crate::ui::desktop_protocol::transport::{self, Transport};
use auto_ui_dialect::ir::Expr;
use auto_ui_compiler::aura::{aura_events_get_base, AuraNode, AuraPropValue, AuraTextContent};

// ---------------------------------------------------------------------------
// AppProjector：AuraNode → DrawList 投影器 v1.3（Plan 500 步骤 7 爬坡）
// ---------------------------------------------------------------------------

// PLAN-679：缺省调色板 = theme 语义 token（Design 22 §3/PLAN-571 单源）。
// 历史：本块曾为硬编码暗色 RGB 常量（"深灰暗色基调"）——绕过 theme 体系,
// 与 VM iced 轨（resolve_semantic_rgb + 变体 preset 注入）同源 View 渲染出
// 两套观感（RQHost"iced 原生控件感"的根因）。现全部回退走
// `theme::resolve_semantic_rgb`（stella registry 单源，dark/accent 感知）,
// 与 VM 轨同构；语义映射逐点对表 Design 22 §3 行值。
//
// 形态注记：const → fn——theme 值是运行时态（dark_mode thread-local +
// accent 名），编译期常量承载不了。DISABLED_ALPHA 保留 const（行为系数
// 非色值）。

use crate::ui::style::theme as style_theme;
use crate::ui::style::Color;

/// 语义 token → Rgba8（resolve 失败兜底黑——registry 内建表由
/// themes_core_complete 钉死，实战不可达）。
pub(crate) fn semantic_rgb(c: Color) -> Rgba8 {
    let (r, g, b) = style_theme::resolve_semantic_rgb(&c).unwrap_or((0, 0, 0));
    Rgba8::new(r, g, b, 255)
}

/// 主题 Border 槽（resolve_border_rgb 直达——divider/边框回退同源）。
pub(crate) fn border_slot() -> Rgba8 {
    let (r, g, b) = style_theme::resolve_border_rgb();
    Rgba8::new(r, g, b, 255)
}

/// 背景 clears 色（= VM iced 窗底 `Color::Background`）。
pub(crate) fn bg() -> Rgba8 {
    semantic_rgb(Color::Background)
}
/// 按钮底色回退（无类时 = Design 22 §3 default 变体 `bg-muted`）。
pub(crate) fn button_bg() -> Rgba8 {
    semantic_rgb(Color::Muted)
}
/// 常规文本色（= `Color::OnBackground`，即 shadcn foreground）。
pub(crate) fn text_fg() -> Rgba8 {
    semantic_rgb(Color::OnBackground)
}
/// 交互填充色（slider 已填轨/progress 已填/tabs 选中/badge——iced 语义
/// = Primary accent 驱动）。
pub(crate) fn primary_fill() -> Rgba8 {
    semantic_rgb(Color::Primary)
}
/// 交互高亮面（= `Color::Accent`，PLAN-601 shadcn accent 槽——select
/// 选中项等）。
pub(crate) fn accent_fill() -> Rgba8 {
    semantic_rgb(Color::Accent)
}
/// 输入框边框色（= `resolve_border_rgb()`，§3 border-input 行）。
pub(crate) fn input_border() -> Rgba8 {
    border_slot()
}
/// placeholder 前景（= `Color::OnSurface`，shadcn muted-foreground 槽）。
pub(crate) fn placeholder_fg() -> Rgba8 {
    semantic_rgb(Color::OnSurface)
}
/// 输入框底色（§3 input 行 `bg-background`）。
pub(crate) fn input_bg() -> Rgba8 {
    semantic_rgb(Color::Background)
}
/// image 占位底色（PLAN-028 起转**降级兜底语义**：src 在场即发 Image op
/// 真图，本占位 = src 缺/空投影容差 + 宿主侧未解析降级同色）。
pub(crate) fn image_placeholder() -> Rgba8 {
    semantic_rgb(Color::Muted)
}
/// progress 轨道底（muted 槽）。
pub(crate) fn progress_track() -> Rgba8 {
    semantic_rgb(Color::Muted)
}
/// 禁用态前景（前景/底色统一乘暗系数的近似——命令差分见 form 族）。
pub(crate) const DISABLED_ALPHA: u8 = 110;

/// 页边距（根内容盒）。
pub(crate) const MARGIN: f32 = 10.0;
/// 缺省块间距（未声明 gap- 时）。
pub(crate) const GAP: f32 = 8.0;
/// 按钮几何（固定高，宽随标签 + 内边距）。
pub(crate) const BUTTON_H: f32 = 36.0;
pub(crate) const BUTTON_PAD: f32 = 16.0;
pub(crate) const BUTTON_MIN_W: f32 = 120.0;
/// 输入框几何。
const INPUT_H: f32 = 32.0;
const INPUT_PAD: f32 = 10.0;
/// 正文字号 / 行高系数。
pub(crate) const TEXT_SIZE: f32 = 16.0;
pub(crate) const LINE_H_FACTOR: f32 = 1.35;

/// 节点样式参数（`ui/style::BoxLayout` 同源 + 装饰/对齐/字体扩展）。
/// `pub(crate)`：native 投影器（`native_projector::RqProjector`）的
/// StyleClass 适配器复用同一参数面（Plan 020 T-04——typed 源直接填字段,
/// 不复刻字符串解析）。
#[derive(Default, Clone)]
pub(crate) struct NodeStyle {
    /// 盒模（p/m/gap/w/h/max_w——`ui/style::layout_extract` 同源解析）。
    pub(crate) box_layout: crate::ui::style::BoxLayout,
    /// P679-D1②：flex 伸缩因子（flex-1/flex-auto → 1.0；其余 None）——
    /// Horizontal 行的宽度份额分配消费（iced 行为对齐：flex 子级均分
    /// 扣除非伸缩子级与 gap 后的剩余宽）。Vertical 列暂不消费（登记边界）。
    pub(crate) flex: Option<f32>,
    /// PLAN-679 Phase 2：圆角半径 px（rounded-lg=8 等；RoundedFull =
    /// 9999.0 哨兵，发射端解析 min(w,h)/2）。None = 直角。
    pub(crate) radius: Option<f32>,
    /// PLAN-679 Phase 2：线性渐变（bg-gradient-to-* + from-*/to-*）——
    /// (垂直方向?, 起色, 止色)。发射端 N 条带近似（wire 无渐变 op）。
    pub(crate) grad_dir: Option<bool>,
    pub(crate) grad_from: Option<Rgba8>,
    pub(crate) grad_to: Option<Rgba8>,
    /// 背景底色（bg-*/渐变 from 端）。
    pub(crate) bg: Option<Rgba8>,
    /// 边框（border/border-<color>）。
    pub(crate) border: Option<Rgba8>,
    /// 前景文本色（text-<color>）。
    pub(crate) fg: Option<Rgba8>,
    /// 字号档（text-xs/sm/.../4xl → px）。
    pub(crate) font_size: Option<f32>,
    pub(crate) font_bold: bool,
    /// 斜体档（`italic` 类——Plan 515 G2 差分通道）。
    pub(crate) font_italic: bool,
    /// 子项居中（items-center/justify-center/mx-auto/text-center）。
    pub(crate) center_children: bool,
    /// 自身在父宽内居中（justify-center/mx-auto/self-center，不含仅对齐子项的 items-center）。
    pub(crate) self_center: bool,
    /// `flex-col-reverse`：主块自底向上（render_frame 根臂贴底消费）。
    pub(crate) col_reverse: bool,
    /// `flex-row-reverse`：主块贴右缘（render_frame 根臂贴右消费）。
    pub(crate) row_reverse: bool,
    pub(crate) justify_between: bool,
    /// 文本水平居中（text-center）。
    pub(crate) text_center: bool,
    /// PLAN-032 T-02（D3）：hidden（display:none）——native 投影器布局
    /// 单一 choke 消费（子树整体跳过零占位）。display 族类在场清位
    /// （"hidden md:flex" 响应式覆盖——见 native_projector::
    /// apply_style_class）。解释态 queue 臂 parse 不设置（I4 分表恒
    /// false，零行为差）。
    pub(crate) hidden: bool,
    /// PLAN-032 T-04（D4）：样式版 grid（display:grid/grid-cols-N/
    /// grid-rows-N）——native 投影器 layout_view_block 入口分岔消费
    ///（复用 Grid walker）。解释态 queue 臂 parse 不设置（I4 分表）。
    pub(crate) grid_cols: Option<usize>,
    pub(crate) grid_rows: Option<usize>,
    /// PLAN-032 T-05（D1 分层）：定位族。absolute = 真渲（脱离流，
    /// 覆盖序锚定父内容盒——layout_view_block 延迟放置）；offsets =
    /// top/left/right/bottom px（left/top 优先，right/bottom 按父盒
    /// 尺寸反算）；z = 同层 absolutes 相对层级（完整栈序 out of
    /// scope——I3 随注）。fixed/sticky = 降级放行（in-flow no-op 渲
    /// 染——视口锚定真渲债另立 §10-④；记档仅供防御/随注）。
    pub(crate) absolute: bool,
    pub(crate) position_degraded: bool,
    pub(crate) offset_top: Option<f32>,
    pub(crate) offset_left: Option<f32>,
    pub(crate) offset_right: Option<f32>,
    pub(crate) offset_bottom: Option<f32>,
    pub(crate) z_index: Option<i16>,
    /// PLAN-036 T-02：truncate（单行 + 溢出省略号）——native 投影器
    /// Text 发射臂真渲（measure 逐字收缩 + `…` 尾接，avail_w 内截断；
    /// 018 真渲债清偿面）。解释态 queue 臂 parse 不设置（I4 分表）。
    pub(crate) truncate: bool,
}

impl NodeStyle {
    pub(crate) fn pad_top(&self) -> f32 {
        self.box_layout.padding_top.unwrap_or(0.0)
    }
    pub(crate) fn pad_bottom(&self) -> f32 {
        self.box_layout.padding_bottom.unwrap_or(0.0)
    }
    pub(crate) fn pad_left(&self) -> f32 {
        self.box_layout.padding_left.unwrap_or(0.0)
    }
    pub(crate) fn pad_right(&self) -> f32 {
        self.box_layout.padding_right.unwrap_or(0.0)
    }
    pub(crate) fn gap(&self) -> f32 {
        self.box_layout.gap.unwrap_or(GAP)
    }
    pub(crate) fn fixed_w(&self) -> Option<f32> {
        size_to_px(self.box_layout.width)
    }
    pub(crate) fn fixed_h(&self) -> Option<f32> {
        size_to_px(self.box_layout.height)
    }
    pub(crate) fn margin_y(&self) -> f32 {
        self.box_layout.margin_top.unwrap_or(0.0)
    }
}
/// `ui/style::layout_extract` 同源：尺寸值 → px（None 透传——auto 档）。
pub(crate) fn size_to_px(v: Option<crate::ui::style::SizeValue>) -> Option<f32> {
    match v {
        Some(crate::ui::style::SizeValue::Fixed(units)) => Some(units as f32 * 4.0),
        Some(crate::ui::style::SizeValue::Pixels(px)) => Some(px),
        _ => None,
    }
}

/// 禁用态调暗（native 投影器共享——`dim_if` 同语义）。
pub(crate) fn dim_if(disabled: bool, color: Rgba8) -> Rgba8 {
    if disabled {
        Rgba8::new(color.r, color.g, color.b, color.a.min(DISABLED_ALPHA))
    } else {
        color
    }
}


/// 粗略文本测宽：全角（CJK 类）按字号计，半角按 0.6 倍。
pub(crate) fn measure_text(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|c| if is_wide(c) { size } else { size * 0.6 })
        .sum()
}

fn is_wide(c: char) -> bool {
    let u = c as u32;
    matches!(u,
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x20000..=0x3FFFD)
}

// ---------------------------------------------------------------------------
// L3 v2a 快照载荷编码（S9）
// ---------------------------------------------------------------------------

/// 快照字段值的线格式种类：1 Int / 2 Double / 3 Bool / 4 Str；其余
/// 类型 v2a 不迁移（count 类原始状态为界，见计划待澄清边界）。
pub fn encode_state_snapshot(revision: u64, fields: &[(String, auto_val::Value)]) -> Vec<u8> {
    use crate::ui::desktop_protocol::codec::{put_string, put_u32, put_u64, put_u8};
    let mut out = Vec::new();
    put_u64(&mut out, revision);
    put_u32(&mut out, fields.len() as u32);
    for (name, value) in fields {
        put_string(&mut out, name);
        match value {
            auto_val::Value::Int(i) => {
                put_u8(&mut out, 1);
                put_u64(&mut out, *i as i64 as u64);
            }
            auto_val::Value::Double(d) => {
                put_u8(&mut out, 2);
                put_u64(&mut out, d.to_bits());
            }
            auto_val::Value::Bool(b) => {
                put_u8(&mut out, 3);
                put_u8(&mut out, u8::from(*b));
            }
            auto_val::Value::Str(st) => {
                put_u8(&mut out, 4);
                put_string(&mut out, st);
            }
            auto_val::Value::String(st) => {
                put_u8(&mut out, 4);
                put_string(&mut out, st.as_str());
            }
            _ => {
                // 不可迁移字段：占位 Nil（值域外类型不静默丢失语义——
                // 记 Nil 并由调用方 read_state 校验承担）。
                put_u8(&mut out, 0);
            }
        }
    }
    out
}

/// 解码快照载荷 → (revision, 字段表)。未知种类 = Nil 占位。
pub fn decode_state_snapshot(
    payload: &[u8],
) -> Result<(u64, Vec<(String, auto_val::Value)>), String> {
    use crate::ui::desktop_protocol::codec::Reader;
    let mut r = Reader::new(payload);
    let revision = r.u64().map_err(|e| format!("{e:?}"))?;
    let count = r.u32().map_err(|e| format!("{e:?}"))?;
    let mut fields = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let name = r.string().map_err(|e| format!("{e:?}"))?;
        let kind = r.u8().map_err(|e| format!("{e:?}"))?;
        let value = match kind {
            1 => auto_val::Value::Int(r.u64().map_err(|e| format!("{e:?}"))? as i32),
            2 => {
                let bits = r.u64().map_err(|e| format!("{e:?}"))?;
                auto_val::Value::Double(f64::from_bits(bits))
            }
            3 => auto_val::Value::Bool(r.u8().map_err(|e| format!("{e:?}"))? != 0),
            4 => auto_val::Value::Str(r.string().map_err(|e| format!("{e:?}"))?.into()),
            _ => auto_val::Value::Nil,
        };
        fields.push((name, value));
    }
    Ok((revision, fields))
}

// ---------------------------------------------------------------------------
// ClientPump：协议主循环
// ---------------------------------------------------------------------------

/// child 会话的握手材料（Hello + 重连重建端点共用）。
#[derive(Debug, Clone)]
pub struct ClientConfig {
    pub app_name: String,
    pub title: String,
    pub width: f32,
    pub height: f32,
}

/// 主循环出口。
#[derive(Debug, Clone, PartialEq)]
pub enum ClientExit {
    /// L2Detach 已确认（L2Detached 发出），Standalone——状态保持在
    /// projector 内。
    L2Detached,
    /// 宿主 Close → ExitRequest → BufferRelease 生命周期走完（正常收尾）。
    Closed,
    /// host 断连且无重连策略（或重连超时）。
    HostLost,
}

/// S7 弹性重连策略：EOF 后按间隔重试连回同一 per-app 管道，预算内
/// 成功则以同一 projector（VM 状态原地）重建端点续跑。
#[derive(Debug, Clone)]
pub struct ReconnectPolicy {
    /// per-app 管道名（孵化应答 / spawn 标记注入）。
    pub pipe: String,
    /// 总预算（毫秒），超时放弃 → [`ClientExit::HostLost`]。
    pub budget_ms: u32,
    /// 重试间隔（毫秒）。
    pub interval_ms: u32,
}

/// 协议 client 的可步进泵：一个实例 = 一条 child 会话生命周期的全部
/// 状态（端点 + 共享内存段 + 重连现场）。
///
/// [`ClientPump::step`] 非阻塞处理所有已到达消息（同进程测试与桌面
/// 泵协同驱动）；[`ClientPump::run`] 是产品路径的阻塞主循环——真实
/// child 进程（`auto --autodesk-client`，S2）主线程独占运行。动态组
/// 件持 AST（Rc）非 Send，二者均不跨线程。
///
/// 会话参数 `S: FrameSource`（Plan 020 T-04）：解释态 = [`AppProjector`]
/// （缺省类型参数，既有调用点零改动）；native = [`super::native_projector::RqProjector`]
/// （a2r 编译 Component 的 queue 臂）。消息处理与 Stage 2
/// `dual_mode_child_body` 一致：Input → 端点派发（on_with_input）→ shm
/// 产帧回发；BufferAlloc → 开段 + Active 首帧；L2Detach → Standalone
/// 确认退出；host EOF → 断连（重连策略在册则原地等待重连，状态/revision
/// 不动）。
pub struct ClientPump<S: FrameSource> {
    app_end: Box<dyn Transport + Send>,
    /// None = 断连待重连（projector 已回 [`Self::projector`] 暂存）。
    endpoint: Option<AppEndpoint<S>>,
    /// PLAN-073 T-03：glyphrun 协商 opt-in（默认 true；字符串面回路显式关）。
    glyphrun_optin: bool,
    shm: Option<SharedFrameBuffer>,
    /// PLAN-034（D3）：位图段（BufferAlloc.bm 协商开段；None = 宿主
    /// v1.14 前/开段失败——位图通道缺席，帧照常）。
    bm_shm: Option<SharedFrameBuffer>,
    projector: Option<S>,
    config: ClientConfig,
    reconnect: Option<ReconnectPolicy>,
    /// 首次断连时刻（重连预算起点）。
    disconnected_at: Option<std::time::Instant>,
    /// 出口已交付（projector 已交还调用方，step 短路防二次取用）。
    spent: bool,
    /// PLAN-683（remote 模式）：v2 产线帧（DisplayList 载荷——shm 槽
    /// 载荷种类 tag 2 / 内嵌 = FrameReadyV2）。缺省 false = v1 既有行为。
    v2: bool,
    /// PLAN-062 T-04：被背压推迟的帧（槽用尽时不丢帧——credit 归还后补发，
    /// 输入/资源依赖与 revision 前进一起保留）。
    frame_pending: bool,
    /// PLAN-1445: one or more input messages were dispatched in the current
    /// drain batch and still need a single post-drain frame/bus/control flush.
    input_dirty: bool,
    // At most one lowered frame and its upload batch. While it waits for
    // bitmap credits we still handle input, ticks, close, and acknowledgments.
    bitmap_batch: std::collections::VecDeque<super::endpoint::BitmapUpload>,
    waiting_frame: Option<ProtocolMsg>,
}

/// 进程级泵起点（诊断时间戳基准）。
static PUMP_T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn t0() -> std::time::Instant {
    *PUMP_T0.get_or_init(std::time::Instant::now)
}

impl<S: FrameSource> ClientPump<S> {
    /// 建泵即发 Hello（Detached → Handshaking）。
    pub fn new(
        app_end: Box<dyn Transport + Send>,
        projector: S,
        config: ClientConfig,
        reconnect: Option<ReconnectPolicy>,
    ) -> Self {
        let mut pump = Self {
            app_end,
            endpoint: None,
            shm: None,
            bm_shm: None,
            projector: None,
            config,
            reconnect,
            disconnected_at: None,
            spent: false,
            v2: false,
            glyphrun_optin: true,
            frame_pending: false,
            input_dirty: false,
            bitmap_batch: Default::default(),
            waiting_frame: None,
        };
        pump.attach(projector);
        pump
    }

    /// PLAN-683（remote 模式）：翻 v2 产线帧（建泵后、run 前调用）。
    pub fn set_v2(&mut self, v2: bool) {
        self.v2 = v2;
    }

    /// PLAN-073 T-03：glyphrun 协商 opt-out（字符串面回路测试用——
    /// GlyphRun 是 v3 代词汇，钉字符串承载的回路显式关闭协商；Hello 若
    /// 未发则同时抑制 optional 声明）。
    pub fn set_glyphrun_optin(&mut self, on: bool) {
        self.glyphrun_optin = on;
        if let Some(app) = self.endpoint.as_mut() {
            app.set_glyphrun_optin(on);
        }
    }

    /// PLAN-062 T-05（AC-04 观测口）：在途帧数（已发未 ACK 的槽数）。
    /// 慢宿主负控用它证明队列按槽信用有界，不是无界堆积。
    pub fn frames_in_flight(&self) -> usize {
        self.endpoint
            .as_ref()
            .map(|app| app.frames_in_flight())
            .unwrap_or(0)
    }

    /// PLAN-062 T-04/T-05：本拍是否有被背压推迟、等待槽归还后补发的帧。
    /// true = 信用耗尽且**未丢帧**（下一拍重试），false = 无待发帧。
    pub fn is_frame_pending(&self) -> bool {
        self.frame_pending
    }

    /// PLAN-062（AC-03/AC-04）：宿主经 `HostCaps` 声明的能力集（未收到 = 空）。
    /// 负控用它断言“协商真的发生在线上”，而不是只在本地开关里。
    pub fn peer_caps(&self) -> crate::ui::desktop_protocol::message::CapabilitySet {
        self.endpoint
            .as_ref()
            .map(|app| app.peer_caps.clone())
            .unwrap_or_default()
    }

    /// 以给定 projector 建端点并发 Hello（首连 / 重连共用）。
    fn attach(&mut self, projector: S) {
        let mut app = AppEndpoint::new(
            projector,
            &self.config.app_name,
            &self.config.title,
            self.config.width,
            self.config.height,
        );
        if !self.glyphrun_optin {
            app.set_glyphrun_optin(false);
        }
        let hello = match app.connect() {
            Ok(h) => h,
            Err(_) => {
                // Detached 之外 connect 才会失败——保守处理为断连现场。
                self.projector = Some(app.session);
                return;
            }
        };
        if self.app_end.send(&hello).is_err() {
            self.projector = Some(app.session);
            self.on_disconnect();
            return;
        }
        self.endpoint = Some(app);
    }

    /// 非阻塞推进一轮：处理全部已到达消息。返回 `Some((出口, projector))`
    /// = 循环到出口（所有权交还调用方，仅此一次）；`None` = 仍在运行。
    pub fn step(&mut self) -> Option<(ClientExit, S)> {
        if self.spent {
            return None;
        }
        if crate::ui::desktop_surface_client::enabled()
            && crate::ui::desktop_surface_client::stdin_closed()
        {
            return self.finish(ClientExit::Closed);
        }
        // 断连现场：先走重连，无端点可泵。
        if self.endpoint.is_none() {
            return self.try_reconnect();
        }
        let mut pending_move: Option<ProtocolMsg> = None;
        loop {
            match self.app_end.try_recv() {
                Some(Ok(msg)) => {
                    if matches!(msg, ProtocolMsg::Input(InputMsg::PointerMoved { .. })) {
                        pending_move = Some(msg);
                        continue;
                    }
                    if let Some(mv) = pending_move.take() {
                        if let Some(done) = self.dispatch(mv) {
                            return Some(done);
                        }
                    }
                    if let Some(done) = self.dispatch(msg) {
                        return Some(done);
                    }
                }
                Some(Err(_e)) => {
                    return self.on_disconnect();
                }
                None => {
                    if self.app_end.is_eof() {
                        return self.on_disconnect();
                    }
                    if let Some(mv) = pending_move.take() {
                        if let Some(done) = self.dispatch(mv) {
                            return Some(done);
                        }
                    }
                    let flushed_frame = self.flush_dirty_frame();
                    // 空拍：周期拍机会（Plan 020 T-04——native tick 源；
                    // 解释态缺省空实现零变化）。
                    self.poll_session_tick(!flushed_frame);
                    return None;
                }
            }
        }
    }

    /// 产品路径：阻塞主循环（真实 child 进程主线程）。
    ///
    /// 空闲等待用 `recv_wait` 阻塞——但 recv_wait 是**消费性弹出**，
    /// 等到的消息必须派发（不能丢弃）：此前 `let _ = recv_wait(..)` 把
    /// 握手 Welcome 弹掉，child 以 Handshaking 状态收到 BufferAlloc 被
    /// 状态机拒绝（S2 smoke 现场根因）。
    pub fn run(mut self) -> (ClientExit, S) {
        loop {
            if let Some(done) = self.step() {
                return done;
            }
            if self.endpoint.is_none() {
                // 断连重连等待：连接尝试在 step/try_reconnect 内带间隔。
                std::thread::sleep(std::time::Duration::from_millis(
                    self.reconnect
                        .as_ref()
                        .map(|p| p.interval_ms)
                        .unwrap_or(5)
                        .max(1) as u64,
                ));
                continue;
            }
            match self.app_end.recv_wait(25) {
                Some(Ok(msg)) => {
                    if let Some(done) = self.dispatch(msg) {
                        return done;
                    }
                }
                Some(Err(_codec)) => {
                    if let Some(done) = self.on_disconnect() {
                        return done;
                    }
                }
                None => {
                    if self.app_end.is_eof() {
                        if let Some(done) = self.on_disconnect() {
                            return done;
                        }
                    }
                    // recv_wait 超时空拍 → 下一轮 step 的空拍臂对账周期拍。
                }
            }
        }
    }

    /// PLAN-1445: flush deferred input/backpressure frame once per drained batch.
    /// Returns true if a frame flush was attempted (avoids redundant immediate
    /// retry inside `poll_session_tick` when backpressure keeps `frame_pending`).
    fn flush_dirty_frame(&mut self) -> bool {
        let active = self
            .endpoint
            .as_ref()
            .map(|a| a.state == AppState::Active)
            .unwrap_or(false);
        if !active || (!self.input_dirty && !self.frame_pending) {
            return false;
        }
        self.input_dirty = false;
        // PLAN-034（D3）：输入驱动的内容变化先排水位图再产帧。
        self.drain_bitmap_uploads();
        self.push_frame();
        // PLAN-033 T-03③（D3）：输入可能写命令（按钮 handler）——
        // 读走 + 上行。
        self.drain_desktop_bus();
        // PLAN-690：产帧内截获的 IME/光标下行同点读走。
        self.drain_window_controls();
        // PLAN-062（AC-03）：资源释放同批排水。
        self.drain_resource_releases();
        true
    }

    /// 周期拍对账（Plan 020 T-04）：`FrameSource::poll_tick` 每轮一调；
    /// revision 前进 = 状态变化 → 产帧同步宿主（Active 才可）。
    fn poll_session_tick(&mut self, allow_pending_retry: bool) {
        let Some(app) = self.endpoint.as_mut() else {
            return;
        };
        if app.state != AppState::Active {
            return;
        }
        let before = app.session.revision();
        app.session.poll_tick();
        let advanced = app.session.revision() != before;
        // PLAN-034（D3）：位图上传排水在产帧前（管道 FIFO——宿主先
        // BitmapReady 入缓存，后合成引用帧）。
        self.drain_bitmap_uploads();
        let pending_retry = allow_pending_retry && self.frame_pending;
        if pending_retry {
            self.push_frame_inner(false);
        } else if advanced {
            // PLAN-1445: skip sending byte-for-byte identical v2 DisplayLists on
            // idle periodic ticks (e.g. Explorer's 100ms tick_count) so rqhost
            // stays idle and responsive.
            self.push_frame_inner(true);
        }
        // PLAN-033 T-03③（D3）：timer 拍的 handler 可能写 `__desktop_cmd`
        // ——周期拍后读走上行。
        self.drain_desktop_bus();
        // PLAN-690：产帧/拍可能截获新 IME/光标态——控制下行同点读走。
        self.drain_window_controls();
        // PLAN-062（AC-03）：资源释放与本拍帧同批排水（生产端驱逐即通知宿主）。
        self.drain_resource_releases();
    }

    /// PLAN-034 T-05（D3）：位图上传排水（drain_desktop_bus 同点位）——
    /// 会话产出 [`BitmapUpload`] 批 → 写位图段槽 → BitmapReady 上行。
    /// v2 位图槽耗尽时保留当前批，收到 BitmapAck 后继续发送。
    fn drain_bitmap_uploads(&mut self) {
        let Some(app) = self.endpoint.as_mut() else {
            return;
        };
        if app.state != AppState::Active {
            return;
        }
        if !self.bitmap_batch.is_empty() {
            return;
        }
        let uploads = app.session.drain_bitmap_uploads();
        if uploads.is_empty() {
            return;
        }
        if self.bm_shm.is_none() {
            eprintln!(
                "[rq-client] bitmap upload 无段（{}/{}）——通道缺席弃置",
                uploads.len(),
                self.config.app_name
            );
            return;
        };
        self.bitmap_batch = uploads.into();
        self.flush_bitmap_batch();
    }

    fn flush_bitmap_batch(&mut self) {
        let (Some(app), Some(shm)) = (&mut self.endpoint, &self.bm_shm) else {
            return;
        };
        if app.state != AppState::Active {
            return;
        }
        while let Some(up) = self.bitmap_batch.front() {
            match app.produce_bitmap(shm, up) {
                Err(super::endpoint::ProtocolError::Backpressure { .. }) if self.v2 => return,
                Ok(msg) => {
                    let _ = self.app_end.send(&msg);
                }
                Err(e) => eprintln!(
                    "[rq-client] bitmap upload 弃置（{}）：{e:?}（v1 边界：超槽/非 Active）",
                    up.id
                ),
            }
            self.bitmap_batch.pop_front();
        }
        if let Some(frame) = self.waiting_frame.take() {
            self.send_frame(frame);
        }
    }

    /// PLAN-062（AC-03）：资源释放排水——producer 侧“最后 owner 归零”的 src
    /// 批量经线上报。仅在宿主声明 `resource/release/1` 时发送（旧宿主零未知
    /// 消息）；宿主按帧引用记账决定立即驱逐还是延后。
    fn drain_resource_releases(&mut self) {
        if self.waiting_frame.is_some() || !self.bitmap_batch.is_empty() {
            return;
        }
        let Some(app) = self.endpoint.as_mut() else {
            return;
        };
        if app.state != AppState::Active {
            return;
        }
        let supported = app.peer_caps.supports(super::message::CAP_RESOURCE_RELEASE);
        // 未协商也要排水并丢弃：否则 producer 侧释放队列在旧宿主连线上无界增长
        // （复审 F-04；旧宿主本来就不认这个 tag）。
        let srcs = app.session.drain_resource_releases();
        if srcs.is_empty() || !supported {
            return;
        }
        match app.produce_resource_release(srcs) {
            Ok(msg) => {
                let _ = self.app_end.send(&msg);
            }
            Err(e) => eprintln!(
                "[rq-client] 资源释放弃置（{}）：{e:?}",
                self.config.app_name
            ),
        }
    }

    /// PLAN-033 T-03③（D3）：`__desktop_cmd` 读走上行——输入派发与周期
    /// 拍后各读走一次（shell_client.rs:404-448 同款语义泛化到任意 VM -q
    /// client）。宿主消费 = 控制上行收件箱（DesktopBus 与既有
    /// DesktopCommand 解析互通，host.rs）。
    fn drain_desktop_bus(&mut self) {
        let (wid, records) = {
            let Some(app) = self.endpoint.as_mut() else {
                return;
            };
            if app.state != AppState::Active {
                return;
            }
            let records = app.session.drain_desktop_commands();
            if records.is_empty() {
                return;
            }
            let wid = app.wid.unwrap_or(0);
            (wid, records)
        };
        for record in records {
            let _ = self
                .app_end
                .send(&ProtocolMsg::Control(ControlMsg::DesktopBus {
                    wid,
                    record,
                }));
        }
    }

    /// PLAN-690 T-02/T-05：App 派生窗口控制上行（ImeRequest/SetCursor——
    /// headless `State::Updated` 截获产物；产帧后读走——截获发生在
    /// render 内，FIFO 序保证 daemon 见帧后见控制）。
    fn drain_window_controls(&mut self) {
        let Some(app) = self.endpoint.as_mut() else {
            return;
        };
        if app.state != AppState::Active {
            return;
        }
        let wid = app.wid.unwrap_or(0);
        let controls = app.session.drain_window_controls();
        for mut control in controls {
            // 连接级哨兵 → 真实 wid（headless 装配期不知，路由靠它）。
            if control.wid() == 0 {
                control.set_wid(wid);
            }
            let _ = self.app_end.send(&ProtocolMsg::Control(control));
        }
    }

    /// 单条消息派发；到出口时返回 `Some((出口, projector))`。
    fn dispatch(&mut self, msg: ProtocolMsg) -> Option<(ClientExit, S)> {
        match msg {
            ProtocolMsg::Input(_) => {
                let app = self.endpoint.as_mut()?;
                if app.on_message(msg).is_err() {
                    return self.on_disconnect();
                }
                // PLAN-1445: coalesce input events within a drained batch and
                // render/flush once in `step()` so double-clicks and Enter
                // are not stalled behind per-event synchronous tiny-skia renders.
                self.input_dirty = true;
                None
            }
            ProtocolMsg::Frame(FrameMsg::BufferAlloc {
                shm: ref shm_opt,
                bm: ref bm_decl,
                ..
            }) => {
                let shm_name = shm_opt.clone();
                let bm_decl = bm_decl.clone();
                let app = self.endpoint.as_mut()?;
                if app.on_message(msg).is_err() {
                    return self.on_disconnect();
                }
                if let Some(name) = shm_name {
                    match SharedFrameBuffer::open(&name, 2, 16384) {
                        Ok(segment) => self.shm = Some(segment),
                        Err(_) => return self.on_disconnect(),
                    }
                }
                // PLAN-034（D3）+ PLAN-289：位图段开段/动态扩容重开——
                // shm=None 且 bm=Some(_) 表示仅重分配位图段，不触主帧段。
                if let Some(bm) = bm_decl {
                    match SharedFrameBuffer::open(&bm.shm, bm.slots, bm.slot_size) {
                        Ok(segment) => self.bm_shm = Some(segment),
                        Err(e) => eprintln!("[rq-client] 位图段开段失败（通道降级）: {e:?}"),
                    }
                }
                // Active 首帧：让宿主握手后立刻有内容可合成，并上行 Init 期 `__desktop_cmd`（PLAN-121）。
                if app.state == AppState::Active {
                    app.clear_v2_dedup();
                    self.push_frame();
                    self.drain_desktop_bus();
                }
                None
            }
            ProtocolMsg::Control(ControlMsg::Visibility { .. } | ControlMsg::ScaleChanged { .. }) => {
                let app = self.endpoint.as_mut()?;
                let prev_rev = app.session.revision();
                if app.on_message(msg).is_err() {
                    return self.on_disconnect();
                }
                if app.state == AppState::Active && app.session.revision() != prev_rev {
                    self.push_frame();
                }
                None
            }
            // PLAN-063 T-05（V-11 根因修复，AC-02 resize 腿）：视口同步
            // 臂此前缺席——宿主 `sync_broker_client_viewport` 的
            // `FrameMsg::Resize`（采纳期 rect 缩放/桌面可用区钳制 ≠ Hello
            // 尺寸；rqhost 宿主窗 resize 同型）在泵侧被静默丢弃，子面恒
            // Hello 尺寸渲染，与宿主命中表/坐标换算错位（t2/t3/stress
            // 点击族系统性红根因）。转发端点（宽高更新 + session
            // on_control）并按新视口立即产帧（resize 中途不丢帧）。
            ProtocolMsg::Frame(FrameMsg::Resize { .. }) => {
                let app = self.endpoint.as_mut()?;
                if app.on_message(msg).is_err() {
                    return self.on_disconnect();
                }
                if app.state == AppState::Active {
                    app.clear_v2_dedup();
                    self.input_dirty = false;
                    self.push_frame();
                }
                None
            }
            ProtocolMsg::Control(ControlMsg::L2Detach { .. }) => {
                let replies = match self.endpoint.as_mut()?.on_message(msg) {
                    Ok(r) => r,
                    Err(_) => return self.on_disconnect(),
                };
                for reply in replies {
                    let _ = self.app_end.send(&reply);
                }
                self.finish(ClientExit::L2Detached)
            }
            ProtocolMsg::Control(ControlMsg::StateSnapshot { .. }) => {
                let app = self.endpoint.as_mut()?;
                if app.on_message(msg).is_err() {
                    return self.on_disconnect();
                }
                // 快照已应用：状态跳变 → 产帧同步宿主。
                if app.state == AppState::Active {
                    app.clear_v2_dedup();
                    self.input_dirty = false;
                    self.push_frame();
                }
                None
            }
            ProtocolMsg::Control(ControlMsg::Close { .. }) => {
                let replies = match self.endpoint.as_mut()?.on_message(msg) {
                    Ok(r) => r,
                    Err(_) => return self.on_disconnect(),
                };
                for reply in replies {
                    let _ = self.app_end.send(&reply);
                }
                None // 等 BufferRelease 落地（dispatch 通用臂）转 Detached。
            }
            // PLAN-053 T-03：宿主主题策略完整快照——喂 031 scope 端口 →
            // 产帧评估 → 读回 applied/rejected（具名）→ 结果帧上行。
            ProtocolMsg::Control(ControlMsg::ThemePolicyPush { revision, record }) => {
                let outcome = {
                    let app = self.endpoint.as_mut()?;
                    match crate::ui::theme_policy::PolicySnapshot::parse_record(&record) {
                        Some(snap) => app.session.on_theme_policy(&snap),
                        None => Err(format!("策略帧 record 解析失败（rev {revision}）")),
                    }
                };
                match outcome {
                    Ok(()) => {
                        // 产帧评估（publish/eval 注册表记录）后再读回状态。
                        let active = self
                            .endpoint
                            .as_ref()
                            .map(|a| a.state == AppState::Active)
                            .unwrap_or(false);
                        if active {
                            if let Some(app) = self.endpoint.as_mut() {
                                app.clear_v2_dedup();
                            }
                            self.input_dirty = false;
                            self.push_frame();
                        }
                        let readback = {
                            let app = self.endpoint.as_mut()?;
                            app.session.theme_policy_status()
                        };
                        let (status, reason) =
                            readback.unwrap_or(("pending".to_string(), String::new()));
                        let _ = self.app_end.send(&ProtocolMsg::Control(
                            ControlMsg::ThemePolicyResult {
                                revision,
                                status,
                                reason,
                            },
                        ));
                    }
                    Err(reason) => {
                        let _ = self.app_end.send(&ProtocolMsg::Control(
                            ControlMsg::ThemePolicyResult {
                                revision,
                                status: "unsupported".to_string(),
                                reason,
                            },
                        ));
                    }
                }
                None
            }
            other => {
                let app = self.endpoint.as_mut()?;
                let bitmap_ack = matches!(&other, ProtocolMsg::Frame(FrameMsg::BitmapAck { .. }));
                let result = app.on_message(other);
                let detached = matches!(&result, Ok(_) if app.state == AppState::Detached);
                if result.is_err() {
                    return self.on_disconnect();
                }
                if detached {
                    // BufferRelease 等回收确认 = Close 生命周期走完。
                    return self.finish(ClientExit::Closed);
                }
                if bitmap_ack && !self.bitmap_batch.is_empty() {
                    self.flush_bitmap_batch();
                }
                // PLAN-1445: `FrameAck` credit return leaves `self.frame_pending`
                // intact; `step()` flushes it once after draining all queued msgs.
                None
            }
        }
    }

    /// 产一帧并回发；发送失败不断连（下一轮 EOF 收敛）。PLAN-031 T-07
    /// e2e 暴露的既有缝：载荷超 shm 槽（16KiB Commands 档）时
    /// `produce_frame_shared` Err → 此前 `if let Ok` 静默弃帧 = 冻结
    /// （真实 003-converter 首帧即超）。修复 = 回退管道内联 FrameReady
    ///（v1 合法变体，宿主 ComposeFrame 臂现成）——大帧降档不丢帧，
    /// 桌面 broker / rqhost 共享路径同益。
    fn push_frame(&mut self) {
        self.push_frame_inner(false);
    }

    fn push_frame_inner(&mut self, skip_if_unchanged: bool) {
        if self.waiting_frame.is_some() || !self.bitmap_batch.is_empty() {
            self.frame_pending = true;
            return;
        }
        if self.shm.is_none() {
            return;
        }
        let Some(app) = self.endpoint.as_mut() else {
            return;
        };
        let shm = self.shm.as_ref().expect("上方已核");
        // PLAN-683（remote 模式）：v2 位分派——同 shm 槽纪律，载荷种类
        // tag 区分（宿主按槽内首字节分派）；无 shm 段回退内嵌
        //（FrameReadyV2 / FrameReady）。
        self.frame_pending = false;
        let frame = if self.v2 {
            match app.produce_frame_shared_v2_opt(shm, None, skip_if_unchanged) {
                Ok(f) => f,
                Err(super::endpoint::ProtocolError::Shm(_)) => {
                    app.produce_frame_v2_opt(None, skip_if_unchanged)
                        .ok()
                        .flatten()
                }
                Err(super::endpoint::ProtocolError::Backpressure { .. }) => {
                    // PLAN-062 T-04：槽未归还 → 保留待发状态，下一拍重试（不丢帧、
                    // 不覆盖在途槽）。
                    self.frame_pending = true;
                    None
                }
                Err(_) => None,
            }
        } else {
            match app.produce_frame_shared(shm, None) {
                Ok(f) => Some(f),
                Err(super::endpoint::ProtocolError::Shm(_)) => app.produce_frame(None).ok(),
                Err(super::endpoint::ProtocolError::Backpressure { .. }) => {
                    self.frame_pending = true;
                    None
                }
                Err(_) => None,
            }
        };
        if let Some(frame) = frame {
            // The headless renderer discovers images while lowering this very
            // frame. Send their ready messages before the referencing frame.
            if self.v2 {
                self.drain_bitmap_uploads();
            }
            if self.bitmap_batch.is_empty() {
                self.send_frame(frame);
            } else {
                self.waiting_frame = Some(frame);
            }
        }
    }

    fn send_frame(&mut self, frame: ProtocolMsg) {
        if self.app_end.send(&frame).is_ok() {
            if let ProtocolMsg::Frame(
                FrameMsg::FrameReadyShared { frame_id, slot, .. }
                | FrameMsg::FrameReadyV2 { frame_id, slot, .. },
            ) = frame
            {
                if let Some(app) = self.endpoint.as_mut() {
                    app.session.on_frame_sent(frame_id, slot);
                }
            }
        }
    }

    /// host 端消失：端点废、projector 原地暂存、旧 shm 段弃用；有重连
    /// 策略则留在重连现场（None = 仍活），否则出口 HostLost。
    fn on_disconnect(&mut self) -> Option<(ClientExit, S)> {
        if let Some(app) = self.endpoint.take() {
            self.projector = Some(app.session);
        }
        self.shm = None;
        self.bm_shm = None;
        self.waiting_frame = None;
        self.bitmap_batch.clear();
        self.frame_pending = false;
        self.input_dirty = false;
        if self.disconnected_at.is_none() {
            self.disconnected_at = Some(std::time::Instant::now());
        }
        if self.reconnect.is_some() {
            None
        } else {
            self.finish(ClientExit::HostLost)
        }
    }

    /// 重连尝试一步：预算内连回 → 重建端点（同一 projector，revision
    /// 连续）续跑；超预算 → HostLost。
    fn try_reconnect(&mut self) -> Option<(ClientExit, S)> {
        let Some(policy) = self.reconnect.clone() else {
            return self.finish(ClientExit::HostLost);
        };
        let started = self.disconnected_at.expect("on_disconnect 已记录");
        if started.elapsed() >= std::time::Duration::from_millis(policy.budget_ms as u64) {
            return self.finish(ClientExit::HostLost);
        }
        match transport::connect(&policy.pipe, policy.interval_ms.max(1)) {
            Ok(fresh) => {
                self.app_end = fresh;
                self.disconnected_at = None;
                let projector = self.projector.take().expect("断连现场必有 projector");
                self.attach(projector);
                if self.endpoint.is_none() {
                    // 重连即断（对端又没了）：下一轮 step 再入重连现场。
                    return None;
                }
                None
            }
            Err(_) => None, // 预算内未连回：保持等待，下次 step 重试。
        }
    }

    /// 会话所有权交还调用方（出口路径；出口只交付一次）。
    fn finish(&mut self, exit: ClientExit) -> Option<(ClientExit, S)> {
        self.spent = true;
        Some((exit, self.take_projector()))
    }

    /// 会话所有权交还调用方（出口路径）。
    fn take_projector(&mut self) -> S {
        if let Some(app) = self.endpoint.take() {
            self.projector = Some(app.session);
        }
        self.projector.take().expect("projector 必在端点或暂存")
    }
}

/// 泛型会话主循环（Plan 020 T-04）：[`run_client`] 的 FrameSource 泛型
/// 形——native queue 臂（[`super::native_projector::RqProjector`]）经此驱动；[`run_client`]
/// 公签名不动（解释态既有消费面零改动）。
pub fn run_client_session<S: FrameSource>(
    app_end: Box<dyn Transport + Send>,
    projector: S,
    config: ClientConfig,
    reconnect: Option<ReconnectPolicy>,
) -> (ClientExit, S) {
    ClientPump::new(app_end, projector, config, reconnect).run()
}

/// PLAN-683（remote 模式）：v2 产线帧会话（泵 v2 位开——shm 槽载荷
/// 种类 tag 2 / 内嵌 FrameReadyV2）。会话循环/重连/排水纪律与 v1
/// [`run_client_session`] 同源。
pub fn run_client_session_v2<S: FrameSource>(
    app_end: Box<dyn Transport + Send>,
    source: S,
    config: ClientConfig,
    reconnect: Option<ReconnectPolicy>,
) -> (ClientExit, S) {
    let mut pump = ClientPump::new(app_end, source, config, reconnect);
    pump.set_v2(true);
    pump.run()
}


#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn drawlist_to_text(frame: &DrawList) -> String {
        let mut out = String::new();
        match frame.clear {
            Some(c) => out.push_str(&format!("clear {},{},{},{}\n", c.r, c.g, c.b, c.a)),
            None => out.push_str("clear -\n"),
        }
        for op in &frame.ops {
            match op {
                DrawOp::Quad { rect, color } => out.push_str(&format!("quad {:.1},{:.1} {:.1}x{:.1} {},{},{},{}\n", rect.x, rect.y, rect.w, rect.h, color.r, color.g, color.b, color.a)),
                DrawOp::Text { x, y, size, line_height, color, text } => out.push_str(&format!("text {:.1},{:.1} size={:.1} lh={:.1} {},{},{},{} {:?}\n", x, y, size, line_height, color.r, color.g, color.b, color.a, text)),
                DrawOp::TextStyled { x, y, size, line_height, color, weight, italic, text } => out.push_str(&format!("text-styled {:.1},{:.1} size={:.1} lh={:.1} w={} it={} {},{},{},{} {:?}\n", x, y, size, line_height, weight, italic, color.r, color.g, color.b, color.a, text)),
                DrawOp::Scissor { rect } => out.push_str(&format!("scissor {:.1},{:.1} {:.1}x{:.1}\n", rect.x, rect.y, rect.w, rect.h)),
                DrawOp::ScissorPop => out.push_str("scissor-pop\n"),
                DrawOp::Image { rect, src, fit } => out.push_str(&format!("image {:.1},{:.1} {:.1}x{:.1} fit={} {:?}\n", rect.x, rect.y, rect.w, rect.h, fit.as_u8(), src)),
                DrawOp::QuadR { rect, color, radius } => out.push_str(&format!("quad-r {:.1},{:.1} {:.1}x{:.1} r={:.1} {},{},{},{}\n", rect.x, rect.y, rect.w, rect.h, radius, color.r, color.g, color.b, color.a)),
            }
        }
        out
    }

    use std::collections::VecDeque;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    };
    use crate::ui::desktop_protocol::codec::CodecError;
    use crate::ui::desktop_protocol::message::{DisplayList, FrameMode, HandshakeMsg, Rgba8};

    #[derive(Clone, Default)]
    struct TestPipe {
        rx: Arc<Mutex<VecDeque<ProtocolMsg>>>,
        tx: Arc<Mutex<VecDeque<ProtocolMsg>>>,
        eof: Arc<AtomicBool>,
    }

    impl TestPipe {
        fn pair() -> (Self, Self) {
            let a_to_b = Arc::new(Mutex::new(VecDeque::new()));
            let b_to_a = Arc::new(Mutex::new(VecDeque::new()));
            let eof = Arc::new(AtomicBool::new(false));
            (
                Self {
                    rx: Arc::clone(&b_to_a),
                    tx: Arc::clone(&a_to_b),
                    eof: Arc::clone(&eof),
                },
                Self {
                    rx: a_to_b,
                    tx: b_to_a,
                    eof,
                },
            )
        }

        fn push(&self, msg: ProtocolMsg) {
            self.tx.lock().unwrap().push_back(msg);
        }

        fn pop(&self) -> Option<ProtocolMsg> {
            self.rx.lock().unwrap().pop_front()
        }

        fn drain_all(&self) -> Vec<ProtocolMsg> {
            self.rx.lock().unwrap().drain(..).collect()
        }

        fn close(&self) {
            self.eof.store(true, Ordering::SeqCst);
        }
    }

    impl Transport for TestPipe {
        fn send(&mut self, msg: &ProtocolMsg) -> Result<(), transport::TransportError> {
            if self.eof.load(Ordering::SeqCst) {
                return Err(transport::TransportError::Eof);
            }
            self.tx.lock().unwrap().push_back(msg.clone());
            Ok(())
        }

        fn try_recv(&mut self) -> Option<Result<ProtocolMsg, CodecError>> {
            self.rx.lock().unwrap().pop_front().map(Ok)
        }

        fn pending(&self) -> usize {
            self.rx.lock().unwrap().len()
        }

        fn is_eof(&self) -> bool {
            self.eof.load(Ordering::SeqCst)
        }
    }

    #[derive(Default)]
    struct CountingSource {
        rev: u64,
        moves: Vec<(f32, f32)>,
        inputs: Vec<InputMsg>,
        renders: u64,
    }

    impl FrameSource for CountingSource {
        fn revision(&self) -> u64 {
            self.rev
        }

        fn render_frame(&mut self) -> DrawList {
            self.renders += 1;
            DrawList {
                clear: Some(Rgba8::new(0, 0, 0, 255)),
                ops: Vec::new(),
            }
        }

        fn render_frame_v2(&mut self) -> DisplayList {
            self.renders += 1;
            DisplayList {
                clear: Some(Rgba8::new(0, 0, 0, 255)),
                ops: Vec::new(),
            }
        }

        fn on_input(&mut self, input: &InputMsg) {
            if let InputMsg::PointerMoved { x, y, .. } = input {
                self.moves.push((*x, *y));
            }
            self.inputs.push(input.clone());
            self.rev += 1;
        }

        fn on_control(&mut self, _control: &ControlMsg) {}
    }

    fn activate_pump<S: FrameSource>(
        source: S,
        tag: &str,
    ) -> (ClientPump<S>, TestPipe, SharedFrameBuffer) {
        let shm_name = format!("plan1445-pump-{}-{tag}", std::process::id());
        let shm = SharedFrameBuffer::create(&shm_name, 2, 16384).expect("create test shm");
        let (app_end, host_end) = TestPipe::pair();
        let mut pump = ClientPump::new(
            Box::new(app_end),
            source,
            ClientConfig {
                app_name: tag.into(),
                title: tag.into(),
                width: 320.0,
                height: 200.0,
            },
            None,
        );
        pump.set_v2(true);
        // Drain Hello emitted by attach().
        assert!(matches!(host_end.pop(), Some(ProtocolMsg::Handshake(HandshakeMsg::Hello { .. }))));
        host_end.push(ProtocolMsg::Handshake(HandshakeMsg::Welcome {
            app_id: 1,
            wid: 1,
            surface: 1,
            rect: WRect {
                x: 0.0,
                y: 0.0,
                w: 320.0,
                h: 200.0,
            },
            frame_mode: FrameMode::Commands,
            extra_surfaces: Vec::new(),
        }));
        host_end.push(ProtocolMsg::Frame(FrameMsg::BufferAlloc {
            surface: 1,
            slots: 2,
            width: 320.0,
            height: 200.0,
            shm: Some(shm_name),
            bm: None,
        }));
        assert!(pump.step().is_none());
        let frames = host_end.drain_all();
        assert_eq!(frames.len(), 1, "expected exactly 1 initial frame");
        (pump, host_end, shm)
    }

    #[test]
    fn batched_pointer_moves_and_double_click_render_once() {
        let (mut pump, host, _shm) = activate_pump(CountingSource::default(), "batch-dbl");
        // Acknowledge initial frame so both slots are free.
        host.push(ProtocolMsg::Frame(FrameMsg::FrameAck {
            wid: 1,
            frame_id: 1,
            slot: 0,
        }));
        // Queue a burst of moves followed by a double-click sequence.
        for x in [10.0, 20.0, 30.0, 40.0, 50.0] {
            host.push(ProtocolMsg::Input(InputMsg::PointerMoved {
                wid: 1,
                x,
                y: 25.0,
            }));
        }
        for _ in 0..2 {
            host.push(ProtocolMsg::Input(InputMsg::PointerPressed {
                wid: 1,
                button: MouseButton::Left,
                x: 50.0,
                y: 25.0,
                modifiers: 0,
            }));
            host.push(ProtocolMsg::Input(InputMsg::PointerReleased {
                wid: 1,
                button: MouseButton::Left,
                x: 50.0,
                y: 25.0,
                modifiers: 0,
            }));
        }
        assert!(pump.step().is_none());
        let src = &pump.endpoint.as_ref().unwrap().session;
        assert_eq!(src.moves, vec![(50.0, 25.0)], "consecutive PointerMoved must coalesce");
        assert_eq!(src.inputs.len(), 5, "1 coalesced move + 4 click events");
        assert_eq!(src.renders, 2, "initial frame + exactly 1 batched frame");
        let sent = host.drain_all();
        assert_eq!(sent.len(), 1, "host must receive exactly 1 FrameReady for the batch");
    }

    #[test]
    fn headless_double_click_and_enter_trigger_on_first_step() {
        use crate::ui::desktop_protocol::headless::HeadlessFrameSource;
        use crate::ui::view::View;
        use crate::ui::Component;

        #[derive(Debug, Default)]
        struct DblEnterApp {
            dbl_count: u32,
            enter_count: u32,
        }
        #[derive(Clone, Debug)]
        enum Msg {
            Dbl,
            Enter,
        }
        impl Component for DblEnterApp {
            type Msg = Msg;
            fn on(&mut self, msg: Msg) {
                match msg {
                    Msg::Dbl => self.dbl_count += 1,
                    Msg::Enter => self.enter_count += 1,
                }
            }
            fn view(&self) -> View<Msg> {
                View::MouseArea {
                    content: Box::new(View::text(format!("{}:{}", self.dbl_count, self.enter_count))),
                    on_enter: None,
                    on_exit: None,
                    on_double_click: Some(Msg::Dbl),
                    on_click: None,
                    on_context_menu: None,
                    on_release: None,
                    on_move: None,
                    logical_extent: None,
                    style: None,
                }
            }
            fn key_message(&self, name: &str) -> Option<Msg> {
                (name == "Enter").then_some(Msg::Enter)
            }
        }

        let source = HeadlessFrameSource::new(DblEnterApp::default(), 320.0, 200.0);
        let (mut pump, host, _shm) = activate_pump(source, "headless-dbl-enter");
        // Send move burst + double-click + first Enter in one step.
        for x in [12.0, 14.0, 16.0] {
            host.push(ProtocolMsg::Input(InputMsg::PointerMoved {
                wid: 1,
                x,
                y: 12.0,
            }));
        }
        for _ in 0..2 {
            host.push(ProtocolMsg::Input(InputMsg::PointerPressed {
                wid: 1,
                button: MouseButton::Left,
                x: 16.0,
                y: 12.0,
                modifiers: 0,
            }));
            host.push(ProtocolMsg::Input(InputMsg::PointerReleased {
                wid: 1,
                button: MouseButton::Left,
                x: 16.0,
                y: 12.0,
                modifiers: 0,
            }));
        }
        assert!(pump.step().is_none());
        let app = pump.endpoint.as_ref().unwrap().session.component();
        assert_eq!(app.dbl_count, 1, "first double-click must trigger immediately");
        assert_eq!(host.drain_all().len(), 1, "double-click batch produces 1 frame");

        host.push(ProtocolMsg::Frame(FrameMsg::FrameAck {
            wid: 1,
            frame_id: 1,
            slot: 0,
        }));
        host.push(ProtocolMsg::Frame(FrameMsg::FrameAck {
            wid: 1,
            frame_id: 2,
            slot: 1,
        }));
        host.push(ProtocolMsg::Input(InputMsg::KeyPressed {
            wid: 1,
            key: 13,
            modifiers: 0,
        }));
        assert!(pump.step().is_none());
        let app = pump.endpoint.as_ref().unwrap().session.component();
        assert_eq!(app.enter_count, 1, "first Enter must trigger immediately");
        assert_eq!(host.drain_all().len(), 1, "first Enter produces 1 frame");
    }

    #[test]
    fn frame_ack_flushes_pending_frame_without_extra_input() {
        let (mut pump, host, _shm) = activate_pump(CountingSource::default(), "ack-flush");
        // Initial frame consumed slot 0 (frame_id 1). Send one input to consume slot 1 (frame_id 2).
        host.push(ProtocolMsg::Input(InputMsg::KeyPressed {
            wid: 1,
            key: 65,
            modifiers: 0,
        }));
        assert!(pump.step().is_none());
        assert_eq!(host.drain_all().len(), 1);
        assert_eq!(pump.frames_in_flight(), 2);

        // Next input hits backpressure -> frame_pending = true.
        host.push(ProtocolMsg::Input(InputMsg::KeyPressed {
            wid: 1,
            key: 66,
            modifiers: 0,
        }));
        assert!(pump.step().is_none());
        assert!(host.drain_all().is_empty());
        assert!(pump.is_frame_pending());

        // Returning one slot via FrameAck must flush immediately with NO extra input.
        host.push(ProtocolMsg::Frame(FrameMsg::FrameAck {
            wid: 1,
            frame_id: 1,
            slot: 0,
        }));
        assert!(pump.step().is_none());
        assert!(!pump.is_frame_pending());
        assert_eq!(host.drain_all().len(), 1, "FrameAck must flush deferred frame immediately");
    }

    #[test]
    fn eof_does_not_replay_pending_input_or_frame() {
        let (mut pump, host, _shm) = activate_pump(CountingSource::default(), "eof-no-replay");
        // Queue input + EOF together; EOF closes transport before flush.
        host.push(ProtocolMsg::Input(InputMsg::KeyPressed {
            wid: 1,
            key: 67,
            modifiers: 0,
        }));
        host.close();
        let done = pump.step();
        let Some((exit, src)) = done else {
            panic!("expected HostLost on EOF");
        };
        assert_eq!(exit, ClientExit::HostLost);
        assert!(!pump.is_frame_pending());
        assert!(!pump.input_dirty);
        assert_eq!(src.renders, 1, "must not render after EOF");
        assert!(host.drain_all().is_empty(), "must not send frames after EOF");
    }

    #[test]
    fn idle_poll_tick_with_identical_v2_frame_skips_send() {
        use crate::ui::desktop_protocol::message::{DisplayList, DisplayOp, Fill, Rgba8, WRect};

        struct TickSource {
            rev: u64,
            color_b: u8,
            next_tick_changes_visual: bool,
        }
        impl FrameSource for TickSource {
            fn revision(&self) -> u64 {
                self.rev
            }
            fn render_frame(&mut self) -> DrawList {
                DrawList::default()
            }
            fn render_frame_v2(&mut self) -> DisplayList {
                DisplayList {
                    ops: vec![DisplayOp::Quad {
                        rect: WRect::new(0.0, 0.0, 10.0, 10.0),
                        fill: Fill::Color(Rgba8 {
                            r: 10,
                            g: 20,
                            b: self.color_b,
                            a: 255,
                        }),
                        radius: [0.0; 4],
                        border: None,
                        shadow: None,
                    }],
                    ..DisplayList::default()
                }
            }
            fn on_input(&mut self, _input: &InputMsg) {}
            fn on_control(&mut self, _control: &ControlMsg) {}
            fn poll_tick(&mut self) {
                self.rev += 1;
                if self.next_tick_changes_visual {
                    self.color_b = self.color_b.wrapping_add(1);
                    self.next_tick_changes_visual = false;
                }
            }
        }

        let src = TickSource {
            rev: 0,
            color_b: 30,
            next_tick_changes_visual: false,
        };
        let (mut pump, host, _shm) = activate_pump(src, "v2-dedup");
        pump.set_v2(true);
        pump.endpoint.as_mut().unwrap().clear_v2_dedup();

        // (a) First v2 tick frame sends immediately.
        assert!(pump.step().is_none());
        let first = host.pop().expect("first v2 frame");
        let (first_fid, first_slot) = match first {
            ProtocolMsg::Frame(FrameMsg::FrameReadyShared { frame_id, slot, .. }) => (frame_id, slot),
            other => panic!("expected FrameReadyShared, got {other:?}"),
        };
        host.push(ProtocolMsg::Frame(FrameMsg::FrameAck {
            wid: 1,
            frame_id: first_fid,
            slot: first_slot,
        }));

        // (b) Idle poll_tick advances revision with identical DisplayList -> zero frames sent.
        assert!(pump.step().is_none());
        assert!(
            host.pop().is_none(),
            "identical idle v2 tick frame must not be sent"
        );
        assert_eq!(pump.frames_in_flight(), 1, "only the initial pre-v2 frame remains in flight");

        // (c) poll_tick with changed DisplayList -> sends immediately.
        pump.endpoint.as_mut().unwrap().session.next_tick_changes_visual = true;
        assert!(pump.step().is_none());
        assert!(
            matches!(
                host.pop(),
                Some(ProtocolMsg::Frame(FrameMsg::FrameReadyShared { .. }))
            ),
            "changed v2 tick frame must be sent immediately"
        );
    }
}
