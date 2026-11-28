//! PLAN-1135（T-02，V-01 / V-05）：相册有序窗口与邻居读在两种适配器下的合同。
//!
//! - **merged**：受检桌面的进程内会话（`FileBackendSession` → `native_json`）。
//!   进程内请求的键是 `file-session-<nonce>`，`route_request` 到不了回环代理的
//!   照片臂，所以查询按会话的应用身份另行登记，在进 VM 会话之前直答。
//! - **split**：真实回环 HTTP → back proxy → 原生照片臂。
//!
//! 两个适配器进的是同一个查询服务。判据：
//! - 窗口与独立预期的有序序列逐项一致（筛选先于范围，排序先于范围，同 mtime
//!   保持列表原序），总数准确，远端位置可读；
//! - 拒绝是具名业务值（HTTP 200 + `status`），不带条目；
//! - 同一输入在两个适配器下得到逐字节相同的响应；
//! - 快照绑定注册、查询与数据集版本；每个数据集版本只列一次目录。
//!
//! 预期序列由本文件自己的规则算出（mtime，然后文件名小写字典序）。夹具的文件名
//! 都是补零编号，自然序与字典序对它们一致，所以这条规则独立于被测实现。

use ace_av::component_event_sessions::{HttpFailure, HttpProvider};
use auto_ui_runtime::back_proxy::{
    BackProxyConfig, RunningProxy, SessionSpec, checked_photo_query_stats,
    open_checked_file_session, register_checked_photos, start,
};
use auto_ui_runtime::ui::ace_state_bridge::{CHECKED_BACK_SPLIT_ENV, UiHttpProvider};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const APP: &str = "checked-desktop";
const OTHER_APP: &str = "other-desktop";
const COUNT: i64 = 100;
const BASE_MTIME: u64 = 1_790_000_000;
const WINDOW: &str = "/api/photos/window";
const NEIGHBORS: &str = "/api/photos/neighbors";

const PNG_1PX: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

static SERIAL: Mutex<()> = Mutex::new(());

/// 两个用例都改 split 基址环境变量——串行。
fn lock() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|error| error.into_inner())
}

/// 设置 split 基址，Drop 时恢复原值。
struct SplitBase {
    previous: Option<String>,
}

impl SplitBase {
    fn set(base: String) -> Self {
        let previous = std::env::var(CHECKED_BACK_SPLIT_ENV).ok();
        std::env::set_var(CHECKED_BACK_SPLIT_ENV, base);
        Self { previous }
    }
}

impl Drop for SplitBase {
    fn drop(&mut self) {
        match &self.previous {
            Some(value) => std::env::set_var(CHECKED_BACK_SPLIT_ENV, value),
            None => std::env::remove_var(CHECKED_BACK_SPLIT_ENV),
        }
    }
}

struct Fixture {
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// 第 `index` 张（从 1 起）。每 10 张一张中文名、每 23 张一个带保留字符的名字。
fn title_of(index: i64) -> String {
    if index % 23 == 0 {
        format!("trip & ({index:03}) #{}", index % 5)
    } else if index % 10 == 0 {
        format!("旅行_{index:03}")
    } else {
        format!("img_{index:03}")
    }
}

/// 同一余数的照片共用一个 mtime（整秒），制造同键组。
fn mtime_of(index: i64) -> u64 {
    BASE_MTIME + (index % 37) as u64
}

fn write_photo(path: &Path, mtime: u64) {
    std::fs::write(path, PNG_1PX).expect("write the 1x1 PNG");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .expect("reopen for times");
    file.set_times(
        std::fs::FileTimes::new()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(mtime)),
    )
    .expect("set the mtime");
}

impl Fixture {
    fn new() -> Fixture {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "plan1135_photos_{}_{nonce:020x}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("create the fixture root");
        let fixture = Fixture { root };
        fixture.add(COUNT);
        fixture
    }

    /// 追加到 `through`（含）为止的照片。
    fn add(&self, through: i64) {
        for index in 1..=through {
            write_photo(
                &self.root.join(format!("{}.png", title_of(index))),
                mtime_of(index),
            );
        }
    }

    /// NTFS 在新增文件之后才更新目录的修改时间；等它稳定再读。
    fn settle(&self) {
        let modified = || {
            std::fs::metadata(&self.root)
                .and_then(|meta| meta.modified())
                .expect("directory time")
        };
        let mut previous = modified();
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(20));
            let current = modified();
            if current == previous {
                return;
            }
            previous = current;
        }
        panic!("the directory time never settled");
    }
}

/// 独立预期：`(mtime, 文件名小写)` 排序后的标题序列。
fn expected(ascending: bool, search: &str) -> Vec<String> {
    let mut rows: Vec<(u64, String)> = (1..=COUNT)
        .map(|index| (mtime_of(index), title_of(index)))
        .filter(|(_, title)| title.to_lowercase().contains(search))
        .collect();
    rows.sort_by(|a, b| {
        let by_time = a.0.cmp(&b.0);
        let by_time = if ascending {
            by_time
        } else {
            by_time.reverse()
        };
        by_time.then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
    });
    rows.into_iter().map(|(_, title)| title).collect()
}

fn field(value: &serde_json::Value, key: &str) -> Vec<String> {
    value["items"]
        .as_array()
        .expect("items is an array")
        .iter()
        .map(|item| item[key].as_str().expect("a string field").to_string())
        .collect()
}

fn json(body: String) -> serde_json::Value {
    serde_json::from_str(&body).expect("the response is JSON")
}

fn refused(value: &serde_json::Value, status: &str, label: &str) {
    assert_eq!(value["status"], status, "{label}: {value}");
    assert_eq!(value["total"], 0, "{label}: {value}");
}

/// 记下一条响应；第二个适配器跑同一条时必须与第一个逐字节相同。快照含注册
/// 随机数，两个适配器是两次登记，对拍时不比它（各自身的一致性另行断言）。
fn record(
    seen: &mut BTreeMap<String, serde_json::Value>,
    key: &str,
    label: &str,
    value: serde_json::Value,
) -> serde_json::Value {
    let mut comparable = value.clone();
    if let Some(object) = comparable.as_object_mut() {
        object.remove("snapshot");
    }
    if let Some(other) = seen.get(key) {
        assert_eq!(
            &comparable, other,
            "{label}: `{key}` differs from the other adapter"
        );
    } else {
        assert!(
            seen.insert(key.to_string(), comparable).is_none(),
            "duplicate key {key}"
        );
    }
    value
}

fn api_at() -> PathBuf {
    // Only its declarations are loaded for the session; the photo reads never reach it.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/ui/029-photo-gallery/src/back/api.at")
}

fn ephemeral_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind :0")
        .local_addr()
        .expect("local_addr")
        .port()
}

struct Lanes {
    proxy: RunningProxy,
    fixture: Fixture,
    base: String,
}

/// 两个适配器，同一个授权照片根：回环代理登记 `APP` 与 `OTHER_APP`，
/// 进程内会话按同样的应用身份登记。
fn lanes() -> Lanes {
    let fixture = Fixture::new();
    fixture.settle();
    let proxy = start(BackProxyConfig {
        port: ephemeral_port(),
        sessions: Vec::new(),
        ..Default::default()
    })
    .expect("the back proxy starts");
    let base = format!("http://127.0.0.1:{}", proxy.port);
    let root = Some(fixture.root.to_string_lossy().into_owned());
    for app in [APP, OTHER_APP] {
        proxy.add_native_photo_at(app, root.clone(), &base);
        register_checked_photos(app, root.clone(), &base);
    }
    Lanes {
        proxy,
        fixture,
        base,
    }
}

/// merged：进程内会话，开在生产用的那张共享态上（`with_backend` 不读 split 基址）。
fn merged_provider(app: &str) -> UiHttpProvider {
    let backend = Arc::new(
        open_checked_file_session(SessionSpec {
            app_id: app.into(),
            back_entry: api_at(),
        })
        .expect("the in-process backend opens"),
    );
    UiHttpProvider::with_backend(Some(backend))
}

/// 经桌面实际使用的 provider 发一次 POST，取回响应体。
fn post(provider: &mut UiHttpProvider, path: &str, body: &str) -> Result<String, HttpFailure> {
    let job = provider.http_start(
        "auto.http.post-json.v1",
        &format!("auto:back:{path}"),
        Some(body),
    );
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(result) = provider.http_poll(job) {
            return result;
        }
        assert!(Instant::now() < deadline, "the request never completed");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn query(dir: &str, search: &str, sort: &str) -> String {
    format!(r#"{{"dir":"{dir}","search":"{search}","sort":"{sort}"}}"#)
}

/// 生成客户端投递的形状：记录形参按形参名 `req` 包一层。
fn window_body(
    dir: &str,
    search: &str,
    sort: &str,
    start: i64,
    limit: i64,
    snapshot: &str,
) -> String {
    format!(
        r#"{{"req":{{"query":{},"start":{start},"limit":{limit},"snapshot":"{snapshot}"}}}}"#,
        query(dir, search, sort)
    )
}

fn neighbors_body(search: &str, id: &str) -> String {
    format!(
        r#"{{"req":{{"query":{},"id":"{id}"}}}}"#,
        query("", search, "mtime_asc")
    )
}

fn window(
    provider: &mut UiHttpProvider,
    dir: &str,
    search: &str,
    sort: &str,
    start: i64,
    limit: i64,
    snapshot: &str,
) -> serde_json::Value {
    let body = window_body(dir, search, sort, start, limit, snapshot);
    let body = post(provider, WINDOW, &body)
        .unwrap_or_else(|failure| panic!("the window read must be HTTP 200: {failure:?}"));
    json(body)
}

/// 两个适配器共用的合同断言；每条响应按 `key` 记下，供逐字节对拍。
fn assert_contract(
    provider: &mut UiHttpProvider,
    label: &str,
    seen: &mut BTreeMap<String, serde_json::Value>,
) {
    // Ordered windows against the independent expectation.
    let first = record(
        seen,
        "desc_first",
        label,
        window(provider, "", "", "mtime_desc", 0, 12, ""),
    );
    assert_eq!(first["status"], "ok", "{label}");
    assert_eq!(
        field(&first, "title"),
        expected(false, "")[..12].to_vec(),
        "{label}: descending first page"
    );
    assert_eq!(
        (first["total"].as_u64(), first["has_more"].as_bool()),
        (Some(COUNT as u64), Some(true)),
        "{label}"
    );
    let snapshot = first["snapshot"].as_str().expect("a snapshot").to_string();
    assert!(
        snapshot.starts_with('v') && snapshot.len() <= 128,
        "{label}: {snapshot}"
    );

    let second = record(
        seen,
        "desc_second",
        label,
        window(provider, "", "", "mtime_desc", 12, 12, ""),
    );
    assert_eq!(
        field(&second, "title"),
        expected(false, "")[12..24].to_vec(),
        "{label}: descending second page"
    );
    assert_eq!(
        second["snapshot"], first["snapshot"],
        "{label}: one generation keeps one snapshot"
    );

    let middle = record(
        seen,
        "asc_middle",
        label,
        window(provider, "", "", "mtime_asc", 37, 20, ""),
    );
    assert_eq!(middle["start"], 37, "{label}");
    assert_eq!(
        field(&middle, "title"),
        expected(true, "")[37..57].to_vec(),
        "{label}: ascending middle"
    );

    let last = record(
        seen,
        "desc_last",
        label,
        window(provider, "", "", "mtime_desc", 96, 64, ""),
    );
    assert_eq!(
        field(&last, "title"),
        expected(false, "")[96..].to_vec(),
        "{label}: the short last page"
    );
    assert_eq!(last["has_more"], false, "{label}");

    // The filter runs before the range; the search is case-insensitive.
    let filtered = record(
        seen,
        "filter",
        label,
        window(provider, "", "IMG", "mtime_desc", 20, 10, ""),
    );
    assert_eq!(
        field(&filtered, "title"),
        expected(false, "img")[20..30].to_vec(),
        "{label}: filtered page"
    );
    assert_eq!(
        filtered["total"],
        expected(false, "img").len() as u64,
        "{label}: the filtered total"
    );

    let nothing = record(
        seen,
        "filter_empty",
        label,
        window(provider, "", "no such photo", "mtime_asc", 0, 12, ""),
    );
    assert_eq!(
        (nothing["status"].as_str(), nothing["total"].as_u64()),
        (Some("ok"), Some(0)),
        "{label}: an empty result"
    );

    let beyond = record(
        seen,
        "beyond_end",
        label,
        window(provider, "", "", "mtime_desc", 500, 12, ""),
    );
    assert_eq!(
        (
            beyond["status"].as_str(),
            beyond["items"].as_array().map(Vec::len)
        ),
        (Some("ok"), Some(0)),
        "{label}: past the end"
    );

    let full = record(
        seen,
        "limit_64",
        label,
        window(provider, "", "", "mtime_desc", 0, 64, ""),
    );
    assert_eq!(
        full["items"].as_array().map(Vec::len),
        Some(64),
        "{label}: one response carries at most 64"
    );

    // The bare request object is accepted where no client wraps the parameter.
    let bare = format!(
        r#"{{"query":{},"start":0,"limit":3,"snapshot":""}}"#,
        query("", "", "mtime_desc")
    );
    let bare = record(
        seen,
        "bare_body",
        label,
        json(post(provider, WINDOW, &bare).expect("bare body")),
    );
    assert_eq!(
        field(&bare, "title"),
        expected(false, "")[..3].to_vec(),
        "{label}: the bare request"
    );

    // Refusals are named business values without items.
    for (key, dir, sort, start, limit, status) in [
        ("limit_zero", "", "mtime_desc", 0, 0, "invalid_range"),
        ("limit_65", "", "mtime_desc", 0, 65, "invalid_range"),
        ("start_negative", "", "mtime_desc", -1, 12, "invalid_range"),
        (
            "start_too_far",
            "",
            "mtime_desc",
            10_000_001,
            12,
            "invalid_range",
        ),
        ("unknown_sort", "", "name", 0, 12, "invalid_range"),
        ("dir_escape", "..", "mtime_desc", 0, 12, "unauthorized"),
        (
            "dir_absolute",
            "C:/Windows",
            "mtime_desc",
            0,
            12,
            "unauthorized",
        ),
        ("dir_missing", "nope", "mtime_desc", 0, 12, "unauthorized"),
    ] {
        let value = record(
            seen,
            key,
            label,
            window(provider, dir, "", sort, start, limit, ""),
        );
        refused(&value, status, &format!("{label}: {key}"));
        assert_eq!(
            value["items"].as_array().map(Vec::is_empty),
            Some(true),
            "{label}: {key} carries no items"
        );
    }
    let ill_typed = format!(
        r#"{{"req":{{"query":{},"start":"x","limit":12,"snapshot":""}}}}"#,
        query("", "", "mtime_desc")
    );
    let ill_typed = record(
        seen,
        "ill_typed",
        label,
        json(post(provider, WINDOW, &ill_typed).expect("ill-typed")),
    );
    refused(&ill_typed, "invalid_range", label);
    assert_eq!(
        ill_typed["items"].as_array().map(Vec::is_empty),
        Some(true),
        "{label}: ill-typed carries no items"
    );

    // Neighbours walk the same ordered result. The ascending ids come from the
    // service; the expected adjacency comes from the independent order.
    let asc: Vec<String> = [0, 64]
        .into_iter()
        .flat_map(|start| field(&window(provider, "", "", "mtime_asc", start, 64, ""), "id"))
        .collect();
    assert_eq!(
        asc.len(),
        COUNT as usize,
        "{label}: the ascending ids cover the result"
    );
    let neighbors = |provider: &mut UiHttpProvider, search: &str, id: &str| {
        json(post(provider, NEIGHBORS, &neighbors_body(search, id)).expect("neighbors"))
    };
    for (key, at) in [
        ("neighbors_first", 0usize),
        ("neighbors_second", 1),
        ("neighbors_last", COUNT as usize - 1),
    ] {
        let value = record(seen, key, label, neighbors(provider, "", &asc[at]));
        assert_eq!(
            (
                value["status"].as_str(),
                value["position"].as_u64(),
                value["total"].as_u64()
            ),
            (Some("ok"), Some(at as u64), Some(COUNT as u64)),
            "{label}: {key}"
        );
        // An end of the order is spelled with an empty text, never a null: the
        // declared answer has no optional fields.
        assert_eq!(
            value["prev"].as_str(),
            Some(at.checked_sub(1).map_or("", |at| asc[at].as_str())),
            "{label}: {key} previous"
        );
        assert_eq!(
            value["next"].as_str(),
            Some(if at + 1 < asc.len() {
                asc[at + 1].as_str()
            } else {
                ""
            }),
            "{label}: {key} next"
        );
    }
    let unknown = record(
        seen,
        "neighbors_unknown",
        label,
        neighbors(provider, "", "deadbeef"),
    );
    refused(&unknown, "not_found", &format!("{label}: an unknown id"));
    assert_eq!(
        (
            unknown["prev"].as_str(),
            unknown["next"].as_str(),
            unknown["position"].as_u64()
        ),
        (Some(""), Some(""), Some(0)),
        "{label}: {unknown}"
    );
    // A Chinese-titled photo is listed but removed by the `img` filter.
    let removed_at = expected(true, "")
        .iter()
        .position(|title| *title == title_of(10))
        .expect("the fixture has a Chinese title");
    let removed = record(
        seen,
        "neighbors_filtered_out",
        label,
        neighbors(provider, "img", &asc[removed_at]),
    );
    assert_eq!(
        (removed["status"].as_str(), removed["total"].as_u64()),
        (Some("not_found"), Some(expected(true, "img").len() as u64)),
        "{label}: listed but removed by the filter: {removed}"
    );

    // A body that is not JSON is a transport error in both adapters, never a window.
    let failure =
        post(provider, WINDOW, "not json").expect_err("a malformed body must not be a window");
    let reason = match failure {
        HttpFailure::Rejected(reason) | HttpFailure::Request(reason) => reason,
    };
    assert!(reason.contains("400"), "{label}: {reason}");
}

#[test]
fn both_adapters_answer_the_same_ordered_windows() {
    let _serial = lock();
    let lanes = lanes();

    // merged: in-process, zero loopback requests.
    let seen = {
        let mut provider = merged_provider(APP);
        let mut seen = BTreeMap::new();
        assert_contract(&mut provider, "merged", &mut seen);
        let witness = provider.topology_witness();
        assert!(
            witness.in_process_requests > 0 && witness.loopback_requests == 0,
            "merged stays in-process: {witness:?}"
        );
        seen
    };

    // split: real loopback TCP to the proxy's photo arm, the same bytes back.
    {
        let _split = SplitBase::set(format!("{}/apps/{APP}", lanes.base));
        let mut provider = UiHttpProvider::new();
        let mut split_seen = BTreeMap::new();
        assert_contract(&mut provider, "split", &mut split_seen);
        let witness = provider.topology_witness();
        assert!(
            witness.loopback_requests > 0 && witness.in_process_requests == 0,
            "split really goes over loopback: {witness:?}"
        );
        assert_eq!(
            split_seen.len(),
            seen.len(),
            "both adapters answered every request"
        );
    }

    // One listing served every read of each adapter.
    let loopback = lanes
        .proxy
        .photo_query_stats(APP)
        .expect("the proxy registered the photos");
    assert_eq!(
        loopback.listings_built, 1,
        "the loopback adapter listed once: {loopback:?}"
    );
    let in_process =
        checked_photo_query_stats(APP).expect("the checked session registered the photos");
    assert_eq!(
        in_process.listings_built, 1,
        "the in-process adapter listed once: {in_process:?}"
    );
}

#[test]
fn snapshots_bind_registration_query_and_version_in_both_adapters() {
    let _serial = lock();
    let lanes = lanes();
    for (round, label) in ["merged", "split"].into_iter().enumerate() {
        let _split =
            (label == "split").then(|| SplitBase::set(format!("{}/apps/{APP}", lanes.base)));
        let mut provider = if label == "merged" {
            merged_provider(APP)
        } else {
            UiHttpProvider::new()
        };

        // A read without a snapshot adopts the current version.
        let first = window(&mut provider, "", "", "mtime_desc", 0, 12, "");
        let snapshot = first["snapshot"].as_str().expect("a snapshot").to_string();

        // The same generation reads on with the adopted snapshot.
        let same = window(&mut provider, "", "", "mtime_desc", 12, 12, &snapshot);
        assert_eq!(
            (same["status"].as_str(), same["snapshot"].as_str()),
            (Some("ok"), Some(snapshot.as_str())),
            "{label}: the adopted snapshot reads on"
        );

        // Another query, another sort, a malformed token, an oversized token.
        for (search, sort, token) in [
            ("img", "mtime_desc", snapshot.clone()),
            ("", "mtime_asc", snapshot.clone()),
            ("", "mtime_desc", "v1.not-a-snapshot".to_string()),
            ("", "mtime_desc", "x".repeat(129)),
        ] {
            let value = window(&mut provider, "", search, sort, 0, 12, &token);
            refused(
                &value,
                "stale_snapshot",
                &format!("{label}: `{search}` `{sort}`"),
            );
            assert_eq!(
                value["items"].as_array().map(Vec::is_empty),
                Some(true),
                "{label}: a retired snapshot carries no items"
            );
        }

        // A snapshot never crosses registrations, even on the same root.
        let mut other = if label == "merged" {
            merged_provider(OTHER_APP)
        } else {
            std::env::set_var(
                CHECKED_BACK_SPLIT_ENV,
                format!("{}/apps/{OTHER_APP}", lanes.base),
            );
            UiHttpProvider::new()
        };
        let foreign = window(&mut other, "", "", "mtime_desc", 0, 12, &snapshot);
        refused(
            &foreign,
            "stale_snapshot",
            &format!("{label}: another registration"),
        );
        let own = window(&mut other, "", "", "mtime_desc", 0, 12, "");
        assert_ne!(
            own["snapshot"].as_str(),
            Some(snapshot.as_str()),
            "{label}: each registration issues its own snapshots"
        );
        drop(other);
        if label == "split" {
            std::env::set_var(CHECKED_BACK_SPLIT_ENV, format!("{}/apps/{APP}", lanes.base));
            provider = UiHttpProvider::new();
        }

        // A changed directory retires the snapshot; a read without one adopts the
        // new version. Each round adds one more photo: rewriting a file in place
        // does not change the directory, so each round needs a new entry.
        let through = COUNT + round as i64 + 1;
        lanes.fixture.add(through);
        lanes.fixture.settle();
        let retired = window(&mut provider, "", "", "mtime_desc", 0, 12, &snapshot);
        refused(
            &retired,
            "stale_snapshot",
            &format!("{label}: after the directory changed"),
        );
        let fresh = window(&mut provider, "", "", "mtime_desc", 0, 12, "");
        assert_eq!(
            (fresh["status"].as_str(), fresh["total"].as_u64()),
            (Some("ok"), Some(through as u64)),
            "{label}: the new version"
        );
        assert_ne!(
            fresh["snapshot"].as_str(),
            Some(snapshot.as_str()),
            "{label}: a new snapshot"
        );
        let again = window(&mut provider, "", "", "mtime_asc", 50, 12, "");
        assert_eq!(
            again["total"], through,
            "{label}: the new version is served on"
        );

        let stats = if label == "merged" {
            checked_photo_query_stats(APP).expect("registered")
        } else {
            lanes.proxy.photo_query_stats(APP).expect("registered")
        };
        assert_eq!(
            stats.listings_built, 2,
            "{label}: one listing per dataset version: {stats:?}"
        );
    }
}
