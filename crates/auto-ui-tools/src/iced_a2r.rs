//! PLAN-982 / PLAN-1074: Desktop Iced A2R CLI lane (`auto gen/build/run --render iced`).
//!
//! Uses PLAN-1074's delivered `ace_a2r_guest` (ACE component event program ->
//! `ace-a2x-rust` -> real `rustc` cdylib + SHA-256 `a2r.mod/1` receipt) and
//! `NodeDesktopBridge` + Iced window host. Zero legacy `RustGenerator` or legacy
//! VM fallback. The A2R module builder requires Windows with the `ace-vue`
//! feature; other builds fail closed with
//! `ace.iced-lane-unavailable`.

use std::path::{Path, PathBuf};

use auto_project_model::GenerationRequest;
use auto_val::{AutoError, AutoResult};

use crate::proc_host::FlowEnd;

/// Default output directory for `iced` profile artifacts (matches
/// `tool_ops::profile_output_dirs`).
pub fn default_output_dir(root: &Path) -> PathBuf {
    root.join("gen").join("front").join("iced")
}

#[cfg(not(all(windows, feature = "ace-vue")))]
fn lane_unavailable() -> AutoError {
    #[cfg(not(windows))]
    let reason = "the Iced A2R guest requires Windows";
    #[cfg(windows)]
    let reason = "auto-ui-tool was built without --features ace-vue (ace-bridge)";
    format!("ace.iced-lane-unavailable: {reason}").into()
}

#[cfg(all(windows, feature = "ace-vue"))]
fn resolve_front_entry(root: &Path, request: &GenerationRequest) -> Result<PathBuf, String> {
    let front_dir = crate::util::request_front_dir(root, request)
        .unwrap_or_else(|| root.join("src").join("front"));
    if !front_dir.is_dir() {
        return Err(format!(
            "ace.iced/no-front-dir: frontend directory not found: {}",
            front_dir.display()
        ));
    }
    let app = front_dir.join("app.at");
    if app.is_file() {
        return Ok(app);
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&front_dir)
        .map_err(|e| format!("ace.iced/read-front-dir: {e}"))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|ext| ext == "at"))
        .collect();
    entries.sort();
    entries.into_iter().next().ok_or_else(|| {
        format!(
            "ace.iced/no-entry: no .at entry found under {}",
            front_dir.display()
        )
    })
}

#[cfg(all(windows, feature = "ace-vue"))]
fn reject_sibling_units(entry: &Path) -> Result<(), String> {
    let Some(dir) = entry.parent() else {
        return Ok(());
    };
    let own = entry.file_name();
    let has_sibling = std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|item| {
            let p = item.path();
            p.file_name() != own && p.extension().is_some_and(|ext| ext == "at")
        });
    if has_sibling {
        return Err(format!(
            "ace.iced/multi-unit-unsupported: sibling .at units alongside {} are not yet served by single-entry iced A2R CLI (use package A2R / `auto run --render vm` with AUTO_UI_ENGINE=a2r)",
            entry.display()
        ));
    }
    Ok(())
}

#[cfg(all(windows, feature = "ace-vue"))]
fn prepare_entry(root: &Path, entry: &Path) -> Result<String, String> {
    reject_sibling_units(entry)?;
    let raw = std::fs::read_to_string(entry)
        .map_err(|e| format!("ace.iced/read-entry {}: {e}", entry.display()))?;
    if auto_host_runtime::use_scanner::scan_use_statements(&raw)
        .iter()
        .any(|import| import.module == "back.api")
    {
        return Ok(raw);
    }
    if root.join("pac.at").is_file() {
        auto_ui_runtime::ui::ace_source_prep::prepare_component_source(root, &raw)
            .map(|p| p.source)
            .map_err(|e| format!("ace.iced/source-prep: {e}"))
    } else {
        Ok(raw)
    }
}

#[cfg(all(windows, feature = "ace-vue"))]
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

#[cfg(all(windows, feature = "ace-vue"))]
fn admit_themes_if_pac(root: &Path) -> AutoResult<()> {
    if root.join("pac.at").is_file() {
        crate::theme_package::admit_generation_theme_inputs(root)?;
    }
    Ok(())
}

/// `auto gen --render iced`: compile component source via ACE A2R and emit
/// `<stem>.a2rmod.rs` + `<stem>.a2rgen.json` without invoking `rustc`.
/// Compilation happens in memory before touching disk so bad source preserves
/// any existing artifacts byte-for-byte.
pub fn generate_iced_a2r_with_request(
    root: &Path,
    output: Option<&Path>,
    request: &GenerationRequest,
) -> AutoResult<()> {
    #[cfg(not(all(windows, feature = "ace-vue")))]
    {
        let _ = (root, output, request);
        Err(lane_unavailable())
    }
    #[cfg(all(windows, feature = "ace-vue"))]
    {
        admit_themes_if_pac(root)?;
        let entry = resolve_front_entry(root, request)?;
        let prepared = prepare_entry(root, &entry)?;
        let entry_str = entry.to_string_lossy().into_owned();
        let emitted =
            auto_ui_runtime::ui::ace_a2r_guest::emit_module_source(&prepared, &entry_str)?;

        let out_dir = output
            .map(Path::to_path_buf)
            .unwrap_or_else(|| default_output_dir(root));
        std::fs::create_dir_all(&out_dir)
            .map_err(|e| format!("ace.iced/create-dir {}: {e}", out_dir.display()))?;

        let rs_path = out_dir.join(format!("{}.a2rmod.rs", emitted.stem));
        let gen_path = out_dir.join(format!("{}.a2rgen.json", emitted.stem));
        let lib_rs_sha = sha256_hex(emitted.lib_rs.as_bytes());
        let receipt = serde_json::json!({
            "schema": "a2r.gen/1",
            "engine": "a2r",
            "producer": "ace-a2x-rust",
            "legacy_dispatches": 0,
            "entry": entry_str,
            "stem": emitted.stem,
            "crate_name": emitted.crate_name,
            "source_sha256": emitted.source_sha256,
            "lib_rs_file": format!("{}.a2rmod.rs", emitted.stem),
            "lib_rs_sha256": lib_rs_sha,
            "entries": emitted.entries_json,
            "cells": emitted.cells_json,
        });

        let pid = std::process::id();
        let tmp_rs = out_dir.join(format!(".{}.a2rmod.rs.{pid}.tmp", emitted.stem));
        let tmp_gen = out_dir.join(format!(".{}.a2rgen.json.{pid}.tmp", emitted.stem));
        struct TmpCleanup(Vec<PathBuf>);
        impl Drop for TmpCleanup {
            fn drop(&mut self) {
                for p in &self.0 {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        let _tmp_cleanup = TmpCleanup(vec![tmp_rs.clone(), tmp_gen.clone()]);
        std::fs::write(&tmp_rs, &emitted.lib_rs)
            .map_err(|e| format!("ace.iced/write {}: {e}", tmp_rs.display()))?;
        std::fs::write(
            &tmp_gen,
            serde_json::to_string_pretty(&receipt).unwrap_or_default(),
        )
        .map_err(|e| format!("ace.iced/write {}: {e}", tmp_gen.display()))?;
        std::fs::rename(&tmp_rs, &rs_path)
            .or_else(|_| std::fs::copy(&tmp_rs, &rs_path).map(|_| ()))
            .map_err(|e| format!("ace.iced/promote {}: {e}", rs_path.display()))?;
        std::fs::rename(&tmp_gen, &gen_path)
            .or_else(|_| std::fs::copy(&tmp_gen, &gen_path).map(|_| ()))
            .map_err(|e| format!("ace.iced/promote {}: {e}", gen_path.display()))?;

        println!(
            "  ✓ Iced A2R generated: engine=a2r legacy_dispatches=0 source_sha256={} out={}",
            emitted.source_sha256,
            out_dir.display()
        );
        Ok(())
    }
}

/// `auto build --render iced`: compile and link the A2R Rust cdylib via real
/// `rustc` atomically into `gen/front/iced/<stem>.a2rmod.{rs,dll,json}`.
/// Errors preserve any previously built artifacts byte-for-byte.
pub fn build_iced_a2r_with_request(root: &Path, request: &GenerationRequest) -> AutoResult<()> {
    #[cfg(not(all(windows, feature = "ace-vue")))]
    {
        let _ = (root, request);
        Err(lane_unavailable())
    }
    #[cfg(all(windows, feature = "ace-vue"))]
    {
        admit_themes_if_pac(root)?;
        let entry = resolve_front_entry(root, request)?;
        let prepared = prepare_entry(root, &entry)?;
        let entry_str = entry.to_string_lossy().into_owned();
        let out_dir = default_output_dir(root);
        let (dll, module_sha) = auto_ui_runtime::ui::ace_a2r_guest::build_module_atomic(
            &prepared, &entry_str, &out_dir,
        )?;
        println!(
            "  ✓ Iced A2R built: engine=a2r legacy_dispatches=0 module_sha256={} dll={}",
            module_sha,
            dll.display()
        );
        Ok(())
    }
}

#[cfg(all(windows, feature = "ace-vue"))]
fn existing_module_matches(out_dir: &Path, entry: &Path, prepared: &str) -> Option<String> {
    let stem = entry.file_stem()?.to_string_lossy().into_owned();
    let receipt_path = out_dir.join(format!("{stem}.a2rmod.json"));
    let dll_path = out_dir.join(format!("{stem}.a2rmod.dll"));
    if !receipt_path.is_file() || !dll_path.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&receipt_path).ok()?;
    let doc: serde_json::Value = serde_json::from_str(&text).ok()?;
    let expected_src = sha256_hex(prepared.as_bytes());
    let actual_src = doc.get("source_sha256")?.as_str()?;
    if !actual_src.eq_ignore_ascii_case(&expected_src) {
        return None;
    }
    let module_sha = doc.get("module")?.get("sha256")?.as_str()?.to_string();
    let dll_bytes = std::fs::read(&dll_path).ok()?;
    if !sha256_hex(&dll_bytes).eq_ignore_ascii_case(&module_sha) {
        return None;
    }
    Some(module_sha)
}

/// `auto run --render iced`: ensure the A2R module is built (reusing an
/// up-to-date build artifact from `auto build --render iced` without invoking
/// `rustc` again), then launch the real Iced desktop window (`AUTO_UI_ENGINE=a2r`
/// + `AUTO_UI_A2RMOD_DIR=<gen/front/iced>`).
pub fn run_iced_a2r_with_request(
    root: &Path,
    args: Vec<String>,
    request: &GenerationRequest,
) -> Result<FlowEnd, AutoError> {
    #[cfg(not(all(windows, feature = "ace-vue")))]
    {
        let _ = (root, args, request);
        Err(lane_unavailable())
    }
    #[cfg(all(windows, feature = "ace-vue"))]
    {
        admit_themes_if_pac(root)?;
        let entry = resolve_front_entry(root, request)?;
        let prepared = prepare_entry(root, &entry)?;
        let out_dir = default_output_dir(root);
        if let Some(module_sha) = existing_module_matches(&out_dir, &entry, &prepared) {
            println!(
                "  ✓ Iced A2R reusing built module: engine=a2r legacy_dispatches=0 module_sha256={} dir={}",
                module_sha,
                out_dir.display()
            );
        } else {
            build_iced_a2r_with_request(root, request)?;
        }

        struct RestoreEnv {
            engine: Option<std::ffi::OsString>,
            mod_dir: Option<std::ffi::OsString>,
        }
        impl Drop for RestoreEnv {
            fn drop(&mut self) {
                match &self.engine {
                    Some(v) => std::env::set_var("AUTO_UI_ENGINE", v),
                    None => std::env::remove_var("AUTO_UI_ENGINE"),
                }
                match &self.mod_dir {
                    Some(v) => std::env::set_var("AUTO_UI_A2RMOD_DIR", v),
                    None => std::env::remove_var("AUTO_UI_A2RMOD_DIR"),
                }
            }
        }
        let _restore = RestoreEnv {
            engine: std::env::var_os("AUTO_UI_ENGINE"),
            mod_dir: std::env::var_os("AUTO_UI_A2RMOD_DIR"),
        };
        std::env::set_var("AUTO_UI_ENGINE", "a2r");
        std::env::set_var("AUTO_UI_A2RMOD_DIR", &out_dir);
        crate::run_vm::run_vm_ui_flow(
            root,
            args,
            &crate::rust_ui::PacSource::from_request(request),
        )
    }
}
