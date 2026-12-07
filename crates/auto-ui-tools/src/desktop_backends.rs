//! Desktop Vue apps retain their declared backend profile and port. Reuse the
//! existing Rust server launcher and VM session proxy; own only spawned children.
//!
//! PLAN-133：显式 `back_process: "managed"` 的 VM 后端不走进程内 back-proxy
//! 会话，而是由本启动器起**一个受管子进程**（本二进制的
//! `--internal-vm-http-server` 臂：与 AutoMan `auto service --server vm` 同一
//! 服务入口，loopback 监听、Ready 带服务身份），等其就绪后才发布 App 路由。
//! 依赖 daemon 的地址与受管凭据只经该子进程 env 投递；daemon 未就绪/配置
//! 非法具名拒绝，不落入进程内后端。
use auto_val::AutoResult;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

/// PLAN-133 T-01：显式独立进程模式的唯一声明值（pac `back_process`）。
pub const MANAGED_PROCESS: &str = "managed";
/// 受管 VM 后端子进程的内部执行臂参数（bin `auto-ui_tool` 消费）。
pub(crate) const INTERNAL_VM_HTTP_SERVER: &str = "--internal-vm-http-server";
/// 就绪预算：VM serve 的解释/装载在同一执行入口上既有 120s 门，独立进程
/// 只跑后端链，取其一半；超限具名失败并回收该子进程。
const READY_BUDGET: Duration = Duration::from_secs(60);

#[derive(serde::Serialize, serde::Deserialize)]
pub struct DesktopBackend {
    pub id: String,
    pub root: PathBuf,
    pub profile: String,
    pub port: u16,
    /// DEBT-007（auto-os PLAN-067 C-01/C-04 编排发现）：pac `daemon:` 声明——
    /// 消费者 app 经此把**被声明 daemon 名**带入 boot 启动器（此前该声明在
    /// read 时被丢弃，非共享臂按 app 自身 id 查 manifest 恒 NotDeclared，
    /// 消费者后端拿不到宿主 env：地址靠缺省端口回退、凭据为空）。
    /// `None` = pac 未声明，查表名回退 app.id（既有语义零变化）。
    #[serde(default)]
    pub daemon: Option<String>,
    /// PLAN-133 T-01：pac `back_process` 显式模式。`None` = 未声明（`api: "vm"`
    /// 走既有进程内 back-proxy 会话）；`Some("managed")` = 仅 `api: "vm"` 可用，
    /// 起独立受管 VM HTTP 子进程。旧 bundle JSON 无此字段 → `None`（零变化）。
    #[serde(default)]
    pub process: Option<String>,
}

impl DesktopBackend {
    pub fn read(id: &str, root: &Path) -> AutoResult<Option<Self>> {
        if auto_lang_core::config::resolve_back_api(root).is_none() {
            return Ok(None);
        }
        let config = auto_lang_core::config::AutoConfig::read(&root.join("pac.at"))?;
        let profile = config.root.get_prop("api").to_astr().to_string();
        let profile = if profile.is_empty() {
            "vm".to_string()
        } else {
            profile
        };
        let declared = config.root.get_prop("back_process").to_astr().to_string();
        if profile == "none" {
            if !declared.is_empty() {
                return Err(format!(
                    "desktop app {id}: back_process {declared} requires a backend profile"
                )
                .into());
            }
            return Ok(None);
        }
        if !matches!(profile.as_str(), "rust" | "vm") {
            return Err(format!("desktop app {id}: unsupported backend profile {profile}").into());
        }
        let process = if declared.is_empty() {
            None
        } else if declared == MANAGED_PROCESS {
            if profile != "vm" {
                return Err(format!(
                    "desktop app {id}: back_process \"{MANAGED_PROCESS}\" applies only to api: \"vm\" (declared {profile})"
                )
                .into());
            }
            Some(declared)
        } else {
            return Err(format!("desktop app {id}: unsupported back_process {declared}").into());
        };
        let port = config
            .root
            .get_prop("back_port")
            .to_astr()
            .parse::<u16>()
            .unwrap_or(0);
        if (profile == "rust" || process.is_some()) && port == 0 {
            return Err(format!(
                "desktop app {id}: {profile} backend requires a nonzero back_port"
            )
            .into());
        }
        let daemon = {
            let name = config.root.get_prop("daemon").to_astr().to_string();
            (!name.is_empty()).then_some(name)
        };
        Ok(Some(Self {
            id: id.into(),
            root: root.to_path_buf(),
            profile,
            port,
            daemon,
            process,
        }))
    }

    /// DEBT-007：非共享臂 manifest daemon 查表名——pac `daemon:` 声明优先
    /// （消费者按被声明名，如 reader → "015-notes"），未声明回退 app.id
    /// （既有语义；共享 provider 判定不受此影响——那边按 manifest 条目 id
    /// 对齐，notes 行 id 即条目 id）。
    pub fn declared_lookup_name(&self) -> &str {
        self.daemon.as_deref().unwrap_or(&self.id)
    }

    /// PLAN-133：显式独立进程模式（VM 后端受管子进程）。
    pub fn managed_process(&self) -> bool {
        self.profile == "vm" && self.process.as_deref() == Some(MANAGED_PROCESS)
    }

    /// 本 App 自有 loopback 监听（Rust 后端或受管 VM 子进程）——参与端口
    /// 唯一性与占用核验；进程内会话与共享 provider 不占端口。
    fn owns_listener(&self) -> bool {
        self.profile == "rust" || self.managed_process()
    }
}

/// PLAN-133：一个已就绪的受管 VM 后端（App、端口、子进程 PID）——路由发布
/// 与回收核对的身份来源；不含任何配置值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedBackend {
    pub app_id: String,
    pub port: u16,
    pub pid: u32,
}

pub struct DesktopBackends {
    io: Arc<crate::proc_host::RunIo>,
    child_mark: usize,
    owns_io: bool,
    managed: Vec<ManagedBackend>,
}

impl Drop for DesktopBackends {
    fn drop(&mut self) {
        self.io.kill_children_since(self.child_mark);
        if self.owns_io {
            crate::proc_host::uninstall();
        }
    }
}

/// PLAN-083 T-03/D-04：声明 daemon 就是该应用后端时的共享判定。
///
/// 冻结规则：pac `back_port` == manifest `daemon.port` 且条目声明了 daemon →
/// 共享 provider——不启动第二份自有后端、不复用/清理他人端口，路由到已核验
/// 身份的 daemon；普通端口占用仍按既有规则拒绝。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedBackendDecision {
    NotShared,
    Shared { daemon_port: u16 },
}

pub fn shared_backend_decision(
    app_port: u16,
    declared: Option<&auto_ui_runtime::ui::app_registry::ManifestDaemon>,
) -> SharedBackendDecision {
    match declared {
        Some(def) if def.port == app_port => SharedBackendDecision::Shared {
            daemon_port: def.port,
        },
        _ => SharedBackendDecision::NotShared,
    }
}

impl DesktopBackends {
    /// 生产入口：受管 VM 后端子进程 = 本二进制自身（`current_exe`）。
    pub fn start(output: &Path) -> AutoResult<Self> {
        let exe = std::env::current_exe().map_err(|err| {
            format!("desktop backend executable resolution failed: {err}")
        })?;
        Self::start_with(output, &exe)
    }

    /// 显式执行件入口（生产经 [`Self::start`] 以 `current_exe` 调用；集成
    /// 档以预编译 `auto-ui-tool` 调用）。`server_exe` 必须是携带
    /// `--internal-vm-http-server` 臂的本工具二进制。
    pub fn start_with(output: &Path, server_exe: &Path) -> AutoResult<Self> {
        let entries: Vec<DesktopBackend> =
            serde_json::from_str(&fs::read_to_string(output.join("desktop-backends.json"))?)?;
        // PLAN-083 T-03：先解析"声明 daemon 即本应用后端"的共享 provider
        // （含跨进程单实例门与身份核对），再校验/启动其余自有后端——共享
        // 端口不参与"已被占用"拒绝，也不允许悄悄起第二份后端。
        let mut shared: std::collections::HashMap<
            String,
            (String, auto_ui_runtime::ui::osconfig_daemon::HostBackendEnv),
        > = std::collections::HashMap::new();
        let mut shared_ports: std::collections::HashSet<u16> = std::collections::HashSet::new();
        for app in entries.iter().filter(|app| app.profile == "rust") {
            let declared =
                auto_ui_runtime::ui::app_registry::manifest_daemon_lookup(Path::new(".."), &app.id);
            let decision = shared_backend_decision(app.port, declared.as_ref().map(|(_, def)| def));
            if let SharedBackendDecision::Shared { daemon_port } = decision {
                if daemon_port != app.port {
                    continue;
                }
                match auto_ui_runtime::ui::osconfig_daemon::resolve_manifest_host_shared_for_app(
                    Path::new(".."),
                    &app.id,
                    &app.id,
                    std::time::Duration::from_secs(5),
                ) {
                    auto_ui_runtime::ui::osconfig_daemon::ManifestHostResolution::Ready {
                        url,
                        env,
                    } => {
                        shared_ports.insert(app.port);
                        shared.insert(app.id.clone(), (url, env));
                    }
                    auto_ui_runtime::ui::osconfig_daemon::ManifestHostResolution::Invalid(
                        reason,
                    )
                    | auto_ui_runtime::ui::osconfig_daemon::ManifestHostResolution::Offline(
                        reason,
                    ) => {
                        return Err(format!(
                            "desktop app {}: 声明的共享 provider 无法就绪——{reason}",
                            app.id
                        )
                        .into())
                    }
                    auto_ui_runtime::ui::osconfig_daemon::ManifestHostResolution::NotDeclared => {}
                }
            }
        }
        validate_assignments(&entries, &shared_ports)?;
        let owns_io = if crate::proc_host::current().is_none() {
            crate::proc_host::install()
        } else {
            false
        };
        let io = crate::proc_host::current().ok_or("desktop backend process owner unavailable")?;
        let mut owned = Self {
            child_mark: io.child_mark(),
            io,
            owns_io,
            managed: Vec::new(),
        };
        let mut sessions: Vec<auto_ui_runtime::back_proxy::SessionSpec> = Vec::new();
        let mut routes = Vec::new();
        for app in entries {
            if crate::proc_host::cancelled() {
                return Err("desktop backend startup cancelled".into());
            }
            if app.managed_process() {
                #[cfg(windows)]
                {
                    return Err(
                        "ace.backend/vm-retired: managed/vm desktop backend is retired on Windows; use Rust or shared ACE provider"
                            .into(),
                    );
                }
                #[cfg(not(windows))]
                {
                    // PLAN-133 T-02：独立模式唯一的启动路径——daemon 健康且配置
                    // 可用 → 起受管子进程 → 等就绪 → 才发布路由。任一环节具名失败。
                    let backend = spawn_managed_vm(&app, server_exe)?;
                    routes.push(serde_json::json!({
                        "id": app.id, "target": format!("http://127.0.0.1:{}", backend.port), "strip": true
                    }));
                    owned.managed.push(backend);
                    continue;
                }
            }
            if app.profile == "vm" {
                #[cfg(windows)]
                {
                    return Err(
                        "ace.backend/vm-retired: managed/vm desktop backend is retired on Windows; use Rust or shared ACE provider"
                            .into(),
                    );
                }
                #[cfg(not(windows))]
                {
                    sessions.push(auto_ui_runtime::back_proxy::SessionSpec {
                        app_id: app.id.clone(),
                        back_entry: auto_lang_core::config::resolve_back_api(&app.root)
                            .ok_or("missing VM backend contract")?,
                    });
                    continue;
                }
            }
            // 共享 provider 应用：不起自有后端、不碰其端口，直接路由到
            // 已核验身份的 daemon（Notes 主窗口 / Vue 桌面 API 去重）。
            if let Some((url, _env)) = shared.get(&app.id) {
                routes
                    .push(serde_json::json!({"id": app.id, "target": url.clone(), "strip": true}));
                continue;
            }
            // Never let the single-app launcher's legacy port cleanup kill a
            // pre-existing service on behalf of a desktop app.
            if port_in_use(app.port) {
                return Err(format!(
                    "desktop app {}: backend port {} is already in use",
                    app.id, app.port
                )
                .into());
            }
            // PLAN-083 T-02/R-1（F-2）：声明的 daemon（非共享情形）必须在
            // 后端 spawn **之前** ensure 并解析宿主配置——后端在桌面启动期
            // 就绪，之后再补投递不可行。daemon Offline 仍不阻断后端启动
            // （既有 "Offline 不阻断 launch" 语义），但要明确记录"后端在无
            // 宿主配置下启动"；声明非法直接拒绝。
            // DEBT-007：查表名 = pac `daemon:` 声明（消费者按被声明名，如
            // reader → "015-notes"）优先，未声明回退 app.id（零变化）。
            let host_env = match auto_ui_runtime::ui::osconfig_daemon::resolve_declared_backend_for_app(
                Path::new(".."),
                app.declared_lookup_name(),
                &app.id,
                std::time::Duration::from_secs(5),
            ) {
                auto_ui_runtime::ui::osconfig_daemon::DeclaredBackendConfig::NotDeclared => None,
                auto_ui_runtime::ui::osconfig_daemon::DeclaredBackendConfig::Ready(env) => {
                    Some(env)
                }
                auto_ui_runtime::ui::osconfig_daemon::DeclaredBackendConfig::Invalid(reason) => {
                    eprintln!(
                        "[plan083] desktop app {}: 声明能力非法，拒绝启动其后端——{reason}",
                        app.id
                    );
                    return Err(format!("desktop app {}: {reason}", app.id).into());
                }
                auto_ui_runtime::ui::osconfig_daemon::DeclaredBackendConfig::Offline(reason) => {
                    eprintln!(
                        "[plan083] desktop app {}: 声明 daemon 未就绪（{reason}）；\
                         后端在无宿主配置下启动（既有 Offline 不阻断语义，剔除陈旧继承键）",
                        app.id
                    );
                    Some(auto_ui_runtime::ui::osconfig_daemon::host_strip_env(
                        Path::new(".."),
                        app.declared_lookup_name(),
                    ))
                }
                // DEBT-007：pac 声明了 daemon 但 manifest 无此名 = 装配误配置
                // ——具名可见（行为不变：后端仍无宿主配置启动）。
                auto_ui_runtime::ui::osconfig_daemon::DeclaredBackendConfig::NotDeclared
                    if app.daemon.is_some() =>
                {
                    eprintln!(
                        "[debt007] desktop app {}: pac 声明 daemon `{}` 未在 apps.manifest \
                         登记——后端在无宿主配置下启动（具名误配置，非静默）",
                        app.id,
                        app.daemon.as_deref().unwrap_or_default()
                    );
                    None
                }
            };
            let old_port = std::env::var_os("AUTO_HTTP_PORT");
            let old_base = std::env::var_os("AUTO_HTTP_BASE");
            std::env::set_var("AUTO_HTTP_PORT", app.port.to_string());
            std::env::remove_var("AUTO_HTTP_BASE");
            let launched = crate::rust_ui::start_desktop_api_server(&app.root, host_env.as_ref());
            for (key, old) in [("AUTO_HTTP_PORT", old_port), ("AUTO_HTTP_BASE", old_base)] {
                if let Some(value) = old {
                    std::env::set_var(key, value);
                } else {
                    std::env::remove_var(key);
                }
            }
            match launched {
                Ok(Some(mut child)) => {
                    // The installed owner must always take this path's trees.
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("desktop backend escaped process ownership".into());
                }
                Ok(None) => {}
                Err(err) => return Err(format!("desktop app {}: {err}", app.id).into()),
            }
            routes.push(serde_json::json!({"id": app.id, "target": format!("http://127.0.0.1:{}", app.port), "strip": true}));
        }
        if !sessions.is_empty() {
            let ids: Vec<_> = sessions.iter().map(|s| s.app_id.clone()).collect();
            let proxy =
                auto_ui_runtime::back_proxy::start(auto_ui_runtime::back_proxy::BackProxyConfig {
                    sessions,
                    lazy_sessions: true,
                    ..Default::default()
                })
                .map_err(|err| format!("desktop VM back-proxy: {err}"))?;
            for id in ids {
                routes.push(serde_json::json!({"id": id, "target": format!("http://127.0.0.1:{}", proxy.port), "strip": false}));
            }
        }
        fs::write(
            output.join("desktop-proxies.json"),
            serde_json::to_string_pretty(&routes)?,
        )?;
        Ok(owned)
    }

    /// PLAN-133：已就绪的受管 VM 后端身份表（按启动顺序；仅 App/端口/PID）。
    pub fn managed_backends(&self) -> &[ManagedBackend] {
        &self.managed
    }
}

/// PLAN-133 T-02：为一个显式独立模式的 VM App 起受管子进程并等其 loopback
/// 后端就绪。顺序冻结：daemon ensure + 宿主配置解析（非 Ready 一律具名拒绝，
/// 不落入进程内后端）→ 子进程 env 精确投递（先剔除继承同名键再写值；端口以
/// `AUTO_HTTP_PORT` 给出，`AUTO_HTTP_BASE` 不继承）→ 有界就绪等待（子进程先
/// 退出即具名失败）。失败时只回收本次自己起的子进程。
fn spawn_managed_vm(app: &DesktopBackend, server_exe: &Path) -> AutoResult<ManagedBackend> {
    let host_env = match auto_ui_runtime::ui::osconfig_daemon::resolve_declared_backend_for_app(
        Path::new(".."),
        app.declared_lookup_name(),
        &app.id,
        std::time::Duration::from_secs(5),
    ) {
        auto_ui_runtime::ui::osconfig_daemon::DeclaredBackendConfig::Ready(env) => env,
        auto_ui_runtime::ui::osconfig_daemon::DeclaredBackendConfig::Invalid(reason) => {
            return Err(format!(
                "desktop app {}: 受管 VM 后端拒绝启动——声明能力非法：{reason}",
                app.id
            )
            .into())
        }
        auto_ui_runtime::ui::osconfig_daemon::DeclaredBackendConfig::Offline(reason) => {
            return Err(format!(
                "desktop app {}: 受管 VM 后端拒绝启动——daemon 未就绪或配置不可用：{reason}",
                app.id
            )
            .into())
        }
        auto_ui_runtime::ui::osconfig_daemon::DeclaredBackendConfig::NotDeclared => {
            return Err(format!(
                "desktop app {}: 受管 VM 后端要求 pac daemon 在 apps.manifest 登记并就绪",
                app.id
            )
            .into())
        }
    };
    let entry = auto_lang_core::config::resolve_back_api(&app.root)
        .ok_or_else(|| format!("desktop app {}: missing VM backend contract", app.id))?;
    let root = absolute(&app.root)?;
    let entry = absolute(&entry)?;
    let entry_text = entry.to_string_lossy().to_string();
    let mut spec = crate::proc_host::TrackedSpawn::new(
        server_exe.to_string_lossy().to_string(),
        vec![INTERNAL_VM_HTTP_SERVER.to_string(), entry_text],
    )
    .with_cwd(&root)
    .with_env("AUTO_HTTP_PORT", &app.port.to_string())
    .without_env("AUTO_HTTP_BASE");
    // 与 `apply_host_env` 同序（TrackedSpawn 无 Command 句柄，逐键应用——
    // 与 Rust 后端启动器同一纪律）：先剔除继承同名键，再写投递值。
    for key in &host_env.remove {
        spec = spec.without_env(key);
    }
    for (key, value) in &host_env.entries {
        spec = spec.with_env(key, value);
    }
    let tracked = crate::proc_host::spawn_tracked(spec, "vm-backend").map_err(|err| {
        format!("desktop app {}: 受管 VM 后端启动失败：{err}", app.id)
    })?;
    if let Err(reason) = wait_managed_ready(&tracked, app.port) {
        tracked.kill();
        return Err(format!("desktop app {}: {reason}", app.id).into());
    }
    Ok(ManagedBackend {
        app_id: app.id.clone(),
        port: app.port,
        pid: tracked.id,
    })
}

/// 相对路径按当前工作目录补全（子进程以 App 根为 cwd，入口须绝对）。
fn absolute(path: &Path) -> AutoResult<PathBuf> {
    let full = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    full.canonicalize()
        .map_err(|err| format!("resolve {}: {err}", full.display()).into())
}

/// 就绪裁决：子进程按 service 模式启动，bind 完成即翻 Ready。受管路径用
/// 自有探针（不用 `probe_service_ready`——它为 Rust 生成后端把 404 也算就绪、
/// 把 204 算未就绪）：只认 `/__auto/health/ready` 的 2xx，且回执的服务身份
/// 必须就是本子进程（`bound` = 本 loopback 端口、`instance_id` = `svc-<pid>-…`）
/// ——端口在启动前核验后仍可能被他人抢占，身份不符不得发布路由。
fn wait_managed_ready(child: &crate::proc_host::TrackedChild, port: u16) -> Result<(), String> {
    let deadline = Instant::now() + READY_BUDGET;
    loop {
        if crate::proc_host::cancelled() {
            return Err("desktop backend startup cancelled".to_string());
        }
        if let Some(status) = child
            .try_wait()
            .map_err(|err| format!("受管 VM 后端状态不可读：{err}"))?
        {
            return Err(format!(
                "受管 VM 后端在就绪前退出（status {status}）"
            ));
        }
        if managed_ready(port, child.id) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "受管 VM 后端在 {}s 内未就绪（port {port}）",
                READY_BUDGET.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `true` 当且仅当 `port` 上的 `/__auto/health/ready` 回 2xx 且服务身份是
/// `pid` 起的那个 loopback 监听。非 HTTP 应答、非 2xx、坏 JSON、身份不符
/// 一律 `false`（按未就绪继续等）。
fn managed_ready(port: u16, pid: u32) -> bool {
    use std::io::{Read, Write};
    let Ok(address) = format!("127.0.0.1:{port}").parse::<std::net::SocketAddr>() else {
        return false;
    };
    let Ok(mut stream) = std::net::TcpStream::connect_timeout(&address, Duration::from_millis(800))
    else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    if stream
        .write_all(
            b"GET /__auto/health/ready HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        )
        .is_err()
    {
        return false;
    }
    let mut raw = Vec::new();
    let _ = stream.take(8192).read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw);
    let status: u16 = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    if !(200..300).contains(&status) {
        return false;
    }
    let Some((headers, raw_body)) = text.split_once("\r\n\r\n") else {
        return false;
    };
    // 服务面可以 chunked 回健康体（`Connection: close` 不保证定长）：解首块。
    let body = if headers.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        match chunked_first(raw_body.as_bytes()) {
            Some(chunk) => String::from_utf8_lossy(&chunk).into_owned(),
            None => return false,
        }
    } else {
        raw_body.trim().to_string()
    };
    let Ok(identity) = serde_json::from_str::<serde_json::Value>(&body) else {
        return false;
    };
    identity["bound"].as_str() == Some(&format!("127.0.0.1:{port}"))
        && identity["instance_id"]
            .as_str()
            .is_some_and(|id| id.starts_with(&format!("svc-{pid}-")))
}

/// 解 chunked 体的首块：`<十六进制长度>\r\n<字节>\r\n…`。
fn chunked_first(mut raw: &[u8]) -> Option<Vec<u8>> {
    let line_end = raw.windows(2).position(|w| w == b"\r\n")?;
    let length = usize::from_str_radix(String::from_utf8_lossy(&raw[..line_end]).trim(), 16).ok()?;
    raw = &raw[line_end + 2..];
    Some(raw.get(..length)?.to_vec())
}

fn validate_assignments(
    entries: &[DesktopBackend],
    shared_ports: &std::collections::HashSet<u16>,
) -> AutoResult<()> {
    let mut ports = std::collections::HashSet::new();
    for app in entries
        .iter()
        .filter(|app| app.owns_listener() && !shared_ports.contains(&app.port))
    {
        if !ports.insert(app.port) {
            return Err(format!(
                "desktop backend port {} is assigned more than once",
                app.port
            )
            .into());
        }
        if port_in_use(app.port) {
            return Err(format!(
                "desktop app {}: backend port {} is already in use",
                app.id, app.port
            )
            .into());
        }
    }
    Ok(())
}

/// 端口是否已有监听者。有界连接：本地活监听毫秒级接受；空闲 loopback 端口
/// 在 Windows 上要等约 2s 的 SYN 重试才返回拒绝，无界 `connect` 让每个 App
/// 的启动白付这段等待（分配表 + 逐 App 各一次）。超时/拒绝都 = 未占用。
fn port_in_use(port: u16) -> bool {
    let Ok(address) = format!("127.0.0.1:{port}").parse::<std::net::SocketAddr>() else {
        return true;
    };
    std::net::TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, profile: &str, port: u16) -> DesktopBackend {
        DesktopBackend {
            id: id.into(),
            root: PathBuf::new(),
            profile: profile.into(),
            port,
            daemon: None,
            process: None,
        }
    }

    fn managed(id: &str, port: u16) -> DesktopBackend {
        let mut app = app(id, "vm", port);
        app.process = Some(MANAGED_PROCESS.to_string());
        app
    }

    #[test]
    #[ignore = "real Rust backend compile/start/HTTP/owned-tree cleanup; requires PLAN053_PROBE_DIR"]
    fn desktop_rust_backend_roundtrip_and_cleanup() {
        use std::io::{Read, Write};
        let root = PathBuf::from(std::env::var_os("PLAN053_PROBE_DIR").expect("PLAN053_PROBE_DIR"));
        fs::create_dir_all(root.join("src/back")).unwrap();
        fs::create_dir_all(root.join("host")).unwrap();
        let reservation = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = reservation.local_addr().unwrap().port();
        fs::write(root.join("pac.at"), format!("name: \"desktop_api_probe\"\nversion: \"0.1.0\"\nscene: \"ui\"\nrender: \"vue\"\napi: \"rust\"\nback_port: {port}\n")).unwrap();
        fs::write(
            root.join("src/back/api.at"),
            "#[api(method = \"GET\", path = \"/api/probe\")]\npub fn value() int { return 53 }\n",
        )
        .unwrap();
        let backend = DesktopBackend::read("probe", &root).unwrap().unwrap();
        fs::write(
            root.join("host/desktop-backends.json"),
            serde_json::to_string(&vec![backend]).unwrap(),
        )
        .unwrap();
        drop(reservation);
        {
            let _owned = DesktopBackends::start(&root.join("host")).unwrap();
            let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            stream
                .write_all(
                    b"GET /api/probe HTTP/1.0\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            let (headers, body) = response.split_once("\r\n\r\n").unwrap();
            assert!(headers.lines().next().unwrap().contains("200"), "{headers}");
            assert_eq!(body.trim(), "53");
            let proxies: serde_json::Value = serde_json::from_str(
                &fs::read_to_string(root.join("host/desktop-proxies.json")).unwrap(),
            )
            .unwrap();
            assert_eq!(proxies[0]["id"], "probe");
            assert_eq!(proxies[0]["strip"], true);
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            assert!(
                std::time::Instant::now() < deadline,
                "owned backend survived cleanup"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    fn write_vm_app(pac: &str) -> (tempfile::TempDir, DesktopBackend) {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("src/back")).unwrap();
        fs::write(
            temp.path().join("src/back/api.at"),
            "pub fn status() int { return 1 }",
        )
        .unwrap();
        fs::write(temp.path().join("pac.at"), pac).unwrap();
        let backend = DesktopBackend::read("a", temp.path())
            .unwrap()
            .unwrap();
        (temp, backend)
    }

    #[test]
    fn desktop_profile_and_port_are_read_from_each_app() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("src/back")).unwrap();
        fs::write(
            temp.path().join("src/back/api.at"),
            "pub fn status() int { return 1 }",
        )
        .unwrap();
        fs::write(
            temp.path().join("pac.at"),
            "name: \"a\"\napi: \"rust\"\nback_port: 17801\n",
        )
        .unwrap();
        let app = DesktopBackend::read("a", temp.path()).unwrap().unwrap();
        assert_eq!((app.profile.as_str(), app.port), ("rust", 17801));
        // DEBT-007：pac 无 daemon 声明 → None，查表名回退 app.id（零变化）。
        assert_eq!(app.daemon, None);
        assert_eq!(app.declared_lookup_name(), "a");
        fs::write(temp.path().join("pac.at"), "name: \"a\"\n").unwrap();
        assert_eq!(
            DesktopBackend::read("a", temp.path())
                .unwrap()
                .unwrap()
                .profile,
            "vm"
        );
        fs::write(temp.path().join("pac.at"), "api: \"rust\"\n").unwrap();
        assert!(DesktopBackend::read("a", temp.path()).is_err());
        fs::write(temp.path().join("pac.at"), "api: \"other\"\n").unwrap();
        assert!(DesktopBackend::read("a", temp.path()).is_err());
    }

    // ---- PLAN-133 T-01：显式独立进程模式（`back_process`）----

    /// 未声明的 `api: "vm"` 保持进程内模式；只有 `back_process: "managed"`
    /// 且 `api: "vm"`、非零 `back_port` 才进入独立进程模式。
    #[test]
    fn managed_process_is_explicit_and_requires_vm_profile_with_port() {
        let (_temp, plain) = write_vm_app("name: \"a\"\napi: \"vm\"\nback_port: 17901\n");
        assert!(!plain.managed_process(), "未声明 back_process = 进程内会话（零变化）");
        assert_eq!(plain.process, None);

        let (_temp, managed) =
            write_vm_app("name: \"a\"\napi: \"vm\"\nback_port: 17902\nback_process: \"managed\"\n");
        assert!(managed.managed_process());
        assert!(managed.owns_listener());
        assert!(!plain.owns_listener(), "进程内会话不占自有端口");

        // api 缺省 = vm，同样可显式选用独立进程。
        let (_temp, implicit) =
            write_vm_app("name: \"a\"\nback_port: 17903\nback_process: \"managed\"\n");
        assert!(implicit.managed_process());

        // 非 vm 档、未知值、缺端口、无后端档：具名拒绝，不静默回退。
        let err = |pac: &str| {
            let temp = tempfile::tempdir().unwrap();
            fs::create_dir_all(temp.path().join("src/back")).unwrap();
            fs::write(temp.path().join("src/back/api.at"), "pub fn status() int { return 1 }").unwrap();
            fs::write(temp.path().join("pac.at"), pac).unwrap();
            DesktopBackend::read("a", temp.path())
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default()
        };
        let e = err("name: \"a\"\napi: \"rust\"\nback_port: 17904\nback_process: \"managed\"\n");
        assert!(e.contains("applies only to api: \"vm\""), "{e}");
        let e = err("name: \"a\"\napi: \"vm\"\nback_port: 17905\nback_process: \"detached\"\n");
        assert!(e.contains("unsupported back_process detached"), "{e}");
        let e = err("name: \"a\"\napi: \"vm\"\nback_process: \"managed\"\n");
        assert!(e.contains("requires a nonzero back_port"), "{e}");
        let e = err("name: \"a\"\napi: \"none\"\nback_process: \"managed\"\n");
        assert!(e.contains("requires a backend profile"), "{e}");

        // 旧 bundle JSON（无 process 字段）反序列化 → None（未再生成的
        // 桌面包行为零变化）；字段随生成的后端描述往返。
        let legacy: DesktopBackend = serde_json::from_str(
            "{\"id\":\"x\",\"root\":\".\",\"profile\":\"vm\",\"port\":1}",
        )
        .unwrap();
        assert_eq!(legacy.process, None);
        assert!(!legacy.managed_process());
        let round: DesktopBackend =
            serde_json::from_value(serde_json::to_value(&managed).unwrap()).unwrap();
        assert!(round.managed_process());
    }

    /// PLAN-133 review R-01：起一个 loopback 桩监听，按 `respond(port)` 给出的
    /// 状态行与应答体回包（`chunked` = 以 chunk 帧回包，`respond` 给出帧体）。
    fn ready_stub_with(
        chunked: bool,
        respond: impl Fn(u16) -> (&'static str, String) + Send + 'static,
    ) -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut request = [0u8; 512];
                let _ = std::io::Read::read(&mut stream, &mut request);
                let (status_line, body) = respond(port);
                let framing = if chunked {
                    format!("Transfer-Encoding: chunked")
                } else {
                    format!("Content-Length: {}", body.len())
                };
                let _ = std::io::Write::write_all(
                    &mut stream,
                    format!(
                        "{status_line}\r\nContent-Type: application/json\r\n{framing}\r\nConnection: close\r\n\r\n{body}"
                    )
                    .as_bytes(),
                );
            }
        });
        port
    }

    fn ready_stub(respond: impl Fn(u16) -> (&'static str, String) + Send + 'static) -> u16 {
        ready_stub_with(false, respond)
    }

    /// 受管就绪只认 2xx 且身份是本子进程：404（Rust 生成后端的宽判）、204、
    /// 他人监听（`instance_id`/`bound` 不符）、坏 JSON 一律不算就绪。
    #[test]
    fn managed_ready_requires_2xx_and_the_child_identity() {
        let pid = std::process::id();
        let identity = |status: &'static str, instance: String, bound: String| {
            ready_stub(move |_port| {
                (
                    status,
                    format!("{{\"instance_id\":\"{instance}\",\"bound\":\"{bound}\"}}"),
                )
            })
        };
        let not_ready = "HTTP/1.1 503 Service Unavailable";

        // 正控：本子进程、本端口；chunked 健康体（真实服务面的回包形态）同判。
        let positive = ready_stub(move |port| {
            (
                "HTTP/1.1 200 OK",
                format!("{{\"instance_id\":\"svc-{pid}-18ec\",\"bound\":\"127.0.0.1:{port}\"}}"),
            )
        });
        assert!(managed_ready(positive, pid));
        let chunked = ready_stub_with(true, move |port| {
            let body =
                format!("{{\"instance_id\":\"svc-{pid}-18ec\",\"bound\":\"127.0.0.1:{port}\"}}");
            ("HTTP/1.1 200 OK", format!("{:x}\r\n{body}\r\n0\r\n\r\n", body.len()))
        });
        assert!(managed_ready(chunked, pid), "chunked 健康体可判就绪");

        assert!(
            !managed_ready(identity(not_ready, format!("svc-{pid}-1"), "127.0.0.1:1".into()), pid),
            "503 starting = 未就绪"
        );
        assert!(
            !managed_ready(identity("HTTP/1.1 404 Not Found", format!("svc-{pid}-1"), "127.0.0.1:1".into()), pid),
            "404（陌生监听者）不算就绪"
        );
        assert!(
            !managed_ready(identity("HTTP/1.1 204 No Content", String::new(), String::new()), pid),
            "204 无身份不算就绪"
        );
        let other_pid = ready_stub(move |port| {
            (
                "HTTP/1.1 200 OK",
                format!("{{\"instance_id\":\"svc-{}-18ec\",\"bound\":\"127.0.0.1:{port}\"}}", pid + 1),
            )
        });
        assert!(!managed_ready(other_pid, pid), "他人的服务实例不算本子进程");
        let other_port = identity("HTTP/1.1 200 OK", format!("svc-{pid}-1"), "127.0.0.1:1".into());
        assert!(!managed_ready(other_port, pid), "bound 不是本端口不算就绪");
        let broken = ready_stub(|_| ("HTTP/1.1 200 OK", "not json".to_string()));
        assert!(!managed_ready(broken, pid));
        let unreachable = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            port
        };
        assert!(!managed_ready(unreachable, pid), "无监听 = 未就绪");
    }

    #[test]
    fn desktop_refuses_duplicate_or_occupied_ports_before_starting_children() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(
            validate_assignments(&[app("busy", "rust", port)], &Default::default())
                .unwrap_err()
                .to_string()
                .contains("already in use")
        );
        drop(listener);
        assert!(
            validate_assignments(&[app("a", "rust", port), app("b", "rust", port)], &Default::default())
                .unwrap_err()
                .to_string()
                .contains("more than once")
        );
        assert!(validate_assignments(&[app("a", "rust", port)], &Default::default()).is_ok());
    }

    /// PLAN-133 T-01：受管 VM 后端的端口与 Rust 后端同一张唯一性/占用表——
    /// 被占、与 Rust 或另一受管后端撞车都在起任何子进程之前具名拒绝；进程内
    /// VM 会话不占端口、不参与。
    #[test]
    fn managed_vm_ports_join_the_assignment_check() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(
            validate_assignments(&[managed("busy", port)], &Default::default())
                .unwrap_err()
                .to_string()
                .contains("desktop app busy: backend port")
        );
        drop(listener);
        assert!(
            validate_assignments(&[app("r", "rust", port), managed("v", port)], &Default::default())
                .unwrap_err()
                .to_string()
                .contains("more than once")
        );
        assert!(
            validate_assignments(&[managed("a", port), managed("b", port)], &Default::default())
                .unwrap_err()
                .to_string()
                .contains("more than once")
        );
        assert!(validate_assignments(&[managed("v", port)], &Default::default()).is_ok());
        assert!(
            validate_assignments(
                &[app("inproc", "vm", port), managed("v", port)],
                &Default::default()
            )
            .is_ok(),
            "进程内会话的 back_port 不占监听，不与受管后端冲突"
        );
    }

    /// DEBT-007：pac `daemon:` 声明进入行结构并驱动非共享臂查表名——
    /// 消费者（reader 声明 "015-notes"）按**被声明名**查 manifest daemon，
    /// 宿主 env（地址+受管凭据）才能在其后端 boot spawn 时投递。
    #[test]
    fn pac_daemon_declaration_drives_declared_lookup_name() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("src/back")).unwrap();
        fs::write(
            temp.path().join("src/back/api.at"),
            "pub fn status() int { return 1 }",
        )
        .unwrap();
        fs::write(
            temp.path().join("pac.at"),
            "name: \"book-reader\"\napi: \"rust\"\nback_port: 17825\ndaemon: \"015-notes\"\n",
        )
        .unwrap();
        let app = DesktopBackend::read("018-book-reader", temp.path())
            .unwrap()
            .unwrap();
        assert_eq!(app.daemon.as_deref(), Some("015-notes"));
        assert_eq!(app.declared_lookup_name(), "015-notes");
        // 旧 bundle JSON（无 daemon 字段）反序列化 → None（serde default，
        // 未再生成的桌面包行为零变化）。
        let legacy: DesktopBackend =
            serde_json::from_str("{\"id\":\"x\",\"root\":\".\",\"profile\":\"rust\",\"port\":1}")
                .unwrap();
        assert_eq!(legacy.daemon, None);
        assert_eq!(legacy.declared_lookup_name(), "x");
    }

    // ---- PLAN-083 T-03：共享 provider 判定（Notes 17819 双绑去重） ----

    #[test]
    fn shared_backend_decision_matches_declared_daemon_port_only() {
        let def = |port: u16| auto_ui_runtime::ui::app_registry::ManifestDaemon {
            port,
            bin: None,
            env_port: None,
            health_interface: Some("notes.fpack/1".to_string()),
            ready_timeout_ms: None,
            env: Default::default(),
            host: None,
            instance_key: None,
            data_root: None,
            strict_identity: false,
        };
        assert_eq!(
            shared_backend_decision(17819, Some(&def(17819))),
            SharedBackendDecision::Shared { daemon_port: 17819 },
            "back_port 与声明 daemon 端口相同 = 共享 provider（不再起第二份后端）"
        );
        assert_eq!(
            shared_backend_decision(17819, Some(&def(17820))),
            SharedBackendDecision::NotShared,
            "端口不同 = 自有后端（普通占用仍按既有规则拒绝）"
        );
        assert_eq!(
            shared_backend_decision(17819, None),
            SharedBackendDecision::NotShared,
            "未声明 daemon = 零行为变化"
        );
        // 共享端口不参与"已被占用"拒绝；非共享端口仍拒绝。
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let shared: std::collections::HashSet<u16> = [port].into_iter().collect();
        assert!(
            validate_assignments(&[app("015-notes", "rust", port)], &shared).is_ok(),
            "共享 provider 端口已被 daemon 持有不算冲突"
        );
        assert!(
            validate_assignments(&[app("other", "rust", port)], &Default::default()).is_err(),
            "普通占用者仍拒绝"
        );
        drop(listener);
    }
}
