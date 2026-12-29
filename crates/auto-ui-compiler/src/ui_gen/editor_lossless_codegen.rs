//! Only typed lossless AutoDown editors get a native change envelope. The
//! envelope is local to the view, not an extra message on the AC Store wire.
use super::*;
use std::collections::BTreeSet;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Binding {
    patch: String,
    fallback: String,
}
impl Binding {
    fn variant(&self) -> String {
        format!(
            "__RichEdit{}{}{}",
            self.patch.len(),
            self.patch,
            self.fallback
        )
    }
}

impl RustGenerator {
    fn rich_binding(&self, node: &AuraNode) -> Option<Binding> {
        let AuraNode::Element {
            tag, props, events, ..
        } = node
        else {
            return None;
        };
        if tag != "autodown_editor"
            || !matches!(
                props.get("lossless_mode"),
                Some(AuraPropValue::Expr(auto_ui_dialect::ir::Expr::Bool(true)))
            )
            || ![
                "key", "content", "doc_uid", "doc_key", "doc_rev", "can_edit", "format",
            ]
            .iter()
            .all(|p| matches!(props.get(*p), Some(AuraPropValue::Expr(_))))
        {
            return None;
        }
        let variant = |name: &str, expected: &[&str]| {
            let event = events.get(name)?;
            let name = self.extract_variant_name(&event.handler);
            let msg = self.message_variants.iter().find(|v| v.name == name)?;
            let types = msg
                .payload
                .iter()
                .map(|t| self.auto_type_to_rust(t))
                .collect::<Vec<_>>();
            (types == expected).then_some(name)
        };
        Some(Binding {
            patch: variant(
                "on\"rich-patch\"",
                &[
                    "i32", "String", "i32", "String", "i32", "i32", "i32", "i32", "String",
                    "String",
                ],
            )?,
            fallback: variant(
                "on\"rich-fallback\"",
                &[
                    "i32", "String", "i32", "String", "String", "i32", "i32", "i32", "String",
                ],
            )?,
        })
    }
    fn rich_bindings(&self, node: &AuraNode, out: &mut BTreeSet<Binding>) {
        match node {
            AuraNode::Element { children, .. } => {
                if let Some(binding) = self.rich_binding(node) {
                    out.insert(binding);
                }
                for child in children {
                    self.rich_bindings(child, out);
                }
            }
            AuraNode::ForLoop { body, .. } => {
                for child in body {
                    self.rich_bindings(child, out);
                }
            }
            AuraNode::Conditional {
                then_body,
                else_body,
                ..
            } => {
                for child in then_body.iter().chain(else_body.iter().flatten()) {
                    self.rich_bindings(child, out);
                }
            }
            _ => {}
        }
    }
    pub(super) fn rich_messages(&self, widget: &AuraWidget, handlers: bool) -> String {
        let mut out = String::new();
        let mut bindings = BTreeSet::new();
        self.rich_bindings(&widget.view_tree, &mut bindings);
        let msg = self.current_msg_name();
        for binding in bindings {
            let variant = binding.variant();
            if handlers {
                out.push_str(&format!("            {msg}::{variant}(event) => {{ if let Some(next) = event.apply({msg}::{}, {msg}::{}) {{ self.on(next); }} }}\n",binding.patch,binding.fallback));
            } else {
                out.push_str(&format!(
                    "    {variant}(std::sync::Arc<__native_editor_ops::RichEdit>),\n"
                ));
            }
        }
        out
    }
    pub(super) fn rich_editor(&self, node: &AuraNode) -> Option<String> {
        let binding = self.rich_binding(node)?;
        let AuraNode::Element { props, events, .. } = node else {
            return None;
        };
        let args = [
            "key", "content", "doc_uid", "doc_key", "doc_rev", "can_edit", "format",
        ]
        .iter()
        .map(|p| self.autodown_panel_prop_expr(&props[*p]))
        .collect::<Vec<_>>()
        .join(", ");
        let style = props
            .get("style")
            .map(|p| self.autodown_panel_prop_expr(p))
            .unwrap_or_else(|| "String::new()".to_owned());
        let msg = self.current_msg_name();
        let on_link=events.get("on\"open-wiki-link\"").map(|event| {
            let variant=self.extract_variant_name(&event.handler);
            format!("Some(auto_ui_runtime::ui::view::LinkCallback::new(|m| {msg}::{variant}(m.target,m.anchor)))")
        }).unwrap_or_else(||"None".to_owned());
        let variant = binding.variant();
        Some(format!("View::scrollable(__native_editor_ops::rich_view({args}, {msg}::{variant}, {on_link})).style(&({style})).build()"))
    }
}
