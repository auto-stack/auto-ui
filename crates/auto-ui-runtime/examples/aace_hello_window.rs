//! Live AutoUI display endpoint. The driver owns application state, supplies
//! the initial frame on stdin and replies once per AACE_EVENT.
//! Run with --live --title TITLE --evidence FILE [--hold-ms N].
use auto_ui_compiler::design_tokens::theme_tree::collect_named_themes;
use auto_ui_runtime::ui::{iced, style::theme, Component, Style, View};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Mutex, MutexGuard, OnceLock};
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
struct Frame {
    seq: u64,
    theme: String,
    dark: bool,
    bindings: HashMap<String, String>,
    view: Node,
}

fn accept(reply: Value, expected: u64) -> Result<Frame, String> {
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
    let palette = theme::lookup_theme_tree(&frame.theme)
        .ok_or_else(|| format!("unknown theme {:?}", frame.theme))?;
    // Commit the theme only after the entire reply has been checked.
    theme::set_theme_tree(palette);
    theme::set_dark_mode(frame.dark);
    Ok(frame)
}

fn read_frame() -> Result<Value, String> {
    let mut line = String::new();
    if io::stdin()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?
        == 0
    {
        return Err("driver closed stdin".into());
    }
    serde_json::from_str(&line).map_err(|e| e.to_string())
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    Event(String),
}

struct Session {
    current: Frame,
    send: mpsc::Sender<Value>,
    replies: mpsc::Receiver<Result<Value, String>>,
    events: Vec<String>,
    answered: u64,
    errors: Vec<Value>,
    frames: u64,
    hold: Duration,
    first_tick: Option<Instant>,
}

impl Session {
    fn open(current: Frame, hold: Duration) -> Self {
        let (send, requests) = mpsc::channel::<Value>();
        let (respond, replies) = mpsc::channel();
        // Serialize exchanges off the UI thread so painting and window close
        // remain responsive while an AAV evaluation is pending.
        std::thread::spawn(move || {
            for request in requests {
                let reply = {
                    let mut out = io::stdout().lock();
                    writeln!(out, "AACE_EVENT {request}").and_then(|_| out.flush())
                }
                .map_err(|e| e.to_string())
                .and_then(|_| read_frame());
                if respond.send(reply).is_err() {
                    break;
                }
            }
        });
        Self {
            current,
            send,
            replies,
            hold,
            events: vec![],
            answered: 0,
            errors: vec![],
            frames: 0,
            first_tick: None,
        }
    }

    fn update(&mut self, msg: Message) {
        if let Message::Event(event) = msg {
            let seq = self.events.len() + 1;
            if self.send.send(json!({"event": event, "seq": seq})).is_ok() {
                self.events.push(event);
            } else {
                self.errors
                    .push(json!({"seq":seq, "error":"driver unavailable"}));
            }
            return;
        }
        if let Ok(reply) = self.replies.try_recv() {
            self.answered += 1;
            match reply.and_then(|value| accept(value, self.answered)) {
                Ok(frame) => self.current = frame,
                Err(error) => {
                    eprintln!("AACE reply {} rejected: {error}", self.answered);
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
        Some(25)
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

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (mut title, mut evidence) = (None, None);
    let mut live = false;
    let mut hold = Duration::ZERO;
    while let Some(flag) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("missing value for {flag}"))
        };
        match flag.as_str() {
            "--live" => live = true,
            "--title" => title = Some(value()?),
            "--evidence" => evidence = Some(PathBuf::from(value()?)),
            "--hold-ms" => {
                hold = Duration::from_millis(value()?.parse().map_err(|_| "invalid --hold-ms")?)
            }
            _ => return Err(format!("unknown argument {flag}")),
        }
    }
    if !live {
        return Err("missing --live".into());
    }
    let title = title.ok_or("missing --title")?;
    let path = evidence.ok_or("missing --evidence")?;
    let palettes = collect_named_themes(
        Path::new("packages/themes/themes.at"),
        include_str!("../../../packages/themes/themes.at"),
    )
    .map_err(|e| format!("cannot load bundled themes: {e:?}"))?;
    theme::register_theme_trees(palettes);
    let initial = accept(read_frame()?, 0)?;
    SESSION.get_or_init(|| Mutex::new(Session::open(initial, hold)));
    iced::renderer::host_exit_window_begin();
    iced::run_app_with_title::<LiveWindow>(Some(&title))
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
    std::fs::write(&path, evidence.to_string())
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}
