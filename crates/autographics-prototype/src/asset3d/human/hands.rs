//! Palm, webbing and five jointed digits share their boundary positions and
//! weights across UV seams. Dimensions below are millimetres from the wrist.

use super::Mesh;
use glam::{vec3, Mat3, Quat, Vec3};
use serde_json::{json, Value};
use std::f32::consts::TAU;

const WRIST: Vec3 = vec3(737., 1456., 0.);
const SIDES: [(&str, f32); 2] = [("left", 1.), ("right", -1.)];
const DIGITS: [&str; 5] = ["index", "middle", "ring", "little", "thumb"];
const THUMB: usize = 4;
const RADIUS: [f32; 5] = [9.8, 10., 9.4, 8.4, 11.7];
const ANCHORS: [[Vec3; 4]; 5] = [
    [
        vec3(88., 0., 31.),
        vec3(128., -1., 34.),
        vec3(152., -3., 36.),
        vec3(171., -6., 37.),
    ],
    [
        vec3(92., 1., 10.),
        vec3(136., 0., 11.),
        vec3(163., -2., 11.5),
        vec3(183., -6., 12.),
    ],
    [
        vec3(88., 0., -10.),
        vec3(128., -2., -11.5),
        vec3(153., -5., -13.),
        vec3(172., -9., -14.),
    ],
    [
        vec3(80., -2., -29.5),
        vec3(111., -5., -34.),
        vec3(130., -8., -36.),
        vec3(146., -12., -38.),
    ],
    [
        vec3(31., -7., 30.),
        vec3(65., -12., 61.),
        vec3(91., -16., 74.),
        vec3(111., -22., 81.),
    ],
];

fn mirror(p: Vec3, side: f32) -> Vec3 {
    vec3(p.x * side, p.y, p.z)
}

fn position(p: Vec3, side: f32) -> Vec3 {
    mirror(WRIST + p, side) * 0.001
}

fn name(side: &str, digit: usize, joint: usize) -> String {
    let labels = if digit == THUMB {
        ["metacarpal", "proximal", "distal", "tip"]
    } else {
        ["proximal", "intermediate", "distal", "tip"]
    };
    format!("{side}_{}_{}", DIGITS[digit], labels[joint])
}

pub(super) fn joints() -> Vec<(String, String, [f32; 3])> {
    let mut result = Vec::with_capacity(40);
    for (side, sign) in SIDES {
        for (d, anchors) in ANCHORS.iter().enumerate() {
            let mut parent = format!("{side}_hand");
            for (j, &p) in anchors.iter().enumerate() {
                let bone = name(side, d, j);
                result.push((bone.clone(), parent, position(p, sign).to_array()));
                parent = bone;
            }
        }
    }
    result
}

// Longitudinal axis, back of digit, radial direction.
fn frame(direction: Vec3, back: Vec3) -> Mat3 {
    let x = direction.normalize();
    let z = x.cross(back).normalize();
    Mat3::from_cols(x, z.cross(x), z)
}

const THUMB_BACK: Vec3 = vec3(0., 0.52, 0.85);

pub(super) fn grip() -> Vec<Value> {
    let mut tracks = Vec::with_capacity(30);
    for (side, sign) in SIDES {
        let mut track = |d, j, axis: Vec3, degrees: f32, delay: f32| {
            tracks.push(json!({
                "bone": name(side,d,j), "axis": axis.to_array(), "kind":"keyframes",
                "keys":[[0,0],[delay,0],[0.75,degrees],[1.25,degrees],[2.-delay,0],[2,0]]
            }));
        };
        // Each digit turns in its own slightly splayed plane. The little
        // finger starts first, with the thumb opposing the other fingers last.
        let curls = [
            [60., 81., 44.],
            [65., 84., 46.],
            [68., 83., 46.],
            [69., 80., 42.],
        ];
        for (d, angles) in curls.into_iter().enumerate() {
            let line = mirror(ANCHORS[d][3] - ANCHORS[d][0], sign);
            let axis = vec3(0.75 * line.z, 0., -line.x).normalize();
            for (j, angle) in angles.into_iter().enumerate() {
                track(d, j, axis, angle, 0.1 - 0.025 * d as f32 + 0.018 * j as f32);
            }
        }
        // Thumb opposition also rolls the pad toward the index finger.
        // Convert desired segment orientations into parent-relative deltas.
        let closed = [
            (vec3(16., -39., 16.), vec3(0., -0.18, 1.)),
            (vec3(18., -17., -11.), vec3(0., -0.65, 0.85)),
            (vec3(14., -2., -17.), vec3(0., -1., 0.38)),
        ];
        let mut parent = Quat::IDENTITY;
        for (j, (dir, back)) in closed.into_iter().enumerate() {
            let start = ANCHORS[THUMB][j + 1] - ANCHORS[THUMB][j];
            let rest = frame(mirror(start, sign), THUMB_BACK);
            let end = frame(mirror(dir, sign), back);
            let world = Quat::from_mat3(&(end * rest.transpose())).normalize();
            let local = parent.conjugate() * world;
            let (axis, radians) = (if local.w < 0. { -local } else { local }).to_axis_angle();
            track(THUMB, j, axis, radians.to_degrees(), 0.18 + 0.02 * j as f32);
            parent = world;
        }
    }
    tracks
}

// Slot 0 is the wrist. The next 15 slots are the three moving joints of
// each finger. Tips only locate the end effectors.
fn slot(d: usize, j: usize) -> usize {
    1 + 3 * d + j
}

#[derive(Clone, Copy)]
struct Point {
    p: Vec3,
    n: Vec3,
    rgb: Vec3,
    influences: [(usize, f32); 3],
}

impl Point {
    fn new(p: Vec3, rgb: Vec3, joint: usize) -> Self {
        Self {
            p,
            n: Vec3::ZERO,
            rgb,
            influences: [(joint, 1.), (0, 0.), (0, 0.)],
        }
    }

    fn blend(mut self, second: usize, t: f32) -> Self {
        self.influences[0].1 -= t;
        self.influences[1] = (second, t);
        self
    }
}

const N: usize = 16;
const WIDTH: usize = N * 4;

fn angle(i: usize) -> (f32, f32) {
    match i % N {
        0 => (0., 1.),
        4 => (1., 0.),
        8 => (0., -1.),
        12 => (-1., 0.),
        k => (TAU * k as f32 / N as f32).sin_cos(),
    }
}

// The dorsal and palmar arcs meet at a saddle between each pair of
// adjacent fingers. Both fingers inherit exactly the same web vertex.
fn knuckle(k: usize, skin: Vec3) -> Point {
    let edges = [
        vec3(85., 0., 42.),
        vec3(94., 1., 20.),
        vec3(94., 1., 0.),
        vec3(86., -1., -20.),
        vec3(78., -2., -39.),
    ];
    let u = k.min(WIDTH - k);
    let d = (u / 8).min(3);
    let j = u - d * 8;
    let (s, c) = angle(j);
    let top = k <= WIDTH / 2;
    let y = if top { 1.22 } else { -1.35 };
    let p = edges[d].lerp(edges[d + 1], (1. - c) * 0.5)
        + vec3(-7. * s, y * RADIUS[d] * s.powf(0.82), 0.);
    let mut v = Point::new(p, skin * if top { 1.02 } else { 0.94 }, 0);
    if j == 0 && d > 0 {
        v.influences = [(0, 0.32), (slot(d - 1, 0), 0.34), (slot(d, 0), 0.34)];
        v.rgb = skin * 0.87;
        v.n = Vec3::X;
    } else {
        v = v.blend(slot(d, 0), 0.5 - 0.24 * s);
    }
    v
}

fn palm(skin: Vec3) -> Vec<[Point; WIDTH]> {
    let mut rings = Vec::new();
    for (x, ry, rz) in [
        (-14., 24., 35.),
        (0., 26., 37.),
        (14., 22., 39.),
        (27., 21., 42.),
        (41., 20., 44.),
        (54., 18., 44.),
        (65., 16., 43.),
    ] {
        rings.push(std::array::from_fn(|k| {
            let (s, c) = (TAU * k as f32 / WIDTH as f32).sin_cos();
            let y = ry * s.signum() * s.abs().powf(0.68);
            let thenar = ((x - 8.) / 32.0_f32).clamp(0., 1.) * c.max(0.) * (-s).max(0.);
            let p = vec3(x, y - 6. * thenar, rz * c);
            Point::new(p, skin * (0.98 + 0.04 * s), 0)
        }));
    }
    let distal = std::array::from_fn(|k| knuckle(k, skin));
    rings.push(std::array::from_fn(|k| {
        let p = rings[6][k].p.lerp(distal[k].p, 0.55);
        Point::new(p, skin * 0.99, 0)
    }));
    rings.push(distal);
    rings
}

// Traverse the rim of a three by five cell opening on the radial side.
// Its lower edge sits farther under the palm to accommodate the thumb pad.
fn base(rings: &[[Point; WIDTH]], d: usize) -> [Point; N] {
    std::array::from_fn(|k| {
        if d < THUMB {
            let column = d * 8 + k.min(N - k);
            return rings.last().unwrap()[if k <= 8 {
                column
            } else {
                (WIDTH - column) % WIDTH
            }];
        }
        // Offset the seam to line up with the rolled thumb cross-section.
        let k = (k + 1) % N;
        let (row, column) = match k {
            0..=5 => (2, WIDTH - 4 + k),
            6..=8 => (k - 3, WIDTH + 1),
            9..=13 => (5, WIDTH + 9 - k),
            _ => (18 - k, WIDTH - 4),
        };
        rings[row][column % WIDTH]
    })
}

// Each profile row is (phalanx, fraction, radial scale). Extra loops at
// either side of the joint define the knuckles and palmar flexion creases.
const PROFILE: &[(usize, f32, f32)] = &[
    (0, 0.29, 1.),
    (0, 0.52, 0.97),
    (0, 0.77, 0.93),
    (0, 0.91, 0.97),
    (0, 1., 1.01),
    (1, 0.14, 0.96),
    (1, 0.32, 0.90),
    (1, 0.56, 0.87),
    (1, 0.79, 0.88),
    (1, 0.91, 0.91),
    (1, 1., 0.92),
    (2, 0.14, 0.87),
    (2, 0.24, 0.84),
    (2, 0.32, 0.85),
    (2, 0.51, 0.86),
    (2, 0.70, 0.83),
    (2, 0.79, 0.77),
    (2, 0.86, 0.69),
    (2, 0.93, 0.53),
    (2, 0.975, 0.34),
    (2, 0.995, 0.15),
];

fn digit(d: usize, start: [Point; N], skin: Vec3) -> Vec<[Point; N]> {
    let anchors = ANCHORS[d];
    let back = if d == THUMB { THUMB_BACK } else { Vec3::Y };
    let mut rings = vec![start];
    for &(j, t, scale) in PROFILE {
        // The opening of the first web extends halfway to the thumb MCP.
        if d == THUMB && j == 0 && t < 0.7 {
            continue;
        }
        let a = anchors[j];
        let b = anchors[j + 1];
        let center = a.lerp(b, t);
        let mut dir = (b - a).normalize();
        if j < 2 && t > 0.7 {
            dir = dir.lerp((anchors[j + 2] - b).normalize(), (t - 0.7) / 0.6);
        } else if j > 0 && t < 0.3 {
            dir = dir.lerp((a - anchors[j - 1]).normalize(), (0.3 - t) / 0.6);
        }
        let axes = frame(dir, back);
        let r = RADIUS[d] * scale;
        rings.push(std::array::from_fn(|k| {
            let (s, c) = angle(k);
            let pad = if s < 0. { 1.04 } else { 0.91 };
            let crease = if j != 2 && t == 1. { (-s).max(0.) } else { 0. };
            let mut y = s * pad * r * (1. - 0.095 * crease);
            let mut color = skin * (0.985 + 0.045 * s - 0.18 * crease);
            if j == 2 && s > 0. {
                // Inset nail bed and a short pale free edge on the same
                // surface as the fingertip. No coplanar overlay or open rim.
                let nail = ((t - 0.235 - 0.18 * c * c) / 0.075)
                    .min((0.87 - t - 0.14 * c * c) / 0.065)
                    .min((0.74 - c.abs()) * 4.)
                    .clamp(0., 1.);
                let tip = ((t - 0.70) / 0.10).clamp(0., 1.);
                let keratin = skin * vec3(0.82, 0.72, 0.70) + vec3(0.17, 0.098, 0.095);
                color = color.lerp(keratin.lerp(vec3(0.79, 0.66, 0.59), 0.45 * tip), nail);
                y += nail * (0.42 + 0.56 * c * c);
            }
            let p = center + axes.y_axis * y + axes.z_axis * (r * c);
            let point = Point::new(p, color, slot(d, j));
            if j < 2 && t > 0.72 {
                point.blend(slot(d, j + 1), 0.5 * (t - 0.72) / 0.28)
            } else if j > 0 && t < 0.28 {
                point.blend(slot(d, j - 1), 0.5 * (0.28 - t) / 0.28)
            } else {
                point
            }
        }));
    }
    if d == THUMB {
        // A broad thenar pad tapers into the opposing first metacarpal.
        let pad = std::array::from_fn(|k| {
            let bulge = angle(k + N - 2).1.max(0.);
            let p = start[k].p.lerp(rings[1][k].p, 0.43) + vec3(-1.8, 0., 2.4) * bulge;
            Point::new(p, skin, 0).blend(slot(THUMB, 0), 0.36)
        });
        rings.insert(1, pad);
    }
    rings
}

fn normals<const S: usize>(rings: &mut [[Point; S]]) {
    for i in 0..rings.len() {
        for k in 0..S {
            // Preserve boundary normals copied from the palm.
            if rings[i][k].n != Vec3::ZERO {
                continue;
            }
            let tangent =
                rings[(i + 1).min(rings.len() - 1)][k].p - rings[i.saturating_sub(1)][k].p;
            let around = rings[i][(k + 1) % S].p - rings[i][(k + S - 1) % S].p;
            rings[i][k].n = tangent.cross(around).normalize_or(Vec3::X);
        }
    }
}

struct Hand {
    sign: f32,
    names: Vec<String>,
}

impl Hand {
    fn emit(&self, mesh: &mut Mesh, v: Point, uv: [f32; 2]) -> u32 {
        let vertex = mesh.vertex(
            position(v.p, self.sign),
            mirror(v.n, self.sign),
            uv,
            v.rgb.to_array(),
        );
        let links = v.influences.map(|(i, w)| (self.names[i].as_str(), w));
        mesh.weights(vertex, &links);
        vertex
    }

    fn surface<const S: usize>(&self, mesh: &mut Mesh, rings: &[[Point; S]]) {
        let mut indices = vec![None; (S + 1) * rings.len()];
        for row in 0..rings.len() - 1 {
            for k in 0..S {
                if S == WIDTH && (2..5).contains(&row) && (k >= WIDTH - 4 || k == 0) {
                    continue;
                }
                let [a, b, c, d] =
                    [(row, k), (row + 1, k), (row + 1, k + 1), (row, k + 1)].map(|(i, j)| {
                        *indices[i * (S + 1) + j].get_or_insert_with(|| {
                            let uv = [j as f32 / S as f32, i as f32 / (rings.len() - 1) as f32];
                            self.emit(mesh, rings[i][j % S], uv)
                        })
                    });
                mesh.quad(a, b, c, d, self.sign < 0.);
            }
        }
        mesh.chart();
    }

    fn cap<const S: usize>(&self, mesh: &mut Mesh, ring: &[Point; S], center: Point, wrist: bool) {
        let pole = self.emit(mesh, center, [0.5; 2]);
        let rim: [u32; S] = std::array::from_fn(|k| {
            let (s, c) = (TAU * k as f32 / S as f32).sin_cos();
            let mut v = ring[k];
            if wrist {
                v.n = center.n;
            }
            self.emit(mesh, v, [0.5 + 0.5 * c, 0.5 + 0.5 * s])
        });
        for k in 0..S {
            let (a, b) = (rim[k], rim[(k + 1) % S]);
            if wrist == (self.sign > 0.) {
                mesh.tri(pole, a, b);
            } else {
                mesh.tri(pole, b, a);
            }
        }
        mesh.chart();
    }
}

pub(super) fn build(mesh: &mut Mesh, skin: [f32; 3]) -> Result<(), String> {
    let skin = Vec3::from_array(skin);
    if !skin.is_finite() || skin.min_element() < 0. {
        return Err("invalid hand skin color".into());
    }
    let mut hand_rings = palm(skin);
    normals(&mut hand_rings);
    let fingers: Vec<_> = (0..DIGITS.len())
        .map(|d| {
            let mut rings = digit(d, base(&hand_rings, d), skin);
            normals(&mut rings);
            rings
        })
        .collect();
    for (side, sign) in SIDES {
        let mut names = vec![format!("{side}_hand")];
        for d in 0..DIGITS.len() {
            names.extend((0..3).map(|j| name(side, d, j)));
        }
        let hand = Hand { sign, names };
        hand.surface(mesh, &hand_rings);
        let mut wrist = Point::new(vec3(-14., 0., 0.), skin, 0);
        wrist.n = Vec3::NEG_X;
        hand.cap(mesh, &hand_rings[0], wrist, true);
        for (d, rings) in fingers.iter().enumerate() {
            hand.surface(mesh, rings);
            let mut tip = Point::new(ANCHORS[d][3], skin, slot(d, 2));
            tip.n = (tip.p - ANCHORS[d][2]).normalize();
            hand.cap(mesh, rings.last().unwrap(), tip, false);
        }
        mesh.region(&format!("{side}_palm_and_digits"), &[&hand.names[0]]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asset3d::rig::Rig;
    use std::collections::BTreeMap;

    fn setup() -> (Mesh, Rig) {
        let mut all = SIDES
            .map(|(side, sign)| {
                (
                    format!("{side}_hand"),
                    String::new(),
                    position(Vec3::ZERO, sign).to_array(),
                )
            })
            .to_vec();
        all.extend(joints());
        let mut mesh = Mesh::new(&all);
        mesh.zone(2);
        build(&mut mesh, [0.48, 0.27, 0.17]).unwrap();
        let mut offsets = BTreeMap::new();
        let mut bones = vec![];
        for (bone, parent, point) in all {
            let p = Vec3::from_array(point);
            let mut v = json!({"name":bone,"offset":point});
            if !parent.is_empty() {
                let local: Vec3 = p - offsets[&parent];
                v["parent"] = json!(parent);
                v["offset"] = json!(local.to_array());
            }
            offsets.insert(bone, p);
            bones.push(v);
        }
        let rig: Rig = serde_json::from_value(json!({
            "bones":bones,"clips":{"grip":{"duration":2,"tracks":grip()}}
        }))
        .unwrap();
        rig.validate().unwrap();
        (mesh, rig)
    }

    #[test]
    fn closed_surfaces_and_continuous_skin_across_uv_seams() {
        let (mesh, rig) = setup();
        assert_eq!(mesh.regions.len(), 2);
        assert!(mesh.p.len() < 6000);
        let mut unique = BTreeMap::new();
        let mut canonical = Vec::new();
        let mut primary = vec![0usize; rig.bone_count()];
        for (i, p) in mesh.p.iter().enumerate() {
            assert!(p.is_finite() && mesh.n[i].is_normalized());
            let row = &mesh.skin.rows[i];
            assert!((row.weights.iter().sum::<f32>() - 1.).abs() < 1e-5);
            let first = *unique
                .entry(p.to_array().map(|v| if v == 0. { 0 } else { v.to_bits() }))
                .or_insert(i);
            canonical.push(first);
            assert_eq!(row.joints, mesh.skin.rows[first].joints);
            assert_eq!(row.weights, mesh.skin.rows[first].weights);
            if row.weights[0] > 0.8 {
                primary[row.joints[0] as usize] += 1;
            }
        }
        for (bone, _, _) in joints() {
            let count = primary[rig.bone_index(&bone).unwrap()];
            assert_eq!(count == 0, bone.ends_with("_tip"), "{bone}");
        }
        let mut edges = BTreeMap::new();
        for tri in mesh.idx.chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| canonical[i as usize]);
            let area = (mesh.p[b] - mesh.p[a]).cross(mesh.p[c] - mesh.p[a]);
            assert!(area.length_squared() > 0.);
            for (u, v) in [(a, b), (b, c), (c, a)] {
                let (count, balance) = edges.entry((u.min(v), u.max(v))).or_insert((0, 0));
                *count += 1;
                *balance += if u < v { 1 } else { -1 };
            }
        }
        assert!(edges.values().all(|&pair| pair == (2, 0)));
    }

    #[test]
    fn grip_holds_and_opposes_the_thumb_on_both_sides() {
        let (_, rig) = setup();
        let tips = |t: f32, side: &str| {
            let p = rig.sample("grip", t).unwrap();
            let at = |n: &str| p[rig.bone_index(n).unwrap()].w_axis.truncate();
            let wrist = at(&format!("{side}_hand"));
            std::array::from_fn::<_, 5, _>(|d| at(&name(side, d, 3)) - wrist)
        };
        let open = tips(0., "left");
        let closed = tips(0.75, "left");
        assert_eq!(open, tips(2., "left"));
        assert_eq!(closed, tips(1.25, "left"));
        let right = tips(1., "right");
        for d in 0..5 {
            assert!(closed[d].abs_diff_eq(mirror(right[d], -1.), 1e-5));
            assert!(closed[d].y < -0.025);
            if d < THUMB {
                assert!(open[d].x - closed[d].x > 0.075);
            }
        }
        assert!(open[THUMB].z - closed[THUMB].z > 0.05);
        assert!(closed[THUMB].distance(closed[0]) < 0.04);
    }
}
