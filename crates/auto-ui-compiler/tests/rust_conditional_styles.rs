use auto_host_runtime::session::CompilerSession;
use auto_ui_compiler::aura::extract::extract_widget_from_decl;
use auto_ui_compiler::design_tokens::recipe::load_and_validate_style_recipes;
use auto_ui_compiler::ui_gen::{BackendGenerator, RustGenerator};
use auto_ui_dialect::{UiCode, UiDialect, UiParser, UiStmt};

fn generate(src: &str) -> String {
    generate_with(src, RustGenerator::new())
}

fn generate_with(src: &str, mut generator: RustGenerator) -> String {
    let session = CompilerSession::ui().with_backend("rust");
    let mut parser = UiParser::from(src).with_session(session);
    let ast = UiCode(parser.parse_domain(&UiDialect).expect("parse"));
    load_and_validate_style_recipes(&ast).expect("register styles");
    let declaration = ast
        .domain_stmts()
        .find_map(|stmt| match stmt {
            UiStmt::WidgetDecl(widget) => Some(widget),
            _ => None,
        })
        .expect("widget");
    let widget = extract_widget_from_decl(declaration).expect("extract");
    generator.generate(&widget).expect("emit")
}

#[test]
fn loop_child_assignments_are_sorted_independently_of_field_registration() {
    let mut generator = RustGenerator::new();
    generator.register_component_state(
        "Leaf",
        vec![
            ("zeta".into(), "String".into()),
            ("alpha".into(), "String".into()),
        ],
    );
    let code = generate_with(
        r#"
widget Container {
    model { var rows List = [1] }
    view { col { for row in .rows { Leaf {} } } }
}
"#,
        generator,
    );
    let view = code.split("fn view(&self)").nth(1).expect("view");
    let first = view
        .find("__leaf.alpha = self.alpha.clone()")
        .expect("first child field");
    let last = view
        .find("__leaf.zeta = self.zeta.clone()")
        .expect("last child field");
    assert!(first < last, "{view}");
}

#[test]
fn native_loop_styles_preserve_ordered_else_if_arms() {
    let src = r#"
style active = "bg-primary"
style dim = "bg-muted"
style idle = "bg-panel"

widget ListDemo {
    model { var rows List = [{ label: "row", selected: false, outside: true, highlighted: true, level: 2 }] }
    view {
        col {
            for row in .rows {
                col {
                    style: if row.selected { active } else if row.outside { dim } else { idle }
                    button row.label {
                        style: if row.selected {
                            "text-primary"
                        } else if row.outside {
                            "text-muted"
                        } else if row.level == 2 {
                            "text-warning"
                        } else {
                            "text-normal"
                        }
                    }
                    text row.label {
                        style: if row.highlighted {
                            "font-bold"
                        } else if row.outside {
                            "opacity-30"
                        } else {
                            "opacity-100"
                        }
                    }
                }
            }
        }
    }
}
"#;
    let code = generate(src);
    assert!(!code.contains(r#"row["level"].as_str()"#), "{code}");
    // Scope each assertion to a single style. A later element may test the
    // same flag, so finding the flag anywhere in the widget isn't sufficient.
    for (first, expected) in [
        (
            "bg-primary",
            &[
                "selected",
                "bg-primary",
                "else if",
                "outside",
                "bg-muted",
                "else {",
                "bg-panel",
            ][..],
        ),
        (
            "text-primary",
            &[
                "selected",
                "text-primary",
                "else if",
                "outside",
                "text-muted",
                "else if",
                "level",
                "== 2",
                "text-warning",
                "else {",
                "text-normal",
            ][..],
        ),
        (
            "font-bold",
            &[
                "highlighted",
                "font-bold",
                "else if",
                "outside",
                "opacity-30",
                "else {",
                "opacity-100",
            ][..],
        ),
    ] {
        let start = code
            .find(first)
            .unwrap_or_else(|| panic!("missing {first} in {code}"));
        let line = code[..start].rfind("if ").expect("style condition");
        let mut remaining = code[line..].split(".as_str()").next().unwrap();
        for token in expected {
            remaining = remaining
                .split_once(token)
                .unwrap_or_else(|| {
                    panic!("missing {token} in {first} branch sequence: {remaining}")
                })
                .1;
        }
    }
}

#[test]
fn computed_record_fields_in_event_payloads_call_the_getter() {
    let code = generate(
        r#"
widget Choice {
    model { var label str = "" }
    computed { summary => { name: .label, score: 10 } }
    msg { Pick(str, int) }
    view {
        button "Pick" { onclick: .Pick(.summary.name, .summary.score) }
    }
    on { .Pick(name, score) -> { .label = name } }
}
"#,
    );
    assert!(code.contains("self.summary().name"), "{code}");
    assert!(code.contains("self.summary().score"), "{code}");
}

#[test]
fn successive_handlers_keep_list_element_types_local() {
    let code = generate(
        r#"
widget Labels {
    model {
        var count int = 0
        var label str = ""
    }
    msg { Count, Label }
    view { text .label }
    on {
        .Count -> {
            let table List<int> = [1, 2]
            .count = table[0]
        }
        .Label -> {
            let table List<str> = ["a", "b"]
            .label = table[0]
        }
    }
}
"#,
    );
    let text = code.split("LabelsMsg::Label =>").nth(1).expect("Label arm");
    assert!(text.contains("__at_idx(&(table)"), "{text}");
    assert!(!text.contains("as i64) as i32"), "{text}");
}

#[test]
fn explicit_string_conversion_reads_json_members_before_scalar_projection() {
    let code = generate(
        r#"
widget Session {
    model {
        var tabs List = []
        var output str = ""
        var path str = ""
        var serial int = 0
    }
    msg { Save(int) }
    view { text .output }
    on {
        .Save(i) -> {
            .output = "{\"cline\":" + .tabs[i].cline.str() + ",\"ccol\":" + .tabs[i].ccol.str() + ",\"loaded\":" + .tabs[i].loaded.to_str() + "}"
            .path = .tabs[i].path.str()
            .path = .path + .serial.str()
        }
    }
}
"#,
    );
    let arm = code
        .split("SessionMsg::Save(i) =>")
        .nth(1)
        .expect("Save arm");
    for name in ["cline", "ccol", "loaded", "path"] {
        let raw = format!(r#"__at_str(&(__at_idx(&(self.tabs), (i) as i64)["{name}"]))"#);
        assert!(arm.contains(&raw), "expected {raw} in {arm}");
    }
    assert!(arm.contains("(self.serial).to_string()"), "{arm}");
    assert!(!arm.contains(".as_str().unwrap_or_default()"), "{arm}");
}

#[test]
fn loop_class_ids_convert_dynamic_numbers_without_losing_the_suffix() {
    let src = r#"
fn graph_depth_items() List {
    return [{ id: 1, label: "1 跳" }, { id: 2, label: "2 跳" }]
}
widget Graph {
    computed { depth_rows => graph_depth_items() }
    view {
        row {
            for d in .depth_rows {
                button (text: d.label, class: "jade-graph-hop-" + d.id.str()) {}
            }
        }
    }
}
"#;
    let mut generator = RustGenerator::new();
    generator.register_bare_fn_sigs_from_source(src, true);
    let code = generate_with(src, generator);
    assert!(code.contains(r#"__at_str(&(d["id"]))"#), "{code}");
    assert!(code.contains("jade-graph-hop-"), "{code}");
}
