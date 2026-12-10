use std::fs;
use std::process::Command;

use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::device::GpuDevice;
use autographics_auto_driver::procedural_scene::ProceduralSceneSession;
use glam::Vec3;

const HELPERS_AT: &str = r#"use std.age_math3d.Mat4

pub fn orbit_box(i int, t float) Mat4 {
    let fi = i as float
    let angle = fi * 0.05 + t * 2.0
    let x = ((i % 32) as float - 15.5) * 0.45
    let z = ((i / 32) as float - 15.5) * 0.45
    let y = math3d.sin(angle) * 0.6
    let q = math3d.quat_from_axis_angle(math3d.vec3(0.0, 1.0, 0.0), angle)
    return math3d.mat4_from_trs(math3d.vec3(x, y, z), q, math3d.vec3(0.28, 0.28, 0.28))
}
"#;

const MAIN_AT: &str = r#"use helpers: orbit_box
use std.age_math3d.Vec3

fn box_color(i int, t float) Vec3 {
    let fi = (i % 32) as float
    return math3d.vec3(0.2 + fi / 40.0, 0.55 + 0.3 * math3d.sin(t * 2.0), 0.9)
}

node InstancingDemo {
    view-3d {
        primitive3d floor {
            kind: "plane"
            width: 18.0
            depth: 18.0
            double_sided: true
            position: (0.0, -1.2, 0.0)
            color: (0.25, 0.28, 0.34)
        }
        instancedMesh swarm {
            kind: "box"
            width: 1.0
            height: 1.0
            depth: 1.0
            count: 1024
            time: 0.0
            transform: orbit_box
            color: box_color
        }
    }
}
"#;

fn camera_vp() -> glam::Mat4 {
    Camera3d {
        eye: Vec3::new(0.0, 9.0, 16.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect: 320.0 / 240.0,
            near: 0.1,
            far: 200.0,
        },
    }
    .view_proj()
}

#[test]
fn plan163_auto_primitives_and_instancing_e2e() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let modules = vec![
        ("helpers".into(), HELPERS_AT.into()),
        ("main".into(), MAIN_AT.into()),
    ];
    let mut scene =
        ProceduralSceneSession::mount(&mut runtime, &modules, "main", [320.0, 240.0], camera_vp())
            .expect("Auto procedural/instancing scene mounts cleanly");

    let initial_uploads = scene.mesh_uploads();
    assert_eq!(initial_uploads, 2, "plane + box uploaded once each");

    runtime.frame(None, &Default::default()).unwrap();
    let stats0 = scene.stats(&runtime).unwrap();
    assert_eq!(stats0.draw_calls, 2);
    assert_eq!(stats0.instances, 1025);
    let (digest0, png0, w, h) = runtime.capture(scene.surface(), "e2e_t0").unwrap();
    assert_eq!((w, h), (320, 240));
    assert!(!png0.is_empty());

    // Advance clock: must update transforms/colors without uploading new meshes
    scene.advance(&mut runtime, 0.75).unwrap();
    assert_eq!(
        scene.mesh_uploads(),
        initial_uploads,
        "tick must reuse uploaded meshes"
    );
    runtime.frame(None, &Default::default()).unwrap();
    let stats1 = scene.stats(&runtime).unwrap();
    assert_eq!(stats1.draw_calls, 2);
    assert_eq!(stats1.instances, 1025);
    let (digest1, _, _, _) = runtime.capture(scene.surface(), "e2e_t1").unwrap();
    assert_ne!(digest0, digest1, "tick must visibly animate instances");

    scene.close(&mut runtime).unwrap();
}

#[test]
fn plan163_auto_negative_controls_keep_last_good() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let good = vec![
        ("helpers".into(), HELPERS_AT.into()),
        ("main".into(), MAIN_AT.into()),
    ];
    let mut scene =
        ProceduralSceneSession::mount(&mut runtime, &good, "main", [160.0, 120.0], camera_vp())
            .unwrap();
    let gen0 = scene.generation();
    runtime.frame(None, &Default::default()).unwrap();
    let (baseline_digest, _, _, _) = runtime.capture(scene.surface(), "baseline").unwrap();

    // 1. Unknown primitive kind
    let bad_kind = MAIN_AT.replace("kind: \"plane\"", "kind: \"pyramid\"");
    let err_kind = scene
        .stage_update(
            &[("helpers".into(), HELPERS_AT.into()), ("main".into(), bad_kind)],
            "main",
        )
        .err()
        .expect("unknown kind rejected");
    assert!(err_kind.contains("procedural-kind"));

    // 2. Count budget overflow
    let bad_count = MAIN_AT.replace("count: 1024", "count: 16385");
    let err_count = scene
        .stage_update(
            &[("helpers".into(), HELPERS_AT.into()), ("main".into(), bad_count)],
            "main",
        )
        .err()
        .expect("count overflow rejected");
    assert!(err_count.contains("procedural-budget"));

    // 3. NaN transform
    let bad_nan = HELPERS_AT.replace("let y = math3d.sin(angle) * 0.6", "let y = 0.0 / 0.0");
    let err_nan = scene
        .stage_update(
            &[("helpers".into(), bad_nan), ("main".into(), MAIN_AT.into())],
            "main",
        )
        .err()
        .expect("NaN transform rejected");
    assert!(err_nan.contains("procedural-nonfinite") || err_nan.contains("did not succeed"));

    // Verify running scene generation and pixels stayed 100% intact
    assert_eq!(scene.generation(), gen0);
    runtime.frame(None, &Default::default()).unwrap();
    let (after_digest, _, _, _) = runtime.capture(scene.surface(), "after_bad").unwrap();
    assert_eq!(baseline_digest, after_digest);

    // 4. Stale candidate after valid update rejected
    let cand_v1 = scene.stage_update(&good, "main").unwrap();
    let cand_v2 = scene.stage_update(&good, "main").unwrap();
    scene.publish_update(&mut runtime, cand_v1).unwrap();
    assert_eq!(scene.generation(), gen0 + 1);
    let err_stale = scene.publish_update(&mut runtime, cand_v2).unwrap_err();
    assert!(err_stale.contains("stale-candidate"));

    scene.close(&mut runtime).unwrap();
}

#[test]
fn plan163_age_scene_player_cli_instancing_stats_json() {
    let dir = std::env::temp_dir().join(format!("plan163_cli_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let src = r#"use std.age_math3d.Mat4

fn place(i int, t float) Mat4 {
    let x = ((i % 16) as float - 7.5) * 0.6
    let z = ((i / 16) as float - 7.5) * 0.6
    let y = math3d.sin((i as float) * 0.2 + t) * 0.5
    return math3d.mat4_from_trs(
        math3d.vec3(x, y, z),
        math3d.quat_identity(),
        math3d.vec3(0.4, 0.4, 0.4)
    )
}

node CliDemo {
    view-3d {
        instancedMesh grid {
            kind: "box"
            count: 256
            transform: place
            color: (0.2, 0.7, 0.9)
        }
    }
}
"#;
    fs::write(dir.join("main.at"), src).unwrap();
    let out_png = dir.join("out.png");
    let stats_json = dir.join("stats.json");

    let exe = env!("CARGO_BIN_EXE_age-scene-player");
    let output = Command::new(exe)
        .arg(&dir)
        .arg(&out_png)
        .arg("--instancing")
        .arg("--tick")
        .arg("0.25")
        .arg("--stats-json")
        .arg(&stats_json)
        .output()
        .expect("run age-scene-player");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "age-scene-player failed:\nstdout: {stdout}\nstderr: {stderr}"
    );
    let png_bytes = fs::read(&out_png).unwrap();
    assert!(!png_bytes.is_empty());
    let stats_text = fs::read_to_string(&stats_json).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&stats_text).unwrap();
    assert_eq!(parsed["draw_calls"], 1);
    assert_eq!(parsed["instances"], 256);
    assert_eq!(parsed["mesh_uploads"], 1);

    // PLAN-170: --instancing with --ac-modules and --a2r-modules match AV identically
    for (flag, tag) in [("--ac-modules", "ac"), ("--a2r-modules", "a2r")] {
        let out_b_png = dir.join(format!("out_{tag}.png"));
        let mod_dir = dir.join(format!("mod_{tag}"));
        let run_b = Command::new(exe)
            .arg(&dir)
            .arg(&out_b_png)
            .arg("--instancing")
            .arg(flag)
            .arg(&mod_dir)
            .arg("--tick")
            .arg("0.25")
            .output()
            .expect("run age-scene-player instancing backend parity");
        let b_stdout = String::from_utf8_lossy(&run_b.stdout);
        let b_stderr = String::from_utf8_lossy(&run_b.stderr);
        assert!(
            run_b.status.success(),
            "age-scene-player --instancing {flag} failed:\nstdout: {b_stdout}\nstderr: {b_stderr}"
        );
        assert_eq!(
            fs::read(&out_b_png).unwrap(),
            png_bytes,
            "instancing {tag} output must match AV"
        );
    }

    // Negative control: --instancing --ac-load on missing directory fails closed
    let missing_ac = Command::new(exe)
        .arg(&dir)
        .arg(dir.join("missing.png"))
        .arg("--instancing")
        .arg("--ac-load")
        .arg(dir.join("nonexistent-ac"))
        .output()
        .expect("run age-scene-player negative ac-load check");
    assert!(!missing_ac.status.success());

    let _ = fs::remove_dir_all(&dir);
}
