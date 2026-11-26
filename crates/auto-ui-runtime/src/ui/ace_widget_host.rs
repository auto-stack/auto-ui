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

/// The exit code a checked program requested via `Process.exit`, if any.
pub fn requested_exit_code() -> Option<i32> {
    *REQUESTED_EXIT.lock().unwrap()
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

    fn console_log(&mut self, line: &str) -> Result<(), HostError> {
        auto_lang_core::vm::ui_console::ui_console_push(line);
        Ok(())
    }

    fn console_lines(&mut self) -> Result<String, HostError> {
        Ok(auto_lang_core::vm::ui_console::ui_console_lines(
            auto_lang_core::vm::ui_console::DEFAULT_LINES,
        ))
    }

    fn console_clear(&mut self) -> Result<(), HostError> {
        auto_lang_core::vm::ui_console::ui_console_clear();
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
}
