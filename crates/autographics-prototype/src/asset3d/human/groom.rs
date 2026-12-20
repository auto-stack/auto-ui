//! Fitted scalp, curved hair cards and independent facial hair. All curve
//! control points are in the same millimetre rest space as the face sculpt.
use super::{
    expression::FacialPose,
    head::{bell, eye_pose, ramp, shell, Sample, LID},
    Face, Hair, Mesh,
};
use glam::{vec3, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

mod styled;
pub use styled::Style;
pub(super) fn styled(
    mesh: &mut Mesh,
    face: Face,
    config: Groom,
    style: Style,
) -> Result<(), String> {
    styled::build(mesh, face, config, style)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Groom {
    pub seed: u32,
    pub density: f32,
    pub volume: f32,
    pub flyaways: f32,
    pub brows: f32,
    pub lashes: f32,
}
impl Default for Groom {
    fn default() -> Self {
        Self {
            seed: 23,
            density: 0.8,
            volume: 1.,
            flyaways: 0.45,
            brows: 1.,
            lashes: 1.,
        }
    }
}
impl Groom {
    pub fn validate(self) -> Result<(), String> {
        for (name, v, lo, hi) in [
            ("density", self.density, 0.25, 1.),
            ("volume", self.volume, 0.45, 1.75),
            ("flyaways", self.flyaways, 0., 1.),
            ("brows", self.brows, 0., 1.5),
            ("lashes", self.lashes, 0., 1.5),
        ] {
            if !(lo..=hi).contains(&v) {
                return Err(format!("groom.{name} must be in {lo}..={hi}"));
            }
        }
        Ok(())
    }
}

// Keep independent seeds per layer. Adjusting the hair density or style
// must not re-roll the brows and lashes while alternating expressions.
struct Dice(u32);
impl Dice {
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

pub(super) fn build(
    mesh: &mut Mesh,
    face: Face,
    config: Groom,
    pose: FacialPose,
) -> Result<(), String> {
    config.validate()?;
    let hair = Vec3::from_array(face.hair_color).max(vec3(0.004, 0.003, 0.003));
    let has_hair = !matches!(face.hair, Hair::Shaved);
    // The root layer has its own opaque UV islands. Use a bare skull as
    // the guide, so width changes carry the full hairline along with them.
    let skull = Face {
        hair: Hair::Shaved,
        ..face
    };
    if has_hair {
        shell(mesh, 96, 18, |u, t| {
            let a = u - PI;
            let p = skull.scalp(a, t);
            let flow = 27. * a + 8. * t;
            let root = 1. - ramp(0., 0.09, t);
            let loft = (1.6 + 0.5 * flow.sin()) * config.volume - 4. * root;
            Sample::new(
                p + loft * scalp_normal(p),
                hair * (0.53 + 0.17 * t + 0.085 * flow.cos()),
            )
        });
    }
    mesh.chart();
    let (zone, slot) = (mesh.zone, mesh.slot);
    mesh.zone(4);
    if has_hair {
        let first = mesh.p.len();
        locks(mesh, skull, hair, config, matches!(face.hair, Hair::Sweep));
        // The cap and the facial hairs are carried by the head and facial
        // morphs. Only the free ribbons participate in secondary motion.
        mesh.hair = Some(first..mesh.p.len());
    }
    for side in [-1., 1.] {
        let local = eye_pose(face, side, pose);
        if config.brows > 0. {
            brows(mesh, local, side, hair, config);
        }
        if config.lashes > 0. {
            lashes(mesh, local, side, hair, config);
        }
    }
    mesh.chart();
    mesh.zone = zone;
    mesh.slot = slot;
    Ok(())
}

fn scalp_normal(p: Vec3) -> Vec3 {
    vec3(p.x / 76., (p.y - 1698.) / 94., (p.z + 10.) / 96.).normalize()
}

// Cross sections have a centre rib on broad locks. Flyaways and facial
// fibres use a flat, two-vertex ribbon with a much smaller UV footprint.
struct Strand {
    center: Vec3,
    outward: Vec3,
    radius: f32,
    color: Vec3,
}
fn ribbon(mesh: &mut Mesh, steps: usize, wide: bool, curve: impl Fn(f32) -> Strand) {
    let cols = if wide { 3 } else { 2 };
    let mut a = curve(0.);
    let mut prev = a.center;
    let mut last_axis = Vec3::ZERO;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let b = curve((i + 1).min(steps) as f32 / steps as f32);
        let along = (b.center - prev).normalize_or(Vec3::Y);
        let mut across = along
            .cross(a.outward)
            .normalize_or(along.any_orthonormal_vector());
        // Keep the ordering stable through turns that face the viewer.
        if across.dot(last_axis) < 0. {
            across = -across;
        }
        last_axis = across;
        let start = mesh.p.len() as u32;
        for col in 0..cols {
            let x = 2. * col as f32 / (cols - 1) as f32 - 1.;
            let bend = if wide { 0.37 } else { 0.07 };
            let n = (a.outward + across * (bend * x)).normalize();
            let p = a.center + a.radius * (x * across - 0.5 * bend * x * x * a.outward);
            let uv = [0.5 + x * if wide { 0.5 } else { 0.075 }, t];
            let tint = if wide {
                1. - 0.19 * x * x + 0.08 * x
            } else {
                1.
            };
            Sample::new(p, a.color * tint).add(mesh, n, uv);
            if i > 0 && col > 0 {
                let j = start + col;
                mesh.quad(j - cols - 1, j - cols, j, j - 1, false);
            }
        }
        prev = a.center;
        a = b;
    }
}

fn locks(mesh: &mut Mesh, skull: Face, hair: Vec3, g: Groom, sweep: bool) {
    // Stagger a wide supporting layer, overlapping wisps, and fine stray
    // hairs. The frontal locks on either side of the part comb in opposite
    // directions; ear and nape locks follow the skull nearly vertically.
    for (layer, budget) in [106., 177., 174. * g.flyaways].into_iter().enumerate() {
        let stray = layer == 2;
        let mut rng = Dice(g.seed ^ [0x9a72, 0x18379, 0xe8c13][layer]);
        let count = (budget * g.density).round() as usize;
        for i in 0..count {
            let a = TAU * (i as f32 + rng.range(0.05, 0.95)) / count as f32 - PI;
            let front = bell(a - 0.38, 0.9);
            let fringe = if sweep { bell(a - 0.54, 0.55) } else { 0. };
            let part = if sweep { -0.46 } else { -0.08 };
            let tilt =
                (a - part).clamp(-0.52, 1.18) * if sweep { 0.25 + 0.75 * front } else { 0.1 };
            let rotation = tilt + rng.range(-0.09, 0.09);
            let root = rng.range(0.51, 0.96) + 0.06 * front;
            let edge = rng.range(-0.06, 0.06)
                - fringe * rng.range(0.18, 0.34)
                - if stray { rng.range(0., 0.09) } else { 0. };
            let freq = rng.range(4., 7.);
            let phase = TAU * rng.unit();
            let curl = rng.range(0.012, 0.048);
            let width = match layer {
                0 => rng.range(4.4, 6.9),
                1 => rng.range(1.36, 2.95),
                _ => rng.range(0.22, 0.34),
            };
            let height = g.volume
                * (if sweep { 6. + 6.8 * front } else { 4.3 })
                * (rng.range(0.81, 1.18) + 0.14 * layer as f32);
            let loose = if stray { rng.range(0., 1.65) } else { 0. };
            let shade = hair * rng.range(0.72, 1.45);
            ribbon(mesh, if layer == 0 { 13 } else { 10 }, !stray, |t| {
                let arch = (PI * t).sin().max(0.);
                let a = a - rotation * (1. - t) * (1. - 0.08 * t)
                    + curl * arch * (phase + freq * t).sin();
                let u = (root.min(0.988) * (1. - t) + edge * t).clamp(-0.46, 0.988);
                let p = skull.scalp(a, u);
                let n = scalp_normal(p);
                let lift = height * arch.powf(0.76) - 1.9 * (1. - t).powi(5) + (1. + loose) * t;
                // Keep fine strands wide enough for single-sample rendering.
                // A card's albedo mask supplies the final tapered edge.
                let radius = if stray {
                    width * (1. - 0.37 * t.powi(3))
                } else {
                    let tip = if layer == 0 { 0.55 } else { 0.4 };
                    tip + (width - tip) * (1. - t.powf(1.95)) * (0.32 + 0.68 * ramp(0., 0.27, t))
                };
                Strand {
                    center: p + n * lift,
                    outward: n,
                    radius,
                    color: shade * (0.54 + 0.57 * ramp(0., 0.54, t) + 0.08 * arch),
                }
            });
        }
    }
    hairline(mesh, skull, hair, g, sweep);
    crown(mesh, skull, hair, g, sweep);
    // Fine tapered hair along the side of each temple in front of the ear.
    for side in [-1., 1.] {
        let mut rng = Dice(g.seed ^ if side > 0. { 1753 } else { 9237 });
        let count = (34. * g.density).round() as usize;
        for _ in 0..count {
            let theta = side * rng.range(1.07, 1.32);
            let length = rng.range(0.065, 0.19);
            let width = rng.range(0.28, 0.84);
            let shade = hair * rng.range(0.58, 1.26);
            ribbon(mesh, 6, false, |t| {
                let p = skull.scalp(theta - side * 0.08 * (1. - t), 0.14 * (1. - t) - length * t);
                let n = scalp_normal(p);
                Strand {
                    center: p + n * (0.8 + 1.7 * g.volume * (PI * t).sin()),
                    outward: n,
                    radius: 0.16 + (width - 0.16) * (1. - t),
                    color: shade,
                }
            });
        }
    }
}

// The shorter underlayer follows the skull more closely than the lofted
// fringe. It fills in the hard transition to the opaque scalp at the brow.
fn hairline(mesh: &mut Mesh, skull: Face, hair: Vec3, g: Groom, sweep: bool) {
    let mut rng = Dice(g.seed ^ 0xffa2);
    let count = (76. * g.density).round() as usize;
    for i in 0..count {
        let a = 2.55 * ((i as f32 + rng.unit()) / count as f32 - 0.5);
        let comb = if sweep {
            (a + 0.43).clamp(-0.42, 0.72) * 0.43
        } else {
            a * 0.045
        };
        let tilt = comb + rng.range(-0.052, 0.065);
        let end = rng.range(0.04, 0.122)
            + if sweep {
                0.112 * bell(a - 0.52, 0.62)
            } else {
                0.
            };
        let lift = g.volume * rng.range(2.6, 4.8);
        let radius = rng.range(1.34, 2.61);
        let shade = hair * rng.range(0.76, 1.35);
        ribbon(mesh, 8, true, |t| {
            let p = skull.scalp(a - tilt * (1. - t), 0.24 * (1. - t) - end * t);
            let n = scalp_normal(p);
            Strand {
                center: p + n * (lift * (PI * t).sin() + 0.69),
                outward: n,
                radius: 0.45 + (radius - 0.45) * (1. - t.powi(2)),
                color: shade * (0.69 + 0.46 * t),
            }
        });
    }
}

// Cover the crown with overlapping arcs that cross the polar UV seam.
// Find the actual head height along each arc instead of using a fixed radius.
fn crown(mesh: &mut Mesh, skull: Face, hair: Vec3, g: Groom, sweep: bool) {
    let mut rng = Dice(g.seed ^ 0xc0ff3e);
    let count = (66. * g.density).round() as usize;
    for i in 0..count {
        let z0 = -63. + 99. * (i as f32 + rng.unit()) / count as f32;
        let x0 = rng.range(-40., -20.);
        let x1 = rng.range(34., 49.);
        let swirl = rng.range(6., 18.);
        let height = g.volume * rng.range(0.84, 1.19) * if sweep { 14.5 } else { 6.1 };
        let shade = hair * rng.range(0.68, 1.39);
        let width = rng.range(1.6, 4.9);
        ribbon(mesh, 13, true, |t| {
            let arch = (PI * t).sin().max(0.);
            let x = (x0 + (x1 - x0) * t) * skull.width;
            let z = z0 + swirl * arch;
            let (mut lo, mut hi) = (1716., 1790.);
            for _ in 0..10 {
                let y = (lo + hi) * 0.5;
                let section = skull.section(y);
                let dz = (2. * z - section.y - section.z) / (section.y - section.z);
                if (x / section.x).powi(2) + dz * dz < 1. {
                    lo = y;
                } else {
                    hi = y;
                }
            }
            let p = vec3(x, lo, z);
            let n = scalp_normal(p);
            Strand {
                center: p + n * (arch.powf(0.8) * height - 1.5),
                outward: n,
                radius: width * (0.027 + arch.powf(0.78)),
                color: shade * (0.58 + 0.52 * arch),
            }
        });
    }
}

fn brows(mesh: &mut Mesh, face: Face, side: f32, hair: Vec3, g: Groom) {
    let mut rng = Dice(g.seed ^ if side > 0. { 0xd732 } else { 0xc167 });
    let eye = face.eye(side);
    let at = |q: f32, height: f32, offset: f32| {
        let x = eye.x + 19.8 * side * q;
        let y = 1687.9 + 3.58 * (1. - (q - 0.34).powi(2)) - 2.46 * q
            + 0.45 * side
            + 4.7 * face.brow * (1. - 0.46 * q)
            + height;
        let n = vec3(x / 84., 0.11, 1.).normalize();
        (vec3(x, y, face.front(x, y)) + offset * n, n)
    };
    let arch = |q: f32| (1. - q * q).max(0.).sqrt() * (1. - 0.41 * q);
    // Soft shadow beneath the shafts, interrupted at the ends of the brow.
    let shade = Vec3::from_array(face.skin).lerp(hair, 0.84);
    ribbon(mesh, 28, true, |t| {
        let q = 1.91 * t - 0.96;
        let (center, outward) = at(q, 0., 0.23);
        Strand {
            center,
            outward,
            radius: 1.33 * arch(q) * g.brows,
            color: shade,
        }
    });
    // Inner hairs grow upwards, then comb sideways and down at the temple.
    let count = (109. * g.brows).ceil() as usize;
    for i in 0..count {
        let q = -0.98 + 1.86 * (i as f32 + rng.unit()) / count as f32;
        let fall = ramp(-1., 0.47, q);
        let h = arch(q) * g.brows;
        let y0 = rng.range(-1.91, 0.67) * h;
        let y1 = h * (1.7 - 2.4 * fall + rng.range(-0.29, 0.97));
        let dq = (0.062 + 0.215 * fall) * rng.range(0.67, 1.34);
        let radius = rng.range(0.11, 0.28);
        let shade = hair * rng.range(0.76, 1.88);
        let lift = rng.range(0.3, 0.88);
        ribbon(mesh, 4, false, |t| {
            let p = q + dq * t;
            let y = y0 + (y1 - y0) * t + 0.54 * (PI * t).sin();
            let (center, outward) = at(p, y, 0.31 + lift * (PI * t).sin() + 0.31 * t);
            Strand {
                center,
                outward,
                radius: radius * (1. - 0.61 * t * t),
                color: shade * (0.7 + 0.52 * t),
            }
        });
    }
}

fn lashes(mesh: &mut Mesh, face: Face, side: f32, hair: Vec3, g: Groom) {
    let mut rng = Dice(g.seed ^ if side > 0. { 0x3145 } else { 0xea51 });
    let eye = face.eye(side);
    for upper in [true, false] {
        let count = if upper { 67 } else { 28 };
        let sign = if upper { 1. } else { -1. };
        for i in 0..count {
            let q = -0.91 + 1.86 * (i as f32 + rng.range(-0.25, 1.25)) / count as f32;
            let (mid, h) = face.lid(q);
            let x = eye.x + side * LID * q;
            let y = mid + sign * (h + 0.21);
            let root = vec3(x, y, face.front(x, y) + if upper { 0.61 } else { 0.23 });
            let scale = (1. - q * q).sqrt().powf(0.6) * (1. + 0.20 * q);
            let length = g.lashes
                * scale
                * if upper {
                    rng.range(3.85, 6.25)
                } else {
                    rng.range(1.3, 2.75)
                };
            let radius = if upper {
                rng.range(0.18, 0.25)
            } else {
                rng.range(0.145, 0.196)
            };
            let fan = (q * 0.54 + rng.range(0.08, 0.30)) * side;
            let tilt = if upper {
                0.54 - 0.83 * face.blink
            } else {
                -0.67
            };
            let shade = hair * rng.range(0.32, 0.74) + vec3(0.003, 0.002, 0.002);
            ribbon(mesh, 5, false, |t| {
                let slope = tilt + sign * (t - 0.5) * 0.63;
                let center = root + length * t * vec3(fan, slope, 0.94 - 0.27 * t);
                // Keep the width axis transverse to the projected curve even
                // when the end of a lifted lash points directly at the eye.
                let outward = vec3(-0.12 * fan, -0.85 * sign, 0.55).normalize();
                let fade = if upper {
                    0.14 * t * t
                } else {
                    0.18 + 0.29 * t * t
                };
                Strand {
                    center,
                    outward,
                    radius: radius * (1. - 0.39 * t.powi(3)),
                    color: shade.lerp(Vec3::from_array(face.skin), fade),
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(face: Face, config: Groom, pose: FacialPose) -> Mesh {
        let mut mesh = Mesh::new(&super::super::motion::joints(face));
        mesh.zone(1);
        mesh.slot = 40;
        build(&mut mesh, face, config, pose).unwrap();
        assert_eq!(mesh.zone, 1);
        assert_eq!(
            mesh.slot,
            if matches!(face.hair, Hair::Shaved) {
                40
            } else {
                43
            }
        );
        mesh
    }

    #[test]
    fn repeatable_card_atlas_and_bounded_geometry() {
        let cfg = Groom {
            seed: u32::MAX,
            density: 1.,
            volume: 1.75,
            flyaways: 1.,
            brows: 1.5,
            lashes: 1.5,
        };
        let face = Face {
            width: 1.12,
            ..Face::default()
        };
        let a = sample(face, cfg, FacialPose::default());
        let b = sample(face, cfg, FacialPose::default());
        assert!((20000..30000).contains(&a.p.len()));
        assert_eq!(a.p, b.p);
        assert_eq!(a.rgb, b.rgb);
        assert_eq!(a.idx, b.idx);
        assert!(a.p.iter().all(|v| v.is_finite()));
        assert!(a.n.iter().all(|n| (n.length_squared() - 1.).abs() < 1e-4));
        assert!(a.idx.iter().all(|&i| (i as usize) < a.p.len()));
        let cards = a.uv.iter().filter(|uv| uv[1] >= 0.46).count();
        assert!(cards > 0 && cards < a.uv.len());
        assert!(a
            .uv
            .iter()
            .all(|[u, v]| (0.5..=1.).contains(u) && (0.3..0.5).contains(v)));
        let c = sample(face, Groom { seed: 1, ..cfg }, FacialPose::default());
        assert_ne!(c.p, a.p);
        assert_eq!(c.uv, a.uv);
        assert_eq!(c.idx, a.idx);
    }

    #[test]
    fn wink_moves_only_the_corresponding_eyelashes_with_stable_topology() {
        let face = Face {
            hair: Hair::Shaved,
            ..Face::default()
        };
        let cfg = Groom {
            brows: 0.,
            ..Groom::default()
        };
        let open = sample(face, cfg, FacialPose::default());
        let wink = sample(
            face,
            cfg,
            FacialPose {
                blink_left: 1.,
                ..FacialPose::default()
            },
        );
        assert_eq!(open.idx, wink.idx);
        assert_eq!(open.uv, wink.uv);
        let mut moved = 0;
        for (a, b) in open.p.iter().zip(&wink.p) {
            if a.x < 0. {
                assert_eq!(a, b);
            } else if a.y - b.y > 0.002 {
                moved += 1;
            }
        }
        assert!(moved > 300);
        let none = sample(face, Groom { lashes: 0., ..cfg }, FacialPose::default());
        assert!(none.p.is_empty());
    }

    #[test]
    fn style_and_density_do_not_reseed_facial_hair() {
        let cfg = Groom::default();
        let face = Face::default();
        let full = sample(face, cfg, FacialPose::default());
        let crop = sample(
            Face {
                hair: Hair::Crop,
                ..face
            },
            Groom {
                density: 0.25,
                ..cfg
            },
            FacialPose::default(),
        );
        let shaved = sample(
            Face {
                hair: Hair::Shaved,
                ..face
            },
            cfg,
            FacialPose::default(),
        );
        assert!(crop.p.len() < full.p.len());
        assert!(full.p.ends_with(&shaved.p));
        assert!(crop.p.ends_with(&shaved.p));
        assert!(Groom {
            density: f32::NAN,
            ..cfg
        }
        .validate()
        .is_err());
        assert!(Groom { lashes: -1., ..cfg }.validate().is_err());
        assert!(serde_json::from_str::<Groom>(r#"{"unknown":true}"#).is_err());
    }
}
