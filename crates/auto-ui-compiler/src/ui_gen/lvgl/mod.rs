//! LVGL v9 C11 Backend Generator (`a2lvgl`, M-05).
//!
//! Compiles an AURA `AuraWidget` into portable, freestanding C11 targeting LVGL v9:
//! - **Static zero-rebuild widget tree**: every `lv_obj_t *` handle is stored in a
//!   fixed `struct <Name>Ui` (named from `id:` props when present, else `n0..nK`).
//!   State updates never destroy or re-allocate LVGL objects.
//! - **Compile-time `DIRTY_*` bitmask**: each `model` field maps to a bit in
//!   `uint32_t mask`. Dynamic labels, bars/sliders/switches, conditional styles
//!   (e.g. dark/light theme), visibility toggles, and multi-screen loads are emitted
//!   into `<prefix>_apply_dirty()` guarded by the exact bits of the fields they read.
//! - **Integer event bridge**: `msg { ... }` variants compile to a sequential integer
//!   enum (`1..=N`). Widget callbacks (`onclick`, `onchange`) invoke a single
//!   lightweight event sink `(int32_t event_id, int32_t arg, void *ctx)` suitable for
//!   enqueuing directly into an RTOS bounded FIFO (e.g. `core/app_shell.at`).
//! - **Freestanding C11 clean**: generated `.h` / `.c` include only `<stdbool.h>`,
//!   `<stddef.h>`, `<stdint.h>`, and `"lvgl.h"` (zero `stdio.h`, `stdlib.h`, or
//!   FreeRTOS headers), passing `-std=c11 -ffreestanding -Wall -Werror` on Host GCC,
//!   Xtensa ESP32-S3 GCC, and RISC-V ESP32-P4/C6 GCC.

pub mod expr;
pub mod style;

use self::expr::{
    body_last_expr, c_field_type, c_ident, c_str_lit, cond_str_to_c, eval_const_int,
    eval_const_str, expr_to_c, fstr_to_fmt, interpolated_to_fmt, to_lower_snake, to_upper_snake,
};
use self::style::{parse_color_prop, style_str_to_lvgl_stmts};
use crate::aura::{
    aura_events_get_base, AuraNode, AuraPropValue, AuraTextContent, AuraWidget, Type,
};
use crate::ui_gen::{BackendGenerator, GenError, GenResult};
use auto_ui_dialect::ir::Expr;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Split `.h` + `.c` output emitted by [`LvglGenerator::generate_split`].
#[derive(Debug, Clone)]
pub struct LvglOutput {
    /// Header file contents (`<prefix>_gen.h`).
    pub header: String,
    /// Implementation file contents (`<prefix>_gen.c`).
    pub source: String,
    /// Suggested header filename (`<prefix>_gen.h`).
    pub header_name: String,
    /// Suggested source filename (`<prefix>_gen.c`).
    pub source_name: String,
}

/// Optional codegen configuration for [`LvglGenerator`].
#[derive(Debug, Clone, Default)]
pub struct LvglConfig {
    /// Override the header `#include "..."` emitted at the top of the `.c` file.
    pub header_include: Option<String>,
}

/// AURA -> LVGL v9 C11 generator.
pub struct LvglGenerator {
    config: LvglConfig,
}

impl LvglGenerator {
    pub fn new() -> Self {
        Self {
            config: LvglConfig::default(),
        }
    }

    pub fn with_config(config: LvglConfig) -> Self {
        Self { config }
    }

    /// Generate a clean header/source pair (`<prefix>_gen.h` and `<prefix>_gen.c`).
    pub fn generate_split(&mut self, widget: &AuraWidget) -> GenResult<LvglOutput> {
        let ctx = WidgetLowerer::lower(widget)?;
        let prefix = to_lower_snake(&widget.name);
        let header_name = self
            .config
            .header_include
            .clone()
            .unwrap_or_else(|| format!("{}_gen.h", prefix));
        let source_name = format!("{}_gen.c", prefix);
        let header = ctx.emit_header();
        let source = ctx.emit_source(&header_name);
        Ok(LvglOutput {
            header,
            source,
            header_name,
            source_name,
        })
    }
}

impl Default for LvglGenerator {
    fn default() -> Self {
        Self::new()
    }
}

impl BackendGenerator for LvglGenerator {
    fn generate(&mut self, widget: &AuraWidget) -> GenResult<String> {
        let ctx = WidgetLowerer::lower(widget)?;
        let mut combined = String::new();
        combined.push_str(&ctx.emit_header());
        combined.push('\n');
        combined.push_str(&ctx.emit_source_body());
        Ok(combined)
    }

    fn extension(&self) -> &'static str {
        "c"
    }
}

/// A single compiled incremental update statement block guarded by `deps`.
struct DirtyUpdate {
    deps: BTreeSet<String>,
    lines: Vec<String>,
}

/// One static screen branch collected from top-level `if` screen dispatch.
struct ScreenSwitch {
    cond_c: String,
    screen_field: String,
    deps: BTreeSet<String>,
}

struct WidgetLowerer {
    struct_name: String,
    prefix: String,
    upper_prefix: String,
    /// Ordered model fields: (raw_name, c_name, Type, default_c_expr, dirty_bit_index).
    fields: Vec<(String, String, Type, String, u32)>,
    field_set: HashSet<String>,
    field_types: HashMap<String, Type>,
    /// Ordered message variants: (raw_name, enum_ident, event_id).
    events: Vec<(String, String, i32)>,
    event_map: HashMap<String, String>,
    /// Static `lv_obj_t *` handle fields inside `<Name>Ui` (preserving declaration order).
    handles: Vec<String>,
    used_handles: HashSet<String>,
    next_auto_id: usize,
    /// Init statements executed once inside `<prefix>_init`.
    init_lines: Vec<String>,
    /// Dirty-bitmask-guarded updates executed inside `<prefix>_apply_dirty`.
    dirty_updates: Vec<DirtyUpdate>,
    /// Top-level screen switch branches (if multi-screen).
    screen_switches: Vec<ScreenSwitch>,
    /// Whether any widget uses click / slider / switch callbacks (avoids unused static fns under -Werror).
    uses_click_cb: bool,
    uses_slider_cb: bool,
    uses_switch_cb: bool,
}

impl WidgetLowerer {
    fn lower(widget: &AuraWidget) -> GenResult<Self> {
        let struct_name = c_ident(&widget.name);
        let prefix = to_lower_snake(&widget.name);
        let upper_prefix = to_upper_snake(&widget.name);

        let mut field_set = HashSet::new();
        let mut field_types = HashMap::new();
        for sv in &widget.state_vars {
            field_set.insert(sv.name.clone());
            field_types.insert(sv.name.clone(), sv.type_info.clone());
        }

        let mut fields = Vec::new();
        let mut dummy_deps = BTreeSet::new();
        for (idx, sv) in widget.state_vars.iter().enumerate() {
            let c_name = c_ident(&sv.name);
            let init_c = expr_to_c(&sv.initial, &HashSet::new(), &mut dummy_deps);
            fields.push((
                sv.name.clone(),
                c_name,
                sv.type_info.clone(),
                init_c,
                idx as u32,
            ));
        }

        let mut events = Vec::new();
        let mut event_map = HashMap::new();
        let mut next_evt_id: i32 = 1;
        for msg in &widget.messages {
            for variant in &msg.variants {
                if event_map.contains_key(&variant.name) {
                    continue;
                }
                let enum_ident = format!("{}_EVT_{}", upper_prefix, to_upper_snake(&variant.name));
                event_map.insert(variant.name.clone(), enum_ident.clone());
                events.push((variant.name.clone(), enum_ident, next_evt_id));
                next_evt_id += 1;
            }
        }

        let mut lowerer = Self {
            struct_name,
            prefix,
            upper_prefix,
            fields,
            field_set,
            field_types,
            events,
            event_map,
            handles: Vec::new(),
            used_handles: HashSet::new(),
            next_auto_id: 0,
            init_lines: Vec::new(),
            dirty_updates: Vec::new(),
            screen_switches: Vec::new(),
            uses_click_cb: false,
            uses_slider_cb: false,
            uses_switch_cb: false,
        };

        lowerer.lower_root(&widget.view_tree)?;
        Ok(lowerer)
    }

    fn alloc_handle(&mut self, preferred: Option<&str>, fallback_prefix: &str) -> String {
        if let Some(raw) = preferred {
            let clean = c_ident(raw);
            if !self.used_handles.contains(&clean) {
                self.used_handles.insert(clean.clone());
                self.handles.push(clean.clone());
                return clean;
            }
        }
        loop {
            let cand = format!("{}_{}", fallback_prefix, self.next_auto_id);
            self.next_auto_id += 1;
            if !self.used_handles.contains(&cand) {
                self.used_handles.insert(cand.clone());
                self.handles.push(cand.clone());
                return cand;
            }
        }
    }

    fn resolve_event_enum(&mut self, raw_handler: &str) -> String {
        let stripped = raw_handler
            .trim()
            .strip_prefix('.')
            .or_else(|| raw_handler.trim().rsplit_once("::").map(|(_, r)| r))
            .unwrap_or(raw_handler.trim());
        if let Some(existing) = self.event_map.get(stripped) {
            return existing.clone();
        }
        // Auto-register undeclared handler variants so standalone snippets still compile.
        let next_id = (self.events.len() as i32) + 1;
        let enum_ident = format!("{}_EVT_{}", self.upper_prefix, to_upper_snake(stripped));
        self.event_map
            .insert(stripped.to_string(), enum_ident.clone());
        self.events
            .push((stripped.to_string(), enum_ident.clone(), next_id));
        enum_ident
    }

    fn extract_id_prop(props: &HashMap<String, AuraPropValue>) -> Option<String> {
        match props.get("id") {
            Some(AuraPropValue::Expr(e)) => eval_const_str(e),
            _ => None,
        }
    }

    fn lower_root(&mut self, root: &AuraNode) -> GenResult<()> {
        // Multi-screen detection: a root container (`fragment`, `col`, `screens`, `div`)
        // whose children are all top-level `if` screen branches (or `screen` elements).
        if let AuraNode::Element {
            tag,
            props,
            children,
            ..
        } = root
        {
            let is_screen_group = !children.is_empty()
                && props.is_empty()
                && children
                    .iter()
                    .all(|c| matches!(c, AuraNode::Conditional { .. }))
                && matches!(
                    tag.as_str(),
                    "fragment" | "screens" | "col" | "column" | "div" | "container"
                );
            if is_screen_group {
                for child in children {
                    self.lower_screen_conditional(child)?;
                }
                return Ok(());
            }
            if tag == "screen" {
                let handle = self.lower_element(root, "NULL", true)?;
                self.screen_switches.push(ScreenSwitch {
                    cond_c: "true".to_string(),
                    screen_field: handle,
                    deps: BTreeSet::new(),
                });
                return Ok(());
            }
        }

        // Single-screen widget: create one root screen (`root`) and mount the view inside it.
        let root_handle = self.alloc_handle(Some("root"), "scr");
        self.init_lines
            .push(format!("ui->{} = lv_obj_create(NULL);", root_handle));
        self.init_lines.push(format!(
            "lv_obj_set_style_bg_opa(ui->{}, LV_OPA_COVER, 0);",
            root_handle
        ));
        let root_expr = format!("ui->{}", root_handle);
        self.lower_node(root, &root_expr)?;
        self.init_lines
            .push(format!("lv_screen_load(ui->{});", root_handle));
        Ok(())
    }

    fn lower_screen_conditional(&mut self, node: &AuraNode) -> GenResult<()> {
        match node {
            AuraNode::Conditional {
                condition,
                then_body,
                else_body,
                ..
            } => {
                let mut deps = BTreeSet::new();
                let cond_c = cond_str_to_c(condition, &self.field_set, &mut deps);
                if let Some(first) = then_body.first() {
                    let screen_handle = self.lower_element(first, "NULL", true)?;
                    self.screen_switches.push(ScreenSwitch {
                        cond_c,
                        screen_field: screen_handle,
                        deps,
                    });
                }
                if let Some(else_nodes) = else_body {
                    for en in else_nodes {
                        match en {
                            AuraNode::Conditional { .. } => self.lower_screen_conditional(en)?,
                            AuraNode::Element { .. } => {
                                let screen_handle = self.lower_element(en, "NULL", true)?;
                                self.screen_switches.push(ScreenSwitch {
                                    cond_c: "true".to_string(),
                                    screen_field: screen_handle,
                                    deps: BTreeSet::new(),
                                });
                            }
                            _ => {}
                        }
                    }
                }
                Ok(())
            }
            AuraNode::Element { .. } => {
                let screen_handle = self.lower_element(node, "NULL", true)?;
                self.screen_switches.push(ScreenSwitch {
                    cond_c: "true".to_string(),
                    screen_field: screen_handle,
                    deps: BTreeSet::new(),
                });
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn lower_node(&mut self, node: &AuraNode, parent_expr: &str) -> GenResult<()> {
        match node {
            AuraNode::Element { .. } => {
                let _ = self.lower_element(node, parent_expr, false)?;
                Ok(())
            }
            AuraNode::Text(content) => {
                let handle = self.alloc_handle(None, "lbl");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_label_create({});", obj, parent_expr));
                self.apply_text_content(&obj, content);
                Ok(())
            }
            AuraNode::Conditional {
                condition,
                then_body,
                else_body,
                ..
            } => {
                let mut deps = BTreeSet::new();
                let cond_c = cond_str_to_c(condition, &self.field_set, &mut deps);
                // Static zero-rebuild visibility toggling via LV_OBJ_FLAG_HIDDEN.
                for child in then_body {
                    let handle = self.lower_child_for_visibility(child, parent_expr)?;
                    let obj = format!("ui->{}", handle);
                    let mut lines = Vec::new();
                    lines.push(format!("if ({}) {{", cond_c));
                    lines.push(format!("    lv_obj_remove_flag({}, LV_OBJ_FLAG_HIDDEN);", obj));
                    lines.push("} else {".to_string());
                    lines.push(format!("    lv_obj_add_flag({}, LV_OBJ_FLAG_HIDDEN);", obj));
                    lines.push("}".to_string());
                    self.dirty_updates.push(DirtyUpdate {
                        deps: deps.clone(),
                        lines,
                    });
                }
                if let Some(else_nodes) = else_body {
                    for child in else_nodes {
                        let handle = self.lower_child_for_visibility(child, parent_expr)?;
                        let obj = format!("ui->{}", handle);
                        let mut lines = Vec::new();
                        lines.push(format!("if (!({})) {{", cond_c));
                        lines.push(format!("    lv_obj_remove_flag({}, LV_OBJ_FLAG_HIDDEN);", obj));
                        lines.push("} else {".to_string());
                        lines.push(format!("    lv_obj_add_flag({}, LV_OBJ_FLAG_HIDDEN);", obj));
                        lines.push("}".to_string());
                        self.dirty_updates.push(DirtyUpdate {
                            deps: deps.clone(),
                            lines,
                        });
                    }
                }
                Ok(())
            }
            AuraNode::ForLoop { .. } => Err(GenError::UnsupportedStmt(
                "a2lvgl M-05 static profile does not support unbounded `for` loops yet"
                    .to_string(),
            )),
            AuraNode::Component { name, .. } => Err(GenError::UnsupportedExpr(format!(
                "a2lvgl M-05: unresolved sub-component `{}` (inline via `view fn`)",
                name
            ))),
            AuraNode::MemoBlock { body, .. } => {
                for child in body {
                    self.lower_node(child, parent_expr)?;
                }
                Ok(())
            }
            AuraNode::Outlet { .. } | AuraNode::Link { .. } => Ok(()),
        }
    }

    fn lower_child_for_visibility(
        &mut self,
        node: &AuraNode,
        parent_expr: &str,
    ) -> GenResult<String> {
        match node {
            AuraNode::Element { .. } => self.lower_element(node, parent_expr, false),
            AuraNode::Text(content) => {
                let handle = self.alloc_handle(None, "lbl");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_label_create({});", obj, parent_expr));
                self.apply_text_content(&obj, content);
                Ok(handle)
            }
            _ => {
                let handle = self.alloc_handle(None, "box");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, parent_expr));
                self.lower_node(node, &obj)?;
                Ok(handle)
            }
        }
    }

    fn lower_element(
        &mut self,
        node: &AuraNode,
        parent_expr: &str,
        as_screen: bool,
    ) -> GenResult<String> {
        let AuraNode::Element {
            tag,
            props,
            events,
            children,
            ..
        } = node
        else {
            return Err(GenError::UnsupportedExpr("expected element node".to_string()));
        };

        let id_prop = Self::extract_id_prop(props);
        let tag_l = tag.as_str();

        match tag_l {
            "text" | "label" | "h1" | "h2" | "h3" | "h4" | "p" | "span" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "lbl");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_label_create({});", obj, parent_expr));
                // Heading defaults before user style overrides.
                match tag_l {
                    "h1" => self.init_lines.push(format!(
                        "lv_obj_set_style_text_font({}, &lv_font_montserrat_32, 0);",
                        obj
                    )),
                    "h2" | "h3" => self.init_lines.push(format!(
                        "lv_obj_set_style_text_font({}, &lv_font_montserrat_24, 0);",
                        obj
                    )),
                    _ => {}
                }
                self.apply_style_props(&obj, props);
                // Label text may come from `text:` / `arg0` prop OR first `AuraNode::Text` child.
                if let Some(AuraPropValue::Expr(expr)) = props.get("text").or_else(|| props.get("arg0")) {
                    self.apply_label_expr(&obj, expr);
                } else if let Some(AuraNode::Text(content)) = children.first() {
                    self.apply_text_content(&obj, content);
                }
                Ok(handle)
            }
            "button" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "btn");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_button_create({});", obj, parent_expr));
                self.init_lines.push(format!(
                    "lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);",
                    obj
                ));
                self.apply_style_props(&obj, props);

                // Wire onclick -> integer event sink.
                if let Some(ev) = aura_events_get_base(events, "onclick") {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    self.uses_click_cb = true;
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_click, LV_EVENT_CLICKED, (void *)(intptr_t){});",
                        obj, self.prefix, enum_ident
                    ));
                    self.init_lines.push(format!("lv_obj_set_user_data({}, ui);", obj));
                }

                // Inner button label: explicit label_id or `<handle>_lbl`.
                let lbl_pref = id_prop
                    .as_deref()
                    .map(|s| format!("{}_lbl", s))
                    .or_else(|| Some(format!("{}_lbl", handle)));
                let lbl_handle = self.alloc_handle(lbl_pref.as_deref(), "blbl");
                let lbl_obj = format!("ui->{}", lbl_handle);
                self.init_lines
                    .push(format!("{} = lv_label_create({});", lbl_obj, obj));
                self.init_lines.push(format!(
                    "lv_obj_set_style_text_color({}, lv_color_hex(0xffffffu), 0);",
                    lbl_obj
                ));
                self.init_lines.push(format!("lv_obj_center({});", lbl_obj));

                if let Some(AuraPropValue::Expr(expr)) = props.get("label").or_else(|| props.get("text")).or_else(|| props.get("arg0")) {
                    self.apply_label_expr(&lbl_obj, expr);
                } else if let Some(AuraNode::Text(content)) = children.first() {
                    self.apply_text_content(&lbl_obj, content);
                } else {
                    for child in children {
                        self.lower_node(child, &obj)?;
                    }
                }
                Ok(handle)
            }
            "progress" | "bar" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "bar");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_bar_create({});", obj, parent_expr));
                let min_v = props
                    .get("min")
                    .and_then(|v| match v {
                        AuraPropValue::Expr(e) => eval_const_int(e),
                        _ => None,
                    })
                    .unwrap_or(0);
                let max_v = props
                    .get("max")
                    .and_then(|v| match v {
                        AuraPropValue::Expr(e) => eval_const_int(e),
                        _ => None,
                    })
                    .unwrap_or(100);
                self.init_lines
                    .push(format!("lv_bar_set_range({}, {}, {});", obj, min_v, max_v));
                self.apply_style_props(&obj, props);
                if let Some(AuraPropValue::Expr(e)) = props.get("indicator") {
                    if let Some(raw) = eval_const_str(e) {
                        if let Some(hex) = parse_color_prop(&raw) {
                            self.init_lines.push(format!(
                                "lv_obj_set_style_bg_color({}, lv_color_hex(0x{:06x}u), LV_PART_INDICATOR);",
                                obj, hex
                            ));
                        }
                    }
                }
                if let Some(AuraPropValue::Expr(val_expr)) = props.get("value") {
                    let mut deps = BTreeSet::new();
                    let val_c = expr_to_c(val_expr, &self.field_set, &mut deps);
                    if deps.is_empty() {
                        self.init_lines
                            .push(format!("lv_bar_set_value({}, (int32_t)({}), LV_ANIM_OFF);", obj, val_c));
                    } else {
                        self.dirty_updates.push(DirtyUpdate {
                            deps,
                            lines: vec![format!(
                                "lv_bar_set_value({}, (int32_t)({}), LV_ANIM_OFF);",
                                obj, val_c
                            )],
                        });
                    }
                }
                Ok(handle)
            }
            "slider" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "sld");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_slider_create({});", obj, parent_expr));
                let min_v = props
                    .get("min")
                    .and_then(|v| match v {
                        AuraPropValue::Expr(e) => eval_const_int(e),
                        _ => None,
                    })
                    .unwrap_or(0);
                let max_v = props
                    .get("max")
                    .and_then(|v| match v {
                        AuraPropValue::Expr(e) => eval_const_int(e),
                        _ => None,
                    })
                    .unwrap_or(100);
                self.init_lines
                    .push(format!("lv_slider_set_range({}, {}, {});", obj, min_v, max_v));
                self.apply_style_props(&obj, props);
                if let Some(AuraPropValue::Expr(val_expr)) = props.get("value") {
                    let mut deps = BTreeSet::new();
                    let val_c = expr_to_c(val_expr, &self.field_set, &mut deps);
                    if deps.is_empty() {
                        self.init_lines.push(format!(
                            "lv_slider_set_value({}, (int32_t)({}), LV_ANIM_OFF);",
                            obj, val_c
                        ));
                    } else {
                        self.dirty_updates.push(DirtyUpdate {
                            deps,
                            lines: vec![format!(
                                "lv_slider_set_value({}, (int32_t)({}), LV_ANIM_OFF);",
                                obj, val_c
                            )],
                        });
                    }
                }
                if let Some(ev) = aura_events_get_base(events, "onchange") {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    self.uses_slider_cb = true;
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_slider, LV_EVENT_VALUE_CHANGED, (void *)(intptr_t){});",
                        obj, self.prefix, enum_ident
                    ));
                    self.init_lines.push(format!("lv_obj_set_user_data({}, ui);", obj));
                }
                Ok(handle)
            }
            "switch" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "sw");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_switch_create({});", obj, parent_expr));
                self.apply_style_props(&obj, props);
                if let Some(AuraPropValue::Expr(chk_expr)) =
                    props.get("checked").or_else(|| props.get("value"))
                {
                    let mut deps = BTreeSet::new();
                    let cond_c = expr_to_c(chk_expr, &self.field_set, &mut deps);
                    let lines = vec![
                        format!("if ({}) {{", cond_c),
                        format!("    lv_obj_add_state({}, LV_STATE_CHECKED);", obj),
                        "} else {".to_string(),
                        format!("    lv_obj_remove_state({}, LV_STATE_CHECKED);", obj),
                        "}".to_string(),
                    ];
                    if deps.is_empty() {
                        self.init_lines.extend(lines);
                    } else {
                        self.dirty_updates.push(DirtyUpdate { deps, lines });
                    }
                }
                if let Some(ev) = aura_events_get_base(events, "onchange") {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    self.uses_switch_cb = true;
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_switch, LV_EVENT_VALUE_CHANGED, (void *)(intptr_t){});",
                        obj, self.prefix, enum_ident
                    ));
                    self.init_lines.push(format!("lv_obj_set_user_data({}, ui);", obj));
                }
                Ok(handle)
            }
            // Containers: screen, col, row, card, center, box, div, container
            _ => {
                let fallback = if as_screen || tag_l == "screen" {
                    "scr"
                } else {
                    tag_l
                };
                let handle = self.alloc_handle(id_prop.as_deref(), fallback);
                let obj = format!("ui->{}", handle);
                let actual_parent = if as_screen || tag_l == "screen" {
                    "NULL"
                } else {
                    parent_expr
                };
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, actual_parent));
                if !as_screen && tag_l != "screen" {
                    self.init_lines
                        .push(format!("lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                } else {
                    self.init_lines.push(format!(
                        "lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);",
                        obj
                    ));
                }

                // Semantic defaults per container tag (overrideable by `style:` props).
                match tag_l {
                    "col" | "column" => {
                        self.init_lines
                            .push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_COLUMN);", obj));
                    }
                    "row" => {
                        self.init_lines
                            .push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_ROW);", obj));
                        self.init_lines
                            .push(format!("lv_obj_set_style_pad_all({}, 0, 0);", obj));
                        self.init_lines
                            .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_TRANSP, 0);", obj));
                        self.init_lines
                            .push(format!("lv_obj_set_style_border_width({}, 0, 0);", obj));
                    }
                    "center" => {
                        self.init_lines.push(format!("lv_obj_center({});", obj));
                        self.init_lines
                            .push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_COLUMN);", obj));
                        self.init_lines.push(format!(
                            "lv_obj_set_flex_align({}, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);",
                            obj
                        ));
                    }
                    "card" => {
                        self.init_lines
                            .push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_COLUMN);", obj));
                    }
                    _ => {}
                }

                self.apply_style_props(&obj, props);

                // Direct shorthand numeric props (`gap`, `w`, `h`, `pad`, `radius`).
                if let Some(AuraPropValue::Expr(e)) = props.get("gap") {
                    if let Some(px) = eval_const_int(e) {
                        self.init_lines
                            .push(format!("lv_obj_set_style_pad_gap({}, {}, 0);", obj, px));
                    }
                }
                if let Some(AuraPropValue::Expr(e)) = props.get("w") {
                    if let Some(px) = eval_const_int(e) {
                        self.init_lines.push(format!("lv_obj_set_width({}, {});", obj, px));
                    }
                }
                if let Some(AuraPropValue::Expr(e)) = props.get("h") {
                    if let Some(px) = eval_const_int(e) {
                        self.init_lines.push(format!("lv_obj_set_height({}, {});", obj, px));
                    }
                }

                for child in children {
                    self.lower_node(child, &obj)?;
                }
                Ok(handle)
            }
        }
    }

    fn apply_text_content(&mut self, obj: &str, content: &AuraTextContent) {
        match content {
            AuraTextContent::Literal(s) => {
                self.init_lines
                    .push(format!("lv_label_set_text({}, {});", obj, c_str_lit(s)));
            }
            AuraTextContent::Interpolated { template, .. } => {
                let mut deps = BTreeSet::new();
                let (fmt_lit, args) =
                    interpolated_to_fmt(template, &self.field_set, &self.field_types, &mut deps);
                let call = if args.is_empty() {
                    format!("lv_label_set_text({}, {});", obj, fmt_lit)
                } else {
                    format!(
                        "lv_label_set_text_fmt({}, {}, {});",
                        obj,
                        fmt_lit,
                        args.join(", ")
                    )
                };
                if deps.is_empty() {
                    self.init_lines.push(call);
                } else {
                    self.dirty_updates.push(DirtyUpdate {
                        deps,
                        lines: vec![call],
                    });
                }
            }
        }
    }

    fn apply_label_expr(&mut self, obj: &str, expr: &Expr) {
        if let Some(s) = eval_const_str(expr) {
            self.init_lines
                .push(format!("lv_label_set_text({}, {});", obj, c_str_lit(&s)));
            return;
        }
        if let Expr::FStr(fstr) = expr {
            let mut deps = BTreeSet::new();
            let (fmt_lit, args) = fstr_to_fmt(fstr, &self.field_set, &self.field_types, &mut deps);
            let call = if args.is_empty() {
                format!("lv_label_set_text({}, {});", obj, fmt_lit)
            } else {
                format!(
                    "lv_label_set_text_fmt({}, {}, {});",
                    obj,
                    fmt_lit,
                    args.join(", ")
                )
            };
            if deps.is_empty() {
                self.init_lines.push(call);
            } else {
                self.dirty_updates.push(DirtyUpdate {
                    deps,
                    lines: vec![call],
                });
            }
            return;
        }
        let mut deps = BTreeSet::new();
        let c_expr = expr_to_c(expr, &self.field_set, &mut deps);
        let call = format!("lv_label_set_text({}, {});", obj, c_expr);
        if deps.is_empty() {
            self.init_lines.push(call);
        } else {
            self.dirty_updates.push(DirtyUpdate {
                deps,
                lines: vec![call],
            });
        }
    }

    fn apply_style_props(&mut self, obj: &str, props: &HashMap<String, AuraPropValue>) {
        // Process in deterministic key order (`style`, `class`).
        for key in ["style", "class"] {
            if let Some(val) = props.get(key) {
                match val {
                    AuraPropValue::Expr(expr) => self.apply_style_expr(obj, expr),
                    AuraPropValue::StyleBinding(bindings) => {
                        for b in bindings {
                            let mut deps = BTreeSet::new();
                            let cond_c = expr_to_c(&b.condition, &self.field_set, &mut deps);
                            let then_stmts = style_str_to_lvgl_stmts(obj, &b.style_name);
                            if !then_stmts.is_empty() {
                                let mut lines = Vec::new();
                                lines.push(format!("if ({}) {{", cond_c));
                                for s in then_stmts {
                                    lines.push(format!("    {}", s));
                                }
                                lines.push("}".to_string());
                                self.dirty_updates.push(DirtyUpdate { deps, lines });
                            }
                        }
                    }
                }
            }
        }
    }

    fn apply_style_expr(&mut self, obj: &str, expr: &Expr) {
        match expr {
            Expr::Str(s) | Expr::CStr(s) => {
                let stmts = style_str_to_lvgl_stmts(obj, s.as_str());
                self.init_lines.extend(stmts);
            }
            Expr::Array(items) => {
                for item in items {
                    self.apply_style_expr(obj, item);
                }
            }
            Expr::If(if_expr) => {
                let mut deps = BTreeSet::new();
                let mut lines = Vec::new();
                for (idx, branch) in if_expr.branches.iter().enumerate() {
                    let cond_c = expr_to_c(&branch.cond, &self.field_set, &mut deps);
                    let kw = if idx == 0 { "if" } else { "} else if" };
                    lines.push(format!("{} ({}) {{", kw, cond_c));
                    if let Some(body_expr) = body_last_expr(&branch.body) {
                        if let Some(s) = eval_const_str(body_expr) {
                            for st in style_str_to_lvgl_stmts(obj, &s) {
                                lines.push(format!("    {}", st));
                            }
                        }
                    }
                }
                if let Some(else_body) = &if_expr.else_ {
                    lines.push("} else {".to_string());
                    if let Some(body_expr) = body_last_expr(else_body) {
                        if let Some(s) = eval_const_str(body_expr) {
                            for st in style_str_to_lvgl_stmts(obj, &s) {
                                lines.push(format!("    {}", st));
                            }
                        }
                    }
                }
                if !lines.is_empty() {
                    lines.push("}".to_string());
                    if deps.is_empty() {
                        self.init_lines.extend(lines);
                    } else {
                        self.dirty_updates.push(DirtyUpdate { deps, lines });
                    }
                }
            }
            _ => {}
        }
    }

    fn dirty_mask_expr(&self, deps: &BTreeSet<String>) -> String {
        let mut parts = Vec::new();
        for d in deps {
            parts.push(format!(
                "{}_DIRTY_{}",
                self.upper_prefix,
                to_upper_snake(d)
            ));
        }
        if parts.is_empty() {
            format!("{}_DIRTY_ALL", self.upper_prefix)
        } else {
            parts.join(" | ")
        }
    }

    fn emit_header(&self) -> String {
        let guard = format!("{}_GEN_H", self.upper_prefix);
        let mut out = String::new();
        out.push_str("/* AUTO-GENERATED by a2lvgl (auto-ui-compiler M-05) -- DO NOT EDIT. */\n");
        out.push_str(&format!("#ifndef {}\n#define {}\n\n", guard, guard));
        out.push_str("#include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n#include \"lvgl.h\"\n\n");

        // 1. Integer event enum.
        out.push_str("typedef enum {\n");
        out.push_str(&format!("    {}_EVT_NONE = 0", self.upper_prefix));
        for (_, enum_ident, id) in &self.events {
            out.push_str(&format!(",\n    {} = {}", enum_ident, id));
        }
        out.push_str(&format!("\n}} {}Event;\n\n", self.struct_name));

        // 2. Compile-time DIRTY_* bitmask constants.
        for (raw, _, _, _, bit) in &self.fields {
            out.push_str(&format!(
                "#define {}_DIRTY_{} (1u << {}u)\n",
                self.upper_prefix,
                to_upper_snake(raw),
                bit
            ));
        }
        let all_mask = if self.fields.is_empty() {
            "1u".to_string()
        } else if self.fields.len() >= 32 {
            "0xffffffffu".to_string()
        } else {
            format!("((1u << {}u) - 1u)", self.fields.len())
        };
        out.push_str(&format!(
            "#define {}_DIRTY_ALL {}\n\n",
            self.upper_prefix, all_mask
        ));

        // 3. Event sink callback typedef.
        out.push_str(&format!(
            "typedef void (*{}EventSink)(int32_t event_id, int32_t arg, void *ctx);\n\n",
            self.struct_name
        ));

        // 4. Model struct.
        out.push_str("typedef struct {\n");
        if self.fields.is_empty() {
            out.push_str("    int32_t _unused;\n");
        } else {
            for (_, c_name, ty, _, _) in &self.fields {
                out.push_str(&format!("    {} {};\n", c_field_type(ty), c_name));
            }
        }
        out.push_str(&format!("}} {}Model;\n\n", self.struct_name));

        // 5. Static LVGL handle struct (zero-rebuild widget tree).
        out.push_str("typedef struct {\n");
        out.push_str(&format!("    {}EventSink emit_event;\n", self.struct_name));
        out.push_str("    void *emit_ctx;\n");
        out.push_str("    uint32_t dirty_applies;\n");
        for h in &self.handles {
            out.push_str(&format!("    lv_obj_t *{};\n", h));
        }
        out.push_str(&format!("}} {}Ui;\n\n", self.struct_name));

        // 6. Entrypoints.
        out.push_str(&format!(
            "void {}_model_defaults({}Model *m);\n",
            self.prefix, self.struct_name
        ));
        out.push_str(&format!(
            "void {}_init({}Ui *ui, {}EventSink emit_event, void *emit_ctx);\n",
            self.prefix, self.struct_name, self.struct_name
        ));
        out.push_str(&format!(
            "uint32_t {}_apply_dirty({}Ui *ui, const {}Model *m, uint32_t mask);\n\n",
            self.prefix, self.struct_name, self.struct_name
        ));
        out.push_str(&format!("#endif /* {} */\n", guard));
        out
    }

    fn emit_source(&self, header_include: &str) -> String {
        let mut out = String::new();
        out.push_str("/* AUTO-GENERATED by a2lvgl (auto-ui-compiler M-05) -- DO NOT EDIT. */\n");
        out.push_str(&format!("#include \"{}\"\n\n", header_include));
        out.push_str(&self.emit_source_body());
        out
    }

    fn emit_source_body(&self) -> String {
        let mut out = String::new();

        // 1. Minimal static LVGL callbacks (emitted only when referenced so -Werror stays clean).
        if self.uses_click_cb {
            out.push_str(&format!(
                "static void {}_on_click(lv_event_t *e)\n{{\n",
                self.prefix
            ));
            out.push_str("    lv_obj_t *target = lv_event_get_target_obj(e);\n");
            out.push_str(&format!(
                "    {}Ui *ui = ({}Ui *)lv_obj_get_user_data(target);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str("    int32_t evt = (int32_t)(intptr_t)lv_event_get_user_data(e);\n");
            out.push_str("    if (ui && ui->emit_event) { ui->emit_event(evt, 0, ui->emit_ctx); }\n");
            out.push_str("}\n\n");
        }
        if self.uses_slider_cb {
            out.push_str(&format!(
                "static void {}_on_slider(lv_event_t *e)\n{{\n",
                self.prefix
            ));
            out.push_str("    lv_obj_t *target = lv_event_get_target_obj(e);\n");
            out.push_str(&format!(
                "    {}Ui *ui = ({}Ui *)lv_obj_get_user_data(target);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str("    int32_t evt = (int32_t)(intptr_t)lv_event_get_user_data(e);\n");
            out.push_str("    int32_t val = lv_slider_get_value(target);\n");
            out.push_str("    if (ui && ui->emit_event) { ui->emit_event(evt, val, ui->emit_ctx); }\n");
            out.push_str("}\n\n");
        }
        if self.uses_switch_cb {
            out.push_str(&format!(
                "static void {}_on_switch(lv_event_t *e)\n{{\n",
                self.prefix
            ));
            out.push_str("    lv_obj_t *target = lv_event_get_target_obj(e);\n");
            out.push_str(&format!(
                "    {}Ui *ui = ({}Ui *)lv_obj_get_user_data(target);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str("    int32_t evt = (int32_t)(intptr_t)lv_event_get_user_data(e);\n");
            out.push_str("    int32_t val = lv_obj_has_state(target, LV_STATE_CHECKED) ? 1 : 0;\n");
            out.push_str("    if (ui && ui->emit_event) { ui->emit_event(evt, val, ui->emit_ctx); }\n");
            out.push_str("}\n\n");
        }

        // 2. `<prefix>_model_defaults`
        out.push_str(&format!(
            "void {}_model_defaults({}Model *m)\n{{\n",
            self.prefix, self.struct_name
        ));
        if self.fields.is_empty() {
            out.push_str("    m->_unused = 0;\n");
        } else {
            for (_, c_name, _, init_c, _) in &self.fields {
                out.push_str(&format!("    m->{} = {};\n", c_name, init_c));
            }
        }
        out.push_str("}\n\n");

        // 3. `<prefix>_init` (builds the entire static widget tree once)
        out.push_str(&format!(
            "void {}_init({}Ui *ui, {}EventSink emit_event, void *emit_ctx)\n{{\n",
            self.prefix, self.struct_name, self.struct_name
        ));
        out.push_str("    ui->emit_event = emit_event;\n");
        out.push_str("    ui->emit_ctx = emit_ctx;\n");
        out.push_str("    ui->dirty_applies = 0;\n");
        for line in &self.init_lines {
            out.push_str("    ");
            out.push_str(line);
            out.push('\n');
        }
        out.push_str("}\n\n");

        // 4. `<prefix>_apply_dirty` (groups updates by exact dependency mask)
        out.push_str(&format!(
            "uint32_t {}_apply_dirty({}Ui *ui, const {}Model *m, uint32_t mask)\n{{\n",
            self.prefix, self.struct_name, self.struct_name
        ));
        out.push_str("    (void)m;\n");
        out.push_str("    if (!mask) { return 0; }\n");
        out.push_str("    ++ui->dirty_applies;\n");

        // Group dirty updates with identical dependency masks for compact generated C.
        let mut grouped: BTreeMap<String, Vec<&DirtyUpdate>> = BTreeMap::new();
        for u in &self.dirty_updates {
            let mask_expr = self.dirty_mask_expr(&u.deps);
            grouped.entry(mask_expr).or_default().push(u);
        }
        for (mask_expr, updates) in grouped {
            out.push_str(&format!("    if (mask & ({})) {{\n", mask_expr));
            for u in updates {
                for line in &u.lines {
                    out.push_str("        ");
                    out.push_str(line);
                    out.push('\n');
                }
            }
            out.push_str("    }\n");
        }

        // Screen switch dispatch (if multi-screen).
        if !self.screen_switches.is_empty() {
            let mut scr_deps = BTreeSet::new();
            for sw in &self.screen_switches {
                scr_deps.extend(sw.deps.iter().cloned());
            }
            let mask_expr = self.dirty_mask_expr(&scr_deps);
            out.push_str(&format!("    if (mask & ({})) {{\n", mask_expr));
            for (idx, sw) in self.screen_switches.iter().enumerate() {
                let is_fallback = sw.cond_c == "true" && idx + 1 == self.screen_switches.len();
                if idx == 0 {
                    out.push_str(&format!("        if ({}) {{\n", sw.cond_c));
                } else if is_fallback {
                    out.push_str("        } else {\n");
                } else {
                    out.push_str(&format!("        }} else if ({}) {{\n", sw.cond_c));
                }
                out.push_str(&format!("            lv_screen_load(ui->{});\n", sw.screen_field));
            }
            out.push_str("        }\n");
            out.push_str("    }\n");
        }

        out.push_str("    return mask;\n");
        out.push_str("}\n");
        out
    }
}
