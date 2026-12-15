//! Studio 4.0 Viewport Polygon / Path2D Editors, Keyframe Timeline & Live Debugger (`W2D-22`).

use std::collections::BTreeMap;

use agp::scene2d::{Curve2D, Curve2DPoint};
use serde::{Deserialize, Serialize};

/// Semantic layer edited by the viewport polygon tool.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolygonLayerKind {
    #[default]
    Collision,
    NavMesh,
    Occluder,
}

/// Interactive editable 2D polygon for Collision / NavMesh / LightOccluder authoring.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EditablePolygon2d {
    pub id: String,
    pub kind: PolygonLayerKind,
    pub vertices: Vec<[f32; 2]>,
    #[serde(default)]
    pub selected_vertex: Option<usize>,
}

impl EditablePolygon2d {
    pub fn new(id: impl Into<String>, kind: PolygonLayerKind, vertices: Vec<[f32; 2]>) -> Self {
        Self {
            id: id.into(),
            kind,
            vertices,
            selected_vertex: None,
        }
    }

    pub fn add_vertex(&mut self, pos: [f32; 2]) -> usize {
        self.vertices.push(pos);
        let idx = self.vertices.len() - 1;
        self.selected_vertex = Some(idx);
        idx
    }

    pub fn move_vertex(&mut self, idx: usize, pos: [f32; 2]) -> Result<(), String> {
        let Some(v) = self.vertices.get_mut(idx) else {
            return Err(format!("polygon `{}` vertex index {} out of range", self.id, idx));
        };
        *v = pos;
        self.selected_vertex = Some(idx);
        Ok(())
    }

    pub fn remove_vertex(&mut self, idx: usize) -> Option<[f32; 2]> {
        if idx >= self.vertices.len() {
            return None;
        }
        let removed = self.vertices.remove(idx);
        self.selected_vertex = None;
        Some(removed)
    }

    pub fn pick_vertex(&mut self, pos: [f32; 2], radius: f32) -> Option<usize> {
        let r2 = radius * radius;
        let mut best: Option<(f32, usize)> = None;
        for (idx, v) in self.vertices.iter().enumerate() {
            let dx = v[0] - pos[0];
            let dy = v[1] - pos[1];
            let d2 = dx * dx + dy * dy;
            if d2 <= r2 && best.is_none_or(|b| d2 < b.0) {
                best = Some((d2, idx));
            }
        }
        self.selected_vertex = best.map(|(_, i)| i);
        self.selected_vertex
    }
}

/// Interactive editable cubic Bezier `Path2D` with tangent handles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EditablePath2d {
    pub id: String,
    pub points: Vec<Curve2DPoint>,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub selected_point: Option<usize>,
}

impl EditablePath2d {
    pub fn new(id: impl Into<String>, points: Vec<Curve2DPoint>, closed: bool) -> Self {
        Self {
            id: id.into(),
            points,
            closed,
            selected_point: None,
        }
    }

    pub fn add_point(&mut self, pos: [f32; 2], in_ctrl: [f32; 2], out_ctrl: [f32; 2]) -> usize {
        self.points.push(Curve2DPoint {
            pos,
            in_ctrl,
            out_ctrl,
        });
        let idx = self.points.len() - 1;
        self.selected_point = Some(idx);
        idx
    }

    pub fn move_point(&mut self, idx: usize, pos: [f32; 2]) -> Result<(), String> {
        let Some(p) = self.points.get_mut(idx) else {
            return Err(format!("path `{}` point index {} out of range", self.id, idx));
        };
        p.pos = pos;
        self.selected_point = Some(idx);
        Ok(())
    }

    pub fn set_handle(&mut self, idx: usize, out_ctrl: [f32; 2]) -> Result<(), String> {
        let Some(p) = self.points.get_mut(idx) else {
            return Err(format!("path `{}` point index {} out of range", self.id, idx));
        };
        p.out_ctrl = out_ctrl;
        self.selected_point = Some(idx);
        Ok(())
    }

    pub fn pick_point(&mut self, pos: [f32; 2], radius: f32) -> Option<usize> {
        let r2 = radius * radius;
        let mut best: Option<(f32, usize)> = None;
        for (idx, pt) in self.points.iter().enumerate() {
            let dx = pt.pos[0] - pos[0];
            let dy = pt.pos[1] - pos[1];
            let d2 = dx * dx + dy * dy;
            if d2 <= r2 && best.is_none_or(|b| d2 < b.0) {
                best = Some((d2, idx));
            }
        }
        self.selected_point = best.map(|(_, i)| i);
        self.selected_point
    }

    pub fn sample_polyline(&self, subdivs: usize) -> Vec<[f32; 2]> {
        if self.points.is_empty() {
            return Vec::new();
        }
        let mut curve = Curve2D::new(self.points.clone(), self.closed);
        curve.bake(subdivs.max(2));
        curve.baked_points().to_vec()
    }
}

/// Scalar property track authored inside [`TimelineEditor2d`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineTrack2d {
    pub target: String,
    pub prop: String,
    pub keyframes: Vec<(f32, f32)>,
}

/// Bottom-dock AnimationPlayer timeline state and keyframe interpolator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineEditor2d {
    pub clip_name: String,
    pub duration: f32,
    pub playhead: f32,
    pub playing: bool,
    pub tracks: Vec<TimelineTrack2d>,
}

impl Default for TimelineEditor2d {
    fn default() -> Self {
        Self {
            clip_name: "default_clip".into(),
            duration: 2.0,
            playhead: 0.0,
            playing: false,
            tracks: Vec::new(),
        }
    }
}

impl TimelineEditor2d {
    pub fn add_keyframe(&mut self, target: &str, prop: &str, time: f32, value: f32) {
        let t = time.clamp(0.0, self.duration.max(0.01));
        if let Some(track) = self
            .tracks
            .iter_mut()
            .find(|tr| tr.target == target && tr.prop == prop)
        {
            if let Some(existing) = track.keyframes.iter_mut().find(|(kt, _)| (*kt - t).abs() < 1e-4)
            {
                existing.1 = value;
            } else {
                track.keyframes.push((t, value));
                track.keyframes.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
        } else {
            self.tracks.push(TimelineTrack2d {
                target: target.to_string(),
                prop: prop.to_string(),
                keyframes: vec![(t, value)],
            });
        }
    }

    pub fn remove_keyframe(&mut self, target: &str, prop: &str, time: f32) -> bool {
        let Some(track) = self
            .tracks
            .iter_mut()
            .find(|tr| tr.target == target && tr.prop == prop)
        else {
            return false;
        };
        let before = track.keyframes.len();
        track.keyframes.retain(|(kt, _)| (*kt - time).abs() >= 1e-3);
        track.keyframes.len() != before
    }

    pub fn scrub(&mut self, time: f32) -> f32 {
        self.playhead = time.clamp(0.0, self.duration.max(0.01));
        self.playhead
    }

    pub fn keyframe_count(&self) -> usize {
        self.tracks.iter().map(|t| t.keyframes.len()).sum()
    }

    pub fn sample(&self, target: &str, prop: &str, time: f32) -> Option<f32> {
        let track = self
            .tracks
            .iter()
            .find(|tr| tr.target == target && tr.prop == prop)?;
        if track.keyframes.is_empty() {
            return None;
        }
        if time <= track.keyframes[0].0 {
            return Some(track.keyframes[0].1);
        }
        for w in track.keyframes.windows(2) {
            let (t0, v0) = w[0];
            let (t1, v1) = w[1];
            if time <= t1 {
                let span = (t1 - t0).max(1e-6);
                let alpha = ((time - t0) / span).clamp(0.0, 1.0);
                return Some(v0 + (v1 - v0) * alpha);
            }
        }
        track.keyframes.last().map(|(_, v)| *v)
    }
}

/// Live debugger toggles + Inspector `@export` mirror for running 2D projects.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiveDebuggerState {
    pub show_colliders: bool,
    pub show_navmesh: bool,
    pub show_lights: bool,
    pub show_gizmos: bool,
    pub frame_ms: f32,
    pub draw_calls: usize,
    pub batch_savings_ratio: f32,
    pub active_chunks: usize,
    pub script_exports: BTreeMap<String, BTreeMap<String, f32>>,
}

impl Default for LiveDebuggerState {
    fn default() -> Self {
        Self {
            show_colliders: true,
            show_navmesh: true,
            show_lights: true,
            show_gizmos: true,
            frame_ms: 0.0,
            draw_calls: 0,
            batch_savings_ratio: 0.0,
            active_chunks: 0,
            script_exports: BTreeMap::new(),
        }
    }
}

impl LiveDebuggerState {
    pub fn set_export(&mut self, node: &str, key: &str, val: f32) {
        self.script_exports
            .entry(node.to_string())
            .or_default()
            .insert(key.to_string(), val);
    }

    pub fn step_export(&mut self, node: &str, key: &str, delta: f32) {
        let entry = self
            .script_exports
            .entry(node.to_string())
            .or_default()
            .entry(key.to_string())
            .or_insert(0.0);
        *entry += delta;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polygon_editor_add_move_pick_and_remove_vertices() {
        let mut poly = EditablePolygon2d::new(
            "fence_col",
            PolygonLayerKind::Collision,
            vec![[1.0, 1.0], [3.0, 1.0], [3.0, 3.0]],
        );
        let idx = poly.add_vertex([1.0, 3.0]);
        assert_eq!(idx, 3);
        assert_eq!(poly.pick_vertex([3.05, 1.05], 0.3), Some(1));
        poly.move_vertex(1, [4.0, 1.2]).unwrap();
        assert_eq!(poly.vertices[1], [4.0, 1.2]);
        assert_eq!(poly.remove_vertex(3), Some([1.0, 3.0]));
        assert_eq!(poly.vertices.len(), 3);
    }

    #[test]
    fn path2d_editor_adds_moves_handles_and_samples_bezier() {
        let mut path = EditablePath2d::new("patrol", Vec::new(), false);
        path.add_point([1.0, 1.0], [0.0, 0.0], [1.0, 0.0]);
        path.add_point([5.0, 3.0], [-1.0, 0.0], [0.0, 0.0]);
        path.move_point(1, [6.0, 3.0]).unwrap();
        path.set_handle(0, [1.5, 0.2]).unwrap();
        assert_eq!(path.pick_point([6.1, 2.95], 0.4), Some(1));
        let sampled = path.sample_polyline(8);
        assert!(sampled.len() >= 8);
        assert!((sampled[0][0] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn timeline_editor_adds_scrubs_and_interpolates_keyframes() {
        let mut tl = TimelineEditor2d::default();
        tl.add_keyframe("Player", "x", 0.0, 2.0);
        tl.add_keyframe("Player", "x", 1.0, 10.0);
        assert_eq!(tl.keyframe_count(), 2);
        let t = tl.scrub(0.5);
        assert_eq!(t, 0.5);
        assert!((tl.sample("Player", "x", t).unwrap() - 6.0).abs() < 1e-4);
        assert!(tl.remove_keyframe("Player", "x", 0.0));
        assert_eq!(tl.keyframe_count(), 1);
    }
}
