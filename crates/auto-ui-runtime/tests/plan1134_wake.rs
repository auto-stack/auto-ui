//! PLAN-1134（D-1134-07）：空闲宿主由**完成唤醒**，不是靠每拍轮询。
//!
//! 此前两条车道都只能在宿主下一次 `step()` 里 `poll_http_*` 才发现结果；V-01
//! 写的"空闲宿主在完成时被唤醒"没有实现。现在请求落地（组件车道的 job 线程）
//! 与包车道 owner 交出结果时都会 `notify_backend_completion()`，桌面的 iced
//! 订阅据此立刻走一拍。本文件钉住包车道的链路：
//!
//! * 请求在途期间**一次都不 step**，唤醒计数仍然前进（没有轮询也有信号）；
//! * 放行后同样不 step，唤醒再次前进；
//! * 由这次唤醒触发的一步就把结果落账（`count` 变成后端的值），即"空闲 →
//!   完成 → 呈现"里那一拍确实是被唤醒推出来的。
//!
//! 需要按序跑（`--test-threads=1`）：用例共用进程级的 ui980 宿主。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/ui980.rs"]
mod ui980;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use auto_ui_runtime::ui::ace_node_desktop::{backend_wake_count, NodeDesktopBridge, ScriptStep};
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;

const APP: &str = "use counter_store: CounterStore\n\
widget App {\n\
    \x20   msg { Init, Reload, Bump }\n\
    \x20   model { var hits int = 0 }\n\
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
    \x20       .Reload -> { store.Load() }\n\
    \x20       .Bump -> { .hits = .hits + 1 }\n\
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
    let root = std::env::temp_dir().join(format!(
        "p1134-wake-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    let front = root.join("src/front");
    std::fs::create_dir_all(&front).unwrap();
    std::fs::write(root.join("pac.at"), "name: \"app\"\nversion: \"1.0.0\"\n").unwrap();
    std::fs::write(front.join("app.at"), APP).unwrap();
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

type Parked = Arc<Mutex<Vec<std::sync::mpsc::Sender<()>>>>;

/// 收到请求就扣住，测试放行后才应答；第 n 个请求的应答体是 `bodies` 的第 n 项
/// （超出取最后一项）。不同应答体让“唤醒那一拍真的结算了”可观察。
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
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if let Some(release) = parked.lock().unwrap().pop() {
            let _ = release.send(());
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the backend never received the request");
}

fn actions_of(bridge: &NodeDesktopBridge) -> Vec<(String, usize)> {
    let actions = bridge.evidence()["sessions"].as_array().unwrap().last().unwrap()["package_actions"][0]
        .as_array()
        .unwrap()
        .clone();
    actions
        .iter()
        .map(|action| {
            (
                action["message"].as_str().unwrap().to_owned(),
                action["target"].as_u64().unwrap() as usize,
            )
        })
        .collect()
}

fn open_held(root: &Path, held: &Parked) -> (NodeDesktopBridge, Vec<(String, usize)>) {
    let mut bridge = NodeDesktopBridge::load_app(&root.join("src/front/app.at"), 1, &|source| {
        source.to_string()
    })
    .unwrap_or_else(|error| panic!("the app must load: {error}"));
    std::thread::scope(|scope| {
        scope.spawn(|| release(held));
        bridge.open()
    })
    .expect("open");
    let targets = actions_of(&bridge);
    (bridge, targets)
}

/// 不 step，只等唤醒计数超过 `target`（超过时返回 true）。
fn wait_for_wakes(target: u64, budget: Duration) -> bool {
    let deadline = Instant::now() + budget;
    while Instant::now() < deadline {
        if backend_wake_count() >= target {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    backend_wake_count() >= target
}

fn count_of(bridge: &NodeDesktopBridge, field: &str) -> i64 {
    bridge
        .states(0)
        .unwrap_or_else(|| panic!("instance 0 live"))
        .into_iter()
        .find(|(name, _)| name == field)
        .map(|(_, value)| match value {
            AceStateValue::Int(i) => i as i64,
            other => panic!("{field} is not int: {other:?}"),
        })
        .unwrap_or_else(|| panic!("field {field} present"))
}

#[test]
fn the_package_owner_wakes_the_idle_host_when_a_reply_lands() {
    ui980::require_prepared();
    let (base, parked) = holding_backend(&["{\"count\":5}", "{\"count\":9}"]);
    let root = project("owner", &format!("{base}/api/count"));
    let (mut bridge, targets) = open_held(&root, &parked);
    assert_eq!(count_of(&bridge, "st_count"), 5, "Init reads the backend");

    // 点 reload：派发要一次 step，之后请求在途。
    let reload = targets
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("reload") || name == "St_Reload")
        .expect("reload action")
        .1;
    bridge.install_script(vec![(1, ScriptStep::Click { instance: 0, target: reload })]);
    let mut started = false;
    for _ in 0..200 {
        let _ = bridge.step();
        if bridge.package_http_in_flight() {
            started = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(started, "the reload event must start its request: {:?}", bridge.errors);

    // 在途期间**不 step**：先让派发这些拍自己的记账落定，再取基线。
    std::thread::sleep(Duration::from_millis(100));
    let baseline = backend_wake_count();
    release(&parked);
    assert!(
        wait_for_wakes(baseline + 1, Duration::from_secs(30)),
        "the landed reply must wake the idle host without any step (wakes {} -> {})",
        baseline,
        backend_wake_count()
    );

    // 唤醒之后（不再有任何等待）的步进把结果落账：整段都在毫秒级，靠的是
    // 完成信号，不是计时器。
    let settled = {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut seen = None;
        while Instant::now() < deadline {
            let _ = bridge.step();
            if count_of(&bridge, "st_count") == 9 {
                seen = Some(Instant::now());
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        seen
    };
    assert!(
        settled.is_some(),
        "the woken step(s) must settle the new reply (Init read 5, the reload answers 9); still {}",
        count_of(&bridge, "st_count")
    );
    // owner 的回收可以落在后续拍（与"落账"不是同一件事）。
    let deadline = Instant::now() + Duration::from_secs(10);
    while bridge.package_http_in_flight() && Instant::now() < deadline {
        let _ = bridge.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!bridge.package_http_in_flight(), "the owner is reaped once nothing is queued");
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_idle_host_with_no_in_flight_work_is_not_woken() {
    ui980::require_prepared();
    let (base, parked) = holding_backend(&["{\"count\":3}"]);
    let root = project("idle", &format!("{base}/api/count"));
    let (bridge, _) = open_held(&root, &parked);
    let baseline = backend_wake_count();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        backend_wake_count(),
        baseline,
        "an idle host with nothing in flight must not be woken (wakes are signals, not a tick)"
    );
    assert_eq!(count_of(&bridge, "st_count"), 3);
}