//! ACS-20B (PLAN-297 T-03): 交互控件与复合表面零误触取字模式 (`TextPickupOverlay`)。
//!
//! 行为契约：
//! - `wrap_display_text_root` 组合 `TextPickupOverlay(CrossBlockSelectionScope(content))`，
//!   作为生产原生宿主（`devtools.rs` / `desktop_host.rs`）的统一根包装；
//! - `Ctrl/Cmd+Shift+X` 切换取字模式（聚焦输入框/编辑器/终端时让位；默认 `auto_exit_on_copy`）；
//! - 取字模式激活期间，**一切** `Event::Mouse` 与 `Event::Touch` 均在此拦截，永不透传给底层
//!   控件或其打开的 `Popover` overlay（通过 `PickupOverlayGuard` 实现零误触与高亮置顶）；
//! - 允许命中并复制 `interactive` 标签文字，但仍无条件排除 `protected`（密码/受限内容）
//!   及非活动模态层背景；
//! - 按 `Escape`、再按 `Ctrl/Cmd+Shift+X`、窗口失焦、外部抢占所有权或（默认）完成复制后
//!   立即退出并完整恢复交互；非指针系统事件（如 `Window::Resized`、`KeyReleased`）继续透传；
//! - 未激活时为零开销透明透传。

use iced::advanced::layout::{self, Layout};
use iced::advanced::mouse;
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Renderer as _, Shell};
use iced::event::Event;
use iced::keyboard::{self, key, Key};
use iced::{Color, Element, Point, Rectangle, Size, Vector};

use super::cross_block_scope::{
    collect_surfaces, has_focused_editable_or_terminal, rect_to_iced, CrossBlockSelectionScope,
    DEFAULT_Y_TOLERANCE,
};
use super::selectable_text::{
    allocate_display_text_owner, claim_display_text_owner, is_active_display_text_owner,
    release_display_text_owner,
};
use super::text_surface::{
    extract_visible_all_text, filter_accessible_surfaces, hit_surface_at, FilterOptions, Rect,
    TextSurfaceNode,
};

#[inline]
fn rect_from_iced(r: Rectangle) -> Rect {
    Rect::new(r.x, r.y, r.width, r.height)
}

/// 统一生产根包装：`TextPickupOverlay(CrossBlockSelectionScope(content))`。
pub fn wrap_display_text_root<'a, Message: Clone + 'static>(
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    TextPickupOverlay::new(CrossBlockSelectionScope::new(content)).into()
}

#[derive(Debug, Default)]
struct State {
    owner_id: u64,
    pickup_active: bool,
    hovered_node: Option<u64>,
    selected_ids: Vec<u64>,
    selected_revs: Vec<(u64, u64)>,
    drag_anchor_id: Option<u64>,
    surfaces: Vec<TextSurfaceNode>,
    active_modal_layer: u16,
}

impl State {
    fn ensure_owner_id(&mut self) -> u64 {
        if self.owner_id == 0 {
            self.owner_id = allocate_display_text_owner();
        }
        self.owner_id
    }

    fn exit_pickup(&mut self) {
        self.pickup_active = false;
        self.hovered_node = None;
        self.selected_ids.clear();
        self.selected_revs.clear();
        self.drag_anchor_id = None;
        self.surfaces.clear();
        self.active_modal_layer = 0;
        if self.owner_id != 0 {
            release_display_text_owner(self.owner_id);
        }
    }

    fn sync_owner(&mut self) {
        if self.pickup_active && !is_active_display_text_owner(self.owner_id) {
            self.exit_pickup();
        }
    }
}

/// 顶层取字模式覆盖层 widget。
pub struct TextPickupOverlay<'a, Message> {
    content: Element<'a, Message>,
    auto_exit_on_copy: bool,
}

impl<'a, Message> TextPickupOverlay<'a, Message> {
    pub fn new(content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
            auto_exit_on_copy: true,
        }
    }

    pub fn auto_exit_on_copy(mut self, enabled: bool) -> Self {
        self.auto_exit_on_copy = enabled;
        self
    }
}

fn draw_pickup_highlights(
    renderer: &mut iced::Renderer,
    viewport: &Rectangle,
    surfaces: &[TextSurfaceNode],
    active_modal_layer: u16,
    hovered_node: Option<u64>,
    selected_ids: &[u64],
    draw_veil_and_bar: bool,
) {
    let vp_rect = rect_from_iced(*viewport);
    let opts = FilterOptions {
        active_modal_layer,
        viewport: Some(vp_rect),
        include_interactive: true,
        y_tolerance: DEFAULT_Y_TOLERANCE,
    };
    let ordered = filter_accessible_surfaces(surfaces, &opts);

    renderer.with_layer(*viewport, |renderer| {
        if draw_veil_and_bar {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: *viewport,
                    ..renderer::Quad::default()
                },
                iced::Background::Color(Color::from_rgba(0.05, 0.08, 0.14, 0.10)),
            );
        }

        for node in ordered {
            let Some(rect) = node.effective_visible_rect(Some(vp_rect)).map(rect_to_iced) else {
                continue;
            };
            let is_selected = selected_ids.contains(&node.id);
            let is_hovered = hovered_node == Some(node.id);
            let (fill, border_color, border_w) = if is_selected {
                (
                    Color::from_rgba(0.23, 0.51, 0.96, 0.32),
                    Color::from_rgba(0.15, 0.39, 0.92, 0.90),
                    1.5,
                )
            } else if is_hovered {
                (
                    Color::from_rgba(0.23, 0.51, 0.96, 0.16),
                    Color::from_rgba(0.23, 0.51, 0.96, 0.70),
                    1.0,
                )
            } else {
                (
                    Color::TRANSPARENT,
                    Color::from_rgba(0.58, 0.64, 0.72, 0.40),
                    1.0,
                )
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds: rect,
                    border: iced::Border {
                        color: border_color,
                        width: border_w,
                        radius: 2.0.into(),
                    },
                    ..renderer::Quad::default()
                },
                iced::Background::Color(fill),
            );
        }

        if draw_veil_and_bar {
            let bar_w = (viewport.width * 0.4).clamp(160.0, 260.0).min(viewport.width);
            let bar_h = 6.0;
            let bar_bounds = Rectangle::new(
                Point::new(viewport.x + (viewport.width - bar_w) * 0.5, viewport.y + 8.0),
                Size::new(bar_w, bar_h),
            );
            renderer.fill_quad(
                renderer::Quad {
                    bounds: bar_bounds,
                    border: iced::Border {
                        color: Color::from_rgba(0.96, 0.62, 0.04, 0.95),
                        width: 1.0,
                        radius: 3.0.into(),
                    },
                    ..renderer::Quad::default()
                },
                iced::Background::Color(Color::from_rgba(0.96, 0.62, 0.04, 0.80)),
            );
        }
    });
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for TextPickupOverlay<'_, Message>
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
                if state.pickup_active {
                    state.exit_pickup();
                    shell.request_redraw();
                }
                // 不捕获失焦事件，继续向下转发。
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                // Ctrl/Cmd+Shift+X: 切换取字模式（进入时若聚焦输入框/编辑器/终端则让位）。
                if modifiers.command()
                    && modifiers.shift()
                    && !modifiers.alt()
                    && matches!(key.as_ref(), Key::Character("x") | Key::Character("X"))
                {
                    if state.pickup_active {
                        state.exit_pickup();
                        shell.capture_event();
                        shell.request_redraw();
                        return;
                    }
                    if !has_focused_editable_or_terminal(
                        &mut self.content,
                        &mut tree.children[0],
                        layout,
                        renderer,
                        viewport,
                    ) {
                        let owner_id = state.ensure_owner_id();
                        claim_display_text_owner(owner_id);
                        let (nodes, active_layer) = collect_surfaces(
                            &mut self.content,
                            &mut tree.children[0],
                            layout,
                            renderer,
                            viewport,
                        );
                        state.surfaces = nodes;
                        state.active_modal_layer = active_layer;
                        state.pickup_active = true;
                        state.hovered_node = None;
                        state.selected_ids.clear();
                        state.selected_revs.clear();
                        state.drag_anchor_id = None;
                        shell.capture_event();
                        shell.request_redraw();
                        return;
                    }
                }

                if state.pickup_active {
                    // Escape: 退出取字模式并恢复底层交互。
                    if matches!(key, Key::Named(key::Named::Escape))
                        && !modifiers.command()
                        && !modifiers.shift()
                        && !modifiers.alt()
                    {
                        state.exit_pickup();
                        shell.capture_event();
                        shell.request_redraw();
                        return;
                    }

                    // Ctrl/Cmd+A 或 Ctrl/Cmd+Shift+A: 选中全部可达非保护表面。
                    if modifiers.command()
                        && !modifiers.alt()
                        && matches!(key.as_ref(), Key::Character("a") | Key::Character("A"))
                    {
                        let (nodes, active_layer) = collect_surfaces(
                            &mut self.content,
                            &mut tree.children[0],
                            layout,
                            renderer,
                            viewport,
                        );
                        state.surfaces = nodes;
                        state.active_modal_layer = active_layer;
                        let opts = FilterOptions {
                            active_modal_layer: state.active_modal_layer,
                            viewport: Some(vp_rect),
                            include_interactive: true,
                            y_tolerance: DEFAULT_Y_TOLERANCE,
                        };
                        let ordered = filter_accessible_surfaces(&state.surfaces, &opts);
                        state.selected_ids = ordered.iter().map(|n| n.id).collect();
                        state.selected_revs =
                            ordered.iter().map(|n| (n.id, n.content_rev)).collect();
                        shell.capture_event();
                        shell.request_redraw();
                        return;
                    }

                    // Ctrl/Cmd+C (不含 Shift，保留终端 Ctrl+Shift+C):
                    // 重新采集并校对修订号与安全标记，单次写入剪贴板。
                    if modifiers.command()
                        && !modifiers.shift()
                        && !modifiers.alt()
                        && matches!(key.as_ref(), Key::Character("c") | Key::Character("C"))
                    {
                        let (nodes, active_layer) = collect_surfaces(
                            &mut self.content,
                            &mut tree.children[0],
                            layout,
                            renderer,
                            viewport,
                        );
                        let opts = FilterOptions {
                            active_modal_layer: active_layer,
                            viewport: Some(vp_rect),
                            include_interactive: true,
                            y_tolerance: DEFAULT_Y_TOLERANCE,
                        };
                        let ordered = filter_accessible_surfaces(&nodes, &opts);
                        let chosen: Vec<&TextSurfaceNode> = ordered
                            .into_iter()
                            .filter(|n| state.selected_ids.contains(&n.id))
                            .collect();
                        let revs_fresh = !state.selected_revs.is_empty()
                            && state.selected_revs.len() == chosen.len()
                            && state.selected_revs.iter().all(|(id, rev)| {
                                chosen.iter().any(|n| n.id == *id && n.content_rev == *rev)
                            });
                        if revs_fresh {
                            if let Some(text) =
                                extract_visible_all_text(&chosen, DEFAULT_Y_TOLERANCE)
                            {
                                clipboard.write(iced::advanced::clipboard::Kind::Standard, text);
                                if self.auto_exit_on_copy {
                                    state.exit_pickup();
                                }
                            }
                        } else {
                            state.selected_ids.clear();
                            state.selected_revs.clear();
                        }
                        shell.capture_event();
                        shell.request_redraw();
                        return;
                    }

                    // 保留终端 / DevTools 的 Ctrl/Cmd+Shift+C 不拦截。
                    if modifiers.command()
                        && modifiers.shift()
                        && !modifiers.alt()
                        && matches!(key.as_ref(), Key::Character("c") | Key::Character("C"))
                    {
                        // fall through uncaptured
                    } else {
                        // 其余按键按下在取字模式下吞掉，避免误触发快捷键。
                        shell.capture_event();
                        return;
                    }
                }
            }
            Event::Mouse(mouse_event) if state.pickup_active => {
                // 取字模式下永不向底层转发任何鼠标事件（零误触）。
                match mouse_event {
                    mouse::Event::CursorMoved { .. } => {
                        if state.surfaces.is_empty() {
                            let (nodes, active_layer) = collect_surfaces(
                                &mut self.content,
                                &mut tree.children[0],
                                layout,
                                renderer,
                                viewport,
                            );
                            state.surfaces = nodes;
                            state.active_modal_layer = active_layer;
                        }
                        let opts = FilterOptions {
                            active_modal_layer: state.active_modal_layer,
                            viewport: Some(vp_rect),
                            include_interactive: true,
                            y_tolerance: DEFAULT_Y_TOLERANCE,
                        };
                        let ordered = filter_accessible_surfaces(&state.surfaces, &opts);
                        let hit = cursor
                            .position()
                            .and_then(|p| hit_surface_at(&ordered, p.x, p.y, Some(vp_rect)));
                        state.hovered_node = hit.map(|n| n.id);
                        if let (Some(anchor_id), Some(curr)) = (state.drag_anchor_id, hit) {
                            if let (Some(ai), Some(ci)) = (
                                ordered.iter().position(|n| n.id == anchor_id),
                                ordered.iter().position(|n| n.id == curr.id),
                            ) {
                                let (lo, hi) = if ai <= ci { (ai, ci) } else { (ci, ai) };
                                state.selected_ids =
                                    ordered[lo..=hi].iter().map(|n| n.id).collect();
                                state.selected_revs = ordered[lo..=hi]
                                    .iter()
                                    .map(|n| (n.id, n.content_rev))
                                    .collect();
                            }
                        }
                    }
                    mouse::Event::ButtonPressed(mouse::Button::Left) => {
                        let (nodes, active_layer) = collect_surfaces(
                            &mut self.content,
                            &mut tree.children[0],
                            layout,
                            renderer,
                            viewport,
                        );
                        state.surfaces = nodes;
                        state.active_modal_layer = active_layer;
                        let opts = FilterOptions {
                            active_modal_layer: state.active_modal_layer,
                            viewport: Some(vp_rect),
                            include_interactive: true,
                            y_tolerance: DEFAULT_Y_TOLERANCE,
                        };
                        let ordered = filter_accessible_surfaces(&state.surfaces, &opts);
                        if let Some(hit) = cursor
                            .position()
                            .and_then(|p| hit_surface_at(&ordered, p.x, p.y, Some(vp_rect)))
                        {
                            state.drag_anchor_id = Some(hit.id);
                            state.selected_ids = vec![hit.id];
                            state.selected_revs = vec![(hit.id, hit.content_rev)];
                        } else {
                            state.drag_anchor_id = None;
                            state.selected_ids.clear();
                            state.selected_revs.clear();
                        }
                    }
                    mouse::Event::ButtonReleased(mouse::Button::Left) => {
                        state.drag_anchor_id = None;
                    }
                    _ => {}
                }
                shell.capture_event();
                shell.request_redraw();
                return;
            }
            Event::Touch(_) if state.pickup_active => {
                // 取字模式下拦截所有触控事件（零误触）。
                shell.capture_event();
                return;
            }
            _ => {}
        }

        // 未激活取字模式，或激活期间的非指针系统事件（Window::Resized / KeyReleased / ModifiersChanged 等）：
        // 继续透传给子树，避免卡键或尺寸脱同步。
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
        let state = tree.state.downcast_ref::<State>();
        if state.pickup_active && is_active_display_text_owner(state.owner_id) {
            return if state.hovered_node.is_some() {
                mouse::Interaction::Text
            } else {
                mouse::Interaction::Crosshair
            };
        }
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
        if !state.pickup_active || !is_active_display_text_owner(state.owner_id) {
            return;
        }

        draw_pickup_highlights(
            renderer,
            viewport,
            &state.surfaces,
            state.active_modal_layer,
            state.hovered_node,
            &state.selected_ids,
            true,
        );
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
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let Tree { state, children, .. } = tree;
        let pickup_state = state.downcast_ref::<State>();
        let inner = self.content.as_widget_mut().overlay(
            &mut children[0],
            layout,
            renderer,
            viewport,
            translation,
        )?;
        if pickup_state.pickup_active && is_active_display_text_owner(pickup_state.owner_id) {
            Some(overlay::Element::new(Box::new(PickupOverlayGuard {
                inner,
                viewport: *viewport,
                surfaces: pickup_state.surfaces.clone(),
                active_modal_layer: pickup_state.active_modal_layer,
                hovered_node: pickup_state.hovered_node,
                selected_ids: pickup_state.selected_ids.clone(),
            })))
        } else {
            Some(inner)
        }
    }
}

/// PLAN-297 (F-02): 当取字模式激活时包住底层打开的 `Popover` / `ContextMenu` overlay，
/// 阻断鼠标/触控/按键按下直接落到底层 overlay（不调用 `shell.capture_event()`，
/// 从而让事件落回 `TextPickupOverlay::update` 统一命中与复制），并把高亮绘在 overlay 之上。
struct PickupOverlayGuard<'a, Message> {
    inner: overlay::Element<'a, Message, iced::Theme, iced::Renderer>,
    viewport: Rectangle,
    surfaces: Vec<TextSurfaceNode>,
    active_modal_layer: u16,
    hovered_node: Option<u64>,
    selected_ids: Vec<u64>,
}

impl<Message: Clone + 'static> overlay::Overlay<Message, iced::Theme, iced::Renderer>
    for PickupOverlayGuard<'_, Message>
{
    fn layout(&mut self, renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        self.inner.as_overlay_mut().layout(renderer, bounds)
    }

    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.inner
            .as_overlay()
            .draw(renderer, theme, style, layout, cursor);
        draw_pickup_highlights(
            renderer,
            &self.viewport,
            &self.surfaces,
            self.active_modal_layer,
            self.hovered_node,
            &self.selected_ids,
            false,
        );
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        // 指针/触控/按键按下绝不转发给底层 overlay，也不捕获，以便落回 TextPickupOverlay。
        if matches!(
            event,
            Event::Mouse(_)
                | Event::Touch(_)
                | Event::Keyboard(keyboard::Event::KeyPressed { .. })
        ) {
            return;
        }
        self.inner
            .as_overlay_mut()
            .update(event, layout, cursor, renderer, clipboard, shell);
    }

    fn mouse_interaction(
        &self,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if self.hovered_node.is_some() {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::Crosshair
        }
    }

    fn operate(
        &mut self,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.inner
            .as_overlay_mut()
            .operate(layout, renderer, operation);
    }

    fn overlay<'b>(
        &'b mut self,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let nested = self.inner.as_overlay_mut().overlay(layout, renderer)?;
        Some(overlay::Element::new(Box::new(PickupOverlayGuard {
            inner: nested,
            viewport: self.viewport,
            surfaces: self.surfaces.clone(),
            active_modal_layer: self.active_modal_layer,
            hovered_node: self.hovered_node,
            selected_ids: self.selected_ids.clone(),
        })))
    }

    fn index(&self) -> f32 {
        self.inner.as_overlay().index()
    }
}

impl<'a, Message> From<TextPickupOverlay<'a, Message>> for Element<'a, Message>
where
    Message: Clone + 'static,
{
    fn from(overlay: TextPickupOverlay<'a, Message>) -> Self {
        Self::new(overlay)
    }
}
