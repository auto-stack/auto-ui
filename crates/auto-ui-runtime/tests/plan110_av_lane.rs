//! PLAN-110 T-04（R-01、R-03）：AV 包面车道的回环回归——不依赖窗口与真后端。
//!
//! * R-01：一条流事件触发的 HTTP 过渡还在途时到达的下一条流事件必须**排队**，
//!   不能被静默丢弃（真窗里对方「发完消息紧接着输入」时 typing 指示会丢）。
//!   PLAN-1134 起由实例 owner 在在途事件的段之间执行排队事件（D-1134-03：不再等
//!   worker 空出来）；本例按该契约断言：第二条事件的 POST 在第一条被扣住期间就已
//!   到达后端，执行顺序仍是派发顺序。
//! * R-03a：帧路由跳过纯转发组件时，作者的字面量要作为载荷带到目标消息
//!   （`on_ask("status?")` → `Asked("status?")`，此前是零参拒绝）。
//! * R-03b：有活会话的有状态子组件自己执行常量载荷转发，桥把根转发重放到**根实例**并
//!   只发布一次终态（此前重放打到子站点被判 stale，且发布一帧中间态）。
//!
//! 按序跑（`--test-threads=1`）：用例共用进程级的 ui980 宿主。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/ui980.rs"]
mod ui980;

use auto_ui_runtime::ui::ace_node_desktop::{NodeDesktopBridge, ScriptStep, StepOutcome};
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Parked = Arc<Mutex<Vec<Sender<()>>>>;
type Log = Arc<Mutex<Vec<String>>>;
type Streams = Arc<Mutex<Vec<TcpStream>>>;

/// 读走一份请求（头 + 按 Content-Length 的体），返回首行。
fn read_request(stream: &mut TcpStream) -> String {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 1024];
    let head_end = loop {
        let read = stream.read(&mut buffer).unwrap_or(0);
        if read == 0 {
            break None;
        }
        bytes.extend_from_slice(&buffer[..read]);
        if let Some(at) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break Some(at + 4);
        }
    };
    let Some(head_end) = head_end else {
        return String::new();
    };
    let head = String::from_utf8_lossy(&bytes[..head_end]).to_ascii_lowercase();
    let length: usize = head
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0);
    while bytes.len() < head_end + length {
        let read = stream.read(&mut buffer).unwrap_or(0);
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
    String::from_utf8_lossy(&bytes).lines().next().unwrap_or_default().to_string()
}

fn respond(stream: &mut TcpStream, body: &str) {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

/// 本地后端：`GET /api/stream` 是 SSE（连接交给测试写事件）；其余请求记进日志，
/// 扣住直到测试放行再应答 `{}`。
fn backend() -> (String, Log, Parked, Streams) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let log: Log = Arc::default();
    let parked: Parked = Arc::default();
    let streams: Streams = Arc::default();
    let (sink_log, sink_parked, sink_streams) = (Arc::clone(&log), Arc::clone(&parked), Arc::clone(&streams));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (log, parked, streams) = (Arc::clone(&sink_log), Arc::clone(&sink_parked), Arc::clone(&sink_streams));
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
                let first = read_request(&mut stream);
                if first.starts_with("GET /api/stream") {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n");
                    let _ = stream.flush();
                    streams.lock().unwrap().push(stream);
                    return;
                }
                if first.starts_with("GET ") {
                    log.lock().unwrap().push(first);
                    respond(&mut stream, "{}");
                    return;
                }
                log.lock().unwrap().push(first);
                let (release, released) = channel::<()>();
                parked.lock().unwrap().push(release);
                let _ = released.recv();
                respond(&mut stream, "{}");
            });
        }
    });
    (base, log, parked, streams)
}

fn release(parked: &Parked) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if let Some(release) = parked.lock().unwrap().pop() {
            let _ = release.send(());
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the backend never received the request");
}

fn project(tag: &str, files: &[(&str, String)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "p110-av-lane-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    std::fs::create_dir_all(root.join("src/front")).unwrap();
    std::fs::write(root.join("pac.at"), "name: \"app\"\nversion: \"1.0.0\"\n").unwrap();
    for (name, source) in files {
        std::fs::write(root.join("src/front").join(name), source).unwrap();
    }
    root
}

fn load(root: &Path) -> NodeDesktopBridge {
    let app_at = root.join("src/front/app.at");
    let mut bridge = NodeDesktopBridge::load_app(&app_at, 1, &|source| source.to_string())
        .unwrap_or_else(|error| panic!("the package must load: {error}"));
    bridge.open().expect("open");
    bridge
}

/// 步进直到条件成立（上限 20 秒：装载在机器负载高时可能较慢）。
fn step_until(what: &str, bridge: &mut NodeDesktopBridge, mut done: impl FnMut(&NodeDesktopBridge) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done(bridge) {
        assert!(Instant::now() < deadline, "condition not reached: {what}; errors {:?}", bridge.errors);
        let _ = bridge.step();
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn state(bridge: &NodeDesktopBridge, field: &str) -> String {
    bridge
        .states(0)
        .unwrap_or_else(|| panic!("instance 0 live"))
        .into_iter()
        .find(|(name, _)| name == field)
        .map(|(_, value)| format!("{value:?}"))
        .unwrap_or_else(|| panic!("field {field} present"))
}

fn push_event(streams: &Streams, data: &str) {
    let mut streams = streams.lock().unwrap();
    let stream = streams.last_mut().expect("the stream is connected");
    stream.write_all(format!("data: {data}\n\n").as_bytes()).expect("event");
    stream.flush().expect("flush");
}

fn stream_events(bridge: &NodeDesktopBridge) -> u64 {
    bridge.evidence()["streams"][0]["events"].as_u64().unwrap_or(0)
}

fn endpoint() -> auto_ui_compiler::aura::StreamEndpoint {
    auto_ui_compiler::aura::StreamEndpoint {
        fn_name: "stream".into(),
        path: "/api/stream".into(),
        item_type: "Note".into(),
        discriminator: "event".into(),
        variants: vec![("Note".into(), "Note".into()), ("Ping".into(), "Ping".into())],
    }
}

/// T-04 R-01：过渡在途时到达的流事件入队不丢；owner 在在途事件的段之间执行它
/// （PLAN-1134 契约），两条都送达且顺序不变。
#[test]
fn a_stream_event_arriving_during_an_in_flight_transition_is_queued_not_dropped() {
    ui980::require_prepared();
    let (base, log, parked, streams) = backend();
    let app = format!(
        "type Note {{ name str }}\n\
widget App {{\n\
    msg {{ Note(Note), Ping(Note) }}\n\
    model {{\n\
        var last str = \"\"\n\
        var hits int = 0\n\
    }}\n\
    on {{\n\
        .Note(evt) -> {{\n\
            try {{ Http.post(\"{base}/api/x\", json.from_value({{ sender: \"You\", text: evt.name }})) }} catch {{ }}\n\
            .last = evt.name\n\
        }}\n\
        .Ping(evt) -> {{\n\
            try {{ Http.post(\"{base}/api/y\", json.from_value({{ sender: \"You\", text: evt.name }})) }} catch {{ }}\n\
            .hits = .hits + 1\n\
        }}\n\
    }}\n\
    view {{\n\
        col {{\n\
            text .last {{ }}\n\
            text f\"hits ${{.hits}}\" {{ }}\n\
        }}\n\
    }}\n\
}}\n"
    );
    let root = project("stream", &[("app.at", app)]);
    let mut bridge = load(&root);
    step_until("states live", &mut bridge, |bridge| bridge.states(0).is_some());

    bridge.subscribe_streams(
        &base,
        &[endpoint()],
        &[("Note".into(), "Note".into()), ("Ping".into(), "Ping".into())],
    );
    step_until("stream connected", &mut bridge, |_| streams.lock().unwrap().len() == 1);

    // 第一条事件的 POST 被后端扣住：过渡在途。
    push_event(&streams, r#"{"event":"Note","name":"ann"}"#);
    step_until("first POST held", &mut bridge, |_| parked.lock().unwrap().len() == 1);

    // 第二条事件在途期间到达：必须入队并由 owner 执行，而不是被丢掉——它的 POST 在
    // 第一条仍被扣住时就到达后端（两条都停在后端，等测试放行）。
    push_event(&streams, r#"{"event":"Ping","name":"bob"}"#);
    step_until("second event seen", &mut bridge, |bridge| stream_events(bridge) == 2);
    step_until("both POSTs reach the backend while the first is held", &mut bridge, |_| {
        parked.lock().unwrap().len() == 2 && log.lock().unwrap().len() == 2
    });
    assert_eq!(
        *log.lock().unwrap(),
        ["POST /api/x HTTP/1.1", "POST /api/y HTTP/1.1"],
        "execution order stays the dispatch order"
    );
    assert!(bridge.errors.is_empty(), "{:?}", bridge.errors);

    release(&parked);
    release(&parked);
    step_until("hits 1", &mut bridge, |bridge| state(bridge, "hits") == "Int(1)");
    assert_eq!(*log.lock().unwrap(), ["POST /api/x HTTP/1.1", "POST /api/y HTTP/1.1"]);
    assert_eq!(state(&bridge, "last"), "Str(\"ann\")");
    assert_eq!(state(&bridge, "hits"), "Int(1)");
    assert!(bridge.errors.is_empty(), "{:?}", bridge.errors);
    bridge.close_session().unwrap();
    std::fs::remove_dir_all(&root).ok();
}

/// T-04 R-03a：被帧路由跳过的纯转发把作者字面量带到目标消息；字面量种类经
/// 桥路由原样保留（`"42"` 仍是文本、`7` 仍是整数）。
#[test]
fn a_skipped_pass_through_carries_its_literal_to_the_target_message() {
    ui980::require_prepared();
    let root = project(
        "literal",
        &[
            (
                "app.at",
                "use child: Child\n\
widget App {\n\
    msg { Asked(str), Counted(int) }\n\
    model { var last str = \"\"\n\
            var num int = 0 }\n\
    on {\n\
        .Asked(text) -> { .last = text }\n\
        .Counted(value) -> { .num = value }\n\
    }\n\
    view {\n\
        col {\n\
            Child(on_ask: .Asked, on_count: .Counted)\n\
            text .last { }\n\
            text .num { }\n\
        }\n\
    }\n\
}\n"
                .to_owned(),
            ),
            (
                "child.at",
                "widget Child (on_ask: msg, on_count: msg) {\n\
    msg { Ask, Count }\n\
    view { col { button \"ask\" { onclick: .Ask }\n                button \"count\" { onclick: .Count } } }\n\
    on {\n\
        .Ask -> { on_ask(\"42\") }\n\
        .Count -> { on_count(7) }\n\
    }\n\
}\n"
                .to_owned(),
            ),
        ],
    );
    let mut bridge = load(&root);
    step_until("a dispatch", &mut bridge, |bridge| bridge.states(0).is_some());
    bridge.install_script(vec![(1, ScriptStep::Click { instance: 0, target: 0 })]);
    step_until("states live", &mut bridge, |bridge| !bridge.dispatch_log.is_empty());
    assert!(bridge.errors.is_empty(), "{:?}", bridge.errors);
    assert_eq!(state(&bridge, "last"), "Str(\"42\")");
    assert_eq!(bridge.dispatch_log.len(), 1, "{:?}", bridge.dispatch_log);
    assert_eq!(bridge.dispatch_log[0].1, "Asked");
    bridge.install_script(vec![(2, ScriptStep::Click { instance: 0, target: 1 })]);
    step_until("count dispatched", &mut bridge, |bridge| bridge.dispatch_log.len() >= 2);
    assert!(bridge.errors.is_empty(), "{:?}", bridge.errors);
    assert_eq!(state(&bridge, "num"), "Int(7)");
    assert_eq!(bridge.dispatch_log[1].1, "Counted");
    bridge.close_session().unwrap();
    std::fs::remove_dir_all(&root).ok();
}

/// T-04 R-03b：有状态子组件的常量载荷转发由子会话执行，桥把它重放到根实例并只发布终态。
#[test]
fn a_stateful_child_forward_is_replayed_on_the_root_and_publishes_once() {
    ui980::require_prepared();
    let (base, _log, _parked, _streams) = backend();
    let root = project(
        "replay",
        &[
            (
                "app.at",
                format!(
                    "use child: Child\n\
widget App {{\n\
    msg {{ Init, Noted(str) }}\n\
    model {{ var note str = \"\" }}\n\
    on {{\n\
        .Init -> {{ try {{ Http.get_json(\"{base}/api/ping\") }} catch {{ }} }}\n\
        .Noted(text) -> {{ .note = text }}\n\
    }}\n\
    view {{\n\
        col {{\n\
            Child(on_note: .Noted)\n\
            text .note {{ }}\n\
        }}\n\
    }}\n\
}}\n"
                ),
            ),
            (
                "child.at",
                "widget Child (on_note: msg) {\n\
    msg { Note }\n\
    model { var n int = 0 }\n\
    view { button \"note\" { onclick: .Note } }\n\
    on {\n\
        .Note -> {\n\
            on_note(\"You\")\n\
            .n = .n + 1\n\
        }\n\
    }\n\
}\n"
                .to_owned(),
            ),
        ],
    );
    let mut bridge = load(&root);
    step_until("states live", &mut bridge, |bridge| bridge.states(0).is_some());

    bridge.install_script(vec![(1, ScriptStep::Click { instance: 0, target: 0 })]);
    step_until("note is You", &mut bridge, |bridge| state(bridge, "note") == "Str(\"You\")");
    assert!(bridge.errors.is_empty(), "{:?}", bridge.errors);
    assert_eq!(
        bridge.dispatch_log.iter().map(|(_, message, _)| message.as_str()).collect::<Vec<_>>(),
        ["Noted"],
        "the child dispatch publishes no intermediate frame"
    );
    let _ = StepOutcome::Idle;
    bridge.close_session().unwrap();
    std::fs::remove_dir_all(&root).ok();
}

/// T-04 R-07：没有显式路由的变体不派发——计入 `skipped`，不记错，不碰会话。
#[test]
fn a_variant_without_an_explicit_route_is_skipped_not_dispatched() {
    ui980::require_prepared();
    let (base, log, _parked, streams) = backend();
    let app = format!(
        "type Note {{ name str }}\n\
widget App {{\n\
    msg {{ Note(Note), Ping(Note) }}\n\
    model {{ var last str = \"\" }}\n\
    on {{\n\
        .Note(evt) -> {{ .last = evt.name }}\n\
        .Ping(evt) -> {{ try {{ Http.post(\"{base}/api/y\", json.from_value({{ sender: \"You\" }})) }} catch {{ }} .last = \"ping\" }}\n\
    }}\n\
    view {{ col {{ text .last {{ }} }} }}\n\
}}\n"
    );
    let root = project("skip", &[("app.at", app)]);
    let mut bridge = load(&root);
    step_until("states live", &mut bridge, |bridge| bridge.states(0).is_some());
    // 只有 Note 有路由。
    bridge.subscribe_streams(&base, &[endpoint()], &[("Note".into(), "Note".into())]);
    step_until("stream connected", &mut bridge, |_| streams.lock().unwrap().len() == 1);
    push_event(&streams, r#"{"event":"Ping","name":"bob"}"#);
    step_until("event seen", &mut bridge, |bridge| stream_events(bridge) == 1);
    for _ in 0..30 {
        let _ = bridge.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(bridge.evidence()["streams"][0]["skipped"].as_u64(), Some(1));
    assert!(log.lock().unwrap().is_empty(), "a skipped event reaches no handler");
    assert!(bridge.errors.is_empty(), "{:?}", bridge.errors);
    // 有路由的变体照常派发。
    push_event(&streams, r#"{"event":"Note","name":"ann"}"#);
    step_until("routed event delivered", &mut bridge, |bridge| state(bridge, "last") == "Str(\"ann\")");
    assert!(bridge.errors.is_empty(), "{:?}", bridge.errors);
    bridge.close_session().unwrap();
    std::fs::remove_dir_all(&root).ok();
}
