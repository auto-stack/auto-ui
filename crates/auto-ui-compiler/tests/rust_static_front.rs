use auto_host_runtime::session::CompilerSession;
use auto_ui_compiler::aura::extract::extract_widget_from_decl;
use auto_ui_compiler::ui_gen::rust::{native_front, RustGenerator};
use auto_ui_dialect::{ir::Stmt, UiCode, UiDialect, UiParser, UiStmt};

fn parse(source: &str) -> UiCode {
    RustGenerator::clear_project_caches();
    let mut parser = UiParser::from(source)
        .with_session(CompilerSession::ui().with_backend("rust"));
    UiCode(parser.parse_domain(&UiDialect).expect("valid front fixture"))
}

#[test]
fn native_store_exports_only_schema_and_snapshot() {
    let code = parse(r#"
store Notes {
    msg { Set(str) }
    model { var text_value str = "" }
    on { .Set(s) -> { .text_value = s } }
}
"#);
    let mut gen = RustGenerator::new();
    let store = code.domain_stmts().find_map(|s| match s {
        UiStmt::StoreDecl(d) => Some(d), _ => None,
    }).unwrap();
    let (schema, snapshot) = gen.static_store_declaration(store).unwrap();
    assert!(schema.contains("pub enum NotesMsg {"));
    assert!(schema.contains("Set(String),"));
    assert!(schema.contains("pub text_value: String,"));
    assert!(!schema.contains("fn on("));
    assert!(!schema.contains("impl Component for"));
    assert!(snapshot.contains("fn state_snapshot(&self)"));
    assert!(snapshot.contains("self.text_value"));
}

#[test]
fn literal_record_result_keeps_its_native_field_types() {
    let source = r#"
fn summary() {
    return { ok: true, count: 2, title: "Hi" }
}
store Notes { model { var active bool = true } }
widget App {
    computed {
        banner => summary()
    }
    view { if .banner.ok { text "active" } }
}
"#;
    let ast = parse(source);
    let mut gen = RustGenerator::new();
    gen.register_store("store", "Notes");
    gen.register_bare_fn_sigs_from_source(source, true);
    let f = ast.core_stmts().find_map(|s| match s {
        Stmt::Fn(f) => Some(f), _ => None,
    }).unwrap();
    let helper = native_front::generate_module_fn_rust(&mut gen, f);
    assert!(helper.contains("fn summary() -> serde_json::Value"), "{helper}");
    let widget = ast.domain_stmts().find_map(|s| match s {
        UiStmt::WidgetDecl(d) => extract_widget_from_decl(d).ok(), _ => None,
    }).unwrap();
    let face = gen.ac_linked_root(&widget).unwrap();
    let rust = face["rust"].as_str().unwrap();
    assert!(rust.contains("fn banner(&self) -> serde_json::Value"), "{rust}");
    assert!(rust.contains("self.banner()[\"ok\"].as_bool()"), "{rust}");
    assert!(!rust.contains("self.banner().ok"));
}

#[test]
fn nested_comparisons_are_grouped_and_owned_text_can_be_reused() {
    let ast = parse(r#"
fn negative(a int, b int) bool {
    return (a < 0) != (b < 0)
}
fn duplicate(s str) str {
    let raw = s.trim()
    var label = raw
    if raw != "" { label = raw }
    return label
}
"#);
    let mut gen = RustGenerator::new();
    let helpers = ast.core_stmts().filter_map(|s| match s {
        Stmt::Fn(f) => Some(native_front::generate_module_fn_rust(&mut gen, f)),
        _ => None,
    }).collect::<String>();
    assert!(helpers.contains("(a < 0) != (b < 0)"), "{helpers}");
    assert!(helpers.contains("let mut label = raw.clone()"), "{helpers}");
}

fn native_read_view(opt_in: bool) -> (String, String) {
    let ast = parse(r#"
store Notes { model { var title str = "old" } }
widget Pane {
    model { var local str = "child" }
    computed {
        inner => .store.title + "!"
        label => .inner + "."
    }
    view {
        col {
            text .local {}
            if .store.title != "off" { text .label {} }
            text "self.store.title" {}
        }
    }
}
widget Cell(n: int) { view { text .store.title {} } }
widget App {
    model { var rows []int = [1, 2] }
    view {
        col {
            Pane {}
            Cell { n: 3 }
            for row in .rows { Cell { n: row } }
        }
    }
}
"#);
    let mut gen = RustGenerator::new();
    let mut widgets = Vec::new();
    for stmt in ast.domain_stmts() {
        match stmt {
            UiStmt::StoreDecl(d) => {
                gen.prime_store_field_types(d);
                gen.register_store("store", "Notes");
            }
            UiStmt::WidgetDecl(d) => {
                gen.register_ac_child(d);
                if opt_in && d.name.as_str() != "App" {
                    gen.register_borrowed_view(d.name.as_str(), "Notes");
                }
                widgets.push(extract_widget_from_decl(d).unwrap());
            }
            _ => {}
        }
    }
    let root = gen.ac_linked_root(widgets.last().unwrap()).unwrap();
    (root["rust"].as_str().unwrap().to_owned(), gen.generate_rust(&widgets[0]).unwrap())
}

#[test]
fn borrowed_view_projects_parent_store_for_conditions_and_computed_reads() {
    let (root, pane) = native_read_view(true);
    assert!(root.contains("self.pane.__view_with_store(&self.store)"));
    assert!(!root.contains("self.pane.clone()"));
    let body = pane.split_once("struct __NativeView<'a>").unwrap().1;
    assert!(body.contains("store: &'a Notes"));
    assert!(body.contains("pub fn inner(&self) -> String"));
    assert!(body.contains("self.inner()"));
    assert!(body.contains("if self.store.title"));
    assert!(body.contains("self.label()"));
    assert!(body.contains("self.local"));
    assert!(body.contains("\"self.store.title\""));
}

#[test]
fn loop_prop_is_owned_and_persistent_prop_refresh_keeps_its_copy() {
    let (root, _) = native_read_view(true);
    assert!(root.contains("Cell::new(row.clone()).__view_with_store(&self.store)"), "{root}");
    assert!(root.contains("__c.n = 3; __c.store = self.store.clone()"), "{root}");
    let (unregistered, pane) = native_read_view(false);
    assert!(!unregistered.contains("__view_with_store"));
    assert!(!pane.contains("__NativeView"));
    assert!(unregistered.contains("self.pane.clone()"));
}
