//! PLAN-286 real-window probe: a window with a CJK label, a media area that
//! republishes a new poster frame every tick, and a clickable button.
//!
//! Run with (ui-iced):
//!   PLAN286_OUT=<report.json> PLAN286_HOLD_MS=4000 \
//!   WINIT_X11_SCALE_FACTOR=1.0 ICED_BACKEND=tiny-skia \
//!   cargo run -p auto-ui-runtime --example plan286_scale_window --features ui-iced
//!
//! The report carries the scale factor the window actually received from the
//! system, the redraws it painted, the frames it published, button clicks, and
//! the renderer that drew it. The window closes itself after the hold.

use auto_ui_runtime::ui::iced::renderer::IntoIcedElement;
use auto_ui_runtime::ui::{media_poster, View};
use iced::window;
use iced::{Size, Subscription, Task};
use std::time::{Duration, Instant};

const FW: u32 = 320;
const FH: u32 = 180;
const SRC: &str = "plan286-probe";

#[derive(Debug, Default)]
struct Probe {
    clicks: u32,
    published: u32,
    redraws: u32,
    scale: Option<f32>,
    backend: String,
    adapter_name: String,
    adapter_backend: String,
    adapter_device_type: String,
    started: Option<Instant>,
}

#[derive(Debug, Clone, Copy)]
enum Message {
    Tick,
    Redrawn,
    Click,
    Scale(f32),
    Latest(Option<window::Id>),
    CloseRequested,
}

fn frame(n: u8) -> Vec<u8> {
    let mut v = vec![0u8; (FW * FH * 4) as usize];
    for (i, px) in v.chunks_exact_mut(4).enumerate() {
        px[0] = n;
        px[1] = (i as u8).wrapping_add(n);
        px[2] = 255 - n;
        px[3] = 255;
    }
    v
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn probe_adapter(backend: &str) -> (String, String, String) {
    if backend == "tiny-skia" {
        return ("tiny-skia".into(), "software".into(), "Cpu".into());
    }
    let instance = iced_wgpu::wgpu::Instance::new(&iced_wgpu::wgpu::InstanceDescriptor::default());
    let adapter = iced::futures::executor::block_on(instance.request_adapter(
        &iced_wgpu::wgpu::RequestAdapterOptions::default(),
    ));
    match adapter {
        Ok(adapter) => {
            let info = adapter.get_info();
            (
                info.name,
                format!("{:?}", info.backend),
                format!("{:?}", info.device_type),
            )
        }
        Err(_) => {
            let first = instance.enumerate_adapters(iced_wgpu::wgpu::Backends::all()).into_iter().next();
            match first {
                Some(adapter) => {
                    let info = adapter.get_info();
                    (
                        info.name,
                        format!("{:?}", info.backend),
                        format!("{:?}", info.device_type),
                    )
                }
                None => ("unavailable".into(), "unknown".into(), "Other".into()),
            }
        }
    }
}

fn report(probe: &Probe) -> String {
    let scale = probe
        .scale
        .map(|s| s.to_string())
        .unwrap_or_else(|| "null".into());
    format!(
        "{{\"backend\":\"{}\",\"adapter_name\":\"{}\",\"adapter_backend\":\"{}\",\"adapter_device_type\":\"{}\",\"scale_factor\":{scale},\"redraws\":{},\"frames_published\":{},\"clicks\":{},\"elapsed_ms\":{}}}",
        json_escape(&probe.backend),
        json_escape(&probe.adapter_name),
        json_escape(&probe.adapter_backend),
        json_escape(&probe.adapter_device_type),
        probe.redraws,
        probe.published,
        probe.clicks,
        probe.started.map(|s| s.elapsed().as_millis()).unwrap_or(0)
    )
}

fn write_report(probe: &Probe) {
    let json = report(probe);
    println!("PLAN286 {json}");
    if let Ok(path) = std::env::var("PLAN286_OUT") {
        if let Some(parent) = std::path::Path::new(&path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, format!("{json}\n"));
    }
    media_poster::clear(SRC);
}

fn update(probe: &mut Probe, message: Message) -> Task<Message> {
    match message {
        Message::Tick => {
            probe.published += 1;
            assert!(media_poster::publish(
                SRC,
                FW,
                FH,
                frame(probe.published as u8)
            ));
            let hold: u64 = std::env::var("PLAN286_HOLD_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(4000);
            match probe.started {
                Some(start) if start.elapsed() >= Duration::from_millis(hold) => {
                    write_report(probe);
                    window::latest().and_then(window::close)
                }
                _ => Task::none(),
            }
        }
        Message::Redrawn => {
            probe.redraws += 1;
            Task::none()
        }
        Message::Click => {
            probe.clicks += 1;
            Task::none()
        }
        Message::Scale(scale) => {
            probe.scale = Some(scale);
            Task::none()
        }
        Message::Latest(Some(id)) => window::scale_factor(id).map(Message::Scale),
        Message::Latest(None) => Task::none(),
        Message::CloseRequested => {
            write_report(probe);
            window::latest().and_then(window::close)
        }
    }
}

fn view(probe: &Probe) -> iced::Element<'_, Message> {
    let mut view = View::col()
        .padding(16)
        .spacing(12)
        .child(View::text("中文缩放命中 PLAN-286"))
        .child(
            View::container(View::Video {
                src: SRC.to_string(),
                paused: true,
                position: Some(0.0),
                seek_revision: None,
                tracking: None,
                volume: 100,
                muted: true,
                rate: 1.0,
                label: "probe".to_string(),
                on_time_update: None,
                on_loaded_metadata: None,
                on_play_state: None,
                on_ended: None,
                on_media_error: None,
                media_key: None,
                style: None,
                controls: false,
            })
            .width(480)
            .height(270)
            .build(),
        )
        .child(View::button("点击").on_click(|_| Message::Click).build())
        .child(View::text(format!(
            "scale {} redraws {} frames {} clicks {}",
            probe
                .scale
                .map(|s| s.to_string())
                .unwrap_or_else(|| "?".into()),
            probe.redraws,
            probe.published,
            probe.clicks
        )))
        .build();
    view.into_iced()
}

fn subscribe(_: &Probe) -> Subscription<Message> {
    Subscription::batch([
        window::frames().map(|_| Message::Redrawn),
        iced::time::every(Duration::from_millis(41)).map(|_| Message::Tick),
        window::close_requests().map(|_| Message::CloseRequested),
    ])
}

fn main() -> iced::Result {
    iced::application(
        || {
            let backend = std::env::var("ICED_BACKEND").unwrap_or_else(|_| "wgpu".into());
            let (adapter_name, adapter_backend, adapter_device_type) = probe_adapter(&backend);
            (
                Probe {
                    started: Some(Instant::now()),
                    backend,
                    adapter_name,
                    adapter_backend,
                    adapter_device_type,
                    ..Probe::default()
                },
                window::latest().map(Message::Latest),
            )
        },
        update,
        view,
    )
    .title("PLAN-286 scale probe")
    .window_size(Size::new(640.0, 420.0))
    .subscription(subscribe)
    .run()
}
