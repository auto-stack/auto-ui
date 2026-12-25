//! PLAN-120 (T-14): Host readback & effect provider for checked AGE widgets.
//!
//! Backs `code_editor_*`, `console_*`, `fs.*`, `File.*`, `Env.get`, and
//! `Process.exit` on the AV host using the existing single `CODE_EDITORS`
//! registry and `ui_console` ring buffer.

use std::path::Path;
use std::sync::{Arc, Mutex};

use ace_av::age_package::live_session::WidgetHostProvider;
use ace_av_core::host::HostError;

/// `Process.exit` is a process-wide request: the checked host records the
/// code here and the window shell turns it into the actual process exit.
static REQUESTED_EXIT: Mutex<Option<i32>> = Mutex::new(None);

/// PLAN-1155: checked toast notifications are produced by the desktop bridge
/// (the `__toast` model-field tail observed in `diff_and_apply`), while the
/// iced toast stack lives on the window update loop — so the bridge records
/// them process-wide and the host drains the mailbox at the start of every
/// update (same handoff as `REQUESTED_EXIT`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedToastNotify {
    pub kind: String,
    pub msg: String,
    pub position: String,
    pub duration_ms: u64,
}

static CHECKED_TOASTS: Mutex<Vec<CheckedToastNotify>> = Mutex::new(Vec::new());

/// Drain the checked-notification mailbox. The iced host consumes this every
/// update next to the legacy `__toast` state channel.
pub fn drain_checked_toasts() -> Vec<CheckedToastNotify> {
    std::mem::take(&mut *CHECKED_TOASTS.lock().unwrap())
}

/// PLAN-1155：桥（`diff_and_apply` 的 `__toast` 钩）发现新通知尾巴时的
/// 入队口——入队即记 `push` 事件，宿主的排干只搬运不重复记账。
pub fn enqueue_checked_toast(toast: CheckedToastNotify) {
    log_checked_toast("push", &toast);
    CHECKED_TOASTS.lock().unwrap().push(toast);
}

/// 一条已入栈的受检通知（补记入库时刻，供按时到期判定）。
#[derive(Clone, Debug)]
struct CheckedToastEntry {
    toast: CheckedToastNotify,
    shown_at: std::time::Instant,
}

/// 受检通知的宿主展示栈（进程级；node 桌面 Component 应用没有 desktop
/// shell 的 `state.desktop.toasts`，故用本栈承接并排干进宿主渲染/到期）。
static CHECKED_TOAST_STACK: Mutex<Vec<CheckedToastEntry>> = Mutex::new(Vec::new());

/// 每个宿主编排拍（node 桌面 Component 的 `BridgeTick`）调用：把邮箱新
/// 记录压入展示栈、按 `shown_at + duration_ms` 清扫到期并记 `expire`。
/// 返回展示栈是否非空（宿主据此举脏标/决定 toast 层渲染）。
pub fn checked_toast_step() -> bool {
    let pending = drain_checked_toasts();
    let mut stack = CHECKED_TOAST_STACK.lock().unwrap();
    let now = std::time::Instant::now();
    for toast in pending {
        if toast.msg.is_empty() {
            continue;
        }
        stack.push(CheckedToastEntry {
            toast,
            shown_at: now,
        });
    }
    if stack.is_empty() {
        return false;
    }
    let mut expired_toasts: Vec<CheckedToastNotify> = Vec::new();
    stack.retain(|entry| {
        let keep = now.duration_since(entry.shown_at).as_millis() < entry.toast.duration_ms as u128;
        if !keep {
            expired_toasts.push(entry.toast.clone());
        }
        keep
    });
    for toast in &expired_toasts {
        log_checked_toast("expire", toast);
    }
    !stack.is_empty()
}

/// W1 验收读回：当前展示栈里的受检通知（kind/msg/position/剩余毫秒）。
pub fn checked_toast_stack_snapshot() -> Vec<serde_json::Value> {
    let stack = CHECKED_TOAST_STACK.lock().unwrap();
    let now = std::time::Instant::now();
    stack
        .iter()
        .map(|entry| {
            let shown_ms = now.duration_since(entry.shown_at).as_millis() as u64;
            serde_json::json!({
                "kind": entry.toast.kind,
                "msg": entry.toast.msg,
                "position": entry.toast.position,
                "duration_ms": entry.toast.duration_ms,
                "shown_ms": shown_ms,
            })
        })
        .collect()
}

/// PLAN-1155：W1 收据的事件日志（只追加，进程级）——`event` 为 `push`/
/// `expire`，由窗口宿主在入栈/到期清扫时记录；桌面桥的 evidence JSON
/// 带出，供通知"出现→按时消失"的独立读回。
static CHECKED_TOAST_LOG: Mutex<Vec<serde_json::Value>> = Mutex::new(Vec::new());

/// Record one checked-toast lifecycle event into the W1 evidence log.
pub fn log_checked_toast(event: &str, toast: &CheckedToastNotify) {
    CHECKED_TOAST_LOG.lock().unwrap().push(serde_json::json!({
        "event": event,
        "kind": toast.kind,
        "msg": toast.msg,
        "position": toast.position,
        "duration_ms": toast.duration_ms,
        "at_ms": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
    }));
}

/// The accumulated checked-toast lifecycle log (W1 evidence readback).
pub fn checked_toast_log() -> Vec<serde_json::Value> {
    CHECKED_TOAST_LOG.lock().unwrap().clone()
}

/// The exit code a checked program requested via `Process.exit`, if any.
pub fn requested_exit_code() -> Option<i32> {
    *REQUESTED_EXIT.lock().unwrap()
}

/// PLAN-1155（W1 包面存储宿主）：宿主拥有的会话存储。进程级、随宿主生命周期
///（与 console/editor 注册表同纪律）；键为作者命名空间（如 `clock.alarms.*`）。
/// 读未写的键回空串（legacy localStorage 口径）；畸形键具名拒绝，不静默回空。
static HOST_STORAGE: Mutex<std::collections::BTreeMap<String, String>> =
    Mutex::new(std::collections::BTreeMap::new());

const STORAGE_KEY_MAX_BYTES: usize = 256;

/// LAUNCHER-005: the live table, for seeding from the app's state file.
pub(super) fn host_storage() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<String, String>> {
    HOST_STORAGE.lock().unwrap_or_else(|e| e.into_inner())
}

fn check_storage_key(key: &str) -> Result<(), HostError> {
    if key.is_empty() {
        return Err(HostError::Io(
            "storage.get/set: empty key is refused".into(),
        ));
    }
    if key.len() > STORAGE_KEY_MAX_BYTES {
        return Err(HostError::Io(format!(
            "storage.get/set: key exceeds {STORAGE_KEY_MAX_BYTES} bytes"
        )));
    }
    if key.starts_with('\u{1f}') || key.contains('\u{1e}') {
        return Err(HostError::Io(
            "storage.get/set: key carries a reserved channel separator".into(),
        ));
    }
    Ok(())
}

#[derive(Clone, Debug, Default)]
pub struct UiWidgetHostProvider;

impl UiWidgetHostProvider {
    pub fn new() -> Self {
        Self
    }

    /// The process-wide provider shared by every checked session: editor
    /// instances (`CODE_EDITORS`) and the console ring buffer are process
    /// global, so one provider instance keeps both faces on the same state.
    pub fn shared() -> Arc<Mutex<dyn WidgetHostProvider>> {
        static SHARED: std::sync::OnceLock<Arc<Mutex<UiWidgetHostProvider>>> =
            std::sync::OnceLock::new();
        SHARED
            .get_or_init(|| Arc::new(Mutex::new(UiWidgetHostProvider::new())))
            .clone()
    }

    pub fn exit_code(&self) -> Option<i32> {
        requested_exit_code()
    }

    #[cfg(feature = "code-editor")]
    fn editor_key(key: &str) -> String {
        if key.starts_with("__code_editor_") {
            key.to_owned()
        } else {
            crate::ui::code_editor::storage_key(key)
        }
    }
}

impl WidgetHostProvider for UiWidgetHostProvider {
    fn editor_text(&mut self, key: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            crate::ui::code_editor::code_editor_text(&sk)
                .ok_or_else(|| HostError::Io(format!("code_editor_text: no editor registered for key {key:?}")))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_text: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_set_text(&mut self, key: &str, text: &str) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            if crate::ui::code_editor::code_editor_text(&sk).is_none() {
                // PLAN-120（T-15）：内建可能在编辑器**元素尚未构建**时就
                // 触达注册表（041 的 `.ActNew` 先 set_text、视图后渲染）。
                // 缺省字体源是幂等安装（与 iced 后端同装时先装者生效，双栈
                // 整形等价）——不安装会 panic「backend init missing」。
                crate::ui::code_editor::ensure_font_system_call();
                crate::ui::code_editor::code_editor(
                    &sk,
                    &crate::ui::code_editor::CodeEditorConfig::default(),
                );
            }
            Ok(crate::ui::code_editor::code_editor_set_text(&sk, text))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, text);
            Err(HostError::Io("code_editor_set_text: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_cursor_line(&mut self, key: &str) -> Result<i32, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_cursor(&sk).map_or(0, |(line, _, _)| line as i32))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_cursor_line: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_cursor_col(&mut self, key: &str) -> Result<i32, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_cursor(&sk).map_or(0, |(_, col, _)| col as i32))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_cursor_col: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_selection_len(&mut self, key: &str) -> Result<i32, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_cursor(&sk).map_or(0, |(_, _, sel)| sel as i32))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_selection_len: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_undo(&mut self, key: &str) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_undo(&sk))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_undo: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_redo(&mut self, key: &str) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_redo(&sk))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_redo: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_select_all(&mut self, key: &str) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_select_all(&sk))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_select_all: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_cut(&mut self, key: &str) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_clipboard_op(
                &sk,
                crate::ui::code_editor::ClipboardOp::Cut,
            ))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_cut: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_copy(&mut self, key: &str) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_clipboard_op(
                &sk,
                crate::ui::code_editor::ClipboardOp::Copy,
            ))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_copy: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_paste(&mut self, key: &str) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_clipboard_op(
                &sk,
                crate::ui::code_editor::ClipboardOp::Paste,
            ))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_paste: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_fold_toggle(&mut self, key: &str, line_1based: i32) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            let line_0 = line_1based.max(1) as usize - 1;
            Ok(crate::ui::code_editor::code_editor_with(&sk, |core| core.fold_toggle(line_0)).unwrap_or(false))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, line_1based);
            Err(HostError::Io("code_editor_fold_toggle: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_fold_hidden_count(&mut self, key: &str) -> Result<i32, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_with(&sk, |core| core.fold_hidden_count()).unwrap_or(0) as i32)
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_fold_hidden_count: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_edit(&mut self, key: &str, start: i32, end: i32, text: &str) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_edit(
                &sk,
                start.max(0) as usize,
                end.max(0) as usize,
                text,
            ))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, start, end, text);
            Err(HostError::Io("code_editor_edit: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_delta(&mut self, key: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            crate::ui::code_editor::code_editor_delta(&sk)
                .ok_or_else(|| HostError::Io(format!("code_editor_delta: no editor registered for key {key:?}")))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_delta: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_load_file(&mut self, key: &str, path: &str) -> Result<i32, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            let loaded = crate::ui::code_editor::code_editor_load_file(&sk, path)
                .and_then(|n| i32::try_from(n).ok())
                .unwrap_or(-1);
            Ok(loaded)
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, path);
            Err(HostError::Io("code_editor_load_file: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_save(&mut self, key: &str, path: &str) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_save(&sk, path))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, path);
            Err(HostError::Io("code_editor_save: the `code-editor` feature is disabled".into()))
        }
    }
    fn editor_document_open(&mut self, key: &str, meta_json: &str) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::m5_ops::document_open(&sk, meta_json))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, meta_json);
            Err(HostError::Io("code_editor_document_open: the `code-editor` feature is disabled".into()))
        }
    }
    fn editor_document_close(&mut self, key: &str) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::m5_ops::document_close(&sk))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_document_close: the `code-editor` feature is disabled".into()))
        }
    }
    fn editor_document_load(&mut self, key: &str, request_json: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::m5_ops::document_load(&sk, request_json))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, request_json);
            Err(HostError::Io("code_editor_document_load: the `code-editor` feature is disabled".into()))
        }
    }
    fn editor_document_save(&mut self, key: &str, request_json: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::m5_ops::document_save(&sk, request_json))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, request_json);
            Err(HostError::Io("code_editor_document_save: the `code-editor` feature is disabled".into()))
        }
    }
    fn editor_document_state(&mut self, key: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::m5_ops::document_state(&sk))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_document_state: the `code-editor` feature is disabled".into()))
        }
    }
    fn editor_disk_stamp(&mut self, path: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            Ok(crate::ui::code_editor::m5_ops::disk_stamp(path))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = path;
            Err(HostError::Io("code_editor_disk_stamp: the `code-editor` feature is disabled".into()))
        }
    }
    fn editor_apply_edits(&mut self, key: &str, request_json: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::m5_ops::apply_edits(&sk, request_json))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, request_json);
            Err(HostError::Io("code_editor_apply_edits: the `code-editor` feature is disabled".into()))
        }
    }
    fn editor_draft(&mut self, key: &str, request_json: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::m5_ops::draft(&sk, request_json))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, request_json);
            Err(HostError::Io("code_editor_draft: the `code-editor` feature is disabled".into()))
        }
    }
    fn editor_search(&mut self, key: &str, request_json: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::search_ops::execute(&sk, request_json))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, request_json);
            Err(HostError::Io("code_editor_search: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_reveal_range(&mut self, key: &str, request_json: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_reveal_range(&sk, request_json))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, request_json);
            Err(HostError::Io("code_editor_reveal_range: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_set_cursor(&mut self, key: &str, line: i32, col: i32) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_set_cursor(
                &sk,
                line.max(0) as usize,
                col.max(0) as usize,
            ))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, line, col);
            Err(HostError::Io("code_editor_set_cursor: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_find(&mut self, key: &str) -> Result<bool, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_find(&sk))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_find: the `code-editor` feature is disabled".into()))
        }
    }

    fn diff_snapshots(&mut self, key_a: &str, key_b: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let ska = Self::editor_key(key_a);
            let skb = Self::editor_key(key_b);
            Ok(crate::ui::code_editor::diff::envelope::diff_snapshots_envelope(&ska, &skb))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key_a, key_b);
            Err(HostError::Io("diff_snapshots: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_outline(&mut self, key: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_ape_outline(&sk).unwrap_or_else(|| "[]".to_string()))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = key;
            Err(HostError::Io("code_editor_ape_outline: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_state(&mut self) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            Ok(crate::ui::code_editor::code_editor_ape_state())
        }
        #[cfg(not(feature = "code-editor"))]
        {
            Err(HostError::Io("code_editor_ape_state: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_action(&mut self, action_json: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            Ok(crate::ui::code_editor::code_editor_ape_action(action_json))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = action_json;
            Err(HostError::Io("code_editor_ape_action: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_diff_catalog(&mut self) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            Ok(crate::ui::code_editor::code_editor_ape_diff_catalog())
        }
        #[cfg(not(feature = "code-editor"))]
        {
            Err(HostError::Io("code_editor_ape_diff_catalog: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_diff(&mut self, path_a: &str, path_b: &str, ctx: i32, provider_id: &str, filter_id: &str, hide_unimportant: bool) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            Ok(crate::ui::code_editor::code_editor_ape_diff(path_a, path_b, ctx.max(0) as usize, provider_id, filter_id, hide_unimportant))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (path_a, path_b, ctx, provider_id, filter_id, hide_unimportant);
            Err(HostError::Io("code_editor_ape_diff: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_tab_open(&mut self, plugin_id: &str, tab_type: &str, init_json: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            Ok(crate::ui::code_editor::code_editor_ape_tab_open(plugin_id, tab_type, init_json))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (plugin_id, tab_type, init_json);
            Err(HostError::Io("code_editor_ape_tab_open: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_tab_event(&mut self, tab_id: &str, action: &str, payload_json: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            Ok(crate::ui::code_editor::code_editor_ape_tab_event(tab_id, action, payload_json))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (tab_id, action, payload_json);
            Err(HostError::Io("code_editor_ape_tab_event: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_tab_close(&mut self, tab_id: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            Ok(crate::ui::code_editor::code_editor_ape_tab_close(tab_id))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = tab_id;
            Err(HostError::Io("code_editor_ape_tab_close: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_tab_view(&mut self, tab_id: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            Ok(crate::ui::code_editor::code_editor_ape_tab_view(tab_id))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = tab_id;
            Err(HostError::Io("code_editor_ape_tab_view: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_task_catalog(&mut self) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            Ok(crate::ui::code_editor::code_editor_ape_task_catalog())
        }
        #[cfg(not(feature = "code-editor"))]
        {
            Err(HostError::Io("code_editor_ape_task_catalog: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_task_run(&mut self, plugin_id: &str, task_id: &str, args_json: &str, workspace_root: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            Ok(crate::ui::code_editor::code_editor_ape_task_run(plugin_id, task_id, args_json, workspace_root))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (plugin_id, task_id, args_json, workspace_root);
            Err(HostError::Io("code_editor_ape_task_run: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_task_poll(&mut self, run_id: &str, since_seq: i32) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            Ok(crate::ui::code_editor::code_editor_ape_task_poll(run_id, since_seq.max(0) as u64))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (run_id, since_seq);
            Err(HostError::Io("code_editor_ape_task_poll: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_task_cancel(&mut self, run_id: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            Ok(crate::ui::code_editor::code_editor_ape_task_cancel(run_id))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = run_id;
            Err(HostError::Io("code_editor_ape_task_cancel: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_syntax_viewport(&mut self, key: &str, start_line: i32, end_line: i32, carry_state: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_ape_syntax_viewport(&sk, start_line.max(0) as usize, end_line.max(0) as usize, carry_state))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, start_line, end_line, carry_state);
            Err(HostError::Io("code_editor_ape_syntax_viewport: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_folding(&mut self, key: &str, start_line: i32, end_line: i32) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_ape_folding(&sk, start_line.max(0) as usize, end_line.max(0) as usize))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, start_line, end_line);
            Err(HostError::Io("code_editor_ape_folding: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_decorations(&mut self, key: &str, start_line: i32, end_line: i32) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_ape_decorations(&sk, start_line.max(0) as usize, end_line.max(0) as usize))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, start_line, end_line);
            Err(HostError::Io("code_editor_ape_decorations: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_lsp_symbols(&mut self, key: &str, file_path: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_ape_lsp_symbols(&sk, file_path))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, file_path);
            Err(HostError::Io("code_editor_ape_lsp_symbols: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_lsp_navigate(&mut self, key: &str, file_path: &str, mode: &str, line: i32, col: i32) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_ape_lsp_navigate(&sk, file_path, mode, line.max(0) as usize, col.max(0) as usize))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, file_path, mode, line, col);
            Err(HostError::Io("code_editor_ape_lsp_navigate: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_lsp_format(&mut self, key: &str, file_path: &str, tab_size: i32, insert_spaces: bool) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_ape_lsp_format(&sk, file_path, tab_size.max(1) as u32, insert_spaces))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, file_path, tab_size, insert_spaces);
            Err(HostError::Io("code_editor_ape_lsp_format: the `code-editor` feature is disabled".into()))
        }
    }

    fn editor_ape_doc_event(&mut self, key: &str, kind: &str, file_path: &str) -> Result<String, HostError> {
        #[cfg(feature = "code-editor")]
        {
            let sk = Self::editor_key(key);
            Ok(crate::ui::code_editor::code_editor_ape_doc_event(&sk, kind, file_path))
        }
        #[cfg(not(feature = "code-editor"))]
        {
            let _ = (key, kind, file_path);
            Err(HostError::Io("code_editor_ape_doc_event: the `code-editor` feature is disabled".into()))
        }
    }

    fn scroll_to(&mut self, handle: &str, axis: &str, offset: f32) -> Result<bool, HostError> {
        let axis = if axis == "x" {
            crate::ui::scroll::Axis::X
        } else {
            crate::ui::scroll::Axis::Y
        };
        crate::ui::scroll::enqueue_intent(
            handle,
            crate::ui::scroll::ScrollIntent::ScrollTo {
                axis,
                offset: offset as f64,
                source: crate::ui::scroll::ScrollSource::Programmatic,
            },
        );
        Ok(true)
    }

    fn shell_add_recent(&mut self, path: &str) -> Result<bool, HostError> {
        Ok(auto_host_runtime::host_runtime::shell_shims::shell_add_recent(path))
    }

    fn clipboard_set_text(&mut self, text: &str) -> Result<bool, HostError> {
        Ok(crate::ui::clipboard::clipboard_set(text))
    }

    fn console_log(&mut self, line: &str) -> Result<(), HostError> {
        auto_host_runtime::host_runtime::ui_console::ui_console_push(line);
        Ok(())
    }

    fn console_lines(&mut self) -> Result<String, HostError> {
        Ok(auto_host_runtime::host_runtime::ui_console::ui_console_lines(
            auto_host_runtime::host_runtime::ui_console::DEFAULT_LINES,
        ))
    }

    fn console_clear(&mut self) -> Result<(), HostError> {
        auto_host_runtime::host_runtime::ui_console::ui_console_clear();
        Ok(())
    }

    fn fs_tree(&mut self, root: &str, max_depth: i32) -> Result<String, HostError> {
        Ok(ace_av_core::widget_host::fs_tree_json(Path::new(root), max_depth))
    }

    fn fs_join(&mut self, a: &str, b: &str) -> Result<String, HostError> {
        Ok(Path::new(a).join(b).to_string_lossy().into_owned())
    }

    fn file_exists(&mut self, path: &str) -> Result<bool, HostError> {
        Ok(Path::new(path).exists())
    }

    fn file_read_text(&mut self, path: &str) -> Result<String, HostError> {
        Ok(std::fs::read_to_string(path).unwrap_or_default())
    }

    fn file_write_text(&mut self, path: &str, content: &str) -> Result<(), HostError> {
        // Keep bad-save-keeps-dirty parity: write errors are observable via subsequent File.read_text.
        let _ = std::fs::write(path, content);
        Ok(())
    }

    fn env_get(&mut self, name: &str) -> Result<String, HostError> {
        Ok(std::env::var(name).unwrap_or_default())
    }

    fn process_exit(&mut self, code: i32) -> Result<(), HostError> {
        *REQUESTED_EXIT.lock().unwrap() = Some(code);
        Ok(())
    }

    fn time_now_sec(&mut self) -> Result<i32, HostError> {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Ok(i32::try_from(secs.min(i32::MAX as u64)).unwrap_or(i32::MAX))
    }

    fn time_now_ms(&mut self) -> Result<i32, HostError> {
        static MONO_EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let epoch = MONO_EPOCH.get_or_init(std::time::Instant::now);
        let ms = epoch.elapsed().as_millis();
        Ok(i32::try_from(ms.min(i32::MAX as u128)).unwrap_or(i32::MAX))
    }

    fn frame_begin_ms(&mut self) -> Result<i64, HostError> {
        Ok(crate::ui::frame_bench::frame_begin_ms())
    }

    fn frame_present_ms(&mut self) -> Result<i64, HostError> {
        Ok(crate::ui::frame_bench::frame_present_ms())
    }

    fn storage_get(&mut self, key: &str) -> Result<String, HostError> {
        check_storage_key(key)?;
        Ok(HOST_STORAGE.lock().unwrap().get(key).cloned().unwrap_or_default())
    }

    fn storage_set(&mut self, key: &str, value: &str) -> Result<(), HostError> {
        check_storage_key(key)?;
        if value.len() > ace_av_core::widget_host::MAX_CALL_BYTES {
            return Err(HostError::Io(format!(
                "storage.set: value exceeds {} bytes",
                ace_av_core::widget_host::MAX_CALL_BYTES
            )));
        }
        let map = {
            let mut map = HOST_STORAGE.lock().unwrap();
            map.insert(key.to_string(), value.to_string());
            map.clone()
        };
        // LAUNCHER-005: write through to the app's state file when one is bound.
        if let Some(Err(error)) = super::ace_app_storage::persist(&map) {
            return Err(HostError::Io(format!("storage.set({key}): {error}")));
        }
        Ok(())
    }

    fn scroll_state(&mut self, handle: &str) -> Result<String, HostError> {
        let snap = crate::ui::scroll::controller::controller_snapshot(handle);
        Ok(format!(
            "{{\"offset_x\":{},\"offset_y\":{},\"viewport_w\":{},\"viewport_h\":{},\"content_w\":{},\"content_h\":{}}}",
            snap.offset_x.round() as i64,
            snap.offset_y.round() as i64,
            snap.viewport_w.round() as i64,
            snap.viewport_h.round() as i64,
            snap.content_w.round() as i64,
            snap.content_h.round() as i64,
        ))
    }
}

#[cfg(all(test, feature = "code-editor"))]
mod tests {
    use super::*;

    /// PLAN-120（N4）：生产 provider 的未知键必须以具名错误点名，不能静默返回
    /// 空串——041 的 `.WriteActive` 靠这个区别在保存失败时保旧。AV 侧此前只有
    /// 假宿主覆盖这条；这里用真实编辑器注册表再钉一次。
    #[test]
    fn p120_production_widget_host_rejects_an_unknown_editor_key_by_name() {
        let key = "plan120-production-known";
        let sk = crate::ui::code_editor::storage_key(key);
        crate::ui::code_editor::ensure_font_system_call();
        crate::ui::code_editor::code_editor(&sk, &crate::ui::code_editor::CodeEditorConfig::default());
        crate::ui::code_editor::code_editor_set_text(&sk, "hello");

        let mut provider = UiWidgetHostProvider::new();
        assert_eq!(provider.editor_text(key).unwrap(), "hello");

        let error = provider
            .editor_text("plan120-production-missing")
            .expect_err("an unknown key must not read as empty text");
        match error {
            HostError::Io(message) => {
                assert!(message.contains("no editor registered for key"), "{message}");
                assert!(message.contains("plan120-production-missing"), "{message}");
            }
            other => panic!("the failure must be a named host error, got {other:?}"),
        }
        crate::ui::code_editor::code_editor_dispose(&sk);
    }

    /// 写入口的相反边界：元素尚未构建时 set_text 会建实例（041 的新建 tab
    /// 先写缓冲、后渲染元素），随后读回同一台。
    #[test]
    fn p120_production_widget_host_can_seed_an_editor_before_its_element() {
        let key = "plan120-production-seed";
        let sk = crate::ui::code_editor::storage_key(key);
        assert!(crate::ui::code_editor::code_editor_text(&sk).is_none());
        let mut provider = UiWidgetHostProvider::new();
        assert!(provider.editor_set_text(key, "seeded").unwrap());
        assert_eq!(provider.editor_text(key).unwrap(), "seeded");
        crate::ui::code_editor::code_editor_dispose(&sk);
    }

    /// PLAN-120（T-05）：`Process.exit` 的退出码必须能被窗口壳读到；否则
    /// 041 的 `.ActQuit` 只是记一条日志（T-01「退出进程结束」无观测）。
    /// 真实进程退出的两轮证据见 PLAN-120 §9 的 `t05-quit`。
    #[test]
    fn p120_process_exit_is_observable_to_the_window_shell() {
        let mut provider = UiWidgetHostProvider::new();
        assert_eq!(requested_exit_code(), None);
        provider.process_exit(0).unwrap();
        assert_eq!(provider.exit_code(), Some(0));
        assert_eq!(requested_exit_code(), Some(0));
        // Other unit cases must not inherit this process-wide request.
        *REQUESTED_EXIT.lock().unwrap() = None;
    }

    #[test]
    fn p064_clipboard_set_text_dispatches_without_error() {
        let mut provider = UiWidgetHostProvider::new();
        let res = provider.clipboard_set_text("plan064-w4c-clipboard");
        assert!(res.is_ok(), "clipboard_set_text must return Ok(_), got {res:?}");
    }

    #[test]
    fn p064_time_now_ms_returns_non_negative_monotonic_i32() {
        let mut provider = UiWidgetHostProvider::new();
        let t1 = provider.time_now_ms().expect("first time_now_ms");
        let t2 = provider.time_now_ms().expect("second time_now_ms");
        assert!(t1 >= 0 && t2 >= t1, "expected monotonic non-negative ms, got t1={t1}, t2={t2}");
    }
}
