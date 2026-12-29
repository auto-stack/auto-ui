//! Per-instance desktop lifecycle. Compare projected values only after an
//! entire message has run. A watch writes the same state as a normal message:
//! the linked instance for the static root, or the native child itself.
use super::*;

impl RustGenerator {
    /// Attach the parent's live Store before running child setup and the
    /// first observation. A placeholder must never run either operation.
    pub(super) fn activate_child(&self, child: &str, field: &str, args: &str) -> String {
        if !ac_dialog::has_lifecycle(child) {
            return format!("self.{field} = {child}::new({args});");
        }
        let pairs = self.child_store_sync_pairs(child);
        let mut code = format!("self.{field} = {child}::__new_uninit({args});\n");
        for (owned, parent) in &pairs {
            code.push_str(&format!("        self.{field}.{owned} = self.{parent}.clone();\n"));
        }
        code.push_str(&format!("        self.{field}.__init_after_sync();\n"));
        for (owned, parent) in &pairs {
            code.push_str(&format!("        self.{parent} = self.{field}.{owned}.clone();\n"));
        }
        code
    }

    pub(super) fn refresh_watch_children(&self, code: &mut String) {
        for (child, site) in self.child_instances() {
            if !ac_dialog::has_watches(child) || !self.is_persistent_child(child, site) {
                continue;
            }
            let field = Self::child_instance_field(child, site);
            let args = site.map_or("", |site| site.constructor_args.as_str());
            let pairs = self.child_store_sync_pairs(child);
            let mut guard = format!("self.{field}.__watch_values.is_some()");
            if let Some(list) = first_indexed_collection(args) {
                guard.push_str(&format!(" && !{list}.is_empty()"));
            }
            if self.static_route_child(child) {
                guard.push_str(&format!(
                    " && matches!(__route_match(__ROUTES, &self.__route), Some((_, {child:?}, _)))"
                ));
            }
            let mounted;
            let args = if self.static_route_child(child) {
                mounted = Self::route_prop_names(child).iter()
                    .map(|name| format!("self.{field}.{name}.clone()"))
                    .collect::<Vec<_>>().join(", ");
                mounted.as_str()
            } else {
                args
            };
            code.push_str(&format!("        if {guard} {{\n"));
            for (owned, parent) in &pairs {
                code.push_str(&format!("            self.{field}.{owned} = self.{parent}.clone();\n"));
            }
            code.push_str(&format!("            self.{field}.__refresh_props({args});\n"));
            for (owned, parent) in &pairs {
                code.push_str(&format!("            self.{parent} = self.{field}.{owned}.clone();\n"));
            }
            code.push_str("        }\n");
        }
    }

    pub(super) fn native_watches(&self, widget: &AuraWidget, linked: bool) -> GenResult<String> {
        if widget.watchers.is_empty() {
            return Ok(String::new());
        }
        let mut actions = String::new();
        let mut snapshots = String::new();
        let mut checks = String::new();
        for (index, watch) in widget.watchers.iter().enumerate() {
            let event = format!("AcWatch{index}");
            if watch.sources.is_empty() || self.message_variants.iter().any(|m| m.name == event) {
                return Err(GenError::UnsupportedStmt(format!(
                    "watch #{index} needs a source and an unused {event} event"
                )));
            }
            if !matches!(&watch.payload, LogicPayload::AstStmts(_)) {
                return Err(GenError::UnsupportedStmt(format!("non-native watch #{index}")));
            }
            let mut reads = Vec::new();
            for key in &watch.sources {
                if self.state_types.contains_key(key) || self.prop_types.contains_key(key) {
                    reads.push(format!("&self.{key}"));
                } else if self.computed_names.contains(key) {
                    reads.push(format!("self.{key}()"));
                } else {
                    return Err(GenError::UnsupportedStmt(format!(
                        "unknown watch source {}.{key}", widget.name
                    )));
                }
            }
            // Native collections are projected by value. Keep an owned
            // snapshot so a deep edit cannot alias the previous state.
            snapshots.push_str(&format!(
                "                serde_json::json!([{}]),\n", reads.join(", ")
            ));
            let body = if linked {
                format!(
                    "self.__ac.0.borrow_mut().on({event:?}, &[]).expect(\"AC {event}\");\n        self.__ac_sync();"
                )
            } else {
                self.generate_handler_body(&watch.payload)
            };
            if body.contains("/* unhandled stmt */") {
                return Err(GenError::UnsupportedStmt(format!(
                    "unsupported watch #{index} statement in {}", widget.name
                )));
            }
            actions.push_str(&format!(
                "    fn __watch_body_{index}(&mut self) {{\n        {body}\n    }}\n"
            ));
            checks.push_str(&format!(
                "            if prev.as_ref().map_or({}, |old| old[{index}] != next[{index}]) {{\n                fired = true;\n                self.__watch_body_{index}();\n            }}\n",
                watch.immediate
            ));
        }
        let name = &widget.name;
        Ok(format!(r#"
impl {name} {{
{actions}    fn __run_native_watches(&mut self) {{
        if self.__watch_running {{ return; }}
        self.__watch_running = true;
        let mut prev = self.__watch_values.take();
        for _ in 0..64 {{
            let next = vec![
{snapshots}            ];
            let mut fired = false;
{checks}            prev = Some(next);
            if !fired {{
                self.__watch_values = prev;
                self.__watch_running = false;
                return;
            }}
        }}
        panic!("native watch cycle in {name}");
    }}
}}
"#))
    }
}
