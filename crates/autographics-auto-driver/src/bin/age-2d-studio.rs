//! `age-2d-studio` CLI & live desktop workbench runner (`W2D-17`).
//!
//! - Headless authoring scripts: `age-2d-studio --work-dir <dir> --script <studio_script.json>`
//! - Live interactive desktop GUI: `age-2d-studio --project <dir> --window`
//! - Open directly in the outdoor editor: `age-2d-studio --project <dir> --environment`

use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use agp::renderer::{GpuDevice, WindowTarget};
use autographics_auto_driver::studio2d::{
    PckPackager, Studio2dAction, Studio2dSession, Studio2dWorkbench, StudioUiMsg, StudioViewMode,
};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{Window, WindowId};

struct CliArgs {
    work_dir: PathBuf,
    used_project_flag: bool,
    script: Option<PathBuf>,
    out_dir: Option<PathBuf>,
    report: Option<PathBuf>,
    export_exe: Option<PathBuf>,
    template_exe: Option<PathBuf>,
    window: bool,
    environment: bool,
    lsp: bool,
    dap: bool,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = env::args().skip(1);
    let mut work_dir = None;
    let mut used_project_flag = false;
    let mut script = None;
    let mut out_dir = None;
    let mut report = None;
    let mut export_exe = None;
    let mut template_exe = None;
    let mut window = false;
    let mut environment = false;
    let mut lsp = false;
    let mut dap = false;

    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--work-dir" => {
                work_dir = Some(PathBuf::from(args.next().ok_or("missing --work-dir")?));
            }
            "--project" => {
                work_dir = Some(PathBuf::from(args.next().ok_or("missing --project")?));
                used_project_flag = true;
            }
            "--script" => script = Some(PathBuf::from(args.next().ok_or("missing --script")?)),
            "--out-dir" => out_dir = Some(PathBuf::from(args.next().ok_or("missing --out-dir")?)),
            "--report" => report = Some(PathBuf::from(args.next().ok_or("missing --report")?)),
            "--export-exe" => {
                export_exe = Some(PathBuf::from(args.next().ok_or("missing --export-exe")?));
            }
            "--template-exe" => {
                template_exe = Some(PathBuf::from(args.next().ok_or("missing --template-exe")?));
            }
            "--window" => window = true,
            "--environment" => environment = true,
            "--lsp" => lsp = true,
            "--dap" => dap = true,
            other => return Err(format!("unknown flag: {other}")),
        }
    }

    Ok(CliArgs {
        work_dir: if lsp || dap {
            work_dir.unwrap_or_else(|| PathBuf::from("."))
        } else {
            work_dir.ok_or("missing --work-dir <dir> or --project <dir>")?
        },
        used_project_flag,
        script,
        out_dir,
        report,
        export_exe,
        template_exe,
        window,
        environment,
        lsp,
        dap,
    })
}

fn run_headless(cli: &CliArgs) -> Result<(), String> {
    let script_path = cli
        .script
        .clone()
        .unwrap_or_else(|| cli.work_dir.join("studio_script.json"));
    let out_dir = cli.out_dir.clone().unwrap_or_else(|| cli.work_dir.join("out"));
    let report_path = cli.report.clone().unwrap_or_else(|| out_dir.join("report.json"));

    let script_bytes = fs::read(&script_path)
        .map_err(|e| format!("read script {}: {e}", script_path.display()))?;
    let actions: Vec<Studio2dAction> =
        serde_json::from_slice(&script_bytes).map_err(|e| format!("parse script: {e}"))?;

    let gpu = GpuDevice::new().map_err(|e| format!("GpuDevice: {e}"))?;
    let mut session = Studio2dSession::new(&cli.work_dir)?;
    let rep = session.run_script(&gpu, &actions, &out_dir)?;

    let rep_json = serde_json::to_string_pretty(&rep).map_err(|e| format!("report json: {e}"))?;
    if let Some(parent) = report_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create report dir: {e}"))?;
    }
    fs::write(&report_path, &rep_json)
        .map_err(|e| format!("write report {}: {e}", report_path.display()))?;
    println!("{rep_json}");
    Ok(())
}

struct Studio2dApp {
    session: Studio2dSession,
    workbench: Studio2dWorkbench,
    gpu: Option<GpuDevice>,
    window: Option<Arc<Window>>,
    target: Option<WindowTarget>,
    ctrl_down: bool,
    shift_down: bool,
    alt_down: bool,
}

impl ApplicationHandler for Studio2dApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(format!("AGE 2D Studio 8.0 — {}", self.session.ui.project_title))
            .with_inner_size(LogicalSize::new(1280.0, 760.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let size = window.inner_size();
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = WindowTarget::new(&gpu, Arc::clone(&window), size.width.max(1), size.height.max(1))
            .expect("WindowTarget");
        self.gpu = Some(gpu);
        self.target = Some(target);
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::CursorMoved { position, .. } => {
                self.workbench.on_cursor_moved(
                    &mut self.session,
                    position.x as f32,
                    position.y as f32,
                );
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => {
                        self.workbench
                            .on_mouse_button(&mut self.session, true, false, pressed);
                    }
                    MouseButton::Middle => {
                        self.workbench
                            .on_mouse_button(&mut self.session, false, true, pressed);
                    }
                    _ => {}
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_x, y) => y,
                    MouseScrollDelta::PixelDelta(p) => (p.y / 32.0) as f32,
                };
                self.workbench.on_mouse_wheel(&mut self.session, dy);
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.ctrl_down = mods.state().control_key();
                self.shift_down = mods.state().shift_key();
                self.alt_down = mods.state().alt_key();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state == ElementState::Pressed;
                let code_name = match event.physical_key {
                    PhysicalKey::Code(code) => format!("{code:?}"),
                    _ => "Unidentified".to_string(),
                };
                self.workbench.on_winit_keyboard(
                    &mut self.session,
                    &code_name,
                    event.text.as_deref(),
                    pressed,
                    event.repeat,
                    self.ctrl_down,
                    self.shift_down,
                    self.alt_down,
                );
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::Resized(size) => {
                if let (Some(gpu), Some(target)) = (&self.gpu, &mut self.target) {
                    let _ = target.handle_resize(gpu, size.width, size.height);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                if let (Some(gpu), Some(target), Some(win)) =
                    (&self.gpu, &mut self.target, &self.window)
                {
                    let sz = win.inner_size();
                    let format = target.format();
                    let _ = target.present_frame(gpu, |view| {
                        let _ = self.workbench.render_to_view(
                            gpu,
                            &mut self.session,
                            format,
                            view,
                            sz.width.max(1),
                            sz.height.max(1),
                        );
                    });
                    win.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn run_window(cli: &CliArgs) -> Result<(), String> {
    let mut session = Studio2dSession::new(&cli.work_dir)?;
    if cli.work_dir.join("project.json").is_file() {
        session.open_project()?;
    }
    if cli.environment {
        session.apply_ui_msg(StudioUiMsg::SetViewMode(StudioViewMode::Environment))?;
    }
    let event_loop = EventLoop::new().map_err(|e| format!("EventLoop: {e}"))?;
    let mut app = Studio2dApp {
        session,
        workbench: Studio2dWorkbench::new(),
        gpu: None,
        window: None,
        target: None,
        ctrl_down: false,
        shift_down: false,
        alt_down: false,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("studio event loop: {e}"))
}

fn run_export_exe(cli: &CliArgs, out_exe: &PathBuf) -> Result<(), String> {
    let title = fs::read_to_string(cli.work_dir.join("project.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("title").and_then(|t| t.as_str()).map(ToString::to_string))
        .unwrap_or_else(|| {
            cli.work_dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("AGEGame")
                .to_string()
        });
    let template = match &cli.template_exe {
        Some(p) => p.clone(),
        None => PckPackager::find_runtime_template_exe()?,
    };
    let manifest = PckPackager::export_standalone_exe(&cli.work_dir, &title, &template, out_exe)?;
    let out_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("serialize manifest: {e}"))?;
    println!("{out_json}");
    Ok(())
}

fn run() -> Result<(), String> {
    let cli = parse_args()?;
    if cli.lsp {
        return autographics_auto_driver::studio2d::script_lsp::run_stdio();
    }
    if cli.dap {
        return autographics_auto_driver::studio2d::script_dap::run_stdio();
    }
    if let Some(out_exe) = &cli.export_exe {
        return run_export_exe(&cli, out_exe);
    }
    let open_live_gui = cli.window || cli.environment
        || (cli.used_project_flag
            && cli.script.is_none()
            && !cli.work_dir.join("studio_script.json").is_file());
    if open_live_gui {
        run_window(&cli)
    } else {
        run_headless(&cli)
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        std::process::exit(2);
    }
}
