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
        Host::open_with(100)
    }

    fn open_with(count: usize) -> Host {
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
        std::fs::write(
            &app,
            APP.replace("__CV__", &collection)
                .replace("itemCount: 100", &format!("itemCount: {count}")),
        )
        .unwrap();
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
            if matches!(self.bridge.step(), StepOutcome::Idle)
                && !self.bridge.package_http_in_flight()
            {
                break;
            }
        }
    }

    /// `(cards, placeholders)` in the child's frame, and the component's
    /// instance token (the root carries it in its id).
    fn frame_counts(&self) -> (usize, usize, String) {
        current_session(|session| {
            let frame = session.package_frame(0).unwrap();
            let mut cards = 0;
            let mut placeholders = 0;
            let mut token = String::new();
            fn walk(
                items: &[ace_av::age_package::WidgetViewItem],
                cards: &mut usize,
                placeholders: &mut usize,
                token: &mut String,
            ) {
                for item in items {
                    if let ace_av::age_package::WidgetViewItem::Element(element) = item {
                        let get = |key: &str| {
                            element
                                .properties
                                .iter()
                                .find(|(name, _)| name == key)
                                .map(|(_, value)| value.clone())
                        };
                        if get("title").is_some_and(|title| title.starts_with("item-"))
                            && element.tag == "button"
                        {
                            *cards += 1;
                        }
                        if element.tag == "col" && get("style").as_deref() == Some("w-full h-24") {
                            *placeholders += 1;
                        }
                        // The root is the first element in document order;
                        // the cards' focus ids carry the same prefix.
                        if let Some(id) = get("id").filter(|id| id.starts_with("cv-")) {
                            if token.is_empty() {
                                *token = id.trim_start_matches("cv-").to_owned();
                            }
                        }
                        walk(&element.children, cards, placeholders, token);
                    }
                }
            }
            walk(&frame.view, &mut cards, &mut placeholders, &mut token);
            (cards, placeholders, token)
        })
        .unwrap()
    }

    /// The component's identity of item `id` at `index` in the loaded window.
    fn binding(&self, token: &str, index: usize, id: usize) -> String {
        let version = format!(
            "[\"item-{id}\",\"r1\",\"item {id}\",\"file\",\"\",\"\",\"none\",\"\",false,[],[]]"
        );
        format!(
            "{{\"index\":{index},\"instanceToken\":\"{token}\",\"scopeId\":\"\",\"baseRevision\":0,\"id\":\"item-{id}\",\"itemRevision\":\"r1\",\"version\":{}}}",
            serde_json::to_string(&version).unwrap()
        )
    }

    /// A key on the card of item `id` (at `index` in the loaded window).
    fn key(&mut self, token: &str, index: usize, id: usize, key: &str) {
        self.send_args(
            "Keyboard",
            &[
                AceStateValue::Str(self.binding(token, index, id)),
                AceStateValue::Str(key.to_owned()),
            ],
        );
    }

    /// Hand the child a handler's arguments and run until the page is idle.
    fn send_args(&mut self, handler: &str, args: &[AceStateValue]) {
        self.bridge
            .dispatch_child(0, self.node, &self.position, handler, args)
            .unwrap_or_else(|error| panic!("the child takes {handler}: {error}"));
        for _ in 0..40 {
            if matches!(self.bridge.step(), StepOutcome::Idle)
                && !self.bridge.package_http_in_flight()
            {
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
/// V-06: a page of 300, walked in consecutive segments. Every request is one
/// bounded segment; together they cover the whole page; the page holds one
/// segment at a time and a placeholder stands for every other position.
#[test]
fn plan1135_the_real_collection_view_walks_a_long_page_in_segments() {
    const COUNT: usize = 300;
    let mut host = Host::open_with(COUNT);
    host.send("Viewport", TOP);
    assert_eq!(host.window(), (0, 27));
    let (cards, placeholders, _) = host.frame_counts();
    assert_eq!(
        (cards, placeholders),
        (27, COUNT - 27),
        "one segment loaded, a placeholder per other position"
    );

    // The viewport moves down eleven rows at a time: a segment's margin ends
    // where the next one's begins, so the walk leaves no gap.
    let rows = COUNT.div_ceil(3);
    let mut covered = 27;
    let mut segments = vec![(0, 27)];
    for first_row in (11..rows).step_by(11) {
        let last_row = (first_row + 7).min(rows);
        let payload = format!(
            r#"{{"start":{},"end":{},"cols":3,"offset":{},"viewportH":843,"contentH":{}}}"#,
            first_row * 3,
            last_row * 3,
            first_row * 132,
            rows * 132 + 8
        );
        host.send("Viewport", &payload);
        let (start, end) = host.window();
        assert!(
            end - start <= 64,
            "segment [{start},{end}) is longer than one response"
        );
        assert!(
            start <= covered,
            "segment [{start},{end}) leaves a gap before {covered}"
        );
        covered = end;
        segments.push((start, end));
    }
    assert_eq!(
        covered, COUNT as i64,
        "the walk reached the end of the page"
    );
    assert!(
        segments.len() >= 3,
        "the page came in several segments: {segments:?}"
    );
    let (cards, placeholders, _) = host.frame_counts();
    assert!(cards <= 64, "the page holds one segment: {cards} cards");
    assert_eq!(
        cards + placeholders,
        COUNT,
        "a placeholder for every evicted position"
    );
}

/// V-06: an item's identity is only honoured while its segment is loaded. A
/// current identity moves past the loaded window (End asks for the tail); the
/// identity of an item that was evicted moves nothing.
#[test]
fn plan1135_the_real_collection_view_refuses_an_evicted_items_identity() {
    let mut host = Host::open();
    host.send("Viewport", TOP);
    assert_eq!(host.window(), (0, 27));
    let (_, _, token) = host.frame_counts();

    // item-0 is loaded: End on its card asks for the page tail.
    host.key(&token, 0, 0, "end");
    assert_eq!(
        host.window(),
        (93, 100),
        "a current identity reaches the page tail"
    );

    // item-0 is now evicted: the same identity moves nothing.
    host.key(&token, 0, 0, "home");
    assert_eq!(
        host.window(),
        (93, 100),
        "an evicted item's identity is refused"
    );

    // The first item of the loaded segment is current: Home asks for item-0.
    host.key(&token, 0, 93, "home");
    assert_eq!(
        host.window(),
        (0, 7),
        "a current identity asks for the first item"
    );
}

/// V-06: a need wider than one response is asked for in segments of at most
/// 64, each the part of the need that is still missing, the next one once the
/// host delivers the range again after the page changed. (This host loads
/// exactly what is asked for and keeps one window; joining the segments into
/// one range is the data source's, see `plan1135_gallery_store`.)
#[test]
fn plan1135_the_real_collection_view_asks_a_wide_need_in_segments() {
    let mut host = Host::open_with(200);
    // 94 items visible: with the margin the need is [0, 100).
    let wide = r#"{"start":0,"end":94,"cols":3,"offset":0,"viewportH":900,"contentH":8808}"#;
    host.send("Viewport", wide);
    assert_eq!(host.window(), (0, 64), "the first segment fills a response");
    assert!(
        host.bridge
            .package_event_log()
            .iter()
            .all(|(_, _, terminal)| terminal != "Timeout")
    );

    // The page changed (the segment arrived): the host delivers again.
    host.send("Viewport", wide);
    assert_eq!(
        host.window(),
        (64, 100),
        "the second segment is the rest of the need, from the loaded end"
    );
}
