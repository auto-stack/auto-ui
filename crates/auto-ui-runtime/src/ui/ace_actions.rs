//! PLAN-120：widget `actions { … }` 注册表的宿主侧读取。
//!
//! AGE 只把注册表按原文交给宿主（`ComponentMemberRow { role: "actions" }`），
//! 条目的 `handler` 与 `id` 已在语言侧校验。这里解析条目与 `toolbar {}` 的
//! 顺序，供快捷键回退层与工具栏占位合成使用；条目不参与受检执行。

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActionEntry {
    pub id: String,
    pub handler: String,
    pub title: String,
    pub icon: String,
    /// 作者写的快捷键，经 [`normalize_shortcut`] 归一；未声明为空串。
    pub shortcut: String,
    pub enabled_if: Option<String>,
    pub checked_if: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ToolbarItem {
    Action(String),
    Separator,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Registry {
    pub actions: Vec<ActionEntry>,
    pub toolbar: Vec<ToolbarItem>,
}

/// 与旧 VM 的 `action_config::normalize_shortcut` 同一规则：修饰键按
/// `Ctrl`/`Alt`/`Shift` 顺序前置，单字母小写。保留 `Shift` 以区分
/// `F3`/`Shift+F3`、`F7`/`Shift+F7`、`Ctrl+F`/`Ctrl+Shift+F`（PLAN-035）。
pub(crate) fn normalize_shortcut(shortcut: &str) -> String {
    let (mut ctrl, mut alt, mut shift, mut key) = (false, false, false, String::new());
    for part in shortcut.split('+') {
        let raw = part.trim();
        match raw.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "" => {}
            _ => key = raw.to_string(),
        }
    }
    if key.is_empty() {
        return String::new();
    }
    if key.chars().count() == 1 {
        key = key.to_lowercase();
    }
    let mut out = String::new();
    if ctrl {
        out.push_str("Ctrl+");
    }
    if alt {
        out.push_str("Alt+");
    }
    if shift {
        out.push_str("Shift+");
    }
    out.push_str(&key);
    out
}

/// 从 `open`（指向 `(`）找配平的 `)`，跳过字符串字面量。
fn group_end(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let (mut depth, mut in_str, mut i) = (0usize, false, open);
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_str => {
                i += 2;
                continue;
            }
            b'"' => in_str = !in_str,
            b'(' if !in_str => depth += 1,
            b')' if !in_str => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// `text[..at]` 末尾的标识符（跳过其后的空白）。
fn word_before(text: &str, at: usize) -> &str {
    let bytes = text.as_bytes();
    let mut end = at;
    while end > 0 && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && is_ident_byte(bytes[start - 1]) {
        start -= 1;
    }
    &text[start..end]
}

fn unescape_quoted(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// 括号内按顶层逗号切出的 `键: 值`；值是字符串字面量或 `.名字`。
fn fields(entry: &str) -> Vec<(String, String)> {
    let bytes = entry.as_bytes();
    let (mut depth, mut in_str, mut start) = (0i32, false, 0usize);
    let mut out = Vec::new();
    let mut part = |entry: &str, start: usize, end: usize, out: &mut Vec<(String, String)>| {
        let part = entry[start..end].trim();
        if let Some((key, value)) = part.split_once(':') {
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|rest| rest.strip_suffix('"'))
                .map(unescape_quoted)
                .unwrap_or_else(|| value.trim_start_matches('.').to_string());
            out.push((key.trim().to_string(), value));
        }
    };
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_str => {
                i += 2;
                continue;
            }
            b'"' => in_str = !in_str,
            b'(' | b'{' | b'[' if !in_str => depth += 1,
            b')' | b'}' | b']' if !in_str => depth -= 1,
            b',' if !in_str && depth == 0 => {
                part(entry, start, i, &mut out);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    part(entry, start, bytes.len(), &mut out);
    out
}

fn field<'a>(fields: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fields.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str())
}

/// 解析注册表原文：`actions` 直属的 `action (…)` 条目，以及 `toolbar { … }` 里
/// 按原文顺序的 `item (action: …)` 与 `sep`。认不出的条目跳过。
pub(crate) fn parse(text: &str) -> Registry {
    let mut registry = Registry::default();
    let bytes = text.as_bytes();
    let (mut depth, mut in_str, mut i) = (0usize, false, 0usize);
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_str => {
                i += 2;
                continue;
            }
            b'"' => in_str = !in_str,
            b'{' if !in_str => depth += 1,
            b'}' if !in_str => depth = depth.saturating_sub(1),
            b'(' if !in_str => {
                let Some(close) = group_end(text, i) else { break };
                let inside = &text[i + 1..close];
                let word = word_before(text, i);
                if depth == 0 && word == "action" {
                    let fields = fields(inside);
                    registry.actions.push(ActionEntry {
                        id: field(&fields, "id").unwrap_or_default().to_string(),
                        handler: field(&fields, "handler").unwrap_or_default().to_string(),
                        title: field(&fields, "title").unwrap_or_default().to_string(),
                        icon: field(&fields, "icon").unwrap_or_default().to_string(),
                        shortcut: field(&fields, "shortcut").map(normalize_shortcut).unwrap_or_default(),
                        enabled_if: field(&fields, "enabled_if").map(str::to_string),
                        checked_if: field(&fields, "checked_if").map(str::to_string),
                    });
                } else if depth == 1 && word == "item" {
                    if let Some(action) = field(&fields(inside), "action") {
                        registry.toolbar.push(ToolbarItem::Action(action.to_string()));
                    }
                }
                i = close + 1;
                continue;
            }
            b's' if !in_str && depth == 1 && text[i..].starts_with("sep")
                && !i.checked_sub(1).is_some_and(|before| is_ident_byte(bytes[before]))
                && !bytes.get(i + 3).is_some_and(|b| is_ident_byte(*b)) =>
            {
                registry.toolbar.push(ToolbarItem::Separator);
                i += 3;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    registry
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"
        action (id: "file.new",        handler: .ActNew,        title: "新建",   icon: "file-plus",   shortcut: "Ctrl+n")
        action (id: "file.save",       handler: .ActSave,       title: "保存",   icon: "save",        shortcut: "Ctrl+s",
                enabled_if: ".store.tab_count > 0")
        action (id: "edit.undo",       handler: .ActUndo,       title: "撤销",   icon: "undo-2",      checked_if: ".store.edits > 0")
        action (id: "help.about",      handler: .ActAbout,      title: "关于")

        toolbar {
            item (action: "file.new")
            item (action: "file.save")
            sep
            item (action: "edit.undo")
        }
    "#;

    #[test]
    fn p120_actions_registry_reads_entries_in_authored_order() {
        let registry = parse(TEXT);
        let ids: Vec<&str> = registry.actions.iter().map(|action| action.id.as_str()).collect();
        assert_eq!(ids, ["file.new", "file.save", "edit.undo", "help.about"]);
        assert_eq!(registry.actions[0].handler, "ActNew");
        assert_eq!(registry.actions[0].title, "新建");
        assert_eq!(registry.actions[0].shortcut, "Ctrl+n");
        assert_eq!(registry.actions[1].enabled_if.as_deref(), Some(".store.tab_count > 0"));
        assert_eq!(registry.actions[2].checked_if.as_deref(), Some(".store.edits > 0"));
        assert_eq!(registry.actions[3].shortcut, "");
        assert!(parse("action (id: \"a\", handler: .A)").toolbar.is_empty());
    }

    #[test]
    fn p120_actions_registry_keeps_toolbar_order_with_separators() {
        let registry = parse(TEXT);
        assert_eq!(
            registry.toolbar,
            vec![
                ToolbarItem::Action("file.new".into()),
                ToolbarItem::Action("file.save".into()),
                ToolbarItem::Separator,
                ToolbarItem::Action("edit.undo".into()),
            ]
        );
    }

    /// 值里的括号、逗号与 `sep` 拼写不干扰切分。
    #[test]
    fn p120_actions_registry_ignores_delimiters_inside_values() {
        let registry = parse(
            "action (id: \"a,b (c)\", handler: .A, title: \"sep (\")\n\
             toolbar {\n    sep\n    item (action: \"a,b (c)\")\n}\n",
        );
        assert_eq!(registry.actions[0].id, "a,b (c)");
        assert_eq!(registry.actions[0].title, "sep (");
        assert_eq!(
            registry.toolbar,
            vec![ToolbarItem::Separator, ToolbarItem::Action("a,b (c)".into())]
        );
    }

    #[test]
    fn p120_shortcuts_normalize_like_the_legacy_action_config() {
        assert_eq!(normalize_shortcut("Ctrl+n"), "Ctrl+n");
        assert_eq!(normalize_shortcut("alt+F4"), "Alt+F4");
        assert_eq!(normalize_shortcut("Ctrl+Shift+Z"), "Ctrl+Shift+z");
        assert_eq!(normalize_shortcut("Shift+F3"), "Shift+F3");
        assert_eq!(normalize_shortcut("Ctrl+Shift+F"), "Ctrl+Shift+f");
        assert_eq!(normalize_shortcut("Ctrl+J"), "Ctrl+j");
        assert_eq!(normalize_shortcut("Ctrl+"), "");
    }

    #[test]
    fn m7_actions_parse_unescapes_backslash_shortcut() {
        use iced::keyboard::{Key, Modifiers};
        let registry = parse(
            r#"action (id: "edit.goto-bracket", handler: .ActGotoBracket, title: "跳转到匹配括号", shortcut: "Ctrl+Shift+\\")"#,
        );
        assert_eq!(registry.actions.len(), 1);
        assert_eq!(registry.actions[0].shortcut, "Ctrl+Shift+\\");
        assert_eq!(
            crate::ui::iced::renderer::component_shortcut_key(
                Key::Character("\\".into()),
                Modifiers::CTRL | Modifiers::SHIFT,
            )
            .as_deref(),
            Some(registry.actions[0].shortcut.as_str()),
        );
        // Also ensure escaped quotes inside strings do not confuse scanning.
        let r2 = parse(r#"action (id: "a\"b", handler: .H, title: "x\\y", shortcut: "Ctrl+\\")"#);
        assert_eq!(r2.actions[0].id, "a\"b");
        assert_eq!(r2.actions[0].title, "x\\y");
        assert_eq!(r2.actions[0].shortcut, "Ctrl+\\");
    }
}
