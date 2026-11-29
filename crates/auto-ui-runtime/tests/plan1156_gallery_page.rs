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
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;
use page_support::*;

const COUNT: usize = 70;

/// 原工程挂在夹具照片根上的一条车道，页面已装载并打开。
struct Gallery {
    page: Page,
    // Kept for the walk: its drop restores the split base of the environment.
    _topology: Topology,
    photos: std::path::PathBuf,
    /// The number of the last request the browser asked for.
    query_seq: i64,
}

impl Gallery {
    fn open(kind: &str) -> Gallery {
        // The page keeps its favorites in the host storage, a real file keyed
        // by the working directory: these cases get a store of their own.
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let file =
                std::env::temp_dir().join(format!("p1156-vm-storage-{}.json", std::process::id()));
            let _ = std::fs::write(&file, "{}");
            std::env::set_var("AUTO_VM_STORAGE_FILE", file);
        });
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
            query_seq: 100,
            _topology: topology,
            photos,
        }
    }

    /// Deliver the `key` event of the loaded grid's card number `index` to the
    /// real CollectionView, exactly as a click on that card's button would.
    fn card(&mut self, key: &str, index: usize) {
        let (node, position, args) =
            auto_ui_runtime::ui::ace_node_desktop::current_session(|session| {
                let frame = session.package_frame(0).unwrap();
                let viewports = frame.viewports.clone();
                assert_eq!(viewports.len(), 1, "one windowed child: {viewports:?}");
                let mut found: Vec<(String, Vec<String>)> = Vec::new();
                fn walk(
                    items: &[ace_av::age_package::WidgetViewItem],
                    key: &str,
                    found: &mut Vec<(String, Vec<String>)>,
                ) {
                    for item in items {
                        if let ace_av::age_package::WidgetViewItem::Element(element) = item {
                            let card = element.properties.iter().any(|(name, value)| {
                                name == "id" && value.starts_with("cv-") && value.contains('-')
                            });
                            if card {
                                for event in &element.events {
                                    if event.key == key {
                                        let args = event
                                            .args
                                            .iter()
                                            .map(|arg| match arg {
                                                ace_av::age_component::ComponentFieldValue::Str(
                                                    text,
                                                ) => text.clone(),
                                                other => format!("{other:?}"),
                                            })
                                            .collect();
                                        found.push((event.message.clone(), args));
                                    }
                                }
                            }
                            walk(&element.children, key, found);
                        }
                    }
                }
                walk(&frame.view, key, &mut found);
                let viewports = frame.viewports.clone();
                (
                    viewports[0].node,
                    viewports[0].position.clone(),
                    found[index].clone(),
                )
            })
            .unwrap();
        let (message, texts) = args;
        let args: Vec<AceStateValue> = texts.into_iter().map(AceStateValue::Str).collect();
        self.page
            .bridge
            .dispatch_child(0, node, &position, &message, &args)
            .expect("the grid takes the card event");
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
        // The cards of the loaded grid carry actions too, so a target number
        // is not stable: the click is placed by message name in the frame.
        self.page.bridge.install_script(vec![(
            self.page.ticks + 1,
            ScriptStep::ClickMessage {
                instance: 0,
                message: action.to_owned(),
            },
        )]);
        self.until(|page| {
            page.bridge
                .package_event_log()
                .iter()
                .any(|(_, message, terminal)| message == action && terminal != "InFlight")
        });
        self.settle();
    }

    /// Type `text` into the page's input that sends `message`.
    fn type_into(&mut self, message: &str, text: &str) {
        let target = self.page.bridge.evidence()["sessions"]
            .as_array()
            .and_then(|sessions| sessions.last())
            .and_then(|session| session["package_actions"][0].as_array())
            .expect("the page's actions")
            .iter()
            .filter_map(|action| Some((action["message"].as_str()?, action["target"].as_u64()?)))
            .find(|(name, _)| *name == message)
            .expect("the input is an action")
            .1;
        self.page.bridge.install_script(vec![(
            self.page.ticks + 1,
            ScriptStep::TypeText {
                instance: 0,
                target: target as usize,
                text: text.to_owned(),
            },
        )]);
        let before = self.page.bridge.package_event_log().len();
        self.until(|page| {
            page.bridge
                .package_event_log()
                .get(before)
                .is_some_and(|(_, _, terminal)| terminal != "InFlight")
        });
        self.run(40);
    }

    /// The page wants nothing and has no request in flight, and has been
    /// stepped a little past that.
    fn settle(&mut self) {
        self.until(|page| !page.flag("st_need") && !page.bridge.package_http_in_flight());
        self.run(80);
    }

    /// Deliver a geometry, wait until the grid asked for a range ending at
    /// `end` (the ask is the page's range message), then until the page
    /// adopted it.
    fn see(&mut self, geometry: &str, end: i64) {
        let before = self.page.bridge.package_event_log().len();
        self.viewport(geometry);
        self.until(|page| {
            page.number("vr_end") == end
                && page.bridge.package_event_log().len() > before
                && page.bridge.package_event_log()[before..]
                    .iter()
                    .any(|(_, message, _)| message == "GalRange")
        });
        let asked = self.page.bridge.package_event_log().len();
        self.until(|page| {
            let log = page.bridge.package_event_log();
            log[asked - 1..]
                .iter()
                .any(|(_, message, terminal)| message == "WinTake" && terminal == "Ok")
                && !page.flag("st_need")
                && !page.bridge.package_http_in_flight()
        });
        self.run(80);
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

impl Gallery {
    /// The browser's own request for `folder`, as its contract spells it
    /// (`seq`, `baseRevision`, `query`): the category tree's selection.
    fn ask_folder(&mut self, folder: &str) {
        // The browser numbers its requests; the page drops one that is not
        // newer than the last request it accepted.
        self.ask(folder, self.page.number("revision"));
    }

    /// The browser's request for `folder` at `revision` (a stale one is
    /// refused by the page).
    fn ask(&mut self, folder: &str, revision: i64) {
        self.query_seq += 1;
        self.page.bridge.dispatch_typed(
            0,
            "GalQuery",
            &[AceStateValue::Str(format!(
                r#"{{"seq":{},"baseRevision":{},"query":{{"folderId":"{folder}","text":"","kind":"","page":1,"pageSize":50}}}}"#,
                self.query_seq, revision
            ))],
        );
    }

    /// Whether the mounted frame shows `text` (the bridge's own text read-back).
    fn shows(&self, text: &str) -> bool {
        self.page.bridge.evidence()["frames"]
            .as_array()
            .and_then(|frames| frames.last())
            .and_then(|frame| frame["labels"].as_array())
            .is_some_and(|labels| labels.iter().any(|label| label.as_str() == Some(text)))
    }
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
