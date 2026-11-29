//! PLAN-1156（T-04 / AC-03）：**原 029 整页**在受检 A2Vue 车道（浏览器前端 + 受检 back proxy）。
//!
//! 页面是 `examples/ui/029-photo-gallery` 工程生成的受检 SFC，没有替身。两例：
//!
//! - 生成的受检 SFC 带上原页的文案与窗口数据源（日常档）；
//! - 真实 Chromium 里的启动、首窗、网格的首个区间、滚动、选择与查看器（浏览器档，
//!   `AUTO_UI_ACE_WEB_E2E=1`，需要 Playwright；窗口与缩略图走受检 back proxy 的真实回环）。
//!
//! 浏览器档需要按序跑（`--test-threads 1`）：它和 1135 的浏览器档共用进程级的环境变量。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/p1135_gallery.rs"]
mod page_support;
#[path = "support/ui980.rs"]
mod ui980;

use page_support::*;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn node() -> String {
    std::env::var("AUTO_NODE_BIN").unwrap_or_else(|_| "node".to_string())
}

/// The checked SFC of the original page, or the generator's own refusal.
fn generate() -> Result<String, String> {
    let app = repo_root().join(GALLERY).join("src/front/app.at");
    let source = std::fs::read_to_string(&app).map_err(|error| error.to_string())?;
    let modules = auto_ui_runtime::ui::ace_package_sfc::front_route_modules(&app)
        .map_err(|error| format!("front_route_modules: {error}"))?;
    auto_ui_runtime::ui::ace_package_sfc::generate_package_front_sfc(&app, &source, &modules)
        .map(|(_, sfc)| sfc)
}

#[test]
fn p1156_the_original_gallery_generates_its_checked_page() {
    let sfc = generate().unwrap_or_else(|error| {
        panic!("the original gallery must generate on the checked A2Vue lane: {error}")
    });
    for expected in [
        "相册",
        "查看大图",
        "收藏选中",
        "auto:back:/api/photos/window",
        "auto:back:/api/photos/neighbors",
        "rangeRequested",
        "rows_cache",
    ] {
        assert!(
            sfc.contains(expected),
            "missing `{expected}` in the generated page"
        );
    }
}

#[test]
fn p1156_the_original_gallery_runs_in_chromium() {
    if std::env::var("AUTO_UI_ACE_WEB_E2E").as_deref() != Ok("1") {
        eprintln!("not scheduled (set AUTO_UI_ACE_WEB_E2E=1; browser tier, playwright required)");
        return;
    }
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let photos = fixture(COUNT);
    settle(&photos);
    let project = repo_root().join(GALLERY);
    // The split lane: the checked back proxy answers the page's windows and
    // thumbnails from the fixture photo root, over real loopback HTTP.
    let topology = topology(
        "split",
        &photos.to_string_lossy(),
        &project.join("src/back/api.at"),
    );
    let sfc =
        generate().unwrap_or_else(|error| panic!("the original gallery must generate: {error}"));
    let root = std::env::temp_dir().join(format!(
        "p1156-gallery-chrome-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("component.sfc"), &sfc).unwrap();
    // `P1156_KEEP_DIR`: keep the compiled page for walkthroughs.
    if let Ok(keep) = std::env::var("P1156_KEEP_DIR") {
        let _ = std::fs::create_dir_all(&keep);
        let _ = std::fs::copy(
            root.join("component.sfc"),
            Path::new(&keep).join("gallery.sfc"),
        );
    }
    let back = std::env::var(auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV)
        .expect("the split topology sets the back proxy's app base");
    let spec_path = root.join("spec.json");
    std::fs::write(
        &spec_path,
        serde_json::json!({ "dir": slashes(&root), "count": COUNT, "page": 50, "back": back })
            .to_string(),
    )
    .unwrap();

    let started = std::time::Instant::now();
    let out = std::process::Command::new(node())
        .arg(repo_root().join("examples/ui/ace-web-lane/tests/test_p1156_gallery_chrome.mjs"))
        .arg(&spec_path)
        .output()
        .expect("node spawn");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&photos);
    drop(topology);
    eprintln!(
        "[P1156-CHROME] {} ms\n{stdout}\n{stderr}",
        started.elapsed().as_millis()
    );
    assert!(
        stdout.contains("P1156_CHROME_OK"),
        "the original gallery did not pass in Chromium:\n{stdout}\n{stderr}"
    );
}
