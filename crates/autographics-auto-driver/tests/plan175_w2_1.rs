use std::path::PathBuf;

use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::GpuDevice;
use autographics_auto_driver::lighting_env_scene::{LightingEnvSession, PointerPhase3d};
use glam::{Vec2, Vec3};

const SCENE: &str = r#"
use std.age_math3d.Vec3

node World {
    msg { RaycastDown(bool, str, int, Vec3, Vec3, float) }
    model { var red float = 0.0 }
    on {
        .RaycastDown(hit bool, id str, instance int, point Vec3, normal Vec3, distance float) -> {
            if hit && id == "target" && instance == -1 && point.z > 0.49 && normal.z > 0.99 && distance > 5.49 {
                .red = 1.0
            }
        }
    }
    view-3d {
        cameraController3d player {
            mode: "orbit"
            distance: 6.0
            damping: 0.0
        }
        primitive3d target {
            kind: "box"
            pickable: true
            color: (.red, 0.1, 0.1)
        }
        primitive3d pass_through {
            kind: "box"
            width: 0.1
            height: 0.1
            depth: 0.1
            position: (0.0, 0.0, 2.0)
            pickable: false
        }
    }
}
"#;

#[test]
fn plan175_pointer_payload_reaches_av_handler_with_current_viewport() {
    let gpu = GpuDevice::new().expect("GPU device");
    let mut runtime = SurfaceRuntime::new(gpu).expect("surface runtime");
    let eye = Vec3::new(0.0, 4.0, 10.0);
    let fallback = Camera3d {
        eye,
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect: 4.0 / 3.0,
            near: 0.1,
            far: 200.0,
        },
    };
    let modules = [("main".into(), SCENE.to_owned())];
    let mut session = LightingEnvSession::mount_interaction_camera(
        &mut runtime,
        &modules,
        "main",
        PathBuf::from("."),
        [800.0, 600.0],
        eye,
        fallback.view_proj(),
    )
    .expect("mount AV interaction scene");
    let initial = session.current_frame().batches[0].items[0].color;
    let blank = session
        .pointer_event(&mut runtime, PointerPhase3d::Down, Vec2::splat(8.0), 1.0)
        .expect("dispatch miss");
    assert!(!blank.hit);
    assert_eq!(session.current_frame().batches[0].items[0].color, initial);

    session
        .resize(&mut runtime, [1280.0, 720.0])
        .expect("resize");
    let hit = session
        .pointer_event(
            &mut runtime,
            PointerPhase3d::Down,
            Vec2::new(320.0, 180.0),
            2.0,
        )
        .expect("dispatch a high-DPI hit");
    assert_eq!(hit.node_id, "target");
    assert_eq!(hit.instance_id, None);
    assert!((hit.distance - 5.5).abs() < 1e-4);
    assert_eq!(session.current_frame().batches[0].items[0].color[0], 1.0);

    let unchanged = session.stage_update(&modules, "main").unwrap();
    session.publish_update(&mut runtime, unchanged).unwrap();
    assert_eq!(session.current_frame().batches[0].items[0].color[0], 1.0);
    let invalid = [("main".into(), SCENE.replace("orbit", "unknown"))];
    assert!(session.stage_update(&invalid, "main").is_err());
    assert_eq!(session.current_frame().batches[0].items[0].color[0], 1.0);

    let previous = session.camera().clone();
    session
        .step_camera(
            &mut runtime,
            1.0 / 60.0,
            CameraControlInput {
                look: Vec2::new(90.0, 110.0),
                wheel: 2.0,
                ..CameraControlInput::default()
            },
        )
        .expect("orbit and zoom");
    assert_ne!(session.camera(), &previous);
    assert!(session.camera().eye.length() < previous.eye.length());
    let good = session.camera().clone();
    assert!(session
        .step_camera(
            &mut runtime,
            0.1,
            CameraControlInput {
                look: Vec2::splat(f32::NAN),
                ..CameraControlInput::default()
            }
        )
        .is_err());
    assert_eq!(session.camera(), &good);
    session.close(&mut runtime).expect("close scene");
}

#[test]
fn plan175_pickable_model_uses_selected_gltf_node_transform() {
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().expect("GPU device")).unwrap();
    let source = r#"use resources: room
node AssetDemo {
    view-3d {
        cameraController3d view_camera {
            mode: "orbit"
            distance: 6.0
        }
        model3d monument {
            asset: room
            instance: "left"
            position: (0.65, -0.04, 0.0)
            pickable: true
        }
    }
}"#;
    let modules = [
        ("main".into(), source.into()),
        (
            "resources".into(),
            include_str!("fixtures_plan100/resources.at").into(),
        ),
    ];
    let asset_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures_plan100");
    let mut session = LightingEnvSession::mount_interaction_camera(
        &mut runtime,
        &modules,
        "main",
        asset_root,
        [480.0, 320.0],
        Vec3::new(0.0, 4.0, 10.0),
        glam::Mat4::IDENTITY,
    )
    .expect("mount selected glTF instance");
    let hit = session
        .raycast3d(Vec2::new(240.0, 160.0), 1.0)
        .expect("raycast");
    assert!(hit.hit);
    assert_eq!(hit.node_id, "monument");
    assert_eq!(hit.instance_id, None);
    assert!(Vec3::from_array(hit.point).abs_diff_eq(Vec3::new(0.0, 0.0, 0.45), 1e-4));
    assert!((hit.distance - 5.55).abs() < 1e-4);
    session.close(&mut runtime).unwrap();
}

#[test]
fn plan175_pick_only_scene_uses_the_published_orthographic_projection() {
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().expect("GPU device")).unwrap();
    let source = r#"node World {
        view-3d {
            primitive3d marker {
                kind: "box"
                width: 0.15
                position: (2.0, 0.0, 0.0)
                pickable: true
            }
        }
    }"#;
    let camera = Camera3d {
        eye: Vec3::new(0.0, 0.0, 6.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Orthographic {
            size: 4.0,
            aspect: 2.0,
            near: 0.1,
            far: 30.0,
        },
    };
    let mut session = LightingEnvSession::mount_interaction_camera(
        &mut runtime,
        &[("main".into(), source.into())],
        "main",
        PathBuf::from("."),
        [201.5, 100.5],
        camera.eye,
        camera.view_proj(),
    )
    .expect("mount with caller-supplied orthographic camera");
    let hit = session
        .raycast3d(Vec2::new(151.5, 50.5) / 2.0, 2.0)
        .unwrap();
    assert_eq!(hit.node_id, "marker");
    assert!(Vec3::from_array(hit.point).abs_diff_eq(Vec3::new(2.0, 0.0, 0.5), 1e-4));
    assert!((hit.distance - 5.4).abs() < 1e-4);
    session.resize(&mut runtime, [400.0, 100.0]).unwrap();
    let resized = session.raycast3d(Vec2::new(125.0, 25.0), 2.0).unwrap();
    assert_eq!(resized.node_id, hit.node_id);
    assert!(Vec3::from_array(resized.point).abs_diff_eq(Vec3::from_array(hit.point), 1e-4));
    session.close(&mut runtime).unwrap();
}

#[test]
fn plan175_pick_only_scene_recovers_perspective_origin_from_projection() {
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().expect("GPU device")).unwrap();
    let source = r#"node World {
        view-3d {
            primitive3d marker {
                kind: "box"
                pickable: true
            }
        }
    }"#;
    let camera = Camera3d {
        eye: Vec3::new(0.0, 0.0, 6.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect: 2.0,
            near: 0.1,
            far: 30.0,
        },
    };
    let mut session = LightingEnvSession::mount_interaction_camera(
        &mut runtime,
        &[("main".into(), source.into())],
        "main",
        PathBuf::from("."),
        [200.0, 100.0],
        Vec3::new(4.0, 0.0, 6.0),
        camera.view_proj(),
    )
    .expect("mount with a host scene eye distinct from the published projection");
    let hit = session.raycast3d(Vec2::new(100.0, 50.0), 1.0).unwrap();
    assert_eq!(hit.node_id, "marker");
    assert!(Vec3::from_array(hit.point).abs_diff_eq(Vec3::new(0.0, 0.0, 0.5), 1e-4));
    assert!((hit.distance - 5.5).abs() < 1e-4);
    session.close(&mut runtime).unwrap();
}
