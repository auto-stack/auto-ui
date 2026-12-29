//! Match the declared route's named segments to page props in declaration
//! order. As in generate_router_file's props: true, a segment supplies text.
//! Numeric conversion stays explicit via router.param(...).to_int().
use super::*;

impl RustGenerator {
    pub(super) fn check_route_props(&self) -> Result<(), String> {
        let OutletRoute::Multi(routes) = &self.outlet_route else { return Ok(()) };
        for route in routes {
            let child = route_child_name(route);
            let types = CHILD_PROP_RUST_TYPES.with(|m| m.borrow().get(&child).cloned());
            for name in Self::route_prop_names(&child) {
                let count = route.params.iter().filter(|p| **p == name).count();
                let ty = types.as_ref().and_then(|m| m.get(&name)).map(String::as_str);
                let why = match count {
                    0 if Self::route_default(&child, &name).is_some() => continue,
                    0 => "missing path segment and prop default",
                    1 if ty == Some("String") => continue,
                    1 => "path segments require a text prop; convert explicitly using router.param",
                    _ => "ambiguous repeated segment",
                };
                return Err(format!("route {} page {child} prop {name}: {why}", route.path));
            }
        }
        Ok(())
    }

    pub(super) fn route_prop_names(child: &str) -> Vec<String> {
        WIDGET_PROP_ORDERS.with(|m| m.borrow().get(child).cloned().unwrap_or_default())
    }

    fn route_default(child: &str, name: &str) -> Option<auto_ui_dialect::ir::Expr> {
        WIDGET_PROP_DEFAULTS.with(|m| {
            m.borrow().get(child)?.iter().find(|(key, _)| key == name).map(|(_, expr)| expr.clone())
        })
    }

    pub(super) fn route_arguments(&self, child: &str) -> Vec<String> {
        Self::route_prop_names(child).into_iter().map(|name| {
            let param = format!("self.__route_params.get({name:?}).cloned()");
            let Some(default) = Self::route_default(child, &name) else {
                return format!("{param}.expect(\"checked route segment\")");
            };
            let value = self.arg_to_rust(&default);
            if matches!(&self.outlet_route, OutletRoute::Multi(routes)
                if routes.iter().any(|r| r.module == child && r.params.contains(&name)))
            {
                format!("{param}.unwrap_or_else(|| {value})")
            } else {
                value
            }
        }).collect()
    }
}
