use iced::advanced::input_method::{InputMethod, Purpose};
use iced::advanced::{layout, renderer, widget::Tree, Clipboard, Layout, Shell, Widget};
use iced::{mouse, Event, Length, Rectangle, Renderer, Size, Theme};

use crate::ui::desktop_protocol::message::ImeReq;

pub(super) struct RqIme(pub(super) Option<ImeReq>);

impl<Message> Widget<Message, Theme, Renderer> for RqIme {
    fn size(&self) -> Size<Length> {
        // Stack drops fixed zero-sized children before they can request IME.
        // Shrink keeps the event listener while layout still occupies no space.
        Size::new(Length::Shrink, Length::Shrink)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stack_keeps_the_ime_listener_when_unfocused_and_focused() {
        for request in [
            None,
            Some(ImeReq {
                cursor: crate::ui::desktop_protocol::message::WRect {
                    x: 12.0,
                    y: 34.0,
                    w: 1.0,
                    h: 18.0,
                },
                purpose: 0,
            }),
        ] {
            let listener: iced::Element<'_, ()> = iced::Element::new(RqIme(request));
            let stack = iced::widget::stack([iced::widget::text("surface").into(), listener]);
            assert_eq!(stack.children().len(), 2);
        }
    }
}
