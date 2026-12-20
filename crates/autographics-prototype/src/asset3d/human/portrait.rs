//! Optional portrait topology. All dimensions are in the 1.8 m sculpt's
//! millimetres. A fixed opening in the skin connects to a ring of lip loops,
//! the inside of the cheeks and a closed pharynx. The same construction is
//! sampled for every expression, including the almost closed rest pose.
use super::{
    expression::FacialPose,
    head::{bell, eye_pose, ramp, ridge, shell, shell_cut, Sample},
    Face, Mesh,
};
use glam::{vec3, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Portrait {
    pub lip_fullness: f32,
    pub mouth_width: f32,
    pub cheekbones: f32,
    pub chin: f32,
    pub nostril_width: f32,
}

impl Default for Portrait {
    fn default() -> Self {
        Self {
            lip_fullness: 1.,
            mouth_width: 1.,
            cheekbones: 1.,
            chin: 1.,
            nostril_width: 1.,
        }
    }
}

const N: usize = 200;
const ROWS: usize = 130;
const LOWER: usize = 27;
const UPPER: usize = LOWER + 1;
const HALF: usize = 28;
const LEFT: usize = N / 2 - HALF;
const RIGHT: usize = N / 2 + HALF;
const SPAN: usize = RIGHT - LEFT + 1;
const LIP_LOOP: usize = SPAN * 2;
const LOOP_STEPS: usize = 10;
const TOOTH_WIDTHS: [f32; 5] = [7.75, 6.5, 5.5, 4.7, 3.65];
const CROWN_SEGMENTS: usize = 20;
const CROWN_STEPS: usize = 7;
const TONGUE_SEGMENTS: usize = 36;
const TONGUE_STEPS: usize = 12;

/// Head-local, pre-compaction ranges. Each shell row copies the UV seam,
/// and each end cap adds a hub plus one ring. Keeping these roles tied to
/// the sculpt keeps teeth rigid and avoids guessing anatomy from colour.
#[derive(Clone, Copy)]
pub(super) enum OralPart {
    Surface { upper: bool, ring: usize },
    Tongue,
    Fixed,
}
pub(super) fn oral_part(i: usize) -> OralPart {
    const SKIN: usize = (N + 1) * (ROWS + 3);
    const LIPS: usize = SKIN + (LIP_LOOP + 1) * (LOOP_STEPS + 2);
    const TEETH: usize = LIPS + 4 * TOOTH_WIDTHS.len() * (CROWN_SEGMENTS + 1) * (CROWN_STEPS + 3);
    const TONGUE: usize = TEETH + (TONGUE_SEGMENTS + 1) * (TONGUE_STEPS + 3);
    if i < SKIN {
        return OralPart::Surface {
            upper: i / (N + 1) >= UPPER,
            ring: 0,
        };
    }
    if i < LIPS {
        let ring = (i - SKIN) / (LIP_LOOP + 1);
        if ring <= 6 {
            return OralPart::Surface {
                upper: (i - SKIN) % (LIP_LOOP + 1) % LIP_LOOP >= SPAN,
                ring,
            };
        }
    }
    if (TEETH..TONGUE).contains(&i) {
        OralPart::Tongue
    } else {
        OralPart::Fixed
    }
}

impl Portrait {
    pub(super) fn half_mouth(self, face: Face) -> f32 {
        (24.7 + 2.25 * face.smile)
            * self.mouth_width
            * face.width.sqrt()
            * (1. + 0.3 * (face.jaw - 1.))
    }
    pub fn validate(self) -> Result<(), String> {
        for (name, value, lo, hi) in [
            ("lip_fullness", self.lip_fullness, 0.65, 1.35),
            ("mouth_width", self.mouth_width, 0.88, 1.12),
            ("cheekbones", self.cheekbones, 0.6, 1.4),
            ("chin", self.chin, 0.7, 1.3),
            ("nostril_width", self.nostril_width, 0.8, 1.2),
        ] {
            if !(lo..=hi).contains(&value) {
                return Err(format!("portrait.{name} must be in {lo}..={hi}"));
            }
        }
        Ok(())
    }

    pub(super) fn sculpt(
        self,
        mesh: &mut Mesh,
        face: Face,
        pose: FacialPose,
    ) -> Result<(), String> {
        self.validate()?;
        pose.validate()?;
        let sculpt = Sculpt {
            cfg: self,
            face,
            pose,
            skin: face.skin.into(),
        };
        let first = mesh.p.len();
        shell_cut(
            mesh,
            N,
            ROWS,
            true,
            |i, j, _, v| sculpt.skin(i, j, v),
            |i, j| j == UPPER && i > LEFT && i <= RIGHT,
        );
        let (zone, slot) = (mesh.zone, mesh.slot);
        mesh.zone(6);
        sculpt.lips(mesh, first);
        sculpt.teeth(mesh);
        sculpt.tongue(mesh);
        mesh.chart();
        mesh.zone = zone;
        mesh.slot = slot;
        sculpt.nostrils(mesh);
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Sculpt {
    cfg: Portrait,
    face: Face,
    pose: FacialPose,
    skin: Vec3,
}

#[derive(Clone, Copy)]
struct Lip {
    x: f32,
    line: f32,
    contact: f32,
    fullness: f32,
    advance: f32,
}

fn azimuth(i: usize) -> (f32, f32) {
    let a = (i as f32 - N as f32 * 0.5) * (TAU / N as f32);
    (a - 0.62 * a.sin()).sin_cos()
}
fn mouth_q(i: usize) -> f32 {
    azimuth(i).0 / azimuth(RIGHT).0
}

impl Sculpt {
    // q is the signed distance to the commissure, in units of half lip width.
    fn lip(self, q: f32, upper: bool) -> Lip {
        let p = self.pose;
        let a = q.abs();
        let taper = (1. - q * q).max(0.).powf(0.67);
        let width = self.cfg.half_mouth(self.face);
        let bow = 1.25 * bell(a - 0.26, 0.16);
        let fullness =
            self.cfg.lip_fullness * (0.07 + 0.93 * taper) * if upper { 4.15 + bow } else { 5.95 };
        let line = 1598.
            + (1.48 + 7.4 * self.face.smile - 8.4 * p.frown - 5.7 * p.jaw_open) * q * q
            - 0.62 * bell(q, 0.22)
            + 1.15 * p.pucker * taper;
        let lift = if upper {
            p.jaw_open * 3.9 + p.sneer * (1.9 + 3.4 * bell(a - 0.46, 0.27)) + self.face.smile * 1.0
        } else {
            -p.jaw_open * 16.4 + self.face.smile * 0.25
        };
        let contact =
            line + if upper {
                0.22 + 0.21 * taper
            } else {
                -0.22 - 0.21 * taper
            } + lift * taper;
        Lip {
            x: q * width * (1. - 0.245 * p.pucker - 0.055 * p.jaw_open),
            line: contact + if upper { fullness } else { -fullness },
            contact,
            fullness,
            // The upper and lower borders meet at the same depth at each
            // corner, so opening the jaw leaves no ridge across the cheek.
            advance: 5.8 * p.pucker * (0.3 + 0.7 * taper)
                - if upper { 0. } else { 5.3 * p.jaw_open * taper },
        }
    }

    fn nose(self, x: f32, y: f32) -> f32 {
        let nx = x.abs();
        let wing = 11.4 * self.cfg.nostril_width;
        let g = |cx: f32, cy: f32, sx: f32, sy: f32| bell(nx - cx, sx) * bell(y - cy, sy);
        let flare = self.pose.sneer;
        // Alar cartilage, lateral sulcus, paired tip domes and columella.
        self.face.nose
            * ((1.8 + 1.4 * flare) * g(wing, 1631.2 + flare, 4.1, 4.)
                - 1.45 * g(wing + 4.4, 1631.8, 2.0, 4.6)
                + 1.12 * g(3.1, 1635., 3.6, 4.6)
                - 1.1 * g(8.3 * self.cfg.nostril_width, 1627.1, 3.2, 2.05)
                + 1.25 * g(0., 1625.8, 2.9, 3.6))
    }

    fn skin(self, i: usize, j: usize, v: f32) -> Sample {
        let raw_y = Face::chart_y(v);
        let face = eye_pose(self.face, if i < N / 2 { -1. } else { 1. }, self.pose);
        let (s, c) = azimuth(i);
        let section = face.section(raw_y);
        let mut x = section.x * s;
        let mut y = raw_y;
        let mut z = face.depth(y, x, c, section);
        let mut jaw = (1. - ramp(1581., 1611., y)) * ramp(-24., 64., z);
        let p = self.pose;
        if raw_y < 1634. {
            // Spread the lip-line displacement over the lower face, pinning
            // the nose base above and the back of the cranium behind the jaw.
            let upper = j >= UPPER;
            let row = if upper { UPPER } else { LOWER };
            let ref_y = Face::chart_y(row as f32 / ROWS as f32);
            let q = mouth_q(i);
            let influence = if upper {
                1. - ramp(ref_y, 1628., raw_y)
            } else {
                ramp(1549., ref_y, raw_y)
            };
            let side = ramp(0., 0.6, c) * (1. - ramp(1., 1.95, q.abs()));
            let weight = side * influence;
            let rotation = (1. - ramp(1574., 1598., raw_y)) * ramp(-22., 66., z) * p.jaw_open;
            let mut advance = -6.8 * rotation;
            y -= 13.0 * rotation;
            if weight > 0. {
                let q0 = q.clamp(-1., 1.);
                let lip = self.lip(q0, upper);
                let anchor = face.section(ref_y).x * azimuth(RIGHT).0;
                x += weight * (lip.x - q0 * anchor);
                y += weight * (lip.line - ref_y);
                advance += weight * lip.advance;
                jaw += (if upper { 0.28 } else { 0.55 } - jaw) * weight;
            }
            // Use the displaced horizontal coordinate for the nasolabial
            // silhouette. A dropped mandible retains its rest cross section.
            let a = (x / section.x).clamp(-1., 1.);
            let cosine = (1. - a * a).max(0.).sqrt().copysign(c);
            z = face.depth(raw_y, x, cosine, section) + advance;
        }
        let d = x.abs();
        let dx = d - 500. * face.eye_spacing;
        let g = |cx: f32, cy: f32, sx: f32, sy: f32| bell(d - cx, sx) * bell(raw_y - cy, sy);
        let mask = ramp(0., 0.62, c);
        let cheek = g(43., 1651., 19., 14.);
        let hollow = g(48., 1616., 14., 21.);
        let puff = g(43., 1619., 21., 22.) * p.cheek_puff;
        let chin = g(0., 1567., 24., 12.);
        let dimple = g(0., 1570., 3.5, 6.8);
        let fold = g(17.5 + (1628. - raw_y) * 0.46, 1615., 3.2, 12.);
        let tension = face.smile.max(0.) + p.sneer;
        let corrugator = g(5.7, 1693., 2.2, 8.) * p.brow_down;
        z += mask
            * (self.nose(x, raw_y)
                + cheek * (0.85 + 6.9 * (self.cfg.cheekbones - 1.) + 1.45 * p.squint)
                - 1.3 * hollow
                + 5.9 * puff
                + chin * (1.35 + 9. * (self.cfg.chin - 1.))
                - 0.42 * dimple
                - (0.42 + 0.73 * tension) * fold
                - 0.73 * corrugator
                + 0.64 * g(4.2, 1614., 2., 7.7)
                - 0.54 * g(0., 1614., 2.7, 6.));
        x += mask * x.signum() * (4.4 * puff + 2.7 * cheek * (self.cfg.cheekbones - 1.));
        let socket = bell(dx, 20.) * bell(y - 1674., 12.);
        let infra = bell(dx, 15.) * bell(y - 1659., 3.8);
        let under = bell(x, 18.) * bell(raw_y - 1625., 3.2);
        let philtrum = bell(d - 8. * self.cfg.nostril_width, 3.5) * bell(raw_y - 1627., 2.2);
        let color = self.skin
            * (1.
                - mask
                    * (0.135 * socket
                        + 0.055 * infra
                        + 0.14 * under
                        + 0.35 * philtrum
                        + 0.05 * hollow
                        + 0.052 * fold
                        + 0.066 * corrugator))
            * (Vec3::ONE + vec3(0.032, -0.078, -0.072) * cheek * mask);
        Sample {
            p: vec3(x, y, z),
            color,
            jaw,
        }
    }

    fn nostrils(self, mesh: &mut Mesh) {
        for side in [-1., 1.] {
            ridge(mesh, 24, |q, c, s| {
                let x = (8.48 * side + q * 3.54) * self.cfg.nostril_width;
                let t = 0.08 + (1. - q * q).sqrt();
                let y =
                    1627.1 + 0.84 * q * side + 1.16 * t * c - 0.73 * q * q + 0.12 * self.pose.sneer;
                let z = self.face.front(x, y) + self.nose(x, y) + (0.13 + 0.58 * s) * t;
                Sample::new(vec3(x, y, z), self.skin * vec3(0.17, 0.093, 0.079))
            });
        }
    }

    fn lips(self, mesh: &mut Mesh, first: usize) {
        // Trace the lower border left-to-right, then the upper right-to-left.
        // Copy the border samples exactly. The UV seam remains welded in
        // position even after the jaw joint rotates or a morph weight changes.
        let mut anchors = Vec::with_capacity(LIP_LOOP);
        for i in 0..LIP_LOOP {
            let upper = i >= SPAN;
            let col = if upper { RIGHT - (i - SPAN) } else { LEFT + i };
            let row = if upper { UPPER } else { LOWER };
            let index = first + row * (N + 1) + col;
            let [r, g, b, _] = mesh.rgb[index];
            let sample = Sample {
                p: mesh.p[index] * 1000.,
                color: vec3(r, g, b),
                jaw: if upper { 0.28 } else { 0.55 },
            };
            anchors.push((sample, mouth_q(col), mesh.n[index], index));
        }
        let start = mesh.p.len();
        shell_cut(
            mesh,
            LIP_LOOP,
            LOOP_STEPS,
            false,
            |i, k, _, _| {
                let (base, q, _, _) = anchors[i];
                if k == 0 {
                    return base;
                }
                let upper = i >= SPAN;
                let sign = if upper { 1. } else { -1. };
                let lip = self.lip(q, upper);
                let taper = 0.06 + 0.94 * (1. - q * q).max(0.).powf(0.64);
                let rose = self.skin
                    * if upper {
                        vec3(0.83, 0.40, 0.43)
                    } else {
                        vec3(0.99, 0.54, 0.54)
                    };
                let shadow = vec3(0.046, 0.0055, 0.008);
                let mut sample = base;
                if k <= 6 {
                    // Vermilion border, curled lip volume, moist contact edge
                    // and transition into the darker inner mucosa.
                    let (inset, d, color) = match k {
                        1 => (0.19, 1.15, base.color.lerp(rose, 0.74)),
                        2 => (0.54, 2.01, rose),
                        3 => (0.83, 1.76, rose * 0.93),
                        4 => (1., 0.52, rose * 0.52),
                        5 => (1., -1.22, rose * 0.26),
                        _ => (0.8, -3.15, shadow * 1.75),
                    };
                    sample.p.y = lip.contact + sign * lip.fullness * (1. - inset);
                    sample.p.z += d * taper * self.cfg.lip_fullness;
                    if k == 6 {
                        sample.p.z -= 1.3;
                    }
                    sample.color = color;
                    if k >= 4 {
                        sample.jaw = if upper { 0.32 } else { 0.45 };
                    }
                    if k == 5 {
                        // Keep a very narrow dark contact seam behind the
                        // lip roll in repose. Match joint weights here so
                        // idle jaw motion does not flash the incisors.
                        let rest_gap = 0.44
                            + (0.42 + 0.75 * self.face.smile) * (1. - q * q).max(0.).powf(0.67);
                        sample.p.y -= sign * 0.47 * rest_gap;
                        sample.jaw = 0.39;
                    }
                } else {
                    // Flare into the dental arcades behind the lips, then taper
                    // to an opaque closed back. No planar patch covers the slit.
                    // The neck joins the skull at Z=45 mm. Reserve 10 mm
                    // of head-turn clearance between that joint and the
                    // deepest wall of the mouth, including a dropped jaw.
                    let (width, height, z, curve, motion, tone) = match k {
                        7 => (28., 11., 83., 10., 4.4, 1.7),
                        8 => (31., 16., 73., 8., 3.4, 0.95),
                        9 => (28., 14., 66., 4., 2.5, 0.48),
                        _ => (23., 11., 60., 2.4, 1.5, 0.20),
                    };
                    let opening = self.pose.jaw_open;
                    let x = width * q;
                    let y = 1595. + sign * height * (0.33 + 0.67 * taper)
                        - if upper { 0. } else { 13. * opening };
                    sample.p = vec3(
                        x,
                        y,
                        z - curve * q * q - if upper { 0. } else { motion * opening },
                    );
                    sample.color = shadow * tone;
                    sample.jaw = if upper { 0. } else { 0.9 };
                }
                sample
            },
            |_, _| false,
        );
        for i in 0..=LIP_LOOP {
            let (_, _, normal, index) = anchors[i % LIP_LOOP];
            mesh.p[start + i] = mesh.p[index];
            mesh.n[start + i] = normal;
            mesh.skin.rows[start + i] = mesh.skin.rows[index];
        }
    }

    fn teeth(self, mesh: &mut Mesh) {
        // Height fraction, crown width and depth. Extra loops at the bite
        // edge round off the incisor corners and taper towards the gum.
        const CROWN: [(f32, f32, f32); 8] = [
            (0., 0.66, 0.46),
            (0.019, 0.83, 0.82),
            (0.061, 0.95, 1.10),
            (0.16, 0.988, 1.49),
            (0.36, 0.997, 1.92),
            (0.63, 0.957, 2.27),
            (0.86, 0.86, 2.35),
            (1., 0.72, 2.18),
        ];
        let round = |v: f32| v.signum() * v.abs().powf(0.68);
        for upper in [true, false] {
            let jaw = if upper { 0. } else { 1. };
            let open = self.pose.jaw_open * jaw;
            for side in [-1., 1.] {
                let mut edge = 0.05;
                for (i, w) in TOOTH_WIDTHS.into_iter().enumerate() {
                    let width = w * if upper { 1. } else { 0.86 };
                    let center = side * (edge + 0.5 * width);
                    edge += width + 0.085;
                    let scale = 1. - 0.05 * i as f32;
                    let enamel = vec3(0.81, 0.74, 0.645) * scale;
                    shell(mesh, CROWN_SEGMENTS, CROWN_STEPS, |angle, v| {
                        let (s, c) = angle.sin_cos();
                        let row = (v * CROWN_STEPS as f32).round() as usize;
                        let (t, radius, depth) = CROWN[if upper { row } else { CROWN_STEPS - row }];
                        let x = center + 0.5 * width * round(s) * radius;
                        let edge_curve = [0.41, 0.67, 1.52, 0.78, 0.55][i];
                        let edge_lift = edge_curve * s.abs().powf(if i == 2 { 1.15 } else { 2.3 })
                            + 0.14 * side * s
                            + 0.09 * (side + 1.);
                        let tip = if upper {
                            1594.9 + [0., 0.73, 0.13, 1.1, 1.68][i] + edge_lift
                        } else {
                            1590.6 - 8.25 * open - edge_lift * 0.62
                        };
                        let y = tip
                            + if upper {
                                10.7 * t * scale
                            } else {
                                -8.5 * t * scale
                            };
                        let z = 82.8 - 0.026 * x * x + round(c) * depth
                            - 1.1 * t
                            - 2.1 * jaw
                            - 3.8 * open;
                        // The cheeks and lips occlude successively more of
                        // the lateral teeth. Keep the back molars in shade.
                        let brightness = (0.85 - 0.36 * t)
                            * (0.56 + 0.44 * c.max(0.))
                            * (1. - 0.9 * ramp(4.5, 25., x.abs()));
                        Sample {
                            p: vec3(x, y, z),
                            color: enamel * brightness,
                            jaw,
                        }
                    });
                }
            }
        }
    }

    fn tongue(self, mesh: &mut Mesh) {
        let open = self.pose.jaw_open;
        shell(mesh, TONGUE_SEGMENTS, TONGUE_STEPS, |angle, v| {
            let (s, c) = angle.sin_cos();
            let (y, r) = ((v - 0.5) * (PI - 0.12)).sin_cos();
            let x = 18. * r * s;
            let z = 58. + 19.5 * r * c - 1.4 * open;
            let groove = 1.55 * bell(x, 2.8) * ramp(46., 62., z);
            let p = vec3(x, 1586.4 - 6.1 * open + 6.1 * y - groove, z);
            let color = vec3(0.53, 0.111, 0.126) * (0.51 + 0.36 * y + 0.11 * c - 0.08 * groove);
            Sample {
                p,
                color,
                jaw: 0.87,
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec2;

    fn sample(cfg: Portrait, face: Face, pose: FacialPose) -> Mesh {
        let mut mesh = Mesh::new(&[
            ("head".into(), String::new(), [0.; 3]),
            ("jaw".into(), "head".into(), [0.; 3]),
        ]);
        mesh.zone(1);
        cfg.sculpt(&mut mesh, face, pose).unwrap();
        mesh.region("face_skin", &["head", "jaw"]);
        mesh.compact();
        mesh
    }

    // Software visibility test along -Z. A closed sheet in front of a
    // modeled mouth would hide the teeth and fail this test.
    fn front(mesh: &Mesh, x: f32, y: f32) -> Vec3 {
        let target = vec2(x, y) * 0.001;
        let mut best = f32::NEG_INFINITY;
        let mut color = Vec3::ZERO;
        for tri in mesh.idx.chunks_exact(3) {
            let ids = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            let [a, b, c] = ids.map(|i| mesh.p[i]);
            let u = (b - a).truncate();
            let v = (c - a).truncate();
            let area = u.perp_dot(v);
            if area <= 0. {
                continue;
            }
            let t = target - a.truncate();
            let w1 = t.perp_dot(v) / area;
            let w2 = u.perp_dot(t) / area;
            let w0 = 1. - w1 - w2;
            let z = w0 * a.z + w1 * b.z + w2 * c.z;
            if w0.min(w1).min(w2) >= 0. && z > best {
                best = z;
                let [a, b, c] = ids.map(|i| Vec3::from_slice(&mesh.rgb[i]));
                color = a * w0 + b * w1 + c * w2;
            }
        }
        assert!(best > 0.);
        color
    }

    #[test]
    fn aperture_reveals_both_dental_arches_and_tongue() {
        let rest = sample(Portrait::default(), Face::default(), FacialPose::default());
        let open = sample(
            Portrait::default(),
            Face::default(),
            FacialPose {
                jaw_open: 1.,
                ..Default::default()
            },
        );
        assert_eq!(rest.idx, open.idx);
        assert_eq!(rest.uv, open.uv);
        assert_eq!(rest.skin.rows, open.skin.rows);
        let lips = front(&rest, 3.5, 1597.4);
        let top = front(&open, 3.5, 1597.4);
        let bottom = front(&open, 3.2, 1581.8);
        let tongue = front(&open, 3.7, 1584.2);
        assert!(
            lips.y < 0.35 && top.y > 0.4 && bottom.y > 0.4,
            "{lips:?} {top:?} {bottom:?}"
        );
        assert!(
            tongue.x > 0.18 && tongue.y < 0.12 && tongue.x > 3. * tongue.y,
            "{tongue:?}"
        );
        assert!(open.p.len() < 36_000);
    }

    #[test]
    fn neck_surface_stays_behind_closed_oral_wall() {
        use super::super::{body, head, motion, Profile};
        let profile = Profile {
            portrait: Some(Portrait::default()),
            ..Default::default()
        };
        let mut mesh = Mesh::new(&motion::joints(profile.face));
        body::build(&mut mesh, profile);
        mesh.zone(1);
        head::build_profile(
            &mut mesh,
            profile,
            FacialPose {
                jaw_open: 1.,
                ..Default::default()
            },
        )
        .unwrap();
        mesh.compact();
        for x in [-13.7, -5.3, 0.21, 7.5, 13.1] {
            let surface = front(&mesh, x, 1591.);
            assert!(
                surface.max_element() < 0.05,
                "mouth at {x} mm blocked by {surface:?}"
            );
        }
    }

    #[test]
    fn facial_targets_preserve_chart_and_unilateral_lid() {
        let face = Face {
            width: 0.9,
            jaw: 0.75,
            nose: 1.35,
            eye_spacing: 0.071,
            ..Default::default()
        };
        let cfg = Portrait {
            lip_fullness: 1.35,
            mouth_width: 1.12,
            cheekbones: 1.4,
            chin: 1.3,
            nostril_width: 1.2,
        };
        let base = sample(cfg, face, FacialPose::default());
        for i in 0..9 {
            let mut values = [0.; 9];
            values[i] = 1.;
            let pose = FacialPose::from_weights(values);
            let m = sample(cfg, face, pose);
            assert_eq!(m.idx, base.idx);
            assert_eq!(m.uv, base.uv);
            assert!(m.p.iter().all(|p| p.is_finite()));
            assert!(m.n.iter().all(|n| n.is_normalized()));
            assert!(
                m.p.iter()
                    .zip(&base.p)
                    .any(|(p, q)| p.distance(*q) > 0.0001),
                "target {i}"
            );
            if i == 6 || i == 7 {
                let still = if i == 6 { -1. } else { 1. };
                for (p, q) in m.p.iter().zip(&base.p) {
                    if q.x * still > 0.005 {
                        assert_eq!(p, q);
                    }
                }
            }
        }
        assert!(Portrait {
            lip_fullness: f32::NAN,
            ..cfg
        }
        .validate()
        .is_err());
        assert!(serde_json::from_str::<Portrait>(r#"{"smile":1}"#).is_err());
    }
}
