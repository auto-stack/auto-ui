//! PLAN-1134（T-04，AC-04 结束进程腿 / AC-02 两拓扑一致）：迁移后 025 的真实
//! `src/back/api.at`（`kill_process` → `sys.kill`）在两种拓扑下的**拒绝/放行**。
//!
//! - **merged**：进程内会话（`FileBackendSession` → `native_json`）——此前
//!   `file-session-` 键让 `route_request` 整体跳过授权门，拒绝只能落到 VM 门的
//!   `false`（200 数据）。现在进程内请求先过同一张策略表。
//! - **split**：真实回环 HTTP → back proxy → 同一条 `check_sys_kill_policy`。
//!
//! 判据：拒绝在两种拓扑下是**同一个具名失败**（HTTP 403），目标进程存活；放行
//! 时目标被结束。破坏性操作只对本用例自建的隔离子进程发起（Plan §2）。
use ace_av::component_event_sessions::{HttpFailure, HttpProvider};
use auto_ui_runtime::back_proxy::{start, BackProxyConfig, SessionSpec, SysKillPolicy};
use auto_ui_runtime::ui::ace_state_bridge::{UiHttpProvider, CHECKED_BACK_SPLIT_ENV};
use auto_ui_runtime::vm_sys_kill::{
    install_vm_sys_kill_gate_from_env, VM_SYS_KILL_POLICY_ENV,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

static SERIAL: Mutex<()> = Mutex::new(());

/// 两个用例都改环境变量与进程级授权门——串行。
fn lock() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|error| error.into_inner())
}

/// 环境守卫：设置策略环境变量，Drop 时恢复原值并清掉进程级 VM 门。
struct PolicyEnv {
    previous: Option<String>,
    split_previous: Option<String>,
}

impl PolicyEnv {
    fn set(policy: &str) -> Self {
        let previous = std::env::var(VM_SYS_KILL_POLICY_ENV).ok();
        std::env::set_var(VM_SYS_KILL_POLICY_ENV, policy);
        Self {
            previous,
            split_previous: std::env::var(CHECKED_BACK_SPLIT_ENV).ok(),
        }
    }
}

impl Drop for PolicyEnv {
    fn drop(&mut self) {
        match &self.previous {
            Some(value) => std::env::set_var(VM_SYS_KILL_POLICY_ENV, value),
            None => std::env::remove_var(VM_SYS_KILL_POLICY_ENV),
        }
        match &self.split_previous {
            Some(value) => std::env::set_var(CHECKED_BACK_SPLIT_ENV, value),
            None => std::env::remove_var(CHECKED_BACK_SPLIT_ENV),
        }
        auto_lang_core::host_runtime::host_capabilities::clear_process_default_sys_kill_gate();
    }
}

fn app_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui/025-sys-monitor")
}

fn ephemeral_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind :0")
        .local_addr()
        .expect("local_addr")
        .port()
}

/// 隔离自建子进程：空闲等待，Drop/收尾兜底结束——结束进程只对它发起。
struct Target(Child);

impl Target {
    fn spawn() -> Self {
        #[cfg(windows)]
        let child = Command::new("ping")
            .args(["-n", "120", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn isolated target");
        #[cfg(not(windows))]
        let child = Command::new("sleep")
            .arg("120")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn isolated target");
        Self(child)
    }

    fn pid(&self) -> i32 {
        self.0.id() as i32
    }

    fn is_alive(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }

    /// 等待目标真正退出（被结束后退出需要一点时间）。
    fn wait_gone(&mut self) -> bool {
        let deadline = Instant::now() + Duration::from_secs(15);
        while self.is_alive() {
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        true
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// 经桌面实际使用的 provider 发一次结束进程请求，取回终值。
fn kill_through(provider: &mut UiHttpProvider, pid: i32) -> Result<String, HttpFailure> {
    let job = provider.http_start(
        "auto.http.post-json.v1",
        "auto:back:/api/system/kill",
        Some(&format!(r#"{{"pid":{pid}}}"#)),
    );
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        if let Some(result) = provider.http_poll(job) {
            return result;
        }
        assert!(
            Instant::now() < deadline,
            "the kill request never completed"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn assert_allowed(result: &Result<String, HttpFailure>, topology: &str) {
    match result {
        Ok(body) if body == "true" => {}
        other => panic!("{topology}: an allowed kill must report `true`, got {other:?}"),
    }
}

/// 拒绝在两种拓扑下同文：HTTP 403 + 稳定码 `sys.kill.permission_denied`。
/// 失败变体按传输层区分（merged=进程内 `Rejected`，split=回环 `Request`）。
fn assert_rejected(result: &Result<String, HttpFailure>, topology: &str) {
    let reason = match result {
        Err(HttpFailure::Rejected(reason)) | Err(HttpFailure::Request(reason)) => reason,
        other => panic!("{topology}: deny must be a named rejection, got {other:?}"),
    };
    assert!(
        reason.contains("403") && reason.contains("sys.kill.permission_denied"),
        "{topology}: the rejection must carry HTTP 403 and the stable code, got {reason}"
    );
}

#[test]
fn merged_in_process_kill_is_denied_then_allowed_like_split() {
    let _serial = lock();
    let api = app_dir().join("src/back/api.at");
    let proxy = start(BackProxyConfig {
        port: ephemeral_port(),
        sessions: Vec::new(),
        ..Default::default()
    })
    .expect("proxy starts");

    // 拒绝：宿主策略 deny（启动器同样会在进解释器前装 VM 门）。
    let _deny = PolicyEnv::set("deny");
    install_vm_sys_kill_gate_from_env().expect("install deny gate");
    let backend = Arc::new(
        proxy
            .open_file_session(SessionSpec {
                app_id: "checked-desktop".into(),
                back_entry: api.clone(),
            })
            .expect("in-process backend"),
    );
    let mut provider = UiHttpProvider::with_backend(Some(backend));
    let mut target = Target::spawn();
    let denied = kill_through(&mut provider, target.pid());
    assert_rejected(&denied, "merged");
    assert!(
        target.is_alive(),
        "merged: a denied kill must leave the target alive"
    );
    assert_eq!(
        provider.topology_witness().loopback_requests,
        0,
        "merged stays in-process (zero TCP)"
    );
    drop(provider);

    // 放行：allow-all（同一张表被重新登记）。
    std::env::set_var(VM_SYS_KILL_POLICY_ENV, "allow-all");
    install_vm_sys_kill_gate_from_env().expect("clear the deny gate");
    let backend = Arc::new(
        proxy
            .open_file_session(SessionSpec {
                app_id: "checked-desktop".into(),
                back_entry: api,
            })
            .expect("in-process backend"),
    );
    let mut provider = UiHttpProvider::with_backend(Some(backend));
    let mut target = Target::spawn();
    let allowed = kill_through(&mut provider, target.pid());
    assert_allowed(&allowed, "merged");
    assert!(
        target.wait_gone(),
        "merged: the allowed kill terminates the target"
    );
}

#[test]
fn split_loopback_kill_is_denied_then_allowed() {
    let _serial = lock();
    let api = app_dir().join("src/back/api.at");
    let proxy = start(BackProxyConfig {
        port: ephemeral_port(),
        sessions: vec![SessionSpec {
            app_id: "checked-desktop".into(),
            back_entry: api,
        }],
        ..Default::default()
    })
    .expect("proxy starts");
    // 不留进程级 VM 门：split 的拒绝/放行由代理策略承担。
    std::env::remove_var(VM_SYS_KILL_POLICY_ENV);
    install_vm_sys_kill_gate_from_env().expect("clear the process gate");
    std::env::set_var(
        CHECKED_BACK_SPLIT_ENV,
        format!("http://127.0.0.1:{}/apps/checked-desktop", proxy.port),
    );
    let _env = PolicyEnv {
        previous: None,
        split_previous: None,
    };
    let mut provider = UiHttpProvider::new();

    proxy.set_sys_kill_policy(
        "checked-desktop",
        SysKillPolicy::Deny {
            reason: "plan1134: host policy denies process termination".into(),
        },
    );
    let mut target = Target::spawn();
    let denied = kill_through(&mut provider, target.pid());
    assert_rejected(&denied, "split");
    assert!(
        target.is_alive(),
        "split: a denied kill must leave the target alive"
    );

    proxy.set_sys_kill_policy(
        "checked-desktop",
        SysKillPolicy::AllowedPids(BTreeSet::from([target.pid()])),
    );
    let allowed = kill_through(&mut provider, target.pid());
    assert_allowed(&allowed, "split");
    assert!(
        target.wait_gone(),
        "split: the allowed kill terminates the target"
    );
    let witness = provider.topology_witness();
    assert_eq!(
        witness.loopback_requests, 2,
        "split really went over loopback TCP: {witness:?}"
    );
    assert_eq!(witness.in_process_requests, 0, "{witness:?}");
}
