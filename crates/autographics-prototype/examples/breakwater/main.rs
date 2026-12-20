//! BREAKWATER — a procedural AGE first-person game. No external level or model files.
mod game;
mod hud;
mod models;
mod skyline;
mod sound;
mod visual;
mod yard;

use agp::renderer::{
    capture::capture_png,
    device::GpuDevice,
    target::{OffscreenTarget, WindowTarget},
};
use game::{Game, Input};
use std::{collections::HashSet, sync::Arc, time::Instant};
use visual::{Draw, Finish, Renderer, Shape};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window},
};

fn capture(path: &str, wet: bool, frames: u32, action: bool) {
    let gpu = GpuDevice::new().expect("AGE GPU");
    let target = OffscreenTarget::new(&gpu, 1600, 900).unwrap();
    let mut renderer = Renderer::new(&gpu, target.format);
    let mut game = Game::default();
    if action {
        game.yaw = 0.206;
        game.pitch = 0.107;
        for _ in 0..18 {
            game.step(
                1.0 / 60.0,
                &Input {
                    focus: true,
                    ..Default::default()
                },
                &renderer.walls,
            );
        }
        game.step(
            1.0 / 60.0,
            &Input {
                focus: true,
                fire: true,
                ..Default::default()
            },
            &renderer.walls,
        );
    }
    let mut draw = |g: &Game| {
        renderer.render(
            &gpu,
            target.view(),
            [target.width, target.height],
            g,
            false,
            wet,
        )
    };
    let stats = draw(&game);
    gpu.wait_idle();
    println!(
        "{} / {} / {stats:?}",
        gpu.adapter_info().name,
        gpu.adapter_info().backend
    );
    std::fs::write(path, capture_png(&gpu, &target).unwrap().0).expect("write PNG");
    if frames > 0 {
        let start = Instant::now();
        for _ in 0..frames {
            game.time += 1.0 / 60.0;
            draw(&game);
        }
        gpu.wait_idle();
        println!(
            "{frames} warm render frames, {:.2} ms/frame (offscreen, 1600x900, wet={wet})",
            start.elapsed().as_secs_f64() * 1000.0 / f64::from(frames)
        );
    }
}

struct Session {
    window: Arc<Window>,
    target: WindowTarget,
    gpu: GpuDevice,
    renderer: Renderer,
    sound: sound::Sound,
    game: Game,
    held: HashSet<KeyCode>,
    fire: bool,
    focus: bool,
    paused: bool,
    wet: bool,
    last: Instant,
}

impl Session {
    fn pause(&mut self, paused: bool) {
        self.paused = paused;
        self.sound.update(&self.game, paused);
        self.held.clear();
        self.fire = false;
        self.focus = false;
        self.last = Instant::now();
        self.window.set_cursor_visible(paused);
        if paused {
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        } else {
            let _ = self
                .window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined));
        }
        self.window.request_redraw();
    }

    fn frame(&mut self) {
        if self.target.is_minimized() {
            self.sound.update(&self.game, true);
            return;
        }
        let dt = self.last.elapsed().as_secs_f32().min(0.08);
        self.last = Instant::now();
        if !self.paused {
            use KeyCode::*;
            let down = |k| self.held.contains(&k);
            let axis = |a, b| i32::from(down(a)) as f32 - i32::from(down(b)) as f32;
            let input = Input {
                forward: axis(KeyW, KeyS),
                right: axis(KeyD, KeyA),
                jump: down(Space),
                fire: self.fire,
                focus: self.focus,
                sprint: down(ShiftLeft) || down(ShiftRight),
            };
            self.game.step(dt, &input, &self.renderer.walls);
        }
        self.sound.update(&self.game, self.paused);
        let size = [self.target.width, self.target.height];
        self.target
            .present_frame(&self.gpu, |view| {
                self.renderer
                    .render(&self.gpu, view, size, &self.game, self.paused, self.wet);
            })
            .expect("AGE present");
        if !self.paused && !self.game.won && self.game.health > 0.0 {
            self.window.request_redraw();
        }
    }
}

struct App(Option<Session>, bool);
impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.0.is_some() {
            return;
        }
        let window = Arc::new(
            events
                .create_window(
                    Window::default_attributes()
                        .with_visible(!self.1)
                        .with_title("BREAKWATER   /   AGE 3D")
                        .with_inner_size(PhysicalSize::new(1440, 810)),
                )
                .unwrap(),
        );
        let gpu = GpuDevice::new().expect("AGE GPU");
        let size = window.inner_size();
        let target =
            WindowTarget::new(&gpu, window.clone(), size.width.max(1), size.height.max(1)).unwrap();
        let renderer = Renderer::new(&gpu, target.format());
        window.request_redraw();
        self.0 = Some(Session {
            gpu,
            window,
            target,
            renderer,
            sound: sound::Sound::new(),
            game: Game::default(),
            held: HashSet::new(),
            paused: true,
            fire: false,
            focus: false,
            wet: true,
            last: Instant::now(),
        });
        // Hidden windows may never receive RedrawRequested on Windows.
        if self.1 {
            let s = self.0.as_mut().unwrap();
            s.frame();
            s.gpu.wait_idle();
            println!(
                "Presented {} AGE window frame(s)",
                s.target.presented_frames()
            );
            assert!(s.target.presented_frames() > 0);
            events.exit();
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: winit::event::DeviceId, event: DeviceEvent) {
        if let (Some(s), DeviceEvent::MouseMotion { delta: (x, y) }) = (&mut self.0, event) {
            if !s.paused && !s.game.won && s.game.health > 0.0 {
                let sensitivity = 0.002 * (1. - 0.42 * s.game.zoom);
                s.game.yaw -= x as f32 * sensitivity;
                s.game.pitch = (s.game.pitch - y as f32 * sensitivity).clamp(-1.48, 1.48);
            }
        }
    }
    fn window_event(
        &mut self,
        events: &ActiveEventLoop,
        _: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let Some(s) = &mut self.0 else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Focused(false) => s.pause(true),
            WindowEvent::Resized(size) => {
                s.target
                    .handle_resize(&s.gpu, size.width, size.height)
                    .unwrap();
                s.window.request_redraw();
            }
            WindowEvent::RedrawRequested => s.frame(),
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                if s.paused && down {
                    s.pause(false);
                } else if button == MouseButton::Left {
                    s.fire = down;
                } else if button == MouseButton::Right {
                    s.focus = down;
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(k) = event.physical_key {
                    if event.state.is_pressed() && !event.repeat {
                        match k {
                            KeyCode::Escape => events.exit(),
                            KeyCode::KeyP => s.pause(!s.paused),
                            KeyCode::KeyR => {
                                s.game = Game::default();
                                s.pause(false);
                            }
                            KeyCode::KeyF => {
                                s.wet = !s.wet;
                                s.window.request_redraw();
                            }
                            _ => {
                                s.held.insert(k);
                            }
                        }
                    } else if !event.state.is_pressed() {
                        s.held.remove(&k);
                    }
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let flag = |name| args.iter().any(|a| a == name);
    let value = |name| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
    };
    if flag("--capture") {
        let frames = value("--frames").map_or(0, |s| s.parse().expect("frame count"));
        capture(
            value("--capture").expect("PNG path"),
            !flag("--dry"),
            frames,
            flag("--action"),
        );
    } else {
        EventLoop::new()
            .unwrap()
            .run_app(&mut App(None, flag("--window-test")))
            .unwrap();
    }
}
