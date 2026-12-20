//! Adult head in the 1.8 m rest pose. Local sculpt dimensions are millimetres.
//! The face, orbital recesses, nose, cheek pads and jaw share one surface.

use super::{expression::FacialPose, Mesh, Profile};
use glam::{vec3, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hair {
    #[default]
    Sweep,
    Crop,
    Shaved,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Face {
    /// Relative cranial width, mandibular width and nasal projection.
    pub width: f32,
    pub jaw: f32,
    pub nose: f32,
    /// Pupil spacing in metres.
    pub eye_spacing: f32,
    pub skin: [f32; 3],
    pub iris: [f32; 3],
    pub hair: Hair,
    pub hair_color: [f32; 3],
    pub smile: f32,
    pub brow: f32,
    pub blink: f32,
}

impl Default for Face {
    fn default() -> Self {
        Self {
            width: 1.,
            jaw: 1.,
            nose: 1.,
            eye_spacing: 0.064,
            skin: [0.64, 0.325, 0.214],
            iris: [0.085, 0.255, 0.205],
            hair: Hair::Sweep,
            hair_color: [0.055, 0.026, 0.018],
            smile: 0.2,
            brow: 0.,
            blink: 0.,
        }
    }
}

impl Face {
    pub fn validate(self) -> Result<(), String> {
        for (name, value, lo, hi) in [
            ("width", self.width, 0.9, 1.12),
            ("jaw", self.jaw, 0.75, 1.25),
            ("nose", self.nose, 0.65, 1.35),
            ("eye_spacing", self.eye_spacing, 0.056, 0.071),
            ("smile", self.smile, -1., 1.),
            ("brow", self.brow, -1., 1.),
            ("blink", self.blink, 0., 1.),
        ] {
            if !(lo..=hi).contains(&value) {
                return Err(format!("face.{name} must be in {lo}..={hi}"));
            }
        }
        for (name, color) in [
            ("skin", self.skin),
            ("iris", self.iris),
            ("hair_color", self.hair_color),
        ] {
            if !color.iter().all(|v| (0.0..=1.0).contains(v)) {
                return Err(format!("face.{name} needs linear RGB in 0..=1"));
            }
        }
        Ok(())
    }

    pub(super) fn eye(self, side: f32) -> Vec3 {
        vec3(side * self.eye_spacing * 500., 1672., EYE_Z)
    }
}

pub(super) fn joints(face: Face) -> Vec<(String, String, [f32; 3])> {
    [
        ("jaw", vec3(0., 1627., 5.)),
        ("left_eye", face.eye(1.)),
        ("right_eye", face.eye(-1.)),
    ]
    .into_iter()
    .map(|(name, p)| (name.into(), "head".into(), (p / 1000.).to_array()))
    .collect()
}

pub(super) fn build(mesh: &mut Mesh, face: Face) -> Result<(), String> {
    face.validate()?;
    face.sculpt(mesh);
    face.lips(mesh);
    for side in [-1., 1.] {
        face.lids(mesh, side, true);
        face.ear(mesh, side);
    }
    face.haircut(mesh);
    mesh.region("face_skin", &["head", "jaw"]);
    for (name, side) in [("left_eye", 1.), ("right_eye", -1.)] {
        face.eyeball(mesh, side);
        mesh.region(name, &[name]);
    }
    Ok(())
}

/// The sculpt, lid strips, eyelashes and brows must sample the same eye.
pub(super) fn eye_pose(mut face: Face, side: f32, pose: FacialPose) -> Face {
    let wink = if side > 0. {
        pose.blink_left
    } else {
        pose.blink_right
    };
    face.blink += (1. - face.blink) * wink.max(0.61 * pose.squint);
    face.brow -= (1. + face.brow) * pose.brow_down;
    face
}

pub(super) fn build_profile(
    mesh: &mut Mesh,
    profile: Profile,
    pose: FacialPose,
) -> Result<(), String> {
    let face = profile.face;
    if profile.portrait.is_none() && profile.groom.is_none() && profile.complexion.is_none() {
        return build(mesh, face);
    }
    face.validate()?;
    if let Some(portrait) = profile.portrait {
        portrait.sculpt(mesh, face, pose)?;
    } else {
        face.sculpt(mesh);
        face.lips(mesh);
    }
    for side in [-1., 1.] {
        eye_pose(face, side, pose).lids(mesh, side, profile.groom.is_none());
        face.ear(mesh, side);
    }
    if let Some(config) = profile.groom {
        super::groom::build(mesh, face, config, pose)?;
    } else {
        face.haircut(mesh);
    }
    mesh.region("face_skin", &["head", "jaw"]);
    for (name, side) in [("left_eye", 1.), ("right_eye", -1.)] {
        if profile.complexion.is_some() {
            super::complexion::eye(mesh, face, side);
        } else {
            face.eyeball(mesh, side);
        }
        mesh.region(name, &[name]);
    }
    Ok(())
}

pub(super) fn ramp(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
pub(super) fn bell(d: f32, width: f32) -> f32 {
    (-(d / width).powi(2)).exp()
}
fn rgb(c: Vec3) -> [f32; 3] {
    c.clamp(Vec3::ZERO, Vec3::ONE).to_array()
}

#[derive(Clone, Copy, Default)]
pub(super) struct Sample {
    pub(super) p: Vec3,
    pub(super) color: Vec3,
    pub(super) jaw: f32,
}
impl Sample {
    pub(super) fn new(p: Vec3, color: Vec3) -> Self {
        Self { p, color, jaw: 0. }
    }
    pub(super) fn add(self, mesh: &mut Mesh, n: Vec3, uv: [f32; 2]) -> u32 {
        let id = mesh.vertex(self.p / 1000., n, uv, rgb(self.color));
        if self.jaw > 0. {
            mesh.weights(id, &[("head", 1. - self.jaw), ("jaw", self.jaw)]);
        }
        id
    }
}

// Closed rings around u and a non-periodic profile along v. Keep a copied UV
// seam with identical positions and central-difference normals on both sides.
pub(super) fn shell(mesh: &mut Mesh, n: usize, steps: usize, sample: impl Fn(f32, f32) -> Sample) {
    shell_cut(
        mesh,
        n,
        steps,
        true,
        |_, _, a, t| sample(a, t),
        |_, _| false,
    );
}

/// A slit removes quads (indexed at their upper-right vertex). Its two
/// borders use one-sided normals so the lips do not shade across the gap.
pub(super) fn shell_cut(
    mesh: &mut Mesh,
    n: usize,
    steps: usize,
    cap_start: bool,
    sample: impl Fn(usize, usize, f32, f32) -> Sample,
    slit: impl Fn(usize, usize) -> bool,
) {
    let mut rings = Vec::with_capacity((steps + 1) * n);
    for j in 0..=steps {
        for i in 0..n {
            rings.push(sample(
                i,
                j,
                TAU * i as f32 / n as f32,
                j as f32 / steps as f32,
            ));
        }
    }
    let get = |i: usize, j: usize| rings[j * n + i % n];
    for j in 0..=steps {
        for i in 0..=n {
            let du = get(i + 1, j).p - get(i + n - 1, j).p;
            let above = if slit(i, j + 1) {
                j
            } else {
                (j + 1).min(steps)
            };
            let below = if slit(i, j) { j } else { j.saturating_sub(1) };
            let dv = get(i, above).p - get(i, below).p;
            let normal = du.cross(dv).normalize();
            let id = get(i, j).add(mesh, normal, [i as f32 / n as f32, j as f32 / steps as f32]);
            if i > 0 && j > 0 && !slit(i, j) {
                let b = id - (n as u32 + 1);
                mesh.tri(b - 1, b, id);
                mesh.tri(b - 1, id, id - 1);
            }
        }
    }
    mesh.chart();
    for j in [0, steps] {
        if j == 0 && !cap_start {
            continue;
        }
        let mut mid = Sample::default();
        for i in 0..n {
            let s = get(i, j);
            mid.p += s.p / n as f32;
            mid.color += s.color / n as f32;
            mid.jaw += s.jaw / n as f32;
        }
        let dir = if j == 0 { -1. } else { 1. };
        let normal = (0..n)
            .map(|i| (get(i, j).p - mid.p).cross(get(i + 1, j).p - mid.p))
            .sum::<Vec3>()
            .normalize()
            * dir;
        let hub = mid.add(mesh, normal, [0.5; 2]);
        for i in 0..n {
            let (s, c) = (TAU * i as f32 / n as f32).sin_cos();
            get(i, j).add(mesh, normal, [0.5 + 0.5 * c, 0.5 + 0.5 * s]);
            let a = hub + 1 + i as u32;
            let b = hub + 1 + ((i + 1) % n) as u32;
            if j == 0 {
                mesh.tri(hub, b, a)
            } else {
                mesh.tri(hub, a, b)
            }
        }
        mesh.chart();
    }
}

// Elliptical ridges along increasing X. Re-evaluate the underlying surface for
// each row so changing the face parameters does not detach brows or lips.
pub(super) fn ridge(mesh: &mut Mesh, n: usize, f: impl Fn(f32, f32, f32) -> Sample) {
    shell(mesh, 10, n, |a, v| f(2. * v - 1., a.cos(), a.sin()));
}

// Height, half width, forehead/chin depth, back of skull. Catmull-Rom between
// stations, with finite end sections for the submental and crown caps.
const PROFILE: &[[f32; 4]] = &[
    [1542., 4., 64., 56.],
    [1545., 18., 77., 40.],
    [1554., 33., 86., 18.],
    [1569., 46., 88., -4.],
    [1581., 53., 87., -20.],
    [1598., 60., 89., -34.],
    [1617., 66., 89., -55.],
    [1637., 72., 88., -79.],
    [1654., 75., 89., -96.],
    [1672., 75., 88., -102.],
    [1695., 74., 91., -107.],
    [1718., 74., 87., -106.],
    [1744., 68., 77., -96.],
    [1765., 55., 57., -81.],
    [1780., 37., 33., -58.],
    [1788., 19., 12., -36.],
    [1790., 5., -6., -17.],
];

impl Face {
    pub(super) fn section(self, y: f32) -> Vec3 {
        let k = PROFILE
            .partition_point(|p| p[0] < y)
            .clamp(1, PROFILE.len() - 1);
        let get = |i: usize| {
            let [_, x, f, b] = PROFILE[i.min(PROFILE.len() - 1)];
            vec3(x, f, b)
        };
        let (a, b, c, d) = (get(k.saturating_sub(2)), get(k - 1), get(k), get(k + 1));
        let t = ((y - PROFILE[k - 1][0]) / (PROFILE[k][0] - PROFILE[k - 1][0])).clamp(0., 1.);
        let mut p = b + 0.5
            * t
            * ((c - a) + t * ((2. * a - 5. * b + 4. * c - d) + t * (3. * (b - c) + d - a)));
        p.x *= self.width * (1. + (self.jaw - 1.) * (1. - ramp(1576., 1652., y)) * 0.78);
        p
    }

    pub(super) fn lid(self, q: f32) -> (f32, f32) {
        let centre = 1672.3 + 1.38 * q - 2.4 * self.blink;
        let half = 4.8 * (1. - self.blink) * (1. - q * q).max(0.).powf(0.80);
        (centre, half)
    }

    pub(super) fn depth(self, y: f32, x: f32, c: f32, profile: Vec3) -> f32 {
        let front = c * (1. + 0.255 * (1. - c * c) * c.max(0.));
        let base = (profile.y + profile.z + (profile.y - profile.z) * front) * 0.5;
        if c <= 0. {
            return base;
        }
        let d = x.abs();
        let dx = d - self.eye_spacing * 500.;
        let g = |cx: f32, cy: f32, sx: f32, sy: f32| bell(d - cx, sx) * bell(y - cy, sy);
        let mut z = base
            + 5.8 * g(40., 1648. + self.smile * 5., 23., 19.)
            + 2.7 * g(32., 1691. + self.brow * 3., 23., 13.)
            - 1.1 * g(49., 1611., 15., 22.)
            + 3.2 * g(0., 1599., 31., 20.)
            - 0.9 * g(0., 1583., 18., 6.)
            + 0.75 * g(4., 1613., 2.7, 8.)
            - 1.22 * g(22. + (1611. - y) * 0.43, 1610., 4.5, 11.);
        // A smooth lower bound keeps skin outside the globe beyond the slit.
        // Ease back into the actual cheek instead of a raised spherical rim.
        if dx.abs() < 26. && (y - 1672.).abs() < 26. {
            let (mid, h) = self.lid(dx / LID);
            let r2 = dx * dx + (y - 1672.).powi(2);
            let eye = EYE_Z + (EYE * EYE - r2).max(16.).sqrt();
            let rim = (y - mid).abs() - h + (dx.abs() - LID).max(0.) * 1.48;
            let minimum = eye + 0.82;
            let cheek = z.max(minimum) + (4. - (z - minimum).abs()).max(0.).powi(2) / 16.;
            let lid = eye + (rim * 0.52).clamp(-2.2, 0.55) + self.blink.powi(8) * 1.25;
            let target = lid + (cheek - lid) * ramp(0., 10., rim);
            z += (target - z) * (1. - ramp(20., 26., r2.sqrt()));
        }
        let nose = 7.6 * g(0., 1657., 9.4, 33.)
            + 16. * g(0., 1636., 10., 10.5)
            + 7.5 * g(11.5, 1631., 5.6, 6.)
            + 2.8 * g(0., 1626., 3.8, 5.);
        base + (z - base + self.nose * nose) * ramp(0., 0.48, c)
    }

    pub(super) fn front(self, x: f32, y: f32) -> f32 {
        let p = self.section(y);
        self.depth(y, x, (1. - (x / p.x).powi(2)).max(0.).sqrt(), p)
    }

    fn mouth_line(self, q: f32) -> f32 {
        1598. + (2.1 + 9. * self.smile) * q * q - 0.38 * bell(q, 0.21)
    }

    pub(super) fn chart_y(v: f32) -> f32 {
        // Allocate most of the rings around mobile features.
        let zones = [
            (0., 1542.),
            (13., 1582.),
            (34., 1620.),
            (51., 1655.),
            (77., 1688.),
            (93., 1744.),
            (104., 1790.),
        ];
        let row = 104. * v;
        let k = zones
            .partition_point(|&(i, _)| i < row)
            .clamp(1, zones.len() - 1);
        let ((a, b), (c, d)) = (zones[k - 1], zones[k]);
        b + (d - b) * (row - a) / (c - a)
    }
    fn sculpt(self, mesh: &mut Mesh) {
        let skin = Vec3::from_array(self.skin);
        shell(mesh, 160, 104, |angle, v| {
            let y = Self::chart_y(v);
            let angle = angle - PI;
            let (s, c) = (angle - 0.62 * angle.sin()).sin_cos();
            let profile = self.section(y);
            let x = profile.x * s;
            let z = self.depth(y, x, c, profile);
            let dx = x.abs() - 500. * self.eye_spacing;
            let blush = bell(x.abs() - 40., 23.) * bell(y - 1646., 18.);
            let socket = bell(dx, 20.) * bell(y - 1674., 12.);
            let under = bell(x, 18.) * bell(y - 1626., 4.5) + bell(x, 18.) * bell(y - 1582., 4.);
            let philtrum = bell(x.abs() - 8., 3.2) * bell(y - 1627., 2.1);
            let mask = ramp(0., 0.6, c);
            let color = skin
                * (1. - 0.105 * socket * mask - 0.16 * under * mask - 0.42 * philtrum * mask)
                * (Vec3::ONE + vec3(0.07, -0.14, -0.13) * blush * mask);
            let jaw = (1. - ramp(1582., 1609., y)) * ramp(-24., 64., z);
            Sample {
                p: vec3(x, y, z),
                color,
                jaw,
            }
        });
    }
}

pub(super) const EYE: f32 = 20.0;
pub(super) const EYE_Z: f32 = 65.0;
pub(super) const LID: f32 = 13.5;

impl Face {
    // The iris is a curved annulus just above the sclera. Its dark outer rim,
    // radial fibres, pupil and two highlights rotate with the eye joint.
    fn eyeball(self, mesh: &mut Mesh, side: f32) {
        let eye = self.eye(side);
        let on_globe =
            |x: f32, y: f32, d: f32| eye + vec3(x, y, (EYE * EYE - x * x - y * y).sqrt() + d);
        mesh.oval(
            eye / 1000.,
            Vec3::splat(EYE / 1000.),
            [0.60, 0.626, 0.575],
            36,
            22,
        );
        let ink = vec3(0.005, 0.006, 0.009);
        let iris = Vec3::from_array(self.iris);
        let radii = [6.7, 6.22, 5.94, 5.4, 4.25, 3.57, 3.15, 2.94, 0.73];
        shell(mesh, 44, 8, |a, v| {
            let i = (v * 8.).round() as usize;
            let r = radii[i];
            let (s, c) = a.sin_cos();
            let streak = 0.95 + 0.19 * (17. * a).cos() + 0.10 * (11. * a + v).sin();
            let tint = match i {
                0 | 1 => iris * 0.17 + ink,
                2..=4 => iris * streak * (0.88 - 0.52 * s),
                5 | 6 => iris * streak * 0.74 + vec3(0.059, 0.029, 0.007),
                _ => ink,
            };
            Sample::new(on_globe(c * r - side * 0.4, s * r + 0.65, 0.24), tint)
        });
        for (x, y, r) in [(-2.25, 2.95, 1.15), (2.7, -1.35, 0.51)] {
            mesh.oval(
                on_globe(x, y, 0.36) / 1000.,
                vec3(r, r, 0.50) / 1000.,
                [1., 1., 0.99],
                12,
                7,
            );
        }
    }

    fn lids(self, mesh: &mut Mesh, side: f32, brow: bool) {
        let eye = self.eye(side);
        let skin = Vec3::from_array(self.skin);
        let hair = Vec3::from_array(self.hair_color);
        for sign in [-1., 1.] {
            ridge(mesh, 32, |q, c, s| {
                let x = eye.x + LID * q;
                let (mid, h) = self.lid(q * side);
                let t = 0.11 + (1. - q * q).sqrt();
                let y = mid + sign * (h + t) + 1.12 * t * c;
                let z = self.front(x, y) + t * (0.62 * s - 0.31);
                Sample::new(vec3(x, y, z), skin * vec3(0.97, 0.86, 0.84))
            });
        }
        // Arc of lashes and a shallower crease follow the upper lid.
        for crease in [false, true] {
            ridge(mesh, 32, |q, c, s| {
                let t = q * side;
                let (mid, h) = self.lid(t);
                let w = (1. - t * t).sqrt() + 0.10;
                let x = eye.x + LID * q;
                let (lift, r, d, color) = if crease {
                    (3.6 * w, 0.35 * w, 0.27 * w, skin * vec3(0.76, 0.61, 0.59))
                } else {
                    (0., (0.56 + 0.20 * t) * w, 0.88 * w, hair * 0.62)
                };
                let y = mid + h + lift + r * c;
                let z = self.front(x, y) + d * (s + 0.27);
                Sample::new(vec3(x, y, z), color)
            });
        }
        if !brow {
            return;
        }
        // A broad medial brow and finer arch taper towards the temple.
        for fine in [false, true] {
            ridge(mesh, 28, |q, c, s| {
                let t = q * side;
                let x = eye.x + 19.5 * q;
                let w = 0.10 + (1. - t * t).powf(0.48) * (1. - 0.46 * t);
                let y = 1687.3 + 3.45 * (1. - (t - 0.34).powi(2)) - 2.7 * t
                    + 0.8 * side
                    + 4.7 * self.brow * (1. - 0.46 * t)
                    + w * if fine { 1.44 + 0.42 * c } else { 1.75 * c };
                let z = self.front(x, y) + w * (0.04 + 0.68 * s);
                let color = if fine { hair * 1.75 } else { hair * 1.12 };
                Sample::new(vec3(x, y, z), color)
            });
        }
    }

    fn lips(self, mesh: &mut Mesh) {
        let skin = Vec3::from_array(self.skin);
        for band in [-1, 0, 1] {
            ridge(mesh, 40, |q, c, s| {
                let taper = 0.055 + (1. - q * q).powf(0.66);
                let x = q * (24.8 + 2.25 * self.smile) * self.width.sqrt();
                let seam = self.mouth_line(q);
                let bow = 1.05 * bell(q.abs() - 0.24, 0.16);
                let (y, depth, tint, jaw) = match band {
                    -1 => (
                        seam + 2.98 * taper * (c - 1.),
                        1.85 * s - 0.66 + 0.50 * c,
                        vec3(1.01, 0.68, 0.68).lerp(Vec3::ONE, 0.47 * (1. - c)),
                        0.73 - 0.18 * c,
                    ),
                    0 => (
                        seam + 0.57 * taper * c,
                        0.73 + 0.60 * s,
                        vec3(0.245, 0.135, 0.122),
                        0.46 - 0.14 * c,
                    ),
                    _ => (
                        seam + (1.90 + 0.5 * bow) * taper * (1. + c),
                        1.57 * s - 0.57 - 0.49 * c,
                        vec3(0.84, 0.51, 0.50).lerp(Vec3::ONE, 0.47 * (1. + c)),
                        0.24 - 0.10 * c,
                    ),
                };
                let z = self.front(x, y) + depth * taper;
                Sample {
                    p: vec3(x, y, z),
                    color: skin * tint,
                    jaw,
                }
            });
        }
        // The alae belong to the continuous surface. Only the narrow dark
        // nostril margins are separate to keep their silhouette at this LOD.
        for side in [-1., 1.] {
            ridge(mesh, 14, |q, c, s| {
                let x = 8.4 * side + q * 3.85;
                let t = 0.12 + (1. - q * q).sqrt();
                let y = 1627.1 + 0.54 * q * side + 1.01 * t * c - 0.88 * q * q;
                let z = self.front(x, y) + (0.20 + 0.66 * s) * t;
                Sample::new(vec3(x, y, z), skin * vec3(0.205, 0.120, 0.128))
            });
        }
    }

    fn ear(self, mesh: &mut Mesh, side: f32) {
        let skin = Vec3::from_array(self.skin);
        let origin = vec3(side * 72. * self.width, 1648., -1.);
        let horizontal = vec3(0.54, 0., -side * 0.84);
        let axis = horizontal.cross(Vec3::Y);
        // Back, helix, antihelix and concha, in one continuous spiral profile.
        let rings = [
            (0.19, -6., 0.84),
            (0.82, -4., 0.82),
            (1., 0., 0.96),
            (0.98, 3., 1.02),
            (0.85, 6., 1.),
            (0.72, 4., 0.77),
            (0.62, 1., 0.54),
            (0.50, 3.2, 0.98),
            (0.31, 1.8, 0.62),
            (0.13, 0.3, 0.45),
        ];
        shell(mesh, 32, 9, |a, t| {
            let (r, z, tone) = rings[(9. * t).round() as usize];
            let (s, c) = a.sin_cos();
            let x = (16. * c * (1. + 0.23 * s) - 3. * s * side) * r;
            let p = origin + horizontal * x + Vec3::Y * (29. * s * r) + axis * z;
            Sample::new(p, skin * vec3(1.02, 0.84, 0.83) * tone)
        });
    }

    // The nape, temples and off-centre hairline use the same skull as the
    // face. Parameter t runs from the local hairline to the crown.
    pub(super) fn scalp(self, a: f32, t: f32) -> Vec3 {
        let (s, c) = a.sin_cos();
        let edge = 1603. + 136. * ramp(-1., 0.93, c)
            - 12. * bell(c - 0.38, 0.13)
            - 3. * (4. * a + 0.2).sin()
            - 1.4 * (13. * a).sin();
        let y = edge + (1789.6 - edge) * t * (1.5 - 0.5 * t);
        let p = self.section(y);
        let x = p.x * s;
        let z = self.depth(y, x, c, p);
        let (volume, height, part) = match self.hair {
            Hair::Sweep => (4.2 + 3.7 * c.max(0.), 10.4, 7.5),
            Hair::Crop => (3.6, 5., 0.),
            Hair::Shaved => (0., 0., 0.),
        };
        let r = (1. - t).max(0.).sqrt() * (volume + 0.39 * (27. * a + t * 7.).sin());
        vec3(x + s * r + part * t * t, y + height * t * t, z + c * r)
    }

    pub(super) fn haircut(self, mesh: &mut Mesh) {
        if matches!(self.hair, Hair::Shaved) {
            return;
        }
        let color = Vec3::from_array(self.hair_color);
        shell(mesh, 112, 26, |u, t| {
            let a = u - PI;
            let (s, c) = a.sin_cos();
            let root = 1. - ramp(0., 0.068, t);
            let p = self.scalp(a, t) - vec3(s, 0., c) * (12. * root);
            let brush = 0.16 * (27. * a + 7. * t).cos() + 0.10 * (44. * a + 10. * t).cos();
            Sample::new(p, color * (0.78 + 0.26 * t + brush - 0.33 * root))
        });
        if matches!(self.hair, Hair::Crop) {
            return;
        }

        // Tapered elliptical locks. Frame each one against the local scalp
        // instead of using a fixed axis, so the fringe follows width changes.
        for i in 0..21 {
            let k = i as f32;
            let a0 = (k - 10.) * 0.136 + 0.033 * (k * 3.8).sin();
            let side = if a0 < -0.48 { -1. } else { 1. };
            let sweep = 0.23 + 0.72 * bell(a0 - 0.42, 0.91);
            let fringe = 0.031 + 0.2 * bell(a0 - 0.66, 0.52) + 0.032 * (5.2 * k).sin();
            let path = |t: f32| {
                let a = a0 - side * sweep * t * (1.88 - 0.88 * t);
                let v = (0.68 + 0.095 * (2.7 * k).sin()) * t - fringe * (1. - t);
                (self.scalp(a, v), a)
            };
            shell(mesh, 8, 14, |u, t| {
                let (center, a) = path(t);
                let axis = (path(t + 0.002).0 - path(t - 0.002).0).normalize();
                let normal = vec3(a.sin(), (center.y - 1690.) * 0.009, a.cos());
                let width = normal.cross(axis).normalize();
                let depth = axis.cross(width);
                let w = 0.034 + (PI * t).sin().max(0.).powf(0.39);
                let (s, c) = u.sin_cos();
                let p = center
                    + width * (c * w * (9.6 + 2.8 * (3.5 * k).cos()))
                    + depth * (s * w * 3.2 + 2.2 * w - 2.8 * t - 3.1 * (1. - t).powi(6));
                let shine = 0.82 + 0.25 * s + 0.26 * c + 0.33 * (8.2 * k).sin() + 0.17 * w;
                Sample::new(p, color * shine)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dimensions_expressions_and_limits() {
        let open = Face::default();
        let shut = Face { blink: 1., ..open };
        let eye = open.eye(1.);
        assert!(open.front(eye.x, eye.y) < eye.z + EYE);
        assert!(shut.front(eye.x, eye.y) > eye.z + EYE);
        assert!(open.mouth_line(1.) > open.mouth_line(0.));
        let high = Face { nose: 1.35, ..open };
        assert!(high.front(0., 1635.) > open.front(0., 1635.) + 5.);
        assert!(Face {
            width: f32::NAN,
            ..open
        }
        .validate()
        .is_err());
        assert!(Face {
            eye_spacing: 0.01,
            ..open
        }
        .validate()
        .is_err());
        assert!(Face {
            iris: [1.01; 3],
            ..open
        }
        .validate()
        .is_err());
        assert!(serde_json::from_str::<Face>(r#"{"eyespacing":0.065}"#).is_err());
    }

    #[test]
    fn head_budget_and_eye_binding_at_parameter_limits() {
        for face in [
            Face::default(),
            Face {
                width: 0.9,
                jaw: 0.75,
                eye_spacing: 0.071,
                blink: 1.,
                hair: Hair::Crop,
                brow: -1.,
                smile: -1.,
                ..Face::default()
            },
            Face {
                width: 1.12,
                jaw: 1.25,
                eye_spacing: 0.056,
                hair: Hair::Shaved,
                brow: 1.,
                smile: 1.,
                ..Face::default()
            },
        ] {
            let mut bones = joints(face);
            bones.push(("head".into(), String::new(), [0.; 3]));
            let mut mesh = Mesh::new(&bones);
            mesh.zone(1);
            build(&mut mesh, face).unwrap();
            assert!(mesh.p.len() < 35_000 && mesh.slot <= 289);
            assert!(mesh.p.iter().all(|p| p.is_finite()));
            assert!(mesh.n.iter().all(|n| n.is_normalized()));
            assert!(mesh
                .uv
                .iter()
                .all(|&[u, v]| (0.5..=1.).contains(&u) && (0.0..=0.5).contains(&v)));
            assert!(mesh.skin.rows.iter().any(|row| row.weights[1] > 0.2));
            let spacing = bones[1].2[0] - bones[2].2[0];
            assert!((spacing - face.eye_spacing).abs() < 1e-6);
            for part in &mesh.regions[1..] {
                let joint = mesh.lookup[&part.name];
                for row in &mesh.skin.rows[part.first..part.first + part.count] {
                    assert_eq!(row.joints[0], joint);
                    assert_eq!(row.weights[0], 1.);
                }
            }
        }
    }
}
