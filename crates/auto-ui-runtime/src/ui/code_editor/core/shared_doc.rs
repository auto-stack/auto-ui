//! PLAN-041 (M7): Shared document identity (`SharedDoc`) decoupled from
//! per-view state (caret, selection, scroll, folds, search session, IME
//! preedit, focus).
//!
//! Single-view editors remain in `shared_mode = false` so existing `ViEditor`
//! undo/IME behavior is unchanged, while mirroring edits into `SharedDoc`
//! history so binding a second view immediately exposes prior edits for
//! cross-view undo/redo.
//!
//! Strict lock order: callers MUST drop `core.editor` and `core.doc` guards
//! before invoking `notify_shared_edit`, `notify_shared_rewrite`, or
//! `execute_shared_history`.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use cosmic_text::{Attrs, Cursor, Edit, FontSystem, Selection, Shaping};
use serde_json::{json, Value};

use super::search::{base_reply, json_i64_pub, json_req_id_pub, json_str, json_u64_pub, LineIndex};
use super::{
    ensure_font_system_call, m5, mono_family, normalize_payload_key, with_font_system,
    CodeEditorCore, TextDelta, CODE_EDITORS,
};

const MAX_CHANGELOG_LEN: usize = 4096;
const MAX_HISTORY_LEN: usize = 1024;

static NEXT_VIEW_ID: AtomicU64 = AtomicU64::new(1);

lazy_static::lazy_static! {
    static ref SHARED_DOCS: Mutex<HashMap<String, Arc<SharedDoc>>> =
        Mutex::new(HashMap::new());
    static ref VIEW_TO_DOC: Mutex<HashMap<String, String>> =
        Mutex::new(HashMap::new());
    static ref RELEASED_VIEW_IDS: Mutex<HashSet<u64>> =
        Mutex::new(HashSet::new());
}

#[derive(Clone, Debug)]
struct HistoryEntry {
    start: usize,
    end: usize,
    deleted: String,
    inserted: String,
    rev_after: u64,
}

#[derive(Default)]
struct SharedHistory {
    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
    shared_mode: bool,
}

#[derive(Clone, Debug)]
struct VersionedDelta {
    rev: u64,
    delta: TextDelta,
    origin_view_id: u64,
}

struct BoundView {
    view_id: u64,
    core: Weak<CodeEditorCore>,
}

pub(crate) struct SharedDoc {
    pub(crate) doc_key: String,
    history: Mutex<SharedHistory>,
    changelog: Mutex<Vec<VersionedDelta>>,
    views: Mutex<HashMap<String, BoundView>>,
    revision: AtomicU64,
}

impl SharedDoc {
    fn new(doc_key: String, revision: u64) -> Self {
        Self {
            doc_key,
            history: Mutex::new(SharedHistory::default()),
            changelog: Mutex::new(Vec::new()),
            views: Mutex::new(HashMap::new()),
            revision: AtomicU64::new(revision),
        }
    }

    pub(crate) fn is_shared_mode(&self) -> bool {
        self.history.lock().unwrap().shared_mode
    }

    pub(crate) fn view_count(&self) -> usize {
        self.views
            .lock()
            .unwrap()
            .values()
            .filter(|v| v.core.upgrade().is_some())
            .count()
    }

    pub(crate) fn history_depths(&self) -> (usize, usize) {
        let h = self.history.lock().unwrap();
        (h.undo_stack.len(), h.redo_stack.len())
    }

    fn live_siblings(&self, exclude_norm_key: &str) -> Vec<Arc<CodeEditorCore>> {
        self.views
            .lock()
            .unwrap()
            .iter()
            .filter(|(k, _)| k.as_str() != exclude_norm_key)
            .filter_map(|(_, v)| v.core.upgrade())
            .filter(|c| !c.is_released())
            .collect()
    }

    fn first_live_view(&self) -> Option<Arc<CodeEditorCore>> {
        self.views
            .lock()
            .unwrap()
            .values()
            .filter_map(|v| v.core.upgrade())
            .find(|c| !c.is_released())
    }
}

fn alloc_view_id() -> u64 {
    NEXT_VIEW_ID.fetch_add(1, Ordering::Relaxed)
}

pub(crate) fn is_view_released(view_id: u64) -> bool {
    view_id != 0 && RELEASED_VIEW_IDS.lock().unwrap().contains(&view_id)
}

/// Map any view key (primary or secondary) to its canonical document key.
pub(crate) fn resolve_doc_key(key: &str) -> String {
    let norm = normalize_payload_key(key);
    VIEW_TO_DOC
        .lock()
        .unwrap()
        .get(&norm)
        .cloned()
        .unwrap_or(norm)
}

/// Return the live `CodeEditorCore` for `key`, falling back to any surviving
/// bound view when `key` is a canonical `doc_key` whose original primary view
/// has been closed.
pub(crate) fn resolve_doc_core(key: &str) -> Option<Arc<CodeEditorCore>> {
    let norm = normalize_payload_key(key);
    if let Some(core) = CODE_EDITORS.lock().unwrap().get(&norm).cloned() {
        if !core.is_released() {
            return Some(core);
        }
    }
    let doc_key = resolve_doc_key(&norm);
    let sd = SHARED_DOCS.lock().unwrap().get(&doc_key).cloned()?;
    sd.first_live_view()
}

pub(crate) fn view_stats_for_key(key: &str) -> (String, u64, usize, bool) {
    let norm = normalize_payload_key(key);
    let doc_key = resolve_doc_key(&norm);
    let sd = SHARED_DOCS.lock().unwrap().get(&doc_key).cloned();
    let view_id = resolve_doc_core(&norm).map(|c| c.view_id()).unwrap_or(0);
    match sd {
        Some(sd) => {
            let count = sd.view_count();
            let shared = sd.is_shared_mode() && count > 1;
            (doc_key, view_id, count, shared)
        }
        None => (doc_key, view_id, if view_id != 0 { 1 } else { 0 }, false),
    }
}

/// Attach a `SharedDoc` to a newly opened primary document core (idempotent).
pub(crate) fn ensure_doc_for_primary(doc_key: &str, core: &Arc<CodeEditorCore>) -> Arc<SharedDoc> {
    let norm = normalize_payload_key(doc_key);
    let vid = if core.view_id() == 0 {
        let id = alloc_view_id();
        core.set_view_id(id);
        id
    } else {
        core.view_id()
    };
    let sd = {
        let mut docs = SHARED_DOCS.lock().unwrap();
        docs.entry(norm.clone())
            .or_insert_with(|| Arc::new(SharedDoc::new(norm.clone(), core.revision())))
            .clone()
    };
    core.set_shared_doc(Some(sd.clone()));
    sd.views.lock().unwrap().insert(
        norm.clone(),
        BoundView {
            view_id: vid,
            core: Arc::downgrade(core),
        },
    );
    VIEW_TO_DOC.lock().unwrap().insert(norm, sd.doc_key.clone());
    sd
}

/// Reset history and changelog on a document core when reused for a new doc generation.
pub(crate) fn reset_doc_for_new_generation(doc_key: &str, core: &Arc<CodeEditorCore>) {
    let norm = normalize_payload_key(doc_key);
    let sd = ensure_doc_for_primary(&norm, core);
    {
        let mut h = sd.history.lock().unwrap();
        h.undo_stack.clear();
        h.redo_stack.clear();
    }
    sd.changelog.lock().unwrap().clear();
    sd.revision.store(core.revision(), Ordering::Relaxed);
}

/// Byte offset remapping across a single splice `[start, end) -> replacement[0..new_len]`.
pub(crate) fn remap_byte_offset(pos: usize, start: usize, end: usize, new_len: usize) -> usize {
    if pos < start {
        pos
    } else if pos == start {
        if start == end {
            start + new_len
        } else {
            pos
        }
    } else if pos < end {
        start
    } else {
        ((pos as isize) + (new_len as isize - (end - start) as isize)).max(0) as usize
    }
}

fn count_newlines(s: &str) -> usize {
    let bytes = s.as_bytes();
    let mut n = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            n += 1;
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2;
            } else {
                i += 1;
            }
        } else if bytes[i] == b'\n' {
            n += 1;
            i += 1;
        } else {
            i += 1;
        }
    }
    n
}

fn cursor_to_byte(text: &str, li: &LineIndex, cur: Cursor) -> usize {
    let ls = li.line_start(cur.line);
    let le = li.line_end(text, cur.line);
    let max_idx = le.saturating_sub(ls);
    let mut idx = cur.index.min(max_idx);
    let abs = (ls + idx).min(text.len());
    let mut fixed = abs;
    while fixed > ls && !text.is_char_boundary(fixed) {
        fixed -= 1;
        idx = fixed.saturating_sub(ls);
    }
    ls + idx
}

fn byte_to_cursor_in_text(text: &str, li: &LineIndex, byte: usize) -> Cursor {
    let mut b = byte.min(text.len());
    while b > 0 && !text.is_char_boundary(b) {
        b -= 1;
    }
    let (line, col) = li.byte_to_line_col(text, b);
    Cursor::new(line, col)
}

fn apply_text_to_buffer(core: &CodeEditorCore, new_text: &str, fs: &mut FontSystem) {
    let attrs = Attrs::new().family(mono_family());
    let (w, h) = {
        let info = core.layout_info.lock().unwrap();
        let w = if info.text.w > 1.0 { info.text.w } else { 800.0 };
        let h = if info.viewport_h > 1.0 { info.viewport_h } else { 600.0 };
        (w, h)
    };
    let mut editor = core.editor_lock();
    editor.with_buffer_mut(|b| {
        b.set_size(font_system_ref(fs), Some(w), Some(h));
        b.set_text(font_system_ref(fs), new_text, &attrs, Shaping::Advanced, None);
        b.shape_until_scroll(font_system_ref(fs), false);
        b.set_redraw(true);
    });
}

#[inline]
fn font_system_ref(fs: &mut FontSystem) -> &mut FontSystem {
    fs
}

fn splice_single_line_in_buffer(
    core: &CodeEditorCore,
    line_idx: usize,
    old_col: usize,
    old_col_end: usize,
    replacement: &str,
    fs: &mut FontSystem,
) -> bool {
    let mut editor = core.editor_lock();
    let ok = editor.with_buffer(|b| {
        b.lines.get(line_idx).map_or(false, |l| {
            let t = l.text();
            old_col <= old_col_end
                && old_col_end <= t.len()
                && t.is_char_boundary(old_col)
                && t.is_char_boundary(old_col_end)
        })
    });
    if !ok {
        return false;
    }
    let _ = editor.finish_change();
    editor.set_selection(Selection::None);
    editor.start_change();
    if old_col < old_col_end {
        editor.delete_range(Cursor::new(line_idx, old_col), Cursor::new(line_idx, old_col_end));
    }
    editor.set_cursor(Cursor::new(line_idx, old_col));
    if !replacement.is_empty() {
        editor.insert_string(replacement, None);
    }
    let _ = editor.finish_change();
    editor.with_buffer_mut(|b| {
        b.shape_until_scroll(fs, false);
        b.set_redraw(true);
    });
    true
}

/// Apply a byte-range splice `[start, end) -> replacement` to a sibling view
/// without mutating `external_dirty` or re-entering `notify_shared_edit`.
fn apply_byte_span_to_sibling(
    sibling: &CodeEditorCore,
    start: usize,
    end: usize,
    deleted: &str,
    replacement: &str,
    new_rev: u64,
    fs: &mut FontSystem,
) {
    let (old_text, old_end_valid) = {
        let doc = sibling.doc.lock().unwrap();
        let txt = doc.to_string();
        let ok = start <= end && end <= txt.len() && txt.is_char_boundary(start) && txt.is_char_boundary(end);
        (txt, ok)
    };
    if !old_end_valid {
        return;
    }

    let old_li = LineIndex::build(&old_text);
    let (pre_anchor_byte, pre_caret_byte, has_sel, pre_scroll_line) = {
        let editor = sibling.editor_lock();
        let caret = editor.cursor();
        let (anchor, has_sel) = match editor.selection() {
            Selection::Normal(a) | Selection::Line(a) | Selection::Word(a) => (a, true),
            Selection::None => (caret, false),
        };
        let scroll_line = editor.with_buffer(|b| b.scroll().line);
        (
            cursor_to_byte(&old_text, &old_li, anchor),
            cursor_to_byte(&old_text, &old_li, caret),
            has_sel,
            scroll_line,
        )
    };

    let edit_start_line = old_li.byte_to_line_col(&old_text, start).0;
    let edit_end_line = old_li.byte_to_line_col(&old_text, end).0;
    let deleted_lines = count_newlines(deleted);
    let inserted_lines = count_newlines(replacement);
    let line_delta = inserted_lines as isize - deleted_lines as isize;

    let new_anchor_byte = remap_byte_offset(pre_anchor_byte, start, end, replacement.len());
    let new_caret_byte = remap_byte_offset(pre_caret_byte, start, end, replacement.len());

    let mut new_text = String::with_capacity(old_text.len() - (end - start) + replacement.len());
    new_text.push_str(&old_text[..start]);
    new_text.push_str(replacement);
    new_text.push_str(&old_text[end..]);

    let fast_single_line = deleted_lines == 0
        && inserted_lines == 0
        && !deleted.contains('\r')
        && !deleted.contains('\n')
        && !replacement.contains('\r')
        && !replacement.contains('\n')
        && !sibling.is_paged();
    let did_fast = if fast_single_line {
        let (sl, sc) = old_li.byte_to_line_col(&old_text, start);
        let (_, ec) = old_li.byte_to_line_col(&old_text, end);
        splice_single_line_in_buffer(sibling, sl, sc, ec, replacement, fs)
    } else {
        false
    };
    if !did_fast {
        apply_text_to_buffer(sibling, &new_text, fs);
    }

    sibling.doc.lock().unwrap().replace_bytes(start, end, replacement);
    sibling.revision.store(new_rev, Ordering::Relaxed);
    sibling.note_text_ending(&new_text);
    sibling.push_delta(TextDelta {
        start,
        end,
        replacement: replacement.to_owned(),
    });
    sibling.ape_diagnostics.lock().unwrap().clear();

    // Remap folds independently on this sibling view.
    if line_delta != 0 || edit_start_line != edit_end_line {
        let mut folds = sibling.folds.lock().unwrap();
        let old_folds: Vec<usize> = folds.iter().copied().collect();
        folds.clear();
        for f_line in old_folds {
            if f_line < edit_start_line {
                folds.insert(f_line);
            } else if f_line > edit_end_line {
                let shifted = (f_line as isize + line_delta).max(0) as usize;
                folds.insert(shifted);
            }
        }
    }

    // Restore remapped caret, selection, and scroll line.
    let new_li = LineIndex::build(&new_text);
    let new_anchor = byte_to_cursor_in_text(&new_text, &new_li, new_anchor_byte);
    let new_caret = byte_to_cursor_in_text(&new_text, &new_li, new_caret_byte);
    let new_scroll_line = if edit_start_line < pre_scroll_line && line_delta != 0 {
        (pre_scroll_line as isize + line_delta).max(0) as usize
    } else {
        pre_scroll_line
    };
    {
        let mut editor = sibling.editor_lock();
        if has_sel && new_anchor != new_caret {
            editor.set_selection(Selection::Normal(new_anchor));
        } else {
            editor.set_selection(Selection::None);
        }
        editor.set_cursor(new_caret);
        editor.with_buffer_mut(|b| {
            let mut s = b.scroll();
            let max_line = b.lines.len().saturating_sub(1);
            s.line = new_scroll_line.min(max_line);
            b.set_scroll(s);
            b.set_redraw(true);
        });
    }
    sibling.invalidate_fold_regions_cache();
    super::multi_cursor::remap_secondary_after_edit(sibling, start, end, replacement.len());
}

/// Notify the `SharedDoc` after `origin` has already updated its own `doc`
/// Rope and `Buffer` (and dropped both locks!).
pub(crate) fn notify_shared_edit(
    origin: &CodeEditorCore,
    start: usize,
    end: usize,
    deleted: String,
    replacement: &str,
    new_rev: u64,
    record_history: bool,
    fs: Option<&mut FontSystem>,
) {
    let Some(sd) = origin.shared_doc() else {
        return;
    };
    if record_history {
        let mut h = sd.history.lock().unwrap();
        h.undo_stack.push(HistoryEntry {
            start,
            end,
            deleted: deleted.clone(),
            inserted: replacement.to_owned(),
            rev_after: new_rev,
        });
        if h.undo_stack.len() > MAX_HISTORY_LEN {
            let drop_n = h.undo_stack.len() - MAX_HISTORY_LEN;
            h.undo_stack.drain(0..drop_n);
        }
        h.redo_stack.clear();
    }
    {
        let mut log = sd.changelog.lock().unwrap();
        log.push(VersionedDelta {
            rev: new_rev,
            delta: TextDelta {
                start,
                end,
                replacement: replacement.to_owned(),
            },
            origin_view_id: origin.view_id(),
        });
        if log.len() > MAX_CHANGELOG_LEN {
            let drop_n = log.len() - MAX_CHANGELOG_LEN;
            log.drain(0..drop_n);
        }
    }
    sd.revision.store(new_rev, Ordering::Relaxed);

    let origin_norm = normalize_payload_key(&origin.key);
    let siblings = sd.live_siblings(&origin_norm);
    if siblings.is_empty() {
        return;
    }
    if let Some(fs) = fs {
        for sib in &siblings {
            apply_byte_span_to_sibling(sib, start, end, &deleted, replacement, new_rev, fs);
        }
    } else {
        ensure_font_system_call();
        with_font_system(|fs| {
            for sib in &siblings {
                apply_byte_span_to_sibling(sib, start, end, &deleted, replacement, new_rev, fs);
            }
        });
    }
}

/// Mirror a single-view `ViEditor` undo/redo step into `SharedDoc` history so
/// binding a second view afterwards keeps the full history stack accurate.
pub(crate) fn mirror_single_view_history(origin: &CodeEditorCore, redo: bool) {
    let Some(sd) = origin.shared_doc() else {
        return;
    };
    let mut h = sd.history.lock().unwrap();
    if h.shared_mode {
        return;
    }
    if redo {
        if let Some(entry) = h.redo_stack.pop() {
            h.undo_stack.push(entry);
        }
    } else if let Some(entry) = h.undo_stack.pop() {
        h.redo_stack.push(entry);
    }
}

/// Notify all sibling views after a wholesale document rewrite (load/set_text/draft restore).
pub(crate) fn notify_shared_rewrite(
    origin: &CodeEditorCore,
    new_text: &str,
    new_rev: u64,
    fs: Option<&mut FontSystem>,
) {
    let Some(sd) = origin.shared_doc() else {
        return;
    };
    {
        let mut h = sd.history.lock().unwrap();
        h.undo_stack.clear();
        h.redo_stack.clear();
    }
    sd.changelog.lock().unwrap().clear();
    sd.revision.store(new_rev, Ordering::Relaxed);

    let origin_norm = normalize_payload_key(&origin.key);
    let siblings = sd.live_siblings(&origin_norm);
    if siblings.is_empty() {
        return;
    }
    let apply_all = |fs: &mut FontSystem| {
        for sib in &siblings {
            apply_text_to_buffer(sib, new_text, fs);
            *sib.doc.lock().unwrap() = super::rope::Rope::from_str(new_text);
            *sib.paged.lock().unwrap() = None;
            sib.note_text_ending(new_text);
            sib.revision.store(new_rev, Ordering::Relaxed);
            sib.folds.lock().unwrap().clear();
            sib.invalidate_fold_regions_cache();
            sib.clear_search_session();
            let mut editor = sib.editor_lock();
            editor.set_selection(Selection::None);
            editor.set_cursor(Cursor::new(0, 0));
            editor.with_buffer_mut(|b| {
                let mut s = b.scroll();
                s.line = 0;
                s.vertical = 0.0;
                b.set_scroll(s);
                b.set_redraw(true);
            });
        }
    };
    if let Some(fs) = fs {
        apply_all(fs);
    } else {
        ensure_font_system_call();
        with_font_system(apply_all);
    }
}

/// Shared cross-view undo (`redo = false`) or redo (`redo = true`).
/// Returns `true` if a history step was applied.
pub(crate) fn execute_shared_history(
    origin: &CodeEditorCore,
    redo: bool,
    mut fs: Option<&mut FontSystem>,
) -> bool {
    let Some(sd) = origin.shared_doc() else {
        return false;
    };
    let entry = {
        let mut h = sd.history.lock().unwrap();
        if redo {
            h.redo_stack.pop()
        } else {
            h.undo_stack.pop()
        }
    };
    let Some(entry) = entry else {
        return false;
    };

    let (apply_start, apply_end, deleted_now, replacement_now) = if redo {
        (
            entry.start,
            entry.end,
            entry.deleted.as_str(),
            entry.inserted.as_str(),
        )
    } else {
        (
            entry.start,
            entry.start + entry.inserted.len(),
            entry.inserted.as_str(),
            entry.deleted.as_str(),
        )
    };

    let old_text = origin.doc.lock().unwrap().to_string();
    if apply_start > apply_end
        || apply_end > old_text.len()
        || !old_text.is_char_boundary(apply_start)
        || !old_text.is_char_boundary(apply_end)
    {
        return false;
    }

    let mut new_text =
        String::with_capacity(old_text.len() - (apply_end - apply_start) + replacement_now.len());
    new_text.push_str(&old_text[..apply_start]);
    new_text.push_str(replacement_now);
    new_text.push_str(&old_text[apply_end..]);

    let apply_origin = |fs: &mut FontSystem| {
        let deleted_lines = count_newlines(deleted_now);
        let inserted_lines = count_newlines(replacement_now);
        let fast_single = deleted_lines == 0
            && inserted_lines == 0
            && !deleted_now.contains('\r')
            && !deleted_now.contains('\n')
            && !replacement_now.contains('\r')
            && !replacement_now.contains('\n')
            && !origin.is_paged();
        let did_fast = if fast_single {
            let old_li = LineIndex::build(&old_text);
            let (sl, sc) = old_li.byte_to_line_col(&old_text, apply_start);
            let (_, ec) = old_li.byte_to_line_col(&old_text, apply_end);
            splice_single_line_in_buffer(origin, sl, sc, ec, replacement_now, fs)
        } else {
            false
        };
        if !did_fast {
            apply_text_to_buffer(origin, &new_text, fs);
        }
    };
    if let Some(fs_ref) = fs.as_deref_mut() {
        apply_origin(fs_ref);
    } else {
        ensure_font_system_call();
        with_font_system(apply_origin);
    }

    origin
        .doc
        .lock()
        .unwrap()
        .replace_bytes(apply_start, apply_end, replacement_now);
    let new_rev = origin.revision.fetch_add(1, Ordering::Relaxed) + 1;
    origin.note_text_ending(&new_text);
    origin.push_delta(TextDelta {
        start: apply_start,
        end: apply_end,
        replacement: replacement_now.to_owned(),
    });
    origin.ape_diagnostics.lock().unwrap().clear();
    origin.invalidate_fold_regions_cache();

    // Place origin caret cleanly at the end of the restored/reapplied span.
    let new_li = LineIndex::build(&new_text);
    let caret_byte = (apply_start + replacement_now.len()).min(new_text.len());
    let new_caret = byte_to_cursor_in_text(&new_text, &new_li, caret_byte);
    {
        let mut editor = origin.editor_lock();
        editor.set_selection(Selection::None);
        editor.set_cursor(new_caret);
    }

    // Push onto opposite stack & changelog.
    {
        let mut h = sd.history.lock().unwrap();
        if redo {
            h.undo_stack.push(entry.clone());
        } else {
            h.redo_stack.push(entry.clone());
        }
    }
    {
        let mut log = sd.changelog.lock().unwrap();
        log.push(VersionedDelta {
            rev: new_rev,
            delta: TextDelta {
                start: apply_start,
                end: apply_end,
                replacement: replacement_now.to_owned(),
            },
            origin_view_id: origin.view_id(),
        });
        if log.len() > MAX_CHANGELOG_LEN {
            let drop_n = log.len() - MAX_CHANGELOG_LEN;
            log.drain(0..drop_n);
        }
    }
    sd.revision.store(new_rev, Ordering::Relaxed);

    // Broadcast to all sibling views.
    let origin_norm = normalize_payload_key(&origin.key);
    let siblings = sd.live_siblings(&origin_norm);
    if !siblings.is_empty() {
        let apply_sibs = |fs: &mut FontSystem| {
            for sib in &siblings {
                apply_byte_span_to_sibling(
                    sib,
                    apply_start,
                    apply_end,
                    deleted_now,
                    replacement_now,
                    new_rev,
                    fs,
                );
            }
        };
        if let Some(fs_ref) = fs.as_deref_mut() {
            apply_sibs(fs_ref);
        } else {
            ensure_font_system_call();
            with_font_system(apply_sibs);
        }
    }
    true
}

/// Called by `m5::document_close`. Returns `true` when at least one sibling
/// view remains alive (so `DOC_META` and backing file MUST stay alive), or
/// `false` when this was the last view (proceed with full document teardown).
pub(crate) fn unbind_or_close_for_m5(normalized_key: &str) -> bool {
    let doc_key = resolve_doc_key(normalized_key);
    let sd_opt = SHARED_DOCS.lock().unwrap().get(&doc_key).cloned();
    let Some(sd) = sd_opt else {
        return false;
    };
    let removed_view = sd.views.lock().unwrap().remove(normalized_key);
    if let Some(bv) = removed_view {
        RELEASED_VIEW_IDS.lock().unwrap().insert(bv.view_id);
        if let Some(core) = bv.core.upgrade() {
            core.mark_released();
        }
    }
    VIEW_TO_DOC.lock().unwrap().remove(normalized_key);
    let remaining = sd.view_count();
    if remaining > 0 {
        if let Some(core) = CODE_EDITORS.lock().unwrap().remove(normalized_key) {
            core.mark_released();
            core.clear_search_session();
            core.set_range_highlight(None);
        }
        return true;
    }
    SHARED_DOCS.lock().unwrap().remove(&doc_key);
    false
}

/// Helper: validate explicit `view_id` on a request targeting `core`.
pub(crate) fn check_view_guard(core: &CodeEditorCore, req: &Value) -> Result<(), (&'static str, &'static str)> {
    let req_vid = json_u64_pub(req.get("view_id"));
    if let Some(vid) = req_vid {
        if is_view_released(vid) {
            return Err(("view_released", "view has been released"));
        }
        if core.view_id() != 0 && vid != core.view_id() {
            return Err(("view_released", "view_id does not match active view"));
        }
    }
    if core.is_released() {
        return Err(("view_released", "view has been released"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// `code_editor_search` JSON actions: view_bind / view_unbind / view_state / view_deltas
// ---------------------------------------------------------------------------

pub(super) fn execute_view_bind(key: &str, req: &Value, req_id: &str, query_gen: u64) -> String {
    let doc_key_raw = json_str(req, "doc_key").unwrap_or(key);
    let doc_key = resolve_doc_key(doc_key_raw);
    let view_key_raw = json_str(req, "view_key").unwrap_or("");
    if view_key_raw.is_empty() {
        return base_reply("rejected", "invalid_request", "missing view_key", req_id, 0, 0, query_gen, 0).to_string();
    }
    let view_key = normalize_payload_key(view_key_raw);
    let req_doc_id = json_i64_pub(req.get("doc_id"));
    let req_gen = json_i64_pub(req.get("gen"));

    let Some(primary) = resolve_doc_core(&doc_key) else {
        return base_reply("rejected", "unknown_doc", "primary document is not registered", req_id, req_doc_id.unwrap_or(0), req_gen.unwrap_or(0), query_gen, 0).to_string();
    };

    let (doc_id, gen) = match m5::meta_identity(&doc_key) {
        Some((id, g, _)) => {
            if let Some(rid) = req_doc_id {
                if rid != id {
                    return base_reply("rejected", "stale_doc", "doc_id mismatch", req_id, rid, req_gen.unwrap_or(0), query_gen, primary.revision()).to_string();
                }
            }
            if let Some(rg) = req_gen {
                if rg != g {
                    return base_reply("rejected", "stale_doc", "gen mismatch", req_id, id, rg, query_gen, primary.revision()).to_string();
                }
            }
            (id, g)
        }
        None => (req_doc_id.unwrap_or(0), req_gen.unwrap_or(0)),
    };

    let sd = ensure_doc_for_primary(&doc_key, &primary);
    let primary_text = primary.doc.lock().unwrap().to_string();
    let primary_rev = primary.revision();
    let primary_cfg = primary.config();

    let existing_opt = CODE_EDITORS.lock().unwrap().get(&view_key).cloned();
    let view_core = if let Some(existing) = existing_opt {
        if existing.is_released() {
            CODE_EDITORS.lock().unwrap().remove(&view_key);
            ensure_font_system_call();
            let c = Arc::new(with_font_system(|fs| {
                CodeEditorCore::new(&view_key, primary_cfg.clone(), fs)
            }));
            CODE_EDITORS.lock().unwrap().insert(view_key.clone(), c.clone());
            c
        } else {
            existing
        }
    } else {
        ensure_font_system_call();
        let c = Arc::new(with_font_system(|fs| {
            CodeEditorCore::new(&view_key, primary_cfg.clone(), fs)
        }));
        CODE_EDITORS.lock().unwrap().insert(view_key.clone(), c.clone());
        c
    };

    let view_id = if view_key == doc_key {
        if view_core.view_id() == 0 {
            let id = alloc_view_id();
            view_core.set_view_id(id);
            id
        } else {
            view_core.view_id()
        }
    } else {
        let id = alloc_view_id();
        view_core.set_view_id(id);
        ensure_font_system_call();
        with_font_system(|fs| {
            apply_text_to_buffer(&view_core, &primary_text, fs);
        });
        *view_core.doc.lock().unwrap() = super::rope::Rope::from_str(&primary_text);
        view_core.note_text_ending(&primary_text);
        view_core.revision.store(primary_rev, Ordering::Relaxed);
        *view_core.last_external.lock().unwrap() = Some(String::new());
        view_core.folds.lock().unwrap().clear();
        view_core.invalidate_fold_regions_cache();
        view_core.clear_search_session();
        let _ = view_core.take_deltas();
        id
    };

    view_core.set_shared_doc(Some(sd.clone()));
    sd.views.lock().unwrap().insert(
        view_key.clone(),
        BoundView {
            view_id,
            core: Arc::downgrade(&view_core),
        },
    );
    VIEW_TO_DOC.lock().unwrap().insert(view_key.clone(), sd.doc_key.clone());

    let view_count = sd.view_count();
    if view_count > 1 {
        sd.history.lock().unwrap().shared_mode = true;
    }

    let mut obj = base_reply("ok", "", "", req_id, doc_id, gen, query_gen, primary_rev);
    obj["doc_key"] = json!(sd.doc_key);
    obj["view_key"] = json!(view_key);
    obj["view_id"] = json!(view_id);
    obj["view_count"] = json!(view_count);
    obj["is_shared"] = json!(view_count > 1);
    obj.to_string()
}

pub(super) fn execute_view_unbind(
    key: &str,
    req: &Value,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
) -> String {
    let norm = normalize_payload_key(key);
    let explicit_vid = json_u64_pub(req.get("view_id"));
    if let Some(vid) = explicit_vid {
        if is_view_released(vid) {
            return base_reply("rejected", "view_released", "view already released", req_id, doc_id, gen, query_gen, 0).to_string();
        }
    }
    let doc_key = resolve_doc_key(&norm);
    let sd_opt = SHARED_DOCS.lock().unwrap().get(&doc_key).cloned();
    let Some(sd) = sd_opt else {
        return base_reply("rejected", "view_released", "no shared doc bound for view", req_id, doc_id, gen, query_gen, 0).to_string();
    };
    let bv = sd.views.lock().unwrap().remove(&norm);
    let Some(bv) = bv else {
        return base_reply("rejected", "view_released", "view is not bound", req_id, doc_id, gen, query_gen, 0).to_string();
    };
    if let Some(vid) = explicit_vid {
        if vid != bv.view_id {
            sd.views.lock().unwrap().insert(norm, bv);
            return base_reply("rejected", "view_released", "view_id mismatch", req_id, doc_id, gen, query_gen, 0).to_string();
        }
    }
    RELEASED_VIEW_IDS.lock().unwrap().insert(bv.view_id);
    if let Some(core) = bv.core.upgrade() {
        core.mark_released();
        core.clear_search_session();
        core.set_range_highlight(None);
    }
    VIEW_TO_DOC.lock().unwrap().remove(&norm);
    CODE_EDITORS.lock().unwrap().remove(&norm);

    let remaining = sd.view_count();
    let document_released = remaining == 0;
    if document_released {
        SHARED_DOCS.lock().unwrap().remove(&doc_key);
        m5::clear_meta(&doc_key);
    } else if remaining == 1 {
        // Keep shared_mode = true while the shared history owns entries so
        // undo/redo stays consistent on the surviving view.
    }

    let mut obj = base_reply("ok", "", "", req_id, doc_id, gen, query_gen, sd.revision.load(Ordering::Relaxed));
    obj["doc_key"] = json!(sd.doc_key);
    obj["view_key"] = json!(norm);
    obj["view_id"] = json!(bv.view_id);
    obj["remaining_views"] = json!(remaining);
    obj["document_released"] = json!(document_released);
    obj.to_string()
}

pub(super) fn execute_view_state(
    core: &CodeEditorCore,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
) -> String {
    let norm = normalize_payload_key(&core.key);
    let (doc_key, view_id, view_count, is_shared) = view_stats_for_key(&norm);
    let (undo_depth, redo_depth) = core
        .shared_doc()
        .map(|sd| sd.history_depths())
        .unwrap_or((0, 0));
    let (line0, col0, sel_len) = core.cursor_info();
    let (scroll_line, scroll_y) = core.m6_scroll_state();
    let fold_hidden = core.fold_hidden_count();
    let has_preedit = core.preedit.lock().unwrap().as_deref().map_or(false, |s| !s.is_empty());
    let mut obj = base_reply("ok", "", "", req_id, doc_id, gen, query_gen, core.revision());
    obj["doc_key"] = json!(doc_key);
    obj["view_key"] = json!(norm);
    obj["view_id"] = json!(view_id);
    obj["view_count"] = json!(view_count);
    obj["is_shared"] = json!(is_shared);
    obj["cursor_line"] = json!((line0 + 1) as u64);
    obj["cursor_col"] = json!((col0 + 1) as u64);
    obj["sel_len"] = json!(sel_len as u64);
    obj["scroll_line"] = json!(scroll_line);
    obj["scroll_y"] = json!(scroll_y);
    obj["fold_hidden"] = json!(fold_hidden);
    obj["has_preedit"] = json!(has_preedit);
    obj["undo_depth"] = json!(undo_depth);
    obj["redo_depth"] = json!(redo_depth);
    obj["pending_deltas"] = json!(core.delta_queue_len());
    obj.to_string()
}

pub(super) fn execute_view_deltas(
    core: &CodeEditorCore,
    req: &Value,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
) -> String {
    let since_rev = json_u64_pub(req.get("since_rev")).unwrap_or(0);
    let norm = normalize_payload_key(&core.key);
    let doc_key = resolve_doc_key(&norm);
    let sd_opt = core.shared_doc();
    let latest_rev = sd_opt
        .as_ref()
        .map(|sd| sd.revision.load(Ordering::Relaxed))
        .unwrap_or_else(|| core.revision());
    let (deltas, resync_required) = match sd_opt {
        Some(sd) => {
            let log = sd.changelog.lock().unwrap();
            let min_rev = log.first().map(|e| e.rev).unwrap_or(latest_rev + 1);
            let resync = since_rev > 0 && !log.is_empty() && since_rev + 1 < min_rev;
            let items: Vec<Value> = log
                .iter()
                .filter(|e| e.rev > since_rev)
                .map(|e| {
                    json!({
                        "rev": e.rev,
                        "start": e.delta.start,
                        "end": e.delta.end,
                        "replacement": e.delta.replacement,
                        "origin_view_id": e.origin_view_id,
                    })
                })
                .collect();
            (items, resync)
        }
        None => (Vec::new(), false),
    };
    let mut obj = base_reply("ok", "", "", req_id, doc_id, gen, query_gen, latest_rev);
    obj["doc_key"] = json!(doc_key);
    obj["view_key"] = json!(norm);
    obj["view_id"] = json!(core.view_id());
    obj["since_rev"] = json!(since_rev);
    obj["latest_rev"] = json!(latest_rev);
    obj["resync_required"] = json!(resync_required);
    obj["deltas"] = json!(deltas);
    obj.to_string()
}

pub(super) fn execute_view_focus(
    core: &Arc<CodeEditorCore>,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
) -> String {
    let target_norm = normalize_payload_key(&core.key);
    let others: Vec<Arc<CodeEditorCore>> = CODE_EDITORS
        .lock()
        .unwrap()
        .iter()
        .filter(|(k, _)| k.as_str() != target_norm)
        .map(|(_, c)| c.clone())
        .collect();
    for other in others {
        other.set_focused(false);
    }
    core.set_focused(true);
    let mut obj = base_reply("ok", "", "", req_id, doc_id, gen, query_gen, core.revision());
    obj["view_key"] = json!(target_norm);
    obj["view_id"] = json!(core.view_id());
    obj["focused"] = json!(true);
    obj.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::code_editor::core::{
        code_editor_ape_doc_event, CodeEditorConfig, EditorInput, EditorKey,
        EditorModifiers, NullClipboard,
    };
    use cosmic_text::FontSystem;

    fn open_doc(key: &str, doc_id: i64, gen: i64, text: &str) -> Arc<CodeEditorCore> {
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
        CODE_EDITORS.lock().unwrap().insert(norm.clone(), core.clone());
        let meta = json!({"doc_id": doc_id, "gen": gen, "path": ""}).to_string();
        assert!(m5::document_open(key, &meta));
        core
    }

    fn call(key: &str, req: Value) -> Value {
        let raw = super::super::search::execute(key, &req.to_string());
        serde_json::from_str(&raw).expect("valid json reply")
    }

    #[test]
    fn m7_shared_doc_head_tail_edit_relocates_sibling_and_cross_view_undo_redo() {
        let _g = super::super::REGISTRY_TEST_LOCK.lock().unwrap();
        let doc_key = "m7-sd-ht-primary";
        let view_key = "m7-sd-ht-secondary";
        let orig = "line1\r\nline2\r\nline3\r\nline4\r\n";
        let c1 = open_doc(doc_key, 101, 1, orig);
        let r_bind = call(
            view_key,
            json!({"v":1,"action":"view_bind","doc_key":doc_key,"view_key":view_key,"doc_id":101,"gen":1}),
        );
        assert_eq!(r_bind["status"], "ok");
        assert_eq!(r_bind["view_count"], 2);
        let vid2 = r_bind["view_id"].as_u64().unwrap();
        let c2 = CODE_EDITORS.lock().unwrap().get(&normalize_payload_key(view_key)).cloned().unwrap();

        // Primary at head (0,0), secondary at tail (line 3, col 2 = "li|ne4").
        c1.set_cursor_position(0, 0);
        c2.set_cursor_position(3, 2);

        // Insert "PRE\r\n" at head via primary.
        let mut fs = FontSystem::new();
        assert!(c1.edit(0, 0, "PRE\r\n", &mut fs));
        assert_eq!(c1.text(), "PRE\r\nline1\r\nline2\r\nline3\r\nline4\r\n");
        assert_eq!(c2.text(), "PRE\r\nline1\r\nline2\r\nline3\r\nline4\r\n");
        assert_eq!(c1.revision(), c2.revision());
        // Secondary caret shifted down by 1 line, same col.
        let (l2, col2, _) = c2.cursor_info();
        assert_eq!((l2, col2), (4, 2));

        // Undo from SECONDARY view reverts both views with exact CRLF bytes.
        assert!(execute_shared_history(&c2, false, Some(&mut fs)));
        assert_eq!(c1.text(), orig);
        assert_eq!(c2.text(), orig);

        // Redo from PRIMARY view reapplies on both views with exact CRLF bytes.
        assert!(execute_shared_history(&c1, true, Some(&mut fs)));
        assert_eq!(c1.text(), "PRE\r\nline1\r\nline2\r\nline3\r\nline4\r\n");
        assert_eq!(c2.text(), "PRE\r\nline1\r\nline2\r\nline3\r\nline4\r\n");

        let _ = call(view_key, json!({"v":1,"action":"view_unbind","view_id":vid2}));
        assert!(m5::document_close(doc_key));
    }

    #[test]
    fn m7_shared_doc_prior_single_view_edits_undoable_after_second_view_binds() {
        let _g = super::super::REGISTRY_TEST_LOCK.lock().unwrap();
        let doc_key = "m7-sd-prior-p";
        let view_key = "m7-sd-prior-s";
        let c1 = open_doc(doc_key, 102, 1, "hello");
        let mut fs = FontSystem::new();
        assert!(c1.edit(5, 5, " world", &mut fs));
        assert_eq!(c1.text(), "hello world");

        let r_bind = call(
            view_key,
            json!({"v":1,"action":"view_bind","doc_key":doc_key,"view_key":view_key,"doc_id":102,"gen":1}),
        );
        assert_eq!(r_bind["status"], "ok");
        let vid2 = r_bind["view_id"].as_u64().unwrap();
        let c2 = CODE_EDITORS.lock().unwrap().get(&normalize_payload_key(view_key)).cloned().unwrap();

        assert!(execute_shared_history(&c2, false, Some(&mut fs)));
        assert_eq!(c1.text(), "hello");
        assert_eq!(c2.text(), "hello");

        let _ = call(view_key, json!({"v":1,"action":"view_unbind","view_id":vid2}));
        assert!(m5::document_close(doc_key));
    }

    #[test]
    fn m7_shared_doc_independent_folds_search_scroll_and_non_stealing_deltas() {
        let _g = super::super::REGISTRY_TEST_LOCK.lock().unwrap();
        let doc_key = "m7-sd-ind-p";
        let view_key = "m7-sd-ind-s";
        let src = "fn alpha() {\n    let x = 1;\n}\nfn beta() {\n    let y = 2;\n}\n";
        let c1 = open_doc(doc_key, 103, 1, src);
        let r_bind = call(
            view_key,
            json!({"v":1,"action":"view_bind","doc_key":doc_key,"view_key":view_key,"doc_id":103,"gen":1}),
        );
        let vid2 = r_bind["view_id"].as_u64().unwrap();
        let rev0 = c1.revision();

        // Fold different blocks independently.
        c1.set_cursor_position(1, 4);
        let f1 = call(doc_key, json!({"v":1,"action":"fold_at_cursor","op":"fold","doc_id":103,"gen":1}));
        assert_eq!(f1["status"], "ok");
        assert!(f1["fold_hidden"].as_u64().unwrap() > 0);
        let st2 = call(view_key, json!({"v":1,"action":"view_state","view_id":vid2,"doc_id":103,"gen":1}));
        assert_eq!(st2["fold_hidden"], 0);

        // Independent search queries.
        let s1 = call(doc_key, json!({"v":1,"action":"open","query":"alpha","doc_id":103,"gen":1}));
        let s2 = call(view_key, json!({"v":1,"action":"open","query":"beta","doc_id":103,"gen":1}));
        assert_eq!(s1["count"], 1);
        assert_eq!(s2["count"], 1);

        // Non-destructive deltas visible to BOTH views.
        let mut fs = FontSystem::new();
        assert!(c1.edit(0, 0, "// hdr\n", &mut fs));
        let d1 = call(doc_key, json!({"v":1,"action":"view_deltas","since_rev":rev0,"doc_id":103,"gen":1}));
        let d2 = call(view_key, json!({"v":1,"action":"view_deltas","since_rev":rev0,"view_id":vid2,"doc_id":103,"gen":1}));
        assert_eq!(d1["deltas"].as_array().unwrap().len(), 1);
        assert_eq!(d2["deltas"].as_array().unwrap().len(), 1);

        let _ = call(view_key, json!({"v":1,"action":"view_unbind","view_id":vid2}));
        assert!(m5::document_close(doc_key));
    }

    #[test]
    fn m7_shared_doc_view_lifecycle_last_view_close_and_released_view_rejection() {
        let _g = super::super::REGISTRY_TEST_LOCK.lock().unwrap();
        let doc_key = "m7-sd-life-p";
        let view_key = "m7-sd-life-s";
        let _c1 = open_doc(doc_key, 104, 1, "abc");
        let r_bind = call(
            view_key,
            json!({"v":1,"action":"view_bind","doc_key":doc_key,"view_key":view_key,"doc_id":104,"gen":1}),
        );
        let vid2 = r_bind["view_id"].as_u64().unwrap();
        let c2 = CODE_EDITORS.lock().unwrap().get(&normalize_payload_key(view_key)).cloned().unwrap();

        // Close primary while secondary survives -> DOC_META stays alive!
        assert!(m5::document_close(doc_key));
        assert!(m5::is_managed_key(&normalize_payload_key(doc_key)));
        let st2 = call(view_key, json!({"v":1,"action":"view_state","view_id":vid2,"doc_id":104,"gen":1}));
        assert_eq!(st2["status"], "ok");
        assert_eq!(st2["view_count"], 1);

        // Unbind secondary -> last view gone, doc released.
        let r_un = call(view_key, json!({"v":1,"action":"view_unbind","view_id":vid2,"doc_id":104,"gen":1}));
        assert_eq!(r_un["status"], "ok");
        assert_eq!(r_un["document_released"], true);
        assert!(!m5::is_managed_key(&normalize_payload_key(doc_key)));

        // Late events to released core are no-ops, and released view_id is rejected.
        let mut fs = FontSystem::new();
        let mut clip = NullClipboard;
        c2.set_focused(true);
        let out = c2.handle_input(
            &mut fs,
            EditorInput::KeyPressed {
                key: EditorKey::Char('x'),
                text: Some("x".into()),
                modifiers: EditorModifiers::none(),
            },
            &mut clip,
        );
        assert!(!out.text_changed);
        assert!(is_view_released(vid2));
    }

    #[test]
    fn m7_shared_doc_ape_canonical_doc_key_deduplicates_notifications() {
        let _g = super::super::REGISTRY_TEST_LOCK.lock().unwrap();
        let doc_key = "m7-sd-ape-p";
        let view_key = "m7-sd-ape-s";
        let _c1 = open_doc(doc_key, 105, 1, "fn f() {}\n");
        let r_bind = call(
            view_key,
            json!({"v":1,"action":"view_bind","doc_key":doc_key,"view_key":view_key,"doc_id":105,"gen":1}),
        );
        let vid2 = r_bind["view_id"].as_u64().unwrap();
        assert_eq!(resolve_doc_key(view_key), normalize_payload_key(doc_key));

        let ev1: Value = serde_json::from_str(&code_editor_ape_doc_event(doc_key, "did_change", "f.rs")).unwrap();
        let ev2: Value = serde_json::from_str(&code_editor_ape_doc_event(view_key, "did_change", "f.rs")).unwrap();
        assert_eq!(ev1["key"], normalize_payload_key(doc_key));
        assert_eq!(ev2["key"], normalize_payload_key(doc_key));

        let _ = call(view_key, json!({"v":1,"action":"view_unbind","view_id":vid2}));
        assert!(m5::document_close(doc_key));
    }
}
