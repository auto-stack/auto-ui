//! Live Studio 2D Debug Overlay renderer (Colliders / NavMesh / Lights / Gizmos)
//! & Frame Profiler JSON aggregator (`W2D-10`).

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use super::scene_editor::Gizmo2dMode;

/// Toggle flags for the live viewport debug overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DebugOverlayFlags {
    pub colliders: bool,
    pub navmesh: bool,
    pub light_bounds: bool,
    pub gizmos: bool,
}

impl Default for DebugOverlayFlags {
    fn default() -> Self {
        Self {
            colliders: true,
            navmesh: true,
            light_bounds: true,
            gizmos: true,
        }
    }
}

/// Snapshot passed to [`DebugOverlay2d`] for headless PNG overlay rendering.
#[derive(Clone, Debug)]
pub struct DebugOverlayScene {
    pub width: u32,
    pub height: u32,
    pub cam: [f32; 4],
    pub solid_rects: Vec<[f32; 4]>,
    pub nav_polys: Vec<Vec<[f32; 2]>>,
    pub light_circles: Vec<([f32; 2], f32)>,
    pub nodes: Vec<(String, [f32; 2], bool)>,
    pub gizmo_mode: Gizmo2dMode,
}

/// Software debug overlay rasterizer emitting crisp inspectable PNG previews.
pub struct DebugOverlay2d;

impl DebugOverlay2d {
    pub fn render_rgba(scene: &DebugOverlayScene, flags: DebugOverlayFlags) -> (u32, u32, Vec<u8>) {
        let w = scene.width.max(64);
        let h = scene.height.max(64);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            rgba[i * 4] = 20;
            rgba[i * 4 + 1] = 24;
            rgba[i * 4 + 2] = 36;
            rgba[i * 4 + 3] = 255;
        }

        let to_px = |wx: f32, wy: f32| -> (i32, i32) {
            let nx = (wx - scene.cam[0]) / scene.cam[2].max(0.1);
            let ny = (wy - scene.cam[1]) / scene.cam[3].max(0.1);
            ((nx * w as f32).round() as i32, (ny * h as f32).round() as i32)
        };

        // World unit gridlines
        let gx0 = scene.cam[0].floor() as i32;
        let gx1 = (scene.cam[0] + scene.cam[2]).ceil() as i32;
        let gy0 = scene.cam[1].floor() as i32;
        let gy1 = (scene.cam[1] + scene.cam[3]).ceil() as i32;
        for gx in gx0..=gx1 {
            let (px, _) = to_px(gx as f32, scene.cam[1]);
            draw_line(&mut rgba, w, h, px, 0, px, h as i32 - 1, [34, 42, 60, 255]);
        }
        for gy in gy0..=gy1 {
            let (_, py) = to_px(scene.cam[0], gy as f32);
            draw_line(&mut rgba, w, h, 0, py, w as i32 - 1, py, [34, 42, 60, 255]);
        }

        if flags.navmesh {
            for poly in &scene.nav_polys {
                for i in 0..poly.len() {
                    let a = to_px(poly[i][0], poly[i][1]);
                    let b = to_px(poly[(i + 1) % poly.len()][0], poly[(i + 1) % poly.len()][1]);
                    draw_thick_line(&mut rgba, w, h, a.0, a.1, b.0, b.1, [66, 224, 214, 255]);
                }
            }
        }

        if flags.colliders {
            for r in &scene.solid_rects {
                let (x0, y0) = to_px(r[0], r[1]);
                let (x1, y1) = to_px(r[2], r[3]);
                draw_rect_outline(&mut rgba, w, h, x0, y0, x1, y1, [248, 168, 56, 255]);
            }
        }

        if flags.light_bounds {
            for &(center, radius) in &scene.light_circles {
                let (cx, cy) = to_px(center[0], center[1]);
                let (rx_pt, _) = to_px(center[0] + radius, center[1]);
                let r_px = (rx_pt - cx).abs().max(4);
                draw_circle_outline(&mut rgba, w, h, cx, cy, r_px, [255, 228, 104, 255]);
            }
        }

        for &(_, pos, selected) in &scene.nodes {
            let (px, py) = to_px(pos[0], pos[1]);
            let col = if selected {
                [255, 255, 255, 255]
            } else {
                [140, 178, 255, 255]
            };
            draw_rect_fill(&mut rgba, w, h, px - 5, py - 5, px + 5, py + 5, col);

            if selected && flags.gizmos {
                // X axis (red) & Y axis (green) + mode handle indicator
                draw_thick_line(&mut rgba, w, h, px, py, px + 44, py, [248, 84, 84, 255]);
                draw_thick_line(&mut rgba, w, h, px, py, px, py - 44, [84, 240, 118, 255]);
                match scene.gizmo_mode {
                    Gizmo2dMode::Rotate => {
                        draw_circle_outline(&mut rgba, w, h, px, py, 34, [96, 184, 255, 255]);
                    }
                    Gizmo2dMode::Scale => {
                        draw_rect_fill(&mut rgba, w, h, px + 40, py - 4, px + 48, py + 4, [248, 84, 84, 255]);
                        draw_rect_fill(&mut rgba, w, h, px - 4, py - 48, px + 4, py - 40, [84, 240, 118, 255]);
                    }
                    Gizmo2dMode::Translate => {}
                }
            }
        }

        (w, h, rgba)
    }

    pub fn render_png(
        scene: &DebugOverlayScene,
        flags: DebugOverlayFlags,
    ) -> Result<Vec<u8>, String> {
        let (w, h, rgba) = Self::render_rgba(scene, flags);
        agp::assets::encode_png_rgba(w, h, &rgba)
    }
}

fn put_px(rgba: &mut [u8], w: u32, h: u32, x: i32, y: i32, col: [u8; 4]) {
    if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
        let i = ((y as u32 * w + x as u32) * 4) as usize;
        rgba[i..i + 4].copy_from_slice(&col);
    }
}

fn draw_line(rgba: &mut [u8], w: u32, h: u32, x0: i32, y0: i32, x1: i32, y1: i32, col: [u8; 4]) {
    let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let x = (x0 as f32 + (x1 - x0) as f32 * t).round() as i32;
        let y = (y0 as f32 + (y1 - y0) as f32 * t).round() as i32;
        put_px(rgba, w, h, x, y, col);
    }
}

fn draw_thick_line(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    col: [u8; 4],
) {
    for oy in -1..=1 {
        for ox in -1..=1 {
            draw_line(rgba, w, h, x0 + ox, y0 + oy, x1 + ox, y1 + oy, col);
        }
    }
}

fn draw_rect_outline(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    col: [u8; 4],
) {
    draw_thick_line(rgba, w, h, x0, y0, x1, y0, col);
    draw_thick_line(rgba, w, h, x1, y0, x1, y1, col);
    draw_thick_line(rgba, w, h, x1, y1, x0, y1, col);
    draw_thick_line(rgba, w, h, x0, y1, x0, y0, col);
}

fn draw_rect_fill(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    col: [u8; 4],
) {
    for y in y0.min(y1)..=y0.max(y1) {
        for x in x0.min(x1)..=x0.max(x1) {
            put_px(rgba, w, h, x, y, col);
        }
    }
}

fn draw_circle_outline(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    cx: i32,
    cy: i32,
    r: i32,
    col: [u8; 4],
) {
    let segs = (r * 4).clamp(24, 128);
    for s in 0..segs {
        let a0 = std::f32::consts::TAU * (s as f32 / segs as f32);
        let a1 = std::f32::consts::TAU * ((s + 1) as f32 / segs as f32);
        let x0 = cx + (r as f32 * a0.cos()).round() as i32;
        let y0 = cy + (r as f32 * a0.sin()).round() as i32;
        let x1 = cx + (r as f32 * a1.cos()).round() as i32;
        let y1 = cy + (r as f32 * a1.sin()).round() as i32;
        draw_line(rgba, w, h, x0, y0, x1, y1, col);
    }
}

/// Per-frame timing record stored by [`FrameProfiler2d`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfileFrameSample {
    pub frame_index: u64,
    pub frame_ms: f32,
    pub draw_calls: u32,
    #[serde(default)]
    pub pass_ms: BTreeMap<String, f32>,
}

/// Aggregated statistics emitted by [`FrameProfiler2d::summary`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameProfilerSummary {
    pub frame_count: usize,
    pub avg_frame_ms: f32,
    pub p95_frame_ms: f32,
    pub total_draw_calls: u64,
    pub avg_pass_ms: BTreeMap<String, f32>,
}

/// Rolling frame-time & GPU draw-call profiler for `age-2d-studio` 2.0.
#[derive(Clone, Debug)]
pub struct FrameProfiler2d {
    max_samples: usize,
    samples: VecDeque<ProfileFrameSample>,
}

impl FrameProfiler2d {
    pub fn new(max_samples: usize) -> Self {
        Self {
            max_samples: max_samples.max(1),
            samples: VecDeque::new(),
        }
    }

    pub fn record(&mut self, sample: ProfileFrameSample) {
        if self.samples.len() >= self.max_samples {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub fn summary(&self) -> FrameProfilerSummary {
        let n = self.samples.len();
        if n == 0 {
            return FrameProfilerSummary {
                frame_count: 0,
                avg_frame_ms: 0.0,
                p95_frame_ms: 0.0,
                total_draw_calls: 0,
                avg_pass_ms: BTreeMap::new(),
            };
        }
        let mut sorted: Vec<f32> = self.samples.iter().map(|s| s.frame_ms).collect();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let p95_idx = (((n as f32 * 0.95).ceil() as usize).saturating_sub(1)).min(n - 1);
        let avg_frame_ms = sorted.iter().sum::<f32>() / n as f32;
        let total_draw_calls: u64 = self.samples.iter().map(|s| u64::from(s.draw_calls)).sum();

        let mut pass_totals: BTreeMap<String, (f32, usize)> = BTreeMap::new();
        for s in &self.samples {
            for (k, &v) in &s.pass_ms {
                let e = pass_totals.entry(k.clone()).or_insert((0.0, 0));
                e.0 += v;
                e.1 += 1;
            }
        }
        let avg_pass_ms = pass_totals
            .into_iter()
            .map(|(k, (sum, cnt))| (k, sum / cnt as f32))
            .collect();

        FrameProfilerSummary {
            frame_count: n,
            avg_frame_ms,
            p95_frame_ms: sorted[p95_idx],
            total_draw_calls,
            avg_pass_ms,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_overlay_renders_distinct_non_blank_png() {
        let scene = DebugOverlayScene {
            width: 320,
            height: 200,
            cam: [0.0, 0.0, 10.0, 6.25],
            solid_rects: vec![[1.0, 3.5, 4.0, 5.5]],
            nav_polys: vec![vec![[4.5, 1.0], [9.0, 1.0], [9.0, 4.5], [4.5, 4.5]]],
            light_circles: vec![([6.5, 2.5], 1.5)],
            nodes: vec![("Hero".into(), [2.5, 3.0], true)],
            gizmo_mode: Gizmo2dMode::Rotate,
        };
        let png = DebugOverlay2d::render_png(&scene, DebugOverlayFlags::default()).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png.len() > 500);
    }

    #[test]
    fn frame_profiler_computes_avg_p95_and_pass_breakdown() {
        let mut prof = FrameProfiler2d::new(8);
        for i in 0..5 {
            let mut pass = BTreeMap::new();
            pass.insert("shadow".into(), 0.4 + i as f32 * 0.1);
            prof.record(ProfileFrameSample {
                frame_index: i,
                frame_ms: 2.0 + i as f32,
                draw_calls: 24,
                pass_ms: pass,
            });
        }
        let sum = prof.summary();
        assert_eq!(sum.frame_count, 5);
        assert!((sum.avg_frame_ms - 4.0).abs() < 1e-4);
        assert!((sum.p95_frame_ms - 6.0).abs() < 1e-4);
        assert_eq!(sum.total_draw_calls, 120);
        assert!((sum.avg_pass_ms["shadow"] - 0.6).abs() < 1e-4);
    }
}
