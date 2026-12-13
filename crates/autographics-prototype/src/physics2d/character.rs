//! Unified `CharacterBody2d` backed by `PhysicsWorld2d` (`rapier2d`) swept shape
//! queries (`D-2D-09`), plus `FixedStepInterpolator2d` for render smoothing.

use serde::{Deserialize, Serialize};

use super::world::{BodyId2d, EffectiveSpace2d, PhysicsWorld2d};

/// Motion mode matching Godot `CharacterBody2D.motion_mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionMode2d {
    #[default]
    Grounded,
    Floating,
}

/// Platform velocity transfer policy when leaving a moving floor (`Godot platform_on_leave`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlatformOnLeave2d {
    #[default]
    AddVelocity,
    AddUpwardVelocity,
    DoNothing,
}

/// One slide collision recorded during [`CharacterBody2d::move_and_slide`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlideCollision2d {
    pub body_id: BodyId2d,
    pub tag: String,
    pub position: [f32; 2],
    pub normal: [f32; 2],
    pub remainder: [f32; 2],
    pub collider_velocity: [f32; 2],
}

fn default_up_direction() -> [f32; 2] {
    [0.0, -1.0]
}
fn default_floor_max_angle() -> f32 {
    std::f32::consts::FRAC_PI_4 + 0.02
}
fn default_true() -> bool {
    true
}
fn default_floor_snap() -> f32 {
    0.15
}
fn default_max_slides() -> usize {
    4
}
fn default_layer_mask() -> u32 {
    u32::MAX
}
fn default_gravity() -> f32 {
    24.0
}
fn default_jump_speed() -> f32 {
    10.5
}
fn default_max_fall_speed() -> f32 {
    28.0
}
fn default_coyote() -> f32 {
    0.12
}
fn default_jump_buffer() -> f32 {
    0.12
}
fn default_skin_width() -> f32 {
    0.015
}

/// Configuration for [`CharacterBody2d`] aligning with Godot 4 `CharacterBody2D`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CharacterBody2dConfig {
    #[serde(default)]
    pub motion_mode: MotionMode2d,
    #[serde(default = "default_up_direction")]
    pub up_direction: [f32; 2],
    #[serde(default = "default_floor_max_angle")]
    pub floor_max_angle: f32,
    #[serde(default = "default_true")]
    pub floor_constant_speed: bool,
    #[serde(default = "default_true")]
    pub floor_stop_on_slope: bool,
    #[serde(default = "default_floor_snap")]
    pub floor_snap_length: f32,
    #[serde(default = "default_max_slides")]
    pub max_slides: usize,
    #[serde(default)]
    pub platform_on_leave: PlatformOnLeave2d,
    #[serde(default = "default_layer_mask")]
    pub layer_mask: u32,
    #[serde(default = "default_gravity")]
    pub gravity: f32,
    #[serde(default = "default_jump_speed")]
    pub jump_speed: f32,
    #[serde(default = "default_max_fall_speed")]
    pub max_fall_speed: f32,
    #[serde(default = "default_coyote")]
    pub coyote_secs: f32,
    #[serde(default = "default_jump_buffer")]
    pub jump_buffer_secs: f32,
    #[serde(default = "default_skin_width")]
    pub skin_width: f32,
}

impl Default for CharacterBody2dConfig {
    fn default() -> Self {
        Self {
            motion_mode: MotionMode2d::Grounded,
            up_direction: default_up_direction(),
            floor_max_angle: default_floor_max_angle(),
            floor_constant_speed: true,
            floor_stop_on_slope: true,
            floor_snap_length: default_floor_snap(),
            max_slides: default_max_slides(),
            platform_on_leave: PlatformOnLeave2d::AddVelocity,
            layer_mask: u32::MAX,
            gravity: default_gravity(),
            jump_speed: default_jump_speed(),
            max_fall_speed: default_max_fall_speed(),
            coyote_secs: default_coyote(),
            jump_buffer_secs: default_jump_buffer(),
            skin_width: default_skin_width(),
        }
    }
}

/// Unified 2D kinematic character controller driven by [`PhysicsWorld2d`] swept shape queries.
#[derive(Clone, Debug)]
pub struct CharacterBody2d {
    pub body_id: BodyId2d,
    pub config: CharacterBody2dConfig,
    pub pos: [f32; 2],
    pub prev_pos: [f32; 2],
    pub velocity: [f32; 2],
    pub on_floor: bool,
    pub on_wall: bool,
    pub on_ceiling: bool,
    pub floor_normal: [f32; 2],
    pub wall_normal: [f32; 2],
    pub ceiling_normal: [f32; 2],
    pub platform_velocity: [f32; 2],
    pub last_collisions: Vec<SlideCollision2d>,
    pub active_space: EffectiveSpace2d,
    coyote_timer: f32,
    jump_buffer_timer: f32,
}

fn dot2(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn normalize2(v: [f32; 2], fallback: [f32; 2]) -> [f32; 2] {
    let l2 = dot2(v, v);
    if l2 > 1e-8 {
        let inv = 1.0 / l2.sqrt();
        [v[0] * inv, v[1] * inv]
    } else {
        fallback
    }
}

impl CharacterBody2d {
    pub fn new(body_id: BodyId2d, pos: [f32; 2], config: CharacterBody2dConfig) -> Self {
        let up = normalize2(config.up_direction, [0.0, -1.0]);
        Self {
            body_id,
            config,
            pos,
            prev_pos: pos,
            velocity: [0.0, 0.0],
            on_floor: false,
            on_wall: false,
            on_ceiling: false,
            floor_normal: up,
            wall_normal: [0.0, 0.0],
            ceiling_normal: [0.0, 0.0],
            platform_velocity: [0.0, 0.0],
            last_collisions: Vec::new(),
            active_space: EffectiveSpace2d::default(),
            coyote_timer: 0.0,
            jump_buffer_timer: 0.0,
        }
    }

    pub fn queue_jump(&mut self) {
        self.jump_buffer_timer = self.config.jump_buffer_secs.max(0.02);
    }

    /// Steps character motion by `dt` using `PhysicsWorld2d` swept shape queries,
    /// `PhysicsArea2d` gravity/damping overrides, slope projection, floor snapping,
    /// and wall/ceiling slide response. Returns `true` if any collision occurred.
    pub fn move_and_slide(&mut self, world: &mut PhysicsWorld2d, dt: f32) -> Result<bool, String> {
        let dt = dt.max(1e-4);
        self.prev_pos = self.pos;

        let up = normalize2(self.config.up_direction, [0.0, -1.0]);
        let right = [-up[1], up[0]];
        let default_grav = [-up[0] * self.config.gravity, -up[1] * self.config.gravity];
        self.active_space = world.evaluate_space_at(self.pos, default_grav, 0.0);

        let was_on_floor = self.on_floor;
        let prev_floor_normal = self.floor_normal;
        let prev_platform_vel = self.platform_velocity;
        let mut just_jumped = false;

        if self.config.motion_mode == MotionMode2d::Grounded {
            if was_on_floor {
                self.coyote_timer = self.config.coyote_secs;
            } else {
                self.coyote_timer = (self.coyote_timer - dt).max(0.0);
            }
            if self.jump_buffer_timer > 0.0 {
                self.jump_buffer_timer = (self.jump_buffer_timer - dt).max(0.0);
            }

            if self.jump_buffer_timer > 0.0 && self.coyote_timer > 0.0 {
                let horiz = dot2(self.velocity, right);
                self.velocity = [
                    right[0] * horiz + up[0] * self.config.jump_speed,
                    right[1] * horiz + up[1] * self.config.jump_speed,
                ];
                self.coyote_timer = 0.0;
                self.jump_buffer_timer = 0.0;
                just_jumped = true;
            } else {
                self.velocity[0] += self.active_space.gravity[0] * dt;
                self.velocity[1] += self.active_space.gravity[1] * dt;
                let fall_speed = dot2(self.velocity, [-up[0], -up[1]]);
                if fall_speed > self.config.max_fall_speed {
                    let excess = fall_speed - self.config.max_fall_speed;
                    self.velocity[0] += up[0] * excess;
                    self.velocity[1] += up[1] * excess;
                }
            }

            if was_on_floor && !just_jumped {
                let mut slope_tangent = [-prev_floor_normal[1], prev_floor_normal[0]];
                if dot2(slope_tangent, right) < 0.0 {
                    slope_tangent = [-slope_tangent[0], -slope_tangent[1]];
                }
                let vx = dot2(self.velocity, right);
                if self.config.floor_stop_on_slope && vx.abs() < 1e-3 {
                    self.velocity = [
                        -prev_floor_normal[0] * 0.25,
                        -prev_floor_normal[1] * 0.25,
                    ];
                } else if self.config.floor_constant_speed && vx.abs() >= 1e-3 {
                    self.velocity = [
                        slope_tangent[0] * vx - prev_floor_normal[0] * 0.35,
                        slope_tangent[1] * vx - prev_floor_normal[1] * 0.35,
                    ];
                }
            }
        }

        let damp = (1.0 - self.active_space.linear_damp.clamp(0.0, 8.0) * dt).max(0.0);
        self.velocity[0] *= damp;
        self.velocity[1] *= damp;

        self.on_floor = false;
        self.on_wall = false;
        self.on_ceiling = false;
        self.wall_normal = [0.0, 0.0];
        self.ceiling_normal = [0.0, 0.0];
        self.platform_velocity = [0.0, 0.0];
        self.last_collisions.clear();

        let cos_floor = self.config.floor_max_angle.cos();
        let skin = self.config.skin_width.max(0.002);
        let mut cur_pos = self.pos;
        let mut rem = [self.velocity[0] * dt, self.velocity[1] * dt];
        let mut platform_vel_carry = prev_platform_vel;
        let mut carried_delta = if was_on_floor && !just_jumped {
            [prev_platform_vel[0] * dt, prev_platform_vel[1] * dt]
        } else {
            [0.0, 0.0]
        };

        // Apply moving platform carry first when safe.
        if dot2(carried_delta, carried_delta) > 1e-10 {
            if let Some(hit) =
                world.cast_body_shape(self.body_id, cur_pos, carried_delta, self.config.layer_mask)
            {
                let dlen = dot2(carried_delta, carried_delta).sqrt();
                let frac = ((hit.toi - skin).max(0.0) / dlen).min(1.0);
                cur_pos[0] += carried_delta[0] * frac;
                cur_pos[1] += carried_delta[1] * frac;
            } else {
                cur_pos[0] += carried_delta[0];
                cur_pos[1] += carried_delta[1];
            }
            carried_delta = [0.0, 0.0];
            let _ = carried_delta;
        }

        let max_slides = self.config.max_slides.max(1);
        for _ in 0..max_slides {
            let rem_len = dot2(rem, rem).sqrt();
            if rem_len <= 1e-6 {
                break;
            }
            let Some(hit) =
                world.cast_body_shape(self.body_id, cur_pos, rem, self.config.layer_mask)
            else {
                cur_pos[0] += rem[0];
                cur_pos[1] += rem[1];
                break;
            };

            let dir = [rem[0] / rem_len, rem[1] / rem_len];
            let safe_toi = (hit.toi - skin).max(0.0);
            cur_pos[0] += dir[0] * safe_toi;
            cur_pos[1] += dir[1] * safe_toi;
            if hit.toi <= skin {
                cur_pos[0] += hit.normal[0] * (skin * 0.25);
                cur_pos[1] += hit.normal[1] * (skin * 0.25);
            }

            let consumed_frac = (safe_toi / rem_len).clamp(0.0, 1.0);
            let mut leftover = [rem[0] * (1.0 - consumed_frac), rem[1] * (1.0 - consumed_frac)];
            let c_vel = world.body_velocity(hit.body_id).unwrap_or([0.0, 0.0]);
            let tag = world
                .body_tag(hit.body_id)
                .unwrap_or_default()
                .to_string();
            self.last_collisions.push(SlideCollision2d {
                body_id: hit.body_id,
                tag,
                position: hit.point,
                normal: hit.normal,
                remainder: leftover,
                collider_velocity: c_vel,
            });

            match self.config.motion_mode {
                MotionMode2d::Grounded => {
                    let up_dot = dot2(hit.normal, up);
                    if up_dot >= cos_floor {
                        self.on_floor = true;
                        self.floor_normal = hit.normal;
                        self.platform_velocity = c_vel;
                        platform_vel_carry = c_vel;
                    } else if up_dot <= -cos_floor {
                        self.on_ceiling = true;
                        self.ceiling_normal = hit.normal;
                    } else {
                        self.on_wall = true;
                        self.wall_normal = hit.normal;
                    }
                }
                MotionMode2d::Floating => {
                    self.on_wall = true;
                    self.wall_normal = hit.normal;
                }
            }

            let vn = dot2(self.velocity, hit.normal);
            if vn < 0.0 {
                self.velocity[0] -= hit.normal[0] * vn;
                self.velocity[1] -= hit.normal[1] * vn;
            }
            let rn = dot2(leftover, hit.normal);
            if rn < 0.0 {
                leftover[0] -= hit.normal[0] * rn;
                leftover[1] -= hit.normal[1] * rn;
            }
            rem = leftover;
        }

        // Downward floor snap when descending gentle slopes without jumping.
        if self.config.motion_mode == MotionMode2d::Grounded
            && was_on_floor
            && !self.on_floor
            && !just_jumped
            && self.config.floor_snap_length > 0.0
        {
            let snap_vec = [
                -up[0] * self.config.floor_snap_length,
                -up[1] * self.config.floor_snap_length,
            ];
            if let Some(hit) =
                world.cast_body_shape(self.body_id, cur_pos, snap_vec, self.config.layer_mask)
            {
                if dot2(hit.normal, up) >= cos_floor {
                    let safe_toi = (hit.toi - skin).max(0.0);
                    cur_pos[0] -= up[0] * safe_toi;
                    cur_pos[1] -= up[1] * safe_toi;
                    self.on_floor = true;
                    self.floor_normal = hit.normal;
                    self.platform_velocity = world.body_velocity(hit.body_id).unwrap_or([0.0, 0.0]);
                    platform_vel_carry = self.platform_velocity;
                }
            }
        }

        // Transfer moving-platform momentum when detaching.
        if self.config.motion_mode == MotionMode2d::Grounded
            && was_on_floor
            && !self.on_floor
            && dot2(platform_vel_carry, platform_vel_carry) > 1e-8
        {
            match self.config.platform_on_leave {
                PlatformOnLeave2d::AddVelocity => {
                    self.velocity[0] += platform_vel_carry[0];
                    self.velocity[1] += platform_vel_carry[1];
                }
                PlatformOnLeave2d::AddUpwardVelocity => {
                    let up_comp = dot2(platform_vel_carry, up).max(0.0);
                    self.velocity[0] += up[0] * up_comp;
                    self.velocity[1] += up[1] * up_comp;
                }
                PlatformOnLeave2d::DoNothing => {}
            }
        }

        self.pos = cur_pos;
        world.set_body_pos(self.body_id, cur_pos)?;
        Ok(!self.last_collisions.is_empty())
    }

    pub fn interpolated_pos(&self, alpha: f32) -> [f32; 2] {
        FixedStepInterpolator2d::interpolate(self.prev_pos, self.pos, alpha)
    }
}

/// Fixed-timestep accumulator + render interpolation helper (`Godot physics_interpolation`).
#[derive(Clone, Debug)]
pub struct FixedStepInterpolator2d {
    pub step_dt: f32,
    accumulator: f32,
}

impl FixedStepInterpolator2d {
    pub fn new(step_dt: f32) -> Self {
        Self {
            step_dt: step_dt.max(1e-4),
            accumulator: 0.0,
        }
    }

    pub fn advance(
        &mut self,
        frame_dt: f32,
        max_steps: usize,
        mut step_fn: impl FnMut(f32),
    ) -> usize {
        self.accumulator += frame_dt.max(0.0);
        let mut count = 0usize;
        while self.accumulator + 1e-6 >= self.step_dt && count < max_steps.max(1) {
            step_fn(self.step_dt);
            self.accumulator = (self.accumulator - self.step_dt).max(0.0);
            count += 1;
        }
        count
    }

    pub fn alpha(&self) -> f32 {
        (self.accumulator / self.step_dt).clamp(0.0, 1.0)
    }

    pub fn interpolate(prev: [f32; 2], curr: [f32; 2], alpha: f32) -> [f32; 2] {
        let a = alpha.clamp(0.0, 1.0);
        [
            prev[0] + (curr[0] - prev[0]) * a,
            prev[1] + (curr[1] - prev[1]) * a,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics2d::world::{
        BodyKind2d, BodySpec2d, ColliderShape2d, PhysicsArea2dSpec, SpaceOverrideMode2d,
    };

    #[test]
    fn character_body2d_slope_wall_ceiling_and_constant_speed() {
        let mut pw = PhysicsWorld2d::new([0.0, 0.0]);
        // Flat floor
        pw.add_body(BodySpec2d {
            kind: BodyKind2d::Static,
            pos: [0.0, 2.0],
            shape: ColliderShape2d::Box {
                half_extents: [12.0, 0.5],
            },
            is_sensor: false,
            base_elevation: 0.0,
            height: 0.0,
            tag: "floor".into(),
        })
        .unwrap();
        // ~26 deg ramp on right side
        pw.add_body(BodySpec2d {
            kind: BodyKind2d::Static,
            pos: [0.0, 0.0],
            shape: ColliderShape2d::ConcavePolygon {
                points: vec![[2.0, 1.5], [6.0, -0.5], [6.0, 1.5]],
            },
            is_sensor: false,
            base_elevation: 0.0,
            height: 0.0,
            tag: "ramp".into(),
        })
        .unwrap();
        // Vertical wall at x = 7.0
        pw.add_body(BodySpec2d {
            kind: BodyKind2d::Static,
            pos: [7.0, -2.0],
            shape: ColliderShape2d::Box {
                half_extents: [0.5, 4.0],
            },
            is_sensor: false,
            base_elevation: 0.0,
            height: 0.0,
            tag: "wall".into(),
        })
        .unwrap();
        // Ceiling at y = -3.0
        pw.add_body(BodySpec2d {
            kind: BodyKind2d::Static,
            pos: [0.0, -3.0],
            shape: ColliderShape2d::Box {
                half_extents: [8.0, 0.4],
            },
            is_sensor: false,
            base_elevation: 0.0,
            height: 0.0,
            tag: "ceiling".into(),
        })
        .unwrap();

        let body_id = pw
            .add_body(BodySpec2d {
                kind: BodyKind2d::Kinematic,
                pos: [0.0, 0.0],
                shape: ColliderShape2d::CapsuleY {
                    half_height: 0.3,
                    radius: 0.25,
                },
                is_sensor: false,
                base_elevation: 0.0,
                height: 0.0,
                tag: "player".into(),
            })
            .unwrap();

        let mut cb = CharacterBody2d::new(body_id, [0.0, 0.0], CharacterBody2dConfig::default());
        for _ in 0..30 {
            cb.move_and_slide(&mut pw, 1.0 / 60.0).unwrap();
        }
        assert!(cb.on_floor, "character should land on floor");

        // Walk right onto ramp and toward wall
        let mut climbed_y = cb.pos[1];
        let mut saw_wall = false;
        for _ in 0..140 {
            cb.velocity[0] = 5.0;
            cb.move_and_slide(&mut pw, 1.0 / 60.0).unwrap();
            climbed_y = climbed_y.min(cb.pos[1]);
            if cb.on_wall {
                saw_wall = true;
            }
        }
        assert!(climbed_y < 0.85, "expected ramp climb above flat floor, peak y={climbed_y}");
        assert!(saw_wall, "expected wall contact at x=7.0, pos={:?}", cb.pos);

        // Strong upward velocity hits ceiling
        cb.velocity = [0.0, -24.0];
        let mut saw_ceiling = false;
        for _ in 0..30 {
            cb.move_and_slide(&mut pw, 1.0 / 60.0).unwrap();
            if cb.on_ceiling {
                saw_ceiling = true;
                break;
            }
        }
        assert!(saw_ceiling, "expected ceiling contact");
    }

    #[test]
    fn character_body2d_floating_mode_top_down_slide() {
        let mut pw = PhysicsWorld2d::new([0.0, 0.0]);
        pw.add_body(BodySpec2d {
            kind: BodyKind2d::Static,
            pos: [3.0, 0.0],
            shape: ColliderShape2d::Box {
                half_extents: [0.5, 3.0],
            },
            is_sensor: false,
            base_elevation: 0.0,
            height: 0.0,
            tag: "east_wall".into(),
        })
        .unwrap();
        let id = pw
            .add_body(BodySpec2d {
                kind: BodyKind2d::Kinematic,
                pos: [1.5, 0.0],
                shape: ColliderShape2d::Circle { radius: 0.4 },
                is_sensor: false,
                base_elevation: 0.0,
                height: 0.0,
                tag: "topdown_hero".into(),
            })
            .unwrap();
        let cfg = CharacterBody2dConfig {
            motion_mode: MotionMode2d::Floating,
            gravity: 0.0,
            ..Default::default()
        };
        let mut cb = CharacterBody2d::new(id, [1.5, 0.0], cfg);
        for _ in 0..30 {
            cb.velocity = [4.0, 3.0];
            cb.move_and_slide(&mut pw, 1.0 / 60.0).unwrap();
        }
        assert!(cb.on_wall);
        assert!(cb.pos[1] > 0.8, "should slide vertically along wall in Floating mode, got {:?}", cb.pos);
        assert!(cb.pos[0] < 2.2, "should remain blocked by east wall at x=2.5");
    }

    #[test]
    fn character_body2d_area_override_and_fixed_step_interpolation() {
        let mut pw = PhysicsWorld2d::new([0.0, 0.0]);
        pw.add_area(PhysicsArea2dSpec {
            name: "low_grav_cave".into(),
            pos: [0.0, 0.0],
            shape: ColliderShape2d::Box {
                half_extents: [5.0, 5.0],
            },
            priority: 1,
            space_override: SpaceOverrideMode2d::Replace,
            gravity_override: Some([0.0, 4.0]),
            gravity_is_point: false,
            gravity_point_center: [0.0, 0.0],
            gravity_point_strength: 0.0,
            linear_damp_override: Some(0.5),
            audio_bus_override: Some("CaveReverb".into()),
        })
        .unwrap();
        let id = pw
            .add_body(BodySpec2d {
                kind: BodyKind2d::Kinematic,
                pos: [0.0, 0.0],
                shape: ColliderShape2d::Circle { radius: 0.3 },
                is_sensor: false,
                base_elevation: 0.0,
                height: 0.0,
                tag: "hero".into(),
            })
            .unwrap();

        let mut cb = CharacterBody2d::new(id, [0.0, 0.0], CharacterBody2dConfig::default());
        let mut interp = FixedStepInterpolator2d::new(1.0 / 60.0);
        let ran = interp.advance(0.025, 4, |sdt| {
            cb.move_and_slide(&mut pw, sdt).unwrap();
        });
        assert_eq!(ran, 1);
        assert_eq!(cb.active_space.audio_bus.as_deref(), Some("CaveReverb"));
        assert_eq!(cb.active_space.gravity, [0.0, 4.0]);
        assert!((interp.alpha() - 0.5).abs() < 0.05);
        let mid = cb.interpolated_pos(0.5);
        assert!(mid[1] > 0.0 && mid[1] <= cb.pos[1]);
    }
}
