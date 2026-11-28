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

#[path = "support/ui980.rs"]
mod ui980;

use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::packages::PackageModuleInput;
use auto_ui_runtime::ui::ace_node_desktop::{NodeDesktopBridge, ScriptStep, StepOutcome};
use auto_ui_runtime::ui::ace_state_bridge::{AceStateValue, CHECKED_BACK_SPLIT_ENV};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const GALLERY: &str = "examples/ui/029-photo-gallery";
const COUNT: usize = 70;
/// The fixture's subdirectory and the search text of the filter step.
const SUBDIR: &str = "sub";
const NEEDLE: &str = "旅行";
const BASE_MTIME: u64 = 1_790_000_000;

static SERIAL: Mutex<()> = Mutex::new(());

/// Progress markers go to a file: the stock runner swallows stderr until the end.
fn mark(note: &str) {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!("p1135-runtime-{}.log", std::process::id()));
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(
            file,
            "{:?} {note}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
        );
    }
}

fn repo(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(name)
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// A stretch of the real page between two lines, inclusive of neither.
fn between<'a>(source: &'a str, first: &str, last: &str) -> &'a str {
    let a = source
        .find(first)
        .unwrap_or_else(|| panic!("anchor {first:?}"));
    let b = source[a + first.len()..]
        .find(last)
        .unwrap_or_else(|| panic!("anchor {last:?}"))
        + first.len()
        + a;
    &source[a..b]
}

/// The consumer page: the real declarations, model and windowed handlers of the
/// gallery page, behind four buttons. Nothing of the windowed logic is retyped.
fn page(ids: &[(&str, &str)]) -> String {
    let app = read(&repo(GALLERY).join("src/front/app.at"));
    // The real declarations plus the five messages the buttons below send.
    let messages = between(&app, "    msg {", "    bind {").replacen(
        "    msg {",
        "    msg {\n        Go, Far, First, Last, Pick, Newest, Oldest, Refresh, Find, All, Sub, Late, Lower,",
        1,
    );
    let model = between(&app, "    model {", "    design {");
    let handlers = between(
        &app,
        "        // PLAN-1135: the windowed path.",
        "        .ToggleDark -> {",
    );
    let helpers = between(
        &app,
        "/// PLAN-1135: the service's sort key",
        "fn photo_gallery_sort_rows(",
    );
    // Handler bodies sit on their own lines: the AGE grammar has no one-line block.
    let picks = ids
        .iter()
        .map(|(button, id)| {
            format!(
                "        .{button} -> {{\n            .win_want_id = \"{id}\"\n            .win_after = \"open\"\n            .GalWinItem()\n        }}\n"
            )
        })
        .collect::<String>();
    format!(
        r#"use auto.json
use gallery_store: GalleryStore
use back.api: photo_window, photo_neighbors
{helpers}
widget App {{
{messages}
{model}
    view {{
        col {{
            text .status_label {{ }}
            text .cur_title {{ }}
            button "go" {{ onclick: .Go }}
            button "far" {{ onclick: .Far }}
            button "first" {{ onclick: .First }}
            button "last" {{ onclick: .Last }}
            button "pick" {{ onclick: .Pick }}
            button "newest" {{ onclick: .Newest }}
            button "oldest" {{ onclick: .Oldest }}
            button "refresh" {{ onclick: .Refresh }}
            button "find" {{ onclick: .Find }}
            button "all" {{ onclick: .All }}
            button "sub" {{ onclick: .Sub }}
            button "late" {{ onclick: .Late }}
            button "lower" {{ onclick: .Lower }}
        }}
    }}
    on {{
        .Init -> {{
            store.Init()
            .win = .store.windowed
            .win_view = .win
        }}
        .Go -> {{
            .GalWinQuery("")
        }}
        // The viewport asks for a range of the current page.
        .Far -> {{
            .vr_start = 40
            .vr_end = 52
            store.Range(40, 52)
            .GalWindow()
        }}
        .First -> {{
            store.At(0)
        }}
        .Last -> {{
            store.At(.store.items_count - 1)
        }}
{picks}        // What the page does when its directory changed (the windowed branch of
        // its changed-query path).
        .Refresh -> {{
            .GalWinRefresh()
        }}
        // The changed-query path with a search text (the real page publishes
        // the query from its toolbar).
        .Find -> {{
            .qf_text = "旅行"
            .GalWinQuery("")
        }}
        .All -> {{
            .qf_text = ""
            .GalWinQuery("")
        }}
        // Another directory: the real page rescans for the folder tree, then
        // the same changed-query path asks for the new directory's first range.
        .Sub -> {{
            .GalWinQuery("sub")
        }}
        .ReloadDir -> {{
            .dirs = []
        }}
        // An answer to the page's first request, delivered long after it.
        .Late -> {{
            store.Adopt(1, "{{\"status\":\"ok\",\"start\":0,\"items\":[],\"total\":999,\"has_more\":false,\"snapshot\":\"vlate\"}}")
        }}
        // A range further down than the loaded window holds.
        .Lower -> {{
            .vr_start = 60
            .vr_end = 72
            store.Range(60, 72)
            .GalWindow()
        }}
        // An answer to the page's first request, delivered long after it.
        .Late -> {{
            store.Adopt(1, "{{\"status\":\"ok\",\"start\":0,\"items\":[],\"total\":999,\"has_more\":false,\"snapshot\":\"vlate\"}}")
        }}
{handlers}    }}
}}
"#
    )
}

fn project(ids: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "p1135-gallery-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let gallery = repo(GALLERY);
    std::fs::create_dir_all(root.join("src/front")).unwrap();
    std::fs::create_dir_all(root.join("src/back")).unwrap();
    std::fs::write(
        root.join("pac.at"),
        "name: \"p1135-gallery\"\nversion: \"0.1.0\"\nscene: \"ui\"\napi: \"rust\"\n",
    )
    .unwrap();
    std::fs::copy(
        gallery.join("src/back/api.at"),
        root.join("src/back/api.at"),
    )
    .unwrap();
    for name in ["gallery_store.at", "gallery_types.at"] {
        std::fs::copy(
            gallery.join("src/front").join(name),
            root.join("src/front").join(name),
        )
        .unwrap();
    }
    std::fs::write(root.join("src/front/app.at"), page(ids)).unwrap();
    root
}

const PNG_1PX: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

fn name_of(index: usize) -> String {
    // Same mtime for indices congruent modulo 37: deliberate ties.
    if index % 7 == 0 {
        format!("旅行_{index:03}.png")
    } else {
        format!("img_{index:03}.png")
    }
}

fn mtime_of(index: usize) -> u64 {
    BASE_MTIME + (index % 37) as u64
}

fn write_photo(path: &Path, mtime: u64) {
    std::fs::write(path, PNG_1PX).unwrap();
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_times(
        std::fs::FileTimes::new()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(mtime)),
    )
    .unwrap();
}

fn fixture(count: usize) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "p1135-gallery-photos-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).unwrap();
    for index in 1..=count {
        write_photo(&root.join(name_of(index)), mtime_of(index));
    }
    // A subdirectory of its own: three photos, two of them with one date.
    std::fs::create_dir_all(root.join(SUBDIR)).unwrap();
    for (index, mtime) in [(1, 5), (2, 5), (3, 9)] {
        write_photo(
            &root.join(SUBDIR).join(name_of(index + 200)),
            BASE_MTIME + mtime,
        );
    }
    root
}

/// NTFS updates a directory's modification time a little after a child is added.
fn settle(dir: &Path) {
    let modified = || {
        std::fs::metadata(dir)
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

/// The service's tie-break, spelled the same way: runs of digits compare as
/// numbers, the rest as lower-case text ("img_295" before "img_1146").
fn natural_key(name: &str) -> Vec<(bool, u128, String)> {
    let mut parts: Vec<(bool, u128, String)> = Vec::new();
    let mut number = String::new();
    let mut text = String::new();
    for ch in name.chars() {
        if ch.is_ascii_digit() {
            if !text.is_empty() {
                parts.push((false, 0, text.to_lowercase()));
                text.clear();
            }
            number.push(ch);
        } else {
            if !number.is_empty() {
                parts.push((true, number.parse().unwrap_or(u128::MAX), String::new()));
                number.clear();
            }
            text.push(ch);
        }
    }
    if !number.is_empty() {
        parts.push((true, number.parse().unwrap_or(u128::MAX), String::new()));
    }
    if !text.is_empty() {
        parts.push((false, 0, text.to_lowercase()));
    }
    parts
}

/// Expected order, computed here: mtime descending, then the names in the
/// service's natural order.
fn expected_titles(extra: bool, count: usize) -> Vec<String> {
    let mut rows: Vec<(u64, String)> = (1..=count)
        .map(|index| (mtime_of(index), name_of(index)))
        .collect();
    if extra {
        rows.push((BASE_MTIME + 500, "zzz_added.png".to_string()));
    }
    rows.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| natural_key(&a.1).cmp(&natural_key(&b.1)))
    });
    rows.into_iter()
        .map(|(_, name)| name.trim_end_matches(".png").to_string())
        .collect()
}

/// The service's token id of a photo: the hash of its path inside the root.
fn photo_id(title: &str) -> String {
    blake3::hash(format!("{title}.png").as_bytes())
        .to_hex()
        .to_string()
}

struct Topology {
    proxy: Option<auto_ui_runtime::back_proxy::RunningProxy>,
    split_before: Option<String>,
}

impl Drop for Topology {
    fn drop(&mut self) {
        match &self.split_before {
            Some(value) => std::env::set_var(CHECKED_BACK_SPLIT_ENV, value),
            None => std::env::remove_var(CHECKED_BACK_SPLIT_ENV),
        }
    }
}

fn topology(kind: &str, photos: &str, api: &Path) -> Topology {
    match kind {
        "merged" => {
            std::env::remove_var(CHECKED_BACK_SPLIT_ENV);
            auto_ui_runtime::back_proxy::register_checked_photos(
                "checked-desktop",
                Some(photos.to_string()),
                "",
            );
            Topology {
                proxy: None,
                split_before: None,
            }
        }
        _ => {
            let proxy =
                auto_ui_runtime::back_proxy::start(auto_ui_runtime::back_proxy::BackProxyConfig {
                    port: std::net::TcpListener::bind("127.0.0.1:0")
                        .unwrap()
                        .local_addr()
                        .unwrap()
                        .port(),
                    lazy_sessions: false,
                    sessions: vec![auto_ui_runtime::back_proxy::SessionSpec {
                        app_id: "checked-desktop".into(),
                        back_entry: api.to_path_buf(),
                    }],
                    native_photos: vec![auto_ui_runtime::back_proxy::NativePhotoApp {
                        app_id: "checked-desktop".into(),
                        photo_root: Some(photos.to_string()),
                    }],
                    ..Default::default()
                })
                .expect("the back proxy starts");
            let base = format!("http://127.0.0.1:{}/apps/checked-desktop", proxy.port);
            let split_before = std::env::var(CHECKED_BACK_SPLIT_ENV).ok();
            std::env::set_var(CHECKED_BACK_SPLIT_ENV, &base);
            Topology {
                proxy: Some(proxy),
                split_before,
            }
        }
    }
}

struct Page {
    bridge: NodeDesktopBridge,
    targets: Vec<(String, usize)>,
    /// Ticks stepped so far; a script step fires on the tick it is installed at.
    ticks: usize,
}

impl Page {
    fn open(project: &Path) -> Page {
        ui980::require_prepared();
        mark("loading the page");
        let mut bridge =
            NodeDesktopBridge::load_app(&project.join("src/front/app.at"), 1, &|source| {
                source.to_string()
            })
            .unwrap_or_else(|error| panic!("the gallery page must load: {error}"));
        mark("page loaded");
        bridge.open().expect("open");
        mark("bridge open");
        let actions = bridge.evidence()["sessions"]
            .as_array()
            .expect("sessions")
            .last()
            .expect("a session")["package_actions"][0]
            .as_array()
            .expect("the page's actions")
            .clone();
        let targets = actions
            .iter()
            .map(|action| {
                (
                    action["message"].as_str().expect("message").to_owned(),
                    action["target"].as_u64().expect("target") as usize,
                )
            })
            .collect();
        Page {
            bridge,
            targets,
            ticks: 0,
        }
    }

    fn step(&mut self, button: &str) -> StepOutcome {
        self.ticks += 1;
        let outcome = self.bridge.step();
        if let StepOutcome::DispatchRefused(error) | StepOutcome::LaneError(error) = &outcome {
            panic!("{button}: {error}");
        }
        outcome
    }

    /// Press a button and run until what it started has settled: its event is
    /// dispatched, no request is waiting, and the page stops dispatching.
    fn click(&mut self, button: &str) {
        mark(&format!("click {button}"));
        let target = self
            .targets
            .iter()
            .find(|(name, _)| name == button)
            .unwrap_or_else(|| {
                panic!(
                    "a reachable button {button}; have {:?}",
                    self.targets
                        .iter()
                        .map(|(name, _)| name.as_str())
                        .collect::<Vec<_>>()
                )
            })
            .1;
        let tick = self.ticks + 1;
        self.bridge.install_script(vec![(
            tick,
            ScriptStep::Click {
                instance: 0,
                target,
            },
        )]);
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut idle = 0;
        while Instant::now() < deadline {
            match self.step(button) {
                StepOutcome::Dispatched { .. } => idle = 0,
                _ => idle += 1,
            }
            // The click itself lands on its tick; what it sent runs after it.
            if self.ticks > tick && !self.bridge.package_http_in_flight() && idle >= 40 {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        mark(&format!("{button} did not settle"));
        panic!(
            "{button} did not settle; events: {:?}",
            self.bridge.package_event_log()
        );
    }

    fn text(&self, name: &str) -> String {
        self.bridge
            .states(0)
            .expect("instance 0 live")
            .into_iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| match value {
                AceStateValue::Str(text) => text,
                other => panic!("{name} is not text: {other:?}"),
            })
            .unwrap_or_else(|| panic!("field {name} present"))
    }

    fn number(&self, name: &str) -> i64 {
        self.bridge
            .states(0)
            .expect("instance 0 live")
            .into_iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| match value {
                AceStateValue::Int(value) => value as i64,
                other => panic!("{name} is not int: {other:?}"),
            })
            .unwrap_or_else(|| panic!("field {name} present"))
    }
}

/// A mounted page over the fixture, with its first window loaded and the
/// version that generation adopted.
struct Walk {
    page: Page,
    // Kept for the walk: its drop stops the loopback proxy of the split lane.
    topology: Topology,
    photos: PathBuf,
    project: PathBuf,
    expected: Vec<String>,
    renewed: Vec<String>,
    snapshot: String,
    started: Instant,
}

fn open(kind: &str, count: usize) -> Walk {
    let photos = fixture(count);
    settle(&photos);
    let expected = expected_titles(false, count);
    // A photo outside the first window (its position is 37 in the order), and
    // the two ends of the order, where one neighbour is missing.
    let renewed = expected_titles(true, count);
    let project = project(&[
        ("Pick", &photo_id(expected[37].as_str())),
        ("Newest", &photo_id(renewed[0].as_str())),
        (
            "Oldest",
            &photo_id(renewed.last().expect("the oldest photo")),
        ),
    ]);
    let topology = topology(
        kind,
        &photos.to_string_lossy(),
        &project.join("src/back/api.at"),
    );
    let started = Instant::now();
    let mut page = Page::open(&project);
    eprintln!("[P1135-RT] {kind}: loaded in {:?}", started.elapsed());

    // The first answer of a generation: the page asks for its top only (the
    // grid's length is unknown until now), so the window is that plus the margin.
    page.click("Go");
    assert_eq!(
        page.text("st_status"),
        "ready",
        "{kind}: {:?}",
        page.bridge.package_event_log()
    );
    assert_eq!(
        (page.number("st_items_count"), page.number("st_offset")),
        (7, 0),
        "{kind}: the top of the page plus the margin, not the page"
    );
    assert_eq!(page.number("st_total"), count as i64);
    assert_eq!(page.number("st_page_len"), 50);
    let snapshot = page.text("st_snapshot");
    assert!(snapshot.starts_with('v'), "{kind}: {snapshot}");
    Walk {
        page,
        topology,
        photos,
        project,
        expected,
        renewed,
        snapshot,
        started,
    }
}

impl Drop for Walk {
    fn drop(&mut self) {
        eprintln!("[P1135-RT] done in {:?}", self.started.elapsed());
        let _ = std::fs::remove_dir_all(&self.photos);
        let _ = std::fs::remove_dir_all(&self.project);
    }
}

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
    let mut walk = open(kind, count);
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
}

/// What makes the page read again under one lane: the directory changed, a
/// search text came and went, another directory was opened.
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
    let mut walk = open(kind, count);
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

    // The directory changed under the same query: the page reads the range it
    // shows again, and the answer carries the new version.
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
        (end - 54, 54),
        "{kind}: the range the viewport shows, read to the new end of the page"
    );
    page.click("First");
    assert_eq!(
        page.text("st_found_title"),
        renewed[54].as_str(),
        "{kind}: the new order, one item later than before"
    );
    page.click("Last");
    assert_eq!(
        page.text("st_found_title"),
        renewed[(end - 1) as usize].as_str()
    );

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

/// The same walk over a large directory: `P1135_SCALE=<count>` names the count
/// (the acceptance sizes are 1000 and 10000). Not part of the daily set.
#[test]
#[ignore = "scale run: set P1135_SCALE to the photo count"]
fn plan1135_gallery_page_holds_at_scale() {
    let count: usize = std::env::var("P1135_SCALE")
        .expect("P1135_SCALE")
        .parse()
        .expect("a photo count");
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    for kind in ["merged", "split"] {
        walk_windows(kind, count);
        walk_changes(kind, count);
    }
}
