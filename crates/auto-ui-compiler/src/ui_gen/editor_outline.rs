// Native AutoDown document outline, using the same source map as the editor.
// The wire contract uses UTF-16 code units for navigation and UTF-8 bytes
// for source ranges. Neither offset includes the trailing CR or LF.
pub(super) fn extract_outline(source: &str, format: &str, revision: i64) -> String {
    document_outline::outline(source, format, revision).to_string()
}

pub(super) fn resolve_anchor(source: &str, format: &str, revision: i64, query: &str) -> String {
    let doc = document_outline::outline(source, format, revision);
    document_outline::resolve(&doc, query).to_string()
}

mod document_outline {
    use serde_json::{json, Value};
    use std::collections::HashMap;

    fn normalize(text: &str) -> String {
        text.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    }

    fn slug(text: &str) -> String {
        let mut out = String::new();
        let mut separator = false;
        for c in text.to_lowercase().chars() {
            if c.is_alphanumeric() {
                if separator && !out.is_empty() {
                    out.push('-');
                }
                out.push(c);
                separator = false;
            } else if c == '-' || c.is_whitespace() {
                separator = true;
            }
        }
        out
    }

    // As in decodeURIComponent, malformed escapes leave the query intact.
    fn decode(query: &str) -> Option<String> {
        let mut bytes = query.bytes();
        let mut out = Vec::with_capacity(query.len());
        while let Some(b) = bytes.next() {
            if b == b'%' {
                let hi = char::from(bytes.next()?).to_digit(16)?;
                let lo = char::from(bytes.next()?).to_digit(16)?;
                out.push((hi * 16 + lo) as u8);
            } else {
                out.push(b);
            }
        }
        String::from_utf8(out).ok()
    }

    fn clean_hashes(text: &str) -> &str {
        let text = text.trim_end_matches([' ', '\t']);
        let inner = text.trim_end_matches('#');
        if inner.is_empty() || (inner.ends_with([' ', '\t']) && !inner.trim_end().ends_with('\\')) {
            inner.trim_end()
        } else {
            text
        }
    }

    fn split_anchor(text: &str) -> (&str, &str) {
        if let Some((title, anchor)) = text.strip_suffix('}').and_then(|s| s.rsplit_once("{#")) {
            if !anchor.is_empty()
                && !anchor.contains(['{', '}', '#'])
                && !anchor.contains(char::is_whitespace)
            {
                return (title.trim(), anchor);
            }
        }
        if let Some((title, anchor)) = text.rsplit_once('^') {
            if title.ends_with([' ', '\t'])
                && !anchor.is_empty()
                && !anchor.contains('#')
                && !anchor.contains(char::is_whitespace)
            {
                return (title.trim(), anchor);
            }
        }
        (text, "")
    }

    pub(super) fn outline(source: &str, format: &str, revision: i64) -> Value {
        let format = if format == "md" { "md" } else { "ad" };
        let doc = autodown_core::source_map::parseSourceMap(source, format);
        let mut excluded = doc
            .segments
            .iter()
            .filter(|s| matches!(s.kind.as_str(), "code" | "unknown"))
            .map(|s| (s.start, s.end))
            .chain(
                doc.blocks
                    .iter()
                    .filter(|b| {
                        matches!(
                            b.kind.as_str(),
                            "code_block"
                                | "code"
                                | "fence"
                                | "math_block"
                                | "math"
                                | "mermaid"
                                | "yaml"
                                | "frontmatter"
                        )
                    })
                    .map(|b| (b.start, b.end)),
            )
            .collect::<Vec<_>>();
        excluded.sort_unstable();
        let mut ranges = excluded.into_iter().peekable();
        let mut headings: Vec<Value> = Vec::new();
        let mut blocks = Vec::new();
        let mut stack: Vec<(usize, usize, String)> = Vec::new();
        let mut duplicates: HashMap<String, Vec<usize>> = HashMap::new();
        let (mut byte, mut unit) = (0usize, 0usize);
        let (mut frontmatter, mut math, mut fence) = (false, false, None);
        for (i, raw) in source.split('\n').enumerate() {
            let line = i + 1;
            let body = raw.strip_suffix('\r').unwrap_or(raw);
            let (start, units) = (byte, unit);
            let end = start + body.len();
            let units_end = units + body.encode_utf16().count();
            byte += raw.len() + 1;
            unit = units_end + (raw.len() - body.len()) + 1;
            let body = if i == 0 {
                body.strip_prefix('\u{feff}').unwrap_or(body)
            } else {
                body
            };
            if i == 0 && body.trim() == "---" {
                frontmatter = true;
                continue;
            }
            if frontmatter {
                if matches!(body.trim(), "---" | "...") {
                    frontmatter = false;
                }
                continue;
            }
            if body.starts_with("    ") || body.starts_with('\t') {
                continue;
            }
            let content = body.trim_start_matches(' ');
            if let Some((delimiter, count)) = fence {
                let tail = content.trim_start_matches(delimiter);
                if content.len() - tail.len() >= count && tail.trim_matches([' ', '\t']).is_empty()
                {
                    fence = None;
                }
                continue;
            }
            if let Some(delimiter @ ('\x60' | '~')) = content.chars().next() {
                let tail = content.trim_start_matches(delimiter);
                let count = content.len() - tail.len();
                if count >= 3 && (delimiter != '\x60' || !tail.contains(delimiter)) {
                    fence = Some((delimiter, count));
                    continue;
                }
            }
            if content.trim_end_matches([' ', '\t']) == "$$" {
                math = !math;
                continue;
            }
            if math {
                continue;
            }
            while ranges.peek().is_some_and(|&(_, to)| to <= start as i64) {
                ranges.next();
            }
            if ranges.peek().is_some_and(|&(from, _)| from <= start as i64) {
                continue;
            }
            let tail = content.trim_start_matches('#');
            let level = content.len() - tail.len();
            if (1..=6).contains(&level) && (tail.is_empty() || tail.starts_with([' ', '\t'])) {
                let raw = tail.trim();
                let (title, anchor) = split_anchor(clean_hashes(raw));
                let title = match clean_hashes(title).trim() {
                    "" if raw.is_empty() => format!("标题 (第 {line} 行)"),
                    "" => raw.to_owned(),
                    title => title.to_owned(),
                };
                while stack.last().is_some_and(|p| p.1 >= level) {
                    stack.pop();
                }
                let index = headings.len();
                duplicates.entry(normalize(&title)).or_default().push(index);
                headings.push(json!({
                    "id":format!("h-{index}-L{line}"), "index":index, "level":level, "text":title, "rawText":raw,
                    "line":line, "byteStart":start, "byteEnd":end, "unitStart":units, "unitEnd":units_end,
                    "explicitAnchor":anchor, "parentIndex":stack.last().map_or(-1,|p| p.0 as i64),
                    "parentTitle":stack.last().map_or("",|p|p.2.as_str()), "duplicateIndex":0, "duplicateTotal":1
                }));
                stack.push((index, level, title));
            } else if let Some((text, anchor)) = body.trim_end_matches([' ', '\t']).rsplit_once('^')
            {
                if (!text.is_empty() && !text.ends_with([' ', '\t']))
                    || anchor.is_empty()
                    || !anchor.chars().all(|c| {
                        c.is_ascii_alphanumeric()
                            || matches!(c, '_' | '-' | '\u{4e00}'..='\u{9fff}')
                    })
                {
                    continue;
                }
                let preview = if text.trim().is_empty() {
                    format!("^{anchor}")
                } else {
                    text.trim().to_owned()
                };
                blocks.push(json!({
                    "id":format!("b-{}-L{line}",blocks.len()), "preview":preview, "anchor":anchor,
                    "line":line, "byteStart":start, "byteEnd":end, "unitStart":units, "unitEnd":units_end,
                    "sectionTitle":stack.last().map_or("",|p|p.2.as_str())
                }));
            }
        }
        for list in duplicates.values().filter(|list| list.len() > 1) {
            for (rank, &index) in list.iter().enumerate() {
                headings[index]["duplicateIndex"] = (rank + 1).into();
                headings[index]["duplicateTotal"] = list.len().into();
            }
        }
        json!({"ok":true,"error":"","revision":revision,"version":doc.version,"format":format,
            "locatable":doc.locatable,"errors":doc.errors,"headings":headings,"blockAnchors":blocks})
    }

    fn candidate(v: &Value, heading: bool) -> Value {
        let (kind, label, anchor, context) = if heading {
            ("heading", "text", "explicitAnchor", "parentTitle")
        } else {
            ("block", "preview", "anchor", "sectionTitle")
        };
        json!({
            "kind":kind, "id":v["id"], "label":v[label], "anchor":v[anchor],
            "line":v["line"], "level":v["level"].as_u64().unwrap_or(0),
            "byteStart":v["byteStart"], "byteEnd":v["byteEnd"],
            "unitStart":v["unitStart"], "unitEnd":v["unitEnd"], "context":v[context]
        })
    }

    pub(super) fn resolve(doc: &Value, raw: &str) -> Value {
        let query = raw.trim();
        let query = query.strip_prefix('#').unwrap_or(query).trim();
        let decoded = decode(query).unwrap_or_else(|| query.to_owned());
        let query = decoded.trim();
        let normalized = normalize(query);
        let explicit = normalize(query.strip_prefix('^').unwrap_or(query));
        let mut hits = Vec::new();
        let mut kind = "explicit";
        let headings = doc["headings"].as_array().unwrap();
        if !explicit.is_empty() {
            for (group, field, heading) in [
                (headings, "explicitAnchor", true),
                (doc["blockAnchors"].as_array().unwrap(), "anchor", false),
            ] {
                for v in group {
                    if normalize(v[field].as_str().unwrap()) == explicit {
                        hits.push(candidate(v, heading));
                    }
                }
            }
        }
        if hits.is_empty() && !normalized.is_empty() {
            kind = "heading";
            for key in [normalize, slug] {
                let needle = key(query);
                if needle.is_empty() {
                    continue;
                }
                for v in headings {
                    if key(v["text"].as_str().unwrap()) == needle {
                        hits.push(candidate(v, true));
                    }
                }
                if !hits.is_empty() {
                    break;
                }
            }
        }
        let status = match hits.len() {
            0 => {
                kind = "none";
                "missing"
            }
            1 => "unique",
            _ => "ambiguous",
        };
        json!({"ok":true, "status":status,"query":if normalized.is_empty(){raw}else{query},
            "normalizedQuery":normalized,"matchKind":kind,"target":if hits.len()==1 {Some(&hits[0])} else {None},
            "candidates":hits})
    }
}

#[cfg(test)]
mod document_outline_tests {
    use super::{extract_outline, resolve_anchor};
    use serde_json::Value;

    #[test]
    fn preserves_offsets_and_relationships_through_bom_crlf_and_fences() {
        let text="\u{feff}---\r\n# YAML\r\n---\r\n# 甲😀\r\n~~~md\r\n# Skip\r\n~~~\r\n    ## Code\r\n$$\r\n# Skip\r\n$$\r\n### 子 {#ref}\r\n文本 ^bar\r\n### 子";
        let doc: Value = serde_json::from_str(&extract_outline(text, "md", 29)).unwrap();
        let rows = doc["headings"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1]["parentTitle"], "甲😀");
        assert_eq!(rows[1]["duplicateTotal"], 2);
        assert_eq!(rows[2]["duplicateIndex"], 2);
        let pos = text.find("### 子").unwrap();
        assert_eq!(rows[1]["byteStart"], pos);
        assert_eq!(rows[1]["unitStart"], text[..pos].encode_utf16().count());
        assert_eq!(doc["blockAnchors"][0]["line"], 13);
    }

    #[test]
    fn explicit_anchor_precedes_heading_and_ambiguity_never_selects_a_target() {
        let text = "# Index\n## Alpha {#index}\n## Alpha\nBody ^body\n## UX Flow\n## 中文";
        let resolve = |q| serde_json::from_str::<Value>(&resolve_anchor(text, "ad", 9, q)).unwrap();
        assert_eq!(resolve("#Index")["target"]["line"], 2);
        assert_eq!(resolve("^body")["target"]["kind"], "block");
        assert_eq!(resolve("Alpha")["status"], "ambiguous");
        assert!(resolve("Alpha")["target"].is_null());
        assert_eq!(resolve("#UX-Flow")["target"]["line"], 5);
        assert_eq!(resolve("#%E4%B8%AD%E6%96%87")["target"]["line"], 6);
        assert_eq!(resolve("#unknown")["status"], "missing");
    }
}
