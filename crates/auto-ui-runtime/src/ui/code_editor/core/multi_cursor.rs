//! PLAN-042 (M7): Per-view multi-cursor and rectangular (column) selection
//! engine.
//!
//! All document offsets are UTF-8 byte offsets in the full document.
//! Visual columns account for Tab stops, East Asian Wide / CJK / Emoji
//! (width 2), and combining/zero-width characters (width 0), clamping short
//! lines to EOL without splitting UTF-8 code points or CRLF pairs.
//!
//! Every mutating multi-cursor operation validates ALL ranges first, then
//! splices a single bounding span `[first_start, last_end)` inside ONE
//! `cosmic_text` change group, ONE Rope replacement, ONE revision bump, and
//! ONE `shared_doc::notify_shared_edit` call so undo/redo is strictly
//! single-step across both single-view and `SharedDoc` dual-view editors.
//!
//! Strict lock order: callers MUST drop `core.editor`, `core.doc`, and
//! `core.multi_cursors` locks before invoking `notify_shared_edit` or
//! `with_font_system`.

use std::sync::atomic::Ordering;

use cosmic_text::{Cursor, Edit, FontSystem, Selection};
use serde_json::{json, Value};

use super::search::{base_reply, json_i64_pub, json_str, LineIndex};
use super::{
    ensure_font_system_call, with_font_system, CodeEditorCore, CoreOutput, EditorClipboard,
    EditorKey, EditorModifiers, TextDelta,
};

const MAX_SELECT_ALL_MATCHES: usize = 10_000;
const MAX_HISTORY_META: usize = 256;
const PROTECTED_BYTES: usize = 52_428_800;

/// One selection range in UTF-8 document byte offsets.
/// `anchor == head` represents a caret; `anchor > head` is a reversed selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionRange {
    pub anchor: usize,
    pub head: usize,
    pub preferred_vcol: Option<usize>,
}

impl SelectionRange {
    pub fn caret(pos: usize) -> Self {
        Self {
            anchor: pos,
            head: pos,
            preferred_vcol: None,
        }
    }

    pub fn caret_with_vcol(pos: usize, vcol: usize) -> Self {
        Self {
            anchor: pos,
            head: pos,
            preferred_vcol: Some(vcol),
        }
    }

    pub fn new(anchor: usize, head: usize) -> Self {
        Self {
            anchor,
            head,
            preferred_vcol: None,
        }
    }

    pub fn start(self) -> usize {
        self.anchor.min(self.head)
    }

    pub fn end(self) -> usize {
        self.anchor.max(self.head)
    }

    pub fn is_empty(self) -> bool {
        self.anchor == self.head
    }
}

#[derive(Debug, Clone)]
pub(crate) struct HistorySelectionMeta {
    pub before: Vec<SelectionRange>,
    pub after: Vec<SelectionRange>,
    /// Starting buffer line of the multi-cursor splice and per-line endings
    /// (`0 = LF`, `1 = CRLF`, `2 = CR`) so single-view undo/redo preserves
    /// exact line endings even though `cosmic_text::Editor` replays LF.
    pub start_line: usize,
    pub before_endings: Vec<u8>,
    pub after_endings: Vec<u8>,
}

/// Per-view multi-cursor and rectangular selection state.
/// The primary selection continues to live in `core.editor` so single-cursor
/// code paths remain completely unchanged.
#[derive(Debug, Default)]
pub struct MultiCursorState {
    pub secondary: Vec<SelectionRange>,
    /// Visual-column anchor `(line_0, vcol)` for keyboard/API box selection.
    pub column_anchor: Option<(usize, usize)>,
    /// Visual-column head `(line_0, vcol)` for keyboard/API box selection.
    pub column_head: Option<(usize, usize)>,
    /// Single-step multi-cursor undo/redo metadata stack.
    pub(crate) undo_meta: Vec<HistorySelectionMeta>,
    pub(crate) redo_meta: Vec<HistorySelectionMeta>,
}

impl MultiCursorState {
    pub fn clear_cursors(&mut self) {
        self.secondary.clear();
        self.column_anchor = None;
        self.column_head = None;
    }

    pub fn has_secondary(&self) -> bool {
        !self.secondary.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Visual display column helpers (Tab, CJK/Wide, Emoji, zero-width)
// ---------------------------------------------------------------------------

pub fn char_display_width(ch: char) -> usize {
    let cp = ch as u32;
    if cp == 0 {
        return 0;
    }
    // Control / zero-width / variation selectors / combining marks.
    if cp < 0x20
        || (0x7F..0xA0).contains(&cp)
        || (0x0300..=0x036F).contains(&cp)
        || (0x1AB0..=0x1AFF).contains(&cp)
        || (0x1DC0..=0x1DFF).contains(&cp)
        || (0x200B..=0x200F).contains(&cp)
        || (0x202A..=0x202E).contains(&cp)
        || (0x2060..=0x206F).contains(&cp)
        || (0x20D0..=0x20FF).contains(&cp)
        || (0xFE00..=0xFE0F).contains(&cp)
        || (0xFE20..=0xFE2F).contains(&cp)
        || cp == 0xFEFF
        || (0xE0100..=0xE01EF).contains(&cp)
    {
        return 0;
    }
    // East Asian Wide / Fullwidth / CJK / Hangul / common Emoji blocks.
    if (0x1100..=0x115F).contains(&cp)
        || (0x231A..=0x231B).contains(&cp)
        || (0x23E9..=0x23EC).contains(&cp)
        || cp == 0x23F0
        || cp == 0x23F3
        || (0x25FD..=0x25FE).contains(&cp)
        || (0x2600..=0x27BF).contains(&cp)
        || (0x2E80..=0x303E).contains(&cp)
        || (0x3041..=0x33FF).contains(&cp)
        || (0x3400..=0x4DBF).contains(&cp)
        || (0x4E00..=0x9FFF).contains(&cp)
        || (0xA000..=0xA4CF).contains(&cp)
        || (0xAC00..=0xD7A3).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFE10..=0xFE19).contains(&cp)
        || (0xFE30..=0xFE6F).contains(&cp)
        || (0xFF01..=0xFF60).contains(&cp)
        || (0xFFE0..=0xFFE6).contains(&cp)
        || (0x1F000..=0x1FAFF).contains(&cp)
        || (0x20000..=0x2FFFD).contains(&cp)
        || (0x30000..=0x3FFFD).contains(&cp)
    {
        return 2;
    }
    1
}

/// Strip trailing `\r`/`\n` from a line slice so column offsets exclude EOL.
fn line_content_slice(text: &str, li: &LineIndex, line_0: usize) -> (usize, usize) {
    let start = li.line_start_byte(line_0);
    let raw_end = if line_0 + 1 < li.line_count() {
        li.line_start_byte(line_0 + 1)
    } else {
        text.len()
    };
    let bytes = text.as_bytes();
    let mut end = raw_end;
    if end > start && bytes[end - 1] == b'\n' {
        end -= 1;
    }
    if end > start && bytes[end - 1] == b'\r' {
        end -= 1;
    }
    (start, end)
}

pub fn line_byte_to_vcol(line: &str, byte_col: usize, tab_width: usize) -> usize {
    let tw = tab_width.max(1);
    let clamped = floor_char_boundary(line, byte_col.min(line.len()));
    let mut vcol = 0usize;
    for ch in line[..clamped].chars() {
        if ch == '\t' {
            vcol += tw - (vcol % tw);
        } else {
            vcol += char_display_width(ch);
        }
    }
    vcol
}

/// Convert a target visual column on `line` to a valid UTF-8 byte column.
/// Never splits a wide character or multi-byte code point; clamps short lines
/// cleanly to `line.len()`.
pub fn vcol_to_line_byte(line: &str, target_vcol: usize, tab_width: usize) -> usize {
    let tw = tab_width.max(1);
    let mut vcol = 0usize;
    for (idx, ch) in line.char_indices() {
        if vcol >= target_vcol {
            return idx;
        }
        let step = if ch == '\t' {
            tw - (vcol % tw)
        } else {
            char_display_width(ch)
        };
        if step > 0 && vcol + step > target_vcol {
            // Avoid splitting inside a wide glyph/tab: snap to start if closer,
            // otherwise end of glyph.
            if target_vcol - vcol < (vcol + step) - target_vcol {
                return idx;
            }
            return idx + ch.len_utf8();
        }
        vcol += step;
    }
    line.len()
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

fn line_byte_len(text: &str, li: &LineIndex, line_0: usize) -> usize {
    let (s, e) = line_content_slice(text, li, line_0);
    e - s
}

fn byte_to_line_col_0(text: &str, li: &LineIndex, byte: usize) -> (usize, usize) {
    let clamped = floor_char_boundary(text, byte.min(text.len()));
    let (l, c) = li.byte_to_line_col(text, clamped);
    let max_c = line_byte_len(text, li, l);
    (l, c.min(max_c))
}

fn strip_cr_for_buffer(s: &str) -> String {
    if !s.contains('\r') {
        return s.to_owned();
    }
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            out.push('\n');
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2;
            } else {
                i += 1;
            }
        } else {
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn clamp_buf_cursor(b: &cosmic_text::Buffer, line: usize, byte_col: usize) -> Cursor {
    if b.lines.is_empty() {
        return Cursor::new(0, 0);
    }
    let l = line.min(b.lines.len() - 1);
    let txt = b.lines[l].text();
    let c = floor_char_boundary(txt, byte_col.min(txt.len()));
    Cursor::new(l, c)
}

// ---------------------------------------------------------------------------
// Selection normalization and extraction
// ---------------------------------------------------------------------------

/// Normalize `(primary, secondary)`: clamp to UTF-8 char boundaries, sort by
/// `(start, end)`, merge overlapping/duplicate selections (and identical
/// carets), and keep track of which merged entry corresponds to `primary`.
pub fn normalize_selections(
    text: &str,
    primary: SelectionRange,
    secondary: &[SelectionRange],
) -> (SelectionRange, Vec<SelectionRange>) {
    let mut items: Vec<(SelectionRange, bool)> = Vec::with_capacity(1 + secondary.len());
    let clamp_r = |r: SelectionRange| SelectionRange {
        anchor: floor_char_boundary(text, r.anchor.min(text.len())),
        head: floor_char_boundary(text, r.head.min(text.len())),
        preferred_vcol: r.preferred_vcol,
    };
    items.push((clamp_r(primary), true));
    for &r in secondary {
        items.push((clamp_r(r), false));
    }
    items.sort_by_key(|(r, is_p)| (r.start(), r.end(), if *is_p { 0 } else { 1 }));

    let mut merged: Vec<(SelectionRange, bool)> = Vec::with_capacity(items.len());
    for (r, is_p) in items {
        if let Some((last, last_p)) = merged.last_mut() {
            let ls = last.start();
            let le = last.end();
            let rs = r.start();
            let re = r.end();
            let overlaps = if last.is_empty() && r.is_empty() {
                ls == rs
            } else if last.is_empty() {
                rs <= ls && ls < re
            } else if r.is_empty() {
                ls <= rs && rs < le
            } else {
                rs < le
            };
            if overlaps {
                let ns = ls.min(rs);
                let ne = le.max(re);
                let reversed = if is_p { r.anchor > r.head } else { last.anchor > last.head };
                let pref = if is_p {
                    r.preferred_vcol.or(last.preferred_vcol)
                } else {
                    last.preferred_vcol.or(r.preferred_vcol)
                };
                *last = SelectionRange {
                    anchor: if reversed { ne } else { ns },
                    head: if reversed { ns } else { ne },
                    preferred_vcol: pref,
                };
                *last_p = *last_p || is_p;
                continue;
            }
        }
        merged.push((r, is_p));
    }

    let mut out_primary = merged[0].0;
    let mut out_secondary = Vec::with_capacity(merged.len().saturating_sub(1));
    let mut took_primary = false;
    for (r, is_p) in merged {
        if is_p && !took_primary {
            out_primary = r;
            took_primary = true;
        } else {
            out_secondary.push(r);
        }
    }
    if !took_primary && !out_secondary.is_empty() {
        out_primary = out_secondary.remove(0);
    }
    (out_primary, out_secondary)
}

/// Read the current primary selection from `core.editor` in document byte offsets.
pub(super) fn primary_selection_bytes(core: &CodeEditorCore, text: &str, li: &LineIndex) -> SelectionRange {
    let editor = core.editor_lock();
    let caret = editor.cursor();
    let sel = editor.selection();
    drop(editor);
    let head = li.cursor_to_byte(text, caret.line, caret.index);
    let anchor = match sel {
        Selection::Normal(a) | Selection::Line(a) | Selection::Word(a) => {
            li.cursor_to_byte(text, a.line, a.index)
        }
        Selection::None => head,
    };
    SelectionRange::new(anchor, head)
}

/// Read ALL active selections `(primary, secondary_vec)` normalized and sorted.
pub(super) fn all_selections_sorted(
    core: &CodeEditorCore,
    text: &str,
    li: &LineIndex,
) -> (SelectionRange, Vec<SelectionRange>, Vec<SelectionRange>) {
    let prim = primary_selection_bytes(core, text, li);
    let sec = core.multi_cursors.lock().unwrap().secondary.clone();
    let (p, s) = normalize_selections(text, prim, &sec);
    let mut all = Vec::with_capacity(1 + s.len());
    all.push(p);
    all.extend_from_slice(&s);
    all.sort_by_key(|r| (r.start(), r.end()));
    (p, s, all)
}

/// Write `(primary, secondary)` back into `core.editor` and `core.multi_cursors`.
pub(super) fn apply_selections(
    core: &CodeEditorCore,
    text: &str,
    li: &LineIndex,
    primary: SelectionRange,
    secondary: Vec<SelectionRange>,
) -> (SelectionRange, Vec<SelectionRange>) {
    let (p, s) = normalize_selections(text, primary, &secondary);
    let (al, ac) = byte_to_line_col_0(text, li, p.anchor);
    let (hl, hc) = byte_to_line_col_0(text, li, p.head);
    {
        let mut editor = core.editor_lock();
        let a_cur = editor.with_buffer(|b| clamp_buf_cursor(b, al, ac));
        let h_cur = editor.with_buffer(|b| clamp_buf_cursor(b, hl, hc));
        if p.is_empty() {
            editor.set_selection(Selection::None);
        } else {
            editor.set_selection(Selection::Normal(a_cur));
        }
        editor.set_cursor(h_cur);
    }
    core.multi_cursors.lock().unwrap().secondary = s.clone();
    (p, s)
}

/// Remap secondary selections after an external byte splice `[start, end) -> new_len`
/// (e.g., `SharedDoc` sibling sync or primary-only IME commit).
pub(crate) fn remap_secondary_after_edit(
    core: &CodeEditorCore,
    start: usize,
    end: usize,
    new_len: usize,
) {
    let mut mc = core.multi_cursors.lock().unwrap();
    if mc.secondary.is_empty() {
        return;
    }
    for r in &mut mc.secondary {
        r.anchor = super::shared_doc::remap_byte_offset(r.anchor, start, end, new_len);
        r.head = super::shared_doc::remap_byte_offset(r.head, start, end, new_len);
    }
    mc.column_anchor = None;
    mc.column_head = None;
}

fn collect_line_endings(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    out.push(1);
                    i += 2;
                } else {
                    out.push(2);
                    i += 1;
                }
            }
            b'\n' => {
                out.push(0);
                i += 1;
            }
            _ => i += 1,
        }
    }
    out
}

fn apply_line_endings(b: &mut cosmic_text::Buffer, start_line: usize, endings: &[u8]) {
    if b.lines.len() < start_line + endings.len() {
        return;
    }
    for (offset, &code) in endings.iter().enumerate() {
        let le = match code {
            1 => cosmic_text::LineEnding::CrLf,
            2 => cosmic_text::LineEnding::Cr,
            _ => cosmic_text::LineEnding::Lf,
        };
        let _ = b.lines[start_line + offset].set_ending(le);
    }
}

/// Restore exact line endings in the cosmic-text buffer right after a
/// single-view `undo`/`redo` and before `buffer_text()` is sampled.
pub(super) fn restore_history_endings(core: &CodeEditorCore, redo: bool) {
    let target = {
        let mc = core.multi_cursors.lock().unwrap();
        let entry = if redo {
            mc.redo_meta.last()
        } else {
            mc.undo_meta.last()
        };
        entry.map(|e| {
            let endings = if redo {
                &e.after_endings
            } else {
                &e.before_endings
            };
            (e.start_line, endings.clone())
        })
    };
    let Some((start_line, endings)) = target else {
        return;
    };
    if endings.iter().all(|&code| code == 0) {
        return;
    }
    core.editor_lock().with_buffer_mut(|b| {
        apply_line_endings(b, start_line, &endings);
    });
}

/// Restore or clear multi-cursor state after an undo (`redo = false`) or redo (`redo = true`).
pub(crate) fn sync_after_history(core: &CodeEditorCore, redo: bool) {
    let restored = {
        let mut mc = core.multi_cursors.lock().unwrap();
        if redo {
            let entry = mc.redo_meta.pop();
            if let Some(e) = entry {
                let sels = e.after.clone();
                mc.undo_meta.push(e);
                Some(sels)
            } else {
                None
            }
        } else {
            let entry = mc.undo_meta.pop();
            if let Some(e) = entry {
                let sels = e.before.clone();
                mc.redo_meta.push(e);
                Some(sels)
            } else {
                None
            }
        }
    };
    if let Some(sels) = restored {
        if !sels.is_empty() {
            let text = core.doc_snapshot().to_string();
            let li = LineIndex::build(&text);
            let primary = sels[0];
            let sec = sels[1..].to_vec();
            let _ = apply_selections(core, &text, &li, primary, sec);
        }
    }
}

/// Clear secondary selections if the user performs a non-multi-cursor action.
pub(crate) fn clear_for_single_cursor(core: &CodeEditorCore) {
    core.multi_cursors.lock().unwrap().clear_cursors();
}

// ---------------------------------------------------------------------------
// Single-transaction atomic batch editor
// ---------------------------------------------------------------------------

/// Validate and apply `replacements[i]` over `selections[i]` in ONE atomic
/// change group, ONE Rope replace, ONE revision bump, and ONE `notify_shared_edit`.
/// Returns the updated normalized selections (sorted ascending) on success.
pub(crate) fn apply_multi_edits(
    core: &CodeEditorCore,
    selections: &[SelectionRange],
    replacements: &[String],
    fs: Option<&mut FontSystem>,
) -> Result<Vec<SelectionRange>, &'static str> {
    if core.is_readonly() {
        return Err("readonly");
    }
    if core.is_paged() {
        return Err("unsupported_paged");
    }
    if selections.is_empty() || selections.len() != replacements.len() {
        return Err("invalid_edits");
    }
    let old_text = core.doc_snapshot().to_string();
    if old_text.len() >= PROTECTED_BYTES {
        return Err("protected_large");
    }

    // Build paired list and sort by (start, end).
    let mut pairs: Vec<(SelectionRange, &str)> = selections
        .iter()
        .copied()
        .zip(replacements.iter().map(String::as_str))
        .collect();
    pairs.sort_by_key(|(r, _)| (r.start(), r.end()));

    // Validate ALL ranges BEFORE mutating anything.
    let mut prev_end: Option<usize> = None;
    for &(r, _) in &pairs {
        let s = r.start();
        let e = r.end();
        if s > e || e > old_text.len() {
            return Err("invalid_edits");
        }
        if !old_text.is_char_boundary(s) || !old_text.is_char_boundary(e) {
            return Err("invalid_edits");
        }
        if let Some(pe) = prev_end {
            if s < pe {
                return Err("overlapping_edits");
            }
        }
        prev_end = Some(e);
    }

    let first_start = pairs[0].0.start();
    let last_end = pairs.last().unwrap().0.end();

    // Check if the entire batch is a no-op.
    let mut changed = false;
    for &(r, rep) in &pairs {
        if &old_text[r.start()..r.end()] != rep {
            changed = true;
            break;
        }
    }
    if !changed {
        return Ok(pairs.iter().map(|(r, _)| *r).collect());
    }

    // Assemble the single bounding splice `[first_start, last_end)`.
    let mut spliced = String::with_capacity(last_end - first_start + 64);
    let mut cursor_pos = first_start;
    let mut after_sels: Vec<SelectionRange> = Vec::with_capacity(pairs.len());
    let mut delta: isize = 0;
    for &(r, rep) in &pairs {
        let s = r.start();
        let e = r.end();
        if s > cursor_pos {
            spliced.push_str(&old_text[cursor_pos..s]);
        }
        spliced.push_str(rep);
        cursor_pos = e;
        let new_pos = ((s as isize) + delta + (rep.len() as isize)).max(0) as usize;
        after_sels.push(SelectionRange::caret(new_pos));
        delta += rep.len() as isize - (e - s) as isize;
    }

    let deleted = old_text[first_start..last_end].to_owned();
    let before_endings = collect_line_endings(&deleted);
    let after_endings = collect_line_endings(&spliced);
    let old_li = LineIndex::build(&old_text);
    let (sl, sc) = byte_to_line_col_0(&old_text, &old_li, first_start);
    let (el, ec) = byte_to_line_col_0(&old_text, &old_li, last_end);
    let buf_insert = strip_cr_for_buffer(&spliced);

    let apply_buf = |font_system: &mut FontSystem| {
        let mut editor = core.editor_lock();
        let start_cur = editor.with_buffer(|b| clamp_buf_cursor(b, sl, sc));
        let end_cur = editor.with_buffer(|b| clamp_buf_cursor(b, el, ec));
        let _ = editor.finish_change();
        editor.set_selection(Selection::None);
        editor.start_change();
        if first_start < last_end {
            editor.delete_range(start_cur, end_cur);
        }
        editor.set_cursor(start_cur);
        if !buf_insert.is_empty() {
            editor.insert_string(&buf_insert, None);
        }
        if after_endings.iter().any(|&code| code != 0) {
            editor.with_buffer_mut(|b| apply_line_endings(b, sl, &after_endings));
        }
        let _ = editor.finish_change();
        editor.with_buffer_mut(|b| {
            b.shape_until_scroll(font_system, false);
            b.set_redraw(true);
        });
    };

    // We need `fs` both for `apply_buf` and `notify_shared_edit` — borrow via
    // `Option::as_deref_mut` without calling `with_font_system` re-entrantly.
    let mut fs_opt = fs;
    if let Some(f) = fs_opt.as_deref_mut() {
        apply_buf(f);
    } else {
        ensure_font_system_call();
        with_font_system(|f| apply_buf(f));
    }

    core.doc
        .lock()
        .unwrap()
        .replace_bytes(first_start, last_end, &spliced);
    let new_rev = core.revision.fetch_add(1, Ordering::Relaxed) + 1;
    core.push_delta(TextDelta {
        start: first_start,
        end: last_end,
        replacement: spliced.clone(),
    });
    core.ape_diagnostics.lock().unwrap().clear();
    core.invalidate_fold_regions_cache();

    let new_text = core.doc_snapshot().to_string();
    let new_li = LineIndex::build(&new_text);
    let before_sels: Vec<SelectionRange> = pairs.iter().map(|(r, _)| *r).collect();
    let prim_after = after_sels[0];
    let sec_after = after_sels[1..].to_vec();
    let (norm_p, norm_s) = apply_selections(core, &new_text, &new_li, prim_after, sec_after);

    {
        let mut mc = core.multi_cursors.lock().unwrap();
        mc.column_anchor = None;
        mc.column_head = None;
        mc.undo_meta.push(HistorySelectionMeta {
            before: before_sels,
            after: after_sels.clone(),
            start_line: sl,
            before_endings,
            after_endings,
        });
        if mc.undo_meta.len() > MAX_HISTORY_META {
            let drop_n = mc.undo_meta.len() - MAX_HISTORY_META;
            mc.undo_meta.drain(0..drop_n);
        }
        mc.redo_meta.clear();
    }

    super::shared_doc::notify_shared_edit(
        core,
        first_start,
        last_end,
        deleted,
        &spliced,
        new_rev,
        true,
        fs_opt,
    );

    let mut out = Vec::with_capacity(1 + norm_s.len());
    out.push(norm_p);
    out.extend(norm_s);
    out.sort_by_key(|r| (r.start(), r.end()));
    Ok(out)
}

// ---------------------------------------------------------------------------
// Selection-building commands (Alt+J, Ctrl+Shift+L, Alt+Ctrl+Arrows, column)
// ---------------------------------------------------------------------------

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn word_range_at(text: &str, pos: usize) -> Option<(usize, usize)> {
    let p = floor_char_boundary(text, pos.min(text.len()));
    let mut start = p;
    while start > 0 {
        let prev = text[..start].chars().next_back()?;
        if is_word_char(prev) {
            start -= prev.len_utf8();
        } else {
            break;
        }
    }
    let mut end = p;
    while end < text.len() {
        let next = text[end..].chars().next()?;
        if is_word_char(next) {
            end += next.len_utf8();
        } else {
            break;
        }
    }
    if start < end {
        Some((start, end))
    } else {
        None
    }
}

fn find_literal_occurrences(text: &str, needle: &str, cap: usize) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut offset = 0usize;
    while offset <= text.len() && out.len() < cap {
        let Some(rel) = text[offset..].find(needle) else {
            break;
        };
        let s = offset + rel;
        let e = s + needle.len();
        out.push((s, e));
        offset = e;
    }
    out
}

fn build_column_selections(
    text: &str,
    li: &LineIndex,
    anchor: (usize, usize),
    head: (usize, usize),
    tab_width: usize,
) -> (SelectionRange, Vec<SelectionRange>) {
    let max_line = li.line_count().saturating_sub(1);
    let l0 = anchor.0.min(head.0).min(max_line);
    let l1 = anchor.0.max(head.0).min(max_line);
    let v0 = anchor.1.min(head.1);
    let v1 = anchor.1.max(head.1);
    let reversed = head.1 < anchor.1;
    let mut sels = Vec::with_capacity(l1 - l0 + 1);
    for l in l0..=l1 {
        let (ls, le) = line_content_slice(text, li, l);
        let line_str = &text[ls..le];
        let b0 = ls + vcol_to_line_byte(line_str, v0, tab_width);
        let b1 = ls + vcol_to_line_byte(line_str, v1, tab_width);
        let (a, h) = if reversed { (b1, b0) } else { (b0, b1) };
        sels.push(SelectionRange {
            anchor: a,
            head: h,
            preferred_vcol: Some(head.1),
        });
    }
    let primary_idx = if head.0 >= anchor.0 {
        sels.len() - 1
    } else {
        0
    };
    let primary = sels.remove(primary_idx);
    (primary, sels)
}

fn mc_reply(
    core: &CodeEditorCore,
    status: &str,
    code: &str,
    message: &str,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
    op: &str,
) -> String {
    let rev = core.revision();
    let text = core.doc_snapshot().to_string();
    let li = LineIndex::build(&text);
    let (prim, sec, all) = all_selections_sorted(core, &text, &li);
    let (pl, pc) = byte_to_line_col_0(&text, &li, prim.head);
    let sel_bytes: usize = all.iter().map(|r| r.end() - r.start()).sum();
    let mut obj = base_reply(status, code, message, req_id, doc_id, gen, query_gen, rev);
    obj["op"] = json!(op);
    obj["cursor_count"] = json!(1 + sec.len());
    obj["cursor_line"] = json!((pl + 1) as u64);
    obj["cursor_col"] = json!((pc + 1) as u64);
    obj["sel_len"] = json!(sel_bytes as u64);
    obj["primary"] = json!({
        "line": (pl + 1) as u64,
        "col": (pc + 1) as u64,
        "anchor": prim.anchor as u64,
        "head": prim.head as u64,
    });
    let cap_items: Vec<Value> = all
        .iter()
        .take(32)
        .map(|r| {
            let (l, c) = byte_to_line_col_0(&text, &li, r.head);
            json!({
                "line": (l + 1) as u64,
                "col": (c + 1) as u64,
                "anchor": r.anchor as u64,
                "head": r.head as u64,
            })
        })
        .collect();
    obj["selections"] = json!(cap_items);
    obj.to_string()
}

pub(super) fn execute_mc_action(
    core: &CodeEditorCore,
    action: &str,
    req: &Value,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
) -> String {
    let rev = core.revision();
    if let Some(exp_rev) = json_i64_pub(req.get("expected_revision")) {
        if exp_rev as u64 != rev {
            return mc_reply(
                core,
                "rejected",
                "stale_revision",
                "document revision changed",
                req_id,
                doc_id,
                gen,
                query_gen,
                action,
            );
        }
    }

    if action == "mc_state" {
        return mc_reply(core, "ok", "", "", req_id, doc_id, gen, query_gen, action);
    }

    if action == "mc_exit" {
        clear_for_single_cursor(core);
        return mc_reply(core, "ok", "", "", req_id, doc_id, gen, query_gen, action);
    }

    if core.is_paged() {
        return mc_reply(
            core,
            "rejected",
            "unsupported_paged",
            "multi-cursor is disabled for paged documents",
            req_id,
            doc_id,
            gen,
            query_gen,
            action,
        );
    }

    let text = core.doc_snapshot().to_string();
    if text.len() >= PROTECTED_BYTES {
        return mc_reply(
            core,
            "rejected",
            "unsupported_paged",
            "multi-cursor is disabled for large protected documents",
            req_id,
            doc_id,
            gen,
            query_gen,
            action,
        );
    }
    let li = LineIndex::build(&text);
    let tw = core.config().tab_width.max(1) as usize;
    let (prim, sec, all) = all_selections_sorted(core, &text, &li);

    match action {
        "mc_add_next" => {
            if prim.is_empty() {
                if let Some((ws, we)) = word_range_at(&text, prim.head) {
                    let _ = apply_selections(core, &text, &li, SelectionRange::new(ws, we), sec);
                    return mc_reply(core, "ok", "", "", req_id, doc_id, gen, query_gen, action);
                }
                return mc_reply(core, "ok", "no_word", "no word under cursor", req_id, doc_id, gen, query_gen, action);
            }
            let needle = &text[prim.start()..prim.end()];
            let occs = find_literal_occurrences(&text, needle, MAX_SELECT_ALL_MATCHES);
            if occs.is_empty() {
                return mc_reply(core, "ok", "no_match", "", req_id, doc_id, gen, query_gen, action);
            }
            let last_end = all.iter().map(|r| r.end()).max().unwrap_or(prim.end());
            let next = occs
                .iter()
                .copied()
                .find(|&(s, e)| s >= last_end && !all.iter().any(|r| r.start() == s && r.end() == e))
                .or_else(|| {
                    occs.iter()
                        .copied()
                        .find(|&(s, e)| !all.iter().any(|r| r.start() == s && r.end() == e))
                });
            if let Some((s, e)) = next {
                let mut new_sec = sec;
                new_sec.push(prim);
                let new_prim = SelectionRange::new(s, e);
                let _ = apply_selections(core, &text, &li, new_prim, new_sec);
                mc_reply(core, "ok", "", "", req_id, doc_id, gen, query_gen, action)
            } else {
                mc_reply(core, "ok", "all_selected", "", req_id, doc_id, gen, query_gen, action)
            }
        }
        "mc_select_all" => {
            let explicit_query = json_str(req, "query").filter(|s| !s.is_empty());
            let needle_owned: String;
            let needle = if let Some(q) = explicit_query {
                q
            } else if !prim.is_empty() {
                &text[prim.start()..prim.end()]
            } else if let Some((ws, we)) = word_range_at(&text, prim.head) {
                needle_owned = text[ws..we].to_owned();
                &needle_owned
            } else {
                return mc_reply(core, "ok", "no_word", "", req_id, doc_id, gen, query_gen, action);
            };
            let occs = find_literal_occurrences(&text, needle, MAX_SELECT_ALL_MATCHES);
            if occs.is_empty() {
                return mc_reply(core, "ok", "no_match", "", req_id, doc_id, gen, query_gen, action);
            }
            let first = occs[0];
            let new_prim = SelectionRange::new(first.0, first.1);
            let new_sec: Vec<SelectionRange> = occs[1..]
                .iter()
                .map(|&(s, e)| SelectionRange::new(s, e))
                .collect();
            let _ = apply_selections(core, &text, &li, new_prim, new_sec);
            let mut obj_str = mc_reply(core, "ok", "", "", req_id, doc_id, gen, query_gen, action);
            if let Ok(mut v) = serde_json::from_str::<Value>(&obj_str) {
                v["truncated"] = json!(occs.len() >= MAX_SELECT_ALL_MATCHES);
                obj_str = v.to_string();
            }
            obj_str
        }
        "mc_add_above" | "mc_add_below" => {
            let up = action == "mc_add_above";
            let target_ref = if up { all[0] } else { *all.last().unwrap() };
            let (l0, c0) = byte_to_line_col_0(&text, &li, target_ref.head);
            let (ls, le) = line_content_slice(&text, &li, l0);
            let vcol = target_ref
                .preferred_vcol
                .unwrap_or_else(|| line_byte_to_vcol(&text[ls..le], c0, tw));
            let next_l = if up {
                if l0 == 0 {
                    return mc_reply(core, "ok", "at_boundary", "", req_id, doc_id, gen, query_gen, action);
                }
                l0 - 1
            } else {
                if l0 + 1 >= li.line_count() {
                    return mc_reply(core, "ok", "at_boundary", "", req_id, doc_id, gen, query_gen, action);
                }
                l0 + 1
            };
            let (nls, nle) = line_content_slice(&text, &li, next_l);
            let nb = nls + vcol_to_line_byte(&text[nls..nle], vcol, tw);
            let new_caret = SelectionRange::caret_with_vcol(nb, vcol);
            let mut new_sec = sec;
            new_sec.push(prim);
            let _ = apply_selections(core, &text, &li, new_caret, new_sec);
            mc_reply(core, "ok", "", "", req_id, doc_id, gen, query_gen, action)
        }
        "mc_col_up" | "mc_col_down" | "mc_col_left" | "mc_col_right" => {
            let (anchor, mut head) = {
                let mc = core.multi_cursors.lock().unwrap();
                match (mc.column_anchor, mc.column_head) {
                    (Some(a), Some(h)) => (a, h),
                    _ => {
                        let (l0, c0) = byte_to_line_col_0(&text, &li, prim.head);
                        let (ls, le) = line_content_slice(&text, &li, l0);
                        let v0 = line_byte_to_vcol(&text[ls..le], c0, tw);
                        ((l0, v0), (l0, v0))
                    }
                }
            };
            let max_line = li.line_count().saturating_sub(1);
            match action {
                "mc_col_up" => head.0 = head.0.saturating_sub(1),
                "mc_col_down" => head.0 = (head.0 + 1).min(max_line),
                "mc_col_left" => head.1 = head.1.saturating_sub(1),
                "mc_col_right" => head.1 = head.1.saturating_add(1),
                _ => {}
            }
            {
                let mut mc = core.multi_cursors.lock().unwrap();
                mc.column_anchor = Some(anchor);
                mc.column_head = Some(head);
            }
            let (new_p, new_s) = build_column_selections(&text, &li, anchor, head, tw);
            let _ = apply_selections(core, &text, &li, new_p, new_s);
            mc_reply(core, "ok", "", "", req_id, doc_id, gen, query_gen, action)
        }
        "mc_column_select" => {
            let sl = json_i64_pub(req.get("start_line")).unwrap_or(0).max(0) as usize;
            let sv = json_i64_pub(req.get("start_vcol")).unwrap_or(0).max(0) as usize;
            let el = json_i64_pub(req.get("end_line")).unwrap_or(sl as i64).max(0) as usize;
            let ev = json_i64_pub(req.get("end_vcol")).unwrap_or(sv as i64).max(0) as usize;
            {
                let mut mc = core.multi_cursors.lock().unwrap();
                mc.column_anchor = Some((sl, sv));
                mc.column_head = Some((el, ev));
            }
            let (new_p, new_s) = build_column_selections(&text, &li, (sl, sv), (el, ev), tw);
            let _ = apply_selections(core, &text, &li, new_p, new_s);
            mc_reply(core, "ok", "", "", req_id, doc_id, gen, query_gen, action)
        }
        _ => mc_reply(
            core,
            "rejected",
            "unknown_action",
            "unsupported multi-cursor action",
            req_id,
            doc_id,
            gen,
            query_gen,
            action,
        ),
    }
}

// ---------------------------------------------------------------------------
// Interactive multi-cursor editing, clipboard & motions
// ---------------------------------------------------------------------------

fn prev_grapheme_step(text: &str, pos: usize) -> usize {
    if pos == 0 {
        return 0;
    }
    let bytes = text.as_bytes();
    if pos >= 2 && bytes[pos - 1] == b'\n' && bytes[pos - 2] == b'\r' {
        return pos - 2;
    }
    let ch = text[..pos].chars().next_back().unwrap();
    pos - ch.len_utf8()
}

fn next_grapheme_step(text: &str, pos: usize) -> usize {
    if pos >= text.len() {
        return text.len();
    }
    let bytes = text.as_bytes();
    if pos + 1 < bytes.len() && bytes[pos] == b'\r' && bytes[pos + 1] == b'\n' {
        return pos + 2;
    }
    let ch = text[pos..].chars().next().unwrap();
    pos + ch.len_utf8()
}

pub(crate) fn copy_multi_text(core: &CodeEditorCore) -> String {
    let text = core.doc_snapshot().to_string();
    let li = LineIndex::build(&text);
    let (_, _, all) = all_selections_sorted(core, &text, &li);
    let eol = core.remembered_ending();
    let mut parts: Vec<&str> = Vec::with_capacity(all.len());
    for r in &all {
        parts.push(&text[r.start()..r.end()]);
    }
    parts.join(&eol)
}

pub(crate) fn paste_multi(
    core: &CodeEditorCore,
    contents: &str,
    fs: Option<&mut FontSystem>,
) -> bool {
    let text = core.doc_snapshot().to_string();
    let li = LineIndex::build(&text);
    let (_, _, all) = all_selections_sorted(core, &text, &li);
    if all.is_empty() {
        return false;
    }
    let eol = core.remembered_ending();
    let lf = contents.replace("\r\n", "\n").replace('\r', "\n");
    let raw_lines: Vec<&str> = lf.split('\n').collect();
    let reps: Vec<String> = if raw_lines.len() == all.len() && raw_lines.len() > 1 {
        raw_lines.iter().map(|s| (*s).to_owned()).collect()
    } else {
        let block = if eol == "\n" {
            lf
        } else {
            lf.replace('\n', &eol)
        };
        vec![block; all.len()]
    };
    apply_multi_edits(core, &all, &reps, fs).is_ok()
}

pub(crate) fn cut_multi(
    core: &CodeEditorCore,
    clipboard: &mut dyn EditorClipboard,
    fs: Option<&mut FontSystem>,
) -> bool {
    let joined = copy_multi_text(core);
    if joined.is_empty() {
        return false;
    }
    if !clipboard.write_confirmed(&joined) {
        return false;
    }
    let text = core.doc_snapshot().to_string();
    let li = LineIndex::build(&text);
    let (_, _, all) = all_selections_sorted(core, &text, &li);
    let reps = vec![String::new(); all.len()];
    apply_multi_edits(core, &all, &reps, fs).is_ok()
}

/// Handle a key event while `core.has_multi_cursor()` is true.
/// Returns `Some(output)` if consumed, `None` to fall through (e.g. `Ctrl+Z`,
/// `Ctrl+Y`, `Ctrl+A`, `Escape`, `Alt+Arrow*`, unhandled global chords).
pub(crate) fn handle_mc_key(
    core: &CodeEditorCore,
    fs: &mut FontSystem,
    key: EditorKey,
    text_payload: Option<&str>,
    modifiers: EditorModifiers,
    clipboard: &mut dyn EditorClipboard,
) -> Option<CoreOutput> {
    // Bubble history, select-all, and global app shortcuts.
    if modifiers.control() {
        if let EditorKey::Char(c) = key {
            match c {
                'c' | 'C' => {
                    let joined = copy_multi_text(core);
                    if !joined.is_empty() {
                        clipboard.write(&joined);
                    }
                    return Some(CoreOutput::default().captured());
                }
                'x' | 'X' => {
                    if core.is_readonly() {
                        return Some(CoreOutput::default().captured());
                    }
                    let changed = cut_multi(core, clipboard, Some(fs));
                    return Some(
                        CoreOutput {
                            text_changed: changed,
                            cursor_changed: changed,
                            ..CoreOutput::default()
                        }
                        .captured(),
                    );
                }
                'v' | 'V' => {
                    if core.is_readonly() {
                        return Some(CoreOutput::default().captured());
                    }
                    let changed = clipboard
                        .read()
                        .filter(|s| !s.is_empty())
                        .map_or(false, |s| paste_multi(core, &s, Some(fs)));
                    return Some(
                        CoreOutput {
                            text_changed: changed,
                            cursor_changed: changed,
                            ..CoreOutput::default()
                        }
                        .captured(),
                    );
                }
                _ => return None,
            }
        }
        if matches!(
            key,
            EditorKey::Up | EditorKey::Down | EditorKey::Left | EditorKey::Right | EditorKey::Tab
        ) {
            return None;
        }
    }
    if modifiers.alt() {
        return None;
    }

    let doc_text = core.doc_snapshot().to_string();
    let li = LineIndex::build(&doc_text);
    let tw = core.config().tab_width.max(1) as usize;
    let (_, _, all) = all_selections_sorted(core, &doc_text, &li);

    match key {
        EditorKey::Left | EditorKey::Right | EditorKey::Up | EditorKey::Down | EditorKey::Home | EditorKey::End => {
            let extend = modifiers.shift;
            let mut updated: Vec<SelectionRange> = Vec::with_capacity(all.len());
            for r in all {
                let new_head = match key {
                    EditorKey::Left => {
                        if !extend && !r.is_empty() {
                            r.start()
                        } else {
                            prev_grapheme_step(&doc_text, r.head)
                        }
                    }
                    EditorKey::Right => {
                        if !extend && !r.is_empty() {
                            r.end()
                        } else {
                            next_grapheme_step(&doc_text, r.head)
                        }
                    }
                    EditorKey::Home => {
                        let (l, _) = byte_to_line_col_0(&doc_text, &li, r.head);
                        line_content_slice(&doc_text, &li, l).0
                    }
                    EditorKey::End => {
                        let (l, _) = byte_to_line_col_0(&doc_text, &li, r.head);
                        line_content_slice(&doc_text, &li, l).1
                    }
                    EditorKey::Up | EditorKey::Down => {
                        let (l, c) = byte_to_line_col_0(&doc_text, &li, r.head);
                        let (ls, le) = line_content_slice(&doc_text, &li, l);
                        let vcol = r
                            .preferred_vcol
                            .unwrap_or_else(|| line_byte_to_vcol(&doc_text[ls..le], c, tw));
                        let target_l = if matches!(key, EditorKey::Up) {
                            l.saturating_sub(1)
                        } else {
                            (l + 1).min(li.line_count().saturating_sub(1))
                        };
                        let (tls, tle) = line_content_slice(&doc_text, &li, target_l);
                        tls + vcol_to_line_byte(&doc_text[tls..tle], vcol, tw)
                    }
                    _ => r.head,
                };
                let pref = match key {
                    EditorKey::Up | EditorKey::Down => {
                        let (l, c) = byte_to_line_col_0(&doc_text, &li, r.head);
                        let (ls, le) = line_content_slice(&doc_text, &li, l);
                        Some(
                            r.preferred_vcol
                                .unwrap_or_else(|| line_byte_to_vcol(&doc_text[ls..le], c, tw)),
                        )
                    }
                    _ => None,
                };
                updated.push(SelectionRange {
                    anchor: if extend { r.anchor } else { new_head },
                    head: new_head,
                    preferred_vcol: pref,
                });
            }
            let prim = updated[0];
            let sec = updated[1..].to_vec();
            let _ = apply_selections(core, &doc_text, &li, prim, sec);
            let mut mc = core.multi_cursors.lock().unwrap();
            mc.column_anchor = None;
            mc.column_head = None;
            Some(
                CoreOutput {
                    cursor_changed: true,
                    ..CoreOutput::default()
                }
                .captured(),
            )
        }
        EditorKey::Backspace => {
            if core.is_readonly() {
                return Some(CoreOutput::default().captured());
            }
            let mut del_ranges = Vec::with_capacity(all.len());
            for r in &all {
                if !r.is_empty() {
                    del_ranges.push(*r);
                } else {
                    let s = prev_grapheme_step(&doc_text, r.head);
                    del_ranges.push(SelectionRange::new(s, r.head));
                }
            }
            let reps = vec![String::new(); del_ranges.len()];
            let changed = apply_multi_edits(core, &del_ranges, &reps, Some(fs)).is_ok();
            Some(
                CoreOutput {
                    text_changed: changed,
                    cursor_changed: changed,
                    ..CoreOutput::default()
                }
                .captured(),
            )
        }
        EditorKey::Delete => {
            if core.is_readonly() {
                return Some(CoreOutput::default().captured());
            }
            let mut del_ranges = Vec::with_capacity(all.len());
            for r in &all {
                if !r.is_empty() {
                    del_ranges.push(*r);
                } else {
                    let e = next_grapheme_step(&doc_text, r.head);
                    del_ranges.push(SelectionRange::new(r.head, e));
                }
            }
            let reps = vec![String::new(); del_ranges.len()];
            let changed = apply_multi_edits(core, &del_ranges, &reps, Some(fs)).is_ok();
            Some(
                CoreOutput {
                    text_changed: changed,
                    cursor_changed: changed,
                    ..CoreOutput::default()
                }
                .captured(),
            )
        }
        EditorKey::Enter => {
            if core.is_readonly() {
                return Some(CoreOutput::default().captured());
            }
            let eol = core.remembered_ending();
            let reps = vec![eol; all.len()];
            let changed = apply_multi_edits(core, &all, &reps, Some(fs)).is_ok();
            Some(
                CoreOutput {
                    text_changed: changed,
                    cursor_changed: changed,
                    ..CoreOutput::default()
                }
                .captured(),
            )
        }
        EditorKey::Tab => {
            if core.is_readonly() {
                return Some(CoreOutput::default().captured());
            }
            let cfg = core.config();
            let pad = if cfg.insert_spaces {
                " ".repeat(cfg.tab_width.max(1) as usize)
            } else {
                "\t".to_owned()
            };
            let reps = vec![pad; all.len()];
            let changed = apply_multi_edits(core, &all, &reps, Some(fs)).is_ok();
            Some(
                CoreOutput {
                    text_changed: changed,
                    cursor_changed: changed,
                    ..CoreOutput::default()
                }
                .captured(),
            )
        }
        EditorKey::Char(c) if !modifiers.control() && !modifiers.logo => {
            if c.is_control() {
                return None;
            }
            if core.is_readonly() {
                return Some(CoreOutput::default().captured());
            }
            let inserted = text_payload
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| c.to_string());
            let reps = vec![inserted; all.len()];
            let changed = apply_multi_edits(core, &all, &reps, Some(fs)).is_ok();
            Some(
                CoreOutput {
                    text_changed: changed,
                    cursor_changed: changed,
                    ..CoreOutput::default()
                }
                .captured(),
            )
        }
        EditorKey::Other(_) => {
            let inserted = text_payload.filter(|t| !t.is_empty() && !t.chars().any(char::is_control))?;
            if core.is_readonly() {
                return Some(CoreOutput::default().captured());
            }
            let reps = vec![inserted.to_owned(); all.len()];
            let changed = apply_multi_edits(core, &all, &reps, Some(fs)).is_ok();
            Some(
                CoreOutput {
                    text_changed: changed,
                    cursor_changed: changed,
                    ..CoreOutput::default()
                }
                .captured(),
            )
        }
        _ => None,
    }
}

/// Snapshot of secondary selection byte ranges for `render.rs` and `mcp_server.rs`.
pub(crate) fn secondary_ranges_snapshot(core: &CodeEditorCore) -> Vec<SelectionRange> {
    core.multi_cursors.lock().unwrap().secondary.clone()
}

/// Collect line indices covered by ALL active selections (for `structure.rs`).
pub(super) fn selected_line_indices(core: &CodeEditorCore, text: &str, li: &LineIndex) -> Vec<usize> {
    let (_, _, all) = all_selections_sorted(core, text, li);
    let total = li.line_count().max(1);
    let mut lines = std::collections::BTreeSet::new();
    for r in all {
        let (sl, _) = byte_to_line_col_0(text, li, r.start());
        let (mut el, ec) = byte_to_line_col_0(text, li, r.end());
        if !r.is_empty() && el > sl && ec == 0 {
            el = el.saturating_sub(1);
        }
        for l in sl.min(total - 1)..=el.min(total - 1) {
            lines.insert(l);
        }
    }
    lines.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::ui::code_editor::core::{
        m5, normalize_payload_key, CodeEditorConfig, EditorInput, NullClipboard, CODE_EDITORS,
    };

    struct MemClipboard {
        text: Option<String>,
        confirm: bool,
    }

    impl EditorClipboard for MemClipboard {
        fn read(&mut self) -> Option<String> {
            self.text.clone()
        }
        fn write(&mut self, text: &str) {
            self.text = Some(text.to_owned());
        }
        fn write_confirmed(&mut self, text: &str) -> bool {
            if self.confirm {
                self.text = Some(text.to_owned());
                true
            } else {
                false
            }
        }
    }

    fn open_mc_doc(key: &str, doc_id: i64, gen: i64, text: &str) -> Arc<CodeEditorCore> {
        let mut fs = FontSystem::new();
        let cfg = CodeEditorConfig {
            lang: "rust".into(),
            insert_spaces: true,
            tab_width: 4,
            ..CodeEditorConfig::default()
        };
        let norm = normalize_payload_key(key);
        let core = Arc::new(CodeEditorCore::new(&norm, cfg, &mut fs));
        core.set_text(text, &mut fs);
        core.set_focused(true);
        CODE_EDITORS.lock().unwrap().insert(norm, core.clone());
        let meta = json!({"doc_id": doc_id, "gen": gen, "path": ""}).to_string();
        assert!(m5::document_open(key, &meta));
        core
    }

    fn call(key: &str, req: Value) -> Value {
        let raw = super::super::search::execute(key, &req.to_string());
        serde_json::from_str(&raw).expect("valid json reply")
    }

    #[test]
    fn m7_mc_column_select_cjk_emoji_tab_and_short_lines() {
        let _g = super::super::REGISTRY_TEST_LOCK.lock().unwrap();
        let key = "m7-mc-col-unicode";
        let orig = "中文ab\n😀😀cd\n\txy\n1\n";
        let core = open_mc_doc(key, 201, 1, orig);

        // Select visual columns [4, 6) across lines 0..=3:
        // "中文ab" -> "ab", "😀😀cd" -> "cd", "\txy" -> "xy", "1" -> "" (clamped)
        let r = call(
            key,
            json!({"v":1,"action":"mc_column_select","doc_id":201,"gen":1,"start_line":0,"start_vcol":4,"end_line":3,"end_vcol":6}),
        );
        assert_eq!(r["status"], "ok");
        assert_eq!(r["cursor_count"], 4);

        let mut fs = FontSystem::new();
        let mut clip = NullClipboard;
        let out = core.handle_input(
            &mut fs,
            EditorInput::KeyPressed {
                key: EditorKey::Char('X'),
                text: Some("X".into()),
                modifiers: EditorModifiers::none(),
            },
            &mut clip,
        );
        assert!(out.text_changed);
        assert_eq!(core.text(), "中文X\n😀😀X\n\tX\n1X\n");

        // Single undo restores every byte cleanly.
        assert!(super::super::shared_doc::execute_shared_history(&core, false, Some(&mut fs)));
        assert_eq!(core.text(), orig);
        let _ = m5::document_close(key);
    }

    #[test]
    fn m7_mc_257_occurrences_type_delete_paste_and_single_undo_redo() {
        let _g = super::super::REGISTRY_TEST_LOCK.lock().unwrap();
        let key = "m7-mc-257";
        let orig = (0..257).map(|i| format!("tok_{i}=foo;\r\n")).collect::<String>();
        let core = open_mc_doc(key, 202, 1, &orig);

        // Place cursor inside first "foo" (byte offset of "foo" in "tok_0=foo;").
        let li = LineIndex::build(&orig);
        let foo_pos = orig.find("foo").unwrap();
        let _ = apply_selections(
            &core,
            &orig,
            &li,
            SelectionRange::new(foo_pos, foo_pos + 3),
            Vec::new(),
        );
        let r = call(key, json!({"v":1,"action":"mc_select_all","doc_id":202,"gen":1}));
        assert_eq!(r["status"], "ok");
        assert_eq!(r["cursor_count"], 257);

        let mut fs = FontSystem::new();
        let mut clip = MemClipboard {
            text: Some("BAR".into()),
            confirm: true,
        };
        // Paste replaces all 257 occurrences in ONE step with exact CRLF preserved.
        let out = core.handle_input(
            &mut fs,
            EditorInput::KeyPressed {
                key: EditorKey::Char('v'),
                text: None,
                modifiers: EditorModifiers {
                    control: true,
                    ..EditorModifiers::none()
                },
            },
            &mut clip,
        );
        assert!(out.text_changed);
        let after_paste = core.text();
        assert_eq!(after_paste.matches("BAR").count(), 257);
        assert_eq!(after_paste.matches("\r\n").count(), 257);
        assert_eq!(after_paste.matches("foo").count(), 0);

        // Single undo reverts ALL 257 back to original CRLF bytes.
        assert!(super::super::shared_doc::execute_shared_history(&core, false, Some(&mut fs)));
        assert_eq!(core.text(), orig);

        // Single redo reapplies ALL 257!
        assert!(super::super::shared_doc::execute_shared_history(&core, true, Some(&mut fs)));
        assert_eq!(core.text(), after_paste);

        let _ = m5::document_close(key);
    }

    #[test]
    fn m7_mc_overlap_dedup_normalization_and_stale_revision_reject() {
        let _g = super::super::REGISTRY_TEST_LOCK.lock().unwrap();
        let key = "m7-mc-norm";
        let orig = "abcdef\n";
        let core = open_mc_doc(key, 203, 1, orig);

        let (p, s) = normalize_selections(
            orig,
            SelectionRange::new(1, 4),
            &[
                SelectionRange::new(3, 5),
                SelectionRange::new(1, 4),
                SelectionRange::caret(2),
            ],
        );
        assert_eq!((p.start(), p.end()), (1, 5));
        assert!(s.is_empty());

        // Overlapping batch edit is rejected with zero mutation.
        let mut fs = FontSystem::new();
        let rev0 = core.revision();
        let err = apply_multi_edits(
            &core,
            &[SelectionRange::new(0, 3), SelectionRange::new(2, 5)],
            &["X".into(), "Y".into()],
            Some(&mut fs),
        );
        assert_eq!(err, Err("overlapping_edits"));
        assert_eq!(core.revision(), rev0);
        assert_eq!(core.text(), orig);

        // Stale revision rejected cleanly.
        let r = call(
            key,
            json!({"v":1,"action":"mc_add_below","doc_id":203,"gen":1,"expected_revision":rev0 + 99}),
        );
        assert_eq!(r["status"], "rejected");
        assert_eq!(r["code"], "stale_revision");
        let _ = m5::document_close(key);
    }

    #[test]
    fn m7_mc_multiline_paste_distribute_vs_replicate_and_confirmed_cut() {
        let _g = super::super::REGISTRY_TEST_LOCK.lock().unwrap();
        let key = "m7-mc-paste-cut";
        let orig = "aa\nbb\ncc\n";
        let core = open_mc_doc(key, 204, 1, orig);
        let li = LineIndex::build(orig);
        let _ = apply_selections(
            &core,
            orig,
            &li,
            SelectionRange::new(0, 2),
            vec![SelectionRange::new(3, 5), SelectionRange::new(6, 8)],
        );

        let mut fs = FontSystem::new();
        // 3 lines == 3 cursors -> distribute one line per cursor.
        assert!(paste_multi(&core, "X1\nX2\nX3", Some(&mut fs)));
        assert_eq!(core.text(), "X1\nX2\nX3\n");

        // Unconfirmed cut leaves text intact.
        let li2 = LineIndex::build(&core.text());
        let t2 = core.text();
        let _ = apply_selections(
            &core,
            &t2,
            &li2,
            SelectionRange::new(0, 2),
            vec![SelectionRange::new(3, 5), SelectionRange::new(6, 8)],
        );
        let mut fail_clip = MemClipboard {
            text: None,
            confirm: false,
        };
        assert!(!cut_multi(&core, &mut fail_clip, Some(&mut fs)));
        assert_eq!(core.text(), "X1\nX2\nX3\n");

        // Confirmed cut captures joined selections and deletes all 3.
        let mut ok_clip = MemClipboard {
            text: None,
            confirm: true,
        };
        assert!(cut_multi(&core, &mut ok_clip, Some(&mut fs)));
        assert_eq!(ok_clip.text.as_deref(), Some("X1\nX2\nX3"));
        assert_eq!(core.text(), "\n\n\n");

        // 2 lines != 3 cursors -> replicate full block at every cursor.
        assert!(paste_multi(&core, "P\nQ", Some(&mut fs)));
        assert_eq!(core.text(), "P\nQ\nP\nQ\nP\nQ\n");

        let _ = m5::document_close(key);
    }

    #[test]
    fn m7_mc_ime_commit_primary_only_no_duplicate_across_cursors() {
        let _g = super::super::REGISTRY_TEST_LOCK.lock().unwrap();
        let key = "m7-mc-ime";
        let orig = "a\nb\nc\n";
        let core = open_mc_doc(key, 205, 1, orig);
        let li = LineIndex::build(orig);
        let _ = apply_selections(
            &core,
            orig,
            &li,
            SelectionRange::caret(1),
            vec![SelectionRange::caret(3), SelectionRange::caret(5)],
        );

        let mut fs = FontSystem::new();
        let mut clip = NullClipboard;
        let out = core.handle_input(
            &mut fs,
            EditorInput::ImeCommit("中".into()),
            &mut clip,
        );
        assert!(out.text_changed);
        // Committed ONLY at primary cursor (line 0 end), secondary remapped cleanly!
        assert_eq!(core.text(), "a中\nb\nc\n");
        assert_eq!(core.cursor_count(), 3);
        let _ = m5::document_close(key);
    }

    #[test]
    fn m7_mc_shared_doc_sibling_syncs_text_only_and_line_edit_multi_lines() {
        let _g = super::super::REGISTRY_TEST_LOCK.lock().unwrap();
        let pkey = "m7-mc-sd-p";
        let skey = "m7-mc-sd-s";
        let orig = "let a = 1;\nlet b = 2;\nlet c = 3;\n";
        let c1 = open_mc_doc(pkey, 206, 1, orig);
        let rb = call(
            skey,
            json!({"v":1,"action":"view_bind","doc_key":pkey,"view_key":skey,"doc_id":206,"gen":1}),
        );
        assert_eq!(rb["status"], "ok");
        let vid2 = rb["view_id"].as_u64().unwrap();
        let c2 = CODE_EDITORS
            .lock()
            .unwrap()
            .get(&normalize_payload_key(skey))
            .cloned()
            .unwrap();

        // Put 3 cursors on lines 0, 1, 2 in primary; sibling stays single-cursor!
        let li = LineIndex::build(orig);
        let _ = apply_selections(
            &c1,
            orig,
            &li,
            SelectionRange::caret(0),
            vec![SelectionRange::caret(11), SelectionRange::caret(22)],
        );
        assert_eq!(c1.cursor_count(), 3);
        assert_eq!(c2.cursor_count(), 1);

        // Toggle comment across all 3 lines in one atomic step.
        let r_cm = call(
            pkey,
            json!({"v":1,"action":"line_edit","op":"toggle_comment","lang":"rust","doc_id":206,"gen":1}),
        );
        assert_eq!(r_cm["status"], "ok");
        let expected = "// let a = 1;\n// let b = 2;\n// let c = 3;\n";
        assert_eq!(c1.text(), expected);
        assert_eq!(c2.text(), expected);
        assert_eq!(c2.cursor_count(), 1);

        // Cross-view single undo from sibling reverts all 3 lines!
        let mut fs = FontSystem::new();
        assert!(super::super::shared_doc::execute_shared_history(&c2, false, Some(&mut fs)));
        assert_eq!(c1.text(), orig);
        assert_eq!(c2.text(), orig);

        let _ = call(skey, json!({"v":1,"action":"view_unbind","view_id":vid2}));
        let _ = m5::document_close(pkey);
    }

    #[test]
    fn m7_mc_crlf_single_view_undo_redo() {
        let _g = super::super::REGISTRY_TEST_LOCK.lock().unwrap();
        let key = "m7-mc-crlf-sv";
        let orig = "r1=foo\r\nr2=foo\r\nr3=foo\r\n";
        let core = open_mc_doc(key, 207, 1, orig);
        let li = LineIndex::build(orig);
        let _ = apply_selections(&core, orig, &li, SelectionRange::new(3, 6), vec![]);

        let r = call(
            key,
            json!({"v":1,"action":"mc_select_all","doc_id":207,"gen":1}),
        );
        assert_eq!(r["status"], "ok");
        assert_eq!(r["cursor_count"], 3);

        let mut fs = FontSystem::new();
        let mut clip = NullClipboard;
        core.handle_input(
            &mut fs,
            EditorInput::KeyPressed {
                key: EditorKey::Char('X'),
                text: Some("X".into()),
                modifiers: EditorModifiers::none(),
            },
            &mut clip,
        );
        let expected = "r1=X\r\nr2=X\r\nr3=X\r\n";
        assert_eq!(core.text(), expected);

        let ctrl = EditorModifiers {
            control: true,
            shift: false,
            alt: false,
            logo: false,
        };
        core.handle_input(
            &mut fs,
            EditorInput::KeyPressed {
                key: EditorKey::Char('z'),
                text: None,
                modifiers: ctrl,
            },
            &mut clip,
        );
        assert_eq!(core.text(), orig);

        core.handle_input(
            &mut fs,
            EditorInput::KeyPressed {
                key: EditorKey::Char('y'),
                text: None,
                modifiers: ctrl,
            },
            &mut clip,
        );
        assert_eq!(core.text(), expected);

        let _ = m5::document_close(key);
    }
}
