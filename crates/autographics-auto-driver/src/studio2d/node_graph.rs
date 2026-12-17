//! Universal 4-domain 2D Node Graph model, topological layout, validation & WGSL compiler
//! for `AGE Studio 8.0` (`Phase 14`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use agp::gameplay2d::{
    DialogueGraph2d, DialogueGraphChoice, DialogueGraphNode, PortraitEmotion, QuestDagDef,
    QuestStageDef,
};
use serde::{Deserialize, Serialize};

/// Supported editing domains hosted on the unified Studio 8.0 Node Graph canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeGraphDomain {
    #[default]
    Dialogue,
    QuestDag,
    AnimStateMachine,
    VisualShader,
}

impl NodeGraphDomain {
    pub const ALL: [NodeGraphDomain; 4] = [
        NodeGraphDomain::Dialogue,
        NodeGraphDomain::QuestDag,
        NodeGraphDomain::AnimStateMachine,
        NodeGraphDomain::VisualShader,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dialogue => "Dialogue",
            Self::QuestDag => "QuestDag",
            Self::AnimStateMachine => "AnimStateMachine",
            Self::VisualShader => "VisualShader",
        }
    }

    pub fn parse_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "dialogue" => Some(Self::Dialogue),
            "quest" | "quest_dag" | "questdag" => Some(Self::QuestDag),
            "anim" | "anim_sm" | "anim_state_machine" | "animstatemachine" => {
                Some(Self::AnimStateMachine)
            }
            "shader" | "visual_shader" | "visualshader" => Some(Self::VisualShader),
            _ => None,
        }
    }
}

impl fmt::Display for NodeGraphDomain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortDirection {
    Input,
    Output,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortDataType {
    #[default]
    Flow,
    Float,
    Vec2,
    Vec4,
    Color,
    Texture2D,
    Bool,
    String,
}

impl PortDataType {
    pub fn can_connect(self, target: Self) -> bool {
        if self == target {
            return true;
        }
        matches!(
            (self, target),
            (Self::Color, Self::Vec4)
                | (Self::Vec4, Self::Color)
                | (Self::Float, Self::Vec2)
                | (Self::Float, Self::Vec4)
                | (Self::Float, Self::Color)
        )
    }

    pub fn badge_color(self) -> [f32; 4] {
        match self {
            Self::Flow => [0.95, 0.96, 0.98, 1.0],
            Self::Float => [0.42, 0.88, 1.0, 1.0],
            Self::Vec2 => [0.46, 0.92, 0.62, 1.0],
            Self::Vec4 | Self::Color => [1.0, 0.78, 0.30, 1.0],
            Self::Texture2D => [0.94, 0.44, 0.78, 1.0],
            Self::Bool => [0.96, 0.42, 0.38, 1.0],
            Self::String => [0.78, 0.62, 1.0, 1.0],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphPort {
    pub id: String,
    pub label: String,
    pub direction: PortDirection,
    #[serde(default)]
    pub data_type: PortDataType,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GraphNode2d {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub pos: [f32; 2],
    #[serde(default)]
    pub size: [f32; 2],
    #[serde(default)]
    pub color: [f32; 4],
    #[serde(default)]
    pub inputs: Vec<GraphPort>,
    #[serde(default)]
    pub outputs: Vec<GraphPort>,
    #[serde(default)]
    pub params: BTreeMap<String, String>,
}

impl GraphNode2d {
    pub fn world_size(&self) -> [f32; 2] {
        let w = if self.size[0] > 0.2 { self.size[0] } else { 2.4 };
        let h = if self.size[1] > 0.2 { self.size[1] } else { 1.4 };
        [w, h]
    }

    pub fn port_world_pos(&self, port_id: &str, dir: PortDirection) -> Option<[f32; 2]> {
        let [w, h] = self.world_size();
        let list = match dir {
            PortDirection::Input => &self.inputs,
            PortDirection::Output => &self.outputs,
        };
        let idx = list.iter().position(|p| p.id == port_id)?;
        let count = list.len().max(1);
        let frac = (idx as f32 + 1.0) / (count as f32 + 1.0);
        let x = match dir {
            PortDirection::Input => self.pos[0],
            PortDirection::Output => self.pos[0] + w,
        };
        let y = self.pos[1] + 0.32 + frac * (h - 0.36);
        Some([x, y])
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdge2d {
    pub id: String,
    pub from_node: String,
    pub from_port: String,
    pub to_node: String,
    pub to_port: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct GraphSnapshot {
    nodes: BTreeMap<String, GraphNode2d>,
    edges: Vec<GraphEdge2d>,
    selected_node: Option<String>,
}

/// Interactive universal 2D Node Graph model with undo/redo, cycle detection, layout & codegen.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NodeGraph2d {
    pub id: String,
    pub domain: NodeGraphDomain,
    pub nodes: BTreeMap<String, GraphNode2d>,
    pub edges: Vec<GraphEdge2d>,
    pub pan: [f32; 2],
    pub zoom: f32,
    pub selected_node: Option<String>,
    pub selected_edge: Option<String>,
    #[serde(skip)]
    pub wiring_from: Option<(String, String)>,
    #[serde(skip)]
    undo_stack: Vec<GraphSnapshot>,
    #[serde(skip)]
    redo_stack: Vec<GraphSnapshot>,
}

impl Default for NodeGraph2d {
    fn default() -> Self {
        Self::new("default_graph", NodeGraphDomain::Dialogue)
    }
}

impl NodeGraph2d {
    pub fn new(id: impl Into<String>, domain: NodeGraphDomain) -> Self {
        Self {
            id: id.into(),
            domain,
            nodes: BTreeMap::new(),
            edges: Vec::new(),
            pan: [0.0, 0.0],
            zoom: 1.0,
            selected_node: None,
            selected_edge: None,
            wiring_from: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    fn snapshot(&self) -> GraphSnapshot {
        GraphSnapshot {
            nodes: self.nodes.clone(),
            edges: self.edges.clone(),
            selected_node: self.selected_node.clone(),
        }
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.snapshot());
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(self.snapshot());
        self.nodes = prev.nodes;
        self.edges = prev.edges;
        self.selected_node = prev.selected_node;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(self.snapshot());
        self.nodes = next.nodes;
        self.edges = next.edges;
        self.selected_node = next.selected_node;
        true
    }

    pub fn add_node(&mut self, mut node: GraphNode2d) -> String {
        self.push_undo();
        if node.size[0] <= 0.1 || node.size[1] <= 0.1 {
            node.size = [2.4, 1.4];
        }
        if node.color[3] <= 0.01 {
            node.color = domain_node_color(self.domain, &node.kind);
        }
        let id = node.id.clone();
        self.nodes.insert(id.clone(), node);
        self.selected_node = Some(id.clone());
        id
    }

    pub fn remove_node(&mut self, id: &str) -> bool {
        if !self.nodes.contains_key(id) {
            return false;
        }
        self.push_undo();
        self.nodes.remove(id);
        self.edges
            .retain(|e| e.from_node != id && e.to_node != id);
        if self.selected_node.as_deref() == Some(id) {
            self.selected_node = self.nodes.keys().next().cloned();
        }
        true
    }

    pub fn move_node(&mut self, id: &str, pos: [f32; 2]) -> Result<(), String> {
        let node = self
            .nodes
            .get_mut(id)
            .ok_or_else(|| format!("node_graph: node '{id}' not found"))?;
        node.pos = pos;
        Ok(())
    }

    pub fn set_param(&mut self, node_id: &str, key: &str, value: &str) -> Result<(), String> {
        self.push_undo();
        let node = self
            .nodes
            .get_mut(node_id)
            .ok_or_else(|| format!("node_graph: node '{node_id}' not found"))?;
        node.params.insert(key.to_string(), value.to_string());
        if key == "title" {
            node.title = value.to_string();
        }
        Ok(())
    }

    pub fn connect(
        &mut self,
        from_node: &str,
        from_port: &str,
        to_node: &str,
        to_port: &str,
        label: &str,
    ) -> Result<String, String> {
        if from_node == to_node {
            return Err("node_graph: self-loop connection rejected".into());
        }
        let src = self
            .nodes
            .get(from_node)
            .ok_or_else(|| format!("node_graph: source node '{from_node}' not found"))?;
        let dst = self
            .nodes
            .get(to_node)
            .ok_or_else(|| format!("node_graph: target node '{to_node}' not found"))?;

        let out_p = src
            .outputs
            .iter()
            .find(|p| p.id == from_port)
            .ok_or_else(|| format!("node_graph: output port '{from_node}.{from_port}' not found"))?;
        let in_p = dst
            .inputs
            .iter()
            .find(|p| p.id == to_port)
            .ok_or_else(|| format!("node_graph: input port '{to_node}.{to_port}' not found"))?;

        if !out_p.data_type.can_connect(in_p.data_type) {
            return Err(format!(
                "node_graph: incompatible port types {:?} -> {:?}",
                out_p.data_type, in_p.data_type
            ));
        }
        if matches!(
            self.domain,
            NodeGraphDomain::QuestDag | NodeGraphDomain::VisualShader
        ) && self.would_create_cycle(from_node, to_node)
        {
            return Err(format!(
                "node_graph({:?}): connection '{from_node}' -> '{to_node}' creates a cycle",
                self.domain
            ));
        }

        if let Some(existing) = self.edges.iter().find(|e| {
            e.from_node == from_node
                && e.from_port == from_port
                && e.to_node == to_node
                && e.to_port == to_port
        }) {
            return Ok(existing.id.clone());
        }

        self.push_undo();
        if matches!(self.domain, NodeGraphDomain::VisualShader) {
            // Single driver per shader input port.
            self.edges
                .retain(|e| !(e.to_node == to_node && e.to_port == to_port));
        }
        let edge_id = format!("e_{}_{}_{}_{}", from_node, from_port, to_node, to_port);
        self.edges.push(GraphEdge2d {
            id: edge_id.clone(),
            from_node: from_node.to_string(),
            from_port: from_port.to_string(),
            to_node: to_node.to_string(),
            to_port: to_port.to_string(),
            label: label.to_string(),
        });
        Ok(edge_id)
    }

    pub fn disconnect(&mut self, edge_id: &str) -> bool {
        if !self.edges.iter().any(|e| e.id == edge_id) {
            return false;
        }
        self.push_undo();
        self.edges.retain(|e| e.id != edge_id);
        true
    }

    fn would_create_cycle(&self, from_node: &str, to_node: &str) -> bool {
        let mut stack = vec![to_node];
        let mut visited = BTreeSet::new();
        while let Some(cur) = stack.pop() {
            if cur == from_node {
                return true;
            }
            if visited.insert(cur) {
                for e in &self.edges {
                    if e.from_node == cur {
                        stack.push(e.to_node.as_str());
                    }
                }
            }
        }
        false
    }

    pub fn pick_node_at(&self, world_pos: [f32; 2]) -> Option<String> {
        for (id, n) in self.nodes.iter().rev() {
            let [w, h] = n.world_size();
            if world_pos[0] >= n.pos[0]
                && world_pos[0] <= n.pos[0] + w
                && world_pos[1] >= n.pos[1]
                && world_pos[1] <= n.pos[1] + h
            {
                return Some(id.clone());
            }
        }
        None
    }

    pub fn pick_port_at(
        &self,
        world_pos: [f32; 2],
        radius: f32,
    ) -> Option<(String, String, PortDirection)> {
        let r2 = radius * radius;
        for (id, n) in &self.nodes {
            for p in &n.outputs {
                if let Some([px, py]) = n.port_world_pos(&p.id, PortDirection::Output) {
                    let dx = world_pos[0] - px;
                    let dy = world_pos[1] - py;
                    if dx * dx + dy * dy <= r2 {
                        return Some((id.clone(), p.id.clone(), PortDirection::Output));
                    }
                }
            }
            for p in &n.inputs {
                if let Some([px, py]) = n.port_world_pos(&p.id, PortDirection::Input) {
                    let dx = world_pos[0] - px;
                    let dy = world_pos[1] - py;
                    if dx * dx + dy * dy <= r2 {
                        return Some((id.clone(), p.id.clone(), PortDirection::Input));
                    }
                }
            }
        }
        None
    }

    /// Topological layered auto-layout assigning readable left-to-right columns.
    pub fn auto_layout(&mut self) {
        if self.nodes.is_empty() {
            return;
        }
        self.push_undo();
        let ids: Vec<String> = self.nodes.keys().cloned().collect();
        let mut in_deg: BTreeMap<String, usize> = ids.iter().map(|id| (id.clone(), 0)).collect();
        for e in &self.edges {
            if let Some(d) = in_deg.get_mut(&e.to_node) {
                *d += 1;
            }
        }
        let mut layer: BTreeMap<String, usize> = ids.iter().map(|id| (id.clone(), 0)).collect();
        let mut q: VecDeque<String> = in_deg
            .iter()
            .filter_map(|(id, d)| if *d == 0 { Some(id.clone()) } else { None })
            .collect();
        if q.is_empty() {
            if let Some(first) = ids.first() {
                q.push_back(first.clone());
            }
        }
        let mut seen = BTreeSet::new();
        while let Some(cur) = q.pop_front() {
            if !seen.insert(cur.clone()) {
                continue;
            }
            let cur_l = *layer.get(&cur).unwrap_or(&0);
            for e in &self.edges {
                if e.from_node == cur {
                    let next_l = cur_l + 1;
                    let entry = layer.entry(e.to_node.clone()).or_insert(0);
                    if next_l > *entry {
                        *entry = next_l;
                    }
                    if let Some(d) = in_deg.get_mut(&e.to_node) {
                        *d = d.saturating_sub(1);
                        if *d == 0 {
                            q.push_back(e.to_node.clone());
                        }
                    }
                }
            }
        }
        let mut per_col: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for id in ids {
            let col = *layer.get(&id).unwrap_or(&0);
            per_col.entry(col).or_default().push(id);
        }
        for (col, list) in per_col {
            for (row_idx, id) in list.into_iter().enumerate() {
                if let Some(node) = self.nodes.get_mut(&id) {
                    node.pos = [1.2 + col as f32 * 3.3, 1.2 + row_idx as f32 * 2.1];
                }
            }
        }
    }

    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        if self.nodes.is_empty() {
            issues.push(format!("node_graph '{}' has no nodes", self.id));
            return issues;
        }
        for e in &self.edges {
            if !self.nodes.contains_key(&e.from_node) {
                issues.push(format!("edge '{}' missing from_node '{}'", e.id, e.from_node));
            }
            if !self.nodes.contains_key(&e.to_node) {
                issues.push(format!("edge '{}' missing to_node '{}'", e.id, e.to_node));
            }
        }
        match self.domain {
            NodeGraphDomain::QuestDag => {
                if let Some(first) = self.nodes.keys().next() {
                    if self.has_any_cycle() {
                        issues.push(format!("quest graph '{}' contains cycle near '{}'", self.id, first));
                    }
                }
            }
            NodeGraphDomain::VisualShader => {
                if let Err(errs) = self.compile_visual_shader_wgsl() {
                    issues.extend(errs);
                }
            }
            NodeGraphDomain::Dialogue | NodeGraphDomain::AnimStateMachine => {}
        }
        issues
    }

    fn has_any_cycle(&self) -> bool {
        let mut state: BTreeMap<&str, u8> = BTreeMap::new();
        fn dfs<'a>(
            cur: &'a str,
            edges: &'a [GraphEdge2d],
            state: &mut BTreeMap<&'a str, u8>,
        ) -> bool {
            state.insert(cur, 1);
            for e in edges {
                if e.from_node == cur {
                    let s = state.get(e.to_node.as_str()).copied().unwrap_or(0);
                    if s == 1 {
                        return true;
                    }
                    if s == 0 && dfs(e.to_node.as_str(), edges, state) {
                        return true;
                    }
                }
            }
            state.insert(cur, 2);
            false
        }
        for id in self.nodes.keys() {
            if state.get(id.as_str()).copied().unwrap_or(0) == 0
                && dfs(id.as_str(), &self.edges, &mut state)
            {
                return true;
            }
        }
        false
    }

    /// Converts an existing `DialogueGraph2d` into an interactive Studio 8.0 Node Graph.
    pub fn from_dialogue_graph(src: &DialogueGraph2d) -> Self {
        let mut g = Self::new(&src.id, NodeGraphDomain::Dialogue);
        let mut idx = 0usize;
        for (nid, dn) in &src.nodes {
            let mut outputs = vec![GraphPort {
                id: "next".into(),
                label: "Next".into(),
                direction: PortDirection::Output,
                data_type: PortDataType::Flow,
            }];
            for (ci, ch) in dn.choices.iter().enumerate() {
                outputs.push(GraphPort {
                    id: format!("choice_{ci}"),
                    label: ch.label.clone(),
                    direction: PortDirection::Output,
                    data_type: PortDataType::Flow,
                });
            }
            let pos = if dn.pos_hint[0].abs() > 1e-3 || dn.pos_hint[1].abs() > 1e-3 {
                dn.pos_hint
            } else {
                [1.2 + (idx % 4) as f32 * 3.2, 1.2 + (idx / 4) as f32 * 2.1]
            };
            idx += 1;
            let mut params = BTreeMap::new();
            params.insert("speaker".into(), dn.speaker.clone());
            params.insert("text".into(), dn.text.clone());
            g.nodes.insert(
                nid.clone(),
                GraphNode2d {
                    id: nid.clone(),
                    kind: "dialogue_line".into(),
                    title: format!("{}: {}", dn.speaker, nid),
                    pos,
                    size: [2.5, 1.45],
                    color: domain_node_color(NodeGraphDomain::Dialogue, "dialogue_line"),
                    inputs: vec![GraphPort {
                        id: "in".into(),
                        label: "In".into(),
                        direction: PortDirection::Input,
                        data_type: PortDataType::Flow,
                    }],
                    outputs,
                    params,
                },
            );
        }
        for (nid, dn) in &src.nodes {
            if let Some(next_id) = &dn.next_node {
                if g.nodes.contains_key(next_id) {
                    let _ = g.connect(nid, "next", next_id, "in", "next");
                }
            }
            for (ci, ch) in dn.choices.iter().enumerate() {
                if let Some(next_id) = &ch.next_node {
                    if g.nodes.contains_key(next_id) {
                        let pid = format!("choice_{ci}");
                        let _ = g.connect(nid, &pid, next_id, "in", &ch.label);
                    }
                }
            }
        }
        g.undo_stack.clear();
        g.selected_node = g.nodes.keys().next().cloned();
        g
    }

    pub fn apply_to_dialogue_graph(&self, dst: &mut DialogueGraph2d) {
        for (id, gn) in &self.nodes {
            let speaker = gn
                .params
                .get("speaker")
                .cloned()
                .unwrap_or_else(|| gn.title.clone());
            let text = gn
                .params
                .get("text")
                .cloned()
                .unwrap_or_else(|| "...".into());
            let entry = dst.nodes.entry(id.clone()).or_insert_with(|| DialogueGraphNode {
                id: id.clone(),
                speaker: speaker.clone(),
                portrait_atlas: None,
                portrait_rect: None,
                emotion: PortraitEmotion::Neutral,
                text: text.clone(),
                voice_clip: None,
                camera_focus: None,
                camera_zoom: None,
                choices: Vec::new(),
                next_node: None,
                pos_hint: gn.pos,
            });
            entry.speaker = speaker;
            entry.text = text;
            entry.pos_hint = gn.pos;
            entry.next_node = self
                .edges
                .iter()
                .find(|e| e.from_node == *id && e.from_port == "next")
                .map(|e| e.to_node.clone());
            let mut choice_edges: Vec<&GraphEdge2d> = self
                .edges
                .iter()
                .filter(|e| e.from_node == *id && e.from_port.starts_with("choice_"))
                .collect();
            choice_edges.sort_by(|a, b| a.from_port.cmp(&b.from_port));
            if !choice_edges.is_empty() {
                entry.choices = choice_edges
                    .into_iter()
                    .map(|e| DialogueGraphChoice {
                        label: if e.label.is_empty() {
                            e.from_port.clone()
                        } else {
                            e.label.clone()
                        },
                        next_node: Some(e.to_node.clone()),
                        condition: None,
                        effects: Vec::new(),
                    })
                    .collect();
            }
        }
        if dst.entry_node.is_empty() {
            if let Some(first) = self.nodes.keys().next() {
                dst.entry_node = first.clone();
            }
        }
    }

    pub fn from_quest_dag(src: &QuestDagDef) -> Self {
        let mut g = Self::new(&src.id, NodeGraphDomain::QuestDag);
        for (idx, (sid, st)) in src.stages.iter().enumerate() {
            let mut params = BTreeMap::new();
            params.insert("title".into(), st.title.clone());
            params.insert("reward_gold".into(), st.reward_gold.to_string());
            g.nodes.insert(
                sid.clone(),
                GraphNode2d {
                    id: sid.clone(),
                    kind: if st.is_terminal { "quest_end" } else { "quest_stage" }.into(),
                    title: st.title.clone(),
                    pos: [1.2 + idx as f32 * 3.1, 1.8],
                    size: [2.5, 1.35],
                    color: domain_node_color(NodeGraphDomain::QuestDag, "quest_stage"),
                    inputs: vec![GraphPort {
                        id: "in".into(),
                        label: "Prereq".into(),
                        direction: PortDirection::Input,
                        data_type: PortDataType::Flow,
                    }],
                    outputs: vec![GraphPort {
                        id: "next".into(),
                        label: "Next".into(),
                        direction: PortDirection::Output,
                        data_type: PortDataType::Flow,
                    }],
                    params,
                },
            );
        }
        for (sid, st) in &src.stages {
            if let Some(next_id) = &st.next_stage {
                let _ = g.connect(sid, "next", next_id, "in", "advance");
            }
            for br in &st.branches {
                let label = format!("{}={}", br.flag_key, br.flag_value);
                let _ = g.connect(sid, "next", &br.target_stage, "in", &label);
            }
        }
        g.undo_stack.clear();
        g.selected_node = g.nodes.keys().next().cloned();
        g
    }

    pub fn apply_to_quest_dag(&self, dst: &mut QuestDagDef) {
        for (id, gn) in &self.nodes {
            let st = dst.stages.entry(id.clone()).or_insert_with(|| QuestStageDef {
                id: id.clone(),
                title: gn.title.clone(),
                description: String::new(),
                objectives: Vec::new(),
                next_stage: None,
                branches: Vec::new(),
                is_terminal: false,
                reward_gold: 0,
                reward_items: Vec::new(),
                waypoint_zone: None,
                waypoint_pos: None,
            });
            st.title = gn.title.clone();
            st.next_stage = self
                .edges
                .iter()
                .find(|e| e.from_node == *id)
                .map(|e| e.to_node.clone());
        }
        if dst.entry_stage.is_empty() {
            if let Some(first) = self.nodes.keys().next() {
                dst.entry_stage = first.clone();
            }
        }
    }

    pub fn default_anim_state_machine() -> Self {
        let mut g = Self::new("hero_anim_sm", NodeGraphDomain::AnimStateMachine);
        for (id, title, pos, clip) in [
            ("idle", "Idle", [1.0, 2.2], "idle_loop"),
            ("walk", "Walk", [4.2, 1.2], "walk_4dir"),
            ("attack", "Attack", [7.4, 2.2], "slash_combo"),
            ("parry", "Parry", [4.2, 3.6], "guard_parry"),
        ] {
            let mut params = BTreeMap::new();
            params.insert("clip".into(), clip.into());
            params.insert("speed".into(), "1.0".into());
            g.nodes.insert(
                id.into(),
                GraphNode2d {
                    id: id.into(),
                    kind: "anim_state".into(),
                    title: title.into(),
                    pos,
                    size: [2.2, 1.25],
                    color: domain_node_color(NodeGraphDomain::AnimStateMachine, "anim_state"),
                    inputs: vec![GraphPort {
                        id: "enter".into(),
                        label: "Enter".into(),
                        direction: PortDirection::Input,
                        data_type: PortDataType::Flow,
                    }],
                    outputs: vec![GraphPort {
                        id: "exit".into(),
                        label: "Exit".into(),
                        direction: PortDirection::Output,
                        data_type: PortDataType::Flow,
                    }],
                    params,
                },
            );
        }
        let _ = g.connect("idle", "exit", "walk", "enter", "speed > 0.1");
        let _ = g.connect("walk", "exit", "attack", "enter", "atk_pressed");
        let _ = g.connect("idle", "exit", "parry", "enter", "guard_pressed");
        let _ = g.connect("attack", "exit", "idle", "enter", "clip_done");
        g.undo_stack.clear();
        g.selected_node = Some("idle".into());
        g
    }

    pub fn to_anim_state_machine_json(&self) -> Result<String, String> {
        let states: Vec<serde_json::Value> = self
            .nodes
            .values()
            .map(|n| {
                serde_json::json!({
                    "id": n.id,
                    "title": n.title,
                    "clip": n.params.get("clip").cloned().unwrap_or_else(|| n.id.clone()),
                    "speed": n.params.get("speed").and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0),
                    "pos": n.pos,
                })
            })
            .collect();
        let transitions: Vec<serde_json::Value> = self
            .edges
            .iter()
            .map(|e| {
                serde_json::json!({
                    "from": e.from_node,
                    "to": e.to_node,
                    "condition": e.label,
                })
            })
            .collect();
        serde_json::to_string_pretty(&serde_json::json!({
            "schema": "age.anim_state_machine/1",
            "id": self.id,
            "states": states,
            "transitions": transitions,
        }))
        .map_err(|e| format!("anim_sm json: {e}"))
    }

    pub fn default_visual_shader() -> Self {
        let mut g = Self::new("canvas_glow_shader", NodeGraphDomain::VisualShader);
        let mk_node = |id: &str,
                       kind: &str,
                       title: &str,
                       pos: [f32; 2],
                       inputs: Vec<(&str, PortDataType)>,
                       outputs: Vec<(&str, PortDataType)>,
                       params: &[(&str, &str)]| GraphNode2d {
            id: id.into(),
            kind: kind.into(),
            title: title.into(),
            pos,
            size: [2.35, 1.35],
            color: domain_node_color(NodeGraphDomain::VisualShader, kind),
            inputs: inputs
                .into_iter()
                .map(|(pid, dt)| GraphPort {
                    id: pid.into(),
                    label: pid.into(),
                    direction: PortDirection::Input,
                    data_type: dt,
                })
                .collect(),
            outputs: outputs
                .into_iter()
                .map(|(pid, dt)| GraphPort {
                    id: pid.into(),
                    label: pid.into(),
                    direction: PortDirection::Output,
                    data_type: dt,
                })
                .collect(),
            params: params
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
        };

        g.nodes.insert(
            "uv".into(),
            mk_node("uv", "UV", "UV", [0.8, 1.0], vec![], vec![("out", PortDataType::Vec2)], &[]),
        );
        g.nodes.insert(
            "time".into(),
            mk_node("time", "Time", "Time", [0.8, 2.8], vec![], vec![("out", PortDataType::Float)], &[]),
        );
        g.nodes.insert(
            "pulse".into(),
            mk_node(
                "pulse",
                "SinWave",
                "SinWave",
                [3.9, 2.6],
                vec![("x", PortDataType::Float)],
                vec![("out", PortDataType::Float)],
                &[("freq", "3.0"), ("bias", "0.55")],
            ),
        );
        g.nodes.insert(
            "tint".into(),
            mk_node(
                "tint",
                "ColorConst",
                "ColorTint",
                [3.9, 0.8],
                vec![],
                vec![("rgba", PortDataType::Color)],
                &[("rgba", "vec4<f32>(0.35, 0.92, 1.0, 1.0)")],
            ),
        );
        g.nodes.insert(
            "mul".into(),
            mk_node(
                "mul",
                "Multiply",
                "Multiply",
                [7.0, 1.7],
                vec![("a", PortDataType::Color), ("b", PortDataType::Float)],
                vec![("out", PortDataType::Color)],
                &[],
            ),
        );
        g.nodes.insert(
            "out".into(),
            mk_node(
                "out",
                "OutputFragment",
                "OutputFragment",
                [10.1, 1.7],
                vec![("color", PortDataType::Color)],
                vec![],
                &[],
            ),
        );
        let _ = g.connect("time", "out", "pulse", "x", "");
        let _ = g.connect("tint", "rgba", "mul", "a", "");
        let _ = g.connect("pulse", "out", "mul", "b", "");
        let _ = g.connect("mul", "out", "out", "color", "");
        g.undo_stack.clear();
        g.selected_node = Some("pulse".into());
        g
    }

    /// Topologically compiles a `VisualShader` node graph into a WGSL fragment snippet
    /// compatible with `CanvasMaterial2D` (`uv`, `time`, `base_color` -> `vec4<f32>`).
    pub fn compile_visual_shader_wgsl(&self) -> Result<String, Vec<String>> {
        if self.domain != NodeGraphDomain::VisualShader {
            return Err(vec!["compile_visual_shader_wgsl called on non-VisualShader graph".into()]);
        }
        if self.has_any_cycle() {
            return Err(vec!["VisualShader graph contains a cycle".into()]);
        }
        let Some(out_id) = self
            .nodes
            .values()
            .find(|n| n.kind == "OutputFragment")
            .map(|n| n.id.clone())
        else {
            return Err(vec!["VisualShader graph requires an OutputFragment node".into()]);
        };

        let mut in_deg: BTreeMap<String, usize> =
            self.nodes.keys().map(|k| (k.clone(), 0)).collect();
        for e in &self.edges {
            if let Some(d) = in_deg.get_mut(&e.to_node) {
                *d += 1;
            }
        }
        let mut q: VecDeque<String> = in_deg
            .iter()
            .filter_map(|(k, v)| if *v == 0 { Some(k.clone()) } else { None })
            .collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(cur) = q.pop_front() {
            order.push(cur.clone());
            for e in &self.edges {
                if e.from_node == cur {
                    if let Some(d) = in_deg.get_mut(&e.to_node) {
                        *d = d.saturating_sub(1);
                        if *d == 0 {
                            q.push_back(e.to_node.clone());
                        }
                    }
                }
            }
        }
        if order.len() != self.nodes.len() {
            return Err(vec!["VisualShader topological sort incomplete".into()]);
        }

        let input_var = |node_id: &str, port_id: &str, fallback: &str| -> String {
            self.edges
                .iter()
                .find(|e| e.to_node == node_id && e.to_port == port_id)
                .map(|e| format!("v_{}", sanitize_ident(&e.from_node)))
                .unwrap_or_else(|| fallback.to_string())
        };

        let mut lines = vec![
            "// Generated by AGE Studio 8.0 VisualShader".to_string(),
            "fn age_canvas_fragment(uv: vec2<f32>, time: f32, base_color: vec4<f32>) -> vec4<f32> {"
                .to_string(),
        ];
        for nid in &order {
            let n = &self.nodes[nid];
            let var = format!("v_{}", sanitize_ident(nid));
            match n.kind.as_str() {
                "UV" => lines.push(format!("    let {var}: vec2<f32> = uv;")),
                "Time" => lines.push(format!("    let {var}: f32 = time;")),
                "FloatConst" => {
                    let v = n.params.get("value").map(String::as_str).unwrap_or("1.0");
                    lines.push(format!("    let {var}: f32 = {v};"));
                }
                "ColorConst" => {
                    let v = n
                        .params
                        .get("rgba")
                        .map(String::as_str)
                        .unwrap_or("vec4<f32>(1.0, 1.0, 1.0, 1.0)");
                    lines.push(format!("    let {var}: vec4<f32> = {v};"));
                }
                "SinWave" => {
                    let x = input_var(nid, "x", "time");
                    let freq = n.params.get("freq").map(String::as_str).unwrap_or("2.0");
                    let bias = n.params.get("bias").map(String::as_str).unwrap_or("0.5");
                    lines.push(format!(
                        "    let {var}: f32 = clamp(0.5 + 0.5 * sin({x} * {freq}) * {bias}, 0.0, 1.0);"
                    ));
                }
                "Add" => {
                    let a = input_var(nid, "a", "base_color");
                    let b = input_var(nid, "b", "vec4<f32>(0.0)");
                    lines.push(format!("    let {var}: vec4<f32> = {a} + {b};"));
                }
                "Multiply" => {
                    let a = input_var(nid, "a", "base_color");
                    let b = input_var(nid, "b", "1.0");
                    lines.push(format!("    let {var}: vec4<f32> = {a} * {b};"));
                }
                "Mix" => {
                    let a = input_var(nid, "a", "base_color");
                    let b = input_var(nid, "b", "vec4<f32>(1.0)");
                    let t = input_var(nid, "t", "0.5");
                    lines.push(format!("    let {var}: vec4<f32> = mix({a}, {b}, {t});"));
                }
                "OutputFragment" => {
                    let c = input_var(&out_id, "color", "base_color");
                    lines.push(format!("    return {c};"));
                }
                _ => {
                    lines.push(format!("    let {var}: vec4<f32> = base_color;"));
                }
            }
        }
        lines.push("}".to_string());
        Ok(lines.join("\n"))
    }
}

fn sanitize_ident(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect()
}

pub fn domain_node_color(domain: NodeGraphDomain, kind: &str) -> [f32; 4] {
    match domain {
        NodeGraphDomain::Dialogue => [0.24, 0.62, 0.96, 1.0],
        NodeGraphDomain::QuestDag => [0.96, 0.72, 0.22, 1.0],
        NodeGraphDomain::AnimStateMachine => [0.34, 0.86, 0.56, 1.0],
        NodeGraphDomain::VisualShader => match kind {
            "OutputFragment" => [0.94, 0.34, 0.42, 1.0],
            "UV" | "Time" | "ColorConst" | "FloatConst" => [0.42, 0.82, 0.98, 1.0],
            _ => [0.76, 0.48, 0.96, 1.0],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_graph_connect_cycle_rejection_layout_and_wgsl_compile() {
        let mut qg = NodeGraph2d::new("q1", NodeGraphDomain::QuestDag);
        qg.add_node(GraphNode2d {
            id: "s0".into(),
            kind: "quest_stage".into(),
            title: "Start".into(),
            pos: [0.0, 0.0],
            size: [2.4, 1.3],
            color: [0.0; 4],
            inputs: vec![GraphPort {
                id: "in".into(),
                label: "In".into(),
                direction: PortDirection::Input,
                data_type: PortDataType::Flow,
            }],
            outputs: vec![GraphPort {
                id: "next".into(),
                label: "Next".into(),
                direction: PortDirection::Output,
                data_type: PortDataType::Flow,
            }],
            params: BTreeMap::new(),
        });
        qg.add_node(GraphNode2d {
            id: "s1".into(),
            kind: "quest_stage".into(),
            title: "Finish".into(),
            pos: [0.0, 0.0],
            size: [2.4, 1.3],
            color: [0.0; 4],
            inputs: vec![GraphPort {
                id: "in".into(),
                label: "In".into(),
                direction: PortDirection::Input,
                data_type: PortDataType::Flow,
            }],
            outputs: vec![GraphPort {
                id: "next".into(),
                label: "Next".into(),
                direction: PortDirection::Output,
                data_type: PortDataType::Flow,
            }],
            params: BTreeMap::new(),
        });
        qg.connect("s0", "next", "s1", "in", "done").unwrap();
        assert!(qg.connect("s1", "next", "s0", "in", "loop").is_err());
        qg.auto_layout();
        assert!(qg.nodes["s1"].pos[0] > qg.nodes["s0"].pos[0]);

        let sh = NodeGraph2d::default_visual_shader();
        let wgsl = sh.compile_visual_shader_wgsl().unwrap();
        assert!(wgsl.contains("fn age_canvas_fragment"));
        assert!(wgsl.contains("sin("));
        assert!(wgsl.contains("return v_mul;"));
    }
}
