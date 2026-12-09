//! PLAN-1156：原 029 整页在受检 Iced 车道上的驾驭件（整页用例与规模计量共用）。
//!
//! 页面是 `examples/ui/029-photo-gallery` 工程本身；夹具、拓扑与 `Page` 驱动沿用 1135
//! 的支持件。页面自带周期定时器，实例 owner 是真实线程，所以按条件步进而不用
//! `settle`。
#![allow(dead_code)]

use super::page_support::*;
use auto_ui_runtime::ui::ace_node_desktop::ScriptStep;
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;

pub const COUNT: usize = 70;

/// 原工程挂在夹具照片根上的一条车道，页面已装载并打开。
pub struct Gallery {
    pub page: Page,
    // Kept for the walk: its drop restores the split base of the environment.
    _topology: Topology,
    pub photos: std::path::PathBuf,
    /// The number of the last request the browser asked for.
    pub query_seq: i64,
}

impl Gallery {
    pub fn open(kind: &str) -> Gallery {
        Gallery::open_with(kind, COUNT)
    }

    /// The page over a fixture of `count` photos.
    pub fn open_with(kind: &str, count: usize) -> Gallery {
        // The page keeps its favorites in the host storage, a real file keyed
        // by the working directory: these cases get a store of their own.
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let file =
                std::env::temp_dir().join(format!("p1156-vm-storage-{}.json", std::process::id()));
            let _ = std::fs::write(&file, "{}");
            std::env::set_var("AUTO_VM_STORAGE_FILE", file);
        });
        let photos = fixture(count);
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

    /// The photo query counters of this lane: the merged lane reads the
    /// in-process service, the split lane its own proxy.
    pub fn query_stats(&self) -> Option<auto_media_core::photo_service::QueryStats> {
        self._topology
            .photo_query_stats("checked-desktop")
            .or_else(|| auto_ui_runtime::native_proxy::checked_photo_query_stats("checked-desktop"))
    }

    /// Deliver the `key` event of the loaded grid's card number `index` to the
    /// real CollectionView, exactly as a click on that card's button would.
    pub fn card(&mut self, key: &str, index: usize) {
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
    pub fn run(&mut self, ticks: usize) {
        for _ in 0..ticks {
            self.page.step("run");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    /// Launch, then step until the first window is in (the Store is ready).
    pub fn launched(kind: &str) -> Gallery {
        let mut gallery = Gallery::open(kind);
        gallery.page.bridge.dispatch_typed(0, "OpenGallery", &[]);
        gallery.until(|page| page.text("st_status") == "ready");
        gallery
    }

    /// Step until `done` holds. Each step yields a little wall time: the
    /// instance owner is a real thread and an event of the windowed page
    /// costs it about 150 ms (the real grid is rebuilt every time).
    pub fn until(&mut self, mut done: impl FnMut(&Page) -> bool) {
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
    pub fn press(&mut self, action: &str) {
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
    pub fn type_into(&mut self, message: &str, text: &str) {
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
    pub fn settle(&mut self) {
        self.until(|page| !page.flag("st_need") && !page.bridge.package_http_in_flight());
        self.run(80);
    }

    /// Deliver a geometry, wait until the grid asked for a range ending at
    /// `end` (the ask is the page's range message), then until the page
    /// adopted it.
    pub fn see(&mut self, geometry: &str, end: i64) {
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
    pub fn viewport(&mut self, geometry: &str) {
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

impl Gallery {
    /// The browser's own request for `folder`, as its contract spells it
    /// (`seq`, `baseRevision`, `query`): the category tree's selection.
    pub fn ask_folder(&mut self, folder: &str) {
        // The browser numbers its requests; the page drops one that is not
        // newer than the last request it accepted.
        self.ask(folder, self.page.number("revision"));
    }

    /// The browser's request for `folder` at `revision` (a stale one is
    /// refused by the page).
    pub fn ask(&mut self, folder: &str, revision: i64) {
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

    /// The labels of the latest mounted frame (the bridge's own text read-back).
    pub fn frame_labels(page: &Page) -> Vec<String> {
        page.bridge.evidence()["frames"]
            .as_array()
            .and_then(|frames| frames.last())
            .and_then(|frame| frame["labels"].as_array())
            .map(|labels| {
                labels
                    .iter()
                    .filter_map(|label| label.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether the mounted frame shows `text` (the bridge's own text read-back).
    pub fn shows(&self, text: &str) -> bool {
        self.page.bridge.evidence()["frames"]
            .as_array()
            .and_then(|frames| frames.last())
            .and_then(|frame| frame["labels"].as_array())
            .is_some_and(|labels| labels.iter().any(|label| label.as_str() == Some(text)))
    }
}

/// The split lane's loopback client, shared by the page suite and the meter.
/// Node client family the browser tier uses: the status and the body's bytes.
pub fn exchange(method: &str, target: &str, body: Option<&str>) -> (u16, Vec<u8>) {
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
    let out = std::process::Command::new(
        std::env::var("AUTO_NODE_BIN").unwrap_or_else(|_| "node".to_string()),
    )
    .arg(&script)
    .arg(port.to_string())
    .arg(method)
    .arg(target)
    .arg(body.unwrap_or(""))
    .output()
    .expect("node spawn");
    let _ = std::fs::remove_file(&script);
    assert!(
        out.status.success(),
        "the replay client failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let (status, payload) = stdout.split_once('\n').expect("the status line");
    let bytes = payload.trim();
    (
        status.trim().parse().unwrap_or(0),
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, bytes)
            .expect("the answer is base64"),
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
