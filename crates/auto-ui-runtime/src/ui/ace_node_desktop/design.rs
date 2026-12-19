//! Project a checked root's model-bound family and conditional mode.
//! Keep the verified catalog on the bridge, never in a process-wide registry.

use super::AceStateValue;
use crate::ui::ace_a2r_guest::self_field_name;
use crate::ui::ace_source_prep::pac_dep_roots;
use crate::ui::style::theme::{publish_design_candidate, ThemeCandidate};
use ace_core::source::{age_component::ComponentDesignEntry, ast::ExprKind};
use auto_ui_compiler::design_tokens::theme_package::{verify_theme_package, VerifiedThemePackage};
use std::path::Path;

pub(super) struct BoundDesign {
    package: VerifiedThemePackage,
    family: String,
    condition: String,
    when_true: bool,
    when_false: bool,
}

impl BoundDesign {
    pub(super) fn load(
        path: &str,
        entries: &[ComponentDesignEntry],
    ) -> Result<Option<Self>, String> {
        let entry = |key| entries.iter().find(|e| e.key == key);
        let Some(family) = entry("theme")
            .and_then(|e| e.value.as_ref())
            .and_then(self_field_name)
        else {
            return Ok(None);
        };
        let Some(mode) = entry("mode") else {
            return Ok(None);
        };
        let Some(condition) = mode.cond.as_ref().and_then(self_field_name) else {
            return Ok(None);
        };
        let read_mode = |expr: &ace_core::source::ast::Expr| match &expr.kind {
            ExprKind::StrLit(value) if value == "light" => Some(false),
            ExprKind::StrLit(value) if value == "dark" => Some(true),
            _ => None,
        };
        let (Some(when_true), Some(when_false)) = (
            mode.then_value.as_ref().and_then(read_mode),
            mode.else_value.as_ref().and_then(read_mode),
        ) else {
            return Ok(None);
        };
        let Some(root) = Path::new(path)
            .ancestors()
            .find(|p| p.join("pac.at").is_file())
        else {
            return Ok(None);
        };
        let mut packages = pac_dep_roots(root)
            .into_iter()
            .filter(|(_, dir)| dir.join("theme-package.json").is_file());
        let Some((_, dir)) = packages.next() else {
            return Ok(None);
        };
        if packages.next().is_some() {
            return Err("ace.desktop.design: ambiguous theme package".into());
        }
        let package = verify_theme_package(&dir, &crate::ui::theme_policy::OFFICIAL_PACKAGE)
            .map_err(|e| format!("ace.desktop.design: {e}"))?;
        Ok(Some(Self {
            package,
            family,
            condition,
            when_true,
            when_false,
        }))
    }

    pub(super) fn publish(&self, states: &[(String, AceStateValue)]) -> Result<(), String> {
        let field = |key: &str| states.iter().find(|(k, _)| k == key).map(|(_, v)| v);
        let (Some(AceStateValue::Str(name)), Some(AceStateValue::Bool(value))) =
            (field(&self.family), field(&self.condition))
        else {
            return Err("ace.desktop.design: expected a string family and boolean mode".into());
        };
        let dark = if *value {
            self.when_true
        } else {
            self.when_false
        };
        let mode = if dark { "dark" } else { "light" };
        let tree = self
            .package
            .trees
            .get(name)
            .filter(|_| {
                self.package
                    .families
                    .get(name)
                    .is_some_and(|modes| modes.iter().any(|m| m == mode))
            })
            .ok_or_else(|| format!("ace.desktop.design: unavailable {name}/{mode}"))?;
        publish_design_candidate(Some(ThemeCandidate::Tree(tree.clone())), Some(dark)).map(|_| ())
    }
}
