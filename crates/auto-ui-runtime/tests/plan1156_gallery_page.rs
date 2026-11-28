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

    // The grid's first visible range asks for what it shows plus the margin.
    gallery.viewport(TOP);
    gallery.run(240);
    assert_eq!(
        (
            gallery.page.number("vr_start"),
            gallery.page.number("vr_end")
        ),
        (0, 27)
    );
    assert!(gallery.page.flag("st_need"), "the range is not loaded yet");
}
