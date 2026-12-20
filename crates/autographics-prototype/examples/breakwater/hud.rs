//! Two AGE overlay draws, one for instruments and one for all glyph sizes.
use super::game::Game;
use agp::{
    core::scene::Color,
    render2d::{GlyphQuad, Line2d, TextRenderer, Vector2dPipeline},
    renderer::GpuDevice,
};

const FONT: &[u8] = include_bytes!("../../assets/breakout/fonts/FiraMono-Medium.ttf");
const GLYPHS: &str = " ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/.-";
const WHITE: Color = Color::rgb(0.94, 0.98, 1.0);
const CYAN: Color = Color::rgb(0.11, 0.91, 0.93);
const ORANGE: Color = Color::rgb(1.0, 0.24, 0.04);
const INK: Color = Color::rgba(0.002, 0.008, 0.015, 0.78);

pub struct Hud {
    text: TextRenderer,
    shapes: Vector2dPipeline,
}

struct Overlay<'a> {
    font: &'a TextRenderer,
    lines: Vec<Line2d>,
    glyphs: Vec<GlyphQuad>,
}

impl Overlay<'_> {
    fn line(&mut self, a: [f32; 2], b: [f32; 2], width: f32, color: Color, fade: bool) {
        let Color {
            r,
            g,
            b: blue,
            a: alpha,
        } = color;
        self.lines.push(Line2d {
            points: vec![a, b],
            width,
            color_start: [r, g, blue, alpha],
            color_end: [r, g, blue, if fade { 0.0 } else { alpha }],
            closed: false,
        });
    }

    fn bar(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.line([x, y], [x + w, y], h, color, false);
    }

    // Position by cap-height center so digits and labels align across font sizes.
    fn label(&mut self, text: &str, x: f32, y: f32, size: f32, color: Color, centered: bool) {
        let k = size / self.font.font_size();
        let x = if centered {
            x - self.font.measure(text) * k * 0.5
        } else {
            x
        };
        let glyphs = self.font.layout(text, 0.0, 0.0, color);
        let middle = glyphs[0].dst[1] + glyphs[0].dst[3] * 0.5;
        self.glyphs.extend(glyphs.into_iter().map(|mut g| {
            let [gx, gy, w, h] = g.dst;
            g.dst = [x + gx * k, y + (gy - middle) * k, w * k, h * k];
            g
        }));
    }

    fn instruments(&mut self, game: &Game, h: f32, accent: Color) {
        // A fading backing keeps the station readout legible against bright sky.
        for (y, height) in [(53.0, 58.0), (h - 52.0, 56.0)] {
            self.bar(26.0, y, 178.0, height, INK);
            self.line([204.0, y], [302.0, y], height, INK, true);
        }
        self.bar(26.0, 53.0, 3.0, 58.0, accent);
        for i in 0..3 {
            let x = 43.0 + i as f32 * 5.0;
            self.line([x, 46.0], [x + 4.0, 37.0], 2.6, accent, false);
        }
        self.label("BREAKWATER / STATION 07", 65.0, 41.5, 11.5, accent, false);
        let (task, value) = if game.won {
            ("GATE 07", "CLEAR".into())
        } else if game.bots.is_empty() {
            // The small chevron follows the exit even when it's behind the player.
            let (dx, dz) = (-game.eye.x, -15.0 - game.eye.z);
            let distance = dx.hypot(dz);
            let angle = dz.atan2(dx) + game.yaw;
            let (v, u) = angle.sin_cos();
            for side in [-1.0, 1.0] {
                let tip = [177.0 + 5.0 * u, 64.0 + 5.0 * v];
                let tail = [177.0 - 4.0 * (u + side * v), 64.0 - 4.0 * (v - side * u)];
                self.line(tail, tip, 2.0, CYAN, false);
            }
            ("REACH GATE 07", format!("{distance:.0} M"))
        } else {
            (
                "DISABLE BOTS",
                format!("{} / 5", 5usize.saturating_sub(game.bots.len())),
            )
        };
        self.label(task, 42.0, 64.0, 16.0, WHITE, false);
        self.label(&value, 207.0, 64.0, 16.0, accent, true);

        let hp = h - 62.0;
        self.bar(41.0, hp, 14.0, 4.0, accent);
        self.bar(46.0, hp, 4.0, 14.0, accent);
        self.label(
            &format!("{:03.0}", game.health * 100.0),
            65.0,
            hp,
            26.0,
            WHITE,
            false,
        );
        self.label("PULSE", 66.0, hp + 21.0, 12.0, accent, false);
        for i in 0..10 {
            let x = 124.0 + i as f32 * 11.0;
            let fill = (game.health * 10.0 - i as f32).clamp(0.0, 1.0);
            self.bar(x, hp, 9.0, 9.0, Color { a: 0.16, ..WHITE });
            self.bar(
                x,
                hp,
                9.0 * fill,
                9.0,
                if game.health < 0.3 { ORANGE } else { WHITE },
            );
        }
        self.bar(124.0, hp + 21.0, 108.0, 4.0, Color { a: 0.16, ..WHITE });
        self.bar(124.0, hp + 21.0, 108.0 * game.energy, 4.0, accent);
    }

    fn reticle(&mut self, game: &Game, x: f32, y: f32, accent: Color) {
        let gap = 7.0 - 3.0 * game.zoom + 3.0 * game.hit;
        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let point = |d: f32| [x + dx * d, y + dy * d];
            self.line(point(gap - 1.0), point(gap + 7.0), 4.0, INK, false);
            self.line(point(gap), point(gap + 6.0), 2.0, WHITE, false);
        }
        self.bar(x - 2.0, y, 4.0, 4.0, INK);
        self.bar(x - 1.0, y, 2.0, 2.0, accent);
        if game.hit > 0.0 {
            let flash = Color {
                a: game.hit.sqrt(),
                ..CYAN
            };
            for dx in [-1.0, 1.0] {
                for dy in [-1.0, 1.0] {
                    let point = |d: f32| [x + dx * d, y + dy * d];
                    let r = 14.0 - 7.0 * game.hit;
                    self.line(point(r), point(r + 7.0), 2.6, flash, false);
                }
            }
        }
    }
}

impl Hud {
    pub fn new(gpu: &GpuDevice, format: wgpu::TextureFormat) -> Self {
        Self {
            text: TextRenderer::new_checked(gpu, format, FONT, 24.0, GLYPHS).expect("HUD atlas"),
            shapes: Vector2dPipeline::new(gpu, format).expect("HUD instruments"),
        }
    }

    pub fn render(
        &self,
        gpu: &GpuDevice,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        game: &Game,
        paused: bool,
    ) {
        if width == 0 || height == 0 {
            return;
        }
        let scale = (width as f32 / 1280.0).min(height as f32 / 720.0);
        let (w, h) = (width as f32 / scale, height as f32 / scale);
        let (x, y) = (w * 0.5, h * 0.5);
        let mut ui = Overlay {
            font: &self.text,
            lines: Vec::with_capacity(56),
            glyphs: Vec::with_capacity(192),
        };
        let accent = if game.damage > 0.02 || game.health < 0.3 {
            ORANGE
        } else {
            CYAN
        };
        if game.damage > 0.0 {
            let glow = Color {
                a: 0.34 * game.damage,
                ..ORANGE
            };
            ui.line([0.0, y], [145.0, y], h, glow, true);
            ui.line([w, y], [w - 145.0, y], h, glow, true);
        }
        ui.instruments(game, h, accent);
        if game.won || game.health <= 0.0 {
            let result = if game.won {
                "STATION SECURED"
            } else {
                "SIGNAL LOST"
            };
            ui.bar(0.0, y, w, 120.0, INK);
            ui.label(result, x, y - 14.0, 36.0, WHITE, true);
            ui.label("R  /  RESTART", x, y + 27.0, 15.0, accent, true);
        } else if paused {
            let prompt = if game.time == 0.0 {
                "CLICK TO START"
            } else {
                "CLICK TO RESUME"
            };
            let cy = h - 120.0;
            ui.bar(x - 300.0, cy, 600.0, 104.0, INK);
            ui.bar(x - 33.0, cy - 52.0, 66.0, 3.0, CYAN);
            ui.label(prompt, x, cy - 23.0, 21.0, CYAN, true);
            ui.label(
                "WASD MOVE   SHIFT SPRINT   SPACE JUMP   ESC EXIT",
                x,
                cy + 6.0,
                14.0,
                WHITE,
                true,
            );
            ui.label(
                "LMB PULSE   RMB FOCUS   P PAUSE   R RESTART",
                x,
                cy + 29.0,
                14.0,
                WHITE,
                true,
            );
        } else {
            ui.reticle(game, x, y, accent);
        }
        self.shapes
            .render(gpu, view, [0.0, 0.0, w, h], &ui.lines, &[], &[]);
        self.text.set_ortho_camera(gpu, 0.0, w, h, 0.0);
        self.text.render(gpu, view, &ui.glyphs);
    }
}
