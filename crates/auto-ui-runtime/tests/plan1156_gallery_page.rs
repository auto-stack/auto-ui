//! PLAN-1156（T-04 / AC-03）：**原 029 整页**在受检 Iced 车道上按窗口取数。
//!
//! 与 `plan1135_gallery_runtime` 的区别：那里是把 029 真实的处理块拼进最小页面；
//! 这里装载的是 `examples/ui/029-photo-gallery` **工程本身**（`app.at`、
//! `gallery_store.at`、`gallery_types.at`、`api.at` 原样），由产品多单元装载器进受检
//! 包引擎，向真实照片查询服务取数。夹具、拓扑与 `Page` 驱动沿用 1135 的支持件。
//!
//! 页面自己的规则（原 `app.at`）：产品启动器装载后发 `OpenGallery`；窗口化路径的
//! 首次查询在页面长度未知时只取页首一项，网格随后的请求按它看到的范围加余量；
//! AssetBrowser 的结果区由真实 CollectionView 渲染，可见范围由宿主读回后交给它。
//!
//! 需要按序跑（`--test-threads 1`）：两个拓扑共用进程级的环境变量与桥。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/p1135_gallery.rs"]
mod page_support;
#[path = "support/ui980.rs"]
mod ui980;

use auto_ui_runtime::ui::ace_node_desktop::ScriptStep;
use page_support::*;

const COUNT: usize = 70;

/// 原工程挂在夹具照片根上的一条车道，页面已装载并打开。
struct Gallery {
    page: Page,
    // Kept for the walk: its drop restores the split base of the environment.
    _topology: Topology,
    photos: std::path::PathBuf,
}

impl Gallery {
    fn open(kind: &str) -> Gallery {
        let photos = fixture(COUNT);
        settle(&photos);
        let project = repo(GALLERY);
        let topology = topology(
            kind,
            &photos.to_string_lossy(),
            &project.join("src/back/api.at"),
        );
        let page = Page::open(&project);
        Gallery {
            page,
            _topology: topology,
            photos,
        }
    }

    /// Step `ticks` times. The page's own periodic timers never let the shared
    /// `settle` see forty idle steps.
    fn run(&mut self, ticks: usize) {
        for _ in 0..ticks {
            self.page.step("run");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    /// Launch, then step until the first window is in (the Store is ready).
    fn launched(kind: &str) -> Gallery {
        let mut gallery = Gallery::open(kind);
        gallery.page.bridge.dispatch_typed(0, "OpenGallery", &[]);
        gallery.until(|page| page.text("st_status") == "ready");
        gallery
    }

    /// Step until `done` holds. Each step yields a little wall time: the
    /// instance owner is a real thread and an event of the windowed page
    /// costs it about 150 ms (the real grid is rebuilt every time).
    fn until(&mut self, mut done: impl FnMut(&Page) -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !done(&self.page) {
            assert!(
                deadline > std::time::Instant::now(),
                "the page did not reach the state; vr=({},{}) offset={} items={} need={} busy={} in_flight={} tail={:?}",
                self.page.number("vr_start"), self.page.number("vr_end"), self.page.number("st_offset"), self.page.number("st_items_count"), self.page.flag("st_need"), self.page.flag("win_busy"), self.page.bridge.package_http_in_flight(),
                self.page.bridge.package_event_log().iter().rev().take(10).collect::<Vec<_>>()
            );
            self.page.step("until");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// A scripted click on a reachable action, then stepping until the page
    /// has nothing in flight and no window is wanted.
    fn press(&mut self, action: &str) {
        let target = self
            .page
            .targets
            .iter()
            .find(|(name, _)| name == action)
            .unwrap_or_else(|| panic!("a reachable action {action}"))
            .1;
        self.page.bridge.install_script(vec![(
            self.page.ticks + 1,
            ScriptStep::Click {
                instance: 0,
                target,
            },
        )]);
        self.until(|page| {
            page.bridge
                .package_event_log()
                .iter()
                .any(|(_, message, terminal)| message == action && terminal != "InFlight")
        });
        self.quiet();
    }

    /// Deliver a geometry, wait until the grid asked for a range ending at
    /// `end`, then until the page adopted it.
    fn see(&mut self, geometry: &str, end: i64) {
        self.viewport(geometry);
        self.until(|page| page.number("vr_end") == end);
        self.quiet();
        // The owner commits the taker's result a little after the taker ran.
        self.run(60);
    }

    /// The page has adopted whatever it asked for: nothing is wanted, no
    /// request is in flight, and the taker has run since.
    fn quiet(&mut self) {
        let before = self.page.bridge.package_event_log().len();
        self.until(|page| {
            let log = page.bridge.package_event_log();
            !page.flag("st_need")
                && !page.bridge.package_http_in_flight()
                && log.len() > before
                && log
                    .iter()
                    .skip(before)
                    .any(|(_, message, _)| message == "WinTake")
        });
    }

    /// Hand the real CollectionView inside AssetBrowser one scroll geometry
    /// read-back, the way the renderer does.
    fn viewport(&mut self, geometry: &str) {
        let (node, position) = auto_ui_runtime::ui::ace_node_desktop::current_session(|session| {
            let frame = session.package_frame(0).unwrap();
            let viewports = frame.viewports.clone();
            assert_eq!(viewports.len(), 1, "one windowed child: {viewports:?}");
            assert_eq!(viewports[0].handler, "Viewport");
            (viewports[0].node, viewports[0].position.clone())
        })
        .unwrap();
        self.page
            .bridge
            .dispatch_child_viewport(0, node, &position, "Viewport", geometry)
            .expect("the child takes the geometry");
    }
}

impl Drop for Gallery {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.photos);
    }
}

/// The first screen: three columns of seven rows at the top of the page.
const TOP: &str = r#"{"start":0,"end":21,"cols":3,"offset":0,"viewportH":843,"contentH":3718}"#;

/// The original page loads on the checked Iced lane, reads its first window
/// from the real photo service (the top of the page, not the page), and the
/// real grid then asks for the range it shows.
#[test]
fn p1156_the_original_gallery_reads_its_first_window_in_process() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let mut gallery = Gallery::open("merged");

    // Before the launcher's message nothing is asked for.
    assert!(
        gallery.page.flag("win_view"),
        "the lane is the Store's to read"
    );
    assert_eq!(gallery.page.text("st_status"), "none");
    assert_eq!(gallery.page.number("st_attempts"), 0);

    gallery.page.bridge.dispatch_typed(0, "OpenGallery", &[]);
    gallery.run(240);
    assert_eq!(
        gallery.page.text("scan_source_label"),
        "后端实时扫描 · 根目录"
    );
    assert_eq!(gallery.page.text("load_error"), "");
    assert_eq!(gallery.page.text("st_status"), "ready");
    assert_eq!(gallery.page.number("total"), COUNT as i64);
    assert_eq!(gallery.page.text("status_label"), "70 项内容 · 后端窗口");
    // The page's length is unknown until the first answer: the page asks for
    // one item, the Store asks for the top of the page plus its margin (7), and
    // the answer carries the page length (50), not the page's rows.
    assert_eq!(gallery.page.number("st_want_start"), 0);
    assert_eq!(gallery.page.number("st_want_limit"), 7);
    assert_eq!(gallery.page.number("st_items_count"), 7);
    assert_eq!(gallery.page.number("st_offset"), 0);
    assert_eq!(gallery.page.number("st_page_len"), 50);
    assert_eq!(gallery.page.number("st_attempts"), 1);
    assert!(
        gallery.page.text("st_snapshot").starts_with('v'),
        "{}",
        gallery.page.text("st_snapshot")
    );

    // The grid's first visible range asks for what it shows plus the margin
    // (27), and the page adopts that window.
    gallery.see(TOP, 27);
    assert_eq!(gallery.page.number("st_items_count"), 27);

    assert_eq!(gallery.page.text("st_status"), "ready");
}

/// Scrolled into the page: the grid asks for the range it shows plus the
/// margin (cut at the end of the page), the page reads that one window, and
/// one answer never carries more than a response.
#[test]
fn p1156_the_original_gallery_reads_a_window_further_down() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let mut gallery = Gallery::launched("merged");
    gallery.see(TOP, 27);
    assert_eq!(gallery.page.number("st_items_count"), 27);

    // Rows 10..17 are on screen: the ask is [24, 57), cut at the page's end.
    gallery.see(
        r#"{"start":30,"end":51,"cols":3,"offset":1065,"viewportH":843,"contentH":3718}"#,
        50,
    );
    assert_eq!(
        (
            gallery.page.number("vr_start"),
            gallery.page.number("vr_end")
        ),
        (24, 50)
    );
    assert_eq!(gallery.page.text("st_status"), "ready");
    // The window grew to cover both asks; it is still one bounded answer.
    assert!(gallery.page.number("st_items_count") >= 50);
    assert!(
        gallery.page.number("st_items_count") <= 64,
        "one answer never carries more than a response"
    );
}

/// The page's own sort toggle starts a new windowed generation.
#[test]
fn p1156_the_original_gallery_sorts_the_windowed_source() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let mut gallery = Gallery::launched("merged");
    gallery.see(TOP, 27);
    let generation = gallery.page.number("st_generation");
    let first = gallery.page.text("st_snapshot");

    // Newest first is `最新 ↓`; the other order reads oldest first.
    gallery.press("ToggleSort");
    assert_eq!(gallery.page.text("sort_label"), "最早 ↑");
    gallery.until(|page| page.text("st_sort_key") == "mtime_asc");
    // A new order is a new generation: nothing of the old one is kept.
    assert!(gallery.page.number("st_generation") > generation);
    gallery.until(|page| page.text("st_status") == "ready" && !page.flag("st_need"));
    assert_eq!(gallery.page.number("total"), COUNT as i64);
    assert_ne!(gallery.page.text("st_snapshot"), first);

    // The host delivers the visible range again once the frame changed.
    gallery.see(TOP, 27);
    assert_eq!(gallery.page.number("st_items_count"), 27);
    // The oldest photos are now first: the order changed with the key.
    assert_eq!(gallery.page.text("st_sort_key"), "mtime_asc");
}
