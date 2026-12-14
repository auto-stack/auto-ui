//! General-purpose multi-track property AnimationPlayer2D (`PLAN-221`).

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use super::signals::{SignalBus2D, SignalPayload};
use super::tree::{NodeId, NodeKind2D, SceneTree2D};
use super::tween::{write_node_prop, TweenProp, TweenValue};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterpolationMode {
    Nearest,
    #[default]
    Linear,
    Cubic,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum TrackValue {
    Float(f32),
    Vec2([f32; 2]),
    Color([f32; 4]),
    SpriteRect([u32; 4]),
    Bool(bool),
    Method {
        signal: String,
        #[serde(default)]
        payload: SignalPayload,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimKeyframe {
    pub time: f32,
    pub value: TrackValue,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimTrack {
    /// Target node path inside [`SceneTree2D`], or `"."` for owner node.
    pub node_path: String,
    /// Target property: `"position"`, `"position_x"`, `"position_y"`, `"scale"`,
    /// `"rotation"`, `"modulate"`, `"alpha"`, `"elevation"`, `"visible"`,
    /// `"sprite_rect"`, `"method"`, or `"custom:<key>"`.
    pub property: String,
    #[serde(default)]
    pub interpolation: InterpolationMode,
    pub keyframes: Vec<AnimKeyframe>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimTrackClip {
    pub duration: f32,
    #[serde(default)]
    pub looping: bool,
    pub tracks: Vec<AnimTrack>,
}

/// Deterministic timeline player driving arbitrary node properties & method signals.
#[derive(Clone, Debug, Default)]
pub struct AnimationPlayer2D {
    pub owner: NodeId,
    clips: BTreeMap<String, AnimTrackClip>,
    current: Option<String>,
    time: f32,
    speed: f32,
    playing: bool,
    queue: VecDeque<String>,
}

impl AnimationPlayer2D {
    pub fn new(owner: NodeId) -> Self {
        Self {
            owner,
            clips: BTreeMap::new(),
            current: None,
            time: 0.0,
            speed: 1.0,
            playing: false,
            queue: VecDeque::new(),
        }
    }

    pub fn add_clip(&mut self, name: impl Into<String>, mut clip: AnimTrackClip) {
        for tr in &mut clip.tracks {
            tr.keyframes
                .sort_by(|a, b| a.time.total_cmp(&b.time));
        }
        self.clips.insert(name.into(), clip);
    }

    pub fn has_clip(&self, name: &str) -> bool {
        self.clips.contains_key(name)
    }

    pub fn clip(&self, name: &str) -> Option<&AnimTrackClip> {
        self.clips.get(name)
    }

    pub fn clip_mut(&mut self, name: &str) -> Option<&mut AnimTrackClip> {
        self.clips.get_mut(name)
    }

    pub fn current_clip(&self) -> Option<&str> {
        self.current.as_deref()
    }

    pub fn current_time(&self) -> f32 {
        self.time
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn play(&mut self, name: &str) -> Result<(), String> {
        if !self.clips.contains_key(name) {
            return Err(format!("unknown anim clip '{name}'"));
        }
        self.current = Some(name.to_string());
        self.time = 0.0;
        self.speed = 1.0;
        self.playing = true;
        Ok(())
    }

    pub fn play_backwards(&mut self, name: &str) -> Result<(), String> {
        let clip = self
            .clips
            .get(name)
            .ok_or_else(|| format!("unknown anim clip '{name}'"))?;
        self.time = clip.duration.max(0.0);
        self.current = Some(name.to_string());
        self.speed = -1.0;
        self.playing = true;
        Ok(())
    }

    pub fn queue(&mut self, name: &str) -> Result<(), String> {
        if !self.clips.contains_key(name) {
            return Err(format!("unknown anim clip '{name}'"));
        }
        if !self.playing && self.current.is_none() {
            self.play(name)?;
        } else {
            self.queue.push_back(name.to_string());
        }
        Ok(())
    }

    pub fn stop(&mut self) {
        self.playing = false;
    }

    pub fn seek(
        &mut self,
        t: f32,
        update_now: bool,
        tree: &mut SceneTree2D,
        bus: &mut SignalBus2D,
    ) {
        let Some(name) = self.current.clone() else {
            return;
        };
        let Some(clip) = self.clips.get(&name).cloned() else {
            return;
        };
        let prev = self.time;
        self.time = t.clamp(0.0, clip.duration.max(0.0));
        if update_now {
            self.apply_tracks(&clip, prev, self.time, true, tree, bus);
            tree.propagate_transforms();
        }
    }

    pub fn step(&mut self, dt: f32, tree: &mut SceneTree2D, bus: &mut SignalBus2D) {
        if !self.playing {
            return;
        }
        let Some(name) = self.current.clone() else {
            self.playing = false;
            return;
        };
        let Some(clip) = self.clips.get(&name).cloned() else {
            self.playing = false;
            return;
        };
        let dur = clip.duration.max(1e-5);
        let prev = self.time;
        let next_raw = prev + dt * self.speed;

        if self.speed >= 0.0 {
            if next_raw >= dur {
                if clip.looping {
                    self.apply_tracks(&clip, prev, dur, false, tree, bus);
                    let wrapped = next_raw % dur;
                    self.apply_tracks(&clip, -1e-6, wrapped, false, tree, bus);
                    self.time = wrapped;
                } else {
                    self.apply_tracks(&clip, prev, dur, false, tree, bus);
                    self.time = dur;
                    self.playing = false;
                    bus.emit(self.owner, "animation_finished", SignalPayload::Str(name));
                    if let Some(queued) = self.queue.pop_front() {
                        let _ = self.play(&queued);
                    }
                }
            } else {
                self.apply_tracks(&clip, prev, next_raw, false, tree, bus);
                self.time = next_raw;
            }
        } else if next_raw <= 0.0 {
            if clip.looping {
                self.apply_tracks(&clip, prev, 0.0, false, tree, bus);
                let wrapped = (dur + (next_raw % dur)) % dur;
                self.apply_tracks(&clip, dur + 1e-6, wrapped, false, tree, bus);
                self.time = wrapped;
            } else {
                self.apply_tracks(&clip, prev, 0.0, false, tree, bus);
                self.time = 0.0;
                self.playing = false;
                bus.emit(self.owner, "animation_finished", SignalPayload::Str(name));
                if let Some(queued) = self.queue.pop_front() {
                    let _ = self.play(&queued);
                }
            }
        } else {
            self.apply_tracks(&clip, prev, next_raw, false, tree, bus);
            self.time = next_raw;
        }
        tree.propagate_transforms();
    }

    fn resolve_target(&self, path: &str, tree: &SceneTree2D) -> Option<NodeId> {
        if path.is_empty() || path == "." {
            if self.owner.is_valid() {
                return Some(self.owner);
            }
            return tree.roots().first().copied();
        }
        tree.find_by_path(path)
    }

    fn apply_tracks(
        &self,
        clip: &AnimTrackClip,
        prev_t: f32,
        cur_t: f32,
        include_start: bool,
        tree: &mut SceneTree2D,
        bus: &mut SignalBus2D,
    ) {
        let forward = cur_t >= prev_t;
        for tr in &clip.tracks {
            if tr.keyframes.is_empty() {
                continue;
            }
            let Some(target) = self.resolve_target(&tr.node_path, tree) else {
                continue;
            };
            if tr.property == "method" {
                for kf in &tr.keyframes {
                    let crossed = if forward {
                        (if include_start {
                            kf.time >= prev_t
                        } else {
                            kf.time > prev_t || (prev_t <= 0.0 && kf.time == 0.0)
                        }) && kf.time <= cur_t
                    } else {
                        (kf.time < prev_t || (prev_t >= clip.duration && kf.time == clip.duration))
                            && kf.time >= cur_t
                    };
                    if crossed {
                        if let TrackValue::Method { signal, payload } = &kf.value {
                            bus.emit(target, signal.clone(), payload.clone());
                        }
                    }
                }
                continue;
            }

            let sampled = sample_track(&tr.keyframes, cur_t, tr.interpolation);
            apply_track_value(tree, target, &tr.property, &sampled);
        }
    }
}

fn sample_track(keyframes: &[AnimKeyframe], t: f32, mode: InterpolationMode) -> TrackValue {
    if t <= keyframes[0].time || keyframes.len() == 1 {
        return keyframes[0].value.clone();
    }
    let last = &keyframes[keyframes.len() - 1];
    if t >= last.time {
        return last.value.clone();
    }
    for i in 0..(keyframes.len() - 1) {
        let k0 = &keyframes[i];
        let k1 = &keyframes[i + 1];
        if t >= k0.time && t <= k1.time {
            if mode == InterpolationMode::Nearest {
                return k0.value.clone();
            }
            let span = (k1.time - k0.time).max(1e-6);
            let mut u = ((t - k0.time) / span).clamp(0.0, 1.0);
            if mode == InterpolationMode::Cubic {
                u = u * u * (3.0 - 2.0 * u);
            }
            return lerp_track_value(&k0.value, &k1.value, u);
        }
    }
    last.value.clone()
}

fn lerp_track_value(a: &TrackValue, b: &TrackValue, u: f32) -> TrackValue {
    match (a, b) {
        (TrackValue::Float(x), TrackValue::Float(y)) => TrackValue::Float(x + (y - x) * u),
        (TrackValue::Vec2(x), TrackValue::Vec2(y)) => {
            TrackValue::Vec2([x[0] + (y[0] - x[0]) * u, x[1] + (y[1] - x[1]) * u])
        }
        (TrackValue::Color(x), TrackValue::Color(y)) => TrackValue::Color([
            x[0] + (y[0] - x[0]) * u,
            x[1] + (y[1] - x[1]) * u,
            x[2] + (y[2] - x[2]) * u,
            x[3] + (y[3] - x[3]) * u,
        ]),
        _ => a.clone(),
    }
}

fn apply_track_value(tree: &mut SceneTree2D, target: NodeId, property: &str, val: &TrackValue) {
    match property {
        "position" => {
            if let TrackValue::Vec2(v) = val {
                write_node_prop(tree, target, &TweenProp::Position, &TweenValue::Vec2(*v));
            }
        }
        "position_x" => {
            if let TrackValue::Float(v) = val {
                write_node_prop(tree, target, &TweenProp::PositionX, &TweenValue::Float(*v));
            }
        }
        "position_y" => {
            if let TrackValue::Float(v) = val {
                write_node_prop(tree, target, &TweenProp::PositionY, &TweenValue::Float(*v));
            }
        }
        "scale" => {
            if let TrackValue::Vec2(v) = val {
                write_node_prop(tree, target, &TweenProp::Scale, &TweenValue::Vec2(*v));
            }
        }
        "scale_x" => {
            if let TrackValue::Float(v) = val {
                write_node_prop(tree, target, &TweenProp::ScaleX, &TweenValue::Float(*v));
            }
        }
        "scale_y" => {
            if let TrackValue::Float(v) = val {
                write_node_prop(tree, target, &TweenProp::ScaleY, &TweenValue::Float(*v));
            }
        }
        "rotation" => {
            if let TrackValue::Float(v) = val {
                write_node_prop(tree, target, &TweenProp::Rotation, &TweenValue::Float(*v));
            }
        }
        "modulate" => {
            if let TrackValue::Color(v) = val {
                write_node_prop(tree, target, &TweenProp::Modulate, &TweenValue::Color(*v));
            }
        }
        "alpha" => {
            if let TrackValue::Float(v) = val {
                write_node_prop(tree, target, &TweenProp::Alpha, &TweenValue::Float(*v));
            }
        }
        "elevation" => {
            if let TrackValue::Float(v) = val {
                write_node_prop(tree, target, &TweenProp::Elevation, &TweenValue::Float(*v));
            }
        }
        "visible" => {
            if let TrackValue::Bool(v) = val {
                if let Some(n) = tree.get_mut(target) {
                    n.visible = *v;
                    tree.mark_dirty_recursive(target);
                }
            }
        }
        "sprite_rect" => {
            if let TrackValue::SpriteRect(r) = val {
                if let Some(n) = tree.get_mut(target) {
                    if let NodeKind2D::Sprite2D { rect, .. } = &mut n.kind {
                        *rect = *r;
                    }
                }
            }
        }
        other => {
            let key = other.strip_prefix("custom:").unwrap_or(other);
            if let TrackValue::Float(v) = val {
                write_node_prop(
                    tree,
                    target,
                    &TweenProp::Custom(key.to_string()),
                    &TweenValue::Float(*v),
                );
            }
        }
    }
}
