use auto_host_runtime::session::CompilerSession;
use auto_ui_compiler::aura::extract::extract_widget_from_decl;
use auto_ui_compiler::aura::AuraWidget;
use auto_ui_compiler::ui_gen::RustGenerator;
use auto_ui_dialect::{UiCode, UiDialect, UiParser, UiStmt};

fn fixture(handler: &str) -> (RustGenerator, AuraWidget) {
    let source = r#"
store Notes {
    msg { Toggle }
    model { var enabled bool = true }
    on { .Toggle -> { .enabled = false } }
}
widget Child { view { text "child" } }
widget App {
    msg { Toggle }
    view { Child {} }
    on {
        // INIT
        .Toggle -> { store.Toggle() }
    }
}
"#
    .replace("// INIT", handler);
    parse_fixture(&source)
}

fn parse_fixture(source: &str) -> (RustGenerator, AuraWidget) {
    RustGenerator::clear_project_caches();
    let session = CompilerSession::ui().with_backend("rust");
    let mut parser = UiParser::from(source).with_session(session);
    let ast = UiCode(parser.parse_domain(&UiDialect).expect("parse"));
    let mut gen = RustGenerator::new();
    let mut app = None;
    for stmt in ast.domain_stmts() {
        match stmt {
            UiStmt::StoreDecl(d) => {
                gen.prime_store_field_types(d);
                gen.register_store("store", d.name.as_str());
            }
            UiStmt::WidgetDecl(d) if d.name.as_str() == "App" => {
                gen.register_ac_child(d);
                app = Some(extract_widget_from_decl(d).expect("extract"));
            }
            UiStmt::WidgetDecl(d) => gen.register_ac_child(d),
            _ => {}
        }
    }
    (gen, app.expect("app"))
}

#[test]
fn static_routes_activate_the_destination_only_and_consume_ac_navigation() {
    let (mut gen, app) = parse_fixture(r#"
store Notes {
    msg { Toggle }
    model { var enabled bool = true }
    on { .Toggle -> { .enabled = false } }
}
widget home { view { text "home" } }
widget detail {
    model { var ready bool = false }
    view { text "detail" }
    on { .Init -> { .ready = true } }
}
widget App {
    routes {
        "/" -> use home
        "/detail/:id" -> use detail
    }
    view { outlet }
}
"#);
    let face = gen.ac_surface(&app).unwrap();
    assert!(face["prelude"].as_str().unwrap().contains("fn __route_match"));
    let root = gen.ac_linked_root(&app).unwrap();
    let code = root["rust"].as_str().unwrap();
    assert!(code.contains("home(homeMsg)"));
    assert!(code.contains("detail(detailMsg)"));
    assert!(code.contains("AppMsg::__Navigate(__p) =>"));
    assert!(code.contains("fn __ac_navigation("));
    assert!(code.contains("self.__route_history.pop()"));
    assert!(code.contains("self.detail.__init_after_sync();"));
    assert!(code.contains("self.detail.__route_params = self.__route_params.clone();"));
    assert!(code.contains("detail: detail::__new_uninit()"));
    assert!(!code.contains("detail::default()"));
    assert!(!code.contains("self.detail = detail::new("));
    assert!(code.contains("if self.__route.is_empty()"));
}

#[test]
fn static_route_props_use_named_text_and_declared_defaults_before_page_setup() {
    let source = r#"
store Notes { model { var ready bool = true } }
widget detail(label: str = "shown", id: str) {
    model { var seen str = "" }
    setup { .seen = .id }
    watch { .id.immediate -> { .seen = .id } }
    view { text .id }
}
widget App {
    routes { "/detail/:id" -> use detail }
    view { outlet }
}
"#;
    let (mut gen, app) = parse_fixture(source);
    let root = gen.ac_linked_root(&app).unwrap();
    let code = root["rust"].as_str().unwrap();
    assert!(code.contains("detail: detail::__new_uninit(Default::default(), Default::default())"));
    let mount = code.find("self.detail = detail::__new_uninit(\"shown\".to_string(), self.__route_params.get(\"id\")").unwrap();
    assert!(mount < code.find("self.detail.__init_after_sync()").unwrap());
    assert!(code.contains("self.detail.__refresh_props(self.detail.label.clone(), self.detail.id.clone())"));
    for (invalid, why) in [
        (source.replace("/:id", "/:slug"), "missing path segment"),
        (source.replace("id: str", "id: int"), "text prop"),
        (source.replace("/:id", "/:id/:id"), "ambiguous repeated segment"),
    ] {
        let (mut gen, app) = parse_fixture(&invalid);
        let error = gen.ac_linked_root(&app).unwrap_err();
        assert!(error.contains("detail prop id") && error.contains(why), "{error}");
    }
}

#[test]
fn linked_setup_owns_one_checked_init_even_without_an_authored_handler() {
    for init in ["", ".Init -> { .count = .count + 1 }"] {
        let source = r#"
store Notes { model { var ready bool = true } }
widget App {
    model {
        var count int = 0
        var copy int = 0
    }
    setup {
        let seed = 6
        .count = seed + 1
    }
    on {
        // INIT
        .Raise -> { .count = .count + 1 }
    }
    watch {
        .count.immediate -> { .copy = .count + 2 }
    }
    view { text "watch" }
}
"#.replace("// INIT", init);
        let (mut gen, app) = parse_fixture(&source);
        let root = gen.ac_linked_root(&app).unwrap();
        let events = root["events"].as_array().unwrap();
        assert_eq!(events.iter().filter(|e| **e == "Init").count(), 1);
        assert!(events.iter().any(|e| e == "AcWatch0"));
        let code = root["rust"].as_str().unwrap();
        assert!(code.contains("borrow_mut().on(\"AcWatch0\", &[])"));
        assert!(!code.contains("let seed"));
        assert!(!code.contains("self.copy ="));
        assert!(!code.contains("borrow_mut().on(\"Init\""));
    }
}

#[test]
fn native_children_observe_changed_props_after_setup() {
    let (mut gen, app) = parse_fixture(r#"
store Notes { msg { Ping } }
widget Child(value: int) {
    model { var last int = 0 }
    setup { .last = .value }
    watch { .value -> { .last = .value + 1 } }
    view { text "child" }
}
widget App {
    model { var value int = 2 }
    on { .Raise -> { .value = .value + 1 } }
    view { Child { value: .value } }
}
"#);
    let root = gen.ac_linked_root(&app).unwrap();
    let code = root["rust"].as_str().unwrap();
    assert!(code.contains("child: Child::__native_placeholder()"));
    assert!(code.contains("self.child.__refresh_props("));
    let attach = code.find("self.child.store = self.store.clone();").unwrap();
    assert!(attach < code.find("self.child.__init_after_sync();").unwrap());
}

#[test]
fn mounted_loop_children_share_view_and_update_identity_but_not_state() {
    let src = r#"
widget Meter(value: int) {
    model { var seen int = 0 }
    setup { .seen = .value }
    watch { .value.immediate -> { .seen = .value + 1 } }
    msg { Tap }
    on { .Tap -> { .seen = .seen + 10 } }
    view { button "tap" { onclick: .Tap } }
}
widget App {
    model { var rows []int = [1, 2] }
    msg { Reverse }
    on { .Reverse -> { .rows = [2, 1] } }
    view {
        col {
            for n in .rows {
                Meter { key: n, value: n }
                Meter { value: n }
            }
        }
    }
}
"#;
    let (mut gen, app) = parse_fixture(src);
    let native = gen.generate_rust(&app).unwrap();
    let linked = gen.ac_linked_root(&app).unwrap();
    for code in [&native[..], linked["rust"].as_str().unwrap()] {
        assert!(code.contains("__rows_meter: std::collections::BTreeMap"));
        assert!(code.contains("__rows_meter__2: std::collections::BTreeMap"));
        assert!(code.contains("Meter(Vec<String>, u64, MeterMsg)"));
        assert!(code.contains("let __key = vec![format!(\"{}\", n)];"));
        assert!(code.contains("let __key = vec![__row_idx_0.to_string()];"));
        assert_eq!(code.matches("__previous.remove(&__key)").count(), 2);
        assert_eq!(code.matches("__child.__init_after_sync();").count(), 2);
        assert_eq!(code.matches("__child.__refresh_props(__p0);").count(), 2);
        assert_eq!(code.matches("if *__stamp != __msg_gen { return; }").count(), 2);
        assert!(!code.contains("Meter::default()"));
        assert!(!code.contains("Meter::new("));
        let view = code.split_once("fn view(&self)").unwrap().1.split_once("\n    }").unwrap().0;
        assert!(!view.contains("__init_after_sync"));
        assert!(!view.contains("__refresh_props"));
    }
}

#[test]
fn nested_row_lifetimes_follow_their_iteration_scope_and_condition() {
    let (mut gen, app) = parse_fixture(r#"
widget Cell(value: int) {
    model { var seen int = 0 }
    setup { .seen = .value }
    view { text "cell" }
}
widget App {
    model { var rows []int = [1, 2] }
    msg { Clear }
    on { .Clear -> { .rows = [] } }
    view {
        col { for group in .rows { for n in .rows {
            if n > 1 { Cell { key: n, value: n } }
        } } }
    }
}
"#);
    let linked = gen.ac_linked_root(&app).unwrap();
    let code = linked["rust"].as_str().unwrap();
    assert_eq!(code.matches("vec![__row_idx_0.to_string(), format!(\"{}\", n)]").count(), 2);
    assert_eq!(code.matches("let n = *n;").count(), 2);
    assert_eq!(code.matches("n > 1").count(), 2);
    assert!(code.contains("__rows_cell.get_mut(&__key)"));
}

#[test]
fn invalid_watch_sources_and_vue_refs_are_refused() {
    let (mut gen, mut app) = parse_fixture(r#"
store Notes { msg { Ping } }
widget App {
    model { var count int = 1 }
    setup { let initial = 2 }
    watch { .count -> { .count = 3 } }
    view { text "test" }
}
"#);
    app.watchers[0].sources = vec!["missing".into()];
    assert!(gen.ac_linked_root(&app).unwrap_err().contains("missing"));
    app.setup.as_mut().unwrap().ref_annotations.push(("session".into(), vec!["ready".into()]));
    assert!(gen.ac_linked_root(&app).unwrap_err().contains("vue-render"));
}

#[test]
fn keyed_editor_notifications_resolve_empty_markers_only() {
    let (mut gen, app) = parse_fixture(
        r#"
store Notes {
    msg { Set(str) }
    model { var id str = "current" }
    on { .Set(s) -> { .id = s } }
}
widget App {
    msg { Changed(str), Explicit(str) }
    model { var body str = "" }
    view {
        code_editor (key: .store.id) {
            content: .body
            oninput: .Changed
        }
    }
    on {
        .Changed(s) -> { .body = s }
        .Explicit(s) -> { store.Set(s) }
    }
}
"#,
    );
    let root = gen.ac_linked_root(&app).unwrap();
    let rust = root["rust"].as_str().unwrap();
    let arm = |msg: &str| rust.lines().find(|line| line.contains(msg)).unwrap();
    let edit = arm("AppMsg::Changed(arg0) =>");
    assert!(edit.contains("if arg0.is_empty()"), "{edit}");
    assert!(
        edit.contains("code_editor_text(&(self.store.id))"),
        "{edit}"
    );
    assert!(edit.contains("else { arg0 }"), "{edit}");
    assert!(arm("AppMsg::Explicit(arg0) =>").contains("serde_json::json!(arg0)"));
}

#[test]
fn no_init_projects_once_before_child_setup_without_fabricating_an_event() {
    let (mut gen, app) = fixture("");
    let root = gen.ac_linked_root(&app).unwrap();
    assert_eq!(root["events"], serde_json::json!(["Toggle"]));
    let code = root["rust"].as_str().unwrap();
    assert!(!code.contains("::Init"));
    let init = code
        .split_once("fn __init_after_sync(&mut self) {")
        .unwrap()
        .1
        .split_once("\n    }")
        .unwrap()
        .0;
    assert_eq!(init.matches("self.__ac_sync();").count(), 1);
    assert!(init.find("self.__ac_sync();").unwrap() < init.find("Child::new(").unwrap());
    assert!(!gen.generate_rust(&app).unwrap().contains("__ac_sync"));
    RustGenerator::clear_store_names();
    assert!(gen.ac_linked_root(&app).unwrap_err().contains("Store"));
}

#[test]
fn local_models_do_not_implicitly_bind_store_calls() {
    let (mut gen, app) = parse_fixture(r#"
widget App {
    model { var count int = 0 }
    msg { Step }
    on { .Step -> { .count = .count + 1 } }
    view { text "store.Toggle()" }
}
"#);
    let root = gen.ac_linked_root(&app).unwrap();
    assert!(root["store"].is_null());
    assert_eq!(root["events"], serde_json::json!(["Step"]));
    for extra in [
        "setup { store.Toggle() }",
        "on { .Init -> { store.Toggle() } }",
        "watch { .count -> { store.Toggle() } }",
    ] {
        let (mut gen, app) = parse_fixture(&format!(
            "widget App {{
 model {{ var count int = 0 }}
 {extra}
 view {{ text \"test\" }}
}}"
        ));
        let err = gen.ac_linked_root(&app).unwrap_err();
        assert!(err.contains("needs a Store for store.Toggle"), "{err}");
    }
}

#[test]
fn explicit_init_remains_a_required_event_and_dispatches_once() {
    let (mut gen, app) = fixture(".Init -> { store.Toggle() }");
    let root = gen.ac_linked_root(&app).unwrap();
    assert_eq!(root["events"], serde_json::json!(["Init", "Toggle"]));
    let code = root["rust"].as_str().unwrap();
    let constructor = code.split_once("impl Component for App").unwrap().0;
    assert_eq!(constructor.matches("self.on(AppMsg::Init);").count(), 1);
    assert!(!constructor.contains("self.__ac_sync();"));
    assert_eq!(code.matches("self.__ac_sync();").count(), 2);
    assert!(!code.contains(".on(\"Init\","));
}

#[test]
fn a_misclassified_init_cannot_use_the_no_init_path() {
    let (mut gen, mut app) = fixture(".Init -> { store.Toggle() }");
    let init = app.lifecycle.remove(0);
    app.handlers.insert(".Init".into(), init.payload);
    assert!(gen.ac_linked_root(&app).unwrap_err().contains("Init"));
}

#[test]
fn static_init_api_uses_the_linked_event_instead_of_a_second_boot_task() {
    let (mut gen, mut app) = parse_fixture(
        r#"
store Notes { model { var active bool = false } }
widget App {
    model { var rows List = [] }
    view { text "loading" }
    on { .Init -> { .rows = list_notes() } }
}
"#,
    );
    app.api_imports = vec!["list_notes".to_owned()];
    assert!(gen.generate_rust(&app).unwrap().contains("__InitLoaded"));
    let root = gen.ac_linked_root(&app).unwrap();
    assert_eq!(root["events"], serde_json::json!(["Init"]));
    let code = root["rust"].as_str().unwrap();
    assert!(code.contains("self.on(AppMsg::Init);"));
    assert_eq!(code.matches("self.__ac_sync();").count(), 1);
    assert!(!code.contains("__InitLoaded"));
    assert!(!code.contains("list_notes("));
}

#[test]
fn no_init_actions_register_once_after_projection_and_keep_declared_events() {
    let (mut gen, app) = parse_fixture(
        r#"
store Notes {
    model { var active bool = false }
    msg { Select }
    on { .Select -> { .active = true } }
}
widget App {
    msg { Select }
    actions {
        action (id: "note.select", handler: .Select, title: "Select", shortcut: "Ctrl+K")
    }
    view { text "notes" }
    on { .Select -> { store.Select() } }
}
"#,
    );
    let root = gen.ac_linked_root(&app).unwrap();
    assert_eq!(root["events"], serde_json::json!(["Select"]));
    let code = root["rust"].as_str().unwrap();
    assert_eq!(code.matches("set_dsl_action_config_from_block").count(), 1);
    assert!(code.find("self.__ac_sync();").unwrap() < code.find("note.select").unwrap());
    assert!(!code.contains("AppMsg::Init"));
    let store = gen.ac_store_root(&app, false).unwrap();
    assert!(store["rust"].as_str().unwrap().contains("note.select"));
}
