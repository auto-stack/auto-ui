#![cfg(windows)]

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::device::GpuDevice;
use autographics_auto_driver::lighting_env_scene::{LightingEnvSession, PreparedLightingEnv};
use glam::{Mat4, Vec3};

const EYE: Vec3 = Vec3::new(0.0, 2.0, 7.0);

fn default_vp() -> Mat4 {
    Camera3d {
        eye: EYE,
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect: 320.0 / 240.0,
            near: 0.1,
            far: 200.0,
        },
    }
    .view_proj()
}

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("plan173_{}_{}_{}", std::process::id(), nanos, name))
}

#[test]
fn smooth_steering_physics_step_is_continuous_and_ac_parity() {
    let src = r#"
node SmoothSteerTest {
    msg {
        SteerLeft
        SteerRight
        SteerRelease
        PhysicsStep
    }
    model {
        var steer int = 0
        var ship_x float = 0.0
        var ship_vx float = 0.0
        var bank float = 0.0
    }
    on {
        .SteerLeft -> { .steer = -1 }
        .SteerRight -> { .steer = 1 }
        .SteerRelease -> { .steer = 0 }
        .PhysicsStep -> {
            let accel = (.steer as float) * 20.0
            let next_vx = (.ship_vx + accel * 0.016667) * 0.88
            let raw_x = .ship_x + next_vx * 0.016667
            let clamped_x = if raw_x < -2.1 {
                -2.1
            } else if raw_x > 2.1 {
                2.1
            } else {
                raw_x
            }
            let clamped_vx = if raw_x < -2.1 || raw_x > 2.1 { 0.0 } else { next_vx }
            .ship_vx = clamped_vx
            .ship_x = clamped_x
            .bank = -.ship_vx * 0.085
        }
    }
    view-3d {
        camera3d cam {
            eye: (.ship_x * 0.4, 1.4, 6.0)
            target: (.ship_x * 0.25, 0.0, -8.0)
            fov: 55.0
        }
        pointLight key {
            position: (2.0, 3.0, 4.0)
            color: (0.7, 0.85, 1.0)
            energy: 8.0
            distance: 20.0
            decay: 2.0
        }
        postfx3d post {
            tonemapping: "aces"
            exposure: 1.0
            bloom_enabled: true
            bloom_threshold: 0.9
            bloom_strength: 0.35
            bloom_radius: 0.4
        }
        primitive3d craft {
            kind: "cone"
            radius: 0.35
            height: 1.1
            radial_segments: 12
            position: (.ship_x, -0.3, 1.8)
            rotation: (-1.5707963, 0.0, .bank)
            color: (0.5, 0.8, 0.95)
            metallic: 0.6
            roughness: 0.3
            emissive: (0.1, 0.2, 0.3)
        }
    }
}
"#;

    let modules = vec![("main".to_owned(), src.to_owned())];
    let ac_dir = temp_dir("ac_mod");
    fs::create_dir_all(&ac_dir).expect("create ac temp dir");

    let gpu = GpuDevice::new().expect("gpu device");
    let mut runtime = SurfaceRuntime::new(gpu).expect("surface runtime");

    let mut av = LightingEnvSession::mount_materials_postfx(
        &mut runtime,
        &modules,
        "main",
        None,
        [320.0, 240.0],
        EYE,
        default_vp(),
    )
    .expect("mount av");

    let mut ac = PreparedLightingEnv::prepare_ac_materials_postfx(
        &modules,
        "main",
        None,
        &ac_dir,
        [320.0, 240.0],
        EYE,
        default_vp(),
    )
    .expect("prepare ac")
    .mount(&mut runtime, [320.0, 240.0], EYE, default_vp())
    .expect("mount ac");

    let craft_x = |s: &LightingEnvSession| -> f32 { s.current_frame().batches[0].items[0].model.col(3).x };

    assert_eq!(craft_x(&av), 0.0);
    assert_eq!(craft_x(&ac), 0.0);

    av.send(&mut runtime, "SteerLeft").expect("av steer left");
    ac.send(&mut runtime, "SteerLeft").expect("ac steer left");

    let mut xs_av = Vec::new();
    for _ in 0..8 {
        av.step_with_messages(&mut runtime, &["PhysicsStep"], 1.0 / 60.0)
            .expect("av physics step");
        ac.step_with_messages(&mut runtime, &["PhysicsStep"], 1.0 / 60.0)
            .expect("ac physics step");
        let xa = craft_x(&av);
        let xc = craft_x(&ac);
        assert!((xa - xc).abs() < 1e-5, "AV/AC ship_x drift: av={xa}, ac={xc}");
        xs_av.push(xa);
    }

    // Must move gradually frame-by-frame instead of snapping to -1.55 in a single step.
    assert!(xs_av[0] < 0.0 && xs_av[0] > -0.1, "first step should be small: {}", xs_av[0]);
    for w in xs_av.windows(2) {
        assert!(w[1] < w[0], "ship should continue moving left smoothly: {:?}", xs_av);
    }

    av.send(&mut runtime, "SteerRelease").expect("av release");
    ac.send(&mut runtime, "SteerRelease").expect("ac release");
    let x_before_coast = craft_x(&av);
    av.step_with_messages(&mut runtime, &["PhysicsStep", "PhysicsStep", "PhysicsStep"], 3.0 / 60.0)
        .expect("av multi-step batch");
    ac.step_with_messages(&mut runtime, &["PhysicsStep", "PhysicsStep", "PhysicsStep"], 3.0 / 60.0)
        .expect("ac multi-step batch");
    let x_after_coast_av = craft_x(&av);
    let x_after_coast_ac = craft_x(&ac);
    assert!((x_after_coast_av - x_after_coast_ac).abs() < 1e-5);
    assert!(
        x_after_coast_av < x_before_coast && x_after_coast_av > -2.1,
        "ship should coast smoothly inside tunnel bounds"
    );

    runtime.frame(None, &Default::default()).expect("render final frames");
    let (d_av, png_av, _, _) = runtime.capture(av.surface(), "p173-av").expect("cap av");
    let (d_ac, png_ac, _, _) = runtime.capture(ac.surface(), "p173-ac").expect("cap ac");
    assert_eq!(d_av, d_ac, "AV and AC frame digests must match ({} vs {} bytes)", png_av.len(), png_ac.len());

    av.close(&mut runtime).expect("close av");
    ac.close(&mut runtime).expect("close ac");
    let _ = fs::remove_dir_all(&ac_dir);
}
