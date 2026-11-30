//! PLAN-1073 V-B-TAURI: the real Tauri window — invoke, events, the permission
//! boundary, and close/reopen — on the executable the build lane prepared
//! (`examples/plan1073_tauri_build.rs`).
//!
//! Env-gated (`AUTO_UI_TAURI_E2E=1`): the lane needs a desktop session and
//! the prepared executables. With the gate on, a missing or stale
//! preparation is a **named failure**, never a skip: `stamp.json` binds the
//! executables to the fixture, the generator sources and the toolchain, and
//! every test re-verifies it. Test bodies only launch the prepared
//! executable and drive it over the DevTools protocol
//! (`tests/plan1073_tauri_window.mjs`); nothing is compiled here.
//!
//! What is exercised: the generated backend crate behind the generated
//! commands, ACL and capability, inside the real WebView2 shell. The UI
//! handler → `@/lib/api` step is covered at the text level by
//! `plan1073_tauri_backend.rs`: the ACE Vue lane does not derive handlers
//! that call the backend yet (it refuses them by name — PLAN-1072 residual).
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde_json::Value;

const SEED: &str =
    r#"[{"id":1,"title":"seed one","done":false},{"id":2,"title":"seed two","done":true}]"#;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn prepared_root() -> PathBuf {
    manifest_dir().join("../../target/p1073")
}

fn sha256(path: &Path) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(std::fs::read(path).unwrap_or_default());
    format!("{:x}", hasher.finalize())
}

/// The preparation exists and matches the current sources and toolchain.
fn verified_stamp() -> Value {
    let root = prepared_root();
    let stamp_path = root.join("stamp.json");
    let text = std::fs::read_to_string(&stamp_path).unwrap_or_else(|e| {
        panic!(
            "tauri.window.preparation-missing: {} ({e}); run `cargo run -p auto-ui-tools --features ace-vue --example plan1073_tauri_build`",
            stamp_path.display()
        )
    });
    let stamp: Value = serde_json::from_str(&text).expect("stamp.json parses");
    let mut stale = Vec::new();
    let mut check = |label: String, path: PathBuf, expected: &str| {
        if !path.is_file() {
            stale.push(format!("{label}: missing {}", path.display()));
        } else if sha256(&path) != expected {
            stale.push(format!("{label}: {} changed", path.display()));
        }
    };
    for (group, base) in [
        (
            "fixture",
            manifest_dir().join("tests/fixtures/plan1073-tauri-notes"),
        ),
        ("sources", manifest_dir()),
    ] {
        // (the `generated` group is checked below against the project tree)
        // Each group is a list of `[name, sha256]` pairs.
        for entry in stamp[group].as_array().expect("stamp group is a list") {
            let pair = entry.as_array().expect("stamp entry is a pair");
            let name = pair[0].as_str().expect("entry name");
            let expected = pair[1].as_str().expect("entry hash");
            // `auto-lang/<path>` entries name the sibling language checkout.
            let (base, rel) = match name.strip_prefix("auto-lang/") {
                Some(rel) => (manifest_dir().join("../../../auto-lang"), rel),
                None => (base.to_path_buf(), name),
            };
            check(format!("{group}/{name}"), base.join(rel), expected);
        }
    }
    let project = PathBuf::from(stamp["project"].as_str().expect("project path"));
    for entry in stamp["generated"]
        .as_array()
        .expect("generated group is a list")
    {
        let pair = entry.as_array().expect("stamp entry is a pair");
        check(
            format!("generated/{}", pair[0].as_str().unwrap()),
            project.join(pair[0].as_str().unwrap()),
            pair[1].as_str().unwrap(),
        );
    }
    for (name, expected) in stamp["executables"].as_object().expect("executables") {
        check(
            format!("executable/{name}"),
            root.join(name),
            expected.as_str().unwrap(),
        );
    }
    for (tool, flag) in [
        ("rustc", "--version"),
        ("cargo", "--version"),
        ("node", "--version"),
    ] {
        let now = Command::new(tool)
            .arg(flag)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        if now != stamp["toolchain"][tool].as_str().unwrap_or("") {
            stale.push(format!("toolchain/{tool}: {now}"));
        }
    }
    assert!(
        stale.is_empty(),
        "tauri.window.preparation-stale: the prepared Tauri app no longer matches its inputs; rerun the build lane. {stale:?}"
    );
    stamp
}

fn drive(scenario: &str, exe: &str) -> Value {
    let started = Instant::now();
    let out = Command::new("node")
        .arg(manifest_dir().join("tests/plan1073_tauri_window.mjs"))
        .arg(scenario)
        .arg(prepared_root().join(exe))
        .arg("0")
        .output()
        .expect("node runs the window driver");
    let report = String::from_utf8_lossy(&out.stdout);
    let line = report
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .unwrap_or_else(|| {
            panic!(
                "no report from the driver:\n{report}\n{}",
                String::from_utf8_lossy(&out.stderr)
            )
        });
    let mut value: Value = serde_json::from_str(line).expect("driver report parses");
    value["elapsed_s"] = Value::from(started.elapsed().as_secs_f64());
    value
}

fn assert_all_steps_ok(report: &Value) {
    assert!(report["ok"].as_bool() == Some(true), "{report}");
    for step in report["steps"].as_array().expect("steps") {
        assert!(
            step["ok"].as_bool() == Some(true),
            "step {} failed: {}",
            step["name"],
            step["error"]
        );
    }
}

fn assert_within_ten_seconds(report: &Value) {
    let elapsed = report["elapsed_s"].as_f64().unwrap();
    eprintln!(
        "window case {} took {elapsed:.3}s",
        report["scenario"].as_str().unwrap_or("?")
    );
    assert!(
        elapsed <= 10.0,
        "window case took {elapsed:.3}s (limit 10s)"
    );
}

macro_rules! gated {
    ($name:literal) => {
        if std::env::var("AUTO_UI_TAURI_E2E").as_deref() != Ok("1") {
            let name = $name;
            eprintln!("AUTO_UI_TAURI_E2E unset: {name} not executed (window lane; not a PASS)");
            return;
        }
    };
}

/// Invoke carries the contract's shapes through the real shell to the
/// generated backend and back; a Channel streams the contract's events; only
/// contract commands exist; WM_CLOSE is a clean exit.
#[test]
fn p1073_window_invoke_events_and_close() {
    gated!("invoke/events/close");
    verified_stamp();
    let report = drive("invoke", "app-allowed.exe");
    assert_all_steps_ok(&report);
    let value = |name: &str| {
        report["steps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == name)
            .unwrap_or_else(|| panic!("missing step {name}: {report}"))["value"]
            .clone()
    };
    assert_eq!(
        value("list_notes_seed"),
        serde_json::from_str::<Value>(SEED).unwrap()
    );
    assert_eq!(
        value("list_notes_sees_the_writes")
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(value("sum_ids_list_param"), 6);
    let ticks = &value("note_ticks_messages");
    let messages = ticks["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3, "one Channel message per note: {ticks}");
    assert_eq!(messages[2]["title"], "third");
    assert_eq!(
        ticks["end"]["index"], 3,
        "the stream ends after its last item"
    );
    let refusal = value("unregistered_command_refused");
    let refusal = refusal.as_str().unwrap();
    assert!(
        refusal.contains("not allowed. Command not found"),
        "{refusal}"
    );
    assert_eq!(report["exit"]["code"], 0, "WM_CLOSE exits cleanly");
    assert_within_ten_seconds(&report);
}

/// The permission boundary is real: a command whose grant the capability
/// does not carry is refused by the ACL, with the grant named.
#[test]
fn p1073_window_revoked_command_is_denied() {
    gated!("revoked command");
    verified_stamp();
    let report = drive("denied", "app-denied.exe");
    assert_all_steps_ok(&report);
    assert_eq!(report["granted"]["allowed"], true, "{report}");
    assert_eq!(
        report["granted"]["value"],
        serde_json::from_str::<Value>(SEED).unwrap()
    );
    assert_eq!(report["revoked"]["allowed"], false, "{report}");
    let error = report["revoked"]["error"].as_str().unwrap();
    assert!(error.contains("rename_note not allowed"), "{error}");
    assert!(error.contains("allow-rename-note"), "{error}");
    assert_eq!(report["exit"]["code"], 0, "{report}");
    assert_within_ten_seconds(&report);
}

/// Closing the window ends the process; reopening starts a fresh one whose
/// in-memory store is back at the seed.
#[test]
fn p1073_window_close_and_reopen_resets_state() {
    gated!("close/reopen");
    verified_stamp();
    let report = drive("reopen", "app-allowed.exe");
    assert_all_steps_ok(&report);
    assert_eq!(report["first"]["code"], 0, "{report}");
    // The first open accepted a write …
    assert_eq!(report["steps"][0]["value"]["id"], 3, "{report}");
    // … the reopened process started from the seed again.
    assert_eq!(
        report["second"]["list"]["value"],
        serde_json::from_str::<Value>(SEED).unwrap(),
        "{report}"
    );
    assert_eq!(report["second"]["exit"]["code"], 0, "{report}");
    assert_within_ten_seconds(&report);
}

/// The page in the window is the ACE Vue lane product, alive: its state
/// updates on a click.
#[test]
fn p1073_window_frontend_is_the_lane_product() {
    gated!("lane frontend");
    verified_stamp();
    let report = drive("frontend", "app-allowed.exe");
    assert_all_steps_ok(&report);
    assert_eq!(report["exit"]["code"], 0, "{report}");
    assert_within_ten_seconds(&report);
}

/// User ruling 2026-11-30: the V-TS-CONSUMER-UI Tauri cell must be triggered
/// from a generated UI handler. The fixture's "Add" button's `.at` handler
/// calls the contract function `add_note`, which the generated client maps to
/// the in-process Tauri command; the page must show the record the backend
/// returned. The negative control is the same click on the build whose grant
/// for that command is revoked — the chain is broken and the record cannot
/// appear.
#[test]
fn p1073_window_ui_handler_calls_the_backend() {
    gated!("ui handler → backend");
    verified_stamp();
    let positive = drive("frontend", "app-allowed.exe");
    assert_all_steps_ok(&positive);
    let value = |report: &Value, name: &str| {
        report["steps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == name)
            .unwrap_or_else(|| panic!("missing step {name}: {report}"))["value"]
            .clone()
    };
    let shown = value(&positive, "add_button_calls_backend");
    let texts = shown.as_array().unwrap();
    assert!(
        texts
            .iter()
            .any(|t| t.as_str().unwrap_or("").contains("Last: 3 from-ui")),
        "the record the backend returned is rendered: {shown}"
    );
    assert_eq!(positive["exit"]["code"], 0, "{positive}");

    let negative = drive("frontend_denied", "app-denied.exe");
    assert_all_steps_ok(&negative);
    let state = negative["state"].as_array().expect("state");
    assert!(
        state
            .iter()
            .any(|t| t.as_str().unwrap_or("").contains("Added: 0")),
        "the revoked command cannot reach the backend: {state:?}"
    );
    assert!(
        state
            .iter()
            .any(|t| t.as_str().unwrap_or("").contains("Last: 0 none")),
        "no record is shown: {state:?}"
    );
    assert_eq!(negative["exit"]["code"], 0, "{negative}");
    assert_within_ten_seconds(&positive);
    assert_within_ten_seconds(&negative);
}
