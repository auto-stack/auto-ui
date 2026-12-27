//! Expression, interpolation, and condition lowering from AURA IR to freestanding C11.
//!
//! Tracks every referenced model field in `deps` so the LVGL generator can compute
//! exact compile-time `DIRTY_*` bitmasks for zero-rebuild incremental updates.

use auto_ui_dialect::ir::{Expr, Op, Stmt, Type};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Map an AURA model field type to its freestanding C11 struct field type.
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

/// Escape a Rust string into a valid C11 string literal (including quotes).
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
    out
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

fn c_op(op: &Op) -> &'static str {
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

/// Lower an AURA IR `Expr` into a C11 expression referencing `m-><field>`,
/// recording every referenced model field into `deps`.
pub fn expr_to_c(
    expr: &Expr,
    model_fields: &HashSet<String>,
    deps: &mut BTreeSet<String>,
) -> String {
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
                let field = c_ident(stripped);
                if model_fields.contains(stripped) {
                    deps.insert(stripped.to_string());
                }
                format!("m->{}", field)
            } else if model_fields.contains(s) {
                deps.insert(s.to_string());
                format!("m->{}", c_ident(s))
            } else {
                c_ident(s)
            }
        }
        Expr::Dot(base, field) => {
            let f = field.as_str();
            let base_is_self = matches!(
                base.as_ref(),
                Expr::Ident(n) if n.as_str() == "self" || n.as_str() == "this" || n.as_str().is_empty()
            );
            if base_is_self || model_fields.contains(f) {
                if model_fields.contains(f) {
                    deps.insert(f.to_string());
                }
                format!("m->{}", c_ident(f))
            } else {
                let lhs = expr_to_c(base, model_fields, deps);
                format!("{}.{}", lhs, c_ident(f))
            }
        }
        Expr::Unary(op, inner) => {
            let rhs = expr_to_c(inner, model_fields, deps);
            format!("({}{})", c_op(op), rhs)
        }
        Expr::Bina(lhs, op, rhs) => {
            let l = expr_to_c(lhs, model_fields, deps);
            let r = expr_to_c(rhs, model_fields, deps);
            format!("({} {} {})", l, c_op(op), r)
        }
        Expr::If(if_expr) => {
            let else_c = if_expr
                .else_
                .as_ref()
                .and_then(body_last_expr)
                .map(|e| expr_to_c(e, model_fields, deps))
                .unwrap_or_else(|| "\"\"".to_string());
            let mut acc = else_c;
            for branch in if_expr.branches.iter().rev() {
                let cond_c = expr_to_c(&branch.cond, model_fields, deps);
                let then_c = body_last_expr(&branch.body)
                    .map(|e| expr_to_c(e, model_fields, deps))
                    .unwrap_or_else(|| "\"\"".to_string());
                acc = format!("(({}) ? ({}) : ({}))", cond_c, then_c, acc);
            }
            acc
        }
        Expr::Cast { expr, .. } | Expr::To { expr, .. } => expr_to_c(expr, model_fields, deps),
        Expr::Nil | Expr::Null => "NULL".to_string(),
        _ => "0".to_string(),
    }
}

/// Evaluate a constant integer literal expression when statically known.
pub fn eval_const_int(expr: &Expr) -> Option<i32> {
    match expr {
        Expr::Int(n) => Some(*n),
        Expr::Uint(n) => Some(*n as i32),
        Expr::I8(n) => Some(*n as i32),
        Expr::U8(n) => Some(*n as i32),
        Expr::I64(n) => Some(*n as i32),
        Expr::U64(n) => Some(*n as i32),
        Expr::Float(v, _) | Expr::Double(v, _) => Some(*v as i32),
        Expr::Unary(Op::Sub, inner) => eval_const_int(inner).map(|v| -v),
        _ => None,
    }
}

/// Extract a static string literal from an `Expr` if it is constant.
pub fn eval_const_str(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Str(s) | Expr::CStr(s) => Some(s.to_string()),
        _ => None,
    }
}

/// Convert a stringified AURA condition (from `AuraNode::Conditional::condition`,
/// e.g. `".screen == 0"`, `"!.dark_mode"`, `".count > 0 && .ready"`) into C11
/// referencing `m-><field>`, collecting all read model fields into `deps`.
pub fn cond_str_to_c(
    cond: &str,
    model_fields: &HashSet<String>,
    deps: &mut BTreeSet<String>,
) -> String {
    let bytes = cond.as_bytes();
    let mut out = String::with_capacity(cond.len() + 16);
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch == '"' {
            // Preserve string literals verbatim.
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
            // Check previous non-ws char is not alphanumeric (i.e. not `obj.field`).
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
                if model_fields.contains(field) {
                    deps.insert(field.to_string());
                }
                out.push_str("m->");
                out.push_str(&c_ident(field));
                i = end;
                continue;
            }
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

/// Lower an `Expr::FStr` AST node into `(printf_fmt_c_literal, printf_args)` for
/// `lv_label_set_text_fmt`, escaping literal `%` as `%%` and recording every
/// referenced model field in `deps`.
pub fn fstr_to_fmt(
    fstr: &auto_ui_dialect::ir::FStr,
    model_fields: &HashSet<String>,
    model_types: &HashMap<String, Type>,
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
                let field_opt: Option<&str> = match other {
                    Expr::Ident(n) | Expr::Ref(n) | Expr::GenName(n) => {
                        let s = n.as_str();
                        Some(s.strip_prefix('.').unwrap_or(s))
                    }
                    Expr::Dot(base, field) => {
                        let self_base = matches!(
                            base.as_ref(),
                            Expr::Ident(n) if n.as_str() == "." || n.as_str() == "self" || n.as_str() == "this" || n.as_str().is_empty()
                        );
                        if self_base || model_fields.contains(field.as_str()) {
                            Some(field.as_str())
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some(field_name) = field_opt.filter(|f| model_fields.contains(*f)) {
                    deps.insert(field_name.to_string());
                    let ident = c_ident(field_name);
                    match model_types.get(field_name) {
                        Some(
                            Type::StrSlice | Type::StrOwned | Type::CStrLit | Type::StrFixed(_),
                        ) => {
                            fmt_str.push_str("%s");
                            args.push(format!("(m->{0} ? m->{0} : \"\")", ident));
                        }
                        Some(Type::Bool) => {
                            fmt_str.push_str("%s");
                            args.push(format!("(m->{} ? \"true\" : \"false\")", ident));
                        }
                        Some(Type::Float) | Some(Type::Double) => {
                            fmt_str.push_str("%.1f");
                            args.push(format!("(double)m->{}", ident));
                        }
                        _ => {
                            fmt_str.push_str("%d");
                            args.push(format!("(int)m->{}", ident));
                        }
                    }
                } else {
                    let c_expr = expr_to_c(other, model_fields, deps);
                    fmt_str.push_str("%d");
                    args.push(format!("(int)({})", c_expr));
                }
            }
        }
    }
    (c_str_lit(&fmt_str), args)
}

/// Lower an `AuraTextContent::Interpolated` template (e.g. `"Brightness: ${.brightness}%"`)
/// into a `(printf_fmt_c_literal, printf_args)` pair suitable for `lv_label_set_text_fmt`,
/// escaping literal `%` as `%%` and tracking every referenced field in `deps`.
pub fn interpolated_to_fmt(
    template: &str,
    model_fields: &HashSet<String>,
    model_types: &HashMap<String, Type>,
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
        if model_fields.contains(field_name) {
            deps.insert(field_name.to_string());
            let ident = c_ident(field_name);
            match model_types.get(field_name) {
                Some(Type::StrSlice | Type::StrOwned | Type::CStrLit | Type::StrFixed(_)) => {
                    fmt_str.push_str("%s");
                    args.push(format!("(m->{0} ? m->{0} : \"\")", ident));
                }
                Some(Type::Bool) => {
                    fmt_str.push_str("%s");
                    args.push(format!("(m->{} ? \"true\" : \"false\")", ident));
                }
                Some(Type::Float) | Some(Type::Double) => {
                    fmt_str.push_str("%.1f");
                    args.push(format!("(double)m->{}", ident));
                }
                _ => {
                    fmt_str.push_str("%d");
                    args.push(format!("(int)m->{}", ident));
                }
            }
        } else {
            // General expression inside ${...}: convert `.field` references and format as int.
            let c_expr = cond_str_to_c(raw_expr, model_fields, deps);
            fmt_str.push_str("%d");
            args.push(format!("(int)({})", c_expr));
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
