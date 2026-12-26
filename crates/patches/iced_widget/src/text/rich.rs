use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use crate::core::alignment;
use crate::core::keyboard::{self, key, Key};
use crate::core::layout;
use crate::core::mouse;
use crate::core::renderer;
use crate::core::text::{Paragraph, Span};
use crate::core::widget::text::{
    self, Alignment, Catalog, LineHeight, Shaping, Style, StyleFn, Wrapping,
};
use crate::core::widget::tree::{self, Tree};
use crate::core::{
    self, Clipboard, Color, Element, Event, Layout, Length, Pixels, Point,
    Rectangle, Shell, Size, Vector, Widget,
};

/// PLAN-293 §5.2: Process/window-wide single active display-text selection owner
/// shared by `Rich`, `SelectableText`, and `TextInput` focus handoff.
static NEXT_DISPLAY_TEXT_OWNER_ID: AtomicU64 = AtomicU64::new(1);
static ACTIVE_DISPLAY_TEXT_OWNER: AtomicU64 = AtomicU64::new(0);

/// Allocate a unique monotonic owner id for a display-text block.
pub fn allocate_display_text_owner() -> u64 {
    NEXT_DISPLAY_TEXT_OWNER_ID.fetch_add(1, Ordering::Relaxed)
}

/// Claim single active display-text ownership for `owner_id`.
pub fn claim_display_text_owner(owner_id: u64) {
    ACTIVE_DISPLAY_TEXT_OWNER.store(owner_id, Ordering::Relaxed);
}

/// Returns true iff `owner_id` currently holds active display-text ownership.
pub fn is_active_display_text_owner(owner_id: u64) -> bool {
    owner_id != 0 && ACTIVE_DISPLAY_TEXT_OWNER.load(Ordering::Relaxed) == owner_id
}

/// Release active ownership only if currently held by `owner_id`.
pub fn release_display_text_owner(owner_id: u64) {
    let _ = ACTIVE_DISPLAY_TEXT_OWNER.compare_exchange(
        owner_id,
        0,
        Ordering::Relaxed,
        Ordering::Relaxed,
    );
}

/// Clear active display-text ownership (e.g., when TextInput/CodeEditor/Terminal focuses).
pub fn clear_active_display_text_selection() {
    ACTIVE_DISPLAY_TEXT_OWNER.store(0, Ordering::Relaxed);
}

struct Selection<'a, P, Message> {
    hit: Box<dyn Fn(&P, Point) -> usize + 'a>,
    rectangles: Box<dyn Fn(&P, Range<usize>, Point) -> Vec<Rectangle> + 'a>,
    release: Box<dyn Fn(Range<usize>) -> Option<Message> + 'a>,
}

/// A bunch of [`Rich`] text.
pub struct Rich<
    'a,
    Link,
    Message,
    Theme = crate::Theme,
    Renderer = crate::Renderer,
> where
    Link: Clone + 'static,
    Theme: Catalog,
    Renderer: core::text::Renderer,
{
    spans: Box<dyn AsRef<[Span<'a, Link, Renderer::Font>]> + 'a>,
    size: Option<Pixels>,
    line_height: LineHeight,
    width: Length,
    height: Length,
    font: Option<Renderer::Font>,
    align_x: Alignment,
    align_y: alignment::Vertical,
    wrapping: Wrapping,
    class: Theme::Class<'a>,
    hovered_link: Option<usize>,
    on_link_click: Option<Box<dyn Fn(Link) -> Message + 'a>>,
    selection: Option<Selection<'a, Renderer::Paragraph, Message>>,
}

impl<'a, Link, Message, Theme, Renderer>
    Rich<'a, Link, Message, Theme, Renderer>
where
    Link: Clone + 'static,
    Theme: Catalog,
    Renderer: core::text::Renderer,
    Renderer::Font: 'a,
{
    /// Creates a new empty [`Rich`] text.
    pub fn new() -> Self {
        Self {
            spans: Box::new([]),
            size: None,
            line_height: LineHeight::default(),
            width: Length::Shrink,
            height: Length::Shrink,
            font: None,
            align_x: Alignment::Default,
            align_y: alignment::Vertical::Top,
            wrapping: Wrapping::default(),
            class: Theme::default(),
            hovered_link: None,
            on_link_click: None,
            selection: None,
        }
    }

    /// Creates a new [`Rich`] text with the given text spans.
    pub fn with_spans(
        spans: impl AsRef<[Span<'a, Link, Renderer::Font>]> + 'a,
    ) -> Self {
        Self {
            spans: Box::new(spans),
            ..Self::new()
        }
    }

    /// Sets the default size of the [`Rich`] text.
    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = Some(size.into());
        self
    }

    /// Sets the default [`LineHeight`] of the [`Rich`] text.
    pub fn line_height(mut self, line_height: impl Into<LineHeight>) -> Self {
        self.line_height = line_height.into();
        self
    }

    /// Sets the default font of the [`Rich`] text.
    pub fn font(mut self, font: impl Into<Renderer::Font>) -> Self {
        self.font = Some(font.into());
        self
    }

    /// Sets the width of the [`Rich`] text boundaries.
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Sets the height of the [`Rich`] text boundaries.
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Centers the [`Rich`] text, both horizontally and vertically.
    pub fn center(self) -> Self {
        self.align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center)
    }

    /// Sets the [`alignment::Horizontal`] of the [`Rich`] text.
    pub fn align_x(mut self, alignment: impl Into<Alignment>) -> Self {
        self.align_x = alignment.into();
        self
    }

    /// Sets the [`alignment::Vertical`] of the [`Rich`] text.
    pub fn align_y(
        mut self,
        alignment: impl Into<alignment::Vertical>,
    ) -> Self {
        self.align_y = alignment.into();
        self
    }

    /// Sets the [`Wrapping`] strategy of the [`Rich`] text.
    pub fn wrapping(mut self, wrapping: Wrapping) -> Self {
        self.wrapping = wrapping;
        self
    }

    /// Sets the message that will be produced when a link of the [`Rich`] text
    /// is clicked.
    ///
    /// If the spans of the [`Rich`] text contain no links, you may need to call
    /// this method with `on_link_click(never)` in order for the compiler to infer
    /// the proper `Link` generic type.
    pub fn on_link_click(
        mut self,
        on_link_click: impl Fn(Link) -> Message + 'a,
    ) -> Self {
        self.on_link_click = Some(Box::new(on_link_click));
        self
    }

    /// Enables drag selection using the renderer's shaped paragraph. The
    /// supplied functions use byte offsets into the concatenated span text.
    pub fn on_selection(
        mut self,
        hit: impl Fn(&Renderer::Paragraph, Point) -> usize + 'a,
        rectangles: impl Fn(&Renderer::Paragraph, Range<usize>, Point) -> Vec<Rectangle> + 'a,
        release: impl Fn(Range<usize>) -> Option<Message> + 'a,
    ) -> Self {
        self.selection = Some(Selection {
            hit: Box::new(hit),
            rectangles: Box::new(rectangles),
            release: Box::new(release),
        });
        self
    }

    /// Sets the default style of the [`Rich`] text.
    #[must_use]
    pub fn style(mut self, style: impl Fn(&Theme) -> Style + 'a) -> Self
    where
        Theme::Class<'a>: From<StyleFn<'a, Theme>>,
    {
        self.class = (Box::new(style) as StyleFn<'a, Theme>).into();
        self
    }

    /// Sets the default [`Color`] of the [`Rich`] text.
    pub fn color(self, color: impl Into<Color>) -> Self
    where
        Theme::Class<'a>: From<StyleFn<'a, Theme>>,
    {
        self.color_maybe(Some(color))
    }

    /// Sets the default [`Color`] of the [`Rich`] text, if `Some`.
    pub fn color_maybe(self, color: Option<impl Into<Color>>) -> Self
    where
        Theme::Class<'a>: From<StyleFn<'a, Theme>>,
    {
        let color = color.map(Into::into);

        self.style(move |_theme| Style { color })
    }

    /// Sets the default style class of the [`Rich`] text.
    #[cfg(feature = "advanced")]
    #[must_use]
    pub fn class(mut self, class: impl Into<Theme::Class<'a>>) -> Self {
        self.class = class.into();
        self
    }
}

impl<'a, Link, Message, Theme, Renderer> Default
    for Rich<'a, Link, Message, Theme, Renderer>
where
    Link: Clone + 'a,
    Theme: Catalog,
    Renderer: core::text::Renderer,
    Renderer::Font: 'a,
{
    fn default() -> Self {
        Self::new()
    }
}

struct State<Link, P: Paragraph> {
    owner_id: u64,
    active: bool,
    spans: Vec<Span<'static, Link, P::Font>>,
    span_pressed: Option<usize>,
    paragraph: P,
    selection: Range<usize>,
    drag_anchor: Option<usize>,
}

impl<Link, Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Rich<'_, Link, Message, Theme, Renderer>
where
    Link: Clone + 'static,
    Theme: Catalog,
    Renderer: core::text::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State<Link, Renderer::Paragraph>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::<Link, _> {
            owner_id: allocate_display_text_owner(),
            active: false,
            spans: Vec::new(),
            span_pressed: None,
            paragraph: Renderer::Paragraph::default(),
            selection: 0..0,
            drag_anchor: None,
        })
    }

    fn size(&self) -> Size<Length> {
        Size {
            width: self.width,
            height: self.height,
        }
    }

    fn operate(
        &mut self,
        _tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn crate::core::widget::Operation,
    ) {
        let full_text: String = self.spans.as_ref().as_ref().iter().map(|s| s.text.as_ref()).collect();
        operation.text(None, layout.bounds(), &full_text);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State<Link, Renderer::Paragraph>>();
        if self.selection.is_some() {
            let spans = self.spans.as_ref().as_ref();
            if !state.spans.iter().map(|span| &span.text).eq(spans.iter().map(|span| &span.text)) {
                state.selection = 0..0;
                state.drag_anchor = None;
            }
        }
        layout(
            state,
            renderer,
            limits,
            self.width,
            self.height,
            self.spans.as_ref().as_ref(),
            self.line_height,
            self.size,
            self.font,
            self.align_x,
            self.align_y,
            self.wrapping,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if !layout.bounds().intersects(viewport) {
            return;
        }

        let state = tree
            .state
            .downcast_ref::<State<Link, Renderer::Paragraph>>();

        let style = theme.style(&self.class);

        for (index, span) in self.spans.as_ref().as_ref().iter().enumerate() {
            let is_hovered_link = self.on_link_click.is_some()
                && Some(index) == self.hovered_link;

            if span.highlight.is_some()
                || span.underline
                || span.strikethrough
                || is_hovered_link
            {
                let translation = layout.position() - Point::ORIGIN;
                let regions = state.paragraph.span_bounds(index);

                if let Some(highlight) = span.highlight {
                    for bounds in &regions {
                        let bounds = Rectangle::new(
                            bounds.position()
                                - Vector::new(
                                    span.padding.left,
                                    span.padding.top,
                                ),
                            bounds.size()
                                + Size::new(span.padding.x(), span.padding.y()),
                        );

                        renderer.fill_quad(
                            renderer::Quad {
                                bounds: bounds + translation,
                                border: highlight.border,
                                ..Default::default()
                            },
                            highlight.background,
                        );
                    }
                }

                if span.underline || span.strikethrough || is_hovered_link {
                    let size = span
                        .size
                        .or(self.size)
                        .unwrap_or(renderer.default_size());

                    let line_height = span
                        .line_height
                        .unwrap_or(self.line_height)
                        .to_absolute(size);

                    let color = span
                        .color
                        .or(style.color)
                        .unwrap_or(defaults.text_color);

                    let baseline = translation
                        + Vector::new(
                            0.0,
                            size.0 + (line_height.0 - size.0) / 2.0,
                        );

                    if span.underline || is_hovered_link {
                        for bounds in &regions {
                            renderer.fill_quad(
                                renderer::Quad {
                                    bounds: Rectangle::new(
                                        bounds.position() + baseline
                                            - Vector::new(0.0, size.0 * 0.08),
                                        Size::new(bounds.width, 1.0),
                                    ),
                                    ..Default::default()
                                },
                                color,
                            );
                        }
                    }

                    if span.strikethrough {
                        for bounds in &regions {
                            renderer.fill_quad(
                                renderer::Quad {
                                    bounds: Rectangle::new(
                                        bounds.position() + baseline
                                            - Vector::new(0.0, size.0 / 2.0),
                                        Size::new(bounds.width, 1.0),
                                    ),
                                    ..Default::default()
                                },
                                color,
                            );
                        }
                    }
                }
            }
        }

        if let Some(selection) = &self.selection {
            if state.active
                && is_active_display_text_owner(state.owner_id)
                && !state.selection.is_empty()
            {
                let bounds = layout.bounds();
                let position = bounds.anchor(state.paragraph.min_bounds(),
                    state.paragraph.align_x(), state.paragraph.align_y());
                for bounds in (selection.rectangles)(&state.paragraph, state.selection.clone(), position) {
                    renderer.fill_quad(
                        renderer::Quad { bounds, ..Default::default() },
                        Color::from_rgba(0.27, 0.51, 0.91, 0.25),
                    );
                }
            }
        }
        text::draw(
            renderer,
            defaults,
            layout.bounds(),
            &state.paragraph,
            style,
            viewport,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Some(selection) = &self.selection {
            let state = tree.state.downcast_mut::<State<Link, Renderer::Paragraph>>();
            let current_spans = self.spans.as_ref().as_ref();
            if !state
                .spans
                .iter()
                .map(|span| &span.text)
                .eq(current_spans.iter().map(|span| &span.text))
            {
                state.selection = 0..0;
                state.drag_anchor = None;
            }
            if state.active && !is_active_display_text_owner(state.owner_id) {
                state.active = false;
                state.selection = 0..0;
                state.drag_anchor = None;
            }
            let bounds = layout.bounds();
            let origin = bounds.anchor(state.paragraph.min_bounds(),
                state.paragraph.align_x(), state.paragraph.align_y());
            let hit = |point: Point| {
                (selection.hit)(&state.paragraph, Point::new(point.x - origin.x, point.y - origin.y))
            };
            // Check if a click lands on an interactive link span — preserve link clicks on non-drag tap.
            let over_link = self.on_link_click.is_some()
                && cursor.position_in(bounds).and_then(|pos| {
                    state.paragraph.hit_span(pos).and_then(|idx| {
                        current_spans.get(idx)?.link.as_ref().map(|_| idx)
                    })
                }).is_some();
            let handled = match event {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                    if let Some(point) = cursor.position().filter(|point| bounds.contains(*point)) {
                        if over_link {
                            false
                        } else {
                            let start = hit(point);
                            claim_display_text_owner(state.owner_id);
                            state.active = true;
                            state.drag_anchor = Some(start);
                            state.selection = start..start;
                            true
                        }
                    } else {
                        if state.active || !state.selection.is_empty() || state.drag_anchor.is_some() {
                            state.active = false;
                            state.selection = 0..0;
                            state.drag_anchor = None;
                            release_display_text_owner(state.owner_id);
                            shell.request_redraw();
                        }
                        false
                    }
                }
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    if let Some(start) = state.drag_anchor {
                        let p = cursor.land().position().unwrap_or(*position);
                        let end = hit(p);
                        state.selection = start.min(end)..start.max(end);
                        true
                    } else {
                        false
                    }
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    if state.drag_anchor.take().is_some() {
                        if !state.selection.is_empty() {
                            if let Some(message) = (selection.release)(state.selection.clone()) {
                                shell.publish(message);
                            }
                        }
                        true
                    } else {
                        false
                    }
                }
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Character(c),
                    modifiers,
                    ..
                }) if c.as_str().eq_ignore_ascii_case("a")
                    && (modifiers.command() || modifiers.control())
                    && !modifiers.alt()
                    && !modifiers.shift()
                    && state.active
                    && is_active_display_text_owner(state.owner_id) =>
                {
                    let total_len: usize = current_spans.iter().map(|s| s.text.len()).sum();
                    if total_len > 0 {
                        state.selection = 0..total_len;
                        if let Some(message) = (selection.release)(state.selection.clone()) {
                            shell.publish(message);
                        }
                        true
                    } else {
                        false
                    }
                }
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Character(c),
                    modifiers,
                    ..
                }) if c.as_str().eq_ignore_ascii_case("c")
                    && (modifiers.command() || modifiers.control())
                    && !modifiers.alt()
                    && !modifiers.shift()
                    && state.active
                    && is_active_display_text_owner(state.owner_id)
                    && !state.selection.is_empty() =>
                {
                    let full_text: String = current_spans.iter().map(|s| s.text.as_ref()).collect();
                    let r = state.selection.clone();
                    if r.start < r.end
                        && r.end <= full_text.len()
                        && full_text.is_char_boundary(r.start)
                        && full_text.is_char_boundary(r.end)
                    {
                        if let Some(slice) = full_text.get(r) {
                            clipboard.write(core::clipboard::Kind::Standard, slice.to_owned());
                            true
                        } else {
                            false
                        }
                    } else {
                        state.selection = 0..0;
                        false
                    }
                }
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Named(key::Named::Escape),
                    ..
                }) if !state.selection.is_empty() => {
                    state.selection = 0..0;
                    true
                }
                Event::Window(core::window::Event::Unfocused) => {
                    if state.active || !state.selection.is_empty() || state.drag_anchor.is_some() {
                        state.active = false;
                        state.selection = 0..0;
                        state.drag_anchor = None;
                        release_display_text_owner(state.owner_id);
                        shell.request_redraw();
                    }
                    false
                }
                _ => false,
            };
            if handled {
                shell.request_redraw();
                shell.capture_event();
                return;
            }
        }
        let Some(on_link_clicked) = &self.on_link_click else {
            return;
        };

        let was_hovered = self.hovered_link.is_some();

        if let Some(position) = cursor.position_in(layout.bounds()) {
            let state = tree
                .state
                .downcast_ref::<State<Link, Renderer::Paragraph>>();

            self.hovered_link =
                state.paragraph.hit_span(position).and_then(|span| {
                    if self.spans.as_ref().as_ref().get(span)?.link.is_some() {
                        Some(span)
                    } else {
                        None
                    }
                });
        } else {
            self.hovered_link = None;
        }

        if was_hovered != self.hovered_link.is_some() {
            shell.request_redraw();
        }

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let state = tree
                    .state
                    .downcast_mut::<State<Link, Renderer::Paragraph>>();

                if self.hovered_link.is_some() {
                    state.span_pressed = self.hovered_link;
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let state = tree
                    .state
                    .downcast_mut::<State<Link, Renderer::Paragraph>>();

                match state.span_pressed {
                    Some(span) if Some(span) == self.hovered_link => {
                        if let Some(link) = self
                            .spans
                            .as_ref()
                            .as_ref()
                            .get(span)
                            .and_then(|span| span.link.clone())
                        {
                            shell.publish(on_link_clicked(link));
                        }
                    }
                    _ => {}
                }

                state.span_pressed = None;
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.hovered_link.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}

fn layout<Link, Renderer>(
    state: &mut State<Link, Renderer::Paragraph>,
    renderer: &Renderer,
    limits: &layout::Limits,
    width: Length,
    height: Length,
    spans: &[Span<'_, Link, Renderer::Font>],
    line_height: LineHeight,
    size: Option<Pixels>,
    font: Option<Renderer::Font>,
    align_x: Alignment,
    align_y: alignment::Vertical,
    wrapping: Wrapping,
) -> layout::Node
where
    Link: Clone,
    Renderer: core::text::Renderer,
{
    layout::sized(limits, width, height, |limits| {
        let bounds = limits.max();

        let size = size.unwrap_or_else(|| renderer.default_size());
        let font = font.unwrap_or_else(|| renderer.default_font());

        let text_with_spans = || core::Text {
            content: spans,
            bounds,
            size,
            line_height,
            font,
            align_x,
            align_y,
            shaping: Shaping::Advanced,
            wrapping,
        };

        if state.spans != spans {
            state.paragraph =
                Renderer::Paragraph::with_spans(text_with_spans());
            state.spans = spans.iter().cloned().map(Span::to_static).collect();
        } else {
            match state.paragraph.compare(core::Text {
                content: (),
                bounds,
                size,
                line_height,
                font,
                align_x,
                align_y,
                shaping: Shaping::Advanced,
                wrapping,
            }) {
                core::text::Difference::None => {}
                core::text::Difference::Bounds => {
                    state.paragraph.resize(bounds);
                }
                core::text::Difference::Shape => {
                    state.paragraph =
                        Renderer::Paragraph::with_spans(text_with_spans());
                }
            }
        }

        state.paragraph.min_bounds()
    })
}

impl<'a, Link, Message, Theme, Renderer>
    FromIterator<Span<'a, Link, Renderer::Font>>
    for Rich<'a, Link, Message, Theme, Renderer>
where
    Link: Clone + 'a,
    Theme: Catalog,
    Renderer: core::text::Renderer,
    Renderer::Font: 'a,
{
    fn from_iter<T: IntoIterator<Item = Span<'a, Link, Renderer::Font>>>(
        spans: T,
    ) -> Self {
        Self::with_spans(spans.into_iter().collect::<Vec<_>>())
    }
}

impl<'a, Link, Message, Theme, Renderer>
    From<Rich<'a, Link, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Link: Clone + 'a,
    Theme: Catalog + 'a,
    Renderer: core::text::Renderer + 'a,
{
    fn from(
        text: Rich<'a, Link, Message, Theme, Renderer>,
    ) -> Element<'a, Message, Theme, Renderer> {
        Element::new(text)
    }
}
