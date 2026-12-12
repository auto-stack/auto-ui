use std::path::PathBuf;
use std::process::Command;

use ace_av::age_package::LargeSceneCommand;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::GpuDevice;
use autographics_auto_driver::lighting_env_scene::{LightingEnvSession, PointerPhase3d};
use glam::{Vec2, Vec3};

const MAIN: &str = r#"
use std.age_math3d.Vec3

node LargeStage {
    msg { RaycastDown(bool, str, int, Vec3, Vec3, float) }
    model {
        var hit_x float = 0.0
        var hit_y float = 0.0
        var hit_z float = 0.0
    }
    on {
        .RaycastDown(hit bool, node_id str, inst int, pt Vec3, nrm Vec3, dist float) -> {
            if hit {
                .hit_x = pt.x
                .hit_y = pt.y
                .hit_z = pt.z
            }
        }
    }
    view-3d {
        cameraController3d cam {
            mode: "orbit"
            distance: 32.0
            yaw: 0.35
            pitch: 0.42
        }
        hemisphereLight ambient {
            sky_color: (0.7, 0.85, 1.0)
            ground_color: (0.2, 0.18, 0.14)
            energy: 0.8
        }
        primitive3d marker {
            kind: "cone"
            radius: 0.45
            height: 1.4
            position: (.hit_x, .hit_y + 0.7, .hit_z)
            color: (1.0, 0.3, 0.2)
        }
        batchedMesh3d knots {
            kind: "torus"
            count: 512
            spread: 48.0
            scale: 0.65
            lod_distances: [14.0, 32.0]
            frustum_culling: true
            use_lod: true
            use_bvh: true
            pickable: true
            seed: 187
        }
        terrain3d hills {
            width: 64.0
            depth: 64.0
            segments_x: 32
            segments_z: 32
            height_scale: 6.0
            noise_freq: 0.06
            octaves: 4
            seed: 42
            pickable: true
        }
        voxelChunk3d quarry {
            dim_x: 10
            dim_y: 8
            dim_z: 10
            voxel_size: 0.75
            position: (-4.0, 1.0, -4.0)
            preset: "flat"
            greedy: true
            ao_strength: 0.4
            pickable: true
        }
        clusteredLights3d city_lights {
            count: 96
            radius: 8.0
            energy: 5.5
            decay: 2.0
            spread_x: 36.0
            spread_z: 36.0
            height_min: 1.5
            height_max: 6.0
            orbit_speed: 0.6
            seed: 99
        }
    }
}
"#;

struct TempProject {
    root: PathBuf,
}

impl TempProject {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "age-plan186-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/main.at"), MAIN).unwrap();
        Self { root }
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn default_vp() -> glam::Mat4 {
    Camera3d {
        eye: Vec3::new(0.0, 8.0, 24.0),
        target: Vec3::ZERO,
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

#[test]
fn plan186_resident_large_scene_picking_mutations_and_rollback() {
    let project = TempProject::new("resident");
    let gpu = GpuDevice::new().expect("gpu device");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let modules = vec![("main".to_owned(), MAIN.to_owned())];

    let mut session = LightingEnvSession::mount_large_scene(
        &mut runtime,
        &modules,
        "main",
        project.root.clone(),
        [480.0, 320.0],
        Vec3::new(0.0, 8.0, 24.0),
        default_vp(),
    )
    .unwrap();
    assert!(session.has_large_scene());
    runtime.frame(None, &Default::default()).unwrap();
    let initial_png = runtime.capture(session.surface(), "init").unwrap().1;

    let initial = session.large_scene_witness().unwrap();
    assert_eq!(initial.profile, "age3d.large-scene-perf.v1");
    assert_eq!(initial.batched_meshes["knots"].total_instances, 512);
    assert!(
        initial.batched_meshes["knots"].visible_instances < 512,
        "culling should exclude out-of-frustum instances: {:?}",
        initial.batched_meshes["knots"]
    );
    assert_eq!(initial.clustered_lights["city_lights"].total_lights, 96);
    let before_voxels = initial.voxel_chunks["quarry"].solid_voxels;

    // Click center -> hits terrain, voxel, or batched mesh and updates witness
    let hit = session
        .pointer_event(&mut runtime, PointerPhase3d::Down, Vec2::new(240.0, 175.0), 1.0)
        .unwrap();
    assert!(hit.hit, "center click should hit large-scene geometry");
    let after_pick = session.large_scene_witness().unwrap();
    assert!(after_pick.last_pick.as_ref().is_some_and(|p| p.hit));

    // Valid voxel mutation
    session
        .large_scene_command(
            &mut runtime,
            &LargeSceneCommand::SetVoxel {
                id: "quarry".into(),
                x: 5,
                y: 6,
                z: 5,
                block: 3,
            },
        )
        .unwrap();
    let after_voxel = session.large_scene_witness().unwrap();
    assert_eq!(after_voxel.voxel_chunks["quarry"].solid_voxels, before_voxels + 1);

    // Toggle culling off -> visible == total
    session
        .large_scene_command(
            &mut runtime,
            &LargeSceneCommand::ToggleCulling {
                id: "knots".into(),
                enabled: false,
            },
        )
        .unwrap();
    assert_eq!(
        session.large_scene_witness().unwrap().batched_meshes["knots"].visible_instances,
        512
    );

    // Invalid voxel coordinates + out-of-range light count must fail cleanly and preserve state
    let before_err = session.large_scene_witness().unwrap();
    let bad_voxel = session.large_scene_command(
        &mut runtime,
        &LargeSceneCommand::SetVoxel {
            id: "quarry".into(),
            x: 99,
            y: 0,
            z: 0,
            block: 1,
        },
    );
    assert!(bad_voxel.is_err());
    let bad_lights = session.large_scene_command(
        &mut runtime,
        &LargeSceneCommand::SetLightCount {
            id: "city_lights".into(),
            count: 257,
        },
    );
    assert!(bad_lights.is_err());
    assert_eq!(session.large_scene_witness().unwrap(), before_err);

    // Restart restores initial state and renders identical PNG
    session.send(&mut runtime, "Restart").unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let reset_png = runtime.capture(session.surface(), "reset").unwrap().1;
    assert_eq!(initial_png, reset_png);
    session.close(&mut runtime).unwrap();
}

#[test]
fn plan186_age_scene_player_large_scene_cli() {
    let project = TempProject::new("cli");
    let png = project.root.join("out.png");
    let witness = project.root.join("large-scene.json");
    let stats = project.root.join("stats.json");

    let exe = env!("CARGO_BIN_EXE_age-scene-player");
    let out = Command::new(exe)
        .arg(project.root.join("src"))
        .arg(&png)
        .arg("--large-scene")
        .arg("--pointer-down")
        .arg("240,175")
        .arg("--step")
        .arg("0.25")
        .arg("--large-scene-command")
        .arg(r#"{"command":"SetLightCount","id":"city_lights","count":160}"#)
        .arg("--large-scene-json")
        .arg(&witness)
        .arg("--stats-json")
        .arg(&stats)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("profile=age3d.large-scene-perf.v1"), "{stdout}");
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&witness).unwrap()).unwrap();
    assert_eq!(json["profile"], "age3d.large-scene-perf.v1");
    assert_eq!(json["clustered_lights"]["city_lights"]["total_lights"], 160);
    assert_eq!(json["last_pick"]["hit"], true);
    assert!(png.exists());
}
