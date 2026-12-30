//! Window-independent regression checks for opt-in AACE key grids.
#![cfg(feature = "aace-retained-grid")]

use auto_ui_compiler::design_tokens::theme_tree::{ThemeTree, Tree as Token};
use auto_ui_runtime::ui::iced::{
    renderer::{grid_metrics, retain_button_grids},
    IntoIcedElement,
};
use auto_ui_runtime::ui::style::theme;
use auto_ui_runtime::ui::View;
use iced::advanced::widget::Tree;

fn palette(light: &str, dark: &str) -> ThemeTree {
    fn obj(name: &str, value: Token) -> Token {
        Token::Object(vec![(name.to_owned(), value)])
    }
    let colors = |value: &str| {
        obj(
            "tokens",
            obj("colors", obj("background", Token::Str(value.into()))),
        )
    };
    ThemeTree {
        name: String::from("same"),
        raw: obj(
            "modes",
            Token::Object(vec![
                ("light".into(), colors(light)),
                ("dark".into(), colors(dark)),
            ]),
        ),
    }
}

#[test]
fn palette_rebuilds_for_mode_revision_and_independent_scopes() {
    use theme::registry::TokenName::Background;
    let x = theme::ThemeScope::capture();
    let y = theme::ThemeScope::capture();
    x.set_family(theme::ActiveSpec::Tree(palette("#010203", "#040506")));
    y.set_family(theme::ActiveSpec::Tree(palette("#102030", "#405060")));
    assert_eq!(x.revision(), y.revision());
    assert_eq!(x.resolve_rgb(Background, false), Some((1, 2, 3)));
    assert_eq!(x.resolve_rgb(Background, true), Some((4, 5, 6)));
    assert_eq!(y.resolve_rgb(Background, true), Some((64, 80, 96)));
    assert_eq!(x.resolve_rgb(Background, true), Some((4, 5, 6)));
    x.set_family(theme::ActiveSpec::Tree(palette("#070809", "#0a0b0c")));
    assert_eq!(x.resolve_rgb(Background, true), Some((10, 11, 12)));
    assert_eq!(x.resolve_rgb(Background, false), Some((7, 8, 9)));
}

fn keys(label: &str, action: i32, style: &str, disabled: bool) -> iced::Element<'static, i32> {
    View::grid()
        .style("w-full")
        .cols(2)
        .child(
            View::button(label)
                .style(style)
                .disabled(disabled)
                .on_click(|_| action)
                .build(),
        )
        .child(View::button("x").on_click(|_| 0).build())
        .build()
        .into_iced()
}

#[test]
fn reuse_requires_exact_message_and_display_dependencies() {
    retain_button_grids::<i32>();
    let builds = grid_metrics()[0];
    let hits = grid_metrics()[1];
    let mut tree = Tree::new(&keys("0", 0, "p-1", false));
    tree.diff(&keys("0", 0, "p-1", false));
    assert_eq!(grid_metrics()[0], builds + 1);
    assert_eq!(grid_metrics()[1], hits + 1);
    tree.diff(&keys("0", 1, "p-1", false)); // same label, different event
    tree.diff(&keys("1", 1, "p-1", false));
    tree.diff(&keys("1", 1, "p-2", false));
    tree.diff(&keys("1", 1, "p-2", true));
    assert_eq!(grid_metrics()[0], builds + 5);
    let scope = theme::ThemeScope::capture();
    let _guard = theme::install_theme_scope(scope);
    tree.diff(&keys("1", 1, "p-2", true));
    theme::set_dark_mode(!theme::dark_mode());
    tree.diff(&keys("1", 1, "p-2", true));
    let width = theme::window_width();
    theme::set_window_width(width + 1.0);
    tree.diff(&keys("1", 1, "p-2", true));
    theme::set_window_width(width);
    assert_eq!(grid_metrics()[0], builds + 8);
    assert_eq!(grid_metrics()[1], hits + 1);
}

#[test]
fn no_reuse_for_tooltips_or_non_button_content() {
    retain_button_grids::<i32>();
    let builds = grid_metrics()[0];
    let _tip = Tree::new(&keys("x\u{ee03}tip", 1, "p-2", false));
    let _mixed = Tree::new(
        &View::<i32>::grid()
            .style("w-full")
            .child(View::text("x"))
            .build()
            .into_iced(),
    );
    assert_eq!(grid_metrics()[0], builds);
}
