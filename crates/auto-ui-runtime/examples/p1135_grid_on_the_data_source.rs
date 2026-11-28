//! PLAN-1135（V-06 / AC-02、AC-04）：**真实 CollectionView** 挂在 **029 真实的数据源和
//! 页面处理块**上的集成取证，显式手动入口（不是日常用例：一次装载约 8 s，每次向挂着
//! 真实组件的帧投递约 3–6 s，调试构建下如此）。
//!
//! ```text
//! cd auto-ui && cargo run -p auto-ui-runtime --features ace-bridge
//!     --example p1135_grid_on_the_data_source --locked
//! ```
//!
//! 这是产品里的那条链，只少了 AssetBrowser 这层壳（它的记录就是格子的条目）：
//! 宿主把可见区间交给真实组件 → 组件发 `rangeRequested` → 页面真实的 `GalRange` →
//! 数据源 `Ensure` → 真实 HTTP 取窗口 → `Adopt` 合并进缓存 → 页面发布 → 组件重绘。
//! 宿主在页面变化后重投区间，和真实宿主一样。
//!
//! 断言四条，任一条失败即非零退出：
//! - 单次 100 项的需求分两段各 ≤64，取回后是一个 100 项的连续区间（两种拓扑）；
//! - 逻辑页 400 项上累计走查过 300 项：缓存始终 ≤192 并恰好到 192，回到顶部时被淘汰
//!   的窗口被重新请求；
//! - 预览中的照片在它的窗口被淘汰后仍可读取（钉住），并计入上限。
//!
//! 默认 prop（`itemCount` 缺省）下的既有行为由 AssetBrowser / CollectionView 的既有
//! 消费方用例证明；10 s 以内的日常证据在 `plan1135_gallery_store`、
//! `plan1135_collection_seam` 与 `plan1135_gallery_runtime`。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "../tests/support/p1135_gallery.rs"]
mod page_support;
#[path = "../tests/support/ui980.rs"]
mod ui980;

use auto_ui_runtime::ui::ace_node_desktop::{
    AceNodeDesktopWindow, NodeDesktopBridge, StepOutcome, current_session,
};
use page_support::*;
use std::time::{Duration, Instant};

/// The margin the grid asks around what it shows.
const NEED: i64 = 6;

/// The mounted page: the real grid on the real data source, and the host's
/// way to the grid's viewport handler.
struct Mounted {
    walk: Walk,
    _window: AceNodeDesktopWindow,
    node: usize,
    position: Vec<usize>,
    /// Every segment the grid asked for, in order.
    asked: Vec<(i64, i64)>,
    logical: i64,
}

/// What the page shows of the data source.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Loaded {
    status: String,
    items: i64,
    offset: i64,
    cache: i64,
    total: i64,
}

impl Mounted {
    fn mount(
        kind: &str,
        photos: usize,
        logical: i64,
        ids: Vec<(&'static str, String)>,
        index: Vec<(&'static str, String)>,
    ) -> Mounted {
        let options = Options {
            ids,
            index,
            extra: vec!["Go"],
            grid: Some(logical as usize),
            windows: Vec::new(),
        };
        let walk = open_with(kind, photos, &options);
        ui980::require_prepared();
        let window = AceNodeDesktopWindow::default();
        let (node, position) = current_session(|session| {
            let viewports = session
                .package_frame(0)
                .expect("the page's frame")
                .viewports
                .clone();
            assert_eq!(viewports.len(), 1, "one windowed child: {viewports:?}");
            assert_eq!(viewports[0].handler, "Viewport");
            (viewports[0].node, viewports[0].position.clone())
        })
        .expect("the session");
        Mounted {
            walk,
            _window: window,
            node,
            position,
            asked: Vec::new(),
            logical,
        }
    }

    fn loaded(&mut self) -> Loaded {
        let page = &self.walk.page;
        Loaded {
            status: page.text("st_status"),
            items: page.number("st_items_count"),
            offset: page.number("st_offset"),
            cache: page.number("st_cache_count"),
            total: page.number("st_total"),
        }
    }

    /// Hand the grid a visible range (as the renderer's read-back does) and
    /// run until the page is idle. Records the segment the grid asked for.
    fn deliver(&mut self, start: i64, end: i64) {
        let payload = format!(
            r#"{{"start":{start},"end":{end},"cols":3,"offset":{},"viewportH":900,"contentH":{}}}"#,
            start / 3 * 132,
            self.logical / 3 * 132 + 8
        );
        let (node, position) = (self.node, self.position.clone());
        self.walk
            .page
            .bridge
            .dispatch_child_viewport(0, node, &position, "Viewport", &payload)
            .unwrap_or_else(|error| panic!("the grid takes its range: {error}"));
        // The owner thread answers in its own time: step until the page is idle.
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut idle = 0usize;
        loop {
            let outcome = self.walk.page.bridge.step();
            if let StepOutcome::DispatchRefused(error) | StepOutcome::LaneError(error) = outcome {
                panic!("the range {start}..{end}: {error}");
            }
            // An idle stretch: everything the answer started has run.
            if matches!(outcome, StepOutcome::Idle)
                && !self.walk.page.bridge.package_http_in_flight()
            {
                idle += 1;
                if idle >= 8 {
                    break;
                }
            } else {
                idle = 0;
            }
            assert!(
                Instant::now() < deadline,
                "the range {start}..{end} did not settle; events: {:?}",
                self.walk.page.bridge.package_event_log()
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        let (from, to) = (
            self.walk.page.number("vr_start"),
            self.walk.page.number("vr_end"),
        );
        if self.asked.last() != Some(&(from, to)) {
            self.asked.push((from, to));
        }
    }

    /// Deliver the range, and again while the need is still not covered (the
    /// host does so on a new frame): a need wider than one response arrives in
    /// segments, one per delivery.
    fn show(&mut self, start: i64, end: i64) -> Loaded {
        self.asked.clear();
        let need = ((start - NEED).max(0), (end + NEED).min(self.logical));
        let mut loaded = self.loaded();
        for _ in 0..5 {
            self.deliver(start, end);
            loaded = self.loaded();
            assert_eq!(
                loaded.status, "ready",
                "the range {start}..{end}: {:?}",
                self.asked
            );
            if loaded.offset <= need.0 && loaded.offset + loaded.items >= need.1 {
                return loaded;
            }
        }
        panic!(
            "the need {need:?} never got covered: {loaded:?}, asked {:?}",
            self.asked
        );
    }
}

/// One need of 100 items on a longer page: two requests, each within one
/// response; the data source joins them into one range.
fn two_requests(kind: &str) {
    let mut page = Mounted::mount(kind, 130, 130, vec![], vec![]);
    // The first window (the page's own first request): 7 items, no pinned photo.
    assert_eq!((page.loaded().items, page.loaded().cache), (7, 7));

    // 94 items visible: with the margin the need is [0, 100), wider than one
    // response. The page's own first window is kept and the segments extend it.
    let loaded = page.show(0, 94);
    assert_eq!(
        (loaded.offset, loaded.items),
        (0, 100),
        "{kind}: one range of 100 items: {loaded:?}"
    );
    assert_eq!(loaded.cache, 100, "{kind}: the cache is what is loaded");
    assert_eq!(loaded.total, 130);
    let asked = page.asked.clone();
    assert_eq!(
        asked,
        vec![(7, 71), (71, 100)],
        "{kind}: two segments, each within one response, together the need"
    );
    assert!(asked.iter().all(|(from, to)| to - from <= 64));
}

/// Past 300 items in needs of 64 that meet each other: the cache fills up to
/// 192 and no further; the dropped range is asked for again.
fn walking_past_300_items() {
    let mut page = Mounted::mount("merged", 400, 400, vec![], vec![]);
    let mut covered_to = 0;
    let mut peak = 0;
    for base in [0, 58, 116, 174, 290] {
        let loaded = page.show(base, base + 52);
        assert_eq!(
            page.asked.len(),
            1,
            "at {base}: one need, one response: {:?}",
            page.asked
        );
        assert_eq!(
            page.asked[0],
            ((base - NEED).max(0), base + 52 + NEED),
            "at {base}"
        );
        assert!(
            loaded.cache <= 192 && loaded.items <= 192,
            "at {base}: the cache stays within 192: {loaded:?}"
        );
        peak = peak.max(loaded.cache);
        covered_to = loaded.offset + loaded.items;
    }
    assert!(covered_to >= 348, "the walk passed 300 items: {covered_to}");
    assert_eq!(peak, 192, "the cache filled up to its limit, not past it");
    // After the last step (far from the one before it) the cache is that one window.
    let far = page.loaded();
    assert_eq!((far.items, far.cache), (64, 64), "{far:?}");

    // Back to the top: those items were dropped, so they are asked for again.
    let top = page.show(0, 52);
    assert_eq!(
        page.asked,
        vec![(0, 58)],
        "the dropped range is requested again: {:?}",
        page.asked
    );
    assert_eq!(
        (top.status.as_str(), top.offset, top.items, top.cache),
        ("ready", 0, 58, 58),
        "{top:?}"
    );
}

/// A photo fetched by its id for the viewer is pinned: it stays readable by
/// its id after the window it was fetched against was dropped.
fn previewed_photo() {
    let title = expected_titles(false, 130)[37].clone();
    let id = photo_id(&title);
    let mut page = Mounted::mount(
        "merged",
        130,
        130,
        vec![("Pick", id.clone())],
        vec![("Lookup", id.clone())],
    );
    // The photo (position 37) is not in the first window: it is fetched by its
    // id for the viewer, and pinned.
    page.walk.page.click("Pick");
    assert_eq!(
        page.walk.page.text("cur_title"),
        title,
        "the photo outside the window is fetched by id"
    );
    let pinned = page.loaded();
    assert_eq!(
        (pinned.items, pinned.cache),
        (7, 8),
        "the pinned photo counts towards the limit"
    );

    // The need is [60, 124): apart from the first window, so that one is replaced.
    let moved = page.show(66, 118);
    assert_eq!(moved.items, 64, "{moved:?}");
    assert_eq!(
        moved.cache, 65,
        "the window and the pinned photo: {moved:?}"
    );
    // Still readable by its id, as the page's selection and favorites paths read it.
    page.walk.page.click("Lookup");
    assert_eq!(
        page.walk.page.number("st_found"),
        0,
        "found outside the window"
    );
    assert_eq!(
        page.walk.page.text("st_found_title"),
        title,
        "still readable after its window was dropped"
    );
}

fn main() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    fn timed(name: &str, run: impl FnOnce()) {
        let started = Instant::now();
        run();
        println!("P1135_INTEGRATION_OK {name} in {:?}", started.elapsed());
    }
    timed("two requests, merged", || two_requests("merged"));
    timed("two requests, split", || two_requests("split"));
    timed("past 300 items", walking_past_300_items);
    timed("pinned photo", previewed_photo);
}
