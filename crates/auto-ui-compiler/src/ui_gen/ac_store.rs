//! AC lowering for a root that delegates to a typed, in-process native Store.
//! The body is a sequence of host operations compiled by ac-store-bridge.
//! Components, projections and the service are still Rust-native in this mode.
use super::*;
use auto_ui_dialect::ir::{Expr, Stmt};
use serde_json::{json, Value};

impl RustGenerator {
    /// Resolve child signatures before the root, independently of source order.
    pub fn register_ac_child(&self, decl: &auto_ui_dialect::ast::WidgetDecl) {
        Self::register_native_emits(decl);
        let name = decl.name.to_string();
        if let Some(routes) = &decl.routes {
            for route in &routes.routes {
                let page = &route.module;
                STATIC_ROUTE_PAGES.with(|s| s.borrow_mut().insert(page.clone()));
                // Registration order must not matter, even for pages
                // whose only message is a link's synthetic __Navigate.
                CHILD_MSG_TYPES.with(|m| {
                    m.borrow_mut().insert(page.clone(), format!("{page}Msg"));
                });
            }
        }
        if decl.on.iter().flat_map(|on| &on.handlers).any(|h| h.pattern == ".Init") {
            WIDGET_HAS_INIT.with(|s| s.borrow_mut().insert(name.clone()));
        }
        WIDGET_PROP_DEFAULTS.with(|m| {
            m.borrow_mut().insert(
                name.clone(),
                decl.props
                    .iter()
                    .filter_map(|p| p.default.as_ref().map(|v| (p.name.to_string(), v.clone())))
                    .collect(),
            );
        });
        WIDGET_PROP_ORDERS.with(|m| {
            m.borrow_mut().insert(
                name.clone(),
                decl.props.iter().map(|p| p.name.to_string()).collect(),
            );
        });
        CHILD_PROP_RUST_TYPES.with(|m| {
            m.borrow_mut().insert(
                name.clone(),
                decl.props
                    .iter()
                    .map(|p| (p.name.to_string(), rust_type_of(&p.ty)))
                    .collect(),
            );
        });
        CHILD_PROP_TYPES.with(|m| {
            let fields = decl.props.iter().filter_map(|prop| {
                let kind = match rust_type_of(&prop.ty).as_str() {
                    "i32" | "u32" | "i64" | "u64" => "int",
                    "bool" => "bool",
                    "String" => "str",
                    _ => return None,
                };
                Some((prop.name.to_string(), kind.to_owned()))
            }).collect();
            m.borrow_mut().insert(name.clone(), fields);
        });
        CHILD_MSG_TYPES.with(|m| {
            let msg = if decl.messages.is_empty() && decl.on.is_none()
                && !STATIC_ROUTE_PAGES.with(|s| s.borrow().contains(&name))
            {
                "()".into()
            } else {
                format!("{name}Msg")
            };
            m.borrow_mut().insert(name, msg);
        });
    }

    /// Build a root from the original AURA declaration. Only pure store calls
    /// and explicit field readbacks are legal in this ABI. Fail closed otherwise.
    pub fn ac_store_root(
        &mut self,
        widget: &AuraWidget,
        allow_native: bool,
    ) -> Result<Value, String> {
        self.prepare_surface(widget).map_err(|e| e.to_string())?;
        let store = self.canonical_store_name().ok_or("missing native store")?;
        if self.router_root
            || self.router_page
            || widget.setup.is_some()
            || self.init_api_info.is_some()
            || !widget.watchers.is_empty()
        {
            return Err("unsupported store-root lifecycle".into());
        }
        let mut code = self.generate_msg_enum(widget).map_err(|e| e.to_string())?;
        code.push_str(&self.generate_struct(widget));
        code.push_str(&self.generate_constructor(widget));
        self.scan_input_fields(&widget.view_tree);
        let root = &widget.name;
        let msg = self.current_msg_name();
        let mut imports = vec![];
        let mut handlers = vec![];
        let mut labels = vec![];
        let mut foreign = String::new();
        let mut native = std::collections::BTreeMap::new();
        let mut arms = std::collections::BTreeMap::new();
        let mut bodies = std::collections::BTreeMap::new();
        for (pattern, payload) in &widget.handlers {
            let name = self.extract_variant_name(pattern);
            if bodies.insert(name, (pattern.as_str(), payload)).is_some() {
                return Err(format!("duplicate {pattern}"));
            }
        }
        for lc in &widget.lifecycle {
            if bodies
                .insert(lc.name.clone(), (lc.name.as_str(), &lc.payload))
                .is_some()
            {
                return Err(format!("duplicate lifecycle {}", lc.name));
            }
        }
        for v in &self.message_variants {
            let name = &v.name;
            if matches!(name.as_str(), "__MenubarToggle" | "__MenubarClose") {
                continue;
            }
            let Some((pattern, body)) = bodies.remove(name) else {
                if allow_native {
                    // A declaration without an arm follows the language's
                    // ignored-message rule. Never count it as an AC handler.
                    native.insert(name.clone(), "declaration only".to_owned());
                    continue;
                }
                return Err(format!("missing handler {name}"));
            };
            let LogicPayload::AstStmts(stmts) = body else {
                return Err(format!("expected AST for {name}"));
            };
            let params = if v.payload.is_empty() {
                vec![]
            } else {
                self.extract_payload_names(pattern, v)
            };
            if params.len() != v.payload.len() {
                return Err(format!("invalid arguments {pattern}"));
            }
            let fields = if params.is_empty() {
                String::new()
            } else {
                format!("({})", params.join(", "))
            };
            let binding = format!("{msg}::{name}{fields}");
            // Lower an entire handler atomically. Only explicit interop builds
            // may retain a handler in the native host. Record the reason.
            let first_import = imports.len();
            let lower = (|| -> Result<Vec<usize>, String> {
                let mut actions = vec![];
                for stmt in stmts {
                    let operation = match stmt {
                        Stmt::EmptyLine(_) | Stmt::Comment(_) => continue,
                        Stmt::Expr(Expr::Call(c)) => {
                            let Expr::Dot(owner, method) = c.name.as_ref() else {
                                return Err(format!("{name}: expected store method"));
                            };
                            if !matches!(owner.as_ref(),Expr::Ident(s) if s.as_str()=="store") {
                                return Err(format!("{name}: unsupported service"));
                            }
                            let mut args = vec![];
                            for a in &c.args.args {
                                let expr = a.get_expr();
                                match &expr {
                                    Expr::Str(s) => {
                                        args.push(format!("{:?}.to_owned()", s.as_str()));
                                        continue;
                                    }
                                    Expr::Int(i) => {
                                        args.push(i.to_string());
                                        continue;
                                    }
                                    Expr::Bool(b) => {
                                        args.push(b.to_string());
                                        continue;
                                    }
                                    _ => {}
                                }
                                let Expr::Ident(id) = expr else {
                                    return Err(format!("{name}: expected message parameter"));
                                };
                                let p = params
                                    .iter()
                                    .find(|p| p.as_str() == id.as_str())
                                    .ok_or_else(|| format!("{name}: unknown parameter {id}"))?;
                                if self.input_variants.contains(name) {
                                    if params.len() != 1
                                        || self.auto_type_to_rust(&v.payload[0]) != "String"
                                    {
                                        return Err(format!("{name}: invalid input"));
                                    }
                                    args.push(
                                        "auto_ui_runtime::ui::iced::last_input_text()".to_owned(),
                                    );
                                } else {
                                    args.push(format!("{p}.clone()"));
                                }
                            }
                            let arg = if args.is_empty() {
                                String::new()
                            } else {
                                format!("({})", args.join(", "))
                            };
                            format!("root.store.on({store}Msg::{method}{arg});")
                        }
                        Stmt::Expr(Expr::Bina(l, auto_val::Op::Asn, r)) => {
                            let (Expr::Dot(lhs, field), Expr::Dot(rhs, source)) =
                                (l.as_ref(), r.as_ref())
                            else {
                                return Err(format!("{name}: expected field copy"));
                            };
                            if !matches!(lhs.as_ref(),Expr::Ident(s) if s.as_str()=="self")
                                || !matches!(rhs.as_ref(),Expr::Dot(obj,k) if matches!(obj.as_ref(),Expr::Ident(s) if s.as_str()=="self") && k.as_str()=="store")
                                || !self.state_types.contains_key(field.as_str())
                            {
                                return Err(format!("{name}: invalid store readback"));
                            }
                            format!("root.{field}=root.store.{source}.clone();")
                        }
                        _ => return Err(format!("{name}: unsupported store operation {stmt:?}")),
                    };
                    let op = imports.len();
                    actions.push(op);
                    imports.push(format!(
                        r#"
#[no_mangle]
unsafe extern "system" fn ac_store_op_{op}(ptr: *mut std::ffi::c_void) -> i32 {{
    // The linked event owns this frame exclusively for this synchronous call.
    let frame = unsafe {{ &mut *ptr.cast::<AcFrame<'_>>() }};
    let root = &mut *frame.root;
    let {binding} = &frame.msg else {{return -1;}};
    {operation}
    0
}}
"#
                    ));
                }
                if actions.is_empty() {
                    return Err(format!("empty event {name}"));
                }
                Ok(actions)
            })();
            let actions = match lower {
                Ok(actions) => actions,
                Err(reason) if allow_native => {
                    imports.truncate(first_import);
                    native.insert(name.clone(), reason);
                    continue;
                }
                Err(reason) => return Err(reason),
            };
            let index = handlers.len();
            foreign.push_str(&format!(
                "    fn ac_store_event_{index}(frame:*mut std::ffi::c_void)->i32;\n"
            ));
            let test = if fields.is_empty() { "" } else { "(..)" };
            arms.insert(
                name.clone(),
                format!(
                    r#"            m @ {msg}::{name}{test} => {{
                let mut f = AcFrame {{root:self,msg:m}};
                // Matching generated symbol only calls the operations in this handler.
                let status = unsafe {{ ac_store_event_{index}(std::ptr::from_mut(&mut f).cast()) }};
                assert_eq!(status,0,"AC store event {name}");
            }}
"#
                ),
            );
            handlers.push(actions);
            labels.push(name.clone());
        }
        if !bodies.is_empty() {
            return Err(format!("undeclared messages {:?}", bodies.keys()));
        }
        if handlers.is_empty() {
            return Err("no AC events".into());
        }
        let on = self.generate_on_method(widget, &arms);
        code.push_str(&self.component_with_update(widget, &on));
        if !widget.computed.is_empty() {
            code.push_str(&self.generate_computed_impl(widget));
        }
        code.push_str(&format!("\nstruct AcFrame<'a>{{root:&'a mut {root},msg:{msg}}}\nextern \"system\" {{\n{foreign}}}\n"));
        code.push_str(&imports.join("\n"));
        let code = self.resolve_ac_reads(&code);
        Ok(
            json!({"program":{"abi":"ac.store/1","handlers":handlers,"imports":imports.len()},
                  "events":labels, "native_handlers":native,"rust":code}),
        )
    }
}
