use agp::gameplay3d::racing::Difficulty;
use agp::host::iced_surface::SurfaceElement;
use agp::physics3d::{arcade_gear_curve_scaled, VehicleHandling};
use glam::{Vec2, Vec3};
use iced::widget::{column, container, row, stack, text, Space};
use iced::{Alignment, Background, Border, Color, Length, Padding};

use super::audio::{EngineKind, SceneAudio};
use super::race::{CarEntry, DriverEntry, GridManifest, RaceDirector, StandingRow, TrackManifest};
use super::{
    hud_panel_style, HudState, LightingEnvSession, PhysicsInput, PlayStatus, SurfaceRuntime,
    VehicleTelemetry,
};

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

fn default_rival_ride_height() -> f32 {
    0.54
}

fn default_rival_wheel_offsets() -> [[f32; 3]; 4] {
    [
        [0.88, -0.13, 1.32],
        [-0.88, -0.13, 1.32],
        [0.88, -0.13, -1.32],
        [-0.88, -0.13, -1.32],
    ]
}

fn default_rival_wheel_radius() -> f32 {
    0.35
}

fn default_rival_wheel_base_rot() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

fn default_respawn_drop() -> f32 {
    6.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum RallyCameraMode {
    #[default]
    Chase,
    FarChase,
    Hood,
    Cinematic,
}

impl RallyCameraMode {
    pub(super) fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "chase" => Ok(Self::Chase),
            "far" | "far-chase" | "farchase" | "far_chase" => Ok(Self::FarChase),
            "hood" | "bumper" => Ok(Self::Hood),
            "cinematic" | "tv" | "broadcast" => Ok(Self::Cinematic),
            other => Err(format!(
                "unknown --camera `{other}` (expected chase|far|hood|cinematic)"
            )),
        }
    }

    pub(super) fn cycle(self) -> Self {
        match self {
            Self::Chase => Self::FarChase,
            Self::FarChase => Self::Hood,
            Self::Hood => Self::Cinematic,
            Self::Cinematic => Self::Chase,
        }
    }

    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Chase => "chase",
            Self::FarChase => "far",
            Self::Hood => "hood",
            Self::Cinematic => "cinematic",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Chase => "CHASE",
            Self::FarChase => "FAR CHASE",
            Self::Hood => "HOOD",
            Self::Cinematic => "CINEMATIC",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct SkillChainState {
    pub banked_score: u64,
    pub live_points: f32,
    pub multiplier: f32,
    pub idle_timer: f32,
    pub active_tag: String,
    pub near_miss_cooldown: f32,
    pub last_place: u32,
    pub airtime_secs: f32,
    pub was_airborne: bool,
}

impl SkillChainState {
    pub(super) fn new(initial_place: u32) -> Self {
        Self {
            banked_score: 0,
            live_points: 0.0,
            multiplier: 1.0,
            idle_timer: 0.0,
            active_tag: String::new(),
            near_miss_cooldown: 0.0,
            last_place: initial_place.max(1),
            airtime_secs: 0.0,
            was_airborne: false,
        }
    }

    pub(super) fn add_points(&mut self, pts: f32, tag: &str) {
        if !pts.is_finite() || pts <= 0.0 {
            return;
        }
        self.live_points += pts;
        self.multiplier = (1.0 + (self.live_points / 500.0).floor() * 0.5).min(5.0);
        self.idle_timer = 0.0;
        self.active_tag = tag.to_owned();
    }

    pub(super) fn step(&mut self, dt: f32) {
        self.near_miss_cooldown = (self.near_miss_cooldown - dt).max(0.0);
        if self.live_points > 0.0 {
            self.idle_timer += dt;
            if self.idle_timer >= 3.0 {
                self.bank_now();
            }
        }
    }

    pub(super) fn bank_now(&mut self) {
        if self.live_points > 0.0 {
            let earned = (self.live_points * self.multiplier.max(1.0)).round() as u64;
            self.banked_score += earned;
        }
        self.live_points = 0.0;
        self.multiplier = 1.0;
        self.idle_timer = 0.0;
        self.active_tag.clear();
    }

    pub(super) fn on_collision(&mut self) {
        self.live_points = 0.0;
        self.multiplier = 1.0;
        self.idle_timer = 0.0;
        self.active_tag.clear();
    }

    pub(super) fn total_score(&self) -> u64 {
        self.banked_score + (self.live_points * self.multiplier.max(1.0)).round() as u64
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum SteeringSensitivity {
    Low,
    #[default]
    Medium,
    High,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct SteeringProfile {
    pub turn_in_rate: f32,
    pub return_rate: f32,
    pub exponent: f32,
    pub speed_atten: f32,
    pub floor: f32,
    pub handbrake_floor: f32,
}

impl SteeringSensitivity {
    pub(super) fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" => Ok(Self::Low),
            "medium" | "med" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            other => Err(format!(
                "unknown --steer-sens `{other}` (expected low|medium|high)"
            )),
        }
    }

    pub(super) fn next(self) -> Self {
        match self {
            Self::Low => Self::Medium,
            Self::Medium => Self::High,
            Self::High => Self::Low,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Low => "LOW",
            Self::Medium => "MEDIUM",
            Self::High => "HIGH",
        }
    }

    pub(super) fn cli_tag(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub(super) fn profile(self) -> SteeringProfile {
        match self {
            Self::Low => SteeringProfile {
                turn_in_rate: 2.4,
                return_rate: 6.0,
                exponent: 1.8,
                speed_atten: 0.55,
                floor: 0.40,
                handbrake_floor: 0.50,
            },
            Self::Medium => SteeringProfile {
                turn_in_rate: 3.2,
                return_rate: 7.0,
                exponent: 1.6,
                speed_atten: 0.45,
                floor: 0.50,
                handbrake_floor: 0.55,
            },
            Self::High => SteeringProfile {
                turn_in_rate: 5.5,
                return_rate: 10.5,
                exponent: 1.25,
                speed_atten: 0.64,
                floor: 0.36,
                handbrake_floor: 0.52,
            },
        }
    }
}

#[derive(Clone, serde::Deserialize)]
pub(super) struct RallyCheckpoint {
    pub sensor: String,
    pub position: [f32; 3],
    #[serde(default)]
    pub yaw: f32,
}

#[derive(Clone, serde::Deserialize)]
pub(super) struct RallyManifest {
    #[serde(default = "default_total_laps")]
    pub total_laps: u32,
    #[serde(default = "default_spawn_position")]
    pub spawn_position: [f32; 3],
    #[serde(default)]
    pub spawn_yaw: f32,
    #[serde(default)]
    pub waypoints: Vec<[f32; 3]>,
    #[serde(default)]
    pub checkpoints: Vec<RallyCheckpoint>,
    #[serde(default = "default_rival_nodes")]
    pub rival_nodes: Vec<String>,
    #[serde(default)]
    pub field_size: Option<usize>,
    #[serde(default)]
    pub ai_rivals: bool,
    #[serde(default)]
    pub grid: Option<GridManifest>,
    #[serde(default)]
    pub track: Option<TrackManifest>,
    #[serde(default = "default_rival_ride_height")]
    pub rival_ride_height: f32,
    #[serde(default = "default_rival_wheel_offsets")]
    pub rival_wheel_offsets: [[f32; 3]; 4],
    #[serde(default = "default_rival_wheel_radius")]
    pub rival_wheel_radius: f32,
    #[serde(default = "default_rival_wheel_base_rot")]
    pub rival_wheel_base_rot: [f32; 4],
    #[serde(default = "default_respawn_drop")]
    pub respawn_drop: f32,
}

#[derive(Clone)]
pub(super) struct RallyHudState {
    pub total_laps: u32,
    pub spawn_position: Vec3,
    pub spawn_yaw: f32,
    pub waypoints: Vec<Vec3>,
    pub checkpoints: Vec<RallyCheckpoint>,
    pub rival_nodes: Vec<String>,
    pub rival_colors: Vec<[f32; 3]>,
    pub director: Option<RaceDirector>,
    pub min_xz: [f32; 2],
    pub span_xz: f32,
    pub waypoints_2d: Vec<[f32; 2]>,
    pub player_2d: [f32; 2],
    pub rivals_2d: Vec<[f32; 2]>,
    pub countdown_timer: f32,
    pub last_countdown_step: i32,
    pub countdown_done: bool,
    pub lap: u32,
    pub sector: usize,
    pub lap_time: f32,
    pub best_lap: Option<f32>,
    pub total_time: f32,
    pub finished: bool,
    pub place: u32,
    pub speed_kmh: f32,
    pub signed_speed_mps: f32,
    pub peak_speed_kmh: f32,
    pub smoothed_steer: f32,
    pub steer_sens: SteeringSensitivity,
    pub min_up_y: f32,
    pub gear: u8,
    pub rpm_norm: f32,
    pub drift_charge: f32,
    pub drift_tier: u8,
    pub drift_peak: f32,
    pub nitro: f32,
    pub boost_timer: f32,
    pub manual_boost_active: bool,
    pub prev_handbrake: bool,
    pub offtrack_timer: f32,
    pub event_cursor: u64,
    pub last_safe_pos: Vec3,
    pub last_safe_yaw: f32,
    pub last_checkpoint_time: f32,
    pub rival_laps: Vec<u32>,
    pub rival_prev_frac: Vec<f32>,
    pub stage_name: String,
    pub stage_biome: String,
    pub stage_difficulty: String,
    pub stage_index: usize,
    pub stage_count: usize,
    pub has_garage: bool,
    pub respawn_drop: f32,
    pub car_id: Option<String>,
    pub car_name: String,
    pub engine_kind: EngineKind,
    pub engine_pitch: f32,
    pub top_speed_mps: f32,
    pub handling: VehicleHandling,
    pub rival_car_ids: Vec<String>,
    pub wall_hits: u32,
    pub respawns: u32,
    pub camera_mode: RallyCameraMode,
    pub cam_smooth_eye: Option<Vec3>,
    pub cam_smooth_target: Option<Vec3>,
    pub cached_standings: Vec<StandingRow>,
    pub standings_refresh_timer: f32,
    pub prev_progress: f32,
    pub wrong_way_timer: f32,
    pub wrong_way: bool,
    pub slipstream_active: bool,
    pub slipstream_timer: f32,
    pub prelaunch_throttle_secs: f32,
    pub skill_chain: SkillChainState,
    pub new_track_record: bool,
    pub record_saved: bool,
}

impl RallyHudState {
    #[cfg(test)]
    pub(super) fn from_manifest(manifest: Option<&RallyManifest>) -> Self {
        Self::from_manifest_with_race(manifest, &[], &[], None, 1, None, Difficulty::Normal)
    }

    pub(super) fn from_manifest_with_race(
        manifest: Option<&RallyManifest>,
        drivers: &[DriverEntry],
        cars: &[CarEntry],
        selected_car: Option<&CarEntry>,
        seed: u64,
        grid_slot_override: Option<usize>,
        difficulty: Difficulty,
    ) -> Self {
        let total_laps = manifest.map_or(3, |m| m.total_laps.max(1));
        let spawn_position = manifest
            .map(|m| Vec3::from_array(m.spawn_position))
            .unwrap_or_else(|| Vec3::new(0.0, 1.03, -12.0));
        let spawn_yaw = manifest.map_or(0.0, |m| m.spawn_yaw);
        let handling = selected_car
            .and_then(|c| c.merged_handling().ok())
            .unwrap_or_else(VehicleHandling::arcade_gt);
        let engine_kind = selected_car
            .and_then(|c| c.engine_kind().ok())
            .unwrap_or(EngineKind::V8);
        let engine_pitch = selected_car.map_or(1.0, |c| c.audio.pitch);
        let car_id = selected_car.map(|c| c.id.clone());
        let car_name = selected_car.map(|c| c.name.clone()).unwrap_or_default();
        let top_speed_mps = handling.top_speed;
        let director = manifest.and_then(|m| {
            RaceDirector::from_manifest(
                m,
                drivers,
                cars,
                car_id.as_deref(),
                seed,
                grid_slot_override,
                difficulty,
            )
        });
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
        let rival_colors = director
            .as_ref()
            .map(|d| d.rival_colors())
            .unwrap_or_default();

        let rival_car_ids = director
            .as_ref()
            .map(|d| d.rival_cars().to_vec())
            .unwrap_or_else(|| {
                manifest
                    .map(|m| super::race::assign_manifest_rival_cars(m, cars, car_id.as_deref(), seed))
                    .unwrap_or_default()
            });

        let initial_place = director.as_ref().map_or(1, RaceDirector::player_place);
        let initial_standings = director
            .as_ref()
            .map(|d| d.standings().to_vec())
            .unwrap_or_default();
        let initial_progress = director
            .as_ref()
            .map_or(0.0, RaceDirector::player_progress);
        let respawn_drop = manifest.map_or(6.0, |m| m.respawn_drop.clamp(1.5, 40.0));
        Self {
            total_laps,
            spawn_position,
            spawn_yaw,
            waypoints,
            checkpoints,
            rival_nodes,
            rival_colors,
            director,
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
            place: initial_place,
            speed_kmh: 0.0,
            signed_speed_mps: 0.0,
            peak_speed_kmh: 0.0,
            smoothed_steer: 0.0,
            steer_sens: SteeringSensitivity::Medium,
            min_up_y: 1.0,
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
            stage_biome: String::new(),
            stage_difficulty: String::new(),
            stage_index: 0,
            stage_count: 1,
            has_garage: false,
            respawn_drop,
            car_id,
            car_name,
            engine_kind,
            engine_pitch,
            top_speed_mps,
            handling,
            rival_car_ids,
            wall_hits: 0,
            respawns: 0,
            camera_mode: RallyCameraMode::Chase,
            cam_smooth_eye: None,
            cam_smooth_target: None,
            cached_standings: initial_standings,
            standings_refresh_timer: 0.0,
            prev_progress: initial_progress,
            wrong_way_timer: 0.0,
            wrong_way: false,
            slipstream_active: false,
            slipstream_timer: 0.0,
            prelaunch_throttle_secs: 0.0,
            skill_chain: SkillChainState::new(initial_place),
            new_track_record: false,
            record_saved: false,
        }
    }

    pub(super) fn set_stage_meta(&mut self, index: usize, count: usize, name: &str, difficulty: &str) {
        self.stage_index = index;
        self.stage_count = count.max(1);
        self.stage_name = name.to_owned();
        self.stage_difficulty = difficulty.to_owned();
    }

    pub(super) fn set_stage_biome(&mut self, biome: &str) {
        self.stage_biome = biome.to_owned();
    }

    pub(super) fn cycle_steer_sensitivity(&mut self) -> SteeringSensitivity {
        self.steer_sens = self.steer_sens.next();
        self.steer_sens
    }

    pub(super) fn prepare_race_start(
        &mut self,
        scene: &mut LightingEnvSession,
    ) -> Option<(Vec3, f32)> {
        let director = self.director.as_mut()?;
        director.reset();
        let (pos, yaw) = director.player_start_pose();
        self.spawn_position = pos;
        self.spawn_yaw = yaw;
        self.last_safe_pos = pos;
        self.last_safe_yaw = yaw;
        self.place = director.player_place();
        self.player_2d = normalize_minimap_point(pos, self.min_xz, self.span_xz);
        let rival_pos = director.rival_world_positions();
        self.rivals_2d = rival_pos
            .iter()
            .map(|p| normalize_minimap_point(*p, self.min_xz, self.span_xz))
            .collect();
        self.rival_colors = director.rival_colors();
        director.sync_poses_to_scene(scene);
        Some((pos, yaw))
    }

    pub(super) fn grid_toast(&self) -> String {
        if let Some(d) = &self.director {
            format!("GRID P{}", d.player_slot() + 1)
        } else {
            "3..2..1..".to_owned()
        }
    }

    pub(super) fn race_results_settled(&self) -> bool {
        self.director
            .as_ref()
            .map_or(self.finished, |d| d.results_settled())
    }

    pub(super) fn reset(&mut self) {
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
        self.min_up_y = 1.0;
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
        self.cam_smooth_eye = None;
        self.cam_smooth_target = None;
        self.standings_refresh_timer = 0.0;
        self.wrong_way_timer = 0.0;
        self.wrong_way = false;
        self.slipstream_active = false;
        self.slipstream_timer = 0.0;
        self.prelaunch_throttle_secs = 0.0;
        self.new_track_record = false;
        self.record_saved = false;
        self.player_2d = normalize_minimap_point(self.spawn_position, self.min_xz, self.span_xz);
        self.rivals_2d.clear();
        if let Some(d) = &mut self.director {
            d.reset();
            self.place = d.player_place();
            self.rival_colors = d.rival_colors();
            self.cached_standings = d.standings().to_vec();
            self.prev_progress = d.player_progress();
        }
        self.skill_chain = SkillChainState::new(self.place);
    }

    pub(super) fn track_fraction(&self, pos: Vec3) -> f32 {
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

    pub(super) fn update_ranking(&mut self, player_pos: Vec3, rival_positions: &[Vec3]) {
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

    pub(super) fn apply_sensor_event(&mut self, sensor: &str) -> Option<(&'static str, &'static str)> {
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
            self.skill_chain.bank_now();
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

pub(super) fn compute_minimap_bounds(points: &[Vec3]) -> ([f32; 2], f32) {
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

pub(super) fn normalize_minimap_point(point: Vec3, min_xz: [f32; 2], span_xz: f32) -> [f32; 2] {
    [
        ((point.x - min_xz[0]) / span_xz).clamp(0.03, 0.97),
        ((point.z - min_xz[1]) / span_xz).clamp(0.03, 0.97),
    ]
}

pub(super) fn format_race_time(seconds: f32) -> String {
    let clamped = seconds.max(0.0);
    let mins = (clamped / 60.0).floor() as u32;
    let secs = clamped % 60.0;
    format!("{mins:02}:{secs:05.2}")
}

pub(super) fn ordinal_place(place: u32) -> String {
    let rem100 = place % 100;
    let suffix = if (11..=13).contains(&rem100) {
        "TH"
    } else {
        match place % 10 {
            1 => "ST",
            2 => "ND",
            3 => "RD",
            _ => "TH",
        }
    };
    format!("{place}{suffix}")
}

impl HudState {
    pub(super) fn rally_prepare_input(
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
                if rally.countdown_timer <= 0.65 && throttle_held > 0.2 {
                    rally.prelaunch_throttle_secs += dt;
                }
                let step = rally.countdown_timer.ceil() as i32;
                if step != rally.last_countdown_step && step > 0 {
                    rally.last_countdown_step = step;
                    play_countdown = Some(false);
                }
                if rally.countdown_timer <= 0.0 {
                    rally.countdown_done = true;
                    rally.last_countdown_step = 0;
                    play_countdown = Some(true);
                    if throttle_held > 0.2 || rally.prelaunch_throttle_secs >= 0.25 {
                        rally.boost_timer = rally.boost_timer.max(0.65);
                        toast_msg = Some(("PERFECT LAUNCH!", 1.2));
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

                // Progressive non-linear steering ramp + speed attenuation governed by SteeringProfile.
                let profile = rally.steer_sens.profile();
                let steer_target = steer_held.clamp(-1.0, 1.0);
                let reversing_steer = rally.smoothed_steer.abs() > 0.05
                    && steer_target.signum() != rally.smoothed_steer.signum();
                let ramp_rate = if steer_target.abs() < 0.05 || reversing_steer {
                    profile.return_rate
                } else {
                    profile.turn_in_rate
                };
                let max_delta = ramp_rate * dt;
                let delta = (steer_target - rally.smoothed_steer).clamp(-max_delta, max_delta);
                rally.smoothed_steer = (rally.smoothed_steer + delta).clamp(-1.0, 1.0);

                let shaped_steer =
                    rally.smoothed_steer.signum() * rally.smoothed_steer.abs().powf(profile.exponent);
                let abs_speed = rally.signed_speed_mps.abs();
                let base_scale = (1.0 - (abs_speed / 44.0).clamp(0.0, 1.0) * profile.speed_atten)
                    .clamp(profile.floor, 1.0);
                let speed_scale = if handbrake_held {
                    base_scale.max(profile.handbrake_floor)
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
                } else if rally.slipstream_active
                    && rally.slipstream_timer >= 0.35
                    && out_throttle > 0.2
                    && !out_brake
                    && rally.smoothed_steer.abs() < 0.18
                    && rally.speed_kmh < 185.0
                {
                    0.18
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

    /// Advances AI racers when green and synchronizes `set_node_pose` before physics steps.
    pub(super) fn rally_step_rivals(&mut self, dt: f32, scene: &mut LightingEnvSession) {
        if let Some(rally) = self.rally_mut() {
            let green = rally.countdown_done;
            if let Some(director) = rally.director.as_mut() {
                director.step_and_push_poses(dt, green, scene);
            }
        }
    }

    pub(super) fn rally_sync_scene(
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
        let up_y = scene.vehicle_up_y();
        let cursor = self.rally().map_or(0, |r| r.event_cursor);
        let (next_cursor, events) = scene.physics_events_since(cursor);
        let has_director = self.rally().is_some_and(|r| r.director.is_some());
        let rival_positions: Vec<Vec3> = if has_director {
            Vec::new()
        } else {
            self.rally()
                .map(|r| {
                    r.rival_nodes
                        .iter()
                        .filter_map(|name| scene.node_world_position(name))
                        .collect()
                })
                .unwrap_or_default()
        };

        if let Some(rally) = self.rally_mut() {
            rally.event_cursor = next_cursor;
            if let Some(up_y) = up_y {
                rally.min_up_y = rally.min_up_y.min(up_y);
            }

            let mut collided_bodies: Vec<&str> = Vec::new();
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
                        ev.second.name.as_str()
                    } else {
                        ev.first.name.as_str()
                    };
                    if other.starts_with("rival_") {
                        collided_bodies.push(other);
                    }
                    if !other.starts_with("deck")
                        && !other.starts_with("ramp")
                        && !other.starts_with("bridge")
                        && !other.starts_with("ground")
                        && rally.countdown_done
                    {
                        sound_collision = true;
                        if !other.starts_with("rival_") {
                            rally.wall_hits += 1;
                        }
                    }
                }
            }

            if let Some(tel) = telemetry {
                rally.signed_speed_mps = tel.speed;
                let kmh = (tel.speed.abs() * 3.6).min(240.0);
                rally.speed_kmh = kmh;
                rally.peak_speed_kmh = rally.peak_speed_kmh.max(kmh);
                let (gear, rpm_norm, _) =
                    arcade_gear_curve_scaled(tel.speed.abs(), rally.top_speed_mps);
                rally.gear = gear;
                rally.rpm_norm = rpm_norm;
                rally.drift_peak = rally.drift_peak.max(tel.drift_ratio);

                let min_xz = rally.min_xz;
                let span_xz = rally.span_xz;
                let finished = rally.finished;
                let total_time = rally.total_time;
                rally.slipstream_active = false;
                if sound_collision {
                    rally.skill_chain.on_collision();
                } else {
                    rally.skill_chain.step(dt);
                }
                let mut wrong_way_sample = false;
                let mut track_fwd_y = 0.0_f32;
                let mut broadcast_post: Option<Vec3> = None;

                if let Some(director) = rally.director.as_mut() {
                    director.observe_player_and_contacts(
                        tel.position,
                        tel.speed,
                        finished,
                        total_time,
                        &collided_bodies,
                    );
                    rally.player_2d = normalize_minimap_point(tel.position, min_xz, span_xz);
                    rally.rivals_2d = director
                        .rival_world_positions()
                        .into_iter()
                        .map(|p| normalize_minimap_point(p, min_xz, span_xz))
                        .collect();
                    rally.rival_colors = director.rival_colors();
                    rally.place = director.player_place();

                    let tfwd = director.player_track_fwd();
                    let car_yaw_fwd = Vec3::new(tel.yaw.sin(), 0.0, tel.yaw.cos());
                    if tfwd.x * car_yaw_fwd.x + tfwd.z * car_yaw_fwd.z > 0.65 {
                        track_fwd_y = tfwd.y;
                    }
                    broadcast_post = Some(director.broadcast_camera_post());

                    let cur_prog = director.player_progress();
                    let delta_prog = cur_prog - rally.prev_progress;
                    rally.prev_progress = cur_prog;
                    if rally.countdown_done
                        && !rally.finished
                        && tel.speed.abs() > 5.0
                        && delta_prog < -0.5 * dt
                    {
                        wrong_way_sample = true;
                    }

                    if rally.countdown_done
                        && !rally.finished
                        && rally.boost_timer <= 0.0
                        && tel.speed > 25.0
                        && director.player_slipstream_target().is_some()
                    {
                        rally.slipstream_active = true;
                        rally.slipstream_timer += dt;
                        if rally.slipstream_timer >= 0.25 {
                            rally.nitro = (rally.nitro + 0.18 * dt).min(1.0);
                            if !sound_collision {
                                rally.skill_chain.add_points(90.0 * dt, "SLIPSTREAM");
                            }
                        }
                    } else {
                        rally.slipstream_timer = 0.0;
                    }

                    if rally.countdown_done && !rally.finished && !sound_collision {
                        if let Some(clearance) = director.nearest_rival_clearance(tel.position) {
                            if clearance < 3.8
                                && tel.speed > 18.0
                                && rally.skill_chain.near_miss_cooldown <= 0.0
                            {
                                rally.skill_chain.add_points(250.0, "NEAR MISS");
                                rally.skill_chain.near_miss_cooldown = 1.5;
                            }
                        }
                    }

                    rally.standings_refresh_timer += dt;
                    if rally.standings_refresh_timer >= 0.25
                        || rally.finished
                        || rally.cached_standings.is_empty()
                    {
                        rally.standings_refresh_timer = 0.0;
                        rally.cached_standings = director.standings().to_vec();
                    }
                } else {
                    rally.update_ranking(tel.position, &rival_positions);
                }

                if wrong_way_sample {
                    rally.wrong_way_timer += dt;
                } else {
                    rally.wrong_way_timer = (rally.wrong_way_timer - dt * 2.5).max(0.0);
                }
                rally.wrong_way = rally.wrong_way_timer >= 1.0;

                if rally.countdown_done && !rally.finished && !sound_collision {
                    if rally.drift_charge > 0.08 && tel.speed > 14.0 {
                        rally.skill_chain.add_points(120.0 * dt, "DRIFT");
                    }
                    if tel.grounded_wheels == 0 {
                        rally.skill_chain.was_airborne = true;
                        rally.skill_chain.airtime_secs += dt;
                    } else if rally.skill_chain.was_airborne {
                        if rally.skill_chain.airtime_secs >= 0.35 {
                            let pts = (rally.skill_chain.airtime_secs * 350.0).min(1200.0);
                            rally.skill_chain.add_points(pts, "AIRTIME");
                        }
                        rally.skill_chain.was_airborne = false;
                        rally.skill_chain.airtime_secs = 0.0;
                    }
                    if rally.place < rally.skill_chain.last_place
                        && rally.total_time > 2.5
                    {
                        rally.skill_chain.add_points(400.0, "OVERTAKE");
                        if toast_msg.is_none() {
                            toast_msg = Some((format!("UP TO {}!", ordinal_place(rally.place)), 1.0));
                        }
                    }
                }
                rally.skill_chain.last_place = rally.place;
                if rally.finished {
                    rally.skill_chain.bank_now();
                }

                apply_rally_camera(
                    rally.camera_mode,
                    &tel,
                    track_fwd_y,
                    rally.boost_timer > 0.0,
                    broadcast_post,
                    &mut rally.cam_smooth_eye,
                    &mut rally.cam_smooth_target,
                    dt,
                    scene,
                );

                if let Some(audio) = audio {
                    audio.drive_geared(tel.speed, rally.gear, rally.rpm_norm);
                    audio.update_drift(tel.drift_ratio);
                }

                let track_y = rally.director.as_ref().map(RaceDirector::player_track_height);
                let offtrack = is_vehicle_offtrack(
                    tel.position.y,
                    track_y,
                    rally.respawn_drop,
                    rally.countdown_done,
                    tel.grounded_wheels,
                    tel.speed.abs(),
                );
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

    pub(super) fn view_rally<'a>(&'a self, rally: &'a RallyHudState) -> SurfaceElement<'a, String> {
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
            let tag = match (
                rally.stage_biome.is_empty(),
                rally.stage_difficulty.is_empty(),
            ) {
                (false, false) => Some(format!(
                    "{} | {}",
                    rally.stage_biome.to_uppercase(),
                    rally.stage_difficulty.to_uppercase()
                )),
                (false, true) => Some(rally.stage_biome.to_uppercase()),
                (true, false) => Some(rally.stage_difficulty.to_uppercase()),
                (true, true) => None,
            };
            match tag {
                Some(t) => format!("{}. {} [{}]", rally.stage_index + 1, rally.stage_name.to_uppercase(), t),
                None => format!("{}. {}", rally.stage_index + 1, rally.stage_name.to_uppercase()),
            }
        } else {
            "PRISM COAST RALLY".to_owned()
        };
        let sector_text = if rally.stage_count > 1 {
            format!(
                "SECTOR {}/{}   TRACK {}/{}   STEER {}",
                rally.sector + 1,
                rally.checkpoints.len().max(1),
                rally.stage_index + 1,
                rally.stage_count,
                rally.steer_sens.label(),
            )
        } else {
            format!(
                "SECTOR {}/{}   STEER {}",
                rally.sector + 1,
                rally.checkpoints.len().max(1),
                rally.steer_sens.label(),
            )
        };
        let mut card_rows: Vec<SurfaceElement<'a, String>> = vec![text(header_label).size(13).color(cyan).into()];
        if !rally.car_name.is_empty() {
            card_rows.push(
                text(format!(
                    "{} | {}",
                    rally.car_name.to_uppercase(),
                    rally.engine_kind.as_str().to_uppercase()
                ))
                .size(11)
                .color(gold)
                .into(),
            );
        }
        card_rows.push(
            row![
                text(format!("POS {} / {total_racers}", ordinal_place(rally.place)))
                    .size(22)
                    .color(place_color),
                text(format!("LAP {} / {}", rally.lap.min(rally.total_laps), rally.total_laps))
                    .size(20)
                    .color(Color::WHITE),
            ]
            .spacing(16)
            .align_y(Alignment::Center)
            .into(),
        );
        card_rows.push(text(sector_text).size(12).color(slate).into());
        let top_left_card = container(column(card_rows).spacing(3))
            .padding([10, 16])
            .style(move |_| hud_panel_style(Color::from_rgba8(96, 224, 245, 0.55)));

        let top_left: SurfaceElement<'a, String> = if !rally.finished && !rally.cached_standings.is_empty() {
            let standings = &rally.cached_standings;
            let mut visible_indices: Vec<usize> = Vec::with_capacity(6);
            if standings.len() <= 6 {
                visible_indices.extend(0..standings.len());
            } else {
                let player_idx = standings.iter().position(|r| r.is_player);
                if player_idx.is_some_and(|idx| idx < 6) {
                    visible_indices.extend(0..6);
                } else {
                    visible_indices.extend(0..5);
                    if let Some(p_idx) = player_idx {
                        visible_indices.push(p_idx);
                    }
                }
            }
            let mut board_rows: Vec<SurfaceElement<'a, String>> = Vec::with_capacity(visible_indices.len());
            for idx in visible_indices {
                let row_item = &standings[idx];
                let c = Color::from_rgb(row_item.color[0], row_item.color[1], row_item.color[2]);
                let label_color = if row_item.is_player { gold } else { Color::WHITE };
                let gap_text = if row_item.place == 1 {
                    "LEADER".to_owned()
                } else {
                    format!("+{:.1}s", row_item.gap_s)
                };
                board_rows.push(
                    row![
                        container(Space::new().width(6.0).height(6.0)).style(move |_| {
                            iced::widget::container::Style {
                                background: Some(Background::Color(c)),
                                border: Border { radius: 3.0.into(), ..Default::default() },
                                ..Default::default()
                            }
                        }),
                        text(format!("P{}", row_item.place))
                            .size(11)
                            .color(label_color)
                            .width(24),
                        text(row_item.code.clone())
                            .size(11)
                            .color(label_color)
                            .width(34),
                        text(gap_text)
                            .size(11)
                            .color(if row_item.place == 1 { gold } else { cyan }),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .into(),
                );
            }
            let board = container(column(board_rows).spacing(2))
                .padding([6, 12])
                .style(move |_| hud_panel_style(Color::from_rgba8(96, 224, 245, 0.35)));
            column![top_left_card, board].spacing(6).into()
        } else {
            top_left_card.into()
        };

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
        let fallback_colors = [
            Color::from_rgb8(86, 178, 255),
            Color::from_rgb8(255, 206, 72),
            Color::from_rgb8(92, 232, 152),
        ];
        for (idx, [rx, ry]) in rally.rivals_2d.iter().enumerate() {
            let dot_color = rally
                .rival_colors
                .get(idx)
                .map(|c| Color::from_rgb(c[0], c[1], c[2]))
                .unwrap_or_else(|| fallback_colors[idx % fallback_colors.len()]);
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
            let mut body_items: Vec<SurfaceElement<'a, String>> = vec![
                text(format!("FINISH - {} PLACE!", ordinal_place(rally.place)))
                    .size(34)
                    .color(gold)
                    .into(),
            ];
            if !rally.car_name.is_empty() {
                body_items.push(
                    text(format!("VEHICLE: {}", rally.car_name.to_uppercase()))
                        .size(14)
                        .color(emerald)
                        .into(),
                );
            }
            body_items.extend([
                text(format!(
                    "TOTAL TIME {}    BEST LAP {best_label}",
                    format_race_time(rally.total_time)
                ))
                .size(17)
                .color(cyan)
                .into(),
                text(format!(
                    "TOP SPEED {:.0} KM/H    SKILL SCORE {}",
                    rally.peak_speed_kmh,
                    rally.skill_chain.total_score()
                ))
                .size(14)
                .color(slate)
                .into(),
            ]);
            if rally.new_track_record {
                body_items.push(
                    container(text("NEW TRACK RECORD!").size(13).color(gold))
                        .padding([3, 12])
                        .style(move |_| hud_panel_style(gold))
                        .into(),
                );
            }
            if let Some(director) = &rally.director {
                let standings = director.standings();
                let compact = standings.len() > 6;
                let row_size = if compact { 12 } else { 13 };
                let style_size = if compact { 10 } else { 12 };
                let make_row = |row_item: &super::race::StandingRow| -> SurfaceElement<'a, String> {
                    let row_color = if row_item.is_player { gold } else { Color::WHITE };
                    let t_label = row_item
                        .time
                        .map(format_race_time)
                        .unwrap_or_else(|| "RACING...".to_owned());
                    row![
                        text(format!("P{}", row_item.place))
                            .size(row_size)
                            .color(row_color)
                            .width(if compact { 28 } else { 36 }),
                        text(row_item.name.clone())
                            .size(row_size)
                            .color(row_color)
                            .width(if compact { 124 } else { 150 }),
                        text(row_item.style.to_uppercase())
                            .size(style_size)
                            .color(slate)
                            .width(if compact { 88 } else { 110 }),
                        text(t_label).size(row_size).color(cyan),
                    ]
                    .spacing(if compact { 6 } else { 8 })
                    .align_y(Alignment::Center)
                    .into()
                };
                let standings_body: SurfaceElement<'a, String> = if compact {
                    let split = standings.len().div_ceil(2);
                    let left_rows: Vec<_> = standings[..split].iter().map(make_row).collect();
                    let right_rows: Vec<_> = standings[split..].iter().map(make_row).collect();
                    row![
                        column(left_rows).spacing(4),
                        column(right_rows).spacing(4),
                    ]
                    .spacing(20)
                    .align_y(Alignment::Start)
                    .into()
                } else {
                    let rows_col: Vec<_> = standings.iter().map(make_row).collect();
                    column(rows_col).spacing(4).into()
                };
                body_items.push(
                    container(standings_body)
                        .padding([10, 14])
                        .style(|_| hud_panel_style(Color::from_rgba8(96, 224, 245, 0.45)))
                        .into(),
                );
            }
            body_items.push(
                text(if rally.has_garage {
                    if rally.stage_index + 1 < rally.stage_count {
                        "Press [ENTER] Garage   |   [N] Next Stage   |   [R] Race Again   |   [ESC] Garage"
                    } else {
                        "Press [ENTER] Garage   |   [R] Race Again   |   [ESC] Garage"
                    }
                } else if rally.stage_index + 1 < rally.stage_count {
                    "Press [N] Next Stage   |   [R] Race Again   |   [ESC] Quit"
                } else {
                    "Press [R] to Race Again   |   [ESC] to Quit"
                })
                .size(15)
                .color(Color::WHITE)
                .into(),
            );
            container(
                container(
                    column(body_items)
                        .spacing(7)
                        .align_x(Alignment::Center),
                )
                .padding([16, 26])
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
            let lit_pods = match count_num {
                3 => 2,
                2 => 4,
                _ => 5,
            };
            let mut pods: Vec<SurfaceElement<'a, String>> = Vec::with_capacity(5);
            for i in 0..5 {
                let lit = i < lit_pods;
                let pod_c = if lit {
                    Color::from_rgb8(255, 62, 62)
                } else {
                    Color::from_rgba8(54, 62, 78, 0.85)
                };
                pods.push(
                    container(Space::new().width(16.0).height(16.0))
                        .style(move |_| iced::widget::container::Style {
                            background: Some(Background::Color(pod_c)),
                            border: Border {
                                color: Color::from_rgba8(220, 230, 245, 0.55),
                                width: 1.0,
                                radius: 8.0.into(),
                            },
                            ..Default::default()
                        })
                        .into(),
                );
            }
            let lights_bar = container(row(pods).spacing(10).align_y(Alignment::Center))
                .padding([8, 16])
                .style(move |_| hud_panel_style(Color::from_rgba8(255, 86, 86, 0.72)));
            container(
                column![
                    lights_bar,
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
            .padding(Padding { top: 36.0, bottom: 0.0, left: 0.0, right: 0.0 })
            .align_x(Alignment::Center)
            .align_y(iced::alignment::Vertical::Top)
            .into()
        } else if rally.wrong_way {
            container(
                container(
                    text("WRONG WAY - TURN AROUND!")
                        .size(22)
                        .color(Color::from_rgb8(255, 92, 92)),
                )
                .padding([10, 24])
                .style(move |_| hud_panel_style(Color::from_rgb8(255, 80, 80))),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([14, 0])
            .align_x(Alignment::Center)
            .align_y(iced::alignment::Vertical::Top)
            .into()
        } else {
            let mut center_badges: Vec<SurfaceElement<'a, String>> = Vec::new();
            if let Some((msg, _)) = &self.toast {
                center_badges.push(
                    container(text(msg.clone()).size(18).color(gold))
                        .padding([8, 18])
                        .style(move |_| hud_panel_style(gold))
                        .into(),
                );
            }
            if rally.slipstream_active && rally.slipstream_timer >= 0.25 {
                center_badges.push(
                    container(text("DRAFTING +NITRO").size(13).color(cyan))
                        .padding([4, 12])
                        .style(move |_| hud_panel_style(cyan))
                        .into(),
                );
            }
            if rally.skill_chain.live_points >= 10.0 {
                let pts = rally.skill_chain.live_points.round() as u64;
                let tag = if rally.skill_chain.active_tag.is_empty() {
                    "STUNT"
                } else {
                    rally.skill_chain.active_tag.as_str()
                };
                center_badges.push(
                    container(
                        text(format!("SKILL {pts} x{:.1}  [{tag}]", rally.skill_chain.multiplier))
                            .size(13)
                            .color(gold),
                    )
                    .padding([4, 14])
                    .style(move |_| hud_panel_style(gold))
                    .into(),
                );
            }
            if center_badges.is_empty() {
                Space::new().height(Length::Fill).into()
            } else {
                container(column(center_badges).spacing(6).align_x(Alignment::Center))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding([8, 0])
                    .align_x(Alignment::Center)
                    .align_y(iced::alignment::Vertical::Top)
                    .into()
            }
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
            format!(
                "[W/S] Drive | [A/D] Steer | [SPACE] Drift | [E] Nitro | [C] Cam:{} | [T] Steer:{} | [1-{}] Tracks | [R] Reset",
                rally.camera_mode.label(),
                rally.steer_sens.label(),
                rally.stage_count.min(7),
            )
        } else {
            format!(
                "[W/S] Drive | [A/D] Steer | [SPACE] Drift | [E] Nitro | [C] Cam:{} | [T] Steer:{} | [R] Reset | [P] Pause",
                rally.camera_mode.label(),
                rally.steer_sens.label()
            )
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

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_rally_camera(
    mode: RallyCameraMode,
    tel: &VehicleTelemetry,
    track_fwd_y: f32,
    boost_active: bool,
    broadcast_post: Option<Vec3>,
    smooth_eye: &mut Option<Vec3>,
    smooth_target: &mut Option<Vec3>,
    dt: f32,
    scene: &mut LightingEnvSession,
) {
    if mode == RallyCameraMode::Chase {
        scene.set_camera_pose_override(None);
        scene.set_camera_fov_override(None);
        *smooth_eye = None;
        *smooth_target = None;
        return;
    }
    let fwd = Vec3::new(tel.yaw.sin(), track_fwd_y.clamp(-0.28, 0.28), tel.yaw.cos())
        .normalize_or(Vec3::Z);
    let (desired_eye, desired_target, fov, damp_rate) = match mode {
        RallyCameraMode::Chase => unreachable!(),
        RallyCameraMode::FarChase => (
            tel.position - fwd * 11.4 + Vec3::Y * 3.45,
            tel.position + fwd * 8.0 + Vec3::Y * 1.10,
            if boost_active { 74.0 } else { 66.0 },
            9.5,
        ),
        RallyCameraMode::Hood => (
            tel.position + fwd * 1.15 + Vec3::Y * 0.96,
            tel.position + fwd * 30.0 + Vec3::Y * 0.65,
            if boost_active { 80.0 } else { 72.0 },
            0.0,
        ),
        RallyCameraMode::Cinematic => (
            broadcast_post.unwrap_or_else(|| tel.position + Vec3::new(14.0, 7.5, 16.0)),
            tel.position + Vec3::Y * 1.0,
            48.0,
            8.0,
        ),
    };
    let (eye, target) = if damp_rate > 0.0 {
        let alpha = 1.0 - (-dt * damp_rate).exp();
        let e = smooth_eye.map_or(desired_eye, |prev| prev.lerp(desired_eye, alpha));
        let t = smooth_target.map_or(desired_target, |prev| prev.lerp(desired_target, alpha));
        *smooth_eye = Some(e);
        *smooth_target = Some(t);
        (e, t)
    } else {
        *smooth_eye = Some(desired_eye);
        *smooth_target = Some(desired_target);
        (desired_eye, desired_target)
    };
    scene.set_camera_pose_override(Some((eye, target)));
    scene.set_camera_fov_override(Some(fov));
}

pub(super) fn is_vehicle_offtrack(
    pos_y: f32,
    track_y: Option<f32>,
    respawn_drop: f32,
    countdown_done: bool,
    grounded_wheels: u8,
    abs_speed: f32,
) -> bool {
    match track_y {
        Some(ty) => {
            pos_y < ty - respawn_drop
                || (countdown_done
                    && grounded_wheels <= 1
                    && (abs_speed < 4.0 || pos_y < ty - 1.5))
        }
        None => {
            pos_y < -1.8
                || (countdown_done
                    && grounded_wheels <= 1
                    && (abs_speed < 4.0 || pos_y < 0.25))
        }
    }
}

/// Quantized human-like digital keyboard driver (`W/S/A/D/E`) for full-race self-play verification.
pub(super) fn rally_autopilot_keys(
    rally: &RallyHudState,
    tel: &VehicleTelemetry,
) -> (f32, f32, bool, bool, bool) {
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

    // Physics-derived corner braking envelope along upcoming scan_m (26..80m) tuned for arcade_gt.
    let seg_dir = |idx: usize| -> Vec2 {
        let p = rally.waypoints[idx % n];
        let q = rally.waypoints[(idx + 1) % n];
        Vec2::new(q.x - p.x, q.z - p.z).normalize_or_zero()
    };
    let scan_m = (tel.speed.abs() * 1.85).clamp(28.0, 82.0);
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
        if walk_m <= 38.0 {
            turn_angle = turn_angle.max(local_bend).max(total_bend * 0.65);
        }
        let kappa_local = local_bend / step_len.max(4.0);
        let kappa_arc = total_bend / walk_m.max(8.0);
        let kappa = kappa_local.max(kappa_arc * 1.15);
        if kappa > 0.008 {
            let v_safe = (20.0 / kappa).sqrt().clamp(18.0, 46.0);
            let v_allowed = (v_safe * v_safe + 2.0 * 15.5 * (walk_m - 10.0).max(0.0)).sqrt();
            target_speed = target_speed.min(v_allowed);
        }
        prev_dir = next_dir;
    }

    // Trim corner target speed while boost-pad/nitro acceleration is active so tight turns don't overspeed.
    if rally.boost_timer > 0.0 && target_speed < 44.0 {
        target_speed = (target_speed - 4.0).max(18.0);
    }

    // Curvature- and lateral-aware lookahead along the 3D waypoint polyline.
    let mut look_dist = (tel.speed.abs() * 0.46).clamp(8.5, 22.0);
    if turn_angle > 0.28 {
        look_dist = look_dist.min(11.0);
    }
    if lateral_dist > 3.2 {
        look_dist = look_dist.min(8.5);
    }
    if lateral_dist > 5.0 && tel.speed.abs() < 10.0 {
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

    let dz_steer = if tel.speed > 30.0 { 0.022 } else { 0.018 };
    let steer_key = if err > dz_steer {
        -1.0
    } else if err < -dz_steer {
        1.0
    } else {
        0.0
    };

    let speed = tel.speed;

    let brake_overspeed = if rally.boost_timer > 0.0 { 1.0 } else { 4.0 };
    let (throttle, brake) =
        if (speed > target_speed + brake_overspeed) || (err.abs() > 0.55 && speed > 25.0) {
            (-1.0, true)
        } else if (speed > target_speed) || (err.abs() > 0.42 && speed > 28.0) {
            (0.0, false)
        } else {
            (1.0, false)
        };

    let nitro = throttle > 0.0
        && err.abs() < 0.08
        && turn_angle < 0.16
        && rally.nitro >= 0.35
        && speed > 16.0
        && speed < 44.0;
    (throttle, steer_key, brake, false, nitro)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        parse_hud_choice, parse_profile, parse_stage_index, GameHudKind, GameManifest, HudChoice,
        SceneProfile,
    };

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
        let locked = hud.rally_prepare_input(0.5, 1.0, 0.0, false, false, false, &mut audio);
        assert_eq!(locked.forward, 0.0);
        assert!(locked.brake);

        let _ = hud.rally_prepare_input(2.6, 1.0, 0.0, false, false, false, &mut audio);
        assert!(hud.rally().unwrap().countdown_done);
        assert!(hud.rally().unwrap().boost_timer > 0.4);

        hud.rally_mut().unwrap().speed_kmh = 40.0;
        for _ in 0..45 {
            let _ = hud.rally_prepare_input(1.0 / 60.0, 1.0, 0.8, false, true, false, &mut audio);
        }
        assert!(hud.rally().unwrap().drift_tier >= 1);
        let boosted = hud.rally_prepare_input(1.0 / 60.0, 1.0, 0.0, false, false, false, &mut audio);
        assert_eq!(boosted.boost, 1.0);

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

        for _ in 0..40 {
            let _ = hud.rally_prepare_input(1.0 / 60.0, 1.0, 1.0, false, false, false, &mut audio);
        }
        let low_speed_full = hud.rally_prepare_input(1.0 / 60.0, 1.0, 1.0, false, false, false, &mut audio);

        hud.rally_mut().unwrap().signed_speed_mps = 33.3;
        let high_speed_full = hud.rally_prepare_input(1.0 / 60.0, 1.0, 1.0, false, false, false, &mut audio);
        assert!(
            high_speed_full.strafe < low_speed_full.strafe * 0.75
                && high_speed_full.strafe > low_speed_full.strafe * 0.45,
            "low={} high={}",
            low_speed_full.strafe,
            high_speed_full.strafe
        );
    }

    #[test]
    fn steering_sensitivity_presets_parse_cycle_and_scale() {
        assert_eq!(SteeringSensitivity::parse("low").unwrap(), SteeringSensitivity::Low);
        assert_eq!(SteeringSensitivity::parse("MEDIUM").unwrap(), SteeringSensitivity::Medium);
        assert_eq!(SteeringSensitivity::parse("high").unwrap(), SteeringSensitivity::High);
        assert!(SteeringSensitivity::parse("ultra").is_err());

        assert_eq!(SteeringSensitivity::Low.next(), SteeringSensitivity::Medium);
        assert_eq!(SteeringSensitivity::Medium.next(), SteeringSensitivity::High);
        assert_eq!(SteeringSensitivity::High.next(), SteeringSensitivity::Low);

        let eval = |sens: SteeringSensitivity, speed_mps: f32| -> f32 {
            let mut hud = HudState::new(
                GameHudKind::Rally(Box::new(RallyHudState::from_manifest(None))),
                "av",
            );
            hud.rally_mut().unwrap().steer_sens = sens;
            let mut audio = None;
            let _ = hud.rally_prepare_input(3.1, 0.0, 0.0, false, false, false, &mut audio);
            hud.rally_mut().unwrap().signed_speed_mps = speed_mps;
            for _ in 0..8 {
                let _ = hud.rally_prepare_input(1.0 / 60.0, 1.0, 1.0, false, false, false, &mut audio);
            }
            hud.rally_prepare_input(1.0 / 60.0, 1.0, 1.0, false, false, false, &mut audio).strafe
        };
        let low = eval(SteeringSensitivity::Low, 30.0);
        let med = eval(SteeringSensitivity::Medium, 30.0);
        let high = eval(SteeringSensitivity::High, 30.0);
        assert!(low < med && med < high, "low={low} med={med} high={high}");
    }

    #[test]
    fn rally_rival_lap_wrap_updates_ranking_fairly() {
        let mut rally = RallyHudState::from_manifest(None);
        rally.lap = 1;
        rally.sector = 1;
        let wp_len = rally.waypoints.len();
        let near_end = rally.waypoints[wp_len - 1];
        let near_start = rally.waypoints[1];

        rally.update_ranking(rally.waypoints[wp_len / 3], &[near_end]);
        assert_eq!(rally.place, 2);

        rally.update_ranking(rally.waypoints[wp_len / 3], &[near_start]);
        assert_eq!(rally.rival_laps, vec![1]);
        assert_eq!(rally.place, 2);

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
        let (thr, steer, _, _, _) = rally_autopilot_keys(&rally, &tel_at(0.0, -20.0, 0.0));
        assert_eq!(thr, 1.0);
        assert_eq!(steer, 0.0);

        let (_, steer_left, _, _, _) = rally_autopilot_keys(&rally, &tel_at(-5.0, -20.0, 0.0));
        assert_eq!(steer_left, -1.0);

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

        let trailing_rival = rally.waypoints[rally.waypoints.len() - 1];
        rally.update_ranking(rally.waypoints[0], &[trailing_rival]);
        assert_eq!(rally.place, 1);

        assert_eq!(rally.apply_sensor_event("grid_zone"), Some(("FINISH!", "finish")));
        assert!(rally.finished);
        rally.update_ranking(rally.waypoints[0], &[rally.waypoints[3]]);
        assert_eq!(rally.place, 1);
    }

    #[test]
    fn offtrack_drop_uses_track_height_for_high_altitude_tracks() {
        // High-altitude Sky Isles road at y=52.0m: triggers respawn cleanly at y < 46.0m.
        assert!(!is_vehicle_offtrack(52.4, Some(52.0), 6.0, true, 4, 24.0));
        assert!(is_vehicle_offtrack(45.5, Some(52.0), 6.0, true, 4, 24.0));
        assert!(is_vehicle_offtrack(50.0, Some(52.0), 6.0, true, 0, 12.0));
        assert!(!is_vehicle_offtrack(52.0, Some(52.0), 6.0, false, 0, 0.0));

        // Legacy fallback when no RaceTrack is present preserves original -1.8m / 0.25m bounds.
        assert!(!is_vehicle_offtrack(0.5, None, 6.0, true, 4, 20.0));
        assert!(is_vehicle_offtrack(-2.0, None, 6.0, true, 4, 20.0));
    }

    #[test]
    fn camera_mode_cycles_and_parses() {
        let m = RallyCameraMode::default();
        assert_eq!(m, RallyCameraMode::Chase);
        let m2 = m.cycle();
        assert_eq!(m2, RallyCameraMode::FarChase);
        let m3 = m2.cycle();
        assert_eq!(m3, RallyCameraMode::Hood);
        let m4 = m3.cycle();
        assert_eq!(m4, RallyCameraMode::Cinematic);
        assert_eq!(m4.cycle(), RallyCameraMode::Chase);
        assert_eq!(RallyCameraMode::parse("hood").unwrap(), RallyCameraMode::Hood);
        assert_eq!(RallyCameraMode::parse("tv").unwrap(), RallyCameraMode::Cinematic);
        assert!(RallyCameraMode::parse("invalid").is_err());
    }

    #[test]
    fn skill_chain_accrues_multiplies_banks_and_breaks_on_collision() {
        let mut sc = SkillChainState::new(3);
        sc.add_points(600.0, "DRIFT");
        assert_eq!(sc.multiplier, 1.5);
        assert_eq!(sc.total_score(), 900);
        sc.step(3.1);
        assert_eq!(sc.banked_score, 900);
        assert_eq!(sc.live_points, 0.0);

        sc.add_points(400.0, "OVERTAKE");
        assert_eq!(sc.total_score(), 1300);
        sc.on_collision();
        assert_eq!(sc.banked_score, 900);
        assert_eq!(sc.total_score(), 900);
    }
}
