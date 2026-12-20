//! Layered cross-collar robes. Coordinates here are given on the canonical
//! bind body. All cloth vertices share the human bone palette.
use super::{look::Look, smooth, Mesh, Profile};
use glam::{vec3, Vec3};
use std::f32::consts::{PI, TAU};

struct Cut {
    look: Look,
    main: Vec3,
    facing: Vec3,
    gold: Vec3,
    silk: Vec3,
}

#[derive(Clone, Copy)]
struct Sample {
    v: Vec3,
    color: Vec3,
    u: f32,
    t: f32,
}
impl Sample {
    fn new(v: Vec3, color: Vec3, u: f32, t: f32) -> Self {
        Self { v, color, u, t }
    }
}

fn weight(m: &mut Mesh, i: u32, v: Vec3, arm: f32) {
    if arm != 0. {
        let (clav, upper, fore, hand) = if arm > 0. {
            (
                "left_clavicle",
                "left_upper_arm",
                "left_forearm",
                "left_hand",
            )
        } else {
            (
                "right_clavicle",
                "right_upper_arm",
                "right_forearm",
                "right_hand",
            )
        };
        let x = v.x.abs();
        let blend = smooth(0.134, 0.226, x);
        let elbow = smooth(0.415, 0.53, x);
        let wrist = smooth(0.655, 0.774, x);
        m.weights(
            i,
            &[
                (clav, 1. - blend),
                (upper, blend * (1. - elbow)),
                (fore, elbow * (1. - wrist)),
                (hand, wrist),
            ],
        );
    } else {
        let y = v.y;
        let thigh = if v.x > 0. {
            "left_thigh"
        } else {
            "right_thigh"
        };
        let leg = (1. - smooth(0.49, 0.905, y)) * smooth(0., 0.146, v.x.abs()) * 0.30;
        let spine = smooth(0.93, 1.13, y);
        let chest = smooth(1.09, 1.285, y);
        let collar = smooth(1.395, 1.498, y) * smooth(0.11, 0.19, v.x.abs());
        let clad = if v.x > 0. {
            "left_clavicle"
        } else {
            "right_clavicle"
        };
        m.weights(
            i,
            &[
                (thigh, leg),
                ("pelvis", 1. - spine - leg),
                ("spine", spine * (1. - chest)),
                ("chest", chest - collar),
                (clad, collar),
            ],
        );
    }
}

// The first sample coordinate runs around the garment and the second goes
// up the centre line. Smooth the normal through the duplicated atlas seam.
fn sheet(
    m: &mut Mesh,
    nx: usize,
    ny: usize,
    looped: bool,
    arm: f32,
    at: impl Fn(f32, f32) -> Sample,
) {
    let start = m.p.len();
    let stride = nx + 1;
    for j in 0..=ny {
        for i in 0..=nx {
            let s = at(i as f32 / nx as f32, j as f32 / ny as f32);
            let uv = [0.512 + 0.473 * s.u, 0.54 + 0.323 * s.t];
            let k = m.vertex(s.v, Vec3::Y, uv, s.color.to_array());
            weight(m, k, s.v, arm);
            if i * j != 0 {
                let a = k - stride as u32 - 1;
                m.quad(a, a + 1, k, k - 1, false);
            }
        }
    }
    for j in 0..=ny {
        for i in 0..=nx {
            let at = |x: usize, y: usize| m.p[start + y * stride + x];
            let l = if looped && i == 0 {
                nx - 1
            } else {
                i.saturating_sub(1)
            };
            let r = if looped && i == nx {
                1
            } else {
                (i + 1).min(nx)
            };
            let dx = at(r, j) - at(l, j);
            let dy = at(i, (j + 1).min(ny)) - at(i, j.saturating_sub(1));
            m.n[start + j * stride + i] = dx.cross(dy).normalize_or(Vec3::Z);
        }
    }
}
fn surface(c: &Cut, a: f32, y: f32) -> Vec3 {
    let b = c.look.build();
    let (sn, cs) = a.sin_cos();
    let rows = [
        [0.07, 0.334 - 0.035 * b, 0.257, 0.228],
        [0.27, 0.30 - 0.03 * b, 0.23, 0.20],
        [0.64, 0.237 - 0.015 * b, 0.192, 0.16],
        [0.89, 0.179 + 0.004 * b, 0.155, 0.143],
        [1.03, 0.149 + 0.025 * b, 0.157, 0.112],
        [1.105, 0.138 + 0.031 * b, 0.153, 0.093],
        [1.19, 0.15 + 0.03 * b, 0.169, 0.088],
        [1.31, 0.18 + 0.026 * b, 0.17 - 0.01 * b, 0.101],
        [1.4, 0.20 + 0.021 * b, 0.129, 0.109],
        [1.454, 0.195 + 0.017 * b, 0.098, 0.087],
        [1.486, 0.115 + 0.019 * b, 0.073, 0.083],
        [1.517, 0.061 + 0.011 * b, 0.062, 0.071],
    ];
    let row = rows.partition_point(|v| v[0] < y).clamp(1, rows.len() - 1);
    let (l, h) = (rows[row - 1], rows[row]);
    let u = ((y - l[0]) / (h[0] - l[0])).clamp(0., 1.);
    let v = |k: usize| l[k] + (h[k] - l[k]) * u;
    let pleats = (1. - smooth(0.72, 1.105, y))
        * ((a * 18. + 0.85 * y).cos() * 0.012
            + (a * 29. - 1.3 * y).sin() * 0.005
            + (a * 9. + 1.8 * y).cos() * 0.011);
    let gathers =
        smooth(1.086, 1.16, y) * (1. - smooth(1.33, 1.48, y)) * (18. * a - 6. * y).sin() * 0.003;
    let dz = v(if cs > 0. { 2 } else { 3 });
    vec3(
        sn * (v(1) + pleats + gathers),
        y,
        cs * (dz + pleats + gathers),
    )
}
fn angle(u: f32) -> f32 {
    if u == 1. {
        -PI
    } else {
        (u - 0.5) * TAU
    }
}
fn body(m: &mut Mesh, c: &Cut) {
    sheet(m, 112, 78, true, 0., |u, t| {
        let a = angle(u);
        let y = 0.112 + (1.514 - 0.112) * t;
        let mut v = surface(c, a, y);
        let low = 1. - smooth(0.15, 0.83, y);
        v.y += low * (0.008 * (a * 5.).sin() + 0.009 * (13. * a).sin() + 0.02 * a.cos());
        let mut rgb = c.main * (0.84 + 0.16 * t);
        if y < 1.06 && a.abs() < 0.47 {
            rgb = c.facing * (0.83 + 0.17 * t);
        }
        if y < 0.152 {
            rgb = c.facing;
        }
        if y > 1.236 && a.abs() < (y - 1.236) * 2.86 {
            rgb = c.silk;
        }
        Sample::new(v, rgb, u, t)
    });
    // Two flared sleeves taper from a rounded shoulder to a bound cuff.
    for side in [-1., 1.] {
        sheet(m, 42, 38, true, side, |u, t| {
            let a = angle(u);
            let (s, z) = a.sin_cos();
            let x = 0.117 + t * 0.593;
            let roll = smooth(0., 0.20, t);
            let b = c.look.build();
            let w = (0.071 + 0.01 * b + 0.015 * (t * PI).sin() - 0.007 * t) * (0.79 + 0.21 * roll);
            let fall = 0.046 + 0.11 * (1. - b);
            let drape = fall * smooth(0.1, 0.73, t) * (1. - smooth(0.79, 0.99, t));
            let r = w + 0.0045 * (a * 8. + 3. * t).sin() + 0.003 * (t * 53. + s * 3.).sin();
            let y = 1.448 - side * s * (r + drape * 0.50) - 0.50 * drape - 0.014 * t;
            let mut v = c.look.skeleton(vec3(side * x, y, r * z + 0.005));
            v.y -= 0.022 * (1. - roll);
            let rgb = if t > 0.87 { c.facing } else { c.main };
            Sample::new(v, rgb, u, t)
        });
    }
}
pub(super) fn dress(m: &mut Mesh, p: Profile) {
    let Some(look) = p.look else { return };
    let w = p.wardrobe;
    let c = Cut {
        look,
        main: w.top_color.unwrap_or([0.06, 0.155, 0.18]).into(),
        facing: w.yoke_color.unwrap_or([0.026, 0.061, 0.076]).into(),
        gold: w.accent_color.unwrap_or([0.78, 0.49, 0.15]).into(),
        silk: vec3(0.88, 0.806, 0.674),
    };
    body(m, &c);
    m.chart_start = m.p.len();
    m.region(
        "garment_robe",
        &[
            "pelvis",
            "spine",
            "chest",
            "left_upper_arm",
            "right_upper_arm",
            "left_forearm",
            "right_forearm",
            "left_hand",
            "right_hand",
            "left_clavicle",
            "right_clavicle",
            "left_thigh",
            "right_thigh",
        ],
    );
}
pub(super) fn brocade(n: usize, albedo: &mut [u8], normal: &mut [u8], orm: &mut [u8]) {
    // Aligned silk twill, woven rather than drawn in screen space.
    for y in n * 53 / 100..n * 87 / 100 {
        for x in n / 2..n {
            let k = (y * n + x) * 4;
            let u = x as f32 / n as f32;
            let v = y as f32 / n as f32;
            let grain = (u * 950. + v * 420.).sin() * (v * 1240. - u * 520.).sin();
            let sheen = 0.5 + 0.5 * (u * 111. + (v * 43.).sin()).cos();
            albedo[k..k + 3].fill((238. + 8. * grain + 8. * sheen) as u8);
            normal[k] = (128. + grain * 10.) as u8;
            orm[k + 1] = (226. - 25. * sheen) as u8;
        }
    }
}
