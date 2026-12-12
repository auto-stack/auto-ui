//! Unified 2D desktop game window & headless oracle runner (`age.game2d/1`).

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use agp::renderer::{GpuDevice, WindowTarget};
use autographics_auto_driver::window2d::{Game2dAction, Window2dSession};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

struct CliArgs {
    project: PathBuf,
    script: Option<PathBuf>,
    out_dir: Option<PathBuf>,
    report: Option<PathBuf>,
    window: bool,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = env::args().skip(1);
    let mut project = None;
    let mut script = None;
    let mut out_dir = None;
    let mut report = None;
    let mut window = false;

    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--project" => project = Some(PathBuf::from(args.next().ok_or("missing --project")?)),
            "--script" => script = Some(PathBuf::from(args.next().ok_or("missing --script")?)),
            "--out-dir" => out_dir = Some(PathBuf::from(args.next().ok_or("missing --out-dir")?)),
            "--report" => report = Some(PathBuf::from(args.next().ok_or("missing --report")?)),
            "--window" => window = true,
            other => return Err(format!("unknown flag: {other}")),
        }
    }

    Ok(CliArgs {
        project: project.ok_or("missing --project <dir>")?,
        script,
        out_dir,
        report,
        window,
    })
}

fn run_headless(args: &CliArgs) -> Result<(), String> {
    let mut session = Window2dSession::load(&args.project)?;
    let script_path = args.script.clone().or_else(|| {
        let p = args.project.join("actions.json");
        p.is_file().then_some(p)
    });
    let actions: Vec<Game2dAction> = if let Some(path) = script_path {
        let bytes = fs::read(&path).map_err(|e| format!("read script {}: {e}", path.display()))?;
        serde_json::from_slice(&bytes).map_err(|e| format!("parse script: {e}"))?
    } else {
        vec![Game2dAction::Capture {
            label: "frame".into(),
        }]
    };
    let out_dir = args
        .out_dir
        .clone()
        .unwrap_or_else(|| args.project.join("out"));
    let gpu = GpuDevice::new().map_err(|e| format!("GpuDevice: {e}"))?;
    let report = session.run_script(&gpu, &actions, &out_dir)?;
    let report_json =
        serde_json::to_string_pretty(&report).map_err(|e| format!("serialize report: {e}"))?;
    let report_path = args
        .report
        .clone()
        .unwrap_or_else(|| out_dir.join("report.json"));
    fs::write(&report_path, &report_json)
        .map_err(|e| format!("write report {}: {e}", report_path.display()))?;
    println!("{report_json}");
    Ok(())
}

struct Window2dApp {
    session: Window2dSession,
    gpu: Option<GpuDevice>,
    window: Option<Arc<Window>>,
    target: Option<WindowTarget>,
    keys: HashSet<KeyCode>,
    last_tick: std::time::Instant,
}

impl ApplicationHandler for Window2dApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(format!("AGE 2D — {}", self.session.title))
            .with_inner_size(LogicalSize::new(
                self.session.viewport[0] as f64,
                self.session.viewport[1] as f64,
            ));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let size = window.inner_size();
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = WindowTarget::new(&gpu, Arc::clone(&window), size.width.max(1), size.height.max(1))
            .expect("WindowTarget");
        self.gpu = Some(gpu);
        self.target = Some(target);
        self.window = Some(window);
        self.last_tick = std::time::Instant::now();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            if code == KeyCode::Escape {
                                event_loop.exit();
                                return;
                            }
                            if code == KeyCode::Space || code == KeyCode::KeyJ {
                                self.session.jump(None);
                            }
                            self.keys.insert(code);
                        }
                        ElementState::Released => {
                            self.keys.remove(&code);
                        }
                    }
                }
            }
            WindowEvent::Resized(size) => {
                if let (Some(gpu), Some(target)) = (&self.gpu, &mut self.target) {
                    let _ = target.handle_resize(gpu, size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => {
                let now = std::time::Instant::now();
                let dt = (now - self.last_tick).as_secs_f32().clamp(0.0, 0.05);
                self.last_tick = now;

                let mut dx = 0.0f32;
                let mut dy = 0.0f32;
                if self.keys.contains(&KeyCode::KeyA) || self.keys.contains(&KeyCode::ArrowLeft) {
                    dx -= 1.0;
                }
                if self.keys.contains(&KeyCode::KeyD) || self.keys.contains(&KeyCode::ArrowRight) {
                    dx += 1.0;
                }
                if self.keys.contains(&KeyCode::KeyW) || self.keys.contains(&KeyCode::ArrowUp) {
                    dy -= 1.0;
                }
                if self.keys.contains(&KeyCode::KeyS) || self.keys.contains(&KeyCode::ArrowDown) {
                    dy += 1.0;
                }
                let _ = self.session.step_player(dx, dy, dt);

                if let (Some(gpu), Some(target)) = (&self.gpu, &mut self.target) {
                    let format = target.format();
                    let _ = target.present_frame(gpu, |view| {
                        let _ = self.session.render_to_view(gpu, format, view);
                    });
                }
                if let Some(win) = &self.window {
                    win.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    if args.window {
        let session = Window2dSession::load(&args.project).expect("load game2d project");
        let event_loop = EventLoop::new().expect("EventLoop");
        let mut app = Window2dApp {
            session,
            gpu: None,
            window: None,
            target: None,
            keys: HashSet::new(),
            last_tick: std::time::Instant::now(),
        };
        event_loop.run_app(&mut app).expect("run_app");
    } else if let Err(e) = run_headless(&args) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
