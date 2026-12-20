//! Adult cuts on the fitted HM08 head. A continuous underlayer and rounded
//! locks carry the silhouette. Only the surface fibres are free to move.
use super::{
    bell, brows, lashes, ramp, ribbon, vec3, Dice, Face, Groom, Hair, Mesh, Sample, Strand, Vec3,
    PI, TAU,
};
use crate::asset3d::human::head::shell_cut;
use serde::{Deserialize, Serialize};
#[path = "skull.rs"]
mod skull;
use skull::{polar, Skull};

#[derive(Default, Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    #[default]
    Part,
    Curl,
    Bun,
    Bob,
    Topknot,
    HalfUp,
}

type Point = (Vec3, Vec3);
fn bezier([a, b, c, d]: [Vec3; 4], t: f32) -> Vec3 {
    let u = 1. - t;
    a * (u * u * u) + b * (3. * t * u * u) + c * (3. * t * t * u) + d * (t * t * t)
}
struct Comb {
    skull: Skull,
    cfg: Groom,
    style: Style,
    hair: Vec3,
    seed: f32,
}
struct Lock {
    path: Vec<Point>,
    radius: f32,
    depth: f32,
    tint: Vec3,
    solid: bool,
}
#[derive(Default)]
struct Locks(Vec<Lock>);
impl Locks {
    fn add(&mut self, n: usize, radius: f32, depth: f32, tint: Vec3, f: impl Fn(f32) -> Point) {
        self.0.push(Lock {
            path: (0..=n).map(|i| f(i as f32 / n as f32)).collect(),
            radius,
            depth,
            tint,
            solid: depth > 0.,
        });
    }
}
fn frame(path: &[Point], i: usize) -> (Vec3, Vec3) {
    let tangent =
        (path[(i + 1).min(path.len() - 1)].0 - path[i.saturating_sub(1)].0).normalize_or(Vec3::Y);
    let x = tangent
        .cross(path[i].1)
        .normalize_or(tangent.any_orthonormal_vector());
    (x, x.cross(tangent))
}
// A common material island keeps the number of UV charts independent of
// density. Convex sections preserve the volume in grazing and back views.
fn tube(
    m: &mut Mesh,
    path: &[Point],
    color: Vec3,
    steps: u32,
    section: impl Fn(f32) -> (f32, f32, f32),
) {
    for (i, &(p, _)) in path.iter().enumerate() {
        let t = i as f32 / (path.len() - 1) as f32;
        let (x, y) = frame(path, i);
        let (w, h, light) = section(t);
        for j in 0..=steps {
            let u = j as f32 / steps as f32;
            let (s, c) = (TAU * u).sin_cos();
            let center = p + x * (w * s) + y * (h * c);
            let n = (x * (s * h) + y * (c * w)).normalize_or(y);
            let a = Sample::new(center, color * (light * (0.89 + 0.11 * c))).add(m, n, [u, t]);
            if i > 0 && j > 0 {
                m.quad(a - steps - 2, a - steps - 1, a, a - 1, false);
            }
        }
    }
}
fn taper(t: f32) -> f32 {
    0.032 + 0.968 * (PI * t).sin().max(0.).powf(0.48)
}
impl Lock {
    fn solid(&self, m: &mut Mesh) {
        if self.solid {
            tube(m, &self.path, self.tint, 6, |t| {
                let w = taper(t);
                (self.radius * w, self.depth * w, 0.54 + 0.48 * w)
            });
        }
    }
    fn fibres(&self, m: &mut Mesh, rng: &mut Dice) {
        let steps = self.path.len() - 1;
        let bias = rng.range(-0.33, 0.33);
        let phase = rng.range(0., TAU);
        let tone = rng.range(1.16, 1.61);
        let width = if self.solid {
            0.62 * self.radius
        } else {
            self.radius
        };
        ribbon(m, steps, width > 0.95, |t| {
            let i = (t * steps as f32).round() as usize;
            let (p, normal) = self.path[i];
            let (x, n) = frame(&self.path, i);
            let s = bias + 0.16 * (phase + TAU * t).sin();
            let w = taper(t);
            let (center, outward) = if self.solid {
                (
                    p + x * (self.radius * s * w)
                        + n * ((1. - s * s).sqrt() * self.depth * w + 0.45),
                    (n + 0.32 * s * x).normalize(),
                )
            } else {
                (p, normal)
            };
            Strand {
                center,
                outward,
                radius: width * (0.24 + 0.76 * w),
                color: self.tint
                    * if self.solid {
                        tone * (0.65 + 0.42 * w)
                    } else {
                        1.
                    },
            }
        });
    }

    // Tapered secondary strands leave their parent lock only in the middle.
    // Root and end stay tucked into the main volume in the rest pose.
    fn flyaway(&self, m: &mut Mesh, rng: &mut Dice) {
        let steps = self.path.len() - 1;
        let offset = rng.range(-0.82, 0.82);
        let lift = rng.range(1.1, 3.2);
        let phase = rng.range(0., TAU);
        ribbon(m, steps, false, |t| {
            let i = (t * steps as f32).round() as usize;
            let (x, n) = frame(&self.path, i);
            let wobble = (phase + 9. * t).sin();
            let s = offset + 0.17 * wobble;
            let arch = (PI * t).sin().max(0.);
            let center = self.path[i].0
                + x * (s * self.radius * taper(t))
                + n * (self.depth * taper(t) + (lift + 0.7 * wobble) * arch);
            Strand {
                center,
                outward: n,
                radius: 0.19 + 0.14 * arch,
                color: self.tint * 1.34,
            }
        });
    }

    fn striation(&self, m: &mut Mesh, rng: &mut Dice) {
        let steps = self.path.len() - 1;
        let offset = rng.range(-0.76, 0.76);
        let width = rng.range(0.34, 0.78);
        let phase = rng.range(0., TAU);
        let color = self.tint * rng.range(0.5, 2.2);
        ribbon(m, steps, false, |t| {
            let i = (t * steps as f32).round() as usize;
            let (x, n) = frame(&self.path, i);
            let s = offset + 0.12 * (phase + 8. * t).sin();
            let w = taper(t);
            let center = self.path[i].0
                + x * (self.radius * s * w)
                + n * (self.depth * (1. - s * s).sqrt() * w + 0.86);
            Strand {
                center,
                outward: (n + s * 0.38 * x).normalize(),
                radius: width * (0.21 + 0.79 * w),
                color,
            }
        });
    }
}

impl Comb {
    fn edge(&self, a: f32) -> f32 {
        let r = a.sin().atan2(a.cos());
        let x = r.abs();
        // Peak at the temples, carved over the pinna, soft point at the nape.
        let hairline = 0.53 - 0.047 * bell(r - 0.06, 0.18) + 0.041 * bell(x - 0.6, 0.19)
            - 0.25 * ramp(0.54, 1.11, x)
            - 0.33 * ramp(1.02, 1.41, x)
            - 0.185 * bell(x - 1.335, 0.092)
            + 0.067 * bell(x - 1.62, 0.175)
            - 0.69 * ramp(1.80, 2.65, x);
        let variation =
            0.013 * (7. * r + self.seed).sin() + 0.009 * (17. * r).cos() + 0.008 * (29. * r).sin();
        hairline
            + variation
            + match self.style {
                Style::Topknot => 0.025 * bell(x, 0.84),
                Style::Curl => -0.038 * bell(x, 0.79),
                Style::Bob | Style::HalfUp => -0.078 * bell(x - 1., 0.50),
                _ => 0.,
            }
    }
    fn part(&self) -> f32 {
        match self.style {
            Style::Part => 0.42,
            Style::Bob => -0.26,
            Style::HalfUp => 0.028,
            _ => 0.,
        }
    }
    fn cap(&self, m: &mut Mesh) {
        let vol = self.cfg.volume;
        shell_cut(
            m,
            96,
            16,
            false,
            |_, _, u, t| {
                let a = u - PI;
                let lat = self.edge(a);
                let d = polar(a, lat + (PI * 0.5 - 0.009 - lat) * t);
                let part = if matches!(self.style, Style::Part | Style::Bob | Style::HalfUp) {
                    bell(d.x - self.part() * ramp(-0.4, 0.6, d.z), 0.055) * ramp(-0.57, 0.42, d.z)
                } else {
                    0.
                };
                let root = ramp(0., 0.122, t);
                let flow = 0.4 * (a * 21. + 7. * t).cos() + 0.41 * (a * 13. - t * 9.).sin();
                let crown = ramp(0., 0.92, d.y);
                let h = (1. - part * 0.83) * vol * (2.2 + 4.0 * crown + flow * (1. - t)) * root
                    - 2.8 * (1. - root)
                    + 0.88;
                let p = self.skull.point(d, h).0;
                let base = 0.45 + 0.2 * root + 0.15 * flow;
                Sample::new(p, self.hair * (base - 0.16 * part))
            },
            |_, _| false,
        );
    }

    // Follow the curve of the ear and wisps along the natural hairline.
    fn temples(&self, out: &mut Locks, rng: &mut Dice) {
        let n = (150. * self.cfg.density).round() as usize;
        for i in 0..n {
            let a = TAU * (i as f32 + rng.unit()) / n as f32 - PI;
            let shift = a.signum() * rng.range(0.045, 0.145);
            let length = rng.range(0.08, 0.26);
            let shade = self.hair * rng.range(0.7, 1.11);
            let step = rng.range(-0.022, 0.026);
            let edge = self.edge(a) + step;
            let depth = rng.range(2., 4.6);
            out.add(5, rng.range(0.89, 2.1), 0., shade, |t| {
                let d = polar(a + shift * t, edge + t * length);
                self.skull.point(d, 0.15 + depth * (PI * t).sin() + 5. * t)
            });
        }
        for side in [-1., 1.] {
            for j in 0..8 {
                let a = side * (1.226 + 0.024 * j as f32);
                let end = self.edge(a) - rng.range(0.05, 0.12);
                let width = rng.range(0.58, 1.65);
                out.add(7, width, 0., self.hair * rng.range(0.6, 1.18), |t| {
                    self.skull.point(
                        polar(a - side * 0.088 * (1. - t), 0.20 * (1. - t) + end * t),
                        2. + 2.8 * (PI * t).sin(),
                    )
                });
            }
        }
    }

    // Partings are curves from the forehead towards the crown. A crosswise
    // wave combs away from this line, with more lift on the long side.
    fn parted(&self, out: &mut Locks, rng: &mut Dice) {
        let g = self.cfg;
        let n = (20. + 10. * g.density) as usize;
        let part = self.part();
        for side in [-1., 1.] {
            let heavy = side * part <= 0.;
            for i in 0..n {
                let q = (i as f32 + rng.range(0.04, 0.8)) / n as f32;
                let front = bell(q, 0.24);
                let lambda = 0.59 + 2.77 * q;
                let root = part * ramp(-0.48, 0.67, lambda.cos()) + side * rng.range(-0.016, 0.019);
                let arc = rng.range(0.86, 1.13);
                let lift = g.volume * arc * (7.6 + front * if heavy { 7.2 } else { 4.1 });
                let sweep = if heavy { 0.65 } else { 0.46 };
                let end = rng.range(0.97, 1.48);
                let width = rng.range(5.7, 10.2);
                let fall = if heavy { 0.24 } else { 0.03 };
                let twist = rng.range(0.03, 0.085);
                out.add(
                    14,
                    width,
                    rng.range(3.6, 5.6),
                    self.hair * rng.range(0.82, 1.29),
                    |t| {
                        let phi = root * (1. - t) + side * end * t;
                        let a = lambda
                            + front * (sweep * t * t - fall * (PI * t).sin())
                            + 0.08 * t
                            + twist * (TAU * t + lambda * 4.).sin();
                        let (x, c) = phi.sin_cos();
                        let d = vec3(x, c * a.sin(), c * a.cos());
                        let bulge = (PI * t).sin().max(0.).powf(0.65);
                        let height = 2.8 + lift * bulge + 0.65 * t;
                        self.skull.point(d, height)
                    },
                );
            }
            // Staggered short pieces below the wave, combed diagonally
            // over the temple. They ease the transition into the sideburns.
            for i in 0..19 {
                let q = i as f32 / 18.;
                let a0 = 0.53 + 0.17 * q + rng.range(-0.036, 0.036);
                let a1 = 0.51 + 0.51 * q + rng.range(-0.028, 0.028);
                let droop = if heavy { 0.191 } else { 0.11 };
                let end = side * (1.09 + 0.36 * q + rng.range(-0.076, 0.09));
                let height = g.volume * rng.range(6.2, 12.);
                let start = part + rng.range(-0.03, 0.04);
                let width = rng.range(2.1, 4.4);
                out.add(
                    13,
                    width,
                    width * 0.62,
                    self.hair * rng.range(0.75, 1.32),
                    |t| {
                        let phi = start * (1. - t) + end * t;
                        let (x, c) = phi.sin_cos();
                        let arch = (PI * t).sin();
                        let lambda = a0 * (1. - t) + a1 * t - droop * arch * (1. - q) - 0.21 * t
                            + 0.045 * (t * TAU).sin();
                        let d = vec3(x, c * lambda.sin(), c * lambda.cos());
                        self.skull.point(d, 2.9 + height * arch)
                    },
                );
            }
        }
        for i in 0..32 {
            let a = PI * 0.5 + (i as f32 + rng.unit()) * PI / 32.;
            let theta = self.edge(a) + rng.range(-0.03, 0.05);
            let w = rng.range(5.1, 9.);
            out.add(10, w, 2.4, self.hair * rng.range(0.65, 1.05), |t| {
                let d = polar(a + 0.31 * (1. - t), 0.62 * (1. - t) + theta * t);
                self.skull.point(d, 1.7 + 6. * g.volume * (PI * t).sin())
            });
        }
    }

    fn curls(&self, out: &mut Locks, rng: &mut Dice) {
        let n = (96. + 62. * self.cfg.density) as usize;
        for i in 0..n {
            let a = i as f32 * 2.3999631;
            let q = i as f32 / n as f32;
            let theta = self.edge(a.abs());
            let d = polar(a, theta + (PI * 0.5 - theta) * (1. - (1. - q).sqrt()));
            let x = vec3(a.cos(), 0., -a.sin());
            let y = d.cross(x);
            let radius = rng.range(0.053, 0.131);
            let volume =
                self.cfg.volume * rng.range(7.2, 13.2) * (0.48 + 0.72 * ramp(-0.06, 0.8, d.y));
            let phase = rng.range(0., TAU);
            let arc = rng.range(2.9, 4.7);
            out.add(
                11,
                rng.range(4.6, 8.3),
                3.7,
                self.hair * rng.range(0.72, 1.32),
                |t| {
                    let angle = phase + t * arc;
                    let v = d
                        + radius * (x * angle.sin() + y * angle.cos()) * (1.12 - 0.49 * t)
                        + 0.27 * t * (x * 0.55 + y * 0.83);
                    self.skull.point(v, 1.4 + volume * (PI * t).sin())
                },
            );
        }
    }
    fn gathered(&self, out: &mut Locks, rng: &mut Dice) {
        let n = (59. + 31. * self.cfg.density) as usize;
        let high = self.style == Style::Topknot;
        let goal = if high {
            vec3(0., 1., -0.33)
        } else {
            vec3(0., 0.90, -0.71)
        };
        for i in 0..n {
            let a = TAU * (i as f32 + rng.range(0., 0.63)) / n as f32 - PI;
            let d = polar(a, self.edge(a) + rng.range(0.004, 0.054));
            let front = bell(a, 0.92);
            let offset = if high {
                0.105 * front
            } else {
                0.144 * (a * 2.3).tanh() * front
            };
            let width = rng.range(4.2, 7.4);
            let h = self.cfg.volume * rng.range(6.4, 10.) * (1. + 0.43 * front);
            let curviness = rng.range(0.019, 0.061);
            out.add(
                13,
                width,
                rng.range(2.1, 3.8),
                self.hair * rng.range(0.82, 1.24),
                |t| {
                    let arch = (PI * t).sin();
                    let dir = d.lerp(goal, t)
                        + Vec3::X * (offset * arch)
                        + vec3(a.cos(), 0., -a.sin())
                            * (curviness * arch * (TAU * t + a * 5.).sin());
                    self.skull
                        .point(dir, -0.73 + 2.9 * ramp(0., 0.075, t) + h * arch + 5.7 * t)
                },
            );
        }
    }

    fn cascades(&self, out: &mut Locks, rng: &mut Dice) {
        let bob = self.style == Style::Bob;
        let tail = self.style == Style::Topknot;
        let n = if tail { 24 } else { 49 };
        let w = self.skull.width();
        for i in 0..n {
            let a = if tail {
                TAU * i as f32 / n as f32
            } else {
                1.02 + (TAU - 2.04) * (i as f32 + rng.range(0., 0.65)) / n as f32
            };
            let (s, c) = a.sin_cos();
            let side = s.signum();
            let edge = bell(c - 0.45, 0.38);
            let braid = if bob { 1. } else { 0. };
            let end = if bob {
                rng.range(1569., 1584.) - edge * 12.
            } else {
                rng.range(1220., 1390.)
            };
            let fall = if tail { 0.38 } else { 0.89 };
            let offset = rng.range(17., 31.);
            let path = if tail {
                [
                    vec3(14. * s, 1800., -47. + 12. * c),
                    vec3(28. * s + 9., 1782., -211. + 19. * c),
                    vec3(33. * s - 16., 1533., -175. + 23. * c),
                    vec3(23. * s - 51., end, -183. + c * 22.),
                ]
            } else if bob {
                [
                    self.skull.point(polar(a, 0.88), 5.).0,
                    vec3((w + offset) * s, 1718., -8. + c * 143.),
                    vec3((w + offset + 8.) * s, 1622., -3. + c * 130.),
                    vec3(s * (w + 1. + offset * 0.34), end, 4. + c * 110. + edge * 9.),
                ]
            } else {
                [
                    self.skull.point(polar(a, 0.74), 2.).0,
                    vec3((w + 35.) * s, 1706., -16. + c * 162.),
                    vec3(s * (w + 37.), 1532., -179. + 21. * c),
                    vec3(85. * s + side * edge * 19., end, -167. + c * 42.),
                ]
            };
            let phase = rng.range(0., TAU);
            let r = rng.range(7., 13.) * if tail { 0.76 } else { 1. };
            let color = self.hair * rng.range(0.69, 1.23);
            out.add(if bob { 15 } else { 20 }, r, 0.64 * r, color, |t| {
                let mut p = bezier(path, t);
                let wave = (PI * t).sin();
                p.x += fall * wave * (phase + 9. * t).sin() * (6. - 3. * braid);
                p.z += wave * (phase + 8.4 * t).cos() * (5. - 3. * braid);
                let n = vec3(s, 0.42 * (1. - t), c).normalize();
                (p, n)
            });
        }
    }

    fn tendrils(&self, out: &mut Locks, rng: &mut Dice) {
        let long = self.style == Style::HalfUp;
        for side in [-1., 1.] {
            let w = self.skull.width();
            for i in 0..if long { 8 } else { 4 } {
                let a = side * rng.range(0.93, 1.19);
                let root = self.skull.point(polar(a, self.edge(a) + 0.09), 2.).0;
                let z = rng.range(31., 57.);
                let end = if long {
                    rng.range(1543., 1648.)
                } else if self.style == Style::Topknot {
                    rng.range(1563., 1638.)
                } else {
                    rng.range(1601., 1651.)
                };
                let path = [
                    root,
                    vec3(side * (w + 15.), 1712., z + 11.),
                    vec3(side * (w + 8.), 1648., z - 19.),
                    vec3(side * (w - 10.), end, z + 14.),
                ];
                let r = if i < 2 {
                    rng.range(1.6, 3.7)
                } else {
                    rng.range(0.54, 1.34)
                };
                let n = vec3(0.7 * side, 0., 0.71).normalize();
                out.add(
                    13,
                    r,
                    if i < 2 { 1.6 } else { 0. },
                    self.hair * rng.range(0.72, 1.25),
                    |t| (bezier(path, t), n),
                );
            }
        }
    }

    fn knot(&self, m: &mut Mesh, out: &mut Locks, rng: &mut Dice) {
        let high = self.style == Style::Topknot;
        let plain = self.style == Style::Bun;
        let center = if high {
            vec3(0., 1813., -46.)
        } else if plain {
            vec3(0., 1811., -68.)
        } else {
            vec3(0., 1807., -62.)
        };
        let radii = (if high {
            vec3(31., 39., 30.)
        } else if plain {
            vec3(44., 39., 42.)
        } else {
            vec3(36., 32., 33.)
        }) * self.cfg.volume.clamp(0.86, 1.25);
        m.oval(
            center / 1000.,
            radii / 1000.,
            (self.hair * 0.61).to_array(),
            24,
            14,
        );
        for i in 0..23 {
            let a = TAU * i as f32 / 23.;
            let r = rng.range(4., 7.);
            out.add(14, r, 3.4, self.hair * rng.range(0.89, 1.4), |t| {
                let b = a + 2.21 * t;
                let dir = polar(b, -1.47 + 2.94 * t);
                (center + dir * (radii + Vec3::splat(1.55)), dir)
            });
        }
        if plain {
            return;
        }
        // Turned jade hairpin, brass ferrules and a suspended pearl.
        let gold = vec3(0.91, 0.50, 0.105);
        let jade = vec3(0.13, 0.58, 0.44);
        let ivory = vec3(0.93, 0.94, 0.84);
        let pin = |d: f32| center + vec3(d, d * 0.23 + 2., 12.);
        let axis: Vec<_> = (0..=12)
            .map(|i| (pin(-73. + 12. * i as f32), Vec3::Z))
            .collect();
        tube(m, &axis, if high { jade } else { gold }, 10, |t| {
            (0.18 + 2.27 * t.sqrt(), 0.18 + 2.27 * t.sqrt(), 1.)
        });
        for a in [0., 0.94] {
            let base = center + Vec3::Y * (-radii.y * 0.55 + 9. * a);
            let path: Vec<_> = (0..=36)
                .map(|i| {
                    let n = polar(TAU * i as f32 / 36., 0.);
                    (base + n * (radii + Vec3::splat(2.8)), n)
                })
                .collect();
            tube(m, &path, if high { gold } else { jade }, 6, |_| {
                (1.55, 1.55, 1.)
            });
        }
        for (d, r, color) in [
            (52., 3.8, gold),
            (62., 6.7, jade),
            (69., 3., gold),
            (73., 3.8, ivory),
        ] {
            m.oval(
                pin(d) / 1000.,
                Vec3::splat(r / 1000.),
                color.to_array(),
                10,
                7,
            );
        }
        if !high {
            let link = pin(62.);
            let chain: Vec<_> = (0..=10)
                .map(|i| (link - Vec3::Y * (5. * i as f32), Vec3::Z))
                .collect();
            tube(m, &chain, gold, 6, |_| (0.76, 0.76, 1.));
            for (y, r, col) in [(17., 2.5, ivory), (34., 2.6, gold), (49., 4.3, jade)] {
                m.oval(
                    (link - Vec3::Y * y) / 1000.,
                    vec3(r, r * 1.32, r) / 1000.,
                    col.to_array(),
                    10,
                    7,
                );
            }
        }
    }
}

pub(super) fn build(m: &mut Mesh, face: Face, cfg: Groom, style: Style) -> Result<(), String> {
    cfg.validate()?;
    let hair =
        Vec3::from_array(face.hair_color).clamp(vec3(0.005, 0.004, 0.004), Vec3::splat(0.93));
    let mut locks = Locks::default();
    let mut rng = Dice(cfg.seed ^ 0x31ab8d45);
    if !matches!(face.hair, Hair::Shaved) {
        let c = Comb {
            skull: Skull::fit(m)?,
            cfg,
            style,
            hair,
            seed: rng.range(-PI, PI),
        };
        c.cap(m);
        match style {
            Style::Part => c.parted(&mut locks, &mut rng),
            Style::Curl => c.curls(&mut locks, &mut rng),
            Style::Bob => {
                c.parted(&mut locks, &mut rng);
                c.cascades(&mut locks, &mut rng);
            }
            Style::Bun | Style::Topknot | Style::HalfUp => {
                c.gathered(&mut locks, &mut rng);
                c.knot(m, &mut locks, &mut rng);
                if style != Style::Bun {
                    c.cascades(&mut locks, &mut rng);
                }
                c.tendrils(&mut locks, &mut rng);
            }
        }
        c.temples(&mut locks, &mut rng);
        for lock in &locks.0 {
            lock.solid(m);
        }
    }
    m.chart();
    let (zone, slot) = (m.zone, m.slot);
    m.zone(4);
    let first = m.p.len();
    for lock in &locks.0 {
        lock.fibres(m, &mut rng);
    }
    let mut loose = Dice(cfg.seed ^ 0x61e249b7);
    for lock in &locks.0 {
        if lock.solid && lock.radius > 4. {
            lock.striation(m, &mut loose);
        }
        if lock.solid && loose.unit() < cfg.flyaways {
            lock.flyaway(m, &mut loose);
        }
    }
    if first < m.p.len() {
        m.hair = Some(first..m.p.len());
    }
    // HM08's rim binder reads these shared brow/eyelash rows directly.
    for side in [-1., 1.] {
        if cfg.brows > 0. {
            brows(m, face, side, hair, cfg);
        }
        if cfg.lashes > 0. {
            lashes(m, face, side, hair, cfg);
        }
    }
    m.chart();
    m.zone = zone;
    m.slot = slot;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asset3d::human::{base, dynamics, look::Look, motion, Profile};

    #[test]
    fn native_styles_leave_mobile_fibres_between_rigid_locks_and_brows() {
        let base_mesh = base::BaseMesh::default();
        for hair in [
            Style::Part,
            Style::Curl,
            Style::Bun,
            Style::Bob,
            Style::Topknot,
            Style::HalfUp,
        ] {
            let profile = Profile {
                native_face: true,
                look: Some(Look {
                    hair,
                    ..Default::default()
                }),
                base_mesh: Some(base_mesh),
                groom: Some(Groom::default()),
                dynamics: Some(Default::default()),
                ..Default::default()
            };
            let mut mesh = Mesh::new(&motion::joints(profile.face));
            base::append(&mut mesh, profile, base_mesh).unwrap();
            mesh.compact();
            let face = mesh.regions.iter().find(|r| r.name == "face_skin").unwrap();
            let fibres = mesh.hair.clone().unwrap();
            assert!(fibres.start > face.first && fibres.end < face.first + face.count);
            assert!(mesh.uv[fibres.clone()]
                .iter()
                .all(|[u, v]| (0.5..=1.).contains(u) && (0.46..0.5).contains(v)));
            assert!(mesh.p[face.first..fibres.end].iter().all(|v| v.is_finite()));
            assert!(mesh.n[face.first..fibres.end]
                .iter()
                .all(|v| (v.length_squared() - 1.).abs() < 0.001));
            assert!(dynamics::prepare(&mesh, profile).unwrap().is_some());
            let reaches_back = mesh.p[fibres].iter().any(|v| v.z < -0.1 && v.y < 1.45);
            assert_eq!(reaches_back, matches!(hair, Style::Topknot | Style::HalfUp));
        }
    }
}
