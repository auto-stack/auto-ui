use std::fs;
use std::path::Path;
use std::process::Command;

use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::device::GpuDevice;
use autographics_auto_driver::lighting_env_scene::LightingEnvSession;
use glam::{Mat4, Vec3};

fn write_solid_png(path: &Path, width: u32, height: u32, rgba: [u8; 4]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let file = fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    let pixels = rgba.repeat((width * height) as usize);
    writer.write_image_data(&pixels).unwrap();
}

const POSTFX_SCENE_AT: &str = r#"node PostFxShowcase {
    msg {
        DisableBloom
    }
    model {
        var exp float = 1.4
        var bloom bool = true
        var fade float = 0.45
    }
    on {
        .DisableBloom -> {
            .exp = 0.65
            .bloom = false
            .fade = 0.2
        }
    }
    view-3d {
        camera3d cam {
            eye: (0.0, 0.0, 4.5)
            target: (0.0, 0.0, 0.0)
            fov: 45.0
        }
        hemisphereLight hemi {
            sky_color: (0.4, 0.6, 0.9)
            ground_color: (0.15, 0.12, 0.1)
            energy: 0.7
        }
        directionalLight sun {
            direction: (0.8, 0.2, 0.5)
            color: (1.0, 0.95, 0.9)
            energy: 1.5
        }
        postfx3d post {
            tonemapping: "aces"
            exposure: .exp
            bloom_enabled: .bloom
            bloom_threshold: 0.7
            bloom_strength: 1.15
            bloom_radius: 0.75
        }
        primitive3d panel {
            kind: "plane"
            width: 1.4
            height: 1.4
            position: (0.0, 0.0, 0.0)
            color: (0.95, 0.85, 0.7)
            metallic: 0.1
            roughness: 0.5
            emissive: (4.5, 1.8, 0.6)
            normal_scale: 1.5
            albedo_map: "textures/albedo.png"
            normal_map: "textures/normal.png"
            emissive_map: "textures/emissive.png"
        }
        primitive3d glass {
            kind: "plane"
            width: 1.6
            height: 1.6
            position: (0.2, 0.0, 0.6)
            color: (0.2, 0.55, 1.0)
            metallic: 0.0
            roughness: 0.25
            opacity: .fade
            transparent: true
            blending: "normal"
        }
    }
}
"#;

fn default_vp() -> Mat4 {
    Camera3d {
        eye: Vec3::new(0.0, 0.0, 4.5),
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
fn plan165_e2e_materials_blending_hdr_bloom_and_events() {
    let dir = std::env::temp_dir().join(format!("plan165_e2e_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    write_solid_png(&dir.join("textures/albedo.png"), 4, 4, [230, 170, 90, 255]);
    write_solid_png(&dir.join("textures/normal.png"), 4, 4, [220, 128, 128, 255]);
    write_solid_png(&dir.join("textures/emissive.png"), 4, 4, [255, 220, 180, 255]);

    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let mut scene = LightingEnvSession::mount_materials_postfx(
        &mut runtime,
        &[("main".into(), POSTFX_SCENE_AT.into())],
        "main",
        Some(dir.clone()),
        [320.0, 240.0],
        Vec3::new(0.0, 0.0, 4.5),
        default_vp(),
    )
    .expect("mount materials-postfx scene");

    runtime.frame(None, &Default::default()).unwrap();
    let (digest0, _, _, _) = runtime.capture(scene.surface(), "w13_e2e_initial").unwrap();
    let stats0 = scene.stats(&runtime).expect("render stats");
    assert!(stats0.draw_calls >= 2);

    scene.send(&mut runtime, "DisableBloom").unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let (digest1, _, _, _) = runtime.capture(scene.surface(), "w13_e2e_after_send").unwrap();
    assert_ne!(digest0, digest1, "DisableBloom + opacity update must change output");

    scene.close(&mut runtime).unwrap();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn plan165_texture_path_escape_rejected() {
    let dir = std::env::temp_dir().join(format!("plan165_escape_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    for bad_path in ["../escape.png", "/abs/path.png"] {
        let bad_src = format!(
            r#"node EscapeTest {{
    view-3d {{
        primitive3d panel {{
            kind: "plane"
            albedo_map: "{bad_path}"
        }}
    }}
}}
"#
        );
        let gpu = GpuDevice::new().expect("headless GPU adapter available");
        let mut runtime = SurfaceRuntime::new(gpu).unwrap();
        let err = LightingEnvSession::mount_materials_postfx(
            &mut runtime,
            &[("main".into(), bad_src)],
            "main",
            Some(dir.clone()),
            [128.0, 128.0],
            Vec3::new(0.0, 0.0, 4.0),
            default_vp(),
        )
        .err()
        .expect("escaping texture path must be rejected");
        assert!(
            err.contains("source.age.postfx-value"),
            "expected source.age.postfx-value for '{bad_path}', got: {err}"
        );
    }

    let valid_map_src = r#"node NoRootTest {
    view-3d {
        primitive3d panel {
            kind: "plane"
            albedo_map: "textures/albedo.png"
        }
    }
}
"#;
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let err = LightingEnvSession::mount_materials_postfx(
        &mut runtime,
        &[("main".into(), valid_map_src.into())],
        "main",
        None,
        [128.0, 128.0],
        Vec3::new(0.0, 0.0, 4.0),
        default_vp(),
    )
    .err()
    .expect("missing project root must be rejected");
    assert!(
        err.contains("materials-postfx.no-root"),
        "expected materials-postfx.no-root, got: {err}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn plan165_age_scene_player_cli_postfx_and_negative_controls() {
    let dir = std::env::temp_dir().join(format!("plan165_cli_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let src_dir = dir.join("src");
    fs::create_dir_all(&src_dir).unwrap();
    fs::write(src_dir.join("main.at"), POSTFX_SCENE_AT).unwrap();
    write_solid_png(&dir.join("textures/albedo.png"), 4, 4, [230, 170, 90, 255]);
    write_solid_png(&dir.join("textures/normal.png"), 4, 4, [220, 128, 128, 255]);
    write_solid_png(&dir.join("textures/emissive.png"), 4, 4, [255, 220, 180, 255]);

    let out_png = dir.join("out.png");
    let stats_json = dir.join("stats.json");
    let exe = env!("CARGO_BIN_EXE_age-scene-player");

    let output = Command::new(exe)
        .arg(&src_dir)
        .arg(&out_png)
        .arg("--postfx")
        .arg("--send")
        .arg("DisableBloom")
        .arg("--stats-json")
        .arg(&stats_json)
        .output()
        .expect("run age-scene-player --postfx");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "age-scene-player --postfx failed:\nstdout: {stdout}\nstderr: {stderr}"
    );
    let av_png = fs::read(&out_png).unwrap();
    assert!(!av_png.is_empty());
    let stats_text = fs::read_to_string(&stats_json).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&stats_text).unwrap();
    assert!(parsed["draw_calls"].as_u64().unwrap_or(0) >= 2);
    assert_eq!(parsed["instances"], 2);

    // PLAN-170: --postfx with --ac-modules and --a2r-modules match AV identically
    for (flag, tag) in [("--ac-modules", "ac"), ("--a2r-modules", "a2r")] {
        let out_b_png = dir.join(format!("out_{tag}.png"));
        let mod_dir = dir.join(format!("mod_{tag}"));
        let run_b = Command::new(exe)
            .arg(&src_dir)
            .arg(&out_b_png)
            .arg("--postfx")
            .arg(flag)
            .arg(&mod_dir)
            .arg("--send")
            .arg("DisableBloom")
            .output()
            .expect("run postfx backend parity");
        let b_stdout = String::from_utf8_lossy(&run_b.stdout);
        let b_stderr = String::from_utf8_lossy(&run_b.stderr);
        assert!(
            run_b.status.success(),
            "age-scene-player --postfx {flag} failed:\nstdout: {b_stdout}\nstderr: {b_stderr}"
        );
        assert_eq!(
            fs::read(&out_b_png).unwrap(),
            av_png,
            "postfx {tag} output must match AV"
        );
    }

    // Negative control: --postfx --ac-load on missing directory fails closed
    let missing_ac = Command::new(exe)
        .arg(&src_dir)
        .arg(dir.join("missing.png"))
        .arg("--postfx")
        .arg("--ac-load")
        .arg(dir.join("nonexistent-ac"))
        .output()
        .expect("run negative backend check");
    assert!(!missing_ac.status.success());

    let _ = fs::remove_dir_all(&dir);
}
