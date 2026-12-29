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
    let second_path = state.path().join("second.json");
    let mut second = App::open_at(&second_path)?;
    second.on(AppMsg::Key7);
    second.on(AppMsg::KeySub);
    second.on(AppMsg::Key2);
    second.on(AppMsg::Equals);
    second.on(AppMsg::ModeSci);
    assert_eq!(second.display_core(), "5");
    assert_eq!(read_state(&second_path)?["calc_mode"], "scientific");
    assert!(second.hist_data.contains("7-2"));
    assert_eq!(app.hist_data, "");
    assert_eq!(app.mode, "basic");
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
    assert!(!app.hist_data.contains("7-2"));
    assert!(!second.hist_data.contains("2-3"));
    assert_eq!(read_state(&path)?["calc_mode"], "programmer");
    drop(app);

    second.on(AppMsg::Clear);
    second.on(AppMsg::Key8);
    assert_eq!(second.display_core(), "8");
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
    assert_eq!(App::open_at(&second_path)?.mode, "scientific");
    assert_eq!(second.mode, "scientific");
    assert_eq!(second.display_core(), "8");
    drop(second);
    threaded_profiles(state.path())?;
    shared_profile(state.path().join("both.json"))?;
    Ok(())
}

fn threaded_profiles(dir: &std::path::Path) -> Result<(), String> {
    // Create roots on the GUI thread, dispatch on independent workers, then
    // move the still-live hosts back for verification and destruction.
    let start = std::sync::Arc::new(std::sync::Barrier::new(4));
    let mut workers = vec![];
    for number in 1..=4 {
        let path = dir.join(format!("worker-{number}.json"));
        let mut app = App::open_at(&path)?;
        let start = start.clone();
        workers.push(std::thread::spawn(move || {
            start.wait();
            for _ in 0..12 {
                app.on(AppMsg::Clear);
                app.on(AppMsg::Digit(number));
                app.on(AppMsg::KeySub);
                app.on(AppMsg::Key1);
                app.on(AppMsg::Equals);
                assert_eq!(app.display_core(), (number - 1).to_string());
                let mut host = app.ac.as_ref().unwrap().lock().unwrap();
                let ac = host.module.enter().unwrap();
                assert_eq!(ac.storage_get("calc_hist").unwrap(), app.hist_data);
            }
            (number, app, path)
        }));
    }
    for worker in workers {
        let (n, app, path) = worker.join().unwrap();
        let saved = App::open_at(&path)?;
        assert_eq!(saved.hist_data, app.hist_data);
        assert_eq!(app.display_core(), (n - 1).to_string());
        for digit in 1..=4 {
            assert_eq!(saved.hist_data.contains(&format!("{digit}-1")), n == digit);
        }
    }
    Ok(())
}

fn shared_profile(path: std::path::PathBuf) -> Result<(), String> {
    // An explicitly shared JSON profile merges independent writes without
    // overwriting the in-memory state of any already running window.
    let mut left = App::open_at(&path)?;
    let mut right = App::open_at(&path)?;
    let worker = std::thread::spawn(move || {
        left.on(AppMsg::ModeProg);
        assert_eq!(left.hist_data, "");
    });
    right.on(AppMsg::Key8);
    right.on(AppMsg::KeySub);
    right.on(AppMsg::Key2);
    right.on(AppMsg::Equals);
    worker.join().unwrap();
    assert_eq!(right.mode, "basic");
    let merged = App::open_at(&path)?;
    assert_eq!(merged.mode, "programmer");
    assert!(merged.hist_data.contains("8-2"));
    Ok(())
}
