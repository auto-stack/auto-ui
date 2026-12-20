//! Optional character art direction for the native HM08 face. Coordinates in
//! these fields are anatomical millimetres on the original rest cage. Apply
//! before recomputing normals, on the control surface and both render LODs.
use super::super::head::bell;
use super::{smooth, Mesh, Profile};
use glam::{vec3, Vec3};
use std::sync::OnceLock;

fn lip_line(x: f32) -> f32 {
    1600.58 + 0.93 * (x / 23.).powi(2)
}

pub(super) fn sculpt(raw: Vec3, v: Vec3, p: Profile) -> Vec3 {
    let Some(k) = p.look else { return v };
    let [u, y, z] = (raw * 1000.).to_array();
    let x = u.abs();
    if !(1515.0..1740.0).contains(&y) || x >= 100. || z <= -27. {
        return v;
    }
    let a = k.angularity;
    let g = |cx: f32, cy: f32, rx: f32, ry: f32| bell(x - cx, rx) * bell(y - cy, ry);
    let front = smooth(21., 61., z);
    let contour = smooth(-27., 20., z) * smooth(1515., 1547., y) * (1. - smooth(71., 99., x));
    let chin = g(0., 1549., 51., 32.);
    let cheek = g(42., 1640., 25., 24.);
    let mut dx = contour
        * ((2.4 * a + 0.7) * g(53., 1585., 22., 31.)
            + 1.69 * g(56., 1603., 19., 22.)
            + 0.11 * x * g(0., 1553., 27., 22.)
            - 2.47 * g(62., 1643., 23., 24.)
            + 1.11 * g(67., 1678., 18., 28.))
        * smooth(0., 17., x);
    let mut dy = contour * ((9.2 - 2.5 * a) * chin + (2.2 - a) * cheek);
    let mut dz = front
        * ((1.8 + 1.5 * a) * g(0., 1568., 27., 16.)
            + 8.2 * g(0., 1555., 34., 22.)
            + (1.11 - 0.72 * a) * cheek
            + (2.21 - 1.13 * a) * g(39., 1612., 23., 23.));
    // Model the upper and lower lid separately. Fade out the aperture term
    // on a closed rest pose so the lid margins still meet.
    let ox = x - 31.1;
    let h = y - 1672.;
    let orbit =
        (1. - smooth(12., 22., ox.abs())) * (1. - smooth(5., 15., h.abs())) * smooth(43., 62., z);
    let q = (ox / 13.2).clamp(-1., 1.);
    let upper = smooth(-2., 3.8, h);
    let opening = -0.21 - 0.36 * k.eye_open + upper * (-0.17 - 0.29 * a + 1.21 * k.eye_open);
    dy += orbit * ((1. - p.face.blink) * opening + (0.27 + 0.94 * k.eye_tilt) * q + 0.21 * q * q);
    dx += orbit * ((0.061 - 0.026 * a) * ox - 0.29 * (p.face.eye_spacing * 500. - 31.5));
    dz += front
        * (0.89 * g(21., 1673., 7., 7.) - 0.52 * g(31., 1679.5, 14., 1.75)
            + (0.75 + 0.7 * a) * g(30., 1689., 23., 10.));
    // Refine the nasal bridge, tip, and alar base without a cut between them.
    let nose = smooth(55., 83., z);
    dx -= nose * x * (0.104 - 0.032 * a) * g(11., 1632., 13., 16.);
    dy += nose * (4.3 - 1.17 * a) * g(3., 1629., 17., 16.);
    dz += nose
        * ((-4.6 + 1.37 * a + 3.12 * k.nose_tip - 16. * (p.face.nose - 1.))
            * g(0., 1634., 16., 19.)
            + (-2.6 + 1.5 * a) * g(0., 1661., 12., 23.));
    // Shift the whole perioral region together. Compress only a narrow band
    // at the contact line so adjusting fullness does not part the lips.
    let plane = g(0., 1603., 35., 25.) * front;
    let d = y - lip_line(x);
    let lip = g(0., 1600.6, 20., 9.) * smooth(61., 82., z);
    let corner = g(22., 1601., 13., 13.) * front;
    let fullness = -0.115 - 0.04 * a + 0.19 * k.lip_fullness;
    dx += corner * (-0.16 + 0.74 * a + 3.02 * k.mouth_width) * smooth(0., 16., x);
    dy += plane * 4.1
        + corner * (2.06 - 0.26 * a)
        + lip * d * (fullness * smooth(0.9, 3.7, d.abs()) - 0.83 * bell(d, 1.96));
    dz += plane * (-6.55 + 0.63 * a) + lip * (0.33 + 3.81 * fullness)
        - 3.19 * front * g(0., 1604., 29., 20.)
        - 2.32 * front * g(0., 1589., 17., 5.);
    v + vec3(u.signum() * dx, dy, dz) * 0.001
}

// HM08 has a small opening even in its neutral pose. The lower wet lip
// sits just behind the upper one, so bring its edge up to the contact line.
// Distinguish the two surfaces by jaw weight instead of a height threshold.
pub(super) fn seal(points: &mut [Vec3], p: Profile, s: super::BaseMesh) {
    if p.look.is_none() {
        return;
    }
    let cage = super::cage::source(s.subdivide);
    soften_contours(points, cage, s.subdivide);
    for (i, point) in points.iter_mut().enumerate() {
        let raw = cage.p[i] * 1000.;
        let x = raw.x.abs();
        if x > 31. || raw.z < 64. || (raw.y - 1600.).abs() > 14. {
            continue;
        }
        let row = cage.rows[i];
        let Some(jaw) = row.joints.iter().position(|&j| j == 27) else {
            continue;
        };
        let lower = smooth(0.12, 0.58, row.weights[jaw]);
        let seal =
            bell(raw.y - 1600.55, 4.8) * (1. - smooth(20., 31., x)) * smooth(64., 76., raw.z);
        point.y += (0.00021 + 0.00108 * smooth(1., 21., x)) * lower * seal;
    }
}

struct Contour {
    index: usize,
    neighbors: Vec<usize>,
    influence: f32,
}

// The two fixed HM08 topologies share this neighbourhood across actors
// and the independent passes for rest geometry, attachments and morphs.
fn neighborhood(cage: &super::cage::Cage) -> Vec<Contour> {
    let mut ring = vec![Vec::new(); cage.p.len()];
    for face in &cage.faces {
        for k in 0..4 {
            let i = face[k];
            if cage.p[i].y > 1.54 && cage.p[i].x.abs() < 0.09 {
                ring[i].push(face[(k + 1) % 4]);
            }
        }
    }
    cage.p
        .iter()
        .enumerate()
        .filter_map(|(i, &v)| {
            let [u, y, z] = (v * 1000.).to_array();
            let x = u.abs();
            let front = smooth(-3., 18., z);
            let temple = smooth(42., 58., x) * (1. - smooth(1669., 1698., y));
            let cheek = smooth(21., 41., x) * (1. - smooth(1642., 1663., y));
            let chin = 0.61 * (1. - smooth(1572., 1594., y));
            let k = front * smooth(1540., 1564., y) * temple.max(cheek).max(chin);
            (k > 0. && !ring[i].is_empty()).then(|| Contour {
                index: i,
                neighbors: std::mem::take(&mut ring[i]),
                influence: 0.48 * k,
            })
        })
        .collect()
}

// Smooth the transition from temple to cheek and chin on the welded
// topology. Exclude the ears, eyes, alar wings and mobile lip margins.
// A subdivided edge is half as long, so equal diffusion needs four passes.
fn soften_contours(points: &mut [Vec3], cage: &super::cage::Cage, subdivide: bool) {
    static LOW: OnceLock<Vec<Contour>> = OnceLock::new();
    static HIGH: OnceLock<Vec<Contour>> = OnceLock::new();
    let cache = if subdivide { &HIGH } else { &LOW };
    let sites = cache.get_or_init(|| neighborhood(cage));
    let mut updates = vec![Vec3::ZERO; sites.len()];
    for _ in 0..if subdivide { 16 } else { 4 } {
        for (target, site) in updates.iter_mut().zip(sites) {
            let mean = site.neighbors.iter().map(|&j| points[j]).sum::<Vec3>()
                / site.neighbors.len() as f32;
            *target = points[site.index].lerp(mean, site.influence);
        }
        for (&value, site) in updates.iter().zip(sites) {
            points[site.index] = value;
        }
    }
}

pub(super) fn tint(raw: Vec3, _v: Vec3, p: Profile, rgb: [f32; 3]) -> [f32; 3] {
    let Some(k) = p.look else { return rgb };
    let [u, y, z] = (raw * 1000.).to_array();
    let x = u.abs();
    let a = k.angularity;
    let amount = smooth(1540., 1555., y) * smooth(12., 43., z) * (1. - smooth(70., 88., x));
    if amount <= 0. {
        return rgb;
    }
    let g = |cx: f32, cy: f32, rx: f32, ry: f32| bell(x - cx, rx) * bell(y - cy, ry);
    let original = Vec3::from(rgb);
    let skin = Vec3::from(p.face.skin);
    let mut col = original.lerp(skin, 0.82);
    let blush = (0.26 - 0.11 * a) * g(43., 1641., 24., 19.) + 0.36 * g(0., 1635., 16., 11.);
    col *= Vec3::ONE + vec3(0.066, -0.115, -0.089) * blush;
    let q = ((x - 31.1) / 13.3).clamp(-1., 1.);
    let edge = 1. - smooth(11., 15., (x - 31.1).abs());
    let arc = (1. - q * q).max(0.).powf(0.74);
    let top = y - (1672. + 0.75 * q + 4.75 * arc);
    let bottom = y - (1672. + 0.75 * q - 4.65 * arc);
    let socket = g(31., 1675., 20., 12.);
    let shadow = g(31., 1679., 18., 6.) + 0.35 * g(45., 1672., 8., 8.);
    col *= Vec3::ONE - vec3(0.13, 0.18, 0.15) * socket - vec3(0.11, 0.194, 0.15) * shadow;
    col *= 1.
        - edge
            * (0.65 * bell(top, 1.01) + 0.18 * bell(top - 2.94, 0.99) + 0.18 * bell(bottom, 1.32));
    col *= 1.
        - 0.16 * g(1., 1624., 18., 3.1)
        - 0.67 * g(8.45, 1627., 4.1, 2.3) * (1. - smooth(88., 95., z));
    col *= 1. - 0.13 * g(0., 1589., 15., 3.1);
    if k.stubble > 0. {
        let beard = (1. - smooth(1582., 1615., y)) * (0.7 + 0.3 * smooth(10., 44., x))
            + 0.75 * g(10., 1614., 15., 6.)
            + 0.65 * g(60., 1628., 10., 25.);
        let grain = ((u * 1.9 + y * 2.67).sin() * (y * 3.1 - z * 2.7).sin()).abs();
        col *= Vec3::ONE
            - vec3(0.48, 0.39, 0.31) * (k.stubble * beard.min(1.) * (0.67 + 0.56 * grain));
    }
    let d = y - lip_line(x);
    let upper = smooth(-0.61, 0.63, d);
    let extent =
        (5.21 + 0.69 * bell(x - 5.6, 4.) - 0.91 * upper) * (1. - 0.61 * (x / 24.).min(1.).powi(2));
    let mask = (1. - smooth(extent - 1.1, extent + 1.7, d.abs()))
        * (1. - smooth(16., 24., x))
        * smooth(58., 78., z);
    let tint = (0.5 - 0.11 * a + 0.35 * k.lip_tint).clamp(0., 1.);
    let pigment = vec3(0.95, 0.76, 0.8).lerp(vec3(0.97, 0.22, 0.36), tint)
        * Vec3::ONE.lerp(vec3(0.81, 0.69, 0.77), upper);
    col = col.lerp(skin * pigment, mask);
    col *= 1. - 0.52 * mask * bell(d, 1.04) - 0.26 * g(22., 1601., 3., 2.);
    original
        .lerp(col, amount)
        .clamp(Vec3::ZERO, Vec3::ONE)
        .to_array()
}

// Resolve the two material charts of the native eye without relying on
// tessellation order. Keep the iris attached to the sphere after resizing.
pub(super) fn finish(m: &mut Mesh, p: Profile) {
    let Some(k) = p.look else { return };
    for (name, side) in [("left_eye", 1.), ("right_eye", -1.)] {
        let Some(r) = m.regions.iter().find(|r| r.name == name) else {
            continue;
        };
        let center = p.face.eye(side) - Vec3::Z * 14.5;
        let shift = -0.29 * (p.face.eye_spacing * 500. - 31.5) * side;
        for i in r.first..r.first + r.count {
            let mut d = m.p[i] * 1000. - center;
            let mut col = vec3(m.rgb[i][0], m.rgb[i][1], m.rgb[i][2]);
            if m.uv[i][0] > 0.6 {
                let radius = 6.13 - 0.13 * k.angularity;
                let u = (d.x + 0.322 * side) / 5.43375;
                let v = (d.y - 0.52325) / 5.43375;
                let sag = (1. - u * u - v * v).max(0.);
                d.x = u * radius - 0.48 * side;
                d.y = v * radius + 0.64;
                let z = (16.1 * 16.1 - d.x * d.x - d.y * d.y).sqrt();
                d.z = z + 0.11 + 0.32 * sag * sag;
                let bend = 1.28 * sag / radius;
                m.n[i] = vec3(d.x / z + bend * u, d.y / z + bend * v, 1.).normalize();
                col *= 0.91 - 0.42 * smooth(-1.5, 4.6, d.y);
                col *= 1. - 0.77 * smooth(0.957, 0.991, 1. - sag);
            } else {
                col *= 0.71
                    * (1. - 0.56 * smooth(-1., 5., d.y))
                    * (1. - 0.43 * smooth(4., 13., d.x.abs()));
            }
            d.x += shift;
            m.p[i] = (center + d) * 0.001;
            m.rgb[i][..3].copy_from_slice(&col.to_array());
        }
    }
    super::native::brows(m, p);
}
