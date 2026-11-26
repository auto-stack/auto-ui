//! PLAN-120（T-06）：041 的 A2Vue 生成面显式准备档。
//!
//! 日用例 `plan120_a2vue` 不再在测试里跑两次约 11 秒的整应用生成；本档一次
//! 生成两遍并逐字节核对，把产物、源文件哈希与确定性结论写进
//! `target/p120-a2vue/`，测试只读该 source-bound 产物。
//!
//! 用法：`cargo run -p auto-ui-runtime --features ace-bridge --example p120_a2vue_prepare [-- <out-dir>]`

use std::path::{Path, PathBuf};

use auto_ui_runtime::ui::ace_package_sfc::generate_linked_front_sfc;
use sha2::{Digest, Sha256};

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn app_at() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/041-auto-edit/src/front/app.at")
}

fn front_modules(app: &Path) -> Vec<PathBuf> {
    let front = app.parent().unwrap().to_path_buf();
    let mut modules: Vec<PathBuf> = std::fs::read_dir(&front)
        .expect("041 front directory")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "at"))
        .filter(|path| path.file_name().is_some_and(|name| name != "app.at"))
        .collect();
    modules.sort();
    modules
}

fn main() {
    let out = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/p120-a2vue")
    });
    std::fs::create_dir_all(&out).expect("create the preparation directory");
    let app = app_at();
    let source = std::fs::read_to_string(&app).expect("041 app.at");
    let modules = front_modules(&app);
    let product = generate_linked_front_sfc(&app, &source, &modules)
        .unwrap_or_else(|error| panic!("the A2Vue lane must generate 041: {error}"))
        .expect("041 imports a same-package store, so the linked path applies");
    let again = generate_linked_front_sfc(&app, &source, &modules)
        .expect("second generation")
        .expect("second product");
    let identical = product.app == again.app;
    let mut sources = vec![serde_json::json!({
        "path": app.display().to_string(),
        "sha256": sha256_hex(source.as_bytes()),
    })];
    for module in &modules {
        let bytes = std::fs::read(module).expect("front module");
        sources.push(serde_json::json!({
            "path": module.display().to_string(),
            "sha256": sha256_hex(&bytes),
        }));
    }
    let manifest = serde_json::json!({
        "app": app.display().to_string(),
        "sources": sources,
        "product_sha256": sha256_hex(product.app.as_bytes()),
        "identical": identical,
    });
    std::fs::write(out.join("app.sfc"), &product.app).expect("write the prepared SFC");
    std::fs::write(
        out.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).expect("manifest"),
    )
    .expect("write the manifest");
    if !identical {
        eprintln!("p120_a2vue_prepare: the two generations differ");
        std::process::exit(1);
    }
    println!(
        "p120_a2vue_prepare: {} bytes -> {}",
        product.app.len(),
        out.display()
    );
}