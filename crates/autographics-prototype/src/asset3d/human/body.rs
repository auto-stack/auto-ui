//! Cut the sleeve sockets out of the torso before growing the two arms.
//! Trouser legs share a saddle across the crotch. Chart boundaries duplicate
//! positions and weights exactly; no post-hoc proximity welding for binding.
use super::*;
type Rgb = [f32; 3];
const DARK: Rgb = [0.017, 0.026, 0.043];
const PANTS: Rgb = [0.038, 0.064, 0.10];
const RUBBER: Rgb = [0.013, 0.019, 0.027];
const TAPE: Rgb = [0.83, 0.77, 0.60];
const BRASS: Rgb = [0.98, 0.49, 0.072];
const TRIM: Rgb = [0.065, 0.103, 0.142];
const ZIP: Rgb = [0.16, 0.20, 0.22];
pub(super) fn tint(v: Rgb, t: f32) -> Rgb {
    v.map(|x| (x * t).min(1.))
}

fn p(x: f32, y: f32, z: f32) -> Vec3 {
    vec3(x, y, z) * 0.001
}
fn phase(j: usize, n: usize) -> f32 {
    TAU * (j % n) as f32 / n as f32
}

// [height, lateral radius, depth, centre Z] in authoring millimetres.
// The jacket hem, waist, clavicle and neck each have dedicated support rings.
const TORSO: &[[i32; 4]] = &[
    [888, 171, 111, -14],
    [932, 174, 117, -10],
    [969, 168, 111, -8],
    [977, 172, 114, -8],
    [985, 173, 115, -8],
    [1008, 166, 109, -6],
    [1020, 174, 115, -5],
    [1025, 175, 116, -4],
    [1045, 176, 117, -4],
    [1054, 169, 115, -3],
    [1086, 156, 107, -3],
    [1138, 149, 104, -2],
    [1170, 152, 108, -1],
    [1228, 168, 116, 0],
    [1285, 184, 126, 3],
    [1325, 189, 129, 3],
    [1352, 191, 126, 2],
    [1378, 196, 121, 0],
    [1415, 200, 115, -1],
    [1457, 201, 103, -3],
    [1490, 182, 89, -6],
    [1506, 136, 78, -10],
    [1514, 87, 72, -11],
    [1521, 68, 64, -11],
    [1530, 58, 57, -12],
    [1556, 53, 53, -13],
    [1593, 52, 57, -12],
    [1623, 47, 52, -10],
    [1654, 34, 39, -5],
];
const SOCKET: usize = 16;
pub(super) const N: usize = 48;

// The same opening is cut through every layer, even on a subdivided pattern.
pub(super) fn armhole(k: usize, j: usize, steps: usize) -> bool {
    let col = j % (N * steps / 2);
    k > SOCKET * steps && k <= (SOCKET + 4) * steps && col > 8 * steps && col <= 16 * steps
}

#[derive(Clone, Copy)]
struct Design {
    jacket: Rgb,
    yoke: Rgb,
    band: Rgb,
    top: Top,
    pants: Pants,
    shoes: Shoes,
    cloth: Rgb,
    shoe: Rgb,
    shoe_trim: Rgb,
    accent: Rgb,
    cargo_slots: bool,
    skin: Rgb,
}
impl Design {
    fn new(profile: Profile) -> Self {
        let w = profile.wardrobe;
        let (preset, pants) = match profile.outfit {
            Outfit::Field => (Top::Field, Pants::Cargo),
            Outfit::Transit => (Top::Transit, Pants::Work),
        };
        let palette = |style| match style {
            Top::Field => ([0.026, 0.232, 0.24], [0.015, 0.09, 0.12], BRASS),
            Top::Transit => ([0.70, 0.135, 0.045], [0.37, 0.049, 0.023], TAPE),
            Top::Parka => (
                [0.78, 0.317, 0.039],
                [0.035, 0.075, 0.11],
                [0.89, 0.80, 0.56],
            ),
        };
        let top = w.top.unwrap_or(preset);
        let shoes = w.shoes.unwrap_or(Shoes::Boots);
        let (jacket, yoke, band) = palette(top);
        let (_, shoe_trim, accent) = palette(preset);
        Self {
            top,
            pants: w.pants.unwrap_or(pants),
            shoes,
            jacket: w.top_color.unwrap_or(jacket),
            yoke: w.yoke_color.unwrap_or(yoke),
            band: w.accent_color.unwrap_or(band),
            cloth: w.pants_color.unwrap_or(PANTS),
            shoe: w
                .shoes_color
                .unwrap_or(if shoes == Shoes::Trail { TRIM } else { DARK }),
            shoe_trim: w.shoes_color.map_or(shoe_trim, |c| tint(c, 0.65)),
            accent: w.accent_color.unwrap_or(accent),
            cargo_slots: pants == Pants::Cargo,
            skin: profile.face.skin,
        }
    }
    fn torso(self, y: f32, angle: f32) -> Rgb {
        let c = match y as i32 {
            ..=969 => self.cloth,
            977..=1008 => DARK,
            1020..=1025 => self.yoke,
            1045..=1054 => tint(self.jacket, 0.76),
            1352..=1378 => self.yoke,
            1415..=1514 => {
                if self.top != Top::Transit {
                    self.yoke
                } else {
                    self.jacket
                }
            }
            1521.. => tint(self.skin, 0.83),
            _ => self.jacket,
        };
        tint(c, 0.93 + 0.07 * (angle * 6.).cos())
    }
}
fn trunk(k: usize, j: usize) -> Vec3 {
    let [y, rx, rz, z] = TORSO[k].map(|v| v as f32);
    let (s, c) = phase(j, N).sin_cos();
    let spread = if (9..=16).contains(&k) {
        (s * 3. + k as f32 * 2.19).cos() * 1.9
    } else {
        0.
    };
    p(s * (rx + spread), y, z + c * (rz + spread))
}
fn body_weight(m: &mut Mesh, i: u32, v: Vec3) {
    let y = v.y;
    let u = smooth(0.989, 1.137, y);
    let w = smooth(1.14, 1.31, y);
    let n = smooth(1.455, 1.568, y) * (1. - smooth(0.072, 0.155, v.x.abs()));
    let skull = smooth(1.57, 1.65, y);
    let shoulder = smooth(0.1, 0.19, v.x.abs()) * smooth(1.277, 1.444, y);
    let side = if v.x >= 0. { "left" } else { "right" };
    m.weights(
        i,
        &[
            ("pelvis", 1. - u),
            ("spine", u - w),
            ("chest", w * (1. - n) * (1. - shoulder)),
            ("neck", n - skull),
            ("head", skull),
            (&format!("{side}_clavicle"), shoulder * 0.82),
            (&format!("{side}_upper_arm"), shoulder * 0.18),
        ],
    );
}
pub(super) fn grid(m: &mut Mesh, base: u32, k: usize, j: usize, n: usize, flip: bool) {
    if k == 0 || j == 0 {
        return;
    }
    let d = base + (k * (n + 1) + j) as u32;
    let b = d - n as u32 - 1;
    m.quad(b - 1, b, d, d - 1, flip);
}

pub(super) fn build(m: &mut Mesh, profile: Profile) {
    let d = Design::new(profile);
    for k in 0..TORSO.len() {
        for j in 0..=N {
            let v = trunk(k, j);
            let y = TORSO[k][0] as f32;
            let i = m.vertex(
                v,
                Vec3::ZERO,
                [j as f32 / N as f32, k as f32 / (TORSO.len() - 1) as f32],
                d.torso(y, phase(j, N)),
            );
            body_weight(m, i, v);
            if !armhole(k, j, 1) {
                grid(m, 0, k, j, N, false);
            }
        }
    }
    m.chart();
    for (side, s) in [("left", 1.), ("right", -1.)] {
        leg(m, d, side, s);
    }
    for (side, s) in [("left", 1.), ("right", -1.)] {
        arm(m, d, side, s);
    }
    // Match shading at split UV seams and at the sleeve/pelvis junctions.
    smooth_normals(m, 0, 0);
    m.region(
        "tailored_shell",
        &[
            "pelvis",
            "spine",
            "chest",
            "neck",
            "left_thigh",
            "right_thigh",
            "left_shin",
            "right_shin",
            "left_upper_arm",
            "right_upper_arm",
            "left_forearm",
            "right_forearm",
        ],
    );
    m.zone(3);
    details(m, d);
}

fn leg(m: &mut Mesh, d: Design, side: &str, s: f32) {
    let thigh = format!("{side}_thigh");
    let shin = format!("{side}_shin");
    let support = format!("{side}_knee_support");
    let foot = format!("{side}_foot");
    let base = m.p.len() as u32;
    // height, offset along Z, half width and depth
    let rows = [
        [0, 0, 0, 0],
        [842, -7, 88, 101],
        [801, -10, 87, 99],
        [760, -8, 85, 96],
        [708, -3, 81, 91],
        [643, 7, 75, 82],
        [593, 16, 69, 74],
        [555, 23, 63, 66],
        [534, 27, 62, 65],
        [519, 29, 61, 66],
        [505, 30, 62, 67],
        [492, 29, 61, 65],
        [475, 24, 60, 63],
        [462, 19, 60, 62],
        [445, 13, 61, 63],
        [404, 2, 65, 68],
        [362, -10, 65, 72],
        [315, -20, 58, 66],
        [260, -24, 52, 58],
        [218, -25, 51, 58],
        [211, -25, 55, 63],
        [188, -25, 54, 61],
        [177, -25, 47, 56],
        [142, -24, 46, 49],
        [120, -23, 44, 46],
    ];
    for (k, r) in rows.iter().enumerate() {
        let [y, z, rx, rz] = r.map(|x| x as f32);
        for j in 0..=32 {
            let l = j % 32;
            let a = phase(l, 32) - TAU / 8.;
            let (sin, cos) = a.sin_cos();
            let v = if k > 0 {
                let ripple = if y > 210. {
                    1.6 * (6. * a - k as f32 * 1.2).cos()
                } else {
                    0.
                };
                let ease = if d.pants == Pants::Straight {
                    9. * smooth(125., 222., y) * (1. - smooth(460., 730., y))
                } else {
                    0.
                };
                p(
                    s * (93. + (rx + ripple + ease) * sin),
                    y,
                    z + (rz + ripple + ease) * cos,
                )
            } else if l <= 24 {
                trunk(0, if s > 0. { l } else { N - l })
            } else {
                let f = (l - 24) as f32 / 8.;
                p(0., 888. - 46. * (f * TAU * 0.5).sin(), -125. + 222. * f)
            };
            let c = match k {
                8..=12 if d.pants != Pants::Straight => tint(TRIM, 0.83),
                20..=22 if d.pants == Pants::Straight => tint(d.cloth, 0.81),
                20..=22 => DARK,
                23.. => RUBBER,
                _ => d.cloth,
            };
            let i = m.vertex(
                v,
                Vec3::ZERO,
                [j as f32 / 32., k as f32 / (rows.len() - 1) as f32],
                tint(c, 1. + 0.15 * sin),
            );
            let hip = smooth(0.69, 0.888, v.y);
            let knee = smooth(0.444, 0.572, v.y);
            let bend = 0.88 * (1. - (knee * 2. - 1.).abs());
            let ankle = 1. - smooth(0.09, 0.20, v.y);
            m.weights(
                i,
                &[
                    ("pelvis", hip),
                    (&thigh, (knee - hip) * (1. - bend)),
                    (&support, bend),
                    (&shin, (1. - knee) * (1. - bend) * (1. - ankle)),
                    (&foot, ankle),
                ],
            );
            if k == 0 {
                m.weights(i, &[("pelvis", 1.)]);
            }
            grid(m, base, k, j, 32, s > 0.);
        }
    }
    m.chart();
}

fn arm(m: &mut Mesh, d: Design, side: &str, s: f32) {
    let arm = format!("{side}_upper_arm");
    let elbow = format!("{side}_elbow_support");
    let fore = format!("{side}_forearm");
    let roll = format!("{side}_forearm_twist");
    let palm = format!("{side}_hand");
    let base = m.p.len() as u32;
    let rows = [
        [0, 0, 0],
        [216, 78, 79],
        [235, 80, 78],
        [256, 79, 76],
        [272, 76, 73],
        [288, 71, 70],
        [303, 68, 68],
        [313, 68, 67],
        [320, 67, 67],
        [345, 66, 66],
        [376, 63, 64],
        [413, 56, 59],
        [442, 52, 55],
        [462, 51, 53],
        [477, 52, 54],
        [491, 51, 54],
        [509, 51, 56],
        [537, 53, 58],
        [571, 51, 56],
        [602, 45, 53],
        [642, 42, 49],
        [683, 38, 46],
        [696, 42, 47],
        [705, 41, 46],
        [711, 39, 44],
        [725, 37, 44],
        [748, 35, 42],
        [751, 31, 39],
        [750, 22, 31],
        [740, 19, 27],
    ];
    for (k, r) in rows.iter().enumerate() {
        let [x, ry, rz] = r.map(|x| x as f32);
        for j in 0..=24 {
            let l = j % 24;
            let angle = phase(l, 24) - TAU / 6.;
            let (sin, cos) = angle.sin_cos();
            let v = if k == 0 {
                let (row, h) = match l {
                    0..=8 => (0, 8 + l),
                    9..=12 => (l - 8, 16),
                    13..=20 => (4, 28 - l),
                    _ => (24 - l, 8),
                };
                trunk(SOCKET + row, if s > 0. { h } else { N - h })
            } else {
                let y = 1456.
                    - if k == 1 {
                        15.
                    } else if k == 2 {
                        4.
                    } else {
                        0.
                    };
                p(s * x, y - ry * cos, -rz * sin)
            };
            let c = match k {
                0..=3 => d.yoke,
                6..=7 => d.band,
                13..=15 => tint(d.jacket, 0.77),
                22..=23 => d.yoke,
                24.. => DARK,
                _ => d.jacket,
            };
            let i = m.vertex(
                v,
                Vec3::ZERO,
                [j as f32 / 24., k as f32 / (rows.len() - 1) as f32],
                c,
            );
            if k == 0 {
                body_weight(m, i, v)
            } else {
                let shoulder = 1. - smooth(0.155, 0.27, v.x.abs());
                let flex = smooth(0.382, 0.572, v.x.abs());
                let half = 0.77 * (1. - (flex * 2. - 1.).powi(2));
                let twist = smooth(0.51, 0.686, v.x.abs());
                let wrist = smooth(0.69, 0.747, v.x.abs());
                m.weights(
                    i,
                    &[
                        (&format!("{side}_clavicle"), shoulder),
                        (&arm, (1. - flex) * (1. - half) * (1. - shoulder)),
                        (&elbow, half),
                        (&fore, flex * (1. - half) * (1. - twist)),
                        (&roll, twist * (1. - wrist)),
                        (&palm, wrist),
                    ],
                );
            }
            grid(m, base, k, j, 24, s < 0.);
        }
    }
    m.chart();
}

pub(super) fn smooth_normals(m: &mut Mesh, start: usize, first_index: usize) {
    let key = |p: Vec3| (p * 1e6).round().as_ivec3().to_array();
    let mut normals = BTreeMap::<[i32; 3], Vec3>::new();
    for tri in m.idx[first_index..].chunks_exact(3) {
        let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| m.p[i as usize]);
        let n = (b - a).cross(c - a).normalize_or_zero();
        for v in [a, b, c] {
            *normals.entry(key(v)).or_default() += n;
        }
    }
    for i in start..m.p.len() {
        m.n[i] = normals
            .get(&key(m.p[i]))
            .copied()
            .and_then(|v| v.try_normalize())
            .unwrap_or(Vec3::Y);
    }
}

// Surface of a rounded rectangular panel. Independent islands keep hard trim
// from leaking across fabric UV seams.
fn panel(m: &mut Mesh, c: Vec3, r: Vec3, color: Rgb, tilt: f32) {
    let start = m.p.len() as u32;
    let rot = glam::Quat::from_rotation_y(tilt);
    let power = |x: f32| x.signum() * x.abs().powf(0.32);
    let index = m.idx.len();
    for k in 0..=8 {
        let v = k as f32 / 8.;
        let (y, w) = ((v - 0.5) * TAU / 2.).sin_cos();
        for j in 0..=20 {
            let (sn, cs) = phase(j, 20).sin_cos();
            let q = if k == 0 {
                Vec3::NEG_Y
            } else if k == 8 {
                Vec3::Y
            } else {
                vec3(power(sn) * power(w), power(y), power(cs) * power(w))
            };
            m.vertex(c + rot * (q * r), Vec3::ZERO, [j as f32 / 20., v], color);
            let a = start + (k * 21 + j) as u32;
            if k < 8 && j < 20 {
                if k > 0 {
                    m.tri(a, a + 1, a + 22);
                }
                if k < 7 {
                    m.tri(a, a + 22, a + 21);
                }
            }
        }
    }
    smooth_normals(m, start as usize, index);
    m.chart();
}
// Project flat pattern pieces onto the frontmost rest triangle of the jacket.
// Preserve the authored thickness and transfer its four-weight skin. The same
// surface map is evaluated on the base topology for all body dimensions.
fn fit_panel(m: &mut Mesh, first: usize, first_index: usize) {
    let mut surface = Vec::new();
    for tri in m.idx[..first_index].chunks_exact(3) {
        if tri.iter().any(|&i| i as usize >= (SOCKET + 1) * (N + 1)) {
            break;
        }
        let ids = [tri[0], tri[1], tri[2]].map(|i| i as usize);
        let [a, b, c] = ids.map(|i| m.p[i]);
        if a.y.max(b.y).max(c.y) < 1.199 || a.z.max(b.z).max(c.z) < 0. {
            continue;
        }
        let det = (b - a).cross(c - a).z;
        if det > 1e-10 {
            surface.push((ids, a, b, c, det));
        }
    }
    for i in first..m.p.len() {
        let v = m.p[i];
        let mut hit = None;
        let mut depth = -1.;
        for &(ids, a, b, c, det) in &surface {
            let u = (v - a).cross(c - a).z / det;
            let w = (b - a).cross(v - a).z / det;
            if u.min(w) < -1e-5 || u + w > 1.00001 {
                continue;
            }
            let z = a.z + (b.z - a.z) * u + (c.z - a.z) * w;
            if z > depth {
                depth = z;
                hit = Some((ids, [1. - u - w, u, w]));
            }
        }
        if let Some((ids, bary)) = hit {
            m.p[i].z += depth;
            wardrobe::transfer(m, i, ids, bary);
        }
    }
    smooth_normals(m, first, first_index);
}

fn boot(m: &mut Mesh, d: Design, s: f32, side: &str, fitted: bool) {
    boot_last(m, d, s, side, fitted, None);
}

fn boot_last(m: &mut Mesh, d: Design, s: f32, side: &str, fitted: bool, look: Option<bool>) {
    let foot = format!("{side}_foot");
    let shin = format!("{side}_shin");
    let at = m.p.len();
    let first = m.idx.len();
    // Boot last narrows around the heel and follows the instep.
    let trail = d.shoes == Shoes::Trail;
    let casual = look == Some(false);
    let robe = look == Some(true);
    let rows = if casual {
        [
            [0, 35, 46, 116],
            [3, 35, 51, 122],
            [6, 35, 54, 125],
            [8, 35, 54, 126],
            [19, 35, 54, 126],
            [22, 35, 54, 125],
            [26, 36, 52, 122],
            [37, 36, 51, 117],
            [45, 38, 51, 112],
            [54, 32, 49, 102],
            [61, 16, 48, 91],
            [70, 5, 47, 81],
            [79, -2, 47, 75],
            [92, -10, 47, 67],
            [103, -15, 48, 60],
            [114, -18, 46, 54],
        ]
    } else if robe {
        [
            [0, 35, 47, 120],
            [3, 35, 50, 124],
            [7, 35, 52, 126],
            [10, 35, 52, 126],
            [14, 35, 52, 126],
            [17, 35, 52, 126],
            [24, 36, 51, 125],
            [37, 38, 51, 117],
            [50, 39, 50, 108],
            [64, 19, 49, 91],
            [82, 0, 48, 77],
            [98, -10, 48, 67],
            [120, -16, 52, 65],
            [143, -19, 62, 72],
            [166, -20, 66, 75],
            [185, -21, 66, 74],
        ]
    } else if trail {
        [
            [0, 37, 49, 122],
            [4, 37, 56, 128],
            [8, 37, 58, 130],
            [12, 37, 60, 133],
            [24, 37, 59, 131],
            [29, 37, 55, 129],
            [33, 37, 54, 128],
            [42, 41, 54, 122],
            [56, 36, 53, 111],
            [68, 21, 52, 95],
            [84, 0, 50, 76],
            [104, -11, 49, 61],
            [115, -18, 52, 58],
            [126, -20, 54, 60],
            [133, -21, 54, 59],
            [139, -22, 48, 54],
        ]
    } else {
        [
            [0, 35, 51, 127],
            [5, 35, 57, 132],
            [14, 35, 59, 135],
            [20, 35, 59, 135],
            [24, 35, 58, 134],
            [27, 35, 56, 133],
            [38, 38, 57, 129],
            [52, 39, 56, 125],
            [64, 32, 55, 114],
            [76, 15, 54, 94],
            [98, -8, 52, 68],
            [122, -18, 50, 60],
            [136, -22, 53, 62],
            [151, -22, 56, 64],
            [165, -22, 56, 64],
            [170, -22, 50, 56],
        ]
    };
    for (k, row) in rows.iter().enumerate() {
        let [y, z, rx, rz] = row.map(|u| u as f32);
        for j in 0..=36 {
            let (a, b) = phase(j, 36).sin_cos();
            let q = |x: f32| x.signum() * x.abs().powf(if k < 10 { 0.72 } else { 0.94 });
            let mut pos = p(93. * s + q(a) * rx * (1. + 0.063 * b), y, z + q(b) * rz);
            if fitted {
                // HM08 ankles sit a few millimetres lateral to the
                // template pivot. Flare the shaft over the trouser cuff.
                let t = smooth(0.076, 0.132, pos.y);
                pos.x += t * (0.005 * s + 0.004 * a);
                pos.z += t * (0.004 + 0.003 * b);
            }
            if look.is_some() {
                // Rocker at the toe, with the heel and ball on the floor.
                let toe = smooth(0.108, 0.172, pos.z) * (1. - smooth(0.016, 0.072, pos.y));
                pos.y += toe * if robe { 0.013 } else { 0.006 };
            }
            let col = if casual {
                let ivory = [0.68, 0.636, 0.538];
                let panel = tint(d.shoe, 0.52);
                match k {
                    0..=2 => [0.075, 0.062, 0.046],
                    3..=5 => ivory,
                    6 => tint(ivory, 0.72),
                    9..=13 if b > 0.72 && b < 0.91 => tint(d.shoe, 0.44),
                    9..=13 if b > 0.91 => tint(d.shoe, 0.77),
                    7..=8 if b > 0.77 => panel,
                    7..=12 if b < -0.6 => panel,
                    7..=11 if (b + 0.11 * (k as f32 - 8.)).abs() < 0.15 => tint(ivory, 0.83),
                    14.. => panel,
                    _ => d.shoe,
                }
            } else if robe {
                match k {
                    0..=2 => [0.023, 0.021, 0.020],
                    3..=4 => [0.23, 0.18, 0.115],
                    5 | 14 => tint(d.shoe, 0.47),
                    6..=11 if b > 0.87 => tint(d.shoe, 0.68),
                    _ => d.shoe,
                }
            } else {
                match k {
                    0..=2 => RUBBER,
                    3..=4 if trail => tint(TAPE, 0.87),
                    3..=4 => tint(TRIM, 1.67),
                    5 => RUBBER,
                    6..=7 if trail && b > 0.63 => RUBBER,
                    6..=11 if trail && (b + 0.14 * (k as f32 - 9.)).abs() < 0.23 => d.accent,
                    6..=11 => d.shoe,
                    12 => d.shoe_trim,
                    13 => d.accent,
                    _ => RUBBER,
                }
            };
            let v = m.vertex(
                pos,
                Vec3::ZERO,
                [j as f32 / 36., k as f32 / (rows.len() - 1) as f32],
                col,
            );
            if fitted {
                let w = 0.9 * smooth(0.098, 0.146, pos.y);
                m.weights(v, &[(&foot, 1. - w), (&shin, w)]);
            }
            grid(m, at as u32, k, j, 36, false);
        }
    }
    smooth_normals(m, at, first);
    m.chart();
    let pole = m.vertex(p(93. * s, 0., 35.), Vec3::NEG_Y, [0.5; 2], RUBBER);
    for j in 0..36 {
        let (a, b) = phase(j, 36).sin_cos();
        let v = m.p[at + j];
        let i = m.vertex(v, Vec3::NEG_Y, [0.5 + 0.48 * a, 0.5 + 0.48 * b], RUBBER);
        if j > 0 {
            m.tri(pole, i, i - 1);
        }
    }
    m.tri(pole, pole + 1, pole + 36);
    m.chart();
    let laces = if trail {
        [(68., 112.), (76., 93.), (84., 73.), (94., 60.)]
    } else {
        [(69., 116.), (80., 98.), (91., 78.), (102., 60.)]
    };
    for (k, (y, z)) in laces.into_iter().enumerate() {
        if robe {
            break;
        }
        if casual {
            // Follow the actual instep rings. Each crossing has an under
            // and an over strand with the ends tucked into the eyestays.
            for strand in 0..2 {
                let direction = if strand == 0 { 1. } else { -1. };
                let mut path = [(Vec3::ZERO, Vec3::ZERO); 13];
                for (i, point) in path.iter_mut().enumerate() {
                    let t = i as f32 / 6. - 1.;
                    let col = 36. + 2.92 * t;
                    let row = 9.53 + k as f32 * 0.99 + 0.472 * direction * t;
                    let sample = |values: &[Vec3]| {
                        let ring = |r: usize| {
                            let l = at + 37 * r + col as usize % 36;
                            values[l].lerp(values[l + 1], col.fract())
                        };
                        ring(row as usize).lerp(ring(row as usize + 1), row.fract())
                    };
                    let n = sample(&m.n).normalize_or(Vec3::Y);
                    let over = strand as f32 * (1. - smooth(0., 0.62, t.abs()));
                    let lift = 0.0016 + over * 0.003 - 0.004 * smooth(0.76, 1., t.abs());
                    *point = (sample(&m.p) + n * lift, n);
                }
                let start = m.p.len() as u32;
                for (i, &(center, n)) in path.iter().enumerate() {
                    let tangent = path[(i + 1).min(12)].0 - path[i.saturating_sub(1)].0;
                    let across = tangent.cross(n).normalize_or(Vec3::Z);
                    let fade = if i == 0 || i == 12 { 0.46 } else { 1. };
                    for j in 0..=6 {
                        let (a, b) = phase(j, 6).sin_cos();
                        let pos = center + n * (b * 0.00145) + across * (a * 0.00255);
                        let normal = (n * b + across * (a * 0.57)).normalize_or(n);
                        let uv = [i as f32 / 12., (j as f32 / 6. + strand as f32) * 0.5];
                        let id = m.vertex(pos, normal, uv, tint([0.63, 0.59, 0.52], fade));
                        m.weights(id, &[(&foot, 1.)]);
                        grid(m, start, i, j, 6, false);
                    }
                }
            }
            m.chart();
            continue;
        }
        panel(
            m,
            p(93. * s, y, z),
            p(32., 3., 4.),
            if trail { TAPE } else { ZIP },
            0.,
        );
    }
    if fitted {
        // Roll the top edge inward. Close the visible gap between the
        // boot and a narrow ankle, while allowing the shin to flex.
        let a = m.p.len();
        let index = m.idx.len();
        let last = at + (rows.len() - 1) * 37;
        for (k, (inset, rise)) in [(0., 0.), (2., 2.), (8., 3.), (16., 1.), (29., -9.)]
            .into_iter()
            .enumerate()
        {
            for j in 0..=36 {
                let (sin, cos) = phase(j, 36).sin_cos();
                let pos = m.p[last + j] + p(-inset * sin, rise, -inset * cos);
                let v = m.vertex(
                    pos,
                    Vec3::ZERO,
                    [j as f32 / 36., k as f32 / 4.],
                    if k == 1 { d.shoe_trim } else { RUBBER },
                );
                let w = 0.9 * smooth(0.098, 0.146, pos.y);
                m.weights(v, &[(&foot, 1. - w), (&shin, w)]);
                grid(m, a as u32, k, j, 36, false);
            }
        }
        smooth_normals(m, a, index);
        m.region(&format!("{side}_boot"), &[&foot, &shin]);
    } else {
        m.region(&format!("{side}_boot"), &[&foot]);
    }
}

/// The editable HM08 cage stays untouched. The rendered boots and rolled
/// stand collar own their geometry, atlas islands and skin rows.
pub(super) fn base_accessories(m: &mut Mesh, profile: Profile) {
    m.zone(3);
    let mut d = Design::new(profile);
    let w = profile.wardrobe;
    d.yoke = w.yoke_color.unwrap_or([0.031, 0.051, 0.078]);
    d.accent = w.accent_color.unwrap_or([0.91, 0.41, 0.084]);
    d.shoe = w.shoes_color.unwrap_or([0.021, 0.026, 0.036]);
    d.shoe_trim = tint(d.yoke, 1.48);
    if let Some(look) = profile.look {
        d.shoe = if look.robe {
            [0.021, 0.023, 0.028]
        } else {
            w.shoes_color.unwrap_or(if d.shoes == Shoes::Trail {
                [0.28, 0.21, 0.155]
            } else {
                [0.066, 0.082, 0.10]
            })
        };
        d.shoe_trim = tint(d.shoe, 0.65);
    }
    for (s, side) in [(1., "left"), (-1., "right")] {
        boot_last(m, d, s, side, true, profile.look.map(|l| l.robe));
    }
    if let Some(look) = profile.look {
        if look.robe {
            return;
        }
        // A folded knit binding around a low round neckline. It runs
        // inside the shoulder of the jacket, following the lower neck.
        let top = w.top_color.unwrap_or([0.035, 0.17, 0.20]);
        let rib = Vec3::from(top).lerp(Vec3::from(d.yoke), 0.31).to_array();
        let rings = [
            [1474., 93., 88., -7., 18.],
            [1478., 92., 87., -7., 17.],
            [1483., 86., 83., -7., 17.],
            [1489., 80., 78., -7., 16.],
            [1492., 76., 76., -7., 16.],
            [1493., 72., 72., -7., 16.],
            [1491., 65., 67., -6., 15.],
            [1486., 56., 58., -5., 15.],
        ];
        let (first, index) = (m.p.len(), m.idx.len());
        for (k, [y, rx, rz, z, dip]) in rings.into_iter().enumerate() {
            for j in 0..=80 {
                let (sin, cos) = phase(j, 80).sin_cos();
                let pos = p(rx * sin, y - dip * cos, z + rz * cos);
                let shade = match k {
                    0 | 1 | 7 => 0.54,
                    4 | 5 => 1.13,
                    _ => 0.91,
                };
                let v = m.vertex(
                    pos,
                    Vec3::ZERO,
                    [j as f32 / 80., k as f32 / 7.],
                    tint(rib, shade),
                );
                let t = smooth(1.445, 1.506, pos.y);
                m.weights(v, &[("chest", 1. - t), ("neck", t)]);
                grid(m, first as u32, k, j, 80, false);
            }
        }
        smooth_normals(m, first, index);
        m.region("collar", &["neck", "chest"]);
        return;
    }

    // Height, X radius, Z radius, Z centre, dip towards the sternum.
    // A flared base blends into the shoulders. The inside return continues
    // until it intersects the neck under the rolled rim.
    let rings = [
        [1473., 103., 98., -14., 10.],
        [1480., 103., 96., -14., 10.],
        [1485., 98., 91., -13., 10.],
        [1494., 87., 84., -12., 9.],
        [1515., 78., 76., -11., 7.],
        [1522., 77., 75., -11., 7.],
        [1523., 77., 75., -11., 7.],
        [1526., 77., 75., -11., 7.],
        [1527., 77., 75., -11., 7.],
        [1532., 76., 74., -11., 7.],
        [1535., 73., 71., -11., 7.],
        [1536., 65., 66., -10., 7.],
        [1534., 60., 62., -9., 7.],
        [1526., 55., 57., -8., 7.],
        [1512., 44., 44., -6., 7.],
    ];
    let (first, index) = (m.p.len(), m.idx.len());
    const SIDES: usize = 96;
    for (k, [y, rx, rz, z, dip]) in rings.into_iter().enumerate() {
        for j in 0..=SIDES {
            let (sin, cos) = phase(j, SIDES).sin_cos();
            let pos = p(rx * sin, y - dip * cos, z + rz * cos);
            let col = match k {
                0..=1 => tint(d.yoke, 0.72),
                6..=7 => d.accent,
                10..=11 => tint(d.yoke, 1.52),
                12.. => tint(d.yoke, 0.40),
                _ => d.yoke,
            };
            let v = m.vertex(
                pos,
                Vec3::ZERO,
                [j as f32 / SIDES as f32, k as f32 / (rings.len() - 1) as f32],
                col,
            );
            let t = smooth(1.477, 1.526, pos.y);
            m.weights(v, &[("chest", 1. - t), ("neck", t)]);
            grid(m, first as u32, k, j, SIDES, false);
        }
    }
    smooth_normals(m, first, index);
    m.region("collar", &["neck", "chest"]);
}

fn details(m: &mut Mesh, d: Design) {
    for (s, side) in [(1., "left"), (-1., "right")] {
        boot(m, d, s, side, false);
        let shin = format!("{side}_shin");
        let thigh = format!("{side}_thigh");
        // Keep both shoe and jacket charts at their P1 locations, even when
        // omitting kneepads or fitting cargo pockets to the transit outfit.
        let next = m.slot + if d.cargo_slots { 7 } else { 4 };
        if d.pants == Pants::Straight {
            m.slot = next;
            continue;
        }
        // Front knee insert. Its colour and shape follow the same joint helpers
        // as the surrounding cloth, unlike the rigid panels on a technician.
        let from = m.p.len();
        panel(m, p(93. * s, 499., 89.), p(44., 62., 10.), TRIM, 0.);
        for y in [486., 500., 514.] {
            panel(m, p(93. * s, y, 99.), p(28., 1.7, 1.), DARK, 0.);
        }
        let knee = format!("{side}_knee_support");
        for j in from..m.p.len() {
            let t = smooth(0.451, 0.554, m.p[j].y);
            let half = 1. - (2. * t - 1.).abs();
            m.weights(
                j as u32,
                &[
                    (&thigh, t * (1. - half)),
                    (&knee, half),
                    (&shin, (1. - t) * (1. - half)),
                ],
            );
        }
        m.region(&format!("{side}_kneepad"), &[&shin, &knee, &thigh]);
        if d.pants == Pants::Cargo {
            if !d.cargo_slots {
                m.slot = if s > 0. { 240 } else { 243 };
            }
            panel(m, p(171. * s, 729., 6.), p(29., 77., 65.), TRIM, 0.);
            panel(m, p(177. * s, 778., 6.), p(30., 21., 68.), DARK, 0.);
            panel(m, p(207. * s, 758., 28.), p(4., 11., 9.), d.accent, 0.);
            m.region(&format!("{side}_cargo"), &[&thigh]);
        }
        m.slot = next;
    }
    if d.top == Top::Parka {
        wardrobe::parka(m, d.jacket, d.yoke, d.band);
        return;
    }
    // Zipper and narrow facing strips are lofted from the jacket sections.
    for (offset, width, col) in [(-7., 5., DARK), (7., 5., DARK), (0., 2.2, ZIP)] {
        let start = m.p.len() as u32;
        for k in 6..=23 {
            for j in 0..=1 {
                let pos = trunk(k, 0) + p(offset + width * (2. * j as f32 - 1.), 0., 2.);
                let idx = m.vertex(pos, Vec3::Z, [j as f32, (k - 6) as f32 / 17.], col);
                body_weight(m, idx, pos);
                grid(m, start, k - 6, j, 1, false);
            }
        }
        m.chart()
    }
    m.region("fastening", &["spine", "chest", "neck"]);
    for (s, label) in [(1., "left"), (-1., "right")] {
        let (first, first_index) = (m.p.len(), m.idx.len());
        let x = s * 91.;
        if d.top == Top::Field {
            panel(
                m,
                p(x, 1265., 6.),
                p(58., 53., 11.),
                tint(d.jacket, 0.72),
                0.,
            );
            panel(m, p(x, 1307., 11.), p(60., 16., 14.), d.yoke, 0.);
            m.oval(p(x + 6. * s, 1299., 25.), p(5., 5., 2.), ZIP, 10, 5);
        } else {
            panel(m, p(s * 96., 1309., 2.), p(62., 12., 9.), DARK, 0.);
            panel(m, p(s * 96., 1310., 11.), p(53., 4., 3.), TAPE, 0.);
        }
        fit_panel(m, first, first_index);
        m.region(&format!("{label}_breast"), &["chest"]);
    }
    panel(m, p(0., 1368., 132.), p(5., 19., 3.), d.band, 0.);
    panel(m, p(0., 1386., 129.), p(8., 7., 6.), ZIP, 0.);
    if d.top == Top::Field {
        panel(m, p(82., 1388., 114.), p(39., 12., 6.), DARK, 0.29);
        for k in 0..3 {
            panel(
                m,
                p(62. + k as f32 * 12., 1388., 127. - k as f32 * 4.),
                p(4., 6., 1.),
                TAPE,
                0.29,
            );
        }
    }
    m.region("chest_trim", &["chest"]);
    panel(m, p(0., 994., 108.), p(37., 16., 8.), ZIP, 0.);
    panel(m, p(0., 994., 116.), p(26., 10., 3.), DARK, 0.);
    panel(m, p(0., 994., 120.), p(7., 9., 2.), d.band, 0.);
    m.region("buckle", &["pelvis"]);
    let layers = if d.top == Top::Field {
        vec![
            [1496, 96, 87],
            [1527, 87, 78],
            [1538, 84, 76],
            [1539, 67, 62],
            [1520, 62, 59],
        ]
    } else {
        vec![
            [1501, 98, 91],
            [1520, 97, 89],
            [1534, 92, 85],
            [1537, 80, 75],
            [1532, 59, 58],
        ]
    };
    let at = m.p.len();
    let first = m.idx.len();
    for (k, row) in layers.iter().enumerate() {
        let [y, rx, rz] = row.map(|v| v as f32);
        for j in 0..=48 {
            let (sn, cs) = phase(j, 48).sin_cos();
            let pos = p(rx * sn, y - 12. * cs, -13. + rz * cs);
            m.vertex(
                pos,
                Vec3::ZERO,
                [j as f32 / 48., k as f32 / 4.],
                if k == 2 { d.jacket } else { DARK },
            );
            grid(m, at as u32, k, j, 48, false);
        }
    }
    smooth_normals(m, at, first);
    m.region("collar", &["neck"]);
}
