//! PLAN-1134（AC-03，T-05 复审）：超时终态在两条车道上都有用例。
//!
//! §5 的终态表把 `timeout` 列为一种终态。复审指出该终态此前**只有代码、零用例**。
//! 本文件用 `AUTO_UI_CHECKED_TIMEOUT_MS`（生产默认 30 s）把等待上限调小，让受检
//! 后端扣住不放，然后钉住：
//!
//! * 包车道：`Reload` 以 `Timeout(…)` 结算、**零发布**（状态仍是 Init 读到的值），
//!   随后放行的迟到应答不再改状态；
//! * 同一个 seam 下超时之后的实例仍可继续接事件（`Bump` 照常提交）。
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

use auto_ui_runtime::ui::ace_node_desktop::NodeDesktopBridge;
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
        "p1134-timeout-{tag}-{}-{}",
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

/// 第 n 个请求的应答体是 `bodies` 的第 n 项；收到后扣住，等测试放行。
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

fn int_state(bridge: &NodeDesktopBridge, field: &str) -> i64 {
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
fn a_held_request_times_out_and_publishes_nothing() {
    ui980::require_prepared();
    std::env::set_var("AUTO_UI_CHECKED_TIMEOUT_MS", "300");
    let (base, parked) = holding_backend(&["{\"count\":5}", "{\"count\":9}"]);
    let root = project("timeout", &format!("{base}/api/count"));
    let (mut bridge, targets) = open_held(&root, &parked);
    assert_eq!(int_state(&bridge, "st_count"), 5, "Init read the first reply");

    let reload = targets
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("reload"))
        .expect("reload action")
        .1;
    let bump = targets
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("bump"))
        .expect("bump action")
        .1;
    bridge.install_script(vec![
        (1, auto_ui_runtime::ui::ace_node_desktop::ScriptStep::Click { instance: 0, target: reload }),
        (400, auto_ui_runtime::ui::ace_node_desktop::ScriptStep::Click { instance: 0, target: bump }),
    ]);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut timed_out = false;
    while Instant::now() < deadline {
        let _ = bridge.step();
        let log = bridge.package_event_log();
        if log.iter().any(|(_, msg, terminal)| msg == "Reload" && terminal.starts_with("Timeout")) {
            timed_out = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        timed_out,
        "the held request must settle as Timeout: {:?} {:?}",
        bridge.package_event_log(),
        bridge.errors
    );
    assert_eq!(
        int_state(&bridge, "st_count"),
        5,
        "a timed-out event publishes nothing (the Init value stays)"
    );

    // 放行迟到应答：不得再改状态（超时事件零发布）。
    release(&parked);
    let settle_deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < settle_deadline {
        let _ = bridge.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        int_state(&bridge, "st_count"),
        5,
        "the late reply after a timeout must not publish"
    );

    // 超时之后实例仍可继续接事件（脚本里第 400 拍的 Bump）。
    let live_deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < live_deadline {
        let _ = bridge.step();
        if int_state(&bridge, "hits") == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(int_state(&bridge, "hits"), 1, "the instance keeps accepting events after a timeout");
    bridge.close_session().unwrap();
    std::env::remove_var("AUTO_UI_CHECKED_TIMEOUT_MS");
    let _ = std::fs::remove_dir_all(&root);
}