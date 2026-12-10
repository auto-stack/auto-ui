//! Interactive desktop 3D game window and composited HUD player for AGE Wave 1 scenes.
//!
//! Renders `--postfx`, `--lighting-env`, or `--instancing` Auto 3D projects into a live
//! resizable `winit` desktop window over `SurfaceRuntime` + `WindowTarget` + `IcedSurface`
//! (transparent HUD composited via `PortalQuadPipeline`), and also supports headless
//! `--smoke-frames` verification without claiming OS window focus.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use agp::core::composition::SurfaceId;
use agp::host::iced_surface::{IcedSurface, SurfaceElement, SurfaceUi};
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::lighting_env::LightingEnvFrame;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::capture::{capture_png, sha256_hex};
use agp::renderer::composition::{FullScreenBlit, PortalQuadPipeline};
use agp::renderer::target::OffscreenTarget;
use agp::renderer::{GpuDevice, WindowTarget};
#[cfg(windows)]
use autographics_auto_driver::lighting_env_scene::PreparedLightingEnv;
use autographics_auto_driver::lighting_env_scene::LightingEnvSession;
#[cfg(windows)]
use autographics_auto_driver::procedural_scene::PreparedProceduralScene;
use autographics_auto_driver::procedural_scene::ProceduralSceneSession;
use glam::{Mat4, Vec3};
use iced::widget::{column, container, row, text, Space};
use iced::{Alignment, Background, Border, Color, Length};
use iced_wgpu::core::Size;
use iced_wgpu::wgpu;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

const DEFAULT_EYE: Vec3 = Vec3::new(0.0, 4.0, 10.0);
const DEFAULT_WIDTH: u32 = 1280;
const DEFAULT_HEIGHT: u32 = 720;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SceneProfile {
    PostFx,
    LightingEnv,
    Instancing,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BackendKind {
    Av,
    Ac,
    A2r,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GameModeChoice {
    Auto,
    NeonTunnelRunner,
    None,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PlayStatus {
    Playing,
    Paused,
    GameOver,
}

#[derive(Clone)]
enum PrebuiltSource {
    LoadDir(PathBuf),
    TempPrepare(PathBuf),
}

impl PrebuiltSource {
    fn path(&self) -> &Path {
        match self {
            Self::LoadDir(p) | Self::TempPrepare(p) => p.as_path(),
        }
    }

    fn is_load(&self) -> bool {
        matches!(self, Self::LoadDir(_))
    }

    fn cleanup(&self) {
        if let Self::TempPrepare(dir) = self {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

struct LaunchConfig {
    project: PathBuf,
    profile: SceneProfile,
    backend: BackendKind,
    ac_load: Option<PathBuf>,
    a2r_load: Option<PathBuf>,
    width: u32,
    height: u32,
    title: String,
    game_mode: bool,
    smoke_frames: Option<u32>,
    smoke_out: Option<PathBuf>,
}

struct TempDirGuard(Option<PrebuiltSource>);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if let Some(src) = &self.0 {
            src.cleanup();
        }
    }
}

enum ActiveSession {
    Lighting(LightingEnvSession),
    Procedural(ProceduralSceneSession),
}

impl ActiveSession {
    fn surface(&self) -> SurfaceId {
        match self {
            Self::Lighting(s) => s.surface(),
            Self::Procedural(s) => s.surface(),
        }
    }

    fn backend(&self) -> &'static str {
        match self {
            Self::Lighting(s) => s.backend(),
            Self::Procedural(s) => s.backend(),
        }
    }

    fn mesh_uploads(&self) -> u64 {
        match self {
            Self::Lighting(s) => s.mesh_uploads(),
            Self::Procedural(s) => s.mesh_uploads(),
        }
    }

    fn send(&mut self, runtime: &mut SurfaceRuntime, msg: &str) -> Result<(), String> {
        match self {
            Self::Lighting(s) => s.send(runtime, msg),
            Self::Procedural(s) => s.send(runtime, msg),
        }
    }

    fn step(&mut self, runtime: &mut SurfaceRuntime, seconds: f32) -> Result<(), String> {
        match self {
            Self::Lighting(s) => s.step(runtime, seconds),
            Self::Procedural(s) => s.step(runtime, seconds),
        }
    }

    fn resize(&mut self, runtime: &mut SurfaceRuntime, pixels: [f32; 2]) -> Result<(), String> {
        match self {
            Self::Lighting(s) => s.resize(runtime, pixels),
            Self::Procedural(s) => s.resize(runtime, pixels),
        }
    }

    fn reset_elapsed(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
        match self {
            Self::Lighting(s) => s.reset_elapsed(runtime),
            Self::Procedural(s) => s.reset_elapsed(runtime),
        }
    }

    fn close(&mut self, runtime: &mut SurfaceRuntime) -> Result<(), String> {
        match self {
            Self::Lighting(s) => s.close(runtime),
            Self::Procedural(s) => s.close(runtime),
        }
    }

    fn current_frame(&self) -> Option<&LightingEnvFrame> {
        match self {
            Self::Lighting(s) => Some(s.current_frame()),
            Self::Procedural(_) => None,
        }
    }
}

struct HudState {
    game_mode: bool,
    status: PlayStatus,
    lives: u8,
    score: f64,
    best_score: u64,
    distance: f32,
    speed_mult: f32,
    grace_timer: f32,
    invuln_timer: f32,
    hit_recover_timer: f32,
    shield_active: bool,
    shield_timer: f32,
    shield_cooldown: f32,
    toast: Option<(String, f32)>,
    fps_smooth: f32,
    lane_hint: i32,
    backend: &'static str,
}

impl HudState {
    fn new(game_mode: bool, backend: &'static str) -> Self {
        let mut s = Self {
            game_mode,
            status: PlayStatus::Playing,
            lives: 3,
            score: 0.0,
            best_score: 0,
            distance: 0.0,
            speed_mult: 1.0,
            grace_timer: 2.0,
            invuln_timer: 0.0,
            hit_recover_timer: 0.0,
            shield_active: false,
            shield_timer: 0.0,
            shield_cooldown: 0.0,
            toast: None,
            fps_smooth: 60.0,
            lane_hint: 0,
            backend,
        };
        if game_mode {
            s.toast = Some(("NEON TUNNEL RUNNER - DODGE OBSTACLES!".to_owned(), 2.2));
        }
        s
    }

    fn reset_run(&mut self) {
        self.status = PlayStatus::Playing;
        self.lives = 3;
        self.score = 0.0;
        self.distance = 0.0;
        self.speed_mult = 1.0;
        self.grace_timer = 2.0;
        self.invuln_timer = 0.0;
        self.hit_recover_timer = 0.0;
        self.shield_active = false;
        self.shield_timer = 0.0;
        self.shield_cooldown = 0.0;
        self.lane_hint = 0;
        self.toast = Some(("RUN RESET - LAUNCH!".to_owned(), 1.6));
    }

    fn update_fps(&mut self, wall_dt: f32) {
        if wall_dt > 0.0005 {
            let inst_fps = (1.0 / wall_dt).clamp(1.0, 240.0);
            self.fps_smooth = self.fps_smooth * 0.9 + inst_fps * 0.1;
        }
    }

    fn advance_timers(&mut self, sim_dt: f32, session: &mut ActiveSession, runtime: &mut SurfaceRuntime) {
        if let Some((_, ttl)) = &mut self.toast {
            *ttl -= sim_dt;
            if *ttl <= 0.0 {
                self.toast = None;
            }
        }
        if !self.game_mode || self.status != PlayStatus::Playing {
            return;
        }

        // Distance, speed curve, and score progression.
        self.speed_mult = 1.0 + (self.distance / 500.0).min(1.4);
        self.distance += 14.0 * sim_dt * self.speed_mult;
        self.score += f64::from(sim_dt) * 120.0 * f64::from(self.speed_mult);
        self.best_score = self.best_score.max(self.score as u64);

        self.grace_timer = (self.grace_timer - sim_dt).max(0.0);
        self.invuln_timer = (self.invuln_timer - sim_dt).max(0.0);
        self.shield_cooldown = (self.shield_cooldown - sim_dt).max(0.0);

        if self.hit_recover_timer > 0.0 {
            self.hit_recover_timer -= sim_dt;
            if self.hit_recover_timer <= 0.0 {
                self.hit_recover_timer = 0.0;
                // Optional Recover hook; scenes without Recover ignore gracefully.
                let _ = session.send(runtime, "Recover");
            }
        }

        if self.shield_active {
            self.shield_timer -= sim_dt;
            if self.shield_timer <= 0.0 {
                self.shield_timer = 0.0;
                self.shield_active = false;
                self.shield_cooldown = 2.5;
                let _ = session.send(runtime, "Shield");
                self.toast = Some(("SHIELD DEPLETED".to_owned(), 1.2));
            }
        }

        // Live 3D obstacle collision read directly from projected LightingEnvFrame.
        if self.grace_timer <= 0.0 && self.invuln_timer <= 0.0 {
            if check_tunnel_collision(session.current_frame()) {
                if self.shield_active {
                    self.score += 150.0;
                    self.best_score = self.best_score.max(self.score as u64);
                    self.invuln_timer = 0.85;
                    self.shield_active = false;
                    self.shield_timer = 0.0;
                    self.shield_cooldown = 2.5;
                    let _ = session.send(runtime, "Shield");
                    self.toast = Some(("SHIELD DEFLECT +150!".to_owned(), 1.5));
                } else {
                    let _ = session.send(runtime, "Hit");
                    self.lives = self.lives.saturating_sub(1);
                    self.invuln_timer = 1.25;
                    self.hit_recover_timer = 0.65;
                    if self.lives == 0 {
                        self.status = PlayStatus::GameOver;
                        self.hit_recover_timer = 0.0;
                        self.toast = Some(("GAME OVER".to_owned(), 4.0));
                    } else {
                        self.toast = Some(("HULL IMPACT! -1 LIFE".to_owned(), 1.4));
                    }
                }
            }
        }
    }
}

fn check_tunnel_collision(frame: Option<&LightingEnvFrame>) -> bool {
    let Some(frame) = frame else {
        return false;
    };
    let craft = frame
        .batches
        .iter()
        .find(|b| b.mesh.1.starts_with("primitive:cone") && b.items.len() == 1);
    let gates = frame
        .batches
        .iter()
        .find(|b| b.mesh.1.starts_with("primitive:box") && b.items.len() >= 8 && !b.maps.is_empty());
    let (Some(craft_batch), Some(gate_batch)) = (craft, gates) else {
        return false;
    };
    let ship_pos = craft_batch.items[0].model.col(3);
    let ship_x = ship_pos.x;
    let ship_z = ship_pos.z;
    for gate in &gate_batch.items {
        let gate_pos = gate.model.col(3);
        if (gate_pos.z - ship_z).abs() < 0.72 && (gate_pos.x - ship_x).abs() < 0.85 {
            return true;
        }
    }
    false
}

fn hud_panel_style(border_color: Color) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(Color::from_rgba8(8, 12, 26, 0.78))),
        border: Border {
            color: border_color,
            width: 1.5,
            radius: 8.0.into(),
        },
        text_color: Some(Color::from_rgb8(232, 244, 255)),
        ..Default::default()
    }
}

impl SurfaceUi for HudState {
    type Message = String;

    fn view(&self) -> SurfaceElement<'_, String> {
        let cyan = Color::from_rgb8(56, 232, 255);
        let magenta = Color::from_rgb8(255, 72, 185);
        let amber = Color::from_rgb8(255, 198, 72);
        let slate = Color::from_rgb8(165, 188, 220);

        let top_bar: SurfaceElement<'_, String> = if self.game_mode {
            let hearts: String = (0..3)
                .map(|i| if i < self.lives { "[*]" } else { "[ ]" })
                .collect::<Vec<_>>()
                .join(" ");
            let shield_label = if self.shield_active {
                format!("SHIELD ACTIVE {:.1}s", self.shield_timer)
            } else if self.shield_cooldown > 0.0 {
                format!("RECHARGE {:.1}s", self.shield_cooldown)
            } else {
                "SHIELD READY".to_owned()
            };
            let lane_label = match self.lane_hint {
                -1 => "LANE L",
                1 => "LANE R",
                _ => "LANE C",
            };
            let stats_pill = container(
                row![
                    text(format!("SCORE {:06}", self.score as u64)).size(16).color(cyan),
                    text(format!("BEST {:06}", self.best_score)).size(14).color(slate),
                    text(format!("DIST {:04}m", self.distance as u64)).size(14).color(Color::WHITE),
                    text(format!("SPEED {:.2}x", self.speed_mult)).size(14).color(amber),
                    text(lane_label).size(14).color(cyan),
                ]
                .spacing(16)
                .align_y(Alignment::Center),
            )
            .padding([8, 14])
            .style(move |_| hud_panel_style(Color::from_rgba8(56, 232, 255, 0.55)));

            let shield_color = if self.shield_active {
                cyan
            } else if self.shield_cooldown > 0.0 {
                amber
            } else {
                Color::from_rgb8(110, 255, 168)
            };
            let right_pill = container(
                row![
                    text(format!("LIVES {hearts}")).size(15).color(magenta),
                    text(shield_label).size(14).color(shield_color),
                    text(format!("{:.0} FPS ({})", self.fps_smooth, self.backend))
                        .size(13)
                        .color(slate),
                ]
                .spacing(14)
                .align_y(Alignment::Center),
            )
            .padding([8, 14])
            .style(move |_| hud_panel_style(Color::from_rgba8(255, 72, 185, 0.55)));

            row![
                stats_pill,
                Space::new().width(Length::Fill),
                right_pill,
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into()
        } else {
            container(
                row![
                    text("AGE 3D LIVE WINDOW").size(15).color(cyan),
                    text(format!("{:.0} FPS ({})", self.fps_smooth, self.backend))
                        .size(14)
                        .color(slate),
                ]
                .spacing(16),
            )
            .padding([8, 14])
            .style(move |_| hud_panel_style(Color::from_rgba8(56, 232, 255, 0.55)))
            .into()
        };

        let center_overlay: SurfaceElement<'_, String> = match (self.game_mode, self.status) {
            (true, PlayStatus::Paused) => container(
                container(
                    column![
                        text("PAUSED").size(32).color(cyan),
                        text("Press [P] to Resume   |   [R] to Restart")
                            .size(16)
                            .color(Color::WHITE),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center),
                )
                .padding([22, 34])
                .style(move |_| hud_panel_style(cyan)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into(),
            (true, PlayStatus::GameOver) => container(
                container(
                    column![
                        text("GAME OVER").size(36).color(magenta),
                        text(format!(
                            "FINAL SCORE: {:06}    BEST: {:06}",
                            self.score as u64, self.best_score
                        ))
                        .size(18)
                        .color(cyan),
                        text(format!("DISTANCE TRAVELED: {}m", self.distance as u64))
                            .size(15)
                            .color(slate),
                        text("Press [R] or [ENTER] to Play Again   |   [ESC] to Quit")
                            .size(15)
                            .color(Color::WHITE),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center),
                )
                .padding([24, 36])
                .style(move |_| hud_panel_style(magenta)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into(),
            _ => {
                if let Some((msg, _)) = &self.toast {
                    container(
                        container(text(msg.clone()).size(16).color(amber))
                            .padding([6, 16])
                            .style(move |_| hud_panel_style(amber)),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding([12, 0])
                    .align_x(Alignment::Center)
                    .align_y(iced::alignment::Vertical::Top)
                    .into()
                } else {
                    Space::new().height(Length::Fill).into()
                }
            }
        };

        let controls_text = if self.game_mode {
            "[LEFT / A] Steer Left   |   [RIGHT / D] Steer Right   |   [SPACE / SHIFT] Shield   |   [P] Pause   |   [R] Restart   |   [ESC] Quit"
        } else {
            "[LEFT / A] Left   |   [RIGHT / D] Right   |   [SPACE] Shield   |   [H] Hit   |   [R] Restart   |   [ESC] Quit"
        };

        let bottom_bar = container(
            container(text(controls_text).size(13).color(slate))
                .padding([6, 14])
                .style(move |_| hud_panel_style(Color::from_rgba8(120, 160, 210, 0.35))),
        )
        .width(Length::Fill)
        .align_x(Alignment::Center);

        container(
            column![top_bar, center_overlay, bottom_bar]
                .spacing(6)
                .height(Length::Fill)
                .width(Length::Fill),
        )
        .padding(14)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn update(&mut self, _message: String) {}

    fn background(&self) -> Color {
        Color::TRANSPARENT
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

struct WindowHost {
    title: String,
    initial_logical: [u32; 2],
    window: Option<Arc<Window>>,
    target: Option<WindowTarget>,
    blit: Option<FullScreenBlit>,
    hud_quad: Option<PortalQuadPipeline>,
    iced: Option<IcedSurface>,
    runtime: SurfaceRuntime,
    session: ActiveSession,
    hud: HudState,
    last_tick: Instant,
    _temp_guard: TempDirGuard,
}

impl WindowHost {
    fn handle_key(&mut self, code: KeyCode, event_loop: &ActiveEventLoop) {
        if code == KeyCode::Escape {
            let _ = self.session.close(&mut self.runtime);
            event_loop.exit();
            return;
        }
        if self.hud.game_mode && code == KeyCode::KeyP && self.hud.status != PlayStatus::GameOver {
            self.hud.status = match self.hud.status {
                PlayStatus::Playing => {
                    self.hud.toast = Some(("PAUSED".to_owned(), 0.8));
                    PlayStatus::Paused
                }
                PlayStatus::Paused => {
                    self.hud.toast = Some(("RESUMED".to_owned(), 0.8));
                    PlayStatus::Playing
                }
                PlayStatus::GameOver => PlayStatus::GameOver,
            };
            return;
        }
        if code == KeyCode::KeyR || (self.hud.game_mode && code == KeyCode::Enter && self.hud.status == PlayStatus::GameOver) {
            if self.session.send(&mut self.runtime, "Restart").is_ok() {
                let _ = self.session.reset_elapsed(&mut self.runtime);
                self.hud.reset_run();
            }
            return;
        }
        if self.hud.game_mode && self.hud.status != PlayStatus::Playing {
            return;
        }

        match code {
            KeyCode::ArrowLeft | KeyCode::KeyA => {
                if self.session.send(&mut self.runtime, "Left").is_ok() {
                    self.hud.lane_hint = (self.hud.lane_hint - 1).max(-1);
                }
            }
            KeyCode::ArrowRight | KeyCode::KeyD => {
                if self.session.send(&mut self.runtime, "Right").is_ok() {
                    self.hud.lane_hint = (self.hud.lane_hint + 1).min(1);
                }
            }
            KeyCode::Space | KeyCode::KeyW | KeyCode::ShiftLeft | KeyCode::ShiftRight => {
                if !self.hud.game_mode {
                    let _ = self.session.send(&mut self.runtime, "Shield");
                } else if self.hud.shield_active {
                    if self.session.send(&mut self.runtime, "Shield").is_ok() {
                        self.hud.shield_active = false;
                        self.hud.shield_timer = 0.0;
                        self.hud.shield_cooldown = 1.0;
                        self.hud.toast = Some(("SHIELD OFF".to_owned(), 0.8));
                    }
                } else if self.hud.shield_cooldown <= 0.0 {
                    if self.session.send(&mut self.runtime, "Shield").is_ok() {
                        self.hud.shield_active = true;
                        self.hud.shield_timer = 3.5;
                        self.hud.toast = Some(("SHIELD ACTIVATED!".to_owned(), 1.1));
                    }
                } else {
                    self.hud.toast = Some(("SHIELD RECHARGING...".to_owned(), 0.9));
                }
            }
            KeyCode::KeyH => {
                if !self.hud.game_mode {
                    let _ = self.session.send(&mut self.runtime, "Hit");
                } else if self.hud.invuln_timer <= 0.0 {
                    let _ = self.session.send(&mut self.runtime, "Hit");
                    self.hud.lives = self.hud.lives.saturating_sub(1);
                    self.hud.invuln_timer = 1.25;
                    self.hud.hit_recover_timer = 0.65;
                    if self.hud.lives == 0 {
                        self.hud.status = PlayStatus::GameOver;
                        self.hud.hit_recover_timer = 0.0;
                        self.hud.toast = Some(("GAME OVER".to_owned(), 4.0));
                    } else {
                        self.hud.toast = Some(("MANUAL HIT!".to_owned(), 1.0));
                    }
                }
            }
            _ => {}
        }
    }

    fn render_frame(&mut self) {
        let now = Instant::now();
        let wall_dt = (now - self.last_tick).as_secs_f32().clamp(0.0, 0.05);
        self.last_tick = now;
        self.hud.update_fps(wall_dt);

        let sim_dt = if !self.hud.game_mode || self.hud.status == PlayStatus::Playing {
            wall_dt * self.hud.speed_mult
        } else {
            0.0
        };
        if sim_dt > 0.0 {
            let _ = self.session.step(&mut self.runtime, sim_dt);
            self.hud.advance_timers(sim_dt, &mut self.session, &mut self.runtime);
        }

        if self.runtime.frame(None, &Default::default()).is_err() {
            return;
        }
        let surface_id = self.session.surface();
        let (Some(target), Some(blit), Some(hud_quad), Some(iced)) = (
            self.target.as_mut(),
            self.blit.as_ref(),
            self.hud_quad.as_ref(),
            self.iced.as_mut(),
        ) else {
            return;
        };

        let _ = iced.frame(
            &mut self.hud,
            &[],
            iced_wgpu::core::mouse::Cursor::Unavailable,
        );
        let hud_view = iced.content();
        let (phys_w, phys_h) = (target.width.max(1) as f32, target.height.max(1) as f32);
        let gpu = self.runtime.gpu();
        let Some(scene_slot) = self.runtime.slot(surface_id) else {
            return;
        };
        let scene_view = scene_slot.target.view();

        let _ = target.present_frame(gpu, |swapchain_view| {
            composite_scene_and_hud(
                gpu,
                blit,
                hud_quad,
                swapchain_view,
                scene_view,
                hud_view,
                phys_w,
                phys_h,
                "age-3d-window present",
            );
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn composite_scene_and_hud(
    gpu: &GpuDevice,
    blit: &FullScreenBlit,
    hud_quad: &PortalQuadPipeline,
    dst_view: &wgpu::TextureView,
    scene_view: &wgpu::TextureView,
    hud_view: &wgpu::TextureView,
    phys_w: f32,
    phys_h: f32,
    label: &str,
) {
    let mut encoder = gpu
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
    blit.blit(gpu.device(), &mut encoder, dst_view, scene_view);
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });
        hud_quad.draw(
            gpu.device(),
            gpu.queue(),
            &mut pass,
            hud_view,
            [0.0, 0.0, phys_w, phys_h],
            None,
            [phys_w, phys_h],
        );
    }
    gpu.queue().submit([encoder.finish()]);
}

impl ApplicationHandler for WindowHost {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(self.title.clone())
            .with_inner_size(winit::dpi::LogicalSize::new(
                self.initial_logical[0],
                self.initial_logical[1],
            ))
            .with_min_inner_size(winit::dpi::LogicalSize::new(640u32, 360u32));
        let Ok(window) = event_loop.create_window(attrs) else {
            eprintln!("failed to create desktop game window");
            event_loop.exit();
            return;
        };
        let window = Arc::new(window);
        let phys = window.inner_size();
        let phys_w = phys.width.max(1);
        let phys_h = phys.height.max(1);
        let scale = window.scale_factor().max(1.0) as f32;
        let logical_w = phys_w as f32 / scale;
        let logical_h = phys_h as f32 / scale;

        let Ok(target) = WindowTarget::new(self.runtime.gpu(), window.clone(), phys_w, phys_h) else {
            eprintln!("failed to initialize wgpu WindowTarget");
            event_loop.exit();
            return;
        };
        let format = target.format();
        let device = self.runtime.gpu().device();
        let blit = FullScreenBlit::new(device, format);
        let hud_quad = PortalQuadPipeline::new(device, format);
        let Ok(iced) = IcedSurface::new(self.runtime.gpu(), Size::new(logical_w, logical_h), scale)
        else {
            eprintln!("failed to initialize HUD IcedSurface");
            event_loop.exit();
            return;
        };
        let _ = self
            .session
            .resize(&mut self.runtime, [phys_w as f32, phys_h as f32]);

        self.window = Some(window.clone());
        window.focus_window();
        self.target = Some(target);
        self.blit = Some(blit);
        self.hud_quad = Some(hud_quad);
        self.iced = Some(iced);
        self.last_tick = Instant::now();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                let _ = self.session.close(&mut self.runtime);
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if size.width == 0 || size.height == 0 {
                    return;
                }
                let scale = self
                    .window
                    .as_ref()
                    .map(|w| w.scale_factor().max(1.0) as f32)
                    .unwrap_or(1.0);
                if let Some(target) = self.target.as_mut() {
                    let _ = target.handle_resize(self.runtime.gpu(), size.width, size.height);
                }
                if let Some(iced) = self.iced.as_mut() {
                    let _ = iced.resize(
                        self.runtime.gpu(),
                        Size::new(size.width as f32 / scale, size.height as f32 / scale),
                    );
                }
                let _ = self
                    .session
                    .resize(&mut self.runtime, [size.width as f32, size.height as f32]);
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.handle_key(code, event_loop);
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_frame();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(8),
        ));
    }
}

fn default_instancing_view_proj(aspect: f32) -> Mat4 {
    Camera3d {
        eye: DEFAULT_EYE,
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect: aspect.max(0.1),
            near: 0.1,
            far: 200.0,
        },
    }
    .view_proj()
}

fn load_modules(project: &Path) -> Result<Vec<(String, String)>, String> {
    let entries = fs::read_dir(project).map_err(|error| format!("{}: {error}", project.display()))?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", project.display()))?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("at") {
            paths.push(path);
        }
    }
    paths.sort();
    let mut modules = Vec::new();
    for path in paths {
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let source = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        modules.push((stem.to_owned(), source));
    }
    if !modules.iter().any(|(id, _)| id == "main") {
        let main_path = project.join("main.at");
        return Err(format!("{}: missing main.at", main_path.display()));
    }
    Ok(modules)
}

fn resolve_tex_root(project: &Path, profile: SceneProfile) -> Option<PathBuf> {
    if profile != SceneProfile::PostFx {
        return None;
    }
    if project.file_name().and_then(|s| s.to_str()) == Some("src") && !project.join("textures").is_dir() {
        Some(
            project
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| project.to_path_buf()),
        )
    } else {
        Some(project.to_path_buf())
    }
}

fn detect_neon_tunnel_runner(project: &Path, choice: GameModeChoice) -> bool {
    match choice {
        GameModeChoice::NeonTunnelRunner => true,
        GameModeChoice::None => false,
        GameModeChoice::Auto => {
            let candidates = [
                project.join("showcase.json"),
                project
                    .parent()
                    .map(|p| p.join("showcase.json"))
                    .unwrap_or_else(|| project.join("showcase.json")),
            ];
            for path in candidates {
                if let Ok(text) = fs::read_to_string(path) {
                    if text.contains("neon_tunnel_runner") {
                        return true;
                    }
                }
            }
            project.to_string_lossy().contains("neon_tunnel_runner")
        }
    }
}

fn parse_size(raw: &str) -> Result<(u32, u32), String> {
    let Some((w, h)) = raw.split_once('x').or_else(|| raw.split_once('X')) else {
        return Err(format!("invalid --size `{raw}`: expected WxH (e.g. 1280x720)"));
    };
    let width: u32 = w
        .parse()
        .map_err(|_| format!("invalid width in --size `{raw}`"))?;
    let height: u32 = h
        .parse()
        .map_err(|_| format!("invalid height in --size `{raw}`"))?;
    if width < 160 || height < 120 {
        return Err(format!("--size `{raw}` must be at least 160x120"));
    }
    Ok((width, height))
}

fn parse_args() -> Result<LaunchConfig, String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let usage = "usage: age-3d-window <project-directory> [--postfx|--lighting-env|--instancing] [--backend av|ac|a2r] [--ac-load DIR|--a2r-load DIR] [--size WxH] [--title TITLE] [--game auto|neon-tunnel-runner|none] [--smoke-frames N --smoke-out PATH]";
    let Some((first, rest)) = args.split_first() else {
        return Err(usage.into());
    };
    let project = PathBuf::from(first);
    let mut profile = SceneProfile::PostFx;
    let mut backend = if cfg!(windows) {
        BackendKind::Ac
    } else {
        BackendKind::Av
    };
    let mut ac_load: Option<PathBuf> = None;
    let mut a2r_load: Option<PathBuf> = None;
    let mut width = DEFAULT_WIDTH;
    let mut height = DEFAULT_HEIGHT;
    let mut title: Option<String> = None;
    let mut game_choice = GameModeChoice::Auto;
    let mut smoke_frames: Option<u32> = None;
    let mut smoke_out: Option<PathBuf> = None;

    let mut i = 0usize;
    while i < rest.len() {
        let Some(flag) = rest[i].to_str() else {
            return Err("CLI argument must be UTF-8".into());
        };
        match flag {
            "--postfx" => profile = SceneProfile::PostFx,
            "--lighting-env" => profile = SceneProfile::LightingEnv,
            "--instancing" => profile = SceneProfile::Instancing,
            "--backend" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                backend = match val {
                    "av" => BackendKind::Av,
                    "ac" => BackendKind::Ac,
                    "a2r" => BackendKind::A2r,
                    other => return Err(format!("unknown --backend `{other}` (expected av|ac|a2r)")),
                };
            }
            "--ac-load" => {
                i += 1;
                ac_load = Some(PathBuf::from(rest.get(i).ok_or(usage)?));
                backend = BackendKind::Ac;
            }
            "--a2r-load" => {
                i += 1;
                a2r_load = Some(PathBuf::from(rest.get(i).ok_or(usage)?));
                backend = BackendKind::A2r;
            }
            "--size" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                (width, height) = parse_size(val)?;
            }
            "--title" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                title = Some(val.to_owned());
            }
            "--game" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                game_choice = match val {
                    "auto" => GameModeChoice::Auto,
                    "neon-tunnel-runner" => GameModeChoice::NeonTunnelRunner,
                    "none" => GameModeChoice::None,
                    other => return Err(format!("unknown --game `{other}`")),
                };
            }
            "--smoke-frames" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                let count = val.parse::<u32>().map_err(|_| "invalid --smoke-frames")?;
                if count == 0 {
                    return Err("--smoke-frames must be >= 1".into());
                }
                smoke_frames = Some(count);
            }
            "--smoke-out" => {
                i += 1;
                smoke_out = Some(PathBuf::from(rest.get(i).ok_or(usage)?));
            }
            _ => return Err(format!("unknown option `{flag}`\n{usage}")),
        }
        i += 1;
    }

    if smoke_frames.is_some() != smoke_out.is_some() {
        return Err("--smoke-frames and --smoke-out must be supplied together".into());
    }

    let game_mode = detect_neon_tunnel_runner(&project, game_choice);
    let title = title.unwrap_or_else(|| {
        if game_mode {
            "Neon Tunnel Runner - AGE 3D Live Game".to_owned()
        } else {
            "AGE 3D Live Window".to_owned()
        }
    });

    Ok(LaunchConfig {
        project,
        profile,
        backend,
        ac_load,
        a2r_load,
        width,
        height,
        title,
        game_mode,
        smoke_frames,
        smoke_out,
    })
}

fn temp_module_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("age_3d_window_{tag}_{}_{}", std::process::id(), nanos))
}

fn mount_session(
    cfg: &LaunchConfig,
    runtime: &mut SurfaceRuntime,
) -> Result<(ActiveSession, TempDirGuard), String> {
    let modules = load_modules(&cfg.project)?;
    let tex_root = resolve_tex_root(&cfg.project, cfg.profile);
    let pixels = [cfg.width as f32, cfg.height as f32];
    let vp = default_instancing_view_proj(pixels[0] / pixels[1]);

    #[cfg(not(windows))]
    if cfg.backend != BackendKind::Av {
        return Err("AC and A2R window backends require Windows x64".into());
    }

    let mut guard = TempDirGuard(None);

    let session = match cfg.profile {
        SceneProfile::PostFx | SceneProfile::LightingEnv => {
            let is_postfx = cfg.profile == SceneProfile::PostFx;
            #[cfg(windows)]
            let prepared = match cfg.backend {
                BackendKind::Av => None,
                BackendKind::Ac => {
                    let src = match &cfg.ac_load {
                        Some(dir) => PrebuiltSource::LoadDir(dir.clone()),
                        None => {
                            let dir = temp_module_dir("ac");
                            fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                            PrebuiltSource::TempPrepare(dir)
                        }
                    };
                    let dir = src.path().to_path_buf();
                    let is_load = src.is_load();
                    guard.0 = Some(src);
                    let prep = match (is_load, is_postfx) {
                        (true, true) => PreparedLightingEnv::load_ac_materials_postfx(
                            &modules, "main", tex_root.clone(), &dir, pixels, DEFAULT_EYE, vp,
                        )?,
                        (false, true) => PreparedLightingEnv::prepare_ac_materials_postfx(
                            &modules, "main", tex_root.clone(), &dir, pixels, DEFAULT_EYE, vp,
                        )?,
                        (true, false) => PreparedLightingEnv::load_ac(
                            &modules, "main", &dir, pixels, DEFAULT_EYE, vp,
                        )?,
                        (false, false) => PreparedLightingEnv::prepare_ac(
                            &modules, "main", &dir, pixels, DEFAULT_EYE, vp,
                        )?,
                    };
                    Some(prep)
                }
                BackendKind::A2r => {
                    let src = match &cfg.a2r_load {
                        Some(dir) => PrebuiltSource::LoadDir(dir.clone()),
                        None => {
                            let dir = temp_module_dir("a2r");
                            fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                            PrebuiltSource::TempPrepare(dir)
                        }
                    };
                    let dir = src.path().to_path_buf();
                    let is_load = src.is_load();
                    guard.0 = Some(src);
                    let prep = match (is_load, is_postfx) {
                        (true, true) => PreparedLightingEnv::load_a2r_materials_postfx(
                            &modules, "main", tex_root.clone(), &dir, pixels, DEFAULT_EYE, vp,
                        )?,
                        (false, true) => PreparedLightingEnv::prepare_a2r_materials_postfx(
                            &modules, "main", tex_root.clone(), &dir, pixels, DEFAULT_EYE, vp,
                        )?,
                        (true, false) => PreparedLightingEnv::load_a2r(
                            &modules, "main", &dir, pixels, DEFAULT_EYE, vp,
                        )?,
                        (false, false) => PreparedLightingEnv::prepare_a2r(
                            &modules, "main", &dir, pixels, DEFAULT_EYE, vp,
                        )?,
                    };
                    Some(prep)
                }
            };
            #[cfg(not(windows))]
            let prepared: Option<()> = None;

            let mounted = match prepared {
                #[cfg(windows)]
                Some(prep) => prep.mount(runtime, pixels, DEFAULT_EYE, vp)?,
                #[cfg(not(windows))]
                Some(_) => unreachable!(),
                None => {
                    if is_postfx {
                        LightingEnvSession::mount_materials_postfx(
                            runtime, &modules, "main", tex_root, pixels, DEFAULT_EYE, vp,
                        )?
                    } else {
                        LightingEnvSession::mount(
                            runtime, &modules, "main", pixels, DEFAULT_EYE, vp,
                        )?
                    }
                }
            };
            ActiveSession::Lighting(mounted)
        }
        SceneProfile::Instancing => {
            #[cfg(windows)]
            let prepared = match cfg.backend {
                BackendKind::Av => None,
                BackendKind::Ac => {
                    let src = match &cfg.ac_load {
                        Some(dir) => PrebuiltSource::LoadDir(dir.clone()),
                        None => {
                            let dir = temp_module_dir("ac_proc");
                            fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                            PrebuiltSource::TempPrepare(dir)
                        }
                    };
                    let dir = src.path().to_path_buf();
                    let is_load = src.is_load();
                    guard.0 = Some(src);
                    Some(if is_load {
                        PreparedProceduralScene::load_ac(&modules, "main", &dir)?
                    } else {
                        PreparedProceduralScene::prepare_ac(&modules, "main", &dir)?
                    })
                }
                BackendKind::A2r => {
                    let src = match &cfg.a2r_load {
                        Some(dir) => PrebuiltSource::LoadDir(dir.clone()),
                        None => {
                            let dir = temp_module_dir("a2r_proc");
                            fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                            PrebuiltSource::TempPrepare(dir)
                        }
                    };
                    let dir = src.path().to_path_buf();
                    let is_load = src.is_load();
                    guard.0 = Some(src);
                    Some(if is_load {
                        PreparedProceduralScene::load_a2r(&modules, "main", &dir)?
                    } else {
                        PreparedProceduralScene::prepare_a2r(&modules, "main", &dir)?
                    })
                }
            };
            #[cfg(not(windows))]
            let prepared: Option<()> = None;

            let mounted = match prepared {
                #[cfg(windows)]
                Some(prep) => prep.mount(runtime, pixels, vp)?,
                #[cfg(not(windows))]
                Some(_) => unreachable!(),
                None => ProceduralSceneSession::mount(runtime, &modules, "main", pixels, vp)?,
            };
            ActiveSession::Procedural(mounted)
        }
    };

    Ok((session, guard))
}

fn run_smoke(
    cfg: &LaunchConfig,
    frames: u32,
    out_path: &Path,
) -> Result<(), String> {
    let gpu = GpuDevice::new().map_err(|error| error.to_string())?;
    let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
    let (mut session, _guard) = mount_session(cfg, &mut runtime)?;

    let (w, h) = (cfg.width, cfg.height);
    let mut hud = HudState::new(cfg.game_mode, session.backend());
    let mut iced = IcedSurface::new(runtime.gpu(), Size::new(w as f32, h as f32), 1.0)
        .map_err(|error| error.to_string())?;
    let composite = OffscreenTarget::new_sampled(runtime.gpu(), w, h)
        .map_err(|error| error.to_string())?;
    let blit = FullScreenBlit::new(runtime.gpu().device(), OffscreenTarget::FORMAT);
    let hud_quad = PortalQuadPipeline::new(runtime.gpu().device(), OffscreenTarget::FORMAT);

    let dt = 1.0f32 / 60.0;
    for f in 0..frames {
        if cfg.game_mode {
            if f == 2 {
                let _ = session.send(&mut runtime, "Left");
                hud.lane_hint = -1;
            }
            if f == 4 {
                if session.send(&mut runtime, "Shield").is_ok() {
                    hud.shield_active = true;
                    hud.shield_timer = 3.5;
                    hud.toast = Some(("SHIELD ACTIVATED!".to_owned(), 1.1));
                }
            }
        }
        session.step(&mut runtime, dt)?;
        hud.advance_timers(dt, &mut session, &mut runtime);
        runtime
            .frame(None, &Default::default())
            .map_err(|error| error.to_string())?;
        let _ = iced.frame(&mut hud, &[], iced_wgpu::core::mouse::Cursor::Unavailable);
    }

    let surface_id = session.surface();
    let stats = runtime.last_scene_stats(surface_id).unwrap_or_default();
    let mesh_uploads = session.mesh_uploads();
    let backend = session.backend();
    let gpu_ref = runtime.gpu();
    let scene_view = runtime
        .slot(surface_id)
        .ok_or("age-3d-window.smoke: missing 3D surface slot")?
        .target
        .view();
    let hud_view = iced.content();
    composite_scene_and_hud(
        gpu_ref,
        &blit,
        &hud_quad,
        composite.view(),
        scene_view,
        hud_view,
        w as f32,
        h as f32,
        "age-3d-window smoke composite",
    );

    let (png_bytes, _) = capture_png(gpu_ref, &composite).map_err(|error| error.to_string())?;
    let sha256 = sha256_hex(&png_bytes);
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
    }
    fs::write(out_path, &png_bytes).map_err(|e| format!("{}: {e}", out_path.display()))?;
    session.close(&mut runtime)?;

    let report = serde_json::json!({
        "width": w,
        "height": h,
        "frames": frames,
        "draw_calls": stats.draw_calls,
        "instances": stats.instances,
        "mesh_uploads": mesh_uploads,
        "backend": backend,
        "game_mode": cfg.game_mode,
        "hud_active": true,
        "sha256": sha256,
    });
    println!("{report}");
    Ok(())
}

fn run() -> Result<(), String> {
    let cfg = parse_args()?;
    if let (Some(frames), Some(out_path)) = (cfg.smoke_frames, cfg.smoke_out.as_deref()) {
        return run_smoke(&cfg, frames, out_path);
    }

    let gpu = GpuDevice::new().map_err(|error| error.to_string())?;
    let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
    let (session, temp_guard) = mount_session(&cfg, &mut runtime)?;
    let hud = HudState::new(cfg.game_mode, session.backend());

    let event_loop = EventLoop::new().map_err(|error| error.to_string())?;
    let mut host = WindowHost {
        title: cfg.title,
        initial_logical: [cfg.width, cfg.height],
        window: None,
        target: None,
        blit: None,
        hud_quad: None,
        iced: None,
        runtime,
        session,
        hud,
        last_tick: Instant::now(),
        _temp_guard: temp_guard,
    };
    event_loop.run_app(&mut host).map_err(|error| error.to_string())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
