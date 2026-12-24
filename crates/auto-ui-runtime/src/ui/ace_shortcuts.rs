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

/// Apply OS user keymap overrides (action id -> display shortcut) to the
/// shortcut -> handler table. Overrides apply after `bind`/`action` merge so
/// explicit user keymaps win on the new key, and release the old key when no
/// other action still owns it. Pure and side-effect free for unit testing.
pub(super) fn apply_keymap_override_entries(
    base: &BTreeMap<String, String>,
    actions: &super::ace_actions::Registry,
    overrides: &std::collections::HashMap<String, String>,
) -> BTreeMap<String, String> {
    if overrides.is_empty() {
        return base.clone();
    }
    let mut out = base.clone();
    for a in &actions.actions {
        if let Some(raw) = overrides.get(&a.id) {
            let new_key = super::ace_actions::normalize_shortcut(raw);
            if new_key.is_empty() {
                continue;
            }
            let old_key = a.shortcut.clone();
            if !old_key.is_empty() && out.get(&old_key) == Some(&a.handler) {
                let shared = actions
                    .actions
                    .iter()
                    .any(|other| other.id != a.id && other.shortcut == old_key);
                if !shared {
                    out.remove(&old_key);
                }
            }
            out.insert(new_key, a.handler.clone());
        }
    }
    out
}

pub(super) fn with_os_keymap_overrides(
    base: &BTreeMap<String, String>,
    actions: &super::ace_actions::Registry,
) -> BTreeMap<String, String> {
    let overrides = crate::ui::action_config::load_os_keymap_overrides();
    apply_keymap_override_entries(base, actions, &overrides)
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
    #[test]
    fn m6_daily_keymap_override_remaps_action_and_keeps_unrelated() {
        let actions = super::super::ace_actions::Registry {
            actions: vec![
                super::super::ace_actions::ActionEntry {
                    id: "view.tab-next".into(), handler: "TabNext".into(), title: "".into(),
                    icon: "".into(), shortcut: "Ctrl+Tab".into(), enabled_if: None, checked_if: None,
                },
                super::super::ace_actions::ActionEntry {
                    id: "file.quit".into(), handler: "Quit".into(), title: "".into(),
                    icon: "".into(), shortcut: "Ctrl+Q".into(), enabled_if: None, checked_if: None,
                },
            ],
            toolbar: Vec::new(),
        };
        let base = BTreeMap::from([
            ("Ctrl+Tab".to_string(), "TabNext".to_string()),
            ("Ctrl+Q".to_string(), "Quit".to_string()),
        ]);
        let overrides = std::collections::HashMap::from([
            ("view.tab-next".to_string(), "Alt+F6".to_string()),
        ]);
        let out = apply_keymap_override_entries(&base, &actions, &overrides);
        assert_eq!(out.get("Alt+F6").map(String::as_str), Some("TabNext"));
        assert!(!out.contains_key("Ctrl+Tab"), "old action shortcut released");
        assert_eq!(out.get("Ctrl+Q").map(String::as_str), Some("Quit"), "unrelated action untouched");
    }
}

