//! PLAN-120（U06 041）A2Vue 面：原样 041 经 `generate_linked_front_sfc` 生成
//! 应用级 SFC。页面上的控件族（编辑器、menubar 族、alert-dialog、TreeView、
//! FileDialog）必须在生成物里落地，并共享同一个应用级 Store。
//!
//! 生成本身（两遍 + 确定性核对）在显式准备档
//! `cargo run -p auto-ui-runtime --features ace-bridge --example p120_a2vue_prepare`
//! 完成；本用例只消费它写出的 source-bound 产物（源文件哈希不一致即失败），
//! 以守住 10 s 的日用例预算。真实浏览器档仍是独立的环境门（`AUTO_UI_ACE_WEB_E2E`）。
#![cfg(feature = "ace-bridge")]

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

fn prepared_dir() -> PathBuf {
    std::env::var("P120_A2VUE_PREPARED").map(PathBuf::from).unwrap_or_else(|_| {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/p120-a2vue")
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn p120_auto_edit_a2vue_product_renders_the_checked_controls() {
    let dir = prepared_dir();
    let manifest = match std::fs::read_to_string(dir.join("manifest.json")) {
        Ok(manifest) => manifest,
        Err(_) => {
            // 排窗约定与浏览器档一致：准备档是显式步骤（`p120_a2vue_prepare`），
            // 干净检出上没有 `target/` 产物时按 not scheduled 跳过，不红。
            eprintln!(
                "p120_auto_edit_a2vue: not scheduled (run `cargo run -p auto-ui-runtime \
                 --features ace-bridge --example p120_a2vue_prepare` first; looked in {})",
                dir.display()
            );
            return;
        }
    };
    let manifest: serde_json::Value = serde_json::from_str(&manifest).expect("manifest JSON");
    // Source-bound: every recorded source must still hash to its recorded value,
    // otherwise the prepared product no longer describes this tree.
    for entry in manifest["sources"].as_array().expect("manifest sources") {
        let path = Path::new(entry["path"].as_str().expect("source path"));
        let bytes = std::fs::read(path).unwrap_or_else(|error| {
            panic!("prepared source {} is unreadable: {error}", path.display())
        });
        assert_eq!(
            sha256_hex(&bytes),
            entry["sha256"].as_str().expect("source hash"),
            "{} changed since the preparation; re-run p120_a2vue_prepare",
            path.display()
        );
    }
    assert_eq!(
        manifest["identical"],
        true,
        "the preparation must verify two byte-identical generations"
    );
    let app_source = std::fs::read_to_string(dir.join("app.sfc")).expect("prepared app SFC");
    assert_eq!(
        sha256_hex(app_source.as_bytes()),
        manifest["product_sha256"].as_str().expect("product hash"),
        "the prepared product bytes must match their manifest hash"
    );
    // 控件族（受检发射面实际拼写）：编辑器与菜单条是元素 tag 字面量，树/文件
    // 对话框是包控件子件位（`tag: "TreeView"`），确认弹层是 `alert-dialog` 元素。
    for expected in [
        "a2x_str_lit(\"code_editor\")",
        "\"menubar-item\"",
        "a2x_str_lit(\"alert-dialog\")",
        "tag: \"TreeView\"",
        "tag: \"FileDialog\"",
    ] {
        assert!(
            app_source.contains(expected),
            "the generated app must render `{expected}`:\n{}",
            &app_source[..app_source.len().min(1200)]
        );
    }
    // 应用级 Store 所有权：生成物必须绑定**包级** store 条目并由应用 owner
    // 提供给子件；组件局部 `useEditorStore` 式的声明不算数。主线的多 Store
    // 发射形是 `[[module, name, fields], …]`。
    assert!(
        app_source.contains(
            "aceRoutedStoreBinding = [[\"app::editor_store\",\"EditorStore\","
        ),
        "the generated app must bind the application-level editor_store"
    );
    assert!(
        app_source.contains("provideRoutedStore"),
        "the generated app must provide the routed-store scope to its children"
    );
}