//! Physical-pixel overlay for the optional construction palette.
use super::{BuilderHud, Polygon2d, UiSpriteDraw};
use agp::gameplay2d::{
    TextAlign2d::{self, Center, Left, Right},
    UiTextDraw,
};
use std::fmt::Display;

#[path = "production_hud.rs"]
mod production;
pub(super) use production::{production_action, production_hit};

const WIDTH: f32 = 280.;
const AMBER: u32 = 0xffbf45;
const AQUA: u32 = 0x69e3da;
const CORAL: u32 = 0xff8873;
const WHITE: u32 = 0xf1f7fa;
const LABEL: u32 = 0xabc1d0;
const EDGE: u32 = 0x365369;
const INSET: u32 = 0x071624;

struct Layout {
    viewport: [u32; 2],
    scale: f32,
}

impl Layout {
    fn new(viewport: [u32; 2]) -> Self {
        let [w, h] = viewport;
        Self {
            viewport,
            scale: (w as f32 / 1024.).min(h as f32 / 704.),
        }
    }

    // Anchor to the right edge. Round edges, not dimensions, so adjacent
    // rectangles stay flush and the half-open hit boxes match at fractional DPI.
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> [f32; 4] {
        let px = |x: f32| self.viewport[0] as f32 - ((WIDTH - x) * self.scale).round();
        let py = |y: f32| (y * self.scale).round();
        [px(x), py(y), px(x + w) - px(x), py(y + h) - py(y)]
    }
}

fn button(index: usize) -> [f32; 4] {
    [16., 208. + index as f32 * 88., 248., 78.]
}

pub(super) fn sidebar_width(viewport: [u32; 2]) -> f32 {
    (WIDTH * Layout::new(viewport).scale).round()
}

pub(super) fn hit(viewport: [u32; 2], px: [f32; 2], count: usize) -> Option<usize> {
    let layout = Layout::new(viewport);
    (0..=count).find(|&i| {
        let [x, y, w, h] = button(i);
        let [l, t, w, h] = layout.rect(x, y, w, h);
        px[0] >= l && px[0] < l + w && px[1] >= t && px[1] < t + h
    })
}

struct Rail<'a> {
    layout: Layout,
    polys: &'a mut Vec<Polygon2d>,
    sprites: &'a mut Vec<UiSpriteDraw>,
    texts: &'a mut Vec<UiTextDraw>,
}

impl Rail<'_> {
    fn block(&mut self, x: f32, y: f32, w: f32, h: f32, rgb: u32) {
        let [l, t, w, h] = self.layout.rect(x, y, w, h);
        if w <= 0. || h <= 0. {
            return;
        }
        // Palette and text use sRGB. Polygon2d takes linear color.
        let linear = |byte: u32| {
            let v = (byte & 255) as f32 / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        self.polys.push(Polygon2d {
            points: vec![[l, t], [l + w, t], [l + w, t + h], [l, t + h]],
            fill_color: [linear(rgb >> 16), linear(rgb >> 8), linear(rgb), 1.],
            outline_color: [0.; 4],
            outline_width: 0.,
        });
    }

    fn text(
        &mut self,
        [x, cy, width]: [f32; 3],
        size: f32,
        color: u32,
        align: TextAlign2d,
        value: impl Display,
    ) {
        let y = cy - size * 0.62;
        let [l, t, w, h] = self.layout.rect(x, y, width, size * 1.3);
        let mut bbcode = format!("[color=#{color:06X}]{value}[/color]");
        if size >= 18. {
            bbcode = format!("[b]{bbcode}[/b]");
        }
        self.texts.push(UiTextDraw {
            node_id: "__builder_hud".into(),
            bbcode,
            pos: [l, t],
            max_w: w,
            line_h: h,
            align,
            font_scale: size * self.layout.scale / 22.,
            clip_rect: Some([l, t, w, h]),
        });
    }

    // The balance and the price share the same small coin and ingot.
    fn coin(&mut self, x: f32, y: f32) {
        self.block(x + 3., y, 10., 16., 0xcc7724);
        self.block(x, y + 3., 16., 10., 0xcc7724);
        self.block(x, y + 3., 14., 8., AMBER);
        self.block(x + 3., y, 9., 13., AMBER);
        self.block(x + 3., y, 8., 2., 0xffea99);
        self.block(x + 2., y + 3., 2., 5., 0xffea99);
        self.block(x + 6., y + 4., 3., 6., 0xba6518);
    }

    fn ingot(&mut self, x: f32, y: f32) {
        self.block(x, y + 6., 16., 8., 0x24818e);
        self.block(x + 2., y + 4., 14., 4., AQUA);
        self.block(x + 4., y + 2., 10., 3., 0xb3f7ed);
        self.block(x, y + 6., 12., 6., 0x4ac4c1);
        self.block(x, y + 6., 12., 2., 0x91f4e4);
        self.block(x + 12., y + 8., 2., 4., 0x2a99a0);
    }

    fn header(&mut self, hud: &BuilderHud) {
        // Sawtooth roof and lit windows.
        self.block(20., 17., 6., 27., AMBER);
        self.block(20., 17., 6., 3., 0xffea99);
        self.block(26., 32., 24., 12., AMBER);
        for x in [26., 38.] {
            for step in 1..=3 {
                self.block(
                    x + step as f32 * 3.,
                    32. - step as f32 * 3.,
                    3.,
                    step as f32 * 3.,
                    AMBER,
                );
            }
        }
        for x in [24., 32., 40.] {
            self.block(x, 36., 5., 4., INSET);
        }
        if let Some(p) = &hud.production {
            self.production(hud, p);
            return;
        }
        self.text([62., 30., 198.], 24., WHITE, Left, "Construction");
        self.block(16., 62., 248., 100., INSET);
        self.block(140., 74., 1., 45., EDGE);
        self.coin(30., 74.);
        self.ingot(154., 74.);
        for (x, name, amount, color) in [
            (30., "FUNDS", hud.funds, AMBER),
            (154., "ALLOY", hud.alloy, AQUA),
        ] {
            self.text([x + 24., 82., 74.], 13., LABEL, Left, name);
            let size = (138. / amount.to_string().len() as f32).min(25.);
            self.text([x, 108., 100.], size, color, Left, amount);
        }
        self.block(30., 128., 220., 1., EDGE);
        self.text([30., 145., 126.], 15., LABEL, Left, "Structures");
        self.text([158., 145., 92.], 18., WHITE, Right, hud.count);
        self.text([18., 185., 62.], 14., LABEL, Left, "TOOLS");
        self.block(85., 185., 140., 1., EDGE);
        for x in [233., 243., 253.] {
            for i in 0..=4 {
                self.block(x + i as f32, 188. - i as f32 * 2., 5., 2., AMBER);
            }
        }
    }

    fn hammer(&mut self, x: f32, y: f32) {
        // A steel demolition hammer with a diagonal, rubber-wrapped handle.
        for i in 0..10 {
            let offset = i as f32 * 3.;
            self.block(x + offset, y + 36. - offset, 9., 9., 0x9a403c);
            self.block(x + offset, y + 36. - offset, 6., 6., CORAL);
        }
        for i in 0..=7 {
            let offset = i as f32 * 3.;
            let (x, y) = (x + 12. + offset, y + offset);
            self.block(x, y + 3., 12., 12., 0x51718b);
            self.block(x + 3., y, 9., 12., 0xa9c4d6);
            self.block(x + 6., y, 6., 3., WHITE);
        }
        self.block(x + 33., y + 24., 9., 6., 0x7295ae);
        self.block(x + 36., y + 21., 6., 3., WHITE);
    }

    fn card(&mut self, hud: &BuilderHud, index: usize) {
        let [x, y, w, h] = button(index);
        let tool = hud.tools.get(index);
        let selected = hud.selected == index;
        let hovered = hud.hovered == Some(index);
        let accent = if tool.is_some() { AMBER } else { CORAL };
        let rim = if selected {
            accent
        } else if hovered {
            AQUA
        } else {
            EDGE
        };
        let face = match (selected, hovered) {
            (true, _) if tool.is_none() => 0x41262d,
            (true, _) => 0x3e3323,
            (false, true) => 0x1d4155,
            _ => 0x142c40,
        };
        self.block(x, y, w, h, rim);
        let inset = if selected || hovered { 2. } else { 1. };
        self.block(x + inset, y + inset, w - 2. * inset, h - 2. * inset, face);
        if selected {
            self.block(x, y, 5., h, if hovered { WHITE } else { accent });
        }
        self.block(27., y + 9., 60., 60., INSET);
        self.block(
            226.,
            y + 12.,
            26.,
            23.,
            if selected { accent } else { EDGE },
        );
        self.text(
            [226., y + 23., 26.],
            15.,
            if selected { INSET } else { WHITE },
            Center,
            index + 1,
        );
        let title = if selected { accent } else { WHITE };
        if let Some(tool) = tool {
            self.sprites.push(UiSpriteDraw {
                node_id: "__builder_hud".into(),
                atlas: hud.atlas.clone(),
                rect: tool.rect,
                dst_px: self.layout.rect(29., y + 11., 56., 56.),
                color: [1.; 4],
                clip_rect: None,
            });
            self.text([100., y + 24., 120.], 21., title, Left, &tool.label);
            self.coin(100., y + 47.);
            self.ingot(153., y + 47.);
            self.text(
                [121., y + 55., 31.],
                16.,
                if tool.funds > hud.funds { CORAL } else { AMBER },
                Left,
                tool.funds,
            );
            self.text(
                [174., y + 55., 31.],
                16.,
                if tool.alloy > hud.alloy { CORAL } else { AQUA },
                Left,
                tool.alloy,
            );
            self.text(
                [204., y + 55., 48.],
                15.,
                LABEL,
                Right,
                format!("{0}×{0}", tool.size),
            );
        } else {
            self.hammer(35., y + 17.);
            self.text([100., y + 24., 120.], 21., title, Left, "Remove");
            self.text([100., y + 55., 152.], 15., LABEL, Left, "Full refund");
        }
    }

    fn preview(&mut self, hud: &BuilderHud, y: f32) {
        let remove = hud.selected == hud.tools.len();
        let action = if remove {
            "Click or drag to remove."
        } else {
            "Click or drag to build."
        };
        let (reason, help) = match hud.reason {
            None if remove => ("Select a structure", action),
            None => ("Choose a site", action),
            Some(0) if hud.total == 0 => ("Action complete", action),
            Some(0) if remove => ("Ready to remove", "All costs will be refunded."),
            Some(0) => ("Ready to build", action),
            Some(2) => ("Outside map bounds", "Keep the footprint on the map."),
            Some(3) => ("Blocked by water", "Choose a dry site."),
            Some(4) => ("Blocked by rock", "Choose open ground."),
            Some(5) => ("Site occupied", "Remove the structure first."),
            Some(6) => ("Not enough funds", "Remove structures for a refund."),
            Some(7) if hud.valid > 0 => ("Empty ground", "Empty sites will be skipped."),
            Some(7) => ("Nothing to remove", "Choose an existing structure."),
            Some(9) => ("No ore in footprint", "Place the drill over copper."),
            Some(8) => ("Not enough alloy", "Remove structures for a refund."),
            _ => ("Invalid site", "Choose a different site."),
        };
        let color = match hud.reason {
            None => WHITE,
            Some(0) => AQUA,
            _ => CORAL,
        };
        self.block(5., y, WIDTH - 5., 136., INSET);
        self.block(5., y, WIDTH - 5., 1., EDGE);
        let label = if hud.total == 0 && hud.reason.is_some() && hud.reason != Some(2) {
            "LAST ACTION"
        } else if remove {
            "REMOVABLE"
        } else {
            "VALID SITES"
        };
        self.text([20., y + 24., 118.], 13., LABEL, Left, label);
        let ratio = if hud.total == 0 {
            "—".into()
        } else {
            format!("{} / {}", hud.valid, hud.total)
        };
        self.text([138., y + 24., 122.], 16., WHITE, Right, ratio);
        self.block(
            20.,
            y + 44.,
            240.,
            5.,
            if hud.total > 0 { 0x773f42 } else { EDGE },
        );
        if hud.total > 0 {
            self.block(
                20.,
                y + 44.,
                240. * hud.valid.min(hud.total) as f32 / hud.total as f32,
                5.,
                AQUA,
            );
        }
        let help = if !remove && hud.valid > 0 && hud.valid < hud.total {
            "Only valid sites will be built."
        } else {
            help
        };
        self.text([20., y + 77., 240.], 19., color, Left, reason);
        self.text([20., y + 106., 240.], 14., LABEL, Left, help);
    }
}

pub(super) fn draw(
    viewport: [u32; 2],
    hud: &BuilderHud,
    polys: &mut Vec<Polygon2d>,
    sprites: &mut Vec<UiSpriteDraw>,
    texts: &mut Vec<UiTextDraw>,
) {
    let layout = Layout::new(viewport);
    if layout.scale <= 0. {
        return;
    }
    let height = viewport[1] as f32 / layout.scale;
    let mut rail = Rail {
        layout,
        polys,
        sprites,
        texts,
    };
    rail.block(0., 0., WIDTH, height, 0x0d2031);
    rail.block(0., 0., 3., height, 0x04101c);
    rail.block(3., 0., 2., height, EDGE);
    rail.header(hud);
    if hud.production.is_some() {
        return;
    }
    for index in 0..=hud.tools.len() {
        rail.card(hud, index);
    }
    rail.preview(hud, height - 136.);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_hits_only_the_four_visible_faces() {
        for (viewport, width) in [
            ([1024, 704], 280.),
            ([640, 480], 175.),
            ([1366, 768], 305.),
            ([1536, 1056], 420.),
        ] {
            assert_eq!(sidebar_width(viewport), width);
            let layout = Layout::new(viewport);
            for index in 0..=3 {
                let [x, y, w, h] = button(index);
                let [l, t, w, h] = layout.rect(x, y, w, h);
                assert_eq!(hit(viewport, [l, t], 3), Some(index));
                assert_eq!(hit(viewport, [l + w - 0.1, t + h - 0.1], 3), Some(index));
                assert_eq!(hit(viewport, [l + w, t], 3), None);
                assert_eq!(hit(viewport, [l, t + h], 3), None);
            }
        }
        assert_eq!(hit([1024, 704], [884., 100.], 3), None);
        assert_eq!(hit([1024, 704], [884., 511.], 3), Some(3));
        assert_eq!(hit([1024, 704], [884., 600.], 3), None);
        assert_eq!(hit([0, 0], [0., 0.], 3), None);
    }
}
