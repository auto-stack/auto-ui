//! Keep the production controls and their physical hit targets on the same grid.
use super::super::fixed::ProductionView;
use super::*;

const PAUSE: [f32; 4] = [226., 11., 38., 34.];
const DISPATCH: [f32; 4] = [16., 232., 248., 37.];
const ROTATE: [f32; 4] = [16., 281., 248., 39.];

fn tool(i: usize) -> [f32; 4] {
    [16., 332. + 57. * i as f32, 248., 51.]
}

fn contains(layout: &Layout, px: [f32; 2], [x, y, w, h]: [f32; 4]) -> bool {
    let [l, t, w, h] = layout.rect(x, y, w, h);
    (l..l + w).contains(&px[0]) && (t..t + h).contains(&px[1])
}

pub(in crate::window2d) fn production_hit(viewport: [u32; 2], px: [f32; 2]) -> Option<usize> {
    let layout = Layout::new(viewport);
    (0..4).find(|&i| contains(&layout, px, tool(i)))
}

pub(in crate::window2d) fn production_action(
    viewport: [u32; 2],
    px: [f32; 2],
    paused: bool,
) -> Option<&'static str> {
    let layout = Layout::new(viewport);
    [
        (PAUSE, if paused { "resume" } else { "pause" }),
        (DISPATCH, "ship"),
        (ROTATE, "turn"),
    ]
    .into_iter()
    .find_map(|(rect, key)| contains(&layout, px, rect).then_some(key))
}

impl Rail<'_> {
    fn face(&mut self, [x, y, w, h]: [f32; 4], rim: u32, fill: u32) {
        self.block(x, y, w, h, rim);
        self.block(x + 1., y + 1., w - 2., h - 2., fill);
    }

    fn compact_tool(&mut self, hud: &BuilderHud, i: usize, dir: usize) {
        let [x, y, w, h] = tool(i);
        let active = hud.selected == i;
        let hovered = hud.hovered == Some(i);
        let accent = if i == 3 { CORAL } else { AMBER };
        let rim = if active {
            accent
        } else if hovered {
            AQUA
        } else {
            EDGE
        };
        let fill = match (active, hovered, i) {
            (true, _, 3) => 0x472a2f,
            (true, _, _) => 0x392e20,
            (_, true, _) => 0x1b4354,
            _ => 0x142c40,
        };
        self.face([x, y, w, h], rim, fill);
        if active {
            self.block(x, y, 4., h, accent);
        }
        self.block(25., y + 5., 41., 41., INSET);
        let title = if active { accent } else { WHITE };
        if let Some(card) = hud.tools.get(i) {
            let mut rect = card.rect;
            if i == 1 {
                rect[0] += rect[2] * dir as u32;
            }
            self.sprites.push(UiSpriteDraw {
                node_id: "__builder_hud".into(),
                atlas: hud.atlas.clone(),
                rect,
                dst_px: self.layout.rect(26., y + 6., 39., 39.),
                color: [1.; 4],
                clip_rect: None,
            });
            self.text([77., y + 15., 110.], 18., title, Left, &card.label);
            self.coin(77., y + 28.);
            self.ingot(129., y + 28.);
            self.text(
                [97., y + 36., 30.],
                14.,
                if card.funds > hud.funds { CORAL } else { AMBER },
                Left,
                card.funds,
            );
            self.text(
                [150., y + 36., 31.],
                14.,
                if card.alloy > hud.alloy { CORAL } else { AQUA },
                Left,
                card.alloy,
            );
            self.text(
                [171., y + 26., 44.],
                14.,
                LABEL,
                Right,
                format!("{0}×{0}", card.size),
            );
        } else {
            self.hammer(24., y + 4.);
            self.text([77., y + 15., 143.], 18., title, Left, "Remove");
            self.text([77., y + 36., 143.], 14., LABEL, Left, "Full refund");
        }
        self.block(227., y + 13., 25., 25., if active { accent } else { EDGE });
        self.text(
            [227., y + 26., 25.],
            15.,
            if active { INSET } else { WHITE },
            Center,
            i + 1,
        );
    }

    pub(super) fn production(&mut self, hud: &BuilderHud, p: &ProductionView) {
        self.text([60., 28., 158.], 22., WHITE, Left, "Production");
        self.face(PAUSE, if p.paused { AMBER } else { EDGE }, 0x193345);
        if p.paused {
            for i in 0..6 {
                let d = i as f32;
                self.block(240. + d * 2., 20. + d, 2., 16. - d * 2., AMBER);
            }
        } else {
            for x in [239., 247.] {
                self.block(x, 21., 4., 14., AQUA);
            }
        }
        self.block(16., 55., 248., 36., INSET);
        self.coin(26., 65.);
        self.ingot(154., 65.);
        self.text([52., 73., 85.], 19., AMBER, Left, hud.funds);
        self.text([179., 73., 76.], 19., AQUA, Left, hud.alloy);
        self.block(139., 62., 1., 22., EDGE);
        self.text([18., 113., 110.], 14., LABEL, Left, "COPPER ORE");
        let full = p.capacity > 0 && p.stored >= p.capacity;
        let color = if full { AMBER } else { AQUA };
        self.text(
            [126., 113., 136.],
            18.,
            color,
            Right,
            format!("{} / {}", p.stored, p.capacity),
        );
        self.block(18., 132., 244., 8., EDGE);
        if p.capacity > 0 {
            self.block(
                18.,
                132.,
                244. * (p.stored as f32 / p.capacity as f32).min(1.),
                8.,
                color,
            );
        }
        for (x, y, label, value) in [
            (18., 163., "Mined", p.mined),
            (145., 163., "Moving", p.transit),
            (18., 195., "Shipped", p.shipped),
            (145., 195., "Salvage", p.recovered),
        ] {
            self.text([x, y, 77.], 14., LABEL, Left, label);
            self.text([x + 68., y, 49.], 16., WHITE, Right, value);
        }
        let enabled = p.stored > 0;
        self.face(
            DISPATCH,
            if enabled { AQUA } else { EDGE },
            if enabled { 0x17504f } else { 0x142c40 },
        );
        self.text(
            [30., 250., 170.],
            16.,
            if enabled { AQUA } else { LABEL },
            Left,
            format!("Ship ore  +{}", p.stored),
        );
        self.block(227., 239., 25., 23., if enabled { AQUA } else { EDGE });
        self.text(
            [227., 251., 25.],
            15.,
            if enabled { INSET } else { WHITE },
            Center,
            "F",
        );
        self.face(ROTATE, EDGE, 0x142c40);
        self.text([30., 301., 93.], 15., LABEL, Left, "Output");
        self.text(
            [107., 301., 110.],
            16.,
            WHITE,
            Right,
            ["East", "South", "West", "North"][p.direction],
        );
        self.block(227., 289., 25., 23., EDGE);
        self.text([227., 301., 25.], 15., WHITE, Center, "Q");
        for i in 0..4 {
            self.compact_tool(hud, i, p.direction);
        }
        let y = self.layout.viewport[1] as f32 / self.layout.scale - 136.;
        if hud.total > 0 || (hud.reason.is_some() && hud.reason != Some(0)) {
            self.preview(hud, y);
            return;
        }
        let (headline, sub, status) = if p.paused {
            ("Paused", "N step    O resume", AMBER)
        } else if full || p.nodes.iter().any(|n| n.blocked == 3) {
            ("Depot full", "Ship ore to restart the line.", AMBER)
        } else if p.nodes.iter().any(|n| n.blocked == 1) {
            ("Line disconnected", "Check the marked outputs.", CORAL)
        } else if p.nodes.iter().any(|n| n.blocked == 2) {
            ("Belt backed up", "Check downstream capacity.", AMBER)
        } else if !p.nodes.iter().any(|n| n.kind == 1) {
            ("No drills", "Place a drill on copper.", LABEL)
        } else {
            ("Mining copper", "Q turns the next placement.", AQUA)
        };
        self.block(5., y, 275., 136., INSET);
        self.block(5., y, 275., 1., EDGE);
        self.block(20., y + 20., 9., 9., status);
        self.text([39., y + 24., 173.], 13., LABEL, Left, "LINE STATUS");
        self.text([20., y + 54., 240.], 19., status, Left, headline);
        self.text([20., y + 80., 244.], 14., WHITE, Left, sub);
        self.text(
            [20., y + 112., 240.],
            13.,
            LABEL,
            Left,
            format!("{} structures      R  reset", hud.count),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn construction_and_logistics_buttons_use_disjoint_physical_pixels() {
        for v in [[1024, 704], [1280, 880], [1300, 630]] {
            let layout = Layout::new(v);
            for i in 0..4 {
                let [x, y, w, h] = tool(i);
                let [l, t, w, h] = layout.rect(x, y, w, h);
                assert_eq!(production_hit(v, [l + w / 2., t + h / 2.]), Some(i));
                assert_eq!(production_hit(v, [l + w, t]), None);
                assert_eq!(production_action(v, [l, t], false), None);
            }
            for (rect, action) in [(PAUSE, "pause"), (DISPATCH, "ship"), (ROTATE, "turn")] {
                let [x, y, w, h] = rect;
                let [l, t, _, _] = layout.rect(x, y, w, h);
                assert_eq!(production_action(v, [l, t], false), Some(action));
                assert_eq!(production_hit(v, [l, t]), None);
            }
        }
        assert_eq!(
            production_action([1024, 704], [990., 27.], true),
            Some("resume")
        );
    }
}
