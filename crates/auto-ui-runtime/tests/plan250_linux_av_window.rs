//! PLAN-250 (M3 W2 B02): Linux AV independent window, prepared ui980 provider
//! admission/refusal (`V-01`), bounded tick, and standalone RQ session handoff (`V-04`).

#![cfg(feature = "ace-bridge")]

use std::process::Command;
use std::sync::Mutex;

use auto_ui_runtime::ui::ace_node_desktop::{
    check_prepared_ui980_provider_at, ensure_ui980_provider, ensure_ui980_provider_at,
    host_session_display, host_session_stats, install_bridge, push_event,
    run_node_desktop_rq_with_target, take_bridge, AceNodeDesktopWindow, NodeDesktopBridge,
    NodeDesktopMsg, UI980_PROVIDER_SOURCE,
};
use auto_ui_runtime::ui::component::Component;
use auto_ui_runtime::ui::desktop_protocol::client_entry::{ClientOpts, ClientTarget};
use auto_ui_runtime::ui::desktop_protocol::endpoint::FrameSource;
use auto_ui_runtime::ui::desktop_protocol::headless::HeadlessFrameSource;
use auto_ui_runtime::ui::desktop_protocol::message::FrameMode;

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn rustc_version() -> String {
    let out = Command::new("rustc")
        .arg("--version")
        .output()
        .expect("rustc --version");
    assert!(out.status.success(), "rustc --version must succeed");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn counter_fixture() -> (String, String) {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let at = manifest.join("../../examples/ui/ace-node-counter/src/front/app.at");
    let src = std::fs::read_to_string(&at).expect("counter fixture readable");
    (src, at.to_string_lossy().to_string())
}

fn displayed_count(session: i32, instance: usize) -> String {
    let (_, states) = host_session_display(session).expect("session display");
    states
        .get(instance)
        .and_then(|row| {
            row.iter()
                .find(|(n, _)| n == "count")
                .map(|(_, v)| v.clone())
        })
        .unwrap_or_else(|| panic!("instance {instance} count missing"))
}

struct BridgeCleanup;
impl Drop for BridgeCleanup {
    fn drop(&mut self) {
        if let Some(mut b) = take_bridge() {
            let _ = b.close_session();
        }
    }
}

#[test]
fn v01_prepared_ui980_provider_refuses_empty_missing_and_corrupted_artifacts() {
    let empty_dir = tempfile::tempdir().expect("tempdir");

    // 1. Empty ACE_NODE_DESKTOP_PREPARED_RUSTC must fail immediately (never fall back to rustc).
    let err_empty = ensure_ui980_provider_at(empty_dir.path(), Some("   "), false)
        .expect_err("empty prepared rustc must reject");
    assert!(
        err_empty.contains("empty") && err_empty.contains("ACE_NODE_DESKTOP_PREPARED_RUSTC"),
        "unexpected empty error: {err_empty}"
    );

    // 2. Missing prepared identity with live build disabled (Linux default) must reject without spawning rustc.
    let err_no_build = ensure_ui980_provider_at(empty_dir.path(), None, false)
        .expect_err("missing prepared provider with live build disabled must reject");
    assert!(
        err_no_build.contains("live rustc compilation is disabled"),
        "unexpected disabled live build error: {err_no_build}"
    );

    // 3. Build a real host-target ui980 provider into an isolated dir, then test corruptions.
    let root = tempfile::tempdir().expect("provider root");
    let source = UI980_PROVIDER_SOURCE.replacen(
        "target=x86_64-pc-windows-msvc",
        &format!("target={}", ace_abi::rust_provider::host_rust_target()),
        1,
    );
    let built = ace_abi::rust_provider::build_source(root.path(), &source)
        .expect("build host ui980 provider");
    let rustc_ver = rustc_version();

    // Valid prepared dir passes cleanly.
    let verified = match check_prepared_ui980_provider_at(root.path(), Some(&rustc_ver)) {
        Ok(v) => v,
        Err(e) => panic!("valid prepared ui980 provider passes: {e}"),
    };
    assert!(verified.cdylib.is_file());
    assert!(verified.staticlib.is_file());

    // Wrong rustc identity rejects cleanly.
    let err_ver = check_prepared_ui980_provider_at(root.path(), Some("rustc 0.0.0-wrong-identity"))
        .err()
        .expect("wrong rustc identity must reject");
    assert!(
        err_ver.contains("missing or stale"),
        "unexpected wrong rustc error: {err_ver}"
    );

    // Corrupted / missing stamp rejects cleanly.
    let stamp_path = root.path().join("out").join("f0-build-stamp.txt");
    let stamp_bytes = std::fs::read(&stamp_path).expect("read stamp");
    std::fs::remove_file(&stamp_path).expect("remove stamp");
    let err_stamp = check_prepared_ui980_provider_at(root.path(), Some(&rustc_ver))
        .err()
        .expect("missing stamp must reject");
    assert!(
        err_stamp.contains("missing or stale"),
        "unexpected missing stamp error: {err_stamp}"
    );
    std::fs::write(&stamp_path, stamp_bytes).expect("restore stamp");

    // Missing cdylib rejects cleanly.
    std::fs::remove_file(&built.cdylib).expect("remove cdylib");
    let err_lib = check_prepared_ui980_provider_at(root.path(), Some(&rustc_ver))
        .err()
        .expect("missing cdylib must reject");
    assert!(
        err_lib.contains("missing or stale"),
        "unexpected missing cdylib error: {err_lib}"
    );
}

#[test]
fn v04_checked_av_rq_headless_source_renders_frames_routes_events_and_reopens() {
    let _lock = TEST_LOCK.lock().unwrap();
    let _cleanup = BridgeCleanup;

    std::env::var("ACE_NODE_DESKTOP_PREPARED_RUSTC")
        .expect("PREPARATION_REQUIRED: set ACE_NODE_DESKTOP_PREPARED_RUSTC");
    ensure_ui980_provider().expect("prepared ui980 provider");

    // Verify bounded tick interval contract (16ms Linux, 20ms host non-Linux).
    let expected_tick = if cfg!(target_os = "linux") { 16 } else { 20 };
    assert_eq!(AceNodeDesktopWindow.tick_interval_ms(), Some(expected_tick));

    let (src, path) = counter_fixture();
    let mut bridge = NodeDesktopBridge::load(&src, &path, 2).expect("load counter");
    let session1 = bridge.open().expect("open session1");
    install_bridge(bridge);

    let mut source = HeadlessFrameSource::new(AceNodeDesktopWindow, 800.0, 600.0);
    let first_frame = source.render_frame();
    assert!(!first_frame.ops.is_empty(), "first RQ frame must have draw ops");
    assert_eq!(displayed_count(session1, 0), "0");
    assert_eq!(displayed_count(session1, 1), "0");

    // Dispatch events through the Component seam -> AV bridge updates instance 0 twice, instance 1 once.
    const TARGET_INC: usize = 2;
    source.component_mut().on(NodeDesktopMsg::Click {
        instance: 0,
        target: TARGET_INC,
    });
    source.component_mut().on(NodeDesktopMsg::BridgeTick);
    source.component_mut().on(NodeDesktopMsg::Click {
        instance: 0,
        target: TARGET_INC,
    });
    source.component_mut().on(NodeDesktopMsg::BridgeTick);
    source.component_mut().on(NodeDesktopMsg::Click {
        instance: 1,
        target: TARGET_INC,
    });
    source.component_mut().on(NodeDesktopMsg::BridgeTick);
    let updated_frame = source.render_frame();
    assert!(!updated_frame.ops.is_empty());
    assert_eq!(displayed_count(session1, 0), "2");
    assert_eq!(displayed_count(session1, 1), "1");

    // Close session cleanly, verify late click is dropped without reviving old session.
    let mut closed = take_bridge().expect("installed bridge");
    closed.close_session().expect("clean close");
    let stats_closed = host_session_stats(session1).expect("closed session stats");
    assert!(stats_closed.closed);
    push_event(0, TARGET_INC);
    let stats_after_late = host_session_stats(session1).expect("late stats");
    assert_eq!(
        stats_after_late.late_dropped,
        stats_closed.late_dropped + 1,
        "late event after shutdown must be dropped"
    );

    // Reopen fresh session cleanly: new session ID, higher generation, clean 0:0 state.
    let (src2, path2) = counter_fixture();
    let mut bridge2 = NodeDesktopBridge::load(&src2, &path2, 2).expect("reload counter");
    let session2 = bridge2.open().expect("open session2");
    assert_ne!(session1, session2);
    assert!(
        host_session_stats(session2).unwrap().generation > stats_closed.generation,
        "generation must advance on reopen"
    );
    assert_eq!(displayed_count(session2, 0), "0");
    assert_eq!(displayed_count(session2, 1), "0");
    install_bridge(bridge2);
}

#[test]
fn v04_checked_av_rq_unreachable_endpoint_refuses_without_local_window() {
    let _lock = TEST_LOCK.lock().unwrap();
    let _cleanup = BridgeCleanup;

    std::env::var("ACE_NODE_DESKTOP_PREPARED_RUSTC")
        .expect("PREPARATION_REQUIRED: set ACE_NODE_DESKTOP_PREPARED_RUSTC");
    ensure_ui980_provider().expect("prepared ui980 provider");

    let (src, path) = counter_fixture();
    let mut bridge = NodeDesktopBridge::load(&src, &path, 1).expect("load counter");
    let _session = bridge.open().expect("open session");
    install_bridge(bridge);

    let opts = ClientOpts {
        app_name: "counter".into(),
        title: "Counter".into(),
        width: 800.0,
        height: 600.0,
        frame_mode: FrameMode::Commands,
        auto_downgraded: false,
        remote: true,
    };
    let target = ClientTarget::Rqhost {
        wellknown: format!("plan250-unreachable-rq-{}", std::process::id()),
        app_name: "counter".into(),
    };
    let err = run_node_desktop_rq_with_target(opts, target)
        .expect_err("unreachable RQ host must return transport refusal cleanly");
    assert!(
        err.contains("rqhost"),
        "expected named rqhost refusal, got: {err}"
    );
}
