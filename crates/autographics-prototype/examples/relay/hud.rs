//! Native AGE text and vector overlays, drawn after the 3D pass.
use super::Run;
use agp::{
    core::scene::Color,
    render2d::{Line2d, TextRenderer, Vector2dPipeline},
    renderer::GpuDevice,
};
const FONT: &[u8] = include_bytes!("../../assets/breakout/fonts/FiraMono-Medium.ttf");
const ICE: Color = Color::rgb(0.20, 0.98, 0.88);
const MILK: Color = Color::rgb(0.95, 0.97, 1.);
const GOLD: Color = Color::rgb(1., 0.41, 0.08);
const DEEP: Color = Color::rgba(0.004, 0.014, 0.029, 0.91);
pub(super) struct Overlay {
    font: TextRenderer,
    shapes: Vector2dPipeline,
}
impl Overlay {
    pub fn new(gpu: &GpuDevice, format: wgpu::TextureFormat) -> Result<Self, String> {
        let font = TextRenderer::new_checked(
            gpu,
            format,
            FONT,
            32.,
            " ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/.-",
        )
        .map_err(|e| e.to_string())?;
        let shapes = Vector2dPipeline::new(gpu, format).map_err(|e| e.to_string())?;
        Ok(Self { font, shapes })
    }
    pub fn draw(
        &self,
        gpu: &GpuDevice,
        view: &wgpu::TextureView,
        size: [u32; 2],
        game: &Run,
        paused: bool,
    ) {
        let [w, h] = size.map(|x| x as f32);
        let k = (w / 1280.).min(h / 720.);
        let (w, h) = (w / k, h / k);
        let mut lines = vec![];
        let mut glyphs = vec![];
        let mut rect = |x: f32, y: f32, l: f32, b: f32, c: Color| {
            let color = [c.r, c.g, c.b, c.a];
            lines.push(Line2d {
                points: vec![[x, y], [x + l, y]],
                width: b,
                color_start: color,
                color_end: color,
                closed: false,
            });
        };
        let mut label = |s: &str, x: f32, y: f32, size: f32, c: Color, center: bool| {
            let scale = size / self.font.font_size();
            let left = if center {
                x - self.font.measure(s) * scale * 0.5
            } else {
                x
            };
            let text = self.font.layout(s, 0., 0., c);
            if let Some(a) = text.first() {
                let offset = a.dst[1] + a.dst[3] * 0.5;
                glyphs.extend(text.into_iter().map(|mut g| {
                    let [gx, gy, gw, gh] = g.dst;
                    g.dst = [
                        left + gx * scale,
                        y + (gy - offset) * scale,
                        gw * scale,
                        gh * scale,
                    ];
                    g
                }));
            }
        };
        let count = game.cells.len();
        let remaining = (game.rules.time_limit - game.elapsed).max(0.);
        let color = if remaining < 8. { GOLD } else { ICE };
        rect(28., 55., 326., 66., DEEP);
        rect(28., 55., 4., 66., ICE);
        label("RELAY DOCK   /   07", 48., 43., 19., MILK, false);
        label(
            if game.got == count {
                "RETURN TO ORANGE BOT"
            } else {
                "COLLECT BLUE CELLS"
            },
            48.,
            68.,
            14.,
            ICE,
            false,
        );
        label(
            &format!("{}/{}", game.got, count),
            308.,
            55.,
            27.,
            MILK,
            true,
        );
        rect(w - 199., 55., 171., 66., DEEP);
        label("TIME", w - 181., 52., 15., MILK, false);
        label(
            &format!("{:04.1}", remaining),
            w - 91.,
            52.,
            25.,
            color,
            true,
        );
        rect(
            w - 199.,
            86.,
            171. * (remaining / game.rules.time_limit).max(0.001),
            4.,
            color,
        );
        rect(w * 0.5 - 237., h - 39., 474., 36., DEEP);
        label(
            "WASD  MOVE    SPACE  PAUSE    R  RESET    ESC  QUIT",
            w * 0.5,
            h - 39.,
            14.,
            MILK,
            true,
        );
        if game.won || game.lost || paused {
            rect(w * 0.5 - 220., h * 0.5, 440., 122., DEEP);
            let (title, sub, c) = if game.won {
                ("STATION ONLINE", "R   /   PLAY AGAIN", ICE)
            } else if game.lost {
                ("TIME EXPIRED", "R   /   TRY AGAIN", GOLD)
            } else {
                ("PAUSED", "SPACE   /   RESUME", MILK)
            };
            rect(w * 0.5 - 220., h * 0.5 - 60., 440., 3., c);
            label(title, w * 0.5, h * 0.5 - 15., 34., c, true);
            label(sub, w * 0.5, h * 0.5 + 25., 15., MILK, true);
        }
        self.shapes
            .render(gpu, view, [0., 0., w, h], &lines, &[], &[]);
        self.font.set_ortho_camera(gpu, 0., w, h, 0.);
        self.font.render(gpu, view, &glyphs);
    }
}
