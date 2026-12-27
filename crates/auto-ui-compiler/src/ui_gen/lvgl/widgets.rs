//! Built-in icon symbols, badge variants, option normalization, and chart helpers
//! for the `a2lvgl` (AURA -> LVGL v9 C11) compiler backend.

/// Map a semantic icon name (e.g. `"home"`, `"wifi"`, `"settings"`, `"check"`)
/// to an LVGL v9 built-in FontAwesome symbol macro (`LV_SYMBOL_*`, bundled directly
/// inside `lv_font_montserrat_*` so it costs zero extra ROM).
pub fn icon_name_to_lv_symbol(name: &str) -> &'static str {
    match name.trim().to_ascii_lowercase().as_str() {
        "home" => "LV_SYMBOL_HOME",
        "settings" | "gear" | "cog" => "LV_SYMBOL_SETTINGS",
        "wifi" => "LV_SYMBOL_WIFI",
        "bluetooth" | "bt" => "LV_SYMBOL_BLUETOOTH",
        "battery" | "battery-full" => "LV_SYMBOL_BATTERY_FULL",
        "battery-3" => "LV_SYMBOL_BATTERY_3",
        "battery-2" => "LV_SYMBOL_BATTERY_2",
        "battery-1" => "LV_SYMBOL_BATTERY_1",
        "battery-empty" => "LV_SYMBOL_BATTERY_EMPTY",
        "charge" | "charging" | "bolt" => "LV_SYMBOL_CHARGE",
        "bell" | "notification" => "LV_SYMBOL_BELL",
        "check" | "ok" | "done" => "LV_SYMBOL_OK",
        "close" | "x" | "cancel" => "LV_SYMBOL_CLOSE",
        "power" => "LV_SYMBOL_POWER",
        "play" => "LV_SYMBOL_PLAY",
        "pause" => "LV_SYMBOL_PAUSE",
        "stop" => "LV_SYMBOL_STOP",
        "next" => "LV_SYMBOL_NEXT",
        "prev" | "previous" => "LV_SYMBOL_PREV",
        "plus" | "add" => "LV_SYMBOL_PLUS",
        "minus" | "remove" => "LV_SYMBOL_MINUS",
        "refresh" | "sync" | "reload" => "LV_SYMBOL_REFRESH",
        "save" | "disk" => "LV_SYMBOL_SAVE",
        "download" => "LV_SYMBOL_DOWNLOAD",
        "upload" => "LV_SYMBOL_UPLOAD",
        "warning" | "alert" | "alert-triangle" => "LV_SYMBOL_WARNING",
        "edit" | "pencil" => "LV_SYMBOL_EDIT",
        "trash" | "delete" => "LV_SYMBOL_TRASH",
        "list" | "menu" => "LV_SYMBOL_LIST",
        "file" | "document" => "LV_SYMBOL_FILE",
        "folder" | "directory" => "LV_SYMBOL_DIRECTORY",
        "image" | "photo" => "LV_SYMBOL_IMAGE",
        "audio" | "music" => "LV_SYMBOL_AUDIO",
        "video" => "LV_SYMBOL_VIDEO",
        "volume" | "volume-max" => "LV_SYMBOL_VOLUME_MAX",
        "volume-mid" => "LV_SYMBOL_VOLUME_MID",
        "mute" | "volume-x" => "LV_SYMBOL_MUTE",
        "usb" => "LV_SYMBOL_USB",
        "sd" | "sd-card" => "LV_SYMBOL_SD_CARD",
        "drive" | "storage" => "LV_SYMBOL_DRIVE",
        "eye" | "eye-open" => "LV_SYMBOL_EYE_OPEN",
        "eye-off" | "eye-close" => "LV_SYMBOL_EYE_CLOSE",
        "gps" | "map-pin" | "location" => "LV_SYMBOL_GPS",
        "up" | "chevron-up" => "LV_SYMBOL_UP",
        "down" | "chevron-down" => "LV_SYMBOL_DOWN",
        "left" | "chevron-left" => "LV_SYMBOL_LEFT",
        "right" | "chevron-right" => "LV_SYMBOL_RIGHT",
        "keyboard" => "LV_SYMBOL_KEYBOARD",
        "copy" => "LV_SYMBOL_COPY",
        "cut" => "LV_SYMBOL_CUT",
        "paste" => "LV_SYMBOL_PASTE",
        "call" | "phone" => "LV_SYMBOL_CALL",
        "search" | "bullet" | _ => "LV_SYMBOL_BULLET",
    }
}

/// Resolve semantic `badge` / `chip` / `tag` variant colors `(bg_hex, fg_hex)`.
pub fn badge_variant_colors(variant: &str) -> (u32, u32) {
    match variant.trim().to_ascii_lowercase().as_str() {
        "primary" | "default" => (0x2563eb, 0xffffff),
        "secondary" => (0x334155, 0xf8fafc),
        "success" | "ok" => (0x16a34a, 0xffffff),
        "warning" | "warn" => (0xd97706, 0xffffff),
        "destructive" | "danger" | "error" => (0xdc2626, 0xffffff),
        "info" => (0x0284c7, 0xffffff),
        "outline" => (0x1e293b, 0xe2e8f0),
        _ => (0x334155, 0xf8fafc),
    }
}

/// Normalize an options string (`"Low,Medium,High"` or `"Low\nMedium\nHigh"`)
/// into LVGL's newline-delimited option format (`"Low\nMedium\nHigh"`).
pub fn normalize_lvgl_options(raw: &str) -> String {
    if raw.contains('\n') {
        raw.to_string()
    } else {
        raw.split(',')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Map a chart `type:` string prop to an LVGL `LV_CHART_TYPE_*` enum constant.
pub fn chart_type_enum(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "bar" | "column" => "LV_CHART_TYPE_BAR",
        "scatter" | "points" => "LV_CHART_TYPE_SCATTER",
        "none" => "LV_CHART_TYPE_NONE",
        _ => "LV_CHART_TYPE_LINE",
    }
}
