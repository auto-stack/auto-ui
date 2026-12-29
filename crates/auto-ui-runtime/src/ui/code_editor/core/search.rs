//! PLAN-035 (M6) single-file search, navigation, goto-line, and host-side
//! atomic replacement.
//!
//! Matches are computed on a single `RopeSnapshot` (or window text for paged
//! documents), never round-tripping document bodies or match lists across the
//! AV/A2R string bridge.  Every mutation validates `(doc_id, gen)`,
//! `expected_revision`, readonly/paged/size guards, replacement template
//! syntax, and output capacity before committing inside a single ViEditor
//! undo group.

use std::sync::atomic::Ordering;

use cosmic_text::{Cursor, Edit, FontSystem, Selection};
use regex::{Captures, Regex, RegexBuilder};
use serde_json::{json, Value};

use super::rope::RopeSnapshot;
use super::{ensure_font_system_call, m5, normalize_payload_key, with_font_system, CodeEditorCore, TextDelta, CODE_EDITORS};

/// Document protection threshold (matches M5 / auto-edit `BIG_THRESHOLD`).
pub const PROTECTED_BYTES: usize = 52_428_800;

/// Regex compilation memory cap (bytes).
const REGEX_SIZE_LIMIT: usize = 10 * 1024 * 1024;
const REGEX_DFA_SIZE_LIMIT: usize = 10 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchRange {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchOptions {
    pub query: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub selection_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionScope {
    pub start: usize,
    pub end: usize,
    pub revision: u64,
    pub valid: bool,
}

impl SelectionScope {
    fn contains_match(self, m: MatchRange) -> bool {
        if m.start == m.end {
            // Zero-width: left-inclusive, right-exclusive (PLAN-035 §5.2).
            m.start >= self.start && m.start < self.end
        } else {
            m.start >= self.start && m.end <= self.end
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchSession {
    pub doc_id: i64,
    pub gen: i64,
    pub query_gen: u64,
    pub revision: u64,
    pub options: SearchOptions,
    pub compiled: Option<Regex>,
    pub error: Option<String>,
    pub matches: Vec<MatchRange>,
    pub active_index: Option<usize>,
    pub anchor: usize,
    pub scope: Option<SelectionScope>,
    pub scope_coverage: &'static str, // "full" | "window" | "selection"
    pub window_base: usize,
    pub doc_bytes: usize,
}

impl SearchSession {
    pub fn is_valid_for(&self, revision: u64) -> bool {
        self.revision == revision && self.error.is_none()
    }
}

/// Snapshot of visible highlights returned to `core::render`.
#[derive(Debug, Clone)]
pub(crate) struct RenderHighlights {
    pub matches: Vec<MatchRange>,
    pub active_index: Option<usize>,
    pub window_base: usize,
}

// ---------------------------------------------------------------------------
// Pattern compilation & replacement template validation
// ---------------------------------------------------------------------------

fn compile_pattern(opts: &SearchOptions) -> Result<Option<Regex>, String> {
    if opts.query.is_empty() {
        return Ok(None);
    }
    let mut pattern = if opts.regex {
        opts.query.clone()
    } else {
        regex::escape(&opts.query)
    };
    if opts.whole_word {
        // Non-capturing group preserves numbered capture indices.
        pattern = format!(r"\b(?:{pattern})\b");
    }
    RegexBuilder::new(&pattern)
        .case_insensitive(!opts.case_sensitive)
        .multi_line(true)
        .crlf(true)
        .size_limit(REGEX_SIZE_LIMIT)
        .dfa_size_limit(REGEX_DFA_SIZE_LIMIT)
        .build()
        .map(Some)
        .map_err(|e| e.to_string())
}

#[derive(Debug, Clone)]
enum ReplPart {
    Literal(String),
    Group(usize),
}

/// Parse a replacement template up front so missing groups or malformed
/// `${...}` fail before any mutation.
fn parse_replacement(template: &str, regex: Option<&Regex>, is_regex: bool) -> Result<Vec<ReplPart>, String> {
    if !is_regex {
        return Ok(vec![ReplPart::Literal(template.to_owned())]);
    }
    let Some(re) = regex else {
        return Err("no compiled regex".to_owned());
    };
    let cap_len = re.captures_len();
    let resolve_name = |name: &str| -> Result<usize, String> {
        for (idx, opt_name) in re.capture_names().enumerate() {
            if opt_name == Some(name) {
                return Ok(idx);
            }
        }
        Err(format!("unknown capture group '{name}'"))
    };

    let bytes = template.as_bytes();
    let mut i = 0;
    let mut lit = String::new();
    let mut parts = Vec::new();
    while i < bytes.len() {
        if bytes[i] != b'$' {
            let ch = template[i..].chars().next().unwrap();
            lit.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if i + 1 >= bytes.len() {
            lit.push('$');
            i += 1;
            continue;
        }
        let next = bytes[i + 1];
        if next == b'$' {
            lit.push('$');
            i += 2;
            continue;
        }
        if next == b'{' {
            let Some(close_rel) = template[i + 2..].find('}') else {
                return Err("unclosed '${' in replacement template".to_owned());
            };
            let name = &template[i + 2..i + 2 + close_rel];
            if name.is_empty() {
                return Err("empty '${}' in replacement template".to_owned());
            }
            let idx = if name.bytes().all(|b| b.is_ascii_digit()) {
                let n = name
                    .parse::<usize>()
                    .map_err(|_| format!("invalid capture group index '{name}'"))?;
                if n >= cap_len {
                    return Err(format!("capture group ${n} does not exist"));
                }
                n
            } else if name
                .bytes()
                .enumerate()
                .all(|(k, b)| b == b'_' || b.is_ascii_alphabetic() || (k > 0 && b.is_ascii_digit()))
            {
                resolve_name(name)?
            } else {
                return Err(format!("invalid capture group name '${{{name}}}'"));
            };
            if !lit.is_empty() {
                parts.push(ReplPart::Literal(std::mem::take(&mut lit)));
            }
            parts.push(ReplPart::Group(idx));
            i += 2 + close_rel + 1;
            continue;
        }
        if next.is_ascii_digit() {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            let num_str = &template[start..end];
            let n = num_str
                .parse::<usize>()
                .map_err(|_| format!("invalid capture group index '{num_str}'"))?;
            if n >= cap_len {
                return Err(format!("capture group ${n} does not exist"));
            }
            if !lit.is_empty() {
                parts.push(ReplPart::Literal(std::mem::take(&mut lit)));
            }
            parts.push(ReplPart::Group(n));
            i = end;
            continue;
        }
        if next == b'_' || next.is_ascii_alphabetic() {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && (bytes[end] == b'_' || bytes[end].is_ascii_alphanumeric()) {
                end += 1;
            }
            let name = &template[start..end];
            let idx = resolve_name(name)?;
            if !lit.is_empty() {
                parts.push(ReplPart::Literal(std::mem::take(&mut lit)));
            }
            parts.push(ReplPart::Group(idx));
            i = end;
            continue;
        }
        // Literal '$' followed by punctuation/space.
        lit.push('$');
        i += 1;
    }
    if !lit.is_empty() {
        parts.push(ReplPart::Literal(lit));
    }
    Ok(parts)
}

fn expand_replacement(parts: &[ReplPart], caps: Option<&Captures<'_>>) -> String {
    let mut out = String::new();
    for part in parts {
        match part {
            ReplPart::Literal(s) => out.push_str(s),
            ReplPart::Group(idx) => {
                if let Some(m) = caps.and_then(|c| c.get(*idx)) {
                    out.push_str(m.as_str());
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Line index & cursor conversion
// ---------------------------------------------------------------------------

struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    fn build(text: &str) -> Self {
        let mut starts = vec![0usize];
        for (i, &b) in text.as_bytes().iter().enumerate() {
            if b == b'\n' {
                starts.push(i + 1);
            }
        }
        Self { starts }
    }

    fn line_start(&self, line: usize) -> usize {
        self.starts.get(line).copied().unwrap_or(0)
    }

    fn line_end(&self, text: &str, line: usize) -> usize {
        self.starts
            .get(line + 1)
            .map(|s| s.saturating_sub(1))
            .unwrap_or(text.len())
    }

    /// Line text excluding trailing `\r\n` / `\n` / `\r`.
    fn line_content<'a>(&self, text: &'a str, line: usize) -> &'a str {
        let s = self.line_start(line).min(text.len());
        let e = self.line_end(text, line).min(text.len());
        if s >= e {
            return "";
        }
        text[s..e].trim_end_matches('\r')
    }

    /// Convert a byte offset in `text` to `(line, byte_col)` clamped to a
    /// char boundary before any trailing `\r`/`\n`.
    fn byte_to_line_col(&self, text: &str, byte: usize) -> (usize, usize) {
        let clamped = floor_char_boundary(text, byte.min(text.len()));
        let line = self
            .starts
            .partition_point(|&s| s <= clamped)
            .saturating_sub(1);
        let start = self.starts[line];
        let content = self.line_content(text, line);
        let col = (clamped - start).min(content.len());
        (line, floor_char_boundary(content, col))
    }

    fn cursor_to_byte(&self, text: &str, line: usize, byte_col: usize) -> usize {
        if line >= self.starts.len() {
            return text.len();
        }
        let content = self.line_content(text, line);
        let start = self.starts[line];
        let col = floor_char_boundary(content, byte_col.min(content.len()));
        (start + col).min(text.len())
    }
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn clamp_buf_cursor(b: &cosmic_text::Buffer, line: usize, col_bytes: usize) -> Cursor {
    if b.lines.is_empty() {
        return Cursor::new(0, 0);
    }
    if line >= b.lines.len() {
        let last = b.lines.len() - 1;
        return Cursor::new(last, b.lines[last].text().len());
    }
    let ltxt = b.lines[line].text();
    Cursor::new(line, floor_char_boundary(ltxt, col_bytes.min(ltxt.len())))
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    s[idx..]
        .chars()
        .next()
        .map(|c| idx + c.len_utf8())
        .unwrap_or(s.len())
}

fn strip_cr_for_buffer(text: &str) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.to_owned()
    }
}

// ---------------------------------------------------------------------------
// Matching helpers
// ---------------------------------------------------------------------------

fn compute_matches(
    text: &str,
    regex: &Regex,
    scope: Option<SelectionScope>,
    selection_only: bool,
) -> Vec<MatchRange> {
    let mut out = Vec::new();
    for m in regex.find_iter(text) {
        let range = MatchRange {
            start: m.start(),
            end: m.end(),
        };
        if selection_only {
            let Some(sc) = scope else { continue };
            if !sc.valid || !sc.contains_match(range) {
                continue;
            }
        }
        out.push(range);
    }
    out
}

fn pick_from_anchor(matches: &[MatchRange], anchor: usize) -> (Option<usize>, bool) {
    if matches.is_empty() {
        return (None, false);
    }
    for (i, m) in matches.iter().enumerate() {
        // First match covering anchor or starting at-or-after anchor.
        if m.end > anchor || (m.start == m.end && m.start >= anchor) || m.start >= anchor {
            return (Some(i), false);
        }
    }
    (Some(0), true)
}

fn pick_next(matches: &[MatchRange], active: Option<usize>, cursor_byte: usize) -> (Option<usize>, bool) {
    if matches.is_empty() {
        return (None, false);
    }
    if matches.len() == 1 {
        let wrapped = active == Some(0) || matches[0].start < cursor_byte;
        return (Some(0), wrapped);
    }
    if let Some(idx) = active {
        if idx + 1 < matches.len() {
            return (Some(idx + 1), false);
        }
        return (Some(0), true);
    }
    for (i, m) in matches.iter().enumerate() {
        if m.start >= cursor_byte {
            return (Some(i), false);
        }
    }
    (Some(0), true)
}

fn pick_prev(matches: &[MatchRange], active: Option<usize>, cursor_byte: usize) -> (Option<usize>, bool) {
    if matches.is_empty() {
        return (None, false);
    }
    if matches.len() == 1 {
        let wrapped = active == Some(0) || matches[0].start > cursor_byte;
        return (Some(0), wrapped);
    }
    if let Some(idx) = active {
        if idx > 0 {
            return (Some(idx - 1), false);
        }
        return (Some(matches.len() - 1), true);
    }
    for (i, m) in matches.iter().enumerate().rev() {
        if m.end <= cursor_byte && (m.start < cursor_byte || m.start == m.end) {
            return (Some(i), false);
        }
    }
    (Some(matches.len() - 1), true)
}

fn select_match_in_editor(
    core: &CodeEditorCore,
    text: &str,
    line_index: &LineIndex,
    m: MatchRange,
    is_paged: bool,
    window_base: usize,
    base_line: usize,
    font_system: &mut FontSystem,
) {
    let _ = font_system;
    let doc_text_start = if is_paged { window_base + m.start } else { m.start };
    let doc_text_end = if is_paged { window_base + m.end } else { m.end };
    let (start_doc_line, start_col) = line_index.byte_to_line_col(text, m.start);
    let (end_doc_line, end_col) = line_index.byte_to_line_col(text, m.end);

    let (win_base_line, s_cursor, e_cursor) = if is_paged {
        let (cur_base, win_lines) = {
            let paged = core.paged.lock().unwrap();
            let b = paged.as_ref().map_or(0, |st| st.base_line);
            let wl = core.editor_lock().with_buffer(|buf| buf.lines.len());
            (b, wl)
        };
        let target_doc_line = base_line + start_doc_line;
        if target_doc_line < cur_base || target_doc_line >= cur_base + win_lines {
            let new_base = with_font_system(|fs| core.rewindow_to_line(target_doc_line, fs));
            let editor = core.editor_lock();
            let (sc, ec) = editor.with_buffer(|b| {
                (
                    clamp_buf_cursor(b, (base_line + start_doc_line).saturating_sub(new_base), start_col),
                    clamp_buf_cursor(b, (base_line + end_doc_line).saturating_sub(new_base), end_col),
                )
            });
            drop(editor);
            (new_base, sc, ec)
        } else {
            let editor = core.editor_lock();
            let (sc, ec) = editor.with_buffer(|b| {
                (
                    clamp_buf_cursor(b, (base_line + start_doc_line).saturating_sub(cur_base), start_col),
                    clamp_buf_cursor(b, (base_line + end_doc_line).saturating_sub(cur_base), end_col),
                )
            });
            drop(editor);
            (cur_base, sc, ec)
        }
    } else {
        let editor = core.editor_lock();
        let (sc, ec) = editor.with_buffer(|b| {
            (
                clamp_buf_cursor(b, start_doc_line, start_col),
                clamp_buf_cursor(b, end_doc_line, end_col),
            )
        });
        drop(editor);
        (0, sc, ec)
    };
    let _ = (doc_text_start, doc_text_end, win_base_line);

    {
        let mut editor = core.editor_lock();
        if m.start == m.end {
            editor.set_selection(Selection::None);
            editor.set_cursor(s_cursor);
        } else {
            editor.set_cursor(e_cursor);
            editor.set_selection(Selection::Normal(s_cursor));
        }
    }

    // Expand folded regions containing either end of the match.
    core.unfold_line(s_cursor.line);
    if e_cursor.line != s_cursor.line {
        core.unfold_line(e_cursor.line);
    }

    let line_h = core.config_line_height();
    let target_line = s_cursor.line;
    {
        let mut editor = core.editor_lock();
        editor.with_buffer_mut(|b| {
            let mut scroll = b.scroll();
            let target = target_line.saturating_sub(2);
            if target < scroll.line || target_line >= scroll.line + 20 {
                scroll.line = target;
                b.set_scroll(scroll);
            }
            b.set_redraw(true);
        });
    }
    if let Some(y) = core.caret_offset_y() {
        core.request_caret_follow((y - 2.0 * line_h).max(0.0));
    }
}

fn current_selection_bytes(core: &CodeEditorCore, text: &str, line_index: &LineIndex, base_line: usize) -> (usize, Option<(usize, usize)>) {
    let editor = core.editor_lock();
    let cur = editor.cursor();
    let sel = editor.selection_bounds();
    drop(editor);
    let cur_byte = line_index.cursor_to_byte(text, base_line + cur.line, cur.index);
    let sel_bytes = sel.and_then(|(s, e)| {
        let sb = line_index.cursor_to_byte(text, base_line + s.line, s.index);
        let eb = line_index.cursor_to_byte(text, base_line + e.line, e.index);
        if sb == eb {
            None
        } else if sb < eb {
            Some((sb, eb))
        } else {
            Some((eb, sb))
        }
    });
    (cur_byte, sel_bytes)
}

fn snapshot_text(core: &CodeEditorCore) -> (String, usize, usize, usize, bool) {
    let is_paged = core.is_paged();
    if is_paged {
        let snap = core.doc_snapshot();
        let doc_bytes = snap.len_bytes();
        let (window_base, base_line) = {
            let paged = core.paged.lock().unwrap();
            paged
                .as_ref()
                .map_or((0, 0), |st| (st.window_base, st.base_line))
        };
        let win_text = core.buffer_text();
        (win_text, window_base, base_line, doc_bytes, true)
    } else {
        let snap: RopeSnapshot = core.doc_snapshot();
        let doc_bytes = snap.len_bytes();
        let text = snap.to_string();
        (text, 0, 0, doc_bytes, false)
    }
}

fn apply_span_edit(
    core: &CodeEditorCore,
    text: &str,
    line_index: &LineIndex,
    first_start: usize,
    last_end: usize,
    spliced: &str,
    font_system: &mut FontSystem,
) {
    let (sl, sc) = line_index.byte_to_line_col(text, first_start);
    let (el, ec) = line_index.byte_to_line_col(text, last_end);
    let buf_insert = strip_cr_for_buffer(spliced);

    {
        let mut editor = core.editor_lock();
        let start_cursor = editor.with_buffer(|b| clamp_buf_cursor(b, sl, sc));
        let end_cursor = editor.with_buffer(|b| clamp_buf_cursor(b, el, ec));
        // Close any pending Vi insert group so this command is its own single undo step.
        let _ = editor.finish_change();
        editor.set_selection(Selection::None);
        editor.start_change();
        if first_start < last_end {
            editor.delete_range(start_cursor, end_cursor);
        }
        editor.set_cursor(start_cursor);
        if !buf_insert.is_empty() {
            editor.insert_string(&buf_insert, None);
        }
        let _ = editor.finish_change();
        editor.with_buffer_mut(|b| {
            b.shape_until_scroll(font_system, false);
            b.set_redraw(true);
        });
    }

    // Update the authoritative Rope directly (preserves exact CRLF bytes in doc).
    core.doc
        .lock()
        .unwrap()
        .replace_bytes(first_start, last_end, spliced);
    core.revision.fetch_add(1, Ordering::Relaxed);
    core.push_delta(TextDelta {
        start: first_start,
        end: last_end,
        replacement: spliced.to_owned(),
    });
    core.ape_diagnostics.lock().unwrap().clear();
    // Do NOT call `core.mark_external_dirty()` here: `code_editor_search`
    // returns structured edit status to the caller (matching `m5::apply_edits`),
    // so deferring a widget `external_dirty` `on_change` would duplicate
    // `SrcChanged`/`ApeDocDidChange` and race with an immediate save.
}

// ---------------------------------------------------------------------------
// JSON envelope helpers
// ---------------------------------------------------------------------------

fn json_i64(v: Option<&Value>) -> Option<i64> {
    match v {
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn json_u64(v: Option<&Value>) -> Option<u64> {
    match v {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn json_str<'a>(v: &'a Value, name: &str) -> Option<&'a str> {
    v.get(name).and_then(|x| x.as_str())
}

fn json_bool(v: &Value, name: &str, default: bool) -> bool {
    v.get(name).and_then(|x| x.as_bool()).unwrap_or(default)
}

fn json_req_id(v: &Value) -> String {
    match v.get("request_id") {
        Some(Value::String(s)) => s.clone(),
        Some(x) if !x.is_null() => x.to_string(),
        _ => String::new(),
    }
}

fn base_reply(status: &str, code: &str, message: &str, req_id: &str, doc_id: i64, gen: i64, query_gen: u64, revision: u64) -> Value {
    json!({
        "v": 1,
        "status": status,
        "code": code,
        "message": message,
        "request_id": req_id,
        "doc_id": doc_id,
        "gen": gen,
        "query_gen": query_gen,
        "revision": revision,
        "count": 0u64,
        "index": 0u64,
        "wrapped": false,
        "match_start": 0u64,
        "match_end": 0u64,
        "cursor_line": 0u64,
        "cursor_col": 0u64,
        "sel_len": 0u64,
        "replaced": 0u64,
        "selection_scope_active": false,
        "selection_scope_valid": false,
        "scope_coverage": "full",
    })
}

fn parse_goto_target(target: &str) -> Result<(i64, Option<i64>), (&'static str, &'static str)> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err(("invalid_line", "请输入行号或 行:列"));
    }
    let (line_s, col_s) = match trimmed.split_once(':') {
        Some((l, c)) => {
            if c.contains(':') {
                return Err(("invalid_format", "格式错误：请输入 行 或 行:列"));
            }
            (l.trim(), Some(c.trim()))
        }
        None => (trimmed, None),
    };
    if line_s.is_empty() || !line_s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(("invalid_line", "格式错误：行号必须是正整数"));
    }
    let line_1 = line_s
        .parse::<i64>()
        .map_err(|_| ("invalid_line", "行号超出范围"))?;
    let col_1 = match col_s {
        None => None,
        Some(cs) => {
            if cs.is_empty() || !cs.bytes().all(|b| b.is_ascii_digit()) {
                return Err(("invalid_col", "格式错误：列号必须是正整数"));
            }
            Some(
                cs.parse::<i64>()
                    .map_err(|_| ("invalid_col", "列号超出范围"))?,
            )
        }
    };
    Ok((line_1, col_1))
}

fn fill_cursor_and_stats(
    obj: &mut Value,
    core: &CodeEditorCore,
    text: &str,
    line_index: &LineIndex,
    base_line: usize,
    doc_bytes: usize,
    count: usize,
    active: Option<usize>,
    wrapped: bool,
    matches: &[MatchRange],
    scope: Option<SelectionScope>,
    selection_only: bool,
    scope_coverage: &str,
) {
    let (line_0, char_col_0, sel_len) = core.cursor_info();
    let _ = (text, line_index, base_line);
    obj["count"] = json!(count as u64);
    obj["index"] = json!(active.map(|i| i + 1).unwrap_or(0) as u64);
    obj["wrapped"] = json!(wrapped);
    if let Some(m) = active.and_then(|i| matches.get(i)) {
        obj["match_start"] = json!(m.start as u64);
        obj["match_end"] = json!(m.end as u64);
    } else {
        obj["match_start"] = json!(0u64);
        obj["match_end"] = json!(0u64);
    }
    obj["cursor_line"] = json!((line_0 + 1) as u64);
    obj["cursor_col"] = json!((char_col_0 + 1) as u64);
    obj["sel_len"] = json!(sel_len as u64);
    obj["selection_scope_active"] = json!(selection_only);
    obj["selection_scope_valid"] = json!(scope.is_some_and(|s| s.valid && s.start < s.end));
    obj["scope_coverage"] = json!(scope_coverage);
    obj["doc_bytes"] = json!(doc_bytes as u64);
}

fn check_identity(key: &str, req_doc_id: Option<i64>, req_gen: Option<i64>) -> Result<(i64, i64), (&'static str, &'static str)> {
    let normalized = normalize_payload_key(key);
    if let Some((doc_id, gen, loaded)) = m5::meta_identity(&normalized) {
        if let Some(rd) = req_doc_id {
            if rd != doc_id {
                return Err(("stale_document", "document identity mismatch"));
            }
        }
        if let Some(rg) = req_gen {
            if rg != gen {
                return Err(("stale_document", "document generation mismatch"));
            }
        }
        if !loaded {
            return Err(("not_ready", "document is not ready"));
        }
        Ok((doc_id, gen))
    } else {
        Ok((req_doc_id.unwrap_or(0), req_gen.unwrap_or(0)))
    }
}

fn opts_from_request(req: &Value) -> SearchOptions {
    SearchOptions {
        query: json_str(req, "query").unwrap_or("").to_owned(),
        case_sensitive: json_bool(req, "case_sensitive", false),
        whole_word: json_bool(req, "whole_word", false),
        regex: json_bool(req, "regex", false),
        selection_only: json_bool(req, "selection_only", false),
    }
}

fn refresh_session_matches(
    session: &mut SearchSession,
    text: &str,
    revision: u64,
    doc_bytes: usize,
    is_paged: bool,
    window_base: usize,
) {
    session.revision = revision;
    session.doc_bytes = doc_bytes;
    session.window_base = window_base;
    if let Some(sc) = session.scope.as_mut() {
        if sc.revision != revision {
            sc.valid = false;
        }
    }
    session.scope_coverage = if is_paged {
        "window"
    } else if session.options.selection_only {
        "selection"
    } else {
        "full"
    };
    if let Some(re) = session.compiled.as_ref() {
        session.matches = compute_matches(text, re, session.scope, session.options.selection_only);
    } else {
        session.matches.clear();
        session.active_index = None;
    }
}

// ---------------------------------------------------------------------------
// Public entry point (`code_editor_search`)
// ---------------------------------------------------------------------------

pub fn execute(key: &str, request_json: &str) -> String {
    let req: Value = match serde_json::from_str(request_json) {
        Ok(v) => v,
        Err(e) => {
            return base_reply("rejected", "invalid_request", &format!("bad JSON: {e}"), "", 0, 0, 0, 0)
                .to_string();
        }
    };
    let req_id = json_req_id(&req);
    let action = json_str(&req, "action").unwrap_or("");
    let query_gen = json_u64(req.get("query_gen")).unwrap_or(0);
    let req_doc_id = json_i64(req.get("doc_id"));
    let req_gen = json_i64(req.get("gen"));

    let normalized = normalize_payload_key(key);
    let Some(core) = CODE_EDITORS.lock().unwrap().get(&normalized).cloned() else {
        return base_reply("rejected", "unknown_key", "editor is not registered", &req_id, req_doc_id.unwrap_or(0), req_gen.unwrap_or(0), query_gen, 0).to_string();
    };

    let (doc_id, gen) = match check_identity(key, req_doc_id, req_gen) {
        Ok(pair) => pair,
        Err((code, msg)) => {
            return base_reply("rejected", code, msg, &req_id, req_doc_id.unwrap_or(0), req_gen.unwrap_or(0), query_gen, core.revision()).to_string();
        }
    };

    ensure_font_system_call();
    let rev = core.revision();

    match action {
        "restore_view" => {
            // Restore the direction of a selection as well as its extent.
            // A reveal would move the caret to the right endpoint and
            // recenter the viewport, losing both pieces of information.
            let reject = || base_reply("rejected", "stale_view", "invalid saved editor view",
                &req_id, doc_id, gen, query_gen, rev).to_string();
            if core.is_paged() || req.get("revision").and_then(Value::as_u64) != Some(rev) {
                return reject();
            }
            let text = core.text();
            let index = LineIndex::build(&text);
            let point = |name: &str| {
                let offset = usize::try_from(req.get(name)?.as_u64()?).ok()?;
                let (line, column) = index.byte_to_line_col(&text, offset);
                (index.cursor_to_byte(&text, line, column) == offset)
                    .then(|| Cursor::new(line, column))
            };
            let (Some(anchor), Some(head), Some(y)) =
                (point("anchor"), point("head"), req.get("scroll_y").and_then(Value::as_u64))
            else { return reject() };
            {
                let mut editor = core.editor_lock();
                if core.revision() != rev {
                    return reject();
                }
                editor.set_cursor(head);
                editor.set_selection(if anchor == head { Selection::None } else { Selection::Normal(anchor) });
                editor.with_buffer_mut(|b| b.set_redraw(true));
            }
            with_font_system(|fs| core.sync_external_scroll(fs, y as f32));
            core.request_caret_follow(y as f32);
            core.mark_external_cursor();
            base_reply("ok", "", "", &req_id, doc_id, gen, query_gen, rev).to_string()
        }
        "set_ranges" => {
            // A caller may own a search (including its selection scope and
            // case folding). Accept its exact ranges without selecting text
            // or rerunning a different search. Offsets are UTF-8 bytes.
            let reject = |reason: &str| {
                base_reply("rejected", reason, "invalid external highlights", &req_id,
                    doc_id, gen, query_gen, rev).to_string()
            };
            if core.is_paged() || req.get("revision").and_then(Value::as_u64) != Some(rev) {
                return reject("stale_or_paged");
            }
            let Some(items) = req.get("ranges").and_then(Value::as_array) else {
                return reject("invalid_ranges");
            };
            let active_index = match req.get("active") {
                None | Some(Value::Null) => None,
                Some(index) => match index.as_u64().and_then(|n| usize::try_from(n).ok()) {
                    Some(n) if n < items.len() => Some(n),
                    _ => return reject("invalid_active_index"),
                },
            };
            let text = core.text();
            let mut matches = Vec::with_capacity(items.len());
            let mut previous_end = 0;
            for item in items {
                let offset = |k: &str| item.get(k)?.as_u64().and_then(|n| usize::try_from(n).ok());
                let (Some(start), Some(end)) = (offset("start"), offset("end")) else {
                    return reject("invalid_range");
                };
                if start < previous_end || start >= end || text.get(start..end).is_none() {
                    return reject("invalid_range");
                }
                matches.push(MatchRange { start, end });
                previous_end = end;
            }
            let mut slot = core.search_session.lock().unwrap();
            if core.revision() != rev {
                return reject("stale_revision");
            }
            *slot = (!matches.is_empty()).then_some(SearchSession {
                doc_id, gen, query_gen, revision: rev, options: SearchOptions::default(),
                compiled: None, error: None, matches, active_index, anchor: 0,
                scope: None, scope_coverage: "full", window_base: 0, doc_bytes: text.len(),
            });
            let mut result = base_reply("ok", "", "", &req_id, doc_id, gen, query_gen, rev);
            result["count"] = json!(items.len());
            result.to_string()
        }
        "clear" => {
            core.clear_search_session();
            let (text, _wb, base_line, doc_bytes, is_paged) = snapshot_text(&core);
            let li = LineIndex::build(&text);
            let mut obj = base_reply("ok", "", "", &req_id, doc_id, gen, query_gen, rev);
            fill_cursor_and_stats(
                &mut obj, &core, &text, &li, base_line, doc_bytes,
                0, None, false, &[], None, false, if is_paged { "window" } else { "full" },
            );
            obj.to_string()
        }
        "status" => {
            let (text, _wb, base_line, doc_bytes, is_paged) = snapshot_text(&core);
            let li = LineIndex::build(&text);
            let guard = core.search_session.lock().unwrap();
            let (count, active, matches, scope, sel_only, coverage, err) = match guard.as_ref() {
                Some(s) => (
                    s.matches.len(),
                    s.active_index,
                    s.matches.clone(),
                    s.scope,
                    s.options.selection_only,
                    s.scope_coverage,
                    s.error.clone(),
                ),
                None => (0, None, Vec::new(), None, false, if is_paged { "window" } else { "full" }, None),
            };
            drop(guard);
            let mut obj = if let Some(msg) = err {
                base_reply("rejected", "invalid_regex", &msg, &req_id, doc_id, gen, query_gen, rev)
            } else {
                base_reply("ok", "", "", &req_id, doc_id, gen, query_gen, rev)
            };
            fill_cursor_and_stats(&mut obj, &core, &text, &li, base_line, doc_bytes, count, active, false, &matches, scope, sel_only, coverage);
            obj.to_string()
        }
        "open" => {
            let (text, wb, base_line, doc_bytes, is_paged) = snapshot_text(&core);
            let li = LineIndex::build(&text);
            let (cur_byte, sel_bytes) = current_selection_bytes(&core, &text, &li, 0);
            let anchor = sel_bytes.map(|(s, _)| s).unwrap_or(cur_byte);
            let scope = sel_bytes.map(|(start, end)| SelectionScope {
                start,
                end,
                revision: rev,
                valid: true,
            });
            let opts = opts_from_request(&req);
            let reanchor = json_bool(&req, "reanchor_selection", false);
            let _ = reanchor;

            let mut guard = core.search_session.lock().unwrap();
            let (compiled, error) = match compile_pattern(&opts) {
                Ok(re) => (re, None),
                Err(msg) => (None, Some(msg)),
            };
            let coverage = if is_paged { "window" } else if opts.selection_only { "selection" } else { "full" };
            let mut session = SearchSession {
                doc_id,
                gen,
                query_gen,
                revision: rev,
                options: opts,
                compiled,
                error: error.clone(),
                matches: Vec::new(),
                active_index: None,
                anchor,
                scope,
                scope_coverage: coverage,
                window_base: wb,
                doc_bytes,
            };
            if session.options.selection_only && session.scope.is_none() {
                session.matches.clear();
                let mut obj = base_reply("rejected", "empty_scope", "no selection to limit search", &req_id, doc_id, gen, query_gen, rev);
                fill_cursor_and_stats(&mut obj, &core, &text, &li, base_line, doc_bytes, 0, None, false, &[], session.scope, true, coverage);
                *guard = Some(session);
                return obj.to_string();
            }
            let wrapped = if let Some(re) = session.compiled.as_ref() {
                session.matches = compute_matches(&text, re, session.scope, session.options.selection_only);
                let (idx, w) = pick_from_anchor(&session.matches, session.anchor);
                session.active_index = idx;
                w
            } else {
                false
            };
            let active_match = session.active_index.and_then(|i| session.matches.get(i).copied());
            let count = session.matches.len();
            let active = session.active_index;
            let matches_copy = session.matches.clone();
            let scope_copy = session.scope;
            let sel_only = session.options.selection_only;
            let cov = session.scope_coverage;
            *guard = Some(session);
            drop(guard);

            if let Some(m) = active_match {
                with_font_system(|fs| {
                    select_match_in_editor(&core, &text, &li, m, is_paged, wb, base_line, fs);
                });
            }
            let mut obj = if let Some(msg) = error {
                base_reply("rejected", "invalid_regex", &msg, &req_id, doc_id, gen, query_gen, rev)
            } else {
                base_reply("ok", "", "", &req_id, doc_id, gen, query_gen, rev)
            };
            fill_cursor_and_stats(&mut obj, &core, &text, &li, base_line, doc_bytes, count, active, wrapped, &matches_copy, scope_copy, sel_only, cov);
            obj.to_string()
        }
        "query" => {
            let (text, wb, base_line, doc_bytes, is_paged) = snapshot_text(&core);
            let li = LineIndex::build(&text);
            let (cur_byte, sel_bytes) = current_selection_bytes(&core, &text, &li, 0);
            let opts = opts_from_request(&req);
            let reanchor = json_bool(&req, "reanchor_selection", false);

            let (compiled, error) = match compile_pattern(&opts) {
                Ok(re) => (re, None),
                Err(msg) => (None, Some(msg)),
            };

            let mut guard = core.search_session.lock().unwrap();
            let same_doc = guard.as_ref().is_some_and(|s| s.doc_id == doc_id && s.gen == gen);
            let (anchor, mut scope) = if same_doc && !reanchor {
                let prev = guard.as_ref().unwrap();
                (prev.anchor, prev.scope)
            } else {
                let a = sel_bytes.map(|(s, _)| s).unwrap_or(cur_byte);
                let sc = sel_bytes.map(|(start, end)| SelectionScope {
                    start,
                    end,
                    revision: rev,
                    valid: true,
                });
                (a, sc)
            };
            if let Some(sc) = scope.as_mut() {
                if sc.revision != rev {
                    sc.valid = false;
                }
            }

            if opts.selection_only {
                let scope_err = match scope {
                    None => Some(("empty_scope", "no selection to limit search")),
                    Some(sc) if sc.start >= sc.end => Some(("empty_scope", "empty selection")),
                    Some(sc) if !sc.valid => Some(("stale_scope", "selection scope invalidated by edits; please reselect")),
                    _ => None,
                };
                if let Some((code, msg)) = scope_err {
                    let coverage = if is_paged { "window" } else { "selection" };
                    *guard = Some(SearchSession {
                        doc_id, gen, query_gen, revision: rev, options: opts,
                        compiled, error: Some(msg.to_owned()), matches: Vec::new(), active_index: None,
                        anchor, scope, scope_coverage: coverage, window_base: wb, doc_bytes,
                    });
                    drop(guard);
                    let mut obj = base_reply("rejected", code, msg, &req_id, doc_id, gen, query_gen, rev);
                    fill_cursor_and_stats(&mut obj, &core, &text, &li, base_line, doc_bytes, 0, None, false, &[], scope, true, coverage);
                    return obj.to_string();
                }
            }

            let coverage = if is_paged { "window" } else if opts.selection_only { "selection" } else { "full" };
            let mut session = SearchSession {
                doc_id, gen, query_gen, revision: rev, options: opts,
                compiled, error: error.clone(), matches: Vec::new(), active_index: None,
                anchor, scope, scope_coverage: coverage, window_base: wb, doc_bytes,
            };
            let wrapped = if let Some(re) = session.compiled.as_ref() {
                session.matches = compute_matches(&text, re, session.scope, session.options.selection_only);
                let (idx, w) = pick_from_anchor(&session.matches, session.anchor);
                session.active_index = idx;
                w
            } else {
                false
            };
            let active_match = session.active_index.and_then(|i| session.matches.get(i).copied());
            let count = session.matches.len();
            let active = session.active_index;
            let matches_copy = session.matches.clone();
            let scope_copy = session.scope;
            let sel_only = session.options.selection_only;
            *guard = Some(session);
            drop(guard);

            if let Some(m) = active_match {
                with_font_system(|fs| {
                    select_match_in_editor(&core, &text, &li, m, is_paged, wb, base_line, fs);
                });
            }
            let mut obj = if let Some(msg) = error {
                base_reply("rejected", "invalid_regex", &msg, &req_id, doc_id, gen, query_gen, rev)
            } else {
                base_reply("ok", "", "", &req_id, doc_id, gen, query_gen, rev)
            };
            fill_cursor_and_stats(&mut obj, &core, &text, &li, base_line, doc_bytes, count, active, wrapped, &matches_copy, scope_copy, sel_only, coverage);
            obj.to_string()
        }
        "navigate" => {
            let dir = json_str(&req, "direction").unwrap_or("next");
            let backward = dir == "prev" || dir == "backward";
            let (text, wb, base_line, doc_bytes, is_paged) = snapshot_text(&core);
            let li = LineIndex::build(&text);
            let (cur_byte, sel_bytes) = current_selection_bytes(&core, &text, &li, 0);

            let mut guard = core.search_session.lock().unwrap();
            let needs_rebuild = guard.as_ref().is_none_or(|s| s.doc_id != doc_id || s.gen != gen);
            if needs_rebuild && req.get("query").is_some() {
                let opts = opts_from_request(&req);
                let (compiled, error) = match compile_pattern(&opts) {
                    Ok(re) => (re, None),
                    Err(msg) => (None, Some(msg)),
                };
                *guard = Some(SearchSession {
                    doc_id, gen, query_gen, revision: rev, options: opts,
                    compiled, error, matches: Vec::new(), active_index: None,
                    anchor: cur_byte, scope: None,
                    scope_coverage: if is_paged { "window" } else { "full" },
                    window_base: wb, doc_bytes,
                });
            }
            let Some(session) = guard.as_mut() else {
                return base_reply("rejected", "no_query", "no active search query", &req_id, doc_id, gen, query_gen, rev).to_string();
            };
            if session.revision != rev {
                refresh_session_matches(session, &text, rev, doc_bytes, is_paged, wb);
            } else if session.matches.is_empty() && session.compiled.is_some() {
                refresh_session_matches(session, &text, rev, doc_bytes, is_paged, wb);
            }
            if let Some(msg) = session.error.clone() {
                let cov = session.scope_coverage;
                let sel_only = session.options.selection_only;
                let sc = session.scope;
                drop(guard);
                let mut obj = base_reply("rejected", "invalid_regex", &msg, &req_id, doc_id, gen, query_gen, rev);
                fill_cursor_and_stats(&mut obj, &core, &text, &li, base_line, doc_bytes, 0, None, false, &[], sc, sel_only, cov);
                return obj.to_string();
            }
            // If the user manually moved the caret/selection off the active
            // match, navigate relative to the current cursor position.
            let effective_active = session.active_index.filter(|&i| {
                session.matches.get(i).is_some_and(|m| {
                    if m.start == m.end {
                        sel_bytes.is_none() && cur_byte == m.start
                    } else {
                        sel_bytes == Some((m.start, m.end))
                    }
                })
            });
            let (idx, wrapped) = if backward {
                pick_prev(&session.matches, effective_active, cur_byte)
            } else {
                pick_next(&session.matches, effective_active, cur_byte)
            };
            session.active_index = idx;
            let active_match = idx.and_then(|i| session.matches.get(i).copied());
            let count = session.matches.len();
            let matches_copy = session.matches.clone();
            let scope_copy = session.scope;
            let sel_only = session.options.selection_only;
            let cov = session.scope_coverage;
            drop(guard);

            if let Some(m) = active_match {
                with_font_system(|fs| {
                    select_match_in_editor(&core, &text, &li, m, is_paged, wb, base_line, fs);
                });
            }
            let mut obj = base_reply("ok", "", "", &req_id, doc_id, gen, query_gen, rev);
            fill_cursor_and_stats(&mut obj, &core, &text, &li, base_line, doc_bytes, count, idx, wrapped, &matches_copy, scope_copy, sel_only, cov);
            obj.to_string()
        }
        "goto" => {
            let (line_1, col_1) = if let Some(target_str) = json_str(&req, "target") {
                match parse_goto_target(target_str) {
                    Ok(pair) => pair,
                    Err((code, msg)) => {
                        return base_reply("rejected", code, msg, &req_id, doc_id, gen, query_gen, rev).to_string();
                    }
                }
            } else {
                let Some(line_1) = json_i64(req.get("line")) else {
                    return base_reply("rejected", "invalid_line", "missing or invalid line number", &req_id, doc_id, gen, query_gen, rev).to_string();
                };
                let col_1 = req.get("col").and_then(|v| {
                    if v.is_null() { None } else { json_i64(Some(v)) }
                });
                if req.get("col").is_some_and(|v| !v.is_null() && json_i64(Some(v)).is_none()) {
                    return base_reply("rejected", "invalid_col", "invalid column number", &req_id, doc_id, gen, query_gen, rev).to_string();
                }
                (line_1, col_1)
            };
            let snap = core.doc_snapshot();
            let total_lines = snap.line_count().max(1);
            if line_1 < 1 || (line_1 as usize) > total_lines {
                let mut obj = base_reply("rejected", "line_out_of_range", &format!("line must be between 1 and {total_lines}"), &req_id, doc_id, gen, query_gen, rev);
                obj["total_lines"] = json!(total_lines as u64);
                return obj.to_string();
            }
            let target_line_0 = (line_1 - 1) as usize;
            let raw_line = snap.line(target_line_0);
            let content = raw_line.trim_end_matches(['\r', '\n']);
            let max_col_1 = content.chars().count() + 1;
            let target_col_1 = match col_1 {
                None => 1,
                Some(c) if c >= 1 && (c as usize) <= max_col_1 => c as usize,
                Some(_) => {
                    let mut obj = base_reply("rejected", "col_out_of_range", &format!("column must be between 1 and {max_col_1}"), &req_id, doc_id, gen, query_gen, rev);
                    obj["max_col"] = json!(max_col_1 as u64);
                    return obj.to_string();
                }
            };
            let target_col_0 = target_col_1 - 1;
            drop(snap);

            core.set_cursor_position(target_line_0, target_col_0);
            let win_line = {
                let paged = core.paged.lock().unwrap();
                let base = paged.as_ref().map_or(0, |st| st.base_line);
                target_line_0.saturating_sub(base)
            };
            core.unfold_line(win_line);
            let line_h = core.config_line_height();
            {
                let mut editor = core.editor_lock();
                editor.with_buffer_mut(|b| {
                    let mut scroll = b.scroll();
                    let target = win_line.saturating_sub(2);
                    if target < scroll.line || win_line >= scroll.line + 20 {
                        scroll.line = target;
                        b.set_scroll(scroll);
                    }
                    b.set_redraw(true);
                });
            }
            if let Some(y) = core.caret_offset_y() {
                core.request_caret_follow((y - 2.0 * line_h).max(0.0));
            }
            let (l0, c0, sel) = core.cursor_info();
            let mut obj = base_reply("ok", "", "", &req_id, doc_id, gen, query_gen, rev);
            obj["cursor_line"] = json!((l0 + 1) as u64);
            obj["cursor_col"] = json!((c0 + 1) as u64);
            obj["sel_len"] = json!(sel as u64);
            obj.to_string()
        }
        "replace_current" | "replace_all" => {
            if core.is_readonly() {
                return base_reply("rejected", "readonly", "document is readonly", &req_id, doc_id, gen, query_gen, rev).to_string();
            }
            if core.is_paged() {
                return base_reply("rejected", "unsupported_paged", "replace is disabled for paged documents", &req_id, doc_id, gen, query_gen, rev).to_string();
            }
            if let Some(exp_rev) = json_u64(req.get("expected_revision")) {
                if exp_rev != rev {
                    return base_reply("rejected", "stale_revision", "document changed before replace commit", &req_id, doc_id, gen, query_gen, rev).to_string();
                }
            }
            let (text, wb, base_line, doc_bytes, is_paged) = snapshot_text(&core);
            if doc_bytes >= PROTECTED_BYTES {
                return base_reply("rejected", "protected_large", "document reaches 52,428,800-byte protection threshold", &req_id, doc_id, gen, query_gen, rev).to_string();
            }
            let max_output = json_u64(req.get("max_output_bytes"))
                .map(|v| (v as usize).min(PROTECTED_BYTES))
                .unwrap_or(PROTECTED_BYTES);

            let opts = opts_from_request(&req);
            if opts.query.is_empty() {
                return base_reply("rejected", "empty_query", "search query is empty", &req_id, doc_id, gen, query_gen, rev).to_string();
            }
            let replacement = json_str(&req, "replacement").unwrap_or("").to_owned();
            let compiled = match compile_pattern(&opts) {
                Ok(Some(re)) => re,
                Ok(None) => return base_reply("rejected", "empty_query", "search query is empty", &req_id, doc_id, gen, query_gen, rev).to_string(),
                Err(msg) => return base_reply("rejected", "invalid_regex", &msg, &req_id, doc_id, gen, query_gen, rev).to_string(),
            };
            let repl_parts = match parse_replacement(&replacement, Some(&compiled), opts.regex) {
                Ok(parts) => parts,
                Err(msg) => return base_reply("rejected", "invalid_replacement", &msg, &req_id, doc_id, gen, query_gen, rev).to_string(),
            };

            let li = LineIndex::build(&text);
            let (cur_byte, sel_bytes) = current_selection_bytes(&core, &text, &li, 0);

            // Resolve/validate session scope.
            let (mut scope, prev_active, prev_anchor) = {
                let guard = core.search_session.lock().unwrap();
                match guard.as_ref() {
                    Some(s) if s.doc_id == doc_id && s.gen == gen => (s.scope, s.active_index, s.anchor),
                    _ => (None, None, cur_byte),
                }
            };
            if let Some(sc) = scope.as_mut() {
                if sc.revision != rev {
                    sc.valid = false;
                }
            }
            if opts.selection_only {
                let scope_err = match scope {
                    None => Some(("empty_scope", "no selection to limit replace")),
                    Some(sc) if sc.start >= sc.end => Some(("empty_scope", "empty selection")),
                    Some(sc) if !sc.valid => Some(("stale_scope", "selection scope invalidated by edits; please reselect")),
                    _ => None,
                };
                if let Some((code, msg)) = scope_err {
                    return base_reply("rejected", code, msg, &req_id, doc_id, gen, query_gen, rev).to_string();
                }
            }

            let matches = compute_matches(&text, &compiled, scope, opts.selection_only);
            let coverage = if opts.selection_only { "selection" } else { "full" };

            let needs_caps = opts.regex && repl_parts.iter().any(|p| matches!(p, ReplPart::Group(_)));
            if action == "replace_current" {
                if matches.is_empty() {
                    let mut obj = base_reply("no_change", "", "no match", &req_id, doc_id, gen, query_gen, rev);
                    obj["replaced"] = json!(0u64);
                    fill_cursor_and_stats(&mut obj, &core, &text, &li, base_line, doc_bytes, 0, None, false, &[], scope, opts.selection_only, coverage);
                    return obj.to_string();
                }
                // Check whether current caret/selection sits exactly on an active match.
                let on_match = prev_active
                    .and_then(|i| matches.get(i).copied().map(|m| (i, m)))
                    .filter(|(_, m)| {
                        if m.start == m.end {
                            sel_bytes.is_none() && cur_byte == m.start
                        } else {
                            sel_bytes == Some((m.start, m.end))
                        }
                    });
                let Some((m_idx, target)) = on_match else {
                    // User moved cursor off the match: relocate first and ask to confirm.
                    let (idx, wrapped) = pick_from_anchor(&matches, cur_byte);
                    if let Some(m) = idx.and_then(|i| matches.get(i).copied()) {
                        with_font_system(|fs| {
                            select_match_in_editor(&core, &text, &li, m, is_paged, wb, base_line, fs);
                        });
                    }
                    *core.search_session.lock().unwrap() = Some(SearchSession {
                        doc_id, gen, query_gen, revision: rev, options: opts.clone(),
                        compiled: Some(compiled), error: None, matches: matches.clone(),
                        active_index: idx, anchor: prev_anchor, scope,
                        scope_coverage: coverage, window_base: wb, doc_bytes,
                    });
                    let mut obj = base_reply("relocated", "", "cursor moved; relocated to next match", &req_id, doc_id, gen, query_gen, rev);
                    obj["replaced"] = json!(0u64);
                    fill_cursor_and_stats(&mut obj, &core, &text, &li, base_line, doc_bytes, matches.len(), idx, wrapped, &matches, scope, opts.selection_only, coverage);
                    return obj.to_string();
                };

                let expanded = if needs_caps {
                    let caps = compiled.captures_at(&text, target.start);
                    expand_replacement(&repl_parts, caps.as_ref())
                } else if opts.regex {
                    expand_replacement(&repl_parts, None)
                } else {
                    replacement.clone()
                };
                let orig = &text[target.start..target.end];
                if expanded == orig {
                    // No-op edit: zero undo entry, advance to next match.
                    let (next_idx, wrapped) = pick_next(&matches, Some(m_idx), target.end);
                    if let Some(m) = next_idx.and_then(|i| matches.get(i).copied()) {
                        with_font_system(|fs| {
                            select_match_in_editor(&core, &text, &li, m, is_paged, wb, base_line, fs);
                        });
                    }
                    *core.search_session.lock().unwrap() = Some(SearchSession {
                        doc_id, gen, query_gen, revision: rev, options: opts.clone(),
                        compiled: Some(compiled), error: None, matches: matches.clone(),
                        active_index: next_idx, anchor: prev_anchor, scope,
                        scope_coverage: coverage, window_base: wb, doc_bytes,
                    });
                    let mut obj = base_reply("no_change", "", "", &req_id, doc_id, gen, query_gen, rev);
                    obj["replaced"] = json!(0u64);
                    fill_cursor_and_stats(&mut obj, &core, &text, &li, base_line, doc_bytes, matches.len(), next_idx, wrapped, &matches, scope, opts.selection_only, coverage);
                    return obj.to_string();
                }

                let net_delta = expanded.len() as isize - orig.len() as isize;
                let final_bytes = (doc_bytes as isize + net_delta).max(0) as usize;
                if final_bytes >= max_output {
                    return base_reply("rejected", "output_limit_exceeded", "replacement exceeds document size limit", &req_id, doc_id, gen, query_gen, rev).to_string();
                }

                with_font_system(|fs| {
                    apply_span_edit(&core, &text, &li, target.start, target.end, &expanded, fs);
                });
                let new_rev = core.revision();
                if let Some(sc) = scope.as_mut() {
                    sc.end = (sc.end as isize + net_delta).max(sc.start as isize) as usize;
                    sc.revision = new_rev;
                }
                let advance_from = if target.start == target.end && expanded.is_empty() {
                    // Zero-width match with empty replacement: advance one scalar past original position.
                    let (new_text_tmp, _, _, _, _) = snapshot_text(&core);
                    next_char_boundary(&new_text_tmp, target.start)
                } else {
                    target.start + expanded.len()
                };

                let (new_text, new_wb, new_base, new_bytes, _) = snapshot_text(&core);
                let new_li = LineIndex::build(&new_text);
                let new_matches = compute_matches(&new_text, &compiled, scope, opts.selection_only);
                let (next_idx, wrapped) = pick_from_anchor(&new_matches, advance_from);
                if let Some(m) = next_idx.and_then(|i| new_matches.get(i).copied()) {
                    with_font_system(|fs| {
                        select_match_in_editor(&core, &new_text, &new_li, m, is_paged, new_wb, new_base, fs);
                    });
                }
                *core.search_session.lock().unwrap() = Some(SearchSession {
                    doc_id, gen, query_gen, revision: new_rev, options: opts.clone(),
                    compiled: Some(compiled), error: None, matches: new_matches.clone(),
                    active_index: next_idx, anchor: prev_anchor, scope,
                    scope_coverage: coverage, window_base: new_wb, doc_bytes: new_bytes,
                });
                let mut obj = base_reply("ok", "", "", &req_id, doc_id, gen, query_gen, new_rev);
                obj["replaced"] = json!(1u64);
                fill_cursor_and_stats(&mut obj, &core, &new_text, &new_li, new_base, new_bytes, new_matches.len(), next_idx, wrapped, &new_matches, scope, opts.selection_only, coverage);
                return obj.to_string();
            }

            // ── replace_all ──────────────────────────────────────────────
            if matches.is_empty() {
                let mut obj = base_reply("no_change", "", "", &req_id, doc_id, gen, query_gen, rev);
                obj["replaced"] = json!(0u64);
                fill_cursor_and_stats(&mut obj, &core, &text, &li, base_line, doc_bytes, 0, None, false, &[], scope, opts.selection_only, coverage);
                return obj.to_string();
            }
            let first_start = matches.first().unwrap().start;
            let last_end = matches.last().unwrap().end;
            let mut spliced = String::new();
            let mut cursor = first_start;
            let mut replaced_count = 0usize;

            for m in &matches {
                if m.start > cursor {
                    spliced.push_str(&text[cursor..m.start]);
                }
                let orig = &text[m.start..m.end];
                let expanded = if needs_caps {
                    let caps = compiled.captures_at(&text, m.start);
                    expand_replacement(&repl_parts, caps.as_ref())
                } else if opts.regex {
                    expand_replacement(&repl_parts, None)
                } else {
                    replacement.clone()
                };
                if expanded != orig {
                    replaced_count += 1;
                }
                // Check size cap incrementally before allocating huge output.
                let projected = (doc_bytes - (last_end - first_start))
                    .saturating_add(spliced.len())
                    .saturating_add(expanded.len());
                if projected >= max_output {
                    return base_reply(
                        "rejected",
                        "output_limit_exceeded",
                        "replacement output exceeds document size limit",
                        &req_id,
                        doc_id,
                        gen,
                        query_gen,
                        rev,
                    )
                    .to_string();
                }
                spliced.push_str(&expanded);
                cursor = m.end;
            }
            if replaced_count == 0 {
                let mut obj = base_reply("no_change", "", "", &req_id, doc_id, gen, query_gen, rev);
                obj["replaced"] = json!(0u64);
                fill_cursor_and_stats(&mut obj, &core, &text, &li, base_line, doc_bytes, matches.len(), prev_active, false, &matches, scope, opts.selection_only, coverage);
                return obj.to_string();
            }

            let net_delta = spliced.len() as isize - (last_end - first_start) as isize;
            with_font_system(|fs| {
                apply_span_edit(&core, &text, &li, first_start, last_end, &spliced, fs);
            });
            let new_rev = core.revision();
            if let Some(sc) = scope.as_mut() {
                sc.end = (sc.end as isize + net_delta).max(sc.start as isize) as usize;
                sc.revision = new_rev;
            }
            let (new_text, new_wb, new_base, new_bytes, _) = snapshot_text(&core);
            let new_li = LineIndex::build(&new_text);
            let new_matches = compute_matches(&new_text, &compiled, scope, opts.selection_only);
            let new_active = if new_matches.is_empty() { None } else { Some(0) };
            *core.search_session.lock().unwrap() = Some(SearchSession {
                doc_id, gen, query_gen, revision: new_rev, options: opts.clone(),
                compiled: Some(compiled), error: None, matches: new_matches.clone(),
                active_index: new_active, anchor: prev_anchor, scope,
                scope_coverage: coverage, window_base: new_wb, doc_bytes: new_bytes,
            });
            let mut obj = base_reply("ok", "", "", &req_id, doc_id, gen, query_gen, new_rev);
            obj["replaced"] = json!(replaced_count as u64);
            fill_cursor_and_stats(&mut obj, &core, &new_text, &new_li, new_base, new_bytes, new_matches.len(), new_active, false, &new_matches, scope, opts.selection_only, coverage);
            obj.to_string()
        }
        other => base_reply("rejected", "unknown_action", &format!("unknown search action '{other}'"), &req_id, doc_id, gen, query_gen, rev).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::code_editor::core::{code_editor, CodeEditorConfig};

    fn make_editor(key: &str, text: &str) -> std::sync::Arc<CodeEditorCore> {
        ensure_font_system_call();
        let cfg = CodeEditorConfig::default();
        let sk = crate::ui::code_editor::core::storage_key(key);
        let core = code_editor(&sk, &cfg);
        with_font_system(|fs| {
            core.rewrite(text, fs);
            core.bump_after_edit();
        });
        let _ = core.take_deltas();
        core
    }

    fn call(key: &str, req: Value) -> Value {
        let raw = execute(key, &req.to_string());
        serde_json::from_str(&raw).expect("valid JSON response")
    }

    #[test]
    fn externally_computed_highlights_check_identity_and_utf8_before_replacing() {
        let key = "external-ranges";
        let core = make_editor(key, "a你🙂b");
        let rev = core.revision();
        let cursor = core.cursor_info();
        let mut req = json!({"action":"set_ranges","revision":rev,"active":1,
            "ranges":[{"start":1,"end":4},{"start":4,"end":8}]});
        assert_eq!(call(key, req.clone())["status"], "ok");
        let snapshot = core.search_highlights_for_render().unwrap();
        assert_eq!(snapshot.active_index, Some(1));
        assert_eq!(snapshot.matches.len(), 2);
        assert_eq!(core.cursor_info(), cursor);
        let view = json!({"action":"restore_view","revision":rev,"anchor":8,"head":1,"scroll_y":0});
        assert_eq!(call(key, view)["status"], "ok");
        assert_eq!(core.cursor_info(), (0, 1, 7));
        assert_eq!(core.revision(), rev);
        for (path, invalid) in [
            ("/revision", json!(rev + 1)),
            ("/active", json!(2)),
            ("/ranges/1/start", json!(3)),
            ("/ranges/0/end", json!(5)),
            ("/ranges/1/end", json!(10)),
        ] {
            let mut bad = req.clone();
            *bad.pointer_mut(path).unwrap() = invalid;
            assert_eq!(call(key, bad)["status"], "rejected");
            assert_eq!(core.search_highlights_for_render().unwrap().matches, snapshot.matches);
        }
        req["ranges"] = json!([]);
        req["active"] = Value::Null;
        assert_eq!(call(key, req)["status"], "ok");
        assert!(core.search_highlights_for_render().is_none());
    }

    #[test]
    fn m6_search_v02_progression_and_wrap() {
        let key = "m6-test-v02";
        let _core = make_editor(key, "alpha Alpha ALPHA\nfoo foobar foo\nalpha again\n");
        let r = call(key, json!({"v":1,"action":"open","request_id":1,"query":"alpha"}));
        assert_eq!(r["status"], "ok");
        assert_eq!(r["count"], 4);
        assert_eq!(r["index"], 1);
        assert_eq!((r["cursor_line"].as_u64(), r["cursor_col"].as_u64()), (Some(1), Some(6)));

        let r2 = call(key, json!({"v":1,"action":"navigate","request_id":2,"direction":"next"}));
        assert_eq!((r2["index"].as_u64(), r2["cursor_line"].as_u64(), r2["cursor_col"].as_u64()), (Some(2), Some(1), Some(12)));
        let r3 = call(key, json!({"v":1,"action":"navigate","request_id":3,"direction":"next"}));
        assert_eq!((r3["index"].as_u64(), r3["cursor_line"].as_u64(), r3["cursor_col"].as_u64()), (Some(3), Some(1), Some(18)));
        let rp = call(key, json!({"v":1,"action":"navigate","request_id":4,"direction":"prev"}));
        assert_eq!((rp["index"].as_u64(), rp["cursor_line"].as_u64(), rp["cursor_col"].as_u64()), (Some(2), Some(1), Some(12)));
        let r4 = call(key, json!({"v":1,"action":"navigate","request_id":5,"direction":"next"}));
        let r5 = call(key, json!({"v":1,"action":"navigate","request_id":6,"direction":"next"}));
        assert_eq!((r4["index"].as_u64(), r5["index"].as_u64(), r5["cursor_line"].as_u64(), r5["cursor_col"].as_u64()), (Some(3), Some(4), Some(3), Some(6)));
        let rw = call(key, json!({"v":1,"action":"navigate","request_id":7,"direction":"next"}));
        assert_eq!((rw["index"].as_u64(), rw["wrapped"].as_bool()), (Some(1), Some(true)));
        let rpb = call(key, json!({"v":1,"action":"navigate","request_id":8,"direction":"prev"}));
        assert_eq!((rpb["index"].as_u64(), rpb["wrapped"].as_bool()), (Some(4), Some(true)));
    }

    #[test]
    fn m6_search_v04_goto_line_and_scalar_col() {
        let key = "m6-test-v04";
        let core = make_editor(key, "first\n中🌲ab\nthird\n");
        let r1 = call(key, json!({"v":1,"action":"goto","request_id":1,"line":2}));
        assert_eq!((r1["status"].as_str(), r1["cursor_line"].as_u64(), r1["cursor_col"].as_u64()), (Some("ok"), Some(2), Some(1)));
        let r2 = call(key, json!({"v":1,"action":"goto","request_id":2,"line":2,"col":3}));
        assert_eq!((r2["status"].as_str(), r2["cursor_line"].as_u64(), r2["cursor_col"].as_u64()), (Some("ok"), Some(2), Some(3)));
        let r3 = call(key, json!({"v":1,"action":"goto","request_id":3,"line":2,"col":5}));
        assert_eq!((r3["status"].as_str(), r3["cursor_line"].as_u64(), r3["cursor_col"].as_u64()), (Some("ok"), Some(2), Some(5)));
        // Out of range: rejected, cursor stays at 2:5.
        let r4 = call(key, json!({"v":1,"action":"goto","request_id":4,"line":2,"col":6}));
        assert_eq!(r4["status"], "rejected");
        assert_eq!(r4["code"], "col_out_of_range");
        let r5 = call(key, json!({"v":1,"action":"goto","request_id":5,"line":0}));
        assert_eq!(r5["code"], "line_out_of_range");
        let (l, c, _) = core.cursor_info();
        assert_eq!((l + 1, c + 1), (2, 5));
    }

    #[test]
    fn m6_search_v05_modes_and_invalid_regex() {
        let key = "m6-test-v05";
        let _core = make_editor(key, "a.b axb Alpha alpha xfoo barz foo bar");
        let lit = call(key, json!({"v":1,"action":"open","query":"a.b"}));
        assert_eq!(lit["count"], 1);
        let reg = call(key, json!({"v":1,"action":"query","query":"a.b","regex":true}));
        assert_eq!(reg["count"], 2);
        let grp_ci = call(key, json!({"v":1,"action":"query","query":"(alpha)","regex":true}));
        assert_eq!(grp_ci["count"], 2);
        let grp_cs = call(key, json!({"v":1,"action":"query","query":"(alpha)","regex":true,"case_sensitive":true}));
        assert_eq!(grp_cs["count"], 1);
        let wb = call(key, json!({"v":1,"action":"query","query":"foo|bar","regex":true,"whole_word":true}));
        assert_eq!(wb["count"], 2);
        let bad = call(key, json!({"v":1,"action":"query","query":"(","regex":true}));
        assert_eq!(bad["status"], "rejected");
        assert_eq!(bad["code"], "invalid_regex");
        assert_eq!(bad["count"], 0);
    }

    #[test]
    fn m6_search_v06_zero_width_crlf_and_clear_all() {
        let key = "m6-test-v06";
        let core = make_editor(key, "中🌲\n甲");
        let r = call(key, json!({"v":1,"action":"open","query":"^","regex":true}));
        assert_eq!(r["count"], 2);
        let ra = call(key, json!({"v":1,"action":"replace_all","query":"^","replacement":">","regex":true}));
        assert_eq!(ra["status"], "ok");
        assert_eq!(ra["replaced"], 2);
        assert_eq!(core.text(), ">中🌲\n>甲");

        let key2 = "m6-test-v06-clear";
        let core2 = make_editor(key2, "alpha\nbeta\n");
        let ra2 = call(key2, json!({"v":1,"action":"replace_all","query":"(?s).+","replacement":"","regex":true}));
        assert_eq!(ra2["status"], "ok");
        assert_eq!(core2.text(), "");

        // CRLF line-start matches without splitting \r\n.
        let key3 = "m6-test-v06-crlf";
        let core3 = make_editor(key3, "alpha 中文🌲\r\nbeta alpha\r\n");
        let r3 = call(key3, json!({"v":1,"action":"open","query":"beta"}));
        assert_eq!(r3["count"], 1);
        assert_eq!((r3["cursor_line"].as_u64(), r3["cursor_col"].as_u64()), (Some(2), Some(5)));
        let ra3 = call(key3, json!({"v":1,"action":"replace_all","query":"beta","replacement":"BETA"}));
        assert_eq!(ra3["replaced"], 1);
        assert_eq!(core3.text(), "alpha 中文🌲\r\nBETA alpha\r\n");
    }

    #[test]
    fn m6_search_v07_capture_groups_and_marker_safety() {
        let key = "m6-test-v07";
        let core = make_editor(key, "A12 A34 ~~AM09REPLMARK~~");
        // Zero-match with sentinel already present
        let z = call(key, json!({"v":1,"action":"replace_all","query":"ZZZ","replacement":"X"}));
        assert_eq!(z["status"], "no_change");
        assert_eq!(z["replaced"], 0);
        // Invalid group does not write
        let bad = call(key, json!({"v":1,"action":"replace_all","query":"(?P<key>A)(\\d+)","replacement":"$9","regex":true}));
        assert_eq!(bad["status"], "rejected");
        assert_eq!(bad["code"], "invalid_replacement");
        assert_eq!(core.text(), "A12 A34 ~~AM09REPLMARK~~");
        // Valid capture expansion
        let ok = call(key, json!({"v":1,"action":"replace_all","query":"(?P<key>A)(\\d+)","replacement":"$2-${key}-$$","regex":true}));
        assert_eq!(ok["status"], "ok");
        assert_eq!(ok["replaced"], 2);
        assert_eq!(core.text(), "12-A-$ 34-A-$ ~~AM09REPLMARK~~");
        // Literal mode leaves $1 untouched
        let key2 = "m6-test-v07-lit";
        let core2 = make_editor(key2, "foo");
        let lok = call(key2, json!({"v":1,"action":"replace_all","query":"foo","replacement":"$1\\x"}));
        assert_eq!(lok["replaced"], 1);
        assert_eq!(core2.text(), "$1\\x");
    }

    #[test]
    fn m6_search_v08_selection_scope_and_replace_current() {
        let key = "m6-test-v08";
        let text = "cat one cat two cat three cat";
        let core = make_editor(key, text);
        // Select "one cat two cat" (bytes 4..19)
        {
            let mut ed = core.editor_lock();
            ed.set_selection(Selection::Normal(Cursor::new(0, 4)));
            ed.set_cursor(Cursor::new(0, 19));
        }
        let op = call(key, json!({"v":1,"action":"open","query":"cat","selection_only":true}));
        assert_eq!(op["status"], "ok");
        assert_eq!(op["count"], 2);
        let ra = call(key, json!({"v":1,"action":"replace_all","query":"cat","replacement":"TIGER","selection_only":true}));
        assert_eq!(ra["status"], "ok");
        assert_eq!(ra["replaced"], 2);
        assert_eq!(core.text(), "cat one TIGER two TIGER three cat");

        // Replace current: single step and no self-re-processing ("a" -> "aa")
        let key2 = "m6-test-v08-cur";
        let core2 = make_editor(key2, "a a a");
        let op2 = call(key2, json!({"v":1,"action":"open","query":"a"}));
        assert_eq!(op2["count"], 3);
        let rc = call(key2, json!({"v":1,"action":"replace_current","query":"a","replacement":"aa"}));
        assert_eq!(rc["status"], "ok");
        assert_eq!(rc["replaced"], 1);
        assert_eq!(core2.text(), "aa a a");
        // Advanced past inserted "aa" to the next match at byte 3 (3rd of 4 matches).
        assert_eq!(rc["match_start"], 3);
        assert_eq!(rc["count"], 4);
        assert_eq!(rc["index"], 3);
    }

    #[test]
    fn m6_search_v09_single_undo_redo_and_noop() {
        let key = "m6-test-v09";
        let core = make_editor(key, "x1 x2 x3");
        // No-op replace produces no history or revision bump
        let r0 = core.revision();
        let nop = call(key, json!({"v":1,"action":"replace_all","query":"x","replacement":"x"}));
        assert_eq!(nop["status"], "no_change");
        assert_eq!(nop["replaced"], 0);
        assert_eq!(core.revision(), r0);

        let ra = call(key, json!({"v":1,"action":"replace_all","query":"x","replacement":"Y"}));
        assert_eq!(ra["replaced"], 3);
        assert_eq!(core.text(), "Y1 Y2 Y3");
        assert!(
            !core.take_external_dirty(),
            "host search replace must not queue duplicate external_dirty on_change"
        );

        core.do_undo();
        assert_eq!(core.text(), "x1 x2 x3");
        core.do_redo();
        assert_eq!(core.text(), "Y1 Y2 Y3");
    }

    #[test]
    fn m6_search_v12_dense_257_and_4096_matches_single_undo() {
        let key = "m6-test-v12";
        let original = "tok ".repeat(4096);
        let core = make_editor(key, &original);
        let ra = call(key, json!({"v":1,"action":"replace_all","query":"tok","replacement":"Z"}));
        assert_eq!(ra["status"], "ok");
        assert_eq!(ra["replaced"], 4096);
        assert_eq!(core.text(), "Z ".repeat(4096));
        core.do_undo();
        assert_eq!(core.text(), original);
        core.do_redo();
        assert_eq!(core.text(), "Z ".repeat(4096));
    }

    #[test]
    fn m6_search_v12_2mib_dense_and_v13_protected_cap() {
        let key = "m6-test-v12-2mib";
        let unit = format!("line {} tok padpadpadpadpadpadpadpad\n", "x".repeat(490));
        let mut big = String::with_capacity(unit.len() * 4096);
        for _ in 0..4096 {
            big.push_str(&unit);
        }
        assert!(big.len() > 2 * 1024 * 1024, "doc should exceed 2 MiB, got {}", big.len());
        let core = make_editor(key, &big);

        // Output cap rejection leaves document and revision untouched.
        let r_before = core.revision();
        let cap_err = call(key, json!({
            "v": 1,
            "action": "replace_all",
            "query": "tok",
            "replacement": "ZZZZZZZZZZ",
            "max_output_bytes": big.len() + 10
        }));
        assert_eq!(cap_err["status"], "rejected");
        assert_eq!(cap_err["code"], "output_limit_exceeded");
        assert_eq!(core.revision(), r_before);

        // Dense 4096-match replace succeeds in one undo step.
        let ra = call(key, json!({"v":1,"action":"replace_all","query":"tok","replacement":"Z"}));
        assert_eq!(ra["status"], "ok");
        assert_eq!(ra["replaced"], 4096);
        let expected = big.replace("tok", "Z");
        assert_eq!(core.text().len(), expected.len());
        assert_eq!(core.text(), expected);
        core.do_undo();
        assert_eq!(core.text().len(), big.len());
        assert_eq!(core.text(), big);
        core.do_redo();
        assert_eq!(core.text(), expected);
    }

    #[test]
    fn m6_search_navigate_after_manual_cursor_move() {
        let key = "m6-test-manual-nav";
        let core = make_editor(key, "aa bb aa cc aa");
        let r1 = call(key, json!({"v":1,"action":"open","query":"aa"}));
        assert_eq!(r1["index"], 1);
        // Move cursor to byte 8 (just before the 3rd match at byte 12).
        {
            let mut ed = core.editor_lock();
            ed.set_selection(Selection::None);
            ed.set_cursor(Cursor::new(0, 8));
        }
        let r2 = call(key, json!({"v":1,"action":"navigate","direction":"next"}));
        assert_eq!(r2["index"], 3);
        assert_eq!(r2["match_start"], 12);
    }

    #[test]
    fn m6_search_v04_goto_target_string_parsing() {
        let key = "m6-test-v04-str";
        let core = make_editor(key, "first\n中🌲ab\nthird\n");
        let r1 = call(key, json!({"v":1,"action":"goto","target":"2:3"}));
        assert_eq!((r1["status"].as_str(), r1["cursor_line"].as_u64(), r1["cursor_col"].as_u64()), (Some("ok"), Some(2), Some(3)));
        let r2 = call(key, json!({"v":1,"action":"goto","target":" 2 "}));
        assert_eq!((r2["status"].as_str(), r2["cursor_line"].as_u64(), r2["cursor_col"].as_u64()), (Some("ok"), Some(2), Some(1)));
        for bad in ["", "0", "-1", "2:0", "2:abc", "1:2:3", "2:6", "99"] {
            let rb = call(key, json!({"v":1,"action":"goto","target":bad}));
            assert_eq!(rb["status"], "rejected", "target={bad:?} should reject");
        }
        let (l, c, _) = core.cursor_info();
        assert_eq!((l + 1, c + 1), (2, 1));
    }
}
