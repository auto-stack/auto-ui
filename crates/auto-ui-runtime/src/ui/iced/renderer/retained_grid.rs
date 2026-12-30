//! Retain only grids of plain buttons. Widget state, layout and paint live
//! in the Iced tree of this window; the thread slot contains no application
//! data. Inputs, focus targets, overlays and arbitrary content bypass it.
use super::style_widgets::{build_grid, grid_cell_spec, IntoIcedElement};
use crate::ui::style::{theme, Style};
use crate::ui::style_iced_adapter::{IcedSize, IcedStyle};
use crate::ui::view::View;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{layout, mouse, renderer, Clipboard, Layout, Shell};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::fmt::Debug;
use std::rc::Rc;

type Equal = fn(&dyn Any, &dyn Any) -> bool;
thread_local! {
    static MESSAGES: Cell<Option<(TypeId, Equal)>> = const { Cell::new(None) };
    static METRICS: Cell<[u64; 5]> = const { Cell::new([0; 5]) };
}

/// Opt in an immutable, value-based generated message enum. Generic
/// components with closure payloads keep the existing eager projection.
pub fn retain_button_grids<M: PartialEq + 'static>() {
    MESSAGES.set(Some((TypeId::of::<M>(), |a, b| {
        matches!((a.downcast_ref::<M>(), b.downcast_ref::<M>()), (Some(a), Some(b)) if a == b)
    })));
}

/// Cumulative counts on the render thread: builds, reused trees, reused
/// layouts, recorded paint lists and paint replays.
pub fn grid_metrics() -> [u64; 5] { METRICS.get() }
fn count(index: usize) {
    let mut counters = METRICS.get();
    counters[index] += 1;
    METRICS.set(counters);
}

pub(super) fn eligible<M: Clone + Debug + 'static>(cells: &[View<M>], style: Option<&Style>) -> Option<Equal> {
    let (id, eq) = MESSAGES.get()?;
    if id != TypeId::of::<M>() || cells.is_empty() || super::inspect_capture_active() {
        return None;
    }
    // The parent can ask for a size hint before reconciliation.
    let s = IcedStyle::from_style(style?);
    if !matches!(s.width, Some(IcedSize::Full)) || s.height.is_some() || s.min_height.is_some() {
        return None;
    }
    cells.iter().all(|v| matches!(v, View::Button {
        content: None, keyboard: None, on_right_click: None, label, ..
    } if !label.contains(['\u{EE01}', '\u{EE03}']))).then_some(eq)
}

struct Spec<M: Clone + Debug> {
    cols: usize,
    gap: u16,
    cells: Vec<View<M>>,
    style: Option<Style>,
    context: (u64, u32, bool, String, f32, f32),
}

impl<M: Clone + Debug + 'static> Spec<M> {
    fn matches(&self, other: &Self, eq: Equal) -> bool {
        self.cols == other.cols && self.gap == other.gap && self.context == other.context &&
        self.style == other.style && self.cells.len() == other.cells.len() &&
        self.cells.iter().zip(&other.cells).all(|(a, b)| match (a, b) {
            (View::Button {label, onclick, style, disabled, ..},
             View::Button {label: l, onclick: m, style: s, disabled: d, ..}) =>
                label == l && style == s && disabled == d && eq(onclick, m),
            _ => false,
        })
    }
    fn build(&self) -> Element<'static, M> {
        count(0);
        let cells = self.cells.iter().map(|v| {
            (v.clone().into_iced(), grid_cell_spec(v))
        }).collect();
        build_grid(self.cols, self.gap, cells, self.style.as_ref(), None)
    }
}

type Shared<M> = Rc<RefCell<Element<'static, M>>>;
struct Grid<M: Clone + Debug> {
    spec: Rc<Spec<M>>,
    eq: Equal,
    content: RefCell<Option<Shared<M>>>,
}
#[derive(PartialEq)]
struct Frame {
    bounds: Rectangle,
    clip: Rectangle,
    cursor: Option<iced::Point>,
    color: iced::Color,
    theme: Theme,
}
struct State<M: Clone + Debug> {
    spec: Rc<Spec<M>>,
    content: Shared<M>,
    layout: Option<(layout::Limits, layout::Node)>,
    paint: RefCell<Option<(Frame, iced_wgpu::GridPaint)>>,
}

pub(super) fn retained<M: Clone + Debug + 'static>(cols:usize, gap:u16, cells:Vec<View<M>>,
        style:Option<Style>, eq:Equal) -> Element<'static, M> {
    let context = (theme::theme_scope_identity(), theme::theme_epoch(), theme::dark_mode(),
        theme::accent_name(), theme::window_width(), theme::window_height());
    Element::new(Grid {
        spec: Rc::new(Spec { cols, gap, cells, style, context }),
        eq, content: RefCell::new(None),
    })
}

impl<M: Clone + Debug + 'static> Grid<M> {
    fn build(&self) -> State<M> {
        let content = Rc::new(RefCell::new(self.spec.build()));
        self.content.replace(Some(content.clone()));
        State { spec: self.spec.clone(), content, layout: None, paint: RefCell::new(None) }
    }
}

impl<M: Clone + Debug + 'static> Widget<M, Theme, Renderer> for Grid<M> {
    fn tag(&self) -> widget::tree::Tag { widget::tree::Tag::of::<State<M>>() }
    fn state(&self) -> widget::tree::State { widget::tree::State::new(self.build()) }
    fn children(&self) -> Vec<Tree> {
        let content = self.content.borrow();
        let child = content.as_ref().expect("grid state initialized").borrow();
        vec![Tree::new(child.as_widget())]
    }
    fn diff(&self, tree:&mut Tree) {
        let state = tree.state.downcast_mut::<State<M>>();
        if state.spec.matches(&self.spec, self.eq) {
            count(1);
            self.content.replace(Some(state.content.clone()));
        } else {
            *state = self.build();
            // Do not transfer a pending press to a changed action.
            tree.children = self.children();
        }
    }
    fn size_hint(&self) -> Size<Length> { Size::new(Length::Fill, Length::Shrink) }
    fn size(&self) -> Size<Length> {
        self.content.borrow().as_ref().map_or_else(||self.size_hint(), |c| c.borrow().as_widget().size())
    }
    fn layout(&mut self, tree:&mut Tree, renderer:&Renderer, limits:&layout::Limits) -> layout::Node {
        let state = tree.state.downcast_mut::<State<M>>();
        if let Some((old, node)) = &state.layout {
            if old == limits {
                count(2);
                return node.clone();
            }
        }
        let node = state.content.borrow_mut().as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        state.layout = Some((*limits, node.clone()));
        state.paint.take();
        node
    }
    fn operate(&mut self, tree:&mut Tree, layout:Layout<'_>, renderer:&Renderer,
               operation:&mut dyn widget::Operation) {
        tree.state.downcast_mut::<State<M>>().content.borrow_mut().as_widget_mut().operate(
            &mut tree.children[0], layout, renderer, operation)
    }
    fn update(&mut self, tree:&mut Tree, event:&Event, layout:Layout<'_>, cursor:mouse::Cursor,
              renderer:&Renderer, clipboard:&mut dyn Clipboard, shell:&mut Shell<'_, M>, viewport:&Rectangle) {
        let state = tree.state.downcast_mut::<State<M>>();
        if matches!(event, Event::Mouse(_) | Event::Touch(_) |
            Event::Window(iced::window::Event::Resized(_) | iced::window::Event::Unfocused)) {
            state.paint.take();
        }
        state.content.borrow_mut().as_widget_mut().update(&mut tree.children[0], event, layout, cursor,
                                                          renderer, clipboard, shell, viewport);
    }
    fn mouse_interaction(&self, tree:&Tree, layout:Layout<'_>, cursor:mouse::Cursor, viewport:&Rectangle,
                         renderer:&Renderer) -> mouse::Interaction {
        tree.state.downcast_ref::<State<M>>().content.borrow().as_widget().mouse_interaction(
            &tree.children[0], layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree:&Tree, renderer:&mut Renderer, theme:&Theme, style:&renderer::Style,
            layout:Layout<'_>, cursor:mouse::Cursor, viewport:&Rectangle) {
        let state = tree.state.downcast_ref::<State<M>>();
        let key = Frame { bounds:layout.bounds(), clip:*viewport,
                          cursor:cursor.position_over(layout.bounds()), color:style.text_color, theme:theme.clone() };
        if let Renderer::Primary(gpu) = renderer {
            if let Some((old, paint)) = state.paint.borrow().as_ref() {
                if old == &key {
                    gpu.replay_grid(paint);
                    count(4);
                    return;
                }
            }
            gpu.begin_grid();
        }
        // Tiny-skia already performs damage tracking at the compositor.
        state.content.borrow().as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
        if let Renderer::Primary(gpu) = renderer {
            state.paint.replace(gpu.end_grid().map(|paint| {
                count(3);
                (key, paint)
            }));
        }
    }
}
