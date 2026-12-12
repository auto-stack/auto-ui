//! PLAN-501 T3 on the post-1316 ACE desktop. Supply AUTOOS_CONFIG_APP_ROOT
//! (the directory containing auto/ and auto-os-config-back/) and AUTO_UI_TOOL_BIN.
//! The daemon and the in-process application must agree about the same user data.
use auto_ui_runtime::ui::osconfig_daemon;
use serde_json::{json, Value};
use std::{
    env, fs,
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn osconfig_full_chain_launch_modules_and_persist() {
    let project = env::var_os("AUTOOS_CONFIG_APP_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../auto-os-config")
        });
    let server = project
        .join("auto-os-config-back/target/debug")
        .join(format!(
            "{}{}",
            osconfig_daemon::DAEMON_BIN_NAME,
            env::consts::EXE_SUFFIX
        ));
    // Match the original local material condition. The four-owner runner
    // explicitly declares and fingerprints its inputs and cannot skip here.
    if env::var_os("AUTOOS_CONFIG_APP_ROOT").is_none()
        && (!server.is_file() || env::var_os("AUTO_UI_TOOL_BIN").is_none())
    {
        eprintln!(
            "OS config integration not run: supply AUTOOS_CONFIG_APP_ROOT and AUTO_UI_TOOL_BIN"
        );
        return;
    }
    let app = project
        .join("auto")
        .canonicalize()
        .expect("supply AUTOOS_CONFIG_APP_ROOT");
    let entry = app.join("src/front/app.at");
    assert!(entry.is_file() && app.join("pac.at").is_file());
    let tool = env::var_os("AUTO_UI_TOOL_BIN").expect("supply the built auto-ui-tool");
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let cfg = root.join("config");
    fs::create_dir(&cfg).unwrap();
    let file = cfg.join("ai-daemon.at");
    fs::write(&file, "daemon {\n    tier : \"baseline\"\n}\n").unwrap();
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let url = format!("http://127.0.0.1:{port}");
    let isolated = |cmd: &mut Command| {
        for key in ["USERPROFILE", "HOME", "APPDATA", "LOCALAPPDATA"] {
            cmd.env(key, root);
        }
        cmd.env("AUTOOS_CONFIG_ROOT", &cfg)
            .env("AUTOOS_BACK_PORT", port.to_string())
            .env("AUTOOS_UI_STATE_PATH", root.join("state.json"))
            .env("AUTO_VM_STORAGE_FILE", root.join("storage.json"))
            .env("ACE_NODE_DESKTOP_ROOT", root.join("provider"))
            .stdin(Stdio::null());
    };
    let mut daemon = Command::new(server);
    isolated(&mut daemon);
    let mut daemon = Daemon(daemon.current_dir(root).spawn().unwrap());
    let start = Instant::now();
    while !osconfig_daemon::tcp_ping(&url, Duration::from_millis(500)) {
        assert!(
            daemon.0.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(10),
            "daemon failed to start"
        );
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(daemon.0.try_wait().unwrap().is_none());
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap();
    let get = |path: &str| -> Value {
        let r = client.get(format!("{url}/api/{path}")).send().unwrap();
        assert_eq!(r.status(), 200);
        r.json().unwrap()
    };
    let modules = get("modules");
    let rows = modules.as_array().unwrap();
    assert!(rows.len() >= 7 && rows.iter().any(|m| m["id"] == "ai-daemon"));
    let system = get("system-info");
    let ev = root.join("evidence.json");
    let mut ui = Command::new(tool);
    isolated(&mut ui);
    // The dashboard now loads system_info lazily. Click the real sidebar
    // action, then send a Tick while the dashboard is visible.
    let result = ui
        .current_dir(&app)
        .arg("--internal-vm-exec-ace")
        .arg(entry)
        .envs(osconfig_daemon::env_for(&url))
        .env("AUTO_UI_ENGINE", "ace")
        .env_remove("AUTO_UI_HEADLESS")
        .env("AUTO_UI_EVIDENCE_PATH", &ev)
        .env("AUTO_UI_HOLD_MS", "30000")
        .env("AUTO_UI_MIN_FRAMES", "28")
        .env("AUTO_UI_TICK_INTERVAL_MS", "200")
        .env("AUTO_UI_SCRIPT", "8:click:0:2,15:send:0:Tick")
        .status()
        .unwrap();
    assert!(result.success());
    let data: Value = serde_json::from_slice(&fs::read(ev).unwrap()).unwrap();
    assert_eq!(data["engine"], "package");
    assert_eq!(data["errors"], json!([]));
    let session = &data["sessions"][0];
    assert_eq!(
        session["package_actions"][0][2]["message"],
        "SelectOverview"
    );
    let state: std::collections::HashMap<String, Value> =
        serde_json::from_value::<Vec<(String, Value)>>(session["package_states"][0].clone())
            .unwrap()
            .into_iter()
            .collect();
    assert_eq!(state["sys_loaded"], true);
    assert!(!state["sys_host"].as_str().unwrap().is_empty());
    assert_eq!(state["sys_host"], system["hostname"]);
    assert_eq!(state["sys_mod_total"], rows.len());
    assert_eq!(
        serde_json::from_str::<Value>(state["st_raw"].as_str().unwrap()).unwrap(),
        modules
    );
    let response = client
        .put(format!("{url}/api/config/ai-daemon"))
        .json(&json!({"value":{"probe_501":"t3-written"}}))
        .send()
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.json::<Value>().unwrap()["ok"], true);
    assert!(fs::read_to_string(file).unwrap().contains("t3-written"));
    assert_eq!(get("config/ai-daemon")["value"]["probe_501"], "t3-written");
    drop(daemon);
    assert!(!osconfig_daemon::tcp_ping(&url, Duration::from_millis(500)));
}
