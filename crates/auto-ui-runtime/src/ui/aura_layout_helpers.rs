//! Pure layout / overlay / coords / SVG-tag helpers retained after retiring `aura_view_builder`.

use crate::ui::view::View;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RederivedLayout {
    Row,
    Column,
    Grid { cols: usize, gap: u16 },
}

pub(crate) fn rederive_layout(style: Option<&crate::ui::style::Style>) -> Option<RederivedLayout> {
    use crate::ui::style::StyleClass;
    let s = style?;
    let has = |pred: &dyn Fn(&StyleClass) -> bool| s.classes.iter().any(pred);
    let is_col = |c: &StyleClass| matches!(c, StyleClass::FlexCol | StyleClass::FlexColReverse);
    let is_row = |c: &StyleClass| {
        matches!(
            c,
            StyleClass::Flex | StyleClass::FlexRow | StyleClass::FlexRowReverse
        )
    };
    let is_grid = |c: &StyleClass| matches!(c, StyleClass::Grid);
    let grid_cols = s.classes.iter().rev().find_map(|c| match c {
        StyleClass::GridCols(n) => Some(*n as usize),
        _ => None,
    });
    if has(&is_grid) {
        if let Some(cols) = grid_cols {
            let gap = s
                .classes
                .iter()
                .rev()
                .find_map(|c| match c {
                    StyleClass::Gap(size) => Some(size.to_pixels()),
                    _ => None,
                })
                .unwrap_or(0);
            return Some(RederivedLayout::Grid {
                cols: cols.max(1),
                gap,
            });
        }
    }
    if has(&is_col) {
        return Some(RederivedLayout::Column);
    }
    if has(&is_row) {
        return Some(RederivedLayout::Row);
    }
    None
}

pub(super) fn extract_absolute_position<M: Clone + std::fmt::Debug>(
    v: &View<M>,
) -> Option<crate::ui::view::OverlayPosition> {
    use crate::ui::style::StyleClass;
    let style = match v {
        View::Row { style, .. } | View::Column { style, .. } | View::Container { style, .. } => {
            style.as_ref()?
        }
        View::Button { style, .. } | View::MouseArea { style, .. } => style.as_ref()?,
        _ => return None,
    };
    let mut is_abs = false;
    let mut has_z = false;
    let (mut top_px, mut right_px, mut bottom_px, mut left_px) = (None, None, None, None::<f32>);
    let (mut top_pct, mut right_pct, mut bottom_pct, mut left_pct) =
        (None, None, None, None::<f32>);
    for c in &style.classes {
        match c {
            StyleClass::Absolute => is_abs = true,
            StyleClass::Relative | StyleClass::Fixed | StyleClass::Sticky => is_abs = false,
            StyleClass::ZIndex(_) => has_z = true,
            StyleClass::Inset(px) => {
                top_px = Some(*px);
                bottom_px = Some(*px);
                right_px = Some(*px);
                left_px = Some(*px);
            }
            StyleClass::TopOffset(v) => top_px = Some(*v),
            StyleClass::RightOffset(v) => right_px = Some(*v),
            StyleClass::BottomOffset(v) => bottom_px = Some(*v),
            StyleClass::LeftOffset(v) => left_px = Some(*v),
            StyleClass::TopPercent(v) => top_pct = Some(*v),
            StyleClass::RightPercent(v) => right_pct = Some(*v),
            StyleClass::BottomPercent(v) => bottom_pct = Some(*v),
            StyleClass::LeftPercent(v) => left_pct = Some(*v),
            _ => {}
        }
    }
    if !is_abs || !has_z {
        return None;
    }
    let px_or_pct = |px: Option<f32>, pct: Option<f32>| match (px, pct) {
        (Some(v), _) => Some(crate::ui::view::OverlayLength::Px(v)),
        (None, Some(p)) => Some(crate::ui::view::OverlayLength::Percent(p)),
        (None, None) => None,
    };
    Some(crate::ui::view::OverlayPosition {
        top: px_or_pct(top_px, top_pct),
        right: px_or_pct(right_px, right_pct),
        bottom: px_or_pct(bottom_px, bottom_pct),
        left: px_or_pct(left_px, left_pct),
    })
}

pub(super) fn fold_floats<M: Clone + std::fmt::Debug>(
    base: View<M>,
    floats: Vec<(View<M>, crate::ui::view::OverlayPosition)>,
) -> View<M> {
    let mut acc = base;
    for (content, position) in floats {
        acc = View::Overlay {
            base: Box::new(acc),
            content: Box::new(content),
            position,
        };
    }
    acc
}

pub(super) fn parse_coords_extent(s: &str) -> Option<(f32, f32)> {
    let s = s.trim();
    let (w, h) = s.split_once(['x', 'X'])?;
    let w: f32 = w.trim().parse().ok()?;
    let h: f32 = h.trim().parse().ok()?;
    if w > 0.0 && h > 0.0 {
        Some((w, h))
    } else {
        None
    }
}

pub(super) const SVG_SHAPE_TAGS: &[&str] = &[
    "svg", "path", "circle", "rect", "line", "polyline", "polygon", "ellipse", "g", "defs",
    "use", "stop", "linearGradient", "radialGradient", "clipPath", "mask", "text",
];

pub(super) fn is_svg_shape_tag(tag: &str) -> bool {
    SVG_SHAPE_TAGS.contains(&tag)
}
