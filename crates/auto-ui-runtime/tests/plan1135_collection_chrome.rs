//! PLAN-1135（T-04 / AC-02）：**真实 CollectionView** 在受检 A2Vue 车道上按窗口取数。
//!
//! 页面是 029 的最小宿主：挂 `packages/collection-view` 里真实的 `CollectionView`，
//! 收到 `rangeRequested` 就恰好装载被请求的区间。两例：
//!
//! - 生成的受检 SFC 带上组件的 viewport handler 与页面对区间请求的消费（日常档）；
//! - 真实 Chromium 里的占位卡、请求区间、换列一致与键盘越窗（浏览器档，
//!   `AUTO_UI_ACE_WEB_E2E=1`，需要 Playwright）。
//!
//! 组件的几何由它自己声明：网格模式一张卡 132 px，列表顶距 8 px，列数随窗口宽度
//! 1 / 2 / 3（640 / 1024 px）。夹具按这份声明核对「实际网格 × 请求区间」。
#![cfg(all(windows, feature = "ace-bridge"))]

use std::path::{Path, PathBuf};

const COUNT: usize = 100;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn node() -> String {
    std::env::var("AUTO_NODE_BIN").unwrap_or_else(|_| "node".to_string())
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The smallest host that serves a windowed page: it loads exactly the range
/// the grid asks for and shows the request.
const APP: &str = include_str!("plan1135_collection_host.at");

fn scratch() -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "p1135-collection-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(root.join("src/front")).unwrap();
    root
}

fn write_project(root: &Path) -> PathBuf {
    let collection = slashes(&repo_root().join("packages/collection-view"));
    std::fs::write(
        root.join("pac.at"),
        "name: \"p1135-collection\"\nversion: \"0.1.0\"\nscene: \"ui\"\napi: \"rust\"\n",
    )
    .unwrap();
    let app_path = root.join("src/front/app.at");
    std::fs::write(&app_path, APP.replace("__CV__", &collection)).unwrap();
    app_path
}

/// The checked SFC of the page, or the generator's own refusal.
fn generate(app: &Path) -> Result<String, String> {
    let source = std::fs::read_to_string(app).map_err(|error| error.to_string())?;
    let modules = auto_ui_runtime::ui::ace_package_sfc::front_route_modules(app)
        .map_err(|error| format!("front_route_modules: {error}"))?;
    auto_ui_runtime::ui::ace_package_sfc::generate_package_front_sfc(app, &source, &modules)
        .map(|(_, sfc)| sfc)
}

#[test]
fn plan1135_the_real_collection_view_generates_a_checked_sfc() {
    let root = scratch();
    let app = write_project(&root);
    let sfc = generate(&app).unwrap_or_else(|error| {
        panic!("the real CollectionView must generate on the checked A2Vue lane: {error}")
    });
    for expected in ["rangeRequested", "widget:viewport"] {
        assert!(
            sfc.contains(expected),
            "missing `{expected}` in the generated page"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn plan1135_the_real_collection_view_runs_in_chromium() {
    if std::env::var("AUTO_UI_ACE_WEB_E2E").as_deref() != Ok("1") {
        eprintln!("not scheduled (set AUTO_UI_ACE_WEB_E2E=1; browser tier, playwright required)");
        return;
    }
    let root = scratch();
    let app = write_project(&root);
    let sfc = generate(&app)
        .unwrap_or_else(|error| panic!("the real CollectionView must generate: {error}"));
    std::fs::write(root.join("component.sfc"), &sfc).unwrap();
    // `P1135_KEEP_DIR`: keep the compiled page for walkthroughs.
    if let Ok(keep) = std::env::var("P1135_KEEP_DIR") {
        let _ = std::fs::create_dir_all(&keep);
        let _ = std::fs::copy(
            root.join("component.sfc"),
            Path::new(&keep).join("collection.sfc"),
        );
    }
    let spec_path = root.join("spec.json");
    std::fs::write(
        &spec_path,
        serde_json::json!({ "dir": slashes(&root), "count": COUNT }).to_string(),
    )
    .unwrap();

    let out = std::process::Command::new(node())
        .arg(repo_root().join("examples/ui/ace-web-lane/tests/test_p1135_collection_chrome.mjs"))
        .arg(&spec_path)
        .output()
        .expect("node spawn");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let _ = std::fs::remove_dir_all(&root);
    eprintln!("{stdout}");
    assert!(
        stdout.contains("P1135_CHROME_OK"),
        "the real CollectionView did not pass in Chromium:\n{stdout}\n{stderr}"
    );
}
