use ace_av::age_package::{WidgetElement, WidgetViewItem};

use crate::ui::ace_svg;
use crate::ui::aura_layout_helpers::parse_coords_extent;
use crate::ui::view::{MediaEventHandler, MediaEventPayload, PointerMoveHandler};
use crate::ui::ace_package_bridge::PenPhase;
use crate::ui::aura_layout_helpers::{rederive_layout, RederivedLayout};
use crate::ui::iced::image_surface_input::ImageSurfaceCallback;
use crate::ui::style::{SizeValue, StyleClass};
use crate::ui::style::StyleClass as _;
use crate::ui::view::{PopoverAnchor, PopoverPlacement, SelectCallback};
use crate::ui::{Style, View};

use super::{package_images::{PackageImages, SurfaceCallbacks}, AceStateValue, MediaKey, NodeDesktopMsg, PackageFrame};
use crate::ui::ace_actions::{Registry, ToolbarItem};
use crate::ui::ace_condition::{self, Value};
use std::sync::Arc;

pub(super) fn view(
    session: i32,
    instance: usize,
    frame: &PackageFrame,
    images: Option<&PackageImages>,
    outlet: Option<&View<NodeDesktopMsg>>,
    routed: bool,
    dialogs: &mut Vec<View<NodeDesktopMsg>>,
    actions: &Registry,
) -> View<NodeDesktopMsg> {
    let mut context = FrameView {
        session,
        instance,
        frame,
        images,
        routed,
        dialogs,
        actions,
        viewports: super::package_viewport::resolve(frame),
        anchor_pane: None,
        trigger_toggle: None,
    };
    let mut builder = View::col()
        .children(context.items(&frame.view, &mut Vec::new(), outlet))
        .spacing(4);
    if let Some(images) = images {
        images.finish_frame(instance, frame.revision);
    }
    super::package_viewport::publish(session, instance, context.viewports.clone());
    if owns_viewport(frame) {
        let style = if routed && outlet.is_some() {
            "w-full h-full bg-background text-foreground"
        } else {
            "w-full h-full"
        };
        builder = builder.style(style);
    }
    builder.build()
}

/// A fullscreen package provides its own scroll regions.
pub(super) fn owns_viewport(frame: &PackageFrame) -> bool {
    let mut roots = frame.view.iter().filter(|item| !matches!(item, WidgetViewItem::Timer(_)));
    let (Some(WidgetViewItem::Element(root)), None) = (roots.next(), roots.next()) else {
        return false;
    };
    style(root).is_some_and(|style| {
        style
            .classes
            .iter()
            .rev()
            .find_map(|class| match class {
                StyleClass::Height(size) => Some(matches!(size, SizeValue::Full | SizeValue::Screen)),
                StyleClass::MinHeight(mh) => Some(*mh >= 9999.0),
                _ => None,
            })
            .unwrap_or(false)
    })
}

pub(super) fn focus_id(session: i32, instance: usize, target: &str) -> String {
    format!("ace-package-focus/{session}/{instance}/{target}")
}

struct FrameView<'a> {
    session: i32,
    instance: usize,
    frame: &'a PackageFrame,
    images: Option<&'a PackageImages>,
    routed: bool,
    dialogs: &'a mut Vec<View<NodeDesktopMsg>>,
    actions: &'a Registry,
    /// PLAN-1135: viewport children and the frame path of their scroll container.
    viewports: Vec<(Vec<usize>, super::package_viewport::ViewportTarget)>,
    /// Nearest scroll-pane's controller. An unbound nested pane masks its parent.
    anchor_pane: Option<Arc<str>>,
    /// PLAN-132：正在渲染 sheet 触发器时，其中无点击目标的按钮以"切换开合"为动作。
    trigger_toggle: Option<NodeDesktopMsg>,
}

impl FrameView<'_> {
    /// PLAN-120：`enabled_if` 的字段读，取本帧的合并根状态。`.store.x` 与 `x`
    /// 同义；导入的 store 字段在状态里带 `st_` 前缀。
    fn condition_field(&self, name: &str) -> Option<Value> {
        let name = name.trim_start_matches("store.").trim_start_matches('.');
        self.frame.states().iter()
            .find(|(key, _)| key == name || *key == format!("st_{name}") || key.strip_prefix("st_") == Some(name))
            .and_then(|(_, value)| match value {
                AceStateValue::Int(value) => Some(Value::Int(*value)),
                AceStateValue::Bool(value) => Some(Value::Bool(*value)),
                AceStateValue::Str(value) => Some(Value::Str(value.clone())),
                AceStateValue::F32(_)
                | AceStateValue::F64(_)
                | AceStateValue::I64(_)
                | AceStateValue::U64(_)
                | AceStateValue::List(_)
                | AceStateValue::Record(_) => None,
            })
    }

    /// PLAN-120：`menubar-menu` = 触发器 + 弹层条目。触发器切换本菜单的开合，
    /// 弹层锚在触发器下方；点外部收起，任一受检点击也收起。
    fn menubar_menu(
        &mut self,
        element: &WidgetElement,
        path: &mut Vec<usize>,
        _style: Option<Style>,
    ) -> View<NodeDesktopMsg> {
        let mut trigger: Option<&WidgetElement> = None;
        let mut content: Option<(usize, &WidgetElement)> = None;
        for (slot, child) in element.children.iter().enumerate() {
            if let WidgetViewItem::Element(child) = child {
                match child.tag.as_str() {
                    "menubar-trigger" if trigger.is_none() => trigger = Some(child),
                    "menubar-content" if content.is_none() => content = Some((slot, child)),
                    _ => {}
                }
            }
        }
        let label = trigger
            .and_then(|child| {
                child.label.clone()
                    .or_else(|| prop(child, "text").map(str::to_string))
                    .or_else(|| first_text(&child.children).map(str::to_string))
            })
            .unwrap_or_default();
        let menu = path.to_vec();
        let trigger_view = View::Button {
            label,
            onclick: self.menubar_action(&menu, None),
            style: Style::parse("px-2 py-1").ok(),
            on_right_click: None,
            content: None,
            disabled: false,
            keyboard: None,
        };
        let Some((content_slot, content_element)) = content else {
            return trigger_view;
        };
        path.push(content_slot);
        let content = self.menubar_panel(content_element, path);
        path.pop();
        let menu_key = menu.clone();
        View::Popover {
            anchor: PopoverAnchor::Widget(Box::new(trigger_view)),
            content: Box::new(content),
            placement: PopoverPlacement::BottomStart,
            open: menubar_is_open(self.session, self.instance, &menu),
            on_dismiss: Some(self.menubar_action(&menu_key, Some(0))),
        }
    }

    fn menubar_panel(&mut self, element: &WidgetElement, path: &mut Vec<usize>) -> View<NodeDesktopMsg> {
        let mut chrome = Style::parse(
            "w-60 bg-popover text-popover-foreground border border-border rounded-md shadow-md p-1",
        ).unwrap_or_default();
        if let Some(authored) = style(element) {
            chrome.classes.extend(authored.classes);
        }
        View::col()
            .with_style(chrome)
            .children(self.items(&element.children, path, None))
            .build()
    }

    fn menubar_item(
        &self,
        element: &WidgetElement,
        path: &[usize],
        item_style: Option<Style>,
    ) -> View<NodeDesktopMsg> {
        let title = menu_label(element);
        let shortcut = prop(element, "shortcut").or_else(|| {
            element.children.iter().find_map(|item| match item {
                WidgetViewItem::Element(child) if child.tag == "menubar-shortcut" => {
                    Some(menu_label(child))
                }
                _ => None,
            })
        });
        let checked = element.tag == "menubar-checkbox-item"
            && prop(element, "checked") == Some("true");
        let disabled = prop(element, "disabled") == Some("true")
            || prop(element, "enabled") == Some("false");
        let action = (!disabled).then(|| {
            self.routed.then(|| self.frame.link(path)).flatten().or_else(|| self.frame.click(path))
                .map(|target| self.action(target))
        }).flatten();
        let button = menu_button(title, prop(element, "icon"), checked, shortcut,
            action.clone(), item_style);
        self.focusable(button, path, action)
    }

    fn menubar_sub(&mut self, element: &WidgetElement, path: &mut Vec<usize>) -> View<NodeDesktopMsg> {
        let title = element.children.iter().find_map(|item| match item {
            WidgetViewItem::Element(child) if child.tag == "menubar-sub-trigger" => Some(menu_label(child)),
            _ => None,
        }).unwrap_or_default();
        let open = menubar_is_open(self.session, self.instance, path);
        let toggle = self.menubar_action(path, None);
        let trigger = menu_button(title, None, false,
            Some(if open { "⌄" } else { "›" }), Some(toggle.clone()), None);
        let trigger = self.focusable(trigger, path, Some(toggle));
        let mut column = View::col().style("w-full").child(trigger);
        if open {
            for (slot, item) in element.children.iter().enumerate() {
                if let WidgetViewItem::Element(content) = item {
                    if content.tag == "menubar-sub-content" {
                        path.push(slot);
                        column = column.child(View::col().style("w-full pl-3")
                            .children(self.items(&content.children, path, None)).build());
                        path.pop();
                    }
                }
            }
        }
        column.build()
    }

    fn menubar_action(&self, menu: &[usize], target: Option<usize>) -> NodeDesktopMsg {
        NodeDesktopMsg::MenubarAction {
            session: self.session,
            instance: self.instance,
            revision: self.frame.revision,
            menu: menu.to_vec(),
            target,
        }
    }

    /// PLAN-120：空的 `toolbar {}` 占位按注册表合成按钮。每个按钮派发它所指
    /// 动作的 handler，`enabled_if` 为假或读不到时禁用。
    fn toolbar(&self, style: Option<Style>) -> View<NodeDesktopMsg> {
        let mut buttons = Vec::new();
        for item in &self.actions.toolbar {
            match item {
                ToolbarItem::Separator => buttons.push(View::text("│")),
                ToolbarItem::Action(id) => {
                    let Some(action) = self.actions.actions.iter().find(|action| action.id == *id) else {
                        buttons.push(View::text(format!("ace.actions: unknown action `{id}`")));
                        continue;
                    };
                    let enabled = ace_condition::action_enabled(&self.actions, &action.handler, &|name| self.condition_field(name));
                    let onclick = enabled.then(|| NodeDesktopMsg::PackageShortcut {
                        session: self.session,
                        message: action.handler.clone(),
                    });
                    let mut content = Vec::new();
                    if !action.icon.is_empty() {
                        content.push(View::Image {
                            src: super::widgets::resources::resolve_icon_src(&action.icon),
                            style: Style::parse("w-4 h-4").ok(),
                        });
                    }
                    buttons.push(View::Button {
                        label: if action.title.is_empty() { action.id.clone() } else { action.title.clone() },
                        onclick: onclick.unwrap_or(NodeDesktopMsg::BridgeTick),
                        style: Style::parse("px-2 py-1").ok(),
                        on_right_click: None,
                        content: (!content.is_empty()).then(|| Box::new(View::row().spacing(6).children(content).build())),
                        disabled: !enabled,
                        keyboard: None,
                    });
                }
            }
        }
        View::row().spacing(4).with_style(style.unwrap_or_default()).children(buttons).build()
    }

    fn items(
        &mut self,
        items: &[WidgetViewItem],
        path: &mut Vec<usize>,
        outlet: Option<&View<NodeDesktopMsg>>,
    ) -> Vec<View<NodeDesktopMsg>> {
        items
            .iter()
            .enumerate()
            .filter_map(|(slot, item)| match item {
                WidgetViewItem::Text(text) => Some(View::text(text.clone())),
                WidgetViewItem::Element(element) => {
                    path.push(slot);
                    let viewport = self.viewports.iter().find(|(at, _)| at == path).map(|(_, target)| target.controller.clone());
                    let mut rendered = self.element(element, path, outlet);
                    if let Some(controller) = viewport {
                        super::package_viewport::name_scrollable(&mut rendered, &controller);
                    }
                    if let (Some(pane), Some(key)) = (&self.anchor_pane, prop(element, "scroll-anchor")) {
                        if !key.is_empty() && element.tag != "scroll-pane" {
                            rendered = View::ScrollAnchorMark {
                                pane: pane.clone(),
                                key: key.into(),
                                child: Box::new(rendered),
                            };
                        }
                    }
                    path.pop();
                    if let Some(id_tag) = prop(element, "key")
                    .or_else(|| prop(element, "id"))
                    .filter(|v| !v.is_empty())
                {
                    rendered = rendered.with_selection_instance(
                        View::<NodeDesktopMsg>::selection_instance_hash(id_tag),
                    );
                }
                Some(rendered)
                }
                WidgetViewItem::Timer(_) => None,
            })
            .collect()
    }

    fn element(
        &mut self,
        element: &WidgetElement,
        path: &mut Vec<usize>,
        outlet: Option<&View<NodeDesktopMsg>>,
    ) -> View<NodeDesktopMsg> {
        if self.frame.is_widget(path) {
            // A widget whose only item is an absolute root hands that root to
            // the parent layout directly. Behind a column wrapper it would stay
            // in the parent's flow, where iced gives a child without in-flow
            // content no space (020's hidden 1x1 media host was laid out 0x0).
            let roots = element.children.iter().enumerate()
                .filter(|(_, child)| !matches!(child, WidgetViewItem::Timer(_)))
                .collect::<Vec<_>>();
            if let [(index, WidgetViewItem::Element(root))] = roots.as_slice() {
                if style(root).is_some_and(|style| {
                    style.classes.iter().any(|class| matches!(class, StyleClass::Absolute))
                }) {
                    path.push(*index);
                    let rendered = self.element(root, path, None);
                    path.pop();
                    return rendered;
                }
            }
            return View::col().children(self.items(&element.children, path, None)).build();
        }
        let style = style(element);
        if style.as_ref().is_some_and(Style::is_hidden) {
            return View::empty();
        }
        // PLAN-043 (jade): `show: <expr>` false → not displayed, state kept.
        // The Vue generator emits `v-show` for the same declaration; here the
        // widget is simply not built this frame — keyed state (editor cores,
        // histories, carets) lives in the registries and survives.

        if prop(element, "show") == Some("false") {
            return View::empty();
        }
        if element.tag == "outlet" {
            return outlet.cloned().unwrap_or_else(View::empty);
        }
        if element.tag == "scroll-pane" {
            use crate::ui::{scroll::ScrollAxes, view::ScrollControllerBinding};
            let axis = prop(element, "axis").or_else(|| prop(element, "direction")).unwrap_or("y");
            let key = prop(element, "controller").filter(|value| !value.is_empty()).map(Arc::<str>::from);
            let parent = std::mem::replace(&mut self.anchor_pane, key.clone());
            let items = self.items(&element.children, path, outlet);
            self.anchor_pane = parent;
            let mut pane = View::scrollable(View::col().children(items).build())
                .axes(ScrollAxes::from_keyword(axis));
            if let Some(style) = style {
                pane = pane.with_style(style);
            }
            if let Some(key) = key {
                let mut controller = ScrollControllerBinding::new(key);
                if let Some(target) = prop(element, "anchor-target").filter(|key| !key.is_empty()) {
                    let revision = prop(element, "anchor-revision").unwrap_or_default();
                    controller.anchor = Some((target.into(), revision.into()));
                }
                pane = pane.controller(controller);
            }
            return pane.build();
        }
        // PLAN-120：没有子元素的 `toolbar` 是注册表工具栏的占位。
        if element.tag == "toolbar" && element.children.is_empty() {
            return self.toolbar(style);
        }
        // PLAN-120：声明式 menubar 组件族。触发器开合菜单，条目经弹层呈现；
        // 任一受检点击或点外部都会收起（宿主侧开合表，见 `menubar_*`）。
        if element.tag == "menubar-menu" {
            return self.menubar_menu(element, path, style);
        }
        if element.tag == "menubar" {
            let content = View::row().spacing(2).children(self.items(&element.children, path, None)).build();
            let container = View::container(content);
            return match style {
                Some(style) => container.with_style(style).build(),
                None => container.build(),
            };
        }
        match element.tag.as_str() {
            "menubar-content" => return self.menubar_panel(element, path),
            "menubar-item" | "menubar-checkbox-item" => return self.menubar_item(element, path, style),
            "menubar-separator" => return View::container(View::empty()).style("w-full h-px my-1 bg-border").build(),
            "menubar-sub" => return self.menubar_sub(element, path),
            _ => {}
        }
        if element.tag == "svg" {
            return match ace_svg::checked_document(element) {
                Ok(document) => View::Image {
                    src: format!("svgdoc:{document}"),
                    style,
                },
                Err(error) => View::text(error),
            };
        }
        // PLAN-132：dialog 有两条路。①绑定开合的（`open: true` 已打开，或元素带
        // onclose 处理器）：已打开时走下方 PLAN-120 臂——面板外点击/Esc 派发 onclose
        // （`ace-package-widgets.md`）；未打开时为空。②触发器驱动的（没有绑定，
        // 有 `dialog-trigger` 子元素）：触发器留在文档流、点击切换开合，内容是
        // 视口居中的模态面板，开合状态记在宿主侧。此前 ② 也被画成空——Gallery
        // 的 Dialog 页预览区在 Iced 侧是空白。
        let open_literal = prop(element, "open") == Some("true");
        let has_trigger = element.children.iter().any(|item| {
            matches!(item, WidgetViewItem::Element(child) if child.tag == "dialog-trigger")
        });
        // "带 onclose 处理器"看元素自己的事件：帧在 dialog 未打开时不登记点击表，
        // 查表在关闭态永远是空。带触发器又带 onclose 的 dialog 归入绑定一路。
        let has_onclose = element
            .events
            .iter()
            .any(|event| event.key.eq_ignore_ascii_case("onclose"));
        let bound_dialog = element.tag == "dialog" && (open_literal || has_onclose);
        let trigger_driven_dialog = element.tag == "dialog"
            && !bound_dialog
            && has_trigger;
        if trigger_driven_dialog {
            return self.overlay(element, path, "dialog", PopoverPlacement::Modal);
        }
        if matches!(element.tag.as_str(), "drawer" | "alert-dialog" | "dialog") && !open_literal {
            return View::empty();
        }
        // PLAN-132（AC-09）：Sheet——触发器留在文档流，内容作为贴视口边的浮层
        // （按 `side`：right 缺省，left/top/bottom），带全客户区遮罩，面板外
        // 点击或 Esc 关闭。开合状态在宿主侧（见 `sheet_toggle`）。
        if element.tag == "sheet" {
            return self.sheet(element, path);
        }
        if element.tag == "terminal" {
            return self.terminal(element, path, style);
        }
        if element.tag == "input" {
            return self.input(element, path);
        }
        if element.tag == "textarea" {
            return self.textarea(element, path, style);
        }
        // PLAN-120（T-15）：受检帧的编辑器控件。身份取元素 `key`（循环键或
        // `key` 属性），与宿主内建共用 `code_editor::storage_key`——
        // `code_editor_text("tab-main")` 读的就是这一台；变更/光标事件按受检
        // 事件目标派发（`oninput`/`oncursor` 都不带载荷，处理器读注册表）。
        if matches!(element.tag.as_str(), "code_editor" | "code-editor") {
            return self.code_editor(element, path, style);
        }
        // PLAN-041: checked `autodown_editor` projection. Content is the
        // evaluated `content` prop; `oninput` delivers the emitted document
        // text (EditorText); `on "open-wiki-link"` delivers target/anchor.
        #[cfg(feature = "autodown")]
        if matches!(element.tag.as_str(), "autodown_editor" | "autodown-editor") {
            return self.autodown_editor(element, path, style);
        }
        #[cfg(feature = "autodown")]
        if element.tag == "autodown" {
            return self.autodown(element, path, style);
        }
        #[cfg(all(windows, feature = "doc-surface"))]
        if element.tag == "doc-surface" {
            let url = prop(element, "url").unwrap_or_default();
            let split = crate::ui::ace_state_bridge::checked_back_split_base();
            let merged = split.is_none() && self.frame.document_backend.strong_count() > 0;
            let base = split.as_deref().unwrap_or("autodoc://localhost");
            if (merged || split.is_some()) && url.strip_prefix(base).is_some_and(|path| path.starts_with("/api/")) {
                let key = format!("package/{}/{}/{path:?}", self.session, self.instance);
                if merged {
                    crate::ui::doc_surface::bind_backend(&key, self.frame.document_backend.clone());
                }
                let mut props = vec![("key".to_owned(), key)];
                for name in ["url", "width", "height"] {
                    if let Some(value) = prop(element, name) {
                        props.push((name.to_owned(), value.to_owned()));
                    }
                }
                return View::Custom { name: element.tag.clone(), props, events: Vec::new(), style };
            }
        }
        if element.tag == "video" {
            return self.video(element, path, style);
        }
        if let Some((target, generation)) = self.frame.media(path, MediaKey::Seek) {
            return self.progress(element, path, target, generation, style);
        }
        let mut children = self.items(&element.children, path, outlet);
        if matches!(element.tag.as_str(), "alert-dialog" | "dialog") {
            // A modal's viewport is the window, even when its owner scrolls.
            let dialog = element.tag == "dialog";
            let on_dismiss = if dialog {
                self.frame.click(path).map(|target| self.action(target))
            } else {
                None
            };
            let placement = if dialog && prop(element, "closeOnOutside") == Some("false") {
                PopoverPlacement::ModalExplicit
            } else {
                PopoverPlacement::Modal
            };
            self.dialogs.push(View::Popover {
                anchor: PopoverAnchor::Widget(Box::new(View::empty())),
                content: Box::new(View::col().children(children).build()),
                placement,
                open: true,
                on_dismiss,
            });
            return View::empty();
        }
        let label = element.label.as_deref().or_else(|| prop(element, "text"));
        let link = self.routed.then(|| self.frame.link(path)).flatten();
        let click = link.or_else(|| self.frame.click(path)).map(|target| self.action(target));
        let control = self.frame.control(path);
        let context_menu = control.and_then(|control| control.context_menu).map(|target| self.action(target));
        let double_click = control.and_then(|control| control.double_click).map(|target| self.action(target));
        if element.tag == "checkbox" {
            return View::Checkbox {
                is_checked: prop(element, "checked") == Some("true"),
                label: label.unwrap_or_default().to_owned(),
                on_toggle: click,
                style,
            };
        }
        // PLAN-136（AC-01）：PLAN-132 r4 列为计划外的缺项标签在包面的投影——
        // 外观取共用默认表（`style()` 的默认分支已解析进 `style`），这里只
        // 决定发成什么控件。此前它们都退回通用列，默认行到了包面也显不出来。
        if element.tag == "select" {
            let options = select_options(element);
            let placeholder = prop(element, "placeholder").map(str::to_owned);
            let selected = prop(element, "value")
                .and_then(|value| options.iter().position(|option| option == value));
            let on_select = click.clone().map(|message| {
                SelectCallback::new(move |_, _| message.clone())
            });
            return self.focusable(
                View::Select { options, selected_index: selected, placeholder, on_select, style },
                path,
                click,
            );
        }
        if element.tag == "radio" {
            return View::Radio {
                label: label.unwrap_or_default().to_owned(),
                is_selected: prop(element, "checked") == Some("true"),
                on_select: click,
                style,
            };
        }
        // 开关：胶囊按钮，圆点字形随 `checked` 翻转（与 Vue 受检渲染器同一形态）。
        if element.tag == "switch" {
            let checked = prop(element, "checked") == Some("true");
            let glyph = if checked { "◉" } else { "○" };
            let text = label
                .filter(|label| !label.is_empty())
                .map(|label| format!("{glyph} {label}"))
                .unwrap_or_else(|| glyph.to_owned());
            let activation = click.clone().unwrap_or(NodeDesktopMsg::BridgeTick);
            let button = View::row()
                .child(View::Button {
                    label: text,
                    onclick: activation.clone(),
                    style,
                    on_right_click: None,
                    content: None,
                    disabled: prop(element, "disabled") == Some("true"),
                    keyboard: None,
                })
                .build();
            return self.focusable(button, path, Some(activation));
        }
        // 链接：主色下划线的文字；带链接/点击目标时整段可点。
        if element.tag == "a" {
            let text = label
                .map(str::to_owned)
                .or_else(|| first_text(&element.children).map(str::to_owned))
                .unwrap_or_else(|| prop(element, "href").unwrap_or_default().to_owned());
            let view = if children.is_empty() {
                View::Text {
                    content: text,
                    style: style.map(text_style_without_margins),
                    selectable: selectable_prop(element, click.is_none()),
                }
            } else {
                View::col().with_style(style.unwrap_or_default()).children(children).build()
            };
            let view = pointer_events(view, click.clone(), double_click, context_menu);
            return self.focusable(view, path, click);
        }
        // 列表：默认行带 `list-disc` 时在每项前画圆点（Iced 没有列表标记）。
        if matches!(element.tag.as_str(), "ul" | "ol") {
            let disc = style.as_ref().is_some_and(|style| style.classes.contains(&StyleClass::ListDisc));
            let mut items = Vec::new();
            for (index, child) in element.children.iter().enumerate() {
                match child {
                    WidgetViewItem::Text(text) if disc => items.push(View::text(format!("• {text}"))),
                    WidgetViewItem::Text(text) => items.push(View::text(text.clone())),
                    WidgetViewItem::Element(child) => {
                        path.push(index);
                        let view = self.element(child, path, None);
                        path.pop();
                        if disc && child.tag == "li" {
                            items.push(View::row().spacing(4).child(View::text("•")).child(view).build());
                        } else {
                            items.push(view);
                        }
                    }
                    WidgetViewItem::Timer(_) => {}
                }
            }
            return layout_view("ul", RederivedLayout::Column, style, items);
        }
        // 浮层族：popover 复用触发器 + 锚定面板（开合在宿主侧同一张表）；tooltip
        // 的提示常显在触发器下方（包面没有悬停通道）。
        if element.tag == "popover" {
            let explicit = prop(element, "style").or_else(|| prop(element, "class")).map(|_| style.clone()).flatten();
            return self.overlay_styled(element, path, "popover", PopoverPlacement::BottomEnd, explicit);
        }
        if element.tag == "tooltip" {
            let mut view = View::col().spacing(4);
            for (index, child) in element.children.iter().enumerate() {
                let WidgetViewItem::Element(child) = child else { continue };
                path.push(index);
                let rendered = self.element(child, path, None);
                path.pop();
                if child.tag == "tooltip-content" {
                    view = view.child(View::col().with_style(style.clone().unwrap_or_default()).child(rendered).build());
                } else {
                    view = view.child(rendered);
                }
            }
            return view.build();
        }
        // 标签页：触发条 + 激活面板（`default` 命中的触发器，否则第一个）；
        // 包面没有页签状态表，静态展示。
        if element.tag == "tabs" {
            let triggers = element.children.iter().enumerate().filter_map(|(index, child)| {
                match child {
                    WidgetViewItem::Element(child) if child.tag == "tabs-trigger" => Some((index, child)),
                    _ => None,
                }
            }).collect::<Vec<_>>();
            let panels = element.children.iter().enumerate().filter_map(|(index, child)| {
                match child {
                    WidgetViewItem::Element(child) if child.tag == "tabs-content" => Some((index, child)),
                    _ => None,
                }
            }).collect::<Vec<_>>();
            let active = prop(element, "default")
                .and_then(|default| triggers.iter().position(|(_, trigger)| prop(trigger, "value") == Some(default)))
                .unwrap_or(0);
            let mut bar = View::row().spacing(4);
            for (index, trigger) in &triggers {
                path.push(*index);
                bar = bar.child(self.element(trigger, path, None));
                path.pop();
            }
            let mut view = View::col().spacing(8).child(bar.build());
            if let Some((index, panel)) = panels.get(active) {
                path.push(*index);
                view = view.child(self.element(panel, path, None));
                path.pop();
            }
            return View::container(view.build()).with_style(style.unwrap_or_default()).build();
        }
        // PLAN-132：按钮始终是按钮。没有点击目标时此前退化为通用列（variant
        // 预设永远显不出来）；现以空操作派发保留控件形态。
        if matches!(element.tag.as_str(), "button" | "tabs-trigger") && click.is_none() && link.is_none() {
            let text_label = label
                .or_else(|| prop(element, "text"))
                .map(str::to_owned)
                .or_else(|| first_text(&element.children).map(str::to_owned))
                .or_else(|| prop(element, "icon").map(str::to_owned))
                .filter(|text| !text.is_empty())
                .unwrap_or_else(|| prop(element, "aria-label").unwrap_or_default().to_owned());
            let _ = label;
            children.clear();
            // PLAN-132：`icon` 属性渲染为图标（此前回落成图标名字面量）。
            let mut icon_children = Vec::new();
            if label.is_none() {
                if let Some(icon) = prop(element, "icon") {
                    icon_children.push(View::Image {
                        src: super::widgets::resources::resolve_icon_src(icon),
                        style: Style::parse("w-4 h-4").ok(),
                    });
                }
            }
            let content = (!children.is_empty() || !icon_children.is_empty()).then(|| {
                icon_children.extend(children);
                Box::new(View::row().spacing(6).children(icon_children).build())
            });
            let text = if content.as_ref().is_some_and(|content| label.is_none()) {
                prop(element, "aria-label").unwrap_or_default().to_owned()
            } else {
                text_label
            };
            // PLAN-132：行内放置让按钮按内容取宽（列会把子项拉伸到整列，Vue 的
            // inline-flex 按钮不会撑满网格单元）。
            let button = View::row().child(View::Button {
                label: text,
                onclick: self.trigger_toggle.clone().unwrap_or(NodeDesktopMsg::BridgeTick),
                style,
                on_right_click: None,
                content,
                disabled: prop(element, "disabled") == Some("true"),
                keyboard: None,
            }).build();
            if prop(element, "disabled") == Some("true") {
                return button;
            }
            // 键盘激活与点击同一消息：触发器切换开合，其余按钮是无操作的心跳。
            let activation = self.trigger_toggle.clone().unwrap_or(NodeDesktopMsg::BridgeTick);
            return self.focusable(button, path, Some(activation));
        }
        if matches!(element.tag.as_str(), "button" | "alert-dialog-action" | "alert-dialog-cancel")
            || link.is_some()
        {
            if let Some(onclick) = click {
                let icon = prop(element, "icon");
                // PLAN-132：`text` 属性也是按钮标签（包面元素的标签此前只认
                // `label` 与子文本，`(text: "Open", variant: …)` 得到空按钮）。
                let label = label
                    .or_else(|| prop(element, "text"))
                    .or_else(|| first_text(&element.children))
                    .filter(|label| !label.is_empty())
                    .or(icon)
                    .or_else(|| prop(element, "aria-label"))
                    .unwrap_or_default();
                if let Some(icon) = icon {
                    children.insert(0, View::Image {
                        src: format!("lucide:{icon}"),
                        style: Style::parse("w-4 h-4").ok(),
                    });
                }
                let content = (!children.is_empty()).then(|| {
                    let builder = match rederive_layout(style.as_ref()) {
                        Some(RederivedLayout::Column) => View::col(),
                        _ => View::row(),
                    };
                    Box::new(builder.spacing(6).children(children).build())
                });
                let activation = onclick.clone();
                let button = View::Button {
                    label: label.to_owned(),
                    // PLAN-132：触发器里没有处理器的按钮切换开合（见上方的无目标
                    // 分支）；作者写了 onclick 的按钮照常派发（与组件面"带 authored
                    // onclick 的触发器按原样渲染"一致）。
                    onclick,
                    style,
                    on_right_click: context_menu,
                    content,
                    disabled: prop(element, "disabled") == Some("true"),
                    keyboard: None,
                };
                let button = pointer_events(button, None, double_click, None);
                // PLAN-132：按内容取宽（同上）。
                let button = View::row().child(button).build();
                return self.focusable(button, path, Some(activation));
            }
        }
        if element.tag == "drawer" {
            if let Some(onclick) = click {
                children.push(View::button_styled("Close drawer", onclick, "px-2 py-1"));
            }
            return self.focusable(View::col().children(children).build(), path, None);
        }
        if let Some(pointer) = self.frame.pointer(path) {
            let logical_extent = prop(element, "coords").and_then(parse_coords_extent)
                .filter(|(width, height)| width.is_finite() && height.is_finite());
            if pointer.motion.is_some() && logical_extent.is_none() && prop(element, "coords").is_some() {
                return View::text("ace.desktop.pointer: coords must have a finite WxH extent");
            }
            let (session, instance, revision) = (self.session, self.instance, self.frame.revision);
            return View::MouseArea {
                content: Box::new(View::col().children(children).build()),
                on_click: click,
                on_enter: pointer.enter.map(|target| self.action(target)),
                on_exit: pointer.leave.map(|target| self.action(target)),
                on_double_click: double_click,
                on_context_menu: context_menu,
                on_release: None,
                on_move: pointer.motion.map(|target| {
                    PointerMoveHandler::new(move |x, y| NodeDesktopMsg::PackagePointer {
                        session, instance, revision, target, x, y,
                    })
                }),
                logical_extent,
                style,
            };
        }
        let content = match element.tag.as_str() {
            _ if self.frame.image_surface(path).is_some() => self.image_surface(element, path, style),
            // PLAN-118：canvas 场景件 —— 包面画布臂。场景数据通道（列表态读面）
            // 随 PLAN-117 live_session 链落主后接通；当前渲染空场景，tap 命中
            // 通路（onhit → PackageText 带命中 id）已完整接线。
            "canvas" => {
                let logical_extent =
                    prop(element, "coords").and_then(parse_coords_extent);
                let clear = prop(element, "clear").map(str::to_owned);
                let on_hit = self.frame.hit(path).map(|target| {
                    let (session, instance, revision) =
                        (self.session, self.instance, self.frame.revision);
                    crate::ui::view::ElementHitHandler::new(move |hit_id| {
                        NodeDesktopMsg::PackageText {
                            session,
                            instance,
                            revision,
                            target,
                            text: hit_id,
                        }
                    })
                });
                let pen = self.frame.pen(path).unwrap_or((None, None, None));
                let pen_handler = |target: Option<usize>, phase: PenPhase| {
                    let (session, instance, revision) =
                        (self.session, self.instance, self.frame.revision);
                    target.map(move |target| {
                        PointerMoveHandler::new(move |x, y| NodeDesktopMsg::PackagePen {
                            session,
                            instance,
                            revision,
                            target,
                            x,
                            y,
                            phase,
                        })
                    })
                };
                return View::Canvas {
                    // PLAN-118（T-03）：场景数据来自 live 会话读回的五平行列表；
                    // 无场景（或非 live 道）时为空画布。
                    scene: self
                        .frame
                        .scene(path)
                        .cloned()
                        .unwrap_or_default(),
                    logical_extent,
                    clear,
                    on_pen_start: pen_handler(pen.0, PenPhase::Start),
                    on_pen_move: pen_handler(pen.1, PenPhase::Move),
                    on_pen_end: pen_handler(pen.2, PenPhase::End),
                    on_hit,
                    style,
                };
            }
            "icon" => View::Image {
                src: super::widgets::resources::resolve_icon_src(
                    prop(element, "name").unwrap_or_default(),
                ),
                style,
            },
            "image" => {
                let src = prop(element, "src").unwrap_or_default().to_owned();
                let fit = prop(element, "fit").unwrap_or("contain");
                let fit_class = match fit {
                    "cover" => "object-cover",
                    "fill" => "object-fill",
                    "none" => "object-none",
                    "scale-down" => "object-scale-down",
                    _ => "object-contain",
                };
                let mut merged = style.unwrap_or_default();
                if let Ok(extra) = Style::parse(fit_class) {
                    merged.classes.extend(extra.classes);
                }
                View::Image {
                    src,
                    style: Some(merged),
                }
            }
            "text" | "span" | "h1" | "h2" | "h3" | "th" | "td" | "table-head" | "table-cell"
            | "alert-dialog-title" | "alert-dialog-description" | "dialog-title" | "dialog-description"
                if children.is_empty() =>
            {
                View::Text {
                    content: label.unwrap_or_default().to_owned(),
                    style: style.map(text_style_without_margins),
                    selectable: selectable_prop(element, true),
                }
            }
            // PLAN-132（AC-08）：代码块是带圆角边框与 muted 底的容器，正文等宽。
            "codeblock" if children.is_empty() => {
                let code = prop(element, "code").unwrap_or_default().to_owned();
                let text_style = Style::parse("text-sm font-mono text-foreground").ok();
                let body = View::Text {
                    content: code,
                    style: text_style,
                    selectable: selectable_prop(element, true),
                };
                // 写了 `lang` 时带一行头部（语言标签 + Copy），与组件面、Vue 通道一致。
                let block = match prop(element, "lang") {
                    Some(lang) if !lang.is_empty() => {
                        let header = View::row()
                            .style("justify-between items-center border-b border-border pb-2")
                            .child(View::text_styled(lang.to_owned(), "text-xs text-muted-foreground"))
                            .child(View::button_styled("Copy", NodeDesktopMsg::BridgeTick, "text-xs text-muted-foreground rounded-sm px-1"))
                            .build();
                        View::col().spacing(8).child(header).child(body).build()
                    }
                    _ => body,
                };
                View::container(block).with_style(style.unwrap_or_default()).build()
            }
            // PLAN-132：表格单元格是带内边距与下分隔线的容器，表头取 muted 底。
            "th" | "td" | "table-head" | "table-cell" if children.is_empty() => {
                let text = label.unwrap_or_default().to_owned();
                let text_style = Style::parse("text-sm text-foreground").ok();
                View::container(View::Text {
                    content: text,
                    style: text_style,
                    selectable: selectable_prop(element, true),
                })
                    .with_style(style.unwrap_or_default())
                    .build()
            }
            // PLAN-132：badge/label 按内容取宽，不被所在列拉伸。
            "badge" | "label" if children.is_empty() => {
                let text = label.or_else(|| prop(element, "text")).unwrap_or_default().to_owned();
                let text_view = View::text(text).with_selectable(selectable_prop(element, true));
                View::row().child(View::container(text_view).with_style(style.unwrap_or_default()).build()).build()
            }
            // PLAN-132：滑块（包面此前无分支，退回空列）。
            "slider" => {
                let min = number(element, "min").unwrap_or(0.0);
                let max = number(element, "max").unwrap_or(100.0).max(min);
                let step = number(element, "step").unwrap_or(1.0).max(f64::EPSILON);
                let value = number(element, "value").unwrap_or(min).clamp(min, max);
                let (min, max, step, value) = (min as f32, max as f32, step as f32, value as f32);
                let slider = View::slider(min..=max, value.clamp(min, max))
                    .step(step)
                    .with_style(style.unwrap_or_default())
                    .on_change(|_| NodeDesktopMsg::BridgeTick)
                    .build();
                View::row().child(slider).build()
            }
            "sidebar_content" => {
                let content = View::col().children(children).build();
                let mut viewport = View::scrollable(content);
                if let Some(style) = style {
                    viewport = viewport.with_style(style);
                }
                viewport.build()
            }
            tag => {
                if let Some(label) = label {
                    children.insert(0, View::text(label.to_owned()));
                }
                if prop(element, "selectable") == Some("false") {
                    children = children
                        .into_iter()
                        .map(|child| child.with_selectable(false))
                        .collect();
                }
                let layout = rederive_layout(style.as_ref()).unwrap_or(match tag {
                    "row" | "tr" | "table-row" | "mouse-area" | "alert-dialog-footer" | "dialog-footer" => RederivedLayout::Row,
                    "grid" => RederivedLayout::Grid {
                        cols: prop(element, "cols").or_else(|| prop(element, "columns"))
                            .and_then(|cols| cols.parse::<u16>().ok()).map_or(1, |cols| usize::from(cols.max(1))),
                        gap: prop(element, "gap").and_then(|gap| gap.parse().ok()).unwrap_or(0),
                    },
                    _ => RederivedLayout::Column,
                });
                layout_view(tag, layout, style, children)
            }
        };
        let content = pointer_events(content, click.clone(), double_click, context_menu);
        self.focusable(content, path, click)
    }

    fn image_surface(&self, element: &WidgetElement, path: &[usize], style: Option<Style>) -> View<NodeDesktopMsg> {
        let bindings = self.frame.image_surface(path).expect("published image surface");
        let source = prop(element, "src").unwrap_or_default();
        let private = crate::native_proxy::native_files::is_media(source);
        let callbacks = || SurfaceCallbacks {
            revision: self.frame.revision,
            loaded: bindings.loaded.and_then(|target| self.frame.queued_action(target)),
            error: bindings.error.and_then(|target| self.frame.queued_action(target)),
        };
        let src = if private {
            if let Some(images) = self.images {
                images.project_private(self.instance, path, source, callbacks());
            }
            source.to_owned()
        } else if source.starts_with("/api/__auto/media/") {
            source.to_owned()
        } else if let Some(images) = self.images {
            if let Some(url) = images.http_url(source) {
                images.project_http(
                    self.instance,
                    path,
                    url,
                    prop(element, "cache_identity").unwrap_or_default(),
                    callbacks(),
                )
            } else {
                images.public_source(source).unwrap_or_default()
            }
        } else {
            String::new()
        };
        let number = |key, default| {
            prop(element, key).and_then(|value| value.parse::<f32>().ok())
                .filter(|value| value.is_finite()).unwrap_or(default)
        };
        let text = |key, default| {
            prop(element, key).filter(|value| !value.is_empty()).unwrap_or(default).to_owned()
        };
        let zoom = number("zoom", 1.0);
        let (session, instance, revision) = (self.session, self.instance, self.frame.revision);
        let input = |target: usize| {
            let has_payload = self.frame.actions()[target].source.image_surface_payload.is_some();
            ImageSurfaceCallback::from_closure(Arc::new(move |carry| {
                if has_payload {
                    NodeDesktopMsg::PackageImageSurface { session, instance, revision, target, carry }
                } else {
                    NodeDesktopMsg::PackageClick { session, instance, revision, target }
                }
            }))
        };
        View::ImageSurface {
            src,
            alt: text("alt", ""),
            width: number("width", 0.0) as u32,
            height: number("height", 0.0) as u32,
            quality: number("quality", 90.0).clamp(0.0, 100.0) as u8,
            fit: text("fit", "contain"),
            zoom: if zoom > 0.0 { zoom } else { 1.0 },
            offset_x: number("offset_x", 0.0),
            offset_y: number("offset_y", 0.0),
            rotation: (number("rotation", 0.0) as i32).rem_euclid(360),
            filter: text("filter", "high"),
            on_error: (!private).then(|| bindings.error.map(|target| self.action(target))).flatten(),
            on_loaded: (!private).then(|| bindings.loaded.map(|target| self.action(target))).flatten(),
            on_wheel: bindings.wheel.map(input),
            on_pan: bindings.pan.map(input),
            on_double_click: bindings.double_click.map(input),
            style,
        }
    }

    /// PLAN-132：`sheet` 的触发器 + 贴边浮层。触发器是第一个 `sheet-trigger`
    /// 子元素（其内容照常渲染，外层包一个点击区切换开合），内容是第一个
    /// `sheet-content` 子元素。
    fn sheet(&mut self, element: &WidgetElement, path: &mut Vec<usize>) -> View<NodeDesktopMsg> {
        let placement = match prop(element, "side").or_else(|| prop(element, "direction")).or_else(|| prop(element, "placement")) {
            Some("left") => PopoverPlacement::EdgeLeft,
            Some("top") => PopoverPlacement::EdgeTop,
            Some("bottom") => PopoverPlacement::EdgeBottom,
            _ => PopoverPlacement::EdgeRight,
        };
        self.overlay(element, path, "sheet", placement)
    }

    /// 触发器 + 浮层。触发器是第一个 `<tag>-trigger` 子元素：其中有按钮时照常
    /// 渲染（按钮的点击即切换开合）；只有文字时渲染为一颗描边按钮。内容是第一个
    /// `<tag>-content` 子元素；`<tag>-close` 元素渲染为切换开合的主按钮。
    fn overlay(
        &mut self,
        element: &WidgetElement,
        path: &mut Vec<usize>,
        tag: &str,
        placement: PopoverPlacement,
    ) -> View<NodeDesktopMsg> {
        self.overlay_styled(element, path, tag, placement, None)
    }

    /// PLAN-136（R-03）：作者写了 `style`/`class` 的 popover，面板外观整体取作者的
    /// （C-03）；没写才取共用默认行。
    fn overlay_styled(
        &mut self,
        element: &WidgetElement,
        path: &mut Vec<usize>,
        tag: &str,
        placement: PopoverPlacement,
        explicit: Option<Style>,
    ) -> View<NodeDesktopMsg> {
        let trigger_tag = format!("{tag}-trigger");
        let content_tag = format!("{tag}-content");
        let close_tag = format!("{tag}-close");
        let mut trigger: Option<(usize, &WidgetElement)> = None;
        let mut content: Option<(usize, &WidgetElement)> = None;
        for (slot, child) in element.children.iter().enumerate() {
            if let WidgetViewItem::Element(child) = child {
                match child.tag.as_str() {
                    t if t == trigger_tag && trigger.is_none() => trigger = Some((slot, child)),
                    t if t == content_tag && content.is_none() => content = Some((slot, child)),
                    _ => {}
                }
            }
        }
        let key = path.to_vec();
        let toggle = NodeDesktopMsg::SheetToggle {
            session: self.session,
            instance: self.instance,
            key: key.clone(),
        };
        let trigger_view = match trigger {
            Some((slot, child)) => {
                path.push(slot);
                self.trigger_toggle = Some(toggle.clone());
                let has_button = child.children.iter().any(|item| {
                    matches!(item, WidgetViewItem::Element(element) if element.tag == "button")
                });
                // PLAN-136（AC-04）：记下触发器的焦点 id——关闭后焦点回到它。
                // 有按钮时取第一个按钮的 id（按钮的焦点目标按它自己的路径生成）。
                let button_slot = child.children.iter().enumerate().position(|(_, item)| {
                    matches!(item, WidgetViewItem::Element(element) if element.tag == "button")
                });
                let focus_path = button_slot.map(|index| path.iter().copied().chain([index]).collect::<Vec<_>>());
                let view = if has_button {
                    View::col().children(self.items(&child.children, path, None)).build()
                } else {
                    let label = child
                        .label
                        .as_deref()
                        .or_else(|| prop(child, "text"))
                        .or_else(|| first_text(&child.children))
                        .map(str::to_owned)
                        .unwrap_or_else(|| tag.to_owned());
                    self.focusable(self.bare_button(&label), path, Some(toggle.clone()))
                };
                let focus = self
                    .focus_target_id(focus_path.as_deref().unwrap_or(path), Some(&toggle))
                    .map(|id| focus_id(self.session, self.instance, &id));
                remember_trigger_focus(self.session, self.instance, &key, focus);
                self.trigger_toggle = None;
                path.pop();
                view
            }
            None => {
                remember_trigger_focus(self.session, self.instance, &key, None);
                View::empty()
            }
        };
        let Some((slot, child)) = content else {
            return trigger_view;
        };
        path.push(slot);
        let mut close_button = None;
        let mut items = Vec::new();
        for (slot, item) in child.children.iter().enumerate() {
            match item {
                // 关闭钮：切换开合的主按钮，不占内容路径。
                WidgetViewItem::Element(element) if element.tag == close_tag => {
                    let label = element
                        .label
                        .as_deref()
                        .or_else(|| prop(element, "text"))
                        .or_else(|| first_text(&element.children))
                        .map(str::to_owned)
                        .unwrap_or_default();
                    close_button = Some(View::button_styled(
                        &label,
                        toggle.clone(),
                        "rounded-md bg-primary text-primary-foreground px-4 py-2 text-sm",
                    ));
                }
                // 内容子项各用自己的真实下标：点击、链接、控件和焦点 id 都按
                // 路径查找，下标错了会全部落到第 0 项上。
                WidgetViewItem::Element(element) => {
                    path.push(slot);
                    items.push(self.element(element, path, None));
                    path.pop();
                }
                WidgetViewItem::Text(text) => items.push(View::text(text.clone())),
                WidgetViewItem::Timer(_) => {}
            }
        }
        path.pop();
        let vertical = matches!(placement, PopoverPlacement::EdgeLeft | PopoverPlacement::EdgeRight);
        // 右上角关闭钮（旧版参考：面板贴边上/右/下三边，关闭钮在右上角）。
        let close = View::row()
            .child(View::button_styled("✕", toggle.clone(), "ml-auto h-7 w-7 px-0 py-0 rounded-md border border-border text-sm"))
            .build();
        let mut panel = if tag == "popover" { Vec::new() } else { vec![close] };
        panel.extend(items);
        panel.extend(close_button);
        let panel = match placement {
            PopoverPlacement::EdgeLeft | PopoverPlacement::EdgeRight => View::col().spacing(16)
                .style("w-96 h-full bg-background border p-6 gap-4")
                .children(panel)
                .build(),
            PopoverPlacement::EdgeTop | PopoverPlacement::EdgeBottom => View::col().spacing(16)
                .style("w-full h-64 bg-background border p-6 gap-4")
                .children(panel)
                .build(),
            // shadcn DialogContent：居中卡片，最宽 28rem。popover 的面板外观取
            // 共用默认行（PLAN-136），宽度沿用同一上限。
            _ => {
                if let Some(explicit) = explicit {
                    let mut col = View::col().with_style(explicit).children(panel);
                    if tag != "popover" {
                        col = col.spacing(16);
                    }
                    col.build()
                } else {
                    let chrome = auto_ui_compiler::style::base_defaults::tag_default(tag)
                        .map(|classes| format!("w-full max-w-md {classes}"))
                        .unwrap_or_else(|| "w-full max-w-md rounded-lg border bg-background p-6 shadow-lg".to_owned());
                    View::col().spacing(16).style(&chrome).children(panel).build()
                }
            }
        };
        let open = sheet_is_open(self.session, self.instance, &key)
            || prop(element, "open") == Some("true");
        // 浮层以触发器为锚并原位渲染（锚留在文档流，面板/遮罩画在其上）。锚部件
        // 占满整行，所以把触发器放进一行居中容器——预览区里触发器落在中央。
        let trigger_view = View::row().style("justify-center").child(trigger_view).build();
        View::Popover {
            anchor: PopoverAnchor::Widget(Box::new(trigger_view)),
            content: Box::new(panel),
            placement,
            open,
            on_dismiss: Some(toggle),
        }
    }

    /// 只有文字的触发器：一颗描边按钮（shadcn 示例里触发钮的常见形态）。
    fn bare_button(&self, label: &str) -> View<NodeDesktopMsg> {
        let toggle = self.trigger_toggle.clone().unwrap_or(NodeDesktopMsg::BridgeTick);
        View::button_styled(
            label,
            toggle,
            "rounded-md border border-border px-4 py-2 bg-background text-sm text-foreground",
        )
    }

    #[cfg(feature = "autodown")]
    fn autodown(
        &self,
        element: &WidgetElement,
        path: &[usize],
        style: Option<Style>,
    ) -> View<NodeDesktopMsg> {
        use crate::ui::autodown_render::{
            render_book_document, render_document, render_document_with_links,
        };
        use autodown_core::book_reading::BookSelection;

        let content = prop(element, "content").unwrap_or_default();
        let is_final = prop(element, "streaming")
            .map_or_else(|| prop(element, "final") != Some("false"), |streaming| streaming != "true");
        let mut view = if prop(element, "reading_mode") == Some("true") {
            let (session, instance, revision) = (self.session, self.instance, self.frame.revision);
            let on_selection = self.frame.control(path).and_then(|control| control.input)
                .filter(|_| prop(element, "disabled") != Some("true"))
                .map(|target| {
                    Arc::new(move |selection: BookSelection| NodeDesktopMsg::PackageText {
                        session, instance, revision, target,
                        text: serde_json::json!({
                            "chapterId": selection.chapterId,
                            "cardId": selection.cardId,
                            "paragraphId": selection.paragraphId,
                            "targetId": selection.targetId,
                            "text": selection.text,
                            "before": selection.before,
                            "after": selection.after,
                        }).to_string(),
                    }) as Arc<dyn Fn(BookSelection) -> NodeDesktopMsg + Send + Sync>
                });
            render_book_document(
                content,
                prop(element, "reading_chapter_id").unwrap_or_default(),
                prop(element, "reading_card_id").unwrap_or_default(),
                prop(element, "reading_target_id").unwrap_or_default(),
                format!("ace-book-{session}-{instance}-{path:?}").into(),
                is_final,
                on_selection,
            )
        } else if self.frame.control(path).is_some_and(|c| c.link.is_some() || c.doc_link.is_some()) {
            // PLAN-046 (auto-jade): links route to the host — `[[..]]` of an
            // AutoDown document to `on "open-wiki-link"` (target, anchor), a
            // relative standard link to `on "open-doc-link"` (href) when
            // `doc_links` is on. A kind without a handler stays plain text.
            let (session, instance, revision) = (self.session, self.instance, self.frame.revision);
            let control = self.frame.control(path).expect("checked above");
            let wiki = control.link;
            let doc = control.doc_link.filter(|_| prop(element, "doc_links") == Some("true"));
            let is_wiki_format = prop(element, "format").is_none_or(|f| f.eq_ignore_ascii_case("ad"));
            let on_link = crate::ui::view::RichLinkCallback::new(move |link| match link.kind {
                crate::ui::view::RichLinkKind::Wiki => match wiki {
                    Some(target) => NodeDesktopMsg::PackageEditorLink {
                        session,
                        instance,
                        revision,
                        target,
                        target_name: link.target,
                        anchor: link.anchor,
                    },
                    None => NodeDesktopMsg::BridgeTick,
                },
                crate::ui::view::RichLinkKind::Doc => match doc {
                    Some(target) => NodeDesktopMsg::PackageDocLink {
                        session,
                        instance,
                        revision,
                        target,
                        href: link.target,
                    },
                    None => NodeDesktopMsg::BridgeTick,
                },
            });
            render_document_with_links(
                content,
                is_final,
                crate::ui::autodown_render::LinkKinds {
                    wiki: wiki.is_some() && is_wiki_format,
                    doc: doc.is_some(),
                },
                Some(on_link),
            )
        } else {
            render_document(content, is_final)
        };
        if let Some(style) = style {
            match &mut view {
                View::Column { style: slot, .. } | View::Scrollable { style: slot, .. } => *slot = Some(style),
                _ => {}
            }
        }
        view
    }

    fn terminal(&self, element: &WidgetElement, path: &[usize], style: Option<Style>) -> View<NodeDesktopMsg> {
        use crate::ui::terminal::{terminal_core, MAX_RESIZE_COLS, MAX_RESIZE_ROWS, MIN_RESIZE_COLS};
        let Some(key) = prop(element, "key").filter(|key| !key.is_empty()) else {
            return View::text("terminal: missing pane key");
        };
        let number = |name, fallback| prop(element, name).and_then(|s| s.parse::<u16>().ok()).unwrap_or(fallback);
        let cols = number("cols", 80).clamp(MIN_RESIZE_COLS, MAX_RESIZE_COLS);
        let rows = number("rows", 24).clamp(1, MAX_RESIZE_ROWS);
        // The provider carries the VT grid as styled cells. Preserve the text
        // between harvest and projection instead of stringifying the list.
        let lines = terminal_core(key).map(|core| {
            (0..usize::from(rows)).map(|row| core.line(row).unwrap_or_default()).collect()
        }).unwrap_or_default();
        let control = self.frame.control(path);
        let on_input = control.and_then(|c| c.input)
            .and_then(|target| self.frame.queued_action(target))
            .map(|binding| NodeDesktopMsg::PackageTerminalInput {
            session: self.session, instance: self.instance, binding, key: key.to_owned(),
        });
        let shortcuts = control.into_iter().flat_map(|c| &c.keys)
            .map(|(binding, target)| (binding.clone(), self.action(*target))).collect();
        View::Terminal {
            key: key.to_owned(), cols, rows, lines, scroll_offset: 0, preedit: None,
            on_select: None, on_menu: control.and_then(|c| c.terminal_menu).map(|target| self.action(target)),
            on_input, cursor_row: number("cursor_row", 0), cursor_col: number("cursor_col", 0),
            history: 0, scheme: prop(element, "scheme").and_then(|s| s.parse().ok()).unwrap_or(-1),
            shortcuts, style,
        }
    }

    fn input(&self, element: &WidgetElement, path: &[usize]) -> View<NodeDesktopMsg> {
        let mut input = View::input(prop(element, "placeholder").unwrap_or_default())
            .value(prop(element, "value").unwrap_or_default())
            .disabled(prop(element, "disabled") == Some("true"));
        if let Some(style) = style(element) {
            input = input.with_style(style);
        }
        if prop(element, "type") == Some("password") {
            input = input.password();
        }
        if let Some(control) = self.frame.control(path) {
            if let Some(target) = control.input {
                let (session, instance, revision) = (self.session, self.instance, self.frame.revision);
                input = input.on_text(move |text| NodeDesktopMsg::PackageText {
                    session, instance, revision, target, text,
                });
            }
            if let Some(target) = control.submit {
                input = input.on_submit(self.action(target));
            }
            input = input.navigation(control.keys.iter()
                .filter(|(key, _)| matches!(key.as_str(), "up" | "down"))
                .map(|(key, target)| (key.clone(), self.action(*target)))
                .collect());
        }
        self.focusable(input.build(), path, None)
    }

    /// PLAN-120（T-15）：受检帧里的代码编辑器（见 `element()` 的分支）。
    #[cfg(feature = "autodown")]
    fn autodown_editor(
        &self,
        element: &WidgetElement,
        path: &[usize],
        style: Option<Style>,
    ) -> View<NodeDesktopMsg> {
        let (session, instance, revision) = (self.session, self.instance, self.frame.revision);
        let key = element
            .identity_key()
            .filter(|key| !key.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("ace-autodown-{session}-{instance}-{path:?}"));
        let value = prop(element, "content")
            .or_else(|| prop(element, "value"))
            .unwrap_or_default()
            .to_owned();
        let is_final = prop(element, "final") != Some("false")
            && prop(element, "streaming") != Some("true");
        let control = self.frame.control(path);
        let on_change = control
            .and_then(|control| control.input)
            .map(|target| {
                let key = key.clone();
                NodeDesktopMsg::PackageEditorText {
                    session,
                    instance,
                    revision,
                    target,
                    text_key: key,
                }
            });
        let on_link = control.and_then(|control| control.link).map(|target| {
            crate::ui::view::LinkCallback::new(move |metrics: crate::ui::view::WikiLinkMetrics| {
                NodeDesktopMsg::PackageEditorLink {
                    session,
                    instance,
                    revision,
                    target,
                    target_name: metrics.target,
                    anchor: metrics.anchor,
                }
            })
        });
        let view = View::AutodownEditor {
            key,
            value,
            is_final,
            on_change,
            on_focus: None,
            on_link,
            placeholder: prop(element, "placeholder").map(str::to_owned),
            style,
        };
        self.focusable(view, path, None)
    }

    fn code_editor(
        &self,
        element: &WidgetElement,
        path: &[usize],
        style: Option<Style>,
    ) -> View<NodeDesktopMsg> {
        let (session, instance, revision) = (self.session, self.instance, self.frame.revision);
        let key = element
            .identity_key()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("ace-editor-{session}-{instance}-{path:?}"));
        let value = prop(element, "content")
            .or_else(|| prop(element, "value"))
            .unwrap_or_default()
            .to_owned();
        let lang = prop(element, "lang").unwrap_or("none").to_owned();
        // PLAN-043 (jade): `readonly` follows the element on every frame —
        // an undecodable file or a read-only document must refuse input while
        // navigation, selection and copy stay available.
        let readonly = matches!(
            prop(element, "readonly").or_else(|| prop(element, "read_only")),
            Some("true") | Some("True") | Some("1")
        );
        // PLAN-120（T-15）：把元素正文在首建时写进注册表——视图 `value` 只在
        // 渲染回写时同步，而 041 的保存（`code_editor_text`）可能早于那次回写。
        // 建/种子都幂等：`code_editor` 对已存在键只跑 apply_config，
        // `code_editor_set_text` 按 `last_external` 去重、不覆盖用户编辑。
        let sk = crate::ui::code_editor::storage_key(&key);
        let config = crate::ui::code_editor::CodeEditorConfig {
            lang: lang.clone(),
            readonly,
            ..crate::ui::code_editor::CodeEditorConfig::default()
        };
        if !value.is_empty() {
            crate::ui::code_editor::ensure_font_system_call();
            crate::ui::code_editor::code_editor(&sk, &config);
            crate::ui::code_editor::code_editor_set_text(&sk, &value);
        } else {
            crate::ui::code_editor::code_editor_with(&sk, |core| {
                crate::ui::code_editor::ensure_font_system_call();
                crate::ui::code_editor::with_font_system(|fs| core.apply_config(&config, fs));
            });
        }
        let mut editor = View::code_editor(key.clone())
            .value(value)
            .lang(lang)
            .readonly(readonly);
        if let Some(style) = style {
            editor = editor.with_style(style);
        }
        let control = self.frame.control(path);
        if let Some(target) = control.and_then(|control| control.input) {
            // PLAN-043 (jade): the handler receives the whole text with its
            // real line endings (read from the editor registry when queued),
            // so a source buffer never goes through a normalized copy.
            editor = editor.on_change(NodeDesktopMsg::PackageSourceText {
                session,
                instance,
                revision,
                target,
                text_key: key.clone(),
            });
        }
        if let Some(target) = control.and_then(|control| control.cursor) {
            editor = editor.on_cursor(NodeDesktopMsg::PackageClick {
                session,
                instance,
                revision,
                target,
            });
        }
        self.focusable(editor.build(), path, None)
    }

    fn textarea(&self, element: &WidgetElement, path: &[usize], style: Option<Style>) -> View<NodeDesktopMsg> {
        let (session, instance, revision) = (self.session, self.instance, self.frame.revision);
        let mut textarea = View::textarea(prop(element, "placeholder").unwrap_or_default())
            .controlled(format!("ace-textarea-{session}-{instance}-{path:?}"))
            .value(prop(element, "value").unwrap_or_default())
            .disabled(prop(element, "disabled") == Some("true"));
        if let Some(style) = style {
            textarea = textarea.with_style(style);
        }
        if let Some(target) = self.frame.control(path).and_then(|control| control.input) {
            textarea = textarea.on_text(move |text| NodeDesktopMsg::PackageText {
                session, instance, revision, target, text,
            });
        }
        self.focusable(textarea.build(), path, None)
    }

    /// A controlled `<video>`: the downlink is its evaluated properties, and
    /// each uplink goes to the checked event the element bound.
    fn video(&self, element: &WidgetElement, path: &[usize], style: Option<Style>) -> View<NodeDesktopMsg> {
        let flag = |key: &str| prop(element, key) == Some("true");
        View::Video {
            // PLAN-115 (G7): the same resource map as the component-face renderer
            // (`AUTO_MEDIA_ORIGIN_MAP`).
            src: super::widgets::map_media_origin(prop(element, "src").unwrap_or_default().to_owned()),
            paused: prop(element, "paused").map_or(true, |value| value == "true"),
            position: number(element, "position"),
            seek_revision: number(element, "seekRevision")
                .filter(|value| value.is_finite() && value.fract() == 0.0)
                .map(|value| value as i64),
            tracking: None,
            volume: number(element, "volume").unwrap_or(100.0).round().clamp(0.0, 100.0) as i32,
            muted: flag("muted"),
            rate: number(element, "rate").filter(|rate| *rate > 0.0).unwrap_or(1.0),
            label: ["title", "label", "alt"].into_iter()
                .find_map(|key| prop(element, key))
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    prop(element, "src").unwrap_or_default()
                        .rsplit(['/', '\\']).next().unwrap_or_default().to_owned()
                }),
            on_time_update: self.report(path, MediaKey::TimeUpdate),
            on_loaded_metadata: self.report(path, MediaKey::LoadedMetadata),
            on_play_state: self.report(path, MediaKey::PlayState),
            on_ended: self.frame.media(path, MediaKey::Ended).map(|(target, generation)| NodeDesktopMsg::PackageMedia {
                session: self.session,
                instance: self.instance,
                revision: self.frame.revision,
                target,
                path: path.to_vec(),
                key: MediaKey::Ended,
                generation,
                payload: None,
            }),
            on_media_error: self.report(path, MediaKey::MediaError),
            media_key: prop(element, "key").filter(|key| !key.is_empty()).map(str::to_owned),
            style,
            // PLAN-115：`controls` → 原生控件条（浏览器 `<video controls>` 的对应物）。
            controls: flag("controls"),
        }
    }

    /// A seekable `<progress>`: the bar, and the fraction a pointer seeks to.
    fn progress(
        &self,
        element: &WidgetElement,
        path: &[usize],
        target: usize,
        generation: u64,
        style: Option<Style>,
    ) -> View<NodeDesktopMsg> {
        let max = number(element, "max").unwrap_or(100.0).max(f64::EPSILON) as f32;
        let value = (number(element, "value").unwrap_or(0.0) as f32).clamp(0.0, max);
        let (session, instance, revision) = (self.session, self.instance, self.frame.revision);
        let path = path.to_vec();
        View::ProgressBar {
            progress: value / max,
            style,
            on_seek: Some(PointerMoveHandler::new(move |fraction, _| {
                NodeDesktopMsg::PackageMedia {
                    session,
                    instance,
                    revision,
                    target,
                    path: path.clone(),
                    key: MediaKey::Seek,
                    generation,
                    payload: Some(AceStateValue::F32(fraction)),
                }
            })),
        }
    }

    /// The handler for one media uplink the element bound.
    fn report(&self, path: &[usize], key: MediaKey) -> Option<MediaEventHandler<NodeDesktopMsg>> {
        let (target, generation) = self.frame.media(path, key)?;
        let (session, instance, revision) = (self.session, self.instance, self.frame.revision);
        let path = path.to_vec();
        Some(MediaEventHandler::new(move |payload| {
            let payload = match payload {
                MediaEventPayload::Time(seconds) | MediaEventPayload::Duration(seconds) => {
                    AceStateValue::F32(seconds as f32)
                }
                MediaEventPayload::Playing(playing) => AceStateValue::Bool(playing),
                MediaEventPayload::Error(error) | MediaEventPayload::Observation(error) => AceStateValue::Str(error),
            };
            NodeDesktopMsg::PackageMedia {
                session,
                instance,
                revision,
                target,
                path: path.clone(),
                key,
                generation,
                payload: Some(payload),
            }
        }))
    }

    fn action(&self, target: usize) -> NodeDesktopMsg {
        NodeDesktopMsg::PackageClick {
            session: self.session,
            instance: self.instance,
            revision: self.frame.revision,
            target,
        }
    }

    fn focusable(&self, child: View<NodeDesktopMsg>, path: &[usize], activation: Option<NodeDesktopMsg>) -> View<NodeDesktopMsg> {
        let Some(id) = self.focus_target_id(path, activation.as_ref()) else { return child };
        let control = self.frame.control(path);
        let input = matches!(&child, View::Input { .. });
        View::FocusTarget {
            id: focus_id(self.session, self.instance, &id),
            activation,
            keys: control.into_iter().flat_map(|control| &control.keys)
                .filter(|(key, _)| !input || !matches!(key.as_str(), "up" | "down"))
                .map(|(key, target)| (key.clone(), self.action(*target)))
                .collect(),
            on_focus: control.filter(|control| control.on_focus).map(|_| self.notice(&id, true)),
            on_blur: control.filter(|control| control.on_blur).map(|_| self.notice(&id, false)),
            child: Box::new(child),
        }
    }

    /// 一个可聚焦元素的焦点目标 id（宿主命名空间里的原始 id，`focusable()` 与
    /// 回焦表各自加一次 `focus_id` 前缀——不能叠加）。
    fn focus_target_id(&self, path: &[usize], activation: Option<&NodeDesktopMsg>) -> Option<String> {
        let control = self.frame.control(path);
        let id = if self.routed && activation.is_some() {
            self.frame.route_focus(path)
        } else {
            control.and_then(|control| control.focus.clone())
        };
        // PLAN-132（AC-05）：不在动作表里的按钮（没有处理器的按钮、Sheet 的
        // 触发器）也要能用 Tab 聚合——按元素路径生成稳定 id。
        id.or_else(|| activation.map(|_| Self::path_focus_id(path)))
    }

    /// 不在动作表里的按钮的焦点 id：按元素路径生成，视图重建后保持稳定。
    fn path_focus_id(path: &[usize]) -> String {
        format!("ace-path-focus:{}", path.iter().map(usize::to_string).collect::<Vec<_>>().join("-"))
    }

    fn notice(&self, id: &str, gained: bool) -> NodeDesktopMsg {
        NodeDesktopMsg::PackageFocus {
            session: self.session,
            instance: self.instance,
            revision: self.frame.revision,
            control: id.to_owned(),
            gained,
        }
    }
}

fn layout_view(
    tag: &str,
    layout: RederivedLayout,
    style: Option<Style>,
    children: Vec<View<NodeDesktopMsg>>,
) -> View<NodeDesktopMsg> {
    let explicit_scroll = matches!(tag, "scroll" | "sidebar_content");
    let style = style.map(|mut style| {
        if explicit_scroll
            && !style
                .classes
                .iter()
                .any(|class| matches!(class, StyleClass::OverflowAuto | StyleClass::OverflowYAuto))
        {
            style.classes.push(StyleClass::OverflowYAuto);
        }
        style
    });
    let unstyled_scroll = explicit_scroll && style.is_none();
    let content = match layout {
        RederivedLayout::Grid { cols, gap } => View::Grid {
            cols,
            gap,
            cells: children,
            style,
        },
        RederivedLayout::Row | RederivedLayout::Column => {
            let builder = match layout {
                RederivedLayout::Row => View::row(),
                _ => View::col(),
            };
            let builder = if let Some(style) = style {
                builder.with_style(style)
            } else {
                builder
            };
            builder.children(children).build()
        }
    };
    if unstyled_scroll {
        View::scrollable(content).build()
    } else {
        content.with_overflow_scroll()
    }
}

fn pointer_events(
    content: View<NodeDesktopMsg>,
    on_click: Option<NodeDesktopMsg>,
    on_double_click: Option<NodeDesktopMsg>,
    on_context_menu: Option<NodeDesktopMsg>,
) -> View<NodeDesktopMsg> {
    if on_click.is_none() && on_double_click.is_none() && on_context_menu.is_none() {
        return content;
    }
    View::MouseArea {
        content: Box::new(content),
        on_click,
        on_enter: None,
        on_exit: None,
        on_double_click,
        on_context_menu,
        on_release: None,
        on_move: None,
        logical_extent: None,
        style: None,
    }
}

/// PLAN-132：文本元素不支持边距类；带 `mt-*`/`mb-*` 的文本在 Iced 渲染时
/// 会丢掉字号（h2 的 `mt-8` 让 30px 标题缩成正文大小）。标题/段落的垂直
/// 间距由所在列的默认间距承担。
fn text_style_without_margins(mut style: Style) -> Style {
    style.classes.retain(|class| !format!("{class:?}").starts_with("Margin"));
    style
}

/// PLAN-136：`select` 的选项——直接的文本子项，或 shadcn 形态的 `select-item`
/// （递归，保持原源顺序）。
fn select_options(element: &WidgetElement) -> Vec<String> {
    let mut options = Vec::new();
    fn walk(items: &[WidgetViewItem], options: &mut Vec<String>) {
        for item in items {
            match item {
                WidgetViewItem::Text(text) => {
                    if !text.trim().is_empty() {
                        options.push(text.clone());
                    }
                }
                WidgetViewItem::Element(element) => {
                    if matches!(element.tag.as_str(), "select-item" | "selectitem") {
                        if let Some(text) = element.label.as_deref().or_else(|| prop(element, "text")) {
                            options.push(text.to_owned());
                        }
                        continue;
                    }
                    walk(&element.children, options);
                }
                WidgetViewItem::Timer(_) => {}
            }
        }
    }
    walk(&element.children, &mut options);
    options
}


fn first_text(items: &[WidgetViewItem]) -> Option<&str> {
    items.iter().find_map(|item| match item {
        WidgetViewItem::Text(text) => Some(text.as_str()),
        WidgetViewItem::Element(element) => element.label.as_deref()
            .or_else(|| prop(element, "text"))
            .or_else(|| first_text(&element.children)),
        WidgetViewItem::Timer(_) => None,
    })
}

fn prop<'a>(element: &'a WidgetElement, key: &str) -> Option<&'a str> {
    element
        .properties
        .iter()
        .rev()
        .find_map(|(name, value)| (name == key).then_some(value.as_str()))
}

fn selectable_prop(element: &WidgetElement, default: bool) -> bool {
    match prop(element, "selectable") {
        Some("false") => false,
        Some("true") => true,
        _ => default,
    }
}

fn menu_label(element: &WidgetElement) -> &str {
    element.label.as_deref()
        .or_else(|| prop(element, "title"))
        .or_else(|| prop(element, "text"))
        .or_else(|| first_text(&element.children))
        .unwrap_or_default()
}

fn menu_button(
    title: &str,
    icon: Option<&str>,
    checked: bool,
    shortcut: Option<&str>,
    action: Option<NodeDesktopMsg>,
    authored: Option<Style>,
) -> View<NodeDesktopMsg> {
    let leading = if checked {
        View::text_styled("✓", "w-4 text-sm")
    } else if let Some(icon) = icon {
        View::Image {
            src: format!("lucide:{icon}"),
            style: Style::parse("w-4 h-4").ok(),
        }
    } else {
        View::container(View::empty()).style("w-4").build()
    };
    let mut row = View::row().style("w-full items-center").spacing(8)
        .child(leading)
        .child(View::text_styled(title, "text-sm"));
    if let Some(shortcut) = shortcut {
        row = row.child(View::row().style("flex-1").build())
            .child(View::text_styled(shortcut, "text-xs text-muted-foreground"));
    }
    let disabled = action.is_none();
    let mut style = Style::parse(if disabled {
        "h-7 w-full px-2 py-0 text-muted-foreground"
    } else {
        "h-7 w-full px-2 py-0 rounded-sm text-popover-foreground hover:bg-accent"
    }).unwrap_or_default();
    if let Some(authored) = authored {
        style.classes.extend(authored.classes);
    }
    View::Button {
        label: if checked { format!("✓ {title}") } else { title.to_owned() },
        onclick: action.unwrap_or(NodeDesktopMsg::BridgeTick),
        style: Some(style),
        on_right_click: None,
        content: Some(Box::new(row.build())),
        disabled,
        keyboard: None,
    }
}

/// An evaluated numeric property of the view (the AV writes it as text).
fn number(element: &WidgetElement, key: &str) -> Option<f64> {
    prop(element, key)?.parse().ok()
}

fn style(element: &WidgetElement) -> Option<Style> {
    if element.tag == "dialog-content"
        && (prop(element, "style").is_some() || prop(element, "class").is_some())
    {
        let classes = format!(
            "bg-background border border-border shadow-lg {} {}",
            prop(element, "style").unwrap_or_default(),
            prop(element, "class").unwrap_or_default(),
        );
        return Style::parse(&classes).ok();
    }
    let mut properties = ["style", "class"]
        .into_iter()
        .filter_map(|key| prop(element, key));
    let first = properties.next();
    let second = properties.next();
    match (first, second) {
        (Some(first), Some(second)) => Style::parse(&format!("{first} {second}")).ok(),
        (Some(one), None) => Style::parse(one).ok(),
        _ => {
            if element.tag == "button" {
                let variant = prop(element, "variant").unwrap_or_default();
                let size = prop(element, "size").unwrap_or_default();
                let classes = auto_ui_compiler::style::base_defaults::button_default(variant, size);
                return (!classes.is_empty()).then(|| Style::parse(&classes).ok()).flatten();
            }
            let default = match element.tag.as_str() {
                "alert-dialog-content" | "dialog-content" => {
                    "w-96 bg-background border border-border rounded-lg shadow-lg p-6 gap-4"
                }
                "alert-dialog-title" | "dialog-title" => "text-lg font-semibold",
                "alert-dialog-description" | "dialog-description" => "text-sm text-muted-foreground",
                "alert-dialog-header" | "dialog-header" => "gap-2",
                "alert-dialog-footer" | "dialog-footer" => "justify-end gap-2",
                "alert-dialog-cancel" => "border bg-background text-foreground rounded-md px-4 py-2",
                "alert-dialog-action" => "bg-primary text-primary-foreground rounded-md px-4 py-2",
                _ => match auto_ui_compiler::style::base_defaults::tag_default(&element.tag) {
                    Some(classes) => classes,
                    None => return None,
                },
            };
            Style::parse(default).ok()
        }
    }
}

/// PLAN-132：sheet 的开合表。键为 `(会话, 实例, sheet 元素路径)`。
type SheetKey = (i32, usize, Vec<usize>);
static SHEET_OPEN: std::sync::Mutex<Option<std::collections::BTreeSet<SheetKey>>> =
    std::sync::Mutex::new(None);

pub(super) fn sheet_is_open(session: i32, instance: usize, key: &[usize]) -> bool {
    SHEET_OPEN
        .lock()
        .ok()
        .and_then(|open| open.as_ref().map(|open| open.contains(&(session, instance, key.to_vec()))))
        .unwrap_or(false)
}

#[cfg(test)]
fn sheet_toggle_reset() {
    if let Ok(mut guard) = SHEET_OPEN.lock() {
        *guard = None;
    }
}

/// PLAN-132：切换一个 sheet 的开合。
pub(super) fn sheet_toggle(session: i32, instance: usize, key: &[usize]) {
    let Some(closed) = sheet_toggle_state(session, instance, key) else { return };
    if closed {
        focus_back(session, instance, key);
    }
}

/// 翻转开合表；返回 `Some(true)` 表示这次是关闭。
fn sheet_toggle_state(session: i32, instance: usize, key: &[usize]) -> Option<bool> {
    let mut guard = SHEET_OPEN.lock().ok()?;
    let open = guard.get_or_insert_with(std::collections::BTreeSet::new);
    let full = (session, instance, key.to_vec());
    Some(if open.remove(&full) {
        true
    } else {
        open.insert(full);
        false
    })
}

/// PLAN-136（AC-04）：浮层关闭后把键盘焦点交还给触发器。三条关闭路径（遮罩
/// 点击、Esc、关闭钮）都发同一个 `SheetToggle`，所以回焦在这里统一发生；
/// 目标 id 由 `overlay()` 渲染触发器时登记。请求经宿主既有的
/// `publish_focus` → `take_focus_request` → `guarded_focus` 链路执行，只消费
/// 一次；触发器已不在视图里时（页面切换）操作自然落空，不会留下悬置请求。
pub(super) fn focus_back(session: i32, instance: usize, key: &[usize]) {
    let Some(target) = trigger_focus(&(session, instance, key.to_vec())) else { return };
    let Ok(mut host) = super::host().write() else { return };
    if let Some(front) = host.get(session) {
        front.publish_focus(Some(target));
    }
}

/// 每个 (会话, 实例, 浮层路径) 的触发器焦点 id；每次渲染触发器时刷新。
static TRIGGER_FOCUS: std::sync::Mutex<Option<std::collections::BTreeMap<SheetKey, String>>> =
    std::sync::Mutex::new(None);

fn trigger_focus(key: &SheetKey) -> Option<String> {
    TRIGGER_FOCUS.lock().ok()?.as_ref()?.get(key).cloned()
}

pub(super) fn remember_trigger_focus(session: i32, instance: usize, key: &[usize], focus: Option<String>) {
    let Ok(mut guard) = TRIGGER_FOCUS.lock() else { return };
    let map = guard.get_or_insert_with(std::collections::BTreeMap::new);
    match focus {
        Some(focus) => {
            map.insert((session, instance, key.to_vec()), focus);
        }
        None => {
            map.remove(&(session, instance, key.to_vec()));
        }
    }
}

/// 测试读面：某个会话上已登记的 (浮层路径, 触发器焦点 id)。
#[cfg(test)]
pub(super) fn trigger_focuses(session: i32) -> Vec<(Vec<usize>, String)> {
    let Ok(mut guard) = TRIGGER_FOCUS.lock() else { return Vec::new() };
    guard.get_or_insert_with(std::collections::BTreeMap::new)
        .iter()
        .filter(|((s, _, _), _)| *s == session)
        .map(|((_, _, key), id)| (key.clone(), id.clone()))
        .collect()
}

#[cfg(test)]
fn trigger_focus_reset() {
    if let Ok(mut guard) = TRIGGER_FOCUS.lock() {
        *guard = None;
    }
}

/// PLAN-120：menubar 的开合表（宿主侧，对应旧 VM 的 `MENUBAR_OPEN`）。
/// 键为 `(会话, 实例, menubar-menu 的元素路径)`。
type MenubarKey = (i32, usize, Vec<usize>);
static MENUBAR_OPEN: std::sync::Mutex<Option<std::collections::BTreeSet<MenubarKey>>> =
    std::sync::Mutex::new(None);

pub(super) fn menubar_is_open(session: i32, instance: usize, menu: &[usize]) -> bool {
    MENUBAR_OPEN
        .lock()
        .ok()
        .and_then(|open| open.as_ref().map(|open| open.contains(&(session, instance, menu.to_vec()))))
        .unwrap_or(false)
}

/// PLAN-120：切换或收起一个菜单；`target` 为 `None` 时切换，否则收起。
pub(super) fn menubar_toggle(session: i32, instance: usize, menu: &[usize], target: Option<usize>) {
    let Ok(mut guard) = MENUBAR_OPEN.lock() else { return };
    let open = guard.get_or_insert_with(std::collections::BTreeSet::new);
    let key = (session, instance, menu.to_vec());
    let was_open = open.contains(&key);
    // Keep this menu's ancestors when opening a submenu. Closing an ancestor
    // also clears its descendants, so reopening starts with collapsed submenus.
    open.retain(|(owner, owner_instance, path)| {
        *owner != session || *owner_instance != instance || match (target.is_some(), was_open) {
            (true, _) | (_, true) => !path.starts_with(menu),
            _ => path.len() < menu.len() && menu.starts_with(path),
        }
    });
    if target.is_none() && !was_open {
        open.insert(key);
    }
}

/// PLAN-120：一个实例上的任一受检点击收起其全部菜单。
pub(super) fn menubar_close_instance(session: i32, instance: usize) {
    if let Ok(mut guard) = MENUBAR_OPEN.lock() {
        if let Some(open) = guard.as_mut() {
            open.retain(|(owner, owner_instance, _)| !(*owner == session && *owner_instance == instance));
        }
    }
}

/// PLAN-120：会话关闭时释放其全部菜单。
pub(super) fn menubar_release_session(session: i32) {
    if let Ok(mut guard) = MENUBAR_OPEN.lock() {
        if let Some(open) = guard.as_mut() {
            open.retain(|(owner, _, _)| *owner != session);
        }
    }
}

#[cfg(all(test, feature = "autodown"))]
#[test]
fn checked_book_surface_delivers_the_original_selection_and_target() {
    use super::{LegacyWidgetAlias, PackageEventInput, PackageModuleInput, PackageStateEngine};

    let source = r#"widget Chapter {
        msg { Selected(str) }
        model {
            var body str = "Start [middle]{^phrase} end. ^p1"
            var selected str = ""
        }
        view {
            autodown {
                content: .body
                reading_mode: true
                reading_chapter_id: "chapter"
                reading_target_id: "phrase"
                onbookselect: .Selected
            }
        }
        on { .Selected(payload str) -> { .selected = payload } }
    }"#;
    let units = vec![PackageModuleInput {
        package: "app".into(),
        version: "1.0.0".into(),
        id: "app".into(),
        source: source.into(),
        provider: None,
    }];
    let (mut engine, _) = PackageStateEngine::new_with_root_in(
        units, "app::app", LegacyWidgetAlias::Accept, None,
    ).unwrap();
    let identity = "test-chapter";
    engine.mount(identity, Vec::new()).unwrap();
    let frame = engine.package_frame(identity).unwrap();
    let root = view(42, 0, &frame, None, None, true, &mut Vec::new(), &Registry::default());
    let View::Column { children, .. } = root else { panic!("expected root") };
    let View::Scrollable { child, controller: Some(controller), .. } = &children[0] else {
        panic!("missing book pane");
    };
    let View::Column { children, .. } = child.as_ref() else { panic!("missing body") };
    let View::ScrollAnchorMark { key, child, .. } = &children[0] else { panic!("missing anchor") };
    assert_eq!(controller.anchor.as_ref().map(|(key, _)| key), Some(key));
    let View::Rich { on_selection: Some(selection), .. } = child.as_ref() else {
        panic!("missing rich selection");
    };
    let Some(NodeDesktopMsg::PackageText { target, revision, text, .. }) = selection.call(6, 12) else {
        panic!("expected selection");
    };
    assert_eq!(serde_json::from_str::<serde_json::Value>(&text).unwrap(), serde_json::json!({
        "chapterId": "chapter", "cardId": "", "paragraphId": "p1", "targetId": "phrase",
        "text": "middle", "before": "Start ", "after": " end.",
    }));
    assert!(!frame.accepts_target(target, &PackageEventInput::Activation));
    let input = PackageEventInput::Text(text.clone());
    assert!(frame.accepts_target(target, &input));
    engine.dispatch_frame(identity, revision, target, input).unwrap();
    let selected = engine.package_frame(identity).unwrap();
    assert!(selected.states().iter().any(|(name, value)|
        name == "selected" && matches!(value, AceStateValue::Str(payload) if payload == &text)
    ));
    engine.unmount(identity);
}

#[cfg(test)]
mod plan132_package_view_defaults_tests {
    //! PLAN-132：包面的标签默认值只能来自共用表。此前 `h1`/`h2` 等旧的手写分支排在
    //! 共用表兜底之前，真窗里标题一直是 24px/18px（第 13 轮真窗探针实测）。
    use super::*;
    use ace_av::age_package::WidgetElement;

    fn element(tag: &str, props: &[(&str, &str)]) -> WidgetElement {
        WidgetElement {
            tag: tag.to_owned(),
            site: 0,
            loop_key: None,
            projected_slot: false,
            label: None,
            properties: props.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect(),
            value_field: None,
            events: Vec::new(),
            children: Vec::new(),
        }
    }

    fn classes(tag: &str) -> Vec<String> {
        style(&element(tag, &[])).expect("a default").classes.iter().map(|c| format!("{c:?}")).collect()
    }

    #[test]
    fn checked_scroll_pane_masks_nested_anchors_and_preserves_the_request() {
        let anchor = || WidgetViewItem::Element(element("col", &[("scroll-anchor", "paragraph")]));
        let mut nested = element("scroll-pane", &[]);
        nested.children.push(anchor());
        let mut outer = element("scroll-pane", &[
            ("controller", "chapter:1"), ("anchor-target", "paragraph"),
            ("anchor-revision", "8"), ("axis", "both"),
        ]);
        outer.children = vec![WidgetViewItem::Element(nested), anchor()];
        let frame = PackageFrame::for_test(vec![WidgetViewItem::Element(outer)], vec![]);
        let root = view(1, 0, &frame, None, None, true, &mut Vec::new(), &Registry::default());
        let View::Column { children, .. } = root else { panic!("missing root") };
        let View::Scrollable { child, axes, controller: Some(binding), .. } = &children[0] else {
            panic!("missing outer pane");
        };
        assert!(axes.x && axes.y);
        assert_eq!(binding.key(), "chapter:1");
        assert_eq!(binding.anchor, Some(("paragraph".into(), "8".into())));
        let View::Column { children, .. } = child.as_ref() else { panic!("missing content") };
        assert!(matches!(&children[1], View::ScrollAnchorMark { pane, key, .. }
            if pane.as_ref() == "chapter:1" && key.as_ref() == "paragraph"));
        let View::Scrollable { child, controller: None, .. } = &children[0] else {
            panic!("missing unbound pane");
        };
        let View::Column { children, .. } = child.as_ref() else { panic!("missing nested content") };
        assert!(!matches!(&children[0], View::ScrollAnchorMark { .. }));
    }

    #[test]
    fn headings_come_from_the_shared_table_not_stale_literals() {
        assert!(classes("h1").contains(&"Text4Xl".to_owned()), "{:?}", classes("h1"));
        assert!(classes("h1").contains(&"FontBold".to_owned()));
        assert!(classes("h2").contains(&"Text3Xl".to_owned()), "{:?}", classes("h2"));
        assert!(classes("h3").contains(&"TextXl".to_owned()));
        assert!(classes("codeblock").contains(&"BackgroundColor(Muted)".to_owned()));
        assert!(classes("preview-card").contains(&"JustifyCenter".to_owned()));
        assert!(classes("table").contains(&"Border".to_owned()));
    }

    #[test]
    fn explicit_style_replaces_the_default_and_bare_button_has_none() {
        assert!(classes_of_explicit_h1().iter().all(|c| !c.contains("Text4Xl")));
        assert!(style(&element("button", &[])).is_none(), "a bare button is chromeless");
    }

    /// PLAN-132：触发器驱动的 dialog——触发器留在文档流，内容是居中模态；点击
    /// 触发器切换开合；内容里的控件各走自己的路径；`dialog-close` 是切换开合的
    /// 主按钮。绑定开合的 dialog 不走这条路（PLAN-120 的 onclose 合同不变）。
    mod dialog_overlay {
        use super::*;
        use crate::ui::view::{PopoverAnchor, PopoverPlacement};
        use ace_av::age_package::{WidgetElement, WidgetEvent, WidgetViewItem};

        fn el(tag: &str, label: Option<&str>, children: Vec<WidgetViewItem>) -> WidgetElement {
            WidgetElement {
                tag: tag.to_owned(),
                site: 0,
                loop_key: None,
                projected_slot: false,
                label: label.map(str::to_owned),
                properties: Vec::new(),
                value_field: None,
                events: Vec::new(),
                children,
            }
        }

        fn txt(text: &str) -> WidgetViewItem {
            WidgetViewItem::Text(text.to_owned())
        }

        /// dialog { dialog-trigger "Open"; dialog-content { text; button; dialog-close "Save" } }
        fn trigger_dialog() -> WidgetElement {
            el("dialog", None, vec![
                WidgetViewItem::Element(el("dialog-trigger", Some("Open"), vec![])),
                WidgetViewItem::Element(el("dialog-content", None, vec![
                    txt("Make changes"),
                    WidgetViewItem::Element(el("button", Some("B"), vec![])),
                    WidgetViewItem::Element(el("dialog-close", Some("Save"), vec![])),
                ])),
            ])
        }

        /// 一颗按钮的点击去向：派发给应用的目标，或切换某个浮层的开合。
        #[derive(Debug, Clone, PartialEq, Eq)]
        enum Click {
            App(usize),
            Toggle(Vec<usize>),
            Other,
        }

        fn click_of(message: &NodeDesktopMsg) -> Click {
            match message {
                NodeDesktopMsg::PackageClick { target, .. } => Click::App(*target),
                NodeDesktopMsg::SheetToggle { key, .. } => Click::Toggle(key.clone()),
                _ => Click::Other,
            }
        }

        struct Found {
            popovers: Vec<(PopoverPlacement, bool)>,
            buttons: Vec<(String, Click)>,
        }

        fn walk(view: &View<NodeDesktopMsg>, out: &mut Found) {
            match view {
                View::Popover { anchor, content, placement, open, .. } => {
                    out.popovers.push((placement.clone(), *open));
                    if let PopoverAnchor::Widget(anchor) = anchor {
                        walk(anchor, out);
                    }
                    walk(content, out);
                }
                View::Button { label, onclick, content, .. } => {
                    out.buttons.push((label.clone(), click_of(onclick)));
                    if let Some(content) = content {
                        walk(content, out);
                    }
                }
                View::FocusTarget { child, .. } => walk(child, out),
                View::Row { children, .. } | View::Column { children, .. } => {
                    children.iter().for_each(|child| walk(child, out));
                }
                _ => {}
            }
        }

        /// 页面根只剩一个没有可见内容的列。
        fn renders_nothing(root: &View<NodeDesktopMsg>) -> bool {
            matches!(root, View::Column { children, .. } if children.iter().all(|child| matches!(child, View::Empty)))
        }

        fn render(view: Vec<WidgetViewItem>, clicks: Vec<(Vec<usize>, usize)>) -> (View<NodeDesktopMsg>, Vec<View<NodeDesktopMsg>>, Found) {
            let frame = PackageFrame::for_test(view, clicks);
            let mut dialogs = Vec::new();
            let root = super::view(1, 0, &frame, None, None, true, &mut dialogs, &Registry::default());
            let mut found = Found { popovers: Vec::new(), buttons: Vec::new() };
            walk(&root, &mut found);
            (root, dialogs, found)
        }

        #[test]
        fn a_trigger_driven_dialog_opens_when_its_trigger_toggles_it() {
            sheet_toggle_reset();
            let root_view = vec![WidgetViewItem::Element(trigger_dialog())];
            let (_, dialogs, found) = render(root_view.clone(), vec![(vec![0, 1, 1], 7)]);
            assert!(dialogs.is_empty(), "no bound dialog");
            assert_eq!(found.popovers.len(), 1);
            assert!(matches!(found.popovers[0], (PopoverPlacement::Modal, false)), "{:?}", found.popovers[0]);
            // 触发器、✕、关闭钮切换同一个 dialog 的开合；内容里的按钮派发它自己的目标。
            assert_eq!(found.buttons, vec![
                ("Open".to_owned(), Click::Toggle(vec![0])),
                ("✕".to_owned(), Click::Toggle(vec![0])),
                ("B".to_owned(), Click::App(7)),
                ("Save".to_owned(), Click::Toggle(vec![0])),
            ]);

            // 按下触发器：宿主侧记开合，再渲染即打开。
            sheet_toggle(1, 0, &[0]);
            let (_, _, found) = render(root_view, vec![(vec![0, 1, 1], 7)]);
            assert!(matches!(found.popovers[0], (PopoverPlacement::Modal, true)));
            sheet_toggle_reset();
        }

        #[test]
        fn a_bound_open_dialog_keeps_the_onclose_arm() {
            // `open: true`：走 PLAN-120 臂（空锚的模态，on_dismiss 派发 dialog 的点击目标）。
            let mut dialog = trigger_dialog();
            dialog.properties.push(("open".to_owned(), "true".to_owned()));
            // 打开态下帧才登记 onclose 的点击表。
            let (root, dialogs, found) = render(vec![WidgetViewItem::Element(dialog)], vec![(vec![0], 4)]);
            assert!(renders_nothing(&root), "the page itself renders nothing");
            assert!(found.popovers.is_empty(), "no trigger-driven overlay");
            assert_eq!(dialogs.len(), 1);
            match &dialogs[0] {
                View::Popover { on_dismiss: Some(message), open: true, .. } if click_of(message) == Click::App(4) => {}
                _ => panic!("bound dialog must dispatch its own onclose target"),
            }
        }

        #[test]
        fn a_bound_closed_dialog_and_a_dialog_without_a_trigger_render_nothing() {
            // 带 onclose 处理器但未打开：为空（与 PLAN-120 一致），不落入触发器路径。
            // 帧在关闭态不登记点击表，所以"绑定"只能看元素自己的事件。
            let mut dialog = trigger_dialog();
            dialog.events.push(WidgetEvent {
                key: "onclose".to_owned(),
                message: "Close".to_owned(),
                args: Vec::new(),
                captures_view: false,
                input_text: None,
                image_surface_payload: None,
            });
            let (root, dialogs, found) = render(vec![WidgetViewItem::Element(dialog.clone())], vec![]);
            assert!(renders_nothing(&root) && dialogs.is_empty() && found.popovers.is_empty());

            // 没有触发器也没有绑定：同样为空。
            dialog.properties.clear();
            dialog.children.remove(0);
            let (root, dialogs, found) = render(vec![WidgetViewItem::Element(dialog)], vec![]);
            assert!(renders_nothing(&root) && dialogs.is_empty() && found.popovers.is_empty());
        }

        /// 带触发器又带 onclose、`open` 未设：归绑定一路，关闭态为空，不落入触发器路径。
        #[test]
        fn a_dialog_with_a_trigger_and_onclose_is_bound() {
            let mut dialog = trigger_dialog();
            dialog.events.push(WidgetEvent {
                key: "onclose".to_owned(),
                message: "Close".to_owned(),
                args: Vec::new(),
                captures_view: false,
                input_text: None,
                image_surface_payload: None,
            });
            let (root, dialogs, found) = render(vec![WidgetViewItem::Element(dialog)], vec![]);
            assert!(renders_nothing(&root) && dialogs.is_empty() && found.popovers.is_empty());
        }

        /// 触发器里的按钮自己写了 onclick：照常派发，不被宿主的切换消息替换。
        #[test]
        fn a_trigger_button_with_its_own_handler_dispatches_it() {
            let sheet = el("sheet", None, vec![
                WidgetViewItem::Element(el("sheet-trigger", None, vec![
                    WidgetViewItem::Element(el("button", Some("Open"), vec![])),
                ])),
                WidgetViewItem::Element(el("sheet-content", None, vec![txt("body")])),
            ]);
            let (_, _, found) = render(vec![WidgetViewItem::Element(sheet)], vec![(vec![0, 0, 0], 5)]);
            assert_eq!(found.buttons[0], ("Open".to_owned(), Click::App(5)));
        }

        /// 两个带处理器的子项各走自己的路径：第 2 项的点击目标是它自己的，
        /// 不是第 0 项的（此前每个子项都被枚举成下标 0）。
        #[test]
        fn content_children_keep_their_own_paths() {
            let content = el("dialog-content", None, vec![
                WidgetViewItem::Element(el("button", Some("first"), vec![])),
                txt("between"),
                WidgetViewItem::Element(el("button", Some("second"), vec![])),
            ]);
            let dialog = el("dialog", None, vec![
                WidgetViewItem::Element(el("dialog-trigger", Some("Open"), vec![])),
                WidgetViewItem::Element(content),
            ]);
            let (_, _, found) = render(vec![WidgetViewItem::Element(dialog)], vec![(vec![0, 1, 0], 3), (vec![0, 1, 2], 9)]);
            assert_eq!(found.buttons, vec![
                ("Open".to_owned(), Click::Toggle(vec![0])),
                ("✕".to_owned(), Click::Toggle(vec![0])),
                ("first".to_owned(), Click::App(3)),
                ("second".to_owned(), Click::App(9)),
            ]);
        }
    }

    fn classes_of_explicit_h1() -> Vec<String> {
        style(&element("h1", &[("style", "text-sm")])).expect("explicit").classes.iter().map(|c| format!("{c:?}")).collect()
    }
}

/// PLAN-136（AC-01/02）：八个缺项标签在包面各发成自己的控件，外观取共用默认
/// 表；作者显式 `style` 整体替换默认值（沿用 PLAN-132 C-03）。
#[cfg(test)]
mod plan136_gap_tags_tests {
    use super::*;
    use ace_av::age_package::WidgetElement;

    fn el(tag: &str, props: &[(&str, &str)], label: Option<&str>, children: Vec<WidgetViewItem>) -> WidgetElement {
        WidgetElement {
            tag: tag.to_owned(),
            site: 0,
            loop_key: None,
            projected_slot: false,
            label: label.map(str::to_owned),
            properties: props.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect(),
            value_field: None,
            events: Vec::new(),
            children,
        }
    }

    /// 只渲染一个根元素。不触碰宿主侧开合表（`SHEET_OPEN` 是进程级静态量，
    /// 并行的 dialog 测试正依赖它）。
    fn render(root: WidgetElement) -> View<NodeDesktopMsg> {
        let frame = PackageFrame::for_test(vec![WidgetViewItem::Element(root)], vec![]);
        let mut dialogs = Vec::new();
        super::view(1, 0, &frame, None, None, true, &mut dialogs, &Registry::default())
    }

    /// 收集视图树里所有文字内容与按钮标签（按源顺序）。
    fn labels(view: &View<NodeDesktopMsg>) -> Vec<String> {
        let rendered = format!("{view:?}");
        let mut found = Vec::new();
        for needle in ["Text { content: \"", "Button { label: \""] {
            for (at, _) in rendered.match_indices(needle) {
                found.push(rendered[at + needle.len()..].split('"').next().unwrap_or_default().to_owned());
            }
        }
        found
    }

    #[test]
    fn gap_tags_take_their_look_from_the_shared_table_only() {
        for tag in ["select", "switch", "radio", "a", "ul", "popover", "tabs", "tooltip"] {
            let expected = auto_ui_compiler::style::base_defaults::tag_default(tag).expect("a default row");
            let (parsed, dropped) = Style::parse_reported(expected);
            assert!(dropped.is_empty(), "{tag}: {dropped:?}");
            let actual = style(&el(tag, &[], None, vec![])).expect("a resolved default");
            assert_eq!(actual.classes, parsed.classes, "{tag}: package surface must resolve the shared row");
            // 显式样式整体替换默认值（C-03）。
            let explicit = style(&el(tag, &[("style", "rounded border")], None, vec![])).unwrap();
            assert_eq!(explicit.classes.len(), 2, "{tag}: explicit style replaces the default");
        }
    }

    #[test]
    fn select_is_a_select_with_its_options() {
        let root = render(el("select", &[("placeholder", "Pick")], None, vec![
            WidgetViewItem::Text("Apple".into()),
            WidgetViewItem::Element(el("select-content", &[], None, vec![
                WidgetViewItem::Element(el("select-item", &[("text", "Pear")], None, vec![])),
            ])),
        ]));
        let View::Column { children, .. } = &root else { panic!("frame column") };
        let [View::Select { options, placeholder, style, .. }] = children.as_slice() else {
            panic!("a select: {children:?}")
        };
        assert_eq!(options, &["Apple", "Pear"]);
        assert_eq!(placeholder.as_deref(), Some("Pick"));
        assert!(style.as_ref().is_some_and(|style| style.classes.contains(&StyleClass::Border)));
    }

    #[test]
    fn radio_switch_and_link_keep_their_own_shape() {
        let View::Column { children, .. } = render(el("radio", &[], Some("Opt"), vec![])) else { panic!() };
        assert!(matches!(&children[0], View::Radio { is_selected: false, style: Some(_), .. }));
        let View::Column { children, .. } = render(el("radio", &[("checked", "true")], Some("Opt"), vec![])) else { panic!() };
        assert!(matches!(&children[0], View::Radio { is_selected: true, .. }));

        let View::Column { children, .. } = render(el("switch", &[("checked", "true")], Some("Airplane"), vec![])) else { panic!() };
        let [View::FocusTarget { child, .. }] = children.as_slice() else { panic!("{:?}", children) };
        let View::Row { children, .. } = child.as_ref() else { panic!() };
        let [View::Button { label, style, .. }] = children.as_slice() else { panic!() };
        assert_eq!(label, "◉ Airplane");
        assert!(style.as_ref().is_some_and(|style| style.classes.contains(&StyleClass::RoundedFull)));

        let View::Column { children, .. } = render(el("a", &[("href", "/x")], Some("Docs"), vec![])) else { panic!() };
        let [View::Text { content, style, .. }] = children.as_slice() else { panic!("{:?}", children) };
        assert_eq!(content, "Docs");
        assert!(style.as_ref().is_some_and(|style| style.classes.contains(&StyleClass::Underline)));
    }

    #[test]
    fn ul_draws_markers_only_when_the_row_says_list_disc() {
        let root = render(el("ul", &[], None, vec![
            WidgetViewItem::Text("One".into()),
            WidgetViewItem::Element(el("li", &[], None, vec![WidgetViewItem::Text("Two".into())])),
        ]));
        let found = labels(&root);
        assert!(found.iter().any(|text| text == "• One"), "{found:?}");
        assert!(found.iter().any(|text| text == "•"), "li gets a separate marker: {found:?}");
        assert!(found.iter().any(|text| text == "Two"), "{found:?}");

        let root = render(el("ul", &[("style", "flex flex-col")], None, vec![WidgetViewItem::Text("One".into())]));
        let found = labels(&root);
        assert!(found.iter().any(|text| text == "One") && !found.iter().any(|text| text.contains('•')), "{found:?}");
    }

    #[test]
    fn popover_and_tooltip_render_a_panel_with_the_shared_chrome() {
        let popover = el("popover", &[("open", "true")], None, vec![
            WidgetViewItem::Element(el("popover-trigger", &[], Some("Open"), vec![])),
            WidgetViewItem::Element(el("popover-content", &[], None, vec![WidgetViewItem::Text("Body".into())])),
        ]);
        let View::Column { children, .. } = render(popover) else { panic!("frame column") };
        let [View::Popover { open, content, .. }] = children.as_slice() else { panic!("popover is an anchored overlay: {children:?}") };
        assert!(open);
        let found = labels(&content);
        assert!(found.iter().any(|text| text == "Body"), "{found:?}");

        let tooltip = el("tooltip", &[], None, vec![
            WidgetViewItem::Element(el("tooltip-trigger", &[], Some("Hover"), vec![])),
            WidgetViewItem::Element(el("tooltip-content", &[], None, vec![WidgetViewItem::Text("Tip".into())])),
        ]);
        let found = labels(&render(tooltip));
        assert!(found.iter().any(|text| text == "Tip"), "{found:?}");
    }

    /// R-03：作者显式 `style` 的 popover，面板整体取作者的类，不带共用默认行。
    #[test]
    fn an_explicitly_styled_popover_panel_drops_the_shared_default() {
        let styled = el("popover", &[("open", "true"), ("style", "rounded-full bg-card p-2")], None, vec![
            WidgetViewItem::Element(el("popover-content", &[], None, vec![WidgetViewItem::Text("Body".into())])),
        ]);
        let rendered = render(styled);
        let View::Column { children, .. } = &rendered else { panic!("frame column") };
        let [View::Popover { open, content, .. }] = children.as_slice() else {
            panic!("explicitly styled popover must stay an anchored overlay: {children:?}");
        };
        assert!(open);
        let panel = format!("{content:?}");
        assert!(panel.contains("RoundedFull") && panel.contains("BackgroundColor(Surface)") && panel.contains("Padding(Fixed(2))"), "{panel}");
        assert!(!panel.contains("ShadowMd"), "the shared row's shadow must not survive an explicit style: {panel}");
    }

    #[test]
    fn tabs_show_the_bar_and_the_default_panel() {
        let tabs = el("tabs", &[("default", "b")], None, vec![
            WidgetViewItem::Element(el("tabs-trigger", &[("value", "a")], Some("A"), vec![])),
            WidgetViewItem::Element(el("tabs-trigger", &[("value", "b")], Some("B"), vec![])),
            WidgetViewItem::Element(el("tabs-content", &[("value", "a")], None, vec![WidgetViewItem::Text("PANEL-A".into())])),
            WidgetViewItem::Element(el("tabs-content", &[("value", "b")], None, vec![WidgetViewItem::Text("PANEL-B".into())])),
        ]);
        let found = labels(&render(tabs));
        assert!(found.iter().any(|text| text == "A") && found.iter().any(|text| text == "B"), "{found:?}");
        assert!(found.iter().any(|text| text == "PANEL-B") && !found.iter().any(|text| text == "PANEL-A"), "{found:?}");
    }
}

/// PLAN-136（AC-04）：关闭回焦——写入 / 消费 / 作废。用本模块独占的会话号 76
/// 与互不重叠的路径键，不重置任何进程级静态表（并行的 dialog 测试依赖它们）。
#[cfg(test)]
mod plan136_focus_back_tests {
    use super::*;

    fn el(tag: &str, label: Option<&str>, children: Vec<WidgetViewItem>) -> WidgetElement {
        WidgetElement {
            tag: tag.to_owned(),
            site: 0,
            loop_key: None,
            projected_slot: false,
            label: label.map(str::to_owned),
            properties: Vec::new(),
            value_field: None,
            events: Vec::new(),
            children,
        }
    }

    /// col { text; sheet { sheet-trigger { button "Open" }; sheet-content { text } } }
    /// ——sheet 落在路径 `[1]`。
    fn frame() -> PackageFrame {
        let sheet = el("sheet", None, vec![
            WidgetViewItem::Element(el("sheet-trigger", None, vec![
                WidgetViewItem::Element(el("button", Some("Open"), vec![])),
            ])),
            WidgetViewItem::Element(el("sheet-content", None, vec![WidgetViewItem::Text("Body".into())])),
        ]);
        PackageFrame::for_test(vec![WidgetViewItem::Element(el("col", None, vec![
            WidgetViewItem::Text("above".into()),
            WidgetViewItem::Element(sheet),
        ]))], vec![])
    }

    fn render() -> View<NodeDesktopMsg> {
        let frame = frame();
        let mut dialogs = Vec::new();
        super::view(76, 0, &frame, None, None, true, &mut dialogs, &Registry::default())
    }

    /// 会话 76 上挂起的一次性焦点请求（取走即清）。
    fn take_focus() -> Option<String> {
        let mut host = super::super::host().write().ok()?;
        if host.get(76).is_none() {
            host.sessions.push(super::super::HostSession::new(76, 1, 1));
        }
        host.get(76)?.focus_request.take().map(|request| format!("{request:?}"))
    }

    #[test]
    fn closing_a_sheet_hands_the_focus_to_its_trigger_and_opening_does_not() {
        let key = vec![0, 1];
        let root = render();
        let trigger = trigger_focus(&(76, 0, key.clone())).expect("the trigger is registered on render");
        assert!(trigger.starts_with("ace-package-focus/76/0/"), "{trigger}");
        // 登记的 id 必须就是视图树里触发器焦点目标的 id（前缀只能加一次）。
        assert!(format!("{root:?}").contains(&format!("id: \"{trigger}\"")), "the registered id must match the rendered FocusTarget: {root:?}");
        assert_eq!(take_focus(), None, "rendering alone publishes nothing");

        assert_eq!(sheet_toggle_state(76, 0, &key), Some(false), "first toggle opens");
        assert_eq!(take_focus(), None, "opening does not move the focus");

        assert_eq!(sheet_toggle_state(76, 0, &key), Some(true), "second toggle closes");
        // `sheet_toggle`（三条关闭路径发的都是它）在关闭时发布请求。
        assert_eq!(sheet_toggle_state(76, 0, &key), Some(false), "reopen");
        sheet_toggle(76, 0, &key);
        let request = take_focus().expect("closing publishes a focus request");
        assert!(request.contains(&trigger), "request {request} targets the trigger {trigger}");
        assert_eq!(take_focus(), None, "the request is consumed once");
    }

    #[test]
    fn a_close_without_a_rendered_trigger_leaves_no_request_behind() {
        let key = vec![0, 3];
        assert_eq!(trigger_focus(&(76, 0, key.clone())), None, "nothing rendered at this path");
        assert_eq!(take_focus(), None);
        assert_eq!(sheet_toggle_state(76, 0, &key), Some(false), "opens");
        sheet_toggle(76, 0, &key);
        assert_eq!(take_focus(), None, "no trigger to return to: no request, nothing stale");
    }
}
