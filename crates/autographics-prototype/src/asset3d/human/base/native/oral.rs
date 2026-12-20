use super::*;

// The first ring just inside the vermilion border of the CC0 HM08 cage.
// Following this loop by connectivity avoids tinting the external chin or
// upper lip, even where they are closer than one millimetre to the cavity.
const INNER: [usize; 38] = [
    520, 7267, 7268, 7261, 7262, 11962, 7263, 7181, 7180, 7196, 10399, 7194, 7195, 10376, 7205,
    7206, 7266, 7265, 7264, 523, 517, 518, 519, 446, 445, 3708, 435, 434, 3731, 436, 420, 421, 516,
    5360, 515, 514, 522, 521,
];

fn cavity(subdivide: bool) -> &'static [u8] {
    static LOW: OnceLock<Vec<u8>> = OnceLock::new();
    static HIGH: OnceLock<Vec<u8>> = OnceLock::new();
    let source = if subdivide { &HIGH } else { &LOW };
    source.get_or_init(|| {
        let cage = cage::source(subdivide);
        let mut adj = vec![Vec::new(); cage.p.len()];
        for q in &cage.faces {
            for j in 0..4 {
                adj[q[j]].push(q[(j + 1) % 4]);
            }
        }
        let mut state = vec![0; cage.p.len()];
        for i in 0..INNER.len() {
            let a = INNER[i];
            let b = INNER[(i + 1) % INNER.len()];
            state[a] = 1;
            if subdivide {
                let midpoint = adj[a]
                    .iter()
                    .find(|k| adj[b].contains(k))
                    .expect("HM08 inner lip edge");
                state[*midpoint] = 1;
            }
        }
        let mut visit = vec![537usize];
        state[537] = 2;
        while let Some(i) = visit.pop() {
            for &k in &adj[i] {
                if state[k] == 0 {
                    state[k] = 2;
                    visit.push(k);
                }
            }
        }
        state
    })
}

pub(super) fn shade(mesh: &mut Mesh, rows: &[(usize, usize)], subdivide: bool) {
    let state = cavity(subdivide);
    for &(i, k) in rows {
        let tint = match state[k] {
            1 => [0.22, 0.113, 0.097],
            2 => [0.036, 0.012, 0.016],
            _ => continue,
        };
        for (x, t) in mesh.rgb[i][..3].iter_mut().zip(tint) {
            *x *= t;
        }
    }
}

pub(super) fn jaw(point: Vec3, weight: f32) -> Vec3 {
    let pivot = vec3(0., 1627., 5.);
    let v = point - pivot;
    (Quat::from_rotation_x(0.225) * v - v) * weight
}

// Only the missing structures are added. The lip loops, palate, floor of
// the mouth and inner cheeks all remain part of the original control cage.
pub(super) fn append(m: &mut Mesh, fitted: &[Vec3]) {
    let (zone, slot) = (m.zone, m.slot);
    m.zone(6);
    let middle = (fitted[474] + fitted[493]) * 500.;
    let width = ((fitted[7192].x - fitted[435].x).abs() * 500. / 24.39).clamp(0.82, 1.15);
    let height = middle.y - 1600.55;
    let depth = middle.z - 87.31;
    let rounded = |x: f32| x.signum() * x.abs().powf(0.69);
    for upper in [true, false] {
        for sign in [-1., 1.] {
            let mut offset = 0.08;
            for (i, w) in [7.96, 6.24, 5.55, 4.6, 3.38].into_iter().enumerate() {
                let w = w * if upper { 1. } else { 0.87 };
                let axis = offset + w * 0.5;
                offset += w + 0.09;
                shell(m, 16, 6, |angle, v| {
                    let row = (6. * v).round() as usize;
                    let (t, r, thickness) = [
                        (0., 0.63, 0.45),
                        (0.038, 0.86, 0.86),
                        (0.11, 0.969, 1.21),
                        (0.25, 0.995, 1.54),
                        (0.53, 0.97, 1.96),
                        (0.79, 0.92, 2.11),
                        (1., 0.74, 1.85),
                    ][if upper { row } else { 6 - row }];
                    let (s, c) = angle.sin_cos();
                    let lateral = axis + 0.5 * w * r * rounded(s) * sign;
                    let cusp = [0.44, 0.76, 1.6, 0.95, 0.69][i]
                        * s.abs().powf(if i == 2 { 1.16 } else { 2.17 });
                    let side = cusp + 0.18 * s * sign + 0.06 * sign;
                    let rise = if upper {
                        1598.0 + [0., 0.69, 0.17, 1.21, 1.6][i] + side + 9.7 * t
                    } else {
                        1594.3 - 0.59 * side - 7.4 * t
                    };
                    let z = 79.05 - 0.027 * lateral * lateral + thickness * rounded(c)
                        - 1.15 * t
                        - if upper { 0. } else { 3.85 };
                    let tone = (0.79 - 0.43 * t)
                        * (0.58 + 0.42 * c.max(0.))
                        * (1. - 0.94 * smooth(3., 21., lateral));
                    Sample::new(
                        vec3(lateral * width * sign, rise + height, z + depth),
                        vec3(0.79, 0.726, 0.63) * tone,
                    )
                });
            }
        }
        if upper {
            m.region("hm08_upper_teeth", &["head"]);
        } else {
            m.region("hm08_lower_teeth", &["jaw"]);
        }
    }
    shell(m, 34, 12, |a, v| {
        let (y, r) = ((v - 0.5) * (std::f32::consts::PI - 0.12)).sin_cos();
        let (s, c) = a.sin_cos();
        let x = 15.7 * width * r * s;
        let z = 54.7 + 18.1 * r * c;
        let groove = 1.45 * bell(x, 2.85) * smooth(47., 63., z);
        let color = vec3(0.44, 0.089, 0.115) * (0.39 + 0.27 * y + 0.092 * c - 0.06 * groove);
        Sample {
            p: vec3(x, 1589.25 + height + 5.82 * y - groove, z + depth),
            color,
            jaw: 0.70,
        }
    });
    m.region("hm08_tongue", &["head", "jaw"]);
    m.zone = zone;
    m.slot = slot;
}

pub(super) fn animate(out: &mut Output<'_>, channel: usize) {
    if !matches!(channel, 3 | 22) {
        return;
    }
    for (name, follow) in [("hm08_lower_teeth", 0.74), ("hm08_tongue", 0.73)] {
        let Some(rows) = region(out.mesh, name) else {
            continue;
        };
        for i in rows {
            let v = out.mesh.p[i];
            let n = out.mesh.n[i];
            if channel == 3 {
                let p = v + jaw(v * 1000., follow) * 0.001;
                out.row(i, p, Quat::from_rotation_x(0.225 * follow) * n);
            } else if name == "hm08_tongue" {
                let tip = |v: Vec3| {
                    let k = smooth(0.048, 0.073, v.z) * bell(v.x, 0.012);
                    v + vec3(-0.16 * v.x, 0.00438, 0.00429) * k
                };
                let t = n.any_orthonormal_vector();
                let derivative = |a: Vec3| tip(v + a * 0.0001) - tip(v - a * 0.0001);
                let normal = derivative(t).cross(derivative(n.cross(t))).normalize_or(n);
                out.row(i, tip(v), normal);
            }
        }
    }
}
