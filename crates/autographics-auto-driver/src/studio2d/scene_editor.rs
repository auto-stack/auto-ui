//! 2D Scene Tree, Viewport Gizmos (Translate/Rotate/Scale), Undo/Redo, Inspector,
//! Signal Wiring & AnimationPlayer Track Editor for `age-2d-studio` 2.0 (`W2D-10`).

use std::fs;
use std::path::Path;

use agp::scene2d::{
    AnimKeyframe, AnimTrack, AnimTrackClip, AnimationPlayer2D, InterpolationMode, NodeId,
    NodeKind2D, SceneConnectionDoc, SceneDoc2D, SceneNodeDoc, SceneTree2D, SignalBus2D,
    TrackValue, Transform2D, SCENE2D_SCHEMA,
};
use serde::{Deserialize, Serialize};

/// Viewport transform gizmo mode (`Translate` / `Rotate` / `Scale`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gizmo2dMode {
    #[default]
    Translate,
    Rotate,
    Scale,
}

#[derive(Clone, Copy, Debug)]
struct TransformDelta2d {
    node: NodeId,
    old_tx: Transform2D,
    new_tx: Transform2D,
}

/// Property update dispatched from the Inspector pane to the selected node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "prop", rename_all = "snake_case")]
pub enum InspectorPropPatch {
    Visible { value: bool },
    ZIndex { value: i32 },
    Modulate { value: [f32; 4] },
    Position { value: [f32; 2] },
    Scale { value: [f32; 2] },
}

/// Authored signal connection entry tracked by the Studio signal inspector.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalBindingRecord {
    pub source: String,
    pub signal: String,
    pub target: String,
    pub method: String,
}

#[derive(Clone, Copy, Debug)]
struct ActiveDrag2d {
    node: NodeId,
    start_world: [f32; 2],
    initial_tx: Transform2D,
}

/// Integrated 2D Scene Editor managing node hierarchy, Studio 3.0 interactive
/// viewport picking & drag gizmos, inspector, signals & keyframes.
pub struct SceneEditor2d {
    pub tree: SceneTree2D,
    pub root_id: NodeId,
    pub anim_player: AnimationPlayer2D,
    pub signal_bus: SignalBus2D,
    pub selected: Option<NodeId>,
    pub gizmo_mode: Gizmo2dMode,
    pub viewport_pan: [f32; 2],
    pub viewport_zoom: f32,
    pub snap_grid: f32,
    pub signal_bindings: Vec<SignalBindingRecord>,
    pub anim_clips: Vec<String>,
    undo_stack: Vec<TransformDelta2d>,
    redo_stack: Vec<TransformDelta2d>,
    active_drag: Option<ActiveDrag2d>,
}

impl SceneEditor2d {
    pub fn new() -> Result<Self, String> {
        let mut tree = SceneTree2D::new();
        let root_id = tree.spawn("Root", None, Transform2D::identity(), NodeKind2D::Node2D)?;
        let anim_player = AnimationPlayer2D::new(root_id);
        Ok(Self {
            tree,
            root_id,
            anim_player,
            signal_bus: SignalBus2D::new(),
            selected: Some(root_id),
            gizmo_mode: Gizmo2dMode::Translate,
            viewport_pan: [0.0, 0.0],
            viewport_zoom: 1.0,
            snap_grid: 0.0,
            signal_bindings: Vec::new(),
            anim_clips: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_drag: None,
        })
    }

    pub fn add_node(
        &mut self,
        name: &str,
        parent_path: Option<&str>,
        pos: [f32; 2],
        kind: NodeKind2D,
    ) -> Result<NodeId, String> {
        let parent = match parent_path {
            None | Some("") | Some(".") => Some(self.root_id),
            Some(p) => Some(
                self.tree
                    .find_by_path(p)
                    .ok_or_else(|| format!("scene_editor: parent {p:?} not found"))?,
            ),
        };
        let id = self
            .tree
            .spawn(name, parent, Transform2D::from_pos(pos[0], pos[1]), kind)?;
        self.selected = Some(id);
        Ok(id)
    }

    pub fn select_by_path(&mut self, path: &str) -> Result<NodeId, String> {
        let id = self
            .tree
            .find_by_path(path)
            .ok_or_else(|| format!("scene_editor: node {path:?} not found"))?;
        self.selected = Some(id);
        Ok(id)
    }

    pub fn set_gizmo_mode(&mut self, mode: Gizmo2dMode) {
        self.gizmo_mode = mode;
    }

    pub fn apply_gizmo_transform(
        &mut self,
        delta_pos: [f32; 2],
        delta_rot: f32,
        scale_mul: [f32; 2],
    ) -> Result<Transform2D, String> {
        let id = self
            .selected
            .ok_or_else(|| "scene_editor: no selected node".to_string())?;
        let old_tx = self
            .tree
            .get(id)
            .ok_or_else(|| "scene_editor: selected node stale".to_string())?
            .local;
        let mut new_tx = old_tx;
        new_tx.position[0] += delta_pos[0];
        new_tx.position[1] += delta_pos[1];
        new_tx.rotation += delta_rot;
        new_tx.scale[0] *= scale_mul[0];
        new_tx.scale[1] *= scale_mul[1];

        if let Some(n) = self.tree.get_mut(id) {
            n.local = new_tx;
        }
        self.undo_stack.push(TransformDelta2d {
            node: id,
            old_tx,
            new_tx,
        });
        self.redo_stack.clear();
        Ok(new_tx)
    }

    pub fn undo(&mut self) -> bool {
        let Some(cmd) = self.undo_stack.pop() else {
            return false;
        };
        if let Some(n) = self.tree.get_mut(cmd.node) {
            n.local = cmd.old_tx;
            self.redo_stack.push(cmd);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        let Some(cmd) = self.redo_stack.pop() else {
            return false;
        };
        if let Some(n) = self.tree.get_mut(cmd.node) {
            n.local = cmd.new_tx;
            self.undo_stack.push(cmd);
            true
        } else {
            false
        }
    }

    pub fn apply_inspector(&mut self, patch: InspectorPropPatch) -> Result<(), String> {
        let id = self
            .selected
            .ok_or_else(|| "scene_editor: no node selected".to_string())?;
        let node = self
            .tree
            .get_mut(id)
            .ok_or_else(|| "scene_editor: selected node missing".to_string())?;
        match patch {
            InspectorPropPatch::Visible { value } => node.visible = value,
            InspectorPropPatch::ZIndex { value } => node.z_index = value,
            InspectorPropPatch::Modulate { value } => node.modulate = value,
            InspectorPropPatch::Position { value } => node.local.position = value,
            InspectorPropPatch::Scale { value } => node.local.scale = value,
        }
        Ok(())
    }

    pub fn add_signal_binding(
        &mut self,
        source: &str,
        signal: &str,
        target: &str,
        method: &str,
    ) -> Result<(), String> {
        let src_id = self
            .tree
            .find_by_path(source)
            .ok_or_else(|| format!("scene_editor: source {source:?} missing"))?;
        let dst_id = self
            .tree
            .find_by_path(target)
            .ok_or_else(|| format!("scene_editor: target {target:?} missing"))?;
        self.signal_bus.connect(src_id, signal, dst_id, method, false);
        self.signal_bindings.push(SignalBindingRecord {
            source: source.into(),
            signal: signal.into(),
            target: target.into(),
            method: method.into(),
        });
        Ok(())
    }

    pub fn add_anim_keyframe(
        &mut self,
        clip_name: &str,
        node_path: &str,
        property: &str,
        duration: f32,
        time: f32,
        value: TrackValue,
    ) -> Result<(), String> {
        if !self.anim_clips.iter().any(|c| c == clip_name) {
            self.anim_clips.push(clip_name.to_string());
        }
        let clip = AnimTrackClip {
            duration: duration.max(time.max(0.05)),
            looping: false,
            tracks: vec![AnimTrack {
                node_path: node_path.into(),
                property: property.into(),
                interpolation: InterpolationMode::Linear,
                keyframes: vec![AnimKeyframe { time, value }],
            }],
        };
        self.anim_player.add_clip(clip_name, clip);
        Ok(())
    }

    pub fn node_world_positions(&mut self) -> Vec<(String, [f32; 2], bool)> {
        self.tree.propagate_transforms();
        let sel = self.selected;
        let mut out = Vec::new();
        for id in self.tree.iter_preorder() {
            if id == self.root_id {
                continue;
            }
            if let Some(n) = self.tree.get(id) {
                out.push((n.name.clone(), n.world.position, Some(n.id) == sel));
            }
        }
        out
    }

    pub fn set_viewport(&mut self, pan: [f32; 2], zoom: f32, snap_grid: f32) {
        self.viewport_pan = pan;
        self.viewport_zoom = zoom.clamp(0.1, 16.0);
        self.snap_grid = snap_grid.max(0.0);
    }

    pub fn screen_to_world(&self, screen_px: [f32; 2], px_per_unit: f32) -> [f32; 2] {
        let scale = px_per_unit.max(1e-3) * self.viewport_zoom;
        [
            screen_px[0] / scale + self.viewport_pan[0],
            screen_px[1] / scale + self.viewport_pan[1],
        ]
    }

    pub fn world_to_screen(&self, world: [f32; 2], px_per_unit: f32) -> [f32; 2] {
        let scale = px_per_unit.max(1e-3) * self.viewport_zoom;
        [
            (world[0] - self.viewport_pan[0]) * scale,
            (world[1] - self.viewport_pan[1]) * scale,
        ]
    }

    /// Selects the closest non-root node within `pick_radius` world units.
    pub fn pick_node_at(&mut self, world_pos: [f32; 2], pick_radius: f32) -> Option<String> {
        self.tree.propagate_transforms();
        let mut best_id = None;
        let mut best_name = None;
        let mut best_d2 = pick_radius * pick_radius;
        for id in self.tree.iter_preorder() {
            if id == self.root_id {
                continue;
            }
            if let Some(n) = self.tree.get(id) {
                let dx = n.world.position[0] - world_pos[0];
                let dy = n.world.position[1] - world_pos[1];
                let d2 = dx * dx + dy * dy;
                if d2 <= best_d2 {
                    best_d2 = d2;
                    best_id = Some(id);
                    best_name = Some(n.name.clone());
                }
            }
        }
        if best_id.is_some() {
            self.selected = best_id;
        }
        best_name
    }

    pub fn begin_gizmo_drag(&mut self, start_world: [f32; 2]) -> Result<(), String> {
        let id = self
            .selected
            .ok_or_else(|| "scene_editor.drag: no selected node".to_string())?;
        let tx = self
            .tree
            .get(id)
            .ok_or_else(|| "scene_editor.drag: selected node stale".to_string())?
            .local;
        self.active_drag = Some(ActiveDrag2d {
            node: id,
            start_world,
            initial_tx: tx,
        });
        Ok(())
    }

    pub fn update_gizmo_drag(&mut self, cur_world: [f32; 2]) -> Result<Transform2D, String> {
        let drag = self
            .active_drag
            .ok_or_else(|| "scene_editor.drag: no active drag".to_string())?;
        let dx = cur_world[0] - drag.start_world[0];
        let dy = cur_world[1] - drag.start_world[1];
        let mut tx = drag.initial_tx;
        match self.gizmo_mode {
            Gizmo2dMode::Translate => {
                tx.position[0] += dx;
                tx.position[1] += dy;
                if self.snap_grid > 1e-4 {
                    tx.position[0] = (tx.position[0] / self.snap_grid).round() * self.snap_grid;
                    tx.position[1] = (tx.position[1] / self.snap_grid).round() * self.snap_grid;
                }
            }
            Gizmo2dMode::Rotate => {
                tx.rotation += dx * 0.5;
            }
            Gizmo2dMode::Scale => {
                tx.scale[0] = (tx.scale[0] * (1.0 + dx * 0.25)).clamp(0.1, 10.0);
                tx.scale[1] = (tx.scale[1] * (1.0 + dy * 0.25)).clamp(0.1, 10.0);
            }
        }
        if let Some(n) = self.tree.get_mut(drag.node) {
            n.local = tx;
        }
        Ok(tx)
    }

    pub fn end_gizmo_drag(&mut self) -> Result<Transform2D, String> {
        let drag = self
            .active_drag
            .take()
            .ok_or_else(|| "scene_editor.drag: no active drag".to_string())?;
        let new_tx = self
            .tree
            .get(drag.node)
            .ok_or_else(|| "scene_editor.drag: node gone".to_string())?
            .local;
        self.undo_stack.push(TransformDelta2d {
            node: drag.node,
            old_tx: drag.initial_tx,
            new_tx,
        });
        self.redo_stack.clear();
        Ok(new_tx)
    }

    pub fn drag_polygon_vertex(
        poly: &mut Vec<[f32; 2]>,
        vertex_idx: usize,
        new_pos: [f32; 2],
        snap_grid: f32,
    ) -> Result<[f32; 2], String> {
        let slot = poly
            .get_mut(vertex_idx)
            .ok_or_else(|| format!("polygon vertex index {vertex_idx} out of range"))?;
        let snapped = if snap_grid > 1e-4 {
            [
                (new_pos[0] / snap_grid).round() * snap_grid,
                (new_pos[1] / snap_grid).round() * snap_grid,
            ]
        } else {
            new_pos
        };
        *slot = snapped;
        Ok(snapped)
    }

    pub fn drag_keyframe(
        &mut self,
        clip_name: &str,
        track_idx: usize,
        key_idx: usize,
        new_time: f32,
        new_value: TrackValue,
    ) -> Result<(), String> {
        let clip = self
            .anim_player
            .clip_mut(clip_name)
            .ok_or_else(|| format!("anim clip {clip_name:?} not found"))?;
        let track = clip
            .tracks
            .get_mut(track_idx)
            .ok_or_else(|| format!("track {track_idx} out of range"))?;
        let key = track
            .keyframes
            .get_mut(key_idx)
            .ok_or_else(|| format!("keyframe {key_idx} out of range"))?;
        key.time = new_time.max(0.0);
        key.value = new_value;
        track.keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
        clip.duration = clip.duration.max(new_time.max(0.05));
        Ok(())
    }

    fn path_of_node(&self, id: NodeId) -> Option<String> {
        let mut chain = Vec::new();
        let mut cur = Some(id);
        while let Some(nid) = cur {
            let n = self.tree.get(nid)?;
            chain.push(n.name.clone());
            cur = n.parent;
        }
        chain.reverse();
        Some(chain.join("/"))
    }

    pub fn to_scene_doc(&self) -> SceneDoc2D {
        let mut nodes = Vec::new();
        for id in self.tree.iter_preorder() {
            let Some(n) = self.tree.get(id) else {
                continue;
            };
            let parent = n.parent.and_then(|pid| self.path_of_node(pid));
            nodes.push(SceneNodeDoc {
                name: n.name.clone(),
                parent,
                transform: n.local,
                z_index: n.z_index,
                y_sort_enabled: n.y_sort_enabled,
                visible: n.visible,
                modulate: n.modulate,
                elevation: n.elevation,
                groups: n.groups.iter().cloned().collect(),
                kind: n.kind.clone(),
                custom_props: n.custom_props.clone(),
            });
        }
        let connections = self
            .signal_bindings
            .iter()
            .map(|b| SceneConnectionDoc {
                source: b.source.clone(),
                signal: b.signal.clone(),
                target: b.target.clone(),
                handler: b.method.clone(),
                one_shot: false,
            })
            .collect();
        SceneDoc2D {
            schema: SCENE2D_SCHEMA.into(),
            nodes,
            instances: Vec::new(),
            connections,
        }
    }

    pub fn save_scene_json(&self, path: &Path) -> Result<(), String> {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).map_err(|e| format!("scene_editor.mkdir: {e}"))?;
        }
        let doc = self.to_scene_doc();
        let bytes = serde_json::to_vec_pretty(&doc).map_err(|e| format!("scene_editor.ser: {e}"))?;
        fs::write(path, bytes).map_err(|e| format!("scene_editor.write: {e}"))
    }

    pub fn load_scene_json(&mut self, path: &Path) -> Result<usize, String> {
        let doc = SceneDoc2D::load_file(path)?;
        let mut tree = SceneTree2D::new();
        let mut bus = SignalBus2D::new();
        tree.load_scene_doc(&doc, |_| Err("prefab loading not used in scene_editor".into()), &mut bus)?;
        let root_id = tree
            .roots()
            .first()
            .copied()
            .ok_or_else(|| "scene_editor.load: scene has no root node".to_string())?;
        self.tree = tree;
        self.root_id = root_id;
        self.signal_bus = bus;
        self.selected = Some(root_id);
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.active_drag = None;
        self.signal_bindings = doc
            .connections
            .iter()
            .map(|c| SignalBindingRecord {
                source: c.source.clone(),
                signal: c.signal.clone(),
                target: c.target.clone(),
                method: c.handler.clone(),
            })
            .collect();
        Ok(self.tree.live_count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_editor_gizmo_transform_undo_redo_roundtrips() {
        let mut ed = SceneEditor2d::new().unwrap();
        let id = ed.add_node("Hero", None, [2.0, 3.0], NodeKind2D::Node2D).unwrap();
        ed.set_gizmo_mode(Gizmo2dMode::Translate);
        let tx = ed.apply_gizmo_transform([1.5, -0.5], 0.25, [1.2, 1.0]).unwrap();
        assert!((tx.position[0] - 3.5).abs() < 1e-4);
        assert!(ed.undo());
        assert!((ed.tree.get(id).unwrap().local.position[0] - 2.0).abs() < 1e-4);
        assert!(ed.redo());
        assert!((ed.tree.get(id).unwrap().local.position[0] - 3.5).abs() < 1e-4);
    }

    #[test]
    fn scene_editor_inspector_signal_and_anim_keyframe_work() {
        let mut ed = SceneEditor2d::new().unwrap();
        let a = ed.add_node("Button", None, [4.0, 2.0], NodeKind2D::Node2D).unwrap();
        let _b = ed.add_node("Door", None, [8.0, 2.0], NodeKind2D::Node2D).unwrap();
        ed.select_by_path("Root/Button").unwrap();
        ed.apply_inspector(InspectorPropPatch::ZIndex { value: 7 }).unwrap();
        ed.apply_inspector(InspectorPropPatch::Visible { value: false }).unwrap();
        let node_a = ed.tree.get(a).unwrap();
        assert_eq!(node_a.z_index, 7);
        assert!(!node_a.visible);

        ed.add_signal_binding("Root/Button", "pressed", "Root/Door", "open").unwrap();
        assert_eq!(ed.signal_bindings.len(), 1);
        ed.add_anim_keyframe(
            "door_open",
            "Root/Door",
            "position_y",
            0.5,
            0.5,
            TrackValue::Float(1.0),
        )
        .unwrap();
        assert_eq!(ed.anim_clips, vec!["door_open"]);
    }

    #[test]
    fn studio3_viewport_pick_gizmo_drag_vertex_keyframe_and_scene_roundtrip() {
        let mut ed = SceneEditor2d::new().unwrap();
        let n = ed.add_node("Lantern", None, [4.0, 2.0], NodeKind2D::Node2D).unwrap();
        ed.add_node("Signpost", None, [9.0, 5.0], NodeKind2D::Node2D).unwrap();

        ed.set_viewport([1.0, 1.0], 2.0, 0.25);
        let world_pick = ed.screen_to_world([192.0, 64.0], 32.0);
        // screen [192,64] at zoom=2, ppu=32 => 192/64 + 1 = 4.0, 64/64 + 1 = 2.0
        assert_eq!(ed.pick_node_at(world_pick, 0.6).as_deref(), Some("Lantern"));

        ed.set_gizmo_mode(Gizmo2dMode::Translate);
        ed.begin_gizmo_drag([4.0, 2.0]).unwrap();
        ed.update_gizmo_drag([4.6, 2.4]).unwrap();
        let final_tx = ed.end_gizmo_drag().unwrap();
        // Snapped to 0.25 grid: [4.5, 2.5]
        assert!((final_tx.position[0] - 4.5).abs() < 1e-4 && (final_tx.position[1] - 2.5).abs() < 1e-4);
        assert!(ed.undo());
        assert!((ed.tree.get(n).unwrap().local.position[0] - 4.0).abs() < 1e-4);
        assert!(ed.redo());
        assert!((ed.tree.get(n).unwrap().local.position[0] - 4.5).abs() < 1e-4);

        let mut poly = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
        let vp = SceneEditor2d::drag_polygon_vertex(&mut poly, 1, [0.78, 0.22], 0.25).unwrap();
        assert_eq!(vp, [0.75, 0.25]);

        ed.add_anim_keyframe("flicker", "Root/Lantern", "position_x", 1.0, 0.2, TrackValue::Float(4.5))
            .unwrap();
        ed.drag_keyframe("flicker", 0, 0, 0.8, TrackValue::Float(5.25))
            .unwrap();
        assert!((ed.anim_player.clip("flicker").unwrap().tracks[0].keyframes[0].time - 0.8).abs() < 1e-4);

        let path = std::env::temp_dir().join(format!("age_studio3_scene_{}.scene2d.json", std::process::id()));
        ed.save_scene_json(&path).unwrap();
        let mut ed2 = SceneEditor2d::new().unwrap();
        let count = ed2.load_scene_json(&path).unwrap();
        assert_eq!(count, 3);
        let reloaded = ed2.tree.find_by_path("Root/Lantern").unwrap();
        assert!((ed2.tree.get(reloaded).unwrap().local.position[0] - 4.5).abs() < 1e-4);
        let _ = fs::remove_file(&path);
    }
}
