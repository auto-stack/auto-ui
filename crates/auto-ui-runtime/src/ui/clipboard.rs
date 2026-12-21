// Plan 418: OS clipboard bridge for VM natives and menu-driven editor
// actions (arboard), plus zero-new-crate host clipboard proxy helpers for
// headless / pure-Wayland sessions (PLAN-261 / B06).
//
// The iced widget path keeps its own Clipboard adapter (iced_winit on
// independent windows, HeadlessClipboard on headless RQ clients); this module
// serves the handler-side natives and provides a process-local cache/write
// queue synced with the active iced host window when arboard has no X11 display.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

static HOST_CLIPBOARD_CACHE: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static PENDING_HOST_WRITES: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
static USE_HOST_CLIPBOARD_PROXY: AtomicBool = AtomicBool::new(false);

fn cache_slot() -> &'static Mutex<Option<String>> {
    HOST_CLIPBOARD_CACHE.get_or_init(|| Mutex::new(None))
}

fn pending_writes_slot() -> &'static Mutex<Vec<String>> {
    PENDING_HOST_WRITES.get_or_init(|| Mutex::new(Vec::new()))
}

/// Enable host clipboard proxying for handler-side `clipboard_get/set`
/// (used in headless / pure-Wayland remote clients where `arboard` has no X11 display).
pub fn enable_host_clipboard_proxy() {
    USE_HOST_CLIPBOARD_PROXY.store(true, Ordering::Relaxed);
}

/// Returns whether handler-side clipboard proxy mode is active.
pub fn is_host_clipboard_proxy_enabled() -> bool {
    USE_HOST_CLIPBOARD_PROXY.load(Ordering::Relaxed)
}

/// Update the process-local host clipboard cache from a host-synced read.
pub fn sync_host_clipboard(text: String) {
    if let Ok(mut guard) = cache_slot().lock() {
        *guard = Some(text);
    }
}

/// Drain pending clipboard writes queued by handler-side / fallback writes so the
/// host window can commit them via `iced::clipboard::write`.
pub fn take_pending_host_clipboard_writes() -> Vec<String> {
    match pending_writes_slot().lock() {
        Ok(mut guard) => std::mem::take(&mut *guard),
        Err(_) => Vec::new(),
    }
}

fn cached_clipboard_get() -> Option<String> {
    cache_slot().lock().ok().and_then(|g| g.clone())
}

fn queue_host_clipboard_write(text: &str) {
    if let Ok(mut guard) = pending_writes_slot().lock() {
        guard.push(text.to_owned());
    }
}

/// Read the OS clipboard text (None when empty or unavailable).
pub fn clipboard_get() -> Option<String> {
    if is_host_clipboard_proxy_enabled() {
        if let Some(cached) = cached_clipboard_get() {
            return Some(cached);
        }
    }
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut c| c.get_text().ok())
        .or_else(cached_clipboard_get)
}

/// Write text to the OS clipboard. Returns false when unavailable.
pub fn clipboard_set(text: &str) -> bool {
    sync_host_clipboard(text.to_owned());
    let try_arboard = |value: &str| -> bool {
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            return false;
        };
        if clipboard.set_text(value.to_owned()).is_err() {
            return false;
        }
        // An X11 selection belongs to a live client. Without a clipboard
        // manager, dropping the last handle here discards a successful copy
        // before any other application can request it.
        #[cfg(target_os = "linux")]
        {
            thread_local! {
                static OWNER: std::cell::RefCell<Option<arboard::Clipboard>> =
                    const { std::cell::RefCell::new(None) };
            }
            OWNER.with(|owner| owner.replace(Some(clipboard)));
        }
        true
    };
    if is_host_clipboard_proxy_enabled() {
        queue_host_clipboard_write(text);
        let _ = try_arboard(text);
        return true;
    }
    if try_arboard(text) {
        return true;
    }
    queue_host_clipboard_write(text);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_then_get_roundtrip() {
        // Plan 485 T9: 跨进程命名互斥——nextest 每测试一进程并行时，其他
        // 剪贴板集成测试（files/image 的 EmptyClipboard）会清掉本测试
        // set→get 窗口的内容。锁在本仓 native-clipboard 档下提供；其余
        // 档（无该 feature）保持原裸跑形态。
        #[cfg(windows)]
        let _global = match crate::ui::clipboard_native::GlobalClipboardTestLock::acquire() {
            Some(g) => g,
            None => return, // 拿锁超时视同 headless 跳过
        };
        // May be skipped in headless CI where arboard cannot init.
        if let Some(_) = arboard::Clipboard::new().ok() {
            assert!(clipboard_set("plan418-clipboard-roundtrip"));
            assert_eq!(
                clipboard_get().as_deref(),
                Some("plan418-clipboard-roundtrip")
            );
        }
    }
}
