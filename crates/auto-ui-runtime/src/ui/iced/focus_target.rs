//! Keyboard focus for action controls. The inner button/checkbox retains its
//! ordinary mouse handler; Enter/Space dispatch that exact same message.
use iced::advanced::layout::{self, Layout};
use iced::advanced::mouse;
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::Renderer as _;
use iced::advanced::{Clipboard, Shell};
use iced::event::Event;
use iced::{Element, Rectangle, Size, Vector};

pub fn action_key(widget: &str, event: &str) -> String {
    format!("action_focus:{widget}:{event}")
}

/// 焦点环的线宽与外扩距离（逻辑像素）：与 Vue `base_defaults::FOCUS_RING`
/// （`ring-2 ring-offset-2`）同一组数。
pub const RING_WIDTH: f32 = 2.0;
pub const RING_OFFSET: f32 = 2.0;
/// 基础控件的圆角（`rounded-md`）；环的圆角 = 它 + 外扩量。
const CONTROL_RADIUS: f32 = 6.0;

/// 环画在控件外沿之外：向外扩一个线宽加一个偏移。
pub fn ring_bounds(bounds: Rectangle) -> Rectangle {
    let grow = RING_WIDTH + RING_OFFSET;
    Rectangle {
        x: bounds.x - grow,
        y: bounds.y - grow,
        width: bounds.width + grow * 2.0,
        height: bounds.height + grow * 2.0,
    }
}

/// 环色取主题 `ring` 令牌（与 Vue `ring-ring` 同源）。
pub fn ring_color() -> iced::Color {
    let (r, g, b) = crate::ui::style::theme::resolve_ring_rgb();
    iced::Color::from_rgb8(r, g, b)
}

thread_local! {
    // 包着文本框的焦点目标自己画环；文本框据此保持原边框，不叠一圈主色描边。
    static WRAPPER_DRAWS_RING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 在 `f` 里投影子树期间声明：焦点环由外层焦点目标承担。
pub fn wrapper_draws_ring<T>(f: impl FnOnce() -> T) -> T {
    WRAPPER_DRAWS_RING.with(|flag| flag.set(true));
    let value = f();
    WRAPPER_DRAWS_RING.with(|flag| flag.set(false));
    value
}

pub fn focus_ring_is_outside() -> bool {
    WRAPPER_DRAWS_RING.with(|flag| flag.get())
}

pub fn control_id(widget: &str, event: &str, focus_key: Option<&str>) -> iced::widget::Id {
    iced::widget::Id::from(match focus_key.filter(|key| !key.is_empty()) {
        Some(key) => key.to_owned(),
        None => action_key(widget, event),
    })
}

pub struct State<M> {
    pub focused: bool,
    reported_focus: bool,
    focus_requested: bool,
    id: iced::widget::Id,
    activation: Option<M>,
    key_bindings: Vec<(String, M)>,
    retain: bool,
}
impl<M> widget::operation::Focusable for State<M> {
    fn is_focused(&self) -> bool {
        self.focused
    }
    fn focus(&mut self) {
        self.focused = true;
        self.focus_requested = true;
    }
    fn unfocus(&mut self) {
        self.focused = false;
        self.focus_requested = false;
    }
}

pub struct FocusTarget<'a, Message> {
    content: Element<'a, Message>,
    id: iced::widget::Id,
    activation: Option<Message>,
    key_bindings: Vec<(String, Message)>,
    retain: bool,
    programmatic: bool,
    editor: Option<iced::widget::Id>,
    on_focus: Option<Message>,
    on_blur: Option<Message>,
}
impl<'a, Message> FocusTarget<'a, Message> {
    pub fn new(
        content: impl Into<Element<'a, Message>>,
        id: iced::widget::Id,
        activation: Message,
    ) -> Self {
        Self {
            content: content.into(),
            id,
            activation: Some(activation),
            key_bindings: Vec::new(),
            retain: false,
            programmatic: false,
            editor: None,
            on_focus: None,
            on_blur: None,
        }
    }

    pub fn key_bindings(mut self, bindings: Vec<(String, Message)>, retain: bool) -> Self {
        self.key_bindings = bindings;
        self.retain = retain;
        self
    }

    pub fn group(content: Element<'a, Message>, id: iced::widget::Id) -> Self {
        Self {
            content, id, activation: None, key_bindings: Vec::new(), retain: false,
            programmatic: false, editor: None, on_focus: None, on_blur: None,
        }
    }

    pub fn programmatic(mut self) -> Self {
        self.programmatic = true;
        self
    }

    pub fn editor(mut self, id: Option<iced::widget::Id>) -> Self {
        self.editor = id;
        self
    }

    pub fn focus_events(mut self, on_focus: Option<Message>, on_blur: Option<Message>) -> Self {
        self.on_focus = on_focus;
        self.on_blur = on_blur;
        self
    }
}

fn retained_focus<M: 'static>(tree: &Tree) -> Option<iced::widget::Id> {
    if tree.tag == widget::tree::Tag::of::<State<M>>() {
        let state = tree.state.downcast_ref::<State<M>>();
        if state.retain && state.focused {
            return Some(state.id.clone());
        }
    }
    tree.children.iter().find_map(retained_focus::<M>)
}

fn restore_focus<M: 'static>(tree: &mut Tree, target: Option<&iced::widget::Id>) -> bool {
    if tree.tag == widget::tree::Tag::of::<State<M>>() {
        let state = tree.state.downcast_mut::<State<M>>();
        if state.retain && target.is_none_or(|id| &state.id == id) {
            state.focused = true;
            return true;
        }
    }
    tree.children.iter_mut().any(|child| restore_focus::<M>(child, target))
}

fn scoped_key_name(key: &iced::keyboard::Key) -> Option<&str> {
    use iced::keyboard::{key::Named, Key};
    match key {
        Key::Named(Named::ArrowLeft) => Some("left"),
        Key::Named(Named::ArrowRight) => Some("right"),
        Key::Named(Named::ArrowUp) => Some("up"),
        Key::Named(Named::ArrowDown) => Some("down"),
        Key::Named(Named::Home) => Some("home"),
        Key::Named(Named::End) => Some("end"),
        Key::Named(Named::PageUp) => Some("pageup"),
        Key::Named(Named::PageDown) => Some("pagedown"),
        Key::Named(Named::Enter) => Some("enter"),
        Key::Named(Named::Space) => Some("space"),
        Key::Named(Named::Escape) => Some("escape"),
        Key::Character(text) if text.as_str() == " " => Some("space"),
        _ => None,
    }
}

pub fn scoped_key_binding_name(
    key: &iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
) -> Option<String> {
    let base = scoped_key_name(key)?;
    let mut name = String::new();
    if modifiers.control() {
        name.push_str("ctrl.");
    }
    if modifiers.alt() {
        name.push_str("alt.");
    }
    if modifiers.shift() {
        name.push_str("shift.");
    }
    name.push_str(base);
    Some(name)
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for FocusTarget<'_, Message>
where
    Message: Clone + 'static,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<State<Message>>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(State {
            focused: false,
            reported_focus: false,
            focus_requested: false,
            id: self.id.clone(),
            activation: self.activation.clone(),
            key_bindings: self.key_bindings.clone(),
            retain: self.retain,
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        let target = self.activation.is_none().then(|| retained_focus::<Message>(&tree.children[0])).flatten();
        let state = tree.state.downcast_mut::<State<Message>>();
        if state.id != self.id {
            state.focused = false;
            state.reported_focus = false;
            state.focus_requested = false;
        }
        state.id = self.id.clone();
        state.activation = self.activation.clone();
        state.key_bindings.clone_from(&self.key_bindings);
        state.retain = self.retain;
        tree.diff_children(&[self.content.as_widget()]);
        if let Some(target) = target.as_ref() {
            let restored = restore_focus::<Message>(&mut tree.children[0], Some(target))
                || restore_focus::<Message>(&mut tree.children[0], None);
            tree.state.downcast_mut::<State<Message>>().focused = !restored;
        }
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
        let state = tree.state.downcast_mut::<State<Message>>();
        if (self.activation.is_some() || !self.key_bindings.is_empty()) && matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        ) {
            let focused = cursor.is_over(layout.bounds());
            if state.focused != focused {
                state.focused = focused;
                shell.request_redraw();
            }
        }
        // Report the settled focus after the whole tree has handled the input
        // or the guarded focus operation has finished.
        if matches!(event, Event::Window(iced::window::Event::RedrawRequested(_)))
            && state.focused != state.reported_focus
        {
            state.reported_focus = state.focused;
            let message = if state.focused { &self.on_focus } else { &self.on_blur };
            if let Some(message) = message {
                shell.publish(message.clone());
            }
        }
        if state.focused
            && matches!(event, Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. })
            if matches!(key, iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter | iced::keyboard::key::Named::Space)) || matches!(key, iced::keyboard::Key::Character(text) if text.as_str() == " "))
        {
            if let Some(message) = &self.activation {
                shell.publish(message.clone());
                shell.capture_event();
                return;
            }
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
        if shell.is_event_captured() {
            return;
        }
        let state = tree.state.downcast_ref::<State<Message>>();
        let scoped_message = match event {
            Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. })
                if state.focused =>
            {
                scoped_key_binding_name(key, *modifiers).and_then(|name| {
                    self.key_bindings.iter().find(|(key, _)| key == &name)
                })
            }
            _ => None,
        };
        if let Some((_, message)) = scoped_message {
            shell.publish(message.clone());
            shell.capture_event();
        }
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
        if tree.state.downcast_ref::<State<Message>>().focused {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: ring_bounds(layout.bounds()),
                    border: iced::Border {
                        color: ring_color(),
                        width: RING_WIDTH,
                        // 圆角随外扩量增大，环与控件圆角保持等距。
                        radius: (CONTROL_RADIUS + RING_OFFSET).into(),
                    },
                    ..Default::default()
                },
                iced::Color::TRANSPARENT,
            );
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        let state = tree.state.downcast_mut::<State<Message>>();
        if self.activation.is_some() || state.focused || self.programmatic {
            let mut enter =
                super::cross_block_scope::SurfaceDirective::EnterNonEditableFocus;
            let mut exit =
                super::cross_block_scope::SurfaceDirective::ExitNonEditableFocus;
            operation.custom(None, layout.bounds(), &mut enter);
            operation.focusable(Some(&self.id), layout.bounds(), state);
            operation.custom(Some(&self.id), layout.bounds(), state);
            operation.custom(None, layout.bounds(), &mut exit);
        }
        let focus_requested = std::mem::take(&mut state.focus_requested);
        let content = self.content.as_widget_mut();
        content.operate(&mut tree.children[0], layout, renderer, operation);
        if let Some(editor) = self.editor.as_ref().filter(|_| focus_requested) {
            // Keep the scoped control identity and focus its actual editor
            // after the outer focus operation has visited the subtree.
            let mut focus = widget::operation::focusable::focus(editor.clone());
            content.operate(&mut tree.children[0], layout, renderer, &mut focus);
        }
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

impl<'a, Message> From<FocusTarget<'a, Message>> for Element<'a, Message>
where
    Message: Clone + 'static,
{
    fn from(widget: FocusTarget<'a, Message>) -> Self {
        Self::new(widget)
    }
}

/// The same focused action is used by the keyboard automation channel. This
/// operation traverses native widget state, rather than guessing a first row.
pub struct ActivateFocused<M> {
    result: Option<M>,
    focused: Option<iced::widget::Id>,
    key: Option<String>,
}
impl<M> Default for ActivateFocused<M> {
    fn default() -> Self {
        Self {
            result: None,
            focused: None,
            key: None,
        }
    }
}
impl<M> ActivateFocused<M> {
    pub fn for_key(key: String) -> Self {
        Self {
            key: Some(key),
            ..Self::default()
        }
    }
}
impl<M: Clone + Send + 'static> widget::Operation<(Option<iced::widget::Id>, Option<M>)>
    for ActivateFocused<M>
{
    fn focusable(
        &mut self,
        id: Option<&iced::widget::Id>,
        _bounds: Rectangle,
        state: &mut dyn widget::operation::Focusable,
    ) {
        if state.is_focused() {
            self.focused = id.cloned();
        }
    }
    fn custom(
        &mut self,
        _id: Option<&iced::widget::Id>,
        _bounds: Rectangle,
        state: &mut dyn std::any::Any,
    ) {
        if let Some(state) = state.downcast_ref::<State<M>>() {
            if state.focused {
                self.result = if let Some(key) = &self.key {
                    state
                        .key_bindings
                        .iter()
                        .find_map(|(name, msg)| (name == key).then(|| msg.clone()))
                } else {
                    state.activation.clone()
                };
            }
        }
    }
    fn traverse(
        &mut self,
        operate: &mut dyn FnMut(&mut dyn widget::Operation<(Option<iced::widget::Id>, Option<M>)>),
    ) {
        operate(self);
    }
    fn finish(&self) -> widget::operation::Outcome<(Option<iced::widget::Id>, Option<M>)> {
        widget::operation::Outcome::Some((self.focused.clone(), self.result.clone()))
    }
}

/// A modal that offers no focusable control takes the focus off the page:
/// no control behind it keeps the focus flag (PLAN-095). Guarded by the same
/// modal generation as [`guarded_focus`].
pub fn guarded_unfocus<T>(
    generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
    expected: u64,
) -> impl widget::Operation<T> {
    struct Unfocus {
        generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
        expected: u64,
    }
    impl<T> widget::Operation<T> for Unfocus {
        fn focusable(
            &mut self,
            _id: Option<&iced::widget::Id>,
            _bounds: Rectangle,
            state: &mut dyn widget::operation::Focusable,
        ) {
            if self.generation.load(std::sync::atomic::Ordering::Acquire) == self.expected {
                state.unfocus();
                clear_input_focus();
            }
        }
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn widget::Operation<T>)) {
            operate(self);
        }
    }
    Unfocus { generation, expected }
}

/// Focus effects are checked when the native widget tree is visited, so an
/// operation queued by an old modal session cannot steal a reopened scope.
pub fn guarded_focus<T>(
    target: iced::widget::Id,
    generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
    expected: u64,
) -> impl widget::Operation<T> {
    struct Focus {
        target: iced::widget::Id,
        generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
        expected: u64,
    }
    impl<T> widget::Operation<T> for Focus {
        fn focusable(
            &mut self,
            id: Option<&iced::widget::Id>,
            _bounds: Rectangle,
            state: &mut dyn widget::operation::Focusable,
        ) {
            if self.generation.load(std::sync::atomic::Ordering::Acquire) != self.expected {
                return;
            }
            if id == Some(&self.target) {
                state.focus();
            } else {
                state.unfocus();
            }
        }
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn widget::Operation<T>)) {
            operate(self);
        }
    }
    Focus {
        target,
        generation,
        expected,
    }
}

pub fn guarded_select_all<T>(
    target: iced::widget::Id,
    generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
    expected: u64,
) -> impl widget::Operation<T> {
    struct SelectAll {
        target: iced::widget::Id,
        generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
        expected: u64,
    }
    impl<T> widget::Operation<T> for SelectAll {
        fn text_input(
            &mut self,
            id: Option<&iced::widget::Id>,
            _bounds: Rectangle,
            state: &mut dyn widget::operation::TextInput,
        ) {
            if id == Some(&self.target)
                && self.generation.load(std::sync::atomic::Ordering::Acquire) == self.expected
            {
                state.select_all();
            }
        }
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn widget::Operation<T>)) {
            operate(self);
        }
    }
    SelectAll { target, generation, expected }
}

static FOCUSED_INPUT_ID: std::sync::OnceLock<std::sync::Mutex<Option<String>>> =
    std::sync::OnceLock::new();

fn focused_input_lock() -> &'static std::sync::Mutex<Option<String>> {
    FOCUSED_INPUT_ID.get_or_init(|| std::sync::Mutex::new(None))
}

/// 记录当前拥有焦点的 `text_input` 稳定 Id（由 `View::Input` 样式回调上报）。
pub fn report_input_focus_status(id: &str, focused: bool) {
    if let Ok(mut guard) = focused_input_lock().lock() {
        if focused {
            if guard.as_deref() != Some(id) {
                *guard = Some(id.to_string());
            }
        } else if guard.as_deref() == Some(id) {
            *guard = None;
        }
    }
}

/// 清除当前记录的输入框焦点（如关窗、模态清焦或视图卸载）。
pub(crate) fn clear_input_focus() {
    if let Ok(mut guard) = focused_input_lock().lock() {
        *guard = None;
    }
}

/// 查询指定 Id 的 `text_input` 当前是否处于聚焦状态。
pub fn is_input_focused(id: &str) -> bool {
    focused_input_lock()
        .lock()
        .ok()
        .is_some_and(|guard| guard.as_deref() == Some(id))
}

thread_local! {
    static INPUT_FRAME_TRACKER: std::cell::RefCell<Option<(String, bool)>> =
        const { std::cell::RefCell::new(None) };
    static INPUT_FRAME_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 在单帧视图投影期间跟踪当前已聚焦的输入框是否仍在视图树中；
/// 若切页、关闭或替换视图后该输入框已不在新帧内，则清除过期焦点记录。
pub(crate) fn with_input_focus_frame<R>(f: impl FnOnce() -> R) -> R {
    let depth = INPUT_FRAME_DEPTH.with(|d| {
        let cur = d.get();
        d.set(cur + 1);
        cur
    });
    let active = depth == 0;
    if active {
        let current = focused_input_lock()
            .lock()
            .ok()
            .and_then(|g| g.clone());
        INPUT_FRAME_TRACKER.with(|t| {
            *t.borrow_mut() = current.map(|id| (id, false));
        });
    }
    struct Guard(bool);
    impl Drop for Guard {
        fn drop(&mut self) {
            INPUT_FRAME_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
            if self.0 {
                let stale = INPUT_FRAME_TRACKER.with(|t| {
                    t.borrow_mut()
                        .take()
                        .and_then(|(id, seen)| (!seen).then_some(id))
                });
                if let Some(id) = stale {
                    report_input_focus_status(&id, false);
                }
            }
        }
    }
    let _guard = Guard(active);
    f()
}

pub(crate) fn note_input_projected(id: &str) {
    INPUT_FRAME_TRACKER.with(|t| {
        if let Some((tracked, seen)) = t.borrow_mut().as_mut() {
            if tracked == id {
                *seen = true;
            }
        }
    });
}

#[cfg(test)]
mod unfocus_tests {
    use super::*;

    struct Probe(bool);

    impl widget::operation::Focusable for Probe {
        fn is_focused(&self) -> bool {
            self.0
        }
        fn focus(&mut self) {
            self.0 = true;
        }
        fn unfocus(&mut self) {
            self.0 = false;
        }
    }

    fn visit<T>(operation: &mut dyn widget::Operation<T>, state: &mut dyn widget::operation::Focusable) {
        operation.focusable(Some(&iced::widget::Id::new("control")), Rectangle::default(), state);
    }

    /// PLAN-132（AC-05）：环在控件外沿之外 2px，线宽 2px——与 Vue `ring-2
    /// ring-offset-2` 同一组数。
    #[test]
    fn ring_bounds_grow_by_width_plus_offset_on_every_side() {
        let bounds = Rectangle::new(iced::Point::new(10.0, 20.0), iced::Size::new(100.0, 40.0));
        let ring = ring_bounds(bounds);
        assert_eq!(ring, Rectangle::new(iced::Point::new(6.0, 16.0), iced::Size::new(108.0, 48.0)));
        let ring_color = ring_color();
        assert_eq!((ring_color.r, ring_color.g, ring_color.b), {
            let (r, g, b) = crate::ui::style::theme::resolve_ring_rgb();
            (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
        });
    }

    /// 包着文本框时声明只覆盖子树的投影期，之后恢复为假。
    #[test]
    fn wrapper_ring_flag_covers_only_the_declaration() {
        assert!(!focus_ring_is_outside());
        let seen = wrapper_draws_ring(|| {
            let inside = focus_ring_is_outside();
            let inner = wrapper_draws_ring(|| focus_ring_is_outside());
            (inside, inner)
        });
        assert_eq!(seen, (true, true));
        assert!(!focus_ring_is_outside());
    }

    /// PLAN-095: a modal without a focusable control takes the focus off the
    /// page; an operation queued by an older modal generation changes nothing.
    #[test]
    fn guarded_unfocus_clears_focus_only_for_the_current_modal_generation() {
        let generation = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(3));
        let mut page = Probe(true);
        let mut stale = guarded_unfocus::<()>(generation.clone(), 2);
        visit(&mut stale, &mut page);
        assert!(page.0, "a stale modal session must not touch focus");
        let mut current = guarded_unfocus::<()>(generation, 3);
        visit(&mut current, &mut page);
        assert!(!page.0, "the current modal without focusable controls clears focus");
    }

    #[test]
    fn scoped_key_binding_name_tracks_navigation_keys_and_modifiers() {
        use iced::keyboard::{key::Named, Key, Modifiers};
        let empty = Modifiers::empty();
        let shift = Modifiers::SHIFT;
        let ctrl = Modifiers::CTRL;
        assert_eq!(scoped_key_binding_name(&Key::Named(Named::ArrowUp), empty).as_deref(), Some("up"));
        assert_eq!(scoped_key_binding_name(&Key::Named(Named::ArrowUp), shift).as_deref(), Some("shift.up"));
        assert_eq!(scoped_key_binding_name(&Key::Named(Named::ArrowDown), empty).as_deref(), Some("down"));
        assert_eq!(scoped_key_binding_name(&Key::Named(Named::ArrowDown), shift).as_deref(), Some("shift.down"));
        assert_eq!(scoped_key_binding_name(&Key::Named(Named::Home), empty).as_deref(), Some("home"));
        assert_eq!(scoped_key_binding_name(&Key::Named(Named::End), empty).as_deref(), Some("end"));
        assert_eq!(scoped_key_binding_name(&Key::Named(Named::PageUp), empty).as_deref(), Some("pageup"));
        assert_eq!(scoped_key_binding_name(&Key::Named(Named::PageDown), empty).as_deref(), Some("pagedown"));
        assert_eq!(scoped_key_binding_name(&Key::Named(Named::ArrowUp), ctrl).as_deref(), Some("ctrl.up"));
    }
}
