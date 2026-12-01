//! PLAN-1074 T-03 census over the 70 Widgets gallery pages.
//!
//! Explicit build lane (`#[ignore]`d, invokes rustc): builds each page's A2R
//! module from the product preparation and reports named rejections. The
//! durable pass/fail ledger lives in the Plan; window runs consume the same
//! `<stem>.a2rmod.json` pairs.

#![cfg(all(windows, feature = "ace-bridge"))]

use std::path::PathBuf;

#[test]
#[ignore = "explicit census: invokes rustc per page"]
fn widgets_page_census() {
    let pages = PathBuf::from("D:/autostack/auto-os/widgets-gallery/src/front/pages");
    let root = PathBuf::from("D:/autostack/auto-os/widgets-gallery");
    let out_root = PathBuf::from("D:/autostack/plan-artifacts/plan-1074/sweep-widgets");
    let mut ok = 0;
    let mut failed = Vec::new();
    for entry in std::fs::read_dir(&pages).expect("pages dir") {
        let page = entry.expect("entry").path();
        if page.extension().and_then(|e| e.to_str()) != Some("at") {
            continue;
        }
        let name = page.file_stem().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&page).expect("page readable");
        let prepared =
            match auto_ui_runtime::ui::ace_source_prep::prepare_component_source(&root, &src) {
                Ok(p) => p.source,
                Err(e) => {
                    failed.push((name.clone(), format!("prep: {e}")));
                    continue;
                }
            };
        let out = out_root.join(&name);
        match auto_ui_runtime::ui::ace_a2r_guest::build_module(
            &prepared,
            &page.to_string_lossy(),
            &out,
        ) {
            Ok(_) => ok += 1,
            Err(e) => {
                let first = e.lines().next().unwrap_or("").to_string();
                failed.push((name, first));
            }
        }
    }
    eprintln!("widgets census: {ok} ok, {} failed", failed.len());
    for (name, reason) in &failed {
        eprintln!("  FAIL {name}: {reason}");
    }
}
