//! PLAN-285: In-process native terminal host helpers (`Term.engine_*`) and
//! lightweight host utilities (`image.thumb`, `process.spawn`) backed by the
//! existing `TerminalHostProvider` / `auto_terminal_core::shared()` engine.

use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock, Mutex};

use auto_host_runtime::host_runtime::host_capabilities::process_default_terminal_host_provider;
pub use auto_terminal_core::TerminalHostProvider;

use crate::ui::terminal_provider::TerminalUiProvider;

static FALLBACK_PROVIDER: LazyLock<Arc<dyn TerminalHostProvider>> =
    LazyLock::new(|| Arc::new(TerminalUiProvider::new(auto_terminal_core::shared())));

fn active_provider() -> Arc<dyn TerminalHostProvider> {
    process_default_terminal_host_provider().unwrap_or_else(|| FALLBACK_PROVIDER.clone())
}

#[derive(Default)]
struct NativeTermState {
    handles: BTreeSet<i64>,
}

static STATE: LazyLock<Mutex<NativeTermState>> =
    LazyLock::new(|| Mutex::new(NativeTermState::default()));

pub fn engine_spawn(cols: i64, rows: i64) -> i64 {
    let provider = active_provider();
    let handle = i64::from(provider.spawn(cols, rows));
    if handle > 0 {
        STATE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .handles
            .insert(handle);
    }
    handle
}

pub fn engine_free(handle: i64) -> bool {
    let removed = STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .handles
        .remove(&handle);
    if !removed {
        return false;
    }
    active_provider().free(handle);
    true
}

pub fn engine_write_line(handle: i64, line: &str) -> bool {
    let valid = STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .handles
        .contains(&handle);
    if !valid {
        return false;
    }
    active_provider().write_line(handle, line);
    true
}

pub fn engine_interrupt(handle: i64) -> i64 {
    let valid = STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .handles
        .contains(&handle);
    if !valid {
        return -1;
    }
    i64::from(active_provider().interrupt(handle))
}

pub fn engine_resize(handle: i64, cols: i64, rows: i64) -> bool {
    let valid = STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .handles
        .contains(&handle);
    if !valid {
        return false;
    }
    active_provider().resize(handle, cols, rows);
    true
}

pub fn engine_rows(handle: i64) -> Vec<String> {
    let valid = STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .handles
        .contains(&handle);
    if !valid {
        return Vec::new();
    }
    active_provider().rows(handle)
}

pub fn engine_is_exited(handle: i64) -> bool {
    let valid = STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .handles
        .contains(&handle);
    if !valid {
        return true;
    }
    active_provider().is_exited(handle)
}

/// Thumbnail helper for native A2R (Explorer guards calls with `Env.track() == "vm"`).
pub fn image_thumb(_path: &str, _max_px: i64) -> String {
    String::new()
}

/// Spawn a host command from an argv slice; returns child exit status or `-1` on failure.
pub fn process_spawn(argv: &[String]) -> i64 {
    let Some((prog, rest)) = argv.split_first() else {
        return -1;
    };
    if prog.is_empty() {
        return -1;
    }
    match std::process::Command::new(prog).args(rest).spawn() {
        Ok(_) => 0,
        Err(_) => -1,
    }
}

/// Return file extension without a leading dot, or empty string if none.
pub fn fs_ext(path: &str) -> String {
    std::path::Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}

/// Walk `root` iteratively (skipping symlinks, capped at 60,000 entries) and return a JSON array of paths.
pub fn fs_walk(root: &str) -> String {
    const MAX_ENTRIES: usize = 60_000;
    let root_path = std::path::Path::new(root);
    if !root_path.is_dir() {
        return "[]".to_string();
    }
    let mut stack = vec![root_path.to_path_buf()];
    let mut out = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut children = Vec::new();
        for entry in entries.flatten() {
            children.push(entry.path());
        }
        children.sort();
        for path in children {
            if out.len() >= MAX_ENTRIES {
                return serde_json::to_string(&out).unwrap_or_else(|_| "[]".to_string());
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            out.push(path.to_string_lossy().into_owned());
            if meta.is_dir() {
                stack.push(path);
            }
        }
    }
    serde_json::to_string(&out).unwrap_or_else(|_| "[]".to_string())
}
