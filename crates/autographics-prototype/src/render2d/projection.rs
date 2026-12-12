//! Unified 2D grid projection service supporting 3/4 oblique square grids and
//! isometric (2:1 diamond and staggered) layouts with an explicit elevation axis.

use serde::{Deserialize, Serialize};

/// Supported 2D tile grid projections.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GridLayout {
    #[default]
    Square,
    IsometricDiamond,
    IsometricStaggered,
}

/// Coordinate projection between integer grid cells `(cx, cy)`, vertical
/// `elevation`, and 2D world/screen-aligned coordinates `(wx, wy)`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct GridProjection {
    #[serde(default)]
    pub layout: GridLayout,
    pub tile_w: f32,
    pub tile_h: f32,
    #[serde(default = "default_elev_scale")]
    pub elev_scale: f32,
}

fn default_elev_scale() -> f32 {
    1.0
}

impl Default for GridProjection {
    fn default() -> Self {
        Self::square(1.0)
    }
}

impl GridProjection {
    pub fn square(tile_size: f32) -> Self {
        Self {
            layout: GridLayout::Square,
            tile_w: tile_size,
            tile_h: tile_size,
            elev_scale: 1.0,
        }
    }

    pub fn isometric_diamond(tile_w: f32, tile_h: f32) -> Self {
        Self {
            layout: GridLayout::IsometricDiamond,
            tile_w,
            tile_h,
            elev_scale: 1.0,
        }
    }

    pub fn isometric_staggered(tile_w: f32, tile_h: f32) -> Self {
        Self {
            layout: GridLayout::IsometricStaggered,
            tile_w,
            tile_h,
            elev_scale: 1.0,
        }
    }

    pub fn with_elev_scale(mut self, elev_scale: f32) -> Self {
        self.elev_scale = elev_scale;
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.tile_w.is_finite()
            || !self.tile_h.is_finite()
            || self.tile_w <= 0.0
            || self.tile_h <= 0.0
        {
            return Err(format!(
                "projection tile extent must be positive and finite: {}x{}",
                self.tile_w, self.tile_h
            ));
        }
        if !self.elev_scale.is_finite() {
            return Err("projection elev_scale must be finite".into());
        }
        Ok(())
    }

    /// Project a cell center `(cx, cy)` at vertical `elevation` into world space.
    pub fn cell_to_world(&self, cx: i32, cy: i32, elevation: f32) -> [f32; 2] {
        let elev_y = elevation * self.elev_scale;
        match self.layout {
            GridLayout::Square => [
                (cx as f32 + 0.5) * self.tile_w,
                (cy as f32 + 0.5) * self.tile_h - elev_y,
            ],
            GridLayout::IsometricDiamond => [
                (cx - cy) as f32 * (self.tile_w * 0.5),
                (cx + cy) as f32 * (self.tile_h * 0.5) - elev_y,
            ],
            GridLayout::IsometricStaggered => {
                let row_off = if cy.rem_euclid(2) != 0 {
                    self.tile_w * 0.5
                } else {
                    0.0
                };
                [
                    (cx as f32 + 0.5) * self.tile_w + row_off,
                    (cy as f32 + 0.5) * (self.tile_h * 0.5) - elev_y,
                ]
            }
        }
    }

    /// Inverse-project a world point `(wx, wy)` at `elevation` to the picked cell.
    pub fn world_to_cell(&self, wx: f32, wy: f32, elevation: f32) -> [i32; 2] {
        let gy = wy + elevation * self.elev_scale;
        match self.layout {
            GridLayout::Square => [
                (wx / self.tile_w).floor() as i32,
                (gy / self.tile_h).floor() as i32,
            ],
            GridLayout::IsometricDiamond => {
                let u = wx / (self.tile_w * 0.5);
                let v = gy / (self.tile_h * 0.5);
                [
                    ((u + v) * 0.5).round() as i32,
                    ((v - u) * 0.5).round() as i32,
                ]
            }
            GridLayout::IsometricStaggered => {
                let half_w = self.tile_w * 0.5;
                let half_h = self.tile_h * 0.5;
                let approx_y = (gy / half_h - 0.5).round() as i32;
                let approx_row_off = if approx_y.rem_euclid(2) != 0 {
                    half_w
                } else {
                    0.0
                };
                let approx_x = ((wx - approx_row_off) / self.tile_w - 0.5).round() as i32;
                let mut best = [approx_x, approx_y];
                let mut best_dist = f32::INFINITY;
                for dy in -2..=2 {
                    let cy = approx_y + dy;
                    for dx in -2..=2 {
                        let cx = approx_x + dx;
                        let c = self.cell_to_world(cx, cy, 0.0);
                        let d = (wx - c[0]).abs() / half_w + (gy - c[1]).abs() / half_h;
                        if d < best_dist {
                            best_dist = d;
                            best = [cx, cy];
                        }
                    }
                }
                best
            }
        }
    }

    /// Sort key `(layer_order, depth_y)` for painter's order rendering.
    pub fn sort_key(&self, _wx: f32, wy: f32, layer_order: i32, z_bias: f32) -> (i32, f32) {
        (layer_order, wy + z_bias)
    }

    /// Conservative inclusive `[min_cell, max_cell]` covering the camera rect.
    pub fn visible_cell_bounds(
        &self,
        cam_left: f32,
        cam_top: f32,
        cam_w: f32,
        cam_h: f32,
        pad: i32,
    ) -> ([i32; 2], [i32; 2]) {
        let corners = [
            self.world_to_cell(cam_left, cam_top, 0.0),
            self.world_to_cell(cam_left + cam_w, cam_top, 0.0),
            self.world_to_cell(cam_left, cam_top + cam_h, 0.0),
            self.world_to_cell(cam_left + cam_w, cam_top + cam_h, 0.0),
        ];
        let min_x = corners.iter().map(|c| c[0]).min().unwrap_or(0) - pad;
        let max_x = corners.iter().map(|c| c[0]).max().unwrap_or(0) + pad;
        let min_y = corners.iter().map(|c| c[1]).min().unwrap_or(0) - pad;
        let max_y = corners.iter().map(|c| c[1]).max().unwrap_or(0) + pad;
        ([min_x, min_y], [max_x, max_y])
    }
}
