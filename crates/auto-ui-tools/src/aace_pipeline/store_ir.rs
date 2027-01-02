//! Native Rust AACE Store IR lowerer and compile-time local REST service binder.
//!
//! Direct Rust port of:
//! - `auto-ui/scripts/aace_store_ir.py`
//! - `auto-lang/scripts/aace_store_service.py`

use std::collections::{HashMap, HashSet};
use std::path::Path;

use regex::Regex;
use serde_json::Value;

use crate::aace_pipeline::package::{
    decode_store_string, lex_store, store_declarations, Lexeme, StoreReader,
};
use crate::aace_pipeline::sha256_bytes_hex;

pub fn binary_op_code(op: &str) -> Option<i32> {
    match op {
        "||" => Some(20),
        "&&" => Some(21),
        "==" => Some(22),
        "!=" => Some(23),
        "<" => Some(24),
        ">" => Some(25),
        "<=" => Some(26),
        ">=" => Some(27),
        "+" => Some(28),
        "-" => Some(29),
        "*" => Some(30),
        "/" => Some(31),
        "%" => Some(32),
        _ => None,
    }
}

fn precedence(op: &str) -> u8 {
    match op {
        "??" => 1,
        "||" => 2,
        "&&" => 3,
        "==" | "!=" => 4,
        "<" | ">" | "<=" | ">=" => 5,
        "+" | "-" => 6,
        "*" | "/" | "%" => 7,
        _ => 0,
    }
}

pub fn to_snake_on(name: &str) -> String {
    let mut out = String::from("on_");
    for (i, ch) in name.chars().enumerate() {
        if i > 0 && ch.is_ascii_uppercase() {
            out.push('_');
        }
        out.push(ch.to_ascii_lowercase());
    }
    out
}

pub fn is_decimal(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn is_float_lit(s: &str) -> bool {
    let Some((a, b)) = s.split_once('.') else {
        return false;
    };
    is_decimal(a) && is_decimal(b)
}

fn is_hex_lit(s: &str) -> bool {
    s.len() > 2
        && (s.starts_with("0x") || s.starts_with("0X"))
        && s[2..].bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn api_call(op: i32, args: &[&str]) -> String {
    let a0 = args.first().copied().unwrap_or("0");
    let a1 = args.get(1).copied().unwrap_or("0");
    let a2 = args.get(2).copied().unwrap_or("0");
    format!("ahost({op}, {a0}, {a1}, {a2})")
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Lit(Value),
    Format(String),
    Choice(Box<Expr>, Box<Expr>, Box<Expr>),
    Unary(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    List(Vec<Expr>),
    Object(Vec<(String, Expr)>),
    Model(String),
    Emit(String),
    Id(String),
    Index(Box<Expr>, Box<Expr>),
    Member(Box<Expr>, String),
    Call(Box<Expr>, Vec<Expr>),
    Cast(String, Box<Expr>),
    // View-only / binder helpers:
    Lambda(Vec<Lexeme>),
    Styles(Box<Expr>, Box<Expr>),
    JsonField(Box<Expr>, String),
}

pub type TypeMembers = Vec<(String, String)>;
pub type TypeMap = HashMap<String, TypeMembers>;

pub fn parse_params(tokens: Vec<Lexeme>) -> Result<Vec<(String, String)>, String> {
    let mut r = StoreReader::new(tokens);
    let mut result = Vec::new();
    while !r.peek().is_empty() {
        r.accept("mut");
        let key = r.name()?;
        r.accept(":");
        let ty = if matches!(r.peek(), "" | ",") {
            "Val".to_owned()
        } else {
            r.typename()?
        };
        result.push((key, ty));
        r.accept(",");
    }
    Ok(result)
}

pub fn parse_expression(
    r: &mut StoreReader,
    types: &TypeMap,
    floor: u8,
) -> Result<Expr, String> {
    let token = r.take(None)?;
    let mut node = if let Some(rest) = token.strip_prefix("f\"") {
        Expr::Format(decode_store_string(&format!("\"{rest}"))?)
    } else if token.starts_with('`') && token.ends_with('`') && token.len() >= 2 {
        Expr::Format(token[1..token.len() - 1].to_owned())
    } else if token == "if" {
        let cond = parse_expression(r, types, 1)?;
        r.take(Some("{"))?;
        let yes = parse_expression(r, types, 1)?;
        r.take(Some("}"))?;
        r.take(Some("else"))?;
        let no = if r.accept("{") {
            let e = parse_expression(r, types, 1)?;
            r.take(Some("}"))?;
            e
        } else {
            if r.peek() != "if" {
                return Err("aace.store_ir/expected an else branch".to_owned());
            }
            parse_expression(r, types, 1)?
        };
        Expr::Choice(Box::new(cond), Box::new(yes), Box::new(no))
    } else if token == "(" {
        let e = parse_expression(r, types, 1)?;
        r.take(Some(")"))?;
        e
    } else if matches!(token.as_str(), "!" | "-") {
        let rhs = parse_expression(r, types, 8)?;
        Expr::Unary(token, Box::new(rhs))
    } else if token == "true" {
        Expr::Lit(Value::Bool(true))
    } else if token == "false" {
        Expr::Lit(Value::Bool(false))
    } else if is_decimal(&token) {
        let n: i64 = token
            .parse()
            .map_err(|e| format!("aace.store_ir/int-lit {token}: {e}"))?;
        Expr::Lit(Value::from(n))
    } else if is_float_lit(&token) {
        let f: f64 = token
            .parse()
            .map_err(|e| format!("aace.store_ir/float-lit {token}: {e}"))?;
        Expr::Lit(Value::from(f))
    } else if is_hex_lit(&token) {
        let n = i64::from_str_radix(&token[2..], 16)
            .map_err(|e| format!("aace.store_ir/hex-lit {token}: {e}"))?;
        Expr::Lit(Value::from(n))
    } else if token.starts_with('"') {
        Expr::Lit(Value::String(decode_store_string(&token)?))
    } else if matches!(token.as_str(), "None" | "null" | "nil") {
        Expr::Lit(Value::Null)
    } else if token == "[" {
        Expr::List(parse_arguments(r, types, "]")?)
    } else if token == "{" || (types.contains_key(&token) && r.accept("{")) {
        let mut fields: Vec<(String, Expr)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        while !r.accept("}") {
            let key = r.name()?;
            if !seen.insert(key.clone()) {
                return Err(format!("aace.store_ir/duplicate record member {key}"));
            }
            r.take(Some(":"))?;
            let val = parse_expression(r, types, 1)?;
            fields.push((key, val));
            r.accept(",");
        }
        if let Some(members) = types.get(&token) {
            let expected: HashSet<&str> = members.iter().map(|(k, _)| k.as_str()).collect();
            let got: HashSet<&str> = seen.iter().map(|s| s.as_str()).collect();
            if expected != got {
                return Err(format!(
                    "aace.store_ir/missing or extra fields constructing {token}"
                ));
            }
        }
        Expr::Object(fields)
    } else if token == "List" && r.accept("<") {
        r.typename()?;
        for part in [">", ".", "new", "("] {
            r.take(Some(part))?;
        }
        let inner = parse_expression(r, types, 1)?;
        r.take(Some(")"))?;
        inner
    } else if token == "." {
        if r.peek().starts_with('"') {
            let raw = r.take(None)?;
            Expr::Emit(decode_store_string(&raw)?)
        } else {
            Expr::Model(r.name()?)
        }
    } else {
        Expr::Id(token)
    };

    while !r.peek().is_empty() && !r.tokens[r.at].newline {
        if r.accept("[") {
            let idx = parse_expression(r, types, 1)?;
            r.take(Some("]"))?;
            node = Expr::Index(Box::new(node), Box::new(idx));
        } else if r.accept("(") {
            let args = parse_arguments(r, types, ")")?;
            node = Expr::Call(Box::new(node), args);
        } else if r.accept(".") {
            let name = r.name()?;
            if name != "wait" {
                node = Expr::Member(Box::new(node), name);
            }
        } else if r.peek() == "as" && floor <= 8 {
            r.take(Some("as"))?;
            let ty = r.typename()?;
            node = Expr::Cast(ty, Box::new(node));
        } else if precedence(r.peek()) >= floor {
            let op = r.take(None)?;
            let prec = precedence(&op);
            let rhs = parse_expression(r, types, prec + 1)?;
            node = Expr::Binary(op, Box::new(node), Box::new(rhs));
        } else {
            break;
        }
    }
    Ok(node)
}

pub fn parse_arguments(
    r: &mut StoreReader,
    types: &TypeMap,
    end: &str,
) -> Result<Vec<Expr>, String> {
    let mut args = Vec::new();
    while !r.accept(end) {
        args.push(parse_expression(r, types, 1)?);
        if r.peek() != end {
            r.take(Some(","))?;
        }
    }
    Ok(args)
}

#[derive(Debug, Clone)]
pub struct StoreFunction {
    pub module: String,
    pub name: String,
    pub params: Vec<(String, String)>,
    pub result: String,
    pub start: usize,
    pub end: usize,
    pub symbol: String,
    pub handler: bool,
    pub tokens: Vec<Lexeme>,
    pub local_name: String,
    pub auto_fwd: bool,
}

#[derive(Debug, Clone)]
pub struct StoreField {
    pub key: String,
    pub ty: String,
    pub slot: String,
    pub default_module: String,
    pub default_tokens: Vec<Lexeme>,
}

#[derive(Debug, Clone)]
pub enum InputSpec {
    Single(String, Expr),
    Multi {
        branches: Vec<(String, Option<Expr>, Expr)>,
        default_module: String,
        default_expr: Expr,
    },
}

#[derive(Debug, Clone)]
pub enum CallbackSpec {
    UnboundMsg,
    Fn(usize),
    ModLocal(String, String),
    EntryLocal(String),
    Multi(Vec<(String, Option<Expr>, usize)>),
}

#[derive(Debug, Clone)]
pub enum OutputSpec {
    Types(Vec<String>),
    Fn(usize),
    Multi(Vec<(String, Option<Expr>, usize)>),
}

#[derive(Debug, Clone)]
pub struct TimerSpec {
    pub period_ms: u32,
    pub cond: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct ExternFnSpec {
    pub sidecar: String,
    pub local_name: String,
    pub params: Vec<(String, String)>,
    pub result: String,
}

#[derive(Debug, Clone)]
pub struct FragmentSpec {
    pub module: String,
    pub params: Vec<(String, String)>,
    pub tokens: Vec<Lexeme>,
}

pub struct StoreProgram {
    pub package: Value,
    pub timers: Vec<((String, String), TimerSpec)>,
    pub inline_inputs: HashMap<(String, String), String>,
    pub event_types: HashMap<String, Vec<Lexeme>>,
    pub streams: HashMap<(String, String), String>,
    pub unhandled: HashMap<String, HashMap<String, Vec<String>>>,
    pub routes: Vec<(String, String)>,
    pub entry: String,
    pub store: String,
    pub stores: Vec<(String, String)>,
    pub store_by_name: HashMap<String, String>,
    pub store_name: Option<String>,
    pub functions: Vec<StoreFunction>,
    pub names: HashMap<(String, String), usize>,
    pub messages_order: Vec<String>,
    pub messages: HashMap<String, Vec<String>>,
    pub types: TypeMap,
    pub module_types: HashMap<(String, String), TypeMembers>,
    pub fields: Vec<StoreField>,
    pub field_idx: HashMap<String, usize>,
    pub views: Vec<((String, String), Vec<Lexeme>)>,
    pub widgets_order: Vec<String>,
    pub widgets: HashMap<String, String>,
    pub recipes: Vec<((String, String), Vec<Lexeme>)>,
    pub fragments_order: Vec<String>,
    pub fragments: HashMap<String, FragmentSpec>,
    pub fragment_defaults: HashMap<String, HashMap<String, Expr>>,
    pub callbacks: HashMap<String, HashMap<String, CallbackSpec>>,
    pub raw_callback_types: HashMap<String, HashMap<String, String>>,
    pub services: Vec<(String, String)>,
    pub design: HashMap<String, Vec<Lexeme>>,
    pub constants: Vec<String>,
    pub constant_idx: HashMap<String, usize>,
    pub file_bindings: HashMap<String, (String, String)>,
    pub storage_bindings: Vec<(String, String, String, String)>,
    pub key_bindings: Vec<(String, String, String)>,
    pub widget_context_bindings: Vec<(String, String)>,
    pub initial_model: Option<usize>,
    pub initial_database: Option<usize>,
    pub initial_inputs: Option<usize>,
    pub initial_tick: Option<usize>,
    pub input_fields: Vec<(String, InputSpec)>,
    pub computed: HashMap<(String, String), Vec<Lexeme>>,
    pub outputs: HashMap<String, HashMap<String, OutputSpec>>,
    pub props: HashMap<String, Vec<(String, String)>>,
    pub props_order: Vec<String>,
    pub watches: HashMap<String, Vec<(Vec<String>, usize)>>,
    pub watches_order: Vec<String>,
    pub web_components: HashSet<String>,
    pub web_fns: HashSet<String>,
    pub actions: HashMap<String, (String, HashMap<String, Expr>)>,
    pub toolbar_items: Vec<(String, Option<String>)>,
    pub scope_module: HashMap<String, String>,
    pub extern_fns: HashMap<String, ExternFnSpec>,
    pub units: Vec<String>,
}

impl StoreProgram {
    pub fn build(package: Value) -> Result<Self, String> {
        let entry = package["entry_module"]
            .as_str()
            .ok_or("aace.store_ir/missing entry_module")?
            .to_owned();
        let store = package["store"]["module"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let mut routes = Vec::new();
        if let Some(rmap) = package.get("routes").and_then(|v| v.as_object()) {
            for (k, v) in rmap {
                if let Some(m) = v.as_str() {
                    routes.push((k.clone(), m.to_owned()));
                }
            }
        }
        let mut p = Self {
            package,
            timers: Vec::new(),
            inline_inputs: HashMap::new(),
            event_types: HashMap::new(),
            streams: HashMap::new(),
            unhandled: HashMap::new(),
            routes,
            entry,
            store,
            stores: Vec::new(),
            store_by_name: HashMap::new(),
            store_name: None,
            functions: Vec::new(),
            names: HashMap::new(),
            messages_order: Vec::new(),
            messages: HashMap::new(),
            types: HashMap::new(),
            module_types: HashMap::new(),
            fields: Vec::new(),
            field_idx: HashMap::new(),
            views: Vec::new(),
            widgets_order: Vec::new(),
            widgets: HashMap::new(),
            recipes: Vec::new(),
            fragments_order: Vec::new(),
            fragments: HashMap::new(),
            fragment_defaults: HashMap::new(),
            callbacks: HashMap::new(),
            raw_callback_types: HashMap::new(),
            services: Vec::new(),
            design: HashMap::new(),
            constants: Vec::new(),
            constant_idx: HashMap::new(),
            file_bindings: HashMap::new(),
            storage_bindings: Vec::new(),
            key_bindings: Vec::new(),
            widget_context_bindings: Vec::new(),
            initial_model: None,
            initial_database: None,
            initial_inputs: None,
            initial_tick: None,
            input_fields: Vec::new(),
            computed: HashMap::new(),
            outputs: HashMap::new(),
            props: HashMap::new(),
            props_order: Vec::new(),
            watches: HashMap::new(),
            watches_order: Vec::new(),
            web_components: HashSet::new(),
            web_fns: HashSet::new(),
            actions: HashMap::new(),
            toolbar_items: Vec::new(),
            scope_module: HashMap::new(),
            extern_fns: HashMap::new(),
            units: Vec::new(),
        };

        let order: Vec<String> = p.package["order"]
            .as_array()
            .ok_or("aace.store_ir/missing order")?
            .iter()
            .filter_map(|v| v.as_str().map(ToOwned::to_owned))
            .collect();

        for module in order {
            let item = p.package["modules"][&module].clone();
            let path_str = item["path"]
                .as_str()
                .ok_or_else(|| format!("aace.store_ir/missing path for {module}"))?;
            let data = std::fs::read(path_str)
                .map_err(|e| format!("aace.store_ir/read {path_str}: {e}"))?;
            if sha256_bytes_hex(&data) != item["sha256"].as_str().unwrap_or("") {
                return Err(format!("aace.store_ir/module changed: {module}"));
            }
            let is_dep = item.get("dependency").and_then(|v| v.as_str()).is_some();
            let mut widget_count = 0usize;
            for decl in store_declarations(&data)? {
                let key = decl.name;
                match decl.kind.as_str() {
                    "type" => {
                        let members = parse_params(decl.body)?;
                        p.module_types.insert((module.clone(), key.clone()), members.clone());
                        p.types.entry(key).or_insert(members);
                    }
                    "var" => {
                        let ty = decl
                            .result
                            .ok_or_else(|| format!("aace.store_ir/missing var type {key}"))?;
                        p.add_field(&module, &key, &ty, decl.body)?;
                    }
                    "tag" => {
                        p.event_types.insert(key, decl.body);
                    }
                    "fn" => {
                        if decl
                            .result
                            .as_deref()
                            .is_some_and(|r| r.starts_with("Stream<"))
                        {
                            let toks: Vec<&str> = decl.body.iter().map(|t| t.text.as_str()).collect();
                            if toks != ["return", "bus", ".", "subscribe", "(", ")"] {
                                return Err(format!("aace.store_ir/unknown stream source {key}"));
                            }
                            p.streams
                                .insert((module.clone(), key), decl.result.unwrap());
                            continue;
                        }
                        let fn_params = parse_params(decl.args)?;
                        let idx = p.add_fn(&module, &key, fn_params, decl.result, decl.body, false)?;
                        if decl.is_extern {
                            let sidecar = module
                                .strip_prefix("back.")
                                .unwrap_or(&module)
                                .to_owned();
                            let has_sc = p
                                .package
                                .get("rust_sidecars")
                                .and_then(|v| v.get(&sidecar))
                                .is_some();
                            if !has_sc {
                                return Err(format!(
                                    "aace.store_ir/extern fn {module}.{key} has no matching rust_sidecar"
                                ));
                            }
                            let f = &p.functions[idx];
                            p.extern_fns.insert(
                                f.symbol.clone(),
                                ExternFnSpec {
                                    sidecar,
                                    local_name: key,
                                    params: f.params.clone(),
                                    result: f.result.clone(),
                                },
                            );
                        }
                    }
                    "widget" | "store" => {
                        let is_store_decl = decl.kind == "store";
                        let mut scope = module.clone();
                        if is_store_decl {
                            p.store_name = Some(key.clone());
                            p.stores.push((module.clone(), key.clone()));
                            p.store_by_name.insert(key.clone(), module.clone());
                        } else {
                            if (is_dep || !decl.args.is_empty())
                                && Self::is_stateless_widget(&decl.body)?
                            {
                                let mut rv = StoreReader::new(decl.body);
                                let mut vblock = Vec::new();
                                while !rv.peek().is_empty() {
                                    let sk = rv.name()?;
                                    if matches!(sk.as_str(), "view" | "msg") && rv.peek() != "{" {
                                        let _ = rv.name()?;
                                    }
                                    let blk = rv.block("{")?;
                                    if sk == "view" {
                                        vblock = blk;
                                    }
                                }
                                let (plist, pdefs) = p.parse_prop_params(decl.args)?;
                                p.insert_fragment(key.clone(), module.clone(), plist, vblock);
                                p.fragment_defaults.insert(key, pdefs);
                                continue;
                            }
                            if widget_count > 0 {
                                scope = format!("{module}__{key}");
                                p.scope_module.insert(scope.clone(), module.clone());
                            }
                            widget_count += 1;
                            if !p.widgets.contains_key(&key) {
                                p.widgets_order.push(key.clone());
                            }
                            p.widgets.insert(key.clone(), scope.clone());
                            if is_dep {
                                p.parse_widget_props(&scope, decl.args)?;
                            } else {
                                let raw: HashMap<String, String> =
                                    parse_params(decl.args)?.into_iter().collect();
                                p.raw_callback_types.insert(scope.clone(), raw);
                                p.callbacks.entry(scope.clone()).or_default();
                            }
                        }
                        p.parse_component(&scope, decl.body, is_store_decl)?;
                    }
                    "style" => {
                        p.recipes.push(((module.clone(), key), decl.body));
                    }
                    "view" => {
                        let plist = parse_params(decl.args)?;
                        p.insert_fragment(key, module.clone(), plist, decl.body);
                    }
                    "use_web" => {
                        p.web_components.insert(key);
                    }
                    "use_web_fn" => {
                        p.web_fns.insert(key);
                    }
                    "use" | "design" => {}
                    other => {
                        return Err(format!(
                            "aace.store_ir/unexpected Store declaration {other}"
                        ));
                    }
                }
            }
        }

        p.wire_callbacks()?;
        p.bind_inputs()?;

        // Check consistent record layouts between back.api and frontend types for service completions
        for (_, callback) in &p.services {
            if let Some(mtypes) = p.messages.get(callback) {
                for ty in mtypes {
                    let mut check_names = vec![ty.as_str()];
                    if let Some(members) = p.types.get(ty) {
                        for (_, v) in members {
                            check_names.push(v.trim_start_matches(['?', '[', ']']));
                        }
                    }
                    for name in check_names {
                        let Some(back_def) = p.module_types.get(&("back.api".to_owned(), name.to_owned())) else {
                            continue;
                        };
                        for ((mod_name, mname), members) in &p.module_types {
                            if !mod_name.starts_with("back.") && mname == name && back_def != members {
                                return Err(format!("aace.store_ir/inconsistent record layout {name}"));
                            }
                        }
                    }
                }
            }
        }

        let entry_clone = p.entry.clone();
        p.initial_model = Some(p.add_fn(&entry_clone, "__init_model", Vec::new(), None, Vec::new(), false)?);
        p.initial_database = Some(p.add_fn(&entry_clone, "__init_database", Vec::new(), None, Vec::new(), false)?);
        if !p.input_fields.is_empty() {
            p.initial_inputs = Some(p.add_fn(&entry_clone, "__sync_props", Vec::new(), None, Vec::new(), false)?);
        }
        let timer_keys: HashSet<(String, String)> = p.timers.iter().map(|(k, _)| k.clone()).collect();
        let extra_tick_count = p
            .functions
            .iter()
            .filter(|f| {
                f.handler
                    && f.local_name == "Tick"
                    && !timer_keys.contains(&(f.module.clone(), f.local_name.clone()))
            })
            .count();
        if extra_tick_count + p.timers.len() > 1 {
            p.initial_tick = Some(p.add_fn(&entry_clone, "__tick_all", Vec::new(), None, Vec::new(), false)?);
        }

        let fn_count = p.functions.len();
        let mut units = Vec::with_capacity(fn_count);
        for fi in 0..fn_count {
            let emitted = {
                let mut lower = StoreLowerer::new(&mut p, fi);
                lower.emit()?
            };
            units.push(emitted);
        }
        p.units = units;
        Ok(p)
    }

    fn insert_fragment(
        &mut self,
        key: String,
        module: String,
        params: Vec<(String, String)>,
        tokens: Vec<Lexeme>,
    ) {
        if !self.fragments.contains_key(&key) {
            self.fragments_order.push(key.clone());
        }
        self.fragments.insert(
            key,
            FragmentSpec {
                module,
                params,
                tokens,
            },
        );
    }

    fn is_stateless_widget(body: &[Lexeme]) -> Result<bool, String> {
        let mut r = StoreReader::new(body.to_vec());
        let mut seen = Vec::new();
        while !r.peek().is_empty() {
            let key = r.name()?;
            if matches!(key.as_str(), "view" | "msg") && r.peek() != "{" {
                let _ = r.name()?;
            }
            r.block("{")?;
            seen.push(key);
        }
        let ok = seen == ["view"]
            || (seen.len() == 2
                && seen.iter().any(|s| s == "msg")
                && seen.iter().any(|s| s == "view"));
        Ok(ok)
    }

    fn parse_prop_params(
        &self,
        args: Vec<Lexeme>,
    ) -> Result<(Vec<(String, String)>, HashMap<String, Expr>), String> {
        let mut r = StoreReader::new(args);
        let mut out = Vec::new();
        let mut defaults = HashMap::new();
        while !r.peek().is_empty() {
            let name = r.name()?;
            r.take(Some(":"))?;
            let ty = r.typename()?;
            if r.accept("=") {
                defaults.insert(name.clone(), parse_expression(&mut r, &self.types, 1)?);
            }
            out.push((name, ty));
            r.accept(",");
        }
        Ok((out, defaults))
    }

    pub fn base_module<'a>(&'a self, module: &'a str) -> &'a str {
        self.scope_module.get(module).map(|s| s.as_str()).unwrap_or(module)
    }

    pub fn types_for(&self, module: &str) -> TypeMap {
        let base = self.base_module(module);
        let mut result = self.types.clone();
        if let Some(imps) = self
            .package
            .get("modules")
            .and_then(|m| m.get(base))
            .and_then(|m| m.get("imports"))
            .and_then(|v| v.as_object())
        {
            for (origin, names_val) in imps {
                let resolved = if origin.contains('.')
                    && self.package["modules"].get(origin).is_none()
                {
                    origin.split_once('.').map(|(_, b)| b).unwrap_or(origin)
                } else {
                    origin.as_str()
                };
                if let Some(arr) = names_val.as_array() {
                    for nv in arr {
                        let Some(name) = nv.as_str() else { continue };
                        if let Some(m) = self.module_types.get(&(resolved.to_owned(), name.to_owned())) {
                            result.insert(name.to_owned(), m.clone());
                        } else if let Some(m) = self.module_types.get(&(origin.clone(), name.to_owned())) {
                            result.insert(name.to_owned(), m.clone());
                        }
                    }
                }
            }
        }
        for ((mod_name, name), members) in &self.module_types {
            if mod_name == module || mod_name == base {
                result.insert(name.clone(), members.clone());
            }
        }
        result
    }

    pub fn name(&self, module: &str, local: &str) -> String {
        if module == self.entry {
            local.to_owned()
        } else {
            format!("{}_{local}", module.replace('.', "_"))
        }
    }

    pub fn is_store_module(&self, module: &str) -> bool {
        self.stores.iter().any(|(m, _)| m == module)
    }

    pub fn field_by_key(&self, key: &str) -> Option<&StoreField> {
        self.field_idx.get(key).map(|&i| &self.fields[i])
    }

    pub fn view_tokens(&self, module: &str, name: &str) -> Option<&[Lexeme]> {
        self.views
            .iter()
            .rev()
            .find(|((m, n), _)| m == module && n == name)
            .map(|(_, toks)| toks.as_slice())
    }

    fn set_view(&mut self, module: String, name: String, tokens: Vec<Lexeme>) {
        if let Some(slot) = self
            .views
            .iter_mut()
            .find(|((m, n), _)| m == &module && n == &name)
        {
            slot.1 = tokens;
        } else {
            self.views.push(((module, name), tokens));
        }
    }

    fn add_field(
        &mut self,
        module: &str,
        key: &str,
        ty: &str,
        tokens: Vec<Lexeme>,
    ) -> Result<(), String> {
        let name = self.name(module, key);
        if self.field_idx.contains_key(&name) {
            return Err(format!("aace.store_ir/duplicate field {name}"));
        }
        let idx = self.fields.len();
        self.fields.push(StoreField {
            key: name.clone(),
            ty: ty.to_owned(),
            slot: idx.to_string(),
            default_module: module.to_owned(),
            default_tokens: tokens,
        });
        self.field_idx.insert(name, idx);
        Ok(())
    }

    pub fn add_message(&mut self, name: String, types: Vec<String>) {
        if !self.messages.contains_key(&name) {
            self.messages_order.push(name.clone());
        }
        self.messages.insert(name, types);
    }

    fn add_fn(
        &mut self,
        module: &str,
        key: &str,
        args: Vec<(String, String)>,
        ty: Option<String>,
        body: Vec<Lexeme>,
        handler: bool,
    ) -> Result<usize, String> {
        if self.names.contains_key(&(module.to_owned(), key.to_owned())) {
            return Err(format!("aace.store_ir/duplicate function {module}.{key}"));
        }
        let (start, end) = if let (Some(first), Some(last)) = (body.first(), body.last()) {
            (first.start, last.end)
        } else {
            (0, 0)
        };
        let mut res_ty = ty;
        if !handler && res_ty.is_none() && body.iter().any(|t| t.text == "return") {
            res_ty = Some("Val".to_owned());
        }
        let idx = self.functions.len();
        let fn_name = self.name(module, key);
        let f = StoreFunction {
            module: module.to_owned(),
            name: fn_name,
            params: args,
            result: res_ty.unwrap_or_else(|| "unit".to_owned()),
            start,
            end,
            symbol: format!("au{idx}"),
            handler,
            tokens: body,
            local_name: key.to_owned(),
            auto_fwd: false,
        };
        self.names.insert((module.to_owned(), key.to_owned()), idx);
        self.functions.push(f);
        Ok(idx)
    }

    pub fn literal(&mut self, value: &Value) -> String {
        if value.is_null() {
            return "0".to_owned();
        }
        let key = serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned());
        let idx = if let Some(&i) = self.constant_idx.get(&key) {
            i
        } else {
            let i = self.constants.len();
            self.constants.push(key.clone());
            self.constant_idx.insert(key, i);
            i
        };
        let s = idx.to_string();
        api_call(1, &[&s])
    }

    fn parse_widget_props(&mut self, module: &str, args: Vec<Lexeme>) -> Result<(), String> {
        let mut r = StoreReader::new(args);
        let mut fields: Vec<(String, String)> = Vec::new();
        self.callbacks.entry(module.to_owned()).or_default();
        let types = self.types_for(module);
        while !r.peek().is_empty() {
            let name = r.name()?;
            r.take(Some(":"))?;
            let ty = r.typename()?;
            if ty == "msg" {
                self.callbacks
                    .entry(module.to_owned())
                    .or_default()
                    .insert(name, CallbackSpec::UnboundMsg);
                r.accept(",");
                continue;
            }
            let default_tokens = if r.accept("=") {
                let start = r.at;
                parse_expression(&mut r, &types, 1)?;
                r.tokens[start..r.at].to_vec()
            } else {
                let default_src = match ty.as_str() {
                    "str" | "Str" => "\"\"",
                    "bool" => "false",
                    "int" => "0",
                    "float" => "0.0",
                    "List" => "[]",
                    "Object" => "{}",
                    s if s.starts_with("[]") => "[]",
                    _ => "null",
                };
                lex_store(default_src.as_bytes())?
            };
            self.add_field(module, &name, &ty, default_tokens)?;
            fields.push((name, ty));
            r.accept(",");
        }
        if !self.props.contains_key(module) {
            self.props_order.push(module.to_owned());
        }
        self.props.insert(module.to_owned(), fields);
        Ok(())
    }

    fn matches_widget_tag(body: &[Lexeme], i: usize, key: &str) -> Option<usize> {
        if body[i].text == key && i + 1 < body.len() && matches!(body[i + 1].text.as_str(), "(" | "{") {
            return Some(i + 1);
        }
        let mut parts = vec![body[i].text.as_str()];
        let mut j = i + 1;
        while j + 1 < body.len() && body[j].text == "-" {
            parts.push(body[j + 1].text.as_str());
            j += 2;
        }
        if parts.len() >= 2 && j < body.len() && matches!(body[j].text.as_str(), "(" | "{") {
            let mut pascal = String::new();
            for p in parts {
                let mut chars = p.chars();
                if let Some(first) = chars.next() {
                    pascal.push(first.to_ascii_uppercase());
                    for c in chars {
                        pascal.push(c.to_ascii_lowercase());
                    }
                }
            }
            if pascal == key {
                return Some(j);
            }
        }
        None
    }

    fn subst_id(node: &Expr, replacements: &HashMap<String, Expr>) -> Expr {
        match node {
            Expr::Id(name) => replacements.get(name).cloned().unwrap_or_else(|| node.clone()),
            Expr::Choice(c, y, n) => Expr::Choice(
                Box::new(Self::subst_id(c, replacements)),
                Box::new(Self::subst_id(y, replacements)),
                Box::new(Self::subst_id(n, replacements)),
            ),
            Expr::Unary(op, x) => Expr::Unary(op.clone(), Box::new(Self::subst_id(x, replacements))),
            Expr::Binary(op, l, r) => Expr::Binary(
                op.clone(),
                Box::new(Self::subst_id(l, replacements)),
                Box::new(Self::subst_id(r, replacements)),
            ),
            Expr::List(xs) => Expr::List(xs.iter().map(|x| Self::subst_id(x, replacements)).collect()),
            Expr::Object(fs) => Expr::Object(
                fs.iter()
                    .map(|(k, v)| (k.clone(), Self::subst_id(v, replacements)))
                    .collect(),
            ),
            Expr::Index(b, i) => Expr::Index(
                Box::new(Self::subst_id(b, replacements)),
                Box::new(Self::subst_id(i, replacements)),
            ),
            Expr::Member(b, m) => Expr::Member(Box::new(Self::subst_id(b, replacements)), m.clone()),
            Expr::Call(f, args) => Expr::Call(
                Box::new(Self::subst_id(f, replacements)),
                args.iter().map(|a| Self::subst_id(a, replacements)).collect(),
            ),
            Expr::Cast(t, x) => Expr::Cast(t.clone(), Box::new(Self::subst_id(x, replacements))),
            Expr::Styles(a, b) => Expr::Styles(
                Box::new(Self::subst_id(a, replacements)),
                Box::new(Self::subst_id(b, replacements)),
            ),
            Expr::JsonField(p, k) => {
                Expr::JsonField(Box::new(Self::subst_id(p, replacements)), k.clone())
            }
            _ => node.clone(),
        }
    }

    fn find_widget_owners(
        &self,
        key: &str,
        include_named: bool,
    ) -> Result<Vec<(String, Vec<Lexeme>, HashMap<String, Expr>, Option<Expr>, Vec<String>)>, String>
    {
        let mut owners = Vec::new();
        for ((parent, view_name), body) in &self.views {
            if !view_name.is_empty() && !include_named {
                continue;
            }
            let types = self.types_for(parent);
            let mut depth = 0usize;
            let mut loop_scopes: Vec<(usize, String, Expr)> = Vec::new();
            let mut cond_scopes: Vec<(usize, Expr)> = Vec::new();
            let mut else_chain: HashMap<usize, Expr> = HashMap::new();
            let mut i = 0usize;
            while i < body.len() {
                let tok = body[i].text.as_str();
                if tok == "for" && i + 3 < body.len() && body[i + 2].text == "in" {
                    let var_name = body[i + 1].text.clone();
                    let mut r_iter = StoreReader::new(body[i + 3..].to_vec());
                    let iter_expr = parse_expression(&mut r_iter, &types, 1)?;
                    let mut j = i + 3 + r_iter.at;
                    while j < body.len() && body[j].text != "{" {
                        j += 1;
                    }
                    if j < body.len() {
                        loop_scopes.push((depth + 1, var_name, iter_expr));
                    }
                } else if tok == "if" && (i == 0 || body[i - 1].text != "else") {
                    let mut r_cond = StoreReader::new(body[i + 1..].to_vec());
                    let cond_expr = parse_expression(&mut r_cond, &types, 1)?;
                    let j = i + 1 + r_cond.at;
                    if j < body.len() && body[j].text == "{" {
                        cond_scopes.push((depth + 1, cond_expr.clone()));
                        else_chain.insert(depth + 1, cond_expr);
                    }
                } else if tok == "{" {
                    depth += 1;
                } else if tok == "}" {
                    let closed_cond = else_chain.remove(&depth);
                    loop_scopes.retain(|s| s.0 < depth);
                    cond_scopes.retain(|s| s.0 < depth);
                    if let Some(cc) = closed_cond {
                        if i + 1 < body.len() && body[i + 1].text == "else" {
                            let neg = Expr::Unary("!".to_owned(), Box::new(cc.clone()));
                            if i + 2 < body.len() && body[i + 2].text == "{" {
                                cond_scopes.push((depth, neg));
                            } else if i + 2 < body.len() && body[i + 2].text == "if" {
                                let mut r_cond = StoreReader::new(body[i + 3..].to_vec());
                                let cond_expr = parse_expression(&mut r_cond, &types, 1)?;
                                let j = i + 3 + r_cond.at;
                                if j < body.len() && body[j].text == "{" {
                                    cond_scopes.push((
                                        depth,
                                        Expr::Binary(
                                            "&&".to_owned(),
                                            Box::new(neg),
                                            Box::new(cond_expr.clone()),
                                        ),
                                    ));
                                    else_chain.insert(
                                        depth,
                                        Expr::Binary(
                                            "||".to_owned(),
                                            Box::new(cc),
                                            Box::new(cond_expr),
                                        ),
                                    );
                                }
                            }
                        }
                    }
                    depth = depth.saturating_sub(1);
                }

                if let Some(paren) = Self::matches_widget_tag(body, i, key) {
                    let mut env = HashMap::new();
                    for (_, vname, iexpr) in &loop_scopes {
                        let len_call = Expr::Call(
                            Box::new(Expr::Member(Box::new(iexpr.clone()), "len".to_owned())),
                            Vec::new(),
                        );
                        env.insert(
                            vname.clone(),
                            Expr::Choice(
                                Box::new(Expr::Binary(
                                    ">".to_owned(),
                                    Box::new(len_call),
                                    Box::new(Expr::Lit(Value::from(0))),
                                )),
                                Box::new(Expr::Index(
                                    Box::new(iexpr.clone()),
                                    Box::new(Expr::Lit(Value::from(0))),
                                )),
                                Box::new(Expr::Lit(Value::String(String::new()))),
                            ),
                        );
                    }
                    let mut mounted: Option<Expr> = None;
                    for (_, cexpr) in &cond_scopes {
                        mounted = Some(match mounted {
                            None => cexpr.clone(),
                            Some(prev) => Expr::Binary(
                                "&&".to_owned(),
                                Box::new(prev),
                                Box::new(cexpr.clone()),
                            ),
                        });
                    }
                    let mut preader = StoreReader::new(body[paren..].to_vec());
                    let open = preader.peek().to_owned();
                    let pblock = preader.block(&open)?;
                    let mut slot_names = Vec::new();
                    if preader.peek() == "{" {
                        let sbody = preader.block("{")?;
                        let mut si = 0usize;
                        while si + 2 < sbody.len() {
                            if sbody[si].text == "slot" && sbody[si + 1].text == "(" {
                                let mut sr = StoreReader::new(sbody[si + 1..].to_vec());
                                let mut sp = StoreReader::new(sr.block("(")?);
                                while !sp.peek().is_empty() {
                                    let sk = sp.name()?;
                                    sp.take(Some(":"))?;
                                    let sv = parse_expression(&mut sp, &types, 1)?;
                                    if sk == "name" {
                                        if let Expr::Lit(Value::String(sn)) = sv {
                                            slot_names.push(sn);
                                        }
                                    }
                                    sp.accept(",");
                                }
                            }
                            si += 1;
                        }
                    }
                    owners.push((parent.clone(), pblock, env, mounted, slot_names));
                }
                i += 1;
            }
        }
        Ok(owners)
    }

    fn unwrap_event_call(expr: &Expr) -> &Expr {
        if let Expr::Call(callee, args) = expr {
            if matches!(callee.as_ref(), Expr::Model(_))
                && args.len() == 1
                && matches!(&args[0], Expr::Id(s) if s == "$event" || s == "$0")
            {
                return callee.as_ref();
            }
        }
        expr
    }

    fn wire_props(&mut self, key: &str, module: &str) -> Result<(), String> {
        let mut owners = self.find_widget_owners(key, false)?;
        if owners.is_empty() {
            owners = self.find_widget_owners(key, true)?;
        }
        if owners.is_empty() {
            let frag_hit = self.fragments.values().any(|frag| {
                (0..frag.tokens.len()).any(|i| Self::matches_widget_tag(&frag.tokens, i, key).is_some())
            });
            if frag_hit && self.view_tokens(module, "").is_some() {
                let mut plist = self.props.get(module).cloned().unwrap_or_default();
                if let Some(cbs) = self.callbacks.get(module) {
                    for (ck, cv) in cbs {
                        if matches!(cv, CallbackSpec::UnboundMsg) {
                            plist.push((ck.clone(), "msg".to_owned()));
                        }
                    }
                }
                let mod_types = self.types_for(module);
                let mut pdefs = HashMap::new();
                let prefix = format!("{module}_");
                for f in &self.fields {
                    if f.default_module == module {
                        let local = f.key.strip_prefix(&prefix).unwrap_or(&f.key).to_owned();
                        let mut dr = StoreReader::new(f.default_tokens.clone());
                        pdefs.insert(local, parse_expression(&mut dr, &mod_types, 1)?);
                    }
                }
                let vtoks = self.view_tokens(module, "").unwrap().to_vec();
                self.insert_fragment(key.to_owned(), module.to_owned(), plist, vtoks);
                self.fragment_defaults.insert(key.to_owned(), pdefs);
                self.widgets.remove(key);
                self.widgets_order.retain(|k| k != key);
                self.props.remove(module);
                self.props_order.retain(|m| m != module);
                return Ok(());
            }
            self.widgets.remove(key);
            self.widgets_order.retain(|k| k != key);
            self.props.remove(module);
            self.props_order.retain(|m| m != module);
            self.callbacks.remove(module);
            return Ok(());
        }

        let prop_names: HashSet<String> = self
            .props
            .get(module)
            .map(|v| v.iter().map(|(k, _)| k.clone()).collect())
            .unwrap_or_default();

        if owners.len() == 1 {
            let (parent, pblock, env, mounted, slot_names) = owners.pop().unwrap();
            if !slot_names.is_empty() {
                let ssn = self.name(module, "__supplied_slot_names");
                if let Some(&fi) = self.field_idx.get(&ssn) {
                    let inner = serde_json::to_string(&slot_names).unwrap_or_default();
                    let quoted = serde_json::to_string(&inner).unwrap_or_default();
                    self.fields[fi].default_module = module.to_owned();
                    self.fields[fi].default_tokens = lex_store(quoted.as_bytes())?;
                }
            }
            let ptypes = self.types_for(&parent);
            let mut r = StoreReader::new(pblock);
            while !r.peek().is_empty() {
                let name = r.name()?;
                r.take(Some(":"))?;
                let mut expr = parse_expression(&mut r, &ptypes, 1)?;
                if !env.is_empty() {
                    expr = Self::subst_id(&expr, &env);
                }
                if name == "key" {
                    // ignore
                } else if prop_names.contains(&name) {
                    if name == "open" {
                        if let Some(m) = &mounted {
                            expr = Expr::Binary("&&".to_owned(), Box::new(m.clone()), Box::new(expr));
                        }
                    }
                    let fk = self.name(module, &name);
                    self.set_input_field(fk, InputSpec::Single(parent.clone(), expr));
                } else if matches!(
                    self.callbacks.get(module).and_then(|c| c.get(&name)),
                    Some(CallbackSpec::UnboundMsg)
                ) {
                    let target = Self::unwrap_event_call(&expr);
                    let Expr::Model(tname) = target else {
                        return Err(format!("aace.store_ir/unknown callback target on {key}: {name}"));
                    };
                    let fn_idx = *self
                        .names
                        .get(&(parent.clone(), tname.clone()))
                        .ok_or_else(|| format!("aace.store_ir/unknown callback fn {parent}.{tname}"))?;
                    self.callbacks
                        .entry(module.to_owned())
                        .or_default()
                        .insert(name, CallbackSpec::Fn(fn_idx));
                } else {
                    let target = Self::unwrap_event_call(&expr);
                    let event_key = name
                        .strip_prefix("on")
                        .map(|s| s.trim_start_matches('_'))
                        .unwrap_or("");
                    let out_spec = self.outputs.get(module).and_then(|o| o.get(event_key));
                    let Expr::Model(tname) = target else {
                        return Err(format!("aace.store_ir/unknown property on {key}: {name}"));
                    };
                    let Some(OutputSpec::Types(expected_types)) = out_spec else {
                        return Err(format!("aace.store_ir/unknown property on {key}: {name}"));
                    };
                    let fn_idx = *self
                        .names
                        .get(&(parent.clone(), tname.clone()))
                        .ok_or_else(|| format!("aace.store_ir/unknown event fn {parent}.{tname}"))?;
                    let f = &self.functions[fn_idx];
                    if expected_types.len() != f.params.len()
                        || !expected_types
                            .iter()
                            .zip(f.params.iter())
                            .all(|(a, (_, b))| a == b || b == "Val")
                    {
                        return Err(format!("aace.store_ir/wrong event type {name}"));
                    }
                    self.outputs
                        .entry(module.to_owned())
                        .or_default()
                        .insert(event_key.to_owned(), OutputSpec::Fn(fn_idx));
                }
                r.accept(",");
            }
        } else {
            let mut prop_branches: HashMap<String, Vec<(String, Option<Expr>, Expr)>> = prop_names
                .iter()
                .map(|n| (n.clone(), Vec::new()))
                .collect();
            let out_keys: Vec<String> = self
                .outputs
                .get(module)
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default();
            let mut event_branches: HashMap<String, Vec<(String, Option<Expr>, usize)>> = out_keys
                .iter()
                .map(|k| (k.clone(), Vec::new()))
                .collect();
            let cb_keys: Vec<String> = self
                .callbacks
                .get(module)
                .map(|c| c.keys().cloned().collect())
                .unwrap_or_default();
            let mut cb_branches: HashMap<String, Vec<(String, Option<Expr>, usize)>> = cb_keys
                .iter()
                .map(|k| (k.clone(), Vec::new()))
                .collect();

            for (parent, pblock, env, mounted, _slot_names) in owners {
                let ptypes = self.types_for(&parent);
                let mut r = StoreReader::new(pblock);
                while !r.peek().is_empty() {
                    let name = r.name()?;
                    r.take(Some(":"))?;
                    let mut expr = parse_expression(&mut r, &ptypes, 1)?;
                    if !env.is_empty() {
                        expr = Self::subst_id(&expr, &env);
                    }
                    if name == "key" {
                        // ignore
                    } else if prop_names.contains(&name) {
                        if name == "open" {
                            if let Some(m) = &mounted {
                                expr =
                                    Expr::Binary("&&".to_owned(), Box::new(m.clone()), Box::new(expr));
                            }
                        }
                        prop_branches
                            .get_mut(&name)
                            .unwrap()
                            .push((parent.clone(), mounted.clone(), expr));
                    } else if let Some(list) = cb_branches.get_mut(&name) {
                        let target = Self::unwrap_event_call(&expr);
                        let Expr::Model(tname) = target else {
                            return Err(format!(
                                "aace.store_ir/unknown callback target on {key}: {name}"
                            ));
                        };
                        let fn_idx = *self
                            .names
                            .get(&(parent.clone(), tname.clone()))
                            .ok_or_else(|| format!("aace.store_ir/unknown cb {parent}.{tname}"))?;
                        list.push((parent.clone(), mounted.clone(), fn_idx));
                    } else {
                        let target = Self::unwrap_event_call(&expr);
                        let event_key = name
                            .strip_prefix("on")
                            .map(|s| s.trim_start_matches('_'))
                            .unwrap_or("");
                        let Expr::Model(tname) = target else {
                            return Err(format!("aace.store_ir/unknown property on {key}: {name}"));
                        };
                        let Some(OutputSpec::Types(expected_types)) =
                            self.outputs.get(module).and_then(|o| o.get(event_key))
                        else {
                            return Err(format!("aace.store_ir/unknown property on {key}: {name}"));
                        };
                        let fn_idx = *self
                            .names
                            .get(&(parent.clone(), tname.clone()))
                            .ok_or_else(|| format!("aace.store_ir/unknown event {parent}.{tname}"))?;
                        let f = &self.functions[fn_idx];
                        if expected_types.len() != f.params.len()
                            || !expected_types
                                .iter()
                                .zip(f.params.iter())
                                .all(|(a, (_, b))| a == b || b == "Val")
                        {
                            return Err(format!("aace.store_ir/wrong event type {name}"));
                        }
                        event_branches
                            .get_mut(event_key)
                            .unwrap()
                            .push((parent.clone(), mounted.clone(), fn_idx));
                    }
                    r.accept(",");
                }
            }

            let ordered_props = self.props.get(module).cloned().unwrap_or_default();
            for (name, _) in ordered_props {
                if let Some(branches) = prop_branches.remove(&name) {
                    if !branches.is_empty() {
                        let fkey = self.name(module, &name);
                        let f = self.field_by_key(&fkey).unwrap().clone();
                        let dtypes = self.types_for(&f.default_module);
                        let mut dr = StoreReader::new(f.default_tokens);
                        let dexpr = parse_expression(&mut dr, &dtypes, 1)?;
                        self.set_input_field(
                            fkey,
                            InputSpec::Multi {
                                branches,
                                default_module: f.default_module,
                                default_expr: dexpr,
                            },
                        );
                    }
                }
            }
            for (event_key, branches) in event_branches {
                if !branches.is_empty() {
                    self.outputs
                        .entry(module.to_owned())
                        .or_default()
                        .insert(event_key, OutputSpec::Multi(branches));
                }
            }
            for (cname, branches) in cb_branches {
                if !branches.is_empty() {
                    let uniq: HashSet<usize> = branches.iter().map(|(_, _, fi)| *fi).collect();
                    let spec = if uniq.len() == 1 {
                        CallbackSpec::Fn(*uniq.iter().next().unwrap())
                    } else {
                        CallbackSpec::Multi(branches)
                    };
                    self.callbacks
                        .entry(module.to_owned())
                        .or_default()
                        .insert(cname, spec);
                } else if let Some(cmap) = self.callbacks.get_mut(module) {
                    cmap.remove(&cname);
                }
            }
        }
        Ok(())
    }

    fn set_input_field(&mut self, key: String, spec: InputSpec) {
        if let Some(slot) = self.input_fields.iter_mut().find(|(k, _)| k == &key) {
            slot.1 = spec;
        } else {
            self.input_fields.push((key, spec));
        }
    }

    fn uses_free_id(&self, owner_mod: &str, nd: &Expr) -> bool {
        match nd {
            Expr::Id(ident) => {
                !matches!(ident.as_str(), "store" | "true" | "false")
                    && !self.store_by_name.contains_key(ident)
                    && !self.field_idx.contains_key(&self.name(owner_mod, ident))
                    && !self.names.contains_key(&(owner_mod.to_owned(), ident.clone()))
            }
            Expr::Member(base, _) => self.uses_free_id(owner_mod, base),
            Expr::Choice(a, b, c) => {
                self.uses_free_id(owner_mod, a)
                    || self.uses_free_id(owner_mod, b)
                    || self.uses_free_id(owner_mod, c)
            }
            Expr::Unary(_, x) | Expr::Cast(_, x) => self.uses_free_id(owner_mod, x),
            Expr::Binary(_, a, b) | Expr::Index(a, b) => {
                self.uses_free_id(owner_mod, a) || self.uses_free_id(owner_mod, b)
            }
            Expr::List(xs) => xs.iter().any(|x| self.uses_free_id(owner_mod, x)),
            Expr::Object(fs) => fs.iter().any(|(_, v)| self.uses_free_id(owner_mod, v)),
            Expr::Call(f, args) => {
                self.uses_free_id(owner_mod, f)
                    || args.iter().any(|a| self.uses_free_id(owner_mod, a))
            }
            _ => false,
        }
    }

    fn wire_callbacks(&mut self) -> Result<(), String> {
        let widget_list: Vec<(String, String)> = self
            .widgets_order
            .iter()
            .filter_map(|k| self.widgets.get(k).map(|m| (k.clone(), m.clone())))
            .collect();

        for (key, module) in widget_list {
            let has_outputs = self.outputs.get(&module).is_some_and(|o| !o.is_empty());
            if self.props.contains_key(&module) || has_outputs {
                if !self.props.contains_key(&module) {
                    self.props_order.push(module.clone());
                    self.props.insert(module.clone(), Vec::new());
                }
                self.wire_props(&key, &module)?;
                continue;
            }
            let required = self
                .raw_callback_types
                .get(&module)
                .cloned()
                .unwrap_or_default();
            if required.is_empty() {
                continue;
            }
            let mut search_views: Vec<(String, Vec<Lexeme>)> = Vec::new();
            if let Some(etoks) = self.view_tokens(&self.entry, "") {
                search_views.push((self.entry.clone(), etoks.to_vec()));
            }
            for ((m, vname), toks) in &self.views {
                if vname.is_empty() && m != &self.entry && m != &module {
                    search_views.push((m.clone(), toks.clone()));
                }
            }
            let mut found_site: Option<(String, Vec<Lexeme>)> = None;
            for (owner_mod, toks) in search_views {
                let mut r = StoreReader::new(toks);
                while !r.peek().is_empty()
                    && !(r.peek() == key && matches!(r.peek_at(1), "(" | "{"))
                {
                    r.take(None)?;
                }
                if r.peek() == key {
                    r.take(Some(&key))?;
                    let open = r.peek().to_owned();
                    found_site = Some((owner_mod, r.block(&open)?));
                    break;
                }
            }
            let Some((owner_mod, ptoks)) = found_site else {
                self.callbacks.insert(module.clone(), HashMap::new());
                self.widgets.remove(&key);
                self.widgets_order.retain(|k| k != &key);
                continue;
            };
            let mut props = StoreReader::new(ptoks);
            let mut resolved: HashMap<String, Option<CallbackSpec>> = HashMap::new();
            let otypes = self.types_for(&owner_mod);
            while !props.peek().is_empty() {
                let name = props.name()?;
                props.take(Some(":"))?;
                if name == "key" {
                    parse_expression(&mut props, &otypes, 1)?;
                    props.accept(",");
                    continue;
                }
                if !required.contains_key(&name) || resolved.contains_key(&name) {
                    return Err(format!("aace.store_ir/unexpected property {key}.{name}"));
                }
                let req_ty = &required[&name];
                if req_ty == "msg" {
                    props.take(Some("."))?;
                    let callback = props.name()?;
                    if !self.names.contains_key(&(owner_mod.clone(), callback.clone())) {
                        return Err(format!("aace.store_ir/unknown parent callback {callback}"));
                    }
                    let spec = if owner_mod == self.entry {
                        CallbackSpec::EntryLocal(callback)
                    } else {
                        CallbackSpec::ModLocal(owner_mod.clone(), callback)
                    };
                    resolved.insert(name, Some(spec));
                } else {
                    let default_src = match req_ty.as_str() {
                        "str" => Some("\"\""),
                        "bool" => Some("false"),
                        "int" => Some("0"),
                        "List" => Some("[]"),
                        s if s.starts_with("[]") => Some("[]"),
                        _ => None,
                    }
                    .ok_or_else(|| format!("aace.store_ir/unsupported property type {req_ty}"))?;
                    self.add_field(&module, &name, req_ty, lex_store(default_src.as_bytes())?)?;
                    let pexpr = parse_expression(&mut props, &otypes, 1)?;
                    if !self.uses_free_id(&owner_mod, &pexpr) {
                        let fk = self.name(&module, &name);
                        self.set_input_field(fk, InputSpec::Single(owner_mod.clone(), pexpr));
                    }
                    resolved.insert(name, None);
                }
                props.accept(",");
            }
            if required.len() != resolved.len() {
                return Err(format!("aace.store_ir/incorrect callback list for {key}"));
            }
            let final_cbs: HashMap<String, CallbackSpec> = resolved
                .into_iter()
                .filter_map(|(k, v)| v.map(|spec| (k, spec)))
                .collect();
            self.callbacks.insert(module, final_cbs);
        }

        // Top-down ordering of input_fields
        if !self.input_fields.is_empty() {
            let mut owner_of: HashMap<String, String> = HashMap::new();
            for (field, _) in &self.input_fields {
                if let Some(f) = self.field_by_key(field) {
                    owner_of.insert(field.clone(), f.default_module.clone());
                }
            }
            let mut ordered = Vec::with_capacity(self.input_fields.len());
            let mut placed: HashSet<String> = HashSet::new();
            placed.insert(self.entry.clone());
            let mut remaining = std::mem::take(&mut self.input_fields);
            while !remaining.is_empty() {
                let mut progressed = false;
                let mut next_rem = Vec::new();
                for (field, spec) in remaining {
                    let ready = match &spec {
                        InputSpec::Single(p, _) => placed.contains(p),
                        InputSpec::Multi { branches, .. } => {
                            branches.iter().all(|(p, _, _)| placed.contains(p))
                        }
                    };
                    if ready {
                        if let Some(o) = owner_of.get(&field) {
                            placed.insert(o.clone());
                        }
                        ordered.push((field, spec));
                        progressed = true;
                    } else {
                        next_rem.push((field, spec));
                    }
                }
                if !progressed {
                    ordered.extend(next_rem);
                    break;
                }
                remaining = next_rem;
            }
            self.input_fields = ordered;
        }
        Ok(())
    }

    fn bind_inputs(&mut self) -> Result<(), String> {
        let views_snap: Vec<(String, Vec<Lexeme>)> = self
            .views
            .iter()
            .map(|((m, _), toks)| (m.clone(), toks.clone()))
            .collect();
        for (module, tokens) in views_snap {
            if tokens.len() < 2 {
                continue;
            }
            let types = self.types_for(&module);
            for i in 0..tokens.len() - 1 {
                if !matches!(tokens[i].text.as_str(), "input" | "textarea")
                    || tokens[i + 1].text != "{"
                {
                    continue;
                }
                let mut br = StoreReader::new(tokens[i + 1..].to_vec());
                let props = br.block("{")?;
                if props.len() < 2 {
                    continue;
                }
                let mut val_idx = None;
                let mut oninput_idx = None;
                for j in 0..props.len().saturating_sub(2) {
                    if props[j + 1].text == ":" {
                        if props[j].text == "value" {
                            val_idx = Some(j + 2);
                        } else if props[j].text == "oninput" {
                            oninput_idx = Some(j + 2);
                        }
                    }
                }
                let (Some(vi), Some(oi)) = (val_idx, oninput_idx) else {
                    continue;
                };
                let mut vr = StoreReader::new(props[vi..].to_vec());
                let value = parse_expression(&mut vr, &types, 1)?;
                let Expr::Model(field) = value else {
                    continue;
                };
                let mut ar = StoreReader::new(props[oi..].to_vec());
                let body = if ar.accept("(") {
                    ar.take(Some(")"))?;
                    ar.take(Some("=>"))?;
                    ar.block("{")?
                } else if ar.accept(".") {
                    let name = ar.name()?;
                    let Some(&fi) = self.names.get(&(module.clone(), name.clone())) else {
                        continue;
                    };
                    if !self.functions[fi].params.is_empty() {
                        continue;
                    }
                    lex_store(format!(".{name}()").as_bytes())?
                } else {
                    continue;
                };
                let fk = self.name(&module, &field);
                let fty = self
                    .field_by_key(&fk)
                    .map(|f| f.ty.as_str())
                    .unwrap_or("");
                if fty != "str" {
                    return Err("aace.store_ir/input field must be str".to_owned());
                }
                let fi = self.add_fn(
                    &module,
                    &format!("Input_{field}"),
                    vec![("text_value".to_owned(), "str".to_owned())],
                    None,
                    body,
                    true,
                )?;
                let fname = self.functions[fi].name.clone();
                self.add_message(fname.clone(), vec!["str".to_owned()]);
                self.inline_inputs.insert((module.clone(), field), fname);
            }
        }
        Ok(())
    }

    pub fn imported_stores(&self, module: &str) -> Vec<String> {
        let base = self.base_module(module);
        let mut found = Vec::new();
        if let Some(imps) = self
            .package
            .get("modules")
            .and_then(|m| m.get(base))
            .and_then(|m| m.get("imports"))
            .and_then(|v| v.as_object())
        {
            for m in imps.keys() {
                if self.is_store_module(m) && !found.contains(m) {
                    found.push(m.clone());
                }
            }
            if imps.contains_key("store") && !self.store.is_empty() && !found.contains(&self.store) {
                found.push(self.store.clone());
            }
        }
        if found.is_empty() {
            self.stores.iter().map(|(m, _)| m.clone()).collect()
        } else {
            found
        }
    }

    pub fn resolve_store_field(&self, module: &str, field_name: &str) -> Result<String, String> {
        let mut cands = Vec::new();
        for m in self.imported_stores(module) {
            let full = self.name(&m, field_name);
            if self.field_idx.contains_key(&full) {
                cands.push(full);
            }
        }
        if cands.len() != 1 {
            return Err(format!(
                "aace.store_ir/ambiguous or unknown store field {module}.{field_name}: {cands:?}"
            ));
        }
        Ok(cands.pop().unwrap())
    }

    pub fn resolve_store_call(
        &self,
        module: &str,
        owner_name: &str,
        key: &str,
    ) -> Result<String, String> {
        if let Some(m) = self.store_by_name.get(owner_name) {
            return Ok(m.clone());
        }
        let mut cands: Vec<String> = self
            .imported_stores(module)
            .into_iter()
            .filter(|m| self.names.contains_key(&(m.clone(), key.to_owned())))
            .collect();
        if cands.is_empty() {
            cands = self
                .stores
                .iter()
                .map(|(m, _)| m.clone())
                .filter(|m| self.names.contains_key(&(m.clone(), key.to_owned())))
                .collect();
        }
        if cands.len() != 1 {
            return Err(format!(
                "aace.store_ir/ambiguous or unknown store handler {module}.{owner_name}.{key}: {cands:?}"
            ));
        }
        Ok(cands.pop().unwrap())
    }

    fn parse_component(
        &mut self,
        module: &str,
        body: Vec<Lexeme>,
        is_store: bool,
    ) -> Result<(), String> {
        let mut r = StoreReader::new(body);
        let mut blocks: HashMap<String, Vec<Lexeme>> = HashMap::new();
        let mut uses: Vec<Vec<Lexeme>> = Vec::new();
        while !r.peek().is_empty() {
            let key = r.name()?;
            if key == "view" {
                let vname = if r.peek() == "{" {
                    String::new()
                } else {
                    r.name()?
                };
                let blk = r.block("{")?;
                self.set_view(module.to_owned(), vname, blk);
            } else if key == "use" {
                uses.push(r.block("{")?);
            } else {
                let valid = matches!(
                    key.as_str(),
                    "model"
                        | "on"
                        | "msg"
                        | "design"
                        | "bind"
                        | "computed"
                        | "timer"
                        | "routes"
                        | "style"
                        | "watch"
                        | "actions"
                );
                if !valid || blocks.contains_key(&key) {
                    return Err(format!(
                        "aace.store_ir/unsupported or duplicate component member {key}"
                    ));
                }
                if key == "msg" && r.peek() != "{" {
                    let _ = r.name()?;
                }
                blocks.insert(key, r.block("{")?);
            }
        }

        if let Some(ablock) = blocks.remove("actions") {
            let mtypes = self.types_for(module);
            let mut ar = StoreReader::new(ablock);
            while !ar.peek().is_empty() {
                let ak = ar.name()?;
                if ak == "action" {
                    let mut pr = StoreReader::new(ar.block("(")?);
                    let mut spec = HashMap::new();
                    while !pr.peek().is_empty() {
                        let pk = pr.name()?;
                        pr.take(Some(":"))?;
                        spec.insert(pk, parse_expression(&mut pr, &mtypes, 1)?);
                        pr.accept(",");
                    }
                    if let Some(Expr::Lit(Value::String(aid))) = spec.get("id") {
                        if !aid.is_empty() {
                            self.actions.insert(aid.clone(), (module.to_owned(), spec));
                        }
                    }
                } else if ak == "toolbar" {
                    let mut tr = StoreReader::new(ar.block("{")?);
                    while !tr.peek().is_empty() {
                        let tk = tr.name()?;
                        if tk == "sep" {
                            self.toolbar_items.push(("sep".to_owned(), None));
                        } else if tk == "item" {
                            let mut ir = StoreReader::new(tr.block("(")?);
                            let mut spec = HashMap::new();
                            while !ir.peek().is_empty() {
                                let ik = ir.name()?;
                                ir.take(Some(":"))?;
                                spec.insert(ik, parse_expression(&mut ir, &mtypes, 1)?);
                                ir.accept(",");
                            }
                            if let Some(Expr::Lit(Value::String(act))) = spec.get("action") {
                                self.toolbar_items
                                    .push(("action".to_owned(), Some(act.clone())));
                            }
                        }
                    }
                } else {
                    if ar.peek() == "(" {
                        ar.block("(")?;
                    }
                    if ar.peek() == "{" {
                        ar.block("{")?;
                    }
                }
            }
        }

        let base_mod_path = self.package["modules"][self.base_module(module)]["path"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        for use_block in uses {
            let mut s = StoreReader::new(use_block);
            s.take(Some("package"))?;
            s.take(Some(":"))?;
            let alias = s.name()?;
            s.take(Some("from"))?;
            let raw_rel = decode_store_string(&s.take(None)?)?;
            let parent_dir = Path::new(&base_mod_path).parent().unwrap_or(Path::new("."));
            let joined = parent_dir.join(&raw_rel);
            let resolved = std::fs::canonicalize(&joined).unwrap_or(joined);
            if let Some(dep) = self.package.get("dependencies").and_then(|d| d.get(&alias)) {
                let dep_root = dep["root"].as_str().unwrap_or("");
                let dep_canon = std::fs::canonicalize(dep_root).unwrap_or_else(|_| dep_root.into());
                if resolved != dep_canon {
                    return Err(format!(
                        "aace.store_ir/component dependency path mismatch {alias}"
                    ));
                }
            } else if !resolved.join("package.at").is_file() {
                return Err(format!("aace.store_ir/unknown component dependency {alias}"));
            }
        }

        if let Some(tblock) = blocks.remove("timer") {
            let mtypes = self.types_for(module);
            let mut t = StoreReader::new(tblock);
            while !t.peek().is_empty() {
                let key = t.name()?;
                let mut args = StoreReader::new(t.block("(")?);
                args.take(Some("every_ms"))?;
                args.take(Some(":"))?;
                let ms_s = args.take(None)?;
                let ms: u64 = ms_s
                    .parse()
                    .map_err(|_| "aace.store_ir/invalid timer duration".to_owned())?;
                if ms == 0 || ms > (i32::MAX as u64) {
                    return Err("aace.store_ir/invalid timer duration".to_owned());
                }
                let mut cond = None;
                if args.accept(",") && args.accept("when") {
                    args.take(Some(":"))?;
                    cond = Some(parse_expression(&mut args, &mtypes, 1)?);
                }
                if !args.peek().is_empty() {
                    return Err(format!(
                        "aace.store_ir/unexpected timer options in {module}.{key}"
                    ));
                }
                let kpair = (module.to_owned(), key);
                if let Some(slot) = self.timers.iter_mut().find(|(k, _)| k == &kpair) {
                    slot.1 = TimerSpec {
                        period_ms: ms as u32,
                        cond,
                    };
                } else {
                    self.timers.push((
                        kpair,
                        TimerSpec {
                            period_ms: ms as u32,
                            cond,
                        },
                    ));
                }
                t.accept(",");
            }
        }

        if let Some(dblock) = blocks.remove("design") {
            self.design.insert(module.to_owned(), dblock);
        }

        if let Some(bblock) = blocks.remove("bind") {
            let mut s = StoreReader::new(bblock);
            while !s.peek().is_empty() {
                let binding = decode_store_string(&s.take(None)?)?;
                s.take(Some("->"))?;
                s.take(Some("."))?;
                let handler = s.name()?;
                if let Some(svc) = binding.strip_prefix("service:") {
                    if let Some(slot) = self.services.iter_mut().find(|(k, _)| k == svc) {
                        slot.1 = handler;
                    } else {
                        self.services.push((svc.to_owned(), handler));
                    }
                } else if matches!(
                    binding.as_str(),
                    "file:list" | "file:root" | "file:mutate" | "file:open"
                ) {
                    self.file_bindings
                        .insert(binding, (module.to_owned(), handler));
                } else if let Some(rest) = binding.strip_prefix("storage:") {
                    let parts: Vec<&str> = rest.splitn(2, ':').collect();
                    if parts.len() != 2 {
                        return Err(format!("aace.store_ir/invalid storage binding {binding}"));
                    }
                    self.storage_bindings.push((
                        parts[0].to_owned(),
                        parts[1].to_owned(),
                        module.to_owned(),
                        handler,
                    ));
                } else if binding == "widget:context" {
                    self.widget_context_bindings
                        .push((module.to_owned(), handler));
                } else if binding.starts_with("widget:") {
                    // ignore
                } else {
                    self.key_bindings
                        .push((binding, module.to_owned(), handler));
                }
                s.accept(",");
            }
        }

        if let Some(mblock) = blocks.remove("model") {
            let mut s = StoreReader::new(mblock);
            while !s.peek().is_empty() {
                s.accept("var");
                let name = s.name()?;
                let ty = if s.peek() == "=" {
                    let nxt = s.peek_at(1);
                    let inferred = if nxt == "[" {
                        Some("List")
                    } else if nxt == "{" {
                        Some("Object")
                    } else if matches!(nxt, "null" | "None" | "nil") {
                        Some("?Object")
                    } else if matches!(nxt, "true" | "false") {
                        Some("bool")
                    } else if nxt.starts_with('"') {
                        Some("str")
                    } else if is_float_lit(nxt) {
                        Some("float")
                    } else if is_decimal(nxt) {
                        Some("int")
                    } else {
                        None
                    };
                    inferred
                        .ok_or_else(|| format!("aace.store_ir/missing type for {name}"))?
                        .to_owned()
                } else {
                    s.typename()?
                };
                s.take(Some("="))?;
                let val_toks = s.line()?;
                self.add_field(module, &name, &ty, val_toks)?;
            }
        }

        if let Some(cblock) = blocks.remove("computed") {
            let mut s = StoreReader::new(cblock);
            while !s.peek().is_empty() {
                let name = s.name()?;
                s.take(Some("=>"))?;
                let mut expr_tokens = s.line()?;
                while !s.peek().is_empty()
                    && (expr_tokens.last().is_some_and(|t| {
                        matches!(
                            t.text.as_str(),
                            "&&" | "||"
                                | "+"
                                | "-"
                                | "*"
                                | "/"
                                | "%"
                                | "=="
                                | "!="
                                | "<"
                                | ">"
                                | "<="
                                | ">="
                                | "??"
                        )
                    }) || s.peek() == "else")
                {
                    expr_tokens.extend(s.line()?);
                }
                self.computed
                    .insert((module.to_owned(), name), expr_tokens);
            }
        }

        self.outputs.entry(module.to_owned()).or_default();
        let mut declared: HashMap<String, Vec<String>> = HashMap::new();
        let mut declared_order: Vec<String> = Vec::new();
        let has_msg = blocks.contains_key("msg");
        if let Some(msgblock) = blocks.remove("msg") {
            let mut s = StoreReader::new(msgblock);
            while !s.peek().is_empty() {
                let emitted = s.peek().starts_with('"');
                let name = if emitted {
                    decode_store_string(&s.take(None)?)?
                } else {
                    s.name()?
                };
                let mut types = Vec::new();
                if s.accept("(") {
                    while !s.accept(")") {
                        types.push(s.typename()?);
                        s.accept(",");
                    }
                }
                if declared.contains_key(&name) {
                    return Err(format!("aace.store_ir/duplicate message {name}"));
                }
                if emitted {
                    self.outputs
                        .entry(module.to_owned())
                        .or_default()
                        .insert(name, OutputSpec::Types(types));
                } else {
                    declared_order.push(name.clone());
                    declared.insert(name, types);
                }
                s.accept(",");
            }
        }

        if let Some(onblock) = blocks.remove("on") {
            let mut s = StoreReader::new(onblock);
            while !s.peek().is_empty() {
                s.take(Some("."))?;
                let name = s.name()?;
                let mut expected = if has_msg { declared.remove(&name) } else { None };
                let mut args = Vec::new();
                if s.accept("(") {
                    while !s.accept(")") {
                        let arg = s.name()?;
                        let ty = if let Some(ref exp) = expected {
                            if args.len() >= exp.len() {
                                return Err(format!("aace.store_ir/too many params for {name}"));
                            }
                            let t = exp[args.len()].clone();
                            if !matches!(s.peek(), "," | ")") {
                                let got_ty = s.typename()?;
                                if t != got_ty {
                                    return Err(format!(
                                        "aace.store_ir/mismatched argument for {name}"
                                    ));
                                }
                            }
                            t
                        } else {
                            s.accept(":");
                            if matches!(s.peek(), "," | ")") {
                                "Val".to_owned()
                            } else {
                                s.typename()?
                            }
                        };
                        args.push((arg, ty));
                        s.accept(",");
                    }
                }
                let final_expected = if let Some(exp) = expected.take() {
                    if args.is_empty() && !exp.is_empty() {
                        Vec::new()
                    } else {
                        if args.len() != exp.len() {
                            return Err(format!("aace.store_ir/missing argument for {name}"));
                        }
                        exp
                    }
                } else {
                    args.iter().map(|(_, ty)| ty.clone()).collect()
                };
                s.take(Some("->"))?;
                let body_blk = s.block("{")?;
                if let Some(&existing_idx) = self.names.get(&(module.to_owned(), name.clone())) {
                    if self.functions[existing_idx].handler {
                        self.functions[existing_idx].tokens = body_blk;
                        continue;
                    }
                }
                let fi = self.add_fn(module, &name, args, None, body_blk, true)?;
                if !is_store && !self.is_store_module(module) {
                    let fname = self.functions[fi].name.clone();
                    self.add_message(fname, final_expected);
                }
            }
        }

        if has_msg && !declared.is_empty() && !is_store && !self.is_store_module(module) {
            let cbs = self.callbacks.get(module).cloned().unwrap_or_default();
            for mname in declared_order {
                let Some(mtypes) = declared.get(&mname).cloned() else {
                    continue;
                };
                let cb_name = to_snake_on(&mname);
                if matches!(cbs.get(&cb_name), Some(CallbackSpec::UnboundMsg)) {
                    let fparams: Vec<(String, String)> = mtypes
                        .iter()
                        .enumerate()
                        .map(|(i, ty)| (format!("_a{i}"), ty.clone()))
                        .collect();
                    let arg_list: String = (0..mtypes.len())
                        .map(|i| format!("_a{i}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let fbody = lex_store(format!("{cb_name}({arg_list})").as_bytes())?;
                    let fi = self.add_fn(module, &mname, fparams, None, fbody, true)?;
                    self.functions[fi].auto_fwd = true;
                    let fname = self.functions[fi].name.clone();
                    self.add_message(fname, mtypes);
                    declared.remove(&mname);
                }
            }
        }

        if let Some(wblock) = blocks.remove("watch") {
            let mut w = StoreReader::new(wblock);
            let mut entries = Vec::new();
            while !w.peek().is_empty() {
                let mut watched = Vec::new();
                loop {
                    w.take(Some("."))?;
                    watched.push(w.name()?);
                    if !w.accept(",") {
                        break;
                    }
                }
                w.take(Some("->"))?;
                let blk = w.block("{")?;
                let fi = self.add_fn(
                    module,
                    &format!("__watch_{}", entries.len()),
                    Vec::new(),
                    None,
                    blk,
                    false,
                )?;
                entries.push((watched, fi));
                w.accept(",");
            }
            if !self.watches.contains_key(module) {
                self.watches_order.push(module.to_owned());
            }
            self.watches.insert(module.to_owned(), entries);
        }

        if !declared.is_empty() {
            self.unhandled.insert(module.to_owned(), declared);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Compile-time local REST service binder (`aace_store_service.py`)
// ---------------------------------------------------------------------------

enum UrlPiece {
    Lit(String),
    Dynamic(Expr),
}

fn collect_url_pieces(node: &Expr, out: &mut Vec<UrlPiece>) -> Result<(), String> {
    match node {
        Expr::Binary(op, l, r) if op == "+" => {
            collect_url_pieces(l, out)?;
            collect_url_pieces(r, out)?;
        }
        Expr::Lit(Value::String(s)) => {
            if s.contains('\0') {
                return Err("aace.store_svc/invalid path literal".to_owned());
            }
            out.push(UrlPiece::Lit(s.clone()));
        }
        Expr::Call(callee, args) if args.is_empty() => {
            if let Expr::Member(inner, m) = callee.as_ref() {
                if matches!(m.as_str(), "to_string" | "to_str" | "str") {
                    out.push(UrlPiece::Dynamic((**inner).clone()));
                    return Ok(());
                }
            }
            return Err(format!("aace.store_svc/unsupported local URL component {node:?}"));
        }
        Expr::Id(_) | Expr::Model(_) | Expr::Member(_, _) => {
            out.push(UrlPiece::Dynamic(node.clone()));
        }
        _ => {
            return Err(format!("aace.store_svc/unsupported local URL component {node:?}"));
        }
    }
    Ok(())
}

fn resolve_local_http_call(
    method: &str,
    args: &[Expr],
    endpoints: &[Value],
    names: &HashMap<(String, String), usize>,
    functions: &[StoreFunction],
) -> Result<(usize, Vec<Expr>), String> {
    let verb = match method {
        "get" | "get_json" => "GET",
        "post" | "post_json" => "POST",
        "put" | "put_json" => "PUT",
        "delete" => "DELETE",
        _ => return Err(format!("aace.store_svc/unsupported HTTP method {method}")),
    };
    let expected_argc = if matches!(verb, "POST" | "PUT") { 2 } else { 1 };
    if args.len() != expected_argc {
        return Err(format!(
            "aace.store_svc/unsupported local HTTP method or arguments {method}"
        ));
    }
    let mut pieces_raw = Vec::new();
    collect_url_pieces(&args[0], &mut pieces_raw)?;
    let mut dynamic: HashMap<String, Expr> = HashMap::new();
    let mut joined = String::new();
    for piece in pieces_raw {
        match piece {
            UrlPiece::Lit(s) => joined.push_str(&s),
            UrlPiece::Dynamic(e) => {
                let marker = format!("\0{}", dynamic.len());
                dynamic.insert(marker.clone(), e);
                joined.push_str(&marker);
            }
        }
    }
    let (path, query) = match joined.split_once('?') {
        Some((p, q)) => (p, q),
        None => (joined.as_str(), ""),
    };
    if !path.starts_with('/') || path.starts_with("//") {
        return Err("aace.store_svc/expected a package-local API path".to_owned());
    }
    let segments: Vec<&str> = path.split('/').collect();
    let mut found: Vec<(String, HashMap<String, Expr>)> = Vec::new();
    for ep in endpoints {
        let ep_method = ep["method"].as_str().unwrap_or("");
        let ep_path = ep["path"].as_str().unwrap_or("");
        let ep_fn = ep["function"].as_str().unwrap_or("");
        let parts: Vec<&str> = ep_path.split('/').collect();
        if ep_method != verb || parts.len() != segments.len() {
            continue;
        }
        let mut provided: HashMap<String, Expr> = HashMap::new();
        let mut matched = true;
        for (part, seg) in parts.iter().zip(segments.iter()) {
            if let Some(pname) = part.strip_prefix(':') {
                if let Some(expr) = dynamic.get(*seg) {
                    if !provided.contains_key(pname) {
                        provided.insert(pname.to_owned(), expr.clone());
                        continue;
                    }
                }
                matched = false;
                break;
            } else if part != seg {
                matched = false;
                break;
            }
        }
        if matched {
            found.push((ep_fn.to_owned(), provided));
        }
    }
    if found.len() != 1 {
        return Err(format!(
            "aace.store_svc/unknown or ambiguous {verb} endpoint {path:?}"
        ));
    }
    let (name, mut supplied) = found.pop().unwrap();
    let Some(&fn_idx) = names.get(&("back.api".to_owned(), name.clone())) else {
        return Err(format!("aace.store_svc/no synchronous handler for {verb} {path}"));
    };
    let fn_def = &functions[fn_idx];
    let re_key = Regex::new(r"^[A-Za-z_]\w*$").unwrap();
    if !query.is_empty() {
        for item in query.split('&') {
            let (k, marker) = item.split_once('=').unwrap_or((item, ""));
            if !re_key.is_match(k) || !dynamic.contains_key(marker) || supplied.contains_key(k) {
                return Err(format!("aace.store_svc/invalid local query {k:?}"));
            }
            supplied.insert(k.to_owned(), dynamic[marker].clone());
        }
    }
    for (k, ty) in &fn_def.params {
        if supplied.contains_key(k) && !matches!(ty.as_str(), "int" | "str" | "Str") {
            return Err(format!("aace.store_svc/non-scalar dynamic URL field {k}"));
        }
    }
    if args.len() == 2 {
        let payload = &args[1];
        let mut handled_obj = false;
        if let Expr::Call(callee, cargs) = payload {
            if let Expr::Member(owner, mname) = callee.as_ref() {
                if matches!(owner.as_ref(), Expr::Id(id) if id == "json")
                    && matches!(mname.as_str(), "from_value" | "stringify")
                    && cargs.len() == 1
                {
                    if let Expr::Object(fields) = &cargs[0] {
                        for (k, v) in fields {
                            if supplied.contains_key(k) {
                                return Err(format!("aace.store_svc/duplicate local parameter {k}"));
                            }
                            supplied.insert(k.clone(), v.clone());
                        }
                        handled_obj = true;
                    }
                }
            }
        }
        if !handled_obj {
            match payload {
                Expr::Object(fields) => {
                    for (k, v) in fields {
                        if supplied.contains_key(k) {
                            return Err(format!("aace.store_svc/duplicate local parameter {k}"));
                        }
                        supplied.insert(k.clone(), v.clone());
                    }
                }
                Expr::Lit(_) => {
                    return Err("aace.store_svc/expected json.from_value with a record payload".to_owned());
                }
                _ => {
                    let missing: Vec<String> = fn_def
                        .params
                        .iter()
                        .filter(|(n, _)| !supplied.contains_key(n))
                        .map(|(n, _)| n.clone())
                        .collect();
                    if missing.is_empty() {
                        return Err(
                            "aace.store_svc/expected json.from_value with a record payload"
                                .to_owned(),
                        );
                    }
                    for n in missing {
                        supplied.insert(
                            n.clone(),
                            Expr::JsonField(Box::new(payload.clone()), n),
                        );
                    }
                }
            }
        }
    }
    let param_names: HashSet<&str> = fn_def.params.iter().map(|(n, _)| n.as_str()).collect();
    let sup_names: HashSet<&str> = supplied.keys().map(|s| s.as_str()).collect();
    if param_names != sup_names {
        return Err(format!("aace.store_svc/wrong local API parameters for {name}"));
    }
    let ordered: Vec<Expr> = fn_def
        .params
        .iter()
        .map(|(n, _)| supplied.remove(n).unwrap())
        .collect();
    Ok((fn_idx, ordered))
}

// ---------------------------------------------------------------------------
// Store IR Lowerer (`aace_store_ir.py::Lower`)
// ---------------------------------------------------------------------------

struct StoreLowerer<'a> {
    p: &'a mut StoreProgram,
    fn_idx: usize,
    module: String,
    locals: HashMap<String, String>,
    local_types: HashMap<String, String>,
    next: usize,
    try_depth: usize,
    loop_try_depths: Vec<usize>,
    lines: Vec<String>,
}

impl<'a> StoreLowerer<'a> {
    fn new(p: &'a mut StoreProgram, fn_idx: usize) -> Self {
        let f = &p.functions[fn_idx];
        let module = f.module.clone();
        let locals: HashMap<String, String> = f
            .params
            .iter()
            .enumerate()
            .map(|(i, (k, _))| (k.clone(), format!("x{i}")))
            .collect();
        let local_types: HashMap<String, String> = f.params.iter().cloned().collect();
        Self {
            p,
            fn_idx,
            module,
            locals,
            local_types,
            next: 0,
            try_depth: 0,
            loop_try_depths: Vec::new(),
            lines: Vec::new(),
        }
    }

    fn line(&mut self, s: impl Into<String>) {
        self.lines.push(s.into());
    }

    fn temp(&mut self, value: &str) -> String {
        self.next += 1;
        let name = format!("v{}", self.next);
        self.line(format!("var {name} int = {value}"));
        name
    }

    fn slot(&self, name: &str) -> Result<String, String> {
        self.p
            .field_by_key(name)
            .map(|f| f.slot.clone())
            .ok_or_else(|| format!("aace.store_ir/unknown field slot {name}"))
    }

    fn field_slot(&self, node: &Expr) -> Result<Option<String>, String> {
        if let Expr::Member(owner, fname) = node {
            if matches!(owner.as_ref(), Expr::Model(s) | Expr::Id(s) if s == "store") {
                let resolved = self.p.resolve_store_field(&self.module, fname)?;
                return Ok(Some(self.slot(&resolved)?));
            }
            if let Expr::Id(sname) = owner.as_ref() {
                if let Some(smod) = self.p.store_by_name.get(sname) {
                    let fk = self.p.name(smod, fname);
                    return Ok(Some(self.slot(&fk)?));
                }
            }
        }
        match node {
            Expr::Model(fname) => {
                let fk = self.p.name(&self.module, fname);
                Ok(Some(self.slot(&fk)?))
            }
            Expr::Id(fname) if !self.locals.contains_key(fname) => {
                let fk = self.p.name(&self.module, fname);
                if self.p.field_idx.contains_key(&fk) {
                    Ok(Some(self.slot(&fk)?))
                } else {
                    Ok(None)
                }
            }
            _ => Ok(None),
        }
    }

    fn const_json(node: &Expr) -> Option<Value> {
        match node {
            Expr::Lit(v) => Some(v.clone()),
            Expr::Unary(op, inner) if op == "-" => match inner.as_ref() {
                Expr::Lit(Value::Number(n)) => {
                    if let Some(i) = n.as_i64() {
                        Some(Value::from(-i))
                    } else {
                        n.as_f64().map(|f| Value::from(-f))
                    }
                }
                _ => None,
            },
            Expr::List(xs) => {
                let mut out = Vec::with_capacity(xs.len());
                for x in xs {
                    out.push(Self::const_json(x)?);
                }
                Some(Value::Array(out))
            }
            Expr::Object(fs) => {
                let mut map = serde_json::Map::new();
                for (k, v) in fs {
                    map.insert(k.clone(), Self::const_json(v)?);
                }
                Some(Value::Object(map))
            }
            _ => None,
        }
    }

    fn emit(&mut self) -> Result<String, String> {
        let f_symbol = self.p.functions[self.fn_idx].symbol.clone();
        let f_params = self.p.functions[self.fn_idx].params.clone();
        let f_name = self.p.functions[self.fn_idx].name.clone();
        let f_local_name = self.p.functions[self.fn_idx].local_name.clone();
        let f_handler = self.p.functions[self.fn_idx].handler;
        let f_auto_fwd = self.p.functions[self.fn_idx].auto_fwd;
        let f_tokens = self.p.functions[self.fn_idx].tokens.clone();

        let args_decl: String = (0..f_params.len())
            .map(|i| format!("x{i} int"))
            .collect::<Vec<_>>()
            .join(", ");
        self.line(format!("fn {f_symbol}({args_decl}) int {{"));
        self.line("if ahost(51, 0, 0, 0) != 0 { return 0 }");

        if Some(self.fn_idx) == self.p.initial_inputs {
            let specs = self.p.input_fields.clone();
            for (key, spec) in specs {
                let is_float = self
                    .p
                    .field_by_key(&key)
                    .is_some_and(|f| f.ty == "float");
                let sl = self.slot(&key)?;
                match spec {
                    InputSpec::Multi {
                        branches,
                        default_module,
                        default_expr,
                    } => {
                        let mut closes = 0usize;
                        for (idx, (parent, mounted, expr)) in branches.into_iter().enumerate() {
                            self.module = parent;
                            if idx > 0 {
                                self.line("else {");
                                closes += 1;
                            }
                            let cond = if let Some(m) = mounted {
                                let mv = self.value(&m)?;
                                api_call(10, &[&mv])
                            } else {
                                "1".to_owned()
                            };
                            self.line(format!("if {cond} != 0 {{"));
                            let mut val = self.value(&expr)?;
                            if is_float {
                                val = api_call(63, &[&val]);
                            }
                            self.line(api_call(3, &[&sl, &val]));
                            self.line("}");
                        }
                        self.line("else {");
                        self.module = default_module;
                        let mut val = self.value(&default_expr)?;
                        if is_float {
                            val = api_call(63, &[&val]);
                        }
                        self.line(api_call(3, &[&sl, &val]));
                        self.line("}");
                        for _ in 0..closes {
                            self.line("}");
                        }
                    }
                    InputSpec::Single(parent, expr) => {
                        self.module = parent;
                        let mut val = self.value(&expr)?;
                        if is_float {
                            val = api_call(63, &[&val]);
                        }
                        self.line(api_call(3, &[&sl, &val]));
                    }
                }
            }
        } else if Some(self.fn_idx) == self.p.initial_tick {
            let entry = self.p.entry.clone();
            let timers = self.p.timers.clone();
            let timer_keys: HashSet<(String, String)> =
                timers.iter().map(|(k, _)| k.clone()).collect();
            let extra_ticks: Vec<String> = self
                .p
                .functions
                .iter()
                .filter(|f| {
                    f.handler
                        && f.local_name == "Tick"
                        && !timer_keys.contains(&(f.module.clone(), f.local_name.clone()))
                })
                .map(|f| f.symbol.clone())
                .collect();

            for ((m, msg), spec) in timers.iter().filter(|((m, _), _)| m == &entry) {
                let sym = self.p.functions[self.p.names[&(m.clone(), msg.clone())]]
                    .symbol
                    .clone();
                if let Some(cond) = &spec.cond {
                    self.module = m.clone();
                    let cv = self.value(cond)?;
                    self.line(format!("if {} != 0 {{", api_call(10, &[&cv])));
                    self.line(format!("{sym}()"));
                    self.line("}");
                } else {
                    self.line(format!("{sym}()"));
                }
            }
            if let Some(in_idx) = self.p.initial_inputs {
                let sym = self.p.functions[in_idx].symbol.clone();
                self.line(format!("{sym}()"));
            }
            for ((m, msg), spec) in timers.iter().filter(|((m, _), _)| m != &entry) {
                let sym = self.p.functions[self.p.names[&(m.clone(), msg.clone())]]
                    .symbol
                    .clone();
                if let Some(cond) = &spec.cond {
                    self.module = m.clone();
                    let cv = self.value(cond)?;
                    self.line(format!("if {} != 0 {{", api_call(10, &[&cv])));
                    self.line(format!("{sym}()"));
                    self.line("}");
                } else {
                    self.line(format!("{sym}()"));
                }
            }
            for sym in extra_ticks {
                self.line(format!("{sym}()"));
            }
        } else if Some(self.fn_idx) == self.p.initial_model
            || Some(self.fn_idx) == self.p.initial_database
        {
            let db = Some(self.fn_idx) == self.p.initial_database;
            let fields_snap = self.p.fields.clone();
            for f in fields_snap {
                if f.default_module.starts_with("back.") == db {
                    self.module = f.default_module.clone();
                    let types = self.p.types_for(&self.module);
                    let mut r = StoreReader::new(f.default_tokens.clone());
                    let expr = parse_expression(&mut r, &types, 1)?;
                    if !r.peek().is_empty() {
                        return Err(format!("aace.store_ir/invalid initializer {}", f.key));
                    }
                    let mut val = self.value(&expr)?;
                    if f.ty == "float" {
                        val = api_call(63, &[&val]);
                    }
                    self.line(api_call(3, &[&f.slot, &val]));
                }
            }
        } else if self.module == "back.api"
            && self
                .p
                .package
                .get("endpoints")
                .and_then(|v| v.as_array())
                .is_some_and(|eps| {
                    eps.iter().any(|e| {
                        e["function"].as_str() == Some(f_local_name.as_str())
                            && matches!(
                                e["path"].as_str(),
                                Some("/api/photos/window" | "/api/photos/neighbors")
                            )
                    })
                })
        {
            let ep_path = self.p.package["endpoints"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["function"].as_str() == Some(f_local_name.as_str()))
                .unwrap()["path"]
                .as_str()
                .unwrap()
                .to_owned();
            if ep_path == "/api/photos/window" {
                if f_params.len() != 6 {
                    return Err("aace.store_ir/photo_window expects 6 args".to_owned());
                }
                self.line(api_call(50, &["0", "x3"]));
                self.line(api_call(50, &["1", "x4"]));
                self.line(api_call(50, &["2", "x5"]));
                self.line(format!("return {}", api_call(82, &["x0", "x1", "x2"])));
            } else {
                if f_params.len() != 4 {
                    return Err("aace.store_ir/photo_neighbors expects 4 args".to_owned());
                }
                self.line(api_call(50, &["0", "x3"]));
                self.line(format!("return {}", api_call(83, &["x0", "x1", "x2"])));
            }
        } else if self.p.extern_fns.contains_key(&f_symbol) {
            self.line("return 0");
        } else {
            let inline_matches: Vec<(String, String)> = self
                .p
                .inline_inputs
                .iter()
                .filter(|(_, h)| **h == f_name)
                .map(|((m, fld), _)| (m.clone(), fld.clone()))
                .collect();
            for (m, fld) in inline_matches {
                let fk = self.p.name(&m, &fld);
                let sl = self.slot(&fk)?;
                self.line(api_call(3, &[&sl, "x0"]));
            }
            for (i, (key, _)) in f_params.iter().enumerate() {
                let t = self.temp(&format!("x{i}"));
                self.locals.insert(key.clone(), t);
            }
            if f_auto_fwd {
                let cb_key = to_snake_on(&f_local_name);
                let has_cb = self
                    .p
                    .callbacks
                    .get(&self.module)
                    .is_some_and(|c| c.contains_key(&cb_key));
                if !has_cb {
                    self.line("return 0");
                    return Ok(format!("{}\n}}\n", self.lines.join("\n")));
                }
            }
            self.block(&f_tokens, true)
                .map_err(|e| format!("{f_name}: {e}"))?;
            if f_handler && !f_auto_fwd {
                let cb_key = to_snake_on(&f_local_name);
                let cb_fn_idx = self
                    .p
                    .callbacks
                    .get(&self.module)
                    .and_then(|c| c.get(&cb_key))
                    .and_then(|cb| match cb {
                        CallbackSpec::Fn(idx) => Some(*idx),
                        CallbackSpec::ModLocal(m, k) => self.p.names.get(&(m.clone(), k.clone())).copied(),
                        _ => None,
                    });
                if let Some(cfi) = cb_fn_idx {
                    let sym = self.p.functions[cfi].symbol.clone();
                    let n = self.p.functions[cfi].params.len();
                    let cargs: String = (0..n).map(|i| format!("x{i}")).collect::<Vec<_>>().join(", ");
                    self.line(format!("{sym}({cargs})"));
                }
            }
        }

        if !self.lines.last().is_some_and(|l| l.starts_with("return ")) {
            self.line("return 0");
        }
        Ok(format!("{}\n}}\n", self.lines.join("\n")))
    }

    fn value(&mut self, node: &Expr) -> Result<String, String> {
        match node {
            Expr::Lit(v) => return Ok(self.p.literal(v)),
            Expr::List(_) | Expr::Object(_) => {
                if let Some(cv) = Self::const_json(node) {
                    return Ok(self.p.literal(&cv));
                }
            }
            _ => {}
        }

        match node {
            Expr::Cast(ty, inner) => {
                let op = match ty.as_str() {
                    "int" => 43,
                    "float" => 63,
                    "str" => 39,
                    other => return Err(format!("aace.store_ir/unsupported cast {other}")),
                };
                let iv = self.value(inner)?;
                Ok(api_call(op, &[&iv]))
            }
            Expr::Choice(cond, yes, no) => {
                let out = self.temp("0");
                let cv = self.value(cond)?;
                self.line(format!("if {} != 0 {{", api_call(10, &[&cv])));
                let yv = self.value(yes)?;
                self.line(format!("{out} = {yv}"));
                self.line("} else {");
                let nv = self.value(no)?;
                self.line(format!("{out} = {nv}"));
                self.line("}");
                Ok(out)
            }
            Expr::Format(tmpl) => {
                let mut text = self.p.literal(&Value::String(String::new()));
                let re_interp = Regex::new(r"\$\{([^{}]+)\}").unwrap();
                let mut last = 0usize;
                let mut chunks: Vec<(bool, &str)> = Vec::new();
                for caps in re_interp.captures_iter(tmpl) {
                    let m = caps.get(0).unwrap();
                    chunks.push((false, &tmpl[last..m.start()]));
                    chunks.push((true, caps.get(1).unwrap().as_str()));
                    last = m.end();
                }
                chunks.push((false, &tmpl[last..]));
                for (is_expr, chunk) in chunks {
                    let mut item = if is_expr {
                        let types = self.p.types_for(&self.module);
                        let mut r = StoreReader::new(lex_store(chunk.as_bytes())?);
                        let e = parse_expression(&mut r, &types, 1)?;
                        if !r.peek().is_empty() {
                            return Err(format!("aace.store_ir/bad interpolation {chunk}"));
                        }
                        self.value(&e)?
                    } else {
                        if chunk.contains("${") {
                            return Err("aace.store_ir/bad interpolation".to_owned());
                        }
                        if chunk.is_empty() {
                            continue;
                        }
                        self.p.literal(&Value::String(chunk.to_owned()))
                    };
                    if text.matches("ahost(").count() >= 6 {
                        text = self.temp(&text);
                    }
                    if item.matches("ahost(").count() >= 6 {
                        item = self.temp(&item);
                    }
                    text = api_call(binary_op_code("+").unwrap(), &[&text, &item]);
                }
                Ok(text)
            }
            Expr::Model(mname)
                if self
                    .p
                    .computed
                    .contains_key(&(self.module.clone(), mname.clone())) =>
            {
                let toks = self.p.computed[&(self.module.clone(), mname.clone())].clone();
                let types = self.p.types_for(&self.module);
                let mut r = StoreReader::new(toks);
                let e = parse_expression(&mut r, &types, 1)?;
                if !r.peek().is_empty() {
                    return Err(format!(
                        "aace.store_ir/unsupported computed reference {mname}"
                    ));
                }
                self.value(&e)
            }
            _ => {
                if let Some(sl) = self.field_slot(node)? {
                    return Ok(api_call(2, &[&sl]));
                }
                match node {
                    Expr::Id(name) => self
                        .locals
                        .get(name)
                        .cloned()
                        .ok_or_else(|| format!("aace.store_ir/unknown local {name}")),
                    Expr::Member(base, mname) => {
                        let bv = self.value(base)?;
                        let kv = self.p.literal(&Value::String(mname.clone()));
                        Ok(api_call(4, &[&bv, &kv]))
                    }
                    Expr::Index(base, idx) => {
                        let bv = self.value(base)?;
                        let iv = self.value(idx)?;
                        Ok(api_call(4, &[&bv, &iv]))
                    }
                    Expr::List(items) => {
                        let out = self.temp(&api_call(6, &[]));
                        for item in items {
                            let iv = self.value(item)?;
                            self.line(api_call(7, &[&out, &iv]));
                        }
                        Ok(out)
                    }
                    Expr::Object(fields) => {
                        let out = self.temp(&api_call(8, &[]));
                        for (k, item) in fields {
                            let kv = self.p.literal(&Value::String(k.clone()));
                            let iv = self.value(item)?;
                            self.line(api_call(9, &[&out, &kv, &iv]));
                        }
                        Ok(out)
                    }
                    Expr::Binary(op, lhs, rhs) => {
                        if op == "??" {
                            let lv = self.value(lhs)?;
                            let acc = self.temp(&lv);
                            self.line(format!("if {} != 0 {{", api_call(48, &[&acc])));
                            let rv = self.value(rhs)?;
                            self.line(format!("{acc} = {rv}"));
                            self.line("}");
                            return Ok(acc);
                        }
                        if matches!(op.as_str(), "||" | "&&") {
                            let lv = self.value(lhs)?;
                            let acc = self.temp(&lv);
                            let cmp = if op == "||" { "==" } else { "!=" };
                            self.line(format!("if {} {cmp} 0 {{", api_call(10, &[&acc])));
                            let rv = self.value(rhs)?;
                            self.line(format!("{acc} = {rv}"));
                            self.line("}");
                            return Ok(acc);
                        }
                        let mut left = self.value(lhs)?;
                        if left.matches("ahost(").count() >= 6 {
                            left = self.temp(&left);
                        }
                        let mut right = self.value(rhs)?;
                        if right.matches("ahost(").count() >= 6 {
                            right = self.temp(&right);
                        }
                        let code = binary_op_code(op)
                            .ok_or_else(|| format!("aace.store_ir/unknown binary op {op}"))?;
                        Ok(api_call(code, &[&left, &right]))
                    }
                    Expr::Unary(op, inner) => {
                        let iv = self.value(inner)?;
                        Ok(api_call(if op == "!" { 13 } else { 14 }, &[&iv]))
                    }
                    Expr::Call(callee, call_args) => self.lower_call(callee, call_args),
                    other => Err(format!("aace.store_ir/unsupported expression: {other:?}")),
                }
            }
        }
    }

    fn lower_call(&mut self, callee: &Expr, call_args: &[Expr]) -> Result<String, String> {
        // 1. Http.* local + remote calls
        if let Expr::Member(owner, method) = callee {
            if matches!(owner.as_ref(), Expr::Id(s) if s == "Http") {
                let endpoints = self
                    .p
                    .package
                    .get("endpoints")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                if method == "get_json"
                    && call_args.len() == 1
                    && matches!(&call_args[0], Expr::Lit(Value::String(u)) if u == "/api/media/scan")
                    && !endpoints
                        .iter()
                        .any(|e| e["path"].as_str() == Some("/api/media/scan"))
                {
                    return Ok(api_call(54, &[]));
                }
                match resolve_local_http_call(
                    method,
                    call_args,
                    &endpoints,
                    &self.p.names,
                    &self.p.functions,
                ) {
                    Ok((fn_idx, resolved_params)) => {
                        let fn_params = self.p.functions[fn_idx].params.clone();
                        let fn_sym = self.p.functions[fn_idx].symbol.clone();
                        let fn_res = self.p.functions[fn_idx].result.clone();
                        let mut parsed_cache: Vec<(Expr, String)> = Vec::new();
                        let mut eval_params = Vec::with_capacity(resolved_params.len());
                        for ((_, pty), x) in fn_params.iter().zip(resolved_params.iter()) {
                            if let Expr::JsonField(pay_node, fname) = x {
                                let cached = parsed_cache
                                    .iter()
                                    .find(|(e, _)| e == pay_node.as_ref())
                                    .map(|(_, v)| v.clone());
                                let holder = if let Some(h) = cached {
                                    h
                                } else {
                                    let pv = self.value(pay_node)?;
                                    let h = self.temp(&api_call(17, &[&pv]));
                                    parsed_cache.push(((**pay_node).clone(), h.clone()));
                                    h
                                };
                                let lit_k = self.p.literal(&Value::String(fname.clone()));
                                eval_params.push(api_call(4, &[&holder, &lit_k]));
                            } else {
                                let mut v = self.value(x)?;
                                if matches!(pty.as_str(), "int" | "i64" | "u64") {
                                    v = api_call(43, &[&v]);
                                }
                                eval_params.push(v);
                            }
                        }
                        let call_expr = format!("{fn_sym}({})", eval_params.join(", "));
                        if matches!(method.as_str(), "get" | "post" | "put")
                            && !matches!(fn_res.as_str(), "str" | "Str" | "unit")
                        {
                            return Ok(api_call(18, &[&call_expr]));
                        }
                        return Ok(call_expr);
                    }
                    Err(err) => {
                        if method == "get_json" && call_args.len() == 1 {
                            let u = self.value(&call_args[0])?;
                            return Ok(api_call(81, &[&u]));
                        }
                        if method == "get" && call_args.len() == 1 {
                            let u = self.value(&call_args[0])?;
                            let inner = api_call(99, &["0", &u]);
                            return Ok(api_call(99, &["3", &inner]));
                        }
                        if matches!(method.as_str(), "post" | "post_json") && call_args.len() == 2 {
                            let u = self.value(&call_args[0])?;
                            let b = self.value(&call_args[1])?;
                            return Ok(api_call(99, &["4", &u, &b]));
                        }
                        return Err(err);
                    }
                }
            }
            // `.as(T)` / `.to(T)` cast method
            if matches!(method.as_str(), "as" | "to") && call_args.len() == 1 {
                if let Expr::Id(target_ty) = &call_args[0] {
                    let cast_op = match target_ty.as_str() {
                        "int" | "i64" | "u64" => 43,
                        "float" => 63,
                        "str" | "Str" => 39,
                        other => return Err(format!("aace.store_ir/unsupported cast {other}")),
                    };
                    let rv = self.value(owner)?;
                    return Ok(api_call(cast_op, &[&rv]));
                }
            }
        }

        // Evaluate arguments eagerly for remaining call forms
        let mut args: Vec<String> = Vec::with_capacity(call_args.len());
        for a in call_args {
            args.push(self.value(a)?);
        }

        let mut target_module = self.module.clone();
        let base_mod = self.p.base_module(&self.module).to_owned();
        let imports: HashMap<String, Vec<String>> = self
            .p
            .package
            .get("modules")
            .and_then(|m| m.get(&base_mod))
            .and_then(|m| m.get("imports"))
            .and_then(|v| v.as_object())
            .map(|obj| {
                obj.iter()
                    .map(|(k, v)| {
                        let list = v
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .filter_map(|x| x.as_str().map(ToOwned::to_owned))
                                    .collect()
                            })
                            .unwrap_or_default();
                        (k.clone(), list)
                    })
                    .collect()
            })
            .unwrap_or_default();

        let key: String;
        match callee {
            Expr::Member(owner, mname) => {
                key = mname.clone();
                if let Some(res) =
                    self.try_member_builtin(owner, mname, &args, &imports, &mut target_module)?
                {
                    return Ok(res);
                }
            }
            Expr::Id(fname) => {
                key = fname.clone();
                if let Some(res) =
                    self.try_id_builtin(fname, &args, &imports, &base_mod, &mut target_module)?
                {
                    return Ok(res);
                }
            }
            Expr::Emit(ename) => {
                return self.lower_emit(&target_module, ename, &args);
            }
            Expr::Model(mname) => {
                if !self
                    .p
                    .names
                    .contains_key(&(target_module.clone(), mname.clone()))
                    && self
                        .p
                        .outputs
                        .get(&target_module)
                        .is_some_and(|o| o.contains_key(mname))
                {
                    return self.lower_emit(&target_module, mname, &args);
                }
                key = mname.clone();
            }
            other => return Err(format!("aace.store_ir/invalid receiver {other:?}")),
        }

        let Some(&fn_idx) = self.p.names.get(&(target_module.clone(), key.clone())) else {
            return Err(format!(
                "aace.store_ir/unknown function {target_module}.{key}"
            ));
        };
        let f = &self.p.functions[fn_idx];
        if f.params.len() != args.len() {
            return Err(format!(
                "aace.store_ir/incorrect argument count {} (expected {}, got {})",
                f.name,
                f.params.len(),
                args.len()
            ));
        }
        Ok(format!("{}({})", f.symbol, args.join(", ")))
    }

    fn emit_extra_args_and_api(&mut self, op: i32, sub: i32, args: &[String]) -> String {
        for (idx_a, extra) in args.iter().skip(2).enumerate() {
            let is = idx_a.to_string();
            self.line(api_call(50, &[&is, extra]));
        }
        let sub_s = sub.to_string();
        match args.len() {
            0 => api_call(op, &[&sub_s]),
            1 => api_call(op, &[&sub_s, &args[0]]),
            _ => api_call(op, &[&sub_s, &args[0], &args[1]]),
        }
    }

    fn try_member_builtin(
        &mut self,
        owner: &Expr,
        key: &str,
        args: &[String],
        imports: &HashMap<String, Vec<String>>,
        target_module: &mut String,
    ) -> Result<Option<String>, String> {
        // Store call
        let is_store_owner = matches!(owner, Expr::Id(s) | Expr::Model(s) if s == "store")
            || matches!(owner, Expr::Id(s) if self.p.store_by_name.contains_key(s));
        if is_store_owner {
            let oname = match owner {
                Expr::Id(s) | Expr::Model(s) => s.as_str(),
                _ => "store",
            };
            *target_module = self.p.resolve_store_call(&self.module, oname, key)?;
            return Ok(None);
        }

        if let Expr::Id(oid) = owner {
            match oid.as_str() {
                "rand" | "Rand" => {
                    if key == "secure_hex" && args.len() == 1 {
                        return Ok(Some(api_call(100, &["2", &args[0]])));
                    }
                    if key == "last_error" && args.is_empty() {
                        return Ok(Some(api_call(100, &["3"])));
                    }
                }
                "sqlite" | "Sqlite" => {
                    return match (key, args.len()) {
                        ("open", 1) => Ok(Some(api_call(101, &["0", &args[0]]))),
                        ("last_error", 0) => Ok(Some(api_call(101, &["1"]))),
                        ("clear_error", 0) => Ok(Some(api_call(101, &["5"]))),
                        _ => Err(format!("aace.store_ir/unsupported sqlite.{key}/{}", args.len())),
                    };
                }
                "Env" if key == "track" && args.is_empty() => {
                    return Ok(Some(api_call(19, &[])));
                }
                "Env" | "env" => {
                    if key == "get" && args.len() == 1 {
                        return Ok(Some(api_call(76, &[&args[0]])));
                    }
                    if key == "local_data_dir" && args.is_empty() {
                        return Ok(Some(api_call(100, &["4"])));
                    }
                    if key == "set" && args.len() == 2 {
                        return Ok(Some(api_call(96, &[&args[0], &args[1]])));
                    }
                }
                "Time" | "time" => {
                    if key == "now_ms" && args.is_empty() {
                        return Ok(Some(api_call(74, &[])));
                    }
                    if key == "local_clock_json" && args.is_empty() {
                        return Ok(Some(api_call(98, &["0"])));
                    }
                    if key == "now_sec" && args.is_empty() {
                        return Ok(Some(api_call(98, &["1"])));
                    }
                    if key == "local_timestamp" && args.is_empty() {
                        return Ok(Some(api_call(98, &["2"])));
                    }
                    if key == "sleep_ms" && args.len() == 1 {
                        return Ok(Some(api_call(98, &["4", &args[0]])));
                    }
                }
                "Hash" | "hash" if key == "file_sha256" && args.len() == 1 => {
                    return Ok(Some(api_call(77, &["33", &args[0]])));
                }
                "http" => {
                    let (sub, count) = match key {
                        "get" => (0, 1),
                        "last_status" => (1, 0),
                        "post_bearer" => (2, 3),
                        "post_json" => (4, 2),
                        "transfer_download" => (5, 3),
                        "post_json_reply" => (8, 2),
                        "put" => (9, 2),
                        "delete" => (10, 1),
                        "post" => (11, 2),
                        "upload_receive" => (12, 4),
                        "upload_metadata" => (13, 1),
                        "upload_commit" => (14, 2),
                        "upload_reject" => (15, 3),
                        "upload_error" => (16, 2),
                        "file_response" => (17, 3),
                        _ => return Err(format!("aace.store_ir/unsupported http.{key}/{}", args.len())),
                    };
                    if args.len() != count {
                        return Err(format!("aace.store_ir/unsupported http.{key}/{}", args.len()));
                    }
                    return Ok(Some(self.emit_extra_args_and_api(99, sub, args)));
                }
                "Process" if key == "exit" && args.len() == 1 => {
                    return Ok(Some(api_call(69, &[&args[0]])));
                }
                "process" if key == "spawn" && args.len() == 1 => {
                    return Ok(Some(api_call(37, &[])));
                }
                "Term" => {
                    let (sub, count) = match key {
                        "engine_spawn" => (0, 2),
                        "engine_free" => (1, 1),
                        "engine_write_line" => (2, 2),
                        "engine_interrupt" => (3, 1),
                        "engine_resize" => (4, 3),
                        "engine_rows" => (5, 1),
                        "engine_is_exited" => (6, 1),
                        _ => return Err(format!("aace.store_ir/unsupported Term.{key}")),
                    };
                    if args.len() != count {
                        return Err(format!("aace.store_ir/incorrect argument count Term.{key}"));
                    }
                    return Ok(Some(self.emit_extra_args_and_api(102, sub, args)));
                }
                "zip" if !self.locals.contains_key("zip") => {
                    let (sub, count) = match key {
                        "list_json" => (0, 1),
                        "read_text" => (1, 3),
                        "extract_entry" => (2, 4),
                        _ => return Err(format!("aace.store_ir/unsupported zip.{key}")),
                    };
                    if args.len() != count {
                        return Err(format!("aace.store_ir/incorrect argument count zip.{key}"));
                    }
                    return Ok(Some(self.emit_extra_args_and_api(103, sub, args)));
                }
                "fs" if !self.locals.contains_key("fs") => {
                    let (sub, count) = match key {
                        "join" => (0, 2),
                        "mtime" => (1, 1),
                        "read_dir_names" | "dir_names" => (2, 1),
                        "read_dir" => (3, 1),
                        "rename" => (4, 2),
                        "copy_recursive" => (5, 2),
                        "canonical" => (6, 1),
                        "session_root" => (7, 0),
                        "session_list" => (8, 1),
                        "session_mutate" => (9, 3),
                        "is_dir" => (10, 1),
                        "file_size" | "size" => (11, 1),
                        "exists" => (12, 1),
                        "create_dir" => (13, 1),
                        "write_text" | "write" => (14, 2),
                        "remove_dir" => (15, 1),
                        "delete" => (16, 1),
                        "ext" => (17, 1),
                        "tree" => (19, 2),
                        "read_text" => (20, 1),
                        "metadata" => (21, 1),
                        "list_dir" => (22, 1),
                        "read_text_range" => (23, 3),
                        "read_bytes" => (24, 1),
                        "write_bytes" => (25, 2),
                        "mkdir_all" => (26, 1),
                        "remove_dir_all" => (27, 1),
                        "versioned_read" => (28, 1),
                        "versioned_write" => (29, 4),
                        "read_file_b64" => (30, 1),
                        "b64_inspect" => (31, 1),
                        "file_identity" => (32, 1),
                        "write_b64_exclusive" => (34, 2),
                        "parent" => (36, 1),
                        "filename" => (37, 1),
                        "open_default" => (38, 1),
                        "walk" => (39, 1),
                        _ => return Err(format!("aace.store_ir/unsupported fs.{key}")),
                    };
                    if args.len() != count {
                        return Err(format!("aace.store_ir/incorrect argument count fs.{key}"));
                    }
                    return Ok(Some(self.emit_extra_args_and_api(77, sub, args)));
                }
                "file" | "File" if !self.locals.contains_key(oid) => {
                    let (sub, count) = match key {
                        "is_dir" => (10, 1),
                        "size" => (11, 1),
                        "exists" => (12, 1),
                        "create_dir" => (13, 1),
                        "write_text" => (14, 2),
                        "remove_dir" => (15, 1),
                        "delete" => (16, 1),
                        "read_text" => (20, 1),
                        "read_text_range" => (23, 3),
                        "read_bytes" => (24, 1),
                        "write_bytes" => (25, 2),
                        "remove_dir_all" => (27, 1),
                        "copy" => (35, 2),
                        _ => return Err(format!("aace.store_ir/unsupported file.{key}")),
                    };
                    if args.len() != count {
                        return Err(format!("aace.store_ir/incorrect argument count file.{key}"));
                    }
                    return Ok(Some(self.emit_extra_args_and_api(77, sub, args)));
                }
                "Regex" => {
                    if key == "test" && args.len() == 2 {
                        return Ok(Some(api_call(94, &["0", &args[0], &args[1]])));
                    }
                    if key == "replace" && args.len() == 4 {
                        return Ok(Some(self.emit_extra_args_and_api(94, 1, args)));
                    }
                    return Err(format!(
                        "aace.store_ir/unsupported Regex.{key}/{}",
                        args.len()
                    ));
                }
                "frame" if matches!(key, "begin_ms" | "present_ms") && args.is_empty() => {
                    return Ok(Some(api_call(
                        92,
                        &[if key == "begin_ms" { "0" } else { "1" }],
                    )));
                }
                "path"
                    if !self.locals.contains_key("path")
                        && key == "extension"
                        && args.len() == 1 =>
                {
                    return Ok(Some(api_call(77, &["17", &args[0]])));
                }
                "image" if key == "thumb" && args.len() == 2 => {
                    return Ok(Some(api_call(77, &["18", &args[0], &args[1]])));
                }
                "image" => {
                    let (sub, count) = match key {
                        "open_session" => (0, 1),
                        "snapshot" => (1, 1),
                        "current_uri" => (2, 1),
                        "names" => (3, 1),
                        "navigate" => (4, 2),
                        "request_view" => (5, 5),
                        "close_session" => (6, 1),
                        "session_stats" => (7, 1),
                        _ => return Err(format!("aace.store_ir/unsupported image.{key}")),
                    };
                    if args.len() != count {
                        return Err(format!(
                            "aace.store_ir/incorrect argument count image.{key}"
                        ));
                    }
                    return Ok(Some(self.emit_extra_args_and_api(87, sub, args)));
                }
                "sys" => {
                    let (sub, count) = match key {
                        "cpu_usage" => (0, 0),
                        "cpu_count" => (1, 0),
                        "cpu_brand" => (2, 0),
                        "mem_used_mb" => (3, 0),
                        "mem_total_mb" => (4, 0),
                        "net_sent_kbs" => (5, 0),
                        "net_recv_kbs" => (6, 0),
                        "os_name" => (7, 0),
                        "os_version" => (8, 0),
                        "kernel_version" => (9, 0),
                        "hostname" => (10, 0),
                        "uptime_s" => (11, 0),
                        "cpu_core_usage" => (12, 1),
                        "processes" => (13, 0),
                        "disks" => (14, 0),
                        "users" => (15, 0),
                        "kill" => (16, 1),
                        _ => return Err(format!("aace.store_ir/unsupported sys.{key}")),
                    };
                    if args.len() != count {
                        return Err(format!("aace.store_ir/incorrect argument count sys.{key}"));
                    }
                    return Ok(Some(self.emit_extra_args_and_api(64, sub, args)));
                }
                "router" if matches!(key, "push" | "param") && args.len() == 1 => {
                    return Ok(Some(api_call(
                        if key == "push" { 44 } else { 45 },
                        &[&args[0]],
                    )));
                }
                "storage" if matches!(key, "get" | "set") => {
                    let want = if key == "get" { 1 } else { 2 };
                    if args.len() != want {
                        return Err("aace.store_ir/bad storage operation".to_owned());
                    }
                    return Ok(Some(if key == "get" {
                        api_call(46, &[&args[0]])
                    } else {
                        api_call(47, &[&args[0], &args[1]])
                    }));
                }
                "ui" if key == "focus" && args.len() == 1 => {
                    return Ok(Some(api_call(38, &[&args[0]])));
                }
                "str" if key == "uuid" && args.is_empty() => {
                    return Ok(Some(api_call(35, &[])));
                }
                "math" => {
                    if args.len() == 1 {
                        if let Some(op) = match key {
                            "floor" => Some(49),
                            "cos" => Some(59),
                            "sin" => Some(60),
                            _ => None,
                        } {
                            return Ok(Some(api_call(op, &[&args[0]])));
                        }
                    }
                    if key == "atan2" && args.len() == 2 {
                        return Ok(Some(api_call(61, &[&args[0], &args[1]])));
                    }
                    if key == "random" && args.is_empty() {
                        return Ok(Some(api_call(75, &[])));
                    }
                }
                "json" => {
                    return match (key, args.len()) {
                        ("to_value", 1) => Ok(Some(api_call(89, &[&args[0]]))),
                        ("has_key", 2) => Ok(Some(api_call(71, &[&args[0], &args[1]]))),
                        ("object_text", 3) => {
                            Ok(Some(api_call(72, &[&args[0], &args[1], &args[2]])))
                        }
                        ("object_i32", 3) => {
                            Ok(Some(api_call(73, &[&args[0], &args[1], &args[2]])))
                        }
                        ("get", 2) => Ok(Some(api_call(97, &["0", &args[0], &args[1]]))),
                        ("get_at", 2) => Ok(Some(api_call(97, &["1", &args[0], &args[1]]))),
                        ("len", 1) => Ok(Some(api_call(97, &["2", &args[0]]))),
                        ("as_string", 1) => Ok(Some(api_call(97, &["3", &args[0]]))),
                        ("as_int", 1) => Ok(Some(api_call(97, &["4", &args[0]]))),
                        ("is_valid", 1) => Ok(Some(api_call(97, &["5", &args[0]]))),
                        ("type_of", 1) => Ok(Some(api_call(97, &["6", &args[0]]))),
                        ("as_bool", 1) => Ok(Some(api_call(97, &["7", &args[0]]))),
                        ("keys", 1) => Ok(Some(api_call(97, &["8", &args[0]]))),
                        ("parse", 1) => Ok(Some(api_call(17, &[&args[0]]))),
                        ("stringify", 1 | 2 | 3) | ("from_value", 1) | ("encode", 1) => {
                            Ok(Some(api_call(18, &[&args[0]])))
                        }
                        _ => Err(format!("aace.store_ir/unsupported json.{key}")),
                    };
                }
                _ => {
                    if !self.locals.contains_key(oid) && imports.contains_key(&format!("back.{oid}"))
                    {
                        *target_module = format!("back.{oid}");
                        return Ok(None);
                    }
                }
            }
        }

        // Instance method builtins
        match (key, args.len()) {
            ("find", 1) => {
                let rv = self.value(owner)?;
                return Ok(Some(api_call(56, &[&rv, &args[0]])));
            }
            ("find", 2) => {
                let rv = self.value(owner)?;
                return Ok(Some(api_call(57, &[&rv, &args[0], &args[1]])));
            }
            ("slice", 1) => {
                let rv = self.value(owner)?;
                return Ok(Some(api_call(68, &[&rv, &args[0]])));
            }
            ("char_at", 1) => {
                let rv = self.value(owner)?;
                let op = if self.module.starts_with("back.") { 78 } else { 79 };
                return Ok(Some(api_call(op, &[&rv, &args[0]])));
            }
            ("body", 0) => {
                let rv = self.value(owner)?;
                return Ok(Some(api_call(99, &["3", &rv])));
            }
            ("status", 0) => {
                let rv = self.value(owner)?;
                return Ok(Some(api_call(99, &["7", &rv])));
            }
            ("is_terminal", 0) => {
                let rv = self.value(owner)?;
                return Ok(Some(api_call(99, &["6", &rv])));
            }
            ("to_upper" | "upper" | "to_uppercase", 0) => {
                let rv = self.value(owner)?;
                return Ok(Some(api_call(100, &["5", &rv])));
            }
            ("is_digit", 0) => {
                let rv = self.value(owner)?;
                return Ok(Some(api_call(100, &["6", &rv])));
            }
            ("sort", 0) => {
                if matches!(owner, Expr::Member(_, _) | Expr::Index(_, _)) {
                    let ov = self.value(owner)?;
                    let recv = self.temp(&ov);
                    let res = self.temp(&api_call(98, &["3", &recv]));
                    self.assign(owner, &recv)?;
                    return Ok(Some(res));
                }
                let rv = self.value(owner)?;
                return Ok(Some(api_call(98, &["3", &rv])));
            }
            ("exec", 1) => {
                let rv = self.value(owner)?;
                return Ok(Some(api_call(101, &["2", &rv, &args[0]])));
            }
            ("query", 1) => {
                let rv = self.value(owner)?;
                return Ok(Some(api_call(101, &["3", &rv, &args[0]])));
            }
            ("last_insert_rowid", 0) => {
                let rv = self.value(owner)?;
                return Ok(Some(api_call(101, &["4", &rv])));
            }
            _ => {}
        }

        let (op, count) = match key {
            "push" => (7, 1),
            "len" => (5, 0),
            "lower" | "to_lower" | "to_lowercase" => (15, 0),
            "contains" => (16, 1),
            "clone" | "move" => (33, 0),
            "substr" => (34, 2),
            "to_string" | "to_str" | "str" => (39, 0),
            "trim" => (42, 0),
            "to_int" => (43, 0),
            "parse_float" | "to_float" => (52, 0),
            "split" => (55, 1),
            "slice" | "sub" => (58, 2),
            "replace" => (62, 2),
            "remove" => (65, 1),
            "starts_with" => (66, 1),
            "ends_with" => (67, 1),
            "pop" => (70, 0),
            "codepoint_at" | "charCodeAt" => (78, 1),
            "char_at" => (79, 1),
            "to_codepoint" => (80, 0),
            "join" => (84, 1),
            "len_bytes" | "byte_len" => (93, 0),
            "get" => (4, 1),
            "set" => (9, 2),
            other => return Err(format!("aace.store_ir/unknown method {other}")),
        };
        if args.len() != count {
            return Err(format!("aace.store_ir/incorrect argument count {key}"));
        }
        let mut spilled: Vec<String> = Vec::with_capacity(args.len());
        for a in args {
            if a.matches("ahost(").count() >= 4 {
                spilled.push(self.temp(a));
            } else {
                spilled.push(a.clone());
            }
        }
        if matches!(key, "push" | "remove" | "pop" | "set")
            && matches!(owner, Expr::Member(_, _) | Expr::Index(_, _))
        {
            let ov = self.value(owner)?;
            let recv = self.temp(&ov);
            let call_str = match spilled.len() {
                0 => api_call(op, &[&recv]),
                1 => api_call(op, &[&recv, &spilled[0]]),
                _ => api_call(op, &[&recv, &spilled[0], &spilled[1]]),
            };
            let res = self.temp(&call_str);
            self.assign(owner, &recv)?;
            return Ok(Some(res));
        }
        let mut recv = self.value(owner)?;
        if recv.matches("ahost(").count() >= 4 {
            recv = self.temp(&recv);
        }
        let call_str = match spilled.len() {
            0 => api_call(op, &[&recv]),
            1 => api_call(op, &[&recv, &spilled[0]]),
            _ => api_call(op, &[&recv, &spilled[0], &spilled[1]]),
        };
        Ok(Some(call_str))
    }

    fn try_id_builtin(
        &mut self,
        key: &str,
        args: &[String],
        imports: &HashMap<String, Vec<String>>,
        base_mod: &str,
        target_module: &mut String,
    ) -> Result<Option<String>, String> {
        match (key, args.len()) {
            ("Some", 1) => return Ok(Some(args[0].clone())),
            ("json_str", 1) => return Ok(Some(api_call(18, &[&args[0]]))),
            ("json_object_text", 3) => {
                return Ok(Some(api_call(72, &[&args[0], &args[1], &args[2]])));
            }
            ("json_object_i32", 3) => {
                return Ok(Some(api_call(73, &[&args[0], &args[1], &args[2]])));
            }
            ("dialog_open", 0 | 1) => {
                let a0 = if args.is_empty() {
                    self.p.literal(&Value::String(String::new()))
                } else {
                    args[0].clone()
                };
                return Ok(Some(api_call(85, &[&a0, "0"])));
            }
            ("dialog_save", 0 | 1) => {
                let a0 = if args.is_empty() {
                    self.p.literal(&Value::String(String::new()))
                } else {
                    args[0].clone()
                };
                return Ok(Some(api_call(85, &[&a0, "1"])));
            }
            ("file_basename", 1) => return Ok(Some(api_call(86, &[&args[0]]))),
            ("console_log", 1) => return Ok(Some(api_call(90, &["0", &args[0]]))),
            ("console_lines", 0) => return Ok(Some(api_call(90, &["1"]))),
            ("console_clear", 0) => return Ok(Some(api_call(90, &["2"]))),
            ("clipboard_set_text" | "clipboard_set", 1) => {
                return Ok(Some(api_call(100, &["0", &args[0]])));
            }
            ("clipboard_get_text" | "clipboard_get", 0) => {
                return Ok(Some(api_call(100, &["1"])));
            }
            ("type_of", 1) => return Ok(Some(api_call(97, &["6", &args[0]]))),
            ("print" | "shell_add_recent" | "assert" | "assert_eq", _) => {
                return Ok(Some(api_call(37, &[])));
            }
            ("scroll_state", 1) => return Ok(Some(api_call(91, &["0", &args[0]]))),
            ("scroll_to", 3) => return Ok(Some(self.emit_extra_args_and_api(91, 1, args))),
            _ => {}
        }

        if self.p.web_fns.contains(key) {
            return Ok(Some(self.p.literal(&Value::String(String::new()))));
        }

        // Terminal engine_* / config_* / window_* helpers (op 102)
        if let Some((sub, count)) = match key {
            "engine_spawn_ex" => Some((7, 5)),
            "engine_free" => Some((1, 1)),
            "engine_write_line" | "engine_write_raw" => Some((2, 2)),
            "engine_interrupt" => Some((3, 1)),
            "engine_rows_for" => Some((5, 2)),
            "engine_is_exited" => Some((6, 1)),
            "engine_pump_for" => Some((8, 2)),
            "engine_apply_resize_for" => Some((9, 2)),
            "engine_viewport_cols" => Some((10, 1)),
            "engine_viewport_rows" => Some((11, 1)),
            "engine_cursor_row" => Some((12, 1)),
            "engine_cursor_col" => Some((13, 1)),
            "engine_backlog_pending_mb" => Some((14, 1)),
            "engine_backlog_paused" => Some((15, 1)),
            "engine_backlog_take_alerts" => Some((16, 1)),
            "engine_backlog_dropped" => Some((17, 1)),
            "engine_menu_take" => Some((18, 0)),
            "window_width" => Some((19, 0)),
            "window_height" => Some((20, 0)),
            "config_profiles" => Some((21, 0)),
            "config_default_profile" => Some((22, 0)),
            "config_profiles_full" => Some((23, 0)),
            "config_spawn_program" => Some((24, 1)),
            "config_spawn_argv" => Some((25, 1)),
            "config_spawn_cwd" => Some((26, 1)),
            "engine_scroll_pending_for" => Some((27, 2)),
            "engine_pend_resize_geom" => Some((28, 2)),
            "engine_history" => Some((29, 1)),
            _ => None,
        } {
            if args.len() != count {
                return Err(format!("aace.store_ir/incorrect argument count {key}"));
            }
            return Ok(Some(self.emit_extra_args_and_api(102, sub, args)));
        }

        // Diff helpers (op 95)
        if let Some((sub, count)) = match key {
            "diff_files" => Some((0, 3)),
            "diff_files_window" => Some((1, 5)),
            "diff_dirs" => Some((2, 2)),
            "diff_snapshots" => Some((3, 2)),
            _ => None,
        } {
            if args.len() != count {
                return Err(format!("aace.store_ir/incorrect argument count {key}"));
            }
            return Ok(Some(self.emit_extra_args_and_api(95, sub, args)));
        }

        // Code editor / autodown helpers (op 88)
        if key.starts_with("code_editor_") {
            let (sub, count) = match key {
                "code_editor_text" => (0, 1),
                "code_editor_set_text" => (1, 2),
                "code_editor_cursor_line" => (2, 1),
                "code_editor_cursor_col" => (3, 1),
                "code_editor_selection_len" => (4, 1),
                "code_editor_undo" => (5, 1),
                "code_editor_redo" => (6, 1),
                "code_editor_cut" => (7, 1),
                "code_editor_copy" => (8, 1),
                "code_editor_paste" => (9, 1),
                "code_editor_select_all" => (10, 1),
                "code_editor_fold_toggle" => (11, 2),
                "code_editor_fold_hidden_count" => (12, 1),
                "code_editor_delta" => (13, 1),
                "code_editor_load_file" => (14, 2),
                "code_editor_set_cursor" => (15, 3),
                "code_editor_edit" => (16, 4),
                "code_editor_search" => (17, 2),
                "code_editor_document_open" => (18, 2),
                "code_editor_document_close" => (19, 1),
                "code_editor_document_load" => (20, 2),
                "code_editor_document_save" => (21, 2),
                "code_editor_document_state" => (22, 1),
                "code_editor_disk_stamp" => (23, 1),
                "code_editor_apply_edits" => (24, 2),
                "code_editor_draft" => (25, 2),
                "code_editor_ape_outline" => (26, 1),
                "code_editor_ape_state" => (27, 0),
                "code_editor_ape_action" => (28, 1),
                "code_editor_ape_diff_catalog" => (29, 0),
                "code_editor_ape_diff" => (30, 6),
                "code_editor_ape_tab_open" => (31, 3),
                "code_editor_ape_tab_event" => (32, 3),
                "code_editor_ape_tab_close" => (33, 1),
                "code_editor_ape_tab_view" => (34, 1),
                "code_editor_ape_task_catalog" => (35, 0),
                "code_editor_ape_task_run" => (36, 4),
                "code_editor_ape_task_poll" => (37, 2),
                "code_editor_ape_task_cancel" => (38, 1),
                "code_editor_ape_syntax_viewport" => (39, 4),
                "code_editor_ape_folding" => (40, 3),
                "code_editor_ape_decorations" => (41, 3),
                "code_editor_ape_lsp_symbols" => (42, 2),
                "code_editor_ape_lsp_navigate" => (43, 5),
                "code_editor_ape_lsp_format" => (44, 4),
                "code_editor_ape_doc_event" => (45, 3),
                "code_editor_parse_json" => (46, 1),
                "code_editor_focus" => (47, 1),
                "code_editor_get_selection" => (48, 1),
                "code_editor_view_snapshot" => (49, 1),
                "code_editor_view_restore" => (50, 3),
                "code_editor_reveal_range" => (51, 4),
                "code_editor_set_find_highlights" => (52, 3),
                "code_editor_replace_batch" => (53, 2),
                "code_editor_replace_range" => (54, 4),
                "code_editor_extract_outline" => (55, 3),
                "code_editor_resolve_anchor" => (56, 4),
                "code_editor_schedule_anchor_reveal" => (57, 11),
                "code_editor_cancel_anchor_reveal" => (58, 0),
                "code_editor_read_mode_copy" => (59, 0),
                "code_editor_read_mode_select_all" => (60, 0),
                _ => return Err(format!("aace.store_ir/unsupported {key}")),
            };
            if args.len() != count {
                return Err(format!("aace.store_ir/incorrect argument count {key}"));
            }
            return Ok(Some(self.emit_extra_args_and_api(88, sub, args)));
        }

        // Widget callback dispatch
        if let Some(cb) = self
            .p
            .callbacks
            .get(target_module.as_str())
            .and_then(|c| c.get(key))
            .cloned()
        {
            match cb {
                CallbackSpec::Multi(branches) => {
                    let arg_temps: Vec<String> = args.iter().map(|a| self.temp(a)).collect();
                    let saved_mod = self.module.clone();
                    let mut closes = 0usize;
                    for (idx, (parent, mounted, fn_idx)) in branches.into_iter().enumerate() {
                        self.module = parent;
                        if idx > 0 {
                            self.line("else {");
                            closes += 1;
                        }
                        let cond = if let Some(m) = mounted {
                            let mv = self.value(&m)?;
                            api_call(10, &[&mv])
                        } else {
                            "1".to_owned()
                        };
                        self.line(format!("if {cond} != 0 {{"));
                        let sym = self.p.functions[fn_idx].symbol.clone();
                        let n = self.p.functions[fn_idx].params.len();
                        let cargs = arg_temps[..n.min(arg_temps.len())].join(", ");
                        self.line(format!("{sym}({cargs})"));
                        self.line("}");
                    }
                    for _ in 0..closes {
                        self.line("}");
                    }
                    self.module = saved_mod;
                    return Ok(Some(api_call(37, &[])));
                }
                CallbackSpec::UnboundMsg => {
                    return Ok(Some(api_call(37, &[])));
                }
                CallbackSpec::Fn(fn_idx) => {
                    let f = &self.p.functions[fn_idx];
                    if f.params.len() != args.len() {
                        return Err(format!("aace.store_ir/incorrect argument count {}", f.name));
                    }
                    return Ok(Some(format!("{}({})", f.symbol, args.join(", "))));
                }
                CallbackSpec::ModLocal(m, k) => {
                    let Some(&fn_idx) = self.p.names.get(&(m.clone(), k.clone())) else {
                        return Err(format!("aace.store_ir/unknown callback {m}.{k}"));
                    };
                    let f = &self.p.functions[fn_idx];
                    if f.params.len() != args.len() {
                        return Err(format!("aace.store_ir/incorrect argument count {}", f.name));
                    }
                    return Ok(Some(format!("{}({})", f.symbol, args.join(", "))));
                }
                CallbackSpec::EntryLocal(k) => {
                    let entry = self.p.entry.clone();
                    let Some(&fn_idx) = self.p.names.get(&(entry.clone(), k.clone())) else {
                        return Err(format!("aace.store_ir/unknown entry callback {k}"));
                    };
                    let f = &self.p.functions[fn_idx];
                    if f.params.len() != args.len() {
                        return Err(format!("aace.store_ir/incorrect argument count {}", f.name));
                    }
                    return Ok(Some(format!("{}({})", f.symbol, args.join(", "))));
                }
            }
        }

        // Imported free function lookup
        for (origin, imported) in imports {
            if imported.iter().any(|x| x == key) {
                *target_module = if origin.contains('.')
                    && self.p.package["modules"].get(origin).is_none()
                {
                    origin
                        .split_once('.')
                        .map(|(_, b)| b.to_owned())
                        .unwrap_or_else(|| origin.clone())
                } else {
                    origin.clone()
                };
            }
        }
        if !self
            .p
            .names
            .contains_key(&(target_module.clone(), key.to_owned()))
            && self
                .p
                .names
                .contains_key(&(base_mod.to_owned(), key.to_owned()))
        {
            *target_module = base_mod.to_owned();
        }
        Ok(None)
    }

    fn lower_emit(&mut self, module: &str, key: &str, args: &[String]) -> Result<String, String> {
        let event = self
            .p
            .outputs
            .get(module)
            .and_then(|o| o.get(key))
            .cloned()
            .ok_or_else(|| format!("aace.store_ir/unknown output event {module}.{key}"))?;
        match event {
            OutputSpec::Multi(branches) => {
                let arg_temps: Vec<String> = args.iter().map(|a| self.temp(a)).collect();
                let saved_mod = self.module.clone();
                let mut closes = 0usize;
                for (idx, (parent, mounted, fn_idx)) in branches.into_iter().enumerate() {
                    let fn_params_len = self.p.functions[fn_idx].params.len();
                    if fn_params_len != arg_temps.len() {
                        return Err(format!(
                            "aace.store_ir/incorrect argument count {}",
                            self.p.functions[fn_idx].name
                        ));
                    }
                    self.module = parent;
                    if idx > 0 {
                        self.line("else {");
                        closes += 1;
                    }
                    let cond = if let Some(m) = mounted {
                        let mv = self.value(&m)?;
                        api_call(10, &[&mv])
                    } else {
                        "1".to_owned()
                    };
                    self.line(format!("if {cond} != 0 {{"));
                    let sym = self.p.functions[fn_idx].symbol.clone();
                    self.line(format!("{sym}({})", arg_temps.join(", ")));
                    self.line("}");
                }
                for _ in 0..closes {
                    self.line("}");
                }
                self.module = saved_mod;
                Ok(api_call(37, &[]))
            }
            OutputSpec::Types(expected) => {
                if args.len() != expected.len() {
                    return Err(format!("aace.store_ir/incorrect argument count {key}"));
                }
                for a in args {
                    self.temp(a);
                }
                Ok(api_call(37, &[]))
            }
            OutputSpec::Fn(fn_idx) => {
                let f = &self.p.functions[fn_idx];
                if f.params.len() != args.len() {
                    return Err(format!("aace.store_ir/incorrect argument count {}", f.name));
                }
                Ok(format!("{}({})", f.symbol, args.join(", ")))
            }
        }
    }

    fn assign(&mut self, node: &Expr, value: &str) -> Result<(), String> {
        if let Some(sl) = self.field_slot(node)? {
            let key = match node {
                Expr::Member(owner, fname)
                    if matches!(owner.as_ref(), Expr::Model(s) | Expr::Id(s) if s == "store") =>
                {
                    self.p.resolve_store_field(&self.module, fname)?
                }
                Expr::Member(owner, fname)
                    if matches!(owner.as_ref(), Expr::Id(s) if self.p.store_by_name.contains_key(s)) =>
                {
                    let Expr::Id(sname) = owner.as_ref() else {
                        unreachable!()
                    };
                    let smod = self.p.store_by_name[sname].clone();
                    self.p.name(&smod, fname)
                }
                Expr::Model(fname) | Expr::Id(fname) => self.p.name(&self.module, fname),
                _ => return Err("aace.store_ir/bad field assign".to_owned()),
            };
            let v = if self.p.field_by_key(&key).is_some_and(|f| f.ty == "float") {
                api_call(63, &[value])
            } else {
                value.to_owned()
            };
            self.line(api_call(3, &[&sl, &v]));
            return Ok(());
        }
        if let Expr::Id(name) = node {
            let v = if self.local_types.get(name).map(|s| s.as_str()) == Some("float") {
                api_call(63, &[value])
            } else {
                value.to_owned()
            };
            let local_var = self
                .locals
                .get(name)
                .cloned()
                .ok_or_else(|| format!("aace.store_ir/assign unknown local {name}"))?;
            self.line(format!("{local_var} = {v}"));
            return Ok(());
        }
        match node {
            Expr::Member(base, mname) => {
                let kv = self.p.literal(&Value::String(mname.clone()));
                let bv = self.value(base)?;
                let obj = self.temp(&bv);
                self.line(api_call(9, &[&obj, &kv, value]));
                self.assign(base, &obj)
            }
            Expr::Index(base, idx) => {
                let kv = self.value(idx)?;
                let bv = self.value(base)?;
                let obj = self.temp(&bv);
                self.line(api_call(9, &[&obj, &kv, value]));
                self.assign(base, &obj)
            }
            _ => Err("aace.store_ir/invalid assignment target".to_owned()),
        }
    }

    fn conditional(&mut self, r: &mut StoreReader, tail: bool) -> Result<(), String> {
        let types = self.p.types_for(&self.module);
        let cond_expr = parse_expression(r, &types, 1)?;
        let test = self.value(&cond_expr)?;
        self.line(format!("if {} != 0 {{", api_call(10, &[&test])));
        let then_blk = r.block("{")?;
        self.block(&then_blk, tail)?;
        if r.accept("else") {
            self.line("} else {");
            if r.accept("if") {
                self.conditional(r, tail)?;
            } else {
                let else_blk = r.block("{")?;
                self.block(&else_blk, tail)?;
            }
        }
        self.line("}");
        Ok(())
    }

    fn block(&mut self, tokens: &[Lexeme], tail: bool) -> Result<(), String> {
        let mut r = StoreReader::new(tokens.to_vec());
        let outer = self.locals.clone();
        let outer_types = self.local_types.clone();
        let re_bare_temp = Regex::new(r"^v\d+$").unwrap();

        while !r.peek().is_empty() {
            if r.accept("var") || r.accept("let") {
                let key = r.name()?;
                let ty = if r.peek() != "=" {
                    Some(r.typename()?)
                } else {
                    None
                };
                r.take(Some("="))?;
                let types = self.p.types_for(&self.module);
                let expr = parse_expression(&mut r, &types, 1)?;
                let mut val = self.value(&expr)?;
                if ty.as_deref() == Some("float") {
                    val = api_call(63, &[&val]);
                }
                let t = self.temp(&val);
                self.locals.insert(key.clone(), t);
                if let Some(tname) = ty {
                    self.local_types.insert(key, tname);
                }
            } else if r.accept("if") {
                self.conditional(&mut r, false)?;
            } else if r.accept("is") {
                let types = self.p.types_for(&self.module);
                let subj_expr = parse_expression(&mut r, &types, 1)?;
                let sv = self.value(&subj_expr)?;
                let subj = self.temp(&sv);
                let mut arms_r = StoreReader::new(r.block("{")?);
                let mut first_arm = true;
                let mut closed = false;
                while !arms_r.peek().is_empty() {
                    if arms_r.accept("else") || arms_r.accept("_") {
                        arms_r.take(Some("->"))?;
                        let body = if arms_r.peek() == "{" {
                            arms_r.block("{")?
                        } else {
                            arms_r.line()?
                        };
                        if first_arm {
                            self.block(&body, false)?;
                        } else {
                            self.line("} else {");
                            self.block(&body, false)?;
                            self.line("}");
                            closed = true;
                        }
                        first_arm = false;
                    } else {
                        let pat_expr = parse_expression(&mut arms_r, &types, 1)?;
                        let pat = self.value(&pat_expr)?;
                        arms_r.take(Some("->"))?;
                        let body = if arms_r.peek() == "{" {
                            arms_r.block("{")?
                        } else {
                            arms_r.line()?
                        };
                        let cond = api_call(binary_op_code("==").unwrap(), &[&subj, &pat]);
                        if first_arm {
                            self.line(format!("if {} != 0 {{", api_call(10, &[&cond])));
                            first_arm = false;
                        } else {
                            self.line(format!("}} else if {} != 0 {{", api_call(10, &[&cond])));
                        }
                        self.block(&body, false)?;
                    }
                    arms_r.accept(",");
                }
                if !first_arm && !closed {
                    self.line("}");
                }
            } else if r.accept("loop") {
                self.line("for ahost(51, 0, 0, 0) == 0 {");
                self.loop_try_depths.push(self.try_depth);
                let blk = r.block("{")?;
                self.block(&blk, false)?;
                self.loop_try_depths.pop();
                self.line("}");
            } else if r.accept("for") || r.accept("while") {
                let scope = self.locals.clone();
                let types = self.p.types_for(&self.module);
                if r.peek_at(1) == "in" {
                    let key = r.name()?;
                    r.take(Some("in"))?;
                    let first = parse_expression(&mut r, &types, 1)?;
                    if r.accept("..") {
                        let end_expr = parse_expression(&mut r, &types, 1)?;
                        let fv = self.value(&first)?;
                        let i = self.temp(&api_call(53, &[&fv]));
                        let ev = self.value(&end_expr)?;
                        let limit = self.temp(&api_call(53, &[&ev]));
                        self.line(format!("for {i} < {limit} {{"));
                        self.line("if ahost(51, 0, 0, 0) != 0 { return 0 }");
                        let kv = self.temp(&api_call(11, &[&i]));
                        self.locals.insert(key, kv);
                        self.line(format!("{i} = {i} + 1"));
                    } else {
                        let fv = self.value(&first)?;
                        let rows = self.temp(&fv);
                        let i = self.temp("0");
                        self.line(format!("for {i} < {} {{", api_call(12, &[&rows])));
                        self.line("if ahost(51, 0, 0, 0) != 0 { return 0 }");
                        let idx_h = api_call(11, &[&i]);
                        let kv = self.temp(&api_call(4, &[&rows, &idx_h]));
                        self.locals.insert(key, kv);
                        self.line(format!("{i} = {i} + 1"));
                    }
                } else {
                    let cond_expr = parse_expression(&mut r, &types, 1)?;
                    let before = self.lines.len();
                    let test = self.value(&cond_expr)?;
                    if self.lines.len() == before {
                        self.line(format!("for {} != 0 {{", api_call(10, &[&test])));
                        self.line("if ahost(51, 0, 0, 0) != 0 { return 0 }");
                    } else {
                        let prelude: Vec<String> = self.lines.drain(before..).collect();
                        self.line("for ahost(51, 0, 0, 0) == 0 {");
                        self.lines.extend(prelude);
                        self.line(format!("if {} == 0 {{ break }}", api_call(10, &[&test])));
                    }
                }
                self.loop_try_depths.push(self.try_depth);
                let blk = r.block("{")?;
                self.block(&blk, false)?;
                self.loop_try_depths.pop();
                self.locals = scope;
                self.line("}");
            } else if r.accept("try") {
                let body = r.block("{")?;
                r.take(Some("catch"))?;
                let err_name = if r.accept("(") {
                    let n = r.name()?;
                    r.take(Some(")"))?;
                    Some(n)
                } else if r.peek() != "{" {
                    Some(r.name()?)
                } else {
                    None
                };
                let fallback = r.block("{")?;
                let types = self.p.types_for(&self.module);
                let mut probe = StoreReader::new(body.clone());
                let mut json_fast_arg: Option<Expr> = None;
                if probe.peek() == "let" {
                    probe.take(Some("let"))?;
                    let _ = probe.name()?;
                    if probe.peek() != "=" {
                        let _ = probe.typename()?;
                    }
                    probe.take(Some("="))?;
                    let parsed = parse_expression(&mut probe, &types, 1)?;
                    if let Expr::Call(callee, cargs) = parsed {
                        if let Expr::Member(owner, mname) = callee.as_ref() {
                            if matches!(owner.as_ref(), Expr::Id(s) if s == "json")
                                && mname == "parse"
                                && !cargs.is_empty()
                            {
                                json_fast_arg = Some(cargs[0].clone());
                            }
                        }
                    }
                }
                if let Some(arg0) = json_fast_arg {
                    let av = self.value(&arg0)?;
                    self.line(format!("if {} != 0 {{", api_call(36, &[&av])));
                    self.block(&body, false)?;
                    self.line("} else {");
                    let fb_scope = self.locals.clone();
                    if let Some(en) = err_name {
                        let lit_err = self.p.literal(&Value::String("error".to_owned()));
                        let t = self.temp(&lit_err);
                        self.locals.insert(en, t);
                    }
                    self.block(&fallback, false)?;
                    self.locals = fb_scope;
                    self.line("}");
                    continue;
                }
                self.line(api_call(40, &[]));
                self.try_depth += 1;
                self.block(&body, false)?;
                self.try_depth -= 1;
                self.line(format!("if {} != 0 {{", api_call(41, &[])));
                let fb_scope = self.locals.clone();
                if let Some(en) = err_name {
                    let lit_err = self.p.literal(&Value::String("error".to_owned()));
                    let t = self.temp(&lit_err);
                    self.locals.insert(en, t);
                }
                self.block(&fallback, false)?;
                self.locals = fb_scope;
                self.line("}");
            } else if r.accept("break") {
                let base = self.loop_try_depths.last().copied().unwrap_or(0);
                for _ in 0..self.try_depth.saturating_sub(base) {
                    self.line(api_call(41, &[]));
                }
                self.line("break");
            } else if r.accept("continue") {
                let base = self.loop_try_depths.last().copied().unwrap_or(0);
                for _ in 0..self.try_depth.saturating_sub(base) {
                    self.line(api_call(41, &[]));
                }
                self.line("continue");
            } else if r.accept("return") {
                let has_payload = !r.peek().is_empty() && !r.tokens[r.at].newline;
                let value = if has_payload {
                    let types = self.p.types_for(&self.module);
                    let e = parse_expression(&mut r, &types, 1)?;
                    self.value(&e)?
                } else {
                    "0".to_owned()
                };
                if self.try_depth > 0 {
                    let ret_var = self.temp(&value);
                    self.line(format!("if {} == 0 {{", api_call(51, &[])));
                    for _ in 0..self.try_depth {
                        self.line(api_call(41, &[]));
                    }
                    self.line(format!("return {ret_var}"));
                    self.line("}");
                } else {
                    self.line(format!("return {value}"));
                }
            } else {
                let types = self.p.types_for(&self.module);
                let node = parse_expression(&mut r, &types, 1)?;
                if matches!(r.peek(), "=" | "-=" | "+=") {
                    let op = r.take(None)?;
                    let rhs = parse_expression(&mut r, &types, 1)?;
                    let is_str_router_param = op == "="
                        && matches!(&node, Expr::Model(mn) if self.p.field_by_key(&self.p.name(&self.module, mn)).is_some_and(|f| f.ty == "str"))
                        && matches!(&rhs, Expr::Call(c, ca) if ca.len() == 1 && matches!(c.as_ref(), Expr::Member(o, m) if matches!(o.as_ref(), Expr::Id(id) if id == "router") && m == "param"));
                    if is_str_router_param {
                        if let Expr::Call(_, ca) = &rhs {
                            let pv = self.value(&ca[0])?;
                            let v = api_call(45, &[&pv, "1"]);
                            self.assign(&node, &v)?;
                        }
                    } else {
                        let rhs_expr = if op == "=" {
                            rhs
                        } else {
                            let bin_op = op[..1].to_owned();
                            Expr::Binary(bin_op, Box::new(node.clone()), Box::new(rhs))
                        };
                        let rv = self.value(&rhs_expr)?;
                        self.assign(&node, &rv)?;
                    }
                } else if tail
                    && r.peek().is_empty()
                    && self.p.functions[self.fn_idx].result != "unit"
                {
                    let v = self.value(&node)?;
                    self.line(format!("return {v}"));
                } else {
                    if !matches!(node, Expr::Call(_, _)) {
                        return Err(format!("aace.store_ir/unexpected expression {node:?}"));
                    }
                    let val = self.value(&node)?;
                    if !re_bare_temp.is_match(&val) {
                        self.line(val);
                    }
                }
            }
            while r.accept(";") {}
        }

        self.locals = outer;
        self.local_types = outer_types;
        Ok(())
    }
}
