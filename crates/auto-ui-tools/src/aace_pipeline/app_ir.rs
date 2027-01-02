//! Native Rust non-Store AACE IR lowerer, partitioner, and scalar host boundary emitter.
//!
//! Direct Rust port of:
//! - `auto-lang/scripts/aace_app_ir.py`
//! - `auto-lang/scripts/aace_app_clock.py`
//! - `auto-lang/scripts/aace_app_records.py`
//! - `auto-lang/scripts/aace_app_codegen.py` (`bindings`, `compile_app`)

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use auto_host_runtime::aace_cli::ValidatedAaceSdk;
use regex::Regex;
use serde_json::{json, Value};

use crate::aace_desktop::AaceDesktopBackend;
use crate::aace_pipeline::frontend::{AstNode, AstTree};
use crate::aace_pipeline::sdk_compile::{
    archive_libs, compile_units_parallel, emit_vm_module, PartitionUnit, LINUX_AAC_TRAP_RS,
};
use crate::aace_pipeline::{rust_quote, sha256_bytes_hex, sha256_file_hex, write_json_pretty, TPL_APP_HOST_RS};

const PRELUDE: &str =
    "fn ahost(op int, x int, y int, z int) int { return 0 }\nfn abit(x bool) int {\nif (x) { return 1 }\nreturn 0\n}\n";
const ENTRY: &str = "fn main() int { return 0 }\n";

const UNARY_MATH: &[(&str, i32)] = &[
    ("math.sin", 79),
    ("math.cos", 80),
    ("math.tan", 81),
    ("math.sqrt", 82),
];

const COMPARE_OPS: &[&str] = &["==", "!=", ">", ">=", "<", "<="];

const RECORD_EXTRA_HOST: &str = r#"
fn record_encode(rows: Vec<serde_json::Value>) -> i32 {
    heap(|a| a.put_s(serde_json::to_string(&rows).expect("record values")))
}
fn record_decode(id: i32) -> Vec<serde_json::Value> {
    heap(|a| serde_json::from_str(a.s(id)).expect("typed record array"))
}
fn extra_host(a: &mut Arena, op: i32, x: i32, _: i32, _: i32) -> Option<i32> {
    let text = match op {
        53 => serde_json::to_string(a.s(x)).expect("string"),
        54 => (x != 0).to_string(),
        _ => return None,
    };
    Some(a.put_s(text))
}
"#;

pub fn scalar_type(ty: &str) -> String {
    if let Some(elem) = ty.strip_prefix("[]") {
        return format!("List<{}>", scalar_type(elem));
    }
    if ty == "double" {
        "float".to_owned()
    } else {
        ty.to_owned()
    }
}

fn rust_ty(ty: &str) -> Result<&'static str, String> {
    match ty {
        "str" => Ok("String"),
        "int" => Ok("i32"),
        "bool" => Ok("bool"),
        "float" => Ok("f64"),
        "List<str>" => Ok("Vec<String>"),
        "List<int>" => Ok("Vec<i32>"),
        "records" => Ok("Vec<serde_json::Value>"),
        other => Err(format!("aace.app_ir/unknown-rust-ty: {other}")),
    }
}

fn encode_val(ty: &str, x: &str) -> Result<String, String> {
    Ok(match ty {
        "List<str>" => format!(
            "heap(|a| {{ let rows = {x}.into_iter().map(|v| a.put_s(v)).collect(); a.put_list(rows) }})"
        ),
        "List<int>" => format!("heap(|a| a.put_list({x}))"),
        "records" => format!("record_encode({x})"),
        "int" => x.to_owned(),
        "bool" => format!("{x} as i32"),
        "str" => format!("heap(|a| a.put_s({x}))"),
        "float" => format!("heap(|a| a.put_f({x}))"),
        other => return Err(format!("aace.app_ir/encode-unknown-ty: {other}")),
    })
}

fn decode_val(ty: &str, x: &str) -> Result<String, String> {
    Ok(match ty {
        "List<str>" => format!("heap(|a| a.list({x}).iter().map(|&v| a.s(v).to_owned()).collect())"),
        "List<int>" => format!("heap(|a| a.list({x}).to_vec())"),
        "records" => format!("record_decode({x})"),
        "int" => x.to_owned(),
        "bool" => format!("{x} != 0"),
        "str" => format!("heap(|a| a.s({x}).to_owned())"),
        "float" => format!("heap(|a| a.f({x}))"),
        other => return Err(format!("aace.app_ir/decode-unknown-ty: {other}")),
    })
}

fn api(op: i32, args: &[&str]) -> String {
    let mut padded = [args.first().copied().unwrap_or("0"), args.get(1).copied().unwrap_or("0"), args.get(2).copied().unwrap_or("0")];
    if args.is_empty() {
        padded = ["0", "0", "0"];
    }
    format!("ahost({op}, {}, {}, {})", padded[0], padded[1], padded[2])
}

fn op_symbol(kind: &str) -> Option<&'static str> {
    match kind {
        "plus" => Some("+"),
        "minus" => Some("-"),
        "star" => Some("*"),
        "slash" => Some("/"),
        "percent" => Some("%"),
        "eq" => Some("=="),
        "ne" => Some("!="),
        "gt" => Some(">"),
        "ge" => Some(">="),
        "lt" => Some("<"),
        "le" => Some("<="),
        "andand" => Some("&&"),
        "oror" => Some("||"),
        _ => None,
    }
}

pub fn message_types(tree: &AstTree, node: &AstNode) -> Vec<String> {
    let mut out = Vec::new();
    for group in node.parts("age-msg-payload") {
        for c in group.walk() {
            if c.role == "payload" {
                out.push(scalar_type(tree.text(c)));
            }
        }
    }
    out
}

fn collect_element_props<'a>(tree: &'a AstTree, node: &'a AstNode, out: &mut Vec<(String, &'a AstNode)>) {
    for child in &node.children {
        if child.kind == "age-view-entry" {
            if let (Ok(k), Ok(v)) = (child.role_node("key"), child.role_node("value")) {
                out.push((tree.text(k).to_owned(), v));
            }
        } else if !matches!(child.kind.as_str(), "age-view-element" | "age-view-compound-element") {
            collect_element_props(tree, child, out);
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppFunction {
    pub module: String,
    pub name: String,
    pub params: Vec<(String, String)>,
    pub result: String,
    pub span: [usize; 2],
    pub symbol: String,
    pub handler: bool,
    pub input_field: Option<String>,
    pub initializer: bool,
}

#[derive(Debug, Clone)]
pub struct AppProgram {
    /// Ordered field map: name -> (type, slot_str)
    pub fields: Vec<(String, String, String)>,
    pub field_idx: HashMap<String, usize>,
    pub static_data: HashSet<String>,
    pub no_action: bool,
    pub functions: Vec<AppFunction>,
    pub signatures: HashMap<String, usize>,
    pub inferred_messages: BTreeMap<String, Vec<String>>,
    pub unhandled: BTreeMap<String, Vec<String>>,
    pub strings: Vec<String>,
    pub string_ids: HashMap<String, usize>,
    pub canonical: HashSet<String>,
    pub floats: Vec<String>,
    pub float_ids: HashMap<String, usize>,
    pub units: Vec<String>,
    pub extra_host: Option<String>,
}

impl AppProgram {
    pub fn field_of(&self, name: &str) -> Result<(&str, &str), String> {
        let &i = self
            .field_idx
            .get(name)
            .ok_or_else(|| format!("aace.app_ir/unknown-field: {name}"))?;
        let (_, ref ty, ref slot) = self.fields[i];
        Ok((ty.as_str(), slot.as_str()))
    }

    fn intern_string(&mut self, text: &str) -> String {
        let id = if let Some(&idx) = self.string_ids.get(text) {
            idx
        } else {
            let idx = self.strings.len();
            self.strings.push(text.to_owned());
            self.string_ids.insert(text.to_owned(), idx);
            idx
        };
        let handle = if id == 0 {
            "0".to_owned()
        } else {
            format!("-{id}")
        };
        if text.len() == 1 && text.is_ascii() {
            self.canonical.insert(handle.clone());
        }
        handle
    }

    fn intern_float(&mut self, text: &str) -> String {
        let id = if let Some(&idx) = self.float_ids.get(text) {
            idx
        } else {
            let idx = self.floats.len();
            self.floats.push(text.to_owned());
            self.float_ids.insert(text.to_owned(), idx);
            idx
        };
        if id == 0 {
            "0".to_owned()
        } else {
            format!("-{id}")
        }
    }
}

struct FnSpec<'a> {
    #[allow(dead_code)]
    module: String,
    tree: &'a AstTree,
    body: &'a AstNode,
    func_idx: usize,
}

/// Lower a parsed non-Store AutoUI package (`desktop_program` in `aace_app_records.py`).
pub fn lower_desktop_program<'a>(
    trees: &'a BTreeMap<String, AstTree>,
    order: &[String],
    entry: &str,
    imports: &HashMap<String, HashMap<String, Vec<String>>>,
) -> Result<AppProgram, String> {
    let entry_tree = trees
        .get(entry)
        .ok_or_else(|| format!("aace.app_ir/missing-entry: {entry}"))?;
    let record_fields = entry_tree
        .walk()
        .iter()
        .any(|n| n.kind == "age-view-assign-viewdata-stmt");

    let mut prog = AppProgram {
        fields: Vec::new(),
        field_idx: HashMap::new(),
        static_data: HashSet::new(),
        no_action: false,
        functions: Vec::new(),
        signatures: HashMap::new(),
        inferred_messages: BTreeMap::new(),
        unhandled: BTreeMap::new(),
        strings: vec![String::new()],
        string_ids: HashMap::from([(String::new(), 0)]),
        canonical: HashSet::from(["0".to_owned()]),
        floats: Vec::new(),
        float_ids: HashMap::new(),
        units: Vec::new(),
        extra_host: if record_fields {
            Some(RECORD_EXTRA_HOST.to_owned())
        } else {
            None
        },
    };

    let mut messages: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut initial_fields: Vec<(&AstTree, &AstNode)> = Vec::new();
    let mut declared_handlers: Vec<(String, &AstTree, &AstNode)> = Vec::new();
    let mut fn_specs: Vec<FnSpec<'_>> = Vec::new();

    fn add_fn<'a>(
        prog: &mut AppProgram,
        fn_specs: &mut Vec<FnSpec<'a>>,
        module: String,
        name: String,
        params: Vec<(String, String)>,
        result: String,
        tree: &'a AstTree,
        body: &'a AstNode,
        handler: bool,
        input_field: Option<String>,
        initializer: bool,
    ) -> Result<(), String> {
        if prog.signatures.contains_key(&name) {
            return Err(format!("aace.app_ir/ambiguous-fn-or-handler: {name}"));
        }
        let idx = prog.functions.len();
        let sym = format!("au{idx}");
        prog.functions.push(AppFunction {
            module: module.clone(),
            name: name.clone(),
            params,
            result,
            span: [body.start, body.end],
            symbol: sym,
            handler,
            input_field,
            initializer,
        });
        prog.signatures.insert(name, idx);
        fn_specs.push(FnSpec {
            module,
            tree,
            body,
            func_idx: idx,
        });
        Ok(())
    }

    for mod_name in order {
        let Some(tree) = trees.get(mod_name) else {
            continue;
        };
        for t in tree.walk() {
            match t.kind.as_str() {
                "age-model-field" => {
                    let name = tree.text(t.role_node("field")?).to_owned();
                    if prog.field_idx.contains_key(&name) || prog.static_data.contains(&name) {
                        return Err(format!("aace.app_ir/duplicate-field: {name}"));
                    }
                    let has_data = !t.parts("age-view-data-lit").is_empty();
                    if has_data && !record_fields {
                        prog.static_data.insert(name);
                        continue;
                    }
                    initial_fields.push((tree, t));
                    let ty = if has_data {
                        "records".to_owned()
                    } else {
                        scalar_type(tree.text(t.role_node("ty")?))
                    };
                    let slot = prog.fields.len().to_string();
                    let fidx = prog.fields.len();
                    prog.fields.push((name.clone(), ty, slot));
                    prog.field_idx.insert(name, fidx);
                }
                "age-msg-variant" => {
                    let name = tree.text(t.role_node("name")?).to_owned();
                    if messages.contains_key(&name) || name.starts_with("__") {
                        return Err(format!("aace.app_ir/duplicate-or-reserved-msg: {name}"));
                    }
                    messages.insert(name, message_types(tree, t));
                }
                "fn-tail" => {
                    let mut params = Vec::new();
                    for ps in t.parts("params") {
                        for p in ps.walk() {
                            if p.kind == "param" {
                                let pn = tree.text(p.role_node("name")?).to_owned();
                                let pt = scalar_type(tree.text(p.role_node("ty")?));
                                params.push((pn, pt));
                            }
                        }
                    }
                    let fname = tree.text(t.role_node("name")?).to_owned();
                    let fty = scalar_type(tree.text(t.role_node("ty")?));
                    let fbody = t.role_node("body")?;
                    add_fn(
                        &mut prog,
                        &mut fn_specs,
                        mod_name.clone(),
                        fname,
                        params,
                        fty,
                        tree,
                        fbody,
                        false,
                        None,
                        false,
                    )?;
                }
                "age-on-widget-handler" => {
                    declared_handlers.push((mod_name.clone(), tree, t));
                }
                _ => {}
            }
        }
    }

    for (mod_name, tree, t) in declared_handlers {
        let name = tree.text(t.role_node("msg")?).to_owned();
        if !messages.contains_key(&name) {
            if name.starts_with("__") {
                return Err(format!("aace.app_ir/reserved-handler: {name}"));
            }
            prog.inferred_messages.insert(name.clone(), Vec::new());
        }
        let expected_types = messages.get(&name).cloned().unwrap_or_default();
        let mut params = Vec::new();
        for group in t.parts("age-on-handler-params") {
            let mut plist: Vec<&AstNode> = vec![group];
            plist.extend(group.parts("age-on-handler-param-tail"));
            for (i, param) in plist.into_iter().enumerate() {
                if i >= expected_types.len() {
                    return Err(format!("aace.app_ir/msg-payload-mismatch: {name}"));
                }
                let ty = if let Ok(ann) = param.role_node("param_ann") {
                    scalar_type(tree.text(ann))
                } else {
                    expected_types[i].clone()
                };
                let pn = tree.text(param.role_node("param")?).to_owned();
                params.push((pn, ty));
            }
        }
        let actual_tys: Vec<String> = params.iter().map(|(_, t)| t.clone()).collect();
        if actual_tys != expected_types {
            return Err(format!("aace.app_ir/msg-payload-mismatch: {name}"));
        }
        add_fn(
            &mut prog,
            &mut fn_specs,
            mod_name,
            name,
            params,
            "int".to_owned(),
            tree,
            t,
            true,
            None,
            false,
        )?;
    }

    let implemented: HashSet<String> = prog
        .functions
        .iter()
        .filter(|f| f.handler)
        .map(|f| f.name.clone())
        .collect();
    for (mname, margs) in &messages {
        if !implemented.contains(mname) {
            prog.unhandled.insert(mname.clone(), margs.clone());
        }
    }

    // Inline button/input/textarea events from entry widget view
    let mut clicks = 0usize;
    for t in entry_tree.walk() {
        if t.kind != "age-view-element" {
            continue;
        }
        let tag = entry_tree.text(t.children[0].role_node("tag")?);
        if !matches!(tag, "input" | "textarea" | "button") {
            continue;
        }
        let mut prop_list = Vec::new();
        collect_element_props(entry_tree, t, &mut prop_list);
        let props: HashMap<String, &AstNode> = prop_list.into_iter().collect();
        let key = if tag == "button" { "onclick" } else { "oninput" };
        let mut callback = props.get(key).copied();
        if let Some(cb) = callback {
            if cb.parts("age-inline-lambda").is_empty() {
                continue;
            }
            let lam = cb.one(Some("age-inline-lambda"), None)?;
            let head_kinds: Vec<&str> = lam.children.iter().take(3).map(|n| n.kind.as_str()).collect();
            if head_kinds != ["lparen", "rparen", "fat-arrow"] {
                return Err("aace.app_ir/expected-parameterless-lambda".to_owned());
            }
            callback = Some(lam);
        }
        if tag == "button" {
            if let Some(cb) = callback {
                let cname = format!("__Click{clicks}");
                clicks += 1;
                add_fn(
                    &mut prog,
                    &mut fn_specs,
                    entry.to_owned(),
                    cname,
                    Vec::new(),
                    "int".to_owned(),
                    entry_tree,
                    cb,
                    true,
                    None,
                    false,
                )?;
            } else {
                prog.no_action = true;
            }
            continue;
        }
        let mut val_node = *props
            .get("value")
            .ok_or_else(|| "aace.app_ir/missing-input-binding".to_owned())?;
        while val_node.children.len() == 1 {
            val_node = &val_node.children[0];
        }
        if val_node.kind != "leading-dot" {
            return Err("aace.app_ir/input-must-bind-field".to_owned());
        }
        let field = entry_tree.text(val_node.role_node("member")?).to_owned();
        let (ty, _) = prog.field_of(&field)?;
        let ty = ty.to_owned();
        if !matches!(ty.as_str(), "str" | "float" | "int") {
            return Err(format!("aace.app_ir/unsupported-input-ty: {ty}"));
        }
        add_fn(
            &mut prog,
            &mut fn_specs,
            entry.to_owned(),
            format!("__Input_{field}"),
            vec![(String::new(), ty)],
            "int".to_owned(),
            entry_tree,
            callback.unwrap_or(t),
            true,
            Some(field),
            false,
        )?;
    }

    if !prog.functions.iter().any(|f| f.handler)
        && (!prog.fields.is_empty() || !prog.static_data.is_empty() || prog.functions.is_empty())
    {
        add_fn(
            &mut prog,
            &mut fn_specs,
            entry.to_owned(),
            "__init_fields".to_owned(),
            Vec::new(),
            "int".to_owned(),
            entry_tree,
            &entry_tree.root,
            true,
            None,
            true,
        )?;
    }

    // Lower each function to scalar AACE Auto IR
    let mut units = Vec::with_capacity(fn_specs.len());
    for spec in &fn_specs {
        let mut lowerer = Lowerer {
            p: &mut prog,
            imports,
            initial_fields: &initial_fields,
            tree: spec.tree,
            func_idx: spec.func_idx,
            body_node: spec.body,
            env: HashMap::new(),
            count: 0,
            hoisted_len: HashMap::new(),
        };
        units.push(lowerer.emit()?);
    }
    prog.units = units;
    for d in b'0'..=b'9' {
        let s = (d as char).to_string();
        if !prog.string_ids.contains_key(&s) {
            let idx = prog.strings.len();
            prog.strings.push(s.clone());
            prog.string_ids.insert(s, idx);
        }
    }
    Ok(prog)
}

struct Lowerer<'a, 'b> {
    p: &'b mut AppProgram,
    imports: &'a HashMap<String, HashMap<String, Vec<String>>>,
    initial_fields: &'a [(&'a AstTree, &'a AstNode)],
    tree: &'a AstTree,
    func_idx: usize,
    body_node: &'a AstNode,
    env: HashMap<String, (String, String)>,
    count: usize,
    hoisted_len: HashMap<String, String>,
}

impl<'a, 'b> Lowerer<'a, 'b> {
    fn fn_meta(&self) -> AppFunction {
        self.p.functions[self.func_idx].clone()
    }

    fn bind(&mut self, name: &str, ty: &str) -> String {
        let label = format!("v{}", self.count);
        self.count += 1;
        self.env.insert(name.to_owned(), (ty.to_owned(), label.clone()));
        label
    }

    fn plan_len_hoists(&mut self) -> String {
        let f = self.fn_meta();
        if f.handler || f.initializer || f.input_field.is_some() {
            return String::new();
        }
        let str_params: Vec<(String, String)> = f
            .params
            .iter()
            .filter(|(_, t)| t == "str")
            .filter_map(|(n, _)| self.env.get(n).map(|(_, loc)| (n.clone(), loc.clone())))
            .collect();
        if str_params.is_empty() {
            return String::new();
        }
        let mut assigned: HashSet<String> = HashSet::new();
        for n in self.body_node.walk() {
            if n.kind == "assign-stmt" {
                if let Ok(nm) = n.role_node("name") {
                    assigned.insert(self.tree.text(nm).to_owned());
                }
            } else if n.kind == "age-on-assign" {
                if let Ok(fm) = n.role_node("field") {
                    assigned.insert(self.tree.text(fm).to_owned());
                }
            }
        }
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut loc_map: Vec<(String, String)> = Vec::new();
        for (n, loc) in str_params {
            if !assigned.contains(&n) {
                counts.insert(n.clone(), 0);
                loc_map.push((n, loc));
            }
        }
        if counts.is_empty() {
            return String::new();
        }
        let mut in_loop: HashSet<String> = HashSet::new();
        fn walk_len(
            tree: &AstTree,
            node: &AstNode,
            loop_depth: usize,
            counts: &mut HashMap<String, usize>,
            in_loop: &mut HashSet<String>,
        ) {
            let ld = loop_depth + usize::from(node.kind == "while-stmt");
            if node.kind == "call" && !node.children.is_empty() {
                let txt = tree.text(&node.children[0]);
                if let Some(base) = txt.strip_suffix(".len") {
                    if let Some(cnt) = counts.get_mut(base) {
                        if !node.parts("args").iter().any(|g| !g.children.is_empty()) {
                            *cnt += 1;
                            if ld > 0 {
                                in_loop.insert(base.to_owned());
                            }
                        }
                    }
                }
            }
            for ch in &node.children {
                walk_len(tree, ch, ld, counts, in_loop);
            }
        }
        walk_len(self.tree, self.body_node, 0, &mut counts, &mut in_loop);

        let mut prelude = String::new();
        for (name, loc) in loc_map {
            if counts.get(&name).copied().unwrap_or(0) >= 2 || in_loop.contains(&name) {
                let label = format!("v{}", self.count);
                self.count += 1;
                self.hoisted_len.insert(loc.clone(), label.clone());
                prelude.push_str(&format!("var {label} = {}\n", api(7, &[&loc])));
            }
        }
        prelude
    }

    fn emit(&mut self) -> Result<String, String> {
        let f = self.fn_meta();
        let params: Vec<String> = f
            .params
            .iter()
            .map(|(n, t)| format!("{} int", self.bind(n, t)))
            .collect();
        let hoists = self.plan_len_hoists();
        let mut body = hoists;
        if f.initializer {
            for &(ftree, fnode) in self.initial_fields {
                let fname = ftree.text(fnode.role_node("field")?).to_owned();
                let (ty, slot) = {
                    let (t, s) = self.p.field_of(&fname)?;
                    (t.to_owned(), s.to_owned())
                };
                let init_node = fnode.role_node("init")?;
                let prev_tree = self.tree;
                self.tree = ftree;
                let init_val = self.typed_expr(init_node, &ty)?;
                self.tree = prev_tree;
                body.push_str(&api(2, &[&slot, &init_val]));
                body.push('\n');
            }
        } else if let Some(ref field) = f.input_field {
            let slot = self.p.field_of(field)?.1.to_owned();
            body.push_str(&api(2, &[&slot, "v0"]));
            body.push('\n');
            if self.body_node.kind == "age-inline-lambda" {
                body.push_str(&self.block(self.body_node)?);
            }
        } else {
            body.push_str(&self.block(self.body_node)?);
        }

        let re_impure = Regex::new(r"\bahost\((?:2|12|14|16|71|72|75|76),").unwrap();
        let re_au = Regex::new(r"\bau(\d+)\(").unwrap();
        let fn_count = self.p.functions.len();
        let pure_leaf = !f.handler
            && !f.initializer
            && f.input_field.is_none()
            && !body.contains("for (")
            && !re_impure.is_match(&body)
            && re_au
                .captures_iter(&body)
                .all(|c| c[1].parse::<usize>().unwrap_or(0) >= fn_count);
        let guard = if pure_leaf {
            ""
        } else {
            "if (ahost(51, 0, 0, 0) != 0) { return 0 }\n"
        };
        let end = if f.handler { "return 0\n" } else { "" };
        Ok(format!(
            "fn {}({}) int {{\n{guard}{body}{end}}}\n",
            f.symbol,
            params.join(", ")
        ))
    }

    fn block(&mut self, t: &'a AstNode) -> Result<String, String> {
        let outer = self.env.clone();
        let mut out = String::new();
        for node in &t.children {
            if matches!(
                node.kind.as_str(),
                "stmt" | "age-on-widget-stmt" | "age-on-branch-stmt" | "age-view-stmt"
            ) {
                out.push_str(&self.stmt(&node.children[0])?);
            } else if !matches!(
                node.kind.as_str(),
                "lbrace"
                    | "rbrace"
                    | "semi"
                    | "age-on-else"
                    | "if"
                    | "if-cond"
                    | "else"
                    | "dot"
                    | "ident"
                    | "age-on-handler-params"
                    | "arrow"
                    | "lparen"
                    | "rparen"
                    | "fat-arrow"
            ) {
                return Err(format!(
                    "aace.app_ir/unexpected-block-elem: {} @ {}..{}",
                    node.kind, node.start, node.end
                ));
            }
        }
        self.env = outer;
        Ok(out)
    }

    fn stmt(&mut self, t: &'a AstNode) -> Result<String, String> {
        let mut t = t;
        if t.kind == "age-on-let" {
            t = t
                .walk()
                .into_iter()
                .find(|n| n.kind == "age-on-let-tail")
                .ok_or_else(|| "aace.app_ir/missing-let-tail".to_owned())?;
        }
        match t.kind.as_str() {
            "age-view-assign-viewdata-stmt" => self.lower_viewdata_assign(t),
            "age-on-for" => {
                let (ty, source) = self.expr(t.role_node("iter")?)?;
                let elem_ty = ty
                    .strip_prefix("List<")
                    .and_then(|s| s.strip_suffix('>'))
                    .ok_or_else(|| format!("aace.app_ir/for-expected-list: {ty}"))?
                    .to_owned();
                let outer = self.env.clone();
                let items = self.bind("$items", &ty);
                let index = self.bind("$index", "int");
                let elem_name = self.tree.text(t.role_node("name")?).to_owned();
                let elem = self.bind(&elem_name, &elem_ty);
                let mut body = String::new();
                for c in &t.children {
                    if c.kind == "age-on-branch-stmt" {
                        body.push_str(&self.stmt(&c.children[0])?);
                    }
                }
                self.env = outer;
                let step = self.int_op("+", &index, "1");
                Ok(format!(
                    "var {items} = {source}\nvar {index} = 0\nfor (ahost(51, 0, 0, 0) == 0 && ({index} < {})) {{\nvar {elem} = {}\n{body}{index} = {step}\n}}\n",
                    api(73, &[&items]),
                    api(74, &[&items, &index])
                ))
            }
            "age-on-push" => {
                let recv = self.tree.text(t.role_node("receiver")?).to_owned();
                let method = self.tree.text(t.role_node("method")?);
                let (ty, obj) = self
                    .env
                    .get(&recv)
                    .cloned()
                    .ok_or_else(|| format!("aace.app_ir/unknown-push-recv: {recv}"))?;
                let elem = ty
                    .strip_prefix("List<")
                    .and_then(|s| s.strip_suffix('>'))
                    .ok_or_else(|| format!("aace.app_ir/push-expected-list: {ty}"))?
                    .to_owned();
                if method != "push" {
                    return Err(format!("aace.app_ir/expected-push: {method}"));
                }
                let arg = self.typed_expr(t.role_node("arg")?, &elem)?;
                Ok(format!("{}\n", api(71, &[&obj, &arg])))
            }
            "if-stmt" | "age-on-if" | "age-view-if-stmt" | "while-stmt" => {
                let cond = self.condition(t.role_node("cond")?, None)?;
                if t.kind == "while-stmt" {
                    let gv = format!("v{}", self.count);
                    self.count += 1;
                    let lbody = self.block(t.role_node("body")?)?;
                    return Ok(format!(
                        "var {gv} = 16\nfor ({cond}) {{\nif ({gv} == 0) {{\nif (ahost(51, 0, 0, 0) != 0) {{ break }}\n{gv} = 16\n}}\n{gv} = {gv} - 1\n{lbody}}}\n"
                    ));
                }
                let content = if t.kind == "if-stmt" {
                    self.block(t.role_node("then")?)?
                } else {
                    self.block(t)?
                };
                let mut result = format!("if ({cond}) {{\n{content}}}");
                let mut elses = t.parts("else-block");
                elses.extend(t.parts("age-on-else"));
                for c in elses {
                    let branch = if t.kind == "if-stmt" && !c.parts("if-stmt").is_empty() {
                        self.stmt(c.one(Some("if-stmt"), None)?)?
                    } else if c.kind == "age-on-else" && !c.parts("age-on-if").is_empty() {
                        self.stmt(c.one(Some("age-on-if"), None)?)?
                    } else if t.kind == "if-stmt" {
                        self.block(c.one(Some("block"), None)?)?
                    } else {
                        self.block(c)?
                    };
                    result.push_str(&format!(" else {{\n{branch}}}"));
                }
                result.push('\n');
                Ok(result)
            }
            "return-stmt" => {
                let res_ty = self.fn_meta().result;
                let v = self.typed_expr(t.role_node("value")?, &res_ty)?;
                Ok(format!("return {v}\n"))
            }
            "break" => Ok("break\n".to_owned()),
            "expr-stmt" => {
                let (_, v) = self.expr(t.role_node("value")?)?;
                Ok(format!("{v}\n"))
            }
            "age-view-call-stmt" => {
                let (_, v) = self.expr(t.role_node("call")?)?;
                Ok(format!("{v}\n"))
            }
            "var-stmt" | "age-on-var" | "age-on-let-tail" => {
                let val_node = t.role_node("value")?;
                let ann_ty = t
                    .role_node("ann")
                    .ok()
                    .map(|n| scalar_type(self.tree.text(n)));
                let (ty, rhs) = match ann_ty {
                    None => {
                        let (ty, rhs) = self.expr(val_node)?;
                        if ty == "unit" {
                            return Err("aace.app_ir/unit-initializer".to_owned());
                        }
                        (ty, rhs)
                    }
                    Some(ty) if ty.starts_with("List<") && self.tree.text(val_node).trim() == "[]" => {
                        (ty, api(70, &[]))
                    }
                    Some(ty) => {
                        let rhs = self.typed_expr(val_node, &ty)?;
                        (ty, rhs)
                    }
                };
                let name = self.tree.text(t.role_node("name")?).to_owned();
                let var = self.bind(&name, &ty);
                Ok(format!("var {var} = {rhs}\n"))
            }
            "assign-stmt" | "age-on-assign" | "age-view-assign-stmt" => {
                let plain = t.kind == "assign-stmt";
                let is_field = t.kind == "age-view-assign-stmt";
                let name = self
                    .tree
                    .text(t.role_node(if plain { "name" } else { "field" })?)
                    .to_owned();
                if is_field && self.p.static_data.contains(&name) {
                    return Err(format!("aace.app_ir/assign-static-data: {name}"));
                }
                let (ty, loc) = if is_field {
                    let (t, s) = self.p.field_of(&name)?;
                    (t.to_owned(), s.to_owned())
                } else {
                    self.env
                        .get(&name)
                        .cloned()
                        .ok_or_else(|| format!("aace.app_ir/unknown-local: {name}"))?
                };
                let rhs_node = t.role_node(if plain { "value" } else { "rhs" })?;
                let mut rhs = self.typed_expr(rhs_node, &ty)?;
                if !plain {
                    let op = self.tree.text(t.role_node("op")?);
                    if op != "=" {
                        let base_op = op
                            .strip_suffix('=')
                            .filter(|o| matches!(*o, "+" | "-" | "*" | "/" | "%"))
                            .ok_or_else(|| format!("aace.app_ir/unknown-assign-op: {op}"))?;
                        let lhs = if is_field {
                            api(1, &[&loc])
                        } else {
                            loc.clone()
                        };
                        rhs = self.binary(&ty, &lhs, base_op, &rhs)?.1;
                    }
                }
                if is_field {
                    Ok(format!("{}\n", api(2, &[&loc, &rhs])))
                } else {
                    Ok(format!("{loc} = {rhs}\n"))
                }
            }
            other => Err(format!("aace.app_ir/unknown-stmt: {other}")),
        }
    }

    fn lower_viewdata_assign(&mut self, t: &'a AstNode) -> Result<String, String> {
        let name = self.tree.text(t.role_node("field")?).to_owned();
        let op = self.tree.text(t.role_node("op")?);
        let (fty, slot) = {
            let (ty, s) = self.p.field_of(&name)?;
            (ty.to_owned(), s.to_owned())
        };
        if fty != "records" || op != "=" {
            return Err(format!("aace.app_ir/expected-records-assign: {name}"));
        }
        let &(init_tree, init_node) = self
            .initial_fields
            .iter()
            .find(|(ft, fn_)| fn_.role_node("field").is_ok_and(|f| ft.text(f) == name))
            .ok_or_else(|| format!("aace.app_ir/missing-records-init: {name}"))?;
        let first_row = init_node
            .walk()
            .into_iter()
            .find(|n| n.kind == "age-view-data-record")
            .ok_or_else(|| "aace.app_ir/empty-records-init".to_owned())?;
        let mut schema: Vec<(String, String)> = Vec::new();
        for f in first_row.parts("age-view-data-field") {
            let k = init_tree.text(f.role_node("key")?).to_owned();
            let vraw = init_tree.text(f.role_node("value")?);
            let v: Value = serde_json::from_str(vraw)
                .map_err(|e| format!("aace.app_ir/bad-record-lit {vraw}: {e}"))?;
            let ty = match v {
                Value::String(_) => "str",
                Value::Bool(_) => "bool",
                Value::Number(_) => "int",
                _ => return Err("aace.app_ir/unsupported-record-col-ty".to_owned()),
            };
            schema.push((k, ty.to_owned()));
        }
        let schema_map: HashMap<String, String> = schema.iter().cloned().collect();

        let mut segments: Vec<String> = Vec::new();
        let mut text = "[".to_owned();
        let rec_rows: Vec<&AstNode> = t
            .walk()
            .into_iter()
            .filter(|n| n.kind == "age-view-data-record")
            .collect();
        for (i, row) in rec_rows.into_iter().enumerate() {
            text.push_str(if i > 0 { ",{" } else { "{" });
            let rfields = row.parts("age-view-data-field");
            if rfields.len() != schema.len() {
                return Err("aace.app_ir/record-key-count-mismatch".to_owned());
            }
            for (j, rf) in rfields.into_iter().enumerate() {
                let k = self.tree.text(rf.role_node("key")?).to_owned();
                let vnode = rf.role_node("value")?;
                let ty = schema_map
                    .get(&k)
                    .ok_or_else(|| format!("aace.app_ir/unexpected-record-key: {k}"))?
                    .clone();
                if j > 0 {
                    text.push(',');
                }
                text.push_str(&rust_quote(&k));
                text.push(':');
                let code = self.typed_expr(&vnode.children[0], &ty)?;
                if let Ok(lit) = serde_json::from_str::<Value>(self.tree.text(vnode)) {
                    text.push_str(&serde_json::to_string(&lit).unwrap());
                } else {
                    segments.push(self.p.intern_string(&text));
                    text.clear();
                    let enc_op = match ty.as_str() {
                        "str" => 53,
                        "bool" => 54,
                        _ => 8,
                    };
                    segments.push(api(enc_op, &[&code]));
                }
            }
            text.push('}');
        }
        text.push(']');
        segments.push(self.p.intern_string(&text));

        let var = self.bind("#records", "str");
        let mut lines = vec![format!("var {var} = {}", segments[0])];
        for seg in &segments[1..] {
            lines.push(format!("{var} = {}", api(5, &[&var, seg])));
        }
        lines.push(api(2, &[&slot, &var]));
        Ok(lines.join("\n") + "\n")
    }

    fn condition(&mut self, t: &'a AstNode, parent: Option<&str>) -> Result<String, String> {
        if matches!(t.kind.as_str(), "if-cond" | "condition-expr" | "expr") {
            return self.condition(&t.children[0], parent);
        }
        if matches!(t.kind.as_str(), "oror" | "andand") {
            let op = op_symbol(&t.kind).unwrap();
            let lhs = self.condition(&t.children[0], Some(op))?;
            let rhs = self.condition(&t.children[2], Some(op))?;
            let v = format!("{lhs} {op} {rhs}");
            return Ok(if parent.is_some_and(|p| p != op) {
                format!("({v})")
            } else {
                v
            });
        }
        let val = self.typed_expr(t, "bool")?;
        if val.starts_with("abit(")
            && val.ends_with(')')
            && !val.contains("&&")
            && !val.contains("||")
        {
            return Ok(val[5..val.len() - 1].to_owned());
        }
        Ok(format!("{val} == 1"))
    }

    fn typed_expr(&mut self, t: &'a AstNode, expected: &str) -> Result<String, String> {
        let (actual, code) = self.expr(t)?;
        if actual != expected {
            return Err(format!(
                "aace.app_ir/type-mismatch: expected {expected}, found {actual} in {:?}",
                &self.tree.text(t)[..self.tree.text(t).len().min(100)]
            ));
        }
        Ok(code)
    }

    fn expr(&mut self, t: &'a AstNode) -> Result<(String, String), String> {
        let k = t.kind.as_str();
        let c = &t.children;
        match k {
            "age-format-string" => {
                if self.tree.text(t.role_node("prefix")?) != "f" {
                    return Err("aace.app_ir/unsupported-format-prefix".to_owned());
                }
                let raw_q = self.tree.text(t.role_node("quoted")?);
                let text: String = serde_json::from_str(raw_q)
                    .map_err(|e| format!("aace.app_ir/bad-fstring: {e}"))?;
                let re_interp = Regex::new(r"\$\{(\.?[a-zA-Z_]\w*)\}").unwrap();
                let mut values: Vec<String> = Vec::new();
                let mut last = 0usize;
                for cap in re_interp.captures_iter(&text) {
                    let m = cap.get(0).unwrap();
                    let lit = &text[last..m.start()];
                    if lit.contains("${") {
                        return Err("aace.app_ir/invalid-interpolation".to_owned());
                    }
                    if !lit.is_empty() {
                        values.push(self.p.intern_string(lit));
                    }
                    let var_name = &cap[1];
                    let (ty, mut obj) = if let Some(fname) = var_name.strip_prefix('.') {
                        let (t, s) = self.p.field_of(fname)?;
                        (t.to_owned(), api(1, &[s]))
                    } else {
                        self.env
                            .get(var_name)
                            .cloned()
                            .ok_or_else(|| format!("aace.app_ir/unknown-fstr-var: {var_name}"))?
                    };
                    if ty == "int" {
                        obj = api(8, &[&obj]);
                    } else if ty == "float" {
                        obj = api(9, &[&obj]);
                    } else if ty != "str" {
                        return Err(format!("aace.app_ir/unsupported-fstr-ty: {ty}"));
                    }
                    values.push(obj);
                    last = m.end();
                }
                let tail = &text[last..];
                if tail.contains("${") {
                    return Err("aace.app_ir/invalid-interpolation".to_owned());
                }
                if !tail.is_empty() {
                    values.push(self.p.intern_string(tail));
                }
                let mut res = values.first().cloned().unwrap_or_else(|| "0".to_owned());
                for v in values.iter().skip(1) {
                    res = api(5, &[&res, v]);
                }
                Ok(("str".to_owned(), res))
            }
            "call" => self.lower_call(t),
            "int-literal" => {
                let n: i64 = self
                    .tree
                    .text(t)
                    .parse()
                    .map_err(|e| format!("aace.app_ir/bad-int: {e}"))?;
                Ok(("int".to_owned(), n.to_string()))
            }
            "str-lit" => {
                let s: String = serde_json::from_str(self.tree.text(t))
                    .map_err(|e| format!("aace.app_ir/bad-str: {e}"))?;
                Ok(("str".to_owned(), self.p.intern_string(&s)))
            }
            "affix-num" => Ok(("float".to_owned(), self.p.intern_float(self.tree.text(t)))),
            "true-kw" => Ok(("bool".to_owned(), "1".to_owned())),
            "false-kw" => Ok(("bool".to_owned(), "0".to_owned())),
            "ident" => {
                let n = self.tree.text(t);
                self.env
                    .get(n)
                    .cloned()
                    .ok_or_else(|| format!("aace.app_ir/unknown-ident: {n}"))
            }
            "leading-dot" => {
                let member = self.tree.text(t.role_node("member")?);
                let (ty, slot) = self.p.field_of(member)?;
                Ok((ty.to_owned(), api(1, &[slot])))
            }
            "condition-postfix" | "postfix-expr" if c.len() > 1 => {
                let base = self.expr(&c[0])?;
                self.postfix(base, &c[1..])
            }
            _ => {
                if c.len() == 1 {
                    return self.expr(&c[0]);
                }
                if c.len() == 3 && c[0].kind == "lparen" {
                    return self.expr(&c[1]);
                }
                if c.len() == 2 && matches!(c[0].kind.as_str(), "bang" | "minus") {
                    let v = self.expr(&c[1])?;
                    return self.neg(&c[0].kind, v);
                }
                if let Some(op) = op_symbol(k) {
                    if c.len() == 3 {
                        if matches!(k, "andand" | "oror") {
                            let cond = self.condition(t, None)?;
                            return Ok(("bool".to_owned(), format!("abit({cond})")));
                        }
                        let (ty, lhs) = self.expr(&c[0])?;
                        let rhs = self.typed_expr(&c[2], &ty)?;
                        return self.binary(&ty, &lhs, op, &rhs);
                    }
                }
                Err(format!(
                    "aace.app_ir/unknown-expr: {k} ({})",
                    self.tree.text(t)
                ))
            }
        }
    }

    fn postfix(&mut self, mut value: (String, String), steps: &'a [AstNode]) -> Result<(String, String), String> {
        for step in steps {
            let (ty, obj) = value;
            if let Some(elem) = ty.strip_prefix("List<").and_then(|s| s.strip_suffix('>')) {
                if let Ok(idx_node) = step.role_node("index") {
                    let idx = self.typed_expr(idx_node, "int")?;
                    value = (elem.to_owned(), api(74, &[&obj, &idx]));
                    continue;
                }
            }
            return Err(format!("aace.app_ir/unsupported-postfix on {ty}"));
        }
        Ok(value)
    }

    fn split_ahost5(expr: &str) -> Option<(String, String)> {
        let inner = expr.strip_prefix("ahost(5, ")?.strip_suffix(", 0)")?;
        let mut depth = 0i32;
        let mut split_at = None;
        for (i, ch) in inner.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    if split_at.is_some() {
                        return None;
                    }
                    split_at = Some(i);
                }
                _ => {}
            }
        }
        let pos = split_at?;
        Some((inner[..pos].trim().to_owned(), inner[pos + 1..].trim().to_owned()))
    }

    fn binary(&mut self, ty: &str, lhs: &str, op: &str, rhs: &str) -> Result<(String, String), String> {
        if ty == "str" && op == "+" {
            if let Some((a, b)) = Self::split_ahost5(lhs) {
                return Ok(("str".to_owned(), api(84, &[&a, &b, rhs])));
            }
            return Ok(("str".to_owned(), api(5, &[lhs, rhs])));
        }
        if let Some(cmp_idx) = COMPARE_OPS.iter().position(|&c| c == op) {
            if ty == "str"
                && matches!(op, "==" | "!=")
                && (self.p.canonical.contains(lhs) || self.p.canonical.contains(rhs))
            {
                return Ok(("bool".to_owned(), format!("abit({lhs} {op} {rhs})")));
            }
            if ty == "str" || ty == "float" {
                let base = if ty == "str" { 20 } else { 30 };
                return Ok(("bool".to_owned(), api(base + cmp_idx as i32, &[lhs, rhs])));
            }
            return Ok(("bool".to_owned(), format!("abit({lhs} {op} {rhs})")));
        }
        if ty == "float" {
            let idx = "+-*/%".find(op).ok_or_else(|| format!("bad float op {op}"))?;
            return Ok(("float".to_owned(), api(40 + idx as i32, &[lhs, rhs])));
        }
        if ty == "int" {
            return Ok(("int".to_owned(), self.int_op(op, lhs, rhs)));
        }
        Err(format!("aace.app_ir/invalid-op: {ty} {op}"))
    }

    fn int_op(&self, op: &str, lhs: &str, rhs: &str) -> String {
        if matches!(op, "/" | "%") {
            if let Ok(n) = rhs.parse::<i64>() {
                if n > 0 && n <= 2_147_483_647 && rhs.bytes().all(|b| b.is_ascii_digit()) {
                    return format!("({lhs} {op} {rhs})");
                }
            }
        }
        if (rhs == "0" && matches!(op, "+" | "-")) || (rhs == "1" && op == "*") {
            return lhs.to_owned();
        }
        let offset = "+-*/%".find(op).unwrap();
        let idx = self.p.functions.len() + offset;
        format!("au{idx}({lhs}, {rhs})")
    }

    fn neg(&self, op: &str, value: (String, String)) -> Result<(String, String), String> {
        let (ty, x) = value;
        if op == "bang" && ty == "bool" {
            return Ok((ty, format!("(1 - {x})")));
        }
        if op == "minus" && ty == "float" {
            return Ok((ty, api(45, &[&x])));
        }
        if op == "minus" && ty == "int" {
            return Ok((ty, self.int_op("-", "0", &x)));
        }
        Err(format!("aace.app_ir/invalid-prefix: {op} on {ty}"))
    }

    fn unwrap_single(mut n: &'a AstNode) -> &'a AstNode {
        while n.children.len() == 1 {
            n = &n.children[0];
        }
        n
    }

    fn is_unit_slice(&self, a_node: &'a AstNode, b_node: &'a AstNode) -> bool {
        let a = Self::unwrap_single(a_node);
        let b = Self::unwrap_single(b_node);
        if matches!(a.kind.as_str(), "int-literal" | "int-lit")
            && matches!(b.kind.as_str(), "int-literal" | "int-lit")
        {
            if let (Ok(av), Ok(bv)) = (self.tree.text(a).parse::<i64>(), self.tree.text(b).parse::<i64>()) {
                return bv == av + 1;
            }
        }
        if a.kind == "ident" && b.kind == "plus" && b.children.len() == 3 {
            let bl = Self::unwrap_single(&b.children[0]);
            let br = Self::unwrap_single(&b.children[2]);
            if bl.kind == "ident"
                && self.tree.text(bl) == self.tree.text(a)
                && matches!(br.kind.as_str(), "int-literal" | "int-lit")
                && self.tree.text(br).parse::<i64>() == Ok(1)
            {
                return true;
            }
        }
        false
    }

    fn lower_call(&mut self, t: &'a AstNode) -> Result<(String, String), String> {
        let mut target = &t.children[0];
        let mut prefix: Vec<&str> = Vec::new();
        while target.children.len() == 2 && matches!(target.children[0].kind.as_str(), "bang" | "minus") {
            prefix.push(target.children[0].kind.as_str());
            target = &target.children[1];
        }
        let mut raw_args: Vec<&AstNode> = Vec::new();
        for group in t.parts("args") {
            for arg in &group.children {
                if arg.kind == "arg-tail" {
                    raw_args.push(arg.one(Some("arg"), None)?);
                } else {
                    raw_args.push(arg);
                }
            }
        }

        // Fuse s.slice(idx, idx + 1) -> ahost(83, obj, idx, 0)
        if self.tree.text(target).ends_with(".slice")
            && raw_args.len() == 2
            && self.is_unit_slice(raw_args[0], raw_args[1])
        {
            let mut t2 = target;
            while t2.children.len() == 1 {
                t2 = &t2.children[0];
            }
            if t2.children.len() >= 2 {
                let base = self.expr(&t2.children[0])?;
                let (ty, obj) = self.postfix(base, &t2.children[1..t2.children.len() - 1])?;
                if ty == "str" {
                    let idx_val = self.typed_expr(raw_args[0], "int")?;
                    let mut val = ("str".to_owned(), api(83, &[&obj, &idx_val]));
                    for p in prefix.into_iter().rev() {
                        val = self.neg(p, val)?;
                    }
                    return Ok(val);
                }
            }
        }

        let mut args = Vec::with_capacity(raw_args.len());
        for a in raw_args {
            args.push(self.expr(a)?);
        }
        let mut val = self.invoke(target, &args)?;
        for p in prefix.into_iter().rev() {
            val = self.neg(p, val)?;
        }
        Ok(val)
    }

    fn invoke(&mut self, mut target: &'a AstNode, args: &[(String, String)]) -> Result<(String, String), String> {
        let name = self.tree.text(target).to_owned();
        if name == "Time.now_sec" && args.is_empty() {
            return Ok(("int".to_owned(), api(77, &[])));
        }
        if name.ends_with(".contains") && args.len() == 1 {
            let mut t2 = target;
            while t2.children.len() == 1 {
                t2 = &t2.children[0];
            }
            let base = self.expr(&t2.children[0])?;
            let (ty, obj) = self.postfix(base, &t2.children[1..t2.children.len() - 1])?;
            if ty != "str" || args[0].0 != "str" {
                return Err("aace.app_ir/contains-expected-str".to_owned());
            }
            return Ok(("bool".to_owned(), api(78, &[&obj, &args[0].1])));
        }

        if let Some(&fidx) = self.p.signatures.get(&name) {
            let callee = self.p.functions[fidx].clone();
            let cur_mod = self.fn_meta().module;
            if callee.module != cur_mod {
                let ok = self
                    .imports
                    .get(&cur_mod)
                    .and_then(|m| m.get(&callee.module))
                    .is_some_and(|v| v.contains(&name));
                if !ok {
                    return Err(format!("aace.app_ir/missing-import: {}.{}", callee.module, name));
                }
            }
            if callee.handler || callee.params.len() != args.len() {
                return Err(format!("aace.app_ir/invalid-call: {name}"));
            }
            let mut xs = Vec::with_capacity(args.len());
            for (a, (_, pty)) in args.iter().zip(&callee.params) {
                if &a.0 != pty {
                    return Err(format!("aace.app_ir/arg-mismatch in {name}: expected {pty}, got {}", a.0));
                }
                xs.push(a.1.as_str());
            }
            return Ok((callee.result, format!("{}({})", callee.symbol, xs.join(", "))));
        }

        if matches!(name.as_str(), "math.floor" | "math.round") && args.len() == 1 {
            if args[0].0 != "float" {
                return Err(format!("aace.app_ir/{name}-expected-float"));
            }
            let op = if name == "math.floor" { 10 } else { 13 };
            return Ok(("float".to_owned(), api(op, &[&args[0].1])));
        }
        if name == "print" && args.len() == 1 {
            if args[0].0 != "str" {
                return Err("aace.app_ir/print-expected-str".to_owned());
            }
            return Ok(("unit".to_owned(), api(14, &[&args[0].1])));
        }
        if let Some(&(_, op)) = UNARY_MATH.iter().find(|&&(n, _)| n == name) {
            if args.len() == 1 && args[0].0 == "float" {
                return Ok(("float".to_owned(), api(op, &[&args[0].1])));
            }
        }
        if name == "math.pow" && args.len() == 2 && args[0].0 == "float" && args[1].0 == "float" {
            return Ok(("float".to_owned(), api(15, &[&args[0].1, &args[1].1])));
        }
        if name == "dom.copy_text" && args.len() == 1 && args[0].0 == "str" {
            return Ok(("unit".to_owned(), api(16, &[&args[0].1])));
        }
        if (name == "storage.get" && args.len() == 1) || (name == "storage.set" && args.len() == 2) {
            if args.iter().all(|(t, _)| t == "str") {
                let sargs: Vec<&str> = args.iter().map(|(_, v)| v.as_str()).collect();
                return Ok(("str".to_owned(), api(10 + args.len() as i32, &sargs)));
            }
        }

        while target.children.len() == 1 {
            target = &target.children[0];
        }
        if target.children.len() < 2 {
            return Err(format!("aace.app_ir/unknown-call: {name}"));
        }
        let base = self.expr(&target.children[0])?;
        let (ty, obj) = self.postfix(base, &target.children[1..target.children.len() - 1])?;
        let method = name.rsplit('.').next().unwrap_or(&name);
        if let Some(elem) = ty.strip_prefix("List<").and_then(|s| s.strip_suffix('>')) {
            if method == "len" && args.is_empty() {
                return Ok(("int".to_owned(), api(73, &[&obj])));
            }
            if method == "push" && args.len() == 1 && args[0].0 == elem {
                return Ok(("unit".to_owned(), api(71, &[&obj, &args[0].1])));
            }
            if method == "pop" && args.is_empty() {
                return Ok((elem.to_owned(), api(72, &[&obj])));
            }
        }
        if ty == "str" && args.is_empty() {
            if method == "is_digit" {
                return Ok(("bool".to_owned(), api(17, &[&obj])));
            }
            if method == "to_float" {
                return Ok(("float".to_owned(), api(18, &[&obj])));
            }
            if method == "len" {
                if let Some(hoisted) = self.hoisted_len.get(&obj) {
                    return Ok(("int".to_owned(), hoisted.clone()));
                }
                return Ok(("int".to_owned(), api(7, &[&obj])));
            }
        }
        if ty == "str" && method == "slice" && args.len() == 2 && args[0].0 == "int" && args[1].0 == "int" {
            return Ok(("str".to_owned(), api(6, &[&obj, &args[0].1, &args[1].1])));
        }
        if args.is_empty() {
            if method == "to_string" && (ty == "int" || ty == "float") {
                let op = if ty == "int" { 8 } else { 9 };
                return Ok(("str".to_owned(), api(op, &[&obj])));
            }
            if method == "floor" && ty == "float" {
                return Ok(("float".to_owned(), api(10, &[&obj])));
            }
        }
        Err(format!("aace.app_ir/unknown-method: {name} on {ty}"))
    }
}

// ---------------------------------------------------------------------------
// Partitioner (`partition()` in `aace_app_ir.py`, with 1-hop leaf deduplication!)
// ---------------------------------------------------------------------------

pub fn checked_int_helper(index: usize, op: char) -> String {
    let fail = "return ahost(52, 0, 0, 0)";
    let lo = "(-2147483647 - 1)";
    let hi = "2147483647";
    let guard = match op {
        '+' | '-' => {
            let high_sign = if op == '+' { ">" } else { "<" };
            let shift = if op == '+' { "-" } else { "+" };
            format!(
                "if (b {high_sign} 0) {{\nif (a > ({hi} {shift} b)) {{ {fail} }}\n}} else {{\nif (a < ({lo} {shift} b)) {{ {fail} }}\n}}\n"
            )
        }
        '/' | '%' => format!(
            "if (b == 0) {{ {fail} }}\nif (b == -1 && a == {lo}) {{ {fail} }}\n"
        ),
        _ => format!(
            "if (a > -46340 && a < 46340 && b > -46340 && b < 46340) {{ return a * b }}\nif (a > 0) {{\nif (b > 0) {{\nif (a > ({hi} / b)) {{ {fail} }}\n}} else {{\nif (b < 0) {{\nif (b < ({lo} / a)) {{ {fail} }}\n}}\n}}\n}} else {{\nif (a < 0) {{\nif (b > 0) {{\nif (a < ({lo} / b)) {{ {fail} }}\n}} else {{\nif (b < 0) {{\nif (a < ({hi} / b)) {{ {fail} }}\n}}\n}}\n}}\n}}\n"
        ),
    };
    format!("fn au{index}(a int, b int) int {{\n{guard}return a {op} b\n}}\n")
}

/// Generic partitioner usable by both non-Store and Store IR programs.
pub fn partition_units(
    units: &[String],
    fn_arities: &[usize],
    fn_handlers: &[bool],
    limit: usize,
) -> Vec<(std::ops::Range<usize>, PartitionUnit)> {
    let mut groups: Vec<std::ops::Range<usize>> = Vec::new();
    let mut start = 0usize;
    let mut length = 0usize;
    for (i, body) in units.iter().enumerate() {
        if length > 0 && length + body.len() > limit {
            groups.push(start..i);
            start = i;
            length = 0;
        }
        length += body.len();
    }
    groups.push(start..units.len());

    let re_au = Regex::new(r"\bau(\d+)\(").unwrap();
    let fn_count = units.len();
    let fn_deps = |idx: usize| -> BTreeSet<usize> {
        let after_header = units[idx].split_once('\n').map(|(_, r)| r).unwrap_or("");
        re_au
            .captures_iter(after_header)
            .filter_map(|c| c[1].parse::<usize>().ok())
            .collect()
    };

    let mut result = Vec::with_capacity(groups.len());
    for (gidx, group) in groups.into_iter().enumerate() {
        let mut bodies = String::new();
        for i in group.clone() {
            bodies.push_str(&units[i]);
        }
        let mut used: BTreeSet<usize> = re_au
            .captures_iter(&bodies)
            .filter_map(|c| c[1].parse::<usize>().ok())
            .collect();
        let mut budget = limit / 8;
        let mut inlined: BTreeSet<usize> = group.clone().collect();

        let candidates: Vec<usize> = used.difference(&inlined).copied().collect();
        for i in candidates {
            if inlined.contains(&i) || i >= fn_count || fn_handlers[i] {
                continue;
            }
            let deps = fn_deps(i);
            let ext_fns: BTreeSet<usize> = deps
                .iter()
                .copied()
                .filter(|&j| j < fn_count && !inlined.contains(&j))
                .collect();
            if ext_fns.contains(&i) {
                continue;
            }
            let mut bundle = vec![i];
            let mut ok = true;
            for d in ext_fns {
                if fn_handlers[d] {
                    ok = false;
                    break;
                }
                let d_deps = fn_deps(d);
                if d_deps.iter().any(|&k| k < fn_count && !inlined.contains(&k)) {
                    ok = false;
                    break;
                }
                bundle.push(d);
            }
            if !ok {
                continue;
            }
            let total_size: usize = bundle.iter().map(|&k| units[k].len()).sum();
            if total_size > budget.min(1200) {
                continue;
            }
            for k in bundle {
                if !inlined.insert(k) {
                    continue;
                }
                bodies.push_str(&units[k]);
                used.remove(&k);
                used.extend(fn_deps(k));
            }
            budget -= total_size;
        }
        for &k in &inlined {
            used.remove(&k);
        }
        for (offset, op) in ['+', '-', '*', '/', '%'].into_iter().enumerate() {
            let idx = fn_count + offset;
            if used.remove(&idx) {
                bodies.push_str(&checked_int_helper(idx, op));
            }
        }
        let external: Vec<usize> = used.iter().copied().filter(|i| !group.contains(i)).collect();
        for index in external {
            let arity = fn_arities[index];
            let args: Vec<String> = (0..arity).map(|j| format!("x{j}")).collect();
            let params = args
                .iter()
                .map(|a| format!("{a} int"))
                .collect::<Vec<_>>()
                .join(", ");
            bodies.push_str(&format!("fn au{index}({params}) int {{\n"));
            for (j, a) in args.iter().skip(3).enumerate() {
                let js = j.to_string();
                bodies.push_str(&format!("{}\n", api(50, &[&js, a])));
            }
            let head: Vec<&str> = args.iter().take(3).map(|s| s.as_str()).collect();
            bodies.push_str(&format!("return {}\n}}\n", api(1000 + index as i32, &head)));
        }

        let mut exports = BTreeMap::new();
        for i in group.clone() {
            exports.insert(format!("au{i}"), fn_arities[i]);
        }
        let source = format!("{PRELUDE}{bodies}{ENTRY}");
        let punit = PartitionUnit {
            index: gidx,
            span: [group.start, group.end],
            exports,
            source,
        };
        result.push((group, punit));
    }
    result
}

// ---------------------------------------------------------------------------
// Non-Store host bindings + full compile (`aace_app_codegen.py`)
// ---------------------------------------------------------------------------

fn emit_app_bindings(
    p: &AppProgram,
    groups: &[std::ops::Range<usize>],
    backend: AaceDesktopBackend,
    sources: &[String],
) -> Result<String, String> {
    let mut lines: Vec<String> = vec![TPL_APP_HOST_RS.to_owned()];
    let str_lits: Vec<String> = p.strings.iter().map(|s| rust_quote(s)).collect();
    lines.push(format!("static STRINGS: &[&str] = &[{}];", str_lits.join(",")));
    let str_meta: Vec<String> = p
        .strings
        .iter()
        .map(|s| {
            let n = s.chars().count() as isize;
            if s.is_ascii() {
                n.to_string()
            } else {
                (-n).to_string()
            }
        })
        .collect();
    lines.push(format!("static STRINGS_META: &[i32] = &[{}];", str_meta.join(",")));
    let ascii_keys: Vec<String> = (0u8..128)
        .map(|b| {
            let ch = (b as char).to_string();
            match p.string_ids.get(&ch) {
                Some(&v) => format!("-{v}"),
                None => "1".to_owned(),
            }
        })
        .collect();
    lines.push(format!("static ASCII_KEYS: [i32; 128] = [{}];", ascii_keys.join(",")));

    let re_ahost = Regex::new(r"ahost\((\d+),").unwrap();
    let mut imports: HashSet<usize> = HashSet::new();
    for src in sources {
        for cap in re_ahost.captures_iter(src) {
            if let Ok(op) = cap[1].parse::<usize>() {
                if op >= 1000 {
                    imports.insert(op - 1000);
                }
            }
        }
    }
    lines.push(format!("static FLOATS: &[f64] = &[{}];", p.floats.join(",")));
    if let Some(ref extra) = p.extra_host {
        lines.push(extra.clone());
    }
    lines.push("fn host(op:i32,x:i32,y:i32,z:i32) -> i32 {".to_owned());
    for &(mname, op) in UNARY_MATH {
        let needle = format!("ahost({op},");
        if sources.iter().any(|s| s.contains(&needle)) {
            let method = mname.split('.').nth(1).unwrap();
            lines.push(format!(
                "if op == {op} {{ return heap(|a| {{\n    if a.failed {{ return 0; }}\n    a.put_f(a.f(x).{method}())\n}}); }}"
            ));
        }
    }
    if sources.iter().any(|s| s.contains("ahost(16,")) {
        lines.push(
            "if op == 16 { return heap(|a| {\n    if !a.failed { clipboard_set(a.s(x)); } 0\n}); }"
                .to_owned(),
        );
    }
    if p.extra_host.is_some() {
        lines.push(
            "if op < 1000 { return heap(|a| {\n    if a.failed && op != 51 { return 0; }\n    extra_host(a,op,x,y,z).unwrap_or_else(|| a.apply(op,x,y,z))\n}); }"
                .to_owned(),
        );
    } else {
        lines.push("if op < 1000 { return heap(|a| a.apply(op,x,y,z)); }".to_owned());
    }

    lines.push("match op - 1000 {".to_owned());
    let mut exported: Vec<String> = Vec::new();
    let mut handlers: Vec<String> = Vec::new();
    let mut initializer: Option<String> = None;

    for (unit, group) in groups.iter().enumerate() {
        for (local, i) in group.clone().enumerate() {
            let f = &p.functions[i];
            if f.params.len() > 11 {
                return Err("aace.app_ir/too-many-params".to_owned());
            }
            let make_call = |xs: &[String]| -> String {
                let joined = xs.join(", ");
                if backend == AaceDesktopBackend::Aav {
                    format!("vm::run_abc({unit},{},&[{joined}])", local + 2)
                } else {
                    format!("abc{unit}::{}({joined})", f.symbol)
                }
            };
            if imports.contains(&i) {
                let mut cargs = vec!["x".to_owned(), "y".to_owned(), "z".to_owned()];
                for j in 0..8 {
                    cargs.push(format!("more[{j}]"));
                }
                let read = if f.params.len() > 3 {
                    "let more = heap(|a| a.more); "
                } else {
                    ""
                };
                lines.push(format!(
                    "{i} => {{ {read}{} }},",
                    make_call(&cargs[..f.params.len()])
                ));
            }
            let params: Vec<String> = f
                .params
                .iter()
                .enumerate()
                .map(|(j, (_, t))| Ok(format!("x{j}:{}", rust_ty(t)?)))
                .collect::<Result<_, String>>()?;
            let enc_args: Vec<String> = f
                .params
                .iter()
                .enumerate()
                .map(|(j, (_, t))| encode_val(t, &format!("x{j}")))
                .collect::<Result<_, String>>()?;

            if f.initializer {
                initializer = Some(make_call(&[]));
            } else if f.handler {
                let pat = if enc_args.is_empty() {
                    String::new()
                } else {
                    format!(
                        "({})",
                        (0..enc_args.len())
                            .map(|k| format!("x{k}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                let mut expr = make_call(&enc_args);
                if f.input_field.is_some() && f.params[0].1 != "str" {
                    let ty = rust_ty(&f.params[0].1)?;
                    let finite = if ty == "f64" {
                        "if !x0.is_finite() { return false; }"
                    } else {
                        ""
                    };
                    expr = format!(
                        "{{ let Ok(x0) = x0.parse::<{ty}>() else {{ return false; }}; {finite} {expr} }}"
                    );
                }
                handlers.push(format!("AppMsg::{}{pat} => {expr},", f.name));
            } else if !f.params.iter().any(|(_, ty)| ty.starts_with("List<")) {
                let ret_ty = rust_ty(&f.result)?;
                let dec = decode_val(&f.result, "v")?;
                exported.push(format!(
                    "pub fn {}({}) -> {ret_ty} {{\ninvoke(|| {{ let v = {}; if heap(|a| a.failed) {{ return Default::default(); }} {dec} }})\n}}",
                    f.name,
                    params.join(", "),
                    make_call(&enc_args)
                ));
            }
        }
    }
    for (uname, utypes) in &p.unhandled {
        let pat = if utypes.is_empty() { "" } else { "(..)" };
        handlers.push(format!("AppMsg::{uname}{pat} => return false,"));
    }
    lines.push("_ => unreachable!(\"bad link {op}\") } }".to_owned());
    lines.extend(exported);

    if let Some(init_call) = initializer {
        let action = format!(
            "{}{}",
            handlers.join(""),
            if p.no_action { " AppMsg::__NoAction => true " } else { "" }
        );
        lines.push(format!(
            "impl App {{ fn handle(&mut self, msg: AppMsg) -> bool {{ match msg {{{action}}} }} fn __init_fields(&mut self) -> bool {{ invoke(|| {{"
        ));
        let initial: Vec<String> = p
            .fields
            .iter()
            .map(|(fname, ty, _)| encode_val(ty, &format!("self.{fname}.clone()")))
            .collect::<Result<_, String>>()?;
        lines.push(format!("let fields = vec![{}];", initial.join(", ")));
        lines.push("heap(|a| a.model = fields);".to_owned());
        lines.push(format!("{init_call};"));
    } else {
        lines.push("impl App { fn handle(&mut self, msg: AppMsg) -> bool { invoke(|| {".to_owned());
        if p.no_action {
            handlers.push("AppMsg::__NoAction => return true,".to_owned());
        }
        let initial: Vec<String> = p
            .fields
            .iter()
            .map(|(fname, ty, _)| encode_val(ty, &format!("self.{fname}.clone()")))
            .collect::<Result<_, String>>()?;
        lines.push(format!("let fields = vec![{}];", initial.join(", ")));
        lines.push("heap(|a| a.model = fields);".to_owned());
        lines.push(format!("match msg {{\n{}\n}};", handlers.join("\n")));
    }
    lines.push("if heap(|a| a.failed) { return false; }".to_owned());
    lines.push("let fields = heap(|a| std::mem::take(&mut a.model));".to_owned());
    for (fname, ty, slot) in &p.fields {
        let dec = decode_val(ty, &format!("fields[{slot}]"))?;
        lines.push(format!("self.{fname} = {dec};"));
    }
    lines.push("true }) } }".to_owned());
    Ok(lines.join("\n"))
}

/// Compile a lowered non-Store `AppProgram` through AAV / AAC / AA2R SDK tools in pure Rust.
pub fn compile_non_store_app(
    p: &AppProgram,
    backend: AaceDesktopBackend,
    sdk: &ValidatedAaceSdk,
    out_code_dir: &Path,
    vm_src: Option<&Path>,
    jobs: usize,
    namespace: &str,
    emit_trap: bool,
) -> Result<(String, Option<PathBuf>), String> {
    let arities: Vec<usize> = p.functions.iter().map(|f| f.params.len()).collect();
    let handlers: Vec<bool> = p.functions.iter().map(|f| f.handler).collect();
    let partitioned = partition_units(&p.units, &arities, &handlers, 24_000);
    let groups: Vec<std::ops::Range<usize>> = partitioned.iter().map(|(g, _)| g.clone()).collect();
    let p_units: Vec<PartitionUnit> = partitioned.into_iter().map(|(_, u)| u).collect();
    let sources: Vec<String> = p_units.iter().map(|u| u.source.clone()).collect();

    let compiled = compile_units_parallel(&p_units, backend, sdk, out_code_dir, jobs, namespace)?;
    let mut body = emit_app_bindings(p, &groups, backend, &sources)?;
    if backend == AaceDesktopBackend::Aac && !cfg!(windows) && emit_trap {
        body.push_str(LINUX_AAC_TRAP_RS);
    }

    let objects: Vec<PathBuf> = compiled
        .iter()
        .filter_map(|c| c.object.clone())
        .collect();
    if backend == AaceDesktopBackend::Aav {
        let vm_dir = vm_src.ok_or_else(|| "aace.aav/missing-vm-src".to_owned())?;
        body.push_str(&emit_vm_module(vm_dir, &objects)?);
    } else {
        for c in &compiled {
            body.push_str(&c.rust_mod);
        }
    }

    let library = if backend == AaceDesktopBackend::Aac {
        Some(archive_libs(out_code_dir, &objects)?)
    } else {
        None
    };

    let rt_path = out_code_dir.join("runtime.rs");
    std::fs::write(&rt_path, body.as_bytes())
        .map_err(|e| format!("aace.app_ir/write-runtime: {e}"))?;
    let unit_records: Vec<_> = compiled.iter().map(|c| &c.record).collect();
    let fields_map: BTreeMap<&str, (&str, &str)> = p
        .fields
        .iter()
        .map(|(n, t, s)| (n.as_str(), (t.as_str(), s.as_str())))
        .collect();
    let fns_meta: Vec<Value> = p
        .functions
        .iter()
        .map(|f| {
            json!({
                "name": f.name,
                "module": f.module,
                "symbol": f.symbol,
                "params": f.params,
                "result": f.result,
                "handler": f.handler,
                "span": f.span,
            })
        })
        .collect();
    write_json_pretty(
        &out_code_dir.join("units.json"),
        &json!({
            "backend": backend.as_str(),
            "units": unit_records,
            "sdk": sha256_file_hex(&sdk.sdk_root.join("sdk-manifest.json"))?,
            "rust": sha256_bytes_hex(body.as_bytes()),
            "fields": fields_map,
            "functions": fns_meta,
        }),
    )?;
    Ok((body, library))
}
