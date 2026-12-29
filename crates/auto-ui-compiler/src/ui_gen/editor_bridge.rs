// Source embedded by editor_ops.rs into a desktop application's native code.
// An operation either acts on the named editor or reports a failure.
use auto_ui_runtime::ui::code_editor as ce;
use serde_json::{json, Value};

pub(super) fn parse_json(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|err| json!({"ok":false,"error":err.to_string()}))
}

pub(super) fn focus(key: &str) -> bool {
    ce::code_editor_with(key, |editor| editor.set_focused(true)).is_some()
}

struct Snapshot {
    text: String,
    rev: u64,
}

impl Snapshot {
    fn capture(key: &str) -> Option<Self> {
        ce::code_editor_with(key, |editor| {
            let rev = editor.revision();
            let text = editor.text();
            (editor.revision() == rev).then_some(Self { text, rev })
        })?
    }

    // The UI emitter measures strings in Unicode scalar values. The editor
    // mutation and range APIs use whole-document UTF-8 byte offsets.
    // Index only the endpoints the caller asked for. A single selection
    // in a large file must not allocate an offset per document character.
    fn byte_offsets(&self, offsets: &mut [usize]) -> Option<()> {
        let mut order: Vec<usize> = (0..offsets.len()).collect();
        order.sort_unstable_by_key(|&idx| offsets[idx]);
        let mut chars = self.text.char_indices();
        let mut pos = 0;
        let mut byte = 0;
        for index in order {
            let wanted = offsets[index];
            if wanted > self.text.len() {
                return None;
            }
            if wanted > pos {
                let (start, c) = chars.nth(wanted - pos - 1)?;
                byte = start + c.len_utf8();
                pos = wanted;
            }
            offsets[index] = byte;
        }
        Some(())
    }

    fn line_start(&self, line: usize) -> Option<usize> {
        if line == 0 {
            return Some(0);
        }
        self.text
            .match_indices('\n')
            .nth(line - 1)
            .map(|(n, _)| n + 1)
    }

    fn at_position(&self, pos: ce::EditorPosition) -> Option<usize> {
        let start = self.line_start(pos.line)?;
        let line = self.text.get(start..)?.split('\n').next()?;
        let col = line.get(..pos.byte)?.chars().count();
        Some(self.text[..start].chars().count() + col)
    }

    fn reveal(&self, key: &str, a: usize, b: usize, take_focus: bool) -> bool {
        let Some(exact) = self.text.get(a..b) else {
            return false;
        };
        if a == b {
            let prefix = &self.text[..a];
            let line = prefix.bytes().filter(|&v| v == b'\n').count();
            let col = prefix
                .rsplit('\n')
                .next()
                .unwrap_or_default()
                .chars()
                .count();
            if ce::code_editor_with(key, |e| e.revision()) != Some(self.rev)
                || !ce::code_editor_set_cursor(key, line, col)
            {
                return false;
            }
        } else {
            let request = json!({"action":"reveal","start_byte":a,"end_byte":b,
                "expected_slice":exact,"expected_revision":self.rev});
            if parse_json(&ce::code_editor_reveal_range(key, &request.to_string()))["ok"] != true {
                return false;
            }
        }
        !take_focus || focus(key)
    }
}

// Keep anchor/head orientation on export. A collapsed selection still has
// a meaningful document position, including after CRLF or a multi-byte glyph.
fn view(key: &str) -> Option<Value> {
    let snap = Snapshot::capture(key)?;
    let (line, col, _) = ce::code_editor_cursor(key)?;
    let start = snap.line_start(line)?;
    let head = snap.text[..start].chars().count() + col;
    let anchor = if let Some(range) = ce::code_editor_selection(key) {
        let left = snap.at_position(range.start)?;
        let right = snap.at_position(range.end)?;
        if head == left {
            right
        } else if head == right {
            left
        } else {
            return None;
        }
    } else {
        head
    };
    let (first, scroll) = ce::code_editor_with(key, |editor| editor.m6_scroll_state())?;
    if ce::code_editor_with(key, |e| e.revision()) != Some(snap.rev) {
        return None;
    }
    Some(
        json!({"anchor":anchor,"head":head,"from":anchor.min(head),"to":anchor.max(head),
                "scrollTop":scroll,"firstVisibleLine":first}),
    )
}

pub(super) fn get_selection(key: &str) -> String {
    view(key).map(|v| v.to_string()).unwrap_or_default()
}

pub(super) fn view_snapshot(key: &str) -> String {
    get_selection(key)
}

fn restore(key: &str, raw: &str, generation: i64) -> Option<()> {
    let profile = parse_json(raw);
    if generation != 0 {
        let state = parse_json(&ce::m5_ops::document_state(key));
        if state["gen"].as_i64() != Some(generation) {
            return None;
        }
    }
    let anchor = usize::try_from(profile["anchor"].as_u64()?).ok()?;
    let head = usize::try_from(profile["head"].as_u64()?).ok()?;
    let scroll = profile["scrollTop"].as_u64()?;
    let snap = Snapshot::capture(key)?;
    let mut offsets = [anchor, head];
    snap.byte_offsets(&mut offsets)?;
    let req = json!({"action":"restore_view","anchor":offsets[0],
                   "head":offsets[1],"scroll_y":scroll,"revision":snap.rev});
    let result = parse_json(&ce::search_ops::execute(key, &req.to_string()));
    (result["status"] == "ok").then_some(())
}
pub(super) fn view_restore(key: &str, raw: &str, generation: i64) -> String {
    let status = if restore(key, raw, generation).is_some() {
        "applied"
    } else {
        "stale"
    };
    json!({"status":status}).to_string()
}

pub(super) fn reveal_range(key: &str, from: i64, to: i64, take_focus: bool) -> bool {
    let Some(doc) = Snapshot::capture(key) else {
        return false;
    };
    let (Ok(a), Ok(b)) = (usize::try_from(from), usize::try_from(to)) else {
        return false;
    };
    let mut offsets = [a, b];
    doc.byte_offsets(&mut offsets).is_some() && doc.reveal(key, offsets[0], offsets[1], take_focus)
}

fn convert(key: &str, ranges: &[Value], replace: bool) -> Option<(u64, Vec<Value>)> {
    let snap = Snapshot::capture(key)?;
    let mut offsets = Vec::with_capacity(ranges.len() * 2);
    for item in ranges {
        let from = usize::try_from(item["from"].as_u64()?).ok()?;
        let to = usize::try_from(item["to"].as_u64()?).ok()?;
        if to < from {
            return None;
        }
        offsets.extend([from, to]);
    }
    snap.byte_offsets(&mut offsets)?;
    let mut converted = Vec::with_capacity(ranges.len());
    for (item, pair) in ranges.iter().zip(offsets.chunks_exact(2)) {
        let mut span = json!({"start":pair[0],"end":pair[1]});
        if replace {
            span["new_text"] = Value::String(item["insert"].as_str()?.to_owned());
        }
        converted.push(span);
    }
    Some((snap.rev, converted))
}

pub(super) fn set_find_highlights(key: &str, raw: &str, active: i64) -> bool {
    let list = parse_json(raw);
    let Some(ranges) = list.as_array() else {
        return false;
    };
    let Some((rev, spans)) = convert(key, ranges, false) else {
        return false;
    };
    let request = json!({"action":"set_ranges","revision":rev,"ranges":spans,
        "active":if active == -1 {Value::Null} else {json!(active)}});
    let result = parse_json(&ce::search_ops::execute(key, &request.to_string()));
    if result["status"] != "ok" {
        return false;
    }
    if ranges.is_empty() {
        ce::code_editor_set_range_highlight(key, None);
    }
    true
}

fn apply(key: &str, ranges: &[Value]) -> bool {
    if ranges.is_empty() {
        return false;
    }
    let Some((rev, edits)) = convert(key, ranges, true) else {
        return false;
    };
    // The M5 engine checks revision, writability and overlaps, and applies
    // the entire set as a single undo step even for reverse-ordered matches.
    let request = json!({"source":"host","revision":rev,"edits":edits});
    let reply = parse_json(&ce::m5_ops::apply_edits(key, &request.to_string()));
    reply["status"] == "ok" && reply["applied"] == ranges.len()
}

pub(super) fn replace_batch(key: &str, raw: &str) -> bool {
    parse_json(raw)
        .as_array()
        .is_some_and(|list| apply(key, list))
}

pub(super) fn replace_range(key: &str, from: i64, to: i64, insert: &str) -> bool {
    apply(key, &[json!({"from":from,"to":to,"insert":insert})])
}
