//! Daywear cut. Keep the underlying HM08 correspondence but size the
//! garment from the hip and rib cage instead of tightening at the waist.
use super::{smooth, Drape, Fabric, Garment, Point, Style};
use glam::{vec3, Vec3};
use std::f32::consts::TAU;

pub(super) struct Outline {
    hip: f32,
    waist: [f32; 13],
}
impl Outline {
    pub(super) fn fit(points: &[Point]) -> Self {
        let mut radius = [0f32; 13];
        for p in points {
            let v = p.pos;
            if !(0.84..1.325).contains(&v.y) || v.x.abs() > 0.225 {
                continue;
            }
            for (k, r) in radius.iter_mut().enumerate() {
                let y = 0.86 + 0.04 * k as f32;
                *r = r.max(v.x.abs() - 0.45 * (y - v.y).abs());
            }
        }
        let hip = radius[1].max(radius[2]).max(radius[3]);
        Self { hip, waist: radius }
    }
    fn ease(&self, y: f32, frame: f32) -> f32 {
        let row = ((y - 0.86) / 0.04).clamp(0., 10.999);
        let k = row as usize;
        let w = self.waist[k] + (self.waist[k + 1] - self.waist[k]) * row.fract();
        let goal = self.hip * (0.829 + 0.062 * frame);
        (goal - w).clamp(0., 0.014) * (1. - smooth(1.205, 1.324, y))
    }
}

fn hem(g: Garment) -> f32 {
    (0.875 + (g.hem - 0.95) * 0.3).clamp(0.872, 0.912)
}
pub(super) fn cut(p: &mut Point, g: Garment, frame: f32) {
    let (x, y, z) = (p.pos.x.abs(), p.pos.y, p.pos.z);
    let bottom = y - hem(g) + 0.009 * smooth(0., 0.084, -z) - 0.011 * smooth(0.066, 0.14, x);
    let neck = 1.481 + 0.063 * smooth(0.039, 0.121, x) - 0.021 * smooth(0.01, 0.085, z) - y;
    // Bind the armhole inside the shoulder apex. A dipped underarm
    // keeps the edge clear of the arm when it rotates down from T pose.
    let cuff = match g.style {
        Style::Vest => {
            0.120
                + 0.015 * frame
                + 0.007 * smooth(1.36, 1.5, y)
                + 0.19 * (1. - smooth(1.195, 1.358, y))
                - x
        }
        Style::Jacket => 0.710 - x + 0.057 * z,
    };
    let edge = bottom.min(neck).min(cuff);
    // Narrow, tone-on-tone raglan join on the jacket. The vest has a
    // vertical shaping seam instead of a horizontal band across the chest.
    let join = match g.style {
        Style::Vest => 3.5 * (x - 0.115 + 0.019 * smooth(1.258, 1.46, y)),
        Style::Jacket => 2.8 * ((y - 1.552) + 0.91 * x),
    };
    let pocket = (y - hem(g) - 0.149 - 1.70 * (x - 0.091).clamp(-0.059, 0.059)) * 0.52;
    let ends = (x - 0.091)
        .abs()
        .max((y - hem(g) - 0.149).abs() - 0.031)
        .max(0.087 - z);
    p.field = [edge, p.pos.x * 1.26, join, pocket, ends];
}

pub(super) fn dye(g: Garment, f: Fabric, p: Point, textured: bool) -> [f32; 3] {
    let c = Vec3::from(g.color);
    let y = Vec3::from(g.yoke);
    let a = Vec3::from(g.trim);
    let h = p.pos.y;
    let x = p.pos.x.abs();
    let [edge, _, join, _, ends] = p.field;
    let pocket = ends < 0.031 && x > 0.04;
    let rgb = match f {
        Fabric::Lining => y * 0.52,
        Fabric::Shell => c,
        Fabric::Yoke => {
            let contrast = if edge < 0.021 {
                0.78
            } else if g.style == Style::Vest {
                0.56
            } else {
                0.16
            };
            c.lerp(y, contrast)
        }
        Fabric::Accent => {
            if edge < 0.006 {
                y * 0.85
            } else if join.abs() < 0.007 {
                c.lerp(y, 0.68) * 0.78
            } else {
                y
            }
        }
        Fabric::Binding => c.lerp(y, 0.58),
        Fabric::Inset if !textured => y * 0.48,
        Fabric::Zip if !textured => y.lerp(a, 0.36),
        Fabric::Inset if pocket => y.lerp(a, 0.51),
        Fabric::Inset | Fabric::Zip => y.lerp(a, 0.73),
    };
    let mut value = rgb;
    if matches!(f, Fabric::Shell | Fabric::Yoke) {
        // Soft occlusion in the recessed channels of the quilted vest.
        if g.style == Style::Vest {
            let fold = (TAU / 0.096 * (h - hem(g) - 0.013 * (x * 16.).cos())).cos();
            value *= 1. - 0.14 * smooth(0.50, 1., fold);
        }
        value *= 0.978 + 0.022 * (p.pos.x * 46. + h * 20.).cos();
    }
    value.clamp(Vec3::ZERO, Vec3::ONE).to_array()
}

// The zipper tape and both welts get their own continuous UV strips.
// Using the clipping fields avoids smearing the hardware across coarse
// body triangles. The original charts remain intact for the lining.
pub(super) fn uv(f: Fabric, p: Point) -> [f32; 2] {
    let [_, zip, _, pocket, _] = p.field;
    match f {
        Fabric::Lining => [0.744 + 0.476 * p.uv.x, 0.544 + 0.325 * p.uv.y],
        Fabric::Zip | Fabric::Inset if zip.abs() < 0.0121 => {
            [0.520 + 1.48 * zip, 0.549 + 0.48 * (p.pos.y - 0.850)]
        }
        Fabric::Inset | Fabric::Binding => {
            [0.560 + 2. * pocket, 0.70 + 4.6 * (p.pos.x.abs() - 0.091)]
        }
        _ => [0.582 + 0.316 * p.uv.x, 0.544 + 0.325 * p.uv.y],
    }
}

// Return sRGB brightness and gloss. The raised slider has a
// small opening in the pull and a separate stop above the tape.
fn hardware(u: f32, v: f32) -> (f32, f32) {
    if u < 0.54 {
        let x = (u - 0.520).abs() * (1000. / 1.48);
        let y = (v - 0.549) * (1000. / 0.48) + 850.;
        let d = (y - 1424.).abs();
        if d < 14. && x < 5.9 - 0.6 * (d - 11.).max(0.) {
            if (y - 1418.).abs() < 4. && x < 2.7 {
                return (0.24, 0.);
            }
            let shine = if x > 4. || y > 1431. { 1. } else { 0.76 };
            return (shine, 0.61);
        }
        if x < 2.5 {
            return (0.59 + 0.125 * (y * 1.03).sin(), 0.52);
        }
        if x < 3.6 || x > 10.2 {
            return (0.19, 0.);
        }
        if x > 7.8 && x < 8.9 {
            return (0.41 + 0.078 * y.cos(), 0.);
        }
        return (0.315, 0.);
    }
    let d = (u - 0.560).abs() * 500.;
    let t = (v - 0.70) * (1000. / 4.6);
    if d < 3.5 {
        if (t - 21.).abs() < 5. && d < 3.1 {
            return (if d > 2.5 { 0.94 } else { 0.79 }, 0.53);
        }
        return (if d < 2.1 { 0.18 } else { 0.38 }, 0.);
    }
    let seam = 1. - smooth(0.4, 1.0, (d - 6.6).abs());
    (0.71 + seam * (0.17 + 0.10 * (2.7 * t).cos()), 0.)
}

pub(super) fn fit(p: Point, g: Garment, drape: &Drape, frame: f32) -> (Vec3, Vec3, Vec3) {
    let (x, y, z) = (p.pos.x.abs(), p.pos.y, p.pos.z);
    let n = p.normal.normalize_or(Vec3::Z);
    let [edge, zip, join, pocket, ends] = p.field;
    let torso = 1. - smooth(0.145, 0.22, x);
    let side = smooth(0.025, 0.145, x);
    let front = smooth(0.022, 0.087, z);
    let center = (1. - smooth(0.012, 0.071, x)) * front;
    let trunk = (1. - smooth(1.245, 1.398, y)) * torso;
    let shoulder = smooth(1.29, 1.403, y) * smooth(0.078, 0.120, x);
    let vest = g.style == Style::Vest;
    let arm = if vest { 0. } else { smooth(0.172, 0.27, x) };
    let turn_in = if vest {
        shoulder * (1. - smooth(0.002, 0.046, edge))
    } else {
        0.
    };
    let rib = front * (1. - smooth(0.106, 0.174, x)) * (1. - smooth(1.362, 1.456, y));
    let bridge = rib.max(center);
    let (depth, contour) = drape.at(p.pos);
    let rounded = vec3(contour.x * 1.33, contour.y * 0.72, contour.z).normalize();
    let mut visual = n.lerp(rounded, 0.975 * bridge).normalize_or(n);
    let mut axis = n.lerp(rounded, bridge * 0.66);
    axis.x *= 1. - center;
    axis = axis.normalize_or(n);
    let cosine = n.dot(axis);
    if cosine < 0.65 {
        axis = n;
    }
    let waist = drape.1.ease(y, frame);
    let slack = waist * smooth(0.01, 0.125, x) * trunk;
    let back = smooth(0., 0.054, -z);
    let envelope = (depth + 0.003 - p.pos.z).clamp(0., 0.014) * bridge;
    let tuck = 1. - smooth(0.008, 0.027, edge);
    let hem_band = (1. - smooth(0.024, 0.073, y - hem(g))) * torso;
    let chest = smooth(1.153, 1.25, y) * (1. - smooth(1.347, 1.44, y));
    let mut bulk = if vest { 0.0025 } else { 0.002 };
    bulk += 0.002 * frame + 0.002 * arm + 0.006 * chest * torso;
    bulk *= 1. - 0.58 * tuck;
    let mut relief = 0.;
    let mut slope = 0.;
    if vest {
        let a = TAU / 0.096 * (y - hem(g) - 0.013 * (x * 16.).cos());
        let quilt = (1. - tuck) * (1. - center) * torso * (1. - smooth(1.375, 1.46, y));
        relief += 0.0018 * (1. - a.cos()) * quilt;
        slope += 0.135 * a.sin() * quilt;
    } else {
        // Asymmetric folds over the lower ribs and above each cuff.
        let tension = (1. - smooth(1.05, 1.241, y)) * (1. - center) * (1. - tuck);
        let a = (y - hem(g)) * 95. + p.pos.x * 22. + z * 16.;
        relief += 0.0019 * a.sin() * tension;
        slope += 0.16 * a.cos() * tension;
        let crease = arm
            * (1. - tuck)
            * (smooth(0.372, 0.462, x) * (1. - smooth(0.49, 0.555, x)) + smooth(0.54, 0.69, x));
        let b = x * 127. + z * 24. + y * 15.;
        relief += 0.0027 * b.sin() * crease;
        visual.x -= 0.24 * b.cos() * p.pos.x.signum() * crease;
    }
    let zip_lift = front * (1. - smooth(0.006, 0.016, zip.abs()));
    let welt = (1. - smooth(0.023, 0.032, ends)) * (1. - smooth(0.004, 0.011, pocket.abs()));
    relief += 0.003 * zip_lift + 0.003 * welt - 0.001 * (1. - smooth(0., 0.009, join.abs()));
    let stand = (g.ease + bulk + relief + envelope) * (1. - 0.84 * turn_in);
    let mut delta = axis * stand;
    delta.x += p.pos.x.signum() * slack;
    delta.z -= back * trunk * 0.016 * smooth(0.90, 1.084, y);
    // Keep the hem outside the waistband during pelvis flexion.
    delta += n * hem_band * (0.001 + 0.001 * side);
    let minimum = g.ease * (1. - 0.84 * turn_in);
    delta += n * (minimum - delta.dot(n)).max(0.);
    visual.y = visual.y * (1. - 0.57 * trunk) - slope;
    let visual = visual.normalize_or(n);
    let inner = p.pos + delta;
    let outer = inner + axis * g.thickness;
    (inner, outer, visual)
}

fn unit(x: f32) -> u8 {
    (x.clamp(0., 1.) * 255. + 0.5) as u8
}

/// The garment UVs are disjoint from the source suit, collar, boot and
/// cape charts. Keep this stationary woven noise shared across outfits.
pub(in crate::asset3d::human) fn bake_textile(
    n: usize,
    albedo: &mut [u8],
    normal: &mut [u8],
    orm: &mut [u8],
) {
    for y in n * 54 / 100..n * 875 / 1000 {
        for x in n / 2..n {
            let k = 4 * (y * n + x);
            let mut h = (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b);
            h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
            let grain = (h >> 16) as f32 / 65535. - 0.5;
            let twill = ((x + 2 * y) % 5) as f32 / 4. - 0.5;
            let fuzz = grain * 0.055 + twill * 0.044;
            let u = (x as f32 + 0.5) / n as f32;
            let (base, gloss) = if u < 0.58 {
                hardware(u, (y as f32 + 0.5) / n as f32)
            } else {
                (0.963, 0.)
            };
            let l = unit(base + fuzz * (1. - gloss));
            albedo[k..k + 4].copy_from_slice(&[l, l, l, 255]);
            let q = vec3(
                0.105 * grain + 0.085 * twill,
                0.095 * grain - 0.085 * twill,
                1.,
            )
            .normalize()
                * 0.5
                + Vec3::splat(0.5);
            normal[k..k + 4].copy_from_slice(&[unit(q.x), unit(q.y), unit(q.z), 255]);
            orm[k..k + 4].copy_from_slice(&[
                unit(0.975 + fuzz * 0.45),
                unit(1. - gloss * 0.77),
                // Blue and alpha are reserved for skin transmission.
                0,
                0,
            ]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(p: Vec3, n: Vec3) -> Point {
        Point {
            pos: p,
            normal: n,
            uv: glam::Vec2::ZERO,
            source: super::super::Source {
                ids: [0; 3],
                weights: [1., 0., 0.],
            },
            field: [0.; 5],
        }
    }

    #[test]
    fn daywear_cut_covers_belt_and_turns_in_at_shoulder() {
        let vest = Garment::default();
        let jacket = Garment {
            style: Style::Jacket,
            ..vest
        };
        for frame in [0., 1.] {
            let mut shoulder = sample(vec3(0.183, 1.465, 0.025), Vec3::Y);
            cut(&mut shoulder, vest, frame);
            assert!(shoulder.field[0] < 0.);
            cut(&mut shoulder, jacket, frame);
            assert!(shoulder.field[0] > 0.);
            for g in [vest, jacket] {
                let mut belt = sample(vec3(0.042, 0.948, 0.125), Vec3::Z);
                cut(&mut belt, g, frame);
                assert!(belt.field[0] > 0.03);
                let mut side = sample(vec3(0.130, 1.10, 0.027), Vec3::X);
                cut(&mut side, g, frame);
                let guide = Drape::fit(&[belt, side, sample(vec3(0.162, 0.94, 0.01), Vec3::X)]);
                let (inner, outer, n) = fit(side, g, &guide, frame);
                assert!(inner.x > 0.145 && outer.x < 0.166 && outer.x > inner.x);
                assert!((inner.distance(outer) - g.thickness).abs() < 1e-5);
                assert!(n.is_normalized());
            }
        }
    }

    #[test]
    fn zipper_and_pockets_use_separate_strips() {
        let g = Garment::default();
        let mut zip = sample(vec3(0., 1.431, 0.107), Vec3::Z);
        cut(&mut zip, g, 0.5);
        let [u, v] = uv(Fabric::Zip, zip);
        assert!(hardware(u, v).0 > 0.72);
        assert!(hardware(u, v - 0.00624).0 < 0.28);
        let mut pocket = sample(vec3(0.091, hem(g) + 0.149, 0.113), Vec3::Z);
        cut(&mut pocket, g, 0.5);
        let [u, v] = uv(Fabric::Inset, pocket);
        assert!((0.541..0.579).contains(&u) && hardware(u, v).0 < 0.27);
        for row in [zip, pocket] {
            assert!(uv(Fabric::Shell, row)[0] > 0.58);
            assert!(uv(Fabric::Lining, row)[0] > 0.74);
        }
    }

    #[test]
    fn textile_atlas_avoids_body_face_and_cape() {
        let n = 128;
        let mut a = vec![19; n * n * 4];
        let mut b = a.clone();
        let mut c = a.clone();
        bake_textile(n, &mut a, &mut b, &mut c);
        for row in 0..n {
            for col in 0..n {
                let k = 4 * (row * n + col);
                if col >= n / 2 && (n * 54 / 100..n * 875 / 1000).contains(&row) {
                    assert_eq!(a[k + 3], 255);
                    if col * 100 >= n * 58 {
                        assert_eq!(c[k + 1], 255);
                    }
                    assert!(b[k + 2] >= 252);
                } else {
                    for map in [&a, &b, &c] {
                        assert_eq!(map[k..k + 4], [19; 4]);
                    }
                }
            }
        }
    }
}
