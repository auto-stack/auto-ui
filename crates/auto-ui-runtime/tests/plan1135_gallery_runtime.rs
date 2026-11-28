//! PLAN-1135（D-1135-4 ① / AC-01、AC-03）：029 窗口化取数的**运行时**证据。
//!
//! 029 的完整页面在两条受检车道上都被 master 既有的装载缺陷挡着（PLAN-1131 记的
//! owned clone 等），所以这里把 029 `app.at` 里**真实的**消息声明、模型块和全部
//! 窗口化 handler 原样拼进一个最小页面，配上 029 **真实的** `api.at`、
//! `gallery_store.at`、`gallery_types.at`，经产品多单元装载器装进受检包引擎，
//! 由生成的客户端经真实 HTTP 向真实的照片查询服务取数：
//!
//! - **merged**：进程内会话（零回环）；
//! - **split**：受检 back proxy 上的真实回环 HTTP。
//!
//! 判据：首屏请求只取视口需要的量；条目顺序与独立预期逐项一致；一代一个快照；
//! 不在窗口里的照片按 id 取回并进入查看器；目录变化后旧快照被拒、不带版本重问。
//!
//! 需要按序跑（`--test-threads 1`）：两个拓扑共用进程级的环境变量与桥。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/p1135_gallery.rs"]
mod page_support;
#[path = "support/ui980.rs"]
mod ui980;

use page_support::*;
use std::time::Instant;

/// One window, the items in it and one outside it: the first answer, the
/// order and ties, a window further down the page under the same version,
/// and a photo outside it fetched by its id.
#[test]
fn plan1135_gallery_page_reads_windows_in_process() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    walk_windows("merged", COUNT);
}

#[test]
fn plan1135_gallery_page_reads_windows_over_loopback() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    walk_windows("split", COUNT);
}

fn walk_windows(kind: &str, count: usize) {
    let mut walk = open(kind, count, "windows");
    let Walk {
        page,
        expected,
        snapshot,
        ..
    } = &mut walk;
    page.click("First");
    assert_eq!(
        page.text("st_found_title"),
        expected[0].as_str(),
        "{kind}: newest first"
    );
    page.click("Last");
    assert_eq!(
        page.text("st_found_title"),
        expected[6].as_str(),
        "{kind}: ties keep the listing order"
    );

    // Further down the page: the request carries the adopted version and lands
    // at its absolute position.
    page.click("Far");
    assert_eq!(page.text("st_status"), "ready");
    assert_eq!(
        (page.number("st_items_count"), page.number("st_offset")),
        (24, 34)
    );
    assert_eq!(
        page.text("st_snapshot"),
        *snapshot,
        "{kind}: one version per generation"
    );

    // A photo outside the loaded window, by its stable id, straight into the viewer.
    page.click("Pick");
    assert_eq!(
        page.text("cur_title"),
        expected[37].as_str(),
        "{kind}: the evicted photo is fetched by id"
    );
    assert_eq!(page.text("mode"), "view");

    // The photo was fetched by its id and pinned: it stays readable after the
    // window it was fetched against was dropped for the top of the page.
    page.click("Top");
    assert_eq!(
        (page.number("st_items_count"), page.number("st_offset")),
        (18, 0),
        "{kind}: the top of the page, apart from the window that held the photo"
    );
    page.click("Lookup");
    assert_eq!(
        page.number("st_found"),
        0,
        "{kind}: outside the window, still readable by its id"
    );
    assert_eq!(page.text("st_found_title"), expected[37].as_str());
    assert_eq!(
        page.number("st_cache_count"),
        19,
        "{kind}: the window and the pinned photo"
    );
}

/// The directory changes behind the page: its next request carries the
/// retired version and is refused, the same click asks again and adopts the
/// new one; an answer to a long-gone request publishes nothing; and the page
/// retires its generation on its own initiative.
#[test]
fn plan1135_gallery_page_rereads_after_a_refused_version_in_process() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    walk_retired("merged", COUNT);
}

#[test]
fn plan1135_gallery_page_rereads_after_a_refused_version_over_loopback() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    walk_retired("split", COUNT);
}

fn walk_retired(kind: &str, count: usize) {
    let mut walk = open(kind, count, "retired");
    let Walk {
        page,
        photos,
        renewed,
        snapshot,
        ..
    } = &mut walk;
    // Further down the page: the request carries the adopted version and lands
    // at its absolute position.
    page.click("Far");
    assert_eq!(page.text("st_status"), "ready");
    assert_eq!(
        (page.number("st_items_count"), page.number("st_offset")),
        (24, 34)
    );
    assert_eq!(
        page.text("st_snapshot"),
        *snapshot,
        "{kind}: one version per generation"
    );
    // The directory changed and the page does not know yet: its next request
    // carries the retired version, the service refuses it, and the same click
    // asks again without one and adopts the new version.
    write_photo(&photos.join("zzz_added.png"), BASE_MTIME + 500);
    settle(&photos);
    // The range asked for is [54, 78): all of it, or up to the new end.
    let end = (count as i64 + 1).min(78);
    page.click("Lower");
    assert_eq!(
        page.text("st_status"),
        "ready",
        "{kind}: the refused version was retried in the same click: {:?}",
        page.bridge.package_event_log()
    );
    assert_eq!(
        page.number("st_total"),
        count as i64 + 1,
        "{kind}: the new version is adopted"
    );
    assert_ne!(
        page.text("st_snapshot"),
        *snapshot,
        "{kind}: a new version, not the retired one"
    );
    assert_eq!(
        (page.number("st_items_count"), page.number("st_offset")),
        (end - 54, 54),
        "{kind}: the range that was asked for, in the new order"
    );

    // An answer to the very first request arrives now: it belongs to a
    // generation and a request that are both gone, so nothing is published.
    let adopted = page.text("st_snapshot");
    page.click("Late");
    assert_eq!(
        (page.text("st_status").as_str(), page.number("st_total")),
        ("ready", count as i64 + 1),
        "{kind}: a late answer publishes nothing"
    );
    assert_eq!(page.text("st_snapshot"), adopted, "{kind}: nor a version");

    // The page retires its generation on its own initiative: it reads the page
    // again from the first item, under the new version (the grid then asks for
    // what it shows).
    page.click("Refresh");
    assert_eq!(
        page.text("st_status"),
        "ready",
        "{kind}: {:?}",
        page.bridge.package_event_log()
    );
    assert_eq!(
        page.number("st_total"),
        count as i64 + 1,
        "{kind}: the new version is adopted"
    );
    assert_ne!(
        page.text("st_snapshot"),
        *snapshot,
        "{kind}: a new version, not the retired one"
    );
    assert_eq!(
        (page.number("st_items_count"), page.number("st_offset")),
        (7, 0),
        "{kind}: read again from the first item"
    );
    page.click("First");
    assert_eq!(
        page.text("st_found_title"),
        renewed[0].as_str(),
        "{kind}: the new order, one item later than before"
    );
    page.click("Last");
    assert_eq!(page.text("st_found_title"), renewed[6].as_str());
}

/// The ends of the order, a search text that comes and goes, and another
/// directory (after the directory gained a photo).
#[test]
fn plan1135_gallery_page_follows_query_changes_in_process() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    walk_changes("merged", COUNT);
}

#[test]
fn plan1135_gallery_page_follows_query_changes_over_loopback() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    walk_changes("split", COUNT);
}

fn walk_changes(kind: &str, count: usize) {
    let mut walk = open(kind, count, "changes");
    let Walk {
        page,
        photos,
        renewed,
        ..
    } = &mut walk;
    // The directory gains a photo; the page learns of it with its next query.
    write_photo(&photos.join("zzz_added.png"), BASE_MTIME + 500);
    settle(&photos);

    // The two ends of the order: the missing neighbour is an empty text, not a
    // null read through a text field.
    page.click("Newest");
    assert_eq!(
        page.text("cur_title"),
        renewed[0].as_str(),
        "{kind}: {:?}",
        page.bridge.package_event_log()
    );
    assert_eq!(
        page.text("win_prev"),
        "",
        "{kind}: nothing before the newest"
    );
    page.click("Oldest");
    assert_eq!(
        page.text("cur_title"),
        renewed.last().expect("the oldest photo").as_str(),
        "{kind}: {:?}",
        page.bridge.package_event_log()
    );
    assert_eq!(
        page.text("win_next"),
        "",
        "{kind}: nothing after the oldest"
    );

    // A search text: a new generation under a new version, only the matches.
    let before_filter = page.text("st_snapshot");
    page.click("Find");
    assert_eq!(
        page.text("st_status"),
        "ready",
        "{kind}: {:?}",
        page.bridge.package_event_log()
    );
    assert_eq!(
        (page.number("st_total"), page.number("st_items_count")),
        (count as i64 / 7, 7),
        "{kind}: one photo in seven carries the text; the first range is loaded"
    );
    assert_ne!(
        page.text("st_snapshot"),
        before_filter,
        "{kind}: a filter is another query, so another version"
    );
    page.click("First");
    assert!(
        page.text("st_found_title").contains(NEEDLE),
        "{kind}: only matches are loaded"
    );

    // The text cleared: the whole directory is back under its own version.
    page.click("All");
    assert_eq!(page.text("st_status"), "ready");
    assert_eq!(
        page.number("st_total"),
        count as i64 + 1,
        "{kind}: everything again"
    );

    // Another directory: its own result, in its own order.
    page.click("Sub");
    assert_eq!(
        page.text("st_status"),
        "ready",
        "{kind}: {:?}",
        page.bridge.package_event_log()
    );
    assert_eq!(
        (page.number("st_total"), page.number("st_items_count")),
        (3, 3),
        "{kind}: the subdirectory's photos"
    );
    page.click("First");
    let title = |index: usize| name_of(index).trim_end_matches(".png").to_string();
    assert_eq!(
        page.text("st_found_title"),
        title(203),
        "{kind}: the newest of the subdirectory first"
    );
    page.click("Last");
    assert_eq!(
        page.text("st_found_title"),
        title(202),
        "{kind}: the two same-date photos keep the listing order"
    );
}

/// F-06：整页走下来，窗口缓存不超过 192 项；钉住项计入同一个缓存，涨到上限时
/// 先丢远端（离最新答案远的一端）。每读一段都断言，取全程峰值。
#[test]
fn plan1135_gallery_page_keeps_its_window_cache_within_the_bound_in_process() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    walk_cache("merged", 400);
}

#[test]
fn plan1135_gallery_page_keeps_its_window_cache_within_the_bound_over_loopback() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    walk_cache("split", 400);
}

fn walk_cache(kind: &str, count: usize) {
    // Windows of twelve items from the top down, as a reader scrolling: each one
    // holds the last one and reaches further, so the loaded window grows.
    let windows: Vec<(i32, i32)> = (0..16).map(|i| (i * 12, i * 12 + 12)).collect();
    let mut options = Options {
        windows: windows.clone(),
        extra: vec!["Go"],
        ..Default::default()
    };
    let expected = expected_titles(false, count);
    // A photo the first windows do not hold, fetched by its id: pinned, and it
    // counts in the same cache as the window.
    options.ids = vec![("Pick", photo_id(&expected[150]))];
    let mut walk = open_with(kind, count, &options);

    // Pin it first: the cache then holds the window plus the pinned photo.
    walk.page.click("Pick");
    assert_eq!(
        walk.page.text("cur_title"),
        expected[150].as_str(),
        "{kind}: the photo is fetched by its id"
    );
    let mut peak = 0;
    for (index, (start, end)) in windows.iter().enumerate() {
        if index > 0 {
            walk.page.click(&window_button(*start, *end));
        }
        let shown = |field: &str| walk.page.number(field);
        let (cache, items, offset) = (
            shown("st_cache_count"),
            shown("st_items_count"),
            shown("st_offset"),
        );
        assert_eq!(
            walk.page.text("st_status"),
            "ready",
            "{kind}: window {index} loaded"
        );
        // The page holds at most 192 items, pinned ones included.
        assert!(
            cache <= 192,
            "{kind}: window {index} [{}..{}) holds {cache} items",
            start,
            end
        );
        assert_eq!(
            cache,
            items + 1,
            "{kind}: window {index}: {items} window items and the one pinned photo"
        );
        assert!(
            offset >= 0 && offset + items <= count as i64,
            "{kind}: window {index} sits inside the directory: {offset} + {items}"
        );
        peak = peak.max(cache);
    }
    assert_eq!(
        peak, 192,
        "{kind}: the trajectory reaches the whole cache and never passes it"
    );
    let items = walk.page.number("st_items_count");
    let offset = walk.page.number("st_offset");
    assert_eq!(
        items, 191,
        "{kind}: the pinned photo has one of the 192 places"
    );
    assert_eq!(
        walk.page.number("st_cache_count"),
        192,
        "{kind}: the window and the pinned photo fill it exactly"
    );
    assert_eq!(
        offset + items,
        198,
        "{kind}: the kept end reaches the last answer's end; the far end went first"
    );
}

/// The same walks over a large directory: `P1135_SCALE=<count>` names the
/// count (the acceptance sizes are 1000 and 10000). One walk per case, so
/// each stays within what a case may take. Not part of the daily set.
fn scale_count() -> usize {
    std::env::var("P1135_SCALE")
        .expect("P1135_SCALE")
        .parse()
        .expect("a photo count")
}

macro_rules! scale_case {
    ($name:ident, $kind:literal, $walk:ident) => {
        #[test]
        #[ignore = "scale run: set P1135_SCALE to the photo count"]
        fn $name() {
            let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
            $walk($kind, scale_count());
        }
    };
}

scale_case!(plan1135_scale_windows_in_process, "merged", walk_windows);
scale_case!(plan1135_scale_windows_over_loopback, "split", walk_windows);
scale_case!(plan1135_scale_retired_in_process, "merged", walk_retired);
scale_case!(plan1135_scale_retired_over_loopback, "split", walk_retired);
scale_case!(plan1135_scale_changes_in_process, "merged", walk_changes);
scale_case!(plan1135_scale_changes_over_loopback, "split", walk_changes);
