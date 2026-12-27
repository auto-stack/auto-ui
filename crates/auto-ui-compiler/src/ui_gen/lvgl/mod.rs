//! LVGL v9 C11 Backend Generator (`a2lvgl`, M-05).
//!
//! Compiles an AURA `AuraWidget` into portable, freestanding C11 targeting LVGL v9:
//! - **Static zero-rebuild widget tree**: every `lv_obj_t *` handle (and chart series
//!   `lv_chart_series_t *`) is stored in a fixed `struct <Name>Ui` (named from `id:`
//!   props when present, else deterministic `n0..nK`). State updates never destroy or
//!   re-allocate LVGL objects.
//! - **Compile-time `DIRTY_*` bitmask**: each `model` field maps to a bit in
//!   `uint32_t mask`. Dynamic labels, bars/sliders/switches/checkboxes/arcs/dropdowns/
//!   rollers/inputs/tabviews/tables/calendars/charts/radios/accordions/modals,
//!   conditional styles (e.g. dark/light theme), visibility toggles, and multi-screen
//!   loads are emitted into `<prefix>_apply_dirty()` guarded by the exact bits of the
//!   fields they read.
//! - **Integer event bridge**: `msg { ... }` variants compile to a sequential integer
//!   enum (`1..=N`). Widget callbacks (`onclick`, `onchange`, `onsubmit`, `ontoggle`)
//!   invoke a lightweight event sink `(int32_t event_id, int32_t arg, void *ctx)`
//!   suitable for enqueuing directly into an RTOS bounded FIFO (e.g. `core/app_shell.at`).
//! - **Freestanding C11 clean**: generated `.h` / `.c` include only `<stdbool.h>`,
//!   `<stddef.h>`, `<stdint.h>`, and `"lvgl.h"` (zero `stdio.h`, `stdlib.h`, or
//!   FreeRTOS headers), passing `-std=c11 -ffreestanding -Wall -Werror` on Host GCC,
//!   Xtensa ESP32-S3 GCC, and RISC-V ESP32-P4/C6 GCC.

pub mod expr;
pub mod style;
pub mod widgets;

use self::expr::{
    body_last_expr, c_field_type, c_ident, c_str_lit, cond_str_to_c, eval_const_int,
    eval_const_str, expr_to_c, fstr_to_fmt, interpolated_to_fmt, to_lower_snake, to_upper_snake,
};
use self::style::{parse_color_prop, style_str_to_lvgl_stmts};
use self::widgets::{
    badge_variant_colors, chart_type_enum, icon_name_to_lv_symbol, normalize_lvgl_options,
};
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

/// Context passed down from a `radio-group` / `toggle-group` to its child items.
#[derive(Clone)]
struct GroupCtx {
    val_c: String,
    val_deps: BTreeSet<String>,
    event_enum: Option<String>,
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
    /// Static `lv_chart_series_t *` series fields inside `<Name>Ui`.
    chart_series: Vec<String>,
    used_handles: HashSet<String>,
    next_auto_id: usize,
    /// File-scope static `const int32_t` grid descriptor arrays (`name`, `elements`).
    static_decls: Vec<String>,
    /// File-scope static event+arg pairs (`.rodata`) for clicks with integer arguments.
    evt_pairs: Vec<(String, i32)>,
    /// Init statements executed once inside `<prefix>_init`.
    init_lines: Vec<String>,
    /// Dirty-bitmask-guarded updates executed inside `<prefix>_apply_dirty`.
    dirty_updates: Vec<DirtyUpdate>,
    /// Top-level screen switch branches (if multi-screen).
    screen_switches: Vec<ScreenSwitch>,
    /// Active radio-group / toggle-group context stack.
    group_ctx: Option<GroupCtx>,
    /// Callback usage flags (only emit used static callbacks so -Wall -Werror stays clean).
    uses_click_cb: bool,
    uses_click_arg_cb: bool,
    uses_slider_cb: bool,
    uses_checked_cb: bool,
    uses_dropdown_cb: bool,
    uses_roller_cb: bool,
    uses_tabview_cb: bool,
    uses_arc_cb: bool,
    uses_textarea_cb: bool,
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
            chart_series: Vec::new(),
            used_handles: HashSet::new(),
            next_auto_id: 0,
            static_decls: Vec::new(),
            evt_pairs: Vec::new(),
            init_lines: Vec::new(),
            dirty_updates: Vec::new(),
            screen_switches: Vec::new(),
            group_ctx: None,
            uses_click_cb: false,
            uses_click_arg_cb: false,
            uses_slider_cb: false,
            uses_checked_cb: false,
            uses_dropdown_cb: false,
            uses_roller_cb: false,
            uses_tabview_cb: false,
            uses_arc_cb: false,
            uses_textarea_cb: false,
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
        let clean_fb = c_ident(fallback_prefix);
        loop {
            let cand = format!("{}_{}", clean_fb, self.next_auto_id);
            self.next_auto_id += 1;
            if !self.used_handles.contains(&cand) {
                self.used_handles.insert(cand.clone());
                self.handles.push(cand.clone());
                return cand;
            }
        }
    }

    fn alloc_chart_series(&mut self, base_handle: &str) -> String {
        let mut cand = format!("{}_ser", base_handle);
        while self.used_handles.contains(&cand) {
            cand = format!("{}_ser_{}", base_handle, self.next_auto_id);
            self.next_auto_id += 1;
        }
        self.used_handles.insert(cand.clone());
        self.chart_series.push(cand.clone());
        cand
    }

    fn alloc_evt_pair(&mut self, enum_ident: String, arg: i32) -> usize {
        self.uses_click_arg_cb = true;
        let idx = self.evt_pairs.len();
        self.evt_pairs.push((enum_ident, arg));
        idx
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
        let next_id = (self.events.len() as i32) + 1;
        let enum_ident = format!("{}_EVT_{}", self.upper_prefix, to_upper_snake(stripped));
        self.event_map
            .insert(stripped.to_string(), enum_ident.clone());
        self.events
            .push((stripped.to_string(), enum_ident.clone(), next_id));
        enum_ident
    }

    fn extract_str_prop(props: &HashMap<String, AuraPropValue>, key: &str) -> Option<String> {
        match props.get(key) {
            Some(AuraPropValue::Expr(e)) => eval_const_str(e),
            _ => None,
        }
    }

    fn extract_int_prop(props: &HashMap<String, AuraPropValue>, key: &str) -> Option<i32> {
        match props.get(key) {
            Some(AuraPropValue::Expr(e)) => eval_const_int(e),
            _ => None,
        }
    }

    fn extract_bool_prop(props: &HashMap<String, AuraPropValue>, key: &str) -> Option<bool> {
        match props.get(key) {
            Some(AuraPropValue::Expr(Expr::Bool(b))) => Some(*b),
            _ => None,
        }
    }

    fn extract_id_prop(props: &HashMap<String, AuraPropValue>) -> Option<String> {
        Self::extract_str_prop(props, "id")
    }

    fn lower_root(&mut self, root: &AuraNode) -> GenResult<()> {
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
                self.init_lines
                    .push(format!("lv_screen_load(ui->{});", handle));
                return Ok(());
            }
        }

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
        let tag_l = tag.to_ascii_lowercase();

        match tag_l.as_str() {
            // ======================== Text / Headings ========================
            "text" | "label" | "h1" | "h2" | "h3" | "h4" | "p" | "span" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "lbl");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_label_create({});", obj, parent_expr));
                match tag_l.as_str() {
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
                if let Some(AuraPropValue::Expr(expr)) =
                    props.get("text").or_else(|| props.get("arg0"))
                {
                    self.apply_label_expr(&obj, expr);
                } else if let Some(AuraNode::Text(content)) = children.first() {
                    self.apply_text_content(&obj, content);
                }
                Ok(handle)
            }

            // ======================== Icon (LV_SYMBOL_*) ========================
            "icon" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "ico");
                let obj = format!("ui->{}", handle);
                let name = Self::extract_str_prop(props, "name")
                    .or_else(|| Self::extract_str_prop(props, "arg0"))
                    .unwrap_or_else(|| "bullet".to_string());
                let sym = icon_name_to_lv_symbol(&name);
                self.init_lines
                    .push(format!("{} = lv_label_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_label_set_text({}, {});", obj, sym));
                if let Some(sz) = Self::extract_int_prop(props, "size") {
                    let font = if sz >= 28 {
                        "&lv_font_montserrat_32"
                    } else if sz >= 20 {
                        "&lv_font_montserrat_24"
                    } else if sz >= 16 {
                        "&lv_font_montserrat_16"
                    } else {
                        "&lv_font_montserrat_14"
                    };
                    self.init_lines
                        .push(format!("lv_obj_set_style_text_font({}, {}, 0);", obj, font));
                }
                self.apply_style_props(&obj, props);
                Ok(handle)
            }

            // ======================== Button ========================
            "button" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "btn");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_button_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);", obj));
                self.apply_style_props(&obj, props);

                if let Some(ev) = aura_events_get_base(events, "onclick") {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    if let Some(arg_val) = Self::extract_int_prop(props, "arg") {
                        let pair_idx = self.alloc_evt_pair(enum_ident, arg_val);
                        self.init_lines.push(format!(
                            "lv_obj_add_event_cb({}, {}_on_click_arg, LV_EVENT_CLICKED, (void *)&{}_evt_pairs[{}]);",
                            obj, self.prefix, self.prefix, pair_idx
                        ));
                    } else {
                        self.uses_click_cb = true;
                        self.init_lines.push(format!(
                            "lv_obj_add_event_cb({}, {}_on_click, LV_EVENT_CLICKED, (void *)(intptr_t){});",
                            obj, self.prefix, enum_ident
                        ));
                    }
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", obj));
                }

                let lbl_pref = Some(format!("{}_lbl", handle));
                let lbl_handle = self.alloc_handle(lbl_pref.as_deref(), "blbl");
                let lbl_obj = format!("ui->{}", lbl_handle);
                self.init_lines
                    .push(format!("{} = lv_label_create({});", lbl_obj, obj));
                self.init_lines.push(format!(
                    "lv_obj_set_style_text_color({}, lv_color_hex(0xffffffu), 0);",
                    lbl_obj
                ));
                self.init_lines.push(format!("lv_obj_center({});", lbl_obj));

                if let Some(AuraPropValue::Expr(expr)) = props
                    .get("label")
                    .or_else(|| props.get("text"))
                    .or_else(|| props.get("arg0"))
                {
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

            // ======================== Checkbox ========================
            "checkbox" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "chk");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_checkbox_create({});", obj, parent_expr));
                let label = Self::extract_str_prop(props, "label")
                    .or_else(|| Self::extract_str_prop(props, "text"))
                    .or_else(|| Self::extract_str_prop(props, "arg0"))
                    .unwrap_or_default();
                if !label.is_empty() {
                    self.init_lines.push(format!(
                        "lv_checkbox_set_text({}, {});",
                        obj,
                        c_str_lit(&label)
                    ));
                }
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
                if let Some(ev) = aura_events_get_base(events, "onchange")
                    .or_else(|| aura_events_get_base(events, "onclick"))
                {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    self.uses_checked_cb = true;
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_checked, LV_EVENT_VALUE_CHANGED, (void *)(intptr_t){});",
                        obj, self.prefix, enum_ident
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", obj));
                }
                Ok(handle)
            }

            // ======================== Input / Textarea ========================
            "input" | "textarea" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "ta");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_textarea_create({});", obj, parent_expr));
                if tag_l == "input" {
                    self.init_lines
                        .push(format!("lv_textarea_set_one_line({}, true);", obj));
                }
                if let Some(ph) = Self::extract_str_prop(props, "placeholder") {
                    self.init_lines.push(format!(
                        "lv_textarea_set_placeholder_text({}, {});",
                        obj,
                        c_str_lit(&ph)
                    ));
                }
                if Self::extract_bool_prop(props, "password") == Some(true)
                    || Self::extract_str_prop(props, "type").as_deref() == Some("password")
                {
                    self.init_lines
                        .push(format!("lv_textarea_set_password_mode({}, true);", obj));
                }
                if let Some(max_len) = Self::extract_int_prop(props, "max_len") {
                    if max_len > 0 {
                        self.init_lines.push(format!(
                            "lv_textarea_set_max_length({}, {}u);",
                            obj, max_len
                        ));
                    }
                }
                self.apply_style_props(&obj, props);
                if let Some(AuraPropValue::Expr(val_expr)) =
                    props.get("value").or_else(|| props.get("text"))
                {
                    if let Some(s) = eval_const_str(val_expr) {
                        self.init_lines.push(format!(
                            "lv_textarea_set_text({}, {});",
                            obj,
                            c_str_lit(&s)
                        ));
                    } else {
                        let mut deps = BTreeSet::new();
                        let val_c = expr_to_c(val_expr, &self.field_set, &mut deps);
                        let call = format!(
                            "lv_textarea_set_text({0}, ({1}) ? ({1}) : \"\");",
                            obj, val_c
                        );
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
                if let Some(ev) = aura_events_get_base(events, "onchange") {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    self.uses_textarea_cb = true;
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_textarea, LV_EVENT_VALUE_CHANGED, (void *)(intptr_t){});",
                        obj, self.prefix, enum_ident
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", obj));
                }
                if let Some(ev) = aura_events_get_base(events, "onsubmit") {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    self.uses_textarea_cb = true;
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_textarea, LV_EVENT_READY, (void *)(intptr_t){});",
                        obj, self.prefix, enum_ident
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", obj));
                }
                Ok(handle)
            }

            // ======================== Select / Dropdown ========================
            "select" | "dropdown" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "dd");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_dropdown_create({});", obj, parent_expr));
                let opts = self.collect_options(props, children);
                if !opts.is_empty() {
                    self.init_lines.push(format!(
                        "lv_dropdown_set_options({}, {});",
                        obj,
                        c_str_lit(&opts)
                    ));
                }
                self.apply_style_props(&obj, props);
                if let Some(AuraPropValue::Expr(val_expr)) =
                    props.get("value").or_else(|| props.get("selected"))
                {
                    let mut deps = BTreeSet::new();
                    let val_c = expr_to_c(val_expr, &self.field_set, &mut deps);
                    let call = format!(
                        "lv_dropdown_set_selected({}, (uint32_t)({}));",
                        obj, val_c
                    );
                    if deps.is_empty() {
                        self.init_lines.push(call);
                    } else {
                        self.dirty_updates.push(DirtyUpdate {
                            deps,
                            lines: vec![call],
                        });
                    }
                }
                if let Some(ev) = aura_events_get_base(events, "onchange") {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    self.uses_dropdown_cb = true;
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_dropdown, LV_EVENT_VALUE_CHANGED, (void *)(intptr_t){});",
                        obj, self.prefix, enum_ident
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", obj));
                }
                Ok(handle)
            }

            // ======================== Roller ========================
            "roller" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "rol");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_roller_create({});", obj, parent_expr));
                let opts = self.collect_options(props, children);
                let mode = if Self::extract_bool_prop(props, "infinite") == Some(true) {
                    "LV_ROLLER_MODE_INFINITE"
                } else {
                    "LV_ROLLER_MODE_NORMAL"
                };
                if !opts.is_empty() {
                    self.init_lines.push(format!(
                        "lv_roller_set_options({}, {}, {});",
                        obj,
                        c_str_lit(&opts),
                        mode
                    ));
                }
                if let Some(rows) = Self::extract_int_prop(props, "rows") {
                    if rows > 0 {
                        self.init_lines.push(format!(
                            "lv_roller_set_visible_row_count({}, {}u);",
                            obj, rows
                        ));
                    }
                }
                self.apply_style_props(&obj, props);
                if let Some(AuraPropValue::Expr(val_expr)) =
                    props.get("value").or_else(|| props.get("selected"))
                {
                    let mut deps = BTreeSet::new();
                    let val_c = expr_to_c(val_expr, &self.field_set, &mut deps);
                    let call = format!(
                        "lv_roller_set_selected({}, (uint32_t)({}), LV_ANIM_OFF);",
                        obj, val_c
                    );
                    if deps.is_empty() {
                        self.init_lines.push(call);
                    } else {
                        self.dirty_updates.push(DirtyUpdate {
                            deps,
                            lines: vec![call],
                        });
                    }
                }
                if let Some(ev) = aura_events_get_base(events, "onchange") {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    self.uses_roller_cb = true;
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_roller, LV_EVENT_VALUE_CHANGED, (void *)(intptr_t){});",
                        obj, self.prefix, enum_ident
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", obj));
                }
                Ok(handle)
            }

            // ======================== Tabs (lv_tabview) ========================
            "tabs" | "tabview" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "tv");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_tabview_create({});", obj, parent_expr));
                if let Some(bar_sz) = Self::extract_int_prop(props, "bar_size") {
                    self.init_lines
                        .push(format!("lv_tabview_set_tab_bar_size({}, {});", obj, bar_sz));
                }
                self.apply_style_props(&obj, props);
                for (tab_idx, child) in children.iter().enumerate() {
                    if let AuraNode::Element {
                        tag: ctag,
                        props: cprops,
                        children: cchildren,
                        ..
                    } = child
                    {
                        let ct = ctag.to_ascii_lowercase();
                        if matches!(ct.as_str(), "tab" | "tabscontent" | "tab-page") {
                            let title = Self::extract_str_prop(cprops, "title")
                                .or_else(|| Self::extract_str_prop(cprops, "label"))
                                .or_else(|| Self::extract_str_prop(cprops, "arg0"))
                                .unwrap_or_else(|| format!("Tab {}", tab_idx + 1));
                            let tab_id = Self::extract_id_prop(cprops);
                            let page_handle = self.alloc_handle(tab_id.as_deref(), "tab");
                            let page_obj = format!("ui->{}", page_handle);
                            self.init_lines.push(format!(
                                "{} = lv_tabview_add_tab({}, {});",
                                page_obj,
                                obj,
                                c_str_lit(&title)
                            ));
                            self.init_lines.push(format!(
                                "lv_obj_set_flex_flow({}, LV_FLEX_FLOW_COLUMN);",
                                page_obj
                            ));
                            self.apply_style_props(&page_obj, cprops);
                            for gc in cchildren {
                                self.lower_node(gc, &page_obj)?;
                            }
                            continue;
                        }
                    }
                    self.lower_node(child, &obj)?;
                }
                if let Some(AuraPropValue::Expr(val_expr)) =
                    props.get("value").or_else(|| props.get("active"))
                {
                    let mut deps = BTreeSet::new();
                    let val_c = expr_to_c(val_expr, &self.field_set, &mut deps);
                    let call = format!(
                        "lv_tabview_set_active({}, (uint32_t)({}), LV_ANIM_OFF);",
                        obj, val_c
                    );
                    if deps.is_empty() {
                        self.init_lines.push(call);
                    } else {
                        self.dirty_updates.push(DirtyUpdate {
                            deps,
                            lines: vec![call],
                        });
                    }
                }
                if let Some(ev) = aura_events_get_base(events, "onchange") {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    self.uses_tabview_cb = true;
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_tabview, LV_EVENT_VALUE_CHANGED, (void *)(intptr_t){});",
                        obj, self.prefix, enum_ident
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", obj));
                }
                Ok(handle)
            }

            // ======================== List & List Items ========================
            "list" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "list");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_list_create({});", obj, parent_expr));
                self.apply_style_props(&obj, props);
                for child in children {
                    if let AuraNode::Element {
                        tag: ctag,
                        props: cprops,
                        events: cevents,
                        children: cchildren,
                        ..
                    } = child
                    {
                        let ct = ctag.to_ascii_lowercase();
                        if ct == "list-header" || ct == "listheader" {
                            let txt = Self::extract_str_prop(cprops, "text")
                                .or_else(|| Self::extract_str_prop(cprops, "label"))
                                .or_else(|| Self::extract_str_prop(cprops, "arg0"))
                                .unwrap_or_default();
                            let h = self.alloc_handle(Self::extract_id_prop(cprops).as_deref(), "lhdr");
                            self.init_lines.push(format!(
                                "ui->{} = lv_list_add_text({}, {});",
                                h,
                                obj,
                                c_str_lit(&txt)
                            ));
                            continue;
                        }
                        if ct == "list-item" || ct == "listitem" {
                            let txt = Self::extract_str_prop(cprops, "text")
                                .or_else(|| Self::extract_str_prop(cprops, "label"))
                                .or_else(|| Self::extract_str_prop(cprops, "arg0"))
                                .or_else(|| {
                                    cchildren.first().and_then(|c| match c {
                                        AuraNode::Text(AuraTextContent::Literal(s)) => Some(s.clone()),
                                        _ => None,
                                    })
                                })
                                .unwrap_or_default();
                            let h = self.alloc_handle(Self::extract_id_prop(cprops).as_deref(), "litem");
                            let item_obj = format!("ui->{}", h);
                            let label_expr = if let Some(icon_name) = Self::extract_str_prop(cprops, "icon") {
                                format!("{} \"  \" {}", icon_name_to_lv_symbol(&icon_name), c_str_lit(&txt))
                            } else {
                                c_str_lit(&txt)
                            };
                            self.init_lines.push(format!(
                                "{} = lv_list_add_button({}, NULL, {});",
                                item_obj,
                                obj,
                                label_expr
                            ));
                            self.apply_style_props(&item_obj, cprops);
                            if let Some(ev) = aura_events_get_base(cevents, "onclick") {
                                let enum_ident = self.resolve_event_enum(&ev.handler);
                                if let Some(arg_val) = Self::extract_int_prop(cprops, "arg") {
                                    let pair_idx = self.alloc_evt_pair(enum_ident, arg_val);
                                    self.init_lines.push(format!(
                                        "lv_obj_add_event_cb({}, {}_on_click_arg, LV_EVENT_CLICKED, (void *)&{}_evt_pairs[{}]);",
                                        item_obj, self.prefix, self.prefix, pair_idx
                                    ));
                                } else {
                                    self.uses_click_cb = true;
                                    self.init_lines.push(format!(
                                        "lv_obj_add_event_cb({}, {}_on_click, LV_EVENT_CLICKED, (void *)(intptr_t){});",
                                        item_obj, self.prefix, enum_ident
                                    ));
                                }
                                self.init_lines
                                    .push(format!("lv_obj_set_user_data({}, ui);", item_obj));
                            }
                            continue;
                        }
                    }
                    self.lower_node(child, &obj)?;
                }
                Ok(handle)
            }

            // ======================== Scroll / ScrollArea ========================
            "scroll" | "scroll-area" | "scrollarea" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "scrbox");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_obj_add_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_COLUMN);", obj));
                self.apply_style_props(&obj, props);
                for child in children {
                    self.lower_node(child, &obj)?;
                }
                Ok(handle)
            }

            // ======================== Grid (LV_LAYOUT_GRID) ========================
            "grid" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "grid");
                let obj = format!("ui->{}", handle);
                let cols = Self::extract_int_prop(props, "cols").unwrap_or(2).max(1) as usize;
                let item_count = children.len().max(1);
                let rows = Self::extract_int_prop(props, "rows")
                    .map(|r| r.max(1) as usize)
                    .unwrap_or_else(|| (item_count + cols - 1) / cols);

                let col_arr = format!("{}_gcols_{}", self.prefix, handle);
                let row_arr = format!("{}_grows_{}", self.prefix, handle);
                let col_items = vec!["LV_GRID_FR(1)"; cols].join(", ");
                let row_items = vec!["LV_GRID_CONTENT"; rows].join(", ");
                self.static_decls.push(format!(
                    "static const int32_t {}[] = {{ {}, LV_GRID_TEMPLATE_LAST }};",
                    col_arr, col_items
                ));
                self.static_decls.push(format!(
                    "static const int32_t {}[] = {{ {}, LV_GRID_TEMPLATE_LAST }};",
                    row_arr, row_items
                ));

                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_size({}, LV_PCT(100), LV_SIZE_CONTENT);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_layout({}, LV_LAYOUT_GRID);", obj));
                self.init_lines.push(format!(
                    "lv_obj_set_grid_dsc_array({}, {}, {});",
                    obj, col_arr, row_arr
                ));
                self.init_lines
                    .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_TRANSP, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_border_width({}, 0, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_pad_all({}, 0, 0);", obj));
                if let Some(gap) = Self::extract_int_prop(props, "gap") {
                    self.init_lines
                        .push(format!("lv_obj_set_style_pad_gap({}, {}, 0);", obj, gap));
                }
                self.apply_style_props(&obj, props);

                for (idx, child) in children.iter().enumerate() {
                    let c_pos = (idx % cols) as i32;
                    let r_pos = (idx / cols) as i32;
                    let (col_pos, row_pos, col_span, row_span) =
                        if let AuraNode::Element { props: cp, .. } = child {
                            (
                                Self::extract_int_prop(cp, "col").unwrap_or(c_pos),
                                Self::extract_int_prop(cp, "row").unwrap_or(r_pos),
                                Self::extract_int_prop(cp, "col_span").unwrap_or(1),
                                Self::extract_int_prop(cp, "row_span").unwrap_or(1),
                            )
                        } else {
                            (c_pos, r_pos, 1, 1)
                        };
                    let child_h = self.lower_child_for_visibility(child, &obj)?;
                    self.init_lines.push(format!(
                        "lv_obj_set_grid_cell(ui->{}, LV_GRID_ALIGN_STRETCH, {}, {}, LV_GRID_ALIGN_START, {}, {});",
                        child_h, col_pos, col_span, row_pos, row_span
                    ));
                }
                Ok(handle)
            }

            // ======================== Separator / Divider / Spacer ========================
            "separator" | "divider" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "sep");
                let obj = format!("ui->{}", handle);
                let vertical = Self::extract_bool_prop(props, "vertical") == Some(true)
                    || Self::extract_str_prop(props, "orientation").as_deref() == Some("vertical");
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_border_width({}, 0, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_pad_all({}, 0, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_radius({}, 0, 0);", obj));
                self.init_lines.push(format!(
                    "lv_obj_set_style_bg_color({}, lv_color_hex(0x334155u), 0);",
                    obj
                ));
                self.init_lines
                    .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);", obj));
                if vertical {
                    self.init_lines
                        .push(format!("lv_obj_set_size({}, 1, LV_PCT(100));", obj));
                } else {
                    self.init_lines
                        .push(format!("lv_obj_set_size({}, LV_PCT(100), 1);", obj));
                }
                self.apply_style_props(&obj, props);
                Ok(handle)
            }
            "spacer" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "spc");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_TRANSP, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_border_width({}, 0, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_pad_all({}, 0, 0);", obj));
                if !props.contains_key("style") && !props.contains_key("w") && !props.contains_key("h")
                {
                    self.init_lines
                        .push(format!("lv_obj_set_flex_grow({}, 1);", obj));
                }
                self.apply_style_props(&obj, props);
                Ok(handle)
            }

            // ======================== Badge / Chip / Tag ========================
            "badge" | "chip" | "tag" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "bdg");
                let obj = format!("ui->{}", handle);
                let variant =
                    Self::extract_str_prop(props, "variant").unwrap_or_else(|| "secondary".into());
                let (bg_hex, fg_hex) = badge_variant_colors(&variant);
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_size({}, LV_SIZE_CONTENT, LV_SIZE_CONTENT);", obj));
                self.init_lines.push(format!(
                    "lv_obj_set_style_bg_color({}, lv_color_hex(0x{:06x}u), 0);",
                    obj, bg_hex
                ));
                self.init_lines
                    .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_border_width({}, 0, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_radius({}, LV_RADIUS_CIRCLE, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_pad_hor({}, 14, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_pad_ver({}, 6, 0);", obj));
                self.apply_style_props(&obj, props);

                let lbl_h = self.alloc_handle(Some(&format!("{}_lbl", handle)), "bdgl");
                let lbl_obj = format!("ui->{}", lbl_h);
                self.init_lines
                    .push(format!("{} = lv_label_create({});", lbl_obj, obj));
                self.init_lines.push(format!(
                    "lv_obj_set_style_text_font({}, &lv_font_montserrat_16, 0);",
                    lbl_obj
                ));
                self.init_lines.push(format!(
                    "lv_obj_set_style_text_color({}, lv_color_hex(0x{:06x}u), 0);",
                    lbl_obj, fg_hex
                ));
                self.init_lines.push(format!("lv_obj_center({});", lbl_obj));
                if let Some(AuraPropValue::Expr(expr)) = props
                    .get("text")
                    .or_else(|| props.get("label"))
                    .or_else(|| props.get("arg0"))
                {
                    self.apply_label_expr(&lbl_obj, expr);
                } else if let Some(AuraNode::Text(content)) = children.first() {
                    self.apply_text_content(&lbl_obj, content);
                }
                Ok(handle)
            }

            // ======================== Avatar ========================
            "avatar" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "avt");
                let obj = format!("ui->{}", handle);
                let sz = Self::extract_int_prop(props, "size").unwrap_or(48);
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_size({}, {}, {});", obj, sz, sz));
                self.init_lines
                    .push(format!("lv_obj_set_style_radius({}, LV_RADIUS_CIRCLE, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_border_width({}, 0, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_pad_all({}, 0, 0);", obj));
                self.init_lines.push(format!(
                    "lv_obj_set_style_bg_color({}, lv_color_hex(0x2563ebu), 0);",
                    obj
                ));
                self.init_lines
                    .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);", obj));
                self.apply_style_props(&obj, props);

                let lbl_h = self.alloc_handle(Some(&format!("{}_lbl", handle)), "avtl");
                let lbl_obj = format!("ui->{}", lbl_h);
                self.init_lines
                    .push(format!("{} = lv_label_create({});", lbl_obj, obj));
                self.init_lines.push(format!(
                    "lv_obj_set_style_text_font({}, &lv_font_montserrat_16, 0);",
                    lbl_obj
                ));
                self.init_lines.push(format!(
                    "lv_obj_set_style_text_color({}, lv_color_hex(0xffffffu), 0);",
                    lbl_obj
                ));
                self.init_lines.push(format!("lv_obj_center({});", lbl_obj));
                if let Some(AuraPropValue::Expr(expr)) = props
                    .get("text")
                    .or_else(|| props.get("initials"))
                    .or_else(|| props.get("arg0"))
                {
                    self.apply_label_expr(&lbl_obj, expr);
                } else if let Some(AuraNode::Text(content)) = children.first() {
                    self.apply_text_content(&lbl_obj, content);
                }
                Ok(handle)
            }

            // ======================== Dialog / Modal / Toast ========================
            "dialog" | "alert-dialog" | "alertdialog" | "modal" | "toast" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "dlg");
                let obj = format!("ui->{}", handle);
                let is_toast = tag_l == "toast";
                // Static overlay mounted on parent (or lv_layer_top() when top: true).
                let mount = if Self::extract_bool_prop(props, "top") == Some(true) {
                    "lv_layer_top()"
                } else {
                    parent_expr
                };
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, mount));
                self.init_lines
                    .push(format!("lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                self.init_lines
                    .push(format!("lv_obj_add_flag({}, LV_OBJ_FLAG_FLOATING);", obj));
                if is_toast {
                    self.init_lines
                        .push(format!("lv_obj_set_size({}, LV_SIZE_CONTENT, LV_SIZE_CONTENT);", obj));
                    self.init_lines
                        .push(format!("lv_obj_align({}, LV_ALIGN_BOTTOM_MID, 0, -24);", obj));
                    self.init_lines.push(format!(
                        "lv_obj_set_style_bg_color({}, lv_color_hex(0x0f172au), 0);",
                        obj
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);", obj));
                    self.init_lines
                        .push(format!("lv_obj_set_style_radius({}, 12, 0);", obj));
                    self.init_lines
                        .push(format!("lv_obj_set_style_pad_hor({}, 24, 0);", obj));
                    self.init_lines
                        .push(format!("lv_obj_set_style_pad_ver({}, 12, 0);", obj));
                    self.init_lines
                        .push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_ROW);", obj));
                    self.apply_style_props(&obj, props);
                    for child in children {
                        self.lower_node(child, &obj)?;
                    }
                } else {
                    // Backdrop dimming overlay + centered modal card.
                    self.init_lines
                        .push(format!("lv_obj_set_size({}, LV_PCT(100), LV_PCT(100));", obj));
                    self.init_lines.push(format!("lv_obj_center({});", obj));
                    self.init_lines
                        .push(format!("lv_obj_set_style_border_width({}, 0, 0);", obj));
                    self.init_lines
                        .push(format!("lv_obj_set_style_radius({}, 0, 0);", obj));
                    self.init_lines.push(format!(
                        "lv_obj_set_style_bg_color({}, lv_color_hex(0x000000u), 0);",
                        obj
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_60, 0);", obj));

                    let card_h = self.alloc_handle(Some(&format!("{}_card", handle)), "dlgc");
                    let card_obj = format!("ui->{}", card_h);
                    self.init_lines
                        .push(format!("{} = lv_obj_create({});", card_obj, obj));
                    self.init_lines.push(format!(
                        "lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);",
                        card_obj
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_size({}, 520, LV_SIZE_CONTENT);", card_obj));
                    self.init_lines
                        .push(format!("lv_obj_center({});", card_obj));
                    self.init_lines.push(format!(
                        "lv_obj_set_flex_flow({}, LV_FLEX_FLOW_COLUMN);",
                        card_obj
                    ));
                    self.init_lines.push(format!(
                        "lv_obj_set_style_bg_color({}, lv_color_hex(0x1e293bu), 0);",
                        card_obj
                    ));
                    self.init_lines.push(format!(
                        "lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);",
                        card_obj
                    ));
                    self.init_lines.push(format!(
                        "lv_obj_set_style_border_color({}, lv_color_hex(0x3b82f6u), 0);",
                        card_obj
                    ));
                    self.init_lines.push(format!(
                        "lv_obj_set_style_border_width({}, 2, 0);",
                        card_obj
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_style_radius({}, 16, 0);", card_obj));
                    self.init_lines
                        .push(format!("lv_obj_set_style_pad_all({}, 24, 0);", card_obj));
                    self.init_lines
                        .push(format!("lv_obj_set_style_pad_row({}, 16, 0);", card_obj));
                    self.apply_style_props(&card_obj, props);

                    if let Some(title) = Self::extract_str_prop(props, "title") {
                        let th = self.alloc_handle(Some(&format!("{}_title", handle)), "dlgt");
                        let tobj = format!("ui->{}", th);
                        self.init_lines
                            .push(format!("{} = lv_label_create({});", tobj, card_obj));
                        self.init_lines.push(format!(
                            "lv_obj_set_style_text_font({}, &lv_font_montserrat_24, 0);",
                            tobj
                        ));
                        self.init_lines.push(format!(
                            "lv_obj_set_style_text_color({}, lv_color_hex(0xf8fafcu), 0);",
                            tobj
                        ));
                        self.init_lines
                            .push(format!("lv_label_set_text({}, {});", tobj, c_str_lit(&title)));
                    }
                    for child in children {
                        self.lower_node(child, &card_obj)?;
                    }
                }

                // Bind open / visible prop to static LV_OBJ_FLAG_HIDDEN toggling.
                if let Some(AuraPropValue::Expr(open_expr)) =
                    props.get("open").or_else(|| props.get("visible"))
                {
                    let mut deps = BTreeSet::new();
                    let cond_c = expr_to_c(open_expr, &self.field_set, &mut deps);
                    let lines = vec![
                        format!("if ({}) {{", cond_c),
                        format!("    lv_obj_remove_flag({}, LV_OBJ_FLAG_HIDDEN);", obj),
                        "} else {".to_string(),
                        format!("    lv_obj_add_flag({}, LV_OBJ_FLAG_HIDDEN);", obj),
                        "}".to_string(),
                    ];
                    if deps.is_empty() {
                        self.init_lines.extend(lines);
                    } else {
                        self.init_lines
                            .push(format!("lv_obj_add_flag({}, LV_OBJ_FLAG_HIDDEN);", obj));
                        self.dirty_updates.push(DirtyUpdate { deps, lines });
                    }
                }
                Ok(handle)
            }

            // ======================== Table (lv_table) ========================
            "table" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "tbl");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_table_create({});", obj, parent_expr));
                self.apply_style_props(&obj, props);

                let mut row_idx: usize = 0;
                let mut max_cols: usize = 0;
                for child in children {
                    if let AuraNode::Element {
                        tag: rtag,
                        children: rchildren,
                        ..
                    } = child
                    {
                        let rt = rtag.to_ascii_lowercase();
                        if matches!(rt.as_str(), "table-row" | "tablerow" | "tr") {
                            let mut col_idx: usize = 0;
                            for cell in rchildren {
                                if let AuraNode::Element {
                                    props: cprops,
                                    children: cch,
                                    ..
                                } = cell
                                {
                                    self.emit_table_cell(&obj, row_idx, col_idx, cprops, cch);
                                    col_idx += 1;
                                } else if let AuraNode::Text(tc) = cell {
                                    self.emit_table_cell_text(&obj, row_idx, col_idx, tc);
                                    col_idx += 1;
                                }
                            }
                            if col_idx > max_cols {
                                max_cols = col_idx;
                            }
                            row_idx += 1;
                        }
                    }
                }
                if max_cols > 0 {
                    self.init_lines
                        .push(format!("lv_table_set_column_count({}, {}u);", obj, max_cols));
                }
                if row_idx > 0 {
                    self.init_lines
                        .push(format!("lv_table_set_row_count({}, {}u);", obj, row_idx));
                }
                if let Some(cw) = Self::extract_int_prop(props, "col_width") {
                    for c in 0..max_cols {
                        self.init_lines.push(format!(
                            "lv_table_set_column_width({}, {}u, {});",
                            obj, c, cw
                        ));
                    }
                }
                Ok(handle)
            }

            // ======================== Calendar (lv_calendar) ========================
            "calendar" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "cal");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_calendar_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_calendar_header_arrow_create({});", obj));
                let year = Self::extract_int_prop(props, "year").unwrap_or(2026);
                let month = Self::extract_int_prop(props, "month").unwrap_or(12);
                let day = Self::extract_int_prop(props, "day").unwrap_or(27);
                self.init_lines.push(format!(
                    "lv_calendar_set_today_date({}, {}u, {}u, {}u);",
                    obj, year, month, day
                ));
                self.init_lines.push(format!(
                    "lv_calendar_set_showed_date({}, {}u, {}u);",
                    obj, year, month
                ));
                self.apply_style_props(&obj, props);
                Ok(handle)
            }

            // ======================== Chart (lv_chart) ========================
            "chart" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "cht");
                let obj = format!("ui->{}", handle);
                let ser_handle = self.alloc_chart_series(&handle);
                let ser_obj = format!("ui->{}", ser_handle);
                let ctype = Self::extract_str_prop(props, "type")
                    .map(|s| chart_type_enum(&s))
                    .unwrap_or("LV_CHART_TYPE_LINE");
                let min_v = Self::extract_int_prop(props, "min").unwrap_or(0);
                let max_v = Self::extract_int_prop(props, "max").unwrap_or(100);
                let color_hex = Self::extract_str_prop(props, "color")
                    .and_then(|s| parse_color_prop(&s))
                    .unwrap_or(0x38bdf8);

                let static_points: Vec<i32> = match props.get("points") {
                    Some(AuraPropValue::Expr(Expr::Array(elems))) => {
                        elems.iter().filter_map(eval_const_int).collect()
                    }
                    _ => Vec::new(),
                };
                let count = Self::extract_int_prop(props, "count")
                    .map(|v| v.max(1) as usize)
                    .unwrap_or_else(|| {
                        if static_points.is_empty() {
                            8
                        } else {
                            static_points.len()
                        }
                    });

                self.init_lines
                    .push(format!("{} = lv_chart_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_chart_set_type({}, {});", obj, ctype));
                self.init_lines
                    .push(format!("lv_chart_set_point_count({}, {}u);", obj, count));
                self.init_lines.push(format!(
                    "lv_chart_set_range({}, LV_CHART_AXIS_PRIMARY_Y, {}, {});",
                    obj, min_v, max_v
                ));
                self.init_lines.push(format!(
                    "{} = lv_chart_add_series({}, lv_color_hex(0x{:06x}u), LV_CHART_AXIS_PRIMARY_Y);",
                    ser_obj, obj, color_hex
                ));
                for (i, pt) in static_points.iter().enumerate() {
                    self.init_lines.push(format!(
                        "lv_chart_set_value_by_id({}, {}, {}u, {});",
                        obj, ser_obj, i, pt
                    ));
                }
                self.apply_style_props(&obj, props);

                // Optional dynamic `value:` pushes next live sample when dirty.
                if let Some(AuraPropValue::Expr(val_expr)) = props.get("value") {
                    let mut deps = BTreeSet::new();
                    let val_c = expr_to_c(val_expr, &self.field_set, &mut deps);
                    if !deps.is_empty() {
                        self.dirty_updates.push(DirtyUpdate {
                            deps,
                            lines: vec![format!(
                                "lv_chart_set_next_value({}, {}, (int32_t)({}));",
                                obj, ser_obj, val_c
                            )],
                        });
                    }
                }
                Ok(handle)
            }

            // ======================== Arc / Gauge / Spinner ========================
            "arc" | "gauge" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "arc");
                let obj = format!("ui->{}", handle);
                let min_v = Self::extract_int_prop(props, "min").unwrap_or(0);
                let max_v = Self::extract_int_prop(props, "max").unwrap_or(100);
                self.init_lines
                    .push(format!("{} = lv_arc_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_arc_set_range({}, {}, {});", obj, min_v, max_v));
                if let Some(ind) = Self::extract_str_prop(props, "indicator")
                    .and_then(|s| parse_color_prop(&s))
                {
                    self.init_lines.push(format!(
                        "lv_obj_set_style_arc_color({}, lv_color_hex(0x{:06x}u), LV_PART_INDICATOR);",
                        obj, ind
                    ));
                }
                self.apply_style_props(&obj, props);
                if let Some(AuraPropValue::Expr(val_expr)) = props.get("value") {
                    let mut deps = BTreeSet::new();
                    let val_c = expr_to_c(val_expr, &self.field_set, &mut deps);
                    let call = format!("lv_arc_set_value({}, (int32_t)({}));", obj, val_c);
                    if deps.is_empty() {
                        self.init_lines.push(call);
                    } else {
                        self.dirty_updates.push(DirtyUpdate {
                            deps,
                            lines: vec![call],
                        });
                    }
                }
                if let Some(ev) = aura_events_get_base(events, "onchange") {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    self.uses_arc_cb = true;
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_arc, LV_EVENT_VALUE_CHANGED, (void *)(intptr_t){});",
                        obj, self.prefix, enum_ident
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", obj));
                } else if tag_l == "gauge" {
                    self.init_lines
                        .push(format!("lv_obj_remove_flag({}, LV_OBJ_FLAG_CLICKABLE);", obj));
                }
                Ok(handle)
            }
            "spinner" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "spn");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_spinner_create({});", obj, parent_expr));
                self.apply_style_props(&obj, props);
                Ok(handle)
            }

            // ======================== RadioGroup / ToggleGroup ========================
            "radio-group" | "radiogroup" | "toggle-group" | "togglegroup" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "grp");
                let obj = format!("ui->{}", handle);
                let is_toggle = tag_l.starts_with("toggle");
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                self.init_lines.push(format!(
                    "lv_obj_set_flex_flow({}, {});",
                    obj,
                    if is_toggle {
                        "LV_FLEX_FLOW_ROW"
                    } else {
                        "LV_FLEX_FLOW_COLUMN"
                    }
                ));
                self.init_lines
                    .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_TRANSP, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_border_width({}, 0, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_pad_all({}, 0, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_pad_gap({}, 8, 0);", obj));
                self.apply_style_props(&obj, props);

                let mut val_deps = BTreeSet::new();
                let val_c = match props.get("value") {
                    Some(AuraPropValue::Expr(e)) => expr_to_c(e, &self.field_set, &mut val_deps),
                    _ => "0".to_string(),
                };
                let event_enum = aura_events_get_base(events, "onchange")
                    .map(|ev| self.resolve_event_enum(&ev.handler));

                let prev_ctx = self.group_ctx.replace(GroupCtx {
                    val_c,
                    val_deps,
                    event_enum,
                });
                for child in children {
                    self.lower_node(child, &obj)?;
                }
                self.group_ctx = prev_ctx;
                Ok(handle)
            }
            "radio-item" | "radioitem" | "toggle-item" | "toggleitem" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "ritem");
                let obj = format!("ui->{}", handle);
                let is_radio = tag_l.starts_with("radio");
                let item_val = Self::extract_int_prop(props, "value").unwrap_or(0);
                let label = Self::extract_str_prop(props, "label")
                    .or_else(|| Self::extract_str_prop(props, "text"))
                    .or_else(|| Self::extract_str_prop(props, "arg0"))
                    .unwrap_or_else(|| format!("Option {}", item_val));

                if is_radio {
                    self.init_lines
                        .push(format!("{} = lv_checkbox_create({});", obj, parent_expr));
                    self.init_lines.push(format!(
                        "lv_checkbox_set_text({}, {});",
                        obj,
                        c_str_lit(&label)
                    ));
                    // Round radio indicator styling.
                    self.init_lines.push(format!(
                        "lv_obj_set_style_radius({}, LV_RADIUS_CIRCLE, LV_PART_INDICATOR);",
                        obj
                    ));
                } else {
                    self.init_lines
                        .push(format!("{} = lv_button_create({});", obj, parent_expr));
                    self.init_lines
                        .push(format!("lv_obj_add_flag({}, LV_OBJ_FLAG_CHECKABLE);", obj));
                    self.init_lines.push(format!(
                        "lv_obj_set_style_bg_color({}, lv_color_hex(0x334155u), 0);",
                        obj
                    ));
                    self.init_lines.push(format!(
                        "lv_obj_set_style_bg_color({}, lv_color_hex(0x2563ebu), LV_STATE_CHECKED);",
                        obj
                    ));
                    let lbl_h = self.alloc_handle(Some(&format!("{}_lbl", handle)), "tlbl");
                    self.init_lines
                        .push(format!("ui->{} = lv_label_create({});", lbl_h, obj));
                    self.init_lines.push(format!(
                        "lv_label_set_text(ui->{}, {});",
                        lbl_h,
                        c_str_lit(&label)
                    ));
                    self.init_lines
                        .push(format!("lv_obj_center(ui->{});", lbl_h));
                }
                self.apply_style_props(&obj, props);

                if let Some(gctx) = self.group_ctx.clone() {
                    if let Some(evt_enum) = gctx.event_enum {
                        let pair_idx = self.alloc_evt_pair(evt_enum, item_val);
                        self.init_lines.push(format!(
                            "lv_obj_add_event_cb({}, {}_on_click_arg, LV_EVENT_CLICKED, (void *)&{}_evt_pairs[{}]);",
                            obj, self.prefix, self.prefix, pair_idx
                        ));
                        self.init_lines
                            .push(format!("lv_obj_set_user_data({}, ui);", obj));
                    }
                    let lines = vec![
                        format!("if (({}) == {}) {{", gctx.val_c, item_val),
                        format!("    lv_obj_add_state({}, LV_STATE_CHECKED);", obj),
                        "} else {".to_string(),
                        format!("    lv_obj_remove_state({}, LV_STATE_CHECKED);", obj),
                        "}".to_string(),
                    ];
                    if gctx.val_deps.is_empty() {
                        self.init_lines.extend(lines);
                    } else {
                        self.dirty_updates.push(DirtyUpdate {
                            deps: gctx.val_deps,
                            lines,
                        });
                    }
                }
                Ok(handle)
            }

            // ======================== Accordion & AccordionItem ========================
            "accordion" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "acc");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_size({}, LV_PCT(100), LV_SIZE_CONTENT);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_COLUMN);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_TRANSP, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_border_width({}, 0, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_pad_all({}, 0, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_pad_row({}, 8, 0);", obj));
                self.apply_style_props(&obj, props);
                for child in children {
                    self.lower_node(child, &obj)?;
                }
                Ok(handle)
            }
            "accordion-item" | "accordionitem" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "acci");
                let obj = format!("ui->{}", handle);
                let title = Self::extract_str_prop(props, "title")
                    .or_else(|| Self::extract_str_prop(props, "label"))
                    .unwrap_or_else(|| "Section".to_string());
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_size({}, LV_PCT(100), LV_SIZE_CONTENT);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_COLUMN);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_pad_all({}, 0, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_radius({}, 10, 0);", obj));
                self.init_lines.push(format!(
                    "lv_obj_set_style_border_color({}, lv_color_hex(0x334155u), 0);",
                    obj
                ));
                self.init_lines
                    .push(format!("lv_obj_set_style_border_width({}, 1, 0);", obj));
                self.apply_style_props(&obj, props);

                // Header trigger button.
                let hdr_h = self.alloc_handle(Some(&format!("{}_hdr", handle)), "acch");
                let hdr_obj = format!("ui->{}", hdr_h);
                self.init_lines
                    .push(format!("{} = lv_button_create({});", hdr_obj, obj));
                self.init_lines
                    .push(format!("lv_obj_set_size({}, LV_PCT(100), 44);", hdr_obj));
                self.init_lines.push(format!(
                    "lv_obj_set_style_bg_color({}, lv_color_hex(0x1e293bu), 0);",
                    hdr_obj
                ));
                self.init_lines
                    .push(format!("lv_obj_set_style_radius({}, 8, 0);", hdr_obj));
                if let Some(ev) = aura_events_get_base(events, "ontoggle")
                    .or_else(|| aura_events_get_base(events, "onclick"))
                {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    if let Some(arg_val) = Self::extract_int_prop(props, "arg") {
                        let pair_idx = self.alloc_evt_pair(enum_ident, arg_val);
                        self.init_lines.push(format!(
                            "lv_obj_add_event_cb({}, {}_on_click_arg, LV_EVENT_CLICKED, (void *)&{}_evt_pairs[{}]);",
                            hdr_obj, self.prefix, self.prefix, pair_idx
                        ));
                    } else {
                        self.uses_click_cb = true;
                        self.init_lines.push(format!(
                            "lv_obj_add_event_cb({}, {}_on_click, LV_EVENT_CLICKED, (void *)(intptr_t){});",
                            hdr_obj, self.prefix, enum_ident
                        ));
                    }
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", hdr_obj));
                }
                let hlbl = self.alloc_handle(Some(&format!("{}_hlbl", handle)), "accl");
                self.init_lines
                    .push(format!("ui->{} = lv_label_create({});", hlbl, hdr_obj));
                self.init_lines.push(format!(
                    "lv_label_set_text(ui->{}, {});",
                    hlbl,
                    c_str_lit(&title)
                ));
                self.init_lines.push(format!(
                    "lv_obj_set_style_text_font(ui->{}, &lv_font_montserrat_16, 0);",
                    hlbl
                ));
                self.init_lines.push(format!(
                    "lv_obj_set_style_text_color(ui->{}, lv_color_hex(0xf8fafcu), 0);",
                    hlbl
                ));
                self.init_lines.push(format!(
                    "lv_obj_align(ui->{}, LV_ALIGN_LEFT_MID, 12, 0);",
                    hlbl
                ));

                // Collapsible content container.
                let body_h = self.alloc_handle(Some(&format!("{}_body", handle)), "accb");
                let body_obj = format!("ui->{}", body_h);
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", body_obj, obj));
                self.init_lines.push(format!(
                    "lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);",
                    body_obj
                ));
                self.init_lines.push(format!(
                    "lv_obj_set_size({}, LV_PCT(100), LV_SIZE_CONTENT);",
                    body_obj
                ));
                self.init_lines.push(format!(
                    "lv_obj_set_flex_flow({}, LV_FLEX_FLOW_COLUMN);",
                    body_obj
                ));
                self.init_lines
                    .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_TRANSP, 0);", body_obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_border_width({}, 0, 0);", body_obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_pad_all({}, 12, 0);", body_obj));
                for child in children {
                    self.lower_node(child, &body_obj)?;
                }

                if let Some(AuraPropValue::Expr(open_expr)) = props.get("open") {
                    let mut deps = BTreeSet::new();
                    let cond_c = expr_to_c(open_expr, &self.field_set, &mut deps);
                    let lines = vec![
                        format!("if ({}) {{", cond_c),
                        format!("    lv_obj_remove_flag({}, LV_OBJ_FLAG_HIDDEN);", body_obj),
                        "} else {".to_string(),
                        format!("    lv_obj_add_flag({}, LV_OBJ_FLAG_HIDDEN);", body_obj),
                        "}".to_string(),
                    ];
                    if deps.is_empty() {
                        self.init_lines.extend(lines);
                    } else {
                        self.dirty_updates.push(DirtyUpdate { deps, lines });
                    }
                }
                Ok(handle)
            }

            // ======================== Progress / Bar ========================
            "progress" | "bar" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "bar");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_bar_create({});", obj, parent_expr));
                let min_v = Self::extract_int_prop(props, "min").unwrap_or(0);
                let max_v = Self::extract_int_prop(props, "max").unwrap_or(100);
                self.init_lines
                    .push(format!("lv_bar_set_range({}, {}, {});", obj, min_v, max_v));
                self.apply_style_props(&obj, props);
                if let Some(raw) = Self::extract_str_prop(props, "indicator") {
                    if let Some(hex) = parse_color_prop(&raw) {
                        self.init_lines.push(format!(
                            "lv_obj_set_style_bg_color({}, lv_color_hex(0x{:06x}u), LV_PART_INDICATOR);",
                            obj, hex
                        ));
                    }
                }
                if let Some(AuraPropValue::Expr(val_expr)) = props.get("value") {
                    let mut deps = BTreeSet::new();
                    let val_c = expr_to_c(val_expr, &self.field_set, &mut deps);
                    if deps.is_empty() {
                        self.init_lines.push(format!(
                            "lv_bar_set_value({}, (int32_t)({}), LV_ANIM_OFF);",
                            obj, val_c
                        ));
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

            // ======================== Slider ========================
            "slider" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "sld");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_slider_create({});", obj, parent_expr));
                let min_v = Self::extract_int_prop(props, "min").unwrap_or(0);
                let max_v = Self::extract_int_prop(props, "max").unwrap_or(100);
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
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", obj));
                }
                Ok(handle)
            }

            // ======================== Switch ========================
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
                    self.uses_checked_cb = true;
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_checked, LV_EVENT_VALUE_CHANGED, (void *)(intptr_t){});",
                        obj, self.prefix, enum_ident
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", obj));
                }
                Ok(handle)
            }

            // ======================== Generic Containers ========================
            _ => {
                let fallback = if as_screen || tag_l == "screen" {
                    "scr"
                } else {
                    tag_l.as_str()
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

                match tag_l.as_str() {
                    "col" | "column" => {
                        self.init_lines
                            .push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_COLUMN);", obj));
                        self.init_lines
                            .push(format!("lv_obj_set_height({}, LV_SIZE_CONTENT);", obj));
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
                    "card" | "grid-item" | "griditem" => {
                        self.init_lines
                            .push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_COLUMN);", obj));
                        self.init_lines
                            .push(format!("lv_obj_set_height({}, LV_SIZE_CONTENT);", obj));
                    }
                    _ => {}
                }

                self.apply_style_props(&obj, props);

                if let Some(px) = Self::extract_int_prop(props, "gap") {
                    self.init_lines
                        .push(format!("lv_obj_set_style_pad_gap({}, {}, 0);", obj, px));
                }
                if let Some(px) = Self::extract_int_prop(props, "w") {
                    self.init_lines
                        .push(format!("lv_obj_set_width({}, {});", obj, px));
                }
                if let Some(px) = Self::extract_int_prop(props, "h") {
                    self.init_lines
                        .push(format!("lv_obj_set_height({}, {});", obj, px));
                }

                for child in children {
                    self.lower_node(child, &obj)?;
                }
                Ok(handle)
            }
        }
    }

    fn collect_options(
        &self,
        props: &HashMap<String, AuraPropValue>,
        children: &[AuraNode],
    ) -> String {
        if let Some(raw) = Self::extract_str_prop(props, "options") {
            return normalize_lvgl_options(&raw);
        }
        let mut items = Vec::new();
        for child in children {
            if let AuraNode::Element {
                props: cp,
                children: cc,
                ..
            } = child
            {
                if let Some(s) = Self::extract_str_prop(cp, "label")
                    .or_else(|| Self::extract_str_prop(cp, "text"))
                    .or_else(|| Self::extract_str_prop(cp, "arg0"))
                {
                    items.push(s);
                } else if let Some(AuraNode::Text(AuraTextContent::Literal(s))) = cc.first() {
                    items.push(s.clone());
                }
            }
        }
        items.join("\n")
    }

    fn emit_table_cell(
        &mut self,
        tbl_obj: &str,
        row: usize,
        col: usize,
        props: &HashMap<String, AuraPropValue>,
        children: &[AuraNode],
    ) {
        if let Some(AuraPropValue::Expr(expr)) = props
            .get("text")
            .or_else(|| props.get("label"))
            .or_else(|| props.get("arg0"))
        {
            if let Some(s) = eval_const_str(expr) {
                self.init_lines.push(format!(
                    "lv_table_set_cell_value({}, {}u, {}u, {});",
                    tbl_obj,
                    row,
                    col,
                    c_str_lit(&s)
                ));
            } else if let Expr::FStr(fstr) = expr {
                let mut deps = BTreeSet::new();
                let (fmt_lit, args) =
                    fstr_to_fmt(fstr, &self.field_set, &self.field_types, &mut deps);
                let call = if args.is_empty() {
                    format!(
                        "lv_table_set_cell_value({}, {}u, {}u, {});",
                        tbl_obj, row, col, fmt_lit
                    )
                } else {
                    format!(
                        "lv_table_set_cell_value_fmt({}, {}u, {}u, {}, {});",
                        tbl_obj,
                        row,
                        col,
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
            } else {
                let mut deps = BTreeSet::new();
                let c_expr = expr_to_c(expr, &self.field_set, &mut deps);
                let call = format!(
                    "lv_table_set_cell_value({}, {}u, {}u, {});",
                    tbl_obj, row, col, c_expr
                );
                if deps.is_empty() {
                    self.init_lines.push(call);
                } else {
                    self.dirty_updates.push(DirtyUpdate {
                        deps,
                        lines: vec![call],
                    });
                }
            }
        } else if let Some(AuraNode::Text(tc)) = children.first() {
            self.emit_table_cell_text(tbl_obj, row, col, tc);
        }
    }

    fn emit_table_cell_text(
        &mut self,
        tbl_obj: &str,
        row: usize,
        col: usize,
        tc: &AuraTextContent,
    ) {
        match tc {
            AuraTextContent::Literal(s) => {
                self.init_lines.push(format!(
                    "lv_table_set_cell_value({}, {}u, {}u, {});",
                    tbl_obj,
                    row,
                    col,
                    c_str_lit(s)
                ));
            }
            AuraTextContent::Interpolated { template, .. } => {
                let mut deps = BTreeSet::new();
                let (fmt_lit, args) =
                    interpolated_to_fmt(template, &self.field_set, &self.field_types, &mut deps);
                let call = if args.is_empty() {
                    format!(
                        "lv_table_set_cell_value({}, {}u, {}u, {});",
                        tbl_obj, row, col, fmt_lit
                    )
                } else {
                    format!(
                        "lv_table_set_cell_value_fmt({}, {}u, {}u, {}, {});",
                        tbl_obj,
                        row,
                        col,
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
        for s in &self.chart_series {
            out.push_str(&format!("    lv_chart_series_t *{};\n", s));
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

        // 0. Static file-scope declarations (grid descriptors & .rodata event-arg pairs).
        for decl in &self.static_decls {
            out.push_str(decl);
            out.push('\n');
        }
        if !self.static_decls.is_empty() {
            out.push('\n');
        }
        if !self.evt_pairs.is_empty() {
            out.push_str(&format!(
                "typedef struct {{ int32_t evt; int32_t arg; }} {}EvtPair;\n",
                self.struct_name
            ));
            out.push_str(&format!(
                "static const {}EvtPair {}_evt_pairs[] = {{\n",
                self.struct_name, self.prefix
            ));
            for (evt_enum, arg) in &self.evt_pairs {
                out.push_str(&format!("    {{ {}, {} }},\n", evt_enum, arg));
            }
            out.push_str("};\n\n");
        }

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
        if self.uses_click_arg_cb {
            out.push_str(&format!(
                "static void {}_on_click_arg(lv_event_t *e)\n{{\n",
                self.prefix
            ));
            out.push_str("    lv_obj_t *target = lv_event_get_target_obj(e);\n");
            out.push_str(&format!(
                "    {}Ui *ui = ({}Ui *)lv_obj_get_user_data(target);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str(&format!(
                "    const {}EvtPair *p = (const {}EvtPair *)lv_event_get_user_data(e);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str("    if (ui && ui->emit_event && p) { ui->emit_event(p->evt, p->arg, ui->emit_ctx); }\n");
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
        if self.uses_checked_cb {
            out.push_str(&format!(
                "static void {}_on_checked(lv_event_t *e)\n{{\n",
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
        if self.uses_dropdown_cb {
            out.push_str(&format!(
                "static void {}_on_dropdown(lv_event_t *e)\n{{\n",
                self.prefix
            ));
            out.push_str("    lv_obj_t *target = lv_event_get_target_obj(e);\n");
            out.push_str(&format!(
                "    {}Ui *ui = ({}Ui *)lv_obj_get_user_data(target);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str("    int32_t evt = (int32_t)(intptr_t)lv_event_get_user_data(e);\n");
            out.push_str("    int32_t val = (int32_t)lv_dropdown_get_selected(target);\n");
            out.push_str("    if (ui && ui->emit_event) { ui->emit_event(evt, val, ui->emit_ctx); }\n");
            out.push_str("}\n\n");
        }
        if self.uses_roller_cb {
            out.push_str(&format!(
                "static void {}_on_roller(lv_event_t *e)\n{{\n",
                self.prefix
            ));
            out.push_str("    lv_obj_t *target = lv_event_get_target_obj(e);\n");
            out.push_str(&format!(
                "    {}Ui *ui = ({}Ui *)lv_obj_get_user_data(target);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str("    int32_t evt = (int32_t)(intptr_t)lv_event_get_user_data(e);\n");
            out.push_str("    int32_t val = (int32_t)lv_roller_get_selected(target);\n");
            out.push_str("    if (ui && ui->emit_event) { ui->emit_event(evt, val, ui->emit_ctx); }\n");
            out.push_str("}\n\n");
        }
        if self.uses_tabview_cb {
            out.push_str(&format!(
                "static void {}_on_tabview(lv_event_t *e)\n{{\n",
                self.prefix
            ));
            out.push_str("    lv_obj_t *target = lv_event_get_target_obj(e);\n");
            out.push_str(&format!(
                "    {}Ui *ui = ({}Ui *)lv_obj_get_user_data(target);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str("    int32_t evt = (int32_t)(intptr_t)lv_event_get_user_data(e);\n");
            out.push_str("    int32_t val = (int32_t)lv_tabview_get_tab_active(target);\n");
            out.push_str("    if (ui && ui->emit_event) { ui->emit_event(evt, val, ui->emit_ctx); }\n");
            out.push_str("}\n\n");
        }
        if self.uses_arc_cb {
            out.push_str(&format!(
                "static void {}_on_arc(lv_event_t *e)\n{{\n",
                self.prefix
            ));
            out.push_str("    lv_obj_t *target = lv_event_get_target_obj(e);\n");
            out.push_str(&format!(
                "    {}Ui *ui = ({}Ui *)lv_obj_get_user_data(target);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str("    int32_t evt = (int32_t)(intptr_t)lv_event_get_user_data(e);\n");
            out.push_str("    int32_t val = lv_arc_get_value(target);\n");
            out.push_str("    if (ui && ui->emit_event) { ui->emit_event(evt, val, ui->emit_ctx); }\n");
            out.push_str("}\n\n");
        }
        if self.uses_textarea_cb {
            out.push_str(&format!(
                "static void {}_on_textarea(lv_event_t *e)\n{{\n",
                self.prefix
            ));
            out.push_str("    lv_obj_t *target = lv_event_get_target_obj(e);\n");
            out.push_str(&format!(
                "    {}Ui *ui = ({}Ui *)lv_obj_get_user_data(target);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str("    int32_t evt = (int32_t)(intptr_t)lv_event_get_user_data(e);\n");
            out.push_str("    const char *txt = lv_textarea_get_text(target);\n");
            out.push_str("    int32_t len = 0; while (txt && txt[len]) { ++len; }\n");
            out.push_str("    if (ui && ui->emit_event) { ui->emit_event(evt, len, ui->emit_ctx); }\n");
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

        // 3. `<prefix>_init`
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

        // 4. `<prefix>_apply_dirty`
        out.push_str(&format!(
            "uint32_t {}_apply_dirty({}Ui *ui, const {}Model *m, uint32_t mask)\n{{\n",
            self.prefix, self.struct_name, self.struct_name
        ));
        out.push_str("    (void)m;\n");
        out.push_str("    if (!mask) { return 0; }\n");
        out.push_str("    ++ui->dirty_applies;\n");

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
