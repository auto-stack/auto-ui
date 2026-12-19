//! Counter iteration through the checked AV/desktop path. No tool builds or display required.
use auto_ui_runtime::ui::{
    ace_node_desktop::{
        host_session_display, host_session_stats, install_bridge, take_bridge,
        AceNodeDesktopWindow, NodeDesktopBridge, NodeDesktopMsg,
    },
    ace_source_prep::prepare_component_source,
    component::Component,
    desktop_protocol::{headless::HeadlessSurface, message::DrawOp},
    style::theme::{install_theme_scope, InstalledThemeScope, ThemeScope},
};
use iced::{keyboard::key::Named, Point};
use iced_test::simulator::{click, tap_key};
use std::path::Path;
use std::time::Instant;

struct Counter {
    session: i32,
    surface: HeadlessSurface<AceNodeDesktopWindow>,
    _scope: InstalledThemeScope,
}

impl Counter {
    fn open(source: &str) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/002-counter");
        let path = root.join("src/front/app.at");
        let prepared = prepare_component_source(&root, source).unwrap();
        let mut bridge =
            NodeDesktopBridge::load(&prepared.source, path.to_str().unwrap(), 1).unwrap();
        let session = bridge.open().unwrap();
        install_bridge(bridge);
        Self {
            session,
            surface: HeadlessSurface::new(AceNodeDesktopWindow, 480., 320.),
            _scope: install_theme_scope(ThemeScope::capture()),
        }
    }

    fn dispatch(&mut self, action: &str) {
        let events: Vec<_> = match action {
            "ArrowUp" => tap_key(Named::ArrowUp, None).collect(),
            "ArrowDown" => tap_key(Named::ArrowDown, None).collect(),
            label => {
                // Hit the painted text, without relying on a stable button index or font width.
                let point = self
                    .surface
                    .render_frame()
                    .ops
                    .iter()
                    .find_map(|op| match op {
                        DrawOp::Text {
                            text,
                            x,
                            y,
                            line_height,
                            ..
                        }
                        | DrawOp::TextStyled {
                            text,
                            x,
                            y,
                            line_height,
                            ..
                        } if text == label => Some(Point::new(x + 2., y + line_height / 2.)),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing button {label}"));
                self.surface.point_at(Some(point));
                click().collect()
            }
        };
        let messages = self.surface.update(&events);
        assert_eq!(messages.len(), 1, "{action}: {messages:?}");
        self.surface.point_at(None);
        self.surface.component.on(NodeDesktopMsg::BridgeTick);
    }

    fn check(&mut self, count: i32, family: &str, dark: bool) {
        let (texts, states) = host_session_display(self.session).unwrap();
        let field = |name: &str| {
            states[0]
                .iter()
                .find(|(k, _)| k == name)
                .unwrap()
                .1
                .as_str()
        };
        assert_eq!(field("count"), count.to_string());
        assert_eq!(field("theme_name"), family);
        assert_eq!(field("dark_mode"), dark.to_string());
        let label = format!("Counter: {count}");
        assert_eq!(texts[0][0], label);
        let frame = self.surface.render_frame();
        assert!(
            frame.ops.iter().any(|op| matches!(op,
                DrawOp::Text { text, .. } | DrawOp::TextStyled { text, .. } if text == &label
            )),
            "missing painted label {label}"
        );
        // Independent oracle for the root bg-background token in packages/themes/themes.at.
        let expected = match (family, dark) {
            ("Auto", false) => [255, 255, 255],
            ("Auto", true) => [9, 9, 11],
            ("Solarized", false) => [253, 246, 227],
            ("Solarized", true) => [0, 43, 54],
            _ => unreachable!(),
        };
        let background = frame.ops.iter().find_map(|op| match op {
            DrawOp::Quad { rect, color } if rect.w >= 480. && rect.h >= 320. && color.a == 255 => {
                Some([color.r, color.g, color.b])
            }
            _ => None,
        });
        assert_eq!(background, Some(expected), "{label} {family} dark={dark}");
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        let mut bridge = take_bridge().unwrap();
        bridge.close_session().unwrap();
        assert!(host_session_stats(self.session).unwrap().closed);
    }
}

#[test]
fn inline_increment_and_shortcut_keep_theme_and_restore() {
    let start = Instant::now();
    let original = include_str!("../../../examples/ui/002-counter/src/front/app.at");
    let plus = r#"button "+" { onclick: () => {.count += 1} }"#;
    assert_eq!(original.matches(plus).count(), 1);
    let variant = original.replacen(plus, &plus.replace("+= 1", "+= 2"), 1);
    for (round, source, after_plus, after_up) in [
        ("A", original, 1, 2),
        ("B", variant.as_str(), 2, 3),
        ("restored", original, 1, 2),
    ] {
        let mut app = Counter::open(source);
        app.check(0, "Auto", false);
        app.dispatch("+");
        if round == "B" {
            let (texts, _) = host_session_display(app.session).unwrap();
            assert_ne!(
                texts[0][0], "Counter: 1",
                "B accepted the stale A expectation"
            );
        }
        app.check(after_plus, "Auto", false);
        for (action, count, family, dark) in [
            ("ArrowUp", after_up, "Auto", false),
            ("Solarized", after_up, "Solarized", false),
            ("切换明暗", after_up, "Solarized", true),
            ("ArrowDown", after_plus, "Solarized", true),
            ("Reset", 0, "Solarized", true),
            ("Auto", 0, "Auto", true),
            ("切换明暗", 0, "Auto", false),
        ] {
            app.dispatch(action);
            app.check(count, family, dark);
        }
        let old = app.session;
        drop(app);
        let mut reopened = Counter::open(source);
        assert_ne!(old, reopened.session);
        reopened.check(0, "Auto", false);
        eprintln!("{round}: 0 -> {after_plus} -> {after_up} -> {after_plus} -> 0, reopened at 0");
    }
    eprintln!("iteration including close: {:?}", start.elapsed());
}
