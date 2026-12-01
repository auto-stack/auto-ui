//! PLAN-1074 T-03 census: which UI pages produce an A2R module?
//!
//! Explicit diagnostic lane (invokes rustc per page, `#[ignore]`d): it
//! builds every `examples/ui/*/src/front/app.at` through the same prepared
//! source the product window hands the bridge and reports the named
//! rejection of each page the A2R producer cannot carry yet. The durable
//! denominator/classification lives in the Plan; this keeps it reproducible.

#![cfg(all(windows, feature = "ace-bridge"))]

use std::path::{Path, PathBuf};

fn prepared(page: &Path) -> Result<String, String> {
    let src = std::fs::read_to_string(page).map_err(|e| e.to_string())?;
    let mut root = page.to_path_buf();
    while !root.join("pac.at").is_file() {
        if !root.pop() {
            return Err("no pac.at ancestor".to_string());
        }
    }
    auto_ui_runtime::ui::ace_source_prep::prepare_component_source(&root, &src)
        .map(|p| p.source)
        .map_err(|e| e.to_string())
}

#[test]
#[ignore = "explicit census: invokes rustc per page"]
fn plan1074_page_census() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let ui_root = manifest.join("../../examples/ui");
    let out_root = PathBuf::from("D:/autostack/plan-artifacts/plan-1074/sweep");
    let mut ok = 0;
    let mut failed = Vec::new();
    for entry in std::fs::read_dir(&ui_root).expect("ui dir") {
        let dir = entry.expect("entry").path();
        let page = dir.join("src/front/app.at");
        if !page.is_file() {
            continue;
        }
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        let src = match prepared(&page) {
            Ok(s) => s,
            Err(e) => {
                failed.push((name.clone(), format!("prep: {e}")));
                continue;
            }
        };
        let out = out_root.join(&name);
        match auto_ui_runtime::ui::ace_a2r_guest::build_module(&src, &page.to_string_lossy(), &out)
        {
            Ok(_) => ok += 1,
            Err(e) => {
                let first = e.lines().next().unwrap_or("").to_string();
                failed.push((name, first));
            }
        }
    }
    eprintln!("census: {ok} ok, {} failed", failed.len());
    for (name, reason) in &failed {
        eprintln!("  FAIL {name}: {reason}");
    }
}
