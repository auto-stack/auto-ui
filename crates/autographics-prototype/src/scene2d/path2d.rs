//! Cubic Bezier `Curve2D` arc-length parameterization, `Path2D`, and `PathFollow2D` (`W2D-13`).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve2DPoint {
    pub pos: [f32; 2],
    #[serde(default)]
    pub in_ctrl: [f32; 2],
    #[serde(default)]
    pub out_ctrl: [f32; 2],
}

impl Curve2DPoint {
    pub fn smooth(pos: [f32; 2], handle: [f32; 2]) -> Self {
        Self {
            pos,
            in_ctrl: [-handle[0], -handle[1]],
            out_ctrl: handle,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Curve2D {
    pub points: Vec<Curve2DPoint>,
    #[serde(default)]
    pub closed: bool,
    #[serde(skip)]
    baked_pts: Vec<[f32; 2]>,
    #[serde(skip)]
    baked_dist: Vec<f32>,
}

impl Curve2D {
    pub fn new(points: Vec<Curve2DPoint>, closed: bool) -> Self {
        let mut c = Self {
            points,
            closed,
            baked_pts: Vec::new(),
            baked_dist: Vec::new(),
        };
        c.bake(16);
        c
    }

    pub fn cubic_eval(p0: [f32; 2], c0: [f32; 2], c1: [f32; 2], p1: [f32; 2], t: f32) -> [f32; 2] {
        let u = 1.0 - t;
        let u2 = u * u;
        let t2 = t * t;
        let b0 = u2 * u;
        let b1 = 3.0 * u2 * t;
        let b2 = 3.0 * u * t2;
        let b3 = t2 * t;
        [
            b0 * p0[0] + b1 * c0[0] + b2 * c1[0] + b3 * p1[0],
            b0 * p0[1] + b1 * c0[1] + b2 * c1[1] + b3 * p1[1],
        ]
    }

    pub fn bake(&mut self, subdivs: usize) {
        self.baked_pts.clear();
        self.baked_dist.clear();
        if self.points.is_empty() {
            return;
        }
        if self.points.len() == 1 {
            self.baked_pts.push(self.points[0].pos);
            self.baked_dist.push(0.0);
            return;
        }
        let segs = if self.closed {
            self.points.len()
        } else {
            self.points.len() - 1
        };
        let n = subdivs.max(4);
        let mut acc = 0.0f32;
        let mut prev = self.points[0].pos;
        self.baked_pts.push(prev);
        self.baked_dist.push(0.0);
        for s in 0..segs {
            let a = self.points[s];
            let b = self.points[(s + 1) % self.points.len()];
            let c0 = [a.pos[0] + a.out_ctrl[0], a.pos[1] + a.out_ctrl[1]];
            let c1 = [b.pos[0] + b.in_ctrl[0], b.pos[1] + b.in_ctrl[1]];
            for step in 1..=n {
                let t = step as f32 / n as f32;
                let p = Self::cubic_eval(a.pos, c0, c1, b.pos, t);
                acc += (p[0] - prev[0]).hypot(p[1] - prev[1]);
                self.baked_pts.push(p);
                self.baked_dist.push(acc);
                prev = p;
            }
        }
    }

    fn ensure_baked(&mut self) {
        if self.baked_pts.is_empty() && !self.points.is_empty() {
            self.bake(16);
        }
    }

    pub fn baked_length(&mut self) -> f32 {
        self.ensure_baked();
        self.baked_dist.last().copied().unwrap_or(0.0)
    }

    pub fn baked_points(&mut self) -> &[[f32; 2]] {
        self.ensure_baked();
        &self.baked_pts
    }

    pub fn sample_baked_pose(&mut self, dist: f32) -> ([f32; 2], f32) {
        self.ensure_baked();
        if self.baked_pts.is_empty() {
            return ([0.0, 0.0], 0.0);
        }
        if self.baked_pts.len() == 1 {
            return (self.baked_pts[0], 0.0);
        }
        let total = self.baked_dist.last().copied().unwrap_or(0.0);
        let d = if self.closed && total > 1e-5 {
            dist.rem_euclid(total)
        } else {
            dist.clamp(0.0, total)
        };
        let idx = match self
            .baked_dist
            .binary_search_by(|x| x.total_cmp(&d))
        {
            Ok(i) => i.min(self.baked_pts.len() - 2),
            Err(i) => i.saturating_sub(1).min(self.baked_pts.len() - 2),
        };
        let d0 = self.baked_dist[idx];
        let d1 = self.baked_dist[idx + 1];
        let p0 = self.baked_pts[idx];
        let p1 = self.baked_pts[idx + 1];
        let span = (d1 - d0).max(1e-6);
        let t = ((d - d0) / span).clamp(0.0, 1.0);
        let pos = [p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t];
        let angle = (p1[1] - p0[1]).atan2(p1[0] - p0[0]);
        (pos, angle)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Path2D {
    pub id: String,
    pub curve: Curve2D,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathFollow2D {
    #[serde(default)]
    pub path_id: String,
    #[serde(default)]
    pub progress: f32,
    #[serde(default)]
    pub progress_ratio: f32,
    #[serde(default = "default_true")]
    pub loop_path: bool,
    #[serde(default = "default_true")]
    pub rotates: bool,
    #[serde(default)]
    pub h_offset: f32,
    #[serde(default)]
    pub v_offset: f32,
    #[serde(default)]
    pub speed: f32,
}

impl Default for PathFollow2D {
    fn default() -> Self {
        Self {
            path_id: String::new(),
            progress: 0.0,
            progress_ratio: 0.0,
            loop_path: true,
            rotates: true,
            h_offset: 0.0,
            v_offset: 0.0,
            speed: 2.0,
        }
    }
}

impl PathFollow2D {
    pub fn advance(&mut self, dt: f32, curve: &mut Curve2D) -> ([f32; 2], f32) {
        let len = curve.baked_length().max(1e-5);
        self.progress += self.speed * dt.max(0.0);
        if self.loop_path {
            self.progress = self.progress.rem_euclid(len);
        } else {
            self.progress = self.progress.clamp(0.0, len);
        }
        self.progress_ratio = (self.progress / len).clamp(0.0, 1.0);
        let (mut pos, angle) = curve.sample_baked_pose(self.progress);
        let eff_angle = if self.rotates { angle } else { 0.0 };
        let (s, c) = eff_angle.sin_cos();
        pos[0] += self.h_offset * c - self.v_offset * s;
        pos[1] += self.h_offset * s + self.v_offset * c;
        (pos, eff_angle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve2d_arc_length_lut_and_path_follow_loop_accurately() {
        let mut curve = Curve2D::new(
            vec![
                Curve2DPoint::smooth([0.0, 0.0], [1.5, 0.0]),
                Curve2DPoint::smooth([4.0, 3.0], [1.5, 0.0]),
                Curve2DPoint::smooth([8.0, 0.0], [0.0, -1.5]),
            ],
            true,
        );
        let len = curve.baked_length();
        assert!(len > 14.0 && len < 26.0, "unexpected arc len: {len}");
        let mut pf = PathFollow2D {
            path_id: "patrol".into(),
            speed: len * 0.5,
            loop_path: true,
            rotates: true,
            ..Default::default()
        };
        let (p_half, ang) = pf.advance(1.0, &mut curve);
        assert!(ang.is_finite());
        let (p_full, _) = pf.advance(1.0, &mut curve);
        assert!(
            (p_full[0]).hypot(p_full[1]) < 0.05 && (p_half[0] - p_full[0]).abs() > 1.0,
            "loop wrap should return near start: p_half={p_half:?}, p_full={p_full:?}"
        );
    }
}
