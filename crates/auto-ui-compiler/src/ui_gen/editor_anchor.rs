// The desktop heartbeat retries while a newly opened document is awaiting
// its first layout. Only the latest request may affect an editor on this UI thread.
struct PendingAnchor {
    seq: i32,
    uid: i32,
    generation: i32,
    line: i32,
    start: usize,
    end: usize,
    key: String,
    mode: String,
    anchor: String,
    id: String,
    label: String,
    attempts: u8,
}
thread_local! {
    static PENDING_ANCHOR: std::cell::RefCell<Option<PendingAnchor>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn cancel_anchor_reveal() -> bool {
    PENDING_ANCHOR.with(|p| p.take().is_some())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn schedule_anchor_reveal(
    seq: i64,
    key: &str,
    mode: &str,
    line: i64,
    anchor: &str,
    id: &str,
    unit_start: i64,
    unit_end: i64,
    uid: i64,
    generation: i64,
    label: &str,
) -> bool {
    cancel_anchor_reveal();
    if key.is_empty() || unit_end <= unit_start || line <= 0 {
        return false;
    }
    let (Ok(seq), Ok(uid), Ok(generation), Ok(line), Ok(start), Ok(end)) = (
        i32::try_from(seq),
        i32::try_from(uid),
        i32::try_from(generation),
        i32::try_from(line),
        usize::try_from(unit_start),
        usize::try_from(unit_end),
    ) else {
        return false;
    };
    PENDING_ANCHOR.with(|p| {
        p.replace(Some(PendingAnchor {
            seq,
            uid,
            generation,
            line,
            start,
            end,
            key: key.into(),
            mode: mode.into(),
            anchor: anchor.into(),
            id: id.into(),
            label: label.into(),
            attempts: 8,
        }))
    });
    true
}

impl PendingAnchor {
    fn source_range(&self, body: &str) -> Option<(usize, usize)> {
        let mut start = 0;
        for _ in 1..self.line {
            start += body.get(start..)?.find('\n')? + 1;
        }
        let text = body
            .get(start..)?
            .split('\n')
            .next()?
            .trim_end_matches('\r');
        if body[..start].encode_utf16().count() != self.start
            || text.encode_utf16().count() != self.end - self.start
        {
            return None;
        }
        if !self.anchor.is_empty() {
            if !text.contains(&self.anchor) {
                return None;
            }
        } else if !text.contains(&self.label) && !text.trim().chars().all(|c| c == '#') {
            return None;
        }
        Some((start, start + text.len()))
    }
}

// read_view is laid out by leaf, not by source row. Follow the editor's
// build_walk: nested items and cells each contribute their own leaves.
fn anchor_read_block(body: &str, start: usize) -> Option<usize> {
    use autodown_core::block_model::{BlockNode, BlockType};
    fn leaves(node: &BlockNode) -> usize {
        match node.kind {
            BlockType::ThematicBreak | BlockType::QueryBlock | BlockType::BlockEmbed => 0,
            BlockType::Table => node.children.iter().map(|row| row.children.len()).sum(),
            BlockType::ListBlock => node
                .children
                .iter()
                .flat_map(|item| &item.children)
                .map(leaves)
                .sum(),
            BlockType::Blockquote | BlockType::Callout | BlockType::Details => {
                node.children.iter().map(leaves).sum()
            }
            _ => 1,
        }
    }
    let map = autodown_core::source_map::parseSourceMap(body, "ad");
    if !map.locatable {
        return None;
    }
    let at = map
        .blocks
        .iter()
        .position(|b| b.start <= start as i64 && (start as i64) < b.end)?;
    let doc = autodown_core::markdown_parser::parse_blocks(body, true);
    if map.blocks.len() != doc.children.len() || leaves(&doc.children[at]) != 1 {
        return None;
    }
    Some(doc.children[..at].iter().map(leaves).sum())
}

pub(super) fn drain_anchor(
    uid: i64,
    generation: i64,
    key: &str,
    body: &str,
    mode: &str,
    revision: i64,
) -> Option<(i32, i32, i32, i32, String, String)> {
    let mut p = PENDING_ANCHOR.with(|q| q.take())?;
    if p.key != key
        || p.mode != mode
        || i64::from(p.uid) != uid
        || i64::from(p.generation) != generation
    {
        return None;
    }
    let (start, end) = p.source_range(body)?;
    let applied = if matches!(mode, "read" | "preview") {
        let raw = if mode == "read" {
            format!("read:{key}#{revision}")
        } else {
            format!("{key}#{revision}")
        };
        let block = anchor_read_block(body, start)?;
        auto_ui_runtime::ui::autodown_editor::core::queue_read_scroll(&raw, body, block)
    } else {
        Snapshot::capture(key)
            .is_some_and(|doc| doc.text == body && doc.reveal(key, start, end, true))
    };
    if applied {
        return Some((p.seq, p.uid, p.generation, p.line, p.label, p.id));
    }
    p.attempts -= 1;
    if p.attempts > 0 {
        PENDING_ANCHOR.with(|q| {
            let mut q = q.borrow_mut();
            if q.is_none() {
                *q = Some(p);
            }
        });
    }
    None
}

#[cfg(test)]
mod editor_anchor_tests {
    use super::*;

    #[test]
    fn pending_anchor_is_guarded_by_generation_and_can_be_cancelled() {
        let key = "native-anchor-test";
        let body = "中😀e\n## 标题😀";
        let schedule =
            || schedule_anchor_reveal(7, key, "source", 2, "", "h-0-L2", 5, 12, 1, 8, "标题😀");
        assert!(schedule());
        PENDING_ANCHOR.with(|q| {
            let request = q.borrow();
            let request = request.as_ref().unwrap();
            let (a, b) = request.source_range(body).unwrap();
            assert_eq!(&body[a..b], "## 标题😀");
            assert_eq!(request.source_range("中😀e\n## 别处😀"), None);
        });
        assert!(drain_anchor(1, 9, key, body, "source", 1).is_none());
        assert!(!cancel_anchor_reveal());
        assert!(schedule());
        assert!(cancel_anchor_reveal());
        assert!(drain_anchor(1, 8, key, body, "source", 1).is_none());
    }

    #[test]
    fn scroll_index_counts_table_cells_and_nested_list_items() {
        let table = "## 开始😀\r\n\r\n| 甲 | 乙 |\r\n| --- | --- |\r\n| a | b |\r\n\r\n## 最后";
        let list = "# 首页\n\n- Item\n  - 子项\n- Item 2\n\n## 最后";
        assert_eq!(
            anchor_read_block(table, table.find("## 最后").unwrap()),
            Some(5)
        );
        assert_eq!(
            anchor_read_block(list, list.find("## 最后").unwrap()),
            Some(4)
        );
    }
}
