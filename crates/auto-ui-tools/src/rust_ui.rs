//! Rust UI (ICED/GPUI) project generation utilities
//!
//! This module generates Rust code from AURA widget definitions,
//! targeting ICED or GPUI backends via the auto_lang::ui runtime.
//!
//! Workflow:
//! 1. Read .at files from a `front/` directory
//! 2. Parse with AURA pipeline (CompilerSession::ui with "rust" backend)
//! 3. Extract WidgetDecl AST nodes -> AuraWidget
//! 4. Generate Rust code via RustGenerator
//! 5. Wrap in main() with backend selection (ICED/GPUI)
//! 6. Write to `rust/<name>.rs`

use std::fs;
use std::path::{Path, PathBuf};

use auto_api_contract::types::{ApiEndpoint, ApiModule};

use auto_host_runtime::session::CompilerSession;
use auto_ui_dialect::UiParser as Parser;
use auto_ui_compiler::ui_gen::rust::RustGenerator;
use auto_ui_compiler::ui_gen::BackendGenerator;
use colored::Colorize;

use auto_val::AutoResult;

// PLAN-815 T-04: shared rust-workspace layout moved to auto-api-gen
// (single source; re-export keeps every historic crate::rust_ui path).
pub use auto_api_gen::rust_workspace::{
    back_member_name, ensure_shared_workspace, find_lang_repo_root, front_member_name,
    get_rust_workspace_dir, resolve_rust_workspace_dir, shared_cargo_target_dir,
    workspace_lock_identity, write_shared_cargo_config,
};
// PLAN-815 T-04: backend reuse freshness gate moved to auto-api-gen
pub use auto_web::backend_generation_is_fresh;
// PLAN-910: generated-cargo build context, member identity, receipts,
// publication — single source in auto-generation-core.
use auto_api_gen::generated_build::{
    claim_member_dir, file_sha256, hold_lease_for_process, publish_artifact, FrontReceipt,
    GeneratedBuildContext, MemberRole, TargetLease,
};

/// Generate Rust UI code from .at files in a project directory.
///
/// Resolve the front/ source directory for a project.
/// Front dir for a given source (PLAN-815 T-06 R2 / F-815-T06-R1-01):
/// the request's declaration wins (node form > prop form); legacy and
/// undeclared requests keep the multi-location probe chain.
fn front_dir_for(project_dir: &Path, source: &PacSource) -> PathBuf {
    source
        .declared_front_dir(project_dir)
        .unwrap_or_else(|| find_front_dir(project_dir))
}

fn find_front_dir(project_dir: &Path) -> PathBuf {
    if project_dir.join("src").join("front").exists() {
        project_dir.join("src").join("front")
    } else if project_dir.join("source").join("front").exists() {
        project_dir.join("source").join("front")
    } else if project_dir.join("front").exists() {
        project_dir.join("front")
    } else {
        project_dir.join("src").join("front")
    }
}

/// PLAN-039 T-14（组件传型）：WidgetDecl view 树是否含 PascalCase
/// 子件引用（CHILD_MSG_TYPES 预注册的口径面）。
fn view_decl_has_pascal_child(node: &auto_ui_dialect::ast::ViewNode) -> bool {
    use auto_ui_dialect::ast::ViewNode;
    match node {
        ViewNode::Element { tag, children, .. } => {
            if tag
                .chars()
                .next()
                .map(|c| c.is_uppercase())
                .unwrap_or(false)
            {
                return true;
            }
            children.iter().any(view_decl_has_pascal_child)
        }
        ViewNode::Component { .. } => true,
        ViewNode::ForLoop { body, .. } => body.iter().any(view_decl_has_pascal_child),
        ViewNode::Conditional {
            then_body,
            else_body,
            ..
        } => {
            then_body.iter().any(view_decl_has_pascal_child)
                || else_body
                    .as_ref()
                    .map(|e| e.iter().any(view_decl_has_pascal_child))
                    .unwrap_or(false)
        }
        _ => false,
    }
}

/// PLAN-039 T-14（批次 E，组件传型）：预扫各 .at 文件 widget props
/// 声明序 → WIDGET_PROP_ORDERS 预注册（app.at 字母序先于 components/
/// 编译，调用点按声明序重排需要跨文件视图；生成期组件自注册仍在 =
/// 双保险，幂等）。klondike CardFace 参数错位株的配套面。
fn collect_component_prop_orders(
    at_files: &[std::path::PathBuf],
) -> std::collections::HashMap<PathBuf, std::collections::HashMap<String, String>> {
    let mut functions: std::collections::BTreeMap<String, Vec<(usize, bool)>> = Default::default();
    let mut front_records = std::collections::HashMap::new();
    // Keep source indices deterministic, independent of absolute checkout paths.
    for (index, at_path) in at_files.iter().enumerate() {
        if let Ok(code) = std::fs::read_to_string(at_path) {
            let session = CompilerSession::ui().with_backend("rust");
            let mut parser = Parser::from(code.as_str()).with_session(session);
            if let Ok(ast) = parser
                .parse_domain(&auto_ui_dialect::UiDialect)
                .map(auto_ui_dialect::UiCode)
                .and_then(|ui| auto_ui_compiler::ui_ast::lower_ui(&ui).map(|lowered| lowered.ui))
            {
                for stmt in ast.core_stmts() {
                    if let auto_ui_dialect::ir::Stmt::Fn(decl) = stmt {
                        functions.entry(decl.name.as_str().to_owned()).or_default().push((index, decl.is_pub));
                    }
                    if let auto_ui_dialect::ir::Stmt::TypeDecl(decl) = stmt {
                        if is_plain_front_record(decl) {
                            front_records.insert(
                                decl.name.to_string(),
                                decl.members.iter().map(|field| (
                                    field.name.to_string(),
                                    auto_ui_compiler::ui_gen::rust::rust_type_of(&field.ty),
                                )).collect(),
                            );
                        }
                    }
                }
                for stmt in ast.domain_stmts() {
                    if let auto_ui_dialect::UiStmt::WidgetDecl(widget_decl) = stmt {
                        RustGenerator::register_native_emits(&widget_decl);
                        let order: Vec<String> = widget_decl
                            .props
                            .iter()
                            .map(|p| p.name.as_str().to_string())
                            .collect();
                        let defaults = widget_decl.props.iter().filter_map(|p| {
                            p.default.as_ref().map(|expr| (p.name.as_str().to_owned(), expr.clone()))
                        }).collect::<Vec<_>>();
                        auto_ui_compiler::ui_gen::rust::WIDGET_PROP_DEFAULTS.with(|map| {
                            map.borrow_mut().insert(widget_decl.name.to_string(), defaults);
                        });
                        if !order.is_empty() {
                            auto_ui_compiler::ui_gen::rust::WIDGET_PROP_ORDERS.with(|po| {
                                po.borrow_mut()
                                    .insert(widget_decl.name.as_str().to_string(), order);
                            });
                        }
                        // PLAN-039 T-14（组件传型）：子组件 prop 型预注册
                        // （构造参数按目标 prop 型强转的查表面）。
                        {
                            let mut prop_tys = std::collections::HashMap::new();
                            for pd in &widget_decl.props {
                                let kind = match pd.ty {
                                    auto_ui_dialect::ir::Type::Int
                                    | auto_ui_dialect::ir::Type::I64
                                    | auto_ui_dialect::ir::Type::Uint
                                    | auto_ui_dialect::ir::Type::U64 => "int",
                                    auto_ui_dialect::ir::Type::Bool => "bool",
                                    auto_ui_dialect::ir::Type::StrFixed(_)
                                    | auto_ui_dialect::ir::Type::StrOwned
                                    | auto_ui_dialect::ir::Type::StrSlice => "str",
                                    _ => "",
                                };
                                if !kind.is_empty() {
                                    prop_tys.insert(pd.name.as_str().to_string(), kind.to_string());
                                }
                            }
                            if !prop_tys.is_empty() {
                                auto_ui_compiler::ui_gen::rust::CHILD_PROP_TYPES.with(|m| {
                                    m.borrow_mut()
                                        .insert(widget_decl.name.as_str().to_string(), prop_tys);
                                });
                            }
                            // PLAN-052：prop 全型表（Value 桶 → typed 实体
                            // 集合的边界转换查表面）。
                            let prop_rust_tys: std::collections::HashMap<String, String> =
                                widget_decl
                                    .props
                                    .iter()
                                    .map(|pd| {
                                        (
                                            pd.name.as_str().to_string(),
                                            auto_ui_compiler::ui_gen::rust::rust_type_of(&pd.ty),
                                        )
                                    })
                                    .collect();
                            if !prop_rust_tys.is_empty() {
                                auto_ui_compiler::ui_gen::rust::CHILD_PROP_RUST_TYPES.with(|m| {
                                    m.borrow_mut().insert(
                                        widget_decl.name.as_str().to_string(),
                                        prop_rust_tys,
                                    );
                                });
                            }
                        }
                        // PLAN-039 T-14（组件传型）：子组件 Msg 型预注册——
                        // 无 msg 块**且 view 无 PascalCase 子件引用** → "()"；
                        // 有子件引用 → {}Msg（生成期 child gate 同口径——
                        // CardFace 无 msg 但有 CardSuit/CourtBadge 子件）。
                        let has_child_ref = widget_decl
                            .view
                            .as_ref()
                            .map(|v| view_decl_has_pascal_child(&v.root))
                            .unwrap_or(false);
                        let msg_ty = if widget_decl.messages.is_empty() && !has_child_ref {
                            "()".to_string()
                        } else {
                            format!("{}Msg", widget_decl.name.as_str())
                        };
                        auto_ui_compiler::ui_gen::rust::CHILD_MSG_TYPES.with(|m| {
                            m.borrow_mut()
                                .insert(widget_decl.name.as_str().to_string(), msg_ty);
                        });
                    }
                }
            }
        }
    }
    RustGenerator::new().register_front_records(front_records);
    let mut aliases = std::collections::HashMap::new();
    for (name, owners) in functions {
        if owners.len() == 1 { continue; }
        for (index, public) in owners {
            if !public {
                aliases.entry(at_files[index].clone()).or_insert_with(std::collections::HashMap::new)
                    .insert(name.clone(), format!("__auto_mod_{index}_{name}"));
            }
        }
    }
    aliases
}

/// PLAN-052：路由页 canonical store / Init 处理器**文本级**预扫——不解析
/// AST（app.at 字母序先于 pages 编译，父 App 要在此前拿到页面 store 归属；
/// 解析全文件需 dep 样式常量注入/配方预注册，配送期会与后台 refresh 步骤
/// 抢全局注册表并导致进程异常退出）。.at 头部 `use <alias>: <Store>` 与
/// `widget <name>` 均为行首简单形态，行扫描足够且零副作用。
fn collect_route_store_bindings(
    at_files: &[std::path::PathBuf],
    stores: &[auto_ui_dialect::ast::StoreDecl],
) {
    let store_by_name: std::collections::HashMap<&str, &str> = stores
        .iter()
        .map(|s| (s.name.as_str(), s.name.as_str()))
        .collect();
    for at_path in at_files {
        let Ok(text) = std::fs::read_to_string(at_path) else {
            continue;
        };
        let mut file_stores: Vec<(String, String)> = Vec::new();
        let mut widget_names: Vec<String> = Vec::new();
        for line in text.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("use ") {
                // use <path>: <Sym1>, <Sym2>
                let Some((path_part, syms)) = rest.split_once(':') else {
                    continue;
                };
                let alias = path_part
                    .trim()
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                for sym in syms.split(',') {
                    let sym = sym.trim();
                    if store_by_name.contains_key(sym)
                        && !file_stores.iter().any(|(_, s)| s == sym)
                    {
                        let field_alias = if file_stores.is_empty() {
                            "store".to_string()
                        } else {
                            alias.clone()
                        };
                        file_stores.push((field_alias, sym.to_string()));
                    }
                }
            } else if let Some(rest) = t.strip_prefix("widget ") {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if !name.is_empty() {
                    widget_names.push(name);
                }
            }
        }
        let canonical = file_stores.first().map(|(_, s)| s.clone());
        let has_init = text.contains("Init ->") || text.contains("Init->");
        for w in widget_names {
            auto_ui_compiler::ui_gen::rust::WIDGET_STORES.with(|m| {
                m.borrow_mut().insert(w.clone(), file_stores.clone());
            });
            if let Some(canon) = &canonical {
                auto_ui_compiler::ui_gen::rust::WIDGET_CANONICAL_STORE.with(|m| {
                    m.borrow_mut().insert(w.clone(), canon.clone());
                });
            }
            if has_init {
                auto_ui_compiler::ui_gen::rust::WIDGET_HAS_INIT.with(|s| {
                    s.borrow_mut().insert(w);
                });
            }
        }
    }
}

/// PLAN-039 T-13（批次 E，E-D5-A 配套）：注册返回类型化 user 型的 api
/// 桩函数集到 RustGenerator 全局表（scan 收格门——typed 返回的调用
/// 局部不收 Value 格，`r.cards` 直达字段）。两 build 入口在逐文件
/// 编译前调用（thread-local 进程内持久，幂等重注册）。
fn register_api_typed_fns_for(project_dir: &Path) {
    if let Some(module) = parse_api_module(project_dir) {
        let known: std::collections::HashSet<&str> =
            module.types.iter().map(|t| t.name.as_str()).collect();
        let typed_fns: std::collections::HashSet<String> = module
            .endpoints
            .iter()
            .filter(|e| {
                let ret = e.return_type.trim();
                let base = ret.trim_start_matches("[]").trim_end_matches(']');
                !ret.is_empty() && ret != "void" && known.contains(base)
            })
            .map(|e| e.fn_name.clone())
            .collect();
        // PLAN-052：实体型名集 + 字段型表注册（typed 投影判定面消费）。
        let names: std::collections::HashSet<String> =
            known.iter().map(|s| s.to_string()).collect();
        let fields: std::collections::HashMap<String, std::collections::HashMap<String, String>> =
            module
                .types
                .iter()
                .map(|t| {
                    (
                        t.name.to_string(),
                        t.fields
                            .iter()
                            .map(|f| (f.name.to_string(), auto_type_to_rust(&f.ty)))
                            .collect(),
                    )
                })
                .collect();
        let mut primer = RustGenerator::new();
        primer.register_api_typed_fns(typed_fns);
        primer.register_api_structs(names, fields);
        // PLAN-052：端点返回型表（typed 槽位 Option 解包/赋值收口）。
        let ret_types: std::collections::HashMap<String, String> = module
            .endpoints
            .iter()
            .map(|e| (e.fn_name.clone(), auto_type_to_rust(e.return_type.trim())))
            .collect();
        primer.register_api_fn_ret_types(ret_types);
    } else {
        let mut primer = RustGenerator::new();
        primer.register_api_typed_fns(Default::default());
        primer.register_api_structs(Default::default(), Default::default());
        primer.register_api_fn_ret_types(Default::default());
    }
}

/// Plan 374 / Plan 371 Task 22a: pre-scan `.at` files for `StoreDecl`s.
///
/// Shared by both `generate_rust_ui` (full regen) and `regenerate_code_only`
/// (incremental regen). Previously the incremental path skipped this and
/// passed an empty store list, starving the store-composable pipeline
/// (struct/enum generation + `store.X` rewriting registration) and producing
/// 86 errors on store-composable apps like 015-notes.
fn collect_store_decls(at_files: &[std::path::PathBuf]) -> Vec<auto_ui_dialect::ast::StoreDecl> {
    let mut all_stores: Vec<auto_ui_dialect::ast::StoreDecl> = Vec::new();
    for at_path in at_files {
        if let Ok(code) = std::fs::read_to_string(at_path) {
            let session = CompilerSession::ui().with_backend("rust");
            let mut parser = Parser::from(code.as_str()).with_session(session);
            if let Ok(ast) = parser
                .parse_domain(&auto_ui_dialect::UiDialect)
                .map(auto_ui_dialect::UiCode)
                .and_then(|ui| auto_ui_compiler::ui_ast::lower_ui(&ui).map(|lowered| lowered.ui))
            {
                for stmt in ast.domain_stmts() {
                    if let auto_ui_dialect::UiStmt::StoreDecl(ref store) = stmt {
                        all_stores.push(store.clone());
                    }
                }
            }
        }
    }
    all_stores
}

/// Plan 371 Task 22c: scan ALL `.at` files for each component's own scalar
/// state fields (name, rust_type), so a parent in one file can see a child's
/// fields defined in another file.
fn collect_component_state_fields(
    at_files: &[std::path::PathBuf],
) -> std::collections::HashMap<String, Vec<(String, String)>> {
    let mut map: std::collections::HashMap<String, Vec<(String, String)>> =
        std::collections::HashMap::new();
    for at_path in at_files {
        if let Ok(code) = std::fs::read_to_string(at_path) {
            let session = CompilerSession::ui().with_backend("rust");
            let mut parser = Parser::from(code.as_str()).with_session(session);
            if let Ok(ast) = parser
                .parse_domain(&auto_ui_dialect::UiDialect)
                .map(auto_ui_dialect::UiCode)
                .and_then(|ui| auto_ui_compiler::ui_ast::lower_ui(&ui).map(|lowered| lowered.ui))
            {
                for stmt in ast.domain_stmts() {
                    if let auto_ui_dialect::UiStmt::WidgetDecl(widget_decl) = stmt {
                        let fields: Vec<(String, String)> = widget_decl
                            .model
                            .as_ref()
                            .map(|m| {
                                m.fields
                                    .iter()
                                    .filter_map(|v| {
                                        let ty = match v.ty {
                                            auto_ui_dialect::ir::Type::Bool => Some("bool"),
                                            auto_ui_dialect::ir::Type::Int => Some("i32"),
                                            auto_ui_dialect::ir::Type::Float
                                            | auto_ui_dialect::ir::Type::Double => Some("f64"),
                                            auto_ui_dialect::ir::Type::StrOwned
                                            | auto_ui_dialect::ir::Type::StrFixed(_) => {
                                                Some("String")
                                            }
                                            _ => None,
                                        };
                                        let ty = ty.or_else(|| match &v.init {
                                            auto_ui_dialect::ir::Expr::Bool(_) => Some("bool"),
                                            auto_ui_dialect::ir::Expr::Int(_) => Some("i32"),
                                            auto_ui_dialect::ir::Expr::Float(_, _)
                                            | auto_ui_dialect::ir::Expr::Double(_, _) => {
                                                Some("f64")
                                            }
                                            auto_ui_dialect::ir::Expr::Str(_) => Some("String"),
                                            _ => None,
                                        });
                                        ty.map(|t| (v.name.to_string(), t.to_string()))
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        map.insert(widget_decl.name.to_string(), fields);
                    }
                }
            }
        }
    }
    map
}

/// Semantic info about a child component, collected via cross-file pre-scan.
/// Used by the Rust generator to replace hardcoded special-case logic
/// (Init forwarding, prop writeback, delete handling) with .at-source-driven
/// general code. Mirrors `collect_component_state_fields` in structure.
/// Defined in `auto_ui_compiler::ui_gen::rust` (the generator crate) and re-exported
/// here so `auto-man` can use it without a reverse dependency.
pub use auto_ui_compiler::ui_gen::rust::ComponentSemantics;

/// Cross-file pre-scan: for each widget, collect which props its handlers write.
/// Scans `on` blocks for assignments `self.<prop>.<field> = ...` where `<prop>`
/// matches a declared widget prop (so private state like `editing` is excluded).
pub fn collect_component_semantics(
    at_files: &[std::path::PathBuf],
) -> std::collections::HashMap<String, ComponentSemantics> {
    use auto_ui_dialect::UiStmt as Stmt;

    let mut map: std::collections::HashMap<String, ComponentSemantics> =
        std::collections::HashMap::new();
    for at_path in at_files {
        if let Ok(code) = std::fs::read_to_string(at_path) {
            let session = CompilerSession::ui().with_backend("rust");
            let mut parser = Parser::from(code.as_str()).with_session(session);
            if let Ok(ast) = parser
                .parse_domain(&auto_ui_dialect::UiDialect)
                .map(auto_ui_dialect::UiCode)
                .and_then(|ui| auto_ui_compiler::ui_ast::lower_ui(&ui).map(|lowered| lowered.ui))
            {
                for stmt in ast.domain_stmts() {
                    if let Stmt::WidgetDecl(widget_decl) = stmt {
                        let prop_names: std::collections::HashSet<String> = widget_decl
                            .props
                            .iter()
                            .map(|p| p.name.to_string())
                            .collect();
                        let mut semantics = ComponentSemantics::default();
                        // Scan handler bodies for `self.<prop>.<field> = ...` assignments.
                        if let Some(on_block) = &widget_decl.on {
                            for handler in &on_block.handlers {
                                scan_written_props(
                                    &handler.body,
                                    &prop_names,
                                    &mut semantics.written_props,
                                );
                            }
                        }
                        // Dedup while preserving order.
                        semantics.written_props.sort();
                        semantics.written_props.dedup();
                        map.insert(widget_decl.name.to_string(), semantics);
                    }
                }
            }
        }
    }
    map
}

/// Recursively scan statements for prop-write assignments.
/// Matches `self.<prop>.<field> = rhs` (two-level Dot on left, Op::Asn),
/// where `<prop>` is one of the widget's declared props.
fn scan_written_props(
    body: &auto_ui_dialect::ir::Body,
    prop_names: &std::collections::HashSet<String>,
    out: &mut Vec<String>,
) {
    use auto_ui_dialect::ir::{Expr, Stmt};
    use auto_val::Op;
    for stmt in &body.stmts {
        match stmt {
            Stmt::Expr(Expr::Bina(left, op, _)) if matches!(op, Op::Asn) => {
                // left = self.<prop>.<field>  → Dot(Dot(Ident("self"), prop), field)
                if let Expr::Dot(inner, _field) = left.as_ref() {
                    if let Expr::Dot(obj, prop) = inner.as_ref() {
                        if let Expr::Ident(name) = obj.as_ref() {
                            if name.as_str() == "self" || name.as_str() == "." {
                                let prop_str = prop.as_str().to_string();
                                if prop_names.contains(&prop_str) && !out.contains(&prop_str) {
                                    out.push(prop_str);
                                }
                            }
                        }
                    }
                }
            }
            // Recurse into control-flow constructs that contain nested bodies.
            Stmt::Expr(Expr::If(if_stmt)) => {
                for branch in &if_stmt.branches {
                    scan_written_props(&branch.body, prop_names, out);
                }
                if let Some(ref else_body) = if_stmt.else_ {
                    scan_written_props(else_body, prop_names, out);
                }
            }
            Stmt::For(for_stmt) => {
                scan_written_props(&for_stmt.body, prop_names, out);
            }
            Stmt::Block(inner_body) => {
                scan_written_props(inner_body, prop_names, out);
            }
            _ => {}
        }
    }
}

/// Regenerate only main.rs (skip Cargo.toml to preserve cargo cache).
fn regenerate_code_only(project_dir: &Path, rust_dir: &Path, src_: &PacSource) -> AutoResult<()> {
    let front_dir = front_dir_for(project_dir, src_);
    // PLAN-681 T-05（F2 bps 依赖解析面）：widget 补集进编译集 + fn 模块
    // 内嵌（resolve_bps_dependencies 头注）。
    let (bps_widget_files, bps_fn_code) = {
        let front = collect_front_entry_files(&front_dir).unwrap_or_default();
        resolve_bps_dependencies(project_dir, &front, src_)
    };
    let mut at_files = collect_front_entry_files(&front_dir)?;
    at_files.extend(bps_widget_files);
    add_package_import_at_files(&mut at_files);
    crate::util::validate_ui_files(&at_files)?;
    if at_files.is_empty() {
        // PLAN-910: an empty input set for a member that already carries a
        // generation is a named failure — never let the receipt claim an
        // empty input set as the identity of the previous artifact.
        if rust_dir.join("src").join("main.rs").exists() {
            return Err(
                "front 输入为空（无 .at 文件）但成员已有生成物；拒绝以空输入集重生成".into(),
            );
        }
        return Ok(());
    }

    let pac_path = project_dir.join("pac.at");
    let project_name = if pac_path.exists() {
        src_.name(&pac_path)
    } else {
        "MyApp".to_string()
    };

    // Plan 374 / Plan 371 Task 22a: pre-scan all .at files for StoreDecls,
    // exactly like `generate_rust_ui` does. Previously this passed `&[]`,
    // which starved `compile_at_file`'s store registration + struct/enum
    // generation — producing 86 "no field `store`" / "cannot find type
    // `StoreMsg`" errors on incremental regen of store-composable apps.
    auto_ui_compiler::ui_gen::rust::RustGenerator::clear_project_caches();
    let all_stores = collect_store_decls(&at_files);
    if !all_stores.is_empty() {
        println!(
            "  {} {} store composable(s) found",
            "Found".bright_green(),
            all_stores.len()
        );
    }
    // PLAN-039 T-13（E-D5-A 配套）：api 桩 typed 返回集注册（scan 门）。
    register_api_typed_fns_for(project_dir);
    // Plan 371 Task 22c: cross-file component state fields.
    let component_fields = collect_component_state_fields(&at_files);
    // PLAN-039 T-14（组件传型）：props 声明序预注册（构造参数重排）。
    let local_names = collect_component_prop_orders(&at_files);
    // PLAN-052：路由页 canonical store / Init 文本级预扫（父 App 先行生成
    // 需要跨文件视图；见函数头注）。
    collect_route_store_bindings(&at_files, &all_stores);
    // PLAN-052：项目内模块 fn 的 BARE_FN_SIGS 预注册——此前仅 dep 模块
    // 内嵌路径注册（3333），项目本地模块（calendar_util.at 族）无签名，
    // 消费文件（字母序先编译）的 computed 返回型落空默认 String
    // （calendar `days => build_month_grid(...)` 的 iter-on-String 株）。
    {
        let mut primer = RustGenerator::new();
        for f in &at_files {
            if let Ok(content) = fs::read_to_string(f) {
                primer.register_bare_fn_sigs_from_source(&content, true);
            }
        }
    }
    // Plan 371 L1: cross-file component semantics (written props).
    let component_semantics = collect_component_semantics(&at_files);
    // PLAN-052 F2：api 型名集合（back api.at `pub type` 已由
    // generate_api_type_structs 直编实体 struct）——front TypeDecl 的
    // Value alias 对同名跳过，避免双重定义。
    let api_type_names: std::collections::HashSet<String> = parse_api_module(project_dir)
        .map(|m| m.types.into_iter().map(|t| t.name).collect())
        .unwrap_or_default();

    let mut all_components = String::new();
    let mut all_api_imports: Vec<String> = Vec::new();
    for at_path in &at_files {
        match compile_at_file(
            at_path,
            local_names.get(at_path),
            &all_stores,
            &component_fields,
            &component_semantics,
            &api_type_names,
            project_dir,
        ) {
            Ok((code, api_imports)) => {
                all_components.push_str(&code);
                all_components.push('\n');
                all_api_imports.extend(api_imports);
            }
            Err(e) => {
                if crate::util::domain_admission_failed(&e.to_string()) {
                    return Err(e);
                }
                let file_name = at_path.file_name().unwrap_or_default().to_string_lossy();
                println!(
                    "{} Failed to compile {}: {}",
                    "Warning:".bright_yellow(),
                    file_name,
                    e
                );
            }
        }
    }

    if all_components.trim().is_empty() {
        // PLAN-910: an empty input set for a member that already carries a
        // generation is a named failure — never let the receipt claim an
        // empty input set as the identity of the previous artifact.
        if rust_dir.join("src").join("main.rs").exists() {
            return Err(
                "front 输入为空（无 .at 组件可编译）但成员已有生成物；拒绝以空输入集重生成".into(),
            );
        }
        return Ok(());
    }

    // Deduplicate API imports and generate API client once
    deduplicate_imports(&mut all_api_imports);
    if !all_api_imports.is_empty() {
        all_components.push('\n');
        all_components.push_str(&generate_api_client(project_dir, &all_api_imports)?);
    } else if let Some(module) = parse_api_module(project_dir) {
        // PLAN-052：无 `use back.api` 调用的工程（chat 全走 Http.* 直连）
        // 仍需要 back api.at 的实体型——F2 裁决后 front 同名 TypeDecl 被
        // 跳过（api struct 为唯一形态），此前随 generate_api_client 一起
        // 缺席（E0425 Contact/Identity/Message/PendingMsg 族）。此处补发
        // 类型本体；生成器函数名/端点桩仍按 imports 门控。
        let api_type_structs = generate_api_type_structs(&module);
        if !api_type_structs.is_empty() {
            all_components.push('\n');
            all_components.push_str(&api_type_structs);
        }
    }
    // PLAN-681 T-05（F2a）：bps use-fn 依赖模块内嵌。
    if !bps_fn_code.is_empty() {
        all_components.push('\n');
        all_components.push_str(&bps_fn_code);
    }

    let full_code = wrap_example(&project_name, &all_components, project_dir, src_);
    let main_rs = rust_dir.join("src").join("main.rs");
    generated_write_if_changed(&main_rs, &full_code)
        .map_err(|e| format!("Failed to write {}: {}", main_rs.display(), e))?;

    // PLAN-013 T2: regen 只写 main.rs,侧车 mod 声明须重挂。014 修正:
    // 模块文件同样以工程源为准重拷(源是唯一真身;此前 regen 免复制,
    // 侧车源更新后生成 crate 一直吃旧文件,at-app term.rs 泵扩面实测
    // 踩中)。Cargo.toml 也按 pac 现值重写(exe_name 等 014 配置 regen
    // 即生效),随后 apply_sidecar_to_crate 重注依赖 + mod 声明。
    let cargo_toml = generate_cargo_toml(&project_name, project_dir, src_);
    generated_write_if_changed(&rust_dir.join("Cargo.toml"), &cargo_toml).map_err(|e| {
        format!(
            "Failed to write {}: {}",
            rust_dir.join("Cargo.toml").display(),
            e
        )
    })?;

    let sidecar = src_.sidecar_spec(project_dir);
    if !sidecar.is_empty() {
        auto_api_gen::sidecar::apply_sidecar_to_crate(&sidecar, project_dir, rust_dir)?;
    }

    Ok(())
}

/// `project_dir` is the workspace root (where pac.at lives).
/// `output_dir` overrides the default `rust/` output directory.
/// `_project` is reserved for future full-project scaffolding.
pub fn generate_rust_ui(
    project_dir: &Path,
    output_dir: Option<&Path>,
    _project: bool,
) -> AutoResult<()> {
    let source = PacSource::legacy();
    generate_rust_ui_inner(project_dir, output_dir, _project, &source)
}

/// 请求路径（PLAN-809 T-06c 生产入口）。
pub fn generate_rust_ui_with_request(
    project_dir: &Path,
    output_dir: Option<&Path>,
    project: bool,
    req: &auto_project_model::generation_request::GenerationRequest,
) -> AutoResult<()> {
    let source = PacSource::from_request(req);
    generate_rust_ui_inner(project_dir, output_dir, project, &source)
}

fn generate_rust_ui_inner(
    project_dir: &Path,
    output_dir: Option<&Path>,
    _project: bool,
    source: &PacSource,
) -> AutoResult<()> {
    println!("{}", "Generating Rust UI code".bright_cyan());

    // PLAN-792：编译相位抽取为 compile_rust_ui_app（开发/交付共享）；
    // None = 无 .at/无 WidgetDecl（既有早退语义，输出字节与直写路径一致）。
    let Some(compiled) = compile_rust_ui_app(project_dir, source)? else {
        return Ok(());
    };
    let project_name = compiled.project_name;
    let main_widget = compiled.main_widget;
    let full_code = compiled.main_rs;

    // Validate and compile the complete source set before creating any output.
    // PLAN-910: the landing member dir is the collision-free identity dir
    // (claim refuses foreign owners and legacy basename members).
    let managed = resolve_managed_front(project_dir)?;
    let output = output_dir
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| managed.member_dir.clone());
    fs::create_dir_all(&output).map_err(|e| format!("Failed to create output directory: {}", e))?;

    // Write output as a Cargo project
    let src_dir = output.join("src");
    fs::create_dir_all(&src_dir).map_err(|e| format!("Failed to create src directory: {}", e))?;

    let main_rs = src_dir.join("main.rs");
    generated_write_if_changed(&main_rs, &full_code)
        .map_err(|e| format!("Failed to write {}: {}", main_rs.display(), e))?;

    // Generate Cargo.toml with workspace dependencies
    let cargo_toml = generate_cargo_toml(&project_name, project_dir, source);
    let cargo_path = output.join("Cargo.toml");
    generated_write_if_changed(&cargo_path, &cargo_toml)
        .map_err(|e| format!("Failed to write {}: {}", cargo_path.display(), e))?;

    // PLAN-013 T2: pac.at rust_sidecar 供给(用户 .rs 模块 + Cargo 依赖)。
    let sidecar = source.sidecar_spec(project_dir);
    if !sidecar.is_empty() {
        auto_api_gen::sidecar::apply_sidecar_to_crate(&sidecar, project_dir, &output)?;
        println!(
            "{}",
            "  rust_sidecar applied (modules + deps)".bright_green()
        );
    }

    // Note: no per-member .cargo/config.toml needed — the workspace-level
    // .cargo/config.toml sets target-dir for all members.

    // Update workspace members to include the newly created project
    auto_api_gen::rust_workspace::try_ensure_shared_workspace(project_dir)?;

    println!();
    println!("{} {}", "  Generated".bright_green(), output.display());
    println!("{} {} (main widget)", "  Entry".bright_green(), main_widget);
    println!();
    println!(
        "{}",
        "  Rust UI project generated successfully!"
            .bright_green()
            .bold()
    );

    // PLAN-910: content-identity receipt for the front member (no artifact
    // yet — builds refresh it with the published exe).
    write_front_receipt(project_dir, &managed, source, None)?;

    Ok(())
}

/// PLAN-792：编译相位产物（开发落点与交付落点共享的纯计算结果）。
pub(crate) struct CompiledRustUiApp {
    pub(crate) project_name: String,
    /// 入口 widget 名（打印用）。
    pub(crate) main_widget: String,
    /// 生成的 main.rs 最终内容（含 __InitLoaded 载荷类型改写后的形态）。
    pub(crate) main_rs: String,
}

/// Phase A（纯计算）：front 收集 → 组件编译 → wrap_example → api 载荷类型
/// 改写。开发模式（generate_rust_ui）与交付模式（generate_rust_ui_delivery）
/// 共享。PLAN-792 抽取自 generate_rust_ui 直写路径：`__InitLoaded` 改写从
/// "写盘后读回"改为内存内完成，最终落盘字节与抽取前一致。
///
/// 返回 `Ok(None)` = 无 .at 文件或无 WidgetDecl（既有早退语义）。
pub(crate) fn compile_rust_ui_app(
    project_dir: &Path,
    src_: &PacSource,
) -> AutoResult<Option<CompiledRustUiApp>> {
    let front_dir = front_dir_for(project_dir, src_);

    if !front_dir.exists() {
        return Err(format!("Front directory not found: {}", front_dir.display()).into());
    }

    // Collect .at files
    // PLAN-681 T-05（F2 bps 依赖解析面）：widget 补集进编译集 + fn 模块
    // 内嵌（resolve_bps_dependencies 头注）。
    let (bps_widget_files, bps_fn_code) = {
        let front = collect_front_entry_files(&front_dir)?;
        resolve_bps_dependencies(project_dir, &front, src_)
    };
    let mut at_files = collect_front_entry_files(&front_dir)?;
    at_files.extend(bps_widget_files);
    add_package_import_at_files(&mut at_files);
    crate::util::validate_ui_files(&at_files)?;
    if at_files.is_empty() {
        println!(
            "{}",
            "  No .at files found in front directory".bright_yellow()
        );
        return Ok(None);
    }

    println!(
        "{} {} files found",
        "  Found".bright_green(),
        at_files.len()
    );

    // Get project name from pac.at
    let pac_path = project_dir.join("pac.at");
    let project_name = if pac_path.exists() {
        src_.name(&pac_path)
    } else {
        "MyApp".to_string()
    };

    // Plan 374 Task 2-3: Pre-scan all .at files to collect StoreDecls.
    auto_ui_compiler::ui_gen::rust::RustGenerator::clear_project_caches();
    let all_stores = collect_store_decls(&at_files);
    if !all_stores.is_empty() {
        println!(
            "  {} {} store composable(s) found",
            "Found".bright_green(),
            all_stores.len()
        );
    }

    // PLAN-039 T-13（E-D5-A 配套）：api 桩 typed 返回集注册（scan 门）。
    register_api_typed_fns_for(project_dir);

    // Plan 371 Task 22c: cross-file component state fields.
    let component_fields = collect_component_state_fields(&at_files);
    // PLAN-039 T-14（组件传型）：props 声明序预注册（构造参数重排）。
    let local_names = collect_component_prop_orders(&at_files);
    // PLAN-052：路由页 canonical store / Init 文本级预扫（父 App 先行生成
    // 需要跨文件视图；见函数头注）。
    collect_route_store_bindings(&at_files, &all_stores);
    // PLAN-052：项目内模块 fn 的 BARE_FN_SIGS 预注册——此前仅 dep 模块
    // 内嵌路径注册（3333），项目本地模块（calendar_util.at 族）无签名，
    // 消费文件（字母序先编译）的 computed 返回型落空默认 String
    // （calendar `days => build_month_grid(...)` 的 iter-on-String 株）。
    {
        let mut primer = RustGenerator::new();
        for f in &at_files {
            if let Ok(content) = fs::read_to_string(f) {
                primer.register_bare_fn_sigs_from_source(&content, true);
            }
        }
    }
    // Plan 371 L1: cross-file component semantics (written props).
    let component_semantics = collect_component_semantics(&at_files);
    // PLAN-052 F2：api 型名集合（同 regenerate 面，见该面注释）。
    let api_type_names: std::collections::HashSet<String> = parse_api_module(project_dir)
        .map(|m| m.types.into_iter().map(|t| t.name).collect())
        .unwrap_or_default();

    // Compile each .at file and collect generated components
    let mut all_components = String::new();
    let mut all_api_imports: Vec<String> = Vec::new();
    for at_path in &at_files {
        let file_name = at_path.file_name().unwrap_or_default().to_string_lossy();
        println!("  {} {}", "Parsing".bright_cyan(), file_name);

        match compile_at_file(
            at_path,
            local_names.get(at_path),
            &all_stores,
            &component_fields,
            &component_semantics,
            &api_type_names,
            project_dir,
        ) {
            Ok((code, api_imports)) => {
                all_components.push_str(&code);
                all_components.push('\n');
                all_api_imports.extend(api_imports);
            }
            Err(e) => {
                if crate::util::domain_admission_failed(&e.to_string()) {
                    return Err(e);
                }
                println!(
                    "{} Failed to compile {}: {}",
                    "Warning:".bright_yellow(),
                    file_name,
                    e
                );
            }
        }
    }

    if all_components.trim().is_empty() {
        println!(
            "{}",
            "  No components generated (no WidgetDecl nodes found)".bright_yellow()
        );
        return Ok(None);
    }

    // Deduplicate API imports and generate API client once
    deduplicate_imports(&mut all_api_imports);
    if !all_api_imports.is_empty() {
        all_components.push('\n');
        all_components.push_str(&generate_api_client(project_dir, &all_api_imports)?);
    } else if let Some(module) = parse_api_module(project_dir) {
        // PLAN-052：无 `use back.api` 调用的工程（chat 全走 Http.* 直连）
        // 仍需要 back api.at 的实体型——F2 裁决后 front 同名 TypeDecl 被
        // 跳过（api struct 为唯一形态），此前随 generate_api_client 一起
        // 缺席（E0425 Contact/Identity/Message/PendingMsg 族）。此处补发
        // 类型本体；生成器函数名/端点桩仍按 imports 门控。
        let api_type_structs = generate_api_type_structs(&module);
        if !api_type_structs.is_empty() {
            all_components.push('\n');
            all_components.push_str(&api_type_structs);
        }
    }
    // PLAN-681 T-05（F2a）：bps use-fn 依赖模块内嵌。
    if !bps_fn_code.is_empty() {
        all_components.push('\n');
        all_components.push_str(&bps_fn_code);
    }

    // Wrap in main() boilerplate
    let main_widget = extract_main_widget(&all_components);
    let mut full_code = wrap_example(&project_name, &all_components, project_dir, src_);
    auto_ui_compiler::ui_gen::rust::editor_ops::append_runtime(&mut full_code);

    // PLAN-013 T2: __InitLoaded 载荷类型修正——ui_gen 硬编码
    // Vec<serde_json::Value>(JSON API 客户端世界);merged db 吸收时
    // init fn 返回具体类型(如 Vec<String>),按 api 契约改写 msg 变体。
    // PLAN-792：改写移入纯计算相位（内存内），落盘字节与写后读回一致。
    {
        let api_module = parse_api_module(project_dir);
        if let Some(module) = &api_module {
            if let Some(db) = merged_db_impl(project_dir, module) {
                if let Some(init_fn) = extract_init_api_func(&full_code) {
                    if let Some(ep) = module.endpoints.iter().find(|e| e.fn_name == init_fn) {
                        if let Some(rust_ty) = merged_scalar_rust_ty(&ep.return_type) {
                            let rewritten = full_code.replace(
                                "__InitLoaded(Vec<serde_json::Value>)",
                                &format!("__InitLoaded({rust_ty})"),
                            );
                            if rewritten != full_code {
                                full_code = rewritten;
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(Some(CompiledRustUiApp {
        project_name,
        main_widget,
        main_rs: full_code,
    }))
}

/// Extract API function names from `use back.api: fn1, fn2, ...` statements.
/// PLAN-627: 模块形态 `use back.api`（无符号清单）自 api.at 契约枚举
/// （`auto_lang::config::api_contract_fn_names_for_front`，与 ui_gen/api.rs
/// 双写同源语义）。
fn extract_api_imports_from_ast(ast: &auto_ui_dialect::UiCode, at_path: &Path) -> Vec<String> {
    let mut imports = Vec::new();
    let mut module_form = false;
    for stmt in ast.core_stmts() {
        if let auto_ui_dialect::ir::Stmt::Use(ref use_stmt) = stmt {
            if is_api_use(use_stmt) {
                if use_stmt.items.is_empty() {
                    module_form = true;
                }
                imports.extend(use_stmt.items.iter().map(|s| s.as_str().to_string()));
            }
        }
    }
    if module_form {
        for name in auto_ace_config::config::api_contract_fn_names_for_front(at_path) {
            if !imports.contains(&name) {
                imports.push(name);
            }
        }
    }
    imports
}

/// Check if a `use` statement targets `back.api`
fn is_api_use(use_stmt: &auto_ui_dialect::ir::Use) -> bool {
    if use_stmt.paths.len() == 2
        && use_stmt.paths[0].as_str() == "back"
        && use_stmt.paths[1].as_str() == "api"
    {
        return true;
    }
    if let Some(ref mp) = use_stmt.module_path {
        if mp.display() == "back.api" {
            return true;
        }
    }
    false
}

/// Compile a single .at file to Rust UI code.
/// Returns (generated_code, api_imports) so callers can deduplicate API stubs.
/// PLAN-052 F3：pac dep 的 `use <dep>.<mod>: sym` 中 **style 常量**在
/// 单文件解析面无定义（vue 轨由 dep 编译面内联样式值；rust 轨生成器的
/// style/class prop 提取只认字符串字面量）——按 use 表从 dep 模块文件
/// 提取 `pub style <sym> = "<literal>"`，对导入符号做标识符级文本替换为
/// 带引号字面量（替换后走既有 Str 发射面，生成器零改动）。use 行本身
/// 保留（解析面容忍）；无 pac/无 dep 文件/无匹配声明时原样返回。
fn inject_dep_style_constants(code: &str, project_dir: &Path) -> String {
    let pac_path = project_dir.join("pac.at");
    if !pac_path.exists() {
        return code.to_string();
    }
    let deps = parse_pac_dep_roots(&pac_path, project_dir);
    if deps.is_empty() {
        return code.to_string();
    }
    let mut replacements: Vec<(String, String)> = Vec::new();
    for line in code.lines() {
        let t = line.trim();
        if !t.starts_with("use ") {
            continue;
        }
        let Some((path_part, items_part)) = t[4..].split_once(':') else {
            continue;
        };
        let segs: Vec<&str> = path_part.trim().split('.').collect();
        if segs.len() < 2 {
            continue;
        }
        let Some((dep_name, mod_segs)) = (|| {
            for (d, _) in &deps {
                if d == segs[0] {
                    return Some((d.as_str(), &segs[1..]));
                }
            }
            None
        })() else {
            continue;
        };
        let _ = dep_name;
        // 模块定位：dep 根直下与 src/front 约定面；再退化为按文件名
        // 在 dep 树内递归定位（stylekit 形态：模块实际位于
        // vendor/<dep>/src/front/<mod>.at，而 use 路径只写模块名）。
        let Some((_, root)) = deps.iter().find(|(d, _)| d == segs[0]) else {
            continue;
        };
        let rel = mod_segs.iter().collect::<PathBuf>().with_extension("at");
        let file_name = rel
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_string());
        let module_file = [
            root.join(&rel),
            root.join("src").join("front").join(&rel),
            root.join("front").join(&rel),
        ]
        .into_iter()
        .find(|p| p.is_file())
        .or_else(|| {
            file_name
                .as_deref()
                .and_then(|n| find_file_by_name(root, n))
        });
        let Some(module_file) = module_file else {
            continue;
        };
        let Ok(module_src) = fs::read_to_string(&module_file) else {
            continue;
        };
        for item in items_part.split(',') {
            let sym = item.trim().trim_end_matches([';', ',']);
            if sym.is_empty() || replacements.iter().any(|(s, _)| s == sym) {
                continue;
            }
            for mline in module_src.lines() {
                let mt = mline.trim();
                let prefix = format!("pub style {} = ", sym);
                if let Some(rest) = mt.strip_prefix(&prefix) {
                    let val = rest.trim().trim_end_matches(';').trim_matches('"');
                    replacements.push((sym.to_string(), format!("\"{}\"", val)));
                    break;
                }
            }
        }
    }
    if replacements.is_empty() {
        return code.to_string();
    }
    // 逐行替换但跳过 use 行——导入项必须是标识符，替成字符串字面量会
    // 触发 "Expected identifier or *, got Str"（PLAN-052 F3 首测实证）。
    let mut out_lines: Vec<String> = Vec::with_capacity(code.lines().count());
    for line in code.lines() {
        if line.trim_start().starts_with("use ") {
            out_lines.push(line.to_string());
            continue;
        }
        let mut l = line.to_string();
        for (sym, literal) in &replacements {
            l = replace_identifier(&l, sym, literal);
        }
        out_lines.push(l);
    }
    out_lines.join("\n")
}

/// 标识符级替换：仅当 `name` 前后非 [A-Za-z0-9_] 时替换（防子串误伤）。
fn replace_identifier(code: &str, name: &str, replacement: &str) -> String {
    fn is_ident(c: char) -> bool {
        c.is_ascii_alphanumeric() || c == '_'
    }
    let mut out = String::with_capacity(code.len());
    let mut rest = code;
    while let Some(pos) = rest.find(name) {
        let before = rest[..pos].chars().next_back();
        let after = rest[pos + name.len()..].chars().next();
        let boundary_before = before.map(|c| !is_ident(c)).unwrap_or(true);
        let boundary_after = after.map(|c| !is_ident(c)).unwrap_or(true);
        if boundary_before && boundary_after {
            out.push_str(&rest[..pos]);
            out.push_str(replacement);
            rest = &rest[pos + name.len()..];
        } else {
            out.push_str(&rest[..pos + name.len()]);
            rest = &rest[pos + name.len()..];
        }
    }
    out.push_str(rest);
    out
}

/// 在 dep 目录树内按文件名递归定位模块文件（深度限 6 层，防环/防广域）。
fn find_file_by_name(root: &Path, name: &str) -> Option<PathBuf> {
    fn walk(dir: &Path, name: &str, depth: u32) -> Option<PathBuf> {
        if depth > 6 {
            return None;
        }
        let entries = std::fs::read_dir(dir).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(hit) = walk(&path, name, depth + 1) {
                    return Some(hit);
                }
            } else if path.file_name().and_then(|n| n.to_str()) == Some(name) {
                return Some(path);
            }
        }
        None
    }
    walk(root, name, 0)
}

// The UI parser retains declaration spans but drops on-only argument
// annotations and defaults unannotated function parameters to int. Check
// the original spelling against the parsed parameter list before using it.
fn native_parameter_spelling(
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

fn restore_native_handler_types(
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

fn compile_at_file(
    at_path: &Path,
    local_names: Option<&std::collections::HashMap<String, String>>,
    stores: &[auto_ui_dialect::ast::StoreDecl],
    component_fields: &std::collections::HashMap<String, Vec<(String, String)>>,
    component_semantics: &std::collections::HashMap<String, ComponentSemantics>,
    api_type_names: &std::collections::HashSet<String>,
    project_dir: &Path,
) -> AutoResult<(String, Vec<String>)> {
    let raw_code = fs::read_to_string(at_path)
        .map_err(|e| format!("Failed to read {}: {}", at_path.display(), e))?;
    // PLAN-052 F3：dep style 常量注入（见函数头注）。
    let code = inject_dep_style_constants(&raw_code, project_dir);

    // PLAN-052 F3（正解）：PLAN-635 的 use-imported 样式配方须在解析前
    // 预注册（parser 符号检查钩子）——pipeline.rs 先例；此前 rust 轨缺
    // 此步，stylekit 配方名（caption_text 族）在解析期即 UndefinedVariable。
    // 注：clear+replay 为每文件一轮（pipeline 单文件进程同构）；app 内跨
    // front 文件的本地配方互引不在此面（当前语料无此形态）。
    let base_dir = at_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let recipe_imports =
        auto_ui_compiler::design_tokens::recipe::prepare_style_recipe_imports(&base_dir, &code)
            .map_err(|e| format!("Failed to prepare style recipe imports: {e}"))?;

    // Parse with UI scenario targeting rust backend
    let session = CompilerSession::ui().with_backend("rust");
    let mut parser = Parser::from(code.as_str());
    parser = parser.with_session(session);
    let ast = parser
        .parse_domain(&auto_ui_dialect::UiDialect)
        .map(auto_ui_dialect::UiCode)
        .and_then(|ui| auto_ui_compiler::ui_ast::lower_ui(&ui).map(|lowered| lowered.ui))
        .map_err(|e| format!("Parse error: {:?}", e))?;

    // PLAN-052 F3：解析后重放配方注册（imported + 本地 + 校验）——与
    // pipeline.rs load_and_validate 同链，保持 rust 轨配方表不空转。
    auto_ui_compiler::design_tokens::recipe::load_and_validate_style_recipes_with_imports(
        &recipe_imports,
        &ast,
    )
    .map_err(|e| e.to_string())?;

    let tokens = auto_ui_dialect::frontend::lexer::Lexer::new(&code)
        .tokenize_all().unwrap_or_default();
    let raw_tokens = (raw_code != code).then(|| {
        auto_ui_dialect::frontend::lexer::Lexer::new(&raw_code)
            .tokenize_all().unwrap_or_default()
    });
    let mut output = String::new();
    let mut generator = RustGenerator::new();
    if let Some(aliases) = local_names {
        generator.set_local_fn_aliases(aliases.clone());
    }


    // PLAN-039 T-12（批次 E）：预填 store 字段类型表——app.at 与
    // *_store.at 分文件编译（字母序 app 在前），`.store.<field>.<sub>`
    // 降链判定需要跨 widget 的字段型视图（表全局幂等，逐文件重填无扰）。
    // shim 家族注入在 wrap_example（main.rs 组装级一次——per-file 会撞
    // 多文件拼接的重复定义）。
    for store in stores {
        generator.prime_store_field_types(store);
    }

    // Extract API imports from `use back.api: ...` statements
    let api_imports = extract_api_imports_from_ast(&ast, at_path);

    // Plan 374 Task 1: Register view fn fragments BEFORE extracting widgets.
    auto_ui_compiler::aura::extract::clear_view_fragments();
    for stmt in ast.domain_stmts() {
        if let auto_ui_dialect::UiStmt::ViewFragmentDecl(frag) = stmt {
            auto_ui_compiler::aura::extract::register_view_fragment(&frag);
        }
    }

    // Plan 374 Task 2: Register store names for store.X rewriting (all files),
    // but only GENERATE the store struct in the file that declares it.
    // PLAN-681 T-05（E0618 收口）：预填 store msg 载荷表——on-only 根
    // handler 的载荷推断源（app.at 字母序先编译，须跨文件预填）。
    auto_ui_compiler::ui_gen::rust::register_store_msg_payloads(stores);
    // PLAN-052：逐文件 store 注册——只注册本文件 `use` 导入的 store；首个
    // 用 canonical 别名 "store"（历史形态保形），其余按 use 路径别名
    // （blog app.at 三 store 族：store/article_store/draft_store）。无 store
    // 导入的文件（纯组件/风格文件）沿用全量 canonical 注册（历史行为——
    // 组件 .store 引用经父同步面注入）。
    auto_ui_compiler::ui_gen::rust::RustGenerator::clear_store_names();
    let mut imported_stores: Vec<(String, String)> = Vec::new();
    for stmt in ast.core_stmts() {
        if let auto_ui_dialect::ir::Stmt::Use(u) = stmt {
            let alias = u
                .paths
                .last()
                .map(|p| p.as_str().to_string())
                .or_else(|| {
                    u.module_path
                        .as_ref()
                        .and_then(|mp| mp.display().rsplit('.').next().map(|s| s.to_string()))
                })
                .unwrap_or_default();
            for item in &u.items {
                if stores.iter().any(|s| s.name.as_str() == item.as_str())
                    && !imported_stores.iter().any(|(_, n)| n == item.as_str())
                {
                    imported_stores.push((alias.clone(), item.to_string()));
                }
            }
        }
    }
    if imported_stores.is_empty() {
        if stores.len() == 1 {
            generator.register_store("store", stores[0].name.as_str());
        }
    } else {
        for (idx, (alias, name)) in imported_stores.iter().enumerate() {
            generator.register_store(if idx == 0 { "store" } else { alias.as_str() }, name);
        }
    }
    // Check if THIS file contains any StoreDecl — only generate the store(s)
    // declared here. PLAN-052：此前 file_has_store 为真即发射**全部** stores
    // ——多 store 文件族（blog 三 store）每份定义按声明文件数重复 N 次
    // （E0592 duplicate `new` / E0119 conflicting Clone / E0034 multiple
    // applicable items 共 ~90 错）。Rust 项序无关，单份定义即可。
    let file_store_names: std::collections::HashSet<String> = ast
        .domain_stmts()
        .filter_map(|s| match s {
            auto_ui_dialect::UiStmt::StoreDecl(d) => Some(d.name.to_string()),
            _ => None,
        })
        .collect();
    if !file_store_names.is_empty() {
        for store in stores
            .iter()
            .filter(|s| file_store_names.contains(s.name.as_str()))
        {
            let mut fake_decl = auto_ui_dialect::ast::WidgetDecl {
                name: store.name.clone(),
                messages: store.messages.clone(),
                model: store.model.clone(),
                computed: store.computed.clone(),
                view: None,
                named_views: Vec::new(),
                on: store.on.clone(),
                bind: None,
                props: Vec::new(),
                routes: None,
                lifecycle: Vec::new(),
                style: None,
                ext_imports: Vec::new(),
                watch: Vec::new(),
                expose: Vec::new(),
                setup: None,
                actions: None,
                timer: store.timer.clone(),
                design: None,
            };
            restore_native_handler_types(raw_tokens.as_deref().unwrap_or(&tokens), &mut fake_decl);
            match auto_ui_compiler::aura::extract_widget_from_decl(&fake_decl) {
                Ok(mut aura_widget) => {
                    aura_widget.api_imports = api_imports.clone();
                    let rust_code = generator
                        .generate(&aura_widget)
                        .map_err(|e| e.to_string())?;
                    output.push_str(&rust_code);
                    output.push('\n');
                }
                Err(e) => {
                    eprintln!("  Warning: store '{}' extraction failed: {}", store.name, e);
                }
            }
        }
    }

    // Plan 371 Task 22c: register every component's own scalar state fields.
    for (name, fields) in component_fields.iter() {
        generator.register_component_state(name, fields.clone());
    }
    // Plan 371 L1: register every component's semantics (written props).
    for (name, sem) in component_semantics.iter() {
        generator.register_component_semantics(name, sem.clone());
    }

    // Extract AURA widgets from AST
    for stmt in ast.domain_stmts() {
        if let auto_ui_dialect::UiStmt::WidgetDecl(widget_decl) = stmt {
            let mut widget_decl = widget_decl.clone();
            restore_native_handler_types(&tokens, &mut widget_decl);
            let mut aura_widget = auto_ui_compiler::aura::extract_widget_from_decl(&widget_decl)
                .map_err(|e| e.to_string())?;
            aura_widget.api_imports = api_imports.clone();

            let rust_code = generator
                .generate(&aura_widget)
                .map_err(|e| e.to_string())?;

            output.push_str(&rust_code);
            output.push('\n');
        }
    }

    // Back API records already have a declaration in the generated client.
    for stmt in ast.core_stmts() {
        if let auto_ui_dialect::ir::Stmt::TypeDecl(type_decl) = stmt {
            if api_type_names.contains(type_decl.name.as_str()) {
                continue;
            }
            output.push_str(&generate_type_struct(&type_decl));
            output.push('\n');
        }
    }

    // PLAN-039 T-12（批次 E）：store 文件级自由 fn 的 rust 轨发射（vue 
    // 轨 module_fns 通道 parity）——`fn esc(s str) str` 株（kanban 写端点
    // body JSON 转义）此前静默丢弃，生成 handler 报 cannot find function。
    // #[api]/test fn 由 extract_module_fn 门跳过；参数/返回按声明型直译，
    // 函数体复用 handler 语句翻译链（join/postprocess 全含）。
    for stmt in ast.core_stmts() {
        if let auto_ui_dialect::ir::Stmt::Fn(fn_decl) = stmt {
            if auto_ui_compiler::aura::extract::extract_module_fn(&fn_decl).is_some() {
                let mut fn_decl = fn_decl.clone();
                if let Some(args) = native_parameter_spelling(&tokens, fn_decl.span) {
                    RustGenerator::infer_record_parameters(&mut fn_decl, &args);
                }
                output.push_str(&generate_module_fn_rust(&mut generator, &fn_decl));
                output.push('\n');
            }
        }
    }

    // NOTE: API stubs are NOT generated here — callers collect all imports
    // across files and generate stubs once to avoid duplicates.

    Ok((output, api_imports))
}

/// Deduplicate API imports, preserving order.
fn deduplicate_imports(imports: &mut Vec<String>) {
    let mut seen = std::collections::HashSet::new();
    imports.retain(|s| seen.insert(s.clone()));
}

/// PLAN-013 T2: merged 模式的 db.at 吸收件(转译码 + 可覆盖的 fn 名集)。
struct MergedDbImpl {
    code: String,
    fns: std::collections::HashSet<String>,
}

/// PLAN-681 T-02（route A 前半）：伴生模块 + 端点体模块的 merged 内嵌件。
/// 标量契约(无 primary pub type)且无 db.at 时——门控与 back 侧
/// api_gen.rs generate_rust_server 的 route A 同款；fsys/TreeIcon 等
/// 伴生实现与剥属性行转译的 api 端点体进 front 进程内嵌入。
struct MergedRouteAImpl {
    api_impl: String,
    companions: Vec<(String, String)>, // (mod name, rust source)
}

/// PLAN-842 T-15：route A 门控三分。`Inapplicable` = 设计上不走 route A
/// （primary pub type 在案或 db.at 存在——db 吸收/结构契约臂是正式路径）；
/// `TranspileFailed` = 本可走 route A（标量契约、无 db）但伴生/端点体
/// 转译失败——CRUD 兜底仍生成（对齐 back 侧 generate_rust_server 的
/// 「transpile failure falls back to the skeleton」既有语义），但生成物
/// 必须留可观测标记，不得静默兜底。
enum MergedRouteAOutcome {
    Inapplicable,
    Active(MergedRouteAImpl),
    TranspileFailed(String),
}

fn prepare_back_source_for_route_a(src: &str) -> String {
    let normalized = src.replace("\r\n", "\n");
    let no_attrs = strip_route_a_api_attr_lines(&normalized);
    let recs = rewrite_route_a_record_aliases(&no_attrs);
    let task_fixed = rewrite_route_a_dot_task(&recs);
    collapse_route_a_object_literals(&task_fixed)
}

fn strip_route_a_api_attr_lines(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        if line.trim_start().starts_with("#[api") {
            if line.ends_with('\n') {
                out.push('\n');
            }
        } else {
            out.push_str(line);
        }
    }
    out
}

fn normalize_route_a_type_token(raw: &str) -> String {
    let s = raw.trim();
    if let Some(rest) = s.strip_prefix("[]") {
        return format!("List<{}>", normalize_route_a_type_token(rest));
    }
    s.to_string()
}

fn rewrite_route_a_record_aliases(src: &str) -> String {
    let lines: Vec<&str> = src.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        let prefix = if trimmed.starts_with("pub type ") {
            Some("pub type ")
        } else if trimmed.starts_with("type ") {
            Some("type ")
        } else {
            None
        };
        if let Some(prefix) = prefix {
            let indent = &line[..line.len() - trimmed.len()];
            let after_kw = &trimmed[prefix.len()..];
            if let Some((lhs, rhs)) = after_kw.split_once('=') {
                let type_name = lhs.trim();
                let rhs_trim = rhs.trim();
                if rhs_trim == "{" {
                    out.push(format!("{indent}{prefix}{type_name} {{"));
                    i += 1;
                    while i < lines.len() {
                        let fline = lines[i];
                        let ft = fline.trim();
                        if ft == "}" {
                            out.push(format!("{indent}}}"));
                            i += 1;
                            break;
                        }
                        if ft.is_empty() || ft.starts_with("//") {
                            out.push(fline.to_string());
                        } else {
                            let findent = &fline[..fline.len() - fline.trim_start().len()];
                            let body_part = ft.trim_end_matches(',').trim();
                            if let Some((fname, fty)) = body_part.split_once(':') {
                                out.push(format!(
                                    "{findent}{} {}",
                                    fname.trim(),
                                    normalize_route_a_type_token(fty)
                                ));
                            } else {
                                out.push(format!("{findent}{body_part}"));
                            }
                        }
                        i += 1;
                    }
                    continue;
                }
            }
        }
        out.push(line.to_string());
        i += 1;
    }
    out.join("\n")
}

/// Rewrite `.task` property access (outside strings/comments, when not a longer ident)
/// to `["task"]`, because `task` is reserved keyword `r-task` in `auto-source.at`.
fn rewrite_route_a_dot_task(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len() + 16);
    let mut i = 0;
    let mut in_str = false;
    let mut in_comment = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_comment {
            let ch = src[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            if b == b'\n' {
                in_comment = false;
            }
            continue;
        }
        if in_str {
            let ch = src[i..].chars().next().unwrap();
            out.push(ch);
            if b == b'\\' && i + 1 < bytes.len() {
                i += 1;
                let next = src[i..].chars().next().unwrap();
                out.push(next);
                i += next.len_utf8();
            } else {
                if b == b'"' {
                    in_str = false;
                }
                i += ch.len_utf8();
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            in_comment = true;
            out.push_str("//");
            i += 2;
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        if b == b'.' && src[i..].starts_with(".task") {
            let after = bytes.get(i + 5).copied().unwrap_or(b' ');
            if !after.is_ascii_alphanumeric() && after != b'_' {
                out.push_str("[\"task\"]");
                i += 5;
                continue;
            }
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Find the matching `}` for the `{` at `open_idx`, skipping strings and line comments.
fn find_matching_brace_route_a(src: &str, open_idx: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let mut i = open_idx;
    let mut depth = 0i32;
    let mut in_str = false;
    let mut in_comment = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_comment {
            if b == b'\n' {
                in_comment = false;
            }
            i += 1;
            continue;
        }
        if in_str {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            in_comment = true;
            i += 2;
            continue;
        }
        if b == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Return true if the non-empty, non-comment body inside `{ ... }` starts with `<ident>:`
/// and therefore represents a multi-line object literal rather than a statement block.
fn body_looks_like_object_literal(inner: &str) -> bool {
    let mut rest = inner;
    loop {
        let trimmed = rest.trim_start();
        if trimmed.starts_with("//") {
            match trimmed.find('\n') {
                Some(nl) => rest = &trimmed[nl + 1..],
                None => return false,
            }
        } else {
            rest = trimmed;
            break;
        }
    }
    let bytes = rest.as_bytes();
    if bytes.is_empty() || !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_') {
        return false;
    }
    let mut j = 1;
    while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
        j += 1;
    }
    while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
        j += 1;
    }
    j < bytes.len() && bytes[j] == b':' && bytes.get(j + 1).copied() != Some(b':')
}

/// Strip `// ...` comments (outside string literals) and collapse newlines/whitespace inside an object literal.
fn flatten_object_literal_inner(inner: &str) -> String {
    let collapsed = collapse_route_a_object_literals(inner);
    let bytes = collapsed.as_bytes();
    let mut out = String::with_capacity(collapsed.len());
    let mut i = 0;
    let mut in_str = false;
    let mut in_comment = false;
    let mut pending_space = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_comment {
            if b == b'\n' {
                in_comment = false;
                pending_space = !out.is_empty();
            }
            i += 1;
            continue;
        }
        if in_str {
            let ch = collapsed[i..].chars().next().unwrap();
            out.push(ch);
            if b == b'\\' && i + 1 < bytes.len() {
                i += 1;
                let next = collapsed[i..].chars().next().unwrap();
                out.push(next);
                i += next.len_utf8();
            } else {
                if b == b'"' {
                    in_str = false;
                }
                i += ch.len_utf8();
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            in_comment = true;
            i += 2;
            continue;
        }
        if b == b'"' {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        if b.is_ascii_whitespace() {
            pending_space = !out.is_empty();
            i += 1;
            continue;
        }
        if pending_space && !out.is_empty() {
            out.push(' ');
        }
        pending_space = false;
        let ch = collapsed[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    let trimmed = out.trim();
    trimmed.trim_end_matches(',').trim().to_string()
}

/// Collapse multi-line object literals (`{\n key: val,\n ... \n}`) onto a single line
/// so `auto-source.at` accepts them cleanly. Preserves newline count via trailing newlines
/// outside the literal? No — just collapses cleanly; line numbers are only for diagnostics.
fn collapse_route_a_object_literals(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut in_str = false;
    let mut in_comment = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_comment {
            let ch = src[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            if b == b'\n' {
                in_comment = false;
            }
            continue;
        }
        if in_str {
            let ch = src[i..].chars().next().unwrap();
            out.push(ch);
            if b == b'\\' && i + 1 < bytes.len() {
                i += 1;
                let next = src[i..].chars().next().unwrap();
                out.push(next);
                i += next.len_utf8();
            } else {
                if b == b'"' {
                    in_str = false;
                }
                i += ch.len_utf8();
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            in_comment = true;
            out.push_str("//");
            i += 2;
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        if b == b'{' {
            // Only collapse `{ ... }` when it contains a newline and looks like an object literal.
            if let Some(close) = find_matching_brace_route_a(src, i) {
                let inner = &src[i + 1..close];
                if inner.contains('\n') && body_looks_like_object_literal(inner) {
                    let prev_non_ws = out.trim_end().bytes().last().unwrap_or(b' ');
                    let after_obj_prefix = matches!(
                        prev_non_ws,
                        b'=' | b'(' | b'[' | b',' | b':' | b'{'
                    ) || out.trim_end().ends_with("return");
                    if after_obj_prefix {
                        let flat = flatten_object_literal_inner(inner);
                        out.push_str("{ ");
                        out.push_str(&flat);
                        out.push_str(" }");
                        i = close + 1;
                        continue;
                    }
                }
            }
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn post_process_route_a_rs(src: &str) -> String {
    let mut lines = Vec::new();
    for line in src.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("#![allow(") {
            continue;
        }
        let mut s = line.to_string();
        s = s.replace("Term.engine_", "Term::engine_");
        s = s.replace(".to_upper()", ".to_uppercase()");
        s = s.replace(".to_lower()", ".to_lowercase()");
        s = s.replace("[(\"task\") as usize]", "[\"task\"]");
        if s.contains("serde_json::json!") && s.contains("vec![]") {
            s = s.replace("vec![]", "Vec::<serde_json::Value>::new()");
        }
        s = rewrite_route_a_override_kw(&s);
        s = rewrite_route_a_has_key_bool(&s);
        s = rewrite_route_a_string_lit_init(&s);
        s = rewrite_route_a_empty_value_vec(&s);
        lines.push(s);
    }
    let joined = lines.join("\n");
    let dyn_fixed = rewrite_route_a_dynamic_field_access(&joined);
    let json_list_fixed = rewrite_route_a_json_list_binding(&dyn_fixed);
    rewrite_route_a_borrow_str_args(&json_list_fixed)
}

/// PLAN-287: Rewrite `let <name>: List = auto_host_runtime::a2r_std::json::parse(...);`
/// to `let <name>: Vec<serde_json::Value> = ... .as_array().cloned().unwrap_or_default();`
/// and unwrap string JSON elements when interpolated into `format!("{}{}", "", <name>[...])`.
/// Scoped per function boundary so sibling functions reusing a variable name are untouched.
fn find_matching_bracket_close_paren(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth: usize = 1;
    let mut in_string = false;
    let mut escaped = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return if bytes.get(i + 1) == Some(&b')') {
                        Some(i)
                    } else {
                        None
                    };
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn rewrite_route_a_json_list_binding(src: &str) -> String {
    let mut list_vars: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for line in src.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("pub fn ")
            || trimmed.starts_with("fn ")
            || trimmed.starts_with("pub async fn ")
            || trimmed.starts_with("async fn ")
        {
            list_vars.clear();
        }
        if let Some(rest) = trimmed
            .strip_prefix("let mut ")
            .or_else(|| trimmed.strip_prefix("let "))
        {
            if let Some((var_part, rhs_part)) = rest.split_once(": List = ") {
                let var_name = var_part.trim();
                let rhs = rhs_part.trim().trim_end_matches(';');
                if rhs.starts_with("auto_host_runtime::a2r_std::json::parse(")
                    && !var_name.is_empty()
                    && var_name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    let indent = &line[..line.len() - trimmed.len()];
                    let kw = if trimmed.starts_with("let mut ") {
                        "let mut "
                    } else {
                        "let "
                    };
                    if !list_vars.iter().any(|v| v == var_name) {
                        list_vars.push(var_name.to_string());
                    }
                    out.push(format!(
                        "{indent}{kw}{var_name}: Vec<serde_json::Value> = ({rhs}).as_array().cloned().unwrap_or_default();"
                    ));
                    continue;
                }
            }
        }
        let mut s = line.to_string();
        for v in &list_vars {
            let needle_prefix = format!("format!(\"{{}}{{}}\", \"\", {v}[");
            if s.contains(&needle_prefix) {
                let mut rebuilt = String::with_capacity(s.len() + 64);
                let mut rest = s.as_str();
                while let Some(pos) = rest.find(&needle_prefix) {
                    rebuilt.push_str(&rest[..pos]);
                    let after_open = &rest[pos + needle_prefix.len()..];
                    if let Some(end_bracket) = find_matching_bracket_close_paren(after_open) {
                        let idx_expr = &after_open[..end_bracket];
                        rebuilt.push_str(&format!(
                            "({v}[{idx_expr}].as_str().map(str::to_owned).unwrap_or_else(|| {v}[{idx_expr}].to_string()))"
                        ));
                        rest = &after_open[end_bracket + 2..];
                    } else {
                        rebuilt.push_str(&needle_prefix);
                        rest = after_open;
                    }
                }
                rebuilt.push_str(rest);
                s = rebuilt;
            }
        }
        out.push(s);
    }
    out.join("\n")
}

fn rewrite_route_a_override_kw(line: &str) -> String {
    if !line.contains("override") {
        return line.to_string();
    }
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len() + 4);
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            let ch = line[i..].chars().next().unwrap();
            out.push(ch);
            if b == b'\\' && i + 1 < bytes.len() {
                i += 1;
                let next = line[i..].chars().next().unwrap();
                out.push(next);
                i += next.len_utf8();
            } else {
                if b == b'"' {
                    in_str = false;
                }
                i += ch.len_utf8();
            }
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        if line[i..].starts_with("override") {
            let prev = if i > 0 { bytes[i - 1] } else { b' ' };
            let next = bytes.get(i + 8).copied().unwrap_or(b' ');
            let prev_ident = prev.is_ascii_alphanumeric() || prev == b'_' || prev == b'#';
            let next_ident = next.is_ascii_alphanumeric() || next == b'_';
            if !prev_ident && !next_ident {
                out.push_str("r#override");
                i += 8;
                continue;
            }
        }
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Unwrap `(if auto_host_runtime::a2r_std::json::has_key(...) { 1_i64 } else { 0_i64 })`
/// to `auto_host_runtime::a2r_std::json::has_key(...)` when NOT immediately followed by `!= 0`.
fn rewrite_route_a_has_key_bool(line: &str) -> String {
    const PREFIX: &str = "if auto_host_runtime::a2r_std::json::has_key(";
    const SUFFIX: &str = " { 1_i64 } else { 0_i64 }";
    if !line.contains(PREFIX) {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(pos) = rest.find(PREFIX) {
        out.push_str(&rest[..pos]);
        let after_if = &rest[pos + 3..]; // starts with `auto_host_runtime::a2r_std::json::has_key(`
        if let Some(suf_pos) = after_if.find(SUFFIX) {
            let call = &after_if[..suf_pos];
            let tail = &after_if[suf_pos + SUFFIX.len()..];
            let is_int_cmp = tail.starts_with(") != 0") || tail.starts_with(" != 0");
            if is_int_cmp {
                out.push_str(&rest[pos..pos + 3 + suf_pos + SUFFIX.len()]);
            } else {
                out.push_str(call);
            }
            rest = tail;
        } else {
            out.push_str(&rest[pos..pos + PREFIX.len()]);
            rest = &rest[pos + PREFIX.len()..];
        }
    }
    out.push_str(rest);
    out
}

/// Rewrite `let (mut )?name: String = "...";` (literal without `.to_string()`) to append `.to_string()`.
fn rewrite_route_a_string_lit_init(line: &str) -> String {
    let trimmed = line.trim_start();
    if !trimmed.starts_with("let ") || !trimmed.contains(": String = \"") || !trimmed.ends_with("\";") {
        return line.to_string();
    }
    if trimmed.ends_with(".to_string();") {
        return line.to_string();
    }
    let without_semi = &line[..line.len() - 1];
    format!("{without_semi}.to_string();")
}

/// Rewrite `let mut name: Vec<serde_json::Value> = vec![];` to `let mut name = Vec::new();`
/// so Rust infers the real element type (`Vec<String>`, `Vec<bool>`, `Vec<SysDiskItem>`, or `Vec<Value>`).
fn rewrite_route_a_empty_value_vec(line: &str) -> String {
    const NEEDLE: &str = ": Vec<serde_json::Value> = vec![];";
    if line.contains(NEEDLE) {
        line.replace(NEEDLE, " = Vec::new();")
    } else {
        line.to_string()
    }
}

/// Two-pass rewrite for `api_impl`:
/// 1. Collect `dynamic` / `Vec<dynamic>` / JSON-pushed vec names per function.
/// 2. Rewrite `var.field` (non-method) -> `var["field"]`, `if x["k"] {` -> `.as_bool()`,
///    `for m in x["k"] {` -> `.as_array().into_iter().flatten()`, `x["k"].to_lowercase()` -> `__ra_str(&x["k"]).to_lowercase()`,
///    and `let mut v = x["k"];` -> `__ra_str(&x["k"]).to_string()`.
fn rewrite_route_a_dynamic_field_access(src: &str) -> String {
    let lines: Vec<&str> = src.lines().collect();
    // Pass 1: group lines by function and collect all dynamic vars/vecs in each function.
    let mut fn_dyn_vars: Vec<std::collections::BTreeSet<String>> = Vec::new();
    let mut fn_dyn_vecs: Vec<std::collections::BTreeSet<String>> = Vec::new();
    let mut line_fn_idx: Vec<Option<usize>> = vec![None; lines.len()];
    let mut cur_fn: Option<usize> = None;
    for (idx, line) in lines.iter().enumerate() {
        let t = line.trim();
        if t.starts_with("fn ") || t.starts_with("pub fn ") {
            let fi = fn_dyn_vars.len();
            fn_dyn_vars.push(std::collections::BTreeSet::new());
            fn_dyn_vecs.push(std::collections::BTreeSet::new());
            cur_fn = Some(fi);
            if let (Some(open), Some(close)) = (t.find('('), t.find(')')) {
                for p in t[open + 1..close].split(',') {
                    if let Some((name, ty)) = p.split_once(':') {
                        let name = name.trim().to_string();
                        let ty = ty.trim();
                        if ty == "dynamic" || ty == "serde_json::Value" {
                            fn_dyn_vars[fi].insert(name);
                        } else if ty == "Vec<dynamic>" || ty == "Vec<serde_json::Value>" {
                            fn_dyn_vecs[fi].insert(name);
                        }
                    }
                }
            }
            line_fn_idx[idx] = cur_fn;
            continue;
        }
        line_fn_idx[idx] = cur_fn;
        let Some(fi) = cur_fn else { continue };
        if t.starts_with("let ") {
            let rest = t.strip_prefix("let ").unwrap().trim_start();
            let rest = rest.strip_prefix("mut ").unwrap_or(rest);
            if let Some((name, after)) = rest.split_once(':') {
                let name = name.trim().to_string();
                let ty = after.split('=').next().unwrap_or("").trim();
                if ty == "dynamic" || ty == "serde_json::Value" {
                    fn_dyn_vars[fi].insert(name);
                } else if ty == "Vec<dynamic>" || ty == "Vec<serde_json::Value>" {
                    fn_dyn_vecs[fi].insert(name);
                }
            }
        }
        if t.contains(".push(serde_json::json!") {
            if let Some((lhs, _)) = t.split_once(".push(") {
                fn_dyn_vecs[fi].insert(lhs.trim().to_string());
            }
        }
    }
    // Second sub-pass: propagate `for var in dyn_vec` inside each function.
    for (idx, line) in lines.iter().enumerate() {
        let Some(fi) = line_fn_idx[idx] else { continue };
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("for ") {
            if let Some((var, iter)) = rest.split_once(" in ") {
                let var = var.trim().to_string();
                let iter_base = iter
                    .trim()
                    .trim_end_matches('{')
                    .trim()
                    .trim_end_matches(".clone()");
                if fn_dyn_vecs[fi].contains(iter_base)
                    || iter_base
                        .split_once("[\"")
                        .or_else(|| iter_base.split_once('.'))
                        .map(|(v, _)| fn_dyn_vars[fi].contains(v))
                        .unwrap_or(false)
                {
                    fn_dyn_vars[fi].insert(var);
                }
            }
        }
    }
    // Pass 2: rewrite each line using its function's complete dynamic variable set.
    let mut out = Vec::with_capacity(lines.len());
    for (idx, line) in lines.iter().enumerate() {
        let mut s = (*line).to_string();
        if let Some(fi) = line_fn_idx[idx] {
            for v in &fn_dyn_vars[fi] {
                s = replace_dyn_field_dot(&s, v);
                // Avoid moving a `serde_json::Value` local passed by value to a helper
                // when it is reused later in the same function (e.g. `selectOptionsOf(field_spec, ...)`).
                let move_call = format!("selectOptionsOf({v},");
                if s.contains(&move_call) {
                    s = s.replace(&move_call, &format!("selectOptionsOf({v}.clone(),"));
                }
                // `let mut kind = field_spec["kind"];` -> `let mut kind = __ra_str(&field_spec["kind"]).to_string();`
                let let_pat = format!(" = {v}[\"");
                if s.trim_start().starts_with("let mut ") && s.contains(&let_pat) && s.ends_with("\"];") {
                    if let Some(eq) = s.find(&let_pat) {
                        let rhs = &s[eq + 3..s.len() - 1];
                        s = format!("{} = __ra_str(&{rhs}).to_string();", &s[..eq]);
                    }
                }
                // `if sub["is_table"] {` -> `if sub["is_table"].as_bool().unwrap_or(false) {`
                let if_pat = format!("if {v}[\"");
                if s.trim_start().starts_with(&if_pat) && s.trim_end().ends_with("\"] {") {
                    let end = s.rfind("\"] {").unwrap();
                    s = format!("{}\"].as_bool().unwrap_or(false) {{", &s[..end]);
                }
                // `for m in grp["members"] {` -> `for m in grp["members"].as_array().into_iter().flatten() {`
                let for_pat = format!(" in {v}[\"");
                if s.trim_start().starts_with("for ") && s.contains(&for_pat) && s.trim_end().ends_with("\"] {") {
                    let end = s.rfind("\"] {").unwrap();
                    s = format!("{}\"].as_array().into_iter().flatten() {{", &s[..end]);
                }
                // `e["name"].to_lowercase()` -> `__ra_str(&e["name"]).to_lowercase()`
                for meth in [".to_lowercase()", ".to_uppercase()"] {
                    let pat = format!("{v}[\"");
                    if s.contains(&pat) && s.contains(meth) {
                        let needle = format!("{meth}");
                        if let Some(mp) = s.find(&needle) {
                            if let Some(vp) = s[..mp].rfind(&pat) {
                                let expr = &s[vp..mp];
                                if expr.ends_with("\"]") {
                                    s = format!(
                                        "{}__ra_str(&{expr}){meth}{}",
                                        &s[..vp],
                                        &s[mp + meth.len()..]
                                    );
                                }
                            }
                        }
                    }
                }
                // `format!("{}{}", ..., e["frag"])` -> `format!("{}{}", ..., __ra_str(&e["frag"]))`
                let fmt_tail = format!(", {v}[\"");
                if s.contains("format!(\"{}{}\",") && s.contains(&fmt_tail) {
                    let mut rebuilt = String::with_capacity(s.len() + 16);
                    let mut rest = s.as_str();
                    while let Some(p) = rest.find(&fmt_tail) {
                        rebuilt.push_str(&rest[..p + 2]);
                        let after = &rest[p + 2..];
                        if let Some(cl) = after.find("\"])") {
                            let inner = &after[..cl + 2];
                            rebuilt.push_str(&format!("__ra_str(&{inner})"));
                            rest = &after[cl + 2..];
                        } else {
                            rebuilt.push_str(&after[..fmt_tail.len() - 2]);
                            rest = &after[fmt_tail.len() - 2..];
                        }
                    }
                    rebuilt.push_str(rest);
                    s = rebuilt;
                }
            }
            // Avoid moving a `serde_json::Value` out of `grp["id"]` when pushing to a Vec.
            if s.contains(".push(") && s.contains("[\"") && s.trim_end().ends_with("\"]);") {
                let trimmed_end = s.trim_end();
                let without = &trimmed_end[..trimmed_end.len() - 2];
                s = format!("{without}.clone());");
            }
        }
        out.push(s);
    }
    out.join("\n")
}

fn replace_dyn_field_dot(line: &str, var: &str) -> String {
    let needle = format!("{var}.");
    if !line.contains(&needle) {
        return line.to_string();
    }
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len() + 8);
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            let ch = line[i..].chars().next().unwrap();
            out.push(ch);
            if b == b'\\' && i + 1 < bytes.len() {
                i += 1;
                let next = line[i..].chars().next().unwrap();
                out.push(next);
                i += next.len_utf8();
            } else {
                if b == b'"' {
                    in_str = false;
                }
                i += ch.len_utf8();
            }
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        if line[i..].starts_with(&needle) {
            let prev = if i > 0 { bytes[i - 1] } else { b' ' };
            let prev_ident = prev.is_ascii_alphanumeric() || prev == b'_' || prev == b'.';
            if !prev_ident {
                let fstart = i + needle.len();
                let mut fend = fstart;
                while fend < bytes.len()
                    && (bytes[fend].is_ascii_alphanumeric() || bytes[fend] == b'_')
                {
                    fend += 1;
                }
                let next = bytes.get(fend).copied().unwrap_or(b' ');
                if fend > fstart && next != b'(' {
                    let field = &line[fstart..fend];
                    out.push_str(&format!("{var}[\"{field}\"]"));
                    i = fend;
                    continue;
                }
            }
        }
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// General `&str` borrow pass for `api_impl`: when a bare local variable of type `String`
/// is passed to a local `fn` or `a2r_std::json::get_frag_str` parameter typed `&str`, add `&`.
fn rewrite_route_a_borrow_str_args(src: &str) -> String {
    let mut str_param_map: std::collections::HashMap<String, Vec<bool>> =
        std::collections::HashMap::new();
    for line in src.lines() {
        let t = line.trim();
        let rest = if let Some(r) = t.strip_prefix("pub fn ") {
            r
        } else if let Some(r) = t.strip_prefix("fn ") {
            r
        } else {
            continue;
        };
        let Some(open) = rest.find('(') else { continue };
        let Some(close) = rest[open..].find(')').map(|c| open + c) else {
            continue;
        };
        let name = rest[..open].trim().to_string();
        let flags: Vec<bool> = rest[open + 1..close]
            .split(',')
            .filter(|p| !p.trim().is_empty())
            .map(|p| {
                p.split_once(':')
                    .map(|(_, ty)| ty.trim() == "&str")
                    .unwrap_or(false)
            })
            .collect();
        if flags.iter().any(|b| *b) {
            str_param_map.insert(name, flags);
        }
    }
    str_param_map.insert(
        "auto_host_runtime::a2r_std::json::get_frag_str".to_string(),
        vec![true, true],
    );
    str_param_map.insert(
        "auto_host_runtime::a2r_std::json::get_at_frag_str".to_string(),
        vec![true, false],
    );

    let mut string_locals: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for line in src.lines() {
        let t = line.trim();
        if t.starts_with("fn ") || t.starts_with("pub fn ") {
            string_locals.clear();
            out.push(line.to_string());
            continue;
        }
        if t.starts_with("let ") {
            let rest = t.strip_prefix("let ").unwrap().trim_start();
            let rest = rest.strip_prefix("mut ").unwrap_or(rest);
            if let Some((name, after)) = rest.split_once(':') {
                let ty = after.split('=').next().unwrap_or("").trim();
                if ty == "String" {
                    string_locals.insert(name.trim().to_string());
                }
            }
        }
        let mut s = line.to_string();
        for (fname, flags) in &str_param_map {
            s = borrow_bare_string_args_in_call(&s, fname, flags, &string_locals);
        }
        out.push(s);
    }
    out.join("\n")
}

fn borrow_bare_string_args_in_call(
    line: &str,
    fname: &str,
    flags: &[bool],
    string_locals: &std::collections::BTreeSet<String>,
) -> String {
    let needle = format!("{fname}(");
    if !line.contains(&needle) {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len() + 8);
    let mut rest = line;
    while let Some(pos) = rest.find(&needle) {
        let prev_ok = if pos == 0 {
            true
        } else {
            let p = rest.as_bytes()[pos - 1];
            !(p.is_ascii_alphanumeric() || p == b'_')
        };
        if !prev_ok {
            out.push_str(&rest[..pos + needle.len()]);
            rest = &rest[pos + needle.len()..];
            continue;
        }
        out.push_str(&rest[..pos + needle.len()]);
        let args_start = pos + needle.len();
        let bytes = rest.as_bytes();
        let mut depth = 1i32;
        let mut j = args_start;
        let mut in_str = false;
        while j < bytes.len() && depth > 0 {
            let b = bytes[j];
            if in_str {
                if b == b'\\' && j + 1 < bytes.len() {
                    j += 2;
                    continue;
                }
                if b == b'"' {
                    in_str = false;
                }
            } else {
                match b {
                    b'"' => in_str = true,
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    _ => {}
                }
            }
            if depth > 0 {
                j += 1;
            }
        }
        if depth != 0 {
            rest = &rest[args_start..];
            continue;
        }
        let args_str = &rest[args_start..j];
        let mut args = Vec::new();
        let mut cur_start = 0;
        let mut d = 0i32;
        let mut in_s = false;
        let ab = args_str.as_bytes();
        let mut k = 0;
        while k < ab.len() {
            let b = ab[k];
            if in_s {
                if b == b'\\' && k + 1 < ab.len() {
                    k += 2;
                    continue;
                }
                if b == b'"' {
                    in_s = false;
                }
            } else {
                match b {
                    b'"' => in_s = true,
                    b'(' | b'[' | b'{' => d += 1,
                    b')' | b']' | b'}' => d -= 1,
                    b',' if d == 0 => {
                        args.push(&args_str[cur_start..k]);
                        cur_start = k + 1;
                    }
                    _ => {}
                }
            }
            k += 1;
        }
        args.push(&args_str[cur_start..]);
        let new_args: Vec<String> = args
            .iter()
            .enumerate()
            .map(|(idx, a)| {
                let at = a.trim();
                let is_str_param = flags.get(idx).copied().unwrap_or(false);
                if is_str_param && string_locals.contains(at) {
                    format!("&{at}")
                } else if is_str_param
                    && at.starts_with("&(")
                    && at.contains("[\"")
                    && at.ends_with("\"])")
                {
                    format!("__ra_str({at})")
                } else {
                    let lead = &a[..a.len() - a.trim_start().len()];
                    format!("{lead}{}", borrow_bare_string_args_in_call(at, fname, flags, string_locals))
                }
            })
            .collect();
        out.push_str(&new_args.join(", "));
        out.push(')');
        rest = &rest[j + 1..];
    }
    out.push_str(rest);
    out
}

fn merged_route_a_impl(
    project_dir: &Path,
    module: &auto_api_contract::ApiModule,
) -> MergedRouteAOutcome {
    let _ = module;
    if project_dir.join("src").join("back").join("db.at").exists() {
        return MergedRouteAOutcome::Inapplicable;
    }
    let back_dir = project_dir.join("src").join("back");
    let mut companions = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&back_dir) {
        let mut stems: Vec<String> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().map(|x| x == "at").unwrap_or(false))
            .filter_map(|e| {
                e.file_name()
                    .to_str()
                    .map(|s| s.trim_end_matches(".at").to_string())
            })
            .filter(|stem| stem != "api" && stem != "db")
            .collect();
        stems.sort();
        for stem in stems {
            let content = match std::fs::read_to_string(back_dir.join(format!("{stem}.at"))) {
                Ok(c) => c,
                Err(e) => {
                    return MergedRouteAOutcome::TranspileFailed(format!(
                        "read companion {stem}.at: {e}"
                    ))
                }
            };
            let prepared = prepare_back_source_for_route_a(&content);
            match auto_api_gen::api_gen::transpile_back_module_to_rs_with_proofs(
                &stem,
                &prepared,
                Some(back_dir.clone()),
            ) {
                Ok((rs, _)) => {
                    let processed = post_process_route_a_rs(
                        &auto_api_gen::api_gen::post_process_companion_rs(rs),
                    );
                    companions.push((stem, processed));
                }
                Err(e) => {
                    return MergedRouteAOutcome::TranspileFailed(format!(
                        "transpile companion {stem}.at: {e}"
                    ))
                }
            }
        }
    }
    let api_at = match std::fs::read_to_string(back_dir.join("api.at")) {
        Ok(c) => c,
        Err(e) => return MergedRouteAOutcome::TranspileFailed(format!("read api.at: {e}")),
    };
    let prepared_api = prepare_back_source_for_route_a(&api_at);
    let api_impl = match auto_api_gen::api_gen::transpile_back_module_to_rs_with_proofs(
        "api_impl",
        &prepared_api,
        Some(back_dir.clone()),
    ) {
        Ok((rs, _)) => {
            post_process_route_a_rs(&auto_api_gen::api_gen::post_process_companion_rs(rs))
        }
        Err(e) => return MergedRouteAOutcome::TranspileFailed(format!("transpile api.at: {e}")),
    };
    MergedRouteAOutcome::Active(MergedRouteAImpl {
        api_impl,
        companions,
    })
}

/// 载入并转译 src/back/db.at;含「引用工程外类型面」(crate::types /
/// super:: 依赖,015-notes 类结构型 db)的转译件不可吸收——避免 front
/// crate 里悬空引用;此时返回 None,endpoint 落回 JSON CRUD 脚手架。
/// PLAN-060 T-04：db 吸收扩展——types/companions 一并内嵌 + 签名解析。
/// 既有 `merged_db_impl` 对 `crate::types` 引用直接放弃（015-notes 类结构
/// 型 db 全中），导入函数因此落空实现；本扩展把 back 侧被引用的模块
/// （types 由 api.at 类型面生成，其余 `crate::X` 按 back/X.at 转译）与 db
/// 一起内嵌，并解析 db 函数签名供 endpoint 委派做 i32/i64/&str 适配。
struct DbFnSig {
    name: String,
    params: Vec<(String, String)>,
    ret: Option<String>,
}

struct MergedAbsorb {
    modules: Vec<(String, String)>, // (mod name, rust source)
    db_fns: Vec<DbFnSig>,
    api_impl_fns: Vec<DbFnSig>,
}

/// 从转译后的 Rust 源码解析 `pub fn name(args) -> ret` 签名（够用即可：
/// db.at 生成码形态固定，参数类型为标量/&str/Vec/结构名，无泛型嵌套逗号）。
fn parse_db_fn_sigs(code: &str) -> Vec<DbFnSig> {
    let mut out = Vec::new();
    for line in code.lines() {
        let t = line.trim_start();
        let Some(rest) = t.strip_prefix("pub fn ") else {
            continue;
        };
        let Some(open) = rest.find('(') else { continue };
        let name = rest[..open].trim().to_string();
        let mut depth = 0i32;
        let mut close = None;
        for (i, ch) in rest[open..].char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(open + i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close) = close else { continue };
        let args_str = &rest[open + 1..close];
        let after = rest[close + 1..].trim();
        let ret = after
            .strip_prefix("->")
            .map(|r| r.trim().trim_end_matches('{').trim().to_string());
        let mut params = Vec::new();
        let mut depth2 = 0i32;
        let mut cur = String::new();
        for ch in args_str.chars() {
            match ch {
                '<' | '(' | '[' => {
                    depth2 += 1;
                    cur.push(ch);
                }
                '>' | ')' | ']' => {
                    depth2 -= 1;
                    cur.push(ch);
                }
                ',' if depth2 == 0 => {
                    if !cur.trim().is_empty() {
                        params.push(cur.trim().to_string());
                        cur.clear();
                    }
                }
                _ => cur.push(ch),
            }
        }
        if !cur.trim().is_empty() {
            params.push(cur.trim().to_string());
        }
        let parsed = params
            .into_iter()
            .filter_map(|p| {
                let (n, ty) = p.split_once(':')?;
                Some((
                    n.trim().trim_start_matches("mut ").to_string(),
                    ty.trim().to_string(),
                ))
            })
            .collect();
        out.push(DbFnSig {
            name,
            params: parsed,
            ret,
        });
    }
    out
}

/// 收集源码里的 `crate::<ident>` 引用名。
fn crate_refs(code: &str) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let bytes = code.as_bytes();
    let needle = b"crate::";
    let mut i = 0;
    while i + needle.len() < bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let mut j = i + needle.len();
            let start = j;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            if j > start {
                out.insert(code[start..j].to_string());
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

fn merged_absorb(
    project_dir: &Path,
    module: &auto_api_contract::ApiModule,
) -> Option<MergedAbsorb> {
    // Full module absorption supplies structural API return types. Scalar-only
    // contracts retain the established db-first/explicit demo fallback path.
    if module.types.is_empty() {
        return None;
    }
    let back = project_dir.join("src").join("back");
    let db_at = std::fs::read_to_string(back.join("db.at")).ok()?;
    // PLAN-060：带 source_dir 的转译（PLAN-885 G2）——否则导入函数签名缺失，
    // db 内 `repository::repo_create(title, ...)` 漏 & 报 E0308。
    let (db_rs, _proofs) = auto_api_gen::api_gen::transpile_back_module_to_rs_with_proofs(
        "db",
        &db_at,
        Some(back.clone()),
    )
    .map_err(|error| eprintln!("[merged-back] db transpilation failed: {error}"))
    .ok()?;
    let db_code = auto_api_gen::api_gen::post_process_db_rs(db_rs);
    // Use the authored signatures, including asynchronous resource returns.
    // The shared Web emitter verifies the original endpoint producer references.
    let api_at = std::fs::read_to_string(back.join("api.at")).ok()?;
    let (api_impl_rs, _) = auto_api_gen::api_gen::transpile_back_module_to_rs_with_proofs(
        "api",
        &api_at,
        Some(back.clone()),
    )
    .map_err(|error| eprintln!("[merged-back] endpoint transpilation failed: {error}"))
    .ok()?;
    let api_impl_code =
        auto_api_gen::api_gen::post_process_db_rs(api_impl_rs).replace(" -> impl ", " -> ");
    let api_impl_code =
        auto_api_gen::api_gen::promote_api_types_in_companion(&api_impl_code, &module.types);
    let mut modules: Vec<(String, String)> = Vec::new();
    // 传递闭包：db 引用的 back 模块一并转译；types 由调用方以 api.at 类型面
    // 生成（back 侧 types.rs 同源），此处不重复。
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut queue: Vec<String> = crate_refs(&db_code).into_iter().collect();
    queue.extend(crate_refs(&api_impl_code));
    let mut guard = 0;
    while let Some(name) = queue.pop() {
        guard += 1;
        if guard > 32 {
            break;
        }
        if name == "types" || name == "db" || name == "api" || name == "api_impl" {
            continue;
        }
        if !seen.insert(name.clone()) {
            continue;
        }
        let path = back.join(format!("{name}.at"));
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok((rs, _)) = auto_api_gen::api_gen::transpile_back_module_to_rs_with_proofs(
            &name,
            &content,
            Some(back.clone()),
        )
        .map_err(|error| eprintln!("[merged-back] companion {name} transpilation failed: {error}")) else {
            return None;
        };
        let rs = auto_api_gen::api_gen::post_process_companion_rs(rs);
        let rs = auto_api_gen::api_gen::promote_api_types_in_companion(&rs, &module.types);
        queue.extend(crate_refs(&rs));
        modules.push((name, rs));
    }
    let api_impl_code = rewrite_calls_in(&api_impl_code, &[("db", parse_db_fn_sigs(&db_code))], 0);
    let api_impl_fns = parse_db_fn_sigs(&api_impl_code);
    let api_impl_code = match api_impl_code.split_once('\n') {
        Some((attributes, body)) if attributes.starts_with("#![") => {
            format!("{attributes}\nuse crate::types::*;\n{body}")
        }
        _ => format!("use crate::types::*;\n{api_impl_code}"),
    };
    modules.push(("api_impl".to_string(), api_impl_code));
    let companions_for_rewrite: Vec<(String, String)> =
        modules.iter().filter(|(n, _)| n != "db").cloned().collect();
    let mut db_code = db_code;
    rewrite_companion_args(&mut db_code, &companions_for_rewrite);
    let db_fns = parse_db_fn_sigs(&db_code);
    modules.push(("db".to_string(), db_code));
    Some(MergedAbsorb {
        modules,
        db_fns,
        api_impl_fns,
    })
}

/// Align the generated calls with the signatures of the embedded backend modules.
fn rewrite_companion_args(db_code: &mut String, companions: &[(String, String)]) {
    let modules: Vec<_> = companions
        .iter()
        .map(|(name, src)| (name.as_str(), parse_db_fn_sigs(src)))
        .collect();
    *db_code = rewrite_calls_in(db_code, &modules, 0);
}

fn rewrite_calls_in(text: &str, modules: &[(&str, Vec<DbFnSig>)], depth: u8) -> String {
    if depth > 6 {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let mut best: Option<(usize, &str, &[DbFnSig])> = None;
        for (name, signatures) in modules {
            let pat = format!("{name}::");
            if let Some(p) = rest.find(&pat) {
                if best.is_none_or(|(position, _, _)| p < position) {
                    best = Some((p, name, signatures));
                }
            }
        }
        let Some((pos, name, signatures)) = best else {
            out.push_str(rest);
            break;
        };
        let (head, tail) = rest.split_at(pos);
        out.push_str(head);
        let Some(fn_start) = tail.find('(') else {
            out.push_str(tail);
            break;
        };
        let fname = tail[name.len() + 2..fn_start].trim().to_string();
        out.push_str(&tail[..fn_start + 1]);
        let after = &tail[fn_start + 1..];
        let mut level = 1i32;
        let mut end = None;
        for (i, ch) in after.char_indices() {
            match ch {
                '(' => level += 1,
                ')' => {
                    level -= 1;
                    if level == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else {
            out.push_str(after);
            break;
        };
        let args = split_top_level_args(&after[..end]);
        let sig = signatures.iter().find(|s| s.name == fname);
        let rewritten: Vec<String> = args
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let inner = rewrite_calls_in(a, modules, depth + 1);
                let parameter = sig
                    .and_then(|s| s.params.get(i))
                    .map(|(_, ty)| ty.as_str());
                match parameter {
                    Some("&str") if !inner.starts_with('&') && !inner.starts_with('"') => {
                        format!("&{inner}")
                    }
                    Some("bool" | "i32" | "i64" | "u32" | "u64" | "f32" | "f64") => {
                        // The API transpiler may borrow a scalar argument. Only
                        // remove a borrow around a plain identifier or literal.
                        inner.strip_prefix('&').filter(|value| {
                            !value.is_empty()
                                && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                        }).map(str::to_owned).unwrap_or(inner)
                    }
                    _ => inner,
                }
            })
            .collect();
        out.push_str(&rewritten.join(", "));
        out.push(')');
        rest = &after[end + 1..];
    }
    out
}
fn split_top_level_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for ch in s.chars() {
        match ch {
            '(' | '<' | '[' => {
                depth += 1;
                cur.push(ch);
            }
            ')' | '>' | ']' => {
                depth -= 1;
                cur.push(ch);
            }
            ',' if depth == 0 => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// PLAN-060 T-04：跨命名空间类型垫片。db 侧结构字段是 i64（a2r int 宽），
/// front 侧是 i32；同名结构各存一份（front 根 + `types` 模块），边界按字段
/// 生成双向转换，避免污染 UI 侧处处 as。
fn merged_shim_fns(module: &auto_api_contract::ApiModule) -> String {
    merged_shim_fns_for_mod(module, "crate::types")
}

fn merged_shim_fns_for_mod(
    module: &auto_api_contract::ApiModule,
    target_mod: &str,
) -> String {
    let mut code = String::new();
    let known: std::collections::HashSet<&str> =
        module.types.iter().map(|t| t.name.as_str()).collect();
    let field_conv = |tname: &str,
                      field: &str,
                      to_ui: bool,
                      known: &std::collections::HashSet<&str>|
     -> Option<String> {
        let ty = ty_of_field(module, tname, field)?;
        let trimmed_ty = ty.trim();
        let list_inner = trimmed_ty
            .strip_prefix("[]")
            .or_else(|| trimmed_ty.strip_prefix("List<").and_then(|s| s.strip_suffix('>')));
        let base = list_inner
            .unwrap_or(trimmed_ty)
            .trim()
            .trim_start_matches('?');
        if trimmed_ty == "int" {
            return Some(if to_ui {
                format!("x.{field} as i32")
            } else {
                format!("x.{field} as i64")
            });
        }
        if list_inner.is_some() {
            if known.contains(base) {
                let f = if to_ui { "__db2ui" } else { "__ui2db" };
                return Some(format!("x.{field}.into_iter().map({f}_{base}).collect()"));
            }
            return Some(format!("x.{field}"));
        }
        if known.contains(base) {
            let f = if to_ui { "__db2ui" } else { "__ui2db" };
            return Some(format!("{f}_{base}(x.{field})"));
        }
        Some(format!("x.{field}"))
    };
    for t in &module.types {
        let mut fwd = Vec::new();
        let mut rev = Vec::new();
        let mut ok = true;
        for fld in &t.fields {
            match field_conv(&t.name, &fld.name, true, &known) {
                Some(e) => fwd.push(format!("{}: {}", fld.name, e)),
                None => ok = false,
            }
            match field_conv(&t.name, &fld.name, false, &known) {
                Some(e) => rev.push(format!("{}: {}", fld.name, e)),
                None => ok = false,
            }
        }
        if !ok {
            continue;
        }
        code.push_str(&format!(
            "#[allow(dead_code)]\nfn __db2ui_{}(x: {}::{}) -> {} {{\n    {} {{ {} }}\n}}\n",
            t.name, target_mod, t.name, t.name, t.name, fwd.join(", ")
        ));
        code.push_str(&format!(
            "#[allow(dead_code)]\nfn __ui2db_{}(x: {}) -> {}::{} {{\n    {}::{} {{ {} }}\n}}\n\n",
            t.name, t.name, target_mod, t.name, target_mod, t.name, rev.join(", ")
        ));
    }
    code
}

fn ty_of_field<'a>(
    module: &'a auto_api_contract::ApiModule,
    tname: &str,
    field: &str,
) -> Option<&'a str> {
    module
        .types
        .iter()
        .find(|t| t.name == tname)?
        .fields
        .iter()
        .find(|f| f.name == field)
        .map(|f| f.ty.as_str())
}

/// PLAN-060 T-04：按 db 实际签名把 endpoint 委派到 `db::<fn>`（i32↔i64、
/// PLAN-060 T-04：按 db 实际签名把 endpoint 委派到 db::<fn>（i32↔i64、
/// String↔&str 适配；参数个数不一致即放弃，落既有臂）。
fn merged_db_delegate_typed(
    absorb: &MergedAbsorb,
    module: &auto_api_contract::ApiModule,
    endpoint: &auto_api_contract::ApiEndpoint,
) -> Option<String> {
    let (target_mod, sig) = if let Some(s) = absorb
        .api_impl_fns
        .iter()
        .find(|f| f.name == endpoint.fn_name)
    {
        ("api_impl", s)
    } else {
        (
            "db",
            absorb.db_fns.iter().find(|f| f.name == endpoint.fn_name)?,
        )
    };
    merged_delegate_with_signature(module, endpoint, target_mod, sig, &endpoint.fn_name)
}

fn merged_delegate_with_signature(
    module: &ApiModule,
    endpoint: &ApiEndpoint,
    target_mod: &str,
    sig: &DbFnSig,
    exported_name: &str,
) -> Option<String> {
    if sig.params.len() != endpoint.params.len() {
        return None;
    }
    let known: std::collections::HashSet<&str> =
        module.types.iter().map(|t| t.name.as_str()).collect();
    let mut ui_params = Vec::new();
    let mut call_args = Vec::new();
    for (p, (_, db_ty)) in endpoint.params.iter().zip(sig.params.iter()) {
        let ui_ty = auto_type_to_rust(&p.ty);
        let base = p.ty.trim().trim_start_matches("[]").trim_start_matches('?');
        let arg = if known.contains(base) {
            if p.ty.trim().starts_with("[]") {
                format!("{}.into_iter().map(__ui2db_{}).collect()", p.name, base)
            } else {
                format!("__ui2db_{}({})", base, p.name)
            }
        } else {
            match db_ty.as_str() {
                "i64" => format!("{} as i64", p.name),
                "Vec<i64>" if ui_ty == "Vec<i32>" => {
                    format!("{}.into_iter().map(i64::from).collect()", p.name)
                }
                t if t.starts_with('&') => format!("&{}", p.name),
                _ => p.name.clone(),
            }
        };
        ui_params.push(format!("{}: {}", p.name, ui_ty));
        call_args.push(arg);
    }
    let ret_ui = auto_type_to_rust(endpoint.return_type.trim());
    let ret_trim = endpoint.return_type.trim();
    let ret_list_inner = ret_trim
        .strip_prefix("[]")
        .or_else(|| ret_trim.strip_prefix("List<").and_then(|s| s.strip_suffix('>')));
    let rbase = ret_list_inner
        .unwrap_or(ret_trim)
        .trim()
        .trim_start_matches('?');
    let db_ret = sig.ret.clone().unwrap_or_else(|| "()".to_string());
    let call = format!("{target_mod}::{}({})", sig.name, call_args.join(", "));
    let (ret_clause, call_expr) = if ret_ui == "()" || ret_ui.is_empty() {
        (String::new(), call)
    } else if known.contains(rbase) {
        let conv = if ret_list_inner.is_some() {
            format!("{}.into_iter().map(__db2ui_{}).collect()", call, rbase)
        } else if ret_trim.starts_with('?') {
            format!("{}.map(__db2ui_{})", call, rbase)
        } else {
            format!("__db2ui_{}({})", rbase, call)
        };
        (format!(" -> {ret_ui}"), conv)
    } else if db_ret == "i64" && ret_ui == "i32" {
        (format!(" -> {ret_ui}"), format!("{call} as i32"))
    } else if db_ret == "Vec<i64>" && ret_ui == "Vec<i32>" {
        (format!(" -> {ret_ui}"), format!("{call}.into_iter().map(|value| value as i32).collect()"))
    } else if db_ret == "&str" && ret_ui == "String" {
        (format!(" -> {ret_ui}"), format!("{call}.to_string()"))
    } else {
        (format!(" -> {ret_ui}"), call)
    };
    Some(format!(
        "fn {}({}){} {{\n    {}\n}}\n\n",
        exported_name,
        ui_params.join(", "),
        ret_clause,
        call_expr
    ))
}
fn merged_db_impl(
    project_dir: &Path,
    module: &auto_api_contract::ApiModule,
) -> Option<MergedDbImpl> {
    let db_file = project_dir.join("src").join("back").join("db.at");
    let content = std::fs::read_to_string(db_file).ok()?;
    let _ = module;
    let db_rs = auto_api_gen::api_gen::transpile_db_to_rs(&content).ok()?;
    let rs = auto_api_gen::api_gen::post_process_db_rs(db_rs);
    if rs.contains("crate::types") || rs.contains("super::") || rs.contains("crate::api::") {
        return None;
    }
    let fns = auto_api_gen::api_gen::extract_db_fn_names(&rs);
    if fns.is_empty() {
        return None;
    }
    Some(MergedDbImpl { code: rs, fns })
}

/// api.at 类型面的标量子集 → Rust 类型;[]str / List<str> 映射 Vec<String>。
/// 结构型/未知类型返回 None(endpoint 不可吸收)。
fn merged_scalar_rust_ty(ty: &str) -> Option<&'static str> {
    match ty.trim() {
        "int" | "i64" => Some("i64"),
        "str" | "String" => Some("String"),
        "bool" => Some("bool"),
        "float" | "f32" => Some("f32"),
        "double" | "f64" => Some("f64"),
        "void" | "()" => Some("()"),
        "[]str" | "[]String" | "List<str>" | "List<String>" => Some("Vec<String>"),
        "[]int" | "List<int>" | "List<i64>" => Some("Vec<i64>"),
        _ => None,
    }
}

/// db 吸收的 endpoint 委托 fn;不可覆盖(无同名 db fn / 非标量面)→ None。
fn merged_db_delegate(
    db: &MergedDbImpl,
    endpoint: &auto_api_contract::ApiEndpoint,
) -> Option<String> {
    if !db.fns.contains(endpoint.fn_name.as_str()) {
        return None;
    }
    let mut sig = Vec::new();
    let mut call_args = Vec::new();
    for p in &endpoint.params {
        let ty = merged_scalar_rust_ty(&p.ty)?;
        // PLAN-019:参数面与 014 返回面同型校正——UI 模型 int 是 i32,
        // db 侧 .at int 转译是 i64;垫片参数取 i32、调用处 as i64 升位,
        // 否则 `api_f(self.int_field)` 编不下(app.at 多 Pane 槽位实测,
        // 014 "返回面统一降位" 的镜像面)。
        match ty {
            "i64" => {
                sig.push(format!("{}: i32", p.name));
                call_args.push(format!("{} as i64", p.name));
            }
            "String" => {
                // a2r str 形参是 &str(String 按引用传);标量按值。
                sig.push(format!("{}: String", p.name));
                call_args.push(format!("&{}", p.name));
            }
            other => {
                sig.push(format!("{}: {}", p.name, other));
                call_args.push(p.name.clone());
            }
        }
    }
    let ret_ty = merged_scalar_rust_ty(&endpoint.return_type)?;
    let args = call_args.join(", ");
    let ret_clause: String;
    let call;
    if ret_ty == "i64" {
        // 014 修正:UI 模型 int 是 i32(collect prop types Type::Int),
        // db 侧 .at int 转译是 i64——返回面统一降位,否则
        // `self.x = api_int()` 编不过(at-app 光标/几何回读实测)。
        ret_clause = " -> i32".to_string();
        call = format!("db::{}({}) as i32", endpoint.fn_name, args);
    } else if ret_ty == "()" {
        ret_clause = String::new();
        call = format!("db::{}({})", endpoint.fn_name, args);
    } else {
        ret_clause = format!(" -> {ret_ty}");
        call = format!("db::{}({})", endpoint.fn_name, args);
    };
    Some(format!(
        "fn {}({}){} {{\n    {}\n}}\n\n",
        endpoint.fn_name,
        sig.join(", "),
        ret_clause,
        call
    ))
}

/// Generate API client functions for Rust UI.
/// Parses the API definition from src/back/api.at and generates reqwest HTTP calls (Plan 388 W1: migrated from ureq).
/// Falls back to heuristic stubs if the API file can't be parsed.
fn generate_api_client(project_dir: &Path, api_imports: &[String]) -> AutoResult<String> {
    // AUTO_HTTP_PORT lets multiple `auto run` instances coexist; default 8080.
    let base_url = crate::util::http_base_url();

    // Try to parse api.at to get real endpoint definitions
    let mut api_module = parse_api_module(project_dir);
    if let Some(module) = &mut api_module {
        // Resource endpoints remain on the backend HTTP transport. The Rust UI
        // call generator handles JSON arguments and results.
        if let Some(endpoint) = module.endpoints.iter().find(|endpoint| {
            endpoint.response.is_http_exclusive() && api_imports.contains(&endpoint.fn_name)
        }) {
            return Err(format!(
                "Rust UI endpoint {} requires a resource HTTP client ({:?})",
                endpoint.fn_name, endpoint.response
            ).into());
        }
        module.endpoints.retain(|endpoint| !endpoint.response.is_http_exclusive());
    }
    eprintln!(
        "[plan060] api_client project_dir={} merged={} module={:?} endpoints={}",
        project_dir.display(),
        std::env::var("AUTO_VM_MERGE").as_deref() != Ok("0"),
        api_module.as_ref().map(|m| m.endpoints.len()),
        api_module.as_ref().map(|m| m.types.len()).unwrap_or(0)
    );

    // PLAN-039 T-13（批次 E，E-D5-A 类型化株）：back api.at `pub type` →
    // Rust struct 发射（serde derive + Default）——kanban BoardsStore 的
    // `Vec<Card>`/`Meta` 字段此前找不到类型本体（E0425 ×4：类型声明在
    // back 文件，compile_at_file 只扫 front .at 的 TypeDecl 且 Value 化）。
    // 类型化发射后 `.cards[i].column` 直达字段（E-D2 字段表配套）。
    let api_type_structs = api_module
        .as_ref()
        .map(generate_api_type_structs)
        .unwrap_or_default();

    // Plan 347: In merged mode (AUTO_VM_MERGE != "0", the default), generate
    // in-process direct-call functions instead of HTTP client code.
    let merged_mode = std::env::var("AUTO_VM_MERGE").as_deref() != Ok("0");

    if merged_mode {
        if let Some(module) = &api_module {
            return Ok(generate_merged_api_client(module, project_dir, &api_type_structs));
        }
        // Fallback to stubs if no api.at found
        return Ok(generate_api_stubs(api_imports));
    }

    // Split mode: generate HTTP client functions.
    // PLAN-021 T-09 根修:本函数唯一消费方 = rust 轨前台 crate(单 exe)。
    // api:rust 此前经 AUTO_VM_MERGE=0 强制走下方 split-HTTP——生成
    // Value 型 HTTP wrapper,从零构建必炸(auto-term 253 错)且使单 exe
    // 依赖外部 back 进程。017 merged 承诺 = db.at 吸收进 front crate
    // 进程内直调:凡 db.at 可吸收(全部端点有同名 db fn 且标量面)一律
    // 优先走 merged 直调;吸收不可用才回落 split-HTTP。
    if let Some(module) = &api_module {
        if merged_db_impl(project_dir, module).is_some()
            || merged_absorb(project_dir, module).is_some()
        {
            return Ok(generate_merged_api_client(module, project_dir, &api_type_structs));
        }
    }
    if let Some(module) = &api_module {
        let mut code = String::new();
        code.push_str(&api_type_structs);
        // Plan 349 step 1: Generate a TLS-aware HTTP client helper.
        code.push_str(&generate_http_client_helper());
        // Plan 349 step 2-3: Generate upload/download utility functions.
        code.push_str(&generate_http_utility_functions());
        // Plan 350 step 4: Generate WebSocket client functions.
        code.push_str(&generate_ws_functions());

        for endpoint in &module.endpoints {
            code.push_str(&generate_endpoint_fn(endpoint, &base_url));
            if api_imports.contains(&endpoint.fn_name) {
                code.push_str(&generate_http_endpoint(endpoint, &base_url, true));
            }
            code.push('\n');
        }
        return Ok(code);
    }

    // Fallback: heuristic stubs based on function name convention
    Ok(generate_api_stubs(api_imports))
}

/// PLAN-039 T-13（批次 E，E-D5-A 类型化株）：back api.at `pub type` →
/// Rust struct 发射（serde derive + Default）。字段型走 auto_type_to_rust
/// （`[]Card` → `Vec<Card>` 递归；user 型透传=同批 struct 前置声明序由
/// ApiModule.types 的声明序保证——.at 文件内 CardsResult 引用 Card 时
/// Card 已先声明，Rust 项序无关）。Default：数值 0/串空/bool false/
/// Vec 空——kanban 空态引导（empty 判据）与 back 缺席容差兼容。
fn generate_api_type_structs(module: &ApiModule) -> String {
    let mut code = String::new();
    for t in &module.types {
        let fields: Vec<String> = t
            .fields
            .iter()
            .map(|f| format!("    pub {}: {},", f.name, auto_type_to_rust(&f.ty)))
            .collect();
        code.push_str(&format!(
            "#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]\npub struct {} {{\n{}\n}}\n\n",
            t.name,
            fields.join("\n")
        ));
    }
    code
}

/// Parse the API module from src/back/api.at
fn parse_api_module(project_dir: &Path) -> Option<ApiModule> {
    let back_dir = if project_dir.join("src").join("back").exists() {
        project_dir.join("src").join("back")
    } else if project_dir.join("back").exists() {
        project_dir.join("back")
    } else {
        return None;
    };

    let api_file = back_dir.join("api.at");
    if !api_file.exists() {
        return None;
    }

    let content = fs::read_to_string(&api_file).ok()?;
    auto_api_gen::api_gen::try_full_parse(&content)
        .or_else(|| auto_api_gen::api_gen::extract_api_lenient(&content))
}

/// Plan 349 step 1 / Plan 388 W1: Generate a TLS-aware HTTP client helper.
/// The generated API client uses `reqwest::blocking` so TLS can be configured
/// via a `ClientBuilder` (ureq cannot configure certificates per-request).
/// Set AUTO_TLS_SKIP_VERIFY=1 to skip certificate verification (dev/test);
/// set AUTO_TLS_CA_CERT=/path/to/ca.pem to add a custom CA (PEM). The client is
/// built once (OnceLock) and reused; per-call cloning is cheap (Arc-backed).
/// Plan 349 步骤 7/8 (W6): AUTO_COOKIE_STORE=1 / AUTO_GZIP=1 / AUTO_BROTLI=1 enable
/// cookie persistence and response decompression, mirroring the VM-side
/// RequestBuilder.cookie_store/gzip/brotli flags.
fn generate_http_client_helper() -> String {
    r#"// Plan 349/388: TLS-aware reqwest blocking client helper.
// Set AUTO_TLS_SKIP_VERIFY=1 to skip certificate verification (dev/test).
// Set AUTO_TLS_CA_CERT=/path/to/ca.pem to add a custom CA (PEM).
// Plan 349 步骤 7/8 (W6): Set AUTO_COOKIE_STORE=1 / AUTO_GZIP=1 / AUTO_BROTLI=1 to
// enable cookie persistence and response decompression.
fn _tls_skip_verify() -> bool {
    std::env::var("AUTO_TLS_SKIP_VERIFY").as_deref() == Ok("1")
}

fn _http_client() -> reqwest::blocking::Client {
    use std::sync::OnceLock;
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        let mut builder = reqwest::blocking::Client::builder();
        if _tls_skip_verify() {
            builder = builder.danger_accept_invalid_certs(true);
        }
        if let Ok(ca_path) = std::env::var("AUTO_TLS_CA_CERT") {
            if let Ok(pem) = std::fs::read(&ca_path) {
                if let Ok(cert) = reqwest::Certificate::from_pem(&pem) {
                    builder = builder.add_root_certificate(cert);
                }
            }
        }
        // Plan 349 步骤 7/8 (W6): cookie store + compression, env-driven (default off).
        if std::env::var("AUTO_COOKIE_STORE").as_deref() == Ok("1") {
            builder = builder.cookie_store(true);
        }
        if std::env::var("AUTO_GZIP").as_deref() == Ok("1") {
            builder = builder.gzip(true);
        }
        if std::env::var("AUTO_BROTLI").as_deref() == Ok("1") {
            builder = builder.brotli(true);
        }
        // Fall back to a plain client only if the builder itself fails (e.g. a
        // malformed PEM): failures are then *stricter* (verification stays on,
        // custom CA absent → connection errors), never silently weaker.
        builder.build().unwrap_or_default()
    })
    .clone()
}

"#
    .to_string()
}

fn generate_endpoint_fn(endpoint: &ApiEndpoint, base_url: &str) -> String {
    generate_http_endpoint(endpoint, base_url, false)
}

fn generate_http_endpoint(endpoint: &ApiEndpoint, base_url: &str, waited: bool) -> String {
    let fn_name = &endpoint.fn_name;
    let method = endpoint.method().to_uppercase();
    let path = endpoint.path();
    let path = path.strip_prefix('/').unwrap_or(&path);

    // Separate path params from body params
    let full_path = format!("/{}", path); // keep for :param matching
    let path_params: Vec<_> = endpoint
        .params
        .iter()
        .filter(|p| full_path.contains(&format!(":{}", p.name)))
        .collect();
    let body_params: Vec<_> = endpoint
        .params
        .iter()
        .filter(|p| !full_path.contains(&format!(":{}", p.name)))
        .collect();

    // Build URL — if path has :param, use format!()
    let has_path_params = !path_params.is_empty();
    let url_expr = if has_path_params {
        let mut url_fmt = path.to_string();
        let mut format_args: Vec<String> = Vec::new();
        for p in &path_params {
            url_fmt = url_fmt.replace(&format!(":{}", p.name), "{}");
            format_args.push(p.name.clone());
        }
        format!(
            "&format!(\"{}/{}\", {})",
            base_url,
            url_fmt,
            format_args.join(", ")
        )
    } else {
        format!("\"{}/{}\"", base_url, path)
    };

    // Function parameters
    let params: Vec<String> = endpoint
        .params
        .iter()
        .map(|p| format!("{}: {}", p.name, auto_type_to_rust(&p.ty)))
        .collect();
    let param_list = params.join(", ");

    // Return type — typed per the api.at declaration (PLAN-021 T-09 根修)。
    // 此前除 bool 外一律 serde_json::Value,而调用点生成按 .at 声明类型
    // (int→i32/[]str→Vec<String>)消费 → 生成的 crate 从零构建必炸
    // (auto-term 253 错;曾长期被 skip-if-exists 的化石 main.rs 掩盖)。
    // JSON 线格式即声明类型的 serde 形(back api.rs 按同一声明序列化),
    // 直接反序列化为该类型。未知/自定义类型名回落 Value(Plan 388 的
    // Note 类消费面不受扰)。bool 特例保留:写结果作为 UI 控制流值。
    let return_type = &endpoint.return_type;
    let is_void = return_type == "void";
    let is_option = return_type.starts_with("?");

    if waited {
        let mut request = format!("_http_client().{}({url_expr})", method.to_lowercase());
        if method != "GET" && method != "DELETE" {
            let fields = body_params
                .iter()
                .map(|p| format!("{:?}: {}", p.name, p.name))
                .collect::<Vec<_>>()
                .join(", ");
            request.push_str(&format!(".json(&serde_json::json!({{{fields}}}))"));
        }
        let result = if is_void {
            "response.error_for_status().unwrap_or_else(|_| panic!(\"native HTTP request rejected\"));".to_string()
        } else {
            // Typed rejection bodies (for example RepoResult) are application
            // values. A missing transport response or malformed body is a failure.
            "response.json().unwrap_or_else(|_| panic!(\"invalid native HTTP response\"))".to_string()
        };
        let ty = auto_type_to_rust(return_type);
        return format!(
            "fn __auto_wait_{fn_name}({param_list}) -> {ty} {{\n    let response = {request}.send().unwrap_or_else(|_| panic!(\"native HTTP backend unavailable\"));\n    {result}\n}}\n"
        );
    }

    // Boolean write results are control-flow values for the UI (for example,
    // a score save acknowledgement). Keep them typed and wait for the HTTP
    // response so the Store can distinguish success from a retryable failure.
    // Other scalar/value writes retain the historical non-blocking placeholder
    // behavior because they may represent server-assigned IDs.
    let is_bool = return_type == "bool";
    let (rust_return_type, value_type) = if is_void {
        (String::new(), String::new())
    } else {
        let rt = auto_type_to_rust(return_type);
        (rt.clone(), rt)
    };

    // Generate function body based on HTTP method
    let ureq_method = method.to_lowercase();
    // DELETE never needs a return value in the UI — treat as void
    // Option-returning PUT/PATCH are also fire-and-forget (non-blocking) — treat as void
    let is_fire_and_forget = is_void || method == "DELETE" || (method != "GET" && is_option);
    let body = if method == "GET" {
        generate_get_fn_body(ureq_method, url_expr, is_fire_and_forget, &value_type)
    } else if method == "DELETE" {
        generate_delete_fn_body(url_expr)
    } else {
        // POST, PUT — send JSON body
        generate_write_fn_body(ureq_method, url_expr, &body_params, is_void, &value_type)
    };

    if is_fire_and_forget {
        format!("fn {}({}) {{\n{}}}\n", fn_name, param_list, body)
    } else {
        format!(
            "fn {}({}) -> {} {{\n{}}}\n",
            fn_name, param_list, rust_return_type, body
        )
    }
}

/// Generate body for GET requests (reqwest::blocking, Plan 388 W1)
fn generate_get_fn_body(
    method: String,
    url_expr: String,
    is_void: bool,
    return_type: &str,
) -> String {
    if is_void {
        format!(
            "    let _ = _http_client().{}({}).send();\n",
            method, url_expr
        )
    } else if return_type.starts_with("Vec<") {
        format!(
            "    _http_client().{}({})\n        .send().ok()\n        .and_then(|r| r.json::<{}>().ok())\n        .unwrap_or_default()\n",
            method, url_expr, return_type
        )
    } else if return_type.starts_with("Option<") {
        // PLAN-021 T-09:声明类型直反序列化(serde 原生支持 Option<T>),
        // `.ok().flatten()` 归一外层 Result——此前硬编码 Value 使返回面
        // 与声明(Option<T>)错位。
        format!(
            "    _http_client().{}({})\n        .send().ok()\n        .and_then(|r| r.json::<{}>().ok())\n        .flatten()\n",
            method, url_expr, return_type
        )
    } else {
        format!(
            "    _http_client().{}({})\n        .send().ok()\n        .and_then(|r| r.json::<{}>().ok())\n        .unwrap_or_default()\n",
            method, url_expr, return_type
        )
    }
}

/// Generate body for DELETE requests (non-blocking via background thread)
fn generate_delete_fn_body(url_expr: String) -> String {
    let url_owned = if url_expr.starts_with('&') || url_expr.starts_with("format!") {
        format!(
            "    let url = {}.to_string();\n",
            url_expr.trim_start_matches('&')
        )
    } else {
        format!("    let url = {}.to_string();\n", url_expr)
    };
    format!(
        "{}    std::thread::spawn(move || {{ let _ = _http_client().delete(&url).send(); }});\n",
        url_owned
    )
}

/// Generate body for POST/PUT requests (with JSON body)
///
/// For void return types (e.g., update_note): non-blocking via background thread.
/// For value return types (e.g., create_note): returns a local JSON placeholder and
/// spawns a background thread for the actual HTTP call. The returned placeholder
/// contains the params so the UI can display immediately.
fn generate_write_fn_body(
    method: String,
    url_expr: String,
    body_params: &[&auto_api_contract::types::ApiParam],
    is_void: bool,
    return_type: &str,
) -> String {
    let json_fields: Vec<String> = body_params
        .iter()
        .map(|p| format!("\"{}\": {}", p.name, p.name))
        .collect();
    let json_body = format!("serde_json::json!({{{}}})", json_fields.join(", "));

    if is_void {
        // Non-blocking: spawn background thread for fire-and-forget
        let url_owned = if url_expr.starts_with('&') || url_expr.starts_with("format!") {
            format!(
                "    let url = {}.to_string();\n",
                url_expr.trim_start_matches('&')
            )
        } else {
            format!("    let url = {}.to_string();\n", url_expr)
        };
        format!(
            "{}    let body = {};\n    std::thread::spawn(move || {{ let _ = _http_client().{}(&url).json(&body).send(); }});\n",
            url_owned, json_body, method
        )
    } else if return_type.starts_with("Vec<") {
        // Vec return — keep blocking (rare for POST/PUT)
        format!(
            "    _http_client().{}({})\n        .json(&{})\n        .send().ok()\n        .and_then(|r| r.json::<{}>().ok())\n        .unwrap_or_default()\n",
            method, url_expr, json_body, return_type
        )
    } else if return_type.starts_with("Option<") {
        // Option return (e.g., update_note) — non-blocking: fire-and-forget in background thread
        let url_owned = if url_expr.starts_with('&') || url_expr.starts_with("format!") {
            format!(
                "    let url = {}.to_string();\n",
                url_expr.trim_start_matches('&')
            )
        } else {
            format!("    let url = {}.to_string();\n", url_expr)
        };
        format!(
            "{}    let body = {};\n    std::thread::spawn(move || {{ let _ = _http_client().{}(&url).json(&body).send(); }});\n",
            url_owned, json_body, method
        )
    } else if return_type == "bool" {
        // Boolean POST/PUT results drive UI state (save success/failure), so
        // parse the actual server response instead of returning a placeholder.
        format!(
            "    _http_client().{}({})\n        .json(&{})\n        .send().ok()\n        .and_then(|r| r.json::<bool>().ok())\n        .unwrap_or_default()\n",
            method, url_expr, json_body
        )
    } else if matches!(
        return_type.trim(),
        "int" | "i32" | "i64" | "str" | "String" | "float" | "f32" | "double" | "f64"
    ) {
        // PLAN-021 T-09:声明标量返回(int/str 等)→ 阻塞反序列化为该
        // 类型——.at 调用方按声明消费返回值(term_pump_input 的泵送计数
        // 等),占位 Value 会破坏类型契约。语义 = 与 GET 同款同步读。
        format!(
            "    _http_client().{}({})\n        .json(&{})\n        .send().ok()\n        .and_then(|r| r.json::<{}>().ok())\n        .unwrap_or_default()\n",
            method, url_expr, json_body, return_type
        )
    } else {
        // Preserve the legacy non-waited call behavior, with its declared
        // Rust return type. Explicit waits use the separate completed call.
        let local_fields: Vec<String> = body_params
            .iter()
            .map(|p| format!("\"{}\": {}", p.name, p.name))
            .collect();
        let local_json = format!("serde_json::json!({{{}}})", local_fields.join(", "));
        let url_owned = if url_expr.starts_with('&') || url_expr.starts_with("format!") {
            format!(
                "    let url = {}.to_string();\n",
                url_expr.trim_start_matches('&')
            )
        } else {
            format!("    let url = {}.to_string();\n", url_expr)
        };
        format!(
            "{}    let body = {};\n    let local_result = {local_json};\n    std::thread::spawn(move || {{ let _ = _http_client().{}(&url).json(&body).send(); }});\n    serde_json::from_value::<{return_type}>(local_result).unwrap_or_default()\n",
            url_owned, json_body, method
        )
    }
}

/// Convert Auto type string to Rust type for API function signatures
fn auto_type_to_rust(ty: &str) -> String {
    match ty {
        "int" => "i32".to_string(),
        "i64" => "i64".to_string(),
        "str" => "String".to_string(),
        "any" => "serde_json::Value".to_string(),
        "bool" => "bool".to_string(),
        "void" => "()".to_string(),
        s if s.starts_with("[]") => {
            let inner = &s[2..];
            format!("Vec<{}>", auto_type_to_rust(inner))
        }
        s if s.starts_with("List<") && s.ends_with('>') => {
            let inner = &s[5..s.len() - 1];
            format!("Vec<{}>", auto_type_to_rust(inner))
        }
        s if s.starts_with("?") => {
            let inner = &s[1..];
            format!("Option<{}>", auto_type_to_rust(inner))
        }
        s => s.to_string(),
    }
}

/// Build the RHS expression that stores a merged-client parameter into a JSON
/// object field. `[]str`/array params (`Vec<String>`) become a JSON array so
/// the field keeps its array shape (e.g. Note.tags); scalars use Value::from.
fn merged_param_to_value(ty: &str, param_name: &str) -> String {
    if ty.starts_with("[]") {
        format!(
            "serde_json::Value::Array({}.iter().map(|s| serde_json::Value::from(s.clone())).collect())",
            param_name
        )
    } else {
        format!("serde_json::Value::from({}.clone())", param_name)
    }
}

/// Generate heuristic stub functions when API module can't be parsed.
fn generate_api_stubs(api_imports: &[String]) -> String {
    let mut code = String::new();
    code.push_str("// API function stubs (no api.at found — using heuristic placeholders)\n");
    for fn_name in api_imports {
        let lower = fn_name.to_lowercase();
        if lower.starts_with("list_") || lower.starts_with("list") {
            code.push_str(&format!(
                "fn {}() -> Vec<serde_json::Value> {{ vec![] }}\n\n",
                fn_name
            ));
        } else if lower.starts_with("create_") {
            code.push_str(&format!(
                "fn {}(_title: String, _body: String) -> serde_json::Value {{ serde_json::json!({{\"id\": 0, \"title\": _title, \"body\": _body, \"time\": \"now\"}}) }}\n\n",
                fn_name
            ));
        } else if lower.starts_with("update_") {
            code.push_str(&format!(
                "fn {}(_id: i32, _title: String, _body: String) {{ }}\n\n",
                fn_name
            ));
        } else if lower.starts_with("delete_") {
            code.push_str(&format!("fn {}(_id: i32) {{ }}\n\n", fn_name));
        } else if lower.starts_with("get_") {
            code.push_str(&format!(
                "fn {}(_id: i32) -> Option<serde_json::Value> {{ None }}\n\n",
                fn_name
            ));
        } else {
            code.push_str(&format!("fn {}() {{ }}\n\n", fn_name));
        }
    }
    code
}

/// Plan 347: Generate JSON initial data for the merged-mode global store.
/// Returns a string like `[json!({"id":0,"title":"Welcome",...}), ...]`
/// (without the outer `vec![]` wrapper).
fn generate_json_initial_data(module: &auto_api_contract::ApiModule) -> String {
    let primary_type = auto_api_gen::api_gen::primary_type_name_pub(module);
    let primary_type = match primary_type {
        Some(t) => t,
        None => return "[]".to_string(),
    };
    let api_type = match module.types.iter().find(|t| t.name == primary_type) {
        Some(t) => t,
        None => return "[]".to_string(),
    };

    let mut items = vec![];
    for i in 0..3i64 {
        let fields: Vec<String> = api_type
            .fields
            .iter()
            .map(|f| {
                let val = match f.ty.as_str() {
                    "int" | "i64" => format!("{}", i),
                    "bool" => match f.name.as_str() {
                        // pinned: first note pinned so the "Pinned" tab isn't empty.
                        "pinned" => if i == 0 { "true" } else { "false" }.to_string(),
                        _ => "false".to_string(),
                    },
                    s if s.starts_with("[]") => {
                        // Array field (e.g. tags) — emit a non-empty JSON array so
                        // tag filters and renders have data to show.
                        let sample = match f.name.as_str() {
                            "tags" => match i {
                                0 => "intro",
                                1 => "home",
                                _ => "work",
                            },
                            _ => "item",
                        };
                        format!("[\"{}\"]", sample)
                    }
                    _ => {
                        let sample = match f.name.as_str() {
                            "title" | "name" => match i {
                                0 => "Welcome",
                                1 => "Shopping List",
                                _ => "Meeting Notes",
                            },
                            "body" | "description" | "content" => match i {
                                0 => "This is your notes app. Click on any note to view it.",
                                1 => "Milk, Eggs, Bread, Cheese",
                                _ => "Q3 roadmap discussion with the team",
                            },
                            "time" | "date" | "created_at" => match i {
                                0 => "Just now",
                                1 => "2 hours ago",
                                _ => "Yesterday",
                            },
                            // folder: spread the 3 seed notes across the categories
                            // ("" / "personal" / "work") so each folder tab shows at
                            // least one note. Without this all notes get a generic
                            // value and folder-filtered lists render empty.
                            "folder" | "category" => match i {
                                0 => "",
                                1 => "personal",
                                _ => "work",
                            },
                            _ => "Sample",
                        };
                        format!("\"{}\"", sample)
                    }
                };
                format!("\"{}\": {}", f.name, val)
            })
            .collect();
        items.push(format!("serde_json::json!({{{}}})", fields.join(", ")));
    }
    format!("[{}]", items.join(", "))
}

/// Plan 347: Generate in-process API functions for Rust+Rust merged mode.
/// Instead of HTTP calls, functions operate on a global `static DATA: Mutex<Vec<Value>>`.
/// Function signatures match the HTTP version so widget call sites don't change.
///
/// PLAN-013 T2: 当 src/back/db.at 存在、可转译、且 endpoint 全部落在
/// 「db 同名实现 + 标量/[]str 参数返回面」时,把 db 转译件以 `mod db`
/// 嵌入,endpoint fn 直接委托 `db::<fn>(…)`——merged 模式从此运行
/// .at 真实现而非 JSON CRUD 脚手架(未覆盖的 endpoint 仍走原脚手架)。
///
/// PLAN-648 T-03 契约裁定:API_DATA JSON CRUD 原型 = **明示保留**的
/// demo 脚手架兜底,非缺陷待清——优先级恒为 ①db.at 吸收(真实现)
/// ②/api/viewer/* 媒体面(宿主共享控制面)③CRUD 脚手架(仅覆盖前
/// 两臂都不覆盖的端点)。在库消费方 = 无 db.at 的演示应用
/// (examples/ui/020-music-player、031-image-viewer);带 db.at 的
/// 应用(auto-term、013/015 等)全部走吸收臂。行为锁定测试:
/// merged_api_client_db_absorption_wins_over_crud /
/// merged_api_client_crud_fallback_for_uncovered_endpoints。
fn generate_merged_api_client(
    module: &auto_api_contract::ApiModule,
    project_dir: &Path,
    api_type_structs: &str,
) -> String {
    let mut code = String::new();
    code.push_str("// API functions (auto-generated, in-process merged mode — no HTTP)\n\n");

    // PLAN-060 T-04：types + companions + db 全量内嵌（结构型 db 应用的真实现）；
    // 不可吸收时回退既有单 db 吸收/CRUD 脚手架。
    let absorb = merged_absorb(project_dir, module);
    if let Some(a) = &absorb {
        code.push_str("// PLAN-060 T-04: merged back modules (types/companions/db)\n");
        code.push_str(api_type_structs);
        code.push_str("\n");
        // back 侧类型面（i64 宽）——db 模块 `crate::types::*` 引用解析处。
        code.push_str("pub mod types {\n#![allow(unused)]\n");
        code.push_str(&api_type_structs.replace(": i32", ": i64"));
        code.push_str("\n}\n\n");
        code.push_str(&merged_shim_fns(module));
        for (name, src) in &a.modules {
            if name == "db" {
                continue;
            }
            code.push_str(&format!(
                "pub mod {} {{\n#![allow(unused)]\n{}\nuse super::*;\n}}\n\n",
                name, src
            ));
        }
        if let Some((_, db_src)) = a.modules.iter().find(|(n, _)| n == "db") {
            code.push_str("pub mod db {\n#![allow(unused)]\n");
            code.push_str(db_src);
            code.push_str("\nuse super::*;\n}\n\n");
        }
    } else {
        code.push_str(api_type_structs);
    }

    let db_impl = if absorb.is_none() {
        merged_db_impl(project_dir, module)
    } else {
        None
    };
    if let Some(db) = &db_impl {
        code.push_str(
            "\n// PLAN-013 T2: db.at 吸收(转译嵌入)——merged 模式的后端真实现;勿手改\npub mod db {\n#![allow(unused)]\n",
        );
        code.push_str(&db.code);
        code.push_str("\n}\n\n");
    }

    // PLAN-681 T-02（route A 前半）：伴生模块 + 端点体内嵌（db 吸收同款）。
    // api_impl 内 `crate::fsys` 路径在 front 上下文解析到下方兄弟内嵌
    // 模块（同为 main.rs 顶层 item）。
    // PLAN-842 T-15：转译失败停用时在生成物留 ⚠ 标记后照常落兜底
    // （非静默；见 MergedRouteAOutcome）。
    let route_a = merged_route_a_impl(project_dir, module);
    let mut route_a_active: Option<&MergedRouteAImpl> = None;
    let mut route_a_signatures = Vec::new();
    if let MergedRouteAOutcome::Active(ra) = &route_a {
        route_a_active = Some(ra);
        route_a_signatures = parse_db_fn_sigs(&ra.api_impl);
        code.push_str(
            "\n// PLAN-681 route A: companion + endpoint-body modules (in-process merged)\n",
        );
        // In a database-free build, the authoritative backend records live
        // in api_impl. Companions importing "use api: Record" still refer to
        // crate::types. Re-export exactly those records with their native
        // field widths, keeping their identity across companion boundaries.
        if !module.types.is_empty()
            && ra.companions.iter().any(|(_, rs)| rs.contains("use crate::types::"))
            && !ra.companions.iter().any(|(name, _)| name == "types")
        {
            let names = module.types.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ");
            code.push_str(&format!("pub mod types {{ pub use crate::api_impl::{{{names}}}; }}\n"));
        }
        for (name, src) in &ra.companions {
            code.push_str(&format!(
                "pub mod {} {{\n#![allow(unused)]\nuse super::*;\ntype Response = auto_host_runtime::a2r_std::http::Response;\ntype dynamic = serde_json::Value;\n#[inline]\nfn __ra_str(v: &serde_json::Value) -> &str {{ v.as_str().unwrap_or(\"\") }}\n{}\n}}\n\n",
                name, src
            ));
        }
        code.push_str("pub mod api_impl {\n#![allow(unused)]\nuse super::*;\ntype Response = auto_host_runtime::a2r_std::http::Response;\ntype dynamic = serde_json::Value;\n#[inline]\nfn __ra_str(v: &serde_json::Value) -> &str { v.as_str().unwrap_or(\"\") }\n#[allow(non_snake_case)]\nmod Term {\n    pub use auto_ui_runtime::native_term::*;\n}\n");
        code.push_str(&ra.api_impl);
        code.push_str("\n}\n\n");
        if absorb.is_none() {
            code.push_str(&merged_shim_fns_for_mod(module, "api_impl"));
        }
    } else if let MergedRouteAOutcome::TranspileFailed(reason) = &route_a {
        code.push_str(&format!(
            "// ⚠ route A inactive: {reason}; endpoints fall back to contract CRUD stubs\n"
        ));
    }

    // Generate JSON initial data (not strong-typed structs).
    let initial_items = generate_json_initial_data(module);
    code.push_str("use std::sync::{LazyLock, Mutex};\n");
    code.push_str("use serde_json::Value;\n\n");
    code.push_str(&format!(
        "static API_DATA: LazyLock<Mutex<Vec<Value>>> = LazyLock::new(|| {{\n    Mutex::new(vec!{})\n}});\n",
        initial_items
    ));
    code.push_str(
        "static API_NEXT_ID: LazyLock<Mutex<i64>> = LazyLock::new(|| Mutex::new(100));\n\n",
    );

    for endpoint in &module.endpoints {
        let fn_name = &endpoint.fn_name;
        let completed_call = format!("use self::{fn_name} as __auto_wait_{fn_name};\n");
        let method = endpoint.method().to_uppercase();
        let params: Vec<&str> = endpoint.params.iter().map(|p| p.name.as_str()).collect();
        let path_params: Vec<_> = endpoint
            .params
            .iter()
            .filter(|p| endpoint.path().contains(&format!(":{}", p.name)))
            .collect();
        let body_params: Vec<_> = endpoint
            .params
            .iter()
            .filter(|p| !endpoint.path().contains(&format!(":{}", p.name)))
            .collect();

        // PLAN-060 T-04：全量内嵌臂——按 db 签名委派（结构/标量返回通吃）。
        if let Some(a) = &absorb {
            if let Some(emit) = merged_db_delegate_typed(a, module, endpoint) {
                code.push_str(&emit);
                code.push_str(&completed_call);
                continue;
            }
        }
        // PLAN-013 T2: db 吸收臂——同名 db 实现存在且标量面覆盖 → 委托。
        if let Some(emit) = db_impl
            .as_ref()
            .and_then(|db| merged_db_delegate(db, endpoint))
        {
            code.push_str(&emit);
            code.push_str(&completed_call);
            continue;
        }

        // PLAN-681 T-02（route A）：真契约桩——参数/返回取 ApiEndpoint 标量
        // 面（str→String 以 &x 委派、int→i64），体委派内嵌 api_impl（端点
        // 体转译=fsys 委派链单源）。非标量参数/返回的端点落后续臂。
        if route_a_active.is_some()
            && endpoint
                .params
                .iter()
                .all(|p| merged_scalar_rust_ty(&p.ty).is_some())
            && merged_scalar_rust_ty(endpoint.return_type.trim()).is_some()
        {
            let sig = endpoint
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name, merged_scalar_rust_ty(&p.ty).unwrap()))
                .collect::<Vec<_>>()
                .join(", ");
            let ret = merged_scalar_rust_ty(endpoint.return_type.trim()).unwrap();
            let call = endpoint
                .params
                .iter()
                .map(|p| {
                    if p.ty.trim() == "str" {
                        format!("&{}", p.name)
                    } else {
                        p.name.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            code.push_str(&format!(
                "fn {}({}) -> {} {{\n    api_impl::{}({})\n}}\n\n",
                fn_name, sig, ret, fn_name, call
            ));
            let completed_name = format!("__auto_wait_{fn_name}");
            let mut emitted_wait = false;
            if let Some(producer) = route_a_signatures.iter().find(|sig| sig.name == *fn_name) {
                if let Some(wait) = merged_delegate_with_signature(
                    module,
                    endpoint,
                    "api_impl",
                    producer,
                    &completed_name,
                ) {
                    code.push_str(&wait);
                    emitted_wait = true;
                }
            }
            if !emitted_wait {
                code.push_str(&completed_call);
            }
            continue;
        }

        // PLAN-285: Route A delegation for non-scalar signatures (`pub type` structs and `Vec<T>`/`List<T>`).
        if route_a_active.is_some() {
            let completed_name = format!("__auto_wait_{fn_name}");
            if let Some(producer) = route_a_signatures.iter().find(|sig| sig.name == *fn_name) {
                if let (Some(fn_code), Some(wait_code)) = (
                    merged_delegate_with_signature(module, endpoint, "api_impl", producer, fn_name),
                    merged_delegate_with_signature(module, endpoint, "api_impl", producer, &completed_name),
                ) {
                    code.push_str(&fn_code);
                    code.push_str(&wait_code);
                    continue;
                }
            }
        }

        // PLAN-039 T-13（批次 E，E-D5-A）：声明对齐臂——返回型是本批
        // back `pub type`（或其 Vec）时，签名/返回按 back 声明直译
        // （path+body 参数全量、str→String——通用 CRUD 桩此前 path 参数
        // 恒 i32 且 POST/PUT 丢 path 参数，kanban 六端点全面错位=E0061
        // ×5 + Option 索引 ×7 的根因，P666-D1 关联归因）。体 = 空态
        // Default（编译轨生成门形态；此类 app 运行轨在役 = VM 解释，
        // 空态与 kanban empty 判据兼容）。
        {
            let known_types: std::collections::HashSet<&str> =
                module.types.iter().map(|t| t.name.as_str()).collect();
            let ret = endpoint.return_type.trim();
            let base = ret.trim_start_matches("[]").trim_end_matches(']');
            if !ret.is_empty() && ret != "void" && known_types.contains(base) {
                let sig = endpoint
                    .params
                    .iter()
                    .map(|p| format!("{}: {}", p.name, auto_type_to_rust(&p.ty)))
                    .collect::<Vec<_>>()
                    .join(", ");
                let rt = auto_type_to_rust(ret);
                let default_expr = if rt.starts_with("Vec<") {
                    "Vec::new()".to_string()
                } else {
                    format!("{}::default()", rt)
                };
                // 空参端点（list_boards）不发 discard——`(,)` 是语法错。
                let discard = if endpoint.params.is_empty() {
                    String::new()
                } else {
                    format!(
                        "    let _ = ({});\n",
                        endpoint
                            .params
                            .iter()
                            .map(|p| p.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                code.push_str(&format!(
                    "fn {}({}) -> {} {{\n{}    {}\n}}\n\n",
                    fn_name, sig, rt, discard, default_expr
                ));
                continue;
            }
        }

        // Plan 547: the image viewer's merged Rust arm shares the host-owned
        // media control plane with VM instead of manufacturing JSON CRUD
        // records. Keep the generated signatures strongly typed so the Rust
        // UI can use session ids, URI strings, and name vectors directly.
        if endpoint.path().starts_with("/api/viewer/") {
            let sig = body_params
                .iter()
                .map(|p| format!("{}: {}", p.name, auto_type_to_rust(&p.ty)))
                .collect::<Vec<_>>()
                .join(", ");
            let body = match fn_name.as_str() {
                "open_file" | "open_directory" | "open_path" => format!(
                    "fn {}({}) -> String {{ auto_media_core::image_pipeline::open_media_session(path) }}\n\n",
                    fn_name, sig
                ),
                "snapshot" => format!(
                    "fn {}({}) -> String {{ auto_media_core::image_pipeline::media_session_snapshot(&session) }}\n\n",
                    fn_name, sig
                ),
                "current_uri" => format!(
                    "fn {}({}) -> String {{ auto_media_core::image_pipeline::media_session_uri(&session) }}\n\n",
                    fn_name, sig
                ),
                "names" => format!(
                    "fn {}({}) -> Vec<String> {{ auto_media_core::image_pipeline::media_session_names(&session) }}\n\n",
                    fn_name, sig
                ),
                "navigate" => format!(
                    "fn {}({}) -> String {{ auto_media_core::image_pipeline::navigate_media_session(&session, delta) }}\n\n",
                    fn_name, sig
                ),
                "request_view" => format!(
                    "fn {}({}) -> String {{ auto_media_core::image_pipeline::request_media_view(&session, index, viewport_width, viewport_height, quality) }}\n\n",
                    fn_name, sig
                ),
                "close_session" => format!(
                    "fn {}({}) -> bool {{ auto_media_core::image_pipeline::close_media_session(&session) }}\n\n",
                    fn_name, sig
                ),
                "image_stats" => format!(
                    "fn {}({}) -> String {{ auto_media_core::image_pipeline::media_session_stats(&session) }}\n\n",
                    fn_name, sig
                ),
                _ => String::new(),
            };
            if !body.is_empty() {
                code.push_str(&body);
                code.push_str(&completed_call);
                continue;
            }
        }

        match method.as_str() {
            "GET" => {
                // PLAN-710 D-7（T-00 普查回补）：GET 桩按契约签名收口——
                // 此前的 by-id 模板（`fn f(id: i32) -> Option<Value>`）与
                // query 参数契约（`env_str(name str) str` 族）错位，调用点
                // E0061/E0308 + Option Display E0599（auto-edit 018 普查中
                // 被「占位符类型推断塌方」误并档的独立残面——普查报告
                // docs/reports/p710-census.md D-7）。修形：参数/返回取
                // 契约声明（auto_type_to_rust），体沿用 POST 同款请求记录
                // 架构 + 返回缺省（str→""/bool→false/int→0/其它→Null）。
                // 运行期真值由 merged back 服务端供（L2 下游件边界）。
                let sig = endpoint
                    .params
                    .iter()
                    .map(|p| format!("{}: {}", p.name, auto_type_to_rust(&p.ty)))
                    .collect::<Vec<_>>()
                    .join(", ");
                let ret_ty = {
                    let r = endpoint.return_type.trim();
                    if r.is_empty() || r == "void" {
                        "()".to_string()
                    } else {
                        auto_type_to_rust(r)
                    }
                };
                // PLAN-710 D-7 + PLAN-842 T-15：缺省表达式按契约返回型收口
                // ——列表面（[]str→Vec<String> 等）此前落 `_` 分支发
                // `Value::Null`，与签名类型失配、生成物不可编译；补
                // Vec<…>→Vec::new()（与声明类型臂空态语义同向）。
                // PLAN-052 F4：`T?`→`Option<T>` 契约（auto_type_to_rust 已
                // 产 Option<…>）此前同落 `_` 臂发 Null → E0308 expected
                // Option found Value；补 Option 臂 → None。
                let default_expr = match ret_ty.as_str() {
                    "String" => "String::new()".to_string(),
                    "bool" => "false".to_string(),
                    "i32" | "i64" | "u32" | "u64" | "f32" | "f64" => "0".to_string(),
                    "()" => String::new(),
                    _ if ret_ty.starts_with("Option<") => "None".to_string(),
                    _ if ret_ty.starts_with("Vec<") => "Vec::new()".to_string(),
                    _ => "serde_json::Value::Null".to_string(),
                };
                let discard = if endpoint.params.is_empty() {
                    String::new()
                } else {
                    format!(
                        "    let _ = ({});\n",
                        endpoint
                            .params
                            .iter()
                            .map(|p| p.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                code.push_str(&format!(
                    "fn {}({}) -> {} {{\n{}    {{\n        let mut data = API_DATA.lock().unwrap();\n        let id = {{ let mut next = API_NEXT_ID.lock().unwrap(); *next += 1; *next }};\n        data.push(serde_json::json!({{\"id\": id}}));\n    }}\n    {}\n}}\n\n",
                    fn_name, sig, ret_ty, discard, default_expr
                ));
            }
            "POST" => {
                // PLAN-710 D-7 回补延伸：POST 返回型按契约收口——bool 返回
                // （sync_copy/sync_delete 族）此前恒发 Value（→ 调用点
                // `ok = sync_copy(...)` E0308 expected bool found Value）；
                // bool 契约发 bool 桩（记录请求 + false 缺省），str/其它
                // 维持 Value 形（envelope JSON 契约——regex_replace 先例，
                // json.to_value 包裹消费）。
                let post_ret = {
                    let r = endpoint.return_type.trim();
                    if r == "bool" {
                        "bool".to_string()
                    } else if r == "str" || r == "string" {
                        "String".to_string()
                    } else {
                        "Value".to_string()
                    }
                };
                let body_fields: Vec<String> = body_params
                    .iter()
                    .map(|p| format!("\"{}\": {}", p.name, merged_param_to_value(&p.ty, &p.name)))
                    .collect();
                // PLAN-052：POST 桩签名取**契约全参**（path/body 皆列）——
                // 此前只取 body_params，中段/尾部 path 参数（blog
                // follow(username) `/profiles/:username/follow`）签名丢参
                // → 调用点 E0061。
                let full_params: Vec<(String, String)> = endpoint
                    .params
                    .iter()
                    .map(|p| (p.name.clone(), auto_type_to_rust(&p.ty)))
                    .collect();
                let full_sig = full_params
                    .iter()
                    .map(|(n, t)| format!("{}: {}", n, t))
                    .collect::<Vec<_>>()
                    .join(", ");
                let full_discard = if full_params.is_empty() {
                    String::new()
                } else {
                    format!(
                        "    let _ = ({});\n",
                        full_params
                            .iter()
                            .map(|(n, _)| n.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                if post_ret == "bool" {
                    let discard = &full_discard;
                    code.push_str(&format!(
                        "fn {}({}) -> bool {{\n{}    {{\n        let mut data = API_DATA.lock().unwrap();\n        let id = {{ let mut next = API_NEXT_ID.lock().unwrap(); *next += 1; *next }};\n        data.push(serde_json::json!({{\"id\": id}}));\n    }}\n    false\n}}\n\n",
                        fn_name, full_sig, discard
                    ));
                } else if post_ret == "String" {
                    // PLAN-710 D-7：str 契约 POST 桩发 String（记录项序列化
                    // 回传——`json.to_value(regex_replace(...))` 消费链按
                    // 契约 parse；Value 直返型此前错位 = &Value/&str
                    // E0308——regex_replace 株）。
                    code.push_str(&format!(
                        "fn {}({}) -> String {{\n    let mut data = API_DATA.lock().unwrap();\n    let id = {{ let mut next = API_NEXT_ID.lock().unwrap(); *next += 1; *next }};\n    let item = serde_json::json!({{\"id\": id, {}}});\n    data.push(item.clone());\n    serde_json::to_string(&item).unwrap_or_default()\n}}\n\n",
                        fn_name, full_sig, body_fields.join(", ")
                    ));
                } else {
                    code.push_str(&format!(
                        "fn {}({}) -> Value {{\n    let mut data = API_DATA.lock().unwrap();\n    let id = {{ let mut next = API_NEXT_ID.lock().unwrap(); *next += 1; *next }};\n    let item = serde_json::json!({{\"id\": id, {}}});\n    data.push(item.clone());\n    item\n}}\n\n",
                        fn_name, full_sig, body_fields.join(", ")
                    ));
                }
            }
            "PUT" => {
                // PUT is fire-and-forget in the UI (callers don't use the
                // return value), so return () — matching split mode's
                // fire-and-forget PUT. Param types come from the declared type
                // (e.g. []str → Vec<String>), and array params are stored as
                // JSON arrays rather than a single Value::from(String).
                let id_param = path_params.first().map(|p| p.name.as_str()).unwrap_or("id");
                let body_fields: Vec<String> = body_params
                    .iter()
                    .map(|p| {
                        let rhs = merged_param_to_value(&p.ty, &p.name);
                        format!("item[\"{}\"] = {}", p.name, rhs)
                    })
                    .collect();
                code.push_str(&format!(
                    "fn {}({}: i32, {}) {{\n    let mut data = API_DATA.lock().unwrap();\n    if let Some(item) = data.iter_mut().find(|n| n[\"id\"].as_i64() == Some({} as i64)) {{\n        {};\n    }}\n}}\n\n",
                    fn_name, id_param,
                    body_params.iter().map(|p| format!("{}: {}", p.name, auto_type_to_rust(&p.ty))).collect::<Vec<_>>().join(", "),
                    id_param,
                    body_fields.join("; ")
                ));
            }
            "PATCH" => {
                // PATCH: partial update — same structure as PUT (id + body fields).
                let id_param = path_params.first().map(|p| p.name.as_str()).unwrap_or("id");
                let body_fields: Vec<String> = body_params
                    .iter()
                    .map(|p| {
                        let rhs = merged_param_to_value(&p.ty, &p.name);
                        format!("item[\"{}\"] = {}", p.name, rhs)
                    })
                    .collect();
                let all_params: Vec<String> = path_params
                    .iter()
                    .map(|p| format!("{}: i32", p.name))
                    .chain(
                        body_params
                            .iter()
                            .map(|p| format!("{}: {}", p.name, auto_type_to_rust(&p.ty))),
                    )
                    .collect();
                let path_filter: Vec<String> = path_params
                    .iter()
                    .map(|p| format!("n[\"{}\"].as_i64() == Some({} as i64)", p.name, p.name))
                    .collect();
                code.push_str(&format!(
                    "fn {}({}) {{\n    let mut data = API_DATA.lock().unwrap();\n    if let Some(item) = data.iter_mut().find(|n| {}) {{\n        {};\n    }}\n}}\n\n",
                    fn_name,
                    all_params.join(", "),
                    path_filter.join(" && "),
                    body_fields.join("; ")
                ));
            }
            "DELETE" => {
                if path_params.is_empty() {
                    // No path param (e.g. DELETE /api/todos/completed) — operate on all
                    // matching items. Use body params as filter criteria if present.
                    if body_params.is_empty() {
                        // Clear all (unlikely but safe).
                        code.push_str(&format!(
                            "fn {}() {{\n    let mut data = API_DATA.lock().unwrap();\n    data.clear();\n}}\n\n",
                            fn_name
                        ));
                    } else {
                        // Retain items NOT matching the body filter (e.g. done != true).
                        let retain_cond: Vec<String> = body_params
                            .iter()
                            .map(|p| {
                                format!(
                                    "n[\"{}\"] != {}",
                                    p.name,
                                    merged_param_to_value(&p.ty, &p.name)
                                )
                            })
                            .collect();
                        let params_sig: Vec<String> = body_params
                            .iter()
                            .map(|p| format!("{}: {}", p.name, auto_type_to_rust(&p.ty)))
                            .collect();
                        code.push_str(&format!(
                            "fn {}({}) {{\n    let mut data = API_DATA.lock().unwrap();\n    data.retain(|n| {});\n}}\n\n",
                            fn_name,
                            params_sig.join(", "),
                            retain_cond.join(" && ")
                        ));
                    }
                } else {
                    // PLAN-039 T-13（E-D5-A）：签名按声明全参（path 参数
                    // 全量、型按声明 str→String——`delete_card(id str,
                    // cid str)` 此前 `(id: i32)` 丢 cid=E0061 株）；
                    // 体维持 fire-and-forget 内存删（编译轨生成门形态），
                    // id 过滤按首个 path 参数声明型选串/数比较。
                    let all_sig: Vec<String> = endpoint
                        .params
                        .iter()
                        .map(|p| format!("{}: {}", p.name, auto_type_to_rust(&p.ty)))
                        .collect();
                    let first_path = path_params.first();
                    let id_param = first_path.map(|p| p.name.as_str()).unwrap_or("id");
                    let id_is_str = first_path.map(|p| p.ty.trim() == "str").unwrap_or(false);
                    let retain = if id_is_str {
                        format!("n[\"id\"].as_str() != Some({}.as_str())", id_param)
                    } else {
                        format!("n[\"id\"].as_i64() != Some({} as i64)", id_param)
                    };
                    let extra_discard = path_params
                        .iter()
                        .skip(1)
                        .map(|p| p.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    let discard = if extra_discard.is_empty() {
                        String::new()
                    } else {
                        format!("    let _ = ({});\n", extra_discard)
                    };
                    // PLAN-052 F4 延伸：DELETE 桩按契约返回型收口——声明
                    // bool（notes delete_note 株）返回"确有删除"，而非恒
                    // ()（E0308 expected bool found ()）。
                    let delete_ret = endpoint.return_type.trim();
                    if delete_ret == "bool" {
                        code.push_str(&format!(
                            "fn {}({}) -> bool {{\n{}    let mut data = API_DATA.lock().unwrap();\n    let __before = data.len();\n    data.retain(|n| {});\n    __before != data.len()\n}}\n\n",
                            fn_name,
                            all_sig.join(", "),
                            discard,
                            retain
                        ));
                    } else {
                        code.push_str(&format!(
                            "fn {}({}) {{\n{}    let mut data = API_DATA.lock().unwrap();\n    data.retain(|n| {});\n}}\n\n",
                            fn_name,
                            all_sig.join(", "),
                            discard,
                            retain
                        ));
                    }
                }
            }
            _ => {
                code.push_str(&format!("fn {}() {{}}\n\n", fn_name));
            }
        }
    }

    adapt_merged_string_index(&code)
}

#[path = "merged_string_index.rs"]
mod merged_string_index;

fn adapt_merged_string_index(code: &str) -> String {
    const CALL: &str = "auto_host_runtime::a2r_std::str_find_from(";
    let mask = auto_api_gen::api_gen::code_region_mask_text(code);
    let mut out = String::with_capacity(code.len());
    let mut cursor = 0;
    for (offset, _) in code.match_indices(CALL) {
        if mask[offset..offset + CALL.len()]
            .iter()
            .all(|is_code| *is_code)
        {
            out.push_str(&code[cursor..offset]);
            out.push_str("crate::__merged_str_find_from(");
            cursor = offset + CALL.len();
        }
    }
    if cursor == 0 {
        return code.to_string();
    }
    out.push_str(&code[cursor..]);
    out.push_str(include_str!("merged_string_index.rs"));
    out
}

/// Plan 349 step 2 / Plan 388 W2/W3: Generate multipart upload + download
/// (resume + progress) functions for a2r. Mirrors the VM natives
/// `http.upload` / `http.download` / `http.download_resume` /
/// `http.download_with_progress` and the chainable `RequestBuilder.multipart_*`.
fn generate_http_utility_functions() -> String {
    r#"// Plan 349/388: File upload (multipart) + download utilities (a2r)

fn upload_file(url: &str, file_path: &str) -> serde_json::Value {
    let url = url.to_string();
    let file_path = file_path.to_string();
    std::thread::spawn(move || {
        let form = match reqwest::blocking::multipart::Form::new()
            .file("file", &file_path) { Ok(f) => f, Err(_) => return serde_json::Value::Null };
        let resp = match _http_client()
            .post(&url)
            .multipart(form)
            .send() { Ok(r) => r, Err(_) => return serde_json::Value::Null };
        let text = match resp.text() { Ok(t) => t, Err(_) => return serde_json::Value::Null };
        serde_json::from_str(&text).unwrap_or(serde_json::Value::Null)
    }).join().unwrap_or(serde_json::Value::Null)
}

fn upload_file_with_fields(url: &str, file_path: &str, fields: &serde_json::Value) -> serde_json::Value {
    let url = url.to_string();
    let file_path = file_path.to_string();
    let fields = fields.clone();
    std::thread::spawn(move || {
        let mut form = reqwest::blocking::multipart::Form::new();
        if let Some(obj) = fields.as_object() {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    form = form.text(k.clone(), s.to_string());
                }
            }
        }
        if let Ok(part) = reqwest::blocking::multipart::Part::file(&file_path) {
            form = form.part("file", part);
        }
        let resp = match _http_client()
            .post(&url)
            .multipart(form)
            .send() { Ok(r) => r, Err(_) => return serde_json::Value::Null };
        let text = match resp.text() { Ok(t) => t, Err(_) => return serde_json::Value::Null };
        serde_json::from_str(&text).unwrap_or(serde_json::Value::Null)
    }).join().unwrap_or(serde_json::Value::Null)
}

// Plan 388 W2: chainable multipart builder — mirrors the VM's
// RequestBuilder.multipart_file(field, path) / multipart_text(field, value).
// Usage: multipart_form().text("title", "x").file("upload", "a.bin").send(url)
fn multipart_form() -> MultiPart {
    MultiPart { fields: Vec::new(), files: Vec::new() }
}

struct MultiPart {
    fields: Vec<(String, String)>,
    files: Vec<(String, String)>,
}

impl MultiPart {
    fn text(mut self, field: &str, value: &str) -> Self {
        self.fields.push((field.to_string(), value.to_string()));
        self
    }

    fn file(mut self, field: &str, path: &str) -> Self {
        self.files.push((field.to_string(), path.to_string()));
        self
    }

    fn send(self, url: &str) -> serde_json::Value {
        let url = url.to_string();
        let fields = self.fields;
        let files = self.files;
        std::thread::spawn(move || {
            let mut form = reqwest::blocking::multipart::Form::new();
            for (k, v) in fields {
                form = form.text(k, v);
            }
            for (k, path) in files {
                match reqwest::blocking::multipart::Part::file(&path) {
                    Ok(part) => form = form.part(k, part),
                    Err(_) => return serde_json::Value::Null,
                }
            }
            let resp = match _http_client()
                .post(&url)
                .multipart(form)
                .send() { Ok(r) => r, Err(_) => return serde_json::Value::Null };
            let text = match resp.text() { Ok(t) => t, Err(_) => return serde_json::Value::Null };
            serde_json::from_str(&text).unwrap_or(serde_json::Value::Null)
        }).join().unwrap_or(serde_json::Value::Null)
    }
}

fn download_file(url: &str, file_path: &str) -> bool {
    let url = url.to_string();
    let file_path = file_path.to_string();
    std::thread::spawn(move || {
        let resp = match _http_client().get(&url).send() { Ok(r) => r, Err(_) => return false };
        use std::io::Write;
        let mut file = match std::fs::File::create(&file_path) { Ok(f) => f, Err(_) => return false };
        match resp.bytes() {
            Ok(b) => file.write_all(&b).is_ok(),
            Err(_) => false,
        }
    }).join().unwrap_or(false)
}

fn download_file_resume(url: &str, file_path: &str, offset: u64) -> bool {
    let url = url.to_string();
    let file_path = file_path.to_string();
    std::thread::spawn(move || {
        let range = format!("bytes={}-", offset);
        let resp = match _http_client()
            .get(&url).header("Range", &range).send() { Ok(r) => r, Err(_) => return false };
        use std::io::Write;
        let mut file = match std::fs::OpenOptions::new().append(true).open(&file_path) {
            Ok(f) => f, Err(_) => return false
        };
        match resp.bytes() {
            Ok(b) => file.write_all(&b).is_ok(),
            Err(_) => false,
        }
    }).join().unwrap_or(false)
}

// Plan 388 W3: non-blocking download with progress events — mirrors the VM's
// http.download_with_progress iterator. Returns an mpsc::Receiver the caller
// polls; each event is {"done": bool, "written": u64, "total": u64, ...}.
fn download_with_progress(url: &str, file_path: &str) -> std::sync::mpsc::Receiver<serde_json::Value> {
    let (tx, rx) = std::sync::mpsc::channel::<serde_json::Value>();
    let url = url.to_string();
    let file_path = file_path.to_string();
    std::thread::spawn(move || {
        let mut resp = match _http_client().get(&url).send() {
            Ok(r) => r,
            Err(_) => { let _ = tx.send(serde_json::json!({"done": true, "error": "request failed"})); return; }
        };
        let total = resp.content_length().unwrap_or(0);
        let file = match std::fs::File::create(&file_path) {
            Ok(f) => f,
            Err(_) => { let _ = tx.send(serde_json::json!({"done": true, "error": "open file"})); return; }
        };
        struct ProgressWriter {
            inner: std::fs::File,
            tx: std::sync::mpsc::Sender<serde_json::Value>,
            total: u64,
            written: u64,
        }
        impl std::io::Write for ProgressWriter {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                let n = self.inner.write(buf)?;
                self.written += n as u64;
                let _ = self.tx.send(serde_json::json!({
                    "done": false, "written": self.written, "total": self.total
                }));
                Ok(n)
            }
            fn flush(&mut self) -> std::io::Result<()> { self.inner.flush() }
        }
        let mut writer = ProgressWriter { inner: file, tx: tx.clone(), total, written: 0 };
        let ok = resp.copy_to(&mut writer).is_ok();
        let _ = tx.send(serde_json::json!({
            "done": true, "written": writer.written, "total": total, "ok": ok
        }));
    });
    rx
}

"#.to_string()
}

/// Plan 350 step 4 / Plan 388 W4: Generate WebSocket client functions for a2r
/// (ws_connect / ws_send / ws_on_message / ws_close — mirrors the VM's
/// `ws.connect/send/on_message/close`). Incoming text/binary frames are queued
/// per connection and drained by `ws_on_message` (non-blocking, UI-pollable).
fn generate_ws_functions() -> String {
    r#"// Plan 350/388: WebSocket client (a2r)
use std::sync::Mutex;
use std::collections::HashMap;

lazy_static::lazy_static! {
    static ref WS_CONNS: Mutex<HashMap<i32, WsConn>> = Mutex::new(HashMap::new());
    static ref WS_NEXT_ID: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);
}

struct WsConn {
    sender: Option<std::sync::mpsc::Sender<String>>,
    receiver: std::sync::mpsc::Receiver<String>,
    close: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

fn ws_connect(url: &str) -> i32 {
    let id = WS_NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let (msg_tx, msg_rx) = std::sync::mpsc::channel::<String>();
    let close = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let close_reader = close.clone();
    let url = url.to_string();

    std::thread::spawn(move || {
        use tungstenite::Message;
        let (mut socket, _) = match tungstenite::connect(&url) {
            Ok(pair) => pair,
            Err(_) => return,
        };
        // Short read timeout so the loop can service outgoing messages while
        // waiting for incoming frames — a plain blocking read() would deadlock
        // an echo conversation until the peer speaks first (the outgoing
        // channel would never be polled). Applied to the underlying TcpStream
        // for plain and native-TLS (wss://) streams; the `_` arm covers
        // rustls-enabled builds (MaybeTlsStream is #[non_exhaustive]; the
        // Rustls variant is feature-gated and only exists with rustls-tls).
        use tungstenite::stream::MaybeTlsStream;
        let timeout = Some(std::time::Duration::from_millis(50));
        match socket.get_ref() {
            MaybeTlsStream::Plain(tcp) => { let _ = tcp.set_read_timeout(timeout); }
            MaybeTlsStream::NativeTls(tls) => { let _ = tls.get_ref().set_read_timeout(timeout); }
            _ => {}
        }
        loop {
            if close_reader.load(std::sync::atomic::Ordering::SeqCst) { break; }
            // Check for outgoing messages (non-blocking).
            if let Ok(msg) = rx.try_recv() {
                if socket.send(Message::Text(msg.into())).is_err() { break; }
            }
            match socket.read() {
                // Deliver incoming frames to the ws_on_message queue.
                Ok(Message::Text(t)) => { let _ = msg_tx.send(t); }
                Ok(Message::Binary(b)) => { let _ = msg_tx.send(String::from_utf8_lossy(&b).into_owned()); }
                Ok(Message::Close(_)) => break,
                // Read timeout / would-block: no frame ready yet — not a
                // connection error, keep servicing outgoing + waiting.
                Err(e) => {
                    use tungstenite::Error;
                    let is_timeout = matches!(&e, Error::Io(ioe)
                        if ioe.kind() == std::io::ErrorKind::WouldBlock
                        || ioe.kind() == std::io::ErrorKind::TimedOut);
                    if !is_timeout { break; }
                }
                _ => {}
            }
        }
        // Dropping `socket` closes the TCP/WS connection (ws_close relies on this).
    });

    WS_CONNS.lock().unwrap().insert(id, WsConn { sender: Some(tx), receiver: msg_rx, close });
    id
}

fn ws_send(handle: i32, message: &str) -> bool {
    WS_CONNS.lock().unwrap()
        .get(&handle)
        .and_then(|conn| conn.sender.as_ref())
        .and_then(|tx| tx.send(message.to_string()).ok())
        .is_some()
}

fn ws_on_message(handle: i32) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(conn) = WS_CONNS.lock().unwrap().get(&handle) {
        while let Ok(m) = conn.receiver.try_recv() {
            out.push(m);
        }
    }
    out
}

fn ws_close(handle: i32) {
    if let Some(conn) = WS_CONNS.lock().unwrap().get(&handle) {
        // Flag the reader thread to exit (dropping the socket → connection
        // actually closes), then sever the send path.
        conn.close.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    WS_CONNS.lock().unwrap().remove(&handle);
}

"#.to_string()
}

/// Wrap generated components in a main() function with ICED/GPUI backend selection.
fn wrap_example(
    project_name: &str,
    components: &str,
    project_dir: &Path,
    src_: &PacSource,
) -> String {
    let main_widget = extract_main_widget(components);
    let main_msg = format!("{}Msg", main_widget);

    // PLAN-055 T-03（auto-os 055 载体收口）：官方主题包嵌入——App 声明
    // 官方包且准入通过 → 嵌入身份/族表/themes.at 原文 + rq/desktop 臂
    // 组件包 NativeThemeCarrier（Hello caps → push 校验应用 → 帧后
    // applied 读回）。未声明 = 零嵌入零行为差（I1）；准入/读取失败 =
    // compile_error!（零静默降级——C-11 同哲学）。
    let (theme_pkg_static, theme_construct) =
        match embed_theme_package_data(project_dir, &main_widget) {
            Ok(pair) => pair,
            Err(e) => (
                format!("compile_error!(\"PLAN-055: 官方主题包嵌入失败: {e}\");"),
                format!("{main_widget}::default()"),
            ),
        };

    // 剥重复 import + computed 属性字段式访问修补（shell-lib 目标同源
    // 提取件——prepare_generated_components）。
    let cleaned = prepare_generated_components(components);

    // Detect async init: look for __InitLoaded variant in generated code
    let async_init_func = extract_init_api_func(cleaned.trim());

    let iced_entry = if let Some(ref func_name) = async_init_func {
        // Async init: use run_app_with_task_devtools with boot task that loads
        // data in background (Plan 311 P2-A: DevTools-wired counterpart of
        // run_app_with_task, so F12 works for init-API apps like 015-notes).
        // The async {} wrapper ensures spawn_blocking is only called when Iced's Tokio
        // runtime polls the future — NOT eagerly in main() before the runtime starts.
        format!(
            r#"println!("Running with Iced backend");
        let __init = std::cell::RefCell::new(Some(
            iced::Task::perform(
                async {{ tokio::task::spawn_blocking(|| {func_name}()).await.unwrap_or_default() }},
                |r| {main_msg}::__InitLoaded(r)
            )
        ));
        return auto_ui_runtime::ui::iced::run_app_with_task_devtools(move || {{
            let task = __init.borrow_mut().take().unwrap_or_else(iced::Task::none);
            ({main_widget}::default(), task)
        }});"#,
            func_name = func_name,
            main_msg = main_msg,
            main_widget = main_widget,
        )
    } else {
        // F12 inspection is a developer feature. The release wrapper starts
        // with no MCP server unless the host explicitly opts into a port.
        format!(
            r#"#[cfg(debug_assertions)]
        return auto_ui_runtime::ui::iced::run_app_devtools::<{main_widget}>();
        #[cfg(not(debug_assertions))]
        return auto_ui_runtime::ui::iced::run_app::<{main_widget}>();"#,
            main_widget = main_widget,
        )
    };

    // Plan 020 T-05 —— native 桌面客户端臂：孵化参数在册（
    // `--autodesk-client=<pipe>` 直连 / `--autodesk-incubate` broker 孵化）
    // → `client_entry::run_native_client` 协议 client（三态裁决：spawn
    // `--autodesk-render=` 透传 > auto 缺省 = 覆盖扫描制（PLAN-026 T-06
    // 翻转：Covered → queue；NotCovered → 降级 independent 留痕）；
    // pac `desktop_render:` 档由宿主 spawn 侧读取透传，生成物无
    // pac 位置感知）。无标记 = 独立窗现行行为零变化（I1 零删除不变式）。
    // v1 边界：async-init App 经孵化臂以 `default()` 态起（初始化 API
    // 加载不接协议 client 面——超覆盖 App 走 auto 降级 independent）。
    // PLAN-031 T-06：`--autodesk-rqhost` 标记 → `ClientTarget::Rqhost`
    // （rendezvous 采纳内建 + exit-on-EOF 策略档——宿主 spawn 注入
    // `auto run -r rust -q` 旗标族；旧生成物不识此旗标安全忽略）。
    // PLAN-693 T-01/T-03：三模式底座 CLI 前置于旧孵化臂——
    // `--render-mode independent|rq|desktop` + `-q`/`--rq` 糖 +
    // `--desktop-endpoint` + `--window`/`--title`；底座优先级链 CLI >
    // AUTO_VM_RENDER env > pac（spawn 透传 `--autodesk-render=` > exe 旁
    // pac.at）> independent（F-3 关闭口径：remote 族恒显式选用）。rq 臂 =
    // exe 侧 ensure 孵化（`auto run -q` 宿主语义内联）；desktop 臂 = 不
    // 孵化直连（端点缺席报错）；显式 CLI independent 覆盖孵化注入（CLI
    // 顶优先）。同批根修：PLAN-683 给 ClientOpts 加 `remote` 字段时本
    // 生成器未同步——生成 exe 自此 E0063 不可编（日档无生成物编译门，
    // 潜伏在案），旧臂补 `remote: false` 归位。
    let native_client_gate = format!(
        r#"let __autodesk_args: Vec<String> = std::env::args().collect();
        let __has_client = __autodesk_args.iter().any(|a| a.starts_with("--autodesk-client="));
        let __has_incubate = __autodesk_args.iter().any(|a| a == "--autodesk-incubate");
        // PLAN-039 T-07（D2-A）：`--autodesk-launcher` = 宿主召唤链的
        // 编译轨 spawn 形态（spawn_launcher_outproc 编译产物优先臂）——
        // 与 incubate 同走 broker client（pipe 经 --autodesk-broker 传入）。
        let __has_launcher = __autodesk_args.iter().any(|a| a == "--autodesk-launcher");
        // PLAN-693：三模式 CLI 解析（未知参数容错透传；显式已知参数畸形
        // = 报错退出留痕）。
        let __rc = match auto_ui_runtime::ui::desktop_protocol::render_cli::parse_render_cli(
            &__autodesk_args,
        ) {{
            Ok(v) => v,
            Err(e) => return Err(e.into()),
        }};
        // CLI --window/--title = 既有 AUTO_VM_WINDOW/TITLE 的 CLI 形
        //（env 覆写——pac 烘焙的 env_inits 在前，CLI 在后覆盖）。
        if let Some((w, h)) = __rc.window {{
            std::env::set_var("AUTO_VM_WINDOW", format!("{{}}x{{}}", w, h));
        }}
        if let Some(t) = &__rc.title {{
            std::env::set_var("AUTO_VM_TITLE", t);
        }}
        // pac 腿：spawn 透传（宿主把 pac desktop_render / --render 注入为
        // `--autodesk-render=`，注入在前用户在后——rev 取后值）> exe 旁
        // pac.at（auto build 部署随行形态）。
        let __pac_leg = __autodesk_args
            .iter()
            .rev()
            .find_map(|a| a.strip_prefix("--autodesk-render=").map(|s| s.to_string()))
            .or_else(auto_ui_runtime::ui::desktop_protocol::render_cli::sidecar_pac_desktop_render);
        let (__base, __base_log) = auto_ui_runtime::ui::desktop_protocol::render_cli::resolve_render_base(
            __rc.mode,
            std::env::var("AUTO_VM_RENDER").ok().as_deref(),
            __pac_leg.as_deref(),
        );
        if let Some(l) = &__base_log {{
            eprintln!("{{}}", l);
        }}
        match __base {{
            // rq 模式（`-q` 语义内联）：exe 侧孵化保活（探活→spawn auto
            // rqhost→退避）→ rendezvous 采纳 + remote 帧宿主。
            auto_ui_runtime::ui::desktop_protocol::render_cli::RenderBase::Rq => {{
                // Box<dyn Error> 的 From<_> 非单射（anyhow/miette 等）——
                // `?`+Into::into 推断二义（E0283 实测）；return 位显式
                // into（旧臂同款，目标型钉死）。
                // On Linux precompiled A2R packages, refuse to self-spawn when no
                // external rqhost daemon is running (fail closed instead of recursion).
                #[cfg(not(target_os = "linux"))]
                if let Err(e) = auto_ui_runtime::ui::desktop_protocol::rqhost::ensure_rqhost_ready() {{
                    return Err(e.into());
                }}
                let __wellknown = auto_ui_runtime::ui::desktop_protocol::rqhost::wellknown_pipe();
                eprintln!("[render] rq 模式：采纳 rqhost daemon（{{__wellknown}}）");
                // --app386= Hello app_name 覆盖（PLAN-694 T-01 认领对称性
                // ——宿主 spawn 按 `--app386=<目录名>` 传身份，认领按目录
                // 名匹配同源；旧臂同款语义）。
                let mut __app_name = "{project_name_snake}".to_string();
                for __a in &__autodesk_args {{
                    if let Some(v) = __a.strip_prefix("--app386=") {{
                        __app_name = v.to_string();
                    }}
                }}
                let (__w, __h) = auto_ui_runtime::ui::desktop_protocol::rqhost::vm_window_size();
                let __component = {theme_construct};
                let __opts = auto_ui_runtime::ui::desktop_protocol::client_entry::ClientOpts {{
                    app_name: __app_name.clone(),
                    title: std::env::var("AUTO_VM_TITLE").unwrap_or_else(|_| __app_name.clone()),
                    width: __w,
                    height: __h,
                    frame_mode: auto_ui_runtime::ui::desktop_protocol::message::FrameMode::Commands,
                    auto_downgraded: false,
                    remote: true,
                }};
                return auto_ui_runtime::ui::desktop_protocol::client_entry::run_native_client(
                    __component,
                    __opts,
                    auto_ui_runtime::ui::desktop_protocol::client_entry::ClientTarget::Rqhost {{
                        wellknown: __wellknown,
                        app_name: __app_name,
                    }},
                )
                .map_err(Into::into);
            }}
            // desktop 模式：虚拟桌面合成器端点——不孵化（桌面已在前），
            // 端点缺席 = 报错列探测过的 wellknown（AC-03）。
            auto_ui_runtime::ui::desktop_protocol::render_cli::RenderBase::Desktop => {{
                let Some(__endpoint) = __rc.desktop_endpoint else {{
                    return Err(format!(
                        "desktop 模式需要 --desktop-endpoint <pipe>（未指定；探测 wellknown: {{}}——请先启动虚拟桌面或补参）",
                        auto_ui_runtime::ui::desktop_protocol::rqhost::wellknown_pipe(),
                    )
                    .into());
                }};
                eprintln!("[render] desktop 模式：采纳桌面合成器端点（不孵化）");
                // --app386= Hello app_name 覆盖（PLAN-694 T-01 认领对称性
                // ——宿主 spawn 按 `--app386=<目录名>` 传身份，认领按目录
                // 名匹配同源；旧臂同款语义）。
                let mut __app_name = "{project_name_snake}".to_string();
                for __a in &__autodesk_args {{
                    if let Some(v) = __a.strip_prefix("--app386=") {{
                        __app_name = v.to_string();
                    }}
                }}
                let (__w, __h) = auto_ui_runtime::ui::desktop_protocol::rqhost::vm_window_size();
                let __component = {theme_construct};
                let __opts = auto_ui_runtime::ui::desktop_protocol::client_entry::ClientOpts {{
                    app_name: __app_name.clone(),
                    title: std::env::var("AUTO_VM_TITLE").unwrap_or_else(|_| __app_name.clone()),
                    width: __w,
                    height: __h,
                    frame_mode: auto_ui_runtime::ui::desktop_protocol::message::FrameMode::Commands,
                    auto_downgraded: false,
                    remote: true,
                }};
                return auto_ui_runtime::ui::desktop_protocol::client_entry::run_native_client(
                    __component,
                    __opts,
                    auto_ui_runtime::ui::desktop_protocol::client_entry::ClientTarget::Desktop {{
                        endpoint: __endpoint,
                        app_name: __app_name,
                    }},
                )
                .map_err(Into::into);
            }}
            // independent（缺省/显式）：直落独立窗（下行 iced_entry）。
            auto_ui_runtime::ui::desktop_protocol::render_cli::RenderBase::Independent => {{}}
        }}
        // 旧孵化注入臂（PLAN-020/031/039 既有宿主编排面零变化；显式 CLI
        // 底座已在上方截走——independent 覆盖孵化注入 = CLI 顶优先语义）。
        if __rc.mode.is_none() && (__has_client || __has_incubate || __has_launcher) {{
            let mut __pipe: Option<String> = None;
            let mut __broker = auto_ui_runtime::ui::desktop_protocol::broker::BROKER_PIPE.to_string();
            let mut __render: Option<String> = None;
            let mut __app_name = "{project_name_snake}".to_string();
            for __a in &__autodesk_args {{
                if let Some(v) = __a.strip_prefix("--autodesk-client=") {{
                    __pipe = Some(v.to_string());
                }} else if let Some(v) = __a.strip_prefix("--autodesk-broker=") {{
                    __broker = v.to_string();
                }} else if let Some(v) = __a.strip_prefix("--autodesk-render=") {{
                    __render = Some(v.to_string());
                }} else if let Some(v) = __a.strip_prefix("--app386=") {{
                    __app_name = v.to_string();
                }}
            }}
            if let Some(arg) = __render.as_deref() {{
                if auto_ui_runtime::ui::desktop_protocol::coverage::RenderMode::parse(arg).is_none() {{
                    eprintln!("[autodesk-client] 未知 --autodesk-render={{arg}}（auto|queue|independent），回退 auto");
                }}
            }}
            let __mode = auto_ui_runtime::ui::desktop_protocol::coverage::RenderMode::resolve(
                __render.as_deref(),
                None,
            );
            // PLAN-026 T-06 翻转：组件先行构造（auto 裁决 = 覆盖扫描制
            // ——queue 优先 + NotCovered 降级 independent 留痕）。
            let __component = {theme_construct};
            let (__frame_mode, __downgraded, __log) =
                auto_ui_runtime::ui::desktop_protocol::client_entry::resolve_native_frame_mode(
                    __mode,
                    "{main_widget}",
                    &__component.view(),
                );
            if let Some(__l) = &__log {{
                eprintln!("[autodesk-client] {{__l}}");
            }}
            let __rqhost = __autodesk_args.iter().any(|a| a == "--autodesk-rqhost");
            let __target = if __rqhost {{
                // PLAN-031：rqhost 采纳（well-known rendezvous + exit-on-EOF）。
                auto_ui_runtime::ui::desktop_protocol::client_entry::ClientTarget::Rqhost {{
                    wellknown: __broker.clone(),
                    app_name: __app_name.clone(),
                }}
            }} else {{ match __pipe {{
                Some(p) => auto_ui_runtime::ui::desktop_protocol::client_entry::ClientTarget::Direct(p),
                None => auto_ui_runtime::ui::desktop_protocol::client_entry::ClientTarget::Broker {{
                    broker_pipe: __broker,
                }},
            }} }};
            let __opts = auto_ui_runtime::ui::desktop_protocol::client_entry::ClientOpts {{
                app_name: __app_name.clone(),
                title: __app_name,
                width: 480.0,
                height: 320.0,
                frame_mode: __frame_mode,
                auto_downgraded: __downgraded,
                // PLAN-683 字段（headless 宿主分岔）——旧孵化编排臂恒
                // false（remote 族走上方三模式臂；E0063 根修归位）。
                remote: false,
            }};
            return auto_ui_runtime::ui::desktop_protocol::client_entry::run_native_client(
                __component,
                __opts,
                __target,
            )
            .map_err(Into::into);
        }}"#,
        main_widget = main_widget,
        project_name_snake = to_snake_case(project_name),
        theme_construct = theme_construct,
    );

    let pac_path = project_dir.join("pac.at");
    let pac_window = src_.window_env(&pac_path);
    let pac_title = src_.title_env(&pac_path);

    let mut env_inits = String::new();
    if let Some(win) = pac_window {
        env_inits.push_str(&format!(
            r#"        if std::env::var("AUTO_VM_WINDOW").is_err() {{
            std::env::set_var("AUTO_VM_WINDOW", "{}");
        }}
"#,
            win
        ));
    }
    if let Some(t) = pac_title {
        env_inits.push_str(&format!(
            r#"        if std::env::var("AUTO_VM_TITLE").is_err() {{
            std::env::set_var("AUTO_VM_TITLE", "{}");
        }}
"#,
            t.replace('\\', "\\\\").replace('"', "\\\"")
        ));
    }

    format!(
        r#"// Auto-generated from Auto language by a2rust-ui

use auto_ui_runtime::ui::{{Component, View}};

// PLAN-006/auto-pacs: legacy Auto sources use these bare aliases. They used
// to arrive via auto_lang::a2r_std's prelude; emit them once at the assembled
// main.rs root (child modules inherit them via `use super::*`).
type List = Vec<serde_json::Value>;
type list = Vec<serde_json::Value>;

// PLAN-006/auto-pacs: AutoEdit's checked backend still uses the VM's static
// Regex facade. Project it onto the same regex functions the Rust host uses.
pub struct Regex;
impl Regex {{
    pub fn test<T: AsRef<str>, P: AsRef<str>>(&self, text: T, pattern: P) -> bool {{
        auto_host_runtime::a2r_std::re::test(text.as_ref(), pattern.as_ref())
    }}
    pub fn replace<T: AsRef<str>, P: AsRef<str>, R: AsRef<str>, F: AsRef<str>>(
        &self,
        text: T,
        pattern: P,
        replacement: R,
        flags: F,
    ) -> String {{
        auto_host_runtime::a2r_std::re::replace(
            text.as_ref(),
            pattern.as_ref(),
            replacement.as_ref(),
            flags.as_ref(),
        )
    }}
}}

// Auto's `field != nil` on optional JSON strings is commonly lowered by the
// Rust UI accessor to `field.as_str().unwrap_or_default().to_string().is_null()`.
// Empty and null string projections both denote the absent value here.
pub trait __AutoStringIsNull {{
    fn is_null(&self) -> bool;
}}
impl __AutoStringIsNull for String {{
    fn is_null(&self) -> bool {{
        self.is_empty()
    }}
}}

// 014 内存哨兵:记账分配器(存活字节 + 大块分配点回溯;超限冻结时
// 自动落盘分配报告到 %TEMP%/auto-term-mem-report.txt)。
#[global_allocator]
static GUARD_ALLOC: auto_ui_runtime::ui::mem_guard::GuardAlloc = auto_ui_runtime::ui::mem_guard::GuardAlloc;

// PLAN-039 T-12（批次 E）：内建方法 shim 家族——main.rs 组装级注入
// 一次（per-file 注入会撞多 .at 文件拼接的重复定义）。
#[allow(dead_code)]
const __AT_HTTP_BASE: &str = {http_base:?};

{at_shims}

{theme_pkg_static}
{cleaned}

// Explicitly connect the SDK to the UI provider owner. The generated app no
// longer links the legacy auto-lang package or its inventory fallback.
fn install_generated_ui_host() {{
    auto_host_runtime::set_ui_host_install_hook(auto_ui_runtime::install_ui_host_capabilities);
    auto_ui_runtime::install_ui_host_capabilities();
}}

fn main() -> auto_ui_runtime::ui::AppResult<()> {{
    install_generated_ui_host();
    // PLAN-018（Design52 D）：ui-iced 实现选择器退役——运行时稳定基线恒在，
    // 生成工程 main 的 iced 臂无条件（原 cfg 门与 no-backend stub 臂一并
    // 摘除：基线恒开使"无后端工程"不可构造，stub 成为死臂）。
    {{
{env_inits}        // Plan 020 T-05：孵化参数在册 → native 协议 client 臂（返回即走）；
        // 无标记 → 独立窗（下行 iced_entry 现行行为零变化）。
        {native_client_gate}
        // PLAN-039 T-04（批次 E 连带）：深视图 app 的栈扩容走 PE
        // /STACK（workspace .cargo/config rustflags）——winit 的
        // Windows EventLoop 要求主线程（any_thread 不可用，线程包裹
        // 形态在 tetris 实测确定性 panic，弃）。
        {iced_entry}
    }}
    // PLAN-691 后随（2026-09-22 用户裁定 auto-lang 侧移除 ui-gpui 休眠
    // feature）：GPUI 臂已摘，main 收敛为 iced 单底座。PLAN-018：基线恒开
    // 后无 no-backend 形态，原 cfg(not) stub 臂退役。
}}
"#,
        cleaned = cleaned.trim(),
        at_shims = AT_BUILTIN_METHOD_SHIMS,
        theme_pkg_static = theme_pkg_static,
        http_base = crate::util::http_base_url(),
        env_inits = env_inits,
        native_client_gate = native_client_gate,
        iced_entry = iced_entry,
    )
}

/// PLAN-055 T-03：官方主题包嵌入数据收集（wrap_example 生成期）。
///
/// `Ok(None)` = App 未声明官方包（零嵌入）；`Ok((static, construct))` =
/// 生成的 `__EMBEDDED_THEME_PKG` static 源 + rq/desktop 臂组件构造表达；
/// `Err` = 准入/身份/清单读取失败（调用方 compile_error!，零静默降级）。
pub(crate) fn embed_theme_package_data(
    project_dir: &Path,
    main_widget: &str,
) -> Result<(String, String), String> {
    let theme_root = match crate::theme_package::verify_app_theme_inputs(project_dir) {
        Ok(Some(root)) => root,
        Ok(None) => {
            return Ok((String::new(), format!("{main_widget}::default()")));
        }
        Err(e) => return Err(format!("theme inputs 准入失败: {e}")),
    };
    let identity = crate::theme_package::verified_theme_input_identity(&theme_root)
        .map_err(|e| format!("theme identity 校验失败: {e}"))?;
    let manifest_src = std::fs::read_to_string(theme_root.join("theme-package.json"))
        .map_err(|e| format!("theme-package.json 读取失败: {e}"))?;
    let manifest: serde_json::Value = serde_json::from_str(&manifest_src)
        .map_err(|e| format!("theme-package.json 解析失败: {e}"))?;
    let themes_src = std::fs::read_to_string(theme_root.join("themes.at"))
        .map_err(|e| format!("themes.at 读取失败: {e}"))?;
    let families = manifest
        .get("families")
        .and_then(|f| f.as_array())
        .ok_or_else(|| "包清单缺 families 节".to_string())?;
    if families.is_empty() {
        return Err("包清单 families 为空".to_string());
    }
    let mut fam_parts = Vec::new();
    for f in families {
        let name = f
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "包清单族缺 name".to_string())?;
        let modes = f
            .get("modes")
            .and_then(|v| v.as_array())
            .ok_or_else(|| format!("族 {name} 缺 modes"))?;
        let mode_parts = modes
            .iter()
            .map(|m| {
                m.as_str()
                    .map(|s| format!("\"{s}\""))
                    .ok_or_else(|| format!("族 {name} modes 含非串项"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let def = f.get("default").and_then(|v| v.as_str()).unwrap_or("light");
        fam_parts.push(format!(
            "(\"{name}\", &[{}], \"{def}\")",
            mode_parts.join(", ")
        ));
    }
    // raw 串井号数：内容含 `"#` 则升级（themes.at 为 token 表，单 # 恒足，
    // 升级环仅为防御）。
    let mut hashes = 1;
    while themes_src.contains(&format!("\"{}", "#".repeat(hashes))) {
        hashes += 1;
    }
    let h = "#".repeat(hashes);
    let stat = format!(
        r#"// PLAN-055 T-03：嵌入官方主题包（生成期准入校验后的固定快照——
// 身份/内容摘要与宿主 catalog 同源同聚合，推拉对账一致）。
static __EMBEDDED_THEME_PKG: auto_ui_runtime::ui::desktop_protocol::native_theme_carrier::EmbeddedThemePackage =
    auto_ui_runtime::ui::desktop_protocol::native_theme_carrier::EmbeddedThemePackage {{
        owner: "{owner}",
        package: "{pkg}",
        version: "{version}",
        digest: "{digest}",
        families: &[{fams}],
        themes_source: r{h}"{themes_src}"{h},
    }};
"#,
        owner = identity.owner,
        pkg = identity.name,
        version = identity.version,
        digest = identity.content_digest,
        fams = fam_parts.join(", "),
    );
    let cons = format!(
        "auto_ui_runtime::ui::desktop_protocol::native_theme_carrier::NativeThemeCarrier::with_package({main_widget}::default(), &__EMBEDDED_THEME_PKG).expect(\"嵌入式主题包注册失败\")"
    );
    Ok((stat, cons))
}

/// Extract the main widget name from generated components.
/// Looks for "App" struct first, then falls back to the first `pub struct` found.
fn extract_main_widget(components: &str) -> String {
    // Look for "pub struct App"
    for line in components.lines() {
        let trimmed = line.trim();
        if trimmed == "pub struct App {" {
            return "App".to_string();
        }
    }

    // Fallback: find first pub struct
    for line in components.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pub struct ") {
            if let Some(name) = rest.split_whitespace().next() {
                // Remove trailing brace if present
                let name = name.trim_end_matches('{').trim();
                return name.to_string();
            }
        }
    }

    // Last resort
    "App".to_string()
}

/// Detect async init by looking for `__InitLoaded` in the generated code.
/// If found, extract the API function name (e.g., "list_notes") that should be
/// called in the background boot task.
fn extract_init_api_func(components: &str) -> Option<String> {
    // Only look for async init if __InitLoaded variant exists
    if !components.contains("__InitLoaded") {
        return None;
    }

    // Find the API function to call: look for `fn list_*()` or `fn get_*()` definitions.
    // These are the GET endpoints that load data for Init.
    for line in components.lines() {
        let trimmed = line.trim();
        // Match patterns like: fn list_notes() -> Vec<...> {
        if let Some(rest) = trimmed.strip_prefix("fn ") {
            if let Some(paren_pos) = rest.find('(') {
                let func_name = &rest[..paren_pos];
                let lower = func_name.to_lowercase();
                if lower.starts_with("list_") || lower.starts_with("get_") {
                    return Some(func_name.to_string());
                }
            }
        }
    }
    None
}

/// Collect all .at files in a directory (non-recursive).
/// PLAN-039 T-04：递归收集 src/front 下全部 .at（跳过 pac.at）——原
/// 实现只读平铺层，`components/`/`pages/` 子目录件全漏（klondike
/// CardSuit/CardFace/CourtBadge 缺失 = 186 错中「cannot find type」族的
/// 根因）。app 仓结构约定（auto-os AGENTS.md §3：src/front = app.at +
/// store + pages/）本就含子目录。确定性：全路径排序。
/// PLAN-681 T-05（F2 bps 依赖解析面）：pac.at `dep <name> { path: "…" }`
/// 声明解析（行式扫描——parse_pac_name 同族；path 相对工程根）。
fn parse_pac_dep_roots(pac_path: &Path, project_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut deps = Vec::new();
    let Ok(code) = fs::read_to_string(pac_path) else {
        return deps;
    };
    let mut current: Option<String> = None;
    for line in code.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("dep ") {
            if let Some(name) = rest.split('{').next().map(|s| s.trim().to_string()) {
                if !name.is_empty() {
                    current = Some(name);
                }
            }
        } else if let (Some(name), Some(rest)) = (&current, t.strip_prefix("path:")) {
            let p = rest.trim().trim_matches('"').trim_matches('\'');
            let root = if Path::new(p).is_absolute() {
                PathBuf::from(p)
            } else {
                project_dir.join(p)
            };
            deps.push((name.clone(), root));
            current = None;
        } else if t.starts_with('}') {
            current = None;
        }
    }
    deps
}

/// PLAN-681 T-05（F2）：`use <dep>.a.b.mod: fn…` 导入收集（符号级）。
/// 返回 (模块文件相对 dep 根的分段路径, 导入符号表)；按模块去重合并。
fn collect_dep_fn_imports(
    at_files: &[PathBuf],
    dep_names: &[String],
) -> Vec<(Vec<String>, Vec<String>)> {
    let mut by_module: std::collections::BTreeMap<Vec<String>, Vec<String>> =
        std::collections::BTreeMap::new();
    for at_path in at_files {
        let Ok(code) = fs::read_to_string(at_path) else {
            continue;
        };
        let session = CompilerSession::ui().with_backend("rust");
        let mut parser = Parser::from(code.as_str()).with_session(session);
        let Ok(ast) = parser
            .parse_domain(&auto_ui_dialect::UiDialect)
            .map(auto_ui_dialect::UiCode)
            .and_then(|ui| auto_ui_compiler::ui_ast::lower_ui(&ui).map(|lowered| lowered.ui))
        else {
            continue;
        };
        for stmt in ast.core_stmts() {
            if let auto_ui_dialect::ir::Stmt::Use(ref use_stmt) = stmt {
                if let Some(first) = use_stmt.paths.first() {
                    if dep_names.iter().any(|d| d == first.as_str()) && use_stmt.paths.len() > 1 {
                        let segs: Vec<String> = use_stmt
                            .paths
                            .iter()
                            .skip(1)
                            .map(|s| s.as_str().to_string())
                            .collect();
                        let entry = by_module.entry(segs).or_default();
                        for item in &use_stmt.items {
                            let name = item.as_str().to_string();
                            if !entry.contains(&name) {
                                entry.push(name);
                            }
                        }
                    }
                }
            }
        }
    }
    by_module.into_iter().collect()
}

/// Compile the transitive closure of named frontend function imports.
/// Mixed modules retain the full module transpiler.
fn compile_front_function_imports(
    module: &str,
    content: &str,
    symbols: &[String],
) -> Option<String> {
    use auto_ui_dialect::ir::Stmt;
    if symbols.is_empty() {
        return None;
    }
    let session = CompilerSession::ui().with_backend("rust");
    let mut parser = Parser::from(content).with_session(session);
    let code = auto_ui_dialect::UiCode(parser.parse_domain(&auto_ui_dialect::UiDialect).ok()?);
    let ast = auto_ui_compiler::ui_ast::lower_ui(&code).ok()?.ui;
    let mut declarations = std::collections::BTreeMap::new();
    for stmt in ast.core_stmts() {
        match stmt {
            Stmt::Fn(f) => { declarations.insert(f.name.as_str().to_string(), f); }
            Stmt::EmptyLine(_) | Stmt::Comment(_) => {}
            _ => return None,
        }
    }
    if !symbols.iter().all(|name| declarations.contains_key(name)) {
        return None;
    }
    // Only function-only imports take this path. Reachability is conservative:
    // any identifier mentioned by an imported function, including a function
    // passed by value, retains the corresponding declaration.
    let mut stack = symbols.to_vec();
    let mut live = std::collections::BTreeSet::new();
    while let Some(name) = stack.pop() {
        if !live.insert(name.clone()) { continue; }
        let body = serde_json::to_string(&declarations.get(&name)?.body).ok()?;
        for token in body.split(|ch: char| ch != '_' && !ch.is_alphanumeric()) {
            if declarations.contains_key(token) && !live.contains(token) {
                stack.push(token.to_owned());
            }
        }
    }
    let mut generator = RustGenerator::new();
    generator.register_bare_fn_sigs_from_source(content, true);
    let mut out = format!("mod {module} {{\nuse super::*;\n");
    for name in live {
        let mut item = generate_module_fn_rust(&mut generator, declarations.get(&name)?);
        if symbols.contains(&name) {
            item = item.replacen("\nfn ", "\npub(super) fn ", 1);
        }
        out.push_str(&item);
    }
    out.push_str(&format!("}}\nuse {module}::{{{}}};\n", symbols.join(", ")));
    Some(out)
}

/// PLAN-681 T-05（F2 主入口）：伴生依赖解析——①`use <dep>.…: fn` 的支撑
/// 模块转译内嵌（`mod __bps_*` + 星 use 再导出，调用点裸名零变化）；
/// ②front 源内裸 widget 名本地未声明时，依赖包内同名 widget 的 .at 源
/// 补进编译集（vue 契约须显式 use、VM 轨宽松——rust 轨按 dep 声明 + 名
/// 字面命中补源；机制通用，零消费方标识符硬编码）。
/// 返回 (widget 补集文件, fn 模块内嵌代码)。
fn resolve_bps_dependencies(
    project_dir: &Path,
    at_files: &[PathBuf],
    src_: &PacSource,
) -> (Vec<PathBuf>, String) {
    let pac_path = project_dir.join("pac.at");
    let deps = src_.dep_roots(&pac_path, project_dir);
    if deps.is_empty() {
        return (Vec::new(), String::new());
    }
    let dep_names: Vec<String> = deps.iter().map(|(n, _)| n.clone()).collect();

    // 本地 widget 名集 + 各 front 源文本（名字面命中用）。
    let mut local_widget_names: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    let mut front_texts: Vec<String> = Vec::new();
    for at_path in at_files {
        let Ok(code) = fs::read_to_string(at_path) else {
            continue;
        };
        front_texts.push(code.clone());
        let session = CompilerSession::ui().with_backend("rust");
        let mut parser = Parser::from(code.as_str()).with_session(session);
        if let Ok(ast) = parser
            .parse_domain(&auto_ui_dialect::UiDialect)
            .map(auto_ui_dialect::UiCode)
            .and_then(|ui| auto_ui_compiler::ui_ast::lower_ui(&ui).map(|lowered| lowered.ui))
        {
            for stmt in ast.domain_stmts() {
                if let auto_ui_dialect::UiStmt::WidgetDecl(ref wd) = stmt {
                    local_widget_names.insert(wd.name.as_str().to_string());
                }
            }
        }
    }

    // ② widget 补集：依赖包 .at 按名命中（非本地声明且 front 源字面出现；
    // PLAN-285：不动点循环，传递拉入 dep 内部互相引用的子组件，如
    // `fp_download_list.at` -> `fp_download_progress.at`）。
    let mut widget_files: Vec<PathBuf> = Vec::new();
    let mut dep_candidates: Vec<(PathBuf, String, Vec<String>)> = Vec::new();
    for (_dep_name, root) in &deps {
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    // reference/ = 文档参考工程（demo 壳），不进编译集。
                    if name != "reference" {
                        stack.push(path);
                    }
                } else if path.extension().map(|e| e == "at").unwrap_or(false)
                    && path.file_name().map(|f| f != "pac.at").unwrap_or(true)
                {
                    let Ok(code) = fs::read_to_string(&path) else {
                        continue;
                    };
                    let session = CompilerSession::ui().with_backend("rust");
                    let mut parser = Parser::from(code.as_str()).with_session(session);
                    let Ok(ast) = parser
                        .parse_domain(&auto_ui_dialect::UiDialect)
                        .map(auto_ui_dialect::UiCode)
                        .and_then(|ui| {
                            auto_ui_compiler::ui_ast::lower_ui(&ui).map(|lowered| lowered.ui)
                        })
                    else {
                        continue;
                    };
                    let mut declared = Vec::new();
                    for stmt in ast.domain_stmts() {
                        if let auto_ui_dialect::UiStmt::WidgetDecl(ref wd) = stmt {
                            declared.push(wd.name.as_str().to_string());
                        }
                    }
                    if !declared.is_empty() {
                        dep_candidates.push((path, code, declared));
                    }
                }
            }
        }
    }
    loop {
        let mut added = false;
        for (path, code, declared) in &dep_candidates {
            if widget_files.contains(path) {
                continue;
            }
            let hit = declared.iter().any(|name| {
                !local_widget_names.contains(name)
                    && front_texts.iter().any(|t| {
                        t.split(|c: char| !c.is_alphanumeric() && c != '_')
                            .any(|w| w == name)
                    })
            });
            if hit {
                widget_files.push(path.clone());
                front_texts.push(code.clone());
                added = true;
            }
        }
        if !added {
            break;
        }
    }

    // ① fn 模块内嵌。
    let mut fn_code = String::new();
    for (segs, symbols) in collect_dep_fn_imports(at_files, &dep_names) {
        // 各 dep 根下按分段路径定位模块文件。
        let rel = segs.iter().collect::<PathBuf>();
        let mut module_src: Option<(String, String)> = None; // (stem, content)
        for (dep_name, root) in &deps {
            let candidate = root.join(&rel).with_extension("at");
            if candidate.exists() {
                if let Ok(content) = fs::read_to_string(&candidate) {
                    module_src = Some((format!("__bps_{}_{}", dep_name, segs.join("_")), content));
                    break;
                }
            }
        }
        let Some((mod_name, content)) = module_src else {
            continue;
        };
        // PLAN-681 T-05（N3）：依赖模块源先过 BARE_FN_SIGS 注册（返回型/
        // 形参 kind/bare List 元素形状）——ui_gen 的 computed 返回型推断、
        // 调用实参收口、view 迭代 Value 判定按表消费（先注册后转译,顺序
        // 无关——registry 是 thread_local 静态表）。
        if let Some(module) = compile_front_function_imports(&mod_name, &content, &symbols) {
            fn_code.push_str(&module);
            continue;
        }
        RustGenerator::new().register_bare_fn_sigs_from_source(&content, false);
        match auto_api_gen::api_gen::transpile_back_module_to_rs(&mod_name, &content) {
            Ok(rs) => {
                let rs = auto_api_gen::api_gen::post_process_companion_rs(rs);
                if !fn_code.is_empty() {
                    fn_code.push('\n');
                }
                fn_code.push_str(&format!(
                    "// PLAN-681 T-05 (F2a): bps use-fn 依赖内联 {}\n",
                    segs.join(".")
                ));
                fn_code.push_str(&format!(
                    "mod {} {{\n#![allow(unused)]\n{}\nuse super::*;\n}}\nuse {}::*;\n",
                    mod_name, rs, mod_name
                ));
            }
            Err(e) => {
                eprintln!(
                    "  ⚠ bps 模块 {} 转译失败（内联跳过）: {}",
                    segs.join("."),
                    e
                );
            }
        }
    }

    (widget_files, fn_code)
}

fn collect_front_entry_files(dir: &Path) -> AutoResult<Vec<PathBuf>> {
    let primary_app = dir.join("app.at");
    let mut files = collect_at_files(dir)?;
    if primary_app.is_file() {
        files.retain(|path| !is_secondary_app_file(path, &primary_app));
    }
    // Local package: imports can live outside src/front and may import other
    // packages. Visit their direct source modules exactly once, including cycles.
    let mut seen: std::collections::HashSet<_> =
        files.iter().filter_map(|p| p.canonicalize().ok()).collect();
    let mut dirs = std::collections::HashSet::new();
    let mut cursor = 0;
    while cursor < files.len() {
        let file = files[cursor].clone();
        cursor += 1;
        let source = fs::read_to_string(&file)?;
        if !source.contains("package") {
            continue;
        }
        let session = CompilerSession::ui().with_backend("rust");
        let mut parser = Parser::from(source.as_str()).with_session(session);
        let Ok(ast) = parser.parse_domain(&auto_ui_dialect::UiDialect).map(auto_ui_dialect::UiCode) else {
            continue;
        };
        for stmt in ast.domain_stmts() {
            let auto_ui_dialect::UiStmt::WidgetDecl(widget) = stmt else { continue };
            for import in &widget.ext_imports {
                if !matches!(import.kind, auto_ui_dialect::ast::ExtImportKind::Package) {
                    continue;
                }
                let rel = import.path.as_str();
                if !(rel.starts_with("./") || rel.starts_with("../")) {
                    continue;
                }
                let path = file.parent().unwrap_or(dir).join(rel);
                let package = path.canonicalize().map_err(|e| format!(
                    "local component package {} imported by {}: {e}", path.display(), file.display()
                ))?;
                if !dirs.insert(package.clone()) { continue; }
                let mut members = Vec::new();
                for entry in fs::read_dir(package)? {
                    let entry = entry?;
                    let path = entry.path();
                    if path.extension().and_then(|x| x.to_str()) != Some("at")
                        || matches!(path.file_name().and_then(|x| x.to_str()), Some("pac.at" | "package.at"))
                        || !entry.file_type()?.is_file()
                    {
                        continue;
                    }
                    if seen.insert(path.canonicalize()?) {
                        members.push(path);
                    }
                }
                members.sort();
                files.extend(members);
            }
        }
    }
    Ok(files)
}

/// PLAN-006/auto-pacs: `use { package: name from "dir" }` widget packages are
/// part of the Auto UI input graph. Vue lowers them via package plugins, but
/// the Rust generator used only front/*.at + BPS widgets, leaving imported
/// components (`FileDialog`) with references and no definitions. Scan all
/// already-collected sources, add each imported package directory's .at
/// files (recursively for transitive packages like pagination), and dedupe by
/// canonical path. In-tree `./components` imports already collected by
/// collect_front_entry_files are no-ops.
fn add_package_import_at_files(at_files: &mut Vec<PathBuf>) {
    let mut seen: std::collections::HashSet<PathBuf> = at_files
        .iter()
        .filter_map(|p| p.canonicalize().ok())
        .collect();
    let mut i = 0usize;
    while i < at_files.len() {
        let file = at_files[i].clone();
        i += 1;
        let Ok(src) = fs::read_to_string(&file) else {
            continue;
        };
        let Some(parent) = file.parent() else {
            continue;
        };
        for line in src.lines() {
            let t = line.trim();
            if !t.starts_with("use") || !t.contains("package:") || !t.contains(" from ") {
                continue;
            }
            let Some(from_pos) = t.find(" from ") else {
                continue;
            };
            let rest = t[from_pos + " from ".len()..].trim();
            let Some(start) = rest.find('"') else {
                continue;
            };
            let Some(end_rel) = rest[start + 1..].find('"') else {
                continue;
            };
            let rel = &rest[start + 1..start + 1 + end_rel];
            let package_dir = parent.join(rel);
            let Ok(package_files) = collect_at_files(&package_dir) else {
                continue;
            };
            for f in package_files {
                let Ok(canon) = f.canonicalize() else {
                    continue;
                };
                if seen.insert(canon) {
                    at_files.push(f);
                }
            }
        }
    }
}

/// PLAN-287: When a project has `src/front/app.at`, exclude standalone probe
/// files in `src/front/` that also declare a top-level `widget App` (e.g.
/// `plan013_pure_probe.at`, `plan013_batch_probe.at`) so they do not redefine
/// `App`/`AppMsg` inside the main application crate.
fn is_secondary_app_file(path: &Path, primary_app: &Path) -> bool {
    if path == primary_app {
        return false;
    }
    let Ok(src) = fs::read_to_string(path) else {
        return false;
    };
    has_top_level_widget_app(&src)
}

fn has_top_level_widget_app(src: &str) -> bool {
    let bytes = src.as_bytes();
    let mut i = 0;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    let mut in_string = false;
    let mut escaped = false;
    let mut brace_depth: usize = 0;
    let mut line_has_code = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_line_comment {
            if b == b'\n' {
                in_line_comment = false;
                line_has_code = false;
            }
            i += 1;
            continue;
        }
        if in_block_comment {
            if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                in_block_comment = false;
                i += 2;
            } else {
                if b == b'\n' {
                    line_has_code = false;
                }
                i += 1;
            }
            continue;
        }
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            if b == b'\n' {
                line_has_code = false;
            }
            i += 1;
            continue;
        }

        if b == b'\n' {
            line_has_code = false;
            i += 1;
            continue;
        }
        if b == b' ' || b == b'\t' || b == b'\r' {
            i += 1;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            in_line_comment = true;
            i += 2;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            in_block_comment = true;
            i += 2;
            continue;
        }
        if b == b'"' {
            in_string = true;
            line_has_code = true;
            i += 1;
            continue;
        }
        if brace_depth == 0 && !line_has_code && bytes[i..].starts_with(b"widget") {
            let mut j = i + b"widget".len();
            let ws_start = j;
            while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
            if j > ws_start && bytes[j..].starts_with(b"App") {
                let after = bytes.get(j + b"App".len()).copied();
                if matches!(
                    after,
                    None | Some(b'{') | Some(b'(') | Some(b' ') | Some(b'\t') | Some(b'\r') | Some(b'\n')
                ) {
                    return true;
                }
            }
        }
        if b == b'{' {
            brace_depth += 1;
        } else if b == b'}' {
            brace_depth = brace_depth.saturating_sub(1);
        }
        line_has_code = true;
        i += 1;
    }
    false
}

fn collect_at_files(dir: &Path) -> AutoResult<Vec<PathBuf>> {
    let mut files = Vec::new();

    if !dir.exists() {
        return Ok(files);
    }

    fn walk(dir: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                walk(&path, files)?;
                continue;
            }
            if path.extension().map(|e| e == "at").unwrap_or(false) {
                let file_name = path.file_name().unwrap_or_default().to_string_lossy();
                // Skip pac.at (project config)
                if file_name == "pac.at" {
                    continue;
                }
                files.push(path);
            }
        }
        Ok(())
    }

    walk(dir, &mut files).map_err(|e| format!("Failed to read dir: {}", e))?;

    files.sort();
    Ok(files)
}

/// Parse project name from pac.at file.
fn parse_pac_name(pac_path: &Path) -> Option<String> {
    let content = fs::read_to_string(pac_path).ok()?;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with("name:") {
            if let Some(colon_pos) = line.find(':') {
                let value = line[colon_pos + 1..].trim();
                let value = value.trim_end_matches(',');
                let value = value.trim_matches('"').trim_matches('\'');
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    None
}

/// pac.at `exe_name: "..."` — 生成应用的可执行产物名(014 at-app:
/// `auto-term.exe` 才是正名;缺省 = 包名默认 bin)。合法字符 [A-Za-z0-9_-]。
fn parse_pac_exe_name(pac_path: &Path) -> Option<String> {
    let content = fs::read_to_string(pac_path).ok()?;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with("exe_name:") {
            if let Some(colon_pos) = line.find(':') {
                let value = line[colon_pos + 1..].trim();
                let value = value.trim_end_matches(',');
                let value = value.trim_matches('"').trim_matches('\'');
                let valid = !value.is_empty()
                    && value
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                if valid {
                    return Some(value.to_string());
                }
                eprintln!("⚠ pac.at exe_name '{value}' 含非法字符(允许 [A-Za-z0-9_-]),忽略");
            }
        }
    }
    None
}

/// Parse window setting from pac.at file (e.g. "fit" or "1280x800").
fn parse_pac_window(pac_path: &Path) -> Option<String> {
    let content = fs::read_to_string(pac_path).ok()?;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with("window:") {
            if let Some(colon_pos) = line.find(':') {
                let value = line[colon_pos + 1..].trim();
                let value = value.trim_end_matches(',');
                let value = value.trim_matches('"').trim_matches('\'');
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    None
}

/// Parse display title from pac.at file (prefers title_zh if available).
fn parse_pac_title(pac_path: &Path) -> Option<String> {
    let content = fs::read_to_string(pac_path).ok()?;
    let mut title = None;
    let mut title_zh = None;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with("title_zh:") {
            if let Some(colon_pos) = line.find(':') {
                let value = line[colon_pos + 1..]
                    .trim()
                    .trim_end_matches(',')
                    .trim_matches('"')
                    .trim_matches('\'');
                if !value.is_empty() {
                    title_zh = Some(value.to_string());
                }
            }
        } else if line.starts_with("title:") {
            if let Some(colon_pos) = line.find(':') {
                let value = line[colon_pos + 1..]
                    .trim()
                    .trim_end_matches(',')
                    .trim_matches('"')
                    .trim_matches('\'');
                if !value.is_empty() {
                    title = Some(value.to_string());
                }
            }
        }
    }
    title_zh.or(title)
}

/// pac.at 读源缝（PLAN-809 T-06c / I-PROJECT）。
///
/// rust_ui 的 pac.at 数据字段读取统一经此类型：legacy 路径懒解析文件
/// （行为冻结），请求路径直接供值（生产分派传入 Automan 构造的
/// GenerationRequest——生成器不再回读 pac.at/AutoConfig）。
pub struct PacSource<'a> {
    req: Option<&'a auto_project_model::generation_request::GenerationRequest>,
}

impl<'a> PacSource<'a> {
    pub fn legacy() -> Self {
        Self { req: None }
    }

    pub fn from_request(
        req: &'a auto_project_model::generation_request::GenerationRequest,
    ) -> Self {
        Self { req: Some(req) }
    }

    #[allow(dead_code)]
    pub fn is_request(&self) -> bool {
        self.req.is_some()
    }

    /// PLAN-815 T-06 R1（F-815-T06-R1-01）：请求声明的前端源目录
    /// （`app("front")` 节点形式优先于 `front:` prop——镜像
    /// parse_workspace_path；无声明返回 None=调用方默认 src/front）。
    /// legacy 臂无请求 → None（默认布局语义冻结）。
    pub fn declared_front_dir(&self, project_dir: &Path) -> Option<std::path::PathBuf> {
        let req = self.req?;
        crate::util::request_front_dir(project_dir, req)
    }

    /// T-05 R3（R3-01）：请求携带的 theme{} lite 声明（单源数据——供
    /// internal-vm-exec 执行子进程同链 compose 激活；legacy 返回 None）。
    pub fn theme_decl_lite(
        &self,
    ) -> Option<&auto_project_model::generation_request::ThemeDeclLite> {
        self.req.and_then(|r| r.theme_decl.as_ref())
    }

    pub fn name(&self, pac_path: &Path) -> String {
        match self.req {
            Some(r) => r
                .identity
                .name
                .clone()
                .unwrap_or_else(|| "MyApp".to_string()),
            None => parse_pac_name(pac_path).unwrap_or_else(|| "MyApp".to_string()),
        }
    }

    pub fn exe_name(&self, pac_path: &Path) -> Option<String> {
        match self.req {
            Some(r) => r.exe_name.clone(),
            None => parse_pac_exe_name(pac_path),
        }
    }

    pub fn window_env(&self, pac_path: &Path) -> Option<String> {
        match self.req {
            Some(r) => match r.runtime.window {
                Some(auto_project_model::descriptor::WindowSpec::Size(w, h)) => {
                    Some(format!("{}x{}", w as i64, h as i64))
                }
                Some(auto_project_model::descriptor::WindowSpec::Fit) => Some("fit".to_string()),
                None => None,
            },
            None => parse_pac_window(pac_path),
        }
    }

    pub fn title_env(&self, pac_path: &Path) -> Option<String> {
        // parse_pac_title 语义：title_zh 优先于 title（无 locale 门）。
        match self.req {
            Some(r) => r
                .display
                .title_zh
                .clone()
                .or_else(|| r.display.title.clone()),
            None => parse_pac_title(pac_path),
        }
    }

    pub fn dep_roots(&self, pac_path: &Path, project_dir: &Path) -> Vec<(String, PathBuf)> {
        match self.req {
            Some(r) => r
                .dep_roots
                .iter()
                .map(|d| {
                    let path = match &d.path {
                        Some(p) => {
                            let rel = std::path::Path::new(p);
                            if rel.is_absolute() {
                                rel.to_path_buf()
                            } else {
                                project_dir.join(rel)
                            }
                        }
                        None => project_dir.join(format!("deps/{}", d.name)),
                    };
                    (d.name.clone(), path)
                })
                .collect(),
            None => parse_pac_dep_roots(pac_path, project_dir),
        }
    }

    pub fn api_is_rust(&self, pac_path: &Path) -> bool {
        match self.req {
            Some(r) => r.runtime.api.as_deref() == Some("rust"),
            None => {
                pac_path.is_file() && {
                    auto_ace_config::config::AutoConfig::from_file(pac_path, &auto_val::Obj::new())
                        .ok()
                        .map(|c| c.root.get_prop("api").to_astr() == "rust")
                        .unwrap_or(false)
                }
            }
        }
    }

    pub fn external_backend(&self, project_dir: &Path) -> AutoResult<Option<auto_val::AutoStr>> {
        match self.req {
            Some(r) => Ok(r
                .external_backend
                .clone()
                .map(auto_val::AutoStr::from)
                .filter(|s| !s.is_empty())),
            None => external_backend_of(project_dir),
        }
    }

    /// rust_sidecar 声明（R2-F02：legacy=load_sidecar 文件读；请求路径=
    /// req.raw_nodes 中 rust_sidecar 节点经 core 单源解析，不回读 pac.at）。
    pub fn sidecar_spec(&self, project_dir: &Path) -> auto_api_gen::sidecar::SidecarSpec {
        match self.req {
            Some(r) => {
                // R4-02：完整支持域=节点形态 + 对象/嵌套 prop 形态
                // （req.raw 中 key=="rust_sidecar" 的 Value::Obj/Node——
                // core sidecar_decl_from_root 的 prop 兜底臂同域）。
                let sidecar_nodes: Vec<auto_val::Node> = r
                    .raw_nodes
                    .iter()
                    .filter(|n| n.head == "rust_sidecar")
                    .map(|n| {
                        let mut node = auto_val::Node::new("rust_sidecar");
                        if let Some(name) = &n.name {
                            node.args.add_pos(auto_val::Value::Str(name.clone().into()));
                        }
                        for prop in &n.props {
                            node.set_prop(prop.key.as_str(), prop.value.clone());
                        }
                        node
                    })
                    .collect();
                // R5：prop 形态（Obj/嵌套 Node）**直接挂 root 的 prop**——
                // core sidecar_decl_from_root 的兜底臂读 root.get_prop
                // （R4-02 错把 prop 包进 wrapper kid 再挂 kids，兜底臂永不
                // 命中）。节点形态仍挂 kids（主臂 get_nodes）。
                let mut root = auto_val::Node::new("root");
                for p in r.raw.iter().filter(|p| p.key == "rust_sidecar") {
                    if let Some(v) = &p.value {
                        root.set_prop("rust_sidecar", v.clone());
                    }
                }
                for n in sidecar_nodes {
                    root.add_kid(n);
                }
                auto_api_gen::sidecar::from_decl(
                    &auto_project_model::sidecar::sidecar_decl_from_root(&root),
                )
            }
            None => auto_api_gen::sidecar::load_sidecar(project_dir),
        }
    }

    /// theme{} 声明激活（compose + set_theme_composed——语言侧效果，
    /// 本方法属 adapter；请求路径从 ThemeDeclLite 还原语言声明）。
    pub fn apply_theme_decl(&self, project_dir: &Path) -> Option<String> {
        match self.req {
            Some(r) => {
                let lite = r.theme_decl.as_ref()?;
                let decl = auto_ui_compiler::design_tokens::decl::ThemeDecl {
                    name: lite.name.clone(),
                    extends: lite.extends.clone(),
                    mode: lite.mode.clone(),
                    colors: lite.colors.clone(),
                };
                match auto_ui_compiler::design_tokens::decl::compose(
                    &decl,
                    &std::collections::BTreeMap::new(),
                ) {
                    Ok(theme) => {
                        let name = theme.name.clone();
                        auto_ui_compiler::style::theme::set_theme_composed(std::sync::Arc::new(
                            theme,
                        ));
                        Some(name)
                    }
                    Err(e) => {
                        println!(
                            "{} theme{{}} 合成失败：{e} —— 回退内置缺省",
                            "⚠".bright_yellow()
                        );
                        None
                    }
                }
            }
            None => apply_pac_theme_decl(project_dir),
        }
    }
}

/// Convert CamelCase to snake_case.
fn to_snake_case(s: &str) -> String {
    let mut result = String::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_uppercase() {
            if i > 0 {
                result.push('_');
            }
            result.push(c.to_ascii_lowercase());
        } else {
            result.push(c);
        }
    }
    result
}

/// Generate Cargo.toml content for the Rust UI project (workspace member version).
///
/// No `[workspace]` section — this project is a member of the shared workspace
/// at `examples/rust-workspace/`. Dependencies use `workspace = true` to inherit
/// from the workspace-level `[workspace.dependencies]`.
pub(crate) fn generate_cargo_toml(
    project_name: &str,
    project_dir: &Path,
    src_: &PacSource,
) -> String {
    let snake_name = to_snake_case(project_name);
    // PLAN-910: unique package name (path id) — two same-pac-name projects in
    // one workspace are distinct packages. The BIN name keeps the historical
    // user-visible exe file name (pac exe_name, else the snake-cased pac
    // name); collision of uplifted exes in the shared root is resolved by
    // per-member publication, not by renaming user-facing binaries.
    let package =
        auto_api_gen::generated_build::package_name(&snake_name, project_dir, MemberRole::Front);
    // The cargo bin target is `<published>-<id8>`: Windows/MSVC cargo links
    // bins without a metadata hash, so same-named bins in one target root
    // overwrite each other at the link output (V-02 observed). The
    // user-visible `<published>.exe` is restored at publication.
    let bin_block = pac_bin_block(
        project_dir,
        src_,
        &snake_name,
        &auto_api_gen::generated_build::member_id8(project_dir),
    );

    format!(
        r#"[package]
name = "{package}"
version = "0.1.0"
edition = "2021"
{bin_block}
[features]
ui-iced = ["auto-ui-runtime/ui-iced"]
default = ["ui-iced"]

[dependencies]
# PLAN-814 T-05 canonical 双直依赖（import_policy.rs；PLAN-815 T-07 子批2
# 接线）：rust 生成组件只 import `auto_ui_runtime::ui`/`auto_lang_core`，
# 成员须直依赖两包（auto-ui-runtime default 含 ui-iced）。
auto-ui-runtime.workspace = true
auto-host-runtime.workspace = true
# PLAN-052：VM 命名空间调用面直依（Http/Env/json → ::a2r_std 同步帮手
# ——auto_host_runtime::a2r_std::http 仅 async 面，sync 帮手在独立
# a2r-std crate；workspace 已带 path 映射）。
a2r-std.workspace = true
# PLAN-811：viewer 桥函数直调媒体基础公开入口（auto_media_core::）。
auto-media-core.workspace = true
serde_json.workspace = true
# PLAN-039 T-13（E-D5-A）：back `pub type` struct 发射的 serde derive 依赖。
serde.workspace = true
# PLAN-018:a2r 全局 List 字面量(非 const 初始化)走 once_cell::Lazy 形态
# (trans/rust.rs global_lazy_used;api_gen.rs db 路径同款先例)。
once_cell = "1"
reqwest = {{ version = "0.12", features = ["blocking", "json", "multipart", "cookies", "gzip", "brotli"] }}
tungstenite = {{ version = "0.24", features = ["native-tls"] }}
lazy_static = "1"
tokio.workspace = true
iced.workspace = true
"#
    )
}

/// Remove redundant imports when joining generated widget modules.
fn prepare_generated_components(components: &str) -> String {
    // Getter calls are emitted by RustGenerator with the owning widget in
    // scope. A module-wide text replacement would corrupt unrelated fields.
    components
        .trim()
        .replace("use auto_ui_runtime::ui::{Component, View};\n", "")
        .replace("use auto_ui_runtime::ui::{Component, View};", "")
}

// ==================== PLAN-036 T-02：shell pack 无窗组件库 ====================
//
// D7 定案：五件 .at（auto-os/shell 权威源）→ lib crate `crates/shell-pack`
// （入库 workspace 成员——每次 cargo build 即真编译门；027 §5.1 D5 入库
// 裁定复活）。产物 = 五组件 + `SHELL_MANIFEST` const（shell_projection
// 同形）+ `mount_face(id, w, h)` 工厂 + 每组件 `ShellStateAccess` 生成
// 实现（string-key 写态 lowering / 召唤事件 dispatch / 命令读走——D8
// 接缝的编译臂）。freshness 门（`test_shell_pack_lib_freshness`）以本
// 生成器对拍入库物——pack 改动后须 `regen_shell_pack`（#[ignore] 测试）
// 重生成 + 提交。

/// 五件清单（与 auto-lang `shell_projection::SHELL_MANIFEST` 同源——
/// id/ widget / pack 文件名）。
const SHELL_LIB_FACES: [(&str, &str, &str); 5] = [
    ("shell", "Desktop", "shell.at"),
    ("desktop", "DesktopSurface", "desktop.at"),
    ("switcher", "Switcher", "switcher.at"),
    (
        "notification_center",
        "NotificationCenter",
        "notification_center.at",
    ),
    ("dashboard", "DashboardPanel", "dashboard.at"),
];

/// 召唤事件全集（`shell_projection::ShellEvent` 名——dispatch 生成臂的
/// 匹配面）。
const SHELL_LIB_EVENTS: [&str; 9] = [
    "RebuildMru",
    "RebuildNotes",
    "RunningSync",
    "ApplyFilter",
    "RebuildFaces",
    // PLAN-036 T-04（D6）：overlay 键盘动词事件位（宿主截获 → 快照
    /// events 下行 → child dispatch → Msg variant）。
    "Advance",
    "Back",
    "Pick",
    "Escape",
];

/// 面元数据（ShellStateAccess 生成实现的材料）。
struct ShellFaceInfo {
    id: &'static str,
    widget: &'static str,
    file: &'static str,
    /// 根 widget 状态字段（名 → rust 类型——镜像 ui_gen/rust.rs 状态推断）。
    states: Vec<(String, String)>,
    /// msg 变体 ∩ 召唤事件全集。
    events: Vec<String>,
}

/// 状态类型推断（忠实镜像 ui_gen/rust.rs：generate_rust 的 state_types
/// 填充[Unknown 初值推断] + `auto_type_to_rust` 递归映射）。返回 None =
/// 不生成写臂（typed 集合等非常用形态——运行时 write 返 false，parity
/// 冒烟可见；不误配字段类型）。
fn shell_state_rust_type(state: &auto_ui_compiler::aura::AuraStateDef) -> Option<String> {
    use auto_ui_dialect::ir::{Expr, Type};
    if matches!(state.type_info, Type::Unknown) {
        return match &state.initial {
            Expr::Array(_) => Some("Vec<serde_json::Value>".into()),
            Expr::Object(_) => Some("serde_json::Value".into()),
            Expr::Str(_) => Some("String".into()),
            Expr::Int(_) => Some("i32".into()),
            Expr::Float(..) | Expr::Double(..) => Some("f64".into()),
            Expr::Bool(_) => Some("bool".into()),
            // 兜底 = auto_type_to_rust(Unknown)。
            _ => Some("serde_json::Value".into()),
        };
    }
    match &state.type_info {
        Type::StrFixed(_) | Type::StrOwned | Type::StrSlice => Some("String".into()),
        Type::Int => Some("i32".into()),
        Type::Uint => Some("u32".into()),
        Type::I64 => Some("i64".into()),
        Type::U64 => Some("u64".into()),
        Type::Float => Some("f32".into()),
        Type::Double => Some("f64".into()),
        Type::Bool => Some("bool".into()),
        // 未定形元素集合（List/Array/Slice 的 Unknown 内型）→ 生成器实际
        // 产出 Vec<serde_json::Value>（auto_type_to_rust 递归 Unknown 臂）。
        Type::List(inner) | Type::Array(auto_ui_dialect::ir::ArrayType { elem: inner, .. }) => {
            match inner.as_ref() {
                Type::Unknown => Some("Vec<serde_json::Value>".into()),
                _ => None,
            }
        }
        Type::RuntimeArray(_) => None,
        Type::Unknown => Some("serde_json::Value".into()),
        _ => None,
    }
}

/// 解析 pack 五件的面元数据（每件根 WidgetDecl——`extract_widget_from_
/// decl` 同 vocab 门路径）。
fn collect_shell_face_infos(pack_dir: &Path) -> AutoResult<Vec<ShellFaceInfo>> {
    let mut infos = Vec::new();
    for (id, widget, file) in SHELL_LIB_FACES {
        let path = pack_dir.join(file);
        let src = fs::read_to_string(&path)
            .map_err(|e| format!("shell pack 读取失败 {}: {e}", path.display()))?;
        let session = CompilerSession::ui();
        let mut parser = Parser::from(src.as_str()).with_session(session);
        let ast = parser
            .parse_domain(&auto_ui_dialect::UiDialect)
            .map(auto_ui_dialect::UiCode)
            .and_then(|ui| auto_ui_compiler::ui_ast::lower_ui(&ui).map(|lowered| lowered.ui))
            .map_err(|e| format!("shell pack 解析失败 {file}: {e:?}"))?;
        let decl = ast
            .domain_stmts()
            .find_map(|s| match s {
                auto_ui_dialect::UiStmt::WidgetDecl(d) if d.name == widget => Some(d),
                _ => None,
            })
            .ok_or_else(|| format!("shell pack {file} 缺根 widget {widget}"))?;
        let aura = auto_ui_compiler::aura::extract_widget_from_decl(decl)
            .map_err(|e| format!("shell pack {file} widget 提取失败: {e}"))?;
        let states = aura
            .state_vars
            .iter()
            .filter_map(|s| shell_state_rust_type(s).map(|ty| (s.name.clone(), ty)))
            .collect();
        let events = aura
            .messages
            .iter()
            .flat_map(|m| m.variants.iter().map(|v| v.name.clone()))
            .filter(|v| SHELL_LIB_EVENTS.contains(&v.as_str()))
            .collect();
        infos.push(ShellFaceInfo {
            id,
            widget,
            file,
            states,
            events,
        });
    }
    Ok(infos)
}

/// 生成 `ShellStateAccess for {Widget}`（D8 编译臂写态 lowering）。
fn gen_shell_state_access(info: &ShellFaceInfo) -> String {
    let mut code = format!("\nimpl ShellStateAccess for {} {{\n", info.widget);
    // shell_write：标量键 → 类型化字段赋值（auto_val → 字段类型反序列化）。
    code.push_str("    fn shell_write(&mut self, key: &str, value: auto_ui_runtime::ui::auto_val::Value) -> bool {\n");
    code.push_str("        match key {\n");
    for (field, ty) in &info.states {
        let arm = match ty.as_str() {
            "Vec<serde_json::Value>" => format!(
                "            \"{f}\" => {{ if let Ok(v) = value.deserialize_into::<Vec<serde_json::Value>>() {{ self.{f} = v; }} true }}\n",
                f = field
            ),
            _ => format!(
                "            \"{f}\" => {{ if let Ok(v) = value.deserialize_into::<{ty}>() {{ self.{f} = v; }} true }}\n",
                f = field,
                ty = ty
            ),
        };
        code.push_str(&arm);
    }
    code.push_str("            _ => false,\n        }\n    }\n");
    // shell_write_vec：数组键 → Vec<serde_json::Value> 字段。
    code.push_str("    fn shell_write_vec(&mut self, key: &str, values: Vec<auto_ui_runtime::ui::auto_val::Value>) -> bool {\n");
    code.push_str("        match key {\n");
    for (field, ty) in &info.states {
        if ty == "Vec<serde_json::Value>" {
            code.push_str(&format!(
                "            \"{f}\" => {{ self.{f} = values.into_iter().filter_map(|v| v.deserialize_into().ok()).collect(); true }}\n",
                f = field
            ));
        }
    }
    code.push_str("            _ => false,\n        }\n    }\n");
    // shell_dispatch：召唤事件 → Msg variant on() 派发（027 "宿主写状态
    // 不触发 handler"语义的编译等价——事件名即变体名）。
    code.push_str("    fn shell_dispatch(&mut self, event: &str) {\n        match event {\n");
    for ev in &info.events {
        code.push_str(&format!(
            "            \"{ev}\" => self.on({w}Msg::{ev}),\n",
            w = info.widget
        ));
    }
    code.push_str("            _ => {}\n        }\n    }\n");
    // shell_read_str：String 字段读（__desktop_cmd 读走面）。
    code.push_str(
        "    fn shell_read_str(&self, key: &str) -> Option<String> {\n        match key {\n",
    );
    for (field, ty) in &info.states {
        if ty == "String" {
            code.push_str(&format!(
                "            \"{f}\" => Some(self.{f}.clone()),\n",
                f = field
            ));
        }
    }
    code.push_str("            _ => None,\n        }\n    }\n");
    code.push_str("}\n");
    code
}

/// 生成 lib crate 源（lib.rs + Cargo.toml；freshness 门与 regen 共用——
/// 纯函数无 FS 副作用）。
pub fn generate_shell_pack_lib_sources(pack_dir: &Path) -> AutoResult<(String, String)> {
    let at_files: Vec<PathBuf> = SHELL_LIB_FACES
        .iter()
        .map(|(_, _, f)| pack_dir.join(f))
        .collect();
    auto_ui_compiler::ui_gen::rust::RustGenerator::clear_project_caches();
    let all_stores = collect_store_decls(&at_files);
    let component_fields = collect_component_state_fields(&at_files);
    let component_semantics = collect_component_semantics(&at_files);

    let mut all_components = String::new();
    for at_path in &at_files {
        let file_name = at_path.file_name().unwrap_or_default().to_string_lossy();
        println!("  {} {}", "Parsing".bright_cyan(), file_name);
        let (code, _) = compile_at_file(
            at_path,
            None,
            &all_stores,
            &component_fields,
            &component_semantics,
            &std::collections::HashSet::new(),
            pack_dir,
        )?;
        all_components.push_str(&code);
        all_components.push('\n');
    }
    if all_components.trim().is_empty() {
        return Err("shell pack 生成物为空（无 WidgetDecl 组件）".into());
    }
    let cleaned = prepare_generated_components(&all_components);

    let infos = collect_shell_face_infos(pack_dir)?;

    // —— lib.rs ——
    let mut lib = String::new();
    lib.push_str("// Auto-generated from Auto language by a2rust-ui（shell pack 无窗组件库）\n");
    lib.push_str("// DO NOT EDIT - changes will be overwritten\n");
    lib.push_str("// PLAN-036 T-02（D7 定案）：源 = auto-os/shell 五件（入库产物——freshness\n");
    lib.push_str(
        "// 门 `test_shell_pack_lib_freshness` 对拍钉住；pack 改动后跑 regen_shell_pack\n",
    );
    lib.push_str("//（#[ignore] 测试）重生成 + 提交）。\n");
    lib.push_str("#![allow(dead_code, non_snake_case, non_camel_case_types, unused_imports, unused_variables, unused_mut, clippy::all)]\n\n");
    lib.push_str("use auto_ui_runtime::ui::{Component, View};\n");
    lib.push_str("use auto_ui_runtime::ui::desktop_protocol::shell_client::{FaceProjector, ShellStateAccess, ShellSurface};\n\n");
    if cleaned.contains("native_http::") {
        lib.push_str(&format!(
            "const __AT_HTTP_BASE: &str = {:?};\n",
            crate::util::http_base_url()
        ));
    }
    // Shell components use the same dynamic string and index operators as generated apps.
    lib.push_str(AT_BUILTIN_METHOD_SHIMS);
    lib.push_str(&cleaned);
    lib.push_str("\n// —— SHELL_MANIFEST（shell_projection 同形装配清单——D5）——\n");
    lib.push_str(
        "pub use auto_ui_runtime::ui::shell_projection::{ShellFace, ShellManifest, ShellMount};\n\n",
    );
    lib.push_str("pub const SHELL_MANIFEST: ShellManifest = ShellManifest {\n    crate_name: \"shell-pack\",\n    faces: &[\n");
    for info in &infos {
        let mount = if matches!(info.id, "shell" | "desktop") {
            "ShellMount::ResidentBoot"
        } else {
            "ShellMount::LazyOverlay"
        };
        lib.push_str(&format!(
            "        ShellFace {{ id: {:?}, widget: {:?}, mount: {} }},\n",
            info.id, info.widget, mount
        ));
    }
    lib.push_str("    ],\n};\n");
    for info in &infos {
        lib.push_str(&gen_shell_state_access(info));
    }
    // —— mount_face 工厂（D5：id → 装配面；ensure_covered 过门 = 029 前提）——
    lib.push_str("\nfn mount<C: Component + ShellStateAccess + Default + 'static>(\n    width: f32,\n    height: f32,\n) -> Option<Box<dyn ShellSurface>> {\n    let face = FaceProjector::new(C::default(), width, height);\n    face.ensure_covered().ok()?;\n    Some(Box::new(face))\n}\n\n");
    lib.push_str("/// 面装配工厂（id = SHELL_MANIFEST 面 id；尺寸 = 面局部 viewport）。\n");
    lib.push_str("pub fn mount_face(id: &str, width: f32, height: f32) -> Option<Box<dyn ShellSurface>> {\n    match id {\n");
    for info in &infos {
        lib.push_str(&format!(
            "        {:?} => mount::<{}>(width, height),\n",
            info.id, info.widget
        ));
    }
    lib.push_str("        _ => None,\n    }\n}\n");
    lib.push_str("\n#[cfg(test)]\nmod tests;\n");

    // —— Cargo.toml ——
    let cargo = r#"[package]
name = "shell-pack"
version = "0.1.0"
edition = "2021"
license = "MIT"
# PLAN-036 T-02：a2r 生成物（入库——027 §5.1 D5）；真编译门 = workspace
# 成员编译（每次 cargo build）+ auto-man `test_shell_pack_lib_freshness`
# 字节对拍。lib.rs 为生成物（DO NOT EDIT）；tests.rs 手写（冒烟/写覆盖/
# boot 时延度量行——T-03）。

[dependencies]
# PLAN-814 T-05：shell-pack 生成物 canonical import（lib.rs 同步再生）。
auto-ui-runtime = { path = "../auto-ui-runtime", features = ["ui-iced"] }
auto-host-runtime = { path = "../../../auto-lang/crates/auto-host-runtime" }
serde_json = { version = "1.0", features = ["preserve_order"] }
# a2r 全局 List 字面量（once_cell::Lazy 形态——generate_cargo_toml 同注）。
once_cell = "1"
"#
    .to_string();

    Ok((lib, cargo))
}

/// 生成 shell-pack lib crate（权威源 = auto-os/shell；解析序与词汇门同
/// [resolve_os_top_dir]——AUTO_OS_ROOT > 兄弟/主检出）。
pub fn generate_shell_pack_lib(output_dir: &Path) -> AutoResult<()> {
    println!(
        "{}",
        "Generating shell-pack lib crate (a2r windowless target)".bright_cyan()
    );
    let pack_dir = auto_host_runtime::os_paths::resolve_os_top_dir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.."),
        "shell",
    )
    .ok_or("auto-os/shell 未解析（solo 检出——AUTO_OS_ROOT 或兄弟/主检出任一在位方可生成）")?;
    let (lib, cargo) = generate_shell_pack_lib_sources(&pack_dir)?;
    let src_dir = output_dir.join("src");
    fs::create_dir_all(&src_dir)
        .map_err(|e| format!("Failed to create {}: {e}", src_dir.display()))?;
    let lib_rs = src_dir.join("lib.rs");
    fs::write(&lib_rs, &lib).map_err(|e| format!("Failed to write {}: {e}", lib_rs.display()))?;
    let cargo_path = output_dir.join("Cargo.toml");
    fs::write(&cargo_path, &cargo)
        .map_err(|e| format!("Failed to write {}: {e}", cargo_path.display()))?;
    println!(
        "{} shell-pack → {} (lib {} bytes)",
        "  Wrote".bright_green(),
        output_dir.display(),
        lib.len()
    );
    Ok(())
}

/// Write `.cargo/config.toml` with shared target-dir pointing to workspace root's target/.

// ==================== PLAN-792：显式可搬动交付模式 ====================
//
// 目标（docs/plans/792-generated-ui-independent-build.md）：
// 在没有开发主检出/临时 worktree 路径兜底的独立消费者中，真实生成、全新
// 解析并构建一个最小 Iced 工程，再 locked 重放；依赖/资源来源完整可追溯。
//
// 布局（镜像生产仓根布局——auto-lang build.rs 以 `../../crates` 与根
// Cargo.lock 为编译期输入，非镜像布局会在 build.rs unwrap 处红）：
//
//   <delivery_root>/
//     Cargo.toml            # 受管 workspace 根：members=[app+crates/*]、
//                           # default-members=[app]、[workspace.dependencies]
//                           # 表副本、[patch.crates-io] iced_widget（消费根
//                           # patch——不写在依赖包内）
//     Cargo.lock            # 交付阶段 fresh 解析一次后冻结（--locked 重放）
//     app/                  # 生成的应用 member（与开发模式同一生成管线）
//     crates/<closure>      # 受管源码 crate（字节级副本，仅 auto-lang 清单
//                           # 做投影修剪：剥交付闭包外 optional path 依赖）
//     crates/patches/iced_widget/  # 本地 patch 随包发行（PLAN-043 走查）
//     stdlib/、docs/schema/ # 仓库根级编译期输入（include_str! 越界面）
//     assets/               # 资源 allowlist（src/front 非 .at 文件 + hash）
//     delivery-manifest.json # producer 身份/闭包规模/资源与 pin 清单

/// 交付闭包内受管源码 crate（相对 crates/；含 auto-lang 全库——语言源码
/// 尚未拆完，属如实披露的受管包含，非"纯 core/独立 UI 仓"）。
pub const DELIVERY_CRATES: [&str; 49] = [
    "auto-lang",
    "auto-val",
    "auto-atom",
    "auto-diagnostics",
    "auto-host-runtime",
    "auto-ace-config",
    "auto-ace-session",
    "auto-stdlib-assembly",
    "auto-api-contract",
    "auto-s2s",
    "auto-ape",
    "a2x-core",
    "a2x-rust",
    "artifacts",
    "av",
    "av-core",
    "core",
    "foreign-contract",
    "lowering",
    "semantics",
    "semantics-contract",
    "source-cte",
    "source-query",
    "stdlib-native",
    "syntax-artifacts",
    "syntax-core",
    "syntax-grammar",
    "syntax-runtime",
    "auto-ui-dialect",
    // PLAN-807 落地后 auto-lang 的必需 path 依赖（文本基础：rope/分页/
    // 快照/diff 单一来源；其唯一三方依赖 imara-diff 走 registry）——沿
    // 792 合流合同窄接线，不登记则交付根 fresh 解析红。
    "auto-text-core",
    // PLAN-808 落地后 auto-lang 的必需 path 依赖（terminal 域核心：owned
    // cell/geometry 合同 + DLL 服务 + 34 方法端口；自身闭包仅 libloading，
    // 由 terminal-core-consumer/verify-deps.sh 钉住）。
    "auto-terminal-core",
    // PLAN-811 落地后 auto-lang 的必需 path 依赖（媒体基础：图像资产
    // 管线/媒体文件服务；其三方依赖 image/kamadak-exif/blake3/fastrand
    // 走 registry）——沿 792 合流合同窄接线，不登记则交付根 fresh 解析红。
    "auto-media-core",
    "auto-cache",
    "shim-metadata",
    "auto-bindgen",
    "auto-macros",
    "a2r-std",
    "auto-ui-compiler",
    // PLAN-814 T-01 骨架起 auto-lang 的必需 path 依赖（UI 运行域骨架——
    // B/T-04 迁入真实 renderer/宿主 adapter；当前为文档骨架，闭包零额外面）。
    "auto-ui-runtime",
    // PLAN-815 T-04 起受管交付随包发行 UI 工具链（合同 §1 增补
    // auto-tool-protocol/auto-ui-tools；工具的生成主体闭包含 auto-api-gen
    //（api 生成单算法）；R1-F01 补 auto-project-model（协议 crate 的 path
    // 依赖）——四者缺一则交付根 fresh metadata/lock 即红（闭包完备性由
    // delivery 测试静态钉住）。PLAN-831 T-05：rust_sidecar/theme/back 声明
    // 规则单源迁 auto-project-model 后，auto-man-core 与其 path 依赖
    // auto-toolchain-core 出闭包（C2 去边）。
    "auto-tool-protocol",
    "auto-ui-tools",
    // PLAN-815 T-05 R1（F01）：owned 子进程执行设施（std-only）——工具
    // 托管 spawn 的树终止/收尸原语，交付根复算生成/运行闭包必需。
    "auto-tool-execution",
    "auto-api-gen",
    "auto-project-model",
    // PLAN-901：语言仓测试 feature 拍平——auto-test-case 自 optional+feature
    // 门转 auto-lang 常驻依赖，随包交付（其 vendored parser
    // 见 DELIVERY_VENDOR_TREES，非 crates/ 成员）。
    "auto-test-case",
    "auto-test-cases",
    // PLAN-901 r2/§5.5：交付闭包补全（890 谱系缺口修复）——auto-ui-tools/
    // auto-api-gen/auto-lang 自 PLAN-890 起硬依赖 auto-web
    // 家族（非 optional），auto-api-gen/auto-web 另依赖 auto-generation-core
    // （共享生成/来源owner单源）；闭包缺位则交付根 fresh metadata 必红，
    // staging 边界自检对 "../../../auto-web/..." 判"越出交付根"。web 两
    // crate 源=组内兄弟 auto-web 仓（ui_crate_source web 类别），投影见
    // PROJECTION_AUTO_API_GEN / PROJECTION_AUTO_WEB / AUTO_LANG
    // 补充前缀。
    "auto-generation-core",
    "auto-web-contract",
    "auto-web",
];

/// PLAN-901：随包交付的 producer 仓根级树（源=语言仓相对路径 → 交付根
/// 同形路径；auto-test-case 的 ../../vendor/autodown-test-parser 依赖在
/// 交付根 crates/auto-test-case 处自然解析到本拷贝，零 path 改写）。
const DELIVERY_VENDOR_TREES: [(&str, &str); 1] = [
    ("vendor/autodown-test-parser", "vendor/autodown-test-parser"),
];

/// Compile-time input trees used by the checked compiler crates.
const DELIVERY_LANGUAGE_TREES: [(&str, &str); 2] =
    [("stdlib/ace", "stdlib/ace"), ("grammars", "grammars")];

// The native app does not activate ace-bridge. The checked tool included
// alongside it needs this extra closure to generate Vue and run AV.
const CHECKED_TOOL_CRATES: [&str; 8] = [
    "abi", "a2x-c", "a2x-store", "native", "a2x-python", "a2x-ts",
    "auto-lang-ace-host", "ace-session-host",
];

const DOWN_ENGINE: &str = "auto-down/autodown/packages/engine/rust";
const CHECKED_TOOL_TREES: [&str; 2] = ["experimental/ase-m0", DOWN_ENGINE];

fn checked_tool_trees() -> impl Iterator<Item = &'static str> {
    CHECKED_TOOL_TREES.into_iter().filter(|_| cfg!(feature = "ace-vue"))
}

fn delivery_crates(
    receipt: Option<&auto_api_gen::source_owner::InstalledSdkReceipt>,
) -> impl Iterator<Item = &'static str> {
    let ace_sdk = receipt.is_some_and(|receipt| receipt.is_ace_candidate());
    DELIVERY_CRATES.into_iter()
        .chain(CHECKED_TOOL_CRATES.into_iter().filter(|_| cfg!(feature = "ace-vue")))
        .filter(move |name| {
            !ace_sdk
                || !matches!(
                    *name,
                    "auto-lang" | "auto-macros" | "auto-test-case" | "auto-test-cases"
                )
        })
}

/// 随包发行的本地 patch（相对 crates/patches/）。
pub const DELIVERY_PATCHES: [&str; 1] = ["iced_widget"];

/// 仓库根级编译期输入（auto-lang include_str! 越界引用面：stdlib_assembly
/// 的 loader/manifest/providers + native_registry + aura/schema_loader——
/// 缺一即受管 build 红，受管阶段判红不回退主检出）。
const DELIVERY_ROOT_INPUTS: [&str; 7] = [
    "stdlib/assembly-providers.json",
    "stdlib/auto/image.at",
    "stdlib/auto/image.rs.at",
    "docs/schema/aura.at",
    // PLAN-1003 T-05（D-942-P1 隐藏第二层，受限修复）：auto-lang-core 自
    // PLAN-943（2026-11-05）起 `stdlib_assembly/contracts.rs` 以 include_str!
    // 越界引用这两份合同表；交付包缺它们使 auto-lang-core 在包内编译红。
    // 此前被 P1 的 metadata 101 挡住未露头（semantics-contract 补齐后
    // V01-real-build 实测暴露）。全 28 交付 crate 的字面量 include_*! 越界
    // 目标经扫描仅此两项未覆盖。
    "stdlib/contracts/operations.toml",
    "stdlib/contracts/compatibility.toml",
    // The stdlib fingerprint reads this file even when the SDK omits the macro crate.
    "crates/auto-macros/src/lib.rs",
];

/// 投影修剪 spec：vendored manifest 剥除的 optional path 依赖行（不在交付
/// 闭包内且非默认 feature 启用；cargo 对成员的 optional path 依赖仍读
/// manifest，不剥则解析红）+ feature 行改写（保留 feature 名维持 cfg 面
/// 与零新警告，仅剥 dep:/转发引用）。
///
/// PLAN-814 SD-08：producer 包图更新——auto-lang 的 test-cases 行自 T-01
/// 起带 SDK 转发项（auto-lang-core/test-cases）；auto-lang-core 自身清单
/// 有独立 test-cases/auto-test-case 面。按 manifest 分 spec，漂移判红
/// （编辑计数 ≠ spec 全量）与幂等（再交付零编辑）按各自 spec 判定。
struct DeliveryProjectionSpec {
    strip_deps: &'static [&'static str],
    /// PLAN-980 RUST：交付剥离的 `[dev-dependencies]` 行（交付包不跑测试；
    /// dev-only 跨仓 path（如 UI 面 980 验证用的 ace-core）不进受管闭包）。
    /// 三态幂等语义与 strip_deps 同（原形在/投影形缺/结构漂移红）。
    strip_dev_deps: &'static [&'static str],
    feature_rewrites: &'static [(&'static str, &'static str)],
    // Supported intermediate forms produced by the managed installer.
    installed_rewrites: &'static [(&'static str, &'static str)],
    /// 依赖行改写（PLAN-930 T-04）：整行精确匹配 producer 原行 → 整行替换
    /// 为投影行。用于剥除对同包投影像的失效 feature 请求（如 tools 对
    /// runtime 的 `features=["autodown"]`——runtime 投影已剥 autodown-core，
    /// bundle 内重开该 feature 会复编 cfg 模块并 E0433）。原形恰一行、
    /// 投影形恰一行（幂等重交付），缺/双形态判漂移红。
    dep_rewrites: &'static [(&'static str, &'static str)],
    /// 跨仓 path 前缀改写（PLAN-831 T-06 起源仓分置：UI 仓 manifest 以
    /// `../../../auto-lang/crates/` 指语言基础、语言仓 auto-lang 以
    /// `../../../auto-ui/crates/` 指 UI 包组——拷入交付根后统一改写为
    /// 包内兄弟 `../`）。子串替换，命中计入编辑记录（漂移判红面）。
    path_rewrites: &'static [(&'static str, &'static str)],
}

const PROJECTION_AUTO_LANG: DeliveryProjectionSpec = DeliveryProjectionSpec {
    // PLAN-901（Design 52 计划B）：语言仓七个测试 feature 拍平——
    // auto-test-case 转常驻依赖并入 DELIVERY_CRATES 交付闭包，test-cases
    // feature 行自 producer 清单消失。原 strip/rewrite/installed 三组条目
    // 全部退役：本 spec 收敛为恒等投影（仅保留跨仓 path 改写）。旧
    // installed 中间形态的 test-cases 转发行不再被投影改写——重交付以
    // producer 新清单整树覆盖（receipt verify_tree 钉树身份）。
    strip_deps: &[],
    strip_dev_deps: &[],
    feature_rewrites: &[],
    installed_rewrites: &[],
    dep_rewrites: &[],
    // PLAN-831 T-06：auto-lang 对独立 UI 仓包组的跨仓 path → 交付根包内兄弟。
    // PLAN-901 r2/§5.5：facade 对 web 仓 auto-web 的硬 path 依赖（890 谱系）
    // → 交付根包内兄弟。
    path_rewrites: &[
        ("../../../auto-ui/crates/", "../"),
        ("../../../auto-web/crates/", "../"),
    ],
};

const PROJECTION_AUTO_UI_RUNTIME: DeliveryProjectionSpec = DeliveryProjectionSpec {
    // 814-T-04 随迁的跨仓 optional 依赖（原 auto-lang 位置），投影语义
    // 原样承接：剥 autodown-core 路径行，autodown 特征改写为无 dep: 形态。
    // PLAN-901 r2/§5.5：runtime 对 web 仓 auto-web 的硬 path 依赖（890
    // 谱系）→ 交付根包内兄弟。
    // PLAN-980（STATE/HELLO/RUST）：ACE 桥 optional 依赖（默认关的
    // ace-bridge feature）同样剥除——experimental/ace 树不进 792 受管
    // 交付闭包，feature 改写为空（autodown-core 同型先例）。
    strip_deps: &[
        "autodown-core = { path = \"../../../auto-down/autodown/packages/engine/rust\", optional = true }",
        "ace-av = { path = \"../../../auto-lang/crates/av\", optional = true }",
        "ace-av-core = { path = \"../../../auto-lang/crates/av-core\", optional = true }",
        "ase-m0 = { path = \"../../../auto-lang/experimental/ase-m0\", optional = true }",
        "ace-core = { path = \"../../../auto-lang/crates/core\", optional = true }",
        "ace-native = { path = \"../../../auto-lang/crates/native\", optional = true }",
        "ace-a2x-ts = { path = \"../../../auto-lang/crates/a2x-ts\", optional = true }",
        "auto-lang-ace-host = { path = \"../../../auto-lang/crates/auto-lang-ace-host\", optional = true }",
        "ace-abi = { path = \"../../../auto-lang/crates/abi\", optional = true }",
        "ace-a2x-core = { path = \"../../../auto-lang/crates/a2x-core\", optional = true }",
        "ace-a2x-rust = { path = \"../../../auto-lang/crates/a2x-rust\", optional = true }",
        "ace-source-query = { path = \"../../../auto-lang/crates/source-query\", optional = true }",
        "ace-syntax-runtime = { path = \"../../../auto-lang/crates/syntax-runtime\", optional = true }",
        "ace-foreign-contract = { path = \"../../../auto-lang/crates/foreign-contract\", optional = true }",
        "agp = { path = \"../autographics-prototype\", optional = true }",
        "autographics-auto-driver = { path = \"../autographics-auto-driver\", optional = true }",
    ],
    strip_dev_deps: &[
        "ace-av = { path = \"../../../auto-lang/crates/av\" }",
        "ace-native = { path = \"../../../auto-lang/crates/native\" }",
    ],
    // PLAN-018 T-04：ui-iced 拍平后 runtime 的 autodown feature 定义为
    // `["dep:autodown-core"]`（原 `["ui-iced", "dep:autodown-core"]`）——
    // 剥除 autodown-core 路径行后转发引用须同步摘除（保留 feature 名）。
    feature_rewrites: &[
        ("autodown = [\"dep:autodown-core\"]", "autodown = []"),
        (
            "ace-bridge = [\"dep:ace-av\", \"dep:auto-lang-ace-host\", \"dep:ace-abi\", \"dep:ace-a2x-core\", \"dep:ace-a2x-rust\", \"dep:ace-source-query\", \"dep:ace-syntax-runtime\", \"dep:ace-foreign-contract\", \"dep:ace-core\", \"dep:ace-av-core\", \"dep:ace-native\", \"dep:ace-a2x-ts\", \"dep:ase-m0\", \"dep:libloading\", \"dep:auto-web\", \"autodown\"]",
            "ace-bridge = []",
        ),
        (
            "age-renderqueue = [\"dep:agp\", \"dep:autographics-auto-driver\", \"dep:glam\", \"dep:winit\", \"dep:iced_wgpu\"]",
            "age-renderqueue = [\"dep:glam\", \"dep:winit\", \"dep:iced_wgpu\"]",
        ),
    ],
    installed_rewrites: &[],
    dep_rewrites: &[],
    path_rewrites: &[
        ("../../../auto-lang/crates/", "../"),
        ("../../../auto-web/crates/", "../"),
    ],
};

// The ACE installer already normalizes paths and projects AGE's absent
// graphics crates. Independently strip the checked bridge from the native
// Rust application bundle, whose compiled UI uses the normal renderer.
const PROJECTION_ACE_SDK_UI_RUNTIME: DeliveryProjectionSpec = DeliveryProjectionSpec {
    strip_deps: &[
        "autodown-core = { path = \"../../auto-down/autodown/packages/engine/rust\", optional = true }",
        "ace-av = { path = \"../av\", optional = true }",
        "ace-av-core = { path = \"../av-core\", optional = true }",
        "ase-m0 = { path = \"../../experimental/ase-m0\", optional = true }",
        "ace-core = { path = \"../core\", optional = true }",
        "ace-native = { path = \"../native\", optional = true }",
        "ace-a2x-ts = { path = \"../a2x-ts\", optional = true }",
        "auto-lang-ace-host = { path = \"../auto-lang-ace-host\", optional = true }",
        "ace-abi = { path = \"../abi\", optional = true }",
        "ace-a2x-core = { path = \"../a2x-core\", optional = true }",
        "ace-a2x-rust = { path = \"../a2x-rust\", optional = true }",
        "ace-source-query = { path = \"../source-query\", optional = true }",
        "ace-syntax-runtime = { path = \"../syntax-runtime\", optional = true }",
        "ace-foreign-contract = { path = \"../foreign-contract\", optional = true }",
    ],
    strip_dev_deps: &[
        "ace-av = { path = \"../av\" }",
        "ace-native = { path = \"../native\" }",
    ],
    feature_rewrites: &[
        PROJECTION_AUTO_UI_RUNTIME.feature_rewrites[0],
        PROJECTION_AUTO_UI_RUNTIME.feature_rewrites[1],
    ],
    ..PROJECTION_AUTO_UI_RUNTIME
};

// The checked producer keeps bridge dependencies optional and rewrites
// their paths into the bundle. The SDK has already normalized those paths.
const CHECKED_RUNTIME: DeliveryProjectionSpec = DeliveryProjectionSpec {
    strip_deps: &[
        "agp = { path = \"../autographics-prototype\", optional = true }",
        "autographics-auto-driver = { path = \"../autographics-auto-driver\", optional = true }",
    ],
    feature_rewrites: &[PROJECTION_AUTO_UI_RUNTIME.feature_rewrites[2]],
    path_rewrites: &[
        ("../../../auto-lang/crates/", "../"),
        ("../../../auto-web/crates/", "../"),
        ("../../../auto-lang/experimental/", "../../experimental/"),
        ("../../../auto-down/", "../../auto-down/"),
    ],
    ..PROJECTION_AUTO_UI_RUNTIME
};

const CHECKED_SDK_RUNTIME: DeliveryProjectionSpec = DeliveryProjectionSpec {
    strip_deps: &[],
    feature_rewrites: &[],
    ..PROJECTION_ACE_SDK_UI_RUNTIME
};

// Cargo lockfile resolution includes member dev-dependencies. The external
// language backend test runners are outside the application delivery.
const PROJECTION_AV_TEST_DEPS: DeliveryProjectionSpec = DeliveryProjectionSpec {
    strip_dev_deps: &[
        "ace-a2x-store = { path = \"../a2x-store\" }",
        "ace-a2x-c = { path = \"../a2x-c\" }",
        "ace-a2x-python = { path = \"../a2x-python\" }",
        "ace-a2x-ts = { path = \"../a2x-ts\" }",
        "ace-native = { path = \"../native\" }",
    ],
    ..PROJECTION_AUTO_UI_CRATE
};

const PROJECTION_AV_WORKER_TEST: DeliveryProjectionSpec = DeliveryProjectionSpec {
    strip_dev_deps: &["ace-a2x-worker = { path = \"../a2x-worker\" }"],
    ..PROJECTION_AUTO_UI_CRATE
};

/// PLAN-831 T-06 起 UI 仓侧受管 crate 的通用投影：跨仓语言基础 path 前缀
/// 改写为交付根包内兄弟形态（runtime 另有 autodown 剥除 spec 覆盖）。
/// PLAN-901 r2/§5.5：补 web 仓前缀（auto-ui-tools 硬依赖 auto-web）。
/// auto-ui-tools 的 autodown feature 请求剥除另见 PROJECTION_AUTO_UI_TOOLS。
const PROJECTION_AUTO_UI_CRATE: DeliveryProjectionSpec = DeliveryProjectionSpec {
    strip_deps: &[],
    strip_dev_deps: &[],
    feature_rewrites: &[],
    installed_rewrites: &[],
    dep_rewrites: &[],
    path_rewrites: &[
        ("../../../auto-lang/crates/", "../"),
        ("../../../auto-web/crates/", "../"),
    ],
};

/// PLAN-980 RUST（AXR0 驱动发现）：auto-ui-compiler 专用投影——在通用 UI
/// crate 投影之上剥除 dev-only 的 ace-core 跨仓依赖（DIALECT 批的
/// ui_domain_validation 消费面；交付闭包不含测试，`experimental/ace` 树不随
/// 包 vendored，该 path 越根必须在投影段剥除——原为交付生成具名拒的根因）。
const PROJECTION_AUTO_UI_COMPILER: DeliveryProjectionSpec = DeliveryProjectionSpec {
    strip_deps: &[],
    strip_dev_deps: &["ace-core = { path = \"../../../auto-lang/crates/core\" }"],
    feature_rewrites: &[],
    installed_rewrites: &[],
    dep_rewrites: &[],
    path_rewrites: &[
        ("../../../auto-lang/crates/", "../"),
        ("../../../auto-web/crates/", "../"),
    ],
};

const PROJECTION_ACE_SDK_UI_COMPILER: DeliveryProjectionSpec = DeliveryProjectionSpec {
    strip_dev_deps: &["ace-core = { path = \"../core\" }"],
    ..PROJECTION_AUTO_UI_COMPILER
};

/// PLAN-930 T-04：auto-ui-tools 专用投影（在通用 PROJECTION_AUTO_UI_CRATE
/// 之上增依赖行改写）——tools 对 runtime 的 `features=["autodown"]` 请求在
/// 交付投影后失效（runtime 投影已把 autodown 剥为空 feature，bundle 内
/// 重开即复编 cfg 模块并 E0433——036 V05a 根因）；依赖行改写剥除该 feature
/// 请求，文档引擎回退普通编辑器面（与 runtime 不进 SDK 的既有投影语义
/// 一致）。原形恰一行、投影形恰一行（幂等），漂移判红。
const PROJECTION_AUTO_UI_TOOLS: DeliveryProjectionSpec = DeliveryProjectionSpec {
    strip_deps: &[],
    strip_dev_deps: &[],
    // Native Rust source bundles strip the checked desktop bridge above.
    // Keep the full SDK default untouched outside the bundle.
    feature_rewrites: &[(r#"default = ["ace-vue"]"#, "default = []")],
    installed_rewrites: &[],
    dep_rewrites: &[(
        "auto-ui-runtime = { path = \"../auto-ui-runtime\", features = [\"autodown\"] }",
        "auto-ui-runtime = { path = \"../auto-ui-runtime\" }",
    )],
    path_rewrites: &[
        ("../../../auto-lang/crates/", "../"),
        ("../../../auto-web/crates/", "../"),
    ],
};

const CHECKED_TOOLS: DeliveryProjectionSpec = DeliveryProjectionSpec {
    feature_rewrites: &[],
    dep_rewrites: &[],
    ..PROJECTION_AUTO_UI_TOOLS
};

/// PLAN-901 r2/§5.5：auto-api-gen 投影——语言基础 path 已是包内兄弟形
/// （`../auto-generation-core` 等），仅 auto-web 跨仓前缀需改写。
const PROJECTION_AUTO_API_GEN: DeliveryProjectionSpec = DeliveryProjectionSpec {
    strip_deps: &[],
    strip_dev_deps: &[],
    feature_rewrites: &[],
    installed_rewrites: &[],
    dep_rewrites: &[],
    path_rewrites: &[("../../../auto-web/crates/", "../")],
};

/// PLAN-901 r2/§5.5：web 仓侧受管 crate 的通用投影：跨仓语言基础 path
/// 前缀改写为交付根包内兄弟形态；`../auto-web-contract` 兄弟形在交付根
/// 同构（web 仓与交付根 crates/ 布局一致），零改写。
const PROJECTION_AUTO_WEB: DeliveryProjectionSpec = DeliveryProjectionSpec {
    strip_deps: &[],
    strip_dev_deps: &[],
    feature_rewrites: &[],
    installed_rewrites: &[],
    dep_rewrites: &[],
    path_rewrites: &[("../../../auto-lang/crates/", "../")],
};

/// 历史漂移家族（779/785 记录的 fresh-lock 失败面：wgpu-hal 宏边界 E0277
/// 源于图形栈新补丁流入）：交付应用清单按 producer 已验证的应用锁
/// （examples/rust-workspace/Cargo.lock）钉扎单版本槽成员。iced_widget 不
/// 入列（patch 单源控制）；多版本槽成员（如 windows/windows-core 三槽并存）
/// 无法以清单直依赖钉扎（TOML 单键），由冻结锁控制并显式登记。
pub const DELIVERY_PIN_FAMILY: [&str; 14] = [
    "iced",
    "iced_core",
    "iced_futures",
    "iced_graphics",
    "iced_renderer",
    "iced_runtime",
    "iced_tiny_skia",
    "iced_wgpu",
    "wgpu",
    "wgpu-core",
    "wgpu-hal",
    "wgpu-types",
    // 多槽恒定成员（0.57/0.58/0.62 三槽并存）：清单无法对同名多槽包重复
    // 声明直依赖——永不进 pins，恒落 pins_multi_slot_lock_frozen 披露。
    "windows",
    "windows-core",
];

/// 交付目录拷贝时跳过的目录名（与 auto-lang build.rs 哈希漫步的跳过面同源：
/// 构建闭包不含这三类产物）。
const DELIVERY_COPY_SKIP_DIRS: [&str; 3] = ["target", ".git", "node_modules"];

/// 受管文件记录（delivery-manifest.json 的 crates/root_inputs/resources 条目）。
#[derive(Clone)]
struct DeliveryFileRecord {
    rel: String,
    bytes: u64,
    blake3: String,
}

/// 单个受管目录（crate/patch/资源树）的拷贝结果。
struct DeliveryCopiedDir {
    records: Vec<DeliveryFileRecord>,
    digest: String,
}

/// 递归拷贝 `src` → `dst`，跳过 `skip` 命名的目录；返回逐文件记录与目录
/// digest（对排序后的 "rel\0len\nblake3\n" 清单再 blake3——目录身份与机器/
/// 检出无关）。
fn delivery_copy_dir(src: &Path, dst: &Path, skip: &[&str]) -> AutoResult<DeliveryCopiedDir> {
    let mut records: Vec<DeliveryFileRecord> = Vec::new();
    fn walk(
        src: &Path,
        dst: &Path,
        rel: &str,
        skip: &[&str],
        records: &mut Vec<DeliveryFileRecord>,
    ) -> std::io::Result<()> {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            let path = entry.path();
            let child_rel = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if path.is_dir() {
                if skip.contains(&name.as_str()) {
                    continue;
                }
                walk(&path, &dst.join(&name), &child_rel, skip, records)?;
            } else {
                let content = fs::read(&path)?;
                fs::write(dst.join(&name), &content)?;
                records.push(DeliveryFileRecord {
                    rel: child_rel,
                    bytes: content.len() as u64,
                    blake3: blake3::hash(&content).to_hex().to_string(),
                });
            }
        }
        Ok(())
    }
    walk(src, dst, "", skip, &mut records)
        .map_err(|e| format!("delivery: 拷贝 {} 失败: {e}", src.display()))?;
    records.sort_by(|a, b| a.rel.cmp(&b.rel));
    let digest = delivery_dir_digest(&records);
    Ok(DeliveryCopiedDir { records, digest })
}

/// 目录 digest：对排序后逐文件 "rel\0len\nblake3\n" 串接再 blake3。
fn delivery_dir_digest(records: &[DeliveryFileRecord]) -> String {
    let mut acc = String::new();
    for r in records {
        acc.push_str(&r.rel);
        acc.push('\0');
        acc.push_str(&r.bytes.to_string());
        acc.push('\n');
        acc.push_str(&r.blake3);
        acc.push('\n');
    }
    blake3::hash(acc.as_bytes()).to_hex().to_string()
}

/// 交付模式 producer 源根解析序（仅用于定位**待拷贝源**，解析结果不进入
/// 生成物）：AUTO_DELIVERY_SOURCE_ROOT → AUTO_LANG_ROOT → **CLI 可执行
/// 文件邻接 sdk/**（PLAN-816 B-R4-07：安装形态默认接线——安装目录随附
/// SDK 闭包（双二进制+sdk/ 布局，install-manifest），生产链不借实施树；
/// 显式 env 覆盖保持开发优先）→ CWD 仓库漫步（既有 find_lang_repo_root，
/// 兄弟/主检出）→ 编译期 CARGO_MANIFEST_DIR 上溯。候选必须含
/// crates/auto-lang 与根 Cargo.toml，否则受管判红。
fn delivery_producer_root() -> AutoResult<PathBuf> {
    let valid = |p: &Path| {
        p.join("Cargo.toml").is_file()
            && (p.join("crates/auto-host-runtime/Cargo.toml").is_file()
                || p.join("crates/auto-lang").is_dir())
    };
    // A caller-supplied root is authoritative: do not silently replace it with
    // an installed or ambient checkout when it is absent or malformed.
    for key in ["AUTO_DELIVERY_SOURCE_ROOT", "AUTO_LANG_ROOT"] {
        if let Some(value) = std::env::var_os(key) {
            let root = PathBuf::from(value);
            if valid(&root) {
                if auto_api_gen::source_owner::is_managed_sdk(&root) {
                    auto_api_gen::source_owner::validate_installed_language_source(&root)?;
                }
                return Ok(root);
            }
            return Err(format!("delivery: producer 显式 {key} 无效: {}", root.display()).into());
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sdk = dir.join("sdk");
            if sdk.exists() || dir.join("install-manifest.json").exists() {
                auto_api_gen::source_owner::validate_installed_language_source(&sdk)?;
                if valid(&sdk) {
                    return Ok(sdk);
                }
                return Err(format!("delivery: producer 安装 SDK 无效: {}", sdk.display()).into());
            }
        }
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Some(root) = find_lang_repo_root(&cwd) {
        candidates.push(root);
    }
    if let Some(root) = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
    {
        candidates.push(root.to_path_buf());
    }
    candidates.into_iter().find(|root| valid(root)).ok_or_else(||
        "delivery: producer 源根未解析（缺少语言宿主或根 Cargo.toml；可用 AUTO_DELIVERY_SOURCE_ROOT 指定）".into())
}

#[cfg(test)]
use auto_api_gen::source_owner::installed_ui_source as delivery_installed_ui_source;
use auto_api_gen::source_owner::ui_crate_source as delivery_crate_source;

/// producer git 身份（best-effort：非 git 检出记录 null）。
fn delivery_git_identity(root: &Path) -> (Option<String>, bool) {
    let run = |args: &[&str]| -> Option<String> {
        std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let head = run(&["rev-parse", "HEAD"]).filter(|s| !s.is_empty());
    let dirty = run(&["status", "--porcelain"])
        .map(|s| !s.is_empty())
        .unwrap_or(false);
    (head, dirty)
}

/// producer ui_gen 指纹（与 auto-ui-compiler build.rs 的
/// AUTO_UI_GEN_FINGERPRINT 同文件集：crates/auto-ui-compiler/src/ui_gen/**
/// ——PLAN-814 T-03 迁移后单源所在；blake3 over 排序 rel+内容，本指纹为
/// 交付 manifest 的 producer 身份戳，算法独立于 build.rs 的 FNV 门）。
fn delivery_ui_gen_fingerprint(copied_compiler: &Path) -> AutoResult<String> {
    // Fingerprint the verified staged copy, not a producer that may change
    // after copying and before the delivery receipt is written.
    let dir = copied_compiler.join("src").join("ui_gen");
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, Vec<u8>)>) {
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let child_rel = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let path = entry.path();
            if path.is_dir() {
                walk(&path, &child_rel, out);
            } else if let Ok(content) = fs::read(&path) {
                out.push((child_rel, content));
            }
        }
    }
    walk(&dir, "", &mut entries);
    if entries.is_empty() {
        return Err("delivery: producer ui_gen 源目录为空（源根可疑）".into());
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut acc = Vec::new();
    for (rel, content) in &entries {
        acc.extend_from_slice(rel.as_bytes());
        acc.push(0);
        acc.extend_from_slice(&(content.len() as u64).to_le_bytes());
        acc.push(0xFF);
        acc.extend_from_slice(content);
    }
    Ok(blake3::hash(&acc).to_hex().to_string())
}

/// 文本抽取根 manifest 的一个 `[section]`（头行到下一个顶层 `[` 前，字节
/// 原样——表副本与 producer 逐字节同源）。
fn delivery_extract_toml_section(root_manifest: &str, header: &str) -> AutoResult<String> {
    let mut out: Option<String> = None;
    let mut capturing = false;
    for line in root_manifest.lines() {
        if capturing {
            if line.starts_with('[') {
                break;
            }
            out.as_mut().unwrap().push_str(line);
            out.as_mut().unwrap().push('\n');
        } else if line.trim() == header {
            out = Some(format!("{header}\n"));
            capturing = true;
        }
    }
    out.ok_or_else(|| format!("delivery: producer 根 manifest 缺 {header} 段").into())
}

/// 从 producer 应用锁（examples/rust-workspace/Cargo.lock）提取
/// `[[package]]` name→versions。
fn delivery_lock_versions(lock_text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut name: Option<String> = None;
    for line in lock_text.lines() {
        let t = line.trim();
        if t.starts_with("[[package]]") {
            name = None;
        } else if let Some(v) = t.strip_prefix("name = ") {
            name = Some(v.trim_matches('"').to_string());
        } else if let Some(v) = t.strip_prefix("version = ") {
            if let Some(n) = &name {
                out.push((n.clone(), v.trim_matches('"').to_string()));
                name = None;
            }
        }
    }
    out
}

/// 交付 pin 集：单版本槽家族成员 → `=ver` 精确钉（直依赖边，仅约束解析
/// 不增 feature）；多版本槽成员 → 显式登记为"冻结锁控制"（清单无法对同
/// 名多槽包重复声明直依赖）。
fn delivery_pins(
    producer_root: &Path,
    ui_root: Option<&Path>,
    receipt: Option<&auto_api_gen::source_owner::InstalledSdkReceipt>,
) -> AutoResult<(Vec<(String, String)>, Vec<String>)> {
    // 根 Cargo.lock（本地实际输入——Cargo.lock 整体被 .gitignore 忽略、
    // examples/rust-workspace/ 同样不保证在位；消费其内容并以 SHA-256
    // 记入 manifest 绑定身份，图形栈版本与应用锁经比对一致）。
    let lock_path = producer_root.join("Cargo.lock");
    let lock_text = fs::read_to_string(&lock_path).map_err(|e| {
        format!(
            "delivery: producer 应用锁不可读（{}）: {e}",
            lock_path.display()
        )
    })?;
    if let Some(receipt) = receipt {
        receipt.verify_bytes("Cargo.lock", lock_text.as_bytes())?;
    }
    let mut versions = delivery_lock_versions(&lock_text);
    // PLAN-900 T-04：图形栈（iced/wgpu/windows 族）的闭包 owner 是
    // auto-ui 仓——producer（auto-lang 仓）工作区去 UI 后其应用锁不再
    // 携带这些版本。UI owner 锁（ui_root/Cargo.lock，交付 vendoring 的
    // 同一检出）并入 pin 槽位来源：语言面锁无可读时语义不变；图形族
    // 版本以 UI owner 锁为准与交付闭包一致。
    if let Some(ui_root) = ui_root {
        let ui_lock = ui_root.join("Cargo.lock");
        if let Ok(ui_text) = fs::read_to_string(&ui_lock) {
            versions.extend(delivery_lock_versions(&ui_text));
        }
    }
    let mut pins = Vec::new();
    let mut multi_slot = Vec::new();
    for fam in DELIVERY_PIN_FAMILY {
        let mut slots: Vec<String> = versions
            .iter()
            .filter(|(n, _)| n == fam)
            .map(|(_, v)| v.clone())
            .collect();
        slots.sort();
        slots.dedup();
        match slots.len() {
            0 => {}
            1 => pins.push((fam.to_string(), format!("={}", slots[0]))),
            _ => multi_slot.push(fam.to_string()),
        }
    }
    if pins.is_empty() {
        return Err("delivery: pin 家族在 producer/UI owner 应用锁中零命中（锁可疑）".into());
    }
    Ok((pins, multi_slot))
}

/// 交付根 workspace manifest（消费根 patch 就位于此，不写在依赖包内）。
/// PLAN-036 T-03：交付根内主题快照的文件枚举（rel, bytes）——披露计数用。
fn walk_theme_files(root: &Path) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(meta) = entry.metadata() {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, meta.len()));
            }
        }
    }
    out.sort();
    out
}

/// PLAN-1003 复审 R1（F-1003-R1-03）：交付清单记录交付根**静态携带**的策略
/// （即根 manifest 内的策略块），不记录生成期环境合成的标签——消费侧不继承
/// 生成器环境，`c+user:…` 会把纯 C 包误标为覆盖臂。生成期存在的 cargo 原生
/// 局部覆盖单列为 `generation_env_override_not_carried`（审计用，未随包）。
fn delivery_debug_policy_record(
    selection: &auto_api_gen::generated_build::DebugPolicySelection,
) -> serde_json::Value {
    let source = if selection.user_partial_env().is_some() {
        // 策略本身来自受管缺省；局部覆盖只作用于生成器进程的 cargo。
        "managed-default"
    } else {
        selection.source.as_str()
    };
    serde_json::json!({
        "label": selection.policy.as_str(),
        "source": source,
        "generation_env_override_not_carried": selection.user_partial_env(),
    })
}

fn generate_delivery_root_manifest(
    producer_root: &Path,
    app_member: &str,
    receipt: Option<&auto_api_gen::source_owner::InstalledSdkReceipt>,
    debug_policy: auto_api_gen::generated_build::DebugPolicy,
) -> AutoResult<String> {
    let root_manifest = fs::read_to_string(producer_root.join("Cargo.toml"))
        .map_err(|e| format!("delivery: producer 根 manifest 不可读: {e}"))?;
    if let Some(receipt) = receipt {
        receipt.verify_bytes("Cargo.toml", root_manifest.as_bytes())?;
    }
    let ws_deps = delivery_extract_toml_section(&root_manifest, "[workspace.dependencies]")?;
    // PLAN-1003：交付根消费生成核心单一受管调试策略定义（默认C），不再
    // 抄取 producer 工具根自身的 `[profile.dev]`——旧抄取只带出根表、
    // 丢 `[profile.dev.package."*"]`，registry 依赖仍留 line-tables。此处
    // 成员=app+受管闭包 vendored crates（line-tables-only），非成员=registry
    // 依赖（debug=false）——按实际成员集生效；块随包静态携带（可搬动，
    // 消费侧不读环境）。`full` 时仅 marker 注释（纯 cargo 默认 dev 全量）。
    let profile_dev = auto_api_gen::generated_build::managed_profile_toml(debug_policy)
        .trim()
        .to_string();
    // PLAN-901 r2/§5.5：交付闭包含 web owner crate（PLAN-906 后仅
    // auto-web 以 version/edition/license.workspace 继承；合同包已迁语言
    // 仓、显式字段）——组内 web 根 [workspace.package] 表字节副本随根发行；
    // 语言成员不继承、不受影响。
    // fixture/独立 producer 无组内 web 根时省略（交付 E2E 须能解析 web 继承）。
    let ws_package = if receipt.is_some() {
        delivery_extract_toml_section(&root_manifest, "[workspace.package]")?
    } else {
        producer_root
            .parent()
            .and_then(|parent| fs::read_to_string(parent.join("auto-web/Cargo.toml")).ok())
            .and_then(|text| delivery_extract_toml_section(&text, "[workspace.package]").ok())
            .unwrap_or_default()
    };
    let ws_package_block = if ws_package.is_empty() {
        String::new()
    } else {
        format!(
            "# web owner 包表（PLAN-901 r2/§5.5，web 根字节副本——交付闭包\n# web crate 继承解析面）。\n{ws_package}\n"
        )
    };
    let mut members: Vec<String> = Vec::new();
    members.push(format!("    \"app\""));
    for c in delivery_crates(receipt) {
        members.push(format!("    \"crates/{c}\""));
    }
    let members_toml = members.join(",\n");
    // PLAN-901（T-04b 实际消费验证发现）：仓根级冻结快照树（如 vendor/
    // autodown-test-parser）是独立 Cargo workspace 根——producer 根对其
    // [workspace] exclude 同款排除，否则交付根 fresh 解析判
    // "multiple workspace roots" 红。随 DELIVERY_VENDOR_TREES 派生。
    let excludes: Vec<String> = DELIVERY_VENDOR_TREES
        .iter()
        .map(|(_, dst)| *dst)
        .chain(checked_tool_trees())
        .map(|dst| format!("    \"{dst}\""))
        .collect();
    let exclude_block = if excludes.is_empty() {
        String::new()
    } else {
        format!(
            "# 仓根级冻结快照树随包但独立解析（producer 根同款 exclude——\n# 嵌套 workspace 根不得入本工作区，否则 fresh 解析红）。\nexclude = [\n{}\n]\n\n",
            excludes.join(",\n")
        )
    };
    Ok(format!(
        r#"# PLAN-792 受管交付根（显式可搬动交付模式——生成物，勿手改）。
# 镜像生产仓布局：members 含应用与受管源码闭包（[workspace.dependencies]
# 表为 producer 根表逐字节副本）；plain `cargo build` 只建 app。
[workspace]
members = [
{members_toml}
]
default-members = ["{app_member}"]
resolver = "2"

{exclude_block}{ws_package_block}{ws_deps}
{profile_dev}
# 顶层 patch（PLAN-043 走查 2026-09-25）：iced_widget 本地补丁随包发行——
# patch 写在消费根，不写在依赖包内；删此段则 --locked 重放确定性红。
[patch.crates-io]
iced_widget = {{ path = "crates/patches/iced_widget" }}
"#
    ))
}

/// 交付应用 manifest：自包含（无 workspace 继承）——语言 crate 以受管本地
/// source bundle 相对路径解析；registry 依赖规格与开发模式
/// generate_cargo_toml 同源同规格。
fn generate_delivery_app_manifest(
    project_name: &str,
    project_dir: &Path,
    pins: &[(String, String)],
    src_: &PacSource,
) -> String {
    let snake_name = to_snake_case(project_name);
    // Delivery keeps the historical manifest semantics: an explicit pac
    // exe_name declares the bin; otherwise the default package bin applies.
    let bin_block = src_
        .exe_name(&project_dir.join("pac.at"))
        .map(|exe| {
            format!(
                "
[[bin]]
name = \"{exe}\"
path = \"src/main.rs\"
"
            )
        })
        .unwrap_or_default();
    // 与基础依赖同名的 pin（如 iced——TOML 单键不可重复声明）直接并入基础
    // 行用精确版本；pin 块只列其余家族成员。
    const BASE_KEYS: [&str; 9] = [
        "serde_json",
        "serde",
        "once_cell",
        "reqwest",
        "tungstenite",
        "lazy_static",
        "tokio",
        "iced",
        "auto-lang",
    ];
    let pin_of = |n: &str| pins.iter().find(|(pn, _)| pn == n).map(|(_, v)| v.clone());
    let iced_ver = pin_of("iced").unwrap_or_else(|| "0.14".to_string());
    let pin_lines: Vec<String> = pins
        .iter()
        .filter(|(n, _)| !BASE_KEYS.contains(&n.as_str()))
        .map(|(n, v)| format!("{n} = {{ version = \"{v}\", default-features = false }}"))
        .collect();
    let pin_block = if pin_lines.is_empty() {
        String::new()
    } else {
        format!(
            "# PLAN-792 drift pins（779/785 fresh-lock 失败家族；来源 = producer\n# 根 Cargo.lock 已验证版本，default-features=false 仅约束解析不增\n# feature 面；iced 等与基础依赖同名者并入基础行精确版本）。\n{}\n",
            pin_lines.join("\n")
        )
    };
    format!(
        r#"# PLAN-792 交付应用 member（生成物）——自包含清单：不继承 workspace、
# 不隐式搜索开发主检出/编译期 CARGO_MANIFEST_DIR；所有本地 path 依赖均在
# 交付根内。
[package]
name = "{snake_name}"
version = "0.1.0"
edition = "2021"
{bin_block}
[features]
ui-iced = ["auto-ui-runtime/ui-iced"]
default = ["ui-iced"]

[dependencies]
# PLAN-814 T-05 canonical 双直依赖（import_policy.rs；PLAN-815 T-07 子批2
# 接线）：交付 app 的生成组件只 import `auto_ui_runtime::ui`/
# `auto_lang_core`——直接依赖同交付根内两包（闭包成员 814 T-02/T-03 已
# 随包；缺此两行则 fresh/locked 真实构建 E0433，792 driver V01 在案）。
# auto-ui-runtime default 含 ui-iced，无需 feature 转发。
auto-ui-runtime = {{ path = "../crates/auto-ui-runtime" }}
auto-host-runtime = {{ path = "../crates/auto-host-runtime" }}
# PLAN-811：viewer 桥函数直接消费媒体基础公开入口（同交付根内源闭包）。
auto-media-core = {{ path = "../crates/auto-media-core" }}
serde_json = "1"
# PLAN-039 T-13（E-D5-A）：back `pub type` struct 发射的 serde derive 依赖。
serde = {{ version = "1", features = ["derive"] }}
# PLAN-018:a2r 全局 List 字面量(非 const 初始化)走 once_cell::Lazy 形态
# (trans/rust.rs global_lazy_used;api_gen.rs db 路径同款先例)。
once_cell = "1"
reqwest = {{ version = "0.12", features = ["blocking", "json", "multipart", "cookies", "gzip", "brotli"] }}
tungstenite = {{ version = "0.24", features = ["native-tls"] }}
lazy_static = "1"
tokio = {{ version = "1", features = ["rt"] }}
iced = {{ version = "{iced_ver}", features = ["tokio", "advanced"] }}
{pin_block}"#
    )
}

/// pac.at `exe_name` → 显式 `[[bin]]` 块（014；generate_cargo_toml 同源）。
fn pac_bin_block(project_dir: &Path, src_: &PacSource, default_name: &str, id8: &str) -> String {
    let published = src_
        .exe_name(&project_dir.join("pac.at"))
        .unwrap_or_else(|| default_name.to_string());
    // `# published = <name>` is informational; the receipt is authoritative.
    format!(
        "\n[[bin]]\n# published = \"{published}\"\nname = \"{published}-{id8}\"\npath = \"src/main.rs\"\n"
    )
}

/// 投影修剪 vendored auto-lang/Cargo.toml：剥闭包外 optional path 依赖行
///（连带其紧邻上行注释），feature 行改写为无 dep: 引用形态。幂等：已修剪
/// 的清单二次运行零改动。
fn delivery_apply_projection(
    vendored_manifest: &Path,
    spec: &DeliveryProjectionSpec,
) -> AutoResult<Vec<String>> {
    let text = fs::read_to_string(vendored_manifest)
        .map_err(|e| format!("delivery: 读 vendored manifest 失败: {e}"))?;

    // TOML spans identify the owning table and preserve unrelated fields even
    // when they share a name with a projected dependency or feature.
    #[derive(serde::Deserialize, Default)]
    struct ProjectionTables {
        #[serde(default)]
        features: std::collections::BTreeMap<String, toml::Spanned<toml::Value>>,
        #[serde(default)]
        dependencies: std::collections::BTreeMap<String, toml::Spanned<toml::Value>>,
        #[serde(default, rename = "dev-dependencies")]
        dev_dependencies: std::collections::BTreeMap<String, toml::Spanned<toml::Value>>,
    }
    let tables: ProjectionTables =
        toml::from_str(&text).map_err(|e| format!("delivery: producer manifest TOML 无效: {e}"))?;
    let line_index = |item: &toml::Spanned<toml::Value>| {
        text.as_bytes()[..item.span().start]
            .iter()
            .filter(|byte| **byte == b'\n')
            .count()
    };
    let lines: Vec<&str> = text.lines().collect();
    let source_line = |item: &toml::Spanned<toml::Value>| lines[line_index(item)].trim();
    let dependency_items: Vec<_> = spec
        .strip_deps
        .iter()
        .map(|expected| {
            let key = expected
                .split_once('=')
                .map(|(key, _)| key.trim())
                .unwrap_or("");
            tables.dependencies.get(key)
        })
        .collect();
    let dev_dependency_items: Vec<_> = spec
        .strip_dev_deps
        .iter()
        .map(|expected| {
            let key = expected
                .split_once('=')
                .map(|(key, _)| key.trim())
                .unwrap_or("");
            tables.dev_dependencies.get(key)
        })
        .collect();
    let feature_items: Vec<_> = spec
        .feature_rewrites
        .iter()
        .map(|(expected, _)| {
            let key = expected
                .split_once('=')
                .map(|(key, _)| key.trim())
                .unwrap_or("");
            tables.features.get(key)
        })
        .collect();
    let valid_dependencies = dependency_items
        .iter()
        .zip(spec.strip_deps)
        .all(|(item, expected)| item.is_none_or(|item| source_line(item).contains(expected)))
        && dev_dependency_items
            .iter()
            .zip(spec.strip_dev_deps)
            .all(|(item, expected)| item.is_none_or(|item| source_line(item).contains(expected)));
    let all_features = feature_items.iter().all(|item| item.is_some());
    let original = valid_dependencies
        && all_features
        && dependency_items.iter().all(|item| item.is_some())
        && dev_dependency_items.iter().all(|item| item.is_some())
        && feature_items
            .iter()
            .zip(spec.feature_rewrites)
            .all(|(item, (from, _))| item.is_some_and(|item| source_line(item) == *from));
    let installed = valid_dependencies
        && all_features
        && !spec.installed_rewrites.is_empty()
        && spec.installed_rewrites.len() == spec.feature_rewrites.len()
        && dependency_items.iter().all(|item| item.is_none())
        && dev_dependency_items.iter().all(|item| item.is_none())
        && feature_items
            .iter()
            .zip(spec.installed_rewrites)
            .all(|(item, (from, _))| item.is_some_and(|item| source_line(item) == *from));
    let projected = valid_dependencies
        && all_features
        && dependency_items.iter().all(|item| item.is_none())
        && dev_dependency_items.iter().all(|item| item.is_none())
        && feature_items
            .iter()
            .zip(spec.feature_rewrites)
            .all(|(item, (_, to))| item.is_some_and(|item| source_line(item) == *to));
    if !original && !installed && !projected {
        return Err(format!(
            "delivery: producer manifest projection does not match {}",
            vendored_manifest.display()
        )
        .into());
    }

    // PLAN-930 T-04：依赖行改写独立于 strip/feature 三态校验——原形
    // （from 恰一行、to 缺）或投影形（to 恰一行、from 缺）二选一，
    // 缺/双形态=结构漂移判红（幂等重交付只命中投影形零编辑）。
    let dep_line_trimmed: Vec<&str> = lines.iter().map(|l| l.trim()).collect();
    let dep_rewrite_ok = spec.dep_rewrites.iter().all(|(from, to)| {
        let from_hits = dep_line_trimmed.iter().filter(|l| **l == *from).count();
        let to_hits = dep_line_trimmed.iter().filter(|l| **l == *to).count();
        (from_hits == 1 && to_hits == 0) || (from_hits == 0 && to_hits == 1)
    });
    if !dep_rewrite_ok {
        return Err("delivery: 依赖行改写不完整——producer 清单结构漂移，受管判红".into());
    }

    let mut edits = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if original
            && dependency_items
                .iter()
                .chain(dev_dependency_items.iter())
                .flatten()
                .any(|item| line_index(item) == index)
        {
            while out
                .last()
                .map(|l: &String| l.trim().starts_with('#'))
                .unwrap_or(false)
            {
                out.pop();
            }
            edits.push(format!("strip dep: {}", line.trim()));
            continue;
        }
        let mut line = line.to_string();
        let rewrites = if installed {
            spec.installed_rewrites
        } else {
            spec.feature_rewrites
        };
        for (item, &(from, to)) in feature_items.iter().zip(rewrites) {
            if item.is_some_and(|item| line_index(item) == index) && line.trim() == from {
                line = line.replace(from, to);
                edits.push(format!("rewrite feature: {from} -> {to}"));
            }
        }
        for &(from, to) in spec.dep_rewrites {
            if line.trim() == from {
                line = line.replace(from, to);
                edits.push(format!("rewrite dep: {from} -> {to}"));
            }
        }
        out.push(line);
    }
    let joined = out.join("\n");
    let mut joined = if text.ends_with('\n') {
        format!("{joined}\n")
    } else {
        joined
    };
    for &(from, to) in spec.path_rewrites {
        if joined.contains(from) {
            joined = joined.replace(from, to);
            edits.push(format!("rewrite path: {from} -> {to}"));
        }
    }
    if joined != text {
        fs::write(vendored_manifest, &joined)
            .map_err(|e| format!("delivery: 写投影 manifest 失败: {e}"))?;
    }
    Ok(edits)
}

/// 交付根守卫：空目录或既往交付（有 delivery-manifest.json 标记）才允许；
/// 外来非空目录显式拒绝，不覆盖他者内容。（R1-F02：换装语义——不再在
/// 生成前清理既有交付；旧包经 staging 成功后整体换出。）
fn delivery_guard_root(delivery_root: &Path) -> AutoResult<()> {
    if !delivery_root.exists() {
        return Ok(());
    }
    if !delivery_root.is_dir() {
        return Err(format!("delivery: 交付根不是目录：{}", delivery_root.display()).into());
    }
    let marker = delivery_root.join("delivery-manifest.json");
    if marker.is_file() {
        let doc: serde_json::Value = serde_json::from_slice(&fs::read(&marker)?)
            .map_err(|e| format!("delivery: 旧交付清单无效: {e}"))?;
        if doc.get("schema").and_then(|s| s.as_str()) != Some("generated-ui-delivery/1") {
            return Err(format!("delivery: 不支持的旧交付 schema: {}", doc["schema"]).into());
        }
        return Ok(());
    }
    let empty = fs::read_dir(delivery_root)
        .map(|mut it| it.next().is_none())
        .unwrap_or(false);
    if empty {
        return Ok(());
    }
    Err(format!(
        "delivery: 交付根非空且无 delivery-manifest.json（外来目录，拒绝覆盖）：{}",
        delivery_root.display()
    )
    .into())
}

/// R1-F02：producer 输入预检——闭包 crate manifest/patch/根级编译输入/根
/// manifest 与根锁逐项在位检查。任何缺失在触碰旧交付或建 staging 之前
/// 判红（失败保留旧交付字节，满足"失败不切换任何旧生产产物"）。
fn delivery_preflight_producer(
    producer_root: &Path,
    receipt: Option<&auto_api_gen::source_owner::InstalledSdkReceipt>,
) -> AutoResult<PathBuf> {
    // Unmanaged developer roots have no receipt; validate their actual Cargo
    // path graph before creating staging or changing a previous delivery.
    if !auto_api_gen::source_owner::is_managed_sdk(producer_root) {
        auto_api_gen::source_owner::validate_development_dependencies(
            &producer_root.join("crates/auto-lang"),
        )
        .map_err(|err| format!("delivery: producer 预检失败: {err}"))?;
    }
    let mut missing: Vec<String> = Vec::new();
    for c in delivery_crates(receipt) {
        let source = delivery_crate_source(producer_root, c)
            .map_err(|err| format!("delivery: producer 预检失败: {err}"))?;
        if !source.join("Cargo.toml").is_file() {
            missing.push(format!("crates/{c}/Cargo.toml"));
        }
    }
    // PLAN-900 T-04：UI owner 根前置（pin 族并锁来源 + git 身份共用）。
    let ui_crate_source = delivery_crate_source(producer_root, "auto-ui-compiler")
        .map_err(|err| format!("delivery: producer 预检失败: {err}"))?;
    let ui_root = ui_crate_source
        .parent()
        .and_then(Path::parent)
        .ok_or("delivery: producer 预检失败: UI owner 根无效")?
        .to_path_buf();
    // Widget APIs and the UI runtime must come from the same checkout.
    // A language checkout may still contain a pre-split copy of this patch.
    for p in DELIVERY_PATCHES {
        if !ui_root
            .join("crates")
            .join("patches")
            .join(p)
            .join("Cargo.toml")
            .is_file()
        {
            missing.push(format!("crates/patches/{p}/Cargo.toml"));
        }
    }
    for rel in DELIVERY_ROOT_INPUTS {
        if !producer_root.join(rel).is_file() {
            missing.push(rel.to_string());
        }
    }
    for rel in ["Cargo.toml", "Cargo.lock"] {
        if !producer_root.join(rel).is_file() {
            missing.push(rel.to_string());
        }
    }
    if !missing.is_empty() {
        return Err(format!(
            "delivery: producer 预检失败（缺 {} 项输入：{}）——受管判红，既有交付不受影响",
            missing.len(),
            missing.join("、")
        )
        .into());
    }
    Ok(ui_root)
}

/// staging/换出残桩的兄弟路径（与交付根同父同卷——rename 不跨卷）。
fn delivery_sibling_path(delivery_root: &Path, suffix: &str) -> PathBuf {
    let name = delivery_root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("delivery");
    delivery_root
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!(".{name}.{suffix}"))
}

/// staging 目录内置属主标记（R2-F01：唯一名之外的归属证明——含此标记
/// 的目录方可被生成器删除）。
const DELIVERY_STAGING_MARKER: &str = ".delivery-staging.marker";

/// R3-F01：换出事务标记——backup 目录由本次换出创建后立即写入；陈残 GC
/// 仅回收同时具备本标记与 delivery-manifest.json 的既往残桩（可验证的
/// 事务身份，而非"任何交付包都有的清单文件名"）。
const DELIVERY_SWAP_MARKER: &str = ".delivery-swap.marker";

/// R2-F01：本次运行独占的 staging 路径（pid+纳秒唯一名——绝不复用固定
/// 名，也就绝不凭名字触碰同级外来目录）。若唯一名意外命中已存目录：
/// 含属主标记（既往崩溃残留）才清理，否则判红拒绝。
fn delivery_new_staging(delivery_root: &Path) -> AutoResult<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staging = delivery_sibling_path(
        delivery_root,
        &format!("delivery-staging-{}-{nanos}", std::process::id()),
    );
    if staging.exists() {
        if staging.join(DELIVERY_STAGING_MARKER).is_file() {
            fs::remove_dir_all(&staging).map_err(|e| {
                format!(
                    "delivery: 清理同号 staging 残留失败（{}）: {e}",
                    staging.display()
                )
            })?;
        } else {
            return Err(format!(
                "delivery: staging 唯一名意外命中外来目录（{}）——拒绝触碰",
                staging.display()
            )
            .into());
        }
    }
    Ok(staging)
}

/// R2-F01：staging 属主守卫——本次运行创建的 staging 在任何失败/提前返回
/// 路径上都被清理（只可能删到本次独占名）；成功换装后路径已不存在，Drop
/// 为 no-op。
struct StagingGuard(PathBuf);
impl Drop for StagingGuard {
    fn drop(&mut self) {
        if self.0.is_dir() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// R1-F02：换装——staging 全部生成且校验成功后整体替换旧交付。
/// 旧包先换出到 backup 位，新包换入；换入失败回滚旧包后显式 Err（staging
/// 保留供诊断）。backup 清理失败只告警（新包已生效、旧包完整残留非混合态）。
/// R3-F01：backup 用**本次操作独占的唯一名**（pid+ns），换出后立刻写入
/// 换出事务标记——清理只作用于本次换出创建的路径；**任何既存目录（含
/// 带合法 delivery-manifest.json 的其他应用交付包）都不被认领/删除**。
/// 陈残 GC 只回收同时具备换出标记+清单的既往残桩（可验证的事务身份）。
fn delivery_swap_in(staging: &Path, delivery_root: &Path) -> AutoResult<()> {
    if !delivery_root.exists() {
        fs::rename(staging, delivery_root).map_err(|e| format!("delivery: 交付根落位失败: {e}"))?;
        return Ok(());
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let trash = delivery_sibling_path(
        delivery_root,
        &format!("delivery-old-{}-{nanos}", std::process::id()),
    );
    if trash.exists() {
        // 唯一名意外命中既存目录（外来）——拒绝触碰，不删不覆盖。
        return Err(format!(
            "delivery: backup 唯一名意外命中外来目录（{}）——拒绝删除/覆盖；可手动移开后重试",
            trash.display()
        )
        .into());
    }
    fs::rename(delivery_root, &trash)
        .map_err(|e| format!("delivery: 旧交付换出失败（旧包未动）: {e}"))?;
    // 换出事务标记：该目录自此可证明为本线换出残桩（GC 依据；回滚时移除
    // 以免污染恢复后的旧包）。
    let marker = trash.join(DELIVERY_SWAP_MARKER);
    if let Err(e) = fs::write(&marker, format!("pid={}\n", std::process::id())) {
        let _ = fs::rename(&trash, delivery_root);
        return Err(format!("delivery: 写换出标记失败（旧包已回滚）: {e}").into());
    }
    match fs::rename(staging, delivery_root) {
        Ok(()) => {}
        Err(e) => {
            let _ = fs::remove_file(&marker);
            if fs::rename(&trash, delivery_root).is_ok() {
                return Err(format!(
                    "delivery: 新交付换入失败（旧包已回滚原位；staging 保留供诊断）: {e}"
                )
                .into());
            }
            return Err(format!(
                "delivery: 新交付换入且回滚失败（旧包在 {}，staging 保留）: {e}",
                trash.display()
            )
            .into());
        }
    }
    if let Err(e) = fs::remove_dir_all(&trash) {
        eprintln!(
            "⚠ delivery: 旧交付清理失败（新包已生效；旧包完整残留于 {}，带换出标记可被后续 GC）: {e}",
            trash.display()
        );
    }
    Ok(())
}

/// R3-F01/R4-F01：既往换出残桩 GC——仅在**成功替代产物已在交付根落位**
/// （`delivery_root` 含 delivery-manifest.json）时，回收同时具备换出事务
/// 标记与受支持版本清单的 `.{name}.delivery-old-*` 目录。
///
/// 换出事务标记只证明「本线曾把旧根换出」，**不证明新包已成功提交**；
/// 根缺失/未完成时备份可能是唯一旧包（待恢复态），绝不可回收。清单+标记
/// 双条件仍必要（排除无标记外来目录），但不再是充分条件。
fn delivery_supported_manifest(root: &Path) -> bool {
    fs::read(root.join("delivery-manifest.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|doc| {
            doc.get("schema")
                .and_then(|schema| schema.as_str())
                .map(str::to_owned)
        })
        .as_deref()
        == Some("generated-ui-delivery/1")
}

fn delivery_gc_stale_backups(delivery_root: &Path) {
    // 成功替代证明：交付根在位且是完整交付包。缺此证明即视为可能存在
    // 待恢复的唯一旧备份——直接返回，不触碰任何 backup。
    let replacement_ok = delivery_root.is_dir() && delivery_supported_manifest(delivery_root);
    if !replacement_ok {
        return;
    }
    let parent = delivery_root.parent().unwrap_or_else(|| Path::new("."));
    let prefix = format!(
        ".{}.delivery-old-",
        delivery_root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("delivery")
    );
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with(&prefix) {
            continue;
        }
        let path = entry.path();
        let swap_marker = path.join(DELIVERY_SWAP_MARKER).is_file();
        let manifest = delivery_supported_manifest(&path);
        if swap_marker && manifest {
            if let Err(e) = fs::remove_dir_all(&path) {
                eprintln!("⚠ delivery: 陈残换出桩清理失败（{}）: {e}", path.display());
            }
        } else {
            eprintln!(
                "⚠ delivery: 命名像换出残桩但缺事务标记或清单版本不支持（{}）——不删除，请人工确认",
                path.display()
            );
        }
    }
}

/// R2-F02/R3-F02：绝对形态判定——除 `is_absolute` 外，Windows 根相对
///（`/x` 无盘符——join 语义丢弃基目录落当前盘根）与盘符/verbatim 前缀
/// 同属"丢弃解析基"的外部形态。
fn delivery_path_is_absolute_like(p: &Path) -> bool {
    p.is_absolute()
        || matches!(
            p.components().next(),
            Some(std::path::Component::RootDir) | Some(std::path::Component::Prefix(_))
        )
}

/// 词法包含判定：value 相对 base_depth（manifest 目录相对交付根的层数）
/// 解析后是否仍在交付根内。ParentDir 在根层再向外弹、或任何 RootDir/
/// Prefix 分量（丢弃基目录）即越界。
fn delivery_path_escapes_root(base_depth: usize, value: &str) -> bool {
    let mut depth = base_depth;
    for comp in Path::new(value).components() {
        match comp {
            std::path::Component::ParentDir => {
                if depth == 0 {
                    return true;
                }
                depth -= 1;
            }
            std::path::Component::CurDir => {}
            std::path::Component::RootDir | std::path::Component::Prefix(_) => return true,
            _ => depth += 1,
        }
    }
    false
}

/// R3-F02：递归收集 TOML 值树中所有键名为 `path` 的字符串值——依赖/
/// target/patch/workspace 等表的路径引用经解析器归一（空格、单/双引号、
/// 内联表写法同结论），不再做固定文本模板匹配。
fn delivery_collect_toml_paths(value: &toml::Value, out: &mut Vec<String>) {
    match value {
        toml::Value::Table(t) => {
            for (k, v) in t {
                if k == "path" {
                    if let toml::Value::String(s) = v {
                        out.push(s.clone());
                    }
                }
                delivery_collect_toml_paths(v, out);
            }
        }
        toml::Value::Array(a) => {
            for v in a {
                delivery_collect_toml_paths(v, out);
            }
        }
        _ => {}
    }
}

/// 对一组 path 值应用边界规则（绝对/根相对 + 词法越界），violator 返回
/// Some(诊断)。
fn delivery_check_path_values<'a>(
    base_depth: usize,
    owner: &str,
    paths: impl IntoIterator<Item = &'a str>,
) -> Option<String> {
    for v in paths {
        if delivery_path_is_absolute_like(Path::new(v)) {
            return Some(format!(
                "{owner} 使用外部绝对/根相对 path（{v}）——交付模式显式拒绝（包内仅受管闭包源；registry 依赖用 `name:version` 形态）"
            ));
        }
        if delivery_path_escapes_root(base_depth, v) {
            return Some(format!(
                "{owner} 的相对 path 越出交付根（{v}）——交付模式显式拒绝（受管闭包 crate 用 path=\"../crates/<name>\" 形态）"
            ));
        }
    }
    None
}

/// R1-F03/R3-F02：交付模式 sidecar 边界——按**实际 TOML 语义**校验每个
/// 依赖表达式（sidecar::fill/apply 会把 `{...}` 形态值原样写入
/// Cargo.toml，`{path='…'}` 等合法变体与 `{ path = "…" }` 同结论）；
/// registry 版本依赖与项目内 .rs 模块照常。相对值按 app/（根下一层）
/// 解析。生成后的全 manifest 边界自检为权威兜底。
fn delivery_validate_sidecar(sidecar: &auto_api_gen::sidecar::SidecarSpec) -> AutoResult<()> {
    for (name, spec) in &sidecar.deps {
        // 解析为 TOML 值（`__dep__ = <spec>` 载体）；解析失败 = 非 TOML
        // 表达式的版本串（写入形态带引号、cargo 不当 path 消费），由
        // 生成后边界自检兜底。
        let candidate = format!("__dep__ = {spec}");
        let Ok(parsed) = toml::from_str::<toml::Value>(&candidate) else {
            continue;
        };
        let mut paths: Vec<String> = Vec::new();
        delivery_collect_toml_paths(&parsed, &mut paths);
        if let Some(diag) = delivery_check_path_values(
            1,
            &format!("rust_sidecar 依赖 {name}"),
            paths.iter().map(|s| s.as_str()),
        ) {
            return Err(format!("delivery: {diag}").into());
        }
    }
    Ok(())
}

/// R1-F03 强化：交付边界自检——bundle 内全部 Cargo.toml 的每个
/// `path = "…"` 值必须相对、且按其 manifest 目录词法解析后落在交付根内
///（覆盖任何来源的越界源：sidecar/未来注入路径）；并保留 producer 绝对
/// 路径残留扫描。staging 内通过后才允许换装。
fn delivery_boundary_selfcheck(delivery_root: &Path, producer_root: &Path) -> AutoResult<()> {
    let mut manifests: Vec<PathBuf> = vec![
        delivery_root.join("Cargo.toml"),
        delivery_root.join("app").join("Cargo.toml"),
    ];
    fn collect_manifests(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if matches!(name.as_str(), "target" | ".git" | "node_modules") {
                    continue;
                }
                collect_manifests(&path, out);
            } else if name == "Cargo.toml" {
                out.push(path);
            }
        }
    }
    collect_manifests(&delivery_root.join("crates"), &mut manifests);
    let producer_abs = producer_root.to_string_lossy().to_lowercase();
    for m in &manifests {
        let Ok(text) = fs::read_to_string(m) else {
            continue;
        };
        if text.to_lowercase().contains(&producer_abs) {
            return Err(format!(
                "delivery: {} 残留 producer 绝对路径——重定位不安全，受管判红",
                m.display()
            )
            .into());
        }
        // R3-F02：按 TOML 语义解析后遍历全部 path 值（依赖/target/patch/
        // workspace 表；解析器归一空格/单双引号/内联表——不做固定文本
        // 匹配）。无法解析的 manifest 无法验证边界 → 受管判红（fail-closed）。
        let parsed: toml::Value = toml::from_str(&text).map_err(|e| {
            format!(
                "delivery: {} 无法按 TOML 解析（{e}）——边界不可验证，受管判红",
                m.display()
            )
        })?;
        let mut paths: Vec<String> = Vec::new();
        delivery_collect_toml_paths(&parsed, &mut paths);
        let base_depth = m
            .parent()
            .and_then(|p| p.strip_prefix(delivery_root).ok())
            .map(|rel| rel.components().count())
            .unwrap_or(0);
        if let Some(diag) = delivery_check_path_values(
            base_depth,
            &format!("{}", m.display()),
            paths.iter().map(|s| s.as_str()),
        ) {
            return Err(format!("delivery: {diag}").into());
        }
    }
    Ok(())
}

/// crate 名唯一性断言：bundle 内 crates/ 全部实际成员（含多余目录——按
/// package.name 判）的包名不得重复（同包 source 重复 = 身份冲突，显式
/// 拒绝）；应用名也不得与 vendored 撞名。
fn delivery_assert_unique_crates(delivery_root: &Path, app_package: &str) -> AutoResult<()> {
    let crates_dir = delivery_root.join("crates");
    let mut manifest_dirs: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(&crates_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if path.file_name().and_then(|n| n.to_str()) == Some("patches") {
                if let Ok(patches) = fs::read_dir(&path) {
                    for p in patches.flatten() {
                        if p.path().is_dir() {
                            manifest_dirs.push(p.path());
                        }
                    }
                }
            } else {
                manifest_dirs.push(path);
            }
        }
    }
    manifest_dirs.sort();
    let mut seen: Vec<String> = Vec::new();
    for dir in &manifest_dirs {
        let manifest = dir.join("Cargo.toml");
        if !manifest.is_file() {
            continue;
        }
        let text = fs::read_to_string(&manifest)
            .map_err(|e| format!("delivery: 读 {} 失败: {e}", manifest.display()))?;
        let value: toml::Value = toml::from_str(&text)
            .map_err(|e| format!("delivery: 解析 {} 失败: {e}", manifest.display()))?;
        let name = value
            .get("package")
            .and_then(|p| p.get("name"))
            .and_then(|n| n.as_str())
            .ok_or_else(|| format!("delivery: {} 缺 package.name", manifest.display()))?;
        if seen.iter().any(|s| s == name) {
            return Err(format!(
                "delivery: 同包 source 重复（{} 在 bundle 内出现多次）——身份冲突显式拒绝",
                name
            )
            .into());
        }
        seen.push(name.to_string());
    }
    if seen.iter().any(|s| s == app_package) {
        return Err(format!(
            "delivery: 应用包名 {app_package} 与受管 crate 撞名——身份冲突显式拒绝"
        )
        .into());
    }
    Ok(())
}

/// 资源 allowlist：src/front 下非 .at 文件递归收集入 assets/（运行期 CWD
/// 相对解析——消费侧从 assets/ 运行，与开发模式 src/front 行为对齐）。
fn delivery_copy_resources(
    front_dir: &Path,
    delivery_root: &Path,
) -> AutoResult<Vec<serde_json::Value>> {
    let mut out = Vec::new();
    if !front_dir.is_dir() {
        return Ok(out);
    }
    fn walk(
        dir: &Path,
        rel: &str,
        dst_base: &Path,
        origin_base: &Path,
        out: &mut Vec<serde_json::Value>,
    ) -> AutoResult<()> {
        for entry in fs::read_dir(dir).map_err(|e| format!("delivery: 读资源目录失败: {e}"))?
        {
            let entry = entry.map_err(|e| format!("delivery: 遍历资源目录失败: {e}"))?;
            let name = entry.file_name().to_string_lossy().to_string();
            let child_rel = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let path = entry.path();
            if path.is_dir() {
                walk(&path, &child_rel, dst_base, origin_base, out)?;
            } else if path.extension().and_then(|e| e.to_str()) != Some("at") {
                let content = fs::read(&path)
                    .map_err(|e| format!("delivery: 读资源 {} 失败: {e}", path.display()))?;
                let dst = dst_base.join(&child_rel);
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent).map_err(|e| {
                        format!("delivery: 建资源目录 {} 失败: {e}", parent.display())
                    })?;
                }
                fs::write(&dst, &content)
                    .map_err(|e| format!("delivery: 写资源 {} 失败: {e}", dst.display()))?;
                use sha2::{Digest, Sha256};
                out.push(serde_json::json!({
                    "rel": child_rel,
                    "origin_rel": path.strip_prefix(origin_base)
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_default(),
                    "bytes": content.len(),
                    // R1-F01：资源 hash 用 SHA-256（随包 verify.py 经 python
                    // hashlib 独立可校验；crate digest 仍为 blake3 producer 身份）。
                    "sha256": format!("{:x}", Sha256::digest(&content)),
                }));
            }
        }
        Ok(())
    }
    walk(
        front_dir,
        "",
        &delivery_root.join("assets"),
        front_dir,
        &mut out,
    )?;
    out.sort_by(|a, b| a["rel"].as_str().cmp(&b["rel"].as_str()));
    Ok(out)
}

/// 重定位自检：cargo 可见的生成清单（根/应用 manifest 与 Cargo.lock）不得
/// 残留 producer 绝对路径（受管判红，不静默出包）。
/// 随包发行的受管资源校验入口（R1-F01：消费 delivery-manifest.json 的
/// resources allowlist——SHA-256 逐资源核对 + assets/ 未登记文件判红；
/// 无 producer/原工程也可独立执行）。
const DELIVERY_VERIFY_PY: &str = r#"#!/usr/bin/env python3
"""PLAN-792 交付包受管资源校验（随包发行；无 producer/原工程也可执行）。

消费 delivery-manifest.json 的 resources allowlist：
  1) 逐资源存在 + 字节数 + SHA-256 与记录相等（等长篡改判红）；
  2) assets/ 下不得有未登记文件（清空 allowlist 逃逸判红）。
退出码：0=通过；1=发现问题（逐条诊断）。
用法：python verify.py   （在交付根内）
"""
from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent


def main() -> int:
    manifest_path = ROOT / "delivery-manifest.json"
    if not manifest_path.is_file():
        print("[verify-delivery] FAIL delivery-manifest.json 缺失")
        return 1
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        print(f"[verify-delivery] FAIL delivery-manifest.json 不可读: {e}")
        return 1
    if not isinstance(manifest, dict) or manifest.get("schema") != "generated-ui-delivery/1":
        print("[verify-delivery] FAIL unsupported delivery manifest schema")
        return 1
    problems = []
    listed = set()
    for r in manifest.get("resources", []):
        rel = r.get("rel", "")
        listed.add(rel)
        f = ROOT / "assets" / rel
        if not f.is_file():
            problems.append(f"资源缺失: assets/{rel}")
            continue
        data = f.read_bytes()
        actual = hashlib.sha256(data).hexdigest()
        recorded = str(r.get("sha256", ""))
        if actual != recorded:
            problems.append(
                f"hash 不符: assets/{rel} 记录={recorded} 实际={actual}"
            )
        elif len(data) != int(r.get("bytes", -1)):
            problems.append(
                f"字节数不符: assets/{rel} 记录={r.get('bytes')} 实际={len(data)}"
            )
    assets_dir = ROOT / "assets"
    if assets_dir.is_dir():
        for f in sorted(assets_dir.rglob("*")):
            if f.is_file():
                rel = f.relative_to(assets_dir).as_posix()
                if rel not in listed:
                    problems.append(f"未登记资源: assets/{rel}")

    # PLAN-036：官方主题包节（可选——未声明官方包的交付无此节）。
    # 校验：快照自描述清单身份与 manifest.theme_package 一致、逐文件 sha256、
    # 包内未登记文件、content digest 重算（sorted path\0bytes concat sha256，
    # 与 producer 唯一实现同算法）。
    theme = manifest.get("theme_package")
    theme_files = 0
    if theme is not None:
        if not isinstance(theme, dict):
            problems.append("theme_package 节非法（应为对象）")
        else:
            tdir = ROOT / str(theme.get("dir", "packages/themes"))
            tp = tdir / "theme-package.json"
            tp_json = None
            if not tp.is_file():
                problems.append(f"主题包清单缺失: {theme.get('dir')}/theme-package.json")
            else:
                try:
                    tp_json = json.loads(tp.read_text(encoding="utf-8"))
                except (OSError, ValueError) as e:
                    problems.append(f"主题包清单不可读: {e}")
            if isinstance(tp_json, dict):
                ident = (
                    str(tp_json.get("owner", "")),
                    str(tp_json.get("package", "")),
                    str(tp_json.get("version", "")),
                )
                expect_ident = (
                    str(theme.get("owner", "")),
                    str(theme.get("name", "")),
                    str(theme.get("version", "")),
                )
                if ident != expect_ident:
                    problems.append(
                        f"主题包身份不符: 清单={ident} delivery-manifest={expect_ident}"
                    )
                listed_t = set()
                entries = []
                for f in tp_json.get("files", []):
                    rel = str(f.get("path", ""))
                    listed_t.add(rel)
                    tf = tdir / rel
                    if not tf.is_file():
                        problems.append(f"主题包文件缺失: {rel}")
                        continue
                    theme_files += 1
                    data = tf.read_bytes()
                    entries.append((rel, data))
                    actual = hashlib.sha256(data).hexdigest()
                    if actual != str(f.get("sha256", "")):
                        problems.append(f"主题包 hash 不符: {rel}")
                for f in sorted(tdir.rglob("*")):
                    if f.is_file() and f.name != "theme-package.json":
                        rel = f.relative_to(tdir).as_posix()
                        if rel not in listed_t:
                            problems.append(f"主题包未登记文件: {rel}")
                entries.sort(key=lambda x: x[0])
                h = hashlib.sha256()
                for rel, data in entries:
                    h.update(rel.encode("utf-8"))
                    h.update(b"\x00")
                    h.update(data)
                if h.hexdigest() != str(theme.get("content_digest", "")):
                    problems.append("主题包 content digest 重算不符")

    for p in problems:
        print(f"[verify-delivery] FAIL {p}")
    if problems:
        return 1
    theme_note = (
        f"；主题包 {theme_files} 文件 + digest 重算一致" if theme is not None else ""
    )
    print(f"[verify-delivery] PASS {len(listed)} 资源校验一致（SHA-256=清单记录）{theme_note}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
"#;

/// PLAN-792：显式可搬动交付模式生成入口。
///
/// 与开发模式（generate_rust_ui → rust-workspace 共享工作区 + workspace
/// 继承清单）共享同一编译相位 compile_rust_ui_app；差异仅在落点与清单形态：
/// 交付根为镜像生产仓布局的受管 bundle（见本节头注），manifest 不隐式搜索
/// D:/autostack 或编译期 CARGO_MANIFEST_DIR。锁由交付管线在受管阶段 fresh
/// 解析一次后冻结（本函数不自动跑 cargo；消费侧 `cargo build --locked`）。
///
/// R1-F02：全部生成/校验在独立 staging 完成，成功后整体换装——准备或
/// 生成失败保留既有交付字节（失败不切换任何旧生产产物）。
pub fn generate_rust_ui_delivery(project_dir: &Path, delivery_root: &Path) -> AutoResult<()> {
    let source = PacSource::legacy();
    generate_rust_ui_delivery_inner(project_dir, delivery_root, &source)
}

/// 请求路径（PLAN-809 T-06c 生产入口）。
pub fn generate_rust_ui_delivery_with_request(
    project_dir: &Path,
    delivery_root: &Path,
    req: &auto_project_model::generation_request::GenerationRequest,
) -> AutoResult<()> {
    let source = PacSource::from_request(req);
    generate_rust_ui_delivery_inner(project_dir, delivery_root, &source)
}

fn generate_rust_ui_delivery_inner(
    project_dir: &Path,
    delivery_root: &Path,
    source: &PacSource,
) -> AutoResult<()> {
    println!(
        "{}",
        "Generating Rust UI delivery bundle (PLAN-792 explicit delivery mode)".bright_cyan()
    );

    // PLAN-1003：受管调试策略在任何 staging 写入前解析——未知/冲突策略为
    // 具名失败，既往交付原样保留；有效策略随交付根静态携带并入清单。
    let debug_policy = auto_api_gen::generated_build::resolve_debug_policy()?;

    let producer_root = delivery_producer_root()?;
    // Freeze the installation receipt used for preflight and the actual staged
    // bytes; the source can change between these phases.
    let installed_receipt = auto_api_gen::source_owner::InstalledSdkReceipt::open(&producer_root)?;
    if let Some(receipt) = &installed_receipt {
        receipt.verify_tree("", &producer_root)?;
        receipt.ensure_unchanged()?;
    }
    // An explicit UI owner may be a different managed installation. Freeze
    // its own receipt, not the language producer's receipt, before preflight
    // and before any staging copies are made.
    let explicit_ui_root = std::env::var_os("AUTO_UI_SOURCE_ROOT").map(PathBuf::from);
    let explicit_ui_receipt = if let Some(root) = &explicit_ui_root {
        if auto_api_gen::source_owner::is_managed_sdk(root) {
            let receipt = auto_api_gen::source_owner::InstalledSdkReceipt::open(root)?
                .ok_or("delivery: producer 显式 UI 安装源缺少收据")?;
            receipt.verify_tree("", root)?;
            receipt.ensure_unchanged()?;
            Some(receipt)
        } else {
            None
        }
    } else {
        None
    };
    let ui_receipt = if explicit_ui_root.is_some() {
        explicit_ui_receipt.as_ref()
    } else {
        installed_receipt.as_ref()
    };
    let front_dir = front_dir_for(project_dir, source);
    if !front_dir.exists() {
        return Err(format!("Front directory not found: {}", front_dir.display()).into());
    }

    let Some(compiled) = compile_rust_ui_app(project_dir, source)? else {
        return Err(
            "delivery: 前端无 .at 组件（受管交付拒绝空应用——受管阶段判红，不静默出空包)".into(),
        );
    };

    // R1-F02：producer 完整性预检（触碰旧交付/staging 之前）。
    let ui_root = delivery_preflight_producer(&producer_root, installed_receipt.as_ref())?;
    let ui_root = ui_root.as_path();

    // R1-F03：sidecar 外部 path 显式拒绝（registry 版本依赖/项目内模块照常）。
    let sidecar = source.sidecar_spec(project_dir);
    delivery_validate_sidecar(&sidecar)?;

    // 守卫（外来非空目录拒绝；换装语义下不清理既有交付）。
    delivery_guard_root(delivery_root)?;
    let final_root = delivery_root.to_path_buf();
    // 不在准备阶段回收旧备份：现有根的清单存在并不证明其完整，
    // 只有本次 staging 成功换入后才能认定备份已有可靠替代。

    // R1-F02/R2-F01：独立 staging 生成——成功前不动旧交付。staging 用
    // 本次运行独占的唯一名（pid+ns）+ 内置属主标记，绝不凭固定名认领同级
    // 目录；失败路径由 StagingGuard 清理（只删本次确实拥有的路径）。
    let staging = delivery_new_staging(delivery_root)?;
    let _staging_guard = StagingGuard(staging.clone());
    if let Some(parent) = staging.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("delivery: 建 staging 父目录失败: {e}"))?;
    }
    fs::create_dir_all(&staging).map_err(|e| format!("delivery: 建 staging 失败: {e}"))?;
    fs::write(
        staging.join(DELIVERY_STAGING_MARKER),
        format!(
            "auto-man delivery staging (PLAN-792) pid={}\n",
            std::process::id()
        ),
    )
    .map_err(|e| format!("delivery: 写 staging 标记失败: {e}"))?;
    // 生成体一律落 staging（下方 delivery_root 遮蔽为 staging 路径）。
    let delivery_root = staging.as_path();

    // 受管源码闭包
    let mut crate_entries: Vec<serde_json::Value> = Vec::new();
    let mut total_files: u64 = 0;
    let mut total_bytes: u64 = 0;
    let mut projection_edits: Vec<String> = Vec::new();
    let projection_edits_core: Vec<String> = Vec::new();
    let mut projection_edits_runtime: Vec<String> = Vec::new();
    for name in delivery_crates(installed_receipt.as_ref()) {
        let src = delivery_crate_source(&producer_root, name)?;
        let dst = delivery_root.join("crates").join(name);
        let copied = delivery_copy_dir(&src, &dst, &DELIVERY_COPY_SKIP_DIRS)?;
        let ui = matches!(
            name,
            "auto-ui-dialect"
                | "auto-ui-compiler"
                | "auto-ui-runtime"
                | "auto-ui-tools"
                | "shell-pack"
        );
        // PLAN-901 r2/§5.5：交付闭包 web owner 类别（890 谱系缺口修复）。
        // PLAN-906：auto-web-contract 单源迁语言仓——lang 类别默认分支解析，
        // receipt/origin owner=auto-lang；web 类别仅剩 auto-web 实现 crate。
        let web = matches!(name, "auto-web");
        let selected_receipt = if ui {
            ui_receipt
        } else {
            installed_receipt.as_ref()
        };
        if let Some(receipt) = selected_receipt {
            let rel = format!("crates/{name}");
            receipt.require_package(
                name,
                if ui {
                    "auto-ui"
                } else if web {
                    "auto-web"
                } else {
                    "auto-lang"
                },
                &rel,
            )?;
            // Verify the actual staged bytes against the receipt frozen for
            // this particular owner, before any manifest projection.
            receipt.verify_tree(&rel, &dst)?;
        }
        total_files += copied.records.len() as u64;
        total_bytes += copied.records.iter().map(|r| r.bytes).sum::<u64>();
        let mut edits: Vec<String> = Vec::new();
        if name == "auto-lang" {
            edits = delivery_apply_projection(&dst.join("Cargo.toml"), &PROJECTION_AUTO_LANG)?;
            projection_edits = edits.clone();
        } else if name == "auto-ui-runtime" {
            let sdk = ui_receipt.is_some_and(|receipt| receipt.is_ace_candidate());
            let spec = match (cfg!(feature = "ace-vue"), sdk) {
                (true, true) => &CHECKED_SDK_RUNTIME,
                (true, false) => &CHECKED_RUNTIME,
                (false, true) => &PROJECTION_ACE_SDK_UI_RUNTIME,
                (false, false) => &PROJECTION_AUTO_UI_RUNTIME,
            };
            edits = delivery_apply_projection(&dst.join("Cargo.toml"), spec)?;
            projection_edits_runtime = edits.clone();
        } else if name == "av" {
            let manifest = dst.join("Cargo.toml");
            edits = delivery_apply_projection(&manifest, &PROJECTION_AV_TEST_DEPS)?;
            edits.extend(delivery_apply_projection(
                &manifest,
                &PROJECTION_AV_WORKER_TEST,
            )?);
        } else if name == "auto-ui-tools" {
            // PLAN-930 T-04：tools 专用投影（通用前缀改写 + autodown feature
            // 请求剥除——036 V05a 根因闭合）。
            let spec = if cfg!(feature = "ace-vue") {
                &CHECKED_TOOLS
            } else {
                &PROJECTION_AUTO_UI_TOOLS
            };
            edits = delivery_apply_projection(&dst.join("Cargo.toml"), spec)?;
        } else if name == "auto-ui-compiler" {
            // PLAN-980 RUST：compiler 专用投影（剥 dev-only ace-core，见 spec 注记）。
            let spec = if ui_receipt.is_some_and(|receipt| receipt.is_ace_candidate()) {
                &PROJECTION_ACE_SDK_UI_COMPILER
            } else {
                &PROJECTION_AUTO_UI_COMPILER
            };
            edits = delivery_apply_projection(&dst.join("Cargo.toml"), spec)?;
        } else if matches!(name, "auto-ui-dialect" | "shell-pack") {
            // PLAN-831 T-06：UI 仓侧受管 crate——跨仓语言基础 path 前缀投影
            // （PLAN-901 r2：spec 内补 web 仓前缀改写）。
            edits = delivery_apply_projection(&dst.join("Cargo.toml"), &PROJECTION_AUTO_UI_CRATE)?;
        } else if name == "auto-api-gen" {
            // PLAN-901 r2/§5.5：api 生成主体——web 仓跨仓前缀投影（语言
            // 基础 path 已是包内兄弟形）。
            edits = delivery_apply_projection(&dst.join("Cargo.toml"), &PROJECTION_AUTO_API_GEN)?;
        } else if name == "auto-web" {
            // PLAN-901 r2/§5.5：web 仓侧受管 crate——跨仓语言基础前缀投影
            // （PLAN-906：合同依赖翻转为 ../../../auto-lang/crates/ 前缀，
            // 经下方 lang 前缀改写为交付根兄弟形 ../auto-web-contract）。
            edits = delivery_apply_projection(&dst.join("Cargo.toml"), &PROJECTION_AUTO_WEB)?;
        }
        let origin_repo = if matches!(
            name,
            "auto-ui-dialect"
                | "auto-ui-compiler"
                | "auto-ui-runtime"
                | "auto-ui-tools"
                | "shell-pack"
        ) {
            "auto-ui"
        } else if web {
            "auto-web"
        } else {
            "auto-lang"
        };
        crate_entries.push(serde_json::json!({
            "name": name,
            "kind": "source",
            "origin_repo": origin_repo,
            "origin_rel": format!("crates/{name}"),
            "files": copied.records.len(),
            "bytes": copied.records.iter().map(|r| r.bytes).sum::<u64>(),
            "digest": copied.digest,
            "projection_edits": edits,
        }));
        println!(
            "  {} crates/{name}（{} 文件，digest {}..）",
            "Vendored".bright_green(),
            copied.records.len(),
            &copied.digest[..12.min(copied.digest.len())]
        );
    }
    // PLAN-901：producer 仓根级 vendor 树随包交付（auto-test-case 的冻结
    // parser 快照——交付根同形路径，crates/auto-test-case 的相对依赖零改写）。
    for (src_rel, dst_rel) in DELIVERY_VENDOR_TREES
        .into_iter()
        .chain(DELIVERY_LANGUAGE_TREES)
        .chain(checked_tool_trees().map(|tree| (tree, tree)))
    {
        let src = if src_rel == DOWN_ENGINE && installed_receipt.is_none() {
            // Use the same group as the actual UI runtime Cargo dependency.
            ui_root.join("..").join(src_rel)
        } else {
            producer_root.join(src_rel)
        };
        if !src.is_dir() {
            return Err(
                format!("delivery: producer 缺受管 vendor 树（{src_rel}）——受管判红").into(),
            );
        }
        let dst = delivery_root.join(dst_rel);
        let copied = delivery_copy_dir(&src, &dst, &DELIVERY_COPY_SKIP_DIRS)?;
        if let Some(receipt) = &installed_receipt {
            receipt.verify_tree(src_rel, &dst)?;
        }
        total_files += copied.records.len() as u64;
        total_bytes += copied.records.iter().map(|r| r.bytes).sum::<u64>();
        crate_entries.push(serde_json::json!({
            "name": dst_rel,
            "kind": "vendor_tree",
            "origin_repo": if src_rel == DOWN_ENGINE { "auto-down" } else { "auto-lang" },
            "origin_rel": src_rel.strip_prefix("auto-down/").unwrap_or(src_rel),
            "files": copied.records.len(),
            "bytes": copied.records.iter().map(|r| r.bytes).sum::<u64>(),
            "digest": copied.digest,
            "projection_edits": Vec::<String>::new(),
        }));
        println!(
            "  {} {dst_rel}（{} 文件，digest {}..）",
            "Vendored".bright_green(),
            copied.records.len(),
            &copied.digest[..12.min(copied.digest.len())]
        );
    }
    for name in DELIVERY_PATCHES {
        let src = ui_root.join("crates").join("patches").join(name);
        if !src.is_dir() {
            return Err(format!(
                "delivery: producer 缺受管 patch 源（crates/patches/{name}）——受管判红"
            )
            .into());
        }
        let dst = delivery_root.join("crates").join("patches").join(name);
        let copied = delivery_copy_dir(&src, &dst, &DELIVERY_COPY_SKIP_DIRS)?;
        if let Some(receipt) = ui_receipt {
            let rel = format!("crates/patches/{name}");
            let owner = if receipt.is_ace_candidate() {
                "auto-ui"
            } else {
                "auto-lang"
            };
            receipt.require_package(name, owner, &rel)?;
            receipt.verify_tree(&rel, &dst)?;
        }
        total_files += copied.records.len() as u64;
        total_bytes += copied.records.iter().map(|r| r.bytes).sum::<u64>();
        crate_entries.push(serde_json::json!({
            "name": name,
            "kind": "patch",
            "origin_rel": format!("crates/patches/{name}"),
            "files": copied.records.len(),
            "bytes": copied.records.iter().map(|r| r.bytes).sum::<u64>(),
            "digest": copied.digest,
        }));
    }

    // 仓库根级编译期输入（include_str! 越界面——缺一即 build 红）
    let mut root_input_entries: Vec<serde_json::Value> = Vec::new();
    for rel in DELIVERY_ROOT_INPUTS {
        let src = producer_root.join(rel);
        if !src.is_file() {
            return Err(format!("delivery: producer 缺根级编译输入（{rel}）——受管判红").into());
        }
        let dst = delivery_root.join(rel);
        let content = fs::read(&src).map_err(|e| format!("delivery: 读 {rel} 失败: {e}"))?;
        if let Some(receipt) = &installed_receipt {
            receipt.verify_bytes(rel, &content)?;
        }
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("delivery: 建 {} 失败: {e}", parent.display()))?;
        }
        fs::write(&dst, &content).map_err(|e| format!("delivery: 写 {rel} 失败: {e}"))?;
        total_files += 1;
        total_bytes += content.len() as u64;
        root_input_entries.push(serde_json::json!({
            "rel": rel,
            "bytes": content.len(),
            "blake3": blake3::hash(&content).to_hex().to_string(),
        }));
    }

    // 根 manifest（消费根 patch）+ pin 集
    let app_package = to_snake_case(&compiled.project_name);
    // default-members 用 member 路径 "app"（固定应用位；包名是 ui_minimal 等）。
    let root_manifest = generate_delivery_root_manifest(
        &producer_root,
        "app",
        installed_receipt.as_ref(),
        debug_policy.policy,
    )?;
    let root_manifest_path = delivery_root.join("Cargo.toml");
    fs::write(&root_manifest_path, &root_manifest)
        .map_err(|e| format!("delivery: 写交付根 manifest 失败: {e}"))?;

    let (pins, multi_slot) =
        delivery_pins(&producer_root, Some(ui_root), installed_receipt.as_ref())?;

    // 应用 member（main.rs 与开发模式同一编译相位产物）
    let app_dir = delivery_root.join("app");
    fs::create_dir_all(app_dir.join("src"))
        .map_err(|e| format!("delivery: 建应用目录失败: {e}"))?;
    let app_manifest =
        generate_delivery_app_manifest(&compiled.project_name, project_dir, &pins, source);
    fs::write(app_dir.join("Cargo.toml"), &app_manifest)
        .map_err(|e| format!("delivery: 写应用 manifest 失败: {e}"))?;
    fs::write(app_dir.join("src").join("main.rs"), &compiled.main_rs)
        .map_err(|e| format!("delivery: 写应用 main.rs 失败: {e}"))?;

    // PLAN-013 T2：rust_sidecar 供给（与开发模式同调用面；写入交付 app
    // member——外部 path 已在 R1-F03 前置拒绝，此处仅 registry 版本依赖
    // 与项目内 .rs 模块）。
    if !sidecar.is_empty() {
        auto_api_gen::sidecar::apply_sidecar_to_crate(&sidecar, project_dir, &app_dir)?;
        println!(
            "{}",
            "  rust_sidecar applied to delivery app member (modules + deps)".bright_green()
        );
    }

    // 资源 allowlist
    let resources = delivery_copy_resources(&front_dir, delivery_root)?;
    if resources.is_empty() {
        let _ = fs::remove_dir(delivery_root.join("assets"));
    }
    total_files += resources.len() as u64;
    for r in &resources {
        total_bytes += r["bytes"].as_u64().unwrap_or(0);
    }

    // PLAN-036 T-03（AC-02/V-03）：官方主题包随交付根发行——App 声明了官方包
    // 时，把其**已验证解析根**经发布原语快照进交付根 `packages/themes/`
    // （源校验→仅清单文件→快照复验，失败即整体 Err、旧交付不动）；身份
    // （含冻结内容摘要 + 语义身份）写入交付清单 `theme_package` 节，verify.py
    // 重算校验。未声明官方包 = 零主题资产、清单无该节（旧行为）。
    let theme_section: serde_json::Value =
        match crate::theme_package::verify_app_theme_inputs(project_dir)? {
            Some(theme_src_root) => {
                let theme_dst = delivery_root.join("packages").join("themes");
                crate::theme_package::publish_theme_package_snapshot(&theme_src_root, &theme_dst)?;
                let identity = crate::theme_package::verified_theme_input_identity(&theme_dst)?;
                // 披露计数：主题快照文件并入 disclosure（非 crate/非 assets 独立目录）。
                for entry in walk_theme_files(&theme_dst) {
                    total_files += 1;
                    total_bytes += entry.1 as u64;
                }
                serde_json::json!({
                    "dir": "packages/themes",
                    "owner": identity.owner,
                    "name": identity.name,
                    "version": identity.version,
                    "schema": identity.schema,
                    "content_digest": identity.content_digest,
                    "identity_digest": identity.identity_digest,
                    "note": "官方主题包固定快照（发布原语复制+复验；不可二次编辑，非第二权威源）",
                })
            }
            None => serde_json::Value::Null,
        };

    // 身份断言 + 交付边界自检（R1-F03：全部 manifest 的 path 越界/绝对
    // 路径扫描——覆盖 sidecar 与任何未来注入源；producer 残留扫描保留）。
    delivery_assert_unique_crates(delivery_root, &app_package)?;
    delivery_boundary_selfcheck(delivery_root, &producer_root)?;

    // R1-F01：随包受管资源校验入口（消费清单 sha256；无 producer 可执行）。
    fs::write(delivery_root.join("verify.py"), DELIVERY_VERIFY_PY)
        .map_err(|e| format!("delivery: 写 verify.py 失败: {e}"))?;

    // delivery-manifest.json（producer 身份/闭包规模/资源与 pin 清单）
    let (mut git_head, mut git_dirty) = delivery_git_identity(&producer_root);
    let (mut ui_git_head, mut ui_git_dirty) = delivery_git_identity(ui_root);
    // Use the validated frozen receipt for installed content, including an
    // explicitly selected spelling of the same SDK. An external UI owner keeps
    // its own identity instead of inheriting the installed UI revision.
    if let Some(receipt) = &installed_receipt {
        git_head = receipt.source_revision("auto-lang");
        git_dirty = false;
    }
    if let Some(receipt) = ui_receipt {
        ui_git_head = receipt.source_revision("auto-ui");
        ui_git_dirty = false;
    }
    let ui_gen_fp = delivery_ui_gen_fingerprint(&delivery_root.join("crates/auto-ui-compiler"))?;
    use sha2::{Digest, Sha256};
    let root_lock = fs::read(producer_root.join("Cargo.lock"))
        .map_err(|e| format!("delivery: 读 producer 根锁失败: {e}"))?;
    if let Some(receipt) = &installed_receipt {
        receipt.verify_bytes("Cargo.lock", &root_lock)?;
    }
    let root_lock_sha256 = format!("{:x}", Sha256::digest(&root_lock));
    let main_blake3 = blake3::hash(compiled.main_rs.as_bytes())
        .to_hex()
        .to_string();
    let manifest = serde_json::json!({
        "schema": "generated-ui-delivery/1",
        "producer": {
            "generator": "auto-man rust_ui delivery mode (PLAN-792)",
            "source_root": producer_root.to_string_lossy().replace('\\', "/"),
            "git_head": git_head,
            "git_dirty": git_dirty,
            "ui_source_root": ui_root.to_string_lossy().replace('\\', "/"),
            "ui_git_head": ui_git_head,
            "ui_git_dirty": ui_git_dirty,
            "ui_gen_fingerprint": ui_gen_fp,
            "app_lock_source": "Cargo.lock (workspace root)",
            // R2：根锁为本地输入（非 git 跟踪）——绑定实际内容身份。
            "root_lock_sha256": root_lock_sha256,
        },
        "layout": {
            "workspace_root": "Cargo.toml",
            "app_member": "app",
            "crates_dir": "crates",
            "resources_dir": if resources.is_empty() { serde_json::Value::Null } else { serde_json::json!("assets") },
            "run_note": "运行期本地资产按 CWD 相对解析：从 assets/ 运行应用二进制（开发模式为 src/front，行为对齐）",
        },
        "verification": {
            "entry": "verify.py",
            "resources_algo": "sha-256",
            "note": "python verify.py（交付根内）——缺资源/等长篡改/坏 hash/未登记资源判红",
        },
        // PLAN-1003：交付根携带的受管调试策略（根 manifest 内静态块）。
        "debug_policy": delivery_debug_policy_record(&debug_policy),
        "crates": crate_entries,
        "root_inputs": root_input_entries,
        "theme_package": theme_section,
        "app": {
            "package": app_package,
            "project_name": compiled.project_name,
            "main_widget": compiled.main_widget,
            "main_rs_blake3": main_blake3,
            "main_rs_bytes": compiled.main_rs.len(),
        },
        "resources": resources,
        "pins": pins.iter().cloned().collect::<std::collections::BTreeMap<String, String>>(),
        "pins_multi_slot_lock_frozen": multi_slot,
        "projection_edits_auto_lang": projection_edits,
        "projection_edits_auto_lang_core": projection_edits_core,
        "projection_edits_auto_ui_runtime": projection_edits_runtime,
        "disclosure": {
            "total_files": total_files,
            "total_bytes": total_bytes,
            "includes_language_source": true,
            "note": "受管包含语言源码依赖（auto-lang 全库等 10 crate——语言尚未拆完，非纯 core/独立 UI 仓）；iced_widget 为本地 patch 单源（消费根 [patch.crates-io]）",
        },
    });
    let manifest_path = delivery_root.join("delivery-manifest.json");
    fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).unwrap_or_default(),
    )
    .map_err(|e| format!("delivery: 写 delivery-manifest.json 失败: {e}"))?;

    // R1-F02：staging 全部生成且校验通过——整体换装（失败路径已在上方
    // 显式 Err 返回并保留旧交付）。staging 属主标记随使命完成移除（换装
    // 后的交付根不带运行期标记）。
    if let Some(receipt) = &installed_receipt {
        receipt.ensure_unchanged()?;
    }
    if let Some(receipt) = &explicit_ui_receipt {
        receipt.ensure_unchanged()?;
    }
    let _ = fs::remove_file(staging.join(DELIVERY_STAGING_MARKER));
    delivery_swap_in(&staging, &final_root)?;
    // R4-F01：成功发布后回收冗余残桩——含根缺失待恢复态留下的旧备份
    // （此刻已被新包替代）。失败路径不走这里，唯一旧包得以保留。
    delivery_gc_stale_backups(&final_root);
    // 成功换装：staging 路径已不存在，守卫 Drop 为 no-op。

    println!(
        "  {} 交付根 {}（受管 {} 文件 / {:.1} MiB；pin {} 项，多槽锁冻结 {} 项）",
        "Delivered".bright_green(),
        final_root.display(),
        total_files,
        total_bytes as f64 / (1024.0 * 1024.0),
        pins.len(),
        multi_slot.len()
    );
    println!(
        "{}",
        "  下一步（受管阶段）：cargo generate-lockfile 全新解析一次后冻结；资源校验 python verify.py；消费侧 cargo build --locked"
            .bright_cyan()
    );
    Ok(())
}

/// PLAN-734 T-04：新鲜度失配时绕过复用臂的再生入口（等价默认路径）。
/// PLAN-736 T-05/AC-02：health 优先就绪探针。
/// - Some(true)  = 服务模式 ready（/__/health 200，身份可读）
/// - Some(false) = 端口有 HTTP 应答但未 ready（503=服务模式启动中；
///   404=legacy 产物无控制面——按既有 TCP 语义视为可继续）
/// - None        = 端口无 HTTP 应答（连接失败/超时——继续等待）
/// 相比纯 TCP connect：503（bind 成功但初始化未完/旧实例 draining）不再
/// 被误判为 ready；返回体含身份（instance/bound/config_hash）供上层核对。
pub fn probe_service_ready(port: u16) -> std::option::Option<bool> {
    use std::io::{Read, Write};
    let addr: std::net::SocketAddr = format!("127.0.0.1:{}", port).parse().ok()?;
    let mut stream =
        std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(800)).ok()?;
    stream
        .write_all(
            b"GET /__auto/health/ready HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        )
        .ok()?;
    let mut buf = Vec::new();
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(800)));
    let _ = stream.take(4096).read_to_end(&mut buf);
    let head = String::from_utf8_lossy(&buf);
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if status == 0 {
        return None; // 非 HTTP 应答（可能他者占口）——按未就绪继续等
    }
    Some(status == 200 || status == 404)
}

fn start_api_server_fresh(project_dir: &Path) -> Result<Option<std::process::Child>, String> {
    // 递归调用自身但复用臂已被调用方语义绕开——直接内联默认路径太长；
    // 以临时屏蔽 AUTO_REUSE_BACKEND 的方式走完整默认流程。
    let prev = std::env::var("AUTO_REUSE_BACKEND").ok();
    std::env::remove_var("AUTO_REUSE_BACKEND");
    let result = start_api_server(project_dir);
    if let Some(v) = prev {
        std::env::set_var("AUTO_REUSE_BACKEND", v);
    }
    result
}

pub fn start_api_server(project_dir: &Path) -> Result<Option<std::process::Child>, String> {
    start_api_server_inner(project_dir, true, None)
}

/// Desktop apps never clear a port or reuse an unrelated listener. The
/// generator and process ownership path is otherwise the single-app launcher.
pub(crate) fn start_desktop_api_server(
    project_dir: &Path,
    host_env: Option<&auto_ui_runtime::ui::osconfig_daemon::HostBackendEnv>,
) -> Result<Option<std::process::Child>, String> {
    start_api_server_inner(project_dir, false, host_env)
}

fn start_api_server_inner(
    project_dir: &Path,
    clear_port: bool,
    host_env: Option<&auto_ui_runtime::ui::osconfig_daemon::HostBackendEnv>,
) -> Result<Option<std::process::Child>, String> {
    // daemon-ensure 语义（auto-os apps.manifest / pac.at back_port daemon 链）：
    // AUTO_REUSE_BACKEND=1 且端口已有活监听时直接复用——不杀（Plan 354 的
    // kill 会打断产品链先起好的真后端）、不重生成、不再 spawn 生成的
    // axum stub。缺省行为不变（kill + 重生成 + spawn）。
    let reuse = std::env::var("AUTO_REUSE_BACKEND");
    let require_prepared = reuse.as_deref() == Ok("require");
    if clear_port && matches!(reuse.as_deref(), Ok("1" | "require")) {
        let port = crate::util::http_port();
        let probe_addr: std::net::SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
        if std::net::TcpStream::connect_timeout(&probe_addr, std::time::Duration::from_secs(1))
            .is_ok()
        {
            // PLAN-734 T-04：ready 新鲜度校验——在跑后端的 generation.json 源
            // 指纹与当前 api.at/db.at 不一致时拒绝复用（旧产物不冒充当前契约），
            // 回落到默认 kill+重生成+spawn 路径。
            if backend_generation_is_fresh(project_dir) {
                println!();
                println!(
                    "  {} Backend port {} already serving — reusing it (AUTO_REUSE_BACKEND=1)",
                    "✓".bright_green(),
                    port
                );
            } else {
                if require_prepared {
                    return Err("prepared API backend has stale generation metadata".into());
                }
                println!(
                    "  ⛔ Backend port {} serves a STALE generation (source hash mismatch) — regenerating",
                    port
                );
                return start_api_server_fresh(project_dir);
            }
            if std::env::var_os("AUTO_HTTP_BASE").is_none() {
                std::env::set_var("AUTO_HTTP_BASE", format!("http://127.0.0.1:{}", port));
            }
            return Ok(None);
        }
        if require_prepared {
            return Err(format!("prepared API backend is unavailable on port {port}"));
        }
    }
    // PLAN-007 T-03/T-05：无 back 契约（src/back/api.at | back/ | pac
    // `back: { project }` 均无）的纯前端 app 直接跳过服务端——此前靠
    // 旧主检出预生成工作区成员兜底，新检出（示例归 auto-ui 后）纯前端
    // app 全数误败。有契约的 app 走下方 ensure + generate 常规链。
    if auto_ace_config::config::resolve_back_api(project_dir).is_none() {
        eprintln!(
            "[PLAN-007-DBG] no back contract under {} — skipping backend",
            project_dir.display()
        );
        return Ok(None);
    }
    eprintln!(
        "[PLAN-007-DBG] back contract = {:?}",
        auto_ace_config::config::resolve_back_api(project_dir)
    );
    // Backend lives in the resolved workspace ({name}-{id8}-back/ member;
    // Stage B P-2 landing + PLAN-910 collision-free identity).
    // 示例归 auto-ui 后新检出/组树不再有预生成 rust-workspace——服务成员
    // 生成前先 ensure（沿 resolve_managed_front 同一入口）。
    let ws_dir = match auto_api_gen::rust_workspace::try_ensure_shared_workspace(project_dir) {
        Ok(ws) => ws,
        Err(e) => return Err(format!("shared workspace ensure failed: {}", e)),
    };
    let back_name = auto_api_gen::generated_build::member_dir_name(project_dir, MemberRole::Back);
    let api_backend_dir = ws_dir.join(&back_name);
    // Generate or update the Rust backend from #[api] declarations (idempotent).
    if let Err(e) = auto_web::generate_api(project_dir, "rust") {
        return Err(format!("Failed to generate Rust backend: {}", e));
    }
    if !api_backend_dir.join("Cargo.toml").exists() {
        return Err(format!(
            "backend Cargo.toml missing under {}",
            api_backend_dir.display()
        ));
    }

    println!();
    println!(
        "{}",
        "▶ Starting API backend server (Rust axum)...".bright_cyan()
    );

    // Plan 354: Kill any process occupying the backend port before starting.
    let port = crate::util::http_port();
    if clear_port {
        crate::util::kill_process_on_port(port);
    }

    let cargo_toml = api_backend_dir.join("Cargo.toml");

    // Plan 328: Sanitize Cargo package name — cargo rejects names starting
    // with a digit (e.g. 015-notes-back). Fix in-place if stale Cargo.toml
    // has an unsanitized name.
    if let Ok(content) = std::fs::read_to_string(&cargo_toml) {
        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("name = \"") {
                if let Some(name) = rest.strip_suffix("\"") {
                    if name
                        .chars()
                        .next()
                        .map(|c| c.is_ascii_digit())
                        .unwrap_or(false)
                    {
                        let fixed = content.replace(
                            &format!("name = \"{}\"", name),
                            &format!("name = \"app-{}\"", name),
                        );
                        let _ = std::fs::write(&cargo_toml, fixed);
                        println!(
                            "  {} Fixed package name: {} → app-{}",
                            "⚠".bright_yellow(),
                            name,
                            name
                        );
                    }
                    break;
                }
            }
        }
    }

    // PLAN-910/956: the split-mode backend build gets the same managed
    // context pins (target root + flags + ws cwd) as the UI build paths —
    // previously this spawn pinned neither, so its cwd decided both target
    // and rustflags.
    let context = GeneratedBuildContext::resolve(
        project_dir,
        &ws_dir,
        auto_api_gen::rust_workspace::WorkspaceRequirements::Ui,
    )
    .map_err(|e| e.to_string())?;
    context
        .write_context_file()
        .map_err(|e| format!("context record write failed: {e}"))?;
    // Keep Cargo's config discovery in the generated workspace, but finish
    // compilation before the service's 120s readiness clock starts.
    println!("  Building native API backend...");
    let executable = build_api_executable(&context, &ws_dir, &api_backend_dir)?;
    let lease = TargetLease::acquire(&context.target_root, "api-server")
        .map_err(|e| format!("target lease failed: {e}"))?;
    hold_lease_for_process(lease);
    println!("  Running {}", executable.display());

    // Runtime relative paths belong to the application (as on the VM path),
    // not the Cargo workspace. In particular Reader serves its engine assets
    // from src/assets/engine-assets without an application-specific env fix.
    let mut tracked: Option<std::sync::Arc<crate::proc_host::TrackedChild>> = None;
    let api_server: Result<Option<std::process::Child>, String> = if crate::proc_host::current()
        .is_some()
    {
        let mut spec =
            crate::proc_host::TrackedSpawn::new(executable.to_string_lossy().to_string(), vec![])
                .with_cwd(project_dir);
        // PLAN-083 T-02：宿主后端配置（地址/literal/受管凭据）随子进程
        // 精确投递；先剔除继承的同名键，避免宿主历史值泄漏或覆盖身份。
        if let Some(env) = host_env {
            for key in &env.remove {
                spec = spec.without_env(key);
            }
            for (key, value) in &env.entries {
                spec = spec.with_env(key, value);
            }
        } // TrackedSpawn 无 Command 句柄：保留逐键应用（与 apply_host_env 同序）
        match crate::proc_host::spawn_tracked(spec, "api-server") {
            Ok(child) => {
                tracked = Some(child);
                Ok(None)
            }
            Err(e) => Err(format!("Failed to start API server: {e}")),
        }
    } else {
        let mut cmd = std::process::Command::new(&executable);
        cmd.current_dir(project_dir)
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit());
        // PLAN-083 T-02：同一投递纪律（非托管路径也不能靠宿主全局 env）。
        if let Some(env) = host_env {
            auto_ui_runtime::ui::osconfig_daemon::apply_host_env(&mut cmd, env);
        }
        cmd.spawn()
            .map(Some)
            .map_err(|e| format!("Failed to start API server: {e}"))
    };

    match api_server {
        Ok(mut child) => {
            println!(
                "  {} API server starting (PID: {})...",
                "✓".bright_green(),
                child
                    .as_ref()
                    .map(|c| c.id())
                    .or_else(|| tracked.as_ref().map(|t| t.id))
                    .unwrap_or(0)
            );

            // Wait for the server to become ready by polling the port.
            // PLAN-026 T-05: 60s 一次性等待 + "continuing anyway" 吞错 →
            // 有界重试门(累计上限 120s,冷构建 back >60s 场景实测 98s;
            // 超限 kill + 显式报错,不再带着无监听端口进入组件构建/Init
            // —— lab-premerge2 卡死坑收口)。
            println!("  Waiting for API server to be ready...");
            let max_wait = std::time::Duration::from_secs(120);
            let start = std::time::Instant::now();
            let mut ready = false;

            // AUTO_HTTP_PORT (default 8080) — must match the backend's bind address.
            let port = crate::util::http_port();
            let probe_addr: std::net::SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();

            while start.elapsed() < max_wait {
                std::thread::sleep(std::time::Duration::from_millis(500));
                // PLAN-815 T-05: hosted cancel during the ready window
                // kills the owned child and bails with the sentinel.
                if crate::proc_host::cancelled() {
                    if let Some(t) = &tracked {
                        t.kill();
                    } else if let Some(c) = child.as_mut() {
                        let _ = c.kill();
                    }
                    return Err(crate::proc_host::CANCELLED_ERR.to_string());
                }
                // PLAN-736 T-05：health 优先（200=service ready；404=legacy
                // 产物可继续；503=bind 成功但未 ready——不再假 ready），
                // TCP connect 兜底（health 通道异常时不阻塞 legacy 面）。
                match probe_service_ready(port) {
                    Some(is_ready) => {
                        ready = is_ready;
                        if ready {
                            break;
                        }
                        continue;
                    }
                    None => {}
                }
                match std::net::TcpStream::connect_timeout(
                    &probe_addr,
                    std::time::Duration::from_secs(1),
                ) {
                    Ok(_) => {
                        ready = true;
                        break;
                    }
                    Err(_) => continue,
                }
            }

            if ready {
                println!(
                    "  {} API server is ready on http://127.0.0.1:{}",
                    "✓".bright_green(),
                    port
                );
                Ok(child)
            } else {
                if let Some(t) = &tracked {
                    t.kill();
                } else if let Some(c) = child.as_mut() {
                    let _ = c.kill();
                }
                Err(format!(
                    "API backend not ready within {}s (port {}); aborting before UI init — check backend build/run above",
                    max_wait.as_secs(), port
                ))
            }
        }
        Err(e) => Err(format!("Failed to start API server: {}", e)),
    }
}

/// PLAN-815 T-05 R1: hosted-aware cargo invocation — owned tree with
/// cancel-aware reap when a RunIo is installed (cancelled waits surface
/// the [`crate::proc_host::CANCELLED_ERR`] sentinel so the final report
/// classifies Cancelled, F-815-T05-R1-05), plain `.status()` otherwise
/// (legacy behavior frozen).
// ── PLAN-910: managed generated-cargo build context for UI projects ────────

/// The resolved landing identity of a UI project's generated front member:
/// workspace dir + collision-free member dir + the shared build context that
/// owns the Cargo cache root and pinned flags.
pub(crate) struct ManagedFront {
    pub(crate) ws_dir: PathBuf,
    pub(crate) member_dir: PathBuf,
    pub(crate) context: GeneratedBuildContext,
}

impl ManagedFront {
    /// Published, member-owned exe (hard link/copy of the uplifted one) — the
    /// stable discovery target immune to same-basename uplift races.
    pub(crate) fn published_exe(&self, bin_name: &str, release: bool) -> PathBuf {
        let file = exe_file_name(bin_name);
        self.member_dir
            .join("bin")
            .join(if release { "release" } else { "debug" })
            .join(file)
    }

    /// The member's cargo package name (unique per project identity).
    pub(crate) fn package_name(&self) -> Option<String> {
        let text = fs::read_to_string(self.member_dir.join("Cargo.toml")).ok()?;
        let mut in_package = false;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                in_package = trimmed == "[package]";
            } else if in_package {
                if let Some(rest) = trimmed.strip_prefix("name = \"") {
                    if let Some(name) = rest.strip_suffix('"') {
                        return Some(name.to_string());
                    }
                }
            }
        }
        None
    }

    /// The cargo `[[bin]]` target name (`<published>-<id8>`): the member
    /// Cargo.toml is authoritative (it is what cargo builds); the receipt is
    /// only a fallback (a stale receipt must never redirect artifact lookup).
    pub(crate) fn cargo_bin_name(&self) -> Option<String> {
        if let Some(from_manifest) = self.cargo_bin_from_manifest() {
            return Some(from_manifest);
        }
        FrontReceipt::read(&self.member_dir).and_then(|receipt| receipt.cargo_bin)
    }

    fn cargo_bin_from_manifest(&self) -> Option<String> {
        let text = fs::read_to_string(self.member_dir.join("Cargo.toml")).ok()?;
        let mut in_bin = false;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("[[bin]]") {
                in_bin = true;
            } else if trimmed.starts_with('[') {
                in_bin = false;
            } else if in_bin {
                if let Some(rest) = trimmed.strip_prefix("name = \"") {
                    if let Some(name) = rest.strip_suffix('"') {
                        return Some(name.to_string());
                    }
                }
            }
        }
        None
    }

    /// The user-visible exe stem (pac exe_name else snake pac name): the
    /// cargo bin name minus its `-<id8>` suffix (manifest-derived; receipt
    /// fallback only when no manifest bin is declared).
    pub(crate) fn bin_name(&self) -> Option<String> {
        let cargo_bin = match self.cargo_bin_from_manifest() {
            Some(bin) => bin,
            None => {
                return FrontReceipt::read(&self.member_dir).and_then(|receipt| receipt.bin_name)
            }
        };
        let suffix = format!("-{}", self.member_id8());
        Some(
            cargo_bin
                .strip_suffix(&suffix)
                .unwrap_or(&cargo_bin)
                .to_string(),
        )
    }

    fn member_id8(&self) -> String {
        self.member_dir
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.rsplit('-').next())
            .unwrap_or_default()
            .to_string()
    }
}

/// PLAN-910: generated front files are written only when their bytes change
/// (an unconditional rewrite bumps mtimes on every generation and forces one
/// pointless rebuild of the member crate).
fn generated_write_if_changed(path: &Path, content: &str) -> std::io::Result<()> {
    auto_api_gen::generated_build::write_if_changed(path, content.as_bytes()).map(|_| ())
}

fn exe_file_name(bin_name: &str) -> String {
    if cfg!(windows) {
        format!("{bin_name}.exe")
    } else {
        bin_name.to_string()
    }
}

/// Resolve the managed front identity for a project (workspace ensure +
/// member claim + context record). Producer/override validation fails before
/// any artifact is written.
pub(crate) fn resolve_managed_front(project_dir: &Path) -> AutoResult<ManagedFront> {
    let ws_dir = auto_api_gen::rust_workspace::try_ensure_shared_workspace(project_dir)?;
    let member_dir = claim_member_dir(&ws_dir, project_dir, MemberRole::Front)?;
    let context = GeneratedBuildContext::resolve(
        project_dir,
        &ws_dir,
        auto_api_gen::rust_workspace::WorkspaceRequirements::Ui,
    )?;
    context.write_context_file()?;
    Ok(ManagedFront {
        ws_dir,
        member_dir,
        context,
    })
}

/// Generator identity recorded in the front receipt: tool version + producer
/// tree (SDK/source-root switches invalidate through the producer key).
/// Generated front layout version: bump whenever the generator changes the
/// SHAPE of what it emits for unchanged inputs (manifest/bin naming, member
/// files). Content-level manifest drift is additionally caught by
/// `front_needs_regeneration` recomputing the manifest text; main.rs-level
/// generator changes without a bump are a recorded boundary.
// PLAN-060: v15 also invalidates native binaries whose theme carrier swallowed
// named actions; unchanged app inputs must not reuse their v14 runtime behavior.
const FRONT_LAYOUT_VERSION: &str = "front-layout/v15";

fn front_generator_identity(context: &GeneratedBuildContext) -> String {
    format!(
        "auto-ui-tools@{} {} producer={}",
        env!("CARGO_PKG_VERSION"),
        FRONT_LAYOUT_VERSION,
        auto_api_gen::generated_build::canonical_key(&context.producer_root)
    )
}

/// Declared front input set (content identity, never mtime): pac.at + the
/// .at sets under the front and selected local back dirs + sidecar sources.
/// PLAN-036 T-04（AC-03/V-04/V-06）：声明了官方主题包的 App 额外登记统一输入
/// 身份（`theme/content` + `theme/identity`，见 [`theme_input_entries`]）——
/// 包内容/能力变化必使输入集变化（同 mtime 同样生效），旧 receipt 缺键 =
/// inputs_match 不成立 = 安全重建；必需主题输入读/验失败 = 具名错误中止，
/// 绝不静默跳过后签发 reduced 身份。未声明 = 无键（旧行为）。
fn front_input_hashes(
    project_dir: &Path,
    source: &PacSource,
) -> AutoResult<std::collections::BTreeMap<String, String>> {
    use std::collections::BTreeMap;
    let mut inputs = BTreeMap::new();
    let mut record = |abs: &Path| {
        let hash = match file_sha256(abs) {
            Ok(hash) => hash,
            Err(_) => return,
        };
        let rel = abs
            .strip_prefix(project_dir)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| abs.to_string_lossy().replace('\\', "/"));
        inputs.insert(rel, hash);
    };
    record(&project_dir.join("pac.at"));
    if let Ok(files) = collect_front_entry_files(&front_dir_for(project_dir, source)) {
        for file in files {
            record(&file);
        }
    }
    let sidecar = auto_api_gen::sidecar::load_sidecar(project_dir);
    for (_, rel) in &sidecar.modules {
        record(&project_dir.join(rel));
    }
    // Native generation embeds the local API types and backend modules.
    // Use the same directory precedence as parse_api_module, and content
    // identity for the entire selected .at set (including add/remove).
    let back_dir = if project_dir.join("src/back").exists() {
        project_dir.join("src/back")
    } else {
        project_dir.join("back")
    };
    for file in collect_at_files(&back_dir)? {
        let digest = file_sha256(&file)
            .map_err(|e| format!("native backend input unreadable ({}): {e}", file.display()))?;
        let key = file
            .strip_prefix(project_dir)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        inputs.insert(key, digest);
    }
    for (key, digest) in theme_input_entries(project_dir)? {
        inputs.insert(key, digest);
    }
    let (key, digest) = native_http_profile_input(&crate::util::http_base_url());
    inputs.insert(key, digest);
    Ok(inputs)
}

fn native_http_profile_input(base: &str) -> (String, String) {
    use sha2::{Digest, Sha256};
    (
        "profile/http-base".into(),
        format!("{:x}", Sha256::digest(base.as_bytes())),
    )
}

/// PLAN-036 T-04：外部官方主题包闭包——统一输入身份作为必需生成输入。
/// 未声明 = Ok(空)；声明了但校验/读失败 = 具名 Err（必需输入，不跳过）。
fn theme_input_entries(
    project_dir: &Path,
) -> AutoResult<std::collections::BTreeMap<String, String>> {
    let mut entries = std::collections::BTreeMap::new();
    if let Some(root) = crate::theme_package::verify_app_theme_inputs(project_dir)
        .map_err(|e| format!("主题包生成输入解析失败（{}）：{e}", project_dir.display()))?
    {
        let identity = crate::theme_package::verified_theme_input_identity(&root)
            .map_err(|e| format!("主题包生成输入身份失败（{}）：{e}", root.display()))?;
        entries.insert("theme/content".to_string(), identity.content_digest);
        entries.insert("theme/identity".to_string(), identity.identity_digest);
    }
    Ok(entries)
}

/// Write (or refresh) the front member's content-identity receipt. Called at
/// generation end (no artifact) and after every successful managed build
/// (with the published artifact).
fn write_front_receipt(
    project_dir: &Path,
    managed: &ManagedFront,
    source: &PacSource,
    artifact: Option<(&Path, &str)>,
) -> AutoResult<()> {
    write_front_receipt_with_inputs(project_dir, managed, source, artifact, None)
}

/// Receipt writer with a generation-time input snapshot: when the caller
/// froze the input hashes before generating (build/run paths), a concurrent
/// source edit during generation/build withholds the receipt (stale inputs
/// must never be recorded as the identity of fresh artifacts — same rule as
/// the Web gate's "receipt withheld").
fn write_front_receipt_with_inputs(
    project_dir: &Path,
    managed: &ManagedFront,
    source: &PacSource,
    artifact: Option<(&Path, &str)>,
    generation_time_inputs: Option<std::collections::BTreeMap<String, String>>,
) -> AutoResult<()> {
    let current_inputs = front_input_hashes(project_dir, source)?;
    if let Some(frozen) = &generation_time_inputs {
        if frozen != &current_inputs {
            return Err("front inputs changed during generation/build; receipt withheld".into());
        }
    }
    let workspace_lock = auto_api_gen::rust_workspace::workspace_lock_identity(fs::read(
        managed.ws_dir.join("Cargo.lock"),
    ))
    .map_err(|e| format!("workspace Cargo.lock unreadable: {e}"))?;
    let mut receipt = FrontReceipt {
        inputs: current_inputs,
        generator: front_generator_identity(&managed.context),
        workspace_lock,
        lock_materialized: false,
        context_id: managed.context.context_id.clone(),
        target_root: managed.context.target_root.to_string_lossy().to_string(),
        exe: None,
        exe_sha256: None,
        bin_name: None,
        cargo_bin: None,
        release: false,
        // PLAN-1003：构建时有效受管调试策略入收据——策略切换不复用旧发布件。
        debug_policy: Some(managed.context.debug_policy.clone()),
    };
    if let Some((exe, bin)) = artifact {
        receipt.exe = Some(exe.to_string_lossy().to_string());
        receipt.exe_sha256 = file_sha256(exe).ok();
        receipt.bin_name = Some(bin.to_string());
        receipt.cargo_bin = managed.cargo_bin_name();
        receipt.release = false;
    }
    receipt
        .write(&managed.member_dir)
        .map_err(|e| format!("front receipt write failed: {e}"))?;
    Ok(())
}

/// PLAN-910 content-based front freshness. Returns (needs_full_regen,
/// needs_code_regen). Declared-input content + generator/producer + context +
/// workspace lock identity decide; mtime is never consulted (equal-length
/// same-mtime edits, import add/remove, source switches all count; read
/// failures are stale, never fresh).
fn front_needs_regeneration(
    project_dir: &Path,
    managed: &ManagedFront,
    source: &PacSource,
) -> AutoResult<(bool, bool)> {
    let cargo_toml = managed.member_dir.join("Cargo.toml");
    let main_rs = managed.member_dir.join("src").join("main.rs");
    if !cargo_toml.exists() || !main_rs.exists() {
        return Ok((true, true));
    }
    if let Ok(content) = fs::read_to_string(&cargo_toml) {
        if !content.contains("default = [\"ui-iced\"]") {
            return Ok((true, true));
        }
    }
    let Some(receipt) = FrontReceipt::read(&managed.member_dir) else {
        return Ok((true, true));
    };
    // The member manifest is a pure function of (pac, identity): recompute
    // and compare so a generator change to the manifest shape never leaves a
    // stale member behind (V-02 re-run observed exactly that).
    // (Sidecar deps are injected into the on-disk manifest after generation;
    // such members rely on FRONT_LAYOUT_VERSION instead of a byte compare.)
    if source.sidecar_spec(project_dir).deps.is_empty() {
        let pac_path = project_dir.join("pac.at");
        let project_name = if pac_path.exists() {
            source.name(&pac_path)
        } else {
            "MyApp".to_string()
        };
        let expected = generate_cargo_toml(&project_name, project_dir, source);
        if fs::read_to_string(&cargo_toml).ok().as_deref() != Some(expected.as_str()) {
            return Ok((true, true));
        }
    }
    let current = front_input_hashes(project_dir, source)?;
    if !receipt.inputs_match(project_dir, &current) {
        return Ok((false, true));
    }
    if receipt.generator != front_generator_identity(&managed.context)
        || receipt.context_id != managed.context.context_id
        // PLAN-1003：策略身份——legacy 无字段收据或异策略收据永不 fresh。
        || !receipt.debug_policy_matches(&managed.context)
    {
        return Ok((false, true));
    }
    // Workspace lock three-state freshness (same rule family as the Web
    // gate; a materialized lock change invalidates reuse).
    let current_lock = auto_api_gen::rust_workspace::workspace_lock_identity(fs::read(
        managed.ws_dir.join("Cargo.lock"),
    ))
    .ok()
    .flatten();
    match (receipt.workspace_lock.as_deref(), current_lock.as_deref()) {
        (Some(recorded), Some(current_value)) if recorded == current_value => {}
        (None, None) => {}
        _ => return Ok((false, true)),
    }
    Ok((false, false))
}

/// Managed cargo BUILD with artifact capture: `--message-format=json-render-
/// diagnostics` (JSON on stdout, diagnostics rendered on stderr as before).
/// Returns the exit status plus the artifacts cargo reported for THIS member's
/// bin target (`<profile>/<cargo_bin>.exe` + pdb). The cargo bin name carries
/// the member id8 because Windows/MSVC cargo links bins without a metadata
/// hash and does not re-link a fresh uplifted slot (V-02: a fresh B build
/// once published A's image from the shared `counter.exe`). Fail closed when
/// cargo reports no bin artifact for this member.
pub(crate) enum PublishableImageFormat {
    HostNative,
    ElfX86_64,
    ElfAarch64,
}

fn verify_publishable_image(path: &Path) -> AutoResult<()> {
    verify_publishable_image_for(path, PublishableImageFormat::HostNative)
}

fn inspect_elf64_aarch64_executable(path: &Path) -> AutoResult<()> {
    use std::io::{Read as _, Seek as _, SeekFrom};

    let mut file = std::fs::File::open(path)
        .map_err(|e| format!("cannot read cached artifact {}: {e}", path.display()))?;
    let file_len = file
        .metadata()
        .map_err(|e| format!("cannot stat cached artifact {}: {e}", path.display()))?
        .len();
    if file_len < 64 {
        return Err(format!(
            "cached artifact {} is too small for ELF64 header ({file_len} bytes)",
            path.display()
        )
        .into());
    }
    let mut ehdr = [0u8; 64];
    file.read_exact(&mut ehdr)
        .map_err(|e| format!("cannot read ELF64 header of {}: {e}", path.display()))?;
    if !ehdr.starts_with(&[0x7f, b'E', b'L', b'F'])
        || ehdr[4] != 2
        || ehdr[5] != 1
        || ehdr[6] != 1
    {
        return Err(format!(
            "cached artifact {} is not a little-endian ELF64 image (ident {:02x?})",
            path.display(),
            &ehdr[..8]
        )
        .into());
    }
    let e_type = u16::from_le_bytes([ehdr[16], ehdr[17]]);
    let e_machine = u16::from_le_bytes([ehdr[18], ehdr[19]]);
    let e_entry = u64::from_le_bytes(ehdr[24..32].try_into().unwrap());
    let e_phoff = u64::from_le_bytes(ehdr[32..40].try_into().unwrap());
    let e_phentsize = u16::from_le_bytes([ehdr[54], ehdr[55]]) as u64;
    let e_phnum = u16::from_le_bytes([ehdr[56], ehdr[57]]) as u64;

    if e_machine != 0x00b7 {
        return Err(format!(
            "cached artifact {} has wrong ELF machine 0x{e_machine:04x} (expected EM_AARCH64=0x00b7)",
            path.display()
        )
        .into());
    }
    if !matches!(e_type, 2 | 3) {
        return Err(format!(
            "cached artifact {} has unsupported ELF type {e_type} (expected ET_EXEC=2 or ET_DYN=3)",
            path.display()
        )
        .into());
    }
    if e_entry == 0 {
        return Err(format!(
            "cached artifact {} has zero entry point (not a runnable AArch64 executable)",
            path.display()
        )
        .into());
    }
    if e_phnum == 0 || e_phentsize < 56 {
        return Err(format!(
            "cached artifact {} has invalid ELF64 program header table (phnum={e_phnum}, phentsize={e_phentsize})",
            path.display()
        )
        .into());
    }
    let ph_end = e_phoff
        .checked_add(e_phentsize.checked_mul(e_phnum).unwrap_or(u64::MAX))
        .unwrap_or(u64::MAX);
    if ph_end > file_len {
        return Err(format!(
            "cached artifact {} has truncated ELF64 program header table",
            path.display()
        )
        .into());
    }

    let mut has_load = false;
    let mut has_interp = false;
    let mut ph_buf = vec![0u8; e_phentsize as usize];
    for idx in 0..e_phnum {
        let off = e_phoff + idx * e_phentsize;
        file.seek(SeekFrom::Start(off))
            .map_err(|e| format!("seek ELF64 phdr {idx} in {}: {e}", path.display()))?;
        file.read_exact(&mut ph_buf)
            .map_err(|e| format!("read ELF64 phdr {idx} in {}: {e}", path.display()))?;
        let p_type = u32::from_le_bytes([ph_buf[0], ph_buf[1], ph_buf[2], ph_buf[3]]);
        if p_type == 1 {
            has_load = true;
        } else if p_type == 3 {
            has_interp = true;
        }
    }
    if !has_load {
        return Err(format!(
            "cached artifact {} has no PT_LOAD segment",
            path.display()
        )
        .into());
    }
    if e_type == 3 && !has_interp {
        return Err(format!(
            "cached artifact {} is an AArch64 shared library / missing PT_INTERP (expected runnable PIE executable)",
            path.display()
        )
        .into());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn inspect_elf64_shared_object(path: &Path, expected_machine: u16) -> AutoResult<()> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(path)
        .map_err(|e| format!("cannot open shared object {}: {e}", path.display()))?;
    let mut header = [0u8; 64];
    file.read_exact(&mut header)
        .map_err(|e| format!("cannot read ELF64 header {}: {e}", path.display()))?;
    let e_type = u16::from_le_bytes([header[16], header[17]]);
    let e_machine = u16::from_le_bytes([header[18], header[19]]);
    if !header.starts_with(&[0x7f, b'E', b'L', b'F'])
        || header[4] != 2
        || header[5] != 1
        || header[6] != 1
        || e_type != 3
        || e_machine != expected_machine
    {
        return Err(format!(
            "native lib {} is not a valid ELF64 ET_DYN shared object for machine {expected_machine:#x} (type={e_type}, machine={e_machine:#x})",
            path.display()
        )
        .into());
    }
    Ok(())
}

pub(crate) fn verify_shared_library_for(
    path: &Path,
    format: PublishableImageFormat,
) -> AutoResult<()> {
    #[cfg(target_os = "linux")]
    {
        let machine = match format {
            PublishableImageFormat::ElfAarch64 => 0x00b7,
            PublishableImageFormat::ElfX86_64 => 0x003e,
            PublishableImageFormat::HostNative => {
                if cfg!(target_arch = "aarch64") { 0x00b7 } else { 0x003e }
            }
        };
        inspect_elf64_shared_object(path, machine)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (path, format);
        Ok(())
    }
}

pub(crate) fn verify_publishable_image_for(
    path: &Path,
    format: PublishableImageFormat,
) -> AutoResult<()> {
    use std::io::Read as _;

    if matches!(format, PublishableImageFormat::ElfAarch64) {
        return inspect_elf64_aarch64_executable(path);
    }

    let inspect = || -> std::io::Result<(bool, Vec<u8>)> {
        let mut file = std::fs::File::open(path)?;
        let want_pe = match format {
            PublishableImageFormat::HostNative => cfg!(windows),
            PublishableImageFormat::ElfX86_64 => false,
            PublishableImageFormat::ElfAarch64 => unreachable!(),
        };
        let mut header = vec![0; if want_pe { 2 } else { 20 }];
        file.read_exact(&mut header)?;
        let valid = if want_pe {
            header == b"MZ"
        } else {
            let header_size = match header[4] {
                1 => 52,
                2 => 64,
                _ => return Ok((false, header)),
            };
            let kind = match header[5] {
                1 => u16::from_le_bytes([header[16], header[17]]),
                2 => u16::from_be_bytes([header[16], header[17]]),
                _ => return Ok((false, header)),
            };
            let machine = match header[5] {
                1 => u16::from_le_bytes([header[18], header[19]]),
                2 => u16::from_be_bytes([header[18], header[19]]),
                _ => 0,
            };
            let arch_ok = match format {
                PublishableImageFormat::HostNative => true,
                PublishableImageFormat::ElfX86_64 => {
                    header[4] == 2 && header[5] == 1 && machine == 0x003e
                }
                PublishableImageFormat::ElfAarch64 => unreachable!(),
            };
            header.starts_with(&[0x7f, b'E', b'L', b'F'])
                && header[6] == 1
                && matches!(kind, 2 | 3)
                && arch_ok
                && file.metadata()?.len() >= header_size
        };
        Ok((valid, header))
    };

    match inspect() {
        Ok((true, _)) => Ok(()),
        Ok((false, header)) => Err(format!(
            "cached artifact {} is not a publishable image (header {:02x?}); remove the unit fingerprint / managed root and rebuild",
            path.display(),
            header
        )
        .into()),
        Err(e) => Err(format!("cannot read cached artifact {}: {e}", path.display()).into()),
    }
}

/// Artifacts cargo reported for the member's bin target: the uplifted exe
/// (`<profile>/<cargo_bin>.exe`) and, when present, its pdb (rustc names the
/// pdb with underscores — `counter_72e31f46.pdb` — so it is taken from the
/// same `filenames` list, never guessed from the exe name; F-910-R1-02).
struct BuiltArtifacts {
    exe: Option<PathBuf>,
    pdb: Option<PathBuf>,
}

fn cargo_managed_build(
    context: &GeneratedBuildContext,
    ws_dir: &Path,
    manifest: &Path,
    package_name: &str,
    bin_name: &str,
    label: &str,
) -> AutoResult<(std::process::ExitStatus, BuiltArtifacts)> {
    let args = vec![
        "build".to_string(),
        "--manifest-path".to_string(),
        manifest.to_string_lossy().to_string(),
        "--message-format=json-render-diagnostics".to_string(),
    ];
    let envs = context.cargo_env();
    let env_refs: Vec<(&str, String)> = envs.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    // F-910-R1-01: cargo's cwd is the generated workspace itself — never a
    // directory derived from the target root (that walked up to the producer
    // checkout and let its `.cargo/config.toml` linker/jobs/[env] leak into
    // generated units; an explicit root could even pick up an unrelated
    // ancestor config). The ws config and the env pins are the whole contract.
    let cwd = ws_dir.to_path_buf();
    let _lease = TargetLease::acquire(&context.target_root, label)
        .map_err(|e| format!("target lease failed: {e}"))?;
    let mut artifact = BuiltArtifacts {
        exe: None,
        pdb: None,
    };
    let exe_ext = if cfg!(windows) { ".exe" } else { "" };
    let mut consider = |line: &str| {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            return;
        };
        if value.get("reason").and_then(|r| r.as_str()) == Some("compiler-message") {
            if let Some(rendered) = value
                .get("message")
                .and_then(|m| m.get("rendered"))
                .and_then(|r| r.as_str())
            {
                eprint!("{rendered}");
            }
        }
        if value.get("reason").and_then(|r| r.as_str()) != Some("compiler-artifact") {
            return;
        }
        let target = value.get("target").cloned().unwrap_or_default();
        let kinds = target
            .get("kind")
            .and_then(|k| k.as_array())
            .map(|list| {
                list.iter()
                    .filter_map(|k| k.as_str().map(str::to_string))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let name = target.get("name").and_then(|n| n.as_str()).unwrap_or("");
        let package_id = value
            .get("package_id")
            .and_then(|p| p.as_str())
            .unwrap_or("");
        if name == bin_name && kinds.iter().any(|k| k == "bin") && package_id.contains(package_name)
        {
            if let Some(files) = value.get("filenames").and_then(|f| f.as_array()) {
                for file in files {
                    if let Some(text) = file.as_str() {
                        if text.ends_with(".pdb") {
                            artifact.pdb = Some(PathBuf::from(text));
                        } else if text.ends_with(exe_ext) {
                            artifact.exe = Some(PathBuf::from(text));
                        }
                    }
                }
            }
        }
    };
    let status = if crate::proc_host::current().is_some() {
        let mut spec = crate::proc_host::TrackedSpawn::new("cargo", args).with_cwd(&cwd);
        spec.capture_stdout = true;
        for (key, value) in &env_refs {
            spec = spec.with_env(key, value);
        }
        let tracked = crate::proc_host::spawn_tracked(spec, label)?;
        if let Some(stdout) = tracked.take_captured_stdout() {
            use std::io::BufRead;
            for line in std::io::BufReader::new(stdout)
                .lines()
                .map_while(Result::ok)
            {
                consider(&line);
            }
        }
        let status = crate::proc_host::wait_tracked(&tracked)?;
        if !status.success() && crate::proc_host::cancelled() {
            return Err(crate::proc_host::CANCELLED_ERR.into());
        }
        status
    } else {
        let mut command = std::process::Command::new("cargo");
        command
            .args(&args)
            .current_dir(&cwd)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::inherit());
        for (key, value) in &env_refs {
            command.env(key, value);
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("cargo spawn failed: {e}"))?;
        if let Some(stdout) = child.stdout.take() {
            use std::io::BufRead;
            for line in std::io::BufReader::new(stdout)
                .lines()
                .map_while(Result::ok)
            {
                consider(&line);
            }
        }
        child
            .wait()
            .map_err(|e| format!("cargo wait failed: {e}"))?
    };
    Ok((status, artifact))
}

/// Build and publish the Cargo-reported, member-owned backend image. This
/// phase has normal build cancellation/budgets and owns no service listener.
fn build_api_executable(
    context: &GeneratedBuildContext,
    workspace: &Path,
    member: &Path,
) -> Result<PathBuf, String> {
    let manifest = member.join("Cargo.toml");
    let text = fs::read_to_string(&manifest).map_err(|e| format!("read backend manifest: {e}"))?;
    let document: toml::Value = text
        .parse()
        .map_err(|e| format!("parse backend manifest: {e}"))?;
    let package = document
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|p| p.as_str())
        .ok_or_else(|| format!("backend package.name missing: {}", manifest.display()))?;
    let (status, artifact) =
        cargo_managed_build(context, workspace, &manifest, package, package, "api-build")
            .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!(
            "API backend build failed: {status}; service was not started"
        ));
    }
    let executable = artifact
        .exe
        .ok_or_else(|| format!("Cargo reported no API executable for {package}"))?;
    verify_publishable_image(&executable).map_err(|e| e.to_string())?;
    publish_artifact(
        &executable,
        artifact.pdb.as_deref(),
        member,
        false,
        &exe_file_name(package),
    )
    .map_err(|e| format!("publish API executable failed: {e}"))
}

/// Stop an API server child process (if running).
pub fn stop_api_server(child: &mut Option<std::process::Child>) {
    if let Some(c) = child {
        let _ = c.kill();
        println!("  {} API server (Rust) stopped", "✓".bright_green());
    }
}

/// `auto build` for rust-mode UI projects: regenerate as needed, then
/// `cargo build` the shared-workspace member. Mirrors `run_rust_ui`'s
/// regeneration logic without running the app.
pub fn build_rust_ui(project_dir: &Path) -> AutoResult<()> {
    let source = PacSource::legacy();
    build_rust_ui_inner(project_dir, &source)
}

/// 请求路径（PLAN-809 R1-F02：run/build 生产再生成同样经 I-PROJECT）。
pub fn build_rust_ui_with_request(
    project_dir: &Path,
    req: &auto_project_model::generation_request::GenerationRequest,
) -> AutoResult<()> {
    let source = PacSource::from_request(req);
    build_rust_ui_inner(project_dir, &source)
}

fn build_rust_ui_inner(project_dir: &Path, source: &PacSource) -> AutoResult<()> {
    // PLAN-910: managed identity + content-based freshness (mtime path
    // retired); cargo runs with pinned context env/cwd.
    let managed = resolve_managed_front(project_dir)?;
    let rust_dir = managed.member_dir.clone();
    let frozen_inputs = front_input_hashes(project_dir, source)?;
    let (full, code) = front_needs_regeneration(project_dir, &managed, source)?;

    if full {
        println!("{}", "Generating Rust UI project...".bright_cyan());
        generate_rust_ui_inner(project_dir, None, false, source)?;
    } else if code {
        println!(
            "{}",
            "Regenerating Rust UI code (source changed)...".bright_cyan()
        );
        regenerate_code_only(project_dir, &rust_dir, source)?;
    }

    // PLAN-681 R-1（复审 needs_fix 修正）：build 路径补 back crate 刷新。
    // generate_api（伴生模块转译 + route A——axum 后端生成）此前仅 run 路径
    // start_api_server 触发，back 源变更在 build 下只再生成 front 成员，
    // 陈旧空体桩照常编译绿（消费方 back 停 9-21 桩版实证）。该入口自注
    // idempotent；无契约纯前工程经 resolve_back_api 门控跳过。
    if auto_ace_config::config::resolve_back_api(project_dir).is_some() {
        println!(
            "{}",
            "Refreshing Rust backend crate (idempotent)...".bright_cyan()
        );
        auto_web::generate_api(project_dir, "rust")
            .map_err(|e| format!("Failed to generate Rust backend: {}", e))?;
    }

    // Resolve to an ABSOLUTE manifest path (ws_dir may be CWD-relative).
    let cargo_toml = std::fs::canonicalize(rust_dir.join("Cargo.toml")).map_err(|e| {
        format!(
            "generated Cargo.toml missing under {}: {}",
            rust_dir.display(),
            e
        )
    })?;

    println!(
        "{}",
        "Building Rust UI project (backend: rust-ui)".bright_cyan()
    );
    let _ = cargo_toml;
    // Build + publish the package-owned artifact (cargo_managed_build).
    publish_front_artifact(project_dir, &managed, source, Some(&frozen_inputs))?;
    Ok(())
}

/// Publish the built front exe into the member-owned bin dir and refresh the
/// receipt's artifact record. A missing uplifted exe after a successful
/// build is a hard error (never a silent stale publication).
fn publish_front_artifact(
    project_dir: &Path,
    managed: &ManagedFront,
    source: &PacSource,
    generation_time_inputs: Option<&std::collections::BTreeMap<String, String>>,
) -> AutoResult<()> {
    let Some(bin) = managed.bin_name() else {
        return Err("front member has no recorded bin name".into());
    };
    let Some(cargo_bin) = managed.cargo_bin_name() else {
        return Err("front member has no cargo bin target".into());
    };
    let package = managed.package_name().unwrap_or_else(|| cargo_bin.clone());
    let (status, artifact) = cargo_managed_build(
        &managed.context,
        &managed.ws_dir,
        &managed.member_dir.join("Cargo.toml"),
        &package,
        &cargo_bin,
        "rust-ui-build",
    )?;
    if !status.success() {
        return Err(format!("Cargo build failed with status: {}", status).into());
    }
    // The member-owned uplifted artifact `<profile>/<cargo_bin>.exe` as cargo
    // reported it — unique per member because the cargo bin name carries the
    // id8 (Windows cargo links bins without a metadata hash), so it can never
    // be another member's image.
    let uplifted = artifact.exe.ok_or_else(|| {
        format!("cargo reported success but no bin artifact for package {package} (bin {bin})")
    })?;
    if !uplifted.is_file() {
        return Err(format!("cargo-reported artifact is missing: {}", uplifted.display()).into());
    }
    // Sanity BEFORE publication: a truncated/corrupted cached image must
    // fail here (named), never overwrite a previously published good copy or
    // be recorded as a fresh artifact. Recovery is the unit/managed-root
    // rebuild; cargo's fresh path does not detect arbitrary corruption.
    verify_publishable_image(&uplifted)?;
    let published = publish_artifact(
        &uplifted,
        artifact.pdb.as_deref(),
        &managed.member_dir,
        false,
        &exe_file_name(&bin),
    )
    .map_err(|e| format!("publishing {} failed: {e}", uplifted.display()))?;
    write_front_receipt_with_inputs(
        project_dir,
        managed,
        source,
        Some((&published, &bin)),
        generation_time_inputs.cloned(),
    )?;
    Ok(())
}

pub fn run_rust_ui(project_dir: &Path, args: Vec<String>) -> AutoResult<()> {
    let source = PacSource::legacy();
    run_rust_ui_inner(project_dir, args, &source)
}

/// 请求路径（PLAN-809 R1-F02）。
pub fn run_rust_ui_with_request(
    project_dir: &Path,
    args: Vec<String>,
    req: &auto_project_model::generation_request::GenerationRequest,
) -> AutoResult<()> {
    let source = PacSource::from_request(req);
    run_rust_ui_inner(project_dir, args, &source)
}

fn run_rust_ui_inner(project_dir: &Path, args: Vec<String>, source: &PacSource) -> AutoResult<()> {
    // Rust project lives in the resolved workspace (Stage B P-2 landing
    // order) under its PLAN-910 identity dir; freshness is content-based.
    let managed = resolve_managed_front(project_dir)?;
    let rust_dir = managed.member_dir.clone();
    let frozen_inputs = front_input_hashes(project_dir, source)?;
    let (full, code) = front_needs_regeneration(project_dir, &managed, source)?;

    if full {
        println!("{}", "Generating Rust UI project...".bright_cyan());
        generate_rust_ui_inner(project_dir, None, false, source)?;
    } else if code {
        println!(
            "{}",
            "Regenerating Rust UI code (source changed)...".bright_cyan()
        );
        regenerate_code_only(project_dir, &rust_dir, source)?;
    }

    // Plan 347: In merged mode, skip the backend HTTP server — API functions
    // are in-process (generated as direct-call code in main.rs).
    let merged_mode = std::env::var("AUTO_VM_MERGE").as_deref() != Ok("0");
    let mut _api_child = if merged_mode {
        println!();
        println!(
            "  {} rust+rust merged mode: backend runs in-process (no HTTP server)",
            "✓".bright_green()
        );
        None
    } else {
        // PLAN-026 T-05: ready 失败显式中止(不进组件构建/Init)。
        match start_api_server(project_dir) {
            Ok(child) => child,
            Err(e) => return Err(e.into()),
        }
    };

    println!(
        "{}",
        if merged_mode {
            "Running Rust UI app (backend: rust-ui, merged in-process)".bright_cyan()
        } else {
            "Running Rust UI app (backend: rust-ui, split over HTTP)".bright_cyan()
        }
    );

    // PLAN-910：cargo 侧统一受管上下文（cwd=生成 ws、target/flags env 钉），
    // 应用本体直接运行**发布副本**（成员自有 bin/debug/<bin>.exe）——同
    // basename 双工程的 uplift 竞态不再影响本工程运行的是哪份产物；应用
    // CWD 仍是声明的前端目录（资源解析语义保持）。
    let cargo_toml = std::fs::canonicalize(rust_dir.join("Cargo.toml")).map_err(|e| {
        format!(
            "generated Cargo.toml missing under {}: {}",
            rust_dir.display(),
            e
        )
    })?;
    let _ = cargo_toml;
    // Build + publish the package-owned artifact; a cancel-killed cargo tree
    // surfaces as CANCELLED_ERR from cargo_managed_build (F-815-T05-R1-05).
    if let Err(e) = publish_front_artifact(project_dir, &managed, source, Some(&frozen_inputs)) {
        stop_api_server(&mut _api_child);
        return Err(e);
    }

    let bin = managed
        .bin_name()
        .ok_or("front member has no recorded bin name")?;
    let published = managed.published_exe(&bin, false);
    if !published.is_file() {
        stop_api_server(&mut _api_child);
        return Err(format!("published exe missing: {}", published.display()).into());
    }
    // PLAN-815 T-06 R2：运行 CWD 消费请求声明的前端目录。
    let front_dir = front_dir_for(project_dir, source);
    println!("  Running {}", published.display());
    let status = if crate::proc_host::current().is_some() {
        let spec = crate::proc_host::TrackedSpawn::new(
            published.to_string_lossy().to_string(),
            args.clone(),
        )
        .with_cwd(&front_dir);
        let tracked = crate::proc_host::spawn_tracked(spec, "rust-ui-app")?;
        crate::proc_host::wait_tracked(&tracked)?
    } else {
        std::process::Command::new(&published)
            .args(&args)
            .current_dir(&front_dir)
            .status()
            .map_err(|e| format!("failed to run {}: {e}", published.display()))?
    };

    stop_api_server(&mut _api_child);

    if !status.success() {
        if crate::proc_host::cancelled() {
            return Err(crate::proc_host::CANCELLED_ERR.into());
        }
        return Err(format!("App exited with status: {}", status).into());
    }

    Ok(())
}

// ── Plan 061:外部后端(pac.at `back: { project }`)装载编排 ─────────────

/// 读 pac.at 的 `back.project` 配置(无 pac.at / 无配置 → None)。
/// 探针参数与 Automan::parse_pac 一致(port=win32 占位,Config 求值用)。
fn external_backend_of(project_dir: &Path) -> AutoResult<Option<auto_val::AutoStr>> {
    use auto_val::{AutoStr, Obj, Value};
    let pac_path = project_dir.join("pac.at");
    if !pac_path.is_file() {
        return Ok(None);
    }
    let mut probe = Obj::new();
    probe.set("port", Value::Str(AutoStr::from("win32")));
    let config = auto_ace_config::config::AutoConfig::from_file(&pac_path, &probe)?;
    // PLAN-815 T-04/831 T-05：提取规则单源在 auto_project_model::pac_display
    // （Pac::new 对 external_backend 是 decl 字段直拷——冻结 oracle 不变；不引 Man 实现）。
    let decl = auto_project_model::pac_display::external_backend_from_root(&config.root);
    Ok(decl.filter(|s| !s.is_empty()))
}

/// PLAN-609 T-A1: pac.at `theme: {}` 块声明 → 合成主题激活（VM 腿 boot）。
/// 与 vue 腿（`vue.rs::from_workspace` T-06）同口径：pac 单块解析无具名
/// 声明集，`extends` 仅可引用内置。声明缺席/pac.at 缺失或解析失败 →
/// 零变化（None）；compose 失败告警回退内置缺省（vue 腿同款容错）。
/// 激活只换 ACTIVE_THEME 槽，DARK_MODE/ACCENT_NAME 不动（调用点保证在
/// env 种子之后）。返回激活的合成主题名（测试断言面）。
fn apply_pac_theme_decl(project_dir: &Path) -> Option<String> {
    let pac_path = project_dir.join("pac.at");
    let config =
        match auto_ace_config::config::AutoConfig::from_file(&pac_path, &auto_val::Obj::new()) {
            Ok(c) => c,
            Err(_) => return None,
        };
    // PLAN-815 T-04/831 T-05：声明读取单源在 auto_project_model::pac_display
    // （Pac::new 对 theme_decl 是 decl 字段直拷+语言类型直映；resolve() 只动
    // props/targets/依赖下载，不触及 theme_decl——冻结 oracle 不变）。
    let decl_lite = auto_project_model::pac_display::theme_decl_from_root(&config.root)?;
    let decl = auto_ui_compiler::design_tokens::decl::ThemeDecl {
        name: decl_lite.name.clone(),
        extends: decl_lite.extends.clone(),
        mode: decl_lite.mode.clone(),
        colors: decl_lite.colors.clone(),
    };
    match auto_ui_compiler::design_tokens::decl::compose(&decl, &std::collections::BTreeMap::new())
    {
        Ok(theme) => {
            let name = theme.name.clone();
            auto_ui_compiler::style::theme::set_theme_composed(std::sync::Arc::new(theme));
            Some(name)
        }
        Err(e) => {
            println!(
                "{} theme{{}} 合成失败：{e} —— 回退内置缺省",
                "⚠".bright_yellow()
            );
            None
        }
    }
}

fn is_plain_front_record(decl: &auto_ui_dialect::ir::TypeDecl) -> bool {
    decl.kind == auto_ui_dialect::ir::TypeDeclKind::UserType
        && decl.parent.is_none()
        && decl.has.is_empty()
        && decl.generic_params.is_empty()
        && !decl.members.is_empty()
        && decl.members.iter().all(|member| member.value.is_none())
}

fn generate_type_struct(type_decl: &auto_ui_dialect::ir::TypeDecl) -> String {
    if !is_plain_front_record(type_decl) {
        return format!("pub type {} = serde_json::Value;\n", type_decl.name);
    }
    let fields = type_decl.members.iter().map(|member| {
        let ty = auto_ui_compiler::ui_gen::rust::rust_type_of(&member.ty);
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
const AT_BUILTIN_METHOD_SHIMS: &str = r#"#[allow(dead_code)]
trait __AtNumValue {
    fn __at_num_value(&self) -> i32;
}
impl __AtNumValue for serde_json::Value {
    fn __at_num_value(&self) -> i32 {
        self.as_i64().unwrap_or(0) as i32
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
fn generate_module_fn_rust(
    generator: &mut auto_ui_compiler::ui_gen::rust::RustGenerator,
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
    generator.scan_payload_locals_pub(&auto_ui_compiler::aura::LogicPayload::AstStmts(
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
        .generate_handler_body(&auto_ui_compiler::aura::LogicPayload::AstStmts(body_stmts));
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

#[cfg(test)]
mod tests {
    #[test]
    fn at_num_shim_accepts_typed_array_elements_and_json_values() {
        let shim = super::AT_BUILTIN_METHOD_SHIMS;
        assert!(shim.contains("impl __AtNumValue for i32"), "{shim}");
        assert!(shim.contains("impl __AtNumValue for serde_json::Value"), "{shim}");
        assert!(shim.contains("fn __at_num<T: __AtNumValue + ?Sized>"), "{shim}");
    }

    /// PLAN-980 RUST：交付投影剥 dev-only 跨仓依赖（DIALECT 批 ace-core
    /// dev-dep 越根致交付生成具名拒的回归面）。原形剥除、投影形幂等。
    #[test]
    fn p980_delivery_projection_strips_compiler_dev_only_ace_core() {
        use super::{delivery_apply_projection, fs, PROJECTION_AUTO_UI_COMPILER};
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let live = manifest_dir
            .parent()
            .unwrap()
            .join("auto-ui-compiler/Cargo.toml");
        let text = fs::read_to_string(&live).expect("compiler manifest readable");
        assert!(
            text.contains("ace-core"),
            "producer manifest carries the dev-only ace-core dep (fixture premise)"
        );
        let dir = tempfile::tempdir().unwrap();
        let staged = dir.path().join("Cargo.toml");
        fs::write(&staged, &text).unwrap();
        let edits = delivery_apply_projection(&staged, &PROJECTION_AUTO_UI_COMPILER)
            .expect("original strips");
        assert!(
            edits.iter().any(|e| e.contains("strip dep: ace-core =")),
            "dev-only dep stripped with an edit record: {edits:?}"
        );
        let after = fs::read_to_string(&staged).unwrap();
        assert!(
            !after.contains("ace-core"),
            "staged manifest carries no ace-core path"
        );
        // 幂等：投影形二次运行零剥除（三态 projected 分支）。
        let edits2 = delivery_apply_projection(&staged, &PROJECTION_AUTO_UI_COMPILER)
            .expect("projected idempotent");
        assert!(
            !edits2.iter().any(|e| e.contains("strip dep")),
            "second run strips nothing: {edits2:?}"
        );
    }

    /// 复核反例（B-RUST-R）：runtime 投影剥全部 ACE 桥 optional 依赖 + dev
    /// ace-av + feature 改写为空（792 闭包保持的直接 oracle——删任一 strip
    /// 行或 feature 改写即红）。
    #[test]
    fn p980_delivery_projection_strips_runtime_ace_bridge() {
        use super::{delivery_apply_projection, fs, PROJECTION_AUTO_UI_RUNTIME};
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let live = manifest_dir
            .parent()
            .unwrap()
            .join("auto-ui-runtime/Cargo.toml");
        let text = fs::read_to_string(&live).expect("runtime manifest readable");
        assert!(text.contains("ace-av") && text.contains("ace-bridge"));
        let dir = tempfile::tempdir().unwrap();
        let staged = dir.path().join("Cargo.toml");
        fs::write(&staged, &text).unwrap();
        let edits = delivery_apply_projection(&staged, &PROJECTION_AUTO_UI_RUNTIME)
            .expect("original strips");
        assert!(
            edits
                .iter()
                .filter(|e| e.contains("strip dep: ace-"))
                .count()
                >= 7,
            "all seven optional ace deps stripped: {edits:?}"
        );
        assert!(
            edits
                .iter()
                .any(|e| e.contains("rewrite feature: ace-bridge")),
            "feature rewritten to empty: {edits:?}"
        );
        let after = fs::read_to_string(&staged).unwrap();
        assert!(
            !after
                .lines()
                .any(|l| l.trim_start().starts_with("ace-") && l.contains("path =")),
            "no ace path dep line survives (comments may mention the tree): {after}"
        );
        assert!(
            !after.contains("crates/auto-lang-ace-host"),
            "host dep stripped"
        );
        assert!(
            after.contains("ace-bridge = []"),
            "feature name preserved empty"
        );
        let edits2 =
            delivery_apply_projection(&staged, &PROJECTION_AUTO_UI_RUNTIME).expect("idempotent");
        assert!(
            !edits2.iter().any(|e| e.contains("strip dep: ace-")),
            "second run clean"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_executable_publication_rejects_corrupt_images() {
        use super::verify_publishable_image;

        let area = tempfile::tempdir().unwrap();
        let candidate = area.path().join("candidate");
        let mut image = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        verify_publishable_image(&std::env::current_exe().unwrap()).unwrap();

        std::fs::write(&candidate, &image[..20]).unwrap();
        assert!(verify_publishable_image(&candidate).is_err());
        image[1] = b'X';
        std::fs::write(&candidate, &image).unwrap();
        assert!(verify_publishable_image(&candidate).is_err());
        image[1] = b'E';
        image[16] = 1;
        image[17] = 0;
        std::fs::write(&candidate, &image).unwrap();
        assert!(verify_publishable_image(&candidate).is_err());

        image[..2].copy_from_slice(b"MZ");
        std::fs::write(&candidate, &image).unwrap();
        assert!(verify_publishable_image(&candidate).is_err());
    }

    #[test]
    fn native_backend_build_publishes_its_image_and_rejects_stale_success() {
        use super::{build_api_executable, fs, GeneratedBuildContext};
        let dir = tempfile::tempdir().unwrap();
        let member = dir.path().join("member");
        let app = dir.path().join("app");
        fs::create_dir_all(member.join("src")).unwrap();
        fs::create_dir_all(&app).unwrap();
        fs::write(member.join("Cargo.toml"),
            "[package]\nname=\"api-start-fixture\"\nversion=\"0.1.0\"\nedition=\"2021\"\n[workspace]\n").unwrap();
        fs::write(
            member.join("src/main.rs"),
            "fn main(){ println!(\"{}\",std::fs::read_to_string(\"app.marker\").unwrap()); }",
        )
        .unwrap();
        fs::write(app.join("app.marker"), "application-root").unwrap();
        let target = dir.path().join("target");
        let context = GeneratedBuildContext {
            mode: auto_api_gen::generated_build::ContextMode::Explicit {
                root: target.clone(),
                owner: "PLAN-956-fixture".into(),
            },
            producer_root: dir.path().to_path_buf(),
            target_root: target,
            context_id: "fixture956".into(),
            managed_rustflags: None,
            user_flags_override: None,
            toolchain: "fixture".into(),
            producer_origin: "test".into(),
            debug_policy: "c".into(),
            debug_policy_source: "test".into(),
        };
        let executable = build_api_executable(&context, &member, &member).unwrap();
        assert!(executable.starts_with(member.join("bin")));
        let before = fs::read(&executable).unwrap();
        let output = std::process::Command::new(&executable)
            .current_dir(&app)
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "application-root"
        );
        fs::write(
            member.join("src/main.rs"),
            "compile_error!(\"backend must fail\"); fn main(){}\n",
        )
        .unwrap();
        let error = build_api_executable(&context, &member, &member).unwrap_err();
        assert!(error.contains("build failed"), "{error}");
        assert_eq!(
            fs::read(&executable).unwrap(),
            before,
            "failed build must not publish or return the old image"
        );
    }

    /// Compile and run production-generated coalescing expressions with the
    /// production shim and JSON helpers, independently of an iced window.
    #[test]
    fn p060_coalesced_indices_execute_safe_fallbacks() {
        use auto_ui_compiler::{
            aura::extract::extract_widget_from_decl,
            ui_gen::{BackendGenerator, RustGenerator},
        };
        let mut methods = String::new();
        let mut checks = String::new();
        let mut count = 0;
        for root in ["local", "model", "store", "nested", "mixed"] {
            for (index, expected) in [("0", "u-54"), ("999", "fallback"), ("-1", "fallback")] {
                for shape in ["present", "empty", "missing"] {
                    let empty = shape == "empty";
                    let items = match (root, shape) {
                        (_, "empty") => "[]",
                        (_, "missing") => "[{ other: 54 }]",
                        ("mixed", _) => "[{ cells: [{ id: \"u-54\" }] }]",
                        _ => "[{ id: \"u-54\" }]",
                    };
                    let prefix = if root == "store" {
                        format!("store ProbeStore {{ model {{ var rows List = {items} }} msg {{ Noop }} on {{ .Noop -> {{ }} }} }}")
                    } else {
                        String::new()
                    };
                    let model = if root == "model" {
                        format!("var rows List = {items}")
                    } else {
                        String::new()
                    };
                    let (declarations, base) = match root {
                        "local" => (format!("var rows List = {items}"), "rows"),
                        "model" => (String::new(), ".rows"),
                        "store" => (String::new(), ".store.rows"),
                        "mixed" => (format!("var rows List = {items}"), "rows[0].cells"),
                        _ => (
                            format!("var doc = json.to_value({{ rows: {items} }})"),
                            "doc.rows",
                        ),
                    };
                    let source = format!("{prefix}\nwidget Probe {{ model {{ var text str = \"\"\n{model} }} msg {{ Load }} view {{ text .text }} on {{ .Load -> {{ {declarations}\n.text = {base}[{index}].id ?? \"fallback\" }} }} }}");
                    let ast = auto_ui_compiler::parse_ui(&source).expect("parse fixture");
                    RustGenerator::clear_store_names();
                    let mut generator = RustGenerator::new();
                    let mut code = String::new();
                    for stmt in ast.domain_stmts() {
                        match stmt {
                            auto_ui_dialect::UiStmt::StoreDecl(store) => {
                                generator.register_store("store", store.name.as_str());
                                generator.prime_store_field_types(store);
                            }
                            auto_ui_dialect::UiStmt::WidgetDecl(decl) => {
                                code = generator
                                    .generate(&extract_widget_from_decl(decl).unwrap())
                                    .unwrap();
                            }
                            _ => {}
                        }
                    }
                    let expr = code
                        .split("self.text = ")
                        .nth(1)
                        .expect("generated assignment")
                        .split(';')
                        .next()
                        .unwrap();
                    // Fail safely before executing an unsafe generated subscript.
                    if root != "nested" {
                        assert!(expr.contains("__at_idx"), "{root}/{index}/{empty}: {expr}");
                    }
                    let value = match (root, shape) {
                        (_, "empty") => "vec![]",
                        (_, "missing") => "vec![serde_json::json!({\"other\":54})]",
                        ("mixed", _) => "vec![serde_json::json!({\"cells\":[{\"id\":\"u-54\"}]})]",
                        _ => "vec![serde_json::json!({\"id\":\"u-54\"})]",
                    };
                    let setup = format!("let rows: Vec<serde_json::Value> = {value}; self.rows=rows.clone(); self.store.rows=rows.clone(); let doc=serde_json::json!({{\"rows\":rows}});");
                    methods.push_str(&format!(
                        "fn case_{count}(&mut self) -> String {{ {setup} ({expr}).to_string() }}\n"
                    ));
                    let expected = if shape != "present" {
                        "fallback"
                    } else {
                        expected
                    };
                    checks.push_str(&format!(
                        "assert_eq!(probe.case_{count}(), {expected:?}, {root:?});\n"
                    ));
                    count += 1;
                }
            }
        }
        // The index is side-effectful: borrowing a Vec and lowering the index
        // must not duplicate its evaluation.
        let source = r#"widget Once { model { var text str = "" } msg { Load }
            view { text .text } on { .Load -> { var rows List = [{ id: "u-54" }]
            .text = rows[next_index()].id ?? "fallback" } } }"#;
        let ast = auto_ui_compiler::parse_ui(source).unwrap();
        let decl = ast
            .domain_stmts()
            .find_map(|s| match s {
                auto_ui_dialect::UiStmt::WidgetDecl(d) => Some(d),
                _ => None,
            })
            .unwrap();
        let code = RustGenerator::new()
            .generate(&extract_widget_from_decl(decl).unwrap())
            .unwrap();
        let expr = code
            .split("self.text = ")
            .nth(1)
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        assert!(expr.contains("__at_idx"), "{expr}");
        assert_eq!(expr.matches("next_index()").count(), 1, "{expr}");
        methods.push_str(&format!("fn once(&self) -> String {{ let rows=vec![serde_json::json!({{\"id\":\"u-54\"}})]; ({expr}).to_string() }}"));
        let program = format!(
            r#"
{shims}
struct Store {{ rows: Vec<serde_json::Value> }}
struct Probe {{ rows: Vec<serde_json::Value>, store: Store }}
impl Probe {{ {methods} }}
static CALLS: std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
fn next_index() -> i32 {{ CALLS.fetch_add(1,std::sync::atomic::Ordering::SeqCst); 999 }}
fn main() {{
    let mut probe=Probe {{ rows:vec![serde_json::json!({{"id":"u-54"}})], store:Store {{rows:vec![serde_json::json!({{"id":"u-54"}})]}} }};
    {checks}
    assert_eq!(probe.once(),"fallback");
    assert_eq!(CALLS.load(std::sync::atomic::Ordering::SeqCst),1);
}}
"#,
            shims = super::AT_BUILTIN_METHOD_SHIMS
        );
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("coalesce.rs");
        std::fs::write(&path, program).unwrap();
        let test_exe = std::env::current_exe().unwrap();
        let deps = test_exe.parent().unwrap();
        let fingerprints = deps.parent().unwrap().join(".fingerprint");
        let binary = test_exe.file_stem().unwrap().to_str().unwrap();
        let test_hash = binary
            .strip_prefix("auto_ui_tools-")
            .expect("Cargo test binary identity");
        let manifest: serde_json::Value = serde_json::from_slice(
            &std::fs::read(fingerprints.join(format!(
                "auto-ui-tools-{test_hash}/test-lib-auto_ui_tools.json"
            )))
            .expect("current Cargo test fingerprint"),
        )
        .unwrap();
        let library = |name: &str, package: &str| -> std::path::PathBuf {
            let identity = manifest["deps"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d[1].as_str() == Some(name))
                .unwrap()[3]
                .as_u64()
                .unwrap();
            let identity = identity
                .to_le_bytes()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>();
            let matches: Vec<_> = std::fs::read_dir(&fingerprints)
                .unwrap()
                .filter_map(Result::ok)
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with(&format!("{package}-"))
                })
                .filter(|e| {
                    std::fs::read_to_string(e.path().join(format!("lib-{name}")))
                        .is_ok_and(|s| s.trim() == identity)
                })
                .map(|e| {
                    deps.join(format!(
                        "lib{name}-{}.rlib",
                        e.file_name()
                            .to_str()
                            .unwrap()
                            .strip_prefix(&format!("{package}-"))
                            .unwrap()
                    ))
                })
                .filter(|p| p.is_file())
                .collect();
            assert_eq!(matches.len(), 1, "resolve exact current dependency: {name}");
            matches[0].clone()
        };
        let core = library("auto_host_runtime", "auto-host-runtime");
        let serde = library("serde_json", "serde_json");
        let exe = tmp.path().join(if cfg!(windows) {
            "coalesce.exe"
        } else {
            "coalesce"
        });
        let mut native_paths = Vec::new();
        if cfg!(windows) {
            let cargo_home = std::env::var_os("CARGO_HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    std::path::PathBuf::from(std::env::var_os("USERPROFILE").expect("user profile"))
                        .join(".cargo")
                });
            let registry = cargo_home.join("registry/src");
            for registry in std::fs::read_dir(registry)
                .expect("Cargo registry")
                .filter_map(Result::ok)
            {
                for package in std::fs::read_dir(registry.path())
                    .unwrap()
                    .filter_map(Result::ok)
                {
                    let prefix = format!("windows_{}_msvc-", std::env::consts::ARCH);
                    if package.file_name().to_string_lossy().starts_with(&prefix) {
                        native_paths.push(package.path().join("lib"));
                    }
                }
            }
        }
        let mut command = std::process::Command::new("rustc");
        command
            .arg("--edition=2021")
            .arg(&path)
            .arg("-o")
            .arg(&exe)
            .arg("-L")
            .arg(format!("dependency={}", deps.display()))
            .arg("--extern")
            .arg(format!("auto_host_runtime={}", core.display()))
            .arg("--extern")
            .arg(format!("serde_json={}", serde.display()));
        for native in &native_paths {
            command
                .arg("-L")
                .arg(format!("native={}", native.display()));
        }
        let output = command.output().expect("rustc link");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let output = std::process::Command::new(exe).output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// T-07 子批3（F-815-T07-B2-R1-03）`external_backend` 字段消费钉：
    /// 请求在场即权威——值**或缺席**都由请求定，不回读磁盘主声明（无第
    /// 二真源）；legacy 臂（无请求）才读 pac.at `back: { project }`。
    /// run 面会话消费（backend 根=project_root.join(值)，托管形态经
    /// `AUTO_UI_TOOL_VM_BACK_ROOT` 每请求精确条目传 VM 会话子进程）见
    /// run_vm.rs 装配段与 proc_host
    /// `vm_session_env_is_replaced_per_request`（R4-01）。
    #[test]
    fn external_backend_request_is_authoritative_over_disk_decl() {
        use auto_project_model::descriptor::SourceInfo;
        use auto_project_model::{parse_document, GenerationRequest};
        let dir = tempfile::tempdir().expect("tempdir");
        // 磁盘主声明：back -> ./disk-back、exe_name -> disk-bin（与请求
        // 快照不同值，区分性 oracle）。
        std::fs::write(
            dir.path().join("pac.at"),
            "name: \"back-demo\"\nrender: \"vue\"\nexe_name: \"disk-bin\"\nback: { project: \"./disk-back\" }\n",
        )
        .unwrap();
        let parse = |text: &str| {
            GenerationRequest::from_descriptor(
                &parse_document(text, SourceInfo::from_path(dir.path().join("pac.at")))
                    .expect("parse"),
            )
        };
        let with_request_back =
            parse("name: \"back-demo\"\nrender: \"vue\"\nback: { project: \"./request-back\" }\n");
        assert_eq!(
            with_request_back.external_backend.as_deref(),
            Some("./request-back")
        );
        let without_back = parse("name: \"back-demo\"\nrender: \"vue\"\n");
        // 请求在场：值即请求值；请求未声明=缺席（不落回磁盘读取）。
        assert_eq!(
            PacSource::from_request(&with_request_back)
                .external_backend(dir.path())
                .unwrap()
                .as_deref(),
            Some("./request-back")
        );
        assert_eq!(
            PacSource::from_request(&without_back)
                .external_backend(dir.path())
                .unwrap(),
            None,
            "evaluated request is authoritative — no disk fallback read"
        );
        // legacy 臂（无请求）：读磁盘主声明。
        assert_eq!(
            PacSource::legacy()
                .external_backend(dir.path())
                .unwrap()
                .as_deref(),
            Some("./disk-back")
        );
        // 同款请求权威模式钉（T-07 子批3 矩阵 §exe_name）：rust [[bin]]
        // 命名经 PacSource::exe_name（rust_ui.rs:3250）——请求在场即权威。
        let with_exe_name = parse(
            "name: \"back-demo\"\nrender: \"vue\"\nexe_name: \"req-bin\"\nback: { project: \"./x\" }\n",
        );
        assert_eq!(with_exe_name.exe_name.as_deref(), Some("req-bin"));
        let pac_file = dir.path().join("pac.at"); // exe_name 取 pac 文件路径
        assert_eq!(
            PacSource::from_request(&with_exe_name)
                .exe_name(&pac_file)
                .as_deref(),
            Some("req-bin")
        );
        assert_eq!(
            PacSource::from_request(&without_back).exe_name(&pac_file),
            None,
            "request arm carries the request's absence — no disk fallback"
        );
        assert_eq!(
            PacSource::legacy().exe_name(&pac_file).as_deref(),
            Some("disk-bin")
        );
    }

    /// T-07 子批3 R1 复审修正（F-815-T07-B2-R1-03 收口）：
    /// `runtime.window` / `display.title_zh|title` / `runtime.api` /
    /// `dep_roots` 四个 PacSource 读取面的**请求臂消费**钉——生成/运行
    /// 链消费点 = wrap_example（rust_ui.rs:2727-2728 → 生成 main.rs 的
    /// AUTO_VM_WINDOW/AUTO_VM_TITLE 初始化）、run_vm.rs:297（api_is_rust →
    /// VM/Rust 后端默认与 split 分支 → generate_api("rust")+start_api_server）、
    /// resolve_bps_dependencies（rust_ui.rs:2940 → rust 轨 dep 源补充）。
    /// 请求在场即权威（值或缺席都不落盘读）；legacy 臂才读盘。
    #[test]
    fn pac_source_window_title_api_dep_roots_request_arms() {
        use auto_project_model::descriptor::SourceInfo;
        use auto_project_model::{parse_document, GenerationRequest};
        let dir = tempfile::tempdir().expect("tempdir");
        // 盘上声明与请求快照不同值（区分性 oracle）
        std::fs::write(
            dir.path().join("pac.at"),
            "name: \"env-demo\"\nrender: \"rust\"\nwindow: \"640x480\"\ntitle: \"DISK-TITLE\"\napi: \"rust\"\ndep \"disk-dep\" { path: \"./disk-deps\" }\n",
        )
        .unwrap();
        let parse = |text: &str| {
            GenerationRequest::from_descriptor(
                &parse_document(text, SourceInfo::from_path(dir.path().join("pac.at")))
                    .expect("parse"),
            )
        };
        let pac_file = dir.path().join("pac.at");
        let req = parse(
            "name: \"env-demo\"\nrender: \"rust\"\nwindow: \"901x617\"\ntitle_zh: \"REQUEST-ZH\"\ntitle: \"REQUEST-EN\"\ndep \"req-dep\" { path: \"./req-deps\" }\n",
        );
        let src = PacSource::from_request(&req);
        // runtime.window（Size→"WxH"）；display 链 title_zh 优先于 title
        assert_eq!(src.window_env(&pac_file).as_deref(), Some("901x617"));
        assert_eq!(src.title_env(&pac_file).as_deref(), Some("REQUEST-ZH"));
        // 请求未声明 api → false（权威缺席，不落盘读盘上 api:"rust"）
        assert!(!src.api_is_rust(&pac_file));
        // dep_roots 请求臂：相对路径按 project_dir 锚定
        let deps = src.dep_roots(&pac_file, dir.path());
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].0, "req-dep");
        assert_eq!(deps[0].1, dir.path().join("req-deps"));
        // 无 path 的 dep 默认锚 deps/<name>
        let bare = parse("name: \"env-demo\"\nrender: \"rust\"\ndep \"bare\" {}\n");
        let deps2 = PacSource::from_request(&bare).dep_roots(&pac_file, dir.path());
        assert_eq!(deps2.len(), 1);
        assert_eq!(deps2[0].1, dir.path().join("deps").join("bare"));
        // Fit 窗口归一
        let fit = parse("name: \"env-demo\"\nrender: \"rust\"\nwindow: \"fit\"\n");
        assert_eq!(
            PacSource::from_request(&fit)
                .window_env(&pac_file)
                .as_deref(),
            Some("fit")
        );
        // legacy 臂读盘（行为冻结对照）
        let legacy = PacSource::legacy();
        assert_eq!(legacy.window_env(&pac_file).as_deref(), Some("640x480"));
        assert_eq!(legacy.title_env(&pac_file).as_deref(), Some("DISK-TITLE"));
        assert!(legacy.api_is_rust(&pac_file));
    }

    /// PLAN-815 T-04 R1-F01 永久反例：交付闭包完备性静态钉——对
    /// DELIVERY_CRATES 中每个 crate，读其 Cargo.toml 的 [dependencies]/
    /// [build-dependencies] path 项；凡指向本 workspace 兄弟 crate 的
    /// path 依赖必须在 DELIVERY_CRATES 内。R1 首轮 23 项清单漏
    /// auto-project-model/auto-toolchain-core 致交付根 fresh metadata
    /// exit 101——本测试把该缺陷类钉死在源内（真实 bundle 的隔离
    /// metadata 验收另由 driver/收尾证明承载）。
    #[test]
    fn delivery_crates_path_closure_is_complete() {
        // PLAN-831 T-06 起双根布局：UI 仓 crate 在本仓 crates/，语言基础在
        // 兄弟 auto-lang/crates/（与 delivery_crate_source 同序）。
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ui_crates = manifest_dir.parent().unwrap().to_path_buf();
        let lang_crates = manifest_dir
            .join("../../../auto-lang/crates")
            .canonicalize()
            .expect("兄弟 auto-lang/crates 在场（组布局）");
        // PLAN-901 r2/§5.5：交付闭包 web owner crate（auto-web-contract/
        // auto-web）自组内 auto-web 兄弟仓解析。
        let web_crates = manifest_dir
            .join("../../../auto-web/crates")
            .canonicalize()
            .expect("兄弟 auto-web/crates 在场（组布局）");
        for name in DELIVERY_CRATES {
            let local = ui_crates.join(name);
            let manifest_path = if local.join("Cargo.toml").is_file() {
                local.join("Cargo.toml")
            } else if lang_crates.join(name).join("Cargo.toml").is_file() {
                lang_crates.join(name).join("Cargo.toml")
            } else {
                web_crates.join(name).join("Cargo.toml")
            };
            let manifest = std::fs::read_to_string(&manifest_path)
                .unwrap_or_else(|e| panic!("{} manifest unreadable: {e}", name));
            let parsed: toml::Value = toml::from_str(&manifest)
                .unwrap_or_else(|e| panic!("{} manifest unparsable: {e}", name));
            // 投影剥除豁免面：vendored manifest 中被 DeliveryProjectionSpec
            // 逐行剥除的 optional path 依赖（如 auto-lang 的
            // auto-test-case/autodown-core——前者闭包外 optional，后者指向
            // 仓外 auto-down）不经交付解析，无需随包。
            let stripped: Vec<&str> = [
                PROJECTION_AUTO_LANG.strip_deps,
                PROJECTION_AUTO_UI_RUNTIME.strip_deps,
            ]
            .into_iter()
            .flatten()
            .copied()
            .collect();
            let manifest_text = &manifest;
            for section in ["dependencies", "build-dependencies"] {
                let Some(deps) = parsed.get(section).and_then(|v| v.as_table()) else {
                    continue;
                };
                for (dep, spec) in deps {
                    let Some(path) = spec.get("path").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let norm = path.replace(char::from(92), "/");
                    if !norm.starts_with("../") {
                        continue; // 同 crate 内相对资源不经 workspace 解析
                    }
                    // PLAN-831 T-06 跨仓前缀（交付投影改写前后的同一目标语义）：
                    // ../../../auto-lang|auto-ui/crates/<n> → 目标=包名 <n>。
                    let cross = norm
                        .strip_prefix("../../../auto-lang/crates/")
                        .or_else(|| norm.strip_prefix("../../../auto-ui/crates/"));
                    let target: String = match cross {
                        Some(t) => t.to_string(),
                        None => {
                            let t = norm.trim_start_matches("../");
                            if t.contains("..") {
                                continue; // 越出 workspace 的外部 path（如 auto-down）经投影剥除受管
                            }
                            t.to_string()
                        }
                    };
                    if stripped
                        .iter()
                        .any(|line| line.contains(&format!("{dep} = ")))
                    {
                        continue; // 投影 spec 已剥除该行
                    }
                    // PLAN-901：仓根 vendor 树（如 auto-test-case 的冻结
                    // parser）按 DELIVERY_VENDOR_TREES 随包，非 crates/ 成员。
                    if DELIVERY_VENDOR_TREES.iter().any(|(_, dst)| *dst == target) {
                        continue;
                    }
                    let target = target.split('/').next().unwrap_or(&target).to_string();
                    if target == name {
                        continue;
                    }
                    assert!(
                        DELIVERY_CRATES.contains(&target.as_str()),
                        "{name} 的 path 依赖 {target} 不在 DELIVERY_CRATES 且无投影剥除——交付根 fresh metadata 将 exit 101（R1-F01 缺陷类）"
                    );
                }
            }
            let _ = manifest_text;
        }
    }

    use super::*;
    // PLAN-815 T-04: freshness pure helpers moved to auto-api-gen (api_gen).
    use auto_api_gen::api_gen::{assembly_freshness, lock_freshness};

    /// PLAN-815 T-04 随迁：image stdlib 共享 runtime feature 的 UI 侧断言
    /// （原 api_gen::image_stdlib_codegen_uses_shared_runtime_feature 的
    /// rust_ui 半部——api 侧留 auto-api-gen）。
    #[test]
    fn image_stdlib_ui_cargo_uses_shared_runtime_feature() {
        let ui_cargo = generate_cargo_toml("image-ui", Path::new("."), &PacSource::legacy());
        assert!(ui_cargo.contains("auto-ui-runtime/ui-iced"));
        assert!(!ui_cargo.contains("auto-lang.workspace = true"));
    }

    /// PLAN-738 R5-01：workspace lock 新鲜度真值表（严格比较）。首次
    /// 物化（absent→实际值）**不在纯函数层豁免**——由 backend_generation_
    /// is_fresh 的绑定分支处理（判新鲜的同时把实际 lock 身份写回收据，
    /// 一次性收敛；R5 反例：纯 absent 豁免会永久放行后续漂移）。旧收据
    /// 缺字段（None）/lock 消失/值漂移均保守再生。
    #[test]
    fn lock_freshness_truth_table() {
        assert!(lock_freshness(Some("a1b2"), Some("a1b2")));
        assert!(!lock_freshness(Some("a1b2"), Some("c3d4")));
        assert!(!lock_freshness(Some("a1b2"), Some("absent")));
        // 纯函数层 absent≠实值：首启豁免只经门内绑定分支（见
        // review738_r5_lock_binding_state_machine 状态机测试）。
        assert!(!lock_freshness(Some("absent"), Some("c3d4")));
        assert!(lock_freshness(Some("absent"), Some("absent")));
        assert!(!lock_freshness(None, Some("a1b2")));
        assert!(!lock_freshness(Some("absent"), None));
        assert!(!lock_freshness(None, None));
    }

    /// PLAN-738 R5-01：lock 一次绑定状态机——真实 generate_api + 隔离
    /// workspace：生成时 absent → 首次物化 fresh 且收据绑定实际 lock 身份
    /// → 依赖版本漂移/lock 删除/收据缺字段均陈旧。反例源自 R5 补充复审
    /// 探针（738-review-r5-probe.py）。
    #[test]
    fn review738_r5_lock_binding_state_machine() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        let isolated_workspace = dir.path().join("workspace");
        std::fs::create_dir_all(project.join("src/back")).unwrap();
        std::fs::write(
            project.join("pac.at"),
            "{ name: \"review738-r5-lock\", scene: \"workspace\" }",
        )
        .unwrap();
        std::fs::write(
            project.join("src/back/api.at"),
            "#[api(method = \"GET\", path = \"/api/answer\")]
pub fn answer() int { return 42 }
",
        )
        .unwrap();
        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                match &self.0 {
                    Some(value) => std::env::set_var("AUTO_RUST_WORKSPACE", value),
                    None => std::env::remove_var("AUTO_RUST_WORKSPACE"),
                }
            }
        }
        let _restore = Restore(std::env::var_os("AUTO_RUST_WORKSPACE"));
        std::env::set_var("AUTO_RUST_WORKSPACE", &isolated_workspace);
        auto_web::generate_api(&project, "rust").unwrap();
        let ws = ensure_shared_workspace(&project);
        let receipt_path = ws
            .join(auto_api_gen::generated_build::member_dir_name(
                &project,
                MemberRole::Back,
            ))
            .join("generation.json");
        let read_lock_field = || {
            serde_json::from_str::<serde_json::Value>(
                &std::fs::read_to_string(&receipt_path).unwrap(),
            )
            .unwrap()["workspace_lock"]
                .as_str()
                .unwrap()
                .to_string()
        };
        assert_eq!(read_lock_field(), "absent", "生成时尚无 lock");
        assert!(backend_generation_is_fresh(&project), "无 lock 物化时新鲜");
        let lock_path = ws.join("Cargo.lock");
        let lock_v1 = "version = 4

[[package]]
name = \"review-runtime\"
version = \"0.1.0\"
";
        std::fs::write(&lock_path, lock_v1).unwrap();
        assert!(
            backend_generation_is_fresh(&project),
            "首次物化（确定性派生）新鲜"
        );
        let bound = read_lock_field();
        assert_eq!(
            bound,
            format!("{:x}", auto_api_gen::api_gen::fnv1a(lock_v1.as_bytes())),
            "首次物化必须把实际 lock 身份绑定进收据"
        );
        assert!(backend_generation_is_fresh(&project), "绑定后同内容仍新鲜");
        let lock_v2 = "version = 4

[[package]]
name = \"review-runtime\"
version = \"0.2.0\"
";
        std::fs::write(&lock_path, lock_v2).unwrap();
        assert!(
            !backend_generation_is_fresh(&project),
            "依赖版本漂移必须拒绝旧收据"
        );
        std::fs::remove_file(&lock_path).unwrap();
        assert!(!backend_generation_is_fresh(&project), "lock 删除必须陈旧");
        std::fs::write(&lock_path, lock_v1).unwrap();
        let mut receipt = serde_json::from_str::<serde_json::Value>(
            &std::fs::read_to_string(&receipt_path).unwrap(),
        )
        .unwrap();
        receipt.as_object_mut().unwrap().remove("workspace_lock");
        std::fs::write(&receipt_path, receipt.to_string()).unwrap();
        assert!(
            !backend_generation_is_fresh(&project),
            "旧收据缺字段=不可核验，保守陈旧"
        );
    }

    /// P738-R9-01 fail-closed + R11-01 三态身份：NotFound=Ok(None)（调用
    /// 方归 absent）；成功读取（含零字节）=Ok(Some(实际内容指纹))——空
    /// 文件也是实际身份 811c9dc5，不与 absent 合并；权限/IO 错误=Err
    /// （不可核验，不冒充 absent）。
    #[test]
    fn workspace_lock_identity_three_states() {
        assert_eq!(
            workspace_lock_identity(Ok(vec![1, 2])).unwrap(),
            Some(format!("{:x}", auto_api_gen::api_gen::fnv1a(&[1, 2])))
        );
        // R11 反例锚：零字节文件=实际内容身份，两端同口径。
        assert_eq!(
            workspace_lock_identity(Ok(Vec::new())).unwrap(),
            Some("811c9dc5".to_string())
        );
        assert_eq!(
            workspace_lock_identity(Err(std::io::Error::from(std::io::ErrorKind::NotFound)))
                .unwrap(),
            None
        );
        assert!(workspace_lock_identity(Err(std::io::Error::from(
            std::io::ErrorKind::PermissionDenied
        )))
        .is_err());
        // 端到端语义：recorded=absent × 读错误（→None）必须陈旧。
        assert!(!lock_freshness(Some("absent"), None));
    }

    /// P738-R11-01：空 lock 生成/消费身份对拍矩阵——生成端收据与复用门
    /// 对同一空文件必须记同一实际身份（811c9dc5）；absent→空文件一次绑定；
    /// 同空文件再生成后未变输入不得判 stale（R11 反例转正：修复前门把空
    /// 文件归 absent，与收据指纹永不相等 → 永久陈旧）；此后非空漂移/
    /// 删除/非 NotFound 读错误均陈旧。真实 generate_api +
    /// backend_generation_is_fresh，隔离 workspace（沿 R5 状态机测试形态）。
    #[test]
    fn review751_empty_lock_identity_matrix() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        let isolated_workspace = dir.path().join("workspace");
        std::fs::create_dir_all(project.join("src/back")).unwrap();
        std::fs::write(
            project.join("pac.at"),
            "{ name: \"plan751-empty-lock\", scene: \"workspace\" }",
        )
        .unwrap();
        std::fs::write(
            project.join("src/back/api.at"),
            "#[api(method = \"GET\", path = \"/api/answer\")]
pub fn answer() int { return 42 }
",
        )
        .unwrap();
        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                match &self.0 {
                    Some(value) => std::env::set_var("AUTO_RUST_WORKSPACE", value),
                    None => std::env::remove_var("AUTO_RUST_WORKSPACE"),
                }
            }
        }
        let _restore = Restore(std::env::var_os("AUTO_RUST_WORKSPACE"));
        std::env::set_var("AUTO_RUST_WORKSPACE", &isolated_workspace);
        auto_web::generate_api(&project, "rust").unwrap();
        let ws = ensure_shared_workspace(&project);
        let receipt_path = ws
            .join(auto_api_gen::generated_build::member_dir_name(
                &project,
                MemberRole::Back,
            ))
            .join("generation.json");
        let read_lock_field = || {
            serde_json::from_str::<serde_json::Value>(
                &std::fs::read_to_string(&receipt_path).unwrap(),
            )
            .unwrap()["workspace_lock"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let lock_path = ws.join("Cargo.lock");
        // 1) 生成时尚无 lock：收据 absent，门新鲜。
        assert_eq!(read_lock_field(), "absent", "生成时尚无 lock");
        assert!(backend_generation_is_fresh(&project), "无 lock 物化时新鲜");
        // 2) 空文件出现：门新鲜（一次绑定），收据绑定实际身份 811c9dc5。
        std::fs::write(&lock_path, b"").unwrap();
        assert!(
            backend_generation_is_fresh(&project),
            "absent→空文件首次物化必须新鲜（一次绑定）"
        );
        assert_eq!(
            read_lock_field(),
            format!("{:x}", auto_api_gen::api_gen::fnv1a(b"")),
            "空文件必须绑定实际内容身份（811c9dc5），不得归 absent"
        );
        assert!(
            backend_generation_is_fresh(&project),
            "绑定后同空文件仍新鲜"
        );
        // 3) R11 反例转正：同一空文件上再生成——收据仍记 811c9dc5（两端
        //    一致），业务与 lock 均未变，门必须新鲜。
        auto_web::generate_api(&project, "rust").unwrap();
        assert_eq!(
            read_lock_field(),
            format!("{:x}", auto_api_gen::api_gen::fnv1a(b"")),
            "生成端对空文件必须记同一实际身份（两端一致）"
        );
        assert!(
            backend_generation_is_fresh(&project),
            "空 lock 再生成成功后未变输入不得判 stale"
        );
        // 4) 非空漂移：陈旧。
        std::fs::write(&lock_path, b"version = 4\n").unwrap();
        assert!(
            !backend_generation_is_fresh(&project),
            "空→非空内容漂移必须陈旧"
        );
        // 5) 删除：陈旧（已绑定实际身份后消失≠absent/absent）。
        std::fs::remove_file(&lock_path).unwrap();
        assert!(!backend_generation_is_fresh(&project), "lock 删除必须陈旧");
        // 6) 非 NotFound 读错误（目录占位）：不可核验=保守陈旧（R9-01）。
        std::fs::create_dir(&lock_path).unwrap();
        assert!(
            !backend_generation_is_fresh(&project),
            "读错误（非 NotFound）不可核验，保守陈旧"
        );
        std::fs::remove_dir(&lock_path).unwrap();
    }

    /// Only two known equal fingerprints prove assembly freshness.
    #[test]
    fn assembly_freshness_truth_table() {
        assert!(!assembly_freshness(None, None), "缺少两侧身份不能证明新鲜");
        assert!(
            assembly_freshness(Some("aaaa00000000bbbb"), Some("aaaa00000000bbbb")),
            "指纹相等=新鲜"
        );
        assert!(
            !assembly_freshness(Some("aaaa000000000000"), Some("bbbb000000000000")),
            "指纹漂移（改 stdlib 但 api.at 不变）=陈旧"
        );
        assert!(
            !assembly_freshness(None, Some("aaaa000000000000")),
            "旧产物无 assembly 字段而当前可算=陈旧（门升级首查再生收敛）"
        );
        assert!(
            !assembly_freshness(Some("aaaa000000000000"), None),
            "收据有而当前不可算=无法核验，保守陈旧"
        );
    }

    /// PLAN-031 T-06：生成 main 的 rqhost 臂在场——`--autodesk-rqhost`
    /// 标记解析 + `ClientTarget::Rqhost`（rendezvous 采纳 + exit-on-EOF
    /// 策略档）；直连/broker 既有臂零变化（I2 内容面）。
    #[test]
    fn generated_main_has_rqhost_gate() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("p031-app");
        std::fs::create_dir_all(project.join("src").join("front")).unwrap();
        std::fs::write(
            project.join("src").join("front").join("app.at"),
            "widget P031Counter { model { var count int = 0 } view { text `c: ${.count}` } }\n",
        )
        .unwrap();
        let components = "use auto_ui_runtime::ui::{Component, View};\npub struct P031Counter { pub count: i64 }\nimpl Component for P031Counter { type Msg = i64; fn view(&self) -> View<Self::Msg> { View::new() } }\n";
        let main_rs = wrap_example("p031-app", components, &project, &PacSource::legacy());
        assert!(main_rs.contains(r##"--autodesk-rqhost""##), "标记解析在场");
        assert!(
            main_rs.contains("ClientTarget::Rqhost"),
            "Rqhost 目标臂在场"
        );
        // 既有直连/broker 臂不回退（I2）。
        assert!(main_rs.contains("ClientTarget::Direct"));
        assert!(main_rs.contains("ClientTarget::Broker"));
    }

    #[test]
    fn p060_native_receipt_tracks_embedded_backend_content_and_file_set() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::write(root.join("pac.at"), "name: \"backend-inputs\"\n").unwrap();
        fs::create_dir_all(root.join("src/back")).unwrap();
        fs::create_dir_all(root.join("back")).unwrap();
        fs::write(root.join("src/back/api.at"), "type Reply { value int }\n").unwrap();
        let chosen = root.join("src/back/db.at");
        fs::write(&chosen, "pub fn value() int { 1 }\n").unwrap();
        fs::write(root.join("back/db.at"), "ignored fallback\n").unwrap();
        let first = front_input_hashes(root, &PacSource::legacy()).unwrap();
        let managed = resolve_managed_front(root).unwrap();
        fs::create_dir_all(managed.member_dir.join("src")).unwrap();
        fs::write(
            managed.member_dir.join("Cargo.toml"),
            generate_cargo_toml("backend-inputs", root, &PacSource::legacy()),
        )
        .unwrap();
        fs::write(
            managed.member_dir.join("src/main.rs"),
            "// freshness fixture\n",
        )
        .unwrap();
        write_front_receipt(root, &managed, &PacSource::legacy(), None).unwrap();
        assert_eq!(
            front_needs_regeneration(root, &managed, &PacSource::legacy()).unwrap(),
            (false, false),
            "the unchanged receipt is an accepted control"
        );
        let receipt_path = managed.member_dir.join("generation.json");
        for stale in ["front-layout/v13", "front-layout/v14"] {
            let mut old_receipt: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(&receipt_path).unwrap()).unwrap();
            let identity = old_receipt["generator"]
                .as_str()
                .unwrap()
                .replace(FRONT_LAYOUT_VERSION, stale);
            assert_ne!(identity, old_receipt["generator"].as_str().unwrap());
            old_receipt["generator"] = identity.into();
            fs::write(&receipt_path, serde_json::to_vec(&old_receipt).unwrap()).unwrap();
            assert_eq!(
                front_needs_regeneration(root, &managed, &PacSource::legacy()).unwrap(),
                (false, true),
                "stale native generation {stale} must rebuild with unchanged app input"
            );
            write_front_receipt(root, &managed, &PacSource::legacy(), None).unwrap();
        }

        fs::write(&chosen, "pub fn value() int { 2 }\n").unwrap();
        let changed = front_input_hashes(root, &PacSource::legacy()).unwrap();
        assert_ne!(
            first, changed,
            "back-only content changes must invalidate a native artifact"
        );
        assert_eq!(
            front_needs_regeneration(root, &managed, &PacSource::legacy()).unwrap(),
            (false, true),
            "the actual managed reuse gate must request code regeneration"
        );
        assert!(
            !changed.contains_key("back/db.at"),
            "src/back must win like parse_api_module"
        );
        fs::write(root.join("README.md"), "unrelated\n").unwrap();
        assert_eq!(
            changed,
            front_input_hashes(root, &PacSource::legacy()).unwrap()
        );
        let extra = root.join("src/back/companion.at");
        fs::write(&extra, "pub fn extra() int { 3 }\n").unwrap();
        assert_ne!(
            changed,
            front_input_hashes(root, &PacSource::legacy()).unwrap()
        );
        fs::remove_file(&extra).unwrap();
        assert_eq!(
            changed,
            front_input_hashes(root, &PacSource::legacy()).unwrap()
        );
        fs::remove_file(&chosen).unwrap();
        assert_ne!(
            changed,
            front_input_hashes(root, &PacSource::legacy()).unwrap()
        );
        fs::remove_file(root.join("src/back/api.at")).unwrap();
        fs::remove_dir(root.join("src/back")).unwrap();
        let fallback = front_input_hashes(root, &PacSource::legacy()).unwrap();
        assert!(
            fallback.contains_key("back/db.at"),
            "legacy back directory must also be tracked"
        );
        fs::remove_file(root.join("back/db.at")).unwrap();
        fs::remove_dir(root.join("back")).unwrap();
        fs::write(root.join("back"), "not a readable backend directory").unwrap();
        assert!(
            front_input_hashes(root, &PacSource::legacy()).is_err(),
            "backend input read failure cannot issue a reduced receipt"
        );
    }

    #[test]
    fn p060_native_http_profile_is_recorded_and_bound_in_generated_main() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("pac.at"), "name: \"http-profile\"\n").unwrap();
        let base = crate::util::http_base_url();
        let generated = wrap_example(
            "http-profile",
            "pub struct App {}",
            tmp.path(),
            &PacSource::legacy(),
        );
        assert!(generated.contains(&format!("const __AT_HTTP_BASE: &str = {base:?};")));
        let inputs = front_input_hashes(tmp.path(), &PacSource::legacy()).unwrap();
        let (key, digest) = native_http_profile_input(&base);
        assert_eq!(
            inputs.get(&key),
            Some(&digest),
            "the profile baked into main must participate in cache identity"
        );
        assert_ne!(
            native_http_profile_input("http://127.0.0.1:17823"),
            native_http_profile_input("http://127.0.0.1:17824"),
            "changing the selected backend must invalidate reuse"
        );
    }

    /// PLAN-693 T-01/T-03：生成 main 的三模式 CLI 臂在场——`--render-mode`/
    /// `-q`/`--rq` 解析与优先级链单源调用、rq 臂（exe 侧 ensure 孵化 +
    /// remote 帧宿主）、desktop 臂（`--desktop-endpoint` 缺席报错 + 不孵化
    /// 目标）；旧孵化臂零变化（I2）+ ClientOpts `remote:` 字段归位
    ///（PLAN-683 E0063 潜伏缺口根修 pin——生成物无日档编译门，字符串
    /// 锚点即最小防线）。
    #[test]
    fn generated_main_has_tri_mode_cli_gate() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("p693-app");
        std::fs::create_dir_all(project.join("src").join("front")).unwrap();
        std::fs::write(
            project.join("src").join("front").join("app.at"),
            "widget P693App { model { var count int = 0 } view { text `c: ${.count}` } }\n",
        )
        .unwrap();
        let components = "use auto_ui_runtime::ui::{Component, View};\npub struct P693App { pub count: i64 }\nimpl Component for P693App { type Msg = i64; fn view(&self) -> View<Self::Msg> { View::new() } }\n";
        let main_rs = wrap_example("p693-app", components, &project, &PacSource::legacy());
        // 三模式 CLI 解析 + 优先级链单源调用（CLI > env > pac > 独立轨）。
        assert!(
            main_rs.contains("render_cli::parse_render_cli"),
            "解析单源在场"
        );
        assert!(
            main_rs.contains("render_cli::resolve_render_base"),
            "优先级链单源在场"
        );
        // rq 臂：exe 侧孵化保活 + Rqhost 采纳。
        assert!(
            main_rs.contains("rqhost::ensure_rqhost_ready"),
            "exe 侧孵化在场"
        );
        assert!(main_rs.contains("ClientTarget::Rqhost"));
        // desktop 臂：不孵化直连 + 端点缺席报错（AC-03 生成面）。
        assert!(main_rs.contains("ClientTarget::Desktop"));
        assert!(main_rs.contains("--desktop-endpoint"));
        assert!(main_rs.contains("请先启动虚拟桌面"));
        // remote 字段归位（E0063 根修 pin）：rq/desktop 两臂 true + 旧臂 false。
        assert_eq!(
            main_rs.matches("remote: true").count(),
            2,
            "rq/desktop 臂 remote 帧宿主"
        );
        assert!(main_rs.contains("remote: false"), "旧孵化臂 E0063 归位");
        // PLAN-694 T-01 认领对称性 pin：rq/desktop 两臂消费 `--app386=`
        // 覆盖 Hello app_name（宿主 spawn 认领按目录名匹配同源——旧臂
        // 同款语义；缺席臂 = 认领错配潜伏缺口）。
        assert_eq!(
            main_rs.matches(r#"strip_prefix("--app386=")"#).count(),
            3,
            "rq/desktop/旧臂三方言同消费 --app386"
        );
        // 既有直连/broker 臂不回退（I2）。
        assert!(main_rs.contains("ClientTarget::Direct"));
        assert!(main_rs.contains("ClientTarget::Broker"));
    }

    /// PLAN-609 T-A1 三段：①theme{} 声明经 boot 路径激活合成主题
    /// （theme_name=声明名、resolve 走合成体、mode/accent 不被清写）；
    /// ②无声明零变化；③坏 extends compose 失败容错回退。
    /// ACTIVE_THEME/DARK_MODE/ACCENT_NAME 均 thread-local —— nextest
    /// 每测独立进程天然隔离。
    #[test]
    fn vm_boot_pac_theme_decl_activates_composed() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("p609-app");
        std::fs::create_dir_all(project.join("src").join("front")).unwrap();
        std::fs::write(
            project.join("pac.at"),
            "name: \"p609-app\"\ntheme: {\n    name: \"brand-x\"\n    extends: \"stella\"\n    mode: \"auto\"\n    colors: {\n        primary: \"#8b5cf6\"\n    }\n}\n",
        )
        .unwrap();

        // ① 声明激活：合成名上槽，resolve 走合成体（VM face == 合成体 face;
        // hex 声明经 HSL 域往返,字节保真在合成体本体断言）。
        let activated = apply_pac_theme_decl(&project).expect("声明应激活");
        assert_eq!(activated, "brand-x", "激活名=声明名");
        assert_eq!(
            auto_ui_compiler::style::theme::theme_name(),
            "brand-x",
            "theme_name 返回合成主题名"
        );
        let composed =
            auto_ui_compiler::style::theme::active_composed().expect("合成主题在 ACTIVE_THEME 槽");
        let expected_primary =
            auto_ui_compiler::design_tokens::decl::normalize_value("#8b5cf6").expect("声明值合法");
        assert!(
            composed.light.iter().any(|(t, v)| *t
                == auto_ui_compiler::style::theme::registry::TokenName::Primary
                && v == &expected_primary),
            "合成体 primary = 声明色规范化值（normalize hex→HSL 串）"
        );
        assert_eq!(
            auto_ui_compiler::style::theme::active_theme_rgb(
                auto_ui_compiler::style::theme::registry::TokenName::Primary,
                false,
            ),
            composed.resolve_rgb(
                auto_ui_compiler::style::theme::registry::TokenName::Primary,
                false,
            ),
            "VM resolve 走合成体（与合成体自身解析同值）"
        );

        // ①b 优先级成文：声明激活不清写 mode/accent（env 种子语义位不动）。
        assert!(
            auto_ui_compiler::style::theme::dark_mode(),
            "DARK_MODE 不被声明清写"
        );
        assert_eq!(
            auto_ui_compiler::style::theme::accent_name(),
            "indigo",
            "ACCENT_NAME 不被声明清写"
        );
    }

    #[test]
    fn vm_boot_no_theme_decl_zero_change() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("p609-plain");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("pac.at"), "name: \"p609-plain\"\n").unwrap();

        let before = auto_ui_compiler::style::theme::theme_name();
        assert_eq!(apply_pac_theme_decl(&project), None, "无声明 → 无激活");
        assert_eq!(
            auto_ui_compiler::style::theme::theme_name(),
            before,
            "无声明零变化（内置缺省链不动）"
        );

        // pac.at 缺失同律（run_vm_ui 对独立于 pac 的路径零变化）。
        let empty = tmp.path().join("p609-nopac");
        std::fs::create_dir_all(&empty).unwrap();
        assert_eq!(apply_pac_theme_decl(&empty), None, "pac.at 缺失零变化");
    }

    #[test]
    fn vm_boot_bad_theme_decl_falls_back() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("p609-bad");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(
            project.join("pac.at"),
            "name: \"p609-bad\"\ntheme: {\n    name: \"broken\"\n    extends: \"no-such-base\"\n}\n",
        )
        .unwrap();

        let before = auto_ui_compiler::style::theme::theme_name();
        assert_eq!(
            apply_pac_theme_decl(&project),
            None,
            "compose 失败（extends 非内置）→ 不激活"
        );
        assert_eq!(
            auto_ui_compiler::style::theme::theme_name(),
            before,
            "坏声明回退内置缺省，不 panic 不换槽"
        );
    }

    /// Stage B P-2：落点解析序三分支——env 权威 / 框架内项目=共享 ws（零
    /// 变化）/ 仓外项目=project-local。框架内检测用 worktree 内真实路径
    /// （CWD 上行探测命中本仓根），仓外用 temp 目录（必然在框架根之外）。
    #[test]
    fn rust_workspace_resolution_order() {
        std::env::remove_var("AUTO_RUST_WORKSPACE");
        // 仓外：temp 项目 → project-local。
        let tmp = tempfile::tempdir().unwrap();
        let out_project = tmp.path().join("auto-out-app");
        std::fs::create_dir_all(&out_project).unwrap();
        assert_eq!(
            resolve_rust_workspace_dir(&out_project),
            out_project.join("rust-workspace"),
            "仓外项目落 project-local"
        );
        // 框架内：语言仓（rust-workspace 单源 owner）下的真实路径 → 共享
        // 工作区（PLAN-831 T-09：tools 迁独立 UI 仓后 cwd 不再是"框架内"
        // 项目——样本改经解析序定位语言仓根，语义断言不变）。
        let in_project =
            find_lang_repo_root(&std::env::current_dir().unwrap()).expect("lang repo via 解析序");
        assert_eq!(
            resolve_rust_workspace_dir(&in_project),
            get_rust_workspace_dir(),
            "框架内项目保持共享工作区"
        );
        // env 设置即权威。
        std::env::set_var("AUTO_RUST_WORKSPACE", "D:/custom-ws");
        assert_eq!(
            resolve_rust_workspace_dir(&out_project),
            PathBuf::from("D:/custom-ws")
        );
        std::env::remove_var("AUTO_RUST_WORKSPACE");
    }

    /// Stage B P-2：仓外项目 ensure——ws 落 project-local + rel 锚点从实际
    /// 落点计算 + **框架共享工作区 Cargo.toml 字节不变**（V4 零污染）。
    #[test]
    fn ensure_workspace_lands_project_local() {
        std::env::remove_var("AUTO_RUST_WORKSPACE");
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("kanban-fake");
        std::fs::create_dir_all(&project).unwrap();
        let fw_ws_cargo = get_rust_workspace_dir().join("Cargo.toml");
        let fw_before = std::fs::read_to_string(&fw_ws_cargo).ok();

        let ws = ensure_shared_workspace(&project);
        assert_eq!(ws, project.join("rust-workspace"), "落点 project-local");
        let manifest =
            std::fs::read_to_string(ws.join("Cargo.toml")).expect("workspace Cargo.toml written");
        assert!(manifest.contains("[workspace]"), "虚拟 manifest 在案");
        // rel 锚点：从 temp 落点指向 auto-lang（temp 布局无兄弟 auto-lang，
        // 走 fallback 字面量——断言其存在即可；真实布局由 586/583 实证覆盖）。
        assert!(
            manifest.contains("auto-lang = { path = "),
            "path 依赖注入在案"
        );
        assert!(
            std::fs::read_to_string(ws.join(".cargo").join("config.toml"))
                .map(|c| c.contains("target-dir"))
                .unwrap_or(false),
            "target-dir 共享缓存在案"
        );
        // V4：框架共享工作区零触碰。
        let fw_after = std::fs::read_to_string(&fw_ws_cargo).ok();
        assert_eq!(fw_before, fw_after, "框架 ws Cargo.toml 字节不变");
        // 幂等：二次 ensure 落点不变。
        assert_eq!(ensure_shared_workspace(&project), ws);
    }

    /// PLAN-910（取代 PLAN-039 T-05 发现臂⑤的"ws 本地 target"规则）：
    /// 无框架祖先的 app 仓布局（temp 落点同构）target-dir 落**实际选中
    /// producer** 的受管生成缓存根 `<producer>/target/generated-consumers/
    /// <ctx8>`——与该 workspace 的 path 依赖同一棵真实树，不再是当年的
    /// 幻影相对路径；exe 发现改走收据（published exe），不依赖约定路径。
    #[test]
    fn app_repo_layout_targets_managed_producer_root() {
        std::env::remove_var("AUTO_RUST_WORKSPACE");
        std::env::remove_var(auto_api_gen::generated_build::TARGET_ROOT_ENV);
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("minesweeper-fake");
        std::fs::create_dir_all(&project).unwrap();
        let ws = ensure_shared_workspace(&project);
        let config = std::fs::read_to_string(ws.join(".cargo").join("config.toml"))
            .expect("config.toml written");
        let target_line = config
            .lines()
            .find(|l| l.starts_with("target-dir = "))
            .expect("target-dir line");
        let target_rel = target_line
            .trim_start_matches("target-dir = ")
            .trim_matches('"');
        let resolved = std::fs::canonicalize(ws.join(target_rel))
            .or_else(|_| std::fs::canonicalize(PathBuf::from(target_rel)))
            .or_else(|_| {
                // The root is created on first build; its parent chain (the
                // producer's target/generated-consumers) must already be a
                // real location, not a phantom guess.
                let candidate = if PathBuf::from(target_rel).is_absolute() {
                    PathBuf::from(target_rel)
                } else {
                    ws.join(target_rel)
                };
                std::fs::create_dir_all(&candidate).unwrap();
                std::fs::canonicalize(&candidate)
            })
            .expect("managed root resolvable");
        let text = resolved.to_string_lossy().replace('\\', "/");
        assert!(
            text.contains("/target/generated-consumers/"),
            "受管生成缓存根在案:\n{config}\nresolved={text}"
        );
        // The owning producer is the selected language source (compiled-in or
        // discovered), which must really contain crates/auto-lang.
        let producer = resolved
            .ancestors()
            .nth(3)
            .expect("producer root above target/generated-consumers/<ctx8>");
        assert!(
            producer.join("crates").join("auto-lang").exists(),
            "producer 树真实存在: {}",
            producer.display()
        );
        // The managed root is never the producer's own tool target.
        assert_ne!(resolved, producer.join("target"));
    }

    #[test]
    fn test_to_snake_case() {
        assert_eq!(to_snake_case("MyApp"), "my_app");
        assert_eq!(to_snake_case("HelloWorld"), "hello_world");
        assert_eq!(to_snake_case("App"), "app");
        assert_eq!(to_snake_case("already_snake"), "already_snake");
        assert_eq!(to_snake_case("lowercase"), "lowercase");
    }

    #[test]
    fn test_extract_main_widget_prefers_app() {
        let code = r#"
pub struct Counter {
    pub count: i32,
}

pub struct App {
    pub title: String,
}
"#;
        assert_eq!(extract_main_widget(code), "App");
    }

    #[test]
    fn test_extract_main_widget_fallback_first_struct() {
        let code = r#"
pub struct Counter {
    pub count: i32,
}

pub struct Timer {
    pub seconds: i32,
}
"#;
        assert_eq!(extract_main_widget(code), "Counter");
    }

    #[test]
    fn test_extract_main_widget_empty() {
        let code = "// no structs here";
        assert_eq!(extract_main_widget(code), "App");
    }

    #[test]
    fn test_parse_pac_name() {
        let dir = std::env::temp_dir().join("auto_test_pac");
        fs::create_dir_all(&dir).ok();
        let pac_path = dir.join("pac.at");
        fs::write(&pac_path, r#"name: "TestProject""#).ok();
        assert_eq!(parse_pac_name(&pac_path), Some("TestProject".to_string()));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn test_gen_015_notes_rust() {
        // Quick generation test for 015-notes Rust UI code
        let project_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("examples")
            .join("ui")
            .join("015-notes");
        if !project_dir.exists() {
            eprintln!("Skipping: project dir not found at {:?}", project_dir);
            return;
        }
        let result = super::generate_rust_ui(&project_dir, None, false);
        match result {
            Ok(()) => println!("Generation succeeded!"),
            Err(e) => panic!("Generation failed: {}", e),
        }
    }

    /// PLAN-648 T-03 生成器行为锁定 ①:db.at 吸收臂优先于 CRUD 原型。
    /// api.at 端点在 db.at 有同名实现且标量面 → 生成的 merged client
    /// 直接委托 `db::<fn>`,零 API_DATA 运行时触碰(路由语义 = 真实现)。
    #[test]
    fn rust_ui_resolves_http_resource_identity_before_generating_wrappers() {
        let app = tempfile::tempdir().unwrap();
        let back = app.path().join("src/back");
        std::fs::create_dir_all(&back).unwrap();
        std::fs::write(back.join("api.at"), r#"
pub type FileResponse = { label: str }

#[api(method = "GET", path = "/label")]
pub fn read_label() FileResponse { return FileResponse { label: "hello" } }

#[api(method = "GET", path = "/download")]
pub fn download() http.FileResponse { return http.file_response("sample.txt", "{}") }
"#).unwrap();

        let code = super::generate_api_client(app.path(), &["read_label".into()]).unwrap();
        assert!(code.contains("fn read_label("), "{code}");
        assert!(!code.contains("fn download("), "{code}");
        let error = super::generate_api_client(app.path(), &["download".into()]).unwrap_err();
        assert!(error.to_string().contains("endpoint download requires a resource HTTP client"));
    }

    #[test]
    fn merged_api_preserves_authored_async_resource_and_its_companion() {
        let app = tempfile::tempdir().unwrap();
        let back = app.path().join("src/back");
        std::fs::create_dir_all(&back).unwrap();
        std::fs::write(back.join("db.at"), "pub fn seed() int { return 1 }\n").unwrap();
        std::fs::write(
            back.join("upload_impl.at"),
            r#"pub fn reject() UploadReceipt {
    return http.upload_error(409, "conflict")
}
"#,
        )
        .unwrap();
        std::fs::write(
            back.join("api.at"),
            r#"pub type Note = { body: str }

use upload_impl

#[api(method = "GET", path = "/note")]
pub fn note() Note { return Note { body: "draft" } }

#[api(method = "POST", path = "/upload")]
pub fn upload(req UploadRequest) ~UploadReceipt { return upload_impl.reject() }
"#,
        )
        .unwrap();
        let contract = super::parse_api_module(app.path()).expect("API contract");
        let absorbed = super::merged_absorb(app.path(), &contract).expect("strict merged backend");
        let implementation = absorbed
            .modules
            .iter()
            .find(|(name, _)| name == "api_impl")
            .unwrap();
        assert!(implementation.1.contains("async fn upload("), "{}", implementation.1);
        assert!(implementation.1.contains("crate::upload_impl::reject()"), "{}", implementation.1);
        let mut lines = implementation.1.lines();
        assert!(lines.next().is_some_and(|line| line.starts_with("#![allow")));
        assert_eq!(lines.next(), Some("use crate::types::*;"));
        assert!(absorbed.modules.iter().any(|(name, _)| name == "upload_impl"));
    }

    #[test]
    fn merged_api_client_db_absorption_wins_over_crud() {
        let tmp = tempfile::tempdir().unwrap();
        let back = tmp.path().join("src").join("back");
        std::fs::create_dir_all(&back).unwrap();
        std::fs::write(
            back.join("api.at"),
            r#"
#[api(method = "GET", path = "/api/ping")]
pub fn ping() int {
    return 0
}
"#,
        )
        .unwrap();
        std::fs::write(
            back.join("db.at"),
            r#"
pub fn ping() int {
    return 42
}
"#,
        )
        .unwrap();
        let module = super::parse_api_module(tmp.path()).expect("api module parses");
        let code = super::generate_merged_api_client(
            &module,
            tmp.path(),
            &super::generate_api_type_structs(&module),
        );
        assert!(
            code.contains("db::ping"),
            "absorption arm should delegate ping to db::ping, got:\n{}",
            code
        );
        // 端点 fn 区段(static 声明之后)不得触碰 API_DATA 运行时。
        let endpoint_section = code.split("static API_NEXT_ID").nth(1).unwrap_or("");
        assert!(
            !endpoint_section.contains("API_DATA"),
            "absorbed endpoint must not touch API_DATA, got:\n{}",
            code
        );
    }

    /// PLAN-648 T-03 生成器行为锁定 ②:CRUD 原型 = 明示保留的 demo
    /// 脚手架兜底(消费方 = 无 db.at 演示应用,如 020-music-player /
    /// 031-image-viewer)。吸收臂不覆盖的端点回落 API_DATA 脚手架。
    ///
    /// PLAN-842 T-15 有界决策后的形态锁定：兜底适用条件 = db 在案但不
    /// 覆盖该端点（本 fixture），或结构契约（primary pub type）下返回
    /// 非声明类型的端点；无 db 标量契约模块由 route A 接管（见
    /// merged_api_client_route_a_wins_for_scalar_contract）。兜底内
    /// GET/POST 按契约收口（PLAN-710 D-7）：[]str → Vec<String> 签名 +
    /// Vec::new() 空态，POST 保留 id 分配插入。PLAN-648 的 GET 无参
    /// `Vec<Value>` 全量列表形态按 PLAN-681/710 后续裁定退役（与契约
    /// 签名收口矛盾）。
    #[test]
    fn merged_api_client_crud_fallback_for_uncovered_endpoints() {
        let tmp = tempfile::tempdir().unwrap();
        let back = tmp.path().join("src").join("back");
        std::fs::create_dir_all(&back).unwrap();
        // db.at 只实现 helper（不覆盖任何端点）——db 在案使 route A 不
        // 适用，list_items/create_item 落 CRUD 兜底。
        std::fs::write(
            back.join("db.at"),
            r#"
pub fn seed_note() int {
    return 42
}
"#,
        )
        .unwrap();
        std::fs::write(
            back.join("api.at"),
            r#"
#[api(method = "GET", path = "/api/items")]
pub fn list_items() []str {
    return []
}

#[api(method = "POST", path = "/api/items")]
pub fn create_item(name str) str {
    return ""
}
"#,
        )
        .unwrap();
        let module = super::parse_api_module(tmp.path()).expect("api module parses");
        let code = super::generate_merged_api_client(
            &module,
            tmp.path(),
            &super::generate_api_type_structs(&module),
        );
        assert!(
            code.contains("static API_DATA"),
            "CRUD fallback must keep the API_DATA scaffold, got:\n{}",
            code
        );
        assert!(
            code.contains("fn list_items() -> Vec<String>"),
            "GET fallback = contract-typed stub over API_DATA ([]str → Vec<String>), got:\n{}",
            code
        );
        assert!(
            !code.contains("fn list_items() -> Vec<Value>"),
            "PLAN-648 旧 Vec<Value> 形态已按 PLAN-710 D-7 契约收口退役, got:\n{}",
            code
        );
        assert!(
            !code.contains("serde_json::Value::Null")
                || !code
                    .split("fn list_items")
                    .nth(1)
                    .unwrap_or("")
                    .lines()
                    .take(8)
                    .any(|l| l.contains("Value::Null")),
            "GET 列表返回不得再发 Null 占位体（类型失配不可编译）, got:\n{}",
            code
        );
        assert!(
            code.contains("fn create_item(") && code.contains("API_NEXT_ID"),
            "POST fallback = id-allocating insert over API_DATA, got:\n{}",
            code
        );
        assert!(
            !code.contains("pub mod api_impl"),
            "db 在案 → route A 不适用（设计门控）, got:\n{}",
            code
        );
        assert!(
            !code.contains("⚠ route A inactive"),
            "db 门控属设计上不适用，不得发转译失败标记, got:\n{}",
            code
        );
    }

    /// PLAN-842 T-15（V-09 route A 真体优先）：无 db、标量契约模块的
    /// 端点（含 []str 列界面）由 route A 委派内嵌 api_impl 真体——
    /// 端点体转译嵌入，不再落 CRUD 脚手架签名。
    #[test]
    fn merged_api_client_route_a_wins_for_scalar_contract() {
        let tmp = tempfile::tempdir().unwrap();
        let back = tmp.path().join("src").join("back");
        std::fs::create_dir_all(&back).unwrap();
        std::fs::write(
            back.join("api.at"),
            r#"
#[api(method = "GET", path = "/api/items")]
pub fn list_items() []str {
    return []
}

#[api(method = "POST", path = "/api/items")]
pub fn create_item(name str) str {
    return ""
}

#[api(method = "POST", path = "/api/reserve")]
pub fn reserve(seed int) int {
    return seed + 10
}

"#,
        )
        .unwrap();
        let module = super::parse_api_module(tmp.path()).expect("api module parses");
        let code = super::generate_merged_api_client(
            &module,
            tmp.path(),
            &super::generate_api_type_structs(&module),
        );
        assert!(
            code.contains("pub mod api_impl"),
            "route A 内嵌端点体模块在案, got:\n{}",
            code
        );
        assert!(
            code.contains("fn list_items() -> Vec<String> {\n    api_impl::list_items()"),
            "GET 标量列界面由 route A 委派真体, got:\n{}",
            code
        );
        assert!(
            code.contains(
                "fn create_item(name: String) -> String {\n    api_impl::create_item(&name)"
            ),
            "POST 标量端点由 route A 委派真体, got:\n{}",
            code
        );
        assert!(code.contains(
            "fn __auto_wait_reserve(seed: i32) -> i32 {\n    api_impl::reserve(seed as i64) as i32"
        ));
        assert!(code.contains("fn reserve(seed: i64) -> i64 {\n    api_impl::reserve(seed)"));
        assert!(
            !code.contains("⚠ route A inactive"),
            "route A 活跃时不得有停用标记, got:\n{}",
            code
        );
    }

    /// PLAN-842 T-15（V-09 转译失败不静默）：标量契约、无 db，但伴生
    /// 模块不可转译 → route A 停用、生成物留 ⚠ 标记（可观测兜底，对齐
    /// back 侧 `⚠ api_impl.rs transpile failed (route A inactive)` 语义），
    /// 端点落契约化 CRUD 桩。
    #[test]
    fn merged_api_client_route_a_transpile_failure_leaves_marker() {
        let tmp = tempfile::tempdir().unwrap();
        let back = tmp.path().join("src").join("back");
        std::fs::create_dir_all(&back).unwrap();
        std::fs::write(
            back.join("api.at"),
            r#"
#[api(method = "GET", path = "/api/items")]
pub fn list_items() []str {
    return []
}
"#,
        )
        .unwrap();
        std::fs::write(back.join("broken.at"), "pub fn broken( {\n").unwrap();
        let module = super::parse_api_module(tmp.path()).expect("api module parses");
        let code = super::generate_merged_api_client(
            &module,
            tmp.path(),
            &super::generate_api_type_structs(&module),
        );
        assert!(
            code.contains("⚠ route A inactive"),
            "转译失败停用必须在生成物留标记, got:\n{}",
            code
        );
        assert!(
            !code.contains("pub mod api_impl"),
            "转译失败时不得嵌入半套真体, got:\n{}",
            code
        );
        assert!(
            code.contains("fn list_items() -> Vec<String>"),
            "兜底端点按契约化 CRUD 桩生成, got:\n{}",
            code
        );
    }

    #[test]
    fn merged_companion_uses_endpoint_record_identity_and_dynamic_arguments() {
        let tmp = tempfile::tempdir().unwrap();
        let back = tmp.path().join("src/back");
        std::fs::create_dir_all(&back).unwrap();
        std::fs::write(
            back.join("api.at"),
            r#"
pub type Item = {
    count: int
}
use inventory: find
#[api(method = "POST", path = "/api/lookup")]
pub fn lookup(query any) Item {
    return find(query)
}
"#,
        )
        .unwrap();
        std::fs::write(
            back.join("inventory.at"),
            r#"
use api: Item
pub fn find(query any) Item {
    return Item { count: 2 }
}
"#,
        )
        .unwrap();
        let module = super::parse_api_module(tmp.path()).unwrap();
        let code = super::generate_merged_api_client(
            &module,
            tmp.path(),
            &super::generate_api_type_structs(&module),
        );
        assert!(code.contains("pub mod types { pub use crate::api_impl::{Item}; }"), "{code}");
        assert!(code.contains("fn lookup(query: serde_json::Value) -> Item"), "{code}");
        assert!(code.contains("__db2ui_Item(api_impl::lookup(query))"), "{code}");
    }

    #[test]
    fn p060_merged_endpoint_body_keeps_declared_struct_types() {
        let tmp = tempfile::tempdir().unwrap();
        let back = tmp.path().join("src/back");
        std::fs::create_dir_all(&back).unwrap();
        std::fs::write(
            back.join("api.at"),
            r#"
pub type Work = {
    title: str
}
use db
#[api(method = "POST", path = "/api/works")]
pub fn create_work(title str) Work {
    if title == "" { return Work { title: "untitled" } }
    return db.create_work(title)
}
"#,
        )
        .unwrap();
        std::fs::write(
            back.join("db.at"),
            r#"
use api: Work
pub fn create_work(title str) Work {
    let result Work = Work { title: title }
    return result
}
"#,
        )
        .unwrap();
        let module = super::parse_api_module(tmp.path()).unwrap();
        let code = super::generate_merged_api_client(
            &module,
            tmp.path(),
            &super::generate_api_type_structs(&module),
        );
        assert!(
            code.contains("pub mod api_impl"),
            "typed endpoint bodies must remain real implementations: {code}"
        );
        assert!(
            code.contains("__db2ui_Work(api_impl::create_work("),
            "endpoint must delegate to the real body: {code}"
        );
        assert!(
            !code.contains("Work::default()"),
            "declared return types cannot hide failed backend absorption"
        );
    }

    #[test]
    fn p060_merged_find_from_preserves_sdk_byte_offsets_without_narrowing() {
        use super::merged_string_index::__merged_str_find_from as find;
        for text in ["abcabc", "中文路径中文", ""] {
            for needle in ["a", "文", "", "missing"] {
                for start in [-2, 0, 1, 4, 100] {
                    assert_eq!(
                        find(text, needle, i64::from(start)),
                        auto_host_runtime::a2r_std::str_find_from(text, needle, start)
                    );
                }
            }
        }
        assert_eq!(find("中文", "中", i64::MIN), 0);
        assert_eq!(find("中文", "中", i64::MAX), -1);
        assert_eq!(find("中文", "", i64::MAX), -1);
        assert_eq!(find("abc", "", 100i64), -1);
        assert_eq!(find("中文文", "文", 1i64), 3);
        assert_eq!(find("中文文", "文", 4i64), 6);
        assert_eq!(find("😀x😀", "x", 1i64), 4);
        let source = "// auto_host_runtime::a2r_std::str_find_from(\nlet label = \"auto_host_runtime::a2r_std::str_find_from(\";\nlet n = auto_host_runtime::a2r_std::str_find_from(text, needle, start);\n";
        let adapted = super::adapt_merged_string_index(source);
        assert!(adapted.starts_with(source.split("let n = ").next().unwrap()));
        assert!(adapted.contains("let n = crate::__merged_str_find_from(text, needle, start);"));
        assert_eq!(
            adapted
                .matches("pub(crate) fn __merged_str_find_from")
                .count(),
            1
        );
    }

    /// Stage B P-2 V4：仓外项目完整生成链——member 落 project-local，框架
    /// 共享工作区与仓内 examples 零触碰（015-notes 回查由 test_gen_015_notes_rust
    /// 既有锚承载：框架内项目仍走共享 ws）。
    #[test]
    fn generate_rust_ui_out_of_repo_lands_project_local() {
        std::env::remove_var("AUTO_RUST_WORKSPACE");
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("examples")
            .join("ui")
            .join("001-helloworld");
        if !src.exists() {
            eprintln!("Skipping: fixture not found at {:?}", src);
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("helloworld-out");
        fs::create_dir_all(project.join("src").join("front")).unwrap();
        for f in ["pac.at", "src/front/app.at"] {
            fs::copy(src.join(f), project.join(f)).unwrap();
        }
        let fw_ws_cargo = get_rust_workspace_dir().join("Cargo.toml");

        generate_rust_ui(&project, None, false).expect("out-of-repo generation succeeds");
        // PLAN-930 T-04：910 成员身份——成员目录为 `<basename>-<id8>`（路径
        // 身份、cwd 无关），按受管 member.json 登记定位（role=front 恰一
        // 个），不以旧 basename 认领、不复制 id8 哈希算法。
        let ws_dir = project.join("rust-workspace");
        let members: Vec<_> = fs::read_dir(&ws_dir)
            .unwrap_or_else(|e| panic!("rust-workspace 缺失: {e}"))
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .filter(|e| e.path().join("member.json").is_file())
            .filter(|e| {
                fs::read_to_string(e.path().join("member.json"))
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                    .and_then(|v| v.get("role").and_then(|r| r.as_str()).map(|s| s == "front"))
                    .unwrap_or(false)
            })
            .collect();
        assert_eq!(
            members.len(),
            1,
            "front 成员恰一（910 id8 登记）: {members:?}"
        );
        let member = members[0].path();
        assert!(
            member.join("Cargo.toml").exists(),
            "member lands project-local at {}",
            member.display()
        );
        // V4：框架共享工作区零触碰。PLAN-659 T-08：字节不变断言在并行
        // 全套下与**同档其他仓内生成测试**（共享写 `examples/rust-workspace/
        // Cargo.toml`）存在跨进程读写竞态（P642-D15② 并行红机理）——改为
        // 成员缺席断言：本测试的 member 不得出现在框架工作区（对无关
        // 并行写入者免疫，回归语义不变：错落框架仓即被捕获）。
        let fw_after = fs::read_to_string(&fw_ws_cargo).unwrap_or_default();
        assert!(
            !fw_after.contains("helloworld-out"),
            "framework ws must not gain this project's member; Cargo.toml tail:\n{}",
            fw_after.chars().rev().take(400).collect::<String>()
        );
    }

    #[test]
    fn test_collect_at_files_skips_pac() {
        let dir = std::env::temp_dir().join("auto_test_collect");
        fs::create_dir_all(&dir).ok();
        fs::write(dir.join("app.at"), "").ok();
        fs::write(dir.join("pac.at"), "name: test").ok();
        fs::write(dir.join("other.at"), "").ok();

        let files = collect_at_files(&dir).unwrap();
        let names: Vec<String> = files
            .iter()
            .map(|f| f.file_name().unwrap().to_string_lossy().to_string())
            .collect();

        assert!(names.contains(&"app.at".to_string()));
        assert!(names.contains(&"other.at".to_string()));
        assert!(!names.contains(&"pac.at".to_string()));

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn native_sync_entry_selects_inspection_only_in_debug_builds() {
        let tmp = tempfile::tempdir().unwrap();
        let main = wrap_example(
            "desktop",
            "pub struct App { pub n: i64 }\n",
            tmp.path(),
            &PacSource::legacy(),
        );
        let normalized = main.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(normalized.contains(
            "#[cfg(debug_assertions)] return auto_ui_runtime::ui::iced::run_app_devtools::<App>();"
        ));
        assert!(normalized.contains(
            "#[cfg(not(debug_assertions))] return auto_ui_runtime::ui::iced::run_app::<App>();"
        ));
    }

    #[test]
    fn native_type_recovery_observes_lexer_offsets_and_explicit_annotations() {
        let source = "// 中文\r\nfn inspect(row) str { var text str = row.name; return text }\r\n\
                      fn plain(i int) int { return i }\r\n\
                      widget Sample {\r\n    view { text \"x\" }\r\n    on { .Select(i int, text str) -> { } }\r\n}\r\n";
        let ast = auto_ui_dialect::parse_ui_code(source).unwrap();
        let tokens = auto_ui_dialect::frontend::lexer::Lexer::new(source).tokenize_all().unwrap();
        let mut functions = 0;
        for stmt in ast.core_stmts() {
            let auto_ui_dialect::ir::Stmt::Fn(f) = stmt else { continue };
            let mut f = f.clone();
            let params = native_parameter_spelling(&tokens, f.span).unwrap();
            RustGenerator::infer_record_parameters(&mut f, &params);
            assert_eq!(matches!(f.params[0].ty, auto_ui_dialect::ir::Type::Unknown), f.name.as_str() == "inspect");
            functions += 1;
        }
        assert_eq!(functions, 2);
        let mut widget = ast.domain_stmts().find_map(|stmt| match stmt {
            auto_ui_dialect::UiStmt::WidgetDecl(w) => Some(w.clone()),
            _ => None,
        }).unwrap();
        restore_native_handler_types(&tokens, &mut widget);
        assert_eq!(widget.on.unwrap().handlers[0].params, ["i int", "text str"]);
    }

    #[test]
    fn native_named_import_includes_helpers_without_unrelated_functions() {
        let content = "fn plus(n int) int { return n + 1 }\n\
                       pub fn next(n int) int { return plus(n) }\n\
                       pub fn unused() int { return 3 }";
        let module = compile_front_function_imports("math", content, &["next".to_string()]).unwrap();
        assert!(module.contains("fn plus(") && module.contains("pub(super) fn next("), "{module}");
        assert!(!module.contains("fn unused("));
        assert!(compile_front_function_imports("math", content, &["missing".to_string()]).is_none());
    }

    #[test]
    fn front_entry_follows_transitive_local_widget_packages_once() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["front", "dialog", "pager"] {
            fs::create_dir_all(dir.path().join(name)).unwrap();
        }
        for (name, widget, dependency) in [
            ("front", "App", "dialog"),
            ("dialog", "Dialog", "pager"),
            ("pager", "Pager", "dialog"),
        ] {
            fs::write(
                dir.path().join(name).join("view.at"),
                format!(
                    "widget {widget} {{\n    use {{ package: child from \"../{dependency}\" }}\n    view {{ text \"hello\" }}\n}}\n"
                ),
            )
            .unwrap();
        }
        fs::write(dir.path().join("pager/package.at"), "name: \"pager\"").unwrap();
        let files = collect_front_entry_files(&dir.path().join("front")).unwrap();
        assert_eq!(files.len(), 3, "{files:?}");
        assert!(files.iter().all(|p| p.ends_with("view.at")));
    }

    #[test]
    fn plan287_collect_front_entry_files_excludes_secondary_app() {
        let dir = std::env::temp_dir().join("auto_test_plan287_front_entry");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("components")).unwrap();
        fs::write(dir.join("app.at"), "widget App {\n    view { text \"main\" }\n}\n").unwrap();
        fs::write(
            dir.join("plan013_pure_probe.at"),
            "// probe\nwidget App {\n    view { text \"probe\" }\n}\n",
        )
        .unwrap();
        fs::write(
            dir.join("components").join("helper.at"),
            "widget Helper {\n    view { text \"ok\" }\n}\n",
        )
        .unwrap();
        let files = collect_front_entry_files(&dir).unwrap();
        let rels: Vec<String> = files
            .iter()
            .map(|p| {
                p.strip_prefix(&dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert!(rels.contains(&"app.at".to_string()), "{rels:?}");
        assert!(rels.contains(&"components/helper.at".to_string()), "{rels:?}");
        assert!(!rels.contains(&"plan013_pure_probe.at".to_string()), "{rels:?}");

        // Single-file project without app.at keeps its sole widget App file.
        let solo = std::env::temp_dir().join("auto_test_plan287_solo_entry");
        let _ = fs::remove_dir_all(&solo);
        fs::create_dir_all(&solo).unwrap();
        fs::write(solo.join("probe.at"), "widget App {\n    view { text \"solo\" }\n}\n").unwrap();
        let solo_files = collect_front_entry_files(&solo).unwrap();
        assert_eq!(solo_files.len(), 1);

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&solo);
    }

    #[test]
    fn plan287_has_top_level_widget_app_lexer_edges() {
        assert!(has_top_level_widget_app(
            "let glob = \"dir/*\"\nwidget App { view { text \"x\" } }\n"
        ));
        assert!(has_top_level_widget_app(
            "/* probe */ widget App { view { text \"x\" } }\n"
        ));
        assert!(!has_top_level_widget_app(
            "let doc = \"hello\nwidget App {\n}\n\"\n"
        ));
        assert!(!has_top_level_widget_app("/*\nwidget App {\n}\n*/\n"));
        assert!(!has_top_level_widget_app(
            "widget AppHeader { view { text \"x\" } }\n"
        ));
        assert!(!has_top_level_widget_app(
            "widget Outer {\n    widget App { view { text \"nested\" } }\n}\n"
        ));
    }

    #[test]
    fn plan287_rewrite_route_a_json_list_binding_and_module_fn_vec_value() {
        let src = r#"pub fn f1(raw: String, idx: Vec<usize>) -> String {
    let names: List = auto_host_runtime::a2r_std::json::parse(&raw);
    format!("{}{}", "", names[f(idx[0])])
}
pub fn f2(names: Vec<String>) -> String {
    format!("{}{}", "", names[0])
}
"#;
        let out = rewrite_route_a_json_list_binding(src);
        assert!(
            out.contains("let names: Vec<serde_json::Value> = (auto_host_runtime::a2r_std::json::parse(&raw)).as_array().cloned().unwrap_or_default();"),
            "{out}"
        );
        assert!(
            out.contains("(names[f(idx[0])].as_str().map(str::to_owned).unwrap_or_else(|| names[f(idx[0])].to_string()))"),
            "nested brackets must stay balanced:\n{out}"
        );
        let f2_part = out.split("pub fn f2").nth(1).unwrap();
        assert!(
            f2_part.contains("format!(\"{}{}\", \"\", names[0])") && !f2_part.contains(".as_str()"),
            "list_vars must not leak across function boundaries:\n{f2_part}"
        );

        let ast = auto_ui_compiler::parse_ui(
            r#"pub fn batch_err_fields(kind str) List {
    if kind == "denied" {
        return ["denied", "title", "detail"]
    }
    return ["read", "other", "msg"]
}
"#,
        )
        .unwrap();
        let fn_decl = ast
            .core_stmts()
            .find_map(|s| match s {
                auto_ui_dialect::ir::Stmt::Fn(f) => Some(f.clone()),
                _ => None,
            })
            .unwrap();
        let mut gen = auto_ui_compiler::ui_gen::rust::RustGenerator::new();
        let emitted = generate_module_fn_rust(&mut gen, &fn_decl);
        assert!(
            emitted.contains("return vec![serde_json::json!(\"denied\"), serde_json::json!(\"title\"), serde_json::json!(\"detail\")]"),
            "{emitted}"
        );
    }

    // --- Plan 388 W1: API client migrated from ureq to reqwest::blocking + TLS ---

    #[test]
    fn test_w1_http_client_helper_emits_tls_client() {
        // The split-mode helper must build a reqwest::blocking client honouring
        // AUTO_TLS_SKIP_VERIFY / AUTO_TLS_CA_CERT (OnceLock-cached), so endpoint
        // functions can configure TLS (ureq could not).
        let helper = generate_http_client_helper();
        assert!(
            helper.contains("fn _http_client() -> reqwest::blocking::Client"),
            "missing _http_client"
        );
        assert!(
            helper.contains("AUTO_TLS_SKIP_VERIFY"),
            "missing skip-verify env"
        );
        assert!(helper.contains("AUTO_TLS_CA_CERT"), "missing CA env");
        assert!(
            helper.contains("danger_accept_invalid_certs"),
            "missing skip-verify wiring"
        );
        assert!(
            helper.contains("add_root_certificate"),
            "missing custom CA wiring"
        );
        assert!(helper.contains("OnceLock"), "client should be built once");
    }

    #[test]
    fn test_w1_get_body_uses_reqwest_client() {
        // GET body must route through _http_client() and reqwest's .send()/.json(),
        // never emit `ureq::`.
        // PLAN-021 T-09:Option 返回改声明类型直反序列化 + .flatten() 归一
        // (此前硬编码 Value 使返回面与声明错位)。
        for (ret, expected) in [
            ("serde_json::Value", "_http_client().get("),
            (
                "Vec<serde_json::Value>",
                "r.json::<Vec<serde_json::Value>>().ok()",
            ),
            (
                "Option<serde_json::Value>",
                "r.json::<Option<serde_json::Value>>().ok()",
            ),
        ] {
            let body = generate_get_fn_body(
                "get".into(),
                "&format!(\"http://x/{}\", id)".into(),
                false,
                ret,
            );
            assert!(
                body.contains(expected),
                "GET({ret}) missing {expected}: {body}"
            );
            assert!(
                !body.contains("ureq"),
                "GET({ret}) still emits ureq: {body}"
            );
        }
        let option = generate_get_fn_body(
            "get".into(),
            "&format!(\"http://x/{}\", id)".into(),
            false,
            "Option<serde_json::Value>",
        );
        assert!(
            option.contains(".flatten()"),
            "GET(Option) must flatten: {option}"
        );
        let void = generate_get_fn_body("get".into(), "\"http://x\"".into(), true, "");
        assert!(
            void.contains("_http_client().get(\"http://x\").send()"),
            "void GET: {void}"
        );
        assert!(!void.contains("ureq"), "void GET still emits ureq: {void}");
    }

    #[test]
    fn test_w1_write_and_delete_bodies_use_reqwest_client() {
        // POST/PUT fire-and-forget + blocking bodies, and DELETE, must use
        // _http_client() and reqwest .json(&body)/.send().
        let params: Vec<&auto_api_contract::types::ApiParam> = vec![];
        let void = generate_write_fn_body("post".into(), "\"http://x\"".into(), &params, true, "");
        assert!(
            void.contains("_http_client().post(&url).json(&body).send()"),
            "void POST: {void}"
        );
        assert!(!void.contains("ureq"), "void POST still emits ureq: {void}");

        let blocking = generate_write_fn_body(
            "post".into(),
            "\"http://x\"".into(),
            &params,
            false,
            "serde_json::Value",
        );
        // Value-returning POST is non-blocking: placeholder + background thread.
        assert!(
            blocking.contains("_http_client().post(&url).json(&body).send()"),
            "blocking POST: {blocking}"
        );
        assert!(
            blocking.contains("local_result"),
            "blocking POST must return placeholder: {blocking}"
        );
        assert!(
            !blocking.contains("ureq"),
            "blocking POST still emits ureq: {blocking}"
        );

        // PLAN-021 T-09:声明标量返回(int)的 POST 改阻塞反序列化——
        // 调用方按声明消费返回值,占位 Value 破坏类型契约。
        let scalar_blocking =
            generate_write_fn_body("post".into(), "\"http://x\"".into(), &params, false, "i32");
        assert!(
            scalar_blocking.contains("r.json::<i32>().ok()"),
            "scalar POST must block+deserialize: {scalar_blocking}"
        );
        assert!(
            !scalar_blocking.contains("local_result"),
            "scalar POST must not return placeholder: {scalar_blocking}"
        );

        let bool_result =
            generate_write_fn_body("post".into(), "\"http://x\"".into(), &params, false, "bool");
        // Boolean results are control-flow values (for example, save
        // acknowledgements), so the generated client must parse the server
        // response instead of returning a placeholder from a background task.
        assert!(
            bool_result.contains("r.json::<bool>().ok()"),
            "bool POST must parse response: {bool_result}"
        );
        assert!(
            !bool_result.contains("local_result"),
            "bool POST must not return placeholder: {bool_result}"
        );
        assert!(
            !bool_result.contains("std::thread::spawn"),
            "bool POST must wait for result: {bool_result}"
        );

        let del = generate_delete_fn_body("\"http://x/1\"".into());
        assert!(
            del.contains("_http_client().delete(&url).send()"),
            "DELETE: {del}"
        );
        assert!(!del.contains("ureq"), "DELETE still emits ureq: {del}");
    }

    // --- Plan 388 W2/W3: multipart chain + download progress ---

    #[test]
    fn test_w2_multipart_chainable_builder() {
        let utils = generate_http_utility_functions();
        // Chainable builder mirroring VM RequestBuilder.multipart_file/multipart_text
        assert!(
            utils.contains("fn multipart_form() -> MultiPart"),
            "missing multipart_form"
        );
        assert!(
            utils.contains("struct MultiPart"),
            "missing MultiPart struct"
        );
        assert!(
            utils.contains("fn text(mut self, field: &str, value: &str) -> Self"),
            "missing .text()"
        );
        assert!(
            utils.contains("fn file(mut self, field: &str, path: &str) -> Self"),
            "missing .file()"
        );
        assert!(
            utils.contains("fn send(self, url: &str) -> serde_json::Value"),
            "missing .send()"
        );
        assert!(
            utils.contains(".multipart(form)"),
            "send must attach multipart form"
        );
        // Existing generic uploads kept
        assert!(utils.contains("fn upload_file("), "upload_file must remain");
        assert!(
            utils.contains("fn upload_file_with_fields("),
            "upload_file_with_fields must remain"
        );
        // Plan 388 review: all HTTP clients must be TLS-aware (_http_client),
        // not raw reqwest builders that ignore AUTO_TLS_*.
        assert!(
            !utils.contains("reqwest::blocking::Client::new"),
            "utils must not build raw clients"
        );
        assert!(
            !utils.contains("reqwest::blocking::get"),
            "utils must not use blocking::get"
        );
        assert!(
            utils.contains("_http_client()"),
            "utils must use TLS-aware _http_client"
        );
    }

    #[test]
    fn test_w3_download_progress_iterator() {
        let utils = generate_http_utility_functions();
        assert!(utils.contains("fn download_with_progress(url: &str, file_path: &str) -> std::sync::mpsc::Receiver<serde_json::Value>"),
            "missing download_with_progress");
        assert!(
            utils.contains("fn download_file(url: &str, file_path: &str) -> bool"),
            "download_file must remain"
        );
        assert!(
            utils.contains("fn download_file_resume("),
            "download_file_resume must remain"
        );
        assert!(
            utils.contains("copy_to"),
            "progress must stream via copy_to (not buffer-all)"
        );
        assert!(
            utils.contains("content_length()"),
            "progress must report total"
        );
        // Plan 388 review: downloads must go through the TLS-aware client too.
        assert!(
            utils.contains("_http_client().get"),
            "download must use TLS-aware _http_client"
        );
    }

    // --- Plan 388 W4: WebSocket client ---

    #[test]
    fn test_w4_ws_on_message_delivers_frames() {
        let ws = generate_ws_functions();
        for f in ["ws_connect", "ws_send", "ws_on_message", "ws_close"] {
            assert!(ws.contains(&format!("fn {}(", f)), "missing {f}");
        }
        // Reader thread must forward frames to a per-conn queue consumed by ws_on_message
        assert!(
            ws.contains("msg_tx.send"),
            "reader must deliver frames to a queue"
        );
        assert!(
            ws.contains("receiver: std::sync::mpsc::Receiver<String>"),
            "WsConn must hold the incoming queue"
        );
        assert!(
            ws.contains("fn ws_on_message(handle: i32) -> Vec<String>"),
            "ws_on_message must drain to Vec<String>"
        );
        // No unused Arc import
        assert!(
            !ws.contains("use std::sync::{Arc, Mutex}"),
            "Arc import must be gone"
        );
        // Plan 388 review: read timeout must cover the MaybeTlsStream variants
        // that exist in generated projects (plain ws:// + native-TLS wss://,
        // matching the `native-tls` tungstenite feature in the Cargo template) —
        // otherwise the outgoing-channel deadlock persists for TLS connections.
        // The `_` arm satisfies #[non_exhaustive] (and rustls-enabled builds).
        assert!(
            ws.contains("MaybeTlsStream::Plain(tcp) => { let _ = tcp.set_read_timeout(timeout); }"),
            "plain ws:// must get a read timeout"
        );
        assert!(ws.contains("MaybeTlsStream::NativeTls(tls) => { let _ = tls.get_ref().set_read_timeout(timeout); }"),
            "native-TLS wss:// must get a read timeout");
        assert!(
            ws.contains("_ => {}"),
            "match must be exhaustive (non_exhaustive enum)"
        );
        // Plan 388 review: ws_close must actually terminate the reader thread
        // (close flag → socket dropped), not just sever the send path.
        assert!(
            ws.contains("close_reader.load"),
            "reader must check the close flag"
        );
        assert!(
            ws.contains("conn.close.store(true"),
            "ws_close must set the close flag"
        );
    }

    #[test]
    fn test_w6_helper_emits_cookie_gzip_brotli_env() {
        // Plan 349 步骤 7/8 (W6): the generated _http_client() helper must wire cookie
        // store + gzip + brotli behind env flags, mirroring the VM-side
        // RequestBuilder.cookie_store/gzip/brotli flags. Defaults stay off so
        // existing behavior is unchanged.
        let helper = generate_http_client_helper();
        assert!(
            helper.contains("AUTO_COOKIE_STORE"),
            "missing cookie env flag"
        );
        assert!(
            helper.contains("cookie_store(true)"),
            "cookie_store not wired"
        );
        assert!(helper.contains("AUTO_GZIP"), "missing gzip env flag");
        assert!(helper.contains(".gzip(true)"), "gzip not wired");
        assert!(helper.contains("AUTO_BROTLI"), "missing brotli env flag");
        assert!(helper.contains(".brotli(true)"), "brotli not wired");
    }

    #[test]
    fn test_w6_cargo_toml_has_compression_cookie_features() {
        // Plan 349 步骤 7/8 (W6): generated Cargo.toml must declare the reqwest features
        // the helper relies on (cookies + gzip + brotli), alongside the
        // pre-existing blocking/json/multipart.
        let toml = generate_cargo_toml(
            "test_proj",
            std::path::Path::new("/tmp/test"),
            &PacSource::legacy(),
        );
        assert!(
            toml.contains("\"cookies\""),
            "missing cookies feature: [{}]",
            toml
        );
        assert!(
            toml.contains("\"gzip\""),
            "missing gzip feature: [{}]",
            toml
        );
        assert!(
            toml.contains("\"brotli\""),
            "missing brotli feature: [{}]",
            toml
        );
    }

    #[test]
    fn test_plan015_title_zh_never_enters_cargo_toml() {
        // PLAN-015 反向钉：展示名字段（title_zh）与产物名解耦——pac 只声明
        // title/title_zh 时不得生成 [[bin]]（产物名仍走包名缺省链）；
        // exe_name 声明臂行为不变（Plan 014）。
        let tmp = std::env::temp_dir().join("plan015-title-zh-cargo-probe");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(
            tmp.join("pac.at"),
            "name: \"calc\"\ntitle: \"Calculator\"\ntitle_zh: \"计算器\"\n",
        )
        .unwrap();
        let toml = generate_cargo_toml("calc", &tmp, &PacSource::legacy());
        // PLAN-910：成员包名带来源 id（`calc-<id8>`），[[bin]] 恒以产物名链
        // 命名（exe_name > snake(name)）以保 exe 文件名不变；展示字段
        // （title/title_zh）既不进清单也不成为 bin 名。
        assert!(
            toml.contains("# published = \"calc\"\nname = \"calc-")
                && toml.contains("\npath = \"src/main.rs\""),
            "[[bin]] = <pac name>-<id8>，发布名 calc: [{}]",
            toml
        );
        assert!(
            !toml.contains("Calculator") && !toml.contains("计算器"),
            "展示字段不得进入 Cargo.toml: [{}]",
            toml
        );
        std::fs::write(
            tmp.join("pac.at"),
            "name: \"calc\"\ntitle_zh: \"计算器\"\nexe_name: \"auto-term\"\n",
        )
        .unwrap();
        let toml = generate_cargo_toml("calc", &tmp, &PacSource::legacy());
        assert!(
            toml.contains("# published = \"auto-term\"\nname = \"auto-term-"),
            "exe_name 显式臂：发布名 auto-term，cargo bin 带 id: [{}]",
            toml
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// PLAN-036 T-02：freshness 门——以权威源（auto-os/shell）重生成对拍
    /// 入库物 `crates/shell-pack/src/lib.rs`（字节一致；solo 检出跳过）。
    /// pack 改动后跑 `regen_shell_pack`（#[ignore]）重生成 + 提交，否则
    /// 本门红。
    #[test]
    fn test_shell_pack_lib_freshness() {
        let Some(pack_dir) = auto_host_runtime::os_paths::resolve_os_top_dir(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.."),
            "shell",
        ) else {
            eprintln!("test_shell_pack_lib_freshness: SKIPPED — auto-os/shell 未解析(solo 检出)");
            return;
        };
        let lib_rs =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/shell-pack/src/lib.rs");
        let Ok(committed) = std::fs::read_to_string(&lib_rs) else {
            panic!(
                "crates/shell-pack/src/lib.rs 缺席——先跑 regen_shell_pack（#[ignore] 测试）生成入库物"
            );
        };
        let (generated, _) = generate_shell_pack_lib_sources(&pack_dir)
            .expect("shell pack lib 生成失败（词汇/结构缺口——先修 a2r 臂）");
        assert!(
            generated == committed,
            "shell-pack 入库物过期（pack 已改未 regen）：重跑 regen_shell_pack（#[ignore]）+ 提交"
        );
    }

    /// PLAN-036 T-02：regen 入口——生成 shell-pack lib crate 到入库位
    /// （`crates/shell-pack/`；覆盖 lib.rs/Cargo.toml，tests.rs 手写不动）。
    /// 显式跑：`cargo test -p auto-man regen_shell_pack -- --ignored --nocapture`。
    #[test]
    #[ignore = "显式 regen（pack 改动后手动跑——写入库位）"]
    fn regen_shell_pack() {
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/shell-pack");
        generate_shell_pack_lib(&out).expect("shell pack regen 失败");
    }

    // ==================== PLAN-792 交付模式定向测试 ====================

    /// 测试用 producer 源根（PLAN-831 T-06 起双仓布局：语言根=兄弟仓
    /// auto-lang；与 delivery_crate_source 的 UI 根推导同序——测试内显式
    /// 钉死避免 CWD 依赖）。
    fn test_producer_root() -> PathBuf {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../auto-lang")
            .canonicalize()
            .expect("兄弟 auto-lang 仓在场（组布局）");
        assert!(root.join("crates").join("auto-lang").is_dir());
        root
    }

    /// PLAN-792：pin 提取——单版本槽精确钉扎、多版本槽显式登记（清单无法
    /// 对同名多槽包重复声明直依赖）、锁缺失受管判红。
    #[test]
    fn delivery_pins_single_and_multi_slot() {
        let dir = tempfile::tempdir().unwrap();
        let lock = dir.path().join("Cargo.lock");
        let _ = &lock;
        std::fs::write(
            &lock,
            "[[package]]\nname = \"wgpu-hal\"\nversion = \"27.0.4\"\n\n\
             [[package]]\nname = \"windows-core\"\nversion = \"0.57.0\"\n\n\
             [[package]]\nname = \"windows-core\"\nversion = \"0.62.2\"\n",
        )
        .unwrap();
        let (pins, multi) = delivery_pins(dir.path(), None, None).unwrap();
        assert!(
            pins.contains(&("wgpu-hal".to_string(), "=27.0.4".to_string())),
            "单槽 wgpu-hal 精确钉扎：{pins:?}"
        );
        assert_eq!(multi, vec!["windows-core".to_string()], "多槽登记");
        assert!(!pins.iter().any(|(n, _)| n == "windows-core"));

        let missing = dir.path().join("absent");
        assert!(
            delivery_pins(&missing, None, None).is_err(),
            "锁缺失受管判红"
        );
    }

    /// PLAN-1003 复审 R1（F-1003-R1-03）：交付清单的策略记录只描述随包静态
    /// 内容——生成期 `CARGO_PROFILE_DEV_DEBUG` 不随包，不得把纯 C 包标成
    /// `c+user:…`；显式 full 如实记 full。
    #[test]
    fn delivery_debug_policy_record_describes_bundle_not_generator_env() {
        use auto_api_gen::generated_build::resolve_debug_policy_from;
        let default = delivery_debug_policy_record(&resolve_debug_policy_from(None, None).unwrap());
        assert_eq!(default["label"], "c");
        assert_eq!(default["source"], "managed-default");
        assert!(default["generation_env_override_not_carried"].is_null());
        let partial =
            delivery_debug_policy_record(&resolve_debug_policy_from(None, Some("2")).unwrap());
        assert_eq!(
            partial["label"], "c",
            "bundle content is plain C: {partial}"
        );
        assert_eq!(partial["source"], "managed-default");
        assert_eq!(
            partial["generation_env_override_not_carried"],
            "CARGO_PROFILE_DEV_DEBUG"
        );
        let full =
            delivery_debug_policy_record(&resolve_debug_policy_from(Some("full"), None).unwrap());
        assert_eq!(full["label"], "full");
        assert_eq!(full["source"], "AUTO_GENERATED_DEBUG_POLICY");
    }

    /// PLAN-792：交付根 manifest 装配——[patch.crates-io] 在消费根（不写
    /// 在依赖包内）、default-members 只含 app、[workspace.dependencies] 表
    /// 为 producer 根表字节副本。PLAN-1003：profile 段改由生成核心单一
    /// 受管调试策略定义供给（C 两表全带出——旧抄取丢 package."*" 覆盖），
    /// 不再抄取 producer 工具根 `[profile.dev]`。
    #[test]
    fn delivery_root_manifest_shape() {
        let dir = tempfile::tempdir().unwrap();
        let root_manifest = dir.path().join("Cargo.toml");
        std::fs::write(
            &root_manifest,
            "[workspace]\nmembers = [\"crates/x\"]\n\n\
             [workspace.dependencies]\nserde_json = \"1\"\ntoml = \"0.8\"\n\n\
             [profile.dev]\ndebug = \"line-tables-only\"\n\n\
             [patch.crates-io]\niced_widget = { path = \"crates/patches/iced_widget\" }\n",
        )
        .unwrap();
        let manifest = generate_delivery_root_manifest(
            dir.path(),
            "app",
            None,
            auto_api_gen::generated_build::DebugPolicy::ManagedC,
        )
        .unwrap();
        assert!(
            manifest.contains(
                "[patch.crates-io]\niced_widget = { path = \"crates/patches/iced_widget\" }"
            ),
            "消费根 patch 就位"
        );
        assert!(
            manifest.contains("default-members = [\"app\"]"),
            "plain cargo build 只建 app"
        );
        assert!(
            manifest.contains("[workspace.dependencies]\nserde_json = \"1\"\ntoml = \"0.8\"\n"),
            "表副本逐字节同源"
        );
        assert!(
            manifest.contains("[profile.dev]\ndebug = \"line-tables-only\""),
            "PLAN-1003 受管C：成员行号级"
        );
        assert!(
            manifest.contains("[profile.dev.package.\"*\"]\ndebug = false"),
            "PLAN-1003 受管C：非成员覆盖随包（旧抄取丢此段）"
        );
        assert!(!manifest.contains("[profile.release"), "release 永不写");
        // full：仅 marker，不写任何 [profile.dev] 表（完整调试恢复）。
        let full = generate_delivery_root_manifest(
            dir.path(),
            "app",
            None,
            auto_api_gen::generated_build::DebugPolicy::Full,
        )
        .unwrap();
        assert!(!full.contains("[profile.dev"), "full 无受管调试段：{full}");
        assert!(full.contains("AUTO_GENERATED_DEBUG_POLICY=full"), "{full}");
        assert!(
            manifest.contains("\"crates/auto-lang\""),
            "受管闭包成员在列"
        );
        // 缺段判红
        let bare = dir.path().join("bare");
        std::fs::create_dir_all(&bare).unwrap();
        std::fs::write(bare.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
        assert!(generate_delivery_root_manifest(
            &bare,
            "app",
            None,
            auto_api_gen::generated_build::DebugPolicy::ManagedC
        )
        .is_err());
    }

    /// PLAN-792：投影修剪——恒等/幂等合同。PLAN-901（Design 52 计划B）：语言仓
    /// 测试 feature 拍平后 AUTO_LANG/CORE spec 收敛为恒等投影——新形态
    /// （常驻 auto-test-case 依赖、无 test-cases feature 行）零编辑、原文
    /// 保真、幂等；runtime 臂（autodown-core 剥除/改写）保持 PLAN-815 T-05
    /// 原语义：剥除+改写+幂等+漂移判红。
    #[test]
    fn delivery_projection_strip_and_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let m = dir.path().join("Cargo.toml");
        // PLAN-901 新 producer 形态：TestCase 常驻依赖在清单，无测试 feature。
        let original = "[features]
             mem-profile = [\"auto-lang-core/mem-profile\"]

             [dependencies]
             auto-test-case = { path = \"../auto-test-case\" }
             auto-val = { path = \"../auto-val\" }
";
        std::fs::write(&m, original).unwrap();
        let edits = delivery_apply_projection(&m, &PROJECTION_AUTO_LANG).unwrap();
        assert!(edits.is_empty(), "恒等投影零编辑（PLAN-901）: {edits:?}");
        let text = std::fs::read_to_string(&m).unwrap();
        assert_eq!(text, original, "原文逐字节保真");
        assert!(
            text.contains("auto-test-case = { path = \"../auto-test-case\" }"),
            "常驻 TestCase 依赖随包保留"
        );
        assert!(!text.contains("test-cases"), "无测试 feature 面");
        delivery_apply_projection(&m, &PROJECTION_AUTO_LANG).unwrap();
        assert_eq!(std::fs::read_to_string(&m).unwrap(), original, "幂等");
        // PLAN-815 T-05: runtime spec — cross-repo autodown-core strip + feature
        // rewrite (the shape moved over from auto-lang by 814-T-04), idempotent,
        // drift-red, each holding on its own.
        let rt = dir.path().join("runtime.toml");
        // Projection validates all required dependency and feature lines.
        // Keep the two original autodown edits observable on the real input.
        let runtime_manifest =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../auto-ui-runtime/Cargo.toml");
        std::fs::copy(runtime_manifest, &rt).unwrap();
        let rt_edits = delivery_apply_projection(&rt, &PROJECTION_AUTO_UI_RUNTIME).unwrap();
        assert_eq!(
            rt_edits.iter().filter(|edit| edit.contains("autodown-core")).count(),
            2,
            "1 strip + 1 rewrite: {rt_edits:?}"
        );
        let rt_text = std::fs::read_to_string(&rt).unwrap();
        let parsed: toml::Value = toml::from_str(&rt_text).unwrap();
        assert!(
            parsed["dependencies"].get("autodown-core").is_none(),
            "cross-repo optional dep stripped"
        );
        assert_eq!(parsed["features"]["autodown"].as_array().unwrap().len(), 0);
        assert!(
            rt_text.contains("autodown = []"),
            "feature name kept, dep forwarding dropped"
        );
        let rt_stripped = std::fs::read_to_string(&rt).unwrap();
        let again = delivery_apply_projection(&rt, &PROJECTION_AUTO_UI_RUNTIME).unwrap();
        assert!(again.is_empty(), "unexpected second edits: {again:?}");
        assert_eq!(std::fs::read_to_string(&rt).unwrap(), rt_stripped);
        let rt_drift = dir.path().join("runtime-drift.toml");
        std::fs::write(
            &rt_drift,
            "[dependencies]
auto-val = { path = \"../auto-val\" }
",
        )
        .unwrap();
        assert!(delivery_apply_projection(&rt_drift, &PROJECTION_AUTO_UI_RUNTIME).is_err());
    }

    /// PLAN-930 T-04：tools 投影依赖行改写——producer 原形
    /// `auto-ui-runtime = { path = "../auto-ui-runtime", features = ["autodown"] }`
    /// → 投影形剥 feature 请求（bundle 内 runtime 的 autodown 已投影为空
    /// feature，重开即复编 cfg 模块并 E0433——036 V05a 根因）；幂等、漂移
    /// 判红、合法零影响。
    #[test]
    fn plan930_tools_dep_rewrite_strips_autodown_feature_request() {
        let dir = tempfile::tempdir().unwrap();
        let m = dir.path().join("tools.toml");
        let original = "[features]
default = [\"ace-vue\"]
[dependencies]
auto-ui-runtime = { path = \"../auto-ui-runtime\", features = [\"autodown\"] }
";
        std::fs::write(&m, original).unwrap();
        let edits = delivery_apply_projection(&m, &PROJECTION_AUTO_UI_TOOLS).unwrap();
        assert_eq!(edits.len(), 2, "{edits:?}");
        assert!(edits.iter().any(|e| e.starts_with("rewrite feature: ")));
        assert!(edits.iter().any(|e| e.starts_with("rewrite dep: ")));
        let text = std::fs::read_to_string(&m).unwrap();
        assert!(text.contains("default = []"), "{text}");
        std::fs::write(&m, original.replace("ace-vue", "unexpected")).unwrap();
        assert!(delivery_apply_projection(&m, &PROJECTION_AUTO_UI_TOOLS).is_err());
        std::fs::write(&m, &text).unwrap();
        assert!(
            text.contains("auto-ui-runtime = { path = \"../auto-ui-runtime\" }"),
            "feature 请求剥除: {text}"
        );
        assert!(
            !text.contains("autodown"),
            "bundle 内不得残留 autodown feature 请求: {text}"
        );
        // 幂等：已投影形态再投影零编辑、原文不变。
        let projected_text = std::fs::read_to_string(&m).unwrap();
        assert!(
            delivery_apply_projection(&m, &PROJECTION_AUTO_UI_TOOLS)
                .unwrap()
                .is_empty(),
            "投影形幂等"
        );
        assert_eq!(std::fs::read_to_string(&m).unwrap(), projected_text);
        // 漂移（既非原形也非投影形的第三形态）→ 判红。
        let drift = dir.path().join("tools-drift.toml");
        std::fs::write(
            &drift,
            "[features]
default = [\"ace-vue\"]
[dependencies]
auto-ui-runtime = { path = \"../auto-ui-runtime\", features = [] }
",
        )
        .unwrap();
        assert!(delivery_apply_projection(&drift, &PROJECTION_AUTO_UI_TOOLS).is_err());
        // 无关依赖/其他 feature 请求零影响（合法共存面）。
        let unrelated = dir.path().join("tools-unrelated.toml");
        let unrelated_input = "[features]
default = [\"ace-vue\"]
[dependencies]
auto-ui-runtime = { path = \"../auto-ui-runtime\", features = [\"autodown\"] }
auto-lang-core = { path = \"../auto-lang-core\", features = [\"code-editor\"] }
";
        std::fs::write(&unrelated, unrelated_input).unwrap();
        let u_edits = delivery_apply_projection(&unrelated, &PROJECTION_AUTO_UI_TOOLS).unwrap();
        assert_eq!(
            u_edits.len(),
            2,
            "only default and runtime features change: {u_edits:?}"
        );
        let u_text = std::fs::read_to_string(&unrelated).unwrap();
        assert!(
            u_text.contains(
                "auto-lang-core = { path = \"../auto-lang-core\", features = [\"code-editor\"] }"
            ),
            "无关依赖原样保留: {u_text}"
        );
    }

    /// PLAN-901：恒等投影合同（原 plan842 installed 状态机退役）。语言仓
    /// 测试 feature 拍平后 AUTO_LANG/CORE spec 无 strip/rewrite 面：
    /// · 新 producer 形态与任意结构清单 → 恒等（零编辑、零改写）；
    /// · 旧 installed 中间形态的 test-cases 转发行不再被改写——重交付以
    ///   producer 新清单整树覆盖（receipt verify_tree 钉树身份），受管
    ///   消费根 fresh metadata 不再出现旧转发行；
    /// · 无关 metadata 键不受投影影响（保 PLAN-842 免疫语义）。
    #[test]
    fn plan842_installed_projection_accepts_only_exact_supported_states() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("Cargo.toml");
        // 新 producer 形态：恒等。
        let fresh = "[features]
mem-profile = []

[dependencies]
auto-test-case = { path = \"../auto-test-case\" }
";
        std::fs::write(&manifest, fresh).unwrap();
        assert!(delivery_apply_projection(&manifest, &PROJECTION_AUTO_LANG)
            .unwrap()
            .is_empty());
        assert_eq!(std::fs::read_to_string(&manifest).unwrap(), fresh);
        // 旧 installed 中间形态：恒等保留原文（不再改写；整树重覆盖负责收敛）。
        let installed = "[features]
test-cases = [\"auto-lang-core/test-cases\"]

[dependencies]
auto-val = { path = \"../auto-val\" }
";
        std::fs::write(&manifest, installed).unwrap();
        assert!(delivery_apply_projection(&manifest, &PROJECTION_AUTO_LANG)
            .unwrap()
            .is_empty());
        assert_eq!(std::fs::read_to_string(&manifest).unwrap(), installed);
        // 任意其他结构：恒等，不判红、不改写（漂移防护移交 receipt verify_tree）。
        for other in [
            "[dependencies]
auto-val = { path = \"../auto-val\" }
",
            "[features]
mem-profile = []
",
        ] {
            std::fs::write(&manifest, other).unwrap();
            assert!(delivery_apply_projection(&manifest, &PROJECTION_AUTO_LANG).is_ok());
            assert_eq!(std::fs::read_to_string(&manifest).unwrap(), other);
        }
        // 非法 TOML（重复键等）仍判红——恒等投影不豁免解析失败。
        std::fs::write(
            &manifest,
            "[features]
test-cases = [\"auto-lang-core/test-cases\"]
test-cases = []
[dependencies]
",
        )
        .unwrap();
        assert!(delivery_apply_projection(&manifest, &PROJECTION_AUTO_LANG).is_err());
    }

    /// PLAN-901：常驻 TestCase 交付闭包钉——auto-test-case 入 DELIVERY_CRATES、
    /// 其 vendored parser 树经 DELIVERY_VENDOR_TREES 随包、语言仓新清单无
    /// test-cases feature 面。独立于 delivery_crates_path_closure_is_complete
    /// 的既存 auto-web 跨仓缺口（PLAN-890 谱系，另案跟踪）。
    #[test]
    fn plan901_delivery_closure_pins_resident_test_case() {
        let root = test_producer_root();
        // 1) 常驻成员在列。
        assert!(DELIVERY_CRATES.contains(&"auto-test-case"));
        // 2) producer 新清单：auto-test-case 为非 optional 依赖、无测试 feature。
        for manifest in [
            root.join("crates/auto-lang/Cargo.toml"),
        ] {
            let text = std::fs::read_to_string(&manifest).unwrap();
            assert!(
                !text.lines().any(|l| l.starts_with("test-cases = ")),
                "{} 无 test-cases feature 行",
                manifest.display()
            );
            assert!(
                text.contains("auto-test-case = { path = \"../auto-test-case\" }"),
                "{} 常驻 auto-test-case 依赖（非 optional）",
                manifest.display()
            );
        }
        // 3) vendor 树源在场且登记，依赖路径在交付根自然解析。
        let atc = std::fs::read_to_string(root.join("crates/auto-test-case/Cargo.toml")).unwrap();
        assert!(atc.contains("autodown-test-parser"));
        for (src_rel, dst_rel) in DELIVERY_VENDOR_TREES {
            assert!(
                root.join(src_rel).join("Cargo.toml").is_file(),
                "vendor 源缺失 {src_rel}"
            );
            assert_eq!(src_rel, dst_rel, "同形镜像（零 path 改写前提）");
        }
        // 交付根解析模拟：crates/auto-test-case + ../../vendor/<tree> 均在场。
        assert!(root
            .join("vendor/autodown-test-parser/src/lib.rs")
            .is_file());
    }

    #[test]
    fn plan842_projection_ignores_unrelated_metadata_keys() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("Cargo.toml");
        let input = "[package]\nname = \"example\"\nversion = \"0.1.0\"\n[package.metadata]\ntest-cases = [\"unrelated\"]\nauto-test-case = \"unrelated\"\n[features]\ntest-cases = [\"auto-lang-core/test-cases\"]\n[dependencies]\n";
        assert!(toml::from_str::<toml::Value>(input).is_ok());
        std::fs::write(&manifest, input).unwrap();
        delivery_apply_projection(&manifest, &PROJECTION_AUTO_LANG)
            .expect("unrelated metadata must not affect projection");
        // PLAN-901：spec 无 feature 改写面——恒等投影，features 表原样保留。
        let output = std::fs::read_to_string(&manifest).unwrap();
        assert_eq!(output, input, "恒等投影原文保真");
        let parsed: toml::Value = toml::from_str(&output).unwrap();
        assert_eq!(
            parsed["package"]["metadata"]["auto-test-case"].as_str(),
            Some("unrelated")
        );
        assert_eq!(
            parsed["package"]["metadata"]["test-cases"][0].as_str(),
            Some("unrelated")
        );
        assert_eq!(
            parsed["features"]["test-cases"][0].as_str(),
            Some("auto-lang-core/test-cases")
        );
    }

    #[test]
    fn plan842_ui_source_owner_beats_shadow_and_rejects_invalid_override() {
        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                match &self.0 {
                    Some(v) => std::env::set_var("AUTO_UI_SOURCE_ROOT", v),
                    None => std::env::remove_var("AUTO_UI_SOURCE_ROOT"),
                }
            }
        }
        let _restore = Restore(std::env::var_os("AUTO_UI_SOURCE_ROOT"));
        let dir = tempfile::tempdir().unwrap();
        let lang = dir.path().join("lang");
        let ui = dir.path().join("ui");
        let shadow = lang.join("crates/auto-ui-dialect");
        let canonical = ui.join("crates/auto-ui-dialect");
        std::fs::create_dir_all(&shadow).unwrap();
        std::fs::create_dir_all(&canonical).unwrap();
        std::fs::write(shadow.join("marker"), "shadow").unwrap();
        std::fs::write(canonical.join("marker"), "canonical").unwrap();
        std::fs::write(
            canonical.join("Cargo.toml"),
            "[package]\nname = \"auto-ui-dialect\"\nversion = \"0.2.0\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(canonical.join("src")).unwrap();
        std::fs::write(canonical.join("src/lib.rs"), "").unwrap();
        std::env::set_var("AUTO_UI_SOURCE_ROOT", &ui);
        let chosen = delivery_crate_source(&lang, "auto-ui-dialect").unwrap();
        assert_eq!(
            std::fs::read_to_string(chosen.join("marker")).unwrap(),
            "canonical"
        );
        std::env::set_var("AUTO_UI_SOURCE_ROOT", dir.path().join("missing"));
        assert!(delivery_crate_source(&lang, "auto-ui-dialect").is_err());
        std::env::remove_var("AUTO_UI_SOURCE_ROOT");
        assert!(
            delivery_crate_source(&lang, "auto-ui-dialect").is_err(),
            "未登记的旧影子不得被单独选中"
        );
    }

    #[test]
    fn plan842_installed_ui_source_requires_owned_and_matching_files() {
        use sha2::{Digest, Sha256};
        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                match &self.0 {
                    Some(v) => std::env::set_var("AUTO_UI_SOURCE_ROOT", v),
                    None => std::env::remove_var("AUTO_UI_SOURCE_ROOT"),
                }
            }
        }
        let _restore = Restore(std::env::var_os("AUTO_UI_SOURCE_ROOT"));
        std::env::remove_var("AUTO_UI_SOURCE_ROOT");
        let dir = tempfile::tempdir().unwrap();
        let sdk = dir.path().join("sdk");
        let source = sdk.join("crates/auto-ui-dialect");
        std::fs::create_dir_all(&source).unwrap();
        let original = b"[package]\nname = \"auto-ui-dialect\"\n";
        std::fs::write(source.join("Cargo.toml"), original).unwrap();
        let lib = b"// fixture";
        std::fs::create_dir_all(source.join("src")).unwrap();
        std::fs::write(source.join("src/lib.rs"), lib).unwrap();
        let path = "sdk/crates/auto-ui-dialect/Cargo.toml";
        let lib_path = "sdk/crates/auto-ui-dialect/src/lib.rs";
        let mut manifest = serde_json::json!({
            "schema": "man-install/1", "profile": "full",
            "sources": {"auto-ui": "0123456789abcdef0123456789abcdef01234567"},
            "source_closure": {"sdk_layout": "combined-crates", "packages": [{
                "name": "auto-ui-dialect", "source_repo": "auto-ui",
                "source_path": "crates/auto-ui-dialect", "installed_path": "crates/auto-ui-dialect"
            }]},
            "files": {
                path: {"bytes": original.len(), "sha256": format!("{:x}", Sha256::digest(original))},
                lib_path: {"bytes": lib.len(), "sha256": format!("{:x}", Sha256::digest(lib))}
            }
        });
        let receipt = dir.path().join("install-manifest.json");
        std::fs::write(&receipt, serde_json::to_vec(&manifest).unwrap()).unwrap();
        assert_eq!(
            delivery_crate_source(&sdk, "auto-ui-dialect").unwrap(),
            source
        );
        let copied = dir.path().join("staged-copy");
        std::fs::create_dir_all(&copied).unwrap();
        std::fs::write(copied.join("Cargo.toml"), original).unwrap();
        std::fs::create_dir_all(copied.join("src")).unwrap();
        std::fs::write(copied.join("src/lib.rs"), lib).unwrap();
        assert!(delivery_installed_ui_source(&sdk, "auto-ui-dialect", Some(&copied)).is_ok());
        std::fs::write(copied.join("Cargo.toml"), b"modified during copy").unwrap();
        assert!(delivery_installed_ui_source(&sdk, "auto-ui-dialect", Some(&copied)).is_err());
        std::fs::write(source.join("Cargo.toml"), b"tampered").unwrap();
        assert!(delivery_crate_source(&sdk, "auto-ui-dialect").is_err());
        std::fs::write(source.join("Cargo.toml"), original).unwrap();
        std::fs::write(source.join("extra.rs"), b"unlisted").unwrap();
        assert!(delivery_crate_source(&sdk, "auto-ui-dialect").is_err());
        std::fs::remove_file(source.join("extra.rs")).unwrap();
        manifest["schema"] = serde_json::json!("man-install/999");
        std::fs::write(&receipt, serde_json::to_vec(&manifest).unwrap()).unwrap();
        assert!(delivery_crate_source(&sdk, "auto-ui-dialect").is_err());
        manifest["schema"] = serde_json::json!("man-install/1");
        manifest["source_closure"]["packages"][0]["source_repo"] = serde_json::json!("auto-lang");
        std::fs::write(&receipt, serde_json::to_vec(&manifest).unwrap()).unwrap();
        assert!(delivery_crate_source(&sdk, "auto-ui-dialect").is_err());
    }

    #[test]
    fn plan842_invalid_language_override_does_not_fall_back() {
        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                match &self.0 {
                    Some(v) => std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", v),
                    None => std::env::remove_var("AUTO_DELIVERY_SOURCE_ROOT"),
                }
            }
        }
        let _restore = Restore(std::env::var_os("AUTO_DELIVERY_SOURCE_ROOT"));
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", dir.path().join("missing"));
        let err = delivery_producer_root().unwrap_err().to_string();
        assert!(err.contains("AUTO_DELIVERY_SOURCE_ROOT"), "{err}");
    }

    /// PLAN-792 端到端：generate_rust_ui_delivery 真实生成——镜像布局
    /// （crates/ + 根级编译输入）、自包含应用清单（path 依赖 + pin 块）、
    /// 资源 allowlist + hash、delivery-manifest.json 身份字段、外来目录
    /// 显式拒绝、再交付（标记在案）重生成。不跑 cargo（锁/构建由交付
    /// driver 的 V01/V02 覆盖——本测试是生成器内容门）。
    #[test]
    fn delivery_bundle_end_to_end() {
        let dir = tempfile::tempdir().unwrap();
        let producer = test_producer_root();
        let project = dir.path().join("proj");
        let front = project.join("src").join("front");
        std::fs::create_dir_all(&front).unwrap();
        std::fs::write(
            project.join("pac.at"),
            "{ name: \"ui-minimal\", scene: \"ui\", render: \"rust\", window: \"fit\" }",
        )
        .unwrap();
        std::fs::write(
            front.join("app.at"),
            "widget App {\n    model {\n        var count int = 0\n    }\n    view {\n        col {\n            text `Count: ${.count}`\n            image (src: \"avatar.png\") {\n                style: \"w-16 h-16\"\n            }\n            button \"+1\" { onclick: () => {.count += 1} }\n            style: \"items-center gap-4 p-6\"\n        }\n    }\n}\n",
        )
        .unwrap();
        std::fs::write(front.join("avatar.png"), b"\x89PNG-fixture-bytes").unwrap();

        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                match &self.0 {
                    Some(v) => std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", v),
                    None => std::env::remove_var("AUTO_DELIVERY_SOURCE_ROOT"),
                }
            }
        }
        let _restore = Restore(std::env::var_os("AUTO_DELIVERY_SOURCE_ROOT"));
        std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", &producer);

        let delivery = dir.path().join("delivery");
        generate_rust_ui_delivery(&project, &delivery).expect("交付生成失败");

        // 镜像布局 + 根级编译输入
        assert!(delivery.join("crates/auto-lang/src/lib.rs").is_file());
        assert!(delivery
            .join("crates/patches/iced_widget/src/lib.rs")
            .is_file());
        let runtime = delivery_crate_source(&producer, "auto-ui-runtime").unwrap();
        let input = "patches/iced_widget/src/text_input.rs";
        assert_eq!(
            std::fs::read(delivery.join("crates").join(input)).unwrap(),
            std::fs::read(runtime.parent().unwrap().join(input)).unwrap(),
            "delivery must use the UI owner's widget implementation"
        );
        for rel in DELIVERY_ROOT_INPUTS {
            assert!(delivery.join(rel).is_file(), "根级编译输入缺失：{rel}");
        }
        // 根 manifest：消费根 patch + default-members + app 成员
        let root_manifest = std::fs::read_to_string(delivery.join("Cargo.toml")).unwrap();
        assert!(root_manifest.contains("[patch.crates-io]"));
        assert!(root_manifest.contains("default-members = [\"app\"]"));
        assert!(root_manifest.contains("\"app\""));
        // 投影修剪生效
        let vendored =
            std::fs::read_to_string(delivery.join("crates/auto-lang/Cargo.toml")).unwrap();
        assert!(
            !vendored.lines().any(|l| l.contains("autodown-core = ")),
            "跨仓 optional dep 边剥除"
        );
        // PLAN-901：TestCase 常驻依赖随包（不再剥除），测试 feature 行消失。
        assert!(
            vendored
                .lines()
                .any(|l| l.contains("auto-test-case = { path = \"../auto-test-case\" }")),
            "常驻 TestCase 依赖随包保留"
        );
        assert!(
            !vendored.lines().any(|l| l.starts_with("test-cases = ")),
            "测试 feature 行已随拍平消失"
        );
        // 常驻闭包新成员：crate 与 vendor 树实际拷入交付根。
        assert!(delivery.join("crates/auto-test-case/Cargo.toml").is_file());
        assert!(
            delivery
                .join("vendor/autodown-test-parser/Cargo.toml")
                .is_file(),
            "vendored parser 树随包（PLAN-901）"
        );
        assert!(
            !vendored.contains("../../../auto-down"),
            "跨仓 path 引用零残留（重定位安全）"
        );
        // PLAN-901 r2/§5.5：交付闭包 web owner 成员随包（890 谱系缺口修复），
        // 跨仓 path 投影为包内兄弟、根 manifest 携带 web 继承包表。
        assert!(delivery.join("crates/auto-web/Cargo.toml").is_file());
        assert!(delivery
            .join("crates/auto-web-contract/Cargo.toml")
            .is_file());
        let web_manifest =
            std::fs::read_to_string(delivery.join("crates/auto-web/Cargo.toml")).unwrap();
        assert!(
            web_manifest
                .lines()
                .any(|l| l.contains("path = \"../auto-host-runtime\"")),
            "web 跨仓语言 path 投影为包内兄弟：{web_manifest}"
        );
        assert!(
            !web_manifest.contains("../../../auto-lang"),
            "web 跨仓 path 引用零残留（重定位安全）"
        );
        let apigen_manifest =
            std::fs::read_to_string(delivery.join("crates/auto-api-gen/Cargo.toml")).unwrap();
        // PLAN-906 retired api-gen's auto-web dependency (vue/axum generation
        // is reached through auto_web directly); the delivered manifest must
        // carry no web dependency at all — PLAN-910 repaired this stale
        // Plan-901 assertion (red on base since 906).
        assert!(
            !apigen_manifest
                .lines()
                .any(|l| l.trim_start().starts_with("auto-web")),
            "api-gen 交付清单不得含 auto-web 依赖（906 退役）：{apigen_manifest}"
        );
        assert!(
            apigen_manifest.contains("path = \"../auto-generation-core\""),
            "api-gen 对 auto-generation-core 的包内兄弟投影在案：{apigen_manifest}"
        );
        assert!(
            !apigen_manifest.contains("../../../auto-web"),
            "api-gen 跨仓 path 引用零残留（重定位安全）"
        );
        assert!(
            root_manifest.contains("[workspace.package]"),
            "web 继承包表随交付根发行"
        );
        assert!(
            root_manifest.contains("exclude = [")
                && root_manifest.contains("vendor/autodown-test-parser"),
            "冻结快照树随包独立解析（producer 同款 exclude）"
        );
        if cfg!(feature = "ace-vue") {
            for name in CHECKED_TOOL_CRATES {
                assert!(delivery.join("crates").join(name).join("Cargo.toml").exists());
            }
            for tree in CHECKED_TOOL_TREES {
                assert!(root_manifest.contains(tree));
                assert!(delivery.join(tree).join("Cargo.toml").exists());
            }
            let manifest = |name: &str| -> toml::Value {
                let path = delivery.join("crates").join(name).join("Cargo.toml");
                toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
            };
            let runtime = manifest("auto-ui-runtime");
            assert_eq!(runtime["features"]["default"][0].as_str(), Some("ui-iced"));
            assert_eq!(runtime["dependencies"]["ace-av"]["optional"].as_bool(), Some(true));
            assert_eq!(runtime["dependencies"]["ace-av"]["path"].as_str(), Some("../av"));
            let tools = manifest("auto-ui-tools");
            assert_eq!(tools["features"]["default"][0].as_str(), Some("ace-vue"));
            assert_eq!(tools["features"]["ace-vue"][0].as_str(), Some("auto-ui-runtime/ace-bridge"));
        }
        // 应用清单：自包含 path 依赖 + pin 块；无 workspace 继承
        let app_manifest = std::fs::read_to_string(delivery.join("app/Cargo.toml")).unwrap();
        assert!(!app_manifest.contains("auto-lang = { path = \"../crates/auto-lang\" }"));
        assert!(!app_manifest.contains(".workspace = true"));
        assert!(
            app_manifest.contains("wgpu-hal = { version = \"=27."),
            "drift pin 在列"
        );
        // 生成 main.rs：handler + 本地资产引用（与开发模式同一编译相位）
        let main_rs = std::fs::read_to_string(delivery.join("app/src/main.rs")).unwrap();
        assert!(main_rs.contains("avatar.png"), "本地资产引用");
        assert!(main_rs.contains("count"), "handler 状态字段");
        assert!(
            main_rs.contains("auto_ui_runtime::ui::desktop_protocol"),
            "桌面入口须使用 UI owner"
        );
        assert!(
            !main_rs.contains("auto_lang::"),
            "交付 main.rs 不得使用旧 auto-lang 门面"
        );
        let main_start = main_rs.find("fn main()").expect("generated main");
        let install = main_rs[main_start..]
            .find("install_generated_ui_host();")
            .expect("main installs UI host");
        let render = main_rs[main_start..]
            .find("parse_render_cli")
            .expect("desktop entry");
        assert!(
            install < render,
            "UI host must be installed before desktop routing"
        );
        // 资源 allowlist + hash（R1-F01：sha256——随包 verify.py 可独立校验）
        let asset = delivery.join("assets/avatar.png");
        assert!(asset.is_file(), "资源入包");
        let verify_entry = delivery.join("verify.py");
        assert!(verify_entry.is_file(), "随包受管校验入口 verify.py 在案");
        assert!(
            std::fs::read_to_string(&verify_entry)
                .unwrap()
                .contains("sha256"),
            "verify.py 消费清单 sha256"
        );
        let manifest: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(delivery.join("delivery-manifest.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(manifest["schema"], "generated-ui-delivery/1");
        assert_eq!(manifest["verification"]["entry"], "verify.py");
        let resources = manifest["resources"].as_array().unwrap();
        assert_eq!(resources.len(), 1);
        assert_eq!(resources[0]["rel"], "avatar.png");
        let content = std::fs::read(&asset).unwrap();
        use sha2::{Digest, Sha256};
        assert_eq!(
            resources[0]["sha256"].as_str().unwrap(),
            format!("{:x}", Sha256::digest(&content)),
            "资源 sha256 与文件实际值相等"
        );
        // producer 身份字段（git/ui_gen 指纹/来源可追溯）
        assert!(manifest["producer"]["ui_gen_fingerprint"].is_string());
        assert!(manifest["producer"]["source_root"].is_string());
        assert!(manifest["producer"]["ui_source_root"].is_string());
        assert!(manifest["producer"]["ui_git_head"].is_string());
        let dialect = manifest["crates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["name"] == "auto-ui-dialect")
            .unwrap();
        assert_eq!(dialect["origin_repo"], "auto-ui");
        // 闭包规模如实披露（受管包含语言源码——非纯 core）
        assert_eq!(manifest["disclosure"]["includes_language_source"], true);
        assert!(
            manifest["disclosure"]["total_bytes"].as_u64().unwrap() > 1_000_000,
            "auto-lang 全库规模明示"
        );
        assert!(manifest["pins"]["wgpu-hal"].is_string(), "pin 表在案");

        // 再交付：标记在案 → 唯一名 staging 重生成+整体换装成功（旧包换出）
        generate_rust_ui_delivery(&project, &delivery).expect("再交付失败");
        assert!(
            !delivery_sibling_path(&delivery, "delivery-old").exists(),
            "换出残桩已清理"
        );
        let staging_leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .contains(".delivery-staging-")
            })
            .collect();
        assert!(
            staging_leftovers.is_empty(),
            "成功/失败路径均不残留 staging"
        );
        assert!(
            !delivery.join(DELIVERY_STAGING_MARKER).exists(),
            "staging 属主标记不随交付包发行"
        );

        // 外来目录显式拒绝（非空且无标记）
        let foreign = dir.path().join("foreign");
        std::fs::create_dir_all(&foreign).unwrap();
        std::fs::write(foreign.join("mine.txt"), b"keep").unwrap();
        assert!(generate_rust_ui_delivery(&project, &foreign).is_err());
        assert!(foreign.join("mine.txt").is_file(), "外来内容不被覆盖");
    }

    /// R2-F01/R3-F01 永久用例：外来同级目录字节保留——①固定名 staging
    /// 位（.delivery.delivery-staging，历史保留名）上的外来内容不被触碰；
    /// ②**另一应用的合法交付包**（带自己的 delivery-manifest.json，R3 反例
    /// 复放）放在历史固定换出名（.delivery.delivery-old）上：再交付成功
    /// 且该应用数据完整存活（本轮起 backup 用唯一名+事务标记，固定名
    /// 从此不被认领）；③陈残 GC：带换出标记+清单的模式名残桩被回收、
    /// 仅带清单（无事务标记）的模式名外来目录不被删除；④正常换装恢复。
    #[test]
    fn delivery_foreign_sibling_dirs_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let producer = test_producer_root();
        let project = dir.path().join("proj");
        let front = project.join("src").join("front");
        std::fs::create_dir_all(&front).unwrap();
        std::fs::write(
            project.join("pac.at"),
            "{ name: \"uiminimal\", scene: \"ui\", render: \"rust\", window: \"fit\" }",
        )
        .unwrap();
        std::fs::write(
            front.join("app.at"),
            "widget App {\n    view {\n        col {\n            text `hi`\n        }\n    }\n}\n",
        )
        .unwrap();

        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                match &self.0 {
                    Some(v) => std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", v),
                    None => std::env::remove_var("AUTO_DELIVERY_SOURCE_ROOT"),
                }
            }
        }
        let _restore = Restore(std::env::var_os("AUTO_DELIVERY_SOURCE_ROOT"));
        std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", &producer);

        let delivery = dir.path().join("delivery");
        // ① 固定名 staging 位上的外来内容（R2 反例 1 复放）
        let legacy_stage = delivery_sibling_path(&delivery, "delivery-staging");
        std::fs::create_dir_all(&legacy_stage).unwrap();
        std::fs::write(legacy_stage.join("mine.txt"), b"unrelated sibling data").unwrap();
        generate_rust_ui_delivery(&project, &delivery).expect("外来固定名 staging 不应阻断首交");
        assert_eq!(
            std::fs::read(legacy_stage.join("mine.txt")).unwrap(),
            b"unrelated sibling data",
            "外来 staging 位内容字节保留"
        );

        // ② 另一应用的合法交付包占据历史固定换出名（R3 反例复放：有效
        // manifest + 该应用用户数据——"marker 存在 ≠ 本次操作归属"）
        let other_app = dir.path().join("other-app");
        let other_proj = dir.path().join("other-proj");
        let other_front = other_proj.join("src").join("front");
        std::fs::create_dir_all(&other_front).unwrap();
        std::fs::write(
            other_proj.join("pac.at"),
            "{ name: \"unrelated_app\", scene: \"ui\", render: \"rust\", window: \"fit\" }",
        )
        .unwrap();
        std::fs::write(
            other_front.join("app.at"),
            "widget App {\n    view {\n        col {\n            text `hi`\n        }\n    }\n}\n",
        )
        .unwrap();
        generate_rust_ui_delivery(&other_proj, &other_app).expect("他应用交付生成失败");
        let legacy_trash = delivery_sibling_path(&delivery, "delivery-old");
        std::fs::rename(&other_app, &legacy_trash).unwrap();
        std::fs::create_dir_all(legacy_trash.join("app")).unwrap();
        std::fs::write(
            legacy_trash.join("app").join("unrelated-user-data.txt"),
            b"another application's valid delivery",
        )
        .unwrap();
        let other_manifest_before =
            std::fs::read(legacy_trash.join("delivery-manifest.json")).unwrap();
        generate_rust_ui_delivery(&project, &delivery).expect("固定名他应用交付不应阻断再交付");
        assert!(
            legacy_trash.join("delivery-manifest.json").is_file(),
            "历史固定名上的他应用交付完整存活"
        );
        assert!(
            legacy_trash
                .join("app")
                .join("unrelated-user-data.txt")
                .is_file(),
            "他应用用户数据存活（不凭清单文件名认领）"
        );
        // 他应用交付字节原样（身份未被冒认修改）
        assert_eq!(
            std::fs::read(legacy_trash.join("delivery-manifest.json")).unwrap(),
            other_manifest_before,
            "固定名上的他应用交付字节不变"
        );

        // ③ 陈残 GC：带换出标记+清单的模式名残桩被回收；仅清单无标记的
        // 模式名外来目录不被删除
        let stale = dir.path().join(".delivery.delivery-old-999999-1");
        std::fs::create_dir_all(stale.join("app")).unwrap();
        std::fs::write(
            stale.join("delivery-manifest.json"),
            "{\"schema\":\"generated-ui-delivery/1\"}",
        )
        .unwrap();
        std::fs::write(stale.join(DELIVERY_SWAP_MARKER), "pid=999999\n").unwrap();
        let future_backup = dir.path().join(".delivery.delivery-old-777777-3");
        std::fs::create_dir_all(future_backup.join("app")).unwrap();
        std::fs::write(
            future_backup.join("delivery-manifest.json"),
            "{\"schema\":\"generated-ui-delivery/999\"}",
        )
        .unwrap();
        std::fs::write(future_backup.join(DELIVERY_SWAP_MARKER), "pid=777777\n").unwrap();
        std::fs::write(future_backup.join("app/mine.txt"), b"future backup").unwrap();
        let foreign_patterned = dir.path().join(".delivery.delivery-old-888888-2");
        std::fs::create_dir_all(foreign_patterned.join("app")).unwrap();
        std::fs::write(
            foreign_patterned.join("delivery-manifest.json"),
            "{\"schema\":\"generated-ui-delivery/1\"}",
        )
        .unwrap();
        std::fs::write(
            foreign_patterned.join("app").join("mine.txt"),
            b"no transaction marker",
        )
        .unwrap();
        generate_rust_ui_delivery(&project, &delivery).expect("GC 轮次失败");
        assert!(!stale.exists(), "带事务标记的陈残被 GC 回收");
        assert_eq!(
            std::fs::read(future_backup.join("app/mine.txt")).unwrap(),
            b"future backup",
            "未知版本备份不能被 GC 删除"
        );
        assert!(
            foreign_patterned.join("app").join("mine.txt").is_file(),
            "无事务标记的模式名外来目录不被删除"
        );

        // ④ 正常换装恢复（本轮唯一名 backup 均已随成功清理；固定名上的
        // 他应用交付与模式名外来目录持续存活，不属本生成器清理范围）
        generate_rust_ui_delivery(&project, &delivery).expect("正常再交付失败");
        let backups: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".delivery-old-"))
            .collect();
        assert!(
            backups
                .iter()
                .all(|e| e.path().join("app").join("mine.txt").is_file()),
            "模式名位仅存外来数据（无事务标记不被清理），本轮 backup 已清"
        );
    }

    /// R4-F01 永久用例：根缺失/唯一备份 + 生成失败保旧——旧根换出并写
    /// 换出标记后、staging 落位前中断留下的待恢复态（交付根缺失，唯一旧
    /// 包在 backup），重试生成失败时绝不可删该备份；成功重试后才可回收
    /// （此刻已被新包替代）。换出标记 ≠ 已提交可回收。
    #[test]
    fn delivery_gc_preserves_pending_recovery_backup() {
        let dir = tempfile::tempdir().unwrap();
        let producer = test_producer_root();
        let project = dir.path().join("proj");
        let front = project.join("src").join("front");
        std::fs::create_dir_all(&front).unwrap();
        let write_pac = |modules: &str| {
            std::fs::write(
                project.join("pac.at"),
                format!(
                    "{{ name: \"uiminimal\", scene: \"ui\", render: \"rust\", window: \"fit\" }}\n{modules}"
                ),
            )
            .unwrap();
        };
        write_pac("");
        std::fs::write(
            front.join("app.at"),
            "widget App {\n    view {\n        col {\n            text `hi`\n        }\n    }\n}\n",
        )
        .unwrap();

        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                match &self.0 {
                    Some(v) => std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", v),
                    None => std::env::remove_var("AUTO_DELIVERY_SOURCE_ROOT"),
                }
            }
        }
        let _restore = Restore(std::env::var_os("AUTO_DELIVERY_SOURCE_ROOT"));
        std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", &producer);

        let delivery = dir.path().join("recovery-target");
        generate_rust_ui_delivery(&project, &delivery).expect("首交失败");
        let last_good = delivery.join("app").join("last-good-user-data.txt");
        std::fs::write(&last_good, b"last good artifact must survive failed retry").unwrap();
        let manifest_before = std::fs::read(delivery.join("delivery-manifest.json")).unwrap();

        // 模拟 delivery_swap_in 中断态：旧根已换出+事务标记已写，新包未落位。
        let backup = dir.path().join(".recovery-target.delivery-old-999999-3");
        std::fs::rename(&delivery, &backup).unwrap();
        std::fs::write(backup.join(DELIVERY_SWAP_MARKER), "pid=999999\n").unwrap();
        assert!(!delivery.exists(), "待恢复态：交付根缺失");

        // 失败重试（sidecar 模块缺失——apply 阶段在 GC 之后判红）。
        write_pac("\nrust_sidecar {\n    modules: [\"glue:missing.rs\"]\n}\n");
        let err = generate_rust_ui_delivery(&project, &delivery)
            .expect_err("缺 sidecar 模块的重试必须显式 Err");
        assert!(
            err.to_string().contains("module 'glue'") || err.to_string().contains("not found"),
            "失败诊断指向缺失模块（实际：{err}）"
        );
        assert!(!delivery.exists(), "失败后不落新包");
        assert!(backup.is_dir(), "待恢复唯一旧包存活");
        assert!(
            backup.join("app").join("last-good-user-data.txt").is_file(),
            "last-good 载荷存活"
        );
        assert_eq!(
            std::fs::read(backup.join("delivery-manifest.json")).unwrap(),
            manifest_before,
            "备份清单字节不变"
        );
        assert!(
            backup.join(DELIVERY_SWAP_MARKER).is_file(),
            "换出标记保留（事务未完成）"
        );

        // 成功重试：新包落位后才允许回收已被替代的旧备份。
        write_pac("");
        generate_rust_ui_delivery(&project, &delivery).expect("成功重试失败");
        assert!(
            delivery.join("delivery-manifest.json").is_file(),
            "成功重试后新交付在位"
        );
        assert!(!backup.exists(), "成功发布后旧备份才可回收");
        assert!(!delivery.join(DELIVERY_STAGING_MARKER).exists());
    }

    #[test]
    fn delivery_gc_preserves_backup_when_corrupt_replacement_retry_fails() {
        let dir = tempfile::tempdir().unwrap();
        let producer = test_producer_root();
        let project = dir.path().join("proj");
        let front = project.join("src").join("front");
        std::fs::create_dir_all(&front).unwrap();
        let write_pac = |modules: &str| {
            std::fs::write(
                project.join("pac.at"),
                format!(
                    "{{ name: \"uiminimal\", scene: \"ui\", render: \"rust\", window: \"fit\" }}\n{modules}"
                ),
            )
            .unwrap();
        };
        write_pac("");
        std::fs::write(
            front.join("app.at"),
            "widget App {\n    view {\n        col {\n            text `hi`\n        }\n    }\n}\n",
        )
        .unwrap();

        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                match &self.0 {
                    Some(v) => std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", v),
                    None => std::env::remove_var("AUTO_DELIVERY_SOURCE_ROOT"),
                }
            }
        }
        let _restore = Restore(std::env::var_os("AUTO_DELIVERY_SOURCE_ROOT"));
        std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", &producer);

        let delivery = dir.path().join("recovery-target");
        generate_rust_ui_delivery(&project, &delivery).expect("首交失败");
        let last_good = delivery.join("app").join("last-good-user-data.txt");
        std::fs::write(&last_good, b"last good artifact must survive failed retry").unwrap();
        let manifest_before = std::fs::read(delivery.join("delivery-manifest.json")).unwrap();

        // 模拟 delivery_swap_in 中断态：旧根已换出+事务标记已写，新包未落位。
        let backup = dir.path().join(".recovery-target.delivery-old-999999-3");
        std::fs::rename(&delivery, &backup).unwrap();
        std::fs::write(backup.join(DELIVERY_SWAP_MARKER), "pid=999999\n").unwrap();
        assert!(!delivery.exists(), "待恢复态：交付根缺失");
        std::fs::create_dir_all(delivery.join("app")).unwrap();
        std::fs::write(delivery.join("delivery-manifest.json"), &manifest_before).unwrap();
        std::fs::write(delivery.join("app/Cargo.toml"), b"corrupt replacement").unwrap();

        // 失败重试（sidecar 模块缺失——apply 阶段在 GC 之后判红）。
        write_pac("\nrust_sidecar {\n    modules: [\"glue:missing.rs\"]\n}\n");
        let err = generate_rust_ui_delivery(&project, &delivery)
            .expect_err("缺 sidecar 模块的重试必须显式 Err");
        assert!(
            err.to_string().contains("module 'glue'") || err.to_string().contains("not found"),
            "失败诊断指向缺失模块（实际：{err}）"
        );
        assert_eq!(
            std::fs::read(delivery.join("app/Cargo.toml")).unwrap(),
            b"corrupt replacement",
            "失败后受损根原样保留"
        );
        assert!(backup.is_dir(), "待恢复唯一旧包存活");
        assert!(
            backup.join("app").join("last-good-user-data.txt").is_file(),
            "last-good 载荷存活"
        );
        assert_eq!(
            std::fs::read(backup.join("delivery-manifest.json")).unwrap(),
            manifest_before,
            "备份清单字节不变"
        );
        assert!(
            backup.join(DELIVERY_SWAP_MARKER).is_file(),
            "换出标记保留（事务未完成）"
        );

        // 成功重试：新包落位后才允许回收已被替代的旧备份。
        write_pac("");
        generate_rust_ui_delivery(&project, &delivery).expect("成功重试失败");
        assert!(
            delivery.join("delivery-manifest.json").is_file(),
            "成功重试后新交付在位"
        );
        assert!(!backup.exists(), "成功发布后旧备份才可回收");
        assert!(!delivery.join(DELIVERY_STAGING_MARKER).exists());
    }

    /// R1-F02 永久用例：再交付准备失败保留旧交付——成功交付后，producer
    /// 破损（闭包 crate 缺 manifest）的再交付显式 Err，旧包字节/标记/
    /// sentinel 完整；producer 恢复后再交付成功（换装）。
    #[test]
    fn delivery_redelivery_failure_preserves_old() {
        let dir = tempfile::tempdir().unwrap();
        let producer = test_producer_root();
        let project = dir.path().join("proj");
        let front = project.join("src").join("front");
        std::fs::create_dir_all(&front).unwrap();
        std::fs::write(
            project.join("pac.at"),
            "{ name: \"uiminimal\", scene: \"ui\", render: \"rust\", window: \"fit\" }",
        )
        .unwrap();
        std::fs::write(
            front.join("app.at"),
            "widget App {\n    model {\n        var count int = 0\n    }\n    view {\n        col {\n            text `Count: ${.count}`\n            button \"+1\" { onclick: () => {.count += 1} }\n        }\n    }\n}\n",
        )
        .unwrap();

        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                match &self.0 {
                    Some(v) => std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", v),
                    None => std::env::remove_var("AUTO_DELIVERY_SOURCE_ROOT"),
                }
            }
        }
        let _restore = Restore(std::env::var_os("AUTO_DELIVERY_SOURCE_ROOT"));
        std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", &producer);

        let delivery = dir.path().join("delivery");
        generate_rust_ui_delivery(&project, &delivery).expect("首交失败");
        let sentinel = delivery.join("app").join("previous-build.txt");
        std::fs::write(&sentinel, b"old delivery must survive failed preparation").unwrap();
        let manifest_before =
            std::fs::read_to_string(delivery.join("delivery-manifest.json")).unwrap();

        // 破损 producer：crates/auto-lang 目录在但缺 manifest（复放 R1 反例）
        let broken = dir.path().join("broken-producer");
        std::fs::create_dir_all(broken.join("crates").join("auto-lang")).unwrap();
        std::fs::write(broken.join("Cargo.toml"), "[workspace]\n").unwrap();
        std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", &broken);
        let err = generate_rust_ui_delivery(&project, &delivery)
            .expect_err("破损 producer 的再交付必须显式 Err");
        assert!(
            err.to_string().contains("预检失败"),
            "预检判红（实际：{err}）"
        );
        assert!(sentinel.is_file(), "旧交付 sentinel 存活");
        assert_eq!(
            std::fs::read_to_string(delivery.join("delivery-manifest.json")).unwrap(),
            manifest_before,
            "旧交付清单字节不变"
        );
        assert!(
            !delivery_sibling_path(&delivery, "delivery-staging").exists()
                || std::fs::read_dir(delivery_sibling_path(&delivery, "delivery-staging"))
                    .map(|mut it| it.next().is_none())
                    .unwrap_or(true),
            "失败后无残留 staging（或仅空壳）"
        );

        // A future manifest must not be interpreted or replaced by this version.
        std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", &producer);
        let manifest_path = delivery.join("delivery-manifest.json");
        let mut future: serde_json::Value = serde_json::from_str(&manifest_before).unwrap();
        future["schema"] = serde_json::json!("generated-ui-delivery/999");
        let future_bytes = serde_json::to_vec(&future).unwrap();
        std::fs::write(&manifest_path, &future_bytes).unwrap();
        let verify = std::process::Command::new("python")
            .arg(delivery.join("verify.py"))
            .output()
            .expect("run installed delivery verifier");
        assert!(!verify.status.success());
        assert!(String::from_utf8_lossy(&verify.stdout)
            .contains("unsupported delivery manifest schema"));
        let error =
            generate_rust_ui_delivery(&project, &delivery).expect_err("unknown schema must fail");
        assert!(error.to_string().contains("schema"), "{error}");
        assert_eq!(std::fs::read(&manifest_path).unwrap(), future_bytes);
        assert_eq!(
            std::fs::read(&sentinel).unwrap(),
            b"old delivery must survive failed preparation"
        );
        std::fs::write(&manifest_path, &manifest_before).unwrap();
        let verify = std::process::Command::new("python")
            .arg(delivery.join("verify.py"))
            .output()
            .expect("run restored delivery verifier");
        assert!(
            verify.status.success(),
            "{}",
            String::from_utf8_lossy(&verify.stdout)
        );

        // producer 恢复 → 再交付成功（新包换入，旧 sentinel 随旧包换出）
        generate_rust_ui_delivery(&project, &delivery).expect("恢复后再交付失败");
        assert!(delivery.join("delivery-manifest.json").is_file());
    }

    /// R1-F03 永久用例：sidecar 外部 path 显式拒绝——绝对路径（含与
    /// producer 不同根）与越出交付根的相对 `..` 均判红且不产出；registry
    /// 版本依赖照常入清单；包内相对 path（../crates/…）合法。
    #[test]
    fn delivery_sidecar_external_path_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let producer = test_producer_root();
        let project = dir.path().join("proj");
        let front = project.join("src").join("front");
        std::fs::create_dir_all(&front).unwrap();
        let base_pac = "{ name: \"uiminimal\", scene: \"ui\", render: \"rust\", window: \"fit\" }";

        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                match &self.0 {
                    Some(v) => std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", v),
                    None => std::env::remove_var("AUTO_DELIVERY_SOURCE_ROOT"),
                }
            }
        }
        let _restore = Restore(std::env::var_os("AUTO_DELIVERY_SOURCE_ROOT"));
        std::env::set_var("AUTO_DELIVERY_SOURCE_ROOT", &producer);

        let mk_project = |sidecar_block: &str| {
            std::fs::create_dir_all(&front).unwrap();
            std::fs::write(
                project.join("pac.at"),
                format!("{base_pac}\n{sidecar_block}"),
            )
            .unwrap();
            std::fs::write(
                front.join("app.at"),
                "widget App {\n    view {\n        col {\n            text `hi`\n        }\n    }\n}\n",
            )
            .unwrap();
        };

        // 绝对路径（与 producer 不同根——复放 R1 反例形态）
        mk_project(
            "\nrust_sidecar {\n    deps: [\"auto-val:path:D:/some-other-root/crates/auto-val\"]\n}\n",
        );
        let delivery = dir.path().join("d-abs");
        let err = generate_rust_ui_delivery(&project, &delivery)
            .expect_err("外部绝对 path sidecar 必须拒绝");
        assert!(
            err.to_string().contains("外部绝对/根相对"),
            "绝对路径诊断（实际：{err}）"
        );
        assert!(!delivery.join("app/Cargo.toml").is_file(), "拒绝时不产出");

        // Windows 根相对路径（R2 反例复放：is_absolute 为假但 path::join
        // 语义丢弃基目录、解析落当前盘根——实际指向主检出）
        mk_project(
            "\nrust_sidecar {\n    deps: [\"auto-val:path:/autostack/auto-lang/crates/auto-val\"]\n}\n",
        );
        let delivery = dir.path().join("d-rootrel");
        let err = generate_rust_ui_delivery(&project, &delivery)
            .expect_err("Windows 根相对 path sidecar 必须拒绝");
        assert!(
            err.to_string().contains("根相对"),
            "根相对诊断（实际：{err}）"
        );
        assert!(!delivery.join("app/Cargo.toml").is_file(), "拒绝时不产出");

        // R3 反例复放：raw TOML 单引号内联表——sidecar 原样写入
        // `name = {path='...'}`（合法 TOML，旧文本匹配绕过；TOML 语义校验同拒）
        let ext = dir.path().join("external-crate");
        std::fs::create_dir_all(&ext).unwrap();
        std::fs::write(
            ext.join("Cargo.toml"),
            "[package]\nname=\"x\"\nversion=\"0.1.0\"\n",
        )
        .unwrap();
        let spec = format!(
            "raw-ext:{{path='{}'}}",
            ext.to_string_lossy().replace('\\', "/")
        );
        mk_project(&format!(
            "\nrust_sidecar {{\n    deps: [\"{}\"]\n}}\n",
            spec
        ));
        let delivery = dir.path().join("d-rawtoml");
        let err = generate_rust_ui_delivery(&project, &delivery)
            .expect_err("单引号内联表 path sidecar 必须拒绝");
        assert!(
            err.to_string().contains("外部绝对/根相对"),
            "TOML 语义诊断（实际：{err}）"
        );
        assert!(!delivery.join("app/Cargo.toml").is_file(), "拒绝时不产出");

        // 相对 `..` 越出交付根
        mk_project("\nrust_sidecar {\n    deps: [\"ext:path:../../../outside\"]\n}\n");
        let delivery = dir.path().join("d-esc");
        let err = generate_rust_ui_delivery(&project, &delivery)
            .expect_err("越出交付根的相对 path sidecar 必须拒绝");
        assert!(
            err.to_string().contains("越出交付根"),
            "越界诊断（实际：{err}）"
        );

        // 合法控制：registry 版本依赖照常；包内相对 path 合法
        mk_project(
            "\nrust_sidecar {\n    deps: [\"libloading:0.8\", \"auto-val:path:../crates/auto-val\"]\n}\n",
        );
        let delivery = dir.path().join("d-ok");
        generate_rust_ui_delivery(&project, &delivery).expect("合法 sidecar 交付失败");
        let app_manifest = std::fs::read_to_string(delivery.join("app/Cargo.toml")).unwrap();
        assert!(
            app_manifest.contains("libloading = \"0.8\""),
            "registry 版本依赖入清单"
        );
        assert!(
            app_manifest.contains("auto-val = { path = \"../crates/auto-val\" }"),
            "包内相对 path 合法"
        );
        assert!(!app_manifest.contains("D:/"), "无绝对路径残留");
    }

    /// PLAN-792：同包 source 重复显式拒绝——bundle 内两份同名 crate 即身份
    /// 冲突红（构造：把 auto-val 目录复制为第二个成员位）。
    #[test]
    fn delivery_duplicate_crate_identity_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let crates = dir.path().join("crates");
        for name in ["auto-lang", "auto-val", "dupe-as-val"] {
            let c = crates.join(name);
            std::fs::create_dir_all(&c).unwrap();
            let pkg = if name == "auto-lang" {
                "auto-lang"
            } else {
                "auto-val"
            };
            std::fs::write(
                c.join("Cargo.toml"),
                format!("[package]\nname = \"{pkg}\"\nversion = \"0.1.0\"\n"),
            )
            .unwrap();
        }
        let err = delivery_assert_unique_crates(dir.path(), "app");
        assert!(err.is_err(), "同包 source 重复必须显式拒绝");
        assert!(
            delivery_assert_unique_crates(dir.path(), "auto-lang").is_err(),
            "应用撞名拒绝"
        );
    }
    #[test]
    fn generated_ui_cargo_uses_canonical_double_dependency() {
        // PLAN-814 T-05（union 迁移自 auto-man api_gen 测试——rust_ui 归属
        // auto-ui-tools 后断言随迁）：UI 工程 manifest canonical 双直依赖。
        // PLAN-815 T-07 子批2 补强：SDK 包（auto-lang-core）与交付 app 清单
        // 同钉——792 driver V01 曾以缺两行红（fresh/locked 真实构建 E0433）。
        let ui_cargo = crate::rust_ui::generate_cargo_toml(
            "image-ui",
            std::path::Path::new("."),
            &crate::rust_ui::PacSource::legacy(),
        );
        assert!(ui_cargo.contains("auto-ui-runtime"));
        assert!(!ui_cargo.contains("auto-lang.workspace = true"));
        assert!(ui_cargo.contains("ui-iced = [\"auto-ui-runtime/ui-iced\"]"));
        assert!(
            ui_cargo.contains("auto-ui-runtime.workspace = true"),
            "canonical 双直依赖须 workspace 继承形态: {ui_cargo}"
        );
        assert!(
            ui_cargo.contains("auto-host-runtime.workspace = true"),
            "SDK 直依赖（auto_host_runtime:: import）: {ui_cargo}"
        );
        let delivery_cargo = generate_delivery_app_manifest(
            "image-ui",
            std::path::Path::new("."),
            &[],
            &PacSource::legacy(),
        );
        assert!(
            delivery_cargo.contains("auto-ui-runtime = { path = \"../crates/auto-ui-runtime\" }"),
            "交付 app 直依赖 canonical runtime: {delivery_cargo}"
        );
        assert!(
            delivery_cargo.contains("auto-host-runtime = { path = \"../crates/auto-host-runtime\" }"),
            "交付 app 直依赖 canonical SDK: {delivery_cargo}"
        );
    }
}

/// PLAN-036 T-04（V-04/V-06）：外部主题包闭包进 front inputs 的单测——
/// 声明=content/identity 双键；未声明=空；篡改=具名 Err（不签 reduced 身份）。
#[cfg(test)]
mod plan036_theme_input_tests {
    use super::*;

    fn pkg_source() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/themes")
    }

    fn write_app(root: &std::path::Path, dep: bool) {
        let pac = if dep {
            "name: \"t\"\nversion: \"0.1.0\"\ndep themes {\n    path: \"vendor/themes\"\n}\n"
        } else {
            "name: \"u\"\nversion: \"0.1.0\"\n"
        };
        std::fs::write(root.join("pac.at"), pac).unwrap();
    }

    #[test]
    fn theme_input_entries_follow_identity_and_reject_tamper() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let pkg = root.join("vendor/themes");
        crate::theme_package::publish_theme_package_snapshot(&pkg_source(), &pkg).unwrap();
        write_app(root, true);

        let entries = theme_input_entries(root).expect("declared package resolves");
        assert_eq!(entries.len(), 2, "content+identity 双键");
        let id = crate::theme_package::verified_theme_input_identity(&pkg).unwrap();
        assert_eq!(entries.get("theme/content"), Some(&id.content_digest));
        assert_eq!(entries.get("theme/identity"), Some(&id.identity_digest));

        // 未声明 = 空（旧行为，零主题键）。
        let tmp2 = tempfile::tempdir().unwrap();
        write_app(tmp2.path(), false);
        assert!(theme_input_entries(tmp2.path()).unwrap().is_empty());

        // 篡改（等长字节翻转）= 具名 Err——必需输入失败不静默跳过、不签 reduced 身份。
        let bytes = std::fs::read(pkg.join("themes.at")).unwrap();
        let mut bad = bytes.clone();
        bad[bytes.len() / 2] ^= 0x01;
        std::fs::write(pkg.join("themes.at"), &bad).unwrap();
        let err = theme_input_entries(root).expect_err("tamper must abort");
        assert!(format!("{err}").contains("主题包"), "{err}");

        // 恢复合法后可再次真实消费（AC-04 恢复语义）。
        std::fs::write(pkg.join("themes.at"), &bytes).unwrap();
        assert_eq!(
            theme_input_entries(root).unwrap(),
            entries,
            "恢复后身份与篡改前一致"
        );
    }
}
