//! Outdoor particles in the world pass. Each cell has its own deterministic
//! clock and placement, so camera pans, Studio previews and scripted captures
//! do not need a persistent simulation or a warm-up period.
use super::{
    Line2d, Polygon2d, PropDoc, Season, WaterReflectionRegion, Weather, Wind2d, Window2dSession,
};
use std::f32::consts::TAU;

type Point = [f32; 2];
type Color = [f32; 4];

struct Field<'a> {
    view: [f32; 4],
    time: f32,
    weather: Weather,
    season: Option<Season>,
    dusk: bool,
    wind: &'a Wind2d,
    water: &'a [WaterReflectionRegion],
    props: &'a [PropDoc],
}

impl Window2dSession {
    pub(super) fn draw_accents(&self, lines: &mut Vec<Line2d>) {
        use super::world_art::Accent;
        for prop in &self.props {
            let Some(kind) = self.world_art.accents.get(&prop.id) else {
                continue;
            };
            let [x, y] = prop.world_pos;
            let [w, h] = prop.size;
            if x < self.cam.left - w
                || x > self.cam.left + self.cam.width + w
                || y < self.cam.top - h
                || y > self.cam.top + self.cam.height + h + 1.
            {
                continue;
            }
            let time = self.elapsed_sec + 1.7 * x + 0.45 * y;
            match kind {
                Accent::Glint => {
                    let t = time * 0.64;
                    let seed = t.floor() as u32;
                    let a = (t.fract() * TAU).sin().max(0.).powi(3);
                    let px = x + w * (random(seed) - 0.5) * 0.48;
                    let py = y - h * random(seed ^ 47) * 0.25;
                    let c = [0.79, 1., 1., a * 0.88];
                    let r = a * 0.107;
                    if r > 0.01 {
                        stroke(lines, [px - r, py], [px + r, py], 0.023, c, c);
                        stroke(lines, [px, py - r * 1.4], [px, py + r * 1.4], 0.023, c, c);
                        fleck(lines, px, py, 0.028, c);
                    }
                }
                Accent::Steam => {
                    for k in 0..9 {
                        let t = (time * 0.63 + k as f32 / 9.).fract();
                        let a = 0.25 * (t * std::f32::consts::PI).sin();
                        let px = x - w * 0.07 + (t * 8. - time * 2.).sin() * (0.015 + 0.09 * t);
                        fleck(
                            lines,
                            px,
                            y - h * 0.21 - t * 0.93,
                            0.039 + 0.045 * t,
                            [1., 0.95, 0.86, a],
                        );
                    }
                }
                Accent::Embers => {
                    for k in 0..5 {
                        let t = (time * 0.74 + 0.2 * k as f32).fract();
                        let px = x + (time * 1.7 + k as f32 * 5.).sin() * (0.08 + t * 0.12);
                        fleck(
                            lines,
                            px,
                            y + h * 0.23 - 0.88 * t,
                            0.021,
                            [1., 0.49, 0.09, 0.93 * (1. - t)],
                        );
                    }
                }
            }
        }
    }

    pub(super) fn draw_atmosphere(&self, lines: &mut Vec<Line2d>, polys: &mut Vec<Polygon2d>) {
        Field {
            view: [self.cam.left, self.cam.top, self.cam.width, self.cam.height],
            time: self.elapsed_sec,
            weather: self.clock.weather,
            season: self.environment.seasonal.then_some(self.clock.season),
            dusk: self.is_dusk,
            wind: &self.environment.wind,
            water: &self.postfx_cfg.water_regions,
            props: &self.props,
        }
        .draw(lines, polys);
    }
}

// Integer mixing avoids the banding of placing the particles at successive
// multiples of a constant. The upper 24 bits give an exact f32 fraction.
fn random(mut seed: u32) -> f32 {
    seed = (seed ^ (seed >> 16)).wrapping_mul(0x7feb352d);
    seed = (seed ^ (seed >> 15)).wrapping_mul(0x846ca68b);
    ((seed ^ (seed >> 16)) >> 8) as f32 / 16_777_216.0
}

fn stroke(lines: &mut Vec<Line2d>, a: Point, b: Point, width: f32, start: Color, end: Color) {
    lines.push(Line2d {
        points: vec![a, b],
        width,
        color_start: start,
        color_end: end,
        closed: false,
    });
}

fn fleck(lines: &mut Vec<Line2d>, x: f32, y: f32, r: f32, color: Color) {
    stroke(lines, [x - r, y], [x + r, y], 2.0 * r, color, color);
}

struct Mote {
    anchor: Point,
    age: f32,
    depth: f32,
    phase: f32,
    wind: Point,
}

impl Field<'_> {
    fn visible(&self, [x, y]: Point) -> bool {
        let [l, t, w, h] = self.view;
        x > l - 0.6 && y > t - 0.6 && x < l + w + 0.6 && y < t + h + 0.6
    }

    fn draw(&self, lines: &mut Vec<Line2d>, polys: &mut Vec<Polygon2d>) {
        let breeze = self.weather == Weather::Breeze;
        // Distance in tiles, cycles per second. Zoomed-out map views get a
        // coarser lattice to cap work independently of the size of the map.
        let (spacing, rate): (f32, f32) = match self.weather {
            Weather::Rain => (0.95, 1.55),
            Weather::Snow => (1.14, 0.245),
            _ if self.season.is_none() => return,
            _ if breeze => (2.5, 0.26),
            _ if self.season == Some(Season::Summer) && !self.dusk => (5.6, 0.15),
            _ => (3.4, 0.17),
        };
        let [left, top, w, h] = self.view;
        let spacing = spacing.max(w / 34.0).max(h / 24.0);
        let first = |v: f32| (v / spacing).floor() as i32;
        // Anchors are landing sites. Include the cells whose flight paths
        // intersect the viewport even when the sites themselves are offscreen.
        for row in first(top - 3.8)..=first(top + h + 8.0) {
            for col in first(left - 6.0)..=first(left + w + 6.0) {
                let id = (col as u32).wrapping_mul(0x9e3779b9)
                    ^ (row as u32).wrapping_mul(0x85ebca6b)
                    ^ 0x710a2445;
                let cycle = self.time * rate * (0.8 + 0.4 * random(id)) + random(id ^ 0x139f);
                let seed = id ^ (cycle.floor() as u32).wrapping_mul(0xb5297a4d);
                let anchor = [
                    (col as f32 + random(seed ^ 0xa17d)) * spacing,
                    (row as f32 + random(seed ^ 0xe2b3)) * spacing,
                ];
                let phase = random(seed ^ 0x394d) * TAU;
                let gust =
                    (self.wind.speed * self.time + anchor[0] * 0.43 + anchor[1] * 0.58).sin();
                let force = (if breeze { 1.7 } else { 1.0 })
                    * (1.0 + gust * self.wind.gust.clamp(0., 1.) * 0.32);
                let p = Mote {
                    anchor,
                    age: cycle.fract(),
                    depth: random(seed ^ 0xa021),
                    phase,
                    wind: self
                        .wind
                        .velocity_at(anchor)
                        .map(|v| (v * force).clamp(-0.36, 0.36)),
                };
                match self.weather {
                    Weather::Rain => self.rain(p, lines),
                    Weather::Snow => self.snow(p, lines),
                    _ => self.drift(p, lines, polys),
                }
            }
        }
    }

    fn rain(&self, p: Mote, lines: &mut Vec<Line2d>) {
        let [x, y] = p.anchor;
        let fall = 0.74;
        let d = p.depth;
        if p.age < fall {
            let slope = p.wind[0] * 1.55;
            let height = (1.0 - p.age / fall) * (4.4 + d * 2.5);
            let tip = [x - slope * height, y - height];
            if !self.visible(tip) {
                return;
            }
            let len = (0.16 + d * 0.29) * (1.0 + p.wind[1]);
            let alpha = (0.24 + d * 0.38) * (p.age * 10.0).min(1.0);
            stroke(
                lines,
                [tip[0] - slope * len, tip[1] - len],
                tip,
                0.013 + d * 0.017,
                [0.45, 0.74, 1.0, alpha * 0.06],
                [0.75, 0.9, 1.0, alpha],
            );
            return;
        }
        if !self.visible(p.anchor) {
            return;
        }
        let wet = self
            .water
            .iter()
            .any(|r| x >= r.min[0] && x <= r.max[0] && y >= r.min[1] && y <= r.max[1]);
        // Keep ground contacts off roofs and large canopies.
        if (!wet && d < 0.48)
            || self.props.iter().any(|prop| {
                (x - prop.world_pos[0]).abs() < prop.size[0] * 0.47
                    && (y - prop.world_pos[1]).abs() < prop.size[1] * 0.47
            })
        {
            return;
        }
        let age = (p.age - fall) / (1.0 - fall);
        let r = 0.035 + age * if wet { 0.32 } else { 0.135 };
        let alpha = (1.0 - age) * if wet { 0.85 } else { 0.54 };
        let light = [0.8, 0.94, 1.0, alpha];
        lines.push(Line2d {
            points: (0..10)
                .map(|i| {
                    let (s, c) = (i as f32 * TAU / 10.0).sin_cos();
                    [x + r * c, y + r * 0.4 * s]
                })
                .collect(),
            width: 0.02,
            color_start: light,
            color_end: [0.6, 0.78, 1., alpha * 0.52],
            closed: true,
        });
        if age < 0.65 {
            for dir in [-1., 1.] {
                let h = age * (0.65 - age) * (1.0 + dir * 0.32);
                fleck(lines, x + dir * r, y - h, 0.019, light);
            }
        }
    }

    fn snow(&self, p: Mote, lines: &mut Vec<Line2d>) {
        let remaining = 1.0 - p.age;
        let swirl = (self.time * (1.2 + p.depth) + p.phase).sin();
        let x = p.anchor[0] - remaining * p.wind[0] * 11.0 + 0.25 * swirl;
        let y = p.anchor[1] - remaining * (4.0 + p.depth * 2.0 + p.wind[1] * 2.0);
        if !self.visible([x, y]) {
            return;
        }
        let fade = (p.age.min(remaining) * 7.0).min(1.0);
        let a = (0.48 + 0.48 * p.depth) * fade;
        let white = [0.92, 0.98, 1., a];
        let r = 0.013 + p.depth * 0.024;
        if p.depth > 0.81 {
            let arm = r * (1.65 + 0.45 * swirl);
            stroke(lines, [x - arm, y], [x + arm, y], r, white, white);
            stroke(lines, [x, y - arm], [x, y + arm], r, white, white);
        }
        fleck(lines, x, y, r, white);
    }

    fn drift(&self, p: Mote, lines: &mut Vec<Line2d>, polys: &mut Vec<Polygon2d>) {
        let Some(season) = self.season else { return };
        let t = self.time + p.phase;
        let fade = (p.age.min(1. - p.age) * 5.0).min(1.0);
        let x = p.anchor[0] + p.wind[0] * (p.age - 0.5) * 14.0 + t.sin() * 0.43;
        let y = p.anchor[1] + p.wind[1] * (p.age - 0.5) * 5.0;
        if season == Season::Summer || (self.dusk && season != Season::Winter && p.depth < 0.4) {
            let y = y + (t * 1.7).cos() * 0.2;
            if !self.visible([x, y]) {
                return;
            }
            if self.dusk {
                let pulse = (0.55 + 0.45 * (self.time * 2.4 + p.phase).sin()) * fade;
                // Feathered halo with a tiny warm core.
                for (r, a) in [(0.18, 0.065), (0.105, 0.15), (0.056, 0.32)] {
                    polys.push(Polygon2d {
                        points: (0..8)
                            .map(|i| {
                                let (s, c) = (i as f32 * TAU / 8.0).sin_cos();
                                [x + r * c, y + r * s]
                            })
                            .collect(),
                        fill_color: [0.85, 1.0, 0.18, a * pulse],
                        outline_width: 0.,
                        outline_color: [0.; 4],
                    });
                }
                fleck(lines, x, y, 0.025, [1., 1., 0.62, pulse]);
            } else {
                let flap = (t * 14.0).sin().abs();
                for dir in [-1., 1.] {
                    let tip = [x + dir * (0.024 + flap * 0.082), y - 0.092 + 0.05 * flap];
                    stroke(
                        lines,
                        [x, y],
                        tip,
                        0.041,
                        [0.96, 0.43, 0.03, fade],
                        [1., 0.95, 0.52, fade],
                    );
                }
                fleck(lines, x, y, 0.022, [0.26, 0.08, 0.01, fade]);
            }
            return;
        }
        let y = y + (p.age - 0.5) * 3.7 + 0.18 * (t * 2.0).sin();
        if !self.visible([x, y]) {
            return;
        }
        let d = p.depth;
        if season == Season::Winter {
            fleck(
                lines,
                x,
                y,
                0.022,
                [0.75, 0.95, 1.0, fade * (0.4 + 0.38 * t.sin())],
            );
            return;
        }
        // Rolling two-tone leaves and plum petals. Squash across the vein
        // as they turn edge-on, keeping each silhouette crisp at tile scale.
        let (s, c) = (t * 1.9).sin_cos();
        let r = 0.048 + 0.063 * d;
        let half = r * (0.17 + 0.42 * (t * 3.6).sin().abs());
        let base = [x - c * r, y - s * r];
        let tip = [x + c * r, y + s * r];
        let alpha = (0.56 + 0.4 * d) * fade;
        let (color, shine) = if season == Season::Spring {
            ([1., 0.23, 0.43, alpha], [1., 0.83, 0.84, alpha])
        } else {
            (
                [0.85, 0.105 + 0.28 * d, 0.012, alpha],
                [1., 0.69, 0.14, alpha],
            )
        };
        polys.push(Polygon2d {
            points: vec![
                base,
                [x + s * half, y - c * half],
                tip,
                [x - s * half, y + c * half],
            ],
            fill_color: color,
            outline_width: 0.,
            outline_color: [0.; 4],
        });
        stroke(lines, base, tip, 0.022, color, shine);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(wind: &Wind2d) -> Field<'_> {
        Field {
            view: [0., 0., 20., 11.25],
            time: 0.57,
            weather: Weather::Rain,
            season: Some(Season::Spring),
            dusk: false,
            wind,
            water: &[],
            props: &[],
        }
    }

    fn render(f: &Field<'_>) -> (Vec<Line2d>, Vec<Polygon2d>) {
        let mut lines = vec![];
        let mut polys = vec![];
        f.draw(&mut lines, &mut polys);
        (lines, polys)
    }

    #[test]
    fn rain_anchors_survive_pan_and_clock_changes_the_field() {
        let wind = Wind2d::default();
        let mut f = field(&wind);
        let a = render(&f).0;
        assert_eq!(a, render(&f).0);
        assert!(a.iter().any(|l| l.closed));
        assert!(a.iter().any(|l| !l.closed && l.color_start != l.color_end));
        f.view[0] = 3.5;
        let b = render(&f).0;
        let shared = |l: &Line2d| l.points[0][0] > 5.0 && l.points[0][0] < 19.0;
        assert!(a.iter().filter(|line| shared(line)).count() > 60);
        assert!(a
            .iter()
            .filter(|line| shared(line))
            .eq(b.iter().filter(|line| shared(line))));
        f.time += 0.1;
        assert_ne!(b, render(&f).0);
    }

    #[test]
    fn snow_layers_and_seasonal_particles_respect_wind_and_settings() {
        let wind = Wind2d::default();
        let mut f = field(&wind);
        f.season = None;
        f.weather = Weather::Snow;
        let snow = render(&f).0;
        assert!(snow.len() > 90);
        assert!(snow.iter().all(|l| !l.closed));
        let reverse = Wind2d {
            angle: 180.,
            ..Default::default()
        };
        f.wind = &reverse;
        assert_ne!(snow, render(&f).0);
        f.weather = Weather::Breeze;
        assert_eq!(render(&f), (vec![], vec![]));
        f.season = Some(Season::Spring);
        let petals = render(&f).1;
        assert!(!petals.is_empty());
        f.season = Some(Season::Autumn);
        assert_ne!(petals, render(&f).1);
        f.season = Some(Season::Summer);
        f.dusk = true;
        assert!(render(&f).1.iter().any(|p| p.points.len() == 8));
        f.weather = Weather::Rain;
        f.view = [-2000., -1400., 4000., 2800.];
        assert!(render(&f).0.len() < 2000);
    }
}
