//! Expression, interpolation, and condition lowering from AURA IR to freestanding C11.
//!
//! Tracks every referenced model field in `deps` so the LVGL generator can compute
//! exact compile-time `DIRTY_*` bitmasks for zero-rebuild incremental updates.
//! Supports:
//! - Scalar & fixed-size array model fields (`.count`, `.board[i]`)
//! - Computed properties (`.total` -> `<prefix>_computed_total(m)` + transitive `deps`)
//! - Compile-time unrolled `for` loop bindings (`LoopVal::Int`, `LoopVal::Str`, `LoopVal::FieldElem`)
//! - Freestanding string equality (`<prefix>_streq(a, b)`) instead of C pointer `==`
//! - Pure freestanding math/string builtins (`math.round`, `math.floor`, `math.abs`, `abs`, `min`, `max`)

use auto_ui_dialect::ir::{Expr, Op, Stmt, Type};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Compile-time value bound to a `for` loop variable during static unrolling.
#[derive(Debug, Clone)]
pub enum LoopVal {
    /// Integer index or range value (e.g. `for i in 0..16`).
    Int(i32),
    /// Constant string element (e.g. `for name in ["A", "B"]`).
    Str(String),
    /// Element of a fixed-size model array (`m->field[idx]`).
    FieldElem {
        field: String,
        idx: usize,
        elem_ty: Type,
    },
}

/// Metadata for a fixed-size array field in `model {}`.
#[derive(Debug, Clone)]
pub struct ArrayFieldMeta {
    pub elem_ty: Type,
    pub len: usize,
    pub init_elems: Vec<Expr>,
}

/// Metadata for a `computed { name => expr }` property.
#[derive(Debug, Clone)]
pub struct ComputedMeta {
    pub c_name: String,
    pub ret_ty: Type,
    pub deps: BTreeSet<String>,
}

/// Shared lowering context for expressions, conditions, interpolations, and handlers.
pub struct ExprCtx<'a> {
    pub prefix: &'a str,
    pub model_fields: &'a HashSet<String>,
    pub model_types: &'a HashMap<String, Type>,
    pub array_fields: &'a HashMap<String, ArrayFieldMeta>,
    pub computed: &'a HashMap<String, ComputedMeta>,
    pub loop_vars: &'a HashMap<String, LoopVal>,
    pub local_types: &'a HashMap<String, Type>,
    pub uses_streq: &'a mut bool,
    pub uses_math_round: &'a mut bool,
    pub uses_math_floor: &'a mut bool,
    pub uses_math_abs: &'a mut bool,
    pub uses_strlen: &'a mut bool,
}

/// Return true if an AURA type maps to a C `const char *` string.
pub fn is_str_type(ty: &Type) -> bool {
    matches!(
        ty,
        Type::StrSlice | Type::StrOwned | Type::CStrLit | Type::StrFixed(_)
    )
}

/// Return true if an AURA type maps to a C floating-point type (`float`).
pub fn is_float_type(ty: &Type) -> bool {
    matches!(ty, Type::Float | Type::Double)
}

/// Map an AURA scalar field type to its freestanding C11 type.
pub fn c_field_type(ty: &Type) -> &'static str {
    match ty {
        Type::Bool => "bool",
        Type::Float | Type::Double => "float",
        Type::I64 => "int64_t",
        Type::U64 => "uint64_t",
        Type::Uint => "uint32_t",
        Type::StrSlice | Type::StrOwned | Type::CStrLit | Type::StrFixed(_) => "const char *",
        _ => "int32_t",
    }
}

/// Default C11 zero/empty initializer for a scalar type.
pub fn c_default_for_type(ty: &Type) -> &'static str {
    match ty {
        Type::Bool => "false",
        Type::Float | Type::Double => "0.0f",
        Type::StrSlice | Type::StrOwned | Type::CStrLit | Type::StrFixed(_) => "\"\"",
        _ => "0",
    }
}

/// Infer the scalar AURA type of an expression for formatting & C codegen.
pub fn infer_expr_type(expr: &Expr, ctx: &ExprCtx<'_>) -> Type {
    match expr {
        Expr::Bool(_) => Type::Bool,
        Expr::Float(_, _) | Expr::Double(_, _) => Type::Float,
        Expr::Str(_) | Expr::CStr(_) | Expr::FStr(_) => Type::StrSlice,
        Expr::Int(_) | Expr::Uint(_) | Expr::I8(_) | Expr::U8(_) | Expr::I64(_) | Expr::U64(_)
        | Expr::Byte(_) | Expr::Char(_) => Type::Int,
        Expr::Ident(name) | Expr::Ref(name) | Expr::GenName(name) => {
            let s = name.as_str();
            let bare = s.strip_prefix('.').unwrap_or(s);
            if let Some(lv) = ctx.loop_vars.get(bare) {
                return match lv {
                    LoopVal::Int(_) => Type::Int,
                    LoopVal::Str(_) => Type::StrSlice,
                    LoopVal::FieldElem { elem_ty, .. } => elem_ty.clone(),
                };
            }
            if !s.starts_with('.') {
                if let Some(lt) = ctx.local_types.get(s) {
                    return lt.clone();
                }
            }
            if let Some(cm) = ctx.computed.get(bare) {
                return cm.ret_ty.clone();
            }
            if let Some(ft) = ctx.model_types.get(bare) {
                return ft.clone();
            }
            Type::Int
        }
        Expr::Dot(base, field) => {
            let f = field.as_str();
            let base_is_self = matches!(
                base.as_ref(),
                Expr::Ident(n) if matches!(n.as_str(), "." | "self" | "this" | "")
            );
            if base_is_self || ctx.model_fields.contains(f) || ctx.computed.contains_key(f) {
                if let Some(cm) = ctx.computed.get(f) {
                    return cm.ret_ty.clone();
                }
                if let Some(ft) = ctx.model_types.get(f) {
                    return ft.clone();
                }
            }
            Type::Int
        }
        Expr::Index(arr, _) => {
            if let Some(field) = extract_model_field_name(arr, ctx.model_fields) {
                if let Some(am) = ctx.array_fields.get(&field) {
                    return am.elem_ty.clone();
                }
            }
            Type::Int
        }
        Expr::Unary(Op::Not, _) => Type::Bool,
        Expr::Unary(_, inner) => infer_expr_type(inner, ctx),
        Expr::Bina(l, op, r) => match op {
            Op::Eq | Op::Neq | Op::Lt | Op::Le | Op::Gt | Op::Ge | Op::And | Op::Or => Type::Bool,
            _ => {
                let lt = infer_expr_type(l, ctx);
                let rt = infer_expr_type(r, ctx);
                if is_float_type(&lt) || is_float_type(&rt) {
                    Type::Float
                } else {
                    lt
                }
            }
        },
        Expr::If(if_expr) => {
            if let Some(br) = if_expr.branches.first() {
                if let Some(e) = body_last_expr(&br.body) {
                    return infer_expr_type(e, ctx);
                }
            }
            if let Some(el) = &if_expr.else_ {
                if let Some(e) = body_last_expr(el) {
                    return infer_expr_type(e, ctx);
                }
            }
            Type::Int
        }
        Expr::Call(call) => match call.name.as_ref() {
            Expr::Dot(obj, m) => {
                if matches!(obj.as_ref(), Expr::Ident(n) if n.as_str() == "math") {
                    match m.as_str() {
                        "round" | "floor" | "ceil" | "abs" | "sqrt" => Type::Float,
                        _ => Type::Float,
                    }
                } else if m.as_str() == "len" {
                    Type::Int
                } else {
                    Type::Int
                }
            }
            _ => Type::Int,
        },
        _ => Type::Int,
    }
}

/// Extract the bare model field name if `expr` refers directly to `.field` or `field`.
pub fn extract_model_field_name(expr: &Expr, model_fields: &HashSet<String>) -> Option<String> {
    match expr {
        Expr::Ident(n) | Expr::Ref(n) | Expr::GenName(n) => {
            let s = n.as_str();
            let bare = s.strip_prefix('.').unwrap_or(s);
            if model_fields.contains(bare) {
                Some(bare.to_string())
            } else {
                None
            }
        }
        Expr::Dot(base, field) => {
            let base_is_self = matches!(
                base.as_ref(),
                Expr::Ident(n) if matches!(n.as_str(), "." | "self" | "this" | "")
            );
            if base_is_self && model_fields.contains(field.as_str()) {
                Some(field.to_string())
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Escape a Rust string into a valid C11 string literal (including quotes),
/// translating common UI Unicode symbols to LVGL Montserrat built-in glyphs/ASCII
/// so embedded fonts never show missing-glyph boxes.
pub fn c_str_lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '✓' | '✔' => out.push_str("\\xef\\x80\\x8c"), // LV_SYMBOL_OK
            '×' => out.push('x'),
            '–' | '—' => out.push('-'),
            '…' => out.push_str("..."),
            '•' | '●' => out.push_str("\\xef\\x84\\x91"), // LV_SYMBOL_BULLET
            '▶' => out.push_str("\\xef\\x81\\x8b"),       // LV_SYMBOL_PLAY
            '⏸' => out.push_str("\\xef\\x81\\x8c"),       // LV_SYMBOL_PAUSE
            c if (c as u32) < 0x20 => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Sanitize an identifier for C11 (alphanumeric + underscore, non-empty).
pub fn c_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for (i, ch) in raw.chars().enumerate() {
        let valid = ch.is_ascii_alphanumeric() || ch == '_';
        if i == 0 && ch.is_ascii_digit() {
            out.push('_');
        }
        out.push(if valid { ch } else { '_' });
    }
    if out.is_empty() {
        out.push('_');
    }
    // Guard against C11 reserved keywords when used as variable/field names.
    match out.as_str() {
        "auto" | "break" | "case" | "char" | "const" | "continue" | "default" | "do"
        | "double" | "else" | "enum" | "extern" | "float" | "for" | "goto" | "if" | "inline"
        | "int" | "long" | "register" | "restrict" | "return" | "short" | "signed" | "sizeof"
        | "static" | "struct" | "switch" | "typedef" | "union" | "unsigned" | "void"
        | "volatile" | "while" => format!("v_{}", out),
        _ => out,
    }
}

/// Convert PascalCase or mixed identifier to UPPER_SNAKE_CASE.
pub fn to_upper_snake(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 4);
    let mut prev_lower = false;
    for ch in raw.chars() {
        if !ch.is_ascii_alphanumeric() {
            if !out.ends_with('_') && !out.is_empty() {
                out.push('_');
            }
            prev_lower = false;
        } else if ch.is_ascii_uppercase() {
            if prev_lower && !out.ends_with('_') {
                out.push('_');
            }
            out.push(ch);
            prev_lower = false;
        } else {
            out.push(ch.to_ascii_uppercase());
            prev_lower = true;
        }
    }
    if out.is_empty() {
        "WIDGET".to_string()
    } else {
        out
    }
}

/// Convert PascalCase to lower_snake_case.
pub fn to_lower_snake(raw: &str) -> String {
    to_upper_snake(raw).to_ascii_lowercase()
}

pub fn c_op(op: &Op) -> &'static str {
    match op {
        Op::Add => "+",
        Op::Sub => "-",
        Op::Mul => "*",
        Op::Div => "/",
        Op::Mod => "%",
        Op::Eq => "==",
        Op::Neq => "!=",
        Op::Lt => "<",
        Op::Le => "<=",
        Op::Gt => ">",
        Op::Ge => ">=",
        Op::And => "&&",
        Op::Or => "||",
        Op::Not => "!",
        Op::Asn => "=",
        Op::AddEq => "+=",
        Op::SubEq => "-=",
        Op::MulEq => "*=",
        Op::DivEq => "/=",
        _ => "==",
    }
}

/// Extract the single expression from an `If` branch body (used for ternary expressions).
pub fn body_last_expr(body: &auto_ui_dialect::ir::Body) -> Option<&Expr> {
    for stmt in body.stmts.iter().rev() {
        match stmt {
            Stmt::Expr(e) => return Some(e),
            Stmt::Return(e) => return Some(e),
            _ => {}
        }
    }
    None
}

/// Lower an AURA IR `Expr` into a C11 expression using full `ExprCtx`,
/// recording every referenced model field into `deps`.
pub fn expr_to_c_ctx(expr: &Expr, ctx: &mut ExprCtx<'_>, deps: &mut BTreeSet<String>) -> String {
    match expr {
        Expr::Int(n) => format!("{}", n),
        Expr::Uint(n) => format!("{}u", n),
        Expr::I8(n) => format!("{}", n),
        Expr::U8(n) => format!("{}u", n),
        Expr::I64(n) => format!("{}LL", n),
        Expr::U64(n) => format!("{}ULL", n),
        Expr::Byte(n) => format!("{}u", n),
        Expr::Float(v, _) | Expr::Double(v, _) => {
            if v.fract() == 0.0 {
                format!("{:.1}f", v)
            } else {
                format!("{}f", v)
            }
        }
        Expr::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        Expr::Char(c) => format!("{}", *c as u32),
        Expr::Str(s) | Expr::CStr(s) => c_str_lit(s.as_str()),
        Expr::Ident(name) | Expr::Ref(name) | Expr::GenName(name) => {
            let s = name.as_str();
            if let Some(stripped) = s.strip_prefix('.') {
                if let Some(cm) = ctx.computed.get(stripped) {
                    deps.extend(cm.deps.iter().cloned());
                    return format!("{}_computed_{}(m)", ctx.prefix, cm.c_name);
                }
                if ctx.model_fields.contains(stripped) {
                    deps.insert(stripped.to_string());
                }
                return format!("m->{}", c_ident(stripped));
            }
            if let Some(lv) = ctx.loop_vars.get(s) {
                return match lv {
                    LoopVal::Int(n) => format!("{}", n),
                    LoopVal::Str(lit) => c_str_lit(lit),
                    LoopVal::FieldElem { field, idx, .. } => {
                        deps.insert(field.clone());
                        format!("m->{}[{}]", c_ident(field), idx)
                    }
                };
            }
            if ctx.local_types.contains_key(s) {
                return c_ident(s);
            }
            if let Some(cm) = ctx.computed.get(s) {
                deps.extend(cm.deps.iter().cloned());
                return format!("{}_computed_{}(m)", ctx.prefix, cm.c_name);
            }
            if ctx.model_fields.contains(s) {
                deps.insert(s.to_string());
                return format!("m->{}", c_ident(s));
            }
            c_ident(s)
        }
        Expr::Dot(base, field) => {
            let f = field.as_str();
            let base_is_self = matches!(
                base.as_ref(),
                Expr::Ident(n) if matches!(n.as_str(), "." | "self" | "this" | "")
            );
            if base_is_self {
                if let Some(cm) = ctx.computed.get(f) {
                    deps.extend(cm.deps.iter().cloned());
                    return format!("{}_computed_{}(m)", ctx.prefix, cm.c_name);
                }
                if ctx.model_fields.contains(f) {
                    deps.insert(f.to_string());
                }
                return format!("m->{}", c_ident(f));
            }
            if ctx.computed.contains_key(f) && matches!(base.as_ref(), Expr::Ident(n) if n.is_empty()) {
                let cm = &ctx.computed[f];
                deps.extend(cm.deps.iter().cloned());
                return format!("{}_computed_{}(m)", ctx.prefix, cm.c_name);
            }
            let lhs = expr_to_c_ctx(base, ctx, deps);
            format!("{}.{}", lhs, c_ident(f))
        }
        Expr::Index(arr, idx) => {
            let idx_c = expr_to_c_ctx(idx, ctx, deps);
            if let Some(field) = extract_model_field_name(arr, ctx.model_fields) {
                deps.insert(field.clone());
                if let Some(am) = ctx.array_fields.get(&field) {
                    // Bounds-clamped safe access on freestanding MCU.
                    let max_idx = am.len.saturating_sub(1);
                    return format!(
                        "m->{}[((size_t)({}) < {}u ? (size_t)({}) : {}u)]",
                        c_ident(&field),
                        idx_c,
                        am.len,
                        idx_c,
                        max_idx
                    );
                }
                return format!("m->{}[{}]", c_ident(&field), idx_c);
            }
            let arr_c = expr_to_c_ctx(arr, ctx, deps);
            format!("{}[{}]", arr_c, idx_c)
        }
        Expr::Unary(op, inner) => {
            let rhs = expr_to_c_ctx(inner, ctx, deps);
            format!("({}{})", c_op(op), rhs)
        }
        Expr::Bina(lhs, op, rhs) => {
            if matches!(op, Op::Eq | Op::Neq) {
                let lt = infer_expr_type(lhs, ctx);
                let rt = infer_expr_type(rhs, ctx);
                if is_str_type(&lt) || is_str_type(&rt) {
                    *ctx.uses_streq = true;
                    let l = expr_to_c_ctx(lhs, ctx, deps);
                    let r = expr_to_c_ctx(rhs, ctx, deps);
                    return if matches!(op, Op::Eq) {
                        format!("{}_streq({}, {})", ctx.prefix, l, r)
                    } else {
                        format!("(!{}_streq({}, {}))", ctx.prefix, l, r)
                    };
                }
            }
            let l = expr_to_c_ctx(lhs, ctx, deps);
            let r = expr_to_c_ctx(rhs, ctx, deps);
            format!("({} {} {})", l, c_op(op), r)
        }
        Expr::If(if_expr) => {
            let else_c = if_expr
                .else_
                .as_ref()
                .and_then(body_last_expr)
                .map(|e| expr_to_c_ctx(e, ctx, deps))
                .unwrap_or_else(|| "0".to_string());
            let mut acc = else_c;
            for branch in if_expr.branches.iter().rev() {
                let cond_c = expr_to_c_ctx(&branch.cond, ctx, deps);
                let then_c = body_last_expr(&branch.body)
                    .map(|e| expr_to_c_ctx(e, ctx, deps))
                    .unwrap_or_else(|| "0".to_string());
                acc = format!("(({}) ? ({}) : ({}))", cond_c, then_c, acc);
            }
            acc
        }
        Expr::Call(call) => {
            let arg_exprs: Vec<String> = call
                .args
                .args
                .iter()
                .map(|a| expr_to_c_ctx(&a.get_expr(), ctx, deps))
                .collect();
            match call.name.as_ref() {
                Expr::Dot(obj, method) => {
                    let m = method.as_str();
                    if matches!(obj.as_ref(), Expr::Ident(n) if n.as_str() == "math") {
                        match m {
                            "round" if arg_exprs.len() == 1 => {
                                *ctx.uses_math_round = true;
                                return format!("{}_math_round((float)({}))", ctx.prefix, arg_exprs[0]);
                            }
                            "floor" if arg_exprs.len() == 1 => {
                                *ctx.uses_math_floor = true;
                                return format!("{}_math_floor((float)({}))", ctx.prefix, arg_exprs[0]);
                            }
                            "abs" if arg_exprs.len() == 1 => {
                                *ctx.uses_math_abs = true;
                                return format!("{}_math_abs((float)({}))", ctx.prefix, arg_exprs[0]);
                            }
                            "min" if arg_exprs.len() == 2 => {
                                return format!(
                                    "(({0}) < ({1}) ? ({0}) : ({1}))",
                                    arg_exprs[0], arg_exprs[1]
                                );
                            }
                            "max" if arg_exprs.len() == 2 => {
                                return format!(
                                    "(({0}) > ({1}) ? ({0}) : ({1}))",
                                    arg_exprs[0], arg_exprs[1]
                                );
                            }
                            _ => {}
                        }
                    }
                    if m == "len" && arg_exprs.is_empty() {
                        if let Some(field) = extract_model_field_name(obj, ctx.model_fields) {
                            if let Some(am) = ctx.array_fields.get(&field) {
                                return format!("((int32_t){})", am.len);
                            }
                        }
                        let obj_ty = infer_expr_type(obj, ctx);
                        if is_str_type(&obj_ty) {
                            *ctx.uses_strlen = true;
                            let obj_c = expr_to_c_ctx(obj, ctx, deps);
                            return format!("{}_strlen({})", ctx.prefix, obj_c);
                        }
                    }
                    "0".to_string()
                }
                Expr::Ident(n) => match n.as_str() {
                    "print" | "println" => "0".to_string(),
                    "abs" if arg_exprs.len() == 1 => {
                        format!("(({0}) < 0 ? -({0}) : ({0}))", arg_exprs[0])
                    }
                    "min" if arg_exprs.len() == 2 => {
                        format!("(({0}) < ({1}) ? ({0}) : ({1}))", arg_exprs[0], arg_exprs[1])
                    }
                    "max" if arg_exprs.len() == 2 => {
                        format!("(({0}) > ({1}) ? ({0}) : ({1}))", arg_exprs[0], arg_exprs[1])
                    }
                    _ => "0".to_string(),
                },
                _ => "0".to_string(),
            }
        }
        Expr::Cast { expr, .. } | Expr::To { expr, .. } => expr_to_c_ctx(expr, ctx, deps),
        Expr::Nil | Expr::Null => "NULL".to_string(),
        _ => "0".to_string(),
    }
}

/// Evaluate a constant integer expression (also consulting active loop variables).
pub fn eval_const_int_with_loop(expr: &Expr, loop_vars: &HashMap<String, LoopVal>) -> Option<i32> {
    match expr {
        Expr::Int(n) => Some(*n),
        Expr::Uint(n) => Some(*n as i32),
        Expr::I8(n) => Some(*n as i32),
        Expr::U8(n) => Some(*n as i32),
        Expr::I64(n) => Some(*n as i32),
        Expr::U64(n) => Some(*n as i32),
        Expr::Float(v, _) | Expr::Double(v, _) => Some(*v as i32),
        Expr::Unary(Op::Sub, inner) => eval_const_int_with_loop(inner, loop_vars).map(|v| -v),
        Expr::Ident(n) | Expr::Ref(n) => match loop_vars.get(n.as_str()) {
            Some(LoopVal::Int(v)) => Some(*v),
            _ => None,
        },
        Expr::Bina(l, op, r) => {
            let lv = eval_const_int_with_loop(l, loop_vars)?;
            let rv = eval_const_int_with_loop(r, loop_vars)?;
            match op {
                Op::Add => Some(lv.wrapping_add(rv)),
                Op::Sub => Some(lv.wrapping_sub(rv)),
                Op::Mul => Some(lv.wrapping_mul(rv)),
                Op::Div if rv != 0 => Some(lv / rv),
                Op::Mod if rv != 0 => Some(lv % rv),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Evaluate a constant integer literal expression when statically known.
pub fn eval_const_int(expr: &Expr) -> Option<i32> {
    eval_const_int_with_loop(expr, &HashMap::new())
}

/// Extract a static string literal from an `Expr` (also consulting active loop variables).
pub fn eval_const_str_with_loop(expr: &Expr, loop_vars: &HashMap<String, LoopVal>) -> Option<String> {
    match expr {
        Expr::Str(s) | Expr::CStr(s) => Some(s.to_string()),
        Expr::Ident(n) | Expr::Ref(n) => match loop_vars.get(n.as_str()) {
            Some(LoopVal::Str(s)) => Some(s.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// Extract a static string literal from an `Expr` if it is constant.
pub fn eval_const_str(expr: &Expr) -> Option<String> {
    eval_const_str_with_loop(expr, &HashMap::new())
}

/// Convert a stringified AURA condition (from `AuraNode::Conditional::condition`,
/// e.g. `".screen == 0"`, `".email_error != \"\""`, `"!.dark_mode"`, `".tab == \"clock\""`)
/// into freestanding C11 referencing `m-><field>`, using `<prefix>_streq` whenever
/// either side of `==` or `!=` is a string literal or string-typed model field.
pub fn cond_str_to_c_ctx(
    cond: &str,
    ctx: &mut ExprCtx<'_>,
    deps: &mut BTreeSet<String>,
) -> String {
    let trimmed = cond.trim();
    if trimmed.is_empty() {
        return "true".to_string();
    }
    // Split top-level `&&` / `||` recursively so each atomic comparison can detect string `==`/`!=`.
    if let Some((lhs, op, rhs)) = split_top_level_binop(trimmed, &["||", "&&"]) {
        let l = cond_str_to_c_ctx(lhs, ctx, deps);
        let r = cond_str_to_c_ctx(rhs, ctx, deps);
        return format!("(({}) {} ({}))", l, op, r);
    }
    if let Some((lhs, op, rhs)) = split_top_level_binop(trimmed, &["==", "!="]) {
        let l_is_str = cond_atom_is_str(lhs.trim(), ctx);
        let r_is_str = cond_atom_is_str(rhs.trim(), ctx);
        let l_c = rewrite_cond_tokens(lhs.trim(), ctx, deps);
        let r_c = rewrite_cond_tokens(rhs.trim(), ctx, deps);
        if l_is_str || r_is_str {
            *ctx.uses_streq = true;
            return if op == "==" {
                format!("{}_streq({}, {})", ctx.prefix, l_c, r_c)
            } else {
                format!("(!{}_streq({}, {}))", ctx.prefix, l_c, r_c)
            };
        }
        return format!("({} {} {})", l_c, op, r_c);
    }
    rewrite_cond_tokens(trimmed, ctx, deps)
}

fn split_top_level_binop<'a>(s: &'a str, ops: &[&'static str]) -> Option<(&'a str, &'static str, &'a str)> {
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if in_str {
            if c == '\\' {
                i += 2;
                continue;
            }
            if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
            i += 1;
            continue;
        }
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            for &op in ops {
                if s[i..].starts_with(op) {
                    return Some((&s[..i], op, &s[i + op.len()..]));
                }
            }
        }
        i += 1;
    }
    None
}

fn cond_atom_is_str(atom: &str, ctx: &ExprCtx<'_>) -> bool {
    let a = atom.trim();
    if a.starts_with('"') && a.ends_with('"') {
        return true;
    }
    let bare = a.strip_prefix('.').unwrap_or(a);
    if let Some(lv) = ctx.loop_vars.get(bare) {
        return match lv {
            LoopVal::Str(_) => true,
            LoopVal::FieldElem { elem_ty, .. } => is_str_type(elem_ty),
            LoopVal::Int(_) => false,
        };
    }
    if let Some(cm) = ctx.computed.get(bare) {
        return is_str_type(&cm.ret_ty);
    }
    if let Some(ty) = ctx.model_types.get(bare) {
        return is_str_type(ty);
    }
    false
}

fn rewrite_cond_tokens(
    cond: &str,
    ctx: &mut ExprCtx<'_>,
    deps: &mut BTreeSet<String>,
) -> String {
    let bytes = cond.as_bytes();
    let mut out = String::with_capacity(cond.len() + 16);
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch == '"' {
            out.push('"');
            i += 1;
            while i < bytes.len() {
                let c = bytes[i] as char;
                out.push(c);
                i += 1;
                if c == '\\' && i < bytes.len() {
                    out.push(bytes[i] as char);
                    i += 1;
                } else if c == '"' {
                    break;
                }
            }
            continue;
        }
        if ch == '.' && i + 1 < bytes.len() && (bytes[i + 1] as char).is_ascii_alphabetic() {
            let prev_is_ident = i > 0
                && ((bytes[i - 1] as char).is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            if !prev_is_ident {
                let start = i + 1;
                let mut end = start;
                while end < bytes.len()
                    && ((bytes[end] as char).is_ascii_alphanumeric() || bytes[end] == b'_')
                {
                    end += 1;
                }
                let field = &cond[start..end];
                if let Some(cm) = ctx.computed.get(field) {
                    deps.extend(cm.deps.iter().cloned());
                    out.push_str(&format!("{}_computed_{}(m)", ctx.prefix, cm.c_name));
                } else {
                    if ctx.model_fields.contains(field) {
                        deps.insert(field.to_string());
                    }
                    out.push_str("m->");
                    out.push_str(&c_ident(field));
                }
                i = end;
                continue;
            }
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            let mut end = start;
            while end < bytes.len()
                && ((bytes[end] as char).is_ascii_alphanumeric() || bytes[end] == b'_')
            {
                end += 1;
            }
            let ident = &cond[start..end];
            if let Some(lv) = ctx.loop_vars.get(ident) {
                match lv {
                    LoopVal::Int(n) => out.push_str(&format!("{}", n)),
                    LoopVal::Str(lit) => out.push_str(&c_str_lit(lit)),
                    LoopVal::FieldElem { field, idx, .. } => {
                        deps.insert(field.clone());
                        out.push_str(&format!("m->{}[{}]", c_ident(field), idx));
                    }
                }
            } else {
                out.push_str(ident);
            }
            i = end;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        "true".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Push a typed printf specifier + C argument onto `(fmt_str, args)`.
fn push_fmt_arg(fmt_str: &mut String, args: &mut Vec<String>, c_expr: String, ty: &Type) {
    let is_simple = c_expr
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '>' | '[' | ']'));
    if is_str_type(ty) {
        fmt_str.push_str("%s");
        if is_simple {
            args.push(format!("({0} ? {0} : \"\")", c_expr));
        } else {
            args.push(format!("(({0}) ? ({0}) : \"\")", c_expr));
        }
    } else if matches!(ty, Type::Bool) {
        fmt_str.push_str("%s");
        if is_simple {
            args.push(format!("({} ? \"true\" : \"false\")", c_expr));
        } else {
            args.push(format!("(({}) ? \"true\" : \"false\")", c_expr));
        }
    } else if is_float_type(ty) {
        fmt_str.push_str("%.1f");
        if is_simple {
            args.push(format!("(double){}", c_expr));
        } else {
            args.push(format!("(double)({})", c_expr));
        }
    } else {
        fmt_str.push_str("%d");
        if is_simple {
            args.push(format!("(int){}", c_expr));
        } else {
            args.push(format!("(int)({})", c_expr));
        }
    }
}

/// Lower an `Expr::FStr` AST node into `(printf_fmt_c_literal, printf_args)` for
/// `lv_label_set_text_fmt`, escaping literal `%` as `%%` and recording every
/// referenced model field in `deps`.
pub fn fstr_to_fmt_ctx(
    fstr: &auto_ui_dialect::ir::FStr,
    ctx: &mut ExprCtx<'_>,
    deps: &mut BTreeSet<String>,
) -> (String, Vec<String>) {
    let mut fmt_str = String::new();
    let mut args = Vec::new();
    for part in &fstr.parts {
        match part {
            Expr::Str(s) | Expr::CStr(s) => {
                for ch in s.as_str().chars() {
                    if ch == '%' {
                        fmt_str.push_str("%%");
                    } else {
                        fmt_str.push(ch);
                    }
                }
            }
            other => {
                // If it resolves to a compile-time constant string/int loop var, inline it directly.
                if let Some(s) = eval_const_str_with_loop(other, ctx.loop_vars) {
                    for ch in s.chars() {
                        if ch == '%' {
                            fmt_str.push_str("%%");
                        } else {
                            fmt_str.push(ch);
                        }
                    }
                    continue;
                }
                if let Some(n) = eval_const_int_with_loop(other, ctx.loop_vars) {
                    fmt_str.push_str(&format!("{}", n));
                    continue;
                }
                let ty = infer_expr_type(other, ctx);
                let c_expr = expr_to_c_ctx(other, ctx, deps);
                push_fmt_arg(&mut fmt_str, &mut args, c_expr, &ty);
            }
        }
    }
    (c_str_lit(&fmt_str), args)
}

/// Lower an `AuraTextContent::Interpolated` template (e.g. `"Brightness: ${.brightness}%"`)
/// into a `(printf_fmt_c_literal, printf_args)` pair suitable for `lv_label_set_text_fmt`.
pub fn interpolated_to_fmt_ctx(
    template: &str,
    ctx: &mut ExprCtx<'_>,
    deps: &mut BTreeSet<String>,
) -> (String, Vec<String>) {
    let mut fmt_str = String::with_capacity(template.len() + 8);
    let mut args = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find("${") {
        let prefix = &rest[..open];
        for ch in prefix.chars() {
            if ch == '%' {
                fmt_str.push_str("%%");
            } else {
                fmt_str.push(ch);
            }
        }
        let after_open = &rest[open + 2..];
        let Some(close) = after_open.find('}') else {
            fmt_str.push_str("${");
            rest = after_open;
            break;
        };
        let raw_expr = after_open[..close].trim();
        let field_name = raw_expr.strip_prefix('.').unwrap_or(raw_expr).trim();
        if let Some(lv) = ctx.loop_vars.get(field_name) {
            match lv {
                LoopVal::Int(n) => fmt_str.push_str(&format!("{}", n)),
                LoopVal::Str(s) => {
                    for ch in s.chars() {
                        if ch == '%' {
                            fmt_str.push_str("%%");
                        } else {
                            fmt_str.push(ch);
                        }
                    }
                }
                LoopVal::FieldElem {
                    field,
                    idx,
                    elem_ty,
                } => {
                    deps.insert(field.clone());
                    let c_expr = format!("m->{}[{}]", c_ident(field), idx);
                    push_fmt_arg(&mut fmt_str, &mut args, c_expr, elem_ty);
                }
            }
        } else if let Some(cm) = ctx.computed.get(field_name) {
            deps.extend(cm.deps.iter().cloned());
            let c_expr = format!("{}_computed_{}(m)", ctx.prefix, cm.c_name);
            let ty = cm.ret_ty.clone();
            push_fmt_arg(&mut fmt_str, &mut args, c_expr, &ty);
        } else if ctx.model_fields.contains(field_name) {
            deps.insert(field_name.to_string());
            let c_expr = format!("m->{}", c_ident(field_name));
            let ty = ctx
                .model_types
                .get(field_name)
                .cloned()
                .unwrap_or(Type::Int);
            push_fmt_arg(&mut fmt_str, &mut args, c_expr, &ty);
        } else {
            let is_str = cond_atom_is_str(raw_expr, ctx);
            let c_expr = cond_str_to_c_ctx(raw_expr, ctx, deps);
            let ty = if is_str { Type::StrSlice } else { Type::Int };
            push_fmt_arg(&mut fmt_str, &mut args, c_expr, &ty);
        }
        rest = &after_open[close + 1..];
    }
    for ch in rest.chars() {
        if ch == '%' {
            fmt_str.push_str("%%");
        } else {
            fmt_str.push(ch);
        }
    }
    (c_str_lit(&fmt_str), args)
}
