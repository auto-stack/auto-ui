use agp::asset3d::{
    world::{World, WorldInstance},
    SceneRenderer, Shot,
};
use agp::renderer::{device::GpuDevice, target::WindowTarget};
use glam::{vec3, Vec3};
use std::{sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::{MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

pub fn run(scene: World, smoke: bool, rules: Option<crate::relay::Rules>) -> Result<(), String> {
    let mut app = App {
        rules,
        scene,
        smoke,
        viewer: None,
        failure: None,
    };
    EventLoop::new()
        .map_err(|e| e.to_string())?
        .run_app(&mut app)
        .map_err(|e| e.to_string())?;
    app.failure.map_or(Ok(()), Err)
}

struct App {
    rules: Option<crate::relay::Rules>,
    scene: World,
    smoke: bool,
    viewer: Option<Viewer>,
    failure: Option<String>,
}

struct Viewer {
    game: Option<crate::relay::Session>,
    window: Arc<Window>,
    target: WindowTarget,
    gpu: GpuDevice,
    renderer: SceneRenderer<WorldInstance>,
    shot: Shot,
    index: usize,
    paused: bool,
    last: Instant,
    dragging: bool,
    cursor: Option<PhysicalPosition<f64>>,
}

impl Viewer {
    fn open(
        events: &ActiveEventLoop,
        scene: &World,
        smoke: bool,
        rules: Option<crate::relay::Rules>,
    ) -> Result<Self, String> {
        let gpu = GpuDevice::new().map_err(|e| e.to_string())?;
        let attrs = Window::default_attributes()
            .with_title("AGE 3D")
            .with_inner_size(PhysicalSize::new(1280, 720))
            .with_visible(!smoke);
        let window = Arc::new(events.create_window(attrs).map_err(|e| e.to_string())?);
        let size = window.inner_size();
        let target = WindowTarget::new(&gpu, window.clone(), size.width.max(1), size.height.max(1))
            .map_err(|e| e.to_string())?;
        let renderer = scene.renderer(&gpu, target.format())?;
        let game = rules
            .map(|rules| {
                crate::relay::Session::new(&gpu, target.format(), rules, &renderer.instance)
            })
            .transpose()?;
        Ok(Self {
            game,
            window,
            target,
            gpu,
            renderer,
            shot: scene.shots()[0].clone(),
            index: 0,
            paused: smoke,
            last: Instant::now(),
            dragging: false,
            cursor: None,
        })
    }

    fn title(&self) {
        if self.game.is_some() {
            self.window
                .set_title("AGE   /   Relay Dock    ·    能量中继站");
            return;
        }
        let action = if self.paused { "play" } else { "pause" };
        self.window.set_title(&format!(
            "AGE 3D   /   {}    ·    Drag orbit   Wheel zoom   Space {action}   Tab next   R reset   Esc exit",
            self.shot.name
        ));
    }

    fn frame(&mut self) -> Result<(), String> {
        if self.target.is_minimized() {
            return Ok(());
        }
        let now = Instant::now();
        if let Some(g) = &mut self.game {
            let dt = if self.paused {
                0.
            } else {
                (now - self.last).as_secs_f32()
            };
            g.step(&mut self.renderer.instance, &mut self.shot, dt)?;
        } else if !self.paused {
            self.shot.time += (now - self.last).as_secs_f32().min(0.1);
        }
        self.last = now;
        let size = [self.target.width, self.target.height];
        let mut draw = Ok(());
        self.target
            .present_frame(&self.gpu, |view| {
                draw = self
                    .renderer
                    .render(&self.gpu, view, size, &self.shot)
                    .map(|_| ());
                if let Some(game) = &self.game {
                    game.paint(&self.gpu, view, size, self.paused);
                }
            })
            .map_err(|e| e.to_string())?;
        draw?;
        if !self.paused {
            self.window.request_redraw();
        }
        Ok(())
    }

    fn orbit(&mut self, dx: f32, dy: f32, zoom: f32) {
        if self.game.is_some() {
            return;
        }
        let centre = Vec3::from_array(self.shot.target);
        let p = Vec3::from_array(self.shot.eye) - centre;
        let radius = (p.length() * (-0.13 * zoom).exp()).clamp(0.04, 1000.);
        let yaw = p.x.atan2(p.z) - dx * 0.006;
        let pitch = (p.y.atan2(p.x.hypot(p.z)) + dy * 0.006).clamp(-1.55, 1.55);
        let (s, c) = yaw.sin_cos();
        let (up, flat) = pitch.sin_cos();
        self.shot.eye = (centre + radius * vec3(flat * s, up, flat * c)).to_array();
        self.window.request_redraw();
    }

    fn event(
        &mut self,
        events: &ActiveEventLoop,
        event: WindowEvent,
        shots: &[Shot],
    ) -> Result<(), String> {
        if let Some(game) = &mut self.game {
            if let WindowEvent::KeyboardInput { event, .. } = &event {
                let active = event.state.is_pressed();
                match event.physical_key {
                    PhysicalKey::Code(KeyCode::KeyW | KeyCode::ArrowUp) => game.keys[0] = active,
                    PhysicalKey::Code(KeyCode::KeyA | KeyCode::ArrowLeft) => game.keys[1] = active,
                    PhysicalKey::Code(KeyCode::KeyS | KeyCode::ArrowDown) => game.keys[2] = active,
                    PhysicalKey::Code(KeyCode::KeyD | KeyCode::ArrowRight) => game.keys[3] = active,
                    PhysicalKey::Code(KeyCode::KeyR) if active && !event.repeat => {
                        game.reset(&mut self.renderer.instance)?;
                        self.paused = false;
                        self.last = Instant::now();
                        self.window.request_redraw();
                        return Ok(());
                    }
                    PhysicalKey::Code(KeyCode::Tab) => return Ok(()),
                    _ => {}
                }
            }
            if matches!(event, WindowEvent::Focused(false)) {
                game.keys = [false; 4];
                self.paused = true;
                self.window.request_redraw();
            }
        }
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::RedrawRequested => self.frame()?,
            WindowEvent::Resized(size) => {
                self.target
                    .handle_resize(&self.gpu, size.width, size.height)
                    .map_err(|e| e.to_string())?;
                self.last = Instant::now();
                self.window.request_redraw();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.dragging = state.is_pressed();
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(old) = self.cursor.replace(position).filter(|_| self.dragging) {
                    self.orbit((position.x - old.x) as f32, (position.y - old.y) as f32, 0.);
                }
            }
            WindowEvent::Focused(false) | WindowEvent::CursorLeft { .. } => {
                self.dragging = false;
                self.cursor = None;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 90.,
                };
                self.orbit(0., 0., lines);
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed() && !event.repeat =>
            {
                match event.physical_key {
                    PhysicalKey::Code(KeyCode::Escape) => {
                        events.exit();
                        return Ok(());
                    }
                    PhysicalKey::Code(KeyCode::Space) => self.paused = !self.paused,
                    PhysicalKey::Code(KeyCode::Tab) => {
                        self.index = (self.index + 1) % shots.len();
                        self.shot = shots[self.index].clone();
                    }
                    PhysicalKey::Code(KeyCode::KeyR) => self.shot = shots[self.index].clone(),
                    _ => return Ok(()),
                }
                self.last = Instant::now();
                self.title();
                self.window.request_redraw();
            }
            _ => {}
        }
        Ok(())
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.viewer.is_some() {
            return;
        }
        match Viewer::open(events, &self.scene, self.smoke, self.rules.clone()) {
            Ok(mut viewer) if self.smoke => {
                // Hidden windows may never receive RedrawRequested on Windows.
                self.failure = viewer.frame().err();
                viewer.gpu.wait_idle();
                if viewer.target.presented_frames() == 0 && self.failure.is_none() {
                    self.failure = Some("no frame presented in hidden preview".into());
                }
            }
            Ok(viewer) => {
                viewer.title();
                viewer.window.request_redraw();
                self.viewer = Some(viewer);
                return;
            }
            Err(error) => self.failure = Some(error),
        }
        events.exit();
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some(viewer) = &mut self.viewer {
            if let Err(error) = viewer.event(events, event, self.scene.shots()) {
                self.failure = Some(error);
                events.exit();
            }
        }
    }
}
