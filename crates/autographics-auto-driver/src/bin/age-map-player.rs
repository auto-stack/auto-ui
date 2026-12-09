//! Standalone window for a checked AGE tile-map project.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use agp::host::surface_runtime::SurfaceRuntime;
use agp::renderer::{GpuDevice, WindowTarget};
#[cfg(windows)]
use autographics_auto_driver::tilemap::{A2rTileMapModule, AcTileMapModule};
use autographics_auto_driver::tilemap::{PreparedTileMap, TileMapScene};
#[cfg(windows)]
use autographics_auto_driver::AssetProfile;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

struct Project {
    root: PathBuf,
    modules: Vec<(String, String)>,
    hook: Option<String>,
    #[cfg(windows)]
    ac: Option<std::rc::Rc<AcTileMapModule>>,
    #[cfg(windows)]
    a2r: Option<std::rc::Rc<A2rTileMapModule>>,
}

impl Project {
    fn load(
        root: &Path,
        hook: Option<String>,
        ac_output: Option<&Path>,
        ac_prebuilt: Option<&Path>,
        a2r_output: Option<&Path>,
        a2r_prebuilt: Option<&Path>,
    ) -> Result<Self, String> {
        let root = root.canonicalize().map_err(|error| error.to_string())?;
        let mut modules = Vec::new();
        for entry in root.read_dir().map_err(|error| error.to_string())? {
            let file = entry.map_err(|error| error.to_string())?;
            let path = file.path();
            if path.extension().is_some_and(|extension| extension == "at") {
                let canonical = path.canonicalize().map_err(|error| error.to_string())?;
                if !canonical.starts_with(&root) {
                    return Err(format!("source leaves project root: {}", path.display()));
                }
                let id = path
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .ok_or("the module filename is not UTF-8")?;
                let text =
                    std::fs::read_to_string(&canonical).map_err(|error| error.to_string())?;
                modules.push((id.to_owned(), text));
            }
        }
        modules.sort_by(|left, right| left.0.cmp(&right.0));
        let selected = [
            ac_output.is_some(),
            ac_prebuilt.is_some(),
            a2r_output.is_some(),
            a2r_prebuilt.is_some(),
        ]
        .into_iter()
        .filter(|flag| *flag)
        .count();
        if selected > 1 {
            return Err(
                "choose at most one of --ac-modules, --ac-load, --a2r-modules, or --a2r-load"
                    .into(),
            );
        }
        #[cfg(not(windows))]
        if selected > 0 {
            return Err("the AC/A2R tile-map player requires Windows x64".into());
        }
        #[cfg(windows)]
        let ac = match (ac_output, ac_prebuilt) {
            (Some(output), None) => match hook.as_deref() {
                Some(name) => AcTileMapModule::build_hooked(modules.clone(), "main", output, name),
                None => AcTileMapModule::build(modules.clone(), "main", output),
            }
            .map(Some),
            (None, Some(directory)) => {
                AcTileMapModule::load(modules.clone(), "main", directory).map(Some)
            }
            (None, None) => Ok(None),
            (Some(_), Some(_)) => unreachable!(),
        }
        .map_err(|error| error.to_string())?;
        #[cfg(windows)]
        let a2r = match (a2r_output, a2r_prebuilt) {
            (Some(output), None) => A2rTileMapModule::build_with_hook(
                modules.clone(),
                "main",
                output,
                AssetProfile::Map,
                hook.as_deref(),
            )
            .map(Some),
            (None, Some(directory)) => {
                A2rTileMapModule::load(modules.clone(), "main", directory, AssetProfile::Map)
                    .map(Some)
            }
            (None, None) => Ok(None),
            (Some(_), Some(_)) => unreachable!(),
        }?;
        #[cfg(windows)]
        if let (Some(name), Some(module)) = (hook.as_deref(), &ac) {
            if module.graphics_hook() != Some(name) {
                return Err(format!(
                    "tilemap.ac.gfx-hook: the AC module did not bind {name:?}"
                ));
            }
        }
        #[cfg(windows)]
        if let (Some(name), Some(module)) = (hook.as_deref(), &a2r) {
            if module.graphics_hook() != Some(name) {
                return Err(format!(
                    "tilemap.a2r.gfx-hook: the A2R module did not bind {name:?}"
                ));
            }
        }
        Ok(Self {
            root,
            modules,
            hook,
            #[cfg(windows)]
            ac,
            #[cfg(windows)]
            a2r,
        })
    }

    fn backend(&self) -> &'static str {
        #[cfg(windows)]
        if self.a2r.is_some() {
            return "a2r";
        }
        #[cfg(windows)]
        if self.ac.is_some() {
            return "ac";
        }
        "av"
    }

    fn module_sha256(&self) -> Option<&str> {
        #[cfg(windows)]
        if let Some(module) = &self.a2r {
            return Some(module.module_sha256());
        }
        None
    }

    fn prepare(&self) -> Result<PreparedTileMap, String> {
        #[cfg(windows)]
        if let Some(module) = &self.a2r {
            return PreparedTileMap::prepare_a2r(
                std::rc::Rc::clone(module),
                &self.root,
                [16, 16],
                0,
            )
            .map_err(|error| error.to_string());
        }
        #[cfg(windows)]
        if let Some(module) = &self.ac {
            return PreparedTileMap::prepare_ac(
                std::rc::Rc::clone(module),
                &self.root,
                [16, 16],
                0,
            )
            .map_err(|error| error.to_string());
        }
        PreparedTileMap::prepare(&self.modules, "main", &self.root, [16, 16], 0)
            .map_err(|error| error.to_string())
    }

    fn mount(
        &self,
        prepared: PreparedTileMap,
        runtime: &mut SurfaceRuntime,
        size: PhysicalSize<u32>,
    ) -> Result<TileMapScene, String> {
        let pixels = [size.width.max(1) as f32, size.height.max(1) as f32];
        let mut scene = prepared
            .mount(runtime, pixels)
            .map_err(|error| error.to_string())?;
        if let Some(hook) = self.hook.as_deref() {
            if let Err(error) = scene.set_graphics_tick(hook) {
                scene.stop(runtime).map_err(|cleanup| cleanup.to_string())?;
                return Err(error.to_string());
            }
        }
        Ok(scene)
    }
}

struct Running {
    window: Arc<Window>,
    target: WindowTarget,
    runtime: SurfaceRuntime,
    scene: Option<TileMapScene>,
}

impl Running {
    fn open(event_loop: &ActiveEventLoop, hidden: bool) -> Result<Self, String> {
        let window = event_loop
            .create_window(
                Window::default_attributes()
                    .with_title("AGE Tile Map")
                    .with_inner_size(LogicalSize::new(640.0, 640.0))
                    .with_visible(!hidden),
            )
            .map_err(|error| error.to_string())?;
        let window = Arc::new(window);
        let size = window.inner_size();
        let gpu = GpuDevice::new().map_err(|error| error.to_string())?;
        let mode = if hidden {
            iced_wgpu::wgpu::PresentMode::AutoNoVsync
        } else {
            iced_wgpu::wgpu::PresentMode::Fifo
        };
        let target = WindowTarget::with_present_mode(
            &gpu,
            Arc::clone(&window),
            size.width.max(1),
            size.height.max(1),
            mode,
        )
        .map_err(|error| error.to_string())?;
        let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| format!("{error:?}"))?;
        runtime.set_window_format(target.format());
        Ok(Self {
            window,
            target,
            runtime,
            scene: None,
        })
    }

    fn resize(&mut self, size: PhysicalSize<u32>) -> Result<(), String> {
        self.target
            .handle_resize(self.runtime.gpu(), size.width, size.height)
            .map_err(|error| error.to_string())?;
        if let Some(scene) = &self.scene {
            if size.width > 0 && size.height > 0 {
                self.runtime
                    .resize_surface(scene.surface(), [size.width as f32, size.height as f32])
                    .map_err(|error| format!("{error:?}"))?;
            }
        }
        Ok(())
    }

    fn draw(&mut self) -> Result<(), String> {
        if self.scene.is_some() && !self.target.is_minimized() {
            self.runtime
                .frame(Some(&mut self.target), &Default::default())
                .map_err(|error| format!("{error:?}"))?;
        }
        Ok(())
    }

    fn stop(&mut self) -> Result<(), String> {
        if let Some(scene) = self.scene.take() {
            scene
                .stop(&mut self.runtime)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn check_lifecycle(&mut self, project: &Project, first: PreparedTileMap) -> Result<(), String> {
        let initial_presents = self.target.presented_frames();
        let started = std::time::Instant::now();
        #[cfg(windows)]
        let verify_tick = project.ac.is_some() || project.a2r.is_some();
        #[cfg(not(windows))]
        let verify_tick = false;
        let mut first = Some(first);
        for round in 0..20 {
            let prepared = match first.take() {
                Some(prepared) => prepared,
                None => project.prepare()?,
            };
            let wanted = PhysicalSize::new(96 + round, 96 + round);
            let applied = self.window.request_inner_size(wanted).unwrap_or(wanted);
            self.resize(applied)?;
            let scene = project.mount(prepared, &mut self.runtime, applied)?;
            let surface = scene.surface();
            self.scene = Some(scene);
            self.draw()?;
            if verify_tick {
                let scene = self.scene.as_mut().ok_or("missing live scene")?;
                let next = scene
                    .tick(&mut self.runtime)
                    .map_err(|error| error.to_string())?;
                if next.tick() != 1 {
                    return Err(format!(
                        "expected the first committed Tick, got {}",
                        next.tick()
                    ));
                }
                self.draw()?;
            }
            let resized = PhysicalSize::new(applied.width + 1, applied.height + 1);
            self.resize(resized)?;
            let scene = self.scene.as_mut().ok_or("missing live scene")?;
            let empty = scene
                .set_viewport(&mut self.runtime, [0, 16], 0)
                .map_err(|error| error.to_string())?;
            if empty.chunk_keys().next().is_some() {
                return Err("empty viewport retained resident chunks".into());
            }
            self.draw()?;
            self.stop()?;
            if self.runtime.content(surface).is_some() {
                return Err("stopped map retained its GPU surface".into());
            }
        }
        let presented = self.target.presented_frames() - initial_presents;
        let expected = if verify_tick { 60 } else { 40 };
        if presented != expected {
            return Err(format!(
                "expected {expected} native presentations, got {presented}"
            ));
        }
        let sha = project
            .module_sha256()
            .map(|digest| format!(" module_sha256={digest}"))
            .unwrap_or_default();
        println!(
            "20 map runs completed on one native wgpu window, {presented} presentations in {:.3}s backend={}{sha}",
            started.elapsed().as_secs_f64(),
            project.backend(),
        );
        Ok(())
    }
}

struct App {
    project: Project,
    prepared: Option<PreparedTileMap>,
    verify_lifecycle: bool,
    running: Option<Running>,
    error: Option<String>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        let result = self
            .prepared
            .take()
            .ok_or("missing prepared map")
            .map_err(str::to_owned);
        let result = result.and_then(|prepared| {
            let running = Running::open(event_loop, self.verify_lifecycle)?;
            let running = self.running.insert(running);
            if self.verify_lifecycle {
                running.check_lifecycle(&self.project, prepared)
            } else {
                let size = running.window.inner_size();
                running.scene = Some(self.project.mount(prepared, &mut running.runtime, size)?);
                running.window.request_redraw();
                Ok(())
            }
        });
        if let Err(error) = result {
            self.error = Some(error);
        }
        if self.verify_lifecycle || self.error.is_some() {
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(running) = self.running.as_mut().filter(|run| run.window.id() == id) else {
            return;
        };
        let result = match &event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
                running.stop()
            }
            WindowEvent::Resized(size) => running.resize(*size),
            WindowEvent::RedrawRequested => running.draw(),
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed
                    && event.logical_key == Key::Named(NamedKey::Space) =>
            {
                running.scene.as_mut().map_or(Ok(()), |scene| {
                    scene
                        .tick(&mut running.runtime)
                        .map(|_| ())
                        .map_err(|error| error.to_string())
                })
            }
            _ => return,
        };
        if let Err(error) = result {
            self.error = Some(error);
            event_loop.exit();
        } else if !matches!(
            event,
            WindowEvent::RedrawRequested | WindowEvent::CloseRequested
        ) {
            running.window.request_redraw();
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let root = args.next().ok_or(
        "usage: age-map-player <project-dir> [--gfx-tick <function>] [--ac-modules <dir>|--ac-load <dir>|--a2r-modules <dir>|--a2r-load <dir>]",
    )?;
    let mut hook = None;
    let mut ac_output = None;
    let mut ac_prebuilt = None;
    let mut a2r_output = None;
    let mut a2r_prebuilt = None;
    let mut verify_lifecycle = false;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--gfx-tick") => {
                hook = Some(
                    args.next()
                        .and_then(|arg| arg.into_string().ok())
                        .ok_or("--gfx-tick requires a function name")?,
                );
            }
            Some("--verify-lifecycle") => verify_lifecycle = true,
            Some("--ac-modules") => {
                ac_output = Some(PathBuf::from(
                    args.next()
                        .ok_or("--ac-modules requires an output directory")?,
                ));
            }
            Some("--ac-load") => {
                ac_prebuilt = Some(PathBuf::from(
                    args.next().ok_or("--ac-load requires a module directory")?,
                ));
            }
            Some("--a2r-modules") => {
                a2r_output = Some(PathBuf::from(
                    args.next()
                        .ok_or("--a2r-modules requires an output directory")?,
                ));
            }
            Some("--a2r-load") => {
                a2r_prebuilt = Some(PathBuf::from(
                    args.next()
                        .ok_or("--a2r-load requires a module directory")?,
                ));
            }
            _ => return Err(format!("invalid option {arg:?}")),
        }
    }
    let project = Project::load(
        Path::new(&root),
        hook,
        ac_output.as_deref(),
        ac_prebuilt.as_deref(),
        a2r_output.as_deref(),
        a2r_prebuilt.as_deref(),
    )?;
    let mut app = App {
        prepared: Some(project.prepare()?),
        project,
        verify_lifecycle,
        running: None,
        error: None,
    };
    let event_loop = EventLoop::new().map_err(|error| error.to_string())?;
    event_loop
        .run_app(&mut app)
        .map_err(|error| error.to_string())?;
    app.error.map_or(Ok(()), Err)
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
