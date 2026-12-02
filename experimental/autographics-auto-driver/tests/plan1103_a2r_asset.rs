//! PLAN-1103: the AGE A2R asset module refuses a stale or edited pair.
//!
//! These are daily cases: they consume a written receipt (zero `rustc`).

use std::path::PathBuf;

use autographics_auto_driver::a2r_asset::A2rAssetModule;
use autographics_auto_driver::AssetProfile;
use sha2::{Digest, Sha256};

const RESOURCES: &str = "let m = material2d.color(0.2, 0.3, 0.9, 0.5)\n";
const MAIN: &str = r#"use resources: m
node Main {
    view-2d {
        shape2d q {
            kind: quad
            position: (0.0, 0.0)
            size: (10.0, 10.0)
            material: resources.m
        }
    }
}
"#;

fn sha(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "plan1103-a2r-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_pair(dir: &PathBuf, source_sha: &str, dll_bytes: &[u8], dll_sha: &str) {
    std::fs::write(dir.join("main.a2rmod.dll"), dll_bytes).unwrap();
    let receipt = serde_json::json!({
        "abi": "a2r.mod/1",
        "module": {
            "file": "main.a2rmod.dll",
            "sha256": dll_sha,
            "producer": "ace-a2x-rust",
        },
        "source_sha256": source_sha,
        "input_hash": "input",
        "entries": [
            {"ordinal": 0, "symbol": "a2r.init.v1", "kind": "init", "msg": null, "params": []}
        ],
        "cells": [],
        "scene_reads": [],
        "units": [
            {"key": "app::main", "sha256": source_sha},
            {"key": "app::resources", "sha256": sha(RESOURCES.as_bytes())},
        ],
    });
    std::fs::write(
        dir.join("main.a2rmod.json"),
        serde_json::to_string(&receipt).unwrap(),
    )
    .unwrap();
}

#[test]
fn a2r_asset_module_rejects_a_module_whose_bytes_differ_from_its_receipt() {
    let sources = vec![
        ("main".to_string(), MAIN.to_string()),
        ("resources".to_string(), RESOURCES.to_string()),
    ];
    let dir = scratch();
    let main_sha = sha(MAIN.as_bytes());
    write_pair(&dir, &main_sha, b"module", &sha(b"other module"));
    let error = A2rAssetModule::load(sources, "main", &dir, AssetProfile::Material)
        .err()
        .expect("a tampered module is refused");
    assert!(error.contains("module bytes differ"), "{error}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a2r_asset_module_rejects_a_stale_package_source() {
    let sources = vec![
        ("main".to_string(), MAIN.to_string()),
        (
            "resources".to_string(),
            "let m = material2d.color(1.0, 0.0, 0.0, 1.0)\n".to_string(),
        ),
    ];
    let dir = scratch();
    let main_sha = sha(MAIN.as_bytes());
    write_pair(&dir, &main_sha, b"module", &sha(b"module"));
    let error = A2rAssetModule::load(sources, "main", &dir, AssetProfile::Material)
        .err()
        .expect("a stale unit is refused");
    assert!(error.contains("was built from another source"), "{error}");
    let _ = std::fs::remove_dir_all(&dir);
}
