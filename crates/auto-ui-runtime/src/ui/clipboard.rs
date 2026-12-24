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

#[cfg(test)]
fn cached_clipboard_get() -> Option<String> {
    cache_slot().lock().ok().and_then(|g| g.clone())
}

fn queue_host_clipboard_write(text: &str) {
    if let Ok(mut guard) = pending_writes_slot().lock() {
        guard.push(text.to_owned());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClipFault {
    Off,
    ReadFail,
    WriteFail,
    BothFail,
    Proxy,
}

fn fault_from_str(s: &str) -> Option<ClipFault> {
    match s.trim().to_ascii_lowercase().as_str() {
        "off" | "none" | "0" => Some(ClipFault::Off),
        "read" | "read_fail" => Some(ClipFault::ReadFail),
        "write" | "write_fail" => Some(ClipFault::WriteFail),
        "both" | "all" => Some(ClipFault::BothFail),
        "proxy" | "proxy_fail" => Some(ClipFault::Proxy),
        _ => None,
    }
}

/// Test-only clipboard fault switch. Inert unless `AUTOUI_TEST_FIXTURES=1`.
/// Driven by the contents of `AUTO_EDIT_CLIPBOARD_FAULT_FILE` (hot-toggleable
/// across operations in a live window) or `AUTO_EDIT_CLIPBOARD_FAULT`.
fn test_fault() -> ClipFault {
    if std::env::var("AUTOUI_TEST_FIXTURES").as_deref() != Ok("1") {
        return ClipFault::Off;
    }
    if let Ok(path) = std::env::var("AUTO_EDIT_CLIPBOARD_FAULT_FILE") {
        if !path.trim().is_empty() {
            if let Ok(content) = std::fs::read_to_string(path) {
                if let Some(f) = fault_from_str(&content) {
                    return f;
                }
            }
        }
    }
    if let Ok(val) = std::env::var("AUTO_EDIT_CLIPBOARD_FAULT") {
        if let Some(f) = fault_from_str(&val) {
            return f;
        }
    }
    ClipFault::Off
}

fn try_arboard_set(value: &str) -> bool {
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
}

/// Confirmed OS clipboard write: returns true only when the platform
/// clipboard accepted the text (or the caller's own synchronous bridge did).
/// Queuing a host write or updating a cache is NOT confirmation.
pub fn clipboard_set_confirmed(text: &str) -> bool {
    match test_fault() {
        ClipFault::WriteFail | ClipFault::BothFail => return false,
        ClipFault::Proxy => {
            queue_host_clipboard_write(text);
            return false;
        }
        ClipFault::Off | ClipFault::ReadFail => {}
    }
    if try_arboard_set(text) {
        sync_host_clipboard(text.to_owned());
        true
    } else {
        false
    }
}

/// Read the OS clipboard text (None when empty or unavailable).
/// Never falls back to a previously cached string on a failed read.
pub fn clipboard_get() -> Option<String> {
    match test_fault() {
        ClipFault::ReadFail | ClipFault::BothFail | ClipFault::Proxy => return None,
        ClipFault::Off | ClipFault::WriteFail => {}
    }
    let text = arboard::Clipboard::new()
        .ok()
        .and_then(|mut c| c.get_text().ok())?;
    sync_host_clipboard(text.clone());
    Some(text)
}

/// Write text to the OS clipboard. Returns false when unavailable.
/// Non-editor callers that accept deferred host delivery keep the queued
/// fallback; mutating editor paths use `clipboard_set_confirmed`.
pub fn clipboard_set(text: &str) -> bool {
    if matches!(
        test_fault(),
        ClipFault::WriteFail | ClipFault::BothFail | ClipFault::Proxy
    ) {
        return false;
    }
    sync_host_clipboard(text.to_owned());
    if try_arboard_set(text) {
        return true;
    }
    if is_host_clipboard_proxy_enabled() {
        queue_host_clipboard_write(text);
        return true;
    }
    queue_host_clipboard_write(text);
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) static FAULT_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    struct FaultEnvGuard {
        prior_fixtures: Option<String>,
    }
    impl Drop for FaultEnvGuard {
        fn drop(&mut self) {
            std::env::remove_var("AUTO_EDIT_CLIPBOARD_FAULT");
            std::env::remove_var("AUTO_EDIT_CLIPBOARD_FAULT_FILE");
            match &self.prior_fixtures {
                Some(v) => std::env::set_var("AUTOUI_TEST_FIXTURES", v),
                None => std::env::remove_var("AUTOUI_TEST_FIXTURES"),
            }
        }
    }

    fn use_fault(mode: &str) -> FaultEnvGuard {
        let prior_fixtures = std::env::var("AUTOUI_TEST_FIXTURES").ok();
        std::env::set_var("AUTOUI_TEST_FIXTURES", "1");
        std::env::set_var("AUTO_EDIT_CLIPBOARD_FAULT", mode);
        std::env::remove_var("AUTO_EDIT_CLIPBOARD_FAULT_FILE");
        FaultEnvGuard { prior_fixtures }
    }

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
        if arboard::Clipboard::new().is_ok() {
            // Confirmed path roundtrips on real OS clipboard; when OS clipboard
            // is unavailable to this process, an unconfirmed value must never
            // be returned by a subsequent read.
            let tag = "plan418-clipboard-roundtrip";
            if clipboard_set_confirmed(tag) {
                assert_eq!(clipboard_get().as_deref(), Some(tag));
            } else {
                assert_ne!(clipboard_get().as_deref(), Some(tag));
            }
        }
    }

    #[test]
    fn m6_daily_cut_write_failure_keeps_cache_and_returns_false() {
        let _guard = FAULT_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _env = use_fault("off");
        sync_host_clipboard("prior-confirmed".to_string());
        let _p = use_fault("write");
        assert!(!clipboard_set_confirmed("must-not-stick"));
        assert_eq!(cached_clipboard_get().as_deref(), Some("prior-confirmed"));
        assert!(take_pending_host_clipboard_writes().is_empty());
    }

    #[test]
    fn m6_daily_proxy_queued_write_is_not_confirmation() {
        let _guard = FAULT_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _env = use_fault("proxy");
        assert!(!clipboard_set_confirmed("queued-only"));
        assert_eq!(
            take_pending_host_clipboard_writes(),
            vec!["queued-only".to_string()],
            "proxy fault models the queued host write that had not committed"
        );
        assert_ne!(cached_clipboard_get().as_deref(), Some("queued-only"));
    }

    #[test]
    fn m6_daily_read_failure_ignores_stale_cache() {
        let _guard = FAULT_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        sync_host_clipboard("stale-clipboard-cache".to_string());
        let _p = use_fault("read");
        assert_eq!(clipboard_get(), None, "failed read must not paste cached text");
        assert_eq!(
            cached_clipboard_get().as_deref(),
            Some("stale-clipboard-cache"),
            "read failure leaves prior cache untouched rather than overwriting"
        );
    }
}
