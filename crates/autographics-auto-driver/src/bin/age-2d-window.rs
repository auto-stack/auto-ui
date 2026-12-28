//! Unified 2D desktop game window & headless oracle runner (`age.game2d/1`).

use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use agp::assets::PckAssetSource;
use agp::input2d::{default_gamepad_backend, GamepadBackend};
use agp::renderer::{GpuDevice, WindowTarget};
use autographics_auto_driver::window2d::{Game2dAction, Window2dSession, WorldPointer};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

#[path = "age_2d_boot/mod.rs"]
mod startup;

struct CliArgs {
    staged: bool,
    loading_report: Option<PathBuf>,
    project: Option<PathBuf>,
    pck: Option<PathBuf>,
    script: Option<PathBuf>,
    out_dir: Option<PathBuf>,
    report: Option<PathBuf>,
    window: bool,
    record: Option<PathBuf>,
    replay: Option<PathBuf>,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = env::args().skip(1);
    let mut staged = false;
    let mut loading_report = None;
    let mut project = None;
    let mut pck = None;
    let mut script = None;
    let mut out_dir = None;
    let mut report = None;
    let mut window = false;
    let mut record = None;
    let mut replay = None;

    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--project" => project = Some(PathBuf::from(args.next().ok_or("missing --project")?)),
            "--pck" => pck = Some(PathBuf::from(args.next().ok_or("missing --pck")?)),
            "--script" => script = Some(PathBuf::from(args.next().ok_or("missing --script")?)),
            "--out-dir" => out_dir = Some(PathBuf::from(args.next().ok_or("missing --out-dir")?)),
            "--report" => report = Some(PathBuf::from(args.next().ok_or("missing --report")?)),
            "--window" => window = true,
            "--staged-loading" => staged = true,
            "--loading-report" => {
                loading_report = Some(PathBuf::from(args.next().ok_or("missing --loading-report")?));
            }
            "--record" => record = Some(PathBuf::from(args.next().ok_or("missing --record")?)),
            "--replay" => replay = Some(PathBuf::from(args.next().ok_or("missing --replay")?)),
            other => return Err(format!("unknown flag: {other}")),
        }
    }

    if project.is_some() && pck.is_some() {
        return Err("cannot pass both --project and --pck".into());
    }

    if replay.is_some() && (window || script.is_some()) {
        return Err("--replay cannot be combined with --window or --script".into());
    }
    if staged && (!window || (project.is_none() && pck.is_none()) || script.is_some()) {
        return Err("--staged-loading requires --window with --project or --pck and no --script".into());
    }
    if let Some(path) = &loading_report {
        // Path normalization must not open a project or archive before first present.
        let normalize = |p: &PathBuf| -> Result<PathBuf, String> {
            let mut full = std::path::absolute(p).map_err(|e| e.to_string())?;
            if cfg!(windows) {
                full.as_mut_os_string().make_ascii_lowercase();
            }
            Ok(full)
        };
        let trace = normalize(path)?;
        let mut collision = false;
        for other in [&report, &record, &pck, &project].into_iter().flatten() {
            collision |= trace == normalize(other)?;
        }
        if !staged || collision {
            return Err("--loading-report requires --staged-loading and a separate output file".into());
        }
    }
    Ok(CliArgs {
        staged,
        loading_report,
        record,
        replay,
        project,
        pck,
        script,
        out_dir,
        report,
        window,
    })
}

fn run_headless_with_session(mut session: Window2dSession, args: &CliArgs) -> Result<(), String> {
    let actions: Vec<Game2dAction> = if let Some(path) = &args.replay {
        let data = fs::read(path).map_err(|e| format!("read replay {}: {e}", path.display()))?;
        let recording = serde_json::from_slice(&data).map_err(|e| format!("parse replay: {e}"))?;
        if let Err(e) = session.replay_fixed(recording) {
            if session.fixed_error().is_none() {
                return Err(e);
            }
        }
        Vec::new()
    } else if let Some(path) = &args.script {
        let bytes = fs::read(path).map_err(|e| format!("read script {}: {e}", path.display()))?;
        serde_json::from_slice(&bytes).map_err(|e| format!("parse script: {e}"))?
    } else if let Ok(bytes) = session.read_asset_bytes("actions.json") {
        serde_json::from_slice(&bytes).map_err(|e| format!("parse pck/project actions.json: {e}"))?
    } else {
        vec![Game2dAction::Capture {
            label: "frame".into(),
        }]
    };
    let out_dir = args.out_dir.clone().unwrap_or_else(|| {
        if let Some(proj) = &args.project {
            proj.join("out")
        } else if let Some(pck) = &args.pck {
            pck.parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("out")
        } else if let Ok(exe) = env::current_exe() {
            exe.parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("out")
        } else {
            PathBuf::from("out")
        }
    });
    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("create out_dir {}: {e}", out_dir.display()))?;
    let report = if session.is_fixed() && !actions.iter().any(|a| matches!(a, Game2dAction::Capture { .. })) {
        session.fixed_action_report(&actions)?
    } else {
        let gpu = GpuDevice::new().map_err(|e| format!("GpuDevice: {e}"))?;
        session.run_script_report(&gpu, &actions, &out_dir)?
    };
    let report_json =
        serde_json::to_string_pretty(&report).map_err(|e| format!("serialize report: {e}"))?;
    let report_path = args
        .report
        .clone()
        .unwrap_or_else(|| out_dir.join("report.json"));
    if let Some(parent) = report_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("create report dir {}: {e}", parent.display()))?;
    }
    fs::write(&report_path, &report_json)
        .map_err(|e| format!("write report {}: {e}", report_path.display()))?;
    println!("{report_json}");
    finish_fixed(&mut session, args)
}

fn write_json(path: &std::path::Path, data: &impl serde::Serialize) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    }
    let bytes = serde_json::to_vec_pretty(data).map_err(|e| e.to_string())?;
    fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display()))
}

fn finish_fixed(session: &mut Window2dSession, args: &CliArgs) -> Result<(), String> {
    if let Some(fixed) = session.fixed_report() {
        if let Some(path) = &args.record {
            if !fixed.error.as_ref().is_some_and(|e| e.hook == "input") {
                write_json(path, &fixed.recording)?;
            }
        }
        if args.window {
            if let Some(path) = &args.report {
                let mut report = serde_json::json!({
                    "fixed": fixed,
                    "ui_actions_triggered": session.ui_actions_triggered,
                });
                if session.has_world_input() {
                    let c = &session.cam;
                    report["camera_rect"] = serde_json::json!([c.left, c.top, c.width, c.height]);
                    if let Some(hud) = session.builder_view()? { report["builder"] = serde_json::json!(hud); }
                }
                write_json(path, &report)?;
            }
        }
        if let Some(err) = fixed.error {
            return Err(err.message);
        }
    }
    Ok(())
}

struct Window2dApp {
    session: Window2dSession,
    gpu: Option<GpuDevice>,
    window: Option<Arc<Window>>,
    target: Option<WindowTarget>,
    gamepad: Box<dyn GamepadBackend>,
    last_tick: std::time::Instant,
    cursor_pos: [f32; 2],
    cursor_active: bool,
    focused: bool,
    fault_shown: bool,
    render_error: Option<String>,
}

impl Window2dApp {
    fn finish(&mut self, args: &CliArgs) -> Result<(), String> {
        let fixed = finish_fixed(&mut self.session, args);
        match self.render_error.take() {
            Some(error) => Err(error),
            None => fixed,
        }
    }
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
        self.session.world_resize([size.width, size.height]);
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = WindowTarget::new(&gpu, Arc::clone(&window), size.width.max(1), size.height.max(1))
            .expect("WindowTarget");
        self.gpu = Some(gpu);
        self.target = Some(target);
        self.window = Some(window);
        self.last_tick = std::time::Instant::now();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let before = self.session.fixed_clock_state();
        match &event {
            WindowEvent::CursorMoved { .. } => self.cursor_active = self.focused,
            WindowEvent::Focused(false) | WindowEvent::CursorLeft { .. }
            | WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Resized(_) => {
                self.cursor_active = false;
            }
            _ => {}
        }
        let browse = self.session.has_browse_camera();
        if browse || self.session.has_world_input() {
            use WorldPointer as P;
            let pointer = match &event {
                WindowEvent::Focused(false) | WindowEvent::CursorLeft { .. }
                    | WindowEvent::ScaleFactorChanged { .. } => {
                    let _ = self.session.world_pointer(P::Leave);
                    None
                }
                WindowEvent::CursorMoved { position, .. } => {
                    self.cursor_pos = [position.x as f32, position.y as f32];
                    if self.focused {
                        if browse {
                            self.session.ui_pointer_move(self.cursor_pos);
                        } else {
                            self.session.ui_hover(self.cursor_pos);
                        }
                    }
                    Some(P::Move { position: self.cursor_pos })
                }
                WindowEvent::MouseInput { state, button, .. } => match (button, state) {
                    // Keep ordinary clicks, item slots and drag/drop on the
                    // regular UI path, including clicks that change zones.
                    (MouseButton::Left, _) if browse => {
                        if !self.focused { return; }
                        let _ = self.session.world_pointer(P::Cancel);
                        None
                    }
                    (MouseButton::Left, ElementState::Pressed) => Some(P::LeftDown),
                    (MouseButton::Left, ElementState::Released) => Some(P::LeftUp),
                    (MouseButton::Middle, ElementState::Pressed) => Some(P::MiddleDown),
                    (MouseButton::Middle, ElementState::Released) => Some(P::MiddleUp),
                    (MouseButton::Right, ElementState::Pressed) => Some(P::Cancel),
                    _ => return,
                },
                WindowEvent::MouseWheel { delta, .. } => Some(P::Wheel { lines: match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 120.0,
                }}),
                WindowEvent::KeyboardInput { event, is_synthetic, .. }
                    if event.physical_key == PhysicalKey::Code(KeyCode::Escape) => {
                    if *is_synthetic || event.repeat || event.state != ElementState::Pressed { return; }
                    if browse {
                        if !self.focused { return; }
                        let _ = self.session.world_pointer(P::Cancel);
                        None // Continue to the session's ordinary key_esc callback.
                    } else {
                        Some(P::Cancel)
                    }
                }
                _ => None,
            };
            if let Some(input) = pointer {
                if self.focused {
                    // A zone transition deliberately forgets the last drag.
                    // A stationary cursor is still a valid wheel or pan anchor.
                    if browse && self.cursor_active && matches!(input, P::MiddleDown | P::Wheel { .. }) {
                        let _ = self.session.world_pointer(P::Move { position: self.cursor_pos });
                    }
                    if let Err(e) = self.session.world_pointer(input) { eprintln!("{e}"); }
                    if before != self.session.fixed_clock_state() {
                        self.last_tick = std::time::Instant::now();
                    }
                }
                return;
            }
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(focused) => self.focused = focused,
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. }
                if self.session.is_fixed() =>
            {
                if self.focused && state == ElementState::Pressed {
                    if let Err(e) = self.session.ui_click(self.cursor_pos) {
                        eprintln!("{e}");
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_pos = [position.x as f32, position.y as f32];
                self.session.ui_pointer_move(self.cursor_pos);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                if self.session.has_auto_scripts() {
                    let _ = self.session.dispatch_ui_action("key_use_item");
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if state == ElementState::Pressed {
                    if !self.session.ui_pointer_down(self.cursor_pos) {
                        let _ = self.session.ui_click(self.cursor_pos);
                    }
                } else if !self.session.ui_pointer_up(self.cursor_pos).unwrap_or(false) {
                    if self
                        .session
                        .ui_tree
                        .as_ref()
                        .and_then(|t| t.focused_id.as_deref())
                        .is_some_and(|id| id.starts_with("bag_") || id.starts_with("hotbar_"))
                    {
                        let _ = self.session.ui_click_controls(self.cursor_pos);
                    }
                }
                if self.session.fishing.phase != agp::gameplay2d::FishingPhase::Idle {
                    self.session.fishing_hold_reel = state == ElementState::Pressed;
                    if state == ElementState::Pressed
                        && self.session.fishing.phase == agp::gameplay2d::FishingPhase::BiteAlert
                    {
                        self.session.fishing.hook_bite();
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if dy.abs() > 0.01 && !self.session.ui_scroll(self.cursor_pos, dy) && !self.session.is_fixed() {
                    let next = if dy > 0.0 {
                        (self.session.hotbar_slot + 8) % 9
                    } else {
                        (self.session.hotbar_slot + 1) % 9
                    };
                    self.session.select_hotbar(next);
                }
            }
            WindowEvent::KeyboardInput { event, is_synthetic, .. } if self.session.is_fixed() => {
                if !self.focused || event.repeat || is_synthetic || event.state != ElementState::Pressed {
                    return;
                }
                if let PhysicalKey::Code(code) = event.physical_key {
                    let result = match code {
                        KeyCode::Tab => { self.session.ui_focus_move([1, 0]); Ok(()) }
                        KeyCode::Enter => self.session.ui_confirm().map(|_| ()),
                        _ => {
                            let raw = format!("{code:?}");
                            let key = raw.strip_prefix("Digit").or_else(|| raw.strip_prefix("Key"))
                                .unwrap_or(&raw).to_ascii_lowercase();
                            self.session.fixed_key(&format!("key_{key}"))
                        }
                    };
                    if let Err(e) = result {
                        eprintln!("{e}");
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let key_name = format!("{code:?}");
                    match event.state {
                        ElementState::Pressed => {
                            if self.session.has_focused_line_edit()
                                && !matches!(
                                    code,
                                    KeyCode::Escape | KeyCode::Enter | KeyCode::Tab
                                )
                            {
                                if code == KeyCode::Backspace {
                                    let _ = self.session.ui_backspace();
                                } else if let Some(txt) = &event.text {
                                    for ch in txt.chars() {
                                        let _ = self.session.ui_type_char(ch);
                                    }
                                }
                                return;
                            }
                            if event.repeat && matches!(code, KeyCode::KeyJ | KeyCode::KeyZ
                                | KeyCode::KeyX | KeyCode::KeyG | KeyCode::KeyE | KeyCode::Space
                                | KeyCode::F5 | KeyCode::F9)
                            {
                                return;
                            }
                            if code == KeyCode::Escape {
                                if self.session.ui_tree.is_none() {
                                    event_loop.exit();
                                    return;
                                }
                                let _ = self.session.dispatch_ui_action("key_esc");
                            } else if code == KeyCode::Space
                                && self.session.fishing.phase
                                    != agp::gameplay2d::FishingPhase::Idle
                            {
                                self.session.fishing_hold_reel = true;
                                if self.session.fishing.phase
                                    == agp::gameplay2d::FishingPhase::BiteAlert
                                {
                                    self.session.fishing.hook_bite();
                                }
                                // A reel press must not enter the jump input buffer.
                                return;
                            } else if code == KeyCode::KeyE || code == KeyCode::Space {
                                if self.session.has_auto_scripts() {
                                    let _ = self.session.trigger_script_interact(None);
                                    let _ = self.session.trigger_node_interact("e");
                                }
                            } else if code == KeyCode::Enter {
                                let _ = self.session.ui_confirm();
                            } else if code == KeyCode::Tab {
                                self.session.ui_focus_move([1, 0]);
                            } else if let Some(act) = match code {
                                KeyCode::KeyM => Some("key_m"),
                                KeyCode::KeyJ => Some("key_j"),
                                KeyCode::KeyZ => Some("trade_use"),
                                KeyCode::F5 => Some("save_game"),
                                KeyCode::F9 => Some("load_game"),
                                KeyCode::KeyO => Some("key_settings"),
                                KeyCode::KeyR => Some("key_r"),
                                KeyCode::KeyC => Some("key_c"),
                                KeyCode::KeyF => Some("key_f"),
                                KeyCode::KeyN => Some("key_n"),
                                KeyCode::KeyT => Some("key_t"),
                                KeyCode::KeyV => Some("key_v"),
                                KeyCode::KeyH => Some("key_h"),
                                KeyCode::KeyG => Some("key_fish"),
                                KeyCode::KeyX => Some("key_attack"),
                                KeyCode::KeyL => Some("key_descend"),
                                KeyCode::KeyQ => Some("key_quests"),
                                KeyCode::KeyP => Some("key_shop"),
                                KeyCode::KeyB | KeyCode::KeyI => Some("key_bag"),
                                KeyCode::KeyU => Some("key_use_item"),
                                KeyCode::Digit1 => Some("key_1"),
                                KeyCode::Digit2 => Some("key_2"),
                                KeyCode::Digit3 => Some("key_3"),
                                KeyCode::Digit4 => Some("key_4"),
                                KeyCode::Digit5 => Some("key_5"),
                                KeyCode::Digit6 => Some("key_6"),
                                KeyCode::Digit7 => Some("key_7"),
                                KeyCode::Digit8 => Some("key_8"),
                                KeyCode::Digit9 => Some("key_9"),
                                _ => None,
                            } {
                                let _ = self.session.dispatch_ui_action(act);
                            }
                            self.session.input_state.set_key(&key_name, true);
                        }
                        ElementState::Released => {
                            if code == KeyCode::Space {
                                self.session.fishing_hold_reel = false;
                            }
                            self.session.input_state.set_key(&key_name, false);
                        }
                    }
                }
            }
            WindowEvent::Resized(size) => {
                self.session.viewport = [size.width.max(16), size.height.max(16)];
                self.session.world_resize([size.width, size.height]);
                if let (Some(gpu), Some(target)) = (&self.gpu, &mut self.target) {
                    let _ = target.handle_resize(gpu, size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => {
                let now = std::time::Instant::now();
                let elapsed = now - self.last_tick;
                let dt = elapsed.as_secs_f32().clamp(0.0, 0.05);
                self.last_tick = now;

                if self.session.is_fixed() {
                    if self.session.fixed_error().is_none() {
                        if let Err(e) = self.session.feed_fixed(elapsed) {
                            eprintln!("{e}");
                        }
                    }
                    let error = self.session.fixed_error();
                    if self.fault_shown != error.is_some() {
                        self.fault_shown = error.is_some();
                        if let Some(win) = &self.window {
                            let status = error.unwrap_or(&self.session.title);
                            win.set_title(&format!("AGE 2D — {status}"));
                        }
                    }
                } else {
                    self.session.input_state.set_gamepad(self.gamepad.poll());
                    self.session.input_state.step(dt);
                    if self.session.input_state.is_action_just_pressed("hot_reload") {
                        let _ = self.session.hot_reload();
                    }
                    if self.session.input_state.consume_buffered("jump") {
                        self.session.jump(None);
                    }
                    let mv = self
                        .session
                        .input_state
                        .get_vector("move_left", "move_right", "move_up", "move_down");
                    let _ = self.session.step_fixed(dt, mv, false);
                }

                if let (Some(gpu), Some(target)) = (&self.gpu, &mut self.target) {
                    let format = target.format();
                    if self.session.ui_tree.as_ref().is_some_and(|tree| tree.strict_textures) {
                        let result = target.try_present_frame::<Box<dyn std::error::Error>>(gpu, |view| {
                            self.session.render_to_view(gpu, format, view)?;
                            Ok(())
                        });
                        if let Err(error) = result {
                            self.render_error.get_or_insert_with(|| error.to_string());
                            event_loop.exit();
                            return;
                        }
                    } else {
                        let _ = target.present_frame(gpu, |view| {
                            let _ = self.session.render_to_view(gpu, format, view);
                        });
                    }
                }
                if let Some(win) = &self.window {
                    win.request_redraw();
                }
            }
            _ => {}
        }
        if before != self.session.fixed_clock_state() {
            self.last_tick = std::time::Instant::now();
        }
    }
}

fn resolve_session_and_mode(args: &CliArgs) -> Result<(Window2dSession, bool), String> {
    if let Some(pck) = &args.pck {
        return Ok((Window2dSession::load_pck(pck)?, args.window));
    }
    if let Some(proj) = &args.project {
        return Ok((Window2dSession::load(proj)?, args.window));
    }
    let exe = env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    if let Some(embedded) = PckAssetSource::from_embedded_exe(&exe)? {
        let open_window = args.window || (args.replay.is_none() && args.script.is_none() && args.out_dir.is_none() && args.report.is_none());
        return Ok((Window2dSession::load_embedded_pck(embedded)?, open_window));
    }
    if let Some(dir) = exe.parent() {
        if dir.join("project.json").is_file() {
            let open_window = args.window || (args.replay.is_none() && args.script.is_none() && args.out_dir.is_none() && args.report.is_none());
            return Ok((Window2dSession::load(dir)?, open_window));
        }
    }
    Err("missing --project <dir> or --pck <file.pck> (and no embedded AGEEXE01 payload found)".into())
}

fn window_app(session: Window2dSession) -> Window2dApp {
    Window2dApp {
        session,
        gpu: None,
        window: None,
        target: None,
        gamepad: default_gamepad_backend(),
        last_tick: std::time::Instant::now(),
        cursor_pos: [0.0, 0.0],
        cursor_active: false,
        focused: true,
        fault_shown: false,
        render_error: None,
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
    if args.staged {
        if let Err(e) = startup::run(&args) {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
        return;
    }
    let (mut session, open_window) = match resolve_session_and_mode(&args) {
        Ok(res) => res,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    if (args.replay.is_some() || args.record.is_some()) && !session.is_fixed() {
        eprintln!("error: --replay and --record require simulation.mode = fixed_v1");
        std::process::exit(2);
    }
    if open_window {
        session.set_fixed_diagnostics(args.record.is_some(), args.report.is_some());
        session.enable_hardware_audio();
        let event_loop = EventLoop::new().expect("EventLoop");
        let mut app = window_app(session);
        event_loop.run_app(&mut app).expect("run_app");
        if let Err(e) = app.finish(&args) {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    } else if let Err(e) = run_headless_with_session(session, &args) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
