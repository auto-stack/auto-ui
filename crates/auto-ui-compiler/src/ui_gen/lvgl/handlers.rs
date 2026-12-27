//! Freestanding C11 lowering for `on {}` event handlers, `computed {}` properties,
//! and `.Init` lifecycle hooks in `a2lvgl` (M-05 Route 1 + Route 2).
//!
//! Emits:
//! - `static <ty> <prefix>_computed_<name>(const <Name>Model *m)` for every `computed`
//! - `uint32_t <prefix>_dispatch_str(<Name>Model *m, int32_t event_id, int32_t arg, const char *str_arg)`
//!   returning the exact compile-time `DIRTY_*` bitmask of every model field mutated
//! - `uint32_t <prefix>_dispatch(<Name>Model *m, int32_t event_id, int32_t arg)`
//! - `void <prefix>_init_self(<Name>Ui *ui, <Name>Model *m)` — zero-C-glue self-wired init

use super::expr::{
    c_default_for_type, c_field_type, c_ident, c_op, expr_to_c_ctx, extract_model_field_name,
    infer_expr_type, is_str_type, to_upper_snake, ArrayFieldMeta, ComputedMeta, ExprCtx, LoopVal,
};
use crate::aura::{AuraComputed, AuraLifecycle, LogicPayload, Type};
use auto_ui_dialect::ir::{Expr, IsBranch, Iter, Op, Stmt};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Lowered C11 code for computed helpers + `on {}` state machine dispatch.
pub struct LoweredHandlers {
    pub computed_fns: String,
    pub dispatch_body: String,
    pub init_model_body: Option<String>,
    pub has_handlers: bool,
}

/// Analyze `computed {}` declarations into `ComputedMeta` with transitive field dependencies.
pub fn analyze_computed(
    computed_defs: &[AuraComputed],
    prefix: &str,
    model_fields: &HashSet<String>,
    model_types: &HashMap<String, Type>,
    array_fields: &HashMap<String, ArrayFieldMeta>,
) -> HashMap<String, ComputedMeta> {
    let mut map: HashMap<String, ComputedMeta> = HashMap::new();
    let empty_loop = HashMap::new();
    let empty_locals = HashMap::new();

    // First pass: register names with placeholder deps & inferred types.
    for c in computed_defs {
        let mut dummy_b1 = false;
        let mut dummy_b2 = false;
        let mut dummy_b3 = false;
        let mut dummy_b4 = false;
        let mut dummy_b5 = false;
        let ctx = ExprCtx {
            prefix,
            model_fields,
            model_types,
            array_fields,
            computed: &map,
            loop_vars: &empty_loop,
            local_types: &empty_locals,
            uses_streq: &mut dummy_b1,
            uses_math_round: &mut dummy_b2,
            uses_math_floor: &mut dummy_b3,
            uses_math_abs: &mut dummy_b4,
            uses_strlen: &mut dummy_b5,
        };
        let ret_ty = infer_expr_type(&c.expr, &ctx);
        map.insert(
            c.name.clone(),
            ComputedMeta {
                c_name: c_ident(&c.name),
                ret_ty,
                deps: BTreeSet::new(),
            },
        );
    }

    // Second pass (fixed-point, 3 iterations): collect transitive model deps + refine types.
    for _ in 0..3 {
        let snapshot = map.clone();
        for c in computed_defs {
            let mut deps = BTreeSet::new();
            let mut dummy_b1 = false;
            let mut dummy_b2 = false;
            let mut dummy_b3 = false;
            let mut dummy_b4 = false;
            let mut dummy_b5 = false;
            let mut ctx = ExprCtx {
                prefix,
                model_fields,
                model_types,
                array_fields,
                computed: &snapshot,
                loop_vars: &empty_loop,
                local_types: &empty_locals,
                uses_streq: &mut dummy_b1,
                uses_math_round: &mut dummy_b2,
                uses_math_floor: &mut dummy_b3,
                uses_math_abs: &mut dummy_b4,
                uses_strlen: &mut dummy_b5,
            };
            let _ = expr_to_c_ctx(&c.expr, &mut ctx, &mut deps);
            let ret_ty = infer_expr_type(&c.expr, &ctx);
            if let Some(entry) = map.get_mut(&c.name) {
                entry.deps = deps;
                entry.ret_ty = ret_ty;
            }
        }
    }

    map
}

/// Strip leading `.`, `Msg::`, and trailing `(params)` from a handler key.
pub fn normalize_handler_variant(raw: &str) -> String {
    let s = raw.trim();
    let without_params = s.split('(').next().unwrap_or(s).trim();
    without_params
        .strip_prefix('.')
        .or_else(|| without_params.rsplit_once("::").map(|(_, r)| r))
        .unwrap_or(without_params)
        .to_string()
}

/// Lower all `computed {}`, `on {}` handlers, and `.Init` lifecycle into freestanding C11.
#[allow(clippy::too_many_arguments)]
pub fn lower_handlers(
    struct_name: &str,
    prefix: &str,
    upper_prefix: &str,
    model_fields: &HashSet<String>,
    model_types: &HashMap<String, Type>,
    array_fields: &HashMap<String, ArrayFieldMeta>,
    computed_defs: &[AuraComputed],
    computed_map: &HashMap<String, ComputedMeta>,
    event_map: &HashMap<String, String>,
    msg_param_types: &HashMap<String, Vec<Type>>,
    handlers: &BTreeMap<String, LogicPayload>,
    handler_params: &HashMap<String, Vec<String>>,
    lifecycle: &[AuraLifecycle],
    uses_streq: &mut bool,
    uses_math_round: &mut bool,
    uses_math_floor: &mut bool,
    uses_math_abs: &mut bool,
    uses_strlen: &mut bool,
) -> LoweredHandlers {
    let empty_loop = HashMap::new();

    // 1. Emit `static <ty> <prefix>_computed_<name>(const <Name>Model *m)`
    let mut computed_fns = String::new();
    for c in computed_defs {
        let meta = &computed_map[&c.name];
        let empty_locals = HashMap::new();
        let mut deps = BTreeSet::new();
        let mut ctx = ExprCtx {
            prefix,
            model_fields,
            model_types,
            array_fields,
            computed: computed_map,
            loop_vars: &empty_loop,
            local_types: &empty_locals,
            uses_streq,
            uses_math_round,
            uses_math_floor,
            uses_math_abs,
            uses_strlen,
        };
        let body_c = expr_to_c_ctx(&c.expr, &mut ctx, &mut deps);
        computed_fns.push_str(&format!(
            "static {} {}_computed_{}(const {}Model *m)\n{{\n    (void)m;\n    return {};\n}}\n\n",
            c_field_type(&meta.ret_ty),
            prefix,
            meta.c_name,
            struct_name,
            body_c
        ));
    }

    // 2. Emit `.Init` lifecycle helper if present.
    let mut init_model_body = None;
    for lc in lifecycle {
        let name_norm = normalize_handler_variant(&lc.name);
        if name_norm.eq_ignore_ascii_case("Init") {
            if let LogicPayload::AstStmts(stmts) = &lc.payload {
                if !stmts.is_empty() {
                    let mut locals = HashMap::new();
                    let mut lines = Vec::new();
                    lower_stmts(
                        stmts,
                        "    ",
                        prefix,
                        upper_prefix,
                        model_fields,
                        model_types,
                        array_fields,
                        computed_map,
                        &mut locals,
                        &mut lines,
                        uses_streq,
                        uses_math_round,
                        uses_math_floor,
                        uses_math_abs,
                        uses_strlen,
                    );
                    if !lines.is_empty() {
                        let mut body = String::new();
                        body.push_str("    uint32_t dirty = 0u;\n    (void)dirty;\n");
                        for l in lines {
                            body.push_str(&l);
                            body.push('\n');
                        }
                        init_model_body = Some(body);
                    }
                }
            }
        }
    }

    // 3. Emit switch cases for every `on {}` handler (including minted inline lambdas).
    let mut cases = String::new();
    let mut emitted_enums = HashSet::new();
    for (pattern, payload) in handlers {
        let variant = normalize_handler_variant(pattern);
        let Some(enum_ident) = event_map.get(&variant) else {
            continue;
        };
        if !emitted_enums.insert(enum_ident.clone()) {
            continue;
        }
        let LogicPayload::AstStmts(stmts) = payload else {
            continue;
        };
        let param_names = handler_params
            .get(pattern)
            .or_else(|| handler_params.get(&format!(".{}", variant)))
            .or_else(|| handler_params.get(&variant))
            .cloned()
            .unwrap_or_default();
        let param_tys = msg_param_types.get(&variant).cloned().unwrap_or_default();

        let mut locals: HashMap<String, Type> = HashMap::new();
        let mut preamble = Vec::new();
        if param_names.len() == 1 {
            let pname = c_ident(&param_names[0]);
            let pty = param_tys.first().cloned().unwrap_or(Type::Int);
            locals.insert(param_names[0].clone(), pty.clone());
            if is_str_type(&pty) {
                preamble.push(format!(
                    "        const char *{} = str_arg ? str_arg : \"\";",
                    pname
                ));
                preamble.push(format!("        (void){};", pname));
            } else if matches!(pty, Type::Bool) {
                preamble.push(format!("        bool {} = (arg != 0);", pname));
                preamble.push(format!("        (void){};", pname));
            } else {
                preamble.push(format!(
                    "        {} {} = ({})arg;",
                    c_field_type(&pty),
                    pname,
                    c_field_type(&pty)
                ));
                preamble.push(format!("        (void){};", pname));
            }
        } else if param_names.len() == 2 {
            // Pack 2 int16 coordinates `(x << 16) | (y & 0xffff)` inside `arg` (e.g. Reveal(x, y)).
            let p0 = c_ident(&param_names[0]);
            let p1 = c_ident(&param_names[1]);
            locals.insert(param_names[0].clone(), Type::Int);
            locals.insert(param_names[1].clone(), Type::Int);
            preamble.push(format!("        int32_t {} = (int32_t)(arg >> 16);", p0));
            preamble.push(format!(
                "        int32_t {} = (int32_t)(int16_t)(arg & 0xffff);",
                p1
            ));
            preamble.push(format!("        (void){}; (void){};", p0, p1));
        }

        let mut lines = Vec::new();
        lower_stmts(
            stmts,
            "        ",
            prefix,
            upper_prefix,
            model_fields,
            model_types,
            array_fields,
            computed_map,
            &mut locals,
            &mut lines,
            uses_streq,
            uses_math_round,
            uses_math_floor,
            uses_math_abs,
            uses_strlen,
        );

        cases.push_str(&format!("    case {}: {{\n", enum_ident));
        for p in preamble {
            cases.push_str(&p);
            cases.push('\n');
        }
        for l in lines {
            cases.push_str(&l);
            cases.push('\n');
        }
        cases.push_str("        break;\n    }\n");
    }

    let has_handlers = !cases.is_empty();
    let mut dispatch_body = String::new();
    dispatch_body.push_str("    uint32_t dirty = 0u;\n");
    dispatch_body.push_str("    (void)m;\n");
    dispatch_body.push_str("    (void)arg;\n");
    dispatch_body.push_str("    (void)str_arg;\n");
    if has_handlers {
        dispatch_body.push_str("    switch (event_id) {\n");
        dispatch_body.push_str(&cases);
        dispatch_body.push_str("    default:\n        break;\n    }\n");
    } else {
        dispatch_body.push_str("    (void)event_id;\n");
    }
    dispatch_body.push_str("    return dirty;\n");

    LoweredHandlers {
        computed_fns,
        dispatch_body,
        init_model_body,
        has_handlers,
    }
}

#[allow(clippy::too_many_arguments)]
fn lower_stmts(
    stmts: &[Stmt],
    indent: &str,
    prefix: &str,
    upper_prefix: &str,
    model_fields: &HashSet<String>,
    model_types: &HashMap<String, Type>,
    array_fields: &HashMap<String, ArrayFieldMeta>,
    computed_map: &HashMap<String, ComputedMeta>,
    locals: &mut HashMap<String, Type>,
    out: &mut Vec<String>,
    uses_streq: &mut bool,
    uses_math_round: &mut bool,
    uses_math_floor: &mut bool,
    uses_math_abs: &mut bool,
    uses_strlen: &mut bool,
) {
    let empty_loop = HashMap::new();
    for stmt in stmts {
        match stmt {
            Stmt::Expr(expr) => {
                lower_expr_stmt(
                    expr,
                    indent,
                    prefix,
                    upper_prefix,
                    model_fields,
                    model_types,
                    array_fields,
                    computed_map,
                    locals,
                    out,
                    uses_streq,
                    uses_math_round,
                    uses_math_floor,
                    uses_math_abs,
                    uses_strlen,
                );
            }
            Stmt::Store(s) => {
                let mut deps = BTreeSet::new();
                let mut ctx = ExprCtx {
                    prefix,
                    model_fields,
                    model_types,
                    array_fields,
                    computed: computed_map,
                    loop_vars: &empty_loop,
                    local_types: locals,
                    uses_streq,
                    uses_math_round,
                    uses_math_floor,
                    uses_math_abs,
                    uses_strlen,
                };
                let inferred = if !matches!(s.ty, Type::Void | Type::Unknown) {
                    s.ty.clone()
                } else {
                    infer_expr_type(&s.expr, &ctx)
                };
                let rhs_c = if matches!(s.expr, Expr::Nil) {
                    c_default_for_type(&inferred).to_string()
                } else {
                    expr_to_c_ctx(&s.expr, &mut ctx, &mut deps)
                };
                let cname = c_ident(s.name.as_str());
                locals.insert(s.name.to_string(), inferred.clone());
                out.push(format!(
                    "{}{} {} = {};",
                    indent,
                    c_field_type(&inferred),
                    cname,
                    rhs_c
                ));
                out.push(format!("{}(void){};", indent, cname));
            }
            Stmt::If(if_stmt) => {
                for (idx, br) in if_stmt.branches.iter().enumerate() {
                    let mut deps = BTreeSet::new();
                    let mut ctx = ExprCtx {
                        prefix,
                        model_fields,
                        model_types,
                        array_fields,
                        computed: computed_map,
                        loop_vars: &empty_loop,
                        local_types: locals,
                        uses_streq,
                        uses_math_round,
                        uses_math_floor,
                        uses_math_abs,
                        uses_strlen,
                    };
                    let cond_c = expr_to_c_ctx(&br.cond, &mut ctx, &mut deps);
                    let kw = if idx == 0 { "if" } else { "} else if" };
                    out.push(format!("{}{} ({}) {{", indent, kw, cond_c));
                    let mut inner_locals = locals.clone();
                    let inner_indent = format!("{}    ", indent);
                    lower_stmts(
                        &br.body.stmts,
                        &inner_indent,
                        prefix,
                        upper_prefix,
                        model_fields,
                        model_types,
                        array_fields,
                        computed_map,
                        &mut inner_locals,
                        out,
                        uses_streq,
                        uses_math_round,
                        uses_math_floor,
                        uses_math_abs,
                        uses_strlen,
                    );
                }
                if let Some(el) = &if_stmt.else_ {
                    out.push(format!("{}}} else {{", indent));
                    let mut inner_locals = locals.clone();
                    let inner_indent = format!("{}    ", indent);
                    lower_stmts(
                        &el.stmts,
                        &inner_indent,
                        prefix,
                        upper_prefix,
                        model_fields,
                        model_types,
                        array_fields,
                        computed_map,
                        &mut inner_locals,
                        out,
                        uses_streq,
                        uses_math_round,
                        uses_math_floor,
                        uses_math_abs,
                        uses_strlen,
                    );
                }
                if !if_stmt.branches.is_empty() {
                    out.push(format!("{}}}", indent));
                }
            }
            Stmt::Is(is_stmt) => {
                let mut deps = BTreeSet::new();
                let mut ctx = ExprCtx {
                    prefix,
                    model_fields,
                    model_types,
                    array_fields,
                    computed: computed_map,
                    loop_vars: &empty_loop,
                    local_types: locals,
                    uses_streq,
                    uses_math_round,
                    uses_math_floor,
                    uses_math_abs,
                    uses_strlen,
                };
                let target_ty = infer_expr_type(&is_stmt.target, &ctx);
                let target_c = expr_to_c_ctx(&is_stmt.target, &mut ctx, &mut deps);
                let target_is_str = is_str_type(&target_ty);

                let mut opened = false;
                for br in &is_stmt.branches {
                    match br {
                        IsBranch::EqBranch(exprs, body) => {
                            let mut conds = Vec::new();
                            for pe in exprs {
                                let mut pdeps = BTreeSet::new();
                                let mut pctx = ExprCtx {
                                    prefix,
                                    model_fields,
                                    model_types,
                                    array_fields,
                                    computed: computed_map,
                                    loop_vars: &empty_loop,
                                    local_types: locals,
                                    uses_streq,
                                    uses_math_round,
                                    uses_math_floor,
                                    uses_math_abs,
                                    uses_strlen,
                                };
                                let p_ty = infer_expr_type(pe, &pctx);
                                let p_c = expr_to_c_ctx(pe, &mut pctx, &mut pdeps);
                                if target_is_str || is_str_type(&p_ty) {
                                    *uses_streq = true;
                                    conds.push(format!("{}_streq({}, {})", prefix, target_c, p_c));
                                } else {
                                    conds.push(format!("(({}) == ({}))", target_c, p_c));
                                }
                            }
                            let cond_expr = if conds.is_empty() {
                                "false".to_string()
                            } else {
                                conds.join(" || ")
                            };
                            let kw = if !opened { "if" } else { "} else if" };
                            opened = true;
                            out.push(format!("{}{} ({}) {{", indent, kw, cond_expr));
                            let mut inner_locals = locals.clone();
                            let inner_indent = format!("{}    ", indent);
                            lower_stmts(
                                &body.stmts,
                                &inner_indent,
                                prefix,
                                upper_prefix,
                                model_fields,
                                model_types,
                                array_fields,
                                computed_map,
                                &mut inner_locals,
                                out,
                                uses_streq,
                                uses_math_round,
                                uses_math_floor,
                                uses_math_abs,
                                uses_strlen,
                            );
                        }
                        IsBranch::IfBranch(cond_e, body) => {
                            let mut cdeps = BTreeSet::new();
                            let mut cctx = ExprCtx {
                                prefix,
                                model_fields,
                                model_types,
                                array_fields,
                                computed: computed_map,
                                loop_vars: &empty_loop,
                                local_types: locals,
                                uses_streq,
                                uses_math_round,
                                uses_math_floor,
                                uses_math_abs,
                                uses_strlen,
                            };
                            let cond_c = expr_to_c_ctx(cond_e, &mut cctx, &mut cdeps);
                            let kw = if !opened { "if" } else { "} else if" };
                            opened = true;
                            out.push(format!("{}{} ({}) {{", indent, kw, cond_c));
                            let mut inner_locals = locals.clone();
                            let inner_indent = format!("{}    ", indent);
                            lower_stmts(
                                &body.stmts,
                                &inner_indent,
                                prefix,
                                upper_prefix,
                                model_fields,
                                model_types,
                                array_fields,
                                computed_map,
                                &mut inner_locals,
                                out,
                                uses_streq,
                                uses_math_round,
                                uses_math_floor,
                                uses_math_abs,
                                uses_strlen,
                            );
                        }
                        IsBranch::ElseBranch(body) => {
                            if opened {
                                out.push(format!("{}}} else {{", indent));
                            } else {
                                out.push(format!("{}{{", indent));
                                opened = true;
                            }
                            let mut inner_locals = locals.clone();
                            let inner_indent = format!("{}    ", indent);
                            lower_stmts(
                                &body.stmts,
                                &inner_indent,
                                prefix,
                                upper_prefix,
                                model_fields,
                                model_types,
                                array_fields,
                                computed_map,
                                &mut inner_locals,
                                out,
                                uses_streq,
                                uses_math_round,
                                uses_math_floor,
                                uses_math_abs,
                                uses_strlen,
                            );
                        }
                    }
                }
                if opened {
                    out.push(format!("{}}}", indent));
                }
            }
            Stmt::For(for_stmt) => {
                if let Expr::Range(range) = &for_stmt.range {
                    let var_name = match &for_stmt.iter {
                        Iter::Named(n) => n.to_string(),
                        Iter::Indexed(_, n) => n.to_string(),
                        _ => "i".to_string(),
                    };
                    let cname = c_ident(&var_name);
                    let mut deps = BTreeSet::new();
                    let mut ctx = ExprCtx {
                        prefix,
                        model_fields,
                        model_types,
                        array_fields,
                        computed: computed_map,
                        loop_vars: &empty_loop,
                        local_types: locals,
                        uses_streq,
                        uses_math_round,
                        uses_math_floor,
                        uses_math_abs,
                        uses_strlen,
                    };
                    let start_c = expr_to_c_ctx(&range.start, &mut ctx, &mut deps);
                    let end_c = expr_to_c_ctx(&range.end, &mut ctx, &mut deps);
                    let cmp = if range.eq { "<=" } else { "<" };
                    out.push(format!(
                        "{0}for (int32_t {1} = {2}; {1} {3} {4}; ++{1}) {{",
                        indent, cname, start_c, cmp, end_c
                    ));
                    let mut inner_locals = locals.clone();
                    inner_locals.insert(var_name, Type::Int);
                    let inner_indent = format!("{}    ", indent);
                    lower_stmts(
                        &for_stmt.body.stmts,
                        &inner_indent,
                        prefix,
                        upper_prefix,
                        model_fields,
                        model_types,
                        array_fields,
                        computed_map,
                        &mut inner_locals,
                        out,
                        uses_streq,
                        uses_math_round,
                        uses_math_floor,
                        uses_math_abs,
                        uses_strlen,
                    );
                    out.push(format!("{}}}", indent));
                }
            }
            Stmt::Block(b) => {
                out.push(format!("{}{{", indent));
                let mut inner_locals = locals.clone();
                let inner_indent = format!("{}    ", indent);
                lower_stmts(
                    &b.stmts,
                    &inner_indent,
                    prefix,
                    upper_prefix,
                    model_fields,
                    model_types,
                    array_fields,
                    computed_map,
                    &mut inner_locals,
                    out,
                    uses_streq,
                    uses_math_round,
                    uses_math_floor,
                    uses_math_abs,
                    uses_strlen,
                );
                out.push(format!("{}}}", indent));
            }
            Stmt::Return(_) => {
                out.push(format!("{}return dirty;", indent));
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn lower_expr_stmt(
    expr: &Expr,
    indent: &str,
    prefix: &str,
    upper_prefix: &str,
    model_fields: &HashSet<String>,
    model_types: &HashMap<String, Type>,
    array_fields: &HashMap<String, ArrayFieldMeta>,
    computed_map: &HashMap<String, ComputedMeta>,
    locals: &mut HashMap<String, Type>,
    out: &mut Vec<String>,
    uses_streq: &mut bool,
    uses_math_round: &mut bool,
    uses_math_floor: &mut bool,
    uses_math_abs: &mut bool,
    uses_strlen: &mut bool,
) {
    let empty_loop = HashMap::new();
    match expr {
        Expr::Bina(lhs, op, rhs)
            if matches!(op, Op::Asn | Op::AddEq | Op::SubEq | Op::MulEq | Op::DivEq) =>
        {
            let mut deps = BTreeSet::new();
            let mut ctx = ExprCtx {
                prefix,
                model_fields,
                model_types,
                array_fields,
                computed: computed_map,
                loop_vars: &empty_loop,
                local_types: locals,
                uses_streq,
                uses_math_round,
                uses_math_floor,
                uses_math_abs,
                uses_strlen,
            };
            let rhs_c = expr_to_c_ctx(rhs, &mut ctx, &mut deps);

            // Check if assigning to `.field` or `.arr[idx]`.
            if let Some(field) = extract_model_field_name(lhs, model_fields) {
                let lhs_c = format!("m->{}", c_ident(&field));
                out.push(format!("{}{} {} {};", indent, lhs_c, c_op(op), rhs_c));
                out.push(format!(
                    "{}dirty |= {}_DIRTY_{};",
                    indent,
                    upper_prefix,
                    to_upper_snake(&field)
                ));
                return;
            }
            if let Expr::Index(arr, idx) = lhs.as_ref() {
                if let Some(field) = extract_model_field_name(arr, model_fields) {
                    let idx_c = expr_to_c_ctx(idx, &mut ctx, &mut deps);
                    if let Some(am) = array_fields.get(&field) {
                        out.push(format!(
                            "{}if ((size_t)({}) < {}u) {{ m->{}[(size_t)({})] {} {}; dirty |= {}_DIRTY_{}; }}",
                            indent,
                            idx_c,
                            am.len,
                            c_ident(&field),
                            idx_c,
                            c_op(op),
                            rhs_c,
                            upper_prefix,
                            to_upper_snake(&field)
                        ));
                    } else {
                        out.push(format!(
                            "{}m->{}[{}] {} {};",
                            indent,
                            c_ident(&field),
                            idx_c,
                            c_op(op),
                            rhs_c
                        ));
                        out.push(format!(
                            "{}dirty |= {}_DIRTY_{};",
                            indent,
                            upper_prefix,
                            to_upper_snake(&field)
                        ));
                    }
                    return;
                }
            }
            // Local variable assignment.
            let lhs_c = expr_to_c_ctx(lhs, &mut ctx, &mut deps);
            out.push(format!("{}{} {} {};", indent, lhs_c, c_op(op), rhs_c));
        }
        Expr::Call(call) => {
            // `print(...)` is a harmless no-op in freestanding C11.
            if matches!(call.name.as_ref(), Expr::Ident(n) if matches!(n.as_str(), "print" | "println"))
            {
                out.push(format!("{}(void)0;", indent));
            }
        }
        Expr::If(if_expr) => {
            for (idx, br) in if_expr.branches.iter().enumerate() {
                let mut deps = BTreeSet::new();
                let mut ctx = ExprCtx {
                    prefix,
                    model_fields,
                    model_types,
                    array_fields,
                    computed: computed_map,
                    loop_vars: &empty_loop,
                    local_types: locals,
                    uses_streq,
                    uses_math_round,
                    uses_math_floor,
                    uses_math_abs,
                    uses_strlen,
                };
                let cond_c = expr_to_c_ctx(&br.cond, &mut ctx, &mut deps);
                let kw = if idx == 0 { "if" } else { "} else if" };
                out.push(format!("{}{} ({}) {{", indent, kw, cond_c));
                let mut inner_locals = locals.clone();
                let inner_indent = format!("{}    ", indent);
                lower_stmts(
                    &br.body.stmts,
                    &inner_indent,
                    prefix,
                    upper_prefix,
                    model_fields,
                    model_types,
                    array_fields,
                    computed_map,
                    &mut inner_locals,
                    out,
                    uses_streq,
                    uses_math_round,
                    uses_math_floor,
                    uses_math_abs,
                    uses_strlen,
                );
            }
            if let Some(el) = &if_expr.else_ {
                out.push(format!("{}}} else {{", indent));
                let mut inner_locals = locals.clone();
                let inner_indent = format!("{}    ", indent);
                lower_stmts(
                    &el.stmts,
                    &inner_indent,
                    prefix,
                    upper_prefix,
                    model_fields,
                    model_types,
                    array_fields,
                    computed_map,
                    &mut inner_locals,
                    out,
                    uses_streq,
                    uses_math_round,
                    uses_math_floor,
                    uses_math_abs,
                    uses_strlen,
                );
            }
            if !if_expr.branches.is_empty() {
                out.push(format!("{}}}", indent));
            }
        }
        _ => {}
    }
}
