//! PLAN-120：受检包面的 FileDialog 宿主 pump。官方 FileDialog 包只渲染视图；
//! 目录、选择与确认经 `fd_command`/`fd_view`/`fd_event` 邮箱与宿主往返。旧
//! VM 车道由 `ui/file_dialog/component_io.rs` 消费这条协议；受检包面没有
//! `VmBridge`，因此这里按渲染位置直接读写子件 model 的标量字段，并复用同一个
//! `DialogModel` 与命令解析（`parse_command`/`apply_command`）。
//!
//! 一个实例的回合：子件 Tick 写 `fd_command` → 本 pump 解析并驱动模型 →
//! 把投影写进 `fd_view`、把终态事件写进 `fd_event` → 子件下一次 Tick 消费，
//! 经 outbound 事件把 `accepted`/`cancelled`/`error` 交给父件 handler。

use std::collections::{HashMap, HashSet, VecDeque};

use ace_av::age_component::ComponentFieldValue;
use ace_av::age_package::live_session::WidgetSession;

use crate::ui::file_dialog::{
    apply_command, error_event, parse_command, Command, DialogEvent, DialogModel, Failure,
};

struct Slot {
    last_command: String,
    model: DialogModel,
    events: VecDeque<serde_json::Value>,
}

#[derive(Default)]
pub(crate) struct CheckedFileDialogIo {
    slots: HashMap<u64, Slot>,
}

impl CheckedFileDialogIo {
    /// Drive every mounted FileDialog instance one step. Returns whether any
    /// mailbox field changed; the caller republishes the frame either way.
    pub(crate) fn pump(&mut self, session: &WidgetSession) -> bool {
        let mut live = HashSet::new();
        let mut changed = false;
        for instance in session.child_instances() {
            if instance.component != "FileDialog" {
                continue;
            }
            // The mount identity is stable across compositions; the render
            // position is not (a preceding sibling appearing shifts it), so the
            // slot must key on the instance alone.
            let key = instance.instance;
            live.insert(key.clone());
            let fields = match session.child_scalars(&instance.position) {
                Ok(fields) => fields,
                Err(_) => continue,
            };
            let field = |name: &str| {
                fields
                    .iter()
                    .find(|(field, _)| field == name)
                    .map(|(_, value)| value.clone())
            };
            let slot = self.slots.entry(key).or_insert_with(|| Slot {
                last_command: String::new(),
                model: DialogModel::default(),
                events: VecDeque::new(),
            });
            let command = match field("fd_command") {
                Some(ComponentFieldValue::Str(command)) => command,
                _ => String::new(),
            };
            if !command.is_empty() && command != slot.last_command {
                slot.last_command = command.clone();
                match parse_command(&command) {
                    Ok(Command::Open { config }) => {
                        // Mirror the legacy mailbox: a new session drops terminal
                        // events that belong to the previous one.
                        if slot.model.open(config) {
                            slot.events.clear();
                            if field("fd_event") != Some(ComponentFieldValue::Str(String::new()))
                                && session
                                    .set_child_scalar(
                                        &instance.position,
                                        "fd_event",
                                        ComponentFieldValue::Str(String::new()),
                                    )
                                    .is_ok()
                            {
                                changed = true;
                            }
                        }
                        changed = true;
                    }
                    Ok(other) => {
                        apply_command(&mut slot.model, other);
                        changed = true;
                    }
                    Err(error) => slot.events.push_back(error_event(Failure::new(
                        "invalid_path",
                        format!("FileDialog request: {error}"),
                        true,
                    ))),
                }
            }
            if slot.model.poll() {
                changed = true;
            }
            for event in slot.model.take_events() {
                slot.events.push_back(match event {
                    DialogEvent::Accepted(files) => serde_json::json!({
                        "kind": "accepted",
                        "payload": serde_json::json!({"files": files}).to_string(),
                    }),
                    DialogEvent::Cancelled => serde_json::json!({
                        "kind": "cancelled",
                        "payload": "",
                    }),
                    DialogEvent::Error(error) => error_event(error),
                });
                changed = true;
            }
            let view = serde_json::to_string(&slot.model.projection())
                .expect("the FileDialog projection serializes");
            if field("fd_view") != Some(ComponentFieldValue::Str(view.clone()))
                && session
                    .set_child_scalar(
                        &instance.position,
                        "fd_view",
                        ComponentFieldValue::Str(view),
                    )
                    .is_ok()
            {
                changed = true;
            }
            let event_pending = matches!(
                field("fd_event"),
                Some(ComponentFieldValue::Str(event)) if !event.is_empty()
            );
            if !event_pending {
                if let Some(event) = slot.events.pop_front() {
                    if session
                        .set_child_scalar(
                            &instance.position,
                            "fd_event",
                            ComponentFieldValue::Str(event.to_string()),
                        )
                        .is_ok()
                    {
                        changed = true;
                    }
                }
            }
        }
        self.slots.retain(|key, _| live.contains(key));
        changed
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ace_av::age_package::live_session::{WidgetProgram, WidgetSession};
    use ace_av::age_package::ExecLimits;
    use ace_core::source::age_h0::LegacyWidgetAlias;
    use ace_core::source::age_package::compile_age_package_widget_runtime;
    use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};

    /// PLAN-120（T-15）：受检 FileDialog 邮箱的永久回归。宿主写 `fd_command`
    /// （模拟包内 Tick 的产物）→ pump 驱动模型并写 `fd_view` → 保存态可接受后
    /// 发 confirm → pump 写 `fd_event`；已打开的新会话丢弃上一会话的终态事件。
    #[test]
    fn p120_checked_file_dialog_pump_drives_the_mailbox() {
        let input = |id: &str, source: &str| PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: id.into(),
            source: source.into(),
            provider: None,
        };
        let parent = r#"
use picker: FileDialog
widget App {
    model { var seen str = "" }
    view { FileDialog() {} }
}
"#;
        let child = r#"
widget FileDialog {
    model {
        var interval int = 50
        var fd_command str = ""
        var fd_view str = ""
        var fd_event str = ""
        var fd_active bool = false
        var fd_seq int = 0
    }
    msg { Tick }
    on { .Tick -> { } }
    view { text "dialog" {} }
}
"#;
        let compiled = compile_age_package_widget_runtime(
            &[input("app", parent), input("picker", child)],
            "app::app",
            LegacyWidgetAlias::Accept,
            &[PACKAGES_CAPABILITY.into()],
        )
        .unwrap_or_else(|diagnostics| panic!("the pump fixture must compile: {diagnostics:?}"));
        let program = WidgetProgram::prepare(&compiled, "app::app").unwrap();
        let limits = ExecLimits::default();
        let session = program.open(1, &limits).unwrap();
        session
            .package_view(&compiled.description, &compiled.widget_refs, &limits)
            .unwrap();
        let instances = session.child_instances();
        assert_eq!(instances.len(), 1, "{instances:?}");
        assert_eq!(instances[0].component, "FileDialog");
        let position = instances[0].position.clone();
        let mut io = CheckedFileDialogIo::default();
        let dir = std::env::temp_dir().join(format!("p120-fd-pump-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let view = |session: &WidgetSession| -> String {
            session
                .child_scalars(&position)
                .unwrap()
                .into_iter()
                .find(|(name, _)| name == "fd_view")
                .and_then(|(_, value)| match value {
                    ComponentFieldValue::Str(view) => Some(view),
                    _ => None,
                })
                .unwrap_or_default()
        };
        let event = |session: &WidgetSession| -> String {
            session
                .child_scalars(&position)
                .unwrap()
                .into_iter()
                .find(|(name, _)| name == "fd_event")
                .and_then(|(_, value)| match value {
                    ComponentFieldValue::Str(event) => Some(event),
                    _ => None,
                })
                .unwrap_or_default()
        };
        let open = serde_json::json!({
            "op": "open",
            "seq": 1,
            "config": {
                "initialDirectory": dir.to_string_lossy(),
                "selectionMode": "saveFile",
                "defaultFileName": "untitled.at",
            },
        });
        session
            .set_child_scalar(&position, "fd_command", ComponentFieldValue::Str(open.to_string()))
            .unwrap();
        // A pending terminal event from a previous session must be dropped by
        // the open round (the legacy mailbox rule).
        session
            .set_child_scalar(
                &position,
                "fd_event",
                ComponentFieldValue::Str("{\"kind\":\"cancelled\",\"payload\":\"\"}".into()),
            )
            .unwrap();
        io.pump(&session);
        assert!(view(&session).contains("\"active\":true"), "{}", view(&session));
        assert!(event(&session).is_empty(), "{}", event(&session));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            io.pump(&session);
            if view(&session).contains("\"canAccept\":true") {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the dialog never became acceptable: {}",
                view(&session)
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        session
            .set_child_scalar(
                &position,
                "fd_command",
                ComponentFieldValue::Str("{\"op\":\"confirm\",\"seq\":2}".into()),
            )
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let accepted = loop {
            io.pump(&session);
            let event = event(&session);
            if !event.is_empty() {
                break event;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the dialog never delivered a terminal event"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert!(accepted.contains("\"kind\":\"accepted\""), "{accepted}");
        assert!(accepted.contains("untitled.at"), "{accepted}");
        // Releasing the instance discards its model; a remount starts clean.
        let _ = std::fs::remove_dir_all(&dir);
    }
}
