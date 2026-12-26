//! Reconcile only the desktop's interrupted presses. iced_winit filters the
//! synthetic key events winit emits on X11 focus changes.
use super::Physical;
use iced_winit::winit::{keyboard::PhysicalKey, platform::scancode::PhysicalKeyExtScancode};
use raw_window_handle::RawDisplayHandle;
use std::collections::BTreeSet;
use std::ffi::{c_char, c_int, c_void};

/// Called inside window::run on the event loop. Borrow the actual display only
/// for this query, including when DISPLAY and WAYLAND_DISPLAY are both set.
pub(super) fn keymap(window: &dyn iced::window::Window) -> Option<[u8; 32]> {
    let handle = window.display_handle().ok()?;
    let RawDisplayHandle::Xlib(xlib) = handle.as_raw() else {
        // Preserve the previous rearm-on-focus behavior on Wayland.
        return Some([0; 32]);
    };
    let display = xlib.display?;
    let mut keys = [0u8; 32];
    type Query = unsafe extern "C" fn(*mut c_void, *mut c_char) -> c_int;
    // SAFETY: winit owns this live Display on the calling thread. The Xlib
    // function writes 32 bytes; neither the pointer nor the symbol escapes.
    unsafe {
        let x11 = libloading::Library::new("libX11.so.6").ok()?;
        let query = x11.get::<Query>(b"XQueryKeymap\0").ok()?;
        (query(display.as_ptr(), keys.as_mut_ptr().cast()) != 0).then_some(keys)
    }
}

/// Use the same physical conversion as the event producer. X keycodes start
/// eight above Linux scancodes, independent of the active keyboard layout.
pub(super) fn released(interrupted: &[(Physical, u64)], keys: Option<[u8; 32]>) -> BTreeSet<u64> {
    let Some(keys) = keys else {
        // An uncertain snapshot cannot prove release. A real up still rearms.
        return BTreeSet::new();
    };
    // Never retain unrelated keys or return their identities to the host.
    let pressed = (8..=255)
        .filter(|&code| keys[code / 8] & (1 << (code % 8)) != 0)
        .map(|code| {
            let key = PhysicalKey::from_scancode((code - 8) as u32);
            iced_winit::conversion::physical_key(key)
        });
    interrupted
        .iter()
        .filter_map(|(key, seq)| (!pressed.clone().any(|k| k == *key)).then_some(*seq))
        .collect()
}
