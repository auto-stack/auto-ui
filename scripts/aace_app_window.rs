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

// The transaction keeps the previous model on a numeric or allocation fault.
// Reuse the package's existing localized error message.
fn calculation_limit(app: &mut App) {
    let message = app::eval_err_msg_lang("ERR:OVERFLOW".into(), app.lang.clone());
    if app.mode == "programmer" {
        app.perr = message;
    } else {
        app.error = message;
    }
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
    if let Some(path) = std::env::var_os("AUTOUI_AACE_GRID_TRACE").filter(|s| !s.is_empty()) {
        // Counters reflect work through the preceding frame, before this event paints.
        let counts = iced::renderer::grid_metrics();
        let mut metrics = OpenOptions::new().append(true).create(true).open(path)
            .expect("open AUTOUI_AACE_GRID_TRACE");
        writeln!(metrics, "{}", json!({"event":event,"counts":counts}))
            .expect("write AUTOUI_AACE_GRID_TRACE");
    }
    let row = json!({"event":event, "arg":arg, "state":app, "pid":std::process::id()});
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
    theme::set_theme_tree(theme::lookup_theme_tree(App::THEME).ok_or("missing application theme")?);
    Ok(())
}

// Drive the same controls as Iced, including the text callback with its own payload.
fn control(view: &View<AppMsg>, expected: &AppMsg, text: Option<&str>) -> Option<AppMsg> {
    match view {
        View::Button { onclick, .. } if onclick == expected => Some(onclick.clone()),
        View::Input {
            on_text: Some(cb), ..
        } => {
            let msg = cb.call(text?.to_owned());
            (&msg == expected).then_some(msg)
        }
        View::Column { children, .. }
        | View::Row { children, .. }
        | View::Grid {
            cells: children, ..
        } => children.iter().find_map(|v| control(v, expected, text)),
        View::Container { child, .. } | View::Scrollable { child, .. } => {
            control(child, expected, text)
        }
        _ => None,
    }
}

fn check_window() -> Result<(), String> {
    // The same shared lowering can be wrong on all three targets. Keep
    // independent oracles for both sides of nested short-circuit conditions.
    for (expr, expected) in [
        ("8/2", "OK:0:0:0:4"),
        ("8/0", "ERR:DIV0"),
        ("8%3", "OK:0:0:0:2"),
        ("8%0", "ERR:DIV0"),
    ] {
        let actual = app::p64_eval_expr(expr.into(), "DEC".into(), 64, false);
        if actual != expected {
            return Err(format!("programmer {expr}: {actual} != {expected}"));
        }
    }
    for (op, expected) in [("+", "8+"), ("-", "8/-")] {
        if app::append_op("8/".into(), op.into(), false, String::new()) != expected {
            return Err(format!("operator replacement failed for {op}"));
        }
    }
    let mut app = App::new();
    let click = |app: &mut App, expected: AppMsg, text: Option<&str>| -> Result<(), String> {
        let view = app.view();
        let msg = control(&view, &expected, text)
            .ok_or_else(|| format!("missing control for {expected:?}"))?;
        app.on(msg);
        Ok(())
    };
    click(&mut app, AppMsg::Digit(2), None)?;
    for key in ["+", "3", "Enter"] {
        app.on(app
            .key_message(key)
            .ok_or_else(|| format!("missing key {key}"))?);
    }
    if app.display != "5" {
        return Err(format!("keypad result {}", app.display));
    }
    for (expr, expected) in [("0.1+0.2", "0.3"), ("sqrt(81)", "9")] {
        click(&mut app, AppMsg::TogglePaste, None)?;
        click(&mut app, AppMsg::PasteChanged(expr.into()), Some(expr))?;
        click(&mut app, AppMsg::PasteEval, None)?;
        if app.display != expected || !app.error.is_empty() {
            return Err(format!("{expr}: {} {}", app.display, app.error));
        }
    }
    click(&mut app, AppMsg::SetMode("programmer".into()), None)?;
    click(&mut app, AppMsg::PToggleExpr, None)?;
    let expr = "0xFF & 0b1111";
    click(&mut app, AppMsg::PExprChanged(expr.into()), Some(expr))?;
    click(&mut app, AppMsg::PExprEval, None)?;
    if app.pdec() != "15" || !app.perr.is_empty() {
        return Err(format!("{expr}: {} {}", app.pdec(), app.perr));
    }
    let tree = vnode_converter::view_to_vtree(app.view());
    tree.validate()?;
    let reopened = App::new();
    if reopened.mode != "programmer" || reopened.hist_data.is_empty() {
        return Err("failed to restore profile".into());
    }
    println!("AutoCalc OK, {} view nodes", tree.node_count());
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
                let dir = root.join("auto-calc");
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
