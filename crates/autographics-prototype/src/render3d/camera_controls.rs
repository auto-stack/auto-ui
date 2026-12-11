//! Stateful camera motion shared by scripted playback and window input.

use std::fmt;

use glam::{Quat, Vec2, Vec3};

use super::{Camera3d, Projection};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraMode {
    Orbit,
    Follow,
    FirstPerson,
    Fly,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraControlConfig {
    pub mode: CameraMode,
    pub target: Vec3,
    pub distance: f32,
    pub min_distance: f32,
    pub max_distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub min_pitch: f32,
    pub max_pitch: f32,
    pub damping: f32,
    pub move_speed: f32,
    pub look_sensitivity: f32,
    pub auto_rotate: bool,
    pub pointer_lock: bool,
}

impl Default for CameraControlConfig {
    fn default() -> Self {
        Self {
            mode: CameraMode::Orbit,
            target: Vec3::ZERO,
            distance: 6.0,
            min_distance: 0.25,
            max_distance: 100.0,
            yaw: 0.0,
            pitch: 0.0,
            min_pitch: -1.48,
            max_pitch: 1.48,
            damping: 12.0,
            move_speed: 5.0,
            look_sensitivity: 0.003,
            auto_rotate: false,
            pointer_lock: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CameraControlInput {
    pub look: Vec2,
    pub wheel: f32,
    /// Local movement along right, up and forward. Diagonal speed is capped.
    pub movement: Vec3,
    /// Roll input in [-1, 1] for Fly.
    pub roll: f32,
    pub pointer_locked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraControlError {
    InvalidConfig,
    InvalidInput,
    InvalidCamera,
}

impl fmt::Display for CameraControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cameraController3d: {self:?}")
    }
}

impl std::error::Error for CameraControlError {}

#[derive(Debug, Clone, Copy)]
struct Pose {
    anchor: Vec3,
    yaw: f32,
    pitch: f32,
    roll: f32,
    distance: f32,
}

#[derive(Debug, Clone)]
pub struct CameraController3d {
    config: CameraControlConfig,
    requested: Pose,
    current: Pose,
    follow_heading: Option<f32>,
}

impl CameraController3d {
    pub fn new(config: CameraControlConfig) -> Result<Self, CameraControlError> {
        if ![
            config.distance,
            config.min_distance,
            config.max_distance,
            config.yaw,
            config.pitch,
            config.min_pitch,
            config.max_pitch,
            config.damping,
            config.move_speed,
            config.look_sensitivity,
        ]
        .into_iter()
        .all(f32::is_finite)
            || !config.target.is_finite()
            || config.distance <= 0.0
            || config.min_distance <= 0.0
            || config.min_distance > config.max_distance
            || config.min_pitch > config.max_pitch
            || config.min_pitch <= -std::f32::consts::FRAC_PI_2
            || config.max_pitch >= std::f32::consts::FRAC_PI_2
            || config.damping < 0.0
            || config.move_speed < 0.0
            || config.look_sensitivity < 0.0
        {
            return Err(CameraControlError::InvalidConfig);
        }
        let pose = Pose {
            anchor: config.target,
            yaw: config.yaw % std::f32::consts::TAU,
            pitch: config.pitch.clamp(config.min_pitch, config.max_pitch),
            roll: 0.0,
            distance: config
                .distance
                .clamp(config.min_distance, config.max_distance),
        };
        Ok(Self {
            config,
            requested: pose,
            current: pose,
            follow_heading: None,
        })
    }

    pub fn config(&self) -> CameraControlConfig {
        self.config
    }

    /// Keep the current view orientation when another system supplies the eye position.
    pub fn attach_eye(&mut self, eye: Vec3) {
        self.requested.anchor = eye;
        self.current.anchor = eye;
    }

    pub fn track_heading(&mut self, yaw: f32, bank: f32) {
        let previous = self.follow_heading.replace(yaw);
        let delta = yaw - previous.unwrap_or(0.0);
        self.requested.yaw += delta;
        self.requested.roll = bank;
        if previous.is_none() {
            self.current.yaw += delta;
            self.current.roll = bank;
        }
    }

    pub fn step(
        &mut self,
        input: CameraControlInput,
        target: Vec3,
        dt: f32,
        projection: Projection,
    ) -> Result<Camera3d, CameraControlError> {
        if !input.look.is_finite()
            || !input.wheel.is_finite()
            || !input.movement.is_finite()
            || !input.roll.is_finite()
            || !target.is_finite()
            || !dt.is_finite()
            || dt < 0.0
        {
            return Err(CameraControlError::InvalidInput);
        }

        let config = self.config;
        let free = matches!(config.mode, CameraMode::FirstPerson | CameraMode::Fly);
        let mut requested = self.requested;
        if !free || !config.pointer_lock || input.pointer_locked {
            requested.yaw -= input.look.x * config.look_sensitivity;
            requested.pitch = (requested.pitch - input.look.y * config.look_sensitivity)
                .clamp(config.min_pitch, config.max_pitch);
        }
        if config.mode == CameraMode::Orbit && config.auto_rotate {
            requested.yaw += 0.3 * dt;
        }
        if free {
            let yaw = Quat::from_rotation_y(requested.yaw);
            let rotation = if config.mode == CameraMode::Fly {
                requested.roll += input.roll.clamp(-1.0, 1.0) * dt;
                yaw * Quat::from_rotation_x(requested.pitch) * Quat::from_rotation_z(requested.roll)
            } else {
                yaw
            };
            let movement = input.movement.clamp_length_max(1.0);
            let vertical = if config.mode == CameraMode::Fly {
                movement.y
            } else {
                0.0
            };
            requested.anchor +=
                rotation * Vec3::new(movement.x, vertical, -movement.z) * (config.move_speed * dt);
        } else {
            requested.anchor = target;
            requested.distance = (requested.distance * (-input.wheel * 0.12).exp())
                .clamp(config.min_distance, config.max_distance);
        }
        if !requested.anchor.is_finite()
            || !requested.yaw.is_finite()
            || !requested.roll.is_finite()
        {
            return Err(CameraControlError::InvalidInput);
        }

        let weight = if config.damping == 0.0 {
            1.0
        } else {
            -(-config.damping * dt).exp_m1()
        };
        let advance = |a, b| a + (b - a) * weight;
        let advance_angle = |a: f32, b: f32| {
            let pi = std::f32::consts::PI;
            let turn = std::f32::consts::TAU;
            (a + ((b - a + pi).rem_euclid(turn) - pi) * weight) % turn
        };
        let current = Pose {
            anchor: self.current.anchor.lerp(requested.anchor, weight),
            yaw: advance_angle(self.current.yaw, requested.yaw),
            pitch: advance(self.current.pitch, requested.pitch),
            roll: advance_angle(self.current.roll, requested.roll),
            distance: advance(self.current.distance, requested.distance),
        };
        let rotation = Quat::from_rotation_y(current.yaw)
            * Quat::from_rotation_x(current.pitch)
            * Quat::from_rotation_z(current.roll);
        let forward = rotation * Vec3::NEG_Z;
        let (eye, target) = if free {
            (current.anchor, current.anchor + forward)
        } else {
            (current.anchor - forward * current.distance, current.anchor)
        };
        let camera = Camera3d {
            eye,
            target,
            up: rotation * Vec3::Y,
            projection,
        };
        if !camera.is_valid() {
            return Err(CameraControlError::InvalidCamera);
        }
        self.requested = Pose {
            yaw: requested.yaw % std::f32::consts::TAU,
            roll: requested.roll % std::f32::consts::TAU,
            ..requested
        };
        self.current = current;
        Ok(camera)
    }
}
