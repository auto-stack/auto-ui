// The editor emits rendered text. Never write that serialization back over
// the user's source. Limit native changes to exact plaintext spans, routing
// unsupported syntax and structural edits through the declared fallback.
use auto_ui_runtime::ui::autodown_editor::core as doc_core;
use std::sync::Arc;
#[derive(Clone, Debug, PartialEq)]
pub struct RichEdit {
    view: String,
    key: String,
    uid: i32,
    revision: i32,
    format: String,
    source: String,
    rendered: String,
}

thread_local! {
    static RICH_VIEWS:std::cell::RefCell<std::collections::HashMap<String,std::sync::Weak<RichEdit>>> = Default::default();
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rich_view<M: std::fmt::Debug + Clone>(
    key: String,
    value: String,
    uid: i32,
    doc: String,
    revision: i32,
    can_edit: bool,
    format: String,
    msg: fn(Arc<RichEdit>) -> M,
    on_link: Option<auto_ui_runtime::ui::view::LinkCallback<M>>,
) -> auto_ui_runtime::ui::view::View<M> {
    let view = if can_edit {
        key
    } else {
        doc_core::read_view_key(&key)
    };
    let on_change = if can_edit {
        ce::ensure_font_system_call();
        let core = doc_core::autodown_editor(&view);
        let cursor = core.text_selection();
        if core.sync_external(&value, true) {
            if let Some((a, b)) = cursor.filter(|(a, b)| a.block == b.block) {
                core.focus_text_range(a.block, a.offset, b.offset);
            }
        }
        let state = Arc::new(RichEdit {
            view: view.clone(),
            key: doc,
            uid,
            revision,
            format,
            source: value.clone(),
            rendered: core.emit_document(),
        });
        RICH_VIEWS.with(|slots| {
            let mut slots = slots.borrow_mut();
            slots.retain(|_, entry| entry.strong_count() > 0);
            slots.insert(view.clone(), Arc::downgrade(&state));
        });
        Some(msg(state))
    } else {
        None
    };
    auto_ui_runtime::ui::view::View::AutodownEditor {
        key: view,
        value,
        is_final: true,
        on_change,
        on_focus: None,
        on_link,
        placeholder: None,
        style: None,
    }
}

struct RichRange {
    start: usize,
    end: usize,
    line: usize,
    insert: String,
    exact: bool,
}

impl RichEdit {
    // Prefix/suffix comparison is between the two editor projections, not
    // between the document source and the editor's normalized export.
    fn changed_range(&self, current: &str) -> RichRange {
        let mut head = 0;
        for (a, b) in self.rendered.chars().zip(current.chars()) {
            if a != b {
                break;
            }
            head += a.len_utf8();
        }
        let mut tail = 0;
        for (a, b) in self.rendered[head..]
            .chars()
            .rev()
            .zip(current[head..].chars().rev())
        {
            if a != b {
                break;
            }
            tail += a.len_utf8();
        }
        let prefix = &self.rendered[..head];
        let line = prefix.bytes().filter(|&b| b == b'\n').count();
        let col = prefix.rsplit('\n').next().unwrap_or("").len();
        let old_row = self.rendered.split('\n').nth(line).unwrap_or_default();
        let before = &self.rendered[head..self.rendered.len() - tail];
        let insert = current[head..current.len() - tail].to_owned();
        let start = self
            .source
            .split_inclusive('\n')
            .take(line)
            .map(str::len)
            .sum::<usize>();
        let row = self.source[start..]
            .split('\n')
            .next()
            .unwrap_or_default()
            .trim_end_matches('\r');
        let exact = row == old_row
            && !before.contains('\n')
            && self
                .source
                .trim_end_matches(['\r', '\n'])
                .split('\n')
                .count()
                == self.rendered.split('\n').count();
        let (start, end) = if exact {
            (start + col, start + col + before.len())
        } else {
            (start, start + row.len())
        };
        RichRange {
            start,
            end,
            line: line + 1,
            insert,
            exact,
        }
    }

    fn checked_version(&self, r: &RichRange) -> Option<String> {
        use autodown_core::source_map::{applySourcePatches, parseSourceMap, SrcPatch};
        if !r.exact
            || r.insert.contains(['\n', '\r', '\0'])
            || self.source.len() > i32::MAX as usize
        {
            return None;
        }
        let src = &self.source;
        let map = parseSourceMap(src, &self.format);
        if !map.locatable {
            return None;
        }
        let (start, end) = (r.start as i64, r.end as i64);
        let plain = |s: &str| {
            !s.contains([
                '*',
                '_',
                '[',
                ']',
                '~',
                '<',
                '>',
                '{',
                '}',
                '|',
                '$',
                '^',
                '\\',
                char::from(96),
            ])
        };
        if !plain(&r.insert) {
            return None;
        }
        if !src.is_empty() {
            let block = map
                .blocks
                .iter()
                .find(|b| b.start <= start && end <= b.end)?;
            if !matches!(block.kind.as_str(), "heading" | "paragraph") {
                return None;
            }
            let text = src.get(block.start as usize..block.end as usize)?;
            let marker = text.trim_start_matches('#');
            if !plain(text)
                || text.contains('\n')
                || text.starts_with("    ")
                || (text.starts_with('#')
                    && start < block.start + (text.len() - marker.len()) as i64 + 1)
                || map.segments.iter().any(|s| {
                    s.start <= end
                        && start <= s.end
                        && matches!(s.kind.as_str(), "code" | "unknown")
                })
            {
                return None;
            }
        }
        let checked = applySourcePatches(
            src,
            &map.version,
            vec![SrcPatch {
                start,
                end,
                text: r.insert.clone(),
            }],
        );
        if !checked.ok || checked.applied.len() != 1 {
            return None;
        }
        let updated = parseSourceMap(&checked.text, &self.format);
        let plain_empty = updated.blocks.is_empty() && checked.text.trim().is_empty();
        let init =
            src.is_empty() && updated.blocks.len() == 1 && updated.blocks[0].kind == "paragraph";
        let stable = map
            .blocks
            .iter()
            .map(|b| &b.kind)
            .eq(updated.blocks.iter().map(|b| &b.kind));
        if !updated.locatable || !(plain_empty || init || stable) {
            return None;
        }
        Some(map.version)
    }

    pub(super) fn apply<M>(
        &self,
        patch: fn(i32, String, i32, String, i32, i32, i32, i32, String, String) -> M,
        fallback: fn(i32, String, i32, String, String, i32, i32, i32, String) -> M,
    ) -> Option<M> {
        let owner = RICH_VIEWS.with(|m| {
            m.borrow()
                .get(&self.view)
                .and_then(std::sync::Weak::upgrade)
        })?;
        if !std::ptr::eq(self, owner.as_ref()) {
            return None;
        }
        let now = doc_core::autodown_editor_text(&self.view)?;
        if now == self.rendered {
            return None;
        }
        let r = self.changed_range(&now);
        let start = i32::try_from(r.start).ok()?;
        let end = i32::try_from(r.end).ok()?;
        if let Some(version) = self.checked_version(&r) {
            let before = self.source.get(r.start..r.end)?;
            let a = self.source[..r.start].chars().count() as i32;
            return Some(patch(
                self.uid,
                self.key.clone(),
                self.revision,
                version,
                start,
                end,
                a,
                a + before.chars().count() as i32,
                r.insert,
                before.to_owned(),
            ));
        }
        let core = doc_core::autodown_editor(&self.view);
        ce::with_font_system(|fs| core.rebuild(&self.source, fs));
        Some(fallback(
            self.uid,
            self.key.clone(),
            self.revision,
            "protected_syntax".into(),
            "为保留原有格式，请在源码模式编辑这段内容。".into(),
            r.line as i32,
            start,
            end,
            r.insert,
        ))
    }
}
