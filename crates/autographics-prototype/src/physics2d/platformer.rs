//! Side-scrolling 2D platformer physics (`W2D-8`):
//! one-way platforms (pass-through + drop-through), slope climbing & floor snap,
//! moving platform velocity carry-over, coyote time, and jump input buffering.

use serde::{Deserialize, Serialize};

/// One-way horizontal platform: solid only when falling onto `top_y` from above
/// and `drop_through` is false.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OneWayPlatform2d {
    pub id: String,
    pub min_x: f32,
    pub max_x: f32,
    pub top_y: f32,
}

/// Angled terrain segment supporting smooth climbing & downward slope snapping.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlopeSurface2d {
    pub id: String,
    pub a: [f32; 2],
    pub b: [f32; 2],
}

impl SlopeSurface2d {
    /// Returns `(slope_y, angle_deg)` if `x` is within the segment's X span.
    pub fn sample_y(&self, x: f32) -> Option<(f32, f32)> {
        let min_x = self.a[0].min(self.b[0]);
        let max_x = self.a[0].max(self.b[0]);
        if x < min_x - 0.05 || x > max_x + 0.05 {
            return None;
        }
        let dx = self.b[0] - self.a[0];
        if dx.abs() < 1e-4 {
            return None;
        }
        let t = ((x - self.a[0]) / dx).clamp(0.0, 1.0);
        let y = self.a[1] + (self.b[1] - self.a[1]) * t;
        let dy = (self.b[1] - self.a[1]).abs();
        let angle_deg = dy.atan2(dx.abs()).to_degrees();
        Some((y, angle_deg))
    }
}

/// Ping-pong moving kinematic platform tracking per-step `last_delta` for rider carry-over.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovingPlatform2d {
    pub id: String,
    pub half_extents: [f32; 2],
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub speed: f32,
    #[serde(default)]
    pub phase: f32,
    #[serde(default)]
    pub pos: [f32; 2],
    #[serde(default)]
    pub last_delta: [f32; 2],
}

impl MovingPlatform2d {
    pub fn new(
        id: impl Into<String>,
        half_extents: [f32; 2],
        start: [f32; 2],
        end: [f32; 2],
        speed: f32,
    ) -> Self {
        Self {
            id: id.into(),
            half_extents,
            start,
            end,
            speed,
            phase: 0.0,
            pos: start,
            last_delta: [0.0, 0.0],
        }
    }

    pub fn step(&mut self, dt: f32) {
        if self.pos == [0.0, 0.0] && self.phase == 0.0 {
            self.pos = self.start;
        }
        let dx = self.end[0] - self.start[0];
        let dy = self.end[1] - self.start[1];
        let dist = (dx * dx + dy * dy).sqrt().max(1e-4);
        self.phase += (self.speed * dt.max(0.0)) / dist;
        // Triangle ping-pong over [0..1]
        let cyc = self.phase.rem_euclid(2.0);
        let t = if cyc <= 1.0 { cyc } else { 2.0 - cyc };
        let next_pos = [self.start[0] + dx * t, self.start[1] + dy * t];
        self.last_delta = [next_pos[0] - self.pos[0], next_pos[1] - self.pos[1]];
        self.pos = next_pos;
    }

    pub fn aabb(&self) -> [f32; 4] {
        [
            self.pos[0] - self.half_extents[0],
            self.pos[1] - self.half_extents[1],
            self.pos[0] + self.half_extents[0],
            self.pos[1] + self.half_extents[1],
        ]
    }
}

fn default_gravity() -> f32 {
    24.0
}
fn default_max_fall() -> f32 {
    16.0
}
fn default_move_speed() -> f32 {
    5.5
}
fn default_jump_speed() -> f32 {
    10.5
}
fn default_coyote() -> f32 {
    0.12
}
fn default_jbuf() -> f32 {
    0.12
}
fn default_max_slope() -> f32 {
    50.0
}
fn default_half_extents() -> [f32; 2] {
    [0.32, 0.45]
}

/// Configuration for Y-down side-scrolling platformer character body (`+Y` downward).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlatformerConfig {
    pub gravity: f32,
    pub max_fall_speed: f32,
    pub move_speed: f32,
    pub jump_speed: f32,
    pub coyote_secs: f32,
    pub jump_buffer_secs: f32,
    pub max_slope_deg: f32,
    pub half_extents: [f32; 2],
}

impl Default for PlatformerConfig {
    fn default() -> Self {
        Self {
            gravity: default_gravity(),
            max_fall_speed: default_max_fall(),
            move_speed: default_move_speed(),
            jump_speed: default_jump_speed(),
            coyote_secs: default_coyote(),
            jump_buffer_secs: default_jbuf(),
            max_slope_deg: default_max_slope(),
            half_extents: default_half_extents(),
        }
    }
}

/// Stateful side-scrolling 2D character solver (`pos` is body center in Y-down world coords).
#[derive(Clone, Debug)]
pub struct PlatformerBody2d {
    pub pos: [f32; 2],
    pub vel: [f32; 2],
    pub on_floor: bool,
    pub on_slope: bool,
    pub coyote_timer: f32,
    pub jump_buffer_timer: f32,
    pub carried_by: Option<String>,
    pub cfg: PlatformerConfig,
}

impl PlatformerBody2d {
    pub fn new(pos: [f32; 2], cfg: PlatformerConfig) -> Self {
        Self {
            pos,
            vel: [0.0, 0.0],
            on_floor: false,
            on_slope: false,
            coyote_timer: 0.0,
            jump_buffer_timer: 0.0,
            carried_by: None,
            cfg,
        }
    }

    pub fn foot_y(&self) -> f32 {
        self.pos[1] + self.cfg.half_extents[1]
    }

    fn aabb_overlap(a: [f32; 4], b: [f32; 4]) -> bool {
        a[0] < b[2] - 1e-4 && a[2] > b[0] + 1e-4 && a[1] < b[3] - 1e-4 && a[3] > b[1] + 1e-4
    }

    /// Advances one fixed step (`+Y` downward). Supports `solids` (`[min_x, min_y, max_x, max_y]`),
    /// `one_ways`, `slopes`, and `movers`.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        dt: f32,
        input_x: f32,
        jump_just_pressed: bool,
        drop_through: bool,
        solids: &[[f32; 4]],
        one_ways: &[OneWayPlatform2d],
        slopes: &[SlopeSurface2d],
        movers: &[MovingPlatform2d],
    ) {
        let dt = dt.max(1e-4);
        let hw = self.cfg.half_extents[0];
        let hh = self.cfg.half_extents[1];

        // Carry-over displacement from standing moving platform
        if let Some(cid) = &self.carried_by {
            if let Some(mp) = movers.iter().find(|m| &m.id == cid) {
                self.pos[0] += mp.last_delta[0];
                self.pos[1] += mp.last_delta[1];
            }
        }

        if self.on_floor {
            self.coyote_timer = self.cfg.coyote_secs;
        } else {
            self.coyote_timer = (self.coyote_timer - dt).max(0.0);
        }
        if jump_just_pressed {
            self.jump_buffer_timer = self.cfg.jump_buffer_secs;
        } else {
            self.jump_buffer_timer = (self.jump_buffer_timer - dt).max(0.0);
        }

        self.vel[0] = input_x.clamp(-1.0, 1.0) * self.cfg.move_speed;
        self.vel[1] = (self.vel[1] + self.cfg.gravity * dt).min(self.cfg.max_fall_speed);

        let mut jumped_this_step = false;
        if self.jump_buffer_timer > 0.0 && self.coyote_timer > 0.0 && !drop_through {
            self.vel[1] = -self.cfg.jump_speed;
            self.on_floor = false;
            self.on_slope = false;
            self.coyote_timer = 0.0;
            self.jump_buffer_timer = 0.0;
            self.carried_by = None;
            jumped_this_step = true;
        }
        if drop_through && self.on_floor {
            self.pos[1] += 0.22;
            self.on_floor = false;
            self.vel[1] = self.vel[1].max(1.5);
        }

        // Horizontal integration + solid AABB separation
        let prev_foot = self.foot_y();
        self.pos[0] += self.vel[0] * dt;
        let box_x = [
            self.pos[0] - hw,
            self.pos[1] - hh + 0.05,
            self.pos[0] + hw,
            self.pos[1] + hh - 0.12,
        ];
        for s in solids {
            if Self::aabb_overlap(box_x, *s) {
                if self.vel[0] > 0.0 {
                    self.pos[0] = s[0] - hw;
                    self.vel[0] = 0.0;
                } else if self.vel[0] < 0.0 {
                    self.pos[0] = s[2] + hw;
                    self.vel[0] = 0.0;
                }
            }
        }

        // Vertical integration + solid/one-way/moving/slope resolution
        let was_on_floor = self.on_floor && !jumped_this_step;
        self.on_floor = false;
        self.on_slope = false;
        self.carried_by = None;

        self.pos[1] += self.vel[1] * dt;
        let new_foot = self.foot_y();

        // Check solid AABBs (ground / ceiling)
        let box_y = [
            self.pos[0] - hw + 0.02,
            self.pos[1] - hh,
            self.pos[0] + hw - 0.02,
            self.pos[1] + hh,
        ];
        for s in solids {
            if Self::aabb_overlap(box_y, *s) {
                if self.vel[1] >= 0.0 && prev_foot <= s[1] + 0.25 {
                    self.pos[1] = s[1] - hh;
                    self.vel[1] = 0.0;
                    self.on_floor = true;
                } else if self.vel[1] < 0.0 && (self.pos[1] - hh) < s[3] && prev_foot > s[3] {
                    self.pos[1] = s[3] + hh;
                    self.vel[1] = 0.0;
                }
            }
        }

        // Check moving platforms (one-way top landing)
        if self.vel[1] >= 0.0 {
            for mp in movers {
                let b = mp.aabb();
                if self.pos[0] + hw > b[0] + 0.02
                    && self.pos[0] - hw < b[2] - 0.02
                    && prev_foot <= b[1] + 0.22
                    && new_foot >= b[1] - 0.04
                {
                    self.pos[1] = b[1] - hh;
                    self.vel[1] = 0.0;
                    self.on_floor = true;
                    self.carried_by = Some(mp.id.clone());
                    break;
                }
            }
        }

        // Check one-way platforms (skip if drop_through or rising)
        if !drop_through && self.vel[1] >= 0.0 {
            for ow in one_ways {
                if self.pos[0] + hw > ow.min_x + 0.02
                    && self.pos[0] - hw < ow.max_x - 0.02
                    && prev_foot <= ow.top_y + 0.16
                    && self.foot_y() >= ow.top_y - 0.02
                {
                    self.pos[1] = ow.top_y - hh;
                    self.vel[1] = 0.0;
                    self.on_floor = true;
                    break;
                }
            }
        }

        // Check slopes + downward floor snap when walking down a slope
        if !jumped_this_step && self.vel[1] >= 0.0 {
            let snap_margin = if was_on_floor { 0.35 } else { 0.12 };
            for sl in slopes {
                if let Some((sy, ang)) = sl.sample_y(self.pos[0]) {
                    if ang <= self.cfg.max_slope_deg
                        && self.foot_y() >= sy - snap_margin
                        && prev_foot <= sy + 0.35
                    {
                        self.pos[1] = sy - hh;
                        self.vel[1] = 0.0;
                        self.on_floor = true;
                        self.on_slope = true;
                        break;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_way_platform_allows_jumping_up_and_supports_landing_and_drop_through() {
        let mut p = PlatformerBody2d::new([2.0, 5.5], PlatformerConfig::default());
        p.vel[1] = -10.5; // rising upward toward platform at y=4.5
        let ow = [OneWayPlatform2d {
            id: "deck".into(),
            min_x: 0.0,
            max_x: 5.0,
            top_y: 4.5,
        }];
        for _ in 0..10 {
            p.step(0.02, 0.0, false, false, &[], &ow, &[], &[]);
        }
        assert!(p.foot_y() < 4.5, "rising body must pass upward through one-way deck");

        // Let gravity pull it down onto deck
        for _ in 0..40 {
            p.step(0.02, 0.0, false, false, &[], &ow, &[], &[]);
        }
        assert!(p.on_floor);
        assert!((p.foot_y() - 4.5).abs() < 1e-3);

        // Drop through
        p.step(0.02, 0.0, false, true, &[], &ow, &[], &[]);
        for _ in 0..10 {
            p.step(0.02, 0.0, false, false, &[], &ow, &[], &[]);
        }
        assert!(p.foot_y() > 4.6);
    }

    #[test]
    fn slope_climbs_smoothly_and_snaps_walking_down() {
        let slope = [SlopeSurface2d {
            id: "ramp".into(),
            a: [2.0, 6.0],
            b: [6.0, 4.0],
        }];
        let solids = [[0.0, 6.0, 3.0, 7.0]];
        let mut p = PlatformerBody2d::new([1.5, 5.55], PlatformerConfig::default());
        for _ in 0..45 {
            p.step(0.016, 1.0, false, false, &solids, &[], &slope, &[]);
        }
        assert!(p.on_floor && p.on_slope, "expected body on slope, foot={}", p.foot_y());
        assert!(p.pos[1] < 5.2, "expected climbing uphill (-Y), got {}", p.pos[1]);

        // Walk back downhill and stay snapped on slope
        for _ in 0..25 {
            p.step(0.016, -1.0, false, false, &solids, &[], &slope, &[]);
        }
        assert!(p.on_floor && p.on_slope);
    }

    #[test]
    fn moving_platform_carries_rider_horizontally() {
        let mut mp = MovingPlatform2d::new("ferry", [1.0, 0.25], [2.0, 4.0], [6.0, 4.0], 2.0);
        let mut p = PlatformerBody2d::new([2.0, 3.3], PlatformerConfig::default());
        for _ in 0..40 {
            mp.step(0.02);
            p.step(
                0.02,
                0.0,
                false,
                false,
                &[],
                &[],
                &[],
                std::slice::from_ref(&mp),
            );
        }
        assert!(p.on_floor);
        assert_eq!(p.carried_by.as_deref(), Some("ferry"));
        assert!(p.pos[0] > 3.2, "expected platform to carry rider right, pos.x={}", p.pos[0]);
    }

    #[test]
    fn coyote_time_and_jump_buffer_trigger_jump_cleanly() {
        let solids = [[0.0, 5.0, 2.0, 6.0]];
        let mut p = PlatformerBody2d::new([1.95, 4.55], PlatformerConfig::default());
        p.step(0.016, 0.0, false, false, &solids, &[], &[], &[]);
        assert!(p.on_floor);

        // Step off ledge -> not on floor, within coyote window (0.12s)
        for _ in 0..5 {
            p.step(0.016, 1.0, false, false, &solids, &[], &[], &[]);
        }
        assert!(!p.on_floor);
        p.step(0.016, 1.0, true, false, &solids, &[], &[], &[]);
        assert!(p.vel[1] < -5.0, "coyote jump should launch upward");
    }
}
