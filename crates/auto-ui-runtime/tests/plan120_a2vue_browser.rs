//! PLAN-120（T-06，V-04）：041 的 A2Vue 浏览器档。
//!
//! 排窗条件：`AUTO_UI_ACE_WEB_E2E=1`（浏览器档）且 `P120_A2VUE_PROJECT` 指向
//! 已 `pnpm install && vite build` 的生成工程；两者缺一即打印 not scheduled 并
//! 返回（与仓库既有浏览器档同律）。准备步骤见计划 §8 T-06：
//! `cargo run -p auto-ui-runtime --features ace-bridge --example p120_a2vue_prepare`
//! 生成受检 SFC，`auto.exe build --render vue --strict --gen-only` 生成 Vue 工程，
//! 再 `pnpm install && vite build`。脚本本体在
//! `examples/ui/041-auto-edit/tests/a2vue_browser_smoke.cjs`。
#![cfg(feature = "ace-bridge")]

use std::path::Path;

#[test]
fn p120_auto_edit_a2vue_browser_mounts_and_saves() {
    if std::env::var("AUTO_UI_ACE_WEB_E2E").ok().as_deref() != Some("1") {
        eprintln!(
            "p120_auto_edit_a2vue_browser: not scheduled (set AUTO_UI_ACE_WEB_E2E=1; \
             playwright + a built 041 Vue project required)"
        );
        return;
    }
    let project = match std::env::var("P120_A2VUE_PROJECT") {
        Ok(path) => path,
        Err(_) => {
            eprintln!(
                "p120_auto_edit_a2vue_browser: not scheduled (set P120_A2VUE_PROJECT to the built \
                 041 Vue project; see PLAN-120 §8 T-06)"
            );
            return;
        }
    };
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/ui/041-auto-edit/tests/a2vue_browser_smoke.cjs");
    let node = std::env::var("A2TS_NODE").unwrap_or_else(|_| "node".into());
    let output = std::process::Command::new(&node)
        .arg(&script)
        .arg(&project)
        .output()
        .expect("node spawn");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains("P120_A2VUE_OK"),
        "browser lane: {stdout} / {stderr}"
    );
}