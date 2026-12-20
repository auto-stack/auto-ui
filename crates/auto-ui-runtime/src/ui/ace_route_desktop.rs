use std::collections::BTreeMap;
use std::sync::Arc;

use ace_av::age_package::live_session::WidgetStoreOwner;
use ace_core::source::age_component::{ComponentEntryValue, ComponentNode, ComponentViewItem};
use ace_core::source::ast::{Expr, ExprKind};
use ace_core::source::packages::PackageModuleInput;

use super::ace_node_desktop::NodeDesktopBridge;
use super::ace_node_desktop::prepared_routes::PreparedEntries;
use super::ace_package_bridge::PackageQueuedAction;
use super::ace_route::{prepare_page, route_candidates, RouteAction, RouteModulePaths, RouteNavigation, RouteTable};
use super::ace_widget_packages::append_widget_packages;

pub(super) struct DesktopRoutes {
    pub(super) table: RouteTable,
    pub(super) prepared: Option<PreparedEntries>,
    units: Vec<PackageModuleInput>,
    pub(super) paths: RouteModulePaths,
    history: Vec<String>,
    current: Option<ActivePage>,
    transitions: Vec<serde_json::Value>,
    backends: BTreeMap<String, Arc<crate::native_proxy::FileBackendSession>>,
    store_owner: Option<Arc<WidgetStoreOwner>>,
    route_activations: BTreeMap<String, (usize, PackageQueuedAction)>,
    owned_sessions: Vec<i32>,
}

struct ActivePage {
    path: String,
    content: Result<Box<NodeDesktopBridge>, String>,
}

impl DesktopRoutes {
    pub fn new(table: RouteTable, units: Vec<PackageModuleInput>, paths: RouteModulePaths) -> Self {
        Self {
            table,
            prepared: None,
            units,
            paths,
            history: Vec::new(),
            current: None,
            transitions: Vec::new(),
            backends: BTreeMap::new(),
            store_owner: None,
            route_activations: BTreeMap::new(),
            owned_sessions: Vec::new(),
        }
    }

    fn record_page_sessions(&mut self, page: &NodeDesktopBridge) {
        for id in page.all_owned_sessions() {
            if !self.owned_sessions.contains(&id) {
                self.owned_sessions.push(id);
            }
        }
    }

    pub(super) fn all_owned_sessions(&self) -> Vec<i32> {
        let mut ids = self.owned_sessions.clone();
        if let Some(page) = self.page() {
            for id in page.all_owned_sessions() {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        ids
    }

    pub(super) fn owns_session(&self, id: i32) -> bool {
        self.owned_sessions.contains(&id)
            || self.page().is_some_and(|page| page.owns_session(id))
    }

    pub(super) fn begin_store_mount(&mut self) -> Arc<WidgetStoreOwner> {
        let owner = Arc::new(WidgetStoreOwner::default());
        self.store_owner = Some(owner.clone());
        owner
    }

    pub(super) fn set_backends(
        &mut self,
        backends: BTreeMap<String, Arc<crate::native_proxy::FileBackendSession>>,
    ) {
        self.backends = backends;
    }

    pub fn navigate(&mut self, action: RouteNavigation, instances: usize) -> Result<(), String> {
        let path = match action {
            RouteNavigation::Push(path) => {
                if let Some(current) = &self.current {
                    if current.path == path {
                        return Ok(());
                    }
                    self.history.push(current.path.clone());
                }
                path
            }
            RouteNavigation::Back => match self.history.pop() {
                Some(path) => path,
                None => return Ok(()),
            },
        };
        self.mount(path, instances)
    }

    fn mount(&mut self, path: String, instances: usize) -> Result<(), String> {
        if let Some(ActivePage { path, content: Ok(page) }) = &mut self.current {
            if let Some(activation) = page.take_route_activation() {
                self.route_activations.insert(path.clone(), activation);
            }
        }
        self.close_page()?;
        let content = self.load_page(&path, instances).map(Box::new);
        let restored_focus = self.route_activations.remove(&path).is_some_and(|(instance, action)| {
            content.as_ref().is_ok_and(|page| page.restore_route_activation(instance, &action))
        });
        if let Ok(page) = &content {
            self.record_page_sessions(page);
        }
        self.transitions.push(serde_json::json!({
            "path": path,
            "session": content.as_ref().ok().and_then(|page| page.session),
            "error": content.as_ref().err(),
            "restored_focus": restored_focus,
        }));
        if let Some(ActivePage { content: Ok(prev), .. }) = self.current.take() {
            self.record_page_sessions(&prev);
        }
        self.current = Some(ActivePage { path, content });
        Ok(())
    }

    fn load_page(&self, path: &str, instances: usize) -> Result<NodeDesktopBridge, String> {
        self.build_page(path, instances, true)
    }

    pub(super) fn build_page(&self, path: &str, instances: usize, mount: bool) -> Result<NodeDesktopBridge, String> {
        let (route, params) = self.table.resolve(path)?;
        let entry = route.page.as_ref().map_err(Clone::clone)?;
        let result = (|| {
            if let Some(prepared) = &self.prepared {
                let bridge = prepared.restore_page(path, entry, instances)?;
                return self.mount_page(bridge, entry, false);
            }
            let mut units = self.table.entry_units(&self.units, entry);
            let unit = units.first()
                .ok_or_else(|| format!("resolved module {entry:?} disappeared"))?;
            let started = std::time::Instant::now();
            let candidates = route_candidates(unit, &units)?;
            let root = candidates.first().ok_or("page widget is missing")?;
            let links = route_links(root)?;
            let prepared = prepare_page(&unit.source, &candidates, Some(&params))?;
            let changed = unit.source != prepared.source;
            units[0].source = prepared.source.clone();
            // Native preparation edits handlers only. Package imports and
            // view tags are unchanged, but a link carries a byte offset,
            // so only a changed page with links needs its offsets reprojected.
            let links = if changed && !links.is_empty() {
                let nodes = route_candidates(&units[0], &units)?;
                route_links(nodes.first().ok_or("prepared page widget is missing")?)?
            } else {
                links
            };
            let projected_ms = started.elapsed().as_millis();
            if let Some(source_path) = self.paths.get(entry) {
                append_widget_packages(source_path, &prepared.source, &candidates, &mut units)?;
            }
            if std::env::var_os("AUTO_AV_CACHE_DIAG").is_some() {
                eprintln!("[ace-route-prep] entry={entry} projected_ms={projected_ms} packages_ms={}",
                    started.elapsed().as_millis().saturating_sub(projected_ms));
            }
            let mut bridge = NodeDesktopBridge::load_package_leaf(units, entry, instances)?;
            bridge.set_route_controls(prepared.commands, links);
            if mount {
                self.mount_page(bridge, entry, prepared.has_init)
            } else {
                Ok(bridge)
            }
        })();
        result.map_err(|reason: String| {
            format!(
                "ace.route.page: path {path:?} module {:?} ({entry}): {reason}",
                route.module
            )
        })
    }

    fn mount_page(
        &self, mut bridge: NodeDesktopBridge, entry: &str, has_init: bool,
    ) -> Result<NodeDesktopBridge, String> {
        if let Some(source_path) = self.paths.get(entry) {
            bridge.set_source_assets(source_path);
        }
        bridge.set_routed_backends(self.backends.clone());
        bridge.set_routed_store_owner(self.store_owner.clone());
        bridge.open()?;
        if has_init && !bridge.uses_checked_package_view_projection() {
            if let Err(err) = bridge.initialize_route_page() {
                let _ = bridge.close_for_shutdown();
                return Err(err);
            }
        }
        Ok(bridge)
    }

    fn close_page(&mut self) -> Result<(), String> {
        if let Some(ActivePage {
            content: Ok(mut page),
            ..
        }) = self.current.take()
        {
            self.record_page_sessions(&page);
            page.close_for_shutdown()?;
            self.record_page_sessions(&page);
        }
        Ok(())
    }

    pub fn close(&mut self) -> Result<(), String> {
        self.history.clear();
        self.route_activations.clear();
        let result = self.close_page();
        if let Some(owner) = self.store_owner.take() {
            owner.close();
        }
        self.backends.clear();
        result
    }

    pub fn page_mut(&mut self) -> Option<&mut NodeDesktopBridge> {
        self.current.as_mut()?.content.as_deref_mut().ok()
    }

    pub(super) fn page(&self) -> Option<&NodeDesktopBridge> {
        self.current.as_ref()?.content.as_deref().ok()
    }

    pub fn outlet_after(&self) -> usize {
        self.table.outlet_after()
    }

    pub fn page_session(&self) -> Option<i32> {
        self.page()?.session
    }

    pub fn error(&self) -> Option<&str> {
        self.current
            .as_ref()?
            .content
            .as_ref()
            .err()
            .map(String::as_str)
    }

    pub fn evidence(&self) -> serde_json::Value {
        serde_json::json!({
            "current_path": self.current.as_ref().map(|page| &page.path),
            "history": self.history,
            "transitions": self.transitions,
            "page": self.current.as_ref().and_then(|page| page.content.as_ref().ok()).map(|page| page.evidence()),
            "error": self.error(),
        })
    }
}

pub(super) struct RouteLink {
    pub span_start: usize,
    pub label: String,
    pub destination: String,
}

pub(super) fn route_links(node: &ComponentNode) -> Result<Vec<RouteLink>, String> {
    let mut links = Vec::new();
    let mut items: Vec<&ComponentViewItem> = node.view.tree.iter().rev().collect();
    while let Some(item) = items.pop() {
        match item {
            ComponentViewItem::Element(element) => {
                if matches!(element.tag.as_str(), "link" | "sidebar_menu_button" | "sidebar_menu_sub_button" | "nav-item") {
                    let property = |name: &str| element.items.iter().find_map(|item| match item {
                        ComponentViewItem::Entry(entry) if entry.key == name => Some(&entry.value),
                        _ => None,
                    });
                    let local_href = || match property("href") {
                        Some(value @ ComponentEntryValue::Expr(Expr {
                            kind: ExprKind::StrLit(path), ..
                        })) if path.starts_with('/') && !path.starts_with("//") => Some(value),
                        _ => None,
                    };
                    if let Some(to) = property("to").or_else(local_href) {
                        let ComponentEntryValue::Expr(Expr {
                            kind: ExprKind::StrLit(path),
                            ..
                        }) = to
                        else {
                            return Err(
                                "ace.route.link: desktop link target must be a string literal"
                                    .into(),
                            );
                        };
                        let label = element
                            .label
                            .as_ref()
                            .or_else(|| {
                                element.items.iter().find_map(|item| match item {
                                    ComponentViewItem::Entry(entry)
                                        if matches!(entry.key.as_str(), "text" | "label") =>
                                    {
                                        match &entry.value {
                                            ComponentEntryValue::Expr(expr) => Some(expr),
                                            _ => None,
                                        }
                                    }
                                    ComponentViewItem::Text(leaf) => Some(&leaf.expr),
                                    ComponentViewItem::Element(child) if child.tag == "text" => {
                                        child.label.as_ref()
                                    }
                                    _ => None,
                                })
                            })
                            .and_then(|expr| match &expr.kind {
                                ExprKind::StrLit(text) => Some(text.as_str()),
                                _ => None,
                            })
                            .unwrap_or(path);
                        links.push(RouteLink {
                            span_start: element.span.start,
                            label: label.to_owned(),
                            destination: path.clone(),
                        });
                    }
                }
                items.extend(element.items.iter().rev());
            }
            ComponentViewItem::Cond(condition) => {
                items.extend(condition.else_items.iter().rev());
                items.extend(condition.then_items.iter().rev());
            }
            ComponentViewItem::For(_)
            | ComponentViewItem::Text(_)
            | ComponentViewItem::Entry(_) => {}
        }
    }
    Ok(links)
}

pub(super) type RouteHandlers = BTreeMap<String, RouteAction>;
