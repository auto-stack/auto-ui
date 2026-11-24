//! PLAN-116 T-03 / R-26：live 包车道的 HTTP。
//!
//! 020/030 的 `Init -> store.Load()` 里读后端（`Http.get_json("/api/media/scan")`）。
//! 桌面桥此前只给组件面车道装过 HTTP provider，live 包一执行到 `Http.get_json` 就以
//! `no http provider installed in this session lane` 失败，窗口打不开。
//!
//! 本文件用测试内的本地 HTTP 服务给出真实应答，钉住：
//! * 打开时的 `Init` 能等到应答（装载在宿主 worker 上执行，调用方只等待）；
//! * 后端不应答时 handler 的 `catch` 照常生效（失败不被吞掉，也不冒充成功）；
//! * 打开之后的派发**不阻塞调用线程**：立即回到调用方，应答到达后由 `step` 发布；
//! * 等待期间关闭会话即取消，迟到应答不会写回。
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

const PANEL: &str = "use counter_store: CounterStore\n\
widget Panel {\n\
    \x20   msg { Reload }\n\
    \x20   model { var draft int = 0 }\n\
    \x20   view {\n\
    \x20       col {\n\
    \x20           text .store.count { }\n\
    \x20           button \"reload\" { onclick: .Reload }\n\
    \x20       }\n\
    \x20   }\n\
    \x20   on { .Reload -> { CounterStore.Load() } }\n\
}\n";

const APP: &str = "use counter_store: CounterStore\n\
use panel: Panel\n\
widget App {\n\
    \x20   msg { Init }\n\
    \x20   model { var hits int = 0 }\n\
    \x20   view {\n\
    \x20       col {\n\
    \x20           Panel()\n\
    \x20       }\n\
    \x20   }\n\
    \x20   on { .Init -> { store.Load() } }\n\
}\n";

/// 020 `player_store.at` 的 `Load` 形：后端失败时落 `catch`（`-1`）。
fn store(url: &str) -> String {
    format!(
        "store CounterStore {{\n\
        \x20   model {{\n\
        \x20       var rows []str = []\n\
        \x20       var count int = -2\n\
        \x20   }}\n\
        \x20   on {{\n\
        \x20       .Load -> {{\n\
        \x20           try {{\n\
        \x20               let data = Http.get_json(\"{url}\")\n\
        \x20               .rows = data.entries ?? []\n\
        \x20               .count = .rows.len()\n\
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
        "p116-app-http-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let front = root.join("src/front");
    std::fs::create_dir_all(&front).unwrap();
    std::fs::write(root.join("pac.at"), "name: \"app\"\nversion: \"1.0.0\"\n").unwrap();
    std::fs::write(front.join("app.at"), APP).unwrap();
    std::fs::write(front.join("panel.at"), PANEL).unwrap();
    std::fs::write(front.join("counter_store.at"), store(url)).unwrap();
    root
}

fn load(root: &Path) -> NodeDesktopBridge {
    let app_at = root.join("src/front/app.at");
    NodeDesktopBridge::load_app(&app_at, 1, &|source| source.to_string())
        .unwrap_or_else(|error| panic!("the multi-unit app must load: {error}"))
}

fn int_state(bridge: &NodeDesktopBridge, field: &str) -> i64 {
    use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;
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

/// 读走一个请求的头部（到空行），返回首行。
fn read_request(stream: &mut std::net::TcpStream) -> String {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 1024];
    loop {
        let read = stream.read(&mut buffer).unwrap_or(0);
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..read]);
        // 头部结束：CRLF 行尾的 `\r\n\r\n`，或纯 LF 行尾的 `\n\n`——桌面宿主的
        // HTTP 客户端（PLAN-108）发的是后者。
        if bytes.ends_with(b"\n\r\n") || bytes.ends_with(b"\n\n") {
            break;
        }
    }
    String::from_utf8_lossy(&bytes).lines().next().unwrap_or_default().to_string()
}

fn respond(stream: &mut std::net::TcpStream, body: &str) {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

/// 一个始终应答的本地后端，返回它监听的 `http://127.0.0.1:<port>`。
fn answering_backend(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.expect("accept");
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let _ = read_request(&mut stream);
            respond(&mut stream, body);
        }
    });
    base
}

/// 收到请求后先不答的后端：每个请求的放行句柄进 `parked`，测试放行后才应答。
type Parked = Arc<Mutex<Vec<Sender<()>>>>;

fn holding_backend(body: &'static str) -> (String, Parked) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let parked: Parked = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&parked);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
            let _ = read_request(&mut stream);
            let (release, released) = channel::<()>();
            sink.lock().unwrap().push(release);
            // 放行或测试结束（句柄被丢弃）才应答。
            let _ = released.recv();
            respond(&mut stream, body);
        }
    });
    (base, parked)
}

/// 收到请求后直接断开、不应答的后端。
fn silent_backend() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.expect("accept");
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let _ = read_request(&mut stream);
            drop(stream);
        }
    });
    base
}

/// 放行一个被扣住的请求（最多等 5 秒）。
fn release(parked: &Parked) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Some(release) = parked.lock().unwrap().pop() {
            let _ = release.send(());
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the backend never received the request");
}

#[test]
fn init_reads_the_backend_through_the_host_http_lane() {
    ui980::require_prepared();
    let base = answering_backend(r#"{"entries":[1,2,3]}"#);
    let root = project("init", &format!("{base}/api/media/scan"));
    let mut bridge = load(&root);
    // 此前：open failed: http.client: no http provider installed in this session lane
    bridge.open().expect("open: Init waits for the scan reply");
    assert_eq!(int_state(&bridge, "st_count"), 3);
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_backend_that_does_not_answer_takes_the_handler_catch_arm() {
    ui980::require_prepared();
    let base = silent_backend();
    let root = project("silent", &format!("{base}/api/media/scan"));
    let mut bridge = load(&root);
    bridge.open().expect("open: a failed request is the handler's catch arm, not a failed mount");
    // `-1` 是 catch 分支，`-2` 是声明初值：说明请求真的发出过并失败了。
    assert_eq!(int_state(&bridge, "st_count"), -1);
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_dispatch_that_waits_for_a_reply_does_not_block_and_completes_through_step() {
    ui980::require_prepared();
    let (base, held) = holding_backend(r#"{"entries":[1,2]}"#);
    // 打开时 Init 也会发请求：先放行它。
    let root = project("dispatch", &format!("{base}/api/media/scan"));
    let mut bridge = load(&root);
    // `open` 在调用线程上等待 Init 的应答：后端在另一个线程放行。
    let opened = std::thread::scope(|scope| {
        // 后端在另一个线程上放行；`open` 在调用线程上等 Init 的应答。
        scope.spawn(|| release(&held));
        bridge.open()
    });
    opened.expect("open");
    assert_eq!(int_state(&bridge, "st_count"), 2);

    let actions = bridge.evidence()["sessions"].as_array().unwrap().last().unwrap()["package_actions"][0]
        .as_array().unwrap().clone();
    let target = actions.iter()
        .find(|action| action["message"] == "Reload")
        .expect("the reload button is a reachable action")["target"]
        .as_u64().unwrap() as usize;
    bridge.install_script(vec![(1, ScriptStep::Click { instance: 0, target })]);

    // 第一步：点击被取走并开始执行；后端扣住不应答 → 调用线程立即回来。
    let started = Instant::now();
    let _ = bridge.step();
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "a dispatch waiting for a reply must not block the caller"
    );
    assert!(bridge.package_http_in_flight(), "the reload is waiting on its worker");
    // 在途期间：后续 step 不派发任何东西。
    for _ in 0..5 {
        assert!(matches!(bridge.step(), StepOutcome::Idle), "nothing runs while the worker holds the mount");
    }
    assert!(!bridge.script_settled(), "settling waits for the reply");
    assert!(!bridge.dispatch_log.iter().any(|(_, msg, _)| msg == "Reload"));

    // 放行后：由 step 收完成并发布。
    release(&held);
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut published = false;
    while Instant::now() < deadline {
        if let StepOutcome::Dispatched { ref msg, .. } = bridge.step() {
            if msg == "Reload" {
                published = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(published, "the reply is published through step: {:?}", bridge.dispatch_log);
    assert_eq!(int_state(&bridge, "st_count"), 2);
    assert!(!bridge.package_http_in_flight());
    assert!(bridge.script_settled());
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn closing_while_a_reply_is_pending_cancels_the_operation() {
    ui980::require_prepared();
    let (base, held) = holding_backend(r#"{"entries":[1,2,3]}"#);
    let root = project("close", &format!("{base}/api/media/scan"));
    let mut bridge = load(&root);
    let opened = std::thread::scope(|scope| {
        // 后端在另一个线程上放行；`open` 在调用线程上等 Init 的应答。
        scope.spawn(|| release(&held));
        bridge.open()
    });
    opened.expect("open");
    let actions = bridge.evidence()["sessions"].as_array().unwrap().last().unwrap()["package_actions"][0]
        .as_array().unwrap().clone();
    let target = actions.iter()
        .find(|action| action["message"] == "Reload")
        .expect("the reload button is a reachable action")["target"]
        .as_u64().unwrap() as usize;
    bridge.install_script(vec![(1, ScriptStep::Click { instance: 0, target })]);
    let _ = bridge.step();
    assert!(bridge.package_http_in_flight());

    // 关闭：取消在途操作并等 worker 停下；会话标记为已关。
    let closed_at = Instant::now();
    bridge.close_session().expect("close cancels the waiting operation");
    assert!(closed_at.elapsed() < Duration::from_secs(5), "close does not wait for the reply");
    assert!(!bridge.package_http_in_flight());
    assert!(!bridge.dispatch_log.iter().any(|(_, msg, _)| msg == "Reload"), "nothing of it is published");
    // 放行被取消的请求，让后端线程收尾。
    release(&held);
    let _ = std::fs::remove_dir_all(&root);
}
