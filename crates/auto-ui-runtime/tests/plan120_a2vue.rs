//! PLAN-120（U06 041）A2Vue 面：原样 041 经 `generate_linked_front_sfc` 生成
//! 应用级 SFC。页面上的控件族（编辑器、menubar 族、alert-dialog、TreeView、
//! FileDialog）必须在生成物里落地，并共享同一个应用级 Store。
//!
//! 真实浏览器档是独立的环境门（`AUTO_UI_ACE_WEB_E2E`），本文件只钉**生成面**
//! 与 store 所有权：同一份产物再次生成逐字节相同。
#![cfg(feature = "ace-bridge")]

use std::path::{Path, PathBuf};

use auto_ui_runtime::ui::ace_package_sfc::generate_linked_front_sfc;

fn app_at() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/041-auto-edit/src/front/app.at")
}

fn front_modules() -> Vec<PathBuf> {
    let front = app_at().parent().unwrap().to_path_buf();
    let mut modules: Vec<PathBuf> = std::fs::read_dir(&front)
        .expect("041 front directory")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "at"))
        .filter(|path| path.file_name().is_some_and(|name| name != "app.at"))
        .collect();
    modules.sort();
    modules
}

#[test]
fn p120_auto_edit_a2vue_product_renders_the_checked_controls() {
    let app = app_at();
    let source = std::fs::read_to_string(&app).expect("041 app.at");
    let product = generate_linked_front_sfc(&app, &source, &front_modules())
        .unwrap_or_else(|error| panic!("the A2Vue lane must generate 041: {error}"))
        .expect("041 imports a same-package store, so the linked path applies");
    let app_source = &product.app;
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
    // 提供给子件；组件局部 `useEditorStore` 式的声明不算数。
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
    // 再生成一次必须逐字节相同（确定性）。
    let again = generate_linked_front_sfc(&app, &source, &front_modules())
        .expect("second generation")
        .expect("second product");
    assert_eq!(product.app, again.app, "the A2Vue product must be deterministic");
}
