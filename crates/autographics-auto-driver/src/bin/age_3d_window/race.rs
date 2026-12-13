//! RaceDirector: Frenet AI rival scheduling, staggered randomized grids,
//! kinematic body + 4-wheel sync, contact penalties, and live standings/results.

use agp::gameplay3d::racing::{
    grid_slots, racing_line, speed_profile, AiDriver, CarPerformance, Difficulty, DriverProfile,
    DriverStyle, GridConfig, OpponentView, ProgressTracker, RaceContext, RaceStandings, RaceTrack,
    SplitMix64, StandingEntry,
};
use agp::physics3d::VehicleHandling;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use super::audio::EngineKind;
use super::overlay::assign_rival_cars;
use super::rally::RallyManifest;
use super::LightingEnvSession;

/// Normalized 0..10 garage comparison bars for a playable vehicle.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub(super) struct CarRatings {
    pub speed: f32,
    pub accel: f32,
    pub handling: f32,
    pub braking: f32,
}

/// Optional per-car physics overrides merged onto `VehicleHandling::arcade_gt()`.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub(super) struct HandlingOverride {
    pub cruise_speed: Option<f32>,
    pub top_speed: Option<f32>,
    pub boost_speed: Option<f32>,
    pub aero_limit: Option<f32>,
    pub accel_mult: Option<f32>,
    pub brake_mult: Option<f32>,
}

impl HandlingOverride {
    pub fn merge_arcade_gt(self) -> VehicleHandling {
        let mut h = VehicleHandling::arcade_gt();
        if let Some(v) = self.cruise_speed {
            h.cruise_speed = v;
        }
        if let Some(v) = self.top_speed {
            h.top_speed = v;
        }
        if let Some(v) = self.boost_speed {
            h.boost_speed = v;
        }
        if let Some(v) = self.aero_limit {
            h.aero_limit = v;
        }
        if let Some(v) = self.accel_mult {
            h.accel_mult = v;
        }
        if let Some(v) = self.brake_mult {
            h.brake_mult = v;
        }
        h
    }
}

/// Engine loop & pitch configuration for a playable vehicle.
#[derive(Clone, Debug, Deserialize)]
pub(super) struct CarAudioSpec {
    pub engine: String,
    pub pitch: f32,
}

/// Real-world spec sheet displayed in the Garage Showroom HUD.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct CarStats {
    pub power_hp: u32,
    pub zero_100_s: f32,
    pub top_speed_kmh_real: u32,
    pub weight_kg: u32,
    pub drivetrain: String,
}

/// Playable supercar roster entry deserialized from `game.json` top-level `cars[]`.
#[derive(Clone, Debug, Deserialize)]
pub(super) struct CarEntry {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub class: String,
    pub model: String,
    pub wheel: String,
    pub color: [f32; 3],
    #[serde(default)]
    pub stats: CarStats,
    pub ratings: CarRatings,
    #[serde(default)]
    pub handling: Option<HandlingOverride>,
    pub audio: CarAudioSpec,
}

impl CarEntry {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty()
            || self.name.trim().is_empty()
            || self.maker.trim().is_empty()
            || self.class.trim().is_empty()
        {
            return Err(format!("car `{}` has empty metadata field", self.id));
        }
        if self
            .color
            .iter()
            .any(|c| !c.is_finite() || !(0.0..=1.0).contains(c))
        {
            return Err(format!("car `{}` has out-of-range RGB color", self.id));
        }
        let ratings = [
            self.ratings.speed,
            self.ratings.accel,
            self.ratings.handling,
            self.ratings.braking,
        ];
        if ratings
            .iter()
            .any(|r| !r.is_finite() || !(0.0..=10.0).contains(r))
        {
            return Err(format!("car `{}` has out-of-range ratings", self.id));
        }
        self.merged_handling()?;
        self.engine_kind()?;
        Ok(())
    }

    pub fn merged_handling(&self) -> Result<VehicleHandling, String> {
        let handling = self
            .handling
            .map_or_else(VehicleHandling::arcade_gt, HandlingOverride::merge_arcade_gt);
        handling
            .validate()
            .map_err(|e| format!("car `{}` invalid handling: {e}", self.id))?;
        Ok(handling)
    }

    pub fn engine_kind(&self) -> Result<EngineKind, String> {
        EngineKind::parse(&self.audio.engine)
            .map_err(|e| format!("car `{}` audio: {e}", self.id))
    }

    /// PLAN-212: rival pace scaling deferred to PLAN-214 multi-seed track tuning; car identity is visual/audio/HUD only for rivals
    pub fn rival_performance(&self) -> CarPerformance {
        let _ = (self.handling, VehicleHandling::arcade_gt());
        AI_CAR_PERFORMANCE
    }
}

/// Staggered grid configuration deserialized from `game.json`.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct GridManifest {
    pub anchor_s: f32,
    #[serde(flatten)]
    pub cfg: GridConfig,
}

/// Optional track centerline spline samples (`[x, y, z, bank_rad, half_width]`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct TrackManifest {
    pub samples: Vec<[f32; 5]>,
}

/// Named AI racer definition deserialized from `game.json` top-level `drivers[]`.
#[derive(Clone, Debug, Deserialize)]
pub(super) struct DriverEntry {
    pub id: String,
    pub name: String,
    pub style: String,
    pub skill: f32,
    pub aggression: f32,
    pub consistency: f32,
    pub line_precision: f32,
    pub defense: f32,
    pub draft: f32,
    pub reaction: f32,
    pub late_push: f32,
    pub color: [f32; 3],
}

impl DriverEntry {
    pub fn to_profile(&self) -> DriverProfile {
        let style = self.style.parse::<DriverStyle>().unwrap_or(DriverStyle::Balanced);
        DriverProfile {
            id: self.id.clone(),
            name: self.name.clone(),
            style,
            skill: self.skill,
            aggression: self.aggression,
            consistency: self.consistency,
            line_precision: self.line_precision,
            defense: self.defense,
            draft: self.draft,
            reaction: self.reaction,
            late_push: self.late_push,
            color: self.color,
        }
    }
}

/// Per-AI summary emitted in `--smoke-out` JSON.
#[derive(Clone, Debug, Serialize)]
pub(super) struct AiSummaryEntry {
    pub name: String,
    pub style: String,
    pub finished: bool,
    pub time: Option<f32>,
    pub max_abs_d: f32,
    pub half_width: f32,
}

/// Display row for HUD leaderboard / Results overlay.
#[derive(Clone, Debug)]
pub(super) struct StandingRow {
    pub place: u32,
    pub name: String,
    pub code: String,
    pub style: String,
    pub is_player: bool,
    pub time: Option<f32>,
    pub gap_s: f32,
    pub color: [f32; 3],
}

pub(super) fn driver_code(name: &str) -> String {
    if name.eq_ignore_ascii_case("YOU") {
        return "YOU".to_owned();
    }
    let token = name.split_whitespace().last().unwrap_or(name);
    let code: String = token
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(3)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if code.is_empty() {
        "DRV".to_owned()
    } else {
        code
    }
}

#[derive(Clone)]
struct AiRacerState {
    node_name: String,
    body_name: String,
    wheel_nodes: [String; 4],
    slot_s_signed: f32,
    slot_d: f32,
    driver_seed: u64,
    profile: DriverProfile,
    perf: CarPerformance,
    profile_speeds: Vec<f32>,
    driver: AiDriver,
}

/// Coordinates multi-car AI rivals, staggered grid starts, and race standings.
#[derive(Clone)]
pub(super) struct RaceDirector {
    track: RaceTrack,
    line: Vec<f32>,
    field_size: usize,
    player_slot: usize,
    player_slot_s_signed: f32,
    player_slot_d: f32,
    seed: u64,
    difficulty: Difficulty,
    total_laps: u32,
    ride_height: f32,
    wheel_offsets: [Vec3; 4],
    wheel_radius: f32,
    wheel_base_rot: Quat,
    spawn_clearance: f32,
    player_s_hint: Option<f32>,
    player_s: f32,
    player_d: f32,
    player_speed: f32,
    player_tracker: ProgressTracker,
    player_finished_time: Option<f32>,
    rivals: Vec<AiRacerState>,
    rival_car_ids: Vec<String>,
    standings: Vec<StandingRow>,
    post_finish_wait: f32,
}

/// Calibrated to match the observed Rapier `VehicleHandling::arcade_gt()` lap pace
/// along hill-climb and hairpin stages so Easy is winnable and Normal is competitive.
const AI_CAR_PERFORMANCE: CarPerformance = CarPerformance {
    top_speed: 39.5,
    accel: 7.8,
    brake: 12.0,
    lat_accel: 11.5,
};

pub(super) fn effective_field_size(manifest: &RallyManifest) -> Option<usize> {
    let max_field = 1 + manifest.rival_nodes.len();
    if max_field < 2 {
        return None;
    }
    Some(manifest.field_size.unwrap_or(max_field).clamp(2, max_field))
}

pub(super) fn assign_manifest_rival_cars(
    manifest: &RallyManifest,
    cars: &[CarEntry],
    player_car_id: Option<&str>,
    seed: u64,
) -> Vec<String> {
    if cars.is_empty() {
        return Vec::new();
    }
    let Some(field_size) = effective_field_size(manifest) else {
        return Vec::new();
    };
    let roster: Vec<String> = cars.iter().map(|c| c.id.clone()).collect();
    let player = player_car_id.unwrap_or(roster[0].as_str());
    assign_rival_cars(&roster, player, field_size - 1, seed)
}

impl RaceDirector {
    pub fn from_manifest(
        manifest: &RallyManifest,
        drivers: &[DriverEntry],
        cars: &[CarEntry],
        player_car_id: Option<&str>,
        seed: u64,
        grid_slot_override: Option<usize>,
        difficulty: Difficulty,
    ) -> Option<Self> {
        if !manifest.ai_rivals {
            return None;
        }
        let default_hw = 8.5_f32;
        let track = manifest
            .track
            .as_ref()
            .filter(|t| t.samples.len() >= 8)
            .and_then(|t| RaceTrack::from_samples(&t.samples).ok())
            .or_else(|| {
                let wps: Vec<Vec3> = manifest
                    .waypoints
                    .iter()
                    .copied()
                    .map(Vec3::from_array)
                    .collect();
                RaceTrack::from_waypoints(&wps, default_hw).ok()
            })?;

        let perf = AI_CAR_PERFORMANCE;
        let line = racing_line(&track, 1.5, 80);
        let profile_speeds = speed_profile(&track, &line, &perf);

        let field_size = effective_field_size(manifest)?;
        let grid = manifest.grid.unwrap_or(GridManifest {
            anchor_s: 0.0,
            cfg: GridConfig::default(),
        });
        let slots = grid_slots(field_size, &grid.cfg);

        let mut rng = SplitMix64::new(seed);
        let player_slot = match grid_slot_override {
            Some(slot) => slot.min(field_size - 1),
            None => rng.below(field_size),
        };
        let (player_slot_s_raw, player_slot_d) = slots[player_slot];
        let player_slot_s_signed = grid.anchor_s + player_slot_s_raw;

        let spawn_vec = Vec3::from_array(manifest.spawn_position);
        let (sp_s, _) = track.project(spawn_vec, None);
        let ground_y = track.frame_at(sp_s).pos.y;
        let spawn_clearance = (spawn_vec.y - ground_y).clamp(0.35, 0.75);

        let roster: Vec<DriverProfile> = if drivers.is_empty() {
            DriverStyle::ALL.into_iter().map(DriverProfile::preset).collect()
        } else {
            drivers.iter().map(DriverEntry::to_profile).collect()
        };

        let rival_slots: Vec<(f32, f32)> = slots
            .iter()
            .enumerate()
            .filter(|&(idx, _)| idx != player_slot)
            .map(|(_, &(s, d))| (grid.anchor_s + s, d))
            .collect();

        let assigned_cars = assign_manifest_rival_cars(manifest, cars, player_car_id, seed);

        let mut rivals = Vec::with_capacity(field_size - 1);
        for (k, node_name) in manifest
            .rival_nodes
            .iter()
            .take(field_size - 1)
            .enumerate()
        {
            let (slot_s_signed, slot_d) = rival_slots[k];
            let profile = roster[(k + (seed as usize)) % roster.len()].clone();
            let car_id = assigned_cars.get(k).cloned();
            let rival_perf = car_id
                .as_deref()
                .and_then(|cid| cars.iter().find(|c| c.id == cid))
                .map_or(perf, CarEntry::rival_performance);
            let rival_profile_speeds = if rival_perf == perf {
                profile_speeds.clone()
            } else {
                speed_profile(&track, &line, &rival_perf)
            };
            let driver_seed = seed ^ ((k as u64).wrapping_add(1)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let driver = AiDriver::new(
                profile.clone(),
                rival_perf,
                slot_s_signed,
                slot_d,
                driver_seed,
                track.length(),
            );
            let wheel_nodes = [
                format!("{node_name}_wheel_fl"),
                format!("{node_name}_wheel_fr"),
                format!("{node_name}_wheel_rl"),
                format!("{node_name}_wheel_rr"),
            ];
            rivals.push(AiRacerState {
                node_name: node_name.clone(),
                body_name: format!("{node_name}_body"),
                wheel_nodes,
                slot_s_signed,
                slot_d,
                driver_seed,
                profile,
                perf: rival_perf,
                profile_speeds: rival_profile_speeds,
                driver,
            });
        }

        let wheel_offsets = manifest.rival_wheel_offsets.map(Vec3::from_array);
        let q_arr = manifest.rival_wheel_base_rot;
        let q_raw = Quat::from_xyzw(q_arr[0], q_arr[1], q_arr[2], q_arr[3]);
        let wheel_base_rot = if q_raw.is_finite() && q_raw.length_squared() > 1e-8 {
            q_raw.normalize()
        } else {
            Quat::IDENTITY
        };
        let track_len = track.length();
        let player_s = track.wrap(player_slot_s_signed);

        let mut director = Self {
            track,
            line,
            field_size,
            player_slot,
            player_slot_s_signed,
            player_slot_d,
            seed,
            difficulty,
            total_laps: manifest.total_laps.max(1),
            ride_height: manifest.rival_ride_height,
            wheel_offsets,
            wheel_radius: manifest.rival_wheel_radius.max(0.1),
            wheel_base_rot,
            spawn_clearance,
            player_s_hint: Some(player_s),
            player_s,
            player_d: player_slot_d,
            player_speed: 0.0,
            player_tracker: ProgressTracker::new(track_len, player_slot_s_signed),
            player_finished_time: None,
            rivals,
            rival_car_ids: assigned_cars,
            standings: Vec::new(),
            post_finish_wait: 0.0,
        };
        director.refresh_standings();
        Some(director)
    }

    pub fn reset(&mut self) {
        let track_len = self.track.length();
        self.player_s = self.track.wrap(self.player_slot_s_signed);
        self.player_s_hint = Some(self.player_s);
        self.player_d = self.player_slot_d;
        self.player_speed = 0.0;
        self.player_tracker = ProgressTracker::new(track_len, self.player_slot_s_signed);
        self.player_finished_time = None;
        self.post_finish_wait = 0.0;
        for r in &mut self.rivals {
            r.driver = AiDriver::new(
                r.profile.clone(),
                r.perf,
                r.slot_s_signed,
                r.slot_d,
                r.driver_seed,
                track_len,
            );
        }
        self.refresh_standings();
    }

    pub fn field_size(&self) -> usize {
        self.field_size
    }

    pub fn player_slot(&self) -> usize {
        self.player_slot
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn difficulty(&self) -> Difficulty {
        self.difficulty
    }

    pub fn rival_cars(&self) -> &[String] {
        &self.rival_car_ids
    }

    pub fn player_start_pose(&self) -> (Vec3, f32) {
        let frame = self.track.frame_at(self.player_slot_s_signed);
        let pos = frame.pos + frame.right * self.player_slot_d + frame.up * self.spawn_clearance;
        let yaw = frame.tangent.x.atan2(frame.tangent.z);
        (pos, yaw)
    }

    pub fn rival_world_positions(&self) -> Vec<Vec3> {
        self.rivals
            .iter()
            .map(|r| self.track.world_at(r.driver.s(), r.driver.d()))
            .collect()
    }

    pub fn rival_colors(&self) -> Vec<[f32; 3]> {
        self.rivals
            .iter()
            .map(|r| r.driver.profile().color)
            .collect()
    }

    pub fn player_place(&self) -> u32 {
        self.standings
            .iter()
            .find(|r| r.is_player)
            .map_or(1, |r| r.place)
    }

    pub fn player_track_height(&self) -> f32 {
        self.track.frame_at(self.player_s).pos.y
    }

    pub fn player_track_fwd(&self) -> Vec3 {
        self.track.frame_at(self.player_s).tangent
    }

    pub fn player_progress(&self) -> f32 {
        self.player_tracker.progress()
    }

    /// Returns arc distance ahead if a rival is inside the player's slipstream cone (7.5..25m, |dd| < 2.5m).
    pub fn player_slipstream_target(&self) -> Option<f32> {
        let track_len = self.track.length().max(1.0);
        let mut best: Option<f32> = None;
        for r in &self.rivals {
            let ds = (r.driver.s() - self.player_s).rem_euclid(track_len);
            if (7.5..=25.0).contains(&ds) && (r.driver.d() - self.player_d).abs() < 2.5 {
                best = Some(best.map_or(ds, |prev| prev.min(ds)));
            }
        }
        best
    }

    /// Returns nearest rival world XZ distance to the player vehicle (same deck elevation).
    pub fn nearest_rival_clearance(&self, player_pos: Vec3) -> Option<f32> {
        self.rivals
            .iter()
            .filter_map(|r| {
                let p = self.track.world_at(r.driver.s(), r.driver.d());
                ((p.y - player_pos.y).abs() < 3.5).then(|| (p.x - player_pos.x).hypot(p.z - player_pos.z))
            })
            .reduce(f32::min)
    }

    /// Broadcast trackside camera post quantized in 90m sectors for smooth cinematic TV framing.
    pub fn broadcast_camera_post(&self) -> Vec3 {
        let track_len = self.track.length().max(1.0);
        let bucket_s = ((self.player_s / 90.0).floor() * 90.0 + 42.0).rem_euclid(track_len);
        let frame = self.track.frame_at(bucket_s);
        frame.pos + frame.right * (frame.half_width + 9.5) + Vec3::Y * 7.5
    }

    pub fn standings(&self) -> &[StandingRow] {
        &self.standings
    }

    pub fn standing_names(&self) -> Vec<String> {
        self.standings.iter().map(|r| r.name.clone()).collect()
    }

    pub fn all_ai_finished(&self) -> bool {
        self.rivals
            .iter()
            .all(|r| r.driver.finished_time().is_some())
    }

    pub fn results_settled(&self) -> bool {
        self.player_finished_time.is_some()
            && (self.all_ai_finished() || self.post_finish_wait >= 25.0)
    }

    pub fn ai_summary(&self) -> Vec<AiSummaryEntry> {
        self.rivals
            .iter()
            .map(|r| {
                let hw = self.track.frame_at(r.driver.s()).half_width;
                AiSummaryEntry {
                    name: r.driver.profile().name.clone(),
                    style: r.driver.profile().style.as_str().to_owned(),
                    finished: r.driver.finished_time().is_some(),
                    time: r.driver.finished_time(),
                    max_abs_d: r.driver.max_abs_d(),
                    half_width: hw,
                }
            })
            .collect()
    }

    /// Advances AI racers when green and pushes chassis + 4 wheel transforms to `scene`.
    pub fn step_and_push_poses(&mut self, dt: f32, green: bool, scene: &mut LightingEnvSession) {
        if green {
            if self.player_finished_time.is_some() && !self.all_ai_finished() {
                self.post_finish_wait += dt;
            }
            let player_view = OpponentView {
                s: self.player_s,
                d: self.player_d,
                speed: self.player_speed.abs(),
            };
            let snap: Vec<OpponentView> = self
                .rivals
                .iter()
                .map(|r| OpponentView {
                    s: r.driver.s(),
                    d: r.driver.d(),
                    speed: r.driver.speed(),
                })
                .collect();

            let leader_prog = self
                .player_tracker
                .progress()
                .max(
                    self.rivals
                        .iter()
                        .map(|r| r.driver.progress())
                        .fold(f32::NEG_INFINITY, f32::max),
                );
            let track_len = self.track.length().max(1.0);

            for i in 0..self.rivals.len() {
                let mut others = Vec::with_capacity(self.rivals.len());
                others.push(player_view);
                for (j, view) in snap.iter().enumerate() {
                    if j != i {
                        others.push(*view);
                    }
                }
                let gap = (leader_prog - self.rivals[i].driver.progress()).clamp(0.0, track_len);
                let rubber = if gap > 90.0 {
                    ((gap - 90.0) / 300.0).min(0.015)
                } else {
                    0.0
                };
                let r = &mut self.rivals[i];
                let lap = r.driver.lap();
                let ctx = RaceContext {
                    track: &self.track,
                    line: &self.line,
                    profile_speeds: &r.profile_speeds,
                    others: &others,
                    lap,
                    total_laps: self.total_laps,
                    green: true,
                    difficulty: self.difficulty,
                    rubber,
                };
                r.driver.step(dt, &ctx);
            }
        }
        self.sync_poses_to_scene(scene);
    }

    pub fn sync_poses_to_scene(&self, scene: &mut LightingEnvSession) {
        for r in &self.rivals {
            let (surf_pos, body_rot, nominal_spin, steer_rad) = r.driver.pose(&self.track);
            let frame_up = (body_rot * Vec3::Y).normalize_or(Vec3::Y);
            let body_pos = surf_pos + frame_up * self.ride_height;
            scene.set_node_pose(&r.node_name, body_pos, body_rot, Vec3::ONE);

            let spin_rad = nominal_spin * (0.36 / self.wheel_radius);
            let spin_rot = Quat::from_rotation_x(spin_rad);
            let front_steer_rot = Quat::from_rotation_y(steer_rad);
            for (idx, wheel_node) in r.wheel_nodes.iter().enumerate() {
                let world_pos = body_pos + body_rot * self.wheel_offsets[idx];
                let steer_part = if idx < 2 {
                    front_steer_rot
                } else {
                    Quat::IDENTITY
                };
                let wheel_rot = body_rot * steer_part * spin_rot * self.wheel_base_rot;
                scene.set_node_pose(wheel_node, world_pos, wheel_rot, Vec3::ONE);
            }
        }
    }

    /// Updates player progress projection, applies rival contact penalties, and refreshes standings.
    pub fn observe_player_and_contacts(
        &mut self,
        player_pos: Vec3,
        player_speed: f32,
        player_finished: bool,
        player_total_time: f32,
        collided_bodies: &[&str],
    ) {
        let (p_s, p_d) = self.track.project(player_pos, self.player_s_hint);
        self.player_s_hint = Some(p_s);
        self.player_s = p_s;
        self.player_d = p_d;
        self.player_speed = player_speed;
        self.player_tracker.update(p_s);

        if player_finished && self.player_finished_time.is_none() {
            self.player_finished_time = Some(player_total_time);
        }

        for body_name in collided_bodies {
            if let Some(rival) = self
                .rivals
                .iter_mut()
                .find(|r| r.body_name == *body_name || r.node_name == *body_name)
            {
                rival.driver.on_contact();
            }
        }
        self.refresh_standings();
    }

    fn refresh_standings(&mut self) {
        let mut entries = Vec::with_capacity(self.rivals.len() + 1);
        entries.push(StandingEntry {
            id: "__player".to_owned(),
            progress: self.player_tracker.progress(),
            finished_time: self.player_finished_time,
        });
        for r in &self.rivals {
            entries.push(StandingEntry {
                id: r.node_name.clone(),
                progress: r.driver.progress(),
                finished_time: r.driver.finished_time(),
            });
        }
        let ranked = RaceStandings::compute(entries);
        let leader_entry = ranked.entries().first();
        let leader_prog = leader_entry.map_or(0.0, |e| e.progress);
        let leader_time = leader_entry.and_then(|e| e.finished_time);
        let mut rows = Vec::with_capacity(ranked.entries().len());
        for (idx, entry) in ranked.entries().iter().enumerate() {
            let place = (idx + 1) as u32;
            let gap_s = if idx == 0 {
                0.0
            } else if let (Some(lt), Some(et)) = (leader_time, entry.finished_time) {
                (et - lt).max(0.0)
            } else {
                ((leader_prog - entry.progress).max(0.0) / 42.0).min(99.9)
            };
            if entry.id == "__player" {
                rows.push(StandingRow {
                    place,
                    name: "YOU".to_owned(),
                    code: "YOU".to_owned(),
                    style: "player".to_owned(),
                    is_player: true,
                    time: entry.finished_time,
                    gap_s,
                    color: [1.0, 0.42, 0.42],
                });
            } else if let Some(r) = self.rivals.iter().find(|r| r.node_name == entry.id) {
                let name = r.driver.profile().name.clone();
                rows.push(StandingRow {
                    place,
                    code: driver_code(&name),
                    name,
                    style: r.driver.profile().style.as_str().to_owned(),
                    is_player: false,
                    time: entry.finished_time,
                    gap_s,
                    color: r.driver.profile().color,
                });
            }
        }
        self.standings = rows;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_manifest() -> (RallyManifest, Vec<DriverEntry>) {
        let mut samples = Vec::new();
        let n = 64;
        let radius = 45.0_f32;
        for i in 0..n {
            let theta = std::f32::consts::TAU * (i as f32 / n as f32);
            // Circle in XZ moving +Z at theta = 0 around (-radius, 0)
            let x = -radius + radius * theta.cos();
            let z = radius * theta.sin();
            samples.push([x, 0.3, z, 0.0, 8.5]);
        }
        let manifest = RallyManifest {
            total_laps: 3,
            respawn_drop: 6.0,
            spawn_position: [0.0, 0.78, 4.0],
            spawn_yaw: 0.0,
            waypoints: Vec::new(),
            checkpoints: Vec::new(),
            rival_nodes: (1..=5).map(|k| format!("rival_{k}")).collect(),
            field_size: Some(6),
            ai_rivals: true,
            grid: Some(GridManifest {
                anchor_s: 22.0,
                cfg: GridConfig {
                    first_row_gap: 0.0,
                    row_spacing: 7.0,
                    lateral: 2.6,
                    stagger: 3.5,
                },
            }),
            track: Some(TrackManifest { samples }),
            rival_ride_height: 0.54,
            rival_wheel_offsets: [
                [0.88, -0.13, 1.32],
                [-0.88, -0.13, 1.32],
                [0.88, -0.13, -1.32],
                [-0.88, -0.13, -1.32],
            ],
            rival_wheel_radius: 0.35,
            rival_wheel_base_rot: [0.0, 0.0, 0.0, 1.0],
        };
        let drivers = DriverStyle::ALL
            .into_iter()
            .map(|s| {
                let p = DriverProfile::preset(s);
                DriverEntry {
                    id: p.id,
                    name: p.name,
                    style: p.style.as_str().to_owned(),
                    skill: p.skill,
                    aggression: p.aggression,
                    consistency: p.consistency,
                    line_precision: p.line_precision,
                    defense: p.defense,
                    draft: p.draft,
                    reaction: p.reaction,
                    late_push: p.late_push,
                    color: p.color,
                }
            })
            .collect();
        (manifest, drivers)
    }

    #[test]
    fn director_builds_from_synthetic_manifest() {
        let (mf, drivers) = synthetic_manifest();
        let director =
            RaceDirector::from_manifest(&mf, &drivers, &[], None, 7, None, Difficulty::Normal)
                .expect("ai_rivals manifest must create RaceDirector");
        assert_eq!(director.field_size(), 6);
        assert_eq!(director.standings().len(), 6);
        let (pos, yaw) = director.player_start_pose();
        assert!(pos.y > 0.6 && yaw.is_finite());
    }

    #[test]
    fn grid_slot_is_deterministic_for_seed_and_varies_across_seeds() {
        let (mf, drivers) = synthetic_manifest();
        let d1 = RaceDirector::from_manifest(&mf, &drivers, &[], None, 7, None, Difficulty::Normal)
            .unwrap();
        let d2 = RaceDirector::from_manifest(&mf, &drivers, &[], None, 7, None, Difficulty::Normal)
            .unwrap();
        assert_eq!(d1.player_slot(), d2.player_slot());

        let slots: std::collections::BTreeSet<usize> = (1..=8)
            .map(|seed| {
                RaceDirector::from_manifest(&mf, &drivers, &[], None, seed, None, Difficulty::Normal)
                    .unwrap()
                    .player_slot()
            })
            .collect();
        assert!(
            slots.len() >= 2,
            "expected varying grid slots across seeds 1..=8, got {slots:?}"
        );
    }

    #[test]
    fn standings_include_player_and_reflect_finish() {
        let (mf, drivers) = synthetic_manifest();
        let mut director =
            RaceDirector::from_manifest(&mf, &drivers, &[], None, 1, Some(5), Difficulty::Normal)
                .unwrap();
        assert_eq!(director.player_slot(), 5);
        director.observe_player_and_contacts(Vec3::new(0.0, 0.3, 4.0), 30.0, true, 41.25, &[]);
        assert_eq!(director.player_place(), 1);
        assert_eq!(director.standings()[0].name, "YOU");
        assert_eq!(director.standings()[0].time, Some(41.25));
    }

    #[test]
    fn positive_start_progress_tracker_requires_full_lap_to_increment() {
        let len = 300.0_f32;
        let mut tracker = ProgressTracker::new(len, 18.0);
        assert_eq!(tracker.lap(), 0);
        // Move past halfway cleanly: still lap 0
        tracker.update(140.0);
        assert_eq!(tracker.lap(), 0);
        tracker.update(280.0);
        assert_eq!(tracker.lap(), 0);
        // Wrap across s=0 after completing ~300m: now progress = 305 > 300 => lap 1!
        tracker.update(5.0);
        assert_eq!(tracker.lap(), 1);
    }

    #[test]
    fn rival_performance_is_pace_neutral_under_plan_212() {
        let entry = CarEntry {
            id: "jesko".into(),
            name: "Jesko".into(),
            maker: "Koenigsegg".into(),
            class: "S2".into(),
            model: "assets/cars/koenigsegg_jesko.glb".into(),
            wheel: "assets/cars/koenigsegg_jesko-wheel.glb".into(),
            color: [0.9, 0.9, 0.9],
            stats: CarStats::default(),
            ratings: CarRatings {
                speed: 10.0,
                accel: 9.8,
                handling: 9.4,
                braking: 9.5,
            },
            handling: Some(HandlingOverride {
                top_speed: Some(52.0),
                accel_mult: Some(1.12),
                ..Default::default()
            }),
            audio: CarAudioSpec {
                engine: "v8".into(),
                pitch: 1.05,
            },
        };
        assert_eq!(entry.rival_performance(), AI_CAR_PERFORMANCE);
    }

    #[test]
    fn driver_codes_slipstream_and_broadcast_post_work_cleanly() {
        assert_eq!(driver_code("YOU"), "YOU");
        assert_eq!(driver_code("Mina Sato"), "SAT");
        assert_eq!(driver_code("Claire Moreau"), "MOR");

        let (mf, drivers) = synthetic_manifest();
        let mut director =
            RaceDirector::from_manifest(&mf, &drivers, &[], None, 7, None, Difficulty::Normal)
                .unwrap();
        let p_pos = Vec3::new(0.0, 0.3, 18.0);
        director.observe_player_and_contacts(p_pos, 32.0, false, 1.0, &[]);
        let post = director.broadcast_camera_post();
        assert!(post.is_finite() && post.y >= 7.0);
        let rows = director.standings();
        assert_eq!(rows[0].gap_s, 0.0);
        assert!(rows.iter().all(|r| !r.code.is_empty()));
    }
}
