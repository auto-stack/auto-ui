//! Add as a test module to the generated desktop main.rs and compile the
//! resulting test target with --cfg ac_sync_metrics and its AC link response.
use super::*;

#[test]
fn native_sync_history_clone_and_reopen() -> Result<(), Box<dyn std::error::Error>> {
    let state = tempfile::tempdir()?;
    let path = state.path().join("state.json");
    std::env::set_var("AUTO_VM_STORAGE_FILE", &path);
    install_generated_ui_host();
    NativeThemeCarrier::with_package(App::__new_uninit(), &__EMBEDDED_THEME_PKG)?;
    theme::set_theme_tree(theme::lookup_theme_tree("Auto").ok_or("missing theme")?);
    let counts = |app: &App| {
        let host = app.ac.as_ref().unwrap().lock().unwrap();
        (
            host.sync_events,
            host.sync_reads,
            host.module.storage_reads.get(),
            host.sync_writes,
        )
    };
    let mut app = App::new();
    assert_eq!(counts(&app), (1, 53, 0, 0));
    assert!(AcHost::open().is_err(), "must not share the static image");
    let mut other = app.clone();
    app.on(AppMsg::Key2);
    app.on(AppMsg::Key3);
    assert_eq!(app.display_core(), "23");
    assert!(counts(&app).1 < 53 * 2);
    assert_eq!(counts(&app).2, 0);
    assert!(!path.exists());
    // 'other' still has display "0". Clear leaves it equal to its local
    // copy, but the shared cache has "23". Both copies must resynchronize.
    other.on(AppMsg::Clear);
    assert_eq!(other.display_core(), "0");
    assert_eq!(other.expr, "");
    app.on(AppMsg::Key2);
    assert_eq!(app.display_core(), "2");
    drop(other);
    app.on(AppMsg::KeySub);
    app.on(AppMsg::Key3);
    app.on(AppMsg::Equals);
    assert_eq!(app.display_core(), "-1");
    assert!(app.hist_data.contains("2-3"));
    assert_eq!(counts(&app).3, 1);
    app.on(AppMsg::ModeProg);
    assert!(app.dispatch_named("PExprChanged", Some("128/3")));
    app.on(AppMsg::PExprEval);
    assert_eq!(app.pdec(), "42");
    assert!(app.perr.is_empty());
    assert_eq!(counts(&app).3, 2);
    drop(app);

    let restored = App::new();
    assert_eq!(restored.mode, "programmer");
    assert!(restored.hist_data.contains("2-3"));
    assert_eq!(restored.display, "0");
    drop(restored);

    // Deleting persisted keys in between opens must clear their entries in
    // the still-linked runtime, even when no OS process was restarted.
    std::fs::write(&path, br#"{"unrelated":"preserved"}"#)?;
    let mut blank = App::new();
    assert_eq!(blank.mode, "basic");
    assert_eq!(blank.hist_data, "");
    blank.on(AppMsg::ModeSci);
    assert_eq!(read_state(&path)?["unrelated"], "preserved");
    drop(blank);
    std::fs::write(&path, b"{")?;
    assert!(AcHost::open().is_err(), "malformed storage must be reported");
    assert_eq!(std::fs::read(&path)?, b"{");
    Ok(())
}
