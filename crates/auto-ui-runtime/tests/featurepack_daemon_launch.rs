//! PLAN-083 T-04：从**真实 `UiSession` launch 路径**汇总 U-02/U-06——
//! 声明 daemon 的 App 经 `DesktopSession::launch_app` 走生产 ensure 链，
//! 观察宿主配置归属（地址/literal 进 in-proc 会话；受管凭据不写进程全局），
//! 并用夹具的 spawn 日志计数复用（第二次 launch 不再 spawn）。
//!
//! 与 `featurepack_daemon_hosting.rs` 的分工：那边是多宿主进程的跨进程门；
//! 这里只验证"真实 launch 面"的注入与归属，不做真实 Vue/Rust 后端编译
//! （那档需要 `PLAN053_PROBE_DIR`，属 OS 联合验收边界，见计划 §6/§9）。
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FIXTURE_EXE: &str = env!("CARGO_BIN_EXE_fp_daemon_fixture");

/// 进程级 env（AUTO_OS_ROOT / 实例目录 / 凭据键）串行化。
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "autoui-083-u06-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    port
}

fn escape_json(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "\\\\")
}

fn spawn_log_lines(log: &Path) -> usize {
    std::fs::read_to_string(log)
        .map(|raw| raw.lines().filter(|line| !line.trim().is_empty()).count())
        .unwrap_or(0)
}

fn probe_ready(url: &str) -> bool {
    auto_ui_runtime::ui::osconfig_daemon::probe_health(
        &auto_ui_runtime::ui::osconfig_daemon::HealthSpec::declaring(
            url,
            Some("notes.fpack/1"),
            Duration::from_millis(500),
        ),
    )
    .is_ready()
}

fn stop_fixture(port: u16) {
    let addr: std::net::SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    if let Ok(mut stream) = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(500)) {
        use std::io::Write;
        let _ = stream.write_all(
            b"GET /__fixture/exit HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        );
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(100)).is_err() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// U-02/U-06：真实 launch 注入（地址 + 非敏感 literal）+ 受管凭据不进
/// 进程全局 + 复用在位服务不重复 spawn。
#[test]
fn u06_real_launch_injects_host_env_and_reuses_verified_instance() {
    let _guard = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = temp_root("launch");
    let os_root = root.join("auto-os");
    std::fs::create_dir_all(&os_root).unwrap();
    let scope = root.join("scope");
    std::fs::create_dir_all(&scope).unwrap();
    let data_root = root.join("data");
    std::fs::create_dir_all(&data_root).unwrap();
    let log = root.join("spawn.log");
    let port = free_port();

    // 受管 policy（OS 签发形态）：宿主凭据只应出现在子进程 env，不进 in-proc。
    let credential = "cd".repeat(32);
    let policy = data_root.join("fp-policy.json");
    std::fs::write(
        &policy,
        format!(
            r#"{{"entries":[{{"principal":"fp-reader","cred":"{credential}","operations":["read"],"book_scopes":[]}}]}}"#
        ),
    )
    .unwrap();

    std::fs::write(
        os_root.join("apps.manifest"),
        format!(
            r#"{{"apps":[{{"id":"015-notes","repo":"../auto-notes","daemon":{{
                "port": {port},
                "bin": "{}",
                "env_port": "FP_FIXTURE_PORT",
                "health_interface": "notes.fpack/1",
                "ready_timeout_ms": 20000,
                "instance_key": "notes-u06",
                "data_root": "{}",
                "env": {{ "FP_FIXTURE_LOG": "{}", "FP_FIXTURE_INTERFACE": "notes.fpack/1", "FP_FIXTURE_IDLE_MS": "60000" }},
                "host": {{
                    "env": {{ "NOTES_RETRY": "2" }},
                    "credential": {{ "env": "NOTES_FP_CRED", "path": "{}", "principal": "fp-reader" }}
                }}
            }}}}]}}"#,
            escape_json(Path::new(FIXTURE_EXE)),
            escape_json(&data_root),
            escape_json(&log),
            escape_json(&policy),
        ),
    )
    .unwrap();

    // 进程级环境按真实桌面形状准备（AUTO_OS_ROOT 权威、实例目录隔离）。
    std::env::set_var("AUTO_OS_ROOT", &os_root);
    std::env::set_var("AUTO_UI_DAEMON_SCOPE_DIR", &scope);
    std::env::remove_var("015_NOTES_DAEMON");
    std::env::remove_var("NOTES_RETRY");
    std::env::remove_var("NOTES_FP_CRED");

    let daemon_decl = Some("015-notes".to_string());
    let code = "widget NotesLaunchProbe {\n    model { var n int = 0 }\n    view { text \"${.n}\" }\n}\n";
    let mut session = auto_ui_runtime::ui::session::DesktopSession::__test_session();
    session.open_desktop(iced::window::Id::unique());
    let win = session.host.as_ref().expect("desktop").window;
    let primary = auto_ui_runtime::build_dynamic_component(
        "widget HostProbe {\n    model { var n int = 0 }\n    view { text \"${.n}\" }\n}\n",
        None,
    )
    .expect("主窗 probe");
    let primary = session.allocate_app(primary);
    session.register_window(win, primary, iced::Size::new(1280.0, 800.0));
    let decl = daemon_decl.clone();
    session.desktop.app_resolver = Some(std::sync::Arc::new(move |name: &str| {
        (name == "015-notes").then(|| auto_ui_runtime::ui::session::LaunchSpec {
            media_root: None,
            back_entry: None,
            code: code.to_string(),
            source_path: None,
            title: Some("Notes".to_string()),
            name: None,
            fit: false,
            daemon: decl.clone(),
            back_root: None,
            opens: Vec::new(),
            exe: None,
            render_decl: None,
            photo_root: None,
        })
    }));

    session
        .launch_app("015-notes")
        .unwrap_or_else(|err| panic!("launch 015-notes 失败: {err}"));

    // ① 真实 launch 后 daemon 就绪，地址注入到 in-proc 会话（旧 <NAME>_DAEMON 语义）。
    let status = format!("{:?}", session.desktop.osconfig_status);
    assert!(status.contains("Running"), "daemon 应 Running: {status}");
    assert!(
        status.contains(&format!("127.0.0.1:{port}")),
        "状态携带实例 url: {status}"
    );
    assert_eq!(
        std::env::var("015_NOTES_DAEMON").as_deref(),
        Ok(format!("http://127.0.0.1:{port}").as_str()),
        "地址键按 daemon_env_key 派生注入"
    );
    // ② 非敏感 literal 同时可见；受管凭据**不**写进程全局（R3 接口缺口）。
    assert_eq!(std::env::var("NOTES_RETRY").as_deref(), Ok("2"));
    assert!(
        std::env::var("NOTES_FP_CRED").is_err(),
        "in-proc 不得把受管凭据写入进程全局"
    );
    // ③ 服务真被拉起一次，且接口/身份核验通过。
    assert_eq!(spawn_log_lines(&log), 1, "真实 launch 首次冷启 spawn 一次");
    assert!(
        probe_ready(&format!("http://127.0.0.1:{port}")),
        "实例就绪且接口匹配"
    );

    // ④ 在位复用在真实 launch 路径同样生效（第二次不再 spawn）。
    session
        .launch_app("015-notes")
        .unwrap_or_else(|err| panic!("二次 launch 失败: {err}"));
    assert_eq!(
        spawn_log_lines(&log),
        1,
        "在位复用（第二次 launch）不得重复 spawn"
    );

    stop_fixture(port);
    std::env::remove_var("AUTO_OS_ROOT");
    std::env::remove_var("AUTO_UI_DAEMON_SCOPE_DIR");
    std::env::remove_var("015_NOTES_DAEMON");
    std::env::remove_var("NOTES_RETRY");
    let _ = std::fs::remove_dir_all(&root);
}

/// AutoUI PLAN-135 / AutoGet PLAN-007: the production shape of a shared daemon
/// with per-app credentials, resolved by the AutoUI runtime the way the native
/// launch path asks for it — with the app's registry id, against a daemon that
/// is really started and health-checked.
#[test]
fn scoped_daemon_resolves_each_native_consumer_through_the_real_manifest() {
    let _guard = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = temp_root("scoped-native");
    let os_root = root.join("auto-os");
    std::fs::create_dir_all(&os_root).unwrap();
    let scope = root.join("scope");
    std::fs::create_dir_all(&scope).unwrap();
    let data_root = root.join("data");
    std::fs::create_dir_all(&data_root).unwrap();
    let log = root.join("spawn.log");
    let port = free_port();
    let scape_cred = "ab".repeat(32);
    let explorer_cred = "ef".repeat(32);
    let policy = data_root.join("fp-policy.json");
    std::fs::write(
        &policy,
        format!(
            r#"{{"entries":[{{"principal":"auto-scape","cred":"{scape_cred}","operations":["read"],"book_scopes":[]}},{{"principal":"auto-explorer","cred":"{explorer_cred}","operations":["read"],"book_scopes":[]}}]}}"#
        ),
    )
    .unwrap();
    // Same nesting as the AutoOS manifest: the daemon is declared by its own
    // app entry; consumers only name it. Their app entries carry no `daemon`.
    std::fs::write(
        os_root.join("apps.manifest"),
        format!(
            r#"{{"apps":[
                {{"id":"auto-scape","repo":"apps/auto-scape","kind":"repo","launch":"native"}},
                {{"id":"auto-get","repo":"apps/auto-get","daemon":{{
                    "port": {port},
                    "bin": "{}",
                    "env_port": "FP_FIXTURE_PORT",
                    "health_interface": "notes.fpack/1",
                    "ready_timeout_ms": 20000,
                    "instance_key": "autoget-135",
                    "data_root": "{}",
                    "env": {{ "FP_FIXTURE_LOG": "{}", "FP_FIXTURE_INTERFACE": "notes.fpack/1", "FP_FIXTURE_IDLE_MS": "60000" }},
                    "host": {{
                        "consumer_credentials": {{
                            "auto-get": {{"env":"DOWNLOADS_FP_CRED","path":"{}","principal":"auto-get-center","field":"cred"}},
                            "027-file-manager": {{"env":"DOWNLOADS_FP_CRED","path":"{}","principal":"auto-explorer","field":"cred"}},
                            "auto-scape": {{"env":"AUTOGET_HANDOFF_CRED","path":"{}","principal":"auto-scape","field":"cred"}}
                        }}
                    }}
                }}}}
            ]}}"#,
            escape_json(Path::new(FIXTURE_EXE)),
            escape_json(&data_root),
            escape_json(&log),
            escape_json(&policy),
            escape_json(&policy),
            escape_json(&policy),
        ),
    )
    .unwrap();
    std::env::set_var("AUTO_OS_ROOT", &os_root);
    std::env::set_var("AUTO_UI_DAEMON_SCOPE_DIR", &scope);
    std::env::remove_var("AUTO_GET_DAEMON");
    std::env::remove_var("AUTOGET_HANDOFF_CRED");

    use auto_ui_runtime::ui::osconfig_daemon::{ManifestHostResolution, HostBackendEnv};
    use std::time::Duration as StdDuration;
    // The same call the native launch path makes, with the app's registry id.
    let lookup = |consumer: &str| -> HostBackendEnv {
        match auto_ui_runtime::ui::osconfig_daemon::resolve_manifest_host_shared_for_app(
            Path::new(".."),
            "auto-get",
            consumer,
            StdDuration::from_secs(15),
        ) {
            ManifestHostResolution::Ready { url, env } => {
                assert!(url.ends_with(&port.to_string()), "unexpected instance {url}");
                env
            }
            other => panic!("consumer {consumer} did not resolve: {other:?}"),
        }
    };
    let value = |env: &HostBackendEnv, key: &str| -> Option<String> {
        env.entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    };

    // Asking without an app id yields nothing: a scoped daemon has no shared answer.
    assert!(
        !matches!(
            auto_ui_runtime::ui::osconfig_daemon::resolve_manifest_host_shared(
                Path::new(".."),
                "auto-get",
                StdDuration::from_secs(15)
            ),
            ManifestHostResolution::Ready { .. }
        ),
        "an anonymous caller must not receive a scoped daemon's configuration"
    );

    let scape = lookup("auto-scape");
    assert_eq!(
        value(&scape, "AUTO_GET_DAEMON").as_deref(),
        Some(format!("http://127.0.0.1:{port}").as_str()),
        "the address key follows the daemon name"
    );
    assert_eq!(value(&scape, "AUTOGET_HANDOFF_CRED").as_deref(), Some(scape_cred.as_str()));
    assert_eq!(value(&scape, "DOWNLOADS_FP_CRED"), None, "another app's key is absent");
    assert!(scape.remove.contains(&"AUTOGET_HANDOFF_CRED".to_string()));
    assert!(scape.remove.contains(&"AUTO_GET_DAEMON".to_string()));
    // Resolving for a child never writes the credential into this process.
    assert!(std::env::var("AUTOGET_HANDOFF_CRED").is_err());
    assert!(std::env::var("AUTO_GET_DAEMON").is_err());

    let explorer = lookup("027-file-manager");
    assert_eq!(value(&explorer, "DOWNLOADS_FP_CRED").as_deref(), Some(explorer_cred.as_str()));
    assert_eq!(value(&explorer, "AUTOGET_HANDOFF_CRED"), None);

    let stranger = auto_ui_runtime::ui::osconfig_daemon::resolve_manifest_host_shared_for_app(
        Path::new(".."),
        "auto-get",
        "auto-notes",
        StdDuration::from_secs(15),
    );
    assert!(
        !matches!(stranger, ManifestHostResolution::Ready { .. }),
        "an app without a granted credential receives nothing"
    );

    // One shared instance served every lookup.
    assert_eq!(spawn_log_lines(&log), 1, "the daemon is started once and reused");
    assert!(probe_ready(&format!("http://127.0.0.1:{port}")));

    stop_fixture(port);
    std::env::remove_var("AUTO_OS_ROOT");
    std::env::remove_var("AUTO_UI_DAEMON_SCOPE_DIR");
    let _ = std::fs::remove_dir_all(&root);
}

/// PLAN-141 V-01/V-03 兼容回归：非严格模式（`strict_identity` 缺席/false）仍允许
/// 健康接口已核验且 marker 缺席的手工启动服务复用，保证 Notes 等既有调用方零回归。
#[test]
fn plan141_v03_non_strict_daemon_keeps_compat_reuse_without_marker() {
    let _guard = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = temp_root("p141-compat");
    let os_root = root.join("auto-os");
    std::fs::create_dir_all(&os_root).unwrap();
    let scope = root.join("scope");
    std::fs::create_dir_all(&scope).unwrap();
    let data_root = root.join("data");
    std::fs::create_dir_all(&data_root).unwrap();
    let port = free_port();
    let log = root.join("spawn.log");

    // 手工启动一份符合 notes.fpack/1 接口的服务（不写 marker）。
    let mut manual = std::process::Command::new(FIXTURE_EXE)
        .env("FP_FIXTURE_PORT", port.to_string())
        .env("FP_FIXTURE_INTERFACE", "notes.fpack/1")
        .env("FP_FIXTURE_LOG", &log)
        .env("FP_FIXTURE_IDLE_MS", "60000")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("start manual compat fixture");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && !probe_ready(&format!("http://127.0.0.1:{port}")) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(probe_ready(&format!("http://127.0.0.1:{port}")));

    std::fs::write(
        os_root.join("apps.manifest"),
        format!(
            r#"{{"apps":[{{"id":"015-notes","repo":"../auto-notes","daemon":{{
                "port": {port},
                "bin": "{}",
                "env_port": "FP_FIXTURE_PORT",
                "health_interface": "notes.fpack/1",
                "instance_key": "notes-compat",
                "data_root": "{}"
            }}}}]}}"#,
            escape_json(Path::new(FIXTURE_EXE)),
            escape_json(&data_root),
        ),
    )
    .unwrap();
    std::env::set_var("AUTO_OS_ROOT", &os_root);
    std::env::set_var("AUTO_UI_DAEMON_SCOPE_DIR", &scope);

    let res = auto_ui_runtime::ui::osconfig_daemon::resolve_manifest_host_shared(
        Path::new(".."),
        "015-notes",
        Duration::from_secs(5),
    );
    match res {
        auto_ui_runtime::ui::osconfig_daemon::ManifestHostResolution::Ready { url, env } => {
            assert_eq!(url, format!("http://127.0.0.1:{port}"));
            assert!(env.verified_instance.is_none(), "非严格模式不伪造已核验身份");
            assert!(!env.contains_key("015_NOTES_DAEMON_PID"));
        }
        other => panic!("非严格兼容模式应允许无 marker 手工实例复用，实际 {other:?}"),
    }
    assert_eq!(spawn_log_lines(&log), 1, "兼容复用不重复 spawn");

    stop_fixture(port);
    let _ = manual.wait();
    std::env::remove_var("AUTO_OS_ROOT");
    std::env::remove_var("AUTO_UI_DAEMON_SCOPE_DIR");
    let _ = std::fs::remove_dir_all(&root);
}

/// PLAN-141 V-01/V-03 真 AutoGet 发布件对照：用隔离端口、隔离数据目录和隔离策略，
/// 通过生产解析入口启动真实 `downloads-service.exe`，验证监听 PID 与投递的
/// `AUTO_GET_DAEMON_PID` 一致、按消费 App 隔离、复用不重起，并在终止后重启换代。
#[test]
fn plan141_v01_v03_real_autoget_downloads_service_strict_identity() {
    let real_bin = Path::new("D:/autostack/auto-os/apps/auto-get/dist/downloads-service.exe");
    if !real_bin.is_file() {
        eprintln!(
            "[plan141] skip real downloads-service test: {} absent",
            real_bin.display()
        );
        return;
    }
    let _guard = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = temp_root("p141-real-autoget");
    let os_root = root.join("auto-os");
    std::fs::create_dir_all(&os_root).unwrap();
    let scope = root.join("scope");
    std::fs::create_dir_all(&scope).unwrap();
    let data_root = root.join("data");
    std::fs::create_dir_all(&data_root).unwrap();
    let dl_root = root.join("downloads");
    let dl_center = dl_root.join("AutoGet");
    let dl_scape = dl_root.join("AutoScape");
    std::fs::create_dir_all(&dl_center).unwrap();
    std::fs::create_dir_all(&dl_scape).unwrap();
    let port = free_port();
    let center_cred = "a1".repeat(32);
    let explorer_cred = "b2".repeat(32);
    let scape_cred = "c3".repeat(32);
    let policy = data_root.join("fp-policy.json");
    std::fs::write(
        &policy,
        format!(
            r#"{{"entries":[
                {{"cred":"{center_cred}","principal":"auto-get-center","source_app_id":"auto-get","operations":["submit","get","list","sources","receipt"],"global_operations":["get","list","sources","receipt"],"dir_scopes":["{}"]}},
                {{"cred":"{explorer_cred}","principal":"auto-explorer","source_app_id":"explorer","operations":["submit","get","list"],"dir_scopes":["{}"]}},
                {{"cred":"{scape_cred}","principal":"auto-scape","source_app_id":"autoscape","operations":["handoff_prepare","handoff_confirm","handoff_get","handoff_abandon","get","list","receipt"],"dir_scopes":["{}"]}}
            ]}}"#,
            escape_json(&dl_center),
            escape_json(&dl_root),
            escape_json(&dl_scape),
        ),
    )
    .unwrap();
    std::fs::write(
        os_root.join("apps.manifest"),
        format!(
            r#"{{"apps":[{{"id":"auto-get","repo":"apps/auto-get","daemon":{{
                "port": {port},
                "bin": "{}",
                "env_port": "DOWNLOADS_SERVICE_PORT",
                "health_interface": "downloads.fpack/1",
                "ready_timeout_ms": 15000,
                "instance_key": "autoget-real-141",
                "data_root": "{}",
                "strict_identity": true,
                "env": {{
                    "DOWNLOADS_HOSTED": "1",
                    "DOWNLOADS_DATA_DIR": "{}",
                    "DOWNLOADS_POLICY": "{}"
                }},
                "host": {{
                    "consumer_credentials": {{
                        "auto-get": {{"env":"DOWNLOADS_FP_CRED","path":"{}","principal":"auto-get-center","field":"cred"}},
                        "027-file-manager": {{"env":"DOWNLOADS_FP_CRED","path":"{}","principal":"auto-explorer","field":"cred"}},
                        "auto-scape": {{"env":"AUTOGET_HANDOFF_CRED","path":"{}","principal":"auto-scape","field":"cred"}}
                    }}
                }}
            }}}}]}}"#,
            escape_json(real_bin),
            escape_json(&data_root),
            escape_json(&data_root),
            escape_json(&policy),
            escape_json(&policy),
            escape_json(&policy),
            escape_json(&policy),
        ),
    )
    .unwrap();
    std::env::set_var("AUTO_OS_ROOT", &os_root);
    std::env::set_var("AUTO_UI_DAEMON_SCOPE_DIR", &scope);

    let kill_pid = |pid: u32| {
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if auto_ui_runtime::ui::daemon_instance::query_loopback_listeners(port)
                .map(|l| l.loopback_pids.is_empty())
                .unwrap_or(false)
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    };

    // 1. 首次启动真实 downloads-service.exe，消费方 auto-scape 拿到地址、PID 与凭据。
    let scape = match auto_ui_runtime::ui::osconfig_daemon::resolve_manifest_host_shared_for_app(
        Path::new(".."),
        "auto-get",
        "auto-scape",
        Duration::from_secs(15),
    ) {
        auto_ui_runtime::ui::osconfig_daemon::ManifestHostResolution::Ready { env, .. } => env,
        other => panic!("真实 downloads-service.exe 首启失败: {other:?}"),
    };
    let v1 = scape.verified_instance.clone().expect("已核验受管身份");
    assert_ne!(v1.pid, std::process::id(), "服务 PID 必须区别于宿主 PID");
    assert_eq!(v1.generation, 1);
    let listeners = auto_ui_runtime::ui::daemon_instance::query_loopback_listeners(port).unwrap();
    assert_eq!(listeners.loopback_pids, vec![v1.pid]);
    fn get_env<'a>(
        env: &'a auto_ui_runtime::ui::osconfig_daemon::HostBackendEnv,
        k: &str,
    ) -> Option<&'a str> {
        env.entries
            .iter()
            .find(|(ek, _)| ek == k)
            .map(|(_, v)| v.as_str())
    }
    assert_eq!(get_env(&scape, "AUTO_GET_DAEMON_PID"), Some(v1.pid.to_string().as_str()));
    assert_eq!(get_env(&scape, "AUTOGET_HANDOFF_CRED"), Some(scape_cred.as_str()));
    assert_eq!(get_env(&scape, "DOWNLOADS_FP_CRED"), None);

    // 2. 复用同一真实实例：Explorer 拿到同一服务 PID 与自己的凭据，无重复启动。
    let explorer =
        match auto_ui_runtime::ui::osconfig_daemon::resolve_manifest_host_shared_for_app(
            Path::new(".."),
            "auto-get",
            "027-file-manager",
            Duration::from_secs(10),
        ) {
            auto_ui_runtime::ui::osconfig_daemon::ManifestHostResolution::Ready { env, .. } => env,
            other => panic!("Explorer 复用真实 downloads-service.exe 失败: {other:?}"),
        };
    let v_reuse = explorer.verified_instance.clone().expect("复用带已核验身份");
    assert_eq!(v_reuse.pid, v1.pid);
    assert_eq!(v_reuse.generation, 1);
    assert_eq!(get_env(&explorer, "DOWNLOADS_FP_CRED"), Some(explorer_cred.as_str()));
    assert_eq!(get_env(&explorer, "AUTOGET_HANDOFF_CRED"), None);

    // 3. 终止第 1 代真实服务，验证重启生成第 2 代新 PID。
    kill_pid(v1.pid);
    let restarted =
        match auto_ui_runtime::ui::osconfig_daemon::resolve_manifest_host_shared_for_app(
            Path::new(".."),
            "auto-get",
            "auto-get",
            Duration::from_secs(15),
        ) {
            auto_ui_runtime::ui::osconfig_daemon::ManifestHostResolution::Ready { env, .. } => env,
            other => panic!("真实 downloads-service.exe 重启恢复失败: {other:?}"),
        };
    let v2 = restarted.verified_instance.clone().expect("重启带新身份");
    assert_ne!(v2.pid, v1.pid);
    assert_eq!(v2.generation, 2);
    assert_eq!(get_env(&restarted, "DOWNLOADS_FP_CRED"), Some(center_cred.as_str()));
    let listeners2 = auto_ui_runtime::ui::daemon_instance::query_loopback_listeners(port).unwrap();
    assert_eq!(listeners2.loopback_pids, vec![v2.pid]);

    kill_pid(v2.pid);
    std::env::remove_var("AUTO_OS_ROOT");
    std::env::remove_var("AUTO_UI_DAEMON_SCOPE_DIR");
    let _ = std::fs::remove_dir_all(&root);
}
