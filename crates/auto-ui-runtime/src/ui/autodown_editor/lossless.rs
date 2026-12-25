//! PLAN-052: Lossless source-range rich-text local patch session for native `autodown_editor`.
//!
//! Replaces full-text re-serialization (`emit_document` / `flatten_inlines` / `emit_seg`)
//! with verifiable UTF-8 byte-range local `SrcPatch` operations built directly on PLAN-042
//! `autodown_core::source_map::{parseSourceMap, applySourcePatches, invertPatches, ...}`.

use autodown_core::source_map::{
    applySourcePatches, byteLengthOf, invertPatches, isByteBoundary, parseSourceMap, sliceBytes,
    sourceVersion, unitOffsetOfByte, SrcDoc, SrcPatch, SrcSegment,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LosslessEditableSpan {
    pub id: String,
    pub block_idx: usize,
    pub block_kind: String, // "heading" | "paragraph"
    pub heading_level: u8,
    pub byte_start: usize,
    pub byte_end: usize,
    pub line: usize, // 1-based
    pub text: String,
    pub is_empty_doc_placeholder: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LosslessProtectedSpan {
    pub id: String,
    pub kind: String,
    pub byte_start: usize,
    pub byte_end: usize,
    pub line: usize,
    pub raw: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LosslessFallback {
    pub reason: String,
    pub message: String,
    pub line: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub pending_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LosslessEditOutcome {
    pub ok: bool,
    pub reason: String,
    pub message: String,
    pub version: String,
    pub patch: Option<SrcPatch>,
    pub inverse: Option<SrcPatch>,
    pub fallback: Option<LosslessFallback>,
}

#[derive(Debug, Clone)]
struct LosslessHistoryEntry {
    forward: SrcPatch,
    inverse: SrcPatch,
}

#[derive(Debug, Clone)]
struct LineSpan {
    index: usize,
    byte_start: usize,
    content_end: usize,
}

fn compute_line_spans(source: &str) -> Vec<LineSpan> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    for (idx, raw) in source.split('\n').enumerate() {
        let raw_bytes = raw.len();
        let content_bytes = if raw.ends_with('\r') {
            raw_bytes - 1
        } else {
            raw_bytes
        };
        out.push(LineSpan {
            index: idx,
            byte_start: pos,
            content_end: pos + content_bytes,
        });
        pos += raw_bytes + 1;
    }
    out
}

pub fn line_number_at_byte(source: &str, byte_offset: usize) -> usize {
    let clamped = byte_offset.min(source.len());
    let mut line = 1usize;
    for (i, b) in source.bytes().enumerate() {
        if i >= clamped {
            break;
        }
        if b == b'\n' {
            line += 1;
        }
    }
    line
}

fn protected_label_of(kind: &str, raw: &str) -> String {
    match kind {
        "wiki_link" => "双链".to_string(),
        "md_link" => "Markdown 链接".to_string(),
        "md_image" => "图片标记".to_string(),
        "code" => "代码".to_string(),
        "escape" => "转义字符".to_string(),
        "unknown" => {
            if raw.starts_with("---") {
                "YAML 元数据".to_string()
            } else if raw.trim_start().starts_with('$') {
                "未知扩展语法".to_string()
            } else {
                "受保护扩展 / 属性行".to_string()
            }
        }
        "bom" => "UTF-8 BOM".to_string(),
        other => format!("受保护块（{other}）"),
    }
}

fn reason_message_of(reason: &str, label: Option<&str>) -> String {
    if let Some(k) = reason.strip_prefix("protected_syntax:") {
        let l = label
            .map(|s| s.to_string())
            .unwrap_or_else(|| protected_label_of(k, ""));
        return format!("受保护语法（{l}）不可直接富文本改写");
    }
    match reason {
        "cross_block" | "cross_node" => {
            "跨节点 / 跨块改写不可直接富文本提交，请切回源码编辑".to_string()
        }
        "stale_version" => "文档版本已变化（过期修订），已拒绝写入".to_string(),
        "cut_codepoint" => "编辑范围落入多字节 UTF-8 字符内部，已拒绝写入".to_string(),
        "bom_range" => "文件头 UTF-8 BOM 区域受保护，不可直接改写".to_string(),
        "unlocatable" => "当前文档无法唯一定位原文范围，请切回源码编辑".to_string(),
        "out_of_range" | "invalid_span" => "选区或目标片段已失效，已拒绝写入".to_string(),
        r if r.starts_with("syntax_boundary:") => {
            "该输入会改变 Markdown / AutoDown 语法边界，请切回源码编辑".to_string()
        }
        other => format!("当前操作不受受限富文本支持（{other}），请切回源码编辑"),
    }
}

fn is_covering(outer_s: usize, outer_e: usize, inner_s: usize, inner_e: usize) -> bool {
    outer_s <= inner_s && inner_e <= outer_e
}

fn ranges_overlap(a_s: usize, a_e: usize, b_s: usize, b_e: usize) -> bool {
    if a_s == a_e {
        return a_s > b_s && a_s < b_e;
    }
    if b_s == b_e {
        return b_s > a_s && b_s < a_e;
    }
    a_s < b_e && b_s < a_e
}

fn heading_prefix_info(line_text: &str) -> Option<(u8, usize)> {
    let bytes = line_text.as_bytes();
    let mut i = 0usize;
    let mut spaces = 0usize;
    while i < bytes.len() && bytes[i] == b' ' && spaces < 3 {
        i += 1;
        spaces += 1;
    }
    let mut hashes = 0u8;
    while i < bytes.len() && bytes[i] == b'#' && hashes < 6 {
        i += 1;
        hashes += 1;
    }
    if hashes == 0 {
        return None;
    }
    if i < bytes.len() && bytes[i] != b' ' && bytes[i] != b'\t' {
        return None;
    }
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    Some((hashes, i))
}

fn trim_trailing_anchor(s: &str) -> &str {
    let trimmed_end = s.trim_end_matches(|c| c == ' ' || c == '\t');
    if let Some(pos) = trimmed_end.rfind('^') {
        let before = &trimmed_end[..pos];
        let after = &trimmed_end[pos + 1..];
        if !after.is_empty()
            && after
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            && (before.ends_with(' ') || before.ends_with('\t'))
        {
            return before.trim_end_matches(|c| c == ' ' || c == '\t');
        }
    }
    s
}

fn trim_trailing_closing_hashes(s: &str) -> &str {
    let trimmed_end = s.trim_end_matches(|c| c == ' ' || c == '\t');
    let without_hashes = trimmed_end.trim_end_matches('#');
    if without_hashes.len() < trimmed_end.len()
        && (without_hashes.ends_with(' ') || without_hashes.ends_with('\t'))
    {
        return without_hashes.trim_end_matches(|c| c == ' ' || c == '\t');
    }
    s
}

fn has_unknown_ext_pattern(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i + 2 < bytes.len() {
        if bytes[i] == b'$'
            && (bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] == b'_')
        {
            let mut j = i + 2;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'(' {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn check_syntax_boundary(
    span: &LosslessEditableSpan,
    source: &str,
    local_start: usize,
    local_end: usize,
    insert_text: &str,
) -> Option<&'static str> {
    if insert_text.contains('\n') || insert_text.contains('\r') {
        return Some("syntax_boundary:newline");
    }
    if insert_text.contains("[[") || insert_text.contains("]]") {
        return Some("syntax_boundary:wikilink");
    }
    if insert_text.contains('`') {
        return Some("syntax_boundary:code");
    }
    if insert_text.contains('\\') {
        return Some("syntax_boundary:escape");
    }
    if insert_text.contains("![")
        || insert_text.contains("](")
        || insert_text.contains('[')
        || insert_text.contains(']')
    {
        return Some("syntax_boundary:bracket");
    }
    if has_unknown_ext_pattern(insert_text) {
        return Some("syntax_boundary:extension");
    }

    let lines = compute_line_spans(source);
    let (line_start, line_end) = lines
        .get(span.line.saturating_sub(1))
        .map(|ln| (ln.byte_start, ln.content_end))
        .unwrap_or((span.byte_start, span.byte_end));
    let abs_start = span.byte_start + local_start;
    let abs_end = span.byte_start + local_end;
    let next_line = format!(
        "{}{}{}",
        &source[line_start..abs_start],
        insert_text,
        &source[abs_end..line_end]
    );

    if span.block_kind == "heading" {
        if local_start == 0 && insert_text.starts_with('#') {
            return Some("syntax_boundary:heading_marker");
        }
        if trim_trailing_anchor(&next_line).len() < next_line.len() {
            return Some("syntax_boundary:anchor");
        }
        return None;
    }

    let stripped = next_line.strip_prefix('\u{FEFF}').unwrap_or(&next_line);
    if stripped.starts_with("    ") || stripped.starts_with('\t') {
        return Some("syntax_boundary:indented_code");
    }
    let mut lead_i = 0usize;
    let mut sp = 0usize;
    for b in stripped.bytes() {
        if b == b' ' && sp < 3 {
            lead_i += 1;
            sp += 1;
        } else {
            break;
        }
    }
    let lead = &stripped[lead_i..];

    // Heading marker `# `..`###### `
    let hash_count = lead.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hash_count) {
        let rest = &lead[hash_count..];
        if rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t') {
            return Some("syntax_boundary:heading_marker");
        }
    }
    if lead.starts_with("```") || lead.starts_with("~~~") {
        return Some("syntax_boundary:fence");
    }
    let trim_lead = lead.trim_end_matches(|c| c == ' ' || c == '\t');
    if trim_lead.len() >= 3
        && (trim_lead.bytes().all(|b| b == b'-')
            || trim_lead.bytes().all(|b| b == b'_')
            || trim_lead.bytes().all(|b| b == b'*'))
    {
        return Some("syntax_boundary:thematic_break");
    }
    if lead.starts_with('>') {
        return Some("syntax_boundary:blockquote");
    }
    if lead.starts_with("- ")
        || lead.starts_with("-\t")
        || lead.starts_with("* ")
        || lead.starts_with("*\t")
        || lead.starts_with("+ ")
        || lead.starts_with("+\t")
    {
        return Some("syntax_boundary:list_marker");
    }
    let digits = lead.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 {
        let after = &lead[digits..];
        if after.starts_with(". ")
            || after.starts_with(".\t")
            || after.starts_with(") ")
            || after.starts_with(")\t")
        {
            return Some("syntax_boundary:list_marker");
        }
    }
    if lead.starts_with('|') {
        return Some("syntax_boundary:table");
    }
    if has_unknown_ext_pattern(lead) && lead.starts_with('$') {
        return Some("syntax_boundary:extension");
    }
    if lead.starts_with(":::") && lead.len() > 3 && lead.as_bytes()[3].is_ascii_alphabetic() {
        return Some("syntax_boundary:container");
    }
    if trim_trailing_anchor(stripped).len() < stripped.len() {
        return Some("syntax_boundary:anchor");
    }
    None
}

fn verify_post_patch_invariants(
    source: &str,
    format: &str,
    prev_doc: &SrcDoc,
    next_text: &str,
    next_version: &str,
    applied: Vec<autodown_core::source_map::SrcApplied>,
    was_empty_doc: bool,
) -> Option<SrcPatch> {
    let inv = invertPatches(applied);
    let rt = applySourcePatches(next_text, next_version, inv.clone());
    if !rt.ok || rt.text != source {
        return None;
    }
    let next_doc = parseSourceMap(next_text, format);
    if !next_doc.locatable {
        return None;
    }
    if was_empty_doc {
        if next_text.is_empty() {
            if next_doc.blocks.is_empty() && next_doc.segments.is_empty() {
                return inv.into_iter().next();
            }
            return None;
        }
        if next_doc.segments.is_empty()
            && next_doc.blocks.len() == 1
            && next_doc.blocks[0].kind == "paragraph"
        {
            return inv.into_iter().next();
        }
        return None;
    }
    if next_doc.blocks.len() != prev_doc.blocks.len() {
        return None;
    }
    for (a, b) in prev_doc.blocks.iter().zip(next_doc.blocks.iter()) {
        if a.kind != b.kind {
            return None;
        }
    }
    if next_doc.segments.len() != prev_doc.segments.len() {
        return None;
    }
    for (a, b) in prev_doc.segments.iter().zip(next_doc.segments.iter()) {
        if a.kind != b.kind || a.target != b.target {
            return None;
        }
    }
    inv.into_iter().next()
}

fn build_spans_and_protected(
    source: &str,
    format: &str,
) -> (SrcDoc, Vec<LosslessEditableSpan>, Vec<LosslessProtectedSpan>) {
    let doc = parseSourceMap(source, format);
    let mut spans = Vec::new();
    let mut protected = Vec::new();
    let mut covered_blocks: Vec<(usize, usize)> = Vec::new();

    if !doc.locatable {
        return (doc, spans, protected);
    }
    if doc.byteLength == 0 {
        spans.push(LosslessEditableSpan {
            id: "b0:s0".to_string(),
            block_idx: 0,
            block_kind: "paragraph".to_string(),
            heading_level: 0,
            byte_start: 0,
            byte_end: 0,
            line: 1,
            text: String::new(),
            is_empty_doc_placeholder: true,
        });
        return (doc, spans, protected);
    }

    let bom = doc.bomBytes.max(0) as usize;
    let mut prot_counter = 0usize;
    let mut next_prot_id = || {
        let id = format!("p:{prot_counter}");
        prot_counter += 1;
        id
    };

    if bom > 0 {
        protected.push(LosslessProtectedSpan {
            id: next_prot_id(),
            kind: "bom".to_string(),
            byte_start: 0,
            byte_end: bom,
            line: 1,
            raw: sliceBytes(source, 0, bom as i64),
            label: protected_label_of("bom", ""),
        });
    }

    let detached: Vec<&SrcSegment> = doc.segments.iter().filter(|s| s.block == -1).collect();
    for seg in &detached {
        let s = seg.start.max(0) as usize;
        let e = seg.end.max(0) as usize;
        let raw = sliceBytes(source, seg.start, seg.end);
        protected.push(LosslessProtectedSpan {
            id: next_prot_id(),
            kind: seg.kind.clone(),
            byte_start: s,
            byte_end: e,
            line: line_number_at_byte(source, s),
            label: protected_label_of(&seg.kind, &raw),
            raw,
        });
        covered_blocks.push((s, e));
    }

    let mut all_segs: Vec<&SrcSegment> = doc.segments.iter().collect();
    all_segs.sort_by_key(|s| (s.start, s.end));
    let lines = compute_line_spans(source);

    for (bi, blk) in doc.blocks.iter().enumerate() {
        let b_start = blk.start.max(0) as usize;
        let b_end = blk.end.max(0) as usize;

        let inside_detached = detached.iter().any(|seg| {
            let ss = seg.start.max(0) as usize;
            let se = seg.end.max(0) as usize;
            is_covering(ss, se, b_start, b_end) || (b_start >= ss && b_start < se)
        });
        if inside_detached {
            continue;
        }
        covered_blocks.push((b_start, b_end));

        let blk_line = line_number_at_byte(source, b_start);
        let covering = all_segs.iter().find(|s| {
            (s.kind == "code" || s.kind == "unknown")
                && is_covering(
                    s.start.max(0) as usize,
                    s.end.max(0) as usize,
                    b_start,
                    b_end,
                )
        });

        if covering.is_some() || (blk.kind != "heading" && blk.kind != "paragraph") {
            let p_kind = covering
                .map(|c| c.kind.clone())
                .unwrap_or_else(|| blk.kind.clone());
            let raw = sliceBytes(source, b_start as i64, b_end as i64);
            protected.push(LosslessProtectedSpan {
                id: next_prot_id(),
                kind: p_kind.clone(),
                byte_start: b_start,
                byte_end: b_end,
                line: blk_line,
                label: protected_label_of(&p_kind, &raw),
                raw,
            });
            for s in &all_segs {
                if s.block == bi as i64 {
                    let ss = s.start.max(0) as usize;
                    let se = s.end.max(0) as usize;
                    if ss > b_start || se < b_end {
                        let s_raw = sliceBytes(source, s.start, s.end);
                        protected.push(LosslessProtectedSpan {
                            id: next_prot_id(),
                            kind: s.kind.clone(),
                            byte_start: ss,
                            byte_end: se,
                            line: line_number_at_byte(source, ss),
                            label: protected_label_of(&s.kind, &s_raw),
                            raw: s_raw,
                        });
                    }
                }
            }
            continue;
        }

        if blk.kind == "heading" {
            let content_origin = b_start.max(bom);
            let heading_raw = &source[content_origin..b_end];
            if heading_raw.contains('\n') || heading_raw.contains('\r') {
                protected.push(LosslessProtectedSpan {
                    id: next_prot_id(),
                    kind: "heading_multiline".to_string(),
                    byte_start: b_start,
                    byte_end: b_end,
                    line: blk_line,
                    raw: heading_raw.to_string(),
                    label: "多行 / Setext 标题".to_string(),
                });
                continue;
            }
            let Some((level, prefix_bytes)) = heading_prefix_info(heading_raw) else {
                protected.push(LosslessProtectedSpan {
                    id: next_prot_id(),
                    kind: "heading_setext".to_string(),
                    byte_start: b_start,
                    byte_end: b_end,
                    line: blk_line,
                    raw: heading_raw.to_string(),
                    label: "Setext 标题".to_string(),
                });
                continue;
            };
            let edit_start = content_origin + prefix_bytes;
            let rest = &heading_raw[prefix_bytes..];
            let trimmed = trim_trailing_closing_hashes(trim_trailing_anchor(rest));
            let edit_end = edit_start + trimmed.len();

            let inner_segs: Vec<&SrcSegment> = all_segs
                .iter()
                .copied()
                .filter(|s| {
                    let ss = s.start.max(0) as usize;
                    let se = s.end.max(0) as usize;
                    ss >= edit_start && se <= edit_end && se > ss
                })
                .collect();

            let mut cursor = edit_start;
            let mut span_idx = 0usize;
            if inner_segs.is_empty() {
                spans.push(LosslessEditableSpan {
                    id: format!("b{bi}:s{span_idx}"),
                    block_idx: bi,
                    block_kind: "heading".to_string(),
                    heading_level: level,
                    byte_start: edit_start,
                    byte_end: edit_end,
                    line: blk_line,
                    text: source[edit_start..edit_end].to_string(),
                    is_empty_doc_placeholder: false,
                });
            } else {
                for seg in inner_segs {
                    let ss = seg.start.max(0) as usize;
                    let se = seg.end.max(0) as usize;
                    if ss > cursor {
                        spans.push(LosslessEditableSpan {
                            id: format!("b{bi}:s{span_idx}"),
                            block_idx: bi,
                            block_kind: "heading".to_string(),
                            heading_level: level,
                            byte_start: cursor,
                            byte_end: ss,
                            line: blk_line,
                            text: source[cursor..ss].to_string(),
                            is_empty_doc_placeholder: false,
                        });
                        span_idx += 1;
                    }
                    let s_raw = source[ss..se].to_string();
                    protected.push(LosslessProtectedSpan {
                        id: next_prot_id(),
                        kind: seg.kind.clone(),
                        byte_start: ss,
                        byte_end: se,
                        line: blk_line,
                        label: protected_label_of(&seg.kind, &s_raw),
                        raw: s_raw,
                    });
                    cursor = cursor.max(se);
                }
                if cursor < edit_end {
                    spans.push(LosslessEditableSpan {
                        id: format!("b{bi}:s{span_idx}"),
                        block_idx: bi,
                        block_kind: "heading".to_string(),
                        heading_level: level,
                        byte_start: cursor,
                        byte_end: edit_end,
                        line: blk_line,
                        text: source[cursor..edit_end].to_string(),
                        is_empty_doc_placeholder: false,
                    });
                }
            }
            continue;
        }

        // Ordinary paragraph block
        let mut span_idx = 0usize;
        for ln in &lines {
            if ln.content_end < b_start {
                continue;
            }
            if ln.byte_start > b_end {
                break;
            }
            let line_start = ln.byte_start.max(b_start).max(bom);
            let line_end = ln.content_end.min(b_end);
            if line_end < line_start {
                continue;
            }
            let line_num = ln.index + 1;
            let line_covered = all_segs.iter().find(|s| {
                (s.kind == "unknown" || s.kind == "code")
                    && is_covering(
                        s.start.max(0) as usize,
                        s.end.max(0) as usize,
                        line_start,
                        line_end,
                    )
            });
            if let Some(cov) = line_covered {
                let cs = cov.start.max(0) as usize;
                let ce = cov.end.max(0) as usize;
                let raw = source[cs..ce].to_string();
                protected.push(LosslessProtectedSpan {
                    id: next_prot_id(),
                    kind: cov.kind.clone(),
                    byte_start: cs,
                    byte_end: ce,
                    line: line_num,
                    label: protected_label_of(&cov.kind, &raw),
                    raw,
                });
                continue;
            }

            let mut effective_end = line_end;
            if ln.content_end == b_end {
                let sl = &source[line_start..line_end];
                effective_end = line_start + trim_trailing_anchor(sl).len();
            }
            let line_segs: Vec<&SrcSegment> = all_segs
                .iter()
                .copied()
                .filter(|s| {
                    let ss = s.start.max(0) as usize;
                    let se = s.end.max(0) as usize;
                    ss >= line_start && se <= effective_end && se > ss
                })
                .collect();

            let mut cursor = line_start;
            for seg in &line_segs {
                let ss = seg.start.max(0) as usize;
                let se = seg.end.max(0) as usize;
                if ss > cursor {
                    spans.push(LosslessEditableSpan {
                        id: format!("b{bi}:s{span_idx}"),
                        block_idx: bi,
                        block_kind: "paragraph".to_string(),
                        heading_level: 0,
                        byte_start: cursor,
                        byte_end: ss,
                        line: line_num,
                        text: source[cursor..ss].to_string(),
                        is_empty_doc_placeholder: false,
                    });
                    span_idx += 1;
                }
                let s_raw = source[ss..se].to_string();
                protected.push(LosslessProtectedSpan {
                    id: next_prot_id(),
                    kind: seg.kind.clone(),
                    byte_start: ss,
                    byte_end: se,
                    line: line_num,
                    label: protected_label_of(&seg.kind, &s_raw),
                    raw: s_raw,
                });
                cursor = cursor.max(se);
            }
            if cursor < effective_end || (line_segs.is_empty() && line_start == effective_end) {
                spans.push(LosslessEditableSpan {
                    id: format!("b{bi}:s{span_idx}"),
                    block_idx: bi,
                    block_kind: "paragraph".to_string(),
                    heading_level: 0,
                    byte_start: cursor,
                    byte_end: effective_end,
                    line: line_num,
                    text: source[cursor..effective_end].to_string(),
                    is_empty_doc_placeholder: false,
                });
                span_idx += 1;
            }
        }
    }

    // Defensive coverage for any non-blank line not covered by doc.blocks / detached segments.
    for ln in &lines {
        let ls = ln.byte_start.max(bom);
        let le = ln.content_end;
        if le <= ls {
            continue;
        }
        let slice = &source[ls..le];
        if slice.trim().is_empty() {
            continue;
        }
        let already = covered_blocks
            .iter()
            .any(|&(rs, re)| ranges_overlap(ls, le, rs, re) || is_covering(rs, re, ls, le));
        if !already {
            protected.push(LosslessProtectedSpan {
                id: next_prot_id(),
                kind: "unknown".to_string(),
                byte_start: ls,
                byte_end: le,
                line: ln.index + 1,
                label: protected_label_of("unknown", slice),
                raw: slice.to_string(),
            });
        }
    }

    (doc, spans, protected)
}

/// Self-contained lossless rich-editing session over exact UTF-8 source bytes.
#[derive(Debug, Clone)]
pub struct LosslessRichSession {
    original_source: String,
    source: String,
    format: String,
    doc: SrcDoc,
    spans: Vec<LosslessEditableSpan>,
    protected_spans: Vec<LosslessProtectedSpan>,
    undo_stack: Vec<LosslessHistoryEntry>,
    redo_stack: Vec<LosslessHistoryEntry>,
    composing_preedit: Option<String>,
    last_fallback: Option<LosslessFallback>,
}

impl LosslessRichSession {
    pub fn new(source: &str, format: &str) -> Self {
        let fmt = if format == "md" { "md" } else { "ad" };
        let (doc, spans, protected_spans) = build_spans_and_protected(source, fmt);
        Self {
            original_source: source.to_string(),
            source: source.to_string(),
            format: fmt.to_string(),
            doc,
            spans,
            protected_spans,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            composing_preedit: None,
            last_fallback: None,
        }
    }

    fn reindex(&mut self) {
        let (doc, spans, protected_spans) = build_spans_and_protected(&self.source, &self.format);
        self.doc = doc;
        self.spans = spans;
        self.protected_spans = protected_spans;
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn original_source(&self) -> &str {
        &self.original_source
    }

    pub fn version(&self) -> &str {
        &self.doc.version
    }

    pub fn locatable(&self) -> bool {
        self.doc.locatable
    }

    pub fn is_dirty(&self) -> bool {
        self.source != self.original_source
    }

    pub fn spans(&self) -> &[LosslessEditableSpan] {
        &self.spans
    }

    pub fn protected_spans(&self) -> &[LosslessProtectedSpan] {
        &self.protected_spans
    }

    pub fn composing_preedit(&self) -> Option<&str> {
        self.composing_preedit.as_deref()
    }

    pub fn last_fallback(&self) -> Option<&LosslessFallback> {
        self.last_fallback.as_ref()
    }

    pub fn clear_fallback(&mut self) {
        self.last_fallback = None;
    }

    pub fn ime_preedit(&mut self, text: &str) {
        if text.is_empty() {
            self.composing_preedit = None;
        } else {
            self.composing_preedit = Some(text.to_string());
        }
    }

    pub fn ime_cancel(&mut self) {
        self.composing_preedit = None;
    }

    pub fn ime_commit(
        &mut self,
        base_version: &str,
        span_id: &str,
        local_start: usize,
        local_end: usize,
        text: &str,
    ) -> LosslessEditOutcome {
        self.composing_preedit = None;
        self.apply_span_edit(base_version, span_id, local_start, local_end, text)
    }

    fn refuse(
        &mut self,
        reason: &str,
        byte_start: usize,
        byte_end: usize,
        pending_text: &str,
        label: Option<&str>,
    ) -> LosslessEditOutcome {
        let total = self.source.len();
        let safe_start = byte_start.min(total);
        let safe_end = byte_end.max(safe_start).min(total);
        let message = reason_message_of(reason, label);
        let fb = LosslessFallback {
            reason: reason.to_string(),
            message: message.clone(),
            line: line_number_at_byte(&self.source, safe_start),
            byte_start: safe_start,
            byte_end: safe_end,
            pending_text: pending_text.to_string(),
        };
        self.last_fallback = Some(fb.clone());
        LosslessEditOutcome {
            ok: false,
            reason: reason.to_string(),
            message,
            version: self.doc.version.clone(),
            patch: None,
            inverse: None,
            fallback: Some(fb),
        }
    }

    pub fn apply_span_edit(
        &mut self,
        base_version: &str,
        span_id: &str,
        local_start: usize,
        local_end: usize,
        insert_text: &str,
    ) -> LosslessEditOutcome {
        if base_version != self.doc.version {
            return self.refuse("stale_version", 0, 0, insert_text, None);
        }
        if !self.doc.locatable {
            return self.refuse("unlocatable", 0, 0, insert_text, None);
        }

        let Some(span) = self.spans.iter().find(|s| s.id == span_id).cloned() else {
            if let Some(prot) = self.protected_spans.iter().find(|p| p.id == span_id).cloned() {
                return self.refuse(
                    &format!("protected_syntax:{}", prot.kind),
                    prot.byte_start,
                    prot.byte_end,
                    insert_text,
                    Some(&prot.label),
                );
            }
            return self.refuse("invalid_span", 0, 0, insert_text, None);
        };

        let span_bytes = span.byte_end - span.byte_start;
        if local_start > local_end || local_end > span_bytes {
            return self.refuse(
                "out_of_range",
                span.byte_start,
                span.byte_end,
                insert_text,
                None,
            );
        }

        let abs_start = span.byte_start + local_start;
        let abs_end = span.byte_start + local_end;
        let bom = self.doc.bomBytes.max(0) as usize;
        if bom > 0 && abs_start < bom {
            return self.refuse("bom_range", 0, bom, insert_text, Some("UTF-8 BOM"));
        }
        if !isByteBoundary(&self.source, abs_start as i64)
            || !isByteBoundary(&self.source, abs_end as i64)
        {
            return self.refuse(
                "cut_codepoint",
                span.byte_start,
                span.byte_end,
                insert_text,
                None,
            );
        }

        if let Some(boundary_err) =
            check_syntax_boundary(&span, &self.source, local_start, local_end, insert_text)
        {
            return self.refuse(boundary_err, abs_start, abs_end, insert_text, None);
        }

        let patch = SrcPatch {
            start: abs_start as i64,
            end: abs_end as i64,
            text: insert_text.to_string(),
        };
        let applied = applySourcePatches(&self.source, base_version, vec![patch.clone()]);
        if !applied.ok {
            let r = if applied.reason.is_empty() {
                "patch_rejected".to_string()
            } else {
                applied.reason
            };
            return self.refuse(&r, abs_start, abs_end, insert_text, None);
        }

        let Some(inverse) = verify_post_patch_invariants(
            &self.source,
            &self.format,
            &self.doc,
            &applied.text,
            &applied.version,
            applied.applied,
            span.is_empty_doc_placeholder,
        ) else {
            return self.refuse(
                "syntax_boundary:structure_changed",
                abs_start,
                abs_end,
                insert_text,
                None,
            );
        };

        self.source = applied.text;
        self.reindex();
        self.undo_stack.push(LosslessHistoryEntry {
            forward: patch.clone(),
            inverse: inverse.clone(),
        });
        self.redo_stack.clear();
        self.last_fallback = None;

        LosslessEditOutcome {
            ok: true,
            reason: String::new(),
            message: String::new(),
            version: self.doc.version.clone(),
            patch: Some(patch),
            inverse: Some(inverse),
            fallback: None,
        }
    }

    pub fn apply_range_edit(
        &mut self,
        base_version: &str,
        byte_start: usize,
        byte_end: usize,
        insert_text: &str,
    ) -> LosslessEditOutcome {
        if base_version != self.doc.version {
            return self.refuse("stale_version", byte_start, byte_end, insert_text, None);
        }
        if !self.doc.locatable {
            return self.refuse("unlocatable", byte_start, byte_end, insert_text, None);
        }
        let total = byteLengthOf(&self.source).max(0) as usize;
        if byte_start > byte_end || byte_end > total {
            return self.refuse("out_of_range", byte_start, byte_end, insert_text, None);
        }
        let bom = self.doc.bomBytes.max(0) as usize;
        if bom > 0 && byte_start < bom {
            return self.refuse("bom_range", 0, bom, insert_text, Some("UTF-8 BOM"));
        }
        if !isByteBoundary(&self.source, byte_start as i64)
            || !isByteBoundary(&self.source, byte_end as i64)
        {
            return self.refuse("cut_codepoint", byte_start, byte_end, insert_text, None);
        }

        if let Some(exact) = self
            .spans
            .iter()
            .find(|s| byte_start >= s.byte_start && byte_end <= s.byte_end)
            .cloned()
        {
            return self.apply_span_edit(
                base_version,
                &exact.id,
                byte_start - exact.byte_start,
                byte_end - exact.byte_start,
                insert_text,
            );
        }

        let touched: Vec<&LosslessEditableSpan> = self
            .spans
            .iter()
            .filter(|s| ranges_overlap(byte_start, byte_end, s.byte_start, s.byte_end))
            .collect();
        if touched.len() >= 2 {
            let first_blk = touched[0].block_idx;
            let cross_blk = touched.iter().any(|s| s.block_idx != first_blk);
            return self.refuse(
                if cross_blk { "cross_block" } else { "cross_node" },
                byte_start,
                byte_end,
                insert_text,
                None,
            );
        }

        let mut matching: Vec<LosslessProtectedSpan> = self
            .protected_spans
            .iter()
            .filter(|p| {
                ranges_overlap(byte_start, byte_end, p.byte_start, p.byte_end)
                    || (byte_start == byte_end
                        && byte_start >= p.byte_start
                        && byte_start <= p.byte_end)
            })
            .cloned()
            .collect();
        matching.sort_by_key(|p| p.byte_end - p.byte_start);
        if let Some(prot) = matching.first() {
            if touched.len() == 1
                && byte_end > byte_start
                && (byte_start < prot.byte_start || byte_end > prot.byte_end)
            {
                return self.refuse("cross_node", byte_start, byte_end, insert_text, None);
            }
            return self.refuse(
                &format!("protected_syntax:{}", prot.kind),
                prot.byte_start,
                prot.byte_end,
                insert_text,
                Some(&prot.label),
            );
        }

        let sl = &self.source[byte_start..byte_end];
        if sl.contains('\n') || sl.contains('\r') {
            return self.refuse("cross_block", byte_start, byte_end, insert_text, None);
        }
        self.refuse(
            "protected_syntax:syntax_prefix",
            byte_start,
            byte_end,
            insert_text,
            Some("语法前缀"),
        )
    }

    pub fn undo(&mut self) -> bool {
        let Some(entry) = self.undo_stack.pop() else {
            return false;
        };
        let ver = sourceVersion(&self.source);
        let res = applySourcePatches(&self.source, &ver, vec![entry.inverse.clone()]);
        if !res.ok {
            self.undo_stack.push(entry);
            return false;
        }
        self.source = res.text;
        self.reindex();
        self.redo_stack.push(entry);
        self.last_fallback = None;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(entry) = self.redo_stack.pop() else {
            return false;
        };
        let ver = sourceVersion(&self.source);
        let res = applySourcePatches(&self.source, &ver, vec![entry.forward.clone()]);
        if !res.ok {
            self.redo_stack.push(entry);
            return false;
        }
        self.source = res.text;
        self.reindex();
        self.undo_stack.push(entry);
        self.last_fallback = None;
        true
    }

    pub fn unit_offset_of_byte(&self, byte_offset: usize) -> Option<usize> {
        let u = unitOffsetOfByte(&self.source, byte_offset as i64);
        if u < 0 {
            None
        } else {
            Some(u as usize)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn jade_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../auto-jade")
            .canonicalize()
            .expect("sibling auto-jade repo exists")
    }

    fn insert_at(bytes: &[u8], at: usize, text: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(bytes.len() + text.len());
        out.extend_from_slice(&bytes[..at]);
        out.extend_from_slice(text.as_bytes());
        out.extend_from_slice(&bytes[at..]);
        out
    }

    #[test]
    fn plan052_lossless_13_headings_readmes_empty_and_writing_sample() {
        let jade = jade_root();
        let wiki = jade.join("docs/releases/v0.1.0-rc/sample-workspace/wiki");
        let exp_raw =
            std::fs::read_to_string(jade.join("tests/default-editor/042/expectations.json"))
                .expect("read 042 expectations.json");
        let exp: serde_json::Value = serde_json::from_str(&exp_raw).expect("parse expectations");
        let pages = exp["pages"].as_object().expect("pages map");

        let mut non_empty = 0usize;
        for (rel, meta) in pages {
            let raw = std::fs::read(wiki.join(rel)).expect("read sample page");
            let src = std::str::from_utf8(&raw).expect("valid utf8");
            let mut sess = LosslessRichSession::new(src, "ad");
            assert!(sess.locatable(), "{rel} must be locatable");

            if meta.get("insertXAt").and_then(|v| v.as_u64()).is_none() {
                // Empty page
                assert_eq!(raw.len(), 0, "{rel}");
                let sid = sess.spans()[0].id.clone();
                let v0 = sess.version().to_string();
                let r = sess.apply_span_edit(&v0, &sid, 0, 0, "X");
                assert!(r.ok, "{rel}: {}", r.reason);
                assert_eq!(sess.source(), "X");
                assert!(sess.is_dirty());
                assert!(sess.undo());
                assert_eq!(sess.source(), "");
                assert!(!sess.is_dirty());
                continue;
            }

            non_empty += 1;
            let insert_at_byte = meta["insertXAt"].as_u64().unwrap() as usize;
            let h_span = sess
                .spans()
                .iter()
                .find(|s| s.block_kind == "heading")
                .unwrap_or_else(|| panic!("{rel} must expose an editable heading span"))
                .clone();
            assert_eq!(
                h_span.byte_start, insert_at_byte,
                "{rel}: heading span byte_start matches independent insertXAt"
            );

            let v0 = sess.version().to_string();
            let res = sess.apply_span_edit(&v0, &h_span.id, 0, 0, "X");
            assert!(res.ok, "{rel} edit failed: {}", res.reason);
            let expected = insert_at(&raw, insert_at_byte, "X");
            assert_eq!(
                sess.source().as_bytes(),
                expected.as_slice(),
                "{rel}: byte-for-byte parity on heading insert X"
            );
            assert!(sess.is_dirty());

            // Undo restores exact original bytes and clears dirty
            assert!(sess.undo(), "{rel}: undo");
            assert_eq!(sess.source().as_bytes(), raw.as_slice(), "{rel}: undo exact");
            assert!(!sess.is_dirty(), "{rel}: dirty cleared after undo");
        }
        assert_eq!(non_empty, 13, "all 13 non-empty headings verified");

        // Verify 写作示例.ad preserves [[欢迎]] and every untouched byte on paragraph edit
        let writing_raw = std::fs::read(wiki.join("写作示例.ad")).unwrap();
        let writing_src = std::str::from_utf8(&writing_raw).unwrap();
        let mut wsess = LosslessRichSession::new(writing_src, "ad");
        let ret_span = wsess
            .spans()
            .iter()
            .find(|s| s.text.contains("返回"))
            .expect("返回 span before [[欢迎]]")
            .clone();
        assert_eq!(ret_span.text, "返回 ");
        let wv0 = wsess.version().to_string();
        let wr = wsess.apply_span_edit(&wv0, &ret_span.id, 0, 0, "请");
        assert!(wr.ok, "{}", wr.reason);
        assert_eq!(
            wsess.source().as_bytes(),
            insert_at(&writing_raw, ret_span.byte_start, "请").as_slice()
        );
        assert!(wsess.source().contains("请返回 [[欢迎]]。"));

        // Verify both READMEs (md)
        let readme_dir = jade.join("tests/default-editor/042/fixtures/readme-db45539");
        for name in ["README.md", "README.cn.md"] {
            let raw = std::fs::read(readme_dir.join(name)).unwrap();
            let src = std::str::from_utf8(&raw).unwrap();
            let mut rsess = LosslessRichSession::new(src, "md");
            let h = rsess
                .spans()
                .iter()
                .find(|s| s.block_kind == "heading")
                .expect("README heading")
                .clone();
            let rv0 = rsess.version().to_string();
            let rr = rsess.apply_span_edit(&rv0, &h.id, 0, 0, "X");
            assert!(rr.ok, "{name}: {}", rr.reason);
            assert_eq!(
                rsess.source().as_bytes(),
                insert_at(&raw, h.byte_start, "X").as_slice()
            );
            assert!(rsess.undo());
            assert_eq!(rsess.source().as_bytes(), raw.as_slice());
        }
    }

    #[test]
    fn plan052_lossless_cjk_ime_delete_replace_undo_redo_and_core_disable_reserialize() {
        let src = "---\r\ntitle: 笔记\r\n---\r\n\r\n# 欢迎\r\n\r\n这是原始段落，含 [[双链]] 与 ![图](./a.png \"标题\")。\r\n";
        let core = crate::ui::autodown_editor::core::autodown_editor("plan052-lossless-core");
        core.enable_lossless_mode(src, "ad");

        // emit_document in lossless mode returns exact original bytes (never re-serializes)
        assert_eq!(core.emit_document(), src);

        // IME preedit + cancel: zero mutation, zero dirty
        {
            let mut guard = core.lossless_session_mut();
            let sess = guard.as_mut().unwrap();
            sess.ime_preedit("zhongwen");
            assert_eq!(sess.composing_preedit(), Some("zhongwen"));
            assert_eq!(sess.source(), src);
            assert!(!sess.is_dirty());
            sess.ime_cancel();
            assert_eq!(sess.composing_preedit(), None);
            assert_eq!(sess.source(), src);
            assert!(!sess.is_dirty());
        }

        // IME commit CJK text into ordinary paragraph
        let (p_id, v0) = {
            let guard = core.lossless_session_mut();
            let sess = guard.as_ref().unwrap();
            let p = sess
                .spans()
                .iter()
                .find(|s| s.block_kind == "paragraph" && s.text.contains("这是原始段落"))
                .unwrap();
            (p.id.clone(), sess.version().to_string())
        };
        let r1 = core.lossless_ime_commit(&v0, &p_id, "这是".len(), "这是".len(), "中文输入");
        assert!(r1.ok, "{}", r1.reason);
        let after_ime = core.emit_document();
        assert!(after_ime.contains("这是中文输入原始段落，含 [[双链]] 与 ![图](./a.png \"标题\")。"));
        assert!(after_ime.starts_with("---\r\ntitle: 笔记\r\n---\r\n\r\n"));

        // Replace and delete in heading
        let (h_id, v1) = {
            let guard = core.lossless_session_mut();
            let sess = guard.as_ref().unwrap();
            let h = sess
                .spans()
                .iter()
                .find(|s| s.block_kind == "heading")
                .unwrap();
            (h.id.clone(), sess.version().to_string())
        };
        let r2 = core.apply_lossless_span_edit(&v1, &h_id, 0, "欢迎".len(), "新标题😀");
        assert!(r2.ok, "{}", r2.reason);
        let after_replace = core.emit_document();
        assert!(after_replace.contains("# 新标题😀\r\n"));

        // Undo twice -> exact original bytes, dirty cleared
        assert!(core.lossless_undo());
        assert_eq!(core.emit_document(), after_ime);
        assert!(core.lossless_undo());
        assert_eq!(core.emit_document(), src);
        assert!(!core.lossless_is_dirty());

        // Redo twice -> restored
        assert!(core.lossless_redo());
        assert_eq!(core.emit_document(), after_ime);
        assert!(core.lossless_redo());
        assert_eq!(core.emit_document(), after_replace);
        assert!(core.lossless_is_dirty());

        crate::ui::autodown_editor::core::autodown_editor_dispose("plan052-lossless-core");
    }

    #[test]
    fn plan052_lossless_protected_syntax_and_guard_rejections() {
        let src = "\u{FEFF}---\r\ntitle: 测试\r\n---\r\n\r\n# 标题\r\n\r\n段落前 [[双链]] 与 `代码` 与 ![图](./a.png \"说明\") 与 \\*转义\\* 尾。\r\n\r\n```rust\nlet x = 1;\n```\r\n\r\n$CustomExt(a=1)\r\n";
        let mut sess = LosslessRichSession::new(src, "ad");
        let ver = sess.version().to_string();

        // 1. BOM
        let bom_r = sess.apply_range_edit(&ver, 0, 3, "X");
        assert!(!bom_r.ok);
        assert_eq!(bom_r.reason, "bom_range");
        assert_eq!(sess.source(), src);

        // 2. Protected kinds: wiki_link, code, md_image, escape, unknown (YAML & $CustomExt)
        for kind in ["wiki_link", "code", "md_image", "escape", "unknown"] {
            let p = sess
                .protected_spans()
                .iter()
                .find(|s| s.kind == kind && s.byte_start >= 3)
                .unwrap_or_else(|| panic!("expected protected span for {kind}"))
                .clone();
            let r = sess.apply_range_edit(&ver, p.byte_start, p.byte_end, "补充");
            assert!(!r.ok, "kind {kind} must be rejected");
            assert_eq!(r.reason, format!("protected_syntax:{kind}"));
            assert_eq!(sess.source(), src);
            let fb = r.fallback.expect("fallback metadata");
            assert_eq!(fb.byte_start, p.byte_start);
            assert_eq!(fb.byte_end, p.byte_end);
            assert_eq!(fb.line, p.line);
            assert_eq!(fb.pending_text, "补充");
        }

        // 3. Cross-block range
        let h = sess
            .spans()
            .iter()
            .find(|s| s.block_kind == "heading")
            .unwrap()
            .clone();
        let p = sess
            .spans()
            .iter()
            .find(|s| s.block_kind == "paragraph")
            .unwrap()
            .clone();
        let cross = sess.apply_range_edit(&ver, h.byte_start, p.byte_start + 3, "Z");
        assert!(!cross.ok);
        assert_eq!(cross.reason, "cross_block");
        assert_eq!(sess.source(), src);

        // 4. Cut UTF-8 codepoint
        let cut = sess.apply_range_edit(&ver, h.byte_start + 1, h.byte_start + 1, "X");
        assert!(!cut.ok);
        assert_eq!(cut.reason, "cut_codepoint");
        assert_eq!(sess.source(), src);

        // 5. Stale version
        let stale = sess.apply_span_edit("b0:0:0", &h.id, 0, 0, "X");
        assert!(!stale.ok);
        assert_eq!(stale.reason, "stale_version");
        assert_eq!(sess.source(), src);

        // 6. Syntax-boundary-breaking inputs
        for (bad, want) in [
            ("[[link]]", "syntax_boundary:wikilink"),
            ("`code`", "syntax_boundary:code"),
            ("a\nb", "syntax_boundary:newline"),
            ("\\*", "syntax_boundary:escape"),
            ("# ", "syntax_boundary:heading_marker"),
        ] {
            let r = sess.apply_span_edit(&ver, &p.id, 0, 0, bad);
            assert!(!r.ok, "bad input {bad:?} must be refused");
            assert_eq!(r.reason, want);
            assert_eq!(sess.source(), src);
            assert_eq!(r.fallback.unwrap().pending_text, bad);
        }
    }
}
