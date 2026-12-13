//! Styled AI racing drivers: 9 driving personalities, mistake simulation,
//! overtaking/blocking/drafting, anti-overlap, and 4-wheel kinematic pose output.

use std::str::FromStr;

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use super::grid::SplitMix64;
use super::standings::ProgressTracker;
use super::track::RaceTrack;

/// Nine distinct AI racing archetypes inspired by Horizon Drivatars / NFS rivals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DriverStyle {
    Precise,
    Aggressive,
    Defensive,
    Reckless,
    Smooth,
    Rookie,
    Opportunist,
    Veteran,
    Balanced,
}

impl DriverStyle {
    pub const ALL: [Self; 9] = [
        Self::Precise,
        Self::Aggressive,
        Self::Defensive,
        Self::Reckless,
        Self::Smooth,
        Self::Rookie,
        Self::Opportunist,
        Self::Veteran,
        Self::Balanced,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Precise => "precise",
            Self::Aggressive => "aggressive",
            Self::Defensive => "defensive",
            Self::Reckless => "reckless",
            Self::Smooth => "smooth",
            Self::Rookie => "rookie",
            Self::Opportunist => "opportunist",
            Self::Veteran => "veteran",
            Self::Balanced => "balanced",
        }
    }
}

impl FromStr for DriverStyle {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "precise" => Ok(Self::Precise),
            "aggressive" => Ok(Self::Aggressive),
            "defensive" => Ok(Self::Defensive),
            "reckless" => Ok(Self::Reckless),
            "smooth" => Ok(Self::Smooth),
            "rookie" => Ok(Self::Rookie),
            "opportunist" => Ok(Self::Opportunist),
            "veteran" => Ok(Self::Veteran),
            "balanced" => Ok(Self::Balanced),
            other => Err(format!("unknown driver style: {other:?}")),
        }
    }
}

/// Difficulty tier controlling baseline AI target speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Difficulty {
    Easy,
    #[default]
    Normal,
    Hard,
}

impl Difficulty {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Easy => "easy",
            Self::Normal => "normal",
            Self::Hard => "hard",
        }
    }

    pub fn pace_scale(self) -> f32 {
        match self {
            Self::Easy => 0.86,
            Self::Normal => 0.95,
            Self::Hard => 1.02,
        }
    }
}

impl FromStr for Difficulty {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "easy" => Ok(Self::Easy),
            "normal" => Ok(Self::Normal),
            "hard" => Ok(Self::Hard),
            other => Err(format!("unknown race difficulty: {other:?}")),
        }
    }
}

/// Personality and skill attributes for a named AI racer (`0.0..=1.0` traits).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DriverProfile {
    pub id: String,
    pub name: String,
    pub style: DriverStyle,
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

impl DriverProfile {
    pub fn preset(style: DriverStyle) -> Self {
        match style {
            DriverStyle::Precise => Self {
                id: "precise".into(),
                name: "Mina Sato".into(),
                style,
                skill: 0.95,
                aggression: 0.42,
                consistency: 0.96,
                line_precision: 0.97,
                defense: 0.55,
                draft: 0.72,
                reaction: 0.90,
                late_push: 0.68,
                color: [0.16, 0.52, 0.96],
            },
            DriverStyle::Aggressive => Self {
                id: "aggressive".into(),
                name: "Viktor Krol".into(),
                style,
                skill: 0.88,
                aggression: 0.94,
                consistency: 0.76,
                line_precision: 0.78,
                defense: 0.65,
                draft: 0.84,
                reaction: 0.86,
                late_push: 0.85,
                color: [0.92, 0.22, 0.20],
            },
            DriverStyle::Defensive => Self {
                id: "defensive".into(),
                name: "Claire Moreau".into(),
                style,
                skill: 0.84,
                aggression: 0.48,
                consistency: 0.88,
                line_precision: 0.82,
                defense: 0.96,
                draft: 0.58,
                reaction: 0.82,
                late_push: 0.60,
                color: [0.18, 0.76, 0.52],
            },
            DriverStyle::Reckless => Self {
                id: "reckless".into(),
                name: "Dante Cruz".into(),
                style,
                skill: 0.72,
                aggression: 0.98,
                consistency: 0.46,
                line_precision: 0.52,
                defense: 0.40,
                draft: 0.78,
                reaction: 0.70,
                late_push: 0.92,
                color: [0.96, 0.58, 0.12],
            },
            DriverStyle::Smooth => Self {
                id: "smooth".into(),
                name: "Elena Lind".into(),
                style,
                skill: 0.89,
                aggression: 0.35,
                consistency: 0.94,
                line_precision: 0.92,
                defense: 0.52,
                draft: 0.66,
                reaction: 0.78,
                late_push: 0.62,
                color: [0.22, 0.84, 0.88],
            },
            DriverStyle::Rookie => Self {
                id: "rookie".into(),
                name: "Leo Park".into(),
                style,
                skill: 0.54,
                aggression: 0.52,
                consistency: 0.48,
                line_precision: 0.45,
                defense: 0.32,
                draft: 0.42,
                reaction: 0.50,
                late_push: 0.40,
                color: [0.96, 0.82, 0.24],
            },
            DriverStyle::Opportunist => Self {
                id: "opportunist".into(),
                name: "Nadia Vance".into(),
                style,
                skill: 0.86,
                aggression: 0.76,
                consistency: 0.81,
                line_precision: 0.80,
                defense: 0.60,
                draft: 0.96,
                reaction: 0.84,
                late_push: 0.90,
                color: [0.70, 0.32, 0.94],
            },
            DriverStyle::Veteran => Self {
                id: "veteran".into(),
                name: "Marco Bellini".into(),
                style,
                skill: 0.91,
                aggression: 0.58,
                consistency: 0.92,
                line_precision: 0.88,
                defense: 0.86,
                draft: 0.82,
                reaction: 0.88,
                late_push: 0.95,
                color: [0.85, 0.86, 0.90],
            },
            DriverStyle::Balanced => Self {
                id: "balanced".into(),
                name: "Hannah Cole".into(),
                style,
                skill: 0.80,
                aggression: 0.60,
                consistency: 0.80,
                line_precision: 0.78,
                defense: 0.64,
                draft: 0.70,
                reaction: 0.76,
                late_push: 0.72,
                color: [0.94, 0.42, 0.66],
            },
        }
    }
}

/// Vehicle performance envelope matching `VehicleHandling::arcade_gt()` scale.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CarPerformance {
    pub top_speed: f32,
    pub accel: f32,
    pub brake: f32,
    pub lat_accel: f32,
}

impl Default for CarPerformance {
    fn default() -> Self {
        Self {
            top_speed: 50.0,
            accel: 9.0,
            brake: 14.0,
            lat_accel: 22.0,
        }
    }
}

/// Snapshot of another car's track-relative state for AI avoidance, drafting, and blocking.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpponentView {
    pub s: f32,
    pub d: f32,
    pub speed: f32,
}

/// Per-frame race context passed into `AiDriver::step`.
pub struct RaceContext<'a> {
    pub track: &'a RaceTrack,
    pub line: &'a [f32],
    pub profile_speeds: &'a [f32],
    pub others: &'a [OpponentView],
    pub lap: u32,
    pub total_laps: u32,
    pub green: bool,
    pub difficulty: Difficulty,
    pub rubber: f32,
}

/// Stateful AI racer advancing on Frenet track coordinates `(s, d)`.
#[derive(Clone, Debug)]
pub struct AiDriver {
    profile: DriverProfile,
    perf: CarPerformance,
    s: f32,
    d: f32,
    d_vel: f32,
    speed: f32,
    steer_rad: f32,
    wheel_spin_rad: f32,
    tracker: ProgressTracker,
    finished_time: Option<f32>,
    race_time: f32,
    green_elapsed: f32,
    reaction_delay: f32,
    mistake_timer: f32,
    mistake_cooldown: f32,
    mistake_d_bias: f32,
    mistake_speed_scale: f32,
    max_abs_d: f32,
    rng: SplitMix64,
}

impl AiDriver {
    pub fn new(
        profile: DriverProfile,
        perf: CarPerformance,
        start_s_signed: f32,
        start_d: f32,
        seed: u64,
        track_length: f32,
    ) -> Self {
        let mut rng = SplitMix64::new(seed);
        let len = track_length.max(1e-3);
        let reaction = profile.reaction.clamp(0.0, 1.0);
        let reaction_delay = 0.04 + (1.0 - reaction) * 0.42 + rng.next_f32() * 0.08;
        Self {
            profile,
            perf,
            s: start_s_signed.rem_euclid(len),
            d: start_d,
            d_vel: 0.0,
            speed: 0.0,
            steer_rad: 0.0,
            wheel_spin_rad: 0.0,
            tracker: ProgressTracker::new(len, start_s_signed),
            finished_time: None,
            race_time: 0.0,
            green_elapsed: 0.0,
            reaction_delay,
            mistake_timer: 0.0,
            mistake_cooldown: 2.5 + rng.next_f32() * 3.0,
            mistake_d_bias: 0.0,
            mistake_speed_scale: 1.0,
            max_abs_d: start_d.abs(),
            rng,
        }
    }

    pub fn profile(&self) -> &DriverProfile {
        &self.profile
    }

    pub fn s(&self) -> f32 {
        self.s
    }

    pub fn d(&self) -> f32 {
        self.d
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn lap(&self) -> u32 {
        self.tracker.lap()
    }

    pub fn progress(&self) -> f32 {
        self.tracker.progress()
    }

    pub fn max_abs_d(&self) -> f32 {
        self.max_abs_d
    }

    pub fn finished_time(&self) -> Option<f32> {
        self.finished_time
    }

    pub fn on_contact(&mut self) {
        self.speed *= 0.85;
    }

    pub fn step(&mut self, dt: f32, ctx: &RaceContext<'_>) {
        let dt = dt.clamp(0.0, 0.1);
        if dt <= 0.0 {
            return;
        }
        if !ctx.green {
            return;
        }
        self.race_time += dt;
        self.green_elapsed += dt;
        if self.green_elapsed < self.reaction_delay {
            return;
        }

        let frame = ctx.track.frame_at(self.s);
        let safe_half_w = (frame.half_width - 1.0).max(0.5);

        let base_profile_v = if ctx.profile_speeds.len() == ctx.track.len() {
            ctx.track.interp_scalar(ctx.profile_speeds, self.s)
        } else {
            self.perf.top_speed
        };
        let ideal_d = if ctx.line.len() == ctx.track.len() {
            ctx.track.interp_scalar(ctx.line, self.s)
        } else {
            0.0
        };

        let skill = self.profile.skill.clamp(0.0, 1.0);
        let consistency = self.profile.consistency.clamp(0.0, 1.0);
        let line_prec = self.profile.line_precision.clamp(0.0, 1.0);
        let aggression = self.profile.aggression.clamp(0.0, 1.0);

        // 1. Consistency jitter + occasional mistakes from SplitMix64.
        let noise_amp = (1.0 - consistency) * 0.045;
        let pace_noise = 1.0 + (self.rng.next_f32() - 0.5) * 2.0 * noise_amp;

        if self.mistake_timer > 0.0 {
            self.mistake_timer = (self.mistake_timer - dt).max(0.0);
            if self.mistake_timer <= 0.0 {
                self.mistake_speed_scale = 1.0;
                self.mistake_d_bias = 0.0;
            }
        } else {
            self.mistake_cooldown -= dt;
            if self.mistake_cooldown <= 0.0 {
                let mistake_prob = (1.0 - consistency) * (1.0 - skill) * 0.75;
                if self.rng.next_f32() < mistake_prob {
                    self.mistake_timer = 0.9 + self.rng.next_f32() * 0.6;
                    self.mistake_speed_scale = 0.78 + self.rng.next_f32() * 0.09;
                    let sign = if self.rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
                    self.mistake_d_bias = sign * (0.9 + self.rng.next_f32() * 0.8);
                    self.mistake_cooldown = 5.0 + self.rng.next_f32() * 5.0;
                } else {
                    self.mistake_cooldown = 1.5 + self.rng.next_f32() * 2.0;
                }
            }
        }

        // 2. Pace scaling from difficulty, driver skill, draft, late push, and light rubber-band.
        let mut target_speed = base_profile_v
            * ctx.difficulty.pace_scale()
            * (0.83 + 0.22 * skill)
            * pace_noise
            * self.mistake_speed_scale;

        let mut target_d = ideal_d * (0.35 + 0.65 * line_prec) + self.mistake_d_bias;

        // 3. Multi-car awareness: draft, overtake side-pick, defensive block, and no-overlap.
        let mut draft_bonus = 0.0_f32;
        let mut ahead_cap: Option<f32> = None;
        let mut overtake_shift = 0.0_f32;
        let mut block_target: Option<f32> = None;

        for other in ctx.others {
            let ds = ctx.track.signed_delta(self.s, other.s);
            let dd = other.d - self.d;

            // Slipstream draft when trailing closely in the same lane.
            if ds > 6.0 && ds < 25.0 && dd.abs() < 1.5 {
                draft_bonus = draft_bonus.max(self.profile.draft.clamp(0.0, 1.0) * 0.04);
            }

            // Overtake side-pick around slower car ahead within 12 m.
            if ds > 0.0 && ds < 12.0 && dd.abs() < 2.2 && other.speed < target_speed - 0.5 {
                let pass_dist = 2.4 + 0.6 * aggression;
                let left_clear = (other.d - pass_dist) >= -safe_half_w;
                let right_clear = (other.d + pass_dist) <= safe_half_w;
                let chosen = match (right_clear, left_clear) {
                    (true, true) => {
                        if self.d >= other.d {
                            other.d + pass_dist
                        } else {
                            other.d - pass_dist
                        }
                    }
                    (true, false) => other.d + pass_dist,
                    (false, true) => other.d - pass_dist,
                    (false, false) => self.d,
                };
                overtake_shift = chosen - target_d;
            }

            // Defensive mirror/block when an opponent threatens within 10 m behind.
            let defense = self.profile.defense.clamp(0.0, 1.0);
            if ds < 0.0 && ds > -10.0 && defense > 0.5 && overtake_shift.abs() < 0.1
            {
                let weight = (defense - 0.5) * 0.85;
                block_target = Some(other.d * weight + target_d * (1.0 - weight));
            }

            // Strict anti-overlap rule: begin matching speed if blocked ahead inside 9 m,
            // and maintain lateral clearance when nose-to-tail or side-by-side inside 5 m.
            if ds > 0.0 && ds < 9.0 && dd.abs() < 2.25 {
                let match_speed = if ds < 5.0 {
                    (other.speed * 0.92).max(0.0)
                } else {
                    other.speed + (ds - 5.0) * 1.5
                };
                ahead_cap = Some(ahead_cap.map_or(match_speed, |c| c.min(match_speed)));
            }
            if ds.abs() < 5.0 && dd.abs() < 2.45 {
                let push_dir = if self.d >= other.d { 1.0 } else { -1.0 };
                let away_d = (other.d + push_dir * 2.55).clamp(-safe_half_w, safe_half_w);
                overtake_shift = away_d - target_d;
            }
        }

        if let Some(b) = block_target {
            if overtake_shift.abs() < 0.05 {
                target_d = b;
            }
        }
        target_d = (target_d + overtake_shift).clamp(-safe_half_w, safe_half_w);

        target_speed *= 1.0 + draft_bonus;
        if ctx.lap + 1 >= ctx.total_laps.max(1) {
            target_speed *= 1.0 + self.profile.late_push.clamp(0.0, 1.0) * 0.03;
        }
        target_speed *= 1.0 + ctx.rubber.clamp(-0.04, 0.04);

        // Once finished, settle toward gentle cooldown cruise rather than racing indefinitely.
        if self.finished_time.is_some() {
            target_speed = target_speed.min(self.perf.top_speed * 0.55);
        }
        if let Some(cap) = ahead_cap {
            target_speed = target_speed.min(cap);
        }

        // 4. Longitudinal speed integration + lateral steering with safe boundary clamp.
        let dv = target_speed - self.speed;
        let max_step = if dv >= 0.0 {
            self.perf.accel * dt
        } else {
            let emergency = if ahead_cap.is_some() { 2.0 } else { 1.0 };
            self.perf.brake * emergency * dt
        };
        self.speed = (self.speed + dv.clamp(-max_step, max_step)).max(0.0);

        let max_lat_v = 3.2 + 1.8 * aggression;
        let desired_d_vel = ((target_d - self.d) * 3.8).clamp(-max_lat_v, max_lat_v);
        self.d_vel += (desired_d_vel - self.d_vel) * (dt * 8.5).min(1.0);
        self.d = (self.d + self.d_vel * dt).clamp(-safe_half_w, safe_half_w);
        for other in ctx.others {
            let ds = ctx.track.signed_delta(self.s, other.s);
            let dd = self.d - other.d;
            if ds.abs() < 4.4 && dd.abs() < 2.25 {
                let push_dir = if dd >= 0.0 { 1.0 } else { -1.0 };
                let safe_d = (other.d + push_dir * 2.25).clamp(-safe_half_w, safe_half_w);
                if (safe_d - other.d).abs() >= dd.abs() {
                    self.d = safe_d;
                    self.d_vel = 0.0;
                }
            }
        }
        self.max_abs_d = self.max_abs_d.max(self.d.abs());

        // 5. Advance arc length & wrap tracker.
        let mut advance = self.speed * dt;
        for other in ctx.others {
            let ds = ctx.track.signed_delta(self.s, other.s);
            if ds > 0.0 && ds < 4.8 && (self.d - other.d).abs() < 2.25 {
                let max_adv = (ds - 4.4).max(0.0);
                if advance > max_adv {
                    advance = max_adv;
                    self.speed = self.speed.min(other.speed);
                }
            }
        }
        self.s = ctx.track.wrap(self.s + advance);
        self.tracker.update(self.s);

        if self.finished_time.is_none() && self.tracker.lap() >= ctx.total_laps.max(1) {
            self.finished_time = Some(self.race_time);
        }

        // Wheel spin (nominal 0.36m radius; host overrides exact radius if provided) + steering visual.
        self.wheel_spin_rad =
            (self.wheel_spin_rad + (self.speed / 0.36) * dt).rem_euclid(std::f32::consts::TAU);
        let target_steer = (-(self.d_vel / self.speed.max(6.0)) * 0.85 - frame.curvature * 3.0)
            .clamp(-0.48, 0.48);
        self.steer_rad += (target_steer - self.steer_rad) * (dt * 10.0).min(1.0);
    }

    /// World position at track surface + chassis rotation (`+Z` fwd, `+Y` up) + wheel angles.
    pub fn pose(&self, track: &RaceTrack) -> (Vec3, Quat, f32, f32) {
        let frame = track.frame_at(self.s);
        let pos = frame.pos + frame.right * self.d;
        let yaw_bias = (self.d_vel / self.speed.max(5.0)).clamp(-0.32, 0.32);
        let fwd = (frame.tangent + frame.right * yaw_bias).normalize_or(frame.tangent);
        let rot = RaceTrack::orientation_from_vectors(fwd, frame.up);
        (pos, rot, self.wheel_spin_rad, self.steer_rad)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay3d::racing::line::{racing_line, speed_profile};
    use crate::gameplay3d::racing::track::tests::oval_waypoints;

    #[test]
    fn all_nine_driver_styles_parse_into_distinct_presets() {
        assert_eq!(DriverStyle::ALL.len(), 9);
        let mut names = std::collections::BTreeSet::new();
        let mut ids = std::collections::BTreeSet::new();
        for style in DriverStyle::ALL {
            let parsed = DriverStyle::from_str(style.as_str()).unwrap();
            assert_eq!(parsed, style);
            let profile = DriverProfile::preset(style);
            assert_eq!(profile.style, style);
            assert!(ids.insert(profile.id));
            assert!(names.insert(profile.name));
        }
        assert!(DriverStyle::from_str("unknown").is_err());
        assert_eq!(Difficulty::from_str("easy").unwrap().pace_scale(), 0.86);
        assert_eq!(Difficulty::from_str("normal").unwrap().pace_scale(), 0.95);
        assert_eq!(Difficulty::from_str("hard").unwrap().pace_scale(), 1.02);
    }

    #[test]
    fn precise_beats_rookie_on_oval_and_ai_stays_within_track_bounds() {
        let half_w = 8.0_f32;
        let track = RaceTrack::from_waypoints(&oval_waypoints(35.0, 80.0), half_w).unwrap();
        let line = racing_line(&track, 1.5, 60);
        let perf = CarPerformance::default();
        let speeds = speed_profile(&track, &line, &perf);

        let mut drivers = vec![
            AiDriver::new(
                DriverProfile::preset(DriverStyle::Precise),
                perf,
                -8.0,
                2.5,
                101,
                track.length(),
            ),
            AiDriver::new(
                DriverProfile::preset(DriverStyle::Rookie),
                perf,
                -12.0,
                -2.5,
                102,
                track.length(),
            ),
        ];

        let dt = 1.0 / 60.0;
        let total_laps = 3;
        for _ in 0..7200 {
            let snap: Vec<OpponentView> = drivers
                .iter()
                .map(|d| OpponentView {
                    s: d.s(),
                    d: d.d(),
                    speed: d.speed(),
                })
                .collect();
            for i in 0..drivers.len() {
                let others: Vec<OpponentView> = snap
                    .iter()
                    .enumerate()
                    .filter(|&(j, _)| j != i)
                    .map(|(_, o)| *o)
                    .collect();
                let lap = drivers[i].lap();
                let ctx = RaceContext {
                    track: &track,
                    line: &line,
                    profile_speeds: &speeds,
                    others: &others,
                    lap,
                    total_laps,
                    green: true,
                    difficulty: Difficulty::Normal,
                    rubber: 0.0,
                };
                drivers[i].step(dt, &ctx);
            }
            if drivers.iter().all(|d| d.finished_time().is_some()) {
                break;
            }
        }

        let t_precise = drivers[0]
            .finished_time()
            .expect("precise driver must finish 3 laps");
        let t_rookie = drivers[1]
            .finished_time()
            .expect("rookie driver must finish 3 laps");
        assert!(
            t_precise < t_rookie,
            "Precise ({t_precise}) should beat Rookie ({t_rookie})"
        );
        for d in &drivers {
            assert!(
                d.max_abs_d() <= half_w - 0.9,
                "driver exceeded bounds: {} > {}",
                d.max_abs_d(),
                half_w
            );
        }
    }

    #[test]
    fn two_car_pack_respects_no_overlap_rule() {
        let track = RaceTrack::from_waypoints(&oval_waypoints(35.0, 80.0), 8.0).unwrap();
        let line = racing_line(&track, 1.5, 40);
        let perf = CarPerformance::default();
        let speeds = speed_profile(&track, &line, &perf);

        let mut slow_lead = AiDriver::new(
            DriverProfile::preset(DriverStyle::Rookie),
            CarPerformance {
                top_speed: 28.0,
                ..perf
            },
            0.0,
            0.0,
            7,
            track.length(),
        );
        let mut fast_chase = AiDriver::new(
            DriverProfile::preset(DriverStyle::Precise),
            perf,
            -6.0,
            0.0,
            8,
            track.length(),
        );

        let dt = 1.0 / 60.0;
        let mut min_sep_sq = f32::INFINITY;
        for _ in 0..600 {
            let lead_view = [OpponentView {
                s: slow_lead.s(),
                d: slow_lead.d(),
                speed: slow_lead.speed(),
            }];
            let chase_view = [OpponentView {
                s: fast_chase.s(),
                d: fast_chase.d(),
                speed: fast_chase.speed(),
            }];
            let lead_lap = slow_lead.lap();
            let chase_lap = fast_chase.lap();
            slow_lead.step(
                dt,
                &RaceContext {
                    track: &track,
                    line: &line,
                    profile_speeds: &speeds,
                    others: &chase_view,
                    lap: lead_lap,
                    total_laps: 3,
                    green: true,
                    difficulty: Difficulty::Normal,
                    rubber: 0.0,
                },
            );
            fast_chase.step(
                dt,
                &RaceContext {
                    track: &track,
                    line: &line,
                    profile_speeds: &speeds,
                    others: &lead_view,
                    lap: chase_lap,
                    total_laps: 3,
                    green: true,
                    difficulty: Difficulty::Normal,
                    rubber: 0.0,
                },
            );
            let p0 = track.world_at(slow_lead.s(), slow_lead.d());
            let p1 = track.world_at(fast_chase.s(), fast_chase.d());
            min_sep_sq = min_sep_sq.min(p0.distance_squared(p1));
        }
        assert!(
            min_sep_sq > 2.2 * 2.2,
            "cars overlapped: min separation = {}",
            min_sep_sq.sqrt()
        );
    }
}
