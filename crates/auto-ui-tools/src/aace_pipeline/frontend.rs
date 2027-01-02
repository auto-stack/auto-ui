//! Native Rust AGE frontend runner, AST tree loader, Store canonicalizer,
//! and oversized-file chunked frontend verifier.
//!
//! Direct Rust port of:
//! - `auto-lang/scripts/aace_ui.py` (`Node`, `read_tree`)
//! - `auto-ui/scripts/aace_store_frontend.py` (`canonical`, `_chunk_large_module`, `parse_store_module`)

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Instant;

use regex::Regex;
use serde_json::{json, Value};

use crate::aace_pipeline::package::{headers_tokens, lex_store, StoreReader};
use crate::aace_pipeline::{sha256_bytes_hex, sha256_file_hex, write_json_pretty};

/// Parsed AGE AST node with original UTF-8 byte spans.
#[derive(Debug, Clone)]
pub struct AstNode {
    pub role: String,
    pub kind: String,
    pub start: usize,
    pub end: usize,
    pub children: Vec<AstNode>,
}

/// Owning AST tree (keeps source bytes once alongside root node).
#[derive(Debug, Clone)]
pub struct AstTree {
    pub source: Vec<u8>,
    pub root: AstNode,
}

impl AstTree {
    pub fn text<'a>(&'a self, node: &AstNode) -> &'a str {
        std::str::from_utf8(&self.source[node.start..node.end]).unwrap_or("")
    }

    pub fn walk<'a>(&'a self) -> Vec<&'a AstNode> {
        let mut out = Vec::new();
        fn rec<'a>(n: &'a AstNode, out: &mut Vec<&'a AstNode>) {
            out.push(n);
            for c in &n.children {
                rec(c, out);
            }
        }
        rec(&self.root, &mut out);
        out
    }
}

impl AstNode {
    pub fn one(&self, kind: Option<&str>, role: Option<&str>) -> Result<&AstNode, String> {
        let found: Vec<&AstNode> = self
            .children
            .iter()
            .filter(|c| kind.map_or(true, |k| c.kind == k) && role.map_or(true, |r| c.role == r))
            .collect();
        if found.len() != 1 {
            return Err(format!(
                "{} @ {}..{}: expected one {:?}/{:?}, found {}",
                self.kind,
                self.start,
                self.end,
                kind,
                role,
                found.len()
            ));
        }
        Ok(found[0])
    }

    pub fn parts<'a>(&'a self, kind: &str) -> Vec<&'a AstNode> {
        self.children.iter().filter(|c| c.kind == kind).collect()
    }

    pub fn role_node(&self, role: &str) -> Result<&AstNode, String> {
        self.one(None, Some(role))
    }

    pub fn walk<'a>(&'a self) -> Vec<&'a AstNode> {
        let mut out = Vec::new();
        fn rec<'a>(n: &'a AstNode, out: &mut Vec<&'a AstNode>) {
            out.push(n);
            for c in &n.children {
                rec(c, out);
            }
        }
        rec(self, &mut out);
        out
    }
}

/// Parse the `FRONTEND=generated-auto-av ... \nDIAGS\nAST\nAST\n...` report emitted by `ui-frontend`.
pub fn read_tree(data: Vec<u8>, report: &str) -> Result<AstTree, String> {
    let Some((header, payload)) = report.split_once("\nDIAGS\n") else {
        let preview = &report[..report.len().min(600)];
        return Err(format!("aace.frontend/diagnostics: {preview}"));
    };
    if !payload.starts_with("AST\nAST\n") {
        let preview = &payload[..payload.len().min(600)];
        return Err(format!("aace.frontend/diagnostics: {preview}"));
    }
    let first: Vec<&str> = header.lines().take(4).collect();
    if !(first.len() == 3 || (first.len() == 4 && first[3] == "CST"))
        || first[0] != "FRONTEND=generated-auto-av"
        || first[1] != "GRAMMAR=auto-source/age-package+auto-ui-component"
        || !first[2].starts_with("RC=")
    {
        return Err(format!("aace.frontend/wrong-grammar: {first:?}"));
    }
    let expected_rc: usize = first[2][3..]
        .parse()
        .map_err(|e| format!("aace.frontend/bad-rc: {e}"))?;
    let rows: Vec<&str> = payload.lines().skip(2).collect();
    if rows.is_empty() || rows.len() != expected_rc {
        return Err(format!(
            "aace.frontend/invalid-ast-size: expected {expected_rc}, got {}",
            rows.len()
        ));
    }

    let mut nodes: Vec<(isize, AstNode)> = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let cols: Vec<&str> = row.split_whitespace().collect();
        if cols.len() != 7 {
            return Err(format!("aace.frontend/bad-row {i}: {row}"));
        }
        let parent: isize = cols[0]
            .parse()
            .map_err(|e| format!("aace.frontend/bad-parent {i}: {e}"))?;
        let role = cols[1].to_owned();
        let kind = cols[2].to_owned();
        let Some((lo_s, hi_s)) = cols[3].split_once("..") else {
            return Err(format!("aace.frontend/bad-span {i}: {}", cols[3]));
        };
        let lo: usize = lo_s.parse().map_err(|_| format!("bad lo at {i}"))?;
        let hi: usize = hi_s.parse().map_err(|_| format!("bad hi at {i}"))?;
        if (cols[4], cols[5], cols[6]) != ("0", "0", "0") || !(lo <= hi && hi <= data.len()) {
            return Err(format!("aace.frontend/recovered-or-invalid-row {i}"));
        }
        if i == 0 {
            if parent != -1 || kind != "program" {
                return Err("aace.frontend/expected-program-root".to_owned());
            }
            nodes.push((
                -1,
                AstNode {
                    role,
                    kind,
                    start: 0,
                    end: data.len(),
                    children: Vec::new(),
                },
            ));
        } else {
            if parent < 0 || (parent as usize) >= i {
                return Err(format!("aace.frontend/invalid-parent {parent} at {i}"));
            }
            // Reject spans splitting UTF-8 code points.
            std::str::from_utf8(&data[lo..hi])
                .map_err(|e| format!("aace.frontend/bad-utf8-span at {i}: {e}"))?;
            nodes.push((
                parent,
                AstNode {
                    role,
                    kind,
                    start: lo,
                    end: hi,
                    children: Vec::new(),
                },
            ));
        }
    }

    // Build tree bottom-up so children stay in original order.
    let mut built: Vec<Option<AstNode>> = nodes.into_iter().map(|(p, n)| Some((p, n))).map(|x| x.map(|(_, n)| n)).collect();
    // Need parent indices separately.
    let parents: Vec<isize> = rows
        .iter()
        .map(|r| r.split_whitespace().next().unwrap().parse::<isize>().unwrap())
        .collect();
    let mut children_map: Vec<Vec<usize>> = vec![Vec::new(); built.len()];
    for (i, &p) in parents.iter().enumerate().skip(1) {
        children_map[p as usize].push(i);
    }
    fn assemble(idx: usize, built: &mut [Option<AstNode>], cmap: &[Vec<usize>]) -> AstNode {
        let mut node = built[idx].take().unwrap();
        let kids = &cmap[idx];
        node.children.reserve(kids.len());
        for &c in kids {
            node.children.push(assemble(c, built, cmap));
        }
        node
    }
    let root = assemble(0, &mut built, &children_map);
    Ok(AstTree { source: data, root })
}

// ---------------------------------------------------------------------------
// Store canonicalizer (`aace_store_frontend.py::canonical`)
// ---------------------------------------------------------------------------

fn project_is_blocks(buf: &str) -> (String, usize) {
    let re_is = Regex::new(r"(?m)^([ \t]*)is\s+([A-Za-z_][A-Za-z0-9_.]*)\s*\{").unwrap();
    let bytes = buf.as_bytes();
    let mut out = String::with_capacity(buf.len());
    let mut pos = 0usize;
    let mut count = 0usize;

    while let Some(m) = re_is.find_at(buf, pos) {
        let cap = re_is.captures(&buf[m.start()..m.end()]).unwrap();
        let indent = &cap[1];
        let subj = &cap[2];
        let mut i = m.end();
        let mut depth = 1usize;
        let mut in_str = false;
        while i < bytes.len() && depth > 0 {
            let b = bytes[i];
            if in_str {
                if b == b'\\' {
                    i += 2;
                    continue;
                }
                if b == b'"' {
                    in_str = false;
                }
            } else if b == b'"' {
                in_str = true;
            } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                i = bytes[i..]
                    .iter()
                    .position(|&x| x == b'\n')
                    .map(|off| i + off + 1)
                    .unwrap_or(bytes.len());
                continue;
            } else if b == b'{' {
                depth += 1;
            } else if b == b'}' {
                depth -= 1;
            }
            i += 1;
        }
        if depth != 0 {
            out.push_str(&buf[pos..m.end()]);
            pos = m.end();
            continue;
        }
        let inner = &buf[m.end()..i - 1];
        let ib = inner.as_bytes();
        let mut arms: Vec<(&str, &str)> = Vec::new();
        let mut j = 0usize;
        let mut ok = true;
        while j < ib.len() {
            while j < ib.len() && matches!(ib[j], b' ' | b'\t' | b'\r' | b'\n') {
                j += 1;
            }
            if j >= ib.len() {
                break;
            }
            if j + 1 < ib.len() && ib[j] == b'/' && ib[j + 1] == b'/' {
                j = ib[j..]
                    .iter()
                    .position(|&x| x == b'\n')
                    .map(|off| j + off + 1)
                    .unwrap_or(ib.len());
                continue;
            }
            let Some(arrow_off) = inner[j..].find("->") else {
                ok = false;
                break;
            };
            let arrow = j + arrow_off;
            let lhs = inner[j..arrow].trim();
            let mut k = arrow + 2;
            while k < ib.len() && matches!(ib[k], b' ' | b'\t' | b'\r' | b'\n') {
                k += 1;
            }
            if k >= ib.len() || ib[k] != b'{' {
                ok = false;
                break;
            }
            let bstart = k;
            k += 1;
            let mut bdepth = 1usize;
            let mut in_s = false;
            while k < ib.len() && bdepth > 0 {
                let c = ib[k];
                if in_s {
                    if c == b'\\' {
                        k += 2;
                        continue;
                    }
                    if c == b'"' {
                        in_s = false;
                    }
                } else if c == b'"' {
                    in_s = true;
                } else if c == b'{' {
                    bdepth += 1;
                } else if c == b'}' {
                    bdepth -= 1;
                }
                k += 1;
            }
            if bdepth != 0 {
                ok = false;
                break;
            }
            arms.push((lhs, &inner[bstart..k]));
            j = k;
        }
        if !ok || arms.is_empty() {
            out.push_str(&buf[pos..m.end()]);
            pos = m.end();
            continue;
        }
        let mut rebuilt = Vec::with_capacity(arms.len());
        for (idx, (lhs, body_s)) in arms.iter().enumerate() {
            if *lhs == "else" || *lhs == "_" {
                let prefix = if idx > 0 { "else " } else { "if true " };
                rebuilt.push(format!("{prefix}{body_s}"));
            } else {
                let kw = if idx == 0 { "if " } else { "else if " };
                rebuilt.push(format!("{kw}{subj} == {lhs} {body_s}"));
            }
        }
        out.push_str(&buf[pos..m.start()]);
        out.push_str(indent);
        out.push_str(&rebuilt.join(" "));
        pos = i;
        count += 1;
    }
    out.push_str(&buf[pos..]);
    (out, count)
}

/// Project legacy Store syntax (`#[api(...)]`, `tag`, `view fn`, `is`, `List<T>`, `$event.*`, etc.)
/// into canonical AGE grammar while returning metadata (including extracted `#[api]` endpoints).
pub fn canonicalize_store(data: &[u8]) -> Result<(Vec<u8>, Vec<Value>), String> {
    let mut changes: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    let mut metadata: Vec<Value> = Vec::new();
    let items = headers_tokens("<store>", data)?;

    let re_api = Regex::new(
        r#"^#\[\s*api\s*\(\s*method\s*=\s*"([A-Z]+)"\s*,\s*path\s*=\s*"([^"\r\n]+)"\s*\)\s*\]$"#,
    )
    .unwrap();
    let re_api_head = Regex::new(r"^#\[\s*api\b").unwrap();
    let re_empty_ret = Regex::new(r"^\{\s*return\s*;?\s*\}$").unwrap();

    for i in 0..items.len() {
        let item = &items[i];
        if item.text == "#" && i + 1 < items.len() {
            let attr = &items[i + 1];
            let raw = std::str::from_utf8(&data[item.start..attr.end]).unwrap_or("");
            if let Some(cap) = re_api.captures(raw) {
                if i + 4 < items.len() && items[i + 2].text == "pub" && items[i + 3].text == "fn" {
                    metadata.push(json!({
                        "kind": "api",
                        "method": &cap[1],
                        "path": &cap[2],
                        "function": items[i + 4].text,
                        "offset": item.start,
                    }));
                    changes.push((item.start, attr.end, vec![b' '; raw.len()]));
                    continue;
                }
            }
            if re_api_head.is_match(raw) {
                return Err(format!(
                    "aace.frontend/bad-api-attr: expected api metadata on pub fn at {}",
                    item.start
                ));
            }
            metadata.push(json!({"kind": "attr", "offset": item.start}));
            changes.push((item.start, attr.end, vec![b' '; raw.len()]));
        } else if item.text == "tag" && i + 2 < items.len() {
            let name = &items[i + 1];
            let body = &items[i + 2];
            if body.text != "{" {
                return Err("aace.frontend/expected-event-union-variants".to_owned());
            }
            let start = if i > 0 && items[i - 1].text == "pub" {
                items[i - 1].start
            } else {
                item.start
            };
            changes.push((start, item.end, b"widget".to_vec()));
            changes.push((body.start, body.start, b"{ msg ".to_vec()));
            changes.push((body.end, body.end, b"}".to_vec()));
            metadata.push(json!({"kind": "event-union", "name": name.text, "offset": item.start}));
        } else if item.text == "fn" && i + 3 < items.len() {
            let name = &items[i + 1];
            let args = &items[i + 2];
            let body = &items[i + 3];
            if args.text == "(" && body.text == "{" {
                let btxt = std::str::from_utf8(&data[body.start..body.end]).unwrap_or("");
                if re_empty_ret.is_match(btxt) {
                    changes.push((body.start, body.end, b"{}".to_vec()));
                    metadata.push(
                        json!({"kind": "empty-return", "name": name.text, "offset": item.start}),
                    );
                }
            }
        } else if item.text == "type" && i + 3 < items.len() && items[i + 2].text == "=" {
            let body = &items[i + 3];
            if body.text != "{" {
                return Err("aace.frontend/expected-record-body".to_owned());
            }
            let marker = &items[i + 2];
            changes.push((marker.start, marker.end, b" ".to_vec()));
            let start = body.start + 1;
            for tok in headers_tokens("<record>", &data[start..body.end - 1])? {
                if tok.text == ":" {
                    changes.push((start + tok.start, start + tok.end, b" ".to_vec()));
                }
            }
            metadata.push(
                json!({"kind": "legacy-record", "name": items[i + 1].text, "offset": item.start}),
            );
        } else if item.text == "view" && i + 4 < items.len() && items[i + 1].text == "fn" {
            let name = &items[i + 2];
            let params = &items[i + 3];
            let body = &items[i + 4];
            if params.text != "(" || body.text != "{" {
                return Err("aace.frontend/expected-view-fn".to_owned());
            }
            changes.push((item.start, items[i + 1].end, b"widget".to_vec()));
            changes.push((body.start, body.start, b"{ view ".to_vec()));
            changes.push((body.end, body.end, b"}".to_vec()));
            metadata.push(json!({"kind": "view-fn", "name": name.text, "offset": item.start}));
        }
    }

    let mut buf = data.to_vec();
    for (start, end, repl) in changes.into_iter().rev() {
        buf.splice(start..end, repl);
    }

    let mut text = String::from_utf8(buf)
        .map_err(|e| format!("aace.frontend/utf8-after-canonical: {e}"))?;

    // Escape raw newlines inside string literals.
    let re_str = Regex::new(r#"(?s)//[^\n]*|/\*.*?\*/|f?"(?:\\.|[^"\\])*""#).unwrap();
    let mut escaped = String::with_capacity(text.len());
    let mut last = 0usize;
    for m in re_str.find_iter(&text) {
        escaped.push_str(&text[last..m.start()]);
        let raw = m.as_str();
        if raw.starts_with('/') || (!raw.contains('\n') && !raw.contains('\r')) {
            escaped.push_str(raw);
        } else {
            metadata.push(json!({"kind": "multiline-str", "offset": m.start()}));
            escaped.push_str(
                &raw.replace("\r\n", "\\n")
                    .replace('\n', "\\n")
                    .replace('\r', "\\r"),
            );
        }
        last = m.end();
    }
    escaped.push_str(&text[last..]);
    text = escaped;

    let (projected, is_count) = project_is_blocks(&text);
    if is_count > 0 {
        metadata.push(json!({"kind": "is-match", "count": is_count}));
    }
    text = projected;

    let subs: &[(&str, &str, &str)] = &[
        (
            r#"(?m)^[ \t]*use\.web\s+component\s+[A-Za-z_]\w*\s+from\s+"[^"\r\n]*"[ \t]*$"#,
            "",
            "use-web-component",
        ),
        (
            r"(?m)^([ \t]*(?:pub\s+)?fn\s+[A-Za-z_]\w*\s*\([^)\r\n]*\)[^;{\r\n]*);[ \t]*$",
            "$1 {}",
            "extern-sidecar-fn",
        ),
        (r"(?m)^([ \t]*)return[ \t]*$", "${1}return 0", "bare-return"),
        (
            r"(?m)^([ \t]*)(?:\.?[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)*)\[[^\]\r\n]+\]\.[A-Za-z_]\w*[ \t]*=[ \t]*(.+)$",
            "${1}_idx_field = $2",
            "index-field-assign",
        ),
        (r",([ \t]*\r?\n[ \t]*\))", "$1", "trailing-call-comma"),
        (r"\bList<[^>\r\n]+>\.new\s*\(", "(", "list-generic-new"),
        (r"\bList<([^>\r\n]+)>", "[]$1", "list-generic-type"),
        (r"\$event(?:\.[A-Za-z_][A-Za-z0-9_]*)+", "$$event", "event-prop-access"),
        (r"\(\s*\$0(?:\s*,\s*\$[0-9]+)+\s*\)", "($$event)", "positional-event-tuple"),
        (r"(,\s*)\$0\b", "${1}$$event", "positional-event-arg"),
    ];
    for &(pat, repl, kind) in subs {
        let re = Regex::new(pat).unwrap();
        let count = re.find_iter(&text).count();
        if count > 0 {
            text = re.replace_all(&text, repl).into_owned();
            metadata.push(json!({"kind": kind, "count": count}));
        }
    }
    Ok((text.into_bytes(), metadata))
}

/// Split an oversized `.at` module (>180 KB, e.g. `027-file-manager`'s 1.58 MB `app.at`)
/// into valid `<limit`-byte chunks for `ui-frontend`.
fn chunk_large_module(data: &[u8], limit: usize) -> Result<Vec<Vec<u8>>, String> {
    let toks = lex_store(data)?;
    let mut r = StoreReader::new(toks);
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    let mut buf: Vec<u8> = Vec::new();

    let flush = |chunks: &mut Vec<Vec<u8>>, buf: &mut Vec<u8>| {
        if !buf.is_empty() {
            chunks.push(std::mem::take(buf));
        }
    };
    let emit_piece = |chunks: &mut Vec<Vec<u8>>, buf: &mut Vec<u8>, piece: &[u8]| {
        if buf.len() + piece.len() > limit && !buf.is_empty() {
            chunks.push(std::mem::take(buf));
        }
        buf.extend_from_slice(piece);
        buf.push(b'\n');
    };

    let split_block_items = |chunks: &mut Vec<Vec<u8>>,
                             inner_bytes: &[u8],
                             prefix: &[u8],
                             suffix: &[u8]|
     -> Result<(), String> {
        let mut ir = StoreReader::new(lex_store(inner_bytes)?);
        let mut cur: Vec<u8> = Vec::new();
        while !ir.peek().is_empty() {
            let st = ir.tokens[ir.at].start;
            while !ir.peek().is_empty() {
                let t = ir.peek().to_owned();
                if matches!(t.as_str(), "{" | "(" | "[") {
                    ir.block(&t)?;
                    if t == "{" {
                        if ir.peek() == "else" {
                            ir.take(Some("else"))?;
                            continue;
                        }
                        break;
                    }
                } else {
                    ir.take(None)?;
                    if !ir.peek().is_empty()
                        && ir.tokens[ir.at].newline
                        && !matches!(ir.peek(), "{" | "else" | "->")
                    {
                        break;
                    }
                }
            }
            let en = ir.tokens[ir.at - 1].end;
            let item_b = &inner_bytes[st..en];
            if prefix.len() + cur.len() + item_b.len() + suffix.len() > limit && !cur.is_empty() {
                let mut c = Vec::with_capacity(prefix.len() + cur.len() + suffix.len());
                c.extend_from_slice(prefix);
                c.extend_from_slice(&cur);
                c.extend_from_slice(suffix);
                chunks.push(c);
                cur.clear();
            }
            cur.extend_from_slice(item_b);
            cur.push(b'\n');
        }
        if !cur.is_empty() {
            let mut c = Vec::with_capacity(prefix.len() + cur.len() + suffix.len());
            c.extend_from_slice(prefix);
            c.extend_from_slice(&cur);
            c.extend_from_slice(suffix);
            chunks.push(c);
        }
        Ok(())
    };

    while !r.peek().is_empty() {
        let st = r.tokens[r.at].start;
        if r.accept("#") {
            r.block("[")?;
        }
        r.accept("pub");
        let kind = r.take(None)?;
        if kind == "design" && r.peek() == "{" {
            r.block("{")?;
        } else if matches!(kind.as_str(), "widget" | "store" | "fn" | "type" | "tag") {
            let wname = r.name()?;
            if r.peek() == "(" {
                r.block("(")?;
            }
            if kind == "fn" && !matches!(r.peek(), "{" | ";") {
                r.typename()?;
            }
            if kind == "type" {
                r.accept("=");
            }
            if kind == "fn" && r.peek() == ";" {
                r.take(Some(";"))?;
            } else {
                let body_toks = r.block("{")?;
                let b_end = r.tokens[r.at - 1].end;
                if matches!(kind.as_str(), "widget" | "store") && (b_end - st) > limit {
                    flush(&mut chunks, &mut buf);
                    let mut br = StoreReader::new(body_toks);
                    while !br.peek().is_empty() {
                        let mst = br.tokens[br.at].start;
                        let mkey = br.name()?;
                        if matches!(mkey.as_str(), "view" | "msg") && br.peek() != "{" {
                            br.name()?;
                        }
                        let mbody = br.block("{")?;
                        let men = br.tokens[br.at - 1].end;
                        let sec_b = &data[mst..men];
                        if sec_b.len() + 64 <= limit {
                            let mut c = format!("widget {wname} {{\n").into_bytes();
                            c.extend_from_slice(sec_b);
                            c.extend_from_slice(b"\n}\n");
                            chunks.push(c);
                        } else if mkey == "on" {
                            let inner = if mbody.is_empty() {
                                &b""[..]
                            } else {
                                &data[mbody[0].start..mbody[mbody.len() - 1].end]
                            };
                            split_block_items(
                                &mut chunks,
                                inner,
                                format!("widget {wname} {{ on {{\n").as_bytes(),
                                b"\n} }\n",
                            )?;
                        } else if mkey == "view" {
                            let inner = if mbody.is_empty() {
                                &b""[..]
                            } else {
                                &data[mbody[0].start..mbody[mbody.len() - 1].end]
                            };
                            split_block_items(
                                &mut chunks,
                                inner,
                                format!("widget {wname} {{ view {{ col {{\n").as_bytes(),
                                b"\n} } }\n",
                            )?;
                        } else {
                            let mut c = format!("widget {wname} {{\n").into_bytes();
                            c.extend_from_slice(sec_b);
                            c.extend_from_slice(b"\n}\n");
                            chunks.push(c);
                        }
                    }
                    r.accept(";");
                    continue;
                }
            }
        } else {
            r.line()?;
        }
        r.accept(";");
        let en = r.tokens[r.at - 1].end;
        emit_piece(&mut chunks, &mut buf, &data[st..en]);
    }
    flush(&mut chunks, &mut buf);
    Ok(chunks)
}

/// Run `ui-frontend` on a single non-Store module and return its `AstTree` + stats JSON.
pub fn parse_app_module(
    frontend: &Path,
    path: &Path,
    expected_sha: &str,
    ast_dir: &Path,
    key: &str,
) -> Result<(AstTree, Value), String> {
    let data = std::fs::read(path)
        .map_err(|e| format!("aace.frontend/read {}: {e}", path.display()))?;
    let source_sha = sha256_bytes_hex(&data);
    if source_sha != expected_sha {
        return Err(format!("aace.frontend/module-changed: {key}"));
    }
    let start = Instant::now();
    let out = Command::new(frontend)
        .arg(path)
        .current_dir(ast_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("aace.frontend/spawn {}: {e}", frontend.display()))?;
    let out_file = ast_dir.join(format!("{key}.out"));
    std::fs::write(&out_file, &out.stdout)
        .map_err(|e| format!("aace.frontend/write {}: {e}", out_file.display()))?;
    let text = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let Some((report, tail)) = text.split_once("\nEND_AST") else {
        let preview = &text[..text.len().min(300)];
        let err_p = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "aace.frontend/rejected {key}: {preview} {}",
            &err_p[..err_p.len().min(100)]
        ));
    };
    if !out.status.success() || !tail.trim().is_empty() {
        let preview = &report[..report.len().min(300)];
        return Err(format!("aace.frontend/rejected {key}: {preview}"));
    }
    if sha256_file_hex(path)? != expected_sha {
        return Err(format!("aace.frontend/changed-during-parse: {key}"));
    }
    let ast_sha = sha256_bytes_hex(&out.stdout);
    let tree = read_tree(data, report)?;
    let stats = json!({
        "source": source_sha,
        "ast": ast_sha,
        "seconds": start.elapsed().as_secs_f64(),
    });
    Ok((tree, stats))
}

/// Run `ui-frontend` on a single Store module (with canonicalization & oversized chunking).
pub fn parse_store_module(
    frontend: &Path,
    path: &Path,
    expected_sha: &str,
    ast_dir: &Path,
    key: &str,
) -> Result<(Option<AstTree>, Value), String> {
    let re_key = Regex::new(r"^[\w.-]+$").unwrap();
    if !re_key.is_match(key) {
        return Err(format!("aace.frontend/invalid-module-key: {key}"));
    }
    let original = std::fs::read(path)
        .map_err(|e| format!("aace.frontend/read {}: {e}", path.display()))?;
    let source_sha = sha256_bytes_hex(&original);
    if source_sha != expected_sha {
        return Err(format!("aace.frontend/source-changed: {key}"));
    }
    let start = Instant::now();
    let (data, mut metadata) = canonicalize_store(&original)?;
    let checked = if !metadata.is_empty() {
        let p = ast_dir.join(format!("{key}.age.at"));
        std::fs::write(&p, &data)
            .map_err(|e| format!("aace.frontend/write {}: {e}", p.display()))?;
        p
    } else {
        path.to_path_buf()
    };

    let raw = Command::new(frontend)
        .arg(&checked)
        .current_dir(ast_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("aace.frontend/spawn {}: {e}", frontend.display()))?;
    let out_file = ast_dir.join(format!("{key}.out"));
    std::fs::write(&out_file, &raw.stdout)
        .map_err(|e| format!("aace.frontend/write {}: {e}", out_file.display()))?;
    let text = String::from_utf8_lossy(&raw.stdout).replace("\r\n", "\n");
    let split = text.split_once("\nEND_AST");
    let report = split.map(|(r, _)| r).unwrap_or(text.as_str());

    if !raw.status.success() && report.contains("source exceeds frontend byte limit") {
        let chunks = chunk_large_module(&data, 180_000)?;
        if chunks.is_empty() {
            return Err(format!(
                "aace.frontend/chunk-empty: unable to chunk oversized {key}"
            ));
        }
        let mut combined = Vec::new();
        for (ci, chunk) in chunks.iter().enumerate() {
            let cpath = ast_dir.join(format!("{key}.chunk{ci}.age.at"));
            std::fs::write(&cpath, chunk)
                .map_err(|e| format!("aace.frontend/write-chunk: {e}"))?;
            let craw = Command::new(frontend)
                .arg(&cpath)
                .current_dir(ast_dir)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()
                .map_err(|e| format!("aace.frontend/spawn-chunk: {e}"))?;
            let ctext = String::from_utf8_lossy(&craw.stdout).replace("\r\n", "\n");
            let csplit = ctext.split_once("\nEND_AST");
            if !craw.status.success()
                || csplit.map_or(true, |(_, ext)| !ext.trim().is_empty())
            {
                let crep = csplit.map(|(r, _)| r).unwrap_or(ctext.as_str());
                return Err(format!(
                    "aace.frontend/rejected {key}[chunk {ci}/{}]: {}",
                    chunks.len(),
                    &crep[..crep.len().min(340)]
                ));
            }
            combined.extend_from_slice(&craw.stdout);
        }
        std::fs::write(&out_file, &combined)
            .map_err(|e| format!("aace.frontend/write-combined: {e}"))?;
        if std::fs::read(path).map_err(|e| e.to_string())? != original {
            return Err(format!("aace.frontend/source-changed: {key}"));
        }
        metadata.push(json!({"kind": "chunked-frontend", "chunks": chunks.len()}));
        let stats = json!({
            "source": source_sha,
            "ast": sha256_bytes_hex(&combined),
            "checked": sha256_file_hex(&checked)?,
            "syntax": metadata,
            "seconds": start.elapsed().as_secs_f64(),
        });
        return Ok((None, stats));
    }

    let Some((report, extra)) = split else {
        return Err(format!(
            "aace.frontend/rejected {key}: {}",
            &report[..report.len().min(340)]
        ));
    };
    if !raw.status.success() || !extra.trim().is_empty() {
        return Err(format!(
            "aace.frontend/rejected {key}: {}",
            &report[..report.len().min(340)]
        ));
    }
    if std::fs::read(path).map_err(|e| e.to_string())? != original
        || std::fs::read(&checked).map_err(|e| e.to_string())? != data
    {
        return Err(format!("aace.frontend/source-changed: {key}"));
    }
    let ast_sha = sha256_bytes_hex(&raw.stdout);
    let checked_sha = sha256_bytes_hex(&data);
    let tree = read_tree(data, report)?;
    let stats = json!({
        "source": source_sha,
        "ast": ast_sha,
        "checked": checked_sha,
        "syntax": metadata,
        "seconds": start.elapsed().as_secs_f64(),
    });
    Ok((Some(tree), stats))
}

/// Parse all modules in parallel for a non-Store package and write `ast/index.json`.
pub fn parse_app_modules_parallel(
    package: &Value,
    frontend: &Path,
    ast_dir: &Path,
    jobs: usize,
) -> Result<BTreeMap<String, AstTree>, String> {
    std::fs::create_dir_all(ast_dir)
        .map_err(|e| format!("aace.frontend/mkdir {}: {e}", ast_dir.display()))?;
    let order: Vec<String> = package
        .get("order")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "aace.frontend/missing-order".to_owned())?
        .iter()
        .filter_map(|v| v.as_str().map(ToOwned::to_owned))
        .collect();
    let modules = package
        .get("modules")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "aace.frontend/missing-modules".to_owned())?;

    let tasks: Vec<(String, String, String)> = order
        .iter()
        .map(|k| {
            let m = &modules[k];
            (
                k.clone(),
                m["path"].as_str().unwrap_or_default().to_owned(),
                m["sha256"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();

    let next_idx = Mutex::new(0usize);
    let results: Mutex<Vec<Option<Result<(String, AstTree, Value), String>>>> =
        Mutex::new((0..tasks.len()).map(|_| None).collect());
    let worker_count = jobs.clamp(1, 8).min(tasks.len().max(1));

    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| loop {
                let idx = {
                    let mut g = next_idx.lock().unwrap();
                    if *g >= tasks.len() {
                        return;
                    }
                    let cur = *g;
                    *g += 1;
                    cur
                };
                let (ref k, ref p, ref sha) = tasks[idx];
                let r = parse_app_module(frontend, Path::new(p), sha, ast_dir, k)
                    .map(|(t, s)| (k.clone(), t, s));
                results.lock().unwrap()[idx] = Some(r);
            });
        }
    });

    let mut trees = BTreeMap::new();
    let mut stats_map = serde_json::Map::new();
    for slot in results.into_inner().unwrap() {
        let (k, t, s) = slot.unwrap()?;
        trees.insert(k.clone(), t);
        stats_map.insert(k, s);
    }
    write_json_pretty(
        &ast_dir.join("index.json"),
        &json!({
            "frontend": sha256_file_hex(frontend)?,
            "modules": stats_map,
        }),
    )?;
    Ok(trees)
}

/// Validate all Store modules with `ui-frontend` in parallel and write `ast/index.json`.
pub fn parse_store_modules_parallel(
    package: &Value,
    frontend: &Path,
    ast_dir: &Path,
    jobs: usize,
) -> Result<(), String> {
    std::fs::create_dir_all(ast_dir)
        .map_err(|e| format!("aace.frontend/mkdir {}: {e}", ast_dir.display()))?;
    let order: Vec<String> = package
        .get("order")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "aace.frontend/missing-order".to_owned())?
        .iter()
        .filter_map(|v| v.as_str().map(ToOwned::to_owned))
        .collect();
    let modules = package
        .get("modules")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "aace.frontend/missing-modules".to_owned())?;

    let tasks: Vec<(String, String, String)> = order
        .iter()
        .map(|k| {
            let m = &modules[k];
            (
                k.clone(),
                m["path"].as_str().unwrap_or_default().to_owned(),
                m["sha256"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();

    let next_idx = Mutex::new(0usize);
    let results: Mutex<Vec<Option<Result<(String, Value), String>>>> =
        Mutex::new((0..tasks.len()).map(|_| None).collect());
    let worker_count = jobs.clamp(1, 8).min(tasks.len().max(1));

    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| loop {
                let idx = {
                    let mut g = next_idx.lock().unwrap();
                    if *g >= tasks.len() {
                        return;
                    }
                    let cur = *g;
                    *g += 1;
                    cur
                };
                let (ref k, ref p, ref sha) = tasks[idx];
                let r = parse_store_module(frontend, Path::new(p), sha, ast_dir, k)
                    .map(|(_, s)| (k.clone(), s));
                results.lock().unwrap()[idx] = Some(r);
            });
        }
    });

    let mut stats_map = serde_json::Map::new();
    for slot in results.into_inner().unwrap() {
        let (k, s) = slot.unwrap()?;
        stats_map.insert(k, s);
    }
    write_json_pretty(
        &ast_dir.join("index.json"),
        &json!({
            "frontend": sha256_file_hex(frontend)?,
            "modules": stats_map,
        }),
    )?;
    Ok(())
}
