//! Native Rust AutoUI package, theme, dependency, route, endpoint, and sidecar resolver.
//!
//! Direct Rust port of:
//! - `auto-ui/scripts/aace_ui_package.py`
//! - `auto-ui/scripts/aace_app_package.py`
//! - `auto-ui/scripts/aace_store_package.py`

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::aace_pipeline::frontend::canonicalize_store;
use crate::aace_pipeline::sha256_bytes_hex;

pub const THEME_MANIFEST: &str = "theme-package.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderToken {
    pub text: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lexeme {
    pub text: String,
    pub start: usize,
    pub end: usize,
    pub newline: bool,
}

/// Tokenize top-level headers while folding `{...}`, `(...)`, `[...]` bodies into one token.
pub fn headers_tokens(path_label: &str, data: &[u8]) -> Result<Vec<HeaderToken>, String> {
    let text = std::str::from_utf8(data)
        .map_err(|e| format!("{path_label}: invalid UTF-8: {e}"))?;
    let start_off = if data.starts_with(&[0xef, 0xbb, 0xbf]) {
        3
    } else {
        0
    };
    let slice = &text[start_off..];
    let re = Regex::new(
        r#"(?s)//[^\n]*|/\*.*?\*/|/\*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`|[a-zA-Z_]\w*|\S"#,
    )
    .unwrap();
    let mut result = Vec::new();
    let mut stack: Vec<(u8, usize)> = Vec::new();

    for m in re.find_iter(slice) {
        let s = m.as_str();
        let abs_start = start_off + m.start();
        let abs_end = start_off + m.end();
        if matches!(s, "\"" | "'" | "`" | "/*") {
            return Err(format!("{path_label}:{abs_start}: unterminated string or comment"));
        }
        if s.starts_with("//") || s.starts_with("/*") {
            continue;
        }
        match s {
            "{" | "(" | "[" => stack.push((s.as_bytes()[0], abs_start)),
            "}" | ")" | "]" => {
                let want = match s.as_bytes()[0] {
                    b'}' => b'{',
                    b')' => b'(',
                    _ => b'[',
                };
                let Some((head, pos)) = stack.pop() else {
                    return Err(format!("{path_label}:{abs_start}: unmatched {s:?}"));
                };
                if head != want {
                    return Err(format!("{path_label}:{abs_start}: unmatched {s:?}"));
                }
                if stack.is_empty() {
                    result.push(HeaderToken {
                        text: (head as char).to_string(),
                        start: pos,
                        end: abs_end,
                    });
                }
            }
            _ => {
                if stack.is_empty() {
                    result.push(HeaderToken {
                        text: s.to_owned(),
                        start: abs_start,
                        end: abs_end,
                    });
                }
            }
        }
    }
    if let Some((_, pos)) = stack.last() {
        return Err(format!("{path_label}:{pos}: unterminated block"));
    }
    result.push(HeaderToken {
        text: String::new(),
        start: data.len(),
        end: data.len(),
    });
    Ok(result)
}

/// Full Store lexer (matches `aace_store_package.py::lex`).
pub fn lex_store(data: &[u8]) -> Result<Vec<Lexeme>, String> {
    let source = std::str::from_utf8(data)
        .map_err(|e| format!("aace.pkg/invalid-utf8: {e}"))?;
    let re = Regex::new(
        r#"(?s)//[^\n]*|/\*.*?\*/|/\*|f?"(?:\\.|[^"\\])*"|`(?:\\.|[^`\\])*`|\$[A-Za-z0-9_]+|[A-Za-z_]\w*|0[xX][0-9a-fA-F]+|\d+\.\d+|\d+|->|=>|>=|<=|==|!=|\+=|-=|&&|\|\||\?\?|\.\.|\S"#,
    )
    .unwrap();
    let mut result = Vec::new();
    let mut pos = 0usize;
    for m in re.find_iter(source) {
        let word = m.as_str();
        if word == "\"" || word == "/*" {
            return Err(format!(
                "aace.pkg/unterminated string or comment at {}",
                m.start()
            ));
        }
        if word.starts_with("//") || word.starts_with("/*") {
            continue;
        }
        let gap = &source[pos..m.start()];
        result.push(Lexeme {
            text: word.to_owned(),
            start: m.start(),
            end: m.end(),
            newline: gap.contains('\n'),
        });
        pos = m.end();
    }
    Ok(result)
}

pub struct StoreReader {
    pub tokens: Vec<Lexeme>,
    pub at: usize,
}

impl StoreReader {
    pub fn new(tokens: Vec<Lexeme>) -> Self {
        Self { tokens, at: 0 }
    }

    pub fn peek(&self) -> &str {
        self.tokens
            .get(self.at)
            .map(|t| t.text.as_str())
            .unwrap_or("")
    }

    pub fn peek_at(&self, offset: usize) -> &str {
        self.tokens
            .get(self.at + offset)
            .map(|t| t.text.as_str())
            .unwrap_or("")
    }

    pub fn take(&mut self, word: Option<&str>) -> Result<String, String> {
        let val = self.peek().to_owned();
        if val.is_empty() || word.is_some_and(|w| w != val) {
            let where_s = self
                .tokens
                .get(self.at)
                .map(|t| t.start.to_string())
                .unwrap_or_else(|| "EOF".to_owned());
            return Err(format!(
                "aace.pkg/expected {:?}, found {:?} at byte {where_s}",
                word, val
            ));
        }
        self.at += 1;
        Ok(val)
    }

    pub fn accept(&mut self, word: &str) -> bool {
        if self.peek() == word {
            self.at += 1;
            true
        } else {
            false
        }
    }

    pub fn name(&mut self) -> Result<String, String> {
        let n = self.take(None)?;
        let ok = !n.is_empty()
            && (n.as_bytes()[0].is_ascii_alphabetic() || n.as_bytes()[0] == b'_')
            && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if !ok {
            return Err(format!("aace.pkg/expected-name: got {n:?}"));
        }
        Ok(n)
    }

    pub fn block(&mut self, opening: &str) -> Result<Vec<Lexeme>, String> {
        self.take(Some(opening))?;
        let start = self.at;
        let mut stack: Vec<String> = vec![opening.to_owned()];
        while !stack.is_empty() {
            let w = self.take(None)?;
            match w.as_str() {
                "}" => {
                    if stack.pop().as_deref() != Some("{") {
                        return Err("aace.pkg/mismatched }".to_owned());
                    }
                }
                "]" => {
                    if stack.pop().as_deref() != Some("[") {
                        return Err("aace.pkg/mismatched ]".to_owned());
                    }
                }
                ")" => {
                    if stack.pop().as_deref() != Some("(") {
                        return Err("aace.pkg/mismatched )".to_owned());
                    }
                }
                "{" | "[" | "(" => stack.push(w),
                _ => {}
            }
        }
        Ok(self.tokens[start..self.at - 1].to_vec())
    }

    pub fn typename(&mut self) -> Result<String, String> {
        if self.accept("[") {
            if !self.peek().is_empty() && self.peek().bytes().all(|b| b.is_ascii_digit()) {
                self.take(None)?;
            }
            self.take(Some("]"))?;
            return Ok(format!("[]{}", self.typename()?));
        }
        if self.accept("?") {
            return Ok(format!("?{}", self.typename()?));
        }
        if self.accept("~") {
            return Ok(format!("~{}", self.typename()?));
        }
        if self.accept("Stream") {
            self.take(Some("<"))?;
            let ty = self.typename()?;
            self.take(Some(">"))?;
            return Ok(format!("Stream<{ty}>"));
        }
        if self.accept("List") {
            if !self.accept("<") {
                return Ok("List".to_owned());
            }
            let ty = self.typename()?;
            self.take(Some(">"))?;
            return Ok(format!("[]{ty}"));
        }
        let n = self.name()?;
        if self.accept("<") {
            let mut parts = vec![self.typename()?];
            while self.accept(",") {
                parts.push(self.typename()?);
            }
            self.take(Some(">"))?;
            return Ok(format!("{n}<{}>", parts.join(",")));
        }
        Ok(n)
    }

    pub fn line(&mut self) -> Result<Vec<Lexeme>, String> {
        let start = self.at;
        while !self.peek().is_empty() && (self.at == start || !self.tokens[self.at].newline) {
            let p = self.peek().to_owned();
            if matches!(p.as_str(), "[" | "(" | "{") {
                self.block(&p)?;
            } else {
                self.take(None)?;
            }
        }
        Ok(self.tokens[start..self.at].to_vec())
    }
}

// ---------------------------------------------------------------------------
// `pac.at` / theme-package block parser (`aace_ui_package.py`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum BlockNode {
    Atom(String),
    Block(Vec<BlockNode>),
}

impl BlockNode {
    fn as_atom(&self) -> Option<&str> {
        match self {
            BlockNode::Atom(s) => Some(s.as_str()),
            BlockNode::Block(_) => None,
        }
    }

    fn as_block(&self) -> Option<&[BlockNode]> {
        match self {
            BlockNode::Block(b) => Some(b.as_slice()),
            BlockNode::Atom(_) => None,
        }
    }
}

fn parse_blocks(data: &[u8]) -> Result<Vec<BlockNode>, String> {
    let text = std::str::from_utf8(data)
        .map_err(|e| format!("aace.pkg/pac-utf8: {e}"))?;
    let trimmed = text.strip_prefix('\u{feff}').unwrap_or(text);
    let re = Regex::new(r#"(?s)"(?:\\.|[^"\\])*"|#[^\n]*|//[^\n]*|/\*.*?\*/|[\w.-]+|\S"#).unwrap();
    let mut stack: Vec<Vec<BlockNode>> = vec![Vec::new()];
    for m in re.find_iter(trimmed) {
        let tok = m.as_str();
        if tok.starts_with('#') || tok.starts_with("//") || tok.starts_with("/*") {
            continue;
        }
        if tok == "{" {
            stack.push(Vec::new());
        } else if tok == "}" {
            if stack.len() == 1 {
                return Err("aace.pkg/unmatched-package-brace".to_owned());
            }
            let finished = stack.pop().unwrap();
            stack.last_mut().unwrap().push(BlockNode::Block(finished));
        } else if tok == "\"" || tok == "/" {
            return Err(format!("aace.pkg/invalid-package-token: {tok}"));
        } else {
            stack.last_mut().unwrap().push(BlockNode::Atom(tok.to_owned()));
        }
    }
    if stack.len() != 1 {
        return Err("aace.pkg/missing-closing-brace".to_owned());
    }
    Ok(stack.pop().unwrap())
}

fn decode_quoted(node: &BlockNode) -> Result<String, String> {
    let Some(s) = node.as_atom() else {
        return Err("aace.pkg/expected-quoted-string".to_owned());
    };
    if !s.starts_with('"') {
        return Err(format!("aace.pkg/expected-quoted-string, got {s:?}"));
    }
    serde_json::from_str::<String>(s).map_err(|e| format!("aace.pkg/bad-string {s}: {e}"))
}

fn block_has_key(nodes: &[BlockNode], key: &str) -> bool {
    nodes.iter().any(|n| n.as_atom() == Some(key))
}

fn block_property<'a>(nodes: &'a [BlockNode], key: &str) -> Result<&'a BlockNode, String> {
    let mut found = Vec::new();
    for i in 0..nodes.len().saturating_sub(2) {
        if nodes[i].as_atom() == Some(key) && nodes[i + 1].as_atom() == Some(":") {
            found.push(&nodes[i + 2]);
        }
    }
    if found.len() != 1 {
        return Err(format!(
            "aace.pkg/expected one {key} property, got {}",
            found.len()
        ));
    }
    Ok(found[0])
}

fn resolve_dep_path(pac_dir: &Path, raw_rel: &str) -> Result<PathBuf, String> {
    let cand = pac_dir.join(raw_rel);
    if cand.exists() {
        return std::fs::canonicalize(&cand)
            .map_err(|e| format!("aace.pkg/canonicalize {}: {e}", cand.display()));
    }
    if let Some(tail) = raw_rel.strip_prefix("../") {
        let mut cur = std::fs::canonicalize(pac_dir).unwrap_or_else(|_| pac_dir.to_path_buf());
        for _ in 0..6 {
            let Some(p) = cur.parent() else { break };
            cur = p.to_path_buf();
            let alt = cur.join(tail);
            if alt.exists() {
                return std::fs::canonicalize(&alt)
                    .map_err(|e| format!("aace.pkg/canonicalize {}: {e}", alt.display()));
            }
        }
    }
    std::fs::canonicalize(&cand)
        .map_err(|e| format!("aace.pkg/missing-dep {}: {e}", cand.display()))
}

fn load_theme_package(dir: &Path) -> Result<Value, String> {
    let dir = std::fs::canonicalize(dir)
        .map_err(|e| format!("aace.theme/missing-dir {}: {e}", dir.display()))?;
    let read_local = |name: &str| -> Result<Vec<u8>, String> {
        let p = std::fs::canonicalize(dir.join(name))
            .map_err(|e| format!("aace.theme/missing {name}: {e}"))?;
        if p.parent() != Some(dir.as_path()) {
            return Err(format!("aace.theme/path-escape: {name}"));
        }
        std::fs::read(&p).map_err(|e| format!("aace.theme/read {name}: {e}"))
    };

    let manifest_bytes = read_local(THEME_MANIFEST)?;
    let doc: Value = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| format!("aace.theme/parse-manifest: {e}"))?;
    if doc.get("owner").and_then(|v| v.as_str()) != Some("auto-ui")
        || doc.get("package").and_then(|v| v.as_str()) != Some("themes")
        || doc.get("version").and_then(|v| v.as_str()) != Some("0.2.0")
        || doc.get("schema").and_then(|v| v.as_u64()) != Some(1)
        || doc.get("module").and_then(|v| v.as_str()) != Some("themes")
    {
        return Err("aace.theme/identity-mismatch".to_owned());
    }

    let mut hashes: BTreeMap<String, String> = BTreeMap::new();
    for entry in doc["files"]
        .as_array()
        .ok_or_else(|| "aace.theme/missing-files".to_owned())?
    {
        let p = entry["path"].as_str().ok_or("aace.theme/bad-file-path")?;
        let h = entry["sha256"].as_str().ok_or("aace.theme/bad-file-sha")?;
        if hashes.insert(p.to_owned(), h.to_owned()).is_some() {
            return Err(format!("aace.theme/duplicate-file: {p}"));
        }
    }
    if hashes.len() != 2 || !hashes.contains_key("pac.at") || !hashes.contains_key("themes.at") {
        return Err("aace.theme/invalid-file-list".to_owned());
    }
    let mut families: BTreeMap<String, (Vec<String>, String)> = BTreeMap::new();
    for entry in doc["families"]
        .as_array()
        .ok_or_else(|| "aace.theme/missing-families".to_owned())?
    {
        let name = entry["name"].as_str().ok_or("aace.theme/bad-family")?;
        let mut modes: Vec<String> = entry["modes"]
            .as_array()
            .ok_or("aace.theme/bad-modes")?
            .iter()
            .filter_map(|v| v.as_str().map(ToOwned::to_owned))
            .collect();
        modes.sort();
        let def = entry["default"].as_str().ok_or("aace.theme/bad-default")?;
        if modes != ["dark", "light"] || !modes.iter().any(|m| m == def) {
            return Err(format!("aace.theme/invalid-modes for {name}"));
        }
        families.insert(name.to_owned(), (modes, def.to_owned()));
    }

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (name, expected_sha) in &hashes {
        let bytes = read_local(name)?;
        if sha256_bytes_hex(&bytes) != *expected_sha {
            return Err(format!("aace.theme/sha-mismatch: {name}"));
        }
        files.insert(name.clone(), bytes);
    }

    let pac_blocks = parse_blocks(&files["pac.at"])?;
    if decode_quoted(block_property(&pac_blocks, "name")?)? != "themes"
        || decode_quoted(block_property(&pac_blocks, "version")?)? != "0.2.0"
    {
        return Err("aace.theme/pac-mismatch".to_owned());
    }

    // Content & identity digests (matching design_tokens/theme_package.rs & aace_ui_package.py)
    let mut content_hasher = Sha256::new();
    for (p, bytes) in &files {
        content_hasher.update(p.as_bytes());
        content_hasher.update([0u8]);
        content_hasher.update(bytes);
    }
    let content_digest = format!("{:x}", content_hasher.finalize());
    let mut material = "owner=auto-ui\x1fpackage=themes\x1fversion=0.2.0\x1fschema=1\x1fmodule=themes"
        .to_owned();
    for (name, (modes, def)) in &families {
        material.push_str(&format!(
            "\x1efamily={name}:modes={}|default={def}",
            modes.join(",")
        ));
    }
    let mut id_hasher = Sha256::new();
    id_hasher.update(material.as_bytes());
    id_hasher.update([0u8]);
    id_hasher.update(content_digest.as_bytes());
    let identity_digest = format!("{:x}", id_hasher.finalize());

    // Extract backgrounds per family/mode
    let decls = parse_blocks(&files["themes.at"])?;
    let re_hex = Regex::new(r"^#[a-fA-F0-9]{6}$").unwrap();
    let mut backgrounds = Map::new();
    for i in 0..decls.len() {
        if decls[i].as_atom() != Some("pub")
            || decls.get(i + 1).and_then(|n| n.as_atom()) != Some("theme")
        {
            continue;
        }
        if i + 4 >= decls.len() {
            return Err("aace.theme/incomplete-decl".to_owned());
        }
        let name = decls[i + 2].as_atom().ok_or("aace.theme/bad-name")?;
        if backgrounds.contains_key(name)
            || !families.contains_key(name)
            || decls[i + 3].as_atom() != Some("=")
        {
            return Err(format!("aace.theme/unexpected-decl: {name}"));
        }
        let mut start = i + 4;
        if decls[start].as_atom() == Some("extend") {
            start += 4;
        }
        let body = decls
            .get(start)
            .and_then(|n| n.as_block())
            .ok_or("aace.theme/missing-body")?;
        let modes_blk = block_property(body, "modes")?
            .as_block()
            .ok_or("aace.theme/missing-modes")?;
        let mut mode_map = Map::new();
        for mode in &families[name].0 {
            let mut node = block_property(modes_blk, mode)?;
            for k in ["tokens", "colors", "background"] {
                let blk = node.as_block().ok_or("aace.theme/missing-color-blk")?;
                node = block_property(blk, k)?;
            }
            let color = decode_quoted(node)?;
            if !re_hex.is_match(&color) {
                return Err(format!("aace.theme/bad-bg: {name}/{mode}"));
            }
            mode_map.insert(mode.clone(), Value::String(color));
        }
        backgrounds.insert(name.to_owned(), Value::Object(mode_map));
    }
    if backgrounds.len() != families.len() {
        return Err("aace.theme/decl-manifest-mismatch".to_owned());
    }

    Ok(json!({
        "owner": "auto-ui",
        "package": "themes",
        "version": "0.2.0",
        "schema": 1,
        "module": "themes",
        "path": dir.join("themes.at").display().to_string(),
        "sha256": hashes["themes.at"],
        "manifest_sha256": sha256_bytes_hex(&manifest_bytes),
        "content_digest": content_digest,
        "identity_digest": identity_digest,
        "backgrounds": backgrounds,
    }))
}

fn theme_dependency_dir(pac: &Path, data: &[u8]) -> Result<Option<PathBuf>, String> {
    let blocks = parse_blocks(data)?;
    let mut matches = Vec::new();
    for i in 0..blocks.len() {
        if blocks[i].as_atom() != Some("dep") {
            continue;
        }
        if i + 2 >= blocks.len() {
            return Err(format!("aace.theme/invalid-dep in {}", pac.display()));
        }
        let alias = blocks[i + 1].as_atom().unwrap_or("");
        let Some(blk) = blocks[i + 2].as_block() else {
            return Err(format!("aace.theme/invalid-dep-block in {}", pac.display()));
        };
        if !block_has_key(blk, "path") && !matches!(alias, "themes" | "\"themes\"") {
            continue;
        }
        let raw = decode_quoted(block_property(blk, "path")?)?;
        if raw.trim().is_empty() {
            return Err(format!("aace.theme/empty-dep-path in {}", pac.display()));
        }
        let dir = pac
            .parent()
            .unwrap_or(Path::new("."))
            .join(&raw);
        let dir = std::fs::canonicalize(&dir).unwrap_or(dir);
        if matches!(alias, "themes" | "\"themes\"") || dir.join(THEME_MANIFEST).is_file() {
            matches.push(dir);
        }
    }
    if matches.len() > 1 {
        return Err(format!("aace.theme/ambiguous-deps in {}", pac.display()));
    }
    Ok(matches.into_iter().next())
}

fn parse_window_settings(data: Option<&[u8]>) -> Result<Value, String> {
    let mut settings = Map::new();
    let Some(bytes) = data else {
        return Ok(Value::Object(settings));
    };
    let tokens = parse_blocks(bytes)?;
    let re_win = Regex::new(r"^(?:fit|[0-9]+[xX][0-9]+)$").unwrap();
    for key in ["title", "window"] {
        if block_has_key(&tokens, key) {
            let val = decode_quoted(block_property(&tokens, key)?)?;
            if key == "title" && val.chars().any(|c| (c as u32) < 32) {
                return Err("aace.theme/invalid-window-title".to_owned());
            }
            if key == "window" && !re_win.is_match(&val) {
                return Err(format!("aace.theme/unsupported-window-size: {val}"));
            }
            settings.insert(key.to_owned(), Value::String(val));
        }
    }
    Ok(Value::Object(settings))
}

pub fn resolve_theme_imports(
    ui_root: &Path,
    pac: Option<&Path>,
    data: Option<&[u8]>,
    imports: &[String],
) -> Result<Value, String> {
    let official_dir = std::fs::canonicalize(ui_root.join("packages/themes"))
        .map_err(|e| format!("aace.theme/missing-official: {e}"))?;
    let dir = match (pac, data) {
        (Some(p), Some(d)) => theme_dependency_dir(p, d)?,
        _ => None,
    };
    if !imports.is_empty() && dir.is_none() {
        return Err("aace.theme/missing-pac-dep: use themes.themes requires a pac.at theme dependency".to_owned());
    }
    let mut pkg = if let Some(ref d) = dir {
        load_theme_package(d)?
    } else {
        load_theme_package(&official_dir)?
    };
    if let Some(ref d) = dir {
        if *d != official_dir {
            let off = load_theme_package(&official_dir)?;
            if pkg["identity_digest"] != off["identity_digest"] {
                return Err("aace.theme/differs-from-official".to_owned());
            }
        }
    }
    let bgs = pkg["backgrounds"].as_object().unwrap();
    let missing: Vec<&String> = imports.iter().filter(|n| !bgs.contains_key(*n)).collect();
    if !missing.is_empty() {
        return Err(format!("aace.theme/unknown-imports: {missing:?}"));
    }
    let obj = pkg.as_object_mut().unwrap();
    obj.insert("desktop".to_owned(), parse_window_settings(data)?);
    obj.insert("imports".to_owned(), json!(imports));
    obj.insert(
        "pac".to_owned(),
        pac.map(|p| Value::String(p.display().to_string()))
            .unwrap_or(Value::Null),
    );
    obj.insert(
        "pac_sha256".to_owned(),
        data.map(|d| Value::String(sha256_bytes_hex(d)))
            .unwrap_or(Value::Null),
    );
    Ok(pkg)
}

// ---------------------------------------------------------------------------
// Non-Store package resolver (`aace_app_package.py`)
// ---------------------------------------------------------------------------

fn is_ident(s: &str) -> bool {
    !s.is_empty()
        && (s.as_bytes()[0].is_ascii_alphabetic() || s.as_bytes()[0] == b'_')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn parse_app_module_info(path: &Path) -> Result<Value, String> {
    let data = std::fs::read(path)
        .map_err(|e| format!("aace.pkg/read {}: {e}", path.display()))?;
    let label = path.display().to_string();
    let tokens = headers_tokens(&label, &data)?;
    let mut imports: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut declarations: Vec<Value> = Vec::new();
    let mut names: HashSet<String> = HashSet::new();
    let mut ranges: Vec<Value> = Vec::new();
    let mut i = 0usize;

    let take = |i: &mut usize, kind: &str| -> Result<&HeaderToken, String> {
        let tok = &tokens[*i];
        let ok = if kind == "identifier" {
            is_ident(&tok.text)
        } else {
            tok.text == kind
        };
        if !ok {
            return Err(format!(
                "{label}:{}: expected {kind}, got {:?}",
                tok.start, tok.text
            ));
        }
        *i += 1;
        Ok(tok)
    };

    while !tokens[i].text.is_empty() {
        let start = tokens[i].start;
        if tokens[i].text == "use" {
            take(&mut i, "use")?;
            let mut target = take(&mut i, "identifier")?.text.clone();
            if tokens[i].text == "." {
                take(&mut i, ".")?;
                target.push('.');
                target.push_str(&take(&mut i, "identifier")?.text);
            }
            let mut symbols = Vec::new();
            if tokens[i].text == ":" {
                take(&mut i, ":")?;
                let first = take(&mut i, "identifier")?.text.clone();
                if !names.insert(first.clone()) {
                    return Err(format!("{label}:{start}: conflicting import {first}"));
                }
                symbols.push(first);
                while tokens[i].text == "," {
                    take(&mut i, ",")?;
                    let nxt = take(&mut i, "identifier")?.text.clone();
                    if !names.insert(nxt.clone()) {
                        return Err(format!("{label}:{start}: conflicting import {nxt}"));
                    }
                    symbols.push(nxt);
                }
            } else if target.contains('.') {
                return Err(format!("{label}:{start}: expected named dependency import"));
            }
            imports.entry(target.clone()).or_default().extend(symbols);
            ranges.push(json!({"module": target, "start": start, "end": tokens[i - 1].end}));
        } else {
            let public = tokens[i].text == "pub";
            if public {
                take(&mut i, "pub")?;
            }
            let kind = take(&mut i, "identifier")?.text.clone();
            if !matches!(
                kind.as_str(),
                "fn" | "widget" | "node" | "style" | "type" | "enum"
            ) {
                return Err(format!("{label}:{start}: unsupported declaration {kind}"));
            }
            let symbol = take(&mut i, "identifier")?.text.clone();
            if !names.insert(symbol.clone()) {
                return Err(format!("{label}:{start}: conflicting declaration {symbol}"));
            }
            if kind == "fn" || tokens[i].text == "(" {
                take(&mut i, "(")?;
            }
            if kind == "fn" && tokens[i].text != "{" {
                if tokens[i].text == "?" {
                    take(&mut i, "?")?;
                }
                while tokens[i].text == "[" {
                    let shape = take(&mut i, "[")?;
                    if std::str::from_utf8(&data[shape.start..shape.end])
                        .unwrap_or("")
                        .trim()
                        != "[]"
                    {
                        return Err(format!("{label}:{}: expected [] return type", shape.start));
                    }
                }
                take(&mut i, "identifier")?;
            }
            let (body_start, body_end) = if kind == "style" {
                take(&mut i, "=")?;
                if tokens[i].text.starts_with('"') {
                    let b = &tokens[i];
                    i += 1;
                    (b.start, b.end)
                } else {
                    let b = take(&mut i, "identifier")?;
                    let mut bend = b.end;
                    if tokens[i].text == "(" {
                        let tail = take(&mut i, "(")?;
                        bend = tail.end;
                    }
                    (b.start, bend)
                }
            } else {
                let b = take(&mut i, "{")?;
                (b.start, b.end)
            };
            let sig = std::str::from_utf8(&data[start..body_start])
                .unwrap_or("")
                .trim_end()
                .to_owned();
            declarations.push(json!({
                "kind": kind,
                "name": symbol,
                "public": public,
                "start": start,
                "body_start": body_start,
                "end": body_end,
                "signature": sig,
            }));
        }
        if tokens[i].text == ";" {
            take(&mut i, ";")?;
        }
    }
    let exports: Vec<String> = declarations
        .iter()
        .filter(|d| d["public"].as_bool() == Some(true))
        .filter_map(|d| d["name"].as_str().map(ToOwned::to_owned))
        .collect();
    Ok(json!({
        "path": path.display().to_string(),
        "sha256": sha256_bytes_hex(&data),
        "bytes": data.len(),
        "imports": imports,
        "import_ranges": ranges,
        "declarations": declarations,
        "exports": exports,
    }))
}

fn scan_front_modules(front: &Path) -> Result<BTreeMap<String, Value>, String> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(front)
        .map_err(|e| format!("aace.pkg/readdir {}: {e}", front.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("at"))
        .collect();
    entries.sort();
    let re_key = Regex::new(r"^[A-Za-z_][\w-]*$").unwrap();
    let mut result = BTreeMap::new();
    let mut seen = HashSet::new();
    for p in entries {
        let key = p
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("aace.pkg/bad-stem {}", p.display()))?
            .to_owned();
        if !re_key.is_match(&key) || !seen.insert(key.to_ascii_lowercase()) {
            return Err(format!("aace.pkg/invalid-or-conflicting-module: {key}"));
        }
        result.insert(key, parse_app_module_info(&p)?);
    }
    Ok(result)
}

fn parse_app_dependencies(pac: &Path, tokens: &[BlockNode]) -> Result<Map<String, Value>, String> {
    let mut deps = Map::new();
    let re_alias = Regex::new(r"^[A-Za-z_][\w-]*$").unwrap();
    for i in 0..tokens.len() {
        if tokens[i].as_atom() != Some("dep") {
            continue;
        }
        if i + 2 >= tokens.len() {
            return Err(format!("aace.pkg/invalid-dep in {}", pac.display()));
        }
        let Some(raw_alias) = tokens[i + 1].as_atom() else {
            return Err(format!("aace.pkg/invalid-alias in {}", pac.display()));
        };
        let Some(body) = tokens[i + 2].as_block() else {
            return Err(format!("aace.pkg/invalid-dep-body in {}", pac.display()));
        };
        let alias = if raw_alias.starts_with('"') {
            serde_json::from_str::<String>(raw_alias).map_err(|e| e.to_string())?
        } else {
            raw_alias.to_owned()
        };
        if !re_alias.is_match(&alias) || deps.contains_key(&alias) {
            return Err(format!("aace.pkg/invalid-or-dup-dep: {alias}"));
        }
        let raw_path = decode_quoted(block_property(body, "path")?)?;
        if raw_path.trim().is_empty() {
            return Err(format!("aace.pkg/empty-dep-path: {alias}"));
        }
        let root = resolve_dep_path(pac.parent().unwrap_or(Path::new(".")), &raw_path)?;
        let dep_pac = root.join("pac.at");
        let data = std::fs::read(&dep_pac)
            .map_err(|e| format!("aace.pkg/read {}: {e}", dep_pac.display()))?;
        let doc = parse_blocks(&data)?;
        let mut dep = Map::new();
        dep.insert("root".to_owned(), json!(root.display().to_string()));
        dep.insert("pac".to_owned(), json!(dep_pac.display().to_string()));
        dep.insert("pac_sha256".to_owned(), json!(sha256_bytes_hex(&data)));
        dep.insert(
            "name".to_owned(),
            json!(decode_quoted(block_property(&doc, "name")?)?),
        );
        dep.insert(
            "version".to_owned(),
            json!(decode_quoted(block_property(&doc, "version")?)?),
        );
        if !root.join(THEME_MANIFEST).is_file() {
            let mods = scan_front_modules(&root.join("src/front"))?;
            if mods.is_empty() {
                return Err(format!("aace.pkg/missing-front-modules for {alias}"));
            }
            dep.insert("modules".to_owned(), json!(mods));
        }
        deps.insert(alias, Value::Object(dep));
    }
    Ok(deps)
}

// ---------------------------------------------------------------------------
// Store package detection & resolution (`aace_store_package.py`)
// ---------------------------------------------------------------------------

pub fn decode_store_string(token: &str) -> Result<String, String> {
    let mut s = token.to_owned();
    if s.contains(r"\u{") {
        let re = Regex::new(r"\\u\{([0-9a-fA-F]+)\}").unwrap();
        s = re
            .replace_all(&s, |caps: &regex::Captures| {
                let code = u32::from_str_radix(&caps[1], 16).unwrap_or(0xFFFD);
                let ch = char::from_u32(code).unwrap_or('\u{FFFD}');
                let encoded = serde_json::to_string(&ch.to_string()).unwrap_or_default();
                encoded[1..encoded.len() - 1].to_owned()
            })
            .into_owned();
    }
    // Python uses json.loads(token, strict=False) which allows unescaped control chars inside strings.
    // Escape raw control bytes (0x00..0x1F) if any appear inside the string literal.
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        if inner.bytes().any(|b| b < 0x20) {
            let mut fixed = String::with_capacity(s.len() + 8);
            fixed.push('"');
            for ch in inner.chars() {
                match ch {
                    '\n' => fixed.push_str("\\n"),
                    '\r' => fixed.push_str("\\r"),
                    '\t' => fixed.push_str("\\t"),
                    c if (c as u32) < 0x20 => fixed.push_str(&format!("\\u{:04x}", c as u32)),
                    c => fixed.push(c),
                }
            }
            fixed.push('"');
            s = fixed;
        }
    }
    serde_json::from_str(&s).map_err(|e| format!("aace.pkg/decode-string {token:?}: {e}"))
}

#[derive(Debug, Clone)]
pub struct StoreDecl {
    pub name: String,
    pub kind: String,
    pub public: bool,
    pub start: usize,
    pub end: usize,
    pub result: Option<String>,
    pub is_extern: bool,
    pub args: Vec<Lexeme>,
    pub body: Vec<Lexeme>,
}

/// Parse all top-level declarations in a Store `.at` file (exact port of `aace_store_package.py::declarations`).
pub fn store_declarations(data: &[u8]) -> Result<Vec<StoreDecl>, String> {
    let mut r = StoreReader::new(lex_store(data)?);
    let mut out = Vec::new();
    while !r.peek().is_empty() {
        let start = r.tokens[r.at].start;
        if r.accept("#") {
            r.block("[")?;
        }
        let public = r.accept("pub");
        let kind = r.take(None)?;
        if kind == "view" {
            r.take(Some("fn"))?;
        }
        if kind == "use" && r.accept(".") {
            let target_env = r.name()?;
            if target_env != "web" {
                return Err(format!("aace.store/unsupported use.{target_env}"));
            }
            let is_comp = r.accept("component");
            let name = r.name()?;
            r.take(Some("from"))?;
            r.take(None)?;
            r.accept(";");
            let end = r.tokens[r.at - 1].end;
            out.push(StoreDecl {
                name,
                kind: if is_comp { "use_web" } else { "use_web_fn" }.to_owned(),
                public,
                start,
                end,
                result: None,
                is_extern: false,
                args: Vec::new(),
                body: Vec::new(),
            });
            continue;
        }
        if kind == "design" && r.peek() == "{" {
            let body = r.block("{")?;
            let end = r.tokens[r.at - 1].end;
            out.push(StoreDecl {
                name: "design".to_owned(),
                kind: "design".to_owned(),
                public,
                start,
                end,
                result: None,
                is_extern: false,
                args: Vec::new(),
                body,
            });
            continue;
        }
        let mut name = r.name()?;
        let mut payload = Vec::new();
        let mut result = None;
        let mut body = Vec::new();
        let mut is_extern = false;
        if kind == "use" {
            while r.accept(".") {
                name.push('.');
                name.push_str(&r.name()?);
            }
            if r.accept(":") {
                loop {
                    let _ = r.name()?;
                    if !r.accept(",") {
                        break;
                    }
                }
            }
        } else if matches!(
            kind.as_str(),
            "widget" | "store" | "fn" | "type" | "view" | "tag"
        ) {
            if r.peek() == "(" {
                payload = r.block("(")?;
            }
            if kind == "fn" && !matches!(r.peek(), "{" | ";") {
                result = Some(r.typename()?);
            }
            if kind == "type" {
                r.accept("=");
            }
            if kind == "fn" && r.peek() == ";" {
                is_extern = true;
            } else {
                body = r.block("{")?;
            }
        } else if matches!(kind.as_str(), "var" | "style") {
            if kind == "var" {
                result = Some(r.typename()?);
            } else if r.peek() == "(" {
                payload = r.block("(")?;
            }
            r.take(Some("="))?;
            body = r.line()?;
        } else {
            return Err(format!(
                "aace.store/unsupported Store package item {kind:?} at byte {start}"
            ));
        }
        r.accept(";");
        let end = r.tokens[r.at - 1].end;
        out.push(StoreDecl {
            name,
            kind,
            public,
            start,
            end,
            result,
            is_extern,
            args: payload,
            body,
        });
    }
    Ok(out)
}

pub fn is_store_project(root: &Path) -> Result<bool, String> {
    if root.join("src/back").is_dir() {
        return Ok(true);
    }
    let front = root.join("src/front");
    if front.is_dir() {
        let re_store = Regex::new(r"(?m)^\s*(?:pub\s+)?store\s+[A-Za-z_]\w*\s*\{").unwrap();
        let re_var_empty = Regex::new(r"(?m)^\s*var\s+[A-Za-z_]\w*\s*=\s*\[\s*\]").unwrap();
        let re_var_list =
            Regex::new(r"(?m)^\s*var\s+[A-Za-z_]\w*\s+List\s*(?:<\s*[A-Z]|=|\r?\n|$)").unwrap();
        if let Ok(rd) = std::fs::read_dir(&front) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|s| s.to_str()) == Some("at") {
                    if let Ok(text) = std::fs::read_to_string(&p) {
                        if re_store.is_match(&text)
                            || re_var_empty.is_match(&text)
                            || re_var_list.is_match(&text)
                        {
                            return Ok(true);
                        }
                    }
                }
            }
        }
    }
    let pac = root.join("pac.at");
    if !pac.is_file() {
        return Ok(false);
    }
    let doc = parse_blocks(&std::fs::read(&pac).map_err(|e| e.to_string())?)?;
    for i in 0..doc.len() {
        if doc[i].as_atom() == Some("dep") && i + 2 < doc.len() {
            if let Some(blk) = doc[i + 2].as_block() {
                if let Ok(prop) = block_property(blk, "path") {
                    if let Ok(raw) = decode_quoted(prop) {
                        if let Ok(dep_path) = resolve_dep_path(root, &raw) {
                            if dep_path.join("package.at").is_file() {
                                return Ok(true);
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(false)
}

fn parse_store_routes(tokens: Vec<Lexeme>) -> Result<BTreeMap<String, String>, String> {
    let mut r = StoreReader::new(tokens);
    let mut routes: BTreeMap<String, String> = BTreeMap::new();
    let mut shapes: HashSet<Vec<String>> = HashSet::new();
    let re_seg = Regex::new(r"^:?[A-Za-z_0-9-]+$").unwrap();
    while !r.peek().is_empty() {
        if matches!(r.peek(), "(" | "{" | "[") {
            let open = r.peek().to_owned();
            r.block(&open)?;
            continue;
        }
        if !r.accept("routes") {
            r.take(None)?;
            continue;
        }
        if !routes.is_empty() {
            return Err("aace.store/duplicate-routes".to_owned());
        }
        let mut rules = StoreReader::new(r.block("{")?);
        while !rules.peek().is_empty() {
            let raw_path = rules.take(None)?;
            let path: String = serde_json::from_str(&raw_path)
                .map_err(|e| format!("aace.store/bad-route-str: {e}"))?;
            if !path.starts_with('/') {
                return Err(format!("aace.store/expected-abs-route: {path}"));
            }
            let segments: Vec<&str> = if path == "/" {
                Vec::new()
            } else {
                path[1..].split('/').collect()
            };
            let mut params = HashSet::new();
            let mut shape = Vec::new();
            for s in &segments {
                if !re_seg.is_match(s) {
                    return Err(format!("aace.store/invalid-route: {path}"));
                }
                if let Some(p) = s.strip_prefix(':') {
                    if !params.insert(p) {
                        return Err(format!("aace.store/dup-route-param: {path}"));
                    }
                    shape.push(":".to_owned());
                } else {
                    shape.push((*s).to_owned());
                }
            }
            if !shapes.insert(shape) {
                return Err(format!("aace.store/duplicate-route-shape: {path}"));
            }
            rules.take(Some("->"))?;
            rules.take(Some("use"))?;
            let page_name = rules.name()?;
            routes.insert(path, format!("pages.{page_name}"));
            rules.accept(",");
        }
        if !routes.contains_key("/") {
            return Err("aace.store/missing-home-route".to_owned());
        }
    }
    Ok(routes)
}

fn parse_store_module_info(path: &Path, back: bool) -> Result<Value, String> {
    let data = std::fs::read(path)
        .map_err(|e| format!("aace.store/read {}: {e}", path.display()))?;
    let mut r = StoreReader::new(lex_store(&data)?);
    let mut imports: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut defs: Vec<Value> = Vec::new();
    let mut exports: Vec<String> = Vec::new();
    let mut routes: BTreeMap<String, String> = BTreeMap::new();

    while !r.peek().is_empty() {
        let start = r.tokens[r.at].start;
        if r.accept("#") {
            r.block("[")?;
        }
        let public = r.accept("pub");
        let kind = r.take(None)?;
        if kind == "view" {
            r.take(Some("fn"))?;
        }
        if kind == "use" && r.accept(".") {
            let env = r.name()?;
            if env != "web" {
                return Err(format!("aace.store/unsupported use.{env}"));
            }
            let is_comp = r.accept("component");
            let name = r.name()?;
            r.take(Some("from"))?;
            r.take(None)?;
            r.accept(";");
            let end = r.tokens[r.at - 1].end;
            defs.push(json!({
                "name": name,
                "kind": if is_comp { "use_web" } else { "use_web_fn" },
                "public": public,
                "start": start,
                "end": end,
                "result": Value::Null,
            }));
            continue;
        }
        if kind == "design" && r.peek() == "{" {
            r.block("{")?;
            continue;
        }
        let mut name = r.name()?;
        let mut use_args: Vec<String> = Vec::new();
        let mut result: Option<String> = None;
        let mut body: Vec<Lexeme> = Vec::new();
        let mut is_extern = false;

        if kind == "use" {
            while r.accept(".") {
                name.push('.');
                name.push_str(&r.name()?);
            }
            if r.accept(":") {
                loop {
                    use_args.push(r.name()?);
                    if !r.accept(",") {
                        break;
                    }
                }
            }
        } else if matches!(
            kind.as_str(),
            "widget" | "store" | "fn" | "type" | "view" | "tag"
        ) {
            if r.peek() == "(" {
                r.block("(")?;
            }
            if kind == "fn" && !matches!(r.peek(), "{" | ";") {
                result = Some(r.typename()?);
            }
            if kind == "type" {
                r.accept("=");
            }
            if kind == "fn" && r.peek() == ";" {
                is_extern = true;
            } else {
                body = r.block("{")?;
            }
        } else if matches!(kind.as_str(), "var" | "style") {
            if kind == "var" {
                result = Some(r.typename()?);
            } else if r.peek() == "(" {
                r.block("(")?;
            }
            r.take(Some("="))?;
            r.line()?;
        } else {
            return Err(format!(
                "aace.store/unsupported-item {kind:?} at byte {start} in {}",
                path.display()
            ));
        }
        r.accept(";");
        let end = r.tokens[r.at - 1].end;

        if kind == "use" {
            let target = if name.starts_with("auto.") || name.starts_with("std.") {
                name
            } else if back {
                format!("back.{name}")
            } else {
                name
            };
            let entry = imports.entry(target).or_default();
            for a in use_args {
                if !entry.contains(&a) {
                    entry.push(a);
                }
            }
        } else {
            if defs.iter().any(|d| d["name"].as_str() == Some(name.as_str())) {
                return Err(format!("aace.store/duplicate {name} in {}", path.display()));
            }
            if kind == "widget" {
                let mapping = parse_store_routes(body)?;
                if !mapping.is_empty() && !routes.is_empty() {
                    return Err("aace.store/multiple-route-widgets".to_owned());
                }
                routes.extend(mapping);
            }
            let mut item = json!({
                "name": name,
                "kind": kind,
                "public": public,
                "start": start,
                "end": end,
                "result": result,
            });
            if kind == "fn" && is_extern {
                item.as_object_mut()
                    .unwrap()
                    .insert("extern".to_owned(), Value::Bool(true));
            }
            defs.push(item);
            if public || matches!(kind.as_str(), "widget" | "store" | "type") {
                exports.push(name);
            }
        }
    }

    Ok(json!({
        "path": path.display().to_string(),
        "sha256": sha256_bytes_hex(&data),
        "bytes": data.len(),
        "imports": imports,
        "declarations": defs,
        "exports": exports,
        "routes": routes,
    }))
}

fn collect_rglob_at(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                collect_rglob_at(root, &p, out);
            } else if p.extension().and_then(|s| s.to_str()) == Some("at") {
                out.push(p);
            }
        }
    }
}

fn resolve_store_deps(pac: &Path, doc: &[BlockNode]) -> Result<Map<String, Value>, String> {
    let mut deps = Map::new();
    for i in 0..doc.len() {
        if doc[i].as_atom() != Some("dep") {
            continue;
        }
        if i + 2 >= doc.len() {
            return Err(format!("aace.store/invalid-dep in {}", pac.display()));
        }
        let name = doc[i + 1].as_atom().ok_or("aace.store/bad-dep-name")?;
        if deps.contains_key(name) {
            return Err(format!("aace.store/duplicate-dep: {name}"));
        }
        let blk = doc[i + 2].as_block().ok_or("aace.store/bad-dep-blk")?;
        let raw_path = decode_quoted(block_property(blk, "path")?)?;
        let path = resolve_dep_path(pac.parent().unwrap_or(Path::new(".")), &raw_path)?;
        if path.join(THEME_MANIFEST).is_file() || path.join("src/front").is_dir() {
            let sub = parse_app_dependencies(pac, &doc[i..i + 3])?;
            deps.extend(sub);
            continue;
        }
        let dep_pac = path.join("pac.at");
        if path.join("package.at").is_file() {
            let dep_bytes = std::fs::read(&dep_pac).map_err(|e| e.to_string())?;
            let desc = parse_blocks(&dep_bytes)?;
            let declared = decode_quoted(block_property(&desc, "name")?)?;
            if name.replace('_', "-") != declared.replace('_', "-") {
                return Err(format!("aace.store/pkg-alias-mismatch: {name}"));
            }
            let mut mods = Map::new();
            let mut files: Vec<PathBuf> = std::fs::read_dir(&path)
                .map_err(|e| e.to_string())?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.extension().and_then(|s| s.to_str()) == Some("at")
                        && *p != dep_pac
                        && p.file_name().and_then(|s| s.to_str()) != Some("package.at")
                })
                .collect();
            files.sort();
            for f in files {
                let stem = f.file_stem().and_then(|s| s.to_str()).unwrap().to_owned();
                let b = std::fs::read(&f).map_err(|e| e.to_string())?;
                mods.insert(
                    stem,
                    json!({"path": f.display().to_string(), "sha256": sha256_bytes_hex(&b)}),
                );
            }
            if mods.is_empty() {
                return Err(format!("aace.store/empty-widget-pkg: {name}"));
            }
            deps.insert(
                name.to_owned(),
                json!({
                    "root": path.display().to_string(),
                    "pac": dep_pac.display().to_string(),
                    "pac_sha256": sha256_bytes_hex(&dep_bytes),
                    "name": name,
                    "version": decode_quoted(block_property(&desc, "version")?)?,
                    "modules": mods,
                }),
            );
        } else if dep_pac.is_file() {
            let dep_bytes = std::fs::read(&dep_pac).map_err(|e| e.to_string())?;
            let desc = parse_blocks(&dep_bytes)?;
            let mut files = Vec::new();
            collect_rglob_at(&path, &path, &mut files);
            files.sort();
            let mut mods = Map::new();
            for f in files {
                if f == dep_pac || f.file_name().and_then(|s| s.to_str()) == Some("package.at") {
                    continue;
                }
                let rel = f.strip_prefix(&path).unwrap().with_extension("");
                let mkey = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join(".");
                let b = std::fs::read(&f).map_err(|e| e.to_string())?;
                mods.insert(
                    mkey,
                    json!({"path": f.display().to_string(), "sha256": sha256_bytes_hex(&b)}),
                );
            }
            if mods.is_empty() {
                return Err(format!("aace.store/empty-lib-pkg: {name}"));
            }
            deps.insert(
                name.to_owned(),
                json!({
                    "root": path.display().to_string(),
                    "pac": dep_pac.display().to_string(),
                    "pac_sha256": sha256_bytes_hex(&dep_bytes),
                    "name": name,
                    "version": decode_quoted(block_property(&desc, "version")?)?,
                    "modules": mods,
                }),
            );
        } else {
            return Err(format!("aace.store/unresolved-dep: {name}"));
        }
    }
    Ok(deps)
}

fn resolve_store_package(ui_root: &Path, root: &Path, entry: &Path) -> Result<Value, String> {
    let pac = root.join("pac.at");
    let raw = std::fs::read(&pac).map_err(|e| format!("aace.store/read pac: {e}"))?;
    let doc = parse_blocks(&raw)?;
    let mut deps = resolve_store_deps(&pac, &doc)?;
    let mut modules: BTreeMap<String, Value> = BTreeMap::new();
    let re_word = Regex::new(r"^\w+$").unwrap();

    for side in ["front", "back"] {
        let side_dir = root.join("src").join(side);
        if !side_dir.is_dir() {
            continue;
        }
        let mut files: Vec<PathBuf> = std::fs::read_dir(&side_dir)
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("at"))
            .collect();
        files.sort();
        for path in files {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap();
            if !re_word.is_match(stem) {
                return Err(format!("aace.store/invalid-module: {}", path.display()));
            }
            let key = if side == "back" {
                format!("back.{stem}")
            } else {
                stem.to_owned()
            };
            modules.insert(key, parse_store_module_info(&path, side == "back")?);
        }
        if side == "back" {
            let mut subdirs: Vec<PathBuf> = std::fs::read_dir(&side_dir)
                .map_err(|e| e.to_string())?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir())
                .collect();
            subdirs.sort();
            for sub in subdirs {
                let mod_at = sub.join("mod.at");
                if mod_at.is_file() {
                    let sname = sub.file_name().and_then(|s| s.to_str()).unwrap();
                    if !re_word.is_match(sname) {
                        return Err(format!("aace.store/invalid-back-subdir: {sname}"));
                    }
                    modules.insert(
                        format!("back.{sname}"),
                        parse_store_module_info(&mod_at, true)?,
                    );
                }
            }
        }
    }

    // Rust sidecars (only when any module declares `extern fn`)
    let has_extern_fn = modules.values().any(|m| {
        m["declarations"]
            .as_array()
            .is_some_and(|arr| arr.iter().any(|d| d.get("extern").and_then(|v| v.as_bool()) == Some(true)))
    });
    let mut rust_sidecars = Map::new();
    let mut rust_sidecar_deps: Vec<(String, String)> = Vec::new();
    if has_extern_fn {
        for i in 0..doc.len() {
            if doc[i].as_atom() == Some("rust_sidecar") {
                if let Some(blk) = doc.get(i + 1).and_then(|n| n.as_block()) {
                    let mut in_deps = false;
                    for bt in blk {
                        if bt.as_atom() == Some("deps") {
                            in_deps = true;
                        } else if bt.as_atom() == Some("modules") {
                            in_deps = false;
                        } else if let Some(raw_tok) = bt.as_atom() {
                            if raw_tok.starts_with('"') && raw_tok.contains(':') {
                                let raw_s = decode_quoted(bt)?;
                                if let Some((sname, srel)) = raw_s.split_once(':') {
                                    if in_deps {
                                        if let Some(rel) = srel.strip_prefix("path:") {
                                            let dpath = std::fs::canonicalize(root.join(rel))
                                                .unwrap_or_else(|_| root.join(rel));
                                            if dpath.is_dir() {
                                                rust_sidecar_deps.push((
                                                    sname.to_owned(),
                                                    format!(
                                                        "{{ path = \"{}\" }}",
                                                        dpath.to_string_lossy().replace('\\', "/")
                                                    ),
                                                ));
                                            }
                                        } else if srel.trim_start().starts_with('{') {
                                            rust_sidecar_deps.push((
                                                sname.to_owned(),
                                                srel.replace('\'', "\""),
                                            ));
                                        } else {
                                            rust_sidecar_deps.push((
                                                sname.to_owned(),
                                                format!("\"{srel}\""),
                                            ));
                                        }
                                    } else {
                                        let spath = std::fs::canonicalize(root.join(srel))
                                            .map_err(|e| format!("aace.store/missing-sidecar {srel}: {e}"))?;
                                        let sb = std::fs::read(&spath).map_err(|e| e.to_string())?;
                                        rust_sidecars.insert(
                                            sname.to_owned(),
                                            json!({
                                                "name": sname,
                                                "path": spath.display().to_string(),
                                                "sha256": sha256_bytes_hex(&sb),
                                            }),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Sibling subdirectories under src/front (e.g. components/)
    let front_dir = root.join("src/front");
    let mut subdir_files: BTreeMap<String, PathBuf> = BTreeMap::new();
    if let Ok(rd) = std::fs::read_dir(&front_dir) {
        for ent in rd.flatten() {
            let sub = ent.path();
            if sub.is_dir() {
                let sname = sub.file_name().unwrap().to_string_lossy().into_owned();
                if let Ok(crd) = std::fs::read_dir(&sub) {
                    for cent in crd.flatten() {
                        let cp = cent.path();
                        let fname = cp.file_name().and_then(|s| s.to_str()).unwrap_or("");
                        if cp.extension().and_then(|s| s.to_str()) == Some("at")
                            && fname != "pac.at"
                            && fname != "package.at"
                        {
                            let stem = cp.file_stem().unwrap().to_string_lossy();
                            subdir_files.insert(format!("{sname}.{stem}"), cp);
                        }
                    }
                }
            }
        }
    }
    loop {
        let mut changed = false;
        let keys: Vec<String> = modules.keys().cloned().collect();
        for mod_key in keys {
            let prefix = if mod_key.contains('.') && !mod_key.starts_with("back.") {
                format!("{}.", mod_key.rsplit_once('.').unwrap().0)
            } else {
                String::new()
            };
            let targets: Vec<String> = modules[&mod_key]["imports"]
                .as_object()
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();
            for target in targets {
                let qualified = if !prefix.is_empty()
                    && subdir_files.contains_key(&format!("{prefix}{target}"))
                {
                    format!("{prefix}{target}")
                } else {
                    target.clone()
                };
                if let Some(sub_path) = subdir_files.get(&qualified) {
                    if !modules.contains_key(&qualified) {
                        modules.insert(
                            qualified.clone(),
                            parse_store_module_info(sub_path, false)?,
                        );
                        changed = true;
                    }
                    if qualified != target {
                        let imp = modules
                            .get_mut(&mod_key)
                            .unwrap()
                            .get_mut("imports")
                            .unwrap()
                            .as_object_mut()
                            .unwrap();
                        if let Some(v) = imp.remove(&target) {
                            imp.insert(qualified, v);
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    let entry_stem = entry.file_stem().and_then(|s| s.to_str()).unwrap().to_owned();
    if !modules.contains_key(&entry_stem) {
        return Err(format!("aace.store/missing-entry: {entry_stem}"));
    }

    let routes: BTreeMap<String, String> = modules[&entry_stem]["routes"]
        .as_object()
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
                .collect()
        })
        .unwrap_or_default();
    let pages_dir = root.join("src/front/pages");
    let mut page_files: BTreeMap<String, PathBuf> = BTreeMap::new();
    if pages_dir.is_dir() {
        if let Ok(rd) = std::fs::read_dir(&pages_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|s| s.to_str()) == Some("at") {
                    let stem = p.file_stem().unwrap().to_string_lossy();
                    page_files.insert(format!("pages.{stem}"), p);
                }
            }
        }
    }
    let mut seen_route_mods = HashSet::new();
    for key in routes.values() {
        if !seen_route_mods.insert(key.clone()) {
            continue;
        }
        let Some(pf) = page_files.get(key) else {
            return Err(format!("aace.store/unresolved-route: {key}"));
        };
        let m = parse_store_module_info(pf, false)?;
        let expected_w = key.split('.').nth(1).unwrap_or("");
        let has_w = m["declarations"].as_array().is_some_and(|arr| {
            arr.iter()
                .any(|d| d["kind"].as_str() == Some("widget") && d["name"].as_str() == Some(expected_w))
        });
        if !has_w {
            return Err(format!("aace.store/missing-page-widget: {key}"));
        }
        if m["routes"].as_object().is_some_and(|r| !r.is_empty()) {
            return Err(format!("aace.store/nested-routes: {key}"));
        }
        modules.insert(key.clone(), m);
    }

    // Inline `use { package: <alias> from "<rel>" }` + widget package fixpoint
    let re_inline =
        Regex::new(r#"use\s*\{\s*package\s*:\s*([A-Za-z_]\w*)\s+from\s+"([^"]+)"\s*\}"#).unwrap();
    let mut resolved_deps: HashSet<String> = HashSet::new();
    let mut loaded_dep_stems: HashSet<(String, String)> = HashSet::new();
    loop {
        let mut changed = false;
        let mod_paths: Vec<PathBuf> = modules
            .values()
            .filter_map(|m| m["path"].as_str().map(PathBuf::from))
            .collect();
        for mp in mod_paths {
            let text = std::fs::read_to_string(&mp).unwrap_or_default();
            for cap in re_inline.captures_iter(&text) {
                let alias = cap[1].to_owned();
                let rel = &cap[2];
                if deps.contains_key(&alias) {
                    continue;
                }
                let tdir = mp.parent().unwrap_or(Path::new(".")).join(rel);
                let Ok(tdir) = std::fs::canonicalize(&tdir) else {
                    continue;
                };
                if !tdir.is_dir() || !tdir.join("package.at").is_file() {
                    continue;
                }
                let dep_pac = tdir.join("pac.at");
                let ver = if dep_pac.is_file() {
                    let b = std::fs::read(&dep_pac).unwrap_or_default();
                    parse_blocks(&b)
                        .ok()
                        .and_then(|d| block_property(&d, "version").ok().and_then(|n| decode_quoted(n).ok()))
                        .unwrap_or_else(|| "0.0.0".to_owned())
                } else {
                    "0.0.0".to_owned()
                };
                let mut mods = Map::new();
                if let Ok(rd) = std::fs::read_dir(&tdir) {
                    let mut fs: Vec<PathBuf> = rd
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| {
                            p.extension().and_then(|s| s.to_str()) == Some("at")
                                && *p != dep_pac
                                && p.file_name().and_then(|s| s.to_str()) != Some("package.at")
                        })
                        .collect();
                    fs.sort();
                    for f in fs {
                        let st = f.file_stem().unwrap().to_string_lossy().into_owned();
                        let b = std::fs::read(&f).unwrap_or_default();
                        mods.insert(
                            st,
                            json!({"path": f.display().to_string(), "sha256": sha256_bytes_hex(&b)}),
                        );
                    }
                }
                if !mods.is_empty() {
                    let pac_file = if dep_pac.is_file() {
                        dep_pac.clone()
                    } else {
                        tdir.join("package.at")
                    };
                    let pac_b = std::fs::read(&pac_file).unwrap_or_default();
                    deps.insert(
                        alias.clone(),
                        json!({
                            "root": tdir.display().to_string(),
                            "pac": pac_file.display().to_string(),
                            "pac_sha256": sha256_bytes_hex(&pac_b),
                            "name": alias,
                            "version": ver,
                            "modules": mods,
                            "inline": true,
                        }),
                    );
                    changed = true;
                }
            }
        }

        // Scan token references across non-back modules
        let mut used_kebab: HashSet<String> = HashSet::new();
        let mut used_ident: HashSet<String> = HashSet::new();
        for (mk, minfo) in &modules {
            if mk.starts_with("back.") {
                continue;
            }
            if let Some(p) = minfo["path"].as_str() {
                if let Ok(bytes) = std::fs::read(p) {
                    if let Ok(toks) = lex_store(&bytes) {
                        for t in &toks {
                            used_ident.insert(t.text.clone());
                        }
                        let mut idx = 0usize;
                        while idx + 2 < toks.len() {
                            if toks[idx + 1].text == "-" {
                                let mut parts = vec![toks[idx].text.as_str()];
                                let mut j = idx + 1;
                                while j + 1 < toks.len() && toks[j].text == "-" {
                                    parts.push(toks[j + 1].text.as_str());
                                    used_kebab.insert(parts.join("_"));
                                    j += 2;
                                }
                                idx = j;
                            } else {
                                idx += 1;
                            }
                        }
                    }
                }
            }
        }
        let used_ident_low: HashSet<String> =
            used_ident.iter().map(|u| u.to_ascii_lowercase()).collect();

        let dep_keys: Vec<String> = deps.keys().cloned().collect();
        for alias in dep_keys {
            let dep_root = PathBuf::from(deps[&alias]["root"].as_str().unwrap_or(""));
            if !dep_root.join("package.at").is_file() {
                continue;
            }
            let available = deps[&alias]["modules"].as_object().unwrap().clone();
            let is_inline = deps[&alias].get("inline").and_then(|v| v.as_bool()) == Some(true);
            let mut pending: Vec<String> = if available.contains_key(&alias) {
                vec![alias.clone()]
            } else {
                let mut explicit: HashSet<String> = HashSet::new();
                for m in modules.values() {
                    if let Some(imps) = m["imports"].as_object() {
                        for t in imps.keys() {
                            if let Some(rest) = t.strip_prefix(&format!("{alias}.")) {
                                explicit.insert(rest.to_owned());
                            }
                        }
                    }
                }
                available
                    .keys()
                    .filter(|stem| {
                        let pascal: String = stem
                            .split('_')
                            .map(|w| {
                                let mut ch = w.chars();
                                match ch.next() {
                                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), ch.as_str()),
                                    None => String::new(),
                                }
                            })
                            .collect();
                        used_kebab.contains(*stem)
                            || used_ident.contains(*stem)
                            || explicit.contains(*stem)
                            || used_ident_low.contains(&stem.replace('_', "").to_ascii_lowercase())
                            || used_ident.contains(&pascal)
                    })
                    .cloned()
                    .collect()
            };
            pending.retain(|s| !loaded_dep_stems.contains(&(alias.clone(), s.clone())));
            if pending.is_empty() {
                continue;
            }
            resolved_deps.insert(alias.clone());
            changed = true;
            let mut seen = HashSet::new();
            while let Some(key) = pending.pop() {
                if !seen.insert(key.clone()) || loaded_dep_stems.contains(&(alias.clone(), key.clone())) {
                    continue;
                }
                loaded_dep_stems.insert((alias.clone(), key.clone()));
                let avail_sha = available[&key]["sha256"].as_str().unwrap_or("");
                if let Some(existing) = modules.get(&key) {
                    if existing["sha256"].as_str() == Some(avail_sha) || is_inline {
                        continue;
                    }
                    return Err(format!("aace.store/ambiguous-widget-dep: {key}"));
                }
                let mut widget =
                    parse_store_module_info(Path::new(available[&key]["path"].as_str().unwrap()), false)?;
                if widget["sha256"].as_str() != Some(avail_sha) {
                    return Err(format!("aace.store/dep-changed: {key}"));
                }
                widget
                    .as_object_mut()
                    .unwrap()
                    .insert("dependency".to_owned(), json!(alias));
                if let Some(imps) = widget["imports"].as_object() {
                    for n in imps.keys() {
                        if available.contains_key(n) {
                            pending.push(n.clone());
                        }
                    }
                }
                modules.insert(key, widget);
            }
        }
        if !changed {
            break;
        }
    }

    for (alias, dep) in &deps {
        let droot = PathBuf::from(dep["root"].as_str().unwrap_or(""));
        let is_inline = dep.get("inline").and_then(|v| v.as_bool()) == Some(true);
        if droot.join("package.at").is_file() && !is_inline && !resolved_deps.contains(alias) {
            return Err(format!("aace.store/unreferenced-widget-dep: {alias}"));
        }
    }

    let stores: Vec<String> = modules
        .iter()
        .filter(|(_, m)| {
            m["declarations"]
                .as_array()
                .is_some_and(|arr| arr.iter().any(|d| d["kind"].as_str() == Some("store")))
        })
        .map(|(k, _)| k.clone())
        .collect();

    // Validate imports across modules & load library package modules on demand
    let builtins: HashSet<&str> = [
        "auto.json", "std.json", "auto.math", "auto.fs", "auto.file", "auto.image", "auto.path",
        "auto.process", "auto.env", "std.env", "auto.rand", "auto.sqlite", "auto.http", "std.http",
        "auto.time", "std.time", "auto.hash", "auto.term",
    ]
    .into_iter()
    .collect();

    let mut theme_names: Vec<String> = Vec::new();
    let mut checked_mods: HashSet<String> = HashSet::new();
    while checked_mods.len() < modules.len() {
        let keys: Vec<String> = modules.keys().cloned().collect();
        for key in keys {
            if !checked_mods.insert(key.clone()) {
                continue;
            }
            let imps: Vec<(String, Vec<String>)> = modules[&key]["imports"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .map(|(t, arr)| {
                            (
                                t.clone(),
                                arr.as_array()
                                    .map(|a| {
                                        a.iter()
                                            .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();

            for (target, names) in imps {
                if builtins.contains(target.as_str()) {
                    continue;
                }
                if target == "themes.themes" {
                    theme_names.extend(names);
                    continue;
                }
                let origin_key: Option<String> = if target == "store" && !key.starts_with("back.") {
                    stores.first().cloned()
                } else if modules.contains_key(&target) {
                    Some(target.clone())
                } else {
                    let (alias, child) = target.split_once('.').unwrap_or((&target, ""));
                    if modules
                        .get(child)
                        .and_then(|m| m.get("dependency"))
                        .and_then(|v| v.as_str())
                        == Some(alias)
                    {
                        Some(child.to_owned())
                    } else if let Some(raw_mod) = deps
                        .get(alias)
                        .and_then(|d| d.get("modules"))
                        .and_then(|m| m.get(child))
                    {
                        let mkey = if child.contains('.') {
                            target.clone()
                        } else {
                            child.to_owned()
                        };
                        if !modules.contains_key(&mkey) {
                            let p = Path::new(raw_mod["path"].as_str().unwrap());
                            let mut parsed = parse_store_module_info(p, false)?;
                            parsed
                                .as_object_mut()
                                .unwrap()
                                .insert("dependency".to_owned(), json!(alias));
                            modules.insert(mkey.clone(), parsed);
                        }
                        Some(mkey)
                    } else {
                        None
                    }
                };
                let Some(ok_key) = origin_key else {
                    return Err(format!("aace.store/unknown-module: {key} -> {target}"));
                };
                let origin = &modules[&ok_key];
                let mut available: HashSet<String> = origin["exports"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                let sibling = !target.starts_with("back.")
                    && !key.starts_with("back.")
                    && (modules.contains_key(&target) || origin.get("dependency").is_some());
                if sibling && !names.is_empty() {
                    if let Some(decls) = origin["declarations"].as_array() {
                        for d in decls {
                            if matches!(
                                d["kind"].as_str(),
                                Some("fn" | "type" | "widget" | "node")
                            ) {
                                if let Some(n) = d["name"].as_str() {
                                    available.insert(n.to_owned());
                                }
                            }
                        }
                    }
                    let mod_obj = modules.get_mut(&key).unwrap().as_object_mut().unwrap();
                    let leg = mod_obj
                        .entry("legacy_imports".to_owned())
                        .or_insert_with(|| json!({}));
                    leg.as_object_mut()
                        .unwrap()
                        .insert(target.clone(), json!(names));
                }
                let missing: Vec<&String> =
                    names.iter().filter(|n| !available.contains(*n)).collect();
                if !missing.is_empty() {
                    return Err(format!(
                        "aace.store/missing-exports: {key} -> {target} missing {missing:?}"
                    ));
                }
            }
        }
    }

    // Endpoints from back.api
    let mut endpoints: Vec<Value> = Vec::new();
    if let Some(api_mod) = modules.get("back.api") {
        let api_bytes = std::fs::read(api_mod["path"].as_str().unwrap())
            .map_err(|e| format!("aace.store/read-api: {e}"))?;
        let (_, meta) = canonicalize_store(&api_bytes)?;
        let mut seen_ep = HashSet::new();
        for item in meta {
            if item["kind"].as_str() == Some("api") {
                let m = item["method"].as_str().unwrap().to_owned();
                let p = item["path"].as_str().unwrap().to_owned();
                let f = item["function"].as_str().unwrap().to_owned();
                if !seen_ep.insert((m.clone(), p.clone())) {
                    return Err(format!("aace.store/duplicate-endpoint: {m} {p}"));
                }
                endpoints.push(json!({"method": m, "path": p, "function": f}));
            }
        }
    }

    let mut dedup_themes = Vec::new();
    for t in theme_names {
        if !dedup_themes.contains(&t) {
            dedup_themes.push(t);
        }
    }
    let themes = resolve_theme_imports(ui_root, Some(&pac), Some(&raw), &dedup_themes)?;

    let mut inputs: BTreeMap<String, String> = BTreeMap::new();
    inputs.insert("pac.at".to_owned(), sha256_bytes_hex(&raw));
    inputs.insert(
        "theme".to_owned(),
        themes["identity_digest"].as_str().unwrap().to_owned(),
    );
    inputs.insert(
        "theme-manifest".to_owned(),
        themes["manifest_sha256"].as_str().unwrap().to_owned(),
    );
    for (k, m) in &modules {
        inputs.insert(k.clone(), m["sha256"].as_str().unwrap().to_owned());
    }
    for (alias, dep) in &deps {
        inputs.insert(
            format!("dep/{alias}/pac.at"),
            dep["pac_sha256"].as_str().unwrap().to_owned(),
        );
        if let Some(dmods) = dep.get("modules").and_then(|v| v.as_object()) {
            for (mn, mv) in dmods {
                inputs.insert(
                    format!("dep/{alias}/{mn}"),
                    mv["sha256"].as_str().unwrap().to_owned(),
                );
            }
        }
    }
    for (sname, sc) in &rust_sidecars {
        inputs.insert(
            format!("sidecar/{sname}"),
            sc["sha256"].as_str().unwrap().to_owned(),
        );
    }

    let mut order: Vec<String> = modules
        .keys()
        .filter(|k| **k != entry_stem)
        .cloned()
        .collect();
    order.push(entry_stem.clone());

    let stamp_material = serde_json::to_vec(&json!([entry_stem, inputs])).unwrap();
    let stamp = sha256_bytes_hex(&stamp_material);
    let media_root = if block_has_key(&doc, "media_root") {
        Some(decode_quoted(block_property(&doc, "media_root")?)?)
    } else {
        None
    };
    let unreferenced: Vec<String> = page_files
        .keys()
        .filter(|k| !modules.contains_key(*k))
        .cloned()
        .collect();
    let source_bytes: u64 = modules
        .values()
        .filter_map(|m| m["bytes"].as_u64())
        .sum();

    Ok(json!({
        "schema": "aace.ui-package-input/1",
        "scope": "local-service",
        "name": decode_quoted(block_property(&doc, "name")?)?,
        "version": decode_quoted(block_property(&doc, "version")?)?,
        "pac": pac.display().to_string(),
        "pac_sha256": sha256_bytes_hex(&raw),
        "root": root.display().to_string(),
        "entry": entry.display().to_string(),
        "entry_module": entry_stem,
        "modules": modules,
        "routes": routes,
        "endpoints": endpoints,
        "order": order,
        "media_root": media_root,
        "rust_sidecars": rust_sidecars,
        "rust_sidecar_deps": rust_sidecar_deps,
        "unreferenced": unreferenced,
        "store": {"module": stores.first().cloned(), "modules": stores},
        "dependencies": deps,
        "themes": themes,
        "summary": {"modules": modules.len(), "source_bytes": source_bytes},
        "package_sha256": stamp,
    }))
}

fn resolve_standalone_widget(ui_root: &Path, entry: &Path) -> Result<Value, String> {
    let info = parse_app_module_info(entry)?;
    let widgets: Vec<&str> = info["declarations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["kind"].as_str() == Some("widget"))
        .filter_map(|d| d["name"].as_str())
        .collect();
    if widgets.is_empty() {
        return Err(format!("aace.pkg/no-widget: {}", entry.display()));
    }
    let mod_name = entry.file_stem().and_then(|s| s.to_str()).unwrap().to_owned();
    let themes_path = std::fs::canonicalize(ui_root.join("packages/themes"))
        .map_err(|e| format!("aace.pkg/missing-themes: {e}"))?;
    let title = format!("AutoUI {}", widgets[0]);
    let raw = std::fs::read(entry).map_err(|e| e.to_string())?;
    let sha = sha256_bytes_hex(&raw);
    Ok(json!({
        "name": format!("standalone-{mod_name}"),
        "version": "0.1.0",
        "root": entry.parent().unwrap_or(Path::new(".")).display().to_string(),
        "entry": entry.display().to_string(),
        "entry_module": mod_name,
        "store": {"module": mod_name, "type": widgets[0]},
        "order": [mod_name],
        "modules": { mod_name: info },
        "themes": {
            "path": themes_path.display().to_string(),
            "desktop": {"title": title, "window": ""},
        },
        "package_sha256": sha,
    }))
}

/// Top-level package resolver (`resolve_app` in `aace_app_package.py`).
pub fn resolve_app_package(ui_root: &Path, source: &Path) -> Result<Value, String> {
    let source = std::fs::canonicalize(source)
        .map_err(|e| format!("aace.pkg/missing-source {}: {e}", source.display()))?;
    let (root, entry) = if source.is_dir()
        || source.file_name().and_then(|s| s.to_str()) == Some("pac.at")
    {
        let r = if source.is_dir() {
            source.clone()
        } else {
            source.parent().unwrap().to_path_buf()
        };
        (r.clone(), r.join("src/front/app.at"))
    } else {
        if source.extension().and_then(|s| s.to_str()) != Some("at") {
            return Err(format!("aace.pkg/expected-at: {}", source.display()));
        }
        let r = source
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .map(PathBuf::from);
        match r {
            Some(r) if source.parent() == Some(&r.join("src/front")) && r.join("pac.at").is_file() => {
                (r, source)
            }
            _ => return resolve_standalone_widget(ui_root, &source),
        }
    };

    if is_store_project(&root)? {
        return resolve_store_package(ui_root, &root, &entry);
    }

    let pac = root.join("pac.at");
    let data = std::fs::read(&pac).map_err(|e| format!("aace.pkg/read pac: {e}"))?;
    let doc = parse_blocks(&data)?;
    let mut modules = scan_front_modules(entry.parent().unwrap())?;
    let entry_stem = entry.file_stem().and_then(|s| s.to_str()).unwrap().to_owned();
    if !modules.contains_key(&entry_stem) {
        return Err(format!("aace.pkg/missing-entry: {}", entry.display()));
    }
    let deps = parse_app_dependencies(&pac, &doc)?;

    // Resolve dependencies & topological order
    let mut theme_imports: Vec<String> = Vec::new();
    let mod_keys: Vec<String> = modules.keys().cloned().collect();
    for mk in &mod_keys {
        let imps: Vec<(String, Vec<String>)> = modules[mk]["imports"]
            .as_object()
            .map(|m| {
                m.iter()
                    .map(|(t, a)| {
                        (
                            t.clone(),
                            a.as_array()
                                .unwrap()
                                .iter()
                                .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                                .collect(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut local_deps: Vec<String> = Vec::new();
        let mut legacy_map = Map::new();
        for (target, names) in imps {
            if target == "themes.themes" {
                theme_imports.extend(names);
                continue;
            }
            let origin_opt: Option<Value> = if let Some((alias, key)) = target.split_once('.') {
                deps.get(alias)
                    .and_then(|d| d.get("modules"))
                    .and_then(|m| m.get(key))
                    .cloned()
            } else {
                local_deps.push(target.clone());
                modules.get(&target).cloned()
            };
            let Some(origin) = origin_opt else {
                return Err(format!("aace.pkg/missing-module: {mk} -> {target}"));
            };
            let mut available: HashSet<String> = origin["exports"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            if !target.contains('.') && available.is_empty() && !names.is_empty() {
                if let Some(decls) = origin["declarations"].as_array() {
                    for d in decls {
                        if matches!(
                            d["kind"].as_str(),
                            Some("fn" | "type" | "widget" | "node")
                        ) {
                            if let Some(n) = d["name"].as_str() {
                                available.insert(n.to_owned());
                            }
                        }
                    }
                }
                if names.iter().all(|n| available.contains(n)) {
                    legacy_map.insert(target.clone(), json!(names));
                }
            }
            let missing: Vec<&String> =
                names.iter().filter(|n| !available.contains(*n)).collect();
            if !missing.is_empty() {
                return Err(format!(
                    "aace.pkg/missing-export: {mk} -> {target} missing {missing:?}"
                ));
            }
        }
        let mobj = modules.get_mut(mk).unwrap().as_object_mut().unwrap();
        mobj.insert("dependencies".to_owned(), json!(local_deps));
        if !legacy_map.is_empty() {
            mobj.insert("legacy_imports".to_owned(), Value::Object(legacy_map));
        }
    }

    let mut done: HashSet<String> = HashSet::new();
    let mut order: Vec<String> = Vec::new();
    let mut active: Vec<String> = Vec::new();
    fn visit(
        name: &str,
        modules: &BTreeMap<String, Value>,
        done: &mut HashSet<String>,
        order: &mut Vec<String>,
        active: &mut Vec<String>,
    ) -> Result<(), String> {
        if active.iter().any(|a| a == name) {
            return Err(format!("aace.pkg/cyclic-import: {name}"));
        }
        if done.contains(name) {
            return Ok(());
        }
        active.push(name.to_owned());
        if let Some(darr) = modules[name]["dependencies"].as_array() {
            for t in darr.iter().filter_map(|v| v.as_str()) {
                visit(t, modules, done, order, active)?;
            }
        }
        active.pop();
        done.insert(name.to_owned());
        order.push(name.to_owned());
        Ok(())
    }
    visit(&entry_stem, &modules, &mut done, &mut order, &mut active)?;
    let closure = order.clone();
    for mk in &mod_keys {
        visit(mk, &modules, &mut done, &mut order, &mut active)?;
    }
    let closure_set: HashSet<&String> = closure.iter().collect();
    let unused: Vec<String> = mod_keys
        .iter()
        .filter(|k| !closure_set.contains(k))
        .cloned()
        .collect();
    let mut dedup_themes = Vec::new();
    for t in theme_imports {
        if !dedup_themes.contains(&t) {
            dedup_themes.push(t);
        }
    }
    let themes = resolve_theme_imports(ui_root, Some(&pac), Some(&data), &dedup_themes)?;

    let mut inputs: BTreeMap<String, String> = BTreeMap::new();
    inputs.insert("pac.at".to_owned(), sha256_bytes_hex(&data));
    inputs.insert(
        "themes".to_owned(),
        themes["identity_digest"].as_str().unwrap().to_owned(),
    );
    inputs.insert(
        "theme-manifest".to_owned(),
        themes["manifest_sha256"].as_str().unwrap().to_owned(),
    );
    for (k, m) in &modules {
        inputs.insert(
            format!("src/front/{k}.at"),
            m["sha256"].as_str().unwrap().to_owned(),
        );
    }
    for (alias, dep) in &deps {
        inputs.insert(
            format!("dep/{alias}/pac.at"),
            dep["pac_sha256"].as_str().unwrap().to_owned(),
        );
        if let Some(dmods) = dep.get("modules").and_then(|v| v.as_object()) {
            for (mn, mv) in dmods {
                inputs.insert(
                    format!("dep/{alias}/src/front/{mn}.at"),
                    mv["sha256"].as_str().unwrap().to_owned(),
                );
            }
        }
    }
    let material = serde_json::to_vec(&json!([entry_stem, inputs])).unwrap();
    let pkg_sha = sha256_bytes_hex(&material);

    let source_bytes: u64 = modules
        .values()
        .filter_map(|m| m["bytes"].as_u64())
        .sum();
    Ok(json!({
        "schema": "aace.ui-package-input/1",
        "scope": "declarations-and-imports",
        "name": decode_quoted(block_property(&doc, "name")?)?,
        "version": decode_quoted(block_property(&doc, "version")?)?,
        "root": root.display().to_string(),
        "pac": pac.display().to_string(),
        "pac_sha256": sha256_bytes_hex(&data),
        "entry": entry.display().to_string(),
        "entry_module": entry_stem,
        "modules": modules,
        "order": closure,
        "unreferenced": unused,
        "dependencies": deps,
        "themes": themes,
        "summary": {
            "modules": modules.len(),
            "reachable": closure.len(),
            "source_bytes": source_bytes,
        },
        "package_sha256": pkg_sha,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_non_store_counter_and_store_todo_packages() {
        let ui_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let counter = resolve_app_package(ui_root, &ui_root.join("examples/ui/002-counter"))
            .expect("resolve 002-counter");
        assert_eq!(counter["name"], "counter");
        assert!(counter.get("store").is_none());
        assert_eq!(counter["entry_module"], "app");

        let todo = resolve_app_package(ui_root, &ui_root.join("examples/ui/013-todo"))
            .expect("resolve 013-todo");
        assert!(todo.get("store").is_some());
        assert!(todo["modules"].as_object().unwrap().contains_key("back.api"));
    }
}
