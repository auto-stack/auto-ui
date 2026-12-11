use std::path::Path;

use ace_av::age_package::{PhysicsBodyRef, PhysicsCommand};
use agp::host::surface_runtime::SurfaceRuntime;
use agp::physics3d::SweepShape;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::GpuDevice;
use autographics_auto_driver::lighting_env_scene::LightingEnvSession;
use glam::Vec3;

const SCENE: &str = r#"
node World {
    msg {
        TriggerEnter(str, int, str, int)
        TriggerExit(str, int, str, int)
    }
    model { var mark float = 0.1 }
    on {
        .TriggerEnter(sensor str, sensor_index int, body str, body_index int) -> {
            if sensor == "gate" && sensor_index == -1 && body == "box_body" && body_index == -1 {
                .mark = 1.0
            }
        }
        .TriggerExit(sensor str, sensor_index int, body str, body_index int) -> {
            if sensor == "gate" && sensor_index == -1 && body == "box_body" && body_index == -1 {
                .mark = 0.8
            }
        }
    }
    view-3d {
        camera3d viewpoint {
            eye: (4.0, 4.0, 7.0)
            target: (0.0, 0.9, 0.0)
        }
        primitive3d falling {
            kind: "box"
            width: 0.5
            height: 0.5
            depth: 0.5
            position: (0.0, 2.5, 0.0)
            color: (.mark, 0.1, 0.2)
        }
        primitive3d floor_mesh {
            kind: "box"
            width: 9.0
            height: 0.4
            depth: 9.0
            position: (0.0, -0.2, 0.0)
            color: (0.3, 0.4, 0.5)
        }
        primitive3d marker_mesh {
            kind: "box"
            width: 0.1
            height: 0.1
            depth: 0.1
            position: (3.0, 1.2, 0.0)
        }
        physicsWorld3d simulation {
            seed: 11
            max_substeps: 8
        }
        rigidBody3d box_body {
            target_node: "falling"
            body_type: "dynamic"
        }
        rigidBody3d floor {
            target_node: "floor_mesh"
            body_type: "fixed"
        }
        rigidBody3d gate {
            target_node: "marker_mesh"
            body_type: "fixed"
        }
        collider3d cube_collider {
            body: "box_body"
            shape: "box"
            half_extents: (0.25, 0.25, 0.25)
            mass: 2.0
        }
        collider3d ground_collider {
            body: "floor"
            shape: "box"
            half_extents: (4.5, 0.2, 4.5)
        }
        collider3d gate_collider {
            body: "gate"
            shape: "box"
            half_extents: (4.0, 0.1, 1.0)
            is_sensor: true
        }
    }
}
"#;

const FOLLOW_SCENE: &str = r#"
node World {
    msg { Move }
    model { var x float = 1.0 }
    on { .Move -> { .x = 3.0 } }
    view-3d {
        physicsWorld3d simulation {}
        cameraController3d follow {
            mode: "follow"
            target_node: "marker"
            target: (0.5, 0.0, 0.0)
            damping: 0.0
        }
        primitive3d marker {
            kind: "box"
            position: (.x, 0.0, 0.0)
        }
        rigidBody3d marker_body {
            target_node: "marker"
            body_type: "kinematic"
        }
        collider3d marker_shape {
            body: "marker_body"
            shape: "box"
            half_extents: (0.5, 0.5, 0.5)
        }
    }
}
"#;

fn mount_source(runtime: &mut SurfaceRuntime, source: &str) -> LightingEnvSession {
    let camera = Camera3d {
        eye: Vec3::new(4.0, 4.0, 7.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect: 1.5,
            near: 0.1,
            far: 50.0,
        },
    };
    LightingEnvSession::mount_physics(
        runtime,
        &[("main".into(), source.into())],
        "main",
        ".".into(),
        [384.0, 256.0],
        camera.eye,
        camera.view_proj(),
    )
    .unwrap()
}

#[test]
fn plan176_av_host_dispatches_physics_events_and_keeps_last_good() {
    let gpu = GpuDevice::new().unwrap();
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let mut scene = mount_source(&mut runtime, SCENE);
    let capture_color =
        |scene: &LightingEnvSession| scene.current_frame().batches[0].items[0].color[0];
    assert_eq!(capture_color(&scene), 0.1);
    let initial = scene.physics_witness().unwrap();
    assert_eq!(
        (
            initial.tick,
            initial.body_count,
            initial.collider_count,
            initial.seed
        ),
        (0, 3, 3, 11)
    );
    let body = PhysicsBodyRef {
        name: "box_body".into(),
        instance: None,
    };
    let impulse = PhysicsCommand::ApplyImpulse {
        body: body.clone(),
        impulse: [0.4, 0.0, 0.0],
    };
    scene
        .physics_command(&mut runtime, impulse.clone())
        .unwrap();
    assert!((scene.physics_witness().unwrap().bodies[0].velocity[0] - 0.2).abs() < 1e-6);
    let ray = scene
        .physics_raycast(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y, 6.0)
        .unwrap()
        .unwrap();
    assert_eq!(ray.body.name, "box_body");
    let sweep = scene
        .physics_shapecast(
            SweepShape::Sphere { radius: 0.1 },
            Vec3::new(0.0, 5.0, 0.0),
            Vec3::NEG_Y,
            6.0,
        )
        .unwrap()
        .unwrap();
    assert!(sweep.distance < ray.distance);
    let run = |runtime: &mut SurfaceRuntime, scene: &mut LightingEnvSession| {
        let mut saw_enter = false;
        for _ in 0..17 {
            scene.step(runtime, 0.10).unwrap();
            saw_enter |= capture_color(scene) == 1.0;
        }
        assert!(saw_enter);
        assert_eq!(capture_color(scene), 0.8);
        scene.physics_witness().unwrap()
    };
    let first = run(&mut runtime, &mut scene);
    let expected_y = 0.25;
    assert_eq!(first.tick, 102);
    assert!((first.bodies[0].pose.position[1] - expected_y).abs() < 0.015);
    assert!(first
        .events
        .iter()
        .any(|event| event.kind == "TriggerEnter"));
    assert!(first.events.iter().any(|event| event.kind == "TriggerExit"));
    assert!(first
        .events
        .iter()
        .any(|event| event.kind == "CollisionStart"));
    let invalid = PhysicsCommand::SetLinearVelocity {
        body,
        velocity: [f32::NAN, 0.0, 0.0],
    };
    let generation = scene.generation();
    assert!(scene
        .physics_command(&mut runtime, invalid)
        .unwrap_err()
        .contains("physics.velocity"));
    assert_eq!(scene.generation(), generation);
    assert_eq!(scene.physics_witness(), Some(first.clone()));
    let broken = SCENE.replace("(0.25, 0.25, 0.25)", "(0.0, 0.25, 0.25)");
    let rejected = scene.stage_update(&[("main".into(), broken)], "main");
    assert!(rejected
        .err()
        .unwrap()
        .contains("cube_collider.half_extents"));
    assert_eq!(scene.physics_witness(), Some(first.clone()));
    scene.send(&mut runtime, ".Restart").unwrap();
    assert_eq!(scene.physics_witness(), Some(initial));
    assert_eq!(capture_color(&scene), 0.1);
    scene.physics_command(&mut runtime, impulse).unwrap();
    assert_eq!(run(&mut runtime, &mut scene), first);
    scene.close(&mut runtime).unwrap();
}

#[test]
fn plan176_follow_keeps_the_authored_offset_after_a_physics_tick() {
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = mount_source(&mut runtime, FOLLOW_SCENE);
    assert_eq!(scene.camera().target.x, 1.5);
    scene.send(&mut runtime, "Move").unwrap();
    assert_eq!(scene.camera().target.x, 3.5);
    for _ in 0..2 {
        scene.step(&mut runtime, 1.0 / 60.0).unwrap();
        assert_eq!(
            scene.physics_witness().unwrap().bodies[0].pose.position[0],
            3.0
        );
        assert_eq!(scene.camera().target.x, 3.5);
    }
    scene.close(&mut runtime).unwrap();
}

#[test]
fn plan176_trigger_updates_author_pose_at_the_same_fixed_tick_in_each_grouping() {
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let source = SCENE.replace("(3.0, 1.2, 0.0)", "(.mark, 1.2, 0.0)");
    let mut scene = mount_source(&mut runtime, &source);
    let dt = 1.0 / 60.0;
    for _ in 0..4 {
        scene.step(&mut runtime, 8.0 * dt).unwrap();
    }
    let grouped = scene.physics_witness().unwrap();
    assert_eq!(grouped.tick, 32);
    assert_eq!(grouped.bodies[2].pose.position[0], 1.0);
    assert_eq!(grouped.events[0].tick, 28);
    assert_eq!(
        scene.current_frame().batches[2].items[0].model.w_axis.x,
        1.0
    );
    scene.send(&mut runtime, "Restart").unwrap();
    for _ in 0..32 {
        scene.step(&mut runtime, dt).unwrap();
    }
    assert_eq!(scene.physics_witness().unwrap(), grouped);
    assert_eq!(
        scene.current_frame().batches[2].items[0].model.w_axis.x,
        1.0
    );
    scene.close(&mut runtime).unwrap();

    let invalid_after_enter = source.replace("width: 0.1", "width: 0.5 - .mark");
    let mut scene = mount_source(&mut runtime, &invalid_after_enter);
    for _ in 0..3 {
        scene.step(&mut runtime, 8.0 * dt).unwrap();
    }
    let previous = scene.physics_witness().unwrap();
    let generation = scene.generation();
    for _ in 0..2 {
        let rejection = scene.step(&mut runtime, 8.0 * dt).unwrap_err();
        assert!(rejection.contains("physics.substep"), "{rejection}");
        assert_eq!(scene.physics_witness().unwrap(), previous);
        assert_eq!(scene.generation(), generation);
        assert_eq!(scene.current_frame().batches[0].items[0].color[0], 0.1);
    }
    scene.close(&mut runtime).unwrap();
}

#[test]
fn plan176_scene_player_physics_witness_and_restart_are_deterministic() {
    let temporary = std::env::temp_dir().join(format!(
        "age-plan176-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&temporary).unwrap();
    let run = |name: &str, prefix: &[&str]| {
        let png = temporary.join(format!("{name}.png"));
        let json = temporary.join(format!("{name}.json"));
        let stats = temporary.join(format!("{name}-stats.json"));
        let result = std::process::Command::new(env!("CARGO_BIN_EXE_age-scene-player"))
            .arg(&temporary)
            .arg(&png)
            .args(["--physics", "--physics-json"])
            .arg(&json)
            .arg("--stats-json")
            .arg(&stats)
            .args(prefix)
            .args(["--step", "0.1", "--step", "0.1", "--step", "0.1"])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let load = |file: &Path| std::fs::read(file).unwrap();
        (load(&json), load(&png), load(&stats))
    };
    let source = temporary.join("main.at");
    let file_backed = SCENE.replace(
        "primitive3d marker_mesh {\n            kind: \"box\"\n            width: 0.1\n            height: 0.1\n            depth: 0.1",
        "model3d marker_mesh {\n            model: marker",
    );
    assert_ne!(file_backed, SCENE);
    let export = "let marker = model3d.glb(\"marker.glb\")\n";
    std::fs::write(temporary.join("resources.at"), export).unwrap();
    let glb = include_bytes!("../research/asset-probe/two-parts.glb");
    std::fs::write(temporary.join("marker.glb"), glb).unwrap();
    std::fs::write(&source, format!("use resources: marker\n{file_backed}")).unwrap();
    let first = run("a", &[]);
    let second = run("b", &["--tick", "0.1", "--send", "Restart"]);
    assert_eq!(first, second);
    let witness: serde_json::Value = serde_json::from_slice(&first.0).unwrap();
    let stats: serde_json::Value = serde_json::from_slice(&first.2).unwrap();
    assert_eq!(witness["tick"], 18);
    assert_eq!(witness["body_count"], 3);
    assert_eq!(stats["draw_calls"], 4);
    assert_eq!(stats["instances"], 4);
    assert!(witness["bodies"][0]["position"][1].as_f64().unwrap() < 2.1);
    let (_, view) = file_backed.split_once("    view-3d {").unwrap();
    let no_handlers = view.replace(".mark", "0.1");
    std::fs::write(
        &source,
        format!("use resources: marker\nnode World {{\n    view-3d {{{no_handlers}"),
    )
    .unwrap();
    assert_eq!(run("static", &[]), first);
    for file in std::fs::read_dir(&temporary).unwrap() {
        std::fs::remove_file(file.unwrap().path()).unwrap();
    }
    std::fs::remove_dir(temporary).unwrap();
}
