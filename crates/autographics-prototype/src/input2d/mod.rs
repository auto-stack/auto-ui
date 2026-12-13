//! Abstract 2D InputMap, 120ms Input Buffer, Windows XInput & Mock Gamepad (`PLAN-224`).

pub mod gamepad;
pub mod map;

pub use gamepad::{
    decode_xinput_raw, default_gamepad_backend, normalize_xinput_thumb, GamepadAxis, GamepadBackend,
    GamepadBtn, GamepadSnapshot, MockGamepadBackend, NullGamepadBackend, XInputGamepadRaw,
};
#[cfg(windows)]
pub use gamepad::XInputGamepadBackend;
pub use map::{InputBinding, InputMapDoc, InputState2D, DEFAULT_BUFFER_SECS, INPUT_MAP_SCHEMA};

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[test]
    fn keyboard_mouse_wheel_and_get_vector_normalize() {
        let mut input = InputState2D::default();
        input.set_key("KeyD", true);
        input.set_key("KeyW", true);
        input.push_wheel_step(1);
        input.step(0.016);

        let v = input.get_vector("move_left", "move_right", "move_up", "move_down");
        assert!((v[0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4);
        assert!((v[1] + std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4);
        assert!(input.is_action_just_pressed("hotbar_prev"));

        // Wheel is one-shot per step
        input.step(0.016);
        assert!(!input.is_action_pressed("hotbar_prev"));
    }

    #[test]
    fn just_pressed_and_just_released_edges_are_exact() {
        let mut input = InputState2D::default();
        input.set_key("Space", true);
        input.step(0.016);
        assert!(input.is_action_pressed("jump"));
        assert!(input.is_action_just_pressed("jump"));
        assert!(!input.is_action_just_released("jump"));

        input.step(0.016);
        assert!(input.is_action_pressed("jump"));
        assert!(!input.is_action_just_pressed("jump"));

        input.set_key("Space", false);
        input.step(0.016);
        assert!(!input.is_action_pressed("jump"));
        assert!(input.is_action_just_released("jump"));
    }

    #[test]
    fn input_buffer_lasts_120ms_and_consumes_once() {
        let mut input = InputState2D::default();
        input.set_key("Space", true);
        input.step(0.016);
        assert!(input.is_buffered("jump"));

        input.set_key("Space", false);
        input.step(0.06);
        assert!(input.is_buffered("jump"));
        assert!(input.consume_buffered("jump"));
        assert!(!input.consume_buffered("jump"));

        // Expiry when unconsumed past 120ms
        input.set_key("Space", true);
        input.step(0.016);
        input.set_key("Space", false);
        input.step(0.15);
        assert!(!input.is_buffered("jump"));
    }

    #[test]
    fn mock_gamepad_buttons_and_analog_stick_drive_actions() {
        let mut mock = MockGamepadBackend::new(true);
        mock.snapshot.buttons.insert(GamepadBtn::South);
        mock.snapshot.axes[GamepadAxis::LeftX.index()] = -0.85;

        let mut input = InputState2D::default();
        input.set_gamepad(mock.poll());
        input.step(0.016);

        assert!(input.is_action_just_pressed("jump"));
        let vx = input.get_axis("move_left", "move_right");
        assert!(vx < -0.5, "expected negative left axis, got {vx}");
    }

    #[test]
    fn xinput_raw_decode_applies_deadzone_and_inverts_y_to_screen_coords() {
        let inside_dz = XInputGamepadRaw {
            s_thumb_lx: 2000,
            s_thumb_ly: -2000,
            ..Default::default()
        };
        let snap_dz = decode_xinput_raw(&inside_dz, 0.20);
        assert_eq!(snap_dz.axis(GamepadAxis::LeftX), 0.0);
        assert_eq!(snap_dz.axis(GamepadAxis::LeftY), 0.0);

        let push_up_a = XInputGamepadRaw {
            w_buttons: 0x1000 | 0x0200, // South (A) + RightShoulder
            b_right_trigger: 255,
            s_thumb_lx: 32767,
            s_thumb_ly: 32767, // XInput UP -> negative Y in 2D
            ..Default::default()
        };
        let snap = decode_xinput_raw(&push_up_a, 0.20);
        assert!(snap.buttons.contains(&GamepadBtn::South));
        assert!(snap.buttons.contains(&GamepadBtn::RightShoulder));
        assert!((snap.axis(GamepadAxis::LeftX) - 1.0).abs() < 1e-4);
        assert!((snap.axis(GamepadAxis::LeftY) + 1.0).abs() < 1e-4);
        assert!((snap.axis(GamepadAxis::RightTrigger) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn mouse_button_binding_and_runtime_rebind_roundtrip() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("age_inputmap_{stamp}.json"));

        let mut doc = InputMapDoc::default();
        doc.rebind_action(
            "interact",
            vec![
                InputBinding::MouseButton {
                    button: "Left".into(),
                },
                InputBinding::Key {
                    code: "KeyZ".into(),
                },
            ],
        );
        doc.save_file(&path).unwrap();
        let loaded = InputMapDoc::load_file(&path).unwrap();
        let _ = fs::remove_file(&path);

        let mut input = InputState2D::new(loaded);
        input.set_mouse_button("Left", true);
        input.step(0.016);
        assert!(input.is_action_just_pressed("interact"));
    }

    #[test]
    fn default_gamepad_backend_polls_without_panicking() {
        let mut backend = default_gamepad_backend();
        let _snap = backend.poll();
    }
}
