//! Tailwind / AURA style class translation to LVGL v9 C API calls.
//!
//! Supports:
//! - Static utility classes (emitted once in `<prefix>_init`)
//! - Official semantic design tokens (`bg-background`, `bg-card`, `bg-primary`,
//!   `bg-secondary`, `bg-muted`, `bg-accent`, `bg-success`, `bg-destructive`,
//!   `text-foreground`, `text-muted-foreground`, `text-primary`, `border-border`, ...)
//!   resolved across **Auto Light**, **Auto Dark**, **Solarized Light**, and **Solarized Dark**
//! - Gradients (`bg-gradient-to-r`, `bg-gradient-to-b`, `from-*`, `to-*`) mapped to
//!   LVGL `lv_obj_set_style_bg_grad_color` + `LV_GRAD_DIR_HOR` / `LV_GRAD_DIR_VER`
//! - Conditional style expressions (`if .dark_mode { ... } else { ... }`)

use crate::style::{Color, SizeValue, StyleClass, StyleParser};

/// Semantic color palette for AutoUI design-token lowering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePalette {
    AutoLight,
    AutoDark,
    SolarizedLight,
    SolarizedDark,
}

#[derive(Debug, Clone, Copy)]
struct PaletteColors {
    background: u32,
    foreground: u32,
    card: u32,
    card_fg: u32,
    primary: u32,
    primary_fg: u32,
    secondary: u32,
    secondary_fg: u32,
    muted: u32,
    muted_fg: u32,
    accent: u32,
    accent_fg: u32,
    destructive: u32,
    destructive_fg: u32,
    success: u32,
    border: u32,
    input: u32,
}

fn palette_colors(p: ThemePalette) -> PaletteColors {
    match p {
        ThemePalette::AutoLight => PaletteColors {
            background: 0xf8fafc,
            foreground: 0x0f172a,
            card: 0xffffff,
            card_fg: 0x0f172a,
            primary: 0x2563eb,
            primary_fg: 0xffffff,
            secondary: 0xe2e8f0,
            secondary_fg: 0x1e293b,
            muted: 0xf1f5f9,
            muted_fg: 0x64748b,
            accent: 0x6366f1,
            accent_fg: 0xffffff,
            destructive: 0xef4444,
            destructive_fg: 0xffffff,
            success: 0x22c55e,
            border: 0xcbd5e1,
            input: 0xcbd5e1,
        },
        ThemePalette::AutoDark => PaletteColors {
            background: 0x0f172a,
            foreground: 0xf8fafc,
            card: 0x1e293b,
            card_fg: 0xf8fafc,
            primary: 0x3b82f6,
            primary_fg: 0xffffff,
            secondary: 0x334155,
            secondary_fg: 0xf1f5f9,
            muted: 0x1e293b,
            muted_fg: 0x94a3b8,
            accent: 0x818cf8,
            accent_fg: 0x0f172a,
            destructive: 0xf87171,
            destructive_fg: 0x0f172a,
            success: 0x4ade80,
            border: 0x334155,
            input: 0x475569,
        },
        ThemePalette::SolarizedLight => PaletteColors {
            background: 0xfdf6e3,
            foreground: 0x073642,
            card: 0xeee8d5,
            card_fg: 0x073642,
            primary: 0x268bd2,
            primary_fg: 0xfdf6e3,
            secondary: 0xe2dcc8,
            secondary_fg: 0x586e75,
            muted: 0xeee8d5,
            muted_fg: 0x657b83,
            accent: 0x2aa198,
            accent_fg: 0xfdf6e3,
            destructive: 0xdc322f,
            destructive_fg: 0xfdf6e3,
            success: 0x859900,
            border: 0xd3cbb7,
            input: 0xc9c1ad,
        },
        ThemePalette::SolarizedDark => PaletteColors {
            background: 0x002b36,
            foreground: 0xeee8d5,
            card: 0x073642,
            card_fg: 0xeee8d5,
            primary: 0x268bd2,
            primary_fg: 0xfdf6e3,
            secondary: 0x0c4250,
            secondary_fg: 0x93a1a1,
            muted: 0x073642,
            muted_fg: 0x839496,
            accent: 0x2aa198,
            accent_fg: 0x002b36,
            destructive: 0xdc322f,
            destructive_fg: 0xfdf6e3,
            success: 0x859900,
            border: 0x184e5c,
            input: 0x235c6b,
        },
    }
}

fn strip_opacity_suffix(tok: &str) -> &str {
    tok.split('/').next().unwrap_or(tok)
}

fn resolve_semantic_color(tok: &str, pal: PaletteColors) -> Option<(&'static str, u32)> {
    let base = strip_opacity_suffix(tok);
    if let Some(role) = base.strip_prefix("bg-") {
        let hex = match role {
            "background" => pal.background,
            "card" => pal.card,
            "primary" => pal.primary,
            "secondary" => pal.secondary,
            "muted" => pal.muted,
            "accent" => pal.accent,
            "destructive" => pal.destructive,
            "success" => pal.success,
            "input" => pal.input,
            _ => return None,
        };
        return Some(("bg", hex));
    }
    if let Some(role) = base.strip_prefix("text-") {
        let hex = match role {
            "foreground" => pal.foreground,
            "card-foreground" => pal.card_fg,
            "primary" => pal.primary,
            "primary-foreground" => pal.primary_fg,
            "secondary-foreground" => pal.secondary_fg,
            "muted-foreground" => pal.muted_fg,
            "accent-foreground" => pal.accent_fg,
            "destructive" => pal.destructive,
            "destructive-foreground" => pal.destructive_fg,
            "success" => pal.success,
            _ => return None,
        };
        return Some(("text", hex));
    }
    if let Some(role) = base.strip_prefix("border-") {
        let hex = match role {
            "border" => pal.border,
            "input" => pal.input,
            "primary" => pal.primary,
            "destructive" => pal.destructive,
            "secondary" => pal.secondary,
            _ => return None,
        };
        return Some(("border", hex));
    }
    None
}

/// Return true if `style_str` uses any semantic design token (`bg-card`, `text-foreground`, etc.).
pub fn has_semantic_tokens(style_str: &str) -> bool {
    let pal = palette_colors(ThemePalette::AutoLight);
    style_str
        .split_whitespace()
        .any(|tok| resolve_semantic_color(tok, pal).is_some())
}

/// Emit ONLY the semantic design-token color statements for `palette` (used for reactive theme swaps).
pub fn semantic_style_stmts(obj: &str, style_str: &str, palette: ThemePalette) -> Vec<String> {
    let pal = palette_colors(palette);
    let mut stmts = Vec::new();
    for raw in style_str.split_whitespace() {
        if raw.contains(':') {
            continue; // skip hover:/active:/dark: modifiers
        }
        if let Some((kind, hex)) = resolve_semantic_color(raw, pal) {
            match kind {
                "bg" => {
                    stmts.push(format!(
                        "lv_obj_set_style_bg_color({}, lv_color_hex(0x{:06x}u), 0);",
                        obj, hex
                    ));
                    stmts.push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);", obj));
                }
                "text" => {
                    stmts.push(format!(
                        "lv_obj_set_style_text_color({}, lv_color_hex(0x{:06x}u), 0);",
                        obj, hex
                    ));
                }
                "border" => {
                    stmts.push(format!(
                        "lv_obj_set_style_border_color({}, lv_color_hex(0x{:06x}u), 0);",
                        obj, hex
                    ));
                }
                _ => {}
            }
        }
    }
    stmts
}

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

/// Emit LVGL v9 style statements using the default palette (`AutoLight`).
pub fn style_str_to_lvgl_stmts(obj: &str, style_str: &str) -> Vec<String> {
    style_str_to_lvgl_stmts_themed(obj, style_str, ThemePalette::AutoLight)
}

/// Emit LVGL v9 style statements for a space-separated utility class string
/// targeting C expression `obj`, resolving semantic tokens via `palette`.
pub fn style_str_to_lvgl_stmts_themed(
    obj: &str,
    style_str: &str,
    palette: ThemePalette,
) -> Vec<String> {
    let mut stmts = Vec::new();
    let mut flex_main: Option<&'static str> = None;
    let mut flex_cross: Option<&'static str> = None;
    let mut grad_dir: Option<&'static str> = None;
    let mut grad_from: Option<u32> = None;
    let mut grad_to: Option<u32> = None;

    let pal = palette_colors(palette);
    let parser = StyleParser::new();

    for raw in style_str.split_whitespace() {
        // Ignore state-variant prefixes (`hover:`, `active:`, `focus:`, `dark:`) for static base style.
        if raw.contains(':') && !raw.starts_with('[') {
            continue;
        }

        // 0. Semantic design tokens (Auto / Solarized Light & Dark).
        if let Some((kind, hex)) = resolve_semantic_color(raw, pal) {
            match kind {
                "bg" => {
                    stmts.push(format!(
                        "lv_obj_set_style_bg_color({}, lv_color_hex(0x{:06x}u), 0);",
                        obj, hex
                    ));
                    stmts.push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);", obj));
                }
                "text" => {
                    stmts.push(format!(
                        "lv_obj_set_style_text_color({}, lv_color_hex(0x{:06x}u), 0);",
                        obj, hex
                    ));
                }
                "border" => {
                    stmts.push(format!(
                        "lv_obj_set_style_border_color({}, lv_color_hex(0x{:06x}u), 0);",
                        obj, hex
                    ));
                }
                _ => {}
            }
            continue;
        }

        // 1. Gradients (`bg-gradient-to-r`, `bg-gradient-to-b`, `from-*`, `to-*`).
        if raw == "bg-gradient-to-r" || raw == "bg-gradient-to-l" {
            grad_dir = Some("LV_GRAD_DIR_HOR");
            continue;
        }
        if raw == "bg-gradient-to-b" || raw == "bg-gradient-to-t" {
            grad_dir = Some("LV_GRAD_DIR_VER");
            continue;
        }
        if let Some(c) = raw.strip_prefix("from-") {
            if let Some(hex) = parse_color_prop(c) {
                grad_from = Some(hex);
                continue;
            }
        }
        if let Some(c) = raw.strip_prefix("to-") {
            if let Some(hex) = parse_color_prop(c) {
                grad_to = Some(hex);
                continue;
            }
        }

        // 2. Layout / typography / sizing helpers not covered by StyleParser.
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
            "scrollable" | "overflow-y-auto" => {
                stmts.push(format!("lv_obj_add_flag({}, LV_OBJ_FLAG_SCROLLABLE);", obj));
                continue;
            }
            "text-wrap" | "whitespace-normal" => {
                stmts.push(format!("lv_label_set_long_mode({}, LV_LABEL_LONG_WRAP);", obj));
                continue;
            }
            "leading-relaxed" | "leading-normal" => {
                stmts.push(format!("lv_label_set_long_mode({}, LV_LABEL_LONG_WRAP);", obj));
                stmts.push(format!("lv_obj_set_width({}, LV_PCT(100));", obj));
                continue;
            }
            "mx-auto" => {
                stmts.push(format!("lv_obj_align({}, LV_ALIGN_TOP_MID, 0, 24);", obj));
                continue;
            }
            "underline" => {
                stmts.push(format!(
                    "lv_obj_set_style_text_decor({}, LV_TEXT_DECOR_UNDERLINE, 0);",
                    obj
                ));
                continue;
            }
            "min-h-screen" | "h-screen" => {
                stmts.push(format!("lv_obj_set_height({}, LV_PCT(100));", obj));
                continue;
            }
            "w-fit" | "max-w-fit" => {
                stmts.push(format!("lv_obj_set_width({}, LV_SIZE_CONTENT);", obj));
                continue;
            }
            "max-w-sm" | "w-96" => {
                stmts.push(format!("lv_obj_set_width({}, 384);", obj));
                continue;
            }
            "max-w-md" | "w-112" => {
                stmts.push(format!("lv_obj_set_width({}, 448);", obj));
                continue;
            }
            "max-w-lg" => {
                stmts.push(format!("lv_obj_set_width({}, 512);", obj));
                continue;
            }
            "max-w-xl" => {
                stmts.push(format!("lv_obj_set_width({}, 576);", obj));
                continue;
            }
            "max-w-2xl" => {
                stmts.push(format!("lv_obj_set_width({}, 672);", obj));
                continue;
            }
            "border-b" => {
                stmts.push(format!("lv_obj_set_style_border_width({}, 1, 0);", obj));
                stmts.push(format!(
                    "lv_obj_set_style_border_side({}, LV_BORDER_SIDE_BOTTOM, 0);",
                    obj
                ));
                continue;
            }
            "border-t" => {
                stmts.push(format!("lv_obj_set_style_border_width({}, 1, 0);", obj));
                stmts.push(format!(
                    "lv_obj_set_style_border_side({}, LV_BORDER_SIDE_TOP, 0);",
                    obj
                ));
                continue;
            }
            _ => {}
        }

        // Arbitrary bracket tokens: bg-[#...], text-[#...], border-[#...],
        // w-[Npx], h-[Npx], max-w-[Npx], min-w-[Npx], rounded-[Npx], gap-[Npx], p-[Npx], border-[Npx].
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
        if let Some(px) = parse_bracket_px(raw, "max-w-[") {
            stmts.push(format!("lv_obj_set_style_max_width({}, {}, 0);", obj, px));
            continue;
        }
        if let Some(px) = parse_bracket_px(raw, "min-w-[") {
            stmts.push(format!("lv_obj_set_style_min_width({}, {}, 0);", obj, px));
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

        // 3. Delegate standard Tailwind classes to AutoUI's unified StyleParser.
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

    // Emit LVGL gradient if `from-*` / `to-*` / `bg-gradient-to-*` were specified.
    if let (Some(from_hex), Some(to_hex)) = (grad_from, grad_to) {
        let dir = grad_dir.unwrap_or("LV_GRAD_DIR_HOR");
        stmts.push(format!(
            "lv_obj_set_style_bg_color({}, lv_color_hex(0x{:06x}u), 0);",
            obj, from_hex
        ));
        stmts.push(format!(
            "lv_obj_set_style_bg_grad_color({}, lv_color_hex(0x{:06x}u), 0);",
            obj, to_hex
        ));
        stmts.push(format!("lv_obj_set_style_bg_grad_dir({}, {}, 0);", obj, dir));
        stmts.push(format!("lv_obj_set_style_bg_opa({}, LV_OPA_COVER, 0);", obj));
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
