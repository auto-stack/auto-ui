//! Action-based input mapping (`age.inputmap/1`) with 120ms input buffer and rebinding (`PLAN-224`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::gamepad::{GamepadAxis, GamepadBtn, GamepadSnapshot};

pub const INPUT_MAP_SCHEMA: &str = "age.inputmap/1";
pub const DEFAULT_BUFFER_SECS: f32 = 0.12;

fn default_deadzone() -> f32 {
    0.20
}

fn default_buffer_secs() -> f32 {
    DEFAULT_BUFFER_SECS
}

/// Physical input binding mapped to a named logical action.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InputBinding {
    Key {
        code: String,
    },
    MouseButton {
        button: String,
    },
    MouseWheel {
        /// `+1` for wheel up, `-1` for wheel down.
        dir: i8,
    },
    GamepadButton {
        button: GamepadBtn,
    },
    GamepadAxis {
        axis: GamepadAxis,
        /// `+1` for positive direction, `-1` for negative direction.
        dir: i8,
        #[serde(default = "default_deadzone")]
        deadzone: f32,
    },
}

/// Serializable input map asset (`age.inputmap/1`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InputMapDoc {
    pub schema: String,
    #[serde(default = "default_buffer_secs")]
    pub buffer_secs: f32,
    pub actions: BTreeMap<String, Vec<InputBinding>>,
}

impl Default for InputMapDoc {
    fn default() -> Self {
        Self::default_rpg_and_platform()
    }
}

impl InputMapDoc {
    pub fn default_rpg_and_platform() -> Self {
        let mut actions = BTreeMap::new();
        actions.insert(
            "move_left".into(),
            vec![
                InputBinding::Key { code: "KeyA".into() },
                InputBinding::Key { code: "ArrowLeft".into() },
                InputBinding::GamepadButton { button: GamepadBtn::DPadLeft },
                InputBinding::GamepadAxis { axis: GamepadAxis::LeftX, dir: -1, deadzone: 0.22 },
            ],
        );
        actions.insert(
            "move_right".into(),
            vec![
                InputBinding::Key { code: "KeyD".into() },
                InputBinding::Key { code: "ArrowRight".into() },
                InputBinding::GamepadButton { button: GamepadBtn::DPadRight },
                InputBinding::GamepadAxis { axis: GamepadAxis::LeftX, dir: 1, deadzone: 0.22 },
            ],
        );
        actions.insert(
            "move_up".into(),
            vec![
                InputBinding::Key { code: "KeyW".into() },
                InputBinding::Key { code: "ArrowUp".into() },
                InputBinding::GamepadButton { button: GamepadBtn::DPadUp },
                InputBinding::GamepadAxis { axis: GamepadAxis::LeftY, dir: -1, deadzone: 0.22 },
            ],
        );
        actions.insert(
            "move_down".into(),
            vec![
                InputBinding::Key { code: "KeyS".into() },
                InputBinding::Key { code: "ArrowDown".into() },
                InputBinding::GamepadButton { button: GamepadBtn::DPadDown },
                InputBinding::GamepadAxis { axis: GamepadAxis::LeftY, dir: 1, deadzone: 0.22 },
            ],
        );
        actions.insert(
            "jump".into(),
            vec![
                InputBinding::Key { code: "Space".into() },
                InputBinding::GamepadButton { button: GamepadBtn::South },
            ],
        );
        actions.insert(
            "interact".into(),
            vec![
                InputBinding::Key { code: "KeyE".into() },
                InputBinding::Key { code: "KeyF".into() },
                InputBinding::Key { code: "KeyJ".into() },
                InputBinding::GamepadButton { button: GamepadBtn::West },
            ],
        );
        actions.insert(
            "toggle_backpack".into(),
            vec![
                InputBinding::Key { code: "Tab".into() },
                InputBinding::Key { code: "KeyI".into() },
                InputBinding::GamepadButton { button: GamepadBtn::North },
            ],
        );
        actions.insert(
            "hotbar_prev".into(),
            vec![
                InputBinding::MouseWheel { dir: 1 },
                InputBinding::GamepadButton { button: GamepadBtn::LeftShoulder },
            ],
        );
        actions.insert(
            "hotbar_next".into(),
            vec![
                InputBinding::MouseWheel { dir: -1 },
                InputBinding::GamepadButton { button: GamepadBtn::RightShoulder },
            ],
        );
        actions.insert(
            "hot_reload".into(),
            vec![InputBinding::Key { code: "F6".into() }],
        );
        Self {
            schema: INPUT_MAP_SCHEMA.into(),
            buffer_secs: DEFAULT_BUFFER_SECS,
            actions,
        }
    }

    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, String> {
        let doc: Self =
            serde_json::from_slice(bytes).map_err(|e| format!("parse inputmap: {e}"))?;
        if doc.schema != INPUT_MAP_SCHEMA {
            return Err(format!("unexpected inputmap schema: {}", doc.schema));
        }
        Ok(doc)
    }

    pub fn load_file(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("read inputmap {}: {e}", path.display()))?;
        Self::from_json_bytes(&bytes)
    }

    pub fn save_file(&self, path: &Path) -> Result<(), String> {
        let json =
            serde_json::to_string_pretty(self).map_err(|e| format!("serialize inputmap: {e}"))?;
        fs::write(path, json).map_err(|e| format!("write inputmap {}: {e}", path.display()))
    }

    pub fn rebind_action(&mut self, action: impl Into<String>, bindings: Vec<InputBinding>) {
        self.actions.insert(action.into(), bindings);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ActionRuntimeState {
    pressed: bool,
    just_pressed: bool,
    just_released: bool,
    strength: f32,
    buffer_remaining: f32,
}

/// Live action evaluator with digital/analog strength, vector helpers, and input buffering.
#[derive(Clone, Debug)]
pub struct InputState2D {
    pub map: InputMapDoc,
    keys_held: BTreeSet<String>,
    mouse_held: BTreeSet<String>,
    wheel_delta: i8,
    gamepad: GamepadSnapshot,
    actions: BTreeMap<String, ActionRuntimeState>,
}

impl Default for InputState2D {
    fn default() -> Self {
        Self::new(InputMapDoc::default())
    }
}

impl InputState2D {
    pub fn new(map: InputMapDoc) -> Self {
        Self {
            map,
            keys_held: BTreeSet::new(),
            mouse_held: BTreeSet::new(),
            wheel_delta: 0,
            gamepad: GamepadSnapshot::default(),
            actions: BTreeMap::new(),
        }
    }

    pub fn reload_map(&mut self, map: InputMapDoc) {
        self.map = map;
    }

    pub fn set_key(&mut self, code: &str, down: bool) {
        if down {
            self.keys_held.insert(code.to_string());
        } else {
            self.keys_held.remove(code);
        }
    }

    pub fn set_mouse_button(&mut self, button: &str, down: bool) {
        if down {
            self.mouse_held.insert(button.to_string());
        } else {
            self.mouse_held.remove(button);
        }
    }

    pub fn push_wheel_step(&mut self, delta: i8) {
        if delta > 0 {
            self.wheel_delta = 1;
        } else if delta < 0 {
            self.wheel_delta = -1;
        }
    }

    pub fn set_gamepad(&mut self, snapshot: GamepadSnapshot) {
        self.gamepad = snapshot;
    }

    pub fn clear_held(&mut self) {
        self.keys_held.clear();
        self.mouse_held.clear();
        self.wheel_delta = 0;
        self.gamepad = GamepadSnapshot::default();
    }

    /// Evaluate all mapped actions for the current tick, updating `just_pressed`,
    /// `just_released`, and input buffer timers. Clears transient wheel pulse afterward.
    pub fn step(&mut self, dt: f32) {
        let buffer_window = self.map.buffer_secs.max(0.0);
        let action_names: Vec<String> = self.map.actions.keys().cloned().collect();
        for name in action_names {
            let strength = self.eval_action_strength(&name);
            let now_pressed = strength > 0.0;
            let entry = self.actions.entry(name).or_default();
            entry.just_pressed = now_pressed && !entry.pressed;
            entry.just_released = !now_pressed && entry.pressed;
            entry.pressed = now_pressed;
            entry.strength = strength;
            if entry.just_pressed {
                entry.buffer_remaining = buffer_window;
            } else if dt > 0.0 {
                entry.buffer_remaining = (entry.buffer_remaining - dt).max(0.0);
            }
        }
        self.wheel_delta = 0;
    }

    fn eval_action_strength(&self, action: &str) -> f32 {
        let Some(bindings) = self.map.actions.get(action) else {
            return 0.0;
        };
        let mut max_s = 0.0_f32;
        for b in bindings {
            let s = match b {
                InputBinding::Key { code } => {
                    if self.keys_held.contains(code) {
                        1.0
                    } else {
                        0.0
                    }
                }
                InputBinding::MouseButton { button } => {
                    if self.mouse_held.contains(button) {
                        1.0
                    } else {
                        0.0
                    }
                }
                InputBinding::MouseWheel { dir } => {
                    if *dir != 0 && self.wheel_delta.signum() == dir.signum() {
                        1.0
                    } else {
                        0.0
                    }
                }
                InputBinding::GamepadButton { button } => {
                    if self.gamepad.connected && self.gamepad.buttons.contains(button) {
                        1.0
                    } else {
                        0.0
                    }
                }
                InputBinding::GamepadAxis {
                    axis,
                    dir,
                    deadzone,
                } => {
                    if !self.gamepad.connected || *dir == 0 {
                        0.0
                    } else {
                        let raw = self.gamepad.axis(*axis);
                        let signed = if *dir > 0 { raw } else { -raw };
                        let dz = deadzone.clamp(0.0, 0.95);
                        if signed <= dz {
                            0.0
                        } else {
                            ((signed - dz) / (1.0 - dz)).clamp(0.0, 1.0)
                        }
                    }
                }
            };
            if s > max_s {
                max_s = s;
            }
        }
        max_s
    }

    pub fn is_action_pressed(&self, action: &str) -> bool {
        self.actions.get(action).is_some_and(|s| s.pressed)
    }

    pub fn is_action_just_pressed(&self, action: &str) -> bool {
        self.actions.get(action).is_some_and(|s| s.just_pressed)
    }

    pub fn is_action_just_released(&self, action: &str) -> bool {
        self.actions.get(action).is_some_and(|s| s.just_released)
    }

    pub fn action_strength(&self, action: &str) -> f32 {
        self.actions.get(action).map_or(0.0, |s| s.strength)
    }

    pub fn get_axis(&self, neg_action: &str, pos_action: &str) -> f32 {
        (self.action_strength(pos_action) - self.action_strength(neg_action)).clamp(-1.0, 1.0)
    }

    pub fn get_vector(&self, neg_x: &str, pos_x: &str, neg_y: &str, pos_y: &str) -> [f32; 2] {
        let mut x = self.get_axis(neg_x, pos_x);
        let mut y = self.get_axis(neg_y, pos_y);
        let len2 = x * x + y * y;
        if len2 > 1.0 {
            let inv = 1.0 / len2.sqrt();
            x *= inv;
            y *= inv;
        }
        [x, y]
    }

    pub fn is_buffered(&self, action: &str) -> bool {
        self.actions
            .get(action)
            .is_some_and(|s| s.buffer_remaining > 0.0)
    }

    /// Consume a buffered action press once (returns `true` if within buffer window).
    pub fn consume_buffered(&mut self, action: &str) -> bool {
        if let Some(st) = self.actions.get_mut(action) {
            if st.buffer_remaining > 0.0 {
                st.buffer_remaining = 0.0;
                return true;
            }
        }
        false
    }
}
