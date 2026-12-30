//! Controls, theme validation and window lifecycle shared by the two launchers.
use auto_ui_compiler::design_tokens::theme_tree::ThemeTree;
use auto_ui_runtime::ui::{iced, style::theme, Component, Style, View};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Node {
    Col {
        children: Vec<Node>,
        #[serde(skip_serializing_if = "Option::is_none")]
        style: Option<String>,
    },
    Row {
        children: Vec<Node>,
        #[serde(skip_serializing_if = "Option::is_none")]
        style: Option<String>,
    },
    Text {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        style: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        selectable: Option<bool>,
    },
    Button {
        text: String,
        event: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        style: Option<String>,
    },
}

impl Node {
    fn validate(&self) -> Result<(), String> {
        let style = match self {
            Self::Col { children, style } | Self::Row { children, style } => {
                for child in children {
                    child.validate()?;
                }
                style
            }
            Self::Button { event, style, .. } => {
                if event.trim().is_empty() {
                    return Err("missing button event".into());
                }
                style
            }
            Self::Text { style, .. } => style,
        };
        if let Some(classes) = style {
            let (_, unknown) = Style::parse_reported(classes);
            if !unknown.is_empty() {
                return Err(format!("unsupported style classes: {unknown:?}"));
            }
        }
        Ok(())
    }

    fn render(&self) -> View<Message> {
        match self {
            Self::Col { children, style } | Self::Row { children, style } => {
                let mut layout = if matches!(self, Self::Col { .. }) {
                    View::col()
                } else {
                    View::row()
                };
                if let Some(classes) = style {
                    layout = layout.style(classes);
                }
                for child in children {
                    layout = layout.child(child.render());
                }
                layout.build()
            }
            Self::Text {
                text,
                style,
                selectable,
            } => View::Text {
                content: text.clone(),
                style: style
                    .as_deref()
                    .map(|s| Style::parse(s).expect("validated text style")),
                selectable: selectable.unwrap_or(false),
            },
            Self::Button { text, event, style } => View::button_styled(
                text,
                Message::Event(event.clone()),
                style.as_deref().unwrap_or_default(),
            ),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Frame {
    seq: u64,
    theme: String,
    dark: bool,
    bindings: HashMap<String, String>,
    view: Node,
    #[serde(flatten)]
    extra: serde_json::Map<String, Value>,
}

pub fn validate(reply: Value, expected: u64) -> Result<Frame, String> {
    if reply["seq"].as_u64() != Some(expected) {
        return Err(format!(
            "expected seq {expected}, received {}",
            reply["seq"]
        ));
    }
    if let Some(error) = reply.get("error") {
        return Err(error.as_str().unwrap_or("invalid driver error").to_owned());
    }
    let frame: Frame = serde_json::from_value(reply).map_err(|e| e.to_string())?;
    frame.view.validate()?;
    if frame
        .bindings
        .iter()
        .any(|(key, event)| key.is_empty() || event.trim().is_empty())
    {
        return Err("empty binding".into());
    }

    if theme::lookup_theme_tree(&frame.theme).is_none() {
        return Err(format!("unknown theme {:?}", frame.theme));
    }
    Ok(frame)
}

impl Frame {
    fn activate(&self) {
        let palette = theme::lookup_theme_tree(&self.theme).expect("validated theme");
        theme::set_theme_tree(palette);
        theme::set_dark_mode(self.dark);
    }
}

pub type Reply = Result<Frame, String>;

/// A synchronous backend returns a reply from event(). An asynchronous
/// backend queues the request and supplies its reply later via poll().
pub trait Backend: Send {
    fn initial(&mut self) -> Reply;
    fn event(&mut self, seq: u64, event: &str) -> Option<Reply>;
    fn polling(&self) -> bool {
        false
    }
    fn poll(&mut self, _expected: u64) -> Option<Reply> {
        None
    }
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    Event(String),
}

struct Session {
    current: Frame,
    backend: Box<dyn Backend>,
    events: Vec<String>,
    answered: u64,
    errors: Vec<Value>,
    frames: u64,
    hold: Duration,
    first_tick: Option<Instant>,
}

impl Session {
    fn update(&mut self, msg: Message) {
        let reply = match msg {
            Message::Event(event) => {
                let reply = self.backend.event(self.events.len() as u64 + 1, &event);
                self.events.push(event);
                reply
            }
            Message::Tick => self.backend.poll(self.answered + 1),
        };
        if let Some(reply) = reply {
            self.answered += 1;
            match reply {
                Ok(frame) => {
                    frame.activate();
                    self.current = frame;
                }
                Err(error) => {
                    eprintln!("AutoUI reply {} rejected: {error}", self.answered);
                    self.errors
                        .push(json!({"seq": self.answered, "error": error}));
                }
            }
        }
        if !self.hold.is_zero()
            && self.first_tick.get_or_insert_with(Instant::now).elapsed() >= self.hold
        {
            iced::renderer::request_host_exit();
        }
    }
}

static SESSION: OnceLock<Mutex<Session>> = OnceLock::new();

fn session() -> MutexGuard<'static, Session> {
    SESSION.get().expect("initial frame").lock().unwrap()
}

#[derive(Debug, Default)]
struct LiveWindow;

impl Component for LiveWindow {
    type Msg = Message;

    fn tick_interval_ms(&self) -> Option<u32> {
        let state = session();
        (!state.hold.is_zero() || state.backend.polling()).then_some(25)
    }

    fn tick_msg(&self) -> Option<Message> {
        Some(Message::Tick)
    }

    fn key_bindings(&self) -> HashMap<String, String> {
        session().current.bindings.clone()
    }

    fn key_message(&self, key: &str) -> Option<Message> {
        session()
            .current
            .bindings
            .get(key)
            .cloned()
            .map(Message::Event)
    }

    fn on(&mut self, msg: Message) {
        session().update(msg);
    }

    fn view(&self) -> View<Message> {
        let mut state = session();
        // The window surface follows the active palette even when the
        // application's root only specifies layout (e.g. a shrink-fit column).
        let view = View::col()
            .style("w-full h-full bg-background text-foreground")
            .child(state.current.view.render())
            .build();
        state.frames += 1;
        view
    }
}

pub fn run(
    title: &str,
    hold: Duration,
    palettes: BTreeMap<String, ThemeTree>,
    mut backend: impl Backend + 'static,
) -> Result<Value, String> {
    theme::register_theme_trees(palettes);
    let current = backend.initial()?;
    current.activate();
    SESSION
        .set(Mutex::new(Session {
            current,
            backend: Box::new(backend),
            hold,
            events: vec![],
            answered: 0,
            errors: vec![],
            frames: 0,
            first_tick: None,
        }))
        .map_err(|_| "a session is already active")?;
    iced::renderer::host_exit_window_begin();
    iced::run_app_with_title::<LiveWindow>(Some(title))
        .map_err(|e| format!("window failed: {e:?}"))?;
    let state = session();
    if state.frames == 0 {
        return Err("window closed before building a view".into());
    }
    let mut evidence = serde_json::to_value(&state.current).map_err(|e| e.to_string())?;
    evidence["title"] = json!(title);
    evidence["pid"] = json!(std::process::id());
    evidence["frames"] = json!(state.frames);
    evidence["frame_metric"] = json!("Component::view calls");
    evidence["events"] = json!(state.events);
    evidence["answered"] = json!(state.answered);
    evidence["errors"] = json!(state.errors);
    Ok(evidence)
}
