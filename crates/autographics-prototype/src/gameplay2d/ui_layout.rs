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
            panel: StyleBox2d {
                bg_color: [0.13, 0.09, 0.07, 0.94],
                border_color: [0.92, 0.74, 0.34, 0.98],
                border_width: 3.0,
                padding: [12.0, 10.0, 12.0, 10.0],
                nine_patch_sprite: None,
            },
            button_normal: StyleBox2d {
                bg_color: [0.19, 0.14, 0.11, 0.95],
                border_color: [0.48, 0.39, 0.28, 0.85],
                border_width: 1.5,
                padding: [12.0, 10.0, 12.0, 8.0],
                nine_patch_sprite: None,
            },
            button_focused: StyleBox2d {
                bg_color: [0.34, 0.25, 0.14, 0.98],
                border_color: [0.94, 0.78, 0.36, 0.98],
                border_width: 2.5,
                padding: [12.0, 10.0, 12.0, 8.0],
                nine_patch_sprite: None,
            },
            button_disabled: StyleBox2d {
                bg_color: [0.14, 0.13, 0.12, 0.72],
                border_color: [0.32, 0.30, 0.28, 0.60],
                border_width: 1.0,
                padding: [12.0, 10.0, 12.0, 8.0],
                nine_patch_sprite: None,
            },
            progress_bg: StyleBox2d {
                bg_color: [0.09, 0.10, 0.13, 0.95],
                border_color: [0.50, 0.42, 0.30, 0.85],
                border_width: 1.5,
                padding: [2.0, 2.0, 2.0, 2.0],
                nine_patch_sprite: None,
            },
            progress_fill: [0.36, 0.88, 0.48, 0.98],
            text_color: [0.96, 0.95, 0.92, 1.0],
            accent_color: [1.0, 0.84, 0.40, 1.0],
        }
    }

    pub fn dark_slate() -> Self {
        Self {
            panel: StyleBox2d {
                bg_color: [0.10, 0.12, 0.16, 0.94],
                border_color: [0.32, 0.62, 0.92, 0.96],
                border_width: 2.5,
                padding: [12.0, 10.0, 12.0, 10.0],
                nine_patch_sprite: None,
            },
            button_normal: StyleBox2d {
                bg_color: [0.15, 0.18, 0.24, 0.95],
                border_color: [0.35, 0.42, 0.56, 0.85],
                border_width: 1.5,
                padding: [12.0, 10.0, 12.0, 8.0],
                nine_patch_sprite: None,
            },
            button_focused: StyleBox2d {
                bg_color: [0.22, 0.34, 0.50, 0.98],
                border_color: [0.46, 0.80, 1.0, 0.98],
                border_width: 2.5,
                padding: [12.0, 10.0, 12.0, 8.0],
                nine_patch_sprite: None,
            },
            button_disabled: StyleBox2d {
                bg_color: [0.12, 0.13, 0.16, 0.70],
                border_color: [0.26, 0.28, 0.34, 0.60],
                border_width: 1.0,
                padding: [12.0, 10.0, 12.0, 8.0],
                nine_patch_sprite: None,
            },
            progress_bg: StyleBox2d {
                bg_color: [0.07, 0.09, 0.12, 0.95],
                border_color: [0.32, 0.44, 0.60, 0.85],
                border_width: 1.5,
                padding: [2.0, 2.0, 2.0, 2.0],
                nine_patch_sprite: None,
            },
            progress_fill: [0.32, 0.78, 0.96, 0.98],
            text_color: [0.94, 0.96, 0.99, 1.0],
            accent_color: [0.46, 0.84, 1.0, 1.0],
        }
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
    },
    TextureRect {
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
    pub kind: ControlKind2d,
    #[serde(default)]
    pub children: Vec<ControlNode2d>,
}

impl ControlNode2d {
    pub fn new(id: impl Into<String>, kind: ControlKind2d) -> Self {
        let default_focus = match &kind {
            ControlKind2d::Button { disabled: false, .. } => FocusMode2d::All,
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
            kind,
            children: Vec::new(),
        }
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
            ControlKind2d::Label { line_height, .. } => [80.0, line_height.unwrap_or(26.0)],
            ControlKind2d::Button { .. } => [120.0, 42.0],
            ControlKind2d::ProgressBar { .. } => [120.0, 20.0],
            ControlKind2d::TextureRect { .. } => [36.0, 36.0],
            ControlKind2d::ItemSlot { .. } => [44.0, 44.0],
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
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiSpriteDraw {
    pub node_id: String,
    pub atlas: String,
    pub rect: [u32; 4],
    pub dst_px: [f32; 4],
    pub color: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiLayoutResult {
    pub viewport: [f32; 2],
    pub rects: BTreeMap<String, UiRect2d>,
    pub focusables: Vec<(String, String, UiRect2d)>,
    pub draw_order: Vec<String>,
}

/// Complete declarative 2D UI tree with theme, layout solver, focus router, and draw emitter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiTree2d {
    #[serde(default)]
    pub theme: UiTheme2d,
    pub root: ControlNode2d,
    #[serde(default)]
    pub focused_id: Option<String>,
    #[serde(default)]
    pub last_action: Option<String>,
}

impl UiTree2d {
    pub fn new(root: ControlNode2d, theme: UiTheme2d) -> Self {
        Self {
            theme,
            root,
            focused_id: None,
            last_action: None,
        }
    }

    pub fn compute_layout(&self, viewport: [f32; 2]) -> UiLayoutResult {
        let vw = viewport[0].max(1.0);
        let vh = viewport[1].max(1.0);
        let mut res = UiLayoutResult {
            viewport: [vw, vh],
            rects: BTreeMap::new(),
            focusables: Vec::new(),
            draw_order: Vec::new(),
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
            layout_recursive(&self.root, root_rect, &mut res);
        }
        res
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
        let (id, act) = Self::hit_test(layout, px)?;
        self.focused_id = Some(id);
        self.last_action = Some(act.clone());
        Some(act)
    }

    pub fn confirm_focused(&mut self, layout: &UiLayoutResult) -> Option<String> {
        self.ensure_focus(layout);
        let fid = self.focused_id.as_ref()?;
        let act = layout
            .focusables
            .iter()
            .find(|(id, _, _)| id == fid)
            .map(|(_, act, _)| act.clone())?;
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
        node.visible = visible;
        true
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
        for id in &layout.draw_order {
            let Some(node) = find_node(&self.root, id) else {
                continue;
            };
            let Some(&rect) = layout.rects.get(id) else {
                continue;
            };
            match &node.kind {
                ControlKind2d::Panel { style } => {
                    let st = style.as_ref().unwrap_or(&self.theme.panel);
                    polys.push(style_rect_poly(rect, st));
                }
                ControlKind2d::Button {
                    label, disabled, ..
                } => {
                    let focused = !*disabled && self.focused_id.as_deref() == Some(node.id.as_str());
                    let st = if *disabled {
                        &self.theme.button_disabled
                    } else if focused {
                        &self.theme.button_focused
                    } else {
                        &self.theme.button_normal
                    };
                    polys.push(style_rect_poly(rect, st));
                    let prefix = if focused { "[color=#FFD166]>[/color] " } else { "" };
                    let text_y = rect.y + (rect.h - 24.0).max(0.0) * 0.5;
                    texts.push(UiTextDraw {
                        node_id: node.id.clone(),
                        bbcode: format!("{prefix}{label}"),
                        pos: [rect.x + st.padding[0].max(10.0), text_y],
                        max_w: (rect.w - st.padding[0] - st.padding[2]).max(40.0),
                        line_h: 24.0,
                        align: TextAlign2d::Left,
                    });
                }
                ControlKind2d::Label {
                    text,
                    align,
                    line_height,
                } => {
                    let lh = line_height.unwrap_or(26.0);
                    texts.push(UiTextDraw {
                        node_id: node.id.clone(),
                        bbcode: text.clone(),
                        pos: [rect.x + 4.0, rect.y + 2.0],
                        max_w: (rect.w - 8.0).max(40.0),
                        line_h: lh,
                        align: *align,
                    });
                }
                ControlKind2d::ProgressBar {
                    value,
                    max_value,
                    fill_color,
                } => {
                    polys.push(style_rect_poly(rect, &self.theme.progress_bg));
                    let ratio = (*value / (*max_value).max(1e-4)).clamp(0.0, 1.0);
                    let pad = 2.0;
                    let fill_w = (rect.w - pad * 2.0).max(0.0) * ratio;
                    if fill_w > 0.5 && rect.h > pad * 2.0 {
                        let fc = fill_color.unwrap_or(self.theme.progress_fill);
                        polys.push(rect_poly(
                            UiRect2d {
                                x: rect.x + pad,
                                y: rect.y + pad,
                                w: fill_w,
                                h: rect.h - pad * 2.0,
                            },
                            fc,
                            fc,
                            0.0,
                        ));
                    }
                }
                ControlKind2d::TextureRect { atlas, rect: sr, tint } => {
                    if !atlas.is_empty() && sr[2] > 0 && sr[3] > 0 {
                        let pad = 2.0;
                        let side = (rect.w - pad * 2.0).min(rect.h - pad * 2.0).max(4.0);
                        let dx = rect.x + (rect.w - side) * 0.5;
                        let dy = rect.y + (rect.h - side) * 0.5;
                        sprites.push(UiSpriteDraw {
                            node_id: node.id.clone(),
                            atlas: atlas.clone(),
                            rect: *sr,
                            dst_px: [dx, dy, side, side],
                            color: *tint,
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
                    polys.push(style_rect_poly(rect, &st));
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
                        });
                    }
                    if let Some(qc) = quality_color {
                        polys.push(rect_poly(
                            UiRect2d {
                                x: rect.x + 4.0,
                                y: rect.y + rect.h - 10.0,
                                w: 7.0,
                                h: 7.0,
                            },
                            *qc,
                            [0.1, 0.08, 0.06, 0.9],
                            1.0,
                        ));
                    }
                    if let Some(hk) = hotkey_hint {
                        texts.push(UiTextDraw {
                            node_id: node.id.clone(),
                            bbcode: format!("[color=#FFE8A3]{hk}[/color]"),
                            pos: [rect.x + 4.0, rect.y + 1.0],
                            max_w: (rect.w - 6.0).max(16.0),
                            line_h: 16.0,
                            align: TextAlign2d::Left,
                        });
                    }
                    if *count > 1 {
                        texts.push(UiTextDraw {
                            node_id: node.id.clone(),
                            bbcode: format!("[color=#FFFFFF]{count}[/color]"),
                            pos: [rect.x + rect.w - 22.0, rect.y + rect.h - 20.0],
                            max_w: 24.0,
                            line_h: 18.0,
                            align: TextAlign2d::Left,
                        });
                    }
                }
                ControlKind2d::MarginContainer { .. }
                | ControlKind2d::VBoxContainer { .. }
                | ControlKind2d::HBoxContainer { .. }
                | ControlKind2d::GridContainer { .. }
                | ControlKind2d::Spacer => {}
            }
        }
        (polys, sprites, texts)
    }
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

fn place_in_cell(node: &ControlNode2d, cell: UiRect2d, out: &mut UiLayoutResult) {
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
    layout_recursive(node, UiRect2d { x, y, w, h }, out);
}

fn layout_recursive(node: &ControlNode2d, rect: UiRect2d, out: &mut UiLayoutResult) {
    if !node.visible {
        return;
    }
    out.rects.insert(node.id.clone(), rect);
    out.draw_order.push(node.id.clone());

    match &node.kind {
        ControlKind2d::Button {
            action_id,
            disabled: false,
            ..
        } => {
            if node.focus_mode != FocusMode2d::None {
                out.focusables
                    .push((node.id.clone(), action_id.clone(), rect));
            }
        }
        ControlKind2d::ItemSlot { action_id, .. } if !action_id.is_empty() => {
            if node.focus_mode != FocusMode2d::None {
                out.focusables
                    .push((node.id.clone(), action_id.clone(), rect));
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
                    layout_recursive(c, cr, out);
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
                    place_in_cell(c, inner, out);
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
                place_in_cell(c, cell, out);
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
                place_in_cell(c, cell, out);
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
                place_in_cell(c, cell, out);
            }
        }
        ControlKind2d::Label { .. }
        | ControlKind2d::Button { .. }
        | ControlKind2d::ProgressBar { .. }
        | ControlKind2d::TextureRect { .. }
        | ControlKind2d::ItemSlot { .. }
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
}
