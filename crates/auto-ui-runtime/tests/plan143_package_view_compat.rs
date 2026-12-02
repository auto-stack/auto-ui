//! PLAN-143 V-02: External-crate real package view lifecycle verification.
//!
//! Proves via the public `ace_node_desktop::selected_package_view()` seam that:
//! - before any guest session is selected, `selected_package_view()` returns `None`;
//! - selecting a Todo package session yields `Some(View<NodeDesktopMsg>)` containing real
//!   interactive `View::Input` and `View::Button` controls (distinguished from text fallback);
//! - real input events (`SetInput` + `AddTodo`) reach the selected session and read back state;
//! - switching to a Gallery tab immediately withdraws `selected_package_view()` (`None`);
//! - switching back restores `selected_package_view()` (`Some`) with state preserved;
//! - closing the tab withdraws `selected_package_view()` (`None`) and releases all resources.
//!
//! Prerequisite (2026-11-14 test discipline — zero rustc in daily test bodies):
//! prepare the UI980 provider once (`--prep-only`) and set `ACE_NODE_DESKTOP_PREPARED_RUSTC`
//! (and `ACE_NODE_DESKTOP_ROOT` if prepared in a sibling worktree).

#![cfg(all(windows, feature = "ace-bridge"))]

use auto_ui_runtime::ui::ace_node_desktop::{current_session, selected_package_view, StepOutcome};
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;
use auto_ui_runtime::ui::ase_browser_shell::{AutoscapeHost, SHELL_IDENTITY_TODO};
use auto_ui_runtime::ui::View;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_root() -> PathBuf {
    match std::env::var("ASE_M0_TEXT_ROOT") {
        Ok(root) => PathBuf::from(root),
        Err(_) => PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../auto-lang/experimental/ase-m0/fixtures"),
    }
}

fn todo_project() -> PathBuf {
    repo_root().join("examples/ui/013-todo")
}

fn step(host: &mut AutoscapeHost) {
    match host.step() {
        StepOutcome::DispatchRefused(error) | StepOutcome::LaneError(error) => panic!("{error}"),
        _ => {}
    }
}

fn until(host: &mut AutoscapeHost, what: &str, mut done: impl FnMut(&AutoscapeHost) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !done(host) {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}: {}",
            host.evidence()
        );
        step(host);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn engine(host: &AutoscapeHost, session: usize, name: &str) -> Option<AceStateValue> {
    host.session_host()
        .engine_states(session)?
        .into_iter()
        .find_map(|(field, value)| (field == name).then_some(value))
}

fn view_has_interactive_controls<M: Clone + std::fmt::Debug>(view: &View<M>) -> (bool, bool, bool) {
    fn walk<M: Clone + std::fmt::Debug>(
        v: &View<M>,
        has_input: &mut bool,
        has_button: &mut bool,
        has_fallback_banner: &mut bool,
    ) {
        match v {
            View::Input { .. } => *has_input = true,
            View::Button { .. } => *has_button = true,
            View::Text { content, .. } => {
                if content.contains("frame session generation") {
                    *has_fallback_banner = true;
                }
            }
            View::Column { children, .. }
            | View::Row { children, .. }
            | View::List { items: children, .. }
            | View::Grid { cells: children, .. } => {
                for c in children {
                    walk(c, has_input, has_button, has_fallback_banner);
                }
            }
            View::Container { child, .. }
            | View::Scrollable { child, .. }
            | View::FocusTarget { child, .. } => {
                walk(child, has_input, has_button, has_fallback_banner);
            }
            _ => {}
        }
    }
    let (mut has_input, mut has_button, mut has_fallback_banner) = (false, false, false);
    walk(view, &mut has_input, &mut has_button, &mut has_fallback_banner);
    (has_input, has_button, has_fallback_banner)
}

#[test]
fn plan143_v02_selected_package_view_todo_input_switch_and_close() {
    assert!(
        std::env::var_os("ACE_NODE_DESKTOP_PREPARED_RUSTC").is_some(),
        "prepare ui980 with --prep-only and set ACE_NODE_DESKTOP_PREPARED_RUSTC"
    );
    let started = Instant::now();
    let dir = tempfile::Builder::new()
        .prefix("p143-v02-")
        .tempdir()
        .expect("scratch dir");
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();

    assert!(
        selected_package_view().is_none(),
        "before opening any package session, selected_package_view must be None"
    );

    let mut host = AutoscapeHost::with_roots(fixture_root(), dir.path().join("config"))
        .with_todo_project(todo_project(), dir.path().join("code"), Some(data.clone()))
        .expect("register Gallery 013");

    host.navigate(SHELL_IDENTITY_TODO).expect("navigate Todo");
    until(&mut host, "Todo package view mounted", |h| {
        h.active_tab().committed.is_some()
            && current_session(|s| {
                s.package_frame(0)
                    .is_some_and(|f| format!("{:?}", f.view).contains("Learn Auto Language"))
            })
            .unwrap_or(false)
    });

    let todo_sid = host
        .active_tab()
        .committed
        .as_ref()
        .and_then(|p| p.session)
        .expect("Todo session id");

    // 1. Real interactive package view is exposed (NOT text fallback).
    let pkg_view = selected_package_view().expect("Todo must expose selected_package_view");
    let (has_input, has_button, has_fallback_banner) = view_has_interactive_controls(&pkg_view);
    assert!(
        has_input && has_button && !has_fallback_banner,
        "selected_package_view must project real interactive controls, not text fallback: \
         input={has_input}, button={has_button}, fallback={has_fallback_banner}"
    );
    assert_eq!(engine(&host, todo_sid, "st_active_count"), Some(AceStateValue::Int(3)));

    // 2. Real input reaches selected session and reads back updated state.
    host.package_input("SetInput", 0, Some("PLAN-143 包视图回归 ✓".into()))
        .expect("SetInput");
    step(&mut host);
    host.package_input("AddTodo", 0, None).expect("AddTodo");
    until(&mut host, "Todo item committed", |h| {
        engine(h, todo_sid, "st_active_count") == Some(AceStateValue::Int(4))
    });

    // 3. Switch to a Gallery tab -> package view withdraws immediately.
    let _gallery_tab = host.new_tab();
    assert!(
        selected_package_view().is_none(),
        "switching to Gallery tab must withdraw selected_package_view"
    );

    // 4. Switch back to Todo tab -> package view returns with preserved state.
    host.select_tab(0).expect("select Todo tab");
    let restored_view =
        selected_package_view().expect("switching back to Todo must restore selected_package_view");
    let (r_input, r_button, r_fallback) = view_has_interactive_controls(&restored_view);
    assert!(r_input && r_button && !r_fallback);
    assert_eq!(engine(&host, todo_sid, "st_active_count"), Some(AceStateValue::Int(4)));

    // 5. Close Todo tab -> package view withdraws and resources release cleanly.
    host.close_tab(0).expect("close Todo tab");
    assert!(
        selected_package_view().is_none(),
        "closing Todo tab must withdraw selected_package_view"
    );
    host.close_all().expect("close_all");
    let inv = host.session_host().todo_inventory().expect("todo inventory");
    assert_eq!((inv.leases, inv.workers, inv.owners), (0, 0, 0));

    eprintln!(
        "plan143_v02_selected_package_view_todo_input_switch_and_close elapsed: {:?}",
        started.elapsed()
    );
}
