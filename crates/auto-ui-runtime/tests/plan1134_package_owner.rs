//! PLAN-1134（T-02，D-1134-03）：受检包车道的**实例 owner**——同实例有事件在 HTTP 上
//! 在途期间，不联网的输入照常提交并提前出帧。
//!
//! 此前：`uses_http` 包的事件全部经单一在途槽派发，`live.update` 在整个更新（含等
//! Http）期间持有该实例 widget 的互斥锁；在途期间到达的输入只会得到
//! `Dropped(HttpBusy)`——不进台账的静默丢弃（025 真窗实测 22 次点击 0 次派发）。
//!
//! 现在每个实例有 owner 线程：在途期间后到的事件入队，由 owner 在挂起事件的段
//! 之间执行；续跑的挂起事件只提交自己的字段增量（挂起期间被改过的字段并发者胜出）。
//! 本文件钉住：
//! * 在途期间 `Bump`（不联网）提交并发布，`Load` 仍在途；
//! * 在途之后 `Load` 完成并发布，两者都在派发日志里（没有丢弃）；
//! * 挂起期间同字段被改写：`Load` 以 `Conflict` 结算，后写者的值保留；
//! * 台账里不再出现 `HttpBusy`；密集派发只会是 `Ok` 或 `Overloaded`，且计数相符。
//!
//! 需要按序跑（`--test-threads=1`）：用例共用进程级的 ui980 宿主。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/ui980.rs"]
mod ui980;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};

use auto_ui_runtime::ui::ace_node_desktop::{NodeDesktopBridge, ScriptStep, StepOutcome};
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;

const APP: &str = "use counter_store: CounterStore\n\
widget App {\n\
    \x20   msg { Init, Reload, Bump, Set }\n\
    \x20   model { var hits int = 0 }\n\
    \x20   view {\n\
    \x20       col {\n\
    \x20           text .store.count { }\n\
    \x20           text .hits { }\n\
    \x20           button \"reload\" { onclick: .Reload }\n\
    \x20           button \"bump\" { onclick: .Bump }\n\
    \x20           button \"set\" { onclick: .Set }\n\
    \x20       }\n\
    \x20   }\n\
    \x20   on {\n\
    \x20       .Init -> { store.Load() }\n\
    \x20       .Reload -> { store.Load() }\n\
    \x20       .Bump -> { .hits = .hits + 1 }\n\
    \x20       .Set -> { store.Set() }\n\
    \x20   }\n\
}\n\
";

/// 复审 R1 的形：挂起事件写**根部件自己的**模型字段（不是 store 字段），挂起期间被
/// 并发事件改写——并发者必须胜出并报 `Conflict`。
const APP_ROOT: &str = "use counter_store: CounterStore\n\
widget App {\n\
    \x20   msg { Init, Reload, Bump }\n\
    \x20   model {\n\
    \x20       var hits int = 0\n\
    \x20       var mark int = 0\n\
    \x20   }\n\
    \x20   view {\n\
    \x20       col {\n\
    \x20           text .store.count { }\n\
    \x20           text .hits { }\n\
    \x20           button \"reload\" { onclick: .Reload }\n\
    \x20           button \"bump\" { onclick: .Bump }\n\
    \x20       }\n\
    \x20   }\n\
    \x20   on {\n\
    \x20       .Init -> { store.Load() }\n\
    \x20       .Reload -> { .mark = 7\n\x20   store.Load() }\n\
    \x20       .Bump -> { .mark = 3\n\x20   .hits = .hits + 1 }\n\
    \x20   }\n\
}\n\
";

/// 025 的形：定时器每个周期发一个带 Http 的事件（请求被扣住 = 在途），其间有不联网
/// 的输入；`Stop` 关掉定时器以便把在途排空。
const APP_TIMER: &str = "use counter_store: CounterStore\n\
widget App {\n\
    \x20   msg { Init, Tick, Bump, Stop }\n\
    \x20   timer { Tick (every_ms: 100, when: .running) }\n\
    \x20   model {\n\
    \x20       var hits int = 0\n\
    \x20       var running bool = true\n\
    \x20   }\n\
    \x20   view {\n\
    \x20       col {\n\
    \x20           text .store.count { }\n\
    \x20           text .hits { }\n\
    \x20           button \"bump\" { onclick: .Bump }\n\
    \x20           button \"stop\" { onclick: .Stop }\n\
    \x20       }\n\
    \x20   }\n\
    \x20   on {\n\
    \x20       .Init -> { store.Load() }\n\
    \x20       .Tick -> { store.Load() }\n\
    \x20       .Bump -> { .hits = .hits + 1 }\n\
    \x20       .Stop -> { .running = false }\n\
    \x20   }\n\
}\n\
";

fn store(url: &str) -> String {
    format!(
        "store CounterStore {{\n\
        \x20   model {{\n\
        \x20       var count int = -2\n\
        \x20   }}\n\
        \x20   on {{\n\
        \x20       .Set -> {{ .count = 77 }}\n\
        \x20       .Load -> {{\n\
        \x20           try {{\n\
        \x20               let data = Http.get_json(\"{url}\")\n\
        \x20               .count = data.count\n\
        \x20           }} catch {{\n\
        \x20               .count = -1\n\
        \x20           }}\n\
        \x20       }}\n\
        \x20   }}\n\
}}\n"
    )
}

fn project(tag: &str, url: &str) -> PathBuf {
    project_with(tag, url, APP)
}

fn project_with(tag: &str, url: &str, app: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "p1134-owner-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    let front = root.join("src/front");
    std::fs::create_dir_all(&front).unwrap();
    std::fs::write(root.join("pac.at"), "name: \"app\"\nversion: \"1.0.0\"\n").unwrap();
    std::fs::write(front.join("app.at"), app).unwrap();
    std::fs::write(front.join("counter_store.at"), store(url)).unwrap();
    root
}

fn read_request(stream: &mut std::net::TcpStream) {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 1024];
    loop {
        let read = stream.read(&mut buffer).unwrap_or(0);
        if read == 0 {
            return;
        }
        bytes.extend_from_slice(&buffer[..read]);
        if bytes.ends_with(b"\n\r\n") || bytes.ends_with(b"\n\n") {
            return;
        }
    }
}

type Parked = Arc<Mutex<Vec<Sender<()>>>>;

/// 025 门闩的形：每个请求扣住 `hold` 后自动应答（应答体按请求次序取 `bodies`）。
fn latching_backend(bodies: &'static [&'static str], hold: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    std::thread::spawn(move || {
        for (request, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { continue };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
            read_request(&mut stream);
            std::thread::sleep(hold);
            let body = bodies[request.min(bodies.len() - 1)];
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
            let _ = stream.flush();
        }
    });
    base
}

fn open_app(root: &Path) -> NodeDesktopBridge {
    let mut bridge = NodeDesktopBridge::load_app(&root.join("src/front/app.at"), 1, &|source| source.to_string())
        .unwrap_or_else(|error| panic!("the app must load: {error}"));
    bridge.open().expect("open");
    bridge
}

/// 收到请求后扣住不放的后端：测试放行后才应答。第 n 个请求（从 0 起）的应答体是
/// `bodies` 的第 n 项，超出取最后一项。
fn holding_backend(bodies: &'static [&'static str]) -> (String, Parked) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let parked: Parked = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&parked);
    std::thread::spawn(move || {
        for (request, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { continue };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
            read_request(&mut stream);
            let (release, released) = channel::<()>();
            sink.lock().unwrap().push(release);
            let _ = released.recv();
            let body = bodies[request.min(bodies.len() - 1)];
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
            let _ = stream.flush();
        }
    });
    (base, parked)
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

/// 打开（`Init` 的请求由另一个线程放行），返回可点击的动作下标（消息 → target）。
fn open_held(root: &Path, held: &Parked) -> (NodeDesktopBridge, Vec<(String, usize)>) {
    let mut bridge = NodeDesktopBridge::load_app(&root.join("src/front/app.at"), 1, &|source| source.to_string())
        .unwrap_or_else(|error| panic!("the app must load: {error}"));
    std::thread::scope(|scope| {
        scope.spawn(|| release(held));
        bridge.open()
    })
    .expect("open");
    let targets = actions_of(&bridge);
    (bridge, targets)
}

/// 可点击动作（消息 → target）。
fn actions_of(bridge: &NodeDesktopBridge) -> Vec<(String, usize)> {
    let actions = bridge.evidence()["sessions"].as_array().unwrap().last().unwrap()["package_actions"][0]
        .as_array().unwrap().clone();
    actions.iter().map(|action| (action["message"].as_str().unwrap().to_owned(), action["target"].as_u64().unwrap() as usize)).collect()
}

fn int_state(bridge: &NodeDesktopBridge, field: &str) -> i64 {
    bridge.states(0).unwrap_or_else(|| panic!("instance 0 live")).into_iter()
        .find(|(name, _)| name == field)
        .map(|(_, value)| match value { AceStateValue::Int(i) => i as i64, other => panic!("{field} is not int: {other:?}") })
        .unwrap_or_else(|| panic!("field {field} present"))
}

fn target_of(targets: &[(String, usize)], message: &str) -> usize {
    targets.iter().find(|(name, _)| name == message).expect("reachable action").1
}

fn install(bridge: &mut NodeDesktopBridge, targets: &[(String, usize)], script: &[(usize, &str)]) {
    bridge.install_script(script.iter().map(|(tick, message)| (*tick, ScriptStep::Click { instance: 0, target: target_of(targets, message) })).collect());
}

/// 步进直到 `message` 的派发**累计发布 `count` 次**（或超时）。
fn step_until_count(bridge: &mut NodeDesktopBridge, message: &str, count: usize) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let outcome = bridge.step();
        if matches!(outcome, StepOutcome::Dispatched { ref msg, .. } if msg == message)
            && dispatched(bridge).iter().filter(|seen| seen.as_str() == message).count() >= count
        {
            return true;
        }
        if let StepOutcome::DispatchRefused(ref error) | StepOutcome::LaneError(ref error) = outcome {
            panic!("step refused while waiting for {message}: {error}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    if std::env::var("P1134_DEBUG").is_ok() {
        eprintln!("waiting for {message} x{count}: {:?} {:?}", bridge.dispatch_log, bridge.package_event_log());
    }
    false
}

fn dispatched(bridge: &NodeDesktopBridge) -> Vec<String> {
    bridge.dispatch_log.iter().map(|(_, msg, _)| msg.clone()).collect()
}

/// 步进直到该实例没有在途工作（owner 退出并被回收）。
fn step_until_idle(bridge: &mut NodeDesktopBridge) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while bridge.package_http_in_flight() && Instant::now() < deadline {
        let _ = bridge.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    !bridge.package_http_in_flight()
}

#[test]
fn input_commits_while_a_request_of_the_same_instance_is_in_flight() {
    ui980::require_prepared();
    let (base, held) = holding_backend(&[r#"{"count":5}"#]);
    let root = project("commit", &format!("{base}/api/data"));
    let (mut bridge, targets) = open_held(&root, &held);
    assert_eq!(int_state(&bridge, "st_count"), 5);
    // tick 1：`Reload`（请求被后端扣住）；tick 3、5：在途期间的 `Bump`（不联网）。
    install(&mut bridge, &targets, &[(1, "Reload"), (3, "Bump"), (5, "Bump")]);

    // `Bump` 必须在 `Reload` 仍在途时提交并发布。
    assert!(step_until_count(&mut bridge, "Bump", 1), "Bump must publish while Reload is in flight: {:?} {:?}", bridge.dispatch_log, bridge.errors);
    assert_eq!(int_state(&bridge, "hits"), 1);
    assert!(bridge.package_http_in_flight(), "Reload is still waiting");
    assert!(!dispatched(&bridge).contains(&"Reload".to_owned()), "Reload has not completed yet");

    // owner 仍在途时继续接纳第二次。
    assert!(step_until_count(&mut bridge, "Bump", 2));
    assert_eq!(int_state(&bridge, "hits"), 2);
    assert!(bridge.package_http_in_flight(), "Reload is still waiting");
    assert!(!dispatched(&bridge).contains(&"Reload".to_owned()), "Reload has not completed yet");

    // 放行：`Reload` 完成并发布；全部在日志里，没有静默丢弃。
    release(&held);
    assert!(step_until_count(&mut bridge, "Reload", 1), "Reload publishes after the reply: {:?}", bridge.dispatch_log);
    assert_eq!(int_state(&bridge, "st_count"), 5);
    assert_eq!(int_state(&bridge, "hits"), 2);
    assert_eq!(dispatched(&bridge), ["Bump", "Bump", "Reload"]);
    let log = bridge.package_event_log();
    assert!(log.iter().all(|(_, _, terminal)| terminal != "Dropped(HttpBusy)"), "no silent drop: {log:?}");
    assert!(log.iter().any(|(_, msg, terminal)| msg == "Reload" && terminal == "Ok"), "{log:?}");
    assert_eq!(log.iter().filter(|(_, msg, terminal)| msg == "Bump" && terminal == "Ok").count(), 2, "{log:?}");
    // owner 线程在最后一次结果之后才退出：回收发生在后续 step。
    assert!(step_until_idle(&mut bridge), "the owner exits once nothing is queued or parked");
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_field_rewritten_while_parked_keeps_the_concurrent_value_and_settles_as_conflict() {
    ui980::require_prepared();
    // `Init` 的应答是 5；`Reload` 的应答是 9（≠ 挂起前的值 5，才算本事件自己的写入）。
    let (base, held) = holding_backend(&[r#"{"count":5}"#, r#"{"count":9}"#]);
    let root = project("conflict", &format!("{base}/api/data"));
    let (mut bridge, targets) = open_held(&root, &held);
    install(&mut bridge, &targets, &[(1, "Reload"), (3, "Set")]);

    // 挂起期间同字段被 `Set` 改写。
    assert!(step_until_count(&mut bridge, "Set", 1));
    assert_eq!(int_state(&bridge, "st_count"), 77);
    assert!(bridge.package_http_in_flight());

    release(&held);
    assert!(step_until_count(&mut bridge, "Reload", 1));
    assert_eq!(int_state(&bridge, "st_count"), 77, "the concurrent writer wins over the parked handler's stale write");
    let log = bridge.package_event_log();
    let reloaded: Vec<_> = log.iter().filter(|(_, msg, _)| msg == "Reload").map(|(_, _, terminal)| terminal.clone()).collect();
    assert!(reloaded.iter().any(|terminal| terminal == "Conflict([\"st_count\"])"), "the parked handler settles as a conflict on the field it writes: {reloaded:?}");
    // 边界（具名）：挂起事件写入的值与挂起前**相同**时，按零变更处理——并发者的值
    // 保留、结算为 `Ok`（结果状态与冲突路径一致，只是终态标注不报 `Conflict`）。
    assert!(!bridge.package_http_in_flight() || step_until_idle(&mut bridge));
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn dense_dispatches_are_committed_or_overloaded_never_http_busy() {
    ui980::require_prepared();
    let (base, held) = holding_backend(&[r#"{"count":5}"#]);
    let root = project("dense", &format!("{base}/api/data"));
    let (mut bridge, targets) = open_held(&root, &held);

    install(&mut bridge, &targets, &[(1, "Reload")]);
    let _ = bridge.step();
    assert!(bridge.package_http_in_flight());

    // 20 次密集 `Bump`：不步进，直接派发——接纳的进 owner 队列。
    for _ in 0..20 {
        let _ = bridge.dispatch_typed(0, "Bump", &[]);
    }
    // 等全部 `Bump` 结算（`Reload` 仍在途）。
    let deadline = Instant::now() + Duration::from_secs(10);
    while bridge.package_event_log().iter().any(|(_, msg, terminal)| msg == "Bump" && terminal == "InFlight") && Instant::now() < deadline {
        let _ = bridge.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(bridge.package_http_in_flight(), "Reload is still waiting");
    release(&held);
    assert!(step_until_count(&mut bridge, "Reload", 1));

    let log = bridge.package_event_log();
    let bumps: Vec<_> = log.iter().filter(|(_, msg, _)| msg == "Bump").map(|(_, _, terminal)| terminal.clone()).collect();
    assert_eq!(bumps.len(), 20, "every dispatch is accounted for: {bumps:?}");
    let ok = bumps.iter().filter(|terminal| terminal.as_str() == "Ok").count();
    assert!(bumps.iter().all(|terminal| terminal == "Ok" || terminal == "Dropped(Overloaded)"), "same-message inputs are distinct intents, never merged away: {bumps:?}");
    assert_eq!(int_state(&bridge, "hits") as usize, ok, "the model counts exactly the committed events: {bumps:?}");
    // owner 队列上限 = 16（桥侧常量），含队首那个在途的 `Reload`：它必须排在后到的
    // `Bump` 前面（派发顺序 = 执行顺序），所以至少接纳 15 个 `Bump`。owner 若在派发
    // 期间已经处理掉一部分，接纳数会更多（实测 15–20，时序相关），故只断言下界。
    assert!(ok >= 15 && ok <= 20, "the owner queue admits at least cap-1 behind the in-flight event: {bumps:?}");
    assert_eq!(int_state(&bridge, "st_count"), 5, "{bumps:?}");
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn periodic_http_timer_events_all_settle_and_input_commits_between_them() {
    ui980::require_prepared();
    // 025 的形：定时器每 100ms 发一个带 Http 的 `Tick`，门闩把每个请求扣 400ms。
    let base = latching_backend(&[r#"{"count":5}"#], Duration::from_millis(400));
    let root = project_with("timer", &format!("{base}/api/data"), APP_TIMER);
    let mut bridge = open_app(&root);

    // 约 2 秒：`Tick` 一个接一个在途（每个约 500ms 完成）。
    let until = Instant::now() + Duration::from_millis(2000);
    while Instant::now() < until {
        let _ = bridge.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    let ticks_seen = bridge.package_event_log().iter().filter(|(_, msg, _)| msg == "Tick").count();
    assert!(ticks_seen >= 3, "the timer keeps firing: {:?}", bridge.package_event_log());

    // 在途期间的不联网输入。
    for _ in 0..5 {
        let _ = bridge.dispatch_typed(0, "Bump", &[]);
    }
    for _ in 0..60 {
        let _ = bridge.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    // 关掉定时器，等在途排空。
    let _ = bridge.dispatch_typed(0, "Stop", &[]);
    assert!(step_until_idle(&mut bridge), "everything drains once the timer stops: {:?}", bridge.package_event_ledger());

    let log = bridge.package_event_ledger();
    let stuck: Vec<_> = log.iter().filter(|(_, _, terminal, _)| terminal == "InFlight").collect();
    assert!(stuck.is_empty(), "no event may be left unsettled: {stuck:?} / {log:?}");
    let bumps: Vec<_> = log.iter().filter(|(_, msg, _, _)| msg == "Bump").map(|(_, _, terminal, latched)| (terminal.clone(), *latched)).collect();
    assert_eq!(bumps.len(), 5, "{bumps:?}");
    assert!(bumps.iter().all(|(terminal, _)| terminal == "Ok"), "{bumps:?}");
    assert!(bumps.iter().any(|(_, latched)| *latched), "at least one Bump was dispatched while a Tick was in flight: {bumps:?}");
    let ticks: Vec<_> = log.iter().filter(|(_, msg, _, _)| msg == "Tick").map(|(_, _, terminal, _)| terminal.clone()).collect();
    assert!(ticks.iter().all(|terminal| terminal == "Ok"), "{ticks:?}");
    assert_eq!(int_state(&bridge, "hits"), 5);
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

/// 025 实测形态（T-04 真窗 2026-11-26）：两个带 Http 的事件先后在途，其间一次不联网
/// 的写入（`SetFast`/`Pause`），之后再来的新事件**不得**把那次写入冲掉，在途的事件
/// 也必须全部结算。
#[test]
fn a_write_committed_during_in_flight_survives_later_events() {
    ui980::require_prepared();
    // 门闩：每个请求扣 1.5 秒后自动放行（两个 `Reload` 因此先后在途）。
    let base = latching_backend(&[r#"{"count":5}"#], Duration::from_millis(1500));
    let root = project("keep", &format!("{base}/api/data"));
    let mut bridge = open_app(&root);
    let targets = actions_of(&bridge);

    // 两个 `Reload` 先后在途，然后两次不联网的写入。
    install(&mut bridge, &targets, &[(1, "Reload"), (3, "Reload"), (5, "Bump"), (7, "Bump")]);
    let deadline = Instant::now() + Duration::from_secs(10);
    while dispatched(&bridge).iter().filter(|msg| msg.as_str() == "Bump").count() < 2 && Instant::now() < deadline {
        let _ = bridge.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(int_state(&bridge, "hits"), 2, "the write commits while both Reloads are in flight: {:?}", bridge.package_event_ledger());
    assert!(bridge.package_http_in_flight());

    // 等在途排空，再派发一个全新的不联网事件。
    assert!(step_until_idle(&mut bridge), "{:?}", bridge.package_event_ledger());
    let _ = bridge.dispatch_typed(0, "Bump", &[]);
    for _ in 0..40 {
        let _ = bridge.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(step_until_idle(&mut bridge));

    let log = bridge.package_event_ledger();
    let stuck: Vec<_> = log.iter().filter(|(_, _, terminal, _)| terminal == "InFlight").collect();
    assert!(stuck.is_empty(), "every in-flight event settles: {stuck:?} / {log:?}");
    assert_eq!(int_state(&bridge, "hits"), 3, "the write made during in-flight is not clobbered by later events: {log:?}");
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

/// 复审 R1（2026-11-27 独立复审复现 3/3）：挂起事件的写入落在根部件模型字段上时，
/// 并发者此前被静默覆盖且结算为 `Ok`。
#[test]
fn a_root_model_write_while_parked_keeps_the_concurrent_value() {
    ui980::require_prepared();
    let (base, held) = holding_backend(&[r#"{"count":5}"#, r#"{"count":9}"#]);
    let root = project_with("root", &format!("{base}/api/data"), APP_ROOT);
    let (mut bridge, targets) = open_held(&root, &held);
    install(&mut bridge, &targets, &[(1, "Reload")]);
    // 复审的形态：Reload 刚挂起就**直接**派发 Bump（不走脚本点击）。
    let _ = bridge.step();
    assert!(bridge.package_http_in_flight());
    let _ = bridge.dispatch_typed(0, "Bump", &[]);
    assert!(step_until_count(&mut bridge, "Bump", 1), "{:?}", bridge.package_event_ledger());
    assert_eq!(int_state(&bridge, "mark"), 3, "Bump commits while Reload is parked");
    assert!(bridge.package_http_in_flight());
    release(&held);
    assert!(step_until_count(&mut bridge, "Reload", 1));
    assert!(step_until_idle(&mut bridge));
    let log = bridge.package_event_ledger();
    assert_eq!(int_state(&bridge, "mark"), 3, "the concurrent write wins: {log:?}");
    assert_eq!(int_state(&bridge, "hits"), 1, "{log:?}");
    assert!(log.iter().any(|(_, msg, terminal, _)| msg == "Reload" && terminal == "Conflict([\"mark\"])"), "{log:?}");
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
