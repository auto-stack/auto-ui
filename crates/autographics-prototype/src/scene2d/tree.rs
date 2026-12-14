//! Generational 2D scene hierarchy, Transform2D cascade, Prefab instantiation,
//! groups, and declarative Timer2D/Area2D stepping (`PLAN-221`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::signals::{SignalBus2D, SignalPayload};

pub const SCENE2D_SCHEMA: &str = "age.scene2d/1";
pub const PREFAB2D_SCHEMA: &str = "age.prefab2d/1";

/// Generational node handle preventing stale post-free accesses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NodeId {
    pub index: u32,
    pub generation: u32,
}

impl NodeId {
    pub const INVALID: Self = Self {
        index: u32::MAX,
        generation: 0,
    };

    pub fn is_valid(self) -> bool {
        self.index != u32::MAX && self.generation > 0
    }
}

/// Standard affine 2D TRS transform (translation, counter-clockwise radians rotation, scale).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform2D {
    #[serde(default)]
    pub position: [f32; 2],
    #[serde(default)]
    pub rotation: f32,
    #[serde(default = "default_scale_one")]
    pub scale: [f32; 2],
}

fn default_scale_one() -> [f32; 2] {
    [1.0, 1.0]
}

impl Default for Transform2D {
    fn default() -> Self {
        Self::identity()
    }
}

impl Transform2D {
    pub const fn identity() -> Self {
        Self {
            position: [0.0, 0.0],
            rotation: 0.0,
            scale: [1.0, 1.0],
        }
    }

    pub fn from_pos(x: f32, y: f32) -> Self {
        Self {
            position: [x, y],
            rotation: 0.0,
            scale: [1.0, 1.0],
        }
    }

    pub fn combine(parent: Self, local: Self) -> Self {
        let (s, c) = parent.rotation.sin_cos();
        let sx = local.position[0] * parent.scale[0];
        let sy = local.position[1] * parent.scale[1];
        Self {
            position: [
                parent.position[0] + (sx * c - sy * s),
                parent.position[1] + (sx * s + sy * c),
            ],
            rotation: parent.rotation + local.rotation,
            scale: [parent.scale[0] * local.scale[0], parent.scale[1] * local.scale[1]],
        }
    }

    pub fn transform_point(self, p: [f32; 2]) -> [f32; 2] {
        let (s, c) = self.rotation.sin_cos();
        let sx = p[0] * self.scale[0];
        let sy = p[1] * self.scale[1];
        [
            self.position[0] + (sx * c - sy * s),
            self.position[1] + (sx * s + sy * c),
        ]
    }
}

fn default_pivot_center() -> [f32; 2] {
    [0.5, 0.5]
}

fn default_true() -> bool {
    true
}

fn default_white4() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

fn default_half_extents() -> [f32; 2] {
    [0.5, 0.5]
}

fn default_wait_time() -> f32 {
    1.0
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_white3() -> [f32; 3] {
    [1.0, 0.85, 0.55]
}

/// Built-in node specialization carried by a [`SceneNode2D`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NodeKind2D {
    #[serde(rename = "node2d")]
    Node2D,
    #[serde(rename = "sprite2d")]
    Sprite2D {
        atlas: String,
        rect: [u32; 4],
        size: [f32; 2],
        #[serde(default = "default_pivot_center")]
        pivot: [f32; 2],
        #[serde(default)]
        flip_h: bool,
        #[serde(default)]
        flip_v: bool,
    },
    #[serde(rename = "timer2d")]
    Timer2D {
        #[serde(default = "default_wait_time")]
        wait_time: f32,
        #[serde(default)]
        elapsed: f32,
        #[serde(default)]
        one_shot: bool,
        #[serde(default = "default_true")]
        autostart: bool,
        #[serde(default)]
        running: bool,
    },
    #[serde(rename = "area2d")]
    Area2D {
        #[serde(default = "default_half_extents")]
        half_extents: [f32; 2],
        #[serde(default = "default_true")]
        monitoring: bool,
        #[serde(default = "default_true")]
        monitorable: bool,
        #[serde(skip)]
        overlapping: BTreeSet<NodeId>,
    },
    #[serde(rename = "point_light2d")]
    PointLight2D {
        #[serde(default = "default_white3")]
        color: [f32; 3],
        #[serde(default = "default_one_f32")]
        intensity: f32,
        #[serde(default = "default_wait_time")]
        radius: f32,
    },
    #[serde(rename = "camera2d")]
    Camera2D {
        #[serde(default = "default_one_f32")]
        zoom: f32,
        #[serde(default = "default_true")]
        active: bool,
    },
    #[serde(rename = "marker2d")]
    Marker2D,
    #[serde(rename = "visible_on_screen_notifier2d")]
    VisibleOnScreenNotifier2D {
        #[serde(default = "default_half_extents")]
        half_extents: [f32; 2],
        #[serde(default)]
        on_screen: bool,
    },
    #[serde(rename = "visible_on_screen_enabler2d")]
    VisibleOnScreenEnabler2D {
        #[serde(default = "default_half_extents")]
        half_extents: [f32; 2],
        #[serde(default)]
        on_screen: bool,
        #[serde(default = "default_true")]
        pause_when_offscreen: bool,
    },
    #[serde(rename = "remote_transform2d")]
    RemoteTransform2D {
        #[serde(default)]
        target: Option<NodeId>,
        #[serde(default = "default_true")]
        update_pos: bool,
        #[serde(default = "default_true")]
        update_rot: bool,
        #[serde(default = "default_true")]
        update_scale: bool,
    },
    #[serde(rename = "bone2d")]
    Bone2DNode {
        #[serde(default)]
        skeleton_id: String,
        #[serde(default)]
        bone_index: usize,
    },
}

impl Default for NodeKind2D {
    fn default() -> Self {
        Self::Node2D
    }
}

/// Live node inside [`SceneTree2D`].
#[derive(Clone, Debug, PartialEq)]
pub struct SceneNode2D {
    pub id: NodeId,
    pub name: String,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub local: Transform2D,
    pub world: Transform2D,
    pub dirty: bool,
    pub z_index: i32,
    pub y_sort_enabled: bool,
    pub visible: bool,
    pub world_visible: bool,
    pub modulate: [f32; 4],
    pub elevation: f32,
    pub groups: BTreeSet<String>,
    pub kind: NodeKind2D,
    pub custom_props: BTreeMap<String, f32>,
    pub ready_fired: bool,
    pub queued_for_free: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneNodeDoc {
    pub name: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub transform: Transform2D,
    #[serde(default)]
    pub z_index: i32,
    #[serde(default)]
    pub y_sort_enabled: bool,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_white4")]
    pub modulate: [f32; 4],
    #[serde(default)]
    pub elevation: f32,
    #[serde(default)]
    pub groups: Vec<String>,
    #[serde(flatten)]
    pub kind: NodeKind2D,
    #[serde(default)]
    pub custom_props: BTreeMap<String, f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneConnectionDoc {
    pub source: String,
    pub signal: String,
    pub target: String,
    pub handler: String,
    #[serde(default)]
    pub one_shot: bool,
}

/// Property overrides applied to a named node inside a [`Prefab2D`] instance.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NodeOverride {
    #[serde(default)]
    pub target_path: String,
    #[serde(default)]
    pub position: Option<[f32; 2]>,
    #[serde(default)]
    pub rotation: Option<f32>,
    #[serde(default)]
    pub scale: Option<[f32; 2]>,
    #[serde(default)]
    pub visible: Option<bool>,
    #[serde(default)]
    pub modulate: Option<[f32; 4]>,
    #[serde(default)]
    pub custom_props: BTreeMap<String, f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrefabInstanceDoc {
    pub prefab: String,
    pub name: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub overrides: Vec<NodeOverride>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneDoc2D {
    pub schema: String,
    #[serde(default)]
    pub nodes: Vec<SceneNodeDoc>,
    #[serde(default)]
    pub instances: Vec<PrefabInstanceDoc>,
    #[serde(default)]
    pub connections: Vec<SceneConnectionDoc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prefab2D {
    pub schema: String,
    pub nodes: Vec<SceneNodeDoc>,
    #[serde(default)]
    pub connections: Vec<SceneConnectionDoc>,
}

impl SceneDoc2D {
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, String> {
        let doc: Self =
            serde_json::from_slice(bytes).map_err(|e| format!("parse scene2d: {e}"))?;
        if doc.schema != SCENE2D_SCHEMA {
            return Err(format!("unexpected scene2d schema: {}", doc.schema));
        }
        Ok(doc)
    }

    pub fn load_file(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("read scene2d {}: {e}", path.display()))?;
        Self::from_json_bytes(&bytes)
    }
}

impl Prefab2D {
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, String> {
        let doc: Self =
            serde_json::from_slice(bytes).map_err(|e| format!("parse prefab2d: {e}"))?;
        if doc.schema != PREFAB2D_SCHEMA {
            return Err(format!("unexpected prefab2d schema: {}", doc.schema));
        }
        Ok(doc)
    }

    pub fn load_file(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("read prefab2d {}: {e}", path.display()))?;
        Self::from_json_bytes(&bytes)
    }
}

#[derive(Clone, Debug)]
struct NodeSlot {
    generation: u32,
    node: Option<SceneNode2D>,
}

/// Deterministic hierarchical 2D scene graph with generational NodeIds.
#[derive(Clone, Debug)]
pub struct SceneTree2D {
    slots: Vec<NodeSlot>,
    free_indices: Vec<u32>,
    roots: Vec<NodeId>,
    live_count: usize,
}

impl Default for SceneTree2D {
    fn default() -> Self {
        Self::new()
    }
}

impl SceneTree2D {
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_indices: Vec::new(),
            roots: Vec::new(),
            live_count: 0,
        }
    }

    pub fn live_count(&self) -> usize {
        self.live_count
    }

    pub fn roots(&self) -> &[NodeId] {
        &self.roots
    }

    /// Spawn a node under `parent` (or as a root if `parent == None`).
    pub fn spawn(
        &mut self,
        name: impl Into<String>,
        parent: Option<NodeId>,
        local: Transform2D,
        kind: NodeKind2D,
    ) -> Result<NodeId, String> {
        if let Some(pid) = parent {
            if self.get(pid).is_none() {
                return Err(format!("parent node {:?} does not exist", pid));
            }
        }
        let id = if let Some(idx) = self.free_indices.pop() {
            let slot = &mut self.slots[idx as usize];
            slot.generation += 1;
            NodeId {
                index: idx,
                generation: slot.generation,
            }
        } else {
            let idx = self.slots.len() as u32;
            self.slots.push(NodeSlot {
                generation: 1,
                node: None,
            });
            NodeId {
                index: idx,
                generation: 1,
            }
        };

        let mut kind = kind;
        if let NodeKind2D::Timer2D {
            autostart,
            running,
            ..
        } = &mut kind
        {
            if *autostart {
                *running = true;
            }
        }

        let node = SceneNode2D {
            id,
            name: name.into(),
            parent,
            children: Vec::new(),
            local,
            world: local,
            dirty: true,
            z_index: 0,
            y_sort_enabled: false,
            visible: true,
            world_visible: true,
            modulate: [1.0, 1.0, 1.0, 1.0],
            elevation: 0.0,
            groups: BTreeSet::new(),
            kind,
            custom_props: BTreeMap::new(),
            ready_fired: false,
            queued_for_free: false,
        };
        self.slots[id.index as usize].node = Some(node);
        self.live_count += 1;

        if let Some(pid) = parent {
            if let Some(p) = self.get_mut(pid) {
                p.children.push(id);
            }
        } else {
            self.roots.push(id);
        }
        self.propagate_transforms();
        Ok(id)
    }

    pub fn get(&self, id: NodeId) -> Option<&SceneNode2D> {
        let slot = self.slots.get(id.index as usize)?;
        if slot.generation != id.generation {
            return None;
        }
        slot.node.as_ref()
    }

    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut SceneNode2D> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.generation != id.generation {
            return None;
        }
        slot.node.as_mut()
    }

    pub fn mark_dirty_recursive(&mut self, id: NodeId) {
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            if let Some(n) = self.get_mut(cur) {
                n.dirty = true;
                stack.extend(n.children.iter().copied());
            }
        }
    }

    /// Reparent `child` under `new_parent`, guarding against cycles.
    pub fn reparent(&mut self, child: NodeId, new_parent: Option<NodeId>) -> Result<(), String> {
        if self.get(child).is_none() {
            return Err("child node missing".into());
        }
        if let Some(np) = new_parent {
            if self.get(np).is_none() {
                return Err("new_parent missing".into());
            }
            let mut cursor = Some(np);
            while let Some(c) = cursor {
                if c == child {
                    return Err("reparent would introduce hierarchy cycle".into());
                }
                cursor = self.get(c).and_then(|n| n.parent);
            }
        }

        let old_parent = self.get(child).and_then(|n| n.parent);
        if let Some(op) = old_parent {
            if let Some(p) = self.get_mut(op) {
                p.children.retain(|&c| c != child);
            }
        } else {
            self.roots.retain(|&r| r != child);
        }

        if let Some(np) = new_parent {
            if let Some(p) = self.get_mut(np) {
                p.children.push(child);
            }
        } else {
            self.roots.push(child);
        }

        if let Some(ch) = self.get_mut(child) {
            ch.parent = new_parent;
        }
        self.mark_dirty_recursive(child);
        self.propagate_transforms();
        Ok(())
    }

    pub fn add_group(&mut self, id: NodeId, group: impl Into<String>) {
        if let Some(n) = self.get_mut(id) {
            n.groups.insert(group.into());
        }
    }

    pub fn nodes_in_group(&self, group: &str) -> Vec<NodeId> {
        let mut out = Vec::new();
        for id in self.iter_preorder() {
            if let Some(n) = self.get(id) {
                if !n.queued_for_free && n.groups.contains(group) {
                    out.push(id);
                }
            }
        }
        out
    }

    /// Resolve a node path such as `"farm/player"` or `"player"` relative to roots.
    pub fn find_by_path(&self, path: &str) -> Option<NodeId> {
        let trimmed = path.trim_matches('/');
        if trimmed.is_empty() {
            return None;
        }
        let mut parts = trimmed.split('/');
        let first = parts.next()?;
        let mut current = self
            .roots
            .iter()
            .copied()
            .find(|&id| self.get(id).is_some_and(|n| n.name == first))?;
        for seg in parts {
            let children = &self.get(current)?.children;
            current = children
                .iter()
                .copied()
                .find(|&cid| self.get(cid).is_some_and(|n| n.name == seg))?;
        }
        Some(current)
    }

    /// Pre-order traversal over all live nodes.
    pub fn iter_preorder(&self) -> Vec<NodeId> {
        let mut out = Vec::with_capacity(self.live_count);
        let mut stack: Vec<NodeId> = self.roots.iter().rev().copied().collect();
        while let Some(id) = stack.pop() {
            if let Some(n) = self.get(id) {
                out.push(id);
                for &ch in n.children.iter().rev() {
                    stack.push(ch);
                }
            }
        }
        out
    }

    /// Recompute world transforms and visibility down dirty subtrees.
    pub fn propagate_transforms(&mut self) {
        let order = self.iter_preorder();
        for id in order {
            let (parent, local, visible, dirty) = match self.get(id) {
                Some(n) => (n.parent, n.local, n.visible, n.dirty),
                None => continue,
            };
            let parent_state = parent.and_then(|pid| {
                self.get(pid)
                    .map(|p| (p.world, p.world_visible, p.dirty))
            });
            let needs_update = dirty || parent_state.is_some_and(|s| s.2);
            if !needs_update && self.get(id).is_some_and(|n| n.ready_fired) {
                continue;
            }
            let (world, world_visible) = match parent_state {
                Some((pw, pvis, _)) => (Transform2D::combine(pw, local), visible && pvis),
                None => (local, visible),
            };
            let child_ids = self.get(id).map(|n| n.children.clone()).unwrap_or_default();
            if let Some(n) = self.get_mut(id) {
                n.world = world;
                n.world_visible = world_visible;
                n.dirty = false;
            }
            for cid in child_ids {
                if let Some(ch) = self.get_mut(cid) {
                    ch.dirty = true;
                }
            }
        }
    }

    /// Mark a node and all descendants for safe end-of-frame removal.
    pub fn queue_free(&mut self, id: NodeId) {
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            if let Some(n) = self.get_mut(cur) {
                if !n.queued_for_free {
                    n.queued_for_free = true;
                }
                stack.extend(n.children.iter().copied());
            }
        }
    }

    /// Destroy all `queued_for_free` nodes and disconnect their signals cleanly.
    pub fn flush_freed(&mut self, bus: &mut SignalBus2D) -> usize {
        let mut victim_ids = Vec::new();
        for id in self.iter_preorder() {
            if self.get(id).is_some_and(|n| n.queued_for_free) {
                victim_ids.push(id);
            }
        }
        if victim_ids.is_empty() {
            return 0;
        }
        let victim_set: BTreeSet<NodeId> = victim_ids.iter().copied().collect();
        self.roots.retain(|id| !victim_set.contains(id));
        for id in self.iter_preorder() {
            if !victim_set.contains(&id) {
                if let Some(n) = self.get_mut(id) {
                    n.children.retain(|cid| !victim_set.contains(cid));
                }
            }
        }
        // Also strip Area2D overlap references to freed nodes
        for id in self.iter_preorder() {
            if !victim_set.contains(&id) {
                if let Some(n) = self.get_mut(id) {
                    if let NodeKind2D::Area2D { overlapping, .. } = &mut n.kind {
                        overlapping.retain(|oid| !victim_set.contains(oid));
                    }
                }
            }
        }
        for id in &victim_ids {
            bus.disconnect_node(*id);
            if let Some(slot) = self.slots.get_mut(id.index as usize) {
                if slot.generation == id.generation && slot.node.take().is_some() {
                    self.live_count -= 1;
                    self.free_indices.push(id.index);
                }
            }
        }
        victim_ids.len()
    }

    /// Instantiate a [`Prefab2D`] under `parent`, naming its root node `root_name`
    /// and applying `overrides`.
    pub fn instantiate_prefab(
        &mut self,
        prefab: &Prefab2D,
        root_name: Option<&str>,
        parent: Option<NodeId>,
        overrides: &[NodeOverride],
        bus: &mut SignalBus2D,
    ) -> Result<NodeId, String> {
        if prefab.nodes.is_empty() {
            return Err("prefab has no nodes".into());
        }
        let mut by_local_name: BTreeMap<String, NodeId> = BTreeMap::new();
        let mut root_id = NodeId::INVALID;
        let resolved_root_name = root_name.unwrap_or(&prefab.nodes[0].name);

        for (idx, ndoc) in prefab.nodes.iter().enumerate() {
            let resolved_parent = match &ndoc.parent {
                None => parent,
                Some(pname) => Some(
                    *by_local_name
                        .get(pname)
                        .ok_or_else(|| format!("prefab parent '{pname}' not yet spawned"))?,
                ),
            };
            let spawn_name = if idx == 0 {
                resolved_root_name.to_string()
            } else {
                ndoc.name.clone()
            };
            let nid = self.spawn(spawn_name, resolved_parent, ndoc.transform, ndoc.kind.clone())?;
            if let Some(n) = self.get_mut(nid) {
                n.z_index = ndoc.z_index;
                n.y_sort_enabled = ndoc.y_sort_enabled;
                n.visible = ndoc.visible;
                n.modulate = ndoc.modulate;
                n.elevation = ndoc.elevation;
                n.custom_props = ndoc.custom_props.clone();
                for g in &ndoc.groups {
                    n.groups.insert(g.clone());
                }
            }
            if idx == 0 {
                root_id = nid;
            }
            by_local_name.insert(ndoc.name.clone(), nid);
        }

        // Apply overrides keyed by prefab-local path ("" or root name maps to root_id)
        for ov in overrides {
            let target_id = if ov.target_path.is_empty()
                || ov.target_path == "."
                || ov.target_path == prefab.nodes[0].name
            {
                Some(root_id)
            } else {
                let leaf = ov.target_path.rsplit('/').next().unwrap_or(&ov.target_path);
                by_local_name.get(leaf).copied()
            };
            let Some(tid) = target_id else {
                return Err(format!("override target '{}' not found in prefab", ov.target_path));
            };
            if let Some(n) = self.get_mut(tid) {
                if let Some(p) = ov.position {
                    n.local.position = p;
                }
                if let Some(r) = ov.rotation {
                    n.local.rotation = r;
                }
                if let Some(s) = ov.scale {
                    n.local.scale = s;
                }
                if let Some(v) = ov.visible {
                    n.visible = v;
                }
                if let Some(m) = ov.modulate {
                    n.modulate = m;
                }
                for (k, val) in &ov.custom_props {
                    n.custom_props.insert(k.clone(), *val);
                }
                n.dirty = true;
            }
        }

        for conn in &prefab.connections {
            let src = *by_local_name
                .get(&conn.source)
                .ok_or_else(|| format!("prefab conn source '{}' missing", conn.source))?;
            let dst = *by_local_name
                .get(&conn.target)
                .ok_or_else(|| format!("prefab conn target '{}' missing", conn.target))?;
            bus.connect(src, &conn.signal, dst, &conn.handler, conn.one_shot);
        }
        self.propagate_transforms();
        Ok(root_id)
    }

    /// Load a complete [`SceneDoc2D`], resolving any prefab references via `prefab_loader`.
    pub fn load_scene_doc<F>(
        &mut self,
        doc: &SceneDoc2D,
        mut prefab_loader: F,
        bus: &mut SignalBus2D,
    ) -> Result<(), String>
    where
        F: FnMut(&str) -> Result<Prefab2D, String>,
    {
        for ndoc in &doc.nodes {
            let parent = match &ndoc.parent {
                None => None,
                Some(ppath) => Some(
                    self.find_by_path(ppath)
                        .ok_or_else(|| format!("scene parent '{ppath}' not found"))?,
                ),
            };
            let nid = self.spawn(&ndoc.name, parent, ndoc.transform, ndoc.kind.clone())?;
            if let Some(n) = self.get_mut(nid) {
                n.z_index = ndoc.z_index;
                n.y_sort_enabled = ndoc.y_sort_enabled;
                n.visible = ndoc.visible;
                n.modulate = ndoc.modulate;
                n.elevation = ndoc.elevation;
                n.custom_props = ndoc.custom_props.clone();
                for g in &ndoc.groups {
                    n.groups.insert(g.clone());
                }
            }
        }

        for inst in &doc.instances {
            let pf = prefab_loader(&inst.prefab)?;
            let parent = match &inst.parent {
                None => None,
                Some(ppath) => Some(
                    self.find_by_path(ppath)
                        .ok_or_else(|| format!("instance parent '{ppath}' not found"))?,
                ),
            };
            self.instantiate_prefab(&pf, Some(&inst.name), parent, &inst.overrides, bus)?;
        }

        for conn in &doc.connections {
            let src = self
                .find_by_path(&conn.source)
                .ok_or_else(|| format!("scene conn source '{}' missing", conn.source))?;
            let dst = self
                .find_by_path(&conn.target)
                .ok_or_else(|| format!("scene conn target '{}' missing", conn.target))?;
            bus.connect(src, &conn.signal, dst, &conn.handler, conn.one_shot);
        }
        self.propagate_transforms();
        Ok(())
    }

    /// Advance lifecycle signals (`ready`, `Timer2D::timeout`, `Area2D` enter/exit),
    /// propagate transforms, and flush queued removals.
    pub fn step(&mut self, dt: f32, bus: &mut SignalBus2D) {
        self.propagate_transforms();
        let order = self.iter_preorder();

        // 1. Fire first-tick `ready` signals deterministically
        for id in &order {
            if let Some(n) = self.get_mut(*id) {
                if !n.queued_for_free && !n.ready_fired {
                    n.ready_fired = true;
                    bus.emit(*id, "ready", SignalPayload::Node(*id));
                }
            }
        }

        // 2. Step Timer2D nodes
        if dt > 0.0 {
            for id in &order {
                let mut timed_out = false;
                if let Some(n) = self.get_mut(*id) {
                    if !n.queued_for_free {
                        if let NodeKind2D::Timer2D {
                            wait_time,
                            elapsed,
                            one_shot,
                            running,
                            ..
                        } = &mut n.kind
                        {
                            if *running {
                                *elapsed += dt;
                                let wt = wait_time.max(1e-5);
                                if *elapsed >= wt {
                                    timed_out = true;
                                    if *one_shot {
                                        *elapsed = wt;
                                        *running = false;
                                    } else {
                                        *elapsed %= wt;
                                    }
                                }
                            }
                        }
                    }
                }
                if timed_out {
                    bus.emit(*id, "timeout", SignalPayload::Node(*id));
                }
            }
        }

        // 3. Deterministic AABB Area2D overlap enter/exit
        let mut areas: Vec<(NodeId, [f32; 2], [f32; 2], bool, bool)> = Vec::new();
        for id in &order {
            if let Some(n) = self.get(*id) {
                if n.queued_for_free || !n.world_visible {
                    continue;
                }
                if let NodeKind2D::Area2D {
                    half_extents,
                    monitoring,
                    monitorable,
                    ..
                } = n.kind
                {
                    let hs = [
                        (half_extents[0] * n.world.scale[0].abs()).max(1e-4),
                        (half_extents[1] * n.world.scale[1].abs()).max(1e-4),
                    ];
                    areas.push((*id, n.world.position, hs, monitoring, monitorable));
                }
            }
        }

        for i in 0..areas.len() {
            let (aid, apos, ahs, monitoring, _) = areas[i];
            if !monitoring {
                continue;
            }
            let mut next_overlaps = BTreeSet::new();
            for j in 0..areas.len() {
                if i == j {
                    continue;
                }
                let (bid, bpos, bhs, _, b_monitorable) = areas[j];
                if !b_monitorable {
                    continue;
                }
                let overlap_x = (apos[0] - bpos[0]).abs() <= (ahs[0] + bhs[0]);
                let overlap_y = (apos[1] - bpos[1]).abs() <= (ahs[1] + bhs[1]);
                if overlap_x && overlap_y {
                    next_overlaps.insert(bid);
                }
            }
            let (entered, exited) = if let Some(n) = self.get_mut(aid) {
                if let NodeKind2D::Area2D { overlapping, .. } = &mut n.kind {
                    let entered: Vec<NodeId> =
                        next_overlaps.difference(overlapping).copied().collect();
                    let exited: Vec<NodeId> =
                        overlapping.difference(&next_overlaps).copied().collect();
                    *overlapping = next_overlaps;
                    (entered, exited)
                } else {
                    (Vec::new(), Vec::new())
                }
            } else {
                (Vec::new(), Vec::new())
            };
            for oid in entered {
                bus.emit(aid, "area_entered", SignalPayload::Node(oid));
            }
            for oid in exited {
                bus.emit(aid, "area_exited", SignalPayload::Node(oid));
            }
        }

        self.propagate_transforms();
        self.flush_freed(bus);
    }

    /// Evaluates screen visibility for `VisibleOnScreenNotifier2D` / `VisibleOnScreenEnabler2D`
    /// nodes against `cam_rect = [left, top, width, height]`, emitting `"screen_entered"` and
    /// `"screen_exited"` signals and returning `(entered_count, exited_count)`.
    pub fn update_visibility_notifiers(
        &mut self,
        cam_rect: [f32; 4],
        bus: &mut SignalBus2D,
    ) -> (usize, usize) {
        self.propagate_transforms();
        let cam_l = cam_rect[0];
        let cam_t = cam_rect[1];
        let cam_r = cam_l + cam_rect[2].max(0.0);
        let cam_b = cam_t + cam_rect[3].max(0.0);
        let order = self.iter_preorder();
        let mut entered = Vec::new();
        let mut exited = Vec::new();
        for id in order {
            let Some(n) = self.get_mut(id) else {
                continue;
            };
            if n.queued_for_free {
                continue;
            }
            let pos = n.world.position;
            let scale = n.world.scale;
            match &mut n.kind {
                NodeKind2D::VisibleOnScreenNotifier2D {
                    half_extents,
                    on_screen,
                }
                | NodeKind2D::VisibleOnScreenEnabler2D {
                    half_extents,
                    on_screen,
                    ..
                } => {
                    let hx = (half_extents[0] * scale[0].abs()).max(1e-4);
                    let hy = (half_extents[1] * scale[1].abs()).max(1e-4);
                    let visible_now = pos[0] + hx >= cam_l
                        && pos[0] - hx <= cam_r
                        && pos[1] + hy >= cam_t
                        && pos[1] - hy <= cam_b;
                    if visible_now && !*on_screen {
                        *on_screen = true;
                        entered.push(id);
                    } else if !visible_now && *on_screen {
                        *on_screen = false;
                        exited.push(id);
                    }
                }
                _ => {}
            }
        }
        let counts = (entered.len(), exited.len());
        for id in entered {
            bus.emit(id, "screen_entered", SignalPayload::Node(id));
        }
        for id in exited {
            bus.emit(id, "screen_exited", SignalPayload::Node(id));
        }
        counts
    }

    pub fn is_node_paused_by_enabler(&self, id: NodeId) -> bool {
        let Some(n) = self.get(id) else {
            return false;
        };
        match n.kind {
            NodeKind2D::VisibleOnScreenEnabler2D {
                on_screen,
                pause_when_offscreen,
                ..
            } => pause_when_offscreen && !on_screen,
            _ => false,
        }
    }

    /// Propagates world transforms from every [`NodeKind2D::RemoteTransform2D`] to its target node.
    pub fn sync_remote_transforms(&mut self) -> usize {
        self.propagate_transforms();
        let order = self.iter_preorder();
        let mut updates = Vec::new();
        for id in order {
            let Some(n) = self.get(id) else {
                continue;
            };
            if let NodeKind2D::RemoteTransform2D {
                target: Some(tid),
                update_pos,
                update_rot,
                update_scale,
            } = n.kind
            {
                updates.push((tid, n.world, update_pos, update_rot, update_scale));
            }
        }
        let mut applied = 0usize;
        for (tid, w, up_p, up_r, up_s) in updates {
            if let Some(target) = self.get_mut(tid) {
                if up_p {
                    target.local.position = w.position;
                    target.world.position = w.position;
                }
                if up_r {
                    target.local.rotation = w.rotation;
                    target.world.rotation = w.rotation;
                }
                if up_s {
                    target.local.scale = w.scale;
                    target.world.scale = w.scale;
                }
                target.dirty = true;
                applied += 1;
            }
        }
        if applied > 0 {
            self.propagate_transforms();
        }
        applied
    }
}
