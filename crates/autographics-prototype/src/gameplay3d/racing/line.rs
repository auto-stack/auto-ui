//! Curvature-minimizing racing line solver and closed-loop braking/accel speed profile.

use glam::Vec2;

use super::driver::CarPerformance;
use super::track::RaceTrack;

#[inline]
fn xz(v: glam::Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

#[inline]
fn menger_curvature(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    let ab = b - a;
    let bc = c - b;
    let ac = c - a;
    let area2 = ab.x * bc.y - ab.y * bc.x;
    let denom = (ab.length() * bc.length() * ac.length()).max(1e-6);
    2.0 * area2 / denom
}

/// Computes lateral offsets `d[i]` per track sample that minimize total squared path
/// curvature while respecting track boundaries (`|d[i]| <= (half_width - margin).max(0)`).
pub fn racing_line(track: &RaceTrack, margin: f32, iterations: usize) -> Vec<f32> {
    let n = track.len();
    if n < 8 {
        return vec![0.0; n];
    }

    let mut centers = Vec::with_capacity(n);
    let mut rights = Vec::with_capacity(n);
    let mut limits = Vec::with_capacity(n);
    for (i, sample) in track.samples().iter().enumerate() {
        let frame = track.frame_at(track.sample_s(i));
        centers.push(xz(sample.pos));
        rights.push(xz(frame.right).normalize_or(Vec2::NEG_X));
        limits.push((sample.half_width - margin).max(0.0));
    }

    let mut d = vec![0.0_f32; n];
    let mut q = centers.clone();

    let local_energy = |idx: usize, q_pts: &[Vec2], candidate_q: Vec2| -> f32 {
        let im2 = (idx + n - 2) % n;
        let im1 = (idx + n - 1) % n;
        let ip1 = (idx + 1) % n;
        let ip2 = (idx + 2) % n;
        let k_prev = menger_curvature(q_pts[im2], q_pts[im1], candidate_q);
        let k_mid = menger_curvature(q_pts[im1], candidate_q, q_pts[ip1]);
        let k_next = menger_curvature(candidate_q, q_pts[ip1], q_pts[ip2]);
        k_prev * k_prev + k_mid * k_mid + k_next * k_next
    };

    let h = 0.05_f32;
    for _ in 0..iterations {
        for i in 0..n {
            let lim = limits[i];
            if lim <= 1e-4 {
                continue;
            }
            let c = centers[i];
            let r = rights[i];
            let di = d[i];
            let e0 = local_energy(i, &q, c + r * di);
            let ep = local_energy(i, &q, c + r * (di + h));
            let em = local_energy(i, &q, c + r * (di - h));
            let grad = (ep - em) / (2.0 * h);
            let hess = (ep - 2.0 * e0 + em) / (h * h);
            let step = if hess > 1e-6 {
                (-grad / hess).clamp(-0.35, 0.35)
            } else {
                (-grad * 4.0).clamp(-0.2, 0.2)
            };
            let next_d = (di + 0.72 * step).clamp(-lim, lim);
            d[i] = next_d;
            q[i] = c + r * next_d;
        }
    }
    d
}

/// Computes closed-loop target speed `[m/s]` per track sample given a racing line and
/// vehicle performance limits (lateral cornering grip, braking decel, forward accel).
pub fn speed_profile(track: &RaceTrack, line: &[f32], perf: &CarPerformance) -> Vec<f32> {
    let n = track.len();
    if n == 0 || line.len() != n {
        return Vec::new();
    }

    let pts: Vec<Vec2> = (0..n)
        .map(|i| xz(track.world_at(track.sample_s(i), line[i])))
        .collect();

    let mut v = Vec::with_capacity(n);
    for i in 0..n {
        let im1 = (i + n - 1) % n;
        let ip1 = (i + 1) % n;
        let kappa = menger_curvature(pts[im1], pts[i], pts[ip1]).abs();
        let corner_v = if kappa > 1e-5 {
            (perf.lat_accel.max(1.0) / kappa).sqrt()
        } else {
            perf.top_speed
        };
        v.push(corner_v.min(perf.top_speed));
    }

    // Two full wraps settle cyclic boundary conditions on both braking and acceleration passes.
    let seg_len = |i: usize| -> f32 {
        let next = (i + 1) % n;
        pts[i].distance(pts[next]).max(0.1)
    };

    for _ in 0..2 {
        for step in (0..n).rev() {
            let next = (step + 1) % n;
            let ds = seg_len(step);
            let v_allowed = (v[next] * v[next] + 2.0 * perf.brake.max(1.0) * ds).sqrt();
            if v_allowed < v[step] {
                v[step] = v_allowed;
            }
        }
        for step in 0..n {
            let next = (step + 1) % n;
            let ds = seg_len(step);
            let v_allowed = (v[step] * v[step] + 2.0 * perf.accel.max(1.0) * ds).sqrt();
            if v_allowed < v[next] {
                v[next] = v_allowed;
            }
        }
    }

    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay3d::racing::track::tests::oval_waypoints;

    #[test]
    fn racing_line_stays_in_bounds_and_lowers_peak_curvature() {
        let half_w = 8.0_f32;
        let margin = 1.5_f32;
        let track = RaceTrack::from_waypoints(&oval_waypoints(35.0, 80.0), half_w).unwrap();
        let line = racing_line(&track, margin, 90);
        assert_eq!(line.len(), track.len());
        for (i, &d) in line.iter().enumerate() {
            let hw = track.samples()[i].half_width;
            assert!(
                d.abs() <= hw - margin + 1e-4,
                "line out of bounds at {i}: d={d}, hw={hw}"
            );
        }

        let center_pts: Vec<Vec2> = track.samples().iter().map(|s| xz(s.pos)).collect();
        let line_pts: Vec<Vec2> = (0..track.len())
            .map(|i| xz(track.world_at(track.sample_s(i), line[i])))
            .collect();
        let peak = |pts: &[Vec2]| -> f32 {
            let n = pts.len();
            (0..n)
                .map(|i| menger_curvature(pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]).abs())
                .fold(0.0_f32, f32::max)
        };
        let center_peak = peak(&center_pts);
        let line_peak = peak(&line_pts);
        assert!(
            line_peak < center_peak * 0.96,
            "expected racing line peak curvature ({line_peak}) < center ({center_peak})"
        );
    }

    #[test]
    fn speed_profile_slows_for_corners_and_respects_braking_decel() {
        let track = RaceTrack::from_waypoints(&oval_waypoints(35.0, 80.0), 8.0).unwrap();
        let line = racing_line(&track, 1.5, 60);
        let perf = CarPerformance::default();
        let speeds = speed_profile(&track, &line, &perf);
        assert_eq!(speeds.len(), track.len());
        let min_v = speeds.iter().copied().fold(f32::INFINITY, f32::min);
        let max_v = speeds.iter().copied().fold(0.0_f32, f32::max);
        assert!(
            max_v > min_v + 5.0,
            "expected meaningful straight vs corner speed delta: min={min_v}, max={max_v}"
        );

        let n = track.len();
        for i in 0..n {
            let next = (i + 1) % n;
            if speeds[i] > speeds[next] {
                let p0 = xz(track.world_at(track.sample_s(i), line[i]));
                let p1 = xz(track.world_at(track.sample_s(next), line[next]));
                let ds = p0.distance(p1).max(0.1);
                let decel = (speeds[i] * speeds[i] - speeds[next] * speeds[next]) / (2.0 * ds);
                assert!(
                    decel <= perf.brake + 0.5,
                    "braking decel exceeded at {i}: {decel} > {}",
                    perf.brake
                );
            }
        }
    }
}
