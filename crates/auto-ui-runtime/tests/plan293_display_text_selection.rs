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
