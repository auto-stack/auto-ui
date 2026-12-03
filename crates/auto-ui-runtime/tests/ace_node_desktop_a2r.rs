//! PLAN-1074 T-02 (W3): the A2R guest arm of the Node desktop bridge.
//!
//! The 002-derived Node Counter runs as **generated Rust** behind the same
//! window/session/evidence machinery the AV and AC arms use. Every
//! expectation is an independent oracle: the 0→1→0→0 trajectory, two
//! instances at 2:1, the display model the ui980 lane really received, and
//! — what tells this arm apart from a host that merely reads the AV engine
//! — a counter of the handler calls that reached the Rust module.
//!
//! Preparation (never inside a case): the ui980 provider
//! (`ace_node_desktop_window --prep-only`, `ACE_NODE_DESKTOP_PREPARED_RUSTC`)
//! and the module pair (`ace_a2r_module_build`, `target/ace-a2r-mod/`).
//! The daily case loads the published pair; it never invokes rustc.

#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/ui980.rs"]
mod ui980;

use auto_ui_runtime::ui::ace_node_desktop::{
    host_session_display, host_session_stats, push_event, NodeDesktopBridge, StepOutcome,
};
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;
use std::path::{Path, PathBuf};

/// Button declaration order (the fixture's): 0=`-`(Dec), 1=Reset, 2=`+`(Inc).
const TARGET_DEC: usize = 0;
const TARGET_RESET: usize = 1;
const TARGET_INC: usize = 2;

fn counter_fixture() -> (String, String) {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let at = manifest.join("../../examples/ui/ace-node-counter/src/front/app.at");
    let src = std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("counter readable: {e}"));
    let path = at.to_string_lossy().to_string();
    (src, path)
}

fn module_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("AUTO_UI_A2RMOD_DIR") {
        return PathBuf::from(dir);
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ace-a2r-mod")
}

fn load_counter(module_dir: &Path, instances: usize) -> NodeDesktopBridge {
    let (src, path) = counter_fixture();
    NodeDesktopBridge::load_a2r(&src, &path, instances, Some(module_dir))
        .expect("the counter loads as A2R")
}

fn theme_counter_fixture() -> (String, String) {
    let at = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plan1074/theme-counter.at");
    let src = std::fs::read_to_string(&at).expect("theme counter readable");
    (src, at.to_string_lossy().to_string())
}

fn load_theme_counter(module_dir: &Path, instances: usize) -> NodeDesktopBridge {
    let (src, path) = theme_counter_fixture();
    NodeDesktopBridge::load_a2r(&src, &path, instances, Some(module_dir))
        .expect("the theme counter loads as A2R")
}

/// The prepared form the product window hands the bridge for an original
/// page (`use`/placeholder rewrites).
fn prepared_page(page: &Path) -> (String, String) {
    let src = std::fs::read_to_string(page).expect("page readable");
    let mut root = page.to_path_buf();
    while !root.join("pac.at").is_file() {
        if !root.pop() {
            break;
        }
    }
    let prepared = auto_ui_runtime::ui::ace_source_prep::prepare_component_source(&root, &src)
        .expect("page prepares");
    (prepared.source, page.to_string_lossy().to_string())
}

fn load_original(page: &str, sub: &str, instances: usize) -> NodeDesktopBridge {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join(page);
    let (src, path) = prepared_page(&page);
    let dir = module_dir().join(sub);
    NodeDesktopBridge::load_a2r(&src, &path, instances, Some(&dir))
        .expect("the original page loads as A2R")
}

fn state_of(bridge: &NodeDesktopBridge, instance: usize, name: &str) -> AceStateValue {
    bridge
        .states(instance)
        .unwrap_or_else(|| panic!("instance {instance} live"))
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v)
        .unwrap_or_else(|| panic!("no `{name}` field on instance {instance}"))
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
    host_session_display(session)
        .expect("session display")
        .0
        .get(instance)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .next()
        .unwrap_or_default()
}

#[test]
fn a2r_node_desktop_counter_runs_in_generated_rust() {
    ui980::require_prepared();
    let dir = module_dir();
    assert!(
        dir.join("app.a2rmod.json").is_file() && dir.join("app.a2rmod.dll").is_file(),
        "PREPARATION_REQUIRED: build the module pair with `cargo run -p auto-ui-runtime --features ace-bridge --example ace_a2r_module_build`"
    );
    let mut bridge = load_counter(&dir, 2);
    let session = bridge.open().expect("open");
    assert!(session >= 1);

    // Initial state and texts come from the Rust module (init + thunks).
    assert_eq!(count_of(&bridge, 0), 0);
    assert_eq!(count_of(&bridge, 1), 0);
    let (texts, _) = host_session_display(session).expect("session display");
    assert_eq!(
        texts,
        vec![vec!["Counter".to_string()], vec!["Counter".to_string()]]
    );
    let evidence = bridge.evidence();
    assert_eq!(evidence["engine"], "a2r");
    assert_eq!(
        evidence["module_sha256"].as_str().map(|s| s.len()),
        Some(64),
        "the module fingerprint is in the evidence: {evidence}"
    );
    assert_eq!(
        evidence["guest_dispatches"], 0,
        "nothing was dispatched yet"
    );
    let applies_before = host_session_stats(session).unwrap().applies;
    assert!(applies_before >= 4, "initial FFI applies: {applies_before}");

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

    // Two instances at 2:1: i0 Inc×2, i1 Inc×1 — one module copy per
    // instance, each with its own statics.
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

    // The host's display model equals the module state (real FFI submits).
    assert_eq!(displayed_count(session, 0), "Counter");
    let applies_after = host_session_stats(session).unwrap().applies;
    assert!(
        applies_after > applies_before,
        "event-driven applies: {applies_before} -> {applies_after}"
    );
    // Six events, six handler calls in the generated Rust — a host that
    // filled the state from anywhere else cannot show this number.
    assert_eq!(bridge.evidence()["guest_dispatches"], 6);
    assert!(bridge.errors.is_empty(), "errors: {:?}", bridge.errors);
}

#[test]
fn a2r_node_desktop_str_and_bool_cells_read_back() {
    ui980::require_prepared();
    let dir = module_dir();
    assert!(
        dir.join("theme-counter.a2rmod.json").is_file(),
        "PREPARATION_REQUIRED: build the module pair with `cargo run -p auto-ui-runtime --features ace-bridge --example ace_a2r_module_build`"
    );
    let mut bridge = load_theme_counter(&dir, 1);
    let session = bridge.open().expect("open");

    // Initial values come from the module: int/str/bool cells + static text.
    assert_eq!(count_of(&bridge, 0), 0);
    assert_eq!(
        state_of(&bridge, 0, "theme_name"),
        AceStateValue::Str("Auto".to_string())
    );
    assert_eq!(
        state_of(&bridge, 0, "dark_mode"),
        AceStateValue::Bool(false)
    );
    let (texts, _) = host_session_display(session).expect("session display");
    assert_eq!(texts[0], vec!["Count: 0".to_string()]);

    // Button order: 0=Dec, 1=Inc, 2=ToggleDark, 3=Auto, 4=Solarized.
    push_event(0, 1);
    bridge.step();
    assert_eq!(count_of(&bridge, 0), 1, "Inc");
    let (texts, _) = host_session_display(session).expect("session display");
    assert_eq!(texts[0], vec!["Count: 1".to_string()], "f-string text");
    push_event(0, 0);
    bridge.step();
    assert_eq!(count_of(&bridge, 0), 0, "Dec");
    push_event(0, 2);
    bridge.step();
    assert_eq!(
        state_of(&bridge, 0, "dark_mode"),
        AceStateValue::Bool(true),
        "ToggleDark"
    );
    push_event(0, 4);
    bridge.step();
    assert_eq!(
        state_of(&bridge, 0, "theme_name"),
        AceStateValue::Str("Solarized".to_string()),
        "UseSolarized"
    );
    push_event(0, 3);
    bridge.step();
    assert_eq!(
        state_of(&bridge, 0, "theme_name"),
        AceStateValue::Str("Auto".to_string()),
        "UseAuto"
    );
    assert_eq!(bridge.evidence()["guest_dispatches"], 5);
    assert!(bridge.errors.is_empty(), "errors: {:?}", bridge.errors);
}

#[test]
fn a2r_node_desktop_original_001_runs() {
    ui980::require_prepared();
    let dir = module_dir().join("001");
    assert!(
        dir.join("app.a2rmod.json").is_file(),
        "PREPARATION_REQUIRED: build the module pairs with `cargo run -p auto-ui-runtime --features ace-bridge --example ace_a2r_module_build`"
    );
    let mut bridge = load_original(
        "../../examples/ui/001-helloworld/src/front/app.at",
        "001",
        1,
    );
    let session = bridge.open().expect("open");
    let (texts, _) = host_session_display(session).expect("session display");
    assert_eq!(texts[0], vec!["Hello, World!".to_string()]);
    assert_eq!(
        state_of(&bridge, 0, "theme_name"),
        AceStateValue::Str("Auto".to_string())
    );
    assert_eq!(
        state_of(&bridge, 0, "dark_mode"),
        AceStateValue::Bool(false)
    );
    assert_eq!(bridge.evidence()["engine"], "a2r");
    assert_eq!(bridge.evidence()["guest_dispatches"], 0);
    assert!(bridge.errors.is_empty(), "errors: {:?}", bridge.errors);
}

#[test]
fn a2r_node_desktop_original_002_runs() {
    ui980::require_prepared();
    let dir = module_dir().join("002");
    assert!(
        dir.join("app.a2rmod.json").is_file(),
        "PREPARATION_REQUIRED: build the module pairs with `cargo run -p auto-ui-runtime --features ace-bridge --example ace_a2r_module_build`"
    );
    let mut bridge = load_original("../../examples/ui/002-counter/src/front/app.at", "002", 1);
    let session = bridge.open().expect("open");
    let (texts, _) = host_session_display(session).expect("session display");
    assert_eq!(texts[0], vec!["Counter: 0".to_string()]);

    // Original 002 buttons: 0=`-`(inline lambda), 1=Reset, 2=`+`, 3=Auto,
    // 4=Solarized, 5=ToggleMode. The count buttons are inline view lambdas.
    push_event(0, 2);
    bridge.step();
    push_event(0, 2);
    bridge.step();
    assert_eq!(count_of(&bridge, 0), 2, "Inc×2");
    let (texts, _) = host_session_display(session).expect("session display");
    assert_eq!(texts[0], vec!["Counter: 2".to_string()], "f-string");
    push_event(0, 1);
    bridge.step();
    assert_eq!(count_of(&bridge, 0), 0, "Reset");
    push_event(0, 5);
    bridge.step();
    assert_eq!(
        state_of(&bridge, 0, "dark_mode"),
        AceStateValue::Bool(true),
        "ToggleMode"
    );
    push_event(0, 4);
    bridge.step();
    assert_eq!(
        state_of(&bridge, 0, "theme_name"),
        AceStateValue::Str("Solarized".to_string()),
        "UseSolarized"
    );
    assert_eq!(bridge.evidence()["guest_dispatches"], 5);
    assert!(bridge.errors.is_empty(), "errors: {:?}", bridge.errors);
}

#[test]
fn a2r_node_desktop_refuses_a_module_its_receipt_does_not_describe() {
    ui980::require_prepared();
    let dir = module_dir();
    // A copy whose receipt names another source must be refused by name
    // before any UI effect.
    let scratch = std::env::temp_dir().join(format!("plan1074-a2r-bind-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).expect("scratch");
    std::fs::copy(dir.join("app.a2rmod.dll"), scratch.join("app.a2rmod.dll")).expect("dll copy");
    let receipt = std::fs::read_to_string(dir.join("app.a2rmod.json")).expect("receipt");
    let forged = receipt.replace(
        &format!(
            "\"source_sha256\": \"{}\"",
            receipt
                .split("\"source_sha256\": \"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or("")
        ),
        "\"source_sha256\": \"0000000000000000000000000000000000000000000000000000000000000000\"",
    );
    std::fs::write(scratch.join("app.a2rmod.json"), forged).expect("forged receipt");
    let (src, path) = counter_fixture();
    let error = match NodeDesktopBridge::load_a2r(&src, &path, 1, Some(&scratch)) {
        Ok(_) => panic!("a module built from another source must be refused"),
        Err(error) => error,
    };
    assert!(
        error.contains("built from another source"),
        "named refusal: {error}"
    );
    let _ = std::fs::remove_dir_all(&scratch);
}

/// The package lane (entry + `use`d units) builds, loads and serves state and
/// text. Explicit build lane: it invokes rustc, so it is `#[ignore]`d for the
/// daily tier.
#[test]
#[ignore = "explicit build lane: invokes rustc"]
fn plan1074_package_module_builds_and_loads() {
    use ace_core::source::packages::PackageModuleInput;
    use auto_ui_runtime::ui::ace_a2r_guest::{A2rGuestEngine, SourceBinding};

    let helper = "pub fn label(n int) str { return \"x\" }
";
    let app = "use helper.label
node C {
    msg { Inc }
    model { var count int = 0 }
    view { text label(count) }
    on { .Inc -> { .count += 1 } }
}
";
    let units = vec![
        PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: app.into(),
            provider: None,
        },
        PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "helper".into(),
            source: helper.into(),
            provider: None,
        },
    ];
    let dir = std::env::temp_dir().join(format!("plan1074-pkg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    auto_ui_runtime::ui::ace_a2r_guest::build_package_module(&units, "app::app", &dir)
        .expect("package module builds");
    let mut engine =
        A2rGuestEngine::load_package(&units, "app::app", 1, Some(&dir), SourceBinding::Require)
            .expect("package module loads");
    assert_eq!(
        engine.read_all("i0"),
        Some(vec![("count".to_string(), AceStateValue::Int(0))])
    );
    assert_eq!(engine.read_texts("i0"), Some(vec!["x".to_string()]));
    let (outcome, texts) = engine.dispatch("i0", "Inc", None).expect("dispatch");
    match outcome {
        auto_ui_runtime::ui::ace_state_bridge::DispatchOutcome::Delivered(states) => {
            assert_eq!(states, vec![("count".to_string(), AceStateValue::Int(1))]);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
    assert_eq!(texts, Some(vec!["x".to_string()]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// PLAN-142 V-03: a package entry with static scene values keeps them through
/// the package front door. The DLL built by the real `build_package_module`
/// exports one `a2r.scene.<ordinal>.v1` per checked `EventSceneValue`, in
/// compiler registration (declaration) order; each call decodes from the
/// generator's `f32` bit pattern to the authored source literal. Explicit build
/// lane: it invokes rustc, so it is `#[ignore]`d for the daily tier.
#[test]
#[ignore = "explicit build lane: invokes rustc"]
fn plan142_package_module_exports_scene_values() {
    use ace_core::source::age_h0::LegacyWidgetAlias;
    use ace_core::source::age_package::compile_age_package_event_program;
    use ace_core::source::ast::TypeWord;
    use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};

    struct DirGuard(PathBuf);
    impl Drop for DirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    // No model/msg/on: `append_static_scene_reads` runs for a static hierarchy
    // node under the existing `PACKAGE_CAPABILITIES` (no external assets).
    // All six authored coordinates are distinct non-zero dyadic floats so any
    // reordering, zero-fill, or error-sentinel truncation fails immediately.
    let app = "node Main {
    view-2d {
        group2d root {
            position: (20.0, 12.5)
            group2d child {
                position: (-3.25, 7.5)
                shape2d leaf {
                    kind: quad
                    position: (5.0, -1.5)
                    size: (10.0, 10.0)
                }
            }
        }
    }
}
";
    let units = vec![PackageModuleInput {
        package: "app".into(),
        version: "1.0.0".into(),
        id: "app".into(),
        source: app.into(),
        provider: None,
    }];
    let caps: Vec<String> = ["ac.runtime.text.v1", "json.value/1", PACKAGES_CAPABILITY]
        .iter()
        .map(|c| c.to_string())
        .collect();
    let checked = compile_age_package_event_program(
        &units,
        "app::app",
        LegacyWidgetAlias::Accept,
        &caps,
        None,
        true,
    )
    .expect("scene package compiles under existing PACKAGE_CAPABILITIES");

    // Independent oracle: authored source literals paired with compiler
    // registration coordinates (row, attr, axis).
    let expected: [(&str, &str, usize, f32); 6] = [
        ("0:root", "position", 0, 20.0),
        ("0:root", "position", 1, 12.5),
        ("1:child", "position", 0, -3.25),
        ("1:child", "position", 1, 7.5),
        ("2:leaf", "position", 0, 5.0),
        ("2:leaf", "position", 1, -1.5),
    ];
    assert_eq!(
        checked.scene_values.len(),
        expected.len(),
        "compiler registers one EventSceneValue per authored coordinate"
    );

    let dir = std::env::temp_dir().join(format!("plan142-scene-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _cleanup = DirGuard(dir.clone());

    let dll = auto_ui_runtime::ui::ace_a2r_guest::build_package_module(&units, "app::app", &dir)
        .expect("scene package module builds");
    unsafe {
        let lib = libloading::Library::new(&dll).expect("scene module loads");
        let init: libloading::Symbol<unsafe extern "C" fn() -> i32> =
            lib.get(b"a2r.init.v1\0").expect("a2r.init.v1 is exported");
        assert_eq!(init(), 0, "a2r.init.v1 succeeds");

        for (ordinal, (entry, &(exp_row, exp_attr, exp_axis, exp_value))) in
            checked.scene_values.iter().zip(expected.iter()).enumerate()
        {
            assert_eq!(entry.row, exp_row, "ordinal {ordinal} row");
            assert_eq!(entry.attr, exp_attr, "ordinal {ordinal} attr");
            assert_eq!(entry.axis, Some(exp_axis), "ordinal {ordinal} axis");
            assert_eq!(entry.ty, TypeWord::Float, "ordinal {ordinal} type");

            let symbol = format!("a2r.scene.{ordinal}.v1\0");
            let read: libloading::Symbol<unsafe extern "C" fn() -> i64> = lib
                .get(symbol.as_bytes())
                .unwrap_or_else(|e| panic!("{exp_row}.{exp_attr}[{exp_axis}] ({symbol:?}) is exported: {e}"));
            let raw = read();
            assert_ne!(
                raw,
                i64::MIN,
                "{exp_row}.{exp_attr}[{exp_axis}] evaluator returned error sentinel"
            );
            let bits = u32::try_from(raw).unwrap_or_else(|_| {
                panic!("{exp_row}.{exp_attr}[{exp_axis}] returned out-of-range f32 bit pattern: {raw}")
            });
            let actual = f32::from_bits(bits);
            assert_eq!(
                actual.to_bits(),
                exp_value.to_bits(),
                "{exp_row}.{exp_attr}[{exp_axis}] reads back exact source literal bits ({actual} vs {exp_value})"
            );
        }

        let extra = format!("a2r.scene.{}.v1\0", checked.scene_values.len());
        assert!(
            lib.get::<libloading::Symbol<()>>(extra.as_bytes()).is_err(),
            "no extra scene read `{extra}` is exported"
        );
    }
}

/// PLAN-1217 (Track 2 / Design 69 r2): recursive `TreeNode { children List<TreeNode> }`
/// package builds, loads via `A2rGuestEngine::load_package`, dispatches both
/// unit-arg (`Expand`) and borrowed `str`-arg (`Select(str)`) handlers across
/// the 2-word carrier boundary, and reads back state cleanly.
#[test]
#[ignore = "explicit build lane: invokes rustc"]
fn plan1217_a2r_recursive_treenode_and_str_handler_dispatch() {
    use ace_core::source::packages::PackageModuleInput;
    use auto_ui_runtime::ui::ace_a2r_guest::{A2rGuestEngine, SourceBinding};

    let tree_util = r#"
pub type TreeNode {
    id str
    label str
    children List<TreeNode>
}
"#;
    let app = r#"
use tree_util.tree_util: TreeNode

fn count_node(n TreeNode) int {
    var total int = 1
    var i int = 0
    for i < n.children.len() {
        total = total + count_node(n.children[i])
        i = i + 1
    }
    return total
}

node TreeApp {
    msg { Count, Select(str) }
    model {
        var nodes List<TreeNode> = [
            { id: "src", label: "src", children: [
                { id: "main", label: "main.at", children: [] },
                { id: "sub", label: "sub", children: [
                    { id: "leaf", label: "leaf.at", children: [] }
                ] }
            ] }
        ]
        var count int = 0
        var selected str = ""
    }
    view { text f"${selected}:${count}" }
    on {
        .Count -> { .count = count_node(.nodes[0]) }
        .Select(id) -> { .selected = id }
    }
}
"#;
    let units = vec![
        PackageModuleInput {
            package: "tree_util".into(),
            version: "1.0.0".into(),
            id: "tree_util".into(),
            source: tree_util.into(),
            provider: None,
        },
        PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: "app".into(),
            source: app.into(),
            provider: None,
        },
    ];
    let dir = std::env::temp_dir().join(format!("plan1217-a2r-tree-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    auto_ui_runtime::ui::ace_a2r_guest::build_package_module(&units, "app::app", &dir)
        .expect("recursive tree package module builds");
    let mut engine =
        A2rGuestEngine::load_package(&units, "app::app", 1, Some(&dir), SourceBinding::Require)
            .expect("recursive tree package module loads");

    let (count_out, _) = engine
        .dispatch("i0", "Count", None)
        .expect("Count dispatch");
    match count_out {
        auto_ui_runtime::ui::ace_state_bridge::DispatchOutcome::Delivered(states) => {
            assert!(
                states
                    .iter()
                    .any(|(k, v)| k == "count" && *v == AceStateValue::Int(4)),
                "expected count=4, got {states:?}"
            );
        }
        other => panic!("unexpected Count outcome: {other:?}"),
    }

    let sel_arg = [AceStateValue::Str("src".into())];
    let (sel_out, texts) = engine
        .dispatch("i0", "Select", Some(&sel_arg))
        .expect("Select(str) dispatch");
    match sel_out {
        auto_ui_runtime::ui::ace_state_bridge::DispatchOutcome::Delivered(states) => {
            assert!(
                states
                    .iter()
                    .any(|(k, v)| k == "selected" && *v == AceStateValue::Str("src".into())),
                "expected selected='src', got {states:?}"
            );
        }
        other => panic!("unexpected Select outcome: {other:?}"),
    }
    assert_eq!(texts, Some(vec!["src:4".to_string()]));
    let _ = std::fs::remove_dir_all(&dir);
}
