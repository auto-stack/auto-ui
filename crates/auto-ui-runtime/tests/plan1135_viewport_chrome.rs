//! PLAN-1135（T-03 S4 / AC-02）：受检 A2Vue 车道的视口接缝。
//!
//! 一个最小页面挂一个**按 CollectionView 同一协议写的**窗口化组件（绑定
//! `"widget:viewport"`、声明行高、为每个未载入位置画占位卡、按视口需要请求区间），
//! 生成受检包面 SFC，交给 `examples/ui/ace-web-lane/tests/test_p1135_viewport_chrome.mjs`
//! 在真实 Chromium 里挂载。判据见该脚本头注释：占位卡、范围请求、换列一致、
//! 键盘越窗。
//!
//! 为什么不用真实 CollectionView：它在两条受检车道上都被同一个 `owned clone`
//! 缺陷挡在装载之前（`collection_view.at` 的 `disabled: .disabled`，归 PLAN-131），
//! 与本接缝无关。接缝本身先在这个替身上取证；真实组件的运行证据待上游修复。
//!
//! 浏览器档，`AUTO_UI_ACE_WEB_E2E=1` 才调度（与 104/980/1134 浏览器档同纪律）：
//! 需要 node + playwright + @vue/compiler-sfc + esbuild。
#![cfg(all(windows, feature = "ace-bridge"))]

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn node() -> String {
    std::env::var("A2TS_NODE").unwrap_or_else(|_| "node".into())
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The host page: it answers `rangeRequested` by loading exactly the items asked
/// for and shows the request.
const APP: &str = r#"widget App {
    use { package: widgets from "__WIDGETS__" }
    msg { Range(str) }
    model {
        var rows List = []
        var offset int = 0
        var last str = "none"
    }
    on {
        .Range(ev str) -> {
            try {
                let request = json.parse(ev)
                var loaded List = []
                var i int = request.start
                while i < request.end {
                    loaded.push("item-" + i.str())
                    i = i + 1
                }
                .rows = loaded
                .offset = request.start
                .last = ev
            } catch {}
        }
    }
    view {
        col (style: "h-screen w-full flex flex-col") {
            text f"got:${.last}" { id: "got" }
            PaneGrid (count: 100, offset: .offset, rows: .rows, onrangeRequested: .Range($event)) {}
        }
    }
}
"#;

/// A windowed page that follows the CollectionView protocol: it binds
/// `"widget:viewport"`, declares the scroll container's row pitch, draws a
/// placeholder for every unloaded position and asks for what the viewport needs.
const PANE: &str = r#"fn p1135_slots(count int) List {
    var out List = []
    var i int = 0
    while i < count {
        out.push(i)
        i = i + 1
    }
    return out
}

widget PaneGrid (count: int = 100, offset: int = 0, rows: List = []) {
    msg { Viewport(str), End, FocusWanted, "rangeRequested"(str) }
    bind { "widget:viewport" -> .Viewport }
    model {
        var last str = "none"
        var req str = ""
        var focused str = "none"
        var want int = -1
        var held str = ""
    }
    computed {
        before => p1135_slots(.offset)
        after => p1135_slots(.count - .offset - .rows.len())
    }
    view {
        text f"got:${.last}" { id: "got" }
        text f"focus:${.focused}" { id: "focus" }
        text f"vp:${.last}" { id: "vp" }
        col (id: "pane", style: "flex-1 min-h-0 overflow-auto", row-height: "100", list-top: "8", item-count: .count.to(int).str()) {
            grid (style: "grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-1 w-full p-2") {
                for slot in .before {
                    col (class: "p1135-placeholder", style: "w-full h-24") {}
                }
                for item in .rows {
                    button (id: "card-" + item, text: item, style: "h-24", onkeydown.end.self.prevent: .End) {}
                }
                for slot in .after {
                    col (class: "p1135-placeholder", style: "w-full h-24") {}
                }
            }
        }
    }
    on {
        .Viewport(payload str) -> {
            .last = payload
            // Rows that arrived are on the page by the time a delivery runs.
            .FocusWanted()
            // While a key moved somewhere that is not loaded yet and the viewport
            // has not moved since, do not ask for the visible range again: that
            // would displace the request the key made.
            if .held != "" {
                if payload == .held { return }
                .held = ""
            }
            try {
                let v = json.parse(payload)
                var lo int = v.start - 6
                if lo < 0 { lo = 0 }
                var hi int = v.end + 6
                var top int = .count.to(int)
                if hi > top { hi = top }
                var at int = .offset.to(int)
                let covered bool = at <= lo && at + .rows.len() >= hi
                let key str = lo.str() + ":" + hi.str()
                if !covered && key != .req {
                    .req = key
                    ."rangeRequested"(json.stringify({start: lo, end: hi}))
                }
            } catch {}
        }
        .End -> {
            var hi int = 0
            hi = .count.to(int)
            var lo int = .count.to(int) - 6
            if lo < 0 { lo = 0 }
            var at int = .offset.to(int)
            let covered bool = at + .rows.len() >= hi
            let key str = "end:" + hi.str()
            .want = .count.to(int) - 1
            .held = .last
            if !covered && key != .req {
                .req = key
                ."rangeRequested"(json.stringify({start: lo, end: hi}))
            } else {
                .FocusWanted()
            }
        }
        .FocusWanted -> {
            if .want >= 0 {
                var at int = .want - .offset.to(int)
                if at >= 0 && at < .rows.len() {
                    var want int = .want
                    .want = -1
                    .focused = "item-" + want.str()
                    ui.focus("[id='card-item-" + want.str() + "']")
                }
            }
        }
    }
}
"#;

fn scratch() -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "p1135-chrome-{}-{}",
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
    let widgets = root.join("packages/widgets");
    std::fs::create_dir_all(&widgets).unwrap();
    std::fs::write(widgets.join("pane_grid.at"), PANE).unwrap();
    let widgets = slashes(&widgets);
    std::fs::write(
        root.join("pac.at"),
        format!(
            "name: \"p1135-seam\"\nversion: \"0.1.0\"\nscene: \"ui\"\napi: \"rust\"\n\ndep widgets {{\n    path: \"{widgets}\"\n}}\n"
        ),
    )
    .unwrap();
    let app_path = root.join("src/front/app.at");
    std::fs::write(&app_path, APP.replace("__WIDGETS__", &widgets)).unwrap();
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
fn plan1135_windowed_page_generates_a_checked_sfc() {
    let root = scratch();
    let app = write_project(&root);
    let sfc =
        generate(&app).unwrap_or_else(|error| panic!("the windowed page must generate: {error}"));
    assert!(
        sfc.contains("viewportHandler: \"Viewport\""),
        "the runtime learns the viewport handler:\n{sfc}"
    );
    assert!(
        sfc.contains("rangeRequested"),
        "the page consumes the range request"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn plan1135_windowed_page_runs_in_chromium() {
    if std::env::var("AUTO_UI_ACE_WEB_E2E").as_deref() != Ok("1") {
        eprintln!("not scheduled (set AUTO_UI_ACE_WEB_E2E=1; browser tier, playwright required)");
        return;
    }
    let root = scratch();
    let app = write_project(&root);
    let sfc =
        generate(&app).unwrap_or_else(|error| panic!("the windowed page must generate: {error}"));
    std::fs::write(root.join("component.sfc"), &sfc).unwrap();
    // `P1135_KEEP_DIR`: keep the compiled page for walkthroughs.
    if let Ok(keep) = std::env::var("P1135_KEEP_DIR") {
        let _ = std::fs::create_dir_all(&keep);
        let _ = std::fs::copy(
            root.join("component.sfc"),
            Path::new(&keep).join("component.sfc"),
        );
    }
    let spec_path = root.join("spec.json");
    std::fs::write(
        &spec_path,
        serde_json::json!({ "dir": slashes(&root), "count": 100 }).to_string(),
    )
    .unwrap();

    let out = std::process::Command::new(node())
        .arg(repo_root().join("examples/ui/ace-web-lane/tests/test_p1135_viewport_chrome.mjs"))
        .arg(&spec_path)
        .output()
        .expect("node spawn");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let _ = std::fs::remove_dir_all(&root);
    eprintln!("{stdout}");
    assert!(
        out.status.success() && stdout.contains("P1135_CHROME_OK"),
        "the windowed page did not pass in Chromium:\n{stdout}\n{stderr}"
    );
}
