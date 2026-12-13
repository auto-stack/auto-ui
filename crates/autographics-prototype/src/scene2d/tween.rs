//! Property tweening engine (`Tween2D`) with 9 transitions × 4 eases (`PLAN-221`).

use std::f32::consts::PI;

use serde::{Deserialize, Serialize};

use super::signals::{SignalBus2D, SignalPayload};
use super::tree::{NodeId, SceneTree2D};

/// Godot-style transition curve families.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionType {
    #[default]
    Linear,
    Sine,
    Quad,
    Cubic,
    Quart,
    Back,
    Bounce,
    Elastic,
    Expo,
}

/// Easing direction applied to a [`TransitionType`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EaseType {
    In,
    #[default]
    Out,
    InOut,
    OutIn,
}

/// Normalized `[0, 1]` easing sampler across all 9×4 curve combinations.
pub fn sample_ease(t: f32, trans: TransitionType, ease: EaseType) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if trans == TransitionType::Linear {
        return x;
    }
    match ease {
        EaseType::In => eval_in(x, trans),
        EaseType::Out => 1.0 - eval_in(1.0 - x, trans),
        EaseType::InOut => {
            if x < 0.5 {
                0.5 * eval_in(x * 2.0, trans)
            } else {
                1.0 - 0.5 * eval_in((1.0 - x) * 2.0, trans)
            }
        }
        EaseType::OutIn => {
            if x < 0.5 {
                0.5 * (1.0 - eval_in(1.0 - x * 2.0, trans))
            } else {
                0.5 + 0.5 * eval_in((x - 0.5) * 2.0, trans)
            }
        }
    }
}

fn eval_in(x: f32, trans: TransitionType) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    match trans {
        TransitionType::Linear => x,
        TransitionType::Sine => 1.0 - (x * PI * 0.5).cos(),
        TransitionType::Quad => x * x,
        TransitionType::Cubic => x * x * x,
        TransitionType::Quart => x * x * x * x,
        TransitionType::Back => {
            const C1: f32 = 1.70158;
            const C3: f32 = C1 + 1.0;
            C3 * x * x * x - C1 * x * x
        }
        TransitionType::Bounce => 1.0 - bounce_out(1.0 - x),
        TransitionType::Elastic => {
            let c4 = (2.0 * PI) / 3.0;
            -(2.0_f32.powf(10.0 * x - 10.0)) * ((x * 10.0 - 10.75) * c4).sin()
        }
        TransitionType::Expo => 2.0_f32.powf(10.0 * x - 10.0),
    }
}

fn bounce_out(mut x: f32) -> f32 {
    const N1: f32 = 7.5625;
    const D1: f32 = 2.75;
    if x < 1.0 / D1 {
        N1 * x * x
    } else if x < 2.0 / D1 {
        x -= 1.5 / D1;
        N1 * x * x + 0.75
    } else if x < 2.5 / D1 {
        x -= 2.25 / D1;
        N1 * x * x + 0.9375
    } else {
        x -= 2.625 / D1;
        N1 * x * x + 0.984375
    }
}

/// Target property on a [`SceneNode2D`](super::tree::SceneNode2D).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TweenProp {
    PositionX,
    PositionY,
    Position,
    ScaleX,
    ScaleY,
    Scale,
    Rotation,
    Alpha,
    Modulate,
    Elevation,
    Custom(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum TweenValue {
    Float(f32),
    Vec2([f32; 2]),
    Color([f32; 4]),
}

impl TweenValue {
    fn lerp(&self, end: &Self, t: f32) -> Self {
        match (self, end) {
            (Self::Float(a), Self::Float(b)) => Self::Float(a + (b - a) * t),
            (Self::Vec2(a), Self::Vec2(b)) => {
                Self::Vec2([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
            }
            (Self::Color(a), Self::Color(b)) => Self::Color([
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
                a[3] + (b[3] - a[3]) * t,
            ]),
            _ => end.clone(),
        }
    }
}

pub(crate) fn read_node_prop(
    tree: &SceneTree2D,
    target: NodeId,
    prop: &TweenProp,
) -> Option<TweenValue> {
    let n = tree.get(target)?;
    Some(match prop {
        TweenProp::PositionX => TweenValue::Float(n.local.position[0]),
        TweenProp::PositionY => TweenValue::Float(n.local.position[1]),
        TweenProp::Position => TweenValue::Vec2(n.local.position),
        TweenProp::ScaleX => TweenValue::Float(n.local.scale[0]),
        TweenProp::ScaleY => TweenValue::Float(n.local.scale[1]),
        TweenProp::Scale => TweenValue::Vec2(n.local.scale),
        TweenProp::Rotation => TweenValue::Float(n.local.rotation),
        TweenProp::Alpha => TweenValue::Float(n.modulate[3]),
        TweenProp::Modulate => TweenValue::Color(n.modulate),
        TweenProp::Elevation => TweenValue::Float(n.elevation),
        TweenProp::Custom(k) => TweenValue::Float(*n.custom_props.get(k).unwrap_or(&0.0)),
    })
}

pub(crate) fn write_node_prop(
    tree: &mut SceneTree2D,
    target: NodeId,
    prop: &TweenProp,
    val: &TweenValue,
) {
    let Some(n) = tree.get_mut(target) else {
        return;
    };
    let mut transform_changed = false;
    match (prop, val) {
        (TweenProp::PositionX, TweenValue::Float(v)) => {
            n.local.position[0] = *v;
            transform_changed = true;
        }
        (TweenProp::PositionY, TweenValue::Float(v)) => {
            n.local.position[1] = *v;
            transform_changed = true;
        }
        (TweenProp::Position, TweenValue::Vec2(v)) => {
            n.local.position = *v;
            transform_changed = true;
        }
        (TweenProp::ScaleX, TweenValue::Float(v)) => {
            n.local.scale[0] = *v;
            transform_changed = true;
        }
        (TweenProp::ScaleY, TweenValue::Float(v)) => {
            n.local.scale[1] = *v;
            transform_changed = true;
        }
        (TweenProp::Scale, TweenValue::Vec2(v)) => {
            n.local.scale = *v;
            transform_changed = true;
        }
        (TweenProp::Rotation, TweenValue::Float(v)) => {
            n.local.rotation = *v;
            transform_changed = true;
        }
        (TweenProp::Alpha, TweenValue::Float(v)) => {
            n.modulate[3] = v.clamp(0.0, 1.0);
        }
        (TweenProp::Modulate, TweenValue::Color(v)) => {
            n.modulate = *v;
        }
        (TweenProp::Elevation, TweenValue::Float(v)) => {
            n.elevation = *v;
        }
        (TweenProp::Custom(k), TweenValue::Float(v)) => {
            n.custom_props.insert(k.clone(), *v);
        }
        _ => {}
    }
    if transform_changed {
        tree.mark_dirty_recursive(target);
    }
}

#[derive(Clone, Debug)]
enum TweenStepKind {
    Property {
        target: NodeId,
        prop: TweenProp,
        from: Option<TweenValue>,
        to: TweenValue,
        duration: f32,
        elapsed: f32,
        trans: TransitionType,
        ease: EaseType,
        finished: bool,
    },
    Interval {
        duration: f32,
        elapsed: f32,
        finished: bool,
    },
    Callback {
        target: NodeId,
        signal: String,
        payload: SignalPayload,
        fired: bool,
    },
}

impl TweenStepKind {
    fn reset(&mut self) {
        match self {
            Self::Property {
                from,
                elapsed,
                finished,
                ..
            } => {
                *from = None;
                *elapsed = 0.0;
                *finished = false;
            }
            Self::Interval {
                elapsed, finished, ..
            } => {
                *elapsed = 0.0;
                *finished = false;
            }
            Self::Callback { fired, .. } => {
                *fired = false;
            }
        }
    }

    fn is_finished(&self) -> bool {
        match self {
            Self::Property { finished, .. } => *finished,
            Self::Interval { finished, .. } => *finished,
            Self::Callback { fired, .. } => *fired,
        }
    }
}

/// Composable tween timeline supporting sequential steps, `.parallel()`, intervals,
/// callbacks, and finite/infinite loops.
#[derive(Clone, Debug)]
pub struct Tween2D {
    pub id: u64,
    pub owner: NodeId,
    groups: Vec<Vec<TweenStepKind>>,
    cursor: usize,
    parallel_next: bool,
    paused: bool,
    /// `1` = play once (default), `>1` = fixed loop count, `<0` = infinite.
    loops: i32,
    completed_loops: i32,
    finished: bool,
}

impl Tween2D {
    pub fn new(id: u64, owner: NodeId) -> Self {
        Self {
            id,
            owner,
            groups: Vec::new(),
            cursor: 0,
            parallel_next: false,
            paused: false,
            loops: 1,
            completed_loops: 0,
            finished: false,
        }
    }

    /// Next appended tweener runs in parallel with the previous step group.
    pub fn parallel(&mut self) -> &mut Self {
        self.parallel_next = true;
        self
    }

    /// Explicit barrier so the next step runs sequentially after current group.
    pub fn chain(&mut self) -> &mut Self {
        self.parallel_next = false;
        self
    }

    pub fn set_loops(&mut self, loops: i32) -> &mut Self {
        self.loops = if loops == 0 { 1 } else { loops };
        self
    }

    pub fn pause(&mut self) {
        self.paused = true;
    }

    pub fn resume(&mut self) {
        self.paused = false;
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    fn push_step(&mut self, step: TweenStepKind) {
        if self.parallel_next && !self.groups.is_empty() {
            if let Some(last) = self.groups.last_mut() {
                last.push(step);
            }
        } else {
            self.groups.push(vec![step]);
        }
        self.parallel_next = false;
    }

    pub fn tween_property(
        &mut self,
        target: NodeId,
        prop: TweenProp,
        from: Option<TweenValue>,
        to: TweenValue,
        duration: f32,
        trans: TransitionType,
        ease: EaseType,
    ) -> &mut Self {
        self.push_step(TweenStepKind::Property {
            target,
            prop,
            from,
            to,
            duration: duration.max(0.0),
            elapsed: 0.0,
            trans,
            ease,
            finished: false,
        });
        self
    }

    pub fn tween_interval(&mut self, duration: f32) -> &mut Self {
        self.push_step(TweenStepKind::Interval {
            duration: duration.max(0.0),
            elapsed: 0.0,
            finished: false,
        });
        self
    }

    pub fn tween_callback(
        &mut self,
        target: NodeId,
        signal: impl Into<String>,
        payload: SignalPayload,
    ) -> &mut Self {
        self.push_step(TweenStepKind::Callback {
            target,
            signal: signal.into(),
            payload,
            fired: false,
        });
        self
    }

    fn step(&mut self, dt: f32, tree: &mut SceneTree2D, bus: &mut SignalBus2D) {
        if self.paused || self.finished {
            return;
        }
        if self.owner.is_valid() && tree.get(self.owner).is_none() {
            self.finished = true;
            return;
        }
        if self.groups.is_empty() {
            self.finished = true;
            bus.emit(self.owner, "tween_finished", SignalPayload::Int(self.id as i64));
            return;
        }

        let mut remaining_dt = dt.max(0.0);
        loop {
            if self.cursor >= self.groups.len() {
                self.completed_loops += 1;
                if self.loops < 0 || self.completed_loops < self.loops {
                    self.cursor = 0;
                    for g in &mut self.groups {
                        for s in g {
                            s.reset();
                        }
                    }
                    if remaining_dt <= 1e-6 {
                        break;
                    }
                    continue;
                } else {
                    self.finished = true;
                    bus.emit(self.owner, "tween_finished", SignalPayload::Int(self.id as i64));
                    break;
                }
            }

            let group = &mut self.groups[self.cursor];
            let mut max_overshoot = 0.0_f32;
            for step in group.iter_mut() {
                match step {
                    TweenStepKind::Property {
                        target,
                        prop,
                        from,
                        to,
                        duration,
                        elapsed,
                        trans,
                        ease,
                        finished,
                    } => {
                        if *finished {
                            continue;
                        }
                        if tree.get(*target).is_none() {
                            *finished = true;
                            continue;
                        }
                        if from.is_none() {
                            *from = read_node_prop(tree, *target, prop).or_else(|| Some(to.clone()));
                        }
                        if *duration <= 1e-6 {
                            write_node_prop(tree, *target, prop, to);
                            *elapsed = *duration;
                            *finished = true;
                            max_overshoot = max_overshoot.max(remaining_dt);
                        } else {
                            *elapsed += remaining_dt;
                            let t = (*elapsed / *duration).clamp(0.0, 1.0);
                            let eased = sample_ease(t, *trans, *ease);
                            if let Some(start) = from.as_ref() {
                                let v = start.lerp(to, eased);
                                write_node_prop(tree, *target, prop, &v);
                            }
                            if *elapsed >= *duration {
                                max_overshoot = max_overshoot.max(*elapsed - *duration);
                                *elapsed = *duration;
                                *finished = true;
                            }
                        }
                    }
                    TweenStepKind::Interval {
                        duration,
                        elapsed,
                        finished,
                    } => {
                        if *finished {
                            continue;
                        }
                        *elapsed += remaining_dt;
                        if *elapsed >= *duration {
                            max_overshoot = max_overshoot.max(*elapsed - *duration);
                            *elapsed = *duration;
                            *finished = true;
                        }
                    }
                    TweenStepKind::Callback {
                        target,
                        signal,
                        payload,
                        fired,
                    } => {
                        if !*fired {
                            *fired = true;
                            if !target.is_valid() || tree.get(*target).is_some() {
                                bus.emit(*target, signal.clone(), payload.clone());
                            }
                            max_overshoot = max_overshoot.max(remaining_dt);
                        }
                    }
                }
            }

            if group.iter().all(TweenStepKind::is_finished) {
                self.cursor += 1;
                remaining_dt = max_overshoot;
                if self.cursor < self.groups.len() && remaining_dt <= 1e-6 {
                    // Immediate advance when a 0-length group (e.g., callback) finished at dt=0
                    let next_zero = self.groups[self.cursor]
                        .iter()
                        .all(|s| matches!(s, TweenStepKind::Callback { .. }));
                    if !next_zero {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }
}

/// Manages active [`Tween2D`] timelines against a [`SceneTree2D`].
#[derive(Clone, Debug, Default)]
pub struct TweenManager {
    next_id: u64,
    tweens: Vec<Tween2D>,
}

impl TweenManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_tween(&mut self, owner: NodeId) -> &mut Tween2D {
        self.next_id += 1;
        self.tweens.push(Tween2D::new(self.next_id, owner));
        self.tweens.last_mut().expect("just pushed tween")
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Tween2D> {
        self.tweens.iter_mut().find(|t| t.id == id)
    }

    pub fn active_count(&self) -> usize {
        self.tweens.iter().filter(|t| !t.finished).count()
    }

    pub fn step(&mut self, dt: f32, tree: &mut SceneTree2D, bus: &mut SignalBus2D) {
        for tw in &mut self.tweens {
            tw.step(dt, tree, bus);
        }
        self.tweens.retain(|t| !t.finished);
        tree.propagate_transforms();
    }
}
