use iced::advanced::input_method::{InputMethod, Purpose};
use iced::advanced::{layout, renderer, widget::Tree, Clipboard, Layout, Shell, Widget};
use iced::{mouse, Event, Length, Rectangle, Renderer, Size, Theme};

use crate::ui::desktop_protocol::message::ImeReq;

pub(super) struct RqIme(pub(super) Option<ImeReq>);

impl<Message> Widget<Message, Theme, Renderer> for RqIme {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(0.0), Length::Fixed(0.0))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::ZERO)
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        // Iced applies the IME request collected from the widgets on redraw.
        // InputMethod events stay available to rqhost's window subscription.
        if matches!(
            event,
            Event::Window(iced::window::Event::RedrawRequested(_))
        ) {
            let method = self
                .0
                .as_ref()
                .map_or(InputMethod::<String>::Disabled, |req| {
                    let cursor = Rectangle {
                        x: req.cursor.x,
                        y: req.cursor.y,
                        width: req.cursor.w,
                        height: req.cursor.h,
                    };
                    let purpose = match req.purpose {
                        1 => Purpose::Secure,
                        2 => Purpose::Terminal,
                        _ => Purpose::Normal,
                    };
                    InputMethod::Enabled {
                        cursor,
                        purpose,
                        preedit: None,
                    }
                });
            shell.request_input_method(&method);
        }
    }
}
