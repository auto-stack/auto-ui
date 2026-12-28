//! Resolution-independent 2D game UI layout, container sizing, theme styling,
//! spatial focus routing, and hit-testing (`W2D-19`, modeled on Godot 4 `Control`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::render2d::primitives2d::Polygon2d;

fn default_true() -> bool {
    true
}

fn default_white4() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

/// Anchor presets defining normalized parent ratios `[left, top, right, bottom]` (`0..=1`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnchorPreset {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
    TopWide,
    BottomWide,
    LeftWide,
    RightWide,
    FullRect,
    Custom {
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
    },
}

impl Default for AnchorPreset {
    fn default() -> Self {
        Self::TopLeft
    }
}

impl AnchorPreset {
    pub fn anchors(self) -> [f32; 4] {
        match self {
            Self::TopLeft => [0.0, 0.0, 0.0, 0.0],
            Self::TopRight => [1.0, 0.0, 1.0, 0.0],
            Self::BottomLeft => [0.0, 1.0, 0.0, 1.0],
            Self::BottomRight => [1.0, 1.0, 1.0, 1.0],
            Self::Center => [0.5, 0.5, 0.5, 0.5],
            Self::TopWide => [0.0, 0.0, 1.0, 0.0],
            Self::BottomWide => [0.0, 1.0, 1.0, 1.0],
            Self::LeftWide => [0.0, 0.0, 0.0, 1.0],
            Self::RightWide => [1.0, 0.0, 1.0, 1.0],
            Self::FullRect => [0.0, 0.0, 1.0, 1.0],
            Self::Custom {
                left,
                top,
                right,
                bottom,
            } => [left, top, right, bottom],
        }
    }
}

/// Axis sizing behavior inside `VBoxContainer`, `HBoxContainer`, and `GridContainer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeFlags2d {
    ShrinkBegin,
    Fill,
    Expand,
    ExpandFill,
    ShrinkCenter,
    ShrinkEnd,
}

impl Default for SizeFlags2d {
    fn default() -> Self {
        Self::Fill
    }
}

impl SizeFlags2d {
    pub fn is_expand(self) -> bool {
        matches!(self, Self::Expand | Self::ExpandFill)
    }

    pub fn is_fill(self) -> bool {
        matches!(self, Self::Fill | Self::ExpandFill)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FocusMode2d {
    None,
    Click,
    All,
}

impl Default for FocusMode2d {
    fn default() -> Self {
        Self::None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign2d {
    Left,
    Center,
    Right,
}

impl Default for TextAlign2d {
    fn default() -> Self {
        Self::Left
    }
}

/// Visual style box for panels, buttons, and progress tracks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StyleBox2d {
    pub bg_color: [f32; 4],
    pub border_color: [f32; 4],
    pub border_width: f32,
    #[serde(default)]
    pub padding: [f32; 4],
    #[serde(default)]
    pub nine_patch_sprite: Option<String>,
    #[serde(default)]
    pub nine_patch_atlas: Option<String>,
    #[serde(default)]
    pub nine_patch_rect: Option<[u32; 4]>,
    #[serde(default)]
    pub nine_patch_margins: [f32; 4],
}

impl StyleBox2d {
    pub fn flat(
        bg_color: [f32; 4],
        border_color: [f32; 4],
        border_width: f32,
        padding: [f32; 4],
    ) -> Self {
        Self {
            bg_color,
            border_color,
            border_width,
            padding,
            nine_patch_sprite: None,
            nine_patch_atlas: None,
            nine_patch_rect: None,
            nine_patch_margins: [0.0; 4],
        }
    }
}

/// Cohesive UI color & border theme applied across a [`UiTree2d`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiTheme2d {
    pub panel: StyleBox2d,
    pub button_normal: StyleBox2d,
    pub button_focused: StyleBox2d,
    pub button_disabled: StyleBox2d,
    pub progress_bg: StyleBox2d,
    pub progress_fill: [f32; 4],
    pub text_color: [f32; 4],
    pub accent_color: [f32; 4],
}

impl Default for UiTheme2d {
    fn default() -> Self {
        Self::cozy_wood()
    }
}

impl UiTheme2d {
    pub fn cozy_wood() -> Self {
        Self {
            panel: StyleBox2d::flat(
                [0.13, 0.09, 0.07, 0.94],
                [0.92, 0.74, 0.34, 0.98],
                3.0,
                [12.0, 10.0, 12.0, 10.0],
            ),
            button_normal: StyleBox2d::flat(
                [0.19, 0.14, 0.11, 0.95],
                [0.48, 0.39, 0.28, 0.85],
                1.5,
                [12.0, 10.0, 12.0, 8.0],
            ),
            button_focused: StyleBox2d::flat(
                [0.34, 0.25, 0.14, 0.98],
                [0.94, 0.78, 0.36, 0.98],
                2.5,
                [12.0, 10.0, 12.0, 8.0],
            ),
            button_disabled: StyleBox2d::flat(
                [0.14, 0.13, 0.12, 0.72],
                [0.32, 0.30, 0.28, 0.60],
                1.0,
                [12.0, 10.0, 12.0, 8.0],
            ),
            progress_bg: StyleBox2d::flat(
                [0.09, 0.10, 0.13, 0.95],
                [0.50, 0.42, 0.30, 0.85],
                1.5,
                [2.0, 2.0, 2.0, 2.0],
            ),
            progress_fill: [0.36, 0.88, 0.48, 0.98],
            text_color: [0.96, 0.95, 0.92, 1.0],
            accent_color: [1.0, 0.84, 0.40, 1.0],
        }
    }

    pub fn dark_slate() -> Self {
        Self {
            panel: StyleBox2d::flat(
                [0.10, 0.12, 0.16, 0.94],
                [0.32, 0.62, 0.92, 0.96],
                2.5,
                [12.0, 10.0, 12.0, 10.0],
            ),
            button_normal: StyleBox2d::flat(
                [0.15, 0.18, 0.24, 0.95],
                [0.35, 0.42, 0.56, 0.85],
                1.5,
                [12.0, 10.0, 12.0, 8.0],
            ),
            button_focused: StyleBox2d::flat(
                [0.22, 0.34, 0.50, 0.98],
                [0.46, 0.80, 1.0, 0.98],
                2.5,
                [12.0, 10.0, 12.0, 8.0],
            ),
            button_disabled: StyleBox2d::flat(
                [0.12, 0.13, 0.16, 0.70],
                [0.26, 0.28, 0.34, 0.60],
                1.0,
                [12.0, 10.0, 12.0, 8.0],
            ),
            progress_bg: StyleBox2d::flat(
                [0.07, 0.09, 0.12, 0.95],
                [0.32, 0.44, 0.60, 0.85],
                1.5,
                [2.0, 2.0, 2.0, 2.0],
            ),
            progress_fill: [0.32, 0.78, 0.96, 0.98],
            text_color: [0.94, 0.96, 0.99, 1.0],
            accent_color: [0.46, 0.84, 1.0, 1.0],
        }
    }

    /// Chinese bamboo-scroll & xuan-paper carved-wood theme (`国风竹简/宣纸木雕风`).
    pub fn bamboo_scroll() -> Self {
        Self {
            panel: StyleBox2d::flat(
                [0.95, 0.91, 0.80, 0.97],
                [0.36, 0.23, 0.13, 0.98],
                3.0,
                [12.0, 10.0, 12.0, 10.0],
            ),
            button_normal: StyleBox2d::flat(
                [0.37, 0.24, 0.15, 0.96],
                [0.72, 0.56, 0.31, 0.95],
                1.5,
                [12.0, 10.0, 12.0, 8.0],
            ),
            button_focused: StyleBox2d::flat(
                [0.56, 0.21, 0.13, 0.98],
                [0.89, 0.72, 0.34, 0.98],
                2.5,
                [12.0, 10.0, 12.0, 8.0],
            ),
            button_disabled: StyleBox2d::flat(
                [0.62, 0.57, 0.48, 0.78],
                [0.44, 0.38, 0.30, 0.65],
                1.0,
                [12.0, 10.0, 12.0, 8.0],
            ),
            progress_bg: StyleBox2d::flat(
                [0.16, 0.11, 0.08, 0.95],
                [0.62, 0.48, 0.27, 0.95],
                2.0,
                [2.0, 2.0, 2.0, 2.0],
            ),
            progress_fill: [0.24, 0.62, 0.38, 0.98],
            text_color: [0.16, 0.12, 0.08, 1.0],
            accent_color: [0.68, 0.22, 0.15, 1.0],
        }
    }
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_hundred_f32() -> f32 {
    100.0
}

fn default_scroll_step() -> f32 {
    28.0
}

fn default_max_len() -> usize {
    48
}

/// TextureRect fitting in logical UI coordinates, inside a two-pixel inset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureFit2d {
    #[default]
    Square,
    Contain,
    Stretch,
}

impl TextureFit2d {
    fn is_square(&self) -> bool {
        *self == Self::Square
    }

    fn destination(self, rect: UiRect2d, src: [u32; 4]) -> Option<[f32; 4]> {
        let (iw, ih) = (rect.w - 4.0, rect.h - 4.0);
        let (w, h) = match self {
            Self::Square => {
                let side = iw.min(ih).max(4.0);
                (side, side)
            }
            _ if iw <= 0.0 || ih <= 0.0 => return None,
            Self::Contain => {
                let (sw, sh) = (src[2] as f32, src[3] as f32);
                let scale = (iw / sw).min(ih / sh);
                (sw * scale, sh * scale)
            }
            Self::Stretch => (iw, ih),
        };
        Some([rect.x + (rect.w - w) * 0.5, rect.y + (rect.h - h) * 0.5, w, h])
    }
}

/// Specific UI widget or layout container variant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlKind2d {
    Panel {
        #[serde(default)]
        style: Option<StyleBox2d>,
    },
    MarginContainer {
        #[serde(default)]
        left: f32,
        #[serde(default)]
        top: f32,
        #[serde(default)]
        right: f32,
        #[serde(default)]
        bottom: f32,
    },
    #[serde(rename = "vbox_container")]
    VBoxContainer {
        #[serde(default)]
        spacing: f32,
    },
    #[serde(rename = "hbox_container")]
    HBoxContainer {
        #[serde(default)]
        spacing: f32,
    },
    #[serde(rename = "grid_container")]
    GridContainer {
        cols: usize,
        #[serde(default)]
        h_spacing: f32,
        #[serde(default)]
        v_spacing: f32,
    },
    Label {
        text: String,
        #[serde(default)]
        align: TextAlign2d,
        #[serde(default)]
        line_height: Option<f32>,
    },
    Button {
        label: String,
        action_id: String,
        #[serde(default)]
        disabled: bool,
    },
    ProgressBar {
        value: f32,
        max_value: f32,
        #[serde(default)]
        fill_color: Option<[f32; 4]>,
        #[serde(default)]
        vertical: bool,
        #[serde(default)]
        bg_style: Option<StyleBox2d>,
    },
    TextureRect {
        #[serde(default, skip_serializing_if = "TextureFit2d::is_square")]
        fit: TextureFit2d,
        atlas: String,
        rect: [u32; 4],
        #[serde(default = "default_white4")]
        tint: [f32; 4],
    },
    ItemSlot {
        #[serde(default)]
        atlas: String,
        #[serde(default)]
        rect: [u32; 4],
        #[serde(default)]
        count: u32,
        #[serde(default)]
        quality_color: Option<[f32; 4]>,
        #[serde(default)]
        selected: bool,
        #[serde(default)]
        action_id: String,
        #[serde(default)]
        hotkey_hint: Option<String>,
    },
    ScrollContainer {
        #[serde(default)]
        scroll_y: f32,
        #[serde(default = "default_scroll_step")]
        step_px: f32,
    },
    Slider {
        #[serde(default)]
        value: f32,
        #[serde(default)]
        min: f32,
        #[serde(default = "default_hundred_f32")]
        max: f32,
        #[serde(default = "default_one_f32")]
        step: f32,
        #[serde(default)]
        action_id: String,
    },
    CheckBox {
        label: String,
        #[serde(default)]
        checked: bool,
        #[serde(default)]
        action_id: String,
    },
    LineEdit {
        #[serde(default)]
        text: String,
        #[serde(default)]
        placeholder: String,
        #[serde(default = "default_max_len")]
        max_len: usize,
        #[serde(default)]
        action_id: String,
    },
    TabContainer {
        #[serde(default)]
        active_tab: usize,
        #[serde(default)]
        tab_titles: Vec<String>,
        #[serde(default)]
        action_id: String,
    },
    Spacer,
}

/// Hierarchical UI control node supporting anchors, offsets, size flags, and focus routing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ControlNode2d {
    pub id: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub anchor: AnchorPreset,
    #[serde(default)]
    pub offset: [f32; 4],
    #[serde(default)]
    pub min_size: [f32; 2],
    #[serde(default)]
    pub h_flags: SizeFlags2d,
    #[serde(default)]
    pub v_flags: SizeFlags2d,
    #[serde(default)]
    pub focus_mode: FocusMode2d,
    #[serde(default = "default_one_f32")]
    pub font_scale: f32,
    #[serde(default)]
    pub tooltip: Option<String>,
    pub kind: ControlKind2d,
    #[serde(default)]
    pub children: Vec<ControlNode2d>,
}

impl ControlNode2d {
    pub fn new(id: impl Into<String>, kind: ControlKind2d) -> Self {
        let default_focus = match &kind {
            ControlKind2d::Button { disabled: false, .. }
            | ControlKind2d::Slider { .. }
            | ControlKind2d::CheckBox { .. }
            | ControlKind2d::LineEdit { .. }
            | ControlKind2d::TabContainer { .. } => FocusMode2d::All,
            ControlKind2d::ItemSlot { action_id, .. } if !action_id.is_empty() => FocusMode2d::All,
            _ => FocusMode2d::None,
        };
        Self {
            id: id.into(),
            visible: true,
            anchor: AnchorPreset::TopLeft,
            offset: [0.0; 4],
            min_size: [0.0; 2],
            h_flags: SizeFlags2d::Fill,
            v_flags: SizeFlags2d::Fill,
            focus_mode: default_focus,
            font_scale: 1.0,
            tooltip: None,
            kind,
            children: Vec::new(),
        }
    }

    pub fn with_font_scale(mut self, scale: f32) -> Self {
        self.font_scale = scale.clamp(0.4, 3.0);
        self
    }

    pub fn with_tooltip(mut self, tip: impl Into<String>) -> Self {
        self.tooltip = Some(tip.into());
        self
    }

    pub fn with_anchor(mut self, anchor: AnchorPreset) -> Self {
        self.anchor = anchor;
        self
    }

    pub fn with_offset(mut self, offset: [f32; 4]) -> Self {
        self.offset = offset;
        self
    }

    pub fn with_min_size(mut self, w: f32, h: f32) -> Self {
        self.min_size = [w, h];
        self
    }

    pub fn with_flags(mut self, h: SizeFlags2d, v: SizeFlags2d) -> Self {
        self.h_flags = h;
        self.v_flags = v;
        self
    }

    pub fn with_children(mut self, children: Vec<ControlNode2d>) -> Self {
        self.children = children;
        self
    }

    pub fn combined_min_size(&self) -> [f32; 2] {
        if !self.visible {
            return [0.0, 0.0];
        }
        let child_min = match &self.kind {
            ControlKind2d::Panel { style } => {
                let pad = style
                    .as_ref()
                    .map(|s| [s.padding[0] + s.padding[2], s.padding[1] + s.padding[3]])
                    .unwrap_or([0.0, 0.0]);
                let mut mw = 0.0f32;
                let mut mh = 0.0f32;
                for c in &self.children {
                    if c.visible {
                        let [cw, ch] = c.combined_min_size();
                        mw = mw.max(cw);
                        mh = mh.max(ch);
                    }
                }
                [mw + pad[0], mh + pad[1]]
            }
            ControlKind2d::MarginContainer {
                left,
                top,
                right,
                bottom,
            } => {
                let mut mw = 0.0f32;
                let mut mh = 0.0f32;
                for c in &self.children {
                    if c.visible {
                        let [cw, ch] = c.combined_min_size();
                        mw = mw.max(cw);
                        mh = mh.max(ch);
                    }
                }
                [mw + left + right, mh + top + bottom]
            }
            ControlKind2d::VBoxContainer { spacing } => {
                let mut mw = 0.0f32;
                let mut sum_h = 0.0f32;
                let mut vis = 0usize;
                for c in &self.children {
                    if c.visible {
                        let [cw, ch] = c.combined_min_size();
                        mw = mw.max(cw);
                        sum_h += ch;
                        vis += 1;
                    }
                }
                if vis > 1 {
                    sum_h += spacing * (vis - 1) as f32;
                }
                [mw, sum_h]
            }
            ControlKind2d::HBoxContainer { spacing } => {
                let mut sum_w = 0.0f32;
                let mut mh = 0.0f32;
                let mut vis = 0usize;
                for c in &self.children {
                    if c.visible {
                        let [cw, ch] = c.combined_min_size();
                        sum_w += cw;
                        mh = mh.max(ch);
                        vis += 1;
                    }
                }
                if vis > 1 {
                    sum_w += spacing * (vis - 1) as f32;
                }
                [sum_w, mh]
            }
            ControlKind2d::GridContainer {
                cols,
                h_spacing,
                v_spacing,
            } => {
                let cols = (*cols).max(1);
                let mut col_w = vec![0.0f32; cols];
                let mut row_h = Vec::new();
                let mut idx = 0usize;
                for c in &self.children {
                    if !c.visible {
                        continue;
                    }
                    let [cw, ch] = c.combined_min_size();
                    let col = idx % cols;
                    let row = idx / cols;
                    if row >= row_h.len() {
                        row_h.resize(row + 1, 0.0f32);
                    }
                    col_w[col] = col_w[col].max(cw);
                    row_h[row] = row_h[row].max(ch);
                    idx += 1;
                }
                let tw: f32 = col_w.iter().sum::<f32>()
                    + if cols > 1 {
                        h_spacing * (cols - 1) as f32
                    } else {
                        0.0
                    };
                let th: f32 = row_h.iter().sum::<f32>()
                    + if row_h.len() > 1 {
                        v_spacing * (row_h.len() - 1) as f32
                    } else {
                        0.0
                    };
                [tw, th]
            }
            ControlKind2d::Label { line_height, .. } => {
                [80.0, line_height.unwrap_or(26.0) * self.font_scale.max(0.5)]
            }
            ControlKind2d::Button { .. } => [
                if self.min_size[0] > 0.0 {
                    self.min_size[0]
                } else {
                    120.0
                },
                if self.min_size[1] > 0.0 {
                    self.min_size[1]
                } else {
                    42.0
                },
            ],
            ControlKind2d::ProgressBar { .. } => [
                if self.min_size[0] > 0.0 {
                    self.min_size[0]
                } else {
                    120.0
                },
                if self.min_size[1] > 0.0 {
                    self.min_size[1]
                } else {
                    20.0
                },
            ],
            ControlKind2d::TextureRect { .. } => [
                if self.min_size[0] > 0.0 {
                    self.min_size[0]
                } else {
                    36.0
                },
                if self.min_size[1] > 0.0 {
                    self.min_size[1]
                } else {
                    36.0
                },
            ],
            ControlKind2d::ItemSlot { .. } => [44.0, 44.0],
            ControlKind2d::ScrollContainer { .. } => [160.0, 120.0],
            ControlKind2d::Slider { .. } => [140.0, 28.0],
            ControlKind2d::CheckBox { .. } => [120.0, 28.0],
            ControlKind2d::LineEdit { .. } => [160.0, 32.0],
            ControlKind2d::TabContainer { active_tab, .. } => {
                let mut mw = 180.0f32;
                let mut mh = 60.0f32;
                if !self.children.is_empty() {
                    let idx = (*active_tab).min(self.children.len() - 1);
                    if let Some(c) = self.children.get(idx) {
                        if c.visible {
                            let [cw, ch] = c.combined_min_size();
                            mw = mw.max(cw);
                            mh = mh.max(ch);
                        }
                    }
                }
                [mw, mh + 34.0]
            }
            ControlKind2d::Spacer => [8.0, 8.0],
        };
        [
            self.min_size[0].max(child_min[0]),
            self.min_size[1].max(child_min[1]),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiRect2d {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl UiRect2d {
    pub fn center(self) -> [f32; 2] {
        [self.x + self.w * 0.5, self.y + self.h * 0.5]
    }

    pub fn contains(self, px: [f32; 2]) -> bool {
        px[0] >= self.x && px[0] <= self.x + self.w && px[1] >= self.y && px[1] <= self.y + self.h
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiTextDraw {
    pub node_id: String,
    pub bbcode: String,
    pub pos: [f32; 2],
    pub max_w: f32,
    pub line_h: f32,
    pub align: TextAlign2d,
    pub font_scale: f32,
    pub clip_rect: Option<[f32; 4]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiSpriteDraw {
    pub node_id: String,
    pub atlas: String,
    pub rect: [u32; 4],
    pub dst_px: [f32; 4],
    pub color: [f32; 4],
    pub clip_rect: Option<[f32; 4]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiLayoutResult {
    pub viewport: [f32; 2],
    pub rects: BTreeMap<String, UiRect2d>,
    pub focusables: Vec<(String, String, UiRect2d)>,
    pub draw_order: Vec<String>,
    pub clip_rects: BTreeMap<String, [f32; 4]>,
    pub scroll_extents: BTreeMap<String, f32>,
    pub tab_rects: Vec<(String, usize, String, UiRect2d)>,
}

/// Optional illustrated controls. A visible modal replaces its siblings in both
/// the render list and the hit / keyboard focus lists.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSkin2d {
    pub modals: Vec<String>,
    pub buttons: BTreeMap<String, StyleBox2d>,
    pub slot: Option<StyleBox2d>,
    pub selected_slot: Option<StyleBox2d>,
    pub scrim: [f32; 4],
    pub tooltip: Option<StyleBox2d>,
}

/// Complete declarative 2D UI tree with theme, layout solver, focus router, and draw emitter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiTree2d {
    /// Reject bad visible TextureRect bindings before drawing, including dynamic changes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strict_textures: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<UiSkin2d>,
    #[serde(default)]
    pub theme: UiTheme2d,
    pub root: ControlNode2d,
    #[serde(default)]
    pub focused_id: Option<String>,
    #[serde(default)]
    pub last_action: Option<String>,
    #[serde(skip)]
    pub dragging_slot: Option<String>,
    #[serde(skip)]
    pub drag_cursor: Option<[f32; 2]>,
    #[serde(skip)]
    pub hover_tooltip: Option<(String, [f32; 2])>,
}

impl UiTree2d {
    pub fn new(root: ControlNode2d, theme: UiTheme2d) -> Self {
        Self {
            strict_textures: false,
            skin: None,
            theme,
            root,
            focused_id: None,
            last_action: None,
            dragging_slot: None,
            drag_cursor: None,
            hover_tooltip: None,
        }
    }

    pub fn active_modal(&self) -> Option<&ControlNode2d> {
        let skin = self.skin.as_ref()?;
        self.root.children.iter().rev()
            .find(|n| self.root.visible && n.visible && skin.modals.contains(&n.id))
    }

    pub fn compute_layout(&self, viewport: [f32; 2]) -> UiLayoutResult {
        let vw = viewport[0].max(1.0);
        let vh = viewport[1].max(1.0);
        let mut res = UiLayoutResult {
            viewport: [vw, vh],
            rects: BTreeMap::new(),
            focusables: Vec::new(),
            draw_order: Vec::new(),
            clip_rects: BTreeMap::new(),
            scroll_extents: BTreeMap::new(),
            tab_rects: Vec::new(),
        };
        if self.root.visible {
            let root_rect = resolve_anchored_rect(
                &self.root,
                UiRect2d {
                    x: 0.0,
                    y: 0.0,
                    w: vw,
                    h: vh,
                },
            );
            if let Some(modal) = self.active_modal() {
                layout_recursive(modal, resolve_anchored_rect(modal, root_rect), None, &mut res);
            } else {
                layout_recursive(&self.root, root_rect, None, &mut res);
            }
        }
        res
    }

    /// Check the original source region before any scroll clipping or GPU submission.
    pub fn validate_textures(
        &self,
        layout: &UiLayoutResult,
        atlas_sizes: &BTreeMap<String, [u32; 2]>,
    ) -> Result<(), String> {
        if !self.strict_textures {
            return Ok(());
        }
        for id in &layout.draw_order {
            let Some(ControlKind2d::TextureRect { atlas, rect, .. }) =
                self.find(id).map(|node| &node.kind)
            else {
                continue;
            };
            let Some(bounds) = layout.rects.get(id) else { continue };
            if let Some(&[x, y, w, h]) = layout.clip_rects.get(id) {
                if w <= 0.0 || h <= 0.0 || bounds.x + bounds.w <= x || bounds.x >= x + w
                    || bounds.y + bounds.h <= y || bounds.y >= y + h
                {
                    continue;
                }
            }
            let Some(&[w, h]) = atlas_sizes.get(atlas) else {
                return Err(format!("texture_rect {id:?}: missing atlas {atlas:?}, rect {rect:?}"));
            };
            crate::renderer::frame_uv(*rect, w, h, false).map_err(|reason| {
                format!("texture_rect {id:?}: atlas {atlas:?} ({w}x{h}), rect {rect:?}: {reason}")
            })?;
        }
        Ok(())
    }

    pub fn ensure_focus(&mut self, layout: &UiLayoutResult) {
        let valid = self.focused_id.as_ref().is_some_and(|fid| {
            layout.focusables.iter().any(|(id, _, _)| id == fid)
        });
        if !valid {
            self.focused_id = layout.focusables.first().map(|(id, _, _)| id.clone());
        }
    }

    /// Moves focus spatially in direction `dir = [dx, dy]` (`-1 | 0 | 1`) or wraps when reaching edges.
    pub fn move_focus(&mut self, layout: &UiLayoutResult, dir: [i32; 2]) -> Option<String> {
        self.ensure_focus(layout);
        if layout.focusables.is_empty() {
            return None;
        }
        if dir == [0, 0] {
            return self.focused_id.clone();
        }
        let cur_id = self.focused_id.clone()?;
        let cur_idx = layout
            .focusables
            .iter()
            .position(|(id, _, _)| *id == cur_id)
            .unwrap_or(0);
        let cur_c = layout.focusables[cur_idx].2.center();

        let dx_n = dir[0] as f32;
        let dy_n = dir[1] as f32;
        let mut best_forward: Option<(f32, usize)> = None;
        let mut best_wrap: Option<(f32, usize)> = None;

        for (i, (_, _, rect)) in layout.focusables.iter().enumerate() {
            if i == cur_idx {
                continue;
            }
            let c = rect.center();
            let vx = c[0] - cur_c[0];
            let vy = c[1] - cur_c[1];
            let proj = vx * dx_n + vy * dy_n;
            let perp = (vx * (-dy_n) + vy * dx_n).abs();
            if proj > 1.0 {
                let score = proj + perp * 2.5;
                if best_forward.is_none_or(|b| score < b.0) {
                    best_forward = Some((score, i));
                }
            } else {
                // Farthest back in opposite direction for clean wrap-around
                let wrap_score = proj - perp * 0.5;
                if best_wrap.is_none_or(|b| wrap_score < b.0) {
                    best_wrap = Some((wrap_score, i));
                }
            }
        }

        let target = best_forward
            .or(best_wrap)
            .map(|(_, i)| i)
            .unwrap_or(cur_idx);
        let next_id = layout.focusables[target].0.clone();
        self.focused_id = Some(next_id.clone());
        Some(next_id)
    }

    pub fn hit_test(layout: &UiLayoutResult, px: [f32; 2]) -> Option<(String, String)> {
        layout
            .focusables
            .iter()
            .rev()
            .find(|(_, _, r)| r.contains(px))
            .map(|(id, act, _)| (id.clone(), act.clone()))
    }

    pub fn click_at(&mut self, layout: &UiLayoutResult, px: [f32; 2]) -> Option<String> {
        for (tid, idx, act, tr) in layout.tab_rects.iter().rev() {
            if tr.contains(px) {
                self.set_tab(tid, *idx);
                self.focused_id = Some(tid.clone());
                let out_act = if act.is_empty() {
                    format!("tab_{tid}_{idx}")
                } else {
                    format!("{act}:{idx}")
                };
                self.last_action = Some(out_act.clone());
                return Some(out_act);
            }
        }
        let (id, act) = Self::hit_test(layout, px)?;
        let hit_rect = layout.rects.get(&id).copied();
        self.focused_id = Some(id.clone());
        if let Some(node) = find_node_mut(&mut self.root, &id) {
            match &mut node.kind {
                ControlKind2d::Slider {
                    value,
                    min,
                    max,
                    step,
                    ..
                } => {
                    if let Some(r) = hit_rect {
                        let t = ((px[0] - r.x) / r.w.max(1.0)).clamp(0.0, 1.0);
                        let mut v = *min + t * (*max - *min);
                        if *step > 1e-4 {
                            v = *min + ((v - *min) / *step).round() * *step;
                        }
                        *value = v.clamp(*min, *max);
                    }
                }
                ControlKind2d::CheckBox { checked, .. } => {
                    *checked = !*checked;
                }
                _ => {}
            }
        }
        self.last_action = Some(act.clone());
        Some(act)
    }

    pub fn confirm_focused(&mut self, layout: &UiLayoutResult) -> Option<String> {
        self.ensure_focus(layout);
        let fid = self.focused_id.clone()?;
        let act = layout
            .focusables
            .iter()
            .find(|(id, _, _)| *id == fid)
            .map(|(_, act, _)| act.clone())?;
        if let Some(node) = find_node_mut(&mut self.root, &fid) {
            if let ControlKind2d::CheckBox { checked, .. } = &mut node.kind {
                *checked = !*checked;
            }
        }
        self.last_action = Some(act.clone());
        Some(act)
    }

    pub fn find(&self, id: &str) -> Option<&ControlNode2d> {
        find_node(&self.root, id)
    }

    pub fn set_text(&mut self, id: &str, text: impl Into<String>) -> bool {
        let Some(node) = find_node_mut(&mut self.root, id) else {
            return false;
        };
        let t = text.into();
        match &mut node.kind {
            ControlKind2d::Label { text: l, .. } => {
                *l = t;
                true
            }
            ControlKind2d::Button { label, .. } => {
                *label = t;
                true
            }
            _ => false,
        }
    }

    pub fn set_visible(&mut self, id: &str, visible: bool) -> bool {
        let Some(node) = find_node_mut(&mut self.root, id) else {
            return false;
        };
        if node.visible != visible && self.skin.as_ref().is_some_and(|s| s.modals.iter().any(|m| m == id)) {
            self.hover_tooltip = None;
            self.dragging_slot = None;
            self.drag_cursor = None;
            self.focused_id = None;
        }
        node.visible = visible;
        true
    }

    pub fn set_tooltip(&mut self, id: &str, tooltip: Option<String>) -> bool {
        let Some(node) = find_node_mut(&mut self.root, id) else {
            return false;
        };
        node.tooltip = tooltip;
        true
    }

    pub fn has_focused_line_edit(&self) -> bool {
        let Some(fid) = self.focused_id.as_deref() else {
            return false;
        };
        self.find(fid)
            .is_some_and(|n| matches!(n.kind, ControlKind2d::LineEdit { .. }))
    }

    pub fn set_progress(&mut self, id: &str, value: f32) -> bool {
        let Some(node) = find_node_mut(&mut self.root, id) else {
            return false;
        };
        if let ControlKind2d::ProgressBar {
            value: v,
            max_value,
            ..
        } = &mut node.kind
        {
            *v = value.clamp(0.0, (*max_value).max(0.0));
            true
        } else {
            false
        }
    }

    pub fn set_progress_with_max(&mut self, id: &str, value: f32, max_value: f32) -> bool {
        let Some(node) = find_node_mut(&mut self.root, id) else {
            return false;
        };
        if let ControlKind2d::ProgressBar {
            value: v,
            max_value: mv,
            ..
        } = &mut node.kind
        {
            let m = max_value.max(1.0);
            *mv = m;
            *v = value.clamp(0.0, m);
            true
        } else {
            false
        }
    }

    pub fn set_button_state(
        &mut self,
        id: &str,
        label: Option<&str>,
        disabled: Option<bool>,
    ) -> bool {
        let Some(node) = find_node_mut(&mut self.root, id) else {
            return false;
        };
        if let ControlKind2d::Button {
            label: lbl,
            disabled: dis,
            ..
        } = &mut node.kind
        {
            if let Some(new_lbl) = label {
                *lbl = new_lbl.to_string();
            }
            if let Some(new_dis) = disabled {
                *dis = new_dis;
            }
            true
        } else {
            false
        }
    }

    pub fn set_texture(&mut self, id: &str, atlas: impl Into<String>, rect: [u32; 4]) -> bool {
        let Some(node) = find_node_mut(&mut self.root, id) else {
            return false;
        };
        if let ControlKind2d::TextureRect {
            atlas: a, rect: r, ..
        } = &mut node.kind
        {
            *a = atlas.into();
            *r = rect;
            true
        } else {
            false
        }
    }

    pub fn set_item_slot(
        &mut self,
        id: &str,
        atlas: impl Into<String>,
        rect: [u32; 4],
        count: u32,
        quality_color: Option<[f32; 4]>,
        selected: bool,
    ) -> bool {
        let Some(node) = find_node_mut(&mut self.root, id) else {
            return false;
        };
        if let ControlKind2d::ItemSlot {
            atlas: a,
            rect: r,
            count: c,
            quality_color: q,
            selected: sel,
            ..
        } = &mut node.kind
        {
            *a = atlas.into();
            *r = rect;
            *c = count;
            *q = quality_color;
            *sel = selected;
            true
        } else {
            false
        }
    }

    pub fn set_slider(&mut self, id: &str, value: f32) -> bool {
        let Some(node) = find_node_mut(&mut self.root, id) else {
            return false;
        };
        if let ControlKind2d::Slider {
            value: v, min, max, ..
        } = &mut node.kind
        {
            *v = value.clamp(*min, (*max).max(*min));
            true
        } else {
            false
        }
    }

    pub fn set_checkbox(&mut self, id: &str, checked: bool) -> bool {
        let Some(node) = find_node_mut(&mut self.root, id) else {
            return false;
        };
        if let ControlKind2d::CheckBox { checked: c, .. } = &mut node.kind {
            *c = checked;
            true
        } else {
            false
        }
    }

    pub fn toggle_checkbox(&mut self, id: &str) -> Option<bool> {
        let node = find_node_mut(&mut self.root, id)?;
        if let ControlKind2d::CheckBox { checked: c, .. } = &mut node.kind {
            *c = !*c;
            Some(*c)
        } else {
            None
        }
    }

    pub fn set_line_edit(&mut self, id: &str, text: impl Into<String>) -> bool {
        let Some(node) = find_node_mut(&mut self.root, id) else {
            return false;
        };
        if let ControlKind2d::LineEdit {
            text: t, max_len, ..
        } = &mut node.kind
        {
            let mut next = text.into();
            if next.chars().count() > *max_len {
                next = next.chars().take(*max_len).collect();
            }
            *t = next;
            true
        } else {
            false
        }
    }

    pub fn set_tab(&mut self, id: &str, tab_idx: usize) -> bool {
        let Some(node) = find_node_mut(&mut self.root, id) else {
            return false;
        };
        let child_cnt = node.children.len();
        if let ControlKind2d::TabContainer { active_tab, .. } = &mut node.kind {
            *active_tab = if child_cnt == 0 {
                0
            } else {
                tab_idx.min(child_cnt - 1)
            };
            true
        } else {
            false
        }
    }

    /// Scrolls the deepest ScrollContainer under `px` (or first visible ScrollContainer if any).
    pub fn scroll_wheel(&mut self, layout: &UiLayoutResult, px: [f32; 2], delta_y: f32) -> bool {
        let target_id = layout
            .draw_order
            .iter()
            .rev()
            .find(|id| {
                layout.scroll_extents.contains_key(*id)
                    && layout.rects.get(*id).is_some_and(|r| r.contains(px))
            })
            .cloned();
        let Some(id) = target_id else {
            return false;
        };
        let max_scroll = layout.scroll_extents.get(&id).copied().unwrap_or(0.0);
        let Some(node) = find_node_mut(&mut self.root, &id) else {
            return false;
        };
        if let ControlKind2d::ScrollContainer { scroll_y, step_px } = &mut node.kind {
            *scroll_y = (*scroll_y - delta_y * *step_px).clamp(0.0, max_scroll);
            true
        } else {
            false
        }
    }

    /// Inserts a character into the currently focused `LineEdit`.
    pub fn input_char(&mut self, ch: char) -> Option<(String, String)> {
        if ch.is_control() {
            return None;
        }
        let fid = self.focused_id.clone()?;
        let node = find_node_mut(&mut self.root, &fid)?;
        if let ControlKind2d::LineEdit {
            text,
            max_len,
            action_id,
            ..
        } = &mut node.kind
        {
            if text.chars().count() < *max_len {
                text.push(ch);
            }
            Some((action_id.clone(), text.clone()))
        } else {
            None
        }
    }

    /// Deletes the last character from the currently focused `LineEdit`.
    pub fn input_backspace(&mut self) -> Option<(String, String)> {
        let fid = self.focused_id.clone()?;
        let node = find_node_mut(&mut self.root, &fid)?;
        if let ControlKind2d::LineEdit {
            text, action_id, ..
        } = &mut node.kind
        {
            text.pop();
            Some((action_id.clone(), text.clone()))
        } else {
            None
        }
    }

    /// Updates `hover_tooltip` from the topmost visible node containing `px` with `tooltip.is_some()`.
    pub fn update_hover(&mut self, layout: &UiLayoutResult, px: [f32; 2]) {
        self.hover_tooltip = None;
        for id in layout.draw_order.iter().rev() {
            let Some(r) = layout.rects.get(id) else {
                continue;
            };
            if !r.contains(px) {
                continue;
            }
            if let Some(node) = find_node(&self.root, id) {
                if let Some(tip) = &node.tooltip {
                    if !tip.is_empty() {
                        self.hover_tooltip = Some((tip.clone(), px));
                        return;
                    }
                }
            }
        }
    }

    pub fn pointer_down(&mut self, layout: &UiLayoutResult, px: [f32; 2]) -> Option<String> {
        let (id, _) = Self::hit_test(layout, px)?;
        if let Some(node) = find_node(&self.root, &id) {
            if let ControlKind2d::ItemSlot { atlas, count, .. } = &node.kind {
                if !atlas.is_empty() && *count > 0 {
                    self.dragging_slot = Some(id.clone());
                    self.drag_cursor = Some(px);
                    return Some(id);
                }
            }
        }
        None
    }

    pub fn pointer_move(&mut self, layout: &UiLayoutResult, px: [f32; 2]) {
        if self.dragging_slot.is_some() {
            self.drag_cursor = Some(px);
        }
        self.update_hover(layout, px);
    }

    /// Completes an `ItemSlot` drag-and-drop; returns `(src_slot_id, dst_slot_id)` if dropped onto a different slot.
    pub fn pointer_up(&mut self, layout: &UiLayoutResult, px: [f32; 2]) -> Option<(String, String)> {
        let src_id = self.dragging_slot.take()?;
        self.drag_cursor = None;
        let (dst_id, _) = Self::hit_test(layout, px)?;
        if dst_id == src_id {
            return None;
        }
        let is_dst_slot = find_node(&self.root, &dst_id)
            .is_some_and(|n| matches!(n.kind, ControlKind2d::ItemSlot { .. }));
        if !is_dst_slot {
            return None;
        }
        let src_snap = match find_node(&self.root, &src_id).map(|n| &n.kind) {
            Some(ControlKind2d::ItemSlot {
                atlas,
                rect,
                count,
                quality_color,
                ..
            }) => (atlas.clone(), *rect, *count, *quality_color),
            _ => return None,
        };
        let dst_snap = match find_node(&self.root, &dst_id).map(|n| &n.kind) {
            Some(ControlKind2d::ItemSlot {
                atlas,
                rect,
                count,
                quality_color,
                ..
            }) => (atlas.clone(), *rect, *count, *quality_color),
            _ => return None,
        };
        if let Some(ControlKind2d::ItemSlot {
            atlas,
            rect,
            count,
            quality_color,
            ..
        }) = find_node_mut(&mut self.root, &src_id).map(|n| &mut n.kind)
        {
            *atlas = dst_snap.0;
            *rect = dst_snap.1;
            *count = dst_snap.2;
            *quality_color = dst_snap.3;
        }
        if let Some(ControlKind2d::ItemSlot {
            atlas,
            rect,
            count,
            quality_color,
            ..
        }) = find_node_mut(&mut self.root, &dst_id).map(|n| &mut n.kind)
        {
            *atlas = src_snap.0;
            *rect = src_snap.1;
            *count = src_snap.2;
            *quality_color = src_snap.3;
        }
        Some((src_id, dst_id))
    }

    pub fn build_draw_list(&self, layout: &UiLayoutResult) -> (Vec<Polygon2d>, Vec<UiTextDraw>) {
        let (polys, _sprites, texts) = self.build_draw_list_with_sprites(layout);
        (polys, texts)
    }

    pub fn build_draw_list_with_sprites(
        &self,
        layout: &UiLayoutResult,
    ) -> (Vec<Polygon2d>, Vec<UiSpriteDraw>, Vec<UiTextDraw>) {
        let mut polys = Vec::new();
        let mut sprites = Vec::new();
        let mut texts = Vec::new();
        if let Some(skin) = self.skin.as_ref().filter(|_| self.active_modal().is_some()) {
            let [w,h] = layout.viewport;
            polys.push(rect_poly(UiRect2d {x:0.,y:0.,w,h},skin.scrim,[0.;4],0.));
        }
        for id in &layout.draw_order {
            let Some(node) = find_node(&self.root, id) else {
                continue;
            };
            let Some(&rect) = layout.rects.get(id) else {
                continue;
            };
            let clip = layout.clip_rects.get(id).copied();
            if let Some(c) = clip {
                if rect.x + rect.w <= c[0]
                    || rect.x >= c[0] + c[2]
                    || rect.y + rect.h <= c[1]
                    || rect.y >= c[1] + c[3]
                {
                    continue;
                }
            }
            let fscale = node.font_scale.clamp(0.4, 3.0);
            let base = polys.len();
            match &node.kind {
                ControlKind2d::Panel { style } => {
                    let st = style.as_ref().unwrap_or(&self.theme.panel);
                    emit_style_box(&mut polys, &mut sprites, &node.id, rect, st, clip);
                }
                ControlKind2d::Button {
                    label, disabled, ..
                } => {
                    let focused =
                        !*disabled && self.focused_id.as_deref() == Some(node.id.as_str());
                    let custom = self.skin.as_ref().and_then(|s| s.buttons.get(id));
                    let st = if *disabled {
                        &self.theme.button_disabled
                    } else if let Some(art) = custom {
                        art
                    } else if focused {
                        &self.theme.button_focused
                    } else {
                        &self.theme.button_normal
                    };
                    emit_style_box(&mut polys, &mut sprites, &node.id, rect, st, clip);
                    let centered = self.skin.is_some();
                    if focused && custom.is_some() {
                        polys.push(rect_poly(UiRect2d {y:rect.y + rect.h, h:2., ..rect},
                            self.theme.accent_color, [0.;4], 0.));
                    }
                    let prefix = if focused && !centered { "[color=#FFD166]>[/color] " } else { "" };
                    let lh = 24.0 * fscale;
                    let text_y = rect.y + (rect.h - lh).max(0.0) * 0.5;
                    texts.push(UiTextDraw {
                        node_id: node.id.clone(),
                        bbcode: format!("{prefix}{label}"),
                        pos: [rect.x + if centered { st.padding[0] } else { st.padding[0].max(10.0) }, text_y],
                        max_w: (rect.w - st.padding[0] - st.padding[2]).max(40.0),
                        line_h: lh,
                        align: if centered { TextAlign2d::Center } else { TextAlign2d::Left },
                        font_scale: fscale,
                        clip_rect: clip,
                    });
                }
                ControlKind2d::Label {
                    text,
                    align,
                    line_height,
                } => {
                    let lh = line_height.unwrap_or(26.0) * fscale;
                    texts.push(UiTextDraw {
                        node_id: node.id.clone(),
                        bbcode: text.clone(),
                        pos: [rect.x + 4.0, rect.y + 2.0],
                        max_w: (rect.w - 8.0).max(40.0),
                        line_h: lh,
                        align: *align,
                        font_scale: fscale,
                        clip_rect: clip,
                    });
                }
                ControlKind2d::ProgressBar {
                    value,
                    max_value,
                    fill_color,
                    vertical,
                    bg_style,
                } => {
                    let bg = bg_style.as_ref().unwrap_or(&self.theme.progress_bg);
                    emit_style_box(&mut polys, &mut sprites, &node.id, rect, bg, clip);
                    let ratio = (*value / (*max_value).max(1e-4)).clamp(0.0, 1.0);
                    let pad = if bg.nine_patch_sprite.is_some()
                        || bg.nine_patch_atlas.is_some()
                    {
                        5.0
                    } else {
                        2.0
                    };
                    let fc = fill_color.unwrap_or(self.theme.progress_fill);
                    if *vertical {
                        let fill_h = (rect.h - pad * 2.0).max(0.0) * ratio;
                        let fill_w = (rect.w - pad * 2.0).max(0.0);
                        if fill_h > 0.5 && fill_w > 0.5 {
                            push_clipped_poly(
                                &mut polys,
                                rect_poly(
                                    UiRect2d {
                                        x: rect.x + pad,
                                        y: rect.y + rect.h - pad - fill_h,
                                        w: fill_w,
                                        h: fill_h,
                                    },
                                    fc,
                                    fc,
                                    0.0,
                                ),
                                clip,
                            );
                        }
                    } else {
                        let fill_w = (rect.w - pad * 2.0).max(0.0) * ratio;
                        if fill_w > 0.5 && rect.h > pad * 2.0 {
                            push_clipped_poly(
                                &mut polys,
                                rect_poly(
                                    UiRect2d {
                                        x: rect.x + pad,
                                        y: rect.y + pad,
                                        w: fill_w,
                                        h: rect.h - pad * 2.0,
                                    },
                                    fc,
                                    fc,
                                    0.0,
                                ),
                                clip,
                            );
                        }
                    }
                }
                ControlKind2d::TextureRect {
                    atlas,
                    rect: sr,
                    tint,
                    fit,
                } => {
                    if !atlas.is_empty() && sr[2] > 0 && sr[3] > 0 {
                        let Some(dst_px) = fit.destination(rect, *sr) else { continue };
                        sprites.push(UiSpriteDraw {
                            node_id: node.id.clone(),
                            atlas: atlas.clone(),
                            rect: *sr,
                            dst_px,
                            color: *tint,
                            clip_rect: clip,
                        });
                    }
                }
                ControlKind2d::ItemSlot {
                    atlas,
                    rect: sr,
                    count,
                    quality_color,
                    selected,
                    hotkey_hint,
                    ..
                } => {
                    let focused = self.focused_id.as_deref() == Some(node.id.as_str());
                    let mut st = if *selected || focused {
                        self.theme.button_focused.clone()
                    } else {
                        self.theme.button_normal.clone()
                    };
                    if *selected {
                        st.border_color = [0.98, 0.84, 0.24, 1.0];
                        st.border_width = 3.0;
                    }
                    if let Some(slot) = self.skin.as_ref().and_then(|s|
                        if *selected || focused {s.selected_slot.as_ref()} else {s.slot.as_ref()}
                    ) { st = slot.clone(); }
                    emit_style_box(&mut polys, &mut sprites, &node.id, rect, &st, clip);
                    if !atlas.is_empty() && sr[2] > 0 && sr[3] > 0 {
                        let pad = 6.0;
                        let icon_s = (rect.w - pad * 2.0).min(rect.h - pad * 2.0).max(8.0);
                        sprites.push(UiSpriteDraw {
                            node_id: node.id.clone(),
                            atlas: atlas.clone(),
                            rect: *sr,
                            dst_px: [
                                rect.x + (rect.w - icon_s) * 0.5,
                                rect.y + (rect.h - icon_s) * 0.5,
                                icon_s,
                                icon_s,
                            ],
                            color: [1.0; 4],
                            clip_rect: clip,
                        });
                    }
                    if let Some(qc) = quality_color {
                        push_clipped_poly(
                            &mut polys,
                            rect_poly(
                                UiRect2d {
                                    x: rect.x + 4.0,
                                    y: rect.y + rect.h - 10.0,
                                    w: 7.0,
                                    h: 7.0,
                                },
                                *qc,
                                [0.1, 0.08, 0.06, 0.9],
                                1.0,
                            ),
                            clip,
                        );
                    }
                    if let Some(hk) = hotkey_hint {
                        texts.push(UiTextDraw {
                            node_id: node.id.clone(),
                            bbcode: format!("[color=#FFE8A3]{hk}[/color]"),
                            pos: [rect.x + 4.0, rect.y + 1.0],
                            max_w: (rect.w - 6.0).max(16.0),
                            line_h: 16.0 * fscale,
                            align: TextAlign2d::Left,
                            font_scale: fscale,
                            clip_rect: clip,
                        });
                    }
                    if *count > 1 {
                        texts.push(UiTextDraw {
                            node_id: node.id.clone(),
                            bbcode: format!("[color=#FFFFFF]{count}[/color]"),
                            pos: [rect.x + rect.w - if self.skin.is_some(){38.}else{22.}, rect.y + rect.h - 20.0],
                            max_w: if self.skin.is_some(){32.}else{24.},
                            line_h: 18.0 * fscale,
                            align: if self.skin.is_some(){TextAlign2d::Right}else{TextAlign2d::Left},
                            font_scale: fscale,
                            clip_rect: clip,
                        });
                    }
                }
                ControlKind2d::ScrollContainer { scroll_y, .. } => {
                    let max_scroll = layout.scroll_extents.get(id).copied().unwrap_or(0.0);
                    if max_scroll > 0.5 && rect.w > 12.0 && rect.h > 20.0 {
                        let track_x = rect.x + rect.w - 6.0;
                        push_clipped_poly(
                            &mut polys,
                            rect_poly(
                                UiRect2d {
                                    x: track_x,
                                    y: rect.y + 2.0,
                                    w: 4.0,
                                    h: rect.h - 4.0,
                                },
                                [0.06, 0.06, 0.08, 0.65],
                                [0.25, 0.25, 0.30, 0.5],
                                0.5,
                            ),
                            clip,
                        );
                        let ratio = (rect.h / (rect.h + max_scroll)).clamp(0.18, 0.95);
                        let thumb_h = (rect.h - 4.0) * ratio;
                        let t = (*scroll_y / max_scroll).clamp(0.0, 1.0);
                        let thumb_y = rect.y + 2.0 + ((rect.h - 4.0) - thumb_h) * t;
                        push_clipped_poly(
                            &mut polys,
                            rect_poly(
                                UiRect2d {
                                    x: track_x,
                                    y: thumb_y,
                                    w: 4.0,
                                    h: thumb_h,
                                },
                                self.theme.accent_color,
                                self.theme.accent_color,
                                0.0,
                            ),
                            clip,
                        );
                    }
                }
                ControlKind2d::Slider {
                    value, min, max, ..
                } => {
                    let focused = self.focused_id.as_deref() == Some(node.id.as_str());
                    let span = (*max - *min).max(1e-4);
                    let ratio = ((*value - *min) / span).clamp(0.0, 1.0);
                    let track = UiRect2d {
                        x: rect.x + 6.0,
                        y: rect.y + rect.h * 0.5 - 4.0,
                        w: (rect.w - 12.0).max(20.0),
                        h: 8.0,
                    };
                    push_clipped_poly(&mut polys, style_rect_poly(track, &self.theme.progress_bg), clip);
                    let fill_w = track.w * ratio;
                    if fill_w > 1.0 {
                        push_clipped_poly(
                            &mut polys,
                            rect_poly(
                                UiRect2d {
                                    x: track.x,
                                    y: track.y,
                                    w: fill_w,
                                    h: track.h,
                                },
                                self.theme.accent_color,
                                self.theme.accent_color,
                                0.0,
                            ),
                            clip,
                        );
                    }
                    let knob_x = (track.x + fill_w - 6.0).clamp(track.x - 2.0, track.x + track.w - 10.0);
                    push_clipped_poly(
                        &mut polys,
                        rect_poly(
                            UiRect2d {
                                x: knob_x,
                                y: rect.y + 4.0,
                                w: 12.0,
                                h: (rect.h - 8.0).max(12.0),
                            },
                            if focused {
                                [1.0, 0.92, 0.55, 1.0]
                            } else {
                                [0.92, 0.90, 0.86, 1.0]
                            },
                            [0.12, 0.10, 0.08, 0.95],
                            1.5,
                        ),
                        clip,
                    );
                    texts.push(UiTextDraw {
                        node_id: node.id.clone(),
                        bbcode: format!("[color=#FFE8A3]{value:.0}[/color]"),
                        pos: [rect.x + rect.w - 42.0, rect.y + 2.0],
                        max_w: 40.0,
                        line_h: 18.0 * fscale,
                        align: TextAlign2d::Right,
                        font_scale: fscale * 0.85,
                        clip_rect: clip,
                    });
                }
                ControlKind2d::CheckBox { label, checked, .. } => {
                    let focused = self.focused_id.as_deref() == Some(node.id.as_str());
                    let box_s = (rect.h - 8.0).clamp(14.0, 22.0);
                    let box_r = UiRect2d {
                        x: rect.x + 4.0,
                        y: rect.y + (rect.h - box_s) * 0.5,
                        w: box_s,
                        h: box_s,
                    };
                    let st = if focused {
                        &self.theme.button_focused
                    } else {
                        &self.theme.button_normal
                    };
                    push_clipped_poly(&mut polys, style_rect_poly(box_r, st), clip);
                    if *checked {
                        push_clipped_poly(
                            &mut polys,
                            rect_poly(
                                UiRect2d {
                                    x: box_r.x + 3.0,
                                    y: box_r.y + 3.0,
                                    w: (box_r.w - 6.0).max(4.0),
                                    h: (box_r.h - 6.0).max(4.0),
                                },
                                self.theme.accent_color,
                                self.theme.accent_color,
                                0.0,
                            ),
                            clip,
                        );
                    }
                    texts.push(UiTextDraw {
                        node_id: node.id.clone(),
                        bbcode: label.clone(),
                        pos: [box_r.x + box_r.w + 8.0, rect.y + (rect.h - 22.0 * fscale).max(0.0) * 0.5],
                        max_w: (rect.w - box_r.w - 16.0).max(40.0),
                        line_h: 22.0 * fscale,
                        align: TextAlign2d::Left,
                        font_scale: fscale,
                        clip_rect: clip,
                    });
                }
                ControlKind2d::LineEdit {
                    text, placeholder, ..
                } => {
                    let focused = self.focused_id.as_deref() == Some(node.id.as_str());
                    let st = if focused {
                        &self.theme.button_focused
                    } else {
                        &self.theme.progress_bg
                    };
                    emit_style_box(&mut polys, &mut sprites, &node.id, rect, st, clip);
                    let display = if text.is_empty() && !focused {
                        format!("[color=#8A92A0]{placeholder}[/color]")
                    } else if focused {
                        format!("{text}[color=#FFD166]|[/color]")
                    } else {
                        text.clone()
                    };
                    texts.push(UiTextDraw {
                        node_id: node.id.clone(),
                        bbcode: display,
                        pos: [rect.x + 8.0, rect.y + (rect.h - 22.0 * fscale).max(0.0) * 0.5],
                        max_w: (rect.w - 16.0).max(40.0),
                        line_h: 22.0 * fscale,
                        align: TextAlign2d::Left,
                        font_scale: fscale,
                        clip_rect: clip,
                    });
                }
                ControlKind2d::TabContainer {
                    active_tab,
                    tab_titles,
                    ..
                } => {
                    for (tid, idx, _, tr) in &layout.tab_rects {
                        if tid != id {
                            continue;
                        }
                        let active = *idx == *active_tab;
                        let st = if active {
                            &self.theme.button_focused
                        } else {
                            &self.theme.button_normal
                        };
                        emit_style_box(&mut polys, &mut sprites, &node.id, *tr, st, clip);
                        let title = tab_titles
                            .get(*idx)
                            .cloned()
                            .unwrap_or_else(|| format!("Tab {}", idx + 1));
                        texts.push(UiTextDraw {
                            node_id: node.id.clone(),
                            bbcode: if active {
                                format!("[color=#FFE074]{title}[/color]")
                            } else {
                                title
                            },
                            pos: [tr.x + 6.0, tr.y + (tr.h - 20.0 * fscale).max(0.0) * 0.5],
                            max_w: (tr.w - 12.0).max(24.0),
                            line_h: 20.0 * fscale,
                            align: TextAlign2d::Center,
                            font_scale: fscale,
                            clip_rect: clip,
                        });
                    }
                }
                ControlKind2d::MarginContainer { .. }
                | ControlKind2d::VBoxContainer { .. }
                | ControlKind2d::HBoxContainer { .. }
                | ControlKind2d::GridContainer { .. }
                | ControlKind2d::Spacer => {}
            }
            if self.skin.is_some() {
                // Flat controls (sliders, gauges, clipping tracks) must stay
                // above their parent artwork, even on a sprite-backed panel.
                for poly in polys.drain(base..) {
                    push_ui_rect(&mut sprites, id, poly);
                }
            }
        }
        if let (Some(src_id), Some([cx, cy])) = (&self.dragging_slot, self.drag_cursor) {
            if let Some(node) = find_node(&self.root, src_id) {
                if let ControlKind2d::ItemSlot {
                    atlas, rect: sr, ..
                } = &node.kind
                {
                    if !atlas.is_empty() && sr[2] > 0 && sr[3] > 0 {
                        sprites.push(UiSpriteDraw {
                            node_id: src_id.clone(),
                            atlas: atlas.clone(),
                            rect: *sr,
                            dst_px: [cx - 20.0, cy - 20.0, 40.0, 40.0],
                            color: [1.0, 1.0, 1.0, 0.85],
                            clip_rect: None,
                        });
                    }
                }
            }
        }
        if let Some((tip, [hx, hy])) = &self.hover_tooltip {
            let skinned = self.skin.is_some();
            let tw = if skinned {
                (tip.chars().map(|c| if c.is_ascii(){10.}else{18.}).sum::<f32>() + 48.).clamp(158., 460.)
            } else { (tip.chars().count() as f32 * 11.5 + 32.0).clamp(132.0, 340.0) };
            let th = if skinned {36.}else{30.};
            let tx = (hx + 12.0).clamp(6.0, (layout.viewport[0] - tw - 6.0).max(6.0));
            let ty = (hy - th - 8.0).clamp(6.0, (layout.viewport[1] - th - 6.0).max(6.0));
            if let Some(style) = self.skin.as_ref().and_then(|s|s.tooltip.as_ref()) {
                emit_style_box(&mut polys, &mut sprites, "__tooltip", UiRect2d{x:tx,y:ty,w:tw,h:th}, style,None);
            } else {
            polys.push(rect_poly(
                UiRect2d {
                    x: tx,
                    y: ty,
                    w: tw,
                    h: th,
                },
                [0.06, 0.05, 0.04, 0.96],
                [0.95, 0.80, 0.36, 0.98],
                1.5,
            ));
            }
            texts.push(UiTextDraw {
                node_id: "__tooltip".into(),
                bbcode: format!("[color=#FFEAA8]{tip}[/color]"),
                pos: [tx + 8.0, ty + if skinned {8.}else{5.}],
                max_w: tw - 16.0,
                line_h: 20.0,
                align: if skinned {TextAlign2d::Center}else{TextAlign2d::Left},
                font_scale: if skinned {0.76}else{0.9},
                clip_rect: None,
            });
        }
        (polys, sprites, texts)
    }
}

/// Preserve order across textured and untextured controls using the renderer’s
/// white swatch. UI polygons have already been clipped to axis-aligned boxes.
fn push_ui_rect(out: &mut Vec<UiSpriteDraw>, id: &str, poly: Polygon2d) {
    let [x,y] = poly.points[0];
    let [u,v] = poly.points[2];
    let (w,h) = (u-x,v-y);
    let mut add = |dst: [f32;4], color:[f32;4]| {
        if color[3]>0. && dst[2]>0. && dst[3]>0. {
            out.push(UiSpriteDraw {
                node_id:id.to_owned(), atlas:"__ui_solid".into(), rect:[0,0,4,4],
                dst_px:dst, color, clip_rect:None,
            });
        }
    };
    add([x,y,w,h],poly.fill_color);
    let t=poly.outline_width.min(w*0.5).min(h*0.5);
    if t>0. {
        for r in [[x,y,w,t],[x,v-t,w,t],[x,y+t,t,h-2.*t],[u-t,y+t,t,h-2.*t]] {
            add(r,poly.outline_color);
        }
    }
}

fn push_clipped_poly(polys: &mut Vec<Polygon2d>, mut poly: Polygon2d, clip: Option<[f32; 4]>) {
    if let Some([cx, cy, cw, ch]) = clip {
        if poly.points.len() == 4 {
            let x0 = poly.points[0][0].max(cx);
            let y0 = poly.points[0][1].max(cy);
            let x1 = poly.points[2][0].min(cx + cw);
            let y1 = poly.points[2][1].min(cy + ch);
            if x1 <= x0 + 0.5 || y1 <= y0 + 0.5 {
                return;
            }
            poly.points = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        }
    }
    polys.push(poly);
}

fn emit_style_box(
    polys: &mut Vec<Polygon2d>,
    sprites: &mut Vec<UiSpriteDraw>,
    node_id: &str,
    rect: UiRect2d,
    st: &StyleBox2d,
    clip: Option<[f32; 4]>,
) {
    if let (Some(atlas), Some(sr)) = (&st.nine_patch_atlas, st.nine_patch_rect) {
        if !atlas.is_empty() && sr[2] > 0 && sr[3] > 0 {
            let [ml, mt, mr, mb] = st.nine_patch_margins;
            if ml + mr <= 0.0 && mt + mb <= 0.0 {
                sprites.push(UiSpriteDraw {
                    node_id: node_id.to_string(),
                    atlas: atlas.clone(),
                    rect: sr,
                    dst_px: [rect.x, rect.y, rect.w, rect.h],
                    color: [1.0; 4],
                    clip_rect: clip,
                });
            } else {
                let s_l = (ml as u32).min(sr[2] / 2);
                let s_r = (mr as u32).min(sr[2].saturating_sub(s_l));
                let s_t = (mt as u32).min(sr[3] / 2);
                let s_b = (mb as u32).min(sr[3].saturating_sub(s_t));
                // Oversize source art needs uniform corner scaling when it
                // shrinks. Otherwise a square bevel becomes a long ellipse.
                let fit = if ml + mr > rect.w || mt + mb > rect.h {
                    (rect.w / sr[2] as f32).min(rect.h / sr[3] as f32)
                } else { 1. };
                let d_l = (ml * fit).min(rect.w * 0.45);
                let d_r = (mr * fit).min((rect.w - d_l).max(0.0));
                let d_t = (mt * fit).min(rect.h * 0.45);
                let d_b = (mb * fit).min((rect.h - d_t).max(0.0));
                let s_cw = sr[2].saturating_sub(s_l + s_r);
                let s_ch = sr[3].saturating_sub(s_t + s_b);
                let d_cw = (rect.w - d_l - d_r).max(0.0);
                let d_ch = (rect.h - d_t - d_b).max(0.0);
                let sx = [sr[0], sr[0] + s_l, sr[0] + s_l + s_cw];
                let sw = [s_l, s_cw, s_r];
                let sy = [sr[1], sr[1] + s_t, sr[1] + s_t + s_ch];
                let sh = [s_t, s_ch, s_b];
                let dx = [rect.x, rect.x + d_l, rect.x + d_l + d_cw];
                let dw = [d_l, d_cw, d_r];
                let dy = [rect.y, rect.y + d_t, rect.y + d_t + d_ch];
                let dh = [d_t, d_ch, d_b];
                for r_i in 0..3 {
                    for c_i in 0..3 {
                        if sw[c_i] > 0 && sh[r_i] > 0 && dw[c_i] > 0.5 && dh[r_i] > 0.5 {
                            sprites.push(UiSpriteDraw {
                                node_id: node_id.to_string(),
                                atlas: atlas.clone(),
                                rect: [sx[c_i], sy[r_i], sw[c_i], sh[r_i]],
                                dst_px: [dx[c_i], dy[r_i], dw[c_i], dh[r_i]],
                                color: [1.0; 4],
                                clip_rect: clip,
                            });
                        }
                    }
                }
            }
            return;
        }
    }
    push_clipped_poly(polys, style_rect_poly(rect, st), clip);
}

fn rect_poly(r: UiRect2d, fill: [f32; 4], outline: [f32; 4], ow: f32) -> Polygon2d {
    Polygon2d {
        points: vec![
            [r.x, r.y],
            [r.x + r.w, r.y],
            [r.x + r.w, r.y + r.h],
            [r.x, r.y + r.h],
        ],
        fill_color: fill,
        outline_width: ow,
        outline_color: outline,
    }
}

fn style_rect_poly(r: UiRect2d, st: &StyleBox2d) -> Polygon2d {
    rect_poly(r, st.bg_color, st.border_color, st.border_width)
}

fn resolve_anchored_rect(node: &ControlNode2d, parent: UiRect2d) -> UiRect2d {
    let [al, at, ar, ab] = node.anchor.anchors();
    let [min_w, min_h] = node.combined_min_size();
    let zero_offsets = node.offset.iter().all(|v| v.abs() < 1e-4);

    if zero_offsets && (ar - al).abs() < 1e-4 && (ab - at).abs() < 1e-4 {
        let w = min_w.min(parent.w).max(1.0);
        let h = min_h.min(parent.h).max(1.0);
        let ax = parent.x + parent.w * al;
        let ay = parent.y + parent.h * at;
        let x = (ax - w * al).clamp(parent.x, (parent.x + parent.w - w).max(parent.x));
        let y = (ay - h * at).clamp(parent.y, (parent.y + parent.h - h).max(parent.y));
        return UiRect2d { x, y, w, h };
    }

    let x0 = parent.x + parent.w * al + node.offset[0];
    let y0 = parent.y + parent.h * at + node.offset[1];
    let x1 = parent.x + parent.w * ar + node.offset[2];
    let y1 = parent.y + parent.h * ab + node.offset[3];
    let w = (x1 - x0).max(min_w);
    let h = (y1 - y0).max(min_h);
    UiRect2d {
        x: x0.clamp(parent.x, (parent.x + parent.w - w).max(parent.x)),
        y: y0.clamp(parent.y, (parent.y + parent.h - h).max(parent.y)),
        w: w.min(parent.w),
        h: h.min(parent.h),
    }
}

fn place_in_cell(
    node: &ControlNode2d,
    cell: UiRect2d,
    clip: Option<[f32; 4]>,
    out: &mut UiLayoutResult,
) {
    let [min_w, min_h] = node.combined_min_size();
    let (x, w) = if node.h_flags.is_fill() {
        (cell.x, cell.w.max(min_w))
    } else {
        let cw = min_w.min(cell.w);
        let cx = match node.h_flags {
            SizeFlags2d::ShrinkCenter => cell.x + (cell.w - cw) * 0.5,
            SizeFlags2d::ShrinkEnd => cell.x + (cell.w - cw),
            _ => cell.x,
        };
        (cx, cw)
    };
    let (y, h) = if node.v_flags.is_fill() {
        (cell.y, cell.h.max(min_h))
    } else {
        let ch = min_h.min(cell.h);
        let cy = match node.v_flags {
            SizeFlags2d::ShrinkCenter => cell.y + (cell.h - ch) * 0.5,
            SizeFlags2d::ShrinkEnd => cell.y + (cell.h - ch),
            _ => cell.y,
        };
        (cy, ch)
    };
    layout_recursive(node, UiRect2d { x, y, w, h }, clip, out);
}

fn intersect_clip(a: Option<[f32; 4]>, b: [f32; 4]) -> [f32; 4] {
    match a {
        Some([ax, ay, aw, ah]) => {
            let x0 = ax.max(b[0]);
            let y0 = ay.max(b[1]);
            let x1 = (ax + aw).min(b[0] + b[2]);
            let y1 = (ay + ah).min(b[1] + b[3]);
            [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)]
        }
        None => b,
    }
}

fn clip_hit_rect(rect: UiRect2d, clip: Option<[f32; 4]>) -> Option<UiRect2d> {
    let Some([cx, cy, cw, ch]) = clip else {
        return Some(rect);
    };
    let x0 = rect.x.max(cx);
    let y0 = rect.y.max(cy);
    let x1 = (rect.x + rect.w).min(cx + cw);
    let y1 = (rect.y + rect.h).min(cy + ch);
    if x1 <= x0 + 1.0 || y1 <= y0 + 1.0 {
        None
    } else {
        Some(UiRect2d {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        })
    }
}

fn layout_recursive(
    node: &ControlNode2d,
    rect: UiRect2d,
    clip: Option<[f32; 4]>,
    out: &mut UiLayoutResult,
) {
    if !node.visible {
        return;
    }
    out.rects.insert(node.id.clone(), rect);
    out.draw_order.push(node.id.clone());
    if let Some(c) = clip {
        out.clip_rects.insert(node.id.clone(), c);
    }

    match &node.kind {
        ControlKind2d::Button {
            action_id,
            disabled: false,
            ..
        }
        | ControlKind2d::Slider { action_id, .. }
        | ControlKind2d::CheckBox { action_id, .. }
        | ControlKind2d::LineEdit { action_id, .. } => {
            if node.focus_mode != FocusMode2d::None {
                if let Some(hr) = clip_hit_rect(rect, clip) {
                    out.focusables.push((node.id.clone(), action_id.clone(), hr));
                }
            }
        }
        ControlKind2d::ItemSlot { action_id, .. } if !action_id.is_empty() => {
            if node.focus_mode != FocusMode2d::None {
                if let Some(hr) = clip_hit_rect(rect, clip) {
                    out.focusables.push((node.id.clone(), action_id.clone(), hr));
                }
            }
        }
        _ => {}
    }

    match &node.kind {
        ControlKind2d::Panel { style } => {
            let pad = style
                .as_ref()
                .map(|s| s.padding)
                .unwrap_or([0.0, 0.0, 0.0, 0.0]);
            let inner = UiRect2d {
                x: rect.x + pad[0],
                y: rect.y + pad[1],
                w: (rect.w - pad[0] - pad[2]).max(1.0),
                h: (rect.h - pad[1] - pad[3]).max(1.0),
            };
            for c in &node.children {
                if c.visible {
                    let cr = resolve_anchored_rect(c, inner);
                    layout_recursive(c, cr, clip, out);
                }
            }
        }
        ControlKind2d::MarginContainer {
            left,
            top,
            right,
            bottom,
        } => {
            let inner = UiRect2d {
                x: rect.x + left,
                y: rect.y + top,
                w: (rect.w - left - right).max(1.0),
                h: (rect.h - top - bottom).max(1.0),
            };
            for c in &node.children {
                if c.visible {
                    place_in_cell(c, inner, clip, out);
                }
            }
        }
        ControlKind2d::VBoxContainer { spacing } => {
            let vis: Vec<&ControlNode2d> = node.children.iter().filter(|c| c.visible).collect();
            if vis.is_empty() {
                return;
            }
            let total_spacing = spacing * (vis.len().saturating_sub(1)) as f32;
            let mins: Vec<[f32; 2]> = vis.iter().map(|c| c.combined_min_size()).collect();
            let used_h: f32 = mins.iter().map(|m| m[1]).sum::<f32>() + total_spacing;
            let extra_h = (rect.h - used_h).max(0.0);
            let expand_cnt = vis.iter().filter(|c| c.v_flags.is_expand()).count();
            let per_expand = if expand_cnt > 0 {
                extra_h / expand_cnt as f32
            } else {
                0.0
            };

            let mut cy = rect.y;
            for (c, m) in vis.iter().zip(mins.iter()) {
                let ch = m[1] + if c.v_flags.is_expand() { per_expand } else { 0.0 };
                let cell = UiRect2d {
                    x: rect.x,
                    y: cy,
                    w: rect.w,
                    h: ch,
                };
                place_in_cell(c, cell, clip, out);
                cy += ch + spacing;
            }
        }
        ControlKind2d::HBoxContainer { spacing } => {
            let vis: Vec<&ControlNode2d> = node.children.iter().filter(|c| c.visible).collect();
            if vis.is_empty() {
                return;
            }
            let total_spacing = spacing * (vis.len().saturating_sub(1)) as f32;
            let mins: Vec<[f32; 2]> = vis.iter().map(|c| c.combined_min_size()).collect();
            let used_w: f32 = mins.iter().map(|m| m[0]).sum::<f32>() + total_spacing;
            let extra_w = (rect.w - used_w).max(0.0);
            let expand_cnt = vis.iter().filter(|c| c.h_flags.is_expand()).count();
            let per_expand = if expand_cnt > 0 {
                extra_w / expand_cnt as f32
            } else {
                0.0
            };

            let mut cx = rect.x;
            for (c, m) in vis.iter().zip(mins.iter()) {
                let cw = m[0] + if c.h_flags.is_expand() { per_expand } else { 0.0 };
                let cell = UiRect2d {
                    x: cx,
                    y: rect.y,
                    w: cw,
                    h: rect.h,
                };
                place_in_cell(c, cell, clip, out);
                cx += cw + spacing;
            }
        }
        ControlKind2d::GridContainer {
            cols,
            h_spacing,
            v_spacing,
        } => {
            let vis: Vec<&ControlNode2d> = node.children.iter().filter(|c| c.visible).collect();
            if vis.is_empty() {
                return;
            }
            let cols = (*cols).max(1);
            let cell_w = ((rect.w - h_spacing * (cols.saturating_sub(1)) as f32) / cols as f32)
                .max(1.0);
            let rows = (vis.len() + cols - 1) / cols;
            let mut row_heights = vec![0.0f32; rows];
            for (i, c) in vis.iter().enumerate() {
                let r = i / cols;
                let [_, ch] = c.combined_min_size();
                row_heights[r] = row_heights[r].max(ch);
            }
            let mut row_y = vec![rect.y; rows];
            for r in 1..rows {
                row_y[r] = row_y[r - 1] + row_heights[r - 1] + v_spacing;
            }
            for (i, c) in vis.iter().enumerate() {
                let col = i % cols;
                let row = i / cols;
                let cell = UiRect2d {
                    x: rect.x + col as f32 * (cell_w + h_spacing),
                    y: row_y[row],
                    w: cell_w,
                    h: row_heights[row],
                };
                place_in_cell(c, cell, clip, out);
            }
        }
        ControlKind2d::ScrollContainer { scroll_y, .. } => {
            let inner_clip = intersect_clip(clip, [rect.x, rect.y, rect.w, rect.h]);
            let vis: Vec<&ControlNode2d> = node.children.iter().filter(|c| c.visible).collect();
            let spacing = 6.0;
            let mut total_h = 0.0f32;
            let mins: Vec<[f32; 2]> = vis.iter().map(|c| c.combined_min_size()).collect();
            for (i, m) in mins.iter().enumerate() {
                total_h += m[1];
                if i + 1 < mins.len() {
                    total_h += spacing;
                }
            }
            let max_scroll = (total_h - rect.h).max(0.0);
            out.scroll_extents.insert(node.id.clone(), max_scroll);
            let sy = scroll_y.clamp(0.0, max_scroll);
            let content_w = (rect.w - 10.0).max(20.0);
            let mut cy = rect.y - sy;
            for (c, m) in vis.iter().zip(mins.iter()) {
                let cell = UiRect2d {
                    x: rect.x,
                    y: cy,
                    w: content_w,
                    h: m[1],
                };
                place_in_cell(c, cell, Some(inner_clip), out);
                cy += m[1] + spacing;
            }
        }
        ControlKind2d::TabContainer {
            active_tab,
            tab_titles,
            action_id,
        } => {
            let tab_cnt = tab_titles.len().max(node.children.len()).max(1);
            let tab_h = 30.0f32.min((rect.h * 0.35).max(22.0));
            let gap = 6.0;
            let tab_w = ((rect.w - gap * (tab_cnt.saturating_sub(1)) as f32) / tab_cnt as f32)
                .max(32.0);
            for i in 0..tab_cnt {
                let tr = UiRect2d {
                    x: rect.x + i as f32 * (tab_w + gap),
                    y: rect.y,
                    w: tab_w,
                    h: tab_h,
                };
                if let Some(hr) = clip_hit_rect(tr, clip) {
                    out.tab_rects
                        .push((node.id.clone(), i, action_id.clone(), hr));
                }
            }
            if !node.children.is_empty() {
                let idx = (*active_tab).min(node.children.len() - 1);
                if let Some(child) = node.children.get(idx) {
                    if child.visible {
                        let inner = UiRect2d {
                            x: rect.x,
                            y: rect.y + tab_h + 6.0,
                            w: rect.w,
                            h: (rect.h - tab_h - 6.0).max(1.0),
                        };
                        let cr = resolve_anchored_rect(child, inner);
                        layout_recursive(child, cr, clip, out);
                    }
                }
            }
        }
        ControlKind2d::Label { .. }
        | ControlKind2d::Button { .. }
        | ControlKind2d::ProgressBar { .. }
        | ControlKind2d::TextureRect { .. }
        | ControlKind2d::ItemSlot { .. }
        | ControlKind2d::Slider { .. }
        | ControlKind2d::CheckBox { .. }
        | ControlKind2d::LineEdit { .. }
        | ControlKind2d::Spacer => {}
    }
}

fn find_node<'a>(node: &'a ControlNode2d, id: &str) -> Option<&'a ControlNode2d> {
    if node.id == id {
        return Some(node);
    }
    for c in &node.children {
        if let Some(found) = find_node(c, id) {
            return Some(found);
        }
    }
    None
}

fn find_node_mut<'a>(node: &'a mut ControlNode2d, id: &str) -> Option<&'a mut ControlNode2d> {
    if node.id == id {
        return Some(node);
    }
    for c in &mut node.children {
        if let Some(found) = find_node_mut(c, id) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_modal_tree() -> UiTree2d {
        let root = ControlNode2d::new("root", ControlKind2d::Spacer)
            .with_anchor(AnchorPreset::FullRect)
            .with_children(vec![]);
        let _ = root;
        let vbox = ControlNode2d::new("vbox", ControlKind2d::VBoxContainer { spacing: 10.0 })
            .with_anchor(AnchorPreset::FullRect)
            .with_children(vec![
                ControlNode2d::new(
                    "title",
                    ControlKind2d::Label {
                        text: "WindRest Menu".into(),
                        align: TextAlign2d::Center,
                        line_height: Some(28.0),
                    },
                ),
                ControlNode2d::new(
                    "hp_bar",
                    ControlKind2d::ProgressBar {
                        value: 75.0,
                        max_value: 100.0,
                        fill_color: None,
                        vertical: false,
                        bg_style: None,
                    },
                )
                .with_min_size(240.0, 22.0),
                ControlNode2d::new(
                    "btn_start",
                    ControlKind2d::Button {
                        label: "Start Game".into(),
                        action_id: "start".into(),
                        disabled: false,
                    },
                ),
                ControlNode2d::new(
                    "btn_disabled",
                    ControlKind2d::Button {
                        label: "Locked".into(),
                        action_id: "locked".into(),
                        disabled: true,
                    },
                ),
                ControlNode2d::new(
                    "btn_quit",
                    ControlKind2d::Button {
                        label: "Quit".into(),
                        action_id: "quit".into(),
                        disabled: false,
                    },
                ),
            ]);
        let margin = ControlNode2d::new(
            "margin",
            ControlKind2d::MarginContainer {
                left: 16.0,
                top: 14.0,
                right: 16.0,
                bottom: 14.0,
            },
        )
        .with_anchor(AnchorPreset::FullRect)
        .with_children(vec![vbox]);
        let panel = ControlNode2d::new("modal", ControlKind2d::Panel { style: None })
            .with_anchor(AnchorPreset::Center)
            .with_min_size(420.0, 260.0)
            .with_children(vec![margin]);
        UiTree2d::new(panel, UiTheme2d::cozy_wood())
    }

    #[test]
    fn illustrated_modal_isolates_input_and_keeps_gauges_over_paper() {
        let mut tree = sample_modal_tree();
        let panel = tree.root.clone();
        let shortcut = ControlNode2d::new("open", ControlKind2d::Button {
            label: "Open".into(), action_id: "open".into(), disabled: false,
        });
        tree.root = ControlNode2d::new("hud", ControlKind2d::Panel {style: None})
            .with_anchor(AnchorPreset::FullRect)
            .with_children(vec![shortcut, panel]);
        tree.skin = Some(UiSkin2d {
            modals: vec!["modal".into()],
            scrim: [0.0,0.0,0.0,0.5],
            ..Default::default()
        });
        tree.theme.panel.nine_patch_atlas = Some("book".into());
        tree.theme.panel.nine_patch_rect = Some([0,0,256,128]);
        let layout = tree.compute_layout([1280.,720.]);
        assert!(!layout.rects.contains_key("open"));
        assert!(layout.focusables.iter().all(|(id,_,_)| id != "open"));
        let (polys, sprites, texts) = tree.build_draw_list_with_sprites(&layout);
        assert_eq!(polys.len(), 1);
        assert_eq!(sprites[0].atlas, "book");
        assert!(sprites.iter().any(|s| s.node_id == "hp_bar" && s.atlas == "__ui_solid"));
        assert!(texts.iter().any(|t| t.node_id == "btn_start" && t.align == TextAlign2d::Center));
        tree.hover_tooltip = Some(("Previous".into(), [10.,10.]));
        tree.set_visible("modal",false);
        assert!(tree.hover_tooltip.is_none());
        let restored = tree.compute_layout([1280.,720.]);
        assert_eq!(restored.focusables.len(),1);
        assert_eq!(restored.focusables[0].0, "open");
    }

    #[test]
    fn ui_layout_centers_cleanly_across_multiple_resolutions() {
        let tree = sample_modal_tree();
        for [vw, vh] in [[1280.0, 720.0], [1920.0, 1080.0], [800.0, 480.0]] {
            let layout = tree.compute_layout([vw, vh]);
            let modal = layout.rects["modal"];
            let c = modal.center();
            assert!((c[0] - vw * 0.5).abs() < 1e-3, "not X-centered at {vw}x{vh}");
            assert!((c[1] - vh * 0.5).abs() < 1e-3, "not Y-centered at {vw}x{vh}");
            assert!(modal.x >= 0.0 && modal.y >= 0.0);
            assert!(modal.x + modal.w <= vw && modal.y + modal.h <= vh);
        }
    }

    #[test]
    fn ui_layout_hbox_expand_fill_distributes_remaining_width() {
        let row = ControlNode2d::new("row", ControlKind2d::HBoxContainer { spacing: 10.0 })
            .with_anchor(AnchorPreset::FullRect)
            .with_children(vec![
                ControlNode2d::new(
                    "left_lbl",
                    ControlKind2d::Label {
                        text: "Gold".into(),
                        align: TextAlign2d::Left,
                        line_height: None,
                    },
                )
                .with_min_size(80.0, 30.0)
                .with_flags(SizeFlags2d::ShrinkBegin, SizeFlags2d::Fill),
                ControlNode2d::new(
                    "exp_bar",
                    ControlKind2d::ProgressBar {
                        value: 50.0,
                        max_value: 100.0,
                        fill_color: None,
                        vertical: false,
                        bg_style: None,
                    },
                )
                .with_min_size(100.0, 30.0)
                .with_flags(SizeFlags2d::ExpandFill, SizeFlags2d::Fill),
            ]);
        let tree = UiTree2d::new(row, UiTheme2d::dark_slate());
        let layout = tree.compute_layout([500.0, 100.0]);
        assert!((layout.rects["left_lbl"].w - 80.0).abs() < 1e-3);
        assert!((layout.rects["exp_bar"].w - 410.0).abs() < 1e-3);
    }

    #[test]
    fn ui_layout_grid_container_arranges_cols_and_rows() {
        let children = (0..4)
            .map(|i| {
                ControlNode2d::new(
                    format!("b{i}"),
                    ControlKind2d::Button {
                        label: format!("Item {i}"),
                        action_id: format!("act_{i}"),
                        disabled: false,
                    },
                )
            })
            .collect();
        let grid = ControlNode2d::new(
            "grid",
            ControlKind2d::GridContainer {
                cols: 2,
                h_spacing: 12.0,
                v_spacing: 8.0,
            },
        )
        .with_anchor(AnchorPreset::Center)
        .with_min_size(300.0, 110.0)
        .with_children(children);
        let tree = UiTree2d::new(grid, UiTheme2d::cozy_wood());
        let layout = tree.compute_layout([800.0, 600.0]);
        assert!(layout.rects["b1"].x > layout.rects["b0"].x);
        assert!(layout.rects["b2"].y > layout.rects["b0"].y);
        assert!((layout.rects["b2"].x - layout.rects["b0"].x).abs() < 1e-3);
    }

    #[test]
    fn ui_layout_spatial_focus_skips_disabled_and_wraps() {
        let mut tree = sample_modal_tree();
        let layout = tree.compute_layout([1280.0, 720.0]);
        assert_eq!(layout.focusables.len(), 2);
        tree.ensure_focus(&layout);
        assert_eq!(tree.focused_id.as_deref(), Some("btn_start"));

        tree.move_focus(&layout, [0, 1]);
        assert_eq!(tree.focused_id.as_deref(), Some("btn_quit"));

        tree.move_focus(&layout, [0, 1]);
        assert_eq!(tree.focused_id.as_deref(), Some("btn_start"));

        let act = tree.confirm_focused(&layout);
        assert_eq!(act.as_deref(), Some("start"));
    }

    #[test]
    fn ui_layout_mouse_hit_test_and_click() {
        let mut tree = sample_modal_tree();
        let layout = tree.compute_layout([1280.0, 720.0]);
        let q_center = layout.rects["btn_quit"].center();
        assert_eq!(tree.click_at(&layout, q_center).as_deref(), Some("quit"));
        assert_eq!(tree.focused_id.as_deref(), Some("btn_quit"));

        let dis_center = layout.rects["btn_disabled"].center();
        assert!(UiTree2d::hit_test(&layout, dis_center).is_none());
    }

    #[test]
    fn ui_layout_mutations_and_serde_roundtrip() {
        let mut tree = sample_modal_tree();
        assert!(tree.set_text("title", "Updated Header"));
        assert!(tree.set_progress("hp_bar", 25.0));
        assert!(tree.set_visible("btn_disabled", false));

        let json = serde_json::to_string(&tree).unwrap();
        let parsed: UiTree2d = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, tree);

        let layout = parsed.compute_layout([1280.0, 720.0]);
        assert!(!layout.rects.contains_key("btn_disabled"));
    }

    #[test]
    fn ui_layout_build_draw_list_emits_polygons_and_texts() {
        let mut tree = sample_modal_tree();
        let layout = tree.compute_layout([1280.0, 720.0]);
        tree.ensure_focus(&layout);
        let (polys, texts) = tree.build_draw_list(&layout);
        // Panel + ProgressBar(bg+fill) + 3 Buttons = 6 polygons
        assert_eq!(polys.len(), 6);
        // Title Label + 3 Buttons = 4 text draws
        assert_eq!(texts.len(), 4);
        assert!(texts.iter().any(|t| t.bbcode.contains("Start Game") && t.bbcode.contains(">")));
    }

    fn texture_tree() -> UiTree2d {
        serde_json::from_value(serde_json::json!({
            "root": {"id": "preview", "anchor": "full_rect",
                     "kind": {"type": "texture_rect", "atlas": "map", "rect": [1, 0, 8, 4]}}
        })).unwrap()
    }

    #[test]
    fn texture_fit_preserves_legacy_json_and_rejects_unknown_modes() {
        let tree = texture_tree();
        let layout = tree.compute_layout([160.0, 100.0]);
        let sprite = &tree.build_draw_list_with_sprites(&layout).1[0];
        assert_eq!(sprite.dst_px, [32.0, 2.0, 96.0, 96.0]);
        assert!(tree.validate_textures(&layout, &BTreeMap::new()).is_ok());
        let mut doc = serde_json::to_value(&tree).unwrap();
        assert!(doc.get("strict_textures").is_none());
        assert!(doc["root"]["kind"].get("fit").is_none());
        doc["root"]["kind"]["fit"] = "square".into();
        assert_eq!(tree, serde_json::from_value::<UiTree2d>(doc.clone()).unwrap());
        doc["root"]["kind"]["fit"] = "cover".into();
        assert!(serde_json::from_value::<UiTree2d>(doc).is_err());
    }

    #[test]
    fn texture_fit_recomputes_destination_after_dynamic_rebind() {
        let mut doc = serde_json::to_value(texture_tree()).unwrap();
        doc["root"]["kind"]["fit"] = "contain".into();
        let mut tree: UiTree2d = serde_json::from_value(doc).unwrap();
        let layout = tree.compute_layout([160.0, 100.0]);
        let dst = |ui: &UiTree2d| ui.build_draw_list_with_sprites(&layout).1[0].dst_px;
        assert_eq!(dst(&tree), [2.0, 11.0, 156.0, 78.0]);
        assert!(tree.set_texture("preview", "second", [2, 1, 4, 8]));
        assert_eq!(dst(&tree), [56.0, 2.0, 48.0, 96.0]);
        let mut doc = serde_json::to_value(&tree).unwrap();
        assert_eq!(doc["root"]["kind"]["fit"], "contain");
        doc["root"]["kind"]["fit"] = "stretch".into();
        let tree: UiTree2d = serde_json::from_value(doc).unwrap();
        assert_eq!(dst(&tree), [2.0, 2.0, 156.0, 96.0]);
        let tiny = tree.compute_layout([4.0, 4.0]);
        assert!(tree.build_draw_list_with_sprites(&tiny).1.is_empty());
    }

    #[test]
    fn texture_fit_strict_checks_visible_original_region_before_clipping() {
        let mut tree = texture_tree();
        tree.strict_textures = true;
        let mut layout = tree.compute_layout([160.0, 100.0]);
        let sizes = BTreeMap::from([("map".to_string(), [9, 4])]);
        tree.validate_textures(&layout, &sizes).unwrap();
        assert!(tree.set_texture("preview", "other", [0, 0, 8, 4]));
        let err = tree.validate_textures(&layout, &sizes).unwrap_err();
        assert!(err.contains("preview") && err.contains("other"));
        layout.clip_rects.insert("preview".into(), [0.0, 0.0, 60.0, 100.0]);
        for rect in [[2, 0, 8, 4], [u32::MAX, 0, 2, 1], [0, 0, 0, 0]] {
            tree.set_texture("preview", "map", rect);
            let err = tree.validate_textures(&layout, &sizes).unwrap_err();
            assert!(err.contains("9x4") && err.contains(&format!("{rect:?}")));
        }
        layout.clip_rects.insert("preview".into(), [160.0, 0.0, 5.0, 5.0]);
        tree.validate_textures(&layout, &sizes).unwrap();
        tree.root.visible = false;
        tree.validate_textures(&tree.compute_layout([160.0, 100.0]), &sizes).unwrap();
    }

    #[test]
    fn ui_layout_texture_rect_and_item_slot_emit_sprites_and_clicks() {
        let root = ControlNode2d::new(
            "row",
            ControlKind2d::HBoxContainer { spacing: 8.0 },
        )
        .with_anchor(AnchorPreset::TopLeft)
        .with_min_size(240.0, 64.0)
        .with_children(vec![
            ControlNode2d::new(
                "portrait",
                ControlKind2d::TextureRect {
                    fit: TextureFit2d::Square,
                    atlas: "actors".into(),
                    rect: [0, 128, 104, 120],
                    tint: [1.0; 4],
                },
            )
            .with_min_size(56.0, 56.0),
            ControlNode2d::new(
                "slot_0",
                ControlKind2d::ItemSlot {
                    atlas: "ui".into(),
                    rect: [192, 936, 64, 64],
                    count: 5,
                    quality_color: Some([1.0, 0.85, 0.2, 1.0]),
                    selected: true,
                    action_id: "hotbar_0".into(),
                    hotkey_hint: Some("1".into()),
                },
            )
            .with_min_size(56.0, 56.0),
        ]);
        let mut tree = UiTree2d::new(root, UiTheme2d::cozy_wood());
        assert!(tree.set_texture("portrait", "actors", [112, 0, 104, 120]));
        assert!(tree.set_item_slot(
            "slot_0",
            "ui",
            [448, 936, 64, 64],
            9,
            Some([0.9, 0.75, 0.2, 1.0]),
            true,
        ));
        let layout = tree.compute_layout([400.0, 200.0]);
        let click_pt = layout.rects["slot_0"].center();
        assert_eq!(tree.click_at(&layout, click_pt).as_deref(), Some("hotbar_0"));
        let (polys, sprites, texts) = tree.build_draw_list_with_sprites(&layout);
        assert_eq!(sprites.len(), 2);
        assert!(polys.len() >= 2);
        assert!(texts.iter().any(|t| t.bbcode.contains("9")));
        assert!(texts.iter().any(|t| t.bbcode.contains("1")));
    }

    #[test]
    fn ui_layout_p8_controls_scroll_slider_checkbox_lineedit_tabs_drag_and_tooltip() {
        let scroll_items: Vec<ControlNode2d> = (0..6)
            .map(|i| {
                ControlNode2d::new(
                    format!("row_{i}"),
                    ControlKind2d::Label {
                        text: format!("Entry {i}"),
                        align: TextAlign2d::Left,
                        line_height: Some(28.0),
                    },
                )
                .with_font_scale(0.85)
            })
            .collect();
        let tab0 = ControlNode2d::new(
            "tab_settings",
            ControlKind2d::VBoxContainer { spacing: 8.0 },
        )
        .with_anchor(AnchorPreset::FullRect)
        .with_children(vec![
            ControlNode2d::new(
                "vol_slider",
                ControlKind2d::Slider {
                    value: 40.0,
                    min: 0.0,
                    max: 100.0,
                    step: 5.0,
                    action_id: "bgm_vol".into(),
                },
            )
            .with_tooltip("Adjust master music volume"),
            ControlNode2d::new(
                "mute_chk",
                ControlKind2d::CheckBox {
                    label: "Mute Audio".into(),
                    checked: false,
                    action_id: "toggle_mute".into(),
                },
            ),
            ControlNode2d::new(
                "farm_name",
                ControlKind2d::LineEdit {
                    text: "Wind".into(),
                    placeholder: "Farm Name".into(),
                    max_len: 16,
                    action_id: "set_farm_name".into(),
                },
            ),
            ControlNode2d::new(
                "slots_row",
                ControlKind2d::HBoxContainer { spacing: 8.0 },
            )
            .with_children(vec![
                ControlNode2d::new(
                    "bag_0",
                    ControlKind2d::ItemSlot {
                        atlas: "ui".into(),
                        rect: [0, 0, 64, 64],
                        count: 4,
                        quality_color: None,
                        selected: false,
                        action_id: "bag_0".into(),
                        hotkey_hint: None,
                    },
                )
                .with_tooltip("Parsnip x4"),
                ControlNode2d::new(
                    "bag_1",
                    ControlKind2d::ItemSlot {
                        atlas: String::new(),
                        rect: [0, 0, 0, 0],
                        count: 0,
                        quality_color: None,
                        selected: false,
                        action_id: "bag_1".into(),
                        hotkey_hint: None,
                    },
                ),
            ]),
        ]);
        let tab1 = ControlNode2d::new(
            "almanac_scroll",
            ControlKind2d::ScrollContainer {
                scroll_y: 0.0,
                step_px: 24.0,
            },
        )
        .with_anchor(AnchorPreset::FullRect)
        .with_children(scroll_items);

        let mut panel_style = StyleBox2d::flat(
            [0.12, 0.10, 0.08, 0.95],
            [0.9, 0.75, 0.35, 1.0],
            2.0,
            [12.0, 12.0, 12.0, 12.0],
        );
        panel_style.nine_patch_atlas = Some("ui".into());
        panel_style.nine_patch_rect = Some([0, 0, 96, 96]);
        panel_style.nine_patch_margins = [16.0, 16.0, 16.0, 16.0];

        let root = ControlNode2d::new(
            "root_panel",
            ControlKind2d::Panel {
                style: Some(panel_style),
            },
        )
        .with_anchor(AnchorPreset::Center)
        .with_min_size(420.0, 260.0)
        .with_children(vec![ControlNode2d::new(
            "tabs",
            ControlKind2d::TabContainer {
                active_tab: 0,
                tab_titles: vec!["Settings".into(), "Almanac".into()],
                action_id: "switch_tab".into(),
            },
        )
        .with_anchor(AnchorPreset::FullRect)
        .with_children(vec![tab0, tab1])]);

        let mut tree = UiTree2d::new(root, UiTheme2d::cozy_wood());
        let layout0 = tree.compute_layout([800.0, 600.0]);
        assert_eq!(layout0.tab_rects.len(), 2);

        // Slider click near right side (~75%)
        let sl_r = layout0.rects["vol_slider"];
        assert_eq!(
            tree.click_at(&layout0, [sl_r.x + sl_r.w * 0.75, sl_r.y + sl_r.h * 0.5])
                .as_deref(),
            Some("bgm_vol")
        );
        if let ControlKind2d::Slider { value, .. } = &tree.find("vol_slider").unwrap().kind {
            assert!(*value >= 70.0 && *value <= 80.0);
        } else {
            panic!("expected slider");
        }

        // CheckBox toggle
        let chk_c = layout0.rects["mute_chk"].center();
        assert_eq!(tree.click_at(&layout0, chk_c).as_deref(), Some("toggle_mute"));
        assert!(matches!(
            tree.find("mute_chk").unwrap().kind,
            ControlKind2d::CheckBox { checked: true, .. }
        ));

        // LineEdit input + backspace
        let le_c = layout0.rects["farm_name"].center();
        assert_eq!(tree.click_at(&layout0, le_c).as_deref(), Some("set_farm_name"));
        assert_eq!(tree.input_char('R').unwrap().1, "WindR");
        assert_eq!(tree.input_backspace().unwrap().1, "Wind");

        // Tooltip hover + Drag & Drop swap between bag_0 and bag_1
        let b0 = layout0.rects["bag_0"].center();
        let b1 = layout0.rects["bag_1"].center();
        tree.pointer_move(&layout0, b0);
        assert_eq!(
            tree.hover_tooltip.as_ref().map(|(s, _)| s.as_str()),
            Some("Parsnip x4")
        );
        assert_eq!(tree.pointer_down(&layout0, b0).as_deref(), Some("bag_0"));
        assert_eq!(
            tree.pointer_up(&layout0, b1),
            Some(("bag_0".into(), "bag_1".into()))
        );
        assert!(matches!(
            tree.find("bag_1").unwrap().kind,
            ControlKind2d::ItemSlot { count: 4, .. }
        ));
        assert!(matches!(
            tree.find("bag_0").unwrap().kind,
            ControlKind2d::ItemSlot { count: 0, .. }
        ));

        // Tab switch to Almanac + ScrollContainer wheel + clip_rects + NinePatch sprites
        let tab1_c = layout0.tab_rects[1].3.center();
        assert_eq!(tree.click_at(&layout0, tab1_c).as_deref(), Some("switch_tab:1"));
        let layout1 = tree.compute_layout([800.0, 600.0]);
        assert!(layout1.clip_rects.contains_key("row_0"));
        let sc_c = layout1.rects["almanac_scroll"].center();
        assert!(tree.scroll_wheel(&layout1, sc_c, -1.0));
        let (_polys, sprites, texts) = tree.build_draw_list_with_sprites(&layout1);
        assert!(sprites.iter().any(|s| s.node_id == "root_panel"));
        assert!(texts.iter().any(|t| (t.font_scale - 0.85).abs() < 1e-3 && t.clip_rect.is_some()));
    }

    #[test]
    fn ui_layout_vertical_progress_bar_and_bamboo_scroll_theme() {
        let bar = ControlNode2d::new(
            "stamina_bar",
            ControlKind2d::ProgressBar {
                value: 25.0,
                max_value: 100.0,
                fill_color: Some([0.24, 0.62, 0.38, 1.0]),
                vertical: true,
                bg_style: None,
            },
        )
        .with_min_size(24.0, 104.0);
        let mut tree = UiTree2d::new(bar, UiTheme2d::bamboo_scroll());
        assert!(tree.theme.panel.bg_color[0] > 0.9);
        assert!(tree.theme.text_color[0] < 0.25);

        let layout = tree.compute_layout([200.0, 200.0]);
        let (polys, _sprites, _texts) = tree.build_draw_list_with_sprites(&layout);
        assert_eq!(polys.len(), 2);
        // Bottom-up fill: inner height is 100, 25% -> 25px at the bottom edge (y = 77..102)
        let fill_poly = &polys[1];
        let min_y = fill_poly
            .points
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min);
        let max_y = fill_poly
            .points
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!((max_y - 102.0).abs() < 0.5, "max_y={max_y}");
        assert!((min_y - 77.0).abs() < 0.5, "min_y={min_y}");

        assert!(tree.set_progress_with_max("stamina_bar", 120.0, 120.0));
        let layout2 = tree.compute_layout([200.0, 200.0]);
        let (polys2, _, _) = tree.build_draw_list_with_sprites(&layout2);
        let min_y2 = polys2[1]
            .points
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min);
        assert!((min_y2 - 2.0).abs() < 0.5, "min_y2={min_y2}");
    }
}
