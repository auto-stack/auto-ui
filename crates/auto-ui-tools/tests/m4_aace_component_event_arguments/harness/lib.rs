//! PLAN-291 test harness: a headless stand-in for `auto_ui_runtime`.
//!
//! The component Rust that `RustGenerator` emits is compiled against this
//! crate (crate name `auto_ui_runtime`, built to an rlib by
//! `scripts/m4_prepare_event_harness.sh`) and run as a plain binary. Only the
//! surface the generated code touches is provided. View construction records
//! the messages that controls hold instead of rendering; the driver
//! dispatches them and feeds them back into `Component::on`, so the emitted
//! dispatch code — closures, direct messages and handler arms — runs for real
//! while rendering does not.
//!
//! Two contracts mirror the iced runtime (`auto-ui-runtime/src/ui/view.rs`):
//! - `on_click` takes an `Fn(()) -> Msg` closure and calls it at view-build
//!   time, keeping the message; a click dispatches that message. Closure
//!   arguments are therefore evaluated when a view is built, once per build.
//! - a change writes the focused input's text first (`store_input_text`) and
//!   then dispatches the message attached with `on_change`; handler arms read
//!   it with `last_input_text`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i32),
    Str(String),
    Bool(bool),
}

pub mod ui {
    use super::HashMap;

    pub mod auto_val {
        pub use crate::Value;
        impl Value {
            pub fn str(s: &str) -> Value {
                Value::Str(s.to_string())
            }
            pub fn as_str(&self) -> String {
                match self {
                    Value::Int(n) => n.to_string(),
                    Value::Str(s) => s.clone(),
                    Value::Bool(b) => b.to_string(),
                }
            }
        }
    }

    pub mod iced {
        use std::cell::RefCell;
        thread_local! {
            static INPUT_TEXT: RefCell<String> = RefCell::new(String::new());
        }
        pub fn store_input_text(text: &str) {
            INPUT_TEXT.with(|t| *t.borrow_mut() = text.to_string());
        }
        pub fn last_input_text() -> String {
            INPUT_TEXT.with(|t| t.borrow().clone())
        }
    }

    pub trait Component {
        type Msg;
        fn on(&mut self, msg: Self::Msg);
        fn dispatch_named(&mut self, _name: &str, _arg: Option<&str>) -> bool {
            false
        }
        fn view(&self) -> View<Self::Msg>;
        fn state_snapshot(&self) -> HashMap<String, auto_val::Value>;
    }

    pub struct View<M> {
        kind: &'static str,
        label: String,
        children: Vec<View<M>>,
        on_click: Option<M>,
        on_change: Option<M>,
    }

    impl<M: Clone> View<M> {
        fn new(kind: &'static str, label: impl Into<String>) -> Self {
            Self {
                kind,
                label: label.into(),
                children: Vec::new(),
                on_click: None,
                on_change: None,
            }
        }
        pub fn col() -> Self {
            Self::new("col", "")
        }
        pub fn button(label: impl Into<String>) -> Self {
            Self::new("button", label)
        }
        pub fn input(label: impl Into<String>) -> Self {
            Self::new("input", label)
        }
        pub fn child(mut self, child: Self) -> Self {
            self.children.push(child);
            self
        }
        /// Like the runtime: the closure runs now and its message is kept.
        pub fn on_click<F>(mut self, handler: F) -> Self
        where
            F: Fn(()) -> M,
        {
            self.on_click = Some(handler(()));
            self
        }
        pub fn on_change(mut self, msg: M) -> Self {
            self.on_change = Some(msg);
            self
        }
        pub fn build(self) -> Self {
            self
        }
        pub fn with_overflow_scroll(self) -> Self {
            self
        }

        /// `(label, click message, change message)` of every control.
        pub(crate) fn buttons(&self, out: &mut Vec<(String, Option<M>, Option<M>)>) {
            if self.kind == "button" || self.kind == "input" {
                out.push((
                    self.label.clone(),
                    self.on_click.clone(),
                    self.on_change.clone(),
                ));
            }
            for c in &self.children {
                c.buttons(out);
            }
        }
    }
}

/// A mounted component that can be driven without a window.
pub trait App {
    /// Build the view, as a runtime frame does after an update.
    fn render(&self);
    /// Dispatch the message the button labelled `label` holds from its last
    /// render. Panics when the button was never rendered.
    fn click(&self, label: &str);
    /// Number of clicks dispatched for `label`.
    fn clicks(&self, label: &str) -> usize;
    /// Change the input labelled `label` to `text` and dispatch its message.
    fn change(&self, label: &str, text: &str);
    /// Total messages that reached `Component::on`.
    fn dispatched(&self) -> usize;
    fn named(&self, name: &str, arg: Option<&str>) -> bool;
    fn state(&self) -> Vec<(String, String)>;
}

struct Driver<W: ui::Component> {
    widget: RefCell<W>,
    /// Messages held by the controls as of the last render.
    slots: RefCell<Vec<(String, Option<W::Msg>, Option<W::Msg>)>>,
    clicks: RefCell<HashMap<String, usize>>,
    dispatched: std::cell::Cell<usize>,
}

impl<W: ui::Component> App for Driver<W>
where
    W::Msg: Clone,
{
    fn render(&self) {
        let mut slots = Vec::new();
        self.widget.borrow().view().buttons(&mut slots);
        *self.slots.borrow_mut() = slots;
    }
    fn click(&self, label: &str) {
        let msg = self
            .slots
            .borrow()
            .iter()
            .find(|(l, click, _)| l == label && click.is_some())
            .and_then(|(_, click, _)| click.clone());
        let msg =
            msg.unwrap_or_else(|| panic!("button `{label}` was not rendered with a click message"));
        *self
            .clicks
            .borrow_mut()
            .entry(label.to_string())
            .or_default() += 1;
        self.dispatched.set(self.dispatched.get() + 1);
        self.widget.borrow_mut().on(msg);
    }
    fn clicks(&self, label: &str) -> usize {
        self.clicks.borrow().get(label).copied().unwrap_or(0)
    }
    fn change(&self, label: &str, text: &str) {
        let msg = self
            .slots
            .borrow()
            .iter()
            .find(|(l, _, change)| l == label && change.is_some())
            .and_then(|(_, _, change)| change.clone());
        let msg =
            msg.unwrap_or_else(|| panic!("input `{label}` was not rendered with a change message"));
        ui::iced::store_input_text(text);
        self.dispatched.set(self.dispatched.get() + 1);
        self.widget.borrow_mut().on(msg);
    }
    fn dispatched(&self) -> usize {
        self.dispatched.get()
    }
    fn named(&self, name: &str, arg: Option<&str>) -> bool {
        self.widget.borrow_mut().dispatch_named(name, arg)
    }
    fn state(&self) -> Vec<(String, String)> {
        let mut state: Vec<(String, String)> = self
            .widget
            .borrow()
            .state_snapshot()
            .into_iter()
            .map(|(k, v)| (k, v.as_str()))
            .collect();
        state.sort();
        state
    }
}

thread_local! {
    static APPS: RefCell<Vec<Rc<dyn App>>> = RefCell::new(Vec::new());
}

/// Mount a component and return its handle. Call `render` before driving it.
pub fn mount<W: ui::Component + 'static>(widget: W) -> usize
where
    W::Msg: Clone,
{
    let driver = Rc::new(Driver {
        widget: RefCell::new(widget),
        slots: RefCell::new(Vec::new()),
        clicks: RefCell::new(HashMap::new()),
        dispatched: std::cell::Cell::new(0),
    });
    APPS.with(|apps| {
        let mut apps = apps.borrow_mut();
        apps.push(driver as Rc<dyn App>);
        apps.len() - 1
    })
}

/// The handle of a mounted component. Panics when it does not exist.
pub fn app(id: usize) -> Rc<dyn App> {
    APPS.with(|apps| apps.borrow()[id].clone())
}
