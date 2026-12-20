use super::*;

// Ordered HM08 lid edges, medial to lateral. Both cages retain the same
// original control indices. Follow each lid independently during a wink.
const TOP: &[usize] = &[
    6850, 6847, 6886, 6844, 6841, 6838, 6785, 6784, 6790, 6793, 6796, 6799, 6802, 6805,
];
const BOTTOM: &[usize] = &[
    6850, 6853, 6856, 6837, 11695, 6834, 6831, 6828, 6825, 6820, 6817, 6814, 11693, 6811, 6808,
    6805,
];

const RIGHT_TOP: &[usize] = &[66, 63, 102, 60, 57, 54, 1, 0, 6, 9, 12, 15, 18, 21];
const RIGHT_BOTTOM: &[usize] = &[
    66, 69, 72, 53, 5080, 50, 47, 44, 41, 36, 33, 30, 5078, 27, 24, 21,
];
fn rims(x: f32) -> [&'static [usize]; 2] {
    if x < 0. {
        [RIGHT_TOP, RIGHT_BOTTOM]
    } else {
        [TOP, BOTTOM]
    }
}

pub(super) fn blink(raw: Vec3, v: Vec3) -> Vec3 {
    let dx = raw.x.abs() - 31.0;
    let dy = raw.y - 1672.;
    let influence = smooth(52., 63., raw.z)
        * (1. - smooth(13.7, 20.6, dx.abs()))
        * (1. - smooth(5.2, 14.4, dy.abs()));
    let q = (dx / 13.3).clamp(-1., 1.);
    let line = 1671.24 + 0.74 * q - 0.41 * (1. - q * q);
    let dz = 0.84 * (1. - 0.62 * q * q);
    vec3(0., (line - v.y) * 0.998, dz) * influence
}

fn ribbons(m: &Mesh, p: Profile) -> Vec<Range<usize>> {
    if p.groom.is_none() {
        return vec![];
    }
    let Some(face) = region(m, "face_skin") else {
        return vec![];
    };
    let mut start = m.hair.as_ref().map_or(face.start, |r| r.end);
    let mut result = Vec::new();
    // Brow and lash ribbons use the same UV patch and restart V at the root.
    for i in start + 1..face.end {
        if m.uv[i][1] < m.uv[i - 1][1] {
            result.push(start..i);
            start = i;
        }
    }
    if start < face.end {
        result.push(start..face.end);
    }
    result
}

// The brow is a set of ribbons generated in portrait space. Transfer its
// height offsets onto a new arch, then drape it over the fitted brow ridge.
pub(in crate::asset3d::human::base) fn brows(m: &mut Mesh, p: Profile) {
    let (Some(k), Some(_)) = (p.look, p.groom) else {
        return;
    };
    let faces: Vec<_> = m
        .idx
        .chunks_exact(3)
        .filter_map(|t| {
            if t[0] as usize >= m.hm08.len() {
                return None;
            }
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.p[i as usize] * 1000.);
            if a.y.max(b.y).max(c.y) < 1673. || a.y.min(b.y).min(c.y) > 1703. || a.z < 18. {
                return None;
            }
            let e = b - a;
            let f = c - a;
            let det = e.x * f.y - e.y * f.x;
            (det.abs() > 1e-6).then_some((a, e, f, det))
        })
        .collect();
    for r in ribbons(m, p) {
        if r.len() == 12 {
            continue;
        }
        let bed = r.len() > 20;
        for i in r {
            let mut v = m.p[i] * 1000.;
            let side = v.x.signum();
            let eye = p.face.eye_spacing * 500.;
            let q = (v.x.abs() - eye) / 19.8;
            let old = 1687.9 + 3.58 * (1. - (q - 0.34).powi(2)) - 2.46 * q
                + 0.45 * side
                + (7.7 - 2.162 * q) * p.face.brow;
            let fall = (q - 0.4).max(0.);
            let arch =
                1687.7 - 1.04 * k.angularity + 0.31 * side - 2.23 * q * q - 4.48 * fall * fall
                    + q * (1.64 + 0.86 * k.angularity + 2.47 * k.brow_tilt)
                    + (6.29 - 1.7 * q) * p.face.brow;
            v.y = arch + (v.y - old) * (1.37 + 0.17 * k.angularity);
            v.x = side * (eye - 0.29 * (eye - 31.5) + 1.11 + 21.25 * q);
            let mut front = 0f32;
            for &(a, e, f, det) in &faces {
                let d = v - a;
                let s = (d.x * f.y - d.y * f.x) / det;
                let t = (d.y * e.x - d.x * e.y) / det;
                if s >= -0.0001 && t >= -0.0001 && s + t <= 1.0001 {
                    front = front.max(a.z + s * e.z + t * f.z);
                }
            }
            if front > 0. {
                v.z = front + if bed { 0.35 } else { 0.71 };
            }
            m.p[i] = v * 0.001;
            for c in &mut m.rgb[i][..3] {
                *c *= if bed { 0.78 } else { 0.82 };
            }
        }
    }
}

pub(super) fn attach(m: &mut Mesh, p: Profile, points: &[Vec3]) {
    let raw = cage::source(false);
    for r in ribbons(m, p) {
        if r.len() != 12 {
            continue;
        }
        let base = (m.p[r.start] + m.p[r.start + 1]) * 0.5;
        let side = base.x.signum();
        let q = ((base.x.abs() - p.face.eye_spacing * 0.5) / 0.01134).clamp(-1., 1.);
        let lower = base.y <= p.face.lid(q).0 * 0.001;
        let ids = rims(base.x)[usize::from(lower)];
        let x = 0.03072 + 0.01317 * q;
        let j = ids
            .partition_point(|&i| raw.p[i].x.abs() < x)
            .clamp(1, ids.len() - 1);
        let (a, b) = (ids[j - 1], ids[j]);
        let t = ((x - raw.p[a].x.abs()) / (raw.p[b].x.abs() - raw.p[a].x.abs())).clamp(0., 1.);
        let mut anchor = points[a].lerp(points[b], t);
        anchor.z += 0.00022;
        for i in r {
            let mut d = m.p[i] - base;
            d.z = ((d.z + 0.23 * d.x * side) / 0.17).clamp(-0.0004, 0.007);
            if p.look.is_some() {
                let length = if lower { 0.4 } else { 0.66 + 0.15 * q };
                d.y *= length;
                d.z *= 0.86;
                d.x += side * d.z * 0.16;
                if lower {
                    for (c, skin) in m.rgb[i][..3].iter_mut().zip(p.face.skin) {
                        *c += 0.5 * (skin - *c);
                    }
                }
            }
            m.p[i] = anchor + d;
        }
    }
}

fn closest(anchor: Vec3, base: &[Vec3], shape: &[Vec3]) -> Vec3 {
    let mut error = f32::INFINITY;
    let mut movement = Vec3::ZERO;
    let point = anchor - Vec3::Z * 0.00022;
    for rim in rims(anchor.x) {
        for edge in rim.windows(2) {
            let (a, b) = (edge[0], edge[1]);
            let line = base[b] - base[a];
            let t = (line.dot(point - base[a]) / line.length_squared().max(1e-12)).clamp(0., 1.);
            let old = base[a].lerp(base[b], t);
            let distance = old.distance_squared(point);
            if distance < error {
                error = distance;
                movement = shape[a].lerp(shape[b], t) - old;
            }
        }
    }
    movement
}

pub(super) fn animate(out: &mut Output<'_>, channel: usize, base: &[Vec3], shape: &[Vec3]) {
    let lid = matches!(channel, 0 | 6 | 9 | 10);
    let brow = matches!(channel, 2 | 11 | 12..=15);
    if !lid && !brow {
        return;
    }
    let m = out.mesh;
    for r in ribbons(m, out.p) {
        if r.len() == 12 {
            if !lid {
                continue;
            }
            let anchor = (m.p[r.start] + m.p[r.start + 1]) * 0.5;
            if (channel == 9 && anchor.x < 0.) || (channel == 10 && anchor.x > 0.) {
                continue;
            }
            let move_by = closest(anchor, base, shape);
            let rotate = Quat::from_rotation_x((-move_by.y * 122.).clamp(-0.23, 0.81));
            for i in r {
                out.row(
                    i,
                    anchor + move_by + rotate * (m.p[i] - anchor),
                    rotate * m.n[i],
                );
            }
        } else if brow {
            for i in r {
                let v = m.p[i] * 1000.;
                let site = Site { raw: v, jaw: 0. };
                out.row(i, m.p[i] + site.delta(channel, v, out.p) * 0.001, m.n[i]);
            }
        }
    }
}
