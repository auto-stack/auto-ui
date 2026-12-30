//! Live AutoUI display endpoint. The driver owns application state, supplies
//! the initial frame on stdin and replies once per AACE_EVENT.
//! Run with --live --title TITLE --evidence FILE [--hold-ms N].

#[path = "aace_hello_window/window.rs"]
mod window;

use auto_ui_compiler::design_tokens::theme_tree::collect_named_themes;
use serde_json::{json, Value};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;
use window::{validate, Backend, Reply};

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

struct LiveDriver {
    send: mpsc::Sender<Value>,
    replies: mpsc::Receiver<Result<Value, String>>,
}

impl LiveDriver {
    fn open() -> Self {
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
        Self { send, replies }
    }
}

impl Backend for LiveDriver {
    fn initial(&mut self) -> Reply {
        validate(read_frame()?, 0)
    }

    fn event(&mut self, seq: u64, event: &str) -> Option<Reply> {
        match self.send.send(json!({"event":event,"seq":seq})) {
            Ok(()) => None,
            Err(_) => Some(Err("driver unavailable".into())),
        }
    }

    fn polling(&self) -> bool {
        true
    }

    fn poll(&mut self, expected: u64) -> Option<Reply> {
        self.replies
            .try_recv()
            .ok()
            .map(|reply| reply.and_then(|raw| validate(raw, expected)))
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
    let evidence = window::run(&title, hold, palettes, LiveDriver::open())?;
    std::fs::write(&path, evidence.to_string())
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}
