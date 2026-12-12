use std::path::PathBuf;

use ace_av::age_package::SplatCommand;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::device::GpuDevice;
use autographics_auto_driver::lighting_env_scene::LightingEnvSession;
use glam::{Mat4, Vec2, Vec3};

fn default_vp() -> Mat4 {
    Camera3d {
        eye: Vec3::new(0.0, 2.2, 6.0),
        target: Vec3::new(0.0, 1.3, 0.0),
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect: 480.0 / 320.0,
            near: 0.1,
            far: 200.0,
        },
    }
    .view_proj()
}

const SCENE_AT: &str = r#"
node SplatDemo {
    view-3d {
        cameraController3d cam {
            mode: "orbit"
            distance: 5.5
            pitch: -0.22
        }
        hemisphereLight sky_fill {
            sky_color: (0.7, 0.78, 0.92)
            ground_color: (0.24, 0.25, 0.3)
            energy: 1.0
        }
        directionalLight sun {
            direction: (0.4, 0.85, 0.35)
            color: (1.0, 0.96, 0.9)
            energy: 1.4
        }
        primitive3d pedestal {
            kind: "cylinder"
            width: 3.4
            height: 0.3
            depth: 3.4
            position: (0.0, -0.15, 0.0)
            color: (0.28, 0.30, 0.36)
        }
        primitive3d blocker {
            kind: "box"
            width: 0.9
            height: 2.0
            depth: 0.45
            position: (0.0, 1.1, 1.15)
            color: (0.86, 0.14, 0.14)
        }
        splat3d hero_cloud {
            preset: "sculpture"
            count: 32768
            position: [0.0, 0.0, 0.0]
            splat_scale: 1.15
            opacity_scale: 1.0
            sort_mode: "gpu_radix"
            depth_test: true
            seed: 42
        }
    }
}
"#;

#[test]
fn plan189_gaussian_splat_mount_commands_depth_orbit_and_reset() {
    let gpu = GpuDevice::new().expect("headless gpu");
    let mut runtime = SurfaceRuntime::new(gpu).expect("runtime");
    let modules = vec![("main".to_string(), SCENE_AT.to_string())];
    let mut session = LightingEnvSession::mount_gaussian_splat(
        &mut runtime,
        &modules,
        "main",
        PathBuf::from("."),
        [480.0, 320.0],
        Vec3::new(0.0, 2.2, 6.0),
        default_vp(),
    )
    .expect("mount_gaussian_splat");
    assert!(session.has_gaussian_splat());

    let w0 = session.gaussian_splat_witness().expect("witness");
    let s0 = w0.splats.get("hero_cloud").expect("hero_cloud witness");
    assert_eq!(w0.profile, "age3d.gaussian-splat.v1");
    assert_eq!(s0.preset, "sculpture");
    assert_eq!(s0.count, 32_768);
    assert_eq!(s0.sort_mode, "gpu_radix");
    assert!(s0.depth_test);

    let hash_initial = runtime.capture(session.surface(), "w34-initial").unwrap().0;

    // Toggle sort_mode = none & splat_scale change
    session
        .gaussian_splat_command(
            &mut runtime,
            &SplatCommand::SetSplatParams {
                id: "hero_cloud".into(),
                splat_scale: 1.35,
                opacity_scale: 1.0,
                sort_mode: "none".into(),
                depth_test: true,
            },
        )
        .expect("SetSplatParams unsorted");
    let hash_unsorted = runtime.capture(session.surface(), "w34-unsorted").unwrap().0;
    assert_ne!(hash_initial, hash_unsorted, "sort/scale toggle must alter frame");

    // Disable depth_test so splats draw over front opaque blocker
    session
        .gaussian_splat_command(
            &mut runtime,
            &SplatCommand::SetSplatParams {
                id: "hero_cloud".into(),
                splat_scale: 1.15,
                opacity_scale: 1.0,
                sort_mode: "gpu_radix".into(),
                depth_test: false,
            },
        )
        .expect("SetSplatParams depth_test=false");
    let hash_no_depth = runtime.capture(session.surface(), "w34-depth-off").unwrap().0;
    assert_ne!(hash_initial, hash_no_depth, "depth_test toggle must alter frame");

    // Pose shift + orbit camera look
    session
        .gaussian_splat_command(
            &mut runtime,
            &SplatCommand::SetSplatPose {
                id: "hero_cloud".into(),
                position: [0.6, 0.2, 0.0],
                rotation: [0.0, 0.4, 0.0],
                scale: 1.1,
            },
        )
        .expect("SetSplatPose");
    session
        .step_camera(
            &mut runtime,
            0.25,
            CameraControlInput {
                look: Vec2::new(60.0, -10.0),
                ..Default::default()
            },
        )
        .expect("orbit look");
    let hash_orbit = runtime.capture(session.surface(), "w34-orbit").unwrap().0;
    assert_ne!(hash_no_depth, hash_orbit, "pose/orbit must alter frame");

    // Restart must restore initial witness & clean render
    session.send(&mut runtime, "Restart").expect("Restart");
    let w_reset = session.gaussian_splat_witness().expect("reset witness");
    let s_reset = w_reset.splats.get("hero_cloud").unwrap();
    assert_eq!(s_reset.sort_mode, "gpu_radix");
    assert!(s_reset.depth_test);
    assert_eq!(s_reset.position, [0.0, 0.0, 0.0]);
    let hash_reset = runtime.capture(session.surface(), "w34-reset").unwrap().0;
    assert_eq!(hash_initial, hash_reset, "Restart must match initial frame deterministically");
}
