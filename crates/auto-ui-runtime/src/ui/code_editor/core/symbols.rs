//! PLAN-039 (M7): current-file symbol extraction, coordinate conversions,
//! read-only location capture, and relocation-aware navigation.
//!
//! All coordinates exposed over the `code_editor_search` bridge use explicit
//! units: [`COORD_UNITS`] (`1`-based line, `1`-based Unicode scalar column,
//! `0`-based UTF-8 byte offset). No external LSP process is ever spawned.

use cosmic_text::Edit;
use serde_json::{json, Value};

use super::search::PROTECTED_BYTES;
use super::{ensure_font_system_call, with_font_system, CodeEditorCore};

pub const COORD_UNITS: &str = "line_1_unicode_scalar_col_1_utf8_byte";
const MAX_ANCHOR_CHARS: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolEntry {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub container: String,
    pub depth: usize,
    pub line: usize,       // 1-based
    pub col: usize,        // 1-based Unicode scalar
    pub start_byte: usize, // UTF-8 byte offset
    pub end_byte: usize,   // UTF-8 byte offset
    pub anchor_text: String,
}

/// Convert a 0-based UTF-16 code-unit column within `line` into a 0-based
/// Unicode scalar (`char`) column. Clamps at the end of `line`.
#[allow(dead_code)]
pub(crate) fn utf16_col_to_scalar_col(line: &str, utf16_col: usize) -> usize {
    let mut u16_acc = 0usize;
    let mut scalar_idx = 0usize;
    for ch in line.chars() {
        let next_u16 = u16_acc + ch.len_utf16();
        if next_u16 > utf16_col {
            return scalar_idx;
        }
        u16_acc = next_u16;
        scalar_idx += 1;
        if u16_acc == utf16_col {
            return scalar_idx;
        }
    }
    scalar_idx
}

/// Convert a 0-based Unicode scalar (`char`) column within `line` into a
/// 0-based UTF-16 code-unit column. Clamps at the end of `line`.
#[allow(dead_code)]
pub(crate) fn scalar_col_to_utf16_col(line: &str, scalar_col: usize) -> usize {
    line.chars()
        .take(scalar_col)
        .map(char::len_utf16)
        .sum()
}

fn trim_anchor(line: &str) -> String {
    let trimmed = line.trim_end_matches(['\r', '\n']).trim();
    if trimmed.chars().count() <= MAX_ANCHOR_CHARS {
        trimmed.to_owned()
    } else {
        trimmed.chars().take(MAX_ANCHOR_CHARS).collect()
    }
}

fn base_reply(
    status: &str,
    code: &str,
    message: &str,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
    revision: u64,
) -> Value {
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
        "units": COORD_UNITS,
    })
}

fn json_i64(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn json_u64(v: Option<&Value>) -> Option<u64> {
    match v? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn json_str<'a>(v: &'a Value, name: &str) -> Option<&'a str> {
    v.get(name).and_then(Value::as_str)
}

fn json_bool(v: &Value, name: &str, default: bool) -> bool {
    v.get(name).and_then(Value::as_bool).unwrap_or(default)
}

fn current_scroll(core: &CodeEditorCore) -> (usize, f32) {
    let line_h = core.config_line_height().max(1.0);
    let scroll_line = {
        let ed = core.editor_lock();
        ed.with_buffer(|b| b.scroll().line)
    };
    let scroll_y = scroll_line as f32 * line_h;
    (scroll_line, scroll_y)
}

/// Capture `(byte_offset, scroll_line, scroll_y, anchor_text)` for a 0-based
/// `(line0, scalar_col0)` position in `core`. Strictly read-only.
pub(crate) fn location_metadata(
    core: &CodeEditorCore,
    line0: usize,
    col0: usize,
) -> (usize, usize, f32, String) {
    let snap = core.doc_snapshot();
    let total_lines = snap.line_count().max(1);
    let clamped_line = line0.min(total_lines - 1);
    let raw_line = snap.line(clamped_line);
    let content = raw_line.trim_end_matches(['\r', '\n']);
    let max_col = content.chars().count();
    let clamped_col = col0.min(max_col);
    let byte_offset = snap
        .point_to_byte(clamped_line, clamped_col)
        .unwrap_or_else(|| snap.line_start_byte(clamped_line));
    let anchor = trim_anchor(&raw_line);
    drop(snap);
    let (scroll_line, scroll_y) = current_scroll(core);
    (byte_offset, scroll_line, scroll_y, anchor)
}

fn detect_lang(config_lang: &str, file_path: &str) -> &'static str {
    let lower_path = file_path.trim().to_ascii_lowercase();
    if let Some(ext) = lower_path.rsplit('.').next() {
        if lower_path.contains('.') {
            match ext {
                "at" | "auto" => return "auto",
                "rs" => return "rust",
                "py" | "pyi" => return "python",
                "js" | "mjs" | "cjs" | "jsx" => return "javascript",
                "ts" | "mts" | "cts" | "tsx" => return "typescript",
                "md" | "markdown" => return "markdown",
                "json" => return "json",
                "toml" => return "toml",
                "txt" | "log" => return "plain",
                _ => {}
            }
        }
    }
    let l = config_lang.trim().to_ascii_lowercase();
    if l.contains("auto") {
        "auto"
    } else if l.contains("rust") {
        "rust"
    } else if l.contains("python") {
        "python"
    } else if l.contains("typescript") {
        "typescript"
    } else if l.contains("javascript") {
        "javascript"
    } else if l.contains("markdown") {
        "markdown"
    } else if l.contains("json") {
        "json"
    } else if l.contains("toml") {
        "toml"
    } else {
        "plain"
    }
}

fn is_ident_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '$'
}

fn take_ident(s: &str) -> &str {
    let end = s
        .char_indices()
        .take_while(|(_, ch)| is_ident_char(*ch))
        .map(|(i, ch)| i + ch.len_utf8())
        .last()
        .unwrap_or(0);
    &s[..end]
}

fn count_brace_delta(line: &str) -> i32 {
    let mut delta = 0i32;
    let mut in_str = false;
    let mut quote = '\0';
    let mut escaped = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_str {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
            } else if ch == quote {
                in_str = false;
            }
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'/') {
            break;
        }
        if ch == '"' || ch == '\'' {
            in_str = true;
            quote = ch;
            continue;
        }
        if ch == '{' {
            delta += 1;
        } else if ch == '}' {
            delta -= 1;
        }
    }
    delta
}

fn make_entry(
    idx: usize,
    name: String,
    kind: &str,
    container: &str,
    depth: usize,
    line0: usize,
    line_raw: &str,
    line_start_byte: usize,
    name_offset_in_line: usize,
) -> SymbolEntry {
    let col0 = line_raw[..name_offset_in_line.min(line_raw.len())]
        .chars()
        .count();
    let start_byte = line_start_byte + name_offset_in_line;
    let end_byte = start_byte + name.len();
    SymbolEntry {
        id: format!("sym:{idx}"),
        name,
        kind: kind.to_owned(),
        container: container.to_owned(),
        depth,
        line: line0 + 1,
        col: col0 + 1,
        start_byte,
        end_byte,
        anchor_text: trim_anchor(line_raw),
    }
}

fn strip_rust_prefixes(mut s: &str) -> &str {
    loop {
        let t = s.trim_start();
        if let Some(rest) = t.strip_prefix("pub") {
            let after_pub = if let Some(paren) = rest.strip_prefix('(') {
                match paren.find(')') {
                    Some(end) => &paren[end + 1..],
                    None => break,
                }
            } else if rest.starts_with(char::is_whitespace) {
                rest
            } else {
                break;
            };
            s = after_pub.trim_start();
            continue;
        }
        let mut matched = false;
        for kw in ["async ", "const ", "unsafe ", "extern "] {
            if let Some(rest) = t.strip_prefix(kw) {
                s = rest;
                matched = true;
                break;
            }
        }
        if !matched {
            return t;
        }
    }
    s.trim_start()
}

fn extract_symbols_from_text(text: &str, lang: &str) -> Vec<SymbolEntry> {
    let mut out = Vec::new();
    let mut byte_cursor = 0usize;
    match lang {
        "auto" => {
            let mut scope: Vec<(String, i32)> = Vec::new();
            let mut depth_braces = 0i32;
            let mut in_on_block: Option<i32> = None;
            for (line0, raw_incl) in text.split_inclusive('\n').enumerate() {
                let raw = raw_incl.trim_end_matches(['\r', '\n']);
                let line_start = byte_cursor;
                byte_cursor += raw_incl.len();
                let lead = raw.len() - raw.trim_start().len();
                let t = raw.trim_start();
                if t.is_empty() || t.starts_with("//") {
                    continue;
                }
                let mut matched_sym: Option<(&str, &str, usize, bool)> = None;
                for (kw, kind, opens_scope) in [
                    ("widget ", "widget", true),
                    ("store ", "store", true),
                    ("type ", "type", true),
                    ("spec ", "spec", true),
                    ("enum ", "enum", true),
                    ("ext ", "ext", true),
                    ("impl ", "impl", true),
                    ("pub fn ", "function", false),
                    ("fn ", "function", false),
                ] {
                    if let Some(rest) = t.strip_prefix(kw) {
                        let rest_trim = rest.trim_start();
                        let name = take_ident(rest_trim);
                        if !name.is_empty() {
                            let off = lead + kw.len() + (rest.len() - rest_trim.len());
                            matched_sym = Some((name, kind, off, opens_scope));
                            break;
                        }
                    }
                }
                if matched_sym.is_none() && in_on_block.is_some() && t.starts_with('.') && t.contains("->") {
                    let after_dot = &t[1..];
                    let name = take_ident(after_dot);
                    if !name.is_empty() {
                        matched_sym = Some((name, "handler", lead + 1, false));
                    }
                }
                if let Some((name, kind, off, opens_scope)) = matched_sym {
                    let container = scope.last().map(|(n, _)| n.as_str()).unwrap_or("");
                    let depth = scope.len();
                    out.push(make_entry(
                        out.len(),
                        name.to_owned(),
                        kind,
                        container,
                        depth,
                        line0,
                        raw,
                        line_start,
                        off,
                    ));
                    if opens_scope && t.contains('{') {
                        scope.push((name.to_owned(), depth_braces));
                    }
                } else if t.starts_with("on ") && t.contains('{') || t == "on{" {
                    if in_on_block.is_none() {
                        in_on_block = Some(depth_braces);
                    }
                }
                depth_braces += count_brace_delta(raw);
                while let Some((_, start_d)) = scope.last() {
                    if depth_braces <= *start_d {
                        scope.pop();
                    } else {
                        break;
                    }
                }
                if let Some(on_d) = in_on_block {
                    if depth_braces <= on_d {
                        in_on_block = None;
                    }
                }
            }
        }
        "rust" => {
            let mut scope: Vec<(String, i32)> = Vec::new();
            let mut depth_braces = 0i32;
            for (line0, raw_incl) in text.split_inclusive('\n').enumerate() {
                let raw = raw_incl.trim_end_matches(['\r', '\n']);
                let line_start = byte_cursor;
                byte_cursor += raw_incl.len();
                let t_full = raw.trim_start();
                if t_full.is_empty() || t_full.starts_with("//") || t_full.starts_with("#[") {
                    continue;
                }
                let t = strip_rust_prefixes(t_full);
                let prefix_len = raw.len() - t.len();
                let mut found: Option<(String, &str, usize, bool)> = None;
                for (kw, kind, opens) in [
                    ("mod ", "module", true),
                    ("struct ", "struct", true),
                    ("enum ", "enum", true),
                    ("trait ", "trait", true),
                    ("fn ", "function", false),
                ] {
                    if let Some(rest) = t.strip_prefix(kw) {
                        let rt = rest.trim_start();
                        let name = take_ident(rt);
                        if !name.is_empty() {
                            let off = prefix_len + kw.len() + (rest.len() - rt.len());
                            found = Some((name.to_owned(), kind, off, opens));
                            break;
                        }
                    }
                }
                if found.is_none() {
                    if let Some(rest) = t.strip_prefix("impl") {
                        if rest.starts_with(char::is_whitespace) || rest.starts_with('<') {
                            let header = rest.split('{').next().unwrap_or(rest).trim();
                            let label = if header.is_empty() { "impl" } else { header };
                            let off = prefix_len + (rest.find(|c: char| !c.is_whitespace()).unwrap_or(0)) + 4;
                            found = Some((label.to_owned(), "impl", off.min(raw.len()), true));
                        }
                    }
                }
                if let Some((name, kind, off, opens)) = found {
                    let container = scope.last().map(|(n, _)| n.as_str()).unwrap_or("");
                    let depth = scope.len();
                    out.push(make_entry(
                        out.len(),
                        name.clone(),
                        kind,
                        container,
                        depth,
                        line0,
                        raw,
                        line_start,
                        off,
                    ));
                    if opens && t_full.contains('{') {
                        scope.push((name, depth_braces));
                    }
                }
                depth_braces += count_brace_delta(raw);
                while let Some((_, start_d)) = scope.last() {
                    if depth_braces <= *start_d {
                        scope.pop();
                    } else {
                        break;
                    }
                }
            }
        }
        "python" => {
            let mut scope: Vec<(String, usize)> = Vec::new();
            for (line0, raw_incl) in text.split_inclusive('\n').enumerate() {
                let raw = raw_incl.trim_end_matches(['\r', '\n']);
                let line_start = byte_cursor;
                byte_cursor += raw_incl.len();
                let t = raw.trim_start();
                if t.is_empty() || t.starts_with('#') {
                    continue;
                }
                let indent = raw.len() - t.len();
                while let Some((_, prev_indent)) = scope.last() {
                    if indent <= *prev_indent {
                        scope.pop();
                    } else {
                        break;
                    }
                }
                for (kw, kind, opens) in [
                    ("class ", "class", true),
                    ("async def ", "function", true),
                    ("def ", "function", true),
                ] {
                    if let Some(rest) = t.strip_prefix(kw) {
                        let rt = rest.trim_start();
                        let name = take_ident(rt);
                        if !name.is_empty() {
                            let off = indent + kw.len() + (rest.len() - rt.len());
                            let container = scope.last().map(|(n, _)| n.as_str()).unwrap_or("");
                            let depth = scope.len();
                            out.push(make_entry(
                                out.len(),
                                name.to_owned(),
                                if depth > 0 && kind == "function" {
                                    "method"
                                } else {
                                    kind
                                },
                                container,
                                depth,
                                line0,
                                raw,
                                line_start,
                                off,
                            ));
                            if opens {
                                scope.push((name.to_owned(), indent));
                            }
                            break;
                        }
                    }
                }
            }
        }
        "javascript" | "typescript" => {
            let mut scope: Vec<(String, i32)> = Vec::new();
            let mut depth_braces = 0i32;
            for (line0, raw_incl) in text.split_inclusive('\n').enumerate() {
                let raw = raw_incl.trim_end_matches(['\r', '\n']);
                let line_start = byte_cursor;
                byte_cursor += raw_incl.len();
                let t_full = raw.trim_start();
                if t_full.is_empty() || t_full.starts_with("//") {
                    continue;
                }
                let t = t_full
                    .strip_prefix("export ")
                    .unwrap_or(t_full)
                    .trim_start();
                let t = t.strip_prefix("default ").unwrap_or(t).trim_start();
                let prefix_len = raw.len() - t.len();
                let mut found: Option<(&str, &str, usize, bool)> = None;
                for (kw, kind, opens) in [
                    ("class ", "class", true),
                    ("interface ", "interface", true),
                    ("type ", "type", false),
                    ("async function ", "function", false),
                    ("function ", "function", false),
                ] {
                    if let Some(rest) = t.strip_prefix(kw) {
                        let rt = rest.trim_start();
                        let name = take_ident(rt);
                        if !name.is_empty() {
                            let off = prefix_len + kw.len() + (rest.len() - rt.len());
                            found = Some((name, kind, off, opens));
                            break;
                        }
                    }
                }
                if let Some((name, kind, off, opens)) = found {
                    let container = scope.last().map(|(n, _)| n.as_str()).unwrap_or("");
                    let depth = scope.len();
                    out.push(make_entry(
                        out.len(),
                        name.to_owned(),
                        kind,
                        container,
                        depth,
                        line0,
                        raw,
                        line_start,
                        off,
                    ));
                    if opens && t_full.contains('{') {
                        scope.push((name.to_owned(), depth_braces));
                    }
                }
                depth_braces += count_brace_delta(raw);
                while let Some((_, start_d)) = scope.last() {
                    if depth_braces <= *start_d {
                        scope.pop();
                    } else {
                        break;
                    }
                }
            }
        }
        "markdown" => {
            let mut stack: Vec<(String, usize)> = Vec::new();
            let mut in_fence = false;
            for (line0, raw_incl) in text.split_inclusive('\n').enumerate() {
                let raw = raw_incl.trim_end_matches(['\r', '\n']);
                let line_start = byte_cursor;
                byte_cursor += raw_incl.len();
                let t = raw.trim_start();
                if t.starts_with("```") || t.starts_with("~~~") {
                    in_fence = !in_fence;
                    continue;
                }
                if in_fence || !t.starts_with('#') {
                    continue;
                }
                let level = t.chars().take_while(|&c| c == '#').count();
                if level == 0 || level > 6 {
                    continue;
                }
                let rest = &t[level..];
                if !rest.starts_with(' ') && !rest.starts_with('\t') {
                    continue;
                }
                let heading = rest.trim();
                if heading.is_empty() {
                    continue;
                }
                while let Some((_, lvl)) = stack.last() {
                    if *lvl >= level {
                        stack.pop();
                    } else {
                        break;
                    }
                }
                let container = stack.last().map(|(n, _)| n.as_str()).unwrap_or("");
                let depth = stack.len();
                let off = raw.find(heading).unwrap_or(0);
                out.push(make_entry(
                    out.len(),
                    heading.to_owned(),
                    "heading",
                    container,
                    depth,
                    line0,
                    raw,
                    line_start,
                    off,
                ));
                stack.push((heading.to_owned(), level));
            }
        }
        "toml" => {
            for (line0, raw_incl) in text.split_inclusive('\n').enumerate() {
                let raw = raw_incl.trim_end_matches(['\r', '\n']);
                let line_start = byte_cursor;
                byte_cursor += raw_incl.len();
                let t = raw.trim();
                if t.starts_with('[') && t.ends_with(']') {
                    let inner = t.trim_matches(['[', ']']).trim();
                    if !inner.is_empty() {
                        let off = raw.find(inner).unwrap_or(0);
                        out.push(make_entry(
                            out.len(),
                            inner.to_owned(),
                            "section",
                            "",
                            0,
                            line0,
                            raw,
                            line_start,
                            off,
                        ));
                    }
                }
            }
        }
        "json" => {
            let mut depth = 0i32;
            for (line0, raw_incl) in text.split_inclusive('\n').enumerate() {
                let raw = raw_incl.trim_end_matches(['\r', '\n']);
                let line_start = byte_cursor;
                byte_cursor += raw_incl.len();
                let t = raw.trim_start();
                if depth == 1 && t.starts_with('"') {
                    if let Some(close) = t[1..].find('"') {
                        let key = &t[1..1 + close];
                        if t[1 + close + 1..].trim_start().starts_with(':') && !key.is_empty() {
                            let off = raw.find(key).unwrap_or(0);
                            out.push(make_entry(
                                out.len(),
                                key.to_owned(),
                                "key",
                                "",
                                0,
                                line0,
                                raw,
                                line_start,
                                off,
                            ));
                        }
                    }
                }
                depth += count_brace_delta(raw);
            }
        }
        _ => {}
    }
    out
}

fn try_map_ape_outline(core: &CodeEditorCore, text: &str) -> Option<Vec<SymbolEntry>> {
    let raw = core.ape_outline_json();
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return None;
    }
    let arr: Value = serde_json::from_str(trimmed).ok()?;
    let items = arr.as_array()?;
    if items.is_empty() {
        return None;
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let mut line_starts = Vec::with_capacity(lines.len());
    let mut acc = 0usize;
    for l in &lines {
        line_starts.push(acc);
        acc += l.len() + 1;
    }
    let mut out = Vec::with_capacity(items.len());
    for (idx, it) in items.iter().enumerate() {
        let name = it
            .get("name")
            .or_else(|| it.get("label"))
            .or_else(|| it.get("title"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        if name.is_empty() {
            continue;
        }
        let kind = it
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("symbol")
            .to_owned();
        let line0 = it
            .get("line")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(0)
            .min(lines.len().saturating_sub(1));
        let col0 = it
            .get("col")
            .or_else(|| it.get("column"))
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(0);
        let depth = it
            .get("depth")
            .or_else(|| it.get("level"))
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(0);
        let container = it
            .get("container")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let raw_line = lines.get(line0).copied().unwrap_or("").trim_end_matches('\r');
        let byte_col = raw_line
            .char_indices()
            .nth(col0)
            .map(|(i, _)| i)
            .unwrap_or(0);
        let start_byte = line_starts.get(line0).copied().unwrap_or(0) + byte_col;
        out.push(SymbolEntry {
            id: format!("sym:{idx}"),
            name: name.clone(),
            kind,
            container,
            depth,
            line: line0 + 1,
            col: col0 + 1,
            start_byte,
            end_byte: start_byte + name.len(),
            anchor_text: trim_anchor(raw_line),
        });
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn entry_to_json(e: &SymbolEntry) -> Value {
    json!({
        "id": e.id,
        "name": e.name,
        "kind": e.kind,
        "container": e.container,
        "depth": e.depth,
        "line": e.line,
        "col": e.col,
        "start_byte": e.start_byte,
        "end_byte": e.end_byte,
        "anchor_text": e.anchor_text,
    })
}

pub(super) fn execute_symbols(
    core: &CodeEditorCore,
    req: &Value,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
    rev: u64,
) -> String {
    if core.is_paged() || core.doc_snapshot().len_bytes() >= PROTECTED_BYTES {
        let mut obj = base_reply("ok", "", "", req_id, doc_id, gen, query_gen, rev);
        obj["source"] = json!("none");
        obj["symbols"] = json!([]);
        obj["count"] = json!(0u64);
        return obj.to_string();
    }
    let file_path = json_str(req, "file_path").unwrap_or("");
    let text = core.text();
    let (source, entries) = if let Some(ape_items) = try_map_ape_outline(core, &text) {
        ("ape", ape_items)
    } else {
        let lang = detect_lang(&core.config().lang, file_path);
        let items = extract_symbols_from_text(&text, lang);
        if items.is_empty() {
            ("none", items)
        } else {
            ("builtin", items)
        }
    };
    let count = entries.len();
    let mut obj = base_reply("ok", "", "", req_id, doc_id, gen, query_gen, rev);
    obj["source"] = json!(source);
    obj["count"] = json!(count as u64);
    obj["symbols"] = Value::Array(entries.iter().map(entry_to_json).collect());
    obj.to_string()
}

pub(super) fn execute_capture_location(
    core: &CodeEditorCore,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
    rev: u64,
) -> String {
    let (l0, c0, sel) = core.cursor_info();
    let (byte_offset, scroll_line, scroll_y, anchor_text) = location_metadata(core, l0, c0);
    let mut obj = base_reply("ok", "", "", req_id, doc_id, gen, query_gen, rev);
    obj["line"] = json!((l0 + 1) as u64);
    obj["col"] = json!((c0 + 1) as u64);
    obj["sel_len"] = json!(sel as u64);
    obj["byte_offset"] = json!(byte_offset as u64);
    obj["scroll_line"] = json!(scroll_line as u64);
    obj["scroll_y"] = json!(scroll_y);
    obj["anchor_text"] = json!(anchor_text);
    obj.to_string()
}

fn find_relocated_line(
    snap: &super::rope::RopeSnapshot,
    origin_line0: usize,
    anchor: &str,
    symbol_name: &str,
) -> Option<usize> {
    let total = snap.line_count();
    if total == 0 {
        return None;
    }
    let anchor_norm = anchor.trim();
    let sym_norm = symbol_name.trim();
    if anchor_norm.is_empty() && sym_norm.is_empty() {
        return None;
    }
    let matches_line = |l0: usize| -> bool {
        let raw = snap.line(l0);
        let trimmed = raw.trim_end_matches(['\r', '\n']).trim();
        if !anchor_norm.is_empty() && trimmed == anchor_norm {
            return true;
        }
        false
    };
    let matches_symbol = |l0: usize| -> bool {
        if sym_norm.is_empty() {
            return false;
        }
        let raw = snap.line(l0);
        let trimmed = raw.trim_end_matches(['\r', '\n']).trim();
        if !trimmed.contains(sym_norm) {
            return false;
        }
        // Require a declaration-like token before falling back.
        for kw in ["fn ", "def ", "class ", "struct ", "enum ", "trait ", "widget ", "store ", "type ", "function ", "interface ", "#"] {
            if trimmed.contains(kw) {
                return true;
            }
        }
        false
    };
    let base = origin_line0.min(total - 1);
    for pass in 0..2 {
        let check: &dyn Fn(usize) -> bool = if pass == 0 {
            &matches_line
        } else {
            &matches_symbol
        };
        if check(base) {
            return Some(base);
        }
        for delta in 1..total {
            let down = base + delta;
            if down < total && check(down) {
                return Some(down);
            }
            if delta <= base {
                let up = base - delta;
                if check(up) {
                    return Some(up);
                }
            }
        }
    }
    None
}

pub(super) fn execute_navigate_to(
    core: &CodeEditorCore,
    req: &Value,
    req_id: &str,
    doc_id: i64,
    gen: i64,
    query_gen: u64,
    rev: u64,
) -> String {
    let line_1 = json_i64(req.get("line")).unwrap_or(1);
    let col_1 = json_i64(req.get("col")).unwrap_or(1);
    let expected_rev = json_u64(req.get("expected_revision"));
    let require_relocate = json_bool(req, "require_relocate", false);
    let anchor_text = json_str(req, "anchor_text").unwrap_or("");
    let symbol_name = json_str(req, "symbol_name").unwrap_or("");
    let requested_scroll = json_i64(req.get("scroll_line"));

    let snap = core.doc_snapshot();
    let total_lines = snap.line_count().max(1);
    let mut target_line_0 = (line_1.max(1) as usize - 1).min(total_lines - 1);
    let mut relocated = false;

    if let Some(exp_rev) = expected_rev {
        if exp_rev != rev {
            if let Some(found_line) = find_relocated_line(&snap, target_line_0, anchor_text, symbol_name) {
                target_line_0 = found_line;
                relocated = true;
            } else if require_relocate {
                return base_reply(
                    "rejected",
                    "stale_unrelocatable",
                    "symbol location changed and could not be relocated",
                    req_id,
                    doc_id,
                    gen,
                    query_gen,
                    rev,
                )
                .to_string();
            }
        }
    }

    let raw_line = snap.line(target_line_0);
    let content = raw_line.trim_end_matches(['\r', '\n']);
    let max_col_1 = content.chars().count() + 1;
    let target_col_0 = ((col_1.max(1) as usize).min(max_col_1)) - 1;
    drop(snap);

    ensure_font_system_call();
    let win_line = {
        let paged = core.paged.lock().unwrap();
        let base = paged.as_ref().map_or(0, |st| st.base_line);
        target_line_0.saturating_sub(base)
    };
    let hidden_before = core.fold_hidden_count();
    let unfolded_flag = core.unfold_line(win_line);
    let unfolded = unfolded_flag || core.fold_hidden_count() < hidden_before;

    core.set_cursor_position(target_line_0, target_col_0);

    let line_h = core.config_line_height().max(1.0);
    let vp_h = core.layout_info.lock().unwrap().viewport_h;
    let visible_rows = if vp_h > line_h {
        (vp_h / line_h).floor().max(1.0) as usize
    } else {
        20
    };
    let final_scroll_line = {
        let mut editor = core.editor_lock();
        editor.with_buffer_mut(|b| {
            let mut scroll = b.scroll();
            if let Some(req_s) = requested_scroll {
                let rs = req_s.max(0) as usize;
                if win_line >= rs && win_line < rs.saturating_add(visible_rows) {
                    scroll.line = rs;
                } else {
                    scroll.line = win_line.saturating_sub(visible_rows / 2);
                }
            } else if win_line < scroll.line || win_line >= scroll.line.saturating_add(visible_rows) {
                scroll.line = win_line.saturating_sub(visible_rows / 2);
            }
            scroll.vertical = 0.0;
            b.set_scroll(scroll);
            b.set_redraw(true);
            scroll.line
        })
    };
    with_font_system(|fs| {
        let mut editor = core.editor_lock();
        editor.with_buffer_mut(|b| {
            b.shape_until_scroll(fs, false);
            b.set_redraw(true);
        });
    });
    if let Some(y) = core.caret_offset_y() {
        core.request_caret_follow((y - (vp_h * 0.4).max(2.0 * line_h)).max(0.0));
    }

    let (l0, c0, sel) = core.cursor_info();
    let (byte_offset, scroll_line, scroll_y, _) = location_metadata(core, l0, c0);
    let mut obj = base_reply("ok", "", "", req_id, doc_id, gen, query_gen, rev);
    obj["cursor_line"] = json!((l0 + 1) as u64);
    obj["cursor_col"] = json!((c0 + 1) as u64);
    obj["sel_len"] = json!(sel as u64);
    obj["byte_offset"] = json!(byte_offset as u64);
    obj["scroll_line"] = json!(scroll_line.max(final_scroll_line) as u64);
    obj["scroll_y"] = json!(scroll_y);
    obj["unfolded"] = json!(unfolded);
    obj["relocated"] = json!(relocated);
    obj["visible"] = json!(win_line >= scroll_line && win_line < scroll_line.saturating_add(visible_rows));
    obj.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::code_editor::core::{
        code_editor, storage_key, CodeEditorConfig, CodeEditorCore,
    };
    use std::sync::Arc;

    fn make_editor(key: &str, lang: &str, text: &str) -> Arc<CodeEditorCore> {
        ensure_font_system_call();
        let mut cfg = CodeEditorConfig::default();
        cfg.lang = lang.to_owned();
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
    fn m7_symbols_extracts_nested_and_duplicate_names_across_languages() {
        let rs_src = "mod demo {\n    impl Alpha {\n        fn helper() {}\n        fn helper() {}\n    }\n}\n";
        let py_src = "class Box:\n    def run(self):\n        pass\n    def run(self):\n        pass\n";
        let md_src = "# Root\n## Child\n### Grand\n";
        let at_src = "widget App {\n    on {\n        .Jump -> {}\n    }\n}\nfn helper() {}\n";

        let rs = extract_symbols_from_text(rs_src, "rust");
        let helpers: Vec<_> = rs.iter().filter(|s| s.name == "helper").collect();
        assert_eq!(helpers.len(), 2);
        assert_ne!(helpers[0].id, helpers[1].id);
        assert_eq!(helpers[1].container, "Alpha");
        assert_eq!(helpers[1].line, 4);

        let py = extract_symbols_from_text(py_src, "python");
        assert_eq!(py.len(), 3);
        assert_eq!(py[1].kind, "method");
        assert_eq!(py[1].container, "Box");
        assert_eq!(py[2].line, 4);

        let md = extract_symbols_from_text(md_src, "markdown");
        assert_eq!(md.len(), 3);
        assert_eq!(md[1].container, "Root");
        assert_eq!(md[2].depth, 2);

        let at = extract_symbols_from_text(at_src, "auto");
        assert!(at.iter().any(|s| s.name == "App" && s.kind == "widget"));
        assert!(at.iter().any(|s| s.name == "Jump" && s.kind == "handler"));
        assert!(at.iter().any(|s| s.name == "helper" && s.kind == "function"));
    }

    #[test]
    fn m7_symbols_unicode_cjk_emoji_and_utf16_coordinate_roundtrip() {
        let line = "中文😀abc";
        // 中文 = 2 scalars / 2 UTF-16; 😀 = 1 scalar / 2 UTF-16; abc = 3 / 3.
        assert_eq!(scalar_col_to_utf16_col(line, 0), 0);
        assert_eq!(scalar_col_to_utf16_col(line, 2), 2);
        assert_eq!(scalar_col_to_utf16_col(line, 3), 4);
        assert_eq!(scalar_col_to_utf16_col(line, 4), 5);
        assert_eq!(utf16_col_to_scalar_col(line, 0), 0);
        assert_eq!(utf16_col_to_scalar_col(line, 2), 2);
        assert_eq!(utf16_col_to_scalar_col(line, 4), 3);
        assert_eq!(utf16_col_to_scalar_col(line, 5), 4);

        let key = "m7-sym-unicode";
        let _core = make_editor(key, "plain", "top\n中文😀abc\n");
        let g = call(key, json!({"v":1,"action":"goto","target":"2:4"}));
        assert_eq!(g["status"], "ok");
        assert_eq!(g["units"], COORD_UNITS);
        let cap = call(key, json!({"v":1,"action":"capture_location"}));
        assert_eq!(cap["line"], 2);
        assert_eq!(cap["col"], 4);
        assert_eq!(cap["byte_offset"], "top\n中文😀".len() as u64);
    }

    #[test]
    fn m7_symbols_navigate_relocates_after_insert_rejects_deleted_and_unfolds() {
        let key = "m7-sym-reloc";
        let mut src = String::from("fn header() {\n    let a = 1;\n    let b = 2;\n}\n");
        for i in 0..30 {
            src.push_str(&format!("// pad {i}\n"));
        }
        src.push_str("fn target_fn() {}\n");
        let core = make_editor(key, "rust", &src);
        let syms = call(key, json!({"v":1,"action":"symbols","file_path":"demo.rs"}));
        assert_eq!(syms["source"], "builtin");
        let rev0 = syms["revision"].as_u64().unwrap();
        let tgt = syms["symbols"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == "target_fn")
            .unwrap()
            .clone();
        let orig_line = tgt["line"].as_u64().unwrap();

        // Insert 3 lines at top.
        with_font_system(|fs| {
            core.rewrite(&format!("\n\n\n{src}"), fs);
            core.bump_after_edit();
        });

        let nav = call(
            key,
            json!({
                "v": 1,
                "action": "navigate_to",
                "line": orig_line,
                "col": 1,
                "expected_revision": rev0,
                "require_relocate": true,
                "anchor_text": tgt["anchor_text"],
                "symbol_name": "target_fn",
            }),
        );
        assert_eq!(nav["status"], "ok");
        assert_eq!(nav["relocated"], true);
        assert_eq!(nav["cursor_line"], orig_line + 3);

        // Deleted / nonexistent symbol rejects without moving cursor.
        let before = core.cursor_info();
        let rej = call(
            key,
            json!({
                "v": 1,
                "action": "navigate_to",
                "line": 1,
                "col": 1,
                "expected_revision": rev0,
                "require_relocate": true,
                "anchor_text": "fn deleted_symbol_xyz() {}",
                "symbol_name": "deleted_symbol_xyz",
            }),
        );
        assert_eq!(rej["status"], "rejected");
        assert_eq!(rej["code"], "stale_unrelocatable");
        assert_eq!(core.cursor_info(), before);

        // Fold line 0..3 and jump inside line 2 -> auto unfolds without dirtying.
        let key2 = "m7-sym-unfold";
        let core2 = make_editor(key2, "rust", "fn outer() {\n    let x = 1;\n    let y = 2;\n}\n");
        core2.set_cursor_position(0, 0);
        let _ = core2.fold_toggle(0);
        let rev2 = core2.revision();
        let nav2 = call(
            key2,
            json!({
                "v": 1,
                "action": "navigate_to",
                "line": 2,
                "col": 1,
                "expected_revision": rev2,
            }),
        );
        assert_eq!(nav2["status"], "ok");
        assert_eq!(nav2["cursor_line"], 2);
        assert_eq!(core2.revision(), rev2);
    }

    #[test]
    fn m7_symbols_plain_text_returns_none_without_spawning_external_service() {
        let key = "m7-sym-plain";
        let _core = make_editor(key, "plain", "just some notes\nsecond line\n");
        let r = call(key, json!({"v":1,"action":"symbols","file_path":"notes.txt"}));
        assert_eq!(r["status"], "ok");
        assert_eq!(r["source"], "none");
        assert_eq!(r["count"], 0);
        assert_eq!(r["symbols"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn m7_symbols_enter_key_bumps_revision() {
        use crate::ui::code_editor::core::{EditorInput, EditorKey, EditorModifiers, NullClipboard};
        let key = "m7-sym-enter-rev";
        let core = make_editor(key, "rust", "fn a() {}\n");
        core.set_focused(true);
        let rev0 = core.revision();
        let mut clip = NullClipboard;
        with_font_system(|fs| {
            core.set_cursor_position(0, 0);
            let out = core.handle_input(
                fs,
                EditorInput::KeyPressed {
                    key: EditorKey::Enter,
                    text: None,
                    modifiers: EditorModifiers::none(),
                },
                &mut clip,
            );
            assert!(out.text_changed, "Enter must report text_changed");
        });
        assert!(core.revision() > rev0, "Enter must bump document revision");
        assert!(core.text().starts_with('\n') || core.text().starts_with("\r\n"), "Enter must insert newline");
    }
}
