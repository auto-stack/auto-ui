//! Unit tests for the `a2lvgl` (AURA -> static LVGL v9 C11) compiler backend (M-05).

use auto_ui_compiler::ui_gen::{
    transpile_lvgl_aura, transpile_lvgl_file_split_aura, transpile_lvgl_split_aura, LvglConfig,
};

#[test]
fn counter_emits_static_tree_dirty_mask_and_integer_events() {
    let src = r#"
widget Counter {
    msg { Inc, Dec }
    model { var count int = 0 }
    view {
        col {
            style: "p-4 gap-4"
            text f"Count: ${.count}"
            button "+" { id: "btn_inc", onclick: .Inc }
        }
    }
    on {
        .Inc -> { .count = .count + 1 }
        .Dec -> { .count = .count - 1 }
    }
}
"#;
    let out = transpile_lvgl_split_aura(src, LvglConfig::default()).expect("a2lvgl compile");
    assert_eq!(out.header_name, "counter_gen.h");
    assert_eq!(out.source_name, "counter_gen.c");

    // Header contracts: integer event enum, DIRTY_COUNT bitmask, fixed struct handles, freestanding includes.
    assert!(out.header.contains("COUNTER_EVT_INC = 1"));
    assert!(out.header.contains("COUNTER_EVT_DEC = 2"));
    assert!(out.header.contains("#define COUNTER_DIRTY_COUNT (1u << 0u)"));
    assert!(out.header.contains("lv_obj_t *btn_inc;"));
    assert!(!out.header.contains("<stdio.h>"));
    assert!(!out.header.contains("<stdlib.h>"));
    assert!(!out.header.contains("FreeRTOS"));

    // Source contracts: zero-rebuild apply_dirty with exact mask + integer event callback.
    assert!(out.source.contains("if (mask & (COUNTER_DIRTY_COUNT))"));
    assert!(out.source.contains("lv_label_set_text_fmt("));
    assert!(out.source.contains("\"Count: %d\""));
    assert!(out.source.contains("(int)m->count"));
    assert!(out.source.contains("COUNTER_EVT_INC"));
    assert!(!out.source.contains("malloc("));
    assert!(!out.source.contains("lv_obj_clean("));
}

#[test]
fn slider_switch_and_progress_bind_value_and_onchange() {
    let src = r##"
widget Controls {
    msg { SetBright(int), ToggleDark(bool) }
    model {
        var brightness int = 70
        var dark_mode bool = false
    }
    view {
        col {
            style: "p-4 gap-3"
            progress (id: "bar_b", value: .brightness, min: 0, max: 100, indicator: "#38bdf8") {
                style: "w-[400px] h-[24px] bg-[#334155]"
            }
            slider (id: "sld_b", value: .brightness, min: 10, max: 100) {
                onchange: .SetBright
            }
            switch (id: "sw_dark", checked: .dark_mode) {
                onchange: .ToggleDark
            }
            text f"Brightness: ${.brightness}%"
        }
    }
}
"##;
    let code = transpile_lvgl_aura(src, None).expect("a2lvgl controls");
    assert!(code.contains("lv_bar_create("));
    assert!(code.contains("lv_bar_set_value(ui->bar_b, (int32_t)(m->brightness), LV_ANIM_OFF);"));
    assert!(code.contains("LV_PART_INDICATOR"));
    assert!(code.contains("lv_slider_create("));
    assert!(code.contains("lv_slider_get_value(target)"));
    assert!(code.contains("lv_switch_create("));
    assert!(code.contains("LV_STATE_CHECKED"));
    // Literal `%` must be escaped to `%%` for lv_label_set_text_fmt.
    assert!(code.contains("\"Brightness: %d%%\""));
}

#[test]
fn conditional_theme_styles_and_multi_screen_tab5_app() {
    let src = r##"
widget Tab5App {
    msg {
        SplashEnter,
        BrightInc,
        BrightDec,
        ThemeToggle,
        SaveSettings,
        SleepNow
    }
    model {
        var screen int = 0
        var brightness int = 70
        var dark_mode bool = false
        var status_text str = "Default"
        var wake_count int = 0
    }
    view {
        col {
            if .screen == 0 {
                screen {
                    id: "splash_root"
                    style: "bg-[#0b1220]"
                    card {
                        id: "splash_card"
                        style: "w-[680px] h-[380px] center bg-[#162238] border-[2px] border-[#2563eb] rounded-[24px] items-center justify-center gap-y-[28px]"
                        text "AutoOS Tab5" {
                            id: "splash_title"
                            style: "text-3xl text-[#f8fafc]"
                        }
                        button "Enter Control" {
                            id: "btn_enter"
                            style: "w-[260px] h-[72px] bg-[#2563eb] rounded-[14px]"
                            onclick: .SplashEnter
                        }
                    }
                }
            }
            if .screen == 1 {
                screen {
                    id: "ctrl_root"
                    style: if .dark_mode { "bg-[#101826]" } else { "bg-[#f2f5f9]" }
                    card {
                        id: "ctrl_card"
                        style: [
                            "w-[960px] h-[520px] center rounded-[24px] border border-[#334155] p-[32px] justify-evenly items-center",
                            if .dark_mode { "bg-[#1d293d]" } else { "bg-[#ffffff]" }
                        ]
                        text "AutoOS Tab5 Control" {
                            id: "lbl_header"
                            style: ["text-3xl", if .dark_mode { "text-[#f8fafc]" } else { "text-[#0f172a]" }]
                        }
                        text f"Settings: ${.status_text}  |  Wakes: ${.wake_count}" {
                            id: "lbl_status"
                            style: ["text-base", if .dark_mode { "text-[#94a3b8]" } else { "text-[#475569]" }]
                        }
                        text f"Brightness: ${.brightness}%" {
                            id: "lbl_bright"
                            style: ["text-2xl", if .dark_mode { "text-[#f8fafc]" } else { "text-[#0f172a]" }]
                        }
                        progress (id: "bar_bright", value: .brightness, min: 0, max: 100, indicator: "#38bdf8") {
                            style: "w-[760px] h-[28px] bg-[#334155]"
                        }
                        row {
                            style: "w-[760px] h-[76px] justify-evenly items-center"
                            button "Brightness -" {
                                id: "btn_dec"
                                style: "w-[240px] h-[64px] bg-[#475569] rounded-[14px]"
                                onclick: .BrightDec
                            }
                            button "Brightness +" {
                                id: "btn_inc"
                                style: "w-[240px] h-[64px] bg-[#0284c7] rounded-[14px]"
                                onclick: .BrightInc
                            }
                        }
                        row {
                            style: "w-[840px] h-[76px] justify-evenly items-center"
                            button (label: if .dark_mode { "Theme: Dark" } else { "Theme: Light" }) {
                                id: "btn_theme"
                                style: "w-[240px] h-[64px] bg-[#6366f1] rounded-[14px]"
                                onclick: .ThemeToggle
                            }
                            button "Save" {
                                id: "btn_save"
                                style: "w-[200px] h-[64px] bg-[#16a34a] rounded-[14px]"
                                onclick: .SaveSettings
                            }
                            button "Light-Sleep" {
                                id: "btn_sleep"
                                style: "w-[240px] h-[64px] bg-[#d97706] rounded-[14px]"
                                onclick: .SleepNow
                            }
                        }
                    }
                }
            }
            if .screen == 2 {
                screen {
                    id: "sleep_root"
                    style: "bg-[#000000]"
                }
            }
        }
    }
}
"##;
    let out = transpile_lvgl_split_aura(
        src,
        LvglConfig {
            header_include: Some("tab5_ui_gen.h".to_string()),
            ..Default::default()
        },
    )
    .expect("Tab5App a2lvgl compile");

    // Verify 3 static screens + lv_screen_load guarded by DIRTY_SCREEN.
    assert!(out.header.contains("lv_obj_t *splash_root;"));
    assert!(out.header.contains("lv_obj_t *ctrl_root;"));
    assert!(out.header.contains("lv_obj_t *sleep_root;"));
    assert!(out.header.contains("lv_obj_t *btn_enter;"));
    assert!(out.header.contains("lv_obj_t *btn_theme;"));
    assert!(out.source.contains("if (mask & (TAB5_APP_DIRTY_SCREEN))"));
    assert!(out.source.contains("lv_screen_load(ui->splash_root);"));
    assert!(out.source.contains("lv_screen_load(ui->ctrl_root);"));
    assert!(out.source.contains("lv_screen_load(ui->sleep_root);"));

    // Verify theme switching is dirty-guarded and updates bg + text colors + button label.
    assert!(out.source.contains("if (mask & (TAB5_APP_DIRTY_DARK_MODE))"));
    assert!(out.source.contains("0x101826u"));
    assert!(out.source.contains("0xf2f5f9u"));
    assert!(out.source.contains("\"Theme: Dark\""));
    assert!(out.source.contains("\"Theme: Light\""));

    // Verify brightness and status updates carry exact dependency masks.
    assert!(out.source.contains("if (mask & (TAB5_APP_DIRTY_BRIGHTNESS))"));
    assert!(out.source.contains("TAB5_APP_DIRTY_STATUS_TEXT | TAB5_APP_DIRTY_WAKE_COUNT"));

    // Verify exact integer event IDs align with app_shell.at (1..=6).
    assert!(out.header.contains("TAB5_APP_EVT_SPLASH_ENTER = 1"));
    assert!(out.header.contains("TAB5_APP_EVT_BRIGHT_INC = 2"));
    assert!(out.header.contains("TAB5_APP_EVT_BRIGHT_DEC = 3"));
    assert!(out.header.contains("TAB5_APP_EVT_THEME_TOGGLE = 4"));
    assert!(out.header.contains("TAB5_APP_EVT_SAVE_SETTINGS = 5"));
    assert!(out.header.contains("TAB5_APP_EVT_SLEEP_NOW = 6"));

    // Verify deterministic output across repeated invocations.
    let out2 = transpile_lvgl_split_aura(
        src,
        LvglConfig {
            header_include: Some("tab5_ui_gen.h".to_string()),
            ..Default::default()
        },
    )
    .expect("Tab5App second compile");
    assert_eq!(out.header, out2.header);
    assert_eq!(out.source, out2.source);
}

#[test]
fn inline_conditional_visibility_and_style_recipe_desugaring() {
    let src = r##"
style pill_btn = "w-[200px] h-[56px] bg-[#2563eb] rounded-[14px]"

widget AlertBox {
    msg { Dismiss }
    model { var show_alert bool = true }
    view {
        col {
            style: "p-4 gap-2"
            if .show_alert {
                text "Battery Low" { id: "lbl_alert", style: "text-[#ef4444]" }
            }
            button "OK" {
                id: "btn_ok"
                style: pill_btn
                onclick: .Dismiss
            }
        }
    }
}
"##;
    let out = transpile_lvgl_split_aura(src, LvglConfig::default()).expect("AlertBox compile");
    // Inline conditional toggles LV_OBJ_FLAG_HIDDEN statically.
    assert!(out.source.contains("if (mask & (ALERT_BOX_DIRTY_SHOW_ALERT))"));
    assert!(out.source.contains("lv_obj_remove_flag(ui->lbl_alert, LV_OBJ_FLAG_HIDDEN);"));
    assert!(out.source.contains("lv_obj_add_flag(ui->lbl_alert, LV_OBJ_FLAG_HIDDEN);"));
    // Style recipe `pill_btn` was desugared into concrete LVGL size/color/radius calls.
    assert!(out.source.contains("lv_obj_set_width(ui->btn_ok, 200);"));
    assert!(out.source.contains("lv_obj_set_height(ui->btn_ok, 56);"));
    assert!(out.source.contains("0x2563ebu"));
    assert!(out.source.contains("lv_obj_set_style_radius(ui->btn_ok, 14, 0);"));
}

#[test]
fn form_selection_and_group_widgets_compile_to_lvgl_v9() {
    let src = r##"
widget FormGallery {
    msg {
        ToggleAuto(bool),
        EditName(int),
        PickProfile(int),
        PickHour(int),
        PickMode(int),
        PickUnit(int),
        SetTemp(int)
    }
    model {
        var auto_sync bool = true
        var user_name str = "Tab5"
        var profile int = 1
        var hour int = 8
        var mode int = 1
        var unit int = 0
        var temp int = 24
    }
    view {
        col {
            style: "p-4 gap-3"
            checkbox (id: "chk_sync", label: "Auto Sync", checked: .auto_sync) {
                onchange: .ToggleAuto
            }
            input (id: "inp_name", value: .user_name, placeholder: "Device name", max_len: 32) {
                style: "w-[300px]"
                onchange: .EditName
            }
            textarea (id: "ta_note", placeholder: "Notes...") {
                style: "w-[300px] h-[90px]"
            }
            select (id: "dd_profile", options: "Eco,Balanced,Performance", value: .profile) {
                onchange: .PickProfile
            }
            roller (id: "rol_hour", options: "06:00,07:00,08:00,09:00", rows: 3, value: .hour) {
                onchange: .PickHour
            }
            radio-group (id: "rg_mode", value: .mode) {
                onchange: .PickMode
                radio-item (id: "r_eco", value: 0, label: "Eco") {}
                radio-item (id: "r_bal", value: 1, label: "Balanced") {}
            }
            toggle-group (id: "tg_unit", value: .unit) {
                onchange: .PickUnit
                toggle-item (id: "t_c", value: 0, label: "C") {}
                toggle-item (id: "t_f", value: 1, label: "F") {}
            }
            arc (id: "arc_temp", min: 16, max: 32, value: .temp, indicator: "#38bdf8") {
                style: "w-[140px] h-[140px]"
                onchange: .SetTemp
            }
            spinner (id: "spn_busy") { style: "w-[40px] h-[40px]" }
        }
    }
}
"##;
    let out = transpile_lvgl_split_aura(src, LvglConfig::default()).expect("FormGallery compile");
    assert!(out.source.contains("lv_checkbox_create("));
    assert!(out.source.contains("lv_checkbox_set_text(ui->chk_sync, \"Auto Sync\");"));
    assert!(out.source.contains("lv_textarea_create("));
    assert!(out.source.contains("lv_textarea_set_one_line(ui->inp_name, true);"));
    assert!(out.source.contains("lv_textarea_set_max_length(ui->inp_name, 32u);"));
    assert!(out.source.contains("lv_dropdown_create("));
    assert!(out.source.contains("\"Eco\\nBalanced\\nPerformance\""));
    assert!(out.source.contains("lv_dropdown_set_selected(ui->dd_profile, (uint32_t)(m->profile));"));
    assert!(out.source.contains("lv_roller_create("));
    assert!(out.source.contains("lv_roller_set_visible_row_count(ui->rol_hour, 3u);"));
    assert!(out.source.contains("form_gallery_evt_pairs[]"));
    assert!(out.source.contains("LV_RADIUS_CIRCLE, LV_PART_INDICATOR"));
    assert!(out.source.contains("LV_OBJ_FLAG_CHECKABLE"));
    assert!(out.source.contains("lv_arc_create("));
    assert!(out.source.contains("lv_arc_get_value(target)"));
    assert!(out.source.contains("lv_spinner_create("));
    assert!(!out.header.contains("<stdio.h>"));
}

#[test]
fn layout_data_display_and_overlay_widgets_compile_to_lvgl_v9() {
    let src = r##"
widget DataGallery {
    msg { SwitchTab(int), OpenItem(int), ToggleSec(int), CloseModal }
    model {
        var active_tab int = 0
        var cpu_pct int = 42
        var sec_open bool = true
        var modal_open bool = false
    }
    view {
        screen {
            id: "main_scr"
            style: "bg-[#0f172a]"
            tabs (id: "tv_main", bar_size: 48, active: .active_tab) {
                style: "w-full h-full"
                onchange: .SwitchTab
                tab (id: "tab_overview", title: "Overview") {
                    style: "p-4 gap-3"
                    row {
                        style: "w-full h-[56px] items-center gap-3"
                        avatar (id: "av_user", text: "AO", size: 44) {}
                        icon (id: "ico_wifi", name: "wifi", size: 24) { style: "text-[#38bdf8]" }
                        badge (id: "bdg_ok", text: "Online", variant: "success") {}
                        spacer {}
                        badge (id: "bdg_cpu", text: f"CPU ${.cpu_pct}%", variant: "primary") {}
                    }
                    separator {}
                    grid (id: "g_cards", cols: 2, gap: 16) {
                        style: "w-full"
                        card {
                            style: "p-4 rounded-xl bg-[#1e293b]"
                            chart (id: "cht_cpu", type: "line", min: 0, max: 100, points: [20, 35, 50, 42], value: .cpu_pct, color: "#38bdf8") {
                                style: "w-[460px] h-[200px]"
                            }
                        }
                        card {
                            style: "p-4 rounded-xl bg-[#1e293b]"
                            table (id: "tbl_tasks", col_width: 180) {
                                table-row {
                                    table-cell (text: "Task") {}
                                    table-cell (text: "Load") {}
                                }
                                table-row {
                                    table-cell (text: "UI") {}
                                    table-cell (text: f"${.cpu_pct}%") {}
                                }
                            }
                        }
                    }
                }
                tab (id: "tab_more", title: "More") {
                    style: "p-4 gap-3"
                    scroll (id: "scr_area") {
                        style: "w-full h-[480px] gap-3"
                        list (id: "lst_nav") {
                            style: "w-[360px] h-[200px]"
                            list-header (text: "Devices") {}
                            list-item (id: "li_p4", icon: "settings", text: "ESP32-P4", arg: 1) {
                                onclick: .OpenItem
                            }
                        }
                        calendar (id: "cal_now", year: 2026, month: 12, day: 27) {
                            style: "w-[320px] h-[280px]"
                        }
                        accordion (id: "acc_info") {
                            accordion-item (id: "acc_sec0", title: "System Info", open: .sec_open, arg: 0) {
                                ontoggle: .ToggleSec
                                text "AutoOS RTOS + LVGL v9.2.2" {}
                            }
                        }
                    }
                }
            }
            dialog (id: "dlg_confirm", title: "Confirm", open: .modal_open) {
                text "Apply changes?" {}
                button "Close" { id: "btn_close_dlg", onclick: .CloseModal }
            }
            toast (id: "toast_ok", open: .modal_open) {
                text "Saved" {}
            }
        }
    }
}
"##;
    let out = transpile_lvgl_split_aura(src, LvglConfig::default()).expect("DataGallery compile");
    assert!(out.header.contains("lv_chart_series_t *cht_cpu_ser;"));
    assert!(out.source.contains("lv_tabview_create("));
    assert!(out.source.contains("lv_tabview_add_tab(ui->tv_main, \"Overview\")"));
    assert!(out.source.contains("lv_tabview_set_active(ui->tv_main, (uint32_t)(m->active_tab), LV_ANIM_OFF);"));
    assert!(out.source.contains("LV_SYMBOL_WIFI"));
    assert!(out.source.contains("LV_LAYOUT_GRID"));
    assert!(out.source.contains("lv_obj_set_grid_dsc_array(ui->g_cards,"));
    assert!(out.source.contains("lv_chart_create("));
    assert!(out.source.contains("lv_chart_set_next_value(ui->cht_cpu, ui->cht_cpu_ser, (int32_t)(m->cpu_pct));"));
    assert!(out.source.contains("lv_table_create("));
    assert!(out.source.contains("lv_table_set_cell_value_fmt(ui->tbl_tasks, 1u, 1u, \"%d%%\", (int)m->cpu_pct);"));
    assert!(out.source.contains("lv_list_create("));
    assert!(out.source.contains("lv_list_add_button(ui->lst_nav, NULL, LV_SYMBOL_SETTINGS \"  \" \"ESP32-P4\")"));
    assert!(out.source.contains("lv_calendar_create("));
    assert!(out.source.contains("lv_calendar_header_arrow_create(ui->cal_now);"));
    assert!(out.source.contains("lv_obj_add_flag(ui->scr_area, LV_OBJ_FLAG_SCROLLABLE);"));
    assert!(out.source.contains("ui->acc_sec0_body"));
    assert!(out.source.contains("ui->dlg_confirm"));
    assert!(out.source.contains("ui->toast_ok"));
}

#[test]
fn handlers_computed_is_match_and_init_self_compile_to_freestanding_c11() {
    let src = r##"
widget SmartCounter {
    msg { Inc, Dec, SetStep(int), SetLabel(str), ModeSwitch(int) }
    model {
        var count int = 0
        var step int = 1
        var label str = "Ready"
        var mode int = 0
    }
    computed {
        doubled => .count * 2
    }
    view {
        col {
            style: "p-4 gap-3"
            text f"${.label}: ${.count} (x2=${.doubled})" { id: "lbl_out" }
            row {
                button "+" { id: "btn_inc", onclick: () => { .count += .step } }
                button "Step 5" { id: "btn_s5", onclick: .SetStep(5) }
                button "Tag" { id: "btn_tag", onclick: .SetLabel("Live") }
                button "M1" { id: "btn_m1", onclick: .ModeSwitch(1) }
            }
        }
    }
    on {
        .Inc -> { .count += .step }
        .Dec -> { .count -= .step }
        .SetStep(n) -> { .step = n }
        .SetLabel(s) -> {
            if s == "Live" {
                .label = "Active"
            } else {
                .label = s
            }
        }
        .ModeSwitch(v) -> {
            is v {
                0 -> { .mode = 0 }
                1 -> { .mode = 10 }
                else -> { .mode = 99 }
            }
        }
    }
}
"##;
    let out = transpile_lvgl_split_aura(src, LvglConfig::default()).expect("SmartCounter compile");
    assert!(out.header.contains("uint32_t smart_counter_dispatch("));
    assert!(out.header.contains("void smart_counter_init_self("));
    assert!(out.source.contains("smart_counter_computed_doubled(const SmartCounterModel *m)"));
    assert!(out.source.contains("SMART_COUNTER_DIRTY_COUNT"));
    assert!(out.source.contains("smart_counter_streq("));
    assert!(out.source.contains("smart_counter_evt_str_pairs[]"));
    assert!(out.source.contains("m->mode = 10;"));
    assert!(!out.header.contains("<stdio.h>"));
    assert!(!out.header.contains("<stdlib.h>"));
}

#[test]
fn bounded_for_loop_grid_fixed_array_and_timer_compile_statically() {
    let src = r##"
widget MiniGrid {
    msg { Tap(int), Tick }
    model {
        var ticks int = 0
        var cells = [0, 0, 0, 0]
    }
    timer {
        Tick (every_ms: 250)
    }
    view {
        col {
            text f"Ticks: ${.ticks}" { id: "lbl_t" }
            grid (id: "g_board", cols: 2, gap: 8) {
                for i in 0..4 {
                    button f"C${i}: ${.cells[i]}" {
                        onclick: .Tap(i)
                    }
                }
            }
        }
    }
    on {
        .Tick -> { .ticks += 1 }
        .Tap(idx) -> { .cells[idx] += 1 }
    }
}
"##;
    let out = transpile_lvgl_split_aura(src, LvglConfig::default()).expect("MiniGrid compile");
    assert!(out.header.contains("int32_t cells[4];"));
    assert!(out.header.contains("lv_timer_t *timer_0;"));
    assert!(out.source.contains("lv_timer_create(mini_grid_on_timer_0, 250u, ui);"));
    assert!(out.source.contains("lv_timer_delete(ui->timer_0)"));
    // 4 unrolled cells in a 2x2 grid.
    assert!(out.source.contains("lv_obj_set_grid_cell("));
    assert!(out.source.contains("m->cells[3]"));
    assert!(out.source.contains("MINI_GRID_DIRTY_CELLS"));
}

#[test]
fn official_examples_001_through_008_compile_directly_via_a2lvgl() {
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let examples_root = manifest_dir.join("../../examples/ui");
    let demos = [
        "001-helloworld",
        "002-counter",
        "003-converter",
        "004-profile-card",
        "005-login",
        "006-hero-section",
        "007-stats-board",
        "008-pricing-table",
    ];
    for demo in demos {
        let app_at = examples_root.join(demo).join("src/front/app.at");
        let out = transpile_lvgl_file_split_aura(&app_at, LvglConfig::default())
            .unwrap_or_else(|e| panic!("a2lvgl failed on {}: {}", demo, e));
        assert!(
            out.header.contains("typedef struct {"),
            "{}: missing header struct",
            demo
        );
        assert!(
            out.source.contains("app_init_self("),
            "{}: missing init_self",
            demo
        );
        assert!(
            !out.header.contains("<stdio.h>") && !out.header.contains("<stdlib.h>"),
            "{}: non-freestanding header include",
            demo
        );
    }
}

#[test]
fn cjk_font_prefix_virtual_keyboard_and_animations() {
    let src = r##"
widget Tab5Chinese {
    msg { TogglePanel, SaveNote(str) }
    model {
        var show_panel bool = false
        var note str = "你好 Tab5"
    }
    view {
        screen {
            id: "root_scr"
            col {
                text "系统设置" { style: "text-2xl font-bold" }
                if .show_panel {
                    textarea (id: "ta_note", value: .note, placeholder: "点击输入笔记...") {
                        style: "w-full h-[140px]"
                        onchange: .SaveNote
                    }
                }
                button "切换面板" { onclick: .TogglePanel }
            }
        }
    }
    on {
        .TogglePanel -> { .show_panel = !.show_panel }
    }
}
"##;
    let cfg = LvglConfig {
        header_include: Some("tab5_cn.h".to_string()),
        font_prefix: Some("lv_font_cjk".to_string()),
        enable_keyboard: true,
        enable_animations: true,
    };
    let out = transpile_lvgl_split_aura(src, cfg).expect("Tab5Chinese compile");
    // Custom CJK font declarations & bindings
    assert!(out.header.contains("LV_FONT_DECLARE(lv_font_cjk_14);"));
    assert!(out.header.contains("LV_FONT_DECLARE(lv_font_cjk_24);"));
    assert!(out.source.contains("&lv_font_cjk_16"));
    assert!(out.source.contains("&lv_font_cjk_24"));
    assert!(!out.source.contains("&lv_font_montserrat_"));
    // Chinese UTF-8 preserved verbatim
    assert!(out.source.contains("\"系统设置\""));
    assert!(out.source.contains("\"你好 Tab5\""));
    // Auto-popup virtual keyboard
    assert!(out.header.contains("lv_obj_t *vkbd;"));
    assert!(out.source.contains("lv_keyboard_create(lv_layer_top())"));
    assert!(out.source.contains("lv_keyboard_set_textarea(ui->vkbd, ta)"));
    // Smooth lv_anim_t reveal transition
    assert!(out.source.contains("tab5_chinese_anim_reveal("));
    assert!(out.source.contains("lv_anim_set_path_cb(&a, lv_anim_path_ease_out)"));
}
