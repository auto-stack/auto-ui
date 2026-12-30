//! Separate control for lazy grids: include Iced state construction or
//! reconciliation in addition to element projection, but not GPU submission.
use super::*;
use auto_ui_runtime::ui::iced::{
    renderer::{grid_metrics, retain_button_grids},
    IntoIcedElement,
};
use iced_core::widget::Tree;
use std::hint::black_box;
use std::time::Instant;

pub fn run(reuse: bool, path: &str) {
    let mut app = App::new();
    let mut tree: Option<Tree> = None;
    let mut log = Vec::new();
    for i in 0..51 {
        // Alternate Clear and Digit with the same keypad. These are real
        // messages and the readout changes on each iteration.
        if i > 0 {
            app.on(if i % 2 == 1 {
                AppMsg::Digit(2)
            } else {
                AppMsg::Clear
            });
        }
        assert_eq!(app.display, if i % 2 == 1 { "2" } else { "0" });
        let view = app.view();
        if !reuse {
            // Disable retention by opting in an unrelated message type.
            retain_button_grids::<()>();
        }
        let now = Instant::now();
        let element = black_box(view.into_iced());
        if let Some(tree) = tree.as_mut() {
            tree.diff(element.as_widget());
        } else {
            tree = Some(Tree::new(element.as_widget()));
        }
        black_box(&tree);
        drop(element);
        log.push(now.elapsed().as_nanos() as u64);
    }
    let counts = grid_metrics();
    if reuse {
        assert!(counts[0] > 0 && counts[1] >= 50, "grid counts {counts:?}");
    } else {
        assert_eq!(&counts[..2], &[0, 0]);
    }
    let first = log.remove(0);
    fs::write(
        path,
        json!({"first":first,"ns":log,"counts":counts}).to_string(),
    )
    .unwrap();
}
