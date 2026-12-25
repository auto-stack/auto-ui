//! PLAN-056: Responsive 3-column workspace layout geometry, narrow-window
//! temporary drawer state, corrupted/oversized preference clamping, and
//! focus-return invariants shared conceptually between native AV and Vue.

use serde::{Deserialize, Serialize};

pub const MIN_SIDEBAR_WIDTH: i32 = 180;
pub const MAX_SIDEBAR_WIDTH: i32 = 420;
pub const COMPACT_MAX_SIDEBAR_WIDTH: i32 = 300;
pub const DEFAULT_LEFT_WIDTH: i32 = 240;
pub const DEFAULT_RIGHT_WIDTH: i32 = 260;
pub const MIN_CENTER_EDITOR_WIDTH: i32 = 320;
pub const WIDE_BREAKPOINT: i32 = 1200;
pub const NARROW_BREAKPOINT: i32 = 900;
pub const RIBBON_WIDTH: i32 = 40;
pub const READABLE_LINE_MAX_WIDTH: i32 = 720;
pub const DEFAULT_READABLE_WIDTH: bool = true;
pub const DEFAULT_FONT_SIZE: i32 = 16;
pub const MIN_FONT_SIZE: i32 = 14;
pub const MAX_FONT_SIZE: i32 = 20;
pub const DEFAULT_LINE_HEIGHT_X100: i32 = 175;
pub const MIN_LINE_HEIGHT_X100: i32 = 150;
pub const MAX_LINE_HEIGHT_X100: i32 = 190;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutBreakpoint {
    Wide,
    Compact,
    Narrow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LeftWorkspaceTab {
    Files,
    Search,
    Tags,
    Trash,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RightDocTab {
    Outline,
    Backlinks,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NarrowDrawerSide {
    None,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TypographyFontFamily {
    Sans,
    Serif,
    Mono,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceLayoutPrefs {
    pub left_open: bool,
    pub left_tab: LeftWorkspaceTab,
    pub left_width: i32,
    pub right_open: bool,
    pub right_tab: RightDocTab,
    pub right_width: i32,
    pub focus_mode: bool,
    #[serde(default = "default_readable_width")]
    pub readable_width: bool,
    #[serde(default = "default_font_size")]
    pub font_size: i32,
    #[serde(default = "default_line_height_x100")]
    pub line_height_x100: i32,
    #[serde(default = "default_font_family")]
    pub font_family: TypographyFontFamily,
}

fn default_readable_width() -> bool {
    DEFAULT_READABLE_WIDTH
}
fn default_font_size() -> i32 {
    DEFAULT_FONT_SIZE
}
fn default_line_height_x100() -> i32 {
    DEFAULT_LINE_HEIGHT_X100
}
fn default_font_family() -> TypographyFontFamily {
    TypographyFontFamily::Sans
}

impl Default for WorkspaceLayoutPrefs {
    fn default() -> Self {
        Self {
            left_open: true,
            left_tab: LeftWorkspaceTab::Files,
            left_width: DEFAULT_LEFT_WIDTH,
            right_open: false,
            right_tab: RightDocTab::Outline,
            right_width: DEFAULT_RIGHT_WIDTH,
            focus_mode: false,
            readable_width: DEFAULT_READABLE_WIDTH,
            font_size: DEFAULT_FONT_SIZE,
            line_height_x100: DEFAULT_LINE_HEIGHT_X100,
            font_family: TypographyFontFamily::Sans,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitizedPrefsResult {
    pub prefs: WorkspaceLayoutPrefs,
    pub corrupt_recovered: bool,
    pub clamped: bool,
    pub diagnostic: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedWorkspaceGeometry {
    pub breakpoint: LayoutBreakpoint,
    pub effective_viewport_w: i32,
    pub effective_viewport_h: i32,
    pub show_left_inline: bool,
    pub show_right_inline: bool,
    pub left_width: i32,
    pub right_width: i32,
    pub center_width: i32,
    pub active_drawer: NarrowDrawerSide,
    pub drawer_width: i32,
    pub chrome_hidden_for_focus: bool,
    pub danger_banners_visible: bool,
}

fn clamp_pref_width(raw: i32, default_w: i32, clamped: &mut bool) -> i32 {
    // Wildly absurd values (e.g. 99999 or -500) fall back to clean usable defaults.
    if raw < 120 || raw > 600 {
        *clamped = true;
        return default_w;
    }
    let c = raw.clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);
    if c != raw {
        *clamped = true;
    }
    c
}

pub fn clamp_font_size(raw: i32, clamped: &mut bool) -> i32 {
    if raw < 10 || raw > 36 {
        *clamped = true;
        return DEFAULT_FONT_SIZE;
    }
    let c = raw.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
    if c != raw {
        *clamped = true;
    }
    c
}

pub fn clamp_line_height_x100(raw_x100: i32, clamped: &mut bool) -> i32 {
    if raw_x100 < 100 || raw_x100 > 300 {
        *clamped = true;
        return DEFAULT_LINE_HEIGHT_X100;
    }
    let c = raw_x100.clamp(MIN_LINE_HEIGHT_X100, MAX_LINE_HEIGHT_X100);
    if c != raw_x100 {
        *clamped = true;
    }
    c
}

pub fn resolve_ribbon_visible(breakpoint: LayoutBreakpoint, focus_mode: bool) -> bool {
    !focus_mode && breakpoint != LayoutBreakpoint::Narrow
}

pub fn resolve_readable_content_width(center_width: i32, readable_width: bool) -> i32 {
    if readable_width {
        center_width.min(READABLE_LINE_MAX_WIDTH).max(0)
    } else {
        center_width.max(0)
    }
}

/// Parse and sanitize persisted `layout-prefs.json` without ever panicking or
/// propagating corrupted/oversized settings into unreadable layouts.
pub fn parse_and_sanitize_layout_prefs(raw_json: &str) -> SanitizedPrefsResult {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return SanitizedPrefsResult {
            prefs: WorkspaceLayoutPrefs::default(),
            corrupt_recovered: true,
            clamped: false,
            diagnostic: "布局配置为空或已截断，已回退到默认布局".to_string(),
        };
    }

    let val: serde_json::Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(_) => {
            return SanitizedPrefsResult {
                prefs: WorkspaceLayoutPrefs::default(),
                corrupt_recovered: true,
                clamped: false,
                diagnostic: "布局配置 JSON 损坏，已回退到默认布局".to_string(),
            };
        }
    };

    let obj = match val.as_object() {
        Some(o) => o,
        None => {
            return SanitizedPrefsResult {
                prefs: WorkspaceLayoutPrefs::default(),
                corrupt_recovered: true,
                clamped: false,
                diagnostic: "布局配置根节点非法，已回退到默认布局".to_string(),
            };
        }
    };

    if let Some(ver) = obj.get("version") {
        if ver.as_i64() != Some(1) {
            return SanitizedPrefsResult {
                prefs: WorkspaceLayoutPrefs::default(),
                corrupt_recovered: true,
                clamped: false,
                diagnostic: "布局配置版本不受支持，已回退到默认布局".to_string(),
            };
        }
    }

    let mut clamped = false;
    let mut prefs = WorkspaceLayoutPrefs::default();

    if let Some(v) = obj.get("left_open") {
        match v.as_bool() {
            Some(b) => prefs.left_open = b,
            None => clamped = true,
        }
    }
    if let Some(v) = obj.get("right_open") {
        match v.as_bool() {
            Some(b) => prefs.right_open = b,
            None => clamped = true,
        }
    }
    if let Some(v) = obj.get("focus_mode") {
        match v.as_bool() {
            Some(b) => prefs.focus_mode = b,
            None => clamped = true,
        }
    }
    if let Some(v) = obj.get("left_tab") {
        match v.as_str() {
            Some("files") => prefs.left_tab = LeftWorkspaceTab::Files,
            Some("search") => prefs.left_tab = LeftWorkspaceTab::Search,
            Some("tags") => prefs.left_tab = LeftWorkspaceTab::Tags,
            Some("trash") => prefs.left_tab = LeftWorkspaceTab::Trash,
            _ => {
                prefs.left_tab = LeftWorkspaceTab::Files;
                clamped = true;
            }
        }
    }
    if let Some(v) = obj.get("right_tab") {
        match v.as_str() {
            Some("outline") => prefs.right_tab = RightDocTab::Outline,
            Some("backlinks") => prefs.right_tab = RightDocTab::Backlinks,
            Some("history") => prefs.right_tab = RightDocTab::History,
            _ => {
                prefs.right_tab = RightDocTab::Outline;
                clamped = true;
            }
        }
    }
    if let Some(v) = obj.get("left_width") {
        match v.as_i64() {
            Some(n) => {
                let raw = n.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                prefs.left_width = clamp_pref_width(raw, DEFAULT_LEFT_WIDTH, &mut clamped);
            }
            None => {
                prefs.left_width = DEFAULT_LEFT_WIDTH;
                clamped = true;
            }
        }
    }
    if let Some(v) = obj.get("right_width") {
        match v.as_i64() {
            Some(n) => {
                let raw = n.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                prefs.right_width = clamp_pref_width(raw, DEFAULT_RIGHT_WIDTH, &mut clamped);
            }
            None => {
                prefs.right_width = DEFAULT_RIGHT_WIDTH;
                clamped = true;
            }
        }
    }
    if let Some(v) = obj.get("readable_width") {
        match v.as_bool() {
            Some(b) => prefs.readable_width = b,
            None => {
                prefs.readable_width = DEFAULT_READABLE_WIDTH;
                clamped = true;
            }
        }
    }
    if let Some(v) = obj.get("font_size") {
        match v.as_i64() {
            Some(n) => {
                let raw = n.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                prefs.font_size = clamp_font_size(raw, &mut clamped);
            }
            None => {
                prefs.font_size = DEFAULT_FONT_SIZE;
                clamped = true;
            }
        }
    }
    if let Some(v) = obj.get("line_height") {
        match v.as_f64() {
            Some(f) if f.is_finite() => {
                let x100 = (f * 100.0).round();
                let raw = if x100 < (i32::MIN as f64) || x100 > (i32::MAX as f64) {
                    -1
                } else {
                    x100 as i32
                };
                prefs.line_height_x100 = clamp_line_height_x100(raw, &mut clamped);
            }
            _ => {
                prefs.line_height_x100 = DEFAULT_LINE_HEIGHT_X100;
                clamped = true;
            }
        }
    } else if let Some(v) = obj.get("line_height_x100") {
        match v.as_i64() {
            Some(n) => {
                let raw = n.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                prefs.line_height_x100 = clamp_line_height_x100(raw, &mut clamped);
            }
            None => {
                prefs.line_height_x100 = DEFAULT_LINE_HEIGHT_X100;
                clamped = true;
            }
        }
    }
    if let Some(v) = obj.get("font_family") {
        match v.as_str() {
            Some("sans") => prefs.font_family = TypographyFontFamily::Sans,
            Some("serif") => prefs.font_family = TypographyFontFamily::Serif,
            Some("mono") => prefs.font_family = TypographyFontFamily::Mono,
            _ => {
                prefs.font_family = TypographyFontFamily::Sans;
                clamped = true;
            }
        }
    }

    let diagnostic = if clamped {
        "布局栏宽、标签或排版参数超出范围，已自动夹取到安全默认值".to_string()
    } else {
        String::new()
    };

    SanitizedPrefsResult {
        prefs,
        corrupt_recovered: false,
        clamped,
        diagnostic,
    }
}

/// Compute effective logical breakpoint and clamped column/drawer geometry for
/// a given physical/logical viewport and zoom factor (e.g. 1.0 or 1.5).
pub fn resolve_workspace_geometry(
    viewport_w: i32,
    viewport_h: i32,
    zoom_scale: f32,
    standalone_mode: bool,
    prefs: &WorkspaceLayoutPrefs,
    requested_drawer: NarrowDrawerSide,
) -> ResolvedWorkspaceGeometry {
    let scale = if zoom_scale.is_finite() && zoom_scale >= 0.5 && zoom_scale <= 3.0 {
        zoom_scale
    } else {
        1.0
    };
    let eff_w = ((viewport_w.max(320) as f32) / scale).round() as i32;
    let eff_h = ((viewport_h.max(240) as f32) / scale).round() as i32;

    let breakpoint = if eff_w >= WIDE_BREAKPOINT {
        LayoutBreakpoint::Wide
    } else if eff_w >= NARROW_BREAKPOINT {
        LayoutBreakpoint::Compact
    } else {
        LayoutBreakpoint::Narrow
    };

    // Focus mode hides sidebars & non-essential chrome while keeping danger prompts visible.
    if prefs.focus_mode {
        return ResolvedWorkspaceGeometry {
            breakpoint,
            effective_viewport_w: eff_w,
            effective_viewport_h: eff_h,
            show_left_inline: false,
            show_right_inline: false,
            left_width: 0,
            right_width: 0,
            center_width: eff_w,
            active_drawer: NarrowDrawerSide::None,
            drawer_width: 0,
            chrome_hidden_for_focus: true,
            danger_banners_visible: true,
        };
    }

    if breakpoint == LayoutBreakpoint::Narrow {
        let active_drawer = match requested_drawer {
            NarrowDrawerSide::Left if standalone_mode => NarrowDrawerSide::None,
            other => other,
        };
        let drawer_w = if active_drawer != NarrowDrawerSide::None {
            let pref_w = if active_drawer == NarrowDrawerSide::Left {
                prefs.left_width
            } else {
                prefs.right_width
            };
            pref_w.min((eff_w - 48).max(200)).clamp(200, 320)
        } else {
            0
        };
        return ResolvedWorkspaceGeometry {
            breakpoint,
            effective_viewport_w: eff_w,
            effective_viewport_h: eff_h,
            show_left_inline: false,
            show_right_inline: false,
            left_width: 0,
            right_width: 0,
            center_width: eff_w,
            active_drawer,
            drawer_width: drawer_w,
            chrome_hidden_for_focus: false,
            danger_banners_visible: true,
        };
    }

    let max_bar = if breakpoint == LayoutBreakpoint::Compact {
        COMPACT_MAX_SIDEBAR_WIDTH
    } else {
        MAX_SIDEBAR_WIDTH
    };
    let want_left = prefs.left_open && !standalone_mode;
    let want_right = prefs.right_open;
    let mut lw = if want_left {
        prefs.left_width.clamp(MIN_SIDEBAR_WIDTH, max_bar)
    } else {
        0
    };
    let mut rw = if want_right {
        prefs.right_width.clamp(MIN_SIDEBAR_WIDTH, max_bar)
    } else {
        0
    };

    // Guarantee center editor always retains at least MIN_CENTER_EDITOR_WIDTH.
    let budget = (eff_w - MIN_CENTER_EDITOR_WIDTH).max(0);
    if lw + rw > budget {
        if lw > 0 && rw > 0 {
            let half = (budget / 2).max(MIN_SIDEBAR_WIDTH);
            lw = lw.min(half);
            rw = rw.min((budget - lw).max(MIN_SIDEBAR_WIDTH));
        } else if lw > 0 {
            lw = lw.min(budget.max(MIN_SIDEBAR_WIDTH));
        } else if rw > 0 {
            rw = rw.min(budget.max(MIN_SIDEBAR_WIDTH));
        }
    }

    let center_w = (eff_w - lw - rw).max(MIN_CENTER_EDITOR_WIDTH);
    ResolvedWorkspaceGeometry {
        breakpoint,
        effective_viewport_w: eff_w,
        effective_viewport_h: eff_h,
        show_left_inline: want_left,
        show_right_inline: want_right,
        left_width: lw,
        right_width: rw,
        center_width: center_w,
        active_drawer: NarrowDrawerSide::None,
        drawer_width: 0,
        chrome_hidden_for_focus: false,
        danger_banners_visible: true,
    }
}

/// Escape key dismissal priority for narrow drawer & focus mode:
/// 1) Dismiss open narrow drawer first and return focus to active editor.
/// 2) Otherwise exit Focus Mode and return focus to active editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeLayoutAction {
    None,
    CloseDrawerAndReturnFocus,
    ExitFocusModeAndReturnFocus,
}

pub fn handle_layout_escape(
    modal_open: bool,
    doc_find_open: bool,
    active_drawer: NarrowDrawerSide,
    focus_mode: bool,
) -> EscapeLayoutAction {
    if modal_open || doc_find_open {
        return EscapeLayoutAction::None;
    }
    if active_drawer != NarrowDrawerSide::None {
        return EscapeLayoutAction::CloseDrawerAndReturnFocus;
    }
    if focus_mode {
        return EscapeLayoutAction::ExitFocusModeAndReturnFocus;
    }
    EscapeLayoutAction::None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan056_breakpoints_wide_compact_narrow_and_zoom() {
        let prefs = WorkspaceLayoutPrefs {
            left_open: true,
            left_tab: LeftWorkspaceTab::Files,
            left_width: 280,
            right_open: true,
            right_tab: RightDocTab::Outline,
            right_width: 300,
            focus_mode: false,
            ..WorkspaceLayoutPrefs::default()
        };

        // 1440x900 @ 100%: full 3-column
        let wide = resolve_workspace_geometry(1440, 900, 1.0, false, &prefs, NarrowDrawerSide::None);
        assert_eq!(wide.breakpoint, LayoutBreakpoint::Wide);
        assert!(wide.show_left_inline && wide.show_right_inline);
        assert_eq!(wide.left_width, 280);
        assert_eq!(wide.right_width, 300);
        assert_eq!(wide.center_width, 860);

        // 1100x750 @ 100%: compact 3-column with center >= 320
        let compact = resolve_workspace_geometry(1100, 750, 1.0, false, &prefs, NarrowDrawerSide::None);
        assert_eq!(compact.breakpoint, LayoutBreakpoint::Compact);
        assert!(compact.show_left_inline && compact.show_right_inline);
        assert!(compact.center_width >= MIN_CENTER_EDITOR_WIDTH);

        // 640x480 @ 100%: narrow window uses temporary drawer, never docks inline
        let narrow_closed = resolve_workspace_geometry(640, 480, 1.0, false, &prefs, NarrowDrawerSide::None);
        assert_eq!(narrow_closed.breakpoint, LayoutBreakpoint::Narrow);
        assert!(!narrow_closed.show_left_inline && !narrow_closed.show_right_inline);
        assert_eq!(narrow_closed.center_width, 640);
        assert_eq!(narrow_closed.active_drawer, NarrowDrawerSide::None);

        let narrow_open = resolve_workspace_geometry(640, 480, 1.0, false, &prefs, NarrowDrawerSide::Left);
        assert_eq!(narrow_open.active_drawer, NarrowDrawerSide::Left);
        assert!(narrow_open.drawer_width >= 200 && narrow_open.drawer_width <= 320);
        assert_eq!(narrow_open.center_width, 640);

        // 1100x750 @ 150% zoom -> effective logical width ~733 -> Narrow drawer mode
        let zoomed = resolve_workspace_geometry(1100, 750, 1.5, false, &prefs, NarrowDrawerSide::Right);
        assert_eq!(zoomed.breakpoint, LayoutBreakpoint::Narrow);
        assert_eq!(zoomed.active_drawer, NarrowDrawerSide::Right);
        assert!(zoomed.center_width >= MIN_CENTER_EDITOR_WIDTH);

        // Standalone startup suppresses left workspace navigation
        let standalone = resolve_workspace_geometry(1440, 900, 1.0, true, &prefs, NarrowDrawerSide::None);
        assert!(!standalone.show_left_inline);
        assert_eq!(standalone.left_width, 0);
        assert!(standalone.show_right_inline);
    }

    #[test]
    fn plan056_corrupt_and_oversized_prefs_fallback() {
        // Truncated/corrupt JSON falls back cleanly without panicking
        let corrupt = parse_and_sanitize_layout_prefs("{broken json!!!");
        assert!(corrupt.corrupt_recovered);
        assert_eq!(corrupt.prefs, WorkspaceLayoutPrefs::default());
        assert!(!corrupt.diagnostic.is_empty());

        // Oversized & negative widths fall back to usable defaults
        let absurd = parse_and_sanitize_layout_prefs(
            r#"{"version":1,"left_open":true,"left_tab":"bad","left_width":99999,"right_open":true,"right_tab":"history","right_width":-500,"focus_mode":false}"#,
        );
        assert!(!absurd.corrupt_recovered);
        assert!(absurd.clamped);
        assert_eq!(absurd.prefs.left_width, DEFAULT_LEFT_WIDTH);
        assert_eq!(absurd.prefs.right_width, DEFAULT_RIGHT_WIDTH);
        assert_eq!(absurd.prefs.left_tab, LeftWorkspaceTab::Files);
        assert_eq!(absurd.prefs.right_tab, RightDocTab::History);
    }

    #[test]
    fn plan056_narrow_drawer_and_focus_mode_escape_priority() {
        // Modal dialogs own Escape first
        assert_eq!(
            handle_layout_escape(true, false, NarrowDrawerSide::Left, true),
            EscapeLayoutAction::None
        );
        // Narrow drawer dismisses and returns focus
        assert_eq!(
            handle_layout_escape(false, false, NarrowDrawerSide::Left, false),
            EscapeLayoutAction::CloseDrawerAndReturnFocus
        );
        // Focus mode exits and returns focus, always keeping danger banners visible
        assert_eq!(
            handle_layout_escape(false, false, NarrowDrawerSide::None, true),
            EscapeLayoutAction::ExitFocusModeAndReturnFocus
        );
        let focus_prefs = WorkspaceLayoutPrefs {
            focus_mode: true,
            ..WorkspaceLayoutPrefs::default()
        };
        let geom = resolve_workspace_geometry(1440, 900, 1.0, false, &focus_prefs, NarrowDrawerSide::Left);
        assert!(geom.chrome_hidden_for_focus);
        assert!(geom.danger_banners_visible);
        assert!(!geom.show_left_inline && !geom.show_right_inline);
        assert_eq!(geom.active_drawer, NarrowDrawerSide::None);
    }

    #[test]
    fn plan058_typography_prefs_defaults_and_valid_roundtrip() {
        let def = WorkspaceLayoutPrefs::default();
        assert!(def.readable_width);
        assert_eq!(def.font_size, 16);
        assert_eq!(def.line_height_x100, 175);
        assert_eq!(def.font_family, TypographyFontFamily::Sans);

        let parsed = parse_and_sanitize_layout_prefs(
            r#"{"version":1,"left_open":true,"left_tab":"files","left_width":240,"right_open":false,"right_tab":"outline","right_width":260,"focus_mode":false,"readable_width":false,"font_size":18,"line_height":1.9,"font_family":"serif"}"#,
        );
        assert!(!parsed.corrupt_recovered);
        assert!(!parsed.clamped);
        assert_eq!(parsed.prefs.readable_width, false);
        assert_eq!(parsed.prefs.font_size, 18);
        assert_eq!(parsed.prefs.line_height_x100, 190);
        assert_eq!(parsed.prefs.font_family, TypographyFontFamily::Serif);
    }

    #[test]
    fn plan058_typography_prefs_corrupt_and_out_of_range_fallback() {
        let out_of_range = parse_and_sanitize_layout_prefs(
            r#"{"version":1,"left_open":true,"left_width":240,"readable_width":"invalid","font_size":999,"line_height":-3,"font_family":"comic-sans"}"#,
        );
        assert!(!out_of_range.corrupt_recovered);
        assert!(out_of_range.clamped);
        assert!(out_of_range.prefs.readable_width);
        assert_eq!(out_of_range.prefs.font_size, 16);
        assert_eq!(out_of_range.prefs.line_height_x100, 175);
        assert_eq!(out_of_range.prefs.font_family, TypographyFontFamily::Sans);
        assert!(!out_of_range.diagnostic.is_empty());

        let corrupt = parse_and_sanitize_layout_prefs("{not-json");
        assert!(corrupt.corrupt_recovered);
        assert_eq!(corrupt.prefs, WorkspaceLayoutPrefs::default());
    }

    #[test]
    fn plan058_readable_width_and_ribbon_geometry() {
        assert!(resolve_ribbon_visible(LayoutBreakpoint::Wide, false));
        assert!(resolve_ribbon_visible(LayoutBreakpoint::Compact, false));
        assert!(!resolve_ribbon_visible(LayoutBreakpoint::Narrow, false));
        assert!(!resolve_ribbon_visible(LayoutBreakpoint::Wide, true));

        assert_eq!(resolve_readable_content_width(1160, true), 720);
        assert_eq!(resolve_readable_content_width(1160, false), 1160);
        assert_eq!(resolve_readable_content_width(600, true), 600);
    }
}
