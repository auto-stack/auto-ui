use agp::core::scene::Transform;
use agp::physics3d::{
    BodyId, BodyKind, BodySpec, CharacterSpec, ColliderShape, ColliderSpec, PhysicsEventKind,
    PhysicsWorldState, SweepShape, VehicleInput, VehicleSpec, WheelSpec, WorldConfig,
};
use agp::render3d::lighting_env::{
    BlendMode, InstancedLitBatch, InstancedLitItem, LightingEnvFrame,
};
use agp::render3d::physics_sync::PhysicsRenderBinding;
use agp::render3d::{
    generate_primitive, Camera3d, MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec, Projection,
};
use agp::renderer::{device::GpuDevice, target::OffscreenTarget};
use glam::{Mat4, Quat, Vec3};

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
fn plan176_character_climbs_steps_and_shallow_slopes_then_jumps() {
    let floor = body("floor", BodyKind::Fixed, Vec3::new(0.0, -0.25, 0.0));
    let step = body("step", BodyKind::Fixed, Vec3::new(1.8, 0.10, 0.0));
    let mut ramp = body("ramp", BodyKind::Fixed, Vec3::new(4.3, 0.65, 0.0));
    ramp.transform.rotation = Quat::from_rotation_z(30.0_f32.to_radians());
    let mut wall = body("steep", BodyKind::Fixed, Vec3::new(7.1, 1.7, 0.0));
    wall.transform.rotation = Quat::from_rotation_z(68.0_f32.to_radians());
    let player = body("player", BodyKind::Kinematic, Vec3::new(0.0, 0.82, 0.0));
    let sensor = body("gate", BodyKind::Fixed, Vec3::new(1.0, 1.0, 0.0));
    let mut gate = collider(
        &sensor,
        ColliderShape::Box {
            half_extents: Vec3::new(0.1, 1.0, 1.0),
        },
    );
    gate.is_sensor = true;
    let bodies = [
        floor.clone(),
        step.clone(),
        ramp.clone(),
        wall.clone(),
        player.clone(),
        sensor,
    ];
    let colliders = [
        collider(
            &floor,
            ColliderShape::Box {
                half_extents: Vec3::new(20.0, 0.25, 10.0),
            },
        ),
        collider(
            &step,
            ColliderShape::Box {
                half_extents: Vec3::new(0.6, 0.10, 2.0),
            },
        ),
        collider(
            &ramp,
            ColliderShape::Box {
                half_extents: Vec3::new(1.4, 0.12, 2.0),
            },
        ),
        collider(
            &wall,
            ColliderShape::Box {
                half_extents: Vec3::new(1.55, 0.12, 2.0),
            },
        ),
        collider(
            &player,
            ColliderShape::Capsule {
                half_height: 0.45,
                radius: 0.35,
            },
        ),
        gate,
    ];
    let mut world = PhysicsWorldState::new(WorldConfig::default(), &bodies, &colliders).unwrap();
    world
        .add_character(&CharacterSpec {
            body: player.id.clone(),
            radius: 0.35,
            half_height: 0.45,
            max_slope_deg: 45.0,
            step_height: 0.35,
            snap_to_ground: 0.2,
            jump_speed: 4.5,
        })
        .unwrap();
    let dt = WorldConfig::default().fixed_dt;
    for _ in 0..30 {
        world.advance(dt).unwrap();
    }
    assert!(world.character_state(&player.id).unwrap().grounded);
    world
        .character_move(&player.id, Vec3::X * 2.0, false)
        .unwrap();
    let mut events = Vec::new();
    let mut step_top: f32 = 0.0;
    let mut ramp_top: f32 = 0.0;
    for _ in 0..255 {
        events.extend(world.advance(dt).unwrap().events);
        let p = world.state(&player.id).unwrap().transform.translation;
        if (1.3..2.2).contains(&p.x) {
            step_top = step_top.max(p.y);
        }
        if (3.8..5.6).contains(&p.x) {
            ramp_top = ramp_top.max(p.y);
        }
    }
    let stopped = world.state(&player.id).unwrap().transform.translation;
    assert!(
        (0.96..1.12).contains(&step_top),
        "step height {step_top}, final {stopped:?}"
    );
    assert!(ramp_top > 1.65, "ramp height {ramp_top}, final {stopped:?}");
    assert!(
        (5.0..6.8).contains(&stopped.x),
        "steep ramp did not stop movement at {stopped:?}"
    );
    for kind in [
        PhysicsEventKind::TriggerEnter,
        PhysicsEventKind::TriggerExit,
    ] {
        assert!(events
            .iter()
            .any(|event| event.first.name == "gate" && event.kind == kind));
    }

    let jump_start = body("jump", BodyKind::Kinematic, Vec3::new(-4.0, 0.82, 0.0)).transform;
    world.teleport(&player.id, jump_start).unwrap();
    world.character_move(&player.id, Vec3::ZERO, false).unwrap();
    for _ in 0..30 {
        world.advance(dt).unwrap();
    }
    let standing = world.state(&player.id).unwrap();
    world.character_move(&player.id, Vec3::ZERO, true).unwrap();
    assert!(world
        .advance_with(dt, |_, _| Err("rejected frame".into()))
        .is_err());
    assert_eq!(world.state(&player.id), Some(standing));
    world.advance(dt).unwrap();
    assert!(!world.character_state(&player.id).unwrap().grounded);
    assert!(
        world.state(&player.id).unwrap().transform.translation.y
            > standing.transform.translation.y + 0.05
    );
    for _ in 0..70 {
        world.advance(dt).unwrap();
    }
    assert!(world.character_state(&player.id).unwrap().grounded);
}

#[test]
fn plan176_vehicle_accelerates_steers_and_publishes_suspension() {
    let mut chassis = body("chassis", BodyKind::Dynamic, Vec3::new(0.0, 0.86, 0.0));
    chassis.linear_damping = 0.20;
    chassis.angular_damping = 1.0;
    let floor = body("floor", BodyKind::Fixed, Vec3::new(0.0, -0.2, 0.0));
    let mut floor_shape = collider(
        &floor,
        ColliderShape::Box {
            half_extents: Vec3::new(35.0, 0.2, 60.0),
        },
    );
    floor_shape.friction = 1.0;
    let mut chassis_shape = collider(
        &chassis,
        ColliderShape::Box {
            half_extents: Vec3::new(0.65, 0.2, 1.0),
        },
    );
    chassis_shape.mass = Some(85.0);
    let spec = four_wheel_spec(&chassis.id);
    let run = |steer: f32| {
        let dt = WorldConfig::default().fixed_dt;
        let mut world = PhysicsWorldState::new(
            WorldConfig::default(),
            &[chassis.clone(), floor.clone()],
            &[chassis_shape.clone(), floor_shape.clone()],
        )
        .unwrap();
        world.add_vehicle(&spec).unwrap();
        let resting = world.vehicle_state(&chassis.id).unwrap();
        assert_eq!(resting.wheels[0].suspension_length, 0.48);
        for _ in 0..60 {
            world.advance(dt).unwrap();
        }
        let settled = world.vehicle_state(&chassis.id).unwrap();
        assert!(
            settled
                .wheels
                .iter()
                .all(|wheel| wheel.grounded && wheel.suspension_length < 0.48),
            "{settled:?}"
        );
        world
            .vehicle_drive(
                &chassis.id,
                VehicleInput {
                    throttle: 0.8,
                    steer,
                    brake: 0.0,
                    ..VehicleInput::default()
                },
            )
            .unwrap();
        for _ in 0..85 {
            world.advance(dt).unwrap();
        }
        let driving = world.vehicle_state(&chassis.id).unwrap();
        let driving_body = world.state(&chassis.id).unwrap();
        assert!(
            driving.speed > 2.5 && driving_body.transform.translation.z > 2.0,
            "{driving:?} {driving_body:?}"
        );
        assert!(driving
            .wheels
            .iter()
            .all(|wheel| wheel.transform.translation.is_finite()
                && wheel.transform.rotation.is_finite()));
        assert!(world
            .vehicle_drive(
                &chassis.id,
                VehicleInput {
                    throttle: f32::NAN,
                    ..VehicleInput::default()
                }
            )
            .is_err());
        assert_eq!(world.vehicle_state(&chassis.id).unwrap(), driving);
        world
            .vehicle_drive(
                &chassis.id,
                VehicleInput {
                    brake: 1.0,
                    ..VehicleInput::default()
                },
            )
            .unwrap();
        for _ in 0..60 {
            world.advance(dt).unwrap();
        }
        let braking = world.vehicle_state(&chassis.id).unwrap();
        assert!(
            braking.speed.abs() < driving.speed * 0.22,
            "driving {}, braking {}",
            driving.speed,
            braking.speed
        );
        let mut airborne = driving_body.transform;
        airborne.translation.y = 2.8;
        world.teleport(&chassis.id, airborne).unwrap();
        world.set_linear_velocity(&chassis.id, Vec3::ZERO).unwrap();
        world.advance(dt).unwrap();
        assert!(world
            .vehicle_state(&chassis.id)
            .unwrap()
            .wheels
            .iter()
            .all(|wheel| !wheel.grounded));
        for _ in 0..105 {
            world.advance(dt).unwrap();
        }
        assert!(world
            .vehicle_state(&chassis.id)
            .unwrap()
            .wheels
            .iter()
            .all(|wheel| wheel.grounded));
        (driving_body, driving)
    };
    let left = run(-0.45);
    let right = run(0.45);
    assert!(left.0.transform.translation.x < -0.25, "{left:?}");
    assert!(right.0.transform.translation.x > 0.25, "{right:?}");
    assert_eq!(right, run(0.45));
}

fn four_wheel_spec(chassis: &BodyId) -> VehicleSpec {
    VehicleSpec {
        chassis: chassis.clone(),
        wheels: std::array::from_fn(|index| WheelSpec {
            attachment: Vec3::new(
                if index % 2 == 0 { -0.76 } else { 0.76 },
                -0.10,
                if index < 2 { 0.9 } else { -0.9 },
            ),
            radius: 0.29,
            rest_length: 0.48,
            steerable: index < 2,
            driven: index >= 2,
        }),
        suspension_stiffness: 22.0,
        suspension_damping: 3.4,
        suspension_travel: 0.25,
        max_steer_deg: 28.0,
        max_engine_force: 240.0,
        max_brake_force: 900.0,
    }
}

#[test]
fn plan176_vehicle_leaves_a_ramp_and_lands_without_losing_suspension() {
    let mut chassis = body("car", BodyKind::Dynamic, Vec3::new(0.0, 0.86, -4.0));
    chassis.linear_damping = 0.20;
    chassis.angular_damping = 1.0;
    let floor = body("floor", BodyKind::Fixed, Vec3::new(0.0, -0.2, 0.0));
    let mut ramp = body("ramp", BodyKind::Fixed, Vec3::new(0.0, 0.56, 5.0));
    ramp.transform.rotation = Quat::from_rotation_x(-0.23);
    let mut chassis_shape = collider(
        &chassis,
        ColliderShape::Box {
            half_extents: Vec3::new(0.65, 0.2, 1.0),
        },
    );
    chassis_shape.mass = Some(85.0);
    let colliders = [
        chassis_shape,
        collider(
            &floor,
            ColliderShape::Box {
                half_extents: Vec3::new(15.0, 0.2, 80.0),
            },
        ),
        collider(
            &ramp,
            ColliderShape::Box {
                half_extents: Vec3::new(3.0, 0.09, 2.9),
            },
        ),
    ];
    let config = WorldConfig::default();
    let mut world =
        PhysicsWorldState::new(config, &[chassis.clone(), floor, ramp], &colliders).unwrap();
    world.add_vehicle(&four_wheel_spec(&chassis.id)).unwrap();
    for _ in 0..45 {
        world.advance(config.fixed_dt).unwrap();
    }
    world
        .vehicle_drive(
            &chassis.id,
            VehicleInput {
                throttle: 1.0,
                ..VehicleInput::default()
            },
        )
        .unwrap();
    let mut airborne = false;
    let mut landed = false;
    let mut peak: f32 = 0.0;
    for _ in 0..215 {
        world.advance(config.fixed_dt).unwrap();
        let position = world.state(&chassis.id).unwrap().transform.translation;
        peak = peak.max(position.y);
        let wheels = world.vehicle_state(&chassis.id).unwrap().wheels;
        assert!(wheels
            .iter()
            .all(|wheel| wheel.transform.translation.is_finite()));
        if position.z > 7.5 && position.y > 1.05 && wheels.iter().all(|wheel| !wheel.grounded) {
            airborne = true;
        }
        if airborne && position.z > 10.0 && wheels.iter().all(|wheel| wheel.grounded) {
            landed = true;
            break;
        }
    }
    assert!(
        peak > 1.6 && airborne && landed,
        "peak={peak}, airborne={airborne}, landed={landed}, body={:?}",
        world.state(&chassis.id)
    );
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
    let ground_scale = Mat4::from_scale(Vec3::new(40.0, 2.0, 40.0));
    let ground_item = InstancedLitItem::admit(
        ground.transform.to_matrix() * ground_scale,
        [0.5, 0.6, 0.7, 0.0],
        0.0,
        0.65,
        [0.0; 3],
    )
    .unwrap();
    bindings.push(PhysicsRenderBinding {
        body: ground.id.clone(),
        batch: 1,
        item: 0,
        body_from_mesh: ground_scale,
    });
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
        vec![
            InstancedLitBatch::admit(mesh_key.clone(), items).unwrap(),
            InstancedLitBatch::admit(mesh_key, vec![ground_item])
                .unwrap()
                .with_material(true, BlendMode::Normal, Default::default()),
        ],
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
