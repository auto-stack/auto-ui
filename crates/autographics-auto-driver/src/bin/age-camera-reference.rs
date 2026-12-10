//! The native direct reference for the checked AV camera sample.
use agp::core::composition::{MountKind, Rect, SurfaceId};
use agp::host::iced_surface::{SurfaceElement, SurfaceUi};
use agp::host::surface_runtime::{IcedContent, Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::{MeshInstance, MeshPipeline, MeshStore};
use agp::renderer::{target::OffscreenTarget, GpuDevice, WindowTarget};
use autographics_auto_driver::camera_sample::{
    CameraSample, SCENE_OFFSET, SCENE_SIZE, WINDOW_SIZE,
};
use iced_wgpu::core::{mouse, Color, Event, Point};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

const TITLE: &str = "AGE Camera Reference (PLAN-169)";
const BUTTON: &str = "camera-move";

struct Panel {
    label: String,
}

impl SurfaceUi for Panel {
    type Message = String;
    fn view(&self) -> SurfaceElement<'_, String> {
        iced::widget::container(
            iced::widget::container(
                iced::widget::button(iced::widget::text(&self.label)).on_press(BUTTON.to_owned()),
            )
            .id(iced::widget::Id::from(BUTTON)),
        )
        .padding(16)
        .into()
    }
    fn update(&mut self, _: String) {}
    fn background(&self) -> Color {
        Color::from_rgb8(246, 247, 249)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

struct Reference {
    source: PathBuf,
    report: PathBuf,
    live: Option<Live>,
    error: Option<String>,
}

struct Live {
    window: Arc<Window>,
    target: WindowTarget,
    runtime: SurfaceRuntime,
    app: CameraSample,
    ui: SurfaceId,
    scene: SurfaceId,
    cursor: Option<[f32; 2]>,
    events: Vec<Event>,
    pose: Option<i32>,
    dispatches: usize,
}

fn open(loop_: &ActiveEventLoop, source: &std::path::Path) -> Result<Live, String> {
    let source = std::fs::read_to_string(source).map_err(|error| error.to_string())?;
    let app = CameraSample::open(source)?;
    let mut projected = app.projection()?;
    let window = Arc::new(
        loop_
            .create_window(
                Window::default_attributes()
                    .with_title(TITLE)
                    .with_resizable(false)
                    .with_inner_size(LogicalSize::new(WINDOW_SIZE[0], WINDOW_SIZE[1])),
            )
            .map_err(|error| error.to_string())?,
    );
    let gpu = GpuDevice::new().map_err(|error| error.to_string())?;
    let pixels = window.inner_size();
    let target = WindowTarget::new(&gpu, window.clone(), pixels.width, pixels.height)
        .map_err(|error| error.to_string())?;
    let ui_content = IcedContent::borrowed(
        &gpu,
        WINDOW_SIZE,
        Box::new(Panel {
            label: app.label().to_owned(),
        }),
    );
    for mesh in &mut projected.model.meshes {
        mesh.material.base_color = projected.color;
    }
    let mesh =
        MeshPipeline::new(&gpu, OffscreenTarget::FORMAT).map_err(|error| error.to_string())?;
    let mut store = MeshStore::default();
    store
        .get_or_upload(&gpu, &projected.model, 0)
        .map_err(|error| error.to_string())?;
    let scene_content = Scene3dContent {
        screen_overlay: None,
        text_overlay: None,
        hud_overlay: None,
        mesh,
        store,
        instances: vec![MeshInstance {
            mesh: (
                projected.model.source_sha256,
                projected.model.meshes[0].name.clone(),
            ),
            model: projected.transform,
        }],
        sky: [0.05, 0.07, 0.1, 1.0],
        view_proj: projected.camera.view_proj(),
    };
    let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
    runtime.set_window_format(target.format());
    let ui = runtime
        .add_surface(WINDOW_SIZE, SurfaceContent::Iced(Box::new(ui_content)))
        .map_err(|error| error.to_string())?;
    let view = runtime
        .add_view(ui, true)
        .map_err(|error| error.to_string())?;
    let scene = runtime
        .add_surface(SCENE_SIZE, SurfaceContent::Scene3d(Box::new(scene_content)))
        .map_err(|error| error.to_string())?;
    runtime
        .add_view(scene, false)
        .map_err(|error| error.to_string())?;
    runtime
        .add_portal(
            view,
            scene,
            MountKind::Flat2d {
                offset: SCENE_OFFSET,
                scale: [1.0, 1.0],
                clip: Rect::at(
                    SCENE_OFFSET[0],
                    SCENE_OFFSET[1],
                    SCENE_SIZE[0],
                    SCENE_SIZE[1],
                ),
            },
            false,
        )
        .map_err(|error| error.to_string())?;
    Ok(Live {
        window,
        target,
        runtime,
        app,
        ui,
        scene,
        cursor: None,
        events: Vec::new(),
        pose: None,
        dispatches: 0,
    })
}

impl Live {
    fn frame(&mut self, output: &std::path::Path) -> Result<(), String> {
        let cursors = self
            .cursor
            .map(|point| HashMap::from([(self.ui, point)]))
            .unwrap_or_default();
        let input = HashMap::from([(self.ui, std::mem::take(&mut self.events))]);
        self.runtime
            .frame_with_cursors(Some(&mut self.target), &input, &cursors)
            .map_err(|error| error.to_string())?;
        let SurfaceContent::Iced(ui) = self.runtime.content(self.ui).ok_or("missing UI")? else {
            return Err("expected UI content".into());
        };
        for msg in &ui.last_messages {
            if msg == BUTTON {
                self.app.click()?;
                self.dispatches += 1;
            }
        }
        let pose = self.app.pose()?;
        if self.pose == Some(pose) {
            return Ok(());
        }
        let camera = self.app.projection()?.camera;
        let eye = camera.eye.to_array();
        self.runtime
            .with_scene3d_mut(self.scene, |scene, _| scene.view_proj = camera.view_proj())
            .ok_or("missing 3D camera target")?;
        let presented = self.target.presented_frames();
        self.runtime
            .frame_with_cursors(Some(&mut self.target), &HashMap::new(), &cursors)
            .map_err(|error| error.to_string())?;
        if self.target.presented_frames() == presented {
            return Ok(());
        }
        let button = self
            .runtime
            .iced_widget_bounds(self.ui, iced::widget::Id::from(BUTTON))
            .ok_or("missing button bounds")?;
        let (scene_sha, image, width, height) = self
            .runtime
            .capture(self.scene, "camera-reference")
            .ok_or("scene capture failed")?;
        let report = serde_json::json!({
            "mode": "direct", "pid": std::process::id(), "pose": pose, "eye": eye,
            "dispatches": self.dispatches,
            "scene": [SCENE_OFFSET[0], SCENE_OFFSET[1], SCENE_SIZE[0], SCENE_SIZE[1]],
            "button": [button.x, button.y, button.width, button.height],
            "scale": self.window.scale_factor(), "scene_pixels": [width, height],
            "scene_png_sha256": scene_sha, "frame": self.target.presented_frames(),
            "device": self.runtime.gpu().token().to_report(), "adapter": self.runtime.gpu().adapter_info(),
        });
        let name = format!("pose-{pose}");
        std::fs::write(output.join(format!("{name}-scene.png")), image)
            .map_err(|error| error.to_string())?;
        let stage = output.join(format!("{name}.tmp"));
        std::fs::write(&stage, report.to_string()).map_err(|error| error.to_string())?;
        std::fs::rename(stage, output.join(format!("{name}.json")))
            .map_err(|error| error.to_string())?;
        self.pose = Some(pose);
        Ok(())
    }
}

impl ApplicationHandler for Reference {
    fn resumed(&mut self, loop_: &ActiveEventLoop) {
        if self.live.is_some() {
            return;
        }
        match open(loop_, &self.source) {
            Ok(live) => self.live = Some(live),
            Err(error) => {
                self.error = Some(error);
                loop_.exit();
            }
        }
    }

    fn window_event(&mut self, loop_: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(live) = &mut self.live else { return };
        if id != live.window.id() {
            return;
        }
        let event = match event {
            WindowEvent::CloseRequested => {
                loop_.exit();
                None
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(live.window.scale_factor());
                live.cursor = Some([p.x, p.y]);
                Some(mouse::Event::CursorMoved {
                    position: Point::new(p.x, p.y),
                })
            }
            WindowEvent::CursorLeft { .. } => {
                live.cursor = None;
                Some(mouse::Event::CursorLeft)
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => Some(match state {
                ElementState::Pressed => mouse::Event::ButtonPressed(mouse::Button::Left),
                ElementState::Released => mouse::Event::ButtonReleased(mouse::Button::Left),
            }),
            WindowEvent::RedrawRequested => {
                if let Err(error) = live.frame(&self.report) {
                    self.error = Some(error);
                    loop_.exit();
                }
                None
            }
            _ => None,
        };
        if let Some(event) = event {
            live.events.push(Event::Mouse(event));
        }
    }

    fn about_to_wait(&mut self, loop_: &ActiveEventLoop) {
        if let Some(live) = &self.live {
            live.window.request_redraw();
            loop_.set_control_flow(ControlFlow::WaitUntil(
                std::time::Instant::now() + std::time::Duration::from_millis(16),
            ));
        }
    }
}

fn main() -> Result<(), String> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [source, report] = args.as_slice() else {
        return Err("usage: age-camera-reference <camera.at> <empty report directory>".into());
    };
    let mut window = Reference {
        source: source.clone(),
        report: report.clone(),
        live: None,
        error: None,
    };
    EventLoop::new()
        .map_err(|error| error.to_string())?
        .run_app(&mut window)
        .map_err(|error| error.to_string())?;
    window.error.map_or(Ok(()), Err)
}
