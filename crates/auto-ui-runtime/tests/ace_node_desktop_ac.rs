//! PLAN-1097 T-02 / PLAN-1161: the AC guest arm of the Node desktop bridge.
//!
//! The 002-derived Node Counter runs as AC MACHINE CODE behind the same
//! window/session/evidence machinery the AV arm uses. Every expectation is an
//! independent oracle: the 0→1→0→0 trajectory, two instances at 2:1, the
//! display model that the ui980 lane really received, and — what tells this
//! arm apart from a host that merely reads the AV engine — a counter of the
//! handler calls that reached machine code.
//!
//! Preparation (never inside a case): the ui980 provider
//! (`ace_node_desktop_window --prep-only`, `ACE_NODE_DESKTOP_PREPARED_RUSTC`)
//! and the text runtime library the module links against
//! (`ACE_TEXT_RUNTIME_LIB`, prepared by `cargo t ace-native`). The cases
//! build the module from the source with the landed `ace_native::acmod`.

#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/ui980.rs"]
mod ui980;

use auto_ui_runtime::ui::ace_node_desktop::{
    host_session_display, host_session_stats, push_event, push_late_event, NodeDesktopBridge,
    StepOutcome,
};
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;

/// Button declaration order (the fixture's): 0=`-`(Dec), 1=Reset, 2=`+`(Inc).
const TARGET_DEC: usize = 0;
const TARGET_RESET: usize = 1;
const TARGET_INC: usize = 2;

fn counter_fixture() -> (String, String) {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let at = manifest.join("../../examples/ui/ace-node-counter/src/front/app.at");
    let src = std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("counter readable: {e}"));
    let path = at.to_string_lossy().to_string();
    (src, path)
}

/// Build the counter's **state-root** module into `dir` and return the pair's
/// directory. Requires the prepared text runtime; never compiles it.
fn prepared_counter_module(dir: &std::path::Path) -> std::path::PathBuf {
    let runtime = std::env::var_os("ACE_TEXT_RUNTIME_LIB").expect(
        "ACE_TEXT_RUNTIME_LIB is not set: prepare the `text-runtime` tool (cargo t ace-native)",
    );
    let (src, path) = counter_fixture();
    ace_native::acmod::build_root(
        &src,
        &path,
        ace_core::source::age_h0::LegacyWidgetAlias::Accept,
        &["ac.runtime.text.v1".to_string(), "json.value/1".to_string()],
        dir,
        &[std::path::PathBuf::from(runtime)],
    )
    .expect("the counter builds as a state-root module");
    let json = std::fs::read_to_string(dir.join("app.acmod.json")).expect("receipt");
    assert!(
        json.contains("\"state_mode\": \"root\""),
        "the fixture must build the state-root lane: {json}"
    );
    dir.to_path_buf()
}

fn load_counter(module_dir: &std::path::Path, instances: usize) -> NodeDesktopBridge {
    let (src, path) = counter_fixture();
    NodeDesktopBridge::load_ac(&src, &path, instances, Some(module_dir))
        .expect("the counter loads as AC")
}

fn count_of(bridge: &NodeDesktopBridge, instance: usize) -> i32 {
    bridge
        .states(instance)
        .unwrap_or_else(|| panic!("instance {instance} live"))
        .into_iter()
        .find(|(n, _)| n == "count")
        .map(|(_, v)| match v {
            AceStateValue::Int(i) => i,
            other => panic!("count is not int: {other:?}"),
        })
        .unwrap_or_else(|| panic!("no count field on instance {instance}"))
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
        .unwrap_or_else(|| panic!("instance {instance} count displayed"))
}

/// V-AC-DESKTOP (CPU face): the counter's business runs in machine code —
/// trajectory 0→1→0→0, two instances at 2:1, state and visible frames read
/// back separately, and exactly as many machine dispatches as events.
#[test]
fn ac_node_desktop_counter_runs_in_machine_code() {
    ui980::require_prepared();
    let module_dir = tempfile::tempdir().expect("module directory");
    let module_dir = prepared_counter_module(module_dir.path());
    let mut bridge = load_counter(&module_dir, 2);
    let session = bridge.open().expect("open");
    assert!(session >= 1);

    // Initial state and texts come from the machine module (init + thunks).
    assert_eq!(count_of(&bridge, 0), 0);
    assert_eq!(count_of(&bridge, 1), 0);
    let (texts, _) = host_session_display(session).expect("session display");
    assert_eq!(
        texts,
        vec![vec!["Counter".to_string()], vec!["Counter".to_string()]]
    );
    let applies_before = host_session_stats(session).unwrap().applies;
    assert!(applies_before >= 4, "initial FFI applies: {applies_before}");
    let evidence = bridge.evidence();
    assert_eq!(evidence["engine"], "ac");
    assert_eq!(
        evidence["module_sha256"].as_str().map(|s| s.len()),
        Some(64),
        "the module fingerprint is in the evidence: {evidence}"
    );
    assert_eq!(
        evidence["machine_dispatches"], 0,
        "nothing was dispatched yet"
    );

    // Trajectory 0→1→0→0: Inc → Dec → Reset.
    push_event(0, TARGET_INC);
    assert!(matches!(
        bridge.step(),
        StepOutcome::Dispatched { instance: 0, msg, .. } if msg == "Inc"
    ));
    assert_eq!(count_of(&bridge, 0), 1);
    push_event(0, TARGET_DEC);
    bridge.step();
    assert_eq!(count_of(&bridge, 0), 0);
    push_event(0, TARGET_RESET);
    bridge.step();
    assert_eq!(count_of(&bridge, 0), 0);

    // Two instances at 2:1: i0 Inc×2, i1 Inc×1 — one module image serves
    // both, each through its own caller-owned state root.
    push_event(0, TARGET_INC);
    bridge.step();
    push_event(0, TARGET_INC);
    bridge.step();
    push_event(1, TARGET_INC);
    assert!(matches!(
        bridge.step(),
        StepOutcome::Dispatched { instance: 1, msg, .. } if msg == "Inc"
    ));
    assert_eq!(count_of(&bridge, 0), 2, "instance 0 targeted 2");
    assert_eq!(count_of(&bridge, 1), 1, "instance 1 targeted 1");

    // The host's display model equals the machine state (real FFI submits).
    assert_eq!(displayed_count(session, 0), "2");
    assert_eq!(displayed_count(session, 1), "1");
    let applies_after = host_session_stats(session).unwrap().applies;
    assert!(
        applies_after > applies_before,
        "event-driven applies: {applies_before} -> {applies_after}"
    );
    // Six events, six handler calls in machine code — a host that filled the
    // state from anywhere else cannot show this number.
    assert_eq!(bridge.evidence()["machine_dispatches"], 6);
    assert!(bridge.errors.is_empty(), "errors: {:?}", bridge.errors);
}

/// V-AC-DESKTOP-OWNER (refusals): an unbound target and an undeclared
/// message are refused before any UI effect; so is a message with a payload
/// the module's handler does not take, and a message no handler answers.
#[test]
fn ac_node_desktop_refuses_before_ui_effects() {
    ui980::require_prepared();
    let module_dir = tempfile::tempdir().expect("module directory");
    let module_dir = prepared_counter_module(module_dir.path());
    let mut bridge = load_counter(&module_dir, 1);
    let session = bridge.open().expect("open");
    let applies = host_session_stats(session).unwrap().applies;

    push_event(0, 99);
    assert!(
        matches!(bridge.step(), StepOutcome::LaneError(_)),
        "unbound target"
    );
    assert_eq!(
        host_session_stats(session).unwrap().applies,
        applies,
        "no UI effect"
    );

    // The engine itself: payload and unknown message are named refusals
    // that never reach machine code.
    let mut engine = auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine::load_from(
        &module_dir,
        &counter_fixture().1,
        1,
        auto_ui_runtime::ui::ace_ac_guest::SourceBinding::Any,
        "",
    )
    .expect("engine loads");
    engine.run_init().expect("init");
    let refused = engine
        .dispatch("i0", "Inc", Some(&[AceStateValue::Int(1)]))
        .expect_err("a payload is refused");
    assert!(
        refused.contains("acmod.call.rejected") && refused.contains("0 value(s)"),
        "{refused}"
    );
    let refused = engine
        .dispatch("i0", "Nope", None)
        .expect_err("unknown message");
    assert!(
        refused.contains("acmod.call.rejected") && refused.contains("Nope"),
        "{refused}"
    );
    assert_eq!(engine.machine_dispatches, 0, "nothing reached machine code");
    let refused = engine
        .dispatch("i7", "Inc", None)
        .expect_err("unknown identity");
    assert!(refused.contains("i7"), "{refused}");
    // Exactly one refusal row — the unbound target — and no machine call.
    assert_eq!(bridge.errors.len(), 1, "errors: {:?}", bridge.errors);
    assert!(
        bridge.errors[0].contains("no button/input binding"),
        "{:?}",
        bridge.errors
    );
    assert_eq!(bridge.evidence()["machine_dispatches"], 0);
}

/// V-AC-CLOSE: close/reopen and late events keep the session discipline the
/// AV arm has; the machine state survives a reopen (the mapped copies stay).
#[test]
fn ac_node_desktop_close_reopen_late_events() {
    ui980::require_prepared();
    let module_dir = tempfile::tempdir().expect("module directory");
    let module_dir = prepared_counter_module(module_dir.path());
    let mut bridge = load_counter(&module_dir, 1);
    let s1 = bridge.open().expect("open");
    push_event(0, TARGET_INC);
    bridge.step();
    assert_eq!(count_of(&bridge, 0), 1);

    bridge.close_session().expect("close");
    let stats_at_close = host_session_stats(s1).unwrap();
    assert!(stats_at_close.closed);
    push_event(0, TARGET_INC);
    assert_eq!(
        host_session_stats(s1).unwrap().late_dropped,
        stats_at_close.late_dropped + 1,
        "post-close click is late-dropped"
    );
    assert_eq!(
        count_of(&bridge, 0),
        1,
        "a late event does not touch the machine state"
    );

    let s2 = bridge.reopen().expect("reopen");
    assert_ne!(s1, s2, "reopen is a new session handle");
    assert!(
        host_session_stats(s2).unwrap().generation > host_session_stats(s1).unwrap().generation
    );
    assert_eq!(count_of(&bridge, 0), 1, "business state survives reopen");
    assert!(
        host_session_stats(s2).unwrap().applies >= 2,
        "reopen resubmits the display model"
    );
    assert_eq!(
        displayed_count(s2, 0),
        "1",
        "reopened display matches the machine state"
    );
    push_late_event(s1);
    assert_eq!(
        host_session_stats(s1).unwrap().late_dropped,
        stats_at_close.late_dropped + 2
    );
    push_event(0, TARGET_INC);
    assert!(matches!(bridge.step(), StepOutcome::Dispatched { .. }));
    assert_eq!(count_of(&bridge, 0), 2);
    assert_eq!(
        host_session_stats(s1).unwrap().applies,
        stats_at_close.applies,
        "closed session stays frozen"
    );
    assert_eq!(bridge.evidence()["machine_dispatches"], 2);
}

/// The guest must be the module the receipt describes: a receipt that does
/// not match the module beside it is refused at load, before any UI effect.
/// (The control for "a rustc-compiled stand-in answers as the guest".)
#[test]
fn ac_node_desktop_refuses_a_module_its_receipt_does_not_describe() {
    ui980::require_prepared();
    let module_dir = tempfile::tempdir().expect("module directory");
    let module_dir = prepared_counter_module(module_dir.path());
    let (src, path) = counter_fixture();
    // A second pair whose receipt names the first module's fingerprint.
    let forged = tempfile::tempdir().expect("forged directory");
    std::fs::copy(
        module_dir.join("app.acmod.dll"),
        forged.path().join("app.acmod.dll"),
    )
    .unwrap();
    let mut receipt: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(module_dir.join("app.acmod.json")).unwrap())
            .unwrap();
    receipt["module"]["sha256"] = serde_json::json!("0".repeat(64));
    std::fs::write(
        forged.path().join("app.acmod.json"),
        serde_json::to_string(&receipt).unwrap(),
    )
    .unwrap();
    let refused = NodeDesktopBridge::load_ac(&src, &path, 1, Some(forged.path()))
        .err()
        .expect("a mismatched pair must not load");
    assert!(
        refused.contains("acmod.module.mismatch"),
        "a named refusal: {refused}"
    );
    // A missing pair is a named refusal too, never a fallback to the AV arm.
    let empty = tempfile::tempdir().expect("empty directory");
    let refused = NodeDesktopBridge::load_ac(&src, &path, 1, Some(empty.path()))
        .err()
        .expect("no pair must not load");
    assert!(
        refused.contains("ace.desktop.ac-module"),
        "a named refusal: {refused}"
    );
}

/// Two engines of one source in one process never share a module: what one
/// dispatches never shows in the other's state.
#[test]
fn ac_node_desktop_two_engines_never_share_state() {
    ui980::require_prepared();
    let module_dir = tempfile::tempdir().expect("module directory");
    let module_dir = prepared_counter_module(module_dir.path());
    let mut first = auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine::load_from(
        &module_dir,
        &counter_fixture().1,
        1,
        auto_ui_runtime::ui::ace_ac_guest::SourceBinding::Any,
        "",
    )
    .expect("first engine");
    let mut second = auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine::load_from(
        &module_dir,
        &counter_fixture().1,
        1,
        auto_ui_runtime::ui::ace_ac_guest::SourceBinding::Any,
        "",
    )
    .expect("second engine");
    first.run_init().unwrap();
    second.run_init().unwrap();
    first.dispatch("i0", "Inc", None).expect("dispatch");
    let count = |engine: &auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine| match engine
        .read_all("i0")
        .unwrap()[0]
        .1
    {
        AceStateValue::Int(value) => value,
        ref other => panic!("{other:?}"),
    };
    assert_eq!(count(&first), 1);
    assert_eq!(
        count(&second),
        0,
        "the second engine has its own mapped copy"
    );
}

/// The state is the MACHINE's, not the AV engine's. The module is built from
/// a source whose counter starts at 7 while the bridge loads the ordinary
/// source (starting at 0) for the view: every state read back must say 7.
/// A host that answered from the AV engine would say 0 here — the cases
/// above cannot tell the two apart because their values coincide.
#[test]
fn ac_node_desktop_state_comes_from_the_machine_module_not_the_av_engine() {
    ui980::require_prepared();
    let runtime =
        std::env::var_os("ACE_TEXT_RUNTIME_LIB").expect("ACE_TEXT_RUNTIME_LIB is not set");
    let module_dir = tempfile::tempdir().expect("module directory");
    let (src, path) = counter_fixture();
    let other = src.replacen("var count int = 0", "var count int = 7", 1);
    assert_ne!(other, src);
    ace_native::acmod::build_root(
        &other,
        &path,
        ace_core::source::age_h0::LegacyWidgetAlias::Accept,
        &["ac.runtime.text.v1".to_string(), "json.value/1".to_string()],
        module_dir.path(),
        &[std::path::PathBuf::from(runtime)],
    )
    .expect("the variant builds as a loadable module");
    // The product entry refuses this pair: the module is not the build of
    // the source the bridge was handed.
    let refused = NodeDesktopBridge::load_ac(&src, &path, 2, Some(module_dir.path()))
        .err()
        .expect("a module built from another source must not load");
    assert!(refused.contains("built from another source"), "{refused}");

    // The test-only entry lets the pair through: the bridge loads the
    // ORDINARY source and only the module differs.
    let mut bridge =
        NodeDesktopBridge::load_ac_unbound_module(&src, &path, 2, Some(module_dir.path()))
            .expect("loads as AC");
    let session = bridge.open().expect("open");
    assert_eq!(
        count_of(&bridge, 0),
        7,
        "the initial state is the machine's"
    );
    assert_eq!(count_of(&bridge, 1), 7);
    assert_eq!(
        displayed_count(session, 0),
        "7",
        "and so is what the lane received"
    );
    push_event(0, TARGET_INC);
    assert!(matches!(bridge.step(), StepOutcome::Dispatched { .. }));
    assert_eq!(count_of(&bridge, 0), 8);
    assert_eq!(displayed_count(session, 0), "8");
    assert_eq!(count_of(&bridge, 1), 7, "the other instance is untouched");
}

/// The module must be the build of the source the bridge was handed: a
/// stale pair in the module directory never runs behind a newer view.
#[test]
fn ac_node_desktop_binds_the_module_to_the_source() {
    ui980::require_prepared();
    let module_dir = tempfile::tempdir().expect("module directory");
    let (src, path) = counter_fixture();
    let module_dir = prepared_counter_module(module_dir.path());
    // The pair and the source agree.
    let mut bridge = NodeDesktopBridge::load_ac(&src, &path, 1, Some(&module_dir))
        .expect("the matching pair loads");
    bridge.open().expect("open");
    // The same pair behind an edited source: refused, named.
    let edited = src.replacen("var count int = 0", "var count int = 3", 1);
    let refused = NodeDesktopBridge::load_ac(&edited, &path, 1, Some(&module_dir))
        .err()
        .expect("a stale module must not load");
    assert!(refused.contains("built from another source"), "{refused}");
}

/// The sweep removes finished copies and OLD abandoned staging copies of
/// other processes, and leaves a fresh staging copy alone: that one may be
/// a copy another process has written and is about to map.
#[test]
fn ac_node_desktop_sweep_leaves_fresh_staging_copies_alone() {
    ui980::require_prepared();
    let module_dir = tempfile::tempdir().expect("module directory");
    let module_dir = prepared_counter_module(module_dir.path());
    let stale = module_dir.join("app.i0.999999-0.acmod.dll");
    std::fs::copy(module_dir.join("app.acmod.dll"), &stale).unwrap();
    let old_staging = module_dir.join("app.i0.999999-1.acmod.dll.staging");
    std::fs::copy(module_dir.join("app.acmod.dll"), &old_staging).unwrap();
    let fresh_staging = module_dir.join("app.i0.999999-2.acmod.dll.staging");
    std::fs::copy(module_dir.join("app.acmod.dll"), &fresh_staging).unwrap();
    // Age the abandoned one far beyond the write-to-map window.
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(&old_staging)
        .unwrap();
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
    file.set_modified(long_ago).unwrap();
    drop(file);

    let (_, path) = counter_fixture();
    auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine::load_from(
        &module_dir,
        &path,
        1,
        auto_ui_runtime::ui::ace_ac_guest::SourceBinding::Any,
        "",
    )
    .expect("engine loads");
    assert!(
        !stale.exists(),
        "a finished copy of another process is swept"
    );
    assert!(
        !old_staging.exists(),
        "an abandoned staging copy is swept once old"
    );
    assert!(
        fresh_staging.exists(),
        "a fresh staging copy may be in flight"
    );
}

/// A staging copy must carry the time it was WRITTEN, not the time the pair
/// was built. `fs::copy` keeps the source's modification time, so a pair
/// built long ago would make every fresh staging copy look abandoned to
/// another process's sweep. The pair here is backdated by years.
#[test]
fn ac_node_desktop_staging_copies_are_dated_when_written() {
    ui980::require_prepared();
    let module_dir = tempfile::tempdir().expect("module directory");
    let module_dir = prepared_counter_module(module_dir.path());
    let long_ago =
        std::time::SystemTime::now() - std::time::Duration::from_secs(60 * 60 * 24 * 365);
    for name in ["app.acmod.dll", "app.acmod.json"] {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(module_dir.join(name))
            .unwrap();
        file.set_modified(long_ago).unwrap();
    }
    let (_, path) = counter_fixture();
    let engine = auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine::load_from(
        &module_dir,
        &path,
        1,
        auto_ui_runtime::ui::ace_ac_guest::SourceBinding::Require,
        &{
            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            hasher.update(counter_fixture().0.as_bytes());
            hasher
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        },
    )
    .expect("engine loads from a long-built pair");
    // A live engine's instance copy IS its renamed staging copy: while the
    // engine lives, that file must be seconds, not years, old.
    let copies: Vec<_> = std::fs::read_dir(&module_dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.to_string_lossy().contains(".i0."))
        .collect();
    assert_eq!(copies.len(), 1, "exactly this engine's instance copy");
    let age = std::fs::metadata(&copies[0])
        .unwrap()
        .modified()
        .unwrap()
        .elapsed()
        .unwrap();
    assert!(
        age < std::time::Duration::from_secs(60),
        "the copy is dated when written: {age:?}"
    );
    drop(engine);
    assert!(
        !copies[0].exists(),
        "the copy is removed when its engine drops"
    );
}

/// A stateless component — no `model`, just a text leaf — runs on this arm
/// too: the machine's text leaf is evaluated through its thunk and the host
/// submits it. The AV arm renders such a source as a static face (no engine);
/// here init returns 0, seed takes no parameters and there is nothing to
/// dispatch. This is the "原 Hello／function 中文" leg of V-AC-DESKTOP.
#[test]
fn ac_node_desktop_runs_a_stateless_component_text_leaf() {
    ui980::require_prepared();
    let runtime =
        std::env::var_os("ACE_TEXT_RUNTIME_LIB").expect("ACE_TEXT_RUNTIME_LIB is not set");
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let front = manifest.join("../../examples/ui/ace-hello-minimal/src/front");
    for (name, expected) in [("app.at", "Hello"), ("app-body.at", "你好 Auto")] {
        let at = front.join(name);
        let src = std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("{name}: {e}"));
        let path = at.to_string_lossy().to_string();
        let module_dir = tempfile::tempdir().expect("module directory");
        ace_native::acmod::build_root(
            &src,
            &path,
            ace_core::source::age_h0::LegacyWidgetAlias::Accept,
            &["ac.runtime.text.v1".to_string(), "json.value/1".to_string()],
            module_dir.path(),
            &[std::path::PathBuf::from(runtime.clone())],
        )
        .unwrap_or_else(|e| panic!("{name} builds as a loadable module: {e}"));
        let mut bridge = NodeDesktopBridge::load_ac(&src, &path, 1, Some(module_dir.path()))
            .unwrap_or_else(|e| panic!("{name} loads as AC: {e}"));
        let session = bridge
            .open()
            .unwrap_or_else(|e| panic!("{name} opens: {e}"));
        let (texts, states) = host_session_display(session).expect("session display");
        assert_eq!(
            texts,
            vec![vec![expected.to_string()]],
            "{name}: the machine's text"
        );
        assert_eq!(
            states,
            vec![Vec::<(String, String)>::new()],
            "{name}: no state cells"
        );
        assert!(bridge.buttons().is_empty(), "{name}: no event targets");
        assert!(
            matches!(bridge.step(), StepOutcome::Idle),
            "{name}: nothing to dispatch"
        );
        let evidence = bridge.evidence();
        assert_eq!(evidence["engine"], "ac");
        assert_eq!(evidence["machine_dispatches"], 0);
        assert!(bridge.errors.is_empty(), "{name}: {:?}", bridge.errors);
        assert_eq!(
            evidence["module_sha256"].as_str().map(str::len),
            Some(64),
            "{name}: the fingerprint is recorded"
        );
    }
}

/// V-AC-DESKTOP-OWNER, permission: a revoked ui980 provider refuses the
/// window lane before anything is dispatched, and reading it back afterwards
/// leaves both the display applies and the machine dispatch count at zero.
#[test]
fn ac_node_desktop_permission_revocation_refuses_before_dispatch() {
    ui980::require_prepared();
    use auto_ui_runtime::ui::ace_node_desktop::{ensure_ui980_provider, UI980_PROVIDER_NAME};
    ensure_ui980_provider().expect("provider ready");
    let module_dir = tempfile::tempdir().expect("module directory");
    let module_dir = prepared_counter_module(module_dir.path());
    let mut bridge = load_counter(&module_dir, 1);
    let session = bridge.open().expect("open");
    let applies_before = host_session_stats(session).unwrap().applies;
    let dispatches_before = bridge.evidence()["machine_dispatches"].as_u64().unwrap();

    assert!(auto_lang_ace_host::revoke_provider(UI980_PROVIDER_NAME));
    push_event(0, TARGET_INC);
    let outcome = bridge.step();
    assert!(
        !matches!(outcome, StepOutcome::Dispatched { .. }),
        "a revoked lane must not deliver: {outcome:?}"
    );
    assert_eq!(
        host_session_stats(session).unwrap().applies,
        applies_before,
        "the refused event has zero UI effect"
    );
    assert_eq!(
        bridge.evidence()["machine_dispatches"].as_u64().unwrap(),
        dispatches_before,
        "and never reached machine code"
    );
    assert_eq!(count_of(&bridge, 0), 0, "the machine state is untouched");

    assert!(auto_lang_ace_host::readmit_provider(UI980_PROVIDER_NAME));
    push_event(0, TARGET_INC);
    assert!(
        matches!(bridge.step(), StepOutcome::Dispatched { .. }),
        "the readmitted lane serves again"
    );
    assert_eq!(count_of(&bridge, 0), 1);
    assert_eq!(bridge.evidence()["machine_dispatches"], 1);
}

/// V-AC-DESKTOP-OWNER, inputs: a handler that takes one `int` payload is
/// called with the host's value, a `str` payload is refused before machine
/// code runs, and a wrong count is refused too.
#[test]
fn ac_node_desktop_scalar_payloads_cross_and_str_payloads_are_refused() {
    ui980::require_prepared();
    let runtime =
        std::env::var_os("ACE_TEXT_RUNTIME_LIB").expect("ACE_TEXT_RUNTIME_LIB is not set");
    let source = r#"node Adder {
    msg { Add(int), Bump }

    model {
        var total int = 0
    }

    view {
        text "Adder"
    }

    on {
        .Add(v) -> { .total += v }
        .Bump -> { .total += 1 }
    }
}
"#;
    let module_dir = tempfile::tempdir().expect("module directory");
    ace_native::acmod::build_root(
        source,
        "adder.at",
        ace_core::source::age_h0::LegacyWidgetAlias::Accept,
        &["ac.runtime.text.v1".to_string(), "json.value/1".to_string()],
        module_dir.path(),
        &[std::path::PathBuf::from(runtime)],
    )
    .expect("the payload source builds");
    let mut engine = auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine::load_from(
        module_dir.path(),
        "adder.at",
        1,
        auto_ui_runtime::ui::ace_ac_guest::SourceBinding::Require,
        &{
            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            hasher.update(source.as_bytes());
            hasher
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        },
    )
    .expect("loads");
    engine.run_init().expect("init");
    let total = |engine: &auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine| match engine
        .read_all("i0")
        .unwrap()[0]
        .1
    {
        AceStateValue::Int(value) => value,
        ref other => panic!("{other:?}"),
    };
    assert_eq!(total(&engine), 0);
    engine
        .dispatch("i0", "Add", Some(&[AceStateValue::Int(5)]))
        .expect("a scalar payload crosses");
    assert_eq!(total(&engine), 5);
    engine.dispatch("i0", "Bump", None).expect("no payload");
    assert_eq!(total(&engine), 6);
    // Wrong count, wrong carrier: refused before machine code, state kept.
    for (label, args) in [
        ("no payload", None),
        (
            "two values",
            Some(vec![AceStateValue::Int(1), AceStateValue::Int(1)]),
        ),
        ("a str", Some(vec![AceStateValue::Str("x".to_string())])),
    ] {
        let refused = engine
            .dispatch("i0", "Add", args.as_deref())
            .expect_err(label);
        assert!(
            refused.contains("acmod.call.rejected"),
            "{label}: {refused}"
        );
        assert_eq!(total(&engine), 6, "{label}: the state is untouched");
    }
    assert_eq!(engine.machine_dispatches, 2, "only the two valid calls ran");
}

/// V-1165-HOST: a real page's `str` model field is read back from its state
/// root through `acmod.field`, per instance (001-helloworld: `theme_name`).
#[test]
fn ac_node_desktop_reads_a_str_model_from_the_state_root() {
    ui980::require_prepared();
    let runtime =
        std::env::var_os("ACE_TEXT_RUNTIME_LIB").expect("ACE_TEXT_RUNTIME_LIB is not set");
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let at = manifest.join("../../examples/ui/001-helloworld/src/front/app.at");
    let src = std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("001 readable: {e}"));
    let path = at.to_string_lossy().to_string();
    let module_dir = tempfile::tempdir().expect("module directory");
    ace_native::acmod::build_root(
        &src,
        &path,
        ace_core::source::age_h0::LegacyWidgetAlias::Accept,
        &["ac.runtime.text.v1".to_string(), "json.value/1".to_string()],
        module_dir.path(),
        &[std::path::PathBuf::from(runtime)],
    )
    .expect("001 builds as a state-root module");
    let bridge =
        NodeDesktopBridge::load_ac(&src, &path, 2, Some(module_dir.path())).expect("001 loads");
    for instance in [0usize, 1] {
        let states = bridge
            .states(instance)
            .unwrap_or_else(|| panic!("instance {instance} has state"));
        let theme = states
            .iter()
            .find(|(name, _)| name == "theme_name")
            .map(|(_, value)| value.clone())
            .unwrap_or_else(|| panic!("theme_name in {states:?}"));
        assert_eq!(theme, AceStateValue::Str("Auto".to_string()));
        let dark = states
            .iter()
            .find(|(name, _)| name == "dark_mode")
            .map(|(_, value)| value.clone())
            .expect("dark_mode");
        assert_eq!(dark, AceStateValue::Bool(false));
    }
}

/// V-1166-HOST: a real `double` model field is read back from its state root
/// through `acmod.field`. The carrier width names the value family and the
/// source spelling (`double` here, `f64` elsewhere) picks the conversion
/// (003-converter: `celsius`, `fahrenheit`, via the `themes` package lane).
#[test]
fn ac_node_desktop_reads_double_model_fields() {
    ui980::require_prepared();
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let at = manifest.join("../../examples/ui/003-converter/src/front/app.at");
    let src = std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("003 readable: {e}"));
    let path = at.to_string_lossy().to_string();
    std::env::set_var("AUTO_UI_ENGINE", "ac");
    let bridge = NodeDesktopBridge::load(&src, &path, 2);
    std::env::remove_var("AUTO_UI_ENGINE");
    let bridge = bridge.expect("003 loads through the package lane");
    let value = |instance: usize, name: &str| -> AceStateValue {
        bridge
            .states(instance)
            .unwrap_or_else(|| panic!("instance {instance} has state"))
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, value)| value)
            .unwrap_or_else(|| panic!("{name} in instance {instance}"))
    };
    for instance in [0usize, 1] {
        assert_eq!(value(instance, "celsius"), AceStateValue::F64(0.0));
        assert_eq!(value(instance, "fahrenheit"), AceStateValue::F64(32.0));
        assert_eq!(
            value(instance, "theme_name"),
            AceStateValue::Str("Auto".to_string())
        );
        assert_eq!(value(instance, "dark_mode"), AceStateValue::Bool(false));
    }
}

/// V-1165-INITFAIL: an instance whose `init` fails is released and stopped;
/// the host stays alive and the failure is a named refusal, not a process end.
#[test]
fn ac_node_desktop_init_failure_stops_the_instance_not_the_host() {
    const SOURCE: &str = r#"
node InitFail {
    msg { Inc }
    model {
        var count int = 1 / 0
    }
    view {
        col {
            text "probe"
        }
    }
    on {
        .Inc -> { .count += 1 }
    }
}
"#;
    let runtime =
        std::env::var_os("ACE_TEXT_RUNTIME_LIB").expect("ACE_TEXT_RUNTIME_LIB is not set");
    let module_dir = tempfile::tempdir().expect("module directory");
    ace_native::acmod::build_root(
        SOURCE,
        "initfail.at",
        ace_core::source::age_h0::LegacyWidgetAlias::Accept,
        &["ac.runtime.text.v1".to_string(), "json.value/1".to_string()],
        module_dir.path(),
        &[std::path::PathBuf::from(runtime)],
    )
    .expect("the failing-init source builds");
    let mut engine = auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine::load_from(
        module_dir.path(),
        "initfail.at",
        2,
        auto_ui_runtime::ui::ace_ac_guest::SourceBinding::Require,
        &{
            use sha2::Digest;
            let mut hasher = sha2::Sha256::new();
            hasher.update(SOURCE.as_bytes());
            hasher
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        },
    )
    .expect("engine loads");
    engine
        .run_init()
        .expect("a failing init does not fail the load");
    assert_eq!(engine.stopped_instances(), vec![0, 1]);
    // The stopped instances still read back (their roots are zeroed), but no
    // event reaches machine code.
    let states = engine.read_all("i0").expect("state of a stopped instance");
    assert!(states
        .iter()
        .any(|(name, value)| name == "count" && matches!(value, AceStateValue::Int(0))));
    let refused = engine
        .dispatch("i0", "Inc", None)
        .expect_err("a stopped instance refuses events");
    assert!(refused.contains("stopped after a failed init"), "{refused}");
    assert_eq!(engine.machine_dispatches, 0);
}

/// A `str` model longer than any fixed read buffer, and the empty value: the
/// host asks the field entry for the length first and reads exactly that many
/// bytes (a 256-byte buffer could not carry this value).
#[test]
fn ac_node_desktop_reads_long_and_empty_str_cells() {
    const TEMPLATE: &str = r#"
node LongStr {
    msg { Short }
    model {
        var name str = "__LONG__"
    }
    view {
        col {
            text "probe"
        }
    }
    on {
        .Short -> { .name = "" }
    }
}
"#;
    let long = "L".repeat(600);
    let source = TEMPLATE.replace("__LONG__", &long);
    let runtime =
        std::env::var_os("ACE_TEXT_RUNTIME_LIB").expect("ACE_TEXT_RUNTIME_LIB is not set");
    let module_dir = tempfile::tempdir().expect("module directory");
    ace_native::acmod::build_root(
        &source,
        "longstr.at",
        ace_core::source::age_h0::LegacyWidgetAlias::Accept,
        &["ac.runtime.text.v1".to_string(), "json.value/1".to_string()],
        module_dir.path(),
        &[std::path::PathBuf::from(runtime)],
    )
    .expect("the long-str source builds");
    let mut engine = auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine::load_from(
        module_dir.path(),
        "longstr.at",
        1,
        auto_ui_runtime::ui::ace_ac_guest::SourceBinding::Require,
        &{
            use sha2::Digest;
            let mut hasher = sha2::Sha256::new();
            hasher.update(source.as_bytes());
            hasher
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        },
    )
    .expect("engine loads");
    engine.run_init().expect("init");
    let name = |engine: &auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine| -> String {
        match engine.read_all("i0").expect("state")[0].1.clone() {
            AceStateValue::Str(value) => value,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(name(&engine).len(), 600);
    assert!(name(&engine).chars().all(|c| c == 'L'));
    engine.dispatch("i0", "Short", None).expect("clear");
    assert!(name(&engine).is_empty(), "the empty value reads back empty");
}

/// PLAN-1166 T-05: a component with a `use` of a package module hosts in the
/// root lane — the package lane builds the module, the engine serves a state
/// root, and the package identity is bound to the units the bridge supplied.
#[test]
fn ac_node_desktop_hosts_a_use_component_package() {
    const THEMES: &str = r#"
pub fn label() Str {
    return "Auto"
}
"#;
    const ENTRY: &str = r#"
use themes.themes: label

node Demo {
    msg { Set }
    model {
        var name str = label()
    }
    view {
        col {
            text "probe"
        }
    }
    on {
        .Set -> { .name = label() }
    }
}
"#;
    let units = |entry: &str| {
        vec![
            ace_core::source::packages::PackageModuleInput {
                package: "themes".to_string(),
                version: "0.1.0".to_string(),
                id: "themes".to_string(),
                source: THEMES.to_string(),
                provider: None,
            },
            ace_core::source::packages::PackageModuleInput {
                package: "app".to_string(),
                version: "1.0.0".to_string(),
                id: "app".to_string(),
                source: entry.to_string(),
                provider: None,
            },
        ]
    };
    let module_dir = tempfile::tempdir().expect("module directory");
    let mut engine = auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine::load_package(
        &units(ENTRY),
        "app::app",
        2,
        Some(module_dir.path()),
        auto_ui_runtime::ui::ace_ac_guest::SourceBinding::Require,
    )
    .expect("the use-component hosts in the package lane");
    engine.run_init().expect("init");
    let name = |engine: &auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine, id: &str| -> String {
        match engine.read_all(id).expect("state")[0].1.clone() {
            AceStateValue::Str(value) => value,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(name(&engine, "i0"), "Auto");
    assert_eq!(name(&engine, "i1"), "Auto");
    engine.dispatch("i0", "Set", None).expect("Set");
    assert_eq!(name(&engine, "i0"), "Auto");
    assert_eq!(name(&engine, "i1"), "Auto", "the other root is untouched");

    // A bridge handed other package sources cannot reuse this module: the
    // receipt names the units it was built from, and a reload checks them.
    let mut changed = units(ENTRY);
    changed[0].source = THEMES.replace("Auto", "Solarized");
    let entry_sha = {
        use sha2::Digest;
        let mut hasher = sha2::Sha256::new();
        hasher.update(ENTRY.as_bytes());
        hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    let reused = auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine::load_from(
        module_dir.path(),
        "app",
        1,
        auto_ui_runtime::ui::ace_ac_guest::SourceBinding::Require,
        &entry_sha,
    )
    .expect("the existing pair loads against its entry source");
    let error = reused
        .verify_units(&changed)
        .expect_err("units built from other sources are refused");
    assert!(error.contains("built from another source"), "{error}");
}

/// PLAN-1166 T-05: the bridge's package entry adopts the AC engine when the
/// environment asks for it — the units the host resolved build the module.
#[test]
fn ac_node_desktop_bridge_adopts_the_package_engine() {
    const THEMES: &str = r#"
pub fn label() Str {
    return "Auto"
}
"#;
    const ENTRY: &str = r#"
use themes.themes: label

node Demo {
    msg { Set }
    model {
        var name str = label()
    }
    view {
        col {
            text "probe"
        }
    }
    on {
        .Set -> { .name = label() }
    }
}
"#;
    let units = vec![
        ace_core::source::packages::PackageModuleInput {
            package: "themes".to_string(),
            version: "0.1.0".to_string(),
            id: "themes".to_string(),
            source: THEMES.to_string(),
            provider: None,
        },
        ace_core::source::packages::PackageModuleInput {
            package: "app".to_string(),
            version: "1.0.0".to_string(),
            id: "app".to_string(),
            source: ENTRY.to_string(),
            provider: None,
        },
    ];
    // The env selects the arm for `load`; restored immediately after the load
    // so the rest of the suite keeps its explicit `load_ac` calls.
    std::env::set_var("AUTO_UI_ENGINE", "ac");
    let bridge = NodeDesktopBridge::load_package(units, "app::app", 2);
    std::env::remove_var("AUTO_UI_ENGINE");
    let bridge = bridge.expect("a use page loads through the package lane");
    let name = |instance: usize| -> String {
        match bridge
            .states(instance)
            .expect("state")
            .into_iter()
            .find(|(n, _)| n == "name")
            .expect("name")
            .1
        {
            AceStateValue::Str(value) => value,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(name(0), "Auto");
    assert_eq!(name(1), "Auto");
}

/// PLAN-1166 T-06 (D-1166-02): a handler whose payload is a borrowed `Str`
/// crosses the root-mode frame as `(i64 ptr, i32 len)` and lands in the cell.
#[test]
fn ac_node_desktop_str_payload_crosses_the_handler_frame() {
    const SOURCE: &str = r#"
node Echo {
    msg { Set(str) }
    model {
        var name str = "Auto"
    }
    view {
        col {
            text "probe"
        }
    }
    on {
        .Set(v) -> { .name = v }
    }
}
"#;
    let mut engine = auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine::load(
        SOURCE,
        "echo.at",
        1,
        None,
        auto_ui_runtime::ui::ace_ac_guest::SourceBinding::Require,
    )
    .expect("the echo component builds");
    engine.run_init().expect("init");
    let name = |engine: &auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine| -> String {
        match engine.read_all("i0").expect("state")[0].1.clone() {
            AceStateValue::Str(value) => value,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(name(&engine), "Auto");
    engine
        .dispatch(
            "i0",
            "Set",
            Some(&[AceStateValue::Str("Solarized".to_string())]),
        )
        .expect("a borrowed str payload crosses");
    assert_eq!(name(&engine), "Solarized");
    engine
        .dispatch("i0", "Set", Some(&[AceStateValue::Int(3)]))
        .expect_err("an int cannot cross as a borrowed str");
    assert_eq!(name(&engine), "Solarized");
}

/// PLAN-1190 (D-1174-02, 021 `St_AddPost`): a handler with five borrowed
/// `str` parameters is a ten-word payload. It loads (the old seven-word cap
/// refused it) and every word lands in its own cell; a wrong-shape payload
/// is still refused and changes nothing.
#[test]
fn ac_node_desktop_five_str_payload_crosses_the_frame() {
    const SOURCE: &str = r#"
node Post {
    msg { Add(str, str, str, str, str) }
    model {
        var title str = "-"
        var author str = "-"
        var category str = "-"
        var summary str = "-"
        var body str = "-"
    }
    view {
        col {
            text "probe"
        }
    }
    on {
        .Add(a, b, c, d, e) -> {
            .title = a
            .author = b
            .category = c
            .summary = d
            .body = e
        }
    }
}
"#;
    use auto_ui_runtime::ui::ace_ac_guest::{AcGuestEngine, SourceBinding};
    let mut engine = AcGuestEngine::load(SOURCE, "post.at", 1, None, SourceBinding::Require)
        .expect("the five-str handler loads");
    engine.run_init().expect("init");
    let cells = |engine: &AcGuestEngine| -> Vec<String> {
        engine
            .read_all("i0")
            .expect("state")
            .iter()
            .map(|(_, value)| match value {
                AceStateValue::Str(value) => value.clone(),
                other => panic!("{other:?}"),
            })
            .collect()
    };
    assert_eq!(cells(&engine), ["-"; 5]);
    let word = |text: &str| AceStateValue::Str(text.to_string());
    engine
        .dispatch(
            "i0",
            "Add",
            Some(&[word("t"), word("a"), word("c"), word("s"), word("b")]),
        )
        .expect("a ten-word payload crosses");
    assert_eq!(cells(&engine), ["t", "a", "c", "s", "b"]);
    engine
        .dispatch(
            "i0",
            "Add",
            Some(&[word("x"), word("y"), word("z"), word("w"), AceStateValue::Int(1)]),
        )
        .expect_err("an int cannot cross as the fifth borrowed str");
    assert_eq!(cells(&engine), ["t", "a", "c", "s", "b"], "the refusal changes nothing");
    engine
        .dispatch("i0", "Add", Some(&[word("1"), word("2"), word("3")]))
        .expect_err("a short payload is refused by arity");
    assert_eq!(cells(&engine), ["t", "a", "c", "s", "b"]);
}

/// PLAN-1190 (D-1173-02 / D-1175-01, 015 `Note.tags` / 028 `keywords`): a
/// record-element list whose record carries a nested `[]str` field loads
/// (the old loader refused it: no host value form) and reads back with the
/// nested list as `AceStateValue::List`.
#[test]
fn ac_node_desktop_reads_a_nested_list_field_of_record_elements() {
    if std::env::var("ACE_COLLECTIONS_RUNTIME_INPROCESS_LIB").is_err() {
        eprintln!("SKIP: ACE_COLLECTIONS_RUNTIME_INPROCESS_LIB is not set");
        return;
    }
    const SOURCE: &str = r#"
type Note {
    title str
    tags []str
}

node Notes {
    msg { Tick }
    model {
        var notes []Note = [Note { title: "one", tags: ["work", "home"] }, Note { title: "two", tags: [] }]
    }
    view {
        col {
            text "probe"
        }
    }
    on {
        .Tick -> { }
    }
}
"#;
    use auto_ui_runtime::ui::ace_ac_guest::{AcGuestEngine, SourceBinding};
    let mut engine = AcGuestEngine::load(SOURCE, "notes.at", 1, None, SourceBinding::Require)
        .expect("a nested []str field has a host value form");
    engine.run_init().expect("init");
    let state = engine.read_all("i0").expect("state");
    assert_eq!(state.len(), 1, "{state:?}");
    let AceStateValue::List(notes) = &state[0].1 else {
        panic!("{:?}", state[0].1)
    };
    assert_eq!(notes.len(), 2);
    let fields = |note: &AceStateValue| -> Vec<(String, String)> {
        let AceStateValue::Record(fields) = note else {
            panic!("{note:?}")
        };
        fields
            .iter()
            .map(|(name, value)| match value {
                AceStateValue::Str(text) => (name.clone(), text.clone()),
                AceStateValue::List(items) => (
                    name.clone(),
                    format!(
                        "[{}]",
                        items
                            .iter()
                            .map(|item| match item {
                                AceStateValue::Str(text) => text.clone(),
                                other => format!("{other:?}"),
                            })
                            .collect::<Vec<_>>()
                            .join(",")
                    ),
                ),
                other => (name.clone(), format!("{other:?}")),
            })
            .collect()
    };
    assert_eq!(
        fields(&notes[0]),
        [("title".to_string(), "one".to_string()), ("tags".to_string(), "[work,home]".to_string())]
    );
    assert_eq!(
        fields(&notes[1]),
        [("title".to_string(), "two".to_string()), ("tags".to_string(), "[]".to_string())]
    );
}

/// PLAN-1190 (023 `st_me: User`): a record state cell with scalar and `str`
/// fields loads on the state-root lane and reads back as `AceStateValue::Record`
/// both initially and after a handler replaces it.
#[test]
fn ac_node_desktop_reads_a_record_state_cell() {
    const SOURCE: &str = r#"
type User {
    id int
    email str
    username str
    bio str
}

node Profile {
    msg { Login }
    model {
        var me User = User { id: 0, email: "", username: "guest", bio: "" }
    }
    view {
        col {
            text "probe"
        }
    }
    on {
        .Login -> {
            .me = User { id: 7, email: "a@b.c", username: "ada", bio: "hi" }
        }
    }
}
"#;
    use auto_ui_runtime::ui::ace_ac_guest::{AcGuestEngine, SourceBinding};
    let mut engine = AcGuestEngine::load(SOURCE, "profile.at", 1, None, SourceBinding::Require)
        .expect("a record state cell has a host read-back frame");
    engine.run_init().expect("init");
    let read_me = |engine: &AcGuestEngine| -> Vec<(String, AceStateValue)> {
        let state = engine.read_all("i0").expect("state");
        assert_eq!(state.len(), 1);
        match state[0].1.clone() {
            AceStateValue::Record(fields) => fields,
            other => panic!("expected Record, got {other:?}"),
        }
    };
    assert_eq!(
        read_me(&engine),
        vec![
            ("id".into(), AceStateValue::Int(0)),
            ("email".into(), AceStateValue::Str("".into())),
            ("username".into(), AceStateValue::Str("guest".into())),
            ("bio".into(), AceStateValue::Str("".into())),
        ]
    );
    engine.dispatch("i0", "Login", None).expect("login");
    assert_eq!(
        read_me(&engine),
        vec![
            ("id".into(), AceStateValue::Int(7)),
            ("email".into(), AceStateValue::Str("a@b.c".into())),
            ("username".into(), AceStateValue::Str("ada".into())),
            ("bio".into(), AceStateValue::Str("hi".into())),
        ]
    );
}

/// PLAN-1190 (027 `FileManagerRow`): a `List<Record>` state cell with `u64`
/// and `i64` fields reads back losslessly as `AceStateValue::U64`/`I64`.
#[test]
fn ac_node_desktop_reads_u64_and_i64_record_list_fields() {
    if std::env::var("ACE_COLLECTIONS_RUNTIME_INPROCESS_LIB").is_err()
        || std::env::var("ACE_TEXT_RUNTIME_LIB").is_err()
    {
        eprintln!("SKIP: ACE runtime libs are not set");
        return;
    }
    const SOURCE: &str = r#"
type EntryRow {
    name str
    size u64
    modified i64
}

node FileProbe {
    msg { Bump }
    model {
        var rows []EntryRow = [EntryRow { name: "photo.png", size: (1048576).to(u64), modified: (-42).to(i64) }]
    }
    view {
        col {
            text "probe"
        }
    }
    on {
        .Bump -> {
            .rows = [EntryRow { name: "big.bin", size: (2147483647).to(u64), modified: (-999).to(i64) }]
        }
    }
}
"#;
    use auto_ui_runtime::ui::ace_ac_guest::{AcGuestEngine, SourceBinding};
    let mut engine = AcGuestEngine::load(SOURCE, "file_probe.at", 1, None, SourceBinding::Require)
        .expect("record list with u64/i64 fields must load");
    engine.run_init().expect("init");
    let state = engine.read_all("i0").expect("initial state");
    assert_eq!(
        state,
        vec![(
            "rows".into(),
            AceStateValue::List(vec![AceStateValue::Record(vec![
                ("name".into(), AceStateValue::Str("photo.png".into())),
                ("size".into(), AceStateValue::U64(1_048_576)),
                ("modified".into(), AceStateValue::I64(-42)),
            ])])
        )]
    );
    engine.dispatch("i0", "Bump", None).expect("bump");
    let after = engine.read_all("i0").expect("updated state");
    assert_eq!(
        after,
        vec![(
            "rows".into(),
            AceStateValue::List(vec![AceStateValue::Record(vec![
                ("name".into(), AceStateValue::Str("big.bin".into())),
                ("size".into(), AceStateValue::U64(2_147_483_647)),
                ("modified".into(), AceStateValue::I64(-999)),
            ])])
        )]
    );
}

/// V-1167-READ (host): a `[]str` model field reads back from the state root as
/// `AceStateValue::List` through the length/element frames; a record-element
/// list is refused by name (no host value form yet).
#[test]
fn ac_node_desktop_reads_list_state_from_the_root() {
    let Ok(collections) = std::env::var("ACE_COLLECTIONS_RUNTIME_INPROCESS_LIB") else {
        eprintln!("SKIP: ACE_COLLECTIONS_RUNTIME_INPROCESS_LIB is not set");
        return;
    };
    let runtime =
        std::env::var_os("ACE_TEXT_RUNTIME_LIB").expect("ACE_TEXT_RUNTIME_LIB is not set");
    const LIST: &str = r#"
node ListProbe {
    msg { Set }
    model {
        var cities []str = ["Bei", "Jing"]
        var n int = 3
    }
    view { col { text "probe" } }
    on { .Set -> { .n = .n + 1 } }
}
"#;
    const RECORDS: &str = r#"
type Row {
    m str
    desktop int
}
node ListProbe {
    msg { Set }
    model {
        var seed []Row = [Row { m: "Jan", desktop: 186 }]
        var n int = 0
    }
    view { col { text "probe" } }
    on { .Set -> { .n = .n + 1 } }
}
"#;
    let build = |source: &str, name: &str| {
        let dir = tempfile::tempdir().expect("module dir");
        let product = ace_native::acmod::build_root(
            source,
            &format!("{name}.at"),
            ace_core::source::age_h0::LegacyWidgetAlias::Accept,
            &["ac.runtime.text.v1".to_string(), "json.value/1".to_string()],
            dir.path(),
            &[
                std::path::PathBuf::from(&runtime),
                std::path::PathBuf::from(&collections),
            ],
        )
        .unwrap_or_else(|e| panic!("build {name}: {e}"));
        (dir, product)
    };

    let (dir, _product) = build(LIST, "list_probe");
    let bridge = NodeDesktopBridge::load_ac(LIST, "list_probe.at", 1, Some(dir.path()))
        .expect("list cells adopt");
    let states = bridge.states(0).expect("state");
    let cities = states
        .iter()
        .find(|(name, _)| name == "cities")
        .map(|(_, value)| value.clone())
        .expect("cities");
    assert_eq!(
        cities,
        AceStateValue::List(vec![
            AceStateValue::Str("Bei".to_string()),
            AceStateValue::Str("Jing".to_string())
        ]),
        "{states:?}"
    );

    // PLAN-1167 T-02b: a record-element list reads back as record values —
    // fields in declaration order (`Row { m str, desktop int }`).
    let (records_dir, _) = build(RECORDS, "record_list_probe");
    let records_bridge =
        NodeDesktopBridge::load_ac(RECORDS, "record_list_probe.at", 1, Some(records_dir.path()))
            .expect("record element lists adopt");
    let record_states = records_bridge.states(0).expect("state");
    let seed = record_states
        .iter()
        .find(|(name, _)| name == "seed")
        .map(|(_, value)| value.clone())
        .expect("seed");
    assert_eq!(
        seed,
        AceStateValue::List(vec![AceStateValue::Record(vec![
            ("m".to_string(), AceStateValue::Str("Jan".to_string())),
            ("desktop".to_string(), AceStateValue::Int(186)),
        ])]),
        "{record_states:?}"
    );
}

/// PLAN-1174 (V-01/V-02 AutoUI AC bridge): a two-instance AC package app whose
/// store declares BOTH a bare `var items = []` (uniquely projected to
/// `List<Article>`) AND an optional record `var current ?Article = None`.
/// Verifies `None` -> `Some(Article)` -> `None` read-back and full isolation
/// between instance 0 and instance 1.
#[test]
fn ac_node_desktop_projects_bare_store_list_and_optional_record_with_two_instances() {
    if std::env::var_os("ACE_TEXT_RUNTIME_LIB").is_none()
        || std::env::var_os("ACE_COLLECTIONS_RUNTIME_INPROCESS_LIB").is_none()
        || std::env::var_os("ACE_NODE_DESKTOP_PREPARED_RUSTC").is_none()
    {
        eprintln!("SKIP: prepared AC runtime / UI980 provider env vars are not set");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let proj = dir.path();
    std::fs::create_dir_all(proj.join("src/front")).unwrap();
    std::fs::write(
        proj.join("src/front/blog_store.at"),
        r#"pub type Article {
    id int
    title str
}

store BlogStore {
    model {
        var items = []
        var current ?Article = None
    }
    msg { Select, Clear }
    on {
        .Select -> {
            .items.push(Article { id: 7, title: "Hello" })
            .current = Some(Article { id: 7, title: "Hello" })
        }
        .Clear -> {
            .current = None
        }
    }
}
"#,
    )
    .unwrap();
    let app_at = proj.join("src/front/app.at");
    std::fs::write(
        &app_at,
        r#"use blog_store: BlogStore, Article

widget App {
    msg { Select, Clear }
    model {
        var ready bool = true
    }
    view {
        col {
            button "Select" { onclick: .Select }
            button "Clear" { onclick: .Clear }
        }
    }
    on {
        .Select -> { store.Select() }
        .Clear -> { store.Clear() }
    }
}
"#,
    )
    .unwrap();

    let prev = std::env::var_os("AUTO_UI_ENGINE");
    std::env::set_var("AUTO_UI_ENGINE", "ac");
    let load = NodeDesktopBridge::load_app(&app_at, 2, &|s| s.to_string());
    match prev {
        Some(v) => std::env::set_var("AUTO_UI_ENGINE", v),
        None => std::env::remove_var("AUTO_UI_ENGINE"),
    }
    let mut bridge = load.expect("store bare list + optional record loads as AC");
    bridge.open().expect("open");
    assert_eq!(bridge.evidence()["engine"], "ac");

    let field_of = |b: &NodeDesktopBridge, inst: usize, name: &str| -> AceStateValue {
        b.states(inst)
            .expect("instance states")
            .into_iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
            .unwrap_or_else(|| panic!("missing cell `{name}`"))
    };

    // 1) Both instances start empty (`[]` and `None`).
    assert_eq!(field_of(&bridge, 0, "st_items"), AceStateValue::List(vec![]));
    assert_eq!(field_of(&bridge, 0, "st_current"), AceStateValue::List(vec![]));
    assert_eq!(field_of(&bridge, 1, "st_items"), AceStateValue::List(vec![]));
    assert_eq!(field_of(&bridge, 1, "st_current"), AceStateValue::List(vec![]));

    // 2) Select on instance 0: both bare list and optional record read back Article{7, "Hello"}; instance 1 stays empty.
    let want = AceStateValue::List(vec![AceStateValue::Record(vec![
        ("id".to_string(), AceStateValue::Int(7)),
        ("title".to_string(), AceStateValue::Str("Hello".to_string())),
    ])]);
    assert!(matches!(
        bridge.dispatch_typed(0, "Select", &[]),
        auto_ui_runtime::ui::ace_node_desktop::StepOutcome::Dispatched { .. }
    ));
    assert_eq!(field_of(&bridge, 0, "st_items"), want);
    assert_eq!(field_of(&bridge, 0, "st_current"), want);
    assert_eq!(field_of(&bridge, 1, "st_items"), AceStateValue::List(vec![]), "instance 1 isolated");
    assert_eq!(field_of(&bridge, 1, "st_current"), AceStateValue::List(vec![]), "instance 1 isolated");

    // 3) Clear on instance 0: optional record returns to None (`[]`); bare list keeps its row; instance 1 untouched.
    assert!(matches!(
        bridge.dispatch_typed(0, "Clear", &[]),
        auto_ui_runtime::ui::ace_node_desktop::StepOutcome::Dispatched { .. }
    ));
    assert_eq!(field_of(&bridge, 0, "st_current"), AceStateValue::List(vec![]));
    assert_eq!(field_of(&bridge, 0, "st_items"), want);
    assert_eq!(field_of(&bridge, 1, "st_current"), AceStateValue::List(vec![]));
}

/// PLAN-1175 (V-01/V-02/V-03 AutoUI AC bridge): a two-instance AC package app
/// with a `List<Dyn>` state cell (`var ranked List = []`) filled with mixed
/// text/int/bool/object elements and a `Dyn` text display leaf.
/// Verifies empty initial state, heterogeneous leaf read-back (never masked as
/// a single int), list replacement, rollback on non-displayable `Dyn` object
/// (`-1034`), and full isolation between instance 0 and instance 1.
#[test]
fn ac_node_desktop_reads_dyn_list_elements_and_text_display_with_two_instances() {
    if std::env::var_os("ACE_TEXT_RUNTIME_LIB").is_none()
        || std::env::var_os("ACE_COLLECTIONS_RUNTIME_INPROCESS_LIB").is_none()
        || std::env::var_os("ACE_NODE_DESKTOP_PREPARED_RUSTC").is_none()
    {
        eprintln!("SKIP: prepared AC runtime / UI980 provider env vars are not set");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let proj = dir.path();
    std::fs::create_dir_all(proj.join("src/front")).unwrap();
    let app_at = proj.join("src/front/app.at");
    std::fs::write(
        &app_at,
        r#"widget App {
    msg { Fill, Replace, ShowBad }
    model {
        var ranked List = []
        var label str = "(empty)"
    }
    view {
        col {
            button "Fill" { onclick: .Fill }
            button "Replace" { onclick: .Replace }
            button "ShowBad" { onclick: .ShowBad }
        }
    }
    on {
        .Fill -> {
            let parsed List = json.parse("[\"alpha\", 42, true, {\"i\":7,\"name\":\"beta\"}]")
            .ranked = parsed
            let s0 str = __fstr(.ranked[0])
            let s1 str = __fstr(.ranked[1])
            let s2 str = __fstr(.ranked[2])
            .label = s0 + "|" + s1 + "|" + s2
        }
        .Replace -> {
            let next List = json.parse("[{\"i\":9,\"name\":\"gamma\"}]")
            .ranked = next
            .label = __fstr(.ranked[0].name)
        }
        .ShowBad -> {
            .label = __fstr(.ranked[0])
        }
    }
}
"#,
    )
    .unwrap();

    let prev = std::env::var_os("AUTO_UI_ENGINE");
    std::env::set_var("AUTO_UI_ENGINE", "ac");
    let load = NodeDesktopBridge::load_app(&app_at, 2, &|s| s.to_string());
    match prev {
        Some(v) => std::env::set_var("AUTO_UI_ENGINE", v),
        None => std::env::remove_var("AUTO_UI_ENGINE"),
    }
    let mut bridge = load.expect("Dyn list + Dyn TextDisplay loads as AC");
    bridge.open().expect("open");
    assert_eq!(bridge.evidence()["engine"], "ac");

    let field_of = |b: &NodeDesktopBridge, inst: usize, name: &str| -> AceStateValue {
        b.states(inst)
            .expect("instance states")
            .into_iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
            .unwrap_or_else(|| panic!("missing cell `{name}`"))
    };

    // 1) Initial empty state on both instances.
    assert_eq!(field_of(&bridge, 0, "ranked"), AceStateValue::List(vec![]));
    assert_eq!(field_of(&bridge, 1, "ranked"), AceStateValue::List(vec![]));

    // 2) Fill on instance 0: mixed leaf types read back accurately; instance 1 isolated.
    assert!(matches!(
        bridge.dispatch_typed(0, "Fill", &[]),
        auto_ui_runtime::ui::ace_node_desktop::StepOutcome::Dispatched { .. }
    ));
    assert_eq!(
        field_of(&bridge, 0, "label"),
        AceStateValue::Str("alpha|42|true".to_string())
    );
    let ranked0 = field_of(&bridge, 0, "ranked");
    match &ranked0 {
        AceStateValue::List(items) => {
            assert_eq!(items.len(), 4, "{items:?}");
            assert_eq!(items[0], AceStateValue::Str("alpha".to_string()));
            assert_eq!(items[1], AceStateValue::Int(42));
            assert_eq!(items[2], AceStateValue::Bool(true));
            match &items[3] {
                AceStateValue::Record(fields) => {
                    assert!(fields.contains(&("i".to_string(), AceStateValue::Int(7))));
                    assert!(fields.contains(&("name".to_string(), AceStateValue::Str("beta".to_string()))));
                }
                other => panic!("expected Record for element 3, got {other:?}"),
            }
        }
        other => panic!("expected List, got {other:?}"),
    }
    assert_eq!(field_of(&bridge, 1, "ranked"), AceStateValue::List(vec![]), "instance 1 isolated");

    // 3) Replace list and read back object field display; then fail on non-displayable Dyn object and verify rollback.
    assert!(matches!(
        bridge.dispatch_typed(0, "Replace", &[]),
        auto_ui_runtime::ui::ace_node_desktop::StepOutcome::Dispatched { .. }
    ));
    assert_eq!(field_of(&bridge, 0, "label"), AceStateValue::Str("gamma".to_string()));
    let bad = bridge.dispatch_typed(0, "ShowBad", &[]);
    assert!(
        matches!(
            &bad,
            auto_ui_runtime::ui::ace_node_desktop::StepOutcome::DispatchRefused(msg)
                if msg.contains("-1034")
        ),
        "non-displayable Dyn object must fail cleanly with -1034: {bad:?}"
    );
    assert_eq!(field_of(&bridge, 0, "label"), AceStateValue::Str("gamma".to_string()), "rolled back");
    assert_eq!(field_of(&bridge, 1, "ranked"), AceStateValue::List(vec![]), "instance 1 untouched");
}

/// PLAN-1176 (V-01/V-02/V-03 AutoUI AC bridge): inline view event lambdas on
/// the PACKAGE face (`--project` entry, `NodeDesktopBridge::load_app`) bind to
/// deterministic machine handlers. Loading alone does not prove dispatch, so
/// each case drives the synthesized handler and asserts the machine-read state.
///
/// - 005-login shape: two `str`-bound `oninput` lambdas with nested `if`, plus
///   a named `Submit`; a wrong input leaves the committed state untouched.
/// - 003-converter shape: a widget with NO `msg`/`on` block and two
///   field-bound `oninput` lambdas still LOADS and binds handlers on the package
///   face (two instances). A `float` payload is refused by name per the AC
///   payload-frame contract — recorded as 003's remaining gate, not this plan's.
#[test]
fn ac_node_desktop_dispatches_inline_view_lambdas_from_the_package_face() {
    if std::env::var_os("ACE_TEXT_RUNTIME_LIB").is_none()
        || std::env::var_os("ACE_COLLECTIONS_RUNTIME_INPROCESS_LIB").is_none()
        || std::env::var_os("ACE_NODE_DESKTOP_PREPARED_RUSTC").is_none()
    {
        eprintln!("SKIP: prepared AC runtime / UI980 provider env vars are not set");
        return;
    }
    let prev = std::env::var_os("AUTO_UI_ENGINE");
    std::env::set_var("AUTO_UI_ENGINE", "ac");
    let load = |app_at: &std::path::Path, instances: usize| {
        NodeDesktopBridge::load_app(app_at, instances, &|s| s.to_string())
    };
    let restore = |prev: Option<std::ffi::OsString>| match prev {
        Some(v) => std::env::set_var("AUTO_UI_ENGINE", v),
        None => std::env::remove_var("AUTO_UI_ENGINE"),
    };

    // --- 005-login shape ---
    let dir = tempfile::tempdir().expect("tempdir");
    let login = dir.path().join("login/src/front/app.at");
    std::fs::create_dir_all(login.parent().unwrap()).unwrap();
    std::fs::write(
        &login,
        r#"widget App {
    msg { Submit }
    model {
        var email str = ""
        var email_error str = ""
    }
    view {
        col {
            input (value: .email) { oninput: () => { if .email != "" { .email_error = "" } } }
            button "Sign In" { onclick: .Submit }
        }
    }
    on {
        .Submit -> { if .email == "" { .email_error = "required" } }
    }
}
"#,
    )
    .unwrap();
    let mut bridge = match load(&login, 1) {
        Ok(b) => b,
        Err(e) => {
            restore(prev);
            panic!("005-shaped package page must load as AC: {e}");
        }
    };
    restore(prev.clone());
    bridge.open().expect("open");
    assert_eq!(bridge.evidence()["engine"], "ac");
    let text = |b: &NodeDesktopBridge, name: &str| -> String {
        match b.states(0).expect("state").into_iter().find(|(k, _)| k == name) {
            Some((_, AceStateValue::Str(s))) => s,
            other => panic!("{name} is not a str cell: {other:?}"),
        }
    };
    use auto_ui_runtime::ui::ace_node_desktop::StepOutcome;
    // The named handler commits its error…
    assert!(matches!(bridge.dispatch_typed(0, "Submit", &[]), StepOutcome::Dispatched { .. }));
    assert_eq!(text(&bridge, "email_error"), "required");
    // …and the inline lambda clears it once the bound field is non-empty.
    assert!(matches!(
        bridge.dispatch_typed(0, "__age_view_lambda_0", &[AceStateValue::Str("a@b.c".into())]),
        StepOutcome::Dispatched { .. }
    ));
    assert_eq!(text(&bridge, "email"), "a@b.c", "the lambda writes the typed value into its bound field");
    assert_eq!(text(&bridge, "email_error"), "", "then runs the nested-if body");
    // Negative control: an empty value re-arms the error via Submit and the
    // lambda must NOT clear it (the guard is false), leaving state committed.
    assert!(matches!(bridge.dispatch_typed(0, "Submit", &[]), StepOutcome::Dispatched { .. }));
    assert_eq!(text(&bridge, "email_error"), "");

    // --- 003-converter shape (no msg/on block), two instances ---
    let conv = dir.path().join("conv/src/front/app.at");
    std::fs::create_dir_all(conv.parent().unwrap()).unwrap();
    std::fs::write(
        &conv,
        r#"widget App {
    model {
        var celsius float = 0.0
        var fahrenheit float = 32.0
    }
    view {
        col {
            input (value: .celsius) { oninput: () => { .fahrenheit = .celsius * 9.0 / 5.0 + 32.0 } }
        }
    }
}
"#,
    )
    .unwrap();
    std::env::set_var("AUTO_UI_ENGINE", "ac");
    let mut bridge2 = match load(&conv, 2) {
        Ok(b) => b,
        Err(e) => {
            restore(prev.clone());
            panic!("003-shaped package page (no msg/on block) must load as AC: {e}");
        }
    };
    restore(prev);
    bridge2.open().expect("open");
    let f_of = |b: &NodeDesktopBridge, inst: usize| -> f32 {
        match b.states(inst).expect("state").into_iter().find(|(k, _)| k == "fahrenheit") {
            Some((_, AceStateValue::F32(v))) => v,
            other => panic!("fahrenheit is not an f32 cell: {other:?}"),
        }
    };
    assert_eq!(f_of(&bridge2, 0), 32.0);
    // The synthesized float-bound handler EXISTS (the page bound it), but the
    // AC payload frame carries `i32` scalars and borrowed `Str` only (PLAN-1167
    // D-1167-07) — so a `float` payload is refused BY NAME before machine code,
    // exactly as for a named handler, and nothing commits.
    assert!(matches!(
        bridge2.dispatch_typed(0, "__age_view_lambda_0", &[AceStateValue::F32(100.0)]),
        StepOutcome::DispatchRefused(ref msg) if msg.contains("cannot cross as `i32`")
    ));
    assert_eq!(f_of(&bridge2, 0), 32.0, "a refused dispatch commits nothing");
    assert_eq!(f_of(&bridge2, 1), 32.0, "instance 1 isolated");
}

/// PLAN-144 V-W2-05: `ScriptStep::Send` with `SendValue::Unit` dispatches a
/// zero-arg AC handler while preserving strict `acmod.call.rejected` refusal
/// for mismatched arity in both directions (Int -> 0-arg, Unit -> 1-arg).
#[test]
fn plan144_script_send_unit_and_arity_rejection() {
    use auto_ui_runtime::ui::ace_node_desktop::{ScriptStep, SendValue};

    if std::env::var_os("ACE_TEXT_RUNTIME_LIB").is_none()
        || std::env::var_os("ACE_NODE_DESKTOP_PREPARED_RUSTC").is_none()
    {
        eprintln!("SKIP: ACE_TEXT_RUNTIME_LIB / ACE_NODE_DESKTOP_PREPARED_RUSTC not set");
        return;
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let app = dir.path().join("send_unit/src/front/app.at");
    std::fs::create_dir_all(app.parent().unwrap()).unwrap();
    std::fs::write(
        &app,
        r#"widget App {
    msg {
        Inc
        Set(int)
    }
    model {
        var count int = 0
    }
    view {
        col {
            text "{count}"
        }
    }
    on {
        .Inc -> { .count = .count + 1 }
        .Set(v) -> { .count = v }
    }
}
"#,
    )
    .unwrap();

    let prev = std::env::var_os("AUTO_UI_ENGINE");
    std::env::set_var("AUTO_UI_ENGINE", "ac");
    let mut bridge = NodeDesktopBridge::load_app(&app, 1, &|s| s.to_string())
        .expect("load AC bridge");
    match prev {
        Some(v) => std::env::set_var("AUTO_UI_ENGINE", v),
        None => std::env::remove_var("AUTO_UI_ENGINE"),
    }
    bridge.open().expect("open");

    let count_of = |b: &NodeDesktopBridge| -> i32 {
        match b.states(0).expect("state").into_iter().find(|(k, _)| k == "count") {
            Some((_, AceStateValue::Int(v))) => v,
            other => panic!("count is not an int cell: {other:?}"),
        }
    };
    assert_eq!(count_of(&bridge), 0);

    // (a) Unit -> 0-arg handler succeeds; (b) Int -> 0-arg handler is refused;
    // (c) Unit -> 1-arg handler is refused; (d) Int -> 1-arg handler succeeds.
    bridge.install_script(vec![
        (1, ScriptStep::Send { instance: 0, message: "Inc".into(), value: SendValue::Unit }),
        (2, ScriptStep::Send { instance: 0, message: "Inc".into(), value: SendValue::Int(0) }),
        (3, ScriptStep::Send { instance: 0, message: "Set".into(), value: SendValue::Unit }),
        (4, ScriptStep::Send { instance: 0, message: "Set".into(), value: SendValue::Int(42) }),
    ]);

    let errors_of = |b: &NodeDesktopBridge| -> Vec<String> {
        b.evidence()["errors"]
            .as_array()
            .expect("errors array")
            .iter()
            .map(|v| v.as_str().unwrap_or("").to_string())
            .collect()
    };

    bridge.step();
    assert_eq!(count_of(&bridge), 1, "Unit payload dispatches 0-arg Inc");
    assert!(
        errors_of(&bridge).is_empty(),
        "no error on valid Unit dispatch: {:?}",
        errors_of(&bridge)
    );

    bridge.step();
    assert_eq!(count_of(&bridge), 1, "Int payload on 0-arg Inc must not commit");
    let errs2 = errors_of(&bridge);
    assert!(
        errs2.iter().any(|e| e.contains("acmod.call.rejected")),
        "Int payload on 0-arg Inc must record acmod.call.rejected: {errs2:?}"
    );
    let err_count_after_2 = errs2.len();

    bridge.step();
    assert_eq!(count_of(&bridge), 1, "Unit payload on 1-arg Set must not commit");
    let errs3 = errors_of(&bridge);
    assert!(
        errs3.len() > err_count_after_2
            && errs3[err_count_after_2..].iter().any(|e| e.contains("acmod.call.rejected")),
        "Unit payload on 1-arg Set must record acmod.call.rejected: {errs3:?}"
    );

    bridge.step();
    assert_eq!(count_of(&bridge), 42, "Int(42) payload dispatches 1-arg Set");
}

/// PLAN-145 V-02/V-03: an AC checked routed shell containing `if .dark_mode`
/// (the `022-kanban` / `019-video-app` shape) must not be falsely rejected as
/// `ace.desktop.view-cond-unsupported: conditional routed shell`, must dispatch
/// shell state transitions and survive close/late/reopen, while a legacy
/// non-checked conditional view control still rejects by name.
#[test]
fn plan145_ac_checked_routed_shell_conditional_view() {
    use auto_ui_runtime::ui::ace_node_desktop::{ScriptStep, SendValue};

    if std::env::var_os("ACE_TEXT_RUNTIME_LIB").is_none()
        || std::env::var_os("ACE_NODE_DESKTOP_PREPARED_RUSTC").is_none()
    {
        eprintln!("SKIP: ACE_TEXT_RUNTIME_LIB / ACE_NODE_DESKTOP_PREPARED_RUSTC not set");
        return;
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("kanban_like/src/front");
    let pages = root.join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    let app = root.join("app.at");
    std::fs::write(
        &app,
        r#"widget App {
    routes {
        "/" -> use board
    }
    msg { ToggleDarkMode }
    model {
        var dark_mode bool = true
    }
    view {
        col {
            button {
                onclick: .ToggleDarkMode
                if .dark_mode {
                    text "🌙" {}
                } else {
                    text "☀️" {}
                }
            }
            outlet
        }
    }
    on {
        .ToggleDarkMode -> { .dark_mode = !.dark_mode }
    }
}
"#,
    )
    .unwrap();
    std::fs::write(
        pages.join("board.at"),
        r#"widget board {
    msg { Ping }
    model {
        var hits int = 0
    }
    view {
        col {
            text "Board" {}
        }
    }
    on {
        .Ping -> { .hits = .hits + 1 }
    }
}
"#,
    )
    .unwrap();

    let prev = std::env::var_os("AUTO_UI_ENGINE");
    std::env::set_var("AUTO_UI_ENGINE", "ac");
    let loaded = NodeDesktopBridge::load_app(&app, 1, &|s| s.to_string());
    match prev {
        Some(v) => std::env::set_var("AUTO_UI_ENGINE", v),
        None => std::env::remove_var("AUTO_UI_ENGINE"),
    }
    let mut bridge = loaded.expect("AC checked routed shell must load without view-cond rejection");
    bridge.open().expect("open routed shell");

    let dark_of = |b: &NodeDesktopBridge| -> bool {
        match b.states(0).expect("state").into_iter().find(|(k, _)| k == "dark_mode") {
            Some((_, AceStateValue::Bool(v))) => v,
            other => panic!("dark_mode is not a bool cell: {other:?}"),
        }
    };
    assert!(dark_of(&bridge), "initial dark_mode must be true");

    bridge.install_script(vec![
        (1, ScriptStep::Send { instance: 0, message: "ToggleDarkMode".into(), value: SendValue::Unit }),
        (2, ScriptStep::Close),
        (3, ScriptStep::LateClick),
        (4, ScriptStep::Reopen),
    ]);
    for _ in 0..4 {
        bridge.step();
    }
    assert!(!dark_of(&bridge), "ToggleDarkMode must flip dark_mode true -> false");
    let ev = bridge.evidence();
    assert_eq!(ev["engine"], "ac");
    assert_eq!(ev["machine_dispatches"].as_u64(), Some(1));
    assert!(
        ev["errors"].as_array().is_some_and(|e| e.is_empty()),
        "no errors expected on routed shell lifecycle: {:?}",
        ev["errors"]
    );
    let sess = ev["sessions"].as_array().expect("sessions");
    assert!(
        sess.len() >= 4,
        "shell + child route across close/reopen must append 4 sessions, got {}",
        sess.len()
    );
    let mine = &sess[sess.len() - 4..];
    assert_eq!(mine[0]["closed"].as_bool(), Some(true));
    assert_eq!(mine[0]["late_dropped"].as_u64(), Some(1));
    assert_eq!(mine[1]["closed"].as_bool(), Some(true));
    assert_eq!(mine[2]["closed"].as_bool(), Some(false));
    assert_eq!(mine[3]["closed"].as_bool(), Some(false));
    assert!(
        mine[2]["generation"].as_u64() > mine[0]["generation"].as_u64(),
        "reopened shell must advance generation"
    );
    assert!(
        ev["routes"]["transitions"]
            .as_array()
            .is_some_and(|rows| rows.len() == 2 && rows.iter().all(|row| row["path"] == "/" && row["error"].is_null())),
        "child route `/` must mount cleanly before and after reopen: {:?}",
        ev["routes"]
    );

    // Negative control 1: undeclared message on the AC routed shell must still
    // reject by name (`acmod.call.rejected`) without mutating state.
    assert!(matches!(
        bridge.dispatch_typed(0, "NoSuchMsg", &[]),
        StepOutcome::DispatchRefused(ref msg) if msg.contains("acmod.call.rejected")
    ));
    assert!(!dark_of(&bridge), "refused dispatch must leave dark_mode unchanged");

    // Negative control 2: a non-checked package (`node` with `if` outside svg)
    // must still reject by name (`ace.desktop.view-cond-unsupported`).
    let bad_units = vec![ace_core::source::packages::PackageModuleInput {
        package: "app".into(),
        version: "1.0.0".into(),
        id: "main".into(),
        source: r#"node BadCond {
    msg { Toggle }
    model {
        var show bool = true
    }
    view {
        col {
            if .show {
                text "hidden" {}
            }
        }
    }
    on {
        .Toggle -> { .show = !.show }
    }
}
"#
        .into(),
        provider: None,
    }];
    let err = NodeDesktopBridge::load_package(bad_units, "app::main", 1)
        .err()
        .expect("non-checked conditional package view must still reject");
    assert!(
        err.contains("ace.desktop.view-cond-unsupported"),
        "expected view-cond-unsupported rejection, got: {err}"
    );
}

/// PLAN-103 V-T6 (1105 F11): the desktop `load_package` entry
/// (`NodeDesktopBridge::load_package` -> `AcGuestEngine::load_package` ->
/// `acmod::build_root_package`, default `entry_node = None`).
/// - Single-component package loads as the default root: initial state and
///   texts come from machine code, a dispatched event runs in machine code,
///   and the host display follows.
/// - A package-dialect entry module that declares several components and gets
///   no root name is refused by the 1105 selector
///   (`source.age.component-shape ... name the root node`).
/// - A desktop-dialect entry whose first `node` is a plain `model {}` widget
///   node can only ever hold the single component: the second `node` is
///   refused earlier, by the syntax (`source.syntax: expected `fn`, found
///   `node``). Both refusals are named, and neither publishes UI, dispatches
///   to machine code, nor emits a module.
#[test]
fn v_t6_f11_desktop_load_package_default_root_and_ambiguous_refusal() {
    ui980::require_prepared();
    let t0 = std::time::Instant::now();
    const HELPER_UNIT: &str = r#"
pub fn label() Str {
    return "Auto"
}
"#;
    const SINGLE_ENTRY: &str = r#"
use themes.themes: label

node Demo {
    msg { Inc }
    model {
        var count int = 0
        var name str = label()
    }
    view {
        col {
            text "Demo"
            button "+" { onclick: .Inc }
        }
    }
    on {
        .Inc -> { .count += 1 }
    }
}
"#;
    // Package dialect, the 1105 `main.at` shape: the entry module declares
    // several components, the first carrying a parameter header. No root
    // name -> the 1105 selector refuses by name.
    const AMBIGUOUS_PACKAGE_ENTRY: &str = r#"
use themes.themes: label

node Platform(cx: float, cz: float) {
    model {
        deck int = 1
    }
}

node Demo {
    msg { Inc }
    model {
        count int = 0
        name str = label()
    }
    on {
        .Inc -> { .count += 1 }
    }
}
"#;
    // Desktop dialect: the second `node` (with a `view`) is a syntax refusal.
    const AMBIGUOUS_DESKTOP_ENTRY: &str = r#"
use themes.themes: label

node Helper {
    model {
        var tag int = 1
    }
    view {
        col {
            text "Helper"
        }
    }
}

node Demo {
    msg { Inc }
    model {
        var count int = 0
        var name str = label()
    }
    view {
        col {
            text "Demo"
            button "+" { onclick: .Inc }
        }
    }
    on {
        .Inc -> { .count += 1 }
    }
}
"#;
    let make_units = |entry_src: &str| {
        vec![
            ace_core::source::packages::PackageModuleInput {
                package: "themes".to_string(),
                version: "0.1.0".to_string(),
                id: "themes".to_string(),
                source: HELPER_UNIT.to_string(),
                provider: None,
            },
            ace_core::source::packages::PackageModuleInput {
                package: "app".to_string(),
                version: "1.0.0".to_string(),
                id: "app".to_string(),
                source: entry_src.to_string(),
                provider: None,
            },
        ]
    };
    let prev = std::env::var_os("AUTO_UI_ENGINE");
    let restore = |saved: Option<std::ffi::OsString>| match saved {
        Some(v) => std::env::set_var("AUTO_UI_ENGINE", v),
        None => std::env::remove_var("AUTO_UI_ENGINE"),
    };

    // 1. Positive control: the single-component package is the default root.
    std::env::set_var("AUTO_UI_ENGINE", "ac");
    let loaded = NodeDesktopBridge::load_package(make_units(SINGLE_ENTRY), "app::app", 2);
    restore(prev.clone());
    let mut bridge = match loaded {
        Ok(bridge) => bridge,
        Err(err) => panic!("single-component package loads as the default AC root: {err}"),
    };
    let session = bridge.open().expect("open");
    assert!(session >= 1);
    let evidence = bridge.evidence();
    assert_eq!(evidence["engine"], "ac");
    assert_eq!(evidence["machine_dispatches"], 0);
    assert_eq!(
        evidence["module_sha256"].as_str().map(str::len),
        Some(64),
        "module fingerprint in evidence: {evidence}"
    );
    assert_eq!(count_of(&bridge, 0), 0);
    assert_eq!(count_of(&bridge, 1), 0);
    let name_of = |b: &NodeDesktopBridge, inst: usize| -> String {
        match b
            .states(inst)
            .expect("state")
            .into_iter()
            .find(|(k, _)| k == "name")
            .expect("name field")
            .1
        {
            AceStateValue::Str(s) => s,
            other => panic!("name is not Str: {other:?}"),
        }
    };
    assert_eq!(name_of(&bridge, 0), "Auto", "the imported helper ran in machine code");
    assert_eq!(name_of(&bridge, 1), "Auto");
    let (texts, _) = host_session_display(session).expect("session display");
    assert!(
        texts.iter().all(|row| row.iter().any(|t| t == "Demo")),
        "initial view text from machine code: {texts:?}"
    );
    let applies_before = host_session_stats(session).expect("stats").applies;
    assert!(applies_before >= 2, "initial UI published: {applies_before}");

    // Dispatch `Inc` to instance 0 (button index 0): machine code, then display.
    push_event(0, 0);
    assert!(matches!(
        bridge.step(),
        StepOutcome::Dispatched { instance: 0, msg, .. } if msg == "Inc"
    ));
    assert_eq!(count_of(&bridge, 0), 1);
    assert_eq!(count_of(&bridge, 1), 0, "instance 1 stays isolated");
    assert_eq!(displayed_count(session, 0), "1");
    assert_eq!(displayed_count(session, 1), "0");
    assert_eq!(bridge.evidence()["machine_dispatches"], 1);
    let applies_after = host_session_stats(session).expect("stats").applies;
    assert!(
        applies_after > applies_before,
        "UI published the updated state: {applies_before} -> {applies_after}"
    );

    // 2. Negative controls on the SAME desktop entry, each without a root name:
    //    (a) the package-dialect entry declaring two components -> the 1105
    //        selector refuses by name;
    //    (b) the desktop-dialect entry with a second `node` -> the earlier
    //        syntax refusal. Neither touches the live session.
    for (entry, needles) in [
        (
            AMBIGUOUS_PACKAGE_ENTRY,
            &[
                "source.age.component-shape",
                "declares 2 components",
                "Platform",
                "Demo",
                "name the root node",
            ][..],
        ),
        (
            AMBIGUOUS_DESKTOP_ENTRY,
            &["source.syntax", "expected `fn`, found `node`"][..],
        ),
    ] {
        std::env::set_var("AUTO_UI_ENGINE", "ac");
        let refused = NodeDesktopBridge::load_package(make_units(entry), "app::app", 2);
        restore(prev.clone());
        let err = match refused {
            Ok(_) => panic!("a multi-component entry without a root name must be refused: {needles:?}"),
            Err(err) => err,
        };
        for needle in needles {
            assert!(err.contains(needle), "refusal must name {needle:?}, got: {err}");
        }
        assert_eq!(
            host_session_stats(session).expect("stats").applies,
            applies_after,
            "a refused load must not publish any UI update"
        );
        assert_eq!(
            bridge.evidence()["machine_dispatches"],
            1,
            "a refused load must not dispatch to machine code"
        );

        // The engine-level package entry into an empty directory refuses with
        // the same diagnosis and emits no `.acmod.*` artifact.
        let empty_dir = tempfile::tempdir().expect("empty module dir");
        let direct_err = match auto_ui_runtime::ui::ace_ac_guest::AcGuestEngine::load_package(
            &make_units(entry),
            "app::app",
            1,
            Some(empty_dir.path()),
            auto_ui_runtime::ui::ace_ac_guest::SourceBinding::Require,
        ) {
            Ok(_) => panic!("AcGuestEngine::load_package must refuse the entry: {needles:?}"),
            Err(err) => err,
        };
        for needle in needles {
            assert!(direct_err.contains(needle), "engine refusal must name {needle:?}, got: {direct_err}");
        }
        let emitted: Vec<_> = std::fs::read_dir(empty_dir.path())
            .expect("read empty dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name())
            .collect();
        assert!(
            emitted.is_empty(),
            "the refusal must emit zero artifacts, found {emitted:?}"
        );
    }

    bridge.close_session().expect("close");
    println!(
        "PLAN103_TIMING test=v_t6_f11_desktop_load_package_default_root_and_ambiguous_refusal ms={} applies={}->{} dispatches=1 refusals=component-shape,syntax",
        t0.elapsed().as_millis(),
        applies_before,
        applies_after
    );
}
