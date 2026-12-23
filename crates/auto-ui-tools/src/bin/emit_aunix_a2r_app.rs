//! PLAN-251 CLI helper: emit checked ACE A2R Linux app crates, stage/verify/promote
//! packages atomically, and verify read-only package roots against ReleaseIdentity.

use auto_ui_tools::a2r_linux_pkg::{
    emit_a2r_linux_crate_with_emitter_and_libs, finalize_package_atomic_for_target_with_libs,
    parse_and_hash_native_lib, verify_package_dir_for_target, BuildRecord, LinuxAppEmitter,
    PackageTarget, ReleaseIdentity,
};
use std::path::PathBuf;
use std::process::Command;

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
    let mut native_lib_specs: Vec<String> = Vec::new();
    let mut target = PackageTarget::AunixX86_64;
    let mut emitter = LinuxAppEmitter::Auto;
    let mut json_out: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => project = Some(PathBuf::from(next_arg(args, &mut i, "--project")?)),
            "--app-id" => app_id = Some(next_arg(args, &mut i, "--app-id")?),
            "--out-crate" => out_crate = Some(PathBuf::from(next_arg(args, &mut i, "--out-crate")?)),
            "--workspace" => workspace = Some(PathBuf::from(next_arg(args, &mut i, "--workspace")?)),
            "--service" => services.push(next_arg(args, &mut i, "--service")?),
            "--native-lib" => native_lib_specs.push(next_arg(args, &mut i, "--native-lib")?),
            "--package-target" => {
                target = PackageTarget::parse(&next_arg(args, &mut i, "--package-target")?)?
            }
            "--emitter" => {
                emitter = LinuxAppEmitter::parse(&next_arg(args, &mut i, "--emitter")?)?
            }
            "--json-out" => json_out = Some(PathBuf::from(next_arg(args, &mut i, "--json-out")?)),
            other => return Err(format!("emit: unknown flag `{other}`")),
        }
        i += 1;
    }
    let project = project.ok_or("emit: --project is required")?;
    let app_id = app_id.ok_or("emit: --app-id is required")?;
    let out_crate = out_crate.ok_or("emit: --out-crate is required")?;
    let workspace = workspace.unwrap_or_else(default_workspace_root);

    let mut native_libs = Vec::new();
    for spec in &native_lib_specs {
        let (entry, _) = parse_and_hash_native_lib(spec, target)?;
        native_libs.push(entry);
    }

    let (record, used_emitter) = emit_a2r_linux_crate_with_emitter_and_libs(
        &project,
        &app_id,
        &out_crate,
        &services,
        &workspace,
        target,
        emitter,
        &native_libs,
    )?;
    let payload = serde_json::to_string_pretty(&serde_json::json!({
        "app_id": record.app_id,
        "package_target": target.as_cli_str(),
        "emitter": used_emitter.as_cli_str(),
        "arch": record.arch,
        "abi": record.abi,
        "source_sha256": record.source_sha256,
        "a2r_lib_rs_sha256": record.a2r_lib_rs_sha256,
        "handlers": record.handlers.len(),
        "cells": record.cells.len(),
        "texts": record.text_count,
        "out_crate": out_crate,
    }))
    .unwrap();
    if let Some(path) = json_out {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("emit: create json-out parent {}: {e}", parent.display()))?;
        }
        std::fs::write(&path, &payload)
            .map_err(|e| format!("emit: write json-out {}: {e}", path.display()))?;
    }
    println!("{payload}");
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
    let mut native_lib_specs: Vec<String> = Vec::new();
    let mut target = PackageTarget::AunixX86_64;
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
            "--native-lib" => native_lib_specs.push(next_arg(args, &mut i, "--native-lib")?),
            "--inject-fail" => inject_fail = Some(next_arg(args, &mut i, "--inject-fail")?),
            "--package-target" => {
                target = PackageTarget::parse(&next_arg(args, &mut i, "--package-target")?)?
            }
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

    let mut native_libs = Vec::new();
    for spec in &native_lib_specs {
        native_libs.push(parse_and_hash_native_lib(spec, target)?);
    }

    let (manifest, release) = finalize_package_atomic_for_target_with_libs(
        &staging,
        &target_dir,
        &release_out,
        &app_id,
        &elf,
        &build_record,
        inject_fail.as_deref(),
        target,
        &native_libs,
    )?;

    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "app_id": manifest.app_id,
            "package_target": target.as_cli_str(),
            "arch": manifest.arch,
            "abi": manifest.abi,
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
    let mut target = PackageTarget::AunixX86_64;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pkg" => pkg = Some(PathBuf::from(next_arg(args, &mut i, "--pkg")?)),
            "--release" => release_path = Some(PathBuf::from(next_arg(args, &mut i, "--release")?)),
            "--package-target" => {
                target = PackageTarget::parse(&next_arg(args, &mut i, "--package-target")?)?
            }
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
    let manifest = verify_package_dir_for_target(&pkg, expected.as_ref(), target)?;
    println!("{}", serde_json::to_string_pretty(&manifest).unwrap());
    Ok(())
}

fn run_launch_dev(args: &[String]) -> Result<(), String> {
    let mut target: Option<PackageTarget> = None;
    let mut pkg: Option<PathBuf> = None;
    let mut release_path: Option<PathBuf> = None;
    let mut render_mode: Option<String> = None;
    let mut dry_run = false;
    let mut trace_script: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--package-target" => {
                target = Some(PackageTarget::parse(&next_arg(
                    args,
                    &mut i,
                    "--package-target",
                )?)?)
            }
            "--pkg" => pkg = Some(PathBuf::from(next_arg(args, &mut i, "--pkg")?)),
            "--release" => release_path = Some(PathBuf::from(next_arg(args, &mut i, "--release")?)),
            "--render-mode" => render_mode = Some(next_arg(args, &mut i, "--render-mode")?),
            "--dry-run" => dry_run = true,
            "--trace-script" => trace_script = Some(next_arg(args, &mut i, "--trace-script")?),
            other => return Err(format!("launch-dev: unknown flag `{other}`")),
        }
        i += 1;
    }

    let target = target.ok_or("launch-dev: --package-target spark-arm64-dev is required")?;
    if target != PackageTarget::SparkArm64Dev {
        return Err(format!(
            "launch-dev: only `spark-arm64-dev` is permitted (got `{}`)",
            target.as_cli_str()
        ));
    }
    if std::env::consts::OS != "linux" || std::env::consts::ARCH != "aarch64" {
        return Err(format!(
            "launch-dev: host must be linux/aarch64 (got {}/{})",
            std::env::consts::OS,
            std::env::consts::ARCH
        ));
    }
    let pkg = pkg.ok_or("launch-dev: --pkg is required")?;
    let release_path = release_path.ok_or("launch-dev: --release is required")?;
    let render_mode = render_mode.ok_or("launch-dev: --render-mode is required")?;

    let rel_bytes = std::fs::read(&release_path)
        .map_err(|e| format!("launch-dev: read release {}: {e}", release_path.display()))?;
    let release: ReleaseIdentity = serde_json::from_slice(&rel_bytes)
        .map_err(|e| format!("launch-dev: parse release {}: {e}", release_path.display()))?;

    let manifest = verify_package_dir_for_target(&pkg, Some(&release), target)?;
    if !manifest.render_modes.iter().any(|m| m == &render_mode) {
        return Err(format!(
            "launch-dev: render_mode `{render_mode}` not declared in package render_modes {:?}",
            manifest.render_modes
        ));
    }

    let canon_pkg = std::fs::canonicalize(&pkg)
        .map_err(|e| format!("launch-dev: canonicalize {}: {e}", pkg.display()))?;
    let entry_path = canon_pkg.join(&manifest.entry);

    if dry_run {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "verified": true,
                "spawned": false,
                "package_target": target.as_cli_str(),
                "entry_path": entry_path,
                "render_mode": render_mode,
                "arch": manifest.arch,
                "abi": manifest.abi,
                "source_sha256": manifest.source_sha256,
                "elf_sha256": manifest.elf_sha256,
            }))
            .unwrap()
        );
        return Ok(());
    }

    let mut cmd = Command::new(&entry_path);
    cmd.arg("--render-mode").arg(&render_mode);
    if !manifest.native_libs.is_empty() && std::env::var_os("AUTOTERM_ENGINE_DLL").is_some() {
        return Err(
            "launch-dev: AUTOTERM_ENGINE_DLL override is forbidden for packages with pinned native_libs"
                .to_string(),
        );
    }
    cmd.env_remove("AUTOTERM_ENGINE_DLL");
    if let Some(script) = trace_script {
        cmd.arg("--trace-script").arg(script);
    }
    let status = cmd
        .status()
        .map_err(|e| format!("launch-dev: spawn {}: {e}", entry_path.display()))?;
    if !status.success() {
        return Err(format!(
            "launch-dev: child exited with status {}",
            status.code().map(|c| c.to_string()).unwrap_or_else(|| "signal".to_string())
        ));
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res = match args.first().map(String::as_str) {
        Some("emit") => run_emit(&args[1..]),
        Some("finalize") => run_finalize(&args[1..]),
        Some("verify") => run_verify(&args[1..]),
        Some("launch-dev") => run_launch_dev(&args[1..]),
        _ => Err("usage: emit-aunix-a2r-app <emit|finalize|verify|launch-dev> ...".to_string()),
    };
    if let Err(err) = res {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
