//! Rendering endpoint for the AACE Hello driver. The driver owns compilation,
//! AAV execution and provenance. This process receives only the display values.
//! Omit --hold-ms (or use 0) to keep the window open until the user closes it.

use auto_ui_compiler::design_tokens::theme_tree::collect_named_themes;
use auto_ui_runtime::ui::{iced, style::theme, Component, Style, View};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

struct Display {
    title: String,
    text: String,
    style: String,
    container_style: String,
    selectable: bool,
    theme: String,
    dark: bool,
    hold: Duration,
    evidence: PathBuf,
}

fn options() -> Result<Display, String> {
    let mut args = std::env::args().skip(1);
    let (mut title, mut text, mut evidence) = (None, None, None);
    let (mut style, mut container_style) = (String::new(), String::new());
    let (mut selectable, mut dark) = (false, false);
    let mut theme = "Auto".to_string();
    let mut hold = Duration::ZERO;
    while let Some(flag) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("missing value for {flag}"))
        };
        match flag.as_str() {
            "--title" => title = Some(value()?),
            "--text" => text = Some(value()?),
            "--evidence" => evidence = Some(PathBuf::from(value()?)),
            "--style" => style = value()?,
            "--container-style" => container_style = value()?,
            "--selectable" => selectable = true,
            "--theme" => theme = value()?,
            "--dark" => dark = true,
            "--hold-ms" => {
                hold = Duration::from_millis(value()?.parse().map_err(|_| "invalid --hold-ms")?)
            }
            _ => return Err(format!("unknown argument {flag}")),
        }
    }
    Ok(Display {
        title: title.ok_or("missing --title")?,
        text: text.ok_or("missing --text")?,
        evidence: evidence.ok_or("missing --evidence")?,
        style,
        container_style,
        selectable,
        theme,
        dark,
        hold,
    })
}

static DISPLAY: OnceLock<Display> = OnceLock::new();
static VIEWS: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Default)]
struct HelloWindow {
    first_tick: Option<Instant>,
}

impl Component for HelloWindow {
    type Msg = ();

    fn tick_interval_ms(&self) -> Option<u32> {
        (!DISPLAY.get().unwrap().hold.is_zero()).then_some(40)
    }

    fn tick_msg(&self) -> Option<()> {
        Some(())
    }

    fn on(&mut self, (): ()) {
        if self.first_tick.get_or_insert_with(Instant::now).elapsed() >= DISPLAY.get().unwrap().hold
        {
            iced::renderer::request_host_exit();
        }
    }

    fn view(&self) -> View<()> {
        let display = DISPLAY.get().unwrap();
        let text = View::Text {
            content: display.text.clone(),
            style: Style::parse(&display.style).ok(),
            selectable: display.selectable,
        };
        let view = View::col()
            .style(&display.container_style)
            .child(text)
            .build();
        VIEWS.fetch_add(1, Ordering::Relaxed);
        view
    }
}

fn main() -> Result<(), String> {
    let display = options()?;
    // Only the renderer's bundled palette is loaded here. There is no input
    // application path in this process.
    let palette = collect_named_themes(
        Path::new("packages/themes/themes.at"),
        include_str!("../../../packages/themes/themes.at"),
    )
    .map_err(|e| format!("cannot load bundled themes: {e:?}"))?
    .remove(&display.theme)
    .ok_or_else(|| format!("unknown theme {:?}", display.theme))?;
    theme::set_theme_tree(palette);
    theme::set_dark_mode(display.dark);
    for classes in [&display.style, &display.container_style] {
        let (_, unknown) = Style::parse_reported(classes);
        if !unknown.is_empty() {
            return Err(format!("unsupported style classes: {unknown:?}"));
        }
    }

    let display = DISPLAY.get_or_init(|| display);
    iced::renderer::host_exit_window_begin();
    iced::run_app_with_title::<HelloWindow>(Some(&display.title))
        .map_err(|e| format!("window failed: {e:?}"))?;

    let frames = VIEWS.load(Ordering::Relaxed);
    if frames == 0 {
        return Err("window closed before building a view".into());
    }
    let evidence = serde_json::json!({
        "title": display.title, "text": display.text, "frames": frames,
        "frame_metric": "Component::view calls", "pid": std::process::id(),
        "style": display.style, "container_style": display.container_style,
        "selectable": display.selectable, "theme": theme::theme_name(),
        "dark": theme::dark_mode(),
    });
    std::fs::write(&display.evidence, evidence.to_string())
        .map_err(|e| format!("cannot write {}: {e}", display.evidence.display()))
}
