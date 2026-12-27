//! PLAN-040 (M7): line editing (`toggle_comment`, `indent`, `outdent`,
//! `move_up`, `move_down`, `duplicate_down`), syntax-aware bracket matching,
//! and cursor-scoped code folding over the checked `code_editor_search` bridge.
//!
//! All coordinates use [`super::symbols::COORD_UNITS`] (`1`-based line,
//! `1`-based Unicode scalar column, `0`-based UTF-8 byte offset). Mutating
//! edits commit through a single [`super::search::apply_span_edit`] call so
//! undo restores every affected line in one step without setting
//! `external_dirty`.

use cosmic_text::{Cursor, Edit, Selection};
use serde_json::{json, Value};

use super::search::{apply_span_edit, base_reply, json_bool, json_str, LineIndex, PROTECTED_BYTES};
use super::symbols::COORD_UNITS;
use super::{ensure_font_system_call, with_font_system, CodeEditorCore};

#[derive(Clone, Debug, PartialEq, Eq)]
struct RawLine {
    content: String,
    ending: String,
}

fn split_raw_lines(text: &str) -> Vec<RawLine> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            let content = text[start..i].to_owned();
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                out.push(RawLine {
                    content,
                    ending: "\r\n".to_owned(),
                });
                i += 2;
            } else {
                out.push(RawLine {
                    content,
                    ending: "\r".to_owned(),
                });
                i += 1;
            }
            start = i;
        } else if bytes[i] == b'\n' {
            out.push(RawLine {
                content: text[start..i].to_owned(),
                ending: "\n".to_owned(),
            });
            i += 1;
            start = i;
        } else {
            i += 1;
        }
    }
    if start < bytes.len() || out.is_empty() {
        out.push(RawLine {
            content: text[start..].to_owned(),
            ending: String::new(),
        });
    }
    out
}

fn join_raw_lines(lines: &[RawLine]) -> String {
    let mut out = String::new();
    for l in lines {
        out.push_str(&l.content);
        out.push_str(&l.ending);
    }
    out
}

fn dominant_eol(lines: &[RawLine]) -> &'static str {
    if lines.iter().any(|l| l.ending == "\r\n") {
        "\r\n"
    } else if lines.iter().any(|l| l.ending == "\r") {
        "\r"
    } else {
        "\n"
    }
}

fn normalize_lang(raw: &str) -> &'static str {
    let l = raw.trim().to_ascii_lowercase();
    if l == "auto" || l == "autolang" || l.ends_with(".at") || l.ends_with(".au") {
        "auto"
    } else if l == "rust" || l.ends_with(".rs") {
        "rust"
    } else if l == "python" || l == "ape:.py" || l.ends_with(".py") {
        "python"
    } else if l == "javascript" || l.ends_with(".js") || l.ends_with(".mjs") || l.ends_with(".jsx") {
        "javascript"
    } else if l == "typescript" || l.ends_with(".ts") || l.ends_with(".tsx") {
        "typescript"
    } else if l == "json" || l == "ape:.json" || l.ends_with(".json") {
        "json"
    } else if l == "toml" || l == "ape:.toml" || l.ends_with(".toml") {
        "toml"
    } else if l == "markdown" || l == "ape:.md" || l.ends_with(".md") {
        "markdown"
    } else {
        "plain"
    }
}

fn comment_token(lang: &str) -> Option<&'static str> {
    match normalize_lang(lang) {
        "auto" | "rust" | "javascript" | "typescript" => Some("//"),
        "python" | "toml" => Some("#"),
        _ => None,
    }
}

fn is_syntax_bracket_lang(lang: &str) -> bool {
    matches!(
        normalize_lang(lang),
        "auto" | "rust" | "python" | "javascript" | "typescript" | "json" | "toml"
    )
}

fn byte_to_scalar_col(line: &str, byte_col: usize) -> usize {
    line[..byte_col.min(line.len())].chars().count()
}

fn scalar_to_byte_col(line: &str, scalar_col: usize) -> usize {
    line.char_indices()
        .nth(scalar_col)
        .map(|(i, _)| i)
        .unwrap_or(line.len())
}

fn buf_cursor_to_char_pos(core: &CodeEditorCore, cursor: Cursor) -> (usize, usize) {
    let editor = core.editor_lock();
    let col = editor.with_buffer(|b| {
        b.lines
            .get(cursor.line)
            .map(|l| byte_to_scalar_col(l.text(), cursor.index))
            .unwrap_or(0)
    });
    (cursor.line, col)
}

fn set_editor_selection_and_cursor(
    core: &CodeEditorCore,
    has_sel: bool,
    anchor: (usize, usize),
    caret: (usize, usize),
) {
    let mut editor = core.editor_lock();
    let (a_cur, c_cur) = editor.with_buffer(|b| {
        let to_cur = |(line0, scalar_col0): (usize, usize)| {
            let line = line0.min(b.lines.len().saturating_sub(1));
            let text = b.lines.get(line).map(|l| l.text()).unwrap_or("");
            let idx = scalar_to_byte_col(text, scalar_col0);
            Cursor::new(line, idx)
        };
        (to_cur(anchor), to_cur(caret))
    });
    if has_sel && a_cur != c_cur {
        editor.set_selection(Selection::Normal(a_cur));
    } else {
        editor.set_selection(Selection::None);
    }
    editor.set_cursor(c_cur);
}

fn selection_direction_info(
    core: &CodeEditorCore,
) -> ((usize, usize), (usize, usize), bool, bool, (usize, usize), (usize, usize)) {
    let editor = core.editor_lock();
    let cur = editor.cursor();
    let sel_raw = editor.selection();
    let bounds = editor.selection_bounds();
    let to_scalar = |c: Cursor| {
        editor.with_buffer(|b| {
            let line = c.line.min(b.lines.len().saturating_sub(1));
            let col = b
                .lines
                .get(line)
                .map(|l| byte_to_scalar_col(l.text(), c.index))
                .unwrap_or(0);
            (line, col)
        })
    };
    let caret = to_scalar(cur);
    let (anchor, has_sel, start, end, reversed) = match (sel_raw, bounds) {
        (Selection::Normal(a), Some((s, e))) if s != e => {
            let a_s = to_scalar(a);
            let s_s = to_scalar(s);
            let e_s = to_scalar(e);
            let rev = caret < a_s;
            (a_s, true, s_s, e_s, rev)
        }
        (_, Some((s, e))) if s != e => {
            let s_s = to_scalar(s);
            let e_s = to_scalar(e);
            let rev = caret == s_s;
            let a_s = if rev { e_s } else { s_s };
            (a_s, true, s_s, e_s, rev)
        }
        _ => (caret, false, caret, caret, false),
    };
    (anchor, caret, has_sel, reversed, start, end)
}

fn minimal_changed_byte_span(old_text: &str, new_text: &str) -> Option<(usize, usize, usize)> {
    if old_text == new_text {
        return None;
    }
    let ob = old_text.as_bytes();
    let nb = new_text.as_bytes();
    let mut prefix = 0usize;
    let min_len = ob.len().min(nb.len());
    while prefix < min_len && ob[prefix] == nb[prefix] {
        prefix += 1;
    }
    while prefix > 0 && (!old_text.is_char_boundary(prefix) || !new_text.is_char_boundary(prefix)) {
        prefix -= 1;
    }
    let mut suffix = 0usize;
    while suffix < ob.len() - prefix
        && suffix < nb.len() - prefix
        && ob[ob.len() - 1 - suffix] == nb[nb.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let mut old_end = ob.len() - suffix;
    let mut new_end = nb.len() - suffix;
    while old_end < ob.len() && !old_text.is_char_boundary(old_end) {
        old_end += 1;
    }
    while new_end < nb.len() && !new_text.is_char_boundary(new_end) {
        new_end += 1;
    }
    Some((prefix, old_end, new_end))
}

fn leading_ws_prefix(line: &str) -> &str {
    let end = line
        .char_indices()
        .find(|(_, c)| *c != ' ' && *c != '\t')
        .map(|(i, _)| i)
        .unwrap_or(line.len());
    &line[..end]
}

fn adjust_col_after_prefix(old_line: &str, new_line: &str, col_scalar: usize) -> usize {
    let delta = new_line.chars().count() as isize - old_line.chars().count() as isize;
    let shifted = (col_scalar as isize + delta).max(0) as usize;
    shifted.min(new_line.chars().count())
}

fn reply_with_cursor(
    core: &CodeEditorCore,
    status: &str,
    code: &str,
    message: &str,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
    rev: u64,
    op: &str,
    changed: bool,
    start_line_0: usize,
    end_line_0: usize,
    lines_affected: usize,
) -> String {
    let (anchor, caret, has_sel, reversed, _, _) = selection_direction_info(core);
    let (_, _, sel_len) = core.cursor_info();
    let mut obj = base_reply(status, code, message, req_id, doc_id, gen, query_gen, rev);
    obj["units"] = json!(COORD_UNITS);
    obj["op"] = json!(op);
    obj["changed"] = json!(changed);
    obj["start_line"] = json!((start_line_0 + 1) as u64);
    obj["end_line"] = json!((end_line_0 + 1) as u64);
    obj["lines_affected"] = json!(lines_affected as u64);
    obj["cursor_line"] = json!((caret.0 + 1) as u64);
    obj["cursor_col"] = json!((caret.1 + 1) as u64);
    obj["anchor_line"] = json!((anchor.0 + 1) as u64);
    obj["anchor_col"] = json!((anchor.1 + 1) as u64);
    obj["sel_len"] = json!(if has_sel { sel_len } else { 0 } as u64);
    obj["selection_reversed"] = json!(reversed);
    obj.to_string()
}

pub(super) fn execute_line_edit(
    core: &CodeEditorCore,
    req: &Value,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
    rev: u64,
) -> String {
    let op = json_str(req, "op").unwrap_or("");
    if core.is_readonly() {
        return base_reply(
            "rejected",
            "readonly",
            "document is readonly",
            req_id,
            doc_id,
            gen,
            query_gen,
            rev,
        )
        .to_string();
    }
    if core.is_paged() {
        return base_reply(
            "rejected",
            "paged_unsupported",
            "line editing is disabled for paged documents",
            req_id,
            doc_id,
            gen,
            query_gen,
            rev,
        )
        .to_string();
    }
    let cfg = core.config();
    let lang = json_str(req, "lang").unwrap_or(&cfg.lang);
    let insert_spaces = req
        .get("insert_spaces")
        .and_then(Value::as_bool)
        .unwrap_or(cfg.insert_spaces);
    let tab_width = req
        .get("tab_width")
        .and_then(Value::as_u64)
        .map(|v| v.max(1) as usize)
        .unwrap_or_else(|| cfg.tab_width.max(1) as usize);

    let old_text = core.text();
    if old_text.len() >= PROTECTED_BYTES {
        return base_reply(
            "rejected",
            "protected_large",
            "document reaches 52,428,800-byte protection threshold",
            req_id,
            doc_id,
            gen,
            query_gen,
            rev,
        )
        .to_string();
    }

    let (anchor, caret, has_sel, _reversed, sel_start, sel_end) = selection_direction_info(core);
    let mut lines = split_raw_lines(&old_text);
    let total = lines.len();
    let start_line = sel_start.0.min(total - 1);
    let mut end_line = sel_end.0.min(total - 1);
    if has_sel && sel_end.0 > sel_start.0 && sel_end.1 == 0 {
        end_line = end_line.saturating_sub(1);
    }
    let effective_lines: Vec<usize> = if core.has_multi_cursor()
        && matches!(op, "toggle_comment" | "indent" | "outdent")
    {
        let li_mc = LineIndex::build(&old_text);
        let mc_ls = super::multi_cursor::selected_line_indices(core, &old_text, &li_mc);
        if mc_ls.is_empty() {
            (start_line..=end_line).collect()
        } else {
            mc_ls
        }
    } else {
        (start_line..=end_line).collect()
    };
    let lines_affected = effective_lines.len();
    let mut new_anchor = anchor;
    let mut new_caret = caret;

    match op {
        "toggle_comment" => {
            let Some(tok) = comment_token(lang) else {
                let mut obj = base_reply(
                    "rejected",
                    "comment_unsupported",
                    "no reliable line-comment token for current language",
                    req_id,
                    doc_id,
                    gen,
                    query_gen,
                    rev,
                );
                obj["op"] = json!(op);
                obj["units"] = json!(COORD_UNITS);
                return obj.to_string();
            };
            let non_blank: Vec<usize> = effective_lines
                .iter()
                .copied()
                .filter(|&i| !lines[i].content.trim().is_empty())
                .collect();
            let targets: Vec<usize> = if non_blank.is_empty() {
                vec![effective_lines[0]]
            } else {
                non_blank
            };
            let all_commented = targets
                .iter()
                .all(|&i| lines[i].content.trim_start().starts_with(tok));
            let old_lines: Vec<String> = (0..total).map(|i| lines[i].content.clone()).collect();
            if all_commented {
                for &i in &targets {
                    let ws_len = leading_ws_prefix(&lines[i].content).len();
                    let after_ws = &lines[i].content[ws_len..];
                    if let Some(rest) = after_ws.strip_prefix(tok) {
                        let strip_sp = if rest.starts_with(' ') { 1 } else { 0 };
                        let mut updated = lines[i].content[..ws_len].to_owned();
                        updated.push_str(&rest[strip_sp..]);
                        lines[i].content = updated;
                    }
                }
            } else {
                let mut common_ws: Option<String> = None;
                for &i in &targets {
                    let ws = leading_ws_prefix(&lines[i].content);
                    match &mut common_ws {
                        None => common_ws = Some(ws.to_owned()),
                        Some(cur) => {
                            let common_len = cur
                                .bytes()
                                .zip(ws.bytes())
                                .take_while(|(a, b)| a == b)
                                .count();
                            cur.truncate(common_len);
                        }
                    }
                }
                let prefix_len = common_ws.map(|s| s.len()).unwrap_or(0);
                for &i in &targets {
                    let c = &lines[i].content;
                    if c.trim().is_empty() && targets.len() == 1 {
                        lines[i].content = format!("{c}{tok} ");
                    } else {
                        let at = prefix_len.min(c.len());
                        let mut updated = String::with_capacity(c.len() + tok.len() + 1);
                        updated.push_str(&c[..at]);
                        updated.push_str(tok);
                        if at < c.len() {
                            updated.push(' ');
                            updated.push_str(&c[at..]);
                        }
                        lines[i].content = updated;
                    }
                }
            }
            if anchor.0 < total {
                new_anchor.1 = adjust_col_after_prefix(&old_lines[anchor.0], &lines[anchor.0].content, anchor.1);
            }
            if caret.0 < total {
                new_caret.1 = adjust_col_after_prefix(&old_lines[caret.0], &lines[caret.0].content, caret.1);
            }
        }
        "indent" => {
            let pad = if insert_spaces {
                " ".repeat(tab_width)
            } else {
                "\t".to_owned()
            };
            let old_lines: Vec<String> = (0..total).map(|i| lines[i].content.clone()).collect();
            for &i in &effective_lines {
                if lines_affected > 1 && lines[i].content.is_empty() {
                    continue;
                }
                lines[i].content = format!("{pad}{}", lines[i].content);
            }
            if anchor.0 < total {
                new_anchor.1 = adjust_col_after_prefix(&old_lines[anchor.0], &lines[anchor.0].content, anchor.1);
            }
            if caret.0 < total {
                new_caret.1 = adjust_col_after_prefix(&old_lines[caret.0], &lines[caret.0].content, caret.1);
            }
        }
        "outdent" => {
            let old_lines: Vec<String> = (0..total).map(|i| lines[i].content.clone()).collect();
            for &i in &effective_lines {
                let c = &lines[i].content;
                if c.starts_with('\t') {
                    lines[i].content = c[1..].to_owned();
                } else {
                    let remove = c.chars().take(tab_width).take_while(|&ch| ch == ' ').count();
                    if remove > 0 {
                        lines[i].content = c[remove..].to_owned();
                    }
                }
            }
            if anchor.0 < total {
                new_anchor.1 = adjust_col_after_prefix(&old_lines[anchor.0], &lines[anchor.0].content, anchor.1);
            }
            if caret.0 < total {
                new_caret.1 = adjust_col_after_prefix(&old_lines[caret.0], &lines[caret.0].content, caret.1);
            }
        }
        "move_up" => {
            if start_line == 0 {
                return reply_with_cursor(
                    core, "no_change", "", "already at top", req_id, doc_id, gen, query_gen, rev,
                    op, false, start_line, end_line, 0,
                );
            }
            let eol = dominant_eol(&lines);
            let above_ending = lines[start_line - 1].ending.clone();
            let last_ending = lines[end_line].ending.clone();
            let moved = lines.remove(start_line - 1);
            lines.insert(end_line, moved);
            // Preserve EOF no-trailing-newline status accurately.
            if last_ending.is_empty() {
                lines[end_line - 1].ending = above_ending;
                lines[end_line].ending = String::new();
            } else if lines[end_line - 1].ending.is_empty() {
                lines[end_line - 1].ending = eol.to_owned();
            }
            new_anchor.0 = anchor.0.saturating_sub(1);
            new_caret.0 = caret.0.saturating_sub(1);
        }
        "move_down" => {
            if end_line + 1 >= total {
                return reply_with_cursor(
                    core, "no_change", "", "already at bottom", req_id, doc_id, gen, query_gen, rev,
                    op, false, start_line, end_line, 0,
                );
            }
            let eol = dominant_eol(&lines);
            let below_ending = lines[end_line + 1].ending.clone();
            let moved = lines.remove(end_line + 1);
            lines.insert(start_line, moved);
            if below_ending.is_empty() {
                let prev_e = lines[start_line].ending.clone();
                lines[start_line].ending = if prev_e.is_empty() { eol.to_owned() } else { prev_e };
                lines[end_line + 1].ending = String::new();
            } else if lines[start_line].ending.is_empty() {
                lines[start_line].ending = eol.to_owned();
            }
            new_anchor.0 = anchor.0 + 1;
            new_caret.0 = caret.0 + 1;
        }
        "duplicate_down" => {
            let eol = dominant_eol(&lines);
            let mut cloned: Vec<RawLine> = lines[start_line..=end_line].to_vec();
            if lines[end_line].ending.is_empty() {
                lines[end_line].ending = eol.to_owned();
                if let Some(last) = cloned.last_mut() {
                    last.ending = String::new();
                }
            }
            let insert_at = end_line + 1;
            for (k, row) in cloned.into_iter().enumerate() {
                lines.insert(insert_at + k, row);
            }
            new_anchor.0 = anchor.0 + lines_affected;
            new_caret.0 = caret.0 + lines_affected;
        }
        other => {
            return base_reply(
                "rejected",
                "unknown_op",
                &format!("unknown line_edit op '{other}'"),
                req_id,
                doc_id,
                gen,
                query_gen,
                rev,
            )
            .to_string();
        }
    }

    let new_text = join_raw_lines(&lines);
    let Some((first_start, last_end, new_end)) = minimal_changed_byte_span(&old_text, &new_text) else {
        return reply_with_cursor(
            core, "no_change", "", "no changes needed", req_id, doc_id, gen, query_gen, rev,
            op, false, start_line, end_line, 0,
        );
    };

    ensure_font_system_call();
    let li = LineIndex::build(&old_text);
    let spliced = &new_text[first_start..new_end];
    let preserve_in_line_endings = matches!(op, "toggle_comment" | "indent" | "outdent");
    if preserve_in_line_endings {
        let old_lines_raw = split_raw_lines(&old_text);
        with_font_system(|fs| {
            let mut editor = core.editor_lock();
            let _ = editor.finish_change();
            editor.set_selection(Selection::None);
            editor.start_change();
            for &i in &effective_lines {
                let oc = &old_lines_raw[i].content;
                let nc = &lines[i].content;
                if oc == nc {
                    continue;
                }
                let Some((lp, loe, lne)) = minimal_changed_byte_span(oc, nc) else {
                    continue;
                };
                if lp < loe {
                    let s_cur = Cursor::new(i, lp);
                    let e_cur = Cursor::new(i, loe);
                    editor.delete_range(s_cur, e_cur);
                }
                editor.set_cursor(Cursor::new(i, lp));
                if lp < lne {
                    editor.insert_string(&nc[lp..lne], None);
                }
            }
            let _ = editor.finish_change();
            editor.with_buffer_mut(|b| {
                b.shape_until_scroll(fs, false);
                b.set_redraw(true);
            });
        });
        let deleted = old_text[first_start..last_end].to_owned();
        core.doc
            .lock()
            .unwrap()
            .replace_bytes(first_start, last_end, spliced);
        core.bump_after_edit();
        let new_rev = core.revision();
        core.push_delta(super::TextDelta {
            start: first_start,
            end: last_end,
            replacement: spliced.to_owned(),
        });
        core.ape_diagnostics.lock().unwrap().clear();
        super::shared_doc::notify_shared_edit(core, first_start, last_end, deleted, spliced, new_rev, true, None);
    } else {
        with_font_system(|fs| {
            apply_span_edit(core, &old_text, &li, first_start, last_end, spliced, fs);
        });
    }
    set_editor_selection_and_cursor(core, has_sel, new_anchor, new_caret);
    let new_rev = core.revision();
    let out_start = match op {
        "move_up" => start_line.saturating_sub(1),
        "move_down" => start_line + 1,
        "duplicate_down" => end_line + 1,
        _ => start_line,
    };
    let out_end = out_start + lines_affected - 1;
    reply_with_cursor(
        core, "ok", "", "", req_id, doc_id, gen, query_gen, new_rev, op, true,
        out_start, out_end, lines_affected,
    )
}

#[derive(Clone, Copy, Debug)]
struct BracketTok {
    byte: usize,
    ch: char,
}

fn is_open_bracket(ch: char) -> bool {
    matches!(ch, '(' | '[' | '{')
}

fn is_close_bracket(ch: char) -> bool {
    matches!(ch, ')' | ']' | '}')
}

fn matching_bracket(ch: char) -> Option<char> {
    match ch {
        '(' => Some(')'),
        ')' => Some('('),
        '[' => Some(']'),
        ']' => Some('['),
        '{' => Some('}'),
        '}' => Some('{'),
        _ => None,
    }
}

fn is_ident_start_or_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn scan_brackets(text: &str, lang: &str, syntax: bool) -> Vec<BracketTok> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    let hash_comments = matches!(lang, "python" | "toml");
    let slash_comments = matches!(lang, "auto" | "rust" | "javascript" | "typescript" | "json");
    let allow_backtick = matches!(lang, "javascript" | "typescript" | "auto");
    let allow_triple = lang == "python";
    let allow_rust_raw = lang == "rust";
    let allow_rust_lifetime = lang == "rust";

    while i < bytes.len() {
        let b = bytes[i];
        if syntax {
            // Line comments.
            if hash_comments && b == b'#' {
                while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    i += 1;
                }
                continue;
            }
            if slash_comments && b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    i += 1;
                }
                continue;
            }
            // Block comments.
            if slash_comments && b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
                continue;
            }
            // Rust raw strings: r"..." / r#"..."# / br#"..."#.
            if allow_rust_raw && (b == b'r' || (b == b'b' && i + 1 < bytes.len() && bytes[i + 1] == b'r')) {
                let prev_is_ident = i > 0 && is_ident_start_or_cont(bytes[i - 1]);
                if !prev_is_ident {
                    let mut j = if b == b'b' { i + 2 } else { i + 1 };
                    let mut hashes = 0usize;
                    while j < bytes.len() && bytes[j] == b'#' {
                        hashes += 1;
                        j += 1;
                    }
                    if j < bytes.len() && bytes[j] == b'"' {
                        j += 1;
                        while j < bytes.len() {
                            if bytes[j] == b'"' {
                                let mut matched = 0usize;
                                while matched < hashes
                                    && j + 1 + matched < bytes.len()
                                    && bytes[j + 1 + matched] == b'#'
                                {
                                    matched += 1;
                                }
                                if matched == hashes {
                                    j += 1 + hashes;
                                    break;
                                }
                            }
                            j += 1;
                        }
                        i = j;
                        continue;
                    }
                }
            }
            // Python triple-quoted strings.
            if allow_triple && (b == b'"' || b == b'\'') && i + 2 < bytes.len() && bytes[i + 1] == b && bytes[i + 2] == b {
                let q = b;
                i += 3;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                        continue;
                    }
                    if i + 2 < bytes.len() && bytes[i] == q && bytes[i + 1] == q && bytes[i + 2] == q {
                        i += 3;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            // Double-quoted strings.
            if b == b'"' {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                        continue;
                    }
                    if bytes[i] == b'"' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            // Single-quoted strings / char literals (skip Rust lifetimes like `'a`).
            if b == b'\'' {
                if allow_rust_lifetime && i + 1 < bytes.len() && (bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] == b'_') {
                    let mut j = i + 2;
                    while j < bytes.len() && is_ident_start_or_cont(bytes[j]) {
                        j += 1;
                    }
                    if j >= bytes.len() || bytes[j] != b'\'' {
                        i = j;
                        continue;
                    }
                }
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                        continue;
                    }
                    if bytes[i] == b'\'' {
                        i += 1;
                        break;
                    }
                    if bytes[i] == b'\n' || bytes[i] == b'\r' {
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            // JS/TS template strings.
            if allow_backtick && b == b'`' {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                        continue;
                    }
                    if bytes[i] == b'`' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
        }
        if matches!(b, b'(' | b')' | b'[' | b']' | b'{' | b'}') {
            out.push(BracketTok {
                byte: i,
                ch: b as char,
            });
        }
        i += 1;
    }
    out
}

fn find_bracket_pair(tokens: &[BracketTok], start_idx: usize) -> Option<(BracketTok, BracketTok)> {
    let tok = tokens[start_idx];
    let want = matching_bracket(tok.ch)?;
    if is_open_bracket(tok.ch) {
        let mut depth = 0usize;
        for &t in &tokens[start_idx..] {
            if t.ch == tok.ch {
                depth += 1;
            } else if t.ch == want {
                depth -= 1;
                if depth == 0 {
                    return Some((tok, t));
                }
            }
        }
    } else if is_close_bracket(tok.ch) {
        let mut depth = 0usize;
        for &t in tokens[..=start_idx].iter().rev() {
            if t.ch == tok.ch {
                depth += 1;
            } else if t.ch == want {
                depth -= 1;
                if depth == 0 {
                    return Some((t, tok));
                }
            }
        }
    }
    None
}

pub(super) fn execute_bracket_match(
    core: &CodeEditorCore,
    req: &Value,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
    rev: u64,
) -> String {
    let cfg = core.config();
    let norm = normalize_lang(json_str(req, "lang").unwrap_or(&cfg.lang));
    let syntax = is_syntax_bracket_lang(norm);
    let mode = if syntax { "syntax" } else { "text" };
    let do_jump = json_bool(req, "jump", true);

    if core.is_paged() {
        let mut obj = base_reply("no_change", "paged_unsupported", "bracket match skipped for paged document", req_id, doc_id, gen, query_gen, rev);
        obj["found"] = json!(false);
        obj["mode"] = json!(mode);
        return obj.to_string();
    }

    let text = core.text();
    let li = LineIndex::build(&text);
    let cur = core.editor_lock().cursor();
    let cur_byte = li.cursor_to_byte(&text, cur.line, cur.index);
    let tokens = scan_brackets(&text, norm, syntax);

    let prev_byte = if cur_byte > 0 {
        let mut p = cur_byte - 1;
        while p > 0 && !text.is_char_boundary(p) {
            p -= 1;
        }
        Some(p)
    } else {
        None
    };

    let picked_idx = tokens
        .iter()
        .position(|t| t.byte == cur_byte)
        .or_else(|| prev_byte.and_then(|pb| tokens.iter().position(|t| t.byte == pb)));

    let Some(start_idx) = picked_idx else {
        let mut obj = base_reply("no_change", "", "no bracket at cursor", req_id, doc_id, gen, query_gen, rev);
        obj["found"] = json!(false);
        obj["mode"] = json!(mode);
        return obj.to_string();
    };
    let Some((open_tok, close_tok)) = find_bracket_pair(&tokens, start_idx) else {
        let mut obj = base_reply("no_change", "", "no matching bracket found", req_id, doc_id, gen, query_gen, rev);
        obj["found"] = json!(false);
        obj["mode"] = json!(mode);
        return obj.to_string();
    };

    let src_tok = tokens[start_idx];
    let dst_tok = if src_tok.byte == open_tok.byte { close_tok } else { open_tok };
    let to_1based = |byte: usize| {
        let (l0, bc) = li.byte_to_line_col(&text, byte);
        let sc = byte_to_scalar_col(li.line_content(&text, l0), bc);
        (l0, sc)
    };
    let (open_l0, open_c0) = to_1based(open_tok.byte);
    let (close_l0, close_c0) = to_1based(close_tok.byte);
    let (dst_l0, dst_c0) = to_1based(dst_tok.byte);

    let mut unfolded = false;
    let mut scroll_line = 0usize;
    if do_jump {
        let hidden_before = core.fold_hidden_count();
        let uf = core.unfold_line(dst_l0);
        unfolded = uf || core.fold_hidden_count() < hidden_before;
        core.set_cursor_position(dst_l0, dst_c0);
        let line_h = core.config_line_height().max(1.0);
        scroll_line = {
            let mut editor = core.editor_lock();
            editor.with_buffer_mut(|b| {
                let mut scroll = b.scroll();
                if dst_l0 < scroll.line || dst_l0 >= scroll.line + 20 {
                    scroll.line = dst_l0.saturating_sub(2);
                    scroll.vertical = 0.0;
                    b.set_scroll(scroll);
                }
                b.set_redraw(true);
                scroll.line
            })
        };
        if let Some(y) = core.caret_offset_y() {
            core.request_caret_follow((y - 2.0 * line_h).max(0.0));
        }
    }

    let (cl0, cc0, sel) = core.cursor_info();
    let mut obj = base_reply("ok", "", "", req_id, doc_id, gen, query_gen, rev);
    obj["units"] = json!(COORD_UNITS);
    obj["found"] = json!(true);
    obj["mode"] = json!(mode);
    obj["bracket"] = json!(src_tok.ch.to_string());
    obj["open_line"] = json!((open_l0 + 1) as u64);
    obj["open_col"] = json!((open_c0 + 1) as u64);
    obj["close_line"] = json!((close_l0 + 1) as u64);
    obj["close_col"] = json!((close_c0 + 1) as u64);
    obj["target_line"] = json!((dst_l0 + 1) as u64);
    obj["target_col"] = json!((dst_c0 + 1) as u64);
    obj["cursor_line"] = json!((cl0 + 1) as u64);
    obj["cursor_col"] = json!((cc0 + 1) as u64);
    obj["sel_len"] = json!(sel as u64);
    obj["unfolded"] = json!(unfolded);
    obj["scroll_line"] = json!(scroll_line as u64);
    obj.to_string()
}

pub(super) fn execute_fold_at_cursor(
    core: &CodeEditorCore,
    req: &Value,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
    rev: u64,
) -> String {
    let op = json_str(req, "op").unwrap_or("toggle");
    let allow_line2_fallback = json_bool(req, "allow_line2_fallback", false);
    if core.is_paged() {
        let mut obj = base_reply("no_change", "paged_unsupported", "folding is disabled for paged documents", req_id, doc_id, gen, query_gen, rev);
        obj["changed"] = json!(false);
        obj["fold_hidden"] = json!(0u64);
        return obj.to_string();
    }

    let cur = core.editor_lock().cursor();
    let (win_line, _) = buf_cursor_to_char_pos(core, cur);
    let map = core.fresh_fold_map();
    let folded_set = core.folds.lock().unwrap().clone();

    let mut target: Option<super::fold::FoldRegion> = match op {
        "fold" => map
            .regions()
            .iter()
            .copied()
            .filter(|r| r.opener <= win_line && win_line <= r.end && !folded_set.contains(&r.opener))
            .max_by_key(|r| (r.opener, std::cmp::Reverse(r.end))),
        "unfold" => map
            .regions()
            .iter()
            .copied()
            .filter(|r| r.opener <= win_line && win_line <= r.end && folded_set.contains(&r.opener))
            .max_by_key(|r| (r.opener, std::cmp::Reverse(r.end))),
        "toggle" => map.innermost_region_containing(win_line).copied(),
        other => {
            return base_reply(
                "rejected",
                "unknown_op",
                &format!("unknown fold_at_cursor op '{other}'"),
                req_id,
                doc_id,
                gen,
                query_gen,
                rev,
            )
            .to_string();
        }
    };

    if target.is_none() && op == "toggle" && allow_line2_fallback {
        target = map.region_at(1).copied();
    }

    let Some(region) = target else {
        let hidden = core.fold_hidden_count();
        let (cl0, cc0, _) = core.cursor_info();
        let mut obj = base_reply("no_change", "", "no matching foldable region at cursor", req_id, doc_id, gen, query_gen, rev);
        obj["changed"] = json!(false);
        obj["folded"] = json!(false);
        obj["fold_hidden"] = json!(hidden as u64);
        obj["cursor_line"] = json!((cl0 + 1) as u64);
        obj["cursor_col"] = json!((cc0 + 1) as u64);
        return obj.to_string();
    };

    let now_folded = {
        let mut folds = core.folds.lock().unwrap();
        match op {
            "fold" => {
                folds.insert(region.opener);
                true
            }
            "unfold" => {
                folds.remove(&region.opener);
                false
            }
            _ => {
                if folds.contains(&region.opener) {
                    folds.remove(&region.opener);
                    false
                } else {
                    folds.insert(region.opener);
                    true
                }
            }
        }
    };
    if now_folded && win_line > region.opener {
        core.set_cursor_position(region.opener, 0);
    }

    let hidden = core.fold_hidden_count();
    let (cl0, cc0, _) = core.cursor_info();
    let mut obj = base_reply("ok", "", "", req_id, doc_id, gen, query_gen, rev);
    obj["units"] = json!(COORD_UNITS);
    obj["op"] = json!(op);
    obj["changed"] = json!(true);
    obj["folded"] = json!(now_folded);
    obj["opener_line"] = json!((region.opener + 1) as u64);
    obj["end_line"] = json!((region.end + 1) as u64);
    obj["fold_hidden"] = json!(hidden as u64);
    obj["cursor_line"] = json!((cl0 + 1) as u64);
    obj["cursor_col"] = json!((cc0 + 1) as u64);
    obj.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::code_editor::core::{code_editor, storage_key, CodeEditorConfig};
    use std::sync::Arc;

    fn make_editor(key: &str, lang: &str, text: &str, insert_spaces: bool, tab_width: u16) -> Arc<CodeEditorCore> {
        ensure_font_system_call();
        let mut cfg = CodeEditorConfig::default();
        cfg.lang = lang.to_owned();
        cfg.insert_spaces = insert_spaces;
        cfg.tab_width = tab_width;
        let sk = storage_key(key);
        let core = code_editor(&sk, &cfg);
        with_font_system(|fs| {
            core.rewrite(text, fs);
            core.bump_after_edit();
        });
        let _ = core.take_deltas();
        core
    }

    fn call(key: &str, payload: Value) -> Value {
        let raw = super::super::search::execute(key, &payload.to_string());
        serde_json::from_str(&raw).expect("valid JSON reply")
    }

    #[test]
    fn m7_line_edit_comment_indent_outdent_and_single_undo() {
        let key = "m7-struct-comment";
        let orig = "fn demo() {\r\n    let a = 1;\r\n\r\n    let b = 2;\r\n}";
        let core = make_editor(key, "rust", orig, true, 4);
        set_editor_selection_and_cursor(&core, true, (1, 0), (3, 14));

        let r = call(key, json!({"v":1,"action":"line_edit","op":"toggle_comment"}));
        assert_eq!(r["status"], "ok");
        assert_eq!(r["changed"], true);
        assert_eq!(
            core.text(),
            "fn demo() {\r\n    // let a = 1;\r\n\r\n    // let b = 2;\r\n}"
        );

        let r2 = call(key, json!({"v":1,"action":"line_edit","op":"toggle_comment"}));
        assert_eq!(r2["status"], "ok");
        assert_eq!(core.text(), orig);

        let ri = call(key, json!({"v":1,"action":"line_edit","op":"indent"}));
        assert_eq!(ri["status"], "ok");
        assert_eq!(
            core.text(),
            "fn demo() {\r\n        let a = 1;\r\n\r\n        let b = 2;\r\n}"
        );

        let ro = call(key, json!({"v":1,"action":"line_edit","op":"outdent"}));
        assert_eq!(ro["status"], "ok");
        assert_eq!(core.text(), orig);

        // Single undo reverts the outdent cleanly in one step.
        core.do_undo();
        assert_eq!(
            core.text(),
            "fn demo() {\r\n        let a = 1;\r\n\r\n        let b = 2;\r\n}"
        );

        // Plain text rejects toggle_comment explicitly.
        let pkey = "m7-struct-comment-plain";
        let pcore = make_editor(pkey, "plain", "hello\n", true, 4);
        let rp = call(pkey, json!({"v":1,"action":"line_edit","op":"toggle_comment"}));
        assert_eq!(rp["status"], "rejected");
        assert_eq!(rp["code"], "comment_unsupported");
        assert_eq!(pcore.text(), "hello\n");
    }

    #[test]
    fn m7_line_edit_move_duplicate_selection_direction_and_col0_boundary() {
        let key = "m7-struct-move";
        let orig = "one\ntwo\nthree\nfour";
        let core = make_editor(key, "rust", orig, true, 2);
        // Reversed selection ending at (2, 0) must affect ONLY line index 1 ("two").
        set_editor_selection_and_cursor(&core, true, (2, 0), (1, 0));

        let r = call(key, json!({"v":1,"action":"line_edit","op":"indent"}));
        assert_eq!(r["status"], "ok");
        assert_eq!(r["lines_affected"], 1);
        assert_eq!(r["selection_reversed"], true);
        assert_eq!(core.text(), "one\n  two\nthree\nfour");

        // Move down twice to reach EOF without trailing newline, then check bound no_change.
        let md1 = call(key, json!({"v":1,"action":"line_edit","op":"move_down"}));
        assert_eq!(md1["status"], "ok");
        assert_eq!(core.text(), "one\nthree\n  two\nfour");

        let md2 = call(key, json!({"v":1,"action":"line_edit","op":"move_down"}));
        assert_eq!(md2["status"], "ok");
        assert_eq!(core.text(), "one\nthree\nfour\n  two");

        let md3 = call(key, json!({"v":1,"action":"line_edit","op":"move_down"}));
        assert_eq!(md3["status"], "no_change");

        // Duplicate EOF line without trailing newline preserves EOF no-trailing-newline.
        let dup = call(key, json!({"v":1,"action":"line_edit","op":"duplicate_down"}));
        assert_eq!(dup["status"], "ok");
        assert_eq!(core.text(), "one\nthree\nfour\n  two\n  two");
    }

    #[test]
    fn m7_bracket_match_syntax_skips_strings_comments_and_plain_text_fallback() {
        let key = "m7-struct-bracket-rs";
        let rs = "fn demo<'a>() {\n    let s = \")}]\";\n    // }\n    let r = r#\"}\"#;\n    let x = 1;\n}\n";
        let core = make_editor(key, "rust", rs, true, 4);
        core.set_cursor_position(0, 14); // at '{'
        let r = call(key, json!({"v":1,"action":"bracket_match"}));
        assert_eq!(r["status"], "ok");
        assert_eq!(r["mode"], "syntax");
        assert_eq!(r["target_line"], 6);
        assert_eq!(r["target_col"], 1);
        assert_eq!(core.text(), rs);

        let pkey = "m7-struct-bracket-txt";
        let _pcore = make_editor(pkey, "plain", "(a \"(\" b))\n", true, 4);
        _pcore.set_cursor_position(0, 0);
        let rp = call(pkey, json!({"v":1,"action":"bracket_match"}));
        assert_eq!(rp["status"], "ok");
        assert_eq!(rp["mode"], "text");
        assert_eq!(rp["target_col"], 10);
    }

    #[test]
    fn m7_fold_at_cursor_innermost_unfold_and_find_reveal() {
        let key = "m7-struct-fold";
        let src = "mod outer {\n    fn inner() {\n        let secret = 1;\n    }\n    fn peer() {}\n}\n";
        let core = make_editor(key, "rust", src, true, 4);
        core.set_cursor_position(2, 8); // inside inner()

        let rf = call(key, json!({"v":1,"action":"fold_at_cursor","op":"fold"}));
        assert_eq!(rf["status"], "ok");
        assert_eq!(rf["opener_line"], 2);
        assert_eq!(rf["folded"], true);
        assert_eq!(core.fold_hidden_count(), 2);

        // Search hit inside folded block reveals it cleanly.
        let rs = call(key, json!({"v":1,"action":"open","query":"secret"}));
        assert_eq!(rs["status"], "ok");
        assert_eq!(core.fold_hidden_count(), 0);
        assert_eq!(core.text(), src);

        // Fold again then unfold explicitly at opener line.
        core.set_cursor_position(1, 4);
        let _ = call(key, json!({"v":1,"action":"fold_at_cursor","op":"fold"}));
        assert_eq!(core.fold_hidden_count(), 2);
        let ru = call(key, json!({"v":1,"action":"fold_at_cursor","op":"unfold"}));
        assert_eq!(ru["status"], "ok");
        assert_eq!(ru["folded"], false);
        assert_eq!(core.fold_hidden_count(), 0);
    }
}
