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
use agp::render3d::lighting_env::{DirectionalShadowDef, LightingEnvFrame};
use agp::render3d::{Camera3d, Projection};
use agp::renderer::capture::{capture_png, sha256_hex};
use agp::renderer::composition::{FullScreenBlit, PortalQuadPipeline};
use agp::renderer::target::OffscreenTarget;
use agp::renderer::{GpuDevice, WindowTarget};
use autographics_auto_driver::lighting_env_scene::{
    LightingEnvSession, PhysicsInput, PointerPhase3d, PreparedLightingEnv, PreparedWave3,
    VehicleTelemetry, Wave3Module, Wave3SceneProfile,
};
#[cfg(windows)]
use autographics_auto_driver::lighting_env_scene::{Wave2Module, Wave2SceneProfile};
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

#[path = "age_3d_window/actor_view.rs"]
mod actor_view;
#[path = "age_3d_window/action.rs"]
mod action;
#[path = "age_3d_window/audio.rs"]
mod audio;
#[path = "age_3d_window/fps.rs"]
mod fps;
#[path = "age_3d_window/frontend.rs"]
mod frontend;
#[path = "age_3d_window/museum.rs"]
mod museum;
#[path = "age_3d_window/overlay.rs"]
mod overlay;
#[path = "age_3d_window/race.rs"]
mod race;
#[path = "age_3d_window/rally.rs"]
mod rally;
#[path = "age_3d_window/records.rs"]
mod records;
#[path = "age_3d_window/voxel.rs"]
mod voxel;
use action::{ActionHudState, ActionManifest};
use audio::{SceneAudio, SceneAudioManifest};
use fps::{FpsHudState, FpsManifest};
use frontend::{GarageHudState, GarageManifest, RaceFlow, StageSummary};
use museum::{MuseumHudState, MuseumManifest};
use race::{CarEntry, DriverEntry};
use rally::{rally_autopilot_keys, RallyCameraMode, RallyHudState, RallyManifest, SteeringSensitivity};
use records::RecordsStore;
use voxel::{VoxelHudState, VoxelManifest};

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
    Wave3,
}

impl SceneProfile {
    fn uses_interaction(self) -> bool {
        matches!(
            self,
            Self::InteractionCamera | Self::Physics | Self::Effects | Self::Wave2 | Self::Wave3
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HudChoice {
    Auto,
    None,
    Tunnel,
    Rally,
    Fps,
    Action,
    Voxel,
    Museum,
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
    CachedPrepare(PathBuf),
}

impl PrebuiltSource {
    fn path(&self) -> &Path {
        match self {
            Self::LoadDir(p) | Self::TempPrepare(p) | Self::CachedPrepare(p) => p.as_path(),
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

#[cfg(windows)]
fn resolve_native_module_source(
    backend: BackendKind,
    profile: SceneProfile,
    prebuilt_dir: &Option<PathBuf>,
    modules: &[(String, String)],
    asset_root: Option<&Path>,
) -> Result<PrebuiltSource, String> {
    if let Some(dir) = prebuilt_dir {
        return Ok(PrebuiltSource::LoadDir(dir.clone()));
    }
    if backend == BackendKind::Ac {
        let mut sorted: Vec<(&str, &str)> = modules
            .iter()
            .map(|(name, src)| (name.as_str(), src.as_str()))
            .collect();
        sorted.sort_by_key(|(name, _)| *name);
        let mut fingerprint = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Ok(meta) = fs::metadata(exe) {
                fingerprint.extend_from_slice(&meta.len().to_le_bytes());
                if let Ok(modified) = meta.modified() {
                    if let Ok(dur) = modified.duration_since(UNIX_EPOCH) {
                        fingerprint.extend_from_slice(&dur.as_nanos().to_le_bytes());
                    }
                }
            }
        }
        let profile_tag = match profile {
            SceneProfile::Wave3 => "w3",
            SceneProfile::Wave2 => "w2",
            SceneProfile::Physics => "ph",
            SceneProfile::Effects => "fx",
            SceneProfile::InteractionCamera => "ic",
            SceneProfile::PostFx => "pf",
            SceneProfile::LightingEnv => "le",
            SceneProfile::Instancing => "in",
        };
        fingerprint.extend_from_slice(profile_tag.as_bytes());
        for (name, src) in sorted {
            fingerprint.push(0);
            fingerprint.extend_from_slice(name.as_bytes());
            fingerprint.push(0);
            fingerprint.extend_from_slice(src.as_bytes());
        }
        if let Some(root) = asset_root {
            let mut asset_entries: Vec<(String, u64, u128)> = Vec::new();
            for cand in [
                root.join("assets"),
                root.parent()
                    .map_or_else(|| root.join("assets"), |p| p.join("assets")),
            ] {
                collect_fingerprint_assets(&cand, &mut asset_entries);
            }
            asset_entries.sort();
            asset_entries.dedup();
            for (path, len, nanos) in asset_entries {
                fingerprint.push(1);
                fingerprint.extend_from_slice(path.as_bytes());
                fingerprint.extend_from_slice(&len.to_le_bytes());
                fingerprint.extend_from_slice(&nanos.to_le_bytes());
            }
        }
        let hash = sha256_hex(&fingerprint);
        let cache_dir = std::env::temp_dir()
            .join("age_3d_window_ac_cache")
            .join(format!("{profile_tag}_{}", &hash[..16]));
        let has_mod = cache_dir.join("main.acmod.json").is_file();
        let has_tex = !matches!(profile, SceneProfile::Wave2 | SceneProfile::Wave3)
            || cache_dir.join("main.wave2-textures.json").is_file();
        if has_mod && has_tex {
            return Ok(PrebuiltSource::LoadDir(cache_dir));
        }
        fs::create_dir_all(&cache_dir).map_err(|e| format!("{}: {e}", cache_dir.display()))?;
        return Ok(PrebuiltSource::CachedPrepare(cache_dir));
    }
    let dir = temp_module_dir("a2r");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(PrebuiltSource::TempPrepare(dir))
}

#[derive(Clone, serde::Deserialize)]
struct RallyStageEntry {
    id: String,
    name: String,
    #[serde(default)]
    biome: String,
    #[serde(default)]
    difficulty: String,
    project: String,
    #[serde(default)]
    rally: Option<RallyManifest>,
    #[serde(default)]
    fps: Option<FpsManifest>,
    #[serde(default)]
    action: Option<ActionManifest>,
    #[serde(default)]
    voxel: Option<VoxelManifest>,
    #[serde(default)]
    museum: Option<MuseumManifest>,
}

#[derive(serde::Deserialize)]
struct GameManifest {
    project: Option<String>,
    profile: Option<String>,
    backend: Option<String>,
    size: Option<String>,
    title: Option<String>,
    game: Option<String>,
    hud: Option<String>,
    rally: Option<RallyManifest>,
    #[serde(default)]
    fps: Option<FpsManifest>,
    #[serde(default)]
    action: Option<ActionManifest>,
    #[serde(default)]
    voxel: Option<VoxelManifest>,
    #[serde(default)]
    museum: Option<MuseumManifest>,
    #[serde(default)]
    stages: Option<Vec<RallyStageEntry>>,
    #[serde(default)]
    drivers: Vec<DriverEntry>,
    #[serde(default)]
    cars: Vec<CarEntry>,
    #[serde(default)]
    default_car: Option<String>,
    #[serde(default)]
    garage: Option<GarageManifest>,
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
    manifest_root: Option<PathBuf>,
    profile: SceneProfile,
    backend: BackendKind,
    ac_load: Option<PathBuf>,
    a2r_load: Option<PathBuf>,
    width: u32,
    height: u32,
    title: String,
    game_mode: bool,
    hud_choice: HudChoice,
    rally: Option<RallyManifest>,
    fps: Option<FpsManifest>,
    action: Option<ActionManifest>,
    voxel: Option<VoxelManifest>,
    museum: Option<MuseumManifest>,
    stages: Vec<RallyStageEntry>,
    drivers: Vec<DriverEntry>,
    cars: Vec<CarEntry>,
    selected_car: Option<String>,
    garage: Option<GarageManifest>,
    start_in_garage: bool,
    active_stage: usize,
    steer_sens: SteeringSensitivity,
    camera_mode: RallyCameraMode,
    seed: u64,
    grid_slot: Option<usize>,
    difficulty: agp::gameplay3d::racing::Difficulty,
    projectile: Option<ProjectileManifest>,
    audio: Option<SceneAudioManifest>,
    smoke_frames: Option<u32>,
    smoke_out: Option<PathBuf>,
    smoke_hit: bool,
    smoke_rally_drive: bool,
    smoke_rally_autopilot: bool,
    smoke_fps_autopilot: bool,
    smoke_action_autopilot: bool,
    smoke_voxel_autopilot: bool,
    smoke_museum_autopilot: bool,
    smoke_garage: bool,
    smoke_garage_cycle: bool,
    smoke_flow: bool,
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
    fn entity_count(&self) -> usize {
        match self {
            Self::Lighting(scene) => scene.entity_count(),
            Self::Procedural(_) => 0,
        }
    }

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

#[derive(Clone)]
enum GameHudKind {
    Standard,
    LegacyTunnel,
    Garage(Box<GarageHudState>),
    Rally(Box<RallyHudState>),
    Fps(Box<FpsHudState>),
    Action(Box<ActionHudState>),
    Voxel(Box<VoxelHudState>),
    Museum(Box<MuseumHudState>),
}

impl GameHudKind {
    fn tag(&self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::LegacyTunnel => "tunnel",
            Self::Garage(_) => "garage",
            Self::Rally(_) => "rally",
            Self::Fps(_) => "fps",
            Self::Action(_) => "action",
            Self::Voxel(_) => "voxel",
            Self::Museum(_) => "museum",
        }
    }
}

struct HudState {
    kind: GameHudKind,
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
    actor_labels: Option<(&'static str, &'static str)>,
    interaction_controls: Option<&'static str>,
    entity_count: usize,
}

impl HudState {
    fn new(
        kind: GameHudKind,
        backend: &'static str,
    ) -> Self {
        let game_mode = matches!(kind, GameHudKind::LegacyTunnel);
        let mut s = Self {
            kind,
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
            actor_labels: None,
            interaction_controls: None,
            entity_count: 0,
        };
        if game_mode {
            s.toast = Some(("ASTEROID TUNNEL RUNNER - HOLD [LEFT]/[RIGHT] TO STEER".to_owned(), 2.4));
        } else if matches!(s.kind, GameHudKind::Garage(_)) {
            s.toast = Some(("GARAGE SHOWROOM - [A/D] BROWSE CARS | [ENTER] TRACK SELECT".to_owned(), 2.6));
        } else if matches!(s.kind, GameHudKind::Rally(_)) {
            s.toast = Some(("GET READY - HOLD [W] AT GO FOR LAUNCH BOOST!".to_owned(), 2.5));
        } else if matches!(s.kind, GameHudKind::Fps(_)) {
            s.toast = Some(("CLICK WINDOW TO LOCK AIM — ELIMINATE ALL HOSTILE WAVES!".to_owned(), 2.8));
        } else if matches!(s.kind, GameHudKind::Action(_)) {
            s.toast = Some(("WASD MOVE · SPACE JUMP/GLIDE · LMB SLASH · RMB/E QI WAVE · Q DASH".to_owned(), 2.8));
        } else if matches!(s.kind, GameHudKind::Voxel(_)) {
            s.toast = Some(("WASD PAN · Q/E ELEV · LMB MINE · RMB/F PLACE · [1-5] BLOCK · [T] NIGHT".to_owned(), 2.8));
        } else if matches!(s.kind, GameHudKind::Museum(_)) {
            s.toast = Some(("WASD WALK · [1-3] EXHIBIT · SPACE/LMB STAMP · [Z/X][C/V][M][G] 3DGS".to_owned(), 2.8));
        }
        s
    }

    fn is_garage(&self) -> bool {
        matches!(self.kind, GameHudKind::Garage(_))
    }

    fn is_rally(&self) -> bool {
        matches!(self.kind, GameHudKind::Rally(_))
    }

    fn is_fps(&self) -> bool {
        matches!(self.kind, GameHudKind::Fps(_))
    }

    fn is_action(&self) -> bool {
        matches!(self.kind, GameHudKind::Action(_))
    }

    fn is_voxel(&self) -> bool {
        matches!(self.kind, GameHudKind::Voxel(_))
    }

    fn is_museum(&self) -> bool {
        matches!(self.kind, GameHudKind::Museum(_))
    }

    fn garage(&self) -> Option<&GarageHudState> {
        match &self.kind {
            GameHudKind::Garage(g) => Some(g),
            _ => None,
        }
    }

    fn garage_mut(&mut self) -> Option<&mut GarageHudState> {
        match &mut self.kind {
            GameHudKind::Garage(g) => Some(g),
            _ => None,
        }
    }

    fn rally(&self) -> Option<&RallyHudState> {
        match &self.kind {
            GameHudKind::Rally(r) => Some(r),
            _ => None,
        }
    }

    fn rally_mut(&mut self) -> Option<&mut RallyHudState> {
        match &mut self.kind {
            GameHudKind::Rally(r) => Some(r),
            _ => None,
        }
    }

    fn fps(&self) -> Option<&FpsHudState> {
        match &self.kind {
            GameHudKind::Fps(f) => Some(f),
            _ => None,
        }
    }

    fn fps_mut(&mut self) -> Option<&mut FpsHudState> {
        match &mut self.kind {
            GameHudKind::Fps(f) => Some(f),
            _ => None,
        }
    }

    fn action(&self) -> Option<&ActionHudState> {
        match &self.kind {
            GameHudKind::Action(a) => Some(a),
            _ => None,
        }
    }

    fn action_mut(&mut self) -> Option<&mut ActionHudState> {
        match &mut self.kind {
            GameHudKind::Action(a) => Some(a),
            _ => None,
        }
    }

    fn voxel(&self) -> Option<&VoxelHudState> {
        match &self.kind {
            GameHudKind::Voxel(v) => Some(v),
            _ => None,
        }
    }

    fn voxel_mut(&mut self) -> Option<&mut VoxelHudState> {
        match &mut self.kind {
            GameHudKind::Voxel(v) => Some(v),
            _ => None,
        }
    }

    fn museum(&self) -> Option<&MuseumHudState> {
        match &self.kind {
            GameHudKind::Museum(m) => Some(m),
            _ => None,
        }
    }

    fn museum_mut(&mut self) -> Option<&mut MuseumHudState> {
        match &mut self.kind {
            GameHudKind::Museum(m) => Some(m),
            _ => None,
        }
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
        if let GameHudKind::Rally(rally) = &mut self.kind {
            rally.reset();
            self.toast = Some(("RACE RESTARTED - 3..2..1..".to_owned(), 1.8));
        } else if let GameHudKind::Fps(fps) = &mut self.kind {
            fps.reset();
            self.toast = Some(("ARENA RESET — ENGAGE HOSTILES!".to_owned(), 1.8));
        } else if let GameHudKind::Action(act) = &mut self.kind {
            act.reset();
            self.toast = Some(("REALM RESET — ENGAGE SPIRITS!".to_owned(), 1.8));
        } else if let GameHudKind::Voxel(vox) = &mut self.kind {
            vox.reset();
            self.toast = Some(("ISLAND RESET — BUILD YOUR SANCTUARY!".to_owned(), 1.8));
        } else if let GameHudKind::Museum(mus) = &mut self.kind {
            mus.reset();
            self.toast = Some(("CURATOR TOUR RESET — INSPECT ALL EXHIBITS!".to_owned(), 1.8));
        } else {
            self.toast = Some(("RUN RESET - LAUNCH!".to_owned(), 1.5));
        }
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
        if let Some(labels) = self.actor_labels {
            return actor_view::overlay(labels);
        }
        if let GameHudKind::Garage(garage) = &self.kind {
            return garage.view_garage(self.fps_smooth, self.toast.as_ref());
        }
        if let GameHudKind::Rally(rally) = &self.kind {
            return self.view_rally(rally);
        }
        if let GameHudKind::Fps(fps) = &self.kind {
            return fps.view_fps(
                self.fps_smooth,
                self.toast.as_ref(),
                DEFAULT_WIDTH as f32,
                DEFAULT_HEIGHT as f32,
            );
        }
        if let GameHudKind::Action(act) = &self.kind {
            return act.view_action(
                self.fps_smooth,
                self.toast.as_ref(),
                DEFAULT_WIDTH as f32,
                DEFAULT_HEIGHT as f32,
            );
        }
        if let GameHudKind::Voxel(vox) = &self.kind {
            return vox.view_voxel(
                self.fps_smooth,
                self.toast.as_ref(),
                DEFAULT_WIDTH as f32,
                DEFAULT_HEIGHT as f32,
            );
        }
        if let GameHudKind::Museum(mus) = &self.kind {
            return mus.view_museum(
                self.fps_smooth,
                self.toast.as_ref(),
                DEFAULT_WIDTH as f32,
                DEFAULT_HEIGHT as f32,
            );
        }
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
                    text(if self.entity_count > 0 {
                        format!("{} entities ({})", self.entity_count, self.backend)
                    } else {
                        format!("{:.0} FPS ({})", self.fps_smooth, self.backend)
                    })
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
        } else if self.entity_count > 0 {
            "[R] Restart   |   [ESC] Quit"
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
    viewer: Option<actor_view::Viewer>,
    base_title: String,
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
    launch_cfg: LaunchConfig,
    supports_smooth_steer: bool,
    left_held: bool,
    right_held: bool,
    active_steer: i8,
    physics_accum: f32,
    last_tick: Instant,
    window_focused: bool,
    raw_mouse_mode: RawMouseMode,
    raw_relative_streak: u8,
    interaction: Option<WindowInteraction>,
    projectile: Option<ProjectileManifest>,
    last_projectile: Option<Instant>,
    audio: Option<SceneAudio>,
    records: RecordsStore,
    _temp_guard: TempDirGuard,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum RawMouseMode {
    #[default]
    Unknown,
    RelativeConfirmed,
    AbsoluteRejected,
}

const RAW_MOUSE_BASE_SCALE: f32 = 0.32;
const CURSOR_FALLBACK_BASE_SCALE: f32 = 0.85;
const RAW_MOUSE_CONFIRM_MAX: f64 = 120.0;
const RAW_MOUSE_SPIKE_DISCARD: f64 = 400.0;
const RAW_MOUSE_ABSOLUTE_DEMOTE: f64 = 600.0;
const RAW_MOUSE_EVENT_CLAMP: f32 = 180.0;
const LOCK_WARMUP_MS: u64 = 40;
const FALLBACK_WARP_MATCH_SQ: f32 = 144.0;
const FALLBACK_WARP_NEAR_RADIUS: f32 = 32.0;
const FALLBACK_WARP_JUMP_MIN: f32 = 100.0;
const FALLBACK_WARP_EXPIRE_MS: u64 = 120;
const RAW_MOTION_SUPPRESS_CURSOR_MS: u64 = 60;
const WARP_COOLDOWN_MS: u64 = 80;
const FALLBACK_JUMP_DISCARD: f32 = 300.0;

fn desired_cursor_grab(mode: RawMouseMode, locked: bool) -> CursorGrabMode {
    if locked && mode == RawMouseMode::RelativeConfirmed {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    }
}

fn mouse_debug_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("AGE_DEBUG_MOUSE").is_some())
}

#[derive(Default)]
struct WindowInteraction {
    cursor: Option<Vec2>,
    ignore_warp_pos: Option<Vec2>,
    lock_grace_until: Option<Instant>,
    last_warp_at: Option<Instant>,
    last_raw_motion_at: Option<Instant>,
    cursor_moved: bool,
    dragging: bool,
    lmb_held: bool,
    rmb_held: bool,
    input: CameraControlInput,
    held: HashSet<KeyCode>,
    jump_pending: bool,
}

fn sanitize_raw_mouse_delta(
    delta: (f64, f64),
    sens_mult: f32,
    invert_y: bool,
    base_scale: f32,
) -> Vec2 {
    if !delta.0.is_finite()
        || !delta.1.is_finite()
        || delta.0.abs() > RAW_MOUSE_SPIKE_DISCARD
        || delta.1.abs() > RAW_MOUSE_SPIKE_DISCARD
    {
        return Vec2::ZERO;
    }
    let dx = (delta.0 as f32).clamp(-RAW_MOUSE_EVENT_CLAMP, RAW_MOUSE_EVENT_CLAMP);
    let mut dy = (delta.1 as f32).clamp(-RAW_MOUSE_EVENT_CLAMP, RAW_MOUSE_EVENT_CLAMP);
    if invert_y {
        dy = -dy;
    }
    Vec2::new(dx, dy) * (base_scale * sens_mult)
}

fn process_raw_mouse_motion(
    mode: &mut RawMouseMode,
    relative_streak: &mut u8,
    delta: (f64, f64),
    sens_mult: f32,
    invert_y: bool,
    base_scale: f32,
) -> Vec2 {
    if !delta.0.is_finite() || !delta.1.is_finite() || (delta.0 == 0.0 && delta.1 == 0.0) {
        return Vec2::ZERO;
    }
    match *mode {
        RawMouseMode::AbsoluteRejected => Vec2::ZERO,
        RawMouseMode::Unknown => {
            if delta.0.abs() > RAW_MOUSE_SPIKE_DISCARD || delta.1.abs() > RAW_MOUSE_SPIKE_DISCARD {
                *mode = RawMouseMode::AbsoluteRejected;
                *relative_streak = 0;
                return Vec2::ZERO;
            }
            if delta.0 < 0.0 || delta.1 < 0.0 {
                *mode = RawMouseMode::RelativeConfirmed;
                *relative_streak = 2;
            } else if delta.0.abs() <= RAW_MOUSE_CONFIRM_MAX && delta.1.abs() <= RAW_MOUSE_CONFIRM_MAX {
                *relative_streak = relative_streak.saturating_add(1);
                if *relative_streak >= 2 {
                    *mode = RawMouseMode::RelativeConfirmed;
                }
            }
            sanitize_raw_mouse_delta(delta, sens_mult, invert_y, base_scale)
        }
        RawMouseMode::RelativeConfirmed => {
            if delta.0 >= 0.0
                && delta.1 >= 0.0
                && (delta.0 > RAW_MOUSE_ABSOLUTE_DEMOTE || delta.1 > RAW_MOUSE_ABSOLUTE_DEMOTE)
            {
                *mode = RawMouseMode::AbsoluteRejected;
                *relative_streak = 0;
                return Vec2::ZERO;
            }
            sanitize_raw_mouse_delta(delta, sens_mult, invert_y, base_scale)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn process_locked_cursor_moved(
    cursor: &mut Option<Vec2>,
    ignore_warp_pos: &mut Option<Vec2>,
    last_warp_at: &mut Option<Instant>,
    last_raw_motion_at: Option<Instant>,
    lock_grace_until: Option<Instant>,
    raw_mouse_mode: RawMouseMode,
    now: Instant,
    next: Vec2,
    window_size: Vec2,
    scale: f32,
    center: Vec2,
    sens_mult: f32,
    fallback_scale: f32,
    invert_y: bool,
) -> (Vec2, bool) {
    if raw_mouse_mode == RawMouseMode::RelativeConfirmed {
        *cursor = Some(next);
        *ignore_warp_pos = None;
        let half_x = (window_size.x * 0.25).max(64.0);
        let half_y = (window_size.y * 0.25).max(64.0);
        let warp_ready = last_warp_at
            .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_millis(WARP_COOLDOWN_MS));
        let need_warp =
            warp_ready && ((next.x - center.x).abs() > half_x || (next.y - center.y).abs() > half_y);
        if need_warp {
            *last_warp_at = Some(now);
        }
        return (Vec2::ZERO, need_warp);
    }
    if raw_mouse_mode == RawMouseMode::Unknown
        && last_raw_motion_at.is_some_and(|t| {
            now.saturating_duration_since(t) < Duration::from_millis(RAW_MOTION_SUPPRESS_CURSOR_MS)
        })
    {
        *cursor = Some(next);
        *ignore_warp_pos = None;
        return (Vec2::ZERO, false);
    }
    if lock_grace_until.is_some_and(|t| now < t) {
        *cursor = Some(next);
        return (Vec2::ZERO, false);
    }
    if ignore_warp_pos.is_some()
        && last_warp_at.is_some_and(|t| {
            now.saturating_duration_since(t) >= Duration::from_millis(FALLBACK_WARP_EXPIRE_MS)
        })
    {
        *ignore_warp_pos = None;
    }
    if ignore_warp_pos.is_some_and(|p| {
        (p - next).length_squared() <= FALLBACK_WARP_MATCH_SQ
            || ((p - next).length() <= FALLBACK_WARP_NEAR_RADIUS
                && cursor.is_some_and(|prev| (next - prev).length() > FALLBACK_WARP_JUMP_MIN))
    }) {
        *ignore_warp_pos = None;
        *cursor = Some(next);
        return (Vec2::ZERO, false);
    }
    let look_delta = if let Some(previous) = *cursor {
        let raw_d = (next - previous) / scale.max(1.0);
        if raw_d.x.abs() > FALLBACK_JUMP_DISCARD || raw_d.y.abs() > FALLBACK_JUMP_DISCARD {
            Vec2::ZERO
        } else {
            let mut d = Vec2::new(
                raw_d.x.clamp(-RAW_MOUSE_EVENT_CLAMP, RAW_MOUSE_EVENT_CLAMP),
                raw_d.y.clamp(-RAW_MOUSE_EVENT_CLAMP, RAW_MOUSE_EVENT_CLAMP),
            ) * (fallback_scale * sens_mult);
            if invert_y {
                d.y = -d.y;
            }
            d
        }
    } else {
        Vec2::ZERO
    };
    *cursor = Some(next);
    let half_x = (window_size.x * 0.30).max(80.0);
    let half_y = (window_size.y * 0.30).max(60.0);
    let warp_ready = last_warp_at
        .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_millis(WARP_COOLDOWN_MS));
    let need_warp =
        warp_ready && ((next.x - center.x).abs() > half_x || (next.y - center.y).abs() > half_y);
    if need_warp {
        *ignore_warp_pos = Some(center);
        *last_warp_at = Some(now);
    }
    (look_delta, need_warp)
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
    fn switch_stage(&mut self, index: usize) {
        let Some(stage) = self.launch_cfg.stages.get(index).cloned() else {
            return;
        };
        let stage_count = self.launch_cfg.stages.len();
        let root = self
            .launch_cfg
            .manifest_root
            .clone()
            .unwrap_or_else(|| self.launch_cfg.project.clone());
        let stage_project = root.join(&stage.project);
        let mut next_cfg = LaunchConfig {
            project: stage_project,
            manifest_root: Some(root),
            profile: self.launch_cfg.profile,
            backend: self.launch_cfg.backend,
            ac_load: None,
            a2r_load: None,
            width: self.launch_cfg.width,
            height: self.launch_cfg.height,
            title: format!("{} — {} ({})", self.base_title, stage.name, stage.difficulty),
            game_mode: self.launch_cfg.game_mode,
            hud_choice: self.launch_cfg.hud_choice,
            rally: stage.rally.clone(),
            fps: stage.fps.clone(),
            action: stage.action.clone(),
            voxel: stage.voxel.clone(),
            museum: stage.museum.clone(),
            stages: self.launch_cfg.stages.clone(),
            drivers: self.launch_cfg.drivers.clone(),
            cars: self.launch_cfg.cars.clone(),
            selected_car: self.launch_cfg.selected_car.clone(),
            garage: self.launch_cfg.garage.clone(),
            start_in_garage: false,
            active_stage: index,
            steer_sens: self.launch_cfg.steer_sens,
            camera_mode: self.launch_cfg.camera_mode,
            seed: self.launch_cfg.seed,
            grid_slot: self.launch_cfg.grid_slot,
            difficulty: self.launch_cfg.difficulty,
            projectile: None,
            audio: None,
            smoke_frames: None,
            smoke_out: None,
            smoke_hit: false,
            smoke_rally_drive: false,
            smoke_rally_autopilot: false,
            smoke_fps_autopilot: false,
            smoke_action_autopilot: false,
            smoke_voxel_autopilot: false,
            smoke_museum_autopilot: false,
            smoke_garage: false,
            smoke_garage_cycle: false,
            smoke_flow: false,
        };
        let _ = self.session.close(&mut self.runtime);
        match mount_session(&next_cfg, &mut self.runtime) {
            Ok((mut new_session, new_guard)) => {
                if let Some(target) = &self.target {
                    let _ = new_session.resize(
                        &mut self.runtime,
                        [target.width.max(1) as f32, target.height.max(1) as f32],
                    );
                }
                self.session = new_session;
                self._temp_guard = new_guard;
                self.launch_cfg.project = std::mem::take(&mut next_cfg.project);
                self.launch_cfg.start_in_garage = false;
                self.launch_cfg.rally = next_cfg.rally;
                self.launch_cfg.fps = next_cfg.fps;
                self.launch_cfg.action = next_cfg.action;
                self.launch_cfg.voxel = next_cfg.voxel;
                self.launch_cfg.museum = next_cfg.museum;
                self.launch_cfg.active_stage = index;
                self.title = next_cfg.title;
                if let Some(window) = &self.window {
                    window.set_title(&self.title);
                }
                let is_fps_stage = self.launch_cfg.fps.is_some()
                    || self.launch_cfg.hud_choice == HudChoice::Fps;
                let is_action_stage = self.launch_cfg.action.is_some()
                    || self.launch_cfg.hud_choice == HudChoice::Action;
                let is_voxel_stage = self.launch_cfg.voxel.is_some()
                    || self.launch_cfg.hud_choice == HudChoice::Voxel;
                let is_museum_stage = self.launch_cfg.museum.is_some()
                    || self.launch_cfg.hud_choice == HudChoice::Museum;
                let hud_kind = if is_fps_stage {
                    let mut fps_hud = FpsHudState::from_manifest(self.launch_cfg.fps.as_ref());
                    fps_hud.set_stage_meta(index, stage_count, &stage.name, &stage.difficulty);
                    GameHudKind::Fps(Box::new(fps_hud))
                } else if is_action_stage {
                    let mut act_hud = ActionHudState::from_manifest(self.launch_cfg.action.as_ref());
                    act_hud.set_stage_meta(index, stage_count, &stage.name, &stage.difficulty);
                    GameHudKind::Action(Box::new(act_hud))
                } else if is_voxel_stage {
                    let mut vox_hud = VoxelHudState::from_manifest(self.launch_cfg.voxel.as_ref());
                    vox_hud.set_stage_meta(index, stage_count, &stage.name, &stage.difficulty);
                    GameHudKind::Voxel(Box::new(vox_hud))
                } else if is_museum_stage {
                    let mut mus_hud = MuseumHudState::from_manifest(self.launch_cfg.museum.as_ref());
                    mus_hud.set_stage_meta(index, stage_count, &stage.name, &stage.difficulty);
                    GameHudKind::Museum(Box::new(mus_hud))
                } else {
                    let chosen_car = selected_car_entry(&self.launch_cfg.cars, self.launch_cfg.selected_car.as_deref());
                    let mut rally_hud = RallyHudState::from_manifest_with_race(
                        self.launch_cfg.rally.as_ref(),
                        &self.launch_cfg.drivers,
                        &self.launch_cfg.cars,
                        chosen_car,
                        self.launch_cfg.seed,
                        self.launch_cfg.grid_slot,
                        self.launch_cfg.difficulty,
                    );
                    rally_hud.steer_sens = self.launch_cfg.steer_sens;
                    rally_hud.camera_mode = self.launch_cfg.camera_mode;
                    rally_hud.has_garage = self.launch_cfg.garage.is_some();
                    rally_hud.set_stage_meta(index, stage_count, &stage.name, &stage.difficulty);
                    rally_hud.set_stage_biome(&stage.biome);
                    GameHudKind::Rally(Box::new(rally_hud))
                };
                self.hud = HudState::new(hud_kind, self.session.backend());
                apply_rally_handling(&mut self.session, &self.hud);
                apply_rally_audio(&mut self.audio, &self.hud);
                apply_fps_aaa_visuals(&mut self.session, &self.hud);
                start_rally_grid(&mut self.session, &mut self.hud, &mut self.runtime);
                self.hud.interaction_controls = Some(self.session.interaction_controls());
                let diff_label = if stage.difficulty.is_empty() {
                    if is_fps_stage {
                        "ARENA"
                    } else if is_action_stage {
                        "REALM"
                    } else if is_voxel_stage {
                        "ISLAND"
                    } else if is_museum_stage {
                        "GALLERY"
                    } else {
                        "RALLY"
                    }
                } else {
                    stage.difficulty.as_str()
                };
                self.hud.toast = Some((
                    format!(
                        "STAGE {}: {} [{}]",
                        index + 1,
                        stage.name.to_uppercase(),
                        diff_label.to_uppercase()
                    ),
                    2.4,
                ));
                self.last_projectile = None;
                if let Some(pointer) = &mut self.interaction {
                    pointer.held.clear();
                }
                if let Some(audio) = &mut self.audio {
                    audio.drive(0.0);
                    audio.update_drift(0.0);
                }
                self.physics_accum = 0.0;
            }
            Err(error) => {
                eprintln!("stage switch failed: {error}");
            }
        }
    }

    fn enter_garage(&mut self) {
        let Some(garage_manifest) = self.launch_cfg.garage.clone() else {
            return;
        };
        if self.launch_cfg.cars.is_empty() {
            return;
        }
        let root = self
            .launch_cfg
            .manifest_root
            .clone()
            .unwrap_or_else(|| self.launch_cfg.project.clone());
        let garage_project = root.join(&garage_manifest.project);
        let _ = self.session.close(&mut self.runtime);
        match mount_session_with_overrides(
            &self.launch_cfg,
            &garage_project,
            std::collections::BTreeMap::new(),
            &mut self.runtime,
        ) {
            Ok((mut new_session, new_guard)) => {
                if let Some(target) = &self.target {
                    let _ = new_session.resize(
                        &mut self.runtime,
                        [target.width.max(1) as f32, target.height.max(1) as f32],
                    );
                }
                self.session = new_session;
                self._temp_guard = new_guard;
                self.launch_cfg.project = garage_project;
                self.launch_cfg.start_in_garage = true;
                self.title = format!("{} — Garage Showroom", self.base_title);
                if let Some(window) = &self.window {
                    window.set_title(&self.title);
                }
                self.release_pointer();
                let hud_kind = build_garage_hud_kind(&self.launch_cfg, &self.records);
                self.hud = HudState::new(hud_kind, self.session.backend());
                apply_garage_visuals(&mut self.session, &self.hud);
                step_garage_initial(&mut self.session, &mut self.hud);
                self.hud.interaction_controls = Some(self.session.interaction_controls());
                if let Some(pointer) = &mut self.interaction {
                    pointer.held.clear();
                }
                if let Some(audio) = &mut self.audio {
                    audio.drive(0.0);
                    audio.update_drift(0.0);
                }
                self.physics_accum = 0.0;
            }
            Err(error) => {
                eprintln!("enter garage failed: {error}");
            }
        }
    }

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

    fn lock_pointer(&mut self) -> bool {
        let (Some(pointer), Some(window), ActiveSession::Lighting(scene)) =
            (&mut self.interaction, &self.window, &self.session)
        else {
            return false;
        };
        let wants_lock = self.hud.is_fps()
            || self.hud.is_action()
            || scene.camera_controls().is_some_and(|config| {
                config.pointer_lock && matches!(config.mode, CameraMode::FirstPerson | CameraMode::Fly)
            });
        if !wants_lock {
            return false;
        }
        let grab = desired_cursor_grab(self.raw_mouse_mode, true);
        let _ = window.set_cursor_grab(CursorGrabMode::None);
        let size = window.inner_size();
        let center = Vec2::new((size.width / 2) as f32, (size.height / 2) as f32);
        let _ = window.set_cursor_position(winit::dpi::PhysicalPosition::new(
            center.x as f64,
            center.y as f64,
        ));
        window.set_cursor_visible(false);
        if grab == CursorGrabMode::Locked {
            let _ = window.set_cursor_grab(CursorGrabMode::Locked);
        }
        let now = Instant::now();
        pointer.input.pointer_locked = true;
        pointer.input.look = Vec2::ZERO;
        pointer.lock_grace_until = Some(now + Duration::from_millis(LOCK_WARMUP_MS));
        pointer.last_warp_at = Some(now);
        pointer.ignore_warp_pos = Some(center);
        pointer.cursor = None;
        pointer.last_raw_motion_at = None;
        self.window_focused = true;
        if let Some(fps) = self.hud.fps_mut() {
            fps.mouse_locked = true;
        }
        if let Some(act) = self.hud.action_mut() {
            act.mouse_locked = true;
        }
        if mouse_debug_enabled() {
            eprintln!(
                "[age-mouse] lock_pointer mode={:?} grab={grab:?}",
                self.raw_mouse_mode
            );
        }
        true
    }

    fn release_pointer(&mut self) {
        if let Some(pointer) = &mut self.interaction {
            if let Some(window) = &self.window {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                window.set_cursor_visible(true);
            }
            *pointer = WindowInteraction::default();
        }
        self.raw_mouse_mode = RawMouseMode::Unknown;
        self.raw_relative_streak = 0;
        if let Some(fps) = self.hud.fps_mut() {
            fps.mouse_locked = false;
            fps.scoreboard_open = false;
        }
        if let Some(act) = self.hud.action_mut() {
            act.mouse_locked = false;
            act.ots_aiming = false;
        }
        if mouse_debug_enabled() {
            eprintln!("[age-mouse] release_pointer");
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
        let is_rally = self.hud.is_rally();
        let is_fps = self.hud.is_fps();
        let is_action = self.hud.is_action();
        let is_voxel = self.hud.is_voxel();
        let is_museum = self.hud.is_museum();
        let is_garage = self.hud.is_garage();
        let fps_locked = self.hud.fps().is_some_and(|f| f.victory || f.defeated);
        let mut fps_moving = false;
        let result = if let Some(viewer) = &mut self.viewer {
            let result = viewer.update(dt, pointer.input, &pointer.held, scene);
            self.hud.actor_labels = Some(viewer.label());
            pointer.cursor_moved = false;
            result.and_then(|_| scene.step_camera(&mut self.runtime, dt, CameraControlInput::default()))
        } else if scene.has_physics() {
            let pressed = |key, arrow| pointer.held.contains(&key) || pointer.held.contains(&arrow);
            let scalar = |pressed| f32::from(u8::from(pressed));
            let forward = if is_fps {
                scalar(pointer.held.contains(&KeyCode::KeyW))
                    - scalar(pointer.held.contains(&KeyCode::KeyS))
            } else {
                scalar(pressed(KeyCode::KeyW, KeyCode::ArrowUp))
                    - scalar(pressed(KeyCode::KeyS, KeyCode::ArrowDown))
            };
            let strafe = if is_fps {
                scalar(pointer.held.contains(&KeyCode::KeyD))
                    - scalar(pointer.held.contains(&KeyCode::KeyA))
            } else {
                scalar(pressed(KeyCode::KeyD, KeyCode::ArrowRight))
                    - scalar(pressed(KeyCode::KeyA, KeyCode::ArrowLeft))
            };
            let space_held = pointer.held.contains(&KeyCode::Space);
            let mut cam_input = CameraControlInput {
                movement: Vec3::ZERO,
                ..input
            };
            let physics = if is_rally {
                let handbrake_held = space_held
                    || pointer.held.contains(&KeyCode::ShiftLeft)
                    || pointer.held.contains(&KeyCode::ShiftRight);
                let nitro_held = pointer.held.contains(&KeyCode::KeyE)
                    || pointer.held.contains(&KeyCode::ControlLeft);
                let brake_held = forward < 0.0;
                self.hud.rally_prepare_input(
                    dt,
                    forward,
                    strafe,
                    brake_held,
                    handbrake_held,
                    nitro_held,
                    &mut self.audio,
                )
            } else if is_fps {
                if fps_locked {
                    PhysicsInput {
                        forward: 0.0,
                        strafe: 0.0,
                        jump: false,
                        brake: true,
                        handbrake: false,
                        boost: 0.0,
                    }
                } else {
                    let walking = pointer.held.contains(&KeyCode::ShiftLeft)
                        || pointer.held.contains(&KeyCode::ShiftRight);
                    let crouching = pointer.held.contains(&KeyCode::ControlLeft)
                        || pointer.held.contains(&KeyCode::ControlRight)
                        || pointer.held.contains(&KeyCode::KeyC);
                    let lean = scalar(pointer.held.contains(&KeyCode::KeyE))
                        - scalar(pointer.held.contains(&KeyCode::KeyQ));
                    let ads_held = pointer.rmb_held;
                    let jump = std::mem::take(&mut pointer.jump_pending);
                    let look_sens = scene
                        .camera_controls()
                        .map_or(0.0029, |c| c.look_sensitivity)
                        .max(0.0005);
                    let arrow_yaw = scalar(pointer.held.contains(&KeyCode::ArrowRight))
                        - scalar(pointer.held.contains(&KeyCode::ArrowLeft));
                    let arrow_pitch = scalar(pointer.held.contains(&KeyCode::ArrowDown))
                        - scalar(pointer.held.contains(&KeyCode::ArrowUp));
                    if arrow_yaw.abs() > 0.0 || arrow_pitch.abs() > 0.0 {
                        let sens_scale = self
                            .hud
                            .fps()
                            .map_or(1.0, |f| f.effective_mouse_sens_mult());
                        let y_sign = if self.hud.fps().is_some_and(|f| f.invert_y) {
                            -1.0
                        } else {
                            1.0
                        };
                        cam_input.look.x += (arrow_yaw * 2.2 * dt / look_sens) * sens_scale;
                        cam_input.look.y +=
                            (arrow_pitch * 1.6 * dt / look_sens) * sens_scale * y_sign;
                    }
                    let pointer_locked_now = pointer.input.pointer_locked;
                    let boost = if let Some(fps) = self.hud.fps_mut() {
                        if jump {
                            fps.notify_jump();
                        }
                        fps.set_crouch_and_walk(crouching, walking);
                        fps.set_lean_input(lean);
                        fps.set_ads(ads_held);
                        fps.mouse_locked = pointer_locked_now;
                        cam_input.look += fps.take_camera_recoil_look(dt, look_sens);
                        fps.movement_speed_scale()
                    } else {
                        0.85
                    };
                    if cam_input.look.length_squared() > 0.0 {
                        cam_input.pointer_locked = true;
                    }
                    fps_moving = forward.abs() > 0.1 || strafe.abs() > 0.1;
                    PhysicsInput {
                        forward,
                        strafe,
                        jump,
                        brake: space_held,
                        handbrake: false,
                        boost,
                    }
                }
            } else {
                PhysicsInput {
                    forward,
                    strafe,
                    jump: std::mem::take(&mut pointer.jump_pending),
                    brake: space_held,
                    handbrake: false,
                    boost: 0.0,
                }
            };
            if is_rally {
                self.hud.rally_step_rivals(dt, scene);
            }
            scene.step_physics_input(&mut self.runtime, dt, cam_input, physics)
        } else if is_action {
            let scalar = |pressed| f32::from(u8::from(pressed));
            let forward = scalar(pointer.held.contains(&KeyCode::KeyW))
                - scalar(pointer.held.contains(&KeyCode::KeyS));
            let strafe = scalar(pointer.held.contains(&KeyCode::KeyD))
                - scalar(pointer.held.contains(&KeyCode::KeyA));
            let sprint = pointer.held.contains(&KeyCode::ShiftLeft)
                || pointer.held.contains(&KeyCode::ShiftRight);
            let jump_held = pointer.held.contains(&KeyCode::Space);
            let jump_just_pressed = std::mem::take(&mut pointer.jump_pending);
            let descend_held = pointer.held.contains(&KeyCode::ControlLeft)
                || pointer.held.contains(&KeyCode::ControlRight)
                || pointer.held.contains(&KeyCode::KeyC);
            let cam = scene.camera().clone();
            let look_sens = scene
                .camera_controls()
                .map_or(0.0025, |c| c.look_sensitivity)
                .max(0.0005);
            let mut cam_input = CameraControlInput {
                movement: Vec3::ZERO,
                ..input
            };
            let arrow_yaw = scalar(pointer.held.contains(&KeyCode::ArrowRight))
                - scalar(pointer.held.contains(&KeyCode::ArrowLeft));
            let arrow_pitch = scalar(pointer.held.contains(&KeyCode::ArrowDown))
                - scalar(pointer.held.contains(&KeyCode::ArrowUp));
            let (sens_scale, y_sign) = self.hud.action().map_or((1.0, 1.0), |a| {
                (
                    a.effective_mouse_sens_mult(),
                    if a.invert_y { -1.0 } else { 1.0 },
                )
            });
            if arrow_yaw.abs() > 0.0 || arrow_pitch.abs() > 0.0 {
                cam_input.look.x += (arrow_yaw * 2.2 * dt / look_sens) * sens_scale;
                cam_input.look.y += (arrow_pitch * 1.6 * dt / look_sens) * sens_scale * y_sign;
            }
            let rmb_aiming = pointer.rmb_held;
            let locked_now = pointer.input.pointer_locked;
            let mut pending_toast = None;
            if let Some(act) = self.hud.action_mut() {
                act.ots_aiming = rmb_aiming;
                act.mouse_locked = locked_now;
                cam_input.look += act.lock_on_camera_look(&cam, look_sens, dt);
                if let Some(toast) = act.step_action(
                    dt,
                    forward,
                    strafe,
                    sprint,
                    jump_held,
                    jump_just_pressed,
                    descend_held,
                    &cam,
                    scene,
                    &mut self.audio,
                ) {
                    pending_toast = Some(toast);
                }
            }
            if cam_input.look.length_squared() > 0.0 {
                cam_input.pointer_locked = true;
            }
            if let Some(toast) = pending_toast {
                self.hud.toast = Some(toast);
            }
            scene.step_camera(&mut self.runtime, dt, cam_input)
        } else if is_voxel {
            let pressed = |key, arrow| pointer.held.contains(&key) || pointer.held.contains(&arrow);
            let scalar = |pressed| f32::from(u8::from(pressed));
            let forward = scalar(pressed(KeyCode::KeyW, KeyCode::ArrowUp))
                - scalar(pressed(KeyCode::KeyS, KeyCode::ArrowDown));
            let strafe = scalar(pressed(KeyCode::KeyD, KeyCode::ArrowRight))
                - scalar(pressed(KeyCode::KeyA, KeyCode::ArrowLeft));
            let vertical = scalar(pointer.held.contains(&KeyCode::KeyE))
                - scalar(pointer.held.contains(&KeyCode::KeyQ));
            let cam = scene.camera().clone();
            let mut pending_toast = None;
            if let Some(vox) = self.hud.voxel_mut() {
                if let Some(toast) =
                    vox.step_voxel(dt, forward, strafe, vertical, &cam, scene, &mut self.audio)
                {
                    pending_toast = Some(toast);
                }
            }
            if let Some(toast) = pending_toast {
                self.hud.toast = Some(toast);
            }
            scene.step_camera(
                &mut self.runtime,
                dt,
                CameraControlInput {
                    movement: Vec3::ZERO,
                    ..input
                },
            )
        } else if is_museum {
            let pressed = |key, arrow| pointer.held.contains(&key) || pointer.held.contains(&arrow);
            let scalar = |pressed| f32::from(u8::from(pressed));
            let forward = scalar(pressed(KeyCode::KeyW, KeyCode::ArrowUp))
                - scalar(pressed(KeyCode::KeyS, KeyCode::ArrowDown));
            let strafe = scalar(pressed(KeyCode::KeyD, KeyCode::ArrowRight))
                - scalar(pressed(KeyCode::KeyA, KeyCode::ArrowLeft));
            let cam = scene.camera().clone();
            let mut pending_toast = None;
            if let Some(mus) = self.hud.museum_mut() {
                if let Some(toast) = mus.step_museum(dt, forward, strafe, &cam, scene, &mut self.audio) {
                    pending_toast = Some(toast);
                }
            }
            if let Some(toast) = pending_toast {
                self.hud.toast = Some(toast);
            }
            scene.step_camera(
                &mut self.runtime,
                dt,
                CameraControlInput {
                    movement: Vec3::ZERO,
                    ..input
                },
            )
        } else if is_garage {
            if let Some(garage) = self.hud.garage_mut() {
                garage.step_turntable(dt, scene);
            }
            scene.step_camera(
                &mut self.runtime,
                dt,
                CameraControlInput {
                    movement: Vec3::ZERO,
                    ..input
                },
            )
        } else {
            scene.step_camera(&mut self.runtime, dt, input)
        };
        if let Err(error) = result {
            eprintln!("{error}");
        }
        if is_rally {
            self.hud.rally_sync_scene(dt, scene, &mut self.runtime, &mut self.audio);
            record_rally_finish(
                &mut self.hud,
                &self.launch_cfg,
                &mut self.records,
                self.launch_cfg.smoke_out.is_none(),
            );
        } else if is_fps {
            let auto_fire_center = if !fps_locked
                && pointer.lmb_held
                && self.hud.fps().is_some_and(|f| f.weapon.is_auto())
            {
                self.window.as_ref().map(|window| {
                    let scale = window.scale_factor() as f32;
                    let size = window.inner_size();
                    (
                        Vec2::new(size.width as f32 * 0.5 / scale, size.height as f32 * 0.5 / scale),
                        scale,
                    )
                })
            } else {
                None
            };
            let mut pending_toast = None;
            if let Some(fps) = self.hud.fps_mut() {
                if let Some((center, scale)) = auto_fire_center {
                    if let Some(toast) =
                        fps.fire_center(scene, &mut self.runtime, &mut self.audio, center, scale, fps_moving)
                    {
                        pending_toast = Some(toast);
                    }
                }
                if let Some(toast) =
                    fps.sync_scene(dt, fps_moving, scene, &mut self.runtime, &mut self.audio)
                {
                    pending_toast = Some(toast);
                }
            }
            if let Some(toast) = pending_toast {
                self.hud.toast = Some(toast);
            }
        } else if let (Some(audio), Some(speed)) = (&mut self.audio, scene.vehicle_speed()) {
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
            if self.session.send(&mut self.runtime, "Restart").is_ok() || self.session.entity_count() > 0 {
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

        let sim_dt = if (!self.hud.game_mode
            && !self.hud.is_rally()
            && !self.hud.is_fps()
            && !self.hud.is_action()
            && !self.hud.is_voxel()
            && !self.hud.is_museum())
            || self.hud.status == PlayStatus::Playing
        {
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
        } else {
            if let Some((_, ttl)) = &mut self.hud.toast {
                *ttl -= wall_dt;
                if *ttl <= 0.0 {
                    self.hud.toast = None;
                }
            }
            if self.hud.game_mode
                && self.hud.status == PlayStatus::GameOver
                && self.hud.gameover_fx_timer > 0.0
                && self.supports_smooth_steer
            {
                self.hud.gameover_fx_timer = (self.hud.gameover_fx_timer - wall_dt).max(0.0);
                self.step_fixed_physics(wall_dt, 0.0);
            }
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
        self.window_focused = true;
        self.target = Some(target);
        self.blit = Some(blit);
        self.hud_quad = Some(hud_quad);
        self.iced = Some(iced);
        self.last_tick = Instant::now();
        if (self.hud.is_fps() || self.hud.is_action()) && self.hud.status == PlayStatus::Playing {
            let _ = self.lock_pointer();
        }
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
                        pointer.cursor = None;
                        pointer.ignore_warp_pos = None;
                        pointer.last_warp_at = None;
                    }
                }
            }
            WindowEvent::Focused(false) => {
                self.window_focused = false;
                self.release_steering();
                self.release_pointer();
            }
            WindowEvent::Focused(true) => {
                self.window_focused = true;
                if (self.hud.is_fps() || self.hud.is_action()) && self.hud.status == PlayStatus::Playing {
                    let _ = self.lock_pointer();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let raw_mouse_mode = self.raw_mouse_mode;
                let fallback_scale = if self.hud.is_fps() || self.hud.is_action() {
                    CURSOR_FALLBACK_BASE_SCALE
                } else {
                    1.0
                };
                let (sens_mult, invert_y) = if let Some(fps) = self.hud.fps() {
                    (fps.effective_mouse_sens_mult(), fps.invert_y)
                } else if let Some(act) = self.hud.action() {
                    (act.effective_mouse_sens_mult(), act.invert_y)
                } else {
                    (1.0, false)
                };
                let scale = self.window.as_ref().map_or(1.0, |window| window.scale_factor().max(1.0)) as f32;
                let Some(pointer) = &mut self.interaction else { return; };
                let next = Vec2::new(position.x as f32, position.y as f32);
                if pointer.input.pointer_locked {
                    let Some(window) = &self.window else { return; };
                    let size = window.inner_size();
                    let center = Vec2::new((size.width / 2) as f32, (size.height / 2) as f32);
                    let window_size = Vec2::new(size.width as f32, size.height as f32);
                    let (look_delta, need_warp) = process_locked_cursor_moved(
                        &mut pointer.cursor,
                        &mut pointer.ignore_warp_pos,
                        &mut pointer.last_warp_at,
                        pointer.last_raw_motion_at,
                        pointer.lock_grace_until,
                        raw_mouse_mode,
                        Instant::now(),
                        next,
                        window_size,
                        scale,
                        center,
                        sens_mult,
                        fallback_scale,
                        invert_y,
                    );
                    if self.hud.status == PlayStatus::Playing {
                        pointer.input.look += look_delta;
                    }
                    if need_warp {
                        let _ = window.set_cursor_position(winit::dpi::PhysicalPosition::new(
                            center.x as f64,
                            center.y as f64,
                        ));
                    }
                    return;
                }
                if pointer.dragging {
                    if let Some(previous) = pointer.cursor {
                        let mut d = (next - previous) / scale * (fallback_scale * sens_mult);
                        if invert_y {
                            d.y = -d.y;
                        }
                        pointer.input.look += d;
                    }
                }
                pointer.cursor = Some(next);
                pointer.cursor_moved = !(self.hud.is_fps() || self.hud.is_action());
            }
            WindowEvent::CursorLeft { .. } => {
                if let Some(pointer) = &mut self.interaction {
                    if !pointer.input.pointer_locked {
                        pointer.cursor = None;
                        pointer.dragging = false;
                    } else if self.raw_mouse_mode != RawMouseMode::RelativeConfirmed {
                        pointer.cursor = None;
                        pointer.ignore_warp_pos = None;
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let scroll_y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                if self.hud.is_fps() {
                    if scroll_y.abs() > 0.01 {
                        if let (ActiveSession::Lighting(scene), Some(fps)) =
                            (&mut self.session, self.hud.fps_mut())
                        {
                            let dir = if scroll_y > 0.0 { -1 } else { 1 };
                            let next = fps.cycle_owned_weapon(dir);
                            if let Some(name) =
                                fps.select_weapon(next, scene, &mut self.runtime, &mut self.audio)
                            {
                                self.hud.toast = Some((format!("WEAPON: {name}"), 1.1));
                            }
                        }
                    }
                    return;
                }
                if self.hud.is_action() {
                    if scroll_y.abs() > 0.01 {
                        if let Some(act) = self.hud.action_mut() {
                            act.adjust_ots_distance(scroll_y);
                        }
                    }
                    return;
                }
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
                let is_fps = self.hud.is_fps();
                let is_action = self.hud.is_action();
                let is_voxel = self.hud.is_voxel();
                let is_museum = self.hud.is_museum();
                let pressed = state == ElementState::Pressed;
                if is_museum {
                    if let Some(pointer) = &mut self.interaction {
                        pointer.dragging = pressed;
                    }
                    if pressed {
                        let mut pending_toast = None;
                        if let Some(mus) = self.hud.museum_mut() {
                            pending_toast = mus.inspect_nearest(&mut self.audio);
                        }
                        if let Some(t) = pending_toast {
                            self.hud.toast = Some(t);
                        }
                    }
                    return;
                }
                if is_voxel {
                    if let Some(pointer) = &mut self.interaction {
                        pointer.dragging = pressed;
                    }
                    if pressed {
                        let mut pending_toast = None;
                        if let (ActiveSession::Lighting(scene), Some(vox)) =
                            (&mut self.session, self.hud.voxel_mut())
                        {
                            pending_toast = vox.mine_voxel(scene, &mut self.audio);
                        }
                        if let Some(t) = pending_toast {
                            self.hud.toast = Some(t);
                        }
                    }
                    return;
                }
                if is_action {
                    let was_locked = self
                        .interaction
                        .as_ref()
                        .is_some_and(|p| p.input.pointer_locked);
                    if pressed && !was_locked && self.lock_pointer() {
                        if let Some(pointer) = &mut self.interaction {
                            pointer.lmb_held = false;
                            pointer.dragging = false;
                        }
                        self.hud.toast = Some(("OTS MOUSE AIM LOCKED — ESC TO RELEASE".to_owned(), 1.2));
                        return;
                    }
                    let aiming = self
                        .interaction
                        .as_ref()
                        .is_some_and(|p| p.rmb_held);
                    if let Some(pointer) = &mut self.interaction {
                        pointer.lmb_held = pressed;
                        pointer.dragging = pointer.lmb_held || pointer.rmb_held;
                    }
                    if pressed {
                        let mut pending_toast = None;
                        if let (ActiveSession::Lighting(scene), Some(act)) =
                            (&self.session, self.hud.action_mut())
                        {
                            let cam = scene.camera().clone();
                            pending_toast = if aiming {
                                act.cast_spell(&cam, &mut self.audio)
                            } else {
                                act.melee_attack(&cam, &mut self.audio)
                            };
                        }
                        if let Some(t) = pending_toast {
                            self.hud.toast = Some(t);
                        }
                    }
                    return;
                }
                let mut did_fps_fire = false;
                if is_fps {
                    let was_locked = self
                        .interaction
                        .as_ref()
                        .is_some_and(|p| p.input.pointer_locked);
                    if pressed && !was_locked && self.lock_pointer() {
                        if let Some(pointer) = &mut self.interaction {
                            pointer.lmb_held = false;
                            pointer.dragging = false;
                        }
                        self.hud.toast = Some(("MOUSE AIM LOCKED — ESC TO RELEASE".to_owned(), 1.2));
                        return;
                    }
                }
                let need_scene_lock = pressed
                    && self
                        .interaction
                        .as_ref()
                        .is_some_and(|p| !p.input.pointer_locked)
                    && matches!(
                        &self.session,
                        ActiveSession::Lighting(scene) if scene.camera_controls().is_some_and(|config| {
                            config.pointer_lock
                                && matches!(config.mode, CameraMode::FirstPerson | CameraMode::Fly)
                        })
                    );
                if need_scene_lock {
                    let _ = self.lock_pointer();
                }
                {
                    let (Some(pointer), Some(window), ActiveSession::Lighting(scene)) =
                        (&mut self.interaction, &self.window, &mut self.session)
                    else { return; };
                    pointer.lmb_held = pressed;
                    pointer.dragging = pointer.lmb_held || pointer.rmb_held;
                    if is_fps {
                        did_fps_fire = true;
                        if pressed {
                            let fps_moving = pointer.held.contains(&KeyCode::KeyW)
                                || pointer.held.contains(&KeyCode::KeyS)
                                || pointer.held.contains(&KeyCode::KeyA)
                                || pointer.held.contains(&KeyCode::KeyD);
                            let scale = window.scale_factor() as f32;
                            let size = window.inner_size();
                            let center = Vec2::new(
                                size.width as f32 * 0.5 / scale,
                                size.height as f32 * 0.5 / scale,
                            );
                            if let Some(fps) = self.hud.fps_mut() {
                                if let Some(toast) = fps.fire_center(
                                    scene,
                                    &mut self.runtime,
                                    &mut self.audio,
                                    center,
                                    scale,
                                    fps_moving,
                                ) {
                                    self.hud.toast = Some(toast);
                                }
                            }
                        }
                    }
                }
                if !did_fps_fire && self.viewer.is_none() {
                    self.pick_pointer(if pressed { PointerPhase3d::Down } else { PointerPhase3d::Up });
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } => {
                let pressed = state == ElementState::Pressed;
                if let Some(pointer) = &mut self.interaction {
                    pointer.rmb_held = pressed;
                    pointer.dragging = pointer.lmb_held || pointer.rmb_held;
                }
                if self.hud.is_action() {
                    if let Some(act) = self.hud.action_mut() {
                        act.ots_aiming = pressed;
                    }
                    return;
                }
                if self.hud.is_fps() {
                    if !pressed {
                        if let Some(fps) = self.hud.fps_mut() {
                            fps.set_ads(false);
                        }
                        return;
                    }
                    let center_scale = self.window.as_ref().map(|window| {
                        let scale = window.scale_factor() as f32;
                        let size = window.inner_size();
                        (
                            Vec2::new(
                                size.width as f32 * 0.5 / scale,
                                size.height as f32 * 0.5 / scale,
                            ),
                            scale,
                        )
                    });
                    let mut pending_toast = None;
                    if let (ActiveSession::Lighting(scene), Some(fps)) =
                        (&mut self.session, self.hud.fps_mut())
                    {
                        match fps.weapon {
                            fps::FpsWeaponKind::AwpSniper => {
                                pending_toast = fps.toggle_scope(scene, &mut self.audio);
                            }
                            fps::FpsWeaponKind::TacticalKnife => {
                                if let Some((center, scale)) = center_scale {
                                    pending_toast = fps.knife_slash(
                                        true,
                                        scene,
                                        &mut self.runtime,
                                        &mut self.audio,
                                        center,
                                        scale,
                                    );
                                }
                            }
                            fps::FpsWeaponKind::AkRifle | fps::FpsWeaponKind::DeaglePistol => {
                                fps.set_ads(true);
                            }
                        }
                    }
                    if let Some(t) = pending_toast {
                        self.hud.toast = Some(t);
                    }
                } else if !pressed {
                    return;
                } else if self.hud.is_voxel() {
                    let mut pending_toast = None;
                    if let (ActiveSession::Lighting(scene), Some(vox)) =
                        (&mut self.session, self.hud.voxel_mut())
                    {
                        pending_toast = vox.place_voxel(scene, &mut self.audio);
                    }
                    if let Some(t) = pending_toast {
                        self.hud.toast = Some(t);
                    }
                } else if !self.hud.fps().is_some_and(|f| f.victory || f.defeated) {
                    self.launch_projectile();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Middle,
                ..
            } => {
                if self.hud.is_action() {
                    let mut pending_toast = None;
                    if let (ActiveSession::Lighting(scene), Some(act)) =
                        (&self.session, self.hud.action_mut())
                    {
                        let cam = scene.camera().clone();
                        pending_toast = act.toggle_lock_on(&cam, &mut self.audio);
                    }
                    if let Some(t) = pending_toast {
                        self.hud.toast = Some(t);
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if self.hud.is_garage() {
                        if event.state == ElementState::Pressed && !event.repeat {
                            let flow = self.hud.garage().map_or(RaceFlow::Garage, |g| g.flow);
                            match flow {
                                RaceFlow::Garage => match code {
                                    KeyCode::ArrowLeft | KeyCode::KeyA => {
                                        if let Some(garage) = self.hud.garage_mut() {
                                            garage.prev_car();
                                            self.launch_cfg.selected_car =
                                                garage.selected_car().map(|c| c.id.clone());
                                        }
                                        return;
                                    }
                                    KeyCode::ArrowRight | KeyCode::KeyD => {
                                        if let Some(garage) = self.hud.garage_mut() {
                                            garage.next_car();
                                            self.launch_cfg.selected_car =
                                                garage.selected_car().map(|c| c.id.clone());
                                        }
                                        return;
                                    }
                                    KeyCode::Enter | KeyCode::Space => {
                                        if let Some(garage) = self.hud.garage_mut() {
                                            garage.open_track_select();
                                        }
                                        return;
                                    }
                                    KeyCode::KeyT => {
                                        if let Some(garage) = self.hud.garage_mut() {
                                            let next = garage.cycle_steer_sens();
                                            self.launch_cfg.steer_sens = next;
                                            self.hud.toast =
                                                Some((format!("STEERING: {}", next.label()), 1.4));
                                        }
                                        return;
                                    }
                                    KeyCode::Escape => {
                                        let _ = self.session.close(&mut self.runtime);
                                        event_loop.exit();
                                        return;
                                    }
                                    _ => {}
                                },
                                RaceFlow::TrackSelect => match code {
                                    KeyCode::ArrowUp | KeyCode::KeyW => {
                                        if let Some(garage) = self.hud.garage_mut() {
                                            garage.prev_stage();
                                        }
                                        return;
                                    }
                                    KeyCode::ArrowDown | KeyCode::KeyS => {
                                        if let Some(garage) = self.hud.garage_mut() {
                                            garage.next_stage();
                                        }
                                        return;
                                    }
                                    KeyCode::ArrowLeft | KeyCode::KeyA => {
                                        if let Some(garage) = self.hud.garage_mut() {
                                            garage.prev_difficulty();
                                        }
                                        return;
                                    }
                                    KeyCode::ArrowRight | KeyCode::KeyD => {
                                        if let Some(garage) = self.hud.garage_mut() {
                                            garage.next_difficulty();
                                        }
                                        return;
                                    }
                                    KeyCode::KeyT => {
                                        if let Some(garage) = self.hud.garage_mut() {
                                            let next = garage.cycle_steer_sens();
                                            self.launch_cfg.steer_sens = next;
                                            self.hud.toast =
                                                Some((format!("STEERING: {}", next.label()), 1.4));
                                        }
                                        return;
                                    }
                                    KeyCode::Escape => {
                                        if let Some(garage) = self.hud.garage_mut() {
                                            garage.close_track_select();
                                        }
                                        return;
                                    }
                                    KeyCode::Enter | KeyCode::Space => {
                                        if let Some(garage) = self.hud.garage() {
                                            let stage_idx = garage.selected_stage_idx;
                                            self.launch_cfg.selected_car =
                                                garage.selected_car().map(|c| c.id.clone());
                                            self.launch_cfg.difficulty = garage.difficulty;
                                            self.launch_cfg.steer_sens = garage.steer_sens;
                                            self.switch_stage(stage_idx);
                                        }
                                        return;
                                    }
                                    _ => {}
                                },
                                RaceFlow::Racing | RaceFlow::Results => {}
                            }
                        }
                    } else if self.hud.is_rally() {
                        if event.state == ElementState::Pressed && !event.repeat {
                            match code {
                                KeyCode::Escape => {
                                    if self.launch_cfg.garage.is_some() {
                                        self.enter_garage();
                                    } else {
                                        let _ = self.session.close(&mut self.runtime);
                                        event_loop.exit();
                                    }
                                    return;
                                }
                                KeyCode::Enter => {
                                    if self.launch_cfg.garage.is_some()
                                        && self.hud.rally().is_some_and(|r| r.finished)
                                    {
                                        self.enter_garage();
                                        return;
                                    }
                                }
                                KeyCode::KeyP => {
                                    self.hud.status = match self.hud.status {
                                        PlayStatus::Playing => {
                                            if let Some(pointer) = &mut self.interaction {
                                                pointer.held.clear();
                                            }
                                            if let Some(audio) = &mut self.audio {
                                                audio.drive(0.0);
                                                audio.update_drift(0.0);
                                            }
                                            self.hud.toast = Some(("PAUSED".to_owned(), 1.0));
                                            PlayStatus::Paused
                                        }
                                        PlayStatus::Paused => {
                                            self.hud.toast = Some(("RESUMED!".to_owned(), 0.9));
                                            PlayStatus::Playing
                                        }
                                        PlayStatus::GameOver => PlayStatus::GameOver,
                                    };
                                    return;
                                }
                                KeyCode::Digit1 => {
                                    if self.launch_cfg.stages.len() > 1 {
                                        self.switch_stage(0);
                                        return;
                                    }
                                }
                                KeyCode::Digit2 => {
                                    if self.launch_cfg.stages.len() > 1 {
                                        self.switch_stage(1);
                                        return;
                                    }
                                }
                                KeyCode::Digit3 => {
                                    if self.launch_cfg.stages.len() > 2 {
                                        self.switch_stage(2);
                                        return;
                                    }
                                }
                                KeyCode::Digit4 => {
                                    if self.launch_cfg.stages.len() > 3 {
                                        self.switch_stage(3);
                                        return;
                                    }
                                }
                                KeyCode::Digit5 => {
                                    if self.launch_cfg.stages.len() > 4 {
                                        self.switch_stage(4);
                                        return;
                                    }
                                }
                                KeyCode::Digit6 => {
                                    if self.launch_cfg.stages.len() > 5 {
                                        self.switch_stage(5);
                                        return;
                                    }
                                }
                                KeyCode::Digit7 => {
                                    if self.launch_cfg.stages.len() > 6 {
                                        self.switch_stage(6);
                                        return;
                                    }
                                }
                                KeyCode::KeyN => {
                                    if self.hud.rally().is_some_and(|r| r.finished)
                                        && self.launch_cfg.active_stage + 1 < self.launch_cfg.stages.len()
                                    {
                                        self.switch_stage(self.launch_cfg.active_stage + 1);
                                        return;
                                    }
                                }
                                KeyCode::KeyC => {
                                    if let Some(rally) = self.hud.rally_mut() {
                                        let next_cam = rally.camera_mode.cycle();
                                        rally.camera_mode = next_cam;
                                        rally.cam_smooth_eye = None;
                                        rally.cam_smooth_target = None;
                                        if next_cam == RallyCameraMode::Chase {
                                            if let ActiveSession::Lighting(scene) = &mut self.session {
                                                scene.set_camera_pose_override(None);
                                                scene.set_camera_fov_override(None);
                                            }
                                        }
                                        self.launch_cfg.camera_mode = next_cam;
                                        self.hud.toast = Some((format!("CAMERA: {}", next_cam.label()), 1.4));
                                    }
                                    return;
                                }
                                KeyCode::KeyT => {
                                    if let Some(rally) = self.hud.rally_mut() {
                                        let next = rally.cycle_steer_sensitivity();
                                        self.launch_cfg.steer_sens = next;
                                        self.hud.toast = Some((format!("STEERING: {}", next.label()), 1.4));
                                    }
                                    return;
                                }
                                KeyCode::KeyR => {
                                    if let ActiveSession::Lighting(scene) = &mut self.session {
                                        if scene.reset_elapsed(&mut self.runtime).is_ok() {
                                            scene.set_camera_pose_override(None);
                                            scene.set_camera_fov_override(None);
                                            self.hud.reset_run();
                                            if let Some((pos, yaw)) = self
                                                .hud
                                                .rally_mut()
                                                .and_then(|r| {
                                                    r.prepare_race_start(scene)
                                                        .or(Some((r.spawn_position, r.spawn_yaw)))
                                                })
                                            {
                                                let _ = scene.reset_vehicle(&mut self.runtime, pos, yaw);
                                            }
                                            if let Some(toast) =
                                                self.hud.rally().map(|r| r.grid_toast())
                                            {
                                                self.hud.toast = Some((toast, 2.2));
                                            }
                                            if let Some(pointer) = &mut self.interaction {
                                                pointer.held.clear();
                                            }
                                        }
                                    }
                                    return;
                                }
                                _ => {}
                            }
                        }
                    } else if self.hud.is_fps() {
                        if event.state == ElementState::Pressed && !event.repeat {
                            match code {
                                KeyCode::KeyP => {
                                    self.hud.status = match self.hud.status {
                                        PlayStatus::Playing => {
                                            if let Some(pointer) = &mut self.interaction {
                                                pointer.held.clear();
                                                pointer.dragging = false;
                                            }
                                            self.hud.toast = Some(("PAUSED".to_owned(), 1.0));
                                            PlayStatus::Paused
                                        }
                                        PlayStatus::Paused => {
                                            self.hud.toast = Some(("RESUMED!".to_owned(), 0.9));
                                            PlayStatus::Playing
                                        }
                                        PlayStatus::GameOver => PlayStatus::GameOver,
                                    };
                                    return;
                                }
                                KeyCode::F1 => {
                                    if self.launch_cfg.stages.len() > 1 {
                                        self.switch_stage(0);
                                        return;
                                    }
                                }
                                KeyCode::F2 => {
                                    if self.launch_cfg.stages.len() > 1 {
                                        self.switch_stage(1);
                                        return;
                                    }
                                }
                                KeyCode::F3 => {
                                    if self.launch_cfg.stages.len() > 2 {
                                        self.switch_stage(2);
                                        return;
                                    }
                                }
                                KeyCode::F4 => {
                                    if self.launch_cfg.stages.len() > 3 {
                                        self.switch_stage(3);
                                        return;
                                    }
                                }
                                KeyCode::Digit1 => {
                                    if let (ActiveSession::Lighting(scene), Some(fps)) =
                                        (&mut self.session, self.hud.fps_mut())
                                    {
                                        if let Some(name) = fps.select_weapon(
                                            fps::FpsWeaponKind::AkRifle,
                                            scene,
                                            &mut self.runtime,
                                            &mut self.audio,
                                        ) {
                                            self.hud.toast = Some((format!("WEAPON: {name}"), 1.1));
                                        }
                                    }
                                    return;
                                }
                                KeyCode::Digit2 => {
                                    if let (ActiveSession::Lighting(scene), Some(fps)) =
                                        (&mut self.session, self.hud.fps_mut())
                                    {
                                        if let Some(name) = fps.select_weapon(
                                            fps::FpsWeaponKind::AwpSniper,
                                            scene,
                                            &mut self.runtime,
                                            &mut self.audio,
                                        ) {
                                            self.hud.toast = Some((format!("WEAPON: {name}"), 1.1));
                                        }
                                    }
                                    return;
                                }
                                KeyCode::Digit3 => {
                                    if let (ActiveSession::Lighting(scene), Some(fps)) =
                                        (&mut self.session, self.hud.fps_mut())
                                    {
                                        if let Some(name) = fps.select_weapon(
                                            fps::FpsWeaponKind::DeaglePistol,
                                            scene,
                                            &mut self.runtime,
                                            &mut self.audio,
                                        ) {
                                            self.hud.toast = Some((format!("WEAPON: {name}"), 1.1));
                                        }
                                    }
                                    return;
                                }
                                KeyCode::Digit4 => {
                                    if let (ActiveSession::Lighting(scene), Some(fps)) =
                                        (&mut self.session, self.hud.fps_mut())
                                    {
                                        if let Some(name) = fps.select_weapon(
                                            fps::FpsWeaponKind::TacticalKnife,
                                            scene,
                                            &mut self.runtime,
                                            &mut self.audio,
                                        ) {
                                            self.hud.toast = Some((format!("WEAPON: {name}"), 1.1));
                                        }
                                    }
                                    return;
                                }
                                KeyCode::Digit5 | KeyCode::KeyH => {
                                    let mut pending = None;
                                    if let (ActiveSession::Lighting(scene), Some(fps)) =
                                        (&self.session, self.hud.fps_mut())
                                    {
                                        let cam = scene.camera().clone();
                                        pending = fps.throw_grenade(&cam, &mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyG => {
                                    let mut pending = None;
                                    if let (ActiveSession::Lighting(scene), Some(fps)) =
                                        (&mut self.session, self.hud.fps_mut())
                                    {
                                        let cam = scene.camera().clone();
                                        pending = fps.drop_current_weapon(
                                            &cam,
                                            scene,
                                            &mut self.runtime,
                                            &mut self.audio,
                                        );
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyF => {
                                    let mut pending = None;
                                    if let (ActiveSession::Lighting(scene), Some(fps)) =
                                        (&mut self.session, self.hud.fps_mut())
                                    {
                                        if fps.nearest_pickup_index(2.85).is_some() {
                                            let cam = scene.camera().clone();
                                            pending = fps.pickup_nearest_weapon(
                                                &cam,
                                                scene,
                                                &mut self.runtime,
                                                &mut self.audio,
                                            );
                                        } else {
                                            pending = fps.toggle_wall_hug();
                                        }
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyV => {
                                    if let (ActiveSession::Lighting(scene), Some(fps)) =
                                        (&mut self.session, self.hud.fps_mut())
                                    {
                                        self.hud.toast = Some(fps.toggle_third_person(scene));
                                    }
                                    return;
                                }
                                KeyCode::KeyX => {
                                    if let Some(fps) = self.hud.fps_mut() {
                                        self.hud.toast = Some(fps.trigger_turn_180());
                                    }
                                    return;
                                }
                                KeyCode::KeyT => {
                                    if let (ActiveSession::Lighting(scene), Some(fps)) =
                                        (&mut self.session, self.hud.fps_mut())
                                    {
                                        if let Some(name) =
                                            fps.quick_switch(scene, &mut self.runtime, &mut self.audio)
                                        {
                                            self.hud.toast = Some((format!("WEAPON: {name}"), 1.1));
                                        }
                                    }
                                    return;
                                }
                                KeyCode::BracketLeft => {
                                    if let Some(fps) = self.hud.fps_mut() {
                                        self.hud.toast = Some(fps.adjust_sensitivity(-0.15));
                                    }
                                    return;
                                }
                                KeyCode::BracketRight => {
                                    if let Some(fps) = self.hud.fps_mut() {
                                        self.hud.toast = Some(fps.adjust_sensitivity(0.15));
                                    }
                                    return;
                                }
                                KeyCode::KeyI => {
                                    if let Some(fps) = self.hud.fps_mut() {
                                        self.hud.toast = Some(fps.toggle_invert_y());
                                    }
                                    return;
                                }
                                KeyCode::KeyN => {
                                    if self.hud.fps().is_some_and(|f| f.victory || f.manifest.practice_range)
                                        && self.launch_cfg.active_stage + 1 < self.launch_cfg.stages.len()
                                    {
                                        self.switch_stage(self.launch_cfg.active_stage + 1);
                                        return;
                                    }
                                }
                                KeyCode::F5 => {
                                    if let ActiveSession::Lighting(scene) = &mut self.session {
                                        scene.reset_tactical_overrides();
                                        let _ = scene.send(&mut self.runtime, "Restart");
                                        if scene.reset_elapsed(&mut self.runtime).is_ok() {
                                            self.hud.reset_run();
                                            self.last_projectile = None;
                                            if let Some(pointer) = &mut self.interaction {
                                                pointer.held.clear();
                                            }
                                        }
                                    }
                                    return;
                                }
                                KeyCode::KeyR => {
                                    let finished = self
                                        .hud
                                        .fps()
                                        .is_some_and(|f| f.victory || f.defeated);
                                    if finished {
                                        if let ActiveSession::Lighting(scene) = &mut self.session {
                                            scene.reset_tactical_overrides();
                                            let _ = scene.send(&mut self.runtime, "Restart");
                                            if scene.reset_elapsed(&mut self.runtime).is_ok() {
                                                self.hud.reset_run();
                                                self.last_projectile = None;
                                                if let Some(pointer) = &mut self.interaction {
                                                    pointer.held.clear();
                                                }
                                            }
                                        }
                                    } else if let (ActiveSession::Lighting(scene), Some(fps)) =
                                        (&mut self.session, self.hud.fps_mut())
                                    {
                                        if fps.start_reload(Some(scene), &mut self.audio) {
                                            self.hud.toast = Some(("RELOADING...".to_owned(), 1.0));
                                        }
                                    }
                                    return;
                                }
                                _ => {}
                            }
                        }
                        if code == KeyCode::Tab {
                            if let Some(fps) = self.hud.fps_mut() {
                                fps.scoreboard_open = event.state == ElementState::Pressed;
                            }
                            return;
                        }
                        if matches!(
                            code,
                            KeyCode::ShiftLeft
                                | KeyCode::ShiftRight
                                | KeyCode::ControlLeft
                                | KeyCode::ControlRight
                                | KeyCode::KeyC
                                | KeyCode::KeyQ
                                | KeyCode::KeyE
                        ) {
                            if let Some(pointer) = &mut self.interaction {
                                if event.state == ElementState::Pressed {
                                    pointer.held.insert(code);
                                } else {
                                    pointer.held.remove(&code);
                                }
                            }
                            return;
                        }
                    } else if self.hud.is_action() {
                        if event.state == ElementState::Pressed && !event.repeat {
                            match code {
                                KeyCode::Escape => {
                                    if self.interaction.as_ref().is_some_and(|p| p.input.pointer_locked) {
                                        self.release_pointer();
                                        self.hud.toast = Some((
                                            "MOUSE RELEASED — CLICK TO AIM / ESC AGAIN TO QUIT".to_owned(),
                                            1.8,
                                        ));
                                        return;
                                    }
                                    let _ = self.session.close(&mut self.runtime);
                                    event_loop.exit();
                                    return;
                                }
                                KeyCode::KeyP => {
                                    self.hud.status = match self.hud.status {
                                        PlayStatus::Playing => {
                                            if let Some(pointer) = &mut self.interaction {
                                                pointer.held.clear();
                                                pointer.dragging = false;
                                            }
                                            self.hud.toast = Some(("PAUSED".to_owned(), 1.0));
                                            PlayStatus::Paused
                                        }
                                        PlayStatus::Paused => {
                                            self.hud.toast = Some(("RESUMED!".to_owned(), 0.9));
                                            PlayStatus::Playing
                                        }
                                        PlayStatus::GameOver => PlayStatus::GameOver,
                                    };
                                    return;
                                }
                                KeyCode::F1 => {
                                    if self.launch_cfg.stages.len() > 1 {
                                        self.switch_stage(0);
                                        return;
                                    }
                                }
                                KeyCode::F2 => {
                                    if self.launch_cfg.stages.len() > 1 {
                                        self.switch_stage(1);
                                        return;
                                    }
                                }
                                KeyCode::F3 => {
                                    if self.launch_cfg.stages.len() > 2 {
                                        self.switch_stage(2);
                                        return;
                                    }
                                }
                                KeyCode::F4 => {
                                    if self.launch_cfg.stages.len() > 3 {
                                        self.switch_stage(3);
                                        return;
                                    }
                                }
                                KeyCode::Digit1 => {
                                    if let Some(act) = self.hud.action_mut() {
                                        self.hud.toast = Some(act.select_spell(
                                            action::ActionSpellKind::QiBolt,
                                            &mut self.audio,
                                        ));
                                    }
                                    return;
                                }
                                KeyCode::Digit2 => {
                                    if let Some(act) = self.hud.action_mut() {
                                        self.hud.toast = Some(act.select_spell(
                                            action::ActionSpellKind::HomingBarrage,
                                            &mut self.audio,
                                        ));
                                    }
                                    return;
                                }
                                KeyCode::Digit3 => {
                                    if let Some(act) = self.hud.action_mut() {
                                        self.hud.toast = Some(act.select_spell(
                                            action::ActionSpellKind::SkybreakerLance,
                                            &mut self.audio,
                                        ));
                                    }
                                    return;
                                }
                                KeyCode::KeyF => {
                                    let mut pending = None;
                                    if let Some(act) = self.hud.action_mut() {
                                        pending = act.toggle_flight(&mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::Tab => {
                                    let mut pending = None;
                                    if let (ActiveSession::Lighting(scene), Some(act)) =
                                        (&self.session, self.hud.action_mut())
                                    {
                                        let cam = scene.camera().clone();
                                        pending = act.toggle_lock_on(&cam, &mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyE => {
                                    let mut pending = None;
                                    if let (ActiveSession::Lighting(scene), Some(act)) =
                                        (&self.session, self.hud.action_mut())
                                    {
                                        let cam = scene.camera().clone();
                                        pending = act.cast_spell(&cam, &mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyQ => {
                                    let mut pending = None;
                                    if let Some(act) = self.hud.action_mut() {
                                        pending = act.spirit_dash(&mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::BracketLeft => {
                                    if let Some(act) = self.hud.action_mut() {
                                        self.hud.toast = Some(act.adjust_sensitivity(-0.15));
                                    }
                                    return;
                                }
                                KeyCode::BracketRight => {
                                    if let Some(act) = self.hud.action_mut() {
                                        self.hud.toast = Some(act.adjust_sensitivity(0.15));
                                    }
                                    return;
                                }
                                KeyCode::KeyI => {
                                    if let Some(act) = self.hud.action_mut() {
                                        self.hud.toast = Some(act.toggle_invert_y());
                                    }
                                    return;
                                }
                                KeyCode::KeyN => {
                                    if self.hud.action().is_some_and(|a| a.victory || a.manifest.sandbox_mode)
                                        && self.launch_cfg.active_stage + 1 < self.launch_cfg.stages.len()
                                    {
                                        self.switch_stage(self.launch_cfg.active_stage + 1);
                                        return;
                                    }
                                }
                                KeyCode::KeyR | KeyCode::F5 => {
                                    if let ActiveSession::Lighting(scene) = &mut self.session {
                                        scene.set_camera_fov_override(None);
                                        scene.set_camera_ots_offset(Vec3::ZERO);
                                        scene.set_camera_distance_override(None);
                                        scene.set_camera_terrain_clearance(0.0);
                                        if scene.reset_elapsed(&mut self.runtime).is_ok() {
                                            self.hud.reset_run();
                                            if let Some(pointer) = &mut self.interaction {
                                                pointer.held.clear();
                                            }
                                        }
                                    }
                                    return;
                                }
                                _ => {}
                            }
                        }
                        if matches!(
                            code,
                            KeyCode::KeyW
                                | KeyCode::KeyA
                                | KeyCode::KeyS
                                | KeyCode::KeyD
                                | KeyCode::ArrowUp
                                | KeyCode::ArrowDown
                                | KeyCode::ArrowLeft
                                | KeyCode::ArrowRight
                                | KeyCode::ShiftLeft
                                | KeyCode::ShiftRight
                                | KeyCode::ControlLeft
                                | KeyCode::ControlRight
                                | KeyCode::KeyC
                                | KeyCode::Space
                        ) {
                            if let Some(pointer) = &mut self.interaction {
                                if event.state == ElementState::Pressed {
                                    pointer.held.insert(code);
                                    if code == KeyCode::Space && !event.repeat {
                                        pointer.jump_pending = true;
                                    }
                                } else {
                                    pointer.held.remove(&code);
                                }
                            }
                            return;
                        }
                    } else if self.hud.is_voxel() {
                        if event.state == ElementState::Pressed && !event.repeat {
                            match code {
                                KeyCode::Escape => {
                                    let _ = self.session.close(&mut self.runtime);
                                    event_loop.exit();
                                    return;
                                }
                                KeyCode::KeyP => {
                                    self.hud.status = match self.hud.status {
                                        PlayStatus::Playing => {
                                            if let Some(pointer) = &mut self.interaction {
                                                pointer.held.clear();
                                                pointer.dragging = false;
                                            }
                                            self.hud.toast = Some(("PAUSED".to_owned(), 1.0));
                                            PlayStatus::Paused
                                        }
                                        PlayStatus::Paused => {
                                            self.hud.toast = Some(("RESUMED!".to_owned(), 0.9));
                                            PlayStatus::Playing
                                        }
                                        PlayStatus::GameOver => PlayStatus::GameOver,
                                    };
                                    return;
                                }
                                KeyCode::F1 => {
                                    if self.launch_cfg.stages.len() > 1 {
                                        self.switch_stage(0);
                                        return;
                                    }
                                }
                                KeyCode::F2 => {
                                    if self.launch_cfg.stages.len() > 1 {
                                        self.switch_stage(1);
                                        return;
                                    }
                                }
                                KeyCode::F3 => {
                                    if self.launch_cfg.stages.len() > 2 {
                                        self.switch_stage(2);
                                        return;
                                    }
                                }
                                KeyCode::F4 => {
                                    if self.launch_cfg.stages.len() > 3 {
                                        self.switch_stage(3);
                                        return;
                                    }
                                }
                                KeyCode::Digit1
                                | KeyCode::Digit2
                                | KeyCode::Digit3
                                | KeyCode::Digit4
                                | KeyCode::Digit5 => {
                                    let slot = match code {
                                        KeyCode::Digit1 => 1,
                                        KeyCode::Digit2 => 2,
                                        KeyCode::Digit3 => 3,
                                        KeyCode::Digit4 => 4,
                                        _ => 5,
                                    };
                                    let mut pending = None;
                                    if let Some(vox) = self.hud.voxel_mut() {
                                        pending = vox.select_block(slot, &mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyF => {
                                    let mut pending = None;
                                    if let (ActiveSession::Lighting(scene), Some(vox)) =
                                        (&mut self.session, self.hud.voxel_mut())
                                    {
                                        pending = vox.place_voxel(scene, &mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyT => {
                                    let mut pending = None;
                                    if let Some(vox) = self.hud.voxel_mut() {
                                        pending = vox.toggle_day_night(&mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyN => {
                                    if self.hud.voxel().is_some_and(|v| v.victory)
                                        && self.launch_cfg.active_stage + 1 < self.launch_cfg.stages.len()
                                    {
                                        self.switch_stage(self.launch_cfg.active_stage + 1);
                                        return;
                                    }
                                }
                                KeyCode::KeyR | KeyCode::F5 => {
                                    if let ActiveSession::Lighting(scene) = &mut self.session {
                                        if scene.reset_elapsed(&mut self.runtime).is_ok() {
                                            self.hud.reset_run();
                                            if let Some(pointer) = &mut self.interaction {
                                                pointer.held.clear();
                                            }
                                        }
                                    }
                                    return;
                                }
                                _ => {}
                            }
                        }
                        if matches!(
                            code,
                            KeyCode::KeyW
                                | KeyCode::KeyA
                                | KeyCode::KeyS
                                | KeyCode::KeyD
                                | KeyCode::KeyQ
                                | KeyCode::KeyE
                                | KeyCode::ArrowUp
                                | KeyCode::ArrowDown
                                | KeyCode::ArrowLeft
                                | KeyCode::ArrowRight
                        ) {
                            if let Some(pointer) = &mut self.interaction {
                                if event.state == ElementState::Pressed {
                                    pointer.held.insert(code);
                                } else {
                                    pointer.held.remove(&code);
                                }
                            }
                            return;
                        }
                    } else if self.hud.is_museum() {
                        if event.state == ElementState::Pressed && !event.repeat {
                            match code {
                                KeyCode::Escape => {
                                    let _ = self.session.close(&mut self.runtime);
                                    event_loop.exit();
                                    return;
                                }
                                KeyCode::KeyP => {
                                    self.hud.status = match self.hud.status {
                                        PlayStatus::Playing => {
                                            if let Some(pointer) = &mut self.interaction {
                                                pointer.held.clear();
                                                pointer.dragging = false;
                                            }
                                            self.hud.toast = Some(("PAUSED".to_owned(), 1.0));
                                            PlayStatus::Paused
                                        }
                                        PlayStatus::Paused => {
                                            self.hud.toast = Some(("RESUMED!".to_owned(), 0.9));
                                            PlayStatus::Playing
                                        }
                                        PlayStatus::GameOver => PlayStatus::GameOver,
                                    };
                                    return;
                                }
                                KeyCode::F1 => {
                                    if self.launch_cfg.stages.len() > 1 {
                                        self.switch_stage(0);
                                        return;
                                    }
                                }
                                KeyCode::F2 => {
                                    if self.launch_cfg.stages.len() > 1 {
                                        self.switch_stage(1);
                                        return;
                                    }
                                }
                                KeyCode::F3 => {
                                    if self.launch_cfg.stages.len() > 2 {
                                        self.switch_stage(2);
                                        return;
                                    }
                                }
                                KeyCode::F4 => {
                                    if self.launch_cfg.stages.len() > 3 {
                                        self.switch_stage(3);
                                        return;
                                    }
                                }
                                KeyCode::Digit1 | KeyCode::Digit2 | KeyCode::Digit3 => {
                                    let idx = match code {
                                        KeyCode::Digit1 => 0,
                                        KeyCode::Digit2 => 1,
                                        _ => 2,
                                    };
                                    let mut pending = None;
                                    if let Some(mus) = self.hud.museum_mut() {
                                        pending = mus.focus_exhibit(idx, &mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::Space | KeyCode::KeyE => {
                                    let mut pending = None;
                                    if let Some(mus) = self.hud.museum_mut() {
                                        pending = mus.inspect_nearest(&mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyZ | KeyCode::Minus => {
                                    let mut pending = None;
                                    if let (ActiveSession::Lighting(scene), Some(mus)) =
                                        (&mut self.session, self.hud.museum_mut())
                                    {
                                        pending = mus.adjust_splat_scale(-0.15, scene, &mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyX | KeyCode::Equal => {
                                    let mut pending = None;
                                    if let (ActiveSession::Lighting(scene), Some(mus)) =
                                        (&mut self.session, self.hud.museum_mut())
                                    {
                                        pending = mus.adjust_splat_scale(0.15, scene, &mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyC => {
                                    let mut pending = None;
                                    if let (ActiveSession::Lighting(scene), Some(mus)) =
                                        (&mut self.session, self.hud.museum_mut())
                                    {
                                        pending = mus.adjust_opacity(-0.12, scene, &mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyV => {
                                    let mut pending = None;
                                    if let (ActiveSession::Lighting(scene), Some(mus)) =
                                        (&mut self.session, self.hud.museum_mut())
                                    {
                                        pending = mus.adjust_opacity(0.12, scene, &mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyM => {
                                    let mut pending = None;
                                    if let (ActiveSession::Lighting(scene), Some(mus)) =
                                        (&mut self.session, self.hud.museum_mut())
                                    {
                                        pending = mus.toggle_sort_mode(scene, &mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyG => {
                                    let mut pending = None;
                                    if let (ActiveSession::Lighting(scene), Some(mus)) =
                                        (&mut self.session, self.hud.museum_mut())
                                    {
                                        pending = mus.toggle_depth_test(scene, &mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyT => {
                                    let mut pending = None;
                                    if let Some(mus) = self.hud.museum_mut() {
                                        pending = mus.toggle_lighting(&mut self.audio);
                                    }
                                    if let Some(t) = pending {
                                        self.hud.toast = Some(t);
                                    }
                                    return;
                                }
                                KeyCode::KeyN => {
                                    if self.hud.museum().is_some_and(|m| m.victory)
                                        && self.launch_cfg.active_stage + 1 < self.launch_cfg.stages.len()
                                    {
                                        self.switch_stage(self.launch_cfg.active_stage + 1);
                                        return;
                                    }
                                }
                                KeyCode::KeyR | KeyCode::F5 => {
                                    if let ActiveSession::Lighting(scene) = &mut self.session {
                                        if scene.reset_elapsed(&mut self.runtime).is_ok() {
                                            self.hud.reset_run();
                                            if let Some(pointer) = &mut self.interaction {
                                                pointer.held.clear();
                                            }
                                        }
                                    }
                                    return;
                                }
                                _ => {}
                            }
                        }
                        if matches!(
                            code,
                            KeyCode::KeyW
                                | KeyCode::KeyA
                                | KeyCode::KeyS
                                | KeyCode::KeyD
                                | KeyCode::ArrowUp
                                | KeyCode::ArrowDown
                                | KeyCode::ArrowLeft
                                | KeyCode::ArrowRight
                        ) {
                            if let Some(pointer) = &mut self.interaction {
                                if event.state == ElementState::Pressed {
                                    pointer.held.insert(code);
                                } else {
                                    pointer.held.remove(&code);
                                }
                            }
                            return;
                        }
                    }
                    if let Some(pointer) = &mut self.interaction {
                        if let Some(viewer) = &mut self.viewer {
                            if event.state == ElementState::Pressed {
                                if code == KeyCode::Escape {
                                    event_loop.exit();
                                    return;
                                }
                                pointer.held.insert(code);
                                if !event.repeat {
                                    viewer.press(code);
                                }
                            } else {
                                pointer.held.remove(&code);
                            }
                            return;
                        }
                        if code == KeyCode::Escape && pointer.input.pointer_locked {
                            self.release_pointer();
                            if self.hud.is_fps() {
                                self.hud.toast = Some((
                                    "MOUSE RELEASED — CLICK TO AIM / ESC AGAIN TO QUIT".to_owned(),
                                    1.8,
                                ));
                            }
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
        if !self.window_focused {
            return;
        }
        if let DeviceEvent::MouseMotion { delta } = event {
            let is_fps_or_action = self.hud.is_fps() || self.hud.is_action();
            let base_scale = if is_fps_or_action { RAW_MOUSE_BASE_SCALE } else { 1.0 };
            let (sens_mult, invert_y, is_playing) = if let Some(fps) = self.hud.fps() {
                (
                    fps.effective_mouse_sens_mult(),
                    fps.invert_y,
                    self.hud.status == PlayStatus::Playing,
                )
            } else if let Some(act) = self.hud.action() {
                (
                    act.effective_mouse_sens_mult(),
                    act.invert_y,
                    self.hud.status == PlayStatus::Playing,
                )
            } else {
                (1.0, false, true)
            };
            let is_locked = self
                .interaction
                .as_ref()
                .is_some_and(|p| p.input.pointer_locked);
            if !is_locked {
                return;
            }
            let prev_mode = self.raw_mouse_mode;
            let motion = process_raw_mouse_motion(
                &mut self.raw_mouse_mode,
                &mut self.raw_relative_streak,
                delta,
                sens_mult,
                invert_y,
                base_scale,
            );
            if prev_mode != self.raw_mouse_mode {
                if mouse_debug_enabled() {
                    eprintln!(
                        "[age-mouse] raw_mode {:?} -> {:?} delta={delta:?}",
                        prev_mode, self.raw_mouse_mode
                    );
                }
                if self.raw_mouse_mode == RawMouseMode::RelativeConfirmed {
                    if let Some(window) = &self.window {
                        let size = window.inner_size();
                        let center = Vec2::new((size.width / 2) as f32, (size.height / 2) as f32);
                        let _ = window.set_cursor_position(winit::dpi::PhysicalPosition::new(
                            center.x as f64,
                            center.y as f64,
                        ));
                        let _ = window.set_cursor_grab(CursorGrabMode::Locked);
                        window.set_cursor_visible(false);
                    }
                } else if self.raw_mouse_mode == RawMouseMode::AbsoluteRejected {
                    if let Some(window) = &self.window {
                        let _ = window.set_cursor_grab(CursorGrabMode::None);
                        window.set_cursor_visible(false);
                    }
                    if let Some(pointer) = &mut self.interaction {
                        pointer.cursor = None;
                        pointer.ignore_warp_pos = None;
                        pointer.last_raw_motion_at = None;
                    }
                }
            }
            let Some(pointer) = &mut self.interaction else { return; };
            let now = Instant::now();
            if motion != Vec2::ZERO {
                pointer.last_raw_motion_at = Some(now);
            }
            if pointer.lock_grace_until.is_some_and(|t| now < t) {
                return;
            }
            if is_playing && motion != Vec2::ZERO {
                pointer.input.look += motion;
            }
            if !is_fps_or_action {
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
        // Asset data is loaded by World, never compiled as an Auto script module.
        if path.is_file()
            && path.extension().and_then(|ext| ext.to_str()) == Some("at")
            && !path.file_name().and_then(|name| name.to_str()).is_some_and(agp::asset3d::atom::is_recipe)
        {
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
        "wave3" => Ok(SceneProfile::Wave3),
        other => Err(format!("unknown profile `{other}` (expected postfx|lighting-env|instancing|interaction-camera|physics|particles-skinning|wave2|wave3)")),
    }
}

fn parse_hud_choice(raw: &str) -> Result<HudChoice, String> {
    match raw {
        "auto" => Ok(HudChoice::Auto),
        "none" => Ok(HudChoice::None),
        "tunnel" | "neon-tunnel-runner" => Ok(HudChoice::Tunnel),
        "rally" => Ok(HudChoice::Rally),
        "fps" => Ok(HudChoice::Fps),
        "action" => Ok(HudChoice::Action),
        "voxel" => Ok(HudChoice::Voxel),
        "museum" => Ok(HudChoice::Museum),
        other => Err(format!("unknown hud `{other}` (expected auto|none|tunnel|rally|fps|action|voxel|museum)")),
    }
}

fn stage_summaries(stages: &[RallyStageEntry], records: &RecordsStore) -> Vec<StageSummary> {
    stages
        .iter()
        .map(|st| {
            let rec = records.stage_record(&st.id);
            StageSummary {
                name: st.name.clone(),
                biome: st.biome.clone(),
                difficulty: st.difficulty.clone(),
                field_size: st.rally.as_ref().and_then(|r| r.field_size).unwrap_or(4),
                total_laps: st.rally.as_ref().map_or(3, |r| r.total_laps),
                best_time: rec.and_then(|r| r.best_total_time),
                best_place: rec.and_then(|r| r.best_place),
            }
        })
        .collect()
}

fn build_garage_hud_kind(cfg: &LaunchConfig, records: &RecordsStore) -> GameHudKind {
    let turntable_speed = cfg.garage.as_ref().map_or(0.45, |g| g.turntable_speed);
    GameHudKind::Garage(Box::new(GarageHudState::new(
        cfg.cars.clone(),
        stage_summaries(&cfg.stages, records),
        cfg.selected_car.as_deref(),
        cfg.active_stage,
        cfg.difficulty,
        cfg.steer_sens,
        turntable_speed,
    )))
}

fn should_start_in_garage(
    has_garage: bool,
    has_cars: bool,
    force_garage: bool,
    has_stage_arg: bool,
    smoke_frames: Option<u32>,
    any_rally_smoke: bool,
    any_garage_smoke: bool,
) -> Result<bool, String> {
    if force_garage || any_garage_smoke {
        if !has_garage || !has_cars {
            return Err(
                "garage mode requires `garage` and non-empty `cars` in game.json".into(),
            );
        }
        return Ok(true);
    }
    if has_stage_arg || any_rally_smoke || smoke_frames.is_some() {
        return Ok(false);
    }
    Ok(has_garage && has_cars)
}

fn build_hud_kind(cfg: &LaunchConfig, records: &RecordsStore) -> GameHudKind {
    if cfg.start_in_garage {
        return build_garage_hud_kind(cfg, records);
    }
    let make_rally = || {
        let chosen_car = selected_car_entry(&cfg.cars, cfg.selected_car.as_deref());
        let mut r = RallyHudState::from_manifest_with_race(
            cfg.rally.as_ref(),
            &cfg.drivers,
            &cfg.cars,
            chosen_car,
            cfg.seed,
            cfg.grid_slot,
            cfg.difficulty,
        );
        r.steer_sens = cfg.steer_sens;
        r.camera_mode = cfg.camera_mode;
        r.has_garage = cfg.garage.is_some();
        if let Some(stage) = cfg.stages.get(cfg.active_stage) {
            r.set_stage_meta(
                cfg.active_stage,
                cfg.stages.len(),
                &stage.name,
                &stage.difficulty,
            );
            r.set_stage_biome(&stage.biome);
        }
        GameHudKind::Rally(Box::new(r))
    };
    let make_fps = || {
        let mut f = FpsHudState::from_manifest(cfg.fps.as_ref());
        if let Some(stage) = cfg.stages.get(cfg.active_stage) {
            f.set_stage_meta(
                cfg.active_stage,
                cfg.stages.len(),
                &stage.name,
                &stage.difficulty,
            );
        }
        GameHudKind::Fps(Box::new(f))
    };
    let make_action = || {
        let mut a = ActionHudState::from_manifest(cfg.action.as_ref());
        if let Some(stage) = cfg.stages.get(cfg.active_stage) {
            a.set_stage_meta(
                cfg.active_stage,
                cfg.stages.len(),
                &stage.name,
                &stage.difficulty,
            );
        }
        GameHudKind::Action(Box::new(a))
    };
    let make_voxel = || {
        let mut v = VoxelHudState::from_manifest(cfg.voxel.as_ref());
        if let Some(stage) = cfg.stages.get(cfg.active_stage) {
            v.set_stage_meta(
                cfg.active_stage,
                cfg.stages.len(),
                &stage.name,
                &stage.difficulty,
            );
        }
        GameHudKind::Voxel(Box::new(v))
    };
    let make_museum = || {
        let mut m = MuseumHudState::from_manifest(cfg.museum.as_ref());
        if let Some(stage) = cfg.stages.get(cfg.active_stage) {
            m.set_stage_meta(
                cfg.active_stage,
                cfg.stages.len(),
                &stage.name,
                &stage.difficulty,
            );
        }
        GameHudKind::Museum(Box::new(m))
    };
    match cfg.hud_choice {
        HudChoice::Rally => make_rally(),
        HudChoice::Fps => make_fps(),
        HudChoice::Action => make_action(),
        HudChoice::Voxel => make_voxel(),
        HudChoice::Museum => make_museum(),
        HudChoice::Tunnel => GameHudKind::LegacyTunnel,
        HudChoice::None => {
            if cfg.game_mode {
                GameHudKind::LegacyTunnel
            } else {
                GameHudKind::Standard
            }
        }
        HudChoice::Auto => {
            if cfg.rally.is_some() {
                make_rally()
            } else if cfg.fps.is_some() {
                make_fps()
            } else if cfg.action.is_some() {
                make_action()
            } else if cfg.voxel.is_some() {
                make_voxel()
            } else if cfg.museum.is_some() {
                make_museum()
            } else if cfg.game_mode {
                GameHudKind::LegacyTunnel
            } else {
                GameHudKind::Standard
            }
        }
    }
}

fn record_rally_finish(
    hud: &mut HudState,
    cfg: &LaunchConfig,
    records: &mut RecordsStore,
    save_disk: bool,
) {
    let Some(rally) = hud.rally_mut() else {
        return;
    };
    if !rally.finished || rally.record_saved {
        return;
    }
    rally.record_saved = true;
    let stage_id = cfg
        .stages
        .get(rally.stage_index)
        .map_or(rally.stage_name.as_str(), |s| s.id.as_str());
    let car_id = rally.car_id.as_deref().unwrap_or("");
    let is_new = records.record_finish(
        stage_id,
        car_id,
        rally.total_time,
        rally.best_lap,
        rally.place,
        rally.skill_chain.total_score(),
    );
    rally.new_track_record = is_new;
    if save_disk {
        records.save_best_effort();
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

fn discover_in_dir(dir: &Path) -> Result<Option<(PathBuf, Option<PathBuf>, Option<GameManifest>)>, String> {
    let manifest_path = dir.join("game.json");
    if manifest_path.is_file() {
        let raw = fs::read_to_string(&manifest_path)
            .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
        let manifest: GameManifest = serde_json::from_str(&raw)
            .map_err(|e| format!("{}: invalid game.json: {e}", manifest_path.display()))?;
        let rel = manifest.project.as_deref().unwrap_or("src");
        let project = dir.join(rel);
        return Ok(Some((project, Some(dir.to_path_buf()), Some(manifest))));
    }
    if dir.join("src").join("main.at").is_file() {
        return Ok(Some((dir.join("src"), None, None)));
    }
    if dir.join("main.at").is_file() {
        return Ok(Some((dir.to_path_buf(), None, None)));
    }
    Ok(None)
}

fn discover_default_launch() -> Result<Option<(PathBuf, Option<PathBuf>, Option<GameManifest>)>, String> {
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

fn parse_stage_index(stages: &[RallyStageEntry], raw: &str) -> Result<usize, String> {
    if stages.is_empty() {
        return Err("--stage supplied but game.json defines no stages".into());
    }
    if let Ok(num) = raw.parse::<usize>() {
        if num >= 1 && num <= stages.len() {
            return Ok(num - 1);
        }
    }
    if let Some(pos) = stages.iter().position(|s| s.id.eq_ignore_ascii_case(raw)) {
        return Ok(pos);
    }
    Err(format!("unknown stage `{raw}` (expected 1..={})", stages.len()))
}

fn parse_args() -> Result<LaunchConfig, String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let usage = "usage: age-3d-window [project-directory] [--postfx|--lighting-env|--instancing|--interaction-camera|--physics|--particles-skinning|--wave2|--wave3] [--backend av|ac|a2r] [--ac-load DIR|--a2r-load DIR] [--size WxH] [--title TITLE] [--game auto|neon-tunnel-runner|none] [--garage] [--stage 1..7|ID] [--car ID] [--steer-sens low|medium|high] [--camera chase|far|hood|cinematic] [--seed N] [--grid-slot N] [--difficulty easy|normal|hard] [--smoke-frames N --smoke-out PATH] [--smoke-hit] [--smoke-rally-drive] [--smoke-rally-autopilot] [--smoke-garage] [--smoke-garage-cycle] [--smoke-flow] [--smoke-fps-autopilot] [--smoke-action-autopilot]";

    let has_explicit_project = args
        .first()
        .and_then(|s| s.to_str())
        .is_some_and(|s| !s.starts_with("--"));

    let (mut project, mut manifest_root, manifest, rest): (
        PathBuf,
        Option<PathBuf>,
        Option<GameManifest>,
        &[std::ffi::OsString],
    ) = if has_explicit_project {
        let explicit = PathBuf::from(&args[0]);
        if let Some((proj, root, mf)) = discover_in_dir(&explicit)? {
            (proj, root, mf, &args[1..])
        } else {
            (explicit, None, None, &args[1..])
        }
    } else {
        let Some((proj, root, mf)) = discover_default_launch()? else {
            return Err(usage.into());
        };
        (proj, root, mf, &args[..])
    };

    let mut profile = SceneProfile::PostFx;
    let mut backend = None;
    let mut ac_load: Option<PathBuf> = None;
    let mut a2r_load: Option<PathBuf> = None;
    let mut width = DEFAULT_WIDTH;
    let mut height = DEFAULT_HEIGHT;
    let mut title: Option<String> = None;
    let mut game_choice = GameModeChoice::Auto;
    let mut hud_choice = HudChoice::Auto;
    let mut rally = None;
    let mut fps = None;
    let mut action = None;
    let mut voxel = None;
    let mut museum = None;
    let mut stages: Vec<RallyStageEntry> = Vec::new();
    let mut drivers: Vec<DriverEntry> = Vec::new();
    let mut cars: Vec<CarEntry> = Vec::new();
    let mut default_car: Option<String> = None;
    let mut garage: Option<GarageManifest> = None;
    let mut force_garage = false;
    let mut car_arg: Option<String> = None;
    let mut active_stage = 0usize;
    let mut stage_arg: Option<String> = None;
    let mut steer_sens = SteeringSensitivity::Medium;
    let mut camera_mode = RallyCameraMode::Chase;
    let mut seed: Option<u64> = None;
    let mut grid_slot: Option<usize> = None;
    let mut difficulty = agp::gameplay3d::racing::Difficulty::Normal;
    let mut projectile = None;
    let mut audio = None;
    let mut smoke_frames: Option<u32> = None;
    let mut smoke_out: Option<PathBuf> = None;
    let mut smoke_hit = false;
    let mut smoke_rally_drive = false;
    let mut smoke_rally_autopilot = false;
    let mut smoke_fps_autopilot = false;
    let mut smoke_action_autopilot = false;
    let mut smoke_voxel_autopilot = false;
    let mut smoke_museum_autopilot = false;
    let mut smoke_garage = false;
    let mut smoke_garage_cycle = false;
    let mut smoke_flow = false;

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
        if let Some(h) = &mf.hud {
            hud_choice = parse_hud_choice(h)?;
        }
        rally = mf.rally;
        fps = mf.fps;
        action = mf.action;
        voxel = mf.voxel;
        museum = mf.museum;
        if let Some(list) = mf.stages {
            stages = list;
        }
        drivers = mf.drivers;
        cars = mf.cars;
        default_car = mf.default_car;
        garage = mf.garage;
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
            "--wave3" => profile = SceneProfile::Wave3,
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
            "--garage" => {
                force_garage = true;
            }
            "--stage" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                stage_arg = Some(val.to_owned());
            }
            "--car" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                car_arg = Some(val.to_owned());
            }
            "--steer-sens" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                steer_sens = SteeringSensitivity::parse(val)?;
            }
            "--camera" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                camera_mode = RallyCameraMode::parse(val)?;
            }
            "--seed" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                seed = Some(val.parse::<u64>().map_err(|_| "invalid --seed")?);
            }
            "--grid-slot" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                let one_based = val.parse::<usize>().map_err(|_| "invalid --grid-slot")?;
                if one_based == 0 {
                    return Err("--grid-slot must be >= 1".into());
                }
                grid_slot = Some(one_based - 1);
            }
            "--difficulty" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                difficulty = val.parse()?;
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
            "--smoke-rally-drive" => {
                smoke_rally_drive = true;
            }
            "--smoke-rally-autopilot" => {
                smoke_rally_autopilot = true;
            }
            "--smoke-fps-autopilot" => {
                smoke_fps_autopilot = true;
            }
            "--smoke-action-autopilot" => {
                smoke_action_autopilot = true;
            }
            "--smoke-voxel-autopilot" => {
                smoke_voxel_autopilot = true;
            }
            "--smoke-museum-autopilot" => {
                smoke_museum_autopilot = true;
            }
            "--smoke-garage" => {
                smoke_garage = true;
            }
            "--smoke-garage-cycle" => {
                smoke_garage_cycle = true;
            }
            "--smoke-flow" => {
                smoke_flow = true;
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

    let start_in_garage = should_start_in_garage(
        garage.is_some(),
        !cars.is_empty(),
        force_garage,
        stage_arg.is_some(),
        smoke_frames,
        smoke_rally_drive || smoke_rally_autopilot,
        smoke_garage || smoke_garage_cycle || smoke_flow,
    )?;

    if let Some(raw_stage) = &stage_arg {
        active_stage = parse_stage_index(&stages, raw_stage)?;
    }
    if let Some(stage) = stages.get(active_stage) {
        let root = manifest_root
            .clone()
            .or_else(|| project.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| project.clone());
        manifest_root = Some(root.clone());
        project = root.join(&stage.project);
        rally = stage.rally.clone();
        fps = stage.fps.clone();
        action = stage.action.clone();
        voxel = stage.voxel.clone();
        museum = stage.museum.clone();
    }
    if start_in_garage {
        if let Some(g) = &garage {
            let root = manifest_root
                .clone()
                .or_else(|| project.parent().map(Path::to_path_buf))
                .unwrap_or_else(|| project.clone());
            manifest_root = Some(root.clone());
            project = root.join(&g.project);
        }
    }

    let backend = backend.unwrap_or(if cfg!(windows) && !profile.uses_interaction() {
        BackendKind::Ac
    } else {
        BackendKind::Av
    });
    let game_mode = detect_neon_tunnel_runner(&project, game_choice);
    let base_title = title.unwrap_or_else(|| {
        if game_mode {
            "Neon Tunnel Runner - AGE 3D Live Game".to_owned()
        } else {
            "AGE 3D Live Window".to_owned()
        }
    });
    let title = if start_in_garage {
        format!("{base_title} — Garage Showroom")
    } else if let Some(stage) = stages.get(active_stage) {
        format!("{base_title} — {} ({})", stage.name, stage.difficulty)
    } else {
        base_title
    };

    let resolved_seed = match seed {
        Some(s) => s,
        None => {
            let s = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(1u64, |d| (d.as_nanos() as u64) | 1);
            if hud_choice == HudChoice::Rally || rally.is_some() {
                eprintln!("rally seed: {s}");
            }
            s
        }
    };

    for car in &cars {
        car.validate()?;
    }
    let selected_car = if let Some(req) = &car_arg {
        let Some(found) = cars.iter().find(|c| c.id.eq_ignore_ascii_case(req)) else {
            return Err(format!("unknown --car `{req}`"));
        };
        Some(found.id.clone())
    } else if let Some(def) = &default_car {
        let Some(found) = cars.iter().find(|c| c.id.eq_ignore_ascii_case(def)) else {
            return Err(format!("game.json: unknown default_car `{def}`"));
        };
        Some(found.id.clone())
    } else {
        cars.first().map(|c| c.id.clone())
    };

    Ok(LaunchConfig {
        project,
        manifest_root,
        profile,
        backend,
        ac_load,
        a2r_load,
        width,
        height,
        title,
        game_mode,
        hud_choice,
        rally,
        fps,
        action,
        voxel,
        museum,
        stages,
        drivers,
        cars,
        selected_car,
        garage,
        start_in_garage,
        active_stage,
        steer_sens,
        camera_mode,
        seed: resolved_seed,
        grid_slot,
        difficulty,
        projectile,
        audio,
        smoke_frames,
        smoke_out,
        smoke_hit,
        smoke_rally_drive,
        smoke_rally_autopilot,
        smoke_fps_autopilot,
        smoke_action_autopilot,
        smoke_voxel_autopilot,
        smoke_museum_autopilot,
        smoke_garage,
        smoke_garage_cycle,
        smoke_flow,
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
    let overrides = if cfg.start_in_garage {
        std::collections::BTreeMap::new()
    } else {
        build_rally_resource_overrides(cfg)?
    };
    mount_session_with_overrides(cfg, &cfg.project, overrides, runtime)
}

/// Stage-local manifests shadow shared manifests regardless of file format.
/// A format change in one directory must never silently select stale data.
fn entity_manifest(project: &Path, manifest_root: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let shared = manifest_root.or_else(|| {
        if project.ends_with("src") { project.parent() } else { None }
    });
    for root in std::iter::once(project).chain(shared.filter(|root| *root != project)) {
        let root = if root.as_os_str().is_empty() { Path::new(".") } else { root };
        let mut found = Vec::new();
        for ext in agp::asset3d::atom::EXTENSIONS {
            let name = format!("entities.age3d.{ext}");
            let path = root.join(&name);
            match fs::symlink_metadata(&path) {
                Ok(_) => found.push(name),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("{}: {error}", path.display())),
            }
        }
        let name = match found.as_slice() {
            [] => continue,
            [single] => single,
            _ => return Err(format!(
                "{}: conflicting entity manifests ({}). Keep only one in this directory.",
                root.display(), found.join(", "),
            )),
        };
        let path = root.join(name);
        let resolved = path.canonicalize().map_err(|e| format!("{}: {e}", path.display()))?;
        let parent = root.canonicalize().map_err(|e| format!("{}: {e}", root.display()))?;
        if !resolved.is_file() || !resolved.starts_with(parent) {
            return Err(format!("expected a project-local entity manifest: {}", path.display()));
        }
        return Ok(Some(path));
    }
    Ok(None)
}

fn mount_session_with_overrides(
    cfg: &LaunchConfig,
    project: &Path,
    overrides: std::collections::BTreeMap<String, String>,
    runtime: &mut SurfaceRuntime,
) -> Result<(ActiveSession, TempDirGuard), String> {
    let sidecar = entity_manifest(project, cfg.manifest_root.as_deref())?;
    let (mut session, guard) = mount_base_session(cfg, project, overrides, runtime)?;
    if let Some(sidecar) = sidecar {
        let attached = match &mut session {
            ActiveSession::Lighting(scene) => scene.attach_entity_world(runtime, &sidecar),
            ActiveSession::Procedural(_) => Err("entity assets require a lighting-enabled profile".into()),
        };
        if let Err(error) = attached {
            session.close(runtime)?;
            return Err(format!("{}: {error}", sidecar.display()));
        }
    }
    Ok((session, guard))
}

fn mount_base_session(
    cfg: &LaunchConfig,
    project: &Path,
    overrides: std::collections::BTreeMap<String, String>,
    runtime: &mut SurfaceRuntime,
) -> Result<(ActiveSession, TempDirGuard), String> {
    let mut modules = load_modules(project)?;
    let tex_root = cfg
        .manifest_root
        .clone()
        .or_else(|| resolve_tex_root(project, cfg.profile));
    let overlay_root = tex_root.as_deref().unwrap_or(project);
    overlay::apply_resource_overlay(&mut modules, &overrides, overlay_root)?;
    let pixels = [cfg.width as f32, cfg.height as f32];
    let vp = default_instancing_view_proj(pixels[0] / pixels[1]);

    #[cfg(not(windows))]
    if cfg.backend != BackendKind::Av {
        return Err("AC and A2R window backends require Windows x64".into());
    }

    let mut guard = TempDirGuard(None);

    let session = match cfg.profile {
        SceneProfile::Wave3 => {
            let tex_root = tex_root.unwrap_or_else(|| project.to_path_buf());
            #[cfg(windows)]
            if cfg.backend != BackendKind::Av {
                let prebuilt_dir = match cfg.backend {
                    BackendKind::Ac => &cfg.ac_load,
                    BackendKind::A2r => &cfg.a2r_load,
                    BackendKind::Av => unreachable!("selected a native backend"),
                };
                let src = resolve_native_module_source(
                    cfg.backend,
                    cfg.profile,
                    prebuilt_dir,
                    &modules,
                    Some(&tex_root),
                )?;
                guard.0 = Some(src);
                let src = guard.0.as_ref().expect("assigned native module source");
                let directory = src.path();
                let prebuilt = src.is_load();
                let module = match cfg.backend {
                    BackendKind::Ac => Wave3Module::Ac {
                        directory,
                        prebuilt,
                        profile: Wave3SceneProfile::Unified,
                    },
                    BackendKind::A2r => Wave3Module::A2r {
                        directory,
                        prebuilt,
                        profile: Wave3SceneProfile::Unified,
                    },
                    BackendKind::Av => unreachable!("selected a native backend"),
                };
                let prepared = PreparedWave3::prepare_module(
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
            let scene = PreparedWave3::prepare_av(
                &modules,
                "main",
                tex_root,
                Wave3SceneProfile::Unified,
                pixels,
                DEFAULT_EYE,
                vp,
            )?
            .mount(runtime, pixels, DEFAULT_EYE, vp)?;
            ActiveSession::Lighting(scene)
        }
        SceneProfile::Physics
        | SceneProfile::Effects
        | SceneProfile::InteractionCamera
        | SceneProfile::Wave2 => {
            let tex_root = tex_root.unwrap_or_else(|| project.to_path_buf());
            #[cfg(windows)]
            if cfg.backend != BackendKind::Av {
                let prebuilt_dir = match cfg.backend {
                    BackendKind::Ac => &cfg.ac_load,
                    BackendKind::A2r => &cfg.a2r_load,
                    BackendKind::Av => unreachable!("selected a native backend"),
                };
                let src = resolve_native_module_source(
                    cfg.backend,
                    cfg.profile,
                    prebuilt_dir,
                    &modules,
                    Some(&tex_root),
                )?;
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

/// Applies the selected car's merged `VehicleHandling` (or `arcade_gt()`) when running a Rally scene.
fn apply_rally_handling(session: &mut ActiveSession, hud: &HudState) {
    if let Some(rally) = hud.rally() {
        if let ActiveSession::Lighting(scene) = session {
            if scene.has_physics() {
                let _ = scene.set_vehicle_handling(rally.handling);
            }
        }
    }
}

fn apply_rally_audio(audio: &mut Option<SceneAudio>, hud: &HudState) {
    if let (Some(audio), Some(rally)) = (audio.as_mut(), hud.rally()) {
        audio.set_top_speed(rally.top_speed_mps);
        if let Err(err) = audio.set_engine_profile(rally.engine_kind, rally.engine_pitch) {
            eprintln!("{err}");
        }
    }
}

fn selected_car_entry<'a>(cars: &'a [CarEntry], id: Option<&str>) -> Option<&'a CarEntry> {
    let target = id?;
    cars.iter().find(|c| c.id == target)
}

fn build_rally_resource_overrides(
    cfg: &LaunchConfig,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let mut map = std::collections::BTreeMap::new();
    let Some(rally) = &cfg.rally else {
        return Ok(map);
    };
    if cfg.cars.is_empty() {
        return Ok(map);
    }
    let Some(player) = selected_car_entry(&cfg.cars, cfg.selected_car.as_deref()) else {
        return Ok(map);
    };
    map.insert("racer".to_owned(), player.model.clone());
    map.insert("racer_wheel".to_owned(), player.wheel.clone());
    let assigned = race::assign_manifest_rival_cars(rally, &cfg.cars, Some(&player.id), cfg.seed);
    for (idx, rid) in assigned.into_iter().enumerate() {
        if let Some(rcar) = cfg.cars.iter().find(|c| c.id == rid) {
            let k = idx + 1;
            map.insert(format!("rival_car_{k}"), rcar.model.clone());
            map.insert(format!("rival_wheel_{k}"), rcar.wheel.clone());
        }
    }
    Ok(map)
}

fn collect_fingerprint_assets(dir: &Path, out: &mut Vec<(String, u64, u128)>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let p = entry.path();
        if p.is_dir() {
            collect_fingerprint_assets(&p, out);
            continue;
        }
        if !p.is_file() {
            continue;
        }
        if let Some(ext) = p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase) {
            if matches!(ext.as_str(), "glb" | "gltf" | "png" | "jpg" | "jpeg" | "bin") {
                if let Ok(meta) = entry.metadata() {
                    let nanos = meta
                        .modified()
                        .ok()
                        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_nanos());
                    out.push((p.to_string_lossy().into_owned(), meta.len(), nanos));
                }
            }
        }
    }
}

/// Applies studio shadow + PMREM IBL reflections when running the Garage Showroom scene.
fn apply_garage_visuals(session: &mut ActiveSession, hud: &HudState) {
    if let (ActiveSession::Lighting(scene), true) = (session, hud.is_garage()) {
        if let Ok(shadow) = DirectionalShadowDef::admit(Vec3::new(0.0, 0.4, 0.0), 8.5, 0.0012, 0.78)
        {
            scene.set_directional_shadow(Some(shadow));
        }
        scene.set_pmrem_ibl(true);
    }
}

/// Pushes initial active car + parked offstage car transforms before the first rendered frame.
fn step_garage_initial(session: &mut ActiveSession, hud: &mut HudState) {
    if let (ActiveSession::Lighting(scene), Some(garage)) = (session, hud.garage_mut()) {
        garage.step_turntable(0.0, scene);
    }
}

/// Applies AAA rendering settings (shadows, PMREM IBL, weathering, bilateral SSAO + FXAA + grading) when running FPS mode.
fn apply_fps_aaa_visuals(session: &mut ActiveSession, hud: &HudState) {
    if let (ActiveSession::Lighting(scene), Some(fps)) = (session, hud.fps()) {
        fps.apply_aaa_rendering_overrides(scene);
    }
}

/// Positions the player and all AI rivals onto their staggered starting grid slots.
fn start_rally_grid(
    session: &mut ActiveSession,
    hud: &mut HudState,
    runtime: &mut SurfaceRuntime,
) {
    if let (ActiveSession::Lighting(scene), Some(rally)) = (session, hud.rally_mut()) {
        if let Some((pos, yaw)) = rally.prepare_race_start(scene) {
            let _ = scene.reset_vehicle(runtime, pos, yaw);
            hud.toast = Some((rally.grid_toast(), 2.4));
        }
    }
}

fn derived_out_path(out_path: &Path, suffix: &str) -> PathBuf {
    let stem = out_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("smoke");
    let ext = out_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("png");
    out_path.with_file_name(format!("{stem}-{suffix}.{ext}"))
}

#[allow(clippy::too_many_arguments)]
fn capture_composite_png(
    runtime: &mut SurfaceRuntime,
    session: &ActiveSession,
    iced: &mut IcedSurface,
    hud: &mut HudState,
    blit: &FullScreenBlit,
    hud_quad: &PortalQuadPipeline,
    composite: &OffscreenTarget,
    w: u32,
    h: u32,
    out_path: &Path,
) -> Result<String, String> {
    runtime
        .frame(None, &Default::default())
        .map_err(|error| error.to_string())?;
    let _ = iced.frame(hud, &[], iced_wgpu::core::mouse::Cursor::Unavailable);
    let surface_id = session.surface();
    let gpu_ref = runtime.gpu();
    let scene_view = runtime
        .slot(surface_id)
        .ok_or("age-3d-window.smoke: missing 3D surface slot")?
        .target
        .view();
    let hud_view = iced.content();
    composite_scene_and_hud(
        gpu_ref,
        blit,
        hud_quad,
        composite.view(),
        scene_view,
        hud_view,
        w as f32,
        h as f32,
        "age-3d-window smoke composite",
    );
    let (png_bytes, _) = capture_png(gpu_ref, composite).map_err(|error| error.to_string())?;
    let sha256 = sha256_hex(&png_bytes);
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
    }
    fs::write(out_path, &png_bytes).map_err(|e| format!("{}: {e}", out_path.display()))?;
    Ok(sha256)
}

fn step_garage_smoke_frames(
    session: &mut ActiveSession,
    hud: &mut HudState,
    runtime: &mut SurfaceRuntime,
    frames: u32,
    dt: f32,
) -> Result<(), String> {
    for _ in 0..frames {
        if let ActiveSession::Lighting(scene) = session {
            if let Some(garage) = hud.garage_mut() {
                garage.step_turntable(dt, scene);
            }
            scene.step_camera(runtime, dt, CameraControlInput::default())?;
        } else {
            session.step(runtime, dt)?;
        }
        hud.advance_timers(dt, session, runtime);
    }
    Ok(())
}

fn run_smoke_garage_cycle(cfg: &LaunchConfig, frames: u32, out_path: &Path) -> Result<(), String> {
    let gpu = GpuDevice::new().map_err(|error| error.to_string())?;
    let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
    let (mut session, _guard) = mount_session(cfg, &mut runtime)?;
    let (w, h) = (cfg.width, cfg.height);
    let mut hud = HudState::new(build_hud_kind(cfg, &RecordsStore::default()), session.backend());
    apply_garage_visuals(&mut session, &mut hud);
    step_garage_initial(&mut session, &mut hud);

    let mut iced = IcedSurface::new(runtime.gpu(), Size::new(w as f32, h as f32), 1.0)
        .map_err(|error| error.to_string())?;
    let composite = OffscreenTarget::new_sampled(runtime.gpu(), w, h)
        .map_err(|error| error.to_string())?;
    let blit = FullScreenBlit::new(runtime.gpu().device(), OffscreenTarget::FORMAT);
    let hud_quad = PortalQuadPipeline::new(runtime.gpu().device(), OffscreenTarget::FORMAT);
    let dt = 1.0f32 / 60.0;
    let loop_start = Instant::now();
    let mut total_frames = 0u32;

    // Rotation verification on car 0 across 45 frames (~0.75s turntable rotation).
    step_garage_smoke_frames(&mut session, &mut hud, &mut runtime, 5, dt)?;
    total_frames += 5;
    let rot0_hash = capture_composite_png(
        &mut runtime,
        &session,
        &mut iced,
        &mut hud,
        &blit,
        &hud_quad,
        &composite,
        w,
        h,
        &derived_out_path(out_path, "rot0"),
    )?;
    step_garage_smoke_frames(&mut session, &mut hud, &mut runtime, 45, dt)?;
    total_frames += 45;
    let rot1_hash = capture_composite_png(
        &mut runtime,
        &session,
        &mut iced,
        &mut hud,
        &blit,
        &hud_quad,
        &composite,
        w,
        h,
        &derived_out_path(out_path, "rot1"),
    )?;

    let cars_len = hud.garage().map_or(0, |g| g.cars.len());
    let settle_frames = frames.max(25);
    let mut cycle_cars = Vec::with_capacity(cars_len);
    let mut cycle_hashes = Vec::with_capacity(cars_len);

    for idx in 0..cars_len {
        let car_id = if let Some(garage) = hud.garage_mut() {
            garage.select_car_index(idx);
            garage.cars[idx].id.clone()
        } else {
            break;
        };
        step_garage_smoke_frames(&mut session, &mut hud, &mut runtime, settle_frames, dt)?;
        total_frames += settle_frames;
        let car_png = derived_out_path(out_path, &car_id);
        let sha = capture_composite_png(
            &mut runtime,
            &session,
            &mut iced,
            &mut hud,
            &blit,
            &hud_quad,
            &composite,
            w,
            h,
            &car_png,
        )?;
        cycle_cars.push(car_id);
        cycle_hashes.push(sha);
    }
    let final_sha = capture_composite_png(
        &mut runtime,
        &session,
        &mut iced,
        &mut hud,
        &blit,
        &hud_quad,
        &composite,
        w,
        h,
        out_path,
    )?;
    let avg_frame_ms = loop_start.elapsed().as_secs_f64() * 1000.0 / f64::from(total_frames.max(1));
    let stats = runtime.last_scene_stats(session.surface()).unwrap_or_default();
    let backend = session.backend();
    let garage_car = hud
        .garage()
        .and_then(|g| g.selected_car())
        .map(|c| c.id.clone());
    session.close(&mut runtime)?;

    let report = serde_json::json!({
        "width": w,
        "height": h,
        "frames": total_frames,
        "avg_frame_ms": avg_frame_ms,
        "draw_calls": stats.draw_calls,
        "instances": stats.instances,
        "backend": backend,
        "hud_kind": "garage",
        "hud_active": true,
        "flow_state": "garage",
        "garage_car": garage_car,
        "garage_cars_count": cars_len,
        "garage_cycle_cars": cycle_cars,
        "garage_cycle_hashes": cycle_hashes,
        "garage_rot0_sha256": rot0_hash,
        "garage_rot1_sha256": rot1_hash,
        "garage_rotation_changed": rot0_hash != rot1_hash,
        "sha256": final_sha,
    });
    println!("{report}");
    Ok(())
}

fn run_smoke_flow(cfg: &LaunchConfig, frames: u32, out_path: &Path) -> Result<(), String> {
    let gpu = GpuDevice::new().map_err(|error| error.to_string())?;
    let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
    let (mut session, mut _guard) = mount_session(cfg, &mut runtime)?;
    let (w, h) = (cfg.width, cfg.height);
    let mut hud = HudState::new(build_hud_kind(cfg, &RecordsStore::default()), session.backend());
    apply_garage_visuals(&mut session, &mut hud);
    step_garage_initial(&mut session, &mut hud);

    let mut iced = IcedSurface::new(runtime.gpu(), Size::new(w as f32, h as f32), 1.0)
        .map_err(|error| error.to_string())?;
    let composite = OffscreenTarget::new_sampled(runtime.gpu(), w, h)
        .map_err(|error| error.to_string())?;
    let blit = FullScreenBlit::new(runtime.gpu().device(), OffscreenTarget::FORMAT);
    let hud_quad = PortalQuadPipeline::new(runtime.gpu().device(), OffscreenTarget::FORMAT);
    let dt = 1.0f32 / 60.0;
    let loop_start = Instant::now();
    let mut total_frames = 0u32;

    // 1. Garage: step, cycle next car, settle > 0.35s, capture garage PNG.
    step_garage_smoke_frames(&mut session, &mut hud, &mut runtime, 15, dt)?;
    total_frames += 15;
    if let Some(garage) = hud.garage_mut() {
        garage.next_car();
    }
    step_garage_smoke_frames(&mut session, &mut hud, &mut runtime, 25, dt)?;
    total_frames += 25;
    let _ = capture_composite_png(
        &mut runtime,
        &session,
        &mut iced,
        &mut hud,
        &blit,
        &hud_quad,
        &composite,
        w,
        h,
        &derived_out_path(out_path, "garage"),
    )?;

    // 2. TrackSelect: open overlay, pick next stage (Azure Canyon) + next difficulty, capture PNG.
    let (selected_car, stage_idx, difficulty, steer_sens) = {
        let Some(garage) = hud.garage_mut() else {
            return Err("--smoke-flow requires garage state".into());
        };
        garage.open_track_select();
        garage.next_stage();
        garage.next_difficulty();
        (
            garage.selected_car().map(|c| c.id.clone()),
            garage.selected_stage_idx,
            garage.difficulty,
            garage.steer_sens,
        )
    };
    step_garage_smoke_frames(&mut session, &mut hud, &mut runtime, 5, dt)?;
    total_frames += 5;
    let _ = capture_composite_png(
        &mut runtime,
        &session,
        &mut iced,
        &mut hud,
        &blit,
        &hud_quad,
        &composite,
        w,
        h,
        &derived_out_path(out_path, "track-select"),
    )?;

    // 3. Transition to Racing on selected stage + car.
    session.close(&mut runtime)?;
    let root = cfg
        .manifest_root
        .clone()
        .unwrap_or_else(|| cfg.project.clone());
    let stage = cfg
        .stages
        .get(stage_idx)
        .ok_or("no stages configured for --smoke-flow")?;
    let mut race_cfg = LaunchConfig {
        project: root.join(&stage.project),
        manifest_root: Some(root.clone()),
        profile: cfg.profile,
        backend: cfg.backend,
        ac_load: None,
        a2r_load: None,
        width: cfg.width,
        height: cfg.height,
        title: cfg.title.clone(),
        game_mode: false,
        hud_choice: HudChoice::Rally,
        rally: stage.rally.clone(),
        fps: None,
        action: None,
        voxel: None,
        museum: None,
        stages: cfg.stages.clone(),
        drivers: cfg.drivers.clone(),
        cars: cfg.cars.clone(),
        selected_car: selected_car.clone(),
        garage: cfg.garage.clone(),
        start_in_garage: false,
        active_stage: stage_idx,
        steer_sens,
        camera_mode: cfg.camera_mode,
        seed: cfg.seed,
        grid_slot: cfg.grid_slot,
        difficulty,
        projectile: None,
        audio: None,
        smoke_frames: None,
        smoke_out: None,
        smoke_hit: false,
        smoke_rally_drive: false,
        smoke_rally_autopilot: false,
        smoke_fps_autopilot: false,
        smoke_action_autopilot: false,
        smoke_voxel_autopilot: false,
        smoke_museum_autopilot: false,
        smoke_garage: false,
        smoke_garage_cycle: false,
        smoke_flow: false,
    };
    let (race_session, race_guard) = mount_session(&race_cfg, &mut runtime)?;
    session = race_session;
    _guard = race_guard;
    let smoke_records = RecordsStore::load(cfg.manifest_root.as_deref().unwrap_or(&cfg.project));
    hud = HudState::new(build_hud_kind(&race_cfg, &smoke_records), session.backend());
    apply_rally_handling(&mut session, &hud);
    start_rally_grid(&mut session, &mut hud, &mut runtime);
    if let Some(rally) = hud.rally_mut() {
        rally.countdown_timer = 0.10;
    }
    let mut smoke_audio: Option<SceneAudio> = None;
    let drive_frames = frames.max(30);
    for _ in 0..drive_frames {
        let physics_in = hud.rally_prepare_input(dt, 1.0, 0.0, false, false, false, &mut smoke_audio);
        if let ActiveSession::Lighting(scene) = &mut session {
            hud.rally_step_rivals(dt, scene);
            scene.step_physics_input(&mut runtime, dt, CameraControlInput::default(), physics_in)?;
            hud.rally_sync_scene(dt, scene, &mut runtime, &mut smoke_audio);
        }
        hud.advance_timers(dt, &mut session, &mut runtime);
    }
    total_frames += drive_frames;
    let rally_car = hud.rally().and_then(|r| r.car_id.clone());
    let rally_stage = hud.rally().map(|r| r.stage_name.clone()).unwrap_or_default();
    let _ = capture_composite_png(
        &mut runtime,
        &session,
        &mut iced,
        &mut hud,
        &blit,
        &hud_quad,
        &composite,
        w,
        h,
        &derived_out_path(out_path, "racing"),
    )?;

    // 4. Transition back from Racing to Garage preserving selection.
    session.close(&mut runtime)?;
    let garage_rel = cfg
        .garage
        .as_ref()
        .map_or("garage", |g| g.project.as_str());
    race_cfg.project = root.join(garage_rel);
    race_cfg.start_in_garage = true;
    let (back_session, back_guard) = mount_session(&race_cfg, &mut runtime)?;
    session = back_session;
    _guard = back_guard;
    let smoke_records = RecordsStore::load(cfg.manifest_root.as_deref().unwrap_or(&cfg.project));
    hud = HudState::new(build_hud_kind(&race_cfg, &smoke_records), session.backend());
    apply_garage_visuals(&mut session, &mut hud);
    step_garage_initial(&mut session, &mut hud);
    step_garage_smoke_frames(&mut session, &mut hud, &mut runtime, 15, dt)?;
    total_frames += 15;
    let final_sha = capture_composite_png(
        &mut runtime,
        &session,
        &mut iced,
        &mut hud,
        &blit,
        &hud_quad,
        &composite,
        w,
        h,
        out_path,
    )?;
    let avg_frame_ms = loop_start.elapsed().as_secs_f64() * 1000.0 / f64::from(total_frames.max(1));
    let stats = runtime.last_scene_stats(session.surface()).unwrap_or_default();
    let backend = session.backend();
    let final_car = hud
        .garage()
        .and_then(|g| g.selected_car())
        .map(|c| c.id.clone());
    session.close(&mut runtime)?;

    let report = serde_json::json!({
        "width": w,
        "height": h,
        "frames": total_frames,
        "avg_frame_ms": avg_frame_ms,
        "draw_calls": stats.draw_calls,
        "instances": stats.instances,
        "backend": backend,
        "hud_kind": "garage",
        "hud_active": true,
        "flow_state": "garage",
        "flow_transitions": ["garage", "track_select", "racing", "garage"],
        "garage_car": final_car,
        "rally_car": rally_car,
        "rally_stage": rally_stage,
        "rally_difficulty": difficulty.as_str(),
        "sha256": final_sha,
    });
    println!("{report}");
    Ok(())
}

fn run_smoke(
    cfg: &LaunchConfig,
    frames: u32,
    out_path: &Path,
) -> Result<(), String> {
    if cfg.smoke_garage_cycle {
        return run_smoke_garage_cycle(cfg, frames, out_path);
    }
    if cfg.smoke_flow {
        return run_smoke_flow(cfg, frames, out_path);
    }
    let gpu = GpuDevice::new().map_err(|error| error.to_string())?;
    let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
    let (mut session, _guard) = mount_session(cfg, &mut runtime)?;

    let (w, h) = (cfg.width, cfg.height);
    let mut hud = HudState::new(build_hud_kind(cfg, &RecordsStore::default()), session.backend());
    hud.entity_count = session.entity_count();
    if cfg.smoke_garage && !hud.is_garage() {
        return Err("--smoke-garage requires garage mode".into());
    }
    apply_rally_handling(&mut session, &hud);
    apply_fps_aaa_visuals(&mut session, &hud);
    apply_garage_visuals(&mut session, &hud);
    step_garage_initial(&mut session, &mut hud);
    start_rally_grid(&mut session, &mut hud, &mut runtime);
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
    let mut smoke_viewer = actor_view::Viewer::open(&cfg.project)?;
    let mut smoke_audio: Option<SceneAudio> = None;
    let dt = 1.0f32 / 60.0;
    let loop_start = Instant::now();
    let mut executed_frames = 0u32;
    let mut post_finish_frames = 0u32;
    let mut autopilot_stuck_timer = 0.0_f32;
    let mut autopilot_reverse_timer = 0.0_f32;
    let is_autopilot = (cfg.smoke_rally_autopilot && hud.is_rally())
        || (cfg.smoke_fps_autopilot && hud.is_fps())
        || (cfg.smoke_action_autopilot && hud.is_action())
        || (cfg.smoke_voxel_autopilot && hud.is_voxel())
        || (cfg.smoke_museum_autopilot && hud.is_museum());
    for f in 0..frames {
        executed_frames = f + 1;
        if let Some(viewer) = &mut smoke_viewer {
            if let ActiveSession::Lighting(scene) = &mut session {
                viewer.smoke_step(f, dt, scene)?;
                hud.actor_labels = Some(viewer.label());
                scene.step_camera(&mut runtime, dt, CameraControlInput::default())?;
            }
        } else if cfg.smoke_museum_autopilot && hud.is_museum() {
            if let ActiveSession::Lighting(scene) = &mut session {
                let cam = scene.camera().clone();
                let mut pending_toast = None;
                let cam_in = if let Some(mus) = hud.museum_mut() {
                    let (fwd, strf, focus_idx, stamp, tune_scale, toggle_night, cam_in) =
                        museum::museum_autopilot_step(mus, &cam, dt);
                    if let Some(idx) = focus_idx {
                        if let Some(t) = mus.focus_exhibit(idx, &mut smoke_audio) {
                            pending_toast = Some(t);
                        }
                    }
                    if tune_scale {
                        if let Some(t) = mus.adjust_splat_scale(0.15, scene, &mut smoke_audio) {
                            pending_toast = Some(t);
                        }
                    }
                    if toggle_night {
                        if let Some(t) = mus.toggle_lighting(&mut smoke_audio) {
                            pending_toast = Some(t);
                        }
                    }
                    if stamp {
                        if let Some(t) = mus.inspect_nearest(&mut smoke_audio) {
                            pending_toast = Some(t);
                        }
                    }
                    if let Some(t) = mus.step_museum(dt, fwd, strf, &cam, scene, &mut smoke_audio) {
                        pending_toast = Some(t);
                    }
                    if mus.victory {
                        post_finish_frames += 1;
                    }
                    cam_in
                } else {
                    CameraControlInput::default()
                };
                if let Some(t) = pending_toast {
                    hud.toast = Some(t);
                }
                scene.step_camera(&mut runtime, dt, cam_in)?;
            }
        } else if cfg.smoke_voxel_autopilot && hud.is_voxel() {
            if let ActiveSession::Lighting(scene) = &mut session {
                let cam = scene.camera().clone();
                let mut pending_toast = None;
                let cam_in = if let Some(vox) = hud.voxel_mut() {
                    let (fwd, strf, vert, mine, place, select_slot, toggle_night, cam_in) =
                        voxel::voxel_autopilot_step(vox, &cam, dt);
                    if let Some(slot) = select_slot {
                        if let Some(t) = vox.select_block(slot, &mut smoke_audio) {
                            pending_toast = Some(t);
                        }
                    }
                    if toggle_night {
                        if let Some(t) = vox.toggle_day_night(&mut smoke_audio) {
                            pending_toast = Some(t);
                        }
                    }
                    if mine {
                        if let Some(t) = vox.mine_voxel(scene, &mut smoke_audio) {
                            pending_toast = Some(t);
                        }
                    }
                    if place {
                        if let Some(t) = vox.place_voxel(scene, &mut smoke_audio) {
                            pending_toast = Some(t);
                        }
                    }
                    if let Some(t) =
                        vox.step_voxel(dt, fwd, strf, vert, &cam, scene, &mut smoke_audio)
                    {
                        pending_toast = Some(t);
                    }
                    if vox.victory {
                        post_finish_frames += 1;
                    }
                    cam_in
                } else {
                    CameraControlInput::default()
                };
                if let Some(t) = pending_toast {
                    hud.toast = Some(t);
                }
                scene.step_camera(&mut runtime, dt, cam_in)?;
            }
        } else if cfg.smoke_action_autopilot && hud.is_action() {
            if let ActiveSession::Lighting(scene) = &mut session {
                let look_sens = scene
                    .camera_controls()
                    .map_or(0.0025, |c| c.look_sensitivity);
                let cam = scene.camera().clone();
                let mut pending_toast = None;
                let cam_in = if let Some(act) = hud.action_mut() {
                    act.mouse_locked = true;
                    let (
                        fwd,
                        strf,
                        sprint,
                        jump_held,
                        jump_just,
                        descend_held,
                        ots_aim,
                        melee,
                        cast_spell,
                        dash,
                        toggle_flight,
                        toggle_lock,
                        switch_spell,
                        cam_in,
                    ) = action::action_autopilot_step(act, &cam, look_sens, dt);
                    act.ots_aiming = ots_aim;
                    if toggle_lock {
                        if let Some(t) = act.toggle_lock_on(&cam, &mut smoke_audio) {
                            pending_toast = Some(t);
                        }
                    }
                    if toggle_flight {
                        if let Some(t) = act.toggle_flight(&mut smoke_audio) {
                            pending_toast = Some(t);
                        }
                    }
                    if let Some(skind) = switch_spell {
                        pending_toast = Some(act.select_spell(skind, &mut smoke_audio));
                    }
                    if dash {
                        if let Some(t) = act.spirit_dash(&mut smoke_audio) {
                            pending_toast = Some(t);
                        }
                    }
                    if melee {
                        if let Some(t) = act.melee_attack(&cam, &mut smoke_audio) {
                            pending_toast = Some(t);
                        }
                    }
                    if cast_spell {
                        if let Some(t) = act.cast_spell(&cam, &mut smoke_audio) {
                            pending_toast = Some(t);
                        }
                    }
                    if let Some(t) = act.step_action(
                        dt,
                        fwd,
                        strf,
                        sprint,
                        jump_held,
                        jump_just,
                        descend_held,
                        &cam,
                        scene,
                        &mut smoke_audio,
                    ) {
                        pending_toast = Some(t);
                    }
                    if act.victory || act.defeated {
                        post_finish_frames += 1;
                    }
                    cam_in
                } else {
                    CameraControlInput::default()
                };
                if let Some(t) = pending_toast {
                    hud.toast = Some(t);
                }
                scene.step_camera(&mut runtime, dt, cam_in)?;
            }
        } else if cfg.smoke_fps_autopilot && hud.is_fps() {
            if let ActiveSession::Lighting(scene) = &mut session {
                let look_sens = scene
                    .camera_controls()
                    .map_or(0.0025, |c| c.look_sensitivity);
                let cam = scene.camera().clone();
                let mut cmd = if let Some(fps) = hud.fps_mut() {
                    if fps.victory || fps.defeated {
                        fps::FpsAutopilotCommand::default()
                    } else {
                        fps::fps_autopilot_step(fps, &cam, look_sens, dt, Some(scene))
                    }
                } else {
                    fps::FpsAutopilotCommand::default()
                };
                if let (Some(weapon), Some(fps)) = (cmd.switch_weapon, hud.fps_mut()) {
                    if let Some(name) =
                        fps.select_weapon(weapon, scene, &mut runtime, &mut smoke_audio)
                    {
                        hud.toast = Some((format!("WEAPON: {name}"), 1.1));
                    }
                }
                let mut pre_toast = None;
                let boost = if let Some(fps) = hud.fps_mut() {
                    fps.mouse_locked = true;
                    if cmd.jump {
                        fps.notify_jump();
                    }
                    fps.set_crouch_and_walk(cmd.crouch, cmd.walk);
                    fps.set_lean_input(cmd.lean_input);
                    fps.set_ads(cmd.ads_active);
                    if cmd.toggle_cover {
                        if let Some(t) = fps.toggle_wall_hug() {
                            pre_toast = Some(t);
                        }
                    }
                    if cmd.toggle_third_person {
                        pre_toast = Some(fps.toggle_third_person(scene));
                    }
                    if cmd.turn_180 {
                        pre_toast = Some(fps.trigger_turn_180());
                    }
                    if cmd.drop_weapon {
                        if let Some(t) = fps.drop_current_weapon(&cam, scene, &mut runtime, &mut smoke_audio) {
                            pre_toast = Some(t);
                        }
                    }
                    if cmd.pickup_weapon {
                        if let Some(t) = fps.pickup_nearest_weapon(&cam, scene, &mut runtime, &mut smoke_audio) {
                            pre_toast = Some(t);
                        }
                    }
                    if cmd.reload {
                        let _ = fps.start_reload(Some(scene), &mut smoke_audio);
                    }
                    if cmd.want_scope {
                        if let Some(t) = fps.toggle_scope(scene, &mut smoke_audio) {
                            pre_toast = Some(t);
                        }
                    }
                    if cmd.throw_grenade {
                        if let Some(t) = fps.throw_grenade(&cam, &mut smoke_audio) {
                            pre_toast = Some(t);
                        }
                    }
                    cmd.cam_input.look += fps.take_camera_recoil_look(dt, look_sens);
                    fps.movement_speed_scale()
                } else {
                    0.85
                };
                if let Some(t) = pre_toast {
                    hud.toast = Some(t);
                }
                let physics_in = PhysicsInput {
                    forward: cmd.forward,
                    strafe: cmd.strafe,
                    jump: cmd.jump,
                    brake: false,
                    handbrake: false,
                    boost,
                };
                scene.step_physics_input(&mut runtime, dt, cmd.cam_input, physics_in)?;
                let moving = cmd.forward.abs() > 0.1 || cmd.strafe.abs() > 0.1;
                let mut pending_toast = None;
                if let Some(fps) = hud.fps_mut() {
                    if cmd.fire {
                        let center = Vec2::new(w as f32 * 0.5, h as f32 * 0.5);
                        if let Some(toast) =
                            fps.fire_center(scene, &mut runtime, &mut smoke_audio, center, 1.0, moving)
                        {
                            pending_toast = Some(toast);
                        }
                    }
                    if let Some(toast) =
                        fps.sync_scene(dt, moving, scene, &mut runtime, &mut smoke_audio)
                    {
                        pending_toast = Some(toast);
                    }
                    let range_done = fps.manifest.practice_range
                        && fps.range_static_hits >= 3
                        && fps.range_moving_hits >= 3
                        && fps.reloads_completed >= 1
                        && fps.weapons_dropped >= 1
                        && fps.weapons_picked_up >= 1
                        && fps.third_person_frames >= 1
                        && fps.peek_frames >= 1
                        && fps.crouch_frames >= 1
                        && fps.grenades_thrown >= 1;
                    if fps.victory || fps.defeated || range_done {
                        post_finish_frames += 1;
                    }
                }
                if let Some(toast) = pending_toast {
                    hud.toast = Some(toast);
                }
            }
        } else if cfg.smoke_rally_autopilot && hud.is_rally() {
            if f == 0 {
                if let Some(rally) = hud.rally_mut() {
                    rally.countdown_timer = 0.10;
                }
            }
            let (mut throttle, mut steer, mut brake, handbrake, mut nitro) =
                match (&session, hud.rally()) {
                    (ActiveSession::Lighting(scene), Some(rally)) => {
                        if let Some(tel) = scene.vehicle_telemetry() {
                            rally_autopilot_keys(rally, &tel)
                        } else {
                            (1.0, 0.0, false, false, false)
                        }
                    }
                    _ => (1.0, 0.0, false, false, false),
                };
            if hud
                .rally()
                .is_some_and(|r| r.countdown_done && !r.finished && r.total_time > 2.0)
            {
                if autopilot_reverse_timer > 0.0 {
                    autopilot_reverse_timer = (autopilot_reverse_timer - dt).max(0.0);
                    throttle = -1.0;
                    brake = false;
                    nitro = false;
                    steer = -steer;
                } else if let ActiveSession::Lighting(scene) = &session {
                    if scene.vehicle_telemetry().is_some_and(|t| t.speed.abs() < 1.5) {
                        autopilot_stuck_timer += dt;
                        if autopilot_stuck_timer >= 0.45 {
                            autopilot_reverse_timer = 0.75;
                            autopilot_stuck_timer = 0.0;
                        }
                    } else {
                        autopilot_stuck_timer = 0.0;
                    }
                }
            }
            let physics_in = hud.rally_prepare_input(
                dt,
                throttle,
                steer,
                brake,
                handbrake,
                nitro,
                &mut smoke_audio,
            );
            if let ActiveSession::Lighting(scene) = &mut session {
                hud.rally_step_rivals(dt, scene);
                scene.step_physics_input(&mut runtime, dt, CameraControlInput::default(), physics_in)?;
                hud.rally_sync_scene(dt, scene, &mut runtime, &mut smoke_audio);
            }
            if hud.rally().is_some_and(|r| r.race_results_settled()) {
                post_finish_frames += 1;
            }
        } else if cfg.smoke_rally_drive && hud.is_rally() {
            if f == 0 {
                if let Some(rally) = hud.rally_mut() {
                    // Fast-forward to the final 0.1s of countdown to test GO + launch boost.
                    rally.countdown_timer = 0.10;
                }
            }
            let (throttle, steer, brake, handbrake, nitro) = if f < 80 {
                (1.0, 0.0, false, false, false)
            } else if f < 110 {
                (1.0, 0.28, false, true, false)
            } else if f < 142 {
                (1.0, -0.28, false, true, false)
            } else if f < 190 {
                (1.0, 0.0, false, false, true)
            } else {
                (1.0, 0.05, false, false, false)
            };
            let physics_in = hud.rally_prepare_input(
                dt,
                throttle,
                steer,
                brake,
                handbrake,
                nitro,
                &mut smoke_audio,
            );
            if let ActiveSession::Lighting(scene) = &mut session {
                hud.rally_step_rivals(dt, scene);
                scene.step_physics_input(&mut runtime, dt, CameraControlInput::default(), physics_in)?;
                hud.rally_sync_scene(dt, scene, &mut runtime, &mut smoke_audio);
            }
        } else {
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
            if hud.is_garage() {
                if let ActiveSession::Lighting(scene) = &mut session {
                    if let Some(garage) = hud.garage_mut() {
                        garage.step_turntable(dt, scene);
                    }
                    scene.step_camera(&mut runtime, dt, CameraControlInput::default())?;
                } else {
                    session.step(&mut runtime, dt)?;
                }
            } else {
                if hud.is_rally() {
                    if let ActiveSession::Lighting(scene) = &mut session {
                        hud.rally_step_rivals(dt, scene);
                    }
                }
                if supports_smooth_steer {
                    session.step_with_messages(&mut runtime, &["PhysicsStep"], dt)?;
                } else {
                    session.step(&mut runtime, dt)?;
                }
            }
            if hud.is_rally() {
                if let ActiveSession::Lighting(scene) = &mut session {
                    hud.rally_sync_scene(dt, scene, &mut runtime, &mut smoke_audio);
                }
            } else if hud.is_action() {
                if let ActiveSession::Lighting(scene) = &mut session {
                    if let Some(act) = hud.action() {
                        act.apply_camera_overrides(scene);
                    }
                }
            } else if hud.is_fps() {
                apply_fps_aaa_visuals(&mut session, &hud);
            }
        }
        hud.sync_ship_x(session.current_frame());
        hud.advance_timers(dt, &mut session, &mut runtime);
        let finish_stop = is_autopilot && post_finish_frames >= 30;
        let should_render = !is_autopilot || f % 60 == 0 || f + 1 == frames || finish_stop;
        if should_render {
            runtime
                .frame(None, &Default::default())
                .map_err(|error| error.to_string())?;
            let _ = iced.frame(&mut hud, &[], iced_wgpu::core::mouse::Cursor::Unavailable);
        }
        if finish_stop {
            break;
        }
    }
    let avg_frame_ms = loop_start.elapsed().as_secs_f64() * 1000.0 / f64::from(executed_frames.max(1));

    let stats = runtime.last_scene_stats(session.surface()).unwrap_or_default();
    let mesh_uploads = session.mesh_uploads();
    let backend = session.backend();
    let sha256 = capture_composite_png(
        &mut runtime,
        &session,
        &mut iced,
        &mut hud,
        &blit,
        &hud_quad,
        &composite,
        w,
        h,
        out_path,
    )?;
    session.close(&mut runtime)?;

    let mut report = serde_json::json!({
        "width": w,
        "height": h,
        "frames": frames,
        "avg_frame_ms": avg_frame_ms,
        "draw_calls": stats.draw_calls,
        "instances": stats.instances,
        "mesh_uploads": mesh_uploads,
        "backend": backend,
        "game_mode": cfg.game_mode,
        "hud_kind": hud.kind.tag(),
        "hud_active": true,
        "sha256": sha256,
    });
    if hud.entity_count > 0 {
        report["asset_entities"] = hud.entity_count.into();
    }
    if let Some(garage) = hud.garage() {
        report["flow_state"] = garage.flow.as_str().into();
        if let Some(car) = garage.selected_car() {
            report["garage_car"] = car.id.clone().into();
        }
        report["garage_angle"] = garage.turntable_angle.into();
        report["garage_cars_count"] = garage.cars.len().into();
    }
    if let Some(rally) = hud.rally() {
        report["rally_stage"] = rally.stage_name.clone().into();
        if !rally.stage_biome.is_empty() {
            report["rally_biome"] = rally.stage_biome.clone().into();
        }
        report["rally_speed"] = rally.speed_kmh.into();
        report["rally_peak_speed"] = rally.peak_speed_kmh.into();
        report["rally_drift_peak"] = rally.drift_peak.into();
        report["rally_laps"] = rally.lap.into();
        report["rally_sector"] = rally.sector.into();
        report["rally_place"] = rally.place.into();
        report["rally_countdown"] = rally.countdown_done.into();
        report["rally_finished"] = rally.finished.into();
        report["rally_total_time"] = rally.total_time.into();
        report["rally_best_lap"] = rally.best_lap.into();
        report["rally_wall_hits"] = rally.wall_hits.into();
        report["rally_respawns"] = rally.respawns.into();
        report["rally_min_up_y"] = rally.min_up_y.into();
        report["rally_steer_sens"] = rally.steer_sens.cli_tag().into();
        report["rally_camera"] = rally.camera_mode.as_str().into();
        report["rally_skill_score"] = rally.skill_chain.total_score().into();
        if let Some(car_id) = &rally.car_id {
            report["rally_car"] = car_id.clone().into();
        }
        report["rally_engine"] = rally.engine_kind.as_str().into();
        if !rally.rival_car_ids.is_empty() {
            report["rally_rival_cars"] = serde_json::json!(rally.rival_car_ids);
        }
        if let Some(director) = &rally.director {
            report["rally_field_size"] = director.field_size().into();
            report["rally_grid_slot"] = (director.player_slot() + 1).into();
            report["rally_seed"] = director.seed().into();
            report["rally_difficulty"] = director.difficulty().as_str().into();
            report["rally_ai"] = serde_json::to_value(director.ai_summary()).unwrap_or_default();
            report["rally_standings"] = serde_json::json!(director.standing_names());
        }
    }
    if let Some(fps) = hud.fps() {
        report["fps_stage"] = fps.stage_name.clone().into();
        report["fps_victory"] = fps.victory.into();
        report["fps_defeated"] = fps.defeated.into();
        report["fps_waves_cleared"] = if fps.victory { fps.total_waves } else { fps.wave.saturating_sub(1) }.into();
        report["fps_total_waves"] = fps.total_waves.into();
        report["fps_kills"] = fps.kills.into();
        report["fps_headshots"] = fps.headshots.into();
        report["fps_accuracy"] = fps.accuracy_pct().into();
        report["fps_hp"] = fps.hp.into();
        report["fps_shield"] = fps.shield.into();
        report["fps_score"] = fps.score.into();
        report["fps_time"] = fps.time_elapsed.into();
        report["fps_yaw_span_deg"] = fps.yaw_span_deg().into();
        report["fps_pitch_span_deg"] = fps.pitch_span_deg().into();
        report["fps_scoped_frames"] = fps.scoped_frames.into();
        report["fps_crouch_frames"] = fps.crouch_frames.into();
        report["fps_weapons_used"] = fps.weapons_used_count().into();
        report["fps_grenades_thrown"] = fps.grenades_thrown.into();
        report["fps_cash"] = fps.cash.into();
        report["fps_damage_dealt"] = fps.damage_dealt.into();
        report["fps_practice_range"] = fps.manifest.practice_range.into();
        report["fps_peek_frames"] = fps.peek_frames.into();
        report["fps_third_person_frames"] = fps.third_person_frames.into();
        report["fps_wall_hug_frames"] = fps.wall_hug_frames.into();
        report["fps_ads_frames"] = fps.ads_frames.into();
        report["fps_reloads_completed"] = fps.reloads_completed.into();
        report["fps_weapons_dropped"] = fps.weapons_dropped.into();
        report["fps_weapons_picked_up"] = fps.weapons_picked_up.into();
        report["fps_turns_180"] = fps.turns_180.into();
        report["fps_range_static_hits"] = fps.range_static_hits.into();
        report["fps_range_moving_hits"] = fps.range_moving_hits.into();
        report["fps_range_best_streak"] = fps.range_best_streak.into();
    }
    if let Some(act) = hud.action() {
        report["action_stage"] = act.stage_name.clone().into();
        report["action_victory"] = act.victory.into();
        report["action_defeated"] = act.defeated.into();
        report["action_boss_defeated"] = act.boss_defeated.into();
        report["action_kills"] = act.kills.into();
        report["action_hp"] = act.hp.into();
        report["action_qi"] = act.qi.into();
        report["action_score"] = act.score.into();
        report["action_time"] = act.time_elapsed.into();
        report["action_yaw_span_deg"] = act.yaw_span_deg().into();
        report["action_pitch_span_deg"] = act.pitch_span_deg().into();
        report["action_peak_altitude"] = act.peak_altitude.into();
        report["action_flight_frames"] = act.flight_frames.into();
        report["action_spells_cast"] = act.spells_cast.into();
        report["action_lockon_frames"] = act.lockon_frames.into();
        report["action_aerial_hits"] = act.aerial_hits.into();
        report["action_sandbox_mode"] = act.manifest.sandbox_mode.into();
        report["action_target_hits"] = act.target_hits.into();
        report["action_neutral_distance"] = act.neutral_walk_distance.into();
    }
    if let Some(vox) = hud.voxel() {
        report["voxel_stage"] = vox.stage_name.clone().into();
        report["voxel_victory"] = vox.victory.into();
        report["voxel_mined"] = vox.mined_count.into();
        report["voxel_placed"] = vox.placed_count.into();
        report["voxel_lanterns"] = vox.lanterns_placed.into();
        report["voxel_night_mode"] = vox.night_mode.into();
        report["voxel_score"] = vox.score.into();
        report["voxel_time"] = vox.time_elapsed.into();
        if let Some(st) = &vox.stats {
            report["voxel_solid"] = st.solid_voxels.into();
            report["voxel_quads"] = st.emitted_quads.into();
            report["voxel_reduction_pct"] = (st.reduction_ratio * 100.0).into();
        }
    }
    if let Some(mus) = hud.museum() {
        report["museum_stage"] = mus.stage_name.clone().into();
        report["museum_victory"] = mus.victory.into();
        report["museum_inspected"] = mus.inspected_count().into();
        report["museum_total_exhibits"] = mus.inspected.len().into();
        report["museum_splat_scale"] = mus.splat_scale.into();
        report["museum_opacity_scale"] = mus.opacity_scale.into();
        report["museum_splat_count"] = mus.splat_count.into();
        report["museum_tuned"] = mus.tuned_params.into();
        report["museum_night_mode"] = mus.night_mode.into();
        report["museum_score"] = mus.score.into();
        report["museum_time"] = mus.time_elapsed.into();
    }
    if matches!(cfg.profile, SceneProfile::Effects | SceneProfile::Wave2 | SceneProfile::Wave3) {
        report["active_particles"] = stats.active_particles.into();
    }
    report["shadow_enabled"] = stats.shadow_enabled.into();
    println!("{report}");
    Ok(())
}

fn run() -> Result<(), String> {
    let mut cfg = parse_args()?;
    if let (Some(frames), Some(out_path)) = (cfg.smoke_frames, cfg.smoke_out.as_deref()) {
        return run_smoke(&cfg, frames, out_path);
    }

    let gpu = GpuDevice::new().map_err(|error| error.to_string())?;
    let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
    let (mut session, temp_guard) = mount_session(&cfg, &mut runtime)?;
    let supports_smooth_steer =
        cfg.game_mode && session.send(&mut runtime, "SteerRelease").is_ok();
    let records = RecordsStore::load(cfg.manifest_root.as_deref().unwrap_or(&cfg.project));
    let mut hud = HudState::new(build_hud_kind(&cfg, &records), session.backend());
    hud.entity_count = session.entity_count();
    apply_rally_handling(&mut session, &hud);
    apply_fps_aaa_visuals(&mut session, &hud);
    apply_garage_visuals(&mut session, &hud);
    step_garage_initial(&mut session, &mut hud);
    start_rally_grid(&mut session, &mut hud, &mut runtime);
    if cfg.profile.uses_interaction() {
        hud.interaction_controls = Some(session.interaction_controls());
    }

    let profile_uses_interaction = cfg.profile.uses_interaction();
    let audio_root = cfg
        .manifest_root
        .as_deref()
        .unwrap_or(&cfg.project);
    let mut scene_audio = if let Some(audio) = &cfg.audio {
        SceneAudio::load(audio_root, audio)?
    } else {
        None
    };
    apply_rally_audio(&mut scene_audio, &hud);
    let event_loop = EventLoop::new().map_err(|error| error.to_string())?;
    event_loop.listen_device_events(winit::event_loop::DeviceEvents::Always);
    let base_title = cfg
        .title
        .split(" — ")
        .next()
        .unwrap_or(&cfg.title)
        .to_owned();
    let title = cfg.title.clone();
    let initial_logical = [cfg.width, cfg.height];
    let projectile = cfg.projectile.take();
    let mut cfg = cfg;
    cfg.audio = None;
    let mut host = WindowHost {
        viewer: actor_view::Viewer::open(&cfg.project)?,
        base_title,
        title,
        initial_logical,
        window: None,
        target: None,
        blit: None,
        hud_quad: None,
        iced: None,
        runtime,
        session,
        hud,
        launch_cfg: cfg,
        supports_smooth_steer,
        left_held: false,
        right_held: false,
        active_steer: 0,
        physics_accum: 0.0,
        last_tick: Instant::now(),
        window_focused: false,
        raw_mouse_mode: RawMouseMode::Unknown,
        raw_relative_streak: 0,
        interaction: profile_uses_interaction.then(WindowInteraction::default),
        projectile,
        last_projectile: None,
        audio: scene_audio,
        records,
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

#[cfg(test)]
mod interaction_tests {
    use super::*;

    #[test]
    fn entity_manifest_search_is_directory_first_and_rejects_conflicting_formats() {
        let root = temp_module_dir("entity_formats");
        fs::create_dir(&root).unwrap();
        let _guard = TempDirGuard(Some(PrebuiltSource::TempPrepare(root.clone())));
        let src = root.join("src");
        fs::create_dir(&src).unwrap();
        assert_eq!(entity_manifest(&src, Some(&root)).unwrap(), None);

        let shared = root.join("entities.age3d.json5");
        fs::write(&shared, "{}").unwrap();
        assert_eq!(entity_manifest(&src, None).unwrap(), Some(shared.clone()));
        assert_eq!(entity_manifest(&src, Some(&root)).unwrap(), Some(shared));

        let local = src.join("entities.age3d.json");
        fs::write(&local, "{}").unwrap();
        fs::write(root.join("entities.age3d.atom"), "{}").unwrap();
        assert_eq!(entity_manifest(&src, Some(&root)).unwrap(), Some(local));
        let conflict = entity_manifest(&root, None).unwrap_err();
        assert!(conflict.contains("entities.age3d.json5") && conflict.contains("entities.age3d.atom"));

        let atom = src.join("entities.age3d.atom");
        fs::write(&atom, "{}").unwrap();
        let conflict = entity_manifest(&src, Some(&root)).unwrap_err();
        assert!(conflict.contains("conflicting entity manifests"));
        assert!(conflict.contains("entities.age3d.json") && conflict.contains("entities.age3d.atom"));
        let stage = root.join("stage");
        fs::create_dir(&stage).unwrap();
        let stage_atom = stage.join("entities.age3d.atom");
        fs::write(&stage_atom, "{}").unwrap();
        assert_eq!(entity_manifest(&stage, Some(&root)).unwrap(), Some(stage_atom));

        let local_at = stage.join("entities.age3d.at");
        fs::write(&local_at, "world {}").unwrap();
        let conflict = entity_manifest(&stage, None).unwrap_err();
        assert!(conflict.contains("entities.age3d.at, entities.age3d.atom"));
    }

    #[test]
    fn entity_manifest_data_is_not_an_auto_script_module() {
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/entity_atom");
        let modules = load_modules(&project).unwrap();
        assert_eq!(modules.len(), 1);
        assert_eq!(modules[0].0, "main");
        let sidecar = entity_manifest(&project, None).unwrap().unwrap();
        assert_eq!(sidecar, project.join("entities.age3d.at"));
        let world = agp::asset3d::world::World::load(&sidecar).unwrap();
        assert_eq!(world.stats().entities, 2);
        assert_eq!(world.stats().unique_assets, 1);
    }

    #[test]
    fn entity_manifest_atom_alias_and_json5_use_the_world_loader() {
        let root = temp_module_dir("entity_aliases");
        fs::create_dir(&root).unwrap();
        let _guard = TempDirGuard(Some(PrebuiltSource::TempPrepare(root.clone())));
        let atom = include_str!("../../examples/entity_atom/entities.age3d.at");
        let json5 = r#"{
            // Both descriptions share the same source.
            version: 1,
            entities: [
                {id: "west", asset: {source: "vane.age3d.at"}},
                {id: "east", asset: {source: "vane.age3d.at"}},
            ],
        }"#;
        for (ext, text) in [("atom", atom), ("json5", json5)] {
            let dir = root.join(ext);
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join(format!("entities.age3d.{ext}")), text).unwrap();
            fs::write(dir.join("vane.age3d.at"), include_str!("../../examples/entity_atom/vane.age3d.at")).unwrap();
            let sidecar = entity_manifest(&dir, None).unwrap().unwrap();
            let world = agp::asset3d::world::World::load(&sidecar).unwrap();
            assert_eq!(world.stats().entities, 2);
            assert_eq!(world.stats().unique_assets, 1);
        }
    }

    #[test]
    fn fps_locked_cursor_fallback_and_warp_suppression_work() {
        let now = Instant::now();
        let center = Vec2::new(640.0, 360.0);
        let window_size = Vec2::new(1280.0, 720.0);
        let mut cursor = Some(center);
        let mut ignore_warp = None;
        let mut last_warp_at = None;

        // Without confirmed raw MouseMotion, CursorMoved supplies scaled look delta inside center band
        let (delta, need_warp) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            &mut last_warp_at,
            None,
            None,
            RawMouseMode::Unknown,
            now,
            Vec2::new(670.0, 340.0),
            window_size,
            1.0,
            center,
            1.5,
            CURSOR_FALLBACK_BASE_SCALE,
            false,
        );
        assert!(!need_warp);
        let expected_x = 30.0 * CURSOR_FALLBACK_BASE_SCALE * 1.5;
        let expected_y = -20.0 * CURSOR_FALLBACK_BASE_SCALE * 1.5;
        assert!((delta.x - expected_x).abs() < 0.01);
        assert!((delta.y - expected_y).abs() < 0.01);

        // Moving past the 30% edge triggers a recenter warp without clobbering cursor baseline
        let (_, edge_warp) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            &mut last_warp_at,
            None,
            None,
            RawMouseMode::Unknown,
            now + Duration::from_millis(10),
            Vec2::new(1080.0, 340.0),
            window_size,
            1.0,
            center,
            1.5,
            CURSOR_FALLBACK_BASE_SCALE,
            false,
        );
        assert!(edge_warp);
        assert_eq!(ignore_warp, Some(center));

        // Synthetic warp event landing at center (within 12px) is absorbed cleanly and resets cursor
        let (warp_delta, warp_again) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            &mut last_warp_at,
            None,
            None,
            RawMouseMode::Unknown,
            now + Duration::from_millis(15),
            Vec2::new(642.0, 359.0),
            window_size,
            1.0,
            center,
            1.5,
            CURSOR_FALLBACK_BASE_SCALE,
            false,
        );
        assert_eq!(warp_delta, Vec2::ZERO);
        assert!(!warp_again);
        assert_eq!(ignore_warp, None);

        // Lock warmup window must suppress initial cursor burst
        let lock_grace = Some(now + Duration::from_millis(LOCK_WARMUP_MS));
        let (warmup_delta, warmup_warp) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            &mut last_warp_at,
            None,
            lock_grace,
            RawMouseMode::Unknown,
            now + Duration::from_millis(18),
            Vec2::new(720.0, 420.0),
            window_size,
            1.0,
            center,
            1.0,
            CURSOR_FALLBACK_BASE_SCALE,
            false,
        );
        assert_eq!(warmup_delta, Vec2::ZERO);
        assert!(!warmup_warp);

        // Huge cursor teleport (> FALLBACK_JUMP_DISCARD) in fallback must be rejected
        cursor = Some(center);
        let (spike_delta, _) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            &mut last_warp_at,
            None,
            None,
            RawMouseMode::Unknown,
            now + Duration::from_millis(120),
            Vec2::new(1050.0, 360.0),
            window_size,
            1.0,
            center,
            1.0,
            CURSOR_FALLBACK_BASE_SCALE,
            false,
        );
        assert_eq!(spike_delta, Vec2::ZERO);

        // Once RelativeConfirmed, CursorMoved NEVER contributes delta even after >5s idle,
        // and only requests silent recenter past the central 50% box (respecting warp cooldown).
        let (idle_suppressed, idle_warp) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            &mut last_warp_at,
            None,
            None,
            RawMouseMode::RelativeConfirmed,
            now + Duration::from_secs(5),
            Vec2::new(680.0, 390.0),
            window_size,
            1.0,
            center,
            1.0,
            CURSOR_FALLBACK_BASE_SCALE,
            false,
        );
        assert_eq!(idle_suppressed, Vec2::ZERO);
        assert!(!idle_warp);

        let (edge_suppressed, edge_recenter) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            &mut last_warp_at,
            None,
            None,
            RawMouseMode::RelativeConfirmed,
            now + Duration::from_secs(6),
            Vec2::new(1100.0, 390.0),
            window_size,
            1.0,
            center,
            1.0,
            CURSOR_FALLBACK_BASE_SCALE,
            false,
        );
        assert_eq!(edge_suppressed, Vec2::ZERO);
        assert!(edge_recenter);
    }

    #[test]
    fn fps_raw_mouse_sanitization_and_cs_scaling_work() {
        let mut mode = RawMouseMode::Unknown;
        let mut streak = 0u8;
        let normal = process_raw_mouse_motion(
            &mut mode,
            &mut streak,
            (10.0, -5.0),
            1.5,
            false,
            RAW_MOUSE_BASE_SCALE,
        );
        assert_eq!(mode, RawMouseMode::RelativeConfirmed);
        assert!((normal.x - 10.0 * RAW_MOUSE_BASE_SCALE * 1.5).abs() < 1e-4);
        assert!((normal.y - (-5.0 * RAW_MOUSE_BASE_SCALE * 1.5)).abs() < 1e-4);

        let inverted = process_raw_mouse_motion(
            &mut mode,
            &mut streak,
            (10.0, -5.0),
            1.0,
            true,
            RAW_MOUSE_BASE_SCALE,
        );
        assert!((inverted.y - (5.0 * RAW_MOUSE_BASE_SCALE)).abs() < 1e-4);

        // Non-finite inputs return zero without corrupting confirmed relative mode
        assert_eq!(
            process_raw_mouse_motion(
                &mut mode,
                &mut streak,
                (f64::NAN, 1.0),
                1.0,
                false,
                RAW_MOUSE_BASE_SCALE
            ),
            Vec2::ZERO
        );
        assert_eq!(mode, RawMouseMode::RelativeConfirmed);

        // Fast 250-count flick is clamped to RAW_MOUSE_EVENT_CLAMP (still RelativeConfirmed because y < 0)
        let flick = process_raw_mouse_motion(
            &mut mode,
            &mut streak,
            (250.0, -250.0),
            1.0,
            false,
            RAW_MOUSE_BASE_SCALE,
        );
        let expected_clamp = RAW_MOUSE_EVENT_CLAMP * RAW_MOUSE_BASE_SCALE;
        assert!((flick.x - expected_clamp).abs() < 1e-4);
        assert!((flick.y - (-expected_clamp)).abs() < 1e-4);
        assert_eq!(mode, RawMouseMode::RelativeConfirmed);

        // Sudden non-negative >600 absolute coordinate demotes RelativeConfirmed -> AbsoluteRejected
        assert_eq!(
            process_raw_mouse_motion(
                &mut mode,
                &mut streak,
                (1200.0, 900.0),
                1.0,
                false,
                RAW_MOUSE_BASE_SCALE
            ),
            Vec2::ZERO
        );
        assert_eq!(mode, RawMouseMode::AbsoluteRejected);
    }

    #[test]
    fn fps_absolute_raw_input_rejects_and_falls_back_to_cursor_moved() {
        let mut mode = RawMouseMode::Unknown;
        let mut streak = 0u8;
        // winit Windows bug emits 0..65535 absolute coords when MOUSE_MOVE_ABSOLUTE is set
        let first = process_raw_mouse_motion(
            &mut mode,
            &mut streak,
            (32768.0, 32768.0),
            1.0,
            false,
            RAW_MOUSE_BASE_SCALE,
        );
        assert_eq!(first, Vec2::ZERO);
        assert_eq!(mode, RawMouseMode::AbsoluteRejected);

        // Subsequent absolute packets remain rejected even if small deltas appear
        let next_abs = process_raw_mouse_motion(
            &mut mode,
            &mut streak,
            (32800.0, 32750.0),
            1.0,
            false,
            RAW_MOUSE_BASE_SCALE,
        );
        assert_eq!(next_abs, Vec2::ZERO);
        assert_eq!(mode, RawMouseMode::AbsoluteRejected);

        // CursorMoved smoothly drives camera under AbsoluteRejected, and stays jump-free if SetCursorPos is ignored by RDP
        let now = Instant::now();
        let center = Vec2::new(640.0, 360.0);
        let window_size = Vec2::new(1280.0, 720.0);
        let mut cursor = Some(Vec2::new(1050.0, 360.0));
        let mut ignore_warp = None;
        let mut last_warp_at = None;

        // Near edge triggers warp request
        let (d1, warp1) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            &mut last_warp_at,
            None,
            None,
            mode,
            now,
            Vec2::new(1060.0, 365.0),
            window_size,
            1.0,
            center,
            1.0,
            CURSOR_FALLBACK_BASE_SCALE,
            false,
        );
        assert!(warp1);
        assert!((d1.x - 10.0 * CURSOR_FALLBACK_BASE_SCALE).abs() < 1e-3);
        assert!((d1.y - 5.0 * CURSOR_FALLBACK_BASE_SCALE).abs() < 1e-3);
        assert_eq!(cursor, Some(Vec2::new(1060.0, 365.0)));

        // RDP ignores SetCursorPos: next event arrives +2px away near edge -> exact +2px delta, ZERO phantom jump, no warp spam
        let (d2, warp2) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            &mut last_warp_at,
            None,
            None,
            mode,
            now + Duration::from_millis(16),
            Vec2::new(1062.0, 365.0),
            window_size,
            1.0,
            center,
            1.0,
            CURSOR_FALLBACK_BASE_SCALE,
            false,
        );
        assert!(!warp2);
        assert!((d2.x - 2.0 * CURSOR_FALLBACK_BASE_SCALE).abs() < 1e-3);
        assert!(d2.y.abs() < 1e-3);
    }

    #[test]
    fn fps_unclip_grab_mode_streak_suppression_and_warp_recovery_work() {
        assert_eq!(desired_cursor_grab(RawMouseMode::Unknown, true), CursorGrabMode::None);
        assert_eq!(
            desired_cursor_grab(RawMouseMode::AbsoluteRejected, true),
            CursorGrabMode::None
        );
        assert_eq!(
            desired_cursor_grab(RawMouseMode::RelativeConfirmed, true),
            CursorGrabMode::Locked
        );
        assert_eq!(
            desired_cursor_grab(RawMouseMode::RelativeConfirmed, false),
            CursorGrabMode::None
        );

        // Two positive small raw packets confirm RelativeConfirmed on packet #2
        let mut mode = RawMouseMode::Unknown;
        let mut streak = 0u8;
        let _ = process_raw_mouse_motion(&mut mode, &mut streak, (4.0, 2.0), 1.0, false, RAW_MOUSE_BASE_SCALE);
        assert_eq!(mode, RawMouseMode::Unknown);
        assert_eq!(streak, 1);
        let _ = process_raw_mouse_motion(&mut mode, &mut streak, (3.0, 1.0), 1.0, false, RAW_MOUSE_BASE_SCALE);
        assert_eq!(mode, RawMouseMode::RelativeConfirmed);

        // Single negative small packet confirms immediately
        let mut neg_mode = RawMouseMode::Unknown;
        let mut neg_streak = 0u8;
        let _ = process_raw_mouse_motion(
            &mut neg_mode,
            &mut neg_streak,
            (-3.0, 1.0),
            1.0,
            false,
            RAW_MOUSE_BASE_SCALE,
        );
        assert_eq!(neg_mode, RawMouseMode::RelativeConfirmed);

        let now = Instant::now();
        let center = Vec2::new(640.0, 360.0);
        let window_size = Vec2::new(1280.0, 720.0);

        // During Unknown with recent raw motion (10ms ago), CursorMoved returns Vec2::ZERO (no double counting)
        let mut cursor = Some(center);
        let mut ignore_warp = None;
        let mut last_warp_at = None;
        let (double_count_guard, _) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            &mut last_warp_at,
            Some(now - Duration::from_millis(10)),
            None,
            RawMouseMode::Unknown,
            now,
            Vec2::new(660.0, 370.0),
            window_size,
            1.0,
            center,
            1.0,
            CURSOR_FALLBACK_BASE_SCALE,
            false,
        );
        assert_eq!(double_count_guard, Vec2::ZERO);

        // When last_raw_motion_at is None (touchpad / WM_MOUSEMOVE-only), CursorMoved drives camera look immediately
        let (touchpad_delta, _) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            &mut last_warp_at,
            None,
            None,
            RawMouseMode::Unknown,
            now + Duration::from_millis(20),
            Vec2::new(680.0, 370.0),
            window_size,
            1.0,
            center,
            1.0,
            CURSOR_FALLBACK_BASE_SCALE,
            false,
        );
        assert!((touchpad_delta.x - 20.0 * CURSOR_FALLBACK_BASE_SCALE).abs() < 1e-3);

        // Vertical warp landing slightly offset from center is absorbed without camera kickback
        cursor = Some(Vec2::new(640.0, 580.0));
        ignore_warp = Some(center);
        last_warp_at = Some(now);
        let (vertical_warp_delta, _) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            &mut last_warp_at,
            None,
            None,
            RawMouseMode::AbsoluteRejected,
            now + Duration::from_millis(15),
            Vec2::new(640.0, 378.0),
            window_size,
            1.0,
            center,
            1.0,
            CURSOR_FALLBACK_BASE_SCALE,
            false,
        );
        assert_eq!(vertical_warp_delta, Vec2::ZERO);
        assert_eq!(ignore_warp, None);

        // Stale ignore_warp_pos expires after FALLBACK_WARP_EXPIRE_MS so RDP never drops normal motion near center
        cursor = Some(Vec2::new(638.0, 360.0));
        ignore_warp = Some(center);
        last_warp_at = Some(now);
        let (expired_delta, _) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            &mut last_warp_at,
            None,
            None,
            RawMouseMode::AbsoluteRejected,
            now + Duration::from_millis(FALLBACK_WARP_EXPIRE_MS + 10),
            Vec2::new(641.0, 360.0),
            window_size,
            1.0,
            center,
            1.0,
            CURSOR_FALLBACK_BASE_SCALE,
            false,
        );
        assert!((expired_delta.x - 3.0 * CURSOR_FALLBACK_BASE_SCALE).abs() < 1e-3);
        assert_eq!(ignore_warp, None);
    }

    #[test]
    fn overlay_assignment_matches_director_rival_cars() {
        let cars: Vec<CarEntry> = [
            "coral_arrow",
            "laferrari",
            "lambo_aventador_svj",
            "bugatti_veyron",
            "yangwang_u9_xtreme",
            "xiaomi_su7_ultra",
        ]
        .into_iter()
        .map(|id| CarEntry {
            id: id.to_owned(),
            name: id.to_owned(),
            maker: "Maker".into(),
            class: "S2".into(),
            model: format!("assets/cars/{id}.glb"),
            wheel: format!("assets/cars/{id}-wheel.glb"),
            color: [0.5, 0.5, 0.5],
            stats: race::CarStats::default(),
            ratings: race::CarRatings::default(),
            handling: None,
            audio: race::CarAudioSpec {
                engine: "v8".into(),
                pitch: 1.0,
            },
        })
        .collect();
        let samples: Vec<[f32; 5]> = (0..32)
            .map(|i| {
                let th = std::f32::consts::TAU * (i as f32 / 32.0);
                [-40.0 + 40.0 * th.cos(), 0.3, 40.0 * th.sin(), 0.0, 8.5]
            })
            .collect();
        let rally_manifest: RallyManifest = serde_json::from_value(serde_json::json!({
            "total_laps": 3,
            "spawn_position": [0.0, 0.78, 4.0],
            "spawn_yaw": 0.0,
            "rival_nodes": ["rival_1", "rival_2", "rival_3", "rival_4", "rival_5"],
            "field_size": 6,
            "ai_rivals": true,
            "track": { "samples": samples }
        }))
        .unwrap();
        let seed = 7u64;
        let selected = "laferrari";
        let director = race::RaceDirector::from_manifest(
            &rally_manifest,
            &[],
            &cars,
            Some(selected),
            seed,
            None,
            agp::gameplay3d::racing::Difficulty::Normal,
        )
        .unwrap();
        let cfg = LaunchConfig {
            project: PathBuf::from("."),
            manifest_root: None,
            profile: SceneProfile::Wave2,
            backend: BackendKind::Av,
            ac_load: None,
            a2r_load: None,
            width: 1280,
            height: 720,
            title: "test".into(),
            game_mode: false,
            hud_choice: HudChoice::Rally,
            rally: Some(rally_manifest),
            fps: None,
            action: None,
            voxel: None,
            museum: None,
            stages: Vec::new(),
            drivers: Vec::new(),
            cars,
            selected_car: Some(selected.to_owned()),
            garage: None,
            start_in_garage: false,
            active_stage: 0,
            steer_sens: SteeringSensitivity::Medium,
            camera_mode: RallyCameraMode::Chase,
            seed,
            grid_slot: None,
            difficulty: agp::gameplay3d::racing::Difficulty::Normal,
            projectile: None,
            audio: None,
            smoke_frames: None,
            smoke_out: None,
            smoke_hit: false,
            smoke_rally_drive: false,
            smoke_rally_autopilot: false,
            smoke_fps_autopilot: false,
            smoke_action_autopilot: false,
            smoke_voxel_autopilot: false,
            smoke_museum_autopilot: false,
            smoke_garage: false,
            smoke_garage_cycle: false,
            smoke_flow: false,
        };
        let overrides = build_rally_resource_overrides(&cfg).unwrap();
        assert_eq!(overrides["racer"], "assets/cars/laferrari.glb");
        assert_eq!(overrides["racer_wheel"], "assets/cars/laferrari-wheel.glb");
        let rival_ids = director.rival_cars();
        assert_eq!(rival_ids.len(), 5);
        for (idx, rid) in rival_ids.iter().enumerate() {
            let k = idx + 1;
            assert_eq!(overrides[&format!("rival_car_{k}")], format!("assets/cars/{rid}.glb"));
            assert_eq!(
                overrides[&format!("rival_wheel_{k}")],
                format!("assets/cars/{rid}-wheel.glb")
            );
        }
    }

    #[test]
    fn garage_entry_rule_preserves_direct_stage_and_smoke_flags() {
        assert_eq!(
            should_start_in_garage(true, true, false, false, None, false, false).unwrap(),
            true
        );
        assert_eq!(
            should_start_in_garage(true, true, true, true, None, false, false).unwrap(),
            true
        );
        assert_eq!(
            should_start_in_garage(true, true, false, true, None, false, false).unwrap(),
            false
        );
        assert_eq!(
            should_start_in_garage(true, true, false, false, Some(30), true, false).unwrap(),
            false
        );
        assert_eq!(
            should_start_in_garage(true, true, false, false, Some(20), false, false).unwrap(),
            false
        );
        assert_eq!(
            should_start_in_garage(true, true, false, false, Some(20), false, true).unwrap(),
            true
        );
        assert!(should_start_in_garage(false, true, true, false, None, false, false).is_err());
    }
}
