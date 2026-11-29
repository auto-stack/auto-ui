//! PLAN-1156（T-05 / AC-04）：**原 029 整页**在 1,000 / 10,000 项下的规模计量。
//!
//! 集成档（按裁定 1b 单独计时，默认不跑）：
//! `P1156_SCALE=1000 P1156_LANE=merged cargo nextest run -p auto-ui-runtime
//!   --features ace-bridge --test plan1156_gallery_scale --run-ignored all -- --nocapture`
//!
//! 固定视口需求 12、页大小 50、响应 64 / 在途 2 / 缓存 192（1135 的定义）。量的是：
//! - 装载（页面编译）、冷启动（建索引 + 首窗）、首屏、同一快照热窗口、滚动、远端跳页的耗时；
//! - 窗口请求数、取行数（请求的 limit 之和）、目录建索引次数与命中、峰值在途、驻留窗口；
//! - 传输字节（分体车道）：把页面发出的每个请求原样重放给页面自己的回环代理，量应答体；
//! - 整页预取对照：旧车道的整目录扫描端点对同一目录的应答体与条目数。
//!
//! 每次运行打印一行 `P1156_SCALE {json}`；结论与表写进计划文件。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/p1156_gallery.rs"]
mod gallery;
#[path = "support/p1135_gallery.rs"]
mod page_support;
#[path = "support/ui980.rs"]
mod ui980;

use auto_ui_runtime::ui::ace_state_bridge::request_gate;
use gallery::*;
use page_support::{repo, topology, GALLERY, SERIAL};
use std::io::{Read, Write};
use std::time::Instant;

/// The page's first screen at 1400 x 900: five rows of three.
const FIRST: &str = r#"{"start":0,"end":15,"cols":3,"offset":0,"viewportH":900,"contentH":6500}"#;
/// Rows 30..50 of one column: a range the first window does not hold.
const SCROLLED: &str =
    r#"{"start":30,"end":50,"cols":1,"offset":3960,"viewportH":900,"contentH":9000}"#;

#[derive(Default)]
struct Meter {
    window_requests: usize,
    rows_asked: usize,
    max_items: i64,
    max_cache: i64,
    peak_in_flight: usize,
}

impl Meter {
    fn sample(&mut self, page: &page_support::Page) {
        self.max_items = self.max_items.max(page.number("st_items_count"));
        self.max_cache = self.max_cache.max(page.number("st_cache_count"));
        self.peak_in_flight = self.peak_in_flight.max(request_gate::peak());
    }
    fn sample_requests(&mut self, bodies: &[String]) {
        for body in bodies {
            if !body.contains("/photos/window") {
                continue;
            }
            self.window_requests += 1;
            if let Some(at) = body.rfind("\"limit\":") {
                let digits: String = body[at + 8..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                if let Ok(limit) = digits.parse::<usize>() {
                    self.rows_asked += limit;
                }
            }
        }
    }
}

#[test]
#[ignore = "integration tier: P1156_SCALE=<items> P1156_LANE=<merged|split>"]
fn p1156_the_original_gallery_at_scale() {
    let count: usize = std::env::var("P1156_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
        .expect("P1156_SCALE=<items>");
    let lane = std::env::var("P1156_LANE").unwrap_or_else(|_| "merged".to_string());
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());

    let mut meter = Meter::default();
    let mut phase_requests = serde_json::Map::new();
    let mut marks = serde_json::Map::new();
    let mut lap = |name: &str, started: Instant| {
        let ms = started.elapsed().as_millis();
        marks.insert(name.to_string(), serde_json::json!(ms as u64));
        eprintln!("[P1156-SCALE] {name} {ms} ms");
    };

    // Build: the fixture, the lane and the page's compile and load.
    let started = Instant::now();
    let mut gallery = Gallery::open_with(&lane, count);
    lap("load_ms", started);

    // Cold: the page starts itself; the service lists the directory once and
    // answers the first window.
    let started = Instant::now();
    gallery.page.bridge.dispatch_typed(0, "OpenGallery", &[]);
    gallery.until(|page| page.text("st_status") == "ready" && !page.flag("st_need"));
    lap("cold_ms", started);
    let cold_requests = request_gate::bodies()
        .iter()
        .filter(|b| b.contains("/photos/window"))
        .count();
    phase_requests.insert("cold".into(), serde_json::json!(cold_requests));
    let cold = gallery.query_stats().expect("the photos are registered");
    meter.sample_requests(&request_gate::bodies());
    meter.sample(&gallery.page);
    assert_eq!(gallery.page.number("st_total"), count as i64);
    assert_eq!(
        gallery.page.number("st_items_count"),
        7,
        "the first window is the page top plus the margin, not the page"
    );
    assert_eq!(gallery.page.number("st_page_len"), 50);

    // First screen: the grid asks for what it shows.
    let before = meter.window_requests;
    let started = Instant::now();
    gallery.see(FIRST, 21);
    lap("first_screen_ms", started);
    meter.sample_requests(&request_gate::bodies());
    phase_requests.insert(
        "first_screen".into(),
        serde_json::json!(meter.window_requests - before),
    );
    meter.sample(&gallery.page);
    assert!(
        meter.window_requests > before,
        "the first screen reads its window"
    );

    // Hot: the same need on the same snapshot asks for nothing.
    let before = meter.window_requests;
    let cold_hits = cold.index_hits;
    let started = Instant::now();
    gallery.viewport(FIRST);
    gallery.run(120);
    lap("hot_window_ms", started);
    meter.sample(&gallery.page);
    assert_eq!(
        meter.window_requests, before,
        "a covered need on the same snapshot asks for nothing"
    );
    let hot = gallery.query_stats().expect("registered");
    assert_eq!(
        hot.listings_built, cold.listings_built,
        "the directory is listed once"
    );
    assert!(
        hot.index_hits >= cold_hits,
        "{}",
        "the hot need is an index hit"
    );

    // Scroll: a range the window does not hold. Two times: to the window
    // adopted, and from the input to the first frame that shows the new rows.
    let before = meter.window_requests;
    let shown = Gallery::frame_labels(&gallery.page);
    let started = Instant::now();
    gallery.viewport(SCROLLED);
    gallery.until(|page| {
        (page.number("vr_start"), page.number("vr_end")) == (24, 50)
            && page.text("st_status") == "ready"
            && !page.flag("st_need")
            && page.number("st_offset") > 0
    });
    lap("scroll_ms", started);
    gallery.until(|page| Gallery::frame_labels(page) != shown);
    lap("scroll_input_to_frame_ms", started);
    meter.sample_requests(&request_gate::bodies());
    phase_requests.insert(
        "scroll".into(),
        serde_json::json!(meter.window_requests - before),
    );
    meter.sample(&gallery.page);

    // A far page: the real pagination control's last page.
    let before = meter.window_requests;
    let last_page = count.div_ceil(50);
    let started = Instant::now();
    gallery.press("Last");
    gallery.until(|page| {
        page.number("st_page") == last_page as i64
            && page.text("st_status") == "ready"
            && !page.flag("st_need")
            && page.number("st_items_count") > 0
    });
    lap("jump_ms", started);
    // The page says which page it shows: the frame follows the state.
    let last_label = format!("第 {last_page} / {last_page} 页");
    gallery.until(|page| {
        Gallery::frame_labels(page)
            .iter()
            .any(|label| *label == last_label)
    });
    lap("jump_input_to_frame_ms", started);
    meter.sample_requests(&request_gate::bodies());
    phase_requests.insert(
        "jump".into(),
        serde_json::json!(meter.window_requests - before),
    );
    meter.sample(&gallery.page);
    let after_jump = gallery.query_stats().expect("registered");
    assert_eq!(gallery.page.text("load_error"), "");
    // The plan's scale criteria, each one a claim of this meter.
    assert_eq!(
        after_jump.listings_built, 1,
        "the directory's index is built once"
    );
    assert_eq!(after_jump.index_hits, 3, "each later read is an index hit");
    assert_eq!(
        meter.window_requests, 10,
        "the fixed needs cost ten window requests"
    );
    assert_eq!(
        (
            phase_requests["cold"].clone(),
            phase_requests["first_screen"].clone(),
            phase_requests["scroll"].clone(),
            phase_requests["jump"].clone()
        ),
        (
            serde_json::json!(1),
            serde_json::json!(2),
            serde_json::json!(3),
            serde_json::json!(4)
        ),
        "per need"
    );
    assert_eq!(meter.rows_asked, 150, "the rows the page asked for");
    assert!(
        meter.max_items <= 64,
        "a window never holds more than a response: {}",
        meter.max_items
    );
    assert!(
        meter.max_cache <= 192,
        "the cache keeps its bound: {}",
        meter.max_cache
    );
    assert!(
        meter.peak_in_flight <= 2,
        "at most two requests in flight: {}",
        meter.peak_in_flight
    );

    // The favorites folder is a client-side list over the whole directory
    // (D-1135-1): reported, not gated, because it is not windowed.
    gallery.page.tolerant = true;
    let log = gallery.page.bridge.package_event_log().len();
    gallery.ask_folder("favorites");
    gallery.until(|page| {
        page.bridge.package_event_log()[log..]
            .iter()
            .any(|event| event.1 == "GalQuery" && event.2 != "InFlight")
    });
    gallery.run(20);
    gallery.page.tolerant = false;
    let favorites = serde_json::json!({
        "folder": gallery.page.text("qf_folder"),
        "total": gallery.page.number("total"),
        "items": gallery.page.number("st_items_count"),
        "failed_events": gallery.page.bridge.evidence()["errors"].as_array().map(Vec::len).unwrap_or(0),
    });

    // Bytes (split lane only: the merged lane has no loopback proxy): replay
    // every window request the page sent, and the whole-page scan the old
    // lane used, against the page's own proxy. The merged lane's answers come
    // from the same service code.
    let mut window_bytes = 0usize;
    let mut scan = Vec::new();
    let mut scan_entries = 0usize;
    if lane == "split" {
        // The gate records `address body`; the replay sends the body as it was.
        let windows: Vec<String> = request_gate::bodies()
            .into_iter()
            .filter(|record| record.contains("/photos/window"))
            .filter_map(|record| record.split_once(' ').map(|(_, body)| body.to_string()))
            .collect();
        for body in &windows {
            let (status, payload) = exchange(
                "POST",
                "/apps/checked-desktop/api/photos/window",
                Some(body),
            );
            assert_eq!(status, 200, "the replayed window read is answered");
            window_bytes += payload.len();
        }
        let (status, payload) = exchange("GET", "/apps/checked-desktop/api/photos/scan?dir=", None);
        assert_eq!(status, 200, "the whole-page scan is answered");
        let value: serde_json::Value = serde_json::from_slice(&payload).expect("the scan is JSON");
        scan_entries = value["entries"].as_array().map(Vec::len).unwrap_or(0);
        scan = payload;
        // The service's own rule, the control of the page's folder refusal
        // (the page suite's out-of-root case): asked directly for a folder
        // outside the authorized root, it refuses.
        let (status, _) = exchange("GET", "/apps/checked-desktop/api/photos/scan?dir=..", None);
        assert_eq!(status, 400, "a folder outside the photo root is refused");
    }
    let photos = gallery.photos.clone();
    drop(gallery);
    let _ = std::fs::remove_dir_all(&photos);

    let report = serde_json::json!({
        "lane": lane,
        "items": count,
        "ms": marks,
        "window_requests": meter.window_requests,
        "phase_requests": phase_requests,
        "rows_asked": meter.rows_asked,
        "window_answer_bytes": window_bytes,
        "listings_built": after_jump.listings_built,
        "index_hits": after_jump.index_hits,
        "peak_in_flight": meter.peak_in_flight,
        "max_window_items": meter.max_items,
        "max_cache_count": meter.max_cache,
        "scan_entries": scan_entries,
        "scan_bytes": scan.len(),
        "favorites": favorites,
        "pages": last_page,
    });
    eprintln!("P1156_SCALE {}", report);
}
