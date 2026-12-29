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
pub mod handlers;
pub mod style;
pub mod widgets;

use self::expr::{
    body_last_expr, c_default_for_type, c_field_type, c_ident, c_str_lit, cond_str_to_c_ctx,
    eval_const_int, eval_const_int_with_loop, eval_const_str, eval_const_str_with_loop,
    expr_to_c_ctx, extract_model_field_name, fstr_to_fmt_ctx, infer_expr_type,
    interpolated_to_fmt_ctx, is_float_type, is_str_type, to_lower_snake, to_upper_snake,
    ArrayFieldMeta, ComputedMeta, ExprCtx, LoopVal,
};
use self::handlers::{analyze_computed, lower_handlers, normalize_handler_variant, LoweredHandlers};
use self::style::{
    has_semantic_tokens, parse_color_prop, semantic_style_stmts, style_str_to_lvgl_stmts,
    style_str_to_lvgl_stmts_themed, ThemePalette,
};
use self::widgets::{
    badge_variant_colors, chart_type_enum, icon_name_to_lv_symbol, normalize_lvgl_options,
};
use crate::aura::{
    aura_events_get_base, AuraEvent, AuraNode, AuraPropValue, AuraTextContent, AuraWidget, Type,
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
    /// Optional custom LVGL font symbol prefix (e.g. `"lv_font_cjk"` -> `&lv_font_cjk_{14,16,24,32}`).
    /// When `None`, defaults to built-in `lv_font_montserrat`.
    pub font_prefix: Option<String>,
    /// Auto-attach a shared bottom-docked `lv_keyboard` to every `input`/`textarea` on focus.
    pub enable_keyboard: bool,
    /// Emit smooth freestanding `lv_anim_t` fade+slide transitions when conditional views/modals reveal.
    pub enable_animations: bool,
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
        let ctx = WidgetLowerer::lower(widget, &self.config)?;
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
        let ctx = WidgetLowerer::lower(widget, &self.config)?;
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

/// One static LVGL timer entry extracted from `timer {}` or `tick_interval`.
struct TimerSpec {
    handle: String,
    event_enum: String,
    every_ms: u32,
    when_cond_c: Option<String>,
}

/// One two-way input binding syncing `lv_textarea` back into a model field on `oninput`/`onchange`.
struct InputSyncSpec {
    event_enum: String,
    field_c: String,
    field_dirty_macro: String,
    field_ty: Type,
}

struct WidgetLowerer {
    struct_name: String,
    prefix: String,
    upper_prefix: String,
    /// Ordered model fields: (raw_name, c_name, Type, default_c_expr, dirty_bit_index).
    fields: Vec<(String, String, Type, String, u32)>,
    field_set: HashSet<String>,
    field_types: HashMap<String, Type>,
    /// Fixed-size array model fields (name -> ArrayFieldMeta).
    array_fields: HashMap<String, ArrayFieldMeta>,
    /// Computed properties metadata (name -> ComputedMeta).
    computed_map: HashMap<String, ComputedMeta>,
    /// Active compile-time loop variable bindings during bounded `for` unrolling.
    loop_vars: HashMap<String, LoopVal>,
    /// Ordered message variants: (raw_name, enum_ident, event_id).
    events: Vec<(String, String, i32)>,
    event_map: HashMap<String, String>,
    /// Message variant payload types (`variant_name -> Vec<Type>`).
    msg_param_types: HashMap<String, Vec<Type>>,
    /// Static `lv_obj_t *` handle fields inside `<Name>Ui` (preserving declaration order).
    handles: Vec<String>,
    /// Static `lv_chart_series_t *` series fields inside `<Name>Ui`.
    chart_series: Vec<String>,
    /// Static `lv_timer_t *` handles created for `timer {}` / `tick_interval`.
    timers: Vec<TimerSpec>,
    used_handles: HashSet<String>,
    next_auto_id: usize,
    /// File-scope static `const int32_t` grid descriptor arrays.
    static_decls: Vec<String>,
    /// File-scope static event+int-arg pairs (`.rodata`) for clicks with integer arguments.
    evt_pairs: Vec<(String, i32)>,
    /// File-scope static event+str-arg pairs (`.rodata`) for clicks with string arguments.
    evt_str_pairs: Vec<(String, String)>,
    /// File-scope static two-way input sync specs (`.rodata`).
    input_sync_specs: Vec<InputSyncSpec>,
    /// Init statements executed once inside `<prefix>_init`.
    init_lines: Vec<String>,
    /// Dirty-bitmask-guarded updates executed inside `<prefix>_apply_dirty`.
    dirty_updates: Vec<DirtyUpdate>,
    /// Top-level screen switch branches (if multi-screen).
    screen_switches: Vec<ScreenSwitch>,
    /// Active radio-group / toggle-group context stack.
    group_ctx: Option<GroupCtx>,
    /// True when the immediate parent is a vertical `col` with LV_SIZE_CONTENT height
    /// (prevents LVGL flex-grow from collapsing vertical content containers to 0px).
    parent_auto_col: bool,
    /// Reactive `design {}` theme flags.
    has_design_theme: bool,
    has_dark_mode: bool,
    has_theme_name: bool,
    /// Lowered `on {}` handlers, `computed {}` functions, and `.Init` lifecycle.
    lowered_handlers: LoweredHandlers,
    /// Callback & helper usage flags (only emit used static helpers so -Wall -Werror stays clean).
    uses_click_cb: bool,
    uses_click_arg_cb: bool,
    uses_click_str_cb: bool,
    uses_slider_cb: bool,
    uses_checked_cb: bool,
    uses_dropdown_cb: bool,
    uses_roller_cb: bool,
    uses_tabview_cb: bool,
    uses_arc_cb: bool,
    uses_textarea_cb: bool,
    uses_input_sync_cb: bool,
    uses_streq: bool,
    uses_strlen: bool,
    uses_math_round: bool,
    uses_math_floor: bool,
    uses_math_abs: bool,
    uses_parse_float: bool,
    uses_fmt_float: bool,
    /// Production UI feature flags from LvglConfig.
    font_prefix: Option<String>,
    enable_keyboard: bool,
    enable_animations: bool,
    uses_vkbd: bool,
    uses_anim_reveal: bool,
}

impl WidgetLowerer {
    fn lower(widget: &AuraWidget, config: &LvglConfig) -> GenResult<Self> {
        let struct_name = c_ident(&widget.name);
        let prefix = to_lower_snake(&widget.name);
        let upper_prefix = to_upper_snake(&widget.name);

        let mut field_set = HashSet::new();
        let mut field_types = HashMap::new();
        let mut array_fields: HashMap<String, ArrayFieldMeta> = HashMap::new();

        for sv in &widget.state_vars {
            field_set.insert(sv.name.clone());
            // Detect fixed-size array model fields (explicit `[N]T` or constant array literal init).
            match (&sv.type_info, &sv.initial) {
                (Type::Array(arr), Expr::Array(elems)) => {
                    let elem_ty = (*arr.elem).clone();
                    let len = elems.len().max(1);
                    field_types.insert(sv.name.clone(), sv.type_info.clone());
                    array_fields.insert(
                        sv.name.clone(),
                        ArrayFieldMeta {
                            elem_ty,
                            len,
                            init_elems: elems.clone(),
                        },
                    );
                }
                (_, Expr::Array(elems)) if !elems.is_empty() => {
                    let elem_ty = match elems.first() {
                        Some(Expr::Str(_) | Expr::CStr(_)) => Type::StrSlice,
                        Some(Expr::Bool(_)) => Type::Bool,
                        Some(Expr::Float(_, _) | Expr::Double(_, _)) => Type::Float,
                        _ => Type::Int,
                    };
                    field_types.insert(sv.name.clone(), sv.type_info.clone());
                    array_fields.insert(
                        sv.name.clone(),
                        ArrayFieldMeta {
                            elem_ty,
                            len: elems.len(),
                            init_elems: elems.clone(),
                        },
                    );
                }
                _ => {
                    field_types.insert(sv.name.clone(), sv.type_info.clone());
                }
            }
        }

        let computed_map = analyze_computed(
            &widget.computed,
            &prefix,
            &field_set,
            &field_types,
            &array_fields,
        );

        let mut fields = Vec::new();
        let empty_loop = HashMap::new();
        let empty_locals = HashMap::new();
        let empty_fields = HashSet::new();
        let empty_types = HashMap::new();
        let empty_arrays = HashMap::new();
        let empty_computed = HashMap::new();
        let mut d0 = false;
        let mut d1 = false;
        let mut d2 = false;
        let mut d3 = false;
        let mut d4 = false;
        let mut dummy_deps = BTreeSet::new();
        for (idx, sv) in widget.state_vars.iter().enumerate() {
            let c_name = c_ident(&sv.name);
            let init_c = if array_fields.contains_key(&sv.name) {
                String::new()
            } else {
                let mut init_ctx = ExprCtx {
                    prefix: &prefix,
                    model_fields: &empty_fields,
                    model_types: &empty_types,
                    array_fields: &empty_arrays,
                    computed: &empty_computed,
                    loop_vars: &empty_loop,
                    local_types: &empty_locals,
                    uses_streq: &mut d0,
                    uses_math_round: &mut d1,
                    uses_math_floor: &mut d2,
                    uses_math_abs: &mut d3,
                    uses_strlen: &mut d4,
                };
                if matches!(sv.initial, Expr::Nil) {
                    c_default_for_type(&sv.type_info).to_string()
                } else {
                    expr_to_c_ctx(&sv.initial, &mut init_ctx, &mut dummy_deps)
                }
            };
            // Clamp dirty bit to 0..=31 so >32 model fields never cause UB shift in uint32_t.
            let bit = (idx as u32).min(31);
            fields.push((sv.name.clone(), c_name, sv.type_info.clone(), init_c, bit));
        }

        let mut events = Vec::new();
        let mut event_map = HashMap::new();
        let mut msg_param_types: HashMap<String, Vec<Type>> = HashMap::new();
        let mut next_evt_id: i32 = 1;
        for msg in &widget.messages {
            for variant in &msg.variants {
                msg_param_types.insert(variant.name.clone(), variant.payload.clone());
                if event_map.contains_key(&variant.name) {
                    continue;
                }
                let enum_ident = format!("{}_EVT_{}", upper_prefix, to_upper_snake(&variant.name));
                event_map.insert(variant.name.clone(), enum_ident.clone());
                events.push((variant.name.clone(), enum_ident, next_evt_id));
                next_evt_id += 1;
            }
        }
        // Also pre-register any handler keys (e.g. parser-minted inline lambdas `__lambda_0`
        // or undeclared `.Tick` handlers) so `lower_handlers` finds them.
        for pattern in widget.handlers.keys() {
            let v = normalize_handler_variant(pattern);
            if !v.is_empty() && !event_map.contains_key(&v) {
                let enum_ident = format!("{}_EVT_{}", upper_prefix, to_upper_snake(&v));
                event_map.insert(v.clone(), enum_ident.clone());
                events.push((v, enum_ident, next_evt_id));
                next_evt_id += 1;
            }
        }

        let has_dark_mode = field_set.contains("dark_mode");
        let has_theme_name = field_set.contains("theme_name");
        let has_design_theme = !widget.design.is_empty() && (has_dark_mode || has_theme_name);

        let mut lowerer = Self {
            struct_name,
            prefix,
            upper_prefix,
            fields,
            field_set,
            field_types,
            array_fields,
            computed_map,
            loop_vars: HashMap::new(),
            events,
            event_map,
            msg_param_types,
            handles: Vec::new(),
            chart_series: Vec::new(),
            timers: Vec::new(),
            used_handles: HashSet::new(),
            next_auto_id: 0,
            static_decls: Vec::new(),
            evt_pairs: Vec::new(),
            evt_str_pairs: Vec::new(),
            input_sync_specs: Vec::new(),
            init_lines: Vec::new(),
            dirty_updates: Vec::new(),
            screen_switches: Vec::new(),
            group_ctx: None,
            parent_auto_col: false,
            has_design_theme,
            has_dark_mode,
            has_theme_name,
            lowered_handlers: LoweredHandlers {
                computed_fns: String::new(),
                dispatch_body: String::new(),
                init_model_body: None,
                has_handlers: false,
            },
            uses_click_cb: false,
            uses_click_arg_cb: false,
            uses_click_str_cb: false,
            uses_slider_cb: false,
            uses_checked_cb: false,
            uses_dropdown_cb: false,
            uses_roller_cb: false,
            uses_tabview_cb: false,
            uses_arc_cb: false,
            uses_textarea_cb: false,
            uses_input_sync_cb: false,
            uses_streq: false,
            uses_strlen: false,
            uses_math_round: false,
            uses_math_floor: false,
            uses_math_abs: false,
            uses_parse_float: false,
            uses_fmt_float: false,
            font_prefix: config.font_prefix.clone(),
            enable_keyboard: config.enable_keyboard,
            enable_animations: config.enable_animations,
            uses_vkbd: false,
            uses_anim_reveal: false,
        };

        lowerer.lower_root(&widget.view_tree)?;

        // Collect LVGL timers from `timer { ... }` blocks and `tick_interval` / `.Tick`.
        for (idx, t) in widget.timers.iter().enumerate() {
            let evt_enum = lowerer.resolve_event_enum(&t.event);
            let when_c = t.when.as_ref().map(|w| {
                let mut d = BTreeSet::new();
                lowerer.eval_cond(w, &mut d)
            });
            lowerer.timers.push(TimerSpec {
                handle: format!("timer_{}", idx),
                event_enum: evt_enum,
                every_ms: t.every_ms.max(16) as u32,
                when_cond_c: when_c,
            });
        }
        if lowerer.timers.is_empty() {
            if let Some(ms) = widget.tick_interval {
                let has_tick = lowerer.event_map.contains_key("Tick");
                if has_tick {
                    let evt_enum = lowerer.resolve_event_enum("Tick");
                    lowerer.timers.push(TimerSpec {
                        handle: "timer_0".to_string(),
                        event_enum: evt_enum,
                        every_ms: ms.max(16),
                        when_cond_c: None,
                    });
                }
            }
        }

        // Lower `computed {}`, `on {}` handlers, and `.Init` lifecycle.
        let lowered = lower_handlers(
            &lowerer.struct_name,
            &lowerer.prefix,
            &lowerer.upper_prefix,
            &lowerer.field_set,
            &lowerer.field_types,
            &lowerer.array_fields,
            &widget.computed,
            &lowerer.computed_map,
            &lowerer.event_map,
            &lowerer.msg_param_types,
            &widget.handlers,
            &widget.handler_params,
            &widget.lifecycle,
            &mut lowerer.uses_streq,
            &mut lowerer.uses_math_round,
            &mut lowerer.uses_math_floor,
            &mut lowerer.uses_math_abs,
            &mut lowerer.uses_strlen,
        );
        lowerer.lowered_handlers = lowered;

        Ok(lowerer)
    }

    fn eval_expr(&mut self, expr: &Expr, deps: &mut BTreeSet<String>) -> String {
        let empty_locals = HashMap::new();
        let mut ctx = ExprCtx {
            prefix: &self.prefix,
            model_fields: &self.field_set,
            model_types: &self.field_types,
            array_fields: &self.array_fields,
            computed: &self.computed_map,
            loop_vars: &self.loop_vars,
            local_types: &empty_locals,
            uses_streq: &mut self.uses_streq,
            uses_math_round: &mut self.uses_math_round,
            uses_math_floor: &mut self.uses_math_floor,
            uses_math_abs: &mut self.uses_math_abs,
            uses_strlen: &mut self.uses_strlen,
        };
        expr_to_c_ctx(expr, &mut ctx, deps)
    }

    fn eval_cond(&mut self, cond: &str, deps: &mut BTreeSet<String>) -> String {
        let empty_locals = HashMap::new();
        let mut ctx = ExprCtx {
            prefix: &self.prefix,
            model_fields: &self.field_set,
            model_types: &self.field_types,
            array_fields: &self.array_fields,
            computed: &self.computed_map,
            loop_vars: &self.loop_vars,
            local_types: &empty_locals,
            uses_streq: &mut self.uses_streq,
            uses_math_round: &mut self.uses_math_round,
            uses_math_floor: &mut self.uses_math_floor,
            uses_math_abs: &mut self.uses_math_abs,
            uses_strlen: &mut self.uses_strlen,
        };
        cond_str_to_c_ctx(cond, &mut ctx, deps)
    }

    fn eval_fstr(
        &mut self,
        fstr: &auto_ui_dialect::ir::FStr,
        deps: &mut BTreeSet<String>,
    ) -> (String, Vec<String>) {
        let empty_locals = HashMap::new();
        let mut ctx = ExprCtx {
            prefix: &self.prefix,
            model_fields: &self.field_set,
            model_types: &self.field_types,
            array_fields: &self.array_fields,
            computed: &self.computed_map,
            loop_vars: &self.loop_vars,
            local_types: &empty_locals,
            uses_streq: &mut self.uses_streq,
            uses_math_round: &mut self.uses_math_round,
            uses_math_floor: &mut self.uses_math_floor,
            uses_math_abs: &mut self.uses_math_abs,
            uses_strlen: &mut self.uses_strlen,
        };
        fstr_to_fmt_ctx(fstr, &mut ctx, deps)
    }

    fn eval_interp(&mut self, template: &str, deps: &mut BTreeSet<String>) -> (String, Vec<String>) {
        let empty_locals = HashMap::new();
        let mut ctx = ExprCtx {
            prefix: &self.prefix,
            model_fields: &self.field_set,
            model_types: &self.field_types,
            array_fields: &self.array_fields,
            computed: &self.computed_map,
            loop_vars: &self.loop_vars,
            local_types: &empty_locals,
            uses_streq: &mut self.uses_streq,
            uses_math_round: &mut self.uses_math_round,
            uses_math_floor: &mut self.uses_math_floor,
            uses_math_abs: &mut self.uses_math_abs,
            uses_strlen: &mut self.uses_strlen,
        };
        interpolated_to_fmt_ctx(template, &mut ctx, deps)
    }

    fn infer_type(&self, expr: &Expr) -> Type {
        let empty_locals = HashMap::new();
        let (mut d0, mut d1, mut d2, mut d3, mut d4) = (false, false, false, false, false);
        let ctx = ExprCtx {
            prefix: &self.prefix,
            model_fields: &self.field_set,
            model_types: &self.field_types,
            array_fields: &self.array_fields,
            computed: &self.computed_map,
            loop_vars: &self.loop_vars,
            local_types: &empty_locals,
            uses_streq: &mut d0,
            uses_math_round: &mut d1,
            uses_math_floor: &mut d2,
            uses_math_abs: &mut d3,
            uses_strlen: &mut d4,
        };
        infer_expr_type(expr, &ctx)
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

    fn alloc_evt_str_pair(&mut self, enum_ident: String, str_arg: String) -> usize {
        self.uses_click_str_cb = true;
        let idx = self.evt_str_pairs.len();
        self.evt_str_pairs.push((enum_ident, str_arg));
        idx
    }

    fn alloc_input_sync(&mut self, spec: InputSyncSpec) -> usize {
        self.uses_input_sync_cb = true;
        let idx = self.input_sync_specs.len();
        self.input_sync_specs.push(spec);
        idx
    }

    fn resolve_event_enum(&mut self, raw_handler: &str) -> String {
        let stripped = normalize_handler_variant(raw_handler);
        if let Some(existing) = self.event_map.get(&stripped) {
            return existing.clone();
        }
        let next_id = (self.events.len() as i32) + 1;
        let enum_ident = format!("{}_EVT_{}", self.upper_prefix, to_upper_snake(&stripped));
        self.event_map
            .insert(stripped.clone(), enum_ident.clone());
        self.events.push((stripped, enum_ident.clone(), next_id));
        enum_ident
    }

    /// Evaluate an event parameter string (from `AuraEvent::params`, e.g. `"\"basic\""`, `"7"`, `"i"`)
    /// into either an int constant or a string constant (consulting active `loop_vars`).
    fn eval_event_param_int(&self, raw: &str) -> Option<i32> {
        let s = raw.trim();
        if let Ok(v) = s.parse::<i32>() {
            return Some(v);
        }
        if let Some(LoopVal::Int(v)) = self.loop_vars.get(s) {
            return Some(*v);
        }
        if let Some((l, r)) = s.split_once('+') {
            return Some(self.eval_event_param_int(l)? + self.eval_event_param_int(r)?);
        }
        if let Some((l, r)) = s.rsplit_once('-') {
            if !l.trim().is_empty() {
                return Some(self.eval_event_param_int(l)? - self.eval_event_param_int(r)?);
            }
        }
        None
    }

    fn eval_event_param_str(&self, raw: &str) -> Option<String> {
        let s = raw.trim();
        if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
            return Some(s[1..s.len() - 1].to_string());
        }
        if let Some(LoopVal::Str(v)) = self.loop_vars.get(s) {
            return Some(v.clone());
        }
        None
    }

    /// Attach a click handler (`onclick`) supporting 0-arg, 1-int-arg, 2-int-arg (packed),
    /// 1-str-arg (`.SetMode("basic")`), or explicit `arg:` prop.
    fn wire_click_event(
        &mut self,
        obj: &str,
        ev: &AuraEvent,
        props: &HashMap<String, AuraPropValue>,
    ) {
        let enum_ident = self.resolve_event_enum(&ev.handler);
        if ev.params.len() == 2 {
            if let (Some(x), Some(y)) = (
                self.eval_event_param_int(&ev.params[0]),
                self.eval_event_param_int(&ev.params[1]),
            ) {
                let packed = (x << 16) | (y & 0xffff);
                let pair_idx = self.alloc_evt_pair(enum_ident, packed);
                self.init_lines.push(format!(
                    "lv_obj_add_event_cb({}, {}_on_click_arg, LV_EVENT_CLICKED, (void *)&{}_evt_pairs[{}]);",
                    obj, self.prefix, self.prefix, pair_idx
                ));
                self.init_lines
                    .push(format!("lv_obj_set_user_data({}, ui);", obj));
                return;
            }
        }
        if ev.params.len() == 1 {
            if let Some(sv) = self.eval_event_param_str(&ev.params[0]) {
                let pair_idx = self.alloc_evt_str_pair(enum_ident, sv);
                self.init_lines.push(format!(
                    "lv_obj_add_event_cb({}, {}_on_click_str, LV_EVENT_CLICKED, (void *)&{}_evt_str_pairs[{}]);",
                    obj, self.prefix, self.prefix, pair_idx
                ));
                self.init_lines
                    .push(format!("lv_obj_set_user_data({}, ui);", obj));
                return;
            }
            if let Some(iv) = self.eval_event_param_int(&ev.params[0]) {
                let pair_idx = self.alloc_evt_pair(enum_ident, iv);
                self.init_lines.push(format!(
                    "lv_obj_add_event_cb({}, {}_on_click_arg, LV_EVENT_CLICKED, (void *)&{}_evt_pairs[{}]);",
                    obj, self.prefix, self.prefix, pair_idx
                ));
                self.init_lines
                    .push(format!("lv_obj_set_user_data({}, ui);", obj));
                return;
            }
        }
        if let Some(arg_val) = self.extract_int_prop(props, "arg") {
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

    /// Resolve a compile-time bounded `for` iterable into static `LoopVal` items.
    fn resolve_for_items(&self, iterable: &str) -> GenResult<Vec<LoopVal>> {
        let s = iterable.trim();
        // 1. Inclusive range `a..=b` or exclusive range `a..b`
        if let Some((lhs, rhs)) = s.split_once("..=") {
            if let (Ok(a), Ok(b)) = (lhs.trim().parse::<i32>(), rhs.trim().parse::<i32>()) {
                let count = (b - a + 1).max(0) as usize;
                if count > 256 {
                    return Err(GenError::UnsupportedStmt(format!(
                        "a2lvgl bounded `for` loop `{}` exceeds static cap (256)",
                        s
                    )));
                }
                return Ok((a..=b).map(LoopVal::Int).collect());
            }
        } else if let Some((lhs, rhs)) = s.split_once("..") {
            if let (Ok(a), Ok(b)) = (lhs.trim().parse::<i32>(), rhs.trim().parse::<i32>()) {
                let count = (b - a).max(0) as usize;
                if count > 256 {
                    return Err(GenError::UnsupportedStmt(format!(
                        "a2lvgl bounded `for` loop `{}` exceeds static cap (256)",
                        s
                    )));
                }
                return Ok((a..b).map(LoopVal::Int).collect());
            }
        }
        // 2. Fixed-size model array `.field`
        let bare = s.strip_prefix('.').unwrap_or(s);
        if let Some(am) = self.array_fields.get(bare) {
            if am.len > 256 {
                return Err(GenError::UnsupportedStmt(format!(
                    "a2lvgl bounded `for` array `{}` exceeds static cap (256)",
                    s
                )));
            }
            let mut items = Vec::with_capacity(am.len);
            for i in 0..am.len {
                items.push(LoopVal::FieldElem {
                    field: bare.to_string(),
                    idx: i,
                    elem_ty: am.elem_ty.clone(),
                });
            }
            return Ok(items);
        }
        // 3. Inline array literal `["a", "b"]` or `[1, 2, 3]`
        if s.starts_with('[') && s.ends_with(']') {
            let inner = s[1..s.len() - 1].trim();
            if inner.is_empty() {
                return Ok(Vec::new());
            }
            let mut items = Vec::new();
            for part in inner.split(',') {
                let tok = part.trim();
                if tok.len() >= 2 && tok.starts_with('"') && tok.ends_with('"') {
                    items.push(LoopVal::Str(tok[1..tok.len() - 1].to_string()));
                } else if let Ok(v) = tok.parse::<i32>() {
                    items.push(LoopVal::Int(v));
                }
            }
            if !items.is_empty() {
                return Ok(items);
            }
        }
        Err(GenError::UnsupportedStmt(format!(
            "a2lvgl static profile requires a bounded `for` iterable (range `0..N`, inline `[...]`, or fixed model array), got `{}`",
            s
        )))
    }

    fn extract_str_prop(&self, props: &HashMap<String, AuraPropValue>, key: &str) -> Option<String> {
        match props.get(key) {
            Some(AuraPropValue::Expr(e)) => eval_const_str_with_loop(e, &self.loop_vars),
            _ => None,
        }
    }

    fn extract_int_prop(&self, props: &HashMap<String, AuraPropValue>, key: &str) -> Option<i32> {
        match props.get(key) {
            Some(AuraPropValue::Expr(e)) => eval_const_int_with_loop(e, &self.loop_vars),
            _ => None,
        }
    }

    fn extract_bool_prop(props: &HashMap<String, AuraPropValue>, key: &str) -> Option<bool> {
        match props.get(key) {
            Some(AuraPropValue::Expr(Expr::Bool(b))) => Some(*b),
            _ => None,
        }
    }

    fn extract_id_prop(&self, props: &HashMap<String, AuraPropValue>) -> Option<String> {
        self.extract_str_prop(props, "id")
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
        if let Some(ref fp) = self.font_prefix {
            self.init_lines.push(format!(
                "lv_obj_set_style_text_font(ui->{}, &{}_16, 0);",
                root_handle, fp
            ));
        }
        // If widget uses design theme tokens, make the root screen itself react to bg-background + text-foreground.
        if self.has_design_theme {
            let root_obj = format!("ui->{}", root_handle);
            self.apply_style_str(&root_obj, "bg-background text-foreground");
        }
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
                let cond_c = self.eval_cond(condition, &mut deps);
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
                let cond_c = self.eval_cond(condition, &mut deps);
                for child in then_body {
                    let handle = self.lower_child_for_visibility(child, parent_expr)?;
                    let obj = format!("ui->{}", handle);
                    let mut lines = Vec::new();
                    lines.push(format!("if ({}) {{", cond_c));
                    if self.enable_animations {
                        self.uses_anim_reveal = true;
                        lines.push(format!(
                            "    if (lv_obj_has_flag({}, LV_OBJ_FLAG_HIDDEN)) {{ lv_obj_remove_flag({}, LV_OBJ_FLAG_HIDDEN); {}_anim_reveal({}, ui->dirty_applies); }}",
                            obj, obj, self.prefix, obj
                        ));
                    } else {
                        lines.push(format!("    lv_obj_remove_flag({}, LV_OBJ_FLAG_HIDDEN);", obj));
                    }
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
                        if self.enable_animations {
                            self.uses_anim_reveal = true;
                            lines.push(format!(
                                "    if (lv_obj_has_flag({}, LV_OBJ_FLAG_HIDDEN)) {{ lv_obj_remove_flag({}, LV_OBJ_FLAG_HIDDEN); {}_anim_reveal({}, ui->dirty_applies); }}",
                                obj, obj, self.prefix, obj
                            ));
                        } else {
                            lines.push(format!("    lv_obj_remove_flag({}, LV_OBJ_FLAG_HIDDEN);", obj));
                        }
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
            AuraNode::ForLoop {
                var,
                index,
                iterable,
                body,
                ..
            } => {
                let items = self.resolve_for_items(iterable)?;
                let prev_var = self.loop_vars.get(var).cloned();
                let prev_idx = index
                    .as_ref()
                    .and_then(|k| self.loop_vars.get(k).cloned());
                for (i, val) in items.into_iter().enumerate() {
                    self.loop_vars.insert(var.clone(), val);
                    if let Some(idx_name) = index {
                        self.loop_vars.insert(idx_name.clone(), LoopVal::Int(i as i32));
                    }
                    for child in body {
                        self.lower_node(child, parent_expr)?;
                    }
                }
                if let Some(old) = prev_var {
                    self.loop_vars.insert(var.clone(), old);
                } else {
                    self.loop_vars.remove(var);
                }
                if let Some(idx_name) = index {
                    if let Some(old) = prev_idx {
                        self.loop_vars.insert(idx_name.clone(), old);
                    } else {
                        self.loop_vars.remove(idx_name);
                    }
                }
                Ok(())
            }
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

        let id_prop = self.extract_id_prop(props);
        let tag_l = tag.to_ascii_lowercase();

        match tag_l.as_str() {
            // ======================== Text / Headings / Links ========================
            "text" | "label" | "h1" | "h2" | "h3" | "h4" | "p" | "span" | "a" => {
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
                    "a" => {
                        self.init_lines.push(format!(
                            "lv_obj_set_style_text_decor({}, LV_TEXT_DECOR_UNDERLINE, 0);",
                            obj
                        ));
                        self.init_lines.push(format!(
                            "lv_obj_set_style_text_color({}, lv_color_hex(0x2563ebu), 0);",
                            obj
                        ));
                    }
                    _ => {}
                }
                self.apply_style_props(&obj, props);
                if let Some(AuraPropValue::Expr(expr)) =
                    props.get("text").or_else(|| props.get("arg0"))
                {
                    self.apply_label_expr(&obj, expr);
                } else if let Some(AuraNode::Text(content)) = children.first() {
                    self.apply_text_content(&obj, content);
                } else if !children.is_empty() {
                    for child in children {
                        self.lower_node(child, &obj)?;
                    }
                }
                if let Some(ev) = aura_events_get_base(events, "onclick") {
                    self.init_lines
                        .push(format!("lv_obj_add_flag({}, LV_OBJ_FLAG_CLICKABLE);", obj));
                    self.wire_click_event(&obj, ev, props);
                }
                Ok(handle)
            }

            // ======================== Image (MCU vector/avatar placeholder) ========================
            "image" | "img" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "img");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_size({}, 80, 80);", obj));
                self.init_lines.push(format!(
                    "lv_obj_set_style_bg_color({}, lv_color_hex(0x2563ebu), 0);",
                    obj
                ));
                self.init_lines
                    .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_border_width({}, 2, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_radius({}, LV_RADIUS_CIRCLE, 0);", obj));
                self.apply_style_props(&obj, props);
                let ico_h = self.alloc_handle(Some(&format!("{}_ico", handle)), "imgi");
                self.init_lines
                    .push(format!("ui->{} = lv_label_create({});", ico_h, obj));
                self.init_lines
                    .push(format!("lv_label_set_text(ui->{}, LV_SYMBOL_IMAGE);", ico_h));
                self.init_lines.push(format!(
                    "lv_obj_set_style_text_font(ui->{}, &lv_font_montserrat_24, 0);",
                    ico_h
                ));
                self.init_lines.push(format!(
                    "lv_obj_set_style_text_color(ui->{}, lv_color_hex(0xffffffu), 0);",
                    ico_h
                ));
                self.init_lines
                    .push(format!("lv_obj_center(ui->{});", ico_h));
                Ok(handle)
            }

            // ======================== SVG Placeholder (MCU vector dial/frame) ========================
            "svg" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "svg");
                let obj = format!("ui->{}", handle);
                self.init_lines
                    .push(format!("{} = lv_obj_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_obj_remove_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_size({}, 200, 200);", obj));
                self.init_lines.push(format!(
                    "lv_obj_set_style_bg_color({}, lv_color_hex(0x111827u), 0);",
                    obj
                ));
                self.init_lines
                    .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_radius({}, LV_RADIUS_CIRCLE, 0);", obj));
                self.init_lines
                    .push(format!("lv_obj_set_style_border_width({}, 3, 0);", obj));
                self.init_lines.push(format!(
                    "lv_obj_set_style_border_color({}, lv_color_hex(0x374151u), 0);",
                    obj
                ));
                self.apply_style_props(&obj, props);
                Ok(handle)
            }

            // ======================== Icon (LV_SYMBOL_*) ========================
            "icon" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "ico");
                let obj = format!("ui->{}", handle);
                let name = self
                    .extract_str_prop(props, "name")
                    .or_else(|| self.extract_str_prop(props, "arg0"))
                    .unwrap_or_else(|| "bullet".to_string());
                let sym = icon_name_to_lv_symbol(&name);
                self.init_lines
                    .push(format!("{} = lv_label_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_label_set_text({}, {});", obj, sym));
                if let Some(sz) = self.extract_int_prop(props, "size") {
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
                    self.wire_click_event(&obj, ev, props);
                }

                let lbl_pref = Some(format!("{}_lbl", handle));
                let lbl_handle = self.alloc_handle(lbl_pref.as_deref(), "blbl");
                let lbl_obj = format!("ui->{}", lbl_handle);
                self.init_lines
                    .push(format!("{} = lv_label_create({});", lbl_obj, obj));
                // Inherit text color from button when button specifies semantic/custom text color, else crisp white.
                let has_text_style = props
                    .get("style")
                    .or_else(|| props.get("class"))
                    .and_then(|v| match v {
                        AuraPropValue::Expr(e) => eval_const_str_with_loop(e, &self.loop_vars),
                        _ => None,
                    })
                    .map(|s| s.split_whitespace().any(|t| t.starts_with("text-")))
                    .unwrap_or(false);
                if !has_text_style {
                    self.init_lines.push(format!(
                        "lv_obj_set_style_text_color({}, lv_color_hex(0xffffffu), 0);",
                        lbl_obj
                    ));
                }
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
                let label = self
                    .extract_str_prop(props, "label")
                    .or_else(|| self.extract_str_prop(props, "text"))
                    .or_else(|| self.extract_str_prop(props, "arg0"))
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
                    let cond_c = self.eval_expr(chk_expr, &mut deps);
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
                if let Some(ph) = self.extract_str_prop(props, "placeholder") {
                    self.init_lines.push(format!(
                        "lv_textarea_set_placeholder_text({}, {});",
                        obj,
                        c_str_lit(&ph)
                    ));
                }
                if Self::extract_bool_prop(props, "password") == Some(true)
                    || self.extract_str_prop(props, "type").as_deref() == Some("password")
                {
                    self.init_lines
                        .push(format!("lv_textarea_set_password_mode({}, true);", obj));
                }
                if let Some(max_len) = self.extract_int_prop(props, "max_len") {
                    if max_len > 0 {
                        self.init_lines.push(format!(
                            "lv_textarea_set_max_length({}, {}u);",
                            obj, max_len
                        ));
                    }
                }
                if self.has_design_theme {
                    self.apply_style_str(&obj, "bg-background text-foreground border border-border");
                }
                self.init_lines
                    .push(format!("lv_obj_set_width({}, LV_PCT(100));", obj));
                self.apply_style_props(&obj, props);

                // Detect two-way `value: .field` binding.
                let bound_field: Option<(String, Type)> = props
                    .get("value")
                    .or_else(|| props.get("text"))
                    .and_then(|v| match v {
                        AuraPropValue::Expr(e) => extract_model_field_name(e, &self.field_set),
                        _ => None,
                    })
                    .map(|f| {
                        let ty = self.field_types.get(&f).cloned().unwrap_or(Type::StrSlice);
                        (f, ty)
                    });

                if let Some(AuraPropValue::Expr(val_expr)) =
                    props.get("value").or_else(|| props.get("text"))
                {
                    if let Some(s) = eval_const_str_with_loop(val_expr, &self.loop_vars) {
                        self.init_lines.push(format!(
                            "lv_textarea_set_text({}, {});",
                            obj,
                            c_str_lit(&s)
                        ));
                    } else {
                        let mut deps = BTreeSet::new();
                        let val_ty = self.infer_type(val_expr);
                        let val_c = self.eval_expr(val_expr, &mut deps);
                        let lines = if is_float_type(&val_ty) {
                            self.uses_fmt_float = true;
                            self.uses_streq = true;
                            vec![
                                format!(
                                    "{{ char _fb[32]; {}_fmt_float(_fb, sizeof(_fb), (float)({})); if (!{}_streq(lv_textarea_get_text({}), _fb)) {{ lv_textarea_set_text({}, _fb); }} }}",
                                    self.prefix, val_c, self.prefix, obj, obj
                                ),
                            ]
                        } else if is_str_type(&val_ty) {
                            self.uses_streq = true;
                            vec![format!(
                                "{{ const char *_s = ({0}) ? ({0}) : \"\"; if (!{1}_streq(lv_textarea_get_text({2}), _s)) {{ lv_textarea_set_text({2}, _s); }} }}",
                                val_c, self.prefix, obj
                            )]
                        } else {
                            vec![format!(
                                "{{ char _ib[24]; lv_snprintf(_ib, sizeof(_ib), \"%d\", (int)({})); lv_textarea_set_text({}, _ib); }}",
                                val_c, obj
                            )]
                        };
                        if deps.is_empty() {
                            self.init_lines.extend(lines);
                        } else {
                            self.dirty_updates.push(DirtyUpdate { deps, lines });
                        }
                    }
                }

                let ev_input = aura_events_get_base(events, "oninput")
                    .or_else(|| aura_events_get_base(events, "onchange"));
                if let Some(ev) = ev_input {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    if let Some((ref bf, ref bty)) = bound_field {
                        if is_float_type(bty) {
                            self.uses_parse_float = true;
                        }
                        let sync_idx = self.alloc_input_sync(InputSyncSpec {
                            event_enum: enum_ident,
                            field_c: c_ident(bf),
                            field_dirty_macro: format!(
                                "{}_DIRTY_{}",
                                self.upper_prefix,
                                to_upper_snake(bf)
                            ),
                            field_ty: bty.clone(),
                        });
                        self.init_lines.push(format!(
                            "lv_obj_add_event_cb({}, {}_on_input_sync, LV_EVENT_VALUE_CHANGED, (void *)&{}_input_syncs[{}]);",
                            obj, self.prefix, self.prefix, sync_idx
                        ));
                        self.init_lines
                            .push(format!("lv_obj_set_user_data({}, ui);", obj));
                    } else {
                        self.uses_textarea_cb = true;
                        self.init_lines.push(format!(
                            "lv_obj_add_event_cb({}, {}_on_textarea, LV_EVENT_VALUE_CHANGED, (void *)(intptr_t){});",
                            obj, self.prefix, enum_ident
                        ));
                        self.init_lines
                            .push(format!("lv_obj_set_user_data({}, ui);", obj));
                    }
                } else if let Some((bf, bty)) = bound_field {
                    // Two-way value binding even without explicit oninput handler!
                    if is_float_type(&bty) {
                        self.uses_parse_float = true;
                    }
                    let sync_idx = self.alloc_input_sync(InputSyncSpec {
                        event_enum: format!("{}_EVT_NONE", self.upper_prefix),
                        field_c: c_ident(&bf),
                        field_dirty_macro: format!(
                            "{}_DIRTY_{}",
                            self.upper_prefix,
                            to_upper_snake(&bf)
                        ),
                        field_ty: bty,
                    });
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_input_sync, LV_EVENT_VALUE_CHANGED, (void *)&{}_input_syncs[{}]);",
                        obj, self.prefix, self.prefix, sync_idx
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", obj));
                }
                if let Some(ev) = aura_events_get_base(events, "onsubmit")
                    .or_else(|| aura_events_get_base(events, "onenter"))
                {
                    let enum_ident = self.resolve_event_enum(&ev.handler);
                    self.uses_textarea_cb = true;
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_textarea, LV_EVENT_READY, (void *)(intptr_t){});",
                        obj, self.prefix, enum_ident
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", obj));
                }
                if self.enable_keyboard {
                    self.uses_vkbd = true;
                    self.init_lines.push("#if LV_USE_KEYBOARD".to_string());
                    self.init_lines.push(format!(
                        "lv_obj_add_event_cb({}, {}_on_ta_focus, LV_EVENT_FOCUSED, NULL);",
                        obj, self.prefix
                    ));
                    self.init_lines
                        .push(format!("lv_obj_set_user_data({}, ui);", obj));
                    self.init_lines.push("#endif".to_string());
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
                    let val_c = self.eval_expr(val_expr, &mut deps);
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
                if let Some(rows) = self.extract_int_prop(props, "rows") {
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
                    let val_c = self.eval_expr(val_expr, &mut deps);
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
                if let Some(bar_sz) = self.extract_int_prop(props, "bar_size") {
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
                            let title = self.extract_str_prop(cprops, "title")
                                .or_else(|| self.extract_str_prop(cprops, "label"))
                                .or_else(|| self.extract_str_prop(cprops, "arg0"))
                                .unwrap_or_else(|| format!("Tab {}", tab_idx + 1));
                            let tab_id = self.extract_id_prop(cprops);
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
                    let val_c = self.eval_expr(val_expr, &mut deps);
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
                            let txt = self.extract_str_prop(cprops, "text")
                                .or_else(|| self.extract_str_prop(cprops, "label"))
                                .or_else(|| self.extract_str_prop(cprops, "arg0"))
                                .unwrap_or_default();
                            let h = self.alloc_handle(self.extract_id_prop(cprops).as_deref(), "lhdr");
                            self.init_lines.push(format!(
                                "ui->{} = lv_list_add_text({}, {});",
                                h,
                                obj,
                                c_str_lit(&txt)
                            ));
                            continue;
                        }
                        if ct == "list-item" || ct == "listitem" {
                            let txt = self.extract_str_prop(cprops, "text")
                                .or_else(|| self.extract_str_prop(cprops, "label"))
                                .or_else(|| self.extract_str_prop(cprops, "arg0"))
                                .or_else(|| {
                                    cchildren.first().and_then(|c| match c {
                                        AuraNode::Text(AuraTextContent::Literal(s)) => Some(s.clone()),
                                        _ => None,
                                    })
                                })
                                .unwrap_or_default();
                            let h = self.alloc_handle(self.extract_id_prop(cprops).as_deref(), "litem");
                            let item_obj = format!("ui->{}", h);
                            let label_expr = if let Some(icon_name) = self.extract_str_prop(cprops, "icon") {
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
                                self.wire_click_event(&item_obj, ev, cprops);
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
                let prev_auto_col = self.parent_auto_col;
                let has_explicit_h = props
                    .get("style")
                    .or_else(|| props.get("class"))
                    .and_then(|v| match v {
                        AuraPropValue::Expr(e) => eval_const_str_with_loop(e, &self.loop_vars),
                        _ => None,
                    })
                    .map(|s| {
                        s.split_whitespace().any(|t| {
                            t == "h-full"
                                || t == "h-screen"
                                || t == "min-h-screen"
                                || t.starts_with("h-[")
                        })
                    })
                    .unwrap_or(false)
                    || props.contains_key("h");
                self.parent_auto_col = matches!(tag_l.as_str(), "col" | "column" | "card" | "div")
                    && !as_screen
                    && !has_explicit_h;

                for child in children {
                    self.lower_node(child, &obj)?;
                }
                self.parent_auto_col = prev_auto_col;
                Ok(handle)
            }

            // ======================== Grid (LV_LAYOUT_GRID) ========================
            "grid" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "grid");
                let obj = format!("ui->{}", handle);
                let cols = self.extract_int_prop(props, "cols").unwrap_or(2).max(1) as usize;
                let mut item_count: usize = 0;
                for child in children {
                    if let AuraNode::ForLoop { iterable, body, .. } = child {
                        let n = self.resolve_for_items(iterable)?.len();
                        item_count += n * body.len().max(1);
                    } else {
                        item_count += 1;
                    }
                }
                let item_count = item_count.max(1);
                let rows = self.extract_int_prop(props, "rows")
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
                if let Some(gap) = self.extract_int_prop(props, "gap") {
                    self.init_lines
                        .push(format!("lv_obj_set_style_pad_gap({}, {}, 0);", obj, gap));
                }
                self.apply_style_props(&obj, props);

                let mut cell_idx: usize = 0;
                for child in children {
                    if let AuraNode::ForLoop {
                        var,
                        index,
                        iterable,
                        body,
                        ..
                    } = child
                    {
                        let items = self.resolve_for_items(iterable)?;
                        let prev_var = self.loop_vars.get(var).cloned();
                        let prev_idx = index
                            .as_ref()
                            .and_then(|k| self.loop_vars.get(k).cloned());
                        for (i, val) in items.into_iter().enumerate() {
                            self.loop_vars.insert(var.clone(), val);
                            if let Some(idx_name) = index {
                                self.loop_vars.insert(idx_name.clone(), LoopVal::Int(i as i32));
                            }
                            for bchild in body {
                                let c_pos = (cell_idx % cols) as i32;
                                let r_pos = (cell_idx / cols) as i32;
                                let (col_pos, row_pos, col_span, row_span) =
                                    if let AuraNode::Element { props: cp, .. } = bchild {
                                        (
                                            self.extract_int_prop(cp, "col").unwrap_or(c_pos),
                                            self.extract_int_prop(cp, "row").unwrap_or(r_pos),
                                            self.extract_int_prop(cp, "col_span").unwrap_or(1),
                                            self.extract_int_prop(cp, "row_span").unwrap_or(1),
                                        )
                                    } else {
                                        (c_pos, r_pos, 1, 1)
                                    };
                                let child_h = self.lower_child_for_visibility(bchild, &obj)?;
                                self.init_lines.push(format!(
                                    "lv_obj_set_grid_cell(ui->{}, LV_GRID_ALIGN_STRETCH, {}, {}, LV_GRID_ALIGN_START, {}, {});",
                                    child_h, col_pos, col_span, row_pos, row_span
                                ));
                                cell_idx += 1;
                            }
                        }
                        if let Some(old) = prev_var {
                            self.loop_vars.insert(var.clone(), old);
                        } else {
                            self.loop_vars.remove(var);
                        }
                        if let Some(idx_name) = index {
                            if let Some(old) = prev_idx {
                                self.loop_vars.insert(idx_name.clone(), old);
                            } else {
                                self.loop_vars.remove(idx_name);
                            }
                        }
                        continue;
                    }
                    let c_pos = (cell_idx % cols) as i32;
                    let r_pos = (cell_idx / cols) as i32;
                    let (col_pos, row_pos, col_span, row_span) =
                        if let AuraNode::Element { props: cp, .. } = child {
                            (
                                self.extract_int_prop(cp, "col").unwrap_or(c_pos),
                                self.extract_int_prop(cp, "row").unwrap_or(r_pos),
                                self.extract_int_prop(cp, "col_span").unwrap_or(1),
                                self.extract_int_prop(cp, "row_span").unwrap_or(1),
                            )
                        } else {
                            (c_pos, r_pos, 1, 1)
                        };
                    let child_h = self.lower_child_for_visibility(child, &obj)?;
                    self.init_lines.push(format!(
                        "lv_obj_set_grid_cell(ui->{}, LV_GRID_ALIGN_STRETCH, {}, {}, LV_GRID_ALIGN_START, {}, {});",
                        child_h, col_pos, col_span, row_pos, row_span
                    ));
                    cell_idx += 1;
                }
                Ok(handle)
            }

            // ======================== Separator / Divider / Spacer ========================
            "separator" | "divider" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "sep");
                let obj = format!("ui->{}", handle);
                let vertical = Self::extract_bool_prop(props, "vertical") == Some(true)
                    || self.extract_str_prop(props, "orientation").as_deref() == Some("vertical");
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
                        .push(format!("lv_obj_set_size({}, 0, 0);", obj));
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
                    self.extract_str_prop(props, "variant").unwrap_or_else(|| "secondary".into());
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
                let sz = self.extract_int_prop(props, "size").unwrap_or(48);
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

                    if let Some(title) = self.extract_str_prop(props, "title") {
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
                    let cond_c = self.eval_expr(open_expr, &mut deps);
                    let lines = if self.enable_animations {
                        self.uses_anim_reveal = true;
                        vec![
                            format!("if ({}) {{", cond_c),
                            format!(
                                "    if (lv_obj_has_flag({}, LV_OBJ_FLAG_HIDDEN)) {{ lv_obj_remove_flag({}, LV_OBJ_FLAG_HIDDEN); {}_anim_reveal({}, ui->dirty_applies); }}",
                                obj, obj, self.prefix, obj
                            ),
                            "} else {".to_string(),
                            format!("    lv_obj_add_flag({}, LV_OBJ_FLAG_HIDDEN);", obj),
                            "}".to_string(),
                        ]
                    } else {
                        vec![
                            format!("if ({}) {{", cond_c),
                            format!("    lv_obj_remove_flag({}, LV_OBJ_FLAG_HIDDEN);", obj),
                            "} else {".to_string(),
                            format!("    lv_obj_add_flag({}, LV_OBJ_FLAG_HIDDEN);", obj),
                            "}".to_string(),
                        ]
                    };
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
                if let Some(cw) = self.extract_int_prop(props, "col_width") {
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
                let year = self.extract_int_prop(props, "year").unwrap_or(2026);
                let month = self.extract_int_prop(props, "month").unwrap_or(12);
                let day = self.extract_int_prop(props, "day").unwrap_or(27);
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
                let ctype = self.extract_str_prop(props, "type")
                    .map(|s| chart_type_enum(&s))
                    .unwrap_or("LV_CHART_TYPE_LINE");
                let min_v = self.extract_int_prop(props, "min").unwrap_or(0);
                let max_v = self.extract_int_prop(props, "max").unwrap_or(100);
                let color_hex = self.extract_str_prop(props, "color")
                    .and_then(|s| parse_color_prop(&s))
                    .unwrap_or(0x38bdf8);

                let static_points: Vec<i32> = match props.get("points") {
                    Some(AuraPropValue::Expr(Expr::Array(elems))) => {
                        elems.iter().filter_map(eval_const_int).collect()
                    }
                    _ => Vec::new(),
                };
                let count = self.extract_int_prop(props, "count")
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
                    let val_c = self.eval_expr(val_expr, &mut deps);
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
                let min_v = self.extract_int_prop(props, "min").unwrap_or(0);
                let max_v = self.extract_int_prop(props, "max").unwrap_or(100);
                self.init_lines
                    .push(format!("{} = lv_arc_create({});", obj, parent_expr));
                self.init_lines
                    .push(format!("lv_arc_set_range({}, {}, {});", obj, min_v, max_v));
                if let Some(ind) = self.extract_str_prop(props, "indicator")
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
                    let val_c = self.eval_expr(val_expr, &mut deps);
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
                    Some(AuraPropValue::Expr(e)) => self.eval_expr(e, &mut val_deps),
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
                let item_val = self.extract_int_prop(props, "value").unwrap_or(0);
                let label = self.extract_str_prop(props, "label")
                    .or_else(|| self.extract_str_prop(props, "text"))
                    .or_else(|| self.extract_str_prop(props, "arg0"))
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
                let prev_auto_col = self.parent_auto_col;
                let has_explicit_h = props
                    .get("style")
                    .or_else(|| props.get("class"))
                    .and_then(|v| match v {
                        AuraPropValue::Expr(e) => eval_const_str_with_loop(e, &self.loop_vars),
                        _ => None,
                    })
                    .map(|s| {
                        s.split_whitespace().any(|t| {
                            t == "h-full"
                                || t == "h-screen"
                                || t == "min-h-screen"
                                || t.starts_with("h-[")
                        })
                    })
                    .unwrap_or(false)
                    || props.contains_key("h");
                self.parent_auto_col = matches!(tag_l.as_str(), "col" | "column" | "card" | "div")
                    && !as_screen
                    && !has_explicit_h;

                for child in children {
                    self.lower_node(child, &obj)?;
                }
                self.parent_auto_col = prev_auto_col;
                Ok(handle)
            }
            "accordion-item" | "accordionitem" => {
                let handle = self.alloc_handle(id_prop.as_deref(), "acci");
                let obj = format!("ui->{}", handle);
                let title = self.extract_str_prop(props, "title")
                    .or_else(|| self.extract_str_prop(props, "label"))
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
                    self.wire_click_event(&hdr_obj, ev, props);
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
                    let cond_c = self.eval_expr(open_expr, &mut deps);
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
                let min_v = self.extract_int_prop(props, "min").unwrap_or(0);
                let max_v = self.extract_int_prop(props, "max").unwrap_or(100);
                self.init_lines
                    .push(format!("lv_bar_set_range({}, {}, {});", obj, min_v, max_v));
                self.apply_style_props(&obj, props);
                if let Some(raw) = self.extract_str_prop(props, "indicator") {
                    if let Some(hex) = parse_color_prop(&raw) {
                        self.init_lines.push(format!(
                            "lv_obj_set_style_bg_color({}, lv_color_hex(0x{:06x}u), LV_PART_INDICATOR);",
                            obj, hex
                        ));
                    }
                }
                if let Some(AuraPropValue::Expr(val_expr)) = props.get("value") {
                    let mut deps = BTreeSet::new();
                    let val_c = self.eval_expr(val_expr, &mut deps);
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
                let min_v = self.extract_int_prop(props, "min").unwrap_or(0);
                let max_v = self.extract_int_prop(props, "max").unwrap_or(100);
                self.init_lines
                    .push(format!("lv_slider_set_range({}, {}, {});", obj, min_v, max_v));
                self.apply_style_props(&obj, props);
                if let Some(AuraPropValue::Expr(val_expr)) = props.get("value") {
                    let mut deps = BTreeSet::new();
                    let val_c = self.eval_expr(val_expr, &mut deps);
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
                    let cond_c = self.eval_expr(chk_expr, &mut deps);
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
                    if let Some(ref fp) = self.font_prefix {
                        self.init_lines.push(format!(
                            "lv_obj_set_style_text_font({}, &{}_16, 0);",
                            obj, fp
                        ));
                    }
                }

                match tag_l.as_str() {
                    "col" | "column" | "div" | "mouse-area" | "mousearea" => {
                        self.init_lines
                            .push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_COLUMN);", obj));
                        let child_needs_wfull = children.iter().any(|c| {
                            if let AuraNode::Element { props: cp, tag: ct, .. } = c {
                                if matches!(ct.as_str(), "input" | "textarea" | "progress" | "divider" | "separator") {
                                    return true;
                                }
                                cp.get("style")
                                    .or_else(|| cp.get("class"))
                                    .and_then(|v| match v {
                                        AuraPropValue::Expr(e) => eval_const_str_with_loop(e, &self.loop_vars),
                                        _ => None,
                                    })
                                    .map(|s| s.split_whitespace().any(|t| t == "w-full"))
                                    .unwrap_or(false)
                            } else {
                                false
                            }
                        });
                        if parent_expr == "ui->root" || child_needs_wfull {
                            self.init_lines
                                .push(format!("lv_obj_set_size({}, LV_PCT(100), LV_SIZE_CONTENT);", obj));
                        } else {
                            self.init_lines
                                .push(format!("lv_obj_set_size({}, LV_SIZE_CONTENT, LV_SIZE_CONTENT);", obj));
                        }
                        self.init_lines
                            .push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_TRANSP, 0);", obj));
                        self.init_lines
                            .push(format!("lv_obj_set_style_border_width({}, 0, 0);", obj));
                        self.init_lines
                            .push(format!("lv_obj_set_style_pad_all({}, 0, 0);", obj));
                    }
                    "row" => {
                        self.init_lines
                            .push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_ROW);", obj));
                        let child_has_flex1 = children.iter().any(|c| {
                            if let AuraNode::Element { props: cp, .. } = c {
                                cp.get("style")
                                    .or_else(|| cp.get("class"))
                                    .and_then(|v| match v {
                                        AuraPropValue::Expr(e) => eval_const_str_with_loop(e, &self.loop_vars),
                                        _ => None,
                                    })
                                    .map(|s| s.split_whitespace().any(|t| t == "flex-1"))
                                    .unwrap_or(false)
                            } else {
                                false
                            }
                        });
                        if child_has_flex1 {
                            self.init_lines
                                .push(format!("lv_obj_set_size({}, LV_PCT(100), LV_SIZE_CONTENT);", obj));
                        } else {
                            self.init_lines
                                .push(format!("lv_obj_set_size({}, LV_SIZE_CONTENT, LV_SIZE_CONTENT);", obj));
                        }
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

                if let Some(px) = self.extract_int_prop(props, "gap") {
                    self.init_lines
                        .push(format!("lv_obj_set_style_pad_gap({}, {}, 0);", obj, px));
                }
                if let Some(px) = self.extract_int_prop(props, "w") {
                    self.init_lines
                        .push(format!("lv_obj_set_width({}, {});", obj, px));
                }
                if let Some(px) = self.extract_int_prop(props, "h") {
                    self.init_lines
                        .push(format!("lv_obj_set_height({}, {});", obj, px));
                }
                if let Some(ev) = aura_events_get_base(events, "onclick") {
                    self.init_lines
                        .push(format!("lv_obj_add_flag({}, LV_OBJ_FLAG_CLICKABLE);", obj));
                    self.wire_click_event(&obj, ev, props);
                }

                let prev_auto_col = self.parent_auto_col;
                let has_explicit_h = props
                    .get("style")
                    .or_else(|| props.get("class"))
                    .and_then(|v| match v {
                        AuraPropValue::Expr(e) => eval_const_str_with_loop(e, &self.loop_vars),
                        _ => None,
                    })
                    .map(|s| {
                        s.split_whitespace().any(|t| {
                            t == "h-full"
                                || t == "h-screen"
                                || t == "min-h-screen"
                                || t.starts_with("h-[")
                        })
                    })
                    .unwrap_or(false)
                    || props.contains_key("h");
                self.parent_auto_col = matches!(tag_l.as_str(), "col" | "column" | "card" | "div")
                    && !as_screen
                    && !has_explicit_h;

                for child in children {
                    self.lower_node(child, &obj)?;
                }
                self.parent_auto_col = prev_auto_col;
                Ok(handle)
            }
        }
    }

    fn collect_options(
        &self,
        props: &HashMap<String, AuraPropValue>,
        children: &[AuraNode],
    ) -> String {
        if let Some(raw) = self.extract_str_prop(props, "options") {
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
                if let Some(s) = self
                    .extract_str_prop(cp, "label")
                    .or_else(|| self.extract_str_prop(cp, "text"))
                    .or_else(|| self.extract_str_prop(cp, "arg0"))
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
            if let Some(s) = eval_const_str_with_loop(expr, &self.loop_vars) {
                self.init_lines.push(format!(
                    "lv_table_set_cell_value({}, {}u, {}u, {});",
                    tbl_obj,
                    row,
                    col,
                    c_str_lit(&s)
                ));
            } else if let Expr::FStr(fstr) = expr {
                let mut deps = BTreeSet::new();
                let (fmt_lit, args) = self.eval_fstr(fstr, &mut deps);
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
                let ty = self.infer_type(expr);
                let c_expr = self.eval_expr(expr, &mut deps);
                let call = if is_str_type(&ty) {
                    format!(
                        "lv_table_set_cell_value({}, {}u, {}u, ({3}) ? ({3}) : \"\");",
                        tbl_obj, row, col, c_expr
                    )
                } else if is_float_type(&ty) {
                    format!(
                        "lv_table_set_cell_value_fmt({}, {}u, {}u, \"%.1f\", (double)({}));",
                        tbl_obj, row, col, c_expr
                    )
                } else {
                    format!(
                        "lv_table_set_cell_value_fmt({}, {}u, {}u, \"%d\", (int)({}));",
                        tbl_obj, row, col, c_expr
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
                let (fmt_lit, args) = self.eval_interp(template, &mut deps);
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
                let (fmt_lit, args) = self.eval_interp(template, &mut deps);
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
        if let Some(s) = eval_const_str_with_loop(expr, &self.loop_vars) {
            self.init_lines
                .push(format!("lv_label_set_text({}, {});", obj, c_str_lit(&s)));
            return;
        }
        if let Some(n) = eval_const_int_with_loop(expr, &self.loop_vars) {
            self.init_lines.push(format!(
                "lv_label_set_text({}, {});",
                obj,
                c_str_lit(&n.to_string())
            ));
            return;
        }
        if let Expr::FStr(fstr) = expr {
            let mut deps = BTreeSet::new();
            let (fmt_lit, args) = self.eval_fstr(fstr, &mut deps);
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
        let ty = self.infer_type(expr);
        let c_expr = self.eval_expr(expr, &mut deps);
        let call = if is_str_type(&ty) {
            format!("lv_label_set_text({}, ({1}) ? ({1}) : \"\");", obj, c_expr)
        } else if matches!(ty, Type::Bool) {
            format!(
                "lv_label_set_text({}, ({}) ? \"true\" : \"false\");",
                obj, c_expr
            )
        } else if is_float_type(&ty) {
            format!("lv_label_set_text_fmt({}, \"%.1f\", (double)({}));", obj, c_expr)
        } else {
            format!("lv_label_set_text_fmt({}, \"%d\", (int)({}));", obj, c_expr)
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

    fn apply_style_str(&mut self, obj: &str, style_str: &str) {
        let base_stmts = style_str_to_lvgl_stmts_themed(obj, style_str, ThemePalette::AutoLight);
        for st in base_stmts {
            if self.parent_auto_col && st.contains("lv_obj_set_flex_grow(") {
                continue;
            }
            self.init_lines.push(st);
        }

        if self.has_design_theme && has_semantic_tokens(style_str) {
            let mut deps = BTreeSet::new();
            if self.has_dark_mode {
                deps.insert("dark_mode".to_string());
            }
            if self.has_theme_name {
                deps.insert("theme_name".to_string());
            }
            let al = semantic_style_stmts(obj, style_str, ThemePalette::AutoLight);
            let ad = semantic_style_stmts(obj, style_str, ThemePalette::AutoDark);
            let sl = semantic_style_stmts(obj, style_str, ThemePalette::SolarizedLight);
            let sd = semantic_style_stmts(obj, style_str, ThemePalette::SolarizedDark);
            if !al.is_empty() {
                let mut lines = Vec::new();
                if self.has_theme_name && self.has_dark_mode {
                    self.uses_streq = true;
                    lines.push(format!(
                        "if ({}_streq(m->theme_name, \"Solarized\")) {{",
                        self.prefix
                    ));
                    lines.push("    if (m->dark_mode) {".to_string());
                    for s in sd {
                        lines.push(format!("        {}", s));
                    }
                    lines.push("    } else {".to_string());
                    for s in sl {
                        lines.push(format!("        {}", s));
                    }
                    lines.push("    }".to_string());
                    lines.push("} else if (m->dark_mode) {".to_string());
                    for s in ad {
                        lines.push(format!("    {}", s));
                    }
                    lines.push("} else {".to_string());
                    for s in al {
                        lines.push(format!("    {}", s));
                    }
                    lines.push("}".to_string());
                } else if self.has_dark_mode {
                    lines.push("if (m->dark_mode) {".to_string());
                    for s in ad {
                        lines.push(format!("    {}", s));
                    }
                    lines.push("} else {".to_string());
                    for s in al {
                        lines.push(format!("    {}", s));
                    }
                    lines.push("}".to_string());
                } else if self.has_theme_name {
                    self.uses_streq = true;
                    lines.push(format!(
                        "if ({}_streq(m->theme_name, \"Solarized\")) {{",
                        self.prefix
                    ));
                    for s in sl {
                        lines.push(format!("    {}", s));
                    }
                    lines.push("} else {".to_string());
                    for s in al {
                        lines.push(format!("    {}", s));
                    }
                    lines.push("}".to_string());
                }
                if !lines.is_empty() {
                    self.dirty_updates.push(DirtyUpdate { deps, lines });
                }
            }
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
                            let cond_c = self.eval_expr(&b.condition, &mut deps);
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

    fn emit_style_branch_expr(
        &mut self,
        obj: &str,
        expr: &Expr,
        indent: &str,
        deps: &mut BTreeSet<String>,
        lines: &mut Vec<String>,
    ) {
        if let Some(s) = eval_const_str_with_loop(expr, &self.loop_vars) {
            if self.has_design_theme && has_semantic_tokens(&s) && self.has_dark_mode {
                deps.insert("dark_mode".to_string());
                if self.has_theme_name {
                    deps.insert("theme_name".to_string());
                }
                let ad = style_str_to_lvgl_stmts_themed(obj, &s, ThemePalette::AutoDark);
                let al = style_str_to_lvgl_stmts_themed(obj, &s, ThemePalette::AutoLight);
                lines.push(format!("{}if (m->dark_mode) {{", indent));
                for st in ad {
                    lines.push(format!("{}    {}", indent, st));
                }
                lines.push(format!("{}}} else {{", indent));
                for st in al {
                    lines.push(format!("{}    {}", indent, st));
                }
                lines.push(format!("{}}}", indent));
            } else {
                for st in style_str_to_lvgl_stmts(obj, &s) {
                    lines.push(format!("{}{}", indent, st));
                }
            }
        } else if let Expr::If(inner_if) = expr {
            for (idx, branch) in inner_if.branches.iter().enumerate() {
                let cond_c = self.eval_expr(&branch.cond, deps);
                let kw = if idx == 0 { "if" } else { "} else if" };
                lines.push(format!("{}{} ({}) {{", indent, kw, cond_c));
                if let Some(be) = body_last_expr(&branch.body) {
                    let sub_ind = format!("{}    ", indent);
                    self.emit_style_branch_expr(obj, be, &sub_ind, deps, lines);
                }
            }
            if let Some(else_body) = &inner_if.else_ {
                lines.push(format!("{}}} else {{", indent));
                if let Some(be) = body_last_expr(else_body) {
                    let sub_ind = format!("{}    ", indent);
                    self.emit_style_branch_expr(obj, be, &sub_ind, deps, lines);
                }
            }
            if !inner_if.branches.is_empty() {
                lines.push(format!("{}}}", indent));
            }
        }
    }

    fn apply_style_expr(&mut self, obj: &str, expr: &Expr) {
        match expr {
            Expr::Str(s) | Expr::CStr(s) => {
                self.apply_style_str(obj, s.as_str());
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
                    let cond_c = self.eval_expr(&branch.cond, &mut deps);
                    let kw = if idx == 0 { "if" } else { "} else if" };
                    lines.push(format!("{} ({}) {{", kw, cond_c));
                    if let Some(body_expr) = body_last_expr(&branch.body) {
                        self.emit_style_branch_expr(obj, body_expr, "    ", &mut deps, &mut lines);
                    }
                }
                if let Some(else_body) = &if_expr.else_ {
                    lines.push("} else {".to_string());
                    if let Some(body_expr) = body_last_expr(else_body) {
                        self.emit_style_branch_expr(obj, body_expr, "    ", &mut deps, &mut lines);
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
        if let Some(ref fp) = self.font_prefix {
            if fp != "lv_font_montserrat" {
                out.push_str(&format!("LV_FONT_DECLARE({}_14);\n", fp));
                out.push_str(&format!("LV_FONT_DECLARE({}_16);\n", fp));
                out.push_str(&format!("LV_FONT_DECLARE({}_24);\n", fp));
                out.push_str(&format!("LV_FONT_DECLARE({}_32);\n\n", fp));
            }
        }

        // 1. Integer event enum.
        out.push_str("typedef enum {\n");
        out.push_str(&format!("    {}_EVT_NONE = 0", self.upper_prefix));
        for (_, enum_ident, id) in &self.events {
            out.push_str(&format!(",\n    {} = {}", enum_ident, id));
        }
        out.push_str(&format!("\n}} {}Event;\n\n", self.struct_name));

        // 2. Compile-time DIRTY_* bitmask constants (clamped to bits 0..=31).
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

        // 3. Event sink callback typedefs.
        out.push_str(&format!(
            "typedef void (*{}EventSink)(int32_t event_id, int32_t arg, void *ctx);\n",
            self.struct_name
        ));
        out.push_str(&format!(
            "typedef void (*{}StrEventSink)(int32_t event_id, const char *str_arg, void *ctx);\n\n",
            self.struct_name
        ));

        // 4. Model struct (scalars + fixed-size arrays).
        out.push_str("typedef struct {\n");
        if self.fields.is_empty() {
            out.push_str("    int32_t _unused;\n");
        } else {
            for (raw_name, c_name, ty, _, _) in &self.fields {
                if let Some(am) = self.array_fields.get(raw_name) {
                    out.push_str(&format!(
                        "    {} {}[{}];\n",
                        c_field_type(&am.elem_ty),
                        c_name,
                        am.len
                    ));
                } else {
                    out.push_str(&format!("    {} {};\n", c_field_type(ty), c_name));
                }
            }
        }
        out.push_str(&format!("}} {}Model;\n\n", self.struct_name));

        // 5. Static LVGL handle struct (zero-rebuild widget tree).
        out.push_str("typedef struct {\n");
        out.push_str(&format!("    {}EventSink emit_event;\n", self.struct_name));
        out.push_str(&format!(
            "    {}StrEventSink emit_event_str;\n",
            self.struct_name
        ));
        out.push_str("    void *emit_ctx;\n");
        out.push_str(&format!("    {}Model *self_model;\n", self.struct_name));
        out.push_str("    uint32_t dirty_applies;\n");
        for h in &self.handles {
            out.push_str(&format!("    lv_obj_t *{};\n", h));
        }
        for s in &self.chart_series {
            out.push_str(&format!("    lv_chart_series_t *{};\n", s));
        }
        for t in &self.timers {
            out.push_str(&format!("    lv_timer_t *{};\n", t.handle));
        }
        if self.uses_vkbd {
            out.push_str("#if LV_USE_KEYBOARD\n    lv_obj_t *vkbd;\n#endif\n");
        }
        out.push_str(&format!("}} {}Ui;\n\n", self.struct_name));

        // 6. Entrypoints (backward-compatible + self-wired zero-C-glue dispatch).
        out.push_str(&format!(
            "void {}_model_defaults({}Model *m);\n",
            self.prefix, self.struct_name
        ));
        out.push_str(&format!(
            "uint32_t {}_dispatch_str({}Model *m, int32_t event_id, int32_t arg, const char *str_arg);\n",
            self.prefix, self.struct_name
        ));
        out.push_str(&format!(
            "uint32_t {}_dispatch({}Model *m, int32_t event_id, int32_t arg);\n",
            self.prefix, self.struct_name
        ));
        out.push_str(&format!(
            "void {}_init({}Ui *ui, {}EventSink emit_event, void *emit_ctx);\n",
            self.prefix, self.struct_name, self.struct_name
        ));
        out.push_str(&format!(
            "void {}_init_self({}Ui *ui, {}Model *m);\n",
            self.prefix, self.struct_name, self.struct_name
        ));
        out.push_str(&format!(
            "void {}_deinit({}Ui *ui);\n",
            self.prefix, self.struct_name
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

        // 0a. On-demand freestanding C11 runtime helpers (zero libc/libm headers required).
        if self.uses_streq {
            out.push_str(&format!(
                "static bool {}_streq(const char *a, const char *b)\n{{\n",
                self.prefix
            ));
            out.push_str("    if (!a) { a = \"\"; }\n");
            out.push_str("    if (!b) { b = \"\"; }\n");
            out.push_str("    while (*a && (*a == *b)) { ++a; ++b; }\n");
            out.push_str("    return *a == *b;\n}\n\n");
        }
        if self.uses_strlen {
            out.push_str(&format!(
                "static int32_t {}_strlen(const char *s)\n{{\n",
                self.prefix
            ));
            out.push_str("    int32_t n = 0;\n");
            out.push_str("    while (s && s[n]) { ++n; }\n");
            out.push_str("    return n;\n}\n\n");
        }
        if self.uses_math_round {
            out.push_str(&format!(
                "static float {}_math_round(float x)\n{{\n",
                self.prefix
            ));
            out.push_str("    return (x >= 0.0f) ? (float)((int32_t)(x + 0.5f)) : (float)((int32_t)(x - 0.5f));\n}\n\n");
        }
        if self.uses_math_floor {
            out.push_str(&format!(
                "static float {}_math_floor(float x)\n{{\n",
                self.prefix
            ));
            out.push_str("    int32_t i = (int32_t)x;\n");
            out.push_str("    return (x < (float)i) ? (float)(i - 1) : (float)i;\n}\n\n");
        }
        if self.uses_math_abs {
            out.push_str(&format!(
                "static float {}_math_abs(float x)\n{{\n",
                self.prefix
            ));
            out.push_str("    return (x < 0.0f) ? -x : x;\n}\n\n");
        }
        if self.uses_parse_float {
            out.push_str(&format!(
                "static float {}_parse_float(const char *s)\n{{\n",
                self.prefix
            ));
            out.push_str("    if (!s) { return 0.0f; }\n");
            out.push_str("    while (*s == ' ' || *s == '\\t') { ++s; }\n");
            out.push_str("    float sign = 1.0f;\n");
            out.push_str("    if (*s == '-') { sign = -1.0f; ++s; } else if (*s == '+') { ++s; }\n");
            out.push_str("    float val = 0.0f;\n");
            out.push_str("    while (*s >= '0' && *s <= '9') { val = val * 10.0f + (float)(*s - '0'); ++s; }\n");
            out.push_str("    if (*s == '.') {\n");
            out.push_str("        ++s;\n");
            out.push_str("        float scale = 0.1f;\n");
            out.push_str("        while (*s >= '0' && *s <= '9') { val += (float)(*s - '0') * scale; scale *= 0.1f; ++s; }\n");
            out.push_str("    }\n");
            out.push_str("    return sign * val;\n}\n\n");
        }
        if self.uses_fmt_float {
            out.push_str(&format!(
                "static void {}_fmt_float(char *buf, size_t cap, float v)\n{{\n",
                self.prefix
            ));
            out.push_str("    int32_t scaled = (v >= 0.0f) ? (int32_t)(v * 100.0f + 0.5f) : (int32_t)(v * 100.0f - 0.5f);\n");
            out.push_str("    const char *neg = (scaled < 0) ? \"-\" : \"\";\n");
            out.push_str("    int32_t mag = (scaled < 0) ? -scaled : scaled;\n");
            out.push_str("    int32_t whole = mag / 100;\n");
            out.push_str("    int32_t frac = mag % 100;\n");
            out.push_str("    if (frac == 0) {\n");
            out.push_str("        lv_snprintf(buf, cap, \"%s%d\", neg, (int)whole);\n");
            out.push_str("    } else if ((frac % 10) == 0) {\n");
            out.push_str("        lv_snprintf(buf, cap, \"%s%d.%d\", neg, (int)whole, (int)(frac / 10));\n");
            out.push_str("    } else {\n");
            out.push_str("        lv_snprintf(buf, cap, \"%s%d.%02d\", neg, (int)whole, (int)frac);\n");
            out.push_str("    }\n}\n\n");
        }

        // 0b. Computed property functions.
        if !self.lowered_handlers.computed_fns.is_empty() {
            out.push_str(&self.lowered_handlers.computed_fns);
        }

        // 0c. Static file-scope declarations (grid descriptors, .rodata event pairs, input sync specs).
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
        if !self.evt_str_pairs.is_empty() {
            out.push_str(&format!(
                "typedef struct {{ int32_t evt; const char *str_arg; }} {}EvtStrPair;\n",
                self.struct_name
            ));
            out.push_str(&format!(
                "static const {}EvtStrPair {}_evt_str_pairs[] = {{\n",
                self.struct_name, self.prefix
            ));
            for (evt_enum, str_arg) in &self.evt_str_pairs {
                out.push_str(&format!("    {{ {}, {} }},\n", evt_enum, c_str_lit(str_arg)));
            }
            out.push_str("};\n\n");
        }
        if !self.input_sync_specs.is_empty() {
            out.push_str(&format!(
                "typedef struct {{ int32_t evt; uint32_t field_idx; }} {}InputSync;\n",
                self.struct_name
            ));
            out.push_str(&format!(
                "static const {}InputSync {}_input_syncs[] = {{\n",
                self.struct_name, self.prefix
            ));
            for (idx, spec) in self.input_sync_specs.iter().enumerate() {
                out.push_str(&format!("    {{ {}, {}u }},\n", spec.event_enum, idx));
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
        if self.uses_click_str_cb {
            out.push_str(&format!(
                "static void {}_on_click_str(lv_event_t *e)\n{{\n",
                self.prefix
            ));
            out.push_str("    lv_obj_t *target = lv_event_get_target_obj(e);\n");
            out.push_str(&format!(
                "    {}Ui *ui = ({}Ui *)lv_obj_get_user_data(target);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str(&format!(
                "    const {}EvtStrPair *p = (const {}EvtStrPair *)lv_event_get_user_data(e);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str("    if (ui && p) {\n");
            out.push_str("        if (ui->emit_event_str) { ui->emit_event_str(p->evt, p->str_arg, ui->emit_ctx); }\n");
            out.push_str("        else if (ui->emit_event) { ui->emit_event(p->evt, 0, ui->emit_ctx); }\n");
            out.push_str("    }\n}\n\n");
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
        if self.uses_input_sync_cb {
            out.push_str(&format!(
                "static void {}_on_input_sync(lv_event_t *e)\n{{\n",
                self.prefix
            ));
            out.push_str("    lv_obj_t *target = lv_event_get_target_obj(e);\n");
            out.push_str(&format!(
                "    {}Ui *ui = ({}Ui *)lv_obj_get_user_data(target);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str(&format!(
                "    const {}InputSync *sp = (const {}InputSync *)lv_event_get_user_data(e);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str("    if (!ui || !sp) { return; }\n");
            out.push_str("    const char *txt = lv_textarea_get_text(target);\n");
            out.push_str("    if (!txt) { txt = \"\"; }\n");
            out.push_str("    if (ui->self_model) {\n");
            out.push_str("        uint32_t sync_dirty = 0u;\n");
            out.push_str("        switch (sp->field_idx) {\n");
            for (idx, spec) in self.input_sync_specs.iter().enumerate() {
                out.push_str(&format!("        case {}u:\n", idx));
                if is_float_type(&spec.field_ty) {
                    out.push_str(&format!(
                        "            ui->self_model->{} = {}_parse_float(txt);\n",
                        spec.field_c, self.prefix
                    ));
                } else if is_str_type(&spec.field_ty) {
                    out.push_str(&format!(
                        "            ui->self_model->{} = txt;\n",
                        spec.field_c
                    ));
                } else {
                    out.push_str(&format!(
                        "            {{ int32_t _v = 0, _neg = 0; const char *_p = txt; if (*_p == '-') {{ _neg = 1; ++_p; }} while (*_p >= '0' && *_p <= '9') {{ _v = _v * 10 + (*_p - '0'); ++_p; }} ui->self_model->{} = _neg ? -_v : _v; }}\n",
                        spec.field_c
                    ));
                }
                out.push_str(&format!(
                    "            sync_dirty |= {};\n            break;\n",
                    spec.field_dirty_macro
                ));
            }
            out.push_str("        default: break;\n        }\n");
            out.push_str(&format!(
                "        if (sp->evt != {}_EVT_NONE) {{ sync_dirty |= {}_dispatch_str(ui->self_model, sp->evt, 0, txt); }}\n",
                self.upper_prefix, self.prefix
            ));
            out.push_str(&format!(
                "        if (sync_dirty) {{ {}_apply_dirty(ui, ui->self_model, sync_dirty); }}\n",
                self.prefix
            ));
            out.push_str("    } else if (ui->emit_event) {\n");
            out.push_str("        int32_t len = 0; while (txt[len]) { ++len; }\n");
            out.push_str(&format!(
                "        if (sp->evt != {}_EVT_NONE) {{ ui->emit_event(sp->evt, len, ui->emit_ctx); }}\n",
                self.upper_prefix
            ));
            out.push_str("    }\n}\n\n");
        }

        // 1b. Optional smooth LVGL fade+slide reveal animation helper.
        if self.uses_anim_reveal {
            out.push_str(&format!(
                "static void {}_anim_opa_cb(void *var, int32_t v)\n{{\n    lv_obj_set_style_opa((lv_obj_t *)var, (lv_opa_t)v, 0);\n}}\n\n",
                self.prefix
            ));
            out.push_str(&format!(
                "static void {}_anim_y_cb(void *var, int32_t v)\n{{\n    lv_obj_set_style_translate_y((lv_obj_t *)var, v, 0);\n}}\n\n",
                self.prefix
            ));
            out.push_str(&format!(
                "static void {}_anim_reveal(lv_obj_t *obj, uint32_t dirty_applies)\n{{\n",
                self.prefix
            ));
            out.push_str("    if (!obj || dirty_applies <= 1u) { return; }\n");
            out.push_str("    lv_anim_t a;\n");
            out.push_str("    lv_anim_init(&a);\n");
            out.push_str("    lv_anim_set_var(&a, obj);\n");
            out.push_str("    lv_anim_set_duration(&a, 180u);\n");
            out.push_str("    lv_anim_set_path_cb(&a, lv_anim_path_ease_out);\n");
            out.push_str("    lv_anim_set_values(&a, LV_OPA_TRANSP, LV_OPA_COVER);\n");
            out.push_str(&format!("    lv_anim_set_exec_cb(&a, {}_anim_opa_cb);\n", self.prefix));
            out.push_str("    lv_anim_start(&a);\n");
            out.push_str("    lv_anim_set_values(&a, 14, 0);\n");
            out.push_str(&format!("    lv_anim_set_exec_cb(&a, {}_anim_y_cb);\n", self.prefix));
            out.push_str("    lv_anim_start(&a);\n}\n\n");
        }

        // 1c. Optional auto-popup touch virtual keyboard callbacks (`LV_USE_KEYBOARD`).
        if self.uses_vkbd {
            out.push_str("#if LV_USE_KEYBOARD\n");
            out.push_str(&format!(
                "static void {}_on_ta_focus(lv_event_t *e)\n{{\n",
                self.prefix
            ));
            out.push_str("    lv_obj_t *ta = lv_event_get_target_obj(e);\n");
            out.push_str(&format!(
                "    {}Ui *ui = ({}Ui *)lv_obj_get_user_data(ta);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str("    if (!ui || !ui->vkbd) { return; }\n");
            out.push_str("    lv_keyboard_set_textarea(ui->vkbd, ta);\n");
            out.push_str("    lv_obj_remove_flag(ui->vkbd, LV_OBJ_FLAG_HIDDEN);\n");
            out.push_str("    lv_obj_move_foreground(ui->vkbd);\n}\n\n");
            out.push_str(&format!(
                "static void {}_on_vkbd_close(lv_event_t *e)\n{{\n",
                self.prefix
            ));
            out.push_str("    lv_obj_t *kb = lv_event_get_target_obj(e);\n");
            out.push_str("    lv_keyboard_set_textarea(kb, NULL);\n");
            out.push_str("    lv_obj_add_flag(kb, LV_OBJ_FLAG_HIDDEN);\n}\n");
            out.push_str("#endif\n\n");
        }

        // 1d. Native LVGL timer callbacks for `timer {}` / `tick_interval`.
        for (idx, t) in self.timers.iter().enumerate() {
            out.push_str(&format!(
                "static void {}_on_timer_{}(lv_timer_t *tmr)\n{{\n",
                self.prefix, idx
            ));
            out.push_str(&format!(
                "    {}Ui *ui = ({}Ui *)lv_timer_get_user_data(tmr);\n",
                self.struct_name, self.struct_name
            ));
            out.push_str("    if (!ui || !ui->emit_event) { return; }\n");
            if let Some(cond_c) = &t.when_cond_c {
                out.push_str(&format!(
                    "    if (ui->self_model) {{ const {}Model *m = ui->self_model; if (!({})) {{ return; }} }}\n",
                    self.struct_name, cond_c
                ));
            }
            out.push_str(&format!(
                "    ui->emit_event({}, 0, ui->emit_ctx);\n}}\n\n",
                t.event_enum
            ));
        }

        // 2. `<prefix>_model_defaults`
        out.push_str(&format!(
            "void {}_model_defaults({}Model *m)\n{{\n",
            self.prefix, self.struct_name
        ));
        if self.fields.is_empty() {
            out.push_str("    m->_unused = 0;\n");
        } else {
            let empty_loop = HashMap::new();
            let empty_locals = HashMap::new();
            let empty_fields = HashSet::new();
            let empty_types = HashMap::new();
            let empty_arrays = HashMap::new();
            let empty_computed = HashMap::new();
            let (mut d0, mut d1, mut d2, mut d3, mut d4) = (false, false, false, false, false);
            let mut dummy_deps = BTreeSet::new();
            for (raw_name, c_name, _, init_c, _) in &self.fields {
                if let Some(am) = self.array_fields.get(raw_name) {
                    for (i, elem) in am.init_elems.iter().enumerate() {
                        let mut ctx = ExprCtx {
                            prefix: &self.prefix,
                            model_fields: &empty_fields,
                            model_types: &empty_types,
                            array_fields: &empty_arrays,
                            computed: &empty_computed,
                            loop_vars: &empty_loop,
                            local_types: &empty_locals,
                            uses_streq: &mut d0,
                            uses_math_round: &mut d1,
                            uses_math_floor: &mut d2,
                            uses_math_abs: &mut d3,
                            uses_strlen: &mut d4,
                        };
                        let ec = expr_to_c_ctx(elem, &mut ctx, &mut dummy_deps);
                        out.push_str(&format!("    m->{}[{}] = {};\n", c_name, i, ec));
                    }
                    for i in am.init_elems.len()..am.len {
                        out.push_str(&format!(
                            "    m->{}[{}] = {};\n",
                            c_name,
                            i,
                            c_default_for_type(&am.elem_ty)
                        ));
                    }
                } else {
                    out.push_str(&format!("    m->{} = {};\n", c_name, init_c));
                }
            }
        }
        if let Some(init_body) = &self.lowered_handlers.init_model_body {
            out.push_str(init_body);
        }
        out.push_str("}\n\n");

        // 2b. `<prefix>_dispatch_str` & `<prefix>_dispatch`
        out.push_str(&format!(
            "uint32_t {}_dispatch_str({}Model *m, int32_t event_id, int32_t arg, const char *str_arg)\n{{\n",
            self.prefix, self.struct_name
        ));
        out.push_str(&self.lowered_handlers.dispatch_body);
        out.push_str("}\n\n");

        out.push_str(&format!(
            "uint32_t {}_dispatch({}Model *m, int32_t event_id, int32_t arg)\n{{\n",
            self.prefix, self.struct_name
        ));
        out.push_str(&format!(
            "    return {}_dispatch_str(m, event_id, arg, \"\");\n}}\n\n",
            self.prefix
        ));

        // 2c. Built-in zero-C-glue self-sinks for `<prefix>_init_self`
        out.push_str(&format!(
            "static void {}_self_sink(int32_t event_id, int32_t arg, void *ctx)\n{{\n",
            self.prefix
        ));
        out.push_str(&format!(
            "    {}Ui *ui = ({}Ui *)ctx;\n",
            self.struct_name, self.struct_name
        ));
        out.push_str("    if (!ui || !ui->self_model) { return; }\n");
        out.push_str(&format!(
            "    uint32_t dirty = {}_dispatch(ui->self_model, event_id, arg);\n",
            self.prefix
        ));
        out.push_str(&format!(
            "    if (dirty) {{ {}_apply_dirty(ui, ui->self_model, dirty); }}\n}}\n\n",
            self.prefix
        ));

        out.push_str(&format!(
            "static void {}_self_sink_str(int32_t event_id, const char *str_arg, void *ctx)\n{{\n",
            self.prefix
        ));
        out.push_str(&format!(
            "    {}Ui *ui = ({}Ui *)ctx;\n",
            self.struct_name, self.struct_name
        ));
        out.push_str("    if (!ui || !ui->self_model) { return; }\n");
        out.push_str(&format!(
            "    uint32_t dirty = {}_dispatch_str(ui->self_model, event_id, 0, str_arg);\n",
            self.prefix
        ));
        out.push_str(&format!(
            "    if (dirty) {{ {}_apply_dirty(ui, ui->self_model, dirty); }}\n}}\n\n",
            self.prefix
        ));

        // 3. `<prefix>_init`
        out.push_str(&format!(
            "void {}_init({}Ui *ui, {}EventSink emit_event, void *emit_ctx)\n{{\n",
            self.prefix, self.struct_name, self.struct_name
        ));
        out.push_str("    ui->emit_event = emit_event;\n");
        out.push_str("    ui->emit_event_str = NULL;\n");
        out.push_str("    ui->emit_ctx = emit_ctx;\n");
        out.push_str("    ui->self_model = NULL;\n");
        out.push_str("    ui->dirty_applies = 0;\n");
        for line in &self.init_lines {
            out.push_str("    ");
            out.push_str(line);
            out.push('\n');
        }
        for (idx, t) in self.timers.iter().enumerate() {
            out.push_str(&format!(
                "    ui->{} = lv_timer_create({}_on_timer_{}, {}u, ui);\n",
                t.handle, self.prefix, idx, t.every_ms
            ));
        }
        if self.uses_vkbd {
            out.push_str("#if LV_USE_KEYBOARD\n");
            out.push_str("    ui->vkbd = lv_keyboard_create(lv_layer_top());\n");
            out.push_str("    lv_obj_set_size(ui->vkbd, LV_PCT(100), 260);\n");
            out.push_str("    lv_obj_align(ui->vkbd, LV_ALIGN_BOTTOM_MID, 0, 0);\n");
            out.push_str("    lv_obj_add_flag(ui->vkbd, LV_OBJ_FLAG_HIDDEN);\n");
            out.push_str(&format!(
                "    lv_obj_add_event_cb(ui->vkbd, {}_on_vkbd_close, LV_EVENT_READY, ui);\n",
                self.prefix
            ));
            out.push_str(&format!(
                "    lv_obj_add_event_cb(ui->vkbd, {}_on_vkbd_close, LV_EVENT_CANCEL, ui);\n",
                self.prefix
            ));
            out.push_str("#endif\n");
        }
        out.push_str("}\n\n");

        // 3b. `<prefix>_init_self`
        out.push_str(&format!(
            "void {}_init_self({}Ui *ui, {}Model *m)\n{{\n",
            self.prefix, self.struct_name, self.struct_name
        ));
        out.push_str(&format!(
            "    {}_init(ui, {}_self_sink, ui);\n",
            self.prefix, self.prefix
        ));
        out.push_str(&format!(
            "    ui->emit_event_str = {}_self_sink_str;\n",
            self.prefix
        ));
        out.push_str("    ui->self_model = m;\n");
        out.push_str(&format!(
            "    {}_apply_dirty(ui, m, {}_DIRTY_ALL);\n}}\n\n",
            self.prefix, self.upper_prefix
        ));

        // 3c. `<prefix>_deinit`
        out.push_str(&format!(
            "void {}_deinit({}Ui *ui)\n{{\n",
            self.prefix, self.struct_name
        ));
        out.push_str("    (void)ui;\n");
        for t in &self.timers {
            out.push_str(&format!(
                "    if (ui && ui->{0}) {{ lv_timer_delete(ui->{0}); ui->{0} = NULL; }}\n",
                t.handle
            ));
        }
        if self.uses_vkbd {
            out.push_str("#if LV_USE_KEYBOARD\n");
            out.push_str("    if (ui && ui->vkbd) { lv_obj_delete(ui->vkbd); ui->vkbd = NULL; }\n");
            out.push_str("#endif\n");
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

        out.push_str("    lv_obj_update_layout(lv_screen_active());\n");
        out.push_str("    return mask;\n");
        out.push_str("}\n");
        if let Some(ref fp) = self.font_prefix {
            if fp != "lv_font_montserrat" {
                return out.replace("&lv_font_montserrat_", &format!("&{}_", fp));
            }
        }
        out
    }
}
