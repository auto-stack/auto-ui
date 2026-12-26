//! PLAN-293 (ACS-20A): AutoUI default display text selection, Ctrl+A, and copy
//! end-to-end verification suite covering V-01 through V-07.

#![cfg(feature = "ace-bridge")]

use std::path::PathBuf;
use std::time::Instant;

use auto_ui_compiler::aura::extract_widget_from_decl;
use auto_ui_compiler::aura::schema::AuraSchema;
use auto_ui_compiler::aura::schema_loader::load_default_schema;
use auto_ui_compiler::ui_gen::rust::RustGenerator;
use auto_ui_compiler::ui_gen::vue::VueGenerator;
use auto_ui_runtime::ui::ace_native::AceNativeSession;
use auto_ui_runtime::ui::ace_package_sfc::generate_package_sfc;
use auto_ui_runtime::ui::iced::selectable_text::{SelectableText, State as SelectableTextState};
use auto_ui_runtime::ui::iced::IntoIcedElement;
use auto_ui_runtime::ui::style::Style;
use auto_ui_runtime::ui::view::{RichSelectionCallback, RichSpanView, View};
use auto_ui_runtime::ui::vnode::VNodeProps;
use auto_ui_runtime::ui::vnode_converter::view_to_vtree;
use iced::advanced::Clipboard;
use iced::widget::text::clear_active_display_text_selection;
use iced::{keyboard, Event};
use iced_test::simulator;

#[derive(Clone, Debug, PartialEq, Eq)]
enum TestMsg {
    ButtonClicked,
    MouseAreaClicked,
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

/// V-01: All four consumers (schema, ACE native/SFC/View/VNode, A2R, Vue/A2Vue)
/// agree on ordinary display text default selectable=true, explicit false opt-out,
/// and button inner text non-selectability.
#[test]
fn p293_v01_all_four_consumers_role_and_opt_out_parity() {
    // 1. Schema (both AuraSchema fallback and aura.at loader) default to "true".
    let fallback_schema = AuraSchema::new();
    for tag in ["text", "label"] {
        let el = fallback_schema.get_element(tag).expect(tag);
        let prop = el
            .props
            .iter()
            .find(|p| p.name == "selectable")
            .expect("selectable prop");
        assert_eq!(
            prop.default,
            Some("true"),
            "schema.rs {tag}.selectable must default to true"
        );
    }
    let loaded_schema = load_default_schema().expect("aura.at schema loads");
    for tag in ["text", "label"] {
        let el = loaded_schema.get_element(tag).expect(tag);
        let prop = el
            .props
            .iter()
            .find(|p| p.name == "selectable")
            .expect("selectable prop");
        assert_eq!(
            prop.default,
            Some("true"),
            "aura.at {tag}.selectable must default to true"
        );
    }

    // 2. ACE native snapshot (cross-platform verification of omitted=true, explicit true/false).
    const ACE_SRC: &str = r#"
node Probe {
    model { var x str = "ok" }
    view {
        text "plain" {}
        text "explicit_on" { style: "text-sm", selectable: true }
        text "explicit_off" { selectable: false }
    }
}
"#;
    let session = AceNativeSession::load(ACE_SRC, "probe.at").expect("ace native session loads");
    assert_eq!(session.snapshot.texts.len(), 3);
    assert_eq!(session.snapshot.texts[0].value, "plain");
    assert!(
        session.snapshot.texts[0].selectable,
        "omitted selectable must default to true"
    );
    assert_eq!(session.snapshot.texts[1].value, "explicit_on");
    assert!(session.snapshot.texts[1].selectable);
    assert_eq!(session.snapshot.texts[2].value, "explicit_off");
    assert!(
        !session.snapshot.texts[2].selectable,
        "explicit selectable: false must stay false"
    );

    // 3. View & VNode passthrough.
    let v_default: View<TestMsg> = View::text("hello");
    let v_styled: View<TestMsg> = View::text_styled("styled", "font-mono");
    let v_locked: View<TestMsg> = View::text("locked").with_selectable(false);
    let v_rich: View<TestMsg> = View::Rich {
        spans: vec![
            RichSpanView::new("span-a", None),
            RichSpanView::new("span-b", None),
        ],
        style: None,
        on_selection: None,
        on_link: None,
    };
    assert!(matches!(
        view_to_vtree(v_default).root().unwrap().props,
        VNodeProps::Text {
            selectable: true,
            ..
        }
    ));
    assert!(matches!(
        view_to_vtree(v_styled).root().unwrap().props,
        VNodeProps::Text {
            selectable: true,
            ..
        }
    ));
    assert!(matches!(
        view_to_vtree(v_locked).root().unwrap().props,
        VNodeProps::Text {
            selectable: false,
            ..
        }
    ));
    assert!(matches!(
        view_to_vtree(v_rich).root().unwrap().props,
        VNodeProps::Text {
            selectable: true,
            ..
        }
    ));

    // 4. Sample .at through A2R codegen & Vue codegen & ACE package SFC.
    let sample_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/display-text-selection/sample.at");
    let sample_src = std::fs::read_to_string(&sample_path).expect("sample.at exists");
    let ast = auto_ui_compiler::parse_ui(&sample_src).expect("sample.at parses");
    let decl = ast
        .domain_stmts()
        .find_map(|s| match s {
            auto_ui_dialect::UiStmt::WidgetDecl(d) => Some(d),
            _ => None,
        })
        .expect("widget decl in sample.at");
    let widget = extract_widget_from_decl(decl).expect("extract widget from sample.at");

    let mut rust_gen = RustGenerator::new();
    let rust_out = rust_gen
        .generate_rust(&widget)
        .expect("A2R compiles sample.at");
    assert!(
        rust_out.contains("View::text(\"auto.os.theme.default_accent\".to_string())"),
        "A2R plain text uses default-selectable View::text:\n{rust_out}"
    );
    assert!(
        rust_out.contains("View::text(\"Locked non-selectable text\".to_string()).with_selectable(false)"),
        "A2R preserves explicit selectable: false:\n{rust_out}"
    );
    assert!(
        rust_out.contains(".with_selectable(self.dynamic_selectable)"),
        "A2R preserves dynamic selectable binding:\n{rust_out}"
    );

    let mut vue_gen = VueGenerator::new();
    let vue_out = vue_gen
        .generate_sfc(&widget)
        .expect("Vue compiles sample.at");
    assert!(
        vue_out.contains("style=\"user-select: text\">auto.os.theme.default_accent</span>"),
        "Vue emits user-select: text even inside select-none parent:\n{vue_out}"
    );
    assert!(
        vue_out.contains("style=\"user-select: none\"") && vue_out.contains("Locked non-selectable text"),
        "Vue preserves explicit selectable: false as user-select: none:\n{vue_out}"
    );
    assert!(
        (vue_out.contains("for=\"email-input\"") || vue_out.contains(":for=\"'email-input'\""))
            && vue_out.contains("window.getSelection"),
        "Vue label(for) carries drag-safe click guard:\n{vue_out}"
    );
    assert!(
        !vue_out.contains("style=\"user-select: text\">Inside Button Label"),
        "Vue never emits user-select: text on text inside a button:\n{vue_out}"
    );

    // 5. ACE package SFC template lane.
    let pkg_src = r#"widget PkgProbe {
    view {
        col (style: "select-none") {
            h1 "Title" {}
            text "Field Name" {}
            text "Locked" { selectable: false }
            label "Email" { for: "email" }
            button "Go" { text "BtnInner" {} }
        }
    }
}
"#;
    let unit = ace_core::source::packages::PackageModuleInput {
        package: "probe".to_owned(),
        version: "1.0.0".to_owned(),
        id: "main".to_owned(),
        source: pkg_src.to_owned(),
        provider: None,
    };
    let sfc = generate_package_sfc(&[unit], "probe::main").expect("package SFC generates");
    assert!(
        sfc.contains("style=\"user-select: text\">Title</h1>"),
        "SFC h1 selectable:\n{sfc}"
    );
    assert!(
        sfc.contains("style=\"user-select: text\">Field Name</span>"),
        "SFC text selectable:\n{sfc}"
    );
    assert!(
        sfc.contains("style=\"user-select: none\">Locked</span>"),
        "SFC false opt-out:\n{sfc}"
    );
    assert!(
        sfc.contains("for=\"email\"") && sfc.contains("window.getSelection"),
        "SFC label(for) guard:\n{sfc}"
    );
    assert!(
        !sfc.contains("style=\"user-select: text\">BtnInner"),
        "SFC button child excluded:\n{sfc}"
    );
}

/// V-02: Non-origin padded offsets, font-mono code text, underline text, and
/// View::Rich multi-span text all render through View -> into_iced and remain
/// selectable without bypassing selection.
#[test]
fn p293_v02_non_origin_code_underline_and_rich_projection_selectable() {
    clear_active_display_text_selection();

    let view: View<TestMsg> = View::col()
        .padding(40)
        .spacing(12)
        .child(View::text_styled("code_token_alpha", "font-mono text-sm"))
        .child(View::text_styled("underlined_note", "underline text-sm"))
        .child(View::Rich {
            spans: vec![
                RichSpanView::new("Rich ", None),
                RichSpanView::new("multi-span", Style::parse("font-bold").ok()),
                RichSpanView::new(" paragraph", None),
            ],
            style: None,
            on_selection: Some(RichSelectionCallback::new(|start, end| {
                Some(TestMsg::RichSelected(start, end))
            })),
            on_link: None,
        })
        .build();

    let element = view.into_iced();
    let mut ui = simulator(element);
    assert!(
        ui.find("code_token_alpha").is_ok(),
        "font-mono text must be present"
    );
    assert!(
        ui.find("underlined_note").is_ok(),
        "underline text must be present"
    );

    let code_bounds = iced_test::selector::Bounded::bounds(&ui.find("code_token_alpha").unwrap());
    assert!(
        code_bounds.x >= 40.0 && code_bounds.y >= 40.0,
        "non-origin padded bounds: {code_bounds:?}"
    );
    ui.click("code_token_alpha")
        .expect("font-mono code block clickable");

    // View::Rich direct click + Ctrl+A through Simulator fires on_selection covering full UTF-16 length!
    ui.click("Rich multi-span paragraph")
        .expect("Rich multi-span paragraph clickable");
    let _ = ui.simulate([Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Character("a".into()),
        modified_key: keyboard::Key::Character("a".into()),
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::KeyA),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::COMMAND,
        text: None,
        repeat: false,
    })]);
    let msgs: Vec<TestMsg> = ui.into_messages().collect();
    let expected_len = "Rich multi-span paragraph".len();
    assert!(
        msgs.iter()
            .any(|m| matches!(m, TestMsg::RichSelected(0, end) if *end == expected_len)),
        "View::Rich Ctrl+A must select full multi-span range 0..{expected_len}; got {msgs:?}"
    );
}

/// V-03 & V-04: Content swap invalidation, CJK/combining/emoji/newline/tab
/// preservation, and context menu select-all + copy parity.
#[test]
fn p293_v03_v04_context_menu_cjk_emoji_and_content_swap_sentinel() {
    clear_active_display_text_selection();
    let complex = "auto.os.theme\t中文 e\u{0301} 🚀\nline2";
    let w = SelectableText::new(complex)
        .size(14.0)
        .instance_id(901);
    let mut state = SelectableTextState::default();
    let mut clip = CountingClipboard::with_sentinel("SENTINEL");

    assert!(w.apply_context_select_all(&mut state));
    assert!(w.apply_context_copy(&mut state, &mut clip));
    assert_eq!(clip.writes, 1);
    assert_eq!(clip.content, complex);

    // Swap content to equal-length different string -> stale selection MUST invalidate,
    // zero clipboard writes, sentinel stays untouched!
    let mut clip2 = CountingClipboard::with_sentinel("SENTINEL_2");
    let w_other = SelectableText::new("OTHER_CONTENT_WITH_SAME_LEN_XY")
        .size(14.0)
        .instance_id(901);
    assert!(!w_other.apply_context_copy(&mut state, &mut clip2));
    assert_eq!(clip2.writes, 0);
    assert_eq!(clip2.content, "SENTINEL_2");

    // Re-sync and test same-text different instance_id -> also invalidates!
    assert!(w_other.apply_context_select_all(&mut state));
    let w_new_inst = SelectableText::new("OTHER_CONTENT_WITH_SAME_LEN_XY")
        .size(14.0)
        .instance_id(902);
    assert!(!w_new_inst.apply_context_copy(&mut state, &mut clip2));
    assert_eq!(clip2.writes, 0);
    assert_eq!(clip2.content, "SENTINEL_2");
}

/// V-05: Button inner text never steals button clicks; protected blocks never
/// write to clipboard.
#[test]
fn p293_v05_button_click_isolation_and_protected_zero_leak() {
    clear_active_display_text_selection();

    let view: View<TestMsg> = View::col()
        .padding(16)
        .spacing(12)
        .child(View::text("auto.os.theme.default_accent"))
        .child(View::Button {
            label: "Run Action".to_string(),
            onclick: TestMsg::ButtonClicked,
            style: Style::parse("px-4 py-2").ok(),
            on_right_click: None,
            content: Some(Box::new(View::text("Inner Button Text"))),
            disabled: false,
            keyboard: None,
        })
        .child(View::input("Type here").value("initial_input_val").build())
        .build();

    let element = view.into_iced();
    let mut ui = simulator(element);

    // Click the button's inner text -> button MUST fire exactly once!
    ui.click("Inner Button Text")
        .expect("button inner text clickable");
    let msgs: Vec<TestMsg> = ui.into_messages().collect();
    let click_count = msgs
        .iter()
        .filter(|m| matches!(m, TestMsg::ButtonClicked))
        .count();
    assert_eq!(
        click_count, 1,
        "Button inner text must never steal button click; msgs={msgs:?}"
    );

    // Protected selectable block must yield zero clipboard writes on context copy.
    let protected = SelectableText::new("super-secret-token")
        .size(14.0)
        .protected(true);
    let mut pstate = SelectableTextState::default();
    let mut pclip = CountingClipboard::with_sentinel("KEEP_SECRET_SAFE");
    assert!(!protected.apply_context_select_all(&mut pstate));
    assert!(!protected.apply_context_copy(&mut pstate, &mut pclip));
    assert_eq!(pclip.writes, 0);
    assert_eq!(pclip.content, "KEEP_SECRET_SAFE");
}

/// V-07: Performance budget on 300 readonly display rows + 4KB code block:
/// initial projection/layout + selection + copy must complete quickly without
/// per-frame full-tree selection duplication.
#[test]
fn p293_v07_large_readonly_rows_and_long_code_block_performance() {
    clear_active_display_text_selection();
    let start = Instant::now();

    let mut col = View::<TestMsg>::col().spacing(4);
    for i in 0..300 {
        col = col.child(View::text(format!(
            "row-{i:03}: auto.os.service.status = running"
        )));
    }
    let long_code = (0..120)
        .map(|i| format!("let entry_{i:03} = \"value_{i:03}_payload_data\";\n"))
        .collect::<String>();
    col = col.child(View::text_styled(long_code.clone(), "font-mono text-xs"));

    let view = col.build();
    let t_build = start.elapsed();

    let element = view.into_iced();
    let mut ui = simulator(element);
    let t_layout = start.elapsed();

    assert!(ui.find("row-000: auto.os.service.status = running").is_ok());
    let code_w = SelectableText::new(&long_code)
        .size(12.0)
        .instance_id(777);
    let mut state = SelectableTextState::default();
    let mut clip = CountingClipboard::with_sentinel("");
    assert!(code_w.apply_context_select_all(&mut state));
    assert!(code_w.apply_context_copy(&mut state, &mut clip));
    assert_eq!(clip.content.len(), long_code.len());
    assert_eq!(clip.writes, 1);

    let total = start.elapsed();
    eprintln!(
        "[PLAN-293 V-07 perf] 300 rows + {}B code: build={:?}, layout={:?}, total={:?}",
        long_code.len(),
        t_build,
        t_layout,
        total
    );
    assert!(
        total.as_secs_f64() < 5.0,
        "V-07 perf budget exceeded: total={total:?} (limit 5s)"
    );
}

/// Review P1-1 regression: interactive View::MouseArea (clickable text, chart
/// legends, sortable table headers, clickable rows/links) keeps click ownership
/// and default-selectable inner View::Text must not steal pointer press events.
#[test]
fn p293_p1_mouse_area_click_not_stolen_by_default_selectable_text() {
    clear_active_display_text_selection();

    let view: View<TestMsg> = View::col()
        .padding(16)
        .spacing(12)
        .child(View::MouseArea {
            content: Box::new(View::text("Clickable Row Label")),
            on_enter: None,
            on_exit: None,
            on_double_click: None,
            on_click: Some(TestMsg::MouseAreaClicked),
            on_context_menu: None,
            on_release: None,
            on_move: None,
            logical_extent: None,
            style: None,
        })
        .build();

    let mut ui = simulator(view.into_iced());
    ui.click("Clickable Row Label")
        .expect("MouseArea inner text clickable");
    let msgs: Vec<TestMsg> = ui.into_messages().collect();
    let clicks = msgs
        .iter()
        .filter(|m| matches!(m, TestMsg::MouseAreaClicked))
        .count();
    assert_eq!(
        clicks, 1,
        "Interactive MouseArea must fire on_click exactly once; msgs={msgs:?}"
    );
}

/// Review P1-2 regression: dragging inside a scrolled Scrollable (non-zero
/// vertical scroll offset) selects visible Rich text using Scrollable-translated
/// cursor coordinates rather than collapsing to offset 0.
#[test]
fn p293_p1_scrolled_scrollable_rich_drag_selects_visible_range() {
    clear_active_display_text_selection();

    let col = View::<TestMsg>::col()
        .child(View::container(View::empty()).height(200).build())
        .child(View::Rich {
            spans: vec![RichSpanView::new("scrolled_rich_target_text", None)],
            style: None,
            on_selection: Some(RichSelectionCallback::new(|start, end| {
                Some(TestMsg::RichSelected(start, end))
            })),
            on_link: None,
        })
        .build();

    let view = View::scrollable(col).height(80).build();
    let mut ui = simulator(view.into_iced());

    // Scroll down so the Rich paragraph (at content y=200) enters the 80px viewport
    // at a non-zero vertical scroll offset (max scroll = 220 - 80 = 140 -> visible y ~ 60).
    ui.point_at(iced::Point::new(40.0, 40.0));
    let _ = ui.simulate([Event::Mouse(iced::mouse::Event::WheelScrolled {
        delta: iced::mouse::ScrollDelta::Pixels { x: 0.0, y: -200.0 },
    })]);

    let target = ui
        .find("scrolled_rich_target_text")
        .expect("scrolled Rich paragraph must be discoverable");
    let content_bounds = iced_test::selector::Bounded::bounds(&target);
    let visible = iced_test::selector::Bounded::visible_bounds(&target)
        .expect("Rich paragraph must be visible after scrolling down");
    assert!(
        visible.y < content_bounds.y - 50.0,
        "expected non-zero scroll translation: visible={visible:?}, content={content_bounds:?}"
    );

    // Drag across the visible scrolled Rich paragraph in window coordinates.
    // Match iced_winit: point_at updates cursor before CursorMoved is dispatched so
    // Scrollable translates cursor into content space while event stays in window space.
    let y_mid = visible.y + visible.height * 0.5;
    let drag_start = iced::Point::new(visible.x + 4.0, y_mid);
    let drag_end = iced::Point::new(visible.x + (visible.width * 0.7).max(60.0), y_mid);
    ui.point_at(drag_start);
    let _ = ui.simulate([Event::Mouse(iced::mouse::Event::ButtonPressed(
        iced::mouse::Button::Left,
    ))]);
    ui.point_at(drag_end);
    let _ = ui.simulate([
        Event::Mouse(iced::mouse::Event::CursorMoved { position: drag_end }),
        Event::Mouse(iced::mouse::Event::ButtonReleased(
            iced::mouse::Button::Left,
        )),
    ]);

    let msgs: Vec<TestMsg> = ui.into_messages().collect();
    assert!(
        msgs.iter()
            .any(|m| matches!(m, TestMsg::RichSelected(s, e) if e > s && (*e - *s) >= 4)),
        "scrolled Rich drag must select a non-empty visible substring (>= 4 bytes); got {msgs:?}"
    );
}

/// Review P2-2 & P2-1 regression: A2R kit elements (badge/th/td) preserve
/// explicit `selectable: false`, and Vue shadcn `<label for>` with explicit
/// `onclick` or dynamic `selectable` + `fontFamily` never emit duplicate attrs.
#[test]
fn p293_p2_kit_selectable_and_vue_no_duplicate_attrs() {
    let src = r#"
widget KitAndVueAttrs {
    model {
        var can_sel bool = true
        var family str = "monospace"
    }
    msg { LabelTap }
    view {
        col {
            badge "LockedBadge" { selectable: false }
            th "LockedHeader" { selectable: false }
            label "TapLabel" { for: "field-1", onclick: .LabelTap }
            text "DynamicFont" { selectable: .can_sel, fontFamily: .family }
        }
    }
    on { .LabelTap -> {} }
}
"#;
    let ast = auto_ui_compiler::parse_ui(src).expect("kit/vue sample parses");
    let decl = ast
        .domain_stmts()
        .find_map(|s| match s {
            auto_ui_dialect::UiStmt::WidgetDecl(d) => Some(d),
            _ => None,
        })
        .expect("widget decl");
    let widget = extract_widget_from_decl(decl).expect("extract widget");

    let mut rust_gen = RustGenerator::new();
    let rust_out = rust_gen.generate_rust(&widget).expect("A2R generates");
    assert_eq!(
        rust_out.matches(".with_selectable(false)").count(),
        2,
        "badge and th with explicit selectable: false must emit .with_selectable(false):\n{rust_out}"
    );

    let mut vue_gen = VueGenerator::new();
    let vue_out = vue_gen.generate_sfc(&widget).expect("Vue generates");
    for line in vue_out.lines() {
        assert!(
            line.matches("@click=").count() <= 1,
            "must never emit duplicate @click on a single element:\n{line}"
        );
        assert!(
            line.matches(":style=").count() <= 1,
            "must never emit duplicate :style on a single element:\n{line}"
        );
    }
}

/// Re-review P1 regression: clipped off-screen SelectableText inside a bounded
/// Scrollable receives `Cursor::Levitating` when clicking a sibling button below
/// the Scrollable; `ButtonPressed` must respect `cursor.position() == None` and
/// never steal clicks from external widgets.
#[test]
fn p293_p1_clipped_scrollable_text_never_steals_external_button_click() {
    clear_active_display_text_selection();

    let mut scroll_col = View::<TestMsg>::col().spacing(4);
    for i in 0..12 {
        scroll_col = scroll_col.child(View::text(format!("clipped scroll row {i:02}")));
    }

    let view: View<TestMsg> = View::col()
        .spacing(8)
        .child(View::scrollable(scroll_col.build()).height(60).build())
        .child(View::Button {
            label: "External Action Button".to_string(),
            onclick: TestMsg::ButtonClicked,
            style: Style::parse("px-4 py-2").ok(),
            on_right_click: None,
            content: None,
            disabled: false,
            keyboard: None,
        })
        .build();

    let mut ui = simulator(view.into_iced());
    ui.click("External Action Button")
        .expect("external button below bounded scrollable must be clickable");
    let msgs: Vec<TestMsg> = ui.into_messages().collect();
    let clicks = msgs
        .iter()
        .filter(|m| matches!(m, TestMsg::ButtonClicked))
        .count();
    assert_eq!(
        clicks, 1,
        "Clipped SelectableText inside Scrollable must never steal external button click; msgs={msgs:?}"
    );
}

#[derive(Default)]
struct CaptureClipboard {
    writes: Vec<String>,
}

impl Clipboard for CaptureClipboard {
    fn read(&self, _kind: iced::advanced::clipboard::Kind) -> Option<String> {
        self.writes.last().cloned()
    }
    fn write(&mut self, _kind: iced::advanced::clipboard::Kind, contents: String) {
        self.writes.push(contents);
    }
}

fn win_headless_renderer() -> iced::Renderer {
    use iced::advanced::renderer::Headless as _;
    iced_test::futures::futures::executor::block_on(iced::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
        None,
    ))
    .expect("headless renderer")
}

fn win_ctrl_key(ch: &str) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Character(ch.into()),
        modified_key: keyboard::Key::Character(ch.into()),
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::CTRL,
        text: None,
        repeat: false,
    })
}

fn win_esc_key() -> Event {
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

fn win_click_at<M: Clone + 'static>(
    ui: &mut iced_runtime::UserInterface<'_, M, iced::Theme, iced::Renderer>,
    r: &mut iced::Renderer,
    pt: iced::Point,
    cb: &mut CaptureClipboard,
    msgs: &mut Vec<M>,
) {
    let _ = ui.update(
        &[
            Event::Mouse(iced::mouse::Event::ButtonPressed(
                iced::mouse::Button::Left,
            )),
            Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            )),
        ],
        iced::mouse::Cursor::Available(pt),
        r,
        cb,
        msgs,
    );
}

#[test]
fn p293_win_right_click_context_menu_selectable_text_and_rich() {
    clear_active_display_text_selection();
    let mut r = win_headless_renderer();
    let mut msgs: Vec<()> = Vec::new();
    let content = "hello menu";

    // A) SelectableText: disabled Copy no-op, Select All, Esc keeps selection, Copy, clamping.
    let el: iced::Element<'static, ()> = iced::widget::container(
        SelectableText::new(content)
            .size(16)
            .width(iced::Length::Fixed(180.0))
            .height(iced::Length::Fixed(28.0)),
    )
    .padding(iced::Padding {
        top: 20.0,
        right: 0.0,
        bottom: 0.0,
        left: 30.0,
    })
    .into();
    let mut ui = iced_runtime::UserInterface::build(
        el,
        iced::Size::new(320.0, 140.0),
        iced_runtime::user_interface::Cache::default(),
        &mut r,
    );
    let mut cb = CaptureClipboard::default();
    let anchor = iced::Point::new(40.0, 30.0);
    let copy_pt = iced::Point::new(anchor.x + 28.0, anchor.y + 4.0 + 14.0);
    let select_all_pt = iced::Point::new(anchor.x + 28.0, anchor.y + 4.0 + 42.0);

    let (_, rc1) = ui.update(
        &[Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Right,
        ))],
        iced::mouse::Cursor::Available(anchor),
        &mut r,
        &mut cb,
        &mut msgs,
    );
    assert!(rc1
        .iter()
        .any(|s| matches!(s, iced::event::Status::Captured)));
    let _ = ui.update(
        &[Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Left,
        ))],
        iced::mouse::Cursor::Available(copy_pt),
        &mut r,
        &mut cb,
        &mut msgs,
    );
    assert!(cb.writes.is_empty(), "disabled Copy must write nothing");

    let _ = ui.update(
        &[Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Right,
        ))],
        iced::mouse::Cursor::Available(anchor),
        &mut r,
        &mut cb,
        &mut msgs,
    );
    let _ = ui.update(
        &[Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Left,
        ))],
        iced::mouse::Cursor::Available(select_all_pt),
        &mut r,
        &mut cb,
        &mut msgs,
    );
    // Right-click -> Esc closes menu without clearing selection.
    let _ = ui.update(
        &[Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Right,
        ))],
        iced::mouse::Cursor::Available(anchor),
        &mut r,
        &mut cb,
        &mut msgs,
    );
    let _ = ui.update(
        &[win_esc_key()],
        iced::mouse::Cursor::Available(anchor),
        &mut r,
        &mut cb,
        &mut msgs,
    );
    let _ = ui.update(
        &[win_ctrl_key("c")],
        iced::mouse::Cursor::Available(anchor),
        &mut r,
        &mut cb,
        &mut msgs,
    );
    assert_eq!(cb.writes, vec![content.to_string()]);

    cb.writes.clear();
    let _ = ui.update(
        &[Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Right,
        ))],
        iced::mouse::Cursor::Available(anchor),
        &mut r,
        &mut cb,
        &mut msgs,
    );
    let _ = ui.update(
        &[Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Left,
        ))],
        iced::mouse::Cursor::Available(copy_pt),
        &mut r,
        &mut cb,
        &mut msgs,
    );
    assert_eq!(cb.writes, vec![content.to_string()]);

    // B) Clamped corner menu on SelectableText.
    let corner_el: iced::Element<'static, ()> = iced::widget::container(
        SelectableText::new(content)
            .size(16)
            .width(iced::Length::Fixed(180.0))
            .height(iced::Length::Fixed(28.0)),
    )
    .padding(iced::Padding {
        top: 90.0,
        right: 0.0,
        bottom: 0.0,
        left: 120.0,
    })
    .into();
    let mut corner_ui = iced_runtime::UserInterface::build(
        corner_el,
        iced::Size::new(300.0, 120.0),
        iced_runtime::user_interface::Cache::default(),
        &mut r,
    );
    let mut corner_cb = CaptureClipboard::default();
    let _ = corner_ui.update(
        &[Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Right,
        ))],
        iced::mouse::Cursor::Available(iced::Point::new(290.0, 110.0)),
        &mut r,
        &mut corner_cb,
        &mut msgs,
    );
    let _ = corner_ui.update(
        &[Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Left,
        ))],
        iced::mouse::Cursor::Available(iced::Point::new(172.0 + 24.0, 56.0 + 4.0 + 42.0)),
        &mut r,
        &mut corner_cb,
        &mut msgs,
    );
    let _ = corner_ui.update(
        &[win_ctrl_key("c")],
        iced::mouse::Cursor::Available(iced::Point::new(150.0, 100.0)),
        &mut r,
        &mut corner_cb,
        &mut msgs,
    );
    assert_eq!(corner_cb.writes, vec![content.to_string()]);

    // C) Rich multi-span right-click context menu.
    let rich_el = View::<()>::Rich {
        spans: vec![
            RichSpanView {
                content: "Hello ".into(),
                style: None,
                link: None,
            },
            RichSpanView {
                content: "Rich".into(),
                style: Style::parse("font-bold").ok(),
                link: None,
            },
        ],
        style: Style::parse("text-base").ok(),
        on_selection: None,
        on_link: None,
    }
    .into_iced();
    let mut rui = iced_runtime::UserInterface::build(
        rich_el,
        iced::Size::new(300.0, 120.0),
        iced_runtime::user_interface::Cache::default(),
        &mut r,
    );
    let mut rcb = CaptureClipboard::default();
    let r_anchor = iced::Point::new(10.0, 8.0);
    let _ = rui.update(
        &[Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Right,
        ))],
        iced::mouse::Cursor::Available(r_anchor),
        &mut r,
        &mut rcb,
        &mut msgs,
    );
    let _ = rui.update(
        &[Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Left,
        ))],
        iced::mouse::Cursor::Available(iced::Point::new(r_anchor.x + 28.0, r_anchor.y + 46.0)),
        &mut r,
        &mut rcb,
        &mut msgs,
    );
    let _ = rui.update(
        &[Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Right,
        ))],
        iced::mouse::Cursor::Available(r_anchor),
        &mut r,
        &mut rcb,
        &mut msgs,
    );
    let _ = rui.update(
        &[Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Left,
        ))],
        iced::mouse::Cursor::Available(iced::Point::new(r_anchor.x + 28.0, r_anchor.y + 18.0)),
        &mut r,
        &mut rcb,
        &mut msgs,
    );
    assert_eq!(rcb.writes, vec!["Hello Rich".to_string()]);
}

#[test]
fn p293_win_selection_scope_instance_id_invalidation() {
    clear_active_display_text_selection();
    let mut r = win_headless_renderer();
    let mut msgs: Vec<()> = Vec::new();

    // Text under SelectionScope.
    let build_text = |tag: &str, cache, r: &mut iced::Renderer| {
        let v = View::<()>::text_styled("same", "w-[160px] h-[28px]")
            .with_selection_instance(View::<()>::selection_instance_hash(tag));
        iced_runtime::UserInterface::build(v.into_iced(), iced::Size::new(300.0, 100.0), cache, r)
    };
    let mut ui = build_text("row-1", iced_runtime::user_interface::Cache::default(), &mut r);
    let mut cb = CaptureClipboard::default();
    win_click_at(&mut ui, &mut r, iced::Point::new(10.0, 10.0), &mut cb, &mut msgs);
    let _ = ui.update(
        &[win_ctrl_key("a"), win_ctrl_key("c")],
        iced::mouse::Cursor::Available(iced::Point::new(10.0, 10.0)),
        &mut r,
        &mut cb,
        &mut msgs,
    );
    assert_eq!(cb.writes, vec!["same".to_string()]);

    let mut ui_same = build_text("row-1", ui.into_cache(), &mut r);
    let mut cb_same = CaptureClipboard::default();
    let _ = ui_same.update(
        &[win_ctrl_key("c")],
        iced::mouse::Cursor::Available(iced::Point::new(10.0, 10.0)),
        &mut r,
        &mut cb_same,
        &mut msgs,
    );
    assert_eq!(cb_same.writes, vec!["same".to_string()]);

    let mut ui_next = build_text("row-2", ui_same.into_cache(), &mut r);
    let mut cb_next = CaptureClipboard::default();
    let (_, st_next) = ui_next.update(
        &[win_ctrl_key("c")],
        iced::mouse::Cursor::Available(iced::Point::new(10.0, 10.0)),
        &mut r,
        &mut cb_next,
        &mut msgs,
    );
    assert!(cb_next.writes.is_empty());
    assert!(st_next.iter().all(|s| matches!(s, iced::event::Status::Ignored)));

    // Rich under SelectionScope.
    let build_rich = |tag: &str, cache, r: &mut iced::Renderer| {
        let v = View::<()>::Rich {
            spans: vec![RichSpanView {
                content: "same".into(),
                style: None,
                link: None,
            }],
            style: Style::parse("text-base").ok(),
            on_selection: None,
            on_link: None,
        }
        .with_selection_instance(View::<()>::selection_instance_hash(tag));
        iced_runtime::UserInterface::build(v.into_iced(), iced::Size::new(300.0, 100.0), cache, r)
    };
    let mut rui = build_rich("r-1", iced_runtime::user_interface::Cache::default(), &mut r);
    let mut rcb = CaptureClipboard::default();
    win_click_at(&mut rui, &mut r, iced::Point::new(10.0, 8.0), &mut rcb, &mut msgs);
    let _ = rui.update(
        &[win_ctrl_key("a"), win_ctrl_key("c")],
        iced::mouse::Cursor::Available(iced::Point::new(10.0, 8.0)),
        &mut r,
        &mut rcb,
        &mut msgs,
    );
    assert_eq!(rcb.writes, vec!["same".to_string()]);
    let mut rui_next = build_rich("r-2", rui.into_cache(), &mut r);
    let mut rcb_next = CaptureClipboard::default();
    let _ = rui_next.update(
        &[win_ctrl_key("c")],
        iced::mouse::Cursor::Available(iced::Point::new(10.0, 8.0)),
        &mut r,
        &mut rcb_next,
        &mut msgs,
    );
    assert!(rcb_next.writes.is_empty());

    // VirtualMark window shift.
    let build_vm = |start: usize, end: usize, cache, r: &mut iced::Renderer| {
        let v = View::<()>::VirtualMark {
            key: "feed".into(),
            start,
            end,
            child: Box::new(View::text_styled("item", "w-[160px] h-[28px]")),
        };
        iced_runtime::UserInterface::build(v.into_iced(), iced::Size::new(300.0, 100.0), cache, r)
    };
    let mut vui = build_vm(0, 10, iced_runtime::user_interface::Cache::default(), &mut r);
    let mut vcb = CaptureClipboard::default();
    win_click_at(&mut vui, &mut r, iced::Point::new(10.0, 10.0), &mut vcb, &mut msgs);
    let _ = vui.update(
        &[win_ctrl_key("a"), win_ctrl_key("c")],
        iced::mouse::Cursor::Available(iced::Point::new(10.0, 10.0)),
        &mut r,
        &mut vcb,
        &mut msgs,
    );
    assert_eq!(vcb.writes, vec!["item".to_string()]);
    let mut vui_next = build_vm(10, 20, vui.into_cache(), &mut r);
    let mut vcb_next = CaptureClipboard::default();
    let _ = vui_next.update(
        &[win_ctrl_key("c")],
        iced::mouse::Cursor::Available(iced::Point::new(10.0, 10.0)),
        &mut r,
        &mut vcb_next,
        &mut msgs,
    );
    assert!(vcb_next.writes.is_empty());
}

#[test]
fn p293_win_clickable_row_container_and_mouse_area_preserve_clicks() {
    clear_active_display_text_selection();
    #[derive(Clone, Debug, PartialEq)]
    enum Msg {
        Row,
        Cont,
        Ma,
    }
    let view = View::col()
        .child(View::Row {
            children: vec![View::text_styled("NavRow", "w-[140px] h-[28px]")],
            spacing: 0,
            padding: 0,
            style: Style::parse("w-[140px] h-[28px]").ok(),
            onclick: Some(Msg::Row),
            on_right_click: None,
        })
        .child(View::Container {
            child: Box::new(View::text_styled("Card", "w-[140px] h-[28px]")),
            padding: 0,
            width: None,
            height: None,
            center_x: false,
            center_y: false,
            style: Style::parse("w-[140px] h-[28px]").ok(),
            onclick: Some(Msg::Cont),
            on_right_click: None,
        })
        .child(View::MouseArea {
            content: Box::new(View::text_styled("Sort", "w-[140px] h-[28px]")),
            on_enter: None,
            on_exit: None,
            on_double_click: None,
            on_click: Some(Msg::Ma),
            on_context_menu: None,
            on_release: None,
            on_move: None,
            logical_extent: None,
            style: None,
        })
        .build();
    let mut r = win_headless_renderer();
    let mut ui = iced_runtime::UserInterface::build(
        view.into_iced(),
        iced::Size::new(240.0, 120.0),
        iced_runtime::user_interface::Cache::default(),
        &mut r,
    );
    let mut cb = CaptureClipboard::default();
    let mut msgs = Vec::new();
    win_click_at(&mut ui, &mut r, iced::Point::new(20.0, 14.0), &mut cb, &mut msgs);
    assert_eq!(msgs, vec![Msg::Row]);
    msgs.clear();
    win_click_at(&mut ui, &mut r, iced::Point::new(20.0, 42.0), &mut cb, &mut msgs);
    assert_eq!(msgs, vec![Msg::Cont]);
    msgs.clear();
    win_click_at(&mut ui, &mut r, iced::Point::new(20.0, 70.0), &mut cb, &mut msgs);
    assert_eq!(msgs, vec![Msg::Ma]);
}

#[test]
fn p293_win_cross_process_os_clipboard_paste_and_failure_distinction() {
    use auto_ui_runtime::ui::clipboard::{clipboard_set_detailed, ClipboardWriteOutcome};

    let require_os = std::env::var("PLAN293_REQUIRE_OS_CLIPBOARD").as_deref() == Ok("1");
    let samples = ["Display Scale", "Hello 世界\t café 😀\nLine 2"];
    for sample in samples {
        let outcome = clipboard_set_detailed(sample);
        if outcome == ClipboardWriteOutcome::Failed {
            if require_os {
                panic!("PLAN293_REQUIRE_OS_CLIPBOARD=1 but clipboard_set_detailed failed for {sample:?}");
            }
            println!("V06_WINDOWS_OS_CLIPBOARD=DENIED_IN_SESSION");
            return;
        }
        assert_eq!(outcome, ClipboardWriteOutcome::Committed);
        #[cfg(windows)]
        {
            let out = std::process::Command::new("pwsh")
                .args([
                    "-NoProfile",
                    "-Command",
                    "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; Get-Clipboard -Raw",
                ])
                .output()
                .expect("spawn pwsh Get-Clipboard");
            assert!(out.status.success(), "pwsh Get-Clipboard failed");
            let pasted = String::from_utf8_lossy(&out.stdout)
                .trim_end_matches(&['\r', '\n'][..])
                .to_string();
            assert_eq!(
                pasted,
                sample.trim_end_matches(&['\r', '\n'][..]),
                "external process paste mismatch"
            );
            println!("PASS cross_process_paste: {sample:?} ({outcome:?})");
        }
    }
    #[cfg(windows)]
    println!("V06_WINDOWS_OS_CROSS_PROCESS_PASTE=VERIFIED");
}
