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
    slots: HashMap<(Vec<usize>, u64), Slot>,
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
            let key = (instance.position.clone(), instance.instance);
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
                        slot.model.open(config);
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