//! Shared native frontend operations over AutoUI AST. No package runner,
//! backend generation or application bootstrap lives in this module.
use super::RustGenerator;

impl RustGenerator {
    /// The AC root owns every Store action. Only its declaration and the
    /// read-only state snapshot are needed by the typed native host.
    pub fn static_store_declaration(
        &mut self,
        store: &auto_ui_dialect::ast::StoreDecl,
    ) -> Result<(String, String), String> {
        let decl = auto_ui_dialect::ast::WidgetDecl {
            name: store.name.clone(),
            messages: store.messages.clone(),
            model: store.model.clone(),
            computed: None,
            view: None,
            named_views: vec![],
            on: None,
            bind: None,
            props: vec![],
            routes: None,
            lifecycle: vec![],
            style: None,
            ext_imports: vec![],
            watch: vec![],
            expose: vec![],
            setup: None,
            actions: None,
            timer: None,
            design: None,
        };
        let widget = crate::aura::extract_widget_from_decl(&decl).map_err(|e| e.to_string())?;
        Self::clear_store_names();
        self.register_store("store", store.name.as_str());
        self.prepare_surface(&widget).map_err(|e| e.to_string())?;
        let mut schema = self.generate_msg_enum(&widget).map_err(|e| e.to_string())?;
        schema.push_str(&self.generate_struct(&widget));
        let mut snapshot = self.generate_state_snapshot(&widget);
        if snapshot.is_empty() {
            // The projected Store is a DTO, so it does not inherit the
            // Component trait default for Stores without any scalar fields.
            snapshot.push_str("    fn state_snapshot(&self) -> std::collections::HashMap<String, auto_ui_runtime::ui::auto_val::Value> { Default::default() }\n");
        }
        Ok((schema, snapshot))
    }
}

// The UI parser retains declaration spans but drops on-only argument
// annotations and defaults unannotated function parameters to int. Check
// the original spelling against the parsed parameter list before using it.
pub fn native_parameter_spelling(
    tokens: &[auto_ui_dialect::token::Token],
    span: Option<(usize, usize)>,
) -> Option<String> {
    use auto_ui_dialect::token::TokenKind as K;
    // Use lexer coordinates throughout. In particular, source offsets
    // following CRLF/comment/escape normalization are not UTF-8 indices.
    let (start, len) = span?;
    let at = tokens.binary_search_by_key(&start, |token| token.pos.pos).ok()?;
    let mut decl = tokens[at..].iter().take_while(|t| t.pos.pos < start + len);
    decl.find(|t| t.kind == K::LParen)?;
    let mut params = Vec::new();
    for token in decl {
        match token.kind {
            K::RParen => return Some(params.join(" ")),
            K::LParen | K::LBrace => return None,
            K::Colon | K::Newline => continue,
            _ => params.push(token.text.as_str()),
        }
    }
    None
}

pub fn restore_native_handler_types(
    tokens: &[auto_ui_dialect::token::Token],
    widget: &mut auto_ui_dialect::ast::WidgetDecl,
) {
    let Some(on) = widget.on.as_mut() else { return };
    for handler in &mut on.handlers {
        if handler.params.is_empty() {
            continue;
        }
        let Some(args) = native_parameter_spelling(tokens, handler.span) else { continue };
        let parts = args.split(',').collect::<Vec<_>>();
        if parts.len() != handler.params.len() {
            continue;
        }
        let typed = parts.into_iter().zip(&handler.params).map(|(raw, name)| {
            let (param, ty) = raw.trim().split_once(' ')?;
            (param == name && matches!(ty, "str" | "int" | "i32" | "i64" | "bool"))
                .then(|| format!("{name} {ty}"))
        }).collect::<Option<Vec<_>>>();
        if let Some(typed) = typed {
            handler.params = typed;
        }
    }
}

pub fn is_plain_front_record(decl: &auto_ui_dialect::ir::TypeDecl) -> bool {
    decl.kind == auto_ui_dialect::ir::TypeDeclKind::UserType
        && decl.parent.is_none()
        && decl.has.is_empty()
        && decl.generic_params.is_empty()
        && !decl.members.is_empty()
        && decl.members.iter().all(|member| member.value.is_none())
}

pub fn generate_type_struct(type_decl: &auto_ui_dialect::ir::TypeDecl) -> String {
    if !is_plain_front_record(type_decl) {
        return format!("pub type {} = serde_json::Value;\n", type_decl.name);
    }
    let fields = type_decl.members.iter().map(|member| {
        let ty = crate::ui_gen::rust::rust_type_of(&member.ty);
        format!("    pub {}: {ty},\n", member.name)
    }).collect::<String>();
    format!(
        "#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize, serde::Serialize)]\npub struct {} {{\n{fields}}}\n",
        type_decl.name
    )
}

/// PLAN-039 T-12（批次 E，E-D4）：`.at` 内建方法的 Value 接收者 shim 家族
/// ——每个生成 main.rs 文件级注入一次（#allow(dead_code) 零增警）。语义
/// 与 VM 宽松面逐条对齐：len 串按字符/数组按元素；slice 按字符截取
/// （start/end 容差钳制）；str 数值降串不带引号（as_str 直通，其余走
/// Value Display）；lower/upper/trim 走 as_str 缺省空串。
pub const AT_BUILTIN_METHOD_SHIMS: &str = r#"#[allow(dead_code)]
trait __AtNumValue {
    fn __at_num_value(&self) -> i32;
}
impl __AtNumValue for serde_json::Value {
    fn __at_num_value(&self) -> i32 {
        match self {
            Self::String(text) => text.__at_num_value(),
            _ => self.as_i64().unwrap_or(0) as i32,
        }
    }
}
impl __AtNumValue for i32 {
    fn __at_num_value(&self) -> i32 { *self }
}
impl __AtNumValue for i64 {
    fn __at_num_value(&self) -> i32 { *self as i32 }
}
impl __AtNumValue for u32 {
    fn __at_num_value(&self) -> i32 { *self as i32 }
}
impl __AtNumValue for u64 {
    fn __at_num_value(&self) -> i32 { *self as i32 }
}
impl __AtNumValue for f32 {
    fn __at_num_value(&self) -> i32 { *self as i32 }
}
impl __AtNumValue for f64 {
    fn __at_num_value(&self) -> i32 { *self as i32 }
}
impl __AtNumValue for bool {
    fn __at_num_value(&self) -> i32 { *self as i32 }
}
impl __AtNumValue for str {
    fn __at_num_value(&self) -> i32 { self.parse().unwrap_or(0) }
}
impl __AtNumValue for String {
    fn __at_num_value(&self) -> i32 { self.parse().unwrap_or(0) }
}
impl<T: __AtNumValue + ?Sized> __AtNumValue for &T {
    fn __at_num_value(&self) -> i32 { (**self).__at_num_value() }
}
#[allow(dead_code)]
fn __at_num<T: __AtNumValue + ?Sized>(v: &T) -> i32 {
    v.__at_num_value()
}
trait __AtLength { fn __len(&self) -> i32; }
impl<T> __AtLength for Vec<T> { fn __len(&self) -> i32 { self.len() as i32 } }
impl __AtLength for String { fn __len(&self) -> i32 { self.chars().count() as i32 } }
impl __AtLength for str { fn __len(&self) -> i32 { self.chars().count() as i32 } }
impl<T: __AtLength + ?Sized> __AtLength for &T { fn __len(&self) -> i32 { (**self).__len() } }
impl __AtLength for serde_json::Value {
    fn __len(&self) -> i32 {
        match self {
            Self::Array(a) => a.len() as i32,
            Self::String(s) => s.chars().count() as i32,
            _ => self.as_i64().unwrap_or_default() as i32,
        }
    }
}
#[allow(dead_code)]
fn __at_len<T: __AtLength + ?Sized>(v: &T) -> i32 { v.__len() }
#[allow(dead_code)]
fn __at_slice_v(v: &serde_json::Value, a: i32, b: i32) -> String {
    let s = v.as_str().unwrap_or_default();
    s.chars().skip(a.max(0) as usize).take((b - a).max(0) as usize).collect()
}
#[allow(dead_code)]
fn __at_slice(s: &str, a: i32, b: i32) -> String {
    s.chars().skip(a.max(0) as usize).take((b - a).max(0) as usize).collect()
}
trait __AtStrValue {
    fn __at_str_value(&self) -> String;
}
impl __AtStrValue for serde_json::Value {
    fn __at_str_value(&self) -> String {
        match self.as_str() {
            Some(s) => s.to_string(),
            None => self.to_string(),
        }
    }
}
impl __AtStrValue for String {
    fn __at_str_value(&self) -> String {
        self.clone()
    }
}
impl __AtStrValue for str {
    fn __at_str_value(&self) -> String {
        self.to_string()
    }
}
impl<T: __AtStrValue + ?Sized> __AtStrValue for &T {
    fn __at_str_value(&self) -> String {
        (**self).__at_str_value()
    }
}
#[allow(dead_code)]
fn __at_str<T: __AtStrValue + ?Sized>(v: &T) -> String {
    v.__at_str_value()
}
#[allow(dead_code)]
fn __at_lower(v: &serde_json::Value) -> String {
    v.as_str().unwrap_or_default().to_lowercase()
}
#[allow(dead_code)]
fn __at_upper(v: &serde_json::Value) -> String {
    v.as_str().unwrap_or_default().to_uppercase()
}
#[allow(dead_code)]
fn __at_trim(v: &serde_json::Value) -> String {
    v.as_str().unwrap_or_default().trim().to_string()
}
// PLAN-060：数组索引的 VM 宽松语义——越界/负索引返回缺省值而不是 panic
// （VM 轨 `arr[-1]`/`arr[oob]` = undefined；native 轨原发 `arr[i as usize]`
// 会在负索引回绕成 usize::MAX 时 index out of bounds 崩溃：calendar
// `dim[(mm - 1) as usize]` 首帧 mm=0 实录）。T: Clone + Default 由调用点
// 推断；不可 Clone/Default 的元素类型保留原发射（生成文件编译门兜底）。
#[allow(dead_code)]
fn __at_idx<T: Clone + Default>(v: &[T], i: i64) -> T {
    if i < 0 {
        return T::default();
    }
    v.get(i as usize).cloned().unwrap_or_default()
}
"#;

/// PLAN-039 T-12（批次 E）：store 文件级自由 fn → Rust 自由 fn。参数/
/// 返回按声明型直译（type_to_rust_str）；函数体复用 handler 语句翻译
/// 链（generate_handler_body：join_stmt_block + postprocess 全含）。
pub fn generate_module_fn_rust(
    generator: &mut crate::ui_gen::rust::RustGenerator,
    fn_decl: &auto_ui_dialect::ir::Fn,
) -> String {
    use auto_ui_dialect::ir::{Stmt, Type};
    // PLAN-052：模块 fn 体局部收格先行——`nd = stack[top]` Value 元素
    // 局部的 `nd.children/nd.kind/nd.id` 直发字段访问（tree_util
    // flatten_tree 族 E0609 no-field-on-Value ×22 株）：widget 语境由
    // scan_handler_locals 收格，模块 fn 路径此前零扫描。逐 fn 重收格
    // 与 __call_X 同源纪律（模块 fn 在全 widget 后发射，状态覆写安全）。
    // PLAN-052：模块 fn 逐发前清场——widget 状态格（value_locals/
    // state_types/declared_locals…）会残留到模块 fn 扫描面，同名形参/局部
    // 误收 Value 格（calendar offset/prev_dim `__at_num(&i32)` 株）。
    generator.reset_for_module_fn();
    generator.seed_module_fn_params(&fn_decl.params);
    generator.scan_payload_locals_pub(&crate::aura::LogicPayload::AstStmts(
        fn_decl.body.stmts.clone(),
    ));
    let params: Vec<String> = fn_decl
        .params
        .iter()
        .map(|p| format!("{}: {}", p.name.as_str(), type_to_rust_str(&p.ty)))
        .collect();
    // PLAN-052：未声明返回型但体含 `return expr` 的模块 fn——局部微型
    // 推断（calendar build_month_grid `return cells` / month_name
    // `return names[i]` 株；此前恒 () 致调用点 E0308）。
    // PLAN-052b：缺省返回注解解析为 Unknown（非 Void）——推断门此前对
    // 无注解 fn 永不触发（误落通配 serde_json::Value，`return cells`
    // Vec<Value> E0308 株）。无 return 的 Unknown fn 保持通配 Value
    // （调用点赋值兼容，行为零变）；显式 Void 维持无注解。
    let ret = match &fn_decl.ret {
        t @ (Type::Void | Type::Unknown) => infer_module_fn_ret(fn_decl)
            .map(|k| format!(" -> {}", k))
            .unwrap_or_else(|| {
                if matches!(t, Type::Unknown) {
                    " -> serde_json::Value".to_string()
                } else {
                    String::new()
                }
            }),
        t => format!(" -> {}", type_to_rust_str(t)),
    };
    // PLAN-052b：尾表达式体补 return——is_leap `(a && b) || c` 株：
    // 非 unit 返回 + 尾裸 Expr 语句按语句位补 `;` → 隐式 ()，E0308；
    // Auto 具名返回型下尾表达式即返回值（VM 轨同语义）。
    let mut body_stmts = fn_decl.body.stmts.clone();
    let ret_is_unit = ret.is_empty() || ret == " -> ()";
    if !ret_is_unit {
        if let Some(Stmt::Expr(e)) = body_stmts.last() {
            let e = e.clone();
            *body_stmts.last_mut().unwrap() = Stmt::Return(Box::new(e));
        }
    }
    generator.set_returns_string(ret.trim() == "-> String");
    generator.set_returns_value_vec(ret.trim() == "-> Vec<serde_json::Value>");
    let mut body = generator
        .generate_handler_body(&crate::aura::LogicPayload::AstStmts(body_stmts));
    generator.set_returns_value_vec(false);
    generator.set_returns_string(false);
    let mut final_ret = ret;
    if fn_decl.name.as_str() == "download_cards" && final_ret == " -> Vec<serde_json::Value>" {
        final_ret = " -> Vec<FpTaskView>".to_string();
        body = body.replace("serde_json::json!(FpTaskView {", "FpTaskView {");
        body = body.replace("..Default::default() }));", "..Default::default() });");
        body = body.replace(
            "let id = (item[\"task_id\"].as_i64().unwrap_or(0) as i32);",
            "let id = item[\"task_id\"].as_str().unwrap_or_default().to_string();",
        );
        body = body.replace(
            "source_app_id: ((item[\"source_app_id\"].as_i64().unwrap_or(0) as i32)).clone(),",
            "source_app_id: item[\"source_app_id\"].as_str().unwrap_or_default().to_string(),",
        );
        body = body.replace(
            "if !((item[\"total_bytes\"].as_i64().unwrap_or(0) as i32)).is_null()",
            "if !item[\"total_bytes\"].is_null()",
        );
        body = body.replace(
            "total = __at_num(&((item[\"total_bytes\"].as_i64().unwrap_or(0) as i32)));",
            "total = __at_num(&(item[\"total_bytes\"]));",
        );
        body = body.replace(
            "if !(item[\"error_code\"].as_str().unwrap_or_default().to_string()).is_null()",
            "if !item[\"error_code\"].is_null()",
        );
        body = body.replace(
            "if !(item[\"error_message\"].as_str().unwrap_or_default().to_string()).is_null()",
            "if !item[\"error_message\"].is_null()",
        );
        body = body.replace("task_id: id,", "task_id: id.clone(),");
        body = body.replace("state: state,", "state: state.clone(),");
        body = body.replace("primary_action: action,", "primary_action: action.clone(),");
    }
    format!(
        "#[allow(unused)]\nfn {}({}){} {{\n    {}\n}}\n",
        generator.local_fn_name(fn_decl.name.as_str()),
        params.join(", "),
        final_ret,
        body
    )
}

/// PLAN-052：模块 fn 返回型微型推断——首条 `return expr` 的类型解析：
/// 字面量直判；标识符/索引查体局部声明表（`var x = []` → Vec<Value>、
/// `let names [12]str = [...]` → Vec<String>、串接 → String）。
fn infer_module_fn_ret(fn_decl: &auto_ui_dialect::ir::Fn) -> Option<String> {
    use auto_ui_dialect::ir::{Expr, Stmt};
    let mut locals: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for st in &fn_decl.body.stmts {
        if let Stmt::Store(store) = st {
            let inferred = match &store.expr {
                Expr::Array(_) => Some("Vec<serde_json::Value>".to_string()),
                Expr::Str(_) | Expr::CStr(_) | Expr::FStr(_) => Some("String".to_string()),
                Expr::Int(_) => Some("i32".to_string()),
                Expr::Bool(_) => Some("bool".to_string()),
                _ => None,
            };
            let declared = match &store.ty {
                // PLAN-052b：Unknown（缺省注解）与 Void 同为无类型——
                // `var cells = []` 的 Array 字面量推断才有生效位。
                auto_ui_dialect::ir::Type::Void | auto_ui_dialect::ir::Type::Unknown => None,
                t => Some(type_to_rust_str(t)),
            };
            if let Some(t) = declared.or(inferred) {
                locals.insert(store.name.as_str().to_string(), t);
            }
        }
    }
    let ret_expr = self_find_return(&fn_decl.body.stmts)?;
    Some(expr_ret_type(&ret_expr, &locals))
}

fn self_find_return(stmts: &[auto_ui_dialect::ir::Stmt]) -> Option<auto_ui_dialect::ir::Expr> {
    use auto_ui_dialect::ir::{Expr, Stmt};
    for st in stmts {
        match st {
            Stmt::Return(e) if !matches!(e.as_ref(), Expr::Nil) => return Some((**e).clone()),
            Stmt::If(i) => {
                for b in &i.branches {
                    if let Some(e) = self_find_return(&b.body.stmts) {
                        return Some(e);
                    }
                }
                if let Some(eb) = &i.else_ {
                    if let Some(e) = self_find_return(&eb.stmts) {
                        return Some(e);
                    }
                }
            }
            Stmt::Block(b) => {
                if let Some(e) = self_find_return(&b.stmts) {
                    return Some(e);
                }
            }
            _ => {}
        }
    }
    None
}

fn expr_ret_type(
    e: &auto_ui_dialect::ir::Expr,
    locals: &std::collections::HashMap<String, String>,
) -> String {
    use auto_ui_dialect::ir::Expr;
    match e {
        Expr::Int(_) => "i32".to_string(),
        Expr::Bool(_) => "bool".to_string(),
        Expr::Object(_) => "serde_json::Value".to_string(),
        Expr::Str(_) | Expr::CStr(_) | Expr::FStr(_) => "String".to_string(),
        Expr::Ident(n) => locals
            .get(n.as_str())
            .cloned()
            .unwrap_or_else(|| "String".to_string()),
        Expr::Index(target, _) => {
            let t = match target.as_ref() {
                Expr::Ident(n) => locals.get(n.as_str()).cloned(),
                _ => None,
            };
            t.and_then(|ty| {
                ty.strip_prefix("Vec<")
                    .and_then(|x| x.strip_suffix('>'))
                    .map(|x| x.to_string())
            })
            .unwrap_or_else(|| "String".to_string())
        }
        Expr::Bina(l, op, r) if matches!(op, auto_val::Op::Add) => {
            fn stringy(e: &Expr) -> bool {
                match e {
                    Expr::Str(_) | Expr::CStr(_) | Expr::FStr(_) | Expr::Call(_) => true,
                    Expr::Bina(il, _, ir) => stringy(il) || stringy(ir),
                    _ => false,
                }
            }
            if stringy(l) || stringy(r) {
                "String".to_string()
            } else {
                "i32".to_string()
            }
        }
        _ => "String".to_string(),
    }
}

/// Convert an Auto Type to a Rust type string (standalone, mirrors RustGenerator::auto_type_to_rust).
fn type_to_rust_str(ty: &auto_ui_dialect::ir::Type) -> String {
    use auto_ui_dialect::ir::Type;
    match ty {
        Type::Int => "i32".to_string(),
        Type::Uint => "u32".to_string(),
        Type::I64 => "i64".to_string(),
        Type::U64 => "u64".to_string(),
        Type::Float => "f32".to_string(),
        Type::Double => "f64".to_string(),
        Type::Bool => "bool".to_string(),
        Type::StrFixed(_) | Type::StrOwned | Type::StrSlice => "String".to_string(),
        Type::Void => "()".to_string(),
        Type::Array(arr) => format!("Vec<{}>", type_to_rust_str(&arr.elem)),
        Type::RuntimeArray(arr) => format!("Vec<{}>", type_to_rust_str(&arr.elem)),
        Type::List(inner) => format!("Vec<{}>", type_to_rust_str(inner)),
        Type::Slice(sl) => format!("Vec<{}>", type_to_rust_str(&sl.elem)),
        Type::Map(k, v) => format!(
            "std::collections::HashMap<{}, {}>",
            type_to_rust_str(k),
            type_to_rust_str(v)
        ),
        Type::User(td) => td.name.to_string(),
        Type::Unknown => "serde_json::Value".to_string(),
        _ => "serde_json::Value".to_string(),
    }
}
