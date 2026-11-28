//! PLAN-1135（T-04 / AC-02）：**真实 CollectionView** 在受检 Iced 车道上按窗口取数。
//!
//! 页面是 029 的最小宿主（与 A2Vue 浏览器档同一份）：挂 `packages/collection-view`
//! 里真实的 `CollectionView`，收到 `rangeRequested` 就恰好装载被请求的区间，并把
//! 请求原样留在模型的 `last` 里。无头宿主没有渲染器读回几何，所以区间由宿主的投递
//! 接口直接交给子控件，和真实读回走同一条子事件路径。
//!
//! 组件自己声明的规则：请求区间是可见范围外加 6 项余量；Home/End 走到逻辑两端。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/ui980.rs"]
mod ui980;

use auto_ui_runtime::ui::ace_node_desktop::{
    AceNodeDesktopWindow, NodeDesktopBridge, StepOutcome, current_session,
};
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;
use std::path::{Path, PathBuf};

const COUNT: usize = 100;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The smallest host that serves a windowed page (the same one the A2Vue
/// browser tier mounts).
const APP: &str = include_str!("plan1135_collection_host.at");

struct Host {
    bridge: NodeDesktopBridge,
    _window: AceNodeDesktopWindow,
    node: usize,
    position: Vec<usize>,
    root: PathBuf,
}

impl Host {
    fn open() -> Host {
        let root = std::env::temp_dir().join(format!(
            "p1135-collection-seam-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("src/front")).unwrap();
        std::fs::create_dir_all(root.join("src/back")).unwrap();
        std::fs::write(
            root.join("pac.at"),
            "name: \"p1135-collection\"\nversion: \"0.1.0\"\nscene: \"ui\"\napi: \"rust\"\n",
        )
        .unwrap();
        let collection = slashes(&repo_root().join("packages/collection-view"));
        let app = root.join("src/front/app.at");
        std::fs::write(&app, APP.replace("__CV__", &collection)).unwrap();
        std::fs::write(
            root.join("src/back/api.at"),
            "pub type Info { status str }\n",
        )
        .unwrap();

        ui980::require_prepared();
        let mut bridge = NodeDesktopBridge::load_app(&app, 1, &|source| source.to_string())
            .unwrap_or_else(|error| {
                panic!("the real CollectionView must load on the checked Iced lane: {error}")
            });
        bridge.open().expect("open");
        let window = AceNodeDesktopWindow::default();
        let (node, position) = current_session(|session| {
            let frame = session.package_frame(0).unwrap();
            let viewports = frame.viewports.clone();
            assert_eq!(viewports.len(), 1, "one windowed child: {viewports:?}");
            assert_eq!(
                viewports[0].handler, "Viewport",
                "the child names its viewport handler"
            );
            (viewports[0].node, viewports[0].position.clone())
        })
        .unwrap();
        Host {
            bridge,
            _window: window,
            node,
            position,
            root,
        }
    }

    /// The last range request the page answered.
    fn last(&self) -> String {
        self.bridge
            .states(0)
            .expect("instance 0 live")
            .into_iter()
            .find(|(field, _)| field == "last")
            .map(|(_, value)| match value {
                AceStateValue::Str(text) => text,
                other => panic!("last is not text: {other:?}"),
            })
            .expect("the page keeps its last request")
    }

    /// Hand the child one `str` payload and run until the page is idle.
    fn send(&mut self, handler: &str, payload: &str) {
        self.bridge
            .dispatch_child_viewport(0, self.node, &self.position, handler, payload)
            .unwrap_or_else(|error| panic!("the child takes {handler}: {error}"));
        for _ in 0..40 {
            let outcome = self.bridge.step();
            if matches!(outcome, StepOutcome::Idle) && !self.bridge.package_http_in_flight() {
                break;
            }
        }
    }

    /// `(start, end)` of the page's last request.
    fn window(&self) -> (i64, i64) {
        let last = self.last();
        let at = last.find('{').expect("a request");
        let request: serde_json::Value =
            serde_json::from_str(&last[at..]).expect("the request is JSON");
        (
            request["start"].as_i64().expect("start"),
            request["end"].as_i64().expect("end"),
        )
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The first visible range: three columns of seven rows at the top of the page.
const TOP: &str = r#"{"start":0,"end":21,"cols":3,"offset":0,"viewportH":843,"contentH":3718}"#;

#[test]
fn plan1135_the_real_collection_view_asks_for_the_visible_range() {
    let mut host = Host::open();
    assert_eq!(
        host.last(),
        "none",
        "nothing is asked before the host delivers a range"
    );

    host.send("Viewport", TOP);
    assert_eq!(
        host.window(),
        (0, 27),
        "the visible items plus the margin, not the page"
    );

    // The same delivery again asks for nothing more.
    host.send("Viewport", TOP);
    assert_eq!(host.window(), (0, 27));

    // One column: the rows on screen need [0,7), which the loaded window covers.
    host.send(
        "Viewport",
        r#"{"start":0,"end":7,"cols":1,"offset":0,"viewportH":843,"contentH":13208}"#,
    );
    assert_eq!(host.window(), (0, 27), "a covered range asks for nothing");

    // Three columns again, scrolled a little: rows 1..8 are visible.
    host.send(
        "Viewport",
        r#"{"start":0,"end":24,"cols":3,"offset":60,"viewportH":843,"contentH":3718}"#,
    );
    assert_eq!(host.window(), (0, 30));
}

#[test]
fn plan1135_the_real_collection_view_walks_past_the_loaded_window() {
    let mut host = Host::open();
    host.send("Viewport", TOP);
    assert_eq!(host.window(), (0, 27));

    // End goes to the logical end: the tail is asked for (the item and a row of margin).
    host.send("Move", "end");
    let tail = host.window();
    assert_eq!(
        tail,
        (93, COUNT as i64),
        "the page tail, not the last loaded item"
    );
    let _ = tail;

    // Home comes back to the top: the first item and its margin.
    host.send("Move", "home");
    assert_eq!(host.window(), (0, 7), "the first item and the margin");

    // Until the viewport moves, the same delivery does not displace what the
    // key asked for; once it moves, the window follows what is on screen.
    host.send("Viewport", TOP);
    assert_eq!(host.window(), (0, 7), "the key's request is not displaced");
    host.send(
        "Viewport",
        r#"{"start":0,"end":24,"cols":3,"offset":10,"viewportH":843,"contentH":3718}"#,
    );
    assert_eq!(
        host.window(),
        (0, 30),
        "the viewport moved: the window follows it"
    );
    // A step that lands inside the loaded window asks for nothing.
    host.send("Move", "right");
    assert_eq!(host.window(), (0, 30), "one column to the right is loaded");
}
