//! Plan 481: SelectableText —— `iced::widget::text` 的可选/可复制变体。
//!
//! 架构（T3 spike 定案,见 plan §架构方案）:
//! - **绘制路径与 `text` 逐像素一致**:layout/draw 直接复用
//!   `iced::advanced::widget::text::{layout, draw}`(Plain paragraph 同参
//!   测量/绘制),高亮 quad 先画、文本后画(文本在上)。
//! - **命中测试走 `Paragraph::buffer()`**:`iced::advanced::graphics::text::
//!   Paragraph`(iced_graphics)公开 `.buffer() -> &cosmic_text::Buffer`,无需
//!   自持 Buffer——hit(point) 得 (逻辑行, 行内字节偏移),经 line_starts 表
//!   换算全局字节偏移,喂给 `super::selection` 状态机;选区矩形按
//!   `layout_runs()` 逐 run 钳制 + `index_x` glyph 步进累积
//!   (code_editor core/render.rs §选区 quads 同型先例)。
//! - 选区为 widget 本地状态(G2):不进 DesktopSession/WmState。
//!
//! v1 手势集(步骤 5 接线):拖选、双击选词、Ctrl+C 复制、Esc/单击清除。

use iced::advanced::graphics::text::Paragraph as GraphicsParagraph;
use iced::advanced::text::paragraph::{Paragraph as _, Plain};
use iced::advanced::text::{Alignment, LineHeight, Shaping, Wrapping};
use iced::advanced::widget::text::{self as text_widget, Format};
use iced::advanced::widget::tree::{self, Tag, Tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget};
use iced::alignment::{self};
use iced::event::Event;
use iced::keyboard::{self, key, Key};
use iced::mouse;
use iced::{Color, Element, Font, Length, Pixels, Point, Rectangle, Size, Theme};

use super::selection::Selection;

/// 双击判定窗口(与主流编辑器一致的 500ms)。
const DOUBLE_CLICK_WINDOW: std::time::Duration = std::time::Duration::from_millis(500);
/// 双击判定位移阈值(逻辑像素):超过视为重新按下。
const DOUBLE_CLICK_SLOP: f32 = 4.0;
/// PLAN-293: 右键上下文菜单几何常量（与 Rich 菜单同参）。
const MENU_WIDTH: f32 = 128.0;
const MENU_ITEM_HEIGHT: f32 = 28.0;
const MENU_PADDING: f32 = 4.0;
const MENU_HEIGHT: f32 = MENU_PADDING * 2.0 + MENU_ITEM_HEIGHT * 2.0;

fn menu_item_rects(bounds: Rectangle) -> (Rectangle, Rectangle) {
    let inner_w = (bounds.width - MENU_PADDING * 2.0).max(0.0);
    let copy_rect = Rectangle::new(
        Point::new(bounds.x + MENU_PADDING, bounds.y + MENU_PADDING),
        Size::new(inner_w, MENU_ITEM_HEIGHT),
    );
    let select_all_rect = Rectangle::new(
        Point::new(
            bounds.x + MENU_PADDING,
            bounds.y + MENU_PADDING + MENU_ITEM_HEIGHT,
        ),
        Size::new(inner_w, MENU_ITEM_HEIGHT),
    );
    (copy_rect, select_all_rect)
}

// PLAN-293 §5.2: 与 `iced_widget::text::rich` 和 `TextInput` 共用同一份单窗口活动所有者原子，
// 保证任意时刻全窗最多只有一个 `SelectableText` 或 `Rich` 持有活动显示文字选区，
// 且输入框获焦时立即清空显示文字选区。
pub use iced::widget::text::{
    allocate_display_text_owner, claim_display_text_owner, clear_active_display_text_selection,
    is_active_display_text_owner, release_display_text_owner,
};

/// 可选文本 widget。参数面与 `iced::widget::Text` 对齐(渲染面子集:
/// size/font/color/width/height/align/line_height/shaping/wrapping)。
#[derive(Debug, Clone)]
pub struct SelectableText {
    content: String,
    format: Format<Font>,
    color: Option<Color>,
    /// PLAN-293 V-03: 可选稳定实例身份；同位置同文换实例时也作废旧选区。
    instance_id: Option<u64>,
    /// PLAN-293 §5.2: 保护策略（密码/受限内容），优先级高于显式 selectable: true。
    protected: bool,
}

impl SelectableText {
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            format: Format::default(),
            color: None,
            instance_id: None,
            protected: false,
        }
    }

    pub fn instance_id(mut self, id: u64) -> Self {
        self.instance_id = Some(id);
        self
    }

    pub fn protected(mut self, protected: bool) -> Self {
        self.protected = protected;
        self
    }

    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.format.size = Some(size.into());
        self
    }

    pub fn font(mut self, font: impl Into<Font>) -> Self {
        self.format.font = Some(font.into());
        self
    }

    pub fn color(mut self, color: impl Into<Color>) -> Self {
        self.color = Some(color.into());
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.format.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.format.height = height.into();
        self
    }

    pub fn align_x(mut self, align: impl Into<Alignment>) -> Self {
        self.format.align_x = align.into();
        self
    }

    pub fn align_y(mut self, align: alignment::Vertical) -> Self {
        self.format.align_y = align;
        self
    }

    pub fn line_height(mut self, line_height: impl Into<LineHeight>) -> Self {
        self.format.line_height = line_height.into();
        self
    }

    pub fn shaping(mut self, shaping: Shaping) -> Self {
        self.format.shaping = shaping;
        self
    }

    pub fn wrapping(mut self, wrapping: Wrapping) -> Self {
        self.format.wrapping = wrapping;
        self
    }

    // -------------------------------------------------------------------
    // 手势集(v1):拖选 / 双击选词 / 单击清除 / Ctrl+C 复制 / Esc 清除。
    // 独立于 iced 事件流的纯处理函数(单测直接驱动),update 只做坐标
    // 换算与捕获状态上报。
    // -------------------------------------------------------------------

    /// 段落局部坐标命中 → 全局字节偏移。
    fn hit_at(state: &State, para_local: Point) -> usize {
        hit_global(
            state.paragraph.raw().buffer(),
            &state.line_starts,
            para_local,
        )
    }

    /// 鼠标手势。`cursor_pos` = 窗口坐标系下的光标位置（与 `bounds`/`anchor` 同系，
    /// PLAN-293 V-02 修正此前在 update + handle_mouse 重复扣减 `bounds.x/y` 的缺陷）；
    /// `anchor` = 段落绘制锚点（窗口坐标系，`cursor_pos - anchor` 即段落局部坐标）；
    /// `bounds` = widget 界（窗口坐标系）。返回是否捕获。
    fn handle_mouse(
        &self,
        state: &mut State,
        event: &mouse::Event,
        cursor_pos: Option<Point>,
        anchor: Point,
        bounds: Rectangle,
    ) -> bool {
        state.sync_content(&self.content, self.instance_id, self.protected);
        if self.protected {
            return false;
        }
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                state.context_menu = None;
                let Some(p) = cursor_pos.filter(|p| bounds.contains(*p)) else {
                    if state.active || !state.selection.is_empty() || state.dragging {
                        state.invalidate_selection(true);
                    }
                    return false;
                };
                let para = Point::new(p.x - anchor.x, p.y - anchor.y);
                let g = Self::hit_at(state, para).min(self.content.len());
                claim_display_text_owner(state.owner_id);
                state.active = true;
                // 双击判定:窗口内 + 近位点。
                let now = std::time::Instant::now();
                let is_double = state
                    .last_click
                    .map(|(t, lp)| {
                        now.duration_since(t) <= DOUBLE_CLICK_WINDOW
                            && (lp.x - p.x).abs() < DOUBLE_CLICK_SLOP
                            && (lp.y - p.y).abs() < DOUBLE_CLICK_SLOP
                    })
                    .unwrap_or(false);
                if is_double {
                    state.selection.select_word(&self.content, g);
                } else {
                    // 按下即锚定(单击不拖 → anchor==head 自然清空)。
                    state.selection.anchor = g;
                    state.selection.head = g;
                }
                state.selection_rev = state.content_rev;
                state.dragging = true;
                state.last_click = Some((now, p));
                true
            }
            // CursorMoved inside a scrolled Scrollable: Iced translates `cursor`
            // into content space while leaving `event` in window coordinates
            // (matching iced_widget::slider and text_editor). Prefer `cursor_pos`
            // (from `cursor.land().position()`), falling back to `*position` only
            // when a synthetic caller omits cursor position.
            mouse::Event::CursorMoved { position } => {
                if !state.dragging {
                    return false;
                }
                if !state.active || !is_active_display_text_owner(state.owner_id) {
                    state.invalidate_selection(true);
                    return false;
                }
                let p = cursor_pos.unwrap_or(*position);
                let para = Point::new(p.x - anchor.x, p.y - anchor.y);
                let g = Self::hit_at(state, para).min(self.content.len());
                state.selection.extend_to(g);
                state.selection_rev = state.content_rev;
                true
            }
            mouse::Event::ButtonPressed(mouse::Button::Right) => {
                let Some(p) = cursor_pos.filter(|p| bounds.contains(*p)) else {
                    state.context_menu = None;
                    return false;
                };
                claim_display_text_owner(state.owner_id);
                state.active = true;
                state.dragging = false;
                if !state.selection.is_empty()
                    && (state.selection_rev != state.content_rev
                        || state.last_content != self.content
                        || state.last_instance_id != self.instance_id
                        || state.selection.selected_text_checked(&self.content).is_none())
                {
                    state.selection.clear();
                }
                state.context_menu = Some(p);
                true
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                if state.dragging {
                    state.dragging = false;
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    /// 供右键菜单与键盘快捷键共用的「全选当前块」入口（PLAN-293 §5.2）。
    pub fn apply_context_select_all(&self, state: &mut State) -> bool {
        state.sync_content(&self.content, self.instance_id, self.protected);
        if self.protected || self.content.is_empty() {
            return false;
        }
        claim_display_text_owner(state.owner_id);
        state.active = true;
        state.selection.select_all(&self.content);
        state.selection_rev = state.content_rev;
        true
    }

    /// 供右键菜单与 Ctrl/Cmd+C 共用的「复制当前选区」入口（PLAN-293 §5.2）。
    /// 复制前再次核对所有权、内容修订、原文与 UTF-8 边界；任何校验失败零写入。
    pub fn apply_context_copy(&self, state: &mut State, clipboard: &mut dyn Clipboard) -> bool {
        state.sync_content(&self.content, self.instance_id, self.protected);
        if self.protected
            || !state.active
            || !is_active_display_text_owner(state.owner_id)
            || state.selection.is_empty()
            || state.selection_rev != state.content_rev
            || state.last_content != self.content
        {
            return false;
        }
        if let Some(slice) = state.selection.selected_text_checked(&self.content) {
            clipboard.write(iced::advanced::clipboard::Kind::Standard, slice.to_owned());
            true
        } else {
            state.invalidate_selection(false);
            false
        }
    }

    /// 键盘手势（PLAN-293 §5.2）:
    /// - Ctrl/Cmd+A：当前块为活动目标时全选当前块（捕获）；
    /// - Ctrl/Cmd+C：当前块有有效非空选区时写一次剪贴板（捕获）；
    /// - Shift+方向键/Home/End：活动目标内按字素簇边界扩选（捕获）；
    /// - Esc：有选区时首个 Esc 仅清选区并捕获；无选区时不捕获，交还弹层/全局流。
    fn handle_keyboard(
        &self,
        state: &mut State,
        event: &keyboard::Event,
        clipboard: &mut dyn Clipboard,
    ) -> bool {
        state.sync_content(&self.content, self.instance_id, self.protected);
        if self.protected {
            return false;
        }
        match event {
            keyboard::Event::KeyPressed {
                key: Key::Character(c),
                modifiers,
                ..
            } if c.as_str().eq_ignore_ascii_case("a")
                && (modifiers.command() || modifiers.control())
                && !modifiers.alt()
                && !modifiers.shift()
                && state.active
                && is_active_display_text_owner(state.owner_id)
                && !self.content.is_empty() =>
            {
                state.selection.select_all(&self.content);
                state.selection_rev = state.content_rev;
                true
            }
            keyboard::Event::KeyPressed {
                key: Key::Character(c),
                modifiers,
                ..
            } if c.as_str().eq_ignore_ascii_case("c")
                && (modifiers.command() || modifiers.control())
                && !modifiers.alt()
                && !modifiers.shift() =>
            {
                self.apply_context_copy(state, clipboard)
            }
            keyboard::Event::KeyPressed {
                key: Key::Named(key::Named::Escape),
                ..
            } if !state.selection.is_empty() => {
                state.selection.clear();
                true
            }
            keyboard::Event::KeyPressed {
                key: Key::Named(named),
                modifiers,
                ..
            } if modifiers.shift()
                && !modifiers.control()
                && !modifiers.command()
                && !modifiers.alt()
                && state.active
                && is_active_display_text_owner(state.owner_id)
                && !self.content.is_empty() =>
            {
                match named {
                    key::Named::ArrowLeft => {
                        state.selection.extend_prev(&self.content);
                        state.selection_rev = state.content_rev;
                        true
                    }
                    key::Named::ArrowRight => {
                        state.selection.extend_next(&self.content);
                        state.selection_rev = state.content_rev;
                        true
                    }
                    key::Named::Home => {
                        state.selection.extend_home();
                        state.selection_rev = state.content_rev;
                        true
                    }
                    key::Named::End => {
                        state.selection.extend_end(&self.content);
                        state.selection_rev = state.content_rev;
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }
}

/// Widget 本地状态(进 iced widget Tree,G2:不进桌面会话)。
#[derive(Debug)]
pub struct State {
    /// 单窗口唯一活动所有者 ID（PLAN-293 §5.2）。
    pub owner_id: u64,
    /// 当前块是否为活动文字选择目标。
    pub active: bool,
    /// 绘制 + 命中共用的 Plain paragraph(与 `text` widget 同型同参)。
    pub paragraph: Plain<GraphicsParagraph>,
    /// 选区状态机(全局字节偏移)。
    pub selection: Selection,
    /// 内容修订号（原文或实例变化时递增，纯重排不变）。
    pub content_rev: u64,
    /// 建立当前选区时的内容修订号（与 `content_rev` 不等即视为过期）。
    pub selection_rev: u64,
    /// 逻辑行首的字节偏移表(cosmic 按 \n/\r\n/\r 切行、行文本不含结尾符)。
    pub line_starts: Vec<usize>,
    /// 上次 shaping 的内容(layout/update 变化则清选区并重算 line_starts)。
    pub last_content: String,
    /// 上次绑定的实例身份（同位置同文换实例时失效旧选区）。
    pub last_instance_id: Option<u64>,
    /// 拖选中(ButtonPressed 置位、ButtonReleased 复位)。
    pub dragging: bool,
    /// 上次单击的(时刻, 窗口坐标)——双击判定。
    pub last_click: Option<(std::time::Instant, Point)>,
    /// PLAN-293: 右键上下文菜单打开位置（widget 局部窗口坐标）。
    pub context_menu: Option<Point>,
}

impl State {
    /// 清理选区、拖动和双击状态；`deactivate` 为真时同步放弃活动目标。
    pub fn invalidate_selection(&mut self, deactivate: bool) {
        self.selection.clear();
        self.dragging = false;
        self.last_click = None;
        self.context_menu = None;
        if deactivate {
            self.active = false;
            release_display_text_owner(self.owner_id);
        }
    }

    /// 同步内容与实例身份：原文改变、实例改变或开启保护策略时立即撤销旧选区与拖动态；
    /// 若另一显示文字目标已抢占窗口唯一所有权，同步清本块选区。
    /// 原文与实例均未变（纯重排/尺寸变化）时保留选区与修订号。
    pub fn sync_content(&mut self, content: &str, instance_id: Option<u64>, protected: bool) {
        let content_changed = self.last_content != content;
        let instance_changed = self.last_instance_id != instance_id;
        if protected {
            if self.active || !self.selection.is_empty() || self.dragging {
                self.invalidate_selection(true);
            }
            if content_changed {
                self.line_starts = line_starts(content);
                self.last_content.clear();
                self.last_content.push_str(content);
                self.content_rev = self.content_rev.wrapping_add(1);
            }
            self.last_instance_id = instance_id;
            return;
        }
        if content_changed || instance_changed {
            self.line_starts = line_starts(content);
            self.last_content.clear();
            self.last_content.push_str(content);
            self.last_instance_id = instance_id;
            self.content_rev = self.content_rev.wrapping_add(1);
            self.invalidate_selection(instance_changed);
        }
        if self.active && !is_active_display_text_owner(self.owner_id) {
            self.invalidate_selection(true);
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            owner_id: allocate_display_text_owner(),
            active: false,
            paragraph: Plain::default(),
            selection: Selection::new(),
            content_rev: 0,
            selection_rev: 0,
            line_starts: vec![0],
            last_content: String::new(),
            last_instance_id: None,
            dragging: false,
            last_click: None,
            context_menu: None,
        }
    }
}

impl SelectableText {
    fn dispatch_update<Message>(
        &self,
        state: &mut State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let before = (state.active, state.selection, state.dragging, state.context_menu.is_some());
        state.sync_content(&self.content, self.instance_id, self.protected);

        let anchor = {
            let paragraph = state.paragraph.raw();
            bounds.anchor(
                paragraph.min_bounds(),
                paragraph.align_x(),
                paragraph.align_y(),
            )
        };

        let captured = match event {
            Event::Mouse(mouse_event) => {
                let cursor_pos = match mouse_event {
                    mouse::Event::CursorMoved { .. } => cursor.land().position(),
                    _ => cursor.position(),
                };
                self.handle_mouse(state, mouse_event, cursor_pos, anchor, bounds)
            }
            Event::Keyboard(kb_event) => self.handle_keyboard(state, kb_event, clipboard),
            Event::Window(iced::window::Event::Unfocused) => {
                if state.active
                    || !state.selection.is_empty()
                    || state.dragging
                    || state.context_menu.is_some()
                {
                    state.invalidate_selection(true);
                }
                false
            }
            _ => false,
        };
        let after = (state.active, state.selection, state.dragging, state.context_menu.is_some());
        if captured || after != before {
            shell.request_redraw();
        }
        if captured {
            shell.capture_event();
        }
    }
}

impl<Message> Widget<Message, Theme, iced::Renderer> for SelectableText
where
    Message: 'static + Clone,
{
    fn tag(&self) -> Tag {
        Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let mut directive = super::cross_block_scope::SurfaceDirective::SelectableText {
            owner_id: state.owner_id,
            instance_id: self.instance_id,
            content_rev: state.content_rev,
            protected: self.protected,
            text: self.content.clone(),
        };
        operation.custom(None, layout.bounds(), &mut directive);
        operation.text(None, layout.bounds(), &self.content);
    }

    fn size(&self) -> Size<Length> {
        Size {
            width: self.format.width,
            height: self.format.height,
        }
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        let state = tree.state.downcast_mut::<State>();
        state.sync_content(&self.content, self.instance_id, self.protected);
        text_widget::layout(
            &mut state.paragraph,
            renderer,
            limits,
            &self.content,
            self.format,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &Theme,
        defaults: &iced::advanced::renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let paragraph = state.paragraph.raw();
        let anchor = bounds.anchor(
            paragraph.min_bounds(),
            paragraph.align_x(),
            paragraph.align_y(),
        );

        // 1) 选区高亮(先画,文本覆盖其上)——仅当所有权、修订与原文全部有效时绘制。
        if !self.protected
            && state.active
            && is_active_display_text_owner(state.owner_id)
            && !state.selection.is_empty()
            && state.selection_rev == state.content_rev
            && state.last_content == self.content
            && state.last_instance_id == self.instance_id
        {
            let color = selection_color();
            for rect in selection_rects(
                paragraph.buffer(),
                &state.selection,
                &state.line_starts,
                anchor,
            ) {
                renderer.fill_quad(
                    iced::advanced::renderer::Quad {
                        bounds: rect,
                        ..iced::advanced::renderer::Quad::default()
                    },
                    iced::Background::Color(color),
                );
            }
        }

        // 2) 文本本体 —— 与 `text` widget 完全同参同路径。
        text_widget::draw(
            renderer,
            defaults,
            bounds,
            paragraph,
            text_widget::Style { color: self.color },
            viewport,
        );
    }

    /// PLAN-293 手势集接线：窗口坐标系单次命中、单窗口唯一活动目标、
    /// Ctrl/Cmd+A 限当前块、Ctrl/Cmd+C 校验修订后单次复制、首个 Esc 仅清选区并捕获、
    /// 窗口失焦清选区。
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_mut::<State>();
        self.dispatch_update(state, event, bounds, cursor, clipboard, shell);
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if !self.protected && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::default()
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        _layout: Layout<'b>,
        _renderer: &iced::Renderer,
        _viewport: &Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, Theme, iced::Renderer>> {
        if self.protected {
            return None;
        }
        let state = tree.state.downcast_mut::<State>();
        let pos = state.context_menu?;
        Some(iced::advanced::overlay::Element::new(Box::new(
            ContextMenuOverlay {
                state,
                content: &self.content,
                instance_id: self.instance_id,
                protected: self.protected,
                position: pos + translation,
                _msg: std::marker::PhantomData,
            },
        )))
    }
}

impl<'a, Message> From<SelectableText> for Element<'a, Message, Theme, iced::Renderer>
where
    Message: 'static + Clone,
{
    fn from(widget: SelectableText) -> Self {
        Element::new(widget)
    }
}

struct ContextMenuOverlay<'a, Message> {
    state: &'a mut State,
    content: &'a str,
    instance_id: Option<u64>,
    protected: bool,
    position: Point,
    _msg: std::marker::PhantomData<fn() -> Message>,
}

impl<Message> ContextMenuOverlay<'_, Message> {
    fn can_copy(&self) -> bool {
        !self.protected
            && self.state.active
            && is_active_display_text_owner(self.state.owner_id)
            && !self.state.selection.is_empty()
            && self.state.selection_rev == self.state.content_rev
            && self.state.last_content == self.content
            && self.state.last_instance_id == self.instance_id
            && self.state.selection.selected_text_checked(self.content).is_some()
    }
}

impl<Message: Clone> iced::advanced::overlay::Overlay<Message, Theme, iced::Renderer>
    for ContextMenuOverlay<'_, Message>
{
    fn layout(&mut self, _renderer: &iced::Renderer, bounds: Size) -> iced::advanced::layout::Node {
        let max_x = (bounds.width - MENU_WIDTH).max(0.0);
        let max_y = (bounds.height - MENU_HEIGHT).max(0.0);
        let pos = Point::new(
            self.position.x.clamp(0.0, max_x),
            self.position.y.clamp(0.0, max_y),
        );
        iced::advanced::layout::Node::new(Size::new(MENU_WIDTH, MENU_HEIGHT)).move_to(pos)
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let bounds = layout.bounds();
        let (copy_rect, select_all_rect) = menu_item_rects(bounds);
        match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(key::Named::Escape),
                ..
            }) => {
                self.state.context_menu = None;
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position() {
                    if copy_rect.contains(p) {
                        if self.can_copy() {
                            if let Some(slice) =
                                self.state.selection.selected_text_checked(self.content)
                            {
                                clipboard.write(
                                    iced::advanced::clipboard::Kind::Standard,
                                    slice.to_owned(),
                                );
                            }
                        }
                        self.state.context_menu = None;
                        shell.capture_event();
                        shell.request_redraw();
                        return;
                    }
                    if select_all_rect.contains(p) {
                        if !self.protected && !self.content.is_empty() {
                            claim_display_text_owner(self.state.owner_id);
                            self.state.active = true;
                            self.state.selection.select_all(self.content);
                            self.state.selection_rev = self.state.content_rev;
                        }
                        self.state.context_menu = None;
                        shell.capture_event();
                        shell.request_redraw();
                        return;
                    }
                }
                self.state.context_menu = None;
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                self.state.context_menu = None;
                shell.capture_event();
                shell.request_redraw();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let bounds = layout.bounds();
        let (copy_rect, select_all_rect) = menu_item_rects(bounds);
        if let Some(p) = cursor.position() {
            if (copy_rect.contains(p) && self.can_copy())
                || (select_all_rect.contains(p) && !self.protected && !self.content.is_empty())
            {
                return mouse::Interaction::Pointer;
            }
        }
        mouse::Interaction::default()
    }

    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        _defaults: &iced::advanced::renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        use iced::advanced::text::Renderer as _;

        let bounds = layout.bounds();
        let palette = theme.extended_palette();
        let bg = palette.background.base.color;
        let border_color = palette.background.strong.color;
        let hover_bg = palette.primary.weak.color;
        let fg = palette.background.base.text;
        let disabled_fg = Color { a: 0.45, ..fg };

        renderer.fill_quad(
            iced::advanced::renderer::Quad {
                bounds,
                border: iced::Border {
                    color: border_color,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                shadow: iced::Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.25),
                    offset: iced::Vector::new(0.0, 4.0),
                    blur_radius: 12.0,
                },
                ..iced::advanced::renderer::Quad::default()
            },
            iced::Background::Color(bg),
        );

        let (copy_rect, select_all_rect) = menu_item_rects(bounds);
        let can_copy = self.can_copy();
        let can_select_all = !self.protected && !self.content.is_empty();
        for (rect, label, enabled) in [
            (copy_rect, "Copy", can_copy),
            (select_all_rect, "Select All", can_select_all),
        ] {
            if enabled && cursor.is_over(rect) {
                renderer.fill_quad(
                    iced::advanced::renderer::Quad {
                        bounds: rect,
                        border: iced::Border {
                            radius: 4.0.into(),
                            ..iced::Border::default()
                        },
                        ..iced::advanced::renderer::Quad::default()
                    },
                    iced::Background::Color(hover_bg),
                );
            }
            renderer.fill_text(
                iced::advanced::text::Text {
                    content: label.to_owned(),
                    bounds: Size::new((rect.width - 16.0).max(0.0), rect.height),
                    size: Pixels(13.0),
                    line_height: LineHeight::default(),
                    font: Font::DEFAULT,
                    align_x: Alignment::Left,
                    align_y: alignment::Vertical::Center,
                    shaping: Shaping::Basic,
                    wrapping: Wrapping::None,
                },
                Point::new(rect.x + 8.0, rect.center_y()),
                if enabled { fg } else { disabled_fg },
                bounds,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 纯逻辑:全局字节偏移 ↔ (逻辑行, 行内偏移) ↔ 选区矩形
// ---------------------------------------------------------------------------

/// 逻辑行首字节偏移表。与 cosmic `Buffer::set_text` 的 LineIter 切分一致:
/// 按 `\n` / `\r\n` / `\r` 分行,行文本不含结尾符;结尾符本身归属前行。
pub fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0usize];
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                starts.push(i + 1);
                i += 1;
            }
            b'\r' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    starts.push(i + 2);
                    i += 2;
                } else {
                    starts.push(i + 1);
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    starts
}

/// (逻辑行, 行内字节偏移) → 全局字节偏移。
pub fn global_offset(line_starts: &[usize], line: usize, index: usize) -> usize {
    line_starts
        .get(line)
        .map(|&s| s + index)
        .unwrap_or_else(|| line_starts.last().copied().unwrap_or(0))
}

/// 全局字节偏移 → (逻辑行, 行内字节偏移)。
pub fn line_index(line_starts: &[usize], global: usize) -> (usize, usize) {
    match line_starts.binary_search(&global) {
        Ok(line) => (line, 0),
        Err(next) => {
            let line = next.saturating_sub(1);
            (line, global - line_starts[line])
        }
    }
}

/// cosmic 光标命中 → 全局字节偏移(无命中/空文本 → 0)。
pub fn hit_global(buffer: &cosmic_text::Buffer, line_starts: &[usize], local: Point) -> usize {
    buffer
        .hit(local.x, local.y)
        .map(|c| global_offset(line_starts, c.line, c.index))
        .unwrap_or(0)
}

/// 字节索引 → run 内 x 偏移(glyph 步进累积,簇内插值;
/// code_editor core/render.rs `index_x` 同型)。
fn index_x(run: &cosmic_text::LayoutRun, index: usize) -> Option<f32> {
    let mut prev_end = 0.0f32;
    for glyph in run.glyphs {
        if index < glyph.start {
            return Some(prev_end);
        }
        if index <= glyph.end {
            let cluster = &run.text[glyph.start..glyph.end];
            let total = cluster.chars().count().max(1) as f32;
            let before = run.text[glyph.start..index.min(glyph.end)].chars().count() as f32;
            return Some(glyph.x + (glyph.w / total) * before);
        }
        prev_end = glyph.x + glyph.w;
    }
    Some(prev_end)
}

/// 选区矩形(widget 坐标;anchor = 段落绘制锚点)。逐 layout run 钳制
/// 起止(跨行/软换行正确;code_editor 选区 quads 同型)。
pub fn selection_rects(
    buffer: &cosmic_text::Buffer,
    sel: &Selection,
    starts: &[usize],
    anchor: Point,
) -> Vec<Rectangle> {
    let mut out = Vec::new();
    if sel.is_empty() {
        return out;
    }
    let (g_lo, g_hi) = {
        let r = sel.range();
        (r.start, r.end)
    };
    let (lo_line, lo_idx) = line_index(starts, g_lo);
    let (hi_line, hi_idx) = line_index(starts, g_hi);
    for run in buffer.layout_runs() {
        if run.line_i < lo_line || run.line_i > hi_line {
            continue;
        }
        let lo = if run.line_i == lo_line { lo_idx } else { 0 };
        let hi = if run.line_i == hi_line {
            hi_idx
        } else {
            run.text.len()
        };
        if hi <= lo {
            continue;
        }
        // Restrict to visual runs whose glyph byte span actually intersects [lo, hi]
        // so unselected soft-wrapped runs on the same logical line emit no sliver rect.
        if run.glyphs.is_empty() {
            continue;
        }
        let run_start = run.glyphs.iter().map(|g| g.start).min().unwrap_or(0);
        let run_end = run.glyphs.iter().map(|g| g.end).max().unwrap_or(0);
        if hi <= run_start || lo >= run_end {
            continue;
        }
        let clipped_lo = lo.max(run_start);
        let clipped_hi = hi.min(run_end);
        if clipped_hi <= clipped_lo {
            continue;
        }
        if let (Some(x0), Some(x1)) = (index_x(&run, clipped_lo), index_x(&run, clipped_hi)) {
            out.push(Rectangle::new(
                Point::new(anchor.x + x0.min(x1), anchor.y + run.line_top),
                Size::new((x1 - x0).abs().max(2.0), run.line_height),
            ));
        }
    }
    out
}

/// 选区高亮色:主题 accent @ 0.25(对齐 code_editor/text_editor 选区色板)。
fn selection_color() -> Color {
    let (dark, accent) = crate::ui::code_editor::theme::theme_source();
    // PLAN-601 T-10: selection follows the active theme (same derivation as
    // the code editor).
    let theme = crate::ui::code_editor::theme::active_code_theme(dark, &accent);
    Color::from_rgba(
        theme.selection.r,
        theme.selection.g,
        theme.selection.b,
        theme.selection.a,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text 无 Default impl —— 显式默认字段(与 iced Format::default 同参)。
    fn spike_text_default() -> iced::advanced::Text<&'static str, Font> {
        iced::advanced::Text {
            content: "",
            bounds: Size::new(f32::MAX, f32::MAX),
            size: Pixels(16.0),
            line_height: LineHeight::default(),
            font: Font::default(),
            align_x: Alignment::default(),
            align_y: alignment::Vertical::Top,
            shaping: Shaping::default(),
            wrapping: Wrapping::default(),
        }
    }

    #[test]
    fn t01_line_starts_unix() {
        assert_eq!(line_starts(""), vec![0]);
        assert_eq!(line_starts("one"), vec![0]);
        assert_eq!(line_starts("a\nb"), vec![0, 2]);
        assert_eq!(line_starts("a\nbb\nccc"), vec![0, 2, 5]);
        // 结尾换行 → 尾部空行
        assert_eq!(line_starts("a\n"), vec![0, 2]);
    }

    #[test]
    fn t02_line_starts_crlf_cr() {
        // \r\n 计 2 字节,归属前行
        assert_eq!(line_starts("a\r\nb"), vec![0, 3]);
        assert_eq!(line_starts("a\rb"), vec![0, 2]);
    }

    #[test]
    fn t03_global_roundtrip() {
        let text = "aa\nbbbb\nc";
        let starts = line_starts(text);
        assert_eq!(starts, vec![0, 3, 8]);
        assert_eq!(global_offset(&starts, 0, 1), 1);
        assert_eq!(global_offset(&starts, 1, 2), 5);
        assert_eq!(global_offset(&starts, 2, 0), 8);
        for g in 0..=text.len() {
            let (l, i) = line_index(&starts, g);
            assert_eq!(global_offset(&starts, l, i), g, "roundtrip at {g}");
        }
    }

    #[test]
    fn t04_state_default_and_widget_build() {
        let state = State::default();
        assert!(state.selection.is_empty());
        assert_eq!(state.line_starts, vec![0]);
        let w = SelectableText::new("hello").size(14).width(Length::Shrink);
        assert_eq!(w.content, "hello");
        assert_eq!(w.format.size, Some(Pixels(14.0)));
    }

    /// T3 spike 核心:真实 shaping(headless,全局 font system)下
    /// `Paragraph::buffer()` 的 hit → 全局偏移 → word_range → 选区矩形链路。
    #[test]
    fn t05_spike_hit_test_and_rects_chain() {
        use iced::advanced::text::paragraph::Paragraph as _;
        use iced::advanced::text::Text;

        let content = "hello world";
        let paragraph = GraphicsParagraph::with_text(Text {
            content,
            bounds: Size::new(400.0, 100.0),
            size: Pixels(16.0),
            ..spike_text_default()
        });
        let buffer = paragraph.buffer();
        let starts = line_starts(content);

        // hit 链路:命中中段某点 → 全局字节偏移落在文本内。
        let cursor = buffer.hit(40.0, 8.0).expect("hit mid text");
        let g = global_offset(&starts, cursor.line, cursor.index);
        assert!(g <= content.len(), "global offset in range: {g}");

        // 由命中点做词选,得 ["hello"|"world"] 之一的字节区间。
        let mut sel = Selection::new();
        sel.select_word(content, g.min(content.len()));
        let chosen = sel.selected_text(content);
        assert!(
            chosen == "hello" || chosen == "world",
            "word-select picks a word, got {chosen:?}"
        );

        // 矩形链路:非空选区在 layout_runs 上产生 ≥1 个矩形。
        let rects = selection_rects(buffer, &sel, &starts, Point::new(10.0, 5.0));
        assert!(!rects.is_empty(), "selection rect chain yields rects");
        let r = rects[0];
        assert!(r.width >= 2.0, "rect width sane");
        assert!(r.x >= 10.0 && r.y >= 5.0, "rect anchored: {r:?}");
    }

    // ------------------------------------------------------------------
    // T2 交互测试(text_selection 前缀):手势集驱动,真实 shaping 段落。
    // ------------------------------------------------------------------

    /// 测试剪贴板:捕获写入内容。
    #[derive(Default)]
    struct TestClipboard {
        written: Option<String>,
    }
    impl iced::advanced::Clipboard for TestClipboard {
        fn read(&self, _kind: iced::advanced::clipboard::Kind) -> Option<String> {
            None
        }
        fn write(&mut self, _kind: iced::advanced::clipboard::Kind, contents: String) {
            self.written = Some(contents);
        }
    }

    /// KeyPressed 事件构造(补齐 0.14 的 modified_key/physical/location/repeat)。
    fn kp(key: Key, modifiers: keyboard::Modifiers) -> keyboard::Event {
        keyboard::Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }
    }

    /// 构造带真实 shaping 段落的 State(锚点取原点,与 bounds==段落盒一致)。
    fn shaped_state(content: &str) -> State {
        use iced::advanced::text::Text;
        let plain = Plain::new(Text {
            content: content.to_string(),
            bounds: Size::new(400.0, 200.0),
            size: Pixels(16.0),
            ..spike_text_default_str()
        });
        State {
            line_starts: line_starts(content),
            last_content: content.to_string(),
            ..State {
                paragraph: plain,
                ..State::default()
            }
        }
    }

    fn spike_text_default_str() -> iced::advanced::Text<String, Font> {
        iced::advanced::Text {
            content: String::new(),
            bounds: Size::new(f32::MAX, f32::MAX),
            size: Pixels(16.0),
            line_height: LineHeight::default(),
            font: Font::default(),
            align_x: Alignment::default(),
            align_y: alignment::Vertical::Top,
            shaping: Shaping::default(),
            wrapping: Wrapping::default(),
        }
    }

    const W: &str = "hello world";

    fn press(widget: &SelectableText, state: &mut State, x: f32, y: f32) -> bool {
        widget.handle_mouse(
            state,
            &mouse::Event::ButtonPressed(mouse::Button::Left),
            Some(Point::new(x, y)),
            Point::ORIGIN,
            Rectangle::new(Point::ORIGIN, Size::new(400.0, 100.0)),
        )
    }

    fn r#move(widget: &SelectableText, state: &mut State, x: f32, y: f32) -> bool {
        widget.handle_mouse(
            state,
            &mouse::Event::CursorMoved {
                position: Point::new(x, y),
            },
            Some(Point::new(x, y)),
            Point::ORIGIN,
            Rectangle::new(Point::ORIGIN, Size::new(400.0, 100.0)),
        )
    }

    fn release(widget: &SelectableText, state: &mut State) -> bool {
        widget.handle_mouse(
            state,
            &mouse::Event::ButtonReleased(mouse::Button::Left),
            Some(Point::ORIGIN),
            Point::ORIGIN,
            Rectangle::new(Point::ORIGIN, Size::new(400.0, 100.0)),
        )
    }

    #[test]
    fn text_selection_drag_selects_range() {
        // 按下 "hello" 首部 → 拖到 world 中段 → 释放:选中非空、以词边界为界。
        let w = SelectableText::new(W);
        let mut state = shaped_state(W);
        assert!(press(&w, &mut state, 2.0, 8.0), "press captured");
        assert!(r#move(&w, &mut state, 48.0, 8.0), "drag captured");
        assert!(release(&w, &mut state), "release captured");
        assert!(!state.dragging);
        let sel = state.selection.selected_text(W);
        assert!(!sel.is_empty(), "drag selects text");
        assert!(W.contains(sel), "selection is a substring: {sel:?}");
        assert!(sel.starts_with('h'), "starts at press point: {sel:?}");
    }

    #[test]
    fn text_selection_drag_backward() {
        // 右→左拖:归一区间,选中文本相同语义。
        let w = SelectableText::new(W);
        let mut state = shaped_state(W);
        press(&w, &mut state, 48.0, 8.0);
        r#move(&w, &mut state, 2.0, 8.0);
        release(&w, &mut state);
        let sel = state.selection.selected_text(W);
        assert!(
            sel.starts_with('h'),
            "backward drag still from left: {sel:?}"
        );
    }

    #[test]
    fn text_selection_double_click_selects_word() {
        // 两次快速近位按下 → 词选(整词,无半个词)。
        let w = SelectableText::new(W);
        let mut state = shaped_state(W);
        press(&w, &mut state, 40.0, 8.0);
        release(&w, &mut state);
        assert!(press(&w, &mut state, 41.0, 8.0), "second press captured");
        let sel = state.selection.selected_text(W);
        assert!(
            sel == "hello" || sel == "world",
            "double-click picks a whole word, got {sel:?}"
        );
    }

    #[test]
    fn text_selection_single_click_after_drag_clears() {
        // 已有选区后,异位点单击(超 4px 位移,非双击)→ 清空。
        let w = SelectableText::new(W);
        let mut state = shaped_state(W);
        press(&w, &mut state, 40.0, 8.0);
        release(&w, &mut state);
        press(&w, &mut state, 41.0, 8.0); // 双击词选
        assert!(!state.selection.is_empty());
        press(&w, &mut state, 3.0, 8.0); // 异位单击
        release(&w, &mut state);
        assert!(state.selection.is_empty(), "distant click clears");
    }

    #[test]
    fn text_selection_esc_first_captures_second_passes_through() {
        let w = SelectableText::new(W);
        let mut state = shaped_state(W);
        press(&w, &mut state, 40.0, 8.0);
        press(&w, &mut state, 41.0, 8.0); // 词选
        assert!(!state.selection.is_empty());
        let mut cb = TestClipboard::default();
        // PLAN-293 §5.2: 首个 Esc 有选区时只清选区并捕获，再按交还弹层。
        let first = w.handle_keyboard(
            &mut state,
            &kp(Key::Named(key::Named::Escape), Default::default()),
            &mut cb,
        );
        assert!(first, "first Esc with selection must capture to clear only selection");
        assert!(state.selection.is_empty(), "Esc clears selection");

        let second = w.handle_keyboard(
            &mut state,
            &kp(Key::Named(key::Named::Escape), Default::default()),
            &mut cb,
        );
        assert!(!second, "second Esc with empty selection must pass through to modal/global");
    }

    #[test]
    fn text_selection_ctrl_c_writes_clipboard() {
        let w = SelectableText::new(W);
        let mut state = shaped_state(W);
        press(&w, &mut state, 40.0, 8.0);
        press(&w, &mut state, 41.0, 8.0); // 词选
        let word = state.selection.selected_text(W).to_string();
        assert!(!word.is_empty());

        let mut cb = TestClipboard::default();
        let captured = w.handle_keyboard(
            &mut state,
            &kp(Key::Character("c".into()), keyboard::Modifiers::CTRL),
            &mut cb,
        );
        assert!(captured, "Ctrl+C captures when selection non-empty");
        assert_eq!(cb.written.as_deref(), Some(word.as_str()));

        // 无选区时 Ctrl+C 不捕获不写(不抢编辑器快捷键)。
        let mut cb2 = TestClipboard::default();
        state.selection.clear();
        let captured2 = w.handle_keyboard(
            &mut state,
            &kp(Key::Character("c".into()), keyboard::Modifiers::CTRL),
            &mut cb2,
        );
        assert!(!captured2 && cb2.written.is_none());
    }

    /// 多行文本的 hit → (行,偏移) → 全局换算正确性(shaping 真实行切分)。
    #[test]
    fn t06_spike_multiline_global_mapping() {
        use iced::advanced::text::paragraph::Paragraph as _;
        use iced::advanced::text::Text;

        let content = "one\ntwo words\nthree";
        let paragraph = GraphicsParagraph::with_text(Text {
            content,
            bounds: Size::new(400.0, 200.0),
            size: Pixels(16.0),
            ..spike_text_default()
        });
        let starts = line_starts(content);
        assert_eq!(starts, vec![0, 4, 14]);

        let buffer = paragraph.buffer();
        // 命中第 2 行(行高 16×1.2≈19.2,第 2 行 y 中心 ≈ 28)中部。
        let cursor = buffer.hit(10.0, 28.0).expect("hit line 2");
        assert_eq!(cursor.line, 1, "hit lands on logical line 2");
        let g = global_offset(&starts, cursor.line, cursor.index);
        assert!((4..14).contains(&g), "global maps into line 2 span: {g}");
        let (l, i) = line_index(&starts, g);
        assert_eq!((l, global_offset(&starts, l, i)), (1, g));

        // 跨行选区矩形:one 整行 + two words 整行 + three 前缀。
        let sel = Selection {
            anchor: 0,
            head: 17,
        }; // "one\ntwo words\nth"
        let rects = selection_rects(buffer, &sel, &starts, Point::new(0.0, 0.0));
        assert!(
            rects.len() >= 3,
            "one rect per touched line, got {}",
            rects.len()
        );
    }

    /// T2 管线冒烟(iced_test simulator,feature `iced-layout-tests`):
    /// 真实 iced 事件流 press→move→release 全程无 panic 且事件被捕获
    /// (shell.capture_event → Status::Captured)。
    #[test]
    fn text_selection_simulator_pipeline_smoke() {
        use iced_test::simulator;

        let ui: iced::Element<'static, (), iced::Theme, iced::Renderer> =
            SelectableText::new("hello world").size(16).into();
        let mut sim = simulator(ui);
        sim.point_at(iced::Point::new(30.0, 8.0));

        let statuses = sim.simulate([
            iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
            iced::Event::Mouse(iced::mouse::Event::CursorMoved {
                position: iced::Point::new(60.0, 8.0),
            }),
            iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            )),
        ]);
        assert!(
            statuses
                .iter()
                .any(|s| matches!(s, iced::event::Status::Captured)),
            "drag gestures must be captured by the real pipeline: {statuses:?}"
        );
    }

    /// T3 管线链路(iced-layout-tests 档):真实 iced 事件流中 Ctrl+C 键盘
    /// 事件同样送达 widget update 并被捕获(无选区静默/有选区捕获——
    /// 运行时与单测同机制,实机剩余变量仅窗口焦点)。
    #[test]
    fn text_selection_simulator_ctrl_c_captured() {
        use iced::keyboard::{self, key, Key};
        use iced_test::simulator;

        let ui: iced::Element<'static, (), iced::Theme, iced::Renderer> =
            SelectableText::new("hello world").size(16).into();
        let mut sim = simulator(ui);
        sim.point_at(iced::Point::new(40.0, 8.0));

        // 无选区:Ctrl+C 必须不捕获(不抢编辑器快捷键)。
        let idle = sim.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character("c".into()),
            modified_key: Key::Character("c".into()),
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::CTRL,
            text: None,
            repeat: false,
        })]);
        assert!(
            idle.iter()
                .all(|s| matches!(s, iced::event::Status::Ignored)),
            "idle Ctrl+C must pass through: {idle:?}"
        );

        // 拖选后有选区:Ctrl+C 必须捕获(进剪贴板路径)。
        // Match iced_winit: update cursor position before dispatching CursorMoved
        // so Scrollable translation applies cleanly.
        sim.simulate([iced::Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Left,
        ))]);
        let end = iced::Point::new(60.0, 8.0);
        sim.point_at(end);
        sim.simulate([
            iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: end }),
            iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            )),
        ]);
        let with_sel = sim.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character("c".into()),
            modified_key: Key::Character("c".into()),
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::CTRL,
            text: None,
            repeat: false,
        })]);
        assert!(
            with_sel
                .iter()
                .any(|s| matches!(s, iced::event::Status::Captured)),
            "Ctrl+C with selection must be captured: {with_sel:?}"
        );
    }

    // ------------------------------------------------------------------
    // PLAN-293 V-02 / V-03 / V-04 / V-05 回归测试（非原点命中、换文失效、
    // Ctrl+A 块级全选、Shift+方向键、单窗口唯一所有者、窗口失焦、保护策略）。
    // ------------------------------------------------------------------

    #[derive(Default)]
    struct CountingClipboard {
        writes: Vec<String>,
    }
    impl iced::advanced::Clipboard for CountingClipboard {
        fn read(&self, _kind: iced::advanced::clipboard::Kind) -> Option<String> {
            self.writes.last().cloned()
        }
        fn write(&mut self, _kind: iced::advanced::clipboard::Kind, contents: String) {
            self.writes.push(contents);
        }
    }

    #[test]
    fn p293_v02_non_origin_offsets_select_identical_substring_forward_and_backward() {
        let sample = "hello world hello";
        let mut baseline_fwd: Option<String> = None;

        for (ox, oy) in [(0.0f32, 0.0f32), (100.0, 80.0), (100.0, 0.0), (0.0, 80.0)] {
            let bounds = Rectangle::new(Point::new(ox, oy), Size::new(160.0, 24.0));
            let anchor = Point::new(ox, oy);

            // Forward drag: local (10, 10) -> (68, 10)
            let w = SelectableText::new(sample).size(16).width(160).height(24);
            let mut st_fwd = shaped_state(sample);
            assert!(w.handle_mouse(
                &mut st_fwd,
                &mouse::Event::ButtonPressed(mouse::Button::Left),
                Some(Point::new(ox + 10.0, oy + 10.0)),
                anchor,
                bounds,
            ));
            assert!(w.handle_mouse(
                &mut st_fwd,
                &mouse::Event::CursorMoved {
                    position: Point::new(ox + 68.0, oy + 10.0),
                },
                Some(Point::new(ox + 68.0, oy + 10.0)),
                anchor,
                bounds,
            ));
            assert!(w.handle_mouse(
                &mut st_fwd,
                &mouse::Event::ButtonReleased(mouse::Button::Left),
                Some(Point::new(ox + 68.0, oy + 10.0)),
                anchor,
                bounds,
            ));
            let mut cb = CountingClipboard::default();
            assert!(w.handle_keyboard(
                &mut st_fwd,
                &kp(Key::Character("c".into()), keyboard::Modifiers::CTRL),
                &mut cb,
            ));
            assert_eq!(cb.writes.len(), 1, "exactly one clipboard write at ({ox},{oy})");
            let copied = cb.writes[0].clone();
            assert!(!copied.is_empty(), "non-empty selection at ({ox},{oy})");
            if let Some(ref base) = baseline_fwd {
                assert_eq!(&copied, base, "offset ({ox},{oy}) must match origin selection");
            } else {
                baseline_fwd = Some(copied.clone());
            }

            // Highlight rects must be anchored at (ox, oy).
            let rects = selection_rects(
                st_fwd.paragraph.raw().buffer(),
                &st_fwd.selection,
                &st_fwd.line_starts,
                anchor,
            );
            assert!(!rects.is_empty());
            assert!(
                rects[0].x >= ox && rects[0].x <= ox + 160.0 && rects[0].y >= oy && rects[0].y <= oy + 24.0,
                "highlight rect must track widget offset ({ox},{oy}), got {:?}",
                rects[0]
            );

            // Backward drag: local (68, 10) -> (10, 10) must select the exact same text.
            let mut st_bwd = shaped_state(sample);
            assert!(w.handle_mouse(
                &mut st_bwd,
                &mouse::Event::ButtonPressed(mouse::Button::Left),
                Some(Point::new(ox + 68.0, oy + 10.0)),
                anchor,
                bounds,
            ));
            assert!(w.handle_mouse(
                &mut st_bwd,
                &mouse::Event::CursorMoved {
                    position: Point::new(ox + 10.0, oy + 10.0),
                },
                Some(Point::new(ox + 10.0, oy + 10.0)),
                anchor,
                bounds,
            ));
            assert!(w.handle_mouse(
                &mut st_bwd,
                &mouse::Event::ButtonReleased(mouse::Button::Left),
                Some(Point::new(ox + 10.0, oy + 10.0)),
                anchor,
                bounds,
            ));
            let mut cb_bwd = CountingClipboard::default();
            assert!(w.handle_keyboard(
                &mut st_bwd,
                &kp(Key::Character("c".into()), keyboard::Modifiers::CTRL),
                &mut cb_bwd,
            ));
            assert_eq!(cb_bwd.writes, vec![copied]);
        }
    }

    #[test]
    fn p293_v02_simulator_padded_container_offsets_hit_and_ctrl_a_c() {
        use iced::widget::container;
        use iced_test::simulator;

        for (ox, oy) in [(0.0f32, 0.0f32), (100.0, 80.0), (100.0, 0.0), (0.0, 80.0)] {
            let ui: iced::Element<'static, (), iced::Theme, iced::Renderer> = container(
                SelectableText::new("hello world hello")
                    .size(16)
                    .width(160)
                    .height(24),
            )
            .padding(iced::Padding {
                top: oy,
                left: ox,
                right: 0.0,
                bottom: 0.0,
            })
            .into();
            let mut sim = simulator(ui);
            sim.point_at(Point::new(ox + 10.0, oy + 10.0));
            let press_st = sim.simulate([iced::Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Left,
            ))]);
            let end = Point::new(ox + 68.0, oy + 10.0);
            sim.point_at(end);
            let rel_st = sim.simulate([
                iced::Event::Mouse(mouse::Event::CursorMoved { position: end }),
                iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ]);
            assert!(
                press_st.iter().chain(rel_st.iter()).all(|s| matches!(s, iced::event::Status::Captured)),
                "drag press/release must be captured at offset ({ox},{oy}): press={press_st:?} rel={rel_st:?}"
            );

            let copy_status = sim.simulate([iced::Event::Keyboard(kp(
                Key::Character("c".into()),
                keyboard::Modifiers::CTRL,
            ))]);
            assert!(
                matches!(copy_status.as_slice(), [iced::event::Status::Captured]),
                "Ctrl+C must capture at offset ({ox},{oy}): {copy_status:?}"
            );

            let sel_all_status = sim.simulate([iced::Event::Keyboard(kp(
                Key::Character("a".into()),
                keyboard::Modifiers::CTRL,
            ))]);
            assert!(
                matches!(sel_all_status.as_slice(), [iced::event::Status::Captured]),
                "Ctrl+A must capture active block at offset ({ox},{oy}): {sel_all_status:?}"
            );
        }
    }

    #[test]
    fn p293_v03_content_swap_and_instance_reuse_invalidate_without_panic_or_stale_copy() {
        // Reproduces V-03: select "hello", then swap to "a", "中文", "other", or same-text new instance.
        for (label, next_text, next_instance) in [
            ("shorter_ascii", "a", Some(1u64)),
            ("utf8_mid_byte", "中文", Some(1u64)),
            ("equal_len_swap", "other", Some(1u64)),
            ("same_text_new_instance", "hello", Some(2u64)),
        ] {
            let w1 = SelectableText::new("hello").instance_id(1);
            let mut state = shaped_state("hello");
            state.last_instance_id = Some(1);
            assert!(w1.apply_context_select_all(&mut state));
            let mut cb = CountingClipboard::default();
            cb.writes.push("SENTINEL".to_string());
            assert!(w1.handle_keyboard(
                &mut state,
                &kp(Key::Character("c".into()), keyboard::Modifiers::CTRL),
                &mut cb,
            ));
            assert_eq!(cb.writes.last().map(String::as_str), Some("hello"));
            let before_count = cb.writes.len();

            // Rebuild with mutated text or new instance_id reusing the same State slot.
            let w2 = SelectableText::new(next_text).instance_id(next_instance.unwrap());
            let captured = w2.handle_keyboard(
                &mut state,
                &kp(Key::Character("c".into()), keyboard::Modifiers::CTRL),
                &mut cb,
            );
            assert!(
                !captured,
                "{label}: stale selection must not be copied after content/instance change"
            );
            assert_eq!(
                cb.writes.len(),
                before_count,
                "{label}: clipboard must have ZERO new writes"
            );
            assert!(state.selection.is_empty(), "{label}: old selection must be cleared");
            assert!(!state.dragging, "{label}: dragging must be cleared");
        }
    }

    #[test]
    fn p293_v03_pure_relayout_preserves_selection_and_copy() {
        let w = SelectableText::new("hello world").instance_id(42);
        let mut state = shaped_state("hello world");
        state.last_instance_id = Some(42);
        assert!(w.apply_context_select_all(&mut state));
        let rev_before = state.content_rev;
        // Pure relayout (same content, same instance_id) must NOT bump rev or clear selection.
        state.sync_content("hello world", Some(42), false);
        assert_eq!(state.content_rev, rev_before);
        assert!(!state.selection.is_empty());
        let mut cb = CountingClipboard::default();
        assert!(w.handle_keyboard(
            &mut state,
            &kp(Key::Character("c".into()), keyboard::Modifiers::CTRL),
            &mut cb,
        ));
        assert_eq!(cb.writes, vec!["hello world"]);
    }

    #[test]
    fn p293_v04_single_active_owner_ctrl_a_scoped_shift_arrow_and_protected_block() {
        let w_a = SelectableText::new("alpha block");
        let w_b = SelectableText::new("beta block");
        let mut st_a = shaped_state("alpha block");
        let mut st_b = shaped_state("beta block");

        // Inactive block must NOT capture Ctrl+A.
        let mut cb = CountingClipboard::default();
        assert!(!w_a.handle_keyboard(
            &mut st_a,
            &kp(Key::Character("a".into()), keyboard::Modifiers::CTRL),
            &mut cb,
        ));

        // Clicking A makes A active -> Ctrl+A selects ONLY A.
        assert!(press(&w_a, &mut st_a, 5.0, 8.0));
        assert!(release(&w_a, &mut st_a));
        assert!(w_a.handle_keyboard(
            &mut st_a,
            &kp(Key::Character("a".into()), keyboard::Modifiers::CTRL),
            &mut cb,
        ));
        assert_eq!(st_a.selection.selected_text("alpha block"), "alpha block");
        assert!(st_b.selection.is_empty());

        // Clicking B transfers single active ownership to B and invalidates A.
        assert!(press(&w_b, &mut st_b, 5.0, 8.0));
        assert!(release(&w_b, &mut st_b));
        assert!(w_b.handle_keyboard(
            &mut st_b,
            &kp(Key::Character("a".into()), keyboard::Modifiers::CTRL),
            &mut cb,
        ));
        assert!(!w_a.handle_keyboard(
            &mut st_a,
            &kp(Key::Character("c".into()), keyboard::Modifiers::CTRL),
            &mut cb,
        ));
        assert!(st_a.selection.is_empty());
        assert!(w_b.handle_keyboard(
            &mut st_b,
            &kp(Key::Character("c".into()), keyboard::Modifiers::CTRL),
            &mut cb,
        ));
        assert_eq!(cb.writes, vec!["beta block"]);

        // Shift+ArrowRight extends by grapheme cluster without splitting combining accent.
        let w_c = SelectableText::new("cafe\u{0301}");
        let mut st_c = shaped_state("cafe\u{0301}");
        assert!(press(&w_c, &mut st_c, 0.5, 8.0));
        assert!(release(&w_c, &mut st_c));
        st_c.selection.anchor = 3;
        st_c.selection.head = 3;
        assert!(w_c.handle_keyboard(
            &mut st_c,
            &kp(Key::Named(key::Named::ArrowRight), keyboard::Modifiers::SHIFT),
            &mut cb,
        ));
        assert_eq!(st_c.selection.selected_text_checked("cafe\u{0301}"), Some("e\u{0301}"));

        // Protected block rejects all selection and copy.
        let w_prot = SelectableText::new("secret123").protected(true);
        let mut st_p = shaped_state("secret123");
        assert!(!press(&w_prot, &mut st_p, 10.0, 8.0));
        assert!(!w_prot.apply_context_select_all(&mut st_p));
        let writes_before = cb.writes.len();
        assert!(!w_prot.apply_context_copy(&mut st_p, &mut cb));
        assert_eq!(cb.writes.len(), writes_before);
    }

    #[test]
    fn p293_p1_scrolled_cursor_translation_used_on_cursor_moved() {
        let w = SelectableText::new("alpha beta gamma delta");
        let mut st = shaped_state("alpha beta gamma delta");
        // Simulate a text widget inside a scrolled Scrollable:
        // content-space bounds are at y=250 (origin anchor=(0, 250)), while
        // the Scrollable scrolled down by 200px so window-space event is y=58,
        // and Scrollable translated `cursor` to content-space y=258.
        let bounds = Rectangle::new(Point::new(0.0, 250.0), Size::new(260.0, 24.0));
        let anchor = Point::new(0.0, 250.0);

        assert!(w.handle_mouse(
            &mut st,
            &mouse::Event::ButtonPressed(mouse::Button::Left),
            Some(Point::new(6.0, 258.0)),
            anchor,
            bounds,
        ));
        // Raw event carries window-space y=58 (untranslated), while cursor_pos carries
        // Scrollable-translated content-space (110.0, 258.0).
        assert!(w.handle_mouse(
            &mut st,
            &mouse::Event::CursorMoved {
                position: Point::new(110.0, 58.0),
            },
            Some(Point::new(110.0, 258.0)),
            anchor,
            bounds,
        ));
        assert!(w.handle_mouse(
            &mut st,
            &mouse::Event::ButtonReleased(mouse::Button::Left),
            Some(Point::new(110.0, 258.0)),
            anchor,
            bounds,
        ));
        let picked = st.selection.selected_text_checked(&w.content).unwrap_or("");
        assert!(
            picked.len() >= 4,
            "scrolled CursorMoved must use Scrollable-translated cursor position; got {picked:?}"
        );
    }

    #[test]
    fn p293_p1_update_requests_redraw_on_selection_and_clear() {
        let w = SelectableText::new("redraw probe text");
        let mut st = shaped_state("redraw probe text");
        let bounds = Rectangle::new(Point::new(0.0, 0.0), Size::new(220.0, 24.0));
        let mut cb = CountingClipboard::default();

        // 1. Press inside -> captured + NextFrame redraw requested.
        let mut msgs: Vec<()> = Vec::new();
        let mut shell = Shell::new(&mut msgs);
        w.dispatch_update(
            &mut st,
            &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(Point::new(8.0, 8.0)),
            &mut cb,
            &mut shell,
        );
        assert!(shell.is_event_captured());
        assert_eq!(shell.redraw_request(), iced::window::RedrawRequest::NextFrame);

        // 2. Ctrl+A -> captured + NextFrame redraw requested.
        let mut msgs2: Vec<()> = Vec::new();
        let mut shell2 = Shell::new(&mut msgs2);
        w.dispatch_update(
            &mut st,
            &Event::Keyboard(kp(Key::Character("a".into()), keyboard::Modifiers::CTRL)),
            bounds,
            mouse::Cursor::Available(Point::new(8.0, 8.0)),
            &mut cb,
            &mut shell2,
        );
        assert!(shell2.is_event_captured());
        assert_eq!(shell2.redraw_request(), iced::window::RedrawRequest::NextFrame);

        // 3. Click outside -> NOT captured, yet clears selection AND requests NextFrame redraw!
        let mut msgs3: Vec<()> = Vec::new();
        let mut shell3 = Shell::new(&mut msgs3);
        w.dispatch_update(
            &mut st,
            &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(Point::new(500.0, 500.0)),
            &mut cb,
            &mut shell3,
        );
        assert!(!shell3.is_event_captured());
        assert_eq!(shell3.redraw_request(), iced::window::RedrawRequest::NextFrame);

        // 4. Re-select then Window::Unfocused -> NOT captured, clears selection AND requests redraw!
        assert!(w.apply_context_select_all(&mut st));
        let mut msgs4: Vec<()> = Vec::new();
        let mut shell4 = Shell::new(&mut msgs4);
        w.dispatch_update(
            &mut st,
            &Event::Window(iced::window::Event::Unfocused),
            bounds,
            mouse::Cursor::Unavailable,
            &mut cb,
            &mut shell4,
        );
        assert!(!shell4.is_event_captured());
        assert_eq!(shell4.redraw_request(), iced::window::RedrawRequest::NextFrame);
    }

    #[test]
    fn p293_p2_soft_wrapped_unselected_run_draws_zero_sliver_rects() {
        use iced::advanced::text::Text;
        let content = "wordone wordtwo wordthree wordfour wordfive wordsix";
        let plain: Plain<<iced::Renderer as iced::advanced::text::Renderer>::Paragraph> =
            Plain::new(Text {
                content: content.to_string(),
                bounds: Size::new(90.0, 300.0),
                size: Pixels(16.0),
                wrapping: Wrapping::Word,
                ..spike_text_default_str()
            });
        let buf = plain.raw().buffer();
        let run_count = buf.layout_runs().count();
        assert!(
            run_count >= 2,
            "expected soft wrapping into >=2 visual runs, got {run_count}"
        );

        // Select ONLY "wordone" (bytes 0..7) on the first visual run.
        let sel = Selection { anchor: 0, head: 7 };
        let starts = line_starts(content);
        let rects = selection_rects(buf, &sel, &starts, Point::ORIGIN);
        assert_eq!(
            rects.len(),
            1,
            "unselected soft-wrapped visual runs must NOT emit spurious 2px sliver rects; got {rects:?}"
        );
    }
}
