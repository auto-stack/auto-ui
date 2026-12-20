//! Phase-locked tool effects, in tile units relative to the character's feet.
//! A replay can seek to any pose without advancing or resetting a particle pool.
use super::{FacingDir, FishingPhase, Line2d, Polygon2d, Window2dSession};
use std::f32::consts::{PI, TAU};

type Point = [f32; 2];
type Rgb = [f32; 3];

#[derive(Clone, Copy)]
struct Finish {
    tint: Rgb,
    glint: Rgb,
}

const FINISHES: [Finish; 4] = [
    Finish {
        tint: [0.49, 0.64, 0.72],
        glint: [1., 0.94, 0.74],
    },
    Finish {
        tint: [0.04, 0.88, 0.53],
        glint: [1., 0.84, 0.27],
    },
    Finish {
        tint: [1., 0.16, 0.035],
        glint: [1., 0.76, 0.13],
    },
    Finish {
        tint: [0.32, 0.54, 1.],
        glint: [0.77, 1., 1.],
    },
];
const WHITE: Rgb = [1., 1., 0.96];

impl Window2dSession {
    pub(super) fn draw_trade_fx(&self, lines: &mut Vec<Line2d>, polys: &mut Vec<Polygon2d>) {
        let Some((job, tier, facing, phase)) = self.trade_pose() else {
            return;
        };
        let Some(mut origin) = self.active_player_pos() else {
            return;
        };
        origin[1] -= self.player_elev.z * self.map.projection().elev_scale;
        // A live cast can hold one pose for several seconds. The reel timer
        // also advances when the angling mini-game runs independently.
        let clock = if self.fishing.phase == FishingPhase::Idle {
            phase
        } else {
            self.fishing.timer
        };
        let mut fx = Brush {
            origin,
            facing,
            tier: tier.min(FINISHES.len() - 1),
            lines,
            polys,
        };
        fx.paint(job, phase.clamp(0., 1.), clock);
    }
}

struct Brush<'a> {
    origin: Point,
    facing: FacingDir,
    tier: usize,
    lines: &'a mut Vec<Line2d>,
    polys: &'a mut Vec<Polygon2d>,
}

fn offset([x, y]: Point, dx: f32, dy: f32) -> Point {
    [x + dx, y + dy]
}
fn interval(t: f32, lo: f32, hi: f32) -> f32 {
    ((t - lo) / (hi - lo)).clamp(0., 1.)
}
fn pulse(t: f32) -> f32 {
    (PI * t).sin().max(0.)
}
fn rgba([r, g, b]: Rgb, alpha: f32) -> [f32; 4] {
    [r, g, b, alpha.clamp(0., 1.)]
}

impl Brush<'_> {
    // The front and rear sheets shorten the reach of the tool in perspective.
    // Keep gravity vertical even when the side-view sheet is mirrored.
    fn anchor(&self, side: Point, front: Point, back: Point) -> Point {
        match self.facing {
            FacingDir::North => back,
            FacingDir::South => front,
            _ => side,
        }
    }

    fn world(&self, [x, y]: Point) -> Point {
        let x = if self.facing.mirrored_source().1 {
            -x
        } else {
            x
        };
        offset(self.origin, x, y)
    }

    fn stroke<const N: usize>(
        &mut self,
        points: [Point; N],
        width: f32,
        tint: Rgb,
        start: f32,
        end: f32,
    ) {
        if start.max(end) < 0.01 {
            return;
        }
        self.lines.push(Line2d {
            points: points.map(|p| self.world(p)).into(),
            width,
            color_start: rgba(tint, start),
            color_end: rgba(tint, end),
            closed: false,
        });
    }

    fn fill<const N: usize>(&mut self, points: [Point; N], tint: Rgb, alpha: f32) {
        if alpha < 0.01 {
            return;
        }
        self.polys.push(Polygon2d {
            points: points.map(|p| self.world(p)).into(),
            fill_color: rgba(tint, alpha),
            outline_color: [0.; 4],
            outline_width: 0.,
        });
    }

    fn glint(&mut self, at: Point, size: f32, alpha: f32) {
        if alpha < 0.02 {
            return;
        }
        let f = FINISHES[self.tier];
        let r = size * (0.55 + 0.45 * alpha);
        for (scale, opacity) in [(1.6, 0.095), (0.86, 0.24)] {
            self.fill(
                std::array::from_fn::<_, 8, _>(|i| {
                    let (s, c) = (i as f32 * TAU / 8.).sin_cos();
                    offset(at, c * r * scale, s * r * scale)
                }),
                f.tint,
                alpha * opacity,
            );
        }
        for (dx, dy) in [(r * 0.76, 0.), (0., r)] {
            self.stroke(
                [offset(at, -dx, -dy), offset(at, dx, dy)],
                0.024,
                f.glint,
                alpha,
                alpha,
            );
        }
        self.stroke(
            [offset(at, 0., -0.03), offset(at, 0., 0.03)],
            0.054,
            WHITE,
            alpha,
            alpha,
        );
    }

    // Two facets with a shared edge. A narrow facet makes a wood splinter,
    // a wider one reads as a leaf or a small mineral fragment.
    fn chip(
        &mut self,
        at: Point,
        angle: f32,
        len: f32,
        half: f32,
        shade: Rgb,
        lit: Rgb,
        alpha: f32,
    ) {
        let (s, c) = angle.sin_cos();
        let a = offset(at, -len * c, -len * s);
        let b = offset(at, len * c, len * s);
        self.fill([a, offset(at, -s * half, c * half), b], shade, alpha);
        self.fill([a, offset(at, s * half, -c * half), b], lit, alpha);
    }

    // Sweep a tapered ribbon along a quadratic path. All offsets use the
    // curve normal, so the same trail draws a horizontal slash or a downstroke.
    fn sweep(&mut self, [a, b, c]: [Point; 3], age: f32, width: f32) {
        if !(0. < age && age < 1.) {
            return;
        }
        let f = FINISHES[self.tier];
        let begin = interval(age, 0.47, 1.).powi(2);
        let end = 1. - (1. - interval(age, 0., 0.56)).powi(2);
        let alpha = (1. - interval(age, 0.54, 1.)) * interval(age, 0., 0.1);
        let path = |i: usize| {
            let q = i as f32 / 12.;
            let u = begin + (end - begin) * q;
            let v = 1. - u;
            let center: Point =
                std::array::from_fn(|j| v * v * a[j] + 2. * v * u * b[j] + u * u * c[j]);
            let [dx, dy]: Point = std::array::from_fn(|j| v * (b[j] - a[j]) + u * (c[j] - b[j]));
            let k = width * pulse(q) * alpha / dx.hypot(dy).max(0.001);
            (
                offset(center, -dy * k, dx * k),
                offset(center, dy * k, -dx * k),
            )
        };
        let rim: [(Point, Point); 13] = std::array::from_fn(path);
        for (i, pair) in rim.windows(2).enumerate() {
            let (p0, p1) = pair[0];
            let (p2, p3) = pair[1];
            let opacity = alpha * (0.2 + i as f32 * 0.033);
            if i == 0 {
                self.fill([p0, p2, p3], f.tint, opacity);
            } else if i == 11 {
                self.fill([p0, p2, p1], f.tint, opacity);
            } else {
                self.fill([p0, p2, p3, p1], f.tint, opacity);
            }
        }
        self.stroke(rim.map(|v| v.1), 0.033, f.glint, 0., alpha);
        if self.tier > 0 {
            self.stroke(rim.map(|v| v.0), 0.021, WHITE, 0., alpha * 0.82);
        }
    }

    fn accent(&mut self, at: Point, age: f32) {
        if !(0. < age && age < 1.) {
            return;
        }
        let f = FINISHES[self.tier];
        let flare = 1. - interval(age, 0.1, 0.52);
        self.glint(at, 0.118 + 0.022 * self.tier as f32, flare);
        for i in 0..(3 + self.tier) {
            let d = i as f32;
            let q = interval(age, d * 0.024, 0.86 + 0.14 * (d * 1.7).sin().abs());
            let alpha = pulse(q).sqrt();
            if alpha < 0.01 {
                continue;
            }
            let angle = d * 2.4 - 1.1;
            let spin = if self.tier == 1 { q * 1.4 } else { 0. };
            let (s, c) = (angle + spin).sin_cos();
            let radius = 0.10 + (0.62 + 0.14 * (d * 3.5).cos()) * q;
            // Leave a clear space for the face on presentation poses.
            let mut p = offset(at, c * radius, s * radius * 0.66 - 0.16 * q);
            if at[1] < -0.72 && at[0] > 0.5 {
                p[0] = p[0].max(if self.facing == FacingDir::South {
                    0.44
                } else {
                    0.56
                });
            }
            match self.tier {
                0 => self.stroke(
                    [offset(p, -c * 0.14, -s * 0.12), p],
                    0.022,
                    f.glint,
                    0.,
                    alpha,
                ),
                1 => {
                    self.chip(p, q * 2. + angle, 0.09, 0.047, f.tint, f.glint, alpha);
                }
                2 => {
                    let ember = offset(p, 0.12 * (d + q * 7.).sin(), -0.44 * q * q);
                    self.stroke(
                        [
                            offset(ember, -c * 0.13, 0.24),
                            offset(ember, 0.07 * c, 0.108),
                            ember,
                        ],
                        0.056,
                        f.tint,
                        0.,
                        alpha,
                    );
                    self.stroke(
                        [offset(ember, 0., 0.061), ember],
                        0.034,
                        f.glint,
                        alpha,
                        alpha,
                    );
                }
                _ => {
                    let r = 0.104 * alpha;
                    for arm in 0..3 {
                        let (s, c) = (d + arm as f32 * PI / 3. + q * 0.87).sin_cos();
                        self.stroke(
                            [offset(p, -c * r, -s * r), offset(p, c * r, s * r)],
                            0.024,
                            if arm == 0 { f.glint } else { [0.60, 0.81, 1.] },
                            alpha,
                            alpha,
                        );
                    }
                    if i % 2 == 0 {
                        self.glint(p, r, alpha);
                    }
                }
            }
        }
    }

    fn debris(&mut self, job: &str, at: Point, age: f32) {
        if !(0. < age && age < 1.) {
            return;
        }
        for i in 0..6 {
            let d = i as f32;
            let q = interval(age, d * 0.021, 0.8 + 0.04 * d);
            let strength = pulse(q).sqrt();
            if strength < 0.01 {
                continue;
            }
            let spin = d * 2.39 + q * (2. + d * 0.48);
            let speed = 0.45 + 0.4 * (d * 1.71).sin();
            let p = offset(
                at,
                q * speed + 0.18 * (d * 2.4).cos(),
                -q * (1.22 + 0.2 * (d * 2.1).cos()) + 1.37 * q * q,
            );
            match job {
                "lumber" => self.chip(
                    p,
                    spin,
                    0.094,
                    0.034,
                    [0.52, 0.21, 0.04],
                    [1., 0.72, 0.24],
                    strength,
                ),
                "mining" => {
                    self.chip(
                        p,
                        spin,
                        0.096,
                        0.058,
                        [0.15, 0.25, 0.58],
                        [0.36, 0.96, 1.],
                        strength,
                    );
                    if i == 1 || i == 3 {
                        self.glint(p, 0.078, strength);
                    }
                }
                "shore" => {
                    self.stroke(
                        [offset(p, -0.03, 0.), offset(p, 0.03, 0.)],
                        0.057,
                        if i % 2 == 0 {
                            [1., 0.80, 0.4]
                        } else {
                            [0.62, 0.88, 0.99]
                        },
                        strength,
                        strength,
                    );
                }
                "fruit" | "herbs" => {
                    let pink = i % 3 == 0;
                    let (shade, lit) = if pink {
                        ([0.99, 0.29, 0.47], [1., 0.86, 0.79])
                    } else {
                        ([0.17, 0.48, 0.06], [0.83, 1., 0.27])
                    };
                    let flutter = 0.17 * (spin * 1.34).sin();
                    let center = offset(
                        at,
                        flutter + q * (speed - 0.23),
                        if job == "fruit" {
                            q * (0.75 + d * 0.11)
                        } else {
                            -q * (1.57 + 0.47 * speed) + q * q
                        },
                    );
                    self.chip(
                        center,
                        spin,
                        0.087,
                        0.025 + 0.032 * spin.sin().abs(),
                        shade,
                        lit,
                        strength,
                    );
                }
                "cook" => {
                    let p = offset(
                        at,
                        0.19 * (d * 1.8).cos() + q * (speed - 0.5),
                        -q * (1. - q) * (1.5 + 0.2 * d),
                    );
                    let color = if i % 2 == 0 {
                        [1., 0.36, 0.04]
                    } else {
                        [0.42, 0.89, 0.06]
                    };
                    self.chip(p, spin, 0.069, 0.04, color, [1., 0.9, 0.5], strength);
                }
                _ => {}
            }
        }
    }

    fn ripple(&mut self, center: Point, age: f32, size: f32) {
        let r = 0.081 + age * size;
        let f = FINISHES[self.tier];
        let alpha = (1. - age).sqrt();
        for half in [0., PI] {
            let points: [Point; 11] = std::array::from_fn(|i| {
                let (s, c) = (half + i as f32 * 0.27).sin_cos();
                offset(center, c * r, s * r * 0.30)
            });
            self.stroke(points, 0.056, f.tint, alpha * 0.59, 0.);
            self.stroke(points, 0.024, [0.84, 0.99, 1.], alpha, 0.);
        }
    }

    fn fishing(&mut self, t: f32, time: f32) {
        let water = self.anchor([1.64, -0.12], [1.05, -0.39], [1.18, -0.54]);
        if t < 0.22 {
            let tip = if self.tier % 2 == 0 {
                [-0.86, -1.47]
            } else {
                [0.95, -1.62]
            };
            let gleam = self.anchor(tip, [0.37, -1.77], [0.45, -1.82]);
            self.glint(gleam, 0.108, 0.68 + 0.3 * pulse(interval(t, 0., 0.22)));
            return;
        }
        let hooked = t >= 0.48;
        let phase = if hooked { time * 1.65 } else { time * 0.78 };
        let size = if hooked { 0.6 } else { 0.45 };
        for offset in [0., 0.5] {
            self.ripple(water, (phase + offset).fract(), size);
        }
        if hooked {
            for i in 0..5 {
                let d = i as f32;
                let q = (phase + d * 0.32).fract();
                let side = if i % 2 == 0 { 1. } else { -1. };
                let p = offset(
                    water,
                    (0.06 + q * (0.3 + 0.053 * d)) * side,
                    -q * (1. - q) * (0.89 + 0.17 * d),
                );
                self.stroke(
                    [offset(p, side * 0.019, -0.04), p],
                    0.042,
                    [0.69, 0.96, 1.],
                    pulse(q),
                    pulse(q),
                );
            }
            self.accent(water, (phase + 0.12).fract());
        } else {
            self.glint(offset(water, 0.18, 0.), 0.084, pulse(phase.fract()));
        }
    }

    fn paint(&mut self, job: &str, t: f32, clock: f32) {
        if job == "fishing" {
            return self.fishing(t, clock);
        }
        // Tool head at the ready, at full extension, then at contact. The
        // cut and digging poses precede the bouquet and shell reveal.
        let (ready, reach, hit) = match job {
            "lumber" => (
                self.anchor([0.74, -0.7], [0.57, -0.64], [-0.61, -0.70]),
                self.anchor([0.68, -1.68], [-0.58, -1.67], [0.61, -1.73]),
                self.anchor([1.36, -0.15], [0.33, 0.01], [0.85, -0.16]),
            ),
            "mining" => (
                self.anchor([0.69, -0.76], [0.55, -0.68], [-0.62, -0.69]),
                self.anchor([-0.68, -1.63], [-0.1, -1.88], [0.67, -1.76]),
                self.anchor([1.23, -0.08], [0.08, 0.1], [0.89, -0.13]),
            ),
            "combat" => (
                self.anchor([-0.57, -1.35], [-0.9, -0.17], [-0.99, -0.19]),
                self.anchor([0.31, -1.85], [0.72, -1.85], [0.88, -1.98]),
                self.anchor([2.03, -0.79], [1.28, -0.63], [1.39, -0.43]),
            ),
            "fruit" => (
                self.anchor([0.96, -0.84], [0.33, -0.1], [1., -0.18]),
                self.anchor([0.98, -1.8], [0.65, -1.73], [0.7, -1.96]),
                self.anchor([1.19, -0.6], [0.72, -1.39], [0.98, -1.4]),
            ),
            "herbs" => (
                self.anchor([0.65, -0.87], [0.26, -0.7], [0.57, -0.93]),
                self.anchor([1.13, -0.14], [0.08, -0.08], [0.81, -0.13]),
                self.anchor([0.75, -1.1], [0.7, -1.51], [0.71, -1.64]),
            ),
            "shore" => (
                self.anchor([0.71, -1.04], [0.52, -0.51], [0.52, -0.22]),
                self.anchor([1.13, -0.12], [0.18, -0.06], [0.78, -0.11]),
                self.anchor([0.71, -1.32], [0.71, -1.42], [0.65, -1.61]),
            ),
            "cook" => (
                self.anchor([0.93, -0.65], [0.36, -0.62], [0.62, -0.74]),
                self.anchor([1.02, -0.9], [0.69, -1.29], [0.73, -1.48]),
                self.anchor([1.0, -0.88], [0.75, -0.95], [0.85, -1.34]),
            ),
            _ => return,
        };
        let t1 = interval(t, 0., 0.22);
        let t2 = interval(t, 0.22, 0.48);
        self.glint(offset(ready, 0., -t1 * 0.09), 0.084, pulse(t1));
        self.glint(offset(reach, t2 * 0.10, 0.), 0.115, pulse(t2));
        let swing = interval(t, 0.35, 0.76);
        let impact = interval(t, 0.46, 1.);
        let thickness = 0.046 + 0.011 * self.tier as f32;
        match job {
            "lumber" | "mining" => {
                let start = self.anchor([0.64, -1.86], [-0.65, -1.65], [0.62, -1.73]);
                let bend = self.anchor(offset(hit, 0.38, -1.14), [-0.72, -0.26], [1.22, -1.24]);
                self.sweep([start, bend, hit], swing, thickness);
                self.debris(job, hit, impact);
            }
            "combat" => {
                let start = self.anchor([1.04, -1.89], [-1.18, -0.62], [-1.16, -1.62]);
                let high = self.anchor([2.98, -0.71], [0., 0.91], [0.03, -3.22]);
                let end = self.anchor([1.26, 0.39], [1.44, -0.60], [1.41, -1.46]);
                self.sweep([start, high, end], swing, thickness * 1.37);
                if self.tier > 0 {
                    let drift = self.anchor([0.33, 0.], [0., 0.35], [0., -0.43]);
                    self.sweep(
                        [start, offset(high, drift[0], drift[1]), end],
                        interval(t, 0.43, 0.84),
                        0.032,
                    );
                }
            }
            "fruit" => self.debris(job, reach, interval(t, 0.28, 1.)),
            "herbs" | "shore" => {
                let cut = interval(t, 0.2, 0.66);
                if job == "herbs" {
                    self.sweep(
                        [
                            offset(reach, 0.23, -0.48),
                            offset(reach, 0.65, 0.13),
                            offset(reach, -0.43, 0.14),
                        ],
                        cut,
                        thickness,
                    );
                } else if 0. < cut && cut < 1. {
                    self.ripple(reach, cut, 0.41);
                }
                self.debris(job, reach, interval(t, 0.27, 0.88));
            }
            "cook" => {
                self.debris(job, reach, interval(t, 0.15, 0.66));
                for i in 0..3 {
                    let q = interval(t, 0.31 + i as f32 * 0.078, 1.);
                    let steam: [Point; 10] = std::array::from_fn(|k| {
                        let u = k as f32 / 9.;
                        offset(
                            hit,
                            (i as f32 - 1.) * 0.17 + 0.057 * (u * 5.7 + q * 7.).sin(),
                            -q * 0.42 - u * (0.31 + q * 0.42),
                        )
                    });
                    self.stroke(steam, 0.036, [1., 0.97, 0.86], 0.59 * pulse(q), 0.);
                }
            }
            _ => {}
        }
        self.accent(hit, impact);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use FacingDir::{East, North, South, West};

    const JOBS: [&str; 8] = [
        "lumber", "fishing", "fruit", "herbs", "shore", "mining", "combat", "cook",
    ];

    fn sample(
        job: &str,
        tier: usize,
        facing: FacingDir,
        phase: f32,
        clock: f32,
    ) -> (Vec<Line2d>, Vec<Polygon2d>) {
        let mut lines = Vec::new();
        let mut polys = Vec::new();
        Brush {
            origin: [0.; 2],
            facing,
            tier,
            lines: &mut lines,
            polys: &mut polys,
        }
        .paint(job, phase, clock);
        (lines, polys)
    }

    #[test]
    fn effects_are_seekable_and_distinct_across_tiers_and_directions() {
        for job in JOBS {
            let mut seen = Vec::new();
            for tier in 0..4 {
                for facing in [North, South, East, West] {
                    let frame = sample(job, tier, facing, 0.56, 0.56);
                    assert!(!seen.contains(&frame), "{job} {tier} {facing:?}");
                    assert_eq!(frame, sample(job, tier, facing, 0.56, 0.56));
                    seen.push(frame);
                    for time in [0.05, 0.26, 0.37, 0.50, 0.64, 0.74, 0.9] {
                        let (lines, polys) = sample(job, tier, facing, time, time);
                        assert!(lines.len() + polys.len() <= 96);
                        let points = lines
                            .iter()
                            .flat_map(|l| &l.points)
                            .chain(polys.iter().flat_map(|p| &p.points));
                        assert!(points.flatten().all(|v| v.abs() < 3.5));
                    }
                }
            }
        }
    }

    #[test]
    fn fishing_ripples_move_even_while_the_sprite_waits_for_a_bite() {
        for tier in 0..4 {
            let frame = |time| sample("fishing", tier, East, 0.35, time);
            assert_ne!(frame(0.05), frame(0.25));
        }
    }
}
