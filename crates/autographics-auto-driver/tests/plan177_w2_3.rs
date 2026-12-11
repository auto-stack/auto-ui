use std::path::PathBuf;

use ace_av::age_package::EffectsCommand;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::GpuDevice;
use autographics_auto_driver::lighting_env_scene::LightingEnvSession;
use glam::Vec3;

#[path = "../../autographics-prototype/tests/fixtures/plan177_glb.rs"]
mod glb_fixture;

const MAIN: &str = r#"
use resources: rig
node Scene {
    msg { EmitBurst(str, int) }
    model { var intensity float = 0.2 }
    on {
        .EmitBurst(id str, count int) -> {
            if id == "sparks" && count == 3 { .intensity = 0.8 }
        }
    }
    view-3d {
        camera3d viewpoint {
            eye: (0.0, 1.0, 5.0)
            target: (0.0, 0.65, 0.0)
        }
        hemisphereLight ambient { energy: 1.4 }
        primitive3d indicator {
            kind: "box"
            width: 0.2
            height: 0.2
            depth: 0.2
            position: (-0.9, 0.4, 0.8)
            color: (.intensity, 0.1, 0.2)
        }
        model3d robot {
            model: rig
            deform: true
            position: (0.0, .intensity, 0.0)
            clip: "Idle"
            blend_to: "Reach"
            blend_weight: 0.0
            looping: false
        }
        particleEmitter3d sparks {
            position: (0.9, 0.4, 0.65)
            emit_shape: "sphere"
            emit_radius: 0.10
            burst_count: 2
            rate: 12.0
            max_particles: 64
            lifetime_min: 2.0
            velocity_min: (0.0, 0.2, 0.0)
            velocity_max: (0.1, 0.4, 0.0)
            size_start: 0.12
            color_start: (0.9, 0.35, 0.1)
            seed: 31
        }
    }
}
"#;
const RESOURCES: &str = "let rig = model3d.glb(\"rig.glb\")\n";

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "age-plan177-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let (document, bin, _) = glb_fixture::two_joint_fixture();
        std::fs::write(root.join("rig.glb"), glb_fixture::pack_glb(&document, &bin)).unwrap();
        std::fs::write(root.join("main.at"), MAIN).unwrap();
        std::fs::write(root.join("resources.at"), RESOURCES).unwrap();
        Self { root }
    }

    fn remove_morph_targets(&self) {
        let (mut document, bin, _) = glb_fixture::two_joint_fixture();
        document["nodes"][0]
            .as_object_mut()
            .unwrap()
            .remove("weights");
        document["meshes"][0]
            .as_object_mut()
            .unwrap()
            .remove("weights");
        document["meshes"][0]["primitives"][0]
            .as_object_mut()
            .unwrap()
            .remove("targets");
        let reach = &mut document["animations"][1];
        reach["samplers"].as_array_mut().unwrap().truncate(1);
        reach["channels"].as_array_mut().unwrap().truncate(1);
        std::fs::write(
            self.root.join("rig.glb"),
            glb_fixture::pack_glb(&document, &bin),
        )
        .unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Ok(files) = std::fs::read_dir(&self.root) {
            for file in files.flatten() {
                let _ = std::fs::remove_file(file.path());
            }
        }
        let _ = std::fs::remove_dir(&self.root);
    }
}

#[test]
fn plan177_resident_effects_commands_publish_model_and_emitter_or_keep_old() {
    let fixture = Fixture::new();
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let camera = Camera3d {
        eye: Vec3::new(0.0, 1.0, 5.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect: 1.5,
            near: 0.1,
            far: 50.0,
        },
    };
    let mut scene = LightingEnvSession::mount_effects(
        &mut runtime,
        &[
            ("main".into(), MAIN.into()),
            ("resources".into(), RESOURCES.into()),
        ],
        "main",
        fixture.root.clone(),
        [384.0, 256.0],
        camera.eye,
        camera.view_proj(),
    )
    .unwrap();
    let initial = scene.effects_witness().unwrap();
    assert_eq!(initial.emitters["sparks"].active_particles, 2);
    assert_eq!(initial.models["robot"].nodes[0].joints[1][12], 0.0);
    assert_eq!(scene.current_frame().batches[0].items[0].color[0], 0.2);
    assert_eq!(
        scene.current_frame().batches[2].items[0].model.w_axis.y,
        0.2
    );
    let burst = EffectsCommand::EmitBurst {
        id: "sparks".into(),
        count: 3,
    };
    scene.effects_command(&mut runtime, &burst).unwrap();
    assert_eq!(scene.current_frame().batches[0].items[0].color[0], 0.8);
    assert_eq!(
        scene.current_frame().batches[2].items[0].model.w_axis.y,
        0.8
    );
    scene.step(&mut runtime, 0.25).unwrap();
    let pose = EffectsCommand::SetModelPose {
        id: "robot".into(),
        clip: Some("Idle".into()),
        blend_to: Some("Reach".into()),
        blend_weight: 0.5,
        morph_weights: Some(vec![0.7]),
        seconds: 0.5,
    };
    scene.effects_command(&mut runtime, &pose).unwrap();
    let changed = scene.effects_witness().unwrap();
    assert_eq!(changed.emitters["sparks"].active_particles, 8);
    assert!((changed.models["robot"].nodes[0].joints[1][12] - 0.25).abs() < 1e-6);
    assert_eq!(changed.models["robot"].nodes[0].morph_weights, [0.7]);
    runtime.frame(None, &Default::default()).unwrap();
    let stats = scene.stats(&runtime).unwrap();
    assert_eq!(
        (stats.draw_calls, stats.instances, stats.active_particles),
        (3, 10, 8)
    );
    let generation = scene.generation();
    let mut invalid = pose.clone();
    if let EffectsCommand::SetModelPose { blend_weight, .. } = &mut invalid {
        *blend_weight = 9.0;
    }
    assert!(scene
        .effects_command(&mut runtime, &invalid)
        .unwrap_err()
        .contains("deformation.command"));
    assert_eq!(scene.generation(), generation);
    assert_eq!(scene.effects_witness().unwrap(), changed);
    let morph_command = |weights| {
        let mut command = pose.clone();
        if let EffectsCommand::SetModelPose { morph_weights, .. } = &mut command {
            *morph_weights = Some(weights);
        }
        command
    };
    for weights in [vec![0.1; 2], vec![0.1; 9], vec![f32::NAN]] {
        assert!(scene
            .effects_command(&mut runtime, &morph_command(weights))
            .unwrap_err()
            .contains("deformation.morph_weights"));
    }
    assert_eq!(scene.generation(), generation);
    assert_eq!(scene.effects_witness().unwrap(), changed);
    let source = MAIN.replace(
        "seed: 31",
        "seed: 31\n            albedo_map: \"missing.png\"",
    );
    let rejected = scene.stage_update(
        &[
            ("main".into(), source),
            ("resources".into(), RESOURCES.into()),
        ],
        "main",
    );
    assert!(rejected.err().unwrap().contains("particles.texture"));
    scene.send(&mut runtime, ".Restart").unwrap();
    assert_eq!(scene.effects_witness().unwrap(), initial);
    assert_eq!(scene.current_frame().batches[0].items[0].color[0], 0.2);
    scene.close(&mut runtime).unwrap();

    fixture.remove_morph_targets();
    let mut skin_only = LightingEnvSession::mount_effects(
        &mut runtime,
        &[
            ("main".into(), MAIN.into()),
            ("resources".into(), RESOURCES.into()),
        ],
        "main",
        fixture.root.clone(),
        [384.0, 256.0],
        camera.eye,
        camera.view_proj(),
    )
    .unwrap();
    let generation = skin_only.generation();
    let before = skin_only.effects_witness().unwrap();
    let frame = skin_only.current_frame().clone();
    assert!(before.models["robot"].nodes[0].morph_weights.is_empty());
    assert!(skin_only
        .effects_command(&mut runtime, &morph_command(vec![0.7]))
        .unwrap_err()
        .contains("model has no Morph Targets"));
    let invalid_author = MAIN.replace(
        "looping: false",
        "looping: false\n            morph_weights: [0.7]",
    );
    assert!(skin_only
        .stage_update(
            &[
                ("main".into(), invalid_author),
                ("resources".into(), RESOURCES.into())
            ],
            "main",
        )
        .err()
        .unwrap()
        .contains("model has no Morph Targets"));
    assert_eq!(skin_only.generation(), generation);
    assert_eq!(skin_only.effects_witness().unwrap(), before);
    assert_eq!(skin_only.current_frame(), &frame);
    skin_only.close(&mut runtime).unwrap();
}

#[test]
fn plan177_player_effects_reports_real_stats_and_repeatable_pixels() {
    let fixture = Fixture::new();
    let run = |prefix: &str, actions: &[&str]| {
        let png = fixture.root.join(format!("{prefix}.png"));
        let stats = fixture.root.join(format!("{prefix}-stats.json"));
        let effects = fixture.root.join(format!("{prefix}-effects.json"));
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_age-scene-player"))
            .arg(&fixture.root)
            .arg(&png)
            .arg("--particles-skinning")
            .arg("--stats-json")
            .arg(&stats)
            .arg("--effects-json")
            .arg(&effects)
            .args(actions)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        (
            std::fs::read(png).unwrap(),
            std::fs::read(stats).unwrap(),
            std::fs::read(effects).unwrap(),
        )
    };
    let actions = [
        "--step",
        "0.25",
        "--effects-command",
        r#"{"command":"EmitBurst","id":"sparks","count":3}"#,
        "--effects-command",
        r#"{"command":"SetModelPose","id":"robot","clip":"Idle","blend_to":"Reach","blend_weight":0.5,"seconds":0.5}"#,
    ];
    let first = run("first", &actions);
    let second = run("second", &actions);
    assert_eq!(first, second);
    let (_, view) = MAIN.split_once("    view-3d {").unwrap();
    let view = view.replace(".intensity", "0.8");
    std::fs::write(
        fixture.root.join("main.at"),
        format!("use resources: rig\nnode Scene {{\n    view-3d {{{view}"),
    )
    .unwrap();
    assert_eq!(run("static", &actions), first);
    let stats: serde_json::Value = serde_json::from_slice(&first.1).unwrap();
    let witness: serde_json::Value = serde_json::from_slice(&first.2).unwrap();
    assert_eq!(stats["active_particles"], 8);
    assert_eq!(stats["draw_calls"], 3);
    assert_eq!(
        witness["models"]["robot"]["nodes"][0]["joints"][1][12],
        0.25
    );
}
