//! PLAN-132（AC-05）：桌面宿主的键盘焦点遍历。
//!
//! 这套 iced 0.14 没有内置的 Tab 焦点遍历（`focusable::focus_next` 等运算要
//! 由应用自己在 Tab 键上调用）。真窗实测：按 Tab 1–8 次画面逐字节不变，控件
//! 自带的聚焦边框永远画不出来。本控件是最外层的根包装：子树没有吃掉的 Tab
//! 键释放时，对整棵树执行"聚焦下一个 / 上一个可聚焦控件"。文本框、代码编辑器
//! 等自己处理 Tab 的控件先行捕获，不受影响。
use iced::advanced::layout::{self, Layout};
use iced::advanced::mouse;
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::event::Event;
use iced::keyboard;
use iced::advanced::widget::operation::{self, focusable};
use iced::advanced::widget::Operation as _;
use iced::{Element, Size, Vector};

pub struct KeyboardNavigation<'a, Message> {
    content: Element<'a, Message>,
}

impl<'a, Message> KeyboardNavigation<'a, Message> {
    pub fn new(content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
        }
    }
}

/// Tab 键释放时要执行的焦点运算：Shift 反向；非 Tab 返回 `None`。
fn tab_operation(event: &Event) -> Option<Box<dyn operation::Operation<()>>> {
    let Event::Keyboard(keyboard::Event::KeyReleased {
        key: keyboard::Key::Named(keyboard::key::Named::Tab),
        modifiers,
        ..
    }) = event
    else {
        return None;
    };
    // 只认裸 Tab / Shift+Tab；Ctrl、Alt 组合留给快捷键。
    if modifiers.control() || modifiers.alt() || modifiers.command() {
        return None;
    }
    Some(if modifiers.shift() {
        Box::new(focusable::focus_previous())
    } else {
        Box::new(focusable::focus_next())
    })
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for KeyboardNavigation<'_, Message>
where
    Message: Clone + 'static,
{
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
        viewport: &iced::Rectangle,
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
        // 子树先处理：吃了事件（编辑器用 Tab 缩进、弹层的焦点圈）就不再移动。
        if shell.is_event_captured() {
            return;
        }
        let Some(mut operation) = tab_operation(event) else {
            return;
        };
        // iced 的焦点运算是链式的：第一遍只计数，`finish()` 交出下一段运算
        // (`Outcome::Chain`)，再遍历一遍才真正切换焦点——iced 自己的
        // `operate` 会循环到链尾，这里手动驱动同样的循环。
        let mut pending = Some(operation);
        while let Some(mut current) = pending.take() {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout,
                renderer,
                current.as_mut(),
            );
            if let operation::Outcome::Chain(next) = current.finish() {
                pending = Some(next);
            }
        }
        shell.capture_event();
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &iced::Rectangle,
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
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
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
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &iced::Rectangle,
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

impl<'a, Message> From<KeyboardNavigation<'a, Message>> for Element<'a, Message>
where
    Message: Clone + 'static,
{
    fn from(wrapper: KeyboardNavigation<'a, Message>) -> Self {
        Self::new(wrapper)
    }
}

#[cfg(test)]
mod tests {
    use super::tab_operation;
    use iced::event::Event;
    use iced::keyboard::{key::Named, Key, Modifiers};

    fn released(key: Key, modifiers: Modifiers) -> Event {
        Event::Keyboard(iced::keyboard::Event::KeyReleased {
            key,
            modified_key: Key::Named(Named::Tab),
            physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Tab),
            location: iced::keyboard::Location::Standard,
            modifiers,
        })
    }

    #[test]
    fn bare_tab_and_shift_tab_are_handled() {
        // 真窗实测：Gallery 里按一次 Tab 焦点落在顶栏搜索钮，再按一次落到主题钮。
        assert!(tab_operation(&released(Key::Named(Named::Tab), Modifiers::empty())).is_some());
        assert!(
            tab_operation(&released(Key::Named(Named::Tab), Modifiers::SHIFT)).is_some(),
            "Shift+Tab must also be handled"
        );
    }

    #[test]
    fn other_keys_modified_tabs_and_presses_are_left_alone() {
        assert!(tab_operation(&released(Key::Named(Named::Enter), Modifiers::empty())).is_none());
        assert!(tab_operation(&released(Key::Named(Named::Tab), Modifiers::CTRL)).is_none());
        assert!(tab_operation(&released(Key::Named(Named::Tab), Modifiers::ALT)).is_none());
        // 只认释放：按住 Tab 的自动重复不应连跳。
        assert!(tab_operation(&Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: Key::Named(Named::Tab),
            modified_key: Key::Named(Named::Tab),
            physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Tab),
            location: iced::keyboard::Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
            repeat: false,
        })).is_none());
        assert!(tab_operation(&Event::Mouse(iced::mouse::Event::CursorMoved {
            position: iced::Point::ORIGIN,
        })).is_none());
    }
}
