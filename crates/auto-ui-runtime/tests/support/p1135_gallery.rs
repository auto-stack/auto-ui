//! PLAN-1135: the gallery page under test, shared by the runtime walks.
//!
//! 029's whole page does not load on the checked lanes yet (KNOWN-DEBT
//! D-1135-11 / D-1135-12), so the page under test splices the real page's
//! message declarations, model and windowed handlers behind buttons, with
//! 029's real `api.at`, `gallery_store.at` and `gallery_types.at`, loaded by the
//! product package loader; the generated client asks the real photo query
//! service over real HTTP.
//!
//! Two topologies: `merged` (the in-process checked session) and `split` (the
//! real loopback of the checked back proxy). Both share process-wide state
//! (the environment and the bridge): run with `--test-threads 1`.
#![allow(dead_code)]

use auto_ui_runtime::ui::ace_node_desktop::{NodeDesktopBridge, ScriptStep, StepOutcome};
use auto_ui_runtime::ui::ace_state_bridge::{AceStateValue, CHECKED_BACK_SPLIT_ENV, request_gate};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const GALLERY: &str = "examples/ui/029-photo-gallery";
pub const COUNT: usize = 70;
/// The fixture's subdirectory and the search text of the filter step.
pub const SUBDIR: &str = "sub";
/// An answer to the page's very first request, long after it: adopting it
/// would show a total of 999.
pub const LATE_ANSWER: &str = r#""{\"status\":\"ok\",\"start\":0,\"items\":[],\"total\":999,\"has_more\":false,\"snapshot\":\"vlate\"}""#;
pub const NEEDLE: &str = "旅行";
pub const BASE_MTIME: u64 = 1_790_000_000;

pub static SERIAL: Mutex<()> = Mutex::new(());

/// Progress markers go to a file: the stock runner swallows stderr until the end.
pub fn mark(note: &str) {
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

pub fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace(char::from(92), "/")
}

pub fn repo(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(name)
}

pub fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// A stretch of the real page between two lines, inclusive of neither.
pub fn between<'a>(source: &'a str, first: &str, last: &str) -> &'a str {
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

/// The test page's own buttons: what each one does on the real page, in one
/// arm each. (`First`, `Last` and the id buttons are written by `page`.)
pub fn scaffold(name: &str) -> Option<&'static str> {
    Some(match name {
        "Go" => "        .Go -> {\n            .GalWinQuery(\"\")\n        }\n",
        // The grid asks for a range of the current page.
        "Far" => {
            "        .Far -> {\n            .vr_start = 40\n            .vr_end = 52\n            store.Range(40, 52)
            .win_busy = true\n            .GalWinPublish()\n        }\n"
        }
        // What the page does when its directory changed.
        "Refresh" => "        .Refresh -> {\n            .GalWinRefresh()\n        }\n",
        // The changed-query path with a search text.
        "Find" => {
            "        .Find -> {\n            .qf_text = \"旅行\"\n            .GalWinQuery(\"\")\n        }\n"
        }
        "All" => {
            "        .All -> {\n            .qf_text = \"\"\n            .GalWinQuery(\"\")\n        }\n"
        }
        // Another directory: the real page rescans for the folder tree first.
        "Sub" => "        .Sub -> {\n            .GalWinQuery(\"sub\")\n        }\n",
        "ReloadDir" => "        .ReloadDir -> {\n            .dirs = []\n        }\n",
        // An answer to the page's first request, delivered long after it.
        "Late" => "        .Late -> {\n            store.Adopt(1, LATE)\n        }\n",
        // The top of the page again: apart from a window further down.
        "Top" => {
            "        .Top -> {
            .vr_start = 0
            .vr_end = 12
            store.Range(0, 12)
            .win_busy = true
            .GalWinPublish()
        }
"
        }
        // A range further down than the loaded window holds.
        "Lower" => {
            "        .Lower -> {\n            .vr_start = 60\n            .vr_end = 72\n            store.Range(60, 72)
            .win_busy = true\n            .GalWinPublish()\n        }\n"
        }
        _ => return None,
    })
}

/// `(name, text)` for every handler arm of a block: an arm starts at a line of
/// eight spaces and a dot (with the comment lines above it) and ends where its
/// braces close.
pub fn arms(block: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut pending = String::new();
    let mut depth = 0usize;
    for line in block.lines() {
        if line.starts_with("        .") && depth == 0 {
            let name: String = line.trim_start()[1..]
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                .collect();
            out.push((name, format!("{pending}")));
            pending.clear();
        }
        if out.is_empty() {
            if line.trim_start().starts_with("//") {
                pending.push_str(line);
                pending.push('\n');
            }
            continue;
        }
        depth += line.matches('{').count();
        depth = depth.saturating_sub(line.matches('}').count());
        out.last_mut().unwrap().1.push_str(line);
        out.last_mut().unwrap().1.push('\n');
    }
    out
}

/// The handlers of this page an arm calls: every `.Name(`.
pub fn calls(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    for at in 0..chars.len() {
        if chars[at] != '.'
            || chars
                .get(at + 1)
                .is_none_or(|next| !next.is_ascii_uppercase())
        {
            continue;
        }
        let mut end = at + 1;
        while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_') {
            end += 1;
        }
        if chars.get(end) == Some(&'(') {
            found.push(chars[at + 1..end].iter().collect());
        }
    }
    found
}

/// The real handlers the page needs: those named and, as a called handler is
/// inlined into its caller, every handler they call, directly or not. The real
/// page's order is kept.
pub fn reachable(arms: &[(String, String)], roots: &[String]) -> Vec<(String, String)> {
    let mut keep: Vec<String> = Vec::new();
    let mut queue: Vec<String> = roots.to_vec();
    while let Some(next) = queue.pop() {
        if keep.contains(&next) {
            continue;
        }
        let Some((_, text)) = arms.iter().find(|(name, _)| *name == next) else {
            continue;
        };
        queue.extend(calls(text));
        keep.push(next);
    }
    arms.iter()
        .filter(|(name, _)| keep.contains(name))
        .cloned()
        .collect()
}

/// The consumer page: the real declarations, model and the windowed handlers
/// each walk needs of the gallery page, behind buttons. Nothing of the
/// windowed logic is retyped.
/// What the page under test carries.
#[derive(Default)]
pub struct Options {
    /// Buttons that open the photo of the given id (the viewer path).
    pub ids: Vec<(&'static str, String)>,
    /// Other buttons (see `scaffold`).
    pub extra: Vec<&'static str>,
    /// The logical length of the page when the real CollectionView is mounted
    /// on the real data source (as inside AssetBrowser: its items are the data
    /// source's, in the shape the grid takes, and its requests go to the
    /// page's own `GalRange`).
    pub grid: Option<usize>,
    /// Buttons that look a photo up by its id (`store.Index`), as the page's
    /// selection and favorites paths do.
    pub index: Vec<(&'static str, String)>,
    /// Windows of the page to read, each behind a button (`W<start>_<end>`),
    /// for a trajectory that walks the whole page.
    pub windows: Vec<(i32, i32)>,
}

/// The consumer page: the real declarations, model and the windowed handlers
/// each walk needs of the gallery page, behind buttons. Nothing of the
/// windowed logic is retyped.
///
/// The real handlers mounted are those the buttons reach: every handler that
/// inlines the request-and-adopt path costs the checked lane a separate pass
/// of its verifier, so a walk pays only for its own.
pub fn page(options: &Options) -> String {
    let app = read(&repo(GALLERY).join("src/front/app.at"));
    // (`ReloadDir` is the real page's own message.)
    let mut declared =
        String::from("        Go, Far, First, Last, Refresh, Find, All, Sub, Late, Lower, Top,");
    for (button, _) in &options.ids {
        declared.push_str(&format!(" {button},"));
    }
    for (button, _) in &options.index {
        declared.push_str(&format!(" {button},"));
    }
    for (start, end) in &options.windows {
        declared.push_str(&format!(" {},", window_button(*start, *end)));
    }
    let messages = between(&app, "    msg {", "    bind {").replacen(
        "    msg {",
        &format!("    msg {{\n{declared}"),
        1,
    );
    let model = between(&app, "    model {", "    design {");
    let real = arms(&between(
        &app,
        "        // PLAN-1135: the windowed path.",
        "        .ToggleDark -> {",
    ));
    let helpers = between(
        &app,
        "/// PLAN-1135: the service's sort key",
        "fn photo_gallery_sort_rows(",
    );

    // The grid on the real data source: the one piece of glue the real page
    // leaves to AssetBrowser (its records are the grid's items).
    let (imports, glue, mount) = match options.grid {
        Some(length) => (
            format!(
                "use collection_view.collection_schema: CollectionItem, CollectionCell, CollectionAction\nuse gallery_types: GalleryItem\nuse collection_view_util: cv_item_style\n"
            ),
            r#"fn grid_rows(source List<GalleryItem>) List<CollectionItem> {
    var out List<CollectionItem> = []
    var i int = 0
    while i < source.len() {
        // A fresh list per item: handing a list over moves it.
        var cells List<CollectionCell> = []
        var actions List<CollectionAction> = []
        let item = source[i]
        out.push(CollectionItem {id: item.id, itemRevision: item.sort_key.str(), label: item.title, kind: "image", icon: "", thumbnailUri: item.thumb, thumbnailState: "ready", cells: cells, actions: actions, defaultActionId: "", disabled: false})
        i = i + 1
    }
    return out
}
"#,
            format!(
                "            CollectionView (items: grid_rows(.store.items), itemCount: {length}, itemOffset: .store.offset, onrangeRequested: .GalRange($event)) {{}}\n"
            ),
        ),
        None => (String::new(), "", String::new()),
    };
    let package = match options.grid {
        Some(_) => format!(
            "    use {{ package: collection_view from \"{}\" }}\n",
            slashes(&repo(GALLERY).join("../../../packages/collection-view"))
        ),
        None => String::new(),
    };

    let mut buttons = String::new();
    let mut own = String::new();
    // Every page reads the lane and the first window like the real one does.
    own.push_str(
        "        .Init -> {\n            store.Init()\n            .win = .store.windowed\n            .win_view = .win\n        }\n",
    );
    own.push_str("        .First -> {\n            store.At(0)\n        }\n");
    own.push_str("        .Last -> {\n            store.At(.store.items_count - 1)\n        }\n");
    for name in ["first", "last"] {
        buttons.push_str(&format!(
            "            button \"{name}\" {{ onclick: .{} }}\n",
            {
                let mut chars = name.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                }
            }
        ));
    }
    for name in &options.extra {
        let Some(arm) = scaffold(name) else {
            panic!("no test button named {name}")
        };
        if *name != "ReloadDir" {
            buttons.push_str(&format!(
                "            button \"{}\" {{ onclick: .{name} }}\n",
                name.to_lowercase()
            ));
        }
        own.push_str(arm);
    }
    for (button, id) in &options.ids {
        buttons.push_str(&format!(
            "            button \"{button}\" {{ onclick: .{button} }}\n"
        ));
        own.push_str(&format!(
            "        .{button} -> {{\n            .win_want_id = \"{id}\"\n            .win_after = \"open\"\n            .GalWinItem()\n        }}\n"
        ));
    }
    for (button, id) in &options.index {
        buttons.push_str(&format!(
            "            button \"{button}\" {{ onclick: .{button} }}
"
        ));
        own.push_str(&format!(
            "        .{button} -> {{
            store.Index(\"{id}\")
        }}
"
        ));
    }
    for (start, end) in &options.windows {
        let name = window_button(*start, *end);
        buttons.push_str(&format!(
            "            button \"{name}\" {{ onclick: .{name} }}
"
        ));
        own.push_str(&format!(
            "        .{name} -> {{
            .vr_start = {start}
            .vr_end = {end}
            store.Range({start}, {end})
            .win_busy = true
            .GalWinPublish()
        }}
"
        ));
    }
    own = own.replace("LATE", LATE_ANSWER);
    let own_arms = arms(&own);
    // The mounted grid reaches the page's range handler too.
    let mut roots: Vec<String> = own_arms.iter().flat_map(|(_, text)| calls(text)).collect();
    if options.grid.is_some() {
        roots.push("GalRange".to_owned());
    }
    // The page's timers reach the unanswered-request check and the sender.
    roots.push("WinCheck".to_owned());
    roots.push("WinSend".to_owned());
    roots.push("WinTake".to_owned());
    let real = reachable(&real, &roots);
    assert!(
        !real.is_empty(),
        "the page reaches no real handler: {own_arms:?}"
    );
    let real: String = real.iter().map(|(_, text)| text.as_str()).collect();
    let own: String = own_arms.iter().map(|(_, text)| text.as_str()).collect();

    format!(
        r#"use auto.json
use gallery_store: GalleryStore
use back.api: photo_window, photo_neighbors
{imports}{helpers}
{glue}widget App {{
{package}{messages}
{model}
    timer {{
        WinCheck (every_ms: 40, when: .win_busy)
        WinSend (every_ms: 20, when: .win_due)
        WinTake (every_ms: 20, when: .win_answer_ready)
    }}
    view {{
        col {{
            text .status_label {{ }}
            text .cur_title {{ }}
{buttons}{mount}        }}
    }}
    on {{
{own}{real}    }}
}}
"#
    )
}

/// The button that reads the window `[start, end)` of the page.
pub fn window_button(start: i32, end: i32) -> String {
    format!("W{start}_{end}")
}

pub fn project(options: &Options) -> PathBuf {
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
    // `P1135_STORE_FILE`: load a given data source unit in place of the real one
    // (for measurements against variants).
    if let Ok(variant) = std::env::var("P1135_STORE_FILE") {
        std::fs::copy(&variant, root.join("src/front/gallery_store.at")).unwrap();
    }
    std::fs::write(root.join("src/front/app.at"), page(options)).unwrap();
    root
}

pub const PNG_1PX: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

pub fn name_of(index: usize) -> String {
    // Same mtime for indices congruent modulo 37: deliberate ties.
    if index % 7 == 0 {
        format!("旅行_{index:03}.png")
    } else {
        format!("img_{index:03}.png")
    }
}

pub fn mtime_of(index: usize) -> u64 {
    BASE_MTIME + (index % 37) as u64
}

pub fn write_photo(path: &Path, mtime: u64) {
    std::fs::write(path, PNG_1PX).unwrap();
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_times(
        std::fs::FileTimes::new()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(mtime)),
    )
    .unwrap();
}

pub fn fixture(count: usize) -> PathBuf {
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
pub fn settle(dir: &Path) {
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
pub fn natural_key(name: &str) -> Vec<(bool, u128, String)> {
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
pub fn expected_titles(extra: bool, count: usize) -> Vec<String> {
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
pub fn photo_id(title: &str) -> String {
    blake3::hash(format!("{title}.png").as_bytes())
        .to_hex()
        .to_string()
}

pub struct Topology {
    proxy: Option<auto_ui_runtime::back_proxy::RunningProxy>,
    split_before: Option<String>,
}

impl Topology {
    /// PLAN-1156：该 app 的照片查询计数；合并车道没有代理，由调用方读进程内的服务。
    pub fn photo_query_stats(
        &self,
        app_id: &str,
    ) -> Option<auto_media_core::photo_service::QueryStats> {
        self.proxy.as_ref()?.photo_query_stats(app_id)
    }
}

impl Drop for Topology {
    fn drop(&mut self) {
        match &self.split_before {
            Some(value) => std::env::set_var(CHECKED_BACK_SPLIT_ENV, value),
            None => std::env::remove_var(CHECKED_BACK_SPLIT_ENV),
        }
    }
}

pub fn topology(kind: &str, photos: &str, api: &Path) -> Topology {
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

pub struct Page {
    pub bridge: NodeDesktopBridge,
    pub targets: Vec<(String, usize)>,
    /// Ticks stepped so far; a script step fires on the tick it is installed at.
    pub ticks: usize,
    /// Events that end with an error are expected: a step reports one instead
    /// of failing the test (a read the in-flight gate makes fail).
    pub tolerant: bool,
}

impl Page {
    pub fn open(project: &Path) -> Page {
        crate::ui980::require_prepared();
        mark("loading the page");
        let started = Instant::now();
        let mut bridge =
            NodeDesktopBridge::load_app(&project.join("src/front/app.at"), 1, &|source| {
                source.to_string()
            })
            .unwrap_or_else(|error| panic!("the gallery page must load: {error}"));
        eprintln!("[P1135-RT] page loaded in {:?}", started.elapsed());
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
            tolerant: false,
        }
    }

    pub fn step(&mut self, button: &str) -> StepOutcome {
        self.ticks += 1;
        let outcome = self.bridge.step();
        let failed = matches!(
            &outcome,
            StepOutcome::DispatchRefused(_) | StepOutcome::LaneError(_)
        );
        if failed && !self.tolerant {
            panic!("{button}: {outcome:?}");
        }
        outcome
    }

    /// Press a button and run only until the click was taken (for a click
    /// whose request is meant to stay in flight); `settle` waits afterwards.
    pub fn press(&mut self, button: &str) {
        let tick = self.ticks + 1;
        // The page arms the request in the click and sends it from its own
        // timer, so what tells that the request is out is the provider's gate.
        let before = request_gate::arrivals().len();
        self.bridge.install_script(vec![(
            tick,
            ScriptStep::Click {
                instance: 0,
                target: self.target(button),
            },
        )]);
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            self.step(button);
            if self.ticks > tick && request_gate::arrivals().len() > before {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!(
            "{button} started no request; arrivals {:?} events: {:?}",
            request_gate::arrivals(),
            self.bridge.package_event_log()
        );
    }

    /// Click a button and let its event commit, without waiting for a request:
    /// for a click whose intent is meant to wait for a request already in
    /// flight. The ledger entry of the click itself (its terminal set) is what
    /// tells the event committed.
    pub fn apply(&mut self, button: &str) {
        let tick = self.ticks + 1;
        let target = self.target(button);
        self.bridge.install_script(vec![(
            tick,
            ScriptStep::Click {
                instance: 0,
                target,
            },
        )]);
        let settled = |page: &Page| {
            page.bridge
                .package_event_log()
                .into_iter()
                .any(|(_, message, terminal)| message == button && terminal != "InFlight")
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            self.step(button);
            if settled(self) {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!(
            "{button} did not commit; events: {:?}",
            self.bridge.package_event_log()
        );
    }

    /// Step up to `ticks` times, with a pause each, while `condition` holds.
    /// For a page whose request is meant to stay in flight (`settle` waits for
    /// every request to finish).
    pub fn step_while(&mut self, mut condition: impl FnMut(&Self) -> bool, ticks: usize) {
        for _ in 0..ticks {
            if !condition(self) {
                return;
            }
            self.step("step_while");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Run until nothing is in flight and the page stopped dispatching.
    pub fn settle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut idle = 0;
        while Instant::now() < deadline {
            match self.step("settle") {
                StepOutcome::Dispatched { .. } => idle = 0,
                _ => idle += 1,
            }
            if !self.bridge.package_http_in_flight() && idle >= 40 {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!(
            "the page did not settle; events: {:?}",
            self.bridge.package_event_log()
        );
    }

    fn target(&self, button: &str) -> usize {
        *self
            .targets
            .iter()
            .find(|(name, _)| name == button)
            .map(|(_, target)| target)
            .unwrap_or_else(|| {
                panic!(
                    "a reachable button {button}; have {:?}",
                    self.targets
                        .iter()
                        .map(|(name, _)| name.as_str())
                        .collect::<Vec<_>>()
                )
            })
    }

    pub fn click(&mut self, button: &str) {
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

    pub fn text(&self, name: &str) -> String {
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

    pub fn number(&self, name: &str) -> i64 {
        match self.value(name) {
            AceStateValue::Int(value) => value as i64,
            other => panic!("{name} is not int: {other:?}"),
        }
    }

    pub fn flag(&self, name: &str) -> bool {
        match self.value(name) {
            AceStateValue::Bool(value) => value,
            other => panic!("{name} is not bool: {other:?}"),
        }
    }

    fn value(&self, name: &str) -> AceStateValue {
        self.bridge
            .states(0)
            .expect("instance 0 live")
            .into_iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value)
            .unwrap_or_else(|| panic!("field {name} present"))
    }
}

/// A mounted page over the fixture, with its first window loaded and the
/// version that generation adopted.
pub struct Walk {
    pub page: Page,
    // Kept for the walk: its drop stops the loopback proxy of the split lane.
    pub topology: Topology,
    pub photos: PathBuf,
    pub project: PathBuf,
    pub expected: Vec<String>,
    pub renewed: Vec<String>,
    pub snapshot: String,
    pub started: Instant,
}

/// `walk` names what the page must carry: `windows` (the first window, a
/// window further down, a photo outside it), `retired` (a refused version, a
/// late answer, a refresh) or `changes` (the ends of the order, a search text,
/// another directory).
pub fn open(kind: &str, count: usize, walk: &str) -> Walk {
    let expected = expected_titles(false, count);
    let renewed = expected_titles(true, count);
    let mut options = Options::default();
    match walk {
        "windows" => {
            options.ids = vec![("Pick", photo_id(&expected[37]))];
            options.index = vec![("Lookup", photo_id(&expected[37]))];
            options.extra = vec!["Go", "Far", "Top"];
        }
        "retired" => options.extra = vec!["Go", "Far", "Lower", "Late", "Refresh"],
        "changes" => {
            options.ids = vec![
                ("Newest", photo_id(&renewed[0])),
                (
                    "Oldest",
                    photo_id(renewed.last().expect("the oldest photo")),
                ),
            ];
            options.extra = vec!["Go", "Find", "All", "Sub", "ReloadDir"];
        }
        other => panic!("no walk named {other}"),
    }
    open_with(kind, count, &options)
}

/// The page of `options` over the fixture, with its first window loaded and
/// the version that generation adopted.
/// The page of `options` mounted over the fixture (loaded and opened), with
/// nothing pressed yet.
pub fn mount(kind: &str, count: usize, options: &Options) -> Walk {
    let photos = fixture(count);
    settle(&photos);
    let expected = expected_titles(false, count);
    let renewed = expected_titles(true, count);
    let project = project(options);
    let topology = topology(
        kind,
        &photos.to_string_lossy(),
        &project.join("src/back/api.at"),
    );
    let started = Instant::now();
    let page = Page::open(&project);
    eprintln!("[P1135-RT] {kind}: loaded in {:?}", started.elapsed());
    Walk {
        page,
        topology,
        photos,
        project,
        expected,
        renewed,
        snapshot: String::new(),
        started,
    }
}

/// `mount`, then the page's first window.
pub fn open_with(kind: &str, count: usize, options: &Options) -> Walk {
    let mut walk = mount(kind, count, options);
    let Walk { page, snapshot, .. } = &mut walk;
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
    *snapshot = page.text("st_snapshot");
    assert!(snapshot.starts_with('v'), "{kind}: {snapshot}");
    walk
}

impl Drop for Walk {
    fn drop(&mut self) {
        eprintln!("[P1135-RT] done in {:?}", self.started.elapsed());
        let _ = std::fs::remove_dir_all(&self.photos);
        let _ = std::fs::remove_dir_all(&self.project);
    }
}
