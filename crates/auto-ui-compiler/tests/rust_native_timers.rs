//! Shared Rust and AC root subscription regressions.
use auto_host_runtime::session::CompilerSession;
use auto_ui_compiler::aura::extract::extract_widget_from_decl;
use auto_ui_compiler::aura::AuraWidget;
use auto_ui_compiler::ui_gen::RustGenerator;
use auto_ui_dialect::{UiCode, UiDialect, UiParser, UiStmt};

fn fixture(src: &str) -> (RustGenerator, AuraWidget) {
    RustGenerator::clear_project_caches();
    let session = CompilerSession::ui().with_backend("rust");
    let mut parser = UiParser::from(src).with_session(session);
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
                app = Some(extract_widget_from_decl(d).expect("extract"));
            }
            UiStmt::WidgetDecl(d) => gen.register_ac_child(d),
            _ => {}
        }
    }
    (gen, app.expect("app"))
}

const MULTI: &str = r#"
store Notes {
    model { var connected bool = false }
    msg { Start }
    on { .Start -> { .connected = true } }
}
widget App {
    model { var ready bool = false
            var count int = 0 }
    msg { Start, Poll }
    timer {
        Start (every_ms: 80, when: .ready)
        Poll (every_ms: 120, when: .store.connected)
    }
    view { text "timers" }
    on {
        .Init -> { store.Start() }
        .Start -> { store.Start() }
        .Poll -> { store.Start() }
    }
}
"#;

fn pulse(src: &str) -> &str {
    src.split_once("AppMsg::__DesktopPulse => {")
        .unwrap()
        .1
        .split_once("\n            }")
        .unwrap()
        .0
}

#[test]
fn ac_and_rust_schedule_the_same_guarded_messages() {
    let (mut gen, app) = fixture(MULTI);
    let rust = gen.generate_rust(&app).unwrap();
    let linked = gen.ac_linked_root(&app).unwrap();
    let store = gen.ac_store_root(&app, false).unwrap();
    for code in [
        rust.as_str(),
        linked["rust"].as_str().unwrap(),
        store["rust"].as_str().unwrap(),
    ] {
        assert!(code.contains("fn tick_interval_ms(&self) -> Option<u32> { Some(40) }"));
        assert!(code.contains("Some(AppMsg::__DesktopPulse)"));
        assert!(code.contains("__elapsed_ms: [0; 2]"));
        let body = pulse(code);
        assert!(body.contains("self.__elapsed_ms[0] -= 80;"));
        assert!(body.contains("self.__elapsed_ms[1] -= 120;"));
        assert!(body.contains("if self.ready { self.on(AppMsg::Start); }"));
        assert!(body.contains("if self.store.connected { self.on(AppMsg::Poll); }"));
        assert_eq!(body, pulse(&rust));
    }
    assert!(linked["rust"]
        .as_str()
        .unwrap()
        .contains(".__ac_dispatch(\"Poll\", &[])"));
}

#[test]
fn desktop_mailbox_and_timers_share_one_clock() {
    let src = MULTI
        .replace(
            "widget App",
            "widget FileDialog { msg { Tick } view { text \"child\" } }\nwidget App",
        )
        .replace("text \"timers\"", "FileDialog {}");
    let (mut gen, app) = fixture(&src);
    let rust = gen.generate_rust(&app).unwrap();
    let linked = gen.ac_linked_root(&app).unwrap();
    for code in [rust.as_str(), linked["rust"].as_str().unwrap()] {
        assert_eq!(code.matches("fn tick_interval_ms(").count(), 1);
        assert!(code.contains("fn tick_interval_ms(&self) -> Option<u32> { Some(50) }"));
        assert_eq!(pulse(code).matches("+= 50;").count(), 2);
        assert_eq!(pulse(code).matches(".tick_msg()").count(), 1);
    }
}

#[test]
fn unsupported_or_non_boolean_guards_do_not_reach_rust() {
    for when in [
        ".missing",
        ".count",
        ".store.missing",
        "other.connected",
        "\".ready || true\"",
    ] {
        let (mut gen, app) = fixture(&MULTI.replace(".ready)", &format!("{when})")));
        assert!(gen
            .generate_rust(&app)
            .unwrap_err()
            .to_string()
            .contains("timer when"));
        assert!(gen.ac_linked_root(&app).unwrap_err().contains("timer when"));
        assert!(gen
            .ac_store_root(&app, true)
            .unwrap_err()
            .contains("timer when"));
    }
}

#[test]
fn unguarded_single_timer_stays_direct_and_a_guard_is_not_ignored() {
    let src = r#"widget App {
        model { var ready bool = true }
        msg { Beat }
        timer { Beat (every_ms: 80) }
        view { text "app" }
        on { .Beat -> { .ready = false } }
    }"#;
    let (mut gen, app) = fixture(src);
    let direct = gen.generate_rust(&app).unwrap();
    assert!(direct.contains("fn tick_interval_ms(&self) -> Option<u32> { Some(80) }"));
    assert!(direct.contains("Some(AppMsg::Beat)"));
    assert!(!direct.contains("__DesktopPulse"));
    assert!(!direct.contains("__elapsed_ms"));
    let (mut gen, app) = fixture(&src.replace("80)", "80, when: .ready)"));
    assert!(pulse(&gen.generate_rust(&app).unwrap())
        .contains("if self.ready { self.on(AppMsg::Beat); }"));
}

#[test]
fn legacy_tick_keeps_its_interval_with_and_without_a_picker() {
    let src = r#"widget App {
        model { var interval int = 800 }
        msg { Tick }
        view { text "app" }
        on { .Tick -> {} }
    }"#;
    let (mut gen, app) = fixture(src);
    let direct = gen.generate_rust(&app).unwrap();
    assert!(direct.contains("fn tick_interval_ms(&self) -> Option<u32> { Some(800) }"));
    assert!(direct.contains("Some(AppMsg::Tick)"));
    let picker = src
        .replace(
            "widget App",
            "widget FileDialog { msg { Tick } view { text \"picker\" } }\nwidget App",
        )
        .replace("text \"app\"", "FileDialog {}");
    let (mut gen, app) = fixture(&picker);
    let code = gen.generate_rust(&app).unwrap();
    assert!(code.contains("fn tick_interval_ms(&self) -> Option<u32> { Some(50) }"));
    let body = pulse(&code);
    assert!(body.contains("__elapsed_ms[0] -= 800;"));
    assert!(body.contains("self.on(AppMsg::Tick);"));
    assert_eq!(body.matches(".tick_msg()").count(), 1);
}

#[test]
fn non_divisible_periods_have_bounded_cadence_and_keep_remainders() {
    let source = MULTI
        .replace("120,", "125,")
        .replace(".store.connected)", "!store.connected)");
    let (mut gen, app) = fixture(&source);
    let code = gen.generate_rust(&app).unwrap();
    assert!(code.contains("fn tick_interval_ms(&self) -> Option<u32> { Some(16) }"));
    let body = pulse(&code);
    assert!(body.contains("self.__elapsed_ms[1] -= 125;"));
    assert!(body.contains("if !self.store.connected { self.on(AppMsg::Poll); }"));
}
