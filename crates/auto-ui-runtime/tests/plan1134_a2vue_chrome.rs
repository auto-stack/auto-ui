//! PLAN-1134（T-04，AC-04 / V-05）：受检包面 SFC 的 Chromium 实跑。
//!
//! 生成 025 的 `generate_package_front_sfc` 产物（`<AcePackageView/>` + 内联 store），
//! 交给 `examples/ui/ace-web-lane/tests/test_p1134_025_package_chrome.mjs` 在真实
//! Chromium 里挂载，判据见该脚本头注释：期望文本、**请求在途时交互生效**、迟到
//! 结果不改回交互、**卸载取消到达传输侧**。
//!
//! 浏览器档，`AUTO_UI_ACE_WEB_E2E=1` 才调度（与 104/980 浏览器档同纪律）：
//! 需要 node + playwright + @vue/compiler-sfc + esbuild。
#![cfg(all(windows, feature = "ace-bridge"))]

use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn node() -> String {
    std::env::var("A2TS_NODE").unwrap_or_else(|_| "node".into())
}

fn rig() -> PathBuf {
    repo_root().join("examples/ui/ace-web-lane/tests/test_p1134_025_package_chrome.mjs")
}

#[test]
fn p1134_a2vue_package_sfc_runs_in_chromium() {
    if std::env::var("AUTO_UI_ACE_WEB_E2E").as_deref() != Ok("1") {
        eprintln!("not scheduled (set AUTO_UI_ACE_WEB_E2E=1; browser tier, playwright required)");
        return;
    }
    // `P1134_A2VUE_APP` 可指向另一份等价工程（如改动前的 025），用来判定某个
    // 失败是产品缺陷还是本轮源改动引入的。
    let app = std::env::var("P1134_A2VUE_APP")
        .map(PathBuf::from)
        .unwrap_or_else(|_| repo_root().join("examples/ui/025-sys-monitor/src/front/app.at"));
    let source = std::fs::read_to_string(&app).expect("read 025 app.at");
    let modules = auto_ui_runtime::ui::ace_package_sfc::front_route_modules(&app)
        .unwrap_or_else(|error| panic!("front_route_modules: {error}"));
    let (name, sfc) = auto_ui_runtime::ui::ace_package_sfc::generate_package_front_sfc(
        &app, &source, &modules,
    )
    .unwrap_or_else(|error| panic!("A2Vue front generation failed: {error}"));
    assert_eq!(name, "App");

    let root = std::env::temp_dir().join(format!(
        "p1134-chrome-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("component.sfc"), &sfc).unwrap();
    let spec = serde_json::json!({
        "dir": root.to_str().unwrap(),
        "delay_ms": 900,
        "kill_status": 403,
        "expected": [
            "系统监视器",
            "进程列表",
            "p1134-alpha.exe",
            "p1134-bravo.exe",
            "P1134 Virtual CPU",
        ],
    });
    let spec_path = root.join("spec.json");
    std::fs::write(&spec_path, serde_json::to_string(&spec).unwrap()).unwrap();

    let out = std::process::Command::new(node())
        .arg(rig())
        .arg(&spec_path)
        .output()
        .expect("node spawn");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let _ = std::fs::remove_dir_all(&root);
    eprintln!("{stdout}");
    assert!(
        out.status.success() && stdout.contains("P1134_CHROME_OK"),
        "checked package SFC did not run in Chromium:\n{stdout}\n{stderr}"
    );
}