use std::path::PathBuf;

use ace_av::age_package::ComputeShaderCommand;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::device::GpuDevice;
use autographics_auto_driver::lighting_env_scene::LightingEnvSession;
use glam::{Mat4, Vec3};

fn default_vp() -> Mat4 {
    Camera3d {
        eye: Vec3::new(0.0, 5.0, 14.0),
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

fn diff_bytes(a_png: &[u8], b_png: &[u8]) -> bool {
    a_png != b_png
}

const SCENE_AT: &str = r#"
node ComputeShaderDemo {
    view-3d {
        cameraController3d cam {
            mode: "orbit"
            distance: 16.0
            pitch: -0.32
        }
        hemisphereLight sky_fill {
            sky_color: (0.65, 0.72, 0.85)
            ground_color: (0.22, 0.22, 0.28)
            energy: 1.0
        }
        primitive3d blocker {
            kind: "box"
            width: 6.0
            height: 2.5
            depth: 1.2
            position: (0.0, 0.0, 0.0)
            color: (0.2, 0.24, 0.3)
        }
        computeParticles3d points {
            count: 32768
            mode: "points"
            position: [0.0, 1.8, 0.0]
            spread: 5.0
            particle_size: 0.07
            speed: 1.5
            curl_strength: 1.8
            blending: "additive"
            seed: 101
        }
        computeParticles3d mist {
            count: 512
            mode: "soft_quads"
            position: [0.0, 0.5, 0.4]
            spread: 3.5
            particle_size: 1.0
            soft_depth_range: 1.5
            blending: "alpha"
            seed: 202
        }
        customMaterial3d core {
            kind: "sphere"
            position: [0.0, 2.2, 0.0]
            scale: 1.6
            preset: "custom"
            wgsl_fragment: "return vec4<f32>(0.92, 0.22, 0.14, 1.0);"
            u0: [0.9, 0.2, 0.1, 1.0]
        }
    }
}
"#;

#[test]
fn plan187_compute_shader_mount_step_soft_toggle_and_bad_wgsl_fallback() {
    let gpu = GpuDevice::new().expect("gpu");
    let mut runtime = SurfaceRuntime::new(gpu).expect("runtime");
    let modules = vec![("main".to_string(), SCENE_AT.to_string())];
    let mut session = LightingEnvSession::mount_compute_shader(
        &mut runtime,
        &modules,
        "main",
        PathBuf::from("."),
        [480.0, 320.0],
        Vec3::new(0.0, 5.0, 14.0),
        default_vp(),
    )
    .expect("mount compute_shader");

    assert!(session.has_compute_shader());
    let w0 = session.compute_shader_witness().expect("witness 0");
    assert_eq!(w0.profile, "age3d.compute-custom-wgsl.v1");
    assert_eq!(w0.compute_particles["points"].count, 32_768);
    assert!(w0.compute_particles["points"].dispatches >= 1);
    assert!(w0.custom_materials["core"].compile_ok);
    assert!(!w0.custom_materials["core"].fallback_active);
    let img0 = runtime.capture(session.surface(), "w32-0").unwrap().1;

    // Advance time on GPU compute particles
    session
        .step_camera(&mut runtime, 0.15, CameraControlInput::default())
        .expect("step 1");
    session
        .step_camera(&mut runtime, 0.15, CameraControlInput::default())
        .expect("step 2");
    let img1 = runtime.capture(session.surface(), "w32-1").unwrap().1;
    assert!(diff_bytes(&img0, &img1), "compute step should change rendered image");

    // Soft depth range toggle alters image around blocker
    session
        .compute_shader_command(
            &mut runtime,
            &ComputeShaderCommand::SetParticleSoftRange {
                id: "mist".into(),
                soft_depth_range: 0.0,
            },
        )
        .expect("set soft range 0");
    let img_hard = runtime.capture(session.surface(), "w32-hard").unwrap().1;
    assert!(diff_bytes(&img1, &img_hard), "toggling soft_depth_range should alter mist edge");

    // Inject broken WGSL -> retain last good pipeline without crash
    session
        .compute_shader_command(
            &mut runtime,
            &ComputeShaderCommand::SetCustomWgsl {
                id: "core".into(),
                wgsl_fragment: "return vec4<f32>(bad_ident, 0.0, 1.0);".into(),
                preset: Some("custom".into()),
            },
        )
        .expect("bad wgsl handled gracefully");
    let w_bad = session.compute_shader_witness().expect("witness bad");
    assert!(!w_bad.custom_materials["core"].compile_ok);
    assert!(w_bad.custom_materials["core"].fallback_active);
    assert_eq!(w_bad.custom_materials["core"].compile_errors, 1);
    assert!(w_bad.custom_materials["core"].last_error.is_some());

    // Recover with valid WGSL
    session
        .compute_shader_command(
            &mut runtime,
            &ComputeShaderCommand::SetCustomWgsl {
                id: "core".into(),
                wgsl_fragment: "return vec4<f32>(0.15, 0.85, 0.98, 1.0);".into(),
                preset: Some("custom".into()),
            },
        )
        .expect("recover wgsl");
    let w_ok = session.compute_shader_witness().expect("witness ok");
    assert!(w_ok.custom_materials["core"].compile_ok);
    assert!(!w_ok.custom_materials["core"].fallback_active);
    assert!(w_ok.custom_materials["core"].last_error.is_none());
}
