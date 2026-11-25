use ace_core::source::age_component::{ComponentMemberRow, ComponentMsgVariant};
use std::collections::BTreeMap;

/// 窗口级快捷键表：`键 → 零载荷消息`。两个来源——`bind` 成员，以及 PLAN-120
/// 的 `actions` 条目里带 `shortcut` 的动作。同一键以 `bind` 为准。
pub(super) fn widget_shortcuts(
    members: &[ComponentMemberRow],
    messages: &[ComponentMsgVariant],
) -> BTreeMap<String, String> {
    let dispatchable = |message: &str| {
        messages.iter().any(|candidate| {
            candidate.name == message && candidate.payload.is_empty() && !candidate.outbound
        })
    };
    let mut shortcuts: BTreeMap<String, String> = members
        .iter()
        .filter_map(|row| {
            if row.role != "bind" {
                return None;
            }
            let key: String = serde_json::from_str(&row.name).ok()?;
            let message = row.text.as_ref()?;
            (dispatchable(message)).then(|| (key, message.clone()))
        })
        .filter(|(key, _)| !key.is_empty() && !key.contains(':'))
        .collect();
    for row in members.iter().filter(|row| row.role == "actions") {
        let Some(text) = row.text.as_deref() else { continue };
        for action in super::ace_actions::parse(text).actions {
            if action.shortcut.is_empty() || !dispatchable(&action.handler) {
                continue;
            }
            shortcuts.entry(action.shortcut).or_insert(action.handler);
        }
    }
    shortcuts
}

#[cfg(test)]
mod tests {
    use super::*;

    use ace_core::atom_text::Span;

    fn message(name: &str, payload: &[&str]) -> ComponentMsgVariant {
        ComponentMsgVariant {
            name: name.into(),
            payload: payload.iter().map(|ty| ty.to_string()).collect(),
            outbound: false,
            span: Span { start: 0, end: 0 },
        }
    }

    /// PLAN-120：`actions` 的 `shortcut` 进入同一张表；带载荷的 handler 不进，
    /// 同一键 `bind` 优先，无 `shortcut` 的动作不进。
    #[test]
    fn p120_action_shortcuts_join_the_bind_shortcuts() {
        let mut actions = ComponentMemberRow {
            role: "actions",
            name: String::new(),
            value: None,
            text: Some(
                "action (id: \"a\", handler: .ActNew, shortcut: \"Ctrl+N\")\n\
                 action (id: \"b\", handler: .SrcChanged, shortcut: \"Ctrl+X\")\n\
                 action (id: \"c\", handler: .ActAbout)\n\
                 action (id: \"d\", handler: .ActSave, shortcut: \"Ctrl+S\")\n"
                    .into(),
            ),
            num: None,
            stmts: Vec::new(),
            sources: Vec::new(),
            source_spans: Vec::new(),
            span: Span { start: 0, end: 0 },
            watch_body: None,
        };
        let messages = vec![
            message("ActNew", &[]),
            message("ActAbout", &[]),
            message("ActSave", &[]),
            message("SrcChanged", &["int"]),
        ];
        assert_eq!(
            widget_shortcuts(std::slice::from_ref(&actions), &messages),
            BTreeMap::from([("Ctrl+n".to_string(), "ActNew".to_string()), ("Ctrl+s".to_string(), "ActSave".to_string())])
        );
        actions.role = "design";
        assert!(widget_shortcuts(&[actions], &messages).is_empty());
    }
}
