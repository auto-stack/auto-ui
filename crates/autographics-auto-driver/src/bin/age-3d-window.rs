//! Interactive desktop 3D game window and composited HUD player for AGE scenes.
//!
//! Renders Auto 3D projects into a live
//! resizable `winit` desktop window over `SurfaceRuntime` + `WindowTarget` + `IcedSurface`
//! (transparent HUD composited via `PortalQuadPipeline`), and also supports headless
//! `--smoke-frames` verification without claiming OS window focus.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use agp::core::composition::SurfaceId;
use agp::host::iced_surface::{IcedSurface, SurfaceElement, SurfaceUi};
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::{CameraControlInput, CameraMode};
use agp::render3d::lighting_env::LightingEnvFrame;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::capture::{capture_png, sha256_hex};
use agp::renderer::composition::{FullScreenBlit, PortalQuadPipeline};
use agp::renderer::target::OffscreenTarget;
use agp::renderer::{GpuDevice, WindowTarget};
#[cfg(windows)]
use autographics_auto_driver::lighting_env_scene::{Wave2Module, Wave2SceneProfile};
use autographics_auto_driver::lighting_env_scene::{
    LightingEnvSession, PhysicsInput, PointerPhase3d, PreparedLightingEnv,
};
#[cfg(windows)]
use autographics_auto_driver::procedural_scene::PreparedProceduralScene;
use autographics_auto_driver::procedural_scene::ProceduralSceneSession;
use glam::{Mat4, Vec2, Vec3};
use iced::widget::{column, container, row, text, Space};
use iced::{Alignment, Background, Border, Color, Length};
use iced_wgpu::core::Size;
use iced_wgpu::wgpu;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

#[path = "age_3d_window/audio.rs"]
mod audio;
use audio::{SceneAudio, SceneAudioManifest};

const DEFAULT_EYE: Vec3 = Vec3::new(0.0, 4.0, 10.0);
const DEFAULT_WIDTH: u32 = 1280;
const DEFAULT_HEIGHT: u32 = 720;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SceneProfile {
    PostFx,
    LightingEnv,
    Instancing,
    InteractionCamera,
    Physics,
    Effects,
    Wave2,
}

impl SceneProfile {
    fn uses_interaction(self) -> bool {
        matches!(
            self,
            Self::InteractionCamera | Self::Physics | Self::Effects | Self::Wave2
        )
    }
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

#[derive(serde::Deserialize)]
struct GameManifest {
    project: Option<String>,
    profile: Option<String>,
    backend: Option<String>,
    size: Option<String>,
    title: Option<String>,
    game: Option<String>,
    projectile: Option<ProjectileManifest>,
    audio: Option<SceneAudioManifest>,
}

#[derive(serde::Deserialize)]
struct ProjectileManifest {
    body: String,
    speed: f32,
    cooldown_seconds: f32,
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
    projectile: Option<ProjectileManifest>,
    audio: Option<SceneAudioManifest>,
    smoke_frames: Option<u32>,
    smoke_out: Option<PathBuf>,
    smoke_hit: bool,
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

    fn step_with_messages(
        &mut self,
        runtime: &mut SurfaceRuntime,
        messages: &[&str],
        seconds: f32,
    ) -> Result<(), String> {
        match self {
            Self::Lighting(s) => s.step_with_messages(runtime, messages, seconds),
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

    fn interaction_controls(&self) -> &'static str {
        let Self::Lighting(scene) = self else {
            return "Click to pick  |  Esc to quit";
        };
        if scene.has_physics() {
            return "WASD to move or drive  |  Space to jump or brake  |  R to restart";
        }
        if let Some(controls) = scene.effects_controls() {
            return controls;
        }
        match scene.camera_controls().map(|config| (config.mode, config.pointer_lock)) {
            Some((CameraMode::Orbit | CameraMode::Follow, _)) => {
                "Drag to orbit  |  Scroll to zoom  |  Click to pick  |  Esc to quit"
            }
            Some((CameraMode::FirstPerson, true)) => {
                "Click to lock the pointer  |  WASD to move  |  Esc to release"
            }
            Some((CameraMode::FirstPerson, false)) => "Drag to look  |  WASD to move  |  Esc to quit",
            Some((CameraMode::Fly, true)) => {
                "Click to lock  |  WASD to fly  |  R/C to rise or descend  |  Q/E to roll  |  Esc to release"
            }
            Some((CameraMode::Fly, false)) => {
                "Drag to look  |  WASD to fly  |  R/C to rise or descend  |  Q/E to roll  |  Esc to quit"
            }
            None => "Click to pick  |  Esc to quit",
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
    gameover_fx_timer: f32,
    shield_active: bool,
    shield_timer: f32,
    shield_cooldown: f32,
    toast: Option<(String, f32)>,
    fps_smooth: f32,
    ship_x: f32,
    steer_dir: i8,
    backend: &'static str,
    interaction_controls: Option<&'static str>,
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
            grace_timer: 2.5,
            invuln_timer: 0.0,
            hit_recover_timer: 0.0,
            gameover_fx_timer: 0.0,
            shield_active: false,
            shield_timer: 0.0,
            shield_cooldown: 0.0,
            toast: None,
            fps_smooth: 60.0,
            ship_x: 0.0,
            steer_dir: 0,
            backend,
            interaction_controls: None,
        };
        if game_mode {
            s.toast = Some(("ASTEROID TUNNEL RUNNER - HOLD [LEFT]/[RIGHT] TO STEER".to_owned(), 2.4));
        }
        s
    }

    fn reset_run(&mut self) {
        self.status = PlayStatus::Playing;
        self.lives = 3;
        self.score = 0.0;
        self.distance = 0.0;
        self.speed_mult = 1.0;
        self.grace_timer = 2.5;
        self.invuln_timer = 0.0;
        self.hit_recover_timer = 0.0;
        self.gameover_fx_timer = 0.0;
        self.shield_active = false;
        self.shield_timer = 0.0;
        self.shield_cooldown = 0.0;
        self.ship_x = 0.0;
        self.steer_dir = 0;
        self.toast = Some(("RUN RESET - LAUNCH!".to_owned(), 1.5));
    }

    fn sync_ship_x(&mut self, frame: Option<&LightingEnvFrame>) {
        if let Some(ship_pos) = find_craft_position(frame) {
            self.ship_x = ship_pos.x;
        }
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

        // Gentler arcade speed curve and score progression.
        self.speed_mult = 1.0 + (self.distance / 750.0).min(1.1);
        self.distance += 9.5 * sim_dt * self.speed_mult;
        self.score += f64::from(sim_dt) * 100.0 * f64::from(self.speed_mult);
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
                    self.invuln_timer = 1.0;
                    self.shield_active = false;
                    self.shield_timer = 0.0;
                    self.shield_cooldown = 2.2;
                    let _ = session.send(runtime, "ShieldBurst");
                    let _ = session.send(runtime, "Shield");
                    self.toast = Some(("SHIELD DEFLECT +150!".to_owned(), 1.4));
                } else {
                    let _ = session.send(runtime, "Hit");
                    self.lives = self.lives.saturating_sub(1);
                    self.invuln_timer = 1.6;
                    self.hit_recover_timer = 0.65;
                    if self.lives == 0 {
                        self.status = PlayStatus::GameOver;
                        self.hit_recover_timer = 0.0;
                        self.gameover_fx_timer = 0.85;
                        self.toast = Some(("GAME OVER".to_owned(), 4.0));
                    } else {
                        self.toast = Some(("ASTEROID IMPACT! -1 LIFE".to_owned(), 1.4));
                    }
                }
            }
        }
    }
}

fn find_craft_position(frame: Option<&LightingEnvFrame>) -> Option<Vec3> {
    let frame = frame?;
    let craft = frame
        .batches
        .iter()
        .find(|b| b.mesh.1.starts_with("primitive:cone") && b.items.len() == 1)?;
    let pos = craft.items[0].model.col(3);
    Some(Vec3::new(pos.x, pos.y, pos.z))
}

fn check_tunnel_collision(frame: Option<&LightingEnvFrame>) -> bool {
    let Some(frame) = frame else {
        return false;
    };
    let Some(ship) = find_craft_position(Some(frame)) else {
        return false;
    };
    for batch in frame.batches.iter().filter(|b| {
        b.items.len() >= 4
            && !b.maps.is_empty()
            && (b.mesh.1.starts_with("primitive:sphere")
                || b.mesh.1.starts_with("primitive:cylinder")
                || b.mesh.1.starts_with("primitive:box"))
    }) {
        for item in &batch.items {
            let obs = item.model.col(3);
            if (obs.z - ship.z).abs() < 0.58
                && (obs.x - ship.x).abs() < 0.72
                && (obs.y - ship.y).abs() < 1.05
            {
                return true;
            }
        }
    }
    false
}

fn hud_panel_style(border_color: Color) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(Color::from_rgba8(10, 14, 24, 0.76))),
        border: Border {
            color: border_color,
            width: 1.5,
            radius: 8.0.into(),
        },
        text_color: Some(Color::from_rgb8(226, 236, 248)),
        ..Default::default()
    }
}

impl SurfaceUi for HudState {
    type Message = String;

    fn view(&self) -> SurfaceElement<'_, String> {
        let cyan = Color::from_rgb8(118, 206, 238);
        let magenta = Color::from_rgb8(232, 128, 152);
        let amber = Color::from_rgb8(232, 192, 118);
        let slate = Color::from_rgb8(155, 178, 208);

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
            let steer_glyph = match self.steer_dir {
                -1 => "<",
                1 => ">",
                _ => "-",
            };
            let pos_label = format!("POS {:+.2} [{steer_glyph}]", self.ship_x);
            let stats_pill = container(
                row![
                    text(format!("SCORE {:06}", self.score as u64)).size(16).color(cyan),
                    text(format!("BEST {:06}", self.best_score)).size(14).color(slate),
                    text(format!("DIST {:04}m", self.distance as u64)).size(14).color(Color::WHITE),
                    text(format!("SPEED {:.2}x", self.speed_mult)).size(14).color(amber),
                    text(pos_label).size(14).color(cyan),
                ]
                .spacing(16)
                .align_y(Alignment::Center),
            )
            .padding([8, 14])
            .style(move |_| hud_panel_style(Color::from_rgba8(118, 206, 238, 0.45)));

            let shield_color = if self.shield_active {
                cyan
            } else if self.shield_cooldown > 0.0 {
                amber
            } else {
                Color::from_rgb8(126, 218, 178)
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
            .style(move |_| hud_panel_style(Color::from_rgba8(232, 128, 152, 0.45)));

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
            .style(move |_| hud_panel_style(Color::from_rgba8(118, 206, 238, 0.45)))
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

        let controls_text = if let Some(controls) = self.interaction_controls {
            controls
        } else if self.game_mode {
            "[HOLD LEFT / A] Steer Left   |   [HOLD RIGHT / D] Steer Right   |   [SPACE / SHIFT] Shield   |   [P] Pause   |   [R] Restart   |   [ESC] Quit"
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
    supports_smooth_steer: bool,
    left_held: bool,
    right_held: bool,
    active_steer: i8,
    physics_accum: f32,
    last_tick: Instant,
    interaction: Option<WindowInteraction>,
    projectile: Option<ProjectileManifest>,
    last_projectile: Option<Instant>,
    audio: Option<SceneAudio>,
    _temp_guard: TempDirGuard,
}

#[derive(Default)]
struct WindowInteraction {
    cursor: Option<Vec2>,
    cursor_moved: bool,
    dragging: bool,
    input: CameraControlInput,
    held: HashSet<KeyCode>,
    jump_pending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SceneKey {
    Restart,
    Burst,
    Physics,
}

fn scene_key(code: KeyCode, has_physics: bool, has_effects: bool) -> Option<SceneKey> {
    use KeyCode::*;
    match code {
        KeyR if has_physics || has_effects => Some(SceneKey::Restart),
        KeyA | KeyD | KeyW | KeyS | ArrowLeft | ArrowRight | ArrowUp | ArrowDown | Space
            if has_physics =>
        {
            Some(SceneKey::Physics)
        }
        Space if has_effects => Some(SceneKey::Burst),
        _ => None,
    }
}

impl WindowHost {
    fn launch_projectile(&mut self) {
        let (Some(projectile), ActiveSession::Lighting(scene)) =
            (&self.projectile, &mut self.session) else { return; };
        if self.last_projectile.is_some_and(|fired| {
            fired.elapsed().as_secs_f32() < projectile.cooldown_seconds
        }) {
            return;
        }
        match scene.launch_projectile(&mut self.runtime, &projectile.body, projectile.speed) {
            Ok(()) => {
                self.last_projectile = Some(Instant::now());
                if let Some(audio) = &mut self.audio {
                    audio.fire(true);
                }
            }
            Err(error) => eprintln!("{error}"),
        }
    }

    fn release_pointer(&mut self) {
        if let Some(pointer) = &mut self.interaction {
            if let Some(window) = &self.window {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                window.set_cursor_visible(true);
            }
            *pointer = WindowInteraction::default();
        }
    }

    fn pick_pointer(&mut self, phase: PointerPhase3d) {
        let (Some(pointer), Some(window), ActiveSession::Lighting(scene)) =
            (&self.interaction, &self.window, &mut self.session)
        else { return; };
        let Some(position) = pointer.cursor else { return; };
        let scale = window.scale_factor() as f32;
        match scene.pointer_event(&mut self.runtime, phase, position / scale, scale) {
            Ok(_) if matches!(phase, PointerPhase3d::Down) => {
                if let Some(audio) = &mut self.audio {
                    audio.fire(false);
                }
            }
            Ok(_) => {}
            Err(error) => eprintln!("{error}"),
        }
    }

    fn step_interaction(&mut self, dt: f32) -> bool {
        let (Some(pointer), ActiveSession::Lighting(scene)) =
            (&mut self.interaction, &mut self.session)
        else { return false; };
        let axis = |positive, negative| f32::from(u8::from(pointer.held.contains(&positive)))
            - f32::from(u8::from(pointer.held.contains(&negative)));
        pointer.input.movement = Vec3::new(
            axis(KeyCode::KeyD, KeyCode::KeyA), axis(KeyCode::KeyR, KeyCode::KeyC),
            axis(KeyCode::KeyW, KeyCode::KeyS),
        );
        pointer.input.roll = axis(KeyCode::KeyE, KeyCode::KeyQ);
        let input = if scene.camera_controls().is_some() {
            pointer.input
        } else {
            CameraControlInput::default()
        };
        let result = if scene.has_physics() {
            let pressed = |key, arrow| pointer.held.contains(&key) || pointer.held.contains(&arrow);
            let scalar = |pressed| f32::from(u8::from(pressed));
            let physics = PhysicsInput {
                forward: scalar(pressed(KeyCode::KeyW, KeyCode::ArrowUp)) - scalar(pressed(KeyCode::KeyS, KeyCode::ArrowDown)),
                strafe: scalar(pressed(KeyCode::KeyD, KeyCode::ArrowRight)) - scalar(pressed(KeyCode::KeyA, KeyCode::ArrowLeft)),
                jump: std::mem::take(&mut pointer.jump_pending),
                brake: pointer.held.contains(&KeyCode::Space),
            };
            scene.step_physics_input(&mut self.runtime, dt, CameraControlInput {
                movement: Vec3::ZERO,
                ..input
            }, physics)
        } else {
            scene.step_camera(&mut self.runtime, dt, input)
        };
        if let Err(error) = result {
            eprintln!("{error}");
        }
        if let (Some(audio), Some(speed)) = (&mut self.audio, scene.vehicle_speed()) {
            audio.drive(speed);
        }
        pointer.input.look = Vec2::ZERO;
        pointer.input.wheel = 0.0;
        if std::mem::take(&mut pointer.cursor_moved) {
            self.pick_pointer(PointerPhase3d::Move);
        }
        true
    }

    fn sync_steer(&mut self) {
        if !self.supports_smooth_steer || !self.hud.game_mode {
            return;
        }
        let desired = i8::from(self.right_held) - i8::from(self.left_held);
        if desired == self.active_steer {
            return;
        }
        let msg = match desired {
            -1 => "SteerLeft",
            1 => "SteerRight",
            _ => "SteerRelease",
        };
        if self.session.send(&mut self.runtime, msg).is_ok() {
            self.active_steer = desired;
            self.hud.steer_dir = desired;
        }
    }

    fn release_steering(&mut self) {
        self.left_held = false;
        self.right_held = false;
        if self.active_steer != 0 && self.supports_smooth_steer {
            let _ = self.session.send(&mut self.runtime, "SteerRelease");
        }
        self.active_steer = 0;
        self.hud.steer_dir = 0;
    }

    fn handle_key_event(&mut self, code: KeyCode, pressed: bool, repeat: bool, event_loop: &ActiveEventLoop) {
        if self.hud.game_mode && self.supports_smooth_steer {
            let mut steer_key = false;
            match code {
                KeyCode::ArrowLeft | KeyCode::KeyA => {
                    if pressed && !repeat {
                        self.left_held = true;
                        steer_key = true;
                    } else if !pressed {
                        self.left_held = false;
                        steer_key = true;
                    }
                }
                KeyCode::ArrowRight | KeyCode::KeyD => {
                    if pressed && !repeat {
                        self.right_held = true;
                        steer_key = true;
                    } else if !pressed {
                        self.right_held = false;
                        steer_key = true;
                    }
                }
                _ => {}
            }
            if steer_key {
                if self.hud.status == PlayStatus::Playing {
                    self.sync_steer();
                } else if !pressed {
                    self.release_steering();
                }
                return;
            }
        }

        if !pressed || repeat {
            return;
        }
        if code == KeyCode::Escape {
            let _ = self.session.close(&mut self.runtime);
            event_loop.exit();
            return;
        }
        if self.hud.game_mode && code == KeyCode::KeyP && self.hud.status != PlayStatus::GameOver {
            self.hud.status = match self.hud.status {
                PlayStatus::Playing => {
                    self.release_steering();
                    self.hud.toast = Some(("PAUSED".to_owned(), 0.8));
                    PlayStatus::Paused
                }
                PlayStatus::Paused => {
                    self.sync_steer();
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
                self.release_steering();
                self.physics_accum = 0.0;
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
                    self.hud.steer_dir = -1;
                    self.hud.sync_ship_x(self.session.current_frame());
                }
            }
            KeyCode::ArrowRight | KeyCode::KeyD => {
                if self.session.send(&mut self.runtime, "Right").is_ok() {
                    self.hud.steer_dir = 1;
                    self.hud.sync_ship_x(self.session.current_frame());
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
                    self.hud.invuln_timer = 1.6;
                    self.hud.hit_recover_timer = 0.65;
                    if self.hud.lives == 0 {
                        self.hud.status = PlayStatus::GameOver;
                        self.hud.hit_recover_timer = 0.0;
                        self.hud.gameover_fx_timer = 0.85;
                        self.release_steering();
                        self.hud.toast = Some(("GAME OVER".to_owned(), 4.0));
                    } else {
                        self.hud.toast = Some(("MANUAL HIT!".to_owned(), 1.0));
                    }
                }
            }
            _ => {}
        }
    }

    fn step_fixed_physics(&mut self, wall_dt: f32, sim_dt: f32) {
        if self.supports_smooth_steer {
            self.physics_accum += wall_dt;
            let fixed_dt = 1.0f32 / 60.0;
            let steps = ((self.physics_accum / fixed_dt).floor() as usize).min(3);
            self.physics_accum -= steps as f32 * fixed_dt;
            if steps > 0 {
                let msgs = vec!["PhysicsStep"; steps];
                let _ = self
                    .session
                    .step_with_messages(&mut self.runtime, &msgs, sim_dt);
            } else if sim_dt > 0.0 {
                let _ = self.session.step(&mut self.runtime, sim_dt);
            }
        } else if sim_dt > 0.0 {
            let _ = self.session.step(&mut self.runtime, sim_dt);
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
            if !self.step_interaction(sim_dt) {
                self.step_fixed_physics(wall_dt, sim_dt);
            }
            self.hud.sync_ship_x(self.session.current_frame());
            self.hud.advance_timers(sim_dt, &mut self.session, &mut self.runtime);
        } else if self.hud.game_mode
            && self.hud.status == PlayStatus::GameOver
            && self.hud.gameover_fx_timer > 0.0
            && self.supports_smooth_steer
        {
            self.hud.gameover_fx_timer = (self.hud.gameover_fx_timer - wall_dt).max(0.0);
            self.step_fixed_physics(wall_dt, 0.0);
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
                self.release_pointer();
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
                if let Some(pointer) = &mut self.interaction {
                    if pointer.input.pointer_locked {
                        pointer.cursor = Some(Vec2::new(size.width as f32, size.height as f32) * 0.5);
                    }
                }
            }
            WindowEvent::Focused(false) => {
                self.release_steering();
                self.release_pointer();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let Some(pointer) = &mut self.interaction else { return; };
                if pointer.input.pointer_locked { return; }
                let next = Vec2::new(position.x as f32, position.y as f32);
                if pointer.dragging {
                    if let Some(previous) = pointer.cursor {
                        let scale = self.window.as_ref().map_or(1.0, |window| window.scale_factor()) as f32;
                        pointer.input.look += (next - previous) / scale;
                    }
                }
                pointer.cursor = Some(next);
                pointer.cursor_moved = true;
            }
            WindowEvent::CursorLeft { .. } => {
                if let Some(pointer) = &mut self.interaction {
                    if !pointer.input.pointer_locked {
                        pointer.cursor = None;
                        pointer.dragging = false;
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some(pointer) = &mut self.interaction {
                    pointer.input.wheel += match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(p) => {
                            let scale = self.window.as_ref().map_or(1.0, |window| window.scale_factor()) as f32;
                            p.y as f32 / (40.0 * scale)
                        }
                    };
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let (Some(pointer), Some(window), ActiveSession::Lighting(scene)) =
                    (&mut self.interaction, &self.window, &mut self.session)
                else { return; };
                let pressed = state == ElementState::Pressed;
                pointer.dragging = pressed;
                if pressed && !pointer.input.pointer_locked && scene.camera_controls().is_some_and(|config| {
                    config.pointer_lock && matches!(config.mode, CameraMode::FirstPerson | CameraMode::Fly)
                }) {
                    let grabbed = window.set_cursor_grab(CursorGrabMode::Locked)
                        .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
                    if grabbed.is_ok() {
                        pointer.input.pointer_locked = true;
                        window.set_cursor_visible(false);
                        let size = window.inner_size();
                        pointer.cursor = Some(Vec2::new(size.width as f32, size.height as f32) * 0.5);
                    }
                }
                self.pick_pointer(if pressed { PointerPhase3d::Down } else { PointerPhase3d::Up });
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => self.launch_projectile(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if let Some(pointer) = &mut self.interaction {
                        if code == KeyCode::Escape && pointer.input.pointer_locked {
                            self.release_pointer();
                            return;
                        }
                        if let ActiveSession::Lighting(scene) = &mut self.session {
                            let action = scene_key(
                                code,
                                scene.has_physics(),
                                scene.effects_controls().is_some(),
                            );
                            match action {
                                Some(SceneKey::Physics) => {
                                    if event.state == ElementState::Pressed {
                                        pointer.held.insert(code);
                                        if code == KeyCode::Space && !event.repeat {
                                            pointer.jump_pending = true;
                                        }
                                    } else {
                                        pointer.held.remove(&code);
                                    }
                                    return;
                                }
                                Some(action @ (SceneKey::Restart | SceneKey::Burst)) => {
                                    if event.state == ElementState::Pressed && !event.repeat {
                                        let result = if action == SceneKey::Restart {
                                            let result = scene.reset_elapsed(&mut self.runtime);
                                            if result.is_ok() {
                                                self.last_projectile = None;
                                            }
                                            result
                                        } else {
                                            scene.burst_first_emitter(&mut self.runtime)
                                        };
                                        if let Err(error) = result {
                                            eprintln!("{error}");
                                        }
                                    }
                                    return;
                                }
                                None => {}
                            }
                        }
                        let mode = match &self.session {
                            ActiveSession::Lighting(scene) => scene.camera_controls().map(|control| control.mode),
                            ActiveSession::Procedural(_) => None,
                        };
                        let camera_key = match code {
                            KeyCode::KeyA | KeyCode::KeyD | KeyCode::KeyW | KeyCode::KeyS => {
                                matches!(mode, Some(CameraMode::FirstPerson | CameraMode::Fly))
                            }
                            KeyCode::KeyR | KeyCode::KeyC | KeyCode::KeyQ | KeyCode::KeyE => {
                                mode == Some(CameraMode::Fly)
                            }
                            _ => false,
                        };
                        if camera_key {
                            if event.state == ElementState::Pressed {
                                pointer.held.insert(code);
                            } else {
                                pointer.held.remove(&code);
                            }
                            return;
                        }
                    }
                    self.handle_key_event(
                        code,
                        event.state == ElementState::Pressed,
                        event.repeat,
                        event_loop,
                    );
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_frame();
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _device_id: DeviceId, event: DeviceEvent) {
        let Some(pointer) = &mut self.interaction else { return; };
        if let DeviceEvent::MouseMotion { delta } = event {
            if pointer.input.pointer_locked {
                pointer.input.look += Vec2::new(delta.0 as f32, delta.1 as f32);
                pointer.cursor_moved = true;
            }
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

#[cfg(test)]
mod scene_key_tests {
    use super::{scene_key, KeyCode, SceneKey};

    #[test]
    fn combined_scene_reserves_space_for_jump_and_brake() {
        assert_eq!(
            scene_key(KeyCode::Space, true, true),
            Some(SceneKey::Physics)
        );
        assert_eq!(
            scene_key(KeyCode::Space, true, false),
            Some(SceneKey::Physics)
        );
        assert_eq!(
            scene_key(KeyCode::Space, false, true),
            Some(SceneKey::Burst)
        );
        assert_eq!(scene_key(KeyCode::Space, false, false), None);
        assert_eq!(scene_key(KeyCode::KeyR, true, true), Some(SceneKey::Restart));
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
    if profile != SceneProfile::PostFx && !profile.uses_interaction() {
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

fn parse_profile(raw: &str) -> Result<SceneProfile, String> {
    match raw {
        "postfx" => Ok(SceneProfile::PostFx),
        "lighting-env" => Ok(SceneProfile::LightingEnv),
        "instancing" => Ok(SceneProfile::Instancing),
        "interaction-camera" => Ok(SceneProfile::InteractionCamera),
        "physics" => Ok(SceneProfile::Physics),
        "particles-skinning" => Ok(SceneProfile::Effects),
        "wave2" => Ok(SceneProfile::Wave2),
        other => Err(format!("unknown profile `{other}` (expected postfx|lighting-env|instancing|interaction-camera|physics|particles-skinning|wave2)")),
    }
}

fn parse_backend(raw: &str) -> Result<BackendKind, String> {
    match raw {
        "av" => Ok(BackendKind::Av),
        "ac" => Ok(BackendKind::Ac),
        "a2r" => Ok(BackendKind::A2r),
        other => Err(format!("unknown --backend `{other}` (expected av|ac|a2r)")),
    }
}

fn parse_game_choice(raw: &str) -> Result<GameModeChoice, String> {
    match raw {
        "auto" => Ok(GameModeChoice::Auto),
        "neon-tunnel-runner" => Ok(GameModeChoice::NeonTunnelRunner),
        "none" => Ok(GameModeChoice::None),
        other => Err(format!("unknown --game `{other}`")),
    }
}

fn discover_in_dir(dir: &Path) -> Result<Option<(PathBuf, Option<GameManifest>)>, String> {
    let manifest_path = dir.join("game.json");
    if manifest_path.is_file() {
        let raw = fs::read_to_string(&manifest_path)
            .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
        let manifest: GameManifest = serde_json::from_str(&raw)
            .map_err(|e| format!("{}: invalid game.json: {e}", manifest_path.display()))?;
        let rel = manifest.project.as_deref().unwrap_or("src");
        let project = dir.join(rel);
        return Ok(Some((project, Some(manifest))));
    }
    if dir.join("src").join("main.at").is_file() {
        return Ok(Some((dir.join("src"), None)));
    }
    if dir.join("main.at").is_file() {
        return Ok(Some((dir.to_path_buf(), None)));
    }
    Ok(None)
}

fn discover_default_launch() -> Result<Option<(PathBuf, Option<GameManifest>)>, String> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if let Some(found) = discover_in_dir(dir)? {
                return Ok(Some(found));
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        if let Some(found) = discover_in_dir(&cwd)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

fn parse_args() -> Result<LaunchConfig, String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let usage = "usage: age-3d-window [project-directory] [--postfx|--lighting-env|--instancing|--interaction-camera|--physics|--particles-skinning|--wave2] [--backend av|ac|a2r] [--ac-load DIR|--a2r-load DIR] [--size WxH] [--title TITLE] [--game auto|neon-tunnel-runner|none] [--smoke-frames N --smoke-out PATH] [--smoke-hit]";

    let has_explicit_project = args
        .first()
        .and_then(|s| s.to_str())
        .is_some_and(|s| !s.starts_with("--"));

    let (project, manifest, rest): (PathBuf, Option<GameManifest>, &[std::ffi::OsString]) =
        if has_explicit_project {
            (PathBuf::from(&args[0]), None, &args[1..])
        } else {
            let Some((proj, mf)) = discover_default_launch()? else {
                return Err(usage.into());
            };
            (proj, mf, &args[..])
        };

    let mut profile = SceneProfile::PostFx;
    let mut backend = None;
    let mut ac_load: Option<PathBuf> = None;
    let mut a2r_load: Option<PathBuf> = None;
    let mut width = DEFAULT_WIDTH;
    let mut height = DEFAULT_HEIGHT;
    let mut title: Option<String> = None;
    let mut game_choice = GameModeChoice::Auto;
    let mut projectile = None;
    let mut audio = None;
    let mut smoke_frames: Option<u32> = None;
    let mut smoke_out: Option<PathBuf> = None;
    let mut smoke_hit = false;

    if let Some(mf) = manifest {
        if let Some(p) = &mf.profile {
            profile = parse_profile(p)?;
        }
        if let Some(b) = &mf.backend {
            backend = Some(parse_backend(b)?);
        }
        if let Some(sz) = &mf.size {
            (width, height) = parse_size(sz)?;
        }
        if let Some(t) = mf.title {
            title = Some(t);
        }
        if let Some(g) = &mf.game {
            game_choice = parse_game_choice(g)?;
        }
        projectile = mf.projectile;
        audio = mf.audio;
    }

    let mut i = 0usize;
    while i < rest.len() {
        let Some(flag) = rest[i].to_str() else {
            return Err("CLI argument must be UTF-8".into());
        };
        match flag {
            "--postfx" => profile = SceneProfile::PostFx,
            "--lighting-env" => profile = SceneProfile::LightingEnv,
            "--instancing" => profile = SceneProfile::Instancing,
            "--interaction-camera" => profile = SceneProfile::InteractionCamera,
            "--physics" => profile = SceneProfile::Physics,
            "--particles-skinning" => profile = SceneProfile::Effects,
            "--wave2" => profile = SceneProfile::Wave2,
            "--backend" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                backend = Some(parse_backend(val)?);
            }
            "--ac-load" => {
                i += 1;
                ac_load = Some(PathBuf::from(rest.get(i).ok_or(usage)?));
                backend = Some(BackendKind::Ac);
            }
            "--a2r-load" => {
                i += 1;
                a2r_load = Some(PathBuf::from(rest.get(i).ok_or(usage)?));
                backend = Some(BackendKind::A2r);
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
                game_choice = parse_game_choice(val)?;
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
            "--smoke-hit" => {
                smoke_hit = true;
            }
            _ => return Err(format!("unknown option `{flag}`\n{usage}")),
        }
        i += 1;
    }

    if smoke_frames.is_some() != smoke_out.is_some() {
        return Err("--smoke-frames and --smoke-out must be supplied together".into());
    }
    if let Some(config) = &projectile {
        if profile != SceneProfile::Wave2 || config.body.is_empty()
            || !config.speed.is_finite() || config.speed <= 0.0
            || !config.cooldown_seconds.is_finite() || config.cooldown_seconds <= 0.0
        {
            return Err("game.json: projectile requires a Wave 2 body, positive speed and positive cooldown".into());
        }
    }

    let backend = backend.unwrap_or(if cfg!(windows) && !profile.uses_interaction() {
        BackendKind::Ac
    } else {
        BackendKind::Av
    });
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
        projectile,
        audio,
        smoke_frames,
        smoke_out,
        smoke_hit,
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
        SceneProfile::Physics
        | SceneProfile::Effects
        | SceneProfile::InteractionCamera
        | SceneProfile::Wave2 => {
            let tex_root = tex_root.unwrap_or_else(|| cfg.project.clone());
            #[cfg(windows)]
            if cfg.backend != BackendKind::Av {
                let (name, prebuilt_dir) = match cfg.backend {
                    BackendKind::Ac => ("ac", &cfg.ac_load),
                    BackendKind::A2r => ("a2r", &cfg.a2r_load),
                    BackendKind::Av => unreachable!("selected a native backend"),
                };
                let src = match prebuilt_dir {
                    Some(dir) => PrebuiltSource::LoadDir(dir.clone()),
                    None => {
                        let dir = temp_module_dir(name);
                        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                        PrebuiltSource::TempPrepare(dir)
                    }
                };
                guard.0 = Some(src);
                let src = guard.0.as_ref().expect("assigned native module source");
                let directory = src.path();
                let prebuilt = src.is_load();
                let profile = match cfg.profile {
                    SceneProfile::Physics => Wave2SceneProfile::Physics,
                    SceneProfile::Effects => Wave2SceneProfile::Effects,
                    SceneProfile::InteractionCamera => Wave2SceneProfile::InteractionCamera,
                    SceneProfile::Wave2 => Wave2SceneProfile::Unified,
                    _ => unreachable!("selected a Wave 2 profile"),
                };
                let module = match cfg.backend {
                    BackendKind::Ac => Wave2Module::Ac {
                        directory,
                        prebuilt,
                        profile,
                    },
                    BackendKind::A2r => Wave2Module::A2r {
                        directory,
                        prebuilt,
                        profile,
                    },
                    BackendKind::Av => unreachable!("selected a native backend"),
                };
                let prepared = PreparedLightingEnv::prepare_wave2_module(
                    &modules,
                    "main",
                    tex_root,
                    module,
                    pixels,
                    DEFAULT_EYE,
                    vp,
                )?;
                let scene = prepared.mount(runtime, pixels, DEFAULT_EYE, vp)?;
                return Ok((ActiveSession::Lighting(scene), guard));
            }
            let scene = match cfg.profile {
                SceneProfile::Physics => LightingEnvSession::mount_physics(
                    runtime,
                    &modules,
                    "main",
                    tex_root,
                    pixels,
                    DEFAULT_EYE,
                    vp,
                )?,
                SceneProfile::Effects => LightingEnvSession::mount_effects(
                    runtime,
                    &modules,
                    "main",
                    tex_root,
                    pixels,
                    DEFAULT_EYE,
                    vp,
                )?,
                SceneProfile::InteractionCamera => LightingEnvSession::mount_interaction_camera(
                    runtime,
                    &modules,
                    "main",
                    tex_root,
                    pixels,
                    DEFAULT_EYE,
                    vp,
                )?,
                SceneProfile::Wave2 => PreparedLightingEnv::prepare_wave2(
                    &modules,
                    "main",
                    tex_root,
                    pixels,
                    DEFAULT_EYE,
                    vp,
                )?
                .mount(runtime, pixels, DEFAULT_EYE, vp)?,
                _ => unreachable!("selected an interaction profile"),
            };
            ActiveSession::Lighting(scene)
        }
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
    if cfg.profile.uses_interaction() {
        hud.interaction_controls = Some(session.interaction_controls());
    }
    let mut iced = IcedSurface::new(runtime.gpu(), Size::new(w as f32, h as f32), 1.0)
        .map_err(|error| error.to_string())?;
    let composite = OffscreenTarget::new_sampled(runtime.gpu(), w, h)
        .map_err(|error| error.to_string())?;
    let blit = FullScreenBlit::new(runtime.gpu().device(), OffscreenTarget::FORMAT);
    let hud_quad = PortalQuadPipeline::new(runtime.gpu().device(), OffscreenTarget::FORMAT);

    let supports_smooth_steer =
        cfg.game_mode && session.send(&mut runtime, "SteerRelease").is_ok();
    let dt = 1.0f32 / 60.0;
    for f in 0..frames {
        if cfg.game_mode {
            if f == 2 {
                if supports_smooth_steer {
                    let _ = session.send(&mut runtime, "SteerLeft");
                    hud.steer_dir = -1;
                } else {
                    let _ = session.send(&mut runtime, "Left");
                    hud.steer_dir = -1;
                }
            }
            if f == 4 && !cfg.smoke_hit {
                if session.send(&mut runtime, "Shield").is_ok() {
                    hud.shield_active = true;
                    hud.shield_timer = 3.5;
                    hud.toast = Some(("SHIELD ACTIVATED!".to_owned(), 1.1));
                }
            }
            if cfg.smoke_hit && f == (frames / 2).max(1) {
                let _ = session.send(&mut runtime, "Hit");
                hud.lives = hud.lives.saturating_sub(1);
                hud.invuln_timer = 1.6;
                hud.hit_recover_timer = 0.65;
                hud.toast = Some(("ASTEROID IMPACT! -1 LIFE".to_owned(), 1.4));
            }
        }
        if supports_smooth_steer {
            session.step_with_messages(&mut runtime, &["PhysicsStep"], dt)?;
        } else {
            session.step(&mut runtime, dt)?;
        }
        hud.sync_ship_x(session.current_frame());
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

    let mut report = serde_json::json!({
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
    if matches!(cfg.profile, SceneProfile::Effects | SceneProfile::Wave2) {
        report["active_particles"] = stats.active_particles.into();
    }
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
    let (mut session, temp_guard) = mount_session(&cfg, &mut runtime)?;
    let supports_smooth_steer =
        cfg.game_mode && session.send(&mut runtime, "SteerRelease").is_ok();
    let mut hud = HudState::new(cfg.game_mode, session.backend());
    if cfg.profile.uses_interaction() {
        hud.interaction_controls = Some(session.interaction_controls());
    }

    let scene_audio = if let Some(audio) = &cfg.audio {
        SceneAudio::load(&cfg.project, audio)?
    } else {
        None
    };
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
        supports_smooth_steer,
        left_held: false,
        right_held: false,
        active_steer: 0,
        physics_accum: 0.0,
        last_tick: Instant::now(),
        interaction: cfg.profile.uses_interaction().then(WindowInteraction::default),
        projectile: cfg.projectile,
        last_projectile: None,
        audio: scene_audio,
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
