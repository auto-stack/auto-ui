//! Studio 4.0 Viewport Polygon / Path2D Editors, Keyframe Timeline & Live Debugger (`W2D-22`).

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::Path;

use agp::scene2d::{Curve2D, Curve2DPoint};
use serde::{Deserialize, Serialize};

use super::scene_editor::SceneEditor2d;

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

/// Interpolation easing applied from keyframe `i` to keyframe `i + 1`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyframeEasing {
    #[default]
    Linear,
    Step,
    EaseIn,
    EaseOut,
    EaseInOut,
    Bezier,
}

impl KeyframeEasing {
    pub const ALL: [KeyframeEasing; 6] = [
        KeyframeEasing::Linear,
        KeyframeEasing::Step,
        KeyframeEasing::EaseIn,
        KeyframeEasing::EaseOut,
        KeyframeEasing::EaseInOut,
        KeyframeEasing::Bezier,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::Step => "Step",
            Self::EaseIn => "EaseIn",
            Self::EaseOut => "EaseOut",
            Self::EaseInOut => "EaseInOut",
            Self::Bezier => "Bezier",
        }
    }

    pub fn parse_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "linear" => Some(Self::Linear),
            "step" => Some(Self::Step),
            "ease_in" | "easein" => Some(Self::EaseIn),
            "ease_out" | "easeout" => Some(Self::EaseOut),
            "ease_in_out" | "easeinout" => Some(Self::EaseInOut),
            "bezier" => Some(Self::Bezier),
            _ => None,
        }
    }

    pub fn shape_alpha(self, t: f32) -> f32 {
        let u = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => u,
            Self::Step => {
                if u >= 1.0 {
                    1.0
                } else {
                    0.0
                }
            }
            Self::EaseIn => u * u,
            Self::EaseOut => 1.0 - (1.0 - u) * (1.0 - u),
            Self::EaseInOut => u * u * (3.0 - 2.0 * u),
            Self::Bezier => {
                // Smooth cubic Bezier (0.25, 0.1) -> (0.25, 1.0) approximation
                let s = u * u * (3.0 - 2.0 * u);
                0.5 * s + 0.5 * (1.0 - (1.0 - u).powi(3))
            }
        }
    }
}

impl fmt::Display for KeyframeEasing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

fn default_track_color() -> [f32; 4] {
    [0.38, 0.90, 1.0, 1.0]
}

fn default_snap_step() -> f32 {
    0.05
}

fn default_true() -> bool {
    true
}

/// Scalar property track authored inside [`TimelineEditor2d`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineTrack2d {
    pub target: String,
    pub prop: String,
    pub keyframes: Vec<(f32, f32)>,
    #[serde(default)]
    pub easings: Vec<KeyframeEasing>,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "default_track_color")]
    pub color: [f32; 4],
}

impl TimelineTrack2d {
    pub fn easing_at(&self, idx: usize) -> KeyframeEasing {
        self.easings.get(idx).copied().unwrap_or(KeyframeEasing::Linear)
    }

    fn ensure_easings(&mut self) {
        if self.easings.len() < self.keyframes.len() {
            self.easings
                .resize(self.keyframes.len(), KeyframeEasing::Linear);
        } else if self.easings.len() > self.keyframes.len() {
            self.easings.truncate(self.keyframes.len());
        }
    }

    fn sort_keyframes_preserving_easing(&mut self) {
        self.ensure_easings();
        let mut paired: Vec<(f32, f32, KeyframeEasing)> = self
            .keyframes
            .iter()
            .zip(self.easings.iter())
            .map(|((t, v), e)| (*t, *v, *e))
            .collect();
        paired.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.keyframes = paired.iter().map(|(t, v, _)| (*t, *v)).collect();
        self.easings = paired.iter().map(|(_, _, e)| *e).collect();
    }
}

/// Bottom-dock AnimationPlayer 2.0 multi-track timeline state and keyframe interpolator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineEditor2d {
    pub clip_name: String,
    pub duration: f32,
    pub playhead: f32,
    pub playing: bool,
    pub tracks: Vec<TimelineTrack2d>,
    #[serde(default)]
    pub selected_key: Option<(usize, usize)>,
    #[serde(default = "default_snap_step")]
    pub snap_step: f32,
    #[serde(default = "default_true")]
    pub looping: bool,
    #[serde(default = "default_true")]
    pub show_curve_overlay: bool,
    #[serde(skip)]
    undo_stack: Vec<Vec<TimelineTrack2d>>,
    #[serde(skip)]
    redo_stack: Vec<Vec<TimelineTrack2d>>,
}

impl Default for TimelineEditor2d {
    fn default() -> Self {
        Self {
            clip_name: "default_clip".into(),
            duration: 2.0,
            playhead: 0.0,
            playing: false,
            tracks: Vec::new(),
            selected_key: None,
            snap_step: 0.05,
            looping: true,
            show_curve_overlay: true,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }
}

impl TimelineEditor2d {
    fn push_undo(&mut self) {
        self.undo_stack.push(self.tracks.clone());
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(self.tracks.clone());
        self.tracks = prev;
        self.selected_key = None;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(self.tracks.clone());
        self.tracks = next;
        self.selected_key = None;
        true
    }

    pub fn add_keyframe(&mut self, target: &str, prop: &str, time: f32, value: f32) {
        self.add_keyframe_eased(target, prop, time, value, KeyframeEasing::Linear);
    }

    pub fn add_keyframe_eased(
        &mut self,
        target: &str,
        prop: &str,
        time: f32,
        value: f32,
        easing: KeyframeEasing,
    ) {
        self.push_undo();
        let t = time.clamp(0.0, self.duration.max(0.01));
        if let Some((t_idx, track)) = self
            .tracks
            .iter_mut()
            .enumerate()
            .find(|(_, tr)| tr.target == target && tr.prop == prop)
        {
            track.ensure_easings();
            if let Some((k_idx, existing)) = track
                .keyframes
                .iter_mut()
                .enumerate()
                .find(|(_, (kt, _))| (*kt - t).abs() < 1e-4)
            {
                existing.1 = value;
                track.easings[k_idx] = easing;
                self.selected_key = Some((t_idx, k_idx));
            } else {
                track.keyframes.push((t, value));
                track.easings.push(easing);
                track.sort_keyframes_preserving_easing();
                let k_idx = track
                    .keyframes
                    .iter()
                    .position(|(kt, _)| (*kt - t).abs() < 1e-4)
                    .unwrap_or(0);
                self.selected_key = Some((t_idx, k_idx));
            }
        } else {
            let palette = [
                [0.38, 0.92, 1.0, 1.0],
                [1.0, 0.84, 0.32, 1.0],
                [0.44, 0.94, 0.58, 1.0],
                [0.98, 0.52, 0.78, 1.0],
            ];
            let col = palette[self.tracks.len() % palette.len()];
            let t_idx = self.tracks.len();
            self.tracks.push(TimelineTrack2d {
                target: target.to_string(),
                prop: prop.to_string(),
                keyframes: vec![(t, value)],
                easings: vec![easing],
                muted: false,
                locked: false,
                color: col,
            });
            self.selected_key = Some((t_idx, 0));
        }
    }

    pub fn move_keyframe(
        &mut self,
        track_idx: usize,
        key_idx: usize,
        new_time: f32,
        new_value: f32,
    ) -> Result<(f32, f32), String> {
        let max_t = self.duration.max(0.01);
        let track = self
            .tracks
            .get_mut(track_idx)
            .ok_or_else(|| format!("timeline: track_idx {track_idx} out of range"))?;
        if track.locked {
            return Err(format!("timeline: track '{}.{}' is locked", track.target, track.prop));
        }
        if key_idx >= track.keyframes.len() {
            return Err(format!("timeline: key_idx {key_idx} out of range"));
        }
        self.push_undo();
        let track = &mut self.tracks[track_idx];
        track.ensure_easings();
        let easing = track.easing_at(key_idx);
        let t = new_time.clamp(0.0, max_t);
        track.keyframes[key_idx] = (t, new_value);
        track.sort_keyframes_preserving_easing();
        let next_idx = track
            .keyframes
            .iter()
            .position(|(kt, kv)| (*kt - t).abs() < 1e-4 && (*kv - new_value).abs() < 1e-4)
            .unwrap_or(0);
        track.easings[next_idx] = easing;
        self.selected_key = Some((track_idx, next_idx));
        Ok((t, new_value))
    }

    pub fn set_keyframe_easing(
        &mut self,
        track_idx: usize,
        key_idx: usize,
        easing: KeyframeEasing,
    ) -> Result<(), String> {
        let track = self
            .tracks
            .get_mut(track_idx)
            .ok_or_else(|| format!("timeline: track_idx {track_idx} out of range"))?;
        if key_idx >= track.keyframes.len() {
            return Err(format!("timeline: key_idx {key_idx} out of range"));
        }
        self.push_undo();
        let track = &mut self.tracks[track_idx];
        track.ensure_easings();
        track.easings[key_idx] = easing;
        Ok(())
    }

    pub fn toggle_track_mute(&mut self, track_idx: usize) -> bool {
        if let Some(tr) = self.tracks.get_mut(track_idx) {
            tr.muted = !tr.muted;
            tr.muted
        } else {
            false
        }
    }

    pub fn toggle_track_lock(&mut self, track_idx: usize) -> bool {
        if let Some(tr) = self.tracks.get_mut(track_idx) {
            tr.locked = !tr.locked;
            tr.locked
        } else {
            false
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
        track.ensure_easings();
        let before = track.keyframes.len();
        let mut kept_k = Vec::with_capacity(before);
        let mut kept_e = Vec::with_capacity(before);
        for (i, (kt, kv)) in track.keyframes.iter().enumerate() {
            if (*kt - time).abs() >= 1e-3 {
                kept_k.push((*kt, *kv));
                kept_e.push(track.easing_at(i));
            }
        }
        if kept_k.len() != before {
            self.push_undo();
            if let Some(track) = self
                .tracks
                .iter_mut()
                .find(|tr| tr.target == target && tr.prop == prop)
            {
                track.keyframes = kept_k;
                track.easings = kept_e;
            }
            self.selected_key = None;
            true
        } else {
            false
        }
    }

    pub fn scrub(&mut self, time: f32) -> f32 {
        self.playhead = time.clamp(0.0, self.duration.max(0.01));
        self.playhead
    }

    pub fn keyframe_count(&self) -> usize {
        self.tracks.iter().map(|t| t.keyframes.len()).sum()
    }

    pub fn sample(&self, target: &str, prop: &str, time: f32) -> Option<f32> {
        self.sample_eased(target, prop, time)
    }

    pub fn sample_eased(&self, target: &str, prop: &str, time: f32) -> Option<f32> {
        let track = self
            .tracks
            .iter()
            .find(|tr| tr.target == target && tr.prop == prop)?;
        if track.muted || track.keyframes.is_empty() {
            return None;
        }
        if time <= track.keyframes[0].0 {
            return Some(track.keyframes[0].1);
        }
        for i in 0..track.keyframes.len().saturating_sub(1) {
            let (t0, v0) = track.keyframes[i];
            let (t1, v1) = track.keyframes[i + 1];
            if time <= t1 {
                let span = (t1 - t0).max(1e-6);
                let u = ((time - t0) / span).clamp(0.0, 1.0);
                let alpha = track.easing_at(i).shape_alpha(u);
                return Some(v0 + (v1 - v0) * alpha);
            }
        }
        track.keyframes.last().map(|(_, v)| *v)
    }

    /// Applies sampled tracks at `self.playhead` to matching nodes in `SceneEditor2d`.
    pub fn apply_to_scene_editor(&self, scene: &mut SceneEditor2d) -> usize {
        let mut applied = 0usize;
        for tr in &self.tracks {
            if tr.muted {
                continue;
            }
            let Some(val) = self.sample_eased(&tr.target, &tr.prop, self.playhead) else {
                continue;
            };
            let target_id = if tr.target == "Selected" || tr.target == "selected" {
                scene.selected
            } else {
                scene.tree.find_by_path(&tr.target).or_else(|| {
                    scene
                        .tree
                        .iter_preorder()
                        .into_iter()
                        .find(|&id| scene.tree.get(id).is_some_and(|n| n.name == tr.target))
                })
            };
            let Some(nid) = target_id else {
                continue;
            };
            let Some(node) = scene.tree.get_mut(nid) else {
                continue;
            };
            match tr.prop.as_str() {
                "x" | "pos_x" | "position.x" => {
                    node.local.position[0] = val;
                    applied += 1;
                }
                "y" | "pos_y" | "position.y" => {
                    node.local.position[1] = val;
                    applied += 1;
                }
                "rot" | "rotation" => {
                    node.local.rotation = val;
                    applied += 1;
                }
                "scale.x" | "scale_x" => {
                    node.local.scale[0] = val;
                    applied += 1;
                }
                "scale.y" | "scale_y" => {
                    node.local.scale[1] = val;
                    applied += 1;
                }
                "modulate.r" | "r" => {
                    node.modulate[0] = val.clamp(0.0, 1.0);
                    applied += 1;
                }
                "modulate.g" | "g" => {
                    node.modulate[1] = val.clamp(0.0, 1.0);
                    applied += 1;
                }
                "modulate.b" | "b" => {
                    node.modulate[2] = val.clamp(0.0, 1.0);
                    applied += 1;
                }
                "modulate.a" | "alpha" | "a" => {
                    node.modulate[3] = val.clamp(0.0, 1.0);
                    applied += 1;
                }
                _ => {}
            }
        }
        applied
    }

    pub fn save_anim_json(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("timeline.save_anim_json mkdir: {e}"))?;
        }
        let body = serde_json::to_string_pretty(self)
            .map_err(|e| format!("timeline.save_anim_json serialize: {e}"))?;
        fs::write(path, body).map_err(|e| format!("timeline.save_anim_json write: {e}"))
    }

    pub fn load_anim_json(path: &Path) -> Result<Self, String> {
        let raw =
            fs::read_to_string(path).map_err(|e| format!("timeline.load_anim_json read: {e}"))?;
        serde_json::from_str(&raw).map_err(|e| format!("timeline.load_anim_json parse: {e}"))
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
