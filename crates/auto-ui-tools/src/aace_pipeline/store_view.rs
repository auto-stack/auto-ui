//! Native Rust AACE Store view emitter (`Component` + `AppMsg` + `view()` + view inventory).
//!
//! Direct Rust port of `auto-ui/scripts/aace_store_view.py`.

use std::collections::{BTreeMap, HashMap, HashSet};

use regex::Regex;
use serde_json::{json, Value};

use crate::aace_pipeline::app_view::resolve_style_recipes;
use crate::aace_pipeline::package::{decode_store_string, lex_store, Lexeme, StoreReader};
use crate::aace_pipeline::rust_quote;
use crate::aace_pipeline::store_ir::{
    binary_op_code, parse_expression, to_snake_on, Expr, StoreProgram,
};

fn view_rust_type(ty: &str) -> &'static str {
    match ty {
        "int" => "i32",
        "str" | "Str" => "String",
        "bool" => "bool",
        "float" | "double" => "f64",
        "[]str" => "Vec<String>",
        "[]int" => "Vec<i32>",
        _ => "V",
    }
}

fn is_ident(s: &str) -> bool {
    !s.is_empty()
        && (s.as_bytes()[0].is_ascii_alphabetic() || s.as_bytes()[0] == b'_')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

#[derive(Clone)]
enum ScopeVal {
    Expr(String),
    Callback(String, Expr),
}

pub struct StoreLayout<'a> {
    p: &'a mut StoreProgram,
    async_reads: BTreeMap<String, String>,
    opt: bool,
    module: String,
    controls: BTreeMap<String, usize>,
    inputs: HashSet<String>,
    scope: HashMap<String, ScopeVal>,
    scope_ref: HashSet<String>,
    depth: usize,
    button_content: usize,
    inline_font: Option<String>,
    used: HashSet<String>,
    styles: HashMap<(String, String), String>,
    focus_inputs: BTreeMap<String, String>,
    pages: BTreeMap<String, String>,
    media_pages: HashSet<String>,
    has_no_action: bool,
    has_video: bool,
    sensitive_fields: Vec<String>,
    sensitive_messages: Vec<String>,
    slot_stack: Vec<String>,
    named_slots_stack: Vec<BTreeMap<String, String>>,
}

impl<'a> StoreLayout<'a> {
    pub fn new(
        p: &'a mut StoreProgram,
        async_reads: &[(String, String)],
        optimize: Option<bool>,
    ) -> Result<Self, String> {
        let opt = optimize.unwrap_or_else(|| {
            std::env::var("AACE_STORE_VIEW_OPT")
                .map(|v| v != "0")
                .unwrap_or(true)
        });
        let mut styles: HashMap<(String, String), String> = HashMap::new();
        for ((m, name), tokens) in &p.recipes {
            if tokens.len() != 1 || !tokens[0].text.starts_with('"') {
                return Err(format!("aace.store_view/invalid style {name}"));
            }
            styles.insert((m.clone(), name.clone()), tokens[0].text.clone());
        }
        if let Some(mods) = p.package.get("modules").and_then(|v| v.as_object()) {
            for (m, item) in mods {
                if let Some(imps) = item
                    .get("imports")
                    .and_then(|v| v.get("stylekit.styles"))
                    .and_then(|v| v.as_array())
                {
                    let map: BTreeMap<String, String> = imps
                        .iter()
                        .filter_map(|v| v.as_str().map(|s| (s.to_owned(), s.to_owned())))
                        .collect();
                    if !map.is_empty() {
                        let mut pkg_copy = p.package.clone();
                        pkg_copy["entry_module"] = Value::String(m.clone());
                        let resolved = resolve_style_recipes(&map, &pkg_copy)?;
                        for (k, v) in resolved {
                            styles.insert((m.clone(), k), v);
                        }
                    }
                }
            }
        }
        let entry = p.entry.clone();
        Ok(Self {
            p,
            async_reads: async_reads.iter().cloned().collect(),
            opt,
            module: entry,
            controls: BTreeMap::new(),
            inputs: HashSet::new(),
            scope: HashMap::new(),
            scope_ref: HashSet::new(),
            depth: 0,
            button_content: 0,
            inline_font: None,
            used: HashSet::new(),
            styles,
            focus_inputs: BTreeMap::new(),
            pages: BTreeMap::new(),
            media_pages: HashSet::new(),
            has_no_action: false,
            has_video: false,
            sensitive_fields: Vec::new(),
            sensitive_messages: Vec::new(),
            slot_stack: Vec::new(),
            named_slots_stack: Vec::new(),
        })
    }

    fn no_action(&mut self) -> &'static str {
        self.has_no_action = true;
        "AppMsg::__NoAction"
    }

    fn field_key(&self, node: &Expr) -> Result<String, String> {
        let key = match node {
            Expr::Model(fname) => {
                let k = self.p.name(&self.module, fname);
                if self.p.field_idx.contains_key(&k) {
                    k
                } else {
                    self.p.resolve_store_field(&self.module, fname)?
                }
            }
            Expr::Member(owner, fname)
                if matches!(owner.as_ref(), Expr::Model(s) if s == "store") =>
            {
                self.p.resolve_store_field(&self.module, fname)?
            }
            _ => return Err(format!("aace.store_view/expected a model binding {node:?}")),
        };
        if !self.p.field_idx.contains_key(&key) {
            return Err(format!("aace.store_view/unknown field {key}"));
        }
        Ok(key)
    }

    fn is_borrowed_path(&self, node: &Expr) -> bool {
        match node {
            Expr::Id(n) => self.scope_ref.contains(n),
            Expr::Model(n) => {
                if self.scope.contains_key(n) {
                    return self.scope_ref.contains(n);
                }
                if self.p.computed.contains_key(&(self.module.clone(), n.clone())) {
                    return false;
                }
                true
            }
            Expr::Member(owner, _)
                if matches!(owner.as_ref(), Expr::Model(s) if s == "store") =>
            {
                true
            }
            Expr::Member(base, _) | Expr::Index(base, _) => self.is_borrowed_path(base),
            _ => false,
        }
    }

    fn expr_ref(&self, node: &Expr) -> Result<String, String> {
        if !self.opt {
            return Ok(format!("&({})", self.expr(node)?));
        }
        match node {
            Expr::Id(n) if self.scope_ref.contains(n) => Ok(n.clone()),
            Expr::Model(n) if self.scope_ref.contains(n) => Ok(n.clone()),
            Expr::Model(n)
                if !self.scope.contains_key(n)
                    && self
                        .p
                        .computed
                        .contains_key(&(self.module.clone(), n.clone())) =>
            {
                let toks = self.p.computed[&(self.module.clone(), n.clone())].clone();
                let mut r = StoreReader::new(toks);
                let parsed = self.read(&mut r)?;
                if !r.peek().is_empty() {
                    return Err(format!(
                        "aace.store_view/unparsed computed property {node:?}"
                    ));
                }
                self.expr_ref(&parsed)
            }
            Expr::Model(n) if !self.scope.contains_key(n) => {
                Ok(format!("&self.model[\"{}\"]", self.field_key(node)?))
            }
            Expr::Member(owner, _)
                if matches!(owner.as_ref(), Expr::Model(s) if s == "store") =>
            {
                Ok(format!("&self.model[\"{}\"]", self.field_key(node)?))
            }
            Expr::Member(base, m) if self.is_borrowed_path(base) => {
                Ok(format!("&({})[\"{m}\"]", self.expr_ref(base)?))
            }
            Expr::Index(base, idx) if self.is_borrowed_path(base) => Ok(format!(
                "lookup({}, {}).unwrap_or(&V::Null)",
                self.expr_ref(base)?,
                self.expr_ref(idx)?
            )),
            _ => Ok(format!("&({})", self.expr(node)?)),
        }
    }

    fn expr(&self, node: &Expr) -> Result<String, String> {
        match node {
            Expr::Lit(v) => {
                let lit = serde_json::to_string(v).unwrap_or_else(|_| "null".to_owned());
                Ok(format!("json!({lit})"))
            }
            Expr::Id(n) => match self.scope.get(n) {
                Some(ScopeVal::Expr(s)) => Ok(s.clone()),
                _ => Err(format!("aace.store_view/unknown scope id {n}")),
            },
            Expr::Model(n) if self.scope.contains_key(n) => match &self.scope[n] {
                ScopeVal::Expr(s) => Ok(s.clone()),
                _ => Err(format!("aace.store_view/callback used as expr {n}")),
            },
            Expr::Model(n)
                if self
                    .p
                    .computed
                    .contains_key(&(self.module.clone(), n.clone())) =>
            {
                let toks = self.p.computed[&(self.module.clone(), n.clone())].clone();
                let mut r = StoreReader::new(toks);
                let parsed = self.read(&mut r)?;
                if !r.peek().is_empty() {
                    return Err(format!(
                        "aace.store_view/unparsed computed property {node:?}"
                    ));
                }
                self.expr(&parsed)
            }
            Expr::Model(_) => Ok(format!("self.model[\"{}\"].clone()", self.field_key(node)?)),
            Expr::Member(owner, _)
                if matches!(owner.as_ref(), Expr::Model(s) if s == "store") =>
            {
                Ok(format!("self.model[\"{}\"].clone()", self.field_key(node)?))
            }
            Expr::Member(base, m) => Ok(format!("({})[\"{m}\"].clone()", self.expr_ref(base)?)),
            Expr::Index(base, idx) => Ok(format!(
                "lookup({}, {}).cloned().unwrap_or(V::Null)",
                self.expr_ref(base)?,
                self.expr_ref(idx)?
            )),
            Expr::Binary(op, lhs, rhs) => {
                if matches!(op.as_str(), "&&" | "||") {
                    Ok(format!(
                        "V::Bool({} {op} {})",
                        self.test(lhs)?,
                        self.test(rhs)?
                    ))
                } else {
                    let code = binary_op_code(op)
                        .ok_or_else(|| format!("aace.store_view/unknown binary op {op}"))?;
                    Ok(format!(
                        "binary({code},{},{}).unwrap()",
                        self.expr_ref(lhs)?,
                        self.expr_ref(rhs)?
                    ))
                }
            }
            Expr::Unary(op, inner) if op == "!" => Ok(format!("V::Bool(!{})", self.test(inner)?)),
            Expr::Unary(op, inner) if op == "-" => Ok(format!(
                "binary(29, &json!(0), {}).unwrap()",
                self.expr_ref(inner)?
            )),
            Expr::List(xs) => {
                let items: Vec<String> = xs
                    .iter()
                    .map(|x| self.expr(x))
                    .collect::<Result<_, _>>()?;
                Ok(format!("V::Array(vec![{}])", items.join(", ")))
            }
            Expr::Call(callee, args) => {
                if let Expr::Member(owner, m) = callee.as_ref() {
                    if matches!(owner.as_ref(), Expr::Id(s) if s == "Env")
                        && m == "track"
                        && args.is_empty()
                    {
                        return Ok("V::String(TRACK.to_owned())".to_owned());
                    }
                    if args.is_empty() {
                        match m.as_str() {
                            "len" => {
                                return Ok(format!(
                                    "V::from(size({}).unwrap())",
                                    self.expr_ref(owner)?
                                ));
                            }
                            "to_string" | "to_str" | "str" => {
                                return Ok(format!("V::String({})", self.string(owner)?));
                            }
                            "trim" => {
                                return Ok(format!(
                                    "V::String({}.trim().to_owned())",
                                    self.string(owner)?
                                ));
                            }
                            "lower" | "to_lower" => {
                                return Ok(format!(
                                    "V::String({}.to_lowercase())",
                                    self.string(owner)?
                                ));
                            }
                            "upper" | "to_upper" => {
                                return Ok(format!(
                                    "V::String({}.to_uppercase())",
                                    self.string(owner)?
                                ));
                            }
                            _ => {}
                        }
                    } else if args.len() == 1 {
                        match m.as_str() {
                            "contains" => {
                                return Ok(format!(
                                    "V::Bool({}.contains(&{}))",
                                    self.string(owner)?,
                                    self.string(&args[0])?
                                ));
                            }
                            "starts_with" => {
                                return Ok(format!(
                                    "V::Bool({}.starts_with(&{}))",
                                    self.string(owner)?,
                                    self.string(&args[0])?
                                ));
                            }
                            "ends_with" => {
                                return Ok(format!(
                                    "V::Bool({}.ends_with(&{}))",
                                    self.string(owner)?,
                                    self.string(&args[0])?
                                ));
                            }
                            _ => {}
                        }
                    }
                }
                if let Expr::Id(name) = callee.as_ref() {
                    let base_mod = self.p.base_module(&self.module).to_owned();
                    let mut owner = base_mod.clone();
                    if let Some(imps) = self
                        .p
                        .package
                        .get("modules")
                        .and_then(|m| m.get(&base_mod))
                        .and_then(|m| m.get("imports"))
                        .and_then(|v| v.as_object())
                    {
                        for (m, names_val) in imps {
                            if names_val
                                .as_array()
                                .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(name.as_str())))
                            {
                                owner = m.clone();
                                break;
                            }
                        }
                    }
                    if owner.contains('.') && self.p.package["modules"].get(&owner).is_none() {
                        owner = owner
                            .split_once('.')
                            .map(|(_, b)| b.to_owned())
                            .unwrap_or(owner);
                    }
                    let fi = *self
                        .p
                        .names
                        .get(&(owner.clone(), name.clone()))
                        .ok_or_else(|| format!("aace.store_view/unknown view query {owner}.{name}"))?;
                    let f = &self.p.functions[fi];
                    if f.result.is_empty() || f.handler || f.params.len() != args.len() {
                        return Err(format!("aace.store_view/invalid view query {name}"));
                    }
                    let eval_args: Vec<String> = args
                        .iter()
                        .map(|a| self.expr(a))
                        .collect::<Result<_, _>>()?;
                    return Ok(format!(
                        "self.query_{}(vec![{}])",
                        f.symbol,
                        eval_args.join(", ")
                    ));
                }
                Err(format!("aace.store_view/unsupported view expression {node:?}"))
            }
            Expr::Format(tmpl) => {
                let re_interp = Regex::new(r"\$\{([^}]+)\}").unwrap();
                let mut parts = Vec::new();
                let mut last = 0usize;
                for caps in re_interp.captures_iter(tmpl) {
                    let m = caps.get(0).unwrap();
                    parts.push(format!("{}.to_owned()", rust_quote(&tmpl[last..m.start()])));
                    let mut sub = StoreReader::new(lex_store(caps[1].as_bytes())?);
                    let e = self.read(&mut sub)?;
                    if !sub.peek().is_empty() {
                        return Err("aace.store_view/trailing interpolation tokens".to_owned());
                    }
                    parts.push(self.string(&e)?);
                    last = m.end();
                }
                parts.push(format!("{}.to_owned()", rust_quote(&tmpl[last..])));
                Ok(format!("V::String([{}].concat())", parts.join(",")))
            }
            Expr::Choice(c, y, n) => Ok(format!(
                "(if {} {{ {} }} else {{ {} }})",
                self.test(c)?,
                self.expr(y)?,
                self.expr(n)?
            )),
            other => Err(format!("aace.store_view/unsupported view expression {other:?}")),
        }
    }

    fn string(&self, node: &Expr) -> Result<String, String> {
        if let Expr::Lit(Value::String(s)) = node {
            return Ok(format!("{}.to_owned()", rust_quote(s)));
        }
        Ok(format!("text({})", self.expr_ref(node)?))
    }

    fn test(&self, node: &Expr) -> Result<String, String> {
        if self.opt {
            match node {
                Expr::Lit(Value::Bool(b)) => return Ok(if *b { "true" } else { "false" }.to_owned()),
                Expr::Unary(op, inner) if op == "!" => {
                    return Ok(format!("(!({}))", self.test(inner)?));
                }
                Expr::Binary(op, lhs, rhs) => {
                    if matches!(op.as_str(), "&&" | "||") {
                        return Ok(format!("({} {op} {})", self.test(lhs)?, self.test(rhs)?));
                    }
                    if matches!(op.as_str(), "==" | "!=") {
                        for (expr_side, lit_side) in [(lhs, rhs), (rhs, lhs)] {
                            if let Expr::Lit(lv) = lit_side.as_ref() {
                                match lv {
                                    Value::String(s) => {
                                        return Ok(format!(
                                            "(({}).as_str() {op} Some({}))",
                                            self.expr_ref(expr_side)?,
                                            rust_quote(s)
                                        ));
                                    }
                                    Value::Bool(b) => {
                                        let bval = if *b { "true" } else { "false" };
                                        return Ok(format!(
                                            "(({}).as_bool() {op} Some({bval}))",
                                            self.expr_ref(expr_side)?
                                        ));
                                    }
                                    Value::Number(n) => {
                                        let f = n.as_f64().unwrap_or(0.0);
                                        let mut fs = format!("{f:?}");
                                        if !fs.contains('.') && !fs.contains('e') && !fs.contains('E') {
                                            fs.push_str(".0");
                                        }
                                        return Ok(format!(
                                            "(({}).as_f64() {op} Some({fs}))",
                                            self.expr_ref(expr_side)?
                                        ));
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
            return Ok(format!("({}).as_bool().unwrap()", self.expr_ref(node)?));
        }
        Ok(format!("({}).as_bool().unwrap()", self.expr(node)?))
    }

    fn action(&mut self, node: &Expr, input_callback: bool) -> Result<String, String> {
        let unwrapped_owned;
        let node = if let Expr::Lambda(toks) = node {
            let mut sub = StoreReader::new(toks.clone());
            let parsed = self.read(&mut sub)?;
            if !sub.peek().is_empty() {
                return Err(format!("aace.store_view/unsupported lambda action {parsed:?}"));
            }
            unwrapped_owned = parsed;
            &unwrapped_owned
        } else {
            node
        };
        let (ref_node, args): (&Expr, &[Expr]) = match node {
            Expr::Call(callee, cargs) => (callee.as_ref(), cargs.as_slice()),
            _ => (node, &[]),
        };
        let Expr::Model(mname) = ref_node else {
            return Err(format!("aace.store_view/expected a message {node:?}"));
        };
        let cb_key = format!("__cb_{}", to_snake_on(mname));
        let mut name = if let Some(ScopeVal::Callback(cb_mod, cb_node)) = self.scope.get(&cb_key) {
            let cb_ref = match cb_node {
                Expr::Call(callee, _) => callee.as_ref(),
                other => other,
            };
            let Expr::Model(cb_local) = cb_ref else {
                return Err(format!("aace.store_view/invalid cb ref {cb_ref:?}"));
            };
            self.p.name(cb_mod, cb_local)
        } else {
            self.p.name(&self.module, mname)
        };
        if !self.p.messages.contains_key(&name) {
            let cands: Vec<usize> = self
                .p
                .stores
                .iter()
                .filter_map(|(sm, _)| self.p.names.get(&(sm.clone(), mname.clone())).copied())
                .collect();
            if cands.len() == 1 {
                let f = &self.p.functions[cands[0]];
                name = f.name.clone();
                let mtypes: Vec<String> = f.params.iter().map(|(_, t)| t.clone()).collect();
                self.p.add_message(name.clone(), mtypes);
            }
        }
        let types = self
            .p
            .messages
            .get(&name)
            .cloned()
            .ok_or_else(|| format!("aace.store_view/unknown message {name}"))?;
        if input_callback {
            if types == ["str"] && args.is_empty() {
                return Ok(format!("AppMsg::{name}"));
            }
            if types == ["Val"] && args.is_empty() {
                return Ok(format!("|_v: String| AppMsg::{name}(V::String(_v))"));
            }
            if args.len() != types.len() {
                return Err(format!("aace.store_view/incorrect input payload {name}"));
            }
            let mut bindings = Vec::new();
            let mut values = Vec::new();
            for (idx, arg) in args.iter().enumerate() {
                let is_event_val = matches!(arg, Expr::Id(s) if s == "$event" || s == "$0")
                    || matches!(arg, Expr::Member(m, v) if v == "value" && matches!(m.as_ref(), Expr::Member(e, t) if t == "target" && matches!(e.as_ref(), Expr::Id(s) if s == "$event")));
                if is_event_val {
                    values.push("_v".to_owned());
                } else {
                    let var = format!("_a{idx}");
                    let rty = view_rust_type(&types[idx]);
                    bindings.push(format!(
                        "let {var}: {rty} = serde_json::from_value({}).unwrap();",
                        self.expr(arg)?
                    ));
                    values.push(format!("{var}.clone()"));
                }
            }
            return Ok(format!(
                "{{ {} move |_v: String| AppMsg::{name}({}) }}",
                bindings.join(" "),
                values.join(", ")
            ));
        }
        if args.len() != types.len() {
            return Err(format!("aace.store_view/incorrect event payload {name}"));
        }
        let values: Vec<String> = args
            .iter()
            .map(|x| Ok(format!("serde_json::from_value({}).unwrap()", self.expr(x)?)))
            .collect::<Result<_, String>>()?;
        if args.is_empty() {
            Ok(format!("AppMsg::{name}"))
        } else {
            Ok(format!("AppMsg::{name}({})", values.join(",")))
        }
    }

    fn read(&self, r: &mut StoreReader) -> Result<Expr, String> {
        if r.peek().starts_with("f\"") {
            let tok = r.take(None)?;
            return Ok(Expr::Format(decode_store_string(&format!("\"{}", &tok[2..]))?));
        }
        if r.peek().starts_with('`') {
            let tok = r.take(None)?;
            return Ok(Expr::Format(tok[1..tok.len() - 1].to_owned()));
        }
        if r.accept("if") {
            let test = self.read(r)?;
            r.take(Some("{"))?;
            let yes = self.read(r)?;
            r.take(Some("}"))?;
            r.take(Some("else"))?;
            let no = if r.peek() == "if" {
                self.read(r)?
            } else {
                r.take(Some("{"))?;
                let e = self.read(r)?;
                r.take(Some("}"))?;
                e
            };
            return Ok(Expr::Choice(Box::new(test), Box::new(yes), Box::new(no)));
        }
        let types = self.p.types_for(&self.module);
        parse_expression(r, &types, 1)
    }

    fn static_str(expr: &str) -> Option<String> {
        if expr.starts_with('"') && expr.ends_with('"') {
            serde_json::from_str::<String>(expr).ok()
        } else {
            None
        }
    }

    fn prefix_style(&self, prefix: &str, style_expr: &str) -> String {
        if self.opt {
            if let Some(s) = Self::static_str(style_expr) {
                return rust_quote(format!("{prefix} {s}").trim());
            }
        }
        format!("&format!(\"{prefix} {{}}\", {style_expr})")
    }

    fn suffix_style(&self, style_expr: &str, suffix: &str) -> String {
        if self.opt {
            if let Some(s) = Self::static_str(style_expr) {
                return rust_quote(format!("{s} {suffix}").trim());
            }
        }
        format!("&format!(\"{{}} {suffix}\", {style_expr})")
    }

    fn style(&self, value: &Expr) -> Result<String, String> {
        match value {
            Expr::Id(name) => self
                .styles
                .get(&(self.module.clone(), name.clone()))
                .cloned()
                .ok_or_else(|| format!("aace.store_view/unknown style {}.{name}", self.module)),
            Expr::Lit(Value::String(s)) => {
                if s.contains("${") {
                    Ok(format!("&{}", self.string(&Expr::Format(s.clone()))?))
                } else {
                    Ok(rust_quote(s))
                }
            }
            Expr::Lit(v) => Ok(serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_owned())),
            Expr::Choice(cond, yes_e, no_e) => {
                let yes = self.style(yes_e)?;
                let no = self.style(no_e)?;
                if yes.starts_with('"') && no.starts_with('"') {
                    Ok(format!("if {} {{ {yes} }} else {{ {no} }}", self.test(cond)?))
                } else {
                    Ok(format!(
                        "&(if {} {{ ({yes}).to_owned() }} else {{ ({no}).to_owned() }})",
                        self.test(cond)?
                    ))
                }
            }
            Expr::Styles(l, r) => {
                let left = self.style(l)?;
                let right = self.style(r)?;
                if self.opt {
                    if let (Some(ls), Some(rs)) = (Self::static_str(&left), Self::static_str(&right)) {
                        return Ok(rust_quote(format!("{ls} {rs}").trim()));
                    }
                }
                Ok(format!("&format!(\"{{}} {{}}\", {left}, {right})"))
            }
            Expr::List(xs) => {
                if xs.is_empty() {
                    return Err("aace.store_view/empty style list".to_owned());
                }
                let items: Vec<String> = xs
                    .iter()
                    .map(|x| self.style(x))
                    .collect::<Result<_, _>>()?;
                if self.opt {
                    let statics: Option<Vec<String>> =
                        items.iter().map(|x| Self::static_str(x)).collect();
                    if let Some(st) = statics {
                        let joined = st
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" ");
                        return Ok(rust_quote(&joined));
                    }
                }
                Ok(format!("&[{}].join(\" \")", items.join(", ")))
            }
            Expr::Binary(op, lhs, rhs)
                if op == "+" && matches!(rhs.as_ref(), Expr::Lit(Value::String(s)) if s == "%") =>
            {
                if let Expr::Binary(op2, lhs2, rhs2) = lhs.as_ref() {
                    if op2 == "+"
                        && matches!(lhs2.as_ref(), Expr::Lit(Value::String(s)) if s == "width:")
                    {
                        return Ok(format!("&format!(\"w-[{{}}%]\", {})", self.string(rhs2)?));
                    }
                }
                Ok(format!("&{}", self.string(value)?))
            }
            Expr::Member(_, _)
            | Expr::Model(_)
            | Expr::Format(_)
            | Expr::Call(_, _)
            | Expr::Binary(_, _, _)
            | Expr::Index(_, _) => Ok(format!("&{}", self.string(value)?)),
            other => Err(format!("aace.store_view/unsupported style {other:?}")),
        }
    }

    fn is_prop_start(r: &StoreReader) -> bool {
        let p0 = r.peek();
        if p0.is_empty() {
            return false;
        }
        if p0.starts_with('"') {
            return r.peek_at(1) == ":";
        }
        if !is_ident(p0) {
            return false;
        }
        let mut j = 1usize;
        while matches!(r.peek_at(j), "." | "-") && is_ident(r.peek_at(j + 1)) {
            j += 2;
        }
        r.peek_at(j) == ":"
    }

    fn parse_props(
        &self,
        r: &mut StoreReader,
        props: &mut BTreeMap<String, Expr>,
    ) -> Result<(), String> {
        while Self::is_prop_start(r) {
            let name = if r.peek().starts_with('"') {
                decode_store_string(&r.take(None)?)?
            } else {
                let mut n = r.name()?;
                while matches!(r.peek(), "." | "-") {
                    n.push_str(&r.take(None)?);
                    n.push_str(&r.name()?);
                }
                n
            };
            r.take(Some(":"))?;
            if props.contains_key(&name) && name != "style" {
                return Err(format!("aace.store_view/duplicate attribute {name}"));
            }
            if matches!(name.as_str(), "oninput" | "onclick")
                && r.peek() == "("
                && r.peek_at(1) == ")"
            {
                r.block("(")?;
                r.take(Some("=>"))?;
                props.insert(name, Expr::Lambda(r.block("{")?));
            } else if let Some(prev) = props.remove(&name) {
                let next_e = self.read(r)?;
                props.insert(name, Expr::Styles(Box::new(prev), Box::new(next_e)));
            } else {
                props.insert(name, self.read(r)?);
            }
            r.accept(",");
        }
        Ok(())
    }

    fn is_font_size(cls: &str) -> bool {
        let re = Regex::new(r"^text-(?:xs|sm|base|lg|\d*xl|\[[\d.]+(?:px|rem)\])$").unwrap();
        re.is_match(cls)
    }

    fn group(
        &mut self,
        tokens: &[Lexeme],
        kind: &str,
        mut style: String,
        modifiers: &str,
    ) -> Result<String, String> {
        self.depth += 1;
        let name = format!("row{}", self.depth);
        let previous = self.inline_font.clone();
        self.inline_font = None;
        if self.button_content > 0 && kind == "row" {
            if let Some(s) = Self::static_str(&style) {
                self.inline_font = s
                    .split_whitespace()
                    .find(|c| Self::is_font_size(c))
                    .map(ToOwned::to_owned);
            }
        }
        let mut cr = StoreReader::new(tokens.to_vec());
        let children = self.children(&mut cr, &name)?;
        self.inline_font = previous;
        self.depth -= 1;

        let horizontal = kind == "row"
            && Self::static_str(&style)
                .is_some_and(|s| s.split_whitespace().any(|c| c == "overflow-x-auto"));
        if horizontal {
            let s = Self::static_str(&style).unwrap();
            let filtered: Vec<&str> = s
                .split_whitespace()
                .filter(|&c| c != "w-full" && c != "overflow-x-auto")
                .collect();
            style = rust_quote(&filtered.join(" "));
        }
        let group = format!(
            "{{let mut {name} = View::{kind}(){modifiers}.style({style});\n{children}\n{name}.build()}}"
        );
        if horizontal {
            return Ok(format!(
                "View::scrollable({group}).axes(auto_ui_runtime::ui::scroll::ScrollAxes::X).style(\"w-full h-auto\").build()"
            ));
        }
        if style.contains("overflow-y-auto") || style.contains("overflow-auto") {
            return Ok(format!("{group}.with_overflow_scroll()"));
        }
        Ok(group)
    }

    fn route_matches(&self, path: &str) -> bool {
        let parts: Vec<&str> = path.split('/').collect();
        for (pattern, _) in &self.p.routes {
            let segs: Vec<&str> = pattern.split('/').collect();
            if segs.len() != parts.len() {
                continue;
            }
            if segs
                .iter()
                .zip(parts.iter())
                .all(|(s, p)| (s.starts_with(':') && !p.is_empty()) || s == p)
            {
                return true;
            }
        }
        false
    }

    fn conditional(&mut self, r: &mut StoreReader, parent: &str) -> Result<String, String> {
        let cond_expr = self.read(r)?;
        let test = self.test(&cond_expr)?;
        let yes_blk = r.block("{")?;
        let yes = self.children(&mut StoreReader::new(yes_blk), parent)?;
        let no = if r.accept("else") {
            if r.accept("if") {
                self.conditional(r, parent)?
            } else {
                let no_blk = r.block("{")?;
                self.children(&mut StoreReader::new(no_blk), parent)?
            }
        } else {
            String::new()
        };
        Ok(format!("if {test} {{\n{yes}\n}} else {{\n{no}\n}}"))
    }

    fn children(&mut self, r: &mut StoreReader, parent: &str) -> Result<String, String> {
        let mut lines = Vec::new();
        while !r.peek().is_empty() {
            if r.accept("for") {
                let mut key = r.name()?;
                let mut idx_key = None;
                if r.accept(",") {
                    idx_key = Some(key);
                    key = r.name()?;
                }
                r.take(Some("in"))?;
                let rows_node = self.read(r)?;
                let rows = if self.opt {
                    self.expr_ref(&rows_node)?
                } else {
                    let e = self.expr(&rows_node)?;
                    e.strip_suffix(".clone()").unwrap_or(&e).to_owned()
                };
                if r.accept("key") {
                    r.take(Some(":"))?;
                    if r.take(None)? != key {
                        return Err("aace.store_view/expected row key".to_owned());
                    }
                    while r.accept(".") {
                        let _ = r.name()?;
                    }
                }
                let previous = self.scope.clone();
                let previous_ref = self.scope_ref.clone();
                if let Some(ref ik) = idx_key {
                    self.scope
                        .insert(ik.clone(), ScopeVal::Expr(format!("V::from(_idx_{ik} as i64)")));
                    self.scope_ref.remove(ik);
                }
                self.scope
                    .insert(key.clone(), ScopeVal::Expr(format!("{key}.clone()")));
                self.scope_ref.insert(key.clone());
                let blk = r.block("{")?;
                let body = self.children(&mut StoreReader::new(blk), parent)?;
                self.scope = previous;
                self.scope_ref = previous_ref;
                if let Some(ik) = idx_key {
                    lines.push(format!(
                        "for (_idx_{ik}, {key}) in ({rows}).as_array().unwrap().iter().enumerate() {{\n{body}\n}}"
                    ));
                } else {
                    lines.push(format!(
                        "for {key} in ({rows}).as_array().unwrap() {{\n{body}\n}}"
                    ));
                }
            } else if r.accept("if") {
                lines.push(self.conditional(r, parent)?);
            } else if r.accept(";") {
                continue;
            } else if r.peek() == "style" && r.peek_at(1) == ":" {
                r.take(Some("style"))?;
                r.take(Some(":"))?;
                let _ = self.read(r)?;
                r.accept(",");
            } else {
                let child_expr = self.node(r)?;
                lines.push(format!("{parent} = {parent}.child({child_expr});"));
            }
        }
        Ok(lines.join("\n"))
    }

    fn inline(
        &mut self,
        module: &str,
        tokens: &[Lexeme],
        scope: HashMap<String, ScopeVal>,
        width: &str,
        scope_ref: Option<HashSet<String>>,
    ) -> Result<String, String> {
        let saved_mod = std::mem::replace(&mut self.module, module.to_owned());
        let saved_scope = std::mem::replace(&mut self.scope, scope);
        let saved_ref = std::mem::replace(&mut self.scope_ref, scope_ref.unwrap_or_default());
        self.used.insert(module.to_owned());

        let mut r = StoreReader::new(tokens.to_vec());
        let result = if matches!(r.peek(), "for" | "if") {
            self.group(tokens, "col", rust_quote(width), "")
        } else {
            let first = self.node(&mut r)?;
            if !r.peek().is_empty() {
                self.group(tokens, "col", rust_quote(width), "")
            } else {
                Ok(first)
            }
        };

        self.module = saved_mod;
        self.scope = saved_scope;
        self.scope_ref = saved_ref;
        result
    }

    fn svg_children(&mut self, r: &mut StoreReader, buf: &str) -> Result<String, String> {
        let mut lines = Vec::new();
        while !r.peek().is_empty() {
            if r.accept("for") {
                let key = r.name()?;
                r.take(Some("in"))?;
                let rows_node = self.read(r)?;
                let rows = if self.opt {
                    self.expr_ref(&rows_node)?
                } else {
                    let e = self.expr(&rows_node)?;
                    e.strip_suffix(".clone()").unwrap_or(&e).to_owned()
                };
                let previous = self.scope.clone();
                let previous_ref = self.scope_ref.clone();
                self.scope
                    .insert(key.clone(), ScopeVal::Expr(format!("{key}.clone()")));
                self.scope_ref.insert(key.clone());
                let blk = r.block("{")?;
                let body = self.svg_children(&mut StoreReader::new(blk), buf)?;
                self.scope = previous;
                self.scope_ref = previous_ref;
                lines.push(format!(
                    "for {key} in ({rows}).as_array().unwrap() {{\n{body}\n}}"
                ));
            } else if r.accept("if") {
                let cond_expr = self.read(r)?;
                let test = self.test(&cond_expr)?;
                let yes_blk = r.block("{")?;
                let yes = self.svg_children(&mut StoreReader::new(yes_blk), buf)?;
                let no = if r.accept("else") {
                    let no_blk = r.block("{")?;
                    self.svg_children(&mut StoreReader::new(no_blk), buf)?
                } else {
                    String::new()
                };
                lines.push(format!("if {test} {{\n{yes}\n}} else {{\n{no}\n}}"));
            } else {
                let tag = r.name()?;
                let mut attrs = BTreeMap::new();
                if r.peek() == "(" {
                    let mut args = StoreReader::new(r.block("(")?);
                    self.parse_props(&mut args, &mut attrs)?;
                    if !args.peek().is_empty() {
                        return Err(format!(
                            "aace.store_view/unparsed svg attributes {tag}: {}",
                            args.peek()
                        ));
                    }
                }
                let inner_toks = if r.peek() == "{" { r.block("{")? } else { Vec::new() };
                let mut inner = StoreReader::new(inner_toks);
                self.parse_props(&mut inner, &mut attrs)?;
                let inner_nodes = inner.tokens[inner.at..].to_vec();
                attrs.remove("key");
                lines.push(format!("{buf}.push_str(\"<{tag}\");"));
                for (k, v) in &attrs {
                    lines.push(format!(
                        "{buf}.push_str(\" {k}=\\\"\"); svg_escape(&mut {buf}, &({})); {buf}.push('\"');",
                        self.string(v)?
                    ));
                }
                if !inner_nodes.is_empty() {
                    lines.push(format!("{buf}.push('>');"));
                    let mut ir = StoreReader::new(inner_nodes);
                    let is_text_payload = matches!(tag.as_str(), "text" | "tspan" | "title")
                        && !matches!(ir.peek(), "for" | "if")
                        && (matches!(ir.peek(), "." | "(")
                            || ir.peek().starts_with('"')
                            || ir.peek().starts_with('f')
                            || !matches!(ir.peek_at(1), "(" | "{"));
                    if is_text_payload {
                        let expr = self.read(&mut ir)?;
                        lines.push(format!(
                            "svg_escape(&mut {buf}, &({}));",
                            self.string(&expr)?
                        ));
                    } else {
                        lines.push(self.svg_children(&mut ir, buf)?);
                    }
                    lines.push(format!("{buf}.push_str(\"</{tag}>\");"));
                } else {
                    lines.push(format!("{buf}.push_str(\"/>\");"));
                }
            }
        }
        Ok(lines.join("\n"))
    }

    fn node(&mut self, r: &mut StoreReader) -> Result<String, String> {
        let mut kind = r.name()?;
        if r.peek() == "-" {
            let mut parts = vec![kind];
            while r.peek() == "-" {
                r.take(Some("-"))?;
                parts.push(r.name()?);
            }
            let kebab = parts.join("-");
            let mut pascal = String::new();
            for p in &parts {
                let mut chs = p.chars();
                if let Some(first) = chs.next() {
                    pascal.push(first.to_ascii_uppercase());
                    for c in chs {
                        pascal.push(c.to_ascii_lowercase());
                    }
                }
            }
            if kebab == "grid-item" {
                *self.controls.entry("grid-item".to_owned()).or_insert(0) += 1;
                let blk = r.block("{")?;
                return self.group(&blk, "row", "\"w-full justify-center\"".to_owned(), "");
            }
            kind = if self.p.widgets.contains_key(&pascal) {
                pascal
            } else {
                kebab
            };
        }
        *self.controls.entry(kind.clone()).or_insert(0) += 1;

        if kind == "outlet" {
            if self.p.routes.is_empty() {
                return Ok("View::col().style(\"flex-1 w-full bg-background\").build()".to_owned());
            }
            if self.module != self.p.entry || !self.pages.is_empty() {
                return Err("aace.store_view/an outlet requires a single routed shell".to_owned());
            }
            let routes = self.p.routes.clone();
            let mut cases = Vec::new();
            for (_, m) in routes {
                if self.pages.contains_key(&m) {
                    continue;
                }
                let method = format!("page_{}", m.replace('.', "_"));
                let vtoks = self
                    .p
                    .view_tokens(&m, "")
                    .ok_or_else(|| format!("aace.store_view/missing route page view {m}"))?
                    .to_vec();
                let page = self.inline(&m, &vtoks, HashMap::new(), "w-full", None)?;
                self.pages
                    .insert(m.clone(), format!("fn {method}(&self) -> View<AppMsg> {{ {page} }}"));
                cases.push(format!("Some(({}, _)) => self.{method}(),", rust_quote(&m)));
            }
            return Ok(format!(
                "match resolve_route(&self.route) {{{}_ => View::Empty }}",
                cases.join("\n")
            ));
        }

        let mut props: BTreeMap<String, Expr> = BTreeMap::new();
        if r.peek() == "(" {
            let skip_parens = kind == "text"
                && r.peek_at(1) != ")"
                && !Self::is_prop_start(&StoreReader::new(r.tokens[r.at + 1..].to_vec()));
            if !skip_parens {
                let mut args = StoreReader::new(r.block("(")?);
                self.parse_props(&mut args, &mut props)?;
                if !args.peek().is_empty() {
                    return Err(format!(
                        "aace.store_view/unparsed properties {kind}: {}",
                        args.peek()
                    ));
                }
            }
        }
        if matches!(kind.as_str(), "input" | "textarea")
            && !matches!(r.peek(), "{" | "(")
            && !props.contains_key("value")
        {
            props.insert("value".to_owned(), self.read(r)?);
        }
        if self.p.web_components.contains(&kind) {
            if r.peek() == "{" {
                r.block("{")?;
            }
            return Ok("View::Empty".to_owned());
        }

        // Stateful widget reference
        if let Some(mod_name) = self.p.widgets.get(&kind).cloned() {
            let mut slot_tokens = if r.peek() == "{" { r.block("{")? } else { Vec::new() };
            if !slot_tokens.is_empty() && Self::is_prop_start(&StoreReader::new(slot_tokens.clone()))
            {
                let mut sr = StoreReader::new(slot_tokens);
                self.parse_props(&mut sr, &mut props)?;
                slot_tokens = sr.tokens[sr.at..].to_vec();
            }
            if !self.p.props.contains_key(&mod_name) {
                let cbs = self.p.callbacks.get(&mod_name);
                for k in props.keys() {
                    if k == "key" {
                        continue;
                    }
                    let fk = self.p.name(&mod_name, k);
                    let is_input = self.p.input_fields.iter().any(|(ik, _)| ik == &fk);
                    let is_field = self.p.field_idx.contains_key(&fk);
                    if !is_input && !is_field && !cbs.is_some_and(|c| c.contains_key(k)) {
                        return Err(format!("aace.store_view/unexpected widget arguments {kind}"));
                    }
                }
            }
            let mut inline_scope: HashMap<String, ScopeVal> = HashMap::new();
            for (pk, pv) in &props {
                if pk == "key" {
                    continue;
                }
                let is_cb = self
                    .p
                    .callbacks
                    .get(&mod_name)
                    .is_some_and(|c| c.contains_key(pk));
                let fk = self.p.name(&mod_name, pk);
                let is_input = self.p.input_fields.iter().any(|(ik, _)| ik == &fk);
                let is_field = self.p.field_idx.contains_key(&fk);
                if !is_cb && !is_input && is_field {
                    inline_scope.insert(pk.clone(), ScopeVal::Expr(self.expr(pv)?));
                }
            }
            let mut named_slots: BTreeMap<String, String> = BTreeMap::new();
            if !slot_tokens.is_empty() {
                let mut sr = StoreReader::new(slot_tokens.clone());
                let mut all_named = true;
                while !sr.peek().is_empty() {
                    if sr.peek() == "slot" && sr.peek_at(1) == "(" {
                        sr.take(Some("slot"))?;
                        let mut sp = StoreReader::new(sr.block("(")?);
                        let mut sprops = BTreeMap::new();
                        self.parse_props(&mut sp, &mut sprops)?;
                        let sbody = if sr.peek() == "{" {
                            sr.block("{")?
                        } else {
                            Vec::new()
                        };
                        if let Some(Expr::Lit(Value::String(sname))) = sprops.get("name") {
                            let grp = self.group(&sbody, "col", "\"w-full h-full\"".to_owned(), "")?;
                            named_slots.insert(sname.clone(), grp);
                        } else {
                            all_named = false;
                            break;
                        }
                    } else {
                        all_named = false;
                        break;
                    }
                }
                if all_named && !named_slots.is_empty() {
                    self.slot_stack.push("View::Empty".to_owned());
                    self.named_slots_stack.push(named_slots);
                } else {
                    let slot_expr = self.group(&slot_tokens, "col", "\"w-full\"".to_owned(), "")?;
                    self.slot_stack.push(slot_expr);
                    self.named_slots_stack.push(BTreeMap::new());
                }
            } else {
                self.slot_stack.push("View::Empty".to_owned());
                self.named_slots_stack.push(BTreeMap::new());
            }
            let vtoks = self.p.view_tokens(&mod_name, "").unwrap_or(&[]).to_vec();
            let result = self.inline(&mod_name, &vtoks, inline_scope, "w-full", None)?;
            self.slot_stack.pop();
            self.named_slots_stack.pop();
            return Ok(result);
        }

        // Stateless fragment / view fn reference
        if let Some(frag) = self.p.fragments.get(&kind).cloned() {
            let pdefs = self
                .p
                .fragment_defaults
                .get(&kind)
                .cloned()
                .unwrap_or_default();
            if r.peek() == "{" {
                let blk = r.block("{")?;
                if !blk.is_empty() && Self::is_prop_start(&StoreReader::new(blk.clone())) {
                    let mut br = StoreReader::new(blk);
                    self.parse_props(&mut br, &mut props)?;
                    if !br.peek().is_empty() {
                        return Err(format!("aace.store_view/unexpected children of {kind}"));
                    }
                } else if !blk.is_empty() {
                    return Err(format!("aace.store_view/unexpected children of {kind}"));
                }
            }
            props.remove("key");
            let param_types: HashMap<&str, &str> = frag
                .params
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            for k in props.keys() {
                if !param_types.contains_key(k.as_str()) {
                    return Err(format!("aace.store_view/wrong view arguments {kind}"));
                }
            }
            for (pn, _) in &frag.params {
                if !props.contains_key(pn) && !pdefs.contains_key(pn) {
                    return Err(format!("aace.store_view/wrong view arguments {kind}"));
                }
            }
            let mut scope = self.scope.clone();
            let mut scope_ref = self.scope_ref.clone();
            let saved_mod = self.module.clone();
            for (name, val) in &pdefs {
                if !props.contains_key(name) {
                    self.module = frag.module.clone();
                    scope.insert(name.clone(), ScopeVal::Expr(self.expr(val)?));
                    scope_ref.remove(name);
                }
            }
            self.module = saved_mod;
            for (name, v) in &props {
                if param_types.get(name.as_str()).copied() == Some("msg") {
                    let vref = match v {
                        Expr::Call(callee, _) => callee.as_ref(),
                        other => other,
                    };
                    let up_key = match vref {
                        Expr::Model(m) => format!("__cb_{}", to_snake_on(m)),
                        _ => String::new(),
                    };
                    let cb_val = if let Some(ScopeVal::Callback(cm, ce)) = self.scope.get(&up_key) {
                        ScopeVal::Callback(cm.clone(), ce.clone())
                    } else {
                        ScopeVal::Callback(self.module.clone(), v.clone())
                    };
                    let ckey = format!("__cb_{name}");
                    scope.insert(ckey.clone(), cb_val);
                    scope_ref.remove(&ckey);
                } else {
                    scope.insert(name.clone(), ScopeVal::Expr(self.expr(v)?));
                    scope_ref.remove(name);
                }
            }
            return self.inline(&frag.module, &frag.tokens, scope, "w-auto", Some(scope_ref));
        }

        // Builtin control label parsing
        let mut label: Option<Expr> = None;
        let is_text_like = matches!(
            kind.as_str(),
            "text"
                | "h1"
                | "h2"
                | "alert-dialog-title"
                | "alert-dialog-description"
                | "dialog-title"
                | "dialog-description"
        );
        let is_button_like = matches!(
            kind.as_str(),
            "button"
                | "alert-dialog-cancel"
                | "alert-dialog-action"
                | "menubar-trigger"
                | "menubar-sub-trigger"
        );
        if is_text_like || (is_button_like && r.peek() != "{" && props.is_empty()) {
            if kind == "text" && r.peek() == "{" {
                let blk = r.block("{")?;
                if blk.is_empty() {
                    label = Some(Expr::Lit(Value::String(String::new())));
                } else if Self::is_prop_start(&StoreReader::new(blk.clone())) {
                    let mut br = StoreReader::new(blk);
                    self.parse_props(&mut br, &mut props)?;
                    if !br.peek().is_empty() {
                        label = Some(self.read(&mut br)?);
                    } else {
                        label = Some(
                            props
                                .remove("text")
                                .unwrap_or_else(|| Expr::Lit(Value::String(String::new()))),
                        );
                    }
                } else {
                    let mut pr = StoreReader::new(blk);
                    label = Some(self.read(&mut pr)?);
                    if !pr.peek().is_empty() {
                        return Err(
                            "aace.store_view/unexpected trailing tokens in text block".to_owned()
                        );
                    }
                }
            } else if (r.peek().starts_with('"') && r.peek_at(1) == "(")
                || (r.peek() == "." && r.peek_at(2) == "(")
            {
                if r.peek() == "." {
                    r.take(Some("."))?;
                    label = Some(Expr::Model(r.name()?));
                } else {
                    label = Some(Expr::Lit(Value::String(decode_store_string(&r.take(None)?)?)));
                }
                let mut args = StoreReader::new(r.block("(")?);
                self.parse_props(&mut args, &mut props)?;
                if !args.peek().is_empty() {
                    return Err(format!("aace.store_view/unparsed attributes on {kind}"));
                }
            } else {
                label = Some(self.read(r)?);
            }
        }

        // Body block + interleaved properties
        let body_toks = if r.peek() == "{" { r.block("{")? } else { Vec::new() };
        let mut children_r = StoreReader::new(body_toks);
        self.parse_props(&mut children_r, &mut props)?;
        let mut nodes: Vec<Lexeme> = Vec::new();
        let mut depth = 0i32;
        let rem = &children_r.tokens[children_r.at..];
        let mut idx = 0usize;
        while idx < rem.len() {
            if depth == 0 && rem[idx].text != "svgdoc" {
                if rem[idx].text == "on"
                    && idx + 2 < rem.len()
                    && rem[idx + 1].text.starts_with('"')
                    && rem[idx + 2].text == ":"
                {
                    let ev_name = decode_store_string(&rem[idx + 1].text)?;
                    let mut sub = StoreReader::new(rem[idx + 3..].to_vec());
                    props.insert(format!("on:{ev_name}"), self.read(&mut sub)?);
                    sub.accept(",");
                    idx += 3 + sub.at;
                    continue;
                }
                let mut j = idx;
                if is_ident(&rem[j].text) {
                    j += 1;
                    while j + 1 < rem.len()
                        && matches!(rem[j].text.as_str(), "." | "-")
                        && is_ident(&rem[j + 1].text)
                    {
                        j += 2;
                    }
                    if j < rem.len() && rem[j].text == ":" {
                        let mut sub = StoreReader::new(rem[idx..].to_vec());
                        self.parse_props(&mut sub, &mut props)?;
                        idx += sub.at;
                        continue;
                    }
                }
            }
            let tok = &rem[idx];
            if matches!(tok.text.as_str(), "{" | "(" | "[") {
                depth += 1;
            } else if matches!(tok.text.as_str(), "}" | ")" | "]") {
                depth -= 1;
            }
            nodes.push(tok.clone());
            idx += 1;
        }

        let style_expr = props
            .remove("style")
            .or_else(|| props.remove("class"))
            .unwrap_or_else(|| Expr::Lit(Value::String(String::new())));
        let mut style = self.style(&style_expr)?;

        if kind == "link" || (kind == "sidebar_menu_button" && props.contains_key("to")) {
            let path = props
                .remove("to")
                .ok_or("aace.store_view/missing link `to`")?;
            let Expr::Lit(Value::String(ref pstr)) = path else {
                return Err(format!("aace.store_view/unknown route link {path:?}"));
            };
            if !self.route_matches(pstr) {
                return Err(format!("aace.store_view/unknown route link {path:?}"));
            }
            let exact = props.remove("exact").unwrap_or(Expr::Lit(Value::Bool(false)));
            let Expr::Lit(Value::Bool(is_exact)) = exact else {
                return Err("aace.store_view/invalid exact link".to_owned());
            };
            let is_current = if is_exact {
                format!("self.route == {}", rust_quote(pstr))
            } else {
                format!(
                    "self.route == {} || self.route.starts_with({})",
                    rust_quote(pstr),
                    rust_quote(&format!("{pstr}/"))
                )
            };
            let action = format!("AppMsg::__Navigate({})", self.string(&path)?);
            let content = self.group(&nodes, "row", "\"w-full gap-2 items-center\"".to_owned(), "")?;
            if !props.is_empty() {
                return Err(format!(
                    "aace.store_view/unexpected link properties {:?}",
                    props.keys().collect::<Vec<_>>()
                ));
            }
            let base = if kind != "link" {
                "w-full px-3 py-2 rounded-md"
            } else {
                "w-auto"
            };
            return Ok(format!(
                "label_button(View::Button {{ label:String::new(), onclick:{action}, disabled:false, content:Some(Box::new({content})), style:Style::parse(&format!(\"{base} {{}} {{}}\", {style}, if {is_current} {{\"bg-accent\"}} else {{\"bg-transparent\"}})).ok(), on_right_click:None, keyboard:None }})"
            ));
        }

        let out = self.emit_control(&kind, &mut props, label, &nodes, &mut style)?;
        if !props.is_empty() {
            return Err(format!(
                "aace.store_view/unhandled properties on {kind}: {:?}",
                props.keys().collect::<Vec<_>>()
            ));
        }
        Ok(out)
    }

    fn emit_control(
        &mut self,
        kind: &str,
        props: &mut BTreeMap<String, Expr>,
        mut label: Option<Expr>,
        nodes: &[Lexeme],
        style: &mut String,
    ) -> Result<String, String> {
        let out = match kind {
            "grid" => {
                props.remove("key");
                let cols = props.remove("cols");
                let gap = props.remove("gap").unwrap_or(Expr::Lit(Value::from(0)));
                if let Some(cols_e) = cols {
                    let Expr::Lit(Value::Number(ref gn)) = gap else {
                        return Err("aace.store_view/invalid grid gap".to_owned());
                    };
                    let gv = gn.as_i64().filter(|&v| v >= 0).ok_or("aace.store_view/invalid grid gap")?;
                    let cols_expr = if let Expr::Lit(Value::Number(ref cn)) = cols_e {
                        let cv = cn
                            .as_i64()
                            .filter(|&v| v > 0)
                            .ok_or("aace.store_view/invalid grid size")?;
                        cv.to_string()
                    } else {
                        format!(
                            "usize::try_from(integer(&({})).unwrap_or(1)).unwrap_or(1).max(1)",
                            self.expr(&cols_e)?
                        )
                    };
                    self.group(
                        nodes,
                        "grid",
                        style.clone(),
                        &format!(".cols({cols_expr}).spacing({gv})"),
                    )?
                } else {
                    self.group(nodes, "col", style.clone(), "")?
                }
            }
            "badge" => {
                let variant = props
                    .remove("variant")
                    .unwrap_or_else(|| Expr::Lit(Value::String("default".to_owned())));
                let vstr = match &variant {
                    Expr::Lit(Value::String(s)) => s.as_str(),
                    _ => "default",
                };
                let vcls = match vstr {
                    "default" => "bg-primary text-primary-foreground",
                    "secondary" => "bg-secondary text-secondary-foreground",
                    "destructive" => "bg-destructive text-destructive-foreground",
                    "outline" => "border text-foreground",
                    _ => "bg-secondary text-secondary-foreground",
                };
                let btext = props.remove("text").or(label);
                let bstyle = self.prefix_style(
                    &format!("w-auto px-2 py-0.5 rounded-full text-xs font-medium {vcls}"),
                    style,
                );
                if let Some(bt) = btext {
                    format!(
                        "View::row().style({bstyle}).child(crate::display_text({}, \"text-xs\")).build()",
                        self.string(&bt)?
                    )
                } else {
                    self.group(nodes, "row", bstyle, "")?
                }
            }
            "slot" => {
                if let Some(name_e) = props.remove("name") {
                    let slot_name = self.string(&name_e)?;
                    let fallback = if !nodes.is_empty() {
                        self.group(nodes, "col", "\"w-full\"".to_owned(), "")?
                    } else {
                        "View::Empty".to_owned()
                    };
                    let arms: Vec<String> = self
                        .named_slots_stack
                        .last()
                        .map(|m| {
                            m.iter()
                                .map(|(k, v)| format!("{} => {v},", rust_quote(k)))
                                .collect()
                        })
                        .unwrap_or_default();
                    format!("match ({slot_name}).as_str() {{ {} _ => {fallback} }}", arms.join(" "))
                } else {
                    if !nodes.is_empty() {
                        return Err("aace.store_view/unexpected slot children".to_owned());
                    }
                    self.slot_stack
                        .last()
                        .cloned()
                        .unwrap_or_else(|| "View::Empty".to_owned())
                }
            }
            "alert-dialog" | "dialog" => {
                let open_e = props
                    .remove("open")
                    .ok_or("aace.store_view/missing dialog open")?;
                let open_expr = self.test(&open_e)?;
                if let Some(onclose) = props.remove("onclose") {
                    let _ = self.action(&onclose, false)?;
                }
                props.remove("closeOnOutside");
                let inner = self.group(
                    nodes,
                    "col",
                    "\"w-full max-w-md rounded-lg border bg-card p-4 gap-3 shadow-lg\"".to_owned(),
                    "",
                )?;
                format!("if {open_expr} {{ {inner} }} else {{ View::Empty }}")
            }
            "alert-dialog-content"
            | "alert-dialog-header"
            | "alert-dialog-footer"
            | "dialog-content"
            | "dialog-header"
            | "dialog-footer" => {
                props.remove("showCloseButton");
                props.remove("portalToTheme");
                let is_footer = kind.ends_with("-footer");
                let container = if is_footer { "row" } else { "col" };
                let dcls = if is_footer {
                    "w-full gap-2 justify-end"
                } else {
                    "w-full gap-2"
                };
                self.group(nodes, container, self.prefix_style(dcls, style), "")?
            }
            "table" | "table-header" | "table-body" | "table-row" | "table-head" | "table-cell" => {
                props.remove("key");
                match kind {
                    "table" | "table-header" | "table-body" => {
                        self.group(nodes, "col", self.prefix_style("w-full", style), "")?
                    }
                    "table-row" => {
                        let rstyle = self.prefix_style("w-full items-center", style);
                        let right = if let Some(ev) = props.remove("oncontextmenu.prevent") {
                            format!("Some({})", self.action(&ev, false)?)
                        } else {
                            "None".to_owned()
                        };
                        if let Some(ev) = props.remove("onclick") {
                            let action = self.action(&ev, false)?;
                            self.button_content += 1;
                            let content = self.group(
                                nodes,
                                "row",
                                "\"w-full items-center\"".to_owned(),
                                "",
                            )?;
                            self.button_content -= 1;
                            format!(
                                "label_button(View::Button {{ label:String::new(), onclick:{action}, disabled:false, content:Some(Box::new({content})), style:Style::parse({rstyle}).ok(), on_right_click:{right}, keyboard:None }})"
                            )
                        } else if right != "None" {
                            let content = self.group(nodes, "row", rstyle.clone(), "")?;
                            format!(
                                "View::MouseArea {{ content: Box::new({content}), on_enter: None, on_exit: None, on_double_click: None, on_click: None, on_context_menu: {right}, on_release: None, on_move: None, logical_extent: None, style: Style::parse({rstyle}).ok() }}"
                            )
                        } else {
                            self.group(nodes, "row", rstyle, "")?
                        }
                    }
                    "table-head" => {
                        props.remove("aria-sort");
                        let htext = props.remove("text").or(label);
                        let hstyle = self.prefix_style("flex-1", style);
                        if let Some(ev) = props.remove("onclick") {
                            let action = self.action(&ev, false)?;
                            let lbl = self.string(
                                &htext.unwrap_or_else(|| Expr::Lit(Value::String(String::new()))),
                            )?;
                            if !nodes.is_empty() {
                                return Err("aace.store_view/unexpected table-head children".to_owned());
                            }
                            format!(
                                "View::Button {{ label:{lbl}, onclick:{action}, disabled:false, content:None, style:Style::parse({hstyle}).ok(), on_right_click:None, keyboard:None }}"
                            )
                        } else if let Some(ht) = htext {
                            if !nodes.is_empty() {
                                return Err("aace.store_view/unexpected table-head children".to_owned());
                            }
                            format!(
                                "View::row().style({hstyle}).child(crate::display_text({}, {style})).build()",
                                self.string(&ht)?
                            )
                        } else {
                            self.group(nodes, "row", hstyle, "")?
                        }
                    }
                    _ => {
                        let ctext = props.remove("text").or(label);
                        let cstyle = self.prefix_style("flex-1", style);
                        if let Some(ct) = ctext {
                            if nodes.is_empty() {
                                format!(
                                    "View::row().style({cstyle}).child(crate::display_text({}, {style})).build()",
                                    self.string(&ct)?
                                )
                            } else {
                                self.group(nodes, "row", cstyle, "")?
                            }
                        } else {
                            self.group(nodes, "row", cstyle, "")?
                        }
                    }
                }
            }
            "scroll" | "scroll-pane" => {
                let orient = props
                    .remove("orientation")
                    .or_else(|| props.remove("axis"))
                    .unwrap_or_else(|| Expr::Lit(Value::String("vertical".to_owned())));
                props.remove("controller");
                props.remove("anchor-target");
                props.remove("anchor-revision");
                let axes = match &orient {
                    Expr::Lit(Value::String(s)) => match s.as_str() {
                        "horizontal" | "x" => "ScrollAxes::X",
                        "both" => "ScrollAxes::BOTH",
                        _ => "ScrollAxes::Y",
                    },
                    _ => "ScrollAxes::Y",
                };
                let inner = self.group(nodes, "col", "\"w-full\"".to_owned(), "")?;
                format!(
                    "View::scrollable({inner}).axes(auto_ui_runtime::ui::scroll::{axes}).style({style}).build()"
                )
            }
            "menubar" | "menubar-menu" | "menubar-sub" => {
                props.remove("value");
                props.remove("memo");
                self.group(
                    nodes,
                    "row",
                    self.prefix_style("items-center gap-1", style),
                    "",
                )?
            }
            "menubar-trigger" | "menubar-sub-trigger" => {
                let tlabel = props
                    .remove("title")
                    .or_else(|| props.remove("text"))
                    .or(label)
                    .unwrap_or_else(|| Expr::Lit(Value::String(String::new())));
                props.remove("icon");
                format!(
                    "crate::display_text({}, {})",
                    self.string(&tlabel)?,
                    self.prefix_style("px-2 py-1 text-xs text-foreground", style)
                )
            }
            "menubar-content" | "menubar-sub-content" => {
                let _ = self.group(nodes, "col", "\"w-auto\"".to_owned(), "")?;
                "View::Empty".to_owned()
            }
            "menubar-item" | "menubar-checkbox-item" => {
                let tlabel = props
                    .remove("title")
                    .or(label)
                    .unwrap_or_else(|| Expr::Lit(Value::String(String::new())));
                props.remove("icon");
                props.remove("shortcut");
                props.remove("checked");
                let disabled = if let Some(en) = props.remove("enabled") {
                    format!("!({})", self.test(&en)?)
                } else {
                    "false".to_owned()
                };
                let action = if let Some(oc) = props.remove("onclick") {
                    self.action(&oc, false)?
                } else {
                    self.no_action().to_owned()
                };
                format!(
                    "View::Button {{label:{}, onclick:{action}, disabled:{disabled}, content:None, style:Style::parse({style}).ok(), on_right_click:None, keyboard:None}}",
                    self.string(&tlabel)?
                )
            }
            "menubar-separator" => "View::row().style(\"h-px w-full bg-border\").build()".to_owned(),
            "toolbar" => {
                let titems = self.p.toolbar_items.clone();
                let actions = self.p.actions.clone();
                let mut parts = Vec::new();
                for (tkind, aid_opt) in titems {
                    if tkind == "sep" {
                        parts.push(
                            "View::row().style(\"w-px h-4 bg-border mx-1\").build()".to_owned(),
                        );
                    } else if tkind == "action" {
                        if let Some(aid) = aid_opt {
                            if let Some((amod, spec)) = actions.get(&aid) {
                                let saved_m = std::mem::replace(&mut self.module, amod.clone());
                                let act = self.action(&spec["handler"], false)?;
                                let lbl = self.string(
                                    spec.get("title")
                                        .unwrap_or(&Expr::Lit(Value::String(aid.clone()))),
                                )?;
                                let mut dis = "false".to_owned();
                                if let Some(Expr::Lit(Value::String(ef))) = spec.get("enabled_if") {
                                    let mut er = StoreReader::new(lex_store(ef.as_bytes())?);
                                    let ee = self.read(&mut er)?;
                                    dis = format!("!({})", self.test(&ee)?);
                                }
                                self.module = saved_m;
                                parts.push(format!(
                                    "View::Button {{ label:{lbl}, onclick:{act}, disabled:{dis}, content:None, style:Style::parse(\"h-6 px-2 text-xs rounded hover:bg-muted\").ok(), on_right_click:None, keyboard:None }}"
                                ));
                            }
                        }
                    }
                }
                self.depth += 1;
                let tname = format!("row{}", self.depth);
                let body: String = parts
                    .iter()
                    .map(|p| format!("{tname} = {tname}.child({p});\n"))
                    .collect();
                format!(
                    "{{ let mut {tname} = View::row().style(&format!(\"items-center gap-1 {{}}\", {style}));\n{body}{tname}.build() }}"
                )
            }
            "popover" => {
                let open_e = props.remove("open").unwrap_or(Expr::Lit(Value::Bool(true)));
                let open_expr = self.test(&open_e)?;
                let px = props.remove("x");
                let py = props.remove("y");
                let pl = props.remove("placement");
                let on_dismiss = if let Some(od) = props.remove("ondismiss") {
                    format!("Some({})", self.action(&od, false)?)
                } else {
                    "None".to_owned()
                };
                let pl_expr = if let Some(pl_e) = pl {
                    format!(
                        "match ({}).as_str() {{ \"top\" => auto_ui_runtime::ui::view::PopoverPlacement::Top, \"top-start\" => auto_ui_runtime::ui::view::PopoverPlacement::TopStart, \"top-end\" => auto_ui_runtime::ui::view::PopoverPlacement::TopEnd, \"bottom\" => auto_ui_runtime::ui::view::PopoverPlacement::Bottom, \"bottom-start\" => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, \"bottom-end\" => auto_ui_runtime::ui::view::PopoverPlacement::BottomEnd, \"left\" => auto_ui_runtime::ui::view::PopoverPlacement::Left, \"right\" => auto_ui_runtime::ui::view::PopoverPlacement::Right, \"right-top\" => auto_ui_runtime::ui::view::PopoverPlacement::RightTop, \"modal\" => auto_ui_runtime::ui::view::PopoverPlacement::Modal, _ => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart }}",
                        self.string(&pl_e)?
                    )
                } else {
                    "auto_ui_runtime::ui::view::PopoverPlacement::BottomStart".to_owned()
                };
                let (anchor, content) = if px.is_some() || py.is_some() {
                    let xv = if let Some(e) = px {
                        format!("number(&({})).unwrap_or(0.0) as f32", self.expr(&e)?)
                    } else {
                        "0.0".to_owned()
                    };
                    let yv = if let Some(e) = py {
                        format!("number(&({})).unwrap_or(0.0) as f32", self.expr(&e)?)
                    } else {
                        "0.0".to_owned()
                    };
                    (
                        format!(
                            "auto_ui_runtime::ui::view::PopoverAnchor::Point {{ x: {xv}, y: {yv} }}"
                        ),
                        self.group(nodes, "col", style.clone(), "")?,
                    )
                } else {
                    let mut pr = StoreReader::new(nodes.to_vec());
                    if !pr.peek().is_empty() {
                        let first = if pr.accept("if") {
                            let pa = format!("pa{}", self.depth);
                            self.depth += 1;
                            let cond_body = self.conditional(&mut pr, &pa)?;
                            self.depth -= 1;
                            format!("{{ let mut {pa} = View::col(); {cond_body} {pa}.build() }}")
                        } else {
                            self.node(&mut pr)?
                        };
                        if !pr.peek().is_empty() {
                            (
                                format!(
                                    "auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new({first}))"
                                ),
                                self.group(&pr.tokens[pr.at..], "col", style.clone(), "")?,
                            )
                        } else {
                            (
                                "auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::Empty))".to_owned(),
                                first,
                            )
                        }
                    } else {
                        (
                            "auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::Empty))".to_owned(),
                            "View::Empty".to_owned(),
                        )
                    }
                };
                format!(
                    "View::Popover {{ anchor: {anchor}, content: Box::new({content}), placement: {pl_expr}, open: {open_expr}, on_dismiss: {on_dismiss} }}"
                )
            }
            "spacer" => {
                if !nodes.is_empty() {
                    return Err("aace.store_view/unexpected spacer children".to_owned());
                }
                format!("View::container(View::Empty).style({style}).build()")
            }
            "window_thumbnail" => {
                let wid = self.string(
                    &props
                        .remove("wid")
                        .unwrap_or_else(|| Expr::Lit(Value::String(String::new()))),
                )?;
                let fb = self.string(
                    &props
                        .remove("fallback_icon")
                        .unwrap_or_else(|| Expr::Lit(Value::String("app-window".to_owned()))),
                )?;
                if !nodes.is_empty() {
                    return Err("aace.store_view/unexpected window_thumbnail children".to_owned());
                }
                format!(
                    "View::WindowThumbnail {{ wid: {wid}, fallback_icon: {fb}, style: Style::parse({style}).ok() }}"
                )
            }
            "workspace_preview" => {
                let ws = self.string(
                    &props
                        .remove("ws")
                        .unwrap_or_else(|| Expr::Lit(Value::String(String::new()))),
                )?;
                let fb = self.string(
                    &props
                        .remove("fallback")
                        .or_else(|| props.remove("fallback_icon"))
                        .unwrap_or_else(|| Expr::Lit(Value::String("app-window".to_owned()))),
                )?;
                if !nodes.is_empty() {
                    return Err("aace.store_view/unexpected workspace_preview children".to_owned());
                }
                format!(
                    "View::WorkspacePreview {{ ws: {ws}, fallback_icon: {fb}, style: Style::parse({style}).ok() }}"
                )
            }
            "taskbar" => self.group(nodes, "row", style.clone(), "")?,
            "code_editor" => {
                let key_expr = self.string(
                    &props
                        .remove("key")
                        .unwrap_or_else(|| Expr::Lit(Value::String("editor".to_owned()))),
                )?;
                let val_expr = self.string(
                    &props
                        .remove("content")
                        .or_else(|| props.remove("value"))
                        .unwrap_or_else(|| Expr::Lit(Value::String(String::new()))),
                )?;
                let lang_expr = self.string(
                    &props
                        .remove("lang")
                        .unwrap_or_else(|| Expr::Lit(Value::String("auto".to_owned()))),
                )?;
                let line_nums = if let Some(e) = props.remove("line_numbers") {
                    self.test(&e)?
                } else {
                    "true".to_owned()
                };
                let wrap_expr = if let Some(e) = props.remove("wrap") {
                    self.test(&e)?
                } else {
                    "false".to_owned()
                };
                let readonly_expr = if let Some(e) = props.remove("readonly") {
                    self.test(&e)?
                } else {
                    "false".to_owned()
                };
                let show_expr = if let Some(e) = props.remove("show") {
                    Some(self.test(&e)?)
                } else {
                    None
                };
                let tab_w = if let Some(e) = props.remove("tab_width") {
                    format!(
                        "usize::try_from(integer(&({})).unwrap_or(4)).unwrap_or(4).max(1)",
                        self.expr(&e)?
                    )
                } else {
                    "4".to_owned()
                };
                props.remove("insert_spaces");
                props.remove("show_whitespace");
                let mut on_chg = "None".to_owned();
                if let Some(ev) = props.remove("oninput") {
                    let ref_e = match &ev {
                        Expr::Call(c, _) => c.as_ref(),
                        other => other,
                    };
                    if let Expr::Model(mn) = ref_e {
                        if let Some(&fi) = self.p.names.get(&(self.module.clone(), mn.clone())) {
                            let f = &self.p.functions[fi];
                            if f.params.is_empty() {
                                on_chg = format!("Some(AppMsg::{})", f.name);
                            } else if f.params.len() == 1
                                && matches!(f.params[0].1.as_str(), "str" | "Str")
                            {
                                on_chg = format!(
                                    "Some(AppMsg::{}(format!(\"__aace_ce_key__:{{}}\", {key_expr})))",
                                    f.name
                                );
                            } else if f.params.len() == 1 {
                                on_chg = format!(
                                    "Some(AppMsg::{}(V::String(format!(\"__aace_ce_key__:{{}}\", {key_expr}))))",
                                    f.name
                                );
                            } else {
                                on_chg = format!("Some({})", self.action(&ev, false)?);
                            }
                        } else {
                            on_chg = format!("Some({})", self.action(&ev, false)?);
                        }
                    } else {
                        on_chg = format!("Some({})", self.action(&ev, false)?);
                    }
                }
                let on_cur = if let Some(ev) = props.remove("oncursor") {
                    format!("Some({})", self.action(&ev, false)?)
                } else {
                    "None".to_owned()
                };
                let mut on_ctx = "None".to_owned();
                if let Some(ev) = props.remove("oncontextmenu") {
                    let ref_e = match &ev {
                        Expr::Call(c, _) => c.as_ref(),
                        other => other,
                    };
                    if let Expr::Model(mn) = ref_e {
                        if let Some(&fi) = self.p.names.get(&(self.module.clone(), mn.clone())) {
                            let f = &self.p.functions[fi];
                            if f.params.is_empty() {
                                on_ctx = format!("Some(AppMsg::{})", f.name);
                            } else if f.params.len() == 2 {
                                on_ctx = format!("Some(AppMsg::{}(V::from(0), V::from(0)))", f.name);
                            }
                        }
                    }
                }
                if !nodes.is_empty() {
                    return Err("aace.store_view/unexpected code_editor children".to_owned());
                }
                let ed = format!(
                    "View::CodeEditor {{ key: {key_expr}, value: {val_expr}, lang: {lang_expr}, line_numbers: {line_nums}, wrap: {wrap_expr}, vi: false, highlight_current_line: true, readonly: {readonly_expr}, tab_width: {tab_w}, font_size: 13.0, on_change: {on_chg}, on_cursor: {on_cur}, on_context_menu: {on_ctx}, search: String::new(), style: Style::parse({style}).ok() }}"
                );
                if let Some(se) = show_expr {
                    format!("if {se} {{ {ed} }} else {{ View::Empty }}")
                } else {
                    ed
                }
            }
            "autodown" | "autodown_editor" => {
                let mut key_expr = self.string(
                    &props
                        .remove("key")
                        .unwrap_or_else(|| Expr::Lit(Value::String(kind.to_owned()))),
                )?;
                let val_expr = self.string(
                    &props
                        .remove("content")
                        .or_else(|| props.remove("value"))
                        .unwrap_or_else(|| Expr::Lit(Value::String(String::new()))),
                )?;
                let is_final = if let Some(e) = props.remove("final") {
                    self.test(&e)?
                } else {
                    "true".to_owned()
                };
                let mut on_link = "None".to_owned();
                if let Some(ev) = props.remove("on:open-wiki-link") {
                    let ref_e = match &ev {
                        Expr::Call(c, _) => c.as_ref(),
                        other => other,
                    };
                    if let Expr::Model(mn) = ref_e {
                        if let Some(&fi) = self.p.names.get(&(self.module.clone(), mn.clone())) {
                            let f = &self.p.functions[fi];
                            if f.params.len() == 2 {
                                let p0 = if matches!(f.params[0].1.as_str(), "str" | "Str") {
                                    "m.target"
                                } else {
                                    "V::String(m.target)"
                                };
                                let p1 = if matches!(f.params[1].1.as_str(), "str" | "Str") {
                                    "m.anchor"
                                } else {
                                    "V::String(m.anchor)"
                                };
                                on_link = format!(
                                    "Some(auto_ui_runtime::ui::view::LinkCallback::new(|m| AppMsg::{}({p0}, {p1})))",
                                    f.name
                                );
                            }
                        }
                    }
                }
                let mut on_change = "None".to_owned();
                let ev_chg = props.remove("oninput").or_else(|| props.remove("onchange"));
                if let Some(ev) = ev_chg {
                    let ref_e = match &ev {
                        Expr::Call(c, _) => c.as_ref(),
                        other => other,
                    };
                    if let Expr::Model(mn) = ref_e {
                        let mname = self.p.name(&self.module, mn);
                        if self.p.messages.get(&mname).is_some_and(|v| v.is_empty()) {
                            on_change = format!("Some(AppMsg::{mname})");
                        }
                    }
                }
                for opt_k in [
                    "format",
                    "doc_links",
                    "lossless_mode",
                    "doc_uid",
                    "doc_key",
                    "doc_rev",
                    "can_edit",
                    "show_actions",
                    "dark_mode",
                    "placeholder",
                    "reading_mode",
                    "reading_chapter_id",
                    "reading_card_id",
                    "reading_target_id",
                    "onbookselect",
                    "on:open-doc-link",
                    "on:rich-patch",
                    "on:rich-fallback",
                    "on:rich-undo",
                    "on:rich-redo",
                ] {
                    props.remove(opt_k);
                }
                if !nodes.is_empty() {
                    return Err(format!("aace.store_view/unexpected {kind} children"));
                }
                if kind == "autodown" {
                    key_expr = format!(
                        "auto_ui_runtime::ui::autodown_editor::core::read_view_key(&({key_expr}))"
                    );
                }
                format!(
                    "View::col().style({style}).child(View::AutodownEditor {{ key: {key_expr}, value: {val_expr}, is_final: {is_final}, on_change: {on_change}, on_focus: None, on_link: {on_link}, placeholder: None, style: None }}).build()"
                )
            }
            "row"
            | "col"
            | "div"
            | "span"
            | "p"
            | "h3"
            | "h4"
            | "code"
            | "pre"
            | "container"
            | "aside"
            | "main"
            | "header"
            | "footer"
            | "section"
            | "nav"
            | "article"
            | "label"
            | "popover-trigger"
            | "popover-content"
            | "thead"
            | "tbody"
            | "tr"
            | "th"
            | "td"
            | "select"
            | "sidebar"
            | "sidebar_provider"
            | "sidebar_header"
            | "sidebar_footer"
            | "sidebar_inset"
            | "sidebar_content"
            | "sidebar_group"
            | "sidebar_group_label"
            | "sidebar_group_content"
            | "sidebar_menu"
            | "sidebar_menu_item" => {
                let extra_cls = match kind {
                    "sidebar_group_label" => Some("px-2 py-1 text-xs text-muted-foreground"),
                    "sidebar_content" => Some("w-full flex-1 overflow-y-auto"),
                    "sidebar_group_content" | "sidebar_menu_item" => Some("w-full"),
                    "sidebar_group" | "sidebar_menu" => Some("w-full gap-1"),
                    _ => None,
                };
                if let Some(ec) = extra_cls {
                    *style = self.suffix_style(style, ec);
                }
                if kind == "sidebar_provider" {
                    if let Some(s) = Self::static_str(style) {
                        let replaced: Vec<&str> = s
                            .split_whitespace()
                            .map(|tok| if tok == "w-auto" { "w-full" } else { tok })
                            .collect();
                        *style = rust_quote(&replaced.join(" "));
                    }
                }
                let container = if matches!(kind, "row" | "span" | "tr" | "select") {
                    "row"
                } else {
                    "col"
                };
                for k in [
                    "key",
                    "style_obj",
                    "draggable",
                    "title",
                    "id",
                    "tabindex",
                    "row-height",
                    "list-top",
                    "item-count",
                    "positioned-children",
                    "retain-hidden",
                    "scroll-anchor",
                ] {
                    props.remove(k);
                }
                if kind == "select" {
                    props.remove("value");
                    props.remove("onchange");
                    props.remove("disabled");
                }
                let ev_keys: Vec<String> = props
                    .keys()
                    .filter(|k| {
                        matches!(
                            k.as_str(),
                            "ondragstart"
                                | "ondragover.prevent"
                                | "ondrop"
                                | "onfocus"
                                | "onblur"
                                | "ondblclick"
                        ) || k.starts_with("onkeydown.")
                    })
                    .cloned()
                    .collect();
                for ek in ev_keys {
                    if let Some(ev) = props.remove(&ek) {
                        let _ = self.action(&ev, false)?;
                    }
                }
                let on_enter = if let Some(ev) = props.remove("onmouseenter") {
                    format!("Some({})", self.action(&ev, false)?)
                } else {
                    "None".to_owned()
                };
                let on_exit = if let Some(ev) = props.remove("onmouseleave") {
                    format!("Some({})", self.action(&ev, false)?)
                } else {
                    "None".to_owned()
                };
                let ctx_ev = props
                    .remove("oncontextmenu.prevent")
                    .or_else(|| props.remove("oncontextmenu"));
                let on_ctx = if let Some(ev) = ctx_ev {
                    format!("Some({})", self.action(&ev, false)?)
                } else {
                    "None".to_owned()
                };

                if matches!(
                    kind,
                    "span" | "p" | "h3" | "h4" | "code" | "pre" | "label" | "div" | "th" | "td"
                ) && props.contains_key("text")
                    && nodes.is_empty()
                {
                    let stext = props.remove("text").unwrap();
                    format!(
                        "View::row().style({style}).child(crate::display_text({}, {style})).build()",
                        self.string(&stext)?
                    )
                } else if props.contains_key("onclick")
                    && on_enter == "None"
                    && on_exit == "None"
                    && on_ctx == "None"
                {
                    let oc = props.remove("onclick").unwrap();
                    let action = self.action(&oc, false)?;
                    self.button_content += 1;
                    let content = self.group(nodes, container, "\"w-full\"".to_owned(), "")?;
                    self.button_content -= 1;
                    format!(
                        "label_button(View::Button {{ label:String::new(), onclick:{action}, disabled:false, content:Some(Box::new({content})), style:Style::parse({style}).ok(), on_right_click:None, keyboard:None }})"
                    )
                } else if props.contains_key("onclick")
                    || on_enter != "None"
                    || on_exit != "None"
                    || on_ctx != "None"
                {
                    let on_click = if let Some(ev) = props.remove("onclick") {
                        format!("Some({})", self.action(&ev, false)?)
                    } else {
                        "None".to_owned()
                    };
                    let inner = self.group(nodes, container, style.clone(), "")?;
                    format!(
                        "View::MouseArea {{ content: Box::new({inner}), on_enter: {on_enter}, on_exit: {on_exit}, on_double_click: None, on_click: {on_click}, on_context_menu: {on_ctx}, on_release: None, on_move: None, logical_extent: None, style: None }}"
                    )
                } else {
                    self.group(nodes, container, style.clone(), "")?
                }
            }
            "input" | "textarea" => {
                if kind == "input"
                    && matches!(props.get("type"), Some(Expr::Lit(Value::String(t))) if t == "checkbox")
                {
                    props.remove("type");
                    let cb_ev = props
                        .remove("onclick")
                        .or_else(|| props.remove("onchange"))
                        .or_else(|| props.remove("ontoggle"));
                    let action = if let Some(ev) = cb_ev {
                        self.action(&ev, false)?
                    } else {
                        self.no_action().to_owned()
                    };
                    let checked = self.test(
                        &props
                            .remove("checked")
                            .unwrap_or(Expr::Lit(Value::Bool(false))),
                    )?;
                    let clabel = self.string(
                        &props
                            .remove("text")
                            .unwrap_or_else(|| Expr::Lit(Value::String(String::new()))),
                    )?;
                    props.remove("disabled");
                    if !nodes.is_empty() {
                        return Err("aace.store_view/unexpected checkbox children".to_owned());
                    }
                    format!(
                        "View::Checkbox {{is_checked:{checked}, label:{clabel}, on_toggle:Some({action}), style:Style::parse({style}).ok()}}"
                    )
                } else {
                    let binding = props.remove("value");
                    let input_type = props.remove("type");
                    let mut password = false;
                    if let Some(it) = input_type {
                        let Expr::Lit(Value::String(ref ts)) = it else {
                            return Err(format!("aace.store_view/unsupported input type {it:?}"));
                        };
                        if !matches!(
                            ts.as_str(),
                            "password"
                                | "text"
                                | "number"
                                | "search"
                                | "email"
                                | "url"
                                | "date"
                                | "time"
                        ) {
                            return Err(format!("aace.store_view/unsupported input type {it:?}"));
                        }
                        password = ts == "password";
                        if password && kind != "input" {
                            return Err(
                                "aace.store_view/password requires single-line input".to_owned()
                            );
                        }
                    }
                    let placeholder = self.string(
                        &props
                            .remove("placeholder")
                            .unwrap_or_else(|| Expr::Lit(Value::String(String::new()))),
                    )?;
                    let target = props.remove("oninput").or_else(|| props.remove("onchange"));
                    let mut field_opt: Option<String> = None;
                    let val_expr = if let Some(ref b) = binding {
                        let is_model_bind = matches!(b, Expr::Model(_))
                            || matches!(b, Expr::Member(o, _) if matches!(o.as_ref(), Expr::Model(s) if s == "store"));
                        if is_model_bind {
                            let fk = self.field_key(b)?;
                            self.inputs.insert(fk.clone());
                            field_opt = Some(fk.clone());
                            format!("text(&self.model[\"{fk}\"])")
                        } else {
                            self.string(b)?
                        }
                    } else {
                        "String::new()".to_owned()
                    };
                    let mut s_out = format!("View::{kind}({placeholder}).value({val_expr})");
                    if password {
                        s_out.push_str(".password()");
                    }
                    if let Some(tgt) = target {
                        let implicit = match &binding {
                            Some(Expr::Model(mn)) => self
                                .p
                                .inline_inputs
                                .get(&(self.module.clone(), mn.clone()))
                                .cloned(),
                            _ => None,
                        };
                        let callback = if let Some(imp) = implicit {
                            format!("AppMsg::{imp}")
                        } else {
                            self.action(&tgt, true)?
                        };
                        if props.remove("id").is_some() {
                            let tail = callback.rsplit("::").next().unwrap_or(&callback);
                            let pfx = format!("{}_", self.module);
                            let stripped = tail.strip_prefix(&pfx).unwrap_or(tail).to_owned();
                            self.focus_inputs.insert(stripped, placeholder.clone());
                        }
                        s_out.push_str(&format!(".on_text({callback})"));
                        if password {
                            if let Some(ref fk) = field_opt {
                                if !self.sensitive_fields.contains(fk) {
                                    self.sensitive_fields.push(fk.clone());
                                }
                                let msg_name = callback
                                    .rsplit("::")
                                    .next()
                                    .unwrap_or(&callback)
                                    .to_owned();
                                if !self.sensitive_messages.contains(&msg_name) {
                                    self.sensitive_messages.push(msg_name);
                                }
                            }
                        }
                    } else {
                        props.remove("id");
                    }
                    if kind == "textarea" {
                        let ctrl_key = field_opt.unwrap_or_else(|| {
                            format!("{}_ro_{}", self.module, self.controls[kind])
                        });
                        s_out.push_str(&format!(".controlled(\"{ctrl_key}\".into())"));
                    }
                    if props.contains_key("label") || props.contains_key("validationMessage") {
                        let lbl = self.string(
                            &props
                                .remove("label")
                                .unwrap_or_else(|| Expr::Lit(Value::String(String::new()))),
                        )?;
                        let valm = self.string(
                            &props
                                .remove("validationMessage")
                                .unwrap_or_else(|| Expr::Lit(Value::String(String::new()))),
                        )?;
                        s_out.push_str(&format!(".accessibility({lbl}, {valm})"));
                    }
                    let kd_keys: Vec<String> = props
                        .keys()
                        .filter(|k| k.starts_with("onkeydown."))
                        .cloned()
                        .collect();
                    let mut nav_keys = Vec::new();
                    for kb in kd_keys {
                        let ev = props.remove(&kb).unwrap();
                        let kpart = kb.split('.').nth(1).unwrap_or("");
                        nav_keys.push(format!("(\"{kpart}\".into(), {})", self.action(&ev, false)?));
                    }
                    if !nav_keys.is_empty() {
                        s_out.push_str(&format!(".navigation(vec![{}])", nav_keys.join(", ")));
                    }
                    if let Some(ev) = props
                        .remove("onenter")
                        .or_else(|| props.remove("onenter.exact"))
                    {
                        s_out.push_str(&format!(".on_submit({})", self.action(&ev, false)?));
                    }
                    for opt in [
                        "oncompositionstart",
                        "oncompositionend",
                        "onfocus",
                        "onblur",
                        "aria-label",
                        "aria-describedby",
                        "aria-invalid",
                        "required",
                        "readonly",
                        "title",
                        "height",
                        "width",
                        "rows",
                        "cols",
                    ] {
                        props.remove(opt);
                    }
                    if let Some(dis) = props.remove("disabled") {
                        s_out.push_str(&format!(".disabled({})", self.test(&dis)?));
                    }
                    s_out.push_str(&format!(".style({style}).build()"));
                    if !nodes.is_empty() {
                        return Err(format!("aace.store_view/unexpected children of {kind}"));
                    }
                    s_out
                }
            }
            "option" => {
                props.remove("value");
                props.remove("selected");
                let olabel = props
                    .remove("text")
                    .or(label)
                    .unwrap_or_else(|| Expr::Lit(Value::String(String::new())));
                if !nodes.is_empty() {
                    return Err("aace.store_view/unexpected option children".to_owned());
                }
                if let Some(oc) = props.remove("onclick") {
                    let oact = self.action(&oc, false)?;
                    format!(
                        "View::Button {{label:{}, onclick:{oact}, disabled:false, content:None, style:Style::parse({style}).ok(), on_right_click:None, keyboard:None}}",
                        self.string(&olabel)?
                    )
                } else {
                    format!("crate::display_text({}, {style})", self.string(&olabel)?)
                }
            }
            "checkbox" => {
                let cb_ev = props
                    .remove("onclick")
                    .or_else(|| props.remove("onchange"))
                    .or_else(|| props.remove("ontoggle"));
                let action = if let Some(ev) = cb_ev {
                    self.action(&ev, false)?
                } else {
                    self.no_action().to_owned()
                };
                let checked = self.test(
                    &props
                        .remove("checked")
                        .ok_or("aace.store_view/missing checkbox checked")?,
                )?;
                let clabel = self.string(
                    &props
                        .remove("text")
                        .unwrap_or_else(|| Expr::Lit(Value::String(String::new()))),
                )?;
                props.remove("disabled");
                if !nodes.is_empty() {
                    return Err("aace.store_view/unexpected checkbox children".to_owned());
                }
                format!(
                    "View::Checkbox {{is_checked:{checked}, label:{clabel}, on_toggle:Some({action}), style:Style::parse({style}).ok()}}"
                )
            }
            "progress" => {
                let value = self.expr(
                    &props
                        .remove("value")
                        .ok_or("aace.store_view/missing progress value")?,
                )?;
                let maximum = self.expr(&props.remove("max").unwrap_or(Expr::Lit(Value::from(100))))?;
                let onseek = props.remove("onseek");
                if !nodes.is_empty() {
                    return Err("aace.store_view/progress expects no children".to_owned());
                }
                let progress_expr = format!(
                    "(number(&({value})).unwrap_or(0.0) / number(&({maximum})).unwrap_or(100.0).max(1e-6)) as f32"
                );
                if let Some(os) = onseek {
                    let (ref_e, sargs): (&Expr, &[Expr]) = match &os {
                        Expr::Call(c, a) => (c.as_ref(), a.as_slice()),
                        other => (other, &[]),
                    };
                    let Expr::Model(mn) = ref_e else {
                        return Err(format!("aace.store_view/expected seek message {os:?}"));
                    };
                    let sname = self.p.name(&self.module, mn);
                    let stypes = self.p.messages[&sname].clone();
                    let mut bindings = Vec::new();
                    let mut values = Vec::new();
                    for (idx, arg) in sargs.iter().enumerate() {
                        if matches!(arg, Expr::Id(s) if s == "$0" || s == "$event") {
                            values.push("_frac as f64".to_owned());
                        } else {
                            let var = format!("_s{idx}");
                            let rty = view_rust_type(&stypes[idx]);
                            bindings.push(format!(
                                "let {var}: {rty} = serde_json::from_value({}).unwrap();",
                                self.expr(arg)?
                            ));
                            values.push(format!("{var}.clone()"));
                        }
                    }
                    if sargs.is_empty() && stypes.len() == 1 {
                        values.push("_frac as f64".to_owned());
                    }
                    let handler = format!(
                        "Some(auto_ui_runtime::ui::view::PointerMoveHandler::new({{ {} move |_frac: f32, _| AppMsg::{sname}({}) }}))",
                        bindings.join(" "),
                        values.join(", ")
                    );
                    format!(
                        "View::ProgressBar {{ progress: {progress_expr}, style: Style::parse({style}).ok(), on_seek: {handler} }}"
                    )
                } else {
                    format!("View::progress_bar_styled({progress_expr}, {style})")
                }
            }
            "video" => {
                if !nodes.is_empty() {
                    return Err("aace.store_view/video expects no children".to_owned());
                }
                self.has_video = true;
                if self.p.routes.iter().any(|(_, m)| m == &self.module) {
                    self.media_pages.insert(self.module.clone());
                }
                let media = self.string(
                    &props
                        .remove("src")
                        .ok_or("aace.store_view/missing video src")?,
                )?;
                let controls = self.test(
                    &props
                        .remove("controls")
                        .unwrap_or(Expr::Lit(Value::Bool(false))),
                )?;
                let title = if let Some(e) = props.remove("title") {
                    Some(self.string(&e)?)
                } else {
                    None
                };
                let paused = if let Some(e) = props.remove("paused") {
                    self.test(&e)?
                } else {
                    "true".to_owned()
                };
                let position = if let Some(e) = props.remove("position") {
                    format!("number(&({}))", self.expr(&e)?)
                } else {
                    "None".to_owned()
                };
                let seek_rev = if let Some(e) = props.remove("seekRevision") {
                    format!("integer(&({})).map(|v| v as i64)", self.expr(&e)?)
                } else {
                    "None".to_owned()
                };
                let volume = if let Some(e) = props.remove("volume") {
                    format!("integer(&({})).unwrap_or(100)", self.expr(&e)?)
                } else {
                    "100".to_owned()
                };
                let muted = if let Some(e) = props.remove("muted") {
                    self.test(&e)?
                } else {
                    "false".to_owned()
                };
                let rate = if let Some(e) = props.remove("rate") {
                    format!("number(&({})).unwrap_or(1.0)", self.expr(&e)?)
                } else {
                    "1.0".to_owned()
                };
                let res_id = if let Some(e) = props.remove("resourceId") {
                    Some(self.string(&e)?)
                } else {
                    None
                };
                let res_rev = if let Some(e) = props.remove("resourceRevision") {
                    Some(self.string(&e)?)
                } else {
                    None
                };
                let sess_key = if let Some(e) = props.remove("sessionKey") {
                    Some(self.string(&e)?)
                } else {
                    None
                };
                for k in ["playsinline", "preload", "controlRevision", "onaudiotrack"] {
                    props.remove(k);
                }
                let vkey = if let Some(e) = props.remove("key") {
                    Some(self.string(&e)?)
                } else {
                    None
                };
                let media_cb =
                    |props: &mut BTreeMap<String, Expr>, prop_name: &str, variant: &str| -> Result<String, String> {
                        let Some(ev) = props.remove(prop_name) else {
                            return Ok("None".to_owned());
                        };
                        let (ref_e, margs): (&Expr, &[Expr]) = match &ev {
                            Expr::Call(c, a) => (c.as_ref(), a.as_slice()),
                            other => (other, &[]),
                        };
                        let Expr::Model(mn) = ref_e else {
                            return Err(format!("aace.store_view/expected media message {ev:?}"));
                        };
                        if margs.len() > 1 {
                            return Err(format!("aace.store_view/expected media message {ev:?}"));
                        }
                        let mname = self.p.name(&self.module, mn);
                        let call_expr = if self
                            .p
                            .messages
                            .get(&mname)
                            .is_none_or(|v| v.is_empty())
                        {
                            format!("AppMsg::{mname}")
                        } else {
                            format!("AppMsg::{mname}(v)")
                        };
                        Ok(format!(
                            "Some(auto_ui_runtime::ui::view::MediaEventHandler::new(|payload| match payload {{ auto_ui_runtime::ui::view::MediaEventPayload::{variant}(v) => {call_expr}, _ => unreachable!() }}))"
                        ))
                    };
                let on_time = media_cb(props, "ontimeupdate", "Time")?;
                let on_meta = media_cb(props, "onloadedmetadata", "Duration")?;
                let on_play = media_cb(props, "onplaystatechange", "Playing")?;
                let on_err = media_cb(props, "onmediaerror", "Error")?;
                let on_ended = if let Some(ev) = props.remove("onended") {
                    format!("Some({})", self.action(&ev, false)?)
                } else {
                    "None".to_owned()
                };
                let on_click_ev = props.remove("onclick");
                let tracking = if let Some(obs) = props.remove("onmediaobserved") {
                    let (ref_e, oargs): (&Expr, &[Expr]) = match &obs {
                        Expr::Call(c, a) => (c.as_ref(), a.as_slice()),
                        other => (other, &[]),
                    };
                    let Expr::Model(mn) = ref_e else {
                        return Err(format!("aace.store_view/expected observation message {obs:?}"));
                    };
                    if oargs.len() > 1 {
                        return Err(format!("aace.store_view/expected observation message {obs:?}"));
                    }
                    let oname = self.p.name(&self.module, mn);
                    let rid_expr = res_id.unwrap_or_else(|| "String::new()".to_owned());
                    let rrev_expr = res_rev.unwrap_or_else(|| "String::new()".to_owned());
                    let sk_expr = match &sess_key {
                        Some(sk) => format!("Some({sk}).filter(|s: &String| !s.is_empty())"),
                        None => "None".to_owned(),
                    };
                    format!(
                        "Some(auto_ui_runtime::ui::view::TrackedVideo {{ identity: [{rid_expr}, {rrev_expr}], session_key: {sk_expr}, observed: auto_ui_runtime::ui::view::MediaEventHandler::new(|payload| match payload {{ auto_ui_runtime::ui::view::MediaEventPayload::Observation(s) => AppMsg::{oname}(s), _ => unreachable!() }}) }})"
                    )
                } else {
                    "None".to_owned()
                };
                let media_key = match sess_key.or(vkey) {
                    Some(mk) => format!("Some({mk}).filter(|s: &String| !s.is_empty())"),
                    None => "None".to_owned(),
                };
                let label_expr = title.unwrap_or_else(|| "src.clone()".to_owned());
                let video_expr = format!(
                    "{{ let src = crate::aace_video_src({media}); View::Video {{ label:{label_expr}, src, paused:{paused}, position:{position}, seek_revision:{seek_rev}, tracking:{tracking}, volume:{volume}, muted:{muted}, rate:{rate}, on_time_update:{on_time}, on_loaded_metadata:{on_meta}, on_play_state:{on_play}, on_ended:{on_ended}, on_media_error:{on_err}, media_key:{media_key}, style:Style::parse({style}).ok(), controls:{controls} }} }}"
                );
                if let Some(oce) = on_click_ev {
                    let oc = self.action(&oce, false)?;
                    format!(
                        "View::MouseArea {{ content: Box::new({video_expr}), on_enter: None, on_exit: None, on_double_click: None, on_click: Some({oc}), on_context_menu: None, on_release: None, on_move: None, logical_extent: None, style: Style::parse({style}).ok() }}"
                    )
                } else {
                    video_expr
                }
            }
            "svg" => {
                props.remove("key");
                self.depth += 1;
                let buf = format!("_svg{}", self.depth);
                let mut attr_lines = Vec::new();
                let keys: Vec<String> = props.keys().cloned().collect();
                for k in keys {
                    let v = props.remove(&k).unwrap();
                    attr_lines.push(format!(
                        "{buf}.push_str(\" {k}=\\\"\"); svg_escape(&mut {buf}, &({})); {buf}.push('\"');",
                        self.string(&v)?
                    ));
                }
                let body_lines = self.svg_children(&mut StoreReader::new(nodes.to_vec()), &buf)?;
                self.depth -= 1;
                format!(
                    "{{ let mut {buf} = String::from(\"svgdoc:<svg xmlns=\\\"http://www.w3.org/2000/svg\\\"\"); {} {buf}.push('>'); {body_lines} {buf}.push_str(\"</svg>\"); View::image_styled({buf}, {style}) }}",
                    attr_lines.join(" ")
                )
            }
            "mouse-area" => {
                for k in ["key", "title", "sample-button-positions", "escape-active"] {
                    props.remove(k);
                }
                let on_enter = if let Some(ev) = props.remove("onmouseenter") {
                    format!("Some({})", self.action(&ev, false)?)
                } else {
                    "None".to_owned()
                };
                let on_exit = if let Some(ev) = props.remove("onmouseleave") {
                    format!("Some({})", self.action(&ev, false)?)
                } else {
                    "None".to_owned()
                };
                let mut on_click = if let Some(ev) = props.remove("onclick") {
                    format!("Some({})", self.action(&ev, false)?)
                } else {
                    "None".to_owned()
                };
                if let Some(ev) = props
                    .remove("onmousedown.prevent")
                    .or_else(|| props.remove("onmousedown"))
                {
                    let md = self.action(&ev, false)?;
                    if on_click == "None" {
                        on_click = format!("Some({md})");
                    }
                }
                let on_dbl = if let Some(ev) = props.remove("ondblclick") {
                    format!("Some({})", self.action(&ev, false)?)
                } else {
                    "None".to_owned()
                };
                let on_ctx = if let Some(ev) = props
                    .remove("oncontextmenu.prevent")
                    .or_else(|| props.remove("oncontextmenu"))
                {
                    format!("Some({})", self.action(&ev, false)?)
                } else {
                    "None".to_owned()
                };
                let on_rel = if let Some(ev) = props.remove("onmouseup") {
                    format!("Some({})", self.action(&ev, false)?)
                } else {
                    "None".to_owned()
                };
                let kd_keys: Vec<String> = props
                    .keys()
                    .filter(|k| k.starts_with("onkeydown."))
                    .cloned()
                    .collect();
                for k in kd_keys {
                    let ev = props.remove(&k).unwrap();
                    let _ = self.action(&ev, false)?;
                }
                let on_move = if let Some(mv) = props.remove("onmousemove") {
                    let ref_e = match &mv {
                        Expr::Call(c, _) => c.as_ref(),
                        other => other,
                    };
                    let Expr::Model(mn) = ref_e else {
                        return Err(format!("aace.store_view/expected pointer move message {mv:?}"));
                    };
                    let mname = self.p.name(&self.module, mn);
                    let mtypes = self
                        .p
                        .messages
                        .get(&mname)
                        .cloned()
                        .unwrap_or_else(|| vec!["float".to_owned(), "float".to_owned()]);
                    let mv_arg = |var: &str, ty: &str| match ty {
                        "float" => format!("{var} as f64"),
                        "int" => format!("{var} as i32"),
                        _ => format!("V::from({var} as f64)"),
                    };
                    let ax = mv_arg("x", mtypes.first().map(|s| s.as_str()).unwrap_or("float"));
                    let ay = mv_arg("y", mtypes.get(1).map(|s| s.as_str()).unwrap_or("float"));
                    format!(
                        "Some(auto_ui_runtime::ui::view::PointerMoveHandler::new(move |x: f32, y: f32| AppMsg::{mname}({ax}, {ay})))"
                    )
                } else {
                    "None".to_owned()
                };
                let extent = if let Some(cn) = props.remove("coords") {
                    let Expr::Lit(Value::String(ref cs)) = cn else {
                        return Err(format!("aace.store_view/invalid coords {cn:?}"));
                    };
                    let Some((cw, ch)) = cs.split_once('x') else {
                        return Err(format!("aace.store_view/invalid coords {cn:?}"));
                    };
                    let w: f64 = cw.parse().map_err(|_| format!("invalid coords {cs}"))?;
                    let h: f64 = ch.parse().map_err(|_| format!("invalid coords {cs}"))?;
                    format!("Some(({w:?}_f32, {h:?}_f32))")
                } else {
                    "None".to_owned()
                };
                let content = if !nodes.is_empty() {
                    self.group(nodes, "col", "\"w-full h-full\"".to_owned(), "")?
                } else {
                    "View::row().style(\"w-full h-full\").build()".to_owned()
                };
                format!(
                    "View::MouseArea {{ content: Box::new({content}), on_enter: {on_enter}, on_exit: {on_exit}, on_double_click: {on_dbl}, on_click: {on_click}, on_context_menu: {on_ctx}, on_release: {on_rel}, on_move: {on_move}, logical_extent: {extent}, style: Style::parse({style}).ok() }}"
                )
            }
            "canvas" => {
                let scene = props
                    .remove("scene")
                    .ok_or("aace.store_view/missing canvas scene")?;
                let Expr::Model(sn) = scene else {
                    return Err(format!(
                        "aace.store_view/expected model scene prefix on canvas: {scene:?}"
                    ));
                };
                let prefix = self.p.name(&self.module, &sn);
                let mut parts = Vec::new();
                for suffix in ["_pts", "_meta", "_nodes", "_edges", "_labels"] {
                    let fk = format!("{prefix}{suffix}");
                    if self.p.field_idx.contains_key(&fk) {
                        parts.push(format!("&self.model[\"{fk}\"]"));
                    } else {
                        parts.push("&serde_json::Value::Null".to_owned());
                    }
                }
                let scene_expr = format!("store_canvas_scene({})", parts.join(", "));
                let extent = if let Some(cn) = props.remove("coords") {
                    let Expr::Lit(Value::String(ref cs)) = cn else {
                        return Err(format!("aace.store_view/invalid canvas coords: {cn:?}"));
                    };
                    let Some((cw, ch)) = cs.split_once('x') else {
                        return Err(format!("aace.store_view/invalid canvas coords: {cn:?}"));
                    };
                    let w: f64 = cw.parse().map_err(|_| format!("invalid coords {cs}"))?;
                    let h: f64 = ch.parse().map_err(|_| format!("invalid coords {cs}"))?;
                    format!("Some(({w:.1}f32, {h:.1}f32))")
                } else {
                    "None".to_owned()
                };
                let clear = if let Some(ce) = props.remove("clear") {
                    format!("Some({})", self.string(&ce)?)
                } else {
                    "None".to_owned()
                };
                let pen_cb = |props: &mut BTreeMap<String, Expr>, ev_key: &str| -> Result<String, String> {
                    let Some(ev) = props.remove(ev_key) else {
                        return Ok("None".to_owned());
                    };
                    let ref_e = match &ev {
                        Expr::Call(c, _) => c.as_ref(),
                        other => other,
                    };
                    let Expr::Model(mn) = ref_e else {
                        return Err(format!("aace.store_view/unsupported canvas {ev_key}: {ev:?}"));
                    };
                    let fi = self.p.names[&(self.module.clone(), mn.clone())];
                    let fname = &self.p.functions[fi].name;
                    Ok(format!(
                        "Some(auto_ui_runtime::ui::view::PointerMoveHandler::new(|x, y| AppMsg::{fname}(x as f64, y as f64)))"
                    ))
                };
                let on_start = pen_cb(props, "onpenstart")?;
                let on_move = pen_cb(props, "onpenmove")?;
                let on_end = pen_cb(props, "onpenend")?;
                let on_hit = if let Some(ev) = props.remove("onhit") {
                    let ref_e = match &ev {
                        Expr::Call(c, _) => c.as_ref(),
                        other => other,
                    };
                    let Expr::Model(mn) = ref_e else {
                        return Err(format!("aace.store_view/unsupported canvas onhit: {ev:?}"));
                    };
                    let fi = self.p.names[&(self.module.clone(), mn.clone())];
                    let fname = &self.p.functions[fi].name;
                    format!(
                        "Some(auto_ui_runtime::ui::view::ElementHitHandler::new_labeled(|id| AppMsg::{fname}(id), {}))",
                        rust_quote(fname)
                    )
                } else {
                    "None".to_owned()
                };
                if !nodes.is_empty() {
                    return Err("aace.store_view/unexpected canvas children".to_owned());
                }
                format!(
                    "View::Canvas {{ scene: {scene_expr}, logical_extent: {extent}, clear: {clear}, on_pen_start: {on_start}, on_pen_move: {on_move}, on_pen_end: {on_end}, on_hit: {on_hit}, style: Style::parse({style}).ok() }}"
                )
            }
            "terminal" => {
                let tkey = self.string(
                    &props
                        .remove("key")
                        .unwrap_or_else(|| Expr::Lit(Value::String("terminal".to_owned()))),
                )?;
                let tcols = if let Some(e) = props.remove("cols") {
                    format!(
                        "integer(&({})).unwrap_or(80).clamp(1, 512) as u16",
                        self.expr(&e)?
                    )
                } else {
                    "80u16".to_owned()
                };
                let trows = if let Some(e) = props.remove("rows") {
                    format!(
                        "integer(&({})).unwrap_or(24).clamp(1, 256) as u16",
                        self.expr(&e)?
                    )
                } else {
                    "24u16".to_owned()
                };
                let tlines = if let Some(e) = props.remove("lines") {
                    format!(
                        "({}).as_array().map(|a| a.iter().map(text).collect::<Vec<String>>()).unwrap_or_default()",
                        self.expr(&e)?
                    )
                } else {
                    "Vec::new()".to_owned()
                };
                let tscroll = if let Some(e) = props.remove("scroll_offset") {
                    format!("integer(&({})).unwrap_or(0).max(0) as u16", self.expr(&e)?)
                } else {
                    "0u16".to_owned()
                };
                let tpre = if let Some(e) = props.remove("preedit") {
                    format!("Some({}).filter(|s| !s.is_empty())", self.string(&e)?)
                } else {
                    "None".to_owned()
                };
                let ton_sel = if let Some(e) = props.remove("onselect") {
                    format!("Some({})", self.action(&e, false)?)
                } else {
                    "None".to_owned()
                };
                let ton_menu = if let Some(e) = props.remove("onmenu") {
                    format!("Some({})", self.action(&e, false)?)
                } else {
                    "None".to_owned()
                };
                let mut ton_in = "None".to_owned();
                if let Some(ev) = props.remove("oninput") {
                    let ref_e = match &ev {
                        Expr::Call(c, _) => c.as_ref(),
                        other => other,
                    };
                    if let Expr::Model(mn) = ref_e {
                        let mname = self.p.name(&self.module, mn);
                        let mtypes = self.p.messages.get(&mname).cloned().unwrap_or_default();
                        if mtypes.is_empty() {
                            ton_in = format!("Some(AppMsg::{mname})");
                        } else if mtypes == ["str"] {
                            ton_in = format!("Some(AppMsg::{mname}(String::new()))");
                        }
                    }
                }
                let tcr = if let Some(e) = props.remove("cursor_row") {
                    format!("integer(&({})).unwrap_or(0).max(0) as u16", self.expr(&e)?)
                } else {
                    "0u16".to_owned()
                };
                let tcc = if let Some(e) = props.remove("cursor_col") {
                    format!("integer(&({})).unwrap_or(0).max(0) as u16", self.expr(&e)?)
                } else {
                    "0u16".to_owned()
                };
                let thist = if let Some(e) = props.remove("history") {
                    format!("integer(&({})).unwrap_or(0)", self.expr(&e)?)
                } else {
                    "0".to_owned()
                };
                let tscheme = if let Some(e) = props.remove("scheme") {
                    format!("integer(&({})).unwrap_or(-1)", self.expr(&e)?)
                } else {
                    "-1".to_owned()
                };
                let sk_keys: Vec<String> = props
                    .keys()
                    .filter(|k| k.starts_with("onkeydown."))
                    .cloned()
                    .collect();
                let mut tshort = Vec::new();
                for sk in sk_keys {
                    let ev = props.remove(&sk).unwrap();
                    let kn = sk
                        .strip_prefix("onkeydown.")
                        .unwrap_or(&sk)
                        .strip_suffix(".prevent")
                        .unwrap_or(&sk);
                    tshort.push(format!(
                        "({}.to_owned(), {})",
                        rust_quote(kn),
                        self.action(&ev, false)?
                    ));
                }
                if !nodes.is_empty() {
                    return Err("aace.store_view/unexpected terminal children".to_owned());
                }
                format!(
                    "View::Terminal {{ key: {tkey}, cols: {tcols}, rows: {trows}, lines: {tlines}, scroll_offset: {tscroll}, preedit: {tpre}, on_select: {ton_sel}, on_menu: {ton_menu}, on_input: {ton_in}, cursor_row: {tcr}, cursor_col: {tcc}, history: {thist}, scheme: {tscheme}, shortcuts: vec![{}], style: Style::parse({style}).ok() }}",
                    tshort.join(", ")
                )
            }
            "doc-surface" => {
                for opt in ["url", "height", "width", "id", "title"] {
                    props.remove(opt);
                }
                if !nodes.is_empty() {
                    self.group(nodes, "col", style.clone(), "")?
                } else {
                    format!("View::col().style({style}).build()")
                }
            }
            "image_surface" => {
                let src = self.string(
                    &props
                        .remove("src")
                        .ok_or("aace.store_view/missing image_surface src")?,
                )?;
                for opt in [
                    "cache_identity",
                    "alt",
                    "fit",
                    "zoom",
                    "offset_x",
                    "offset_y",
                    "rotation",
                    "onload",
                    "onerror",
                    "onwheel",
                    "onpan",
                    "ondblclick",
                    "ondragstart",
                    "ondrag",
                    "ondragend",
                ] {
                    props.remove(opt);
                }
                if !nodes.is_empty() {
                    return Err("aace.store_view/unexpected image_surface children".to_owned());
                }
                format!("View::image_styled({src}, {style})")
            }
            "image" | "img" => {
                let src = self.string(
                    &props
                        .remove("src")
                        .unwrap_or_else(|| Expr::Lit(Value::String(String::new()))),
                )?;
                for opt in ["alt", "fit", "width", "height", "loading"] {
                    props.remove(opt);
                }
                if !nodes.is_empty() {
                    return Err(format!("aace.store_view/unexpected {kind} children"));
                }
                format!("View::image_styled({src}, {style})")
            }
            "icon" => {
                let icon = self.string(
                    &props
                        .remove("name")
                        .ok_or("aace.store_view/missing icon name")?,
                )?;
                let size = self.string(&props.remove("size").unwrap_or(Expr::Lit(Value::from(16))))?;
                if let Some(st_e) = props.remove("state") {
                    let st = self.test(&st_e)?;
                    *style = format!(
                        "&format!(\"{{}} {{}}\", {style}, if {st} {{\"text-primary\"}} else {{\"text-muted-foreground\"}})"
                    );
                }
                if !nodes.is_empty() {
                    return Err("aace.store_view/unexpected icon children".to_owned());
                }
                format!("store_icon({icon}, {size}, {style})")
            }
            "text"
            | "h1"
            | "h2"
            | "alert-dialog-title"
            | "alert-dialog-description"
            | "dialog-title"
            | "dialog-description"
                if !props.contains_key("onclick") =>
            {
                if let Some(t) = props.remove("text") {
                    label = Some(t);
                }
                let lbl = label.unwrap_or_else(|| Expr::Lit(Value::String(String::new())));
                for k in ["id", "role", "title"] {
                    props.remove(k);
                }
                let mut classes: Vec<String> = Self::static_str(style)
                    .map(|s| s.split_whitespace().map(ToOwned::to_owned).collect())
                    .unwrap_or_default();
                if let Some(ref ifont) = self.inline_font {
                    if Self::static_str(style).is_some()
                        && !classes.iter().any(|c| Self::is_font_size(c))
                    {
                        classes.push(ifont.clone());
                        *style = rust_quote(&classes.join(" "));
                    }
                }
                if !nodes.is_empty() {
                    return Err("aace.store_view/unexpected text children".to_owned());
                }
                if classes.iter().any(|c| c.starts_with("bg-")) {
                    let is_box = |c: &str| {
                        [
                            "bg-", "rounded", "shadow", "border", "p-", "px-", "py-", "pt-", "pb-",
                            "pl-", "pr-", "m-", "mx-", "my-", "mt-", "mb-", "ml-", "mr-", "w-",
                            "h-", "max-w-", "min-w-",
                        ]
                        .iter()
                        .any(|p| c.starts_with(p))
                    };
                    let mut outer_cls = vec!["w-auto".to_owned()];
                    let mut inner_cls = Vec::new();
                    for c in classes {
                        if is_box(&c) {
                            outer_cls.push(c);
                        } else {
                            inner_cls.push(c);
                        }
                    }
                    let outer = rust_quote(&outer_cls.join(" "));
                    let inner = rust_quote(&inner_cls.join(" "));
                    format!(
                        "View::row().style({outer}).child(crate::display_text({}, {inner})).build()",
                        self.string(&lbl)?
                    )
                } else {
                    format!("crate::display_text({}, {style})", self.string(&lbl)?)
                }
            }
            "text"
            | "button"
            | "sidebar_menu_button"
            | "alert-dialog-cancel"
            | "alert-dialog-action" => {
                let action = if let Some(oc) = props.remove("onclick") {
                    self.action(&oc, false)?
                } else {
                    self.no_action().to_owned()
                };
                if let Some(v) = props.remove("variant") {
                    let Expr::Lit(Value::String(ref vs)) = v else {
                        return Err(format!("aace.store_view/unknown button variant {v:?}"));
                    };
                    if !matches!(
                        vs.as_str(),
                        "ghost"
                            | "text"
                            | "default"
                            | "primary"
                            | "secondary"
                            | "outline"
                            | "destructive"
                            | "link"
                    ) {
                        return Err(format!("aace.store_view/unknown button variant {v:?}"));
                    }
                    if matches!(vs.as_str(), "ghost" | "text") {
                        *style = self.prefix_style("bg-transparent", style);
                    }
                }
                if let Some(act_e) = props.remove("active") {
                    let active = self.test(&act_e)?;
                    if kind == "sidebar_menu_button" {
                        *style = self.prefix_style("w-full px-2", style);
                    }
                    *style = format!(
                        "&format!(\"{{}} {{}}\",{style}, if {active} {{\"bg-accent\"}} else {{\"bg-transparent\"}})"
                    );
                }
                let disabled = if let Some(dis) = props.remove("disabled") {
                    self.test(&dis)?
                } else if action == "AppMsg::__NoAction" {
                    "true".to_owned()
                } else {
                    "false".to_owned()
                };
                for k in ["key", "style_obj", "size", "aria-pressed"] {
                    props.remove(k);
                }
                for evk in ["onfocus", "onblur"] {
                    if let Some(ev) = props.remove(evk) {
                        let _ = self.action(&ev, false)?;
                    }
                }
                let lbl = label
                    .or_else(|| props.remove("text"))
                    .or_else(|| props.remove("title"))
                    .unwrap_or_else(|| Expr::Lit(Value::String(String::new())));
                props.remove("title");
                let focus = props.remove("id");
                let kd_keys: Vec<String> = props
                    .keys()
                    .filter(|k| k.starts_with("onkeydown.") && k.ends_with(".prevent"))
                    .cloned()
                    .collect();
                let mut bindings = Vec::new();
                for k in kd_keys {
                    let ev = props.remove(&k).unwrap();
                    let kp = k.split('.').nth(1).unwrap_or("");
                    bindings.push(format!(
                        "({}.into(), {})",
                        rust_quote(kp),
                        self.action(&ev, false)?
                    ));
                }
                let keyboard = if let Some(fe) = focus {
                    format!(
                        "Some(auto_ui_runtime::ui::view::ButtonKeyboard {{focus_key:{}, bindings:vec![{}]}})",
                        self.string(&fe)?,
                        bindings.join(",")
                    )
                } else {
                    "None".to_owned()
                };
                let content = if let Some(ic) = props.remove("icon") {
                    format!(
                        "Some(Box::new(store_icon({}, \"14\".into(), \"\")))",
                        self.string(&ic)?
                    )
                } else if !nodes.is_empty() {
                    let width = if kind == "sidebar_menu_button" {
                        "w-full"
                    } else {
                        "w-auto"
                    };
                    format!(
                        "Some(Box::new({}))",
                        self.group(nodes, "row", rust_quote(&format!("{width} items-center gap-1")), "")?
                    )
                } else {
                    "None".to_owned()
                };
                let on_right = if let Some(ev) = props
                    .remove("oncontextmenu.prevent")
                    .or_else(|| props.remove("oncontextmenu"))
                {
                    format!("Some({})", self.action(&ev, false)?)
                } else {
                    "None".to_owned()
                };
                let btn = format!(
                    "View::Button {{label:{}, onclick:{action}, disabled:{disabled}, content:{content}, style:Style::parse({style}).ok(), on_right_click:{on_right}, keyboard:{keyboard}}}",
                    self.string(&lbl)?
                );
                if content != "None" {
                    format!("label_button({btn})")
                } else {
                    btn
                }
            }
            other => return Err(format!("aace.store_view/unknown control {other}")),
        };
        Ok(out)
    }

    pub fn emit(mut self) -> Result<(String, Value), String> {
        let entry = self.p.entry.clone();
        let entry_view = self
            .p
            .view_tokens(&entry, "")
            .ok_or("aace.store_view/missing entry view")?
            .to_vec();
        let main = self.inline(&entry, &entry_view, HashMap::new(), "w-full", None)?;

        let mut projections: Vec<(String, String)> = Vec::new();
        let views_snap = self.p.views.clone();
        for ((m, vname), toks) in views_snap {
            if !vname.is_empty() {
                let code = self.inline(&m, &toks, HashMap::new(), "w-full", None)?;
                projections.push((vname, code));
            }
        }

        // Verify all expected widgets were used
        let mut referenced_mods: HashSet<String> = HashSet::new();
        referenced_mods.insert(entry.clone());
        for (_, rm) in &self.p.routes {
            referenced_mods.insert(rm.clone());
        }
        loop {
            let mut added = false;
            let cur: Vec<String> = referenced_mods.iter().cloned().collect();
            for m in cur {
                if let Some(imps) = self
                    .p
                    .package
                    .get("modules")
                    .and_then(|ms| ms.get(&m))
                    .and_then(|mv| mv.get("imports"))
                    .and_then(|v| v.as_object())
                {
                    for tgt in imps.keys() {
                        if self.p.package["modules"].get(tgt).is_some()
                            && referenced_mods.insert(tgt.clone())
                        {
                            added = true;
                        }
                    }
                }
            }
            if !added {
                break;
            }
        }
        let widget_mods: HashSet<String> = self.p.widgets.values().cloned().collect();
        let expected_widgets: HashSet<String> = widget_mods
            .iter()
            .filter(|m| {
                let bm = self.p.base_module(m);
                referenced_mods.contains(bm)
                    || self.p.package["modules"][bm]
                        .get("dependency")
                        .and_then(|v| v.as_str())
                        .is_some()
            })
            .cloned()
            .collect();
        let fragment_only: HashSet<String> = self
            .p
            .fragments
            .values()
            .map(|f| f.module.clone())
            .filter(|m| !widget_mods.contains(m))
            .collect();
        let used_widgets: HashSet<String> = self
            .used
            .difference(&fragment_only)
            .cloned()
            .collect();
        if used_widgets != expected_widgets {
            return Err(format!(
                "aace.store_view/unresolved Store widget ownership (used={used_widgets:?}, expected={expected_widgets:?})"
            ));
        }

        // Design block
        let (dynamic, dark, static_dark, family) =
            if let Some(dtoks) = self.p.design.get(&entry).cloned() {
                let mut design = StoreReader::new(dtoks);
                design.take(Some("theme"))?;
                design.take(Some(":"))?;
                let (dyn_field, fam) = if design.accept(".") {
                    let df = design.name()?;
                    let tok0 = &self.p.field_by_key(&df).ok_or("aace.store_view/missing theme field")?.default_tokens[0].text;
                    let f = decode_store_string(tok0)?;
                    (Some(df), f)
                } else {
                    (None, decode_store_string(&design.take(None)?)?)
                };
                if let Some(timps) = self.p.package["modules"][&entry]["imports"]
                    .get("themes.themes")
                    .and_then(|v| v.as_array())
                {
                    if !timps.iter().any(|x| x.as_str() == Some(fam.as_str())) {
                        return Err(format!("aace.store_view/unknown theme {fam}"));
                    }
                }
                design.take(Some("mode"))?;
                design.take(Some(":"))?;
                let (dk, sdk) = if matches!(design.peek(), "\"dark\"" | "\"light\"") {
                    let is_dark = design.take(None)? == "\"dark\"";
                    if !design.peek().is_empty() {
                        return Err("aace.store_view/invalid design".to_owned());
                    }
                    (None, Some(is_dark))
                } else {
                    design.take(Some("if"))?;
                    design.take(Some("."))?;
                    let mut dname = design.name()?;
                    for tok in ["{", "\"dark\"", "}", "else", "{", "\"light\"", "}"] {
                        design.take(Some(tok))?;
                    }
                    if !design.peek().is_empty() {
                        return Err("aace.store_view/invalid design".to_owned());
                    }
                    let mut final_dark: Option<String> = Some(dname.clone());
                    let mut final_static: Option<bool> = None;
                    if !self.p.field_idx.contains_key(&dname) {
                        let cands: Vec<String> = self
                            .p
                            .stores
                            .iter()
                            .map(|(sm, _)| self.p.name(sm, &dname))
                            .filter(|k| self.p.field_idx.contains_key(k))
                            .collect();
                        if cands.len() == 1 {
                            dname = cands[0].clone();
                            final_dark = Some(dname);
                        } else {
                            final_dark = None;
                            final_static = Some(true);
                        }
                    }
                    if let Some(ref dk_name) = final_dark {
                        if self.p.field_by_key(dk_name).map(|f| f.ty.as_str()) != Some("bool") {
                            return Err("aace.store_view/invalid design".to_owned());
                        }
                    }
                    (final_dark, final_static)
                };
                (dyn_field, dk, sdk, fam)
            } else {
                (None, None, None, "Auto".to_owned())
            };

        let mut variants = Vec::new();
        let mut route_arms = Vec::new();
        for name in &self.p.messages_order {
            let types = &self.p.messages[name];
            let route = if types.is_empty() {
                variants.push(name.clone());
                format!("self.on(AppMsg::{name});")
            } else if types.len() == 1 {
                let ty = view_rust_type(&types[0]);
                variants.push(format!("{name}({ty})"));
                let arg_parse = if ty == "String" {
                    "Some(s.to_string())".to_owned()
                } else {
                    format!("serde_json::from_str::<{ty}>(s).ok()")
                };
                format!(
                    "let Some(v) = arg.and_then(|s| {arg_parse}) else {{ return false; }}; self.on(AppMsg::{name}(v));"
                )
            } else {
                let ty_list: Vec<&str> = types.iter().map(|t| view_rust_type(t)).collect();
                let ty = ty_list.join(",");
                variants.push(format!("{name}({ty})"));
                let args: Vec<String> = (0..types.len()).map(|i| format!("v.{i}")).collect();
                format!(
                    "let Some(v) = arg.and_then(|s| serde_json::from_str::<({ty})>(s).ok()) else {{ return false; }}; self.on(AppMsg::{name}({}));",
                    args.join(",")
                )
            };
            route_arms.push(format!("\"{name}\" => {{ {route} true }},"));
        }

        let mut named = projections
            .iter()
            .map(|(k, v)| format!("pub fn view_{k}(&self) -> View<AppMsg> {{ {v} }}"))
            .collect::<Vec<_>>()
            .join("\n");

        // Timers
        let mut tick = String::new();
        let timer_keys: HashSet<(String, String)> =
            self.p.timers.iter().map(|(k, _)| k.clone()).collect();
        let extra_timers: Vec<(String, String)> = self
            .p
            .functions
            .iter()
            .filter(|f| {
                f.handler
                    && f.local_name == "Tick"
                    && !timer_keys.contains(&(f.module.clone(), f.local_name.clone()))
            })
            .map(|f| (f.module.clone(), f.name.clone()))
            .collect();

        if !self.p.timers.is_empty() || !extra_timers.is_empty() {
            if self.p.initial_tick.is_some() {
                variants.push("__TickAll".to_owned());
                let mut conds = Vec::new();
                let mut ms_lines = vec!["let mut best: Option<u32> = None;".to_owned()];
                let timers_snap = self.p.timers.clone();
                for ((m, msg), spec) in timers_snap {
                    let mname = self.p.name(&m, &msg);
                    if !self.p.messages.get(&mname).is_some_and(|v| v.is_empty())
                        || spec.period_ms == 0
                    {
                        return Err("aace.store_view/invalid timer".to_owned());
                    }
                    if let Some(cond) = spec.cond {
                        let saved = std::mem::replace(&mut self.module, m);
                        let guard = self.test(&cond)?;
                        self.module = saved;
                        conds.push(guard.clone());
                        ms_lines.push(format!(
                            "if {guard} {{ best = Some(best.map_or({p}, |b| b.min({p}))); }}",
                            p = spec.period_ms
                        ));
                    } else {
                        conds.push("true".to_owned());
                        ms_lines.push(format!(
                            "best = Some(best.map_or({p}, |b| b.min({p})));",
                            p = spec.period_ms
                        ));
                    }
                }
                if !extra_timers.is_empty() {
                    conds.push("true".to_owned());
                    for (tmod, _) in &extra_timers {
                        let iv_key = self.p.name(tmod, "interval");
                        if self.p.field_idx.contains_key(&iv_key) {
                            ms_lines.push(format!(
                                "if let Some(v) = u32::try_from(integer(&self.model[\"{iv_key}\"]).unwrap_or(0)).ok().filter(|v| *v != 0) {{ best = Some(best.map_or(v, |b| b.min(v))); }}"
                            ));
                        } else {
                            ms_lines.push("best = Some(best.map_or(100, |b| b.min(100)));".to_owned());
                        }
                    }
                }
                ms_lines.push("best".to_owned());
                let any_active = if conds.iter().any(|c| c == "true") {
                    "true".to_owned()
                } else if conds.is_empty() {
                    "false".to_owned()
                } else {
                    conds
                        .iter()
                        .map(|c| format!("({c})"))
                        .collect::<Vec<_>>()
                        .join(" || ")
                };
                tick = format!(
                    "fn tick_msg(&self) -> Option<Self::Msg> {{\n    if {any_active} {{ Some(AppMsg::__TickAll) }} else {{ None }}\n}}\nfn tick_interval_ms(&self) -> Option<u32> {{\n    {}\n}}",
                    ms_lines.join("\n    ")
                );
            } else {
                let mut msg_arms = Vec::new();
                let mut ms_arms = Vec::new();
                let timers_snap = self.p.timers.clone();
                for ((m, msg), spec) in timers_snap {
                    let mname = self.p.name(&m, &msg);
                    if !self.p.messages.get(&mname).is_some_and(|v| v.is_empty())
                        || spec.period_ms == 0
                    {
                        return Err("aace.store_view/invalid timer".to_owned());
                    }
                    if let Some(cond) = spec.cond {
                        let saved = std::mem::replace(&mut self.module, m);
                        let guard = self.test(&cond)?;
                        self.module = saved;
                        msg_arms.push(format!("if {guard} {{ return Some(AppMsg::{mname}); }}"));
                        ms_arms.push(format!("if {guard} {{ return Some({}); }}", spec.period_ms));
                    } else {
                        msg_arms.push(format!("return Some(AppMsg::{mname});"));
                        ms_arms.push(format!("return Some({});", spec.period_ms));
                    }
                }
                if !extra_timers.is_empty() {
                    let (tmod, tname) = &extra_timers[0];
                    let iv_key = self.p.name(tmod, "interval");
                    msg_arms.push(format!("Some(AppMsg::{tname})"));
                    ms_arms.push(format!(
                        "u32::try_from(integer(&self.model[\"{iv_key}\"])?).ok().filter(|v| *v != 0)"
                    ));
                } else if !msg_arms.iter().any(|a| a.starts_with("return Some")) {
                    msg_arms.push("None".to_owned());
                    ms_arms.push("None".to_owned());
                }
                tick = format!(
                    "fn tick_msg(&self) -> Option<Self::Msg> {{\n    {}\n}}\nfn tick_interval_ms(&self) -> Option<u32> {{\n    {}\n}}",
                    msg_arms.join("\n    "),
                    ms_arms.join("\n    ")
                );
            }
        }

        let mut state = String::new();
        let mut defaults = String::new();
        let mut skip = String::new();
        if self.has_no_action && self.p.routes.is_empty() {
            variants.push("__NoAction".to_owned());
            skip = "if matches!(msg, AppMsg::__NoAction) { return; }".to_owned();
        }
        if !self.p.routes.is_empty() {
            if self.pages.is_empty() || !self.p.routes.iter().any(|(r, _)| r == "/") {
                return Err("aace.store_view/missing routing outlet or root page".to_owned());
            }
            variants.push("__Navigate(String)".to_owned());
            variants.push("__NoAction".to_owned());
            named.push('\n');
            named.push_str(&self.pages.values().cloned().collect::<Vec<_>>().join("\n"));
            state.push_str("#[serde(skip)] route: String,\n");
            defaults.push_str(", route: \"/\".to_owned()");
            skip = "if matches!(msg, AppMsg::__NoAction) { return; }".to_owned();
            if !self.media_pages.is_empty() {
                if !tick.is_empty() {
                    return Err("aace.store_view/multiple tick subscriptions on media route".to_owned());
                }
                let mut mp: Vec<&String> = self.media_pages.iter().collect();
                mp.sort();
                let mask = mp
                    .iter()
                    .map(|n| format!("Some(({}, _))", rust_quote(n)))
                    .collect::<Vec<_>>()
                    .join(" | ");
                tick = format!(
                    "fn tick_msg(&self) -> Option<Self::Msg> {{ Some(AppMsg::__NoAction) }}\n                fn tick_interval_ms(&self) -> Option<u32> {{\n                    matches!(resolve_route(&self.route), {mask}).then_some(33)\n                }}"
                );
            }
        } else if self.has_video && tick.is_empty() {
            if !variants.iter().any(|v| v == "__NoAction") {
                variants.push("__NoAction".to_owned());
            }
            skip = "if matches!(msg, AppMsg::__NoAction) { return; }".to_owned();
            tick = "fn tick_msg(&self) -> Option<Self::Msg> { Some(AppMsg::__NoAction) }\n                fn tick_interval_ms(&self) -> Option<u32> { Some(33) }".to_owned();
        }

        let has_focus = self.p.functions.iter().any(|f| {
            let joined: String = f.tokens.iter().map(|t| t.text.as_str()).collect();
            joined.contains("ui.focus(")
        });
        if has_focus {
            state.push_str("#[serde(skip)] focus: Option<String>,\n");
            defaults.push_str(", focus: None");
            let input_ids: Vec<String> = self
                .focus_inputs
                .iter()
                .map(|(ev, val)| {
                    format!(
                        "{} => format!(\"auto_input_{{}}_0_false\", {val}),",
                        rust_quote(ev)
                    )
                })
                .collect();
            tick.push_str(&format!(
                r#"
    fn take_focus_request(&mut self) -> Option<auto_ui_runtime::ui::component::FocusRequest> {{
        let key = self.focus.take()?;
        let id = match key.as_str() {{
            {}
            key => key.strip_prefix("[id='")?.strip_suffix("']")?.to_owned(),
        }};
        Some(auto_ui_runtime::ui::component::FocusRequest::new(id, Default::default(), 0))
    }}"#,
                input_ids.join("\n")
            ));
        }

        if !self.async_reads.is_empty() {
            if !tick.is_empty() {
                return Err(
                    "aace.store_view/async_reads cannot be combined with an existing root timer"
                        .to_owned(),
                );
            }
            variants.push("__AsyncPoll".to_owned());
            state.push_str("#[serde(skip)] pub revision: u64,\n    #[serde(skip)] pub reads: AsyncReads,\n");
            defaults.push_str(", revision: 0, reads: AsyncReads::default()");
            tick = r#"fn tick_msg(&self) -> Option<Self::Msg> {
        if self.reads.busy() { Some(AppMsg::__AsyncPoll) } else { None }
    }
    fn tick_interval_ms(&self) -> Option<u32> {
        if self.reads.busy() { Some(8) } else { None }
    }"#
            .to_owned();
        }

        if !state.is_empty() {
            state = format!("\n    {state}");
        }
        if !skip.is_empty() {
            skip = format!("\n        {skip}");
        }

        let theme_sync = if let Some(ref dk) = dark {
            let fam_expr = match &dynamic {
                Some(df) => format!("self.model[\"{df}\"].as_str().unwrap()"),
                None => rust_quote(&family),
            };
            format!(
                r#"
        let family = {fam_expr};
        let dark = self.model["{dk}"].as_bool().unwrap();
        if theme::theme_name() != family || theme::dark_mode() != dark {{
            if let Some(tree) = theme::lookup_theme_tree(family) {{
                let _ = theme::publish_design_candidate(Some(theme::ThemeCandidate::Tree(tree)), Some(dark));
            }}
        }}"#
            )
        } else if let Some(sdk) = static_dark {
            let fam_expr = match &dynamic {
                Some(df) => format!("self.model[\"{df}\"].as_str().unwrap()"),
                None => rust_quote(&family),
            };
            let dval = if sdk { "true" } else { "false" };
            format!(
                r#"
        let family = {fam_expr};
        let dark = {dval};
        if theme::theme_name() != family || theme::dark_mode() != dark {{
            if let Some(tree) = theme::lookup_theme_tree(family) {{
                let _ = theme::publish_design_candidate(Some(theme::ThemeCandidate::Tree(tree)), Some(dark));
            }} else {{
                theme::set_dark_mode(dark);
            }}
        }}"#
            )
        } else {
            String::new()
        };

        let on_body = if !self.async_reads.is_empty() {
            format!(
                r#"        let event = crate::tracing().then(|| msg.clone());
        match self.on_async_msg(msg) {{
            AsyncOutcome::Committed => {{}}
            AsyncOutcome::Pending | AsyncOutcome::Noop => return,
            AsyncOutcome::Failed => {{
                crate::calculation_limit(self);
                return;
            }}
        }}{theme_sync}
        if let Some(accent) = self.model["accent_color"].as_str() {{theme::set_accent_name(accent);}}
        if let Some(event) = event {{crate::record_event(&event,self);}}"#
            )
        } else {
            format!(
                r#"        let event = crate::tracing().then(|| msg.clone());
        if !self.handle(msg) {{
            crate::calculation_limit(self);
            return;
        }}{theme_sync}
        if let Some(accent) = self.model["accent_color"].as_str() {{theme::set_accent_name(accent);}}
        if let Some(event) = event {{crate::record_event(&event,self);}}"#
            )
        };

        let mut key_map_entries = Vec::new();
        let mut key_arms = Vec::new();
        let mut seen_keys: HashSet<String> = HashSet::new();
        for (binding, kmod, khandler) in &self.p.key_bindings {
            let mname = self.p.name(kmod, khandler);
            if !self.p.messages.get(&mname).is_some_and(|v| v.is_empty()) {
                continue;
            }
            if !seen_keys.insert(binding.clone()) {
                continue;
            }
            key_map_entries.push(format!(
                "({}.to_owned(), {}.to_owned())",
                rust_quote(binding),
                rust_quote(&format!(".{khandler}"))
            ));
            let mut vk = vec![binding.clone()];
            if let Some((pfx, tail)) = binding.rsplit_once('+') {
                if tail.len() == 1 && tail.as_bytes()[0].is_ascii_alphabetic() {
                    let ch = tail.as_bytes()[0] as char;
                    let alt_ch = if ch.is_ascii_uppercase() {
                        ch.to_ascii_lowercase()
                    } else {
                        ch.to_ascii_uppercase()
                    };
                    let alt = format!("{pfx}+{alt_ch}");
                    if seen_keys.insert(alt.clone()) {
                        vk.push(alt);
                    }
                }
            }
            let pats = vk
                .iter()
                .map(|v| rust_quote(v))
                .collect::<Vec<_>>()
                .join(" | ");
            key_arms.push(format!("{pats} => Some(AppMsg::{mname}),"));
        }
        let key_methods = if key_map_entries.is_empty() {
            String::new()
        } else {
            format!(
                "\n    fn key_bindings(&self) -> std::collections::HashMap<String, String> {{\n        std::collections::HashMap::from([{}])\n    }}\n    fn key_message(&self, key: &str) -> Option<Self::Msg> {{\n        match key {{\n            {}\n            _ => None,\n        }}\n    }}",
                key_map_entries.join(", "),
                key_arms.join("\n            ")
            )
        };

        let sens_fields = self
            .sensitive_fields
            .iter()
            .map(|s| rust_quote(s))
            .collect::<Vec<_>>()
            .join(",");
        let sens_msgs = self
            .sensitive_messages
            .iter()
            .map(|s| rust_quote(s))
            .collect::<Vec<_>>()
            .join(",");
        let init_call_line = if self.p.messages.contains_key("Init") {
            "app.on(AppMsg::Init);"
        } else {
            ""
        };

        let app_rs = format!(
            r#"
use auto_ui_runtime::ui::{{Component, View, style::Style}};
pub const SENSITIVE_FIELDS: &[&str] = &[{sens_fields}];
pub const SENSITIVE_MESSAGES: &[&str] = &[{sens_msgs}];
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[allow(non_camel_case_types)]
pub enum AppMsg {{ {variants_s} }}

#[derive(Clone, Debug, serde::Serialize)]
pub struct App {{
    #[serde(flatten)]
    model: V,
    #[serde(skip)]
    db: V,
    #[serde(skip)]
    temporary: bool,
    #[serde(skip)]
    query_cache: std::cell::RefCell<std::collections::HashMap<(&'static str, String), V>>,{state}
}}

fn store_icon(name: String, size:String, style:&str) -> View<AppMsg> {{
    let src = if name.starts_with("iconfile:") || name.starts_with("hicon:") || name.starts_with("lucide:") {{
        name
    }} else {{
        format!("lucide:{{name}}")
    }};
    View::image_styled(src, &format!("{{style}} w-[{{size}}px] h-[{{size}}px]"))
}}

#[allow(dead_code)]
fn svg_escape(out: &mut String, text: &str) {{
    for ch in text.chars() {{
        match ch {{
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }}
    }}
}}

// A content button paints its own child tree, but the native accessibility
// and automation layers use the button label. Reflect visible text into both.
fn label_button(mut button: View<AppMsg>) -> View<AppMsg> {{
    fn collect(view: &View<AppMsg>, out: &mut Vec<String>) {{
        match view {{
            View::Text {{ content, .. }} => out.push(content.clone()),
            View::Row {{ children, .. }} | View::Column {{ children, .. }} => {{
                for child in children {{ collect(child, out); }}
            }}
            _ => {{}}
        }}
    }}
    if let View::Button {{ label, content:Some(tree), .. }} = &mut button {{
        if label.is_empty() {{
            let mut parts = vec![];
            collect(tree, &mut parts);
            *label = parts.join(" ");
        }}
    }}
    button
}}

impl App {{
    pub const THEME:&'static str = {theme_q};
    pub fn new() -> Self {{
        let mut app = Self{{ model: json!({{}}), db: json!({{}}), temporary: false, query_cache: Default::default(){defaults} }};
        assert!(app.initialize(), "Store initialization failed, local database left unchanged");
        {init_call_line}
        app
    }}
    {named}
}}

impl Default for App {{
    fn default() -> Self {{ Self::new() }}
}}

impl Component for App {{
    type Msg = AppMsg;
    {tick}
    fn on(&mut self, msg: Self::Msg) {{
        use auto_ui_runtime::ui::style::theme;{skip}
{on_body}
    }}
    fn dispatch_named(&mut self, name:&str, arg:Option<&str>) -> bool {{
        match name {{
            {routes_s}
            _ => false,
        }}
    }}{key_methods}
    fn state_snapshot(&self) -> std::collections::HashMap<String,auto_ui_runtime::ui::auto_val::Value> {{
        use auto_ui_runtime::ui::auto_val::Value;
        self.model.as_object().unwrap().iter().map(|(key, value)| (key.clone(), match value {{
            V::Bool(b) => Value::Bool(*b),
            V::Number(n) => if let Some(i) = integer(value) {{ Value::Int(i) }} else {{ Value::Float(n.as_f64().unwrap()) }},
            _ => Value::str(&text(value)),
        }})).collect()
    }}
    fn view(&self) -> View<Self::Msg> {{ {main} }}
}}
"#,
            variants_s = variants.join(","),
            theme_q = rust_quote(&family),
            routes_s = route_arms.join("\n"),
        );

        let mut fields_inv: BTreeMap<String, String> = BTreeMap::new();
        for f in &self.p.fields {
            if !f.default_module.starts_with("back.") {
                fields_inv.insert(f.key.clone(), f.ty.clone());
            }
        }
        let mut inputs_sorted: Vec<String> = self.inputs.into_iter().collect();
        inputs_sorted.sort();
        let proj_names: Vec<String> = projections.into_iter().map(|(k, _)| k).collect();
        let inline_in: BTreeMap<String, String> = self
            .p
            .inline_inputs
            .iter()
            .map(|((m, f), h)| (self.p.name(m, f), h.clone()))
            .collect();
        let services_map: BTreeMap<String, String> = self.p.services.iter().cloned().collect();
        let mut inv = json!({
            "controls": self.controls,
            "inputs": inputs_sorted,
            "messages": self.p.messages,
            "types": self.p.types.iter().map(|(k, v)| {
                let m: BTreeMap<&str, &str> = v.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
                (k.clone(), m)
            }).collect::<BTreeMap<_, _>>(),
            "fields": fields_inv,
            "projections": proj_names,
            "widgets": self.p.widgets,
            "fragments": self.p.fragments_order,
            "services": services_map,
            "theme": family,
            "theme_field": dynamic,
            "dark_field": dark,
            "sensitive_fields": self.sensitive_fields,
            "inline_inputs": inline_in,
        });
        if !self.p.routes.is_empty() {
            let rmap: BTreeMap<String, String> = self.p.routes.iter().cloned().collect();
            let mut mp: Vec<String> = self.media_pages.into_iter().collect();
            mp.sort();
            inv["routes"] = json!(rmap);
            inv["media_pages"] = json!(mp);
        }

        Ok((app_rs, inv))
    }
}

/// Emit the Rust `Component` implementation + view inventory JSON for a Store package.
pub fn emit_store_view(
    program: &mut StoreProgram,
    async_reads: &[(String, String)],
) -> Result<(String, Value), String> {
    let layout = StoreLayout::new(program, async_reads, None)?;
    layout.emit()
}
