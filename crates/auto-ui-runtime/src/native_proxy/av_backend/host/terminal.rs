use std::collections::BTreeSet;
use std::sync::Arc;

use auto_terminal_core::TerminalHostProvider;
use serde_json::{json, Value};

use crate::ui::terminal_provider::TerminalUiProvider;

use super::Operation;

pub(super) const OPERATIONS: &[Operation] = &[
    (
        "engine_spawn_ex",
        "term_spawn_ex",
        "program str, argv List<Str>, cwd str, cols int, rows int",
        "int",
    ),
    ("engine_free", "term_free", "handle int", "void"),
    (
        "engine_write_line",
        "term_write_line",
        "handle int, line str",
        "void",
    ),
    (
        "engine_write_raw",
        "term_write_raw",
        "handle int, data str",
        "void",
    ),
    (
        "engine_rows_for",
        "term_rows_for",
        "handle int, key str",
        "List<Str>",
    ),
    (
        "engine_pump_for",
        "term_pump_for",
        "handle int, key str",
        "int",
    ),
    (
        "engine_apply_resize_for",
        "term_apply_resize_for",
        "handle int, key str",
        "int",
    ),
    (
        "engine_viewport_cols",
        "term_viewport_cols",
        "handle int",
        "int",
    ),
    (
        "engine_viewport_rows",
        "term_viewport_rows",
        "handle int",
        "int",
    ),
    ("engine_cursor_row", "term_cursor_row", "handle int", "int"),
    ("engine_cursor_col", "term_cursor_col", "handle int", "int"),
    (
        "engine_backlog_pending_mb",
        "term_backlog_pending_mb",
        "handle int",
        "int",
    ),
    (
        "engine_backlog_paused",
        "term_backlog_paused",
        "handle int",
        "int",
    ),
    (
        "engine_backlog_take_alerts",
        "term_backlog_take_alerts",
        "handle int",
        "int",
    ),
    (
        "engine_backlog_dropped",
        "term_backlog_dropped",
        "handle int",
        "int",
    ),
    ("engine_interrupt", "term_interrupt", "handle int", "int"),
    ("engine_is_exited", "term_is_exited", "handle int", "bool"),
    ("engine_menu_take", "term_menu_take", "", "int"),
    ("window_width", "term_window_width", "", "int"),
    ("window_height", "term_window_height", "", "int"),
    ("config_profiles", "term_config_profiles", "", "List<Str>"),
    (
        "config_default_profile",
        "term_config_default_profile",
        "",
        "str",
    ),
    (
        "config_profiles_full",
        "term_config_profiles_full",
        "",
        "List<Str>",
    ),
    (
        "config_spawn_program",
        "term_config_spawn_program",
        "profile str",
        "str",
    ),
    (
        "config_spawn_argv",
        "term_config_spawn_argv",
        "profile str",
        "List<Str>",
    ),
    (
        "config_spawn_cwd",
        "term_config_spawn_cwd",
        "profile str",
        "str",
    ),
    (
        "engine_scroll_pending_for",
        "term_scroll_pending_for",
        "handle int, key str",
        "int",
    ),
    (
        "engine_pend_resize_geom",
        "term_pend_resize_geom",
        "key str, geom str",
        "int",
    ),
    ("engine_history", "term_history", "handle int", "int"),
];

#[derive(Default)]
pub(super) struct Sessions {
    provider: Option<Arc<dyn TerminalHostProvider>>,
    handles: BTreeSet<i64>,
}

impl Sessions {
    pub(super) fn dispatch(&mut self, operation: &str, args: &Value) -> Option<Value> {
        use auto_host_runtime::host_runtime::host_capabilities::process_default_terminal_host_provider;

        let provider = self.provider.get_or_insert_with(|| {
            process_default_terminal_host_provider().unwrap_or_else(|| {
                Arc::new(TerminalUiProvider::new(auto_terminal_core::shared()))
            })
        });
        let text = |key: &str| args.get(key)?.as_str();
        let number = |key: &str| args.get(key)?.as_i64();
        match operation {
            "term_engine_spawn" => {
                let handle = provider.spawn("", number("cols")?, number("rows")?);
                if handle > 0 {
                    self.handles.insert(i64::from(handle));
                }
                return Some(json!(handle));
            }
            "term_spawn_ex" => {
                let argv = args
                    .get("argv")?
                    .as_array()?
                    .iter()
                    .map(|item| item.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()?;
                let handle = provider.spawn_ex(
                    text("program")?,
                    &argv,
                    text("cwd")?,
                    number("cols")?,
                    number("rows")?,
                );
                if handle > 0 {
                    self.handles.insert(i64::from(handle));
                }
                return Some(json!(handle));
            }
            "term_menu_take" => return Some(json!(provider.menu_take())),
            "term_window_width" => return Some(json!(provider.window_width())),
            "term_window_height" => return Some(json!(provider.window_height())),
            "term_config_profiles" => return Some(json!(provider.config_profiles())),
            "term_config_default_profile" => return Some(json!(provider.config_default_profile())),
            "term_config_profiles_full" => return Some(json!(provider.config_profiles_full())),
            "term_config_spawn_program" => {
                return Some(json!(provider.config_spawn_program(text("profile")?)))
            }
            "term_config_spawn_argv" => {
                return Some(json!(provider.config_spawn_argv(text("profile")?)))
            }
            "term_config_spawn_cwd" => {
                return Some(json!(provider.config_spawn_cwd(text("profile")?)))
            }
            "term_pend_resize_geom" => {
                return Some(json!(provider.pend_resize_geom(text("key")?, text("geom")?)))
            }
            _ => {}
        }
        let handle = number("handle")?;
        let owned = self.handles.contains(&handle);
        Some(match (operation, owned) {
            ("term_free" | "term_engine_free", true) => {
                self.handles.remove(&handle);
                provider.free(handle);
                if operation == "term_engine_free" { json!(true) } else { Value::Null }
            }
            ("term_write_line" | "term_engine_write_line", true) => {
                provider.write_line(handle, text("line")?);
                if operation == "term_engine_write_line" { json!(true) } else { Value::Null }
            }
            ("term_engine_resize", true) => {
                provider.resize(handle, number("cols")?, number("rows")?);
                json!(true)
            }
            ("term_engine_free" | "term_engine_write_line" | "term_engine_resize", false) => json!(false),
            ("term_engine_rows", true) => json!(provider.rows(handle)),
            ("term_engine_rows", false) => json!([]),
            ("term_write_raw", true) => {
                provider.write_raw(handle, text("data")?);
                Value::Null
            }
            ("term_free" | "term_write_line" | "term_write_raw", false) => Value::Null,
            ("term_rows_for", true) => json!(provider.rows_for(handle, text("key")?)),
            ("term_rows_for", false) => json!([]),
            ("term_interrupt" | "term_engine_interrupt", true) => json!(provider.interrupt(handle)),
            ("term_interrupt" | "term_engine_interrupt", false) => json!(-1),
            ("term_is_exited" | "term_engine_is_exited", _) => json!(!owned || provider.is_exited(handle)),
            ("term_pump_for", true) => json!(provider.pump_for(handle, text("key")?)),
            ("term_apply_resize_for", true) => {
                json!(provider.apply_resize_for(handle, text("key")?))
            }
            ("term_scroll_pending_for", true) => {
                json!(provider.scroll_pending_for(handle, text("key")?))
            }
            ("term_viewport_cols", true) => json!(provider.viewport_cols(handle)),
            ("term_viewport_rows", true) => json!(provider.viewport_rows(handle)),
            ("term_cursor_row", true) => json!(provider.cursor_row(handle)),
            ("term_cursor_col", true) => json!(provider.cursor_col(handle)),
            ("term_backlog_pending_mb", true) => json!(provider.backlog_pending_mb(handle)),
            ("term_backlog_paused", true) => json!(provider.backlog_paused(handle)),
            ("term_backlog_take_alerts", true) => json!(provider.backlog_take_alerts(handle)),
            ("term_backlog_dropped", true) => json!(provider.backlog_dropped(handle)),
            ("term_history", true) => json!(provider.history(handle)),
            (name, false) if OPERATIONS.iter().any(|(_, id, _, _)| *id == name) => json!(0),
            _ => return None,
        })
    }
}

impl Drop for Sessions {
    fn drop(&mut self) {
        if let Some(provider) = &self.provider {
            for handle in &self.handles {
                provider.free(*handle);
            }
        }
    }
}
