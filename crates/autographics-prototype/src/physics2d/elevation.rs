//! 2.5D vertical height / jump axis decoupled from top-down ground `(x, y)`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct ElevationState {
    pub z: f32,
    pub vz: f32,
    pub ground_z: f32,
    pub gravity: f32,
    pub restitution: f32,
    pub grounded: bool,
}

impl Default for ElevationState {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl ElevationState {
    pub fn new(ground_z: f32) -> Self {
        Self {
            z: ground_z,
            vz: 0.0,
            ground_z,
            gravity: 24.0,
            restitution: 0.0,
            grounded: true,
        }
    }

    pub fn with_restitution(mut self, restitution: f32) -> Self {
        self.restitution = restitution.clamp(0.0, 0.95);
        self
    }

    pub fn jump(&mut self, impulse: f32) -> bool {
        if self.grounded && impulse.is_finite() && impulse > 0.0 {
            self.vz = impulse;
            self.grounded = false;
            true
        } else {
            false
        }
    }

    pub fn step(&mut self, dt: f32, floor_z: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.ground_z = floor_z;
        if self.grounded && (self.z - floor_z).abs() <= f32::EPSILON && self.vz == 0.0 {
            self.z = floor_z;
            return;
        }
        self.vz -= self.gravity * dt;
        self.z += self.vz * dt;
        if self.z <= floor_z {
            self.z = floor_z;
            if self.restitution > 0.0 && self.vz < -1.2 {
                self.vz = -self.vz * self.restitution;
                self.grounded = false;
            } else {
                self.vz = 0.0;
                self.grounded = true;
            }
        } else {
            self.grounded = false;
        }
    }
}

/// Returns `(shadow_scale, shadow_alpha_mul)` for an entity at height `z` over `floor_z`.
pub fn project_shadow_scale(z: f32, floor_z: f32) -> (f32, f32) {
    let h = (z - floor_z).max(0.0);
    let scale = (1.0 / (1.0 + 0.35 * h)).clamp(0.45, 1.0);
    let alpha = (1.0 / (1.0 + 0.45 * h)).clamp(0.35, 1.0);
    (scale, alpha)
}

/// Returns true iff an entity at `entity_z` clears a finite-height obstacle.
/// `obstacle_height <= 0.0` denotes an infinite/full-height wall that cannot be jumped over.
pub fn can_clear_obstacle(entity_z: f32, obstacle_base_z: f32, obstacle_height: f32) -> bool {
    obstacle_height > 0.0
        && obstacle_height.is_finite()
        && entity_z >= obstacle_base_z + obstacle_height - 0.05
}
