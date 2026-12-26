//! PLAN-297 (ACS-20B): Integration verification suite for T-02 (CrossBlockSelectionScope),
//! T-03 (TextPickupOverlay), and T-04 (Table / Popover / Overlay / Canvas surface wiring).

#![cfg(feature = "ace-bridge")]

use auto_ui_runtime::ui::iced::cross_block_scope::{CrossBlockSelectionScope, SurfaceTag};
use auto_ui_runtime::ui::iced::selectable_text::SelectableText;
use auto_ui_runtime::ui::iced::text_pickup_overlay::TextPickupOverlay;
use auto_ui_runtime::ui::iced::IntoIcedElement;
use auto_ui_runtime::ui::style::Style;
use auto_ui_runtime::ui::view::{
    CanvasLabel, CanvasScene, OverlayPosition, PopoverAnchor, PopoverPlacement,
    RichSelectionCallback, RichSpanView, View,
};
use iced::advanced::renderer::Headless;
use iced::advanced::Clipboard;
use iced::event::Status;
use iced::widget::text::clear_active_display_text_selection;
use iced::widget::{button, column, text};
use iced::{keyboard, mouse, Element, Event, Length, Point, Size};
use iced_runtime::user_interface::Cache;
use iced_runtime::UserInterface;

#[derive(Clone, Debug, PartialEq, Eq)]
enum TestMsg {
    ButtonClicked,
    RichSelected(usize, usize),
}

struct CountingClipboard {
    content: String,
    writes: usize,
}

impl CountingClipboard {
    fn with_sentinel(s: &str) -> Self {
        Self {
            content: s.to_string(),
            writes: 0,
        }
    }
}

impl Clipboard for CountingClipboard {
    fn read(&self, _kind: iced::advanced::clipboard::Kind) -> Option<String> {
        Some(self.content.clone())
    }

    fn write(&mut self, _kind: iced::advanced::clipboard::Kind, contents: String) {
        self.writes += 1;
        self.content = contents;
    }
}

fn headless_renderer() -> iced::Renderer {
    iced_test::futures::futures::executor::block_on(iced::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
        None,
    ))
    .expect("headless renderer")
}

fn key_press(ch: &'static str, modifiers: keyboard::Modifiers) -> Event {
    let physical_key = match ch {
        "a" | "A" => keyboard::key::Physical::Code(keyboard::key::Code::KeyA),
        "c" | "C" => keyboard::key::Physical::Code(keyboard::key::Code::KeyC),
        "x" | "X" => keyboard::key::Physical::Code(keyboard::key::Code::KeyX),
        _ => keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
    };
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Character(ch.into()),
        modified_key: keyboard::Key::Character(ch.into()),
        physical_key,
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

fn escape_press() -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(keyboard::key::Named::Escape),
        modified_key: keyboard::Key::Named(keyboard::key::Named::Escape),
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Escape),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

fn ctrl_shift() -> keyboard::Modifiers {
    keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT
}

fn dispatch_events<M: Clone + 'static>(
    ui: &mut UserInterface<'_, M, iced::Theme, iced::Renderer>,
    renderer: &mut iced::Renderer,
    events: &[Event],
    cursor: mouse::Cursor,
    clip: &mut CountingClipboard,
) -> (Vec<Status>, Vec<M>) {
    let mut messages = Vec::new();
    let (_state, statuses) = ui.update(events, cursor, renderer, clip, &mut messages);
    (statuses, messages)
}

#[test]
fn p297_v02_cross_block_drag_shift_a_copy_and_owner_mutex() {
    clear_active_display_text_selection();
    let mut renderer = headless_renderer();
    let bounds = Size::new(400.0, 260.0);

    let root: Element<'_, TestMsg> = CrossBlockSelectionScope::new(
        column![
            SelectableText::new("Alpha Line").size(16.0).instance_id(1),
            SelectableText::new("Beta Line").size(16.0).instance_id(2),
            SurfaceTag::non_selectable(SelectableText::new("HiddenOptOut").size(16.0).instance_id(3)),
            SelectableText::new("SecretToken")
                .size(16.0)
                .instance_id(4)
                .protected(true),
        ]
        .spacing(12)
        .padding(16),
    )
    .into();

    let mut ui = UserInterface::build(root, bounds, Cache::default(), &mut renderer);
    let mut clip = CountingClipboard::with_sentinel("SENTINEL");

    // 1. Plain Ctrl+A is NOT intercepted by CrossBlockSelectionScope -> zero writes on Ctrl+C.
    let (statuses, _) = dispatch_events(
        &mut ui,
        &mut renderer,
        &[key_press("a", keyboard::Modifiers::COMMAND)],
        mouse::Cursor::Unavailable,
        &mut clip,
    );
    assert_eq!(statuses[0], Status::Ignored);

    // 2. Ctrl+Shift+A selects all accessible non-protected display blocks; Ctrl+C writes once.
    let (statuses, _) = dispatch_events(
        &mut ui,
        &mut renderer,
        &[
            key_press("a", ctrl_shift()),
            key_press("c", keyboard::Modifiers::COMMAND),
        ],
        mouse::Cursor::Unavailable,
        &mut clip,
    );
    assert_eq!(statuses, vec![Status::Captured, Status::Captured]);
    assert_eq!(clip.writes, 1);
    assert_eq!(clip.content, "Alpha Line\nBeta Line");

    // 3. First Escape clears cross-block selection (Captured); second Escape passes through (Ignored).
    let (esc_statuses, _) = dispatch_events(
        &mut ui,
        &mut renderer,
        &[escape_press(), escape_press()],
        mouse::Cursor::Unavailable,
        &mut clip,
    );
    assert_eq!(esc_statuses, vec![Status::Captured, Status::Ignored]);

    // 4. Single-owner mutual exclusion: external clear invalidates active cross-block selection.
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[key_press("a", ctrl_shift())],
        mouse::Cursor::Unavailable,
        &mut clip,
    );
    clear_active_display_text_selection();
    let mut clip_after_clear = CountingClipboard::with_sentinel("STILL_SENTINEL");
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[key_press("c", keyboard::Modifiers::COMMAND)],
        mouse::Cursor::Unavailable,
        &mut clip_after_clear,
    );
    assert_eq!(clip_after_clear.writes, 0);
    assert_eq!(clip_after_clear.content, "STILL_SENTINEL");

    // 5. Forward drag across Alpha (y~24) -> Beta (y~56), then copy once.
    let mut drag_clip = CountingClipboard::with_sentinel("DRAG_SENTINEL");
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))],
        mouse::Cursor::Available(Point::new(30.0, 24.0)),
        &mut drag_clip,
    );
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(30.0, 56.0),
        })],
        mouse::Cursor::Available(Point::new(30.0, 56.0)),
        &mut drag_clip,
    );
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))],
        mouse::Cursor::Available(Point::new(30.0, 56.0)),
        &mut drag_clip,
    );
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[key_press("c", keyboard::Modifiers::COMMAND)],
        mouse::Cursor::Unavailable,
        &mut drag_clip,
    );
    assert_eq!(drag_clip.writes, 1);
    assert_eq!(drag_clip.content, "Alpha Line\nBeta Line");

    // 6. Backward drag Beta -> Alpha produces identical reading-order text.
    let mut bwd_clip = CountingClipboard::with_sentinel("BWD_SENTINEL");
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))],
        mouse::Cursor::Available(Point::new(30.0, 56.0)),
        &mut bwd_clip,
    );
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(30.0, 24.0),
        })],
        mouse::Cursor::Available(Point::new(30.0, 24.0)),
        &mut bwd_clip,
    );
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))],
        mouse::Cursor::Available(Point::new(30.0, 24.0)),
        &mut bwd_clip,
    );
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[key_press("c", keyboard::Modifiers::COMMAND)],
        mouse::Cursor::Unavailable,
        &mut bwd_clip,
    );
    assert_eq!(bwd_clip.writes, 1);
    assert_eq!(bwd_clip.content, "Alpha Line\nBeta Line");

    // 7. Modal layer isolation: only modal_layer text is selected by Ctrl+Shift+A.
    let modal_root: Element<'_, TestMsg> = CrossBlockSelectionScope::new(column![
        SelectableText::new("Background").size(16.0).instance_id(10),
        SurfaceTag::modal_layer(SelectableText::new("ModalOnly").size(16.0).instance_id(11)),
    ])
    .into();
    let mut modal_ui = UserInterface::build(modal_root, bounds, Cache::default(), &mut renderer);
    let mut modal_clip = CountingClipboard::with_sentinel("MODAL_SENTINEL");
    let _ = dispatch_events(
        &mut modal_ui,
        &mut renderer,
        &[
            key_press("a", ctrl_shift()),
            key_press("c", keyboard::Modifiers::COMMAND),
        ],
        mouse::Cursor::Unavailable,
        &mut modal_clip,
    );
    assert_eq!(modal_clip.writes, 1);
    assert_eq!(modal_clip.content, "ModalOnly");
}

#[test]
fn p297_v03_text_pickup_overlay_zero_accidental_clicks_and_protected_isolation() {
    clear_active_display_text_selection();
    let mut renderer = headless_renderer();
    let bounds = Size::new(400.0, 260.0);

    let root: Element<'_, TestMsg> = TextPickupOverlay::new(
        column![
            SurfaceTag::interactive(button(text("ActionBtn")).on_press(TestMsg::ButtonClicked)),
            SelectableText::new("s3cr3t-pw")
                .size(16.0)
                .instance_id(21)
                .protected(true),
            SelectableText::new("RegularNote").size(16.0).instance_id(22),
        ]
        .spacing(12)
        .padding(16),
    )
    .into();

    let mut ui = UserInterface::build(root, bounds, Cache::default(), &mut renderer);
    let mut clip = CountingClipboard::with_sentinel("SENTINEL");
    let btn_pt = Point::new(40.0, 28.0);
    let secret_pt = Point::new(40.0, 66.0);

    // 1. Before pickup: button click fires normally (count == 1).
    let (_, msgs) = dispatch_events(
        &mut ui,
        &mut renderer,
        &[
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
        mouse::Cursor::Available(btn_pt),
        &mut clip,
    );
    assert_eq!(msgs, vec![TestMsg::ButtonClicked]);

    // 2. Enter pickup (Ctrl+Shift+X), click button -> ZERO accidental activation, copy label once!
    let (statuses, _) = dispatch_events(
        &mut ui,
        &mut renderer,
        &[key_press("x", ctrl_shift())],
        mouse::Cursor::Unavailable,
        &mut clip,
    );
    assert_eq!(statuses, vec![Status::Captured]);

    let (_, msgs_in_pickup) = dispatch_events(
        &mut ui,
        &mut renderer,
        &[
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
        mouse::Cursor::Available(btn_pt),
        &mut clip,
    );
    assert!(
        msgs_in_pickup.is_empty(),
        "button must NOT fire during pickup mode"
    );

    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[key_press("c", keyboard::Modifiers::COMMAND)],
        mouse::Cursor::Unavailable,
        &mut clip,
    );
    assert_eq!(clip.writes, 1);
    assert_eq!(clip.content, "ActionBtn");

    // 3. Re-enter pickup (auto_exit_on_copy exited after copy) and try clicking protected text.
    let mut prot_clip = CountingClipboard::with_sentinel("PROTECTED_SENTINEL");
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[key_press("x", ctrl_shift())],
        mouse::Cursor::Unavailable,
        &mut prot_clip,
    );
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
        mouse::Cursor::Available(secret_pt),
        &mut prot_clip,
    );
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[key_press("c", keyboard::Modifiers::COMMAND)],
        mouse::Cursor::Unavailable,
        &mut prot_clip,
    );
    assert_eq!(prot_clip.writes, 0);
    assert_eq!(prot_clip.content, "PROTECTED_SENTINEL");

    // 4. Escape exits pickup -> button click works again.
    let (esc_status, _) = dispatch_events(
        &mut ui,
        &mut renderer,
        &[escape_press()],
        mouse::Cursor::Unavailable,
        &mut prot_clip,
    );
    assert_eq!(esc_status, vec![Status::Captured]);

    let (_, msgs_after_exit) = dispatch_events(
        &mut ui,
        &mut renderer,
        &[
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
        mouse::Cursor::Available(btn_pt),
        &mut prot_clip,
    );
    assert_eq!(msgs_after_exit, vec![TestMsg::ButtonClicked]);
}

#[test]
fn p297_v04_composite_surfaces_table_popover_overlay_canvas() {
    clear_active_display_text_selection();
    let mut renderer = headless_renderer();
    let bounds = Size::new(500.0, 320.0);

    // 1. Table: \t between cells in the same row, \n across rows.
    let table_view: View<TestMsg> = View::table(
        vec![View::text("Name"), View::text("Role")],
        vec![vec![View::text("Alice"), View::text("Admin")]],
    )
    .build();
    let table_root: Element<'_, TestMsg> = CrossBlockSelectionScope::new(table_view.into_iced()).into();
    let mut table_ui = UserInterface::build(table_root, bounds, Cache::default(), &mut renderer);
    let mut table_clip = CountingClipboard::with_sentinel("TABLE_SENTINEL");
    let _ = dispatch_events(
        &mut table_ui,
        &mut renderer,
        &[
            key_press("a", ctrl_shift()),
            key_press("c", keyboard::Modifiers::COMMAND),
        ],
        mouse::Cursor::Unavailable,
        &mut table_clip,
    );
    assert_eq!(table_clip.writes, 1);
    assert_eq!(table_clip.content, "Name\tRole\nAlice\tAdmin");

    // 2. Canvas with CanvasLabel at scaled coordinates.
    let canvas_view: View<TestMsg> = View::Canvas {
        scene: CanvasScene {
            strokes: Vec::new(),
            nodes: Vec::new(),
            edges: Vec::new(),
            labels: vec![CanvasLabel {
                x: 20.0,
                y: 20.0,
                text: "ChartLabel42".to_string(),
                color: "#111111".to_string(),
                size: 16.0,
            }],
        },
        logical_extent: Some((200.0, 100.0)),
        clear: Some("#ffffff".to_string()),
        on_pen_start: None,
        on_pen_move: None,
        on_pen_end: None,
        on_hit: None,
        style: Style::parse("w-full h-40").ok(),
    };
    let canvas_root: Element<'_, TestMsg> =
        CrossBlockSelectionScope::new(iced::widget::container(canvas_view.into_iced()).width(Length::Fixed(400.0)).height(Length::Fixed(200.0))).into();
    let mut canvas_ui = UserInterface::build(canvas_root, bounds, Cache::default(), &mut renderer);
    let mut canvas_clip = CountingClipboard::with_sentinel("CANVAS_SENTINEL");
    let _ = dispatch_events(
        &mut canvas_ui,
        &mut renderer,
        &[
            key_press("a", ctrl_shift()),
            key_press("c", keyboard::Modifiers::COMMAND),
        ],
        mouse::Cursor::Unavailable,
        &mut canvas_clip,
    );
    assert_eq!(canvas_clip.writes, 1);
    assert_eq!(canvas_clip.content, "ChartLabel42");

    // 3. Blocking Overlay isolates background text.
    // Give the base layer real modal-host dimensions so the padded dialog overlay has non-zero bounds.
    let overlay_view: View<TestMsg> = View::Overlay {
        base: Box::new(
            View::container(View::text("BehindModal"))
                .style("w-96 h-60")
                .build(),
        ),
        content: Box::new(
            View::container(View::text("DialogBody"))
                .style("bg-background p-4")
                .build(),
        ),
        position: OverlayPosition::default(),
    };
    let overlay_root: Element<'_, TestMsg> =
        CrossBlockSelectionScope::new(overlay_view.into_iced()).into();
    let mut overlay_ui =
        UserInterface::build(overlay_root, bounds, Cache::default(), &mut renderer);
    let mut overlay_clip = CountingClipboard::with_sentinel("OVERLAY_SENTINEL");
    let _ = dispatch_events(
        &mut overlay_ui,
        &mut renderer,
        &[
            key_press("a", ctrl_shift()),
            key_press("c", keyboard::Modifiers::COMMAND),
        ],
        mouse::Cursor::Unavailable,
        &mut overlay_clip,
    );
    assert_eq!(overlay_clip.writes, 1);
    assert_eq!(overlay_clip.content, "DialogBody");

    // 4. Open Popover collects panel text via overlay::Element::operate.
    let popover_view: View<TestMsg> = View::Popover {
        anchor: PopoverAnchor::Widget(Box::new(View::text("AnchorText"))),
        content: Box::new(View::text("PopoverText")),
        placement: PopoverPlacement::Bottom,
        open: true,
        on_dismiss: None,
    };
    let popover_root: Element<'_, TestMsg> =
        CrossBlockSelectionScope::new(popover_view.into_iced()).into();
    let mut popover_ui =
        UserInterface::build(popover_root, bounds, Cache::default(), &mut renderer);
    let mut popover_clip = CountingClipboard::with_sentinel("POPOVER_SENTINEL");
    let _ = dispatch_events(
        &mut popover_ui,
        &mut renderer,
        &[
            key_press("a", ctrl_shift()),
            key_press("c", keyboard::Modifiers::COMMAND),
        ],
        mouse::Cursor::Unavailable,
        &mut popover_clip,
    );
    assert_eq!(popover_clip.writes, 1);
    assert!(
        popover_clip.content.contains("PopoverText"),
        "expected PopoverText in {:?}",
        popover_clip.content
    );
}

#[test]
fn p297_v05_dedicated_engine_and_input_focus_isolation() {
    clear_active_display_text_selection();
    let mut renderer = headless_renderer();
    let bounds = Size::new(420.0, 280.0);

    // 1. Input (normal + password) alongside display text inside TextPickupOverlay(CrossBlockSelectionScope).
    let view: View<TestMsg> = View::col()
        .padding(16)
        .spacing(12)
        .child(View::text("HeaderNote"))
        .child(View::input("Normal").value("TypedVal").build())
        .child(View::input("Pass").value("TopSecretPw").password().build())
        .build();

    let root: Element<'_, TestMsg> =
        TextPickupOverlay::new(CrossBlockSelectionScope::new(view.into_iced())).into();
    let mut ui = UserInterface::build(root, bounds, Cache::default(), &mut renderer);

    // Ctrl+Shift+A + Ctrl+C copies display text only; password value never leaks.
    let mut clip = CountingClipboard::with_sentinel("SENTINEL");
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[
            key_press("a", ctrl_shift()),
            key_press("c", keyboard::Modifiers::COMMAND),
        ],
        mouse::Cursor::Unavailable,
        &mut clip,
    );
    assert_eq!(clip.writes, 1);
    assert_eq!(clip.content, "HeaderNote");
    assert!(!clip.content.contains("TopSecretPw"));

    // Clicking/focusing normal TextInput (y ~ 56) clears active cross-block selection.
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
        mouse::Cursor::Available(Point::new(40.0, 56.0)),
        &mut clip,
    );
    let mut clip_after_focus = CountingClipboard::with_sentinel("AFTER_FOCUS");
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[key_press("c", keyboard::Modifiers::COMMAND)],
        mouse::Cursor::Unavailable,
        &mut clip_after_focus,
    );
    assert_eq!(clip_after_focus.writes, 0);
    assert_eq!(clip_after_focus.content, "AFTER_FOCUS");

    // Entering pickup mode (Ctrl+Shift+X) + Ctrl+A + Ctrl+C still NEVER exposes password value.
    let mut pickup_clip = CountingClipboard::with_sentinel("PICKUP_SENTINEL");
    let _ = dispatch_events(
        &mut ui,
        &mut renderer,
        &[
            key_press("x", ctrl_shift()),
            key_press("a", keyboard::Modifiers::COMMAND),
            key_press("c", keyboard::Modifiers::COMMAND),
        ],
        mouse::Cursor::Unavailable,
        &mut pickup_clip,
    );
    assert!(!pickup_clip.content.contains("TopSecretPw"));

    // 2. View::Rich with on_selection (Reader/AutoDown anchor callback):
    // Cross-block Ctrl+Shift+A + Ctrl+C copies plain text WITHOUT firing Rich::on_selection.
    let rich_view: View<TestMsg> = View::Rich {
        spans: vec![
            RichSpanView::new("Chapter ", None),
            RichSpanView::new("Paragraph", None),
        ],
        style: None,
        on_selection: Some(RichSelectionCallback::new(|start, end| {
            Some(TestMsg::RichSelected(start, end))
        })),
        on_link: None,
    };
    let rich_root: Element<'_, TestMsg> =
        CrossBlockSelectionScope::new(rich_view.into_iced()).into();
    let mut rich_ui = UserInterface::build(rich_root, bounds, Cache::default(), &mut renderer);
    let mut rich_clip = CountingClipboard::with_sentinel("RICH_SENTINEL");
    let (_, msgs) = dispatch_events(
        &mut rich_ui,
        &mut renderer,
        &[
            key_press("a", ctrl_shift()),
            key_press("c", keyboard::Modifiers::COMMAND),
        ],
        mouse::Cursor::Unavailable,
        &mut rich_clip,
    );
    assert_eq!(rich_clip.writes, 1);
    assert_eq!(rich_clip.content, "Chapter Paragraph");
    assert!(
        msgs.is_empty(),
        "cross-block copy must NOT forge Rich::on_selection annotation callbacks: {msgs:?}"
    );
}
