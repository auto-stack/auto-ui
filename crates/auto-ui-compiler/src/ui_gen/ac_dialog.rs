//! Native desktop effects shared by AC Store roots and Rust desktop components.
//! The official picker and palette both use a 50ms heartbeat. Keep it distinct
//! from an application's slower timer. Every repeated call site owns its slot.
use super::*;

thread_local! {
    static EMITS: std::cell::RefCell<std::collections::HashMap<String, std::collections::HashSet<String>>> = Default::default();
}

pub(super) fn clear_emits() {
    EMITS.with(|m| m.borrow_mut().clear());
}
pub(super) fn has_emits(name: &str) -> bool {
    EMITS.with(|m| m.borrow().contains_key(name))
}
pub(super) fn is_emit(name: &str, prop: &str) -> bool {
    EMITS.with(|m| {
        m.borrow()
            .get(name)
            .is_some_and(|events| events.contains(prop))
    })
}

impl RustGenerator {
    pub fn register_native_emits(decl: &auto_ui_dialect::ast::WidgetDecl) {
        let out: std::collections::HashSet<_> = decl
            .messages
            .iter()
            .flat_map(|m| &m.variants)
            .filter(|v| v.quoted)
            .map(|v| format!("on{}", v.name))
            .collect();
        if !out.is_empty() {
            EMITS.with(|m| m.borrow_mut().insert(decl.name.to_string(), out));
        }
    }

    fn native_package(name: &str) -> bool {
        matches!(name, "FileDialog" | "CommandPalette")
    }
    fn desktop_children(&self) -> impl Iterator<Item = (&str, &ChildCallSite)> {
        self.child_instances().filter_map(|(name, site)| {
            let site = site?;
            (Self::native_package(name)
                && self.is_persistent_child(name, Some(site))
                && !self.is_keyed_persistent_child(name, Some(site)))
            .then_some((name, site))
        })
    }
    // Only the root that owns the editor Store can acknowledge a deferred
    // jump. Require the complete typed callback and current-document fields.
    fn anchor_store(&self) -> Option<String> {
        if self.current_widget.as_deref() != Some("App") {
            return None;
        }
        let store = STORE_NAMES.with(|sn| sn.borrow().get("store").cloned())?;
        if !self.store_declares(&store, "AnchorRevealDone") {
            return None;
        }
        let signature = STORE_MSG_PAYLOADS.with(|m| {
            m.borrow().get("AnchorRevealDone").map(|types| {
                types
                    .iter()
                    .map(|t| self.auto_type_to_rust(t))
                    .collect::<Vec<_>>()
            })
        })?;
        if signature != ["i32", "i32", "i32", "String", "i32", "String", "String"] {
            return None;
        }
        let fields = STORE_FIELD_TYPES.with(|m| {
            m.borrow().get(&store).is_some_and(|fields| {
                [
                    "active_uid",
                    "sel_gen",
                    "active_rev",
                    "active_key",
                    "active_body",
                    "editor_mode",
                ]
                .iter()
                .all(|k| fields.contains_key(*k))
            })
        });
        fields.then_some(store)
    }
    pub(super) fn pumps_desktop(&self) -> bool {
        self.desktop_children().next().is_some() || self.anchor_store().is_some()
    }
    fn picker(widget: &AuraWidget) -> bool {
        widget.name == "FileDialog"
            && ["fd_command", "fd_view", "fd_event"]
                .iter()
                .all(|name| widget.state_vars.iter().any(|s| s.name == *name))
    }
    pub(super) fn desktop_state(&self, widget: &AuraWidget, init: bool) -> String {
        let mut s = String::new();
        if Self::picker(widget) {
            s.push_str(if init {
                "            __mailbox: Default::default(),\n"
            } else {
                "    __mailbox: __auto_dialog::Mailbox,\n"
            });
        }
        if Self::native_package(&widget.name) || self.pumps_desktop() || widget.name == "App" {
            s.push_str(if init { "            __focus_request: None, __focus_epoch: Default::default(),\n" }
                        else {"    __focus_request: Option<String>,\n    __focus_epoch: std::sync::Arc<std::sync::atomic::AtomicU64>,\n"});
        }
        if self.pumps_desktop() {
            s.push_str(if init {
                "            __elapsed_ms: 0,\n"
            } else {
                "    __elapsed_ms: u64,\n"
            });
        }
        s
    }
    pub(super) fn desktop_sync(
        widget: &AuraWidget,
        sig: &str,
        props: &[&crate::aura::AuraProp],
    ) -> String {
        if !Self::native_package(&widget.name) {
            return String::new();
        }
        let mut out = format!("    fn __refresh_props(&mut self, {sig}) {{\n");
        for p in props {
            out.push_str(&format!("        self.{0} = {0};\n", p.name));
        }
        out.push_str("    }\n");
        out
    }
    pub(super) fn desktop_focus(&self, widget: &AuraWidget) -> String {
        if !Self::native_package(&widget.name) && !self.pumps_desktop() && widget.name != "App" {
            return String::new();
        }
        let mut code = String::from(
            r#"    fn take_focus_request(&mut self) -> Option<auto_ui_runtime::ui::component::FocusRequest> {
        if let Some(target) = self.__focus_request.take() {
            let epoch = self.__focus_epoch.fetch_add(1, std::sync::atomic::Ordering::Relaxed).wrapping_add(1);
            return Some(auto_ui_runtime::ui::component::FocusRequest::new(target, self.__focus_epoch.clone(), epoch));
        }
"#,
        );
        for (name, site) in self.desktop_children() {
            let f = Self::child_instance_field(name, Some(site));
            code.push_str(&format!(
                "        if let Some(req) = self.{f}.take_focus_request() {{return Some(req);}}\n"
            ));
        }
        code.push_str("        None\n    }\n");
        code
    }
    pub(super) fn desktop_heartbeat(&self, widget: &AuraWidget) -> String {
        if !self.pumps_desktop() {
            return String::new();
        }
        let msg = self.current_msg_name();
        let mut s = format!("            {msg}::__DesktopPulse => {{\n");
        if let Some(store) = self.anchor_store() {
            s.push_str(&format!(r#"                if let Some((seq, uid, generation, line, label, id)) =
                    __native_editor_ops::drain_anchor(
                        self.store.active_uid.into(), self.store.sel_gen.into(), &self.store.active_key,
                        &self.store.active_body, &self.store.editor_mode, self.store.active_rev.into())
                {{
                    self.store.on({store}Msg::AnchorRevealDone(seq, uid, generation, "revealed".into(), line, label, id));
                }}
"#));
        }
        if let Some((period, event)) = widget
            .timers
            .first()
            .map(|t| (t.every_ms, t.event.as_str()))
            .or_else(|| widget.tick_interval.map(|n| (n as u64, "Tick")))
        {
            let period = period.max(1);
            s.push_str(&format!(
                r#"                self.__elapsed_ms += 50;
                while self.__elapsed_ms >= {period} {{
                    self.__elapsed_ms -= {period};
                    self.on({msg}::{event});
                }}
"#
            ));
        }
        for (name, site) in self.desktop_children() {
            let field = Self::child_instance_field(name, Some(site));
            let args = &site.constructor_args;
            let arm = &site.message;
            // Evaluate prop expressions before mutably borrowing the child.
            s.push_str(&format!(
                "                self.{field}.__refresh_props({args});\n"
            ));
            s.push_str(&format!("                if let Some(tick)=self.{field}.tick_msg() {{ self.on({msg}::{arm}(tick)); }}\n"));
        }
        s.push_str("            }\n");
        s
    }
    pub(super) fn desktop_module(widget: &AuraWidget) -> String {
        if !Self::picker(widget) {
            return String::new();
        }
        // Emit the same command codec as the SDK. Only the generated file
        // picker needs this shim, including with older SDKs.
        format!(
            "\nmod __auto_dialog {{\nuse auto_ui_runtime::ui::file_dialog::*;\n{}\n{}\n}}\n",
            include_str!("../../../auto-ui-runtime/src/ui/file_dialog/protocol.rs"),
            include_str!("dialog_mailbox.in")
        )
    }
    pub(super) fn desktop_update(widget: &AuraWidget, on: &str) -> String {
        let mut pre = String::new();
        if let Some(actions) = &widget.actions {
            if widget.lifecycle.iter().any(|lc| lc.name == "Init") {
                let block =
                    serde_json::to_string(actions).expect("serializable action declarations");
                pre.push_str(&format!(
                    r#"        if matches!(&msg, {}Msg::Init) {{
            let config = serde_json::from_str({block:?}).expect("embedded actions");
            auto_ui_runtime::ui::action_config::set_dsl_action_config_from_block(&config,None);
        }}
"#,
                    widget.name
                ));
            }
        }
        if Self::picker(widget) {
            pre.push_str("        self.__mailbox.pump(&self.fd_command, &mut self.fd_view, &mut self.fd_event);\n");
        }
        let mut events = String::new();
        for v in widget
            .messages
            .iter()
            .flat_map(|m| &m.variants)
            .filter(|v| v.quoted)
        {
            let args = (0..v.payload.len())
                .map(|n| format!("a{n}"))
                .collect::<Vec<_>>();
            let pattern = if args.is_empty() {
                String::new()
            } else {
                format!("({})", args.join(", "))
            };
            let values = args
                .iter()
                .map(|a| format!("serde_json::json!({a})"))
                .collect::<Vec<_>>()
                .join(", ");
            events.push_str(&format!("            {}Msg::{}{pattern} => self.__callback_events.push(({:?}.to_owned(),vec![{values}])),\n",
                widget.name,v.name,format!("on{}",v.name)));
        }
        if !events.is_empty() {
            pre.push_str(&format!(
                "        match &msg {{\n{events}            _ => {{}}\n        }}\n"
            ));
        }
        if pre.is_empty() {
            return on.to_string();
        }
        let start = "fn on(&mut self, msg: Self::Msg) {";
        on.replacen(start, &format!("{start}\n{pre}"), 1)
    }
}
