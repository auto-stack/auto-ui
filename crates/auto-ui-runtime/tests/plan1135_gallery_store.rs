//! PLAN-1135（T-02 余项 / D-1135-4 ①）：029 窗口化数据源的状态机。
//!
//! `examples/ui/029-photo-gallery/src/front/gallery_store.at` 是不碰后端的纯状态机：
//! 页面把视口需要的区间喂给它（`Range`），把服务的应答交给它（`Adopt`/`Failed`），
//! 它告诉页面要不要发请求、发什么。这里用受检包引擎装载**真实的** store 单元，逐条
//! 对拍 Design 61 §4 的发布规则。029 的页面本身在受检车道上仍被 master 既有的
//! owned clone 缺陷挡着（PLAN-131），所以数据源先在这里独立取证。
//!
//! 需要按序跑（`--test-threads=1`）。
#![cfg(all(windows, feature = "ace-bridge"))]

use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::packages::PackageModuleInput;
use auto_ui_runtime::ui::ace_package_bridge::PackageStateEngine;
use auto_ui_runtime::ui::ace_state_bridge::{AceStateValue, DispatchOutcome};

const FRONT: &str = "../../examples/ui/029-photo-gallery/src/front";

fn front(name: &str) -> String {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(FRONT)
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn unit(id: &str, source: &str) -> PackageModuleInput {
    PackageModuleInput {
        package: "app".into(),
        version: "1.0.0".into(),
        id: id.into(),
        source: source.into(),
        provider: None,
    }
}

/// The real store behind a consumer that only mounts it.
struct Store {
    engine: PackageStateEngine,
}

#[derive(Clone, Debug, PartialEq)]
struct State {
    need: bool,
    want_start: i32,
    want_limit: i32,
    want_snapshot: String,
    want_seq: i32,
    generation: i32,
    snapshot: String,
    total: i32,
    offset: i32,
    items: i32,
    records: i32,
    status: String,
    found: i32,
    found_title: String,
    found_rev: String,
    page_len: i32,
    pinned: i32,
    cache: i32,
}

impl Store {
    fn new() -> Store {
        let consumer = "use gallery_store: GalleryStore\nwidget App {\n    view {\n        text \"x\" {\n        }\n    }\n}\n";
        let units = vec![
            unit("gallery_types", &front("gallery_types.at")),
            unit("gallery_store", &front("gallery_store.at")),
            unit("main", consumer),
        ];
        let mut engine = PackageStateEngine::new(units, "app::main", LegacyWidgetAlias::Accept)
            .unwrap_or_else(|errors| panic!("the gallery store compiles: {errors}"));
        engine.mount("a", vec![]).expect("mount");
        Store { engine }
    }

    fn send(&mut self, message: &str, args: &[AceStateValue]) {
        let outcome = self
            .engine
            .dispatch_with_args("a", &format!("St_{message}"), args)
            .unwrap_or_else(|error| panic!("{message}: {error}"));
        assert!(
            matches!(outcome, DispatchOutcome::Delivered(_)),
            "{message} was not delivered: {outcome:?}"
        );
    }

    fn state(&self) -> State {
        let text = |name: &str| -> String {
            self.engine
                .read_all("a")
                .expect("the instance is live")
                .into_iter()
                .find(|(field, _)| field == name || field == &format!("st_{name}"))
                .map(|(_, value)| format!("{value:?}"))
                .unwrap_or_else(|| panic!("no field {name}"))
        };
        let int = |name: &str| -> i32 {
            let raw = text(name);
            raw.trim_start_matches("Int(")
                .trim_end_matches(')')
                .parse()
                .unwrap_or_else(|error| panic!("{name} = {raw}: {error}"))
        };
        let flag = |name: &str| text(name).starts_with("Bool(true)");
        let str_value = |name: &str| -> String {
            let raw = text(name);
            raw.trim_start_matches("Str(\"")
                .trim_end_matches("\")")
                .replace("\\\"", "\"")
                .to_string()
        };
        State {
            need: flag("need"),
            want_start: int("want_start"),
            want_limit: int("want_limit"),
            want_snapshot: str_value("want_snapshot"),
            want_seq: int("want_seq"),
            generation: int("generation"),
            snapshot: str_value("snapshot"),
            total: int("total"),
            offset: int("offset"),
            items: int("items_count"),
            records: int("records_count"),
            status: str_value("status"),
            found: int("found"),
            found_title: str_value("found_title"),
            found_rev: str_value("found_rev"),
            page_len: int("page_len"),
            pinned: int("pinned_count"),
            cache: int("cache_count"),
        }
    }
}

/// A service answer in the contract's shape: `count` items from `start`, all with
/// distinct ids, titled by their absolute position.
fn window(status: &str, start: usize, count: usize, total: usize, snapshot: &str) -> String {
    let items: Vec<String> = (0..count)
        .map(|index| {
            let at = start + index;
            format!(
                "{{\"id\":\"id-{at}\",\"title\":\"Photo {at}\",\"date\":\"2026-09-21\",\"size_str\":\"67 B\",\"width\":320,\"height\":240,\"sort_key\":{},\"thumb_url\":\"/thumb/id-{at}\",\"full_url\":\"/full/id-{at}\"}}",
                1_790_000_000_i64 + at as i64
            )
        })
        .collect();
    format!(
        "{{\"status\":\"{status}\",\"start\":{start},\"items\":[{}],\"total\":{total},\"has_more\":false,\"snapshot\":\"{snapshot}\"}}",
        items.join(",")
    )
}

fn int(value: i32) -> AceStateValue {
    AceStateValue::Int(value)
}

fn text(value: &str) -> AceStateValue {
    AceStateValue::Str(value.into())
}

#[test]
fn plan1135_gallery_store_requests_only_what_the_viewport_needs() {
    let mut store = Store::new();
    store.send("Query", &[text(""), text(""), text("mtime_desc")]);
    assert_eq!(store.state().status, "none");

    // First screen: positions [0, 12) of page 1 are visible and nothing is loaded.
    store.send("Range", &[int(0), int(12)]);
    let wanted = store.state();
    assert!(wanted.need, "{wanted:?}");
    assert_eq!((wanted.want_start, wanted.want_limit), (0, 18));
    assert_eq!(wanted.want_snapshot, "", "nothing adopted yet");
    assert_eq!(wanted.want_seq, 1);

    // The page says it sent it: no second request for the same range.
    store.send("Sent", &[]);
    assert!(!store.state().need);
    assert_eq!(store.state().status, "loading");

    // The answer arrives as JSON with fewer items than asked (end of the page).
    store.send(
        "Adopt",
        &[int(1), text(&window("ok", 0, 18, 10_000, "v1.abc"))],
    );
    let ready = store.state();
    assert_eq!(ready.status, "ready");
    assert_eq!(
        (ready.items, ready.records, ready.offset, ready.total),
        (18, 18, 0, 10_000)
    );
    assert_eq!(
        ready.snapshot, "v1.abc",
        "the first answer fixes the version"
    );

    // The loaded window covers the range: no request.
    store.send("Range", &[int(0), int(12)]);
    assert!(
        !store.state().need,
        "an uncovered-free range does not request"
    );

    // Scrolling into unloaded positions asks only for the missing part, from the
    // loaded end, carrying the version.
    store.send("Range", &[int(14), int(26)]);
    let scrolled = store.state();
    assert!(scrolled.need);
    assert_eq!((scrolled.want_start, scrolled.want_limit), (8, 24));
    assert_eq!(scrolled.want_snapshot, "v1.abc");
    assert_eq!(scrolled.want_seq, 2);

    // That answer meets the loaded window: the two become one range.
    store.send("Sent", &[]);
    store.send(
        "Adopt",
        &[int(2), text(&window("ok", 8, 24, 10_000, "v1.abc"))],
    );
    let merged = store.state();
    assert_eq!(
        (
            merged.status.as_str(),
            merged.offset,
            merged.items,
            merged.records
        ),
        ("ready", 0, 32, 32)
    );
    assert_eq!(
        merged.cache, 32,
        "the cache is the window plus the pinned photos"
    );
    store.send("Range", &[int(14), int(26)]);
    assert!(!store.state().need, "the whole range is loaded now");
}

/// The cache has a limit of 192 (pinned photos included); a merged window
/// that outgrows it loses the end farther from the newest answer.
#[test]
fn plan1135_gallery_store_keeps_at_most_192_and_drops_the_far_end() {
    let mut store = Store::new();
    store.send("Query", &[text(""), text(""), text("mtime_desc")]);
    // Down the page in steps of one response: each answer extends the window.
    let mut at = 0;
    let mut request = 1;
    loop {
        store.send("Ensure", &[int(at), int(at + 64)]);
        let wanted = store.state();
        assert!(wanted.need, "nothing new to ask for at {at}");
        let (start, limit) = (wanted.want_start, wanted.want_limit);
        assert!(limit <= 64, "one response carries at most 64: {limit}");
        store.send("Sent", &[]);
        store.send(
            "Adopt",
            &[
                int(request),
                text(&window(
                    "ok",
                    start as usize,
                    limit as usize,
                    10_000,
                    "v1.abc",
                )),
            ],
        );
        request += 1;
        let state = store.state();
        assert!(
            state.cache <= 192,
            "the cache stays within 192: {}",
            state.cache
        );
        assert_eq!(state.cache, state.items + state.pinned);
        at += 64;
        if at >= 6 * 64 {
            break;
        }
    }
    let full = store.state();
    assert_eq!(
        (full.offset, full.items),
        (6 * 64 - 192, 192),
        "the newest 192 of what was asked for"
    );

    // Back up: the earlier items were dropped, so they are asked for again.
    store.send("Ensure", &[int(0), int(64)]);
    let back = store.state();
    assert!(back.need, "an evicted range is requested again");
    assert_eq!((back.want_start, back.want_limit), (0, 64));
    store.send("Sent", &[]);
    store.send(
        "Adopt",
        &[int(request), text(&window("ok", 0, 64, 10_000, "v1.abc"))],
    );
    let after = store.state();
    // It does not touch the loaded range (192 positions away), so it takes
    // the cache's place rather than joining it.
    assert_eq!(
        (after.offset, after.items, after.cache),
        (0, 64, 64),
        "a range apart from the loaded one replaces it"
    );
}

/// A need wider than one response arrives in segments, and only the missing
/// segment is asked for each time.
#[test]
fn plan1135_gallery_store_asks_a_wide_need_in_segments() {
    let mut store = Store::new();
    store.send("Query", &[text(""), text(""), text("mtime_desc")]);
    store.send("Ensure", &[int(0), int(100)]);
    assert_eq!(
        (store.state().want_start, store.state().want_limit),
        (0, 64)
    );
    store.send("Sent", &[]);
    store.send(
        "Adopt",
        &[int(1), text(&window("ok", 0, 64, 1_000, "v1.abc"))],
    );
    store.send("Ensure", &[int(0), int(100)]);
    let second = store.state();
    assert!(second.need);
    assert_eq!(
        (second.want_start, second.want_limit),
        (64, 36),
        "the rest of the need"
    );
    store.send("Sent", &[]);
    store.send(
        "Adopt",
        &[int(2), text(&window("ok", 64, 36, 1_000, "v1.abc"))],
    );
    let whole = store.state();
    assert_eq!(
        (whole.offset, whole.items),
        (0, 100),
        "one range of 100 items"
    );
    store.send("Ensure", &[int(0), int(100)]);
    assert!(!store.state().need);
}

/// A photo fetched by its id stays readable after the window moved on; the
/// two most recent are kept and they count towards the limit.
#[test]
fn plan1135_gallery_store_pins_photos_fetched_by_id() {
    let mut store = Store::new();
    store.send("Query", &[text(""), text(""), text("mtime_desc")]);
    store.send("Ensure", &[int(0), int(64)]);
    store.send("Sent", &[]);
    store.send(
        "Adopt",
        &[int(1), text(&window("ok", 0, 64, 1_000, "v1.abc"))],
    );
    for id in [900, 901, 902] {
        store.send("Item", &[text(&window("ok", id, 1, 1_000, "v1.abc"))]);
    }
    let pinned = store.state();
    assert_eq!(
        (pinned.pinned, pinned.cache),
        (2, 66),
        "the two most recent, counted with the window"
    );
    store.send("Index", &[text("id-900")]);
    assert_eq!(
        store.state().found,
        -1,
        "the oldest pinned photo was let go"
    );
    for id in [901, 902] {
        store.send("Index", &[text(&format!("id-{id}"))]);
        let found = store.state();
        assert_eq!(
            (found.found, found.found_title.as_str()),
            (0, format!("Photo {id}").as_str()),
            "still readable outside the window"
        );
    }
    // The window leaves: the pinned photos stay.
    store.send("Ensure", &[int(400), int(464)]);
    store.send("Sent", &[]);
    store.send(
        "Adopt",
        &[int(2), text(&window("ok", 400, 64, 1_000, "v1.abc"))],
    );
    let moved = store.state();
    assert_eq!(
        (moved.offset, moved.items, moved.pinned, moved.cache),
        (400, 64, 2, 66)
    );
    store.send("Index", &[text("id-902")]);
    assert_eq!(store.state().found, 0, "pinned through the move");
}

/// A read that fails marks the window retryable and touches nothing else; a
/// late answer of a retired generation publishes nothing.
#[test]
fn plan1135_gallery_store_fails_soft_and_ignores_a_retired_generation() {
    let mut store = Store::new();
    store.send("Query", &[text(""), text(""), text("mtime_desc")]);
    store.send("Ensure", &[int(0), int(64)]);
    store.send("Sent", &[]);
    store.send(
        "Adopt",
        &[int(1), text(&window("ok", 0, 64, 1_000, "v1.abc"))],
    );
    store.send("Ensure", &[int(200), int(264)]);
    let failed_seq = store.state().want_seq;
    store.send("Sent", &[]);
    store.send("Failed", &[int(failed_seq)]);
    let failed = store.state();
    assert_eq!(
        (
            failed.status.as_str(),
            failed.items,
            failed.total,
            failed.snapshot.as_str()
        ),
        ("loading", 64, 1_000, "v1.abc"),
        "a failure with sends left is a retry of the same request, and touches nothing else"
    );
    assert!(
        failed.need,
        "the same range is asked for again, the same way"
    );
    assert_eq!(
        (failed.want_start, failed.want_snapshot.as_str()),
        (200, "v1.abc")
    );

    // The query changes while an answer is on its way: that answer is retired.
    store.send("Query", &[text(""), text("Trip"), text("mtime_desc")]);
    let retired = store.state();
    assert_eq!(
        (retired.generation, retired.snapshot.as_str(), retired.items),
        (1, "", 0)
    );
    store.send(
        "Adopt",
        &[
            int(failed.want_seq),
            text(&window("ok", 200, 64, 1_000, "v1.abc")),
        ],
    );
    let late = store.state();
    assert_eq!(
        (late.items, late.snapshot.as_str(), late.status.as_str()),
        (0, "", "none"),
        "nothing published"
    );
}

#[test]
fn plan1135_gallery_store_keeps_one_version_per_generation() {
    let mut store = Store::new();
    store.send("Query", &[text(""), text(""), text("mtime_desc")]);
    store.send("Range", &[int(0), int(12)]);
    let seq = store.state().want_seq;
    store.send("Sent", &[]);

    // A late answer to an older request publishes nothing.
    store.send("Range", &[int(40), int(52)]);
    let newer = store.state().want_seq;
    assert!(newer > seq);
    store.send(
        "Adopt",
        &[int(seq), text(&window("ok", 0, 18, 10_000, "v1.old"))],
    );
    let late = store.state();
    assert_eq!((late.items, late.snapshot), (0, String::new()));

    // The current answer is adopted.
    store.send(
        "Adopt",
        &[int(newer), text(&window("ok", 34, 24, 10_000, "v1.abc"))],
    );
    let adopted = store.state();
    assert_eq!(
        (adopted.items, adopted.offset, adopted.snapshot),
        (24, 34, String::from(String::from("v1.abc")))
    );

    // The same query again does not open a new generation or drop the version.
    store.send("Query", &[text(""), text(""), text("mtime_desc")]);
    assert_eq!(
        (store.state().generation, store.state().snapshot),
        (0, String::from("v1.abc"))
    );

    // A changed query does.
    store.send("Query", &[text(""), text("trip"), text("mtime_asc")]);
    let changed = store.state();
    assert_eq!(
        (
            changed.generation,
            changed.snapshot,
            changed.items,
            changed.total
        ),
        (1, String::new(), 0, 0)
    );
    store.send("Range", &[int(0), int(12)]);
    let again = store.state();
    assert!(again.need);
    assert_eq!(
        again.want_snapshot, "",
        "the new generation asks without a version"
    );
}

#[test]
fn plan1135_gallery_store_retires_a_stale_version_and_retries() {
    let mut store = Store::new();
    store.send("Query", &[text(""), text(""), text("mtime_desc")]);
    store.send("Range", &[int(0), int(12)]);
    store.send("Sent", &[]);
    store.send(
        "Adopt",
        &[int(1), text(&window("ok", 0, 18, 10_000, "v1.abc"))],
    );
    assert_eq!(store.state().snapshot, "v1.abc");

    // The directory changed: the service reports the retired version.
    store.send("Range", &[int(60), int(72)]);
    assert_eq!(store.state().want_snapshot, "v1.abc");
    let stale_seq = store.state().want_seq;
    store.send("Adopt", &[int(stale_seq), text("{\"status\":\"stale_snapshot\",\"start\":0,\"items\":[],\"total\":0,\"has_more\":false,\"snapshot\":\"\"}")]);
    let stale = store.state();
    assert_eq!(
        (stale.status, stale.snapshot),
        (String::from(String::from("stale")), String::new())
    );
    // The design retires the whole generation: the window goes with the version.
    assert_eq!((stale.items, stale.total, stale.cache), (0, 0, 0));

    // The next request goes without a version and adopts the new one.
    store.send("Range", &[int(60), int(72)]);
    let reasked = store.state();
    assert!(reasked.need);
    assert_eq!(reasked.want_snapshot, "");
    store.send("Sent", &[]);
    store.send(
        "Adopt",
        &[
            int(reasked.want_seq),
            text(&window("ok", 54, 24, 10_003, "v2.def")),
        ],
    );
    let fresh = store.state();
    assert_eq!(
        (fresh.status, fresh.snapshot, fresh.total, fresh.offset),
        (
            String::from(String::from("ready")),
            String::from(String::from("v2.def")),
            10_003,
            54
        )
    );
}

#[test]
fn plan1135_gallery_store_fails_without_clearing_other_windows() {
    let mut store = Store::new();
    store.send("Query", &[text(""), text(""), text("mtime_desc")]);
    store.send("Range", &[int(0), int(12)]);
    store.send("Sent", &[]);
    store.send(
        "Adopt",
        &[int(1), text(&window("ok", 0, 18, 10_000, "v1.abc"))],
    );

    // The next read fails on the transport: only its status changes.
    store.send("Range", &[int(40), int(52)]);
    let failed_seq = store.state().want_seq;
    store.send("Sent", &[]);
    store.send("Failed", &[int(failed_seq)]);
    let failed = store.state();
    assert_eq!(
        failed.status, "loading",
        "a failure with sends left is a retry, not an error"
    );
    assert!(failed.need, "the same range is asked for again");
    assert_eq!((failed.want_start, failed.want_limit), (34, 24));
    assert_eq!(
        (failed.items, failed.snapshot.as_str(), failed.total),
        (18, "v1.abc", 10_000)
    );

    // Three sends in all; a third failure leaves the window as an error.
    for _ in 0..2 {
        store.send("Sent", &[]);
        store.send("Failed", &[int(failed_seq)]);
    }
    let exhausted = store.state();
    assert_eq!(
        (exhausted.status.as_str(), exhausted.need, exhausted.items),
        ("error", false, 18)
    );
    assert_eq!(exhausted.snapshot, "v1.abc", "the adopted version stays");

    // A named service refusal other than a stale version is an error too.
    let mut other = Store::new();
    other.send("Query", &[text(""), text(""), text("mtime_desc")]);
    other.send("Range", &[int(40), int(52)]);
    other.send("Sent", &[]);
    other.send(
        "Adopt",
        &[int(1), text(&window("unauthorized", 0, 0, 0, ""))],
    );
    assert_eq!(other.state().status, "error");
    assert!(!other.state().need, "a refusal is not retried on its own");

    // A failure of an older request does not touch the current one.
    store.send("Range", &[int(40), int(52)]);
    let current = store.state().want_seq;
    store.send("Sent", &[]);
    store.send("Failed", &[int(failed_seq)]);
    assert_eq!(store.state().status, "loading");
    store.send(
        "Adopt",
        &[int(current), text(&window("ok", 34, 24, 10_000, "v1.abc"))],
    );
    assert_eq!(store.state().status, "ready");

    // A payload that is not JSON cannot come from the page (it stringifies a typed
    // answer), and on the checked lanes a failed parse is a dispatch error rather
    // than something the store's catch sees, so it is not exercised here.
}

#[test]
fn plan1135_gallery_store_maps_pages_and_finds_loaded_items() {
    let mut store = Store::new();
    store.send("Query", &[text(""), text(""), text("mtime_desc")]);
    // Page 7, positions [10, 22): the request is absolute.
    store.send("Page", &[int(7)]);
    assert_eq!(
        store.state().generation,
        0,
        "paging keeps the query and its version"
    );
    store.send("Range", &[int(10), int(22)]);
    let page = store.state();
    assert!(page.need);
    assert_eq!((page.want_start, page.want_limit), (6 * 50 + 4, 24));
    store.send("Sent", &[]);
    store.send(
        "Adopt",
        &[
            int(page.want_seq),
            text(&window("ok", 304, 24, 10_000, "v1.abc")),
        ],
    );
    let loaded = store.state();
    assert_eq!((loaded.offset, loaded.items), (4, 24));

    // Items are found by their stable id; an evicted one is not.
    store.send("Index", &[text("id-315")]);
    assert_eq!(store.state().found, 11);
    store.send("Index", &[text("id-3")]);
    assert_eq!(store.state().found, -1);

    // By its position in the loaded window, for the keys that step one item.
    store.send("At", &[int(0)]);
    let first = store.state();
    assert_eq!((first.found, first.found_title.as_str()), (0, "Photo 304"));
    store.send("At", &[int(23)]);
    assert_eq!(store.state().found, 23, "the last item of the window");
    assert_eq!(store.state().found_title, "Photo 327");
    store.send("At", &[int(24)]);
    assert_eq!(store.state().found, -1, "one past the window");
    store.send("At", &[int(-1)]);
    assert_eq!(store.state().found, -1);

    // The page length is the result's share of this page.
    assert_eq!(loaded.page_len, 50);
    store.send("Page", &[int(200)]);
    store.send("Range", &[int(0), int(1)]);
    store.send("Sent", &[]);
    store.send(
        "Adopt",
        &[
            int(store.state().want_seq),
            text(&window("ok", 9_950, 50, 10_000, "v1.abc")),
        ],
    );
    assert_eq!(store.state().page_len, 50, "the last full page");
    store.send("Page", &[int(201)]);
    store.send("Range", &[int(0), int(1)]);
    store.send("Sent", &[]);
    store.send(
        "Adopt",
        &[
            int(store.state().want_seq),
            text(&window("ok", 10_000, 0, 10_000, "v1.abc")),
        ],
    );
    assert_eq!(store.state().page_len, 0, "past the end");

    // A photo outside the window is fetched on its own and reported the same way.
    store.send("Page", &[int(1)]);
    store.send("Index", &[text("id-400")]);
    assert_eq!(store.state().found, -1);
    store.send("Item", &[text(&window("ok", 400, 1, 10_000, "v1.abc"))]);
    let own = store.state();
    assert_eq!(
        (own.found, own.found_title.as_str(), own.found_rev.as_str()),
        (0, "Photo 400", "1790000400")
    );
    store.send("Item", &[text(&window("not_found", 0, 0, 10_000, ""))]);
    assert_eq!(store.state().found, -1);
    store.send("Item", &[text(&window("ok", 0, 2, 10_000, "v1.abc"))]);
    assert_eq!(
        store.state().found,
        -1,
        "only a one-item answer describes the photo"
    );
    store.send("Miss", &[]);
    assert_eq!(store.state().found, -1);

    // A huge range is capped at one response's worth.
    store.send("Page", &[int(1)]);
    store.send("Range", &[int(0), int(100)]);
    assert_eq!(store.state().want_limit, 64);
}

/// The store files stay free of the old whole-directory path: the windowed
/// source must not fall back to reading everything.
#[test]
fn plan1135_gallery_store_never_reads_the_whole_directory() {
    for name in ["gallery_store.at", "gallery_types.at"] {
        // Comments may name the old path; code must not.
        let source = front(name);
        let code: Vec<&str> = source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect();
        let code = code.join(
            "
",
        );
        assert!(!code.contains("/api/photos/scan"), "{name} must not scan");
        assert!(!code.contains("Http."), "{name} must not do I/O");
    }
}

/// A request left unanswered: the page's guard gives the window up after its
/// ticks run out; the window it had stays readable, and the next intent asks for
/// the range again.
#[test]
fn plan1135_gallery_store_gives_a_window_up_but_keeps_what_it_loaded() {
    let mut store = Store::new();
    store.send("Query", &[text(""), text(""), text("mtime_desc")]);
    store.send("Range", &[int(0), int(12)]);
    store.send("Sent", &[]);
    assert!(!store.state().need, "outstanding, nothing to ask yet");

    // The guard gives it up: no need, and the page has an error to show.
    store.send("GiveUp", &[]);
    let given_up = store.state();
    assert_eq!((given_up.status.as_str(), given_up.need), ("error", false));

    // The next intent asks for the range again, in the same generation.
    let generation = store.state().generation;
    store.send("Range", &[int(0), int(12)]);
    let again = store.state();
    assert_eq!(
        (again.need, again.want_start, again.want_limit),
        (true, 0, 18)
    );
    assert_eq!(again.generation, generation, "the generation stands");

    // Answered: the window loads and nothing is asked.
    store.send("Sent", &[]);
    let seq = store.state().want_seq;
    store.send(
        "Adopt",
        &[int(seq), text(&window("ok", 0, 18, 10_000, "v1.abc"))],
    );
    let ready = store.state();
    assert_eq!(
        (ready.status.as_str(), ready.need, ready.items),
        ("ready", false, 18)
    );
}
