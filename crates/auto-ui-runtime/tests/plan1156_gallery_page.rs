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

#[path = "support/p1156_gallery.rs"]
mod gallery;

use auto_ui_runtime::ui::ace_state_bridge::request_gate;
use gallery::*;
use page_support::{expected_titles, photo_id, NEEDLE, SERIAL, SUBDIR};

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

/// A request for a folder outside the authorized photo root (a browser's
/// category-tree request carrying `..`) never reaches the service: a folder
/// is one the page itself published, and the page refuses any other by name.
/// The service's own rule is the control: asked directly, it answers 400.
#[test]
fn p1156_the_original_gallery_refuses_a_folder_outside_the_photo_root() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    for lane in ["merged", "split"] {
        let mut gallery = Gallery::launched(lane);
        gallery.see(TOP, 27);
        assert_eq!(gallery.page.number("total"), COUNT as i64);
        let reads = request_gate::arrivals().len();

        let log = gallery.page.bridge.package_event_log().len();
        gallery.ask_folder("dir:..");
        gallery.until(|page| {
            page.bridge.package_event_log()[log..]
                .iter()
                .any(|event| event.1 == "GalQuery" && event.2 != "InFlight")
        });
        assert_eq!(
            gallery.page.text("st_dir"),
            "",
            "{lane}: the page stays on its folder"
        );
        assert_eq!(
            gallery.page.text("win_notice"),
            "查询被拒绝：目录不在授权根内",
            "{lane}"
        );
        assert!(gallery.shows("查询被拒绝：目录不在授权根内"), "{lane}");
        assert_eq!(gallery.page.text("st_status"), "ready");
        assert_eq!(gallery.page.number("total"), COUNT as i64);
        assert_eq!(
            request_gate::arrivals().len(),
            reads,
            "{lane}: no read goes out for it"
        );
        let failed = gallery.page.bridge.evidence()["errors"]
            .as_array()
            .map(|errors| errors.len())
            .unwrap_or(0);
        assert_eq!(failed, 0, "{lane}: no handler failed");

        // The service's own rule, the control (split lane: it has the proxy):
        // asked directly for a folder outside the root, it refuses.
        if lane == "split" {
            let (status, _) = exchange("GET", "/apps/checked-desktop/api/photos/scan?dir=..", None);
            assert_eq!(
                status, 400,
                "the service refuses a folder outside the photo root"
            );
        }

        // The root itself, by the same control: accepted, and the notice goes.
        let log = gallery.page.bridge.package_event_log().len();
        gallery.ask_folder("all");
        gallery.until(|page| {
            page.bridge.package_event_log()[log..]
                .iter()
                .any(|event| event.1 == "GalQuery" && event.2 != "InFlight")
        });
        gallery.until(|page| page.text("st_status") == "ready" && !page.flag("win_busy"));
        assert_eq!(gallery.page.text("st_status"), "ready");
        assert_eq!(gallery.page.number("total"), COUNT as i64);
    }
}

/// The windowed page keeps no whole directory: its one scan asks for the
/// folders and the root state only. A whole-directory answer grows with the
/// directory (10,000 items leave the bounded front end's JSON budget) and
/// the windows carry every item the grid shows.
#[test]
fn p1156_the_windowed_page_asks_for_the_directory_summary_not_the_directory() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let gallery = Gallery::launched("merged");
    let scans: Vec<String> = auto_ui_runtime::ui::ace_state_bridge::request_gate::bodies()
        .into_iter()
        .filter(|record| record.contains("/photos/scan"))
        .collect();
    assert_eq!(scans.len(), 1, "one scan at start: {scans:?}");
    assert!(
        scans[0].contains("entries=0"),
        "the summary form: {:?}",
        scans[0]
    );
    assert_eq!(gallery.page.number("total"), COUNT as i64);
    assert_eq!(gallery.page.text("load_error"), "");
}

/// The real pagination control's last page reaches the windowed source
/// through the page's query path: a new page is a new window.
#[test]
fn p1156_the_original_gallery_jumps_to_the_last_page() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let mut gallery = Gallery::launched("merged");
    gallery.see(TOP, 27);
    assert_eq!(gallery.page.number("st_page"), 1);

    // 70 photos, 50 per page: the last page holds the remaining 20.
    gallery.press("Last");
    gallery.until(|page| {
        page.number("st_page") == 2
            && page.text("st_status") == "ready"
            && !page.flag("st_need")
            && page.number("st_items_count") > 0
    });
    assert_eq!(gallery.page.number("st_page_len"), 20);
    assert_eq!(gallery.page.number("total"), COUNT as i64);
    assert!(gallery.page.number("st_items_count") <= 20);
    assert_eq!(gallery.page.text("load_error"), "");
}

/// A click on a card of the real grid selects it through the browser's
/// selection event; the page favorites it from the toolbar, opens it in the
/// viewer, steps to the next photo and comes back to the grid.
#[test]
fn p1156_the_original_gallery_selects_favorites_opens_and_steps() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let mut gallery = Gallery::launched("merged");
    gallery.see(TOP, 27);
    assert_eq!(gallery.page.text("selection"), "");
    assert_eq!(gallery.page.text("fav_json"), "[]");
    assert_eq!(gallery.page.text("fav_label"), "♡ 收藏");

    // Newest first: the first card is the newest photo of the fixture.
    let order = expected_titles(false, COUNT);
    let newest = &order[0];
    let id = photo_id(newest);
    gallery.card("onclick", 0);
    gallery.until(|page| page.text("selection") != "");
    let selection = gallery.page.text("selection");
    assert!(selection.contains(&id), "{selection}");
    assert!(
        selection.contains(&format!("\"label\":\"{newest}\"")),
        "{selection}"
    );

    // The toolbar's favorite button acts on the selection.
    gallery.press("ToggleFavSelected");
    gallery.until(|page| page.text("fav_json") != "[]");
    assert!(gallery.page.text("fav_json").contains(&id));
    assert!(gallery.page.text("fav_json").contains(newest));
    // The label is the viewer's: in the grid it keeps its idle text.
    assert_eq!(gallery.page.text("fav_label"), "♡ 收藏");

    // The toolbar's open button shows the selected photo in the viewer.
    gallery.press("OpenSelected");
    gallery.until(|page| page.text("mode") == "view");
    assert_eq!(gallery.page.text("cur_id"), id);
    assert_eq!(gallery.page.text("cur_title"), *newest);
    // It is a favorite now, and it is the first photo: a next, no previous.
    assert_eq!(gallery.page.text("fav_label"), "❤ 已收藏");
    assert_eq!(gallery.page.text("prev_id"), "");
    assert_eq!(gallery.page.text("next_id"), photo_id(&order[1]));

    gallery.press("NextPhoto");
    gallery.until(|page| page.text("cur_id") == photo_id(&order[1]));
    assert_eq!(gallery.page.text("cur_title"), order[1]);
    assert_eq!(gallery.page.text("prev_id"), id);
    // Not a favorite: the viewer's label follows the photo.
    assert_eq!(gallery.page.text("fav_label"), "♡ 收藏");

    gallery.press("BackToGrid");
    gallery.until(|page| page.text("mode") == "grid");
    // The selection and the favorite survive the round trip.
    assert!(gallery.page.text("selection").contains(&id));
    assert!(gallery.page.text("fav_json").contains(&id));
    assert_eq!(gallery.page.text("load_error"), "");
    assert_eq!(gallery.page.text("gal_error"), "");
}

/// The browser's own search box and button filter the windowed source: a
/// new query with a text, answered by the real service.
#[test]
fn p1156_the_original_gallery_filters_by_search_text() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let mut gallery = Gallery::launched("merged");
    gallery.see(TOP, 27);
    assert_eq!(gallery.page.number("total"), COUNT as i64);

    // Every seventh photo of the fixture is named `旅行_…`: 10 of 70.
    gallery.type_into("SearchInput", NEEDLE);
    gallery.press("DoSearch");
    gallery.until(|page| {
        page.text("st_search_q") == NEEDLE
            && page.text("st_status") == "ready"
            && !page.flag("st_need")
    });
    assert_eq!(gallery.page.number("total"), 10);
    assert!(
        gallery.page.text("status_label").contains(NEEDLE),
        "{}",
        gallery.page.text("status_label")
    );

    // The visible range again: the ten photos and the margin.
    gallery.see(TOP, 10);
    assert_eq!(gallery.page.number("st_items_count"), 10);
    assert_eq!(gallery.page.text("load_error"), "");
}

/// The browser asking for a subdirectory (its category tree's request, as
/// the browser's contract spells it) moves the windowed source there and
/// back.
#[test]
fn p1156_the_original_gallery_changes_directory() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let mut gallery = Gallery::launched("merged");
    gallery.see(TOP, 27);
    assert_eq!(
        gallery.page.text("scan_source_label"),
        "后端实时扫描 · 根目录"
    );
    assert_eq!(gallery.page.text("st_dir"), "");

    // The fixture's subdirectory holds three photos.
    gallery.ask_folder("dir:sub");
    gallery.until(|page| {
        page.text("st_dir") == SUBDIR
            && page.text("st_status") == "ready"
            && !page.flag("st_need")
            && page.number("st_items_count") == 3
    });
    assert_eq!(gallery.page.text("dir"), SUBDIR);
    assert_eq!(gallery.page.number("total"), 3);
    assert_eq!(gallery.page.text("scan_source_label"), "后端实时扫描 · sub");
    assert_eq!(gallery.page.text("load_error"), "");
    assert_eq!(gallery.page.text("gal_error"), "");

    // A request of a retired revision is refused and publishes nothing:
    // the subdirectory's answer stays on screen.
    let before = gallery.page.text("st_snapshot");
    gallery.ask("dir:sub", 1);
    gallery.run(60);
    assert_eq!(gallery.page.text("status_label"), "查询被拒绝：代次过期");
    assert_eq!(
        gallery.page.text("gal_error"),
        "gallery: 查询代次已过期（invalid_query）"
    );
    assert_eq!(gallery.page.text("st_snapshot"), before);
    assert_eq!(gallery.page.number("total"), 3);

    // Back to the root: the whole directory again.
    gallery.ask_folder("all");
    gallery.until(|page| {
        page.text("st_dir") == ""
            && page.text("st_status") == "ready"
            && !page.flag("st_need")
            && page.number("total") == COUNT as i64
    });
    assert_eq!(gallery.page.number("total"), COUNT as i64);
    assert_eq!(
        gallery.page.text("scan_source_label"),
        "后端实时扫描 · 根目录"
    );
}

/// A search nothing matches shows the browser's empty state without an
/// error; the next search loads the directory again.
#[test]
fn p1156_the_original_gallery_shows_an_empty_state_and_recovers() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let mut gallery = Gallery::launched("merged");
    gallery.see(TOP, 27);

    gallery.type_into("SearchInput", "zzz-no-such-photo");
    gallery.press("DoSearch");
    gallery.until(|page| {
        page.text("st_search_q") == "zzz-no-such-photo"
            && page.text("st_status") == "ready"
            && !page.flag("st_need")
    });
    assert_eq!(gallery.page.number("total"), 0);
    assert_eq!(gallery.page.text("load_error"), "");
    assert_eq!(gallery.page.text("gal_error"), "");
    gallery.run(120);
    gallery.run(120);
    // The browser's own empty state for a search nothing matches.
    assert!(
        gallery.shows("无匹配资源"),
        "labels: {:?}",
        gallery.page.bridge.evidence()["frames"]
            .as_array()
            .and_then(|f| f.last())
            .map(|f| f["labels"].clone())
    );
    assert!(gallery.shows("试着调整搜索关键字或过滤条件"));
    assert!(gallery.shows("0 项内容 · 搜索 “zzz-no-such-photo” · 后端窗口"));

    gallery.type_into("SearchInput", "");
    gallery.press("DoSearch");
    gallery.until(|page| {
        page.text("st_search_q") == ""
            && page.text("st_status") == "ready"
            && !page.flag("st_need")
            && page.number("total") == COUNT as i64
    });
    assert_eq!(gallery.page.number("total"), COUNT as i64);
    assert!(!gallery.shows("无匹配资源"));
}

/// The split lane: the same page talks to the real loopback of the checked
/// back proxy (the scan and every window go over HTTP) and walks the same
/// first window, scroll and page jump.
#[test]
fn p1156_the_original_gallery_walks_windows_over_loopback() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let mut gallery = Gallery::launched("split");
    assert_eq!(
        gallery.page.text("scan_source_label"),
        "后端实时扫描 · 根目录"
    );
    assert_eq!(gallery.page.text("st_status"), "ready");
    assert_eq!(gallery.page.number("total"), COUNT as i64);
    assert_eq!(gallery.page.number("st_items_count"), 7);

    gallery.see(TOP, 27);
    assert_eq!(gallery.page.number("st_items_count"), 27);

    gallery.see(
        r#"{"start":30,"end":51,"cols":3,"offset":1065,"viewportH":843,"contentH":3718}"#,
        50,
    );
    assert_eq!(gallery.page.text("st_status"), "ready");
    assert!(gallery.page.number("st_items_count") >= 50);

    gallery.press("Last");
    gallery.until(|page| {
        page.number("st_page") == 2
            && page.text("st_status") == "ready"
            && !page.flag("st_need")
            && page.number("st_items_count") > 0
    });
    assert_eq!(gallery.page.number("st_page_len"), 20);
    assert_eq!(gallery.page.text("load_error"), "");
    assert_eq!(gallery.page.text("gal_error"), "");
    assert!(
        gallery.page.bridge.evidence()["errors"]
            .as_array()
            .is_none_or(|e| e.is_empty()),
        "{}",
        gallery.page.bridge.evidence()["errors"]
    );
}

/// Fewer columns: a covered range asks for nothing; scrolling one column
/// to rows it has not loaded asks for that range, and the window moves.
#[test]
fn p1156_the_original_gallery_changes_columns() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let mut gallery = Gallery::launched("merged");
    gallery.see(TOP, 27);

    // One column: the first seven rows are inside the loaded window.
    gallery.viewport(r#"{"start":0,"end":7,"cols":1,"offset":0,"viewportH":843,"contentH":9240}"#);
    gallery.run(200);
    assert_eq!(
        (
            gallery.page.number("vr_start"),
            gallery.page.number("vr_end")
        ),
        (0, 27)
    );
    assert_eq!(gallery.page.number("st_offset"), 0);

    // Rows 40..60 on screen: the ask is [34, 66), cut at the page's end.
    gallery.viewport(
        r#"{"start":40,"end":60,"cols":1,"offset":5280,"viewportH":843,"contentH":9240}"#,
    );
    gallery.until(|page| {
        (page.number("vr_start"), page.number("vr_end")) == (34, 50)
            && page.text("st_status") == "ready"
            && !page.flag("st_need")
            && page.number("st_offset") == 34
    });
    // 70 photos: the last window holds the remaining 16.
    assert_eq!(gallery.page.number("st_items_count"), 16);
    assert_eq!(gallery.page.number("st_total"), COUNT as i64);
    assert_eq!(gallery.page.text("load_error"), "");
}

/// A window read that fails: the page keeps its last good window, asks again
/// up to the limit, then says the read failed; the next scroll reads again.
#[test]
fn p1156_the_original_gallery_retries_a_failed_window_and_recovers() {
    use auto_ui_runtime::ui::ace_state_bridge::request_gate::{self as gate, Arrival, Plan};
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let mut gallery = Gallery::launched("merged");
    gallery.see(TOP, 27);
    let snapshot = gallery.page.text("st_snapshot");

    // Every window read fails from here on. A failed read is a refused
    // dispatch on this lane: the steps are taken as they come.
    gallery.page.tolerant = true;
    gate::arm("/photos/window", Plan::Fail);
    gallery.viewport(
        r#"{"start":30,"end":51,"cols":3,"offset":1065,"viewportH":843,"contentH":3718}"#,
    );
    gallery.until(|page| page.text("st_status") == "error");
    // The last good window stays on the page and the failure is said.
    assert_eq!(gallery.page.number("st_items_count"), 27);
    assert_eq!(gallery.page.text("st_snapshot"), snapshot);
    assert_eq!(
        gallery.page.text("status_label"),
        "窗口读取失败，滚动或重新查询可重试"
    );
    assert_eq!(gallery.page.text("gal_error"), "");
    let failed = gate::arrivals()
        .iter()
        .filter(|a| a.1 == Arrival::Failed)
        .count();
    assert!(
        failed >= 2,
        "the window is asked for again: {failed} failed reads"
    );
    gate::disarm();
    gallery.page.tolerant = false;

    // The next action is another scroll: the grid asks for that range, the
    // read goes through and the page is back to normal.
    gallery.until(|page| !page.bridge.package_http_in_flight());
    gallery.viewport(
        r#"{"start":36,"end":57,"cols":3,"offset":1276,"viewportH":843,"contentH":3718}"#,
    );
    gallery.until(|page| {
        (page.number("vr_start"), page.number("vr_end")) == (30, 50)
            && page.text("st_status") == "ready"
            && !page.flag("st_need")
            && page.number("st_items_count") == 20
    });
    assert_eq!(gallery.page.number("st_offset"), 30);
    assert!(
        gallery.page.text("status_label").contains("项内容"),
        "{}",
        gallery.page.text("status_label")
    );
    assert_eq!(gallery.page.text("gal_error"), "");
    assert_eq!(gallery.page.text("load_error"), "");
}
