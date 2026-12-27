//! Typed Native/FFI Script 3.0 host bridge (`age2d.script3`) for [`super::Window2dSession`].
//!
//! Bridges all 44 typed `node2d.*`, `vec2.*`, `state.*`, `phys2d.*`, `coro.*`, and `fx2d.*`
//! AutoVM host calls directly against live 2D scene/physics/state/coroutine data, with
//! zero-copy `StrView` input support and deterministic save/load serialization.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use ace_av_core::age_gfx::{AgeGfxFault, AgeGfxHost, AgeGfxReturn};
use ace_av_core::contract::{StrHandle, StrViewSrc, Value};
use serde::{Deserialize, Serialize};

fn default_next_node_id() -> i32 {
    1
}

/// Serializable persistent value stored per node handle by `state.*` FFI calls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "val")]
pub enum Script3Val {
    I32(i32),
    F32(f32),
    Str(String),
}

impl Script3Val {
    pub fn display_value(&self) -> String {
        match self {
            Self::I32(v) => v.to_string(),
            Self::F32(v) => format!("{v:.3}"),
            Self::Str(s) => format!("{s:?}"),
        }
    }
}

/// Persistent cross-frame coroutine wait/stage record keyed by `"<node_id>:<tag>"`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CoroWaitState {
    #[serde(default)]
    pub stage: i32,
    #[serde(default)]
    pub wait_frames: i32,
    #[serde(default)]
    pub wait_sec: f32,
}

/// Full serializable Script 3.0 state persisted inside save slots alongside gameplay state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Script3RuntimeState {
    #[serde(default)]
    pub node_ids: BTreeMap<String, i32>,
    #[serde(default = "default_next_node_id")]
    pub next_node_id: i32,
    #[serde(default)]
    pub node_kv: BTreeMap<i32, BTreeMap<String, Script3Val>>,
    #[serde(default)]
    pub coros: BTreeMap<String, CoroWaitState>,
}

impl Default for Script3RuntimeState {
    fn default() -> Self {
        Self {
            node_ids: BTreeMap::new(),
            next_node_id: 1,
            node_kv: BTreeMap::new(),
            coros: BTreeMap::new(),
        }
    }
}

impl Script3RuntimeState {
    pub fn ensure_node_id(&mut self, name: &str) -> i32 {
        if let Some(&id) = self.node_ids.get(name) {
            return id;
        }
        let id = self.next_node_id.max(1);
        self.next_node_id = id + 1;
        self.node_ids.insert(name.to_string(), id);
        id
    }

    pub fn coro_key(node_id: i32, tag: &str) -> String {
        format!("{node_id}:{tag}")
    }

    pub fn advance_coros(&mut self, dt: f32) {
        let step_dt = dt.max(0.0);
        for coro in self.coros.values_mut() {
            if coro.wait_frames > 0 {
                coro.wait_frames = (coro.wait_frames - 1).max(0);
            }
            if coro.wait_sec > 0.0 {
                coro.wait_sec = (coro.wait_sec - step_dt).max(0.0);
            }
        }
    }

    pub fn total_keys(&self) -> usize {
        self.node_kv.values().map(|m| m.len()).sum()
    }

    pub fn active_coros(&self) -> usize {
        self.coros.len()
    }
}

#[derive(Clone, Debug)]
pub struct Script3NodeRecord {
    pub id: i32,
    pub name: String,
    pub tag: String,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub rot: f32,
    pub hp: i32,
    pub anim: String,
    pub visible: bool,
    pub dirty_pos: bool,
    pub dirty_vel: bool,
    pub dirty_rot: bool,
    pub dirty_hp: bool,
    pub dirty_anim: bool,
    pub dirty_visible: bool,
}

#[derive(Clone, Debug)]
pub struct Script3ColliderAabb {
    #[allow(dead_code)]
    pub tag: String,
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

#[derive(Clone, Debug)]
pub enum Script3FxEvent {
    SpawnBurst {
        x: f32,
        y: f32,
        preset: String,
        count: i32,
    },
    CameraShake {
        amp: f32,
        #[allow(dead_code)]
        sec: f32,
    },
    PlaySfx {
        cue: String,
        #[allow(dead_code)]
        vol: f32,
    },
    FlashTint {
        id: i32,
        hex_rgb: String,
        sec: f32,
    },
}

#[derive(Clone, Debug, Default)]
pub struct Script3BridgeShared {
    pub self_id: i32,
    pub nodes: Vec<Script3NodeRecord>,
    pub colliders: Vec<Script3ColliderAabb>,
    pub state: Script3RuntimeState,
    pub emitted_signals: Vec<(i32, String)>,
    pub fx_events: Vec<Script3FxEvent>,
    pub calls_executed: usize,
}

impl Script3BridgeShared {
    fn find_node(&self, id: i32) -> Option<&Script3NodeRecord> {
        self.nodes.iter().find(|n| n.id == id)
    }

    fn find_node_mut(&mut self, id: i32) -> Option<&mut Script3NodeRecord> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    fn raycast_closest(&self, ox: f32, oy: f32, dx: f32, dy: f32, max_dist: f32) -> Option<f32> {
        let len = (dx * dx + dy * dy).sqrt();
        if len <= 1e-6 || max_dist <= 0.0 {
            return None;
        }
        let ux = dx / len;
        let uy = dy / len;
        let mut best: Option<f32> = None;

        for box_c in &self.colliders {
            if let Some(t) = ray_aabb_toi(ox, oy, ux, uy, max_dist, box_c.min_x, box_c.min_y, box_c.max_x, box_c.max_y) {
                if best.is_none_or(|b| t < b) {
                    best = Some(t);
                }
            }
        }
        for n in &self.nodes {
            if n.id == self.self_id || !n.visible {
                continue;
            }
            if let Some(t) = ray_aabb_toi(ox, oy, ux, uy, max_dist, n.x - 0.35, n.y - 0.35, n.x + 0.35, n.y + 0.35) {
                if best.is_none_or(|b| t < b) {
                    best = Some(t);
                }
            }
        }
        best
    }
}

fn ray_aabb_toi(
    ox: f32,
    oy: f32,
    ux: f32,
    uy: f32,
    max_dist: f32,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
) -> Option<f32> {
    let mut tmin = 0.0_f32;
    let mut tmax = max_dist;
    for (o, d, bmin, bmax) in [(ox, ux, min_x, max_x), (oy, uy, min_y, max_y)] {
        if d.abs() < 1e-6 {
            if o < bmin || o > bmax {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (bmin - o) * inv;
            let mut t2 = (bmax - o) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    if tmin >= 0.0 && tmin <= max_dist {
        Some(tmin)
    } else {
        None
    }
}

pub fn extract_av_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::Str(h)) => String::from_utf8_lossy(h.bytes()).into_owned(),
        Some(Value::StrView(sv)) => {
            let bytes = match &sv.src {
                StrViewSrc::Share(h) => h.bytes(),
                StrViewSrc::Static { buf } => &buf[..],
            };
            let full = String::from_utf8_lossy(bytes);
            full.chars()
                .skip(sv.start as usize)
                .take((sv.end.saturating_sub(sv.start)) as usize)
                .collect()
        }
        Some(Value::I32(i)) => i.to_string(),
        Some(Value::F32(f)) => f.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn extract_i32(v: Option<&Value>, def: i32) -> i32 {
    match v {
        Some(Value::I32(i)) => *i,
        Some(Value::I64(i)) => *i as i32,
        Some(Value::F32(f)) => *f as i32,
        Some(Value::Bool(b)) => i32::from(*b),
        _ => def,
    }
}

fn extract_f32(v: Option<&Value>, def: f32) -> f32 {
    match v {
        Some(Value::F32(f)) => *f,
        Some(Value::F64(f)) => *f as f32,
        Some(Value::I32(i)) => *i as f32,
        _ => def,
    }
}

fn extract_bool(v: Option<&Value>, def: bool) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::I32(i)) => *i != 0,
        _ => def,
    }
}

fn make_av_str(s: &str) -> Value {
    Value::Str(StrHandle::detached(s.as_bytes().to_vec().into_boxed_slice()))
}

pub fn parse_hex_rgba(hex: &str) -> [f32; 4] {
    let clean = hex.trim().trim_start_matches('#');
    let r = clean.get(0..2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(255) as f32 / 255.0;
    let g = clean.get(2..4).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(255) as f32 / 255.0;
    let b = clean.get(4..6).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(255) as f32 / 255.0;
    let a = clean.get(6..8).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(255) as f32 / 255.0;
    [r, g, b, a]
}

/// Host implementation of `age2d.script3` ops operating synchronously over `Script3BridgeShared`.
pub struct Script3WorldBridge {
    pub shared: Rc<RefCell<Script3BridgeShared>>,
}

impl AgeGfxHost for Script3WorldBridge {
    fn dispatch(&mut self, symbol: &str, args: &[Value]) -> Result<AgeGfxReturn, AgeGfxFault> {
        let mut s = self.shared.borrow_mut();
        s.calls_executed += 1;
        match symbol {
            // --- Node2D ---
            "age.node2d.self_id.v1" => Ok(AgeGfxReturn::Scalar(Value::I32(s.self_id))),
            "age.node2d.find.v1" => {
                let name = extract_av_str(args.first());
                let id = s
                    .nodes
                    .iter()
                    .find(|n| n.name == name)
                    .map(|n| n.id)
                    .unwrap_or(0);
                Ok(AgeGfxReturn::Scalar(Value::I32(id)))
            }
            "age.node2d.get_x.v1" => {
                let id = extract_i32(args.first(), 0);
                let val = s.find_node(id).map(|n| n.x).unwrap_or(0.0);
                Ok(AgeGfxReturn::Scalar(Value::F32(val)))
            }
            "age.node2d.get_y.v1" => {
                let id = extract_i32(args.first(), 0);
                let val = s.find_node(id).map(|n| n.y).unwrap_or(0.0);
                Ok(AgeGfxReturn::Scalar(Value::F32(val)))
            }
            "age.node2d.set_pos.v1" => {
                let id = extract_i32(args.first(), 0);
                let x = extract_f32(args.get(1), 0.0);
                let y = extract_f32(args.get(2), 0.0);
                let ok = if let Some(n) = s.find_node_mut(id) {
                    n.x = x;
                    n.y = y;
                    n.dirty_pos = true;
                    true
                } else {
                    false
                };
                Ok(AgeGfxReturn::Scalar(Value::Bool(ok)))
            }
            "age.node2d.move_by.v1" => {
                let id = extract_i32(args.first(), 0);
                let dx = extract_f32(args.get(1), 0.0);
                let dy = extract_f32(args.get(2), 0.0);
                let ok = if let Some(n) = s.find_node_mut(id) {
                    n.x += dx;
                    n.y += dy;
                    n.dirty_pos = true;
                    true
                } else {
                    false
                };
                Ok(AgeGfxReturn::Scalar(Value::Bool(ok)))
            }
            "age.node2d.get_vx.v1" => {
                let id = extract_i32(args.first(), 0);
                let val = s.find_node(id).map(|n| n.vx).unwrap_or(0.0);
                Ok(AgeGfxReturn::Scalar(Value::F32(val)))
            }
            "age.node2d.get_vy.v1" => {
                let id = extract_i32(args.first(), 0);
                let val = s.find_node(id).map(|n| n.vy).unwrap_or(0.0);
                Ok(AgeGfxReturn::Scalar(Value::F32(val)))
            }
            "age.node2d.set_vel.v1" => {
                let id = extract_i32(args.first(), 0);
                let vx = extract_f32(args.get(1), 0.0);
                let vy = extract_f32(args.get(2), 0.0);
                let ok = if let Some(n) = s.find_node_mut(id) {
                    n.vx = vx;
                    n.vy = vy;
                    n.dirty_vel = true;
                    true
                } else {
                    false
                };
                Ok(AgeGfxReturn::Scalar(Value::Bool(ok)))
            }
            "age.node2d.set_rot.v1" => {
                let id = extract_i32(args.first(), 0);
                let rad = extract_f32(args.get(1), 0.0);
                let ok = if let Some(n) = s.find_node_mut(id) {
                    n.rot = rad;
                    n.dirty_rot = true;
                    true
                } else {
                    false
                };
                Ok(AgeGfxReturn::Scalar(Value::Bool(ok)))
            }
            "age.node2d.get_hp.v1" => {
                let id = extract_i32(args.first(), 0);
                let val = s.find_node(id).map(|n| n.hp).unwrap_or(0);
                Ok(AgeGfxReturn::Scalar(Value::I32(val)))
            }
            "age.node2d.set_hp.v1" => {
                let id = extract_i32(args.first(), 0);
                let hp = extract_i32(args.get(1), 0);
                let res = if let Some(n) = s.find_node_mut(id) {
                    n.hp = hp;
                    n.dirty_hp = true;
                    n.hp
                } else {
                    0
                };
                Ok(AgeGfxReturn::Scalar(Value::I32(res)))
            }
            "age.node2d.set_anim.v1" => {
                let id = extract_i32(args.first(), 0);
                let clip = extract_av_str(args.get(1));
                let ok = if let Some(n) = s.find_node_mut(id) {
                    n.anim = clip;
                    n.dirty_anim = true;
                    true
                } else {
                    false
                };
                Ok(AgeGfxReturn::Scalar(Value::Bool(ok)))
            }
            "age.node2d.set_visible.v1" => {
                let id = extract_i32(args.first(), 0);
                let vis = extract_bool(args.get(1), true);
                let ok = if let Some(n) = s.find_node_mut(id) {
                    n.visible = vis;
                    n.dirty_visible = true;
                    true
                } else {
                    false
                };
                Ok(AgeGfxReturn::Scalar(Value::Bool(ok)))
            }
            "age.node2d.emit_signal.v1" => {
                let id = extract_i32(args.first(), 0);
                let sig = extract_av_str(args.get(1));
                if !sig.is_empty() {
                    s.emitted_signals.push((id, sig));
                    Ok(AgeGfxReturn::Scalar(Value::Bool(true)))
                } else {
                    Ok(AgeGfxReturn::Scalar(Value::Bool(false)))
                }
            }
            // --- Vec2 ---
            "age.vec2.len.v1" => {
                let x = extract_f32(args.first(), 0.0);
                let y = extract_f32(args.get(1), 0.0);
                Ok(AgeGfxReturn::Scalar(Value::F32((x * x + y * y).sqrt())))
            }
            "age.vec2.dist.v1" => {
                let ax = extract_f32(args.first(), 0.0);
                let ay = extract_f32(args.get(1), 0.0);
                let bx = extract_f32(args.get(2), 0.0);
                let by = extract_f32(args.get(3), 0.0);
                let dx = bx - ax;
                let dy = by - ay;
                Ok(AgeGfxReturn::Scalar(Value::F32((dx * dx + dy * dy).sqrt())))
            }
            "age.vec2.angle.v1" => {
                let dx = extract_f32(args.first(), 0.0);
                let dy = extract_f32(args.get(1), 0.0);
                Ok(AgeGfxReturn::Scalar(Value::F32(dy.atan2(dx))))
            }
            "age.vec2.norm_x.v1" => {
                let x = extract_f32(args.first(), 0.0);
                let y = extract_f32(args.get(1), 0.0);
                let l = (x * x + y * y).sqrt();
                Ok(AgeGfxReturn::Scalar(Value::F32(if l > 1e-6 { x / l } else { 0.0 })))
            }
            "age.vec2.norm_y.v1" => {
                let x = extract_f32(args.first(), 0.0);
                let y = extract_f32(args.get(1), 0.0);
                let l = (x * x + y * y).sqrt();
                Ok(AgeGfxReturn::Scalar(Value::F32(if l > 1e-6 { y / l } else { 0.0 })))
            }
            "age.vec2.lerp.v1" => {
                let a = extract_f32(args.first(), 0.0);
                let b = extract_f32(args.get(1), 0.0);
                let t = extract_f32(args.get(2), 0.0);
                Ok(AgeGfxReturn::Scalar(Value::F32(a + (b - a) * t)))
            }
            "age.vec2.clamp.v1" => {
                let v = extract_f32(args.first(), 0.0);
                let lo = extract_f32(args.get(1), 0.0);
                let hi = extract_f32(args.get(2), 1.0);
                let (min_v, max_v) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                Ok(AgeGfxReturn::Scalar(Value::F32(v.clamp(min_v, max_v))))
            }
            // --- Persistent State ---
            "age.state.get_i32.v1" => {
                let id = extract_i32(args.first(), 0);
                let key = extract_av_str(args.get(1));
                let def = extract_i32(args.get(2), 0);
                let v = match s.state.node_kv.get(&id).and_then(|m| m.get(&key)) {
                    Some(Script3Val::I32(i)) => *i,
                    Some(Script3Val::F32(f)) => *f as i32,
                    _ => def,
                };
                Ok(AgeGfxReturn::Scalar(Value::I32(v)))
            }
            "age.state.set_i32.v1" => {
                let id = extract_i32(args.first(), 0);
                let key = extract_av_str(args.get(1));
                let val = extract_i32(args.get(2), 0);
                s.state
                    .node_kv
                    .entry(id)
                    .or_default()
                    .insert(key, Script3Val::I32(val));
                Ok(AgeGfxReturn::Scalar(Value::I32(val)))
            }
            "age.state.get_f32.v1" => {
                let id = extract_i32(args.first(), 0);
                let key = extract_av_str(args.get(1));
                let def = extract_f32(args.get(2), 0.0);
                let v = match s.state.node_kv.get(&id).and_then(|m| m.get(&key)) {
                    Some(Script3Val::F32(f)) => *f,
                    Some(Script3Val::I32(i)) => *i as f32,
                    _ => def,
                };
                Ok(AgeGfxReturn::Scalar(Value::F32(v)))
            }
            "age.state.set_f32.v1" => {
                let id = extract_i32(args.first(), 0);
                let key = extract_av_str(args.get(1));
                let val = extract_f32(args.get(2), 0.0);
                s.state
                    .node_kv
                    .entry(id)
                    .or_default()
                    .insert(key, Script3Val::F32(val));
                Ok(AgeGfxReturn::Scalar(Value::F32(val)))
            }
            "age.state.get_str.v1" => {
                let id = extract_i32(args.first(), 0);
                let key = extract_av_str(args.get(1));
                let def = extract_av_str(args.get(2));
                let v = match s.state.node_kv.get(&id).and_then(|m| m.get(&key)) {
                    Some(Script3Val::Str(st)) => st.clone(),
                    _ => def,
                };
                Ok(AgeGfxReturn::Scalar(make_av_str(&v)))
            }
            "age.state.set_str.v1" => {
                let id = extract_i32(args.first(), 0);
                let key = extract_av_str(args.get(1));
                let val = extract_av_str(args.get(2));
                s.state
                    .node_kv
                    .entry(id)
                    .or_default()
                    .insert(key, Script3Val::Str(val));
                Ok(AgeGfxReturn::Scalar(Value::Bool(true)))
            }
            "age.state.has.v1" => {
                let id = extract_i32(args.first(), 0);
                let key = extract_av_str(args.get(1));
                let present = s
                    .state
                    .node_kv
                    .get(&id)
                    .is_some_and(|m| m.contains_key(&key));
                Ok(AgeGfxReturn::Scalar(Value::Bool(present)))
            }
            "age.state.remove.v1" => {
                let id = extract_i32(args.first(), 0);
                let key = extract_av_str(args.get(1));
                let removed = s
                    .state
                    .node_kv
                    .get_mut(&id)
                    .is_some_and(|m| m.remove(&key).is_some());
                Ok(AgeGfxReturn::Scalar(Value::Bool(removed)))
            }
            // --- Physics 2D ---
            "age.phys2d.raycast_hit.v1" => {
                let ox = extract_f32(args.first(), 0.0);
                let oy = extract_f32(args.get(1), 0.0);
                let dx = extract_f32(args.get(2), 1.0);
                let dy = extract_f32(args.get(3), 0.0);
                let max_d = extract_f32(args.get(4), 0.0);
                Ok(AgeGfxReturn::Scalar(Value::Bool(
                    s.raycast_closest(ox, oy, dx, dy, max_d).is_some(),
                )))
            }
            "age.phys2d.raycast_dist.v1" => {
                let ox = extract_f32(args.first(), 0.0);
                let oy = extract_f32(args.get(1), 0.0);
                let dx = extract_f32(args.get(2), 1.0);
                let dy = extract_f32(args.get(3), 0.0);
                let max_d = extract_f32(args.get(4), 0.0);
                let d = s.raycast_closest(ox, oy, dx, dy, max_d).unwrap_or(max_d);
                Ok(AgeGfxReturn::Scalar(Value::F32(d)))
            }
            "age.phys2d.overlap_circle_count.v1" => {
                let cx = extract_f32(args.first(), 0.0);
                let cy = extract_f32(args.get(1), 0.0);
                let r = extract_f32(args.get(2), 0.0).max(0.0);
                let r2 = r * r;
                let count = s
                    .nodes
                    .iter()
                    .filter(|n| n.visible && (n.x - cx) * (n.x - cx) + (n.y - cy) * (n.y - cy) <= r2)
                    .count() as i32;
                Ok(AgeGfxReturn::Scalar(Value::I32(count)))
            }
            "age.phys2d.nearest_tag_id.v1" => {
                let cx = extract_f32(args.first(), 0.0);
                let cy = extract_f32(args.get(1), 0.0);
                let r = extract_f32(args.get(2), 0.0).max(0.0);
                let tag = extract_av_str(args.get(3));
                let mut best_id = 0;
                let mut best_d2 = r * r;
                for n in &s.nodes {
                    if !n.visible {
                        continue;
                    }
                    if !tag.is_empty() && n.tag != tag && n.name != tag {
                        continue;
                    }
                    let d2 = (n.x - cx) * (n.x - cx) + (n.y - cy) * (n.y - cy);
                    if d2 <= best_d2 {
                        best_d2 = d2;
                        best_id = n.id;
                    }
                }
                Ok(AgeGfxReturn::Scalar(Value::I32(best_id)))
            }
            // --- Coroutines ---
            "age.coro.wait_frames.v1" => {
                let id = extract_i32(args.first(), 0);
                let tag = extract_av_str(args.get(1));
                let frames = extract_i32(args.get(2), 0).max(0);
                let key = Script3RuntimeState::coro_key(id, &tag);
                let entry = s.state.coros.entry(key).or_default();
                entry.wait_frames = frames;
                Ok(AgeGfxReturn::Scalar(Value::Bool(true)))
            }
            "age.coro.wait_sec.v1" => {
                let id = extract_i32(args.first(), 0);
                let tag = extract_av_str(args.get(1));
                let sec = extract_f32(args.get(2), 0.0).max(0.0);
                let key = Script3RuntimeState::coro_key(id, &tag);
                let entry = s.state.coros.entry(key).or_default();
                entry.wait_sec = sec;
                Ok(AgeGfxReturn::Scalar(Value::Bool(true)))
            }
            "age.coro.stage.v1" => {
                let id = extract_i32(args.first(), 0);
                let tag = extract_av_str(args.get(1));
                let key = Script3RuntimeState::coro_key(id, &tag);
                let stage = s.state.coros.get(&key).map(|c| c.stage).unwrap_or(0);
                Ok(AgeGfxReturn::Scalar(Value::I32(stage)))
            }
            "age.coro.set_stage.v1" => {
                let id = extract_i32(args.first(), 0);
                let tag = extract_av_str(args.get(1));
                let stage = extract_i32(args.get(2), 0);
                let key = Script3RuntimeState::coro_key(id, &tag);
                let entry = s.state.coros.entry(key).or_default();
                entry.stage = stage;
                Ok(AgeGfxReturn::Scalar(Value::I32(stage)))
            }
            "age.coro.is_ready.v1" => {
                let id = extract_i32(args.first(), 0);
                let tag = extract_av_str(args.get(1));
                let key = Script3RuntimeState::coro_key(id, &tag);
                let ready = s
                    .state
                    .coros
                    .get(&key)
                    .is_none_or(|c| c.wait_frames <= 0 && c.wait_sec <= 0.0);
                Ok(AgeGfxReturn::Scalar(Value::Bool(ready)))
            }
            "age.coro.reset.v1" => {
                let id = extract_i32(args.first(), 0);
                let tag = extract_av_str(args.get(1));
                let key = Script3RuntimeState::coro_key(id, &tag);
                s.state.coros.remove(&key);
                Ok(AgeGfxReturn::Scalar(Value::Bool(true)))
            }
            // --- FX 2D ---
            "age.fx2d.spawn_burst.v1" => {
                let x = extract_f32(args.first(), 0.0);
                let y = extract_f32(args.get(1), 0.0);
                let preset = extract_av_str(args.get(2));
                let count = extract_i32(args.get(3), 8);
                s.fx_events
                    .push(Script3FxEvent::SpawnBurst { x, y, preset, count });
                Ok(AgeGfxReturn::Scalar(Value::Bool(true)))
            }
            "age.fx2d.camera_shake.v1" => {
                let amp = extract_f32(args.first(), 0.25);
                let sec = extract_f32(args.get(1), 0.2);
                s.fx_events.push(Script3FxEvent::CameraShake { amp, sec });
                Ok(AgeGfxReturn::Scalar(Value::Bool(true)))
            }
            "age.fx2d.play_sfx.v1" => {
                let cue = extract_av_str(args.first());
                let vol = extract_f32(args.get(1), 1.0);
                s.fx_events.push(Script3FxEvent::PlaySfx { cue, vol });
                Ok(AgeGfxReturn::Scalar(Value::Bool(true)))
            }
            "age.fx2d.flash_tint.v1" => {
                let id = extract_i32(args.first(), 0);
                let hex_rgb = extract_av_str(args.get(1));
                let sec = extract_f32(args.get(2), 0.2);
                s.fx_events
                    .push(Script3FxEvent::FlashTint { id, hex_rgb, sec });
                Ok(AgeGfxReturn::Scalar(Value::Bool(true)))
            }
            other => Err(AgeGfxFault::new(
                "script3.unknown-op",
                format!("unhandled Script 3.0 host symbol `{other}`"),
            )),
        }
    }
}

/// RAII guard installing a [`Script3WorldBridge`] into thread-local AutoVM host slot
/// and restoring any prior slot on drop.
pub struct Script3HostGuard {
    previous: Option<Box<dyn AgeGfxHost>>,
}

impl Script3HostGuard {
    pub fn install(shared: Rc<RefCell<Script3BridgeShared>>) -> Self {
        Self::install_host(Box::new(Script3WorldBridge { shared }))
    }

    pub(super) fn install_host(host: Box<dyn AgeGfxHost>) -> Self {
        Self { previous: ace_av_core::age_gfx::install(host) }
    }
}

impl Drop for Script3HostGuard {
    fn drop(&mut self) {
        let _ = ace_av_core::age_gfx::uninstall();
        if let Some(prev) = self.previous.take() {
            let _ = ace_av_core::age_gfx::install(prev);
        }
    }
}
