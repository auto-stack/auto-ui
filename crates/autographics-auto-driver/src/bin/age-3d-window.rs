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
use iced::widget::{column, container, row, stack, text, Space};
use iced::{Alignment, Background, Border, Color, Length, Padding};
use iced_wgpu::core::Size;
use iced_wgpu::wgpu;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

#[path = "age_3d_window/action.rs"]
mod action;
#[path = "age_3d_window/audio.rs"]
mod audio;
#[path = "age_3d_window/fps.rs"]
mod fps;
#[path = "age_3d_window/museum.rs"]
mod museum;
#[path = "age_3d_window/voxel.rs"]
mod voxel;
use action::{ActionHudState, ActionManifest};
use audio::{SceneAudio, SceneAudioManifest};
use fps::{FpsHudState, FpsManifest};
use museum::{MuseumHudState, MuseumManifest};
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

fn default_total_laps() -> u32 {
    3
}

fn default_spawn_position() -> [f32; 3] {
    [0.0, 1.03, -12.0]
}

fn default_rival_nodes() -> Vec<String> {
    vec![
        "rival_1".to_owned(),
        "rival_2".to_owned(),
        "rival_3".to_owned(),
    ]
}

#[derive(Clone, serde::Deserialize)]
struct RallyCheckpoint {
    sensor: String,
    position: [f32; 3],
    #[serde(default)]
    yaw: f32,
}

#[derive(Clone, serde::Deserialize)]
struct RallyManifest {
    #[serde(default = "default_total_laps")]
    total_laps: u32,
    #[serde(default = "default_spawn_position")]
    spawn_position: [f32; 3],
    #[serde(default)]
    spawn_yaw: f32,
    #[serde(default)]
    waypoints: Vec<[f32; 3]>,
    #[serde(default)]
    checkpoints: Vec<RallyCheckpoint>,
    #[serde(default = "default_rival_nodes")]
    rival_nodes: Vec<String>,
}

#[derive(Clone, serde::Deserialize)]
struct RallyStageEntry {
    id: String,
    name: String,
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
    active_stage: usize,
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

#[derive(Clone)]
enum GameHudKind {
    Standard,
    LegacyTunnel,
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
            Self::Rally(_) => "rally",
            Self::Fps(_) => "fps",
            Self::Action(_) => "action",
            Self::Voxel(_) => "voxel",
            Self::Museum(_) => "museum",
        }
    }
}

#[derive(Clone)]
struct RallyHudState {
    total_laps: u32,
    spawn_position: Vec3,
    spawn_yaw: f32,
    waypoints: Vec<Vec3>,
    checkpoints: Vec<RallyCheckpoint>,
    rival_nodes: Vec<String>,
    min_xz: [f32; 2],
    span_xz: f32,
    waypoints_2d: Vec<[f32; 2]>,
    player_2d: [f32; 2],
    rivals_2d: Vec<[f32; 2]>,
    countdown_timer: f32,
    last_countdown_step: i32,
    countdown_done: bool,
    lap: u32,
    sector: usize,
    lap_time: f32,
    best_lap: Option<f32>,
    total_time: f32,
    finished: bool,
    place: u32,
    speed_kmh: f32,
    signed_speed_mps: f32,
    peak_speed_kmh: f32,
    smoothed_steer: f32,
    gear: u8,
    rpm_norm: f32,
    drift_charge: f32,
    drift_tier: u8,
    drift_peak: f32,
    nitro: f32,
    boost_timer: f32,
    manual_boost_active: bool,
    prev_handbrake: bool,
    offtrack_timer: f32,
    event_cursor: u64,
    last_safe_pos: Vec3,
    last_safe_yaw: f32,
    last_checkpoint_time: f32,
    rival_laps: Vec<u32>,
    rival_prev_frac: Vec<f32>,
    stage_name: String,
    stage_difficulty: String,
    stage_index: usize,
    stage_count: usize,
    wall_hits: u32,
    respawns: u32,
}

impl RallyHudState {
    fn from_manifest(manifest: Option<&RallyManifest>) -> Self {
        let total_laps = manifest.map_or(3, |m| m.total_laps.max(1));
        let spawn_position = manifest
            .map(|m| Vec3::from_array(m.spawn_position))
            .unwrap_or_else(|| Vec3::new(0.0, 1.03, -12.0));
        let spawn_yaw = manifest.map_or(0.0, |m| m.spawn_yaw);
        let waypoints: Vec<Vec3> = manifest
            .map(|m| m.waypoints.iter().copied().map(Vec3::from_array).collect())
            .filter(|w: &Vec<Vec3>| !w.is_empty())
            .unwrap_or_else(|| {
                vec![
                    Vec3::new(0.0, 0.3, -12.0),
                    Vec3::new(0.0, 0.3, 4.0),
                    Vec3::new(0.0, 3.0, 22.0),
                    Vec3::new(10.0, 3.0, 34.0),
                    Vec3::new(18.0, 0.3, 14.0),
                    Vec3::new(18.0, 0.3, -10.0),
                    Vec3::new(9.0, 0.3, -14.0),
                ]
            });
        let checkpoints = manifest
            .map(|m| m.checkpoints.clone())
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| {
                vec![
                    RallyCheckpoint { sensor: "boost_zone".into(), position: [0.0, 0.85, -3.63], yaw: 0.0 },
                    RallyCheckpoint { sensor: "cliff_zone".into(), position: [8.8, 3.3, 33.6], yaw: -1.57 },
                    RallyCheckpoint { sensor: "harbor_zone".into(), position: [18.0, 0.85, -5.0], yaw: 3.14 },
                    RallyCheckpoint { sensor: "grid_zone".into(), position: [0.0, 0.85, -13.1], yaw: 0.0 },
                ]
            });
        let rival_nodes = manifest
            .map(|m| m.rival_nodes.clone())
            .unwrap_or_else(default_rival_nodes);

        let (min_xz, span_xz) = compute_minimap_bounds(&waypoints);
        let waypoints_2d = waypoints
            .iter()
            .map(|p| normalize_minimap_point(*p, min_xz, span_xz))
            .collect();
        let player_2d = normalize_minimap_point(spawn_position, min_xz, span_xz);

        Self {
            total_laps,
            spawn_position,
            spawn_yaw,
            waypoints,
            checkpoints,
            rival_nodes,
            min_xz,
            span_xz,
            waypoints_2d,
            player_2d,
            rivals_2d: Vec::new(),
            countdown_timer: 3.0,
            last_countdown_step: 4,
            countdown_done: false,
            lap: 1,
            sector: 0,
            lap_time: 0.0,
            best_lap: None,
            total_time: 0.0,
            finished: false,
            place: 1,
            speed_kmh: 0.0,
            signed_speed_mps: 0.0,
            peak_speed_kmh: 0.0,
            smoothed_steer: 0.0,
            gear: 1,
            rpm_norm: 0.0,
            drift_charge: 0.0,
            drift_tier: 0,
            drift_peak: 0.0,
            nitro: 0.55,
            boost_timer: 0.0,
            manual_boost_active: false,
            prev_handbrake: false,
            offtrack_timer: 0.0,
            event_cursor: 0,
            last_safe_pos: spawn_position,
            last_safe_yaw: spawn_yaw,
            last_checkpoint_time: 0.0,
            rival_laps: Vec::new(),
            rival_prev_frac: Vec::new(),
            stage_name: String::new(),
            stage_difficulty: String::new(),
            stage_index: 0,
            stage_count: 1,
            wall_hits: 0,
            respawns: 0,
        }
    }

    fn set_stage_meta(&mut self, index: usize, count: usize, name: &str, difficulty: &str) {
        self.stage_index = index;
        self.stage_count = count.max(1);
        self.stage_name = name.to_owned();
        self.stage_difficulty = difficulty.to_owned();
    }

    fn reset(&mut self) {
        self.countdown_timer = 3.0;
        self.last_countdown_step = 4;
        self.countdown_done = false;
        self.lap = 1;
        self.sector = 0;
        self.lap_time = 0.0;
        self.total_time = 0.0;
        self.finished = false;
        self.place = 1;
        self.speed_kmh = 0.0;
        self.signed_speed_mps = 0.0;
        self.peak_speed_kmh = 0.0;
        self.smoothed_steer = 0.0;
        self.gear = 1;
        self.rpm_norm = 0.0;
        self.drift_charge = 0.0;
        self.drift_tier = 0;
        self.drift_peak = 0.0;
        self.nitro = 0.55;
        self.boost_timer = 0.0;
        self.manual_boost_active = false;
        self.prev_handbrake = false;
        self.offtrack_timer = 0.0;
        self.event_cursor = 0;
        self.last_safe_pos = self.spawn_position;
        self.last_safe_yaw = self.spawn_yaw;
        self.last_checkpoint_time = 0.0;
        self.rival_laps.clear();
        self.rival_prev_frac.clear();
        self.wall_hits = 0;
        self.respawns = 0;
        self.player_2d = normalize_minimap_point(self.spawn_position, self.min_xz, self.span_xz);
        self.rivals_2d.clear();
    }

    fn track_fraction(&self, pos: Vec3) -> f32 {
        let count = self.waypoints.len();
        if count == 0 {
            return 0.0;
        }
        let mut best_idx = 0usize;
        let mut best_d2 = f32::MAX;
        for (idx, wp) in self.waypoints.iter().enumerate() {
            let dx = pos.x - wp.x;
            let dy = pos.y - wp.y;
            let dz = pos.z - wp.z;
            let d2 = dx * dx + dz * dz + 4.0 * dy * dy;
            if d2 < best_d2 {
                best_d2 = d2;
                best_idx = idx;
            }
        }
        best_idx as f32 / count as f32
    }

    fn update_ranking(&mut self, player_pos: Vec3, rival_positions: &[Vec3]) {
        self.player_2d = normalize_minimap_point(player_pos, self.min_xz, self.span_xz);
        self.rivals_2d = rival_positions
            .iter()
            .map(|p| normalize_minimap_point(*p, self.min_xz, self.span_xz))
            .collect();

        if self.rival_laps.len() != rival_positions.len() {
            self.rival_laps.resize(rival_positions.len(), 0);
            self.rival_prev_frac.resize(rival_positions.len(), 0.0);
            for (i, pos) in rival_positions.iter().enumerate() {
                self.rival_prev_frac[i] = self.track_fraction(*pos);
            }
        }
        if self.finished {
            return;
        }

        let sector_count = self.checkpoints.len().max(1) as f32;
        let player_frac = self.track_fraction(player_pos);
        let effective_frac = if self.sector + 1 >= self.checkpoints.len() && player_frac < 0.25 {
            0.96 + player_frac * 0.16
        } else {
            (self.sector as f32 / sector_count).max(player_frac)
        };
        let player_score = (self.lap.saturating_sub(1) as f32) + effective_frac;
        let mut ahead = 0u32;
        for (i, pos) in rival_positions.iter().enumerate() {
            let cur_frac = self.track_fraction(*pos);
            let prev_frac = self.rival_prev_frac[i];
            if prev_frac > 0.75 && cur_frac < 0.25 {
                self.rival_laps[i] += 1;
            }
            self.rival_prev_frac[i] = cur_frac;
            let rival_score = self.rival_laps[i] as f32 + cur_frac;
            if rival_score > player_score {
                ahead += 1;
            }
        }
        self.place = 1 + ahead;
    }

    fn apply_sensor_event(&mut self, sensor: &str) -> Option<(&'static str, &'static str)> {
        if self.finished {
            return None;
        }
        if sensor == "boost_pad" || sensor.starts_with("boost_pad_") {
            self.boost_timer = self.boost_timer.max(1.05);
            self.nitro = (self.nitro + 0.18).min(1.0);
            return Some(("BOOST PAD!", "boost"));
        }
        let expected = self.checkpoints.get(self.sector)?;
        if sensor == expected.sensor {
            self.last_safe_pos = Vec3::from_array(expected.position);
            self.last_safe_yaw = expected.yaw;
            if sensor == "boost_zone" {
                self.boost_timer = self.boost_timer.max(1.1);
                self.nitro = (self.nitro + 0.22).min(1.0);
            }
            if self.sector + 1 < self.checkpoints.len() {
                self.sector += 1;
                return Some((
                    if sensor == "boost_zone" {
                        "BOOST ZONE!"
                    } else {
                        "CHECKPOINT!"
                    },
                    if sensor == "boost_zone" {
                        "boost"
                    } else {
                        "checkpoint"
                    },
                ));
            } else {
                let completed_time = self.lap_time.max(0.01);
                self.best_lap = Some(match self.best_lap {
                    Some(prev) => prev.min(completed_time),
                    None => completed_time,
                });
                self.sector = 0;
                self.lap_time = 0.0;
                if self.lap >= self.total_laps {
                    self.finished = true;
                    return Some(("FINISH!", "finish"));
                }
                self.lap += 1;
                return Some((
                    if self.lap == self.total_laps {
                        "FINAL LAP!"
                    } else {
                        "NEW LAP!"
                    },
                    "checkpoint",
                ));
            }
        }
        None
    }
}

fn compute_minimap_bounds(points: &[Vec3]) -> ([f32; 2], f32) {
    if points.is_empty() {
        return ([-20.0, -20.0], 40.0);
    }
    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    let mut min_z = f32::MAX;
    let mut max_z = f32::MIN;
    for p in points {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_z = min_z.min(p.z);
        max_z = max_z.max(p.z);
    }
    let span = (max_x - min_x).max(max_z - min_z).max(8.0);
    let pad = span * 0.14;
    ([min_x - pad, min_z - pad], span + pad * 2.0)
}

fn normalize_minimap_point(point: Vec3, min_xz: [f32; 2], span_xz: f32) -> [f32; 2] {
    [
        ((point.x - min_xz[0]) / span_xz).clamp(0.03, 0.97),
        ((point.z - min_xz[1]) / span_xz).clamp(0.03, 0.97),
    ]
}

fn format_race_time(seconds: f32) -> String {
    let clamped = seconds.max(0.0);
    let mins = (clamped / 60.0).floor() as u32;
    let secs = clamped % 60.0;
    format!("{mins:02}:{secs:05.2}")
}

fn ordinal_place(place: u32) -> &'static str {
    match place {
        1 => "1ST",
        2 => "2ND",
        3 => "3RD",
        4 => "4TH",
        _ => "5TH+",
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
    interaction_controls: Option<&'static str>,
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
            interaction_controls: None,
        };
        if game_mode {
            s.toast = Some(("ASTEROID TUNNEL RUNNER - HOLD [LEFT]/[RIGHT] TO STEER".to_owned(), 2.4));
        } else if matches!(s.kind, GameHudKind::Rally(_)) {
            s.toast = Some(("GET READY — HOLD [W] AT GO FOR LAUNCH BOOST!".to_owned(), 2.5));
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
            self.toast = Some(("RACE RESTARTED — 3..2..1..".to_owned(), 1.8));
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

    fn rally_prepare_input(
        &mut self,
        dt: f32,
        throttle_held: f32,
        steer_held: f32,
        _brake_held: bool,
        handbrake_held: bool,
        nitro_held: bool,
        audio: &mut Option<SceneAudio>,
    ) -> PhysicsInput {
        let mut toast_msg: Option<(&'static str, f32)> = None;
        let mut play_countdown: Option<bool> = None;
        let mut play_boost = false;

        let input = {
            let Some(rally) = self.rally_mut() else {
                return PhysicsInput {
                    forward: throttle_held,
                    strafe: steer_held,
                    jump: false,
                    brake: false,
                    handbrake: handbrake_held,
                    boost: 0.0,
                };
            };

            if !rally.countdown_done {
                rally.countdown_timer = (rally.countdown_timer - dt).max(0.0);
                let step = rally.countdown_timer.ceil() as i32;
                if step != rally.last_countdown_step && step > 0 {
                    rally.last_countdown_step = step;
                    play_countdown = Some(false);
                }
                if rally.countdown_timer <= 0.0 {
                    rally.countdown_done = true;
                    rally.last_countdown_step = 0;
                    play_countdown = Some(true);
                    if throttle_held > 0.2 {
                        rally.boost_timer = rally.boost_timer.max(0.65);
                        toast_msg = Some(("LAUNCH BOOST!", 1.2));
                        play_boost = true;
                    } else {
                        toast_msg = Some(("GO!", 0.9));
                    }
                }
                rally.smoothed_steer = 0.0;
                PhysicsInput {
                    forward: 0.0,
                    strafe: 0.0,
                    jump: false,
                    brake: true,
                    handbrake: false,
                    boost: 0.0,
                }
            } else if rally.finished {
                rally.smoothed_steer = 0.0;
                PhysicsInput {
                    forward: 0.0,
                    strafe: 0.0,
                    jump: false,
                    brake: true,
                    handbrake: false,
                    boost: 0.0,
                }
            } else {
                rally.lap_time += dt;
                rally.total_time += dt;

                // Clean Brake -> Reverse state machine: brake when moving forward,
                // release brake once slowed/stopped to engage full-power reverse.
                let (out_throttle, out_brake) = if throttle_held > 0.05 {
                    if rally.signed_speed_mps < -1.0 {
                        (0.0, true)
                    } else {
                        (throttle_held, false)
                    }
                } else if throttle_held < -0.05 {
                    if rally.signed_speed_mps > 1.2 {
                        (0.0, true)
                    } else {
                        (-0.88, false)
                    }
                } else {
                    (0.0, false)
                };

                // Progressive non-linear steering ramp + speed attenuation with crisp cornering authority.
                let steer_target = steer_held.clamp(-1.0, 1.0);
                let reversing_steer = rally.smoothed_steer.abs() > 0.05
                    && steer_target.signum() != rally.smoothed_steer.signum();
                let ramp_rate = if steer_target.abs() < 0.05 || reversing_steer {
                    10.5
                } else {
                    5.5
                };
                let max_delta = ramp_rate * dt;
                let delta = (steer_target - rally.smoothed_steer).clamp(-max_delta, max_delta);
                rally.smoothed_steer = (rally.smoothed_steer + delta).clamp(-1.0, 1.0);

                let shaped_steer =
                    rally.smoothed_steer.signum() * rally.smoothed_steer.abs().powf(1.25);
                let abs_speed = rally.signed_speed_mps.abs();
                let base_scale =
                    (1.0 - (abs_speed / 44.0).clamp(0.0, 1.0) * 0.64).clamp(0.36, 1.0);
                let speed_scale = if handbrake_held {
                    base_scale.max(0.52)
                } else {
                    base_scale
                };
                let out_steer = shaped_steer * speed_scale;

                // Drift charge & Mini-Turbo release
                let is_drifting = handbrake_held
                    && rally.speed_kmh > 14.0
                    && (steer_held.abs() > 0.1 || rally.drift_charge > 0.05);
                if is_drifting {
                    let charge_rate = 0.72 + 0.55 * steer_held.abs();
                    rally.drift_charge = (rally.drift_charge + charge_rate * dt).min(2.0);
                    rally.drift_tier = if rally.drift_charge >= 1.45 {
                        2
                    } else if rally.drift_charge >= 0.65 {
                        1
                    } else {
                        0
                    };
                } else {
                    if rally.prev_handbrake && rally.drift_tier > 0 {
                        if rally.drift_tier == 2 {
                            rally.boost_timer = rally.boost_timer.max(1.55);
                            rally.nitro = (rally.nitro + 0.32).min(1.0);
                            toast_msg = Some(("SUPER-TURBO!!", 1.1));
                        } else {
                            rally.boost_timer = rally.boost_timer.max(0.85);
                            rally.nitro = (rally.nitro + 0.16).min(1.0);
                            toast_msg = Some(("MINI-TURBO!", 0.9));
                        }
                        play_boost = true;
                    }
                    rally.drift_charge = 0.0;
                    rally.drift_tier = 0;
                }
                rally.prev_handbrake = handbrake_held;

                // Manual Nitro spending
                rally.manual_boost_active = false;
                if nitro_held && rally.nitro >= 0.05 && out_throttle > 0.0 {
                    if rally.nitro >= 0.20 || rally.boost_timer > 0.0 {
                        rally.nitro = (rally.nitro - 0.42 * dt).max(0.0);
                        rally.manual_boost_active = true;
                        if rally.boost_timer <= 0.05 {
                            play_boost = true;
                        }
                        rally.boost_timer = rally.boost_timer.max(0.18);
                    }
                }

                let boost_val = if rally.boost_timer > 0.0 {
                    rally.boost_timer = (rally.boost_timer - dt).max(0.0);
                    1.0
                } else {
                    0.0
                };

                PhysicsInput {
                    forward: out_throttle,
                    strafe: out_steer,
                    jump: false,
                    brake: out_brake,
                    handbrake: handbrake_held,
                    boost: boost_val,
                }
            }
        };

        if let Some((msg, ttl)) = toast_msg {
            self.toast = Some((msg.to_owned(), ttl));
        }
        if let Some(audio) = audio {
            if let Some(go) = play_countdown {
                audio.play_countdown(go);
            }
            if play_boost {
                audio.play_boost();
            }
        }
        input
    }

    fn rally_sync_scene(
        &mut self,
        dt: f32,
        scene: &mut LightingEnvSession,
        runtime: &mut SurfaceRuntime,
        audio: &mut Option<SceneAudio>,
    ) {
        let mut toast_msg: Option<(String, f32)> = None;
        let mut sound_boost = false;
        let mut sound_checkpoint = false;
        let mut sound_collision = false;
        let mut sound_finish = false;
        let mut respawn: Option<(Vec3, f32)> = None;

        let telemetry: Option<VehicleTelemetry> = scene.vehicle_telemetry();
        let cursor = self.rally().map_or(0, |r| r.event_cursor);
        let (next_cursor, events) = scene.physics_events_since(cursor);
        let rival_positions: Vec<Vec3> = self
            .rally()
            .map(|r| {
                r.rival_nodes
                    .iter()
                    .filter_map(|name| scene.node_world_position(name))
                    .collect()
            })
            .unwrap_or_default();

        if let Some(rally) = self.rally_mut() {
            rally.event_cursor = next_cursor;
            if let Some(tel) = telemetry {
                rally.signed_speed_mps = tel.speed;
                let kmh = (tel.speed.abs() * 3.6).min(240.0);
                rally.speed_kmh = kmh;
                rally.peak_speed_kmh = rally.peak_speed_kmh.max(kmh);
                let (gear, rpm_norm, _) = agp::physics3d::arcade_gear_curve(tel.speed.abs());
                rally.gear = gear;
                rally.rpm_norm = rpm_norm;
                rally.drift_peak = rally.drift_peak.max(tel.drift_ratio);
                rally.update_ranking(tel.position, &rival_positions);

                if let Some(audio) = audio {
                    audio.drive_geared(tel.speed, rally.gear, rally.rpm_norm);
                    audio.update_drift(tel.drift_ratio);
                }

                let offtrack = tel.position.y < -1.8
                    || (rally.countdown_done
                        && tel.grounded_wheels <= 1
                        && (tel.speed.abs() < 4.0 || tel.position.y < 0.25));
                if offtrack {
                    rally.offtrack_timer += dt;
                    if rally.offtrack_timer >= 1.2 {
                        respawn = Some((rally.last_safe_pos, rally.last_safe_yaw));
                        rally.offtrack_timer = 0.0;
                        rally.respawns += 1;
                    }
                } else {
                    rally.offtrack_timer = 0.0;
                }
            }

            for ev in &events {
                if ev.kind == "TriggerEnter" && ev.second.name == "car" {
                    if let Some((msg, kind)) = rally.apply_sensor_event(&ev.first.name) {
                        toast_msg = Some((msg.to_owned(), 1.4));
                        match kind {
                            "boost" => sound_boost = true,
                            "finish" => sound_finish = true,
                            _ => sound_checkpoint = true,
                        }
                    }
                } else if ev.kind == "CollisionStart"
                    && (ev.first.name == "car" || ev.second.name == "car")
                {
                    let other = if ev.first.name == "car" {
                        &ev.second.name
                    } else {
                        &ev.first.name
                    };
                    if !other.starts_with("deck")
                        && !other.starts_with("ramp")
                        && !other.starts_with("bridge")
                        && !other.starts_with("ground")
                        && rally.countdown_done
                    {
                        sound_collision = true;
                        rally.wall_hits += 1;
                    }
                }
            }
        }

        if let Some((pos, yaw)) = respawn {
            let _ = scene.reset_vehicle(runtime, pos, yaw);
            toast_msg = Some(("BACK ON TRACK!".to_owned(), 1.2));
        }
        if let Some((msg, ttl)) = toast_msg {
            self.toast = Some((msg, ttl));
        }
        if let Some(audio) = audio {
            if sound_boost {
                audio.play_boost();
            }
            if sound_checkpoint {
                audio.play_checkpoint();
            }
            if sound_collision {
                audio.play_collision();
            }
            if sound_finish {
                audio.play_finish();
            }
        }
    }

    fn view_rally<'a>(&'a self, rally: &'a RallyHudState) -> SurfaceElement<'a, String> {
        let cyan = Color::from_rgb8(96, 224, 245);
        let gold = Color::from_rgb8(255, 210, 74);
        let coral = Color::from_rgb8(255, 108, 108);
        let emerald = Color::from_rgb8(96, 232, 162);
        let slate = Color::from_rgb8(178, 198, 222);

        let place_color = match rally.place {
            1 => gold,
            2 => cyan,
            3 => emerald,
            _ => coral,
        };
        let total_racers = 1 + rally.rivals_2d.len().max(rally.rival_nodes.len());
        let header_label = if !rally.stage_name.is_empty() {
            if rally.stage_difficulty.is_empty() {
                format!("{}. {}", rally.stage_index + 1, rally.stage_name.to_uppercase())
            } else {
                format!(
                    "{}. {} [{}]",
                    rally.stage_index + 1,
                    rally.stage_name.to_uppercase(),
                    rally.stage_difficulty.to_uppercase()
                )
            }
        } else {
            "PRISM COAST RALLY".to_owned()
        };
        let sector_text = if rally.stage_count > 1 {
            format!(
                "SECTOR {}/{}   TRACK {}/{}",
                rally.sector + 1,
                rally.checkpoints.len().max(1),
                rally.stage_index + 1,
                rally.stage_count
            )
        } else {
            format!(
                "SECTOR {}/{}",
                rally.sector + 1,
                rally.checkpoints.len().max(1)
            )
        };
        let top_left = container(
            column![
                text(header_label).size(13).color(cyan),
                row![
                    text(format!("POS {} / {total_racers}", ordinal_place(rally.place)))
                        .size(22)
                        .color(place_color),
                    text(format!("LAP {} / {}", rally.lap.min(rally.total_laps), rally.total_laps))
                        .size(20)
                        .color(Color::WHITE),
                ]
                .spacing(16)
                .align_y(Alignment::Center),
                text(sector_text)
                    .size(12)
                    .color(slate),
            ]
            .spacing(3),
        )
        .padding([10, 16])
        .style(move |_| hud_panel_style(Color::from_rgba8(96, 224, 245, 0.55)));

        let best_label = rally
            .best_lap
            .map(format_race_time)
            .unwrap_or_else(|| "--:--.--".to_owned());

        // Minimap radar card (136x104) rendered with iced stack + positioned dots.
        let map_w = 136.0_f32;
        let map_h = 104.0_f32;
        let mut map_layers: Vec<SurfaceElement<'a, String>> = vec![
            container(Space::new().width(map_w).height(map_h))
                .style(|_| iced::widget::container::Style {
                    background: Some(Background::Color(Color::from_rgba8(8, 16, 28, 0.72))),
                    border: Border {
                        color: Color::from_rgba8(96, 224, 245, 0.42),
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                })
                .into(),
        ];
        let step = (rally.waypoints_2d.len() / 24).max(1);
        for [nx, ny] in rally.waypoints_2d.iter().step_by(step) {
            let lx = (nx * (map_w - 10.0) + 3.0).max(0.0);
            let ty = (ny * (map_h - 10.0) + 3.0).max(0.0);
            map_layers.push(
                container(
                    container(Space::new().width(4.0).height(4.0)).style(|_| {
                        iced::widget::container::Style {
                            background: Some(Background::Color(Color::from_rgba8(140, 175, 210, 0.55))),
                            border: Border {
                                radius: 2.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    }),
                )
                .padding(Padding { top: ty, left: lx, right: 0.0, bottom: 0.0 })
                .into(),
            );
        }
        let rival_colors = [
            Color::from_rgb8(86, 178, 255),
            Color::from_rgb8(255, 206, 72),
            Color::from_rgb8(92, 232, 152),
        ];
        for (idx, [rx, ry]) in rally.rivals_2d.iter().enumerate() {
            let dot_color = rival_colors[idx % rival_colors.len()];
            let lx = (rx * (map_w - 10.0) + 2.0).max(0.0);
            let ty = (ry * (map_h - 10.0) + 2.0).max(0.0);
            map_layers.push(
                container(
                    container(Space::new().width(6.0).height(6.0)).style(move |_| {
                        iced::widget::container::Style {
                            background: Some(Background::Color(dot_color)),
                            border: Border {
                                color: Color::from_rgb8(15, 24, 38),
                                width: 1.0,
                                radius: 3.0.into(),
                            },
                            ..Default::default()
                        }
                    }),
                )
                .padding(Padding { top: ty, left: lx, right: 0.0, bottom: 0.0 })
                .into(),
            );
        }
        let px = (rally.player_2d[0] * (map_w - 10.0) + 1.0).max(0.0);
        let py = (rally.player_2d[1] * (map_h - 10.0) + 1.0).max(0.0);
        map_layers.push(
            container(
                container(Space::new().width(8.0).height(8.0)).style(move |_| {
                    iced::widget::container::Style {
                        background: Some(Background::Color(coral)),
                        border: Border {
                            color: Color::WHITE,
                            width: 1.5,
                            radius: 4.0.into(),
                        },
                        ..Default::default()
                    }
                }),
            )
            .padding(Padding { top: py, left: px, right: 0.0, bottom: 0.0 })
            .into(),
        );

        let top_right = column![
            container(
                column![
                    row![
                        text(format!("TIME {}", format_race_time(rally.lap_time)))
                            .size(16)
                            .color(Color::WHITE),
                        text(format!("{:.0} FPS ({})", self.fps_smooth, self.backend))
                            .size(12)
                            .color(slate),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                    text(format!("BEST {best_label}   TOTAL {}", format_race_time(rally.total_time)))
                        .size(13)
                        .color(gold),
                ]
                .spacing(3),
            )
            .padding([8, 14])
            .style(move |_| hud_panel_style(Color::from_rgba8(255, 210, 74, 0.45))),
            stack(map_layers).width(map_w).height(map_h),
        ]
        .spacing(8)
        .align_x(Alignment::End);

        let top_bar = row![top_left, Space::new().width(Length::Fill), top_right]
            .align_y(Alignment::Start)
            .width(Length::Fill);

        let center_overlay: SurfaceElement<'a, String> = if self.status == PlayStatus::Paused {
            container(
                container(
                    column![
                        text("RACE PAUSED").size(32).color(cyan),
                        text("[P] Resume   |   [R] Restart Race   |   [ESC] Quit")
                            .size(15)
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
            .into()
        } else if rally.finished {
            container(
                container(
                    column![
                        text(format!("FINISH — {} PLACE!", ordinal_place(rally.place)))
                            .size(34)
                            .color(gold),
                        text(format!(
                            "TOTAL TIME {}    BEST LAP {best_label}",
                            format_race_time(rally.total_time)
                        ))
                        .size(17)
                        .color(cyan),
                        text(format!("TOP SPEED {:.0} KM/H", rally.peak_speed_kmh))
                            .size(14)
                            .color(slate),
                        text(if rally.stage_index + 1 < rally.stage_count {
                            "Press [N] Next Stage   |   [R] Race Again   |   [ESC] Quit"
                        } else {
                            "Press [R] to Race Again   |   [ESC] to Quit"
                        })
                        .size(15)
                        .color(Color::WHITE),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center),
                )
                .padding([24, 36])
                .style(move |_| hud_panel_style(gold)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into()
        } else if !rally.countdown_done {
            let count_num = rally.countdown_timer.ceil().clamp(1.0, 3.0) as u32;
            let count_color = if count_num == 1 { emerald } else { gold };
            container(
                column![
                    container(text(format!("{count_num}")).size(56).color(count_color))
                        .padding([8, 28])
                        .style(move |_| hud_panel_style(count_color)),
                    if let Some((msg, _)) = &self.toast {
                        container(text(msg.clone()).size(14).color(Color::WHITE))
                            .padding([6, 14])
                            .style(move |_| hud_panel_style(cyan))
                    } else {
                        container(Space::new().width(0).height(0))
                    }
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding { top: 44.0, bottom: 0.0, left: 0.0, right: 0.0 })
            .align_x(Alignment::Center)
            .align_y(iced::alignment::Vertical::Top)
            .into()
        } else if let Some((msg, _)) = &self.toast {
            container(
                container(text(msg.clone()).size(18).color(gold))
                    .padding([8, 18])
                    .style(move |_| hud_panel_style(gold)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([8, 0])
            .align_x(Alignment::Center)
            .align_y(iced::alignment::Vertical::Top)
            .into()
        } else {
            Space::new().height(Length::Fill).into()
        };

        let bar_w = 148.0_f32;
        let rpm_fill = (rally.rpm_norm * bar_w).clamp(0.0, bar_w);
        let rpm_color = if rally.rpm_norm >= 0.90 {
            coral
        } else if rally.rpm_norm >= 0.72 {
            gold
        } else {
            emerald
        };
        let drift_fill = ((rally.drift_charge / 2.0) * bar_w).clamp(0.0, bar_w);
        let drift_color = match rally.drift_tier {
            2 => Color::from_rgb8(255, 138, 42),
            1 => cyan,
            _ => slate,
        };
        let nitro_fill = (rally.nitro * bar_w).clamp(0.0, bar_w);
        let nitro_color = if rally.boost_timer > 0.0 { gold } else { emerald };

        let speed_card = container(
            column![
                row![
                    text(format!("{:03.0}", rally.speed_kmh))
                        .size(34)
                        .color(Color::WHITE),
                    column![
                        text("KM/H").size(11).color(slate),
                        text(format!("G{}", rally.gear)).size(15).color(cyan),
                    ]
                    .spacing(1),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                row![
                    text("RPM").size(11).color(rpm_color).width(44),
                    container(
                        row![
                            container(Space::new().width(rpm_fill).height(7.0)).style(move |_| {
                                iced::widget::container::Style {
                                    background: Some(Background::Color(rpm_color)),
                                    border: Border { radius: 3.5.into(), ..Default::default() },
                                    ..Default::default()
                                }
                            }),
                            Space::new().width(Length::Fill),
                        ]
                    )
                    .width(bar_w)
                    .height(7.0)
                    .style(|_| iced::widget::container::Style {
                        background: Some(Background::Color(Color::from_rgba8(24, 36, 52, 0.9))),
                        border: Border { radius: 3.5.into(), ..Default::default() },
                        ..Default::default()
                    }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    text("DRIFT").size(11).color(drift_color).width(44),
                    container(
                        row![
                            container(Space::new().width(drift_fill).height(8.0)).style(move |_| {
                                iced::widget::container::Style {
                                    background: Some(Background::Color(drift_color)),
                                    border: Border { radius: 4.0.into(), ..Default::default() },
                                    ..Default::default()
                                }
                            }),
                            Space::new().width(Length::Fill),
                        ]
                    )
                    .width(bar_w)
                    .height(8.0)
                    .style(|_| iced::widget::container::Style {
                        background: Some(Background::Color(Color::from_rgba8(24, 36, 52, 0.9))),
                        border: Border { radius: 4.0.into(), ..Default::default() },
                        ..Default::default()
                    }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    text("NITRO").size(11).color(nitro_color).width(44),
                    container(
                        row![
                            container(Space::new().width(nitro_fill).height(8.0)).style(move |_| {
                                iced::widget::container::Style {
                                    background: Some(Background::Color(nitro_color)),
                                    border: Border { radius: 4.0.into(), ..Default::default() },
                                    ..Default::default()
                                }
                            }),
                            Space::new().width(Length::Fill),
                        ]
                    )
                    .width(bar_w)
                    .height(8.0)
                    .style(|_| iced::widget::container::Style {
                        background: Some(Background::Color(Color::from_rgba8(24, 36, 52, 0.9))),
                        border: Border { radius: 4.0.into(), ..Default::default() },
                        ..Default::default()
                    }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(5),
        )
        .padding([10, 14])
        .style(move |_| hud_panel_style(Color::from_rgba8(96, 224, 245, 0.55)));

        let controls_hint = if rally.stage_count > 1 {
            "[W/S] Throttle/Brake  ·  [A/D] Steer  ·  [SPACE] Drift  ·  [E] Nitro  ·  [1-3] Tracks  ·  [R] Restart"
        } else {
            "[W/S] Throttle/Brake  ·  [A/D] Steer  ·  [SPACE/SHIFT] Drift  ·  [E] Nitro  ·  [R] Restart  ·  [P] Pause"
        };
        let controls_pill = container(text(controls_hint).size(12).color(slate))
            .padding([6, 12])
            .style(move |_| hud_panel_style(Color::from_rgba8(120, 160, 210, 0.35)));

        let bottom_bar = row![controls_pill, Space::new().width(Length::Fill), speed_card]
            .align_y(Alignment::End)
            .width(Length::Fill);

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
    interaction: Option<WindowInteraction>,
    projectile: Option<ProjectileManifest>,
    last_projectile: Option<Instant>,
    audio: Option<SceneAudio>,
    _temp_guard: TempDirGuard,
}

#[derive(Default)]
struct WindowInteraction {
    cursor: Option<Vec2>,
    ignore_warp_pos: Option<Vec2>,
    last_raw_motion: Option<Instant>,
    cursor_moved: bool,
    dragging: bool,
    lmb_held: bool,
    rmb_held: bool,
    input: CameraControlInput,
    held: HashSet<KeyCode>,
    jump_pending: bool,
}

fn process_locked_cursor_moved(
    cursor: &mut Option<Vec2>,
    ignore_warp_pos: &mut Option<Vec2>,
    last_raw_motion: Option<Instant>,
    now: Instant,
    next: Vec2,
    scale: f32,
    center: Vec2,
    sens_mult: f32,
    invert_y: bool,
) -> (Vec2, bool) {
    if ignore_warp_pos.is_some_and(|p| (p - next).length_squared() < 4.0) {
        *ignore_warp_pos = None;
        *cursor = Some(next);
        return (Vec2::ZERO, false);
    }
    let raw_active =
        last_raw_motion.is_some_and(|t| now.duration_since(t) < Duration::from_millis(50));
    let look_delta = if !raw_active {
        if let Some(previous) = *cursor {
            let mut d = (next - previous) / scale.max(1.0) * sens_mult;
            if invert_y {
                d.y = -d.y;
            }
            d
        } else {
            Vec2::ZERO
        }
    } else {
        Vec2::ZERO
    };
    let need_warp = (next - center).length_squared() > 16.0;
    if need_warp {
        *ignore_warp_pos = Some(center);
        *cursor = Some(center);
    } else {
        *cursor = Some(next);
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
            active_stage: index,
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
                    let mut rally_hud = RallyHudState::from_manifest(self.launch_cfg.rally.as_ref());
                    rally_hud.set_stage_meta(index, stage_count, &stage.name, &stage.difficulty);
                    GameHudKind::Rally(Box::new(rally_hud))
                };
                self.hud = HudState::new(hud_kind, self.session.backend());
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
        let grabbed = window
            .set_cursor_grab(CursorGrabMode::Locked)
            .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
        if grabbed.is_ok() {
            pointer.input.pointer_locked = true;
            pointer.last_raw_motion = None;
            window.set_cursor_visible(false);
            let size = window.inner_size();
            let center = Vec2::new(size.width as f32 * 0.5, size.height as f32 * 0.5);
            let _ = window.set_cursor_position(winit::dpi::PhysicalPosition::new(
                center.x as f64,
                center.y as f64,
            ));
            pointer.ignore_warp_pos = Some(center);
            pointer.cursor = Some(center);
            if let Some(fps) = self.hud.fps_mut() {
                fps.mouse_locked = true;
            }
            if let Some(act) = self.hud.action_mut() {
                act.mouse_locked = true;
            }
            true
        } else {
            false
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
        if let Some(fps) = self.hud.fps_mut() {
            fps.mouse_locked = false;
            fps.scoreboard_open = false;
        }
        if let Some(act) = self.hud.action_mut() {
            act.mouse_locked = false;
            act.ots_aiming = false;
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
        let fps_locked = self.hud.fps().is_some_and(|f| f.victory || f.defeated);
        let mut fps_moving = false;
        let result = if scene.has_physics() {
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
        } else {
            scene.step_camera(&mut self.runtime, dt, input)
        };
        if let Err(error) = result {
            eprintln!("{error}");
        }
        if is_rally {
            self.hud.rally_sync_scene(dt, scene, &mut self.runtime, &mut self.audio);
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
                        pointer.cursor = Some(Vec2::new(size.width as f32, size.height as f32) * 0.5);
                    }
                }
            }
            WindowEvent::Focused(false) => {
                self.release_steering();
                self.release_pointer();
            }
            WindowEvent::Focused(true) => {
                if (self.hud.is_fps() || self.hud.is_action()) && self.hud.status == PlayStatus::Playing {
                    let _ = self.lock_pointer();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let Some(pointer) = &mut self.interaction else { return; };
                let next = Vec2::new(position.x as f32, position.y as f32);
                let scale = self.window.as_ref().map_or(1.0, |window| window.scale_factor().max(1.0)) as f32;
                let (sens_mult, invert_y) = if let Some(fps) = self.hud.fps() {
                    (fps.effective_mouse_sens_mult(), fps.invert_y)
                } else if let Some(act) = self.hud.action() {
                    (act.effective_mouse_sens_mult(), act.invert_y)
                } else {
                    (1.0, false)
                };
                if pointer.input.pointer_locked {
                    let Some(window) = &self.window else { return; };
                    let size = window.inner_size();
                    let center = Vec2::new(size.width as f32 * 0.5, size.height as f32 * 0.5);
                    let (look_delta, need_warp) = process_locked_cursor_moved(
                        &mut pointer.cursor,
                        &mut pointer.ignore_warp_pos,
                        pointer.last_raw_motion,
                        Instant::now(),
                        next,
                        scale,
                        center,
                        sens_mult,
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
                        let mut d = (next - previous) / scale * sens_mult;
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
                {
                    let (Some(pointer), Some(window), ActiveSession::Lighting(scene)) =
                        (&mut self.interaction, &self.window, &mut self.session)
                    else { return; };
                    pointer.lmb_held = pressed;
                    pointer.dragging = pointer.lmb_held || pointer.rmb_held;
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
                if !did_fps_fire {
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
                    if self.hud.is_rally() {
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
                                KeyCode::KeyN => {
                                    if self.hud.rally().is_some_and(|r| r.finished)
                                        && self.launch_cfg.active_stage + 1 < self.launch_cfg.stages.len()
                                    {
                                        self.switch_stage(self.launch_cfg.active_stage + 1);
                                        return;
                                    }
                                }
                                KeyCode::KeyR => {
                                    if let ActiveSession::Lighting(scene) = &mut self.session {
                                        if scene.reset_elapsed(&mut self.runtime).is_ok() {
                                            if let Some((pos, yaw)) = self.hud.rally().map(|r| (r.spawn_position, r.spawn_yaw)) {
                                                let _ = scene.reset_vehicle(&mut self.runtime, pos, yaw);
                                            }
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
        let Some(pointer) = &mut self.interaction else { return; };
        if let DeviceEvent::MouseMotion { delta } = event {
            if pointer.input.pointer_locked {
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
                if is_playing && (delta.0 != 0.0 || delta.1 != 0.0) {
                    pointer.last_raw_motion = Some(Instant::now());
                    let mut d = Vec2::new(delta.0 as f32, delta.1 as f32) * sens_mult;
                    if invert_y {
                        d.y = -d.y;
                    }
                    pointer.input.look += d;
                }
                if !(self.hud.is_fps() || self.hud.is_action()) {
                    pointer.cursor_moved = true;
                }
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

fn build_hud_kind(cfg: &LaunchConfig) -> GameHudKind {
    let make_rally = || {
        let mut r = RallyHudState::from_manifest(cfg.rally.as_ref());
        if let Some(stage) = cfg.stages.get(cfg.active_stage) {
            r.set_stage_meta(
                cfg.active_stage,
                cfg.stages.len(),
                &stage.name,
                &stage.difficulty,
            );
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
    let usage = "usage: age-3d-window [project-directory] [--postfx|--lighting-env|--instancing|--interaction-camera|--physics|--particles-skinning|--wave2|--wave3] [--backend av|ac|a2r] [--ac-load DIR|--a2r-load DIR] [--size WxH] [--title TITLE] [--game auto|neon-tunnel-runner|none] [--stage 1|2|3|ID] [--smoke-frames N --smoke-out PATH] [--smoke-hit] [--smoke-rally-drive] [--smoke-rally-autopilot] [--smoke-fps-autopilot] [--smoke-action-autopilot]";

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
    let mut active_stage = 0usize;
    let mut stage_arg: Option<String> = None;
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
            "--stage" => {
                i += 1;
                let val = rest.get(i).and_then(|s| s.to_str()).ok_or(usage)?;
                stage_arg = Some(val.to_owned());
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
    let title = if let Some(stage) = stages.get(active_stage) {
        format!("{base_title} — {} ({})", stage.name, stage.difficulty)
    } else {
        base_title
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
        active_stage,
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
    let tex_root = cfg
        .manifest_root
        .clone()
        .or_else(|| resolve_tex_root(&cfg.project, cfg.profile));
    let pixels = [cfg.width as f32, cfg.height as f32];
    let vp = default_instancing_view_proj(pixels[0] / pixels[1]);

    #[cfg(not(windows))]
    if cfg.backend != BackendKind::Av {
        return Err("AC and A2R window backends require Windows x64".into());
    }

    let mut guard = TempDirGuard(None);

    let session = match cfg.profile {
        SceneProfile::Wave3 => {
            let tex_root = tex_root.unwrap_or_else(|| cfg.project.clone());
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
            let tex_root = tex_root.unwrap_or_else(|| cfg.project.clone());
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

/// Quantized human-like digital keyboard driver (`W/S/A/D/E`) for full-race self-play verification.
fn rally_autopilot_keys(rally: &RallyHudState, tel: &VehicleTelemetry) -> (f32, f32, bool, bool, bool) {
    let n = rally.waypoints.len();
    if n < 3 {
        return (1.0, 0.0, false, false, false);
    }
    let mut nearest = 0usize;
    let mut best_d2 = f32::MAX;
    for (idx, wp) in rally.waypoints.iter().enumerate() {
        let dx = tel.position.x - wp.x;
        let dy = tel.position.y - wp.y;
        let dz = tel.position.z - wp.z;
        let d2 = dx * dx + dz * dz + 4.0 * dy * dy;
        if d2 < best_d2 {
            best_d2 = d2;
            nearest = idx;
        }
    }

    let car_fwd = Vec2::new(tel.yaw.sin(), tel.yaw.cos());
    let wp_prev = rally.waypoints[(nearest + n - 1) % n];
    let wp_cur = rally.waypoints[nearest];
    let wp_next = rally.waypoints[(nearest + 1) % n];
    let seg_cur = Vec2::new(wp_next.x - wp_cur.x, wp_next.z - wp_cur.z);
    let rel_cur = Vec2::new(tel.position.x - wp_cur.x, tel.position.z - wp_cur.z);
    let base_idx = if seg_cur.dot(rel_cur) < 0.0 {
        let seg_prev = Vec2::new(wp_cur.x - wp_prev.x, wp_cur.z - wp_prev.z);
        if seg_prev.normalize_or_zero().dot(car_fwd) > 0.35
            && seg_prev.dot(Vec2::new(tel.position.x - wp_prev.x, tel.position.z - wp_prev.z)) >= 0.0
        {
            (nearest + n - 1) % n
        } else {
            nearest
        }
    } else {
        nearest
    };

    let mut seg_i = base_idx;
    let a0 = rally.waypoints[seg_i];
    let b0 = rally.waypoints[(seg_i + 1) % n];
    let seg0_xz = Vec2::new(b0.x - a0.x, b0.z - a0.z);
    let seg0_len = seg0_xz.length().max(0.01);
    let t0 = (Vec2::new(tel.position.x - a0.x, tel.position.z - a0.z).dot(seg0_xz)
        / (seg0_len * seg0_len))
        .clamp(0.0, 1.0);
    let mut cursor_pos = a0.lerp(b0, t0);
    let seg_tan = seg0_xz / seg0_len;
    let to_car = Vec2::new(tel.position.x - cursor_pos.x, tel.position.z - cursor_pos.z);
    let lateral_dist = (to_car.x * seg_tan.y - to_car.y * seg_tan.x).abs();

    // Physics-derived corner braking envelope along upcoming scan_m (26..76m) + local bend for lookahead/nitro.
    let seg_dir = |idx: usize| -> Vec2 {
        let p = rally.waypoints[idx % n];
        let q = rally.waypoints[(idx + 1) % n];
        Vec2::new(q.x - p.x, q.z - p.z).normalize_or_zero()
    };
    let scan_m = (tel.speed.abs() * 1.65).clamp(26.0, 76.0);
    let mut turn_angle = 0.0_f32;
    let mut target_speed = 46.0_f32;
    let mut prev_dir = seg_dir(base_idx);
    let base_dir = prev_dir;
    let mut walk_m = 0.0_f32;
    for k in 1..=14.min(n) {
        let p_prev = rally.waypoints[(base_idx + k - 1) % n];
        let p_cur = rally.waypoints[(base_idx + k) % n];
        let step_len = Vec2::new(p_cur.x - p_prev.x, p_cur.z - p_prev.z).length();
        walk_m += step_len;
        if walk_m > scan_m {
            break;
        }
        let next_dir = seg_dir(base_idx + k);
        let local_bend = prev_dir.dot(next_dir).clamp(-1.0, 1.0).acos();
        let total_bend = base_dir.dot(next_dir).clamp(-1.0, 1.0).acos();
        if walk_m <= 36.0 {
            turn_angle = turn_angle.max(local_bend).max(total_bend * 0.65);
        }
        let kappa_local = local_bend / step_len.max(4.0);
        let kappa_arc = total_bend / walk_m.max(8.0);
        let kappa = kappa_local.max(kappa_arc * 1.15);
        if kappa > 0.008 {
            let v_safe = (30.0 / kappa).sqrt().clamp(20.0, 46.0);
            let v_allowed = (v_safe * v_safe + 2.0 * 16.0 * (walk_m - 10.0).max(0.0)).sqrt();
            target_speed = target_speed.min(v_allowed);
        }
        prev_dir = next_dir;
    }

    // Curvature- and lateral-aware lookahead along the 3D waypoint polyline.
    let mut look_dist = (tel.speed.abs() * 0.55).clamp(9.0, 26.0);
    if turn_angle > 0.45 {
        look_dist = look_dist.min(13.0);
    }
    if lateral_dist > 4.0 {
        look_dist = look_dist.min(9.5);
    }
    if lateral_dist > 5.5 && tel.speed.abs() < 10.0 {
        look_dist = 7.0;
    }
    let mut remaining = look_dist;
    let mut target = b0;
    for step in 0..n {
        let end_pt = rally.waypoints[(seg_i + 1) % n];
        let seg_len = (Vec2::new(end_pt.x - cursor_pos.x, end_pt.z - cursor_pos.z))
            .length()
            .max(0.01);
        if remaining <= seg_len || step + 1 == n {
            let frac = (remaining / seg_len).clamp(0.0, 1.0);
            target = cursor_pos.lerp(end_pt, frac);
            break;
        }
        remaining -= seg_len;
        seg_i = (seg_i + 1) % n;
        cursor_pos = end_pt;
    }

    let dx = target.x - tel.position.x;
    let dz = target.z - tel.position.z;
    let desired_yaw = dx.atan2(dz);
    let err = (desired_yaw - tel.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI;

    let dz_steer = if tel.speed > 32.0 { 0.065 } else { 0.05 };
    let steer_key = if err > dz_steer {
        -1.0
    } else if err < -dz_steer {
        1.0
    } else {
        0.0
    };

    let speed = tel.speed;

    let (throttle, brake) = if (speed > target_speed + 4.5) || (err.abs() > 0.48 && speed > 24.0) {
        (-1.0, true)
    } else if (speed > target_speed) || (err.abs() > 0.34 && speed > 26.0) {
        (0.0, false)
    } else {
        (1.0, false)
    };

    let nitro = throttle > 0.0
        && err.abs() < 0.08
        && turn_angle < 0.16
        && rally.nitro >= 0.40
        && speed > 18.0
        && speed < 42.0;
    (throttle, steer_key, brake, false, nitro)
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
    let mut hud = HudState::new(build_hud_kind(cfg), session.backend());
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
        if cfg.smoke_museum_autopilot && hud.is_museum() {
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
                scene.step_physics_input(&mut runtime, dt, CameraControlInput::default(), physics_in)?;
                hud.rally_sync_scene(dt, scene, &mut runtime, &mut smoke_audio);
            }
            if hud.rally().is_some_and(|r| r.finished) {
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
            if supports_smooth_steer {
                session.step_with_messages(&mut runtime, &["PhysicsStep"], dt)?;
            } else {
                session.step(&mut runtime, dt)?;
            }
            if hud.is_rally() {
                if let ActiveSession::Lighting(scene) = &mut session {
                    hud.rally_sync_scene(dt, scene, &mut runtime, &mut smoke_audio);
                }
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
    if let Some(rally) = hud.rally() {
        report["rally_stage"] = rally.stage_name.clone().into();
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
    let mut hud = HudState::new(build_hud_kind(&cfg), session.backend());
    if cfg.profile.uses_interaction() {
        hud.interaction_controls = Some(session.interaction_controls());
    }

    let profile_uses_interaction = cfg.profile.uses_interaction();
    let audio_root = cfg
        .manifest_root
        .as_deref()
        .unwrap_or(&cfg.project);
    let scene_audio = if let Some(audio) = &cfg.audio {
        SceneAudio::load(audio_root, audio)?
    } else {
        None
    };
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
        interaction: profile_uses_interaction.then(WindowInteraction::default),
        projectile,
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

#[cfg(test)]
mod rally_hud_tests {
    use super::*;

    #[test]
    fn parse_wave3_and_rally_hud_choice() {
        assert!(matches!(parse_profile("wave3"), Ok(SceneProfile::Wave3)));
        assert_eq!(parse_hud_choice("rally").unwrap(), HudChoice::Rally);
        assert_eq!(parse_hud_choice("fps").unwrap(), HudChoice::Fps);
        assert!(parse_hud_choice("bad").is_err());
    }

    #[test]
    fn rally_countdown_drift_sector_and_reset_work() {
        let mut hud = HudState::new(
            GameHudKind::Rally(Box::new(RallyHudState::from_manifest(None))),
            "av",
        );
        let mut audio = None;
        // Locked during 3s countdown
        let locked = hud.rally_prepare_input(0.5, 1.0, 0.0, false, false, false, &mut audio);
        assert_eq!(locked.forward, 0.0);
        assert!(locked.brake);

        // Cross GO with throttle held triggers launch boost
        let _ = hud.rally_prepare_input(2.6, 1.0, 0.0, false, false, false, &mut audio);
        assert!(hud.rally().unwrap().countdown_done);
        assert!(hud.rally().unwrap().boost_timer > 0.4);

        // Drift charges Tier 1 then releases Mini-Turbo
        hud.rally_mut().unwrap().speed_kmh = 40.0;
        for _ in 0..45 {
            let _ = hud.rally_prepare_input(1.0 / 60.0, 1.0, 0.8, false, true, false, &mut audio);
        }
        assert!(hud.rally().unwrap().drift_tier >= 1);
        let boosted = hud.rally_prepare_input(1.0 / 60.0, 1.0, 0.0, false, false, false, &mut audio);
        assert_eq!(boosted.boost, 1.0);

        // Ordered checkpoints complete a lap
        let rally = hud.rally_mut().unwrap();
        assert_eq!(rally.apply_sensor_event("boost_zone").unwrap().0, "BOOST ZONE!");
        assert_eq!(rally.apply_sensor_event("cliff_zone").unwrap().0, "CHECKPOINT!");
        assert_eq!(rally.apply_sensor_event("harbor_zone").unwrap().0, "CHECKPOINT!");
        assert_eq!(rally.apply_sensor_event("grid_zone").unwrap().0, "NEW LAP!");
        assert_eq!(rally.lap, 2);

        hud.reset_run();
        let reset = hud.rally().unwrap();
        assert_eq!(reset.lap, 1);
        assert_eq!(reset.sector, 0);
        assert!(!reset.countdown_done);
    }

    #[test]
    fn rally_brake_transitions_cleanly_to_reverse() {
        let mut hud = HudState::new(
            GameHudKind::Rally(Box::new(RallyHudState::from_manifest(None))),
            "av",
        );
        let mut audio = None;
        let _ = hud.rally_prepare_input(3.1, 0.0, 0.0, false, false, false, &mut audio);

        hud.rally_mut().unwrap().signed_speed_mps = 12.0;
        let braking = hud.rally_prepare_input(1.0 / 60.0, -1.0, 0.0, true, false, false, &mut audio);
        assert!(braking.brake);
        assert_eq!(braking.forward, 0.0);

        hud.rally_mut().unwrap().signed_speed_mps = 0.0;
        let rev_start = hud.rally_prepare_input(1.0 / 60.0, -1.0, 0.0, true, false, false, &mut audio);
        assert!(!rev_start.brake);
        assert!(rev_start.forward < -0.8);

        hud.rally_mut().unwrap().signed_speed_mps = -4.0;
        let rev_hold = hud.rally_prepare_input(1.0 / 60.0, -1.0, 0.0, true, false, false, &mut audio);
        assert!(!rev_hold.brake);
        assert!(rev_hold.forward < -0.8);
    }

    #[test]
    fn rally_steering_smooths_and_attenuates_with_speed() {
        let mut hud = HudState::new(
            GameHudKind::Rally(Box::new(RallyHudState::from_manifest(None))),
            "av",
        );
        let mut audio = None;
        let _ = hud.rally_prepare_input(3.1, 0.0, 0.0, false, false, false, &mut audio);

        hud.rally_mut().unwrap().signed_speed_mps = 2.0;
        let step1 = hud.rally_prepare_input(1.0 / 60.0, 1.0, 1.0, false, false, false, &mut audio);
        assert!(step1.strafe > 0.0 && step1.strafe < 0.25, "step1={:?}", step1.strafe);

        for _ in 0..30 {
            let _ = hud.rally_prepare_input(1.0 / 60.0, 1.0, 1.0, false, false, false, &mut audio);
        }
        let low_speed_full = hud.rally_prepare_input(1.0 / 60.0, 1.0, 1.0, false, false, false, &mut audio);

        hud.rally_mut().unwrap().signed_speed_mps = 33.3;
        let high_speed_full = hud.rally_prepare_input(1.0 / 60.0, 1.0, 1.0, false, false, false, &mut audio);
        assert!(
            high_speed_full.strafe < low_speed_full.strafe * 0.55,
            "low={} high={}",
            low_speed_full.strafe,
            high_speed_full.strafe
        );
    }

    #[test]
    fn rally_rival_lap_wrap_updates_ranking_fairly() {
        let mut rally = RallyHudState::from_manifest(None);
        rally.lap = 1;
        rally.sector = 1;
        let wp_len = rally.waypoints.len();
        let near_end = rally.waypoints[wp_len - 1];
        let near_start = rally.waypoints[1];

        // Player at ~35% track; rival starts near end of lap 0 (frac > 0.75) -> rival ahead (2nd)
        rally.update_ranking(rally.waypoints[wp_len / 3], &[near_end]);
        assert_eq!(rally.place, 2);

        // Rival wraps from >0.75 to <0.25 -> rival now on lap 1 + 0.14 > player lap 0 -> still ahead
        rally.update_ranking(rally.waypoints[wp_len / 3], &[near_start]);
        assert_eq!(rally.rival_laps, vec![1]);
        assert_eq!(rally.place, 2);

        // Player advances to lap 2 -> overtakes rival cleanly
        rally.lap = 2;
        rally.update_ranking(rally.waypoints[wp_len / 3], &[near_start]);
        assert_eq!(rally.place, 1);
    }

    #[test]
    fn parse_multistage_manifest_and_stage_selection() {
        let json = r#"{
          "project": "src",
          "profile": "wave2",
          "hud": "rally",
          "stages": [
            { "id": "prism-coast", "name": "Prism Coast", "difficulty": "Beginner", "project": "src", "rally": { "total_laps": 3 } },
            { "id": "azure-canyon", "name": "Azure Canyon", "difficulty": "Intermediate", "project": "stages/azure_canyon", "rally": { "total_laps": 3 } },
            { "id": "skyway-coaster", "name": "Skyway Coaster", "difficulty": "Expert 3D", "project": "stages/skyway_coaster", "rally": { "total_laps": 3 } }
          ]
        }"#;
        let mf: GameManifest = serde_json::from_str(json).unwrap();
        let stages = mf.stages.unwrap();
        assert_eq!(stages.len(), 3);
        assert_eq!(parse_stage_index(&stages, "1").unwrap(), 0);
        assert_eq!(parse_stage_index(&stages, "2").unwrap(), 1);
        assert_eq!(parse_stage_index(&stages, "skyway-coaster").unwrap(), 2);
        assert!(parse_stage_index(&stages, "9").is_err());
    }

    #[test]
    fn rally_autopilot_keys_steers_cleanly_toward_next_waypoint() {
        let rally = RallyHudState::from_manifest(None);
        let tel_at = |x: f32, z: f32, yaw: f32| VehicleTelemetry {
            speed: 25.0,
            lateral_speed: 0.0,
            drift_ratio: 0.0,
            grounded_wheels: 4,
            position: Vec3::new(x, 0.78, z),
            yaw,
        };
        // Facing straight along +Z toward next waypoint at x=0: zero steer, full throttle
        let (thr, steer, _, _, _) = rally_autopilot_keys(&rally, &tel_at(0.0, -20.0, 0.0));
        assert_eq!(thr, 1.0);
        assert_eq!(steer, 0.0);

        // Deviated right (x < 0) facing +Z: target x=0 is to our LEFT -> press A (-1.0)
        let (_, steer_left, _, _, _) = rally_autopilot_keys(&rally, &tel_at(-5.0, -20.0, 0.0));
        assert_eq!(steer_left, -1.0);

        // Deviated left (x > 0) facing +Z: target x=0 is to our RIGHT -> press D (+1.0)
        let (_, steer_right, _, _, _) = rally_autopilot_keys(&rally, &tel_at(5.0, -20.0, 0.0));
        assert_eq!(steer_right, 1.0);
    }

    #[test]
    fn rally_finish_freezes_podium_place_against_trailing_rivals() {
        let mut rally = RallyHudState::from_manifest(None);
        rally.lap = 3;
        rally.sector = rally.checkpoints.len() - 1;
        rally.lap_time = 21.5;
        rally.rival_laps = vec![2];
        rally.rival_prev_frac = vec![0.6];

        // Player on final home-straight approach (waypoints[0] wrapped past finish) ahead of trailing rival at final turn
        let trailing_rival = rally.waypoints[rally.waypoints.len() - 1];
        rally.update_ranking(rally.waypoints[0], &[trailing_rival]);
        assert_eq!(rally.place, 1);

        // Crossing finish gate sets finished=true & resets sector=0; podium place must stay frozen at 1st
        assert_eq!(rally.apply_sensor_event("grid_zone"), Some(("FINISH!", "finish")));
        assert!(rally.finished);
        rally.update_ranking(rally.waypoints[0], &[rally.waypoints[3]]);
        assert_eq!(rally.place, 1);
    }

    #[test]
    fn fps_locked_cursor_fallback_and_warp_suppression_work() {
        let now = Instant::now();
        let center = Vec2::new(640.0, 360.0);
        let mut cursor = Some(center);
        let mut ignore_warp = None;

        // Without recent raw MouseMotion, CursorMoved supplies look delta and triggers center warp
        let (delta, need_warp) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            None,
            now,
            Vec2::new(670.0, 340.0),
            1.0,
            center,
            1.5,
            false,
        );
        assert!(need_warp);
        assert!((delta.x - 45.0).abs() < 0.01);
        assert!((delta.y - (-30.0)).abs() < 0.01);
        assert_eq!(ignore_warp, Some(center));

        // Synthetic warp event back to center must be ignored cleanly
        let (warp_delta, warp_again) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            None,
            now,
            center,
            1.0,
            center,
            1.5,
            false,
        );
        assert_eq!(warp_delta, Vec2::ZERO);
        assert!(!warp_again);
        assert_eq!(ignore_warp, None);

        // When raw MouseMotion was seen within 50ms, CursorMoved must not double-count delta
        let (suppressed, _) = process_locked_cursor_moved(
            &mut cursor,
            &mut ignore_warp,
            Some(now),
            now,
            Vec2::new(655.0, 372.0),
            1.0,
            center,
            1.0,
            false,
        );
        assert_eq!(suppressed, Vec2::ZERO);
    }
}
