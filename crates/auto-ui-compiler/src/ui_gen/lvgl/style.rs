//! Tailwind / AURA style class translation to LVGL v9 C API calls.
//!
//! Supports both static utility strings (emitted once in `<prefix>_init`) and
//! conditional style expressions (`if .dark_mode { ... } else { ... }`, emitted
//! inside `<prefix>_apply_dirty` guarded by the exact referenced `DIRTY_*` bits).

use crate::style::{Color, SizeValue, StyleClass, StyleParser};

/// Convert an AURA `Color` into a 24-bit RGB hex integer (`0xRRGGBB`).
pub fn color_to_hex(color: &Color) -> u32 {
    let (r, g, b) = color.to_rgb8();
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

fn is_transparent(color: &Color) -> bool {
    matches!(color, Color::Rgba { a: 0, .. })
}

fn size_to_lvgl_dim(size: SizeValue) -> Option<String> {
    match size {
        SizeValue::Full | SizeValue::Screen => Some("LV_PCT(100)".to_string()),
        SizeValue::Half => Some("LV_PCT(50)".to_string()),
        SizeValue::Third => Some("LV_PCT(33)".to_string()),
        SizeValue::TwoThirds => Some("LV_PCT(67)".to_string()),
        SizeValue::Quarter => Some("LV_PCT(25)".to_string()),
        SizeValue::ThreeQuarters => Some("LV_PCT(75)".to_string()),
        SizeValue::Auto => Some("LV_SIZE_CONTENT".to_string()),
        SizeValue::Fixed(u) => Some(format!("{}", u * 4)),
        SizeValue::Pixels(px) => Some(format!("{}", px.round() as i32)),
        SizeValue::Fraction(num, den) if den > 0 => {
            let pct = ((num as u32) * 100) / (den as u32);
            Some(format!("LV_PCT({})", pct))
        }
        _ => None,
    }
}

fn parse_bracket_px(token: &str, prefix: &str) -> Option<i32> {
    let inner = token.strip_prefix(prefix)?.strip_suffix(']')?;
    let num = inner.strip_suffix("px").unwrap_or(inner);
    num.parse::<f32>().ok().map(|v| v.round() as i32)
}

fn parse_bracket_hex(token: &str, prefix: &str) -> Option<u32> {
    let inner = token.strip_prefix(prefix)?.strip_suffix(']')?;
    let hex = inner.strip_prefix('#')?;
    if hex.len() == 6 {
        u32::from_str_radix(hex, 16).ok()
    } else if hex.len() == 3 {
        let mut expanded = String::with_capacity(6);
        for c in hex.chars() {
            expanded.push(c);
            expanded.push(c);
        }
        u32::from_str_radix(&expanded, 16).ok()
    } else {
        None
    }
}

/// Emit LVGL v9 style statements for a space-separated utility class string
/// targeting C expression `obj` (e.g. `"ui->ctrl_card"`).
///
/// Flex alignment tokens (`justify-*`, `items-*`) are combined into a single
/// `lv_obj_set_flex_align(obj, main, cross, cross)` call when present.
pub fn style_str_to_lvgl_stmts(obj: &str, style_str: &str) -> Vec<String> {
    let mut stmts = Vec::new();
    let mut flex_main: Option<&'static str> = None;
    let mut flex_cross: Option<&'static str> = None;

    let parser = StyleParser::new();

    for raw in style_str.split_whitespace() {
        // 1. Handle tokens that StyleParser doesn't include or that need exact px/hex overrides.
        match raw {
            "justify-evenly" => {
                flex_main = Some("LV_FLEX_ALIGN_SPACE_EVENLY");
                continue;
            }
            "justify-around" => {
                flex_main = Some("LV_FLEX_ALIGN_SPACE_AROUND");
                continue;
            }
            "center" | "self-center" => {
                stmts.push(format!("lv_obj_center({});", obj));
                continue;
            }
            "bg-transparent" => {
                stmts.push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_TRANSP, 0);", obj));
                continue;
            }
            "scrollable" => {
                stmts.push(format!("lv_obj_add_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                continue;
            }
            "text-wrap" | "whitespace-normal" => {
                stmts.push(format!("lv_label_set_long_mode({}, LV_LABEL_LONG_WRAP);", obj));
                continue;
            }
            _ => {}
        }

        // Arbitrary bracket tokens: bg-[#...], text-[#...], border-[#...],
        // w-[Npx], h-[Npx], rounded-[Npx], gap-[Npx], gap-y-[Npx], gap-x-[Npx], p-[Npx], border-[Npx].
        if let Some(hex) = parse_bracket_hex(raw, "bg-[") {
            stmts.push(format!(
                "lv_obj_set_style_bg_color({}, lv_color_hex(0x{:06x}u), 0);",
                obj, hex
            ));
            stmts.push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);", obj));
            continue;
        }
        if let Some(hex) = parse_bracket_hex(raw, "text-[") {
            stmts.push(format!(
                "lv_obj_set_style_text_color({}, lv_color_hex(0x{:06x}u), 0);",
                obj, hex
            ));
            continue;
        }
        if let Some(hex) = parse_bracket_hex(raw, "border-[") {
            stmts.push(format!(
                "lv_obj_set_style_border_color({}, lv_color_hex(0x{:06x}u), 0);",
                obj, hex
            ));
            continue;
        }
        if let Some(px) = parse_bracket_px(raw, "w-[") {
            stmts.push(format!("lv_obj_set_width({}, {});", obj, px));
            continue;
        }
        if let Some(px) = parse_bracket_px(raw, "h-[") {
            stmts.push(format!("lv_obj_set_height({}, {});", obj, px));
            continue;
        }
        if let Some(px) = parse_bracket_px(raw, "rounded-[") {
            stmts.push(format!("lv_obj_set_style_radius({}, {}, 0);", obj, px));
            continue;
        }
        if let Some(px) = parse_bracket_px(raw, "gap-y-[") {
            stmts.push(format!("lv_obj_set_style_pad_row({}, {}, 0);", obj, px));
            continue;
        }
        if let Some(px) = parse_bracket_px(raw, "gap-x-[") {
            stmts.push(format!("lv_obj_set_style_pad_column({}, {}, 0);", obj, px));
            continue;
        }
        if let Some(px) = parse_bracket_px(raw, "gap-[") {
            stmts.push(format!("lv_obj_set_style_pad_gap({}, {}, 0);", obj, px));
            continue;
        }
        if let Some(px) = parse_bracket_px(raw, "p-[") {
            stmts.push(format!("lv_obj_set_style_pad_all({}, {}, 0);", obj, px));
            continue;
        }
        if let Some(px) = parse_bracket_px(raw, "border-[") {
            stmts.push(format!("lv_obj_set_style_border_width({}, {}, 0);", obj, px));
            continue;
        }

        // 2. Delegate standard Tailwind / semantic tokens to AutoUI's unified StyleParser.
        let Ok(classes) = parser.parse(raw) else {
            continue;
        };
        for cls in classes {
            match cls {
                StyleClass::Padding(sz) => {
                    stmts.push(format!("lv_obj_set_style_pad_all({}, {}, 0);", obj, sz.to_pixels()));
                }
                StyleClass::PaddingX(sz) => {
                    stmts.push(format!("lv_obj_set_style_pad_hor({}, {}, 0);", obj, sz.to_pixels()));
                }
                StyleClass::PaddingY(sz) => {
                    stmts.push(format!("lv_obj_set_style_pad_ver({}, {}, 0);", obj, sz.to_pixels()));
                }
                StyleClass::PaddingTop(sz) => {
                    stmts.push(format!("lv_obj_set_style_pad_top({}, {}, 0);", obj, sz.to_pixels()));
                }
                StyleClass::PaddingBottom(sz) => {
                    stmts.push(format!("lv_obj_set_style_pad_bottom({}, {}, 0);", obj, sz.to_pixels()));
                }
                StyleClass::PaddingLeft(sz) => {
                    stmts.push(format!("lv_obj_set_style_pad_left({}, {}, 0);", obj, sz.to_pixels()));
                }
                StyleClass::PaddingRight(sz) => {
                    stmts.push(format!("lv_obj_set_style_pad_right({}, {}, 0);", obj, sz.to_pixels()));
                }
                StyleClass::Gap(sz) => {
                    stmts.push(format!("lv_obj_set_style_pad_gap({}, {}, 0);", obj, sz.to_pixels()));
                }
                StyleClass::BackgroundColor(color) => {
                    if is_transparent(&color) {
                        stmts.push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_TRANSP, 0);", obj));
                    } else {
                        let hex = color_to_hex(&color);
                        stmts.push(format!(
                            "lv_obj_set_style_bg_color({}, lv_color_hex(0x{:06x}u), 0);",
                            obj, hex
                        ));
                        stmts.push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);", obj));
                    }
                }
                StyleClass::TextColor(color) => {
                    let hex = color_to_hex(&color);
                    stmts.push(format!(
                        "lv_obj_set_style_text_color({}, lv_color_hex(0x{:06x}u), 0);",
                        obj, hex
                    ));
                }
                StyleClass::Border => {
                    stmts.push(format!("lv_obj_set_style_border_width({}, 1, 0);", obj));
                }
                StyleClass::Border0 => {
                    stmts.push(format!("lv_obj_set_style_border_width({}, 0, 0);", obj));
                }
                StyleClass::BorderWidth(w) => {
                    stmts.push(format!(
                        "lv_obj_set_style_border_width({}, {}, 0);",
                        obj,
                        w.round() as i32
                    ));
                }
                StyleClass::BorderColor(color) => {
                    let hex = color_to_hex(&color);
                    stmts.push(format!(
                        "lv_obj_set_style_border_color({}, lv_color_hex(0x{:06x}u), 0);",
                        obj, hex
                    ));
                }
                StyleClass::Width(sz) => {
                    if let Some(dim) = size_to_lvgl_dim(sz) {
                        stmts.push(format!("lv_obj_set_width({}, {});", obj, dim));
                    }
                }
                StyleClass::Height(sz) => {
                    if let Some(dim) = size_to_lvgl_dim(sz) {
                        stmts.push(format!("lv_obj_set_height({}, {});", obj, dim));
                    }
                }
                StyleClass::FlexRow => {
                    stmts.push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_ROW);", obj));
                }
                StyleClass::FlexCol => {
                    stmts.push(format!("lv_obj_set_flex_flow({}, LV_FLEX_FLOW_COLUMN);", obj));
                }
                StyleClass::Flex1 => {
                    stmts.push(format!("lv_obj_set_flex_grow({}, 1);", obj));
                }
                StyleClass::ItemsCenter => {
                    flex_cross = Some("LV_FLEX_ALIGN_CENTER");
                }
                StyleClass::ItemsStart => {
                    flex_cross = Some("LV_FLEX_ALIGN_START");
                }
                StyleClass::ItemsEnd => {
                    flex_cross = Some("LV_FLEX_ALIGN_END");
                }
                StyleClass::JustifyCenter => {
                    flex_main = Some("LV_FLEX_ALIGN_CENTER");
                }
                StyleClass::JustifyBetween => {
                    flex_main = Some("LV_FLEX_ALIGN_SPACE_BETWEEN");
                }
                StyleClass::JustifyStart => {
                    flex_main = Some("LV_FLEX_ALIGN_START");
                }
                StyleClass::JustifyEnd => {
                    flex_main = Some("LV_FLEX_ALIGN_END");
                }
                StyleClass::RoundedNone => {
                    stmts.push(format!("lv_obj_set_style_radius({}, 0, 0);", obj));
                }
                StyleClass::RoundedSm => {
                    stmts.push(format!("lv_obj_set_style_radius({}, 2, 0);", obj));
                }
                StyleClass::Rounded => {
                    stmts.push(format!("lv_obj_set_style_radius({}, 4, 0);", obj));
                }
                StyleClass::RoundedMd => {
                    stmts.push(format!("lv_obj_set_style_radius({}, 6, 0);", obj));
                }
                StyleClass::RoundedLg => {
                    stmts.push(format!("lv_obj_set_style_radius({}, 8, 0);", obj));
                }
                StyleClass::RoundedXl => {
                    stmts.push(format!("lv_obj_set_style_radius({}, 12, 0);", obj));
                }
                StyleClass::Rounded2Xl => {
                    stmts.push(format!("lv_obj_set_style_radius({}, 16, 0);", obj));
                }
                StyleClass::Rounded3Xl => {
                    stmts.push(format!("lv_obj_set_style_radius({}, 24, 0);", obj));
                }
                StyleClass::RoundedFull => {
                    stmts.push(format!("lv_obj_set_style_radius({}, LV_RADIUS_CIRCLE, 0);", obj));
                }
                StyleClass::TextXs | StyleClass::TextSm => {
                    stmts.push(format!(
                        "lv_obj_set_style_text_font({}, &lv_font_montserrat_14, 0);",
                        obj
                    ));
                }
                StyleClass::TextBase => {
                    stmts.push(format!(
                        "lv_obj_set_style_text_font({}, &lv_font_montserrat_16, 0);",
                        obj
                    ));
                }
                StyleClass::TextLg | StyleClass::TextXl | StyleClass::Text2Xl => {
                    stmts.push(format!(
                        "lv_obj_set_style_text_font({}, &lv_font_montserrat_24, 0);",
                        obj
                    ));
                }
                StyleClass::Text3Xl
                | StyleClass::Text4Xl
                | StyleClass::Text5Xl
                | StyleClass::Text6Xl
                | StyleClass::Text7Xl
                | StyleClass::Text8Xl
                | StyleClass::Text9Xl => {
                    stmts.push(format!(
                        "lv_obj_set_style_text_font({}, &lv_font_montserrat_32, 0);",
                        obj
                    ));
                }
                StyleClass::TextCenter => {
                    stmts.push(format!(
                        "lv_obj_set_style_text_align({}, LV_TEXT_ALIGN_CENTER, 0);",
                        obj
                    ));
                }
                StyleClass::TextLeft => {
                    stmts.push(format!(
                        "lv_obj_set_style_text_align({}, LV_TEXT_ALIGN_LEFT, 0);",
                        obj
                    ));
                }
                StyleClass::TextRight => {
                    stmts.push(format!(
                        "lv_obj_set_style_text_align({}, LV_TEXT_ALIGN_RIGHT, 0);",
                        obj
                    ));
                }
                _ => {}
            }
        }
    }

    if flex_main.is_some() || flex_cross.is_some() {
        let m = flex_main.unwrap_or("LV_FLEX_ALIGN_START");
        let c = flex_cross.unwrap_or("LV_FLEX_ALIGN_START");
        stmts.push(format!("lv_obj_set_flex_align({}, {}, {}, {});", obj, m, c, c));
    }

    stmts
}

/// Resolve a color literal prop (`"#38bdf8"`, `"sky-400"`, `"white"`) into 24-bit RGB hex.
pub fn parse_color_prop(raw: &str) -> Option<u32> {
    let s = raw.trim();
    if s.starts_with('#') {
        Color::from_hex(s).ok().map(|c| color_to_hex(&c))
    } else {
        Color::from_tailwind(s).ok().map(|c| color_to_hex(&c))
    }
}
