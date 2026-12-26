//! ACS-20B (PLAN-297 T-02): 跨块文字选区作用域 (`CrossBlockSelectionScope`) 与
//! 按需 `Widget::operate` 表面采集器 (`SurfaceCollector` / `SurfaceTag`)。
//!
//! 设计原则：
//! - 零空闲开销：仅在 `Ctrl/Cmd+Shift+A`、跨块拖选升级、`Ctrl/Cmd+C` 或取字模式按需
//!   调用 `collect_surfaces`，平时每帧零树拷贝、零字符串分配；
//! - 单活动所有者互斥：复用 `iced_widget::text::rich` 的原子所有者槽，与 `SelectableText`、
//!   `Rich`、`TextInput`、`TextEditor`、`Terminal` 及 `TextPickupOverlay` 严格互斥；
//! - 不抢占 ACS-20A：普通 `Ctrl/Cmd+A`（不带 Shift）永不拦截，单块全选行为完全保留；
//! - 不在 `Operation::scrollable` 中压未配对的 clip 栈（Iced `Operation` 无 exit 钩子），
//!   可见性裁剪由 `FilterOptions::viewport` 与显式配对的 `Enter*`/`Exit*` 指令负责。

use std::any::Any;

use iced::advanced::layout::{self, Layout};
use iced::advanced::mouse;
use iced::advanced::renderer;
use iced::advanced::widget::operation::Outcome;
use iced::advanced::widget::{self, Operation, Tree, Widget};
use iced::advanced::{Clipboard, Renderer as _, Shell};
use iced::event::Event;
use iced::keyboard::{self, key, Key};
use iced::{Color, Element, Point, Rectangle, Size, Vector};

use super::selectable_text::{
    allocate_display_text_owner, claim_display_text_owner, is_active_display_text_owner,
    release_display_text_owner,
};
use super::text_surface::{
    extract_cross_block_text, extract_visible_all_text, filter_accessible_surfaces,
    hit_surface_at, CrossBlockEndpoint, CrossBlockSelection, FilterOptions, Rect, SurfaceKind,
    TextSurfaceNode,
};

/// `Ctrl/Cmd+Shift+A` 与 `Ctrl/Cmd+C` 默认行基线容差（逻辑像素）。
pub const DEFAULT_Y_TOLERANCE: f32 = 6.0;
/// 跨块拖选升级位移阈值（逻辑像素）。
const CROSS_BLOCK_DRAG_SLOP: f32 = 6.0;

/// 通过 `Operation::custom` 在 `Widget::operate` 遍历期间传递的语义指令。
#[derive(Debug, Clone)]
pub enum SurfaceDirective {
    SelectableText {
        owner_id: u64,
        instance_id: Option<u64>,
        content_rev: u64,
        protected: bool,
        text: String,
    },
    CanvasLabel {
        text: String,
    },
    EnterTableCell {
        row: usize,
        col: usize,
    },
    ExitTableCell,
    EnterModalLayer,
    ExitModalLayer,
    EnterInteractive,
    ExitInteractive,
    EnterNonSelectable,
    ExitNonSelectable,
    EnterProtected,
    ExitProtected,
    EnterPopover,
    ExitPopover,
}

#[derive(Debug, Clone, Copy)]
enum TagKind {
    Interactive,
    NonSelectable,
    ModalLayer,
    Protected,
}

/// 透明语义包装 widget（与 `PointerPressArea` 同型）：零布局/绘制/事件/overlay 改动，
/// 仅在 `operate` 遍历时成对发出 `Enter*`/`Exit*` [`SurfaceDirective`]。
pub struct SurfaceTag<'a, Message> {
    content: Element<'a, Message>,
    tag: TagKind,
}

impl<'a, Message> SurfaceTag<'a, Message> {
    pub fn interactive(content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
            tag: TagKind::Interactive,
        }
    }

    pub fn non_selectable(content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
            tag: TagKind::NonSelectable,
        }
    }

    pub fn modal_layer(content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
            tag: TagKind::ModalLayer,
        }
    }

    pub fn protected(content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
            tag: TagKind::Protected,
        }
    }

    fn enter_exit(&self) -> (SurfaceDirective, SurfaceDirective) {
        match self.tag {
            TagKind::Interactive => (
                SurfaceDirective::EnterInteractive,
                SurfaceDirective::ExitInteractive,
            ),
            TagKind::NonSelectable => (
                SurfaceDirective::EnterNonSelectable,
                SurfaceDirective::ExitNonSelectable,
            ),
            TagKind::ModalLayer => (
                SurfaceDirective::EnterModalLayer,
                SurfaceDirective::ExitModalLayer,
            ),
            TagKind::Protected => (
                SurfaceDirective::EnterProtected,
                SurfaceDirective::ExitProtected,
            ),
        }
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for SurfaceTag<'_, Message>
where
    Message: Clone + 'static,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<()>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[self.content.as_widget()]);
    }

    fn size(&self) -> Size<iced::Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<iced::Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        inherited_style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            inherited_style,
            layout,
            cursor,
            viewport,
        );
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        let (mut enter, mut exit) = self.enter_exit();
        operation.custom(None, layout.bounds(), &mut enter);
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
        operation.custom(None, layout.bounds(), &mut exit);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message> From<SurfaceTag<'a, Message>> for Element<'a, Message>
where
    Message: Clone + 'static,
{
    fn from(tag: SurfaceTag<'a, Message>) -> Self {
        Self::new(tag)
    }
}

#[inline]
fn rect_from_iced(r: Rectangle) -> Rect {
    Rect::new(r.x, r.y, r.width, r.height)
}

#[inline]
pub(crate) fn rect_to_iced(r: Rect) -> Rectangle {
    Rectangle::new(Point::new(r.x, r.y), Size::new(r.width, r.height))
}

fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x1000_0000_1b3);
    }
    h
}

fn stable_selectable_id(owner_id: u64, instance_id: Option<u64>, bounds: Rectangle, order: usize) -> u64 {
    if owner_id != 0 {
        let mut h = owner_id ^ 0x517c_c1b7_2722_0a95;
        if let Some(inst) = instance_id {
            h = h.wrapping_mul(0x1000_0000_1b3) ^ inst;
        }
        if h != 0 {
            return h;
        }
    }
    stable_pos_order_id(0x01, bounds, order)
}

fn stable_pos_order_id(salt: u8, bounds: Rectangle, order: usize) -> u64 {
    let mut buf = [0u8; 25];
    buf[0] = salt;
    buf[1..5].copy_from_slice(&bounds.x.to_bits().to_le_bytes());
    buf[5..9].copy_from_slice(&bounds.y.to_bits().to_le_bytes());
    buf[9..13].copy_from_slice(&bounds.width.to_bits().to_le_bytes());
    buf[13..17].copy_from_slice(&bounds.height.to_bits().to_le_bytes());
    buf[17..25].copy_from_slice(&(order as u64).to_le_bytes());
    let h = fnv1a_bytes(&buf);
    if h == 0 {
        1
    } else {
        h
    }
}

/// 按需遍历 Iced widget 树并收集 [`TextSurfaceNode`] 快照的 `Operation`。
pub struct SurfaceCollector {
    pub nodes: Vec<TextSurfaceNode>,
    pub modal_layer: u16,
    pub max_modal_layer: u16,
    pub interactive_depth: usize,
    pub non_selectable_depth: usize,
    pub protected_depth: usize,
    pub popover_depth: usize,
    pub table_cell: Option<(usize, usize)>,
    pub next_order: usize,
    skip_next_text: Option<(u32, u32, usize)>,
}

impl Default for SurfaceCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl SurfaceCollector {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            modal_layer: 0,
            max_modal_layer: 0,
            interactive_depth: 0,
            non_selectable_depth: 0,
            protected_depth: 0,
            popover_depth: 0,
            table_cell: None,
            next_order: 0,
            skip_next_text: None,
        }
    }

    fn current_kind(&self, is_interactive_fallback: bool) -> SurfaceKind {
        if let Some((row, col)) = self.table_cell {
            SurfaceKind::TableCell { row, col }
        } else if self.popover_depth > 0 {
            SurfaceKind::PopoverText
        } else if is_interactive_fallback && self.interactive_depth > 0 {
            SurfaceKind::InteractiveLabel
        } else {
            SurfaceKind::DisplayText
        }
    }
}

impl Operation<()> for SurfaceCollector {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<()>)) {
        operate(self);
    }

    fn custom(&mut self, _id: Option<&iced::widget::Id>, bounds: Rectangle, state: &mut dyn Any) {
        let Some(directive) = state.downcast_ref::<SurfaceDirective>() else {
            return;
        };
        match directive {
            SurfaceDirective::SelectableText {
                owner_id,
                instance_id,
                content_rev,
                protected,
                text,
            } => {
                let order = self.next_order;
                self.next_order += 1;
                let eff_protected = *protected || self.protected_depth > 0;
                let eff_interactive = self.interactive_depth > 0;
                let eff_selectable =
                    !eff_protected && self.non_selectable_depth == 0 && !eff_interactive;
                self.skip_next_text = Some((bounds.x.to_bits(), bounds.y.to_bits(), text.len()));
                self.nodes.push(TextSurfaceNode {
                    id: stable_selectable_id(*owner_id, *instance_id, bounds, order),
                    content_rev: *content_rev,
                    kind: self.current_kind(true),
                    text: text.clone(),
                    bounds: rect_from_iced(bounds),
                    modal_layer: self.modal_layer,
                    interactive: eff_interactive,
                    protected: eff_protected,
                    selectable: eff_selectable,
                    visible: true,
                    clip: None,
                    order_hint: order,
                });
            }
            SurfaceDirective::CanvasLabel { text } => {
                let order = self.next_order;
                self.next_order += 1;
                let eff_protected = self.protected_depth > 0;
                let eff_selectable = !eff_protected && self.non_selectable_depth == 0;
                self.nodes.push(TextSurfaceNode {
                    id: stable_pos_order_id(0x02, bounds, order),
                    content_rev: fnv1a_bytes(text.as_bytes()),
                    kind: SurfaceKind::CanvasText,
                    text: text.clone(),
                    bounds: rect_from_iced(bounds),
                    modal_layer: self.modal_layer,
                    interactive: false,
                    protected: eff_protected,
                    selectable: eff_selectable,
                    visible: true,
                    clip: None,
                    order_hint: order,
                });
            }
            SurfaceDirective::EnterTableCell { row, col } => {
                self.table_cell = Some((*row, *col));
            }
            SurfaceDirective::ExitTableCell => {
                self.table_cell = None;
            }
            SurfaceDirective::EnterModalLayer => {
                self.modal_layer = self.modal_layer.saturating_add(1);
                self.max_modal_layer = self.max_modal_layer.max(self.modal_layer);
            }
            SurfaceDirective::ExitModalLayer => {
                self.modal_layer = self.modal_layer.saturating_sub(1);
            }
            SurfaceDirective::EnterInteractive => {
                self.interactive_depth = self.interactive_depth.saturating_add(1);
            }
            SurfaceDirective::ExitInteractive => {
                self.interactive_depth = self.interactive_depth.saturating_sub(1);
            }
            SurfaceDirective::EnterNonSelectable => {
                self.non_selectable_depth = self.non_selectable_depth.saturating_add(1);
            }
            SurfaceDirective::ExitNonSelectable => {
                self.non_selectable_depth = self.non_selectable_depth.saturating_sub(1);
            }
            SurfaceDirective::EnterProtected => {
                self.protected_depth = self.protected_depth.saturating_add(1);
            }
            SurfaceDirective::ExitProtected => {
                self.protected_depth = self.protected_depth.saturating_sub(1);
            }
            SurfaceDirective::EnterPopover => {
                self.popover_depth = self.popover_depth.saturating_add(1);
            }
            SurfaceDirective::ExitPopover => {
                self.popover_depth = self.popover_depth.saturating_sub(1);
            }
        }
    }

    fn text(&mut self, _id: Option<&iced::widget::Id>, bounds: Rectangle, text: &str) {
        let key = (bounds.x.to_bits(), bounds.y.to_bits(), text.len());
        if self.skip_next_text == Some(key) {
            self.skip_next_text = None;
            return;
        }
        self.skip_next_text = None;
        let order = self.next_order;
        self.next_order += 1;
        let eff_protected = self.protected_depth > 0;
        let eff_interactive = self.interactive_depth > 0;
        let eff_selectable =
            !eff_protected && self.non_selectable_depth == 0 && !eff_interactive;
        self.nodes.push(TextSurfaceNode {
            id: stable_pos_order_id(0x03, bounds, order),
            content_rev: fnv1a_bytes(text.as_bytes()),
            kind: self.current_kind(true),
            text: text.to_string(),
            bounds: rect_from_iced(bounds),
            modal_layer: self.modal_layer,
            interactive: eff_interactive,
            protected: eff_protected,
            selectable: eff_selectable,
            visible: true,
            clip: None,
            order_hint: order,
        });
    }

    fn finish(&self) -> Outcome<()> {
        Outcome::None
    }
}

/// 收集主树与活动 overlay（如已打开的 `Popover`）中的全部可见文本表面。
/// 返回 `(nodes, max_modal_layer)`。
pub fn collect_surfaces<Message: Clone + 'static>(
    content: &mut Element<'_, Message>,
    tree: &mut Tree,
    layout: Layout<'_>,
    renderer: &iced::Renderer,
    viewport: &Rectangle,
) -> (Vec<TextSurfaceNode>, u16) {
    let mut collector = SurfaceCollector::new();
    content
        .as_widget_mut()
        .operate(tree, layout, renderer, &mut collector);
    if let Some(mut ov) =
        content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, Vector::ZERO)
    {
        let ov_node = ov.as_overlay_mut().layout(renderer, viewport.size());
        collector.popover_depth = collector.popover_depth.saturating_add(1);
        ov.as_overlay_mut()
            .operate(Layout::new(&ov_node), renderer, &mut collector);
        collector.popover_depth = collector.popover_depth.saturating_sub(1);
    }
    (collector.nodes, collector.max_modal_layer)
}

#[derive(Debug, Default)]
struct State {
    owner_id: u64,
    active: bool,
    select_all_active: bool,
    dragging: bool,
    drag_start_point: Option<Point>,
    selection: Option<CrossBlockSelection>,
    selected_node_rects: Vec<Rectangle>,
    snapshot_revs: Vec<(u64, u64)>,
    drag_snapshot: Vec<TextSurfaceNode>,
    drag_modal_layer: u16,
}

impl State {
    fn ensure_owner_id(&mut self) -> u64 {
        if self.owner_id == 0 {
            self.owner_id = allocate_display_text_owner();
        }
        self.owner_id
    }

    fn clear_selection(&mut self, release_owner: bool) {
        self.active = false;
        self.select_all_active = false;
        self.dragging = false;
        self.selection = None;
        self.selected_node_rects.clear();
        self.snapshot_revs.clear();
        if release_owner && self.owner_id != 0 {
            release_display_text_owner(self.owner_id);
        }
    }

    fn sync_owner(&mut self) {
        if self.active && !is_active_display_text_owner(self.owner_id) {
            self.clear_selection(false);
        }
    }
}

/// 跨块选区容器 widget：包裹应用根或局部可读内容区。
///
/// - `Ctrl/Cmd+Shift+A`：选中当前活动模态层内的全部可见可达文本；
/// - 跨两块 `SelectableText`/显示文字拖动 ≥ 6px：自动升级为跨块连续选区；
/// - `Ctrl/Cmd+C`：复检修订号后按 `\t`/`\n` 序列化并单次写入剪贴板；
/// - 首个 `Escape`：仅清除跨块选区并捕获事件；空选区时向上透传；
/// - 普通 `Ctrl/Cmd+A`（无 Shift）永不拦截，完全保留 ACS-20A 单块行为。
pub struct CrossBlockSelectionScope<'a, Message> {
    content: Element<'a, Message>,
}

impl<'a, Message> CrossBlockSelectionScope<'a, Message> {
    pub fn new(content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
        }
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for CrossBlockSelectionScope<'_, Message>
where
    Message: Clone + 'static,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<State>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[self.content.as_widget()]);
    }

    fn size(&self) -> Size<iced::Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<iced::Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        state.sync_owner();
        let vp_rect = rect_from_iced(*viewport);

        match event {
            Event::Window(iced::window::Event::Unfocused) => {
                if state.active || state.dragging || state.drag_start_point.is_some() {
                    state.clear_selection(true);
                    state.drag_start_point = None;
                    state.drag_snapshot.clear();
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                // Ctrl/Cmd+Shift+A: 作用域可见全文全选（绝不拦截普通 Ctrl+A）。
                if modifiers.command()
                    && modifiers.shift()
                    && !modifiers.alt()
                    && matches!(key.as_ref(), Key::Character("a") | Key::Character("A"))
                {
                    let (nodes, max_layer) = collect_surfaces(
                        &mut self.content,
                        &mut tree.children[0],
                        layout,
                        renderer,
                        viewport,
                    );
                    let opts = FilterOptions {
                        active_modal_layer: max_layer,
                        viewport: Some(vp_rect),
                        include_interactive: false,
                        y_tolerance: DEFAULT_Y_TOLERANCE,
                    };
                    let ordered = filter_accessible_surfaces(&nodes, &opts);
                    if let (Some(first), Some(last)) = (ordered.first(), ordered.last()) {
                        let owner_id = state.ensure_owner_id();
                        claim_display_text_owner(owner_id);
                        state.active = true;
                        state.select_all_active = true;
                        state.dragging = false;
                        state.selection = Some(CrossBlockSelection::new(
                            CrossBlockEndpoint::new(first.id, first.content_rev, 0),
                            CrossBlockEndpoint::new(last.id, last.content_rev, last.text.len()),
                        ));
                        state.snapshot_revs =
                            ordered.iter().map(|n| (n.id, n.content_rev)).collect();
                        state.selected_node_rects = ordered
                            .iter()
                            .filter_map(|n| n.effective_visible_rect(Some(vp_rect)).map(rect_to_iced))
                            .collect();
                        shell.capture_event();
                        shell.request_redraw();
                    }
                    return;
                }

                // Ctrl/Cmd+C: 仅当跨块作用域仍为活动所有者时单次写入剪贴板。
                if modifiers.command()
                    && !modifiers.alt()
                    && matches!(key.as_ref(), Key::Character("c") | Key::Character("C"))
                    && state.active
                    && is_active_display_text_owner(state.owner_id)
                {
                    let (nodes, max_layer) = collect_surfaces(
                        &mut self.content,
                        &mut tree.children[0],
                        layout,
                        renderer,
                        viewport,
                    );
                    let opts = FilterOptions {
                        active_modal_layer: max_layer,
                        viewport: Some(vp_rect),
                        include_interactive: false,
                        y_tolerance: DEFAULT_Y_TOLERANCE,
                    };
                    let ordered = filter_accessible_surfaces(&nodes, &opts);
                    let extracted = if state.select_all_active {
                        let current_revs: Vec<(u64, u64)> =
                            ordered.iter().map(|n| (n.id, n.content_rev)).collect();
                        if current_revs == state.snapshot_revs {
                            extract_visible_all_text(&ordered, DEFAULT_Y_TOLERANCE)
                        } else {
                            None
                        }
                    } else if let Some(sel) = state.selection {
                        extract_cross_block_text(&ordered, &sel, DEFAULT_Y_TOLERANCE)
                    } else {
                        None
                    };

                    match extracted {
                        Some(text) => {
                            clipboard.write(iced::advanced::clipboard::Kind::Standard, text);
                        }
                        None => {
                            state.clear_selection(true);
                            shell.request_redraw();
                        }
                    }
                    shell.capture_event();
                    return;
                }

                // 首个 Escape：仅当存在跨块选区时清除并捕获；无选区时放行。
                if matches!(key, Key::Named(key::Named::Escape))
                    && !modifiers.command()
                    && !modifiers.shift()
                    && !modifiers.alt()
                    && state.active
                    && is_active_display_text_owner(state.owner_id)
                {
                    state.clear_selection(true);
                    shell.capture_event();
                    shell.request_redraw();
                    return;
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if state.active {
                    state.clear_selection(true);
                    shell.request_redraw();
                }
                state.drag_start_point = cursor.position();
                state.drag_snapshot.clear();
                // 不捕获按下事件：保留子按钮与单块 SelectableText 原有交互。
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let (Some(start), Some(pos)) = (state.drag_start_point, cursor.position()) {
                    let dist = ((pos.x - start.x).powi(2) + (pos.y - start.y).powi(2)).sqrt();
                    if state.dragging || dist >= CROSS_BLOCK_DRAG_SLOP {
                        if state.drag_snapshot.is_empty() {
                            let (nodes, max_layer) = collect_surfaces(
                                &mut self.content,
                                &mut tree.children[0],
                                layout,
                                renderer,
                                viewport,
                            );
                            state.drag_snapshot = nodes;
                            state.drag_modal_layer = max_layer;
                        }
                        let opts = FilterOptions {
                            active_modal_layer: state.drag_modal_layer,
                            viewport: Some(vp_rect),
                            include_interactive: false,
                            y_tolerance: DEFAULT_Y_TOLERANCE,
                        };
                        let drag_update = {
                            let ordered = filter_accessible_surfaces(&state.drag_snapshot, &opts);
                            let start_hit =
                                hit_surface_at(&ordered, start.x, start.y, Some(vp_rect));
                            let curr_hit = hit_surface_at(&ordered, pos.x, pos.y, Some(vp_rect));
                            match (start_hit, curr_hit) {
                                (Some(s_node), Some(c_node))
                                    if state.dragging || s_node.id != c_node.id =>
                                {
                                    let s_idx = ordered.iter().position(|n| n.id == s_node.id);
                                    let c_idx = ordered.iter().position(|n| n.id == c_node.id);
                                    if let (Some(si), Some(ci)) = (s_idx, c_idx) {
                                        let (anchor, head) = if si <= ci {
                                            (
                                                CrossBlockEndpoint::new(
                                                    s_node.id,
                                                    s_node.content_rev,
                                                    0,
                                                ),
                                                CrossBlockEndpoint::new(
                                                    c_node.id,
                                                    c_node.content_rev,
                                                    c_node.text.len(),
                                                ),
                                            )
                                        } else {
                                            (
                                                CrossBlockEndpoint::new(
                                                    s_node.id,
                                                    s_node.content_rev,
                                                    s_node.text.len(),
                                                ),
                                                CrossBlockEndpoint::new(
                                                    c_node.id,
                                                    c_node.content_rev,
                                                    0,
                                                ),
                                            )
                                        };
                                        let (lo, hi) = if si <= ci { (si, ci) } else { (ci, si) };
                                        let rects: Vec<Rectangle> = ordered[lo..=hi]
                                            .iter()
                                            .filter_map(|n| {
                                                n.effective_visible_rect(Some(vp_rect))
                                                    .map(rect_to_iced)
                                            })
                                            .collect();
                                        Some((CrossBlockSelection::new(anchor, head), rects))
                                    } else {
                                        None
                                    }
                                }
                                _ => None,
                            }
                        };
                        if let Some((selection, rects)) = drag_update {
                            let owner_id = state.ensure_owner_id();
                            claim_display_text_owner(owner_id);
                            state.dragging = true;
                            state.active = true;
                            state.select_all_active = false;
                            state.selection = Some(selection);
                            state.selected_node_rects = rects;
                            shell.capture_event();
                            shell.request_redraw();
                            return;
                        }
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let was_dragging = state.dragging;
                state.dragging = false;
                state.drag_start_point = None;
                state.drag_snapshot.clear();
                if was_dragging {
                    shell.capture_event();
                    shell.request_redraw();
                    return;
                }
            }
            _ => {}
        }

        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        // 若子节点在本次事件中抢占或释放了单块所有权，立即同步清除跨块选区。
        tree.state.downcast_mut::<State>().sync_owner();
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        inherited_style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            inherited_style,
            layout,
            cursor,
            viewport,
        );

        let state = tree.state.downcast_ref::<State>();
        if state.active
            && is_active_display_text_owner(state.owner_id)
            && !state.selected_node_rects.is_empty()
        {
            let highlight = Color::from_rgba(0.23, 0.51, 0.96, 0.28);
            renderer.with_layer(*viewport, |renderer| {
                for &rect in &state.selected_node_rects {
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: rect,
                            ..renderer::Quad::default()
                        },
                        iced::Background::Color(highlight),
                    );
                }
            });
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message> From<CrossBlockSelectionScope<'a, Message>> for Element<'a, Message>
where
    Message: Clone + 'static,
{
    fn from(scope: CrossBlockSelectionScope<'a, Message>) -> Self {
        Self::new(scope)
    }
}
