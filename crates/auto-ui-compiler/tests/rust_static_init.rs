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
