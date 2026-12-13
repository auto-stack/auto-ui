//! 2D Scene Tree, Viewport Gizmos (Translate/Rotate/Scale), Undo/Redo, Inspector,
//! Signal Wiring & AnimationPlayer Track Editor for `age-2d-studio` 2.0 (`W2D-10`).

use agp::scene2d::{
    AnimKeyframe, AnimTrack, AnimTrackClip, AnimationPlayer2D, InterpolationMode, NodeId,
    NodeKind2D, SceneTree2D, SignalBus2D, TrackValue, Transform2D,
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

/// Integrated 2D Scene Editor managing node hierarchy, gizmos, inspector, signals & keyframes.
pub struct SceneEditor2d {
    pub tree: SceneTree2D,
    pub root_id: NodeId,
    pub anim_player: AnimationPlayer2D,
    pub signal_bus: SignalBus2D,
    pub selected: Option<NodeId>,
    pub gizmo_mode: Gizmo2dMode,
    pub signal_bindings: Vec<SignalBindingRecord>,
    pub anim_clips: Vec<String>,
    undo_stack: Vec<TransformDelta2d>,
    redo_stack: Vec<TransformDelta2d>,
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
            signal_bindings: Vec::new(),
            anim_clips: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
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
}
