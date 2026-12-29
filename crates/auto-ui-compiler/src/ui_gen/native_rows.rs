//! Give a loop child with native lifecycle its own instance, owned by
//! the parent. Capture the exact loop variables and predicate lowering used
//! by view(), but run mounts and prop changes only at update boundaries.
use super::*;
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Rows {
    pub enabled: bool,
    pub scopes: Vec<String>,
    pub indices: Vec<String>,
    sync: RefCell<BTreeMap<String, String>>,
}

impl RustGenerator {
    pub(super) fn owns_rows(child: &str, site: Option<&ChildCallSite>) -> bool {
        site.is_some_and(|s| s.in_loop) && ac_dialog::has_lifecycle(child)
    }

    // The view iterator yields &T. Inside a guard scalar collection items
    // compare by value; keep record and dynamic JSON references untouched.
    pub(super) fn row_guard(&self, condition: String) -> String {
        if !self.rows.enabled || self.rows.indices.is_empty() {
            return condition;
        }
        let mut bindings = String::new();
        for name in &self.loop_vars {
            let Some(collection) = self.loop_var_collections.get(name) else { continue };
            let ty = self.state_types.get(collection).or_else(|| self.prop_types.get(collection));
            if matches!(ty.map(String::as_str), Some(
                "Vec<i32>" | "Vec<i64>" | "Vec<u32>" | "Vec<u64>" |
                "Vec<f32>" | "Vec<f64>" | "Vec<bool>"
            )) && self.ref_loop_vars.contains(name) {
                bindings.push_str(&format!("let {name} = *{name}; "));
            }
        }
        if bindings.is_empty() { condition } else { format!("{{ {bindings}{condition} }}") }
    }

    pub(super) fn row_view(
        &self,
        site: &ChildCallSite,
        props: &std::collections::HashMap<String, crate::aura::AuraPropValue>,
        args: &[String],
    ) -> String {
        let tag = &site.component;
        let msg = &site.message;
        let field = Self::child_instance_field(tag, Some(site));
        let mut identity: Vec<_> = self.rows.indices.iter().map(|i| format!("{i}.to_string()")).collect();
        if !self.component_keeps_key_prop(tag) {
            if let (Some(last), Some(crate::aura::AuraPropValue::Expr(key))) =
                (identity.last_mut(), props.get("key"))
            {
                *last = self.format_child_key_expr(key);
            }
        }
        let key = format!("vec![{}]", identity.join(", "));
        let params = (0..args.len()).map(|i| format!("__p{i}")).collect::<Vec<_>>().join(", ");
        let binding = if params.is_empty() { "()".to_string() } else { format!("({params},)") };
        // Materialize the values before borrowing a row or writing a Store.
        // In particular a Store-backed iterable must not alias the update.
        let values = args.iter().map(|arg| format!("({arg}).clone(),")).collect::<String>();
        let mut incoming = String::new();
        let mut outgoing = String::new();
        for (owned, parent) in self.child_store_sync_pairs(tag) {
            incoming.push_str(&format!("__child.{owned} = self.{parent}.clone();\n"));
            outgoing.push_str(&format!("self.{parent} = __child.{owned}.clone();\n"));
        }
        let scope = self.rows.scopes.join("\n");
        let close = "}\n".repeat(self.rows.scopes.len());
        let sync = format!(r#"
        {{
            let mut __rows = Vec::new();
            {scope}
                __rows.push(({key}, ({values})));
            {close}
            let mut __previous = std::mem::take(&mut self.__rows_{field});
            for (__key, {binding}) in __rows {{
                let (__stamp, __child) = if let Some((__stamp, mut __child)) = __previous.remove(&__key) {{
                    {incoming}
                    __child.__refresh_props({params});
                    {outgoing}
                    (__stamp, __child)
                }} else {{
                    let mut __child = {tag}::__new_uninit({params});
                    {incoming}
                    __child.__init_after_sync();
                    {outgoing}
                    // Only the generation counter is shared. No process-global
                    // child state can leak between two open roots.
                    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
                    (NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed), __child)
                }};
                assert!(self.__rows_{field}.insert(__key, (__stamp, __child)).is_none(),
                        "duplicate key at {msg}");
            }}
        }}
"#);
        self.rows.sync.borrow_mut().insert(field.clone(), sync);
        let parent = self.current_msg_name();
        format!(
            "{{ let __key = {key}; let (__stamp, __child) = self.__rows_{field}.get(&__key).expect(\"unmounted row at {msg}\"); let __stamp = *__stamp; __child.view().map_msg(move |m| {parent}::{msg}(__key.clone(), __stamp, m)) }}"
        )
    }

    pub(super) fn row_methods(&self, widget: &AuraWidget) -> GenResult<String> {
        if !self.rows.enabled {
            return Ok(String::new());
        }
        let mut result = format!("impl {} {{\n    fn __sync_loop_children(&mut self) {{\n", widget.name);
        let bodies = self.rows.sync.borrow();
        for (child, site) in self.child_instances() {
            if Self::owns_rows(child, site) {
                let field = Self::child_instance_field(child, site);
                let body = bodies.get(&field).ok_or_else(|| {
                    GenError::UnsupportedStmt(format!("no native loop scope for {field}"))
                })?;
                result.push_str(body);
            }
        }
        result.push_str("    }\n}\n");
        Ok(result)
    }

    pub(super) fn forward_row(&self, child: &str, field: &str, code: &mut String) {
        // Superseded mounts and messages from a different root are inert.
        code.push_str(&format!(
            "                let Some((__stamp, __child)) = self.__rows_{field}.get_mut(&__key) else {{ return }};\n                if *__stamp != __msg_gen {{ return; }}\n"
        ));
        let pairs = self.child_store_sync_pairs(child);
        for (owned, parent) in &pairs {
            code.push_str(&format!("                __child.{owned} = self.{parent}.clone();\n"));
        }
        code.push_str("                __child.on(inner);\n");
        for (owned, parent) in &pairs {
            code.push_str(&format!("                self.{parent} = __child.{owned}.clone();\n"));
        }
    }
}
