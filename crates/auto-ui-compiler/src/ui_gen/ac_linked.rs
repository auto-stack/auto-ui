//! A static package owns the root and its Store. AutoUI receives a typed
//! snapshot after dispatch. No host implementation of a Store handler is used.
use super::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

impl RustGenerator {
    pub fn ac_linked_root(&mut self, widget: &AuraWidget) -> Result<Value, String> {
        self.prepare_surface(widget).map_err(|e| e.to_string())?;
        // A local model owns its AC state even without a shared Store.
        // Emit null in that case so clients do not manufacture a mirror.
        let store = self.canonical_store_name();
        if store.is_none() {
            // A missing declaration is not a local model. Keep the same
            // checked Store call contract for every kind of AC event.
            let mut calls = Vec::new();
            let payloads = widget.handlers.values()
                .chain(widget.lifecycle.iter().map(|event| &event.payload))
                .chain(widget.watchers.iter().map(|watch| &watch.payload));
            for payload in payloads {
                if let LogicPayload::AstStmts(stmts) = payload {
                    Self::collect_store_call_owners(stmts, &mut calls);
                }
            }
            if let Some(setup) = &widget.setup {
                Self::collect_store_call_owners(&setup.body.stmts, &mut calls);
            }
            if let Some(call) = calls.first() {
                return Err(format!("{} needs a Store for {call}", widget.name));
            }
        }
        if self.router_page && !self.router_root {
            return Err("static root navigation requires a routes block".into());
        }
        self.check_route_props()?;
        // The static root performs Init and all its in-process API calls
        // before the first projection. Only A2R needs a Rust boot task and
        // __InitLoaded message. Keep the required AC Init entry intact.
        self.init_api_info = None;
        let msg = self.current_msg_name();
        let name = &widget.name;
        let mut code = self.generate_msg_enum(widget).map_err(|e| e.to_string())?;
        let structure = self.generate_struct(widget);
        // Root::new opens AC state even if the component has no Init event.
        // Project that state before persistent children read their props.
        // An explicit Init instead owns the first sync through its event arm.
        let ctor = self.constructor_with_initial_projection(widget, true);
        let prefix = format!("pub struct {name} {{");
        if structure.matches(&prefix).count() != 1 || ctor.matches("Self {").count() < 2 {
            return Err("unknown native component layout".into());
        }
        code.push_str(&structure.replacen(&prefix, &format!("{prefix}\n    __ac: AcInstance,"), 1));
        let init = ctor
            .find("\n        Self {")
            .ok_or("missing instance initializer")?;
        code.push_str(&ctor[..init]);
        code.push_str(&ctor[init..].replacen(
            "Self {",
            "Self {\n            __ac: AcInstance::new(),",
            1,
        ));
        self.scan_input_fields(&widget.view_tree);
        let mut arms = BTreeMap::new();
        // A message declaration can reserve a name without defining an
        // event. Preserve its enum variant and the ordinary ignored-message
        // semantics. Never manufacture an AC call or count it as coverage.
        let mut bodies = std::collections::BTreeSet::new();
        for (pattern, _) in &widget.handlers {
            bodies.insert(self.extract_variant_name(pattern));
        }
        for lifecycle in &widget.lifecycle {
            bodies.insert(lifecycle.name.clone());
        }
        let mut declarations = Vec::new();
        for variant in &self.message_variants {
            let v = &variant.name;
            if matches!(v.as_str(), "__MenubarToggle" | "__MenubarClose") {
                continue;
            }
            if !bodies.contains(v) {
                declarations.push(v.clone());
                continue;
            }
            let mut args: Vec<_> = (0..variant.payload.len())
                .map(|i| format!("arg{i}"))
                .collect();
            let pattern = if args.is_empty() {
                String::new()
            } else {
                format!("({})", args.join(","))
            };
            if args.len() == 1 && self.auto_type_to_rust(&variant.payload[0]) == "String" {
                if let Some(keys) = self.code_editor_sources.get(v) {
                    // Native editor change notifications carry an empty
                    // marker. Resolve it against the same key as the view,
                    // without replacing explicit programmatic payloads.
                    let key = keys.first().ok_or_else(|| format!("missing editor key for {v}"))?;
                    if keys.iter().any(|other| other != key) {
                        return Err(format!("ambiguous editor keys for {v}"));
                    }
                    args[0] = format!(
                        "if arg0.is_empty() {{ auto_ui_runtime::ui::code_editor::code_editor_text({key}).unwrap_or_default() }} else {{ arg0 }}"
                    );
                } else if self.input_variants.contains(v) {
                    args[0] = "auto_ui_runtime::ui::iced::last_input_text()".to_owned();
                }
            }
            let values = args
                .iter()
                .map(|p| format!("serde_json::json!({p})"))
                .collect::<Vec<_>>()
                .join(",");
            let call = if v == "Init" {
                // Root::new already performed initial dispatch.
                "self.__ac_sync();".to_owned()
            } else {
                format!("self.__ac_dispatch({v:?}, &[{values}]);")
            };
            arms.insert(
                v.clone(),
                format!("            {msg}::{v}{pattern} => {{ {call} }}\n"),
            );
        }
        if self.has_init != arms.contains_key("Init") {
            return Err("inconsistent static Init lifecycle".into());
        }
        let on = self.generate_on_method(widget, &arms);
        for key in arms.keys() {
            if !on.contains(&arms[key]) {
                return Err(format!("missing static dispatch {key}"));
            }
        }
        code.push_str(&self.component_with_update(widget, &on));
        if arms.keys().any(|key| key != "Init") {
            // Keep one borrow, error path and sync per root type. Do not hold
            // the event borrow while draining follow-up actions in __ac_sync.
            code.push_str(&format!(r#"impl {name} {{
    #[inline(never)]
    fn __ac_dispatch(&mut self, event: &str, args: &[serde_json::Value]) {{
        self.__ac.0.borrow_mut().on(event, args)
            .unwrap_or_else(|error| panic!("AC event {{event}}: {{error}}"));
        self.__ac_sync();
    }}
}}
"#));
        }
        if self.router_root {
            code.push_str(&format!("impl {name} {{\n"));
            code.push_str(
                r#"    fn __ac_navigation(&mut self, queue: Vec<String>) {
        // AC writes a flat stream: 'push', destination, or 'back'.
        // Process in order, including navigation requested by Init.
        let mut words = queue.into_iter();
        while let Some(op) = words.next() {
            match op.as_str() {
                "push" => self.__apply_route(&words.next().expect("missing AC route destination")),
                "back" => if let Some(path) = self.__route_history.pop() {
                    self.__route.clear();
                    self.__apply_route(&path);
                },
                other => panic!("invalid AC navigation request {other}"),
            }
        }
    }
}
"#,
            );
        }
        if !widget.computed.is_empty() {
            code.push_str(&self.generate_computed_impl(widget));
        }
        code.push_str(&self.native_watches(widget, true).map_err(|e| e.to_string())?);
        code.push_str(&self.row_methods(widget).map_err(|e| e.to_string())?);
        let mut events = arms.into_keys().collect::<Vec<_>>();
        if widget.setup.is_some() && !self.has_init {
            // The package creates one checked Init entry for a standalone
            // setup. It is not a new UI message and is never replayed here.
            declarations.retain(|v| v != "Init");
            events.push("Init".into());
        }
        events.extend((0..widget.watchers.len()).map(|i| format!("AcWatch{i}")));
        Ok(json!({"store":store,"events":events,"declarations":declarations,"rust":self.resolve_ac_paths(&code, true)?}))
    }
}
