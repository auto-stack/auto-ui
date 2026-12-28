//! Windows direct/standalone RQ entry for the checked AGE camera sample.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use agp::renderer::{capture::sha256_hex, GpuDevice, WindowTarget};
use auto_ui_runtime::ui::desktop_protocol::{
    age_render_client::RenderClient,
    age_render_host::AgeRenderHost,
    age_scene::{AgeMesh, AgeScene, CAP_AGE_SCENE},
    client_runtime::{ClientConfig, ClientExit, ClientPump},
    endpoint::FrameSource,
    headless::HeadlessFrameSource,
    host::SurfaceStore,
    message::{CapabilitySet, ControlMsg, DisplayList, InputMsg, MouseButton, WRect},
    rqhost::{self, RqClient, RqIds, RqServe},
    transport::PipeClaim,
};
use auto_ui_runtime::ui::{Component, View};
use autographics_auto_driver::age_session::checked_events::CheckedIdentity;
use autographics_auto_driver::camera_sample::{
    CameraAaceConfig, CameraSample, SCENE_OFFSET, SCENE_SIZE, WINDOW_SIZE,
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton as WinitButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

const TITLE: &str = "AGE Camera RenderQueue (PLAN-169)";

struct CameraComponent {
    app: CameraSample,
    scene: AgeScene,
    state: PathBuf,
    error: Option<String>,
}

impl std::fmt::Debug for CameraComponent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CameraComponent")
            .field("error", &self.error)
            .finish()
    }
}

impl CameraComponent {
    fn open(
        source: &Path,
        state: PathBuf,
        aace: Option<CameraAaceConfig>,
    ) -> Result<Self, String> {
        let text = std::fs::read_to_string(source).map_err(|e| e.to_string())?;
        let app = match aace {
            None => CameraSample::open(text)?,
            Some(cfg) => CameraSample::open_checked_aace(text, cfg)?,
        };
        let projected = app.projection()?;
        let [mesh] = projected.model.meshes.as_slice() else {
            return Err("expected one AGE mesh".into());
        };
        let vertices = mesh
            .positions
            .iter()
            .zip(&mesh.normals)
            .map(|(p, n)| [p[0], p[1], p[2], n[0], n[1], n[2]])
            .collect();
        let scene = AgeScene {
            viewport: WRect::new(
                SCENE_OFFSET[0],
                SCENE_OFFSET[1],
                SCENE_SIZE[0],
                SCENE_SIZE[1],
            ),
            mesh_generation: 1,
            mesh: Some(Arc::new(AgeMesh {
                vertices,
                indices: mesh.indices.clone(),
                color: projected.color,
            })),
            transform: projected.transform.to_cols_array(),
            view_projection: projected.camera.view_proj().to_cols_array(),
        };
        let component = Self {
            app,
            scene,
            state,
            error: None,
        };
        component.record_state()?;
        Ok(component)
    }

    fn record_state(&self) -> Result<(), String> {
        let pose = self.app.pose()?;
        let mut map = serde_json::Map::new();
        map.insert("pid".into(), serde_json::json!(std::process::id()));
        map.insert("pose".into(), serde_json::json!(pose));
        map.insert(
            "camera".into(),
            serde_json::json!(self.scene.view_projection),
        );
        self.app.witness().to_json_fields(&mut map);
        write_json(
            &self.state.join(format!("application-{pose}.json")),
            &serde_json::Value::Object(map),
        )
    }

    fn iced_view(&self) -> iced::Element<'_, ()> {
        iced::widget::container(
            iced::widget::button(iced::widget::text(self.app.label())).on_press(()),
        )
        .padding(16)
        .into()
    }
}

impl Component for CameraComponent {
    type Msg = ();
    fn on(&mut self, _: ()) {
        if self.error.is_some() {
            return;
        }
        let result = self
            .app
            .click()
            .and_then(|()| self.app.projection())
            .and_then(|projected| {
                self.scene.view_projection = projected.camera.view_proj().to_cols_array();
                self.record_state()
            });
        self.error = result.err();
    }

    fn view(&self) -> View<()> {
        View::button((self.app.label().to_owned(), ()))
    }
}

type CameraClient = RenderClient<CameraComponent>;

fn client(
    source: &Path,
    report: &Path,
    aace: Option<CameraAaceConfig>,
) -> Result<CameraClient, String> {
    let app = CameraComponent::open(source, report.to_owned(), aace)?;
    let ui = HeadlessFrameSource::new(app, WINDOW_SIZE[0], WINDOW_SIZE[1])
        .with_iced_view(CameraComponent::iced_view, iced::Theme::Light);
    Ok(RenderClient::new(ui, |component| &component.scene))
}

fn capabilities() -> CapabilitySet {
    let mut caps = CapabilitySet::all_optional();
    caps.optional.push(CAP_AGE_SCENE.into());
    caps
}

fn run_pipe<S: FrameSource>(
    source: S,
    pipe: &str,
    needs_age: bool,
) -> Result<(ClientExit, S), String> {
    let (_, end) = rqhost::adopt(pipe, "plan169-camera", 5000)
        .map_err(|error| format!("AGE RenderHost connection failed: {error:?}"))?;
    let mut pump = ClientPump::new(
        end,
        source,
        ClientConfig {
            app_name: "plan169-camera".into(),
            title: TITLE.into(),
            width: WINDOW_SIZE[0],
            height: WINDOW_SIZE[1],
        },
        None,
    );
    pump.set_v2(true);
    pump.set_glyphrun_optin(false);
    if needs_age {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !pump.peer_caps().supports(CAP_AGE_SCENE) {
            if let Some(done) = pump.step() {
                return Ok(done);
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "RenderHost handshake did not advertise required {CAP_AGE_SCENE}"
                ));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    Ok(pump.run())
}

fn run_client(
    source: &Path,
    report: &Path,
    pipe: &str,
    aace: Option<CameraAaceConfig>,
) -> Result<(), String> {
    let (exit, client) = run_pipe(client(source, report, aace)?, pipe, true)?;
    if let Some(error) = &client.component().error {
        return Err(error.clone());
    }
    if exit != ClientExit::Closed {
        return Err(format!(
            "AGE RenderHost closed or lacks required {}: {exit:?}",
            CAP_AGE_SCENE
        ));
    }
    Ok(())
}

enum Route {
    Direct {
        client: CameraClient,
        store: SurfaceStore,
        surface: u64,
    },
    Rq {
        pipe: String,
        serve: Arc<RqServe>,
        _claim: PipeClaim,
        ids: RqIds,
        client: Option<RqClient>,
        close_by: Option<Instant>,
        control: Control,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Control {
    Normal,
    DropInput,
    HoldCamera,
}

struct Live {
    window: Arc<Window>,
    renderer: AgeRenderHost,
    target: WindowTarget,
    cursor: [f32; 2],
    revision: Option<u64>,
    camera: Option<[f32; 16]>,
}

impl Live {
    fn new(loop_: &ActiveEventLoop) -> Result<Self, String> {
        let window = Arc::new(
            loop_
                .create_window(
                    Window::default_attributes()
                        .with_title(TITLE)
                        .with_resizable(false)
                        .with_inner_size(LogicalSize::new(WINDOW_SIZE[0], WINDOW_SIZE[1])),
                )
                .map_err(|e| e.to_string())?,
        );
        window.focus_window();
        let gpu = GpuDevice::new().map_err(|e| e.to_string())?;
        let size = window.inner_size();
        let target = WindowTarget::new(&gpu, window.clone(), size.width, size.height)
            .map_err(|e| e.to_string())?;
        let renderer = AgeRenderHost::new(gpu, WINDOW_SIZE, target.format())?;
        Ok(Self {
            window,
            renderer,
            target,
            cursor: [0.0; 2],
            revision: None,
            camera: None,
        })
    }

    fn present(
        &mut self,
        frame: &DisplayList,
        revision: u64,
        report: &Path,
        control: Control,
    ) -> Result<(), String> {
        let camera = frame
            .age_scene()
            .ok_or("missing AGE scene")?
            .view_projection;
        let mut bytes = Vec::new();
        frame.encode(&mut bytes);
        if control == Control::HoldCamera {
            let kept = *self.camera.get_or_insert(camera);
            let mut modified = frame.clone();
            for op in &mut modified.ops {
                if let auto_ui_runtime::ui::desktop_protocol::message::DisplayOp::AgeScene(scene) =
                    op
                {
                    scene.view_projection = kept;
                }
            }
            self.renderer.submit(&modified)?;
        } else {
            self.renderer.submit(frame)?;
        }
        let before = self.target.presented_frames();
        self.renderer.present(&mut self.target)?;
        if self.target.presented_frames() == before {
            return Ok(());
        }
        let (scene_sha, image, _, _) = self.renderer.capture_scene().ok_or("scene not captured")?;
        std::fs::write(report.join(format!("frame-{revision}-scene.png")), image)
            .map_err(|e| e.to_string())?;
        let (window_sha, pixels, _, _) = self
            .renderer
            .capture_window()
            .ok_or("window target not captured")?;
        std::fs::write(report.join(format!("frame-{revision}-target.png")), pixels)
            .map_err(|e| e.to_string())?;
        write_json(
            &report.join(format!("frame-{revision}.json")),
            &serde_json::json!({
                "pid": std::process::id(), "revision": revision, "frame": self.target.presented_frames(),
                "scale": self.window.scale_factor(), "scene": [SCENE_OFFSET[0], SCENE_OFFSET[1], SCENE_SIZE[0], SCENE_SIZE[1]],
                "button": [16.0, 16.0, 116.0, 30.0], "scene_png_sha256": scene_sha,
                "mesh_uploads": self.renderer.uploads(), "command_sha256": sha256_hex(&bytes),
            "window_target_sha256": window_sha,
                "device": self.renderer.gpu().token().to_report(),
            }),
        )?;
        self.revision = Some(revision);
        Ok(())
    }
}

struct Runner {
    route: Route,
    report: PathBuf,
    live: Option<Live>,
    error: Option<String>,
}

impl Runner {
    fn poll(&mut self, loop_: &ActiveEventLoop) -> Result<(), String> {
        match &mut self.route {
            Route::Direct {
                client,
                store,
                surface,
            } => {
                let Some(live) = self.live.as_mut() else {
                    return Ok(());
                };
                let revision = client.revision();
                if live.revision != Some(revision) {
                    if let Some(error) = &client.component().error {
                        return Err(error.clone());
                    }
                    let list = client.render_frame_v2();
                    let slot = (revision % 2) as u8;
                    store
                        .compose_v2(*surface, slot, list)
                        .map_err(|e| e.to_string())?;
                    live.present(
                        store
                            .front_v2(*surface)
                            .ok_or("missing direct front frame")?,
                        revision,
                        &self.report,
                        Control::Normal,
                    )?;
                }
            }
            Route::Rq {
                serve,
                client,
                ids,
                close_by,
                control,
                ..
            } => {
                if client.is_none() && self.live.is_none() {
                    let pending = serve
                        .pending
                        .lock()
                        .map_err(|error| error.to_string())?
                        .pop();
                    if let Some((app, end)) = pending {
                        *client = rqhost::adopt_one_with_capabilities(
                            app,
                            end,
                            ids,
                            1000,
                            capabilities(),
                        )
                        .map(|(client, _)| client);
                        if client.is_some() {
                            self.live = Some(Live::new(loop_)?);
                        }
                    }
                }
                if let Some(rq) = client {
                    let (events, alive) = rqhost::pump_client(rq, ids);
                    if !alive
                        || events
                            .iter()
                            .any(|event| matches!(event, rqhost::RqEvent::Reclaimed { .. }))
                    {
                        self.finish(loop_)?;
                        return Ok(());
                    }
                    let live = self.live.as_mut().ok_or("missing RQ window")?;
                    if let Some(front) = rqhost::composed_v2(rq) {
                        if live.revision != Some(rq.last_revision) {
                            live.present(front, rq.last_revision, &self.report, *control)?;
                        }
                    }
                }
                if close_by.is_some_and(|deadline| Instant::now() > deadline) {
                    self.finish(loop_)?;
                    return Err("RenderHost close handshake timed out".into());
                }
            }
        }
        Ok(())
    }

    fn finish(&mut self, loop_: &ActiveEventLoop) -> Result<(), String> {
        if let Some(live) = self.live.take() {
            let targets = live.renderer.release()?;
            write_json(
                &self.report.join("released.json"),
                &serde_json::json!({ "targets": targets }),
            )?;
        }
        if let Route::Rq {
            serve,
            pipe,
            client,
            ..
        } = &mut self.route
        {
            client.take();
            serve.stop(pipe);
        }
        loop_.exit();
        Ok(())
    }

    fn input(&mut self, message: impl FnOnce(u64) -> InputMsg) {
        match &mut self.route {
            Route::Direct { client, .. } => client.on_input(&message(1)),
            Route::Rq {
                client: Some(client),
                control,
                ..
            } if *control != Control::DropInput => {
                client.forward_input(message);
            }
            _ => {}
        }
    }
}

impl ApplicationHandler for Runner {
    fn resumed(&mut self, loop_: &ActiveEventLoop) {
        if matches!(self.route, Route::Direct { .. }) && self.live.is_none() {
            match Live::new(loop_) {
                Ok(live) => self.live = Some(live),
                Err(error) => {
                    self.error = Some(error);
                    loop_.exit();
                }
            }
        }
    }

    fn window_event(&mut self, loop_: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        if id != live.window.id() {
            return;
        }
        match event {
            WindowEvent::CloseRequested => {
                if let Route::Rq {
                    client: Some(client),
                    close_by,
                    ..
                } = &mut self.route
                {
                    if let Ok(close) = client.inner.endpoint.close() {
                        let _ = client.inner.end.send(&close);
                        *close_by = Some(Instant::now() + Duration::from_secs(2));
                        return;
                    }
                }
                if let Err(error) = self.finish(loop_) {
                    self.error = Some(error);
                    loop_.exit();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let point = position.to_logical::<f32>(live.window.scale_factor());
                live.cursor = [point.x, point.y];
                diag_window_event(&format!("WINIT CursorMoved ({}, {})", point.x, point.y));
                self.input(|wid| InputMsg::PointerMoved {
                    wid,
                    x: point.x,
                    y: point.y,
                });
            }
            WindowEvent::MouseInput {
                state,
                button,
                ..
            } => {
                let [x, y] = live.cursor;
                diag_window_event(&format!("WINIT MouseInput {state:?} {button:?} at ({x}, {y})"));
                if button == WinitButton::Left {
                    self.input(|wid| match state {
                        ElementState::Pressed => InputMsg::PointerPressed {
                            wid,
                            button: MouseButton::Left,
                            x,
                            y,
                            modifiers: 0,
                        },
                        ElementState::Released => InputMsg::PointerReleased {
                            wid,
                            button: MouseButton::Left,
                            x,
                            y,
                            modifiers: 0,
                        },
                    });
                }
            }
            WindowEvent::Focused(focused) => {
                diag_window_event(&format!("WINIT Focused({focused})"));
                match &mut self.route {
                Route::Direct { client, .. } => {
                    client.on_control(&ControlMsg::Focus { wid: 1, focused })
                }
                Route::Rq {
                    client: Some(client),
                    ..
                } => {
                    client.forward_focus(focused);
                }
                _ => {}
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, loop_: &ActiveEventLoop) {
        if let Err(error) = self.poll(loop_) {
            let _ = self.finish(loop_);
            self.error = Some(error);
            loop_.exit();
            return;
        }
        loop_.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(8),
        ));
    }
}

fn diag_window_event(line: &str) {
    let Ok(path) = std::env::var("AUTO_PLAN060_DIAG") else {
        return;
    };
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{line}");
    }
}

fn write_json(path: &Path, value: &serde_json::Value) -> Result<(), String> {
    let stage = path.with_extension("tmp");
    std::fs::write(&stage, value.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&stage, path).map_err(|e| e.to_string())
}

fn parse_camera_aace_options(options: &[String]) -> Result<Option<CameraAaceConfig>, String> {
    if options.is_empty() {
        return Ok(None);
    }
    let mut impl_choice: Option<String> = None;
    let mut tool: Option<PathBuf> = None;
    let mut gen1: Option<PathBuf> = None;
    let mut state_root: Option<PathBuf> = None;
    let mut identity_file: Option<PathBuf> = None;
    let mut package_id: Option<String> = None;
    let mut compiler_id: Option<String> = None;
    let mut timeout_ms: Option<u64> = None;

    let mut i = 0usize;
    while i < options.len() {
        let arg = &options[i];
        let take_value = |idx: &mut usize, flag: &str| -> Result<String, String> {
            *idx += 1;
            options
                .get(*idx)
                .cloned()
                .ok_or_else(|| format!("aace.camera/missing-value: {flag} requires a value"))
        };
        if let Some(val) = arg.strip_prefix("--ace-impl=") {
            if impl_choice.is_some() {
                return Err("aace.camera/duplicate-flag: --ace-impl".into());
            }
            impl_choice = Some(val.to_owned());
        } else {
            match arg.as_str() {
                "--ace-impl" => {
                    if impl_choice.is_some() {
                        return Err("aace.camera/duplicate-flag: --ace-impl".into());
                    }
                    impl_choice = Some(take_value(&mut i, "--ace-impl")?);
                }
                "--aace-tool" => tool = Some(PathBuf::from(take_value(&mut i, "--aace-tool")?)),
                "--aace-gen1" => gen1 = Some(PathBuf::from(take_value(&mut i, "--aace-gen1")?)),
                "--aace-state-root" => {
                    state_root = Some(PathBuf::from(take_value(&mut i, "--aace-state-root")?))
                }
                "--aace-identity" => {
                    identity_file = Some(PathBuf::from(take_value(&mut i, "--aace-identity")?))
                }
                "--aace-package-id" => {
                    package_id = Some(take_value(&mut i, "--aace-package-id")?)
                }
                "--aace-compiler-id" => {
                    compiler_id = Some(take_value(&mut i, "--aace-compiler-id")?)
                }
                "--aace-timeout-ms" => {
                    let raw = take_value(&mut i, "--aace-timeout-ms")?;
                    timeout_ms = Some(
                        raw.parse::<u64>()
                            .map_err(|_| format!("aace.camera/invalid-timeout: {raw}"))?,
                    );
                }
                other => return Err(format!("aace.camera/unknown-option: {other}")),
            }
        }
        i += 1;
    }

    let has_aace_flags = tool.is_some()
        || gen1.is_some()
        || state_root.is_some()
        || identity_file.is_some()
        || package_id.is_some()
        || compiler_id.is_some()
        || timeout_ms.is_some();

    match impl_choice.as_deref() {
        None | Some("rust") => {
            if has_aace_flags {
                return Err(
                    "aace.camera/conflict: --aace-* options require --ace-impl=auto".into(),
                );
            }
            Ok(None)
        }
        Some("auto") => {
            let tool = tool.ok_or("aace.camera/incomplete: --aace-tool is required")?;
            let gen1 = gen1.ok_or("aace.camera/incomplete: --aace-gen1 is required")?;
            let state_root =
                state_root.ok_or("aace.camera/incomplete: --aace-state-root is required")?;
            let identity = match (identity_file, package_id, compiler_id) {
                (Some(file), None, None) => {
                    if !file.is_absolute() {
                        return Err(format!(
                            "aace.camera/invalid-identity-file: --aace-identity must be absolute: {}",
                            file.display()
                        ));
                    }
                    CheckedIdentity::read_file(&file)?
                }
                (None, Some(package), Some(compiler)) => CheckedIdentity { compiler, package },
                (Some(_), Some(_), _) | (Some(_), _, Some(_)) => {
                    return Err(
                        "aace.camera/conflict: use either --aace-identity or --aace-package-id/--aace-compiler-id"
                            .into(),
                    );
                }
                _ => {
                    return Err(
                        "aace.camera/incomplete: provide --aace-identity or both --aace-package-id and --aace-compiler-id"
                            .into(),
                    );
                }
            };
            let cfg = CameraAaceConfig {
                tool,
                gen1,
                state_root,
                identity,
                timeout_ms: timeout_ms.unwrap_or(10_000),
            };
            cfg.validate()?;
            Ok(Some(cfg))
        }
        Some(other) => Err(format!("aace.camera/invalid-impl: {other}")),
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (route, report) = match args.as_slice() {
        [mode, pipe] if mode == "legacy-host" => return rqhost::run_daemon(pipe),
        [mode, source, report, pipe] if mode == "legacy-ui" => {
            let app = CameraComponent::open(Path::new(source), PathBuf::from(report), None)?;
            let ui = HeadlessFrameSource::new(app, WINDOW_SIZE[0], WINDOW_SIZE[1])
                .with_iced_view(CameraComponent::iced_view, iced::Theme::Light);
            let (exit, _) = run_pipe(ui, pipe, false)?;
            return if exit == ClientExit::Closed { Ok(()) } else { Err(format!("legacy UI exit {exit:?}")) };
        }
        [mode, source, report, pipe, options @ ..] if mode == "client" => {
            let aace = parse_camera_aace_options(options)?;
            return run_client(Path::new(source), Path::new(report), pipe, aace);
        }
        [mode, source, report, options @ ..] if mode == "direct" => {
            let aace = parse_camera_aace_options(options)?;
            let mut store = SurfaceStore::new();
            store.set_capabilities(capabilities());
            let surface = store.alloc(WINDOW_SIZE[0], WINDOW_SIZE[1]);
            (Route::Direct { client: client(Path::new(source), Path::new(report), aace)?, store, surface }, report)
        }
        [mode, pipe, report, options @ ..] if mode == "host" => {
            let control = match options {
                [] => Control::Normal,
                [flag] if flag == "--drop-input" => Control::DropInput,
                [flag] if flag == "--hold-camera" => Control::HoldCamera,
                _ => return Err("unknown RenderHost test option".into()),
            };
            let (serve, claim) = RqServe::start(pipe).map_err(|e| format!("{e:?}"))?;
            (Route::Rq { pipe: pipe.clone(), serve, _claim: claim, ids: RqIds::default(), client: None, close_by: None, control }, report)
        }
        _ => return Err("usage: age_renderqueue direct <source> <report-dir> [aace-opts] | host <pipe> <report-dir> | client <source> <report-dir> <pipe> [aace-opts]".into()),
    };
    let mut runner = Runner {
        route,
        report: report.into(),
        live: None,
        error: None,
    };
    EventLoop::new()
        .map_err(|e| e.to_string())?
        .run_app(&mut runner)
        .map_err(|e| e.to_string())?;
    runner.error.map_or(Ok(()), Err)
}
