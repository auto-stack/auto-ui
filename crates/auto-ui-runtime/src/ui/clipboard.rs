// Plan 418: OS clipboard bridge for VM natives and menu-driven editor
// actions (arboard). The iced widget path keeps its own EditorClipboard
// adapter (iced clipboard handles from event context); this module serves
// the handler-side natives, which run outside any iced event.
// PLAN-018：ui-clipboard 入稳定基线（恒开）——文件级cfg门随拍平退出。

/// Read the OS clipboard text (None when empty or unavailable).
pub fn clipboard_get() -> Option<String> {
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut c| c.get_text().ok())
}

/// Write text to the OS clipboard. Returns false when unavailable.
pub fn clipboard_set(text: &str) -> bool {
    let Ok(mut clipboard) = arboard::Clipboard::new() else {
        return false;
    };
    if clipboard.set_text(text.to_owned()).is_err() {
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
