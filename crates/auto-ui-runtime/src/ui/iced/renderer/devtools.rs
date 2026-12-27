//! PLAN-014 T-06：devtools/typed-component 宿主责任（devtools 面板、render_dynamic_view、ComponentIced/TickWrap/DevToolsState/Wrapper、NativePixelsHost）（自 iced/renderer.rs 原样收编）。
//! 消息序/active判据/last-owner exit/纹理与external pin寿命零改——纯移动。
use super::host::*;
use super::media::*;
use super::style_widgets::*;
use super::subscriptions::*;
use super::*;
use iced::widget::column;

fn render_box_model_diagram<M: Clone + 'static>(
    bm: &crate::ui::debug::BoxModel,
) -> iced::Element<'static, M> {
    use iced::widget::container;
    // Cap each side's drawn inset at 28px for display only.
    let cap = |v: f32| v.min(28.0);
    let pad = |ei: &crate::ui::debug::EdgeInsets| iced::Padding {
        top: cap(ei.top),
        right: cap(ei.right),
        bottom: cap(ei.bottom),
        left: cap(ei.left),
    };

    // Innermost: content (light blue), labelled with its measured W×H.
    let content_label = text(format!(
        "{} × {}",
        bm.content.width.round() as i32,
        bm.content.height.round() as i32
    ))
    .size(9)
    .color(iced::Color::from_rgb(0.1, 0.2, 0.5));
    let content_layer = container(content_label)
        .padding(2.0)
        .style(|_t| container::Style {
            background: Some(iced::Background::Color(iced::Color::from_rgba(
                0.91, 0.94, 0.99, 1.0,
            ))),
            ..Default::default()
        });

    // Padding layer (pale yellow) wraps content.
    let padding_layer = container(content_layer)
        .padding(pad(&bm.padding))
        .style(|_t| container::Style {
            background: Some(iced::Background::Color(iced::Color::from_rgba(
                1.0, 0.98, 0.85, 1.0,
            ))),
            ..Default::default()
        });

    // Border layer (dark line) wraps padding.
    let border_layer = container(padding_layer)
        .padding(pad(&bm.border))
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(iced::Color::from_rgba(
                0.95, 0.95, 0.95, 1.0,
            ))),
            border: iced::Border {
                color: iced::Color::from_rgb(0.3, 0.3, 0.3),
                width: 1.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        });

    // Margin layer (transparent w/ dashed-look label) wraps border.
    let margin_layer = container(border_layer)
        .padding(pad(&bm.margin))
        .style(|_t| container::Style {
            background: Some(iced::Background::Color(iced::Color::from_rgba(
                0.85, 0.85, 0.85, 0.25,
            ))),
            ..Default::default()
        });

    // Legend strip above the nested diagram.
    let legend = row![
        text("margin")
            .size(8)
            .color(iced::Color::from_rgb(0.5, 0.5, 0.5)),
        text("•").size(8),
        text("border")
            .size(8)
            .color(iced::Color::from_rgb(0.3, 0.3, 0.3)),
        text("•").size(8),
        text("padding")
            .size(8)
            .color(iced::Color::from_rgb(0.7, 0.6, 0.2)),
        text("•").size(8),
        text("content")
            .size(8)
            .color(iced::Color::from_rgb(0.1, 0.2, 0.5)),
    ]
    .spacing(4);

    column![legend, margin_layer].spacing(4).into()
}

/// "布局中…" placeholder for nodes not yet laid out (design §6.1).
///
/// Generic over the message type (Plan 311): pure text, shared by VM and
/// rust-mode panels.
fn layout_pending_panel<M: Clone + 'static>() -> iced::Element<'static, M> {
    text("(布局中…)")
        .size(11)
        .color(iced::Color::from_rgb(0.55, 0.55, 0.55))
        .into()
}

fn kv_row<M: Clone + 'static>(key: &str, value: String) -> iced::Element<'static, M> {
    row![
        text(format!("{}:", key))
            .size(10)
            .color(iced::Color::from_rgb(0.5, 0.5, 0.5)),
        text(value)
            .size(10)
            .color(iced::Color::from_rgb(0.2, 0.2, 0.2)),
    ]
    .spacing(6)
    .into()
}

fn placeholder_panel<M: Clone + 'static>(msg: &str) -> iced::Element<'static, M> {
    text(msg.to_string())
        .size(11)
        .color(iced::Color::from_rgb(0.55, 0.55, 0.55))
        .into()
}

fn debug_style_insets(
    style: Option<&Style>,
) -> (
    crate::ui::debug::EdgeInsets,
    crate::ui::debug::EdgeInsets,
    crate::ui::debug::EdgeInsets,
) {
    use crate::ui::debug::EdgeInsets;
    let Some(style) = style else {
        return Default::default();
    };
    let is = IcedStyle::from_style(style);

    let px = is.padding_x.or(is.padding);
    let py = is.padding_y.or(is.padding);
    let padding = EdgeInsets::only(
        is.padding_top.or(py).unwrap_or(0.0),
        is.padding_right.or(px).unwrap_or(0.0),
        is.padding_bottom.or(py).unwrap_or(0.0),
        is.padding_left.or(px).unwrap_or(0.0),
    );

    let border = EdgeInsets::uniform(is.border_width.unwrap_or(0.0));

    let mx = is.margin_x.or(is.margin);
    let my = is.margin_y.or(is.margin);
    let margin = EdgeInsets::only(
        is.margin_top.or(my).unwrap_or(0.0),
        is.margin_right.or(mx).unwrap_or(0.0),
        is.margin_bottom.or(my).unwrap_or(0.0),
        is.margin_left.or(mx).unwrap_or(0.0),
    );

    (padding, border, margin)
}

/// Extract style properties from an IcedStyle for debug tooltip display.
fn debug_style_props(style: Option<&Style>) -> Vec<(String, String)> {
    let Some(s) = style else { return vec![] };
    let is = IcedStyle::from_style(s);
    let mut props = Vec::new();
    if let Some(ref w) = is.width {
        props.push((
            "w".into(),
            match w {
                IcedSize::Full | IcedSize::Screen => "fill".into(),
                IcedSize::FillPortion(n) => format!("portion-{}", n),
                IcedSize::Fixed(f) => format!("{}px", *f as u16),
                IcedSize::Shrink => "auto".into(),
                IcedSize::Percent(v) => format!("{}%", v),
            },
        ));
    }
    if let Some(ref h) = is.height {
        props.push((
            "h".into(),
            match h {
                IcedSize::Full | IcedSize::Screen => "fill".into(),
                IcedSize::FillPortion(n) => format!("portion-{}", n),
                IcedSize::Fixed(f) => format!("{}px", *f as u16),
                IcedSize::Shrink => "auto".into(),
                IcedSize::Percent(v) => format!("{}%", v),
            },
        ));
    }
    if let Some(p) = is.padding {
        props.push(("pad".into(), format!("{}", p as u16)));
    }
    if let Some(g) = is.gap {
        props.push(("gap".into(), format!("{}", g as u16)));
    }
    if let Some(c) = is.background_color {
        props.push((
            "bg".into(),
            format!(
                "#{:02x}{:02x}{:02x}",
                (c.r * 255.0) as u8,
                (c.g * 255.0) as u8,
                (c.b * 255.0) as u8
            ),
        ));
    }
    if let Some(c) = is.text_color {
        props.push((
            "fg".into(),
            format!(
                "#{:02x}{:02x}{:02x}",
                (c.r * 255.0) as u8,
                (c.g * 255.0) as u8,
                (c.b * 255.0) as u8
            ),
        ));
    }
    if let Some(ref fs) = is.font_size {
        let px = match fs {
            IcedFontSize::Xs => 12,
            IcedFontSize::Sm => 14,
            IcedFontSize::Base => 16,
            IcedFontSize::Lg => 18,
            IcedFontSize::Xl => 20,
            IcedFontSize::Xxl => 24,
            IcedFontSize::X3xl => 30,
            IcedFontSize::X4xl => 36,
            IcedFontSize::X5xl => 48,
            IcedFontSize::X6xl => 60,
            IcedFontSize::X7xl => 72,
            IcedFontSize::X8xl => 96,
            IcedFontSize::X9xl => 128,
        };
        props.push(("font".into(), format!("{}px", px)));
    }
    // PLAN-053 T14: 任意字号（text-[<n>px] → font_size_arbitrary）也进
    // vtree 转储——heading §7.3 档（25.3px 等）的检验面。
    if let Some(px) = is.font_size_arbitrary {
        props.push(("font".into(), format!("{}px", px as u16)));
    }
    if let Some(r) = is.border_radius {
        props.push(("radius".into(), format!("{}", r as u16)));
    }
    if let Some(w) = is.border_width {
        props.push(("border".into(), format!("{}", w as u16)));
    }
    if let Some(ref a) = is.align_items {
        props.push((
            "align".into(),
            match a {
                IcedAlign::Start => "start",
                IcedAlign::Center => "center",
                IcedAlign::End => "end",
            }
            .into(),
        ));
    }
    if let Some(ref j) = is.justify_content {
        props.push((
            "justify".into(),
            match j {
                IcedJustify::Start => "start",
                IcedJustify::Center => "center",
                IcedJustify::End => "end",
                IcedJustify::Between => "between",
                IcedJustify::Around => "around",
                IcedJustify::Evenly => "evenly",
            }
            .into(),
        ));
    }
    props
}

/// Plan 413 follow-up: diff the search pattern into the editor core.
/// Search-as-you-type: a changed non-empty pattern also jumps to the first
/// match (cosmic-edit behavior), uniformly for the VM and rust paths.
fn apply_search(storage_key: &str, search: &str) {
    use crate::ui::code_editor as ce;
    let changed =
        ce::code_editor_with(storage_key, |core| core.set_search(search)).unwrap_or(false);
    if changed && !search.is_empty() {
        ce::with_font_system(|fs| {
            ce::code_editor_with(storage_key, |core| core.find_next(fs));
        });
    }
}

/// Plan 413: build the code editor for the generic `IntoIcedElement` path
/// (messages pass through verbatim; the VM path uses
/// `build_code_editor_dynamic` which also fills `INPUT_TEXT`).
/// Plan 019 Phase 3: autodown 文档编辑器（VM 泛型路径；IcedMessage 直连
/// 路径另有 INPUT_TEXT 版本臂——payload 惯例同 code editor）。
pub(super) fn build_autodown_editor_generic<M: Clone + Debug + 'static>(
    key: &str,
    value: &str,
    is_final: bool,
    on_change: Option<M>,
    on_focus: Option<crate::ui::view::FocusCallback<M>>,
    on_link: Option<crate::ui::view::LinkCallback<M>>,
    placeholder: Option<String>,
) -> iced::Element<'static, M> {
    #[cfg(feature = "autodown")]
    {
        use crate::ui::autodown_editor as ade;
        let sk = ade::storage_key(key);
        // 单向数据流：外部差分回写（与 code editor 同 §5.4 口径）。
        let fg = if crate::ui::style_iced_adapter::dark_mode() {
            ade_fg_dark()
        } else {
            ade_fg_light()
        };
        let mut widget = ade::widget::DocEditor::<M>::new(&sk, fg);
        // PLAN-107: install the backend font source before first fence sync.
        ade::autodown_editor_sync(&sk, value, is_final);
        // PLAN-048 T7（W4）：空态文案 lowering（content 空且非聚焦时
        // 编辑壳浅灰渲染）。
        if let Some(ph) = placeholder {
            widget = widget.placeholder(ph);
        }
        if let Some(msg) = on_change {
            widget = widget.on_change(move || msg.clone());
        }
        // Plan 044 T2：块聚焦读出回调直挂 widget（FocusMetrics 载荷）。
        if let Some(cb) = on_focus {
            widget = widget.on_focus(move |m| cb.call(m));
        }
        // PLAN-732：wikilink 激活回调直挂 widget（WikiLinkMetrics 双 Str
        // 载荷；per-widget-instance 结构性绑定——契约 C-04）。
        if let Some(cb) = on_link {
            widget = widget.on_link(move |m| cb.call(m));
        }
        widget.into()
    }
    #[cfg(not(feature = "autodown"))]
    {
        let _ = (key, is_final, on_focus, on_link);
        AbstractView::<M>::Text {
            content: value.to_owned(),
            style: None,
            selectable: false,
        }
        .into_iced()
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_code_editor_generic<M: Clone + Debug + 'static>(
    key: &str,
    value: &str,
    lang: &str,
    line_numbers: bool,
    wrap: bool,
    vi: bool,
    highlight_current_line: bool,
    readonly: bool,
    tab_width: usize,
    font_size: f32,
    insert_spaces: bool,
    show_whitespace: bool,
    search: &str,
    on_change: Option<M>,
    on_cursor: Option<M>,
    on_context_menu: Option<M>,
) -> iced::Element<'static, M> {
    use crate::ui::code_editor as ce;

    let config = ce::CodeEditorConfig {
        lang: lang.to_owned(),
        line_numbers,
        wrap,
        vi,
        highlight_current_line,
        readonly,
        tab_width: tab_width as u16,
        font_size,
        insert_spaces,
        show_whitespace,
    };
    let storage_key = ce::storage_key(key);
    // Single-direction data flow: only rewrite on an external diff.
    ce::code_editor_set_text(&storage_key, value);
    apply_search(&storage_key, search);

    let mut widget = ce::iced::CodeEditor::<M>::new(&storage_key, &config);
    if let Some(msg) = on_change {
        widget = widget.on_change(move || msg.clone());
    }
    if let Some(msg) = on_cursor {
        widget = widget.on_cursor(move || msg.clone());
    }
    if let Some(msg) = on_context_menu {
        widget = widget.on_context_menu(move |pos| {
            if let Some((x, y)) = pos {
                crate::ui::code_editor::core::note_context_menu_pos(x, y);
            }
            msg.clone()
        });
    }

    // PLAN-629 T-03: 寄宿公共 scroller（M 无关契约——draw 每帧偏移同步 +
    // dispatch_app 尾部排水光标跟随，见 render_dynamic_view 同款包裹）。
    if std::env::var("AUTO_EDITOR_NO_SCROLLER").as_deref() != Ok("1") {
        widget = widget.hosted();
        // PLAN-701 供②b: editor scroller 入 scroll controller 注册表
        // （handle = widget id = `editor-scroll-{key}`，core::editor_scroll_handle
        // 单源）——读端点 `code_editor_scroll_offset_*` 走注册表快照，写端点
        // `code_editor_scroll_to` 走 intent 排空（既有 drain 消费者）。本臂
        // M 泛型无法合成 on_scroll 回声闭包（ScrollCallback<M> 需 M 具体值）
        // ——测量走 ScrollStateReader 读回通道（bind 预热 + drain 后校正 +
        // __mcp_heartbeat 2s 节拍持续读；offset 对 editor 句柄放开回写，
        // 见 __scroll_state_read 消费者），读出投影新鲜度 ≤2s。
        let scroll_id = ce::editor_scroll_handle(key);
        crate::ui::scroll::bind_controller(&scroll_id, &scroll_id);
        let scroller = iced::widget::scrollable(widget)
            .id(iced::widget::Id::from(scroll_id))
            .style(
                |_theme: &iced::Theme, _status: iced::widget::scrollable::Status| scrollbar_style(),
            )
            .width(iced::Length::Fill)
            .height(iced::Length::Fill);
        return scroller.into();
    }
    widget.into()
}

/// Extract style reference from any AbstractView variant.
pub(super) fn extract_view_style<M: Clone + std::fmt::Debug>(
    view: &AbstractView<M>,
) -> Option<&Style> {
    match view {
        AbstractView::Empty => None,
        // PLAN-066: Custom 自带 style（与内置变体同待遇）。
        AbstractView::Custom { style, .. } => style.as_ref(),
        // Plan 409 §10 续 5: Overlay 本身无 style(base/content 各自带)。
        AbstractView::Overlay { .. } => None,
        // PLAN-063 T-04d-2: 锚槽无自有样式，读子件。
        AbstractView::AnchorSlot { child, .. } => extract_view_style(child),
        AbstractView::ScrollAnchorMark { child, .. } | AbstractView::FocusTarget { child, .. } => extract_view_style(child),
        // PLAN-126 T-03: 占位/标记无自有样式（标记读子件）。
        AbstractView::SpacePx { .. } => None,
        AbstractView::VirtualMark { child, .. } => extract_view_style(child),
        // F-UAT-2: Rich 自带 style（段落级 base 尺寸/色）。
        AbstractView::Rich { style, .. } => style.as_ref(),
        // Plan 422: Popover 的 chrome 在 content 上(anchor 各自带)。
        AbstractView::Popover { .. } => None,
        // Plan 484: MouseArea 的 style(尺寸/定位类)参与 absolute/z 判定；若未自带，
        // 透传内部 content 的 style（如带 onclick 的像素格）。
        AbstractView::MouseArea { content, style, .. } => {
            style.as_ref().or_else(|| extract_view_style(content))
        }
        // PLAN-009 P1: terminal 的 style 参与常规定位/边距判定。
        AbstractView::Terminal { style, .. } => style.as_ref(),
        AbstractView::ManagedScrollContent { .. } => None,
        // PLAN-617 T-19: video 的 style（尺寸/定位类）参与布线判定。
        AbstractView::Video { style, .. } => style.as_ref(),
        // Plan 563: Canvas 的 style(尺寸类)同 MouseArea 参与定位判定。
        AbstractView::Canvas { style, .. } => style.as_ref(),
        AbstractView::Text { style, .. } => style.as_ref(),
        AbstractView::Button { style, .. } => style.as_ref(),
        AbstractView::Checkbox { style, .. } => style.as_ref(),
        AbstractView::Slider { style, .. } => style.as_ref(),
        AbstractView::ProgressBar { style, .. } => style.as_ref(),
        AbstractView::Image { style, .. } => style.as_ref(),
        AbstractView::ImageSurface { style, .. } => style.as_ref(),
        AbstractView::WindowThumbnail { style, .. } => style.as_ref(),
        AbstractView::WorkspacePreview { style, .. } => style.as_ref(),
        AbstractView::RemoteFrame { style, .. } => style.as_ref(),
        AbstractView::Radio { style, .. } => style.as_ref(),
        AbstractView::Select { style, .. } => style.as_ref(),
        AbstractView::Tabs { style, .. } => style.as_ref(),
        AbstractView::List { style, .. } => style.as_ref(),
        AbstractView::Table { style, .. } => style.as_ref(),
        AbstractView::Accordion { style, .. } => style.as_ref(),
        AbstractView::Sidebar { style, .. } => style.as_ref(),
        AbstractView::NavigationRail { style, .. } => style.as_ref(),
        // Container variants handled separately in render_dynamic_view
        AbstractView::Column { style, .. } => style.as_ref(),
        AbstractView::Row { style, .. } => style.as_ref(),
        AbstractView::Container { style, .. } => style.as_ref(),
        AbstractView::Scrollable { style, .. } => style.as_ref(),
        AbstractView::Input { style, .. } => style.as_ref(),
        AbstractView::Textarea { style, .. } => style.as_ref(),
        AbstractView::CodeEditor { style, .. } => style.as_ref(),
        AbstractView::AutodownEditor { style, .. } => style.as_ref(),
        AbstractView::Grid { style, .. } => style.as_ref(),
    }
}

/// PLAN-530 步骤3：Column 叠层分区——仅 absolute 子脱流（Row 分支同语义）。
/// z-index-only 子保持流内：iced 列流布局子项永不重叠，z 序无视觉效果；
/// 472 时代的"前缀 overlay"路径（0..=elev_idx 整段重渲染进叠层）使非提升
/// 子被 base + overlay 双渲染，且 base 压 compact 把正文顶进 header 之下
/// ——widgets-gallery 首页 <768 整页 ×2 叠印（W10/W11 同族）根因。
/// （[`is_elevated_view`] 的 z-index 臂与 [`extract_max_z_index`] 随该路径
/// 一并退役——仅 absolute 语义由本分区直接承载。）
/// pub(crate): plan536 探针单测直测(× 无 z 落本分区)。
pub(crate) fn column_layer_partition<M: Clone + std::fmt::Debug>(
    children: &[AbstractView<M>],
) -> (Vec<usize>, Vec<usize>) {
    let mut flow = Vec::new();
    let mut floating = Vec::new();
    for (i, child) in children.iter().enumerate() {
        let is_abs = extract_view_style(child)
            .map(|s| s.classes.iter().any(|c| matches!(c, StyleClass::Absolute)))
            .unwrap_or(false);
        if is_abs {
            floating.push(i);
        } else {
            flow.push(i);
        }
    }
    (flow, floating)
}

/// PLAN-051 P2: Stack elevated 层是否为空内容——空层不入栈。
/// absolute 空容器(如 musk composer 的 backdrop v-html 层:VM 无 v-html
/// 渲染=纯空容器)叠在 textarea 上方会挡死其点击聚焦(C1/C2 单变量实验
/// 实证:同结构有 backdrop 即不可输,无则可输)。vue 轨该层有 v-html 内容
/// 不受影响——本判定仅存在于 VM 渲染层。
/// PLAN-022 T-03 加固:声明了背景色的容器/布局件**不再判空**——bg 即
/// 可见 chrome(021 实测:分隔条 = bg-[#8899aa] 定尺寸 div + mouse-area
/// 子件,rust codegen 丢 mouse-area 后内层空 col 臂本判定跳过整层,
/// 分隔条消失)。纯透明空层(backdrop 族无 bg 声明)语义不变。
pub(super) fn is_empty_stack_layer<M: Clone + std::fmt::Debug>(view: &AbstractView<M>) -> bool {
    use AbstractView as AV;
    fn has_declared_background(style: Option<&crate::ui::style::Style>) -> bool {
        style.is_some_and(|s| {
            s.classes
                .iter()
                .any(|c| matches!(c, crate::ui::style::StyleClass::BackgroundColor(_)))
        })
    }
    match view {
        AV::Empty => true,
        AV::Text { content, .. } => content.trim().is_empty(),
        AV::Container { child, style, .. } => {
            if has_declared_background(style.as_ref()) {
                return false;
            }
            is_empty_stack_layer(child)
        }
        AV::Column {
            children, style, ..
        }
        | AV::Row {
            children, style, ..
        } => {
            if has_declared_background(style.as_ref()) {
                return false;
            }
            children.iter().all(is_empty_stack_layer)
        }
        _ => false,
    }
}

/// Short tag for a View variant, used as debug hover ID prefix.
fn view_kind<M: Clone + std::fmt::Debug>(view: &AbstractView<M>) -> &'static str {
    match view {
        AbstractView::Empty => "empty",
        // PLAN-066: 原生外部组件 hover 前缀（快照 kind 是注册名本体）。
        AbstractView::Custom { .. } => "custom",
        AbstractView::Overlay { .. } => "overlay",
        AbstractView::AnchorSlot { .. } => "anchor_slot",
        AbstractView::ScrollAnchorMark { .. } => "scroll_anchor",
        // PLAN-126 T-03: 虚拟列表占位/构建带标记。
        AbstractView::SpacePx { .. } => "space",
        AbstractView::VirtualMark { .. } => "vlist_mark",
        AbstractView::FocusTarget { child, .. } => view_kind(child),
        AbstractView::Popover { .. } => "popover",
        AbstractView::MouseArea { .. } => "mouse_area",
        AbstractView::Canvas { .. } => "canvas",
        AbstractView::Text { .. } => "text",
        AbstractView::Rich { .. } => "rich",
        AbstractView::Button { .. } => "button",
        AbstractView::Checkbox { .. } => "checkbox",
        AbstractView::Slider { .. } => "slider",
        AbstractView::ProgressBar { .. } => "progress",
        AbstractView::Image { .. } => "image",
        AbstractView::Video { .. } => "video",
        AbstractView::ImageSurface { .. } => "image_surface",
        AbstractView::WindowThumbnail { .. } => "window_thumbnail",
        AbstractView::WorkspacePreview { .. } => "workspace_preview",
        AbstractView::RemoteFrame { .. } => "remote-frame",
        AbstractView::Radio { .. } => "radio",
        AbstractView::Select { .. } => "select",
        AbstractView::Tabs { .. } => "tabs",
        AbstractView::List { .. } => "list",
        AbstractView::Table { .. } => "table",
        AbstractView::Textarea { .. } => "textarea",
        AbstractView::CodeEditor { .. } => "code_editor",
        AbstractView::Terminal { .. } => "terminal",
        AbstractView::ManagedScrollContent { .. } => "managed_content",
        AbstractView::AutodownEditor { .. } => "autodown_editor",
        AbstractView::Input { .. } => "input",
        AbstractView::Accordion { .. } => "accordion",
        AbstractView::Sidebar { .. } => "sidebar",
        AbstractView::NavigationRail { .. } => "navrail",
        AbstractView::Column { .. }
        | AbstractView::Row { .. }
        | AbstractView::Container { .. }
        | AbstractView::Scrollable { .. } => "el",
        AbstractView::Grid { .. } => "grid",
    }
}
pub(crate) fn track_input_text(
    input_values: &mut std::collections::HashMap<String, String>,
    event_name: &str,
    text: &str,
) {
    input_values.insert(event_name.to_string(), text.to_string());
}
/// Convert IcedSize to iced::Length
/// PLAN-095 T-03: 百分比尺寸 → FillPortion 单位（×10 精度，100% = 1000）。
/// 语义前提： siblings 同为 portion（浮层三段装配保证）；普通 Shrink 父
/// 语境退化为占满（记录在案）。
pub(crate) fn percent_fill_units(v: f32) -> u16 {
    (v * 10.0).round().clamp(1.0, 1000.0) as u16
}

pub(super) fn iced_length(size: &IcedSize) -> iced::Length {
    match size {
        IcedSize::Full => iced::Length::Fill,
        // PLAN-663 C1a: 视口单位缺省=满窗(Fill,历史行为)。定高(px)嵌入边界
        // 子树内已在渲染前被 rewrite_viewport_units 重写为 Fixed(边界高)。
        IcedSize::Screen => iced::Length::Fill,
        IcedSize::FillPortion(n) => iced::Length::FillPortion(*n),
        IcedSize::Fixed(px) => iced::Length::Fixed(*px),
        // PLAN-526 T27：w-auto/h-auto = hug 内容。
        IcedSize::Shrink => iced::Length::Shrink,
        // PLAN-095 T-03: 百分比 → FillPortion（浮层三段装配下=精确份额）。
        IcedSize::Percent(v) => iced::Length::FillPortion(percent_fill_units(*v)),
    }
}
/// PLAN-051 P2 追加（composer 输入框命中区）: textarea 编辑器高度解析——
/// height prop 优先;缺省时消费 style 高度(h-full → Fill,min-h → Fixed),
/// 均无才落历史缺省 30px。此前 style 高度不消费:input-compose 容器经
/// min-h 消费后有 80px 可见框,而内部 editor 恒 30px 悬在顶部——用户点
/// 击框中下部全部落在容器上,无光标无输入(musk chats composer 现场)。
pub(super) fn textarea_editor_height(
    height_prop: Option<u16>,
    style: Option<&Style>,
) -> iced::Length {
    if let Some(h) = height_prop {
        return iced::Length::Fixed(h as f32);
    }
    if let Some(s) = style {
        let is = IcedStyle::from_style(s);
        if let Some(ref h) = is.height {
            return iced_length(h);
        }
        if let Some(mh) = is.min_height {
            return if mh >= 9999.0 {
                iced::Length::Fill
            } else {
                iced::Length::Fixed(mh)
            };
        }
    }
    iced::Length::Fixed(30.0)
}

/// Convert IcedAlign to iced::alignment::Horizontal (for Column's align_x)
pub(super) fn iced_alignment_horizontal(align: IcedAlign) -> iced::alignment::Horizontal {
    match align {
        IcedAlign::Start => iced::alignment::Horizontal::Left,
        IcedAlign::Center => iced::alignment::Horizontal::Center,
        IcedAlign::End => iced::alignment::Horizontal::Right,
    }
}

/// Convert IcedAlign to iced::alignment::Vertical (for Row's align_y)
pub(super) fn iced_alignment_vertical(align: IcedAlign) -> iced::alignment::Vertical {
    match align {
        IcedAlign::Start => iced::alignment::Vertical::Top,
        IcedAlign::Center => iced::alignment::Vertical::Center,
        IcedAlign::End => iced::alignment::Vertical::Bottom,
    }
}

/// Extension trait for Component to add Iced-compatible view method
///
/// This allows components to be used directly with `iced::run()`.
pub trait ComponentIced: Component {
    /// Iced-compatible view function
    fn view_iced(&self) -> iced::Element<'static, Self::Msg>;

    /// Iced-compatible update function (delegates to on())
    fn update(&mut self, msg: Self::Msg) {
        self.on(msg);
    }

    /// Iced subscription, built from the backend-neutral `tick_interval_ms()`.
    /// Plan 365 W1 follow-up: moved here from `Component::subscription()` to
    /// de-ice the core trait.
    fn subscription(&self) -> iced::Subscription<Self::Msg> {
        iced::Subscription::none()
    }
}

// Blanket implementation for all Component types
impl<T: Component> ComponentIced for T
where
    T::Msg: Clone + Debug + 'static,
{
    fn view_iced(&self) -> iced::Element<'static, T::Msg> {
        // PLAN-663 C1c: rust 组件根入口同样重写视口单位（Plan 319 双入口同口径）。
        let mut view = self.view();
        rewrite_viewport_units(&mut view);
        // PLAN-132（AC-05）：组件根入口的键盘焦点遍历（Tab/Shift+Tab）。iced
        // 0.14 没有内置遍历，不包这一层时按 Tab 没有任何反应。
        // PLAN-132（AC-09）：窗口根宿主——其中的模态弹层（Sheet/Dialog）以整窗为宿主。
        let host = crate::ui::iced::popover::VirtualWindowScope::window_host(
            crate::ui::iced::focus_target::with_input_focus_frame(|| view.into_iced()),
        );
        crate::ui::iced::keyboard_navigation::KeyboardNavigation::new(host).into()
    }
}

/// Run an auto-ui Component with Iced backend
///
/// This is the unified entry point for running UI applications with Iced.
/// Wires up the component's `subscription()` for periodic events (e.g., .Tick).
/// 002 §4 E0080 顺手修(PLAN-009 T8,R4 预授权 ≤1 人日):iced 0.14 的
/// `Subscription::map` 在 const 期检查闭包零尺寸(`check_zero_sized`),
/// 原 tick 实现 `move |_| msg.clone()` 捕获运行时消息必然编译炸(任何
/// 带 tick 的 rust-mode 应用均触发,即"两示例同炸")。改走内部包装:
/// 订阅以**枚举变体构造器**(零捕获)发 `Tick`,update 侧再经
/// `tick_msg()` 在运行时铸造真实消息。
pub fn run_app<C>() -> AppResult<()>
where
    C: Component + Default + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    run_app_with_title::<C>(None)
}

/// PLAN-010 T5: run_app with an explicit window title. iced's application
/// builder otherwise falls back to its default title ("Auto Lang - Iced"),
/// which leaks into replicated apps (at-gen). `None` keeps the historical
/// default. This is the application-chain title surface (待澄清④: 最小改,
/// 不动 VM 轨).
pub fn run_app_with_title<C>(title: Option<&str>) -> AppResult<()>
where
    C: Component + Default + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    run_app_window::<C>(title, None)
}

pub fn run_app_with_theme<C>(theme: iced::Theme) -> AppResult<()>
where
    C: Component + Default + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    run_app_window::<C>(None, Some(theme))
}

fn run_app_window<C>(title: Option<&str>, theme: Option<iced::Theme>) -> AppResult<()>
where
    C: Component + Default + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    if let Some(t) = title {
        let t: String = t.to_string();
        // PLAN-022 T-03:窗口尺寸面启动种子——thread_local 先落 startup 值,
        // 开窗后由 WindowResized 漏斗保活(无 resize 事件也有正确初值)。
        let seed = startup_window_size();
        crate::ui::style::theme::set_window_width(seed.width);
        crate::ui::style::theme::set_window_height(seed.height);
        return iced::application(
            TickWrap::<C>::default,
            TickWrap::<C>::update,
            view_wrapped::<C>,
        )
        .subscription(|c: &TickWrap<C>| {
            // Plan 407: tick 订阅(修复后形态,见上注)。
            let tick = if let Some(ms) = c.inner.tick_interval_ms() {
                iced::time::every(std::time::Duration::from_millis(ms as u64))
                    .map(|_| TickWrapMsg::<C::Msg>::Tick)
            } else {
                iced::Subscription::none()
            };
            // PLAN-022 T-03:窗口尺寸面(Resized → thread_local,见枚举注)。
            let win = iced::event::listen_with(|event, _status, _window_id| match event {
                #[cfg(windows)]
                iced::Event::Window(iced::window::Event::Opened { .. }) => {
                    Some(TickWrapMsg::WindowOpened(_window_id))
                }
                iced::Event::Window(iced::window::Event::Focused) => {
                    Some(TickWrapMsg::WindowFocused)
                }
                iced::Event::Window(iced::window::Event::FileHovered(path)) => {
                    Some(TickWrapMsg::FileHovered(path))
                }
                iced::Event::Window(iced::window::Event::FileDropped(path)) => {
                    Some(TickWrapMsg::FileDropped(path))
                }
                iced::Event::Window(iced::window::Event::FilesHoveredLeft) => {
                    Some(TickWrapMsg::FilesHoveredLeft)
                }
                iced::Event::Window(iced::window::Event::Resized(size)) => {
                    Some(TickWrapMsg::<C::Msg>::WindowResized(
                        size.width,
                        size.height,
                    ))
                }
                _ => None,
            });
            // A titled, event-only app has no timer to drain its opt-in MCP queue.
            iced::Subscription::batch(vec![
                tick,
                win,
                c.keyboard_subscription(),
                c.wake_subscription(),
                c.mcp_subscription(),
            ])
        })
        .window(iced::window::Settings {
            size: seed,
            level: startup_window_level(),
            position: startup_window_position().unwrap_or_default(),
            decorations: startup_window_decorations(),
            transparent: startup_window_transparent(),
            #[cfg(windows)]
            visible: !C::native_accessibility_enabled(),
            ..Default::default()
        })
        // Plan 411 P1-C: 内嵌 Inter 三字重 + 默认 family(中文字形回退系统)。
        .font(INTER_FONT_REGULAR)
        .font(INTER_FONT_MEDIUM)
        .font(INTER_FONT_SEMIBOLD)
        .default_font(INTER_FONT)
        .title(title_fn::<C>(t))
        .theme(move |_: &TickWrap<C>| theme.clone())
        .style(|_, theme| iced::theme::Style {
            background_color: if startup_window_transparent() {
                iced::Color::TRANSPARENT
            } else {
                theme.palette().background
            },
            text_color: theme.palette().text,
        })
        .run()
        .map_err(|e| e.into());
    }
    let seed = startup_window_size();
    crate::ui::style::theme::set_window_width(seed.width);
    crate::ui::style::theme::set_window_height(seed.height);
    iced::application(
        TickWrap::<C>::default,
        TickWrap::<C>::update,
        view_wrapped::<C>,
    )
    .subscription(|c: &TickWrap<C>| {
        let tick = if let Some(ms) = c.inner.tick_interval_ms() {
            iced::time::every(std::time::Duration::from_millis(ms as u64))
                .map(|_| TickWrapMsg::<C::Msg>::Tick)
        } else {
            iced::Subscription::none()
        };
        // PLAN-022 T-03:窗口尺寸面(Resized → thread_local,见枚举注)。
        let win = iced::event::listen_with(|event, _status, _window_id| match event {
            #[cfg(windows)]
            iced::Event::Window(iced::window::Event::Opened { .. }) => {
                Some(TickWrapMsg::WindowOpened(_window_id))
            }
            iced::Event::Window(iced::window::Event::Focused) => {
                Some(TickWrapMsg::WindowFocused)
            }
            iced::Event::Window(iced::window::Event::FileHovered(path)) => {
                Some(TickWrapMsg::FileHovered(path))
            }
            iced::Event::Window(iced::window::Event::FileDropped(path)) => {
                Some(TickWrapMsg::FileDropped(path))
            }
            iced::Event::Window(iced::window::Event::FilesHoveredLeft) => {
                Some(TickWrapMsg::FilesHoveredLeft)
            }
            iced::Event::Window(iced::window::Event::Resized(size)) => Some(
                TickWrapMsg::<C::Msg>::WindowResized(size.width, size.height),
            ),
            _ => None,
        });
        iced::Subscription::batch(vec![
            tick,
            win,
            c.keyboard_subscription(),
            c.wake_subscription(),
            c.mcp_subscription(),
        ])
    })
    .window(iced::window::Settings {
        size: seed,
        level: startup_window_level(),
        position: startup_window_position().unwrap_or_default(),
        decorations: startup_window_decorations(),
        transparent: startup_window_transparent(),
        #[cfg(windows)]
        visible: !C::native_accessibility_enabled(),
        ..Default::default()
    })
    .font(INTER_FONT_REGULAR)
    .font(INTER_FONT_MEDIUM)
    .font(INTER_FONT_SEMIBOLD)
    .default_font(INTER_FONT)
    // pac.at `title`（`auto run` 注入 AUTO_VM_TITLE）；缺省不落到 iced 按类型名
    // 拼出的默认标题。
    .title(title_fn::<C>(window_title("Auto UI".to_owned())))
    .theme(move |_: &TickWrap<C>| theme.clone())
    .style(|_, theme| iced::theme::Style {
        background_color: if startup_window_transparent() {
            iced::Color::TRANSPARENT
        } else {
            theme.palette().background
        },
        text_color: theme.palette().text,
    })
    .run()
    .map_err(|e| e.into())
}

/// PLAN-010 T5: 标题闭包(HRTB 由具名 fn 承载,闭包推断不过——同 view_wrapped)。
fn title_fn<C: Component>(t: String) -> impl Fn(&TickWrap<C>) -> String {
    move |_| t.clone()
}

/// 包装组件的 view 转发(HRTB 由具名 fn 承载,闭包推断不过)。
fn view_wrapped<'a, C>(component: &'a TickWrap<C>) -> iced::Element<'a, TickWrapMsg<C::Msg>>
where
    C: Component + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    let inner_view = component.inner.view();
    if let Some(ref mcp_shared) = component.mcp_shared {
        let tree = view_to_vtree_with_paths(inner_view.clone(), |_| None);
        let snap = crate::ui::mcp_server::StyledNodeSnapshot {
            widget_name: component.mcp_widget_name.clone(),
            vtree: tree,
            computed: std::collections::HashMap::new(),
        };
        if let Ok(mut mcp) = mcp_shared.lock() {
            mcp.set_styled_vtree(snap);
            mcp.set_state(component.inner.state_snapshot());
            mcp.set_key_bindings(component.inner.key_bindings());
        }
        let now_ms = crate::ui::sched_diag::sched_diag_t0().elapsed().as_millis() as u64;
        let _ = crate::ui::mcp_server::frame_heartbeat_tick(now_ms);
    }
    let view = inner_view.into_iced().map(TickWrapMsg::Inner);
    #[cfg(all(windows, feature = "ace-bridge"))]
    if crate::ui::iced::native_pointer_time::enabled() {
        return iced::widget::mouse_area(view)
            .with_left_press_time(crate::ui::iced::native_pointer_time::next_left_press)
            .into();
    }
    view
}

/// run_app 的内部消息包装:Tick 由订阅发射,update 时转铸真实 tick 消息。
#[derive(Clone, Debug)]
enum TickWrapMsg<M: Clone + Debug> {
    Inner(M),
    Tick,
    McpPoll,
    Key(String),
    #[cfg(windows)]
    WindowOpened(iced::window::Id),
    WindowFocused,
    ClipboardSynced(Option<String>),
    FileHovered(std::path::PathBuf),
    FileDropped(std::path::PathBuf),
    FilesHoveredLeft,
    /// PLAN-022 T-03 窗口尺寸面(逻辑 px):iced Resized 事件直通。普通
    /// run_app 路径不走 dynamic_view_impl 的尺寸同步——theme thread_local
    /// 停在默认 1024×768,mux_window_width/height(020 T-00b D7 面)读到
    /// 假值 → 分屏矩形投影 px 类几何全错(021 T-07 右面板错位蓝屏的定界
    /// 根因,evidence/022/t00-decision.md §3)。
    WindowResized(f32, f32),
    /// PLAN-1134（D-1134-07）：后端完成唤醒——在途请求/包车道 owner 落地时
    /// 由工作线程发出，空闲宿主据此立刻走一拍并重绘，不必等计时器。
    BackendWake,
    /// PLAN-1135: the scroll geometry of the last frame, read by an iced operation.
    #[cfg(feature = "ace-bridge")]
    ViewportMeasured(String),
}

static TICK_WRAP_MCP_GATE: std::sync::Mutex<
    Option<std::sync::Arc<crate::ui::mcp_server::ActionGate>>,
> = std::sync::Mutex::new(None);

/// run_app 的内部组件包装(DevToolsWrapper 同款手法,不动 VM 轨)。
struct TickWrap<C: Component> {
    inner: C,
    #[cfg(windows)]
    accessible_window: Option<iced::window::Id>,
    mcp_shared: Option<crate::ui::mcp_server::SharedStateHandle>,
    mcp_widget_name: String,
}

impl<C: Component + Debug> Debug for TickWrap<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TickWrap")
            .field("inner", &self.inner)
            .field("mcp_widget_name", &self.mcp_widget_name)
            .finish()
    }
}

pub(crate) fn component_shortcut_key(
    key: iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
) -> Option<String> {
    use iced::keyboard::{key::Named, Key};

    if modifiers.logo() {
        return None;
    }

    let ctrl = modifiers.control();
    let alt = modifiers.alt();
    let shift = modifiers.shift();

    // Preserve the authored PLAN-1118 Ctrl+Space and plain Space/Tab names.
    if ctrl && !alt && !shift && matches!(key, Key::Named(Named::Space)) {
        return Some("Ctrl+ ".to_owned());
    }

    let mut prefix = String::new();
    if ctrl {
        prefix.push_str("Ctrl+");
    }
    if alt {
        prefix.push_str("Alt+");
    }
    if shift {
        prefix.push_str("Shift+");
    }

    match key {
        Key::Named(named) => {
            let base = match named {
                Named::Tab => "Tab",
                Named::Enter => "Enter",
                Named::Escape => "Escape",
                Named::Backspace => "Backspace",
                Named::Delete => "Delete",
                Named::Space if !ctrl && !alt && !shift => " ",
                Named::Space => "Space",
                Named::ArrowLeft => "ArrowLeft",
                Named::ArrowRight => "ArrowRight",
                Named::ArrowUp => "ArrowUp",
                Named::ArrowDown => "ArrowDown",
                Named::Home => "Home",
                Named::End => "End",
                Named::PageUp => "PageUp",
                Named::PageDown => "PageDown",
                Named::F1 => "F1",
                Named::F2 => "F2",
                Named::F3 => "F3",
                Named::F4 => "F4",
                Named::F5 => "F5",
                Named::F6 => "F6",
                Named::F7 => "F7",
                Named::F8 => "F8",
                Named::F9 => "F9",
                Named::F10 => "F10",
                Named::F11 => "F11",
                Named::F12 => "F12",
                _ => return None,
            };
            if prefix.is_empty() {
                Some(base.to_owned())
            } else {
                prefix.push_str(base);
                Some(prefix)
            }
        }
        Key::Character(character) => {
            let mut chars = character.chars();
            let (Some(first), None) = (chars.next(), chars.next()) else {
                return None;
            };
            if !ctrl && !alt {
                return Some(character.to_string());
            }
            if first.is_ascii_alphabetic() {
                prefix.push(first.to_ascii_uppercase());
                return Some(prefix);
            }
            if first.is_ascii_digit() {
                prefix.push(first);
                return Some(prefix);
            }
            let (base, keep_shift) = match first {
                '=' | '+' => ('=', false),
                '-' | '_' => ('-', false),
                ',' => (',', false),
                '[' | '{' => ('[', true),
                ']' | '}' => (']', true),
                '\\' | '|' => ('\\', true),
                '/' => ('/', false),
                _ => return None,
            };
            let mut mod_prefix = String::new();
            if ctrl {
                mod_prefix.push_str("Ctrl+");
            }
            if alt {
                mod_prefix.push_str("Alt+");
            }
            if shift && keep_shift {
                mod_prefix.push_str("Shift+");
            }
            mod_prefix.push(base);
            Some(mod_prefix)
        }
        _ => None,
    }
}

/// Global browser-level shortcuts that text inputs never consume and therefore
/// should still fire when `iced::event::Status::Captured`.
/// Components that do not bind a shortcut simply return `None` from `key_message`.
pub(crate) fn is_global_shortcut_when_captured(shortcut: &str) -> bool {
    if matches!(
        shortcut,
        "F1" | "F2"
            | "F3"
            | "Shift+F3"
            | "F4"
            | "F5"
            | "F6"
            | "F7"
            | "Shift+F7"
            | "F8"
            | "F9"
            | "F10"
            | "F11"
            | "F12"
            | "Shift+Escape"
            | "Ctrl+Tab"
            | "Ctrl+Shift+Tab"
            | "Ctrl+PageUp"
            | "Ctrl+PageDown"
            | "Ctrl+Shift+PageUp"
            | "Ctrl+Shift+PageDown"
            | "Alt+ArrowLeft"
            | "Alt+ArrowRight"
            | "Alt+ArrowUp"
            | "Alt+ArrowDown"
            | "Alt+Shift+ArrowDown"
            | "Alt+J"
            | "Ctrl+Alt+ArrowUp"
            | "Ctrl+Alt+ArrowDown"
            | "Ctrl+Alt+ArrowLeft"
            | "Ctrl+Alt+ArrowRight"
            | "Ctrl+Alt+Shift+ArrowUp"
            | "Ctrl+Alt+Shift+ArrowDown"
            | "Ctrl+Alt+Shift+ArrowLeft"
            | "Ctrl+Alt+Shift+ArrowRight"
            | "Ctrl+Shift+L"
            | "Alt+Home"
            | "Alt+D"
            | "Ctrl+T"
            | "Ctrl+Shift+T"
            | "Ctrl+W"
            | "Ctrl+N"
            | "Ctrl+Shift+N"
            | "Ctrl+L"
            | "Ctrl+G"
            | "Ctrl+H"
            | "Ctrl+J"
            | "Ctrl+D"
            | "Ctrl+F"
            | "Ctrl+Shift+F"
            | "Ctrl+O"
            | "Ctrl+S"
            | "Ctrl+Shift+S"
            | "Ctrl+R"
            | "Ctrl+Shift+R"
            | "Ctrl+P"
            | "Ctrl+Shift+P"
            | "Ctrl+Shift+O"
            | "Ctrl+/"
            | "Ctrl+["
            | "Ctrl+]"
            | "Ctrl+Shift+\\"
            | "Ctrl+Shift+["
            | "Ctrl+Shift+]"
            | "Ctrl+K"
            | "Ctrl+Shift+A"
            | "Ctrl+,"
            | "Ctrl+\\"
            | "Ctrl+Shift+B"
            | "Ctrl+Shift+I"
            | "Ctrl+="
            | "Ctrl+-"
            | "Ctrl+0"
            | "Ctrl+1"
            | "Ctrl+2"
            | "Ctrl+3"
            | "Ctrl+4"
            | "Ctrl+5"
            | "Ctrl+6"
            | "Ctrl+7"
            | "Ctrl+8"
            | "Ctrl+9"
    ) {
        return true;
    }
    shortcut.starts_with("Ctrl+F") && shortcut.len() >= 7 && shortcut[6..].chars().all(|c| c.is_ascii_digit())
}

#[test]
fn p122_component_subscription_preserves_ctrl_space() {
    use iced::keyboard::{key::Named, Key, Modifiers};

    let space = Key::Named(Named::Space);
    assert_eq!(
        component_shortcut_key(space.clone(), Modifiers::CTRL).as_deref(),
        Some("Ctrl+ "),
    );
    assert_eq!(
        component_shortcut_key(space.clone(), Modifiers::empty()).as_deref(),
        Some(" "),
    );
    assert_eq!(component_shortcut_key(space, Modifiers::LOGO), None);
    assert_eq!(
        component_shortcut_key(Key::Character("d".into()), Modifiers::CTRL).as_deref(),
        Some("Ctrl+D"),
    );
    assert_eq!(
        component_shortcut_key(Key::Character("f".into()), Modifiers::CTRL | Modifiers::SHIFT).as_deref(),
        Some("Ctrl+Shift+F"),
    );
    assert_eq!(
        component_shortcut_key(Key::Named(Named::F3), Modifiers::empty()).as_deref(),
        Some("F3"),
    );
    assert_eq!(
        component_shortcut_key(Key::Named(Named::F3), Modifiers::SHIFT).as_deref(),
        Some("Shift+F3"),
    );
    assert_eq!(
        component_shortcut_key(Key::Character("g".into()), Modifiers::CTRL).as_deref(),
        Some("Ctrl+G"),
    );
    assert_eq!(
        component_shortcut_key(Key::Named(Named::Tab), Modifiers::CTRL).as_deref(),
        Some("Ctrl+Tab"),
    );
    assert_eq!(
        component_shortcut_key(
            Key::Named(Named::Tab),
            Modifiers::CTRL | Modifiers::SHIFT
        )
        .as_deref(),
        Some("Ctrl+Shift+Tab"),
    );
    assert_eq!(
        component_shortcut_key(
            Key::Character("t".into()),
            Modifiers::CTRL | Modifiers::SHIFT
        )
        .as_deref(),
        Some("Ctrl+Shift+T"),
    );
    assert_eq!(
        component_shortcut_key(Key::Character("1".into()), Modifiers::CTRL).as_deref(),
        Some("Ctrl+1"),
    );
    assert_eq!(
        component_shortcut_key(Key::Character("9".into()), Modifiers::CTRL).as_deref(),
        Some("Ctrl+9"),
    );
    assert_eq!(
        component_shortcut_key(Key::Character("=".into()), Modifiers::CTRL).as_deref(),
        Some("Ctrl+="),
    );
    assert_eq!(
        component_shortcut_key(
            Key::Character("+".into()),
            Modifiers::CTRL | Modifiers::SHIFT
        )
        .as_deref(),
        Some("Ctrl+="),
    );
    assert_eq!(
        component_shortcut_key(Key::Character("-".into()), Modifiers::CTRL).as_deref(),
        Some("Ctrl+-"),
    );
    assert_eq!(
        component_shortcut_key(Key::Character(",".into()), Modifiers::CTRL).as_deref(),
        Some("Ctrl+,"),
    );
    assert_eq!(
        component_shortcut_key(Key::Character("\\".into()), Modifiers::CTRL).as_deref(),
        Some("Ctrl+\\"),
    );
    assert_eq!(
        component_shortcut_key(Key::Named(Named::ArrowLeft), Modifiers::ALT).as_deref(),
        Some("Alt+ArrowLeft"),
    );
    assert_eq!(
        component_shortcut_key(Key::Character("d".into()), Modifiers::ALT).as_deref(),
        Some("Alt+D"),
    );
    assert_eq!(
        component_shortcut_key(Key::Named(Named::F5), Modifiers::empty()).as_deref(),
        Some("F5"),
    );
    assert_eq!(
        component_shortcut_key(Key::Named(Named::F5), Modifiers::CTRL).as_deref(),
        Some("Ctrl+F5"),
    );
    assert_eq!(
        component_shortcut_key(Key::Named(Named::F6), Modifiers::empty()).as_deref(),
        Some("F6"),
    );
    assert_eq!(
        component_shortcut_key(Key::Named(Named::F11), Modifiers::empty()).as_deref(),
        Some("F11"),
    );
    assert_eq!(
        component_shortcut_key(Key::Named(Named::F12), Modifiers::empty()).as_deref(),
        Some("F12"),
    );
    assert_eq!(
        component_shortcut_key(Key::Named(Named::Escape), Modifiers::SHIFT).as_deref(),
        Some("Shift+Escape"),
    );
    assert!(is_global_shortcut_when_captured("Ctrl+Tab"));
    assert!(is_global_shortcut_when_captured("Ctrl+Shift+A"));
    assert!(is_global_shortcut_when_captured("Ctrl+Shift+Tab"));
    assert!(is_global_shortcut_when_captured("Ctrl+F4"));
    assert!(is_global_shortcut_when_captured("F3"));
    assert!(is_global_shortcut_when_captured("Shift+F3"));
    assert!(is_global_shortcut_when_captured("Ctrl+G"));
    assert!(is_global_shortcut_when_captured("Ctrl+Shift+F"));
    assert!(is_global_shortcut_when_captured("F5"));
    assert!(!is_global_shortcut_when_captured("Ctrl+C"));
    assert!(!is_global_shortcut_when_captured("Ctrl+V"));
    assert!(!is_global_shortcut_when_captured("Escape"));
    assert!(!is_global_shortcut_when_captured("Tab"));
}

#[test]
fn m7_palette_ctrl_shift_p_and_ctrl_p_global_shortcuts() {
    use iced::keyboard::{Key, Modifiers};
    assert!(is_global_shortcut_when_captured("Ctrl+P"));
    assert!(is_global_shortcut_when_captured("Ctrl+Shift+P"));
    assert_eq!(
        component_shortcut_key(Key::Character("p".into()), Modifiers::CTRL | Modifiers::SHIFT)
            .as_deref(),
        Some("Ctrl+Shift+P"),
    );
    assert_eq!(
        component_shortcut_key(Key::Character("p".into()), Modifiers::CTRL).as_deref(),
        Some("Ctrl+P"),
    );
}

#[test]
fn m7_symbols_ctrl_shift_o_and_alt_arrows_global_shortcuts() {
    assert!(is_global_shortcut_when_captured("Ctrl+Shift+O"));
    assert!(is_global_shortcut_when_captured("Alt+ArrowLeft"));
    assert!(is_global_shortcut_when_captured("Alt+ArrowRight"));
}

#[test]
fn m7_line_edit_shortcuts_and_shifted_punctuation() {
    use iced::keyboard::{key::Named, Key, Modifiers};
    let ctrl = Modifiers::CTRL;
    let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
    assert_eq!(component_shortcut_key(Key::Character("/".into()), ctrl).as_deref(), Some("Ctrl+/"));
    assert_eq!(component_shortcut_key(Key::Character("[".into()), ctrl).as_deref(), Some("Ctrl+["));
    assert_eq!(component_shortcut_key(Key::Character("]".into()), ctrl).as_deref(), Some("Ctrl+]"));
    assert_eq!(component_shortcut_key(Key::Character("{".into()), ctrl_shift).as_deref(), Some("Ctrl+Shift+["));
    assert_eq!(component_shortcut_key(Key::Character("[".into()), ctrl_shift).as_deref(), Some("Ctrl+Shift+["));
    assert_eq!(component_shortcut_key(Key::Character("}".into()), ctrl_shift).as_deref(), Some("Ctrl+Shift+]"));
    assert_eq!(component_shortcut_key(Key::Character("]".into()), ctrl_shift).as_deref(), Some("Ctrl+Shift+]"));
    assert_eq!(component_shortcut_key(Key::Character("|".into()), ctrl_shift).as_deref(), Some("Ctrl+Shift+\\"));
    assert_eq!(component_shortcut_key(Key::Character("\\".into()), ctrl_shift).as_deref(), Some("Ctrl+Shift+\\"));
    assert_eq!(component_shortcut_key(Key::Character("+".into()), ctrl_shift).as_deref(), Some("Ctrl+="));
    assert_eq!(component_shortcut_key(Key::Named(Named::ArrowUp), Modifiers::ALT).as_deref(), Some("Alt+ArrowUp"));
    assert_eq!(component_shortcut_key(Key::Named(Named::ArrowDown), Modifiers::ALT | Modifiers::SHIFT).as_deref(), Some("Alt+Shift+ArrowDown"));
    for sc in [
        "Ctrl+/", "Ctrl+[", "Ctrl+]", "Alt+ArrowUp", "Alt+ArrowDown",
        "Alt+Shift+ArrowDown", "Ctrl+Shift+\\", "Ctrl+Shift+[", "Ctrl+Shift+]",
    ] {
        assert!(is_global_shortcut_when_captured(sc), "missing global shortcut: {sc}");
    }
}

#[test]
fn test_plan043_split_pane_global_shortcuts() {
    use iced::keyboard::{key::Named, Key, Modifiers};
    let ctrl_alt = Modifiers::CTRL | Modifiers::ALT;
    assert_eq!(
        component_shortcut_key(Key::Named(Named::ArrowLeft), ctrl_alt).as_deref(),
        Some("Ctrl+Alt+ArrowLeft")
    );
    assert_eq!(
        component_shortcut_key(Key::Named(Named::ArrowRight), ctrl_alt).as_deref(),
        Some("Ctrl+Alt+ArrowRight")
    );
    for sc in [
        "Ctrl+1",
        "Ctrl+2",
        "Ctrl+\\",
        "F6",
        "Ctrl+Alt+ArrowLeft",
        "Ctrl+Alt+ArrowRight",
    ] {
        assert!(is_global_shortcut_when_captured(sc), "missing global shortcut: {sc}");
    }
}

#[test]
fn m6_daily_component_shortcut_key_preserves_shift_and_named_keys() {
    use iced::keyboard::{key::Named, Key, Modifiers};
    let ctrl = Modifiers::CTRL;
    let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
    assert_eq!(component_shortcut_key(Key::Character("s".into()), ctrl), Some("Ctrl+S".into()));
    assert_eq!(component_shortcut_key(Key::Character("S".into()), ctrl_shift), Some("Ctrl+Shift+S".into()));
    assert_eq!(component_shortcut_key(Key::Named(Named::Tab), ctrl), Some("Ctrl+Tab".into()));
    assert_eq!(component_shortcut_key(Key::Named(Named::Tab), ctrl_shift), Some("Ctrl+Shift+Tab".into()));
    assert_eq!(component_shortcut_key(Key::Named(Named::F3), Modifiers::SHIFT), Some("Shift+F3".into()));
    assert!(is_global_shortcut_when_captured("Ctrl+Shift+S"));
    assert!(is_global_shortcut_when_captured("Ctrl+Shift+T"));
    assert!(is_global_shortcut_when_captured("Ctrl+W"));
}

impl<C: Component + 'static> TickWrap<C>
where
    C::Msg: Clone + Debug + Send + 'static,
{
    /// PLAN-1134（D-1134-07）：完成唤醒订阅。没有完成时这条流一直空转在
    /// `notified().await` 上（不占 CPU）；一有完成就叫醒事件循环。
    fn wake_subscription(&self) -> iced::Subscription<TickWrapMsg<C::Msg>> {
        #[cfg(feature = "ace-bridge")]
        {
            iced::Subscription::run_with(0u64, |_| {
                use iced_futures::futures::stream::StreamExt;
                let notify = crate::ui::ace_node_desktop::backend_wake_handle();
                iced_futures::futures::stream::unfold((), move |_| {
                    let notify = notify.clone();
                    async move {
                        notify.notified().await;
                        Some(((), ()))
                    }
                })
                .map(|_| TickWrapMsg::<C::Msg>::BackendWake)
                .boxed()
            })
        }
        #[cfg(not(feature = "ace-bridge"))]
        {
            iced::Subscription::none()
        }
    }

    fn keyboard_subscription(&self) -> iced::Subscription<TickWrapMsg<C::Msg>> {
        if self.inner.key_bindings().is_empty() {
            return iced::Subscription::none();
        }
        iced::event::listen_with(|event, status, _window_id| {
            let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, repeat, .. }) =
                event
            else {
                return None;
            };
            if repeat {
                return None;
            }
            let shortcut = component_shortcut_key(key, modifiers)?;
            if status == iced::event::Status::Captured && !is_global_shortcut_when_captured(&shortcut) {
                return None;
            }
            Some(TickWrapMsg::Key(shortcut))
        })
    }

    fn mcp_subscription(&self) -> iced::Subscription<TickWrapMsg<C::Msg>> {
        if self.mcp_shared.is_some() {
            iced::time::every(std::time::Duration::from_millis(16)).map(|_| TickWrapMsg::McpPoll)
        } else {
            iced::Subscription::none()
        }
    }

    fn drain_mcp(&mut self) -> iced::Task<TickWrapMsg<C::Msg>> {
        let Some(ref mcp_shared) = self.mcp_shared else {
            return iced::Task::none();
        };
        let now_ms = crate::ui::sched_diag::sched_diag_t0().elapsed().as_millis() as u64;
        let _ = crate::ui::mcp_server::frame_heartbeat_tick(now_ms);
        let gate = TICK_WRAP_MCP_GATE
            .lock()
            .ok()
            .and_then(|g| g.clone());
        if let Some(gate) = gate {
            while let Ok(action) = gate.try_recv() {
                let value_str = action.value.unwrap_or_default();
                match action.target {
                    crate::ui::mcp_server::ActionTarget::Path { path } => {
                        let view = self.inner.view();
                        if let Some(target) = find_view_by_path_generic(&view, &path) {
                            let action_str = action.action.to_string();
                            if !value_str.is_empty()
                                && matches!(action_str.as_str(), "type_text" | "clear")
                            {
                                INPUT_TEXT.with(|t| *t.borrow_mut() = value_str.clone());
                            }
                            if let Some(m) =
                                extract_handler_from_view(target, &action_str, &value_str)
                            {
                                self.inner.on(m);
                                if let Some(tick) = self.inner.tick_msg() {
                                    self.inner.on(tick);
                                }
                            }
                        }
                    }
                    crate::ui::mcp_server::ActionTarget::Event { widget, event } => {
                        if event == "__focused_button_key" {
                            if let Ok(req) = serde_json::from_str::<
                                crate::ui::mcp_server::ScopedKeyRequest,
                            >(&value_str)
                            {
                                let view = self.inner.view();
                                let msg = extract_scoped_input_key_from_view(&view, &req.key);
                                if let Some(m) = msg {
                                    self.inner.on(m);
                                    if let Some(tick) = self.inner.tick_msg() {
                                        self.inner.on(tick);
                                    }
                                }
                            }
                            continue;
                        }
                        if event == "__activate_focused_control" {
                            let view = self.inner.view();
                            if let Some(m) = extract_scoped_input_key_from_view(&view, "enter") {
                                self.inner.on(m);
                                if let Some(tick) = self.inner.tick_msg() {
                                    self.inner.on(tick);
                                }
                            }
                            continue;
                        }
                        if event == "__modal_escape" {
                            let view = self.inner.view();
                            let msg = extract_modal_dismiss_from_view(&view)
                                .or_else(|| self.inner.key_message("Escape"));
                            if let Some(m) = msg {
                                self.inner.on(m);
                                if let Some(tick) = self.inner.tick_msg() {
                                    self.inner.on(tick);
                                }
                            }
                            continue;
                        }
                        let widget_event = format!("{widget}.{event}");
                        if widget_event.contains(".key_") {
                            if !value_str.is_empty() {
                                let view = self.inner.view();
                                let in_modal = crate::ui::modal::active_content_path(&view).is_some();
                                let scoped = mcp_key_to_scoped(&value_str)
                                    .and_then(|k| extract_scoped_input_key_from_view(&view, k));
                                let msg = if in_modal {
                                    if value_str == "Escape" {
                                        extract_modal_dismiss_from_view(&view)
                                            .or_else(|| self.inner.key_message(&value_str))
                                    } else {
                                        scoped
                                    }
                                } else {
                                    self.inner.key_message(&value_str).or(scoped)
                                };
                                if let Some(m) = msg {
                                    self.inner.on(m);
                                    if let Some(tick) = self.inner.tick_msg() {
                                        self.inner.on(tick);
                                    }
                                }
                            }
                        } else {
                            let event_name =
                                widget_event.rsplit('.').next().unwrap_or(&widget_event);
                            let bindings = self.inner.key_bindings();
                            let key = bindings.iter().find_map(|(key, handler)| {
                                let handler = handler.trim_start_matches('.');
                                let handler_name = handler.rsplit('.').next().unwrap_or(handler);
                                (handler_name == event_name).then(|| key.clone())
                            });
                            if let Some(key) = key {
                                if let Some(m) = self.inner.key_message(&key) {
                                    self.inner.on(m);
                                    if let Some(tick) = self.inner.tick_msg() {
                                        self.inner.on(tick);
                                    }
                                }
                            }
                        }
                    }
                    crate::ui::mcp_server::ActionTarget::Fixture { request_id } => {
                        let ack = self.inner.apply_mcp_fixture(&value_str);
                        if let Ok(mut mcp) = mcp_shared.lock() {
                            mcp.set_state(self.inner.state_snapshot());
                            mcp.finish_fixture(request_id, ack);
                        }
                    }
                }
            }
        }
        let req = mcp_shared
            .lock()
            .ok()
            .and_then(|mut mcp| mcp.take_screenshot_request());
        if let Some(req) = req {
            let reply_tx = std::sync::Arc::new(std::sync::Mutex::new(Some(req.reply_tx)));
            let name = req.name.clone();
            let baseline = req.baseline;
            let diff = req.diff;
            let threshold = req.threshold;
            return iced::window::oldest().then(move |maybe_id: Option<iced::window::Id>| {
                match maybe_id {
                    Some(id) => {
                        let reply_tx = reply_tx.clone();
                        let name = name.clone();
                        iced::window::size(id).then(move |size| {
                            if size.width <= 0.0 || size.height <= 0.0 {
                                if let Some(tx) = reply_tx.lock().unwrap().take() {
                                    let _ = tx.send(Err(
                                        "Screenshot skipped: window size is zero (minimized or not yet laid out)".to_string(),
                                    ));
                                }
                                return iced::Task::none();
                            }
                            let reply_tx = reply_tx.clone();
                            let name = name.clone();
                            iced::window::screenshot(id).then(move |ss: iced::window::Screenshot| {
                                let result = super::host::process_screenshot(
                                    &ss, &name, baseline, diff, threshold,
                                );
                                if let Some(tx) = reply_tx.lock().unwrap().take() {
                                    let _ = tx.send(result);
                                }
                                iced::Task::none()
                            })
                        })
                    }
                    None => {
                        if let Some(tx) = reply_tx.lock().unwrap().take() {
                            let _ = tx.send(Err("No window found".to_string()));
                        }
                        iced::Task::none()
                    }
                }
            });
        }
        iced::Task::none()
    }

    fn update(&mut self, msg: TickWrapMsg<C::Msg>) -> iced::Task<TickWrapMsg<C::Msg>> {
        crate::ui::frame_bench::note_frame_begin();
        let mut mcp_task = iced::Task::none();
        let mut extra_tasks: Vec<iced::Task<TickWrapMsg<C::Msg>>> = Vec::new();
        match msg {
            TickWrapMsg::Inner(m) => self.inner.on(m),
            TickWrapMsg::WindowFocused => {
                #[cfg(target_os = "linux")]
                extra_tasks.push(iced::clipboard::read().map(TickWrapMsg::ClipboardSynced));
            }
            TickWrapMsg::ClipboardSynced(Some(text)) => {
                crate::ui::clipboard::sync_host_clipboard(text);
            }
            TickWrapMsg::ClipboardSynced(None) => {}
            TickWrapMsg::FileHovered(path) => {
                if self.inner.on_file_hovered(&path) {
                    extra_tasks.push(iced_runtime::task::effect(iced_runtime::Action::Window(
                        iced_runtime::window::Action::RedrawAll,
                    )));
                }
            }
            TickWrapMsg::FileDropped(path) => {
                if self.inner.on_file_dropped(&path) {
                    extra_tasks.push(iced_runtime::task::effect(iced_runtime::Action::Window(
                        iced_runtime::window::Action::RedrawAll,
                    )));
                }
            }
            TickWrapMsg::FilesHoveredLeft => {
                if self.inner.on_files_hovered_left() {
                    extra_tasks.push(iced_runtime::task::effect(iced_runtime::Action::Window(
                        iced_runtime::window::Action::RedrawAll,
                    )));
                }
            }
            #[cfg(windows)]
            TickWrapMsg::WindowOpened(window) => {
                #[cfg(feature = "ace-bridge")]
                let pointer_clock = if crate::ui::iced::native_pointer_time::enabled() {
                    iced::window::run(window, |native| {
                        crate::ui::iced::native_pointer_time::attach(native);
                    }).discard()
                } else {
                    iced::Task::none()
                };
                #[cfg(not(feature = "ace-bridge"))]
                let pointer_clock = iced::Task::none();
                if C::native_accessibility_enabled() {
                    let tree = self.inner.native_accessibility_tree().unwrap_or_else(window_accessibility_root);
                    super::native_accessibility::set_typed_tree(window, tree);
                    self.accessible_window = Some(window);
                    return pointer_clock.chain(super::native_accessibility::install_task(window, true).discard());
                }
                return pointer_clock;
            }
            TickWrapMsg::Key(key) => {
                if let Some(message) = self.inner.key_message(&key) {
                    self.inner.on(message);
                }
            }
            // PLAN-1134（D-1134-07）：完成唤醒 = 立刻走一拍（结算 + 重绘），
            // 不等计时器；没有计时器的组件只重绘。
            TickWrapMsg::BackendWake => {
                if let Some(message) = self.inner.tick_msg() {
                    self.inner.on(message);
                }
            }
            // 运行时铸造真实 tick 消息(此处的值不进任何 const 上下文)。
            TickWrapMsg::Tick => {
                if host_exit_generation() > current_host_exit_since() {
                    return iced::exit();
                }
                #[cfg(windows)]
                if let Some(window) = self.accessible_window {
                    for request in super::native_accessibility::take_typed_actions(window) {
                        if let Some(message) = self.inner.native_accessibility_message(request) {
                            self.inner.on(message);
                        }
                    }
                }
                if let Some(m) = self.inner.tick_msg() {
                    self.inner.on(m);
                }
                for text in crate::ui::clipboard::take_pending_host_clipboard_writes() {
                    extra_tasks.push(iced::clipboard::write(text));
                }
                mcp_task = self.drain_mcp();
            }
            TickWrapMsg::McpPoll => {
                if host_exit_generation() > current_host_exit_since() {
                    return iced::exit();
                }
                mcp_task = self.drain_mcp();
            }
            // PLAN-022 T-03:update 与 view 同在主线程 → thread_local 写读
            // 同线程,下一拍 api.mux_window_* 即真值。退化尺寸(Windows 开窗
            // /过渡态 winit 会发 Resized(0,0))拒收——0 会把投影 px 全归零
            // (分屏面板全蓝实录),保号上次真值。
            #[cfg(feature = "ace-bridge")]
            TickWrapMsg::ViewportMeasured(json) => {
                #[cfg(feature = "ace-bridge")]
                crate::ui::ace_node_desktop::NodeDesktopBridge::deliver_viewport_geometry(&json);
                #[cfg(not(feature = "ace-bridge"))]
                let _ = json;
            }
            TickWrapMsg::WindowResized(w, h) => {
                if w >= 1.0 && h >= 1.0 {
                    crate::ui::style::theme::set_window_width(w);
                    crate::ui::style::theme::set_window_height(h);
                }
            }
        }
        // PLAN-1135: a frame that has viewport children asks for the scroll geometry.
        #[cfg(feature = "ace-bridge")]
        let viewport = crate::ui::ace_node_desktop::package_viewport::take_measure_request().then(|| {
            iced::advanced::widget::operate(crate::ui::iced::scroll_state_reader::ScrollStateReader::new())
                .map(|map| TickWrapMsg::ViewportMeasured(serde_json::to_string(&map).unwrap_or_default()))
        }).unwrap_or_else(iced::Task::none);
        #[cfg(not(feature = "ace-bridge"))]
        let viewport = iced::Task::none();
        let focus = self.inner.take_focus_request().map_or_else(iced::Task::none, |request| {
            let select_op = request.select_all_operation();
            let task = iced::advanced::widget::operate(request.operation());
            let task = if let Some(sel) = select_op {
                task.chain(iced::advanced::widget::operate(sel))
            } else {
                task
            };
            task.chain(iced_runtime::task::effect(iced_runtime::Action::Window(
                iced_runtime::window::Action::RedrawAll,
            )))
        });
        #[cfg(feature = "code-editor")]
        for (scroll_id, target_y) in crate::ui::code_editor::drain_caret_follows() {
            extra_tasks.push(
                iced::advanced::widget::operate(
                    iced::advanced::widget::operation::scrollable::scroll_to(
                        iced::widget::Id::from(scroll_id),
                        iced::widget::scrollable::AbsoluteOffset {
                            x: Some(0.0),
                            y: Some(target_y),
                        },
                    ),
                )
                .chain(iced_runtime::task::effect(iced_runtime::Action::Window(
                    iced_runtime::window::Action::RedrawAll,
                ))),
            );
        }
        #[cfg(feature = "ace-bridge")]
        if crate::ui::ace_widget_host::requested_exit_code().is_some() {
            return iced::exit();
        }
        #[cfg(windows)]
        if let Some(window) = self.accessible_window {
            let tree = self.inner.native_accessibility_tree().unwrap_or_else(window_accessibility_root);
            if super::native_accessibility::set_typed_tree(window, tree) {
                extra_tasks.push(super::native_accessibility::publish_typed(window));
            }
        }
        extra_tasks.extend([mcp_task, focus, viewport]);
        iced::Task::batch(extra_tasks)
    }
}

impl<C: Component + Default> Default for TickWrap<C> {
    fn default() -> Self {
        let inner = C::default();
        let mcp_widget_name = "App".to_string();
        let mcp_shared = std::env::var("AUTOUI_MCP_PORT")
            .ok()
            .and_then(|s| s.trim().parse::<u16>().ok())
            .map(|port| {
                let (shared, gate) =
                    crate::ui::mcp_server::start_mcp_server(mcp_widget_name.clone(), port);
                if let Ok(mut mcp) = shared.lock() {
                    mcp.set_backend_kind(if inner.supports_mcp_fixture() {
                        crate::ui::mcp_server::BackendKind::Vm
                    } else {
                        crate::ui::mcp_server::BackendKind::Rust
                    });
                }
                if let Ok(mut slot) = TICK_WRAP_MCP_GATE.lock() {
                    *slot = Some(gate);
                }
                let now_ms = crate::ui::sched_diag::sched_diag_t0().elapsed().as_millis() as u64;
                let _ = crate::ui::mcp_server::frame_heartbeat_tick(now_ms);
                shared
            });
        Self {
            inner,
            #[cfg(windows)]
            accessible_window: None,
            mcp_shared,
            mcp_widget_name,
        }
    }
}

#[cfg(windows)]
fn window_accessibility_root() -> accesskit::TreeUpdate {
    let root = accesskit::NodeId(1);
    accesskit::TreeUpdate {
        nodes: vec![(root, accesskit::Node::new(accesskit::Role::Window))],
        tree: Some(accesskit::TreeInfo::new(root)),
        tree_id: accesskit::TreeId::ROOT,
        focus: root,
    }
}

impl<C: Component> Drop for TickWrap<C> {
    fn drop(&mut self) {
        crate::ui::iced::focus_target::clear_input_focus();
        if self.mcp_shared.is_some() {
            if let Ok(mut slot) = TICK_WRAP_MCP_GATE.lock() {
                *slot = None;
            }
        }
        #[cfg(windows)]
        if let Some(window) = self.accessible_window {
            super::native_accessibility::remove(window);
        }
    }
}

impl<C: Component + 'static> Component for TickWrap<C>
where
    C::Msg: Clone + Debug + Send + 'static,
{
    type Msg = TickWrapMsg<C::Msg>;

    fn on(&mut self, msg: Self::Msg) {
        let _ = TickWrap::update(self, msg);
    }

    fn tick_interval_ms(&self) -> Option<u32> {
        self.inner.tick_interval_ms()
    }

    /// 订阅侧用变体构造器发 `TickMsg`(见 run_app),本方法不再提供载荷。
    fn tick_msg(&self) -> Option<Self::Msg> {
        None
    }

    fn view(&self) -> crate::ui::view::View<Self::Msg> {
        self.inner.view().map_msg(TickWrapMsg::Inner)
    }

    fn state_snapshot(&self) -> std::collections::HashMap<String, auto_val::Value> {
        self.inner.state_snapshot()
    }
}

/// Run an auto-ui Component with Iced, dispatching an initial Task after the window appears.
///
/// The boot closure is `Fn` (not `FnOnce`), so callers typically use
/// `RefCell<Option<Task>>` to consume the task on the first (and only) call.
///
/// Unlike `run_app`, this does NOT require `C: Default` — the boot closure
/// creates the state, which enables async initialization patterns.
pub fn run_app_with_task<C>(boot: impl Fn() -> (C, iced::Task<C::Msg>) + 'static) -> AppResult<()>
where
    C: Component + Default + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    iced::application(boot, C::update, view)
        .window_size(iced::Size::new(1600.0, 900.0))
        // Plan 411 P1-C: 内嵌 Inter 三字重 + 默认 family(中文字形回退系统)。
        .font(INTER_FONT_REGULAR)
        .font(INTER_FONT_MEDIUM)
        .font(INTER_FONT_SEMIBOLD)
        .default_font(INTER_FONT)
        .run()
        .map_err(|e| e.into())
}

fn view<C>(component: &C) -> iced::Element<'_, C::Msg>
where
    C: Component,
    C::Msg: Clone + Debug + 'static,
{
    let elem = component.view_iced();
    if crate::ui::frame_bench::segments_gate() {
        crate::ui::iced::frame_probe::FrameProbe::new(elem).into()
    } else {
        elem
    }
}

// =====================================================================
// Plan 311: F12 DevTools for rust mode (render=rust) — MVP
// =====================================================================
//
// VM mode builds its DevTools directly inside `DynamicState` / `dynamic_view`
// / `update` (AuraNode/debug_id_map/span_map coupled). Rust mode (`run_app`)
// has none of that: `Component::subscription()` defaults to `none()`, so F12
// never reaches a handler, and there is no inspector state, VTree capture, or
// panel at all.
//
// This module adds a self-contained DevTools layer for rust mode by WRAPPING
// the user's `Component` in a `DevToolsWrapper<C>`:
//
//   - It lifts the inner `View<C::Msg>` to `View<WrapperMsg<C>>` via
//     `View::map_msg` (recursively remaps every handler), so the app keeps
//     working while the wrapper also handles DevTools messages.
//   - It builds the live VTree via the (pure, span-agnostic)
//     `view_to_vtree_with_paths(.., |_| None)` and walks the View to fill an
//     `InspectorCache` with computed style + declared box insets per node.
//   - It renders a DevTools panel (element tree + collapsible
//     盒模型/Computed/Properties sections) reusing the generic leaf helpers
//     (`kv_row`, `render_box_model_diagram`, `placeholder_panel`,
//     `layout_pending_panel`) and the pure style extractors
//     (`debug_style_insets`, `debug_style_props`).
//
// MVP scope (see docs/plans/311-rust-mode-devtools-mvp.md):
//   - Tree-selection only (click a tree node to inspect); NO canvas hover/click
//     overlay (that needs the AuraNode-coupled `wrap_debug` machinery rust mode
//     does not have).
//   - No measured layout bounds yet (bounds collection needs per-widget iced
//     ids assigned during conversion, deferred); the box model therefore shows
//     declared padding/border/margin only. Measured bounds + canvas pick are
//     documented follow-ups.

use crate::ui::vnode_converter::view_to_vtree_with_paths;

/// DevTools-only state for rust mode (Plan 311). A strict subset of
/// `DynamicState`'s DevTools fields, duplicated (not extracted) so the working
/// VM path is untouched. Interior-mutable where the iced `view` callback must
/// mutate during render.
struct DevToolsState {
    debug_mode: bool,
    devtools_open: std::cell::RefCell<bool>,
    selected_vnode: std::cell::RefCell<Option<crate::ui::vnode::VNodeId>>,
    inspector_subtab: std::cell::RefCell<InspectorSubTab>,
    inspector_sections: std::cell::RefCell<InspectorSections>,
    live_vtree: std::cell::RefCell<Option<crate::ui::vnode::VTree>>,
    live_cache: std::cell::RefCell<Option<crate::ui::debug::InspectorCache>>,
    window_size: std::cell::RefCell<iced::Size>,
    devtools_panel_width: std::cell::RefCell<f32>,
    inspector_split_ratio: std::cell::RefCell<f32>,
    dragging_inner_divider: std::cell::RefCell<bool>,
    // Plan 371 Task 11: MCP support for rust mode
    mcp_shared: std::cell::RefCell<Option<crate::ui::mcp_server::SharedStateHandle>>,
    mcp_widget_name: String,
    pub fit_pending: std::cell::Cell<bool>,
}

impl Default for DevToolsState {
    fn default() -> Self {
        // Plan 371 Task 11: start MCP server for rust mode
        let port = crate::ui::mcp_server::mcp_port();
        let widget_name = "App".to_string();
        let (mcp_shared, mcp_action_gate) =
            crate::ui::mcp_server::start_mcp_server(widget_name.clone(), port);
        mcp_shared
            .lock()
            .unwrap()
            .set_backend_kind(crate::ui::mcp_server::BackendKind::Rust);
        // PLAN-098 T-02: gate 装全局（唯一 rx 终生锁内）——devtools 16ms
        // tick 与 iced push 订阅共用同一队列，消费方不再持有所有权。
        let _ = MCP_ACTION_GATE.set(mcp_action_gate);
        DevToolsState {
            debug_mode: false,
            devtools_open: std::cell::RefCell::new(false),
            selected_vnode: std::cell::RefCell::new(None),
            inspector_subtab: std::cell::RefCell::new(InspectorSubTab::default()),
            inspector_sections: std::cell::RefCell::new(InspectorSections::default()),
            live_vtree: std::cell::RefCell::new(None),
            live_cache: std::cell::RefCell::new(None),
            window_size: std::cell::RefCell::new(startup_window_size()),
            devtools_panel_width: std::cell::RefCell::new(420.0),
            inspector_split_ratio: std::cell::RefCell::new(0.42),
            dragging_inner_divider: std::cell::RefCell::new(false),
            mcp_shared: std::cell::RefCell::new(Some(mcp_shared)),
            mcp_widget_name: widget_name,
            fit_pending: std::cell::Cell::new(startup_window_fit()),
        }
    }
}

/// Shared `DEBUG_*` string dispatch for both VM and rust DevTools (Plan 311
/// Task 2). Operates on the rust-side `DevToolsState`; VM keeps its inline copy
/// (it additionally touches VM-only fields like source spans). Returns whether
/// the UI must rebuild.
///
/// The event string may carry a `|`-delimited payload (e.g.
/// `__mouse_moved|123,456`); prefix messages (`__vnode_select_42`,
/// `__inspector_section_box`) append their argument directly with no pipe.
fn apply_debug_event(dt: &mut DevToolsState, raw: &str) -> bool {
    let (event, payload) = match raw.split_once('|') {
        Some((e, p)) => (e, p),
        None => (raw, ""),
    };

    if event == DEBUG_TOGGLE_EVENT {
        dt.debug_mode = !dt.debug_mode;
        let open = dt.debug_mode;
        *dt.devtools_open.borrow_mut() = open;
        if !open {
            *dt.selected_vnode.borrow_mut() = None;
        }
        return true;
    }

    if let Some(id_str) = event.strip_prefix(DEBUG_SELECT_VNODE_PREFIX) {
        if let Ok(value) = id_str.parse::<u64>() {
            let vnode_id = crate::ui::vnode::VNodeId::new(value);
            if *dt.selected_vnode.borrow() == Some(vnode_id) {
                *dt.selected_vnode.borrow_mut() = None;
            } else {
                *dt.selected_vnode.borrow_mut() = Some(vnode_id);
            }
        }
        return true;
    }

    if let Some(tail) = event.strip_prefix(DEBUG_INSPECTOR_SUBTAB_PREFIX) {
        if let Some(sub) = InspectorSubTab::from_message_tail(tail) {
            *dt.inspector_subtab.borrow_mut() = sub;
        }
        return true;
    }

    if let Some(tail) = event.strip_prefix(DEBUG_INSPECTOR_SECTION_PREFIX) {
        let mut s = dt.inspector_sections.borrow_mut();
        match tail {
            "box" => s.box_collapsed = !s.box_collapsed,
            "computed" => s.computed_collapsed = !s.computed_collapsed,
            "props" => s.props_collapsed = !s.props_collapsed,
            _ => {}
        }
        return true;
    }

    match event {
        "__close_devtools" => {
            *dt.devtools_open.borrow_mut() = false;
            dt.debug_mode = false;
            return true;
        }
        "__inner_divider_press" => {
            *dt.dragging_inner_divider.borrow_mut() = true;
            return true;
        }
        "__mouse_moved" => {
            if *dt.dragging_inner_divider.borrow() {
                let mut it = payload.split(',');
                let mx: f32 = it.next().unwrap_or("0").parse().unwrap_or(0.0);
                let win_w = dt.window_size.borrow().width;
                let panel_w = (*dt.devtools_panel_width.borrow()).max(1.0);
                let panel_left = win_w - panel_w;
                let ratio = ((mx - panel_left) / panel_w).clamp(0.1, 0.9);
                *dt.inspector_split_ratio.borrow_mut() = ratio;
                return true;
            }
            return false;
        }
        "__mouse_released" => {
            if *dt.dragging_inner_divider.borrow() {
                *dt.dragging_inner_divider.borrow_mut() = false;
                return true;
            }
            return false;
        }
        "__window_resized" => {
            if let Some((w, h)) = payload.split_once('x') {
                let w: f32 = w.parse().unwrap_or(800.0);
                let h: f32 = h.parse().unwrap_or(600.0);
                *dt.window_size.borrow_mut() = iced::Size::new(w, h);
                // PLAN-022 T-03 窗口尺寸面:term.rs 的 auto.term.window_width/
                // height(mux_window_* 投影标定源)读 theme thread_local——
                // 此前仅更新 DevTools 自身 state,thread_local 恒默认
                // 1024×768 → 分屏矩形投影 px 全错(021 T-07 右面板错位
                // 蓝屏定界根因)。update 在主线程,写读同 thread_local。
                // 退化尺寸(0×0 过渡态)拒收,保号上次真值。
                if w >= 1.0 && h >= 1.0 {
                    crate::ui::style::theme::set_window_width(w);
                    crate::ui::style::theme::set_window_height(h);
                }
                // PLAN-046-B: keep .at-visible viewport height fresh.
                auto_host_runtime::host_runtime::storage::storage_host_publish(
                    "vm.window_inner_height",
                    format!("{}", h),
                );
                let max_pw = w * 0.8;
                if *dt.devtools_panel_width.borrow() > max_pw {
                    *dt.devtools_panel_width.borrow_mut() = max_pw;
                }
                if dt.debug_mode {
                    return true;
                }
            }
            return false;
        }
        _ => false,
    }
}

/// Borrow the `style` field from a `View` variant (Plan 311). All widget
/// variants carry `style: Option<Style>`; this returns a reference (or `None`
/// for `Empty` / unknown variants).
fn view_style_ref<M: Clone + Debug>(view: &AbstractView<M>) -> Option<&Style> {
    match view {
        AbstractView::Text { style, .. }
        | AbstractView::Button { style, .. }
        | AbstractView::Row { style, .. }
        | AbstractView::Column { style, .. }
        | AbstractView::Input { style, .. }
        | AbstractView::Textarea { style, .. }
        | AbstractView::Checkbox { style, .. }
        | AbstractView::Container { style, .. }
        | AbstractView::Scrollable { style, .. }
        | AbstractView::Radio { style, .. }
        | AbstractView::Select { style, .. }
        | AbstractView::List { style, .. }
        | AbstractView::Table { style, .. }
        | AbstractView::Slider { style, .. }
        | AbstractView::ProgressBar { style, .. }
        | AbstractView::Accordion { style, .. }
        | AbstractView::Sidebar { style, .. }
        | AbstractView::Tabs { style, .. }
        | AbstractView::NavigationRail { style, .. }
        | AbstractView::Image { style, .. }
        | AbstractView::WindowThumbnail { style, .. }
        | AbstractView::WorkspacePreview { style, .. } => style.as_ref(),
        _ => None,
    }
}

/// Collect child views of `view` by reference, in the SAME order
/// `view_to_vtree_with_paths` descends (so the `path` → `VNodeId` derivation
/// aligns with the live VTree). Mirrors `extract_children` in
/// `vnode_converter.rs`.
pub(super) fn view_children<M: Clone + Debug>(view: &AbstractView<M>) -> Vec<&AbstractView<M>> {
    match view {
        AbstractView::Column { children, .. } | AbstractView::Row { children, .. } => {
            children.iter().collect()
        }
        AbstractView::Container { child, .. } | AbstractView::Scrollable { child, .. } => {
            vec![child.as_ref()]
        }
        AbstractView::List { items, .. } => items.iter().collect(),
        AbstractView::Table { headers, rows, .. } => {
            let mut v: Vec<&AbstractView<M>> = headers.iter().collect();
            for row in rows {
                for cell in row {
                    v.push(cell);
                }
            }
            v
        }
        AbstractView::Tabs { contents, .. } => contents.iter().collect(),
        _ => Vec::new(),
    }
}

/// Walk the live View and fill `InspectorCache` with computed style + declared
/// box insets per node (Plan 311 Task 4, simplified: no measured bounds — those
/// need per-widget iced ids, deferred). Keyed by `VNodeId = id_from_path(path)`,
/// identical to the scheme `view_to_vtree_with_paths` uses, so cache entries
/// line up with VTree nodes and the tree selection.
fn fill_cache<M: Clone + Debug>(dt: &DevToolsState, view: &AbstractView<M>) {
    let mut cache_guard = dt.live_cache.borrow_mut();
    let cache = cache_guard.get_or_insert_with(crate::ui::debug::InspectorCache::new);
    cache.clear();
    let mut path: Vec<u16> = Vec::new();
    fill_cache_rec(view, &mut path, cache);
}

fn fill_cache_rec<M: Clone + Debug>(
    view: &AbstractView<M>,
    path: &mut Vec<u16>,
    cache: &mut crate::ui::debug::InspectorCache,
) {
    let id = crate::ui::vnode::VNodeId::new(crate::ui::vnode::id_from_path(path));
    let style = view_style_ref(view);
    let node = cache.get_mut_or_default(id);
    let (padding, border, margin) = debug_style_insets(style);
    if !padding.is_zero() || !border.is_zero() || !margin.is_zero() {
        node.box_model = Some(crate::ui::debug::BoxModel {
            // Measured content rect deferred (needs iced widget ids); show the
            // declared inset layers only.
            content: crate::ui::debug::Rect::new(0.0, 0.0, 0.0, 0.0),
            padding,
            border,
            margin,
        });
    }
    node.computed_style = debug_style_props(style);

    for (i, child) in view_children(view).into_iter().enumerate() {
        path.push(i as u16);
        fill_cache_rec(child, path, cache);
        path.pop();
    }
}

/// Mutable counterpart of [`view_children`]: child views by `&mut` reference, in
/// the SAME canonical order (so `VNodeId = id_from_path(path)` matches the live
/// VTree). Used by [`apply_highlight_mut`] to inject the canvas highlight without
/// touching `into_iced`.
fn view_children_mut<M: Clone + Debug>(view: &mut AbstractView<M>) -> Vec<&mut AbstractView<M>> {
    match view {
        AbstractView::Column { children, .. } | AbstractView::Row { children, .. } => {
            children.iter_mut().collect()
        }
        AbstractView::Container { child, .. } | AbstractView::Scrollable { child, .. } => {
            vec![child.as_mut()]
        }
        AbstractView::List { items, .. } => items.iter_mut().collect(),
        AbstractView::Table { headers, rows, .. } => {
            let mut v: Vec<&mut AbstractView<M>> = headers.iter_mut().collect();
            for row in rows {
                for cell in row {
                    v.push(cell);
                }
            }
            v
        }
        AbstractView::Tabs { contents, .. } => contents.iter_mut().collect(),
        _ => Vec::new(),
    }
}

/// The orange selection-outline style (Plan 311 P2-B-2). Mirrors the VM
/// `wrap_debug` selected border (`renderer.rs:5503`, `rgb(1.0,0.6,0.2)`). Built
/// via the same AURA class path the rest of the renderer uses for borders, so
/// `apply_container_style` → `build_container_style` renders it.
fn rust_highlight_style() -> Style {
    // "border-2" → BorderWidth(2.0); "border-orange-500" → BorderColor. Both
    // tokens are exercised by class-parser tests (class.rs:1302-1303).
    Style::parse("border-2 border-orange-500").unwrap_or_default()
}

/// Wrap the selected VNode's view in an orange-bordered `Container` so
/// `into_iced` draws the canvas selection outline (Plan 311 P2-B-2). Walks with
/// the SAME path scheme as `fill_cache_rec` / `view_to_vtree_with_paths`, so the
/// wrapped node is exactly the one the element-tree selection points at. The
/// `Container` adds no padding / fill, so it shrink-wraps the widget like VM's
/// raw `container(el)` border. Purely visual: the live VTree and inspector cache
/// are built from separate (un-mutated) clones, so this never perturbs them.
pub(super) fn apply_highlight_mut<M: Clone + Debug>(
    view: &mut AbstractView<M>,
    selected: Option<crate::ui::vnode::VNodeId>,
) {
    let Some(target) = selected else {
        return;
    };
    apply_highlight_mut_rec(view, &mut Vec::new(), target);
}

fn apply_highlight_mut_rec<M: Clone + Debug>(
    view: &mut AbstractView<M>,
    path: &mut Vec<u16>,
    target: crate::ui::vnode::VNodeId,
) -> bool {
    let vid = crate::ui::vnode::VNodeId::new(crate::ui::vnode::id_from_path(path));
    if vid == target {
        let wrapped = AbstractView::Container {
            child: Box::new(std::mem::replace(view, AbstractView::Empty)),
            padding: 0,
            width: None,
            height: None,
            center_x: false,
            center_y: false,
            style: Some(rust_highlight_style()),
            onclick: None,
            on_right_click: None,
        };
        *view = wrapped;
        return true;
    }
    for (i, child) in view_children_mut(view).into_iter().enumerate() {
        path.push(i as u16);
        let done = apply_highlight_mut_rec(child, path, target);
        path.pop();
        if done {
            return true;
        }
    }
    false
}

/// Message envelope for the rust-mode DevTools wrapper (Plan 311).
/// `Inner` carries the user component's message; `Debug` carries a
/// `DEBUG_*`-convention event string (optionally `|payload`), dispatched by
/// [`apply_debug_event`]. The `Debug` variant mirrors `IcedMessage.event` so
/// the same prefix-parsing logic is reused.
enum WrapperMsg<C: Component + 'static> {
    Inner(<C as Component>::Msg),
    Debug(String),
}

impl<C: Component + 'static> Clone for WrapperMsg<C> {
    fn clone(&self) -> Self {
        match self {
            WrapperMsg::Inner(m) => WrapperMsg::Inner(m.clone()),
            WrapperMsg::Debug(s) => WrapperMsg::Debug(s.clone()),
        }
    }
}

impl<C: Component + 'static> Debug for WrapperMsg<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WrapperMsg::Inner(m) => f.debug_tuple("Inner").field(m).finish(),
            WrapperMsg::Debug(s) => f.debug_tuple("Debug").field(s).finish(),
        }
    }
}

/// Wraps a user `Component` with a rust-mode F12 DevTools layer (Plan 311).
pub struct DevToolsWrapper<C: Component + 'static> {
    inner: C,
    dt: DevToolsState,
    surface: Option<crate::ui::desktop_surface_client::DesktopSurfaceClient>,
}

impl<C: Component + Default> Default for DevToolsWrapper<C> {
    fn default() -> Self {
        let inner = C::default();
        let surface = if inner.uses_generic_surface_client()
            && crate::ui::desktop_surface_client::enabled()
        {
            crate::ui::desktop_surface_client::ensure_stdin_reader();
            crate::ui::desktop_surface_client::DesktopSurfaceClient::connect()
        } else {
            None
        };
        DevToolsWrapper {
            inner,
            dt: DevToolsState::default(),
            surface,
        }
    }
}

/// PLAN-811 R3: merged 通知表条目——订阅身份 = handler 身份 + src（对齐
/// 动态轨 MediaSurfaceRef::key 的 canonical 规则）。
#[derive(Debug)]
struct TypedNotifyEntry {
    key: String,
    wants_loaded: bool,
    wants_error: bool,
    ready_seen: bool,
    loaded_emitted: bool,
    error_emitted: bool,
    failed_reason: Option<String>,
}

impl TypedNotifyEntry {
    /// 与动态轨 MediaNotifyEntry::awaiting_notify 同语义：还有未派发的
    /// loaded/error 时为真——媒体唤醒订阅的门控条件。
    fn awaiting_notify(&self) -> bool {
        (self.ready_seen && self.wants_loaded && !self.loaded_emitted)
            || (self.failed_reason.is_some() && self.wants_error && !self.error_emitted)
            // 尚未见到 Ready、也未见失败（资产仍 Pending）的订阅也需心跳，
            // 直到其状态落定（pending>0 全局门通常先覆盖此况）。
            || (!self.ready_seen && self.failed_reason.is_none() && (self.wants_loaded || self.wants_error))
    }
}

/// merged 轨通知表：进程级单例（run_app_devtools 每进程一个应用，与
/// 动态轨 AppState::media_notify 的每 app 表同语义作用域）。全局表让
/// 订阅回调（'static）也能读取唤醒门控。
static TYPED_NOTIFY_TABLE: std::sync::OnceLock<std::sync::Mutex<Vec<TypedNotifyEntry>>> =
    std::sync::OnceLock::new();

fn typed_notify_table() -> &'static std::sync::Mutex<Vec<TypedNotifyEntry>> {
    TYPED_NOTIFY_TABLE.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

/// 级联重扫标志（review R4）：sweep 派发了事件后置位——事件 handler 可能在
/// 回调内换 src/卸载/重挂载，改后的视图需要至少一次后续 sweep 完成注册/
/// 退订；该标志让唤醒门在「无 pending、无 awaiting」时也再跳一拍，直到
/// 事件链静止（无新派发即清零，空闲零消息保持）。
static TYPED_RESWEEP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// merged 侧是否有待处理媒体面（唤醒门控）：存在未终态资产、任一订阅仍在
/// 等待 loaded/error 派发、或上一拍派发过事件（视图可能已被 handler 改写）。
fn typed_media_active() -> bool {
    if auto_media_core::image_pipeline::pending_media_count() > 0 {
        return true;
    }
    if TYPED_RESWEEP.load(std::sync::atomic::Ordering::Acquire) {
        return true;
    }
    typed_notify_table()
        .lock()
        .map(|table| table.iter().any(TypedNotifyEntry::awaiting_notify))
        .unwrap_or(false)
}

/// merged 媒体独立唤醒订阅（review R3/R4）：50ms 心跳，仅在
/// `typed_media_active()` 为真时发消息；全部静止后订阅产出为零（空闲零
/// 消息）。同步与 async（with-task）启动入口共用同一装配。
fn typed_media_wake_subscription<C: Component + 'static>() -> iced::Subscription<WrapperMsg<C>>
where
    C::Msg: Send + 'static,
{
    iced::time::every(std::time::Duration::from_millis(50)).filter_map(|_| {
        typed_media_active().then(|| WrapperMsg::<C>::Debug("__media_wake__".to_string()))
    })
}

/// PLAN-811 R3: 从类型化 View 收集带回调的 ImageSurface。遍历经
/// vnode_converter::extract_children_ref（MCP 寻址同源，覆盖全部容器变体）。
fn typed_media_surfaces<M: Clone + Debug>(
    view: &AbstractView<M>,
    out: &mut Vec<(String, Option<M>, Option<M>)>,
) {
    if let AbstractView::ImageSurface {
        src,
        on_loaded,
        on_error,
        ..
    } = view
    {
        out.push((src.clone(), on_loaded.clone(), on_error.clone()));
    }
    for child in crate::ui::vnode_converter::extract_children_ref(view) {
        typed_media_surfaces(child, out);
    }
}

/// merged 通知 sweep 的代次门（镜像 MEDIA_SWEEP_SEEN_GEN）。
static TYPED_SWEEP_SEEN_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// 订阅身份键：handler Debug 身份 + src（镜像动态轨 key() 形状）。
fn typed_surface_key<M: Debug>(src: &str, loaded: &Option<M>, error: &Option<M>) -> String {
    format!("{loaded:?}\u{1}{error:?}\u{1}{src}")
}

/// PLAN-811 R3: merged（静态 Component）ImageSurface loaded/error 通知。
/// 动态轨 sweep 的静态组件等价物，订阅身份/两拍/单次/随视图生死对齐
/// canonical（image-surface-events）：同 src 不同 handler = 不同订阅各
/// 单发一次；换 handler/换 src = 新订阅；同订阅重绘不重复。事件经
/// `component.on(msg)` 在本 update 周期同步派发。静止期注册：当前视图
/// 存在带回调面时早退门不生效。
fn typed_media_notify_sweep<C: Component + 'static>(component: &mut C)
where
    C::Msg: Clone + Debug + Send + 'static,
{
    let view = component.view();
    let mut surfaces: Vec<(String, Option<C::Msg>, Option<C::Msg>)> = Vec::new();
    typed_media_surfaces(&view, &mut surfaces);
    drop(view);
    let has_handled = surfaces
        .iter()
        .any(|(_, loaded, error)| loaded.is_some() || error.is_some());
    let table_empty = typed_notify_table()
        .lock()
        .map(|t| t.is_empty())
        .unwrap_or(true);
    let gen = auto_media_core::image_pipeline::media_change_generation();
    if !has_handled
        && table_empty
        && auto_media_core::image_pipeline::pending_media_count() == 0
        && TYPED_SWEEP_SEEN_GEN.load(std::sync::atomic::Ordering::Acquire) == gen
    {
        return;
    }
    TYPED_SWEEP_SEEN_GEN.store(gen, std::sync::atomic::Ordering::Release);
    // A fresh pass consumes the reschedule credit; if THIS pass fires, the
    // credit is re-earned below (handlers may rewrite the view).
    TYPED_RESWEEP.store(false, std::sync::atomic::Ordering::Release);

    let mut fire_loaded: Vec<C::Msg> = Vec::new();
    let mut fire_error: Vec<(C::Msg, String)> = Vec::new();
    let mut table = match typed_notify_table().lock() {
        Ok(table) => table,
        Err(poisoned) => poisoned.into_inner(),
    };
    let current_keys: Vec<String> = surfaces
        .iter()
        .map(|(src, loaded, error)| typed_surface_key(src, loaded, error))
        .collect();
    table.retain(|e| current_keys.iter().any(|k| *k == e.key));
    for (src, on_loaded, on_error) in &surfaces {
        if on_loaded.is_none() && on_error.is_none() {
            continue; // 无回调面：照常渲染，不入表
        }
        let key = typed_surface_key(src, on_loaded, on_error);
        let entry = match table.iter_mut().find(|e| e.key == key) {
            Some(e) => e,
            None => {
                table.push(TypedNotifyEntry {
                    key,
                    wants_loaded: on_loaded.is_some(),
                    wants_error: on_error.is_some(),
                    ready_seen: false,
                    loaded_emitted: false,
                    error_emitted: false,
                    failed_reason: None,
                });
                table.last_mut().expect("entry just pushed")
            }
        };
        match surface_media_status(src) {
            auto_media_core::image_pipeline::MediaSurfaceStatus::Ready => {
                if !entry.ready_seen {
                    entry.ready_seen = true; // 第一拍：下一拍（其间有渲染帧）单发
                } else if !entry.loaded_emitted {
                    entry.loaded_emitted = true;
                    if let Some(msg) = on_loaded.clone() {
                        fire_loaded.push(msg);
                    }
                }
            }
            auto_media_core::image_pipeline::MediaSurfaceStatus::Failed(reason) => {
                if entry.failed_reason.is_none() {
                    entry.failed_reason = Some(reason.clone());
                }
                if !entry.error_emitted && entry.failed_reason.is_some() {
                    entry.error_emitted = true;
                    if let Some(msg) = on_error.clone() {
                        fire_error.push((msg, reason));
                    }
                }
            }
            _ => {}
        }
    }
    drop(table);
    let fired = !fire_loaded.is_empty() || !fire_error.is_empty();
    for (msg, _) in fire_error {
        component.on(msg);
    }
    for msg in fire_loaded {
        component.on(msg);
    }
    if fired {
        // Handlers ran during this pass and may have swapped/unmounted/
        // remounted surfaces: the rewritten view needs one more sweep to
        // register/unregister — keep the wake gate alive for it.
        TYPED_RESWEEP.store(true, std::sync::atomic::Ordering::Release);
    }
}

impl<C: Component + 'static> DevToolsWrapper<C> {
    /// Construct from a pre-built inner component (Plan 311 P2-A: async-init
    /// path, where `C` is created by a boot closure rather than `Default`).
    fn from_inner(inner: C) -> Self {
        let surface = if inner.uses_generic_surface_client()
            && crate::ui::desktop_surface_client::enabled()
        {
            crate::ui::desktop_surface_client::ensure_stdin_reader();
            crate::ui::desktop_surface_client::DesktopSurfaceClient::connect()
        } else {
            None
        };
        DevToolsWrapper {
            inner,
            dt: DevToolsState::default(),
            surface,
        }
    }

    /// Build the full element: app (lifted to `WrapperMsg`) + DevTools panel
    /// when open. Also refreshes the live VTree + inspector cache for this
    /// frame.
    fn view_element(&self) -> iced::Element<'static, WrapperMsg<C>> {
        // Build the live VTree from the inner view (rust mode: no source spans).
        let tree =
            view_to_vtree_with_paths(self.inner.view().map_msg(WrapperMsg::<C>::Inner), |_| None);

        // Plan 371 Task 11/21: sync VTree + scalar state to MCP SharedState so
        // MCP tools (snapshot/vtree/find/exists/state) work in rust mode. The
        // state snapshot comes from `Component::state_snapshot()` (default
        // empty; the a2r generator overrides it for scalar fields).
        if let Some(ref mcp_shared) = *self.dt.mcp_shared.borrow() {
            let snap = crate::ui::mcp_server::StyledNodeSnapshot {
                widget_name: self.dt.mcp_widget_name.clone(),
                vtree: tree.clone(),
                computed: std::collections::HashMap::new(),
            };
            let mut mcp = mcp_shared.lock().unwrap();
            mcp.set_styled_vtree(snap);
            mcp.set_state(self.inner.state_snapshot());
            mcp.set_key_bindings(self.inner.key_bindings());
        }

        *self.dt.live_vtree.borrow_mut() = Some(tree);

        // Walk the view again to fill the inspector cache (style + insets).
        let mut app_view = self.inner.view().map_msg(WrapperMsg::<C>::Inner);
        fill_cache(&self.dt, &app_view);

        // P2-B-2: when the panel is open and a node is selected, wrap that node
        // in an orange-bordered Container so into_iced draws the canvas selection
        // outline. Done AFTER fill_cache (cache reflects the real tree, not the
        // highlight wrapper) and on a fresh per-frame clone (no accumulation).
        if *self.dt.devtools_open.borrow() {
            apply_highlight_mut(&mut app_view, self.dt.selected_vnode.borrow().clone());
        }

        rewrite_viewport_units(&mut app_view);
        let app_el: iced::Element<'static, WrapperMsg<C>> = app_view.into_iced();

        let app_el = if startup_window_fit() {
            container(
                scrollable(
                    container(app_el)
                        .width(iced::Length::Shrink)
                        .height(iced::Length::Shrink)
                        .id(iced::widget::Id::from("aura_fit_root_rust")),
                )
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::hidden(),
                ))
                .width(iced::Length::Shrink)
                .height(iced::Length::Shrink),
            )
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .center_x(iced::Length::Fill)
            .center_y(iced::Length::Fill)
            .into()
        } else {
            app_el
        };

        if *self.dt.devtools_open.borrow() {
            let panel = rdt_devtools_panel::<C>(&self.dt);
            row![app_el, panel]
                .width(iced::Length::Fill)
                .height(iced::Length::Fill)
                .into()
        } else {
            app_el
        }
    }
}

/// iced `view` callback for `run_app_devtools`.
fn devtools_view<C: Component + 'static>(
    w: &DevToolsWrapper<C>,
) -> iced::Element<'_, WrapperMsg<C>> {
    // 014 内存哨兵冻结态:整窗告警(消息循环已停,内存不再增长;
    // 按 F12 退出进程)。
    if crate::ui::mem_guard::is_frozen() {
        let mb = crate::ui::mem_guard::peak_mb();
        let limit = crate::ui::mem_guard::limit();
        return container(
            column![
                text("⚠ 内存超限,已暂停").size(30),
                text(format!(
                    "提交内存峰值 {mb} MB / 阈值 {limit} MB(AUTO_MEM_LIMIT_MB 可调)"
                ))
                .size(16),
                text("消息循环已冻结,现场保留;按 F12 退出进程。").size(14),
            ]
            .spacing(14),
        )
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .center_x(iced::Length::Fill)
        .center_y(iced::Length::Fill)
        .into();
    }
    w.view_element()
}

/// iced `update` callback for `run_app_devtools`.
///
/// PLAN-811 R3: the notify sweep runs at EVERY exit of the inner handler
/// (early returns included) — subscription wakes and MCP actions must not
/// skip registration/unsubscription.
fn pump_devtools_surface<C: Component + 'static>(
    w: &mut DevToolsWrapper<C>,
) -> iced::Task<WrapperMsg<C>>
where
    C::Msg: Clone + Debug + Send + 'static,
{
    let Some(surface) = w.surface.as_mut() else {
        return iced::Task::none();
    };
    if let Some(body) = surface.receive() {
        let _ = w.inner.dispatch_named("HostSnapshot", Some(&body));
    }
    while let Some(payload) = surface.receive_receipt() {
        let _ = w.inner.dispatch_named("LaunchResult", Some(&payload));
    }
    let snap = w.inner.state_snapshot();
    surface.publish_from_snapshot(&snap);
    if crate::ui::desktop_surface_client::stdin_closed()
        || host_exit_generation() > current_host_exit_since()
    {
        return iced::exit();
    }
    iced::Task::none()
}

fn devtools_update<C: Component + 'static>(
    w: &mut DevToolsWrapper<C>,
    msg: WrapperMsg<C>,
) -> iced::Task<WrapperMsg<C>>
where
    C::Msg: Clone + Debug + Send + 'static,
{
    let task = devtools_update_inner(w, msg);
    typed_media_notify_sweep(&mut w.inner);
    let surface_task = pump_devtools_surface(w);
    iced::Task::batch([task, surface_task])
}

fn devtools_update_inner<C: Component + 'static>(
    w: &mut DevToolsWrapper<C>,
    msg: WrapperMsg<C>,
) -> iced::Task<WrapperMsg<C>>
where
    C::Msg: Clone + Debug + Send + 'static,
{
    // 014 内存哨兵:节流采样(1s);超限冻结后丢弃一切消息——泄漏若由
    // 消息驱动的热循环产生,立即停摆,不再吞噬内存。
    crate::ui::mem_guard::sample_and_guard();
    if crate::ui::mem_guard::is_frozen() {
        return iced::Task::none();
    }
    match msg {
        WrapperMsg::Inner(m) => w.inner.on(m),
        WrapperMsg::Debug(ref s) if s.starts_with("__fit_measured|") => {
            if let Some(payload) = s.strip_prefix("__fit_measured|") {
                let bounds: std::collections::HashMap<String, (f32, f32, f32, f32)> =
                    serde_json::from_str(payload).unwrap_or_default();
                if let Some((_x, _y, w_val, h_val)) = bounds.get("aura_fit_root_rust") {
                    if *w_val >= 50.0 && *h_val >= 50.0 {
                        w.dt.fit_pending.set(false);
                        let size = iced::Size::new((*w_val).max(200.0), (*h_val).max(200.0));
                        return iced::window::latest().then(move |opt_id| match opt_id {
                            Some(id) => iced::window::resize(id, size),
                            None => iced::Task::none(),
                        });
                    }
                }
            }
        }
        WrapperMsg::Debug(ref s) if s == "__surface_poll__" => {}
        WrapperMsg::Debug(ref s) if s == "__tick__" => {
            // Plan 407: tick event — dispatch Tick to inner component.
            if let Some(msg) = w.inner.tick_msg() {
                w.inner.on(msg);
            }
            if w.dt.fit_pending.get() {
                return iced::advanced::widget::operate(crate::ui::iced::LayoutCollector::new())
                    .map(|bounds| {
                        WrapperMsg::Debug(format!(
                            "__fit_measured|{}",
                            serde_json::to_string(&bounds).unwrap_or_default()
                        ))
                    });
            }
        }
        WrapperMsg::Debug(s) => {
            // AutoUI `bind` events share the same typed dispatch path as VM.
            // Iced's keyboard::listen already excludes captured text-input
            // events, so IME composition never reaches this branch.
            if let Some(key) = s.strip_prefix("__autoui_key|") {
                if let Some(msg) = w.inner.key_message(key) {
                    w.inner.on(msg);
                }
                return iced::Task::none();
            }
            // Plan 371 Task 19: MCP action dispatch (rust mode). Two addressing
            // modes, both resolved against the inner component's typed View tree:
            //
            //   __mcp_action_path|<a,b,c>|<action>|<value>
            //       Path mode — walk the View<C::Msg> by child-index sequence to
            //       the exact node and extract its typed handler. This replaces
            //       the old Debug-substring heuristic (find_msg_by_event_name)
            //       that silently failed on labels whose first word did not
            //       substring-match an enum variant. Input text is forwarded via
            //       the thread-local INPUT_TEXT (Plan 374), which the generated
            //       `on()` reads via last_input_text().
            //
            //   __mcp_action|<widget>.<event>|<value>
            //       Event mode fallback — rarely used in rust mode (VM mode
            //       routes through a different subscription). Kept for parity.
            if let Some(rest) = s.strip_prefix("__mcp_action_path|") {
                // path|action|value  (path may be empty for the root node)
                let mut parts = rest.splitn(3, '|');
                let path_str = parts.next().unwrap_or("");
                let action_str = parts.next().unwrap_or("press");
                let value_str = parts.next().unwrap_or("");

                let path: Vec<u16> = if path_str.is_empty() {
                    Vec::new()
                } else {
                    path_str
                        .split(',')
                        .filter_map(|n| n.parse::<u16>().ok())
                        .collect()
                };
                let view = w.inner.view();
                if let Some(target) = find_view_by_path_generic(&view, &path) {
                    if !value_str.is_empty() && matches!(action_str, "type_text" | "clear") {
                        INPUT_TEXT.with(|t| *t.borrow_mut() = value_str.to_string());
                    }
                    if let Some(m) = extract_handler_from_view(target, action_str, value_str) {
                        w.inner.on(m);
                    }
                }
                return iced::Task::none();
            }
            if let Some(rest) = s.strip_prefix("__mcp_action|") {
                // Event fallback: <widget>.<event>|<value>
                let mut parts = rest.splitn(2, '|');
                let widget_event = parts.next().unwrap_or("");
                let input_value = parts.next().filter(|v| !v.is_empty());

                // MCP keyboard fallback (when the Rust component has no
                // dynamic key_bindings registry entry) arrives as
                // `key_<name>|<original key>`. Re-enter the same typed bind
                // resolver used by physical Iced keyboard events.
                if widget_event.contains(".key_") {
                    if let Some(key) = input_value {
                        if let Some(m) = w.inner.key_message(key) {
                            w.inner.on(m);
                        }
                    }
                } else {
                    // A declared `bind` is encoded by MCP as the handler name
                    // (for example `App.MoveLeft`). Resolve that name back to
                    // the physical key through the component registry, then
                    // use the same typed message hook as real Iced events.
                    let event_name = widget_event.rsplit('.').next().unwrap_or(widget_event);
                    let bindings = w.inner.key_bindings();
                    let key = bindings.iter().find_map(|(key, handler)| {
                        let handler = handler.trim_start_matches('.');
                        let handler_name = handler.rsplit('.').next().unwrap_or(handler);
                        (handler_name == event_name).then(|| key.clone())
                    });
                    if let Some(key) = key {
                        if let Some(m) = w.inner.key_message(&key) {
                            w.inner.on(m);
                        }
                    }
                }
                return iced::Task::none();
            }
            apply_debug_event(&mut w.dt, &s);
        }
    }
    iced::Task::none()
}

/// Plan 371 Task 19: walk a typed `View<M>` tree by a child-index `path`
/// (matching `VNode.path`, which is derived from `extract_children`) and return
/// a reference to the exact node. This is the precise-addressing replacement
/// for the old Debug-substring heuristic [`find_msg_by_event_name`] (removed).
pub fn find_view_by_path_generic<'a, M: Clone + Debug>(
    view: &'a AbstractView<M>,
    path: &[u16],
) -> Option<&'a AbstractView<M>> {
    let mut current = view;
    for &idx in path {
        let children = crate::ui::vnode_converter::extract_children_ref(current);
        current = children.get(idx as usize)?;
    }
    Some(current)
}

fn mcp_key_to_scoped(key: &str) -> Option<&'static str> {
    match key {
        "Enter" => Some("enter"),
        "ArrowUp" => Some("up"),
        "ArrowDown" => Some("down"),
        "ArrowLeft" => Some("left"),
        "ArrowRight" => Some("right"),
        "Home" => Some("home"),
        "End" => Some("end"),
        "Space" | " " => Some("space"),
        _ => None,
    }
}

fn extract_scoped_input_key_from_view<M: Clone + Debug>(
    view: &AbstractView<M>,
    key: &str,
) -> Option<M> {
    fn find<M: Clone + Debug>(view: &AbstractView<M>, key: &str) -> Option<M> {
        match view {
            AbstractView::Input {
                on_submit,
                navigation,
                disabled: false,
                ..
            } => {
                if key == "enter" {
                    if let Some(m) = on_submit {
                        return Some(m.clone());
                    }
                }
                if let Some((_, m)) = navigation.iter().find(|(k, _)| k == key) {
                    return Some(m.clone());
                }
            }
            AbstractView::FocusTarget { keys, .. } => {
                if let Some((_, m)) = keys.iter().find(|(k, _)| k == key) {
                    return Some(m.clone());
                }
            }
            AbstractView::Button {
                keyboard: Some(scope),
                disabled: false,
                ..
            } => {
                if let Some((_, m)) = scope.bindings.iter().find(|(k, _)| k == key) {
                    return Some(m.clone());
                }
            }
            _ => {}
        }
        for child in crate::ui::vnode_converter::extract_children_ref(view) {
            if let Some(m) = find(child, key) {
                return Some(m);
            }
        }
        None
    }
    let active = crate::ui::modal::active_content_path(view)
        .and_then(|path| crate::ui::modal::at_path(view, &path))
        .unwrap_or(view);
    find(active, key)
}

fn extract_modal_dismiss_from_view<M: Clone + Debug>(view: &AbstractView<M>) -> Option<M> {
    fn visit<M: Clone + Debug>(view: &AbstractView<M>, found: &mut Option<M>) {
        if let AbstractView::AnchorSlot { child, .. }
        | AbstractView::ScrollAnchorMark { child, .. }
        | AbstractView::FocusTarget { child, .. } = view
        {
            visit(child, found);
            return;
        }
        if let AbstractView::Popover {
            placement,
            open: true,
            on_dismiss,
            content,
            ..
        } = view
        {
            if placement.is_modal_chrome() {
                if let Some(m) = on_dismiss {
                    *found = Some(m.clone());
                }
                visit(content, found);
                return;
            }
        }
        for child in crate::ui::vnode_converter::extract_children_ref(view) {
            visit(child, found);
        }
    }
    let mut found = None;
    visit(view, &mut found);
    found
}

/// Plan 371 Task 19: extract the typed handler `M` from a View node, selected
/// by `action_str` (press/type_text/toggle/clear/...). Mirrors the widget->field
/// mapping the renderer uses when building iced widgets:
/// - `Button.on_click`          -> press
/// - `Input/Textarea.on_change` -> type_text / clear
/// - `Checkbox.on_toggle`       -> toggle
/// Returns `None` if the node has no handler for the requested action (e.g. a
/// layout node, or an input without an on_change binding) -- the caller then
/// silently drops the action (same observable behavior as a no-op click).
fn extract_handler_from_view<M: Clone + Debug>(
    view: &AbstractView<M>,
    action_str: &str,
    value_str: &str,
) -> Option<M> {
    match (view, action_str) {
        (AbstractView::Button { onclick, disabled, .. }, "press" | "click") => {
            (!*disabled).then(|| onclick.clone())
        }
        (AbstractView::Column { onclick: Some(m), .. }, "press" | "click") => Some(m.clone()),
        (AbstractView::Row { onclick: Some(m), .. }, "press" | "click") => Some(m.clone()),
        (AbstractView::Container { onclick: Some(m), .. }, "press" | "click") => Some(m.clone()),
        (AbstractView::MouseArea { on_click: Some(m), .. }, "press" | "click") => Some(m.clone()),
        (AbstractView::Input { on_text: Some(cb), .. }, "type_text") => {
            Some(cb.call(value_str.to_string()))
        }
        (AbstractView::Input { on_text: Some(cb), .. }, "clear") => {
            Some(cb.call(String::new()))
        }
        (AbstractView::Input { on_change, .. }, "type_text" | "clear") => on_change.clone(),
        // Plan 053 M4: textarea Enter/submit (mirrors Input.on_submit).
        (
            AbstractView::Input { on_submit, .. } | AbstractView::Textarea { on_submit, .. },
            "submit",
        ) => on_submit.clone(),
        (AbstractView::Textarea { on_text: Some(cb), .. }, "type_text") => {
            Some(cb.call(value_str.to_string()))
        }
        (AbstractView::Textarea { on_text: Some(cb), .. }, "clear") => {
            Some(cb.call(String::new()))
        }
        (AbstractView::Textarea { on_change, .. }, "type_text" | "clear") => on_change.clone(),
        (AbstractView::CodeEditor { on_change, .. }, "type_text" | "clear") => on_change.clone(),
        (AbstractView::CodeEditor { on_cursor, .. }, "cursor") => on_cursor.clone(),
        // Plan 040 T11: type_text/clear parity with code editor (MCP typing;
        // "edit" stays the real-widget signal action).
        (AbstractView::AutodownEditor { on_change, .. }, "edit" | "type_text" | "clear") => {
            on_change.clone()
        }
        (
            AbstractView::CodeEditor {
                on_context_menu, ..
            },
            "context_menu",
        ) => on_context_menu.clone(),
        (AbstractView::Checkbox { on_toggle, .. }, "toggle") => on_toggle.clone(),
        (AbstractView::Radio { on_select, .. }, "press" | "click" | "select") => on_select.clone(),
        _ => None,
    }
}

/// Convert an Iced key press to the spelling used by AutoUI `bind` blocks.
fn rust_component_key_string(event: &iced::Event) -> Option<String> {
    let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. }) = event else {
        return None;
    };
    match key {
        iced::keyboard::Key::Named(named) => {
            let name = match named {
                iced::keyboard::key::Named::Enter => "Enter",
                iced::keyboard::key::Named::Escape => "Escape",
                iced::keyboard::key::Named::Backspace => "Backspace",
                iced::keyboard::key::Named::Tab => "Tab",
                iced::keyboard::key::Named::Space => " ",
                iced::keyboard::key::Named::ArrowUp => "ArrowUp",
                iced::keyboard::key::Named::ArrowDown => "ArrowDown",
                iced::keyboard::key::Named::ArrowLeft => "ArrowLeft",
                iced::keyboard::key::Named::ArrowRight => "ArrowRight",
                iced::keyboard::key::Named::Delete => "Delete",
                iced::keyboard::key::Named::Home => "Home",
                iced::keyboard::key::Named::End => "End",
                _ => return None,
            };
            Some(name.to_string())
        }
        iced::keyboard::Key::Character(c) => Some(c.to_string()),
        _ => None,
    }
}

/// iced `subscription` callback for `run_app_devtools`: forwards the inner
/// component's subscription (lifted to `WrapperMsg`) plus F12, window events,
/// and declarative Rust component key bindings.
fn devtools_subscription<C: Component + 'static>(
    w: &DevToolsWrapper<C>,
) -> iced::Subscription<WrapperMsg<C>>
where
    C::Msg: Send + 'static,
{
    let inner = w.inner.subscription().map(WrapperMsg::Inner);
    // Plan 371 Task 19: drain MCP actions into WrapperMsg::Debug events.
    // Two addressing modes, encoded as distinct prefixes so devtools_update
    // can dispatch without string ambiguity:
    //   Event (VM mode):   __mcp_action|<widget>.<event>|<value>
    //   Path  (rust mode): __mcp_action_path|<a,b,c>|<action>|<value>
    // Path mode carries the VNode child-index sequence; devtools_update walks
    // the typed View<C::Msg> to the exact node and extracts its handler,
    // replacing the old Debug-substring heuristic.
    let mcp = iced::time::every(std::time::Duration::from_millis(16)).filter_map(|_| {
        // PLAN-098 T-02：gate 非阻塞消费（rx 终生锁内；try_recv 计交付）。
        let gate = MCP_ACTION_GATE.get()?;
        match gate.try_recv() {
            Ok(action) => {
                let value_str = action.value.unwrap_or_default();
                let payload = match action.target {
                    crate::ui::mcp_server::ActionTarget::Event { widget, event } => {
                        format!("__mcp_action|{}.{}|{}", widget, event, value_str)
                    }
                    crate::ui::mcp_server::ActionTarget::Path { path } => {
                        let path_str = path
                            .iter()
                            .map(|n| n.to_string())
                            .collect::<Vec<_>>()
                            .join(",");
                        format!(
                            "__mcp_action_path|{}|{}|{}",
                            path_str, action.action, value_str
                        )
                    }
                    crate::ui::mcp_server::ActionTarget::Fixture { .. } => {
                        // VM-only test fixtures are rejected by the MCP
                        // tool before reaching the Rust DevTools path.
                        return None;
                    }
                };
                Some(WrapperMsg::<C>::Debug(payload))
            }
            Err(_) => None,
        }
    });
    let f12 = iced::event::listen_with(|event, _status, _window_id| {
        if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. }) = event {
            if matches!(
                key,
                iced::keyboard::Key::Named(iced::keyboard::key::Named::F12)
            ) {
                // 014 内存哨兵冻结态:F12 = 退出进程(逃生门)。
                if crate::ui::mem_guard::is_frozen() {
                    // PLAN-765 T-03（纪要三 F-8）：逃生门落审计（码 42 可
                    // 区分;原路径零痕迹）。
                    auto_host_runtime::host_runtime::exit_audit::exit_audit(42, "mem_guard_f12_escape");
                    std::process::exit(42);
                }
                return Some(WrapperMsg::<C>::Debug(DEBUG_TOGGLE_EVENT.to_string()));
            }
        }
        None
    });
    let win = iced::event::listen_with(|event, _status, _window_id| match event {
        iced::Event::Window(iced::window::Event::Resized(size)) => Some(WrapperMsg::<C>::Debug(
            format!("__window_resized|{}x{}", size.width, size.height),
        )),
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => Some(
            WrapperMsg::<C>::Debug(format!("__mouse_moved|{},{}", position.x, position.y)),
        ),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(_)) => {
            Some(WrapperMsg::<C>::Debug("__mouse_released".to_string()))
        }
        _ => None,
    });
    // Forward ignored key presses. The mapper is deliberately non-capturing
    // (an Iced 0.14 requirement); component-specific lookup happens in
    // `devtools_update` through `key_message`.
    let rust_keys = iced::keyboard::listen().map(|event| {
        let event = iced::Event::Keyboard(event);
        let key = rust_component_key_string(&event).unwrap_or_default();
        WrapperMsg::<C>::Debug(format!("__autoui_key|{key}"))
    });
    iced::Subscription::batch(vec![inner, f12, win, mcp, rust_keys])
}

/// Plan 407: tick subscription using run_with (avoids generic map const check).
fn tick_subscription<C: Component + 'static>(
    interval: std::time::Duration,
) -> iced::Subscription<WrapperMsg<C>> {
    iced::Subscription::run_with(interval, |interval| {
        let interval = *interval;
        futures::stream::unfold((), move |_| async move {
            tokio::time::sleep(interval).await;
            Some((WrapperMsg::<C>::Debug("__tick__".to_string()), ()))
        })
    })
}

/// PLAN-006: periodic desktop surface channel poll for A2R independent windows.
fn surface_poll_subscription<C: Component + 'static>() -> iced::Subscription<WrapperMsg<C>> {
    iced::Subscription::run_with(25u64, |ms| {
        let interval = std::time::Duration::from_millis(*ms);
        futures::stream::unfold((), move |_| async move {
            tokio::time::sleep(interval).await;
            Some((WrapperMsg::<C>::Debug("__surface_poll__".to_string()), ()))
        })
    })
}

/// Run a rust-mode Component with the F12 DevTools layer (Plan 311).
///
/// Mirrors [`run_app`] but instantiates `DevToolsWrapper::<C>` so F12 opens the
/// inspector. Generated `main.rs` (render=rust) calls this instead of
/// [`run_app`].
pub fn run_app_devtools<C>() -> AppResult<()>
where
    C: Component + Default + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    // Check tick interval and initial fit size at startup
    let tick = C::default();
    let (tick_ms, tick_msg) = (tick.tick_interval_ms(), tick.tick_msg());
    let interval = tick_ms.map(|ms| std::time::Duration::from_millis(ms as u64));
    let initial_fit_size = if startup_window_fit() {
        extract_root_view_fit_size(&tick.view())
    } else {
        None
    };
    drop(tick);

    // PLAN-022 T-03:窗口尺寸面启动种子(dev 跑法无 Resized 事件时也有
    // 真值;见 devtools_update __window_resized 臂同源同步)。
    let seed = startup_window_size();
    crate::ui::style::theme::set_window_width(seed.width);
    crate::ui::style::theme::set_window_height(seed.height);
    if std::env::var("AUTO_MA_DBG")
        .map(|v| v == "1")
        .unwrap_or(false)
    {
        eprintln!(
            "[P22-SEED] {}x{} thread_now={:?}",
            seed.width,
            seed.height,
            std::thread::current().name()
        );
    }

    iced::application(
        DevToolsWrapper::<C>::default,
        devtools_update,
        devtools_view,
    )
    .subscription(|w| {
        let mut subs: Vec<iced::Subscription<WrapperMsg<C>>> = vec![devtools_subscription(w)];
        // Plan 407: add tick subscription. Cannot use Subscription::map in
        // generic code (const check fails for non-concrete C). Instead,
        // emit a periodic WrapperMsg::Debug("__tick__") via a 'static recipe.
        if let Some(ms) = w.inner.tick_interval_ms() {
            // Use a custom subscription that doesn't go through .map().
            // Recipe: a struct implementing Hash + recipe pattern.
            subs.push(tick_subscription::<C>(std::time::Duration::from_millis(
                ms as u64,
            )));
        }
        if w.surface.is_some() {
            subs.push(surface_poll_subscription::<C>());
        }
        // PLAN-811 R3/R4: 媒体独立唤醒（同步入口装配；与 with-task 入口
        // 共用 media_wake_subscription——门控/节拍/空闲零消息语义一致）。
        subs.push(typed_media_wake_subscription::<C>());
        iced::Subscription::batch(subs)
    })
    .window(iced::window::Settings {
        size: initial_fit_size.unwrap_or_else(startup_window_size),
        level: startup_window_level(),
        position: startup_window_position().unwrap_or_default(),
        decorations: startup_window_decorations(),
        transparent: startup_window_transparent(),
        ..Default::default()
    })
    // Plan 411: pac window/title envs(AUTO_VM_WINDOW/AUTO_VM_TITLE)对
    // rust 轨同语义生效(VM 轨同款读取面);DevTools 面板不受影响。
    .title(|_: &DevToolsWrapper<C>| window_title(String::from("Auto Lang - Iced")))
    .style(|_, theme| iced::theme::Style {
        background_color: if startup_window_transparent() {
            iced::Color::TRANSPARENT
        } else {
            theme.palette().background
        },
        text_color: theme.palette().text,
    })
    .font(INTER_FONT_REGULAR)
    .font(INTER_FONT_MEDIUM)
    .font(INTER_FONT_SEMIBOLD)
    .default_font(INTER_FONT)
    .run()
    .map_err(|e| e.into())
}

/// Run a rust-mode Component — built by a boot closure — with the F12 DevTools
// ---------------------------------------------------------------------------
// Plan 020 T-03 —— native 像素臂渲染宿主（Component 泛型，independent 臂）
// ---------------------------------------------------------------------------

/// native 像素臂消息面：App 消息 / 协议入站 / 截图回调 / tick。
/// 无 Debug 派生——`iced::window::Screenshot` 只有 Clone；iced 0.14 的
/// `MaybeDebug/MaybeClone` 界限下合法（debug feature 未开）。
#[derive(Clone)]
pub enum NativePixelsMsg<C: Component> {
    App(C::Msg),
    Proto(Box<crate::ui::desktop_protocol::message::ProtocolMsg>),
    Shot(iced::window::Screenshot),
    Tick,
}

/// native 像素臂宿主状态：native 组件 + 像素桥（boot 期从 launch slot 取，
/// Hello 握手在此发起——run_session Standalone 像素臂同序）。
struct NativePixelsHost<C: Component> {
    inner: C,
    bridge: Option<crate::ui::desktop_protocol::pixels::PixelsChild>,
}

impl<C: Component> NativePixelsHost<C> {
    fn from_launch(component: C) -> Self {
        let mut host = Self {
            inner: component,
            bridge: crate::ui::desktop_protocol::pixels::take_launch(),
        };
        // Hello 握手失败不装桥——管道已死，宿主空转至窗亡（与解释态臂
        // run_session Standalone 同边角语义）。
        if let Some(bridge) = host.bridge.as_mut() {
            if !bridge.start() {
                host.bridge = None;
            }
        }
        host
    }
}

/// 状态变更（App 消息/tick）后的截图发起——去重防抖在桥内
/// （`request_capture`：同轮只发一次 Task）。
/// 截图 Task：经 `window::latest()` 取当前窗（iced 0.14 无 Id::MAIN——
/// 单窗 application 的窗 id 运行期解析）再 screenshot。
fn native_pixels_shot_task<C>() -> iced::Task<NativePixelsMsg<C>>
where
    C: Component + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    // PLAN-659 T-03：size 二段跳守卫——零维窗（最小化/关窗竞态）不发起
    // screenshot（iced_wgpu offscreen 零维 create_texture panic 防线）。
    iced::window::latest().then(|id| match id {
        Some(win) => iced::window::size(win).then(move |size| {
            if size.width <= 0.0 || size.height <= 0.0 {
                iced::Task::none()
            } else {
                iced::window::screenshot(win).map(NativePixelsMsg::Shot)
            }
        }),
        None => iced::Task::none(),
    })
}

fn native_pixels_capture<C>(state: &mut NativePixelsHost<C>) -> iced::Task<NativePixelsMsg<C>>
where
    C: Component + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    let Some(bridge) = state.bridge.as_mut() else {
        return iced::Task::none();
    };
    if bridge.request_capture() {
        native_pixels_shot_task::<C>()
    } else {
        iced::Task::none()
    }
}

/// update：Proto/Shot 两臂镜像 run_session 的解释态像素臂
/// （DesktopEvent::PixelsProtocol/PixelsShot 同名臂）；App/Tick 臂驱动
/// `inner.on` 后发起截图。native v1 边界：`on_protocol` 组件参数传
/// None——StateSnapshot 注入 not-yet（Plan 020 §5.1）。
fn native_pixels_update<C>(
    state: &mut NativePixelsHost<C>,
    msg: NativePixelsMsg<C>,
) -> iced::Task<NativePixelsMsg<C>>
where
    C: Component + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    use crate::ui::desktop_protocol::message::ProtocolMsg;
    match msg {
        NativePixelsMsg::App(m) => {
            state.inner.on(m);
            native_pixels_capture(state)
        }
        NativePixelsMsg::Tick => {
            if let Some(m) = state.inner.tick_msg() {
                state.inner.on(m);
            }
            native_pixels_capture(state)
        }
        NativePixelsMsg::Proto(m) => {
            let Some(mut bridge) = state.bridge.take() else {
                return iced::Task::none();
            };
            let (replies, want_capture) = bridge.on_protocol(*m);
            for reply in replies {
                if !bridge.send(&reply) {
                    state.bridge = Some(bridge);
                    return iced::exit();
                }
            }
            let mut tasks = Vec::new();
            if want_capture && bridge.request_capture() {
                tasks.push(native_pixels_shot_task::<C>());
            }
            let detached = bridge.is_detached();
            state.bridge = Some(bridge);
            if detached {
                return iced::exit();
            }
            iced::Task::batch(tasks)
        }
        NativePixelsMsg::Shot(ss) => {
            let Some(bridge) = state.bridge.as_mut() else {
                return iced::Task::none();
            };
            // 物理像素 → 表面逻辑尺寸（盒降采样）：shm 槽按逻辑尺寸定档，
            // HiDPI scale 经此对齐（497 快照同型）。
            let (lw, lh) = bridge.size();
            let lw = lw.max(1.0).ceil() as u32;
            let lh = lh.max(1.0).ceil() as u32;
            let rgba = crate::ui::desktop_protocol::pixels::downsample_to_logical(
                ss.rgba.as_ref(),
                ss.size.width,
                ss.size.height,
                lw,
                lh,
            );
            let frame = crate::ui::desktop_protocol::pixels::PixelsFrame {
                rgba,
                w: lw,
                h: lh,
                stride: lw * 4,
            };
            if let Some(frame_msg) = bridge.capture(frame) {
                if !bridge.send(&ProtocolMsg::Frame(frame_msg)) {
                    return iced::exit();
                }
            }
            if bridge.is_detached() {
                return iced::exit();
            }
            iced::Task::none()
        }
    }
}

/// view：native 组件 View → iced（`IntoIcedElement`），消息面映射到
/// `NativePixelsMsg::App`。
fn native_pixels_view<C>(state: &NativePixelsHost<C>) -> iced::Element<'_, NativePixelsMsg<C>>
where
    C: Component + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    let mut view = state.inner.view();
    rewrite_viewport_units(&mut view);
    view.into_iced().map(NativePixelsMsg::App)
}

/// 协议入站轮询（pixels 协议订阅同型——该订阅 Output 钉死
/// DesktopMessage，native 臂消息面独立建 recipe；空拍 5ms 重试）。
fn native_pixels_proto_subscription<C>() -> iced::Subscription<NativePixelsMsg<C>>
where
    C: Component + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    use iced_futures::subscription::Recipe;

    struct NativePixelsProtoRecipe<C: Component>(std::marker::PhantomData<fn() -> C>);

    impl<C: Component> std::hash::Hash for NativePixelsProtoRecipe<C> {
        fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
            "auto-lang-native-pixels-protocol".hash(state);
        }
    }

    impl<C: Component> Recipe for NativePixelsProtoRecipe<C>
    where
        C: 'static,
    {
        type Output = NativePixelsMsg<C>;

        fn hash(&self, state: &mut iced_futures::subscription::Hasher) {
            std::hash::Hash::hash(self, state);
        }

        fn stream(
            self: Box<Self>,
            _input: iced_futures::subscription::EventStream,
        ) -> iced_futures::BoxStream<Self::Output> {
            use iced_futures::futures::stream::{unfold, StreamExt};
            unfold((), |()| async move {
                loop {
                    match crate::ui::desktop_protocol::pixels::poll_transport() {
                        Some(Ok(msg)) => {
                            return Some((NativePixelsMsg::Proto(Box::new(msg)), ()));
                        }
                        Some(Err(_codec)) => continue,
                        None => {
                            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                        }
                    }
                }
            })
            .boxed()
        }
    }

    iced_futures::subscription::from_recipe(NativePixelsProtoRecipe(std::marker::PhantomData))
}

/// tick 订阅（run_app_devtools 的 tick_subscription 同型——.map() 在泛型
/// 代码不可用，'static recipe 直发 Tick 变体；interval 入 hash 防漂重订阅）。
fn native_pixels_tick_subscription<C>(
    interval: std::time::Duration,
) -> iced::Subscription<NativePixelsMsg<C>>
where
    C: Component + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    use iced_futures::subscription::Recipe;

    struct NativePixelsTickRecipe<C: Component> {
        interval: std::time::Duration,
        _c: std::marker::PhantomData<fn() -> C>,
    }

    impl<C: Component> std::hash::Hash for NativePixelsTickRecipe<C> {
        fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
            ("auto-lang-native-pixels-tick", self.interval).hash(state);
        }
    }

    impl<C: Component> Recipe for NativePixelsTickRecipe<C>
    where
        C: 'static,
    {
        type Output = NativePixelsMsg<C>;

        fn hash(&self, state: &mut iced_futures::subscription::Hasher) {
            std::hash::Hash::hash(self, state);
        }

        fn stream(
            self: Box<Self>,
            _input: iced_futures::subscription::EventStream,
        ) -> iced_futures::BoxStream<Self::Output> {
            use iced_futures::futures::stream::{unfold, StreamExt};
            let interval = self.interval;
            unfold((), move |()| {
                let interval = interval;
                async move {
                    tokio::time::sleep(interval).await;
                    Some((NativePixelsMsg::<C>::Tick, ()))
                }
            })
            .boxed()
        }
    }

    iced_futures::subscription::from_recipe(NativePixelsTickRecipe {
        interval,
        _c: std::marker::PhantomData,
    })
}

fn native_pixels_subscription<C>(
    state: &NativePixelsHost<C>,
) -> iced::Subscription<NativePixelsMsg<C>>
where
    C: Component + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    let mut subs = vec![native_pixels_proto_subscription::<C>()];
    if state.inner.tick_msg().is_some() {
        if let Some(ms) = state.inner.tick_interval_ms() {
            subs.push(native_pixels_tick_subscription::<C>(
                std::time::Duration::from_millis(ms as u64),
            ));
        }
    }
    iced::Subscription::batch(subs)
}

/// Plan 020 T-03 —— native 像素臂渲染宿主入口：隐藏单窗 iced application
/// over `C: Component` + 像素桥（协议轮询订阅 + 截图回发 + Close 退出）。
/// 窗尺寸 = 表面逻辑尺寸（shm 槽/截图降采样口径同源）；`visible: false`
/// ——渲染/截图照常，不进 OS 桌面 z 序（run_session Standalone+pixels
/// 同语义，合成归宿主虚拟窗）。
pub fn run_native_iced_pixels<C>(component: C, width: f32, height: f32) -> AppResult<()>
where
    C: Component + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    // 单发组件装载（RefCell 内变——new 闭包需 Fn，生成 main 的 __init
    // 同型手法）。
    let cell = std::cell::RefCell::new(Some(component));
    iced::application(
        move || {
            let component = cell.borrow_mut().take().expect("pixels host init once");
            NativePixelsHost::from_launch(component)
        },
        native_pixels_update::<C>,
        native_pixels_view::<C>,
    )
    .subscription(native_pixels_subscription::<C>)
    .window(iced::window::Settings {
        size: iced::Size::new(width, height),
        position: iced::window::Position::Specific(iced::Point::new(80.0, 80.0)),
        visible: false,
        ..Default::default()
    })
    .title(|_: &NativePixelsHost<C>| window_title(String::from("Auto Lang - Pixels")))
    .font(INTER_FONT_REGULAR)
    .font(INTER_FONT_MEDIUM)
    .font(INTER_FONT_SEMIBOLD)
    .default_font(INTER_FONT)
    .run()
    .map_err(|e| e.into())
}

/// layer (Plan 311 P2-A). The async-init counterpart of [`run_app_devtools`]:
/// covers apps whose `main.rs` codegens to `run_app_with_task` (e.g. any app
/// with an `__InitLoaded` init API, like `015-notes`).
///
/// Unlike [`run_app_devtools`], this does NOT require `C: Default` — the boot
/// closure creates the state (enabling async initialization patterns). The
/// boot `Task<C::Msg>` is lifted to `Task<WrapperMsg<C>>` so the initial
/// background load still fires.
pub fn run_app_with_task_devtools<C>(
    boot: impl Fn() -> (C, iced::Task<C::Msg>) + 'static,
) -> AppResult<()>
where
    C: Component + 'static,
    C::Msg: Clone + Debug + Send + 'static,
{
    iced::application(
        move || {
            let (inner, task) = boot();
            (
                DevToolsWrapper::from_inner(inner),
                task.map(WrapperMsg::<C>::Inner),
            )
        },
        devtools_update,
        devtools_view,
    )
    .subscription(move |w| {
        let mut subs: Vec<iced::Subscription<WrapperMsg<C>>> = vec![devtools_subscription(w)];
        // PLAN-811 R4: async（with-task）启动入口与同步入口共用同一媒体
        // 唤醒装配——async-init 应用同样不依赖应用 timer 收到事件。
        subs.push(typed_media_wake_subscription::<C>());
        // Plan 407 + 014 直键入:with-task 启动变体也挂 tick 订阅
        // (run_app_devtools 同款;此前 async init 应用无 tick——at-app 的
        // timer 驱动流式刷新/banner 收割全靠它,无按钮后没有别的 tick 源)。
        if let Some(ms) = w.inner.tick_interval_ms() {
            if w.inner.tick_msg().is_some() {
                subs.push(tick_subscription::<C>(std::time::Duration::from_millis(
                    ms as u64,
                )));
            }
        }
        iced::Subscription::batch(subs)
    })
    .window(iced::window::Settings {
        size: startup_window_size(),
        level: startup_window_level(),
        position: startup_window_position().unwrap_or_default(),
        ..Default::default()
    })
    // Plan 411: pac window/title envs 对 rust 轨同语义生效(上方
    // run_app_devtools 同款;原 with-task 变体硬编码 1600×900 且无标题)。
    .title(|_: &DevToolsWrapper<C>| window_title(String::from("Auto Lang - Iced")))
    // Plan 411 P1-C: 内嵌 Inter 三字重 + 默认 family(中文字形回退系统)。
    .font(INTER_FONT_REGULAR)
    .font(INTER_FONT_MEDIUM)
    .font(INTER_FONT_SEMIBOLD)
    .default_font(INTER_FONT)
    .run()
    .map_err(|e| e.into())
}

// ---------------------------------------------------------------------
// rust-mode panel renderers (emit `WrapperMsg<C>`; MVP, tree-selection only)
// ---------------------------------------------------------------------

/// Recursive element-tree renderer for the live VTree (rust mode). Mirrors
/// [`render_vtree_into`] but emits `WrapperMsg::Debug("__vnode_select_<id>")`.
fn rdt_render_vtree<C: Component + 'static>(
    tree: &crate::ui::vnode::VTree,
    node: &crate::ui::vnode::VNode,
    depth: usize,
    selected: &Option<crate::ui::vnode::VNodeId>,
    rows: &mut Vec<iced::Element<'static, WrapperMsg<C>>>,
) {
    let indent = "  ".repeat(depth);
    let is_selected = *selected == Some(node.id);
    let has_children = !node.children.is_empty();
    let prefix = if has_children { "▼ " } else { "  " };
    let summary = vnode_summary(node);
    let label = if summary.is_empty() {
        format!("{}{}{}", indent, prefix, node.kind)
    } else {
        format!("{}{}{} {}", indent, prefix, node.kind, summary)
    };
    let text_color = if is_selected {
        iced::Color::from_rgb(0.85, 0.4, 0.1)
    } else if has_children {
        iced::Color::from_rgb(0.2, 0.4, 0.7)
    } else {
        iced::Color::from_rgb(0.4, 0.4, 0.4)
    };

    let click_area = mouse_area(
        container(text(label).size(10).color(text_color))
            .style(move |_: &iced::Theme| {
                if is_selected {
                    container::Style {
                        background: Some(iced::Background::Color(iced::Color::from_rgba(
                            0.95, 0.85, 0.7, 0.6,
                        ))),
                        ..Default::default()
                    }
                } else {
                    container::Style::default()
                }
            })
            .padding(iced::Padding::new(2.0)),
    )
    .on_press(WrapperMsg::<C>::Debug(format!(
        "{}{}",
        DEBUG_SELECT_VNODE_PREFIX,
        node.id.as_u64()
    )));
    rows.push(click_area.into());

    if let Some(children) = tree.children(node.id) {
        for child in children {
            rdt_render_vtree::<C>(tree, child, depth + 1, selected, rows);
        }
    }
}

/// Left pane: the live element tree.
fn rdt_elements_tab<C: Component + 'static>(
    dt: &DevToolsState,
) -> iced::Element<'static, WrapperMsg<C>> {
    let vtree = dt.live_vtree.borrow().clone();
    let selected = dt.selected_vnode.borrow().clone();
    match vtree {
        Some(tree) => {
            let mut rows: Vec<iced::Element<'static, WrapperMsg<C>>> = Vec::new();
            if let Some(root) = tree.root() {
                rdt_render_vtree::<C>(&tree, root, 0, &selected, &mut rows);
            }
            let mut col = column![].spacing(1);
            for r in rows {
                col = col.push(r);
            }
            col.into()
        }
        None => column![text("组件树不可用")
            .size(11)
            .color(iced::Color::from_rgb(0.5, 0.5, 0.5))]
        .into(),
    }
}

/// Helper: clone the selected `VNode` out of the live VTree, or run `on_missing`.
fn rdt_with_selected<C: Component + 'static, F>(
    dt: &DevToolsState,
    on_missing: &str,
    f: F,
) -> iced::Element<'static, WrapperMsg<C>>
where
    F: FnOnce(&crate::ui::vnode::VNode) -> iced::Element<'static, WrapperMsg<C>>,
{
    let vtree = dt.live_vtree.borrow().clone();
    let selected = dt.selected_vnode.borrow().clone();
    match (vtree, selected) {
        (Some(tree), Some(id)) => match tree.get(id) {
            Some(node) => f(node),
            None => placeholder_panel::<WrapperMsg<C>>(on_missing),
        },
        _ => placeholder_panel::<WrapperMsg<C>>(on_missing),
    }
}

/// Title row for the right pane: the selected node's kind + a hint.
fn rdt_selected_title<C: Component + 'static>(
    dt: &DevToolsState,
) -> iced::Element<'static, WrapperMsg<C>> {
    let selected = dt.selected_vnode.borrow().clone();
    let vtree = dt.live_vtree.borrow().clone();
    let label = match (vtree.as_ref(), selected) {
        (Some(tree), Some(id)) => match tree.get(id) {
            Some(node) => {
                if !node.label.is_empty() {
                    node.label.clone()
                } else {
                    format!("{:?}", node.kind)
                }
            }
            None => "无选中元素".to_string(),
        },
        _ => "无选中元素 — 点击左侧元素树".to_string(),
    };
    text(label)
        .size(11)
        .color(iced::Color::from_rgb(0.2, 0.2, 0.2))
        .into()
}

/// 盒模型 section body (rust mode): declared inset diagram, or pending.
fn rdt_layout_section<C: Component + 'static>(
    dt: &DevToolsState,
) -> iced::Element<'static, WrapperMsg<C>> {
    rdt_with_selected::<C, _>(dt, "无选中元素", |node| {
        let cache = dt.live_cache.borrow().clone();
        let Some(cache) = cache else {
            return layout_pending_panel::<WrapperMsg<C>>();
        };
        let Some(computed) = cache.get(node.id) else {
            return layout_pending_panel::<WrapperMsg<C>>();
        };
        let bm = match &computed.box_model {
            Some(bm) => bm.clone(),
            None => {
                // No declared insets: show a minimal note instead of an empty
                // diagram.
                return text("(本节点无声明内边距)")
                    .size(10)
                    .color(iced::Color::from_rgb(0.6, 0.6, 0.6))
                    .into();
            }
        };
        let mut col = column![].spacing(4);
        col = col.push(render_box_model_diagram::<WrapperMsg<C>>(&bm));
        // Declared insets summary (measured content rect deferred — MVP).
        col = col.push(kv_row::<WrapperMsg<C>>(
            "content",
            "(尺寸待测量)".to_string(),
        ));
        col = col.push(kv_row::<WrapperMsg<C>>(
            "padding",
            format_insets(&bm.padding),
        ));
        col = col.push(kv_row::<WrapperMsg<C>>("border", format_insets(&bm.border)));
        col = col.push(kv_row::<WrapperMsg<C>>("margin", format_insets(&bm.margin)));
        col.into()
    })
}

/// Computed section body (rust mode): layout props + computed style k/v.
fn rdt_computed_section<C: Component + 'static>(
    dt: &DevToolsState,
) -> iced::Element<'static, WrapperMsg<C>> {
    rdt_with_selected::<C, _>(dt, "无选中元素", |node| {
        let mut col = column![].spacing(3);
        use crate::ui::vnode::VNodeProps;
        match &node.props {
            VNodeProps::Layout { spacing, padding } => {
                col = col.push(kv_row::<WrapperMsg<C>>("spacing", spacing.to_string()));
                col = col.push(kv_row::<WrapperMsg<C>>("padding", padding.to_string()));
            }
            VNodeProps::Container {
                padding,
                center_x,
                center_y,
            } => {
                col = col.push(kv_row::<WrapperMsg<C>>("padding", padding.to_string()));
                col = col.push(kv_row::<WrapperMsg<C>>("center_x", center_x.to_string()));
                col = col.push(kv_row::<WrapperMsg<C>>("center_y", center_y.to_string()));
            }
            VNodeProps::List { spacing } => {
                col = col.push(kv_row::<WrapperMsg<C>>("spacing", spacing.to_string()));
            }
            _ => {}
        }
        let cache = dt.live_cache.borrow().clone();
        let mut have = false;
        if let Some(cache) = cache {
            if let Some(computed) = cache.get(node.id) {
                for (k, v) in &computed.computed_style {
                    col = col.push(kv_row::<WrapperMsg<C>>(k.as_str(), v.clone()));
                    have = true;
                }
            }
        }
        if !have {
            col = col.push(
                text("(无 computed 样式)")
                    .size(9)
                    .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
            );
        }
        col.into()
    })
}

/// Properties section body (rust mode): the selected VNode's props fields.
fn rdt_props_section<C: Component + 'static>(
    dt: &DevToolsState,
) -> iced::Element<'static, WrapperMsg<C>> {
    rdt_with_selected::<C, _>(dt, "无选中元素", |node| {
        let mut col = column![].spacing(3);
        col = col.push(kv_row::<WrapperMsg<C>>("kind", format!("{:?}", node.kind)));
        col = col.push(kv_row::<WrapperMsg<C>>(
            "path",
            format!(
                "[{}]",
                node.path
                    .iter()
                    .map(|p| p.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        ));
        use crate::ui::vnode::VNodeProps;
        match &node.props {
            VNodeProps::Empty => {}
            VNodeProps::Text { content, .. } => {
                col = col.push(kv_row::<WrapperMsg<C>>("content", content.clone()))
            }
            VNodeProps::Button { label, .. } => {
                col = col.push(kv_row::<WrapperMsg<C>>("label", label.clone()))
            }
            VNodeProps::Input {
                placeholder,
                value,
                password,
            } => {
                col = col.push(kv_row::<WrapperMsg<C>>("placeholder", placeholder.clone()));
                col = col.push(kv_row::<WrapperMsg<C>>("value", value.clone()));
                col = col.push(kv_row::<WrapperMsg<C>>("password", password.to_string()));
            }
            VNodeProps::Textarea { placeholder, value } => {
                col = col.push(kv_row::<WrapperMsg<C>>("placeholder", placeholder.clone()));
                col = col.push(kv_row::<WrapperMsg<C>>("value", value.clone()));
            }
            VNodeProps::Checkbox { label, is_checked } => {
                col = col.push(kv_row::<WrapperMsg<C>>("label", label.clone()));
                col = col.push(kv_row::<WrapperMsg<C>>(
                    "is_checked",
                    is_checked.to_string(),
                ));
            }
            VNodeProps::Radio { label, is_selected } => {
                col = col.push(kv_row::<WrapperMsg<C>>("label", label.clone()));
                col = col.push(kv_row::<WrapperMsg<C>>(
                    "is_selected",
                    is_selected.to_string(),
                ));
            }
            VNodeProps::Select {
                options,
                selected_index,
            } => {
                col = col.push(kv_row::<WrapperMsg<C>>(
                    "options",
                    format!("[{}]", options.join(", ")),
                ));
                col = col.push(kv_row::<WrapperMsg<C>>(
                    "selected_index",
                    format!("{:?}", selected_index),
                ));
            }
            VNodeProps::Layout { spacing, padding } => {
                col = col.push(kv_row::<WrapperMsg<C>>("spacing", spacing.to_string()));
                col = col.push(kv_row::<WrapperMsg<C>>("padding", padding.to_string()));
            }
            VNodeProps::Container {
                padding,
                center_x,
                center_y,
            } => {
                col = col.push(kv_row::<WrapperMsg<C>>("padding", padding.to_string()));
                col = col.push(kv_row::<WrapperMsg<C>>("center_x", center_x.to_string()));
                col = col.push(kv_row::<WrapperMsg<C>>("center_y", center_y.to_string()));
            }
            VNodeProps::Scrollable { .. } => {}
            VNodeProps::Slider {
                min,
                max,
                value,
                step,
            } => {
                col = col.push(kv_row::<WrapperMsg<C>>("min", format!("{}", min)));
                col = col.push(kv_row::<WrapperMsg<C>>("max", format!("{}", max)));
                col = col.push(kv_row::<WrapperMsg<C>>("value", format!("{}", value)));
                col = col.push(kv_row::<WrapperMsg<C>>("step", format!("{:?}", step)));
            }
            VNodeProps::ProgressBar { progress } => {
                col = col.push(kv_row::<WrapperMsg<C>>("progress", format!("{}", progress)))
            }
            VNodeProps::List { spacing } => {
                col = col.push(kv_row::<WrapperMsg<C>>("spacing", spacing.to_string()))
            }
            VNodeProps::Table {
                spacing,
                col_spacing,
                ..
            } => {
                col = col.push(kv_row::<WrapperMsg<C>>("spacing", spacing.to_string()));
                col = col.push(kv_row::<WrapperMsg<C>>(
                    "col_spacing",
                    col_spacing.to_string(),
                ));
            }
        }
        col.into()
    })
}

/// One collapsible section (rust mode). Header click emits
/// `__inspector_section_<tail>`.
fn rdt_collapsible_section<C: Component + 'static>(
    title: &'static str,
    collapsed: bool,
    tail: &str,
    body: iced::Element<'static, WrapperMsg<C>>,
) -> iced::Element<'static, WrapperMsg<C>> {
    let marker = if collapsed { "▸" } else { "▾" };
    let header = mouse_area(
        row![
            text(marker).size(10),
            text(title)
                .size(11)
                .color(iced::Color::from_rgb(0.2, 0.4, 0.8)),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center),
    )
    .on_press(WrapperMsg::<C>::Debug(format!(
        "{}{}",
        DEBUG_INSPECTOR_SECTION_PREFIX, tail
    )));

    let mut col = column![]
        .spacing(3)
        .push(container(header).padding([2.0, 4.0]));
    if !collapsed {
        col = col.push(body);
    }
    col.into()
}

/// Right pane: selected-node title + three collapsible sections.
fn rdt_inspector<C: Component + 'static>(
    dt: &DevToolsState,
) -> iced::Element<'static, WrapperMsg<C>> {
    let secs = *dt.inspector_sections.borrow();
    let mut col = column![].spacing(6);
    col = col.push(rdt_selected_title::<C>(dt));
    col = col.push(rdt_collapsible_section::<C>(
        "盒模型 Box Model",
        secs.box_collapsed,
        "box",
        rdt_layout_section::<C>(dt),
    ));
    col = col.push(rdt_collapsible_section::<C>(
        "Computed",
        secs.computed_collapsed,
        "computed",
        rdt_computed_section::<C>(dt),
    ));
    col = col.push(rdt_collapsible_section::<C>(
        "Properties",
        secs.props_collapsed,
        "props",
        rdt_props_section::<C>(dt),
    ));
    col.into()
}

/// Full DevTools panel: header + [element tree | divider | inspector].
fn rdt_devtools_panel<C: Component + 'static>(
    dt: &DevToolsState,
) -> iced::Element<'static, WrapperMsg<C>> {
    let close_btn = container(
        mouse_area(
            text("✕")
                .size(11)
                .color(iced::Color::from_rgb(0.5, 0.5, 0.5)),
        )
        .on_press(WrapperMsg::<C>::Debug("__close_devtools".to_string())),
    )
    .style(|_: &iced::Theme| container::Style {
        background: Some(iced::Background::Color(iced::Color::from_rgb(
            0.95, 0.95, 0.95,
        ))),
        border: iced::Border {
            radius: 3.0.into(),
            ..Default::default()
        },
        ..Default::default()
    })
    .padding(iced::Padding::new(4.0));
    let header = row![
        text("DevTools · rust").size(11),
        text("(F12 关闭)")
            .size(9)
            .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        close_btn,
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill);

    let ratio = (*dt.inspector_split_ratio.borrow()).clamp(0.1, 0.9);
    let tree_pane = scrollable(rdt_elements_tab::<C>(dt))
        .width(iced::Length::FillPortion((ratio * 1000.0) as u16))
        .height(iced::Length::Fill);
    let inspector_pane = scrollable(rdt_inspector::<C>(dt))
        .width(iced::Length::FillPortion(((1.0 - ratio) * 1000.0) as u16))
        .height(iced::Length::Fill);
    let divider = mouse_area(
        container(iced::widget::Space::new().width(6))
            .style(|_: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(iced::Color::from_rgb(
                    0.82, 0.82, 0.82,
                ))),
                ..Default::default()
            })
            .width(6)
            .height(iced::Length::Fill),
    )
    .on_press(WrapperMsg::<C>::Debug("__inner_divider_press".to_string()));
    let content = row![tree_pane, divider, inspector_pane]
        .spacing(0)
        .width(iced::Length::Fill)
        .height(iced::Length::Fill);

    let panel_width = *dt.devtools_panel_width.borrow();
    let panel_col = column![header, content]
        .spacing(4)
        .width(panel_width)
        .height(iced::Length::Fill);

    container(panel_col)
        .style(|_: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(iced::Color::from_rgb(
                0.98, 0.98, 0.98,
            ))),
            border: iced::Border {
                color: iced::Color::from_rgb(0.85, 0.85, 0.85),
                width: 1.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        })
        .padding(iced::Padding::new(6.0))
        .width(panel_width)
        .height(iced::Length::Fill)
        .into()
}

/// Format a debug `EdgeInsets` as `t / r / b / l`.
fn vnode_summary(node: &crate::ui::vnode::VNode) -> String {
    use crate::ui::vnode::{VNodeKind, VNodeProps};
    let child_count = node.children.len();
    match (&node.kind, &node.props) {
        (VNodeKind::Text, VNodeProps::Text { content, .. }) => {
            let snippet: String = content.chars().take(20).collect();
            if content.chars().count() > 20 {
                format!("\"{}…\"", snippet)
            } else {
                format!("\"{}\"", snippet)
            }
        }
        (VNodeKind::Button, VNodeProps::Button { label, .. }) => {
            let snippet: String = label.chars().take(20).collect();
            format!("[{}]", snippet)
        }
        (VNodeKind::Input, VNodeProps::Input { placeholder, .. }) => {
            format!("placeholder=\"{}\"", placeholder)
        }
        (VNodeKind::Textarea, VNodeProps::Textarea { placeholder, .. }) => {
            format!("placeholder=\"{}\"", placeholder)
        }
        (VNodeKind::Checkbox, VNodeProps::Checkbox { label, is_checked }) => {
            format!("{}={}", label, if *is_checked { "✓" } else { "✗" })
        }
        (VNodeKind::Radio, VNodeProps::Radio { label, is_selected }) => {
            format!("{}={}", label, if *is_selected { "✓" } else { "✗" })
        }
        (
            VNodeKind::Select,
            VNodeProps::Select {
                options,
                selected_index,
            },
        ) => {
            format!("{} opts, sel {:?}", options.len(), selected_index)
        }
        (VNodeKind::Slider, VNodeProps::Slider { value, .. }) => {
            format!("value={:.2}", value)
        }
        (VNodeKind::ProgressBar, VNodeProps::ProgressBar { progress }) => {
            format!("{:.0}%", progress * 100.0)
        }
        (_, _) if child_count > 0 => format!("({} children)", child_count),
        _ => String::new(),
    }
}

fn format_insets(ei: &crate::ui::debug::EdgeInsets) -> String {
    format!(
        "{:.0} / {:.0} / {:.0} / {:.0}",
        ei.top, ei.right, ei.bottom, ei.left
    )
}

#[cfg(test)]
mod tick_wrap_focus_tests {
    use super::TickWrap;
    use crate::ui::component::Component;
    use crate::ui::iced::focus_target::{is_input_focused, report_input_focus_status};
    use crate::ui::View;

    #[derive(Debug, Default)]
    struct DummyWindow;

    impl Component for DummyWindow {
        type Msg = ();
        fn on(&mut self, _msg: Self::Msg) {}
        fn view(&self) -> View<Self::Msg> {
            View::empty()
        }
    }

    #[test]
    fn tick_wrap_drop_clears_reported_input_focus() {
        let id = "auto_input_tick_wrap_drop_0_false";
        report_input_focus_status(id, true);
        assert!(is_input_focused(id));
        {
            let _wrap = TickWrap::<DummyWindow>::default();
        }
        assert!(
            !is_input_focused(id),
            "closing a TickWrap window must clear stale input focus"
        );
    }
}


#[cfg(test)]
mod extract_handler_tests {
    use super::extract_handler_from_view;
    use crate::ui::View;

    #[test]
    fn extract_handler_from_view_dispatches_on_text_for_input_and_textarea() {
        let input = View::input("查找").on_text(|s| format!("in:{s}")).build();
        assert_eq!(
            extract_handler_from_view(&input, "type_text", "L").as_deref(),
            Some("in:L")
        );
        assert_eq!(
            extract_handler_from_view(&input, "clear", "L").as_deref(),
            Some("in:")
        );

        let ta = View::textarea("body").on_text(|s| format!("ta:{s}")).build();
        assert_eq!(
            extract_handler_from_view(&ta, "type_text", "Z").as_deref(),
            Some("ta:Z")
        );
        assert_eq!(
            extract_handler_from_view(&ta, "clear", "Z").as_deref(),
            Some("ta:")
        );
    }

    #[test]
    fn extract_handler_from_view_blocks_disabled_button_and_allows_enabled() {
        let disabled = View::button("Save")
            .title("Save tip")
            .disabled(true)
            .on_click(|_| "clicked")
            .build();
        assert_eq!(extract_handler_from_view(&disabled, "press", ""), None);
        assert_eq!(extract_handler_from_view(&disabled, "click", ""), None);

        let enabled = View::button("Save")
            .title("Save tip")
            .disabled(false)
            .on_click(|_| "clicked")
            .build();
        assert_eq!(extract_handler_from_view(&enabled, "press", ""), Some("clicked"));
        assert_eq!(extract_handler_from_view(&enabled, "click", ""), Some("clicked"));
    }

    #[test]
    fn m7_palette_scoped_input_key_and_modal_dismiss_dispatch() {
        let input = View::input("Search")
            .on_submit("submit")
            .navigation(vec![
                ("up".to_string(), "move_up"),
                ("down".to_string(), "move_down"),
            ])
            .build();
        let modal = View::Popover {
            anchor: crate::ui::view::PopoverAnchor::Point { x: 0.0, y: 0.0 },
            content: Box::new(input),
            placement: crate::ui::view::PopoverPlacement::Modal,
            open: true,
            on_dismiss: Some("dismiss"),
        };
        assert_eq!(super::extract_scoped_input_key_from_view(&modal, "up"), Some("move_up"));
        assert_eq!(super::extract_scoped_input_key_from_view(&modal, "down"), Some("move_down"));
        assert_eq!(super::extract_scoped_input_key_from_view(&modal, "enter"), Some("submit"));
        assert_eq!(super::extract_modal_dismiss_from_view(&modal), Some("dismiss"));
        assert_eq!(super::mcp_key_to_scoped("Enter"), Some("enter"));
        assert_eq!(super::mcp_key_to_scoped("ArrowUp"), Some("up"));
        assert_eq!(super::mcp_key_to_scoped("ArrowDown"), Some("down"));
        assert_eq!(super::mcp_key_to_scoped("Escape"), None);
    }
}
