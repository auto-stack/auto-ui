//! AutoBump automatic 2D collision calibration from PNG alpha channels plus
//! greedy solid-tile rectangular merging to eliminate ghost-vertex seams.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::assets::ImageData;

/// Normalized `[0..1]` collision shape inside a sprite or tile rect.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BumpShape {
    Aabb { min: [f32; 2], max: [f32; 2] },
    Capsule { half_height: f32, radius: f32, center: [f32; 2] },
    ConvexPolygon { points: Vec<[f32; 2]> },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum AutoBumpMode {
    /// Slices the bottom `foot_ratio` of opaque pixels (default for top-down 3/4 trees/structures).
    TopDownFootprint { foot_ratio: f32 },
    /// Extracts outer silhouette contour, applies RDP simplification + convex hull.
    FullSilhouette { simplify_epsilon: f32 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct AutoBumpConfig {
    pub mode: AutoBumpMode,
    pub alpha_threshold: u8,
    pub padding_px: f32,
}

impl AutoBumpConfig {
    pub fn top_down_default() -> Self {
        Self {
            mode: AutoBumpMode::TopDownFootprint { foot_ratio: 0.30 },
            alpha_threshold: 16,
            padding_px: 0.0,
        }
    }

    pub fn silhouette_default() -> Self {
        Self {
            mode: AutoBumpMode::FullSilhouette {
                simplify_epsilon: 1.5,
            },
            alpha_threshold: 16,
            padding_px: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AutoBumpResult {
    pub shape: BumpShape,
    /// Normalized `[min_x, min_y, max_x, max_y]` canopy/roof overhang above the foot band.
    pub overhang_rect: Option<[f32; 4]>,
    pub y_sort_origin_norm: f32,
    pub opaque_bounds_px: [u32; 4],
}

/// Calibrate a normalized collision shape from an RGBA image sub-rect.
pub fn autobump_rect(
    image: &ImageData,
    rect: [u32; 4],
    cfg: &AutoBumpConfig,
) -> Result<AutoBumpResult, String> {
    let [rx, ry, rw, rh] = rect;
    if rw == 0
        || rh == 0
        || rx.checked_add(rw).is_none_or(|end| end > image.width)
        || ry.checked_add(rh).is_none_or(|end| end > image.height)
    {
        return Err(format!(
            "autobump: rect {rect:?} outside image {}x{}",
            image.width, image.height
        ));
    }

    let is_opaque = |lx: u32, ly: u32| -> bool {
        image
            .pixel(rx + lx, ry + ly)
            .is_some_and(|px| px[3] > cfg.alpha_threshold)
    };

    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for ly in 0..rh {
        for lx in 0..rw {
            if is_opaque(lx, ly) {
                min_x = min_x.min(lx);
                min_y = min_y.min(ly);
                max_x = max_x.max(lx);
                max_y = max_y.max(ly);
            }
        }
    }
    if min_x == u32::MAX {
        return Err("autobump: rect contains no opaque pixels".into());
    }

    let opaque_h = (max_y - min_y + 1) as f32;
    let y_sort_origin_norm = (max_y + 1) as f32 / rh as f32;
    let inv_w = 1.0 / rw as f32;
    let inv_h = 1.0 / rh as f32;

    match cfg.mode {
        AutoBumpMode::TopDownFootprint { foot_ratio } => {
            let ratio = foot_ratio.clamp(0.05, 1.0);
            let foot_rows = ((opaque_h * ratio).ceil() as u32).max(1);
            let foot_y0 = (max_y + 1).saturating_sub(foot_rows).max(min_y);

            let mut fx0 = u32::MAX;
            let mut fx1 = 0u32;
            for ly in foot_y0..=max_y {
                for lx in min_x..=max_x {
                    if is_opaque(lx, ly) {
                        fx0 = fx0.min(lx);
                        fx1 = fx1.max(lx);
                    }
                }
            }
            if fx0 == u32::MAX {
                fx0 = min_x;
                fx1 = max_x;
            }

            let pad_x = cfg.padding_px * inv_w;
            let pad_y = cfg.padding_px * inv_h;
            let n_min_x = (fx0 as f32 * inv_w - pad_x).clamp(0.0, 1.0);
            let n_max_x = ((fx1 + 1) as f32 * inv_w + pad_x).clamp(0.0, 1.0);
            let n_min_y = (foot_y0 as f32 * inv_h - pad_y).clamp(0.0, 1.0);
            let n_max_y = ((max_y + 1) as f32 * inv_h + pad_y).clamp(0.0, 1.0);

            let overhang_rect = (foot_y0 > min_y).then_some([
                min_x as f32 * inv_w,
                min_y as f32 * inv_h,
                (max_x + 1) as f32 * inv_w,
                foot_y0 as f32 * inv_h,
            ]);

            Ok(AutoBumpResult {
                shape: BumpShape::Aabb {
                    min: [n_min_x, n_min_y],
                    max: [n_max_x, n_max_y],
                },
                overhang_rect,
                y_sort_origin_norm,
                opaque_bounds_px: [min_x, min_y, max_x + 1, max_y + 1],
            })
        }
        AutoBumpMode::FullSilhouette { simplify_epsilon } => {
            let mut boundary: Vec<[f32; 2]> = Vec::new();
            for ly in min_y..=max_y {
                for lx in min_x..=max_x {
                    if !is_opaque(lx, ly) {
                        continue;
                    }
                    let exposed = lx == 0
                        || ly == 0
                        || lx + 1 == rw
                        || ly + 1 == rh
                        || !is_opaque(lx - 1, ly)
                        || !is_opaque(lx + 1, ly)
                        || !is_opaque(lx, ly - 1)
                        || !is_opaque(lx, ly + 1);
                    if exposed {
                        boundary.push([lx as f32 + 0.5, ly as f32 + 0.5]);
                    }
                }
            }
            let hull = convex_hull_ccw(&boundary);
            let eps = if simplify_epsilon.is_finite() && simplify_epsilon > 0.0 {
                simplify_epsilon
            } else {
                0.5
            };
            let simplified = rdp_closed_loop(&hull, eps);
            let final_pts = if simplified.len() >= 3 {
                simplified
            } else {
                hull
            };

            let points = if final_pts.len() >= 3 {
                final_pts
                    .into_iter()
                    .map(|p| [(p[0] * inv_w).clamp(0.0, 1.0), (p[1] * inv_h).clamp(0.0, 1.0)])
                    .collect()
            } else {
                vec![
                    [min_x as f32 * inv_w, min_y as f32 * inv_h],
                    [(max_x + 1) as f32 * inv_w, min_y as f32 * inv_h],
                    [(max_x + 1) as f32 * inv_w, (max_y + 1) as f32 * inv_h],
                    [min_x as f32 * inv_w, (max_y + 1) as f32 * inv_h],
                ]
            };

            Ok(AutoBumpResult {
                shape: BumpShape::ConvexPolygon { points },
                overhang_rect: None,
                y_sort_origin_norm,
                opaque_bounds_px: [min_x, min_y, max_x + 1, max_y + 1],
            })
        }
    }
}

/// Greedy rectangular merging of solid tile cells into minimal `[x, y, w, h]` blocks.
pub fn merge_solid_cells(cells: &[[i32; 2]]) -> Vec<[i32; 4]> {
    let mut remaining: BTreeSet<(i32, i32)> =
        cells.iter().map(|&[x, y]| (y, x)).collect();
    let mut rects = Vec::new();
    while let Some(&(start_y, start_x)) = remaining.iter().next() {
        let mut width = 1i32;
        while remaining.contains(&(start_y, start_x + width)) {
            width += 1;
        }
        let mut height = 1i32;
        'expand_y: loop {
            let next_y = start_y + height;
            for dx in 0..width {
                if !remaining.contains(&(next_y, start_x + dx)) {
                    break 'expand_y;
                }
            }
            height += 1;
        }
        for dy in 0..height {
            for dx in 0..width {
                remaining.remove(&(start_y + dy, start_x + dx));
            }
        }
        rects.push([start_x, start_y, width, height]);
    }
    rects
}

fn cross(o: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

fn convex_hull_ccw(pts: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut sorted = pts.to_vec();
    sorted.sort_by(|a, b| a[0].total_cmp(&b[0]).then_with(|| a[1].total_cmp(&b[1])));
    sorted.dedup();
    if sorted.len() <= 2 {
        return sorted;
    }
    let mut lower = Vec::new();
    for &p in &sorted {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0 {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper = Vec::new();
    for &p in sorted.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0 {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

fn perp_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len2 = dx * dx + dy * dy;
    if len2 <= f32::EPSILON {
        ((p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2)).sqrt()
    } else {
        ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / len2.sqrt()
    }
}

fn rdp_open(pts: &[[f32; 2]], eps: f32) -> Vec<[f32; 2]> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let a = pts[0];
    let b = pts[pts.len() - 1];
    let mut best_idx = 0usize;
    let mut best_d = 0.0f32;
    for (i, &p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d = perp_dist(p, a, b);
        if d > best_d {
            best_d = d;
            best_idx = i;
        }
    }
    if best_d > eps {
        let mut left = rdp_open(&pts[..=best_idx], eps);
        let right = rdp_open(&pts[best_idx..], eps);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![a, b]
    }
}

fn rdp_closed_loop(hull: &[[f32; 2]], eps: f32) -> Vec<[f32; 2]> {
    if hull.len() <= 3 {
        return hull.to_vec();
    }
    let mid = hull.len() / 2;
    let mut first = rdp_open(&hull[..=mid], eps);
    let mut second_in = hull[mid..].to_vec();
    second_in.push(hull[0]);
    let mut second = rdp_open(&second_in, eps);
    first.pop();
    second.pop();
    first.extend(second);
    first
}
