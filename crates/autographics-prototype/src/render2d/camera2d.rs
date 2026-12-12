//! Pixel-perfect 2D camera controller with deadzone smooth follow, world bounds
//! clamping, pixel-grid snapped zoom, trauma screen shake, and screen fades.

use serde::{Deserialize, Serialize};

use super::tilemap_v2::TileMapV2Camera;

/// 2D camera controller operating in world tile units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera2d {
    /// Center position of the camera in world units.
    pub position: [f32; 2],
    /// Base unzoomed viewport extent `[width, height]` in world units.
    pub view_size: [f32; 2],
    /// Zoom multiplier (`> 1.0` zooms in; quantized to integers if `integer_zoom`).
    #[serde(default = "default_one")]
    pub zoom: f32,
    #[serde(default)]
    pub integer_zoom: bool,
    /// Deadzone half-extents around camera center before smooth follow moves.
    #[serde(default)]
    pub deadzone: [f32; 2],
    #[serde(default = "default_smooth_speed")]
    pub smooth_speed: f32,
    /// Optional world bounds `[min_x, min_y, max_x, max_y]`.
    #[serde(default)]
    pub bounds: Option<[f32; 4]>,
    /// Pixels per world unit (e.g. `16.0` or `32.0`) for pixel-grid coordinate snapping.
    #[serde(default)]
    pub pixels_per_unit: Option<f32>,
    #[serde(default)]
    pub trauma: f32,
    #[serde(default = "default_trauma_decay")]
    pub trauma_decay: f32,
    #[serde(default = "default_shake_offset")]
    pub max_shake_offset: f32,
    #[serde(default)]
    pub shake_time: f32,
    #[serde(default)]
    pub fade_alpha: f32,
    #[serde(default)]
    pub fade_target: f32,
    #[serde(default = "default_fade_speed")]
    pub fade_speed: f32,
    #[serde(default)]
    pub fade_color: [f32; 3],
}

fn default_one() -> f32 {
    1.0
}

fn default_smooth_speed() -> f32 {
    8.0
}

fn default_trauma_decay() -> f32 {
    1.8
}

fn default_shake_offset() -> f32 {
    0.45
}

fn default_fade_speed() -> f32 {
    2.5
}

impl Default for Camera2d {
    fn default() -> Self {
        Self {
            position: [10.0, 5.625],
            view_size: [20.0, 11.25],
            zoom: 1.0,
            integer_zoom: false,
            deadzone: [1.5, 0.9],
            smooth_speed: 8.0,
            bounds: None,
            pixels_per_unit: Some(32.0),
            trauma: 0.0,
            trauma_decay: 1.8,
            max_shake_offset: 0.45,
            shake_time: 0.0,
            fade_alpha: 0.0,
            fade_target: 0.0,
            fade_speed: 2.5,
            fade_color: [0.0, 0.0, 0.0],
        }
    }
}

impl Camera2d {
    pub fn effective_zoom(&self) -> f32 {
        let z = self.zoom.max(0.1);
        if self.integer_zoom {
            z.round().max(1.0)
        } else {
            z
        }
    }

    pub fn effective_view_size(&self) -> [f32; 2] {
        let z = self.effective_zoom();
        [self.view_size[0].max(0.1) / z, self.view_size[1].max(0.1) / z]
    }

    pub fn clamp_to_bounds(&mut self) {
        let Some([min_x, min_y, max_x, max_y]) = self.bounds else {
            return;
        };
        let [vw, vh] = self.effective_view_size();
        let hw = vw * 0.5;
        let hh = vh * 0.5;
        if max_x - min_x <= vw {
            self.position[0] = (min_x + max_x) * 0.5;
        } else {
            self.position[0] = self.position[0].clamp(min_x + hw, max_x - hw);
        }
        if max_y - min_y <= vh {
            self.position[1] = (min_y + max_y) * 0.5;
        } else {
            self.position[1] = self.position[1].clamp(min_y + hh, max_y - hh);
        }
    }

    pub fn snap_to(&mut self, target: [f32; 2]) {
        self.position = target;
        self.clamp_to_bounds();
    }

    pub fn add_trauma(&mut self, amount: f32) {
        if amount.is_finite() && amount > 0.0 {
            self.trauma = (self.trauma + amount).clamp(0.0, 1.0);
        }
    }

    pub fn start_fade(&mut self, target_alpha: f32, speed: f32) {
        self.fade_target = target_alpha.clamp(0.0, 1.0);
        if speed > 0.0 {
            self.fade_speed = speed;
        }
    }

    pub fn follow(&mut self, target: [f32; 2], dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        let mut desired = self.position;
        let dx = target[0] - self.position[0];
        let dy = target[1] - self.position[1];
        if dx.abs() > self.deadzone[0] {
            desired[0] = target[0] - self.deadzone[0] * dx.signum();
        }
        if dy.abs() > self.deadzone[1] {
            desired[1] = target[1] - self.deadzone[1] * dy.signum();
        }
        let alpha = 1.0 - (-self.smooth_speed.max(0.0) * dt).exp();
        self.position[0] += (desired[0] - self.position[0]) * alpha;
        self.position[1] += (desired[1] - self.position[1]) * alpha;
        self.clamp_to_bounds();

        self.step_effects(dt);
    }

    pub fn step_effects(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        if self.trauma > 0.0 {
            self.shake_time += dt;
            self.trauma = (self.trauma - self.trauma_decay * dt).max(0.0);
        }
        let df = self.fade_target - self.fade_alpha;
        let max_step = self.fade_speed.max(0.0) * dt;
        if df.abs() <= max_step {
            self.fade_alpha = self.fade_target;
        } else {
            self.fade_alpha += df.signum() * max_step;
        }
    }

    pub fn shake_offset(&self) -> [f32; 2] {
        if self.trauma <= 0.0 {
            return [0.0, 0.0];
        }
        let mag = self.trauma * self.trauma * self.max_shake_offset;
        [
            (self.shake_time * 43.0).sin() * mag,
            (self.shake_time * 59.0 + 1.3).cos() * mag,
        ]
    }

    /// Returns `[left, top, width, height]`, snapped to the pixel grid when
    /// `pixels_per_unit` is configured, plus current shake offset.
    pub fn visible_rect(&self) -> [f32; 4] {
        let [vw, vh] = self.effective_view_size();
        let shake = self.shake_offset();
        let mut left = self.position[0] + shake[0] - vw * 0.5;
        let mut top = self.position[1] + shake[1] - vh * 0.5;
        if let Some(ppu) = self.pixels_per_unit {
            if ppu > 0.0 {
                let scale = ppu * self.effective_zoom();
                left = (left * scale).round() / scale;
                top = (top * scale).round() / scale;
            }
        }
        [left, top, vw, vh]
    }

    pub fn to_tilemap_camera(&self, clear_color: wgpu::Color) -> TileMapV2Camera {
        let [left, top, width, height] = self.visible_rect();
        TileMapV2Camera {
            left,
            top,
            width,
            height,
            clear_color,
        }
    }
}
