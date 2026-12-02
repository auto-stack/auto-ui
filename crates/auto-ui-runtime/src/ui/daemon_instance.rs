//! PLAN-083 T-03 + PLAN-141：daemon 跨进程启动协调与受管服务身份核验。
//!
//! 目标（Windows 本地共享服务）：
//! - 两个独立宿主同时冷启同一声明 daemon 时，**只允许 spawn 一次**；输家有限等待后
//!   复用已验证实例；失败/进程退出/超时释放所有权；不同数据根与相同端点必须具名拒绝；
//!   普通端口占用仍拒绝。
//! - 当声明启用 `strict_identity: true`（如 AutoGet）时，在投递宿主配置和受管凭据前，
//!   额外核验 `127.0.0.1:<port>` 的实际 IPv4 TCP 监听进程就是当前受管实例：
//!   1. 首次启动在释放子进程句柄前捕获 `(pid, creation_time, executable_path)`，就绪后
//!      核对唯一精确回环监听者 == `spawned.pid`（无 `0.0.0.0` 冲突）、存活、创建时刻与
//!      规范化映像路径，再原子写入 `InstanceMarker`（`pid` 为服务监听 PID，附 `host_pid`、
//!      `process_creation_time`、`executable_path`、`generation`）。
//!   2. 可信复用绝不允许 marker 缺席或缺少进程身份字段；必须实时核对 TCP 监听表、存活、
//!      创建时刻（防 PID 复用）与声明可执行路径。
//!   3. 服务退出重启时，锁内见 `NoListener` 先清陈旧 marker 再重启并递增代次；未受管占用者
//!      存活时具名拒绝，不 spawn、不投递凭据。
//!
//! 与 [`super::osconfig_daemon`] 的关系：本模块负责"谁可以 spawn 与端点归属核验"，
//! 健康核验/就绪预算/接口合同全部复用 [`super::osconfig_daemon::ensure_generic_io`] 族语义。

use std::path::{Path, PathBuf};

use super::osconfig_daemon::{DaemonIo, DaemonStatus, GenericDaemon, HealthSpec, HealthVerdict};

/// 跨进程身份（身份键 + 数据根 + 端点 + 用户）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceIdentity {
    /// 受管实例键（manifest `daemon.instance_key`，缺席 = 条目 id）。
    pub instance_key: String,
    /// 规范化数据根（`%VAR%`/`$VAR` 已展开；`None` = 未声明）。
    pub data_root: Option<PathBuf>,
    /// 端点端口（同端点必须同实例身份）。
    pub port: u16,
    /// 当前用户（不同用户不共享本地实例范围）。
    pub user: String,
}

impl InstanceIdentity {
    /// 从声明组装：`instance_key` 缺省 = daemon 名；数据根按进程环境展开。
    pub fn from_declaration(
        name: &str,
        port: u16,
        instance_key: Option<&str>,
        data_root: Option<&str>,
    ) -> Self {
        Self {
            instance_key: instance_key
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .unwrap_or(name)
                .to_string(),
            data_root: data_root
                .map(|raw| PathBuf::from(super::osconfig_daemon::expand_env_path(raw))),
            port,
            user: current_user(),
        }
    }

    /// 规范化身份串（标记/锁同源；避免大小写与分隔符别名）。
    pub fn normalized(&self) -> String {
        let root = self
            .data_root
            .as_deref()
            .map(normalize_path_text)
            .unwrap_or_else(|| "<none>".to_string());
        format!(
            "user={}|key={}|port={}|root={}",
            self.user, self.instance_key, self.port, root
        )
    }

    /// 身份短哈希（锁/标记文件名；blake3 已在本 crate 依赖内）。
    pub fn identity_hash(&self) -> String {
        blake3::hash(self.normalized().as_bytes()).to_hex()[..16].to_string()
    }

    /// 实例范围目录（`AUTO_UI_DAEMON_SCOPE_DIR` 显式覆盖 >
    /// `%LOCALAPPDATA%/auto-ui/daemon-instances` > 临时目录）。测试/运维可
    /// 用显式覆盖隔离，不污染真实用户范围。
    pub fn scope_dir(&self) -> PathBuf {
        if let Some(explicit) = std::env::var_os("AUTO_UI_DAEMON_SCOPE_DIR") {
            return PathBuf::from(explicit);
        }
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        base.join("auto-ui").join("daemon-instances")
    }

    /// 锁文件路径——**按端口**（端点互斥）：同端点不同数据根/实例键也必须
    /// 先争同一把锁，赢家写标记，输家读标记后具名拒绝（不能各起一份）。
    pub fn lock_path(&self) -> PathBuf {
        self.scope_dir().join(format!("port-{}.lock", self.port))
    }

    /// 实例标记路径——**按端口**（同端点唯一 owner；身份差异由标记内容判定）。
    pub fn marker_path(&self) -> PathBuf {
        self.scope_dir()
            .join(format!("port-{}.instance.json", self.port))
    }
}

/// 当前用户名（身份组成；缺省 `unknown`——同一用户范围内协调）。
fn current_user() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .map(|user| user.trim().to_ascii_lowercase())
        .ok()
        .filter(|user| !user.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

fn normalize_path_text(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let stripped = raw
        .strip_prefix("//?/")
        .or_else(|| raw.strip_prefix("//./"))
        .unwrap_or(&raw);
    let trimmed = stripped.trim_end_matches('/');
    if cfg!(windows) {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_string()
    }
}

/// 规范化可执行文件路径（优先 canonicalize 消除相对段，剥除 Windows `\\?\` 前缀，
/// 统一 `/` 分隔并在 Windows 上小写化，供声明 `bin` 与 OS 映像路径精确比对）。
pub fn normalize_executable_path(path: &Path) -> String {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    normalize_path_text(&resolved)
}

/// 宿主刚拉起的 daemon 进程身份（在释放子进程句柄前采集，避免 PID 复用竞态）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnedProcess {
    pub pid: u32,
    pub creation_time: Option<u64>,
    pub executable_path: Option<String>,
}

/// 指定端口在 IPv4 TCP 监听表中的实际监听归属。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoopbackListeners {
    /// 绑定在 `127.0.0.1:<port>` 的监听进程 PID 列表（去重）。
    pub loopback_pids: Vec<u32>,
    /// 绑定在 `0.0.0.0:<port>` 的监听进程 PID 列表（去重；用于识别通配占用冲突）。
    pub wildcard_pids: Vec<u32>,
}

/// 实时查询到的进程生命周期与映像身份。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessIdentityInfo {
    pub pid: u32,
    pub alive: bool,
    pub creation_time: Option<u64>,
    pub executable_path: Option<String>,
}

/// 已通过严格身份核验的受管 daemon 公开身份（不含任何凭据）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedDaemonInstance {
    pub instance_key: String,
    pub data_root: Option<String>,
    pub port: u16,
    /// 实际监听 `127.0.0.1:<port>` 的受管服务进程 PID。
    pub pid: u32,
    /// Windows FILETIME（100ns UTC）进程创建时刻，用于防 PID 复用。
    pub creation_time: u64,
    /// 规范化可执行文件路径。
    pub executable_path: String,
    /// 实例代次（每次重启单调递增）。
    pub generation: u64,
    /// 拉起该实例的宿主进程 PID（诊断区分宿主与服务）。
    pub host_pid: Option<u32>,
}

impl VerifiedDaemonInstance {
    /// 非敏感公开描述（诊断/日志用，绝不含凭据）。
    pub fn describe(&self) -> String {
        format!(
            "instance_key={} port={} pid={} creation_time={} gen={} bin={}",
            self.instance_key,
            self.port,
            self.pid,
            self.creation_time,
            self.generation,
            self.executable_path
        )
    }
}

/// `ensure_shared_verified_io` 的结果：保留原 [`DaemonStatus`] 并附带已核验公开身份。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedEnsureOutcome {
    pub status: DaemonStatus,
    pub verified: Option<VerifiedDaemonInstance>,
}

/// 实例标记（赢家写；输家核对身份）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InstanceMarker {
    pub instance_key: String,
    #[serde(default)]
    pub data_root: Option<String>,
    pub port: u16,
    /// 实际 daemon 服务监听进程 PID（兼容旧测试回退为调用方 PID）。
    pub pid: u32,
    pub started_at: u64,
    /// PLAN-141：受管服务进程创建时刻（Windows FILETIME 100ns UTC；旧格式缺席为 None）。
    #[serde(default)]
    pub process_creation_time: Option<u64>,
    /// PLAN-141：规范化服务可执行路径（旧格式缺席为 None）。
    #[serde(default)]
    pub executable_path: Option<String>,
    /// PLAN-141：受管实例代次（每次重启单调递增；旧格式缺席为 0）。
    #[serde(default)]
    pub generation: u64,
    /// PLAN-141：拉起该实例的宿主 PID（明确区分宿主与服务监听 PID）。
    #[serde(default)]
    pub host_pid: Option<u32>,
}

impl InstanceMarker {
    /// 以自身进程身份写标记（兼容既有非严格调用与单测）。
    pub fn write_for(identity: &InstanceIdentity) -> Result<Self, String> {
        let prev_gen = Self::read(identity).map(|m| m.generation).unwrap_or(0);
        let marker = Self {
            instance_key: identity.instance_key.clone(),
            data_root: identity
                .data_root
                .as_deref()
                .map(|path| normalize_path_text(path)),
            port: identity.port,
            pid: std::process::id(),
            started_at: current_unix_secs(),
            process_creation_time: None,
            executable_path: None,
            generation: prev_gen.saturating_add(1),
            host_pid: Some(std::process::id()),
        };
        Self::write_atomic(identity, &marker)?;
        Ok(marker)
    }

    /// PLAN-141：写入包含真实受管服务进程身份的标记（原子替换，防并发半截读）。
    pub fn write_managed(
        identity: &InstanceIdentity,
        spawned: &SpawnedProcess,
        prev_generation: u64,
    ) -> Result<Self, String> {
        let marker = Self {
            instance_key: identity.instance_key.clone(),
            data_root: identity
                .data_root
                .as_deref()
                .map(|path| normalize_path_text(path)),
            port: identity.port,
            pid: spawned.pid,
            started_at: current_unix_secs(),
            process_creation_time: spawned.creation_time,
            executable_path: spawned.executable_path.clone(),
            generation: prev_generation.saturating_add(1),
            host_pid: Some(std::process::id()),
        };
        Self::write_atomic(identity, &marker)?;
        Ok(marker)
    }

    fn write_atomic(identity: &InstanceIdentity, marker: &Self) -> Result<(), String> {
        let path = identity.marker_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("实例标记目录不可建（{}）：{err}", parent.display()))?;
        }
        let body =
            serde_json::to_vec(marker).map_err(|err| format!("实例标记序列化失败：{err}"))?;
        let tmp_name = format!(
            "port-{}.instance.tmp.{}.{}",
            identity.port,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        );
        let tmp_path = path
            .parent()
            .map(|p| p.join(&tmp_name))
            .unwrap_or_else(|| PathBuf::from(&tmp_name));
        std::fs::write(&tmp_path, &body)
            .map_err(|err| format!("实例标记临时文件写入失败（{}）：{err}", tmp_path.display()))?;
        if let Err(err) = replace_file_atomic(&tmp_path, &path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("实例标记替换失败（{}）：{err}", path.display()));
        }
        Ok(())
    }

    /// 读取（缺席/损坏 → None；不把坏标记当身份）。
    pub fn read(identity: &InstanceIdentity) -> Option<Self> {
        let raw = std::fs::read(identity.marker_path()).ok()?;
        serde_json::from_slice(&raw).ok()
    }

    /// 标记与期望身份是否一致（数据根按规范化文本比较）。
    pub fn matches(&self, identity: &InstanceIdentity) -> bool {
        let expected_root = identity.data_root.as_deref().map(normalize_path_text);
        self.instance_key == identity.instance_key
            && self.port == identity.port
            && self.data_root == expected_root
    }

    /// 非敏感描述（日志用）。
    pub fn describe(&self) -> String {
        format!(
            "instance_key={} port={} data_root={} pid={} gen={}",
            self.instance_key,
            self.port,
            self.data_root.as_deref().unwrap_or("<none>"),
            self.pid,
            self.generation
        )
    }
}

fn current_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

#[cfg(windows)]
fn replace_file_atomic(from: &Path, to: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x0000_0001;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x0000_0008;
    extern "system" {
        fn MoveFileExW(
            existing_file_name: *const u16,
            new_file_name: *const u16,
            flags: u32,
        ) -> i32;
    }
    let src: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
    let dst: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
    let ok = unsafe {
        MoveFileExW(
            src.as_ptr(),
            dst.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().to_string())
    }
}

#[cfg(not(windows))]
fn replace_file_atomic(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::rename(from, to).map_err(|err| err.to_string())
}

// ─────────────────────────────────────────────────────────────────────────
// PLAN-141：Windows 原生 IPv4 回环监听表与进程身份核验（零新增 Cargo 依赖）
// ─────────────────────────────────────────────────────────────────────────

/// 查询 IPv4 TCP 监听表中指定端口的监听归属（区分 `127.0.0.1` 与 `0.0.0.0`）。
#[cfg(windows)]
pub fn query_loopback_listeners(port: u16) -> Result<LoopbackListeners, String> {
    use std::ffi::c_void;
    const AF_INET: u32 = 2;
    const TCP_TABLE_OWNER_PID_LISTENER: u32 = 3;
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct MibTcpRowOwnerPid {
        state: u32,
        local_addr: u32,
        local_port: u32,
        remote_addr: u32,
        remote_port: u32,
        owning_pid: u32,
    }

    #[link(name = "iphlpapi")]
    extern "system" {
        fn GetExtendedTcpTable(
            tcp_table: *mut c_void,
            size: *mut u32,
            order: i32,
            af: u32,
            table_class: u32,
            reserved: u32,
        ) -> u32;
    }

    let mut size: u32 = 0;
    let first = unsafe {
        GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut size,
            0,
            AF_INET,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        )
    };
    if first != ERROR_INSUFFICIENT_BUFFER && first != 0 {
        return Err(format!("GetExtendedTcpTable 预查询失败（错误码 {first}）"));
    }
    if (size as usize) < std::mem::size_of::<u32>() {
        size = std::mem::size_of::<u32>() as u32;
    }

    let mut buffer = Vec::new();
    for _ in 0..4 {
        buffer.resize(size as usize, 0u8);
        let status = unsafe {
            GetExtendedTcpTable(
                buffer.as_mut_ptr() as *mut c_void,
                &mut size,
                0,
                AF_INET,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if status == 0 {
            break;
        }
        if status == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        return Err(format!("GetExtendedTcpTable 查询失败（错误码 {status}）"));
    }

    if buffer.len() < std::mem::size_of::<u32>() {
        return Err("GetExtendedTcpTable 返回缓冲区过短".to_string());
    }
    let count = u32::from_ne_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]) as usize;
    let row_size = std::mem::size_of::<MibTcpRowOwnerPid>();
    let required = std::mem::size_of::<u32>().saturating_add(count.saturating_mul(row_size));
    if buffer.len() < required {
        return Err(format!(
            "GetExtendedTcpTable 缓冲区截断（len={} < required={}）",
            buffer.len(),
            required
        ));
    }

    let loopback_ip = u32::from_ne_bytes([127, 0, 0, 1]);
    let wildcard_ip = u32::from_ne_bytes([0, 0, 0, 0]);
    let mut out = LoopbackListeners::default();
    let rows_base = unsafe { buffer.as_ptr().add(std::mem::size_of::<u32>()) };
    for index in 0..count {
        let row = unsafe {
            std::ptr::read_unaligned(rows_base.add(index * row_size) as *const MibTcpRowOwnerPid)
        };
        let local_port = (((row.local_port & 0xFF) << 8) | ((row.local_port >> 8) & 0xFF)) as u16;
        if local_port != port {
            continue;
        }
        if row.local_addr == loopback_ip {
            if !out.loopback_pids.contains(&row.owning_pid) {
                out.loopback_pids.push(row.owning_pid);
            }
        } else if row.local_addr == wildcard_ip {
            if !out.wildcard_pids.contains(&row.owning_pid) {
                out.wildcard_pids.push(row.owning_pid);
            }
        }
    }
    Ok(out)
}

#[cfg(not(windows))]
pub fn query_loopback_listeners(_port: u16) -> Result<LoopbackListeners, String> {
    Err("当前平台不支持 Windows IPv4 TCP 监听进程核验".to_string())
}

#[cfg(windows)]
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct WinFileTime {
    low_date_time: u32,
    high_date_time: u32,
}

#[cfg(windows)]
impl WinFileTime {
    fn as_u64(self) -> u64 {
        ((self.high_date_time as u64) << 32) | (self.low_date_time as u64)
    }
}

/// 从已持有的 Windows 进程句柄采集存活态、创建时刻与规范化映像路径
/// （供 `RealDaemonIo::spawn_with_identity` 在释放 `Child` 前零竞态采集）。
#[cfg(windows)]
pub(crate) fn query_process_identity_from_handle(
    pid: u32,
    handle: *mut std::ffi::c_void,
) -> Result<ProcessIdentityInfo, String> {
    use std::ffi::c_void;
    const WAIT_OBJECT_0: u32 = 0x0000_0000;
    const WAIT_TIMEOUT: u32 = 0x0000_0102;
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

    #[link(name = "kernel32")]
    extern "system" {
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        fn GetProcessTimes(
            process: *mut c_void,
            creation_time: *mut WinFileTime,
            exit_time: *mut WinFileTime,
            kernel_time: *mut WinFileTime,
            user_time: *mut WinFileTime,
        ) -> i32;
        fn QueryFullProcessImageNameW(
            process: *mut c_void,
            flags: u32,
            exe_name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn GetLastError() -> u32;
    }

    if handle.is_null() {
        return Err(format!("进程句柄为空（pid={pid}）"));
    }
    let wait = unsafe { WaitForSingleObject(handle, 0) };
    let alive = match wait {
        WAIT_TIMEOUT => true,
        WAIT_OBJECT_0 => false,
        other => {
            return Err(format!(
                "WaitForSingleObject 判定进程存活失败（pid={pid}，返回值 {other:#x}）"
            ))
        }
    };

    let mut creation = WinFileTime::default();
    let mut exit = WinFileTime::default();
    let mut kernel = WinFileTime::default();
    let mut user = WinFileTime::default();
    let times_ok = unsafe {
        GetProcessTimes(
            handle,
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    let creation_time = if times_ok != 0 && creation.as_u64() != 0 {
        Some(creation.as_u64())
    } else {
        None
    };

    let mut buf_len: usize = 1024;
    let mut executable_path = None;
    loop {
        let mut buf = vec![0u16; buf_len];
        let mut out_len = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut out_len) };
        if ok != 0 {
            let text = String::from_utf16_lossy(&buf[..out_len as usize]);
            if !text.is_empty() {
                executable_path = Some(normalize_executable_path(Path::new(&text)));
            }
            break;
        }
        let err = unsafe { GetLastError() };
        if err == ERROR_INSUFFICIENT_BUFFER && buf_len < 32_768 {
            buf_len *= 2;
            continue;
        }
        break;
    }

    Ok(ProcessIdentityInfo {
        pid,
        alive,
        creation_time,
        executable_path,
    })
}

/// 按 PID 查询进程存活态、创建时刻与规范化映像路径。
/// 按 PID 查询进程存活态、创建时刻与规范化映像路径。
/// 进程不存在返回 `Ok(None)`；权限不足或系统调用失败返回 `Err`（fail-closed）。
#[cfg(windows)]
pub fn query_process_identity(pid: u32) -> Result<Option<ProcessIdentityInfo>, String> {
    use std::ffi::c_void;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const ERROR_INVALID_PARAMETER: u32 = 87;

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }

    if pid == 0 {
        return Ok(None);
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        let err = unsafe { GetLastError() };
        if err == ERROR_INVALID_PARAMETER {
            return Ok(None);
        }
        return Err(format!("OpenProcess(pid={pid}) 失败（错误码 {err}）"));
    }
    struct HandleGuard(*mut c_void);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }
    let _guard = HandleGuard(handle);
    query_process_identity_from_handle(pid, handle).map(Some)
}

#[cfg(not(windows))]
pub fn query_process_identity(_pid: u32) -> Result<Option<ProcessIdentityInfo>, String> {
    Err("当前平台不支持 Windows 进程身份核验".to_string())
}

/// 跨进程启动锁（Drop 释放；Windows 由句柄关闭释放）。
#[derive(Debug)]
pub struct InstanceLock {
    path: PathBuf,
    file: std::fs::File,
    remove_on_drop: bool,
}

/// 取锁结果。
#[derive(Debug)]
pub enum LockOutcome {
    Acquired(InstanceLock),
    /// 另一进程持有（输家路径：有限等待 + 复用已验证实例）。
    Busy,
    /// 文件系统错误（具名；调用方 Offline 有因）。
    Io(String),
}

impl InstanceLock {
    /// 非阻塞取锁。
    pub fn try_acquire(identity: &InstanceIdentity) -> LockOutcome {
        let path = identity.lock_path();
        if let Some(parent) = path.parent() {
            if let Err(err) = std::fs::create_dir_all(parent) {
                return LockOutcome::Io(format!("锁目录不可建（{}）：{err}", parent.display()));
            }
        }
        match open_exclusive(&path) {
            Ok((file, created_new)) => {
                // 写入持有人标记（诊断用；不参与身份判定）。
                if let Ok(mut handle) = file.try_clone() {
                    use std::io::Write;
                    let holder = format!(
                        "pid={} identity={}\n",
                        std::process::id(),
                        identity.normalized()
                    );
                    let _ = handle.write_all(holder.as_bytes());
                }
                LockOutcome::Acquired(InstanceLock {
                    path,
                    file,
                    remove_on_drop: created_new,
                })
            }
            Err(OpenError::Busy) => LockOutcome::Busy,
            Err(OpenError::Io(err)) => {
                LockOutcome::Io(format!("锁文件打开失败（{}）：{err}", path.display()))
            }
        }
    }

    /// 锁文件路径（诊断）。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 显式释放（Drop 同效；失败路径提前释放以便下一次冷启）。
    pub fn release(self) {
        drop(self);
    }

    /// 句柄（测试/诊断；持有时长即所有权）。
    pub fn holder_pid(&self) -> Option<u32> {
        let raw = std::fs::read_to_string(&self.path).ok()?;
        raw.trim()
            .strip_prefix("pid=")?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        // Windows：句柄关闭即释放（不删文件，避免删除/重建竞态）。
        // 非 Windows 回退：删除自建锁文件（否则下次取锁必 Busy）。
        #[cfg(not(windows))]
        {
            if self.remove_on_drop {
                let _ = std::fs::remove_file(&self.path);
            }
        }
        #[cfg(windows)]
        {
            let _ = &self.remove_on_drop;
        }
    }
}

enum OpenError {
    Busy,
    Io(std::io::Error),
}

/// Windows：`share_mode(0)` 独占打开（第二个打开者必失败）。文件已存在则
/// 复用同一 inode（不做删除/重建竞态）。
#[cfg(windows)]
fn open_exclusive(path: &Path) -> Result<(std::fs::File, bool), OpenError> {
    use std::os::windows::fs::OpenOptionsExt;
    let existed = path.exists();
    match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .share_mode(0)
        .open(path)
    {
        Ok(file) => Ok((file, !existed)),
        Err(err) => {
            // ERROR_SHARING_VIOLATION(32) / ERROR_LOCK_VIOLATION(33)
            if matches!(err.raw_os_error(), Some(32) | Some(33)) {
                Err(OpenError::Busy)
            } else {
                Err(OpenError::Io(err))
            }
        }
    }
}

/// 非 Windows 回退：`create_new` 原子创建 + 陈旧 TTL 回收（Windows 是
/// 合同平台；此臂只保证开发机可测）。
#[cfg(not(windows))]
fn open_exclusive(path: &Path) -> Result<(std::fs::File, bool), OpenError> {
    match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(file) => Ok((file, true)),
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
            let stale = std::fs::metadata(path)
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|modified| modified.elapsed().ok())
                .map(|age| age.as_secs() > 120)
                .unwrap_or(false);
            if stale {
                let _ = std::fs::remove_file(path);
                if let Ok(file) = std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create_new(true)
                    .open(path)
                {
                    return Ok((file, true));
                }
            }
            Err(OpenError::Busy)
        }
        Err(err) => Err(OpenError::Io(err)),
    }
}

/// 共享 daemon 协调参数。
#[derive(Debug, Clone)]
pub struct SharedEnsureOptions {
    /// 就绪预算（含等待赢家 + spawn 后轮询）。
    pub budget: std::time::Duration,
    /// 输家等待赢家的上限（≤ `budget`）。
    pub lock_wait: std::time::Duration,
    /// PLAN-141：是否启用严格受管服务身份核验（缺省 `false`，保留既有兼容模式）。
    pub strict_identity: bool,
}

impl Default for SharedEnsureOptions {
    fn default() -> Self {
        Self {
            budget: std::time::Duration::from_secs(5),
            lock_wait: std::time::Duration::from_secs(5),
            strict_identity: false,
        }
    }
}

/// 健康探测（与 ensure 同一合同；只探不孵）。经 [`DaemonIo::health`] 走
/// 注入的执行环境——真实路径即 [`super::osconfig_daemon::probe_health`]。
fn probe(
    io: &mut dyn DaemonIo,
    generic: &GenericDaemon,
    timeout: std::time::Duration,
) -> HealthVerdict {
    let spec = HealthSpec::declaring(&generic.url, generic.health_interface.as_deref(), timeout);
    io.health(&spec)
}

/// 兼容模式复用前的身份核对：标记在场必须一致；缺席仅允许在健康已核验下复用。
fn verify_owner_compat(identity: &InstanceIdentity) -> Result<Option<InstanceMarker>, String> {
    match InstanceMarker::read(identity) {
        Some(marker) if !marker.matches(identity) => Err(format!(
            "端口 {} 已被不同实例占用（本机期望 {}；在位 {}）——拒绝共享，需由 profile/实例键隔离",
            identity.port,
            identity.normalized(),
            marker.describe()
        )),
        other => Ok(other),
    }
}

/// 严格模式身份核验错误分类：区分明确冲突与可能由并发写标记窗口导致的未就绪。
#[derive(Debug, Clone)]
enum StrictVerifyError {
    /// 明确身份冲突（如不同实例键/数据根或映像路径不符）。
    Conflict(String),
    /// 缺少标记、陈旧标记或当前监听者与标记不一致（快路径需回落到锁门终判）。
    Unverified(String),
    /// 系统 TCP 监听表或进程查询失败（fail-closed）。
    QueryFailed(String),
}

impl StrictVerifyError {
    fn into_reason(self) -> String {
        match self {
            StrictVerifyError::Conflict(r)
            | StrictVerifyError::Unverified(r)
            | StrictVerifyError::QueryFailed(r) => r,
        }
    }
}

/// 核验端口的精确 IPv4 回环监听者恰好唯一且为 `expected_pid`。
fn verify_unique_loopback_listener(
    port: u16,
    expected_pid: u32,
    io: &mut dyn DaemonIo,
) -> Result<(), StrictVerifyError> {
    let listeners = io
        .query_loopback_listeners(port)
        .map_err(|err| StrictVerifyError::QueryFailed(format!("端口 {port} 监听归属查询失败：{err}")))?;
    if !listeners.wildcard_pids.is_empty() {
        return Err(StrictVerifyError::Unverified(format!(
            "端口 {port} 存在非回环通配监听者（0.0.0.0 pids={:?}），拒绝采信服务身份",
            listeners.wildcard_pids
        )));
    }
    match listeners.loopback_pids.as_slice() {
        [actual] if *actual == expected_pid => Ok(()),
        [] => Err(StrictVerifyError::Unverified(format!(
            "端口 127.0.0.1:{port} 当前无 IPv4 监听记录（期望受管 pid={expected_pid}）"
        ))),
        [actual] => Err(StrictVerifyError::Unverified(format!(
            "端口 127.0.0.1:{port} 实际监听进程 pid={actual} 与受管记录 pid={expected_pid} 不匹配"
        ))),
        many => Err(StrictVerifyError::Unverified(format!(
            "端口 127.0.0.1:{port} 存在多个监听进程 {:?}，无法唯一归属受管 pid={expected_pid}",
            many
        ))),
    }
}

/// 严格核验进程存活、创建时刻与规范化映像路径。
fn verify_live_process(
    pid: u32,
    expected_creation_time: u64,
    expected_bin: &str,
    io: &mut dyn DaemonIo,
) -> Result<(), StrictVerifyError> {
    let info = io
        .inspect_process(pid)
        .map_err(|err| StrictVerifyError::QueryFailed(format!("受管进程 pid={pid} 身份查询失败：{err}")))?;
    let Some(info) = info else {
        return Err(StrictVerifyError::Unverified(format!(
            "受管服务进程 pid={pid} 已退出"
        )));
    };
    if !info.alive {
        return Err(StrictVerifyError::Unverified(format!(
            "受管服务进程 pid={pid} 不再存活"
        )));
    }
    if info.creation_time != Some(expected_creation_time) {
        return Err(StrictVerifyError::Unverified(format!(
            "受管服务进程 pid={pid} 创建时刻不匹配（期望 {expected_creation_time}，实际 {:?}；疑似 PID 复用或旧代次）",
            info.creation_time
        )));
    }
    match info.executable_path.as_deref() {
        Some(actual) if actual == expected_bin => Ok(()),
        other => Err(StrictVerifyError::Conflict(format!(
            "监听进程 pid={pid} 可执行路径不匹配（期望 {expected_bin}，实际 {}）",
            other.unwrap_or("<不可读>")
        ))),
    }
}

/// 严格模式复用核验：marker 必须存在且完整，且与实时监听表、进程存活、创建时刻和
/// 声明 `bin` 路径全部一致。
fn verify_strict_owner(
    identity: &InstanceIdentity,
    expected_bin: &str,
    io: &mut dyn DaemonIo,
) -> Result<VerifiedDaemonInstance, StrictVerifyError> {
    let Some(marker) = InstanceMarker::read(identity) else {
        return Err(StrictVerifyError::Unverified(format!(
            "端口 {} 缺少受管实例标记，当前监听者身份不可验证",
            identity.port
        )));
    };
    if !marker.matches(identity) {
        return Err(StrictVerifyError::Conflict(format!(
            "端口 {} 已被不同实例占用（本机期望 {}；在位 {}）——拒绝共享，需由 profile/实例键隔离",
            identity.port,
            identity.normalized(),
            marker.describe()
        )));
    }
    if marker.pid == 0 {
        return Err(StrictVerifyError::Unverified(format!(
            "端口 {} 的受管实例标记 pid 非法（0）",
            identity.port
        )));
    }
    let Some(creation_time) = marker.process_creation_time else {
        return Err(StrictVerifyError::Unverified(format!(
            "端口 {} 的实例标记缺少进程创建时刻（陈旧标记），身份不可验证",
            identity.port
        )));
    };
    let Some(marker_bin) = marker.executable_path.as_deref() else {
        return Err(StrictVerifyError::Unverified(format!(
            "端口 {} 的实例标记缺少可执行路径（陈旧标记），身份不可验证",
            identity.port
        )));
    };
    if marker_bin != expected_bin {
        return Err(StrictVerifyError::Conflict(format!(
            "端口 {} 的受管实例标记指向不同可执行文件（期望 {expected_bin}，标记 {marker_bin}）",
            identity.port
        )));
    }
    verify_unique_loopback_listener(identity.port, marker.pid, io)?;
    verify_live_process(marker.pid, creation_time, expected_bin, io)?;
    Ok(VerifiedDaemonInstance {
        instance_key: marker.instance_key,
        data_root: marker.data_root,
        port: marker.port,
        pid: marker.pid,
        creation_time,
        executable_path: marker_bin.to_string(),
        generation: marker.generation,
        host_pid: marker.host_pid,
    })
}

/// 共享 daemon 的跨进程 ensure（兼容入口，仅返回 [`DaemonStatus`]）。
pub fn ensure_shared_io(
    generic: &GenericDaemon,
    identity: &InstanceIdentity,
    io: &mut dyn DaemonIo,
    options: &SharedEnsureOptions,
) -> DaemonStatus {
    ensure_shared_verified_io(generic, identity, io, options).status
}

/// PLAN-141：共享 daemon 跨进程 ensure，返回 [`DaemonStatus`] 以及严格模式下的
/// [`VerifiedDaemonInstance`]。
///
/// 冻结语义：
/// - `options.strict_identity == false`：保持 PLAN-083 既有兼容模式（仅修正 spawn 后
///   marker 写入真实服务进程 PID）。
/// - `options.strict_identity == true`：
///   1. 快路径 `Ready` + `verify_strict_owner` 通过 → 立即复用；冲突 → 立即拒绝；
///      未就绪/缺 marker → 落入单实例锁门（防止与正在启动写 marker 的赢家竞态）。
///   2. 输家等待：在 `lock_wait` 内持续探测 `Ready` 且 `verify_strict_owner` 通过即复用；
///      冲突立即拒绝；锁释放后重试取锁。
///   3. 锁内：
///      - `Ready` → `verify_strict_owner` 通过即复用；否则终局具名拒绝且不 spawn。
///      - `NoListener` → 记录旧代次并删除旧 marker → spawn 并即时采集子进程身份 →
///        轮询至 `Ready` 且实际监听者 == spawned + 存活 + 创建时刻 + 映像路径一致 →
///        原子写新 marker → 复核一次后返回 `Running` + `Some(VerifiedDaemonInstance)`。
pub fn ensure_shared_verified_io(
    generic: &GenericDaemon,
    identity: &InstanceIdentity,
    io: &mut dyn DaemonIo,
    options: &SharedEnsureOptions,
) -> SharedEnsureOutcome {
    let expected_bin = if options.strict_identity {
        let Some(bin_path) = generic.bin.as_deref() else {
            return SharedEnsureOutcome {
                status: DaemonStatus::Offline(format!(
                    "daemon `{}` 启用严格身份核验但未配置 bin，拒绝复用未验证服务",
                    generic.name
                )),
                verified: None,
            };
        };
        if generic.health_interface.is_none() {
            return SharedEnsureOutcome {
                status: DaemonStatus::Offline(format!(
                    "daemon `{}` 启用严格身份核验但未声明 health_interface",
                    generic.name
                )),
                verified: None,
            };
        }
        Some(normalize_executable_path(bin_path))
    } else {
        None
    };

    let started = std::time::Instant::now();
    let deadline = started + options.budget;
    let lock_deadline = started + options.lock_wait;

    // 1. 快路径：已就绪 → 身份核对 → 复用。
    let first = probe(io, generic, std::time::Duration::from_millis(250));
    if matches!(first, HealthVerdict::Ready) {
        if let Some(expected_bin) = expected_bin.as_deref() {
            match verify_strict_owner(identity, expected_bin, io) {
                Ok(verified) => {
                    return SharedEnsureOutcome {
                        status: DaemonStatus::Running(generic.url.clone()),
                        verified: Some(verified),
                    }
                }
                Err(StrictVerifyError::Conflict(reason)) => {
                    return SharedEnsureOutcome {
                        status: DaemonStatus::Offline(reason),
                        verified: None,
                    }
                }
                Err(StrictVerifyError::Unverified(_)) | Err(StrictVerifyError::QueryFailed(_)) => {
                    // 落入第 2 步单实例锁门：若另一宿主正在写 marker，输家可等待收敛；
                    // 若无人持锁，锁内二次探测将直接终局具名拒绝。
                }
            }
        } else {
            return match verify_owner_compat(identity) {
                Ok(_) => SharedEnsureOutcome {
                    status: DaemonStatus::Running(generic.url.clone()),
                    verified: None,
                },
                Err(reason) => SharedEnsureOutcome {
                    status: DaemonStatus::Offline(reason),
                    verified: None,
                },
            };
        }
    }

    // 2. 取锁 → 锁内二次检查 → 仅无监听才 spawn。
    let mut last = first;
    let mut last_identity_err: Option<String> = None;
    loop {
        match InstanceLock::try_acquire(identity) {
            LockOutcome::Acquired(lock) => {
                let outcome = ensure_under_lock(
                    generic,
                    identity,
                    io,
                    &mut last,
                    deadline,
                    options.budget,
                    expected_bin.as_deref(),
                );
                // 锁在成功/失败后都释放：失败可让下一次冷启重试。
                drop(lock);
                return outcome;
            }
            LockOutcome::Io(reason) => {
                return SharedEnsureOutcome {
                    status: DaemonStatus::Offline(reason),
                    verified: None,
                }
            }
            LockOutcome::Busy => {
                // 3. 输家：有界等待 + 复用已验证实例。
                if std::time::Instant::now() >= lock_deadline {
                    let detail = last_identity_err
                        .clone()
                        .unwrap_or_else(|| last.reason());
                    return SharedEnsureOutcome {
                        status: DaemonStatus::Offline(format!(
                            "daemon `{}` 跨进程启动等待超时（{}ms；最后裁决：{}）",
                            generic.name,
                            options.lock_wait.as_millis(),
                            detail
                        )),
                        verified: None,
                    };
                }
                let verdict = probe(io, generic, std::time::Duration::from_millis(250));
                if matches!(verdict, HealthVerdict::Ready) {
                    if let Some(expected_bin) = expected_bin.as_deref() {
                        match verify_strict_owner(identity, expected_bin, io) {
                            Ok(verified) => {
                                return SharedEnsureOutcome {
                                    status: DaemonStatus::Running(generic.url.clone()),
                                    verified: Some(verified),
                                }
                            }
                            Err(StrictVerifyError::Conflict(reason)) => {
                                return SharedEnsureOutcome {
                                    status: DaemonStatus::Offline(reason),
                                    verified: None,
                                }
                            }
                            Err(other) => {
                                last_identity_err = Some(other.into_reason());
                            }
                        }
                    } else {
                        return match verify_owner_compat(identity) {
                            Ok(_) => SharedEnsureOutcome {
                                status: DaemonStatus::Running(generic.url.clone()),
                                verified: None,
                            },
                            Err(reason) => SharedEnsureOutcome {
                                status: DaemonStatus::Offline(reason),
                                verified: None,
                            },
                        };
                    }
                }
                last = verdict;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }
}

/// 锁内路径：二次探测 → spawn → 同接口轮询 → 身份核验 → 原子写标记。
fn ensure_under_lock(
    generic: &GenericDaemon,
    identity: &InstanceIdentity,
    io: &mut dyn DaemonIo,
    last: &mut HealthVerdict,
    deadline: std::time::Instant,
    budget: std::time::Duration,
    expected_bin: Option<&str>,
) -> SharedEnsureOutcome {
    let verdict = probe(io, generic, std::time::Duration::from_millis(800));
    match verdict {
        HealthVerdict::Ready => {
            if let Some(expected_bin) = expected_bin {
                return match verify_strict_owner(identity, expected_bin, io) {
                    Ok(verified) => SharedEnsureOutcome {
                        status: DaemonStatus::Running(generic.url.clone()),
                        verified: Some(verified),
                    },
                    Err(err) => SharedEnsureOutcome {
                        status: DaemonStatus::Offline(format!(
                            "daemon `{}` 端口 {} 身份核验失败：{}（占用者存活，未 spawn）",
                            generic.name,
                            identity.port,
                            err.into_reason()
                        )),
                        verified: None,
                    },
                };
            }
            return match verify_owner_compat(identity) {
                Ok(_) => SharedEnsureOutcome {
                    status: DaemonStatus::Running(generic.url.clone()),
                    verified: None,
                },
                Err(reason) => SharedEnsureOutcome {
                    status: DaemonStatus::Offline(reason),
                    verified: None,
                },
            };
        }
        HealthVerdict::NoListener => {}
        other => {
            if generic.health_interface.is_some() {
                *last = other.clone();
                return SharedEnsureOutcome {
                    status: DaemonStatus::Offline(format!(
                        "daemon `{}` 端口 {} 不可复用：{}（占用者存活，未 spawn）",
                        generic.name,
                        identity.port,
                        other.reason()
                    )),
                    verified: None,
                };
            }
            *last = other;
        }
    }

    let Some(path) = &generic.bin else {
        return SharedEnsureOutcome {
            status: DaemonStatus::Offline(format!(
                "daemon `{}` 未配置 bin（apps.manifest daemon.bin 缺席，只探不孵；health {} 不通）",
                generic.name, generic.url
            )),
            verified: None,
        };
    };

    // 重启前记录旧代次并清理陈旧 marker，避免新实例就绪前的窗口内被误读。
    let prev_generation = InstanceMarker::read(identity)
        .map(|marker| marker.generation)
        .unwrap_or(0);
    if expected_bin.is_some() {
        let _ = std::fs::remove_file(identity.marker_path());
    }

    let spawned = match io.spawn_with_identity(path, &generic.spawn_env()) {
        Ok(spawned) => spawned,
        Err(err) => {
            return SharedEnsureOutcome {
                status: DaemonStatus::Offline(format!(
                    "daemon `{}` spawn {} 失败: {err}",
                    generic.name,
                    path.display()
                )),
                verified: None,
            }
        }
    };

    // 严格模式必须立即拿到已启动进程的 PID、创建时刻与规范化映像路径。
    let strict_spawned = if let Some(expected_bin) = expected_bin {
        let Some(mut proc_info) = spawned.clone() else {
            return SharedEnsureOutcome {
                status: DaemonStatus::Offline(format!(
                    "daemon `{}` 严格身份核验失败：spawn 未返回受管进程身份",
                    generic.name
                )),
                verified: None,
            };
        };
        if proc_info.pid == 0 {
            return SharedEnsureOutcome {
                status: DaemonStatus::Offline(format!(
                    "daemon `{}` 严格身份核验失败：spawn 返回非法 pid=0",
                    generic.name
                )),
                verified: None,
            };
        }
        // 若 spawn 未直接填充 creation_time/executable_path，则立即按 PID 补查一次。
        if proc_info.creation_time.is_none() || proc_info.executable_path.is_none() {
            match io.inspect_process(proc_info.pid) {
                Ok(Some(inspected)) => {
                    if proc_info.creation_time.is_none() {
                        proc_info.creation_time = inspected.creation_time;
                    }
                    if proc_info.executable_path.is_none() {
                        proc_info.executable_path = inspected.executable_path;
                    }
                }
                Ok(None) => {
                    return SharedEnsureOutcome {
                        status: DaemonStatus::Offline(format!(
                            "daemon `{}` 刚启动的受管进程 pid={} 已提前退出",
                            generic.name, proc_info.pid
                        )),
                        verified: None,
                    }
                }
                Err(err) => {
                    return SharedEnsureOutcome {
                        status: DaemonStatus::Offline(format!(
                            "daemon `{}` 刚启动进程 pid={} 身份不可查：{err}",
                            generic.name, proc_info.pid
                        )),
                        verified: None,
                    }
                }
            }
        }
        let Some(creation_time) = proc_info.creation_time else {
            return SharedEnsureOutcome {
                status: DaemonStatus::Offline(format!(
                    "daemon `{}` 严格身份核验失败：无法获取进程 pid={} 的创建时刻",
                    generic.name, proc_info.pid
                )),
                verified: None,
            };
        };
        let actual_bin = proc_info.executable_path.as_deref().unwrap_or("<不可读>");
        if actual_bin != expected_bin {
            return SharedEnsureOutcome {
                status: DaemonStatus::Offline(format!(
                    "daemon `{}` 严格身份核验失败：启动进程 pid={} 映像路径不匹配（期望 {expected_bin}，实际 {actual_bin}）",
                    generic.name, proc_info.pid
                )),
                verified: None,
            };
        }
        Some((proc_info, creation_time))
    } else {
        None
    };

    // spawn 后按同一接口轮询（2xx 早到不算 ready；错接口立即拒绝）。
    let mut marker_written = false;
    let mut result: Option<String> = None;
    let mut verified_out: Option<VerifiedDaemonInstance> = None;
    let mut last_identity_err: Option<String> = None;

    loop {
        // 严格模式：若刚启动的子进程在就绪前已退出，立即具名失败，避免空等预算。
        if let (Some(expected_bin), Some((proc_info, creation_time))) =
            (expected_bin, strict_spawned.as_ref())
        {
            match verify_live_process(proc_info.pid, *creation_time, expected_bin, io) {
                Ok(()) => {}
                Err(StrictVerifyError::Conflict(reason))
                | Err(StrictVerifyError::QueryFailed(reason)) => {
                    result = Some(format!(
                        "daemon `{}` 启动后进程身份异常：{reason}",
                        generic.name
                    ));
                    break;
                }
                Err(StrictVerifyError::Unverified(reason)) => {
                    result = Some(format!(
                        "daemon `{}` 受管进程在就绪前退出或失效：{reason}",
                        generic.name
                    ));
                    break;
                }
            }
        }

        let poll_verdict = probe(io, generic, std::time::Duration::from_millis(250));
        match poll_verdict {
            HealthVerdict::Ready => {
                if let (Some(expected_bin), Some((proc_info, creation_time))) =
                    (expected_bin, strict_spawned.as_ref())
                {
                    // 核验端口实际监听者就是本次启动的受管进程。
                    if let Err(err) =
                        verify_unique_loopback_listener(identity.port, proc_info.pid, io)
                    {
                        match err {
                            StrictVerifyError::QueryFailed(reason) => {
                                result = Some(format!(
                                    "daemon `{}` 就绪期监听归属查询失败：{reason}",
                                    generic.name
                                ));
                                break;
                            }
                            other => {
                                last_identity_err = Some(other.into_reason());
                                // 继续等到截止，防止极端调度下监听表或竞态尚未收敛；
                                // 若持续不匹配则超时具名拒绝，绝不写 marker 也不投递凭据。
                            }
                        }
                    } else if let Err(err) =
                        verify_live_process(proc_info.pid, *creation_time, expected_bin, io)
                    {
                        result = Some(format!(
                            "daemon `{}` 就绪期进程身份复核失败：{}",
                            generic.name,
                            err.into_reason()
                        ));
                        break;
                    } else {
                        match InstanceMarker::write_managed(identity, proc_info, prev_generation) {
                            Ok(_) => {
                                marker_written = true;
                                // 原子写完标记后再做一次完整严格核验，确保持久状态与实时监听一致。
                                match verify_strict_owner(identity, expected_bin, io) {
                                    Ok(verified) => {
                                        verified_out = Some(verified);
                                        break;
                                    }
                                    Err(err) => {
                                        result = Some(format!(
                                            "daemon `{}` 写入受管标记后复核失败：{}",
                                            generic.name,
                                            err.into_reason()
                                        ));
                                        break;
                                    }
                                }
                            }
                            Err(err) => {
                                result = Some(format!(
                                    "daemon `{}` 严格模式实例标记写入失败（无法建立可信复用证据）：{err}",
                                    generic.name
                                ));
                                break;
                            }
                        }
                    }
                } else {
                    // 兼容模式：尽量记录真实 daemon PID；写失败不推翻就绪。
                    let write_res = match &spawned {
                        Some(proc_info) if proc_info.pid != 0 => {
                            InstanceMarker::write_managed(identity, proc_info, prev_generation)
                        }
                        _ => InstanceMarker::write_for(identity),
                    };
                    if let Err(err) = write_res {
                        eprintln!(
                            "[plan083] 实例标记写入失败（daemon `{}`）：{err}",
                            generic.name
                        );
                    } else {
                        marker_written = true;
                    }
                    break;
                }
            }
            HealthVerdict::WrongInterface {
                status,
                expected,
                actual,
            } => {
                result = Some(format!(
                    "daemon `{}` 就绪期接口不匹配（HTTP {status}，期望 {expected}，实际 {}；拒绝复用 {}）",
                    generic.name,
                    actual.as_deref().unwrap_or("<缺席>"),
                    path.display()
                ));
                break;
            }
            other => *last = other,
        }
        if std::time::Instant::now() >= deadline {
            let detail = last_identity_err
                .clone()
                .unwrap_or_else(|| last.reason());
            result = Some(format!(
                "daemon `{}` 就绪超时（{}ms；最后裁决：{}；{}）",
                generic.name,
                budget.as_millis(),
                detail,
                path.display()
            ));
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    match result {
        Some(reason) => {
            if marker_written {
                let _ = std::fs::remove_file(identity.marker_path());
            }
            SharedEnsureOutcome {
                status: DaemonStatus::Offline(reason),
                verified: None,
            }
        }
        None => SharedEnsureOutcome {
            status: DaemonStatus::Running(generic.url.clone()),
            verified: verified_out,
        },
    }
}

// ─────────────────────────────────────────────────────────────────────────
// 测试：锁互斥/身份/标记 + PLAN-141 严格受管服务身份核验（进程内）
// 跨进程真进程门禁见 `crates/auto-ui-runtime/tests/featurepack_daemon_hosting.rs`。
// ─────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// 实例范围目录是进程级环境变量——本模块测试串行化，避免并行互相覆盖。
    static SCOPE_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    struct ScopeGuard {
        root: PathBuf,
        _guard: std::sync::MutexGuard<'static, ()>,
    }

    impl Drop for ScopeGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
            std::env::remove_var("AUTO_UI_DAEMON_SCOPE_DIR");
        }
    }

    fn identity_fixture(tag: &str) -> (InstanceIdentity, ScopeGuard) {
        let guard = SCOPE_ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let root = std::env::temp_dir().join(format!(
            "autoui-083-inst-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::env::set_var("AUTO_UI_DAEMON_SCOPE_DIR", &root);
        let identity = InstanceIdentity::from_declaration(
            "015-notes",
            17819,
            Some("notes:it"),
            Some(root.join("data").to_string_lossy().as_ref()),
        );
        (
            identity,
            ScopeGuard {
                root,
                _guard: guard,
            },
        )
    }

    #[test]
    fn identity_normalization_is_stable_and_distinct() {
        let root = std::env::temp_dir().join("autoui-083-identity");
        let a = InstanceIdentity::from_declaration(
            "015-notes",
            17819,
            Some("notes"),
            Some(root.join("Data").to_string_lossy().as_ref()),
        );
        let b = InstanceIdentity::from_declaration(
            "015-notes",
            17819,
            Some("notes"),
            Some(root.join("data/").to_string_lossy().as_ref()),
        );
        assert_eq!(
            a.normalized(),
            b.normalized(),
            "大小写/分隔符/尾斜杠不产生别名"
        );
        let c = InstanceIdentity::from_declaration("015-notes", 17819, Some("notes"), None);
        assert_ne!(a.normalized(), c.normalized(), "数据根参与身份");
        let d = InstanceIdentity::from_declaration("015-notes", 17820, Some("notes"), None);
        assert_ne!(c.normalized(), d.normalized(), "端点参与身份");
        assert_eq!(a.identity_hash().len(), 16);
    }

    #[test]
    fn lock_is_exclusive_and_released_on_drop() {
        let (identity, _scope) = identity_fixture("lock");
        let first = match InstanceLock::try_acquire(&identity) {
            LockOutcome::Acquired(lock) => lock,
            other => panic!("首取应成功，实际 {other:?}"),
        };
        match InstanceLock::try_acquire(&identity) {
            LockOutcome::Busy => {}
            other => panic!("占用期第二次取锁必须 Busy，实际 {other:?}"),
        }
        first.release();
        match InstanceLock::try_acquire(&identity) {
            LockOutcome::Acquired(lock) => lock.release(),
            other => panic!("释放后可再取，实际 {other:?}"),
        }
    }

    #[test]
    fn marker_roundtrip_and_identity_match() {
        let (identity, _scope) = identity_fixture("marker");
        let marker = InstanceMarker::write_for(&identity).expect("写标记");
        assert_eq!(marker.pid, std::process::id());
        let read = InstanceMarker::read(&identity).expect("读标记");
        assert_eq!(read, marker);
        assert!(read.matches(&identity));
        let other = InstanceIdentity::from_declaration(
            "015-notes",
            17819,
            Some("notes:it"),
            Some("D:/other-root"),
        );
        assert!(!marker.matches(&other));
        let other_key = InstanceIdentity::from_declaration(
            "015-notes",
            17819,
            Some("notes:other"),
            identity
                .data_root
                .as_deref()
                .map(|p| p.to_string_lossy().to_string())
                .as_deref(),
        );
        assert!(!marker.matches(&other_key));
    }

    /// 假 IO：健康脚本 + spawn 计数 + 可注入监听表与进程表（覆盖严格核验全分支）。
    struct ScriptedIo {
        script: Vec<HealthVerdict>,
        calls: usize,
        spawns: usize,
        next_spawn: Option<SpawnedProcess>,
        listeners: Result<LoopbackListeners, String>,
        processes: std::collections::HashMap<u32, Result<Option<ProcessIdentityInfo>, String>>,
    }

    impl ScriptedIo {
        fn new(script: Vec<HealthVerdict>) -> Self {
            Self {
                script,
                calls: 0,
                spawns: 0,
                next_spawn: None,
                listeners: Ok(LoopbackListeners::default()),
                processes: std::collections::HashMap::new(),
            }
        }
    }

    impl DaemonIo for ScriptedIo {
        fn ping(&mut self, _url: &str) -> bool {
            false
        }
        fn spawn(&mut self, _path: &Path, _env: &[(String, String)]) -> Result<(), String> {
            self.spawns += 1;
            Ok(())
        }
        fn spawn_with_identity(
            &mut self,
            path: &Path,
            env: &[(String, String)],
        ) -> Result<Option<SpawnedProcess>, String> {
            self.spawn(path, env)?;
            Ok(self.next_spawn.clone())
        }
        fn health(&mut self, _spec: &HealthSpec) -> HealthVerdict {
            let index = self.calls.min(self.script.len().saturating_sub(1));
            self.calls += 1;
            self.script[index].clone()
        }
        fn query_loopback_listeners(&mut self, _port: u16) -> Result<LoopbackListeners, String> {
            self.listeners.clone()
        }
        fn inspect_process(&mut self, pid: u32) -> Result<Option<ProcessIdentityInfo>, String> {
            self.processes
                .get(&pid)
                .cloned()
                .unwrap_or(Ok(None))
        }
    }

    fn generic_for(identity: &InstanceIdentity, bin: Option<PathBuf>) -> GenericDaemon {
        GenericDaemon {
            name: "015-notes".to_string(),
            url: format!("http://127.0.0.1:{}", identity.port),
            bin,
            env_key: "NOTES_DAEMON".to_string(),
            env_port_key: "FP_FIXTURE_PORT".to_string(),
            health_interface: Some("notes.fpack/1".to_string()),
            ready_timeout: None,
            extra_env: Vec::new(),
        }
    }

    #[test]
    fn shared_ensure_reuses_ready_instance_without_spawn() {
        let (identity, _scope) = identity_fixture("reuse");
        let _ = InstanceMarker::write_for(&identity);
        let generic = generic_for(&identity, Some(PathBuf::from("D:/fixture.exe")));
        let mut io = ScriptedIo::new(vec![HealthVerdict::Ready]);
        let status = ensure_shared_io(
            &generic,
            &identity,
            &mut io,
            &SharedEnsureOptions {
                budget: std::time::Duration::from_secs(1),
                lock_wait: std::time::Duration::from_secs(1),
                strict_identity: false,
            },
        );
        assert_eq!(status, DaemonStatus::Running(generic.url.clone()));
        assert_eq!(io.spawns, 0, "已就绪实例零打扰复用");
    }

    #[test]
    fn shared_ensure_rejects_conflicting_owner() {
        let (identity, _scope) = identity_fixture("conflict");
        let other = InstanceIdentity::from_declaration(
            "015-notes",
            17819,
            Some("notes:it"),
            Some("D:/other-root"),
        );
        let mut marker = InstanceMarker::write_for(&other).expect("写他人标记");
        marker.data_root = Some("d:/other-root".to_string());
        std::fs::write(identity.marker_path(), serde_json::to_vec(&marker).unwrap()).unwrap();
        let generic = generic_for(&identity, Some(PathBuf::from("D:/fixture.exe")));
        let mut io = ScriptedIo::new(vec![HealthVerdict::Ready]);
        let status = ensure_shared_io(
            &generic,
            &identity,
            &mut io,
            &SharedEnsureOptions::default(),
        );
        match status {
            DaemonStatus::Offline(reason) => {
                assert!(reason.contains("不同实例占用"), "{reason}");
                assert!(reason.contains("拒绝共享"), "{reason}");
            }
            other => panic!("身份冲突应 Offline，实际 {other:?}"),
        }
        assert_eq!(io.spawns, 0, "身份冲突不得 spawn");
    }

    #[test]
    fn shared_ensure_spawns_once_then_writes_marker() {
        let (identity, _scope) = identity_fixture("spawn");
        let generic = generic_for(&identity, Some(PathBuf::from("D:/fixture.exe")));
        let mut io = ScriptedIo::new(vec![
            HealthVerdict::NoListener,
            HealthVerdict::NoListener,
            HealthVerdict::NoListener,
            HealthVerdict::Ready,
        ]);
        let status = ensure_shared_io(
            &generic,
            &identity,
            &mut io,
            &SharedEnsureOptions::default(),
        );
        assert_eq!(status, DaemonStatus::Running(generic.url.clone()));
        assert_eq!(io.spawns, 1, "冷启只 spawn 一次");
        let marker = InstanceMarker::read(&identity).expect("就绪后写标记");
        assert!(marker.matches(&identity));
    }

    #[test]
    fn shared_ensure_legacy_waits_through_initial_503_and_spawns() {
        let (identity, _scope) = identity_fixture("legacy503");
        let mut generic = generic_for(&identity, Some(PathBuf::from("D:/fixture.exe")));
        generic.health_interface = None;
        let mut io = ScriptedIo::new(vec![
            HealthVerdict::NotReady { status: 503 },
            HealthVerdict::NotReady { status: 503 },
            HealthVerdict::NotReady { status: 503 },
            HealthVerdict::Ready,
        ]);
        let status = ensure_shared_io(
            &generic,
            &identity,
            &mut io,
            &SharedEnsureOptions::default(),
        );
        assert_eq!(
            status,
            DaemonStatus::Running(generic.url.clone()),
            "旧语义下 503 初始态仍应 spawn 并收敛到 ready"
        );
        assert_eq!(io.spawns, 1, "旧语义冷启 spawn 一次并按门协调");
    }

    #[test]
    fn shared_ensure_does_not_spawn_on_foreign_occupant() {
        let (identity, _scope) = identity_fixture("foreign");
        let generic = generic_for(&identity, Some(PathBuf::from("D:/fixture.exe")));
        let mut io = ScriptedIo::new(vec![
            HealthVerdict::WrongInterface {
                status: 200,
                expected: "notes.fpack/1".to_string(),
                actual: Some("other.fpack/1".to_string()),
            },
            HealthVerdict::WrongInterface {
                status: 200,
                expected: "notes.fpack/1".to_string(),
                actual: Some("other.fpack/1".to_string()),
            },
        ]);
        let status = ensure_shared_io(
            &generic,
            &identity,
            &mut io,
            &SharedEnsureOptions::default(),
        );
        match status {
            DaemonStatus::Offline(reason) => assert!(reason.contains("不可复用"), "{reason}"),
            other => panic!("错版占用应 Offline，实际 {other:?}"),
        }
        assert_eq!(io.spawns, 0, "占用者存活——锁内不 spawn");
    }

    // ---- PLAN-141 严格受管服务身份核验单元测试 ----

    fn strict_options() -> SharedEnsureOptions {
        SharedEnsureOptions {
            budget: std::time::Duration::from_millis(600),
            lock_wait: std::time::Duration::from_millis(600),
            strict_identity: true,
        }
    }

    #[test]
    fn strict_identity_spawns_verifies_listener_and_reuses_then_restarts_on_exit() {
        let (identity, _scope) = identity_fixture("strict-lifecycle");
        let bin = PathBuf::from("D:/fake/downloads-service.exe");
        let norm_bin = normalize_executable_path(&bin);
        let generic = generic_for(&identity, Some(bin));

        // 1. 首次启动：spawn pid=42001（区分宿主 PID），绑定监听并写入完整 marker。
        let mut io = ScriptedIo::new(vec![
            HealthVerdict::NoListener,
            HealthVerdict::NoListener,
            HealthVerdict::Ready,
        ]);
        io.next_spawn = Some(SpawnedProcess {
            pid: 42001,
            creation_time: Some(100_000_001),
            executable_path: Some(norm_bin.clone()),
        });
        io.listeners = Ok(LoopbackListeners {
            loopback_pids: vec![42001],
            wildcard_pids: vec![],
        });
        io.processes.insert(
            42001,
            Ok(Some(ProcessIdentityInfo {
                pid: 42001,
                alive: true,
                creation_time: Some(100_000_001),
                executable_path: Some(norm_bin.clone()),
            })),
        );

        let first = ensure_shared_verified_io(&generic, &identity, &mut io, &strict_options());
        assert_eq!(first.status, DaemonStatus::Running(generic.url.clone()));
        let v1 = first.verified.expect("首次启动必须产出已核验身份");
        assert_eq!(v1.pid, 42001);
        assert_eq!(v1.creation_time, 100_000_001);
        assert_eq!(v1.generation, 1);
        assert_eq!(v1.host_pid, Some(std::process::id()));
        assert_eq!(io.spawns, 1);

        // 2. 合法复用：零 spawn，返回同一身份。
        let mut io_reuse = ScriptedIo::new(vec![HealthVerdict::Ready]);
        io_reuse.listeners = Ok(LoopbackListeners {
            loopback_pids: vec![42001],
            wildcard_pids: vec![],
        });
        io_reuse.processes.insert(
            42001,
            Ok(Some(ProcessIdentityInfo {
                pid: 42001,
                alive: true,
                creation_time: Some(100_000_001),
                executable_path: Some(norm_bin.clone()),
            })),
        );
        let reused = ensure_shared_verified_io(&generic, &identity, &mut io_reuse, &strict_options());
        assert_eq!(reused.status, DaemonStatus::Running(generic.url.clone()));
        assert_eq!(reused.verified.as_ref().map(|v| (v.pid, v.generation)), Some((42001, 1)));
        assert_eq!(io_reuse.spawns, 0);

        // 3. 服务退出重启：端口 NoListener → 清旧 marker，重启生成 pid=42002, generation=2。
        let mut io_restart = ScriptedIo::new(vec![
            HealthVerdict::NoListener,
            HealthVerdict::NoListener,
            HealthVerdict::Ready,
        ]);
        io_restart.next_spawn = Some(SpawnedProcess {
            pid: 42002,
            creation_time: Some(200_000_002),
            executable_path: Some(norm_bin.clone()),
        });
        io_restart.listeners = Ok(LoopbackListeners {
            loopback_pids: vec![42002],
            wildcard_pids: vec![],
        });
        io_restart.processes.insert(
            42002,
            Ok(Some(ProcessIdentityInfo {
                pid: 42002,
                alive: true,
                creation_time: Some(200_000_002),
                executable_path: Some(norm_bin),
            })),
        );
        let restarted =
            ensure_shared_verified_io(&generic, &identity, &mut io_restart, &strict_options());
        assert_eq!(restarted.status, DaemonStatus::Running(generic.url.clone()));
        let v2 = restarted.verified.expect("重启后应产出新身份");
        assert_eq!(v2.pid, 42002);
        assert_eq!(v2.generation, 2);
        assert_eq!(io_restart.spawns, 1);
    }

    #[test]
    fn strict_identity_rejects_missing_marker_stale_marker_pid_reuse_and_query_failure() {
        let (identity, _scope) = identity_fixture("strict-rejects");
        let bin = PathBuf::from("D:/fake/downloads-service.exe");
        let norm_bin = normalize_executable_path(&bin);
        let generic = generic_for(&identity, Some(bin));

        // A. 无 marker 的同接口占用者：具名拒绝、不 spawn。
        let mut io_no_marker = ScriptedIo::new(vec![HealthVerdict::Ready, HealthVerdict::Ready]);
        let res = ensure_shared_verified_io(&generic, &identity, &mut io_no_marker, &strict_options());
        assert!(res.verified.is_none());
        match res.status {
            DaemonStatus::Offline(reason) => assert!(reason.contains("缺少受管实例标记"), "{reason}"),
            other => panic!("缺 marker 应拒绝，实际 {other:?}"),
        }
        assert_eq!(io_no_marker.spawns, 0);

        // B. 陈旧旧格式 marker（无 process_creation_time）：具名拒绝、不 spawn。
        let _ = InstanceMarker::write_for(&identity).unwrap();
        let mut io_legacy_marker = ScriptedIo::new(vec![HealthVerdict::Ready, HealthVerdict::Ready]);
        let res =
            ensure_shared_verified_io(&generic, &identity, &mut io_legacy_marker, &strict_options());
        assert!(res.verified.is_none());
        match res.status {
            DaemonStatus::Offline(reason) => assert!(reason.contains("缺少进程创建时刻"), "{reason}"),
            other => panic!("陈旧 marker 应拒绝，实际 {other:?}"),
        }
        assert_eq!(io_legacy_marker.spawns, 0);

        // 写入完整受管 marker（pid=55555, creation_time=999）。
        let _ = InstanceMarker::write_managed(
            &identity,
            &SpawnedProcess {
                pid: 55555,
                creation_time: Some(999),
                executable_path: Some(norm_bin.clone()),
            },
            0,
        )
        .unwrap();

        // C. 端点易主（不同 PID 监听同一端口）：具名拒绝。
        let mut io_wrong_pid = ScriptedIo::new(vec![HealthVerdict::Ready, HealthVerdict::Ready]);
        io_wrong_pid.listeners = Ok(LoopbackListeners {
            loopback_pids: vec![66666],
            wildcard_pids: vec![],
        });
        let res = ensure_shared_verified_io(&generic, &identity, &mut io_wrong_pid, &strict_options());
        assert!(res.verified.is_none());
        match res.status {
            DaemonStatus::Offline(reason) => assert!(reason.contains("不匹配"), "{reason}"),
            other => panic!("不同监听 PID 应拒绝，实际 {other:?}"),
        }
        assert_eq!(io_wrong_pid.spawns, 0);

        // D. PID 复用（相同 PID，不同 creation_time）：具名拒绝。
        let mut io_pid_reuse = ScriptedIo::new(vec![HealthVerdict::Ready, HealthVerdict::Ready]);
        io_pid_reuse.listeners = Ok(LoopbackListeners {
            loopback_pids: vec![55555],
            wildcard_pids: vec![],
        });
        io_pid_reuse.processes.insert(
            55555,
            Ok(Some(ProcessIdentityInfo {
                pid: 55555,
                alive: true,
                creation_time: Some(123456),
                executable_path: Some(norm_bin.clone()),
            })),
        );
        let res = ensure_shared_verified_io(&generic, &identity, &mut io_pid_reuse, &strict_options());
        assert!(res.verified.is_none());
        match res.status {
            DaemonStatus::Offline(reason) => assert!(reason.contains("PID 复用"), "{reason}"),
            other => panic!("PID 复用应拒绝，实际 {other:?}"),
        }

        // E. 0.0.0.0 通配监听冲突：具名拒绝。
        let mut io_wildcard = ScriptedIo::new(vec![HealthVerdict::Ready, HealthVerdict::Ready]);
        io_wildcard.listeners = Ok(LoopbackListeners {
            loopback_pids: vec![55555],
            wildcard_pids: vec![77777],
        });
        let res = ensure_shared_verified_io(&generic, &identity, &mut io_wildcard, &strict_options());
        assert!(res.verified.is_none());
        match res.status {
            DaemonStatus::Offline(reason) => assert!(reason.contains("通配监听"), "{reason}"),
            other => panic!("通配占用应拒绝，实际 {other:?}"),
        }

        // F. TCP 表查询失败（fail-closed）：具名拒绝。
        let mut io_query_err = ScriptedIo::new(vec![HealthVerdict::Ready, HealthVerdict::Ready]);
        io_query_err.listeners = Err("simulated iphlpapi failure".to_string());
        let res = ensure_shared_verified_io(&generic, &identity, &mut io_query_err, &strict_options());
        assert!(res.verified.is_none());
        match res.status {
            DaemonStatus::Offline(reason) => assert!(reason.contains("监听归属查询失败"), "{reason}"),
            other => panic!("查询失败应 fail-closed 拒绝，实际 {other:?}"),
        }

        // G. 映像路径被替换（同 PID 同创建时刻但路径不同）：具名拒绝。
        let mut io_wrong_bin = ScriptedIo::new(vec![HealthVerdict::Ready, HealthVerdict::Ready]);
        io_wrong_bin.listeners = Ok(LoopbackListeners {
            loopback_pids: vec![55555],
            wildcard_pids: vec![],
        });
        io_wrong_bin.processes.insert(
            55555,
            Ok(Some(ProcessIdentityInfo {
                pid: 55555,
                alive: true,
                creation_time: Some(999),
                executable_path: Some("d:/fake/impostor.exe".to_string()),
            })),
        );
        let res = ensure_shared_verified_io(&generic, &identity, &mut io_wrong_bin, &strict_options());
        assert!(res.verified.is_none());
        match res.status {
            DaemonStatus::Offline(reason) => assert!(reason.contains("可执行路径不匹配"), "{reason}"),
            other => panic!("映像路径不符应拒绝，实际 {other:?}"),
        }
    }
}
