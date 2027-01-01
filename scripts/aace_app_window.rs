//! Desktop entry for a typed AACE App. Both checked code and palettes are link inputs.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod palette;

use app::{App, AppMsg};
use auto_host_runtime::host_runtime::storage;
use auto_ui_compiler::design_tokens::theme_tree::{ThemeTree, Tree};
use auto_ui_runtime::ui::desktop_storage::DesktopStorage;
use auto_ui_runtime::ui::{clipboard, iced, style::theme, vnode_converter, Component, View};
use palette::{Palettes, Token};
use serde_json::{json, Value};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

// Calculator display text is prose, even when a recipe asks for monospaced
// digits. Iced treats the shorthand as source code and colors its tokens.
fn display_text(value: impl Into<String>, classes: &str) -> View<AppMsg> {
    use auto_ui_runtime::ui::style::StyleClass;
    let mut text = View::text_styled(value, classes);
    if let View::Text {
        style: Some(style), ..
    } = &mut text
    {
        for class in &mut style.classes {
            if matches!(class, StyleClass::FontMono) {
                *class = StyleClass::FontFamily("mono".into());
            }
        }
    }
    text
}

static PREFERENCES: OnceLock<DesktopStorage> = OnceLock::new();

fn storage_get(key: &str) -> String {
    PREFERENCES
        .get()
        .and_then(|s| s.local(key))
        .unwrap_or_else(|| storage::shim_storage_get(key.into()))
}

fn storage_set(key: &str, value: &str) {
    if let Some(writer) = PREFERENCES.get() {
        writer.set(key, value);
    } else {
        storage::shim_storage_set(key.into(), value.into());
    }
}

// Statics are not dropped on shutdown. Also join if the main thread unwinds.
struct Drain;
impl Drop for Drain {
    fn drop(&mut self) {
        if let Some(writer) = PREFERENCES.get() {
            if let Err(error) = writer.finish() {
                eprintln!("Could not save preferences during shutdown: {error}");
            }
        }
    }
}

fn clipboard_get() -> String {
    clipboard::clipboard_get().unwrap_or_default()
}

fn clipboard_set(text: &str) -> bool {
    clipboard::clipboard_set(text)
}

static TRACE: OnceLock<Mutex<File>> = OnceLock::new();

fn tracing() -> bool {
    TRACE.get().is_some()
}

fn record_event(msg: &AppMsg, app: &App) {
    let (event, arg) = match json!(msg) {
        Value::String(name) => (name, Value::Null),
        Value::Object(map) => map.into_iter().next().expect("typed payload"),
        _ => unreachable!("expected a unit or one-payload message"),
    };
    record(&event, arg, app);
}

fn record_initial(app: &App) {
    if tracing() {
        record("Init", Value::Null, app);
    }
}

fn record(event: &str, arg: Value, app: &App) {
    if let Some(path) = std::env::var_os("AUTOUI_AACE_GRID_TRACE").filter(|s| !s.is_empty()) {
        // Counters reflect work through the preceding frame, before this event paints.
        let counts = iced::renderer::grid_metrics();
        let mut metrics = OpenOptions::new().append(true).create(true).open(path)
            .expect("open AUTOUI_AACE_GRID_TRACE");
        writeln!(metrics, "{}", json!({"event":event,"counts":counts}))
            .expect("write AUTOUI_AACE_GRID_TRACE");
    }
    // Never persist secure-input text, even on later events.
    let mut state = json!(app);
    for key in app::SENSITIVE_FIELDS {
        state[*key] = Value::Null;
    }
    let arg = if app::SENSITIVE_MESSAGES.contains(&event) {
        Value::Null
    } else {
        arg
    };
    let row = json!({"event":event, "arg":arg, "state":state, "pid":std::process::id()});
    let mut file = TRACE.get().unwrap().lock().unwrap();
    writeln!(file, "{}", row)
        .and_then(|_| file.flush())
        .expect("write AUTOUI_AACE_TRACE");
}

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

fn install_host() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = std::env::var_os("AUTOUI_AACE_TRACE").filter(|s| !s.is_empty()) {
        let path = PathBuf::from(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        TRACE
            .set(Mutex::new(file))
            .expect("initialize tracing once");
    }
    auto_host_runtime::set_ui_host_install_hook(auto_ui_runtime::install_ui_host_capabilities);
    auto_ui_runtime::install_ui_host_capabilities();
    let data: Palettes = serde_json::from_slice(include_bytes!("palettes.json"))?;
    theme::register_theme_trees(
        data.into_iter()
            .map(|(name, token)| {
                let raw = unpack(token);
                (name.clone(), ThemeTree { name, raw })
            })
            .collect(),
    );
    if let Some(tree) = theme::lookup_theme_tree(App::THEME) {
        theme::set_theme_tree(tree);
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arg = std::env::args_os().nth(1);
    if arg.as_deref() == Some(std::ffi::OsStr::new("--version")) {
        println!("{} {}", app::TITLE, app::VERSION);
        return Ok(());
    }
    let check = arg.as_deref() == Some(std::ffi::OsStr::new("--self-check"));
    let _scratch = if check {
        let dir = tempfile::tempdir()?;
        std::env::set_var("AUTO_VM_STORAGE_FILE", dir.path().join("state.json"));
        Some(dir)
    } else {
        if std::env::var_os("AUTO_VM_STORAGE_FILE").is_none() {
            let root = std::env::var_os("LOCALAPPDATA")
                .or_else(|| std::env::var_os("XDG_STATE_HOME"))
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state"))
                });
            if let Some(root) = root {
                let dir = root.join(app::PACKAGE_ID);
                fs::create_dir_all(&dir)?;
                std::env::set_var("AUTO_VM_STORAGE_FILE", dir.join("state.json"));
            }
        }
        None
    };
    if let Some(file) = std::env::var_os("AUTO_VM_STORAGE_FILE").filter(|s| !s.is_empty()) {
        match DesktopStorage::open(file.into()) {
            Ok(writer) => {
                let _ = PREFERENCES.set(writer);
            }
            Err(error) => eprintln!("Using synchronous storage: {error}"),
        }
    }
    let _drain = Drain;
    let result = run_desktop(check);
    if let Some(writer) = PREFERENCES.get() {
        writer.finish()?;
    }
    result
}

fn run_desktop(check: bool) -> Result<(), Box<dyn std::error::Error>> {
    install_host()?;
    if check {
        return check_window().map_err(Into::into);
    }
    if std::env::var_os("AUTO_VM_WINDOW").is_none() {
        std::env::set_var("AUTO_VM_WINDOW", app::WINDOW);
    }
    // TickWrap starts the opt-in MCP server when AUTOUI_MCP_PORT is set.
    iced::run_app_with_title::<App>(Some(app::TITLE)).map_err(|err| err.to_string().into())
}
