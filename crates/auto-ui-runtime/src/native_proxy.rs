//! PLAN-1316: Native HTTP/media/photo/sys-kill proxy host (VM-free).
//!
//! Retained from the former `back_proxy` + `vm_sys_kill` modules:
//! - Host-native media service routes (`/api/media/scan`, `/api/media/stream/:id`, `/api/__auto/media/...`)
//! - Host-native photo service routes (`/api/photos/scan`, `/api/photos/thumb/:id`, `/api/photos/full/:id`, `/api/photos/window`, `/api/photos/neighbors`)
//! - Process-kill authorization policy gates (`SysKillPolicy`, `PolicyGate`, `install_vm_sys_kill_gate_from_env`)
//! - In-process `FileBackendSession` handle (`open_checked_photo_session`, `native_json_for_tests`, `BrowserFileServer`)
//!
//! Checked desktop app session specs run on ACE/AV when `ace-bridge` is enabled.

use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::sync::Arc;

use auto_host_runtime::file_session::{FileAccessError, FileSession};
use auto_host_runtime::host_runtime::host_capabilities::{SysKillDecision, SysKillGate};

static SERVICE_THREAD: std::sync::OnceLock<std::sync::Mutex<Option<String>>> =
    std::sync::OnceLock::new();

#[allow(dead_code)]
fn record_service_thread(_app_id: &str) {
    let slot = SERVICE_THREAD.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(format!("{:?}", std::thread::current().id()));
    }
}

/// 最近一次请求执行所在的会话线程 id（尚无请求时 `None`）。
pub fn last_service_thread_id() -> Option<String> {
    SERVICE_THREAD.get()?.lock().ok()?.clone()
}

/// Default listening port (`AUTO_GALLERY_PROXY_PORT` can override; binding conflicts fall back to
/// +1..+10, then to an OS-assigned port when the whole range is unavailable).
const DEFAULT_PROXY_PORT: u16 = 3358;
const REQUEST_TIMEOUT_SECS: u64 = 30;
const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;
const FILE_SESSION_PREFIX: &str = "file-session-";

mod browser_files;
mod photo_query;
#[cfg(feature = "ace-bridge")]
mod av_backend;
#[cfg(feature = "ace-bridge")]
pub use av_backend::merged::{register as register_checked_rust_backend, Registration as CheckedRustBackend};
pub use browser_files::{
    start_file_browser, start_file_browser_with_writes, start_file_viewer, BrowserFileServer,
};
#[cfg(feature = "ace-bridge")]
pub(crate) mod native_files;
#[cfg(all(windows, feature = "doc-surface", feature = "ace-bridge"))]
mod document;

/// 一个 app 后端的装载描述。
#[derive(Debug, Clone, PartialEq)]
pub struct SessionSpec {
    pub app_id: String,
    pub back_entry: std::path::PathBuf,
}

/// 宿主原生 media 路由注册（`/api/media/scan` + `/api/media/stream/:id`）。
#[derive(Debug, Clone, PartialEq)]
pub struct NativeMediaApp {
    pub app_id: String,
    pub media_root: Option<String>,
}

/// 宿主原生 photo 路由注册（`/api/photos/scan` + `/api/photos/thumb/:id` + `/api/photos/full/:id`）。
#[derive(Debug, Clone, PartialEq)]
pub struct NativePhotoApp {
    pub app_id: String,
    pub photo_root: Option<String>,
}

/// 结束进程路由（`POST /api/system/kill`）的宿主授权策略，按 app 登记。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SysKillPolicy {
    #[default]
    AllowAll,
    Deny {
        reason: String,
    },
    AllowedPids(BTreeSet<i32>),
}

const SYS_KILL_ROUTE: &str = "/api/system/kill";
pub const SYS_KILL_PERMISSION_DENIED: &str = "sys.kill.permission_denied";

/// 宿主结束进程策略的 CLI 环境变量。
pub const VM_SYS_KILL_POLICY_ENV: &str = "AUTO_UI_VM_SYS_KILL_POLICY";

/// `deny` 无显式 reason 时的默认原因。
pub const VM_SYS_KILL_DEFAULT_REASON: &str =
    "the VM host holds no process-kill authorization";

/// `SysKillPolicy` -> core 授权门适配。
pub struct PolicyGate {
    policy: SysKillPolicy,
}

impl PolicyGate {
    pub fn new(policy: SysKillPolicy) -> Self {
        Self { policy }
    }
}

impl SysKillGate for PolicyGate {
    fn decision(&self, pid: i32) -> SysKillDecision {
        match &self.policy {
            SysKillPolicy::AllowAll => SysKillDecision::Allow,
            SysKillPolicy::Deny { reason } => SysKillDecision::Deny {
                reason: reason.clone(),
            },
            SysKillPolicy::AllowedPids(allowed) => {
                if allowed.contains(&pid) {
                    SysKillDecision::Allow
                } else {
                    SysKillDecision::Deny {
                        reason: format!("pid {pid} is not in the host authorization list"),
                    }
                }
            }
        }
    }
}

/// 按策略建 gate。
pub fn gate_from_policy(policy: SysKillPolicy) -> Arc<dyn SysKillGate> {
    Arc::new(PolicyGate::new(policy))
}

/// 解析环境变量值。
pub fn parse_policy(raw: Option<&str>) -> Result<SysKillPolicy, String> {
    let Some(text) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(SysKillPolicy::AllowAll);
    };
    if text.eq_ignore_ascii_case("allow-all") {
        return Ok(SysKillPolicy::AllowAll);
    }
    if text.eq_ignore_ascii_case("deny") {
        return Ok(SysKillPolicy::Deny {
            reason: VM_SYS_KILL_DEFAULT_REASON.to_string(),
        });
    }
    if let Some(reason) = text.strip_prefix("deny:") {
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(format!(
                "invalid {VM_SYS_KILL_POLICY_ENV}='{text}': deny requires a non-empty reason"
            ));
        }
        return Ok(SysKillPolicy::Deny {
            reason: reason.to_string(),
        });
    }
    if let Some(list) = text.strip_prefix("allowed-pids:") {
        if list.trim().is_empty() {
            return Err(format!(
                "invalid {VM_SYS_KILL_POLICY_ENV}='{text}': allowed-pids requires at least one pid"
            ));
        }
        let mut allowed = BTreeSet::new();
        for token in list.split(',').map(str::trim) {
            if token.is_empty() {
                return Err(format!(
                    "invalid {VM_SYS_KILL_POLICY_ENV}='{text}': empty pid entry"
                ));
            }
            let pid: i32 = token.parse().map_err(|_| {
                format!("invalid {VM_SYS_KILL_POLICY_ENV}='{text}': pid '{token}' is not an integer")
            })?;
            if pid <= 0 {
                return Err(format!(
                    "invalid {VM_SYS_KILL_POLICY_ENV}='{text}': pid '{token}' must be positive"
                ));
            }
            allowed.insert(pid);
        }
        if allowed.is_empty() {
            return Err(format!(
                "invalid {VM_SYS_KILL_POLICY_ENV}='{text}': allowed-pids requires at least one pid"
            ));
        }
        return Ok(SysKillPolicy::AllowedPids(allowed));
    }
    Err(format!(
        "invalid {VM_SYS_KILL_POLICY_ENV}='{text}': expected allow-all | deny[:<reason>] | allowed-pids:<pid,...>"
    ))
}

/// 按环境变量登记/清除进程默认 gate。
pub fn install_vm_sys_kill_gate_from_env() -> Result<(), String> {
    let raw = std::env::var(VM_SYS_KILL_POLICY_ENV).ok();
    let policy = parse_policy(raw.as_deref())?;
    match policy {
        SysKillPolicy::AllowAll => {
            auto_host_runtime::host_runtime::host_capabilities::clear_process_default_sys_kill_gate();
        }
        policy => {
            auto_host_runtime::host_runtime::host_capabilities::set_process_default_sys_kill_gate(
                gate_from_policy(policy),
            );
        }
    }
    Ok(())
}

/// 只读查询：当前进程默认是否登记了门。
pub fn process_default_gate_installed() -> bool {
    auto_host_runtime::host_runtime::host_capabilities::process_default_sys_kill_gate().is_some()
}

/// proxy 启动配置。
#[derive(Debug, Clone, Default)]
pub struct BackProxyConfig {
    pub port: u16,
    pub sessions: Vec<SessionSpec>,
    pub lazy_sessions: bool,
    pub native_media: Vec<NativeMediaApp>,
    pub native_photos: Vec<NativePhotoApp>,
}

/// 运行中的 proxy 句柄。drop 不自动停机。
pub struct RunningProxy {
    pub port: u16,
    shared: Arc<ProxyShared>,
}

/// The private backend URL and directory authority for one file dialog or page.
pub struct FileBackendSession {
    key: String,
    port: u16,
    access: Arc<FileSession>,
    shared: Arc<ProxyShared>,
    app_id: String,
}

impl FileBackendSession {
    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}/apps/{}", self.port, self.key)
    }

    fn sys_kill_policy_reply(&self, req: &ParsedRequest, sub_path: &str) -> Option<(u16, String)> {
        check_sys_kill_policy(&self.shared, req, &self.app_id, sub_path).and_then(|reply| {
            match reply {
                ProxyReply::Response { status, body, .. } => {
                    Some((status, String::from_utf8_lossy(&body).into_owned()))
                }
                _ => None,
            }
        })
    }

    pub fn grant_read(&self, root: &std::path::Path) -> Result<(), FileAccessError> {
        self.access.grant_read(root)
    }

    pub fn revoke(&self) {
        self.access.revoke();
    }

    pub fn close(&self) -> Option<std::thread::JoinHandle<()>> {
        self.access.close();
        remove_session(&self.shared, &self.key)
    }
}

impl Drop for FileBackendSession {
    fn drop(&mut self) {
        self.close();
    }
}

struct SessionHandle {
    tx: mpsc::Sender<ProxyRequest>,
    join: Option<std::thread::JoinHandle<()>>,
    file_access: Option<Arc<FileSession>>,
}

#[derive(Default)]
struct ProxyShared {
    browser_files: Option<Arc<browser_files::BrowserFiles>>,
    sessions: std::sync::Mutex<HashMap<String, SessionHandle>>,
    catalog: std::sync::Mutex<HashMap<String, SessionSpec>>,
    lazy: bool,
    native_media: std::sync::Mutex<HashMap<String, NativeMediaState>>,
    native_photos: std::sync::Mutex<HashMap<String, NativePhotoState>>,
    sys_kill_policies: std::sync::Mutex<HashMap<String, SysKillPolicy>>,
}

struct NativeMediaState {
    app_id: String,
    root: Option<std::path::PathBuf>,
    base: String,
    index: std::sync::Mutex<Option<auto_media_core::media_service::MediaIndex>>,
}

#[derive(Clone)]
struct NativePhotoState {
    app_id: String,
    root: Option<std::path::PathBuf>,
    base: String,
    query: Arc<std::sync::Mutex<auto_media_core::photo_service::PhotoQueryService>>,
}

#[allow(dead_code)]
struct ProxyRequest {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    reply: mpsc::Sender<ProxyReply>,
}

enum ProxyReply {
    Response {
        status: u16,
        content_type: &'static str,
        body: Vec<u8>,
    },
    Stream {
        status: u16,
        content_type: String,
        extra_headers: Vec<(String, String)>,
        content_length: u64,
        reader: Box<dyn std::io::Read + Send>,
    },
    #[cfg(feature = "ace-bridge")]
    File(auto_web::http_file_service::FileReply),
    #[allow(dead_code)]
    Sse(std::sync::mpsc::Receiver<String>),
}

impl ProxyReply {
    fn json(status: u16, body: String) -> Self {
        ProxyReply::Response {
            status,
            content_type: "application/json",
            body: body.into_bytes(),
        }
    }
}

fn vm_retired_error(app_id: &str) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        format!(
            "ace.backend/vm-retired: in-process AutoVM back_proxy session for `{app_id}` is retired; use a2r Rust backend (`auto-web`) or native photo/media service"
        ),
    )
}

fn spawn_app_session(spec: &SessionSpec) -> std::io::Result<SessionHandle> {
    #[cfg(feature = "ace-bridge")]
    {
        if let Some(handle) = av_backend::merged::spawn_registered(spec)? {
            return Ok(handle);
        }
        av_backend::spawn(spec)
    }
    #[cfg(not(feature = "ace-bridge"))]
    {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            format!("ACE/AV backend for `{}` requires the ace-bridge feature", spec.app_id),
        ))
    }
}

/// 启动 native proxy：绑定端口、注册原生 media/photo 路由、进入 accept 循环。
pub fn start(config: BackProxyConfig) -> std::io::Result<RunningProxy> {
    start_proxy(config, None)
}

fn start_proxy(
    config: BackProxyConfig,
    browser_files: Option<Arc<browser_files::BrowserFiles>>,
) -> std::io::Result<RunningProxy> {
    let want_port = if config.port != 0 {
        config.port
    } else {
        std::env::var("AUTO_GALLERY_PROXY_PORT")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(DEFAULT_PROXY_PORT)
    };
    let (listener, port) = if browser_files.is_some() {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        (listener, port)
    } else {
        bind_with_fallback(want_port)?
    };

    let mut sessions = HashMap::new();
    let mut catalog: HashMap<String, SessionSpec> = HashMap::new();
    for spec in &config.sessions {
        if config.lazy_sessions {
            catalog.insert(spec.app_id.clone(), spec.clone());
            continue;
        }
        sessions.insert(spec.app_id.clone(), spawn_app_session(spec)?);
    }

    let shared = Arc::new(ProxyShared {
        browser_files,
        sessions: std::sync::Mutex::new(sessions),
        lazy: config.lazy_sessions,
        catalog: std::sync::Mutex::new(catalog),
        native_media: std::sync::Mutex::new({
            let base = format!("http://127.0.0.1:{port}");
            let mut map = HashMap::new();
            for app in &config.native_media {
                let root = auto_media_core::media_service::resolve_root(app.media_root.as_deref());
                map.insert(
                    app.app_id.clone(),
                    NativeMediaState {
                        app_id: app.app_id.clone(),
                        root,
                        base: base.clone(),
                        index: std::sync::Mutex::new(None),
                    },
                );
            }
            map
        }),
        native_photos: std::sync::Mutex::new({
            let base = format!("http://127.0.0.1:{port}");
            let mut map = HashMap::new();
            for app in &config.native_photos {
                let root = crate::ui::photo_service::resolve_root(app.photo_root.as_deref());
                map.insert(
                    app.app_id.clone(),
                    NativePhotoState {
                        app_id: app.app_id.clone(),
                        query: Arc::new(std::sync::Mutex::new(
                            auto_media_core::photo_service::PhotoQueryService::new(root.clone()),
                        )),
                        root,
                        base: base.clone(),
                    },
                );
            }
            map
        }),
        sys_kill_policies: std::sync::Mutex::new(HashMap::new()),
    });
    let listener_shared = shared.clone();
    std::thread::Builder::new()
        .name("native-proxy-listener".to_string())
        .spawn(move || listener_main(listener, listener_shared))?;

    Ok(RunningProxy { port, shared })
}

fn bind_with_fallback(want: u16) -> std::io::Result<(TcpListener, u16)> {
    for off in 0..10u32 {
        let port = want as u32 + off;
        if port > u16::MAX as u32 {
            break;
        }
        match TcpListener::bind(("127.0.0.1", port as u16)) {
            Ok(l) => return Ok((l, port as u16)),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied
                ) =>
            {
                log::warn!(
                    "[native-proxy] port {port} unavailable ({:?}), trying next",
                    e.kind()
                );
            }
            Err(e) => return Err(e),
        }
    }
    log::warn!(
        "[native-proxy] preferred range {want}..={} exhausted, binding OS-assigned port",
        want.saturating_add(9)
    );
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    Ok((listener, port))
}

impl RunningProxy {
    pub fn open_file_session(&self, spec: SessionSpec) -> std::io::Result<FileBackendSession> {
        open_file_session(&self.shared, self.port, &spec, Arc::new(FileSession::default()))
    }

    pub fn has_session(&self, app_id: &str) -> bool {
        if self.shared.sessions.lock().unwrap().contains_key(app_id) {
            return true;
        }
        self.shared.lazy && self.shared.catalog.lock().unwrap().contains_key(app_id)
    }

    pub fn add_session(&self, spec: SessionSpec) -> std::io::Result<()> {
        Err(vm_retired_error(&spec.app_id))
    }

    pub fn add_native_media(&self, app: NativeMediaApp) {
        let base = format!("http://127.0.0.1:{}", self.port);
        let root = auto_media_core::media_service::resolve_root(app.media_root.as_deref());
        let app_id = app.app_id.clone();
        self.shared.native_media.lock().unwrap().insert(
            app_id,
            NativeMediaState {
                app_id: app.app_id,
                root,
                base,
                index: std::sync::Mutex::new(None),
            },
        );
    }

    pub fn add_native_photo(&self, app: NativePhotoApp) {
        let base = format!("http://127.0.0.1:{}", self.port);
        let root = crate::ui::photo_service::resolve_root(app.photo_root.as_deref());
        let app_id = app.app_id.clone();
        self.shared.native_photos.lock().unwrap().insert(
            app_id,
            NativePhotoState {
                app_id: app.app_id,
                query: Arc::new(std::sync::Mutex::new(
                    auto_media_core::photo_service::PhotoQueryService::new(root.clone()),
                )),
                root,
                base,
            },
        );
    }

    pub fn remove_app(&self, app_id: &str) -> Option<std::thread::JoinHandle<()>> {
        let join = remove_session(&self.shared, app_id);
        self.shared.native_media.lock().unwrap().remove(app_id);
        self.shared.native_photos.lock().unwrap().remove(app_id);
        self.shared.sys_kill_policies.lock().unwrap().remove(app_id);
        join
    }

    pub fn base_url_for(&self, app_id: &str) -> String {
        format!("http://127.0.0.1:{}/apps/{app_id}", self.port)
    }

    pub fn add_native_photo_at(&self, app_id: &str, photo_root: Option<String>, base: &str) {
        ProxyShared::register_photo(
            &self.shared,
            NativePhotoApp {
                app_id: app_id.to_string(),
                photo_root,
            },
            base,
        );
    }

    pub fn photo_query_stats(
        &self,
        app_id: &str,
    ) -> Option<auto_media_core::photo_service::QueryStats> {
        self.shared.photo_query_stats(app_id)
    }

    pub fn set_sys_kill_policy(&self, app_id: &str, policy: SysKillPolicy) {
        self.shared
            .sys_kill_policies
            .lock()
            .unwrap()
            .insert(app_id.to_string(), policy);
    }
}

#[cfg(feature = "ace-bridge")]
pub fn native_json_for_tests(
    session: &FileBackendSession,
    verb: &str,
    target: &str,
    body: Option<&str>,
) -> Result<String, String> {
    session.native_json(verb, target, body)
}

#[cfg(feature = "ace-bridge")]
pub struct ExternalBridgeTestHandle {
    tx: Option<mpsc::Sender<ProxyRequest>>,
    join: Option<std::thread::JoinHandle<()>>,
}

#[cfg(feature = "ace-bridge")]
impl ExternalBridgeTestHandle {
    pub fn send_for_tests(
        &self,
        method: &str,
        path: &str,
        reply: mpsc::Sender<(u16, String)>,
    ) {
        let Some(tx) = &self.tx else {
            return;
        };
        let (raw_tx, raw_rx) = mpsc::channel();
        let _ = tx.send(ProxyRequest {
            method: method.into(),
            path: path.into(),
            query: String::new(),
            headers: Vec::new(),
            body: Vec::new(),
            reply: raw_tx,
        });
        if let Ok(ProxyReply::Response { status, body, .. }) = raw_rx.recv() {
            let _ = reply.send((status, String::from_utf8_lossy(&body).into_owned()));
        }
    }
}

#[cfg(feature = "ace-bridge")]
impl Drop for ExternalBridgeTestHandle {
    fn drop(&mut self) {
        drop(self.tx.take());
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

#[cfg(feature = "ace-bridge")]
pub fn spawn_external_bridge_for_tests(
    spec: &SessionSpec,
    has_call: fn(&str) -> bool,
    call: fn(&str, &str) -> Result<String, String>,
) -> std::io::Result<ExternalBridgeTestHandle> {
    let handle = av_backend::spawn_external_bridge(spec, has_call, call)?;
    Ok(ExternalBridgeTestHandle {
        tx: Some(handle.tx),
        join: handle.join,
    })
}

fn file_nonce() -> std::io::Result<String> {
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce)
        .map_err(|error| std::io::Error::other(format!("file session entropy: {error}")))?;
    Ok(format!("{:032x}", u128::from_be_bytes(nonce)))
}

#[cfg(feature = "ace-bridge")]
fn new_in_process_session(
    shared: &Arc<ProxyShared>,
    app_id: &str,
) -> std::io::Result<FileBackendSession> {
    let key = format!("{FILE_SESSION_PREFIX}{}", file_nonce()?);
    Ok(FileBackendSession {
        key,
        port: 0,
        access: Arc::new(FileSession::default()),
        shared: shared.clone(),
        app_id: app_id.to_string(),
    })
}

fn open_file_session(
    _shared: &Arc<ProxyShared>,
    _port: u16,
    spec: &SessionSpec,
    _access: Arc<FileSession>,
) -> std::io::Result<FileBackendSession> {
    Err(vm_retired_error(&spec.app_id))
}

fn remove_session(shared: &ProxyShared, key: &str) -> Option<std::thread::JoinHandle<()>> {
    let mut handle = shared.sessions.lock().unwrap().remove(key)?;
    if let Some(access) = handle.file_access.take() {
        access.close();
    }
    handle.join.take()
}

fn listener_main(listener: TcpListener, shared: Arc<ProxyShared>) {
    while shared.browser_files.as_ref().is_none_or(|files| files.is_active()) {
        let stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(20));
                continue;
            }
            Err(_) => continue,
        };
        let shared = shared.clone();
        std::thread::Builder::new()
            .name("native-proxy-conn".to_string())
            .spawn(move || {
                let _ = serve_connection(stream, &shared);
            })
            .ok();
    }
}

struct ParsedRequest {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn serve_connection(mut stream: TcpStream, shared: &Arc<ProxyShared>) -> std::io::Result<()> {
    if shared.browser_files.is_some() {
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    }
    let req = match read_request(&mut stream)? {
        Some(r) => r,
        None => return Ok(()),
    };

    let no_store = req
        .path
        .strip_prefix("/apps/")
        .is_some_and(|path| path.starts_with(FILE_SESSION_PREFIX));
    if let Some(files) = &shared.browser_files {
        if (no_store || req.path == browser_files::SESSION_PATH) && !files.permits(&req) {
            return write_response(
                &mut stream,
                ProxyReply::json(404, error_json("file session unavailable")),
                true,
            );
        }
        if req.path == browser_files::SESSION_PATH {
            return files.serve_session(stream, shared, &req);
        }
    }
    let reply = route_request(shared, &req);
    write_response(&mut stream, reply, no_store)?;
    Ok(())
}

fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<ParsedRequest>> {
    let mut reader = std::io::BufReader::new(stream);
    let mut request_line = String::new();
    let n = reader.read_line(&mut request_line)?;
    if n == 0 {
        return Ok(None);
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    if method.is_empty() || target.is_empty() {
        return Ok(None);
    }
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target, String::new()),
    };

    let mut headers = Vec::new();
    let mut content_length = 0usize;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim().to_string();
            if k == "content-length" {
                content_length = v.parse().unwrap_or(0);
            }
            headers.push((k, v));
        }
    }
    if content_length > MAX_BODY_BYTES {
        return Ok(None);
    }
    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }
    Ok(Some(ParsedRequest {
        method,
        path,
        query,
        headers,
        body,
    }))
}

fn route_request(shared: &ProxyShared, req: &ParsedRequest) -> ProxyReply {
    if req.path == "/__backproxy/log" {
        let app = req
            .query
            .split('&')
            .find_map(|p| p.strip_prefix("app="))
            .map(url_decode)
            .unwrap_or_default();
        let body = if app.is_empty() {
            serde_json::json!({ "apps": Vec::<String>::new() }).to_string()
        } else {
            serde_json::json!({ "app": app, "lines": Vec::<String>::new() }).to_string()
        };
        return ProxyReply::json(200, body);
    }
    let Some(rest) = req.path.strip_prefix("/apps/") else {
        return ProxyReply::json(
            404,
            error_json("native-proxy: path must start with /apps/<id>/"),
        );
    };
    let (app_id, sub_path) = match rest.split_once('/') {
        Some((id, rest)) => (id.to_string(), format!("/{rest}")),
        None => {
            return ProxyReply::json(
                404,
                error_json("native-proxy: path must start with /apps/<id>/"),
            )
        }
    };
    if !app_id.starts_with(FILE_SESSION_PREFIX) {
        if let Some(reply) = route_shared_resource(shared, req, &app_id, &sub_path) {
            return reply;
        }
        if let Some(reply) = check_sys_kill_policy(shared, req, &app_id, &sub_path) {
            return reply;
        }
        if shared.lazy && !shared.sessions.lock().unwrap().contains_key(&app_id) {
            if shared.catalog.lock().unwrap().contains_key(&app_id) {
                return ProxyReply::json(
                    503,
                    error_json(&format!(
                        "ace.backend/vm-retired: in-process AutoVM back_proxy session for `{app_id}` is retired"
                    )),
                );
            }
        }
    }
    let session = shared
        .sessions
        .lock()
        .unwrap()
        .get(&app_id)
        .map(|handle| (handle.tx.clone(), handle.file_access.clone()));
    let Some((tx, file_access)) = session else {
        return ProxyReply::json(
            404,
            error_json(&format!("native-proxy: unknown app `{app_id}`")),
        );
    };
    if let Some(access) = file_access {
        if sub_path.starts_with("/api/__auto/media/") {
            return access
                .media_response(&req.method, &sub_path, media_validator(req))
                .map(media_reply)
                .unwrap_or_else(|| ProxyReply::json(404, error_json("media unavailable")));
        }
    }
    let (reply_tx, reply_rx) = mpsc::channel::<ProxyReply>();
    let sent = tx.send(ProxyRequest {
        method: req.method.clone(),
        path: sub_path,
        query: req.query.clone(),
        headers: req.headers.clone(),
        body: req.body.clone(),
        reply: reply_tx,
    });
    if sent.is_err() {
        return ProxyReply::json(
            503,
            error_json(&format!("native-proxy: session for `{app_id}` is gone")),
        );
    }
    match reply_rx.recv_timeout(std::time::Duration::from_secs(REQUEST_TIMEOUT_SECS)) {
        Ok(mut reply) => {
            if app_id.starts_with(FILE_SESSION_PREFIX) {
                if let Some(files) = &shared.browser_files {
                    files.scope_media_uri(&app_id, &mut reply);
                }
            }
            reply
        }
        Err(_) => ProxyReply::json(
            502,
            error_json(&format!("native-proxy: session for `{app_id}` timed out")),
        ),
    }
}

#[cfg(feature = "ace-bridge")]
pub fn register_checked_photos(app_id: &str, photo_root: Option<String>, base: &str) {
    native_files::add_native_photo(app_id, photo_root, base);
}

#[cfg(feature = "ace-bridge")]
pub fn unregister_checked_photos(app_id: &str) {
    native_files::remove_native_photo(app_id);
}

#[cfg(feature = "ace-bridge")]
pub fn has_checked_photos(app_id: &str) -> bool {
    native_files::has_native_photo(app_id)
}

#[cfg(feature = "ace-bridge")]
pub fn open_checked_photo_session(app_id: &str) -> std::io::Result<FileBackendSession> {
    native_files::open_photo_only(app_id).map_err(std::io::Error::other)
}

#[cfg(feature = "ace-bridge")]
pub fn open_checked_file_session(spec: SessionSpec) -> std::io::Result<FileBackendSession> {
    native_files::open_app(&spec).map_err(std::io::Error::other)
}

#[cfg(feature = "ace-bridge")]
pub fn checked_photo_query_stats(
    app_id: &str,
) -> Option<auto_media_core::photo_service::QueryStats> {
    native_files::photo_query_stats(app_id)
}

fn check_sys_kill_policy(
    shared: &ProxyShared,
    req: &ParsedRequest,
    app_id: &str,
    sub_path: &str,
) -> Option<ProxyReply> {
    if !req.method.eq_ignore_ascii_case("POST") || sub_path != SYS_KILL_ROUTE {
        return None;
    }
    let policy = shared
        .sys_kill_policies
        .lock()
        .unwrap()
        .get(app_id)
        .cloned()?;
    let pid = serde_json::from_slice::<serde_json::Value>(&req.body)
        .ok()
        .and_then(|v| v.get("pid").and_then(|p| p.as_i64()))
        .and_then(|p| i32::try_from(p).ok());
    let reason = match policy {
        SysKillPolicy::AllowAll => return None,
        SysKillPolicy::Deny { reason } => reason,
        SysKillPolicy::AllowedPids(allowed) => {
            if matches!(pid, Some(p) if allowed.contains(&p)) {
                return None;
            }
            format!(
                "host policy denied process termination for ungranted pid {}",
                pid.map_or_else(|| "<missing>".to_string(), |p| p.to_string())
            )
        }
    };
    Some(ProxyReply::json(
        403,
        serde_json::json!({
            "ok": false,
            "code": SYS_KILL_PERMISSION_DENIED,
            "error": reason,
            "pid": pid,
        })
        .to_string(),
    ))
}

fn route_shared_resource(
    shared: &ProxyShared,
    req: &ParsedRequest,
    app_id: &str,
    sub_path: &str,
) -> Option<ProxyReply> {
    if let Some(reply) = shared.try_native_media(app_id, sub_path, req) {
        return Some(reply);
    }
    if let Some(reply) = shared.try_native_photos(app_id, sub_path, req) {
        return Some(reply);
    }
    if sub_path.starts_with("/api/__auto/media/") {
        return auto_host_runtime::host_runtime::http_shims::media_response_for_vm_request(
            &req.method,
            sub_path,
            media_validator(req),
        )
        .map(media_reply);
    }
    None
}

fn media_validator(req: &ParsedRequest) -> Option<&str> {
    req.headers
        .iter()
        .find(|(key, _)| key == "if-none-match")
        .map(|(_, value)| value.as_str())
}

fn media_reply(response: auto_media_core::image_pipeline::MediaHttpResponse) -> ProxyReply {
    let mut content_type = "application/octet-stream".to_owned();
    let mut advertised_length = None;
    let mut extra_headers = Vec::new();
    for (key, value) in response.headers {
        if key.eq_ignore_ascii_case("content-type") {
            content_type = value;
        } else if key.eq_ignore_ascii_case("content-length") {
            advertised_length = value.parse::<u64>().ok();
        } else {
            extra_headers.push((key, value));
        }
    }
    let content_length = response
        .body
        .as_ref()
        .map(|body| body.len() as u64)
        .or(advertised_length)
        .unwrap_or_default();
    let body = response.body.unwrap_or_else(|| Arc::from(Vec::new()));
    ProxyReply::Stream {
        status: response.status,
        content_type,
        extra_headers,
        content_length,
        reader: Box::new(std::io::Cursor::new(body)),
    }
}

#[cfg(feature = "ace-bridge")]
fn write_file_response(
    stream: &mut impl std::io::Write,
    reply: auto_web::http_file_service::FileReply,
    no_store: bool,
) -> std::io::Result<()> {
    use auto_web::http_file_service::FileReplyBody;
    use futures::StreamExt;

    let status = reqwest::StatusCode::from_u16(reply.status).map_err(std::io::Error::other)?;
    write!(
        stream,
        "HTTP/1.1 {} {}\r\nConnection: close\r\n",
        status.as_u16(),
        status.canonical_reason().unwrap_or(""),
    )?;
    if no_store {
        stream.write_all(b"Cache-Control: no-store\r\n")?;
    }
    for (key, value) in reply.headers {
        if !no_store || !key.eq_ignore_ascii_case("Cache-Control") {
            write!(stream, "{key}: {value}\r\n")?;
        }
    }
    stream.write_all(b"\r\n")?;
    match reply.body {
        FileReplyBody::None => Ok(()),
        FileReplyBody::Inline(body) => stream.write_all(&body),
        FileReplyBody::Stream(mut body) => {
            while let Some(chunk) = futures::executor::block_on(body.next()) {
                stream.write_all(&chunk?)?;
            }
            Ok(())
        }
    }
}

fn write_response(stream: &mut TcpStream, reply: ProxyReply, no_store: bool) -> std::io::Result<()> {
    let reply = match reply {
        ProxyReply::Sse(rx) => {
            let head =
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n";
            stream.write_all(head.as_bytes())?;
            stream.flush()?;
            for msg in rx {
                let frame = format!("data: {msg}\n\n");
                if stream.write_all(frame.as_bytes()).is_err() || stream.flush().is_err() {
                    break;
                }
            }
            return Ok(());
        }
        #[cfg(feature = "ace-bridge")]
        ProxyReply::File(reply) => return write_file_response(stream, reply, no_store),
        other => other,
    };
    let (status, content_type, extra_headers, body_source) = match reply {
        #[cfg(feature = "ace-bridge")]
        ProxyReply::File(_) => unreachable!("File handled in the outer match"),
        ProxyReply::Response {
            status,
            content_type,
            body,
        } => (
            status,
            content_type.to_string(),
            Vec::<(String, String)>::new(),
            BodySource::Bytes(body),
        ),
        ProxyReply::Sse(_) => unreachable!("Sse handled in the outer match"),
        ProxyReply::Stream {
            status,
            content_type,
            extra_headers,
            content_length,
            reader,
        } => (
            status,
            content_type,
            extra_headers,
            BodySource::Reader {
                content_length,
                reader,
            },
        ),
    };
    let reason = match status {
        200 => "OK",
        206 => "Partial Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        416 => "Range Not Satisfiable",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "OK",
    };
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nConnection: close\r\n"
    );
    if no_store {
        head.push_str("Cache-Control: no-store\r\n");
    }
    for (k, v) in &extra_headers {
        if no_store && k.eq_ignore_ascii_case("cache-control") {
            continue;
        }
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    match body_source {
        BodySource::Bytes(body) => {
            head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
            stream.write_all(head.as_bytes())?;
            stream.write_all(&body)?;
        }
        BodySource::Reader {
            content_length,
            mut reader,
        } => {
            head.push_str(&format!("Content-Length: {content_length}\r\n\r\n"));
            stream.write_all(head.as_bytes())?;
            let mut buf = [0u8; 64 * 1024];
            let mut remaining = content_length;
            while remaining > 0 {
                let want = buf.len().min(remaining as usize);
                let n = reader.read(&mut buf[..want])?;
                if n == 0 {
                    break;
                }
                stream.write_all(&buf[..n])?;
                remaining -= n as u64;
            }
        }
    }
    stream.flush()
}

enum BodySource {
    Bytes(Vec<u8>),
    #[allow(dead_code)]
    Reader {
        content_length: u64,
        reader: Box<dyn std::io::Read + Send>,
    },
}

fn error_json(msg: &str) -> String {
    format!("{{\"error\":{}}}", serde_json::json!(msg))
}

impl ProxyShared {
    fn try_native_media(
        &self,
        app_id: &str,
        sub_path: &str,
        req: &ParsedRequest,
    ) -> Option<ProxyReply> {
        let media = self.native_media.lock().unwrap();
        let state = media.get(app_id)?;
        if sub_path == "/api/media/scan" && req.method == "GET" {
            return Some(Self::media_scan(state));
        }
        if let Some(id) = sub_path
            .strip_prefix("/api/media/stream/")
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
        {
            if req.method == "GET" || req.method == "HEAD" {
                let range = req
                    .headers
                    .iter()
                    .find(|(k, _)| k == "range")
                    .map(|(_, v)| v.clone());
                return Some(Self::media_stream(
                    state,
                    &id,
                    range.as_deref(),
                    req.method == "HEAD",
                ));
            }
        }
        None
    }

    fn media_scan(state: &NativeMediaState) -> ProxyReply {
        let Some(root) = &state.root else {
            return ProxyReply::json(200, "{\"entries\":[],\"root_missing\":false}".to_string());
        };
        if !root.exists() {
            return ProxyReply::json(200, "{\"entries\":[],\"root_missing\":true}".to_string());
        }
        let mut guard = state.index.lock().unwrap();
        let index = guard.get_or_insert_with(|| {
            auto_media_core::media_service::index_directory(root).unwrap_or_default()
        });
        let mut out = String::from("{\"entries\":[");
        for (i, e) in index.entries.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let (artist, song_title) =
                auto_media_core::media_service::parse_artist_and_title(&e.name);
            let album = if e.rel_dir.is_empty() {
                "本地单曲".to_string()
            } else {
                e.rel_dir.clone()
            };
            let index_str = format!("{:02}", i + 1);
            let abs = format!(
                "{}/apps/{}/api/media/stream/{}",
                state.base, state.app_id, e.id
            );
            out.push_str(
                &serde_json::json!({
                    "id": &e.id,
                    "index": i + 1,
                    "index_str": index_str,
                    "title": auto_media_core::media_service::display_title(&e.name),
                    "song_title": song_title,
                    "artist": artist,
                    "album": album,
                    "is_liked": false,
                    "name": &e.name,
                    "rel_dir": &e.rel_dir,
                    "relative_path": &e.relative_path,
                    "extension": &e.extension,
                    "bytes": e.bytes,
                    "size_str": auto_media_core::media_service::human_size(e.bytes),
                    "url": abs,
                    "audio_url": abs,
                    "video_url": abs,
                })
                .to_string(),
            );
        }
        out.push_str("],\"root_missing\":false}");
        ProxyReply::json(200, out)
    }

    fn media_stream(
        state: &NativeMediaState,
        id: &str,
        range: Option<&str>,
        head_only: bool,
    ) -> ProxyReply {
        use auto_media_core::media_service::{
            content_range, content_type, find, parse_range, StreamPlan,
        };
        let Some(root) = &state.root else {
            return ProxyReply::json(503, error_json("media root not configured"));
        };
        let mut guard = state.index.lock().unwrap();
        let index = guard.get_or_insert_with(|| {
            auto_media_core::media_service::index_directory(root).unwrap_or_default()
        });
        let Some(entry) = find(index, id) else {
            return ProxyReply::json(404, error_json(&format!("unknown media id `{id}`")));
        };
        let path = root.join(&entry.relative_path);
        let Ok(file) = std::fs::File::open(&path) else {
            return ProxyReply::json(
                404,
                error_json(&format!("media file missing: {}", entry.name)),
            );
        };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        let plan = parse_range(range, len);
        if matches!(plan, StreamPlan::Unsatisfiable) {
            return ProxyReply::Response {
                status: 416,
                content_type: "application/json",
                body: error_json("range not satisfiable").into_bytes(),
            };
        }
        let (status, start, end) = match &plan {
            StreamPlan::Full => (200u16, 0u64, len.saturating_sub(1)),
            StreamPlan::Partial { start, end } => (206u16, *start, *end),
            StreamPlan::Unsatisfiable => unreachable!(),
        };
        let content_length = plan.content_length(len);
        let ct = content_type(&entry.extension);
        let mut extra_headers = vec![
            ("Accept-Ranges".to_string(), "bytes".to_string()),
            ("Cache-Control".to_string(), "no-store".to_string()),
        ];
        if status == 206 {
            extra_headers.push(("Content-Range".to_string(), content_range(start, end, len)));
        }
        ProxyReply::Stream {
            status,
            content_type: ct.to_string(),
            extra_headers,
            content_length: if head_only { 0 } else { content_length },
            reader: if head_only {
                Box::new(std::io::empty())
            } else {
                use std::io::{Seek, SeekFrom};
                let mut f = file;
                let _ = f.seek(SeekFrom::Start(start));
                Box::new(f.take(content_length))
            },
        }
    }
}

impl ProxyShared {
    fn try_native_photos(
        &self,
        app_id: &str,
        sub_path: &str,
        req: &ParsedRequest,
    ) -> Option<ProxyReply> {
        if photo_query::is_query_path(sub_path) {
            return self.try_native_photo_query(app_id, sub_path, req);
        }
        let photos = self.native_photos.lock().unwrap();
        let state = photos.get(app_id)?;
        if sub_path == "/api/photos/scan" && req.method == "GET" {
            let query = parse_query(&req.query);
            let dir = query.get("dir").map(String::as_str).unwrap_or_default();
            let summary = query.get("entries").is_some_and(|value| value == "0");
            return Some(Self::photo_scan(state, dir, summary));
        }
        if let Some(id) = sub_path.strip_prefix("/api/photos/thumb/") {
            if !id.is_empty() && matches!(req.method.as_str(), "GET" | "HEAD") {
                let width = parse_query(&req.query)
                    .get("w")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(260);
                return Some(Self::photo_thumb(state, id, width, req.method == "HEAD"));
            }
        }
        if let Some(id) = sub_path
            .strip_prefix("/api/photos/full/")
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
        {
            if req.method == "GET" || req.method == "HEAD" {
                return Some(Self::photo_full(state, &id, req.method == "HEAD"));
            }
        }
        None
    }

    fn try_native_photo_query(
        &self,
        app_id: &str,
        sub_path: &str,
        req: &ParsedRequest,
    ) -> Option<ProxyReply> {
        let photos = self.native_photos.lock().unwrap();
        let state = photos.get(app_id)?;
        let (query, base) = (state.query.clone(), state.base.clone());
        drop(photos);
        photo_query::reply(&query, app_id, &base, sub_path, req)
    }

    fn register_photo(shared: &ProxyShared, app: NativePhotoApp, base: &str) {
        let root = crate::ui::photo_service::resolve_root(app.photo_root.as_deref());
        shared.native_photos.lock().unwrap().insert(
            app.app_id.clone(),
            NativePhotoState {
                app_id: app.app_id,
                query: Arc::new(std::sync::Mutex::new(
                    auto_media_core::photo_service::PhotoQueryService::new(root.clone()),
                )),
                root,
                base: base.to_string(),
            },
        );
    }

    pub fn photo_query_stats(
        &self,
        app_id: &str,
    ) -> Option<auto_media_core::photo_service::QueryStats> {
        let photos = self.native_photos.lock().unwrap();
        let stats = photos.get(app_id)?.query.lock().unwrap().stats();
        Some(stats)
    }

    fn photo_scan(state: &NativePhotoState, dir: &str, summary: bool) -> ProxyReply {
        let Some(root) = &state.root else {
            return ProxyReply::json(
                200,
                "{\"entries\":[],\"dirs\":[],\"root_missing\":false}".to_string(),
            );
        };
        if !root.exists() {
            return ProxyReply::json(
                200,
                "{\"entries\":[],\"dirs\":[],\"root_missing\":true}".to_string(),
            );
        }
        let listing = match crate::ui::photo_service::list_directory(root, dir) {
            Ok(l) => l,
            Err(_) => return ProxyReply::json(400, error_json("illegal dir segment")),
        };
        let mut out = String::from("{\"dir\":");
        out.push_str(&serde_json::json!(listing.dir_rel).to_string());
        out.push_str(",\"entries\":[");
        for (i, e) in listing.images.iter().enumerate().filter(|_| !summary) {
            if i > 0 {
                out.push(',');
            }
            let abs_thumb = format!(
                "{}/apps/{}/api/photos/thumb/{}",
                state.base, state.app_id, e.id
            );
            let abs_full = format!(
                "{}/apps/{}/api/photos/full/{}",
                state.base, state.app_id, e.id
            );
            out.push_str(
                &serde_json::json!({
                    "id": &e.id,
                    "index": i + 1,
                    "title": crate::ui::photo_service::display_title(&e.name),
                    "name": &e.name,
                    "rel_dir": &e.rel_dir,
                    "relative_path": &e.relative_path,
                    "extension": &e.extension,
                    "bytes": e.bytes,
                    "size_str": crate::ui::photo_service::human_size(e.bytes),
                    "width": e.width,
                    "height": e.height,
                    "date": crate::ui::photo_service::date_label(e.mtime),
                    "sort_key": e.mtime,
                    "thumb_url": abs_thumb,
                    "full_url": abs_full,
                })
                .to_string(),
            );
        }
        out.push_str("],\"dirs\":[");
        for (i, d) in listing.dirs.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(
                &serde_json::json!({
                    "name": &d.name,
                    "rel_path": &d.rel_path,
                    "image_count": d.image_count,
                })
                .to_string(),
            );
        }
        out.push_str("],\"root_missing\":false}");
        ProxyReply::json(200, out)
    }

    fn photo_entry_for(
        state: &NativePhotoState,
        id: &str,
    ) -> Result<crate::ui::photo_service::PhotoEntry, ProxyReply> {
        let Some(root) = &state.root else {
            return Err(ProxyReply::json(
                503,
                error_json("photo root not configured"),
            ));
        };
        let Some(rel) = crate::ui::photo_service::resolve_token(root, id) else {
            return Err(ProxyReply::json(
                404,
                error_json(&format!("unknown photo id `{id}`")),
            ));
        };
        crate::ui::photo_service::photo_from_rel(root, &rel)
            .ok_or_else(|| ProxyReply::json(404, error_json("photo file missing")))
    }

    fn photo_thumb(state: &NativePhotoState, id: &str, width: u32, head_only: bool) -> ProxyReply {
        let entry = match Self::photo_entry_for(state, id) {
            Ok(e) => e,
            Err(reply) => return reply,
        };
        let root = state.root.as_ref().expect("photo_entry_for checked root");
        match crate::ui::photo_service::render_thumbnail(root, &entry, width) {
            Ok(bytes) => {
                let len = bytes.len() as u64;
                ProxyReply::Stream {
                    status: 200,
                    content_type: "image/jpeg".to_string(),
                    extra_headers: vec![("Cache-Control".to_string(), "no-store".to_string())],
                    content_length: len,
                    reader: if head_only {
                        Box::new(std::io::empty())
                    } else {
                        Box::new(std::io::Cursor::new(bytes))
                    },
                }
            }
            Err(e) => ProxyReply::json(500, error_json(&e)),
        }
    }

    fn photo_full(state: &NativePhotoState, id: &str, head_only: bool) -> ProxyReply {
        let entry = match Self::photo_entry_for(state, id) {
            Ok(e) => e,
            Err(reply) => return reply,
        };
        let root = state.root.as_ref().expect("photo_entry_for checked root");
        let path = crate::ui::photo_service::rel_to_path(root, &entry.relative_path);
        let Ok(file) = std::fs::File::open(&path) else {
            return ProxyReply::json(
                404,
                error_json(&format!("photo file missing: {}", entry.name)),
            );
        };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        ProxyReply::Stream {
            status: 200,
            content_type: crate::ui::photo_service::content_type(&entry.extension).to_string(),
            extra_headers: vec![("Cache-Control".to_string(), "no-store".to_string())],
            content_length: len,
            reader: if head_only {
                Box::new(std::io::empty())
            } else {
                Box::new(file)
            },
        }
    }
}

fn parse_query(query: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        out.insert(url_decode(k), url_decode(v));
    }
    out
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
