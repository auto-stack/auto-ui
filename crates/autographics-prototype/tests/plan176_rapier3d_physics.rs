use agp::core::scene::Transform;
use agp::physics3d::{
    BodyId, BodyKind, BodySpec, ColliderShape, ColliderSpec, PhysicsEventKind, PhysicsWorldState,
    SweepShape, WorldConfig,
};
use agp::render3d::lighting_env::{InstancedLitBatch, InstancedLitItem, LightingEnvFrame};
use agp::render3d::physics_sync::PhysicsRenderBinding;
use agp::render3d::{
    generate_primitive, Camera3d, MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec, Projection,
};
use agp::renderer::{device::GpuDevice, target::OffscreenTarget};
use glam::{Mat4, Vec3};

fn body(name: &str, kind: BodyKind, position: Vec3) -> BodySpec {
    BodySpec {
        id: BodyId {
            name: name.into(),
            instance: None,
        },
        kind,
        transform: Transform {
            translation: position,
            ..Transform::default()
        },
        linear_velocity: Vec3::ZERO,
        linear_damping: 0.0,
        angular_damping: 0.0,
        ccd_enabled: false,
    }
}

fn collider(body: &BodySpec, shape: ColliderShape) -> ColliderSpec {
    ColliderSpec {
        body: body.id.clone(),
        shape,
        local_transform: Transform::default(),
        mass: None,
        density: 1.0,
        friction: 0.6,
        restitution: 0.0,
        is_sensor: false,
    }
}

#[test]
fn plan176_free_fall_is_repeatable_with_a_bounded_fixed_step() {
    let ball = body("ball", BodyKind::Dynamic, Vec3::new(0.0, 10.0, 0.0));
    let shape = collider(&ball, ColliderShape::Sphere { radius: 0.4 });
    let config = WorldConfig::default();
    let run = || {
        let mut world = PhysicsWorldState::new(config, &[ball.clone()], &[shape.clone()]).unwrap();
        let first = world.advance(1.0).unwrap();
        assert_eq!(first.substeps, 4);
        let mut tick = first.tick;
        while tick < 60 {
            let step = world.advance(0.0).unwrap();
            assert!(step.tick > tick && step.substeps <= config.max_substeps);
            tick = step.tick;
        }
        assert_eq!(tick, 60);
        world.state(&ball.id).unwrap()
    };
    let state = run();
    assert_eq!(state, run());
    assert!((state.linear_velocity.y + 9.81).abs() < 0.001, "{state:?}");
    // Semi-implicit integration over Rapier's four solver substeps per fixed tick.
    let solver_dt = 1.0_f64 / 240.0;
    let expected = 10.0 - 9.81 * solver_dt.powi(2) * 240.0 * 241.0 / 2.0;
    assert!(
        (f64::from(state.transform.translation.y) - expected).abs() < 0.001,
        "{state:?}"
    );
}

#[test]
fn plan176_queries_and_sensors_use_world_coordinates() {
    let ground = body("ground", BodyKind::Fixed, Vec3::new(0.0, -0.5, 0.0));
    let ball = body("ball", BodyKind::Dynamic, Vec3::new(0.0, 2.0, 0.0));
    let trigger = body("trigger", BodyKind::Fixed, Vec3::new(0.0, 0.75, 0.0));
    let mut sensor = collider(
        &trigger,
        ColliderShape::Box {
            half_extents: Vec3::splat(0.6),
        },
    );
    sensor.is_sensor = true;
    let shapes = [
        collider(
            &ground,
            ColliderShape::Box {
                half_extents: Vec3::new(5.0, 0.5, 5.0),
            },
        ),
        collider(&ball, ColliderShape::Sphere { radius: 0.5 }),
        sensor,
    ];
    let config = WorldConfig::default();
    let mut world =
        PhysicsWorldState::new(config, &[ground, ball.clone(), trigger.clone()], &shapes).unwrap();
    assert_eq!((world.body_count(), world.collider_count()), (3, 3));
    let start = Vec3::new(0.0, 6.0, 0.0);
    let hit = world
        .raycast(start, Vec3::NEG_Y * 2.0, 8.0, false)
        .unwrap()
        .unwrap();
    assert_eq!(hit.body, ball.id);
    assert!(
        (hit.distance - 3.5).abs() < 0.001 && hit.normal.dot(Vec3::Y) > 0.99,
        "{hit:?}"
    );
    let sweep = world
        .shapecast(
            SweepShape::Sphere { radius: 0.25 },
            start,
            Vec3::NEG_Y,
            8.0,
            false,
        )
        .unwrap()
        .unwrap();
    assert_eq!(sweep.body, ball.id);
    assert!((sweep.distance - 3.25).abs() < 0.001, "{sweep:?}");

    let mut events = Vec::new();
    for _ in 0..75 {
        events.extend(world.advance(config.fixed_dt).unwrap().events);
    }
    assert!(events
        .iter()
        .any(|event| event.kind == PhysicsEventKind::CollisionStart));
    assert!(events.iter().any(|event| {
        event.kind == PhysicsEventKind::TriggerEnter
            && event.first == trigger.id
            && event.second == ball.id
    }));
    assert!((world.state(&ball.id).unwrap().transform.translation.y - 0.5).abs() < 0.025);
    world
        .teleport(
            &ball.id,
            Transform {
                translation: Vec3::new(3.0, 0.7, 0.0),
                ..Transform::default()
            },
        )
        .unwrap();
    assert!(world
        .advance(config.fixed_dt)
        .unwrap()
        .events
        .iter()
        .any(|event| {
            event.kind == PhysicsEventKind::TriggerExit
                && event.first == trigger.id
                && event.second == ball.id
        }));
}

#[test]
fn plan176_kinematic_colliders_activate_fixed_sensors() {
    let actor = body("actor", BodyKind::Kinematic, Vec3::X * 3.0);
    let gate = body("gate", BodyKind::Fixed, Vec3::ZERO);
    let mut sensor = collider(
        &gate,
        ColliderShape::Box {
            half_extents: Vec3::ONE,
        },
    );
    sensor.is_sensor = true;
    let shapes = [
        collider(&actor, ColliderShape::Sphere { radius: 0.25 }),
        sensor,
    ];
    let config = WorldConfig::default();
    let mut world =
        PhysicsWorldState::new(config, &[actor.clone(), gate.clone()], &shapes).unwrap();
    assert!(world.advance(config.fixed_dt).unwrap().events.is_empty());
    for (position, expected) in [
        (Vec3::ZERO, PhysicsEventKind::TriggerEnter),
        (Vec3::X * 3.0, PhysicsEventKind::TriggerExit),
    ] {
        world
            .teleport(
                &actor.id,
                Transform {
                    translation: position,
                    ..Transform::default()
                },
            )
            .unwrap();
        let events = world.advance(config.fixed_dt).unwrap().events;
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(
            (&events[0].first, &events[0].second, events[0].kind),
            (&gate.id, &actor.id, expected)
        );
    }
}

#[test]
fn plan176_invalid_inputs_preserve_the_last_state() {
    let ball = body("ball", BodyKind::Dynamic, Vec3::Y);
    let valid = collider(&ball, ColliderShape::Sphere { radius: 0.5 });
    let config = WorldConfig::default();
    let mut world = PhysicsWorldState::new(config, &[ball.clone()], &[valid.clone()]).unwrap();
    let original = world.state(&ball.id).unwrap();
    assert!(world
        .apply_impulse(&ball.id, Vec3::new(f32::NAN, 0.0, 0.0))
        .unwrap_err()
        .to_string()
        .contains("physics.impulse"));
    assert!(world
        .advance(f32::INFINITY)
        .unwrap_err()
        .to_string()
        .contains("physics.step"));
    assert!(world
        .raycast(Vec3::ZERO, Vec3::ZERO, 1.0, false)
        .unwrap_err()
        .to_string()
        .contains("physics.query"));
    assert_eq!(world.state(&ball.id), Some(original));
    assert_eq!(world.advance(0.0).unwrap().tick, 0);

    let invalid = collider(
        &ball,
        ColliderShape::Box {
            half_extents: Vec3::new(1.0, -1.0, 1.0),
        },
    );
    assert!(PhysicsWorldState::new(config, &[ball.clone()], &[invalid])
        .err()
        .unwrap()
        .to_string()
        .contains("physics.collider"));
    assert!(PhysicsWorldState::new(config, &vec![ball; 4097], &[valid])
        .err()
        .unwrap()
        .to_string()
        .contains("physics.budget"));
}

#[test]
fn plan176_physics_publishes_256_instances_in_one_draw_and_resets() {
    let config = WorldConfig::default();
    let ground = body("ground", BodyKind::Fixed, Vec3::new(0.0, -0.5, 0.0));
    let mut bodies = vec![ground.clone()];
    let mut colliders = vec![collider(
        &ground,
        ColliderShape::Box {
            half_extents: Vec3::new(10.0, 0.5, 10.0),
        },
    )];
    let mut bindings = Vec::new();
    let mut items = Vec::new();
    for index in 0..256u32 {
        let mut cube = body(
            "cube",
            BodyKind::Dynamic,
            Vec3::new(
                (index % 16) as f32 * 0.75 - 5.625,
                2.5 + (index % 3) as f32 * 0.2,
                (index / 16) as f32 * 0.75 - 5.625,
            ),
        );
        cube.id.instance = Some(index);
        items.push(
            InstancedLitItem::admit(
                cube.transform.to_matrix(),
                [0.2, 0.7, 0.9, 1.0],
                0.0,
                0.65,
                [0.08, 0.13, 0.16],
            )
            .unwrap(),
        );
        bindings.push(PhysicsRenderBinding {
            body: cube.id.clone(),
            batch: 0,
            item: index as usize,
            body_from_mesh: Mat4::IDENTITY,
        });
        colliders.push(collider(
            &cube,
            ColliderShape::Box {
                half_extents: Vec3::splat(0.25),
            },
        ));
        bodies.push(cube);
    }

    let gpu = GpuDevice::new().unwrap();
    let target = OffscreenTarget::new(&gpu, 192, 192).unwrap();
    let mut renderer = MeshPipeline::new_scene(&gpu, target.format).unwrap();
    let mesh = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 0.5,
        height: 0.5,
        depth: 0.5,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_key = (
        mesh.source_sha256.clone(),
        store.get_or_upload_scene(&gpu, &mesh, 0).unwrap().0,
    );
    let eye = Vec3::new(11.0, 9.0, 12.0);
    let camera = Camera3d {
        eye,
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 50.0,
            aspect: 1.0,
            near: 0.1,
            far: 100.0,
        },
    };
    let vp = camera.view_proj();
    let mut frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        vec![],
        vec![],
        vec![],
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(mesh_key, items).unwrap()],
    )
    .unwrap();
    let initial = frame.clone();
    let items_start = frame.batches[0].items.as_ptr();
    let stats = renderer
        .render_lighting_env(
            &gpu,
            target.view(),
            192,
            192,
            [0.0, 0.0, 0.0, 1.0],
            &vp,
            &store,
            &frame,
        )
        .unwrap();
    assert_eq!(
        (stats.draw_calls, stats.instances, store.uploaded_count()),
        (1, 256, 1)
    );
    let buffer_size = renderer.lighting_env_buffer_bytes();

    let mut world = PhysicsWorldState::new(config, &bodies, &colliders).unwrap();
    let initial_body = world.state(&bindings[0].body).unwrap();
    let mut invalid = bindings.clone();
    invalid[255].item = 256;
    let error = world
        .advance_with(config.fixed_dt, |next, _| {
            frame
                .apply_body_transforms(next, &invalid)
                .map_err(|error| error.to_string())
        })
        .unwrap_err();
    assert!(error.to_string().contains("physics.publish"), "{error}");
    assert_eq!(world.state(&bindings[0].body), Some(initial_body));
    assert_eq!(world.advance(0.0).unwrap().tick, 0);
    assert_eq!(frame, initial);

    for _ in 0..85 {
        world.advance(config.fixed_dt).unwrap();
    }
    frame.apply_body_transforms(&world, &bindings).unwrap();
    assert_eq!(frame.batches[0].items.as_ptr(), items_start);
    assert!(frame.batches[0]
        .items
        .iter()
        .all(|item| item.model.is_finite() && (item.model.w_axis.y - 0.25).abs() < 0.035));
    let settled = frame.clone();
    let stats = renderer
        .render_lighting_env(
            &gpu,
            target.view(),
            192,
            192,
            [0.0, 0.0, 0.0, 1.0],
            &vp,
            &store,
            &frame,
        )
        .unwrap();
    assert_eq!(
        (stats.draw_calls, stats.instances, store.uploaded_count()),
        (1, 256, 1)
    );
    assert!(buffer_size > 0);
    assert_eq!(renderer.lighting_env_buffer_bytes(), buffer_size);

    world.reset(&bodies, &colliders).unwrap();
    frame.apply_body_transforms(&world, &bindings).unwrap();
    assert_eq!(frame, initial);
    for _ in 0..85 {
        world.advance(config.fixed_dt).unwrap();
    }
    frame.apply_body_transforms(&world, &bindings).unwrap();
    assert_eq!(frame, settled);
}
