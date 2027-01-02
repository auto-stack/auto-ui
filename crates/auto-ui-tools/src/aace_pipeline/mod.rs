//! Native Rust AACE desktop compilation pipeline inside `auto-ui-tools`.
//!
//! Replaces `scripts/aace_*.py` stage-by-stage with zero-Python native Rust
//! execution while preserving 100% behavioral parity across AAV, AAC Release,
//! and AA2R Release builds.

pub mod app_ir;
pub mod app_view;
pub mod frontend;
pub mod package;
pub mod project_stage;
pub mod sdk_compile;
pub mod shell_pack;
pub mod store_compile;
pub mod store_ir;
pub mod store_view;

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use auto_host_runtime::aace_cli::ValidatedAaceSdk;
use sha2::{Digest, Sha256};

use crate::aace_desktop::{AaceDesktopBackend, AaceHostProfile, StageRecord};

/// Embedded Rust desktop host templates (compiled directly into `auto-ui-tool`
/// so native builds do not require the `scripts/` directory at runtime).
pub const TPL_APP_WINDOW_RS: &str = include_str!("../../../../scripts/aace_app_window.rs");
pub const TPL_CALC_CHECKS_RS: &str = include_str!("../../../../scripts/aace_calc_checks.rs");
pub const TPL_WINDOW_CHECKS_RS: &str = include_str!("../../../../scripts/aace_window_checks.rs");
pub const TPL_VIDEO_PROBE_RS: &str = include_str!("../../../../scripts/aace_video_probe.rs");
pub const TPL_STORE_HOST_RS: &str = include_str!("../../../../scripts/aace_store_host.rs");
pub const TPL_APP_HOST_RS: &str = include_str!("../../../../../auto-lang/scripts/aace_app_host.rs");
pub const TPL_PALETTE_RS: &str =
    include_str!("../../../auto-ui-runtime/examples/aace_hello_window/palette.rs");
pub const TPL_EDITOR_BRIDGE_RS: &str =
    include_str!("../../../auto-ui-compiler/src/ui_gen/editor_bridge.rs");
pub const TPL_EDITOR_OUTLINE_RS: &str =
    include_str!("../../../auto-ui-compiler/src/ui_gen/editor_outline.rs");
pub const TPL_EDITOR_ANCHOR_RS: &str =
    include_str!("../../../auto-ui-compiler/src/ui_gen/editor_anchor.rs");

/// Compute lowercase hex SHA-256 of arbitrary bytes.
pub fn sha256_bytes_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

/// Compute lowercase hex SHA-256 of a file on disk.
pub fn sha256_file_hex(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("aace.pipeline/read {}: {e}", path.display()))?;
    Ok(sha256_bytes_hex(&bytes))
}

/// Write pretty-printed JSON with a trailing newline.
pub fn write_json_pretty<T: serde::Serialize>(path: &Path, val: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(val)
        .map_err(|e| format!("aace.pipeline/json-serialize {}: {e}", path.display()))?;
    std::fs::write(path, format!("{text}\n"))
        .map_err(|e| format!("aace.pipeline/write {}: {e}", path.display()))
}

/// Rust string literal quote helper (matches Python `json.dumps(s, ensure_ascii=False)`).
pub fn rust_quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_owned())
}

/// POSIX-normalized path string (forward slashes even on Windows).
pub fn posix_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Stage ANY desktop app (both non-Store and Store packages) purely in Rust (zero Python!).
pub fn try_stage_desktop_native(
    ui_root: &Path,
    source: &Path,
    backend: AaceDesktopBackend,
    profile: AaceHostProfile,
    sdk: &ValidatedAaceSdk,
    frontend: &Path,
    vm_src: Option<&Path>,
    out_dir: &Path,
    jobs: usize,
    async_reads: &[(String, String)],
) -> Result<Option<StageRecord>, String> {
    let start = Instant::now();
    let pkg = package::resolve_app_package(ui_root, source)?;
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("aace.pipeline/mkdir-out {}: {e}", out_dir.display()))?;
    write_json_pretty(&out_dir.join("package.json"), &pkg)?;

    let (runtime_rs, component_rs, view_inv, static_lib, analyzed, generated) =
        if pkg.get("store").is_some() {
            // Store package path (100% pure Rust)
            let ast_dir = out_dir.join("ast");
            let _ = frontend::parse_store_modules_parallel(&pkg, frontend, &ast_dir, jobs)?;
            let mut program = store_ir::StoreProgram::build(pkg.clone())?;
            let (comp_rs, inv) = store_view::emit_store_view(&mut program, async_reads)?;
            let analyzed = Instant::now();

            let arities: Vec<usize> = program.functions.iter().map(|f| f.params.len()).collect();
            let handlers: Vec<bool> = program.functions.iter().map(|f| f.handler).collect();
            let partitioned = app_ir::partition_units(&program.units, &arities, &handlers, 16_500);
            let groups: Vec<std::ops::Range<usize>> =
                partitioned.iter().map(|(g, _)| g.clone()).collect();
            let p_units: Vec<sdk_compile::PartitionUnit> =
                partitioned.into_iter().map(|(_, u)| u).collect();

            let code_dir = out_dir.join("code");
            let compiled =
                sdk_compile::compile_units_parallel(&p_units, backend, sdk, &code_dir, jobs, "ui")?;
            let mut body =
                store_compile::emit_store_bindings(&program, &groups, backend, async_reads)?;
            if backend == AaceDesktopBackend::Aac && !cfg!(windows) {
                body.push_str(sdk_compile::LINUX_AAC_TRAP_RS);
            }
            let objects: Vec<std::path::PathBuf> = compiled
                .iter()
                .filter_map(|c| c.object.clone())
                .collect();
            if backend == AaceDesktopBackend::Aav {
                let vm_dir = vm_src.ok_or_else(|| "aace.pipeline/missing-vm-src".to_owned())?;
                body.push_str(&sdk_compile::emit_vm_module(vm_dir, &objects)?);
            } else {
                for c in &compiled {
                    body.push_str(&c.rust_mod);
                }
            }
            let library = if backend == AaceDesktopBackend::Aac {
                Some(sdk_compile::archive_libs(&code_dir, &objects)?)
            } else {
                None
            };
            std::fs::write(code_dir.join("runtime.rs"), body.as_bytes())
                .map_err(|e| format!("aace.pipeline/write-runtime: {e}"))?;
            let unit_records: Vec<_> = compiled.iter().map(|c| &c.record).collect();
            let fields_map: std::collections::BTreeMap<&str, (&str, &str)> = program
                .fields
                .iter()
                .map(|f| (f.key.as_str(), (f.ty.as_str(), f.slot.as_str())))
                .collect();
            let fns_meta: Vec<serde_json::Value> = program
                .functions
                .iter()
                .map(|f| {
                    serde_json::json!({
                        "name": f.name,
                        "module": f.module,
                        "symbol": f.symbol,
                        "params": f.params,
                        "result": f.result,
                        "handler": f.handler,
                        "span": [f.start, f.end],
                    })
                })
                .collect();
            write_json_pretty(
                &code_dir.join("units.json"),
                &serde_json::json!({
                    "backend": backend.as_str(),
                    "units": unit_records,
                    "sdk": sha256_file_hex(&sdk.sdk_root.join("sdk-manifest.json"))?,
                    "rust": sha256_bytes_hex(body.as_bytes()),
                    "fields": fields_map,
                    "functions": fns_meta,
                }),
            )?;
            let generated = Instant::now();
            (body, comp_rs, inv, library, analyzed, generated)
        } else {
            if !async_reads.is_empty() {
                return Err("aace.pipeline/async-read-requires-store".to_owned());
            }
            // 1. Parse all modules in parallel with AGE ui-frontend
            let trees =
                frontend::parse_app_modules_parallel(&pkg, frontend, &out_dir.join("ast"), jobs)?;

            // 2. Lower non-Store IR
            let entry_mod = pkg["entry_module"]
                .as_str()
                .ok_or("aace.pipeline/missing-entry-module")?;
            let order: Vec<String> = pkg["order"]
                .as_array()
                .ok_or("aace.pipeline/missing-order")?
                .iter()
                .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                .collect();
            let mut imports_map: HashMap<String, HashMap<String, Vec<String>>> = HashMap::new();
            if let Some(mods) = pkg["modules"].as_object() {
                for (mk, mv) in mods {
                    let mut inner = HashMap::new();
                    if let Some(imps) = mv["imports"].as_object() {
                        for (t, arr) in imps {
                            let list = arr
                                .as_array()
                                .map(|a| {
                                    a.iter()
                                        .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                                        .collect()
                                })
                                .unwrap_or_default();
                            inner.insert(t.clone(), list);
                        }
                    }
                    imports_map.insert(mk.clone(), inner);
                }
            }
            let program = app_ir::lower_desktop_program(&trees, &order, entry_mod, &imports_map)?;

            // 3. Emit view Component + verify consistency
            let entry_path =
                Path::new(pkg["entry"].as_str().ok_or("aace.pipeline/missing-entry")?);
            let entry_src = std::fs::read_to_string(entry_path)
                .map_err(|e| format!("aace.pipeline/read-entry {}: {e}", entry_path.display()))?;
            let (comp_rs, inv) = app_view::emit_non_store_view(&entry_src, &pkg)?;
            let analyzed = Instant::now();

            // 4. Compile IR partitions via SDK (AAV / AAC / AA2R)
            let (rt_rs, lib) = app_ir::compile_non_store_app(
                &program,
                backend,
                sdk,
                &out_dir.join("code"),
                vm_src,
                jobs,
                "ui",
                true,
            )?;
            let generated = Instant::now();
            (rt_rs, comp_rs, inv, lib, analyzed, generated)
        };

    // Guard against mid-compilation source edits
    let pkg_after = package::resolve_app_package(ui_root, source)?;
    if pkg["package_sha256"] != pkg_after["package_sha256"] {
        return Err("aace.pipeline/package-changed-during-compilation".to_owned());
    }

    // 5. Stage Cargo project + in-process palettes.json + stage.json
    let stage = project_stage::stage_desktop_project(&project_stage::StageInputs {
        ui_root,
        out_dir,
        backend,
        profile,
        package: &pkg,
        runtime_rs: &runtime_rs,
        component_rs: &component_rs,
        view_inventory: &view_inv,
        static_lib: static_lib.as_deref(),
        frontend_seconds: (analyzed - start).as_secs_f64(),
        compile_seconds: (generated - analyzed).as_secs_f64(),
    })?;
    Ok(Some(stage))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn ui_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf()
    }

    #[test]
    fn store_ir_and_view_lower_013_todo_and_018_book_reader() {
        let root = ui_root();
        for rel in ["examples/ui/013-todo", "examples/ui/018-book-reader"] {
            let src = root.join(rel);
            let pkg = package::resolve_app_package(&root, &src)
                .unwrap_or_else(|e| panic!("resolve {rel}: {e}"));
            assert!(pkg.get("store").is_some(), "{rel} must resolve as Store");
            let mut prog = store_ir::StoreProgram::build(pkg)
                .unwrap_or_else(|e| panic!("StoreProgram::build {rel}: {e}"));
            assert!(!prog.units.is_empty(), "{rel} must emit IR units");
            let (comp_rs, inv) = store_view::emit_store_view(&mut prog, &[])
                .unwrap_or_else(|e| panic!("emit_store_view {rel}: {e}"));
            assert!(comp_rs.contains("impl Component for App"), "{rel} component");
            assert!(inv["controls"].is_object(), "{rel} controls inventory");
        }
    }

    #[test]
    fn non_store_package_and_view_emit_002_counter() {
        let root = ui_root();
        let src = root.join("examples/ui/002-counter");
        let pkg = package::resolve_app_package(&root, &src).expect("resolve 002-counter");
        assert!(pkg.get("store").is_none());
        let entry = std::fs::read_to_string(pkg["entry"].as_str().unwrap()).unwrap();
        let (comp_rs, inv) = app_view::emit_non_store_view(&entry, &pkg).expect("emit view");
        assert!(comp_rs.contains("impl Component for App"));
        assert_eq!(inv["theme"], "Auto");
    }
}
