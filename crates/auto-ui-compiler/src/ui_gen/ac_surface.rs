//! Desktop view-only entry point. AC owns the state, initializers, getters and
//! handlers. The same AutoUI IR and widget renderer serve both native targets.
use super::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

impl RustGenerator {
    /// A view is an expression with a typed component contract. No app, constructor,
    /// update method, store body or computed function is emitted by this pass.
    pub fn ac_surface(&mut self, widget: &AuraWidget) -> GenResult<Value> {
        let prelude = self.prepare_surface(widget)?;
        self.scan_input_fields(&widget.view_tree);
        let mut controls = BTreeMap::<String, usize>::new();
        let mut required = BTreeMap::<String, usize>::new();
        inventory(&widget.view_tree, &mut controls, &mut required);
        // PascalCase source tags may be ordinary Element nodes after parsing.
        // The native scanner also resolves them as child instances.
        for (name, _) in self.child_instances() {
            required.entry(name.to_owned()).or_insert(1);
        }
        let mut named = BTreeMap::new();
        let main = self.generate_view_tree(&widget.view_tree);
        let expression = self.resolve_ac_reads(&main);
        for (name, tree) in &widget.named_views {
            inventory(tree, &mut controls, &mut required);
            let mut face = widget.clone();
            face.view_tree = tree.clone();
            self.prepare_surface(&face)?;
            self.scan_input_fields(tree);
            let view = self.generate_view_tree(tree);
            if named.insert(name, self.resolve_ac_reads(&view)).is_some() {
                return Err(GenError::UnsupportedStmt(format!("duplicate view {name}")));
            }
        }
        if !named.is_empty() {
            self.prepare_surface(widget)?;
        }
        let mut messages = BTreeMap::new();
        for v in &self.message_variants {
            let args: Vec<_> = v
                .payload
                .iter()
                .map(|t| self.auto_type_to_rust(t))
                .collect();
            if messages.insert(&v.name, args).is_some() {
                return Err(GenError::UnsupportedStmt(format!(
                    "duplicate message {}",
                    v.name
                )));
            }
        }
        let fields: BTreeMap<_, _> = self.state_types.iter().collect();
        let props: BTreeMap<_, _> = self.prop_types.iter().collect();
        let computed: Vec<_> = widget.computed.iter().map(|v| &v.name).collect();
        let keys: BTreeMap<_, _> = widget.key_bindings.iter().collect();
        let design: BTreeMap<_, _> = widget
            .design
            .iter()
            .map(|(k, v)| (k, v.to_string()))
            .collect();
        Ok(json!({
            "name": widget.name, "view": expression, "named_views": named,
            "prelude": prelude, "fields": fields, "props": props,
            "messages": messages, "computed": computed, "keys": keys, "design": design,
            "controls": controls, "components": required, "router": self.router_root || self.router_page,
            "tick_ms": widget.tick_interval, "timers": widget.timers.len(),
            "watch": widget.watchers.len(), "actions": widget.actions.is_some(),
            "lifecycle": widget.lifecycle.iter().map(|v| &v.name).collect::<Vec<_>>(),
        }))
    }
}

// Exhaustive so that additions to AuraNode must also be considered by AC.
pub(super) fn inventory(
    node: &AuraNode,
    counts: &mut BTreeMap<String, usize>,
    deps: &mut BTreeMap<String, usize>,
) {
    let mut record = |s: &str| *counts.entry(s.to_owned()).or_default() += 1;
    let children = match node {
        AuraNode::Element { tag, children, .. } => {
            record(tag);
            children
        }
        AuraNode::Text(_) => {
            record("#text");
            return;
        }
        AuraNode::ForLoop { body, .. } => {
            record("#for");
            body
        }
        AuraNode::Conditional {
            then_body,
            else_body,
            ..
        } => {
            record("#if");
            for child in else_body.iter().flatten() {
                inventory(child, counts, deps);
            }
            then_body
        }
        AuraNode::Component { name, children, .. } => {
            record("#component");
            *deps.entry(name.clone()).or_default() += 1;
            children
        }
        AuraNode::Outlet { .. } => {
            record("#outlet");
            return;
        }
        AuraNode::MemoBlock { body, .. } => {
            record("#memo");
            body
        }
        AuraNode::Link { children, .. } => {
            record("#link");
            children
        }
    };
    for child in children {
        inventory(child, counts, deps);
    }
}

impl RustGenerator {
    // Some renderer branches lower textual conditions instead of IR dots.
    // Restrict conversion to the actual owner's computed names. Do not touch
    // quoted strings, comments, names with a longer prefix, or explicit calls.
    pub fn resolve_ac_reads(&self, code: &str) -> String {
        self.resolve_ac_paths(code, false).expect("unchecked projection")
    }

    pub(super) fn resolve_ac_paths(&self, code: &str, check_owners: bool) -> Result<String, String> {
        let validate = check_owners && STORE_NAMES.with(|stores| stores.borrow().len() > 1);
        let partitioned = self.partitioned;
        let mut out = String::with_capacity(code.len());
        let mut rest = code;
        let mut ident = false;
        while !rest.is_empty() {
            if rest.starts_with("//") {
                let end = rest.find('\n').unwrap_or(rest.len());
                out.push_str(&rest[..end]);
                rest = &rest[end..];
                ident = false;
                continue;
            }
            if rest.starts_with('"') {
                let mut escaped = false;
                let mut end = 1;
                for c in rest[1..].chars() {
                    end += c.len_utf8();
                    if !escaped && c == '"' {
                        break;
                    }
                    escaped = !escaped && c == '\\';
                }
                out.push_str(&rest[..end]);
                rest = &rest[end..];
                ident = false;
                continue;
            }
            if !ident && rest.starts_with("self.") {
                let tail = &rest[5..];
                let len = tail
                    .find(|c: char| !c.is_alphanumeric() && c != '_')
                    .unwrap_or(tail.len());
                if partitioned {
                    // Text, interpolation and conditional nodes may carry
                    // a flattened path, bypassing the Expr::Dot owner lookup.
                    if let Some(path) = tail[len..].strip_prefix('.') {
                        let end = path.find(|c: char| !c.is_alphanumeric() && c != '_')
                            .unwrap_or(path.len());
                        let prefix = &tail[..len];
                        if end > 0 && !path[end..].trim_start().starts_with('(') {
                            let field = &path[..end];
                            let alias = if prefix == "store" {
                                Some(self.store_field_base(field))
                            } else {
                                STORE_NAMES.with(|sn| sn.borrow().iter()
                                    .find(|(_, ty)| ty.as_str() == prefix)
                                    .map(|(alias, _)| format!("self.{alias}")))
                            };
                            if let Some(alias) = alias {
                                if validate {
                                    let target = alias.trim_start_matches("self.");
                                    if self.store_field_rust_type_in(target, field).is_none() {
                                        return Err(format!("unknown Store field {prefix}.{field}"));
                                    }
                                }
                                out.push_str(&alias);
                                rest = &tail[len..];
                                ident = true;
                                continue;
                            }
                        }
                    }
                }
                if self.computed_names.contains(&tail[..len]) {
                    // Message arguments and simple view conditions are
                    // extracted as paths rather than Expr::Dot. Apply the
                    // same typed access as the AST emitter for known object
                    // literals. Never consume a method or an unknown field.
                    let name = &tail[..len];
                    let suffix = tail[len..].strip_prefix("()").unwrap_or(&tail[len..]);
                    if let (Some(shape), Some(path)) =
                        (self.computed_records.get(name), suffix.strip_prefix('.'))
                    {
                        let end = path.find(|c: char| !c.is_alphanumeric() && c != '_')
                            .unwrap_or(path.len());
                        let field = &path[..end];
                        if shape.contains_key(field) && !path[end..].trim_start().starts_with('(') {
                            out.push_str(&self.value_field_access_shaped(
                                &format!("self.{name}()"), field, Some(shape)
                            ));
                            rest = &path[end..];
                            ident = false;
                            continue;
                        }
                    }
                    out.push_str(&rest[..5 + len]);
                    rest = &tail[len..];
                    if !rest.trim_start().starts_with('(') {
                        out.push_str("()");
                    }
                    ident = false;
                    continue;
                }
            }
            let c = rest.chars().next().unwrap();
            ident = c.is_alphanumeric() || c == '_' || c == '.';
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
        Ok(out)
    }
}
