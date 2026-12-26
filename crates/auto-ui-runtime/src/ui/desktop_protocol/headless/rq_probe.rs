//! PLAN-061 T-01: direct baseline + RQ producer timing/counting probe (test-only).
//!
//! 目的（Plan §8 T-01）：
//! 1. 全能力分母的可编译清单——[`capability_id`] 对 `View` 全变体做穷尽 match
//!    （新增变体必编译失败，等价 V-01 的“删项可检出”静态负控）。
//! 2. 旧 direct 视觉基准——经 `iced_test` headless wgpu 渲染同一 `<case>` 得
//!    PNG（默认 `-wgpu` 后缀），落盘到 `AUTO_RQ_PROBE_OUT`（计划暂存区），
//!    不入仓；同帧经 RQ 记录/降格/重放另存 `-rq` 供像素差对照。
//! 3. 最小计时/计数入口——direct 帧、RQ 产帧（build/draw/lower 合计）、编码、
//!    解码、槽复制、重放各段耗时与 wire 字节/op/资源计数，输出 JSONL
//!    （`[RQPROBE] {...}`）供聚合脚本冻结 M-01～08 口径与预算。
//!
//! 边界：offline/offscreen wgpu 代理终点，不是物理上屏；不测 FPS、不替代
//! T-03/T-04 六格驱动与真实 Host。所有数字仅来自执行记录，不预设结论。

use std::path::{Path, PathBuf};
use std::time::Instant;

use super::*;
use crate::ui::component::Component;

#[path = "rq_probe/style_class_families.rs"]
mod style_class_families;
use crate::ui::style::Style;
use crate::ui::view::{PopoverAnchor, PopoverPlacement, View};

/// 静态测试组件：view 固定（direct 与 RQ 同源语料）。
#[derive(Debug, Clone)]
struct StaticComponent {
    view: View<()>,
}

impl Component for StaticComponent {
    type Msg = ();

    fn on(&mut self, _msg: ()) {}

    fn view(&self) -> View<()> {
        self.view.clone()
    }
}

/// 探针视口（逻辑 px，与 direct/RQ 两侧同源）。
const PROBE_W: u32 = 640;
const PROBE_H: u32 = 400;
const WARMUP: usize = 3;
const SAMPLES: usize = 20;

pub(super) fn theme() -> iced::Theme {
    crate::ui::iced::renderer::shadcn_theme(crate::ui::style_iced_adapter::dark_mode())
}

pub(super) fn out_dir() -> PathBuf {
    match std::env::var_os("AUTO_RQ_PROBE_OUT") {
        Some(v) => PathBuf::from(v),
        None => std::env::temp_dir().join("rq_probe"),
    }
}

/// iced_test 模拟器的硬编码设备/逻辑像素比（iced_test simulator.rs:221
/// `scale_factor = 2.0`）。重放画布的 GlyphRun/阴影贴片按它栅格化才能与
/// 同模拟器直出金样 1:1 纹理对齐（PLAN-073 T-03 A2/A3）。
pub(super) const SIMULATOR_SCALE: f32 = 2.0;

// ---------------------------------------------------------------------------
// 1. 全能力分母（穷尽 match = 编译期完整性；ID 稳定可引用）
// ---------------------------------------------------------------------------

/// 返回能力的稳定 ID（族.名）。穷尽 match：删/漏一条臂即编译失败。
fn capability_id(v: &View<()>) -> &'static str {
    use View::*;
    match v {
        Empty => "cap.view.empty",
        AnchorSlot { .. } => "cap.view.anchor_slot",
        ScrollAnchorMark { .. } => "cap.view.scroll_anchor_mark",
        FocusTarget { .. } => "cap.view.focus_target",
        // PLAN-126 T-03：虚拟列表屏外占位与构建带标记（能力分母同步）。
        SpacePx { .. } => "cap.view.space_px",
        VirtualMark { .. } => "cap.view.virtual_mark",
        SelectionScope { .. } => "cap.view.selection_scope",
        Text { .. } => "cap.view.text",
        Rich { .. } => "cap.view.rich",
        Button { .. } => "cap.view.button",
        Row { .. } => "cap.view.row",
        Column { .. } => "cap.view.column",
        Input { .. } => "cap.view.input",
        Textarea { .. } => "cap.view.textarea",
        CodeEditor { .. } => "cap.view.code_editor",
        Terminal { .. } => "cap.view.terminal",
        AutodownEditor { .. } => "cap.view.autodown_editor",
        Checkbox { .. } => "cap.view.checkbox",
        Custom { .. } => "cap.view.custom",
        ManagedScrollContent { .. } => "cap.view.managed_scroll_content",
        Container { .. } => "cap.view.container",
        Scrollable { .. } => "cap.view.scrollable",
        Radio { .. } => "cap.view.radio",
        Select { .. } => "cap.view.select",
        List { .. } => "cap.view.list",
        Table { .. } => "cap.view.table",
        Slider { .. } => "cap.view.slider",
        ProgressBar { .. } => "cap.view.progress_bar",
        Accordion { .. } => "cap.view.accordion",
        Sidebar { .. } => "cap.view.sidebar",
        Tabs { .. } => "cap.view.tabs",
        NavigationRail { .. } => "cap.view.navigation_rail",
        Image { .. } => "cap.view.image",
        ImageSurface { .. } => "cap.view.image_surface",
        Video { .. } => "cap.view.video",
        WindowThumbnail { .. } => "cap.view.window_thumbnail",
        WorkspacePreview { .. } => "cap.view.workspace_preview",
        RemoteFrame { .. } => "cap.view.remote_frame",
        Grid { .. } => "cap.view.grid",
        Overlay { .. } => "cap.view.overlay",
        Popover { .. } => "cap.view.popover",
        MouseArea { .. } => "cap.view.mouse_area",
        Canvas { .. } => "cap.view.canvas",
    }
}

/// 分母：40 个 View 变体 + 平台服务/生成器入口（由 T-01 静态清单登记）。
const ALL_VIEW_CAPABILITY_IDS: [&str; 40] = [
    "cap.view.empty",
    "cap.view.anchor_slot",
    "cap.view.scroll_anchor_mark",
    "cap.view.focus_target",
    "cap.view.text",
    "cap.view.rich",
    "cap.view.button",
    "cap.view.row",
    "cap.view.column",
    "cap.view.input",
    "cap.view.textarea",
    "cap.view.code_editor",
    "cap.view.terminal",
    "cap.view.autodown_editor",
    "cap.view.checkbox",
    "cap.view.custom",
    "cap.view.managed_scroll_content",
    "cap.view.container",
    "cap.view.scrollable",
    "cap.view.radio",
    "cap.view.select",
    "cap.view.list",
    "cap.view.table",
    "cap.view.slider",
    "cap.view.progress_bar",
    "cap.view.accordion",
    "cap.view.sidebar",
    "cap.view.tabs",
    "cap.view.navigation_rail",
    "cap.view.image",
    "cap.view.image_surface",
    "cap.view.video",
    "cap.view.window_thumbnail",
    "cap.view.workspace_preview",
    "cap.view.remote_frame",
    "cap.view.grid",
    "cap.view.overlay",
    "cap.view.popover",
    "cap.view.mouse_area",
    "cap.view.canvas",
];

// ---------------------------------------------------------------------------
// 2. 语料（direct 与 RQ 同源；未构造项在报告里具名记缺口）
// ---------------------------------------------------------------------------

struct Case {
    id: &'static str,
    view: View<()>,
    /// 构造/运行条件说明（"ready" = 直接在两侧渲染）。
    note: &'static str,
}

fn styled_text(content: &str, style: &str) -> View<()> {
    View::Text {
        content: content.to_string(),
        style: Style::parse(style).ok(),
        selectable: false,
    }
}

fn corpus() -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();

    // 40 个 View 变体的分母补齐（V-01 逐项读数要求每个能力 ID 至少一例；
    // 缺例不能静默删分母，故 empty/column 这两条在此显式构造）。
    cases.push(Case {
        id: "empty",
        view: View::Empty,
        note: "ready（空占位——宿主底色，不画任何 op）",
    });
    cases.push(Case {
        id: "column_stack",
        view: View::col()
            .spacing(6)
            .child(View::text("列一"))
            .child(View::text("列二"))
            .build(),
        note: "ready",
    });

    cases.push(Case {
        id: "text_plain",
        view: View::text("Hello AutoUI"),
        note: "ready",
    });
    cases.push(Case {
        id: "text_cjk",
        view: View::text("中文路径客户数据库混排 ABC"),
        note: "ready",
    });
    cases.push(Case {
        id: "text_gradient_row",
        view: View::row()
            .spacing(8)
            .child(styled_text("A", "text-2xl font-bold"))
            .child(styled_text("B", "text-red-500"))
            .build(),
        note: "ready",
    });
    cases.push(Case {
        id: "rich_spans",
        view: View::Rich {
            spans: vec![
                crate::ui::view::RichSpanView {
                    content: "富文本".to_string(),
                    style: Style::parse("font-bold").ok(),
                    link: None,
                },
                crate::ui::view::RichSpanView {
                    content: " inline 混排".to_string(),
                    style: None,
                    link: None,
                },
            ],
            style: Style::parse("text-base").ok(),
            on_selection: None,
            on_link: None,
        },
        note: "ready",
    });
    cases.push(Case {
        id: "button",
        view: View::Button {
            keyboard: None,
            label: "保存".to_string(),
            onclick: (),
            style: Style::parse("px-4 py-2 rounded bg-blue-500 text-white").ok(),
            on_right_click: None,
            content: None,
            disabled: false,
        },
        note: "ready",
    });
    cases.push(Case {
        id: "checkbox",
        view: View::checkbox(true, "启用"),
        note: "ready",
    });
    cases.push(Case {
        id: "radio",
        view: View::radio(true, "选项"),
        note: "ready",
    });
    cases.push(Case {
        id: "select",
        view: View::select(vec!["A".into(), "B".into(), "C".into()]),
        note: "ready",
    });
    cases.push(Case {
        id: "input_cjk",
        view: View::input("输入中文").value("已输入值").build(),
        note: "ready",
    });
    cases.push(Case {
        id: "textarea",
        view: View::textarea("多行").value("第一行\n第二行").build(),
        note: "ready",
    });
    cases.push(Case {
        id: "code_editor_rust",
        view: View::code_editor("probe-code")
            .value("fn main() {\n    println!(\"你好\");\n}")
            .lang("rust")
            .build(),
        note: "ready",
    });
    cases.push(Case {
        id: "grid_2col",
        view: View::grid()
            .cols(2)
            .spacing(8)
            .child(View::text("g1"))
            .child(View::text("g2"))
            .build(),
        note: "ready",
    });
    cases.push(Case {
        id: "container_gradient_radius",
        view: View::container(View::text("渐变圆角"))
            .style("p-4 rounded-xl bg-gradient-to-r from-blue-500 to-red-500")
            .build(),
        note: "ready",
    });
    cases.push(Case {
        id: "container_shadow_border",
        view: View::container(View::text("阴影边框"))
            .style("p-4 rounded-lg bg-white border border-red-500 shadow-lg")
            .build(),
        note: "ready",
    });
    cases.push(Case {
        id: "scrollable_column",
        view: View::Scrollable {
            child: Box::new(
                View::col()
                    .spacing(4)
                    .child(View::text("row-1"))
                    .child(View::text("row-2"))
                    .child(View::text("row-3"))
                    .build(),
            ),
            width: None,
            height: Some(120),
            style: Style::parse("w-full").ok(),
            auto_scroll: false,
            offset: Some((0.0, 0.0)),
            on_scroll: None,
            axes: crate::ui::scroll::ScrollAxes::Y,
            scrollbar_policy: crate::ui::scroll::ScrollbarPolicy::Auto,
            controller: None,
            measure_key: None,
        },
        note: "ready",
    });
    cases.push(Case {
        id: "overlay_stack",
        view: View::Overlay {
            base: Box::new(View::text("底层")),
            content: Box::new(View::text("浮层")),
            position: crate::ui::view::OverlayPosition {
                top: None,
                right: None,
                bottom: None,
                left: None,
            },
        },
        note: "ready",
    });
    cases.push(Case {
        id: "popover_open",
        view: View::Popover {
            anchor: PopoverAnchor::Point { x: 16.0, y: 16.0 },
            content: Box::new(View::text("弹层内容")),
            placement: PopoverPlacement::Bottom,
            open: true,
            on_dismiss: None,
        },
        note: "ready",
    });
    cases.push(Case {
        id: "mouse_area",
        view: View::MouseArea {
            content: Box::new(View::text("hover 区")),
            on_enter: None,
            on_exit: None,
            on_double_click: None,
            on_click: None,
            on_context_menu: None,
            on_release: None,
            on_move: None,
            logical_extent: Some((200.0, 80.0)),
            style: Style::parse("bg-blue-100").ok(),
        },
        note: "ready",
    });
    cases.push(Case {
        id: "image_svg_icon",
        view: View::image("lucide:bell"),
        note: "ready（lucide 内置 svg 源）",
    });
    cases.push(Case {
        id: "slider",
        view: View::slider(0.0..=100.0, 40.0).build(),
        note: "ready",
    });
    cases.push(Case {
        id: "progress_bar",
        view: View::progress_bar(0.6),
        note: "ready",
    });
    cases.push(Case {
        id: "list",
        view: View::list(vec![View::text("l1"), View::text("l2")])
            .spacing(2)
            .build(),
        note: "ready",
    });
    cases.push(Case {
        id: "table",
        view: View::table(
            vec![View::text("H1"), View::text("H2")],
            vec![
                vec![View::text("a"), View::text("b")],
                vec![View::text("c"), View::text("d")],
            ],
        )
        .spacing(4)
        .col_spacing(8)
        .build(),
        note: "ready",
    });
    cases.push(Case {
        id: "tabs",
        view: View::tabs(vec!["一".into(), "二".into()]).build(),
        note: "ready",
    });
    cases.push(Case {
        id: "sidebar",
        view: View::sidebar(View::text("侧栏"), 160.0).build(),
        note: "ready",
    });
    cases.push(Case {
        id: "custom_unknown_widget",
        view: View::Custom {
            name: "probe-widget".to_string(),
            props: vec![("label".to_string(), "x".to_string())],
            events: Vec::new(),
            style: None,
        },
        note: "ready（未注册 factory → 防御臂）",
    });
    cases.push(Case {
        id: "canvas_scene",
        view: View::Canvas {
            scene: crate::ui::view::CanvasScene::default(),
            logical_extent: Some((320.0, 200.0)),
            clear: None,
            on_pen_start: None,
            on_pen_move: None,
            on_pen_end: None,
            on_hit: None,
            style: Style::parse("w-full h-full").ok(),
        },
        note: "ready（无 scene 数据 → 空画布）",
    });
    cases.push(Case {
        id: "terminal_grid",
        view: {
            let key = "probe-terminal";
            let lines = vec!["hello world".to_string(), "第二行 中文".to_string()];
            let core = crate::ui::terminal::terminal(key, 40, 6);
            crate::ui::terminal::terminal_feed(core, &lines);
            View::Terminal {
                key: key.to_string(),
                cols: 40,
                rows: 6,
                lines,
                scroll_offset: 0,
                preedit: None,
                on_select: None,
                on_menu: None,
                on_input: None,
                cursor_row: 0,
                cursor_col: 0,
                history: 0,
                scheme: crate::ui::terminal::TERMINAL_SCHEME_FOLLOW_THEME,
                shortcuts: Vec::new(),
                style: None,
            }
        },
        note: "ready（registry feed）",
    });
    cases.push(Case {
        id: "autodown_editor",
        view: View::AutodownEditor {
            key: "probe-autodown".to_string(),
            value: "# 标题\n\n正文段落中文。".to_string(),
            is_final: true,
            on_change: None,
            on_focus: None,
            on_link: None,
            placeholder: None,
            style: None,
        },
        note: "ready（value 差分重建）",
    });
    cases.push(Case {
        id: "anchor_slot_child",
        view: View::AnchorSlot {
            index: 0,
            child: Box::new(View::text("块锚")),
        },
        note: "ready",
    });
    cases.push(Case {
        id: "scroll_anchor_mark",
        view: View::ScrollAnchorMark {
            pane: std::sync::Arc::from("probe-pane"),
            key: std::sync::Arc::from("mark"),
            child: Box::new(View::text("锚点")),
        },
        note: "ready",
    });

    cases.push(Case {
        id: "focus_target",
        view: View::FocusTarget {
            id: "probe-focus".into(),
            activation: Some(()),
            keys: Vec::new(),
            on_focus: None,
            on_blur: None,
            child: Box::new(View::button(("Focus".into(), ()))),
        },
        note: "ready",
    });
    cases.push(Case {
        id: "video_placeholder",
        view: View::Video {
            src: "probe://missing.mp4".to_string(),
            paused: true,
            position: None,
            seek_revision: None,
            tracking: None,
            volume: 100,
            muted: false,
            rate: 1.0,
            label: "视频".to_string(),
            on_time_update: None,
            on_loaded_metadata: None,
            on_play_state: None,
            on_ended: None,
            on_media_error: None,
            media_key: None,
            style: None,
            controls: false,
        },
        note: "媒体引擎缺席 → 降级面（非真实解码帧）",
    });
    cases.push(Case {
        id: "remote_frame",
        view: View::RemoteFrame {
            url: "probe://remote".to_string(),
            style: None,
        },
        note: "无 publisher → 占位（非真实远端帧）",
    });
    cases.push(Case {
        id: "managed_scroll_content",
        view: View::ManagedScrollContent {
            key: "probe-managed-scroll".to_string(),
            logical_w: 1000.0,
            logical_h: 5000.0,
            axes: crate::ui::scroll::ScrollAxes::Y,
        },
        note: "ready（synthetic managed scroll）",
    });
    cases.push(Case {
        id: "accordion",
        view: View::accordion()
            .items(vec![
                crate::ui::view::AccordionItem::new("段一")
                    .with_children(vec![View::text("内容一")])
                    .with_expanded(true),
                crate::ui::view::AccordionItem::new("段二"),
            ])
            .build(),
        note: "ready",
    });
    cases.push(Case {
        id: "navigation_rail",
        view: View::navigation_rail()
            .items(vec![
                crate::ui::view::NavigationRailItem::new('A', "首页"),
                crate::ui::view::NavigationRailItem::new('B', "设置"),
            ])
            .build(),
        note: "ready",
    });

    // 宿主依赖变体：可在两侧渲染但不代表真实宿主内容（记录清晰限制）。
    cases.push(Case {
        id: "image_surface_uri",
        view: View::ImageSurface {
            src: "probe://missing".to_string(),
            alt: "surface".to_string(),
            width: 120,
            height: 80,
            quality: 90,
            fit: "contain".to_string(),
            zoom: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            rotation: 0,
            filter: String::new(),
            on_error: None,
            on_loaded: None,
            on_wheel: None,
            on_pan: None,
            on_double_click: None,
            style: None,
        },
        note: "宿主/媒体通道缺席 → 占位面（非真实图像内容）",
    });
    cases.push(Case {
        id: "window_thumbnail",
        view: View::WindowThumbnail {
            wid: String::new(),
            fallback_icon: String::new(),
            style: None,
        },
        note: "宿主快照缺席 → 占位（非真实缩略图）",
    });
    cases.push(Case {
        id: "workspace_preview",
        view: View::WorkspacePreview {
            ws: String::new(),
            fallback_icon: String::new(),
            style: None,
        },
        note: "宿主合成缺席 → 占位（非真实预览）",
    });

    cases
}

// ---------------------------------------------------------------------------
// 3. 计时/计数
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub(super) struct Stats {
    pub(super) n: usize,
    pub(super) p50: f64,
    pub(super) p95: f64,
    pub(super) p99: f64,
    pub(super) max: f64,
    pub(super) mean: f64,
}

pub(super) fn stats(mut xs: Vec<f64>) -> Stats {
    assert!(!xs.is_empty(), "stats requires samples");
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = xs.len();
    let pick = |q: f64| -> f64 {
        let idx = ((n as f64 - 1.0) * q).round() as usize;
        xs[idx.min(n - 1)]
    };
    Stats {
        n,
        p50: pick(0.50),
        p95: pick(0.95),
        p99: pick(0.99),
        max: *xs.last().unwrap(),
        mean: xs.iter().sum::<f64>() / n as f64,
    }
}

fn stats_json(s: Stats) -> serde_json::Value {
    serde_json::json!({
        "n": s.n, "p50": s.p50, "p95": s.p95, "p99": s.p99,
        "max": s.max, "mean": s.mean,
    })
}

pub(super) fn ms(d: std::time::Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// 两张 PNG 的像素差比例（逐通道阈值 `allowance`；尺寸不一致 = 1.0）。
///
/// PLAN-062 T-05：`rq_cells` / `rq_wire` / 逐能力面表共用同一实现——三份拷贝
/// 曾经各自演化（其中一份漏了尺寸检查），口径必须单点。
pub(super) fn pixel_diff_ratio(a: &Path, b: &Path, allowance: u8) -> f64 {
    let left = image::open(a).expect("left png").to_rgba8();
    let right = image::open(b).expect("right png").to_rgba8();
    if left.dimensions() != right.dimensions() {
        return 1.0;
    }
    let mut diff = 0usize;
    for (p, q) in left.pixels().zip(right.pixels()) {
        if (p[0] as i32 - q[0] as i32).abs() > allowance as i32
            || (p[1] as i32 - q[1] as i32).abs() > allowance as i32
            || (p[2] as i32 - q[2] as i32).abs() > allowance as i32
        {
            diff += 1;
        }
    }
    diff as f64 / (left.width() * left.height()) as f64
}

/// 像素级 AA 残差报告（PLAN-073 T-03：A2/A3/A4 的具名残差关闭依据）。
///
/// 判据（V-03「每个非 exact 有关闭依据 + 敏感负控」的可执行形态）：
/// - `flat_diff == 0`：两侧都平坦（5×5 域内通道跨度 ≤4/255）的区域无差——
///   错色/错填充/整块丢失必落此处；
/// - `edge_miss == 0`（或 `max_delta ≤ 16` 的软渐变带例外）：每个差像素
///   距任一侧的强边缘（3×3 跨度 >24/255）≤2px——纯 AA 覆盖率差的几何特征；
/// - `ink_hole_blocks == 0`：32px 块内 direct 墨量 ≥4000 而 replay <50% 的
///   「墨洞」为零——掉字负控实测 1-2 洞、合法重排 0 洞（判别整段丢失的
///   主判据；帧级 `ink_ratio` 仅记录不断言——≤2/255 的全域亮度微差会让
///   它被大面积面板色差主导，实测 code_editor 2.06 而 diff 仅 0.41%）；
/// - 列墨量轮廓无显著更优平移：`profile_peak_ratio ≥ 0.5`——整内容错位
///   负控实测 0.17；宿主重排的局部亚像素/1px 漂移实测 0.61-0.93；
/// - `edge_miss_strong ≤ 8`（幅度 >16/通道且远离任何强边缘的孤立差）：
///   隔离内容错误信号；软带（≤16/通道，如 table 条纹底色差）与贴边差
///   不计——丢失字形贴着 direct 字形边缘走，此值不涨；
/// - 平坦区差零容，**编辑器 caret 例外**：记录面聚焦态与 direct 模拟器的
///   iced 原生 caret 可见性独立（061 具名移交 UI063 的组合态家族），实测
///   单个 2×4 实心块——允许 ≤64px 的单个平坦差块（错误填充/丢失字形为
///   字形级数百 px，仍必炸）。
#[derive(Debug, Clone)]
pub(super) struct ResidualReport {
    pub diff_px: u64,
    pub ratio: f64,
    pub max_delta: u32,
    pub flat_diff: u64,
    /// 平坦差的最大连通块（caret 级瞬态 ≤64px；错误填充为数百 px）。
    pub flat_blob_max: usize,
    pub edge_miss: u64,
    /// `edge_miss` 中幅度 >16/通道的强信号子集（断言对象）。
    pub edge_miss_strong: u64,
    pub max_blob: usize,
    pub ink_ratio: f64,
    /// 32px 块级墨洞数（direct 有墨而 replay 近乎无墨——掉字信号）。
    pub ink_hole_blocks: u64,
    /// 列墨量轮廓最佳整数平移（0 = 对齐；记录用，判据看 peak_ratio）。
    pub profile_best_shift: i64,
    /// 最佳平移得分 / 0 平移得分（<0.8 = 某个非零平移显著更优 = 错位信号）。
    pub profile_peak_ratio: f64,
}

impl ResidualReport {
    pub(super) fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "diff_px": self.diff_px, "ratio": self.ratio,
            "max_delta": self.max_delta, "flat_diff": self.flat_diff,
            "flat_blob_max": self.flat_blob_max,
            "edge_miss": self.edge_miss,
            "edge_miss_strong": self.edge_miss_strong, "max_blob": self.max_blob,
            "ink_ratio": self.ink_ratio,
            "ink_hole_blocks": self.ink_hole_blocks,
            "profile_best_shift": self.profile_best_shift,
            "profile_peak_ratio": self.profile_peak_ratio,
        })
    }
}

/// 断言该行属于「具名平台 AA 残差」而非未解释差异（V-03 关闭依据）。
pub(super) fn assert_named_aa_closure(name: &str, rep: &ResidualReport, bound: f64) {
    assert!(
        rep.ratio <= bound,
        "{name} 像素差 {:.5} 超具名上界 {bound}",
        rep.ratio
    );
    assert!(
        rep.flat_diff == 0 || (rep.flat_diff <= 64 && rep.flat_blob_max <= 64),
        "{name} 平坦区差异超 caret 级瞬态容许（错色/整块丢失，非 AA 残差）：{}",
        rep.to_json()
    );
    assert!(
        rep.edge_miss_strong <= 8,
        "{name} 存在远离任何边缘的强幅度孤立差异（{}）",
        rep.to_json()
    );
    assert_eq!(
        rep.ink_hole_blocks,
        0,
        "{name} 存在块级墨洞（掉字信号）：{}",
        rep.to_json()
    );
    assert!(
        rep.profile_peak_ratio >= 0.5,
        "{name} 列墨量轮廓存在显著更优平移（错位信号）：{}",
        rep.to_json()
    );
}

/// 对 direct/replay PNG 对计算 [`ResidualReport`]。`backdrop` = 两侧共同
/// 底色（墨量参照）。
pub(super) fn analyze_residual_pair(
    a: &Path,
    b: &Path,
    backdrop: crate::ui::desktop_protocol::message::Rgba8,
) -> ResidualReport {
    let left = image::open(a).expect("left png").to_rgba8();
    let right = image::open(b).expect("right png").to_rgba8();
    assert_eq!(left.dimensions(), right.dimensions(), "对拍 PNG 尺寸不一致");
    let (w, h) = left.dimensions();
    let n = (w as usize) * (h as usize);
    let l = left.into_raw();
    let r = right.into_raw();
    let w = w as usize;
    let h = h as usize;

    let allowance = 2i32;
    let mut diff_mask = vec![false; n];
    let mut delta = vec![0u32; n];
    let mut diff_px = 0u64;
    let mut max_delta = 0u32;
    for i in 0..n {
        let (lp, rp) = (&l[i * 4..i * 4 + 3], &r[i * 4..i * 4 + 3]);
        let d = [
            (lp[0] as i32 - rp[0] as i32).abs(),
            (lp[1] as i32 - rp[1] as i32).abs(),
            (lp[2] as i32 - rp[2] as i32).abs(),
        ];
        let dm = d[0].max(d[1]).max(d[2]);
        if dm > allowance {
            diff_mask[i] = true;
            delta[i] = dm as u32;
            diff_px += 1;
            max_delta = max_delta.max(dm as u32);
        }
    }

    // 局部跨度（k 域内与中心像素的最大通道变化）——边缘/平坦掩码。
    let span = |src: &[u8], k: usize| -> Vec<u32> {
        let mut out = vec![0u32; n];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let b = &src[i * 4..i * 4 + 3];
                let mut mx = [0u32; 3];
                for dy in -(k as i64)..=(k as i64) {
                    let ny = (y as i64 + dy).clamp(0, h as i64 - 1) as usize;
                    for dx in -(k as i64)..=(k as i64) {
                        let nx = (x as i64 + dx).clamp(0, w as i64 - 1) as usize;
                        let p = &src[(ny * w + nx) * 4..(ny * w + nx) * 4 + 3];
                        for c in 0..3 {
                            mx[c] = mx[c].max((p[c] as i32 - b[c] as i32).unsigned_abs());
                        }
                    }
                }
                out[i] = *mx.iter().max().unwrap();
            }
        }
        out
    };
    let span_l1 = span(&l, 1);
    let span_r1 = span(&r, 1);
    let span_l2 = span(&l, 2);
    let span_r2 = span(&r, 2);
    let edge = |i: usize| span_l1[i] > 24 || span_r1[i] > 24;
    // edge ±2px 邻域（Chebyshev）。
    let mut near_edge = vec![false; n];
    for y in 0..h {
        for x in 0..w {
            if edge(y * w + x) {
                for dy in -2i64..=2 {
                    for dx in -2i64..=2 {
                        let ny = y as i64 + dy;
                        let nx = x as i64 + dx;
                        if ny >= 0 && ny < h as i64 && nx >= 0 && nx < w as i64 {
                            near_edge[(ny * w as i64 + nx) as usize] = true;
                        }
                    }
                }
            }
        }
    }
    let mut edge_miss = 0u64;
    let mut edge_miss_strong = 0u64;
    let mut flat_diff = 0u64;
    let mut flat_mask = vec![false; n];
    for i in 0..n {
        if diff_mask[i] {
            if !near_edge[i] {
                edge_miss += 1;
                if delta[i] > 16 {
                    edge_miss_strong += 1;
                }
            }
            if span_l2[i] <= 4 && span_r2[i] <= 4 {
                flat_diff += 1;
                flat_mask[i] = true;
            }
        }
    }

    // 最大 8 连通块遍历（漏字 = 字形大小实心块；AA 残差 = 细长条）。
    let max_blob_of = |mask: &[bool]| -> usize {
        let mut visited = vec![false; n];
        let mut max = 0usize;
        let mut stack: Vec<usize> = Vec::new();
        for start in 0..n {
            if mask[start] && !visited[start] {
                stack.clear();
                stack.push(start);
                visited[start] = true;
                let mut size = 0usize;
                while let Some(i) = stack.pop() {
                    size += 1;
                    let y = (i / w) as i64;
                    let x = (i % w) as i64;
                    for dy in -1i64..=1 {
                        for dx in -1i64..=1 {
                            let ny = y + dy;
                            let nx = x + dx;
                            if ny >= 0 && ny < h as i64 && nx >= 0 && nx < w as i64 {
                                let j = (ny * w as i64 + nx) as usize;
                                if mask[j] && !visited[j] {
                                    visited[j] = true;
                                    stack.push(j);
                                }
                            }
                        }
                    }
                }
                max = max.max(size);
            }
        }
        max
    };
    let max_blob = max_blob_of(&diff_mask);
    let flat_blob_max = max_blob_of(&flat_mask);

    // 墨量（相对共同底色）与列墨量轮廓对齐。
    let bg = [backdrop.r as i64, backdrop.g as i64, backdrop.b as i64];
    let mut ink_l = vec![0i64; w as usize];
    let mut ink_r = vec![0i64; w as usize];
    let (mut total_l, mut total_r) = (0i64, 0i64);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let (lp, rp) = (&l[i * 4..i * 4 + 3], &r[i * 4..i * 4 + 3]);
            let il: i64 = (0..3).map(|c| (lp[c] as i64 - bg[c]).abs()).sum();
            let ir: i64 = (0..3).map(|c| (rp[c] as i64 - bg[c]).abs()).sum();
            ink_l[x] += il;
            ink_r[x] += ir;
            total_l += il;
            total_r += ir;
        }
    }
    // 块级墨洞：32px 块内 direct 墨量 ≥4000 且 replay <50%（掉字信号；
    // 合法亚像素重排/AA 残差在块内收支相抵，实测 0 洞）。
    let block = 32usize;
    let mut ink_hole_blocks = 0u64;
    for by in (0..h).step_by(block) {
        for bx in (0..w).step_by(block) {
            let (mut da, mut db) = (0i64, 0i64);
            for y in by..(by + block).min(h) {
                for x in bx..(bx + block).min(w) {
                    da += ink_l[x];
                    db += ink_r[x];
                }
            }
            if da >= 4000 && db * 2 < da {
                ink_hole_blocks += 1;
            }
        }
    }
    let zero = ink_l
        .iter()
        .zip(ink_r.iter())
        .map(|(a, b)| (a - b).abs())
        .sum::<i64>();
    let mut best_shift = 0i64;
    let mut best_score = zero;
    for t in -2i64..=2 {
        if t == 0 {
            continue;
        }
        let score: i64 = (0..w)
            .map(|x| {
                let sx = (x as i64 + t).clamp(0, w as i64 - 1) as usize;
                ink_l[x] - ink_r[sx]
            })
            .map(|v| v.abs())
            .sum();
        if score < best_score {
            best_score = score;
            best_shift = t;
        }
    }

    ResidualReport {
        diff_px,
        ratio: diff_px as f64 / n as f64,
        max_delta,
        flat_diff,
        edge_miss,
        max_blob,
        flat_blob_max,
        edge_miss_strong,
        ink_ratio: total_r as f64 / total_l.max(1) as f64,
        ink_hole_blocks,
        profile_best_shift: best_shift,
        profile_peak_ratio: best_score as f64 / zero.max(1) as f64,
    }
}

/// 结构清单：按 v3/v2 原语统计（漏图在结构面即可见）。
pub(super) fn case_inventory(list: &super::super::message::DisplayList) -> serde_json::Value {
    use super::super::message::DisplayOp;
    let (mut quad, mut text, mut path, mut img, mut segments, mut clip, mut xform) =
        (0, 0, 0, 0, 0, 0, 0);
    for op in &list.ops {
        match op {
            DisplayOp::Quad { .. } => quad += 1,
            DisplayOp::TextStyled { .. } => text += 1,
            DisplayOp::Path { path: p, .. } => {
                path += 1;
                segments += p.segs.len();
            }
            DisplayOp::GlyphRun { glyphs, .. } => {
                text += 1;
                segments += glyphs.len();
            }
            DisplayOp::Image { .. } => img += 1,
            DisplayOp::Scissor { .. } | DisplayOp::ScissorPop => clip += 1,
            DisplayOp::Transform { .. } | DisplayOp::TransformPop => xform += 1,
            DisplayOp::AgeScene(_) => {}
        }
    }
    serde_json::json!({
        "ops": list.ops.len(), "quad": quad, "text": text, "path": path,
        "segments_or_glyphs": segments, "image": img, "clip": clip, "transform": xform,
        "payload_tag": list.payload_kind(),
        "capabilities": list.required_capabilities(),
    })
}

/// 直接渲染帧（offscreen wgpu 代理终点）：
/// - `startup`：Simulator 构建（含 wgpu 适配器/设备初始化 + 首次布局），
///   属冷启动量级（M-06 代理；非稳态帧成本）。
/// - `frame`：同一 Simulator 上的 snapshot（update(RedrawRequested) + draw +
///   GPU 读回）稳态 p50/p95——M-02/M-03 的帧级代理，不是物理上屏。
pub(super) fn direct_frames(view: View<()>, png: Option<&Path>) -> Result<(f64, Stats), String> {
    let t = Instant::now();
    let mut sim = iced_test::simulator::Simulator::with_size(
        iced::Settings::default(),
        iced::Size::new(PROBE_W as f32, PROBE_H as f32),
        view.into_iced(),
    );
    let startup = ms(t.elapsed());
    let mut frame_ms = Vec::new();
    for i in 0..(WARMUP + SAMPLES) {
        let t2 = Instant::now();
        let snap = sim
            .snapshot(&theme())
            .map_err(|e| format!("direct snapshot: {e}"))?;
        let frame = ms(t2.elapsed());
        if i == 0 {
            if let Some(p) = png {
                snap.matches_image(p)
                    .map_err(|e| format!("direct png: {e}"))?;
            }
        }
        if i >= WARMUP {
            frame_ms.push(frame);
        }
    }
    Ok((startup, stats(frame_ms)))
}

/// RQ 产帧 + 编码 + 解码 + 槽复制 + 重放帧（broker 同路 canvas）。
struct RqMeasure {
    ops: usize,
    text_runs: usize,
    quad_ops: usize,
    image_ops: usize,
    wire_bytes: usize,
    bitmaps: usize,
    bitmap_bytes: usize,
    observations: Vec<String>,
    produce_ms: Stats,
    lower_ms: Stats,
    encode_ms: Stats,
    decode_ms: Stats,
    copy_ms: Stats,
    replay_build_ms: f64,
    replay_frame_ms: Stats,
}

fn rq_measure(view: View<()>, png: Option<&Path>) -> Result<RqMeasure, String> {
    let mut surface =
        HeadlessSurface::new(StaticComponent { view }, PROBE_W as f32, PROBE_H as f32);
    let mut produce = Vec::new();
    let mut lower = Vec::new();
    let mut encode = Vec::new();
    let mut decode = Vec::new();
    let mut copy = Vec::new();
    let mut replay_build: Option<f64> = None;
    let mut replay_frame = Vec::new();
    let mut replay_sim: Option<
        iced_test::simulator::Simulator<'_, (), iced::Theme, iced::Renderer>,
    > = None;
    let mut ops = 0usize;
    let mut text_runs = 0usize;
    let mut quad_ops = 0usize;
    let mut image_ops = 0usize;
    let mut wire_bytes = 0usize;
    let mut bitmaps = 0usize;
    let mut bitmap_bytes = 0usize;
    let mut observations: Vec<String> = Vec::new();

    for i in 0..(WARMUP + SAMPLES) {
        let t = Instant::now();
        let layers = surface.drive_and_draw();
        let produce_d = t.elapsed();

        let t = Instant::now();
        let mut obs: Vec<String> = Vec::new();
        let mut bms: Vec<super::super::endpoint::BitmapUpload> = Vec::new();
        let mut cache = ResourceCache::default();
        let list = lower_layers_v2(
            &layers, &mut obs, &mut cache, &mut bms, false, false, 2.0, 2.0,
        );
        let lower_d = t.elapsed();

        let t = Instant::now();
        let mut bytes = Vec::new();
        list.encode(&mut bytes);
        let encode_d = t.elapsed();

        let t = Instant::now();
        let mut reader = super::super::codec::Reader::new(&bytes);
        let decoded = super::super::message::DisplayList::decode(&mut reader)
            .map_err(|e| format!("decode: {e:?}"))?;
        let decode_d = t.elapsed();

        // 槽复制：与 `SharedFrameBuffer::write_slot` 同量级（payload memcpy）。
        let t = Instant::now();
        let mut slot = vec![0u8; bytes.len()];
        slot.copy_from_slice(&bytes);
        let copy_d = t.elapsed();
        std::hint::black_box(&slot);

        // 重放：broker 同路 canvas。首个解码帧建一次 Simulator（含设备初始化），
        // 其余帧复用同一设备做稳态 snapshot（每帧重建元素属 rq_view 生产形态，
        // 此处设备复用只影响测点划分，见报告口径说明）。
        if replay_sim.is_none() {
            let t = Instant::now();
            // 对照口径：重放去掉 wire 自带 clear（本机 direct 基准用主题底色），
            // 保证两侧背景同源；clear 色差本身单列为保真发现（见报告）。
            let mut replay_list = decoded.clone();
            replay_list.clear = None;
            replay_sim = Some(iced_test::simulator::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(PROBE_W as f32, PROBE_H as f32),
                crate::ui::iced::broker_surface::displaylist_element::<()>(
                    &replay_list,
                    super::rq_probe::SIMULATOR_SCALE,
                ),
            ));
            replay_build = Some(ms(t.elapsed()));
        }
        let sim = replay_sim.as_mut().expect("replay simulator");
        let t = Instant::now();
        let snap = sim
            .snapshot(&theme())
            .map_err(|e| format!("rq snapshot: {e}"))?;
        let rf = ms(t.elapsed());

        if i == 0 {
            if let Some(p) = png {
                snap.matches_image(p).map_err(|e| format!("rq png: {e}"))?;
            }
            observations = obs.clone();
            bitmaps = bms.len();
            bitmap_bytes = bms.iter().map(|b| b.rgba.len()).sum();
        }
        if i >= WARMUP {
            produce.push(ms(produce_d));
            lower.push(ms(lower_d));
            encode.push(ms(encode_d));
            decode.push(ms(decode_d));
            copy.push(ms(copy_d));

            replay_frame.push(rf);
            ops = decoded.ops.len();
            text_runs = decoded
                .ops
                .iter()
                .filter(|o| matches!(o, super::super::message::DisplayOp::TextStyled { .. }))
                .count();
            quad_ops = decoded
                .ops
                .iter()
                .filter(|o| matches!(o, super::super::message::DisplayOp::Quad { .. }))
                .count();
            image_ops = decoded
                .ops
                .iter()
                .filter(|o| matches!(o, super::super::message::DisplayOp::Image { .. }))
                .count();
            wire_bytes = bytes.len();
        }
    }

    Ok(RqMeasure {
        ops,
        text_runs,
        quad_ops,
        image_ops,
        wire_bytes,
        bitmaps,
        bitmap_bytes,
        observations,
        produce_ms: stats(produce),
        lower_ms: stats(lower),
        encode_ms: stats(encode),
        decode_ms: stats(decode),
        copy_ms: stats(copy),
        replay_build_ms: replay_build.unwrap_or(0.0),
        replay_frame_ms: stats(replay_frame),
    })
}

fn json_case(id: &str, mode: &str, extra: &str) -> String {
    format!("[RQPROBE] {{\"case\":\"{id}\",\"mode\":\"{mode}\"{extra}}}")
}

// ---------------------------------------------------------------------------
// 4. 测试入口（T-01 基线 + 计数；串行执行，不并发争用 GPU）
// ---------------------------------------------------------------------------

#[test]
fn rq_probe_t01_capability_denominator_is_complete() {
    let cases = corpus();
    let ids: Vec<&str> = cases.iter().map(|c| c.id).collect();
    assert_eq!(
        ids.len(),
        ids.iter().collect::<std::collections::BTreeSet<_>>().len(),
        "corpus ids 必须唯一"
    );
    // 全部语料可达能力 ID（穷尽 match 的编译期完整性由函数本体保证）。
    for c in &cases {
        let id = capability_id(&c.view);
        assert!(id.starts_with("cap.view."), "非法能力 ID: {id}");
        assert!(
            ALL_VIEW_CAPABILITY_IDS.contains(&id),
            "能力 {id} 未登记进 ALL_VIEW_CAPABILITY_IDS（V-01 双向对账）"
        );
    }
    println!(
        "[RQPROBE] {}",
        serde_json::json!({
            "mode": "denominator",
            "view_variants": ALL_VIEW_CAPABILITY_IDS.len(),
            "corpus_cases": cases.len(),
            "capability_ids": ALL_VIEW_CAPABILITY_IDS.to_vec(),
        })
    );
}

/// PLAN-062 T-05 / AC-01：**40 个 View 能力 ID 的逐项读数**。
///
/// 每个 ID 取语料首个例，走与产品同源的记录路径（`HeadlessSurface` →
/// `render_frame_v2` → broker canvas 重放），与 direct 金样（同一 View 的 iced
/// 元素，不经协议）同主题/同 viewport 对拍；结构清单与资源计数一并记录。
/// 缺例即断言失败（不删分母）。
#[test]
fn rq_probe_t05_capability_rows() {
    let out = out_dir().join("capabilities");
    std::fs::create_dir_all(&out).expect("cap out");
    let settings = || iced::Settings::default();
    let size = || iced::Size::new(PROBE_W as f32, PROBE_H as f32);

    let mut rows: Vec<serde_json::Value> = Vec::new();
    let mut seen: std::collections::BTreeSet<&'static str> = std::collections::BTreeSet::new();
    for case in corpus() {
        let cap = capability_id(&case.view);
        if !seen.insert(cap) {
            continue; // 每 ID 取首个例（其余例已在 t01 基线里跑计数）
        }
        // 快照写入器按最后一个点分段，能力 ID 里的点会让文件名塌成 "cap.view.png"，
        // 故落盘名一律用短横线 slug（报告里的 capability 字段保留原名）。
        let slug = cap.replace('.', "-");
        let direct_req = out.join(format!("{slug}-direct.png"));
        let _ = std::fs::remove_file(&direct_req);
        let _ = std::fs::remove_file(out.join(format!("{slug}-direct-wgpu.png")));
        let direct_element = iced::widget::container(case.view.clone().into_iced())
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .style(move |_t| iced::widget::container::Style {
                background: Some(
                    crate::ui::iced::broker_surface::to_color(
                        crate::ui::desktop_protocol::client_runtime::bg(),
                    )
                    .into(),
                ),
                ..Default::default()
            });
        let mut direct_sim =
            iced_test::simulator::Simulator::with_size(settings(), size(), direct_element);
        match direct_sim
            .snapshot(&theme())
            .map_err(|e| format!("direct snapshot: {e}"))
            .and_then(|snap| {
                snap.matches_image(&direct_req)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }) {
            Ok(()) => {}
            Err(err) => {
                rows.push(serde_json::json!({
                    "capability": cap, "case": case.id, "note": case.note,
                    "status": "direct_failed", "error": err,
                }));
                continue;
            }
        }
        let direct_png = out.join(format!("{slug}-direct-wgpu.png"));
        // 两侧同底色：direct 金样的外层 container 用 `bg()`，重放清屏也用同一值。
        // 不能用 direct 图的左上像素当底色——内容压住 (0,0) 的例（mouse_area/
        // table 等）会把内容色当成底色刷满整屏（实测把 0.1% 级的差放大成 99%）。
        let backdrop = crate::ui::desktop_protocol::client_runtime::bg();

        let mut surface = HeadlessSurface::new(
            StaticComponent {
                view: case.view.clone(),
            },
            PROBE_W as f32,
            PROBE_H as f32,
        );
        let list = surface.render_frame_v2();
        for up in surface.drain_bitmap_uploads() {
            crate::ui::iced::broker_surface::bitmap_cache_put(
                &format!("bitmap://{}", up.id),
                up.w,
                up.h,
                up.stride,
                up.rgba.clone(),
            );
        }
        let mut painted = list.clone();
        painted.clear = Some(backdrop);
        // 结构面硬断言：Image 引用的资源**必须真的在宿主缓存里**（键 = 线上
        // `bitmap://<id>`）。此前探针用未加前缀的键 put，又被同进程其它测试的
        // 全局缓存命中掩盖，占位会被当成“渲染成功”计入像素差——这条断言把
        // “静默占位”变成硬失败。
        for op in list.ops.iter() {
            if let crate::ui::desktop_protocol::message::DisplayOp::Image { src, rect, .. } = op {
                assert!(
                    crate::ui::iced::broker_surface::resolve_drawlist_image(
                        src,
                        rect.w as u32,
                        rect.h as u32
                    )
                    .is_some(),
                    "{cap} 的图像资源 {src} 未在宿主缓存命中（探针键必须带 bitmap:// 前缀）"
                );
            }
        }
        let rq_req = out.join(format!("{slug}-rq.png"));
        let _ = std::fs::remove_file(&rq_req);
        let _ = std::fs::remove_file(out.join(format!("{slug}-rq-wgpu.png")));
        let mut rq_sim = iced_test::simulator::Simulator::with_size(
            settings(),
            size(),
            crate::ui::iced::broker_surface::displaylist_element::<()>(
                &painted,
                super::rq_probe::SIMULATOR_SCALE,
            ),
        );
        match rq_sim
            .snapshot(&theme())
            .map_err(|e| format!("rq snapshot: {e}"))
            .and_then(|snap| {
                snap.matches_image(&rq_req)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }) {
            Ok(()) => {}
            Err(err) => {
                rows.push(serde_json::json!({
                    "capability": cap, "case": case.id, "note": case.note,
                    "status": "replay_failed", "error": err,
                }));
                continue;
            }
        }
        let rq_png = out.join(format!("{slug}-rq-wgpu.png"));
        let diff = pixel_diff_ratio(&direct_png, &rq_png, 2);
        let (uploads, uploaded_bytes, hits, evictions, resident) = surface.resource_stats();
        // PLAN-073 T-03（A4 逐 ID 收口）：>0.1% 的能力行必须落「具名平台
        // AA 残差」——像素级关闭依据（平坦区零差/边缘带/墨量守恒/轮廓对齐）
        // 可复核，2% 只是诊断上限不是 exact 豁免（SpecA §6#9）。≤0.1% 行
        // 标 exact，不重复具名化。
        let residual = (diff > 0.001).then(|| {
            let rep = analyze_residual_pair(&direct_png, &rq_png, backdrop);
            assert_named_aa_closure(cap, &rep, 0.02);
            rep
        });
        let closure = if diff > 0.001 {
            serde_json::json!({ "class": "named-aa", "report": residual.as_ref().map(|r| r.to_json()) })
        } else {
            serde_json::json!({ "class": "exact" })
        };
        let row = serde_json::json!({
            "capability": cap, "case": case.id, "note": case.note, "status": "ok",
            "inventory": case_inventory(&list),
            "resources": {
                "uploads": uploads, "uploaded_bytes": uploaded_bytes, "hits": hits,
                "evictions": evictions, "resident_bytes": resident,
            },
            "pixel_diff_vs_direct": diff,
            "closure": closure,
        });
        println!("[RQCAPPROBE] {}", row);
        rows.push(row);
    }

    let missing: Vec<&str> = ALL_VIEW_CAPABILITY_IDS
        .iter()
        .copied()
        .filter(|id| !seen.contains(id))
        .collect();
    assert!(
        missing.is_empty(),
        "能力 ID 无逐项读数（不删分母）: {missing:?}"
    );
    let ok = rows.iter().filter(|r| r["status"] == "ok").count();
    assert_eq!(
        ok,
        ALL_VIEW_CAPABILITY_IDS.len(),
        "40 个 ID 必须全部有成功读数"
    );

    // AC-01 的关闭条件（逐 ID）：**真实输出 + 结构对拍**，不是“渲染没崩”。
    // - 除空/未注册控件外，每个能力至少产出一个绘制 op（内容静默丢失可检出）；
    // - 像素差只设“毛刺级”诊断上限（2%）：它抓整片丢失/底色错误这类回归，
    //   **不是** exactness 声明——exactness 由 §6 矩阵的 0.1% 门负责。
    // 逐 ID 实测分布（2026-11-07）：26/39 ≤0.1%；>0.1% 的族见报告与 Spec §5。
    for row in &rows {
        let cap = row["capability"].as_str().unwrap_or_default();
        let ops = row["inventory"]["ops"].as_u64().unwrap_or(0);
        match cap {
            "cap.view.empty" => assert_eq!(ops, 0, "empty 不得绘制任何原语"),
            // 未注册的 Custom 走防御臂：不画任何原语是具名行为（不是丢失）。
            "cap.view.custom" => assert_eq!(ops, 0, "未注册控件应为空防御臂"),
            _ => assert!(ops >= 1, "{cap} 没有任何绘制 op（内容静默丢失）"),
        }
        let diff = row["pixel_diff_vs_direct"].as_f64().unwrap_or(1.0);
        assert!(
            diff <= 0.02,
            "{cap} 像素差 {diff:.4} 超 2% 诊断上限（整片丢失/底色错误级回归）"
        );
    }

    let report = serde_json::json!({
        "tag": "plan062_t05_capability_rows",
        "viewport": [PROBE_W, PROBE_H],
        "scale": 2,
        "ids": ALL_VIEW_CAPABILITY_IDS.len(),
        "rows": rows,
    });
    std::fs::write(
        out.join("t05-capability-rows.json"),
        serde_json::to_string_pretty(&report).unwrap_or_default(),
    )
    .expect("write capability rows");
    println!(
        "[RQCAPPROBE] {}",
        serde_json::json!({
            "tag": "rows_written", "ids": ALL_VIEW_CAPABILITY_IDS.len(),
            "path": out.join("t05-capability-rows.json").display().to_string(),
        })
    );
}

#[test]
fn rq_probe_t01_direct_and_rq_baseline() {
    let out = out_dir();
    std::fs::create_dir_all(&out).expect("create probe out dir");
    let mut summary = Vec::new();
    for case in corpus() {
        let direct_png = out.join(format!("{}-direct.png", case.id));
        let rq_png = out.join(format!("{}-rq.png", case.id));

        let direct = direct_frames(case.view.clone(), Some(&direct_png));
        let rq = rq_measure(case.view.clone(), Some(&rq_png));

        match (&direct, &rq) {
            (Ok((cold_build, frame)), Ok(r)) => {
                // AC-07（**2026-11-08 r5**）在 061 冻结的测量入口上断言：
                // - replay 只对 **p50** 设门（≤1.25×direct p50+2.0ms），且只在
                //   隔离窗口（`AUTO_RQ_TIMING_WINDOW=isolated`）断言；共享窗口只
                //   记录——跑机负载会把 p50 从 ~4ms 放大到 ~18ms（复审 N-02）。
                // - **p95 只记录、不设门**（20 样本下 p95≈次大值；同一实现实测
                //   4.1–10ms 随主机负载变化、max 可达 40ms）。
                // - produce 门（W-C ≤10ms、SVG 例外按 p50 ≤60ms）只在**冻结 fixture
                //   矩阵**（`rq_cells` 的 7 个 workload）上裁决，本语料只记录——
                //   其中含宿主依赖面（`window_thumbnail` 每次产帧重取快照，p95≈44ms）。
                // 历史：r4 的“p95 设门 + skipped_loaded”口径已由 r5 取代，**不再是**
                // 本入口的规则（保留此句只为解释 r4 收据，不重新引入该门）。
                let isolated = std::env::var("AUTO_RQ_TIMING_WINDOW").as_deref() == Ok("isolated");
                if isolated {
                    assert!(
                        r.replay_frame_ms.p50 <= frame.p50 * 1.25 + 2.0,
                        "{} replay p50 {:.2}ms 超 1.25×direct({:.2}ms)+2ms",
                        case.id,
                        r.replay_frame_ms.p50,
                        frame.p50
                    );
                }
                // r5（2026-11-08）：replay **p95 只记录、不设门**——20 样本下 p95≈次大
                // 值，实测同一实现在 4.1–10ms 间随主机负载变化（max 可达 40ms），
                // 用它判红成本质上是主机抖动。p95 已随 `replay_frame_ms` 一并打印，
                // 供评审查看；设门的是上面的 p50。
                println!(
                    "[RQPROBE] {}",
                    serde_json::json!({
                        "mode": "case",
                        "case": case.id,
                        "note": case.note,
                        "direct": { "startup_ms": cold_build, "frame": stats_json(*frame) },
                        "rq": {
                            "ops": r.ops, "quad_ops": r.quad_ops, "text_runs": r.text_runs,
                            "image_ops": r.image_ops, "wire_bytes": r.wire_bytes,
                            "bitmaps": r.bitmaps, "bitmap_bytes": r.bitmap_bytes,
                            "produce_ms": stats_json(r.produce_ms), "lower_ms": stats_json(r.lower_ms),
                            "encode_ms": stats_json(r.encode_ms), "decode_ms": stats_json(r.decode_ms),
                            "copy_ms": stats_json(r.copy_ms),
                            "replay_build_ms": r.replay_build_ms,
                            "replay_frame_ms": stats_json(r.replay_frame_ms),
                            "observations": r.observations,
                        }
                    })
                );
                summary.push(serde_json::json!({
                    "case": case.id, "note": case.note, "ok": true,
                    "direct_startup_ms": cold_build,
                    "direct_frame_p50_ms": frame.p50,
                    "direct_frame_p95_ms": frame.p95,
                    "rq_produce_p50_ms": r.produce_ms.p50,
                    "rq_produce_p95_ms": r.produce_ms.p95,
                    "rq_lower_p50_ms": r.lower_ms.p50,
                    "rq_encode_p50_ms": r.encode_ms.p50,
                    "rq_decode_p50_ms": r.decode_ms.p50,
                    "rq_copy_p50_ms": r.copy_ms.p50,
                    "rq_replay_p50_ms": r.replay_frame_ms.p50,
                    "rq_replay_build_ms": r.replay_build_ms,
                    "ops": r.ops, "wire_bytes": r.wire_bytes,
                    "text_runs": r.text_runs, "bitmaps": r.bitmaps,
                    "observations": r.observations,
                }));
            }
            _ => {
                let d = direct.err().unwrap_or_default();
                let r = rq.err().unwrap_or_default();
                println!(
                    "[RQPROBE] {}",
                    serde_json::json!({
                        "mode": "case", "case": case.id, "note": case.note,
                        "error": { "direct": d, "rq": r },
                    })
                );
                summary.push(serde_json::json!({
                    "case": case.id, "note": case.note, "ok": false,
                    "error": format!("direct={d}; rq={r}"),
                }));
            }
        }
    }
    std::fs::write(
        out.join("t01_baseline.json"),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .expect("write baseline json");
    // 非零用例：语料里至少多数可渲染，否则说明探针环境失效。
    let ok = summary
        .iter()
        .filter(|s| s["ok"].as_bool().unwrap_or(false))
        .count();
    assert!(
        ok * 2 >= summary.len(),
        "可渲染用例不足一半：{ok}/{}",
        summary.len()
    );
}

// ---------------------------------------------------------------------------
// 5. 直接交互基准（输入 → 消息 → 状态 → 帧）：T-01 冻结旧 direct 交互面
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct Counter {
    count: u32,
}

#[derive(Clone, Debug)]
enum CounterMsg {
    Inc,
}

impl Component for Counter {
    type Msg = CounterMsg;

    fn on(&mut self, msg: CounterMsg) {
        match msg {
            CounterMsg::Inc => self.count += 1,
        }
    }

    fn view(&self) -> View<CounterMsg> {
        View::col()
            .spacing(4)
            .child(View::Button {
                keyboard: None,
                label: "inc".to_string(),
                onclick: CounterMsg::Inc,
                style: Style::parse("px-3 py-1 rounded bg-blue-500 text-white").ok(),
                on_right_click: None,
                content: None,
                disabled: false,
            })
            .child(View::text(self.count.to_string()))
            .build()
    }
}

/// 旧 direct 交互基准（输入 → 消息 → 状态 → 帧）：经 headless 录制器的
/// 真实 iced 事件路径点击计数按钮，断言组件状态与下一帧结构可见变化；
/// 两侧帧另存 PNG（direct 参考 = 同状态 View 直接渲染）。
#[test]
fn rq_probe_t01_interaction_baseline() {
    use super::super::message::DisplayOp;

    let mut surface = HeadlessSurface::new(Counter { count: 0 }, 240.0, 160.0);
    let list0 = surface.render_frame_v2();
    let text0 = list0.ops.iter().any(|o| {
        matches!(
            o,
            DisplayOp::TextStyled { text, .. } if text.as_str() == "0"
        )
    });
    assert!(text0, "初始帧应含计数文本 0");

    // 按钮 quad（宽 > 40px 的浅色块）中心作为点击点。
    let center = list0
        .ops
        .iter()
        .find_map(|o| match o {
            DisplayOp::Quad { rect, .. } if rect.w > 40.0 => {
                Some((rect.x + rect.w / 2.0, rect.y + rect.h / 2.0))
            }
            _ => None,
        })
        .expect("应能找到按钮 quad");

    surface.cursor = iced::mouse::Cursor::Available(iced::Point::new(center.0, center.1));
    let events = vec![
        iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: iced::Point::new(center.0, center.1),
        }),
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
            iced::mouse::Button::Left,
        )),
    ];
    let _ = surface.update(&events);
    assert_eq!(surface.component.count, 1, "点击按钮后组件状态应为 1");

    let list1 = surface.render_frame_v2();
    let text1 = list1.ops.iter().any(|o| {
        matches!(
            o,
            DisplayOp::TextStyled { text, .. } if text.as_str() == "1"
        )
    });
    assert!(text1, "点击后帧应含计数文本 1");

    // 帧产物留档（direct 参考 vs 交互后重放）。
    let out = out_dir();
    std::fs::create_dir_all(&out).expect("create probe out dir");
    let direct_ref = out.join("interaction_count1-direct.png");
    let _ = direct_frames(View::text("1"), Some(direct_ref.as_path()))
        .map_err(|e| eprintln!("[RQPROBE] interaction direct ref skipped: {e}"));
    for (tag, list) in [
        ("interaction_click0", &list0),
        ("interaction_click1", &list1),
    ] {
        let mut sim = iced_test::simulator::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(240.0, 160.0),
            crate::ui::iced::broker_surface::displaylist_element::<()>(
                list,
                super::rq_probe::SIMULATOR_SCALE,
            ),
        );
        let snap = sim.snapshot(&theme()).expect("interaction replay frame");
        snap.matches_image(out.join(format!("{tag}-rq.png")))
            .expect("write interaction png");
    }
    println!(
        "[RQPROBE] {}",
        serde_json::json!({
            "mode": "interaction",
            "case": "counter_click_via_iced_events",
            "click_point": [center.0, center.1],
            "state_after_click": surface.component.count,
            "ops_before": list0.ops.len(),
            "ops_after": list1.ops.len(),
            "result": "click -> count=1 -> next frame text 1",
        })
    );
}

// ---------------------------------------------------------------------------
// 6. wire 编解码/复制成本随载荷规模（M-04 代理；同机 CPU 串行）
// ---------------------------------------------------------------------------

fn display_list_with_text_ops(n: usize) -> super::super::message::DisplayList {
    use super::super::message::{DisplayList, DisplayOp, Rgba8};
    let ops = (0..n)
        .map(|i| DisplayOp::TextStyled {
            x: (i % 40) as f32 * 8.0,
            y: (i / 40) as f32 * 16.0,
            size: 14.0,
            line_height: 16.0,
            color: Rgba8::new(255, 255, 255, 255),
            weight: 400,
            italic: false,
            text: format!("run-{i:05} 文本样本 abcdefghij"),
        })
        .collect();
    DisplayList { clear: None, ops }
}

#[test]
fn rq_probe_t01_wire_cost_scaling() {
    let reps = 20usize;
    for n in [128usize, 1024, 4096] {
        let list = display_list_with_text_ops(n);
        let mut encoded = Vec::new();
        list.encode(&mut encoded);
        let bytes = encoded.len();

        let mut enc = Vec::new();
        let mut dec = Vec::new();
        let mut cpy = Vec::new();
        for _ in 0..reps {
            let t = Instant::now();
            let mut buf = Vec::new();
            list.encode(&mut buf);
            enc.push(ms(t.elapsed()));
            std::hint::black_box(&buf);

            let t = Instant::now();
            let mut r = super::super::codec::Reader::new(&encoded);
            let d = super::super::message::DisplayList::decode(&mut r).expect("decode");
            dec.push(ms(t.elapsed()));
            std::hint::black_box(&d);

            let t = Instant::now();
            let mut slot = vec![0u8; bytes];
            slot.copy_from_slice(&encoded);
            cpy.push(ms(t.elapsed()));
            std::hint::black_box(&slot);
        }
        let (e, d, c) = (stats(enc), stats(dec), stats(cpy));
        let mb = bytes as f64 / (1024.0 * 1024.0);
        println!(
            "[RQPROBE] {}",
            serde_json::json!({
                "mode": "wire_cost",
                "ops": n,
                "bytes": bytes,
                "per_op_bytes": bytes as f64 / n as f64,
                "encode_p50_ms": e.p50, "encode_p95_ms": e.p95,
                "decode_p50_ms": d.p50, "decode_p95_ms": d.p95,
                "copy_p50_ms": c.p50, "copy_p95_ms": c.p95,
                "encode_mb_s": mb / (e.p50 / 1000.0),
                "decode_mb_s": mb / (d.p50 / 1000.0),
                "copy_mb_s": mb / (c.p50 / 1000.0),
            })
        );
    }

    // Rgba 位图上传复制：lower_image_v2 对 Handle::Rgba 做 `pixels.to_vec()`，
    // 与共享槽写入同量级；测 4MiB 单次复制。
    let pixels = vec![0x7fu8; 4 * 1024 * 1024];
    let mut samples = Vec::new();
    for _ in 0..reps {
        let t = Instant::now();
        let copy = pixels.clone();
        samples.push(ms(t.elapsed()));
        std::hint::black_box(&copy);
    }
    let s = stats(samples);
    println!(
        "[RQPROBE] {}",
        serde_json::json!({
            "mode": "bitmap_copy",
            "bytes": pixels.len(),
            "copy_p50_ms": s.p50,
            "copy_mb_s": (pixels.len() as f64 / (1024.0 * 1024.0)) / (s.p50 / 1000.0),
        })
    );
}
#[test]
fn rq_probe_t01_style_class_denominator_is_complete() {
    let total: usize = style_class_families::STYLE_CLASS_FAMILY_COUNTS
        .iter()
        .map(|(_, n)| n)
        .sum();
    assert_eq!(total, style_class_families::STYLE_CLASS_TOTAL);
    assert_eq!(
        total, 218,
        "StyleClass 类数漂移：分母变化必须具名修订 Plan §5/§9"
    );
    for (fam, n) in style_class_families::STYLE_CLASS_FAMILY_COUNTS {
        assert!(*n > 0, "族 {fam} 不得为空");
    }
    // 抽检映射：真实 Style::parse 产物 → 族（穷尽 match 由编译期保证）。
    let samples = [
        ("p-4", "spacing"),
        ("bg-red-500", "paint.fill"),
        ("rounded-lg", "paint.border"),
        ("shadow-lg", "paint.shadow"),
        ("text-sm", "text"),
        ("rotate-45", "transform"),
    ];
    for (class, want) in samples {
        let style = Style::parse(class).expect("style parse");
        assert!(!style.classes.is_empty(), "{class} 应解析出至少一个类");
        let got = style_class_families::style_class_family(&style.classes[0]);
        assert_eq!(got, want, "{class} 应归 {want}，实际 {got}");
    }
    println!(
        "[RQPROBE] {}",
        serde_json::json!({
            "mode": "style_denominator",
            "classes": total,
            "families": style_class_families::STYLE_CLASS_FAMILY_COUNTS,
            "samples": samples.len(),
        })
    );
}

/// PLAN-062（AC-03，用户裁定 2026-11-08）：**媒体静态帧（海报/首帧/暂停帧）**
/// 跨线重放——已解码的一帧按内容身份当图片资源过线，资源身份/去重/驻留走既有
/// 图片管线；连续播放帧（每帧 GPU 读回）不在此口径内（Spec §6 具名留后）。
#[test]
fn rq_probe_t05_media_poster_frame_crosses_the_wire() {
    use crate::ui::media_poster;

    media_poster::clear_all();
    let (w, h) = (8u32, 6u32);
    // 可辨识的非纯色图案：内容身份可核（纯色会让“字节相等”断言区分度不足）。
    let rgba: Vec<u8> = (0..(w * h * 4)).map(|i| ((i * 7) % 251) as u8).collect();
    let src = "probe://poster-frame.mp4";
    assert!(media_poster::publish(src, w, h, rgba.clone()), "发布海报帧");
    let video = || View::Video {
        src: src.to_string(),
        paused: true,
        position: Some(0.0),
        seek_revision: None,
        tracking: None,
        volume: 100,
        muted: true,
        rate: 1.0,
        label: "海报帧".to_string(),
        on_time_update: None,
        on_loaded_metadata: None,
        on_play_state: None,
        on_ended: None,
        on_media_error: None,
        media_key: None,
        style: None,
        controls: false,
    };

    // ① 记录面：海报帧必须以 Image 原语过线，且上传字节与发布帧**完全相同**。
    let mut surface = HeadlessSurface::new(
        StaticComponent { view: video() },
        PROBE_W as f32,
        PROBE_H as f32,
    );
    let list = surface.render_frame_v2();
    let image_srcs: Vec<String> = list
        .ops
        .iter()
        .filter_map(|op| match op {
            crate::ui::desktop_protocol::message::DisplayOp::Image { src, .. } => Some(src.clone()),
            _ => None,
        })
        .collect();
    println!("[RQPROBE-DIAG] poster ops={:?}", list.ops);
    assert_eq!(
        image_srcs.len(),
        1,
        "海报帧必须作为 Image 原语过线: {:?}",
        list.ops
    );
    let uploads = surface.drain_bitmap_uploads();
    assert_eq!(uploads.len(), 1, "海报帧必须作为位图资源上传一次");
    assert_eq!(
        (uploads[0].w, uploads[0].h, uploads[0].stride),
        (w, h, w * 4)
    );
    assert_eq!(uploads[0].rgba, rgba, "过线字节必须等于发布的静态帧");
    assert_eq!(
        image_srcs[0],
        format!("bitmap://{}", uploads[0].id),
        "帧内引用必须指向同一资源身份"
    );

    // ② 稳定帧：同一海报帧的第二帧不得重复上传（驻留命中）。
    let _ = surface.render_frame_v2();
    assert!(
        surface.drain_bitmap_uploads().is_empty(),
        "稳定帧不得重复上传海报帧（P-02 资源复用）"
    );

    // ③ 像素面：同一 View 的 direct 渲染 vs RQ 重放（同主题/同 viewport）。
    let out = out_dir().join("media");
    std::fs::create_dir_all(&out).expect("media out");
    let direct_req = out.join("poster-direct.png");
    let _ = std::fs::remove_file(&direct_req);
    let _ = std::fs::remove_file(out.join("poster-direct-wgpu.png"));
    let mut direct_sim = iced_test::simulator::Simulator::with_size(
        iced::Settings::default(),
        iced::Size::new(PROBE_W as f32, PROBE_H as f32),
        iced::widget::container(video().into_iced())
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .style(move |_t| iced::widget::container::Style {
                background: Some(
                    crate::ui::iced::broker_surface::to_color(
                        crate::ui::desktop_protocol::client_runtime::bg(),
                    )
                    .into(),
                ),
                ..Default::default()
            }),
    );
    direct_sim
        .snapshot(&theme())
        .expect("direct snapshot")
        .matches_image(&direct_req)
        .expect("direct png");
    let direct_png = out.join("poster-direct-wgpu.png");

    let mut recorded = HeadlessSurface::new(
        StaticComponent { view: video() },
        PROBE_W as f32,
        PROBE_H as f32,
    );
    let recorded_list = recorded.render_frame_v2();
    for up in recorded.drain_bitmap_uploads() {
        crate::ui::iced::broker_surface::bitmap_cache_put(
            &format!("bitmap://{}", up.id),
            up.w,
            up.h,
            up.stride,
            up.rgba.clone(),
        );
    }
    let mut painted = recorded_list.clone();
    painted.clear = Some(crate::ui::desktop_protocol::client_runtime::bg());
    let replay_req = out.join("poster-rq.png");
    let _ = std::fs::remove_file(&replay_req);
    let _ = std::fs::remove_file(out.join("poster-rq-wgpu.png"));
    let mut replay_sim = iced_test::simulator::Simulator::with_size(
        iced::Settings::default(),
        iced::Size::new(PROBE_W as f32, PROBE_H as f32),
        crate::ui::iced::broker_surface::displaylist_element::<()>(
            &painted,
            super::rq_probe::SIMULATOR_SCALE,
        ),
    );
    replay_sim
        .snapshot(&theme())
        .expect("replay snapshot")
        .matches_image(&replay_req)
        .expect("replay png");
    let diff = pixel_diff_ratio(&direct_png, &out.join("poster-rq-wgpu.png"), 2);
    println!(
        "[RQPROBE] {}",
        serde_json::json!({
            "tag": "media_poster", "poster": [w, h], "uploads": 1,
            "pixel_diff_vs_direct": diff,
        })
    );
    assert!(
        diff <= 0.01,
        "海报帧重放相对 direct 的像素差 {diff:.5} 超 1%（静态帧应精确）"
    );

    media_poster::clear(src);
}

/// PLAN-062（AC-07 / 复审 F-03 有界性能任务）：把重放尾部按 **shape** 分桶测量。
///
/// 关键方法（第一版直接顺序测被“进程级预热顺序”污染过，见 2026-11-08 的 A/B）：
/// 先建好**全部**模拟器、逐个跑 `warmup` 帧做全局预热，然后**轮转（round-robin）**
/// 采样——每个 round 各 shape 各一帧。这样机器负载漂移与预热顺序对每个 shape
/// 公平，差异才归因到 shape 本身，而不是“谁是第一个被测的”。
#[test]
fn rq_perf_replay_shapes() {
    use crate::ui::desktop_protocol::message::{
        DisplayList, DisplayOp, Fill, ImageFit, Rgba8, WRect,
    };

    type Sim = iced_test::simulator::Simulator<'static, (), iced::Theme, iced::Renderer>;

    let text = |x: f32, y: f32, i: usize| DisplayOp::TextStyled {
        x,
        y,
        size: 16.0,
        line_height: 20.8,
        color: Rgba8::new(240, 240, 240, 255),
        weight: 400,
        italic: false,
        text: format!("shape-{i} 中文混排"),
    };
    let quad = |x: f32, y: f32| DisplayOp::Quad {
        rect: WRect::new(x, y, 8.0, 8.0),
        fill: Fill::Color(Rgba8::new(60, 120, 200, 255)),
        radius: [0.0; 4],
        border: None,
        shadow: None,
    };
    let src = "bitmap://perf-shape-img";
    let mut px = Vec::new();
    for _ in 0..(16 * 16) {
        px.extend_from_slice(&[200u8, 40, 40, 255]);
    }
    crate::ui::iced::broker_surface::bitmap_cache_put(src, 16, 16, 64, px);
    let image = |x: f32| DisplayOp::Image {
        rect: WRect::new(x, 16.0, 16.0, 16.0),
        src: src.to_string(),
        fit: ImageFit::Stretch,
    };

    let mut shapes: Vec<(String, Option<DisplayList>)> = vec![
        ("plain_widget_tree".to_string(), None),
        (
            "empty".to_string(),
            Some(DisplayList {
                clear: None,
                ops: Vec::new(),
            }),
        ),
        (
            "text_1".to_string(),
            Some(DisplayList {
                clear: None,
                ops: vec![text(8.0, 8.0, 0)],
            }),
        ),
        (
            "text_50".to_string(),
            Some(DisplayList {
                clear: None,
                ops: (0..50)
                    .map(|i| text(8.0, 8.0 + i as f32 * 2.0, i))
                    .collect(),
            }),
        ),
        (
            "image_1".to_string(),
            Some(DisplayList {
                clear: None,
                ops: vec![image(8.0)],
            }),
        ),
        (
            "image_20".to_string(),
            Some(DisplayList {
                clear: None,
                ops: (0..20).map(|i| image(8.0 + i as f32 * 20.0)).collect(),
            }),
        ),
        (
            "quad_200".to_string(),
            Some(DisplayList {
                clear: None,
                ops: (0..200)
                    .map(|i| quad((i % 20) as f32 * 28.0, (i / 20) as f32 * 28.0))
                    .collect(),
            }),
        ),
    ];

    let mut sims: Vec<(String, usize, Sim)> = Vec::new();
    for (name, list) in shapes.drain(..) {
        let ops = list.as_ref().map(|l| l.ops.len()).unwrap_or(0);
        let sim: Sim = match list {
            Some(list) => iced_test::simulator::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(PROBE_W as f32, PROBE_H as f32),
                crate::ui::iced::broker_surface::displaylist_element::<()>(
                    &list,
                    super::rq_probe::SIMULATOR_SCALE,
                ),
            ),
            None => {
                let plain: iced::Element<'static, ()> =
                    iced::widget::container(iced::widget::text("A/B 基线").size(16))
                        .width(iced::Length::Fill)
                        .height(iced::Length::Fill)
                        .into();
                iced_test::simulator::Simulator::with_size(
                    iced::Settings::default(),
                    iced::Size::new(PROBE_W as f32, PROBE_H as f32),
                    plain,
                )
            }
        };
        sims.push((name, ops, sim));
    }

    let warmup: usize = std::env::var("AUTO_RQ_PERF_WARMUP")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);
    let rounds: usize = 40;

    // 全局预热：每个 shape 各 warmup 帧。
    for (_, _, sim) in sims.iter_mut() {
        for _ in 0..warmup {
            sim.snapshot(&theme()).expect("warmup snapshot");
        }
    }

    let mut samples: Vec<Vec<f64>> = vec![Vec::new(); sims.len()];
    for _ in 0..rounds {
        for (idx, (_, _, sim)) in sims.iter_mut().enumerate() {
            let t = std::time::Instant::now();
            sim.snapshot(&theme()).expect("round-robin snapshot");
            samples[idx].push(crate::ui::desktop_protocol::headless::rq_probe::ms(
                t.elapsed(),
            ));
        }
    }

    for (idx, (name, ops, _)) in sims.iter().enumerate() {
        let st = stats(std::mem::take(&mut samples[idx]));
        println!(
            "[RQPERF] {}",
            serde_json::json!({
                "tag": "replay_shape", "shape": name, "ops": ops,
                "p50": st.p50, "p95": st.p95, "max": st.max, "n": st.n,
            })
        );
    }
}
