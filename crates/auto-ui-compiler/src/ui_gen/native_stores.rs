//! Resolve the linked front against the checked package's Store scope.
//! Widgets may import the same Store under different local field names.
use super::*;
use auto_ui_dialect::{UiCode, UiStmt};
use std::collections::{BTreeMap, BTreeSet};

type Aliases = BTreeMap<String, String>;

pub struct NativeStores {
    bindings: BTreeMap<String, Aliases>,
}

fn add(aliases: &mut Aliases, alias: String, owner: String) -> Result<(), String> {
    if aliases.values().any(|s| *s == owner) {
        return Err(format!("Store {owner} imported more than once"));
    }
    if let Some(previous) = aliases.insert(alias.clone(), owner.clone()) {
        return Err(format!(
            "conflicting Store alias {alias} for {previous} and {owner}"
        ));
    }
    Ok(())
}

fn inherit(aliases: &mut Aliases, owner: &str) -> Result<(), String> {
    if !aliases.values().any(|s| s == owner) {
        add(aliases, store_alias_of(owner), owner.to_string())?;
    }
    Ok(())
}

impl NativeStores {
    pub fn resolve<'a>(
        modules: impl Iterator<Item = &'a UiCode>,
        stores: &[auto_ui_dialect::ast::StoreDecl],
        root: &str,
    ) -> Result<Self, String> {
        let mut types = BTreeSet::new();
        let mut fields = BTreeMap::new();
        for store in stores {
            let owner = store.name.to_string();
            if !types.insert(owner.clone()) {
                return Err(format!("duplicate Store {owner}"));
            }
            // PLAN-111 uses flat st_<field> cells but owner-qualified messages.
            for field in store.model.iter().flat_map(|m| &m.fields) {
                if let Some(other) = fields.insert(field.name.to_string(), owner.clone()) {
                    return Err(format!(
                        "conflicting st_{} in {other} and {owner}",
                        field.name
                    ));
                }
            }
        }
        let mut bindings = BTreeMap::new();
        let mut dependencies = BTreeMap::new();
        let mut children = BTreeMap::new();
        for unit in modules {
            let mut aliases = Aliases::new();
            for stmt in unit.core_stmts() {
                let auto_ui_dialect::ir::Stmt::Use(u) = stmt else {
                    continue;
                };
                for name in &u.items {
                    if types.contains(name.as_str()) {
                        let alias = if aliases.is_empty() {
                            "store".to_owned()
                        } else {
                            u.paths
                                .last()
                                .map(|n| n.to_string())
                                .unwrap_or_else(|| store_alias_of(name.as_str()))
                        };
                        add(&mut aliases, alias, name.to_string())?;
                    }
                }
            }
            let imports = aliases.clone();
            for stmt in unit.domain_stmts() {
                if let UiStmt::StoreDecl(store) = stmt {
                    let name = store.name.to_string();
                    dependencies.insert(name.clone(), imports.clone());
                    let alias = if aliases.is_empty() {
                        "store".to_owned()
                    } else {
                        store_alias_of(&name)
                    };
                    add(&mut aliases, alias, name)?;
                }
            }
            for stmt in unit.domain_stmts() {
                if let UiStmt::WidgetDecl(decl) = stmt {
                    let widget =
                        crate::aura::extract_widget_from_decl(&decl).map_err(|e| e.to_string())?;
                    let mut tags = BTreeMap::new();
                    let mut components = BTreeMap::new();
                    ac_surface::inventory(&widget.view_tree, &mut tags, &mut components);
                    let mut names: BTreeSet<_> =
                        tags.into_keys().chain(components.into_keys()).collect();
                    if let Some(routes) = &widget.routes {
                        names.extend(routes.routes.iter().map(route_child_name));
                    }
                    children.insert(widget.name.clone(), names);
                    bindings.insert(widget.name, aliases.clone());
                }
            }
        }
        // The root must already own the complete Store closure before
        // inheriting any projection from its child widgets.
        for aliases in bindings.values_mut() {
            let mut pending: Vec<_> = aliases.values().cloned().collect();
            while let Some(owner) = pending.pop() {
                for parent in dependencies
                    .get(&owner)
                    .into_iter()
                    .flat_map(|map| map.values())
                {
                    let count = aliases.len();
                    inherit(aliases, parent)?;
                    if aliases.len() > count {
                        pending.push(parent.clone());
                    }
                }
            }
        }
        if bindings
            .get(root)
            .map(|m| m.values().cloned().collect::<BTreeSet<_>>())
            != Some(types)
        {
            return Err(
                "linked root must bind all projected Stores directly or by Store import".into(),
            );
        }
        // Resolve ancestors before emitting any constructors. A wrapper with
        // no authored imports may still have to forward its child's live Store.
        loop {
            let before = bindings.clone();
            for (widget, aliases) in &mut bindings {
                for child in &children[widget] {
                    if let Some(required) = before.get(child) {
                        for name in required.values() {
                            inherit(aliases, name)?;
                        }
                    }
                }
            }
            if before == bindings {
                break;
            }
        }
        for (widget, aliases) in &bindings {
            if widget != root
                && !aliases.is_empty()
                && WIDGET_HAS_INIT.with(|m| m.borrow().contains(widget))
            {
                ac_dialog::require_bound_init(widget);
            }
            WIDGET_STORES.with(|m| {
                m.borrow_mut().insert(
                    widget.clone(),
                    aliases
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                )
            });
            if let Some(canonical) = aliases.get("store") {
                WIDGET_CANONICAL_STORE
                    .with(|m| m.borrow_mut().insert(widget.clone(), canonical.clone()));
            }
        }
        Ok(Self { bindings })
    }

    pub fn bind<'a>(
        &'a self,
        generator: &mut RustGenerator,
        widget: &AuraWidget,
    ) -> Result<&'a Aliases, String> {
        let aliases = self
            .bindings
            .get(&widget.name)
            .ok_or("missing static widget owner")?;
        RustGenerator::clear_store_names();
        generator.partitioned = true;
        for (alias, name) in aliases {
            generator.register_store(alias, name);
        }
        let mut calls = Vec::new();
        for payload in widget
            .handlers
            .values()
            .chain(widget.lifecycle.iter().map(|h| &h.payload))
            .chain(widget.watchers.iter().map(|w| &w.payload))
        {
            if let LogicPayload::AstStmts(stmts) = payload {
                RustGenerator::collect_store_call_owners(stmts, &mut calls);
            }
        }
        if let Some(setup) = &widget.setup {
            RustGenerator::collect_store_call_owners(&setup.body.stmts, &mut calls);
        }
        for call in calls {
            let Some((owner, msg)) = call.split_once('.') else {
                continue;
            };
            if !msg.starts_with(char::is_uppercase) {
                continue;
            }
            let count = aliases
                .values()
                .filter(|name| {
                    (owner == "store" || owner == *name) && generator.store_declares(name, msg)
                })
                .count();
            if count != 1 {
                return Err(format!(
                    "{}: unresolved or ambiguous Store call {call}",
                    widget.name
                ));
            }
        }
        Ok(aliases)
    }
}
