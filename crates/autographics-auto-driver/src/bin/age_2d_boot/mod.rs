//! Opt-in desktop boot. The first successful present unlocks source I/O.
//! The first successful project frame unlocks input and simulation.
mod paint;

use super::*;
use agp::assets::{AssetSource, DirAssetSource};
use agp::renderer::RenderOutcome;
use autographics_auto_driver::window2d::PreparedWindow2d;
use serde_json::json;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};
use winit::event_loop::ControlFlow;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Progress {
    key: &'static str,
    label: &'static str,
    percent: u8,
    done: usize,
    total: usize,
}

impl Progress {
    // Weights are checkpoints, not a prediction of the time remaining.
    fn at(key: &'static str, done: usize, total: usize) -> Self {
        let (label, start, span) = match key {
            "window" => ("Starting up", 0, 0),
            "source" => ("Opening resources", 3, 5),
            "project" => ("Reading project", 8, 12),
            "map" => ("Preparing map", 20, 15),
            "atlases" => ("Loading textures", 35, 35),
            "zones" => ("Preparing zones", 70, 15),
            "upload" => ("Uploading textures", 85, 9),
            "session" => ("Starting session", 94, 2),
            "frame" => ("Preparing first frame", 96, 0),
            "ready" => ("Ready", 100, 0),
            _ => unreachable!("unregistered boot stage"),
        };
        let percent = start + (span * done.min(total) / total.max(1)) as u8;
        Self {
            key,
            label,
            percent,
            done,
            total,
        }
    }
}

enum Update {
    Work(Progress, Duration),
    Prepared(Box<PreparedWindow2d>),
    Failed(String),
}

// The worker owns no native window or GPU. Dropping the receiver cancels
// publication. Check for cancellation even when a new count rounds to the
// same percentage. Never join a worker blocked in OS file I/O from winit.
struct Loader {
    rx: Receiver<Update>,
    cancelled: Arc<std::sync::atomic::AtomicBool>,
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.cancelled
            .store(true, std::sync::atomic::Ordering::Release);
    }
}

fn begin(args: &CliArgs, start: Instant) -> Result<Loader, String> {
    let directory = args.project.clone();
    let pack = args.pck.clone();
    let (tx, rx) = mpsc::channel();
    let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop = cancelled.clone();
    std::thread::Builder::new()
        .name("age-2d-load".into())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let mut previous = None;
            let mut notify = |key, done, total| {
                if stop.load(std::sync::atomic::Ordering::Acquire) {
                    return Err(String::from("loading cancelled"));
                }
                let p = Progress::at(key, done, total);
                // Bound the number of messages regardless of atlas size.
                let signature = (p.key, p.percent);
                if previous != Some(signature) {
                    tx.send(Update::Work(p, start.elapsed()))
                        .map_err(|_| "loading cancelled".to_owned())?;
                    previous = Some(signature);
                }
                Ok(())
            };
            let load = || {
                if stop.load(std::sync::atomic::Ordering::Acquire) {
                    return Err(String::from("loading cancelled"));
                }
                let source: Box<dyn AssetSource> = match (directory, pack) {
                    (Some(path), None) => Box::new(DirAssetSource::new(path)),
                    (None, Some(path)) => Box::new(
                        PckAssetSource::from_file(&path)
                            .map_err(|e| format!("{}: {e}", path.display()))?,
                    ),
                    _ => return Err(String::from("expected one project source")),
                };
                notify("source", 1, 1)?;
                PreparedWindow2d::load(source, notify)
            };
            let update = match load() {
                Ok(prepared) => Update::Prepared(Box::new(prepared)),
                Err(e) => Update::Failed(e),
            };
            let _ = tx.send(update);
        })
        .map_err(|e| format!("loading worker: {e}"))?;
    Ok(Loader { rx, cancelled })
}

struct Surface {
    window: Arc<Window>,
    gpu: GpuDevice,
    target: WindowTarget,
    view: paint::LoadingView,
    initial: [u32; 2],
    size: [u32; 2],
    resized: bool,
    focused: bool,
}

impl Surface {
    fn create(events: &ActiveEventLoop) -> Result<Self, String> {
        let attrs = Window::default_attributes()
            .with_title("AGE 2D — Loading")
            .with_inner_size(LogicalSize::new(960., 600.));
        let window = Arc::new(events.create_window(attrs).map_err(|e| e.to_string())?);
        let size: [u32; 2] = window.inner_size().into();
        let gpu = GpuDevice::new().map_err(|e| e.to_string())?;
        let target = WindowTarget::new(&gpu, window.clone(), size[0].max(1), size[1].max(1))
            .map_err(|e| e.to_string())?;
        let view = paint::LoadingView::new(&gpu, &target)?;
        let focused = window.has_focus();
        Ok(Self {
            window,
            gpu,
            target,
            view,
            initial: size,
            size,
            resized: false,
            focused,
        })
    }

    fn resize(&mut self, size: [u32; 2]) -> Result<(), String> {
        self.resized |= size != self.initial && !size.contains(&0);
        self.size = size;
        self.target
            .handle_resize(&self.gpu, size[0], size[1])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn first_frame(&mut self, session: &mut Window2dSession) -> Result<bool, String> {
        session.viewport = [self.size[0].max(16), self.size[1].max(16)];
        session.world_resize(self.size);
        let format = self.target.format();
        let result = self
            .target
            .try_present_frame::<Box<dyn std::error::Error>>(&self.gpu, |view| {
                session.render_to_view(&self.gpu, format, view)?;
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        Ok(matches!(result, RenderOutcome::Presented))
    }
}

struct Boot<'a> {
    args: &'a CliArgs,
    start: Instant,
    surface: Option<Surface>,
    loader: Option<Loader>,
    prepared: Option<Box<PreparedWindow2d>>,
    session: Option<Box<Window2dSession>>,
    running: Option<Box<Window2dApp>>,
    progress: Progress,
    painted: Option<Progress>,
    trace: Vec<serde_json::Value>,
    work: Vec<serde_json::Value>,
    error: Option<String>,
    next_draw: Instant,
}

impl Boot<'_> {
    fn note(&mut self, event: &str) {
        if self.args.loading_report.is_none() {
            return;
        }
        let p = self.progress;
        let size = self.surface.as_ref().map(|s| s.size);
        self.trace.push(json!({
            "event": event, "stage": p.key, "percent": p.percent, "size": size,
            "fixed_tick": self.session.as_ref().and_then(|s|s.fixed_report()).map(|r|r.tick),
            "completed": p.done, "total": p.total, "elapsed_us": self.start.elapsed().as_micros() as u64,
        }));
    }

    fn publish(&mut self, outcome: &str) -> Result<(), String> {
        self.note(outcome);
        if let Some(path) = &self.args.loading_report {
            let report = json!({"version": 1, "outcome": outcome, "error": self.error, "events": self.trace, "worker": self.work});
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let file = fs::File::create_new(path)
                .map_err(|e| format!("create loading report {}: {e}", path.display()))?;
            serde_json::to_writer_pretty(file, &report).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn fail(&mut self, events: &ActiveEventLoop, message: String) {
        self.loader.take();
        self.error = Some(format!("startup/{}: {message}", self.progress.key));
        if let Err(e) = self.publish("failed") {
            eprintln!("{e}");
        }
        events.exit();
    }

    fn redraw(&mut self, events: &ActiveEventLoop) -> Result<(), String> {
        let surface = self.surface.as_mut().unwrap();
        if surface.size.contains(&0) {
            return Ok(());
        }
        if self.painted.map(|p| p.key) == Some("frame") {
            let session = self.session.as_mut().unwrap();
            if !surface.first_frame(session)? {
                return Ok(());
            }
            self.progress = Progress::at("ready", 1, 1);
            self.note("project_frame");
            self.session.as_mut().unwrap().enable_prepared_audio();
            self.publish("ready")?;
            let surface = self.surface.take().unwrap();
            let mut app = Box::new(window_app(*self.session.take().unwrap()));
            surface
                .window
                .set_title(&format!("AGE 2D — {}", app.session.title));
            surface.window.request_redraw();
            app.window = Some(surface.window);
            app.gpu = Some(surface.gpu);
            app.target = Some(surface.target);
            app.focused = surface.focused;
            app.last_tick = Instant::now();
            self.running = Some(app);
            events.set_control_flow(ControlFlow::Wait);
            return Ok(());
        }
        let p = self.progress;
        if !surface.view.present(
            &surface.gpu,
            &mut surface.target,
            surface.size,
            p.label,
            p.percent,
            self.start.elapsed().as_secs_f32(),
        )? {
            return Ok(());
        }
        if self.painted != Some(p) {
            self.painted = Some(p);
            self.note("present");
        }
        if p.key == "window" {
            self.progress = Progress::at("source", 0, 1);
            self.note("start_io");
            self.loader = Some(begin(self.args, self.start)?);
        } else if p.key == "upload" && p.done < p.total {
            let surface = self.surface.as_ref().unwrap();
            let done = self
                .prepared
                .as_mut()
                .unwrap()
                .upload_batch(&surface.gpu, surface.target.format())?;
            self.progress = Progress::at("upload", done.max(1), p.total);
        } else if p.key == "upload" {
            self.progress = Progress::at("session", 0, 1);
        } else if let Some(prepared) = self.prepared.take() {
            let mut session = Box::new(prepared.finish()?);
            if self.args.record.is_some() && !session.is_fixed() {
                return Err("--record requires simulation.mode = fixed_v1".into());
            }
            session.set_fixed_diagnostics(self.args.record.is_some(), self.args.report.is_some());
            let surface = self.surface.as_mut().unwrap();
            if !surface.resized {
                let _ = surface.window.request_inner_size(LogicalSize::new(
                    session.viewport[0] as f64,
                    session.viewport[1] as f64,
                ));
                surface.resize(surface.window.inner_size().into())?;
            }
            self.progress = Progress::at("frame", 0, 1);
            self.session = Some(session);
            self.note("session_built");
        } else if let Some(loader) = &self.loader {
            // Coalesce a burst of counts but never skip a whole stage.
            loop {
                match loader.rx.try_recv() {
                    Ok(Update::Work(next, observed)) => {
                        if self.args.loading_report.is_some() {
                            self.work.push(json!({
                                "stage": next.key, "completed": next.done, "total": next.total,
                                "percent": next.percent, "elapsed_us": observed.as_micros() as u64
                            }));
                        }
                        self.progress = next;
                        if next.key != p.key || next.done == next.total {
                            break;
                        }
                    }
                    Ok(Update::Prepared(result)) => {
                        self.progress = Progress::at("upload", 0, result.atlas_count().max(1));
                        self.prepared = Some(result);
                        self.loader.take();
                        break;
                    }
                    Ok(Update::Failed(e)) => return Err(e),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        return Err("resource worker stopped unexpectedly".into())
                    }
                }
            }
        }
        Ok(())
    }
}

impl ApplicationHandler for Boot<'_> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.surface.is_none() && self.running.is_none() {
            match Surface::create(events) {
                Ok(s) => {
                    s.window.request_redraw();
                    self.surface = Some(s);
                    self.note("window_created");
                }
                Err(e) => self.fail(events, e),
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(app) = self.running.as_mut() {
            return app.window_event(events, id, event);
        }
        if events.exiting() {
            return;
        }
        let Some(surface) = self.surface.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                self.loader.take();
                if let Err(e) = self.publish("cancelled") {
                    self.error = Some(e);
                }
                events.exit();
            }
            WindowEvent::Resized(size) => {
                if let Err(e) = surface.resize(size.into()) {
                    self.fail(events, e);
                } else {
                    self.note("resize");
                }
            }
            WindowEvent::Focused(focused) => surface.focused = focused,
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.redraw(events) {
                    self.fail(events, e);
                }
                self.next_draw = Instant::now() + Duration::from_millis(16);
                if self.surface.is_some() {
                    events.set_control_flow(ControlFlow::WaitUntil(self.next_draw));
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if let Some(s) = &self.surface {
            if s.size.contains(&0) {
                events.set_control_flow(ControlFlow::Wait);
            } else if Instant::now() >= self.next_draw {
                s.window.request_redraw();
                events.set_control_flow(ControlFlow::Wait);
            } else {
                events.set_control_flow(ControlFlow::WaitUntil(self.next_draw));
            }
        }
    }
}

pub(super) fn run(args: &CliArgs) -> Result<(), String> {
    let start = Instant::now();
    let mut boot = Boot {
        args,
        start,
        surface: None,
        loader: None,
        prepared: None,
        session: None,
        running: None,
        progress: Progress::at("window", 0, 1),
        painted: None,
        trace: Vec::new(),
        work: Vec::new(),
        error: None,
        next_draw: start,
    };
    let events = EventLoop::new().map_err(|e| e.to_string())?;
    events.run_app(&mut boot).map_err(|e| e.to_string())?;
    if let Some(e) = boot.error {
        return Err(e);
    }
    if let Some(app) = &mut boot.running {
        finish_fixed(&mut app.session, args)?;
    }
    Ok(())
}
