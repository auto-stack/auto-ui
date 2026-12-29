//! Offline AC desktop frontend. Inputs are explicit, including packages.
//! Write one JSON document only after every module has passed validation.
use auto_host_runtime::session::CompilerSession;
use auto_ui_compiler::{
    aura::extract::{clear_view_fragments, extract_widget_from_decl, register_view_fragment},
    design_tokens::recipe::{
        load_and_validate_style_recipes_with_imports, prepare_style_recipe_imports,
    },
    ui_ast::lower_ui,
    ui_gen::rust::{register_store_msg_payloads, RustGenerator},
};
use auto_ui_dialect::{UiCode, UiDialect, UiParser, UiStmt};
use auto_ui_compiler::ui_gen::rust::{editor_ops, native_front as front};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, env, fs, path::PathBuf};

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let out = PathBuf::from(
        args.next()
            .ok_or("usage: ac-surface OUTPUT SOURCE.at ...")?,
    );
    let mut inputs = BTreeMap::new();
    let mut modules = vec![];
    let mut stores = vec![];
    for path in args.map(PathBuf::from) {
        let code = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let key = path
            .to_str()
            .ok_or("expected a Unicode source path")?
            .to_owned();
        if inputs
            .insert(
                key.clone(),
                format!("{:x}", Sha256::digest(code.as_bytes())),
            )
            .is_some()
        {
            return Err(format!("duplicate source {key}"));
        }
        let recipes = prepare_style_recipe_imports(path.parent().unwrap(), &code)
            .map_err(|e| format!("{key}: {e}"))?;
        let mut parser = UiParser::from(code.trim_start_matches('\u{feff}'))
            .with_session(CompilerSession::ui().with_backend("rust"));
        let ast = parser
            .parse_domain(&UiDialect)
            .map(UiCode)
            .and_then(|ast| lower_ui(&ast).map(|ir| ir.ui))
            .map_err(|e| format!("{key}: {e:?}"))?;
        for stmt in ast.domain_stmts() {
            if let UiStmt::StoreDecl(s) = stmt {
                stores.push(s.clone());
            }
            if matches!(stmt, UiStmt::UseWeb(_)) {
                return Err(format!("{key}: web-only dependency"));
            }
        }
        modules.push((key, code, ast, recipes));
    }
    RustGenerator::clear_project_caches();
    register_store_msg_payloads(&stores);
    let mut widgets = BTreeMap::new();
    let mut generator = RustGenerator::new();
    // Typed front records must be registered before resolving collection
    // props on children. Their element types may come from another module.
    let mut records = std::collections::HashMap::new();
    for (_, _, ast, _) in &modules {
        for stmt in ast.core_stmts() {
            if let auto_ui_dialect::ir::Stmt::TypeDecl(t) = stmt {
                if t.kind == auto_ui_dialect::ir::TypeDeclKind::UserType
                    && t.parent.is_none()
                    && t.has.is_empty()
                    && t.generic_params.is_empty()
                    && !t.members.is_empty()
                    && t.members.iter().all(|m| m.value.is_none())
                {
                    records.insert(
                        t.name.to_string(),
                        t.members
                            .iter()
                            .map(|f| {
                                (
                                    f.name.to_string(),
                                    auto_ui_compiler::ui_gen::rust::rust_type_of(&f.ty),
                                )
                            })
                            .collect(),
                    );
                }
            }
        }
    }
    generator.register_front_records(records);
    for store in &stores {
        generator.prime_store_field_types(store);
    }
    let store_root = env::var("AC_STORE_ROOT").ok();
    // Standalone desktop hosts consume this document directly. Keep Store
    // bodies and App handlers exclusively in the linked AC object package.
    let native = env::var("AC_HOST_FRONT").as_deref() == Ok("1");
    for (_, code, ast, _) in &modules {
        generator.register_bare_fn_sigs_from_source(code, true);
        for stmt in ast.domain_stmts() {
            if let UiStmt::WidgetDecl(decl) = stmt {
                generator.register_ac_child(&decl);
                if native {
                    if let [store] = stores.as_slice() {
                        if store_root.as_deref() != Some(decl.name.as_str()) && decl.routes.is_none() {
                            generator.register_borrowed_view(decl.name.as_str(), store.name.as_str());
                        }
                    }
                    let fields = decl.model.iter().flat_map(|model| &model.fields)
                        .filter_map(|field| {
                            let ty = auto_ui_compiler::ui_gen::rust::rust_type_of(&field.ty);
                            matches!(ty.as_str(), "bool" | "String" | "i32" | "i64" | "f32" | "f64")
                                .then(|| (field.name.to_string(), ty))
                        }).collect();
                    generator.register_component_state(decl.name.as_str(), fields);
                }
            }
        }
    }
    let mut children = String::new();
    let mut helpers = String::new();
    let mut editor_imports = std::collections::HashSet::<String>::new();
    let mut private_names = vec![std::collections::HashMap::new(); modules.len()];
    let mut store_schema = None;
    let mut partitions = None;
    let mut schemas = BTreeMap::new();
    if native {
        if store_root.is_none() || env::var("AC_LINK_STATIC").as_deref() != Ok("1") {
            return Err("AC_HOST_FRONT requires a linked static root".into());
        }
        store_schema = match stores.as_slice() {
            [] => None,
            [store] => Some(generator.static_store_declaration(store)?),
            _ => {
                partitions = Some(auto_ui_compiler::ui_gen::rust::native_stores::NativeStores::resolve(
                    modules.iter().map(|(_, _, ast, _)| ast),
                    &stores,
                    store_root.as_deref().unwrap(),
                )?);
                for decl in &stores {
                    let (store, snapshot) = generator.static_store_declaration(decl)?;
                    schemas.insert(decl.name.to_string(), json!({"store":store,"snapshot":snapshot}));
                }
                None
            }
        };
        helpers.push_str(front::AT_BUILTIN_METHOD_SHIMS);
        // Local helpers remain private to the authored module. Prefix only
        // collisions; a single public definition keeps the imported name.
        let mut owners = BTreeMap::<String, Vec<(usize, bool)>>::new();
        for (index, (_, _, ast, _)) in modules.iter().enumerate() {
            for stmt in ast.core_stmts() {
                if let auto_ui_dialect::ir::Stmt::Fn(f) = stmt {
                    owners.entry(f.name.to_string()).or_default().push((index, f.is_pub));
                }
            }
        }
        for (name, declarations) in owners {
            if declarations.len() < 2 {
                continue;
            }
            if declarations.iter().filter(|(_, public)| *public).count() > 1 {
                return Err(format!("ambiguous public native helper {name}"));
            }
            for (index, public) in declarations {
                if !public {
                    let target = format!("__auto_mod_{index}_{name}");
                    if private_names[index].insert(name.clone(), target).is_some() {
                        return Err(format!("duplicate local native helper {name}"));
                    }
                }
            }
        }
    }
    let local_names: std::collections::HashMap<String, String> =
        match env::var("AC_STORE_LOCAL_NAMES") {
            Ok(raw) => serde_json::from_str(&raw).map_err(|e| e.to_string())?,
            Err(_) => Default::default(),
        };
    for (name, target) in &local_names {
        let suffix = target
            .strip_prefix("__auto_mod_")
            .and_then(|s| s.split_once('_'));
        if !matches!(suffix, Some((n, sym)) if n.parse::<usize>().is_ok() && sym == name)
            || name.is_empty()
            || !name.chars().all(|c| c.is_alphanumeric() || c == '_')
        {
            return Err(format!("invalid module alias {target}"));
        }
    }
    for (index, (key, code, ast, recipes)) in modules.iter().enumerate() {
        let tokens = if native {
            auto_ui_dialect::frontend::lexer::Lexer::new(code)
                .tokenize_all().map_err(|e| format!("{key}: {e:?}"))?
        } else {
            vec![]
        };
        if native {
            for token in &tokens {
                if let Some(op) = token.text.strip_prefix("code_editor_") {
                    editor_imports.insert(op.to_owned());
                }
            }
        }
        load_and_validate_style_recipes_with_imports(recipes, ast)
            .map_err(|e| format!("{key}: {e}"))?;
        clear_view_fragments();
        RustGenerator::clear_store_names();
        for stmt in ast.domain_stmts() {
            if let UiStmt::ViewFragmentDecl(frag) = stmt {
                register_view_fragment(&frag);
            }
        }
        let mut aliases = vec![];
        let mut api_imports = vec![];
        for stmt in ast.core_stmts() {
            if let auto_ui_dialect::ir::Stmt::Use(u) = stmt {
                let is_api = (u.paths.len() == 2
                    && u.paths[0].as_str() == "back"
                    && u.paths[1].as_str() == "api")
                    || u.module_path
                        .as_ref()
                        .is_some_and(|mp| mp.display() == "back.api");
                if is_api {
                    if u.items.is_empty() {
                        api_imports.extend(
                            auto_ace_config::config::api_contract_fn_names_for_front(
                                std::path::Path::new(key),
                            ),
                        );
                    } else {
                        api_imports.extend(u.items.iter().map(|s| s.to_string()));
                    }
                    continue;
                }
                for item in &u.items {
                    if stores.iter().any(|s| s.name.as_str() == item.as_str()) {
                        let alias = if aliases.is_empty() {
                            "store"
                        } else {
                            u.paths.last().ok_or("expected store alias")?.as_str()
                        };
                        aliases.push((alias.to_owned(), item.to_string()));
                    }
                }
            }
        }
        if aliases.is_empty() && stores.len() == 1 {
            aliases.push(("store".to_owned(), stores[0].name.to_string()));
        }
        for (alias, name) in aliases {
            generator.register_store(&alias, &name);
        }
        for stmt in ast.domain_stmts() {
            if let UiStmt::WidgetDecl(decl) = stmt {
                let mut decl = decl.clone();
                if native {
                    front::restore_native_handler_types(&tokens, &mut decl);
                }
                let mut widget =
                    extract_widget_from_decl(&decl).map_err(|e| format!("{key}: {e}"))?;
                widget.api_imports = api_imports.clone();
                bind_inputs(&mut widget.view_tree);
                for (_, node) in &mut widget.named_views {
                    bind_inputs(node);
                }
                let is_root = store_root.as_ref() == Some(&widget.name);
                generator.set_local_fn_aliases(if native {
                    private_names[index].clone()
                } else if is_root {
                    local_names.clone()
                } else {
                    Default::default()
                });
                let owner_map = partitions.as_ref().map(|plan| plan.bind(&mut generator, &widget)).transpose()?;
                let mut face = generator
                    .ac_surface(&widget)
                    .map_err(|e| format!("{key}: {e}"))?;
                if is_root {
                    if env::var("AC_LINK_STATIC").as_deref() == Ok("1") {
                        // A component may omit Init, but a declared handler must
                        // survive extraction and remain in the AC event contract.
                        let declared = decl.on.iter().flat_map(|on| &on.handlers)
                            .filter(|h| h.pattern == ".Init").count();
                        if declared != widget.lifecycle.iter().filter(|lc| lc.name == "Init").count() {
                            return Err(format!("{key}: inconsistent static Init handler"));
                        }
                        face["static_root"] = generator
                            .ac_linked_root(&widget)
                            .map_err(|e| format!("{key}: {e}"))?;
                        if widget.setup.is_some() && declared == 0 {
                            if face["messages"].get("Init").is_some_and(|sig| sig != &json!([])) {
                                return Err(format!("{key}: native setup requires a zero-argument Init"));
                            }
                            face["messages"]["Init"] = json!([]);
                        }
                        for i in 0..widget.watchers.len() {
                            face["messages"][format!("AcWatch{i}")] = json!([]);
                        }
                        if native && widget.routes.is_some() {
                            let prelude = face["prelude"].as_str().ok_or("missing route prelude")?;
                            children.push_str(&prelude.replace("use auto_ui_runtime::ui::{Component, View};\n", ""));
                        }
                    } else {
                        face["store_root"] = generator
                            .ac_store_root(
                                &widget,
                                env::var("AC_STORE_INTEROP").as_deref() == Ok("1"),
                            )
                            .map_err(|e| format!("{key}: {e}"))?;
                    }
                }
                if native && !is_root {
                    let child = generator.generate_rust(&widget).map_err(|e| format!("{key}: {e}"))?;
                    let child = if partitions.is_some() {
                        generator.resolve_ac_reads(&child)
                    } else {
                        child
                    };
                    children.push_str(&child.replace("use auto_ui_runtime::ui::{Component, View};\n", ""));
                    children.push('\n');
                }
                if let Some(names) = owner_map {
                    face["stores"] = json!(names);
                    if is_root {
                        face["static_root"]["stores"] = json!(names);
                    }
                }
                face["source"] = Value::String(key.clone());
                if widgets.insert(widget.name.clone(), face).is_some() {
                    return Err(format!("{key}: duplicate widget {}", widget.name));
                }
            }
        }
        if native {
            generator.set_local_fn_aliases(private_names[index].clone());
            for stmt in ast.core_stmts() {
                use auto_ui_dialect::ir::Stmt;
                match stmt {
                    Stmt::TypeDecl(record) => {
                        helpers.push_str(&front::generate_type_struct(record));
                    }
                    Stmt::Fn(f) if auto_ui_compiler::aura::extract::extract_module_fn(f).is_some() => {
                        let mut f = f.clone();
                        if let Some(args) = front::native_parameter_spelling(&tokens, f.span) {
                            RustGenerator::infer_record_parameters(&mut f, &args);
                        }
                        helpers.push_str(&front::generate_module_fn_rust(&mut generator, &f));
                    }
                    _ => {}
                }
            }
        }
    }
    if widgets.is_empty() {
        return Err("no widgets in source graph".to_owned());
    }
    if let Some(name) = &store_root {
        if !widgets.contains_key(name) {
            return Err(format!("missing store root {name}"));
        }
    }
    let mut manifest = json!({"abi":"auto.ui.surface/1","inputs":inputs,"widgets":widgets,
        "stores":stores.iter().map(|s|s.name.to_string()).collect::<Vec<_>>()});
    if native {
        let root = &widgets[store_root.as_deref().unwrap()]["static_root"];
        let expected = if partitions.is_some() {
            root["stores"]["store"].as_str()
        } else {
            stores.first().map(|s| s.name.as_str())
        };
        if root["store"].as_str() != expected {
            return Err("root and projected Store disagree".into());
        }
        let (store, snapshot) = store_schema.unzip();
        let mut code = format!("{}\n{children}\n{helpers}", root["rust"].as_str().ok_or("missing linked root")?);
        let boundary = code.len();
        editor_ops::append_required_runtime(&mut code, &editor_imports);
        helpers.push_str(&code[boundary..]);
        manifest["native_front"] = json!({ "children": children, "helpers": helpers,
            "store": store, "snapshot": snapshot });
        if partitions.is_some() {
            manifest["native_front"]["stores"] = json!(schemas);
        }
    }
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&out)
        .map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut file, &manifest).map_err(|e| e.to_string())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

// Input positional shorthand is stored under the primary "name" prop by the
// dialect. A dotted model reference denotes a value, a literal name does not.
fn bind_inputs(node: &mut auto_ui_compiler::aura::AuraNode) {
    use auto_ui_compiler::aura::{AuraNode::*, AuraPropValue};
    use auto_ui_dialect::ir::Expr;
    let children = match node {
        Element {
            tag,
            props,
            children,
            ..
        } => {
            if (tag == "input" || tag == "textarea")
                && !props.contains_key("value")
                && matches!(
                    props.get("name"),
                    Some(AuraPropValue::Expr(Expr::Dot(..)))
                        | Some(AuraPropValue::Expr(Expr::Ident(_)))
                )
            {
                if let Some(value) = props.remove("name") {
                    props.insert("value".into(), value);
                }
            }
            children
        }
        ForLoop { body, .. } | MemoBlock { body, .. } => body,
        Component { children, .. } | Link { children, .. } => children,
        Conditional {
            then_body,
            else_body,
            ..
        } => {
            for c in else_body.iter_mut().flatten() {
                bind_inputs(c);
            }
            then_body
        }
        Text(_) | Outlet { .. } => return,
    };
    for c in children {
        bind_inputs(c);
    }
}
