//! PLAN-283 (M3.5 Spark A2R): control props, form bindings, div->col text lowering,
//! 8-key col navigation dispatch, and PLAN-027 negative controls.

use auto_ui_compiler::aura::extract::extract_widget_from_decl;
use auto_ui_compiler::parse_ui;
use auto_ui_compiler::ui_gen::rust::RustGenerator;
use auto_ui_runtime::ui::view::View;

fn emit_rust(src: &str) -> String {
    let ast = parse_ui(src).unwrap_or_else(|e| panic!("parse_ui failed: {e}\nsource:\n{src}"));
    let decl = ast
        .domain_stmts()
        .find_map(|s| match s {
            auto_ui_dialect::UiStmt::WidgetDecl(d) => Some(d),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no widget decl found in:\n{src}"));
    let widget = extract_widget_from_decl(decl)
        .unwrap_or_else(|e| panic!("extract_widget_from_decl failed: {e}\nsource:\n{src}"));
    let mut gen = RustGenerator::new();
    gen.generate_rust(&widget)
        .unwrap_or_else(|e| panic!("generate_rust failed: {e}\nsource:\n{src}"))
}

#[test]
fn v01_button_title_and_disabled_preserve_body_and_runtime_state() {
    let src = r#"
widget Demo {
    msg { Click }
    model {
        var is_off bool = true
        var clicks int = 0
    }
    view {
        col {
            button (title: "Save tip", disabled: .is_off, onclick: .Click) {
                text "Save"
            }
        }
    }
    on {
        .Click -> {
            .clicks = .clicks + 1
        }
    }
}
"#;
    let code = emit_rust(src);
    assert!(code.contains(".title(\"Save tip\".to_string())"), "missing .title:\n{code}");
    assert!(code.contains(".disabled(self.is_off)"), "missing .disabled:\n{code}");
    assert!(code.contains("Save"), "visible button body lost:\n{code}");

    #[derive(Clone, Debug, PartialEq)]
    enum Msg {
        Click,
    }
    let disabled_btn = View::button("Save")
        .title("Save tip")
        .disabled(true)
        .on_click(|_| Msg::Click)
        .build();
    match disabled_btn {
        View::Button {
            label, disabled, ..
        } => {
            assert_eq!(label, "Save\u{EE03}Save tip");
            assert!(disabled);
        }
        other => panic!("expected View::Button, got {other:?}"),
    }

    let enabled_btn = View::button("Save")
        .title("Save tip")
        .disabled(false)
        .on_click(|_| Msg::Click)
        .build();
    match enabled_btn {
        View::Button {
            label, disabled, ..
        } => {
            assert_eq!(label, "Save\u{EE03}Save tip");
            assert!(!disabled);
        }
        other => panic!("expected View::Button, got {other:?}"),
    }
}

#[test]
fn v01_select_value_checkbox_input_and_div_text_lowering() {
    let src = r#"
widget FormDemo {
    msg { Pick(str), Toggle }
    model {
        var choice str = "B"
        var body str = "hello body"
        var flag bool = true
    }
    view {
        col {
            select (value: .choice, onchange: .Pick) {
                option (value: "A", text: "Alpha") {}
                option (value: "B", text: "Beta") {}
            }
            input ("type": "checkbox", checked: .flag) {
                onclick: .Toggle
            }
            div (style: "skill-body", text: .body) {}
        }
    }
    on {
        .Pick(v) -> { .choice = v }
        .Toggle -> { .flag = !.flag }
    }
}
"#;
    let code = emit_rust(src);
    assert!(
        code.contains("View::select(vec![\"A\".to_string(), \"B\".to_string()])"),
        "missing collected options:\n{code}"
    );
    assert!(
        code.contains(".selected_value(format!(\"{}\", self.choice))"),
        "missing .selected_value:\n{code}"
    );
    assert!(
        code.contains("View::Checkbox {"),
        "input type=checkbox did not lower to View::Checkbox:\n{code}"
    );
    assert!(
        code.contains("is_checked: self.flag"),
        "checkbox checked: .flag emitted wrong expr:\n{code}"
    );
    assert!(
        code.contains("View::text(format!(\"{}\", self.body))"),
        "div text prop did not lower to text child:\n{code}"
    );
    let view_fn = code
        .split("fn view(&self)")
        .nth(1)
        .and_then(|s| s.split("fn state_snapshot").next())
        .unwrap_or("");
    assert_eq!(
        view_fn.matches("self.body").count(),
        1,
        "div text prop must appear exactly once in generated view():\n{view_fn}"
    );
    assert!(
        !code.contains("compile_error!"),
        "unexpected compile_error! in valid form:\n{code}"
    );

    #[derive(Clone, Debug, PartialEq)]
    enum Msg {
        ToggleRow(usize),
    }
    let sel_b: View<Msg> = View::select(vec!["A".to_string(), "B".to_string()]).selected_value("B");
    let sel_a: View<Msg> = View::select(vec!["A".to_string(), "B".to_string()]).selected_value("A");
    let sel_z: View<Msg> = View::select(vec!["A".to_string(), "B".to_string()]).selected_value("Z");
    assert!(matches!(sel_b, View::Select { selected_index: Some(1), .. }));
    assert!(matches!(sel_a, View::Select { selected_index: Some(0), .. }));
    assert!(matches!(sel_z, View::Select { selected_index: None, .. }));

    // Two-row checkbox independence check: toggling row 2 leaves row 1 unchanged.
    let mut rows = [false, false];
    let cb2 = View::checkbox(rows[1], "Row 2").on_toggle(Msg::ToggleRow(1));
    if let View::Checkbox {
        on_toggle: Some(Msg::ToggleRow(idx)),
        ..
    } = cb2
    {
        rows[idx] = !rows[idx];
    } else {
        panic!("expected Checkbox with ToggleRow");
    }
    assert_eq!(rows, [false, true]);
}

#[test]
fn v01_and_v02_negative_controls_keep_plan027_rejections() {
    let cases = [
        (
            "bare col text",
            r#"widget W { model { var x int = 0 } view { col (text: "bad") {} } }"#,
            "prop `text` not in the recognized vocabulary on <col>",
        ),
        (
            "mystery button prop",
            r#"widget W { msg { Go } model { var x int = 0 } view { button (mystery: "x", onclick: .Go) { text "ok" } } on { .Go -> {} } }"#,
            "prop `mystery` not in the recognized vocabulary on <button>",
        ),
        (
            "non-checkbox input checked",
            r#"widget W { model { var f bool = true } view { input ("type": "text", checked: .f) {} } }"#,
            "prop `checked` not in the recognized vocabulary on <input>",
        ),
        (
            "unknown event onfrobnicate",
            r#"widget W { msg { Go } model { var x int = 0 } view { col (onfrobnicate: .Go) {} } on { .Go -> {} } }"#,
            "event `onfrobnicate` not in the recognized vocabulary on <col>",
        ),
        (
            "illegal onkeydown key name",
            r#"widget W { msg { Go } model { var x int = 0 } view { col (onkeydown.frobnicate: .Go) {} } on { .Go -> {} } }"#,
            "event `onkeydown.frobnicate` not in the recognized vocabulary on <col>",
        ),
    ];
    for (name, src, expected) in cases {
        let code = emit_rust(src);
        assert!(
            code.contains("std::compile_error!") && code.contains(expected),
            "case `{name}` did not retain PLAN-027 rejection `{expected}`:\n{code}"
        );
    }
}

#[test]
fn v02_col_eight_navigation_keys_and_modifier_distinction() {
    let src = r#"
widget ListNav {
    msg { NavUp, NavDown, NavHome, NavEnd, NavPgUp, NavPgDn, NavSelUp, NavSelDown }
    model { var i int = 0 }
    view {
        col (
            onkeydown.up: .NavUp,
            onkeydown.down: .NavDown,
            onkeydown.home: .NavHome,
            onkeydown.end: .NavEnd,
            onkeydown.pageup: .NavPgUp,
            onkeydown.pagedown: .NavPgDn,
            onkeydown.shift.up: .NavSelUp,
            onkeydown.shift.down: .NavSelDown
        ) {
            text "rows"
        }
    }
    on {
        .NavUp -> {}
        .NavDown -> {}
        .NavHome -> {}
        .NavEnd -> {}
        .NavPgUp -> {}
        .NavPgDn -> {}
        .NavSelUp -> {}
        .NavSelDown -> {}
    }
}
"#;
    let code = emit_rust(src);
    assert!(code.contains("View::FocusTarget {"), "missing FocusTarget wrapper:\n{code}");
    for expected in [
        "(\"up\".to_string(), ListNavMsg::NavUp)",
        "(\"down\".to_string(), ListNavMsg::NavDown)",
        "(\"home\".to_string(), ListNavMsg::NavHome)",
        "(\"end\".to_string(), ListNavMsg::NavEnd)",
        "(\"pageup\".to_string(), ListNavMsg::NavPgUp)",
        "(\"pagedown\".to_string(), ListNavMsg::NavPgDn)",
        "(\"shift.up\".to_string(), ListNavMsg::NavSelUp)",
        "(\"shift.down\".to_string(), ListNavMsg::NavSelDown)",
    ] {
        assert!(code.contains(expected), "missing key binding `{expected}`:\n{code}");
    }
    assert!(!code.contains("compile_error!"), "unexpected compile_error!:\n{code}");
}

#[test]
fn v02_terminal_shortcuts_remain_intact() {
    let src = r#"
widget TermHost {
    msg { Shortcut(int) }
    model {
        var lines List<str> = []
        var slotkey str = "t1"
    }
    view {
        terminal {
            key: .slotkey,
            cols: 80,
            rows: 24,
            lines: .lines,
            onkeydown.ctrl.shift.t: .Shortcut(1),
            onkeydown.ctrl.shift.e: .Shortcut(2)
        }
    }
    on {
        .Shortcut(code) -> {}
    }
}
"#;
    let code = emit_rust(src);
    assert!(code.contains("View::Terminal {"), "missing View::Terminal:\n{code}");
    assert!(code.contains("\"ctrl.shift.t\".to_string()"), "missing terminal shortcut t:\n{code}");
    assert!(code.contains("\"ctrl.shift.e\".to_string()"), "missing terminal shortcut e:\n{code}");
    assert!(!code.contains("compile_error!"), "unexpected compile_error! in terminal:\n{code}");
}
