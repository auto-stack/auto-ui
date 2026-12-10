#![cfg(windows)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::device::GpuDevice;
use autographics_auto_driver::lighting_env_scene::LightingEnvSession;
use glam::{Mat4, Vec3};

const EYE: Vec3 = Vec3::new(0.0, 4.0, 10.0);

fn default_vp(aspect: f32) -> Mat4 {
    Camera3d {
        eye: EYE,
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect,
            near: 0.1,
            far: 200.0,
        },
    }
    .view_proj()
}

fn temp_file(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("plan171_{}_{}_{}", std::process::id(), nanos, name))
}

#[test]
fn lighting_env_resize_and_reset_elapsed() {
    let src = r#"
use std.age_math3d.Mat4
use std.age_math3d.Vec3

pub fn ring_xform(i int, t float) Mat4 {
    let fi = i as float
    let pos = math3d.vec3(fi * 1.4 - 1.4, math3d.sin(t * 2.0 + fi) * 0.5, 0.0)
    return math3d.mat4_from_translation(pos)
}

node ResizeSmoke {
    view-3d {
        camera3d cam {
            eye: (0.0, 1.5, 7.0)
            target: (0.0, 0.0, 0.0)
            fov: 50.0
        }
        pointLight key {
            position: (2.0, 3.0, 4.0)
            color: (0.3, 0.9, 1.0)
            energy: 14.0
            distance: 20.0
            decay: 2.0
        }
        postfx3d post {
            tonemapping: "aces"
            exposure: 1.1
            bloom_enabled: true
            bloom_threshold: 0.7
            bloom_strength: 1.1
            bloom_radius: 0.6
        }
        instancedMesh cubes {
            kind: "box"
            width: 0.8
            height: 0.8
            depth: 0.8
            count: 3
            time: 0.0
            transform: ring_xform
            color: (0.2, 0.9, 1.0)
            metallic: 0.6
            roughness: 0.3
            emissive: (0.1, 0.6, 0.9)
        }
    }
}
"#;
    let modules = vec![("main".to_owned(), src.to_owned())];
    let gpu = GpuDevice::new().expect("gpu device");
    let mut runtime = SurfaceRuntime::new(gpu).expect("surface runtime");
    let mut session = LightingEnvSession::mount_materials_postfx(
        &mut runtime,
        &modules,
        "main",
        None,
        [480.0, 320.0],
        EYE,
        default_vp(480.0 / 320.0),
    )
    .expect("mount lighting-env session");

    runtime.frame(None, &Default::default()).expect("frame 480x320");
    let (_, _, w0, h0) = runtime
        .capture(session.surface(), "p171-480")
        .expect("capture 480x320");
    assert_eq!((w0, h0), (480, 320));

    session
        .resize(&mut runtime, [960.0, 540.0])
        .expect("resize session to 960x540");
    assert_eq!(session.pixels(), [960.0, 540.0]);
    runtime.frame(None, &Default::default()).expect("frame 960x540 t=0");
    let (digest_t0, _, w1, h1) = runtime
        .capture(session.surface(), "p171-960-t0")
        .expect("capture 960x540 t=0");
    assert_eq!((w1, h1), (960, 540));

    session.step(&mut runtime, 0.45).expect("step 0.45s");
    assert!((session.elapsed() - 0.45).abs() < 1e-5);
    runtime.frame(None, &Default::default()).expect("frame 960x540 t=0.45");
    let (digest_t1, _, _, _) = runtime
        .capture(session.surface(), "p171-960-t1")
        .expect("capture 960x540 t=0.45");
    assert_ne!(digest_t0, digest_t1, "simulation time step must update frame");

    session
        .reset_elapsed(&mut runtime)
        .expect("reset_elapsed restores t=0");
    assert_eq!(session.elapsed(), 0.0);
    runtime.frame(None, &Default::default()).expect("frame 960x540 reset");
    let (digest_reset, _, _, _) = runtime
        .capture(session.surface(), "p171-960-reset")
        .expect("capture 960x540 reset");
    assert_eq!(digest_t0, digest_reset, "reset_elapsed must restore t=0 frame");

    session.close(&mut runtime).expect("close session");
}

#[test]
fn age_3d_window_smoke_renders_composited_3d_and_hud() {
    let exe = env!("CARGO_BIN_EXE_age-3d-window");
    let neon_src = PathBuf::from(r"D:\autostack\age-examples\showcases\ai-3d-games\neon_tunnel_runner\src");
    assert!(
        neon_src.is_dir(),
        "expected flagship showcase at {}",
        neon_src.display()
    );
    let out_png = temp_file("smoke_1280x720.png");

    let output = Command::new(exe)
        .arg(&neon_src)
        .args(["--postfx", "--size", "1280x720", "--smoke-frames", "12", "--smoke-out"])
        .arg(&out_png)
        .output()
        .expect("run age-3d-window smoke");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "age-3d-window failed: status={:?}\nstdout={stdout}\nstderr={stderr}",
        output.status
    );

    let report: serde_json::Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("invalid JSON stdout `{stdout}`: {e}"));
    assert_eq!(report["width"], 1280);
    assert_eq!(report["height"], 720);
    assert!(
        report["draw_calls"].as_u64().unwrap_or(0) >= 6,
        "expected >= 6 draw_calls, got {}",
        report["draw_calls"]
    );
    assert!(
        report["instances"].as_u64().unwrap_or(0) >= 50,
        "expected >= 50 instances, got {}",
        report["instances"]
    );
    assert_eq!(report["hud_active"], true);

    let bytes = fs::read(&out_png).expect("read smoke PNG");
    let _ = fs::remove_file(&out_png);

    let decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
    let mut reader = decoder.read_info().expect("decode PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("png buf size")];
    let info = reader.next_frame(&mut buf).expect("decode PNG frame");
    assert_eq!((info.width, info.height), (1280, 720));
    let rgba = &buf[..info.buffer_size()];

    // Check top HUD bar area (y in 18..48) has composited HUD pixels (distinct from plain sky).
    let mut hud_bright = 0usize;
    for y in 18..48 {
        for x in 30..240 {
            let idx = (y * 1280 + x) * 4;
            if rgba[idx + 2] > 160 && rgba[idx + 1] > 140 {
                hud_bright += 1;
            }
        }
    }
    assert!(hud_bright > 15, "expected HUD text/border pixels in top bar, found {hud_bright}");

    // Check 3D scene center band (y in 200..560) has rendered neon tunnel/craft pixels.
    let mut scene_neon = 0usize;
    for y in 200..560 {
        for x in 300..980 {
            let idx = (y * 1280 + x) * 4;
            if rgba[idx] > 140 || rgba[idx + 1] > 140 || rgba[idx + 2] > 160 {
                scene_neon += 1;
            }
        }
    }
    assert!(scene_neon > 5000, "expected bright 3D tunnel pixels in center viewport, found {scene_neon}");
}
