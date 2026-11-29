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

#[path = "support/p1135_gallery.rs"]
mod page_support;
#[path = "support/p1156_gallery.rs"]
mod gallery;
#[path = "support/ui980.rs"]
mod ui980;

use auto_ui_runtime::ui::ace_state_bridge::request_gate;
use gallery::*;
use page_support::{repo, topology, SERIAL, GALLERY};
use std::io::{Read, Write};
use std::time::Instant;

/// The page's first screen at 1400 x 900: five rows of three.
const FIRST: &str = r#"{"start":0,"end":15,"cols":3,"offset":0,"viewportH":900,"contentH":6500}"#;
/// Rows 30..50 of one column: a range the first window does not hold.
const SCROLLED: &str = r#"{"start":30,"end":50,"cols":1,"offset":3960,"viewportH":900,"contentH":9000}"#;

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
                let digits: String = body[at + 8..].chars().take_while(char::is_ascii_digit).collect();
                if let Ok(limit) = digits.parse::<usize>() {
                    self.rows_asked += limit;
                }
            }
        }
    }
}

/// One HTTP/1.1 exchange with the page's loopback proxy, through the same
/// Node client family the browser tier uses: the status and the body's bytes.
fn exchange(method: &str, target: &str, body: Option<&str>) -> (u16, Vec<u8>) {
    let port = proxy_port();
    let script = std::env::temp_dir().join(format!("p1156-replay-{}.mjs", std::process::id()));
    std::fs::write(
        &script,
        r#"import http from "node:http";
const [port, method, target, body] = process.argv.slice(2);
const request = http.request({ host: "127.0.0.1", port, path: target, method,
  headers: { "Content-Type": "application/json", "Content-Length": Buffer.byteLength(body ?? "") } }, (reply) => {
  const chunks = [];
  reply.on("data", (chunk) => chunks.push(chunk));
  reply.on("end", () => { process.stdout.write(String(reply.statusCode ?? 0) + "\n" + Buffer.concat(chunks).toString("base64")); });
});
request.setTimeout(60000, () => request.destroy(new Error("the proxy fell silent")));
request.on("error", (error) => { console.error(String(error)); process.exit(3); });
request.end(body ?? "");
"#,
    )
    .expect("write the replay client");
    let out = std::process::Command::new(std::env::var("AUTO_NODE_BIN").unwrap_or_else(|_| "node".to_string()))
        .arg(&script)
        .arg(port.to_string())
        .arg(method)
        .arg(target)
        .arg(body.unwrap_or(""))
        .output()
        .expect("node spawn");
    let _ = std::fs::remove_file(&script);
    assert!(out.status.success(), "the replay client failed: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let (status, payload) = stdout.split_once('\n').expect("the status line");
    let bytes = payload.trim();
    (
        status.trim().parse().unwrap_or(0),
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, bytes).expect("the answer is base64"),
    )
}

/// The port of the split topology's proxy.
fn proxy_port() -> String {
    let base = std::env::var(auto_ui_runtime::ui::ace_state_bridge::CHECKED_BACK_SPLIT_ENV)
        .expect("the split topology sets the back proxy's app base");
    base.rsplit(':')
        .next()
        .and_then(|tail| tail.split('/').next())
        .expect("the proxy's port")
        .to_string()
}

#[test]
#[ignore = "integration tier: P1156_SCALE=<items> P1156_LANE=<merged|split>"]
fn p1156_the_original_gallery_at_scale() {
    let count: usize = std::env::var("P1156_SCALE").ok().and_then(|v| v.parse().ok()).expect("P1156_SCALE=<items>");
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
    let cold_requests = request_gate::bodies().iter().filter(|b| b.contains("/photos/window")).count();
    phase_requests.insert("cold".into(), serde_json::json!(cold_requests));
    let cold = gallery.query_stats().expect("the photos are registered");
    meter.sample_requests(&request_gate::bodies());
    meter.sample(&gallery.page);
    assert_eq!(gallery.page.number("st_total"), count as i64);
    assert_eq!(gallery.page.number("st_items_count"), 7, "the first window is the page top plus the margin, not the page");
    assert_eq!(gallery.page.number("st_page_len"), 50);

    // First screen: the grid asks for what it shows.
    let before = meter.window_requests;
    let started = Instant::now();
    gallery.see(FIRST, 21);
    lap("first_screen_ms", started);
    meter.sample_requests(&request_gate::bodies());
    phase_requests.insert("first_screen".into(), serde_json::json!(meter.window_requests - before));
    meter.sample(&gallery.page);
    assert!(meter.window_requests > before, "the first screen reads its window");

    // Hot: the same need on the same snapshot asks for nothing.
    let before = meter.window_requests;
    let cold_hits = cold.index_hits;
    let started = Instant::now();
    gallery.viewport(FIRST);
    gallery.run(120);
    lap("hot_window_ms", started);
    meter.sample(&gallery.page);
    assert_eq!(meter.window_requests, before, "a covered need on the same snapshot asks for nothing");
    let hot = gallery.query_stats().expect("registered");
    assert_eq!(hot.listings_built, cold.listings_built, "the directory is listed once");
    assert!(hot.index_hits >= cold_hits, "{}", "the hot need is an index hit");

    // Scroll: a range the window does not hold.
    let before = meter.window_requests;
    let started = Instant::now();
    gallery.viewport(SCROLLED);
    gallery.until(|page| {
        (page.number("vr_start"), page.number("vr_end")) == (24, 50)
            && page.text("st_status") == "ready"
            && !page.flag("st_need")
            && page.number("st_offset") > 0
    });
    lap("scroll_ms", started);
    meter.sample_requests(&request_gate::bodies());
    phase_requests.insert("scroll".into(), serde_json::json!(meter.window_requests - before));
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
    meter.sample_requests(&request_gate::bodies());
    phase_requests.insert("jump".into(), serde_json::json!(meter.window_requests - before));
    meter.sample(&gallery.page);
    let after_jump = gallery.query_stats().expect("registered");
    assert_eq!(gallery.page.text("load_error"), "");
    assert!(meter.max_items <= 64, "one answer never carries more than a response: {}", meter.max_items);
    assert!(meter.peak_in_flight <= 2, "at most two requests in flight: {}", meter.peak_in_flight);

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
            let (status, payload) = exchange("POST", "/apps/checked-desktop/api/photos/window", Some(body));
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
        "pages": last_page,
    });
    eprintln!("P1156_SCALE {}", report);
}
