//! Self-contained AutoLang AST -> TypeScript fragment emitter for UI adapters.
//! Replaces legacy `TypeScriptTrans` delegation in `ts_adapter` and `ark_adapter` (PLAN-1315 Wave 4).

use auto_lang_core::ast::*;
use auto_val::{AutoStr, Op};
use std::fmt::Write as _;

pub struct TsEmitter {
    pub needs_range: bool,
}

impl TsEmitter {
    pub fn new() -> Self {
        Self { needs_range: false }
    }

    pub fn emit_stmt(&mut self, stmt: &Stmt) -> Vec<u8> {
        let mut out = String::new();
        self.write_stmt(stmt, &mut out);
        out.into_bytes()
    }

    pub fn emit_expr(&mut self, expr: &Expr) -> Vec<u8> {
        let mut out = String::new();
        self.write_expr(expr, &mut out);
        out.into_bytes()
    }

    fn write_stmt(&mut self, stmt: &Stmt, out: &mut String) {
        match stmt {
            Stmt::Expr(expr) => {
                self.write_expr(expr, out);
                out.push(';');
            }
            Stmt::Store(store) => {
                match store.kind {
                    StoreKind::Let | StoreKind::Const => out.push_str("const "),
                    StoreKind::Var => out.push_str("let "),
                    _ => {}
                }
                out.push_str(store.name.as_str());
                if !matches!(store.ty, Type::Unknown) {
                    out.push_str(": ");
                    out.push_str(&type_to_ts(&store.ty));
                }
                out.push_str(" = ");
                self.write_expr(&store.expr, out);
                out.push(';');
            }
            Stmt::If(if_stmt) => {
                if let Some(first) = if_stmt.branches.first() {
                    out.push_str("if (");
                    self.write_expr(&first.cond, out);
                    out.push_str(") ");
                    self.write_body(&first.body, out);
                }
                for branch in if_stmt.branches.iter().skip(1) {
                    out.push_str(" else if (");
                    self.write_expr(&branch.cond, out);
                    out.push_str(") ");
                    self.write_body(&branch.body, out);
                }
                if let Some(else_body) = &if_stmt.else_ {
                    out.push_str(" else ");
                    self.write_body(else_body, out);
                }
            }
            Stmt::For(for_loop) => self.write_for(for_loop, out),
            Stmt::Break => out.push_str("break;"),
            Stmt::Continue => out.push_str("continue;"),
            Stmt::Return(expr) => {
                out.push_str("return ");
                self.write_expr(expr, out);
                out.push(';');
            }
            Stmt::Node(node) => {
                self.write_node(node, out);
                if node.name != "loop" {
                    out.push(';');
                }
            }
            Stmt::Is(is_stmt) => self.write_is(is_stmt, out),
            Stmt::EmptyLine(n) => {
                for _ in 0..*n {
                    out.push('\n');
                }
            }
            Stmt::Comment(comment) => {
                out.push_str("// ");
                out.push_str(comment.as_str());
            }
            Stmt::Block(body) => self.write_body(body, out),
            Stmt::Fn(func) => {
                let is_async = matches!(func.ret, Type::Handle { .. })
                    || matches!(&func.ret, Type::GenericInstance(inst) if inst.base_name == "Future");
                if is_async {
                    out.push_str("async ");
                }
                out.push_str("function ");
                out.push_str(func.name.as_str());
                out.push('(');
                for (i, p) in func.params.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(p.name.as_str());
                    if !matches!(p.ty, Type::Unknown) {
                        out.push_str(": ");
                        out.push_str(&type_to_ts(&p.ty));
                    }
                }
                out.push(')');
                if !matches!(func.ret, Type::Unknown) {
                    out.push_str(": ");
                    out.push_str(&type_to_ts(&func.ret));
                }
                out.push(' ');
                self.write_body(&func.body, out);
            }
            Stmt::Use(_) => {}
            _ => {}
        }
    }

    fn write_body(&mut self, body: &Body, out: &mut String) {
        out.push_str("{\n");
        for stmt in &body.stmts {
            out.push_str("  ");
            self.write_stmt(stmt, out);
            out.push('\n');
        }
        out.push('}');
    }

    fn write_for(&mut self, for_loop: &For, out: &mut String) {
        match &for_loop.iter {
            Iter::Cond => {
                out.push_str("while (");
                self.write_expr(&for_loop.range, out);
                out.push_str(") ");
                self.write_body(&for_loop.body, out);
            }
            Iter::Ever => {
                out.push_str("while (true) ");
                self.write_body(&for_loop.body, out);
            }
            Iter::Named(name) => {
                if let Expr::Range(range) = &for_loop.range {
                    let cmp = if range.eq { "<=" } else { "<" };
                    out.push_str("for (let ");
                    out.push_str(name.as_str());
                    out.push_str(" = ");
                    self.write_expr(&range.start, out);
                    let _ = write!(out, "; {name} {cmp} ");
                    self.write_expr(&range.end, out);
                    let _ = write!(out, "; {name}++) ");
                    self.write_body(&for_loop.body, out);
                } else {
                    out.push_str("for (const ");
                    out.push_str(name.as_str());
                    out.push_str(" of ");
                    self.write_expr(&for_loop.range, out);
                    out.push_str(") ");
                    self.write_body(&for_loop.body, out);
                }
            }
            Iter::Indexed(index, name) => {
                if let Expr::Range(range) = &for_loop.range {
                    let cmp = if range.eq { "<=" } else { "<" };
                    let _ = write!(out, "for (let {index} = 0, {name} = ");
                    self.write_expr(&range.start, out);
                    let _ = write!(out, "; {name} {cmp} ");
                    self.write_expr(&range.end, out);
                    let _ = write!(out, "; {index}++, {name}++) ");
                    self.write_body(&for_loop.body, out);
                } else {
                    let _ = write!(out, "for (let {index} = 0; {index} < ");
                    self.write_expr(&for_loop.range, out);
                    let _ = write!(out, ".length; {index}++) {{\n  const {name} = ");
                    self.write_expr(&for_loop.range, out);
                    let _ = writeln!(out, "[{index}];");
                    for stmt in &for_loop.body.stmts {
                        out.push_str("  ");
                        self.write_stmt(stmt, out);
                        out.push('\n');
                    }
                    out.push('}');
                }
            }
            Iter::Destructured(key, val) => {
                let _ = write!(out, "for (const [{key}, {val}] of Object.entries(");
                self.write_expr(&for_loop.range, out);
                out.push_str(")) ");
                self.write_body(&for_loop.body, out);
            }
            _ => {}
        }
    }

    fn write_is(&mut self, is_stmt: &Is, out: &mut String) {
        let mut target = String::new();
        self.write_expr(&is_stmt.target, &mut target);
        let mut first = true;
        for branch in &is_stmt.branches {
            match branch {
                IsBranch::EqBranch(pats, body) => {
                    out.push_str(if first { "if (" } else { " else if (" });
                    first = false;
                    for (i, pat) in pats.iter().enumerate() {
                        if i > 0 {
                            out.push_str(" || ");
                        }
                        self.write_is_cond(&target, pat, out);
                    }
                    out.push_str(") ");
                    self.write_body(body, out);
                }
                IsBranch::IfBranch(expr, body) => {
                    out.push_str(if first { "if (" } else { " else if (" });
                    first = false;
                    self.write_expr(expr, out);
                    out.push_str(") ");
                    self.write_body(body, out);
                }
                IsBranch::ElseBranch(_) => {}
            }
        }
        if let Some(IsBranch::ElseBranch(body)) = is_stmt
            .branches
            .iter()
            .find(|b| matches!(b, IsBranch::ElseBranch(_)))
        {
            out.push_str(" else ");
            self.write_body(body, out);
        }
    }

    fn write_is_cond(&mut self, target: &str, pat: &Expr, out: &mut String) {
        match pat {
            Expr::Cover(auto_lang_core::ast::Cover::Tag(tag_cover)) => {
                let _ = write!(out, "{target}._tag === \"{}\"", tag_cover.tag);
            }
            Expr::OptionPattern(cover) => match cover.variant {
                auto_lang_core::ast::cover::OptionVariant::Some => {
                    let _ = write!(out, "{target} !== null");
                }
                auto_lang_core::ast::cover::OptionVariant::None => {
                    let _ = write!(out, "{target} === null");
                }
            },
            Expr::Nil | Expr::Null => {
                let _ = write!(out, "{target} === null");
            }
            _ => {
                let _ = write!(out, "{target} === ");
                self.write_expr(pat, out);
            }
        }
    }

    fn write_node(&mut self, node: &Node, out: &mut String) {
        if node.name == "loop" {
            out.push_str("while (true) ");
            self.write_body(&node.body, out);
            return;
        }
        let _ = write!(out, "new {}(", node.name);
        for (i, arg) in node.args.args.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            match arg {
                Arg::Pos(e) | Arg::Pair(_, e) => self.write_expr(e, out),
                Arg::Name(n) => out.push_str(n.as_str()),
            }
        }
        out.push(')');
    }

    fn write_expr(&mut self, expr: &Expr, out: &mut String) {
        match expr {
            Expr::Int(i) => {
                let _ = write!(out, "{i}");
            }
            Expr::Uint(u) => {
                let _ = write!(out, "{u}");
            }
            Expr::I8(i) => {
                let _ = write!(out, "{i}");
            }
            Expr::U8(u) | Expr::Byte(u) => {
                let _ = write!(out, "{u}");
            }
            Expr::I64(i) => {
                let _ = write!(out, "{i}");
            }
            Expr::U64(u) => {
                let _ = write!(out, "{u}");
            }
            Expr::Float(f, _) => {
                let _ = write!(out, "{f}");
            }
            Expr::Double(d, _) => {
                let _ = write!(out, "{d}");
            }
            Expr::Bool(b) => {
                let _ = write!(out, "{b}");
            }
            Expr::Char(c) => {
                let _ = write!(out, "'{c}'");
            }
            Expr::Str(s) => {
                let _ = write!(out, "\"{}\"", escape_ts_str(s));
            }
            Expr::CStr(s) => {
                let _ = write!(out, "\"{s}\"");
            }
            Expr::FStr(fstr) => {
                out.push('`');
                for part in &fstr.parts {
                    match part {
                        Expr::Str(s) => {
                            out.push_str(&s.replace("`", "\\`").replace("${", "\\${"));
                        }
                        Expr::Char(c) => out.push_str(&c.to_string()),
                        _ => {
                            out.push_str("${");
                            self.write_expr(part, out);
                            out.push('}');
                        }
                    }
                }
                out.push('`');
            }
            Expr::Ident(name) => {
                if name == "print" {
                    out.push_str("globalThis.console.log");
                } else if name != "self" {
                    out.push_str(name.as_str());
                }
            }
            Expr::Bina(lhs, op, rhs) => match op {
                Op::Dot => {
                    self.write_expr(lhs, out);
                    out.push('.');
                    self.write_expr(rhs, out);
                }
                _ => {
                    self.write_expr(lhs, out);
                    let _ = write!(out, " {} ", op.op());
                    self.write_expr(rhs, out);
                }
            },
            Expr::Dot(obj, field) => {
                if let Expr::Ident(name) = obj.as_ref() {
                    if name.as_str() == "self" {
                        out.push_str(field.as_str());
                        return;
                    }
                }
                self.write_expr(obj, out);
                out.push('.');
                out.push_str(field.as_str());
            }
            Expr::Unary(op, inner) => {
                out.push_str(op.op());
                self.write_expr(inner, out);
            }
            Expr::Call(call) => {
                if matches!(&*call.name, Expr::Ident(n) if n == "print") {
                    out.push_str("globalThis.console.log");
                } else {
                    self.write_expr(&call.name, out);
                }
                out.push('(');
                for (i, arg) in call.args.args.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    match arg {
                        Arg::Pos(e) => self.write_expr(e, out),
                        Arg::Name(n) => out.push_str(n.as_str()),
                        Arg::Pair(k, e) => {
                            out.push_str(k.as_str());
                            out.push_str(": ");
                            self.write_expr(e, out);
                        }
                    }
                }
                out.push(')');
            }
            Expr::Array(elems) | Expr::Tuple(elems) => {
                out.push('[');
                for (i, elem) in elems.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    self.write_expr(elem, out);
                }
                out.push(']');
            }
            Expr::Index(arr, idx) => {
                self.write_expr(arr, out);
                out.push('[');
                self.write_expr(idx, out);
                out.push(']');
            }
            Expr::Range(range) => {
                self.needs_range = true;
                out.push_str("range(");
                self.write_expr(&range.start, out);
                out.push_str(", ");
                self.write_expr(&range.end, out);
                if range.eq {
                    out.push_str(", true");
                }
                out.push(')');
            }
            Expr::Node(node) => self.write_node(node, out),
            Expr::Pair(pair) => {
                match &pair.key {
                    Key::NamedKey(n) => {
                        out.push_str(n.as_str());
                        out.push_str(": ");
                    }
                    Key::IntKey(i) => {
                        let _ = write!(out, "{i}: ");
                    }
                    Key::BoolKey(b) => {
                        let _ = write!(out, "{b}: ");
                    }
                    Key::StrKey(s) => {
                        let _ = write!(out, "\"{s}\": ");
                    }
                }
                self.write_expr(&pair.value, out);
            }
            Expr::Object(pairs) => {
                out.push_str("{ ");
                for (i, pair) in pairs.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    self.write_expr(&Expr::Pair(pair.clone()), out);
                }
                out.push_str(" }");
            }
            Expr::Lambda(lambda) => {
                out.push('(');
                for (i, p) in lambda.params.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(p.name.as_str());
                    if !matches!(p.ty, Type::Unknown) {
                        out.push_str(": ");
                        out.push_str(&type_to_ts(&p.ty));
                    }
                }
                out.push(')');
                if !matches!(lambda.ret, Type::Unknown | Type::Void) {
                    out.push_str(": ");
                    out.push_str(&type_to_ts(&lambda.ret));
                } else if matches!(lambda.ret, Type::Void) {
                    out.push_str(": void");
                }
                out.push_str(" => ");
                self.write_body(&lambda.body, out);
            }
            Expr::Closure(closure) => {
                out.push('(');
                for (i, p) in closure.params.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(p.name.as_str());
                    if let Some(ref ty) = p.ty {
                        out.push_str(": ");
                        out.push_str(&type_to_ts(ty));
                    }
                }
                out.push_str(") => ");
                self.write_expr(&closure.body, out);
            }
            Expr::Block(block) => self.write_body(block, out),
            Expr::Cover(auto_lang_core::ast::Cover::Tag(tag_cover)) => {
                let _ = write!(out, "{}.{}(", tag_cover.kind, tag_cover.tag);
                let real: Vec<&AutoStr> = tag_cover
                    .bindings
                    .iter()
                    .filter(|b| b.as_str() != "_")
                    .collect();
                for (i, b) in real.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(b.as_str());
                }
                out.push(')');
            }
            Expr::Uncover(u) => {
                out.push_str(u.src.as_str());
                out.push_str(".value");
            }
            Expr::BoxExpr(inner) => {
                out.push_str("new Box(");
                self.write_expr(inner, out);
                out.push(')');
            }
            Expr::ArcExpr(inner) => {
                out.push_str("new Arc(");
                self.write_expr(inner, out);
                out.push(')');
            }
            Expr::GenName(name) => {
                out.push_str(name.split('<').next().unwrap_or(name));
            }
            Expr::Cast { expr: inner, target_type } | Expr::To { expr: inner, target_type } => {
                match target_type {
                    Type::Int
                    | Type::Uint
                    | Type::USize
                    | Type::I64
                    | Type::U64
                    | Type::Byte
                    | Type::Float
                    | Type::Double => {
                        out.push_str("Number(");
                        self.write_expr(inner, out);
                        out.push(')');
                    }
                    Type::StrFixed(_) | Type::StrOwned | Type::StrSlice | Type::CStrLit => {
                        out.push_str("String(");
                        self.write_expr(inner, out);
                        out.push(')');
                    }
                    _ => {
                        out.push('(');
                        self.write_expr(inner, out);
                        out.push(')');
                    }
                }
            }
            Expr::Null | Expr::Nil | Expr::None => out.push_str("null"),
            Expr::Some(inner) | Expr::Ok(inner) => self.write_expr(inner, out),
            Expr::Err(msg) => {
                out.push_str("new Error(");
                self.write_expr(msg, out);
                out.push(')');
            }
            Expr::NullCoalesce(l, r) => {
                self.write_expr(l, out);
                out.push_str(" ?? ");
                self.write_expr(r, out);
            }
            Expr::ErrorPropagate(inner) => self.write_expr(inner, out),
            Expr::AsyncBlock { body, return_type } => {
                out.push_str("(async ()");
                if let Some(ret) = return_type {
                    let _ = write!(out, ": Promise<{}>", type_to_ts(ret));
                }
                self.write_body(body, out);
                out.push_str(")()");
            }
            Expr::OptionPattern(c) => match c.variant {
                auto_lang_core::ast::cover::OptionVariant::Some => {
                    if let Some(ref b) = c.binding {
                        let _ = write!(out, "{{ _tag: \"Some\", value: {b} }}");
                    } else {
                        out.push_str("{ _tag: \"Some\" }");
                    }
                }
                auto_lang_core::ast::cover::OptionVariant::None => out.push_str("null"),
            },
            Expr::ResultPattern(c) => match c.variant {
                auto_lang_core::ast::cover::ResultVariant::Ok => {
                    if let Some(ref b) = c.binding {
                        let _ = write!(out, "{{ _tag: \"Ok\", value: {b} }}");
                    } else {
                        out.push_str("{ _tag: \"Ok\" }");
                    }
                }
                auto_lang_core::ast::cover::ResultVariant::Err => {
                    if let Some(ref b) = c.binding {
                        let _ = write!(out, "{{ _tag: \"Err\", value: {b} }}");
                    } else {
                        out.push_str("{ _tag: \"Err\" }");
                    }
                }
            },
            Expr::OptionUncover(u) => {
                out.push_str(u.src.as_str());
                out.push_str(".value");
            }
            Expr::ResultUncover(u) => {
                out.push_str(u.src.as_str());
                out.push_str(".value");
            }
            Expr::StructPattern(_) => out.push_str("/* struct pattern */"),
            Expr::Await { expr: inner, .. } => {
                out.push_str("(await ");
                self.write_expr(inner, out);
                out.push(')');
            }
            _ => {}
        }
    }
}

fn escape_ts_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn type_to_ts(ty: &Type) -> String {
    match ty {
        Type::Int
        | Type::I64
        | Type::Byte
        | Type::Char
        | Type::Uint
        | Type::U64
        | Type::USize
        | Type::Float
        | Type::Double => "number".to_string(),
        Type::Bool => "boolean".to_string(),
        Type::StrFixed(_) | Type::CStrLit | Type::StrSlice | Type::StrOwned => "string".to_string(),
        Type::Array(arr) => format!("{}[]", array_elem_to_ts(&arr.elem)),
        Type::RuntimeArray(rta) => format!("{}[]", array_elem_to_ts(&rta.elem)),
        Type::List(elem) => format!("{}[]", array_elem_to_ts(elem)),
        Type::Map(k, v) => format!("Record<{}, {}>", type_to_ts(k), type_to_ts(v)),
        Type::Slice(slice) => format!("{}[]", array_elem_to_ts(&slice.elem)),
        Type::Ptr(ptr) => type_to_ts(&ptr.of.borrow()),
        Type::Reference(inner) => type_to_ts(inner),
        Type::User(d) => d.name.to_string(),
        Type::GenericInstance(inst) => {
            if inst.args.is_empty() {
                inst.base_name.to_string()
            } else {
                let args: Vec<String> = inst.args.iter().map(type_to_ts).collect();
                format!("{}<{}>", inst.base_name, args.join(", "))
            }
        }
        Type::Enum(e) => e.borrow().name.to_string(),
        Type::Spec(s) => s.borrow().name.to_string(),
        Type::Fn(params, ret) => {
            let ps: Vec<String> = params.iter().map(type_to_ts).collect();
            format!("({}) => {}", ps.join(", "), type_to_ts(ret))
        }
        Type::Void => "void".to_string(),
        Type::Unknown | Type::Union(_) | Type::Tag(_) => "any".to_string(),
        Type::CStruct(d) => d.name.to_string(),
        Type::Linear(inner) => type_to_ts(inner),
        Type::Variadic => "...any[]".to_string(),
        Type::Storage(s) => s.to_string(),
        Type::Option(inner) => format!("{} | null", type_to_ts(inner)),
        Type::Result(inner) => format!("{} | Error", type_to_ts(inner)),
        Type::Handle { task_type } => format!("TaskHandle<{}>", type_to_ts(task_type)),
        Type::Rust(src) => src.short_name().to_string(),
        Type::Tuple(ts) => {
            let elems: Vec<String> = ts.iter().map(type_to_ts).collect();
            format!("[{}]", elems.join(", "))
        }
    }
}

fn array_elem_to_ts(elem: &Type) -> String {
    let ts = type_to_ts(elem);
    if ts.contains(" | ") || ts.contains(" => ") {
        format!("({ts})")
    } else {
        ts
    }
}
