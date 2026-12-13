//! Closed-loop 3D circuit geometry, Frenet projection, and Catmull-Rom fallback.

use glam::{Mat3, Quat, Vec3};

/// A single sampled frame along a closed racing circuit centerline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackSample {
    pub pos: Vec3,
    pub bank: f32,
    pub half_width: f32,
}

/// Interpolated local track frame at arc-length coordinate `s`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackFrame {
    pub pos: Vec3,
    pub tangent: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub half_width: f32,
    pub bank: f32,
    pub curvature: f32,
}

/// Closed-loop racing circuit parameterized by cumulative arc length `s` in `[0, length)`.
///
/// Lateral coordinate `d` is signed along `frame.right` (which equals `tangent.cross(Vec3::Y)`
/// on flat segments, matching screen-right when facing `+Z`). Signed curvature follows the
/// same convention: positive curvature bends toward `+right` (right-hand corner).
#[derive(Clone, Debug)]
pub struct RaceTrack {
    samples: Vec<TrackSample>,
    cum_s: Vec<f32>,
    tangents: Vec<Vec3>,
    curvatures: Vec<f32>,
    total_length: f32,
}

impl RaceTrack {
    /// Builds a closed track from `[x, y, z, bank, half_width]` sample tuples.
    pub fn from_samples(raw: &[[f32; 5]]) -> Result<Self, String> {
        if raw.len() < 8 {
            return Err(format!(
                "racing.track: expected at least 8 samples, got {}",
                raw.len()
            ));
        }
        let mut samples = Vec::with_capacity(raw.len());
        for (idx, row) in raw.iter().enumerate() {
            if !row.iter().all(|v| v.is_finite()) {
                return Err(format!("racing.track: non-finite value at sample {idx}"));
            }
            if row[4] <= 0.0 {
                return Err(format!(
                    "racing.track: half_width must be positive at sample {idx}"
                ));
            }
            samples.push(TrackSample {
                pos: Vec3::new(row[0], row[1], row[2]),
                bank: row[3],
                half_width: row[4],
            });
        }
        Self::build(samples)
    }

    /// Fallback constructor from coarse waypoints: closed Catmull-Rom resampled to 256 points.
    pub fn from_waypoints(waypoints: &[Vec3], half_width: f32) -> Result<Self, String> {
        if waypoints.len() < 4 {
            return Err(format!(
                "racing.track: expected at least 4 waypoints, got {}",
                waypoints.len()
            ));
        }
        if !half_width.is_finite() || half_width <= 0.0 {
            return Err("racing.track: half_width must be finite and positive".into());
        }
        if !waypoints.iter().all(|w| w.is_finite()) {
            return Err("racing.track: non-finite waypoint coordinate".into());
        }

        const DENSE_PER_SEG: usize = 32;
        const TARGET_SAMPLES: usize = 256;
        let n = waypoints.len();
        let mut dense = Vec::with_capacity(n * DENSE_PER_SEG + 1);
        for i in 0..n {
            let p0 = waypoints[(i + n - 1) % n];
            let p1 = waypoints[i];
            let p2 = waypoints[(i + 1) % n];
            let p3 = waypoints[(i + 2) % n];
            for step in 0..DENSE_PER_SEG {
                let t = step as f32 / DENSE_PER_SEG as f32;
                dense.push(catmull_rom(p0, p1, p2, p3, t));
            }
        }
        dense.push(dense[0]);

        let mut arc = Vec::with_capacity(dense.len());
        arc.push(0.0_f32);
        for pair in dense.windows(2) {
            arc.push(arc.last().unwrap() + pair[0].distance(pair[1]));
        }
        let total = *arc.last().unwrap();
        if total <= 1e-3 {
            return Err("racing.track: degenerate zero-length waypoint loop".into());
        }

        let mut samples = Vec::with_capacity(TARGET_SAMPLES);
        let mut cursor = 0usize;
        for i in 0..TARGET_SAMPLES {
            let target_s = (i as f32 / TARGET_SAMPLES as f32) * total;
            while cursor + 1 < arc.len() && arc[cursor + 1] < target_s {
                cursor += 1;
            }
            let s0 = arc[cursor];
            let s1 = arc[(cursor + 1).min(arc.len() - 1)];
            let alpha = if s1 > s0 + 1e-6 {
                ((target_s - s0) / (s1 - s0)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let pos = dense[cursor].lerp(dense[(cursor + 1).min(dense.len() - 1)], alpha);
            samples.push(TrackSample {
                pos,
                bank: 0.0,
                half_width,
            });
        }
        Self::build(samples)
    }

    fn build(samples: Vec<TrackSample>) -> Result<Self, String> {
        let n = samples.len();
        let mut cum_s = Vec::with_capacity(n + 1);
        cum_s.push(0.0_f32);
        for i in 0..n {
            let next = (i + 1) % n;
            let seg = samples[i].pos.distance(samples[next].pos);
            if seg <= 1e-5 {
                return Err(format!("racing.track: coincident samples at index {i}"));
            }
            cum_s.push(cum_s[i] + seg);
        }
        let total_length = *cum_s.last().unwrap();
        if total_length <= 1e-3 {
            return Err("racing.track: total length must be positive".into());
        }

        let mut tangents = Vec::with_capacity(n);
        for i in 0..n {
            let prev = (i + n - 1) % n;
            let next = (i + 1) % n;
            let dir = (samples[next].pos - samples[prev].pos).normalize_or_zero();
            if dir.length_squared() < 1e-6 {
                tangents.push(Vec3::Z);
            } else {
                tangents.push(dir);
            }
        }

        let mut curvatures = Vec::with_capacity(n);
        for i in 0..n {
            let prev = (i + n - 1) % n;
            let next = (i + 1) % n;
            let ds_prev = samples[prev].pos.distance(samples[i].pos);
            let ds_next = samples[i].pos.distance(samples[next].pos);
            let ds = 0.5 * (ds_prev + ds_next);
            let t_prev = (samples[i].pos - samples[prev].pos)
                .xz_flat_dir()
                .unwrap_or(Vec3::Z);
            let t_next = (samples[next].pos - samples[i].pos)
                .xz_flat_dir()
                .unwrap_or(t_prev);
            let right = flat_right(tangents[i]);
            // Turning toward +right yields positive curvature.
            let signed_angle = right.dot(t_next - t_prev);
            curvatures.push(if ds > 1e-4 { signed_angle / ds } else { 0.0 });
        }

        Ok(Self {
            samples,
            cum_s,
            tangents,
            curvatures,
            total_length,
        })
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn samples(&self) -> &[TrackSample] {
        &self.samples
    }

    pub fn curvatures(&self) -> &[f32] {
        &self.curvatures
    }

    pub fn cum_s(&self) -> &[f32] {
        &self.cum_s
    }

    pub fn length(&self) -> f32 {
        self.total_length
    }

    pub fn sample_s(&self, index: usize) -> f32 {
        self.cum_s[index % self.samples.len()]
    }

    pub fn wrap(&self, s: f32) -> f32 {
        s.rem_euclid(self.total_length)
    }

    /// Shortest signed arc-length displacement from `from_s` to `to_s` in `(-L/2, L/2]`.
    pub fn signed_delta(&self, from_s: f32, to_s: f32) -> f32 {
        let l = self.total_length;
        let mut delta = (self.wrap(to_s) - self.wrap(from_s)).rem_euclid(l);
        if delta > 0.5 * l {
            delta -= l;
        }
        delta
    }

    /// Forward distance from `from_s` to `to_s` in `[0, L)`.
    pub fn forward_delta(&self, from_s: f32, to_s: f32) -> f32 {
        (self.wrap(to_s) - self.wrap(from_s)).rem_euclid(self.total_length)
    }

    /// Returns interpolated segment index `i0`, next index `i1`, and blend `alpha in [0, 1]`.
    pub fn segment_at(&self, s: f32) -> (usize, usize, f32) {
        let s = self.wrap(s);
        let n = self.samples.len();
        let idx = match self.cum_s[..n].binary_search_by(|v| v.total_cmp(&s)) {
            Ok(i) => i.min(n - 1),
            Err(ins) => ins.saturating_sub(1).min(n - 1),
        };
        let next = (idx + 1) % n;
        let seg_len = (self.cum_s[idx + 1] - self.cum_s[idx]).max(1e-6);
        let alpha = ((s - self.cum_s[idx]) / seg_len).clamp(0.0, 1.0);
        (idx, next, alpha)
    }

    /// Interpolates a per-sample scalar array along the closed circuit at `s`.
    pub fn interp_scalar(&self, values: &[f32], s: f32) -> f32 {
        let (i0, i1, a) = self.segment_at(s);
        values[i0] + (values[i1] - values[i0]) * a
    }

    pub fn frame_at(&self, s: f32) -> TrackFrame {
        let (i0, i1, alpha) = self.segment_at(s);
        let a = &self.samples[i0];
        let b = &self.samples[i1];
        let pos = a.pos.lerp(b.pos, alpha);
        let tangent = self.tangents[i0]
            .lerp(self.tangents[i1], alpha)
            .normalize_or(Vec3::Z);
        let bank = a.bank + (b.bank - a.bank) * alpha;
        let half_width = a.half_width + (b.half_width - a.half_width) * alpha;
        let curvature = self.curvatures[i0] + (self.curvatures[i1] - self.curvatures[i0]) * alpha;

        let flat_r = flat_right(tangent);
        let flat_up = flat_r.cross(tangent).normalize_or(Vec3::Y);
        // (flat_r, flat_up, tangent) is left-handed, so -bank lifts +right when bank > 0
        // to match `tools/rally/spline.py`'s banked right/up frame.
        let bank_rot = Quat::from_axis_angle(tangent, -bank);
        let right = (bank_rot * flat_r).normalize_or(flat_r);
        let up = (bank_rot * flat_up).normalize_or(flat_up);

        TrackFrame {
            pos,
            tangent,
            right,
            up,
            half_width,
            bank,
            curvature,
        }
    }

    pub fn world_at(&self, s: f32, d: f32) -> Vec3 {
        let frame = self.frame_at(s);
        frame.pos + frame.right * d
    }

    /// Projects world position `p` onto the track centerline, returning `(s, d)`.
    /// Uses a local neighborhood search around `hint` first, falling back globally
    /// when `p` is far from the hint or no hint is supplied.
    pub fn project(&self, p: Vec3, hint: Option<f32>) -> (f32, f32) {
        let n = self.samples.len();
        let best_seg = |i: usize| -> (f32, f32) {
            let next = (i + 1) % n;
            let a = self.samples[i].pos;
            let b = self.samples[next].pos;
            let ab = b - a;
            let len_sq = ab.length_squared().max(1e-8);
            let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
            let closest = a + ab * t;
            let dist_sq = p.distance_squared(closest);
            let seg_len = self.cum_s[i + 1] - self.cum_s[i];
            let s = self.wrap(self.cum_s[i] + t * seg_len);
            (dist_sq, s)
        };

        let mut best_dist_sq = f32::INFINITY;
        let mut best_s = 0.0_f32;

        if let Some(hs) = hint {
            let (center_idx, _, _) = self.segment_at(hs);
            let window = (n / 8).clamp(8, 24);
            for offset in -(window as isize)..=(window as isize) {
                let idx = (center_idx as isize + offset).rem_euclid(n as isize) as usize;
                let (dist_sq, s) = best_seg(idx);
                if dist_sq < best_dist_sq {
                    best_dist_sq = dist_sq;
                    best_s = s;
                }
            }
            let max_hw = self.frame_at(best_s).half_width + 18.0;
            if best_dist_sq > max_hw * max_hw {
                for idx in 0..n {
                    let (dist_sq, s) = best_seg(idx);
                    if dist_sq < best_dist_sq {
                        best_dist_sq = dist_sq;
                        best_s = s;
                    }
                }
            }
        } else {
            for idx in 0..n {
                let (dist_sq, s) = best_seg(idx);
                if dist_sq < best_dist_sq {
                    best_dist_sq = dist_sq;
                    best_s = s;
                }
            }
        }

        let frame = self.frame_at(best_s);
        let d = (p - frame.pos).dot(frame.right);
        (best_s, d)
    }

    /// Computes chassis orientation matching `+Z` forward, `+Y` up, and `-X` right.
    pub fn orientation_from_vectors(forward: Vec3, up: Vec3) -> Quat {
        let fwd = forward.normalize_or(Vec3::Z);
        let up_ortho = (up - fwd * up.dot(fwd)).normalize_or(Vec3::Y);
        let local_x = up_ortho.cross(fwd).normalize_or(Vec3::X);
        let true_up = fwd.cross(local_x).normalize_or(Vec3::Y);
        Quat::from_mat3(&Mat3::from_cols(local_x, true_up, fwd))
    }
}

trait XzDir {
    fn xz_flat_dir(self) -> Option<Vec3>;
}

impl XzDir for Vec3 {
    fn xz_flat_dir(self) -> Option<Vec3> {
        let flat = Vec3::new(self.x, 0.0, self.z);
        let len_sq = flat.length_squared();
        if len_sq > 1e-8 {
            Some(flat / len_sq.sqrt())
        } else {
            None
        }
    }
}

fn flat_right(tangent: Vec3) -> Vec3 {
    let flat = Vec3::new(tangent.x, 0.0, tangent.z).normalize_or(Vec3::Z);
    flat.cross(Vec3::Y).normalize_or(Vec3::NEG_X)
}

fn catmull_rom(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn oval_waypoints(radius: f32, straight: f32) -> Vec<Vec3> {
        let mut pts = Vec::new();
        // Start along +Z straight at x = 0, then right turn (-X side) at +Z end,
        // return straight at x = -2*radius, right turn back to start.
        let half_s = straight * 0.5;
        for i in 0..4 {
            let z = -half_s + straight * (i as f32 / 4.0);
            pts.push(Vec3::new(0.0, 0.0, z));
        }
        // 180-degree right turn centered at (-radius, 0, half_s)
        for i in 0..8 {
            let ang = std::f32::consts::PI * (i as f32 / 8.0);
            pts.push(Vec3::new(
                -radius + radius * ang.cos(),
                0.0,
                half_s + radius * ang.sin(),
            ));
        }
        for i in 0..4 {
            let z = half_s - straight * (i as f32 / 4.0);
            pts.push(Vec3::new(-2.0 * radius, 0.0, z));
        }
        for i in 0..8 {
            let ang = std::f32::consts::PI + std::f32::consts::PI * (i as f32 / 8.0);
            pts.push(Vec3::new(
                -radius + radius * ang.cos(),
                0.0,
                -half_s + radius * ang.sin(),
            ));
        }
        pts
    }

    #[test]
    fn track_wrap_and_length() {
        let radius = 35.0_f32;
        let straight = 80.0_f32;
        let track = RaceTrack::from_waypoints(&oval_waypoints(radius, straight), 8.0).unwrap();
        let expected_len = 2.0 * straight + 2.0 * std::f32::consts::PI * radius;
        assert!(
            (track.length() - expected_len).abs() < 6.0,
            "length {} vs {}",
            track.length(),
            expected_len
        );
        assert!((track.wrap(-10.0) - (track.length() - 10.0)).abs() < 1e-4);
        assert!(track.wrap(track.length()).abs() < 1e-4);
    }

    #[test]
    fn project_round_trip() {
        let track = RaceTrack::from_waypoints(&oval_waypoints(35.0, 80.0), 8.0).unwrap();
        for &(s, d) in &[(15.0, 2.5), (140.0, -3.2), (track.length() - 5.0, 1.0)] {
            let world = track.world_at(s, d);
            let (s_out, d_out) = track.project(world, Some(s + 2.0));
            assert!(
                track.signed_delta(s, s_out).abs() < 0.35,
                "s mismatch: {s} -> {s_out}"
            );
            assert!((d - d_out).abs() < 0.35, "d mismatch: {d} -> {d_out}");
            let (s_global, d_global) = track.project(world, None);
            assert!(track.signed_delta(s, s_global).abs() < 0.35);
            assert!((d - d_global).abs() < 0.35);
        }
    }

    #[test]
    fn curvature_sign_flips_with_direction() {
        let cw_pts = oval_waypoints(35.0, 80.0);
        let cw = RaceTrack::from_waypoints(&cw_pts, 8.0).unwrap();
        let mut ccw_pts = cw_pts;
        ccw_pts.reverse();
        let ccw = RaceTrack::from_waypoints(&ccw_pts, 8.0).unwrap();
        let cw_sum: f32 = cw.curvatures().iter().sum();
        let ccw_sum: f32 = ccw.curvatures().iter().sum();
        assert!(
            cw_sum > 1.0 && ccw_sum < -1.0,
            "expected opposite signs: cw={cw_sum}, ccw={ccw_sum}"
        );
    }

    #[test]
    fn positive_bank_raises_right_side_matching_spline() {
        let samples: Vec<[f32; 5]> = (0..16)
            .map(|i| {
                let th = std::f32::consts::TAU * (i as f32 / 16.0);
                [-40.0 + 40.0 * th.cos(), 0.0, 40.0 * th.sin(), 0.25, 8.0]
            })
            .collect();
        let track = RaceTrack::from_samples(&samples).unwrap();
        let frame = track.frame_at(0.0);
        assert!(
            frame.right.y > 0.2 && frame.up.y > 0.9,
            "positive bank should tilt +right upward: right={:?}, up={:?}",
            frame.right,
            frame.up
        );
    }
}
