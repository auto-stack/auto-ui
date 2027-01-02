//! Native Rust non-Store AutoUI view emitter (`Component` + `AppMsg` + `view()`).
//!
//! Direct Rust port of `auto-ui/scripts/aace_app_view.py`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::aace_pipeline::{rust_quote, sha256_bytes_hex};

fn map_type(ty: &str) -> Result<&'static str, String> {
    match ty {
        "int" => Ok("i32"),
        "str" | "Str" => Ok("String"),
        "bool" => Ok("bool"),
        "float" | "double" => Ok("f64"),
        "[]str" => Ok("Vec<String>"),
        "[]int" => Ok("Vec<i32>"),
        other => Err(format!("aace.app_view/unsupported-type: {other}")),
    }
}

fn is_ident(s: &str) -> bool {
    !s.is_empty()
        && (s.as_bytes()[0].is_ascii_alphabetic() || s.as_bytes()[0] == b'_')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn is_quoted_str(s: &str) -> bool {
    s.len() >= 2 && s.starts_with('"') && s.ends_with('"')
}

fn lex_view(text: &str) -> Result<Vec<String>, String> {
    let re = Regex::new(
        r#"(?s)\s+|//[^\n]*|f?"(?:[^"\\]|\\.)*"|`[^`]*`|grid-item|\b[a-zA-Z_]\w*|\d+(?:\.\d+)?|->|=>|!=|==|>=|<=|&&|\|\||[=/:!.{}(),+<>*\[\]-]"#,
    )
    .unwrap();
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < text.len() {
        let Some(m) = re.find_at(text, pos) else {
            let end = (pos + 48).min(text.len());
            return Err(format!("aace.app_view/bad-token near {:?}", &text[pos..end]));
        };
        if m.start() != pos {
            let end = (pos + 48).min(text.len());
            return Err(format!("aace.app_view/bad-token near {:?}", &text[pos..end]));
        }
        let s = m.as_str();
        if !s.chars().all(|c| c.is_whitespace()) && !s.starts_with("//") {
            out.push(s.to_owned());
        }
        pos = m.end();
    }
    Ok(out)
}

fn extract_section(src: &str, name_pat: &str, optional: bool) -> Result<String, String> {
    let re_start = Regex::new(&format!(r"(?m)^    {name_pat}\s*\{{")).unwrap();
    let Some(m) = re_start.find(src) else {
        if optional {
            return Ok(String::new());
        }
        return Err(format!("aace.app_view/missing-section: {name_pat}"));
    };
    let rest = &src[m.end()..];
    let re_tok = Regex::new(r#"(?s)//[^\n]*|f?"(?:[^"\\]|\\.)*"|`[^`]*`|[{}]"#).unwrap();
    let mut depth = 1i32;
    for tok in re_tok.find_iter(rest) {
        match tok.as_str() {
            "{" => depth += 1,
            "}" => {
                depth -= 1;
                if depth == 0 {
                    return Ok(rest[..tok.start()].to_owned());
                }
            }
            _ => {}
        }
    }
    Err(format!("aace.app_view/unterminated-section: {name_pat}"))
}

struct ViewReader {
    items: Vec<String>,
    at: usize,
}

impl ViewReader {
    fn from_text(text: &str) -> Result<Self, String> {
        Ok(Self {
            items: lex_view(text)?,
            at: 0,
        })
    }

    fn peek(&self) -> &str {
        self.items.get(self.at).map(|s| s.as_str()).unwrap_or("")
    }

    fn peek_next(&self) -> &str {
        self.items
            .get(self.at + 1)
            .map(|s| s.as_str())
            .unwrap_or("")
    }

    fn take(&mut self, want: Option<&str>) -> Result<String, String> {
        let tok = self.peek().to_owned();
        if tok.is_empty() || want.is_some_and(|w| w != tok) {
            let lo = self.at.saturating_sub(3);
            let hi = (self.at + 6).min(self.items.len());
            return Err(format!(
                "aace.app_view/expected {:?} near {:?}",
                want.unwrap_or("token"),
                &self.items[lo..hi]
            ));
        }
        self.at += 1;
        Ok(tok)
    }

    fn accept(&mut self, tok: &str) -> bool {
        if self.peek() == tok {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn name(&mut self) -> Result<String, String> {
        let tok = self.take(None)?;
        if !is_ident(&tok) {
            return Err(format!("aace.app_view/expected-ident: got {tok:?}"));
        }
        Ok(tok)
    }

    fn skip_callback(&mut self) -> Result<(), String> {
        for t in ["(", ")", "=>", "{"] {
            self.take(Some(t))?;
        }
        let mut depth = 1i32;
        while depth > 0 {
            let tok = self.take(None)?;
            if tok == "{" {
                depth += 1;
            } else if tok == "}" {
                depth -= 1;
            }
        }
        Ok(())
    }
}

fn format_literal(value: &str, ty: &str) -> Result<String, String> {
    let re_int = Regex::new(r"^-?[0-9]+$").unwrap();
    let re_flt = Regex::new(r"^-?\d+(?:\.\d+)?$").unwrap();
    if ty == "String" && is_quoted_str(value) {
        return Ok(format!("{value}.to_string()"));
    }
    if (ty == "bool" && matches!(value, "true" | "false"))
        || (ty == "i32" && re_int.is_match(value))
    {
        return Ok(value.to_owned());
    }
    if ty == "f64" && re_flt.is_match(value) {
        return Ok(format!("{value}_f64"));
    }
    Err(format!("aace.app_view/invalid-literal: {value} for {ty}"))
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

// ---------------------------------------------------------------------------
// Computed property parser
// ---------------------------------------------------------------------------

struct ComputedParser<'a> {
    r: ViewReader,
    fields: &'a BTreeMap<String, String>,
    getters: &'a BTreeMap<String, (String, String)>,
    functions: &'a HashMap<String, (Vec<String>, String)>,
}

impl<'a> ComputedParser<'a> {
    fn prec(op: &str) -> u8 {
        match op {
            "||" => 1,
            "&&" => 2,
            "==" | "!=" => 3,
            "+" => 4,
            _ => 0,
        }
    }

    fn value(&mut self) -> Result<(String, String), String> {
        if self.r.accept("if") {
            let (cond, ty) = self.expr(0)?;
            if ty != "bool" {
                return Err("aace.app_view/computed-cond-not-bool".to_owned());
            }
            self.r.take(Some("{"))?;
            let (yes, r1) = self.expr(0)?;
            self.r.take(Some("}"))?;
            self.r.take(Some("else"))?;
            self.r.take(Some("{"))?;
            let (no, r2) = self.expr(0)?;
            self.r.take(Some("}"))?;
            if r1 != r2 {
                return Err("aace.app_view/computed-branch-type-mismatch".to_owned());
            }
            return Ok((format!("if {cond} {{ {yes} }} else {{ {no} }}"), r1));
        }
        if self.r.accept(".") {
            let key = self.r.name()?;
            if let Some(ty) = self.fields.get(&key) {
                let suffix = if ty == "String" { ".clone()" } else { "" };
                return Ok((format!("self.{key}{suffix}"), ty.clone()));
            }
            if let Some((_, ty)) = self.getters.get(&key) {
                return Ok((format!("self.{key}()"), ty.clone()));
            }
            return Err(format!("aace.app_view/unknown-computed-ref: .{key}"));
        }
        if self.r.peek().starts_with('"') {
            let s = self.r.take(None)?;
            return Ok((format_literal(&s, "String")?, "String".to_owned()));
        }
        if !self.r.peek().is_empty() && self.r.peek().bytes().all(|b| b.is_ascii_digit()) {
            return Ok((self.r.take(None)?, "i32".to_owned()));
        }
        if matches!(self.r.peek(), "true" | "false") {
            return Ok((self.r.take(None)?, "bool".to_owned()));
        }
        let name = self.r.name()?;
        let (params, result) = self
            .functions
            .get(&name)
            .ok_or_else(|| format!("aace.app_view/unknown-computed-fn: {name}"))?;
        let mut args = Vec::new();
        self.r.take(Some("("))?;
        for (i, expected) in params.iter().enumerate() {
            if i > 0 {
                self.r.take(Some(","))?;
            }
            let (arg, actual) = self.expr(0)?;
            if &actual != expected {
                return Err(format!(
                    "aace.app_view/computed-fn-arg: {name} arg {} expected {expected}, got {actual}",
                    i + 1
                ));
            }
            args.push(arg);
        }
        self.r.take(Some(")"))?;
        Ok((format!("{name}({})", args.join(", ")), result.clone()))
    }

    fn expr(&mut self, min_prec: u8) -> Result<(String, String), String> {
        let (mut code, mut ty) = self.value()?;
        if self.r.accept(".") {
            self.r.take(Some("to_string"))?;
            self.r.take(Some("("))?;
            self.r.take(Some(")"))?;
            code = format!("({code}).to_string()");
            ty = "String".to_owned();
        }
        while Self::prec(self.r.peek()) > min_prec {
            let op = self.r.take(None)?;
            let p = Self::prec(&op);
            let (right, other) = self.expr(p)?;
            if ty != other || (matches!(op.as_str(), "&&" | "||") && ty != "bool") {
                return Err(format!("aace.app_view/invalid-computed-op: {ty} {op} {other}"));
            }
            if op == "+" && ty == "String" {
                code = format!("format!(\"{{}}{{}}\", {code}, {right})");
            } else {
                code = format!("({code} {op} {right})");
                if op != "+" {
                    ty = "bool".to_owned();
                }
            }
        }
        Ok((code, ty))
    }
}

struct AppSchema {
    messages: BTreeMap<String, Vec<String>>,
    fields: BTreeMap<String, String>,
    field_order: Vec<String>,
    defaults: BTreeMap<String, String>,
    getters: BTreeMap<String, (String, String)>,
    getter_order: Vec<String>,
    keys: BTreeMap<String, String>,
    styles: BTreeMap<String, String>,
    records: BTreeMap<String, Vec<Vec<(String, Value)>>>,
    inferred: BTreeMap<String, Vec<String>>,
}

fn parse_records_literal(r: &mut ViewReader) -> Result<Vec<Vec<(String, Value)>>, String> {
    r.take(Some("["))?;
    let mut rows: Vec<Vec<(String, Value)>> = Vec::new();
    while !r.accept("]") {
        r.take(Some("{"))?;
        let mut rec: Vec<(String, Value)> = Vec::new();
        let mut seen = HashSet::new();
        while !r.accept("}") {
            let key = r.name()?;
            if !seen.insert(key.clone()) {
                return Err(format!("aace.app_view/dup-record-key: {key}"));
            }
            r.take(Some(":"))?;
            let raw = r.take(None)?;
            if !is_quoted_str(&raw) && !matches!(raw.as_str(), "true" | "false") {
                return Err(format!("aace.app_view/bad-record-col: {raw}"));
            }
            let val: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            if let Some(first) = rows.first() {
                if let Some((_, fv)) = first.iter().find(|(k, _)| k == &key) {
                    if fv.is_boolean() != val.is_boolean() {
                        return Err(format!("aace.app_view/inconsistent-col-ty: {key}"));
                    }
                }
            }
            rec.push((key, val));
            if r.peek() != "}" {
                r.take(Some(","))?;
            }
        }
        if rec.is_empty() {
            return Err("aace.app_view/empty-record".to_owned());
        }
        if let Some(first) = rows.first() {
            let k0: BTreeSet<&str> = first.iter().map(|(k, _)| k.as_str()).collect();
            let k1: BTreeSet<&str> = rec.iter().map(|(k, _)| k.as_str()).collect();
            if k0 != k1 {
                return Err("aace.app_view/inconsistent-record-fields".to_owned());
            }
        }
        rows.push(rec);
        if r.peek() != "]" {
            r.take(Some(","))?;
        }
    }
    if rows.is_empty() {
        return Err("aace.app_view/empty-record-array".to_owned());
    }
    Ok(rows)
}

fn parse_schema(
    src: &str,
    functions: &HashMap<String, (Vec<String>, String)>,
) -> Result<AppSchema, String> {
    let mut messages: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut fields: BTreeMap<String, String> = BTreeMap::new();
    let mut field_order: Vec<String> = Vec::new();
    let mut defaults: BTreeMap<String, String> = BTreeMap::new();
    let mut keys: BTreeMap<String, String> = BTreeMap::new();
    let mut styles: BTreeMap<String, String> = BTreeMap::new();
    let mut records: BTreeMap<String, Vec<Vec<(String, Value)>>> = BTreeMap::new();

    let mut r = ViewReader::from_text(&extract_section(src, "msg", true)?)?;
    while !r.peek().is_empty() {
        let name = r.name()?;
        let mut args = Vec::new();
        if r.accept("(") {
            args.push(map_type(&r.name()?)?.to_owned());
            while r.accept(",") {
                args.push(map_type(&r.name()?)?.to_owned());
            }
            r.take(Some(")"))?;
        }
        if messages.insert(name.clone(), args).is_some() {
            return Err(format!("aace.app_view/dup-msg: {name}"));
        }
        if !r.peek().is_empty() {
            r.take(Some(","))?;
        }
    }

    let on_sec = extract_section(src, "on", true)?;
    let re_strip = Regex::new(r#"(?s)//[^\n]*|f?"(?:[^"\\]|\\.)*"|`[^`]*`"#).unwrap();
    let arms = re_strip.replace_all(&on_sec, " ");
    let re_arm = Regex::new(r"\.([A-Za-z_]\w*)\s*->").unwrap();
    let mut inferred: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for cap in re_arm.captures_iter(&arms) {
        let name = cap[1].to_owned();
        if !messages.contains_key(&name) {
            inferred.insert(name.clone(), Vec::new());
        }
    }
    for (k, v) in &inferred {
        messages.insert(k.clone(), v.clone());
    }

    let mut r = ViewReader::from_text(&extract_section(src, "model", false)?)?;
    while !r.peek().is_empty() {
        r.take(Some("var"))?;
        let name = r.name()?;
        if records.contains_key(&name) || fields.contains_key(&name) {
            return Err(format!("aace.app_view/dup-field: {name}"));
        }
        if r.accept("=") {
            let rows = parse_records_literal(&mut r)?;
            let assign_re = Regex::new(&format!(r"\.{}\s*=(?:[^=]|$)", regex::escape(&name))).unwrap();
            if assign_re.is_match(&arms) {
                fields.insert(name.clone(), "Vec<serde_json::Value>".to_owned());
                field_order.push(name.clone());
                let row_jsons: Vec<String> = rows
                    .iter()
                    .map(|row| {
                        let mut m = Map::new();
                        for (k, v) in row {
                            m.insert(k.clone(), v.clone());
                        }
                        format!("serde_json::json!({})", serde_json::to_string(&Value::Object(m)).unwrap())
                    })
                    .collect();
                defaults.insert(name.clone(), format!("vec![{}]", row_jsons.join(", ")));
            }
            records.insert(name, rows);
            continue;
        }
        let ty = if r.accept("[") {
            r.take(Some("]"))?;
            let elem = r.name()?;
            let arr_ty = map_type(&format!("[]{elem}"))?.to_owned();
            let elem_ty = map_type(&elem)?;
            r.take(Some("="))?;
            r.take(Some("["))?;
            let mut vals = Vec::new();
            while !r.accept("]") {
                let neg = if r.accept("-") { "-" } else { "" };
                let raw = format!("{neg}{}", r.take(None)?);
                vals.push(format_literal(&raw, elem_ty)?);
                if r.peek() != "]" {
                    r.take(Some(","))?;
                }
            }
            defaults.insert(name.clone(), format!("vec![{}]", vals.join(", ")));
            arr_ty
        } else {
            let ty = map_type(&r.name()?)?.to_owned();
            r.take(Some("="))?;
            let neg = if r.accept("-") { "-" } else { "" };
            let raw = format!("{neg}{}", r.take(None)?);
            defaults.insert(name.clone(), format_literal(&raw, &ty)?);
            ty
        };
        fields.insert(name.clone(), ty);
        field_order.push(name);
    }

    let mut r = ViewReader::from_text(&extract_section(src, "bind", true)?)?;
    while !r.peek().is_empty() {
        let key: String = serde_json::from_str(&r.take(None)?).map_err(|e| e.to_string())?;
        r.take(Some("->"))?;
        r.take(Some("."))?;
        let msg = r.name()?;
        if messages.get(&msg).map(|v| v.as_slice()) != Some(&[]) {
            return Err(format!("aace.app_view/invalid-key-route: {msg}"));
        }
        if keys.insert(key.clone(), msg).is_some() {
            return Err(format!("aace.app_view/dup-key: {key}"));
        }
    }

    let re_style = Regex::new(r#"(?m)^style\s+(\w+)\s*=\s*("(?:[^"\\]|\\.)*"|\w+(?:\([^)\n]*\))?)"#).unwrap();
    for cap in re_style.captures_iter(src) {
        let name = cap[1].to_owned();
        if styles.insert(name.clone(), cap[2].to_owned()).is_some() {
            return Err(format!("aace.app_view/dup-style: {name}"));
        }
    }
    if messages.get("Init").is_some_and(|v| !v.is_empty()) {
        return Err("aace.app_view/init-takes-no-args".to_owned());
    }

    let mut getters: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut getter_order: Vec<String> = Vec::new();
    for line in extract_section(src, "computed", true)?.lines() {
        let mut p = ComputedParser {
            r: ViewReader::from_text(line)?,
            fields: &fields,
            getters: &getters,
            functions,
        };
        if p.r.peek().is_empty() {
            continue;
        }
        let key = p.r.name()?;
        p.r.take(Some("=>"))?;
        let res = p.expr(0)?;
        if fields.contains_key(&key) || !p.r.peek().is_empty() || getters.contains_key(&key) {
            return Err(format!("aace.app_view/invalid-computed: {line:?}"));
        }
        getters.insert(key.clone(), res);
        getter_order.push(key);
    }

    Ok(AppSchema {
        messages,
        fields,
        field_order,
        defaults,
        getters,
        getter_order,
        keys,
        styles,
        records,
        inferred,
    })
}

fn is_text_kind(k: &str) -> bool {
    matches!(k, "text" | "h1" | "h2" | "h3" | "span" | "a")
}

fn allowed_prop(kind: &str, prop: &str) -> bool {
    if is_text_kind(kind) {
        return matches!(prop, "style" | "selectable");
    }
    match kind {
        "button" => matches!(prop, "style" | "onclick" | "variant" | "size"),
        "image" | "progress" | "avatar" | "row" | "col" => prop == "style",
        "input" => matches!(prop, "style" | "oninput" | "onchange" | "placeholder" | "type" | "value"),
        "textarea" => matches!(prop, "style" | "oninput" | "placeholder" | "value"),
        "grid" => matches!(prop, "style" | "gap" | "cols"),
        _ => false,
    }
}

struct LayoutEmitter<'a> {
    r: ViewReader,
    schema: &'a AppSchema,
    counts: BTreeMap<String, usize>,
    inputs: BTreeSet<String>,
    inline_inputs: BTreeMap<String, String>,
    synthetic: BTreeMap<String, Vec<String>>,
    clicks: usize,
    sensitive: BTreeMap<String, String>,
    loop_ctx: Option<(Option<String>, String, String)>,
    named: BTreeMap<String, String>,
}

impl<'a> LayoutEmitter<'a> {
    fn new(src: &str, schema: &'a AppSchema) -> Result<Self, String> {
        Ok(Self {
            r: ViewReader::from_text(&extract_section(src, "view", false)?)?,
            schema,
            counts: BTreeMap::new(),
            inputs: BTreeSet::new(),
            inline_inputs: BTreeMap::new(),
            synthetic: BTreeMap::new(),
            clicks: 0,
            sensitive: BTreeMap::new(),
            loop_ctx: None,
            named: BTreeMap::new(),
        })
    }

    fn new_message(&mut self, name: &str, args: Vec<String>) -> Result<String, String> {
        if self.schema.messages.contains_key(name) || self.synthetic.contains_key(name) {
            return Err(format!("aace.app_view/reserved-msg: {name}"));
        }
        self.synthetic.insert(name.to_owned(), args);
        Ok(format!("AppMsg::{name}"))
    }

    fn field_ref(&self, name: &str) -> Result<String, String> {
        if self.schema.fields.contains_key(name) {
            return Ok(format!("self.{name}"));
        }
        if self.schema.getters.contains_key(name) {
            return Ok(format!("self.{name}()"));
        }
        Err(format!("aace.app_view/unknown-ref: {name}"))
    }

    fn item_value(&mut self, label: bool) -> Result<String, String> {
        let field = self.loop_ctx.as_ref().unwrap().2.clone();
        if !self.schema.records.contains_key(&field) {
            if label {
                return Ok("row_item.to_string()".to_owned());
            }
            return Ok(if self.schema.fields.get(&field).map(|s| s.as_str()) == Some("Vec<String>") {
                "row_item.as_str()".to_owned()
            } else {
                "*row_item".to_owned()
            });
        }
        self.r.take(Some("."))?;
        let key = self.r.name()?;
        let cols = &self.schema.records[&field][0];
        let Some((col_idx, (_, col_val))) = cols.iter().enumerate().find(|(_, (k, _))| k == &key) else {
            return Err(format!("aace.app_view/unknown-record-field: {key}"));
        };
        let is_bool = col_val.is_boolean();
        let val = if self.schema.fields.contains_key(&field) {
            let getter = if is_bool { "as_bool" } else { "as_str" };
            format!("row_item[\"{key}\"].{getter}().expect(\"typed record column {key}\")")
        } else {
            format!("row_item.{col_idx}")
        };
        Ok(if label && is_bool {
            format!("{val}.to_string()")
        } else {
            val
        })
    }

    fn label(&mut self) -> Result<String, String> {
        if self.r.accept(".") {
            let n = self.r.name()?;
            return Ok(format!("format!(\"{{}}\", {})", self.field_ref(&n)?));
        }
        let mut text = self.r.take(None)?;
        if let Some((_, ref var, _)) = self.loop_ctx {
            if text == *var {
                return self.item_value(true);
            }
        }
        if text.starts_with('`') && text.ends_with('`') {
            text = format!("f{}", rust_quote(&text[1..text.len() - 1]));
        }
        if is_quoted_str(&text) {
            return Ok(text);
        }
        if !text.starts_with("f\"") {
            return Err(format!("aace.app_view/unsupported-label: {text}"));
        }
        let re = Regex::new(r"\$\{\.(\w+)(?:\s*\+\s*(\d+))?\}").unwrap();
        let raw_inner = &text[1..];
        let mut params = Vec::new();
        let mut template = String::new();
        let mut last = 0usize;
        for cap in re.captures_iter(raw_inner) {
            let m = cap.get(0).unwrap();
            template.push_str(&raw_inner[last..m.start()]);
            let mut val = self.field_ref(&cap[1])?;
            if let Some(add) = cap.get(2) {
                val.push_str(" + ");
                val.push_str(add.as_str());
            }
            params.push(val);
            template.push_str("{}");
            last = m.end();
        }
        template.push_str(&raw_inner[last..]);
        if template.contains('$') || params.is_empty() {
            return Err(format!("aace.app_view/unsupported-label-expr: {text}"));
        }
        Ok(format!("format!({template}, {})", params.join(", ")))
    }

    fn condition(&mut self) -> Result<String, String> {
        let mut parts = Vec::new();
        let re_num = Regex::new(r"^\d+$").unwrap();
        while self.r.peek() != "{" {
            if let Some((Some(ref idx_var), _, _)) = self.loop_ctx.clone() {
                if self.r.accept(idx_var) {
                    parts.push("row_index".to_owned());
                    continue;
                }
            }
            if let Some((_, ref item_var, _)) = self.loop_ctx.clone() {
                if self.r.accept(item_var) {
                    parts.push(self.item_value(false)?);
                    continue;
                }
            }
            if let Some((_, _, ref field)) = self.loop_ctx.clone() {
                if self.r.peek() == "." && self.r.peek_next() == field.as_str() {
                    for t in [".", field.as_str(), ".", "len", "(", ")"] {
                        self.r.take(Some(t))?;
                    }
                    if self.schema.fields.contains_key(field) {
                        parts.push(format!("self.{field}.len()"));
                    } else {
                        parts.push(format!("{}_usize", self.schema.records[field].len()));
                    }
                    continue;
                }
            }
            if self.r.accept(".") {
                let n = self.r.name()?;
                parts.push(self.field_ref(&n)?);
            } else {
                let op = self.r.take(None)?;
                if !matches!(
                    op.as_str(),
                    "(" | ")" | "!" | "&&" | "||" | "==" | "!=" | ">=" | "<=" | ">" | "<" | "-"
                ) && !is_quoted_str(&op)
                    && !re_num.is_match(&op)
                {
                    return Err(format!("aace.app_view/unsupported-cond-tok: {op}"));
                }
                parts.push(op);
            }
        }
        Ok(parts.join(" "))
    }

    fn style(&mut self) -> Result<String, String> {
        if self.r.accept("if") {
            let cond = self.condition()?;
            self.r.take(Some("{"))?;
            let yes = self.style()?;
            self.r.take(Some("}"))?;
            self.r.take(Some("else"))?;
            let no = if self.r.peek() == "if" {
                self.style()?
            } else {
                self.r.take(Some("{"))?;
                let inner = self.style()?;
                self.r.take(Some("}"))?;
                inner
            };
            return Ok(format!("if {cond} {{ {yes} }} else {{ {no} }}"));
        }
        let name = self.r.take(None)?;
        if is_quoted_str(&name) {
            return Ok(name);
        }
        self.schema
            .styles
            .get(&name)
            .cloned()
            .ok_or_else(|| format!("aace.app_view/unknown-style: {name}"))
    }

    fn action(&mut self, change: bool) -> Result<Option<String>, String> {
        if self.r.peek() == "(" {
            self.r.skip_callback()?;
            if change {
                return Ok(None);
            }
            let name = format!("__Click{}", self.clicks);
            self.clicks += 1;
            return Ok(Some(self.new_message(&name, Vec::new())?));
        }
        self.r.take(Some("."))?;
        let name = self.r.name()?;
        let args = self
            .schema
            .messages
            .get(&name)
            .ok_or_else(|| format!("aace.app_view/unknown-msg: {name}"))?;
        let mut act = format!("AppMsg::{name}");
        if change {
            if args.as_slice() != ["String"] {
                return Err(format!("aace.app_view/input-msg-must-be-str: {name}"));
            }
            self.inputs.insert(name);
            return Ok(Some(act));
        }
        if !args.is_empty() {
            self.r.take(Some("("))?;
            let mut vals = Vec::new();
            for (i, ty) in args.iter().enumerate() {
                if i > 0 {
                    self.r.take(Some(","))?;
                }
                let neg = if self.r.accept("-") { "-" } else { "" };
                let raw = format!("{neg}{}", self.r.take(None)?);
                vals.push(format_literal(&raw, ty)?);
            }
            act.push_str(&format!("({})", vals.join(", ")));
            self.r.take(Some(")"))?;
        }
        Ok(Some(act))
    }

    fn branch(&mut self, parent: Option<&str>) -> Result<String, String> {
        self.r.take(Some("{"))?;
        let mut nodes = Vec::new();
        while !self.r.accept("}") {
            nodes.push(self.node(parent)?);
        }
        if nodes.len() == 1 {
            return Ok(nodes.pop().unwrap());
        }
        if nodes.is_empty() {
            return Ok("View::Empty".to_owned());
        }
        let ctor = if parent == Some("row") {
            "row().style(\"gap-1\")"
        } else {
            "col()"
        };
        let mut s = format!("View::{ctor}");
        for n in nodes {
            s.push_str(&format!(".child({n})"));
        }
        s.push_str(".build()");
        Ok(s)
    }

    fn table(&mut self, parent: &str) -> Result<String, String> {
        if self.loop_ctx.is_some() || !matches!(parent, "col" | "row") {
            return Err("aace.app_view/for-needs-row-or-col".to_owned());
        }
        self.r.take(Some("for"))?;
        *self.counts.entry("for".to_owned()).or_insert(0) += 1;
        let mut var = self.r.name()?;
        let mut index: Option<String> = None;
        if self.r.accept(",") {
            index = Some(var);
            var = self.r.name()?;
        }
        self.r.take(Some("in"))?;
        self.r.take(Some("."))?;
        let field = self.r.name()?;
        let is_vec = self
            .schema
            .fields
            .get(&field)
            .is_some_and(|t| t.starts_with("Vec<"));
        if (!self.schema.records.contains_key(&field) && !is_vec)
            || index.as_deref() == Some(var.as_str())
        {
            return Err(format!("aace.app_view/invalid-for: {field}"));
        }
        let idx_pat = if index.is_some() { "row_index" } else { "_" };
        self.loop_ctx = Some((index, var, field.clone()));
        let body = self.branch(Some(parent))?;
        self.loop_ctx = None;
        let source = if is_vec {
            format!("self.{field}")
        } else {
            let recs = &self.schema.records[&field];
            let rows: Vec<String> = recs
                .iter()
                .map(|r| {
                    let vals: Vec<String> = r
                        .iter()
                        .map(|(_, v)| serde_json::to_string(v).unwrap())
                        .collect();
                    format!("({},)", vals.join(","))
                })
                .collect();
            format!("[{}]", rows.join(","))
        };
        Ok(format!(
            "for ({idx_pat}, row_item) in {source}.iter().enumerate() {{ builder = builder.child({body}); }}"
        ))
    }

    fn emit_input(
        &mut self,
        kind: &str,
        props: &BTreeMap<String, Option<String>>,
        mut label: Option<String>,
        style: &str,
    ) -> Result<String, String> {
        let field = props.get("value").and_then(|v| v.clone());
        let mut action = props
            .get("oninput")
            .and_then(|v| v.clone())
            .or_else(|| props.get("onchange").and_then(|v| v.clone()));
        if let Some(ref fname) = field {
            let ty = self
                .schema
                .fields
                .get(fname)
                .map(|s| s.as_str())
                .unwrap_or("");
            if !matches!(ty, "String" | "f64") {
                return Err(format!("aace.app_view/invalid-input-field: {fname}"));
            }
            if action.is_none() {
                let mname = format!("__Input_{fname}");
                let msg = self.new_message(&mname, vec!["String".to_owned()])?;
                self.inline_inputs.insert(fname.clone(), mname.clone());
                self.inputs.insert(mname);
                action = Some(msg);
            }
            label = Some(if ty == "f64" {
                format!("self.__number_text(\"{fname}\", self.{fname})")
            } else {
                format!("self.{fname}.clone()")
            });
        }
        let (Some(lbl), Some(act)) = (label, action) else {
            return Err("aace.app_view/input-needs-value-and-action".to_owned());
        };
        let input_type = props
            .get("type")
            .and_then(|v| v.as_deref())
            .unwrap_or("\"text\"");
        if !matches!(input_type, "\"password\"" | "\"text\"") {
            return Err(format!("aace.app_view/unsupported-input-type: {input_type}"));
        }
        let password = input_type == "\"password\"";
        if password {
            let Some(ref fname) = field else {
                return Err("aace.app_view/password-needs-field".to_owned());
            };
            if self.schema.fields.get(fname).map(|s| s.as_str()) != Some("String") {
                return Err("aace.app_view/password-needs-string-field".to_owned());
            }
            self.sensitive.insert(
                fname.clone(),
                act.strip_prefix("AppMsg::").unwrap_or(&act).to_owned(),
            );
        }
        let placeholder = props
            .get("placeholder")
            .and_then(|v| v.as_deref())
            .unwrap_or("\"\"");
        let extra = if kind == "textarea" {
            if password {
                return Err("aace.app_view/password-not-for-textarea".to_owned());
            }
            let fname = field.as_deref().unwrap_or("");
            format!(".controlled(\"{fname}\".into())")
        } else if password {
            ".password()".to_owned()
        } else {
            String::new()
        };
        if kind == "textarea" && style.is_empty() {
            let w = format!(
                "View::{kind}({placeholder}).value({lbl}){extra}.on_text({act}).height(80).style(\"text-foreground placeholder-muted-foreground\")"
            );
            return Ok(format!(
                "View::container({w}.build()).style(\"w-full p-2 rounded-lg border border-border\").build()"
            ));
        }
        Ok(format!(
            "View::{kind}({placeholder}).value({lbl}){extra}{style}.on_text({act}).build()"
        ))
    }

    fn emit_svg(&mut self) -> Result<String, String> {
        let mut args: Vec<String> = Vec::new();
        let mut parse_tag = |this: &mut Self, name: &str| -> Result<(String, Option<String>), String> {
            let mut text = format!(
                "<{name}{}",
                if name == "svg" {
                    " xmlns=\"http://www.w3.org/2000/svg\""
                } else {
                    ""
                }
            );
            let mut seen = HashSet::new();
            let mut classes: Option<String> = None;
            this.r.take(Some("("))?;
            while !this.r.accept(")") {
                let mut key = this.r.name()?;
                while this.r.accept("-") {
                    key.push('-');
                    key.push_str(&this.r.name()?);
                }
                let ok_attr = match name {
                    "svg" => matches!(key.as_str(), "viewBox" | "style"),
                    "circle" => matches!(
                        key.as_str(),
                        "stroke" | "stroke-width" | "stroke-linecap" | "transform" | "fill" | "cx" | "cy" | "r"
                    ),
                    _ => matches!(
                        key.as_str(),
                        "stroke" | "stroke-width" | "stroke-linecap" | "transform" | "fill" | "x1" | "x2" | "y1" | "y2"
                    ),
                };
                if !ok_attr || !seen.insert(key.clone()) {
                    return Err(format!("aace.app_view/bad-svg-attr: {name}.{key}"));
                }
                this.r.take(Some(":"))?;
                if key == "style" {
                    classes = Some(this.style()?);
                } else if this.r.accept(".") {
                    let field = this.r.name()?;
                    if this.schema.fields.get(&field).map(|s| s.as_str()) != Some("String") {
                        return Err("aace.app_view/svg-attr-needs-string".to_owned());
                    }
                    text.push_str(&format!(" {key}=\"{{}}\""));
                    args.push(format!(
                        "self.{field}.replace(\"&\",\"&amp;\").replace(\"<\",\"&lt;\").replace(\">\",\"&gt;\").replace(\"\\\"\",\"&quot;\")"
                    ));
                } else {
                    let raw = this.r.take(None)?;
                    if !is_quoted_str(&raw) {
                        return Err("aace.app_view/svg-attr-must-be-quoted".to_owned());
                    }
                    let decoded: String = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
                    let esc = html_escape(&decoded).replace('{', "{{").replace('}', "}}");
                    text.push_str(&format!(" {key}=\"{esc}\""));
                }
                if this.r.peek() != ")" {
                    this.r.take(Some(","))?;
                }
            }
            Ok((text, classes))
        };

        let (mut doc, classes) = parse_tag(self, "svg")?;
        doc.push('>');
        self.r.take(Some("{"))?;
        while !self.r.accept("}") {
            let child = self.r.name()?;
            if !matches!(child.as_str(), "circle" | "line") {
                return Err(format!("aace.app_view/unsupported-svg: {child}"));
            }
            *self.counts.entry(child.clone()).or_insert(0) += 1;
            let (elem, _) = parse_tag(self, &child)?;
            self.r.take(Some("{"))?;
            self.r.take(Some("}"))?;
            doc.push_str(&elem);
            doc.push_str("/>");
        }
        let mut fmt_args = vec![rust_quote(&format!("svgdoc:{doc}</svg>"))];
        fmt_args.extend(args);
        let src = format!("format!({})", fmt_args.join(", "));
        Ok(match classes {
            Some(c) => format!("View::image_styled({src}, {c})"),
            None => format!("View::image({src})"),
        })
    }

    fn node(&mut self, parent: Option<&str>) -> Result<String, String> {
        let kind = self.r.take(None)?;
        *self.counts.entry(kind.clone()).or_insert(0) += 1;
        if kind == "svg" {
            return self.emit_svg();
        }
        if kind == "scroll" {
            self.r.take(Some("("))?;
            let mut style_prop: Option<String> = None;
            let mut axis = "y".to_owned();
            while !self.r.accept(")") {
                let k = self.r.name()?;
                self.r.take(Some(":"))?;
                match k.as_str() {
                    "style" => style_prop = Some(self.style()?),
                    "axis" => {
                        let raw = self.r.take(None)?;
                        axis = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
                    }
                    other => return Err(format!("aace.app_view/unsupported-scroll-prop: {other}")),
                }
                if self.r.peek() != ")" {
                    self.r.take(Some(","))?;
                }
            }
            if !matches!(axis.as_str(), "x" | "y" | "both") {
                return Err(format!("aace.app_view/unsupported-scroll-axis: {axis}"));
            }
            let st = style_prop
                .map(|s| format!(".style({s})"))
                .unwrap_or_default();
            let child = self.branch(Some("col"))?;
            return Ok(format!(
                "View::scrollable({child}).axes(auto_ui_runtime::ui::scroll::ScrollAxes::{}){st}.build()",
                axis.to_ascii_uppercase()
            ));
        }
        if kind == "if" {
            let cond = self.condition()?;
            let yes = self.branch(parent)?;
            let no = if self.r.accept("else") {
                if self.r.peek() == "if" {
                    self.node(parent)?
                } else {
                    self.branch(parent)?
                }
            } else {
                "View::Empty".to_owned()
            };
            return Ok(format!("if {cond} {{ {yes} }} else {{ {no} }}"));
        }
        if kind == "spacer" || kind == "divider" {
            let cls = if kind == "spacer" {
                "flex-1"
            } else {
                "w-full h-1 bg-gray-200"
            };
            return Ok(format!("View::container(View::Empty).style(\"{cls}\").build()"));
        }
        if !is_text_kind(&kind)
            && !matches!(
                kind.as_str(),
                "button" | "image" | "progress" | "avatar" | "input" | "textarea" | "row" | "col" | "grid" | "grid-item"
            )
        {
            return Err(format!("aace.app_view/unsupported-widget: {kind}"));
        }

        let mut children: Vec<String> = Vec::new();
        let mut props: BTreeMap<String, Option<String>> = BTreeMap::new();
        let mut label: Option<String> = None;

        if kind == "progress" {
            for t in ["(", "value", ":", "."] {
                self.r.take(Some(t))?;
            }
            let field = self.r.name()?;
            if !matches!(self.schema.fields.get(&field).map(|s| s.as_str()), Some("i32" | "f64")) {
                return Err("aace.app_view/progress-needs-numeric".to_owned());
            }
            for t in [",", "max", ":"] {
                self.r.take(Some(t))?;
            }
            let max_s = self.r.take(None)?;
            let max_v: i64 = max_s
                .parse()
                .map_err(|_| "aace.app_view/progress-needs-positive-max".to_owned())?;
            if max_v < 1 {
                return Err("aace.app_view/progress-needs-positive-max".to_owned());
            }
            self.r.take(Some(")"))?;
            label = Some(format!("self.{field} as f32 / {max_v}_f32"));
        } else if kind == "image" {
            self.r.take(Some("("))?;
            self.r.take(Some("src"))?;
            self.r.take(Some(":"))?;
            label = Some(self.label()?);
            self.r.take(Some(")"))?;
        } else if matches!(kind.as_str(), "input" | "textarea") && self.r.accept("(") {
            self.r.take(Some("value"))?;
            self.r.take(Some(":"))?;
            self.r.take(Some("."))?;
            props.insert("value".to_owned(), Some(self.r.name()?));
            self.r.take(Some(")"))?;
        } else if is_text_kind(&kind)
            || kind == "button"
            || (kind == "input" && self.r.peek() != "{")
        {
            label = Some(self.label()?);
        }

        if is_text_kind(&kind) && self.r.peek() != "{" {
            return Ok(format!("View::text({})", label.unwrap()));
        }

        self.r.take(Some("{"))?;
        while !self.r.accept("}") {
            if allowed_prop(&kind, self.r.peek()) {
                let pname = self.r.take(None)?;
                self.r.take(Some(":"))?;
                let val: Option<String> = match pname.as_str() {
                    "style" => Some(self.style()?),
                    "onclick" => self.action(false)?,
                    "oninput" | "onchange" => self.action(true)?,
                    "value" => {
                        if label.is_some() {
                            return Err("aace.app_view/dup-input-value".to_owned());
                        }
                        self.r.take(Some("."))?;
                        Some(self.r.name()?)
                    }
                    "selectable" => Some(format_literal(&self.r.take(None)?, "bool")?),
                    "cols" | "gap" => {
                        let n: i64 = self.r.take(None)?.parse().map_err(|e| format!("{e}"))?;
                        Some(n.to_string())
                    }
                    _ => {
                        let decoded: String =
                            serde_json::from_str(&self.r.take(None)?).map_err(|e| e.to_string())?;
                        Some(rust_quote(&decoded))
                    }
                };
                if pname != "style" || props.get(&pname) != Some(&val) {
                    if props.insert(pname.clone(), val).is_some() {
                        return Err(format!("aace.app_view/dup-prop: {pname}"));
                    }
                }
                self.r.accept(",");
            } else if self.r.peek() == "for" {
                children.push(self.table(&kind)?);
            } else if matches!(kind.as_str(), "col" | "row" | "grid" | "grid-item") {
                children.push(self.node(Some(&kind))?);
            } else {
                return Err(format!(
                    "aace.app_view/unknown-prop: {kind} -> {}",
                    self.r.peek()
                ));
            }
        }

        if kind == "grid" && !props.contains_key("cols") {
            return Err("aace.app_view/grid-missing-cols".to_owned());
        }
        if kind == "grid-item" {
            if parent != Some("grid") || children.len() != 1 {
                return Err("aace.app_view/grid-item-needs-1-child".to_owned());
            }
            return Ok(children.pop().unwrap());
        }

        let style_prop = props.get("style").and_then(|v| v.clone());
        let mut style = style_prop
            .as_ref()
            .map(|s| format!(".style({s})"))
            .unwrap_or_default();

        if is_text_kind(&kind) {
            let lbl = label.unwrap();
            let mut classes = style_prop;
            let mut box_toks: Vec<String> = Vec::new();
            let re_box = Regex::new(r"^(?:bg-|border|rounded|shadow|[pm][trblxy]?-)").unwrap();
            if let Some(ref c) = classes {
                if is_quoted_str(c) {
                    let raw: String = serde_json::from_str(c).unwrap_or_default();
                    let toks: Vec<&str> = raw.split_whitespace().collect();
                    if toks.iter().any(|t| t.starts_with("bg-")) {
                        let mut text_toks = Vec::new();
                        for t in toks {
                            if re_box.is_match(t) {
                                box_toks.push(t.to_owned());
                            } else {
                                text_toks.push(t);
                            }
                        }
                        classes = Some(rust_quote(&text_toks.join(" ")));
                    }
                }
            }
            let mut text_expr = match classes {
                Some(c) => format!("crate::display_text({lbl}, {c})"),
                None => format!("View::text({lbl})"),
            };
            if let Some(Some(sel)) = props.get("selectable") {
                text_expr.push_str(&format!(".with_selectable({sel})"));
            }
            if !box_toks.is_empty() {
                return Ok(format!(
                    "View::container({text_expr}).style({}).build()",
                    rust_quote(&box_toks.join(" "))
                ));
            }
            return Ok(text_expr);
        }

        if kind == "image" {
            let lbl = label.unwrap();
            return Ok(match style_prop {
                Some(s) => format!("View::image_styled({lbl}, {s})"),
                None => format!("View::image({lbl})"),
            });
        }
        if kind == "progress" {
            let lbl = label.unwrap();
            return Ok(match style_prop {
                Some(s) => format!("View::progress_bar_styled({lbl}, {s})"),
                None => format!("View::progress_bar({lbl})"),
            });
        }
        if kind == "avatar" {
            return Ok(format!("View::container(View::Empty){style}.build()"));
        }
        if kind == "button" {
            if props.contains_key("variant") || props.contains_key("size") {
                let variant = props
                    .get("variant")
                    .and_then(|v| v.as_deref())
                    .unwrap_or("\"\"");
                let size = props
                    .get("size")
                    .and_then(|v| v.as_deref())
                    .unwrap_or("\"\"");
                let defaults = format!(
                    "auto_ui_runtime::ui::style::base_defaults::button_default({variant}, {size})"
                );
                let classes = style_prop.as_deref().unwrap_or("\"\"");
                style = format!(".style(&format!(\"{{}} {{}}\", {defaults}, {classes}))");
            }
            let onclick = match props.get("onclick").and_then(|v| v.clone()) {
                Some(o) => o,
                None => {
                    if !self.synthetic.contains_key("__NoAction") {
                        self.new_message("__NoAction", Vec::new())?;
                    }
                    "AppMsg::__NoAction".to_owned()
                }
            };
            return Ok(format!(
                "View::button({}){style}.on_click(|_| {onclick}).build()",
                label.unwrap()
            ));
        }
        if kind == "input" || kind == "textarea" {
            return self.emit_input(&kind, &props, label, &style);
        }
        if children.iter().any(|c| c.starts_with("for ")) {
            let body: String = children
                .into_iter()
                .map(|c| {
                    if c.starts_with("for ") {
                        c
                    } else {
                        format!("builder = builder.child({c});")
                    }
                })
                .collect();
            return Ok(format!(
                "{{ let mut builder = View::{kind}(){style}; {body} builder.build().with_overflow_scroll() }}"
            ));
        }
        let content: String = children
            .into_iter()
            .map(|c| format!(".child({c})"))
            .collect();
        if kind == "grid" {
            let cols = props["cols"].as_deref().unwrap();
            let gap = props
                .get("gap")
                .and_then(|v| v.as_deref())
                .unwrap_or("0");
            return Ok(format!(
                "View::grid().cols({cols}).spacing({gap}){content}{style}.build()"
            ));
        }
        Ok(format!(
            "View::{kind}(){style}{content}.build().with_overflow_scroll()"
        ))
    }

    fn emit_root(&mut self) -> Result<String, String> {
        let prev_grids = self.counts.get("grid").copied().unwrap_or(0);
        let widget = self.node(None)?;
        if !self.r.peek().is_empty() {
            return Err("aace.app_view/multiple-roots".to_owned());
        }
        if self.counts.get("grid").copied().unwrap_or(0) == prev_grids {
            Ok(widget)
        } else {
            Ok(format!(
                "View::center(View::scrollable({widget}).build()).style(\"w-full h-full bg-muted\").build()"
            ))
        }
    }
}

fn collect_exported_signatures(package: &Value) -> Result<HashMap<String, (Vec<String>, String)>, String> {
    let modules = package["modules"]
        .as_object()
        .ok_or("aace.app_view/missing-modules")?;
    let entry_mod = package["entry_module"]
        .as_str()
        .ok_or("aace.app_view/missing-entry-module")?;
    let imports = modules[entry_mod]["imports"]
        .as_object()
        .ok_or("aace.app_view/missing-imports")?;
    let re_sig = Regex::new(r"^(?:pub\s+)?fn\s+\w+\s*\(([^)]*)\)\s*(\w+)$").unwrap();
    let mut result = HashMap::new();
    for (mod_name, names_val) in imports {
        if matches!(mod_name.as_str(), "themes.themes" | "stylekit.styles") {
            continue;
        }
        let names: HashSet<&str> = names_val
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        if let Some(decls) = modules[mod_name]["declarations"].as_array() {
            for item in decls {
                let name = item["name"].as_str().unwrap_or("");
                if item["kind"].as_str() != Some("fn") || !names.contains(name) {
                    continue;
                }
                let sig = item["signature"].as_str().unwrap_or("");
                let cap = re_sig
                    .captures(sig)
                    .ok_or_else(|| format!("aace.app_view/bad-exported-sig: {name}"))?;
                let mut args = Vec::new();
                for arg in cap[1].split(',') {
                    let arg = arg.trim();
                    if arg.is_empty() {
                        continue;
                    }
                    let ty_tok = arg.split_whitespace().nth(1).ok_or("bad param")?;
                    args.push(map_type(ty_tok)?.to_owned());
                }
                result.insert(name.to_owned(), (args, map_type(&cap[2])?.to_owned()));
            }
        }
    }
    Ok(result)
}

pub(crate) fn resolve_style_recipes(
    styles: &BTreeMap<String, String>,
    package: &Value,
) -> Result<BTreeMap<String, String>, String> {
    let entry_mod = package["entry_module"].as_str().unwrap_or("app");
    let imports = package["modules"][entry_mod]["imports"].as_object();
    let mut recipes: HashMap<String, (HashMap<String, String>, String)> = HashMap::new();
    if let Some(style_imps) = imports
        .and_then(|m| m.get("stylekit.styles"))
        .and_then(|v| v.as_array())
    {
        let wanted: HashSet<&str> = style_imps.iter().filter_map(|v| v.as_str()).collect();
        let sk_mod = &package["dependencies"]["stylekit"]["modules"]["styles"];
        let data = std::fs::read(sk_mod["path"].as_str().unwrap()).map_err(|e| e.to_string())?;
        if sha256_bytes_hex(&data) != sk_mod["sha256"].as_str().unwrap_or("") {
            return Err("aace.app_view/style-dep-changed".to_owned());
        }
        for item in sk_mod["declarations"].as_array().unwrap() {
            let name = item["name"].as_str().unwrap_or("");
            if item["kind"].as_str() != Some("style")
                || item["public"].as_bool() != Some(true)
                || !wanted.contains(name)
            {
                continue;
            }
            let st = item["start"].as_u64().unwrap() as usize;
            let en = item["end"].as_u64().unwrap() as usize;
            let slice = std::str::from_utf8(&data[st..en]).map_err(|e| e.to_string())?;
            let mut r = ViewReader::from_text(slice)?;
            for w in ["pub", "style", name] {
                r.take(Some(w))?;
            }
            let mut defs = HashMap::new();
            if r.accept("(") {
                while !r.accept(")") {
                    let k = r.name()?;
                    for t in [":", "str", "="] {
                        r.take(Some(t))?;
                    }
                    let v: String = serde_json::from_str(&r.take(None)?).map_err(|e| e.to_string())?;
                    defs.insert(k, v);
                    if r.peek() != ")" {
                        r.take(Some(","))?;
                    }
                }
            }
            r.take(Some("="))?;
            let template: String = serde_json::from_str(&r.take(None)?).map_err(|e| e.to_string())?;
            if !r.peek().is_empty() {
                return Err(format!("aace.app_view/bad-style-recipe: {name}"));
            }
            recipes.insert(name.to_owned(), (defs, template));
        }
    }

    let re_param = Regex::new(r"\{(\w+)\}").unwrap();
    let mut out = BTreeMap::new();
    for (name, val) in styles {
        if is_quoted_str(val) {
            out.insert(name.clone(), val.clone());
            continue;
        }
        let mut r = ViewReader::from_text(val)?;
        let recipe = r.name()?;
        let (defs, tmpl) = recipes
            .get(&recipe)
            .ok_or_else(|| format!("aace.app_view/unknown-recipe: {recipe}"))?;
        let mut params = defs.clone();
        if r.accept("(") {
            while !r.accept(")") {
                let k = r.name()?;
                if !defs.contains_key(&k) {
                    return Err(format!("aace.app_view/unknown-style-arg: {k}"));
                }
                r.take(Some(":"))?;
                let v: String = serde_json::from_str(&r.take(None)?).map_err(|e| e.to_string())?;
                params.insert(k, v);
                if r.peek() != ")" {
                    r.take(Some(","))?;
                }
            }
        }
        if !r.peek().is_empty() {
            return Err(format!("aace.app_view/unexpected-style-arg: {}", r.peek()));
        }
        let expanded = re_param.replace_all(tmpl, |c: &regex::Captures| {
            params.get(&c[1]).cloned().unwrap_or_default()
        });
        out.insert(name.clone(), rust_quote(&expanded));
    }
    Ok(out)
}

/// Emit the Rust `Component` implementation + view inventory JSON for a non-Store widget.
pub fn emit_non_store_view(source: &str, package: &Value) -> Result<(String, Value), String> {
    let funcs = collect_exported_signatures(package)?;
    let mut schema = parse_schema(source, &funcs)?;

    let mut design = ViewReader::from_text(&extract_section(source, "design", false)?)?;
    design.take(Some("theme"))?;
    design.take(Some(":"))?;
    let (dynamic, family) = if design.accept(".") {
        let dyn_name = design.name()?;
        if schema.fields.get(&dyn_name).map(|s| s.as_str()) != Some("String") {
            return Err("aace.app_view/theme-field-not-string".to_owned());
        }
        let def_str = schema.defaults[&dyn_name]
            .strip_suffix(".to_string()")
            .unwrap_or(&schema.defaults[&dyn_name]);
        let fam: String = serde_json::from_str(def_str).map_err(|e| e.to_string())?;
        (Some(dyn_name), fam)
    } else {
        let fam: String = serde_json::from_str(&design.take(None)?).map_err(|e| e.to_string())?;
        (None, fam)
    };

    let entry_mod = package["entry_module"].as_str().unwrap_or("app");
    let theme_imps: Vec<&str> = package["modules"][entry_mod]["imports"]
        .get("themes.themes")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    if !theme_imps.contains(&family.as_str()) {
        return Err(format!("aace.app_view/undeclared-theme: {family:?}"));
    }

    design.take(Some("mode"))?;
    design.take(Some(":"))?;
    enum DarkMode {
        Static(bool),
        Field(String),
    }
    let dark = if matches!(design.peek(), "\"dark\"" | "\"light\"") {
        let is_dark = design.take(None)? == "\"dark\"";
        if !design.peek().is_empty() {
            return Err("aace.app_view/invalid-design-mode".to_owned());
        }
        DarkMode::Static(is_dark)
    } else {
        design.take(Some("if"))?;
        design.take(Some("."))?;
        let dfield = design.name()?;
        for t in ["{", "\"dark\"", "}", "else", "{", "\"light\"", "}"] {
            design.take(Some(t))?;
        }
        if !design.peek().is_empty()
            || schema.fields.get(&dfield).map(|s| s.as_str()) != Some("bool")
        {
            return Err("aace.app_view/invalid-design-mode".to_owned());
        }
        DarkMode::Field(dfield)
    };

    let raw_styles = schema.styles.clone();
    schema.styles = resolve_style_recipes(&raw_styles, package)?;

    let mut layout = LayoutEmitter::new(source, &schema)?;
    let view = layout.emit_root()?;

    let re_named = Regex::new(r"(?m)^    view\s+(\w+)\s*\{").unwrap();
    for cap in re_named.captures_iter(source) {
        let nname = cap[1].to_owned();
        layout.r = ViewReader::from_text(&extract_section(source, &format!(r"view\s+{nname}"), false)?)?;
        let nview = layout.emit_root()?;
        layout.named.insert(nname, nview);
    }

    // Build Component code
    let mut all_msgs = schema.messages.clone();
    for (k, v) in &layout.synthetic {
        all_msgs.insert(k.clone(), v.clone());
    }
    let mut variants = Vec::new();
    let mut routes = Vec::new();
    for (name, args) in &all_msgs {
        let en = format!("AppMsg::{name}");
        if args.is_empty() {
            variants.push(format!("{name},"));
            routes.push(format!("\"{name}\" => {{ self.on({en}); true }},"));
        } else if args.as_slice() == ["String"] {
            variants.push(format!("{name}(String),"));
            routes.push(format!(
                "\"{name}\" => {{ let Some(value) = arg else {{return false}}; self.on({en}(value.to_string())); true }},"
            ));
        } else if args.len() > 1 {
            variants.push(format!("{name}({}),", args.join(", ")));
            let types = args.join(", ");
            let names: Vec<String> = (0..args.len()).map(|i| format!("v{i}")).collect();
            let njoin = names.join(", ");
            routes.push(format!(
                "\"{name}\" => {{ let Some(({njoin})) = arg.and_then(|s| serde_json::from_str::<({types})>(s).ok()) else {{ return false }}; self.on({en}({njoin})); true }},"
            ));
        } else {
            variants.push(format!("{name}({}),", args[0]));
            routes.push(format!(
                "\"{name}\" => {{ let Some(value) = arg.and_then(|v| v.parse().ok()) else {{return false}}; self.on({en}(value)); true }},"
            ));
        }
    }

    let mut snap = Vec::new();
    for field in &schema.field_order {
        if layout.sensitive.contains_key(field) {
            continue;
        }
        let ty = &schema.fields[field];
        if ty.starts_with("Vec<") {
            snap.push(format!(
                "m.insert(\"{field}\".to_string(), Value::str(&serde_json::to_string(&self.{field}).unwrap()));"
            ));
            continue;
        }
        let (case, suf) = match ty.as_str() {
            "String" => ("str", ".as_str()"),
            "i32" => ("Int", ""),
            "bool" => ("Bool", ""),
            "f64" => ("Float", ""),
            other => return Err(format!("aace.app_view/bad-snap-ty: {other}")),
        };
        snap.push(format!(
            "m.insert(\"{field}\".to_string(), Value::{case}(self.{field}{suf}));"
        ));
    }

    let fields_rs: Vec<String> = schema
        .field_order
        .iter()
        .map(|k| format!("pub {k}: {},", schema.fields[k]))
        .collect();
    let is_static = schema.messages.is_empty()
        && layout.synthetic.keys().all(|k| k == "__NoAction");
    let defaults_rs: Vec<String> = schema
        .field_order
        .iter()
        .map(|k| {
            if is_static {
                format!("{k}: Default::default(),")
            } else {
                format!("{k}: {},", schema.defaults[k])
            }
        })
        .collect();

    // Number editor support for f64 inline inputs
    let num_bindings: Vec<(&String, &String)> = layout
        .inline_inputs
        .iter()
        .filter(|(f, _)| schema.fields.get(*f).map(|s| s.as_str()) == Some("f64"))
        .collect();
    let (editor_field, editor_init, editor_methods, editor_before) = if num_bindings.is_empty() {
        (String::new(), String::new(), String::new(), String::new())
    } else {
        let arms: Vec<String> = num_bindings
            .iter()
            .map(|(f, m)| format!("AppMsg::{m}(s) => Some((\"{f}\", s.clone())),"))
            .collect();
        (
            "#[serde(skip)]\n    __editing: Option<(&'static str, String)>,".to_owned(),
            "__editing: None,".to_owned(),
            "fn __number_text(&self, field: &str, number: f64) -> String {\n        match &self.__editing {\n            Some((name, text)) if *name == field => text.clone(),\n            _ => number.to_string(),\n        }\n    }".to_owned(),
            format!(
                "self.__editing = match &msg {{\n            {}\n            _ => None,\n        }};\n        if let Some((_, text)) = &self.__editing {{\n            if !text.parse::<f64>().is_ok_and(f64::is_finite) {{\n                if crate::tracing() {{ crate::record_event(&msg, self); }}\n                return;\n            }}\n        }}",
                arms.join("\n")
            ),
        )
    };

    let init_rs = if schema.messages.contains_key("Init") {
        "app.on(AppMsg::Init);"
    } else {
        "app.__apply_design();\n        if crate::tracing() { crate::record_initial(&app); }"
    };
    let key_map: Vec<String> = schema
        .keys
        .iter()
        .map(|(k, m)| format!("({}.to_owned(), \".{m}\".to_owned()),", rust_quote(k)))
        .collect();
    let keys_rs: Vec<String> = schema
        .keys
        .iter()
        .map(|(k, m)| format!("{} => Some(AppMsg::{m}),", rust_quote(k)))
        .collect();
    let cache_rs: Vec<String> = schema
        .getter_order
        .iter()
        .map(|n| format!("{n}: std::cell::OnceCell<{}>,", schema.getters[n].1))
        .collect();
    let getters_rs: Vec<String> = schema
        .getter_order
        .iter()
        .map(|n| {
            let (ref code, ref ty) = schema.getters[n];
            format!("pub fn {n}(&self) -> {ty} {{ self.projections.{n}.get_or_init(|| {code}).clone() }}")
        })
        .collect();
    let tick_rs = if schema.messages.get("Tick").map(|v| v.as_slice()) == Some(&[])
        && schema.fields.get("interval").map(|s| s.as_str()) == Some("i32")
    {
        "fn tick_msg(&self) -> Option<Self::Msg> { Some(AppMsg::Tick) }\n    fn tick_interval_ms(&self) -> Option<u32> {\n        u32::try_from(self.interval).ok().filter(|ms| *ms > 0)\n    }\n    "
    } else {
        ""
    };
    let named_rs: String = layout
        .named
        .iter()
        .map(|(k, v)| format!("    pub fn view_{k}(&self) -> View<AppMsg> {{ {v} }}\n"))
        .collect();

    let accent = if schema.fields.get("accent_color").map(|s| s.as_str()) == Some("String") {
        "theme::set_accent_name(&self.accent_color);"
    } else {
        ""
    };
    let dark_expr = match &dark {
        DarkMode::Static(true) => "true".to_owned(),
        DarkMode::Static(false) => "false".to_owned(),
        DarkMode::Field(f) => format!("self.{f}"),
    };
    let apply_design = match &dynamic {
        Some(dyn_f) => format!(
            "if theme::theme_name() != self.{dyn_f} || theme::dark_mode() != {dark_expr} {{\n            if let Some(tree) = theme::lookup_theme_tree(&self.{dyn_f}) {{\n                let _ = theme::publish_design_candidate(\n                    Some(theme::ThemeCandidate::Tree(tree)), Some({dark_expr}));\n            }}\n        }}"
        ),
        None => format!("theme::set_dark_mode({dark_expr});"),
    };
    let design_rs = format!(
        "fn __apply_design(&self) {{\n        use auto_ui_runtime::ui::style::theme;\n        {apply_design}\n        {accent}\n    }}"
    );

    let sens_fields: Vec<&String> = layout.sensitive.keys().collect();
    let sens_msgs: Vec<&String> = layout.sensitive.values().collect();
    let static_init = if is_static {
        "assert!(app.__init_fields());"
    } else {
        ""
    };

    let component_rs = format!(
        r#"
use auto_ui_runtime::ui::{{Component, View}};
pub const SENSITIVE_FIELDS: &[&str] = &{sens_fields_json};
pub const SENSITIVE_MESSAGES: &[&str] = &{sens_msgs_json};
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[allow(non_camel_case_types)]
pub enum AppMsg {{
    {variants_joined}
}}
#[derive(Clone, Debug, Default)]
struct ComputedValues {{
    {cache_joined}
}}
#[derive(Clone, Debug, serde::Serialize)]
pub struct App {{
    #[serde(skip)]
    projections: ComputedValues,
    {editor_field}
    {fields_joined}
}}
impl App {{
    pub const THEME: &'static str = {theme_q};
    pub fn __new_uninit() -> Self {{
        Self {{
            projections: ComputedValues::default(),
            {editor_init}
            {defaults_joined}
        }}
    }}
    pub fn new() -> Self {{
        let mut app = Self::__new_uninit();
        {static_init}
        {init_rs}
        app
    }}
    {editor_methods}
    {design_rs}
    {getters_joined}
{named_rs}}}
impl Default for App {{
    fn default() -> Self {{ Self::new() }}
}}
impl Component for App {{
    type Msg = AppMsg;
    {tick_rs}fn on(&mut self, msg: Self::Msg) {{
        {editor_before}
        let event = crate::tracing().then(|| msg.clone());
        if !self.handle(msg) {{
            crate::calculation_limit(self);
        }}
        self.projections = ComputedValues::default();
        self.__apply_design();
        if let Some(event) = event {{
            crate::record_event(&event, self);
        }}
    }}
    fn dispatch_named(&mut self, name: &str, arg: Option<&str>) -> bool {{
        match name {{
            {routes_joined}
            _ => false,
        }}
    }}
    fn key_bindings(&self) -> std::collections::HashMap<String, String> {{
        std::collections::HashMap::from([{key_map_joined}])
    }}
    fn key_message(&self, key: &str) -> Option<Self::Msg> {{
        match key {{
            {keys_joined}
            _ => None,
        }}
    }}
    fn state_snapshot(&self) -> std::collections::HashMap<String, auto_ui_runtime::ui::auto_val::Value> {{
        use auto_ui_runtime::ui::auto_val::Value;
        let mut m = std::collections::HashMap::new();
        {snap_joined}
        m
    }}
    fn view(&self) -> View<Self::Msg> {{
        auto_ui_runtime::ui::iced::renderer::retain_button_grids::<AppMsg>();
        {view}
    }}
}}
"#,
        sens_fields_json = serde_json::to_string(&sens_fields).unwrap(),
        sens_msgs_json = serde_json::to_string(&sens_msgs).unwrap(),
        variants_joined = variants.join("\n"),
        cache_joined = cache_rs.join("\n"),
        fields_joined = fields_rs.join("\n"),
        theme_q = rust_quote(&family),
        defaults_joined = defaults_rs.join("\n"),
        getters_joined = getters_rs.join("\n"),
        routes_joined = routes.join("\n"),
        key_map_joined = key_map.join("\n"),
        keys_joined = keys_rs.join("\n"),
        snap_joined = snap.join("\n"),
    );

    let dark_json = match dark {
        DarkMode::Static(b) => Value::Bool(b),
        DarkMode::Field(f) => Value::String(f),
    };
    let records_json: Map<String, Value> = schema
        .records
        .iter()
        .map(|(k, rows)| {
            let arr: Vec<Value> = rows
                .iter()
                .map(|r| {
                    let mut m = Map::new();
                    for (rk, rv) in r {
                        m.insert(rk.clone(), rv.clone());
                    }
                    Value::Object(m)
                })
                .collect();
            (k.clone(), Value::Array(arr))
        })
        .collect();
    let computed_json: Map<String, Value> = schema
        .getter_order
        .iter()
        .map(|k| (k.clone(), Value::String(schema.getters[k].1.clone())))
        .collect();
    let mut non_inferred_msgs = schema.messages.clone();
    for k in schema.inferred.keys() {
        non_inferred_msgs.remove(k);
    }
    let mut inv = json!({
        "controls": layout.counts,
        "inputs": layout.inputs.into_iter().collect::<Vec<_>>(),
        "records": records_json,
        "inline_inputs": layout.inline_inputs,
        "synthetic": layout.synthetic,
        "sensitive_fields": sens_fields,
        "theme_field": dynamic,
        "messages": if schema.inferred.is_empty() { json!(schema.messages) } else { json!(non_inferred_msgs) },
        "fields": schema.fields,
        "keys": schema.keys,
        "computed": computed_json,
        "styles": raw_styles,
        "resolved_styles": schema.styles,
        "theme": family,
        "dark_field": dark_json,
    });
    if !schema.inferred.is_empty() {
        inv.as_object_mut()
            .unwrap()
            .insert("inferred_messages".to_owned(), json!(schema.inferred));
    }
    Ok((component_rs, inv))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aace_pipeline::package::resolve_app_package;

    #[test]
    fn emits_counter_component_and_view_inventory() {
        let ui_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let pkg = resolve_app_package(ui_root, &ui_root.join("examples/ui/002-counter"))
            .expect("resolve 002-counter");
        let src = std::fs::read_to_string(pkg["entry"].as_str().unwrap()).expect("read entry");
        let (code, inv) = emit_non_store_view(&src, &pkg).expect("emit view");
        assert!(code.contains("impl Component for App"));
        assert!(code.contains("pub enum AppMsg"));
        assert_eq!(inv["theme"], "Auto");
        assert!(inv["controls"]["button"].as_u64().unwrap_or(0) >= 2);
    }
}
