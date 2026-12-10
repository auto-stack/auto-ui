use std::fs;
use std::process::Command;

use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::device::GpuDevice;
use autographics_auto_driver::lighting_env_scene::LightingEnvSession;
use glam::{Mat4, Vec3};

const MAIN_AT: &str = r#"use std.age_math3d.Mat4
use std.age_math3d.Vec3

fn ring_xform(i int, t float) Mat4 {
    let fi = i as float
    let angle = fi * 0.392699 + t * 1.5
    let x = math3d.cos(angle) * 3.5
    let z = math3d.sin(angle) * 3.5
    let q = math3d.quat_from_axis_angle(math3d.vec3(0.0, 1.0, 0.0), angle)
    return math3d.mat4_from_trs(math3d.vec3(x, 0.0, z), q, math3d.vec3(0.45, 0.45, 0.45))
}

fn ring_color(i int, t float) Vec3 {
    let fi = (i % 8) as float
    return math3d.vec3(0.25 + fi * 0.08, 0.7 - fi * 0.04, 0.9)
}

node LitEnvShowcase {
    msg {
        Sunset
        HeavyFog
    }
    model {
        var sun_y float = 0.7
        var fog_density float = 0.02
        var cam_z float = 11.0
        var hero_metal float = 0.9
    }
    on {
        .Sunset -> {
            .sun_y = 0.04
            .cam_z = 8.5
            .hero_metal = 0.15
        }
        .HeavyFog -> {
            .fog_density = 0.25
        }
    }
    view-3d {
        camera3d cam {
            eye: (0.0, 2.5, .cam_z)
            target: (0.0, 0.0, 0.0)
            fov: 48.0
        }
        hemisphereLight hemi {
            sky_color: (0.5, 0.7, 1.0)
            ground_color: (0.18, 0.14, 0.1)
            energy: 0.75
        }
        directionalLight sun {
            direction: (0.4, .sun_y, 0.6)
            color: (1.0, 0.92, 0.8)
            energy: 1.6
        }
        pointLight orb {
            position: (-2.5, 2.0, 2.0)
            color: (1.0, 0.35, 0.15)
            energy: 5.0
            distance: 12.0
            decay: 2.0
        }
        spotLight beam {
            position: (2.5, 4.5, 2.5)
            target: (0.0, 0.0, 0.0)
            color: (0.2, 0.85, 1.0)
            energy: 6.0
            distance: 14.0
            decay: 1.5
            angle: 0.5
            penumbra: 0.3
        }
        sky3d sky {
            sun_direction: (0.2, .sun_y, -0.85)
            turbidity: 5.0
            rayleigh: 2.0
            mie_coefficient: 0.005
            mie_directional_g: 0.8
            exposure: 0.6
        }
        envLight ibl {
            kind: "studio"
            intensity: 1.15
        }
        fog3d fog {
            mode: "height"
            color: (0.45, 0.6, 0.85)
            density: .fog_density
            height_min: -2.0
            height_max: 2.0
        }
        primitive3d hero {
            kind: "sphere"
            radius: 1.1
            position: (0.0, 0.0, 0.0)
            color: (0.92, 0.84, 0.76)
            metallic: .hero_metal
            roughness: 0.18
            emissive: (0.03, 0.01, 0.0)
        }
        instancedMesh orbiters {
            kind: "box"
            count: 16
            time: 0.0
            transform: ring_xform
            color: ring_color
            metallic: 0.3
            roughness: 0.45
        }
    }
}
"#;

fn default_eye() -> Vec3 {
    Vec3::new(0.0, 2.5, 11.0)
}

fn default_vp() -> Mat4 {
    Camera3d {
        eye: default_eye(),
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 48.0,
            aspect: 320.0 / 240.0,
            near: 0.1,
            far: 200.0,
        },
    }
    .view_proj()
}

#[test]
fn plan164_auto_lighting_sky_ibl_fog_and_reactive_events_e2e() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let modules = vec![("main".into(), MAIN_AT.into())];
    let mut scene = LightingEnvSession::mount(
        &mut runtime,
        &modules,
        "main",
        [320.0, 240.0],
        default_eye(),
        default_vp(),
    )
    .expect("Auto lighting-env scene mounts cleanly");

    let initial_uploads = scene.mesh_uploads();
    assert_eq!(initial_uploads, 2, "sphere + box uploaded once each");

    runtime.frame(None, &Default::default()).unwrap();
    let stats0 = scene.stats(&runtime).unwrap();
    assert_eq!(stats0.draw_calls, 3, "2 batches + 1 Preetham sky pass");
    assert_eq!(stats0.instances, 17);
    let (digest0, png0, w, h) = runtime.capture(scene.surface(), "w12_e2e_0").unwrap();
    assert_eq!((w, h), (320, 240));
    assert!(!png0.is_empty());

    // 1. Send Sunset event: mutates sun elevation, camera eye.z, hero metallic
    scene.send(&mut runtime, "Sunset").unwrap();
    assert_eq!(scene.mesh_uploads(), initial_uploads);
    runtime.frame(None, &Default::default()).unwrap();
    let (digest1, _, _, _) = runtime.capture(scene.surface(), "w12_e2e_sunset").unwrap();
    assert_ne!(digest1, digest0, "Sunset message must visually change frame");

    // 2. Send HeavyFog event: mutates height fog density
    scene.send(&mut runtime, "HeavyFog").unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let (digest2, _, _, _) = runtime.capture(scene.surface(), "w12_e2e_fog").unwrap();
    assert_ne!(digest2, digest1, "HeavyFog message must visually change frame");

    // 3. Advance clock: animates instanced orbiter transforms without extra mesh uploads
    scene.advance(&mut runtime, 0.5).unwrap();
    assert_eq!(scene.mesh_uploads(), initial_uploads);
    runtime.frame(None, &Default::default()).unwrap();
    let (digest3, _, _, _) = runtime.capture(scene.surface(), "w12_e2e_tick").unwrap();
    assert_ne!(digest3, digest2, "advance(0.5) must move instanced ring");

    // 4. Live stage_update + publish_update swaps envLight kind to "room"
    let updated_src = MAIN_AT.replace("kind: \"studio\"", "kind: \"room\"");
    let candidate = scene
        .stage_update(&[("main".into(), updated_src)], "main")
        .expect("stage_update validates");
    scene.publish_update(&mut runtime, candidate).unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let (digest4, _, _, _) = runtime.capture(scene.surface(), "w12_e2e_room").unwrap();
    assert_ne!(digest4, digest3, "envLight room update must change frame");

    scene.close(&mut runtime).unwrap();
}

#[test]
fn plan164_age_scene_player_cli_lighting_env_and_negative_controls() {
    let dir = std::env::temp_dir().join(format!("plan164_cli_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.at"), MAIN_AT).unwrap();

    let out_png = dir.join("out.png");
    let stats_json = dir.join("stats.json");
    let exe = env!("CARGO_BIN_EXE_age-scene-player");

    let output = Command::new(exe)
        .arg(&dir)
        .arg(&out_png)
        .arg("--lighting-env")
        .arg("--send")
        .arg("Sunset")
        .arg("--tick")
        .arg("0.25")
        .arg("--stats-json")
        .arg(&stats_json)
        .output()
        .expect("run age-scene-player --lighting-env");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "age-scene-player --lighting-env failed:\nstdout: {stdout}\nstderr: {stderr}"
    );
    let av_png = fs::read(&out_png).unwrap();
    assert!(!av_png.is_empty());
    let stats_text = fs::read_to_string(&stats_json).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&stats_text).unwrap();
    assert_eq!(parsed["draw_calls"], 3);
    assert_eq!(parsed["instances"], 17);
    assert_eq!(parsed["mesh_uploads"], 2);

    // PLAN-170: --lighting-env with --ac-modules and --a2r-modules match AV identically
    for (flag, tag) in [("--ac-modules", "ac"), ("--a2r-modules", "a2r")] {
        let out_b_png = dir.join(format!("out_{tag}.png"));
        let mod_dir = dir.join(format!("mod_{tag}"));
        let run_b = Command::new(exe)
            .arg(&dir)
            .arg(&out_b_png)
            .arg("--lighting-env")
            .arg(flag)
            .arg(&mod_dir)
            .arg("--send")
            .arg("Sunset")
            .arg("--tick")
            .arg("0.25")
            .output()
            .expect("run lighting-env backend parity");
        let b_stdout = String::from_utf8_lossy(&run_b.stdout);
        let b_stderr = String::from_utf8_lossy(&run_b.stderr);
        assert!(
            run_b.status.success(),
            "age-scene-player --lighting-env {flag} failed:\nstdout: {b_stdout}\nstderr: {b_stderr}"
        );
        assert_eq!(
            fs::read(&out_b_png).unwrap(),
            av_png,
            "lighting-env {tag} output must match AV"
        );
    }

    // Negative control: --lighting-env --a2r-load on missing directory fails closed
    let missing_a2r = Command::new(exe)
        .arg(&dir)
        .arg(dir.join("missing.png"))
        .arg("--lighting-env")
        .arg("--a2r-load")
        .arg(dir.join("nonexistent-a2r"))
        .output()
        .expect("run negative backend check");
    assert!(!missing_a2r.status.success());

    let _ = fs::remove_dir_all(&dir);
}
