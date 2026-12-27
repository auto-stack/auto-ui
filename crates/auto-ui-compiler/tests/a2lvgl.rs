//! Unit tests for the `a2lvgl` (AURA -> static LVGL v9 C11) compiler backend (M-05).

use auto_ui_compiler::ui_gen::{
    transpile_lvgl_aura, transpile_lvgl_split_aura, LvglConfig,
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
