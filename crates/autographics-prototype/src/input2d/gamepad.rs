//! Pluggable 2D gamepad backend with native Windows XInput FFI + deterministic Mock (`PLAN-224`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GamepadBtn {
    South,
    East,
    West,
    North,
    LeftShoulder,
    RightShoulder,
    Back,
    Start,
    LeftThumb,
    RightThumb,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GamepadAxis {
    LeftX,
    LeftY,
    RightX,
    RightY,
    LeftTrigger,
    RightTrigger,
}

impl GamepadAxis {
    pub fn index(self) -> usize {
        match self {
            Self::LeftX => 0,
            Self::LeftY => 1,
            Self::RightX => 2,
            Self::RightY => 3,
            Self::LeftTrigger => 4,
            Self::RightTrigger => 5,
        }
    }
}

/// Polled snapshot of a single gamepad's digital buttons and normalized analog axes.
///
/// Thumbstick axes follow 2D screen coordinates (`LeftX`: -1 left..+1 right,
/// `LeftY`: -1 up..+1 down). Triggers range `[0.0, 1.0]`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GamepadSnapshot {
    pub connected: bool,
    #[serde(default)]
    pub buttons: BTreeSet<GamepadBtn>,
    #[serde(default)]
    pub axes: [f32; 6],
}

impl GamepadSnapshot {
    pub fn axis(&self, axis: GamepadAxis) -> f32 {
        self.axes[axis.index()]
    }
}

pub trait GamepadBackend: Send {
    fn poll(&mut self) -> GamepadSnapshot;
}

/// Deterministic gamepad backend for headless tests & CI scripts.
#[derive(Clone, Debug, Default)]
pub struct MockGamepadBackend {
    pub snapshot: GamepadSnapshot,
}

impl MockGamepadBackend {
    pub fn new(connected: bool) -> Self {
        Self {
            snapshot: GamepadSnapshot {
                connected,
                ..Default::default()
            },
        }
    }
}

impl GamepadBackend for MockGamepadBackend {
    fn poll(&mut self) -> GamepadSnapshot {
        self.snapshot.clone()
    }
}

/// Fallback backend for non-Windows targets when no hardware daemon is bound.
#[derive(Clone, Debug, Default)]
pub struct NullGamepadBackend;

impl GamepadBackend for NullGamepadBackend {
    fn poll(&mut self) -> GamepadSnapshot {
        GamepadSnapshot::default()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct XInputGamepadRaw {
    pub w_buttons: u16,
    pub b_left_trigger: u8,
    pub b_right_trigger: u8,
    pub s_thumb_lx: i16,
    pub s_thumb_ly: i16,
    pub s_thumb_rx: i16,
    pub s_thumb_ry: i16,
}

pub fn normalize_xinput_thumb(raw: i16, deadzone: f32) -> f32 {
    let f = if raw < 0 {
        (raw as f32) / 32768.0
    } else {
        (raw as f32) / 32767.0
    };
    let mag = f.abs();
    let dz = deadzone.clamp(0.0, 0.95);
    if mag <= dz {
        0.0
    } else {
        ((mag - dz) / (1.0 - dz)).clamp(0.0, 1.0) * f.signum()
    }
}

pub fn decode_xinput_raw(raw: &XInputGamepadRaw, deadzone: f32) -> GamepadSnapshot {
    let mut buttons = BTreeSet::new();
    let table: [(u16, GamepadBtn); 14] = [
        (0x0001, GamepadBtn::DPadUp),
        (0x0002, GamepadBtn::DPadDown),
        (0x0004, GamepadBtn::DPadLeft),
        (0x0008, GamepadBtn::DPadRight),
        (0x0010, GamepadBtn::Start),
        (0x0020, GamepadBtn::Back),
        (0x0040, GamepadBtn::LeftThumb),
        (0x0080, GamepadBtn::RightThumb),
        (0x0100, GamepadBtn::LeftShoulder),
        (0x0200, GamepadBtn::RightShoulder),
        (0x1000, GamepadBtn::South),
        (0x2000, GamepadBtn::East),
        (0x4000, GamepadBtn::West),
        (0x8000, GamepadBtn::North),
    ];
    for (mask, btn) in table {
        if raw.w_buttons & mask != 0 {
            buttons.insert(btn);
        }
    }
    let axes = [
        normalize_xinput_thumb(raw.s_thumb_lx, deadzone),
        -normalize_xinput_thumb(raw.s_thumb_ly, deadzone),
        normalize_xinput_thumb(raw.s_thumb_rx, deadzone),
        -normalize_xinput_thumb(raw.s_thumb_ry, deadzone),
        (raw.b_left_trigger as f32 / 255.0).clamp(0.0, 1.0),
        (raw.b_right_trigger as f32 / 255.0).clamp(0.0, 1.0),
    ];
    GamepadSnapshot {
        connected: true,
        buttons,
        axes,
    }
}

#[cfg(windows)]
mod win_xinput {
    use std::ffi::{c_char, c_void};

    use super::{decode_xinput_raw, GamepadBackend, GamepadSnapshot, XInputGamepadRaw};

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct XInputStateRaw {
        dw_packet_number: u32,
        gamepad: XInputGamepadRaw,
    }

    type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputStateRaw) -> u32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryA(lp_lib_file_name: *const c_char) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *mut c_void;
        fn FreeLibrary(h_lib_module: *mut c_void) -> i32;
    }

    /// Lightweight Windows XInput loader (`xinput1_4.dll` -> `xinput9_1_0.dll`) with zero extra crates.
    pub struct XInputGamepadBackend {
        user_index: u32,
        deadzone: f32,
        module: *mut c_void,
        get_state: Option<XInputGetStateFn>,
    }

    unsafe impl Send for XInputGamepadBackend {}

    impl XInputGamepadBackend {
        pub fn new(user_index: u32, deadzone: f32) -> Self {
            let mut module = std::ptr::null_mut();
            let mut get_state = None;
            for dll in [b"xinput1_4.dll\0".as_slice(), b"xinput9_1_0.dll\0".as_slice()] {
                let h = unsafe { LoadLibraryA(dll.as_ptr().cast()) };
                if !h.is_null() {
                    let proc = unsafe { GetProcAddress(h, b"XInputGetState\0".as_ptr().cast()) };
                    if !proc.is_null() {
                        let f: XInputGetStateFn = unsafe { std::mem::transmute(proc) };
                        module = h;
                        get_state = Some(f);
                        break;
                    }
                    unsafe {
                        FreeLibrary(h);
                    }
                }
            }
            Self {
                user_index: user_index.min(3),
                deadzone,
                module,
                get_state,
            }
        }
    }

    impl Drop for XInputGamepadBackend {
        fn drop(&mut self) {
            if !self.module.is_null() {
                unsafe {
                    FreeLibrary(self.module);
                }
                self.module = std::ptr::null_mut();
            }
        }
    }

    impl GamepadBackend for XInputGamepadBackend {
        fn poll(&mut self) -> GamepadSnapshot {
            let Some(f) = self.get_state else {
                return GamepadSnapshot::default();
            };
            let mut state = XInputStateRaw::default();
            let rc = unsafe { f(self.user_index, &mut state) };
            if rc != 0 {
                GamepadSnapshot::default()
            } else {
                decode_xinput_raw(&state.gamepad, self.deadzone)
            }
        }
    }
}

#[cfg(windows)]
pub use win_xinput::XInputGamepadBackend;

pub fn default_gamepad_backend() -> Box<dyn GamepadBackend> {
    #[cfg(windows)]
    {
        Box::new(XInputGamepadBackend::new(0, 0.20))
    }
    #[cfg(not(windows))]
    {
        Box::new(NullGamepadBackend)
    }
}
