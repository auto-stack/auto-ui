//! Independent desktop entry point. app.rs and palettes.json are build inputs.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod palette;
mod window;

use auto_ui_compiler::design_tokens::theme_tree::{ThemeTree, Tree};
use palette::{Palettes, Token};
use serde_json::json;
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;
use window::{Backend, Reply};

fn unpack(value: Token) -> Tree {
    match value {
        Token::Str(s) => Tree::Str(s),
        Token::Num(n) => Tree::Num(n),
        Token::Bool(b) => Tree::Bool(b),
        Token::Ref(path) => Tree::Ref(path),
        Token::Object(items) => Tree::Object(
            items
                .into_iter()
                .map(|(key, item)| (key, unpack(item)))
                .collect(),
        ),
        Token::Array(items) => Tree::Array(items.into_iter().map(unpack).collect()),
    }
}

struct NativeApp {
    app: app::App,
    trace: Option<File>,
    evidence: Option<PathBuf>,
}

impl NativeApp {
    fn prepare(&mut self, seq: u64, event: Option<&str>) -> Reply {
        // Stage model changes until the full view and theme validate.
        let mut next = self.app.clone();
        if let Some(event) = event {
            next.dispatch(event)?;
        }
        let mut value = next.frame(seq);
        if !value.is_object() {
            return Err("invalid application frame".into());
        }
        value["event"] = json!(event);
        let frame = window::validate(value, seq)?;
        if let Some(file) = &mut self.trace {
            serde_json::to_writer(&mut *file, &frame).map_err(|e| e.to_string())?;
            writeln!(file)
                .and_then(|_| file.flush())
                .map_err(|e| e.to_string())?;
        }
        self.app = next;
        Ok(frame)
    }
}

impl Backend for NativeApp {
    fn initial(&mut self) -> Reply {
        let frame = self.prepare(0, None)?;
        if let Some(path) = &self.evidence {
            let launch = json!({
                "title":app::TITLE, "pid": std::process::id(),
                "executable": std::env::current_exe().map_err(|e| e.to_string())?,
            });
            fs::write(path.with_file_name("launched.json"), launch.to_string())
                .map_err(|e| e.to_string())?;
        }
        Ok(frame)
    }

    fn event(&mut self, seq: u64, event: &str) -> Option<Reply> {
        Some(self.prepare(seq, Some(event)))
    }
}

fn main() -> Result<(), String> {
    if !app::WINDOW.is_empty() && std::env::var_os("AUTO_VM_WINDOW").is_none() {
        // Runs before the renderer creates worker threads.
        std::env::set_var("AUTO_VM_WINDOW", app::WINDOW);
    }
    let mut args = std::env::args_os().skip(1);
    let mut path = None;
    let mut hold = Duration::ZERO;
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--evidence") => {
                path = Some(PathBuf::from(args.next().ok_or("missing evidence path")?))
            }
            Some("--hold-ms") => {
                let ms = args.next().ok_or("missing hold time")?;
                hold = Duration::from_millis(
                    ms.to_string_lossy()
                        .parse()
                        .map_err(|_| "invalid hold time")?,
                );
            }
            _ => return Err(format!("unknown argument {flag:?}")),
        }
    }

    let trace = if let Some(path) = &path {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        Some(File::create(path.with_file_name("frames.jsonl")).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let backend = NativeApp {
        app: app::App::new(),
        trace,
        evidence: path.clone(),
    };
    let data: Palettes = serde_json::from_slice(include_bytes!("palettes.json"))
        .map_err(|e| format!("invalid compiled palette: {e}"))?;
    let palettes = data
        .into_iter()
        .map(|(name, token)| {
            let raw = unpack(token);
            (name.clone(), ThemeTree { name, raw })
        })
        .collect();
    let receipt = window::run(app::TITLE, hold, palettes, backend)?;
    if let Some(path) = path {
        fs::write(&path, receipt.to_string())
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(())
}
