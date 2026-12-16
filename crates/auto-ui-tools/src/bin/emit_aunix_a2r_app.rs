//! PLAN-251 CLI helper: emit checked ACE A2R Linux app crates, stage/verify/promote
//! packages atomically, and verify read-only package roots against ReleaseIdentity.

use auto_ui_tools::a2r_linux_pkg::{
    emit_checked_a2r_linux_crate, promote_package_atomic, stage_package_dir, verify_package_dir,
    BuildRecord, ReleaseIdentity,
};
use std::path::PathBuf;

fn next_arg(args: &[String], idx: &mut usize, flag: &str) -> Result<String, String> {
    *idx += 1;
    args.get(*idx)
        .cloned()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn default_workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .map(PathBuf::from)
        .expect("workspace root")
}

fn run_emit(args: &[String]) -> Result<(), String> {
    let mut project: Option<PathBuf> = None;
    let mut app_id: Option<String> = None;
    let mut out_crate: Option<PathBuf> = None;
    let mut workspace: Option<PathBuf> = None;
    let mut services: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => project = Some(PathBuf::from(next_arg(args, &mut i, "--project")?)),
            "--app-id" => app_id = Some(next_arg(args, &mut i, "--app-id")?),
            "--out-crate" => out_crate = Some(PathBuf::from(next_arg(args, &mut i, "--out-crate")?)),
            "--workspace" => workspace = Some(PathBuf::from(next_arg(args, &mut i, "--workspace")?)),
            "--service" => services.push(next_arg(args, &mut i, "--service")?),
            other => return Err(format!("emit: unknown flag `{other}`")),
        }
        i += 1;
    }
    let project = project.ok_or("emit: --project is required")?;
    let app_id = app_id.ok_or("emit: --app-id is required")?;
    let out_crate = out_crate.ok_or("emit: --out-crate is required")?;
    let workspace = workspace.unwrap_or_else(default_workspace_root);

    let record = emit_checked_a2r_linux_crate(&project, &app_id, &out_crate, &services, &workspace)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "app_id": record.app_id,
            "source_sha256": record.source_sha256,
            "a2r_lib_rs_sha256": record.a2r_lib_rs_sha256,
            "handlers": record.handlers.len(),
            "cells": record.cells.len(),
            "texts": record.text_count,
            "out_crate": out_crate,
        }))
        .unwrap()
    );
    Ok(())
}

fn run_finalize(args: &[String]) -> Result<(), String> {
    let mut staging: Option<PathBuf> = None;
    let mut app_id: Option<String> = None;
    let mut elf: Option<PathBuf> = None;
    let mut build_record_path: Option<PathBuf> = None;
    let mut release_out: Option<PathBuf> = None;
    let mut target_dir: Option<PathBuf> = None;
    let mut inject_fail: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--staging" => staging = Some(PathBuf::from(next_arg(args, &mut i, "--staging")?)),
            "--app-id" => app_id = Some(next_arg(args, &mut i, "--app-id")?),
            "--elf" => elf = Some(PathBuf::from(next_arg(args, &mut i, "--elf")?)),
            "--build-record" => {
                build_record_path = Some(PathBuf::from(next_arg(args, &mut i, "--build-record")?))
            }
            "--release-out" => {
                release_out = Some(PathBuf::from(next_arg(args, &mut i, "--release-out")?))
            }
            "--target-dir" => {
                target_dir = Some(PathBuf::from(next_arg(args, &mut i, "--target-dir")?))
            }
            "--inject-fail" => inject_fail = Some(next_arg(args, &mut i, "--inject-fail")?),
            other => return Err(format!("finalize: unknown flag `{other}`")),
        }
        i += 1;
    }
    let staging = staging.ok_or("finalize: --staging is required")?;
    let app_id = app_id.ok_or("finalize: --app-id is required")?;
    let elf = elf.ok_or("finalize: --elf is required")?;
    let build_record_path = build_record_path.ok_or("finalize: --build-record is required")?;
    let release_out = release_out.ok_or("finalize: --release-out is required")?;
    let target_dir = target_dir.ok_or("finalize: --target-dir is required")?;

    let record_bytes = std::fs::read(&build_record_path)
        .map_err(|e| format!("read {}: {e}", build_record_path.display()))?;
    let build_record: BuildRecord = serde_json::from_slice(&record_bytes)
        .map_err(|e| format!("parse {}: {e}", build_record_path.display()))?;

    let (manifest, release) = stage_package_dir(&staging, &app_id, &elf, &build_record)?;
    promote_package_atomic(
        &staging,
        &target_dir,
        Some(&release),
        inject_fail.as_deref(),
    )?;

    if let Some(parent) = release_out.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    std::fs::write(
        &release_out,
        serde_json::to_vec_pretty(&release).map_err(|e| format!("serialize release: {e}"))?,
    )
    .map_err(|e| format!("write {}: {e}", release_out.display()))?;

    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "app_id": manifest.app_id,
            "entry": manifest.entry,
            "source_sha256": manifest.source_sha256,
            "elf_sha256": manifest.elf_sha256,
            "manifest_sha256": release.manifest_sha256,
            "target_dir": target_dir,
            "release_out": release_out,
        }))
        .unwrap()
    );
    Ok(())
}

fn run_verify(args: &[String]) -> Result<(), String> {
    let mut pkg: Option<PathBuf> = None;
    let mut release_path: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pkg" => pkg = Some(PathBuf::from(next_arg(args, &mut i, "--pkg")?)),
            "--release" => release_path = Some(PathBuf::from(next_arg(args, &mut i, "--release")?)),
            other => return Err(format!("verify: unknown flag `{other}`")),
        }
        i += 1;
    }
    let pkg = pkg.ok_or("verify: --pkg is required")?;
    let expected: Option<ReleaseIdentity> = match release_path {
        Some(p) => {
            let bytes =
                std::fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
            Some(
                serde_json::from_slice(&bytes)
                    .map_err(|e| format!("parse {}: {e}", p.display()))?,
            )
        }
        None => None,
    };
    let manifest = verify_package_dir(&pkg, expected.as_ref())?;
    println!("{}", serde_json::to_string_pretty(&manifest).unwrap());
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res = match args.first().map(String::as_str) {
        Some("emit") => run_emit(&args[1..]),
        Some("finalize") => run_finalize(&args[1..]),
        Some("verify") => run_verify(&args[1..]),
        _ => Err("usage: emit-aunix-a2r-app <emit|finalize|verify> ...".to_string()),
    };
    if let Err(err) = res {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
