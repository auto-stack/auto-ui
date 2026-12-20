//! Live environment guides. Positions are in world space, handles in screen pixels.
use super::environment_editor::{EnvironmentPanel, EnvironmentTool};
use crate::window2d::{PropDoc, WindRegion2d};
use agp::render2d::primitives2d::{Line2d, Polygon2d};

type Point = [f32; 2];
type Color = [f32; 4];
const INK: Color = [0.007, 0.022, 0.042, 0.86];
const SELECTED: Color = [0.17, 1.0, 0.74, 1.0];
const HOVER: Color = [1.0, 0.79, 0.26, 1.0];

fn corners([x0, y0]: Point, [x1, y1]: Point) -> [Point; 4] {
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// Reverse the sprite vertex transform so the whole rotated frame is selectable.
/// Later entries win ties in the foot-sorted draw order.
pub(super) fn pick_prop(props: &[PropDoc], pos: Point) -> Option<usize> {
    props
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            let (s, c) = p.rotation.sin_cos();
            let dx = pos[0] - p.world_pos[0];
            let dy = pos[1] - p.world_pos[1];
            let local = [dx * c + dy * s, dy * c - dx * s];
            (0..2).all(|i| {
                p.size[i] != 0.0 && (0.0..=1.0).contains(&(local[i] / p.size[i] + p.pivot[i]))
            })
        })
        .max_by(|(_, a), (_, b)| a.foot_y.total_cmp(&b.foot_y))
        .map(|(index, _)| index)
}

fn prop_frame(p: &PropDoc) -> [Point; 4] {
    let (s, c) = p.rotation.sin_cos();
    corners([0.0; 2], [1.0; 2]).map(|uv| {
        let x = (uv[0] - p.pivot[0]) * p.size[0];
        let y = (uv[1] - p.pivot[1]) * p.size[1];
        [
            p.world_pos[0] + x * c - y * s,
            p.world_pos[1] + x * s + y * c,
        ]
    })
}

pub(super) fn pick_region(regions: &[WindRegion2d], pos: Point) -> Option<usize> {
    regions
        .iter()
        .rposition(|r| (0..2).all(|i| pos[i] >= r.min[i] && pos[i] <= r.max[i]))
}

/// Select the nearest corner even if handles overlap at the current zoom.
pub(super) fn wind_corner(r: &WindRegion2d, pos: Point, pixel: f32) -> Option<[usize; 2]> {
    let mut corner = [0; 2];
    for i in 0..2 {
        let lo = (pos[i] - r.min[i]).abs();
        let hi = (pos[i] - r.max[i]).abs();
        if lo.min(hi) > 8.0 * pixel {
            return None;
        }
        corner[i] = usize::from(hi < lo);
    }
    Some(corner)
}

struct Guides<'a> {
    pixel: f32,
    lines: &'a mut Vec<Line2d>,
}

impl Guides<'_> {
    /// Dark keylines keep the guides legible on bright grass and over buildings.
    fn stroke(&mut self, points: &[Point], closed: bool, weight: f32, color: Color) {
        for (width, tint) in [(weight + 2.0, INK), (weight, color)] {
            self.lines.push(Line2d {
                points: points.to_vec(),
                width: self.pixel * width,
                closed,
                color_start: tint,
                color_end: tint,
            });
        }
    }

    fn wind_arrow(&mut self, r: &WindRegion2d, center: Point, span: f32, color: Color) {
        let length = (32.0 + r.strength.clamp(0.0, 0.65) * 90.0) * self.pixel;
        let half = (0.5 * length).min(span * 0.35);
        if half < 9.0 * self.pixel || r.strength <= 0.0 {
            return;
        }
        let (s, c) = r.angle.to_radians().sin_cos();
        let point = |a: f32, b: f32| [center[0] + c * a - s * b, center[1] + s * a + c * b];
        let head = (10.0 * self.pixel).min(half * 0.7);
        let tip = point(half, 0.0);
        self.stroke(&[point(-half, 0.0), tip], false, 3.0, color);
        self.stroke(
            &[
                point(half - head, head * 0.72),
                tip,
                point(half - head, -head * 0.72),
            ],
            false,
            3.0,
            color,
        );
    }

    fn wind_handles(&mut self, r: &WindRegion2d, cursor: Option<Point>) {
        let hot = cursor.and_then(|p| wind_corner(r, p, self.pixel));
        let ends = [r.min, r.max];
        for i in 0..2 {
            for j in 0..2 {
                let x = ends[i][0];
                let y = ends[j][1];
                let color = if hot == Some([i, j]) { HOVER } else { SELECTED };
                let d = 3.5 * self.pixel;
                // Use the line layer so borders and arrows cannot obscure a handle.
                self.stroke(&corners([x - d, y - d], [x + d, y + d]), true, 3.0, color);
            }
        }
    }
}

pub(super) fn draw(
    panel: &EnvironmentPanel,
    cursor: Option<Point>,
    cam: [f32; 4],
    pixel: f32,
    lines: &mut Vec<Line2d>,
    polys: &mut Vec<Polygon2d>,
) {
    if !panel.guides {
        return;
    }
    let mut g = Guides { pixel, lines };
    match panel.tool {
        EnvironmentTool::Brush => {
            let Some([x, y]) = cursor else { return };
            let r = panel.radius;
            let points = if panel.brush.round {
                (0..48)
                    .map(|i| {
                        let a = i as f32 * std::f32::consts::TAU / 48.0;
                        [x + r * a.cos(), y + r * a.sin()]
                    })
                    .collect()
            } else {
                corners([x - r, y - r], [x + r, y + r]).to_vec()
            };
            let color = if panel.brush.erase {
                [1.0, 0.16, 0.08, 1.0]
            } else {
                [1.0, 0.9, 0.35, 1.0]
            };
            g.stroke(&points, true, 2.0, color);
        }
        EnvironmentTool::Prop => {
            let hovered = cursor.and_then(|pos| pick_prop(&panel.props, pos));
            if let Some(i) = hovered.filter(|i| Some(*i) != panel.prop) {
                g.stroke(&prop_frame(&panel.props[i]), true, 1.5, HOVER);
            }
            if let Some(p) = panel.prop.and_then(|i| panel.props.get(i)) {
                g.stroke(&prop_frame(p), true, 2.0, SELECTED);
                // Mark the ground anchor, leaving the shadow itself unobstructed.
                let (x, y, d) = (p.world_pos[0], p.foot_y, 6.0 * pixel);
                g.stroke(
                    &[[x, y - d], [x + d, y], [x, y + d], [x - d, y]],
                    true,
                    2.0,
                    HOVER,
                );
            }
        }
        EnvironmentTool::Wind => {
            let regions = &panel.config.wind.regions;
            let hovered = cursor.and_then(|pos| pick_region(regions, pos));
            let [x, y, w, h] = cam;
            // Keep the selection above overlapping regions, regardless of wind priority.
            let others = (0..regions.len()).filter(|i| Some(*i) != panel.region);
            for i in others.chain(panel.region) {
                let Some(r) = regions.get(i) else { continue };
                let lo = [r.min[0].max(x), r.min[1].max(y)];
                let hi = [r.max[0].min(x + w), r.max[1].min(y + h)];
                let span = (hi[0] - lo[0]).min(hi[1] - lo[1]);
                if span < -8.0 * pixel {
                    continue;
                }
                let frame = corners(r.min, r.max);
                let active = panel.region == Some(i);
                let color = if active {
                    SELECTED
                } else if !panel.drawing && hovered == Some(i) {
                    HOVER
                } else {
                    [0.32, 0.72, 1.0, 0.9]
                };
                if active {
                    polys.push(Polygon2d {
                        points: frame.to_vec(),
                        fill_color: [0.06, 0.69, 0.82, 0.055],
                        outline_width: 0.0,
                        outline_color: INK,
                    });
                    let f = r.feather;
                    if f > 4.0 * pixel && (0..2).all(|j| r.max[j] - r.min[j] > 2.0 * f) {
                        let core = corners(r.min.map(|v| v + f), r.max.map(|v| v - f));
                        g.stroke(&core, true, 1.0, [0.7, 1.0, 0.93, 0.85]);
                    }
                }
                g.stroke(&frame, true, if active { 2.0 } else { 1.2 }, color);
                let center = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
                g.wind_arrow(r, center, span, color);
                if active && !panel.drawing {
                    g.wind_handles(r, cursor);
                }
            }
            if let Some([x, y]) = cursor.filter(|_| panel.drawing) {
                let d = 9.0 * pixel;
                g.stroke(&[[x - d, y], [x + d, y]], false, 2.0, HOVER);
                g.stroke(&[[x, y - d], [x, y + d]], false, 2.0, HOVER);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wind_hit_respects_order_and_zoom() {
        let r = WindRegion2d {
            min: [2.0, 4.0],
            max: [2.3, 6.0],
            angle: 90.0,
            strength: 0.3,
            feather: 0.0,
        };
        assert_eq!(pick_region(&[r.clone(), r.clone()], [2.2, 5.0]), Some(1));
        assert_eq!(wind_corner(&r, [2.2, 4.0], 0.05), Some([1, 0]));
        assert_eq!(wind_corner(&r, [2.2, 4.0], 0.01), None);
        assert_eq!(wind_corner(&r, [2.0, 6.01], 0.01), Some([0, 1]));
    }

    #[test]
    fn wind_guides_hide_for_clean_preview_and_cull_offscreen_regions() {
        let mut panel = EnvironmentPanel::default();
        panel.tool = EnvironmentTool::Wind;
        panel.region = Some(0);
        panel.config.wind.regions.push(WindRegion2d {
            min: [2.0, 4.0],
            max: [8.0, 6.0],
            angle: 35.0,
            strength: 0.2,
            feather: 0.5,
        });
        let mut lines = Vec::new();
        let mut polys = Vec::new();
        for (guides, left, visible) in [(false, 0.0, false), (true, 10.0, false), (true, 0.0, true)]
        {
            panel.guides = guides;
            draw(
                &panel,
                None,
                [left, 0.0, 10.0, 8.0],
                0.01,
                &mut lines,
                &mut polys,
            );
            assert_eq!(!lines.is_empty(), visible);
            assert_eq!(!polys.is_empty(), visible);
        }
    }

    #[test]
    fn prop_hit_respects_pivot_rotation_and_depth() {
        let mut p: PropDoc = serde_json::from_value(serde_json::json!({
            "id":"post", "atlas":"objects", "rect":[0,0,20,10],
            "size":[2,1], "world_pos":[5,6], "pivot":[0,0], "foot_y":8
        }))
        .unwrap();
        p.rotation = std::f32::consts::FRAC_PI_2;
        let mut back = p.clone();
        back.foot_y = 7.0;
        let props = [p, back];
        assert_eq!(pick_prop(&props, [4.5, 7.7]), Some(0));
        assert_eq!(pick_prop(&props, [6.0, 6.5]), None);
    }
}
