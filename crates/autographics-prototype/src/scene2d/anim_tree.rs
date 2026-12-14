//! 2D AnimationTree state machine, 1D/2D blend spaces, bone masks, OneShot, Add2, and TimeScale (`W2D-13`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Evaluated pose output from an [`AnimationTree2D`] tick: per-bone rotation deltas (radians)
/// and named scalar channel values.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AnimPoseSample {
    #[serde(default)]
    pub bone_rotations: BTreeMap<usize, f32>,
    #[serde(default)]
    pub props: BTreeMap<String, f32>,
}

impl AnimPoseSample {
    pub fn weighted_add(&mut self, other: &Self, weight: f32) {
        if weight.abs() <= 1e-6 {
            return;
        }
        for (&bi, &rot) in &other.bone_rotations {
            *self.bone_rotations.entry(bi).or_insert(0.0) += rot * weight;
        }
        for (k, &v) in &other.props {
            *self.props.entry(k.clone()).or_insert(0.0) += v * weight;
        }
    }

    pub fn weighted_masked_add(&mut self, other: &Self, weight: f32, mask: Option<&AnimBoneMask>) {
        if weight.abs() <= 1e-6 {
            return;
        }
        for (&bi, &rot) in &other.bone_rotations {
            let bw = mask.map_or(1.0, |m| m.weight_for(bi));
            if bw > 1e-6 {
                *self.bone_rotations.entry(bi).or_insert(0.0) += rot * weight * bw;
            }
        }
        for (k, &v) in &other.props {
            *self.props.entry(k.clone()).or_insert(0.0) += v * weight;
        }
    }
}

/// Named pose clip stored inside [`AnimationTree2D::clips`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimTreeClipSample {
    pub name: String,
    #[serde(default = "default_one")]
    pub duration_sec: f32,
    #[serde(default)]
    pub pose: AnimPoseSample,
    /// Optional oscillation amplitude (`rad * sin(phase)`) keyed by bone index.
    #[serde(default)]
    pub wave_bone_amp: BTreeMap<usize, f32>,
}

fn default_one() -> f32 {
    1.0
}

impl AnimTreeClipSample {
    pub fn sample_at(&self, time_sec: f32) -> AnimPoseSample {
        let mut out = self.pose.clone();
        let dur = self.duration_sec.max(1e-3);
        let phase = (time_sec / dur) * std::f32::consts::TAU;
        for (&bi, &amp) in &self.wave_bone_amp {
            *out.bone_rotations.entry(bi).or_insert(0.0) += amp * phase.sin();
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlendPoint1D {
    pub pos: f32,
    pub clip: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BlendSpace1D {
    pub param_name: String,
    pub points: Vec<BlendPoint1D>,
}

impl BlendSpace1D {
    pub fn evaluate_weights(&self, value: f32) -> Vec<(String, f32)> {
        if self.points.is_empty() {
            return Vec::new();
        }
        let mut sorted = self.points.clone();
        sorted.sort_by(|a, b| a.pos.total_cmp(&b.pos));
        if value <= sorted[0].pos || sorted.len() == 1 {
            return vec![(sorted[0].clip.clone(), 1.0)];
        }
        let last = sorted.len() - 1;
        if value >= sorted[last].pos {
            return vec![(sorted[last].clip.clone(), 1.0)];
        }
        for i in 0..last {
            let a = &sorted[i];
            let b = &sorted[i + 1];
            if value >= a.pos && value <= b.pos {
                let span = (b.pos - a.pos).max(1e-5);
                let t = ((value - a.pos) / span).clamp(0.0, 1.0);
                return vec![(a.clip.clone(), 1.0 - t), (b.clip.clone(), t)];
            }
        }
        vec![(sorted[0].clip.clone(), 1.0)]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlendPoint2D {
    pub pos: [f32; 2],
    pub clip: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BlendSpace2D {
    pub param_name: String,
    pub points: Vec<BlendPoint2D>,
}

impl BlendSpace2D {
    /// Smooth inverse-distance squared weights (Shepard/Godot polar approximation) summing to `1.0`.
    pub fn evaluate_weights(&self, value: [f32; 2]) -> Vec<(String, f32)> {
        if self.points.is_empty() {
            return Vec::new();
        }
        for pt in &self.points {
            let d2 = (pt.pos[0] - value[0]).powi(2) + (pt.pos[1] - value[1]).powi(2);
            if d2 < 1e-6 {
                return vec![(pt.clip.clone(), 1.0)];
            }
        }
        let mut raw = Vec::with_capacity(self.points.len());
        let mut sum = 0.0f32;
        for pt in &self.points {
            let d2 = (pt.pos[0] - value[0]).powi(2) + (pt.pos[1] - value[1]).powi(2);
            let w = 1.0 / d2.max(1e-4);
            sum += w;
            raw.push((pt.clip.clone(), w));
        }
        let inv = if sum > 1e-6 { 1.0 / sum } else { 1.0 };
        raw.into_iter().map(|(c, w)| (c, w * inv)).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimStateTransition {
    pub from: String,
    pub to: String,
    #[serde(default = "default_xfade")]
    pub xfade_sec: f32,
    #[serde(default)]
    pub condition: Option<String>,
}

fn default_xfade() -> f32 {
    0.2
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AnimStateMachine2D {
    pub current_state: String,
    #[serde(default)]
    pub prev_state: Option<String>,
    #[serde(default = "default_one")]
    pub xfade_progress: f32,
    #[serde(default = "default_xfade")]
    pub xfade_duration: f32,
    /// Maps state name -> source clip name (or BlendSpace id if referenced by tree).
    #[serde(default)]
    pub state_sources: BTreeMap<String, String>,
    #[serde(default)]
    pub transitions: Vec<AnimStateTransition>,
}

impl AnimStateMachine2D {
    pub fn travel(&mut self, target: &str) -> bool {
        if self.current_state == target || !self.state_sources.contains_key(target) {
            return false;
        }
        let xfade = self
            .transitions
            .iter()
            .find(|t| t.from == self.current_state && t.to == target)
            .map_or(0.2, |t| t.xfade_sec);
        self.prev_state = Some(self.current_state.clone());
        self.current_state = target.to_string();
        self.xfade_duration = xfade.max(1e-4);
        self.xfade_progress = 0.0;
        true
    }

    pub fn step(&mut self, dt: f32) {
        if self.prev_state.is_some() {
            self.xfade_progress = (self.xfade_progress + dt.max(0.0) / self.xfade_duration).min(1.0);
            if self.xfade_progress >= 1.0 - 1e-5 {
                self.prev_state = None;
                self.xfade_progress = 1.0;
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AnimBoneMask {
    #[serde(default)]
    pub weights: BTreeMap<usize, f32>,
    #[serde(default)]
    pub default_weight: f32,
}

impl AnimBoneMask {
    pub fn weight_for(&self, bone_idx: usize) -> f32 {
        self.weights
            .get(&bone_idx)
            .copied()
            .unwrap_or(self.default_weight)
            .clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "node_type", rename_all = "snake_case")]
pub enum AnimTreeNode {
    Clip {
        clip: String,
    },
    #[serde(rename = "blend_space_1d")]
    BlendSpace1D {
        space: BlendSpace1D,
    },
    #[serde(rename = "blend_space_2d")]
    BlendSpace2D {
        space: BlendSpace2D,
    },
    StateMachine {
        machine: AnimStateMachine2D,
    },
    Add2 {
        base_node: String,
        add_node: String,
        #[serde(default = "default_one")]
        add_weight: f32,
        #[serde(default)]
        mask: Option<AnimBoneMask>,
    },
    OneShot {
        base_node: String,
        shot_node: String,
        #[serde(default)]
        active: bool,
        #[serde(default)]
        elapsed: f32,
        #[serde(default = "default_one")]
        duration: f32,
        #[serde(default)]
        mask: Option<AnimBoneMask>,
    },
    TimeScale {
        child_node: String,
        #[serde(default = "default_one")]
        scale: f32,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AnimationTree2D {
    #[serde(default)]
    pub root_node: String,
    #[serde(default)]
    pub clips: BTreeMap<String, AnimTreeClipSample>,
    #[serde(default)]
    pub nodes: BTreeMap<String, AnimTreeNode>,
    #[serde(default)]
    pub params: BTreeMap<String, [f32; 2]>,
    #[serde(default)]
    pub time_sec: f32,
    #[serde(default)]
    pub last_weights: BTreeMap<String, f32>,
}

impl AnimationTree2D {
    pub fn set_param(&mut self, name: impl Into<String>, value: [f32; 2]) {
        self.params.insert(name.into(), value);
    }

    pub fn travel(&mut self, state: &str) -> bool {
        let mut moved = false;
        for node in self.nodes.values_mut() {
            if let AnimTreeNode::StateMachine { machine } = node {
                if machine.travel(state) {
                    moved = true;
                }
            }
        }
        moved
    }

    pub fn trigger_one_shot(&mut self, node_id: &str) {
        if let Some(AnimTreeNode::OneShot {
            active, elapsed, ..
        }) = self.nodes.get_mut(node_id)
        {
            *active = true;
            *elapsed = 0.0;
        }
    }

    pub fn active_state_name(&self) -> Option<String> {
        self.nodes.values().find_map(|n| match n {
            AnimTreeNode::StateMachine { machine } => Some(machine.current_state.clone()),
            _ => None,
        })
    }

    pub fn step(&mut self, dt: f32) -> AnimPoseSample {
        self.time_sec += dt.max(0.0);
        for node in self.nodes.values_mut() {
            match node {
                AnimTreeNode::StateMachine { machine } => machine.step(dt),
                AnimTreeNode::OneShot {
                    active,
                    elapsed,
                    duration,
                    ..
                } => {
                    if *active {
                        *elapsed += dt.max(0.0);
                        if *elapsed >= duration.max(1e-4) {
                            *active = false;
                            *elapsed = 0.0;
                        }
                    }
                }
                _ => {}
            }
        }
        let mut weights_out = BTreeMap::new();
        let root = self.root_node.clone();
        let pose = self.eval_node(&root, self.time_sec, 0, &mut weights_out);
        self.last_weights = weights_out;
        pose
    }

    fn sample_source(
        &self,
        source_name: &str,
        time_sec: f32,
        depth: u32,
        weights_out: &mut BTreeMap<String, f32>,
        weight_scale: f32,
    ) -> AnimPoseSample {
        if self.nodes.contains_key(source_name) && depth < 16 {
            let sub = self.eval_node(source_name, time_sec, depth + 1, weights_out);
            let mut out = AnimPoseSample::default();
            out.weighted_add(&sub, weight_scale);
            return out;
        }
        if let Some(clip) = self.clips.get(source_name) {
            *weights_out.entry(source_name.to_string()).or_insert(0.0) += weight_scale;
            let s = clip.sample_at(time_sec);
            let mut out = AnimPoseSample::default();
            out.weighted_add(&s, weight_scale);
            return out;
        }
        AnimPoseSample::default()
    }

    fn eval_node(
        &self,
        node_id: &str,
        time_sec: f32,
        depth: u32,
        weights_out: &mut BTreeMap<String, f32>,
    ) -> AnimPoseSample {
        if depth >= 16 {
            return AnimPoseSample::default();
        }
        let Some(node) = self.nodes.get(node_id) else {
            return self.sample_source(node_id, time_sec, depth + 1, weights_out, 1.0);
        };
        match node {
            AnimTreeNode::Clip { clip } => {
                self.sample_source(clip, time_sec, depth + 1, weights_out, 1.0)
            }
            AnimTreeNode::BlendSpace1D { space } => {
                let val = self.params.get(&space.param_name).map_or(0.0, |p| p[0]);
                let mut pose = AnimPoseSample::default();
                for (clip, w) in space.evaluate_weights(val) {
                    let part = self.sample_source(&clip, time_sec, depth + 1, weights_out, w);
                    pose.weighted_add(&part, 1.0);
                }
                pose
            }
            AnimTreeNode::BlendSpace2D { space } => {
                let val = self.params.get(&space.param_name).copied().unwrap_or([0.0, 0.0]);
                let mut pose = AnimPoseSample::default();
                for (clip, w) in space.evaluate_weights(val) {
                    let part = self.sample_source(&clip, time_sec, depth + 1, weights_out, w);
                    pose.weighted_add(&part, 1.0);
                }
                pose
            }
            AnimTreeNode::StateMachine { machine } => {
                let cur_src = machine
                    .state_sources
                    .get(&machine.current_state)
                    .map(String::as_str)
                    .unwrap_or(&machine.current_state);
                if let Some(prev) = &machine.prev_state {
                    let prev_src = machine
                        .state_sources
                        .get(prev)
                        .map(String::as_str)
                        .unwrap_or(prev);
                    let w_cur = machine.xfade_progress.clamp(0.0, 1.0);
                    let w_prev = 1.0 - w_cur;
                    let mut pose = self.sample_source(prev_src, time_sec, depth + 1, weights_out, w_prev);
                    let cur_pose = self.sample_source(cur_src, time_sec, depth + 1, weights_out, w_cur);
                    pose.weighted_add(&cur_pose, 1.0);
                    pose
                } else {
                    self.sample_source(cur_src, time_sec, depth + 1, weights_out, 1.0)
                }
            }
            AnimTreeNode::Add2 {
                base_node,
                add_node,
                add_weight,
                mask,
            } => {
                let mut pose = self.eval_node(base_node, time_sec, depth + 1, weights_out);
                let add_pose = self.eval_node(add_node, time_sec, depth + 1, weights_out);
                pose.weighted_masked_add(&add_pose, *add_weight, mask.as_ref());
                pose
            }
            AnimTreeNode::OneShot {
                base_node,
                shot_node,
                active,
                elapsed,
                duration,
                mask,
            } => {
                let mut pose = self.eval_node(base_node, time_sec, depth + 1, weights_out);
                if *active {
                    let phase = (*elapsed / duration.max(1e-4)).clamp(0.0, 1.0);
                    let env = (phase * std::f32::consts::PI).sin().clamp(0.0, 1.0);
                    let shot_pose = self.eval_node(shot_node, *elapsed, depth + 1, weights_out);
                    pose.weighted_masked_add(&shot_pose, env, mask.as_ref());
                }
                pose
            }
            AnimTreeNode::TimeScale { child_node, scale } => {
                self.eval_node(child_node, time_sec * (*scale), depth + 1, weights_out)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_space_1d_and_2d_weights_sum_to_one_and_interpolate() {
        let bs1 = BlendSpace1D {
            param_name: "speed".into(),
            points: vec![
                BlendPoint1D { pos: 0.0, clip: "idle".into() },
                BlendPoint1D { pos: 1.0, clip: "run".into() },
            ],
        };
        let w1 = bs1.evaluate_weights(0.25);
        assert_eq!(w1.len(), 2);
        assert!((w1[0].1 - 0.75).abs() < 1e-5 && (w1[1].1 - 0.25).abs() < 1e-5);

        let bs2 = BlendSpace2D {
            param_name: "move_vec".into(),
            points: vec![
                BlendPoint2D { pos: [0.0, -1.0], clip: "walk_n".into() },
                BlendPoint2D { pos: [1.0, 0.0], clip: "walk_e".into() },
                BlendPoint2D { pos: [0.0, 1.0], clip: "walk_s".into() },
                BlendPoint2D { pos: [-1.0, 0.0], clip: "walk_w".into() },
            ],
        };
        let w2 = bs2.evaluate_weights([0.7, -0.7]);
        let total: f32 = w2.iter().map(|(_, w)| *w).sum();
        assert!((total - 1.0).abs() < 1e-4);
        let wn = w2.iter().find(|(c, _)| c == "walk_n").unwrap().1;
        let we = w2.iter().find(|(c, _)| c == "walk_e").unwrap().1;
        let ws = w2.iter().find(|(c, _)| c == "walk_s").unwrap().1;
        assert!(wn > 0.40 && we > 0.40 && wn > ws * 3.0);
    }

    #[test]
    fn anim_state_machine_crossfade_and_bone_mask_add2_work() {
        let mut clips = BTreeMap::new();
        clips.insert(
            "idle".into(),
            AnimTreeClipSample {
                name: "idle".into(),
                duration_sec: 1.0,
                pose: AnimPoseSample {
                    bone_rotations: BTreeMap::from([(0, 0.1), (1, 0.2)]),
                    props: BTreeMap::new(),
                },
                wave_bone_amp: BTreeMap::new(),
            },
        );
        clips.insert(
            "walk_e".into(),
            AnimTreeClipSample {
                name: "walk_e".into(),
                duration_sec: 1.0,
                pose: AnimPoseSample {
                    bone_rotations: BTreeMap::from([(0, 0.5), (1, 0.6)]),
                    props: BTreeMap::new(),
                },
                wave_bone_amp: BTreeMap::new(),
            },
        );
        clips.insert(
            "slash".into(),
            AnimTreeClipSample {
                name: "slash".into(),
                duration_sec: 1.0,
                pose: AnimPoseSample {
                    bone_rotations: BTreeMap::from([(0, 1.2), (1, 0.8)]),
                    props: BTreeMap::new(),
                },
                wave_bone_amp: BTreeMap::new(),
            },
        );
        let mut nodes = BTreeMap::new();
        nodes.insert(
            "sm".into(),
            AnimTreeNode::StateMachine {
                machine: AnimStateMachine2D {
                    current_state: "idle".into(),
                    prev_state: None,
                    xfade_progress: 1.0,
                    xfade_duration: 0.2,
                    state_sources: BTreeMap::from([
                        ("idle".into(), "idle".into()),
                        ("move".into(), "walk_e".into()),
                    ]),
                    transitions: vec![AnimStateTransition {
                        from: "idle".into(),
                        to: "move".into(),
                        xfade_sec: 0.4,
                        condition: None,
                    }],
                },
            },
        );
        nodes.insert("slash_clip".into(), AnimTreeNode::Clip { clip: "slash".into() });
        nodes.insert(
            "root".into(),
            AnimTreeNode::Add2 {
                base_node: "sm".into(),
                add_node: "slash_clip".into(),
                add_weight: 1.0,
                mask: Some(AnimBoneMask {
                    weights: BTreeMap::from([(1, 1.0)]),
                    default_weight: 0.0,
                }),
            },
        );
        let mut tree = AnimationTree2D {
            root_node: "root".into(),
            clips,
            nodes,
            params: BTreeMap::new(),
            time_sec: 0.0,
            last_weights: BTreeMap::new(),
        };
        assert!(tree.travel("move"));
        let mid = tree.step(0.2); // 50% crossfade between idle & walk_e + slash on bone 1 only!
        assert!((mid.bone_rotations[&0] - 0.3).abs() < 1e-4, "bone 0 masked out of slash");
        assert!((mid.bone_rotations[&1] - 1.2).abs() < 1e-4, "bone 1 = 0.4 + 0.8 slash");
    }
}
