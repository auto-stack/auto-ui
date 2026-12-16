//! PLAN-251 (M3 W2 B03 / V-06): cross-platform ACE A2R development guest tests.
//!
//! Verifies on both Windows (`.a2rmod.dll`) and Linux (`.a2rmod.so`):
//! - Same-entry packages with distinct dependencies get distinct module pairs
//!   and execute independently (`emit_package_module_source` + `load_package`).
//! - Multi-instance isolation (`instances = 2`) produces `2:1` state and real
//!   `guest_dispatches` increments from generated Rust handlers.
//! - Pre-load refusals before any execution: wrong ABI, missing exported
//!   symbol, tampered module bytes, wrong target OS/arch, and mismatched unit
//!   dependency SHA-256.
//! - Runtime copy directory isolation & cleanup: Unix / custom runtime dir
//!   writes copies into the private runtime dir (zero files in `module_dir`)
//!   and cleans up on drop and on mid-load failures.

#![cfg(all(any(windows, target_os = "linux"), feature = "ace-bridge"))]

use ace_core::source::packages::PackageModuleInput;
use auto_ui_runtime::ui::ace_a2r_guest::{
    build_module_atomic, build_package_module, emit_package_module_source, module_filename,
    resolve_runtime_copy_dir, A2rGuestEngine, SourceBinding, RUNTIME_COPY_DIR_ENV,
};
use auto_ui_runtime::ui::ace_state_bridge::{AceStateValue, DispatchOutcome};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn unit(package: &str, id: &str, source: &str) -> PackageModuleInput {
    PackageModuleInput {
        package: package.into(),
        version: "1.0.0".into(),
        id: id.into(),
        source: source.into(),
        provider: None,
    }
}

fn counter_source() -> &'static str {
    r#"
node Counter {
    msg { Inc, Dec, Reset }
    model { var count int = 0 }
    view { text "Counter" }
    on {
        .Inc -> { .count += 1 }
        .Dec -> { .count -= 1 }
        .Reset -> { .count = 0 }
    }
}
"#
}

fn packaged_counter_pair(delta: i32) -> Vec<PackageModuleInput> {
    let helper = format!("pub fn step() int {{ return {delta} }}\n");
    let app = r#"
use helper.helper: step

node PkgCounter {
    msg { Inc }
    model { var count int = 0 }
    view { text "PkgCounter" }
    on {
        .Inc -> { .count = .count + step() }
    }
}
"#;
    vec![
        unit("app", "app", app),
        unit("helper", "helper", &helper),
    ]
}

fn count_of(engine: &A2rGuestEngine, identity: &str) -> i32 {
    engine
        .read_all(identity)
        .unwrap_or_else(|| panic!("missing state for {identity}"))
        .into_iter()
        .find(|(name, _)| name == "count")
        .map(|(_, v)| match v {
            AceStateValue::Int(n) => n,
            other => panic!("expected Int for count, got {other:?}"),
        })
        .expect("count cell")
}

fn dir_snapshot(dir: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect()
}

fn prepare_or_reuse_single_module(mod_dir: &Path) {
    let expected = module_filename("counter");
    if mod_dir.join("counter.a2rmod.json").is_file() && mod_dir.join(&expected).is_file() {
        return;
    }
    build_module_atomic(counter_source(), "counter.at", mod_dir)
        .expect("build_module_atomic should succeed for Counter");
}

#[test]
fn v06_same_entry_different_dependency_packages_and_emit_check() {
    let units_a = packaged_counter_pair(1);
    let units_b = packaged_counter_pair(5);

    let emitted_a = emit_package_module_source(&units_a, "app::app").expect("emit A");
    let emitted_b = emit_package_module_source(&units_b, "app::app").expect("emit B");
    assert_ne!(
        emitted_a.stem, emitted_b.stem,
        "same entry name with different dependency unit source must yield distinct stems"
    );
    assert!(emitted_a.lib_rs.contains("a2r.init.v1"));
    assert!(emitted_b.lib_rs.contains("a2r.init.v1"));

    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let mod_dir = tmp.path().join("mods");
    let rt_dir = tmp.path().join("runtime");

    if let Some(prebuilt) = std::env::var_os("AUTO_UI_PLAN251_PREBUILT_A2RMOD_DIR") {
        let src_dir = PathBuf::from(prebuilt).join("pkgs");
        std::fs::create_dir_all(&mod_dir).unwrap();
        for entry in std::fs::read_dir(&src_dir).expect("prebuilt pkg dir").flatten() {
            std::fs::copy(entry.path(), mod_dir.join(entry.file_name())).unwrap();
        }
    } else {
        build_package_module(&units_a, "app::app", &mod_dir).expect("build package A");
        build_package_module(&units_b, "app::app", &mod_dir).expect("build package B");
    }

    std::env::set_var(RUNTIME_COPY_DIR_ENV, &rt_dir);
    let before_mod_entries = dir_snapshot(&mod_dir);

    let mut eng_a =
        A2rGuestEngine::load_package(&units_a, "app::app", 2, Some(&mod_dir), SourceBinding::Require)
            .expect("load package A");
    let mut eng_b =
        A2rGuestEngine::load_package(&units_b, "app::app", 1, Some(&mod_dir), SourceBinding::Require)
            .expect("load package B");

    // Multi-instance isolation (2:1) on package A and real guest_dispatches increment.
    assert!(matches!(
        eng_a.dispatch("i0", "Inc", None).unwrap().0,
        DispatchOutcome::Delivered(_)
    ));
    eng_a.dispatch("i0", "Inc", None).unwrap();
    eng_a.dispatch("i1", "Inc", None).unwrap();
    assert_eq!(count_of(&eng_a, "i0"), 2);
    assert_eq!(count_of(&eng_a, "i1"), 1);
    assert_eq!(eng_a.guest_dispatches, 3);

    // Distinct dependency package B adds 5 instead of 1.
    eng_b.dispatch("i0", "Inc", None).unwrap();
    assert_eq!(count_of(&eng_b, "i0"), 5);
    assert_eq!(eng_b.guest_dispatches, 1);

    // Module directory must remain untouched (no instance copies inside mod_dir).
    assert_eq!(dir_snapshot(&mod_dir), before_mod_entries);
    // Private runtime directory received the 3 active instance copies.
    assert_eq!(dir_snapshot(&rt_dir).len(), 3);

    drop(eng_a);
    drop(eng_b);
    std::env::remove_var(RUNTIME_COPY_DIR_ENV);
    assert_eq!(
        dir_snapshot(&rt_dir).len(),
        0,
        "all loaded runtime copies must be reclaimed on Drop"
    );
}

#[test]
fn v06_refuses_corrupt_receipts_wrong_target_missing_symbol_and_cleans_up() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let mod_dir = tmp.path().join("mods");
    let rt_dir = tmp.path().join("runtime");

    if let Some(prebuilt) = std::env::var_os("AUTO_UI_PLAN251_PREBUILT_A2RMOD_DIR") {
        let src_dir = PathBuf::from(prebuilt).join("single");
        std::fs::create_dir_all(&mod_dir).unwrap();
        for entry in std::fs::read_dir(&src_dir).expect("prebuilt single dir").flatten() {
            std::fs::copy(entry.path(), mod_dir.join(entry.file_name())).unwrap();
        }
    } else {
        prepare_or_reuse_single_module(&mod_dir);
    }

    std::env::set_var(RUNTIME_COPY_DIR_ENV, &rt_dir);

    let receipt_path = mod_dir.join("counter.a2rmod.json");
    let bin_path = mod_dir.join(module_filename("counter"));
    let orig_receipt = std::fs::read_to_string(&receipt_path).unwrap();
    let orig_bin = std::fs::read(&bin_path).unwrap();
    let src_sha = {
        let v: serde_json::Value = serde_json::from_str(&orig_receipt).unwrap();
        v["source_sha256"].as_str().unwrap().to_string()
    };

    // Baseline valid multi-instance load succeeds and removes copies on drop.
    {
        let mut engine = A2rGuestEngine::load_from(
            &mod_dir,
            "counter.at",
            2,
            SourceBinding::Require,
            &src_sha,
        )
        .expect("baseline load_from");
        engine.dispatch("i0", "Inc", None).unwrap();
        engine.dispatch("i0", "Inc", None).unwrap();
        engine.dispatch("i1", "Inc", None).unwrap();
        assert_eq!(count_of(&engine, "i0"), 2);
        assert_eq!(count_of(&engine, "i1"), 1);
        assert_eq!(engine.guest_dispatches, 3);
    }
    assert!(dir_snapshot(&rt_dir).is_empty());

    // 1. Wrong ABI
    let mut bad_abi: serde_json::Value = serde_json::from_str(&orig_receipt).unwrap();
    bad_abi["abi"] = serde_json::json!("a2r.mod/99");
    std::fs::write(&receipt_path, serde_json::to_string_pretty(&bad_abi).unwrap()).unwrap();
    let err = A2rGuestEngine::load_from(&mod_dir, "counter.at", 1, SourceBinding::Require, &src_sha)
        .err()
        .expect("wrong abi rejected");
    assert!(err.contains("abi"), "err={err}");

    // 2. Wrong target OS/arch
    let mut bad_target: serde_json::Value = serde_json::from_str(&orig_receipt).unwrap();
    bad_target["module"]["target"] = serde_json::json!("plan9-riscv64");
    std::fs::write(
        &receipt_path,
        serde_json::to_string_pretty(&bad_target).unwrap(),
    )
    .unwrap();
    let err = A2rGuestEngine::load_from(&mod_dir, "counter.at", 1, SourceBinding::Require, &src_sha)
        .err()
        .expect("wrong target rejected");
    assert!(err.contains("target"), "err={err}");

    // 3. Missing exported symbol in module -> load_copy fails AND removes copy file (mid-load cleanup)
    std::fs::write(&receipt_path, &orig_receipt).unwrap();
    let mut missing_sym: serde_json::Value = serde_json::from_str(&orig_receipt).unwrap();
    missing_sym["entries"].as_array_mut().unwrap().push(serde_json::json!({
        "ordinal": 999,
        "symbol": "a2r.nonexistent.symbol.v1",
        "def_id": "d_missing",
        "kind": "handler",
        "msg": "Missing",
        "payload": [],
        "params": [],
        "result": ["i32"],
        "thunk": null
    }));
    std::fs::write(
        &receipt_path,
        serde_json::to_string_pretty(&missing_sym).unwrap(),
    )
    .unwrap();
    let err = A2rGuestEngine::load_from(&mod_dir, "counter.at", 2, SourceBinding::Require, &src_sha)
        .err()
        .expect("missing symbol rejected");
    assert!(err.contains("a2r.nonexistent.symbol.v1"), "err={err}");
    assert!(
        dir_snapshot(&rt_dir).is_empty(),
        "failed load must clean up all copied libraries"
    );

    // 4. Tampered module binary bytes -> rejected before Library::new
    std::fs::write(&receipt_path, &orig_receipt).unwrap();
    let mut tampered = orig_bin.clone();
    tampered[0] ^= 0xff;
    std::fs::write(&bin_path, &tampered).unwrap();
    let err = A2rGuestEngine::load_from(&mod_dir, "counter.at", 1, SourceBinding::Require, &src_sha)
        .err()
        .expect("tampered binary rejected");
    assert!(err.contains("not the receipt's module"), "err={err}");
    assert!(dir_snapshot(&rt_dir).is_empty());

    // 5. Wrong dependency SHA-256 on package load_package
    let pkg_dir = tmp.path().join("pkg-bad-unit");
    let units = packaged_counter_pair(1);
    if std::env::var_os("AUTO_UI_PLAN251_PREBUILT_A2RMOD_DIR").is_none() {
        build_package_module(&units, "app::app", &pkg_dir).unwrap();
        let pkg_receipt_path = std::fs::read_dir(&pkg_dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
            .expect("built package receipt");
        let mut pkg_receipt: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&pkg_receipt_path).unwrap()).unwrap();
        for row in pkg_receipt["units"].as_array_mut().unwrap() {
            if row["key"] == "helper::helper" {
                row["sha256"] = serde_json::json!(
                    "0000000000000000000000000000000000000000000000000000000000000000"
                );
            }
        }
        std::fs::write(
            &pkg_receipt_path,
            serde_json::to_string_pretty(&pkg_receipt).unwrap(),
        )
        .unwrap();
        let pkg_err = A2rGuestEngine::load_package(
            &units,
            "app::app",
            1,
            Some(&pkg_dir),
            SourceBinding::Require,
        )
        .err()
        .expect("mismatched dependency unit source must be rejected before load");
        assert!(pkg_err.contains("built from another source"), "pkg_err={pkg_err}");
    }

    // Restore valid files and verify resolve_runtime_copy_dir points outside module_dir.
    std::fs::write(&bin_path, &orig_bin).unwrap();
    let resolved = resolve_runtime_copy_dir(&mod_dir).unwrap();
    assert_eq!(resolved, rt_dir);
    std::env::remove_var(RUNTIME_COPY_DIR_ENV);
}

#[cfg(unix)]
#[test]
fn v06_unix_uses_xdg_runtime_dir_when_module_dir_is_read_only() {
    use std::os::unix::fs::PermissionsExt as _;

    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let mod_dir = tmp.path().join("ro-mods");
    let xdg_dir = tmp.path().join("xdg-rt");
    std::fs::create_dir_all(&mod_dir).unwrap();
    std::fs::create_dir_all(&xdg_dir).unwrap();

    if let Some(prebuilt) = std::env::var_os("AUTO_UI_PLAN251_PREBUILT_A2RMOD_DIR") {
        let src_dir = PathBuf::from(prebuilt).join("single");
        for entry in std::fs::read_dir(&src_dir).expect("prebuilt single dir").flatten() {
            std::fs::copy(entry.path(), mod_dir.join(entry.file_name())).unwrap();
        }
    } else {
        prepare_or_reuse_single_module(&mod_dir);
    }

    let receipt_text = std::fs::read_to_string(mod_dir.join("counter.a2rmod.json")).unwrap();
    let receipt: serde_json::Value = serde_json::from_str(&receipt_text).unwrap();
    let src_sha = receipt["source_sha256"].as_str().unwrap().to_string();
    let before = dir_snapshot(&mod_dir);

    // Lock down module_dir read-only (0o555) so any write inside module_dir fails!
    std::fs::set_permissions(&mod_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    std::env::remove_var(RUNTIME_COPY_DIR_ENV);
    let prev_xdg = std::env::var_os("XDG_RUNTIME_DIR");
    std::env::set_var("XDG_RUNTIME_DIR", &xdg_dir);

    let mut engine = A2rGuestEngine::load_from(
        &mod_dir,
        "counter.at",
        2,
        SourceBinding::Require,
        &src_sha,
    )
    .expect("load_from succeeds with read-only module_dir on Unix");
    engine.dispatch("i0", "Inc", None).unwrap();
    assert_eq!(count_of(&engine, "i0"), 1);
    assert_eq!(count_of(&engine, "i1"), 0);
    assert_eq!(dir_snapshot(&mod_dir), before);
    let guest_dir = xdg_dir.join("autoos-a2r-guest");
    assert_eq!(dir_snapshot(&guest_dir).len(), 2);

    drop(engine);
    assert_eq!(dir_snapshot(&guest_dir).len(), 0);
    match prev_xdg {
        Some(v) => std::env::set_var("XDG_RUNTIME_DIR", v),
        None => std::env::remove_var("XDG_RUNTIME_DIR"),
    }
    let _ = std::fs::set_permissions(&mod_dir, std::fs::Permissions::from_mode(0o755));
}
