//! PLAN-1172 (AC-HOST B layer): a real asynchronous HTTP handler of the AC
//! guest, driven through the Node desktop bridge.
//!
//! The page is the original async probe (`032-handler-async-probe`): its
//! `Load` handler posts to a slow endpoint and parks. Its acceptance is the
//! plan's V-02/V-03: while the request is in flight the instance stays live
//! (ticks keep counting, `Bump` answers at once), and when the answer
//! arrives the handler commits exactly once — the server saw one request.
//! A request past the checked timeout fails by name, and its late answer
//! is dropped.
//!
//! Preparation (never inside a case): the text runtime
//! (`ACE_TEXT_RUNTIME_LIB`) and the UI980 provider
//! (`ace_node_desktop_window --prep-only`, `ACE_NODE_DESKTOP_PREPARED_RUSTC`).

#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/ui980.rs"]
mod ui980;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use auto_ui_runtime::ui::ace_node_desktop::{
    host_session_display, push_event, NodeDesktopBridge, StepOutcome,
};
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;

/// Button declaration order: 0 = "Start 65s request" (Load), 1 = Bump.
const TARGET_LOAD: usize = 0;
const TARGET_BUMP: usize = 1;
/// The checked timeout the deadline case installs.
const TIMEOUT_ENV: &str = "AUTO_UI_CHECKED_TIMEOUT_MS";

/// The cases change a process-wide setting and share one port.
static SERIAL: Mutex<()> = Mutex::new(());

/// A local endpoint that answers one line of text once the test releases
/// it, and records every request it received.
struct SlowServer {
    requests: Arc<Mutex<Vec<String>>>,
    release: Option<mpsc::Sender<()>>,
    seen: mpsc::Receiver<()>,
}

impl SlowServer {
    fn start(body: &'static str, port: u16) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind the probe port");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (release, hold) = mpsc::channel::<()>();
        let (seen_tx, seen) = mpsc::channel::<()>();
        let recorded = requests.clone();
        std::thread::spawn(move || {
            while let Ok((mut stream, _)) = listener.accept() {
                let mut request = Vec::new();
                let mut buffer = [0u8; 2048];
                loop {
                    match stream.read(&mut buffer) {
                        Ok(0) | Err(_) => break,
                        Ok(count) => {
                            request.extend_from_slice(&buffer[..count]);
                            let text = String::from_utf8_lossy(&request).into_owned();
                            if let Some(position) = text.find("\r\n\r\n") {
                                let length = text
                                    .to_ascii_lowercase()
                                    .find("content-length:")
                                    .and_then(|at| text[at + 15..].split("\r\n").next())
                                    .and_then(|value| value.trim().parse::<usize>().ok())
                                    .unwrap_or(0);
                                if request.len() >= position + 4 + length {
                                    break;
                                }
                            }
                        }
                    }
                }
                recorded
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&request).into_owned());
                let _ = seen_tx.send(());
                // Hold the answer until the test releases it.
                let _ = hold.recv();
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(answer.as_bytes());
                let _ = stream.flush();
                // One request per server: the listener leaves with the thread.
                break;
            }
        });
        SlowServer {
            requests,
            release: Some(release),
            seen,
        }
    }

    fn wait_request(&self) {
        self.seen
            .recv_timeout(Duration::from_secs(5))
            .expect("the handler's request reached the server")
    }

    fn answer(&mut self) {
        self.release.take();
    }

    fn request_count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

/// A free loopback port for this case (the page names one fixed port).
fn free_port() -> u16 {
    TcpListener::bind(("127.0.0.1", 0))
        .expect("bind an ephemeral port")
        .local_addr()
        .expect("address")
        .port()
}

/// The probe page with its endpoint moved to `port`: the handler's call
/// path is the page's own.
fn probe_source(port: u16) -> (String, String) {
    let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/ui/032-handler-async-probe/src/front/app.at");
    let src = std::fs::read_to_string(&at).expect("the probe page is readable");
    assert!(
        src.contains("127.0.0.1:7072"),
        "the page names its endpoint"
    );
    let src = src.replace("127.0.0.1:7072", &format!("127.0.0.1:{port}"));
    (src, format!("async-probe-{port}.at"))
}

fn cell(bridge: &NodeDesktopBridge, name: &str) -> AceStateValue {
    bridge
        .states(0)
        .expect("instance 0 live")
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v)
        .unwrap_or_else(|| panic!("cell {name}"))
}

fn text(bridge: &NodeDesktopBridge, name: &str) -> String {
    match cell(bridge, name) {
        AceStateValue::Str(value) => value,
        other => panic!("{name} is not str: {other:?}"),
    }
}

fn int(bridge: &NodeDesktopBridge, name: &str) -> i32 {
    match cell(bridge, name) {
        AceStateValue::Int(value) => value,
        other => panic!("{name} is not int: {other:?}"),
    }
}

fn open_probe(port: u16) -> NodeDesktopBridge {
    ui980::require_prepared();
    let (src, path) = probe_source(port);
    let mut bridge =
        NodeDesktopBridge::load_ac(&src, &path, 1, None).expect("the probe page loads as AC");
    bridge.open().expect("open");
    bridge
}

fn skip_if_unprepared() -> bool {
    if std::env::var_os("ACE_TEXT_RUNTIME_LIB").is_none()
        || std::env::var_os("ACE_NODE_DESKTOP_PREPARED_RUSTC").is_none()
    {
        eprintln!("SKIP: ACE_TEXT_RUNTIME_LIB / ACE_NODE_DESKTOP_PREPARED_RUSTC are not set");
        return true;
    }
    false
}

/// Step until `ready` holds or the budget is spent; answers the last step.
fn step_until(
    bridge: &mut NodeDesktopBridge,
    budget: Duration,
    ready: impl Fn(&NodeDesktopBridge) -> bool,
) -> StepOutcome {
    let started = std::time::Instant::now();
    let mut steps = 0u32;
    loop {
        steps += 1;
        let outcome = bridge.step();
        let _ = steps;
        if ready(bridge) || started.elapsed() > budget {
            return outcome;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// V-02/V-03 on the original async probe: the handler's HTTP POST parks the
/// dispatch, the instance stays live meanwhile, and the replay commits once.
#[test]
fn an_async_http_handler_keeps_the_instance_live_and_commits_once() {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if skip_if_unprepared() {
        return;
    }
    let port = free_port();
    let mut server = SlowServer::start("probe-answer", port);
    let mut bridge = open_probe(port);
    assert_eq!(text(&bridge, "result"), "(idle)");
    assert_eq!(int(&bridge, "ticks"), 0);

    push_event(0, TARGET_LOAD);
    assert!(
        matches!(bridge.step(), StepOutcome::Idle),
        "the dispatch is in flight"
    );
    assert_eq!(
        text(&bridge, "result"),
        "(idle)",
        "nothing committed while pending"
    );
    server.wait_request();
    let requests = server.requests.lock().unwrap().clone();
    assert!(
        requests[0].starts_with("POST /slow "),
        "the real request: {requests:?}"
    );
    assert!(
        requests[0].ends_with("q=1"),
        "the body crossed: {requests:?}"
    );
    assert_eq!(server.request_count(), 1);

    // The instance is live: Bump answers at once, ticks keep counting.
    push_event(0, TARGET_BUMP);
    bridge.step();
    assert_eq!(int(&bridge, "bumps"), 1, "Bump committed during the park");
    // The bridge counts 20 ms of tick time per step: 13 steps reach the
    // page's 250 ms interval.
    for _ in 0..40 {
        bridge.step();
    }
    assert!(
        int(&bridge, "ticks") >= 2,
        "ticks kept counting: {}",
        int(&bridge, "ticks")
    );
    assert_eq!(text(&bridge, "result"), "(idle)");

    // The answer arrives: one replay, one commit, no second request.
    server.answer();
    step_until(&mut bridge, Duration::from_secs(3), |bridge| {
        text(bridge, "result") != "(idle)"
    });
    assert_eq!(text(&bridge, "result"), "probe-answer");
    assert_eq!(
        server.request_count(),
        1,
        "the effect happened exactly once"
    );
    let committed_loads = bridge
        .dispatch_log
        .iter()
        .filter(|(instance, msg, _)| *instance == 0 && msg == "Load")
        .count();
    assert_eq!(committed_loads, 1, "the suspended dispatch published once");
    assert!(bridge.errors.is_empty(), "errors: {:?}", bridge.errors);
}

/// V-03: a request past the checked timeout settles as a named deadline,
/// nothing is committed, and the late answer is dropped.
#[test]
fn a_request_past_the_checked_timeout_fails_by_name_and_the_late_answer_is_dropped() {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if skip_if_unprepared() {
        return;
    }
    let previous = std::env::var_os(TIMEOUT_ENV);
    std::env::set_var(TIMEOUT_ENV, "250");
    let port = free_port();
    let mut server = SlowServer::start("too-late", port);
    let mut bridge = open_probe(port);
    push_event(0, TARGET_LOAD);
    assert!(matches!(bridge.step(), StepOutcome::Idle));
    server.wait_request();
    let outcome = step_until(&mut bridge, Duration::from_secs(3), |bridge| {
        !bridge.errors.is_empty()
    });
    std::env::remove_var(TIMEOUT_ENV);
    if let Some(value) = previous {
        std::env::set_var(TIMEOUT_ENV, value);
    }
    assert!(
        matches!(outcome, StepOutcome::Idle),
        "a failed replay publishes nothing: {outcome:?}"
    );
    assert!(
        bridge
            .errors
            .iter()
            .any(|error| error.contains("ac.host.deadline")),
        "the deadline is named: {:?}",
        bridge.errors
    );
    assert_eq!(
        text(&bridge, "result"),
        "(idle)",
        "a failed replay commits nothing"
    );
    // The late answer cannot land: the dispatch is gone.
    server.answer();
    step_until(&mut bridge, Duration::from_millis(400), |_| false);
    assert_eq!(text(&bridge, "result"), "(idle)");
    assert_eq!(server.request_count(), 1);
    let loads = bridge
        .dispatch_log
        .iter()
        .filter(|(instance, msg, _)| *instance == 0 && msg == "Load")
        .collect::<Vec<_>>();
    // The failed replay leaves its named record (an empty snapshot, as the
    // AV arm records a dropped completion) — never a published state.
    assert_eq!(loads.len(), 1, "one failure record: {loads:?}");
    assert!(loads[0].2.is_empty(), "no state was published: {loads:?}");
    // The instance still serves.
    push_event(0, TARGET_BUMP);
    bridge.step();
    assert_eq!(int(&bridge, "bumps"), 1);
}

/// V-03: closing the lane cancels the parked dispatch. The answer that
/// arrives after the close cannot write state or publish in the reopened
/// lane; the instance then serves a fresh request.
#[test]
fn a_closed_lane_cancels_the_parked_dispatch_and_the_late_answer_is_dropped() {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if skip_if_unprepared() {
        return;
    }
    let port = free_port();
    let mut server = SlowServer::start("after-close", port);
    let mut bridge = open_probe(port);
    push_event(0, TARGET_LOAD);
    assert!(matches!(bridge.step(), StepOutcome::Idle));
    server.wait_request();

    bridge.close_session().expect("close");
    server.answer();
    let session = bridge.reopen().expect("reopen");
    for _ in 0..20 {
        assert!(matches!(bridge.step(), StepOutcome::Idle));
    }
    assert_eq!(
        text(&bridge, "result"),
        "(idle)",
        "the late answer did not land"
    );
    assert!(
        bridge
            .dispatch_log
            .iter()
            .all(|(instance, msg, _)| *instance != 0 || msg != "Load"),
        "the closed session's Load published nothing: {:?}",
        bridge.dispatch_log
    );
    assert_eq!(server.request_count(), 1);
    // The reopened lane serves: the instance is alive (the page names its
    // endpoint, so a fresh request is shown through Bump here).
    push_event(0, TARGET_BUMP);
    assert!(matches!(bridge.step(), StepOutcome::Dispatched { .. }));
    assert_eq!(int(&bridge, "bumps"), 1);
    assert!(host_session_display(session).is_some());
}

/// PLAN-1173 (V-01/V-02/V-03 AutoUI AC bridge): a real `use back.api` +
/// `store` package page loaded via `NodeDesktopBridge::load_app` under
/// `AUTO_UI_ENGINE=ac`. Exercises:
/// - `clone_store_handler_field_reads` preserving trailing `.await` on a
///   store `.str` field argument (`create_card(.draft).await`);
/// - bare awaited statement + awaited typed list read (`all_cards().await`);
/// - live interaction (`Bump`) while suspended and exactly-once commit;
/// - HTTP 500 error reply leaving committed state intact;
/// - closing the lane while a request is in flight drops the late reply.
#[test]
fn a_back_api_package_page_awaits_through_the_ac_host_and_drops_late_replies_after_close() {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if skip_if_unprepared() {
        return;
    }
    ui980::require_prepared();

    let dir = tempfile::tempdir().expect("tempdir");
    let proj = dir.path();
    std::fs::create_dir_all(proj.join("src/back")).unwrap();
    std::fs::create_dir_all(proj.join("src/front")).unwrap();
    std::fs::write(
        proj.join("src/back/api.at"),
        r#"pub type Card = {
    id: int
    title: str
}

#[api(method = "GET", path = "/api/cards")]
pub fn all_cards() []Card {
    return []
}

#[api(method = "POST", path = "/api/cards")]
pub fn create_card(title str) Card {
    return Card { id: 1, title: title }
}
"#,
    )
    .unwrap();
    std::fs::write(
        proj.join("src/front/board_store.at"),
        r#"use back.api: all_cards, create_card, Card

store BoardStore {
    model {
        var draft str = "alpha"
        var cards []Card = []
        var commits int = 0
    }
    msg { Create, Load }
    on {
        .Create -> {
            create_card(.draft).await
            .commits = .commits + 1
        }
        .Load -> {
            .cards = all_cards().await
            .commits = .commits + 1
        }
    }
}
"#,
    )
    .unwrap();
    let app_at = proj.join("src/front/app.at");
    std::fs::write(
        &app_at,
        r#"use board_store: BoardStore

widget App {
    msg { Create, Load, Bump }
    model {
        var bumps int = 0
    }
    view {
        col {
            button "Create" { onclick: .Create }
            button "Load" { onclick: .Load }
            button "Bump" { onclick: .Bump }
            text .bumps {}
        }
    }
    on {
        .Create -> { store.Create() }
        .Load -> { store.Load() }
        .Bump -> { .bumps = .bumps + 1 }
    }
}
"#,
    )
    .unwrap();

    // Scripted HTTP server: each request notifies `seen_tx` and waits for
    // `(status_line, json_body)` from `reply_rx`.
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind ephemeral port");
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(Mutex::new(Vec::<String>::new()));
    let (seen_tx, seen_rx) = mpsc::channel::<String>();
    let (reply_tx, reply_rx) = mpsc::channel::<(&'static str, &'static str)>();
    let recorded = requests.clone();
    std::thread::spawn(move || {
        while let Ok((mut stream, _)) = listener.accept() {
            let mut request = Vec::new();
            let mut buffer = [0u8; 2048];
            loop {
                match stream.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => {
                        request.extend_from_slice(&buffer[..count]);
                        let text = String::from_utf8_lossy(&request).into_owned();
                        if let Some(pos) = text.find("\r\n\r\n") {
                            let len = text
                                .to_ascii_lowercase()
                                .find("content-length:")
                                .and_then(|at| text[at + 15..].split("\r\n").next())
                                .and_then(|v| v.trim().parse::<usize>().ok())
                                .unwrap_or(0);
                            if request.len() >= pos + 4 + len {
                                break;
                            }
                        }
                    }
                }
            }
            let text = String::from_utf8_lossy(&request).into_owned();
            let head = text.lines().next().unwrap_or("").to_string();
            recorded.lock().unwrap().push(text);
            let _ = seen_tx.send(head);
            let Ok((status, body)) = reply_rx.recv() else {
                break;
            };
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });

    let prev_engine = std::env::var_os("AUTO_UI_ENGINE");
    std::env::set_var("AUTO_UI_ENGINE", "ac");
    let origin = format!("http://127.0.0.1:{port}");
    let rewrite = move |src: &str| src.replace("auto:back:", &origin);
    let load = NodeDesktopBridge::load_app(&app_at, 1, &rewrite);
    match prev_engine {
        Some(v) => std::env::set_var("AUTO_UI_ENGINE", v),
        None => std::env::remove_var("AUTO_UI_ENGINE"),
    }
    let mut bridge = load.expect("package page with explicit .await loads as AC");
    bridge.open().expect("open");
    assert_eq!(bridge.evidence()["engine"], "ac");
    assert_eq!(int(&bridge, "st_commits"), 0);

    // 1) Dispatch Create: parks on bare awaited `create_card(.draft).await`; Bump stays live.
    let step1 = bridge.dispatch_typed(0, "Create", &[]);
    assert!(
        matches!(step1, StepOutcome::Idle),
        "expected Idle while POST in flight, got {step1:?}, errors={:?}",
        bridge.errors,
    );
    let first = seen_rx.recv_timeout(Duration::from_secs(5)).expect("POST arrived");
    assert!(first.starts_with("POST /api/cards "), "got: {first}");
    let bump1 = bridge.dispatch_typed(0, "Bump", &[]);
    assert!(
        matches!(bump1, StepOutcome::Dispatched { .. }),
        "Bump commits during park: {bump1:?}"
    );
    assert_eq!(int(&bridge, "bumps"), 1, "Bump commits during park");
    assert_eq!(int(&bridge, "st_commits"), 0, "Create has not committed yet");

    // Release POST 200 -> Create commits once.
    reply_tx.send(("200 OK", r#"{"id":1,"title":"alpha"}"#)).unwrap();
    step_until(&mut bridge, Duration::from_secs(3), |b| {
        int(b, "st_commits") == 1 || !b.errors.is_empty()
    });
    assert!(bridge.errors.is_empty(), "errors after Create 200: {:?}", bridge.errors);
    assert_eq!(int(&bridge, "st_commits"), 1);

    // 2) Dispatch Load: parks on `.cards = all_cards().await` (GET /api/cards).
    assert!(matches!(
        bridge.dispatch_typed(0, "Load", &[]),
        StepOutcome::Idle
    ));
    let second = {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let _ = bridge.step();
            if let Ok(req) = seen_rx.try_recv() {
                break req;
            }
            if !bridge.errors.is_empty() {
                panic!("errors before second GET: {:?}", bridge.errors);
            }
            assert!(std::time::Instant::now() < deadline, "GET arrived: Timeout");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    assert!(second.starts_with("GET /api/cards"), "got: {second}");
    assert_eq!(int(&bridge, "st_commits"), 1, "still parked on GET");

    // Release GET 200 -> Load commits once with the decoded Card list.
    reply_tx
        .send(("200 OK", r#"[{"id":1,"title":"alpha"}]"#))
        .unwrap();
    step_until(&mut bridge, Duration::from_secs(3), |b| {
        int(b, "st_commits") == 2 || !b.errors.is_empty()
    });
    assert!(bridge.errors.is_empty(), "errors after GET 200: {:?}", bridge.errors);
    assert_eq!(int(&bridge, "st_commits"), 2);
    let cards = format!("{:?}", cell(&bridge, "st_cards"));
    assert!(cards.contains("alpha"), "decoded Card list read back: {cards}");
    assert_eq!(requests.lock().unwrap().len(), 2, "1 POST + 1 GET total");

    // 3) Negative control: HTTP 500 error reply fails without incrementing st_commits.
    assert!(matches!(
        bridge.dispatch_typed(0, "Create", &[]),
        StepOutcome::Idle
    ));
    let err_req = seen_rx.recv_timeout(Duration::from_secs(5)).expect("error POST");
    assert!(err_req.starts_with("POST /api/cards "));
    reply_tx.send(("500 Internal Server Error", "boom")).unwrap();
    step_until(&mut bridge, Duration::from_secs(3), |b| !b.errors.is_empty());
    assert!(!bridge.errors.is_empty(), "500 must record an error");
    assert_eq!(int(&bridge, "st_commits"), 2, "500 must not commit");

    // 4) Negative control: close lane while in flight; late reply never lands.
    assert!(matches!(
        bridge.dispatch_typed(0, "Create", &[]),
        StepOutcome::Idle
    ));
    let late_req = seen_rx.recv_timeout(Duration::from_secs(5)).expect("late POST");
    assert!(late_req.starts_with("POST /api/cards "));
    bridge.close_session().expect("close");
    reply_tx.send(("200 OK", r#"{"id":2,"title":"late"}"#)).unwrap();
    bridge.reopen().expect("reopen");
    for _ in 0..15 {
        assert!(matches!(bridge.step(), StepOutcome::Idle));
    }
    assert_eq!(int(&bridge, "st_commits"), 2, "late reply after close dropped");
    assert!(matches!(
        bridge.dispatch_typed(0, "Bump", &[]),
        StepOutcome::Dispatched { .. }
    ));
    assert_eq!(int(&bridge, "bumps"), 2, "reopened instance stays responsive");
}

/// PLAN-1225 T-02 (D-1173-01): a single handler performing two consecutive
/// `.await` HTTP calls with JSON decoding (POST returning a record with
/// `[]str`, then GET returning `[]Card`) commits cleanly with zero duplicate
/// requests, and an HTTP 500 on the second `.await` rolls back cleanly.
#[test]
fn a_handler_with_two_consecutive_json_awaits_commits_once_and_rolls_back_on_error() {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if skip_if_unprepared() {
        return;
    }
    ui980::require_prepared();

    let dir = tempfile::tempdir().expect("tempdir");
    let proj = dir.path();
    std::fs::create_dir_all(proj.join("src/back")).unwrap();
    std::fs::create_dir_all(proj.join("src/front")).unwrap();
    std::fs::write(
        proj.join("src/back/api.at"),
        r#"pub type Card = {
    id: int
    title: str
    tags: []str
}

#[api(method = "GET", path = "/api/cards")]
pub fn all_cards() []Card {
    return []
}

#[api(method = "POST", path = "/api/cards")]
pub fn create_card(title str) Card {
    return Card { id: 1, title: title, tags: ["a"] }
}
"#,
    )
    .unwrap();
    std::fs::write(
        proj.join("src/front/board_store.at"),
        r#"use back.api: all_cards, create_card, Card

store BoardStore {
    model {
        var draft str = "alpha"
        var cards []Card = []
        var commits int = 0
    }
    msg { CreateAndLoad }
    on {
        .CreateAndLoad -> {
            let created = create_card(.draft).await
            .cards = all_cards().await
            .commits = .commits + 1
        }
    }
}
"#,
    )
    .unwrap();
    let app_at = proj.join("src/front/app.at");
    std::fs::write(
        &app_at,
        r#"use board_store: BoardStore

widget App {
    msg { CreateAndLoad }
    model { var dummy int = 0 }
    view {
        col {
            button "CreateAndLoad" { onclick: .CreateAndLoad }
        }
    }
    on {
        .CreateAndLoad -> { store.CreateAndLoad() }
    }
}
"#,
    )
    .unwrap();

    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind ephemeral port");
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(Mutex::new(Vec::<String>::new()));
    let (seen_tx, seen_rx) = mpsc::channel::<String>();
    let (reply_tx, reply_rx) = mpsc::channel::<(&'static str, &'static str)>();
    let recorded = requests.clone();
    std::thread::spawn(move || {
        while let Ok((mut stream, _)) = listener.accept() {
            let mut request = Vec::new();
            let mut buffer = [0u8; 2048];
            loop {
                match stream.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => {
                        request.extend_from_slice(&buffer[..count]);
                        let text = String::from_utf8_lossy(&request).into_owned();
                        if let Some(pos) = text.find("\r\n\r\n") {
                            let len = text[..pos]
                                .lines()
                                .find_map(|line| {
                                    let (k, v) = line.split_once(':')?;
                                    k.eq_ignore_ascii_case("content-length")
                                        .then(|| v.trim().parse::<usize>().ok())
                                        .flatten()
                                })
                                .unwrap_or(0);
                            if request.len() >= pos + 4 + len {
                                break;
                            }
                        }
                    }
                }
            }
            let head = String::from_utf8_lossy(&request)
                .lines()
                .next()
                .unwrap_or("")
                .to_string();
            recorded.lock().unwrap().push(head.clone());
            let _ = seen_tx.send(head);
            let Ok((status, body)) = reply_rx.recv() else {
                break;
            };
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });

    let prev_engine = std::env::var_os("AUTO_UI_ENGINE");
    std::env::set_var("AUTO_UI_ENGINE", "ac");
    let origin = format!("http://127.0.0.1:{port}");
    let rewrite = move |src: &str| src.replace("auto:back:", &origin);
    let load = NodeDesktopBridge::load_app(&app_at, 1, &rewrite);
    match prev_engine {
        Some(v) => std::env::set_var("AUTO_UI_ENGINE", v),
        None => std::env::remove_var("AUTO_UI_ENGINE"),
    }
    let mut bridge = load.expect("load app");
    bridge.open().expect("open");

    // First CreateAndLoad: POST 200 -> GET 200 -> commit once.
    assert!(matches!(
        bridge.dispatch_typed(0, "CreateAndLoad", &[]),
        StepOutcome::Idle
    ));
    let first = seen_rx.recv_timeout(Duration::from_secs(5)).expect("POST arrived");
    assert!(first.starts_with("POST /api/cards "), "got: {first}");
    reply_tx
        .send(("200 OK", r#"{"id":1,"title":"alpha","tags":["t1"]}"#))
        .unwrap();

    let second = {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let _ = bridge.step();
            if let Ok(req) = seen_rx.try_recv() {
                break req;
            }
            if !bridge.errors.is_empty() {
                panic!("errors before second GET: {:?}", bridge.errors);
            }
            assert!(std::time::Instant::now() < deadline, "GET arrived: Timeout");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    assert!(second.starts_with("GET /api/cards"), "got: {second}");
    reply_tx
        .send(("200 OK", r#"[{"id":1,"title":"alpha","tags":["t1"]}]"#))
        .unwrap();

    step_until(&mut bridge, Duration::from_secs(5), |b| {
        int(b, "st_commits") == 1 || !b.errors.is_empty()
    });
    assert!(
        bridge.errors.is_empty(),
        "errors after two consecutive awaits: {:?}",
        bridge.errors
    );
    assert_eq!(int(&bridge, "st_commits"), 1);
    let cards = format!("{:?}", cell(&bridge, "st_cards"));
    assert!(cards.contains("alpha") && cards.contains("t1"), "cards={cards}");
    assert_eq!(requests.lock().unwrap().len(), 2, "1 POST + 1 GET total");

    // Negative control: POST 200 then GET 500 -> rolls back without incrementing st_commits.
    assert!(matches!(
        bridge.dispatch_typed(0, "CreateAndLoad", &[]),
        StepOutcome::Idle
    ));
    let first_err = seen_rx.recv_timeout(Duration::from_secs(5)).expect("POST 2");
    assert!(first_err.starts_with("POST /api/cards "));
    reply_tx
        .send(("200 OK", r#"{"id":2,"title":"beta","tags":["t2"]}"#))
        .unwrap();
    let second_err = {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let _ = bridge.step();
            if let Ok(req) = seen_rx.try_recv() {
                break req;
            }
            if !bridge.errors.is_empty() {
                panic!("errors before second GET (neg): {:?}", bridge.errors);
            }
            assert!(std::time::Instant::now() < deadline, "GET 2 arrived: Timeout");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    assert!(second_err.starts_with("GET /api/cards"));
    reply_tx
        .send(("500 Internal Server Error", "boom"))
        .unwrap();
    step_until(&mut bridge, Duration::from_secs(5), |b| !b.errors.is_empty());
    assert!(!bridge.errors.is_empty(), "500 on second await must record error");
    assert_eq!(int(&bridge, "st_commits"), 1, "500 must roll back state");
}

#[test]
fn plan1225_015_notes_back_proxy_roundtrip() {
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let back_entry = manifest_dir.join("../../examples/ui/015-notes/src/back/api.at");
    let session = auto_ui_runtime::back_proxy::open_checked_file_session(
        auto_ui_runtime::back_proxy::SessionSpec {
            app_id: "p1225-015-notes".into(),
            back_entry,
        },
    )
    .expect("open 015-notes back session");

    let list_raw = auto_ui_runtime::back_proxy::native_json_for_tests(
        &session,
        "auto.http.get-json.v1",
        "/api/notes",
        None,
    )
    .expect("GET /api/notes");
    let notes: Vec<serde_json::Value> = serde_json::from_str(&list_raw).expect("valid JSON array");
    assert_eq!(notes.len(), 6, "expected 6 seed notes: {list_raw}");
    assert_eq!(notes[0]["pinned"], serde_json::json!(true), "pinned must be bool: {list_raw}");
    assert_eq!(notes[0]["tags"], serde_json::json!(["intro"]), "tags must be string array: {list_raw}");

    let created_raw = auto_ui_runtime::back_proxy::native_json_for_tests(
        &session,
        "auto.http.post-json.v1",
        "/api/notes",
        Some(r#"{"title":"","body":"","folder":""}"#),
    )
    .expect("POST /api/notes");
    let created: serde_json::Value = serde_json::from_str(&created_raw).expect("valid JSON object");
    assert_eq!(created["tags"], serde_json::json!([]), "created tags: {created_raw}");

    let list_after = auto_ui_runtime::back_proxy::native_json_for_tests(
        &session,
        "auto.http.get-json.v1",
        "/api/notes",
        None,
    )
    .expect("GET /api/notes after POST");
    let notes_after: Vec<serde_json::Value> =
        serde_json::from_str(&list_after).expect("valid JSON array after POST");
    assert_eq!(notes_after.len(), 7, "expected 7 notes after POST: {list_after}");
}

