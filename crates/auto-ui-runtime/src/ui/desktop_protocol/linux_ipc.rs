// PLAN-062 T-03 —— Linux 本地 IPC 的 runtime 目录与命名（UDS / 共享段共用）。
//
// 约定（与 auto-os/PLAN-062 SD-01 草案一致）：
// - 根为 `$XDG_RUNTIME_DIR/autoos-rq`，属当前登录 UID，目录 0700；
// - 根缺席即报错，**不回落 /tmp**；
// - 目录/文件拒绝符号链接与其他用户所有权；socket/锁/段 0600；
// - 名称按需做文件名安全化（`[A-Za-z0-9._-]` 之外替换为 `_` 并附短哈希，
//   避免 `<>`、路径分隔符与占位名冲突）。

#[cfg(unix)]
use std::ffi::OsStr;
use std::path::PathBuf;

/// 文件名安全化：保留字母数字与 `._-`，其余替换为 `_`；超长或含替换时
/// 追加原名的 32-bit FNV-1a 短哈希，防两个名字折叠到同一路径。
pub fn sanitize(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut replaced = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            out.push(ch);
        } else {
            out.push('_');
            replaced = true;
        }
    }
    if replaced || out.len() > 96 {
        let mut h: u32 = 0x811c_9dc5;
        for b in name.as_bytes() {
            h ^= *b as u32;
            h = h.wrapping_mul(0x0100_0193);
        }
        out.truncate(out.len().min(80));
        out.push_str(&format!("-{h:08x}"));
    }
    if out.is_empty() {
        out.push_str("empty");
    }
    out
}

#[cfg(unix)]
fn validate_private_dir(path: &std::path::Path, uid: u32, label: &str) -> Result<std::fs::Metadata, String> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| format!("stat {label} {}: {e}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("{label} {} is a symlink", path.display()));
    }
    if !meta.is_dir() {
        return Err(format!("{label} {} is not a directory", path.display()));
    }
    if meta.uid() != uid {
        return Err(format!(
            "{label} {} owned by uid {} (current euid {uid})",
            path.display(),
            meta.uid()
        ));
    }
    if meta.permissions().mode() & 0o077 != 0 {
        return Err(format!(
            "{label} {} is group/other accessible: {:o}",
            path.display(),
            meta.permissions().mode() & 0o777
        ));
    }
    Ok(meta)
}

#[cfg(unix)]
pub fn runtime_root() -> Result<PathBuf, String> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| "XDG_RUNTIME_DIR is not set (no /tmp fallback by contract)".to_string())?;
    if dir.is_empty() {
        return Err("XDG_RUNTIME_DIR is empty".into());
    }
    let uid = unsafe { libc::geteuid() };
    let xdg_dir = PathBuf::from(&dir);
    validate_private_dir(&xdg_dir, uid, "XDG_RUNTIME_DIR")?;
    let root = xdg_dir.join("autoos-rq");

    match std::fs::symlink_metadata(&root) {
        Ok(_) => {
            validate_private_dir(&root, uid, "runtime root")?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut b = std::fs::DirBuilder::new();
            b.mode(0o700);
            b.create(&root)
                .map_err(|e| format!("create runtime root {}: {e}", root.display()))?;
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700))
                .map_err(|e| format!("chmod runtime root {}: {e}", root.display()))?;
        }
        Err(e) => return Err(format!("stat runtime root {}: {e}", root.display())),
    }
    static SWEPT: std::sync::Once = std::sync::Once::new();
    SWEPT.call_once(|| {
        sweep_stale_segments(&root);
    });
    Ok(root)
}

/// UDS 端点路径。`name` 是协议 well-known 键（如 `autodesk-rqhost`）。
#[cfg(unix)]
pub fn socket_path(name: &str) -> Result<PathBuf, String> {
    let root = runtime_root()?;
    let p = root.join(format!("{}.sock", sanitize(name)));
    // Unix socket 路径上限 108 字节（含 NUL）；超限即具名失败，不静默截断。
    if p.as_os_str().as_encoded_bytes().len() > 107 {
        return Err(format!("socket path too long: {}", p.display()));
    }
    Ok(p)
}

/// 单实例 claim 锁文件路径。
#[cfg(unix)]
pub fn lock_path(name: &str) -> Result<PathBuf, String> {
    Ok(runtime_root()?.join(format!("{}.lock", sanitize(name))))
}

/// 共享段文件路径（`autodesk-shm-<pid>-<surface>` 等）。
#[cfg(unix)]
pub fn seg_path(name: &str) -> Result<PathBuf, String> {
    Ok(runtime_root()?.join(format!("{}.seg", sanitize(name))))
}

/// 回收死 PID 的共享段（失败路径清理）。
///
/// 段名内嵌创建者 PID（`autodesk-shm-<pid>-<surface>.seg`）：扫 runtime 根，
/// 解析出 PID，`kill(pid, 0)` 报 ESRCH（进程不存在）即删除。存活进程的段
/// 一律保留——包括并发运行的其他 app。每个进程启动时跑一次（`runtime_root`
/// 内 OnceLock）；异常退出后的残留由下一次启动回收。
#[cfg(unix)]
pub fn sweep_stale_segments(root: &std::path::Path) -> usize {
    use std::os::unix::fs::MetadataExt;
    let mut removed = 0;
    let Ok(entries) = std::fs::read_dir(root) else {
        return 0;
    };
    let me = unsafe { libc::geteuid() };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".seg") {
            continue;
        }
        let Some(pid) = pid_from_segment_name(name) else {
            continue;
        };
        if pid == std::process::id() as i32 {
            continue;
        }
        // 只回收本用户拥有的文件（runtime 根本身已 0700，防御性再核一次）。
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || meta.uid() != me {
            continue;
        }
        if !pid_alive(pid) && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// 从 `autodesk-shm-<pid>-<surface>.seg` 一类名字取 PID。
#[cfg(unix)]
fn pid_from_segment_name(name: &str) -> Option<i32> {
    let stem = name.strip_suffix(".seg")?;
    let parts: Vec<&str> = stem.split('-').collect();
    // 取名字中**第一段**数字为 PID：`autodesk-shm-<pid>-<surface>[-bm].seg`
    // 的后缀里也可能有数字（表面序号/`bm` 前的 1），不能从尾部找。
    parts
        .iter()
        .find_map(|p| p.parse::<i32>().ok().filter(|v| *v > 1))
}

#[cfg(unix)]
fn pid_alive(pid: i32) -> bool {
    let rc = unsafe { libc::kill(pid, 0) };
    if rc == 0 {
        return true;
    }
    // EPERM = 存在但无权发信号（仍算存活）。
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// 配置为 0600 的打开选项（create 用）。
#[cfg(unix)]
pub fn open_private(path: &PathBuf, create: bool) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
    if !create {
        let meta = std::fs::symlink_metadata(path)?;
        if meta.file_type().is_symlink() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("refusing symlink segment {}", path.display()),
            ));
        }
        let uid = unsafe { libc::geteuid() };
        if meta.uid() != uid || (meta.permissions().mode() & 0o077 != 0) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "segment {} has unsafe uid/mode (uid={}, mode={:o})",
                    path.display(),
                    meta.uid(),
                    meta.permissions().mode() & 0o777
                ),
            ));
        }
    }
    let mut o = std::fs::OpenOptions::new();
    o.read(true).write(true);
    if create {
        o.create(true).truncate(true).mode(0o600);
    }
    let f = o.open(path)?;
    if create {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(f)
}

#[cfg(unix)]
pub fn os_str(p: &PathBuf) -> &OsStr {
    p.as_os_str()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_keeps_simple_names() {
        assert_eq!(sanitize("autodesk-rqhost"), "autodesk-rqhost");
        assert_eq!(sanitize("autodesk-shm-42-window_1"), "autodesk-shm-42-window_1");
    }

    #[test]
    fn sweep_removes_dead_pid_segments_only() {
        let root = runtime_root().expect("runtime root");
        let mut child = std::process::Command::new("true").spawn().expect("spawn true");
        let dead = child.id() as i32;
        child.wait().expect("wait true");
        let dead_file = root.join(format!("os062-sweep-{dead}-1-bm.seg"));
        std::fs::write(&dead_file, b"x").expect("write dead seg");
        let live_file = root.join(format!("os062-sweep-{}-1-bm.seg", std::process::id()));
        std::fs::write(&live_file, b"y").expect("write live seg");

        let removed = sweep_stale_segments(&root);
        assert!(!dead_file.exists(), "dead pid segment must be removed");
        assert!(live_file.exists(), "live pid segment must be kept");
        assert!(removed >= 1);
        let _ = std::fs::remove_file(&live_file);
    }

    #[test]
    fn sanitize_hashes_unsafe_names() {
        let a = sanitize("autodesk-shm-1-a<b>");
        let b = sanitize("autodesk-shm-1-a/b");
        assert!(a.starts_with("autodesk-shm-1-a_b_"));
        assert_ne!(a, b, "distinct names must not fold to one path");
        assert!(a.len() <= 90);
    }

    #[cfg(unix)]
    #[test]
    fn runtime_root_rejects_missing_empty_symlink_and_wide_mode() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        static XDG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = XDG_LOCK.lock().unwrap();
        let prev = std::env::var_os("XDG_RUNTIME_DIR");

        std::env::remove_var("XDG_RUNTIME_DIR");
        assert!(runtime_root().unwrap_err().contains("XDG_RUNTIME_DIR"));

        std::env::set_var("XDG_RUNTIME_DIR", "");
        assert!(runtime_root().unwrap_err().contains("empty"));

        let base = tempfile::tempdir().unwrap();
        let wide = base.path().join("wide");
        std::fs::create_dir(&wide).unwrap();
        std::fs::set_permissions(&wide, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &wide);
        assert!(runtime_root().unwrap_err().contains("group/other accessible"));

        let link = base.path().join("link");
        symlink(&wide, &link).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &link);
        assert!(runtime_root().unwrap_err().contains("symlink"));

        let ok_dir = base.path().join("ok");
        std::fs::create_dir(&ok_dir).unwrap();
        std::fs::set_permissions(&ok_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &ok_dir);
        let rq_root = runtime_root().expect("0700 XDG_RUNTIME_DIR succeeds");
        assert!(rq_root.ends_with("autoos-rq"));

        match prev {
            Some(v) => std::env::set_var("XDG_RUNTIME_DIR", v),
            None => std::env::remove_var("XDG_RUNTIME_DIR"),
        }
    }
}