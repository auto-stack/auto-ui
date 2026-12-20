//! Sew in the undeformed HM08 rest pose so the same markings can be
//! reused by every body shape. Coordinates and relief are in millimetres.
use super::super::smooth;
use glam::{vec2, vec3, Vec2, Vec3};

struct Fabric {
    rgb: Vec3,
    rough: f32,
    height: f32,
}

impl Fabric {
    fn new(rgb: Vec3) -> Self {
        Self {
            rgb,
            rough: 0.92,
            height: 0.,
        }
    }
    fn paint(&mut self, cover: f32, color: Vec3, rough: f32, relief: f32) {
        self.rgb = self.rgb.lerp(color, cover);
        self.rough += (rough - self.rough) * cover;
        self.height += (relief - self.height) * cover;
    }
}

// Signed distance to a rectangular patch with clipped corners.
fn patch(x: f32, y: f32, w: f32, h: f32, bevel: f32) -> f32 {
    let a = x.abs() - w;
    let b = y.abs() - h;
    a.max(b)
        .max((a + b + bevel) * std::f32::consts::FRAC_1_SQRT_2)
}

fn material(p: Vec3, [top, yoke, gold, pants, skin]: [Vec3; 5], aa: f32) -> Fabric {
    let x = p.x.abs();
    let y = p.y;
    let z = p.z;
    let sleeve = x > 194. && y > 1250.;
    let bare = if sleeve {
        smooth(722., 733., x)
    } else {
        // Restrict the width mask to the neck. The ears and the back of
        // the skull extend past the collar and should stay skin-coloured.
        smooth(1506., 1528., y) * (1. - smooth(64., 86., x) * (1. - smooth(1520., 1540., y)))
    };
    if bare >= 1. {
        return Fabric::new(skin);
    }
    let cover = |sd: f32| 1. - smooth(-aa, aa, sd);
    let line = |d: f32, width: f32| cover(d.abs() - width * 0.5);
    let ink = vec3(0.009, 0.015, 0.024);
    let edge = yoke * 1.52;
    let mut m = Fabric::new(pants);
    if sleeve {
        // A swept bicep band, saddle shoulder, elbow reinforcement and
        // insulating wrist cuff. The back of the sleeve carries a key line.
        let band = x - 309. + 0.22 * z - 0.24 * (y - 1456.);
        m.rgb = yoke.lerp(top, cover(-band));
        m.paint(line(band, 22.), ink, 0.84, -0.6);
        m.paint(line(band, 12.), gold, 0.58, 0.65);
        m.paint(line(band - 17., 3.8), gold, 0.70, 0.35);
        let seam = z + 22. - 0.065 * (x - 350.);
        let long = smooth(333., 362., x) * (1. - smooth(611., 659., x));
        m.paint(line(seam, 8.) * long, yoke, 0.95, -0.46);
        m.paint(line(seam, 2.5) * long, edge, 0.71, 0.46);
        let elbow = patch(x - 475., y - 1454., 54., 26., 15.);
        let back = smooth(0., 19., -z);
        m.paint(cover(elbow) * back, ink, 0.79, -0.53);
        m.paint(cover(elbow + 4.) * back, yoke, 0.7, 0.86);
        let gauntlet = x - 612. + 0.51 * z;
        m.paint(cover(-gauntlet), yoke, 0.77, 0.6);
        m.paint(line(gauntlet, 5.), ink, 0.93, -0.43);
        m.paint(line(gauntlet - 9., 3.), edge, 0.64, 0.76);
        m.paint(cover(669. - x), ink, 0.82, 0.6);
        m.paint(line(x - 677., 9.), gold, 0.55, 0.76);
        m.paint(line(x - 689., 3.), edge, 0.78, 0.46);
        if (618.0..665.).contains(&x) {
            let insert = patch(x - 644., y - 1458., 18., 12., 5.);
            let face = smooth(0., 15., z);
            m.paint(cover(insert) * face, ink, 0.75, 1.0);
            for a in [637., 644., 651.] {
                m.paint(
                    line(x - a, 3.) * cover((y - 1458.).abs() - 6.) * face,
                    gold,
                    0.53,
                    1.5,
                );
            }
        }
    } else if y > 975. {
        let front = smooth(10., 56., z);
        let bib = y - (1311. + 0.47 * x + 15. * smooth(119., 175., x));
        // Laminated side inserts wrap under the arm. The raised yoke
        // piping terminates on the insert, clear of the centre zipper.
        let end = cover(x - 163.);
        let side = x - (90. + 0.00049 * (y - 1115.).powi(2));
        let low = cover(bib + 15.);
        m.rgb = top.lerp(yoke, cover(-bib));
        m.paint(cover(-side) * low, yoke, 0.98, -0.22);
        m.paint(line(side, 5.2) * low, ink, 0.92, -0.64);
        m.paint(line(side + 5., 2.8) * low, edge, 0.65, 0.58);
        let chevron = end * cover(14. - x);
        m.paint(line(bib, 23.) * chevron, ink, 0.82, -0.5);
        m.paint(line(bib, 12.6) * chevron, gold, 0.52, 0.84);
        m.paint(line(bib + 17., 3.5) * chevron, gold, 0.68, 0.42);
        let shoulder = y - 1460. + 0.17 * x - 0.23 * z;
        let seam = smooth(55., 88., x) * (1. - smooth(158., 190., x));
        m.paint(line(shoulder, 6.) * seam, ink, 0.89, -0.7);
        m.paint(line(shoulder - 5., 2.8) * seam, edge, 0.68, 0.35);
        // Narrow coil zipper, two bindings, repeating teeth and pull.
        let zip = front * smooth(976., 1008., y) * (1. - smooth(1470., 1490., y));
        m.paint(line(x, 24.) * zip, yoke, 0.79, 0.55);
        m.paint(line(x - 10., 2.8) * zip, ink, 0.95, -0.49);
        m.paint(line(x, 10.) * zip, ink, 0.84, -0.58);
        let tooth = (y * 0.925).cos() * 0.5 + 0.5;
        m.paint(
            line(x, 5.) * zip,
            edge * (0.58 + 0.94 * tooth),
            0.61,
            0.1 + tooth * 0.45,
        );
        let pull = patch(x, y - 1414., 7., 17., 3.);
        m.paint(cover(pull) * front, gold, 0.47, 1.25);
        m.paint(cover(pull + 3.4) * front, ink, 0.65, 0.85);
        // Chest identification tab and paired rank ticks.
        if p.x > 0. {
            let h = y - 1394. - 0.155 * (x - 75.);
            let plaque = patch(x - 75., h, 32., 11., 5.);
            m.paint(cover(plaque) * front, ink, 0.8, 0.8);
            for (i, tick) in [54., 63., 72., 81.].into_iter().enumerate() {
                let mark = patch(x - tick - 0.32 * h, h, 2.25, 6.2, 0.);
                m.paint(
                    cover(mark) * front,
                    if i < 3 { gold } else { edge },
                    0.55,
                    1.2,
                );
            }
        }
        if x > 82. {
            // Staggered oblique stretch ribs on the side panel.
            let vent = (y - 1120. + 0.53 * x).rem_euclid(14.) - 7.;
            let region =
                smooth(986., 1012., y) * (1. - smooth(1160., 1204., y)) * smooth(0., 20., side);
            m.paint(line(vent, 4.) * region, edge, 0.8, 0.78);
        }
    } else {
        let front = smooth(3., 55., z);
        let outside = x - (127. + 0.028 * (y - 470.));
        let thigh = smooth(537., 588., y) * (1. - smooth(865., 923., y));
        m.paint(cover(-outside) * thigh, yoke * 0.64, 0.88, 0.52);
        m.paint(line(outside, 5.5) * thigh, ink, 0.95, -0.54);
        m.paint(line(outside + 7., 2.7) * thigh, edge, 0.74, 0.45);
        let pocket = patch(x - 127., y - 777. + 0.31 * (x - 127.), 29., 65., 10.);
        m.paint(cover(pocket) * front, ink, 0.87, -0.57);
        m.paint(cover(pocket + 4.) * front, yoke, 0.78, 0.94);
        m.paint(
            line(y - 808. + 0.31 * (x - 127.), 5.) * cover(pocket + 5.) * front,
            ink,
            0.83,
            -0.54,
        );
        m.paint(
            cover(patch(x - 115., y - 813., 6., 3.9, 1.8)) * front,
            gold,
            0.60,
            1.2,
        );
        // A soft perimeter around the patella leaves a centre pad with
        // three flex grooves. Put the lower stripe just below the pad.
        let knee = patch(x - 91., y - 516., 41., 64., 19.);
        m.paint(cover(knee) * front, ink, 0.93, -0.65);
        m.paint(cover(knee + 5.) * front, yoke * 0.86, 0.68, 1.28);
        m.paint(cover(knee + 12.) * front, pants * 1.14, 0.69, 1.72);
        for dy in [-15., 0., 15.] {
            let groove = patch(
                x - 91.,
                y - 516. - dy - 0.22 * (x - 91.).abs(),
                24.,
                2.5,
                2.,
            );
            m.paint(cover(groove) * front, ink, 0.96, 0.62);
        }
        m.paint(
            line(y - 448. + 0.32 * (x - 91.).abs(), 4.) * front * cover((x - 91.).abs() - 31.),
            gold,
            0.64,
            0.58,
        );
        let shin = cover(y - 410.) * smooth(149., 207., y);
        m.paint(
            line(x - 108. + 0.08 * (y - 290.), 5.) * shin * front,
            ink,
            0.96,
            -0.62,
        );
        m.paint(cover(y - 206.), ink, 0.83, 0.24);
        m.paint(line(y - 208., 5.), edge, 0.69, 0.50);
    }
    if (875.0..1010.).contains(&y) {
        let belt = y - 948. - 0.12 * x;
        let front = smooth(0., 76., z);
        m.paint(line(belt, 58.), ink, 0.94, -0.85);
        m.paint(line(belt, 43.), yoke * 0.9, 0.77, 0.83);
        m.paint(line(belt.abs() - 16., 3.), edge, 0.72, 0.96);
        m.paint(line(x - 89., 16.) * line(belt, 58.), ink, 0.88, 1.13);
        let buckle = patch(x, y - 951., 41., 23., 8.);
        m.paint(cover(buckle) * front, ink, 0.76, 1.2);
        m.paint(cover(buckle + 4.) * front, gold, 0.50, 1.66);
        m.paint(cover(buckle + 9.) * front, edge, 0.65, 1.85);
        m.paint(
            line(x - 4., 3.) * cover(buckle + 11.) * front,
            ink,
            0.79,
            1.5,
        );
    }
    // Fade the weave below the texel footprint. All stitch and fabric
    // shading is tied to the rest surface, not to the island orientation.
    let resolved = 1. - smooth(0.60, 1.58, aa);
    if resolved > 0. {
        let yarn = ((p.x + p.z * 0.68) * 1.61 + y * 1.95).cos()
            * ((p.x - p.z) * 1.17 - y * 1.83).sin()
            * resolved;
        m.rgb *= 1. + 0.07 * yarn;
        m.height += 0.083 * yarn;
        m.rough += 0.037 * yarn;
    }
    m.paint(bare, skin, 0.94, 0.);
    m
}

// Use the same rest-space atlas for a cotton jersey and washed denim.
// Millimetre distances keep the plies of a stitched seam readable while
// tapering the finer weave below a texel at preview resolution.
fn daywear(p: Vec3, [top, yoke, trim, pants, skin]: [Vec3; 5], aa: f32) -> Fabric {
    let (x, y, z) = (p.x.abs(), p.y, p.z);
    let muted = |c: Vec3| c.lerp(Vec3::splat(c.dot(vec3(0.213, 0.715, 0.072))), 0.17);
    let cotton = muted(top);
    let denim = muted(pants);
    let cover = |d: f32| 1. - smooth(-aa, aa, d);
    let seam = |d: f32, w: f32| cover(d.abs() - w * 0.5);
    let fine = 1. - smooth(0.85, 2.2, aa);
    let stitch = |d: f32, t: f32| seam(d, 1.65) * (0.74 + 0.26 * fine * (1.12 * t).cos());
    let sleeve = x > 201. && y > 1250.;
    let neckline = y - 1483. + 15. * smooth(0., 76., z) - 20. * smooth(51., 96., x);
    let bare = if sleeve {
        smooth(719., 731., x)
    } else {
        smooth(-3., 3., neckline) * (1. - smooth(78., 111., x) * (1. - smooth(1515., 1540., y)))
    };
    if bare == 1. {
        return Fabric::new(skin);
    }
    let mut m = Fabric::new(cotton);
    m.rough = 0.98;
    if sleeve {
        let rib = cotton.lerp(muted(yoke), 0.30);
        let seamline = y - 1440. + 0.24 * z;
        m.paint(seam(seamline, 4.), cotton * 0.76, 1., -0.32);
        m.paint(stitch(seamline + 3., x) * 0.64, cotton * 1.36, 0.93, 0.33);
        let cuff = x - 658. + 0.105 * z;
        let knit = ((y + z) * 1.58).cos() * fine;
        m.paint(
            cover(-cuff),
            rib * (0.95 + 0.085 * knit),
            1.,
            0.43 + 0.34 * knit,
        );
        m.paint(seam(cuff, 3.6), rib * 0.55, 1., -0.62);
        m.paint(stitch(cuff - 5., y + z), rib * 1.32, 0.96, 0.45);
        m.paint(stitch(cuff - 54., y + z), rib * 1.29, 0.96, 0.47);
    } else if y > 948. {
        let join = y - 1555. + x * 1.06;
        let active = smooth(48., 84., x);
        m.paint(seam(join, 4.2) * active, cotton * 0.71, 1., -0.52);
        m.paint(stitch(join - 4., x + y) * active, cotton * 1.17, 0.94, 0.44);
        let neck = 1. - smooth(72., 105., x);
        m.paint(seam(neckline + 4., 17.) * neck, cotton * 0.75, 1., 0.52);
        m.paint(
            stitch(neckline + 12., x + z) * neck,
            cotton * 1.18,
            0.96,
            0.56,
        );
        m.paint(stitch(y - 960., x + z), cotton * 0.77, 1., -0.31);
    } else {
        let front = smooth(-5., 61., z);
        let knee = (-((y - 518.) / 122.).powi(2)).exp();
        let thigh = (-((y - 736.) / 126.).powi(2)).exp();
        let wash = front * (0.14 * knee + 0.16 * thigh) * (1. - smooth(20., 73., (x - 96.).abs()));
        let crease = ((y + 0.22 * x) * 0.127).cos() * 0.022 * (thigh + knee);
        let thread = denim.lerp(muted(trim), 0.11);
        let edge = denim * 0.63;
        m.rgb = denim * (1. + wash + crease);
        let side = z + 10. + 0.021 * (450. - y);
        let run = smooth(131., 162., y) * smooth(68., 100., x);
        m.paint(seam(side, 5.) * run, edge, 1., -0.55);
        m.paint(stitch(side + 5., y) * run, thread, 0.94, 0.51);
        m.paint(stitch(side + 9., y) * run, thread, 0.94, 0.51);
        // Twin-needle hem, pocket opening and a short curved fly seam.
        let hem = y - 145. + 0.085 * (z + 25.);
        m.paint(seam(hem, 4.), edge, 1., -0.35);
        m.paint(stitch(hem - 5., x + z), thread, 0.95, 0.35);
        m.paint(stitch(hem + 6., x + z), thread, 0.95, 0.42);
        let pocket = y - 941. + 0.86 * (x - 54.);
        let pocket_mask = smooth(54., 68., x) * front;
        m.paint(seam(pocket, 6.) * pocket_mask, edge, 1., -0.62);
        m.paint(stitch(pocket - 6., x + y) * pocket_mask, thread, 0.94, 0.6);
        let fly = x - 14. + 15. * (1. - smooth(841., 882., y));
        m.paint(
            stitch(fly, y) * smooth(846., 860., y) * front,
            thread * 0.8,
            0.97,
            0.39,
        );
    }
    let yarn =
        ((p.x + z * 0.63) * 1.38 + y * 1.85).sin() * ((p.x - z) * 1.05 - y * 1.37).cos() * fine;
    m.rgb *= 1. + 0.061 * yarn;
    m.height += 0.078 * yarn;
    m.rough += 0.036 * yarn;
    m.paint(bare, skin, 0.95, 0.);
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn daywear_preserves_skin_and_avoids_metallic_bands() {
        let palette = [
            Vec3::splat(0.12),
            Vec3::splat(0.08),
            Vec3::X,
            Vec3::splat(0.06),
            vec3(0.56, 0.30, 0.18),
        ];
        for at in [vec3(30., 1560., 60.), vec3(780., 1446., 5.)] {
            assert_eq!(daywear(at, palette, 1.).rgb, palette[4]);
        }
        for at in [
            vec3(320., 1450., 24.),
            vec3(677., 1450., 24.),
            vec3(92., 448., 82.),
            vec3(108., 514., 76.),
        ] {
            let cloth = daywear(at, palette, 1.);
            assert!(cloth.rgb.max_element() < 0.24);
            assert!(cloth.rough > 0.85);
        }
    }
    #[test]
    fn cuffs_do_not_overwrite_knee_or_pocket_panels() {
        let colors = [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::splat(0.32),
            Vec3::splat(0.51),
        ];
        let sample = |x, y| material(vec3(x, y, 85.), colors, 1.9);
        assert!(sample(91., 448.).rgb.z > 0.95);
        assert!(sample(115., 813.).rgb.z > 0.95);
        assert!(sample(87., 170.).rgb.max_element() < 0.04);
        assert_eq!(sample(806., 1456.).rgb, colors[4]);
        assert_eq!(sample(38., 1560.).rgb, colors[4]);
        assert_eq!(sample(86., 1650.).rgb, colors[4]);
    }
}

fn unit(x: f32) -> u8 {
    (x.clamp(0., 1.) * 255. + 0.5) as u8
}
fn srgb(x: f32) -> u8 {
    unit(if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    })
}

#[derive(Clone, Copy, Default)]
struct Height {
    value: i16,
    u: u8,
    v: u8,
}

pub(in crate::asset3d::human) fn bake(
    colors: [[f32; 3]; 5],
    n: usize,
    albedo: &mut [u8],
    normal: &mut [u8],
    orm: &mut [u8],
    casual: bool,
) {
    let colors = colors.map(Vec3::from_array);
    let mesh = super::cage::source(false);
    let w = n / 2;
    if w == 0 {
        return;
    }
    let mut z = vec![Height::default(); w * n];
    for (q, uv) in mesh.faces.iter().zip(&mesh.uv) {
        let tex = uv.map(|[u, v]| vec2(0.002 + 0.496 * u, 0.002 + 0.996 * (1. - v)) * n as f32);
        let p = q.map(|i| mesh.p[i] * 1000.);
        let tris = if (p[0] - p[2]).length_squared() < (p[1] - p[3]).length_squared() {
            [[0, 1, 2], [0, 2, 3]]
        } else {
            [[0, 1, 3], [1, 2, 3]]
        };
        for [a, b, c] in tris {
            let (o, u, v) = (tex[a], tex[b] - tex[a], tex[c] - tex[a]);
            let det = u.perp_dot(v);
            if det.abs() < 1e-9 {
                continue;
            }
            let lo = o.min(tex[b]).min(tex[c]).floor().max(Vec2::ZERO);
            let hi = o
                .max(tex[b])
                .max(tex[c])
                .ceil()
                .min(vec2(w as f32, n as f32));
            let (e, f) = (p[b] - p[a], p[c] - p[a]);
            let dx = (e * v.y - f * u.y) / det;
            let dy = (f * u.x - e * v.x) / det;
            let (lu, lv) = (dx.length().max(0.125), dy.length().max(0.125));
            let aa = (0.50 * lu.max(lv)).clamp(0.34, 6.);
            for y in lo.y as usize..hi.y as usize {
                for x in lo.x as usize..hi.x as usize {
                    let d = vec2(x as f32 + 0.5, y as f32 + 0.5) - o;
                    let s = d.perp_dot(v) / det;
                    let t = u.perp_dot(d) / det;
                    if s.min(t).min(1. - s - t) < -0.00001 {
                        continue;
                    }
                    let q = p[a] + s * e + t * f;
                    let m = if casual {
                        daywear(q, colors, aa)
                    } else {
                        material(q, colors, aa)
                    };
                    let i = 4 * (y * n + x);
                    albedo[i..i + 4].copy_from_slice(&[
                        srgb(m.rgb.x),
                        srgb(m.rgb.y),
                        srgb(m.rgb.z),
                        255,
                    ]);
                    orm[i..i + 4].copy_from_slice(&[
                        unit(1. + 0.12 * m.height.min(0.)),
                        unit(m.rough),
                        0,
                        0,
                    ]);
                    z[y * w + x] = Height {
                        value: (m.height * 1000.).round() as i16,
                        u: (32. / lu).round().clamp(1., 255.) as u8,
                        v: (32. / lv).round().clamp(1., 255.) as u8,
                    };
                }
            }
        }
    }
    // A local height gradient uses the world length of each UV basis.
    // Sample before expanding the border to avoid artificial cliff normals.
    let mut boundary = Vec::new();
    for y in 0..n {
        for x in 0..w {
            let k = y * w + x;
            let h = z[k];
            if h.u == 0 {
                continue;
            }
            let sample = |i: usize| if z[i].u == 0 { h.value } else { z[i].value };
            let l = k - usize::from(x > 0);
            let r = k + usize::from(x + 1 < w);
            let b = k - usize::from(y > 0) * w;
            let t = k + usize::from(y + 1 < n) * w;
            let grad =
                |a, b, pitch: u8| f32::from(sample(a) - sample(b)) * f32::from(pitch) / 64000.;
            let axis =
                vec3(grad(l, r, h.u), grad(b, t, h.v), 1.).normalize() * 0.5 + Vec3::splat(0.5);
            let i = 4 * (y * n + x);
            normal[i..i + 4].copy_from_slice(&[unit(axis.x), unit(axis.y), unit(axis.z), 255]);
            if [l, r, b, t].iter().any(|&v| z[v].u == 0) {
                boundary.push(k);
            }
        }
    }
    // Multi-source expansion is deterministic and cannot overwrite the
    // adjacent chart, a valid texture sample or any pixel in the right half.
    for _ in 0..(n / 1024).clamp(2, 4) {
        let mut next = Vec::new();
        for k in boundary {
            let (x, y) = (k % w, k / w);
            let src = 4 * (y * n + x);
            for ny in y.saturating_sub(1)..=(y + 1).min(n - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let dst = ny * w + nx;
                    if z[dst].u != 0 {
                        continue;
                    }
                    z[dst].u = 1;
                    let to = 4 * (ny * n + nx);
                    for map in [&mut *albedo, &mut *normal, &mut *orm] {
                        map.copy_within(src..src + 4, to);
                    }
                    next.push(dst);
                }
            }
        }
        boundary = next;
    }
}
