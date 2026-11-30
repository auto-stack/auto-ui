//! PLAN-133 T-02/T-03：桌面受管 VM 后端独立进程（V-01～V-04）。
//!
//! 真实链路：`DesktopBackends::start_with`（生产启动器，显式执行件 = 预编译
//! `auto-ui-tool`，`CARGO_BIN_EXE_*` 绑定）为显式 `back_process: "managed"` 的
//! App 起**独立子进程**（`--internal-vm-http-server`），执行真实 `src/back/api.at`；
//! 依赖 daemon 是测试内受控 loopback 服务，只在合法凭据下写出业务回执。
//! 断言落在真实 POST、daemon 副作用、监听 PID、路由文件与回收。
//!
//! 平台：Windows（监听身份经 `netstat -ano` 核对）。同一进程内用例共享 cwd
//! 与环境变量，经 `SERIAL` 串行。
#![cfg(windows)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TOOL_EXE: &str = env!("CARGO_BIN_EXE_auto-ui-tool");

const CRED_ALPHA: &str = "cred-alpha-0123456789abcdef";
const CRED_BETA: &str = "cred-beta-fedcba9876543210";
/// 宿主进程里预先存在的同名继承值——负控：任何子进程都不得看到它。
const INHERITED_CRED: &str = "inherited-0123456789abcdef";
const INHERITED_URL: &str = "http://127.0.0.1:9";
const CRED_ENV: &str = "DL_FP_CRED";
const OTHER_CRED_ENV: &str = "DL_OTHER_FP_CRED";

static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
static SCRATCH_ROOT: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

struct Scratch {
    root: PathBuf,
    original_dir: PathBuf,
    saved: Vec<(String, Option<std::ffi::OsString>)>,
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for (key, value) in &self.saved {
            match value {
                Some(value) => unsafe { std::env::set_var(key, value) },
                None => unsafe { std::env::remove_var(key) },
            }
        }
        unsafe { std::env::remove_var("AUTO_OS_ROOT") };
        let _ = std::env::set_current_dir(&self.original_dir);
    }
}

/// 串行占用 + 切 cwd 到 `<root>/work`（manifest 根 = `../auto-os`）+ 记录
/// 并清理本文件触及的宿主环境键。
fn scratch(tag: &str) -> Scratch {
    let guard = SERIAL.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let base = SCRATCH_ROOT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get_or_insert_with(|| {
            let dir = std::env::temp_dir().join(format!(
                "autoui-133-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            dir
        })
        .clone();
    let root = base.join(tag);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("work")).unwrap();
    std::fs::create_dir_all(root.join("auto-os")).unwrap();
    let original_dir = std::env::current_dir().unwrap();
    let touched = [
        CRED_ENV,
        OTHER_CRED_ENV,
        "DL_ALPHA_DAEMON",
        "DL_BETA_DAEMON",
        "DL_TENANT",
        "AUTO_HTTP_PORT",
        "AUTO_HTTP_BASE",
        "AUTO_OS_ROOT",
    ];
    let saved = touched
        .iter()
        .map(|key| (key.to_string(), std::env::var_os(key)))
        .collect();
    unsafe {
        std::env::set_var("AUTO_OS_ROOT", root.join("auto-os"));
        for key in touched.iter().filter(|key| **key != "AUTO_OS_ROOT") {
            std::env::remove_var(key);
        }
    }
    std::env::set_current_dir(root.join("work")).unwrap();
    Scratch {
        root,
        original_dir,
        saved,
        _guard: guard,
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn escape_json(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "\\\\")
}

/// App 根：pac + 真实 `src/back/api.at`。后端把宿主投递的地址/租户/凭据原样
/// 用于向 daemon 发 POST，并回传 daemon 的业务回执（或连接失败）。
fn write_app(root: &Path, id: &str, daemon: &str, port: u16, api_body: &str) -> PathBuf {
    let app = root.join("apps").join(id);
    std::fs::create_dir_all(app.join("src/back")).unwrap();
    std::fs::write(
        app.join("pac.at"),
        format!(
            "name: \"{id}\"\nversion: \"0.1.0\"\nscene: \"ui\"\nrender: \"vue\"\napi: \"vm\"\n\
             back_port: {port}\nback_process: \"managed\"\ndaemon: \"{daemon}\"\n"
        ),
    )
    .unwrap();
    let env_key = format!("{}_DAEMON", daemon.to_uppercase().replace('-', "_"));
    let api = format!(
        r#"
fn daemon_url() str {{
    let u = Env.get("{env_key}")
    if u != "" {{
        return u
    }}
    return "{INHERITED_URL}"
}}

#[api(method = "POST", path = "/api/grant")]
pub fn grant() str {{
    let cred = Env.get("{CRED_ENV}")
    try {{
        let res = http.request("POST", daemon_url() + "/grant").header("Authorization", cred).header("X-Tenant", Env.get("DL_TENANT")).body("{{}}").timeout(8000).send()
        return res.body()
    }} catch {{
        return "{{\"ok\":false,\"error\":\"service_unreachable\"}}"
    }}
}}
{api_body}"#
    );
    std::fs::write(app.join("src/back/api.at"), api).unwrap();
    app
}

fn write_output(root: &Path, apps: &[(String, PathBuf, u16)]) -> PathBuf {
    let output = root.join("output");
    std::fs::create_dir_all(&output).unwrap();
    let _ = std::fs::remove_file(output.join("desktop-proxies.json"));
    let rows: Vec<serde_json::Value> = apps
        .iter()
        .map(|(id, app_root, port)| {
            let backend = auto_ui_tools::desktop_backends::DesktopBackend::read(id, app_root)
                .unwrap()
                .unwrap();
            assert!(backend.managed_process(), "{id} must select the managed mode");
            assert_eq!(backend.port, *port);
            serde_json::to_value(&backend).unwrap()
        })
        .collect();
    std::fs::write(
        output.join("desktop-backends.json"),
        serde_json::to_string(&rows).unwrap(),
    )
    .unwrap();
    output
}

/// manifest：每个 daemon 条目带 `host.env` literal + `host.credential` 受管引用。
fn write_manifest(root: &Path, daemons: &[(&str, u16)], interface: &str) {
    let entries: Vec<String> = daemons
        .iter()
        .map(|(id, port)| {
            format!(
                r#"{{"id":"{id}","repo":"../apps/{id}","daemon":{{
                    "port": {port},
                    "health_interface": "{interface}",
                    "ready_timeout_ms": 3000,
                    "host": {{
                        "env": {{"DL_TENANT": "tenant-{id}"}},
                        "credential": {{"env": "{CRED_ENV}", "path": "{}", "principal": "{id}", "field": "cred"}}
                    }}
                }}}}"#,
                escape_json(&root.join("fp-policy.json"))
            )
        })
        .collect();
    std::fs::write(
        root.join("auto-os/apps.manifest"),
        format!(r#"{{"apps":[{}]}}"#, entries.join(",")),
    )
    .unwrap();
}

fn write_policy(root: &Path, entries: &[(&str, &str)]) {
    let rows: Vec<String> = entries
        .iter()
        .map(|(principal, cred)| format!(r#"{{"principal":"{principal}","cred":"{cred}","operations":[],"book_scopes":[]}}"#))
        .collect();
    std::fs::write(
        root.join("fp-policy.json"),
        format!(r#"{{"entries":[{}]}}"#, rows.join(",")),
    )
    .unwrap();
}

/// 受控本机 daemon：`GET /api/health` 按给定接口名应答；`POST /grant` 只在
/// `Authorization` 命中已登记凭据时写出业务回执（并记入 `receipts.log`），
/// 每次尝试（含拒绝）记入 `attempts.log`——凭据隔离的可观察副作用。
struct Daemon {
    port: u16,
    stop: Arc<AtomicBool>,
    receipts: PathBuf,
    attempts: PathBuf,
}

impl Daemon {
    fn start(root: &Path, creds: &[(&str, &str)], interface: &'static str) -> Daemon {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let receipts = root.join(format!("receipts-{port}.log"));
        let attempts = root.join(format!("attempts-{port}.log"));
        let known: Vec<(String, String)> = creds
            .iter()
            .map(|(label, cred)| (label.to_string(), cred.to_string()))
            .collect();
        let (thread_stop, thread_receipts, thread_attempts) =
            (stop.clone(), receipts.clone(), attempts.clone());
        std::thread::spawn(move || {
            while !thread_stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    // 每连接一线程：宿主探测用的是连接池客户端（连接保持
                    // 打开），单线程串行服务会被闲置连接占住。
                    Ok((stream, _)) => {
                        let (known, receipts, attempts) =
                            (known.clone(), thread_receipts.clone(), thread_attempts.clone());
                        std::thread::spawn(move || {
                            serve_daemon(stream, interface, &known, &receipts, &attempts)
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        Daemon {
            port,
            stop,
            receipts,
            attempts,
        }
    }

    fn alive(&self) -> bool {
        http(&format!("http://127.0.0.1:{}", self.port), "GET", "/api/health", &[], None)
            .is_some()
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn serve_daemon(
    mut stream: TcpStream,
    interface: &str,
    known: &[(String, String)],
    receipts: &Path,
    attempts: &Path,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_nodelay(true);
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    let header = |name: &str| {
        request
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
    };
    if request.method == "GET" && request.path == "/api/health" {
        respond(
            &mut stream,
            200,
            &format!(r#"{{"interface":"{interface}","status":"ok"}}"#),
        );
        return;
    }
    if request.method == "POST" && request.path == "/grant" {
        let cred = header("authorization").unwrap_or_default();
        let tenant = header("x-tenant").unwrap_or_default();
        let verdict = known
            .iter()
            .find(|(_, known)| known == &cred)
            .map(|(label, _)| label.clone());
        append_line(
            attempts,
            &format!("{} tenant={tenant}", verdict.clone().unwrap_or_else(|| "DENIED".into())),
        );
        match verdict {
            Some(label) => {
                // 业务回执只写主体与租户——凭据值本身不落盘。
                append_line(receipts, &format!("grant {label} tenant={tenant}"));
                respond(&mut stream, 200, &format!(r#"{{"ok":true,"principal":"{label}"}}"#));
            }
            None => respond(&mut stream, 403, r#"{"ok":false,"error":"forbidden"}"#),
        }
        return;
    }
    respond(&mut stream, 404, "{}");
}

fn append_line(path: &Path, line: &str) {
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    #[allow(dead_code)]
    body: Vec<u8>,
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(at) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
    };
    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = head.lines();
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_string();
    let path = first.next()?.to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim().to_string(), value.trim().to_string()))
        .collect();
    let length: usize = headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);
    let mut body = buffer[header_end + 4..].to_vec();
    while body.len() < length {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    Some(Request {
        method,
        path,
        headers,
        body,
    })
}

fn respond(stream: &mut TcpStream, status: u16, body: &str) {
    let _ = stream.write_all(
        format!(
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    );
}

/// 一次真实 HTTP 请求（`Connection: close`），返回 (status, body)。
fn http(base: &str, method: &str, path: &str, headers: &[(&str, &str)], body: Option<&str>) -> Option<(u16, String)> {
    let address = base.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    let body = body.unwrap_or("");
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {address}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (key, value) in headers {
        request.push_str(&format!("{key}: {value}\r\n"));
    }
    stream.write_all(format!("{request}\r\n{body}").as_bytes()).ok()?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).ok()?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, body) = text.split_once("\r\n\r\n")?;
    let status = head.split_whitespace().nth(1)?.parse().ok()?;
    let body = body
        .strip_prefix("HTTP/1.1 100")
        .map(|rest| rest.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or(rest))
        .unwrap_or(body);
    Some((status, body.to_string()))
}

/// `#[api] -> str` 的 VM 应答把返回串再编码为一层 JSON 字符串（既有运输
/// 行为）——回执主体按需解一层再取 `principal`。
fn receipt_principal(body: &str) -> serde_json::Value {
    let parsed: serde_json::Value = serde_json::from_str(body).expect("receipt is JSON");
    let object = match parsed {
        serde_json::Value::String(inner) => {
            serde_json::from_str(&inner).expect("inner receipt is JSON")
        }
        other => other,
    };
    object["principal"].clone()
}

fn post_grant(port: u16) -> (u16, String) {
    http(
        &format!("http://127.0.0.1:{port}"),
        "POST",
        "/api/grant",
        &[("Content-Type", "application/json")],
        Some("{}"),
    )
    .unwrap_or_else(|| panic!("backend on {port} did not answer"))
}

/// 监听该端口的进程 PID（`netstat -ano`）；受管后端只绑 loopback。
fn listening_pid(port: u16) -> Option<u32> {
    let output = std::process::Command::new("netstat")
        .args(["-ano", "-p", "TCP"])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find(|line| {
            matches!(
                line.split_whitespace().nth(1),
                Some(local) if local == &format!("127.0.0.1:{port}")
            )
                && line.contains("LISTENING")
        })?
        .split_whitespace()
        .last()?
        .parse()
        .ok()
}

fn port_open(port: u16) -> bool {
    TcpStream::connect_timeout(
        &format!("127.0.0.1:{port}").parse().unwrap(),
        Duration::from_millis(300),
    )
    .is_ok()
}

fn wait_closed(port: u16) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while port_open(port) {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    true
}

fn routes(output: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(output.join("desktop-proxies.json")).unwrap())
        .unwrap()
}

fn start(output: &Path) -> auto_val::AutoResult<auto_ui_tools::desktop_backends::DesktopBackends> {
    auto_ui_tools::desktop_backends::DesktopBackends::start_with(output, Path::new(TOOL_EXE))
}

/// V-01 / AC-01：一个受管子进程 PID、App 独立端口、正确路由、健康版本与
/// 真实 POST；daemon 只在合法凭据下写出业务回执。
#[test]
fn v01_managed_vm_backend_serves_real_api_from_its_own_process() {
    let started = Instant::now();
    let scratch = scratch("v01");
    let policy = [
        ("dl-alpha", CRED_ALPHA),
        ("dl-beta", CRED_BETA),
    ];
    write_policy(&scratch.root, &policy);
    let daemon = Daemon::start(&scratch.root, &policy, "dl.fpack/1");
    write_manifest(&scratch.root, &[("dl-alpha", daemon.port)], "dl.fpack/1");
    let port = free_port();
    let app = write_app(&scratch.root, "dl-alpha", "dl-alpha", port, "");
    let output = write_output(&scratch.root, &[("dl-alpha".into(), app, port)]);

    let backends = start(&output).expect("managed VM backend starts");
    let managed = &backends.managed_backends()[0];
    assert_eq!((managed.app_id.as_str(), managed.port), ("dl-alpha", port));
    assert_ne!(managed.pid, std::process::id(), "the backend is a separate process");
    assert_eq!(listening_pid(port), Some(managed.pid), "the listener is the spawned child");
    let (status, body) = http(
        &format!("http://127.0.0.1:{port}"),
        "GET",
        "/__auto/health/ready",
        &[],
        None,
    )
    .expect("health answers");
    // service 模式：Ready 翻转后健康面 200 并带服务身份（监听地址/档位）。
    assert_eq!(status, 200, "health status {status}: {body}");
    let identity: serde_json::Value = serde_json::from_str(&body).unwrap();
    eprintln!("[plan133] health identity: {identity}");
    assert_eq!(identity["profile"], "development", "{body}");
    assert!(
        identity.to_string().contains(&format!("127.0.0.1:{port}")),
        "identity names the bound loopback address: {body}"
    );

    let (status, body) = post_grant(port);
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        receipt_principal(&body),
        "dl-alpha",
        "the receipt comes from the daemon: {body}"
    );
    let receipts = std::fs::read_to_string(&daemon.receipts).unwrap();
    assert_eq!(receipts.trim(), "grant dl-alpha tenant=tenant-dl-alpha", "non-secret literal is delivered too");

    // 发布的路由 = `/apps/<id>/api/...` → `<target>/api/...`（strip），与
    // Rust 后端同形；只含 URL 与路由标识。
    let routes = routes(&output);
    assert_eq!(
        routes,
        serde_json::json!([{ "id": "dl-alpha", "target": format!("http://127.0.0.1:{port}"), "strip": true }]),
        "only URL + route identity are published"
    );
    drop(backends);
    assert!(wait_closed(port), "desktop close reclaims the owned backend");
    assert!(daemon.alive(), "the daemon outlives the desktop");
    eprintln!("[plan133] v01 elapsed {:.3}s", started.elapsed().as_secs_f64());
}

/// V-02 / AC-02：两个 App 不同受管配置 → 两个独立后端 PID，各自命中授权回执；
/// 宿主同名继承 env（地址/凭据/租户）不得进入任一子进程；路由不含凭据。
#[test]
fn v02_two_apps_get_isolated_managed_configuration() {
    let started = Instant::now();
    let scratch = scratch("v02");
    let policy = [("dl-alpha", CRED_ALPHA), ("dl-beta", CRED_BETA)];
    write_policy(&scratch.root, &policy);
    let daemon = Daemon::start(&scratch.root, &policy, "dl.fpack/1");
    write_manifest(
        &scratch.root,
        &[("dl-alpha", daemon.port), ("dl-beta", daemon.port)],
        "dl.fpack/1",
    );
    unsafe {
        std::env::set_var(CRED_ENV, INHERITED_CRED);
        std::env::set_var("DL_ALPHA_DAEMON", INHERITED_URL);
        std::env::set_var("DL_BETA_DAEMON", INHERITED_URL);
        std::env::set_var("DL_TENANT", "host-tenant");
    }
    let alpha_port = free_port();
    let beta_port = free_port();
    let alpha = write_app(&scratch.root, "dl-alpha", "dl-alpha", alpha_port, "");
    let beta = write_app(&scratch.root, "dl-beta", "dl-beta", beta_port, "");
    let output = write_output(
        &scratch.root,
        &[
            ("dl-alpha".into(), alpha, alpha_port),
            ("dl-beta".into(), beta, beta_port),
        ],
    );

    let backends = start(&output).expect("both managed VM backends start");
    let managed = backends.managed_backends();
    assert_eq!(managed.len(), 2);
    assert_ne!(managed[0].pid, managed[1].pid, "two independent backend processes");
    assert_eq!(listening_pid(alpha_port), Some(managed[0].pid));
    assert_eq!(listening_pid(beta_port), Some(managed[1].pid));

    for (port, principal, _tenant) in [
        (alpha_port, "dl-alpha", "tenant-dl-alpha"),
        (beta_port, "dl-beta", "tenant-dl-beta"),
    ] {
        let (status, body) = post_grant(port);
        assert_eq!(status, 200, "{principal}: {body}");
        assert_eq!(receipt_principal(&body), principal, "{principal}: {body}");
        let (status, health) = http(
            &format!("http://127.0.0.1:{port}"),
            "GET",
            "/__auto/health/ready",
            &[],
            None,
        )
        .unwrap();
        assert_eq!(status, 200, "health status {status}: {health}");
        assert_eq!(receipt_principal(&health), serde_json::Value::Null);
    }
    // 路由身份：每个 App 的路由指向它自己的后端端口，并按 App 前缀剥离。
    let routes = routes(&output);
    let targets: Vec<(String, String, bool)> = routes
        .as_array()
        .unwrap()
        .iter()
        .map(|route| {
            (
                route["id"].as_str().unwrap().to_string(),
                route["target"].as_str().unwrap().to_string(),
                route["strip"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        targets,
        vec![
            ("dl-alpha".into(), format!("http://127.0.0.1:{alpha_port}"), true),
            ("dl-beta".into(), format!("http://127.0.0.1:{beta_port}"), true),
        ]
    );
    let mut receipts: Vec<String> = std::fs::read_to_string(&daemon.receipts)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    receipts.sort();
    assert_eq!(
        receipts,
        vec![
            "grant dl-alpha tenant=tenant-dl-alpha".to_string(),
            "grant dl-beta tenant=tenant-dl-beta".to_string(),
        ],
        "each app reaches the daemon as its own principal with its own literal"
    );
    // 负控：没有任何一次尝试携带宿主继承的凭据（否则 daemon 会记 DENIED）。
    let attempts = std::fs::read_to_string(&daemon.attempts).unwrap();
    assert!(!attempts.contains("DENIED"), "inherited credential reached a child: {attempts}");
    assert!(!attempts.contains("host-tenant"), "inherited literal leaked: {attempts}");
    for text in [
        std::fs::read_to_string(output.join("desktop-proxies.json")).unwrap(),
        attempts,
    ] {
        for secret in [CRED_ALPHA, CRED_BETA, INHERITED_CRED] {
            assert!(!text.contains(secret), "a credential appeared in diagnostics/routes");
        }
    }
    drop(backends);
    assert!(wait_closed(alpha_port) && wait_closed(beta_port));
    assert!(daemon.alive());
    eprintln!("[plan133] v02 elapsed {:.3}s", started.elapsed().as_secs_f64());
}

#[test]
fn managed_apps_use_consumer_credentials_from_one_daemon() {
    let scratch = scratch("consumer-credentials");
    let started = Instant::now();
    let policy = [
        ("download-center", CRED_ALPHA),
        ("download-owner", CRED_BETA),
    ];
    write_policy(&scratch.root, &policy);
    let daemon = Daemon::start(&scratch.root, &policy, "dl.fpack/1");
    let credential = |principal: &str| {
        serde_json::json!({
            "env": CRED_ENV,
            "path": scratch.root.join("fp-policy.json"),
            "principal": principal,
            "field": "cred",
        })
    };
    let mut other_credential = credential("download-owner");
    other_credential["env"] = serde_json::json!(OTHER_CRED_ENV);
    let manifest = serde_json::json!({
        "apps": [{
            "id": "shared",
            "repo": "../apps/shared",
            "daemon": {
                "port": daemon.port,
                "health_interface": "dl.fpack/1",
                "host": {
                    "consumer_credentials": {
                        "dl-alpha": credential("download-center"),
                        "027-file-manager": credential("download-owner"),
                        "dl-other": other_credential,
                    },
                },
            },
        }],
    });
    std::fs::write(
        scratch.root.join("auto-os/apps.manifest"),
        manifest.to_string(),
    )
    .unwrap();
    unsafe {
        std::env::set_var(CRED_ENV, INHERITED_CRED);
        std::env::set_var(OTHER_CRED_ENV, INHERITED_CRED);
    }
    let center = free_port();
    let owner = free_port();
    let unknown = free_port();
    let unknown_app = write_app(&scratch.root, "unknown", "shared", unknown, "");
    let ungranted = write_output(&scratch.root, &[("unknown".into(), unknown_app, unknown)]);
    let denied = match start(&ungranted) {
        Err(error) => error.to_string(),
        Ok(_) => panic!("unknown app started with a consumer-scoped daemon"),
    };
    assert!(denied.contains("unknown") && denied.contains("无受管凭据授权"), "{denied}");
    assert!(listening_pid(unknown).is_none());

    let check_environment = r#"
#[api(method = "GET", path = "/api/no-inherited-credential")]
pub fn no_inherited_credential() bool {
    return Env.get("DL_OTHER_FP_CRED") == ""
}"#;
    let output = write_output(
        &scratch.root,
        &[
            ("dl-alpha".into(), write_app(&scratch.root, "dl-alpha", "shared", center, check_environment), center),
            ("027-file-manager".into(), write_app(&scratch.root, "027-file-manager", "shared", owner, check_environment), owner),
        ],
    );
    let backends = start(&output).expect("allowed managed apps start");
    assert_eq!(backends.managed_backends().len(), 2);
    assert!(!routes(&output).to_string().contains("unknown"));
    for (port, expected) in [(center, "download-center"), (owner, "download-owner")] {
        let (status, body) = post_grant(port);
        assert_eq!(status, 200, "{body}");
        assert_eq!(receipt_principal(&body), expected, "{body}");
        let (status, body) = http(
            &format!("http://127.0.0.1:{port}"),
            "GET",
            "/api/no-inherited-credential",
            &[],
            None,
        )
        .unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body, "true", "another consumer's inherited credential was visible");
    }
    assert_eq!(
        std::fs::read_to_string(&daemon.attempts)
            .unwrap()
            .lines()
            .count(),
        2
    );
    drop(backends);

    use auto_ui_runtime::ui::osconfig_daemon::{
        DeclaredBackendConfig, resolve_declared_backend_for_app,
    };
    std::fs::remove_file(scratch.root.join("fp-policy.json")).unwrap();
    let resolution = resolve_declared_backend_for_app(
        Path::new(".."), "shared", "dl-alpha", Duration::from_secs(1),
    );
    assert!(matches!(
        resolution,
        DeclaredBackendConfig::Invalid(reason) if reason.contains("宿主凭据不可用")
    ), "scoped app must not enter the Rust backend offline fallback");
    write_manifest(&scratch.root, &[("shared", daemon.port)], "dl.fpack/1");
    let legacy = resolve_declared_backend_for_app(
        Path::new(".."), "shared", "dl-alpha", Duration::from_secs(1),
    );
    assert!(matches!(legacy, DeclaredBackendConfig::Offline(reason) if reason.contains("宿主凭据不可用")));
    eprintln!("[plan134] consumer credential case elapsed {:.3}s", started.elapsed().as_secs_f64());
}

/// V-03 / AC-02：端口占用——起任何子进程之前具名拒绝，占用者存活，无路由。
#[test]
fn v03_occupied_port_is_named_and_the_occupier_survives() {
    let started = Instant::now();
    let scratch = scratch("v03-port");
    let policy = [("dl-alpha", CRED_ALPHA)];
    write_policy(&scratch.root, &policy);
    let daemon = Daemon::start(&scratch.root, &policy, "dl.fpack/1");
    write_manifest(&scratch.root, &[("dl-alpha", daemon.port)], "dl.fpack/1");
    let occupier = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = occupier.local_addr().unwrap().port();
    let app = write_app(&scratch.root, "dl-alpha", "dl-alpha", port, "");
    let output = write_output(&scratch.root, &[("dl-alpha".into(), app, port)]);

    let error = start(&output).err().expect("an occupied port is refused").to_string();
    assert!(
        error.contains("dl-alpha") && error.contains(&format!("port {port}")) && error.contains("already in use"),
        "{error}"
    );
    assert!(occupier.local_addr().is_ok(), "the occupier keeps its listener");
    assert!(!output.join("desktop-proxies.json").exists(), "no route is published on failure");
    assert!(daemon.alive());
    drop(occupier);
    eprintln!("[plan133] v03-port elapsed {:.3}s", started.elapsed().as_secs_f64());
}

/// V-03 / AC-02：配置错误族——缺 policy、错版 daemon、daemon 离线、声明非法、
/// 后端启动失败。每一项都具名失败、不起监听、不落路由、不落入进程内后端。
#[test]
fn v03_configuration_failures_are_named_without_fallback() {
    let started = Instant::now();
    let scratch = scratch("v03-config");
    let policy = [("dl-alpha", CRED_ALPHA), ("dl-beta", CRED_BETA)];
    write_policy(&scratch.root, &policy);
    let stale = Daemon::start(&scratch.root, &policy, "dl.fpack/0");
    let good = Daemon::start(&scratch.root, &policy, "dl.fpack/1");
    let port = free_port();
    let app = write_app(&scratch.root, "dl-alpha", "dl-alpha", port, "");
    let broken = write_app(&scratch.root, "dl-broken", "dl-alpha", port, "\nthis is not valid autolang ((( \n");

    let run = |daemon_port: u16, interface: &str, app_root: &Path, id: &str| -> String {
        write_manifest(&scratch.root, &[("dl-alpha", daemon_port)], interface);
        let output = write_output(&scratch.root, &[(id.to_string(), app_root.to_path_buf(), port)]);
        let began = Instant::now();
        let error = start(&output).err().expect("a configuration failure is refused").to_string();
        eprintln!("[plan133-step] {id} {interface} {daemon_port} took {:.3}s", began.elapsed().as_secs_f64());
        assert!(
            !port_open(port) && !output.join("desktop-proxies.json").exists(),
            "no listener and no route may survive {error}"
        );
        error
    };

    // 错版 daemon：接口不符 → 不投递配置、不起子进程。
    let error = run(stale.port, "dl.fpack/1", &app, "dl-alpha");
    assert!(error.contains("受管 VM 后端拒绝启动"), "{error}");

    // daemon 离线（无人监听的端口）。
    let error = run(free_port(), "dl.fpack/1", &app, "dl-alpha");
    assert!(error.contains("受管 VM 后端拒绝启动"), "{error}");

    // 后端启动失败：daemon 与配置就绪，但 api.at 自身不可执行 → 子进程在
    // 就绪前退出，具名失败。
    let error = run(good.port, "dl.fpack/1", &broken, "dl-broken");
    assert!(error.contains("dl-broken") && error.contains("在就绪前退出"), "{error}");
    assert!(!port_open(port), "a failed backend leaves no listener");

    // 缺 policy：主体无条目 → 具名失败，且回执不回显任何凭据值。
    std::fs::write(scratch.root.join("fp-policy.json"), r#"{"entries":[]}"#).unwrap();
    let error = run(good.port, "dl.fpack/1", &app, "dl-alpha");
    assert!(error.contains("dl-alpha") && error.contains("principal"), "{error}");
    assert!(!error.contains(CRED_ALPHA), "diagnostics never echo a credential");

    // 声明非法：疑似凭据键出现在公开 host.env → Invalid。
    write_policy(&scratch.root, &policy);
    write_manifest(&scratch.root, &[("dl-alpha", good.port)], "dl.fpack/1");
    let manifest = std::fs::read_to_string(scratch.root.join("auto-os/apps.manifest"))
        .unwrap()
        .replace(r#""DL_TENANT""#, r#""DL_TOKEN""#);
    std::fs::write(scratch.root.join("auto-os/apps.manifest"), manifest).unwrap();
    let output = write_output(&scratch.root, &[("dl-alpha".into(), app.clone(), port)]);
    let error = start(&output).err().expect("an invalid declaration is refused").to_string();
    assert!(error.contains("受管 VM 后端拒绝启动") && error.contains("非法"), "{error}");
    assert!(!port_open(port));

    // 未声明 daemon 的 App 选用独立模式 → 具名拒绝（不静默起无配置后端）。
    write_manifest(&scratch.root, &[("dl-alpha", good.port)], "dl.fpack/1");
    // （查表名回退 app.id——用未登记的 App id 才是真正的"未声明"。）
    let orphan = scratch.root.join("apps/dl-orphan");
    std::fs::create_dir_all(orphan.join("src/back")).unwrap();
    std::fs::copy(app.join("src/back/api.at"), orphan.join("src/back/api.at")).unwrap();
    std::fs::write(
        orphan.join("pac.at"),
        format!("name: \"dl-orphan\"\napi: \"vm\"\nback_port: {port}\nback_process: \"managed\"\n"),
    )
    .unwrap();
    let output = write_output(&scratch.root, &[("dl-orphan".into(), orphan, port)]);
    let error = start(&output).err().expect("an undeclared daemon is refused").to_string();
    assert!(error.contains("dl-orphan") && error.contains("要求 pac daemon"), "{error}");
    assert!(good.alive() && stale.alive(), "daemons survive every refusal");
    eprintln!("[plan133] v03-config elapsed {:.3}s", started.elapsed().as_secs_f64());
}

/// V-03 / AC-02：关闭桌面——只回收自己起的后端，daemon 与他人监听不受影响；
/// 之后端口可被立即复用。
#[test]
fn v03_desktop_close_reclaims_only_owned_backends() {
    let started = Instant::now();
    let scratch = scratch("v03-close");
    let policy = [("dl-alpha", CRED_ALPHA)];
    write_policy(&scratch.root, &policy);
    let daemon = Daemon::start(&scratch.root, &policy, "dl.fpack/1");
    write_manifest(&scratch.root, &[("dl-alpha", daemon.port)], "dl.fpack/1");
    let bystander = TcpListener::bind("127.0.0.1:0").unwrap();
    let _bystander_port = bystander.local_addr().unwrap().port();
    let port = free_port();
    let app = write_app(&scratch.root, "dl-alpha", "dl-alpha", port, "");
    let output = write_output(&scratch.root, &[("dl-alpha".into(), app, port)]);

    let backends = start(&output).unwrap();
    let pid = backends.managed_backends()[0].pid;
    assert_eq!(post_grant(port).0, 200);
    drop(backends);
    assert!(wait_closed(port), "the owned backend is reclaimed on desktop close");
    assert!(listening_pid(port).is_none(), "no listener outlives the desktop");
    assert!(bystander.local_addr().is_ok(), "an unrelated listener is untouched");
    assert!(daemon.alive(), "the daemon is not owned by the desktop");
    // 同一端口可被再次绑定：子进程已真正退出（非仅停止应答）。
    let rebound = TcpListener::bind(("127.0.0.1", port)).expect("the reclaimed port is bindable");
    drop((rebound, bystander));
    let _ = pid;
    eprintln!("[plan133] v03-close elapsed {:.3}s", started.elapsed().as_secs_f64());
}

/// V-04 / AC-03：未声明 `back_process` 的 VM App 保持既有进程内 back-proxy
/// 会话（路由 `strip: false`、目标为代理端口，`/apps/<id>` 前缀可服务）。
#[test]
fn v04_plain_vm_app_keeps_the_in_process_session() {
    let started = Instant::now();
    let scratch = scratch("v04");
    let app = scratch.root.join("apps/plain");
    std::fs::create_dir_all(app.join("src/back")).unwrap();
    std::fs::write(
        app.join("pac.at"),
        "name: \"plain\"\napi: \"vm\"\nback_port: 17999\n",
    )
    .unwrap();
    std::fs::write(
        app.join("src/back/api.at"),
        "#[api(method = \"GET\", path = \"/api/ping\")]\npub fn ping() int { return 7 }\n",
    )
    .unwrap();
    let backend = auto_ui_tools::desktop_backends::DesktopBackend::read("plain", &app)
        .unwrap()
        .unwrap();
    assert!(!backend.managed_process());
    let output = scratch.root.join("output");
    std::fs::create_dir_all(&output).unwrap();
    std::fs::write(
        output.join("desktop-backends.json"),
        serde_json::to_string(&vec![backend]).unwrap(),
    )
    .unwrap();

    let backends = start(&output).expect("the in-process desktop proxy starts");
    assert!(backends.managed_backends().is_empty(), "no child is spawned for a plain VM app");
    let routes = routes(&output);
    let target = routes[0]["target"].as_str().unwrap().to_string();
    assert_eq!(routes[0]["id"], "plain");
    assert_eq!(routes[0]["strip"], false);
    let (status, body) = http(
        &target,
        "GET",
        "/apps/plain/api/ping",
        &[],
        None,
    )
    .expect("the in-process session answers through the proxy");
    assert_eq!((status, body.trim()), (200, "7"));
    drop(backends);
    eprintln!("[plan133] v04 elapsed {:.3}s", started.elapsed().as_secs_f64());
}

/// 评审 R-02：`api.at` 经 `use types` 引用 `src/front/types.at`（split 模式
/// 既有形态）——受管子进程与 AutoMan `serve_vm` 同款注入 `src/front` 模块
/// 搜索目录后可解析，并经真实请求返回计算结果。
#[test]
fn v01_backend_imports_front_modules_like_the_service_entry() {
    let started = Instant::now();
    let scratch = scratch("v01-front");
    let policy = [("dl-alpha", CRED_ALPHA)];
    write_policy(&scratch.root, &policy);
    let daemon = Daemon::start(&scratch.root, &policy, "dl.fpack/1");
    write_manifest(&scratch.root, &[("dl-alpha", daemon.port)], "dl.fpack/1");
    let port = free_port();
    let app = write_app(&scratch.root, "dl-alpha", "dl-alpha", port, r#"
use types

#[api(method = "GET", path = "/api/limit")]
pub fn limit() int {
    return types.limit() * 2
}
"#);
    std::fs::create_dir_all(app.join("src/front")).unwrap();
    std::fs::write(app.join("src/front/types.at"), "pub fn limit() int { return 21 }
").unwrap();
    let output = write_output(&scratch.root, &[("dl-alpha".into(), app, port)]);

    let backends = start(&output).expect("the managed backend resolves front modules");
    let (status, body) = http(
        &format!("http://127.0.0.1:{port}"),
        "GET",
        "/api/limit",
        &[],
        None,
    )
    .unwrap();
    assert_eq!((status, body.trim()), (200, "42"));
    drop(backends);
    assert!(wait_closed(port));
    eprintln!("[plan133] v01-front elapsed {:.3}s", started.elapsed().as_secs_f64());
}
