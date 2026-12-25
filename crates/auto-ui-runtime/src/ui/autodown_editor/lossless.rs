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

// ---------------------------------------------------------------------------
// PLAN-059: Native Rust Block-Level Lossless Patch Parity Helpers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LosslessBlockInfo {
    pub id: String,
    pub kind: String, // "heading" | "paragraph" | "task_list" | "list" | "callout" | "blockquote" | "code_block" | "table" | "hr" | "protected"
    pub byte_start: usize,
    pub byte_end: usize,
    pub line: usize,
    pub protected_kind: Option<String>,
    pub protected_label: Option<String>,
    pub is_yaml_frontmatter: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LosslessTaskItemInfo {
    pub id: String,
    pub block_id: String,
    pub line: usize,
    pub checked: bool,
    pub checkbox_byte_start: usize,
    pub checkbox_byte_end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LosslessBlockPatchResult {
    pub ok: bool,
    pub reason: String,
    pub message: String,
    pub text: String,
    pub version: String,
    pub patch: Option<SrcPatch>,
    pub inverse: Option<SrcPatch>,
    pub fallback: Option<LosslessFallback>,
}

fn detect_document_eol(source: &str) -> &'static str {
    if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

fn is_yaml_frontmatter_raw(raw: &str) -> bool {
    let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    clean.starts_with("---")
}

fn is_raw_html_block_line(line: &str) -> bool {
    let clean = line.strip_prefix('\u{FEFF}').unwrap_or(line);
    let mut sp = 0usize;
    let mut i = 0usize;
    for b in clean.bytes() {
        if b == b' ' && sp < 3 {
            i += 1;
            sp += 1;
        } else {
            break;
        }
    }
    let rest = &clean[i..];
    if rest.starts_with("<!--") {
        return true;
    }
    let Some(after_lt) = rest.strip_prefix('<') else {
        return false;
    };
    let tag_part = after_lt.strip_prefix('/').unwrap_or(after_lt);
    let tag_len = tag_part
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-')
        .count();
    if tag_len == 0 {
        return false;
    }
    let tag = tag_part[..tag_len].to_ascii_lowercase();
    let next_ok = tag_part
        .as_bytes()
        .get(tag_len)
        .map(|&b| b == b' ' || b == b'\t' || b == b'>' || b == b'/')
        .unwrap_or(true);
    if !next_ok {
        return false;
    }
    matches!(
        tag.as_str(),
        "address"
            | "article"
            | "aside"
            | "base"
            | "blockquote"
            | "body"
            | "caption"
            | "col"
            | "colgroup"
            | "dd"
            | "details"
            | "dialog"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "head"
            | "header"
            | "hr"
            | "html"
            | "iframe"
            | "legend"
            | "li"
            | "link"
            | "main"
            | "menu"
            | "nav"
            | "ol"
            | "option"
            | "p"
            | "pre"
            | "script"
            | "section"
            | "style"
            | "summary"
            | "table"
            | "tbody"
            | "td"
            | "tfoot"
            | "th"
            | "thead"
            | "title"
            | "tr"
            | "ul"
    )
}

fn eol_len_at(source: &str, offset: usize) -> usize {
    let bytes = source.as_bytes();
    if offset >= bytes.len() {
        return 0;
    }
    if offset + 1 < bytes.len() && bytes[offset] == b'\r' && bytes[offset + 1] == b'\n' {
        return 2;
    }
    if bytes[offset] == b'\n' {
        return 1;
    }
    0
}

fn parse_task_checkbox_on_line(line_text: &str, line_start: usize) -> Option<(usize, usize, bool)> {
    let bytes = line_text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    if i >= bytes.len() {
        return None;
    }
    if matches!(bytes[i], b'-' | b'*' | b'+') {
        i += 1;
    } else {
        let d_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == d_start || i >= bytes.len() || !matches!(bytes[i], b'.' | b')') {
            return None;
        }
        i += 1;
    }
    let sp_start = i;
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    if i == sp_start || i + 3 > bytes.len() {
        return None;
    }
    if bytes[i] == b'[' && matches!(bytes[i + 1], b' ' | b'x' | b'X') && bytes[i + 2] == b']' {
        let after = i + 3;
        if after < bytes.len() && (bytes[after] == b' ' || bytes[after] == b'\t') {
            let cb_start = line_start + i + 1;
            let checked = bytes[i + 1] != b' ';
            return Some((cb_start, cb_start + 1, checked));
        }
    }
    None
}

fn strip_list_prefix(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    if i < bytes.len() && matches!(bytes[i], b'-' | b'*' | b'+') {
        i += 1;
    } else {
        let d0 = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i > d0 && i < bytes.len() && matches!(bytes[i], b'.' | b')') {
            i += 1;
        } else {
            return line;
        }
    }
    let sp0 = i;
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    if i == sp0 {
        return line;
    }
    if i + 3 <= bytes.len()
        && bytes[i] == b'['
        && matches!(bytes[i + 1], b' ' | b'x' | b'X')
        && bytes[i + 2] == b']'
    {
        let mut j = i + 3;
        while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
            j += 1;
        }
        if j > i + 3 {
            return &line[j..];
        }
    }
    &line[i..]
}

fn strip_quote_prefix(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'>' {
        i += 1;
        if i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        return &line[i..];
    }
    line
}

pub fn parse_lossless_blocks(
    source: &str,
    format: &str,
) -> (SrcDoc, Vec<LosslessBlockInfo>, Vec<LosslessTaskItemInfo>) {
    let doc = parseSourceMap(source, format);
    let mut blocks = Vec::new();
    let mut task_items = Vec::new();
    if !doc.locatable || doc.byteLength == 0 {
        return (doc, blocks, task_items);
    }

    let bom = doc.bomBytes.max(0) as usize;
    let lines = compute_line_spans(source);
    let detached: Vec<&SrcSegment> = doc.segments.iter().filter(|s| s.block == -1).collect();
    let mut emitted_detached = vec![false; detached.len()];
    let mut all_segs: Vec<&SrcSegment> = doc.segments.iter().collect();
    all_segs.sort_by_key(|s| (s.start, s.end));

    let emit_detached_before = |limit: usize,
                                emitted: &mut [bool],
                                out_blocks: &mut Vec<LosslessBlockInfo>| {
        for (idx, seg) in detached.iter().enumerate() {
            if emitted[idx] {
                continue;
            }
            let s = seg.start.max(0) as usize;
            let e = seg.end.max(0) as usize;
            if s < limit {
                emitted[idx] = true;
                let raw = &source[s..e];
                let is_yaml = is_yaml_frontmatter_raw(raw);
                out_blocks.push(LosslessBlockInfo {
                    id: format!("prot-{}", out_blocks.len()),
                    kind: "protected".to_string(),
                    byte_start: s,
                    byte_end: e,
                    line: line_number_at_byte(source, s),
                    protected_kind: Some(seg.kind.clone()),
                    protected_label: Some(protected_label_of(&seg.kind, raw)),
                    is_yaml_frontmatter: is_yaml,
                });
            }
        }
    };

    for (bi, blk) in doc.blocks.iter().enumerate() {
        let b_start = blk.start.max(0) as usize;
        let b_end = blk.end.max(0) as usize;
        emit_detached_before(b_start, &mut emitted_detached, &mut blocks);

        let inside_detached = detached.iter().any(|seg| {
            let ss = seg.start.max(0) as usize;
            let se = seg.end.max(0) as usize;
            is_covering(ss, se, b_start, b_end) || (b_start >= ss && b_start < se)
        });
        if inside_detached {
            continue;
        }

        let blk_line = line_number_at_byte(source, b_start);
        let blk_id = format!("blk-{bi}");
        let eff_start = b_start.max(bom);

        if blk.kind == "code_block" {
            blocks.push(LosslessBlockInfo {
                id: blk_id,
                kind: "code_block".to_string(),
                byte_start: b_start,
                byte_end: b_end,
                line: blk_line,
                protected_kind: None,
                protected_label: None,
                is_yaml_frontmatter: false,
            });
            continue;
        }
        if blk.kind == "thematic_break" {
            blocks.push(LosslessBlockInfo {
                id: blk_id,
                kind: "hr".to_string(),
                byte_start: b_start,
                byte_end: b_end,
                line: blk_line,
                protected_kind: None,
                protected_label: None,
                is_yaml_frontmatter: false,
            });
            continue;
        }

        let covering = all_segs.iter().find(|s| {
            (s.kind == "code" || s.kind == "unknown")
                && is_covering(
                    s.start.max(0) as usize,
                    s.end.max(0) as usize,
                    b_start,
                    b_end,
                )
        });
        if let Some(cov) = covering {
            let raw = &source[b_start..b_end];
            blocks.push(LosslessBlockInfo {
                id: blk_id,
                kind: "protected".to_string(),
                byte_start: b_start,
                byte_end: b_end,
                line: blk_line,
                protected_kind: Some(cov.kind.clone()),
                protected_label: Some(protected_label_of(&cov.kind, raw)),
                is_yaml_frontmatter: false,
            });
            continue;
        }

        if blk.kind == "list" {
            let mut item_idx = 0usize;
            let mut found_task = false;
            for ln in &lines {
                if ln.content_end < b_start {
                    continue;
                }
                if ln.byte_start > b_end {
                    break;
                }
                let ls = ln.byte_start.max(b_start).max(bom);
                let le = ln.content_end.min(b_end);
                if le <= ls {
                    continue;
                }
                let lt = &source[ls..le];
                if lt.trim().is_empty() {
                    continue;
                }
                if let Some((cb_s, cb_e, checked)) = parse_task_checkbox_on_line(lt, ls) {
                    found_task = true;
                    task_items.push(LosslessTaskItemInfo {
                        id: format!("b{bi}:item{item_idx}"),
                        block_id: blk_id.clone(),
                        line: ln.index + 1,
                        checked,
                        checkbox_byte_start: cb_s,
                        checkbox_byte_end: cb_e,
                    });
                }
                item_idx += 1;
            }
            blocks.push(LosslessBlockInfo {
                id: blk_id,
                kind: if found_task { "task_list" } else { "list" }.to_string(),
                byte_start: b_start,
                byte_end: b_end,
                line: blk_line,
                protected_kind: None,
                protected_label: None,
                is_yaml_frontmatter: false,
            });
            continue;
        }

        if blk.kind == "blockquote" {
            let first_line = source[eff_start..b_end].lines().next().unwrap_or("");
            let stripped = strip_quote_prefix(first_line);
            let is_callout = stripped.starts_with("[!") && stripped.contains(']');
            blocks.push(LosslessBlockInfo {
                id: blk_id,
                kind: if is_callout { "callout" } else { "blockquote" }.to_string(),
                byte_start: b_start,
                byte_end: b_end,
                line: blk_line,
                protected_kind: None,
                protected_label: None,
                is_yaml_frontmatter: false,
            });
            continue;
        }

        if blk.kind == "table" || blk.kind == "heading" {
            blocks.push(LosslessBlockInfo {
                id: blk_id,
                kind: blk.kind.clone(),
                byte_start: b_start,
                byte_end: b_end,
                line: blk_line,
                protected_kind: None,
                protected_label: None,
                is_yaml_frontmatter: false,
            });
            continue;
        }

        if blk.kind == "paragraph" {
            let first_line = source[eff_start..b_end].lines().next().unwrap_or("");
            if is_raw_html_block_line(first_line) {
                blocks.push(LosslessBlockInfo {
                    id: blk_id,
                    kind: "protected".to_string(),
                    byte_start: b_start,
                    byte_end: b_end,
                    line: blk_line,
                    protected_kind: Some("raw_html".to_string()),
                    protected_label: Some("原始 HTML".to_string()),
                    is_yaml_frontmatter: false,
                });
            } else {
                blocks.push(LosslessBlockInfo {
                    id: blk_id,
                    kind: "paragraph".to_string(),
                    byte_start: b_start,
                    byte_end: b_end,
                    line: blk_line,
                    protected_kind: None,
                    protected_label: None,
                    is_yaml_frontmatter: false,
                });
            }
            continue;
        }

        let raw = &source[b_start..b_end];
        blocks.push(LosslessBlockInfo {
            id: blk_id,
            kind: "protected".to_string(),
            byte_start: b_start,
            byte_end: b_end,
            line: blk_line,
            protected_kind: Some(blk.kind.clone()),
            protected_label: Some(protected_label_of(&blk.kind, raw)),
            is_yaml_frontmatter: false,
        });
    }

    emit_detached_before(
        doc.byteLength.max(0) as usize + 1,
        &mut emitted_detached,
        &mut blocks,
    );
    blocks.sort_by_key(|b| (b.byte_start, b.byte_end));
    (doc, blocks, task_items)
}

fn block_patch_refusal(
    source: &str,
    version: &str,
    reason: &str,
    byte_start: usize,
    byte_end: usize,
    pending_text: &str,
    label: Option<&str>,
) -> LosslessBlockPatchResult {
    let total = source.len();
    let safe_start = byte_start.min(total);
    let safe_end = byte_end.max(safe_start).min(total);
    let message = reason_message_of(reason, label);
    LosslessBlockPatchResult {
        ok: false,
        reason: reason.to_string(),
        message: message.clone(),
        text: source.to_string(),
        version: version.to_string(),
        patch: None,
        inverse: None,
        fallback: Some(LosslessFallback {
            reason: reason.to_string(),
            message,
            line: line_number_at_byte(source, safe_start),
            byte_start: safe_start,
            byte_end: safe_end,
            pending_text: pending_text.to_string(),
        }),
    }
}

fn commit_atomic_block_patch(
    source: &str,
    format: &str,
    expected_version: &str,
    byte_start: usize,
    byte_end: usize,
    replacement: &str,
) -> LosslessBlockPatchResult {
    let prev_doc = parseSourceMap(source, format);
    if expected_version != prev_doc.version {
        return block_patch_refusal(
            source,
            &prev_doc.version,
            "stale_version",
            byte_start,
            byte_end,
            replacement,
            None,
        );
    }
    if !prev_doc.locatable {
        return block_patch_refusal(
            source,
            &prev_doc.version,
            "unlocatable",
            byte_start,
            byte_end,
            replacement,
            None,
        );
    }
    let total = byteLengthOf(source).max(0) as usize;
    if byte_start > byte_end || byte_end > total {
        return block_patch_refusal(
            source,
            &prev_doc.version,
            "out_of_range",
            byte_start,
            byte_end,
            replacement,
            None,
        );
    }
    let bom = prev_doc.bomBytes.max(0) as usize;
    if bom > 0 && byte_start < bom {
        return block_patch_refusal(
            source,
            &prev_doc.version,
            "bom_range",
            0,
            bom,
            replacement,
            Some("UTF-8 BOM"),
        );
    }
    if !isByteBoundary(source, byte_start as i64) || !isByteBoundary(source, byte_end as i64) {
        return block_patch_refusal(
            source,
            &prev_doc.version,
            "cut_codepoint",
            byte_start,
            byte_end,
            replacement,
            None,
        );
    }

    let patch = SrcPatch {
        start: byte_start as i64,
        end: byte_end as i64,
        text: replacement.to_string(),
    };
    let applied = applySourcePatches(source, expected_version, vec![patch.clone()]);
    if !applied.ok {
        let r = if applied.reason.is_empty() {
            "patch_rejected"
        } else {
            &applied.reason
        };
        return block_patch_refusal(
            source,
            &prev_doc.version,
            r,
            byte_start,
            byte_end,
            replacement,
            None,
        );
    }

    let inv = invertPatches(applied.applied);
    let rt = applySourcePatches(&applied.text, &applied.version, inv.clone());
    if !rt.ok || rt.text != source {
        return block_patch_refusal(
            source,
            &prev_doc.version,
            "invert_mismatch",
            byte_start,
            byte_end,
            replacement,
            None,
        );
    }

    let next_doc = parseSourceMap(&applied.text, format);
    if !next_doc.locatable {
        return block_patch_refusal(
            source,
            &prev_doc.version,
            "syntax_boundary:unlocatable_after_patch",
            byte_start,
            byte_end,
            replacement,
            None,
        );
    }

    LosslessBlockPatchResult {
        ok: true,
        reason: String::new(),
        message: String::new(),
        text: applied.text,
        version: applied.version,
        patch: Some(patch),
        inverse: inv.into_iter().next(),
        fallback: None,
    }
}

/// PLAN-059: Toggle a single task item checkbox (`[ ]` <-> `[x]`) via an exact 1-byte `SrcPatch`.
pub fn toggle_task_item_patch(
    source: &str,
    format: &str,
    expected_version: &str,
    item_id: &str,
) -> LosslessBlockPatchResult {
    let (doc, _, items) = parse_lossless_blocks(source, format);
    if expected_version != doc.version {
        return block_patch_refusal(source, &doc.version, "stale_version", 0, 0, "", None);
    }
    if !doc.locatable {
        return block_patch_refusal(source, &doc.version, "unlocatable", 0, 0, "", None);
    }
    let Some(item) = items.into_iter().find(|it| it.id == item_id) else {
        return block_patch_refusal(source, &doc.version, "invalid_task_item", 0, 0, "", None);
    };
    let next = if item.checked { " " } else { "x" };
    commit_atomic_block_patch(
        source,
        format,
        expected_version,
        item.checkbox_byte_start,
        item.checkbox_byte_end,
        next,
    )
}

/// PLAN-059: Move `source_block_id` before/after `target_block_id` as one minimal atomic `SrcPatch`.
pub fn move_block_patch(
    source: &str,
    format: &str,
    expected_version: &str,
    source_block_id: &str,
    target_block_id: &str,
    position: &str,
) -> LosslessBlockPatchResult {
    let (doc, blocks, _) = parse_lossless_blocks(source, format);
    if expected_version != doc.version {
        return block_patch_refusal(source, &doc.version, "stale_version", 0, 0, "", None);
    }
    if !doc.locatable {
        return block_patch_refusal(source, &doc.version, "unlocatable", 0, 0, "", None);
    }
    if position != "before" && position != "after" {
        return block_patch_refusal(source, &doc.version, "invalid_position", 0, 0, "", None);
    }

    let Some(s_idx) = blocks.iter().position(|b| b.id == source_block_id) else {
        return block_patch_refusal(source, &doc.version, "invalid_block", 0, 0, "", None);
    };
    let Some(t_idx) = blocks.iter().position(|b| b.id == target_block_id) else {
        return block_patch_refusal(source, &doc.version, "invalid_block", 0, 0, "", None);
    };

    let s_blk = &blocks[s_idx];
    let t_blk = &blocks[t_idx];
    if s_blk.kind == "protected" {
        let pk = s_blk.protected_kind.as_deref().unwrap_or("protected");
        return block_patch_refusal(
            source,
            &doc.version,
            &format!("protected_syntax:{pk}"),
            s_blk.byte_start,
            s_blk.byte_end,
            "",
            s_blk.protected_label.as_deref(),
        );
    }
    if t_blk.kind == "protected" {
        let pk = t_blk.protected_kind.as_deref().unwrap_or("protected");
        return block_patch_refusal(
            source,
            &doc.version,
            &format!("protected_syntax:{pk}"),
            t_blk.byte_start,
            t_blk.byte_end,
            "",
            t_blk.protected_label.as_deref(),
        );
    }
    if s_idx == t_idx
        || (position == "before" && s_idx + 1 == t_idx)
        || (position == "after" && t_idx + 1 == s_idx)
    {
        return block_patch_refusal(
            source,
            &doc.version,
            "noop_move",
            s_blk.byte_start,
            s_blk.byte_end,
            "",
            None,
        );
    }

    let lo = s_idx.min(t_idx);
    let hi = s_idx.max(t_idx);
    let bom = doc.bomBytes.max(0) as usize;
    for b in &blocks[lo..=hi] {
        if b.is_yaml_frontmatter {
            return block_patch_refusal(
                source,
                &doc.version,
                "protected_syntax:unknown",
                b.byte_start,
                b.byte_end,
                "",
                Some("YAML 元数据"),
            );
        }
    }

    let min_start = blocks[lo].byte_start.max(bom);
    let max_end = blocks[hi].byte_end;
    let eol = detect_document_eol(source);

    let mut raw_slices: Vec<&str> = Vec::with_capacity(hi - lo + 1);
    let mut gaps: Vec<String> = Vec::with_capacity(hi - lo);
    for i in lo..=hi {
        let b = &blocks[i];
        raw_slices.push(&source[b.byte_start.max(bom)..b.byte_end]);
        if i < hi {
            let next = &blocks[i + 1];
            let g = &source[b.byte_end..next.byte_start.max(bom)];
            if g.is_empty() {
                gaps.push(format!("{eol}{eol}"));
            } else {
                gaps.push(g.to_string());
            }
        }
    }

    let mut order: Vec<usize> = (0..=(hi - lo)).collect();
    let rel_s = s_idx - lo;
    let rel_t = t_idx - lo;
    let pos_s = order.iter().position(|&x| x == rel_s).unwrap();
    order.remove(pos_s);
    let pos_t = order.iter().position(|&x| x == rel_t).unwrap();
    let ins_at = if position == "before" { pos_t } else { pos_t + 1 };
    order.insert(ins_at, rel_s);

    let mut replacement = String::new();
    for (idx, &orig) in order.iter().enumerate() {
        replacement.push_str(raw_slices[orig]);
        if idx + 1 < order.len() {
            replacement.push_str(&gaps[idx]);
        }
    }

    commit_atomic_block_patch(
        source,
        format,
        expected_version,
        min_start,
        max_end,
        &replacement,
    )
}

/// PLAN-059: Delete a non-protected block cleanly along with its separating newline.
pub fn delete_block_patch(
    source: &str,
    format: &str,
    expected_version: &str,
    block_id: &str,
) -> LosslessBlockPatchResult {
    let (doc, blocks, _) = parse_lossless_blocks(source, format);
    if expected_version != doc.version {
        return block_patch_refusal(source, &doc.version, "stale_version", 0, 0, "", None);
    }
    if !doc.locatable {
        return block_patch_refusal(source, &doc.version, "unlocatable", 0, 0, "", None);
    }
    let Some(idx) = blocks.iter().position(|b| b.id == block_id) else {
        return block_patch_refusal(source, &doc.version, "invalid_block", 0, 0, "", None);
    };
    let blk = &blocks[idx];
    if blk.kind == "protected" {
        let pk = blk.protected_kind.as_deref().unwrap_or("protected");
        return block_patch_refusal(
            source,
            &doc.version,
            &format!("protected_syntax:{pk}"),
            blk.byte_start,
            blk.byte_end,
            "",
            blk.protected_label.as_deref(),
        );
    }

    let bom = doc.bomBytes.max(0) as usize;
    let total = source.len();
    let mut del_start = blk.byte_start.max(bom);
    let mut del_end = blk.byte_end;

    let e1 = eol_len_at(source, del_end);
    if e1 > 0 {
        del_end += e1;
        let e2 = eol_len_at(source, del_end);
        if e2 > 0 {
            del_end += e2;
        }
    }

    if del_end >= total && idx > 0 {
        let prev = &blocks[idx - 1];
        let floor = prev.byte_end.max(bom);
        let gap = &source[floor..del_start];
        if gap.starts_with("\r\n\r\n") {
            del_start = floor + 2;
        } else if gap.starts_with("\n\n") {
            del_start = floor + 1;
        } else if prev.is_yaml_frontmatter && source[prev.byte_start..prev.byte_end].ends_with('\n')
        {
            del_start = floor;
        }
    }

    commit_atomic_block_patch(source, format, expected_version, del_start, del_end, "")
}

/// PLAN-059: Convert a non-protected block's type by patching ONLY `[block.byte_start, block.byte_end)`.
pub fn convert_block_type_patch(
    source: &str,
    format: &str,
    expected_version: &str,
    block_id: &str,
    target_kind: &str,
) -> LosslessBlockPatchResult {
    let (doc, blocks, _) = parse_lossless_blocks(source, format);
    if expected_version != doc.version {
        return block_patch_refusal(source, &doc.version, "stale_version", 0, 0, "", None);
    }
    if !doc.locatable {
        return block_patch_refusal(source, &doc.version, "unlocatable", 0, 0, "", None);
    }
    let Some(blk) = blocks.iter().find(|b| b.id == block_id) else {
        return block_patch_refusal(source, &doc.version, "invalid_block", 0, 0, "", None);
    };
    if blk.kind == "protected" {
        let pk = blk.protected_kind.as_deref().unwrap_or("protected");
        return block_patch_refusal(
            source,
            &doc.version,
            &format!("protected_syntax:{pk}"),
            blk.byte_start,
            blk.byte_end,
            "",
            blk.protected_label.as_deref(),
        );
    }

    let bom = doc.bomBytes.max(0) as usize;
    let start = blk.byte_start.max(bom);
    let raw = &source[start..blk.byte_end];
    let raw_lines: Vec<&str> = raw
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();

    let extracted: Vec<String> = match blk.kind.as_str() {
        "heading" => {
            let line = raw_lines.first().copied().unwrap_or("");
            if let Some((_, pref)) = heading_prefix_info(line) {
                vec![trim_trailing_closing_hashes(&line[pref..]).to_string()]
            } else {
                vec![line.to_string()]
            }
        }
        "paragraph" => raw_lines.iter().map(|l| (*l).to_string()).collect(),
        "task_list" | "list" => raw_lines
            .iter()
            .map(|l| strip_list_prefix(l).to_string())
            .collect(),
        "callout" => raw_lines
            .iter()
            .skip(1)
            .map(|l| strip_quote_prefix(l).to_string())
            .collect(),
        "blockquote" => raw_lines
            .iter()
            .map(|l| strip_quote_prefix(l).to_string())
            .collect(),
        "code_block" => {
            if raw_lines.len() >= 2 {
                raw_lines[1..raw_lines.len() - 1]
                    .iter()
                    .map(|l| (*l).to_string())
                    .collect()
            } else {
                vec![String::new()]
            }
        }
        _ => {
            return block_patch_refusal(
                source,
                &doc.version,
                "unsupported_conversion",
                blk.byte_start,
                blk.byte_end,
                "",
                None,
            );
        }
    };

    let eol = detect_document_eol(source);
    let content_lines = if extracted.is_empty() {
        vec![String::new()]
    } else {
        extracted
    };
    let single_line = {
        let joined = content_lines
            .iter()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if joined.is_empty() {
            "标题".to_string()
        } else {
            joined
        }
    };

    let replacement = match target_kind {
        "paragraph" => {
            let j = content_lines.join(eol);
            if j.trim().is_empty() {
                "新段落".to_string()
            } else {
                j
            }
        }
        "h1" => format!("# {single_line}"),
        "h2" => format!("## {single_line}"),
        "h3" => format!("### {single_line}"),
        "task" => content_lines
            .iter()
            .map(|l| format!("- [ ] {l}"))
            .collect::<Vec<_>>()
            .join(eol),
        "bullet" => content_lines
            .iter()
            .map(|l| format!("- {l}"))
            .collect::<Vec<_>>()
            .join(eol),
        "ordered" => content_lines
            .iter()
            .enumerate()
            .map(|(i, l)| format!("{}. {l}", i + 1))
            .collect::<Vec<_>>()
            .join(eol),
        "quote" => content_lines
            .iter()
            .map(|l| format!("> {l}"))
            .collect::<Vec<_>>()
            .join(eol),
        "callout" => format!(
            "> [!NOTE]{eol}{}",
            content_lines
                .iter()
                .map(|l| format!("> {l}"))
                .collect::<Vec<_>>()
                .join(eol)
        ),
        "code" => format!("```text{eol}{}{eol}```", content_lines.join(eol)),
        _ => {
            return block_patch_refusal(
                source,
                &doc.version,
                "unsupported_conversion",
                blk.byte_start,
                blk.byte_end,
                "",
                None,
            );
        }
    };

    commit_atomic_block_patch(
        source,
        format,
        expected_version,
        start,
        blk.byte_end,
        &replacement,
    )
}

/// PLAN-059: Wrap or unwrap an inline formatting mark strictly within `span`'s UTF-8 byte range.
#[allow(clippy::too_many_arguments)]
pub fn toggle_inline_mark_patch(
    source: &str,
    format: &str,
    expected_version: &str,
    span: &LosslessEditableSpan,
    sel_byte_start: usize,
    sel_byte_end: usize,
    mark: &str,
    link_href: Option<&str>,
) -> LosslessBlockPatchResult {
    let doc = parseSourceMap(source, format);
    if expected_version != doc.version {
        return block_patch_refusal(
            source,
            &doc.version,
            "stale_version",
            sel_byte_start,
            sel_byte_end,
            "",
            None,
        );
    }
    if !doc.locatable {
        return block_patch_refusal(
            source,
            &doc.version,
            "unlocatable",
            sel_byte_start,
            sel_byte_end,
            "",
            None,
        );
    }
    if sel_byte_start < span.byte_start
        || sel_byte_end > span.byte_end
        || sel_byte_start > sel_byte_end
    {
        return block_patch_refusal(
            source,
            &doc.version,
            "out_of_range",
            sel_byte_start,
            sel_byte_end,
            "",
            None,
        );
    }
    if sel_byte_start == sel_byte_end {
        return block_patch_refusal(
            source,
            &doc.version,
            "empty_selection",
            sel_byte_start,
            sel_byte_end,
            "",
            None,
        );
    }
    if !isByteBoundary(source, sel_byte_start as i64)
        || !isByteBoundary(source, sel_byte_end as i64)
    {
        return block_patch_refusal(
            source,
            &doc.version,
            "cut_codepoint",
            sel_byte_start,
            sel_byte_end,
            "",
            None,
        );
    }

    let selected = &source[sel_byte_start..sel_byte_end];
    if selected.contains('\n') || selected.contains('\r') {
        return block_patch_refusal(
            source,
            &doc.version,
            "syntax_boundary:newline",
            sel_byte_start,
            sel_byte_end,
            selected,
            None,
        );
    }
    if selected.contains("[[") || selected.contains("]]") {
        return block_patch_refusal(
            source,
            &doc.version,
            "syntax_boundary:wikilink",
            sel_byte_start,
            sel_byte_end,
            selected,
            None,
        );
    }

    if mark == "link" {
        if let Some(rest) = selected.strip_prefix('[') {
            if let Some(mid) = rest.find("](") {
                if selected.ends_with(')') {
                    let inner = &rest[..mid];
                    return commit_atomic_block_patch(
                        source,
                        format,
                        expected_version,
                        sel_byte_start,
                        sel_byte_end,
                        inner,
                    );
                }
            }
        }
        let href = link_href.unwrap_or("https://example.com").trim();
        let href = if href.is_empty() {
            "https://example.com"
        } else {
            href
        };
        if href.contains('\n')
            || href.contains('\r')
            || href.contains('(')
            || href.contains(')')
        {
            return block_patch_refusal(
                source,
                &doc.version,
                "syntax_boundary:link_href",
                sel_byte_start,
                sel_byte_end,
                href,
                None,
            );
        }
        if selected.contains('[') || selected.contains(']') {
            return block_patch_refusal(
                source,
                &doc.version,
                "syntax_boundary:bracket",
                sel_byte_start,
                sel_byte_end,
                selected,
                None,
            );
        }
        let wrapped = format!("[{selected}]({href})");
        return commit_atomic_block_patch(
            source,
            format,
            expected_version,
            sel_byte_start,
            sel_byte_end,
            &wrapped,
        );
    }

    let delim = match mark {
        "bold" => "**",
        "italic" => "*",
        "strike" => "~~",
        "code" => "`",
        "highlight" => "==",
        _ => {
            return block_patch_refusal(
                source,
                &doc.version,
                "invalid_mark",
                sel_byte_start,
                sel_byte_end,
                selected,
                None,
            );
        }
    };

    if mark == "code" && selected.contains('`') {
        if let Some(inner) = selected.strip_prefix('`').and_then(|s| s.strip_suffix('`')) {
            if !inner.is_empty() && !inner.contains('`') {
                return commit_atomic_block_patch(
                    source,
                    format,
                    expected_version,
                    sel_byte_start,
                    sel_byte_end,
                    inner,
                );
            }
        }
        return block_patch_refusal(
            source,
            &doc.version,
            "syntax_boundary:code",
            sel_byte_start,
            sel_byte_end,
            selected,
            None,
        );
    }

    let self_wrapped = selected.len() > delim.len() * 2
        && selected.starts_with(delim)
        && selected.ends_with(delim)
        && !(mark == "italic" && selected.starts_with("**") && selected.ends_with("**"));
    if self_wrapped {
        let inner = &selected[delim.len()..selected.len() - delim.len()];
        return commit_atomic_block_patch(
            source,
            format,
            expected_version,
            sel_byte_start,
            sel_byte_end,
            inner,
        );
    }

    let dlen = delim.len();
    if sel_byte_start >= span.byte_start + dlen
        && sel_byte_end + dlen <= span.byte_end
        && source.is_char_boundary(sel_byte_start - dlen)
        && source.is_char_boundary(sel_byte_end + dlen)
    {
        let before = &source[sel_byte_start - dlen..sel_byte_start];
        let after = &source[sel_byte_end..sel_byte_end + dlen];
        let double_star_guard = mark == "italic"
            && sel_byte_start >= span.byte_start + 2
            && sel_byte_end + 2 <= span.byte_end
            && source.is_char_boundary(sel_byte_start - 2)
            && source.is_char_boundary(sel_byte_end + 2)
            && &source[sel_byte_start - 2..sel_byte_start] == "**"
            && &source[sel_byte_end..sel_byte_end + 2] == "**";
        if before == delim && after == delim && !double_star_guard {
            return commit_atomic_block_patch(
                source,
                format,
                expected_version,
                sel_byte_start - dlen,
                sel_byte_end + dlen,
                selected,
            );
        }
    }

    let wrapped = format!("{delim}{selected}{delim}");
    commit_atomic_block_patch(
        source,
        format,
        expected_version,
        sel_byte_start,
        sel_byte_end,
        &wrapped,
    )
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

    const PLAN059_DOC_CRLF: &str = "\u{FEFF}---\r\ntitle: PLAN-059 原生校验\r\n---\r\n\r\n# 标题\r\n\r\n这里有重要文本与 [[欢迎]] 结束。\r\n\r\n- [ ] 待办一 [[双链]]\r\n- [x] 待办二\r\n\r\n> [!NOTE]\r\n> 提示正文\r\n\r\n<div class=\"raw\">受保护 HTML</div>\r\n\r\n$CustomExt(a=1)\r\n";

    #[test]
    fn plan059_toggle_task_item_patch_exact_one_byte_and_roundtrip() {
        for fmt in ["ad", "md"] {
            let (doc, _, items) = parse_lossless_blocks(PLAN059_DOC_CRLF, fmt);
            assert_eq!(items.len(), 2);
            assert!(!items[0].checked);
            assert!(items[1].checked);

            let r1 = toggle_task_item_patch(PLAN059_DOC_CRLF, fmt, &doc.version, &items[0].id);
            assert!(r1.ok, "{fmt}: {}", r1.reason);
            let p1 = r1.patch.as_ref().unwrap();
            assert_eq!(p1.end - p1.start, 1, "must mutate exactly 1 byte");
            assert_eq!(p1.text, "x");
            assert!(r1.text.contains("- [x] 待办一 [[双链]]\r\n"));
            assert!(r1.text.starts_with("\u{FEFF}---\r\ntitle: PLAN-059 原生校验\r\n---\r\n"));
            assert!(r1.text.ends_with("<div class=\"raw\">受保护 HTML</div>\r\n\r\n$CustomExt(a=1)\r\n"));

            let inv = r1.inverse.unwrap();
            let undone = applySourcePatches(&r1.text, &r1.version, vec![inv]);
            assert!(undone.ok);
            assert_eq!(undone.text, PLAN059_DOC_CRLF);
        }
    }

    #[test]
    fn plan059_move_block_patch_minimal_range_preserves_untouched_bytes() {
        let (doc, blocks, _) = parse_lossless_blocks(PLAN059_DOC_CRLF, "ad");
        let para = blocks.iter().find(|b| b.kind == "paragraph").unwrap();
        let tasks = blocks.iter().find(|b| b.kind == "task_list").unwrap();

        let mv = move_block_patch(
            PLAN059_DOC_CRLF,
            "ad",
            &doc.version,
            &tasks.id,
            &para.id,
            "before",
        );
        assert!(mv.ok, "{}", mv.reason);
        let p = mv.patch.as_ref().unwrap();
        assert_eq!(p.start as usize, para.byte_start);
        assert_eq!(p.end as usize, tasks.byte_end);
        assert!(mv.text.find("- [ ] 待办一").unwrap() < mv.text.find("这里有重要文本").unwrap());
        assert!(mv.text.starts_with("\u{FEFF}---\r\ntitle: PLAN-059 原生校验\r\n---\r\n\r\n# 标题\r\n\r\n"));
        assert!(mv.text.ends_with("<div class=\"raw\">受保护 HTML</div>\r\n\r\n$CustomExt(a=1)\r\n"));

        let undone = applySourcePatches(&mv.text, &mv.version, vec![mv.inverse.unwrap()]);
        assert!(undone.ok);
        assert_eq!(undone.text, PLAN059_DOC_CRLF);
    }

    #[test]
    fn plan059_delete_block_patch_clean_separator_and_protects_yaml_html() {
        let (doc, blocks, _) = parse_lossless_blocks(PLAN059_DOC_CRLF, "ad");
        let callout = blocks.iter().find(|b| b.kind == "callout").unwrap();
        let del = delete_block_patch(PLAN059_DOC_CRLF, "ad", &doc.version, &callout.id);
        assert!(del.ok, "{}", del.reason);
        assert!(!del.text.contains("> [!NOTE]"));
        assert!(del.text.starts_with("\u{FEFF}---\r\ntitle: PLAN-059 原生校验\r\n---\r\n"));
        assert!(del.text.ends_with("<div class=\"raw\">受保护 HTML</div>\r\n\r\n$CustomExt(a=1)\r\n"));

        let undone = applySourcePatches(&del.text, &del.version, vec![del.inverse.unwrap()]);
        assert!(undone.ok);
        assert_eq!(undone.text, PLAN059_DOC_CRLF);

        // Protected YAML & raw HTML must refuse deletion with zero mutation
        let yaml = blocks.iter().find(|b| b.is_yaml_frontmatter).unwrap();
        let html = blocks
            .iter()
            .find(|b| b.protected_kind.as_deref() == Some("raw_html"))
            .unwrap();
        for prot in [yaml, html] {
            let r = delete_block_patch(PLAN059_DOC_CRLF, "ad", &doc.version, &prot.id);
            assert!(!r.ok);
            assert!(r.reason.starts_with("protected_syntax:"));
            assert_eq!(r.text, PLAN059_DOC_CRLF);
        }
    }

    #[test]
    fn plan059_convert_block_type_patch_all_targets_and_utf8_safety() {
        let (doc, blocks, _) = parse_lossless_blocks(PLAN059_DOC_CRLF, "ad");
        let para = blocks.iter().find(|b| b.kind == "paragraph").unwrap();

        for (target, expected_prefix) in [
            ("h1", "# 这里有重要文本"),
            ("h2", "## 这里有重要文本"),
            ("h3", "### 这里有重要文本"),
            ("task", "- [ ] 这里有重要文本"),
            ("bullet", "- 这里有重要文本"),
            ("ordered", "1. 这里有重要文本"),
            ("quote", "> 这里有重要文本"),
            ("callout", "> [!NOTE]\r\n> 这里有重要文本"),
            ("code", "```text\r\n这里有重要文本"),
        ] {
            let r = convert_block_type_patch(PLAN059_DOC_CRLF, "ad", &doc.version, &para.id, target);
            assert!(r.ok, "convert -> {target}: {}", r.reason);
            let p = r.patch.as_ref().unwrap();
            assert_eq!(p.start as usize, para.byte_start);
            assert_eq!(p.end as usize, para.byte_end);
            assert!(p.text.starts_with(expected_prefix), "target {target}: {}", p.text);
            assert!(r.text.contains("[[欢迎]]"));

            let undone = applySourcePatches(&r.text, &r.version, vec![r.inverse.unwrap()]);
            assert!(undone.ok);
            assert_eq!(undone.text, PLAN059_DOC_CRLF);
        }
    }

    #[test]
    fn plan059_toggle_inline_mark_patch_wrap_unwrap_and_utf8_boundary_guards() {
        let sess = LosslessRichSession::new(PLAN059_DOC_CRLF, "ad");
        let ver = sess.version().to_string();
        let p_span = sess
            .spans()
            .iter()
            .find(|s| s.block_kind == "paragraph" && s.text.contains("重要文本"))
            .unwrap()
            .clone();
        let sel_start = p_span.byte_start + "这里有".len();
        let sel_end = sel_start + "重要文本".len();
        assert_eq!(&PLAN059_DOC_CRLF[sel_start..sel_end], "重要文本");

        // Bold wrap + smart unwrap
        let b1 = toggle_inline_mark_patch(
            PLAN059_DOC_CRLF,
            "ad",
            &ver,
            &p_span,
            sel_start,
            sel_end,
            "bold",
            None,
        );
        assert!(b1.ok, "{}", b1.reason);
        assert!(b1.text.contains("这里有**重要文本**与 [[欢迎]] 结束。"));

        let sess2 = LosslessRichSession::new(&b1.text, "ad");
        let p2 = sess2
            .spans()
            .iter()
            .find(|s| s.block_kind == "paragraph" && s.text.contains("**重要文本**"))
            .unwrap()
            .clone();
        let inner_start = p2.byte_start + "这里有**".len();
        let inner_end = inner_start + "重要文本".len();
        let b2 = toggle_inline_mark_patch(
            &b1.text,
            "ad",
            sess2.version(),
            &p2,
            inner_start,
            inner_end,
            "bold",
            None,
        );
        assert!(b2.ok, "{}", b2.reason);
        assert_eq!(b2.text, PLAN059_DOC_CRLF);

        // Link wrap
        let lk = toggle_inline_mark_patch(
            PLAN059_DOC_CRLF,
            "ad",
            &ver,
            &p_span,
            sel_start,
            sel_end,
            "link",
            Some("https://autojade.dev"),
        );
        assert!(lk.ok && lk.text.contains("[重要文本](https://autojade.dev)"));

        // Mid-UTF-8 CJK codepoint boundary rejected
        let cut = toggle_inline_mark_patch(
            PLAN059_DOC_CRLF,
            "ad",
            &ver,
            &p_span,
            sel_start + 1,
            sel_end,
            "bold",
            None,
        );
        assert!(!cut.ok);
        assert_eq!(cut.reason, "cut_codepoint");

        // Out-of-bounds rejected
        let oob = toggle_inline_mark_patch(
            PLAN059_DOC_CRLF,
            "ad",
            &ver,
            &p_span,
            p_span.byte_start.saturating_sub(1),
            sel_end,
            "bold",
            None,
        );
        assert!(!oob.ok);
        assert_eq!(oob.reason, "out_of_range");
    }

    #[test]
    fn plan059_rejects_stale_version_and_protected_blocks_with_zero_mutation() {
        let (doc, blocks, items) = parse_lossless_blocks(PLAN059_DOC_CRLF, "ad");
        let para = blocks.iter().find(|b| b.kind == "paragraph").unwrap();
        let tasks = blocks.iter().find(|b| b.kind == "task_list").unwrap();
        let html = blocks
            .iter()
            .find(|b| b.protected_kind.as_deref() == Some("raw_html"))
            .unwrap();
        let sess = LosslessRichSession::new(PLAN059_DOC_CRLF, "ad");
        let p_span = sess.spans().iter().find(|s| s.block_kind == "paragraph").unwrap();

        // Stale version across all 5 helpers
        assert_eq!(
            toggle_task_item_patch(PLAN059_DOC_CRLF, "ad", "stale:0:0", &items[0].id).reason,
            "stale_version"
        );
        assert_eq!(
            move_block_patch(PLAN059_DOC_CRLF, "ad", "stale:0:0", &tasks.id, &para.id, "before").reason,
            "stale_version"
        );
        assert_eq!(
            delete_block_patch(PLAN059_DOC_CRLF, "ad", "stale:0:0", &para.id).reason,
            "stale_version"
        );
        assert_eq!(
            convert_block_type_patch(PLAN059_DOC_CRLF, "ad", "stale:0:0", &para.id, "h2").reason,
            "stale_version"
        );
        assert_eq!(
            toggle_inline_mark_patch(
                PLAN059_DOC_CRLF,
                "ad",
                "stale:0:0",
                p_span,
                p_span.byte_start,
                p_span.byte_end,
                "bold",
                None
            )
            .reason,
            "stale_version"
        );

        // Protected raw HTML refuses move & convert
        let mv_prot = move_block_patch(PLAN059_DOC_CRLF, "ad", &doc.version, &html.id, &para.id, "before");
        assert!(!mv_prot.ok);
        assert_eq!(mv_prot.reason, "protected_syntax:raw_html");
        assert_eq!(mv_prot.text, PLAN059_DOC_CRLF);

        let cv_prot = convert_block_type_patch(PLAN059_DOC_CRLF, "ad", &doc.version, &html.id, "paragraph");
        assert!(!cv_prot.ok);
        assert_eq!(cv_prot.reason, "protected_syntax:raw_html");
        assert_eq!(cv_prot.text, PLAN059_DOC_CRLF);
    }
}
