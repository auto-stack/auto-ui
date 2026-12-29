//! A read-only projection for native child views. Do not replace tokens in
//! handler code, string literals or user expressions to rebind the Store.
use super::*;

impl RustGenerator {
    /// Both declarations must belong to the same standalone native graph.
    /// Registration is before emission so the parent's source can come first.
    pub fn register_borrowed_view(&mut self, child: &str, store: &str) {
        self.borrowed_views.insert(child.into(), store.into());
    }

    pub(super) fn borrowed_parent_alias<'a>(
        &self,
        child: &str,
        pairs: &'a [(String, String)],
    ) -> Option<&'a str> {
        let [(target, source)] = pairs else { return None };
        let ty = self.borrowed_views.get(child)?;
        (target == "store" && STORE_NAMES.with(|m| m.borrow().get(source) == Some(ty)))
            .then_some(source.as_str())
    }

    /// Deref handles this child's persistent local state and props. The local
    /// store field shadows only the stored projection, which may be stale.
    /// Generate getters on the same receiver so chained computed reads cannot
    /// fall back to a different snapshot. The returned View owns its data.
    pub(super) fn borrowed_component_view(
        &self,
        widget: &AuraWidget,
        store: &str,
        render: &str,
    ) -> String {
        let child = &widget.name;
        let getters = if widget.computed.is_empty() {
            String::new()
        } else {
            self.generate_computed_for(widget, "__NativeView<'_>")
        };
        format!(r#"
impl {child} {{
    fn __view_with_store(&self, store: &{store}) -> View<<Self as Component>::Msg> {{
        struct __NativeView<'a> {{
            __child: &'a {child},
            store: &'a {store},
        }}
        impl std::ops::Deref for __NativeView<'_> {{
            type Target = {child};
            fn deref(&self) -> &Self::Target {{ self.__child }}
        }}
        {getters}
        impl __NativeView<'_> {{
{render}
        }}
        __NativeView {{ __child: self, store }}.__render()
    }}
}}
"#)
    }
}
