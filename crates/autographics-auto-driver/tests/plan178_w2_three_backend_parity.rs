#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use ace_av::age_package::{EffectsCommand, PhysicsCommand};
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::GpuDevice;
use autographics_auto_driver::lighting_env_scene::{
    EffectsWitness, LightingEnvSession, PhysicsWitness, PickingEvent3d, PointerPhase3d,
    PreparedLightingEnv, Wave2Module, Wave2SceneProfile,
};
use glam::{Mat4, Vec2, Vec3};

#[path = "../../autographics-prototype/tests/fixtures/plan177_glb.rs"]
mod glb_fixture;

const PIXELS: [f32; 2] = [160.0, 120.0];
const EYE: Vec3 = Vec3::new(0.0, 0.0, 6.0);

fn view_projection() -> Mat4 {
    Camera3d {
        eye: EYE,
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect: PIXELS[0] / PIXELS[1],
            near: 0.1,
            far: 200.0,
        },
    }
    .view_proj()
}

fn fixture() -> (PathBuf, Vec<(String, String)>) {
    let root = std::env::var_os("AGE_PLAN178_ARTIFACTS")
        .map(PathBuf::from)
        .expect("wave2.preparation: set AGE_PLAN178_ARTIFACTS to the prepared fixture root");
    let sources = vec![
        (
            "main".into(),
            include_str!("fixtures_plan178/main.at").into(),
        ),
        (
            "resources".into(),
            include_str!("fixtures_plan178/resources.at").into(),
        ),
    ];
    (root, sources)
}

fn project_root(root: &Path) -> PathBuf {
    root.join("project")
}

fn physics_sources() -> Vec<(String, String)> {
    vec![(
        "main".into(),
        include_str!("fixtures_plan178/physics.at").into(),
    )]
}

fn write_texture(path: &Path, color: [u8; 4]) {
    let mut encoder = png::Encoder::new(fs::File::create(path).unwrap(), 2, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&color.repeat(4))
        .unwrap();
}

fn prepare(ac: bool) {
    let start = Instant::now();
    let (root, sources) = fixture();
    let project = project_root(&root);
    fs::create_dir_all(&project).unwrap();
    for (name, source) in &sources {
        fs::write(project.join(format!("{name}.at")), source).unwrap();
    }
    let (document, bin, _) = glb_fixture::two_joint_fixture();
    fs::write(
        project.join("rig.glb"),
        glb_fixture::pack_glb(&document, &bin),
    )
    .unwrap();
    write_texture(&project.join("spark.png"), [255, 227, 169, 255]);
    let backend = if ac { "ac" } else { "a2r" };
    let dir = root.join(backend);
    PreparedLightingEnv::prepare_wave2_module(
        &sources,
        "main",
        project,
        native_module(backend, &dir, false, Wave2SceneProfile::Unified),
        PIXELS,
        EYE,
        view_projection(),
    )
    .expect("build and admit Wave 2 module");
    let physics = physics_sources();
    let physics_project = root.join("physics-project");
    fs::create_dir_all(&physics_project).unwrap();
    fs::write(physics_project.join("main.at"), &physics[0].1).unwrap();
    let dir = root.join(format!("physics-{backend}"));
    PreparedLightingEnv::prepare_wave2_module(
        &physics,
        "main",
        physics_project,
        native_module(backend, &dir, false, Wave2SceneProfile::Physics),
        PIXELS,
        EYE,
        view_projection(),
    )
    .expect("build and admit the physics specialty module");
    println!(
        "module preparation {} {:.6}s",
        backend,
        start.elapsed().as_secs_f64()
    );
}

#[test]
#[ignore = "explicit build lane, run alone before the daily prebuilt runtime gates"]
fn prepare_ac_wave2_build_lane() {
    prepare(true);
}

#[test]
#[ignore = "explicit build lane, run alone before the daily prebuilt runtime gates"]
fn prepare_a2r_wave2_build_lane() {
    prepare(false);
}

#[derive(Debug, PartialEq)]
struct Witness {
    pick: PickingEvent3d,
    physics: PhysicsWitness,
    effects: EffectsWitness,
    eye: Vec3,
}

fn drive(
    runtime: &mut SurfaceRuntime,
    prepared: PreparedLightingEnv,
    backend: &str,
) -> (Witness, Vec<u8>) {
    let mut scene = prepared
        .mount(runtime, PIXELS, EYE, view_projection())
        .unwrap();
    assert_eq!(scene.backend(), backend);
    assert_eq!(scene.module_sha256().is_some(), backend != "av");
    let miss = scene
        .pointer_event(runtime, PointerPhase3d::Down, Vec2::splat(4.0), 1.0)
        .unwrap();
    assert!(!miss.hit);
    let pick = scene
        .pointer_event(
            runtime,
            PointerPhase3d::Down,
            Vec2::new(PIXELS[0], PIXELS[1]) * 0.25,
            2.0,
        )
        .unwrap();
    assert_eq!(
        (pick.node_id.as_str(), pick.instance_id),
        ("target", Some(0))
    );
    assert_eq!(scene.current_frame().batches[0].items[0].color[0], 0.5);
    let generation = scene.generation();
    let bad = scene.send(runtime, "BadCamera").unwrap_err();
    assert!(bad.contains("camera"), "{bad}");
    assert_eq!(scene.generation(), generation);
    assert_eq!(scene.current_frame().batches[0].items[0].color[0], 0.5);

    scene
        .physics_command(
            runtime,
            PhysicsCommand::CharacterMove {
                id: "character".into(),
                velocity: [1.8, 0.0, 0.0],
                jump: false,
            },
        )
        .unwrap();
    scene
        .effects_command(
            runtime,
            &EffectsCommand::EmitBurst {
                id: "sparks".into(),
                count: 3,
            },
        )
        .unwrap();
    assert_eq!(scene.current_frame().batches[0].items[0].color[2], 0.8);
    scene
        .effects_command(
            runtime,
            &EffectsCommand::SetModelPose {
                id: "actor".into(),
                clip: Some("Idle".into()),
                blend_to: Some("Reach".into()),
                blend_weight: 0.62,
                morph_weights: Some(vec![0.71]),
                seconds: 0.45,
            },
        )
        .unwrap();
    scene
        .step_camera(
            runtime,
            0.1,
            CameraControlInput {
                look: Vec2::new(14.0, -2.0),
                ..Default::default()
            },
        )
        .unwrap();
    for _ in 0..10 {
        scene.step(runtime, 0.1).unwrap();
    }
    assert_eq!(
        scene.current_frame().batches[0].items[0].color[..2],
        [0.5, 0.8]
    );
    let physics = scene.physics_witness().unwrap();
    assert_eq!(physics.tick, 66);
    assert!(physics.events.iter().any(|e| e.kind == "TriggerEnter"));
    let position = |name| {
        physics
            .bodies
            .iter()
            .find(|body| body.body.name == name)
            .unwrap()
            .pose
            .position
    };
    assert!((position("box_body")[1] + 0.75).abs() < 0.03);
    assert!(position("walker")[0] > 1.8);
    let effects = scene.effects_witness().unwrap();
    assert_eq!(effects.emitters["sparks"].active_particles, 3);
    assert_eq!(effects.models["actor"].blend_weight, 0.62);
    assert!(effects.models["actor"]
        .nodes
        .iter()
        .any(|node| !node.joints.is_empty() && node.morph_weights == [0.71]));
    let eye = scene.camera().eye;
    assert!(eye.x.abs() > 0.15);
    runtime.frame(None, &Default::default()).unwrap();
    let (_, png, _, _) = runtime.capture(scene.surface(), "plan178").unwrap();
    scene.send(runtime, "Restart").unwrap();
    assert_eq!(scene.physics_witness().unwrap().tick, 0);
    assert_eq!(
        scene.effects_witness().unwrap().emitters["sparks"].active_particles,
        0
    );
    assert_eq!(
        scene.current_frame().batches[0].items[0].color[..2],
        [0.1, 0.1]
    );
    scene.close(runtime).unwrap();
    (
        Witness {
            pick,
            physics,
            effects,
            eye,
        },
        png,
    )
}

fn pixels(png: &[u8]) -> Vec<u8> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    bytes.truncate(info.buffer_size());
    bytes
}

#[test]
fn plan178_three_backends_pick_physics_particles_and_skin_parity() {
    let start = Instant::now();
    let (root, sources) = fixture();
    let project = project_root(&root);
    let vp = view_projection();
    let av = PreparedLightingEnv::prepare_wave2(&sources, "main", project.clone(), PIXELS, EYE, vp)
        .unwrap();
    let ac = PreparedLightingEnv::prepare_wave2_module(
        &sources,
        "main",
        project.clone(),
        Wave2Module::Ac {
            directory: &root.join("ac"),
            prebuilt: true,
            profile: Wave2SceneProfile::Unified,
        },
        PIXELS,
        EYE,
        vp,
    )
    .unwrap();
    let a2r = PreparedLightingEnv::prepare_wave2_module(
        &sources,
        "main",
        project,
        Wave2Module::A2r {
            directory: &root.join("a2r"),
            prebuilt: true,
            profile: Wave2SceneProfile::Unified,
        },
        PIXELS,
        EYE,
        vp,
    )
    .unwrap();
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let (expected, av_png) = drive(&mut runtime, av, "av");
    let av_pixels = pixels(&av_png);
    assert!(av_pixels
        .windows(8)
        .any(|window| window[..4] != window[4..]));
    for (session, backend) in [(ac, "ac"), (a2r, "a2r")] {
        let (actual, png) = drive(&mut runtime, session, backend);
        assert_eq!(expected, actual, "{backend} witness");
        let native_pixels = pixels(&png);
        assert_eq!(av_pixels.len(), native_pixels.len());
        let max = av_pixels
            .iter()
            .zip(native_pixels)
            .map(|(a, b)| a.abs_diff(b))
            .max()
            .unwrap();
        println!("{backend} max_channel_diff={max}");
        assert!(max <= 2, "{backend} max_channel_diff={max}");
    }
    println!(
        "three-backend replay and restart {:.6}s",
        start.elapsed().as_secs_f64()
    );
}

fn prebuilt<'a>(backend: &str, directory: &'a Path) -> Wave2Module<'a> {
    native_module(backend, directory, true, Wave2SceneProfile::Unified)
}

fn native_module<'a>(
    backend: &str,
    directory: &'a Path,
    prebuilt: bool,
    profile: Wave2SceneProfile,
) -> Wave2Module<'a> {
    if backend == "ac" {
        Wave2Module::Ac {
            directory,
            prebuilt,
            profile,
        }
    } else {
        Wave2Module::A2r {
            directory,
            prebuilt,
            profile,
        }
    }
}

#[test]
fn plan178_rejected_frame_restores_live_native_owned_state() {
    let start = Instant::now();
    let (root, sources) = fixture();
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    for backend in ["ac", "a2r"] {
        let prepared = PreparedLightingEnv::prepare_wave2_module(
            &sources,
            "main",
            project_root(&root),
            prebuilt(backend, &root.join(backend)),
            PIXELS,
            EYE,
            view_projection(),
        )
        .unwrap();
        let mut scene = prepared
            .mount(&mut runtime, PIXELS, EYE, view_projection())
            .unwrap();
        scene
            .step_with_messages(&mut runtime, &["AddState"; 512], 0.0)
            .unwrap();
        let before = scene.generation();
        let error = scene
            .step_with_messages(&mut runtime, &["PoisonState", "BadCamera"], 0.0)
            .unwrap_err();
        assert!(error.contains("camera"), "{backend}: {error}");
        assert_eq!(scene.generation(), before, "{backend}");
        scene
            .step_with_messages(&mut runtime, &["AddState", "CheckState"], 0.0)
            .unwrap();
        assert_eq!(
            scene.current_frame().batches[0].items[0].color[0],
            0.75,
            "{backend}"
        );
        scene.close(&mut runtime).unwrap();
    }
    println!(
        "native rollback after 512 messages {:.6}s",
        start.elapsed().as_secs_f64()
    );
}

#[test]
fn plan178_life_ticks_only_run_in_unified_profile() {
    let start = Instant::now();
    let (root, sources) = fixture();
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    for backend in ["av", "ac", "a2r"] {
        let project = project_root(&root);
        let prepared = if backend == "av" {
            PreparedLightingEnv::prepare_wave2(
                &sources,
                "main",
                project,
                PIXELS,
                EYE,
                view_projection(),
            )
        } else {
            PreparedLightingEnv::prepare_wave2_module(
                &sources,
                "main",
                project,
                prebuilt(backend, &root.join(backend)),
                PIXELS,
                EYE,
                view_projection(),
            )
        }
        .unwrap();
        let mut scene = prepared
            .mount(&mut runtime, PIXELS, EYE, view_projection())
            .unwrap();
        scene.step(&mut runtime, 1.0 / 60.0).unwrap();
        scene.send(&mut runtime, "ShowTicks").unwrap();
        assert_eq!(
            scene.current_frame().batches[0].items[0].color[0],
            0.25,
            "{backend}"
        );
        scene.close(&mut runtime).unwrap();
    }
    let sources = physics_sources();
    for backend in ["av", "ac", "a2r"] {
        let project = root.join("physics-project");
        let mut scene = if backend == "av" {
            LightingEnvSession::mount_physics(
                &mut runtime,
                &sources,
                "main",
                project,
                PIXELS,
                EYE,
                view_projection(),
            )
        } else {
            let directory = root.join(format!("physics-{backend}"));
            PreparedLightingEnv::prepare_wave2_module(
                &sources,
                "main",
                project,
                native_module(backend, &directory, true, Wave2SceneProfile::Physics),
                PIXELS,
                EYE,
                view_projection(),
            )
            .unwrap()
            .mount(&mut runtime, PIXELS, EYE, view_projection())
        }
        .unwrap();
        scene.step(&mut runtime, 1.0 / 60.0).unwrap();
        assert_eq!(scene.physics_witness().unwrap().tick, 1, "{backend}");
        assert_eq!(
            scene.current_frame().batches[0].items[0].color[0],
            0.4,
            "{backend}"
        );
        scene.close(&mut runtime).unwrap();
    }
    println!(
        "Wave 2 profile tick rules {:.6}s",
        start.elapsed().as_secs_f64()
    );
}

#[test]
fn plan178_native_specialty_checks_source_before_loading_or_building() {
    let start = Instant::now();
    let (root, sources) = fixture();
    let project = project_root(&root);
    let unused = root.join("specialty-must-not-build");
    for (profile, diagnostic) in [
        (Wave2SceneProfile::Physics, "source.age.effects-capability"),
        (Wave2SceneProfile::Effects, "source.age.physics-capability"),
    ] {
        for backend in ["ac", "a2r"] {
            for (directory, prebuilt) in [(root.join(backend), true), (unused.clone(), false)] {
                let error = PreparedLightingEnv::prepare_wave2_module(
                    &sources,
                    "main",
                    project.clone(),
                    native_module(backend, &directory, prebuilt, profile),
                    PIXELS,
                    EYE,
                    view_projection(),
                )
                .err()
                .expect("specialty accepted a mixed scene");
                assert!(error.contains(diagnostic), "{backend}: {error}");
            }
        }
    }
    assert!(!unused.exists());
    println!(
        "native specialty negative controls {:.6}s",
        start.elapsed().as_secs_f64()
    );
}

#[test]
fn plan178_prebuilt_projection_frames_and_emitter_texture_are_checked() {
    let start = Instant::now();
    let (root, sources) = fixture();
    let project = project_root(&root);
    let altered = root.join(format!("altered-frame-{}", std::process::id()));
    fs::create_dir_all(&altered).unwrap();
    for (backend, extension) in [("ac", "acmod"), ("a2r", "a2rmod")] {
        let copy = altered.join(backend);
        fs::create_dir_all(&copy).unwrap();
        for entry in fs::read_dir(root.join(backend)).unwrap() {
            let entry = entry.unwrap();
            if entry.path().is_file() {
                fs::copy(entry.path(), copy.join(entry.file_name())).unwrap();
            }
        }
        let path = copy.join(format!("main.{extension}.json"));
        let original = fs::read(&path).unwrap();
        for (table, field, changed, diagnostic) in [
            (
                "scene_reads",
                "kind",
                serde_json::json!("str"),
                "invalid Wave 2 scene read",
            ),
            (
                "batch_reads",
                "row",
                serde_json::json!("actor"),
                "invalid Wave 2 batch read",
            ),
        ] {
            let mut receipt: serde_json::Value = serde_json::from_slice(&original).unwrap();
            assert_ne!(receipt[table][0][field], changed);
            receipt[table][0][field] = changed;
            fs::write(&path, serde_json::to_vec(&receipt).unwrap()).unwrap();
            let error = PreparedLightingEnv::prepare_wave2_module(
                &sources,
                "main",
                project.clone(),
                prebuilt(backend, &copy),
                PIXELS,
                EYE,
                view_projection(),
            )
            .err()
            .expect("native projection frame was not checked");
            assert!(error.contains(diagnostic), "{backend}: {error}");
        }
    }
    let changed_project = altered.join("project");
    fs::create_dir_all(&changed_project).unwrap();
    fs::copy(project.join("rig.glb"), changed_project.join("rig.glb")).unwrap();
    write_texture(&changed_project.join("spark.png"), [40, 210, 255, 255]);
    for backend in ["ac", "a2r"] {
        let error = PreparedLightingEnv::prepare_wave2_module(
            &sources,
            "main",
            changed_project.clone(),
            prebuilt(backend, &root.join(backend)),
            PIXELS,
            EYE,
            view_projection(),
        )
        .err()
        .expect("changed native emitter texture was accepted");
        assert!(
            error.starts_with("wave2.texture-receipt:"),
            "{backend}: {error}"
        );
    }
    fs::remove_dir_all(altered).unwrap();
    println!(
        "native frame and asset negative controls {:.6}s",
        start.elapsed().as_secs_f64()
    );
}

#[test]
fn plan178_invalid_deformed_bindings_and_missing_physics_are_rejected() {
    let start = Instant::now();
    let (root, sources) = fixture();
    let project = project_root(&root);
    for (before, after, diagnostic) in [
        (
            "deform: true",
            "deform: true\n            pickable: true",
            "deformation.pickable:",
        ),
        (
            "target_node: \"falling\"",
            "target_node: \"actor\"",
            "physics.target:",
        ),
    ] {
        let mut modified = sources.clone();
        modified[0].1 = modified[0].1.replace(before, after);
        let error = PreparedLightingEnv::prepare_wave2(
            &modified,
            "main",
            project.clone(),
            PIXELS,
            EYE,
            view_projection(),
        )
        .err()
        .expect("unsupported deform binding was accepted");
        assert!(error.contains(diagnostic), "{error}");
    }
    let effects_only = vec![(
        "main".into(),
        r#"
node FxOnly {
    view-3d {
        particleEmitter3d sparks { max_particles: 8 }
    }
}
"#
        .into(),
    )];
    let prepared = PreparedLightingEnv::prepare_wave2(
        &effects_only,
        "main",
        project,
        PIXELS,
        EYE,
        view_projection(),
    )
    .unwrap();
    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut scene = prepared
        .mount(&mut runtime, PIXELS, EYE, view_projection())
        .unwrap();
    let generation = scene.generation();
    let error = scene
        .physics_command(
            &mut runtime,
            PhysicsCommand::CharacterMove {
                id: "missing".into(),
                velocity: [0.0; 3],
                jump: false,
            },
        )
        .unwrap_err();
    assert_eq!(error, "physics.world: no active physics");
    assert_eq!(scene.generation(), generation);
    scene.close(&mut runtime).unwrap();
    println!(
        "unsupported Wave 2 combinations {:.6}s",
        start.elapsed().as_secs_f64()
    );
}

#[test]
fn plan178_prebuilt_bad_version_and_absent_directory_are_rejected() {
    let start = Instant::now();
    let (root, sources) = fixture();
    let project = project_root(&root);
    for (backend, prefix, extension) in [("ac", "acmod", "acmod"), ("a2r", "a2r", "a2rmod")] {
        let artifact = root.join(format!("tamper-{backend}-{}", std::process::id()));
        fs::create_dir_all(&artifact).unwrap();
        for entry in fs::read_dir(root.join(backend)).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_file() {
                fs::copy(path, artifact.join(entry.file_name())).unwrap();
            }
        }
        let receipt = artifact.join(format!("main.{extension}.json"));
        let source = fs::read_to_string(&receipt).unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&source).unwrap();
        let mut changed = false;
        for entry in value["entries"].as_array_mut().unwrap() {
            let Some(symbol) = entry["symbol"].as_str() else {
                continue;
            };
            if symbol.starts_with(&format!("{prefix}.w2.")) {
                entry["symbol"] = format!("{}.v99", symbol.strip_suffix(".v1").unwrap()).into();
                changed = true;
                break;
            }
        }
        assert!(changed);
        fs::write(receipt, serde_json::to_vec(&value).unwrap()).unwrap();
        let rejected = PreparedLightingEnv::prepare_wave2_module(
            &sources,
            "main",
            project.clone(),
            prebuilt(backend, &artifact),
            PIXELS,
            EYE,
            view_projection(),
        );
        let error = rejected.err().expect("tampered Wave 2 receipt accepted");
        assert!(error.contains("Wave 2 frame"), "{error}");
        let missing = artifact.join("not-prepared");
        let err = PreparedLightingEnv::prepare_wave2_module(
            &sources,
            "main",
            project.clone(),
            prebuilt(backend, &missing),
            PIXELS,
            EYE,
            view_projection(),
        )
        .err()
        .expect("missing fixture accepted");
        assert!(
            err.starts_with("wave2.prebuilt: missing module directory"),
            "{err}"
        );
        fs::remove_dir_all(artifact).unwrap();
    }
    println!(
        "prebuilt negative controls {:.6}s",
        start.elapsed().as_secs_f64()
    );
}
