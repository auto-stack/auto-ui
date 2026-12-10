#![cfg(windows)]

use std::fs;
use std::path::Path;

use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::device::GpuDevice;
use autographics_auto_driver::lighting_env_scene::{LightingEnvSession, PreparedLightingEnv};
use autographics_auto_driver::procedural_scene::{PreparedProceduralScene, ProceduralSceneSession};
use glam::{Mat4, Vec3};

const PIXELS: [f32; 2] = [160.0, 120.0];
const EYE: Vec3 = Vec3::new(0.0, 3.2, 8.5);

fn default_vp() -> Mat4 {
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

fn decode_png_rgba(bytes: &[u8]) -> Vec<u8> {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    buf
}

fn assert_png_parity(label: &str, reference: &[u8], candidate: &[u8], max_channel_diff: u8) {
    let a = decode_png_rgba(reference);
    let b = decode_png_rgba(candidate);
    assert_eq!(a.len(), b.len(), "{label}: buffer length mismatch");
    let mut max_diff = 0u8;
    for (ca, cb) in a.iter().zip(b.iter()) {
        max_diff = max_diff.max(ca.abs_diff(*cb));
    }
    assert!(
        max_diff <= max_channel_diff,
        "{label}: max channel diff {max_diff} exceeds tolerance {max_channel_diff}"
    );
}

const W1_1_SRC: &str = r#"use std.age_math3d.Mat4
use std.age_math3d.Vec3

fn ring_xform(i int, t float) Mat4 {
    let fi = i as float
    let a = t * 1.4 + fi * 0.65
    let pos = math3d.vec3(math3d.cos(a) * 1.8, math3d.sin(a) * 0.9, -fi * 0.6)
    let rot = math3d.quat_from_axis_angle(math3d.vec3(0.0, 1.0, 0.0), a)
    return math3d.mat4_from_trs(pos, rot, math3d.vec3_one())
}

fn ring_color(i int, t float) Vec3 {
    let fi = i as float
    let g = 0.35 + 0.35 * math3d.sin(t + fi)
    return math3d.vec3(0.2 + fi * 0.05, g, 0.9)
}

node W11Parity {
    msg { Pulse }
    model {
        var scale_y float = 1.0
    }
    on {
        .Pulse -> { .scale_y = 1.6 }
    }
    view-3d {
        primitive3d base {
            kind: "box"
            width: 1.4
            height: 0.5
            depth: 1.4
            position: (0.0, -1.2, 0.0)
            scale: (1.0, .scale_y, 1.0)
            color: (0.25, 0.75, 0.95)
        }
        instancedMesh cubes {
            kind: "box"
            width: 0.45
            height: 0.45
            depth: 0.45
            count: 6
            time: 0.25
            transform: ring_xform
            color: ring_color
        }
    }
}
"#;

const W1_2_SRC: &str = r#"use std.age_math3d.Mat4
use std.age_math3d.Vec3

fn orb_xform(i int, t float) Mat4 {
    let fi = i as float
    let pos = math3d.vec3((fi - 1.5) * 1.3, 0.35 * math3d.sin(t + fi), 0.0)
    return math3d.mat4_from_trs(pos, math3d.quat_identity(), math3d.vec3_one())
}

node W12Parity {
    msg { Sunset }
    model {
        var sun_y float = 0.8
        var fog_far float = 26.0
        var pt_energy float = 3.5
    }
    on {
        .Sunset -> {
            .sun_y = 0.15
            .fog_far = 14.0
            .pt_energy = 8.0
        }
    }
    view-3d {
        camera3d cam {
            eye: (0.0, 2.8, 7.5)
            target: (0.0, 0.0, 0.0)
            fov: 48.0
        }
        hemisphereLight hemi {
            sky_color: (0.5, 0.75, 1.0)
            ground_color: (0.18, 0.14, 0.12)
            energy: 0.8
        }
        directionalLight sun {
            direction: (0.5, .sun_y, 0.6)
            color: (1.0, 0.95, 0.85)
            energy: 1.6
        }
        pointLight orb {
            position: (-1.5, 2.0, 1.5)
            color: (1.0, 0.35, 0.1)
            energy: .pt_energy
            distance: 12.0
            decay: 2.0
        }
        sky3d sky {
            sun_direction: (0.3, .sun_y, -0.8)
            turbidity: 4.0
            rayleigh: 2.0
            mie_coefficient: 0.005
            mie_directional_g: 0.8
            exposure: 0.55
        }
        fog3d mist {
            mode: "linear"
            color: (0.35, 0.45, 0.6)
            near: 4.0
            far: .fog_far
        }
        instancedMesh pillars {
            kind: "cylinder"
            radius: 0.35
            height: 1.5
            count: 4
            time: 0.0
            transform: orb_xform
            color: (0.85, 0.85, 0.9)
            metallic: 0.5
            roughness: 0.3
        }
    }
}
"#;

const W1_3_SRC: &str = r#"use std.age_math3d.Mat4
use std.age_math3d.Vec3

fn panel_xform(i int, t float) Mat4 {
    let fi = i as float
    let pos = math3d.vec3((fi - 0.5) * 2.2, 0.0, math3d.sin(t + fi) * 0.3)
    return math3d.mat4_from_trs(pos, math3d.quat_identity(), math3d.vec3_one())
}

node W13Parity {
    msg { DisableBloom }
    model {
        var exp float = 1.35
        var bloom bool = true
        var alpha float = 0.55
    }
    on {
        .DisableBloom -> {
            .exp = 0.7
            .bloom = false
            .alpha = 0.25
        }
    }
    view-3d {
        camera3d cam {
            eye: (0.0, 0.5, 5.2)
            target: (0.0, 0.0, 0.0)
            fov: 45.0
        }
        directionalLight sun {
            direction: (0.6, 0.7, 0.5)
            color: (1.0, 0.96, 0.92)
            energy: 1.6
        }
        postfx3d post {
            tonemapping: "aces"
            exposure: .exp
            bloom_enabled: .bloom
            bloom_threshold: 0.7
            bloom_strength: 0.95
            bloom_radius: 0.5
        }
        instancedMesh strips {
            kind: "box"
            width: 1.4
            height: 1.4
            depth: 0.3
            count: 2
            time: 0.2
            transform: panel_xform
            color: (0.95, 0.95, 0.95)
            metallic: 0.3
            roughness: 0.25
            emissive: (1.6, 0.4, 0.9)
            albedo_map: "textures/albedo.png"
            normal_map: "textures/normal.png"
            emissive_map: "textures/emissive.png"
            normal_scale: 1.2
        }
        primitive3d shield {
            kind: "box"
            width: 1.8
            height: 1.8
            depth: 0.1
            position: (0.0, 0.0, 0.7)
            color: (0.2, 0.85, 1.0)
            opacity: .alpha
            transparent: true
            blending: "additive"
        }
    }
}
"#;

fn capture_surface(runtime: &mut SurfaceRuntime, surface: agp::core::composition::SurfaceId) -> Vec<u8> {
    runtime.frame(None, &Default::default()).unwrap();
    let (_digest, png, _w, _h) = runtime.capture(surface, "parity").unwrap();
    png
}

#[test]
fn plan170_w1_1_av_ac_a2r_pixel_and_prebuilt_roundtrip_parity() {
    let dir = std::env::temp_dir().join(format!("plan170-w1-1-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let ac_dir = dir.join("ac");
    let a2r_dir = dir.join("a2r");
    let modules = vec![("main".to_owned(), W1_1_SRC.to_owned())];
    let vp = default_vp();

    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut av = ProceduralSceneSession::mount(&mut runtime, &modules, "main", PIXELS, vp).unwrap();
    assert_eq!(av.backend(), "av");
    let av_0 = capture_surface(&mut runtime, av.surface());
    av.advance(&mut runtime, 0.4).unwrap();
    let av_1 = capture_surface(&mut runtime, av.surface());
    av.send(&mut runtime, "Pulse").unwrap();
    let av_2 = capture_surface(&mut runtime, av.surface());
    av.close(&mut runtime).unwrap();

    // AC prepare -> tick -> send -> close, then load_ac roundtrip
    let mut ac = PreparedProceduralScene::prepare_ac(&modules, "main", &ac_dir)
        .unwrap()
        .mount(&mut runtime, PIXELS, vp)
        .unwrap();
    assert_eq!(ac.backend(), "ac");
    assert!(ac.module_sha256().is_some());
    let ac_0 = capture_surface(&mut runtime, ac.surface());
    ac.advance(&mut runtime, 0.4).unwrap();
    let ac_1 = capture_surface(&mut runtime, ac.surface());
    ac.send(&mut runtime, "Pulse").unwrap();
    let ac_2 = capture_surface(&mut runtime, ac.surface());
    let ac_sha = ac.module_sha256().unwrap().to_owned();
    ac.close(&mut runtime).unwrap();

    assert_png_parity("w1_1 ac initial vs av", &av_0, &ac_0, 1);
    assert_png_parity("w1_1 ac tick vs av", &av_1, &ac_1, 1);
    assert_png_parity("w1_1 ac send vs av", &av_2, &ac_2, 1);

    let mut ac_loaded = PreparedProceduralScene::load_ac(&modules, "main", &ac_dir)
        .unwrap()
        .mount(&mut runtime, PIXELS, vp)
        .unwrap();
    assert_eq!(ac_loaded.module_sha256(), Some(ac_sha.as_str()));
    let ac_loaded_0 = capture_surface(&mut runtime, ac_loaded.surface());
    assert_png_parity("w1_1 ac prebuilt load vs av", &av_0, &ac_loaded_0, 1);
    ac_loaded.close(&mut runtime).unwrap();

    // A2R prepare -> tick -> send -> close, then load_a2r roundtrip
    let mut a2r = PreparedProceduralScene::prepare_a2r(&modules, "main", &a2r_dir)
        .unwrap()
        .mount(&mut runtime, PIXELS, vp)
        .unwrap();
    assert_eq!(a2r.backend(), "a2r");
    assert!(a2r.module_sha256().is_some());
    let a2r_0 = capture_surface(&mut runtime, a2r.surface());
    a2r.advance(&mut runtime, 0.4).unwrap();
    let a2r_1 = capture_surface(&mut runtime, a2r.surface());
    a2r.send(&mut runtime, "Pulse").unwrap();
    let a2r_2 = capture_surface(&mut runtime, a2r.surface());
    let a2r_sha = a2r.module_sha256().unwrap().to_owned();
    a2r.close(&mut runtime).unwrap();

    assert_png_parity("w1_1 a2r initial vs av", &av_0, &a2r_0, 1);
    assert_png_parity("w1_1 a2r tick vs av", &av_1, &a2r_1, 1);
    assert_png_parity("w1_1 a2r send vs av", &av_2, &a2r_2, 1);

    let mut a2r_loaded = PreparedProceduralScene::load_a2r(&modules, "main", &a2r_dir)
        .unwrap()
        .mount(&mut runtime, PIXELS, vp)
        .unwrap();
    assert_eq!(a2r_loaded.module_sha256(), Some(a2r_sha.as_str()));
    let a2r_loaded_0 = capture_surface(&mut runtime, a2r_loaded.surface());
    assert_png_parity("w1_1 a2r prebuilt load vs av", &av_0, &a2r_loaded_0, 1);
    a2r_loaded.close(&mut runtime).unwrap();

    // Negative controls: tamper batch_reads width in AC & A2R receipts -> must fail closed on load
    let ac_receipt = ac_dir.join("main.acmod.json");
    let raw_ac = fs::read_to_string(&ac_receipt).unwrap();
    fs::write(&ac_receipt, raw_ac.replacen("\"width\": 16", "\"width\": 3", 1)).unwrap();
    let ac_tampered = PreparedProceduralScene::load_ac(&modules, "main", &ac_dir);
    assert!(
        ac_tampered.is_err(),
        "tampered AC receipt batch_reads must fail closed on load"
    );

    let a2r_receipt = a2r_dir.join("main.a2rmod.json");
    let raw_a2r = fs::read_to_string(&a2r_receipt).unwrap();
    fs::write(
        &a2r_receipt,
        raw_a2r.replacen("\"symbol\": \"a2r.batch.0.v1\"", "\"symbol\": \"a2r.batch.99.v1\"", 1),
    )
    .unwrap();
    let a2r_tampered = PreparedProceduralScene::load_a2r(&modules, "main", &a2r_dir);
    assert!(
        a2r_tampered.is_err(),
        "tampered A2R receipt batch_reads must fail closed on load"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn plan170_w1_2_lighting_env_av_ac_a2r_parity() {
    let dir = std::env::temp_dir().join(format!("plan170-w1-2-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let ac_dir = dir.join("ac");
    let a2r_dir = dir.join("a2r");
    let modules = vec![("main".to_owned(), W1_2_SRC.to_owned())];
    let vp = default_vp();

    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut av = LightingEnvSession::mount(&mut runtime, &modules, "main", PIXELS, EYE, vp).unwrap();
    let av_0 = capture_surface(&mut runtime, av.surface());
    av.send(&mut runtime, "Sunset").unwrap();
    av.advance(&mut runtime, 0.25).unwrap();
    let av_1 = capture_surface(&mut runtime, av.surface());
    av.close(&mut runtime).unwrap();

    let mut ac = PreparedLightingEnv::prepare_ac(&modules, "main", &ac_dir, PIXELS, EYE, vp)
        .unwrap()
        .mount(&mut runtime, PIXELS, EYE, vp)
        .unwrap();
    assert_eq!(ac.backend(), "ac");
    let ac_0 = capture_surface(&mut runtime, ac.surface());
    ac.send(&mut runtime, "Sunset").unwrap();
    ac.advance(&mut runtime, 0.25).unwrap();
    let ac_1 = capture_surface(&mut runtime, ac.surface());
    ac.close(&mut runtime).unwrap();

    let mut a2r = PreparedLightingEnv::prepare_a2r(&modules, "main", &a2r_dir, PIXELS, EYE, vp)
        .unwrap()
        .mount(&mut runtime, PIXELS, EYE, vp)
        .unwrap();
    assert_eq!(a2r.backend(), "a2r");
    let a2r_0 = capture_surface(&mut runtime, a2r.surface());
    a2r.send(&mut runtime, "Sunset").unwrap();
    a2r.advance(&mut runtime, 0.25).unwrap();
    let a2r_1 = capture_surface(&mut runtime, a2r.surface());
    a2r.close(&mut runtime).unwrap();

    assert_png_parity("w1_2 ac initial vs av", &av_0, &ac_0, 1);
    assert_png_parity("w1_2 ac after send+tick vs av", &av_1, &ac_1, 1);
    assert_png_parity("w1_2 a2r initial vs av", &av_0, &a2r_0, 1);
    assert_png_parity("w1_2 a2r after send+tick vs av", &av_1, &a2r_1, 1);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn plan170_w1_3_postfx_and_material_maps_av_ac_a2r_parity() {
    let dir = std::env::temp_dir().join(format!("plan170-w1-3-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let tex_dir = dir.join("textures");
    write_solid_png(&tex_dir.join("albedo.png"), 4, 4, [210, 190, 230, 255]);
    write_solid_png(&tex_dir.join("normal.png"), 4, 4, [200, 128, 220, 255]);
    write_solid_png(&tex_dir.join("emissive.png"), 4, 4, [255, 80, 180, 255]);

    let ac_dir = dir.join("ac");
    let a2r_dir = dir.join("a2r");
    let modules = vec![("main".to_owned(), W1_3_SRC.to_owned())];
    let vp = default_vp();

    let mut runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut av = LightingEnvSession::mount_materials_postfx(
        &mut runtime,
        &modules,
        "main",
        Some(dir.clone()),
        PIXELS,
        EYE,
        vp,
    )
    .unwrap();
    let av_0 = capture_surface(&mut runtime, av.surface());
    av.send(&mut runtime, "DisableBloom").unwrap();
    let av_1 = capture_surface(&mut runtime, av.surface());
    av.close(&mut runtime).unwrap();

    let mut ac = PreparedLightingEnv::prepare_ac_materials_postfx(
        &modules,
        "main",
        Some(dir.clone()),
        &ac_dir,
        PIXELS,
        EYE,
        vp,
    )
    .unwrap()
    .mount(&mut runtime, PIXELS, EYE, vp)
    .unwrap();
    assert_eq!(ac.backend(), "ac");
    let ac_0 = capture_surface(&mut runtime, ac.surface());
    ac.send(&mut runtime, "DisableBloom").unwrap();
    let ac_1 = capture_surface(&mut runtime, ac.surface());
    ac.close(&mut runtime).unwrap();

    let mut a2r = PreparedLightingEnv::prepare_a2r_materials_postfx(
        &modules,
        "main",
        Some(dir.clone()),
        &a2r_dir,
        PIXELS,
        EYE,
        vp,
    )
    .unwrap()
    .mount(&mut runtime, PIXELS, EYE, vp)
    .unwrap();
    assert_eq!(a2r.backend(), "a2r");
    let a2r_0 = capture_surface(&mut runtime, a2r.surface());
    a2r.send(&mut runtime, "DisableBloom").unwrap();
    let a2r_1 = capture_surface(&mut runtime, a2r.surface());
    a2r.close(&mut runtime).unwrap();

    assert_png_parity("w1_3 ac initial vs av", &av_0, &ac_0, 1);
    assert_png_parity("w1_3 ac after send vs av", &av_1, &ac_1, 1);
    assert_png_parity("w1_3 a2r initial vs av", &av_0, &a2r_0, 1);
    assert_png_parity("w1_3 a2r after send vs av", &av_1, &a2r_1, 1);

    let _ = fs::remove_dir_all(&dir);
}
