use agp::render3d::camera_controls::{
    CameraControlConfig, CameraControlError, CameraControlInput, CameraController3d, CameraMode,
};
use agp::render3d::raycast::{
    PickMesh, RaycastError, RaycastQuery, ScreenRay, Viewport3d, MAX_PICKABLE_INSTANCES,
};
use agp::render3d::{generate_primitive, Camera3d, PrimitiveKind, PrimitiveSpec, Projection};
use glam::{Mat4, Quat, Vec2, Vec3};

fn projection() -> Projection {
    Projection::Perspective {
        fov_y_deg: 60.0,
        aspect: 4.0 / 3.0,
        near: 0.1,
        far: 100.0,
    }
}

fn pick_ray(size: [u32; 2], scale: f32, uv: Vec2) -> ScreenRay {
    let camera = Camera3d {
        eye: Vec3::new(0.0, 0.0, 10.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: projection(),
    };
    let result = ScreenRay::from_logical_pointer(
        &camera,
        Viewport3d {
            physical_size: size,
            scale_factor: scale,
        },
        uv * Vec2::new(size[0] as f32, size[1] as f32) / scale,
    );
    result.unwrap().unwrap()
}

#[test]
fn plan175_picking_returns_nearest_triangle_and_resize_preserves_center() {
    let cube = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_box())).unwrap();
    let mesh = PickMesh::new(&cube.meshes[0]).unwrap();
    for (size, scale) in [([800, 600], 1.0), ([1280, 720], 1.5)] {
        let mut query = RaycastQuery::new(pick_ray(size, scale, Vec2::splat(0.5)));
        query
            .test_mesh("back", None, &mesh, Mat4::IDENTITY)
            .unwrap();
        let front = Mat4::from_translation(Vec3::new(0.0, 0.0, 2.0));
        query.test_mesh("front", None, &mesh, front).unwrap();
        let hit = query.finish().unwrap();
        assert_eq!((hit.node_id, hit.instance_id), ("front", None));
        assert!(hit.point.abs_diff_eq(Vec3::new(0.0, 0.0, 2.5), 1e-4));
        assert!(hit.normal.abs_diff_eq(Vec3::Z, 1e-4));
        assert!((hit.distance - 7.5).abs() < 1e-4);
        let mut blank = RaycastQuery::new(pick_ray(size, scale, Vec2::new(0.1, 0.1)));
        blank.test_mesh("front", None, &mesh, front).unwrap();
        assert!(blank.finish().is_none());
    }
}

#[test]
fn plan175_picking_reports_instance_identity_under_affine_transform() {
    let cube = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_box())).unwrap();
    let mesh = PickMesh::new(&cube.meshes[0]).unwrap();
    let mut query = RaycastQuery::new(pick_ray([800, 600], 1.0, Vec2::splat(0.5)));
    for index in 0..1000 {
        let x = (index as f32 - 625.0) * 2.0;
        let world = Mat4::from_scale_rotation_translation(
            Vec3::new(1.5, 0.8, 0.4),
            Quat::from_rotation_y(0.45),
            Vec3::new(x, 0.0, 0.0),
        );
        query.test_mesh("batch", Some(index), &mesh, world).unwrap();
    }
    let hit = query.finish().unwrap();
    assert_eq!(hit.instance_id, Some(625));
    assert!((hit.distance - (10.0 - 0.2 / 0.45_f32.cos())).abs() < 1e-4);
    assert!(hit
        .normal
        .abs_diff_eq(Quat::from_rotation_y(0.45) * Vec3::Z, 1e-4));
}

#[test]
fn plan175_picking_uses_current_aspect_for_an_off_center_object() {
    let spec = PrimitiveSpec::new(PrimitiveKind::Box {
        width: 0.2,
        height: 0.2,
        depth: 1.0,
    });
    let model = generate_primitive(&spec).unwrap();
    let mesh = PickMesh::new(&model.meshes[0]).unwrap();
    let x = 2.25;
    let world = Mat4::from_translation(Vec3::new(x, 0.0, 2.0));
    for (size, scale) in [([800, 600], 1.0), ([1280, 720], 1.5)] {
        let aspect = size[0] as f32 / size[1] as f32;
        let ndc_x = x / (7.5 * 30.0_f32.to_radians().tan() * aspect);
        let uv = Vec2::new(0.5 + 0.5 * ndc_x, 0.5);
        let mut query = RaycastQuery::new(pick_ray(size, scale, uv));
        query.test_mesh("off_center", None, &mesh, world).unwrap();
        let hit = query
            .finish()
            .expect("projected geometry must remain pickable after resize");
        assert!(hit.point.abs_diff_eq(Vec3::new(x, 0.0, 2.5), 1e-4));
    }
}

#[test]
fn plan175_pick_budget_counts_instances_before_broad_phase() {
    let model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_box())).unwrap();
    let mesh = PickMesh::new(&model.meshes[0]).unwrap();
    let mut query = RaycastQuery::new(pick_ray([800, 600], 1.0, Vec2::splat(0.5)));
    let outside = Mat4::from_translation(Vec3::new(5.0, 0.0, 0.0));
    for index in 0..MAX_PICKABLE_INSTANCES as u32 {
        query
            .test_mesh("batch", Some(index), &mesh, outside)
            .unwrap();
    }
    assert_eq!(
        query.test_mesh("batch", Some(MAX_PICKABLE_INSTANCES as u32), &mesh, outside),
        Err(RaycastError::InstanceBudget)
    );
}

#[test]
fn plan175_orbit_and_follow_keep_stationary_pose_and_respect_limits() {
    let mut orbit = CameraController3d::new(CameraControlConfig {
        min_distance: 2.0,
        ..CameraControlConfig::default()
    })
    .unwrap();
    let idle = CameraControlInput::default();
    let first = orbit.step(idle, Vec3::ZERO, 0.1, projection()).unwrap();
    assert_eq!(
        first,
        orbit.step(idle, Vec3::ZERO, 0.1, projection()).unwrap()
    );
    let input = CameraControlInput {
        look: Vec2::new(60.0, -1600.0),
        wheel: 100.0,
        ..idle
    };
    let moved = orbit
        .step(input, Vec3::ZERO, 1.0 / 60.0, projection())
        .unwrap();
    assert!(moved.eye.length() > 2.0 && moved.eye.length() < 6.0);
    let settled = orbit.step(idle, Vec3::ZERO, 2.0, projection()).unwrap();
    assert!((settled.eye.length() - 2.0).abs() < 1e-5);
    assert!(((-settled.eye.normalize().y).asin() - 1.48).abs() < 1e-5);
    let mut follow = CameraController3d::new(CameraControlConfig {
        mode: CameraMode::Follow,
        ..CameraControlConfig::default()
    })
    .unwrap();
    let target = Vec3::new(10.0, 2.0, 0.0);
    let part = follow.step(idle, target, 0.1, projection()).unwrap();
    assert!(part.target.x > 0.0 && part.target.x < target.x);
    let done = follow.step(idle, target, 2.0, projection()).unwrap();
    assert!(done.target.abs_diff_eq(target, 1e-5));
}

#[test]
fn plan175_free_camera_uses_pointer_lock_and_rejects_invalid_input_atomically() {
    let idle = CameraControlInput::default();
    for mode in [CameraMode::FirstPerson, CameraMode::Fly] {
        let mut controller = CameraController3d::new(CameraControlConfig {
            mode,
            damping: 0.0,
            ..CameraControlConfig::default()
        })
        .unwrap();
        let first = controller
            .step(idle, Vec3::ZERO, 0.0, projection())
            .unwrap();
        let look = CameraControlInput {
            look: Vec2::new(45.0, -90.0),
            ..idle
        };
        assert_eq!(
            first,
            controller
                .step(look, Vec3::ZERO, 0.1, projection())
                .unwrap()
        );
        let input = CameraControlInput {
            movement: Vec3::Z,
            pointer_locked: true,
            ..look
        };
        let moved = controller
            .step(input, Vec3::ZERO, 0.2, projection())
            .unwrap();
        assert!((moved.eye.length() - 1.0).abs() < 1e-5);
        assert_ne!(moved.target - moved.eye, first.target - first.eye);
        assert_eq!(moved.eye.y > 0.0, mode == CameraMode::Fly);
        let bad = CameraControlInput {
            look: Vec2::new(f32::NAN, 0.0),
            ..input
        };
        assert_eq!(
            controller.step(bad, Vec3::ZERO, 0.2, projection()),
            Err(CameraControlError::InvalidInput)
        );
        assert_eq!(
            moved,
            controller
                .step(idle, Vec3::ZERO, 0.0, projection())
                .unwrap()
        );
    }
}
