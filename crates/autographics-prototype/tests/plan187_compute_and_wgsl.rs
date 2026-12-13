use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::lighting_env::{
    HemisphereLightDef, InstancedLitBatch, InstancedLitItem, LightingEnvFrame,
};
use agp::render3d::{
    generate_primitive, Camera3d, ComputeParticleBlend, ComputeParticleMode,
    ComputeParticlesDraw, ComputeParticlesSpec, CustomMaterialPreset, CustomMaterialSpec,
    MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec, Projection,
};
use agp::renderer::device::GpuDevice;
use agp::renderer::target::OffscreenTarget;
use glam::{Mat4, Vec3};

const CLEAR_DARK: [f32; 4] = [0.02, 0.03, 0.05, 1.0];

fn perspective_vp(eye: Vec3, target: Vec3, aspect: f32) -> Mat4 {
    Camera3d {
        eye,
        target,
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

fn decode_rgba(png: &[u8]) -> Vec<u8> {
    image::load_from_memory(png)
        .expect("valid png capture")
        .to_rgba8()
        .into_raw()
}

fn diff_stats(a_png: &[u8], b_png: &[u8]) -> (usize, u8) {
    let a = decode_rgba(a_png);
    let b = decode_rgba(b_png);
    let mut changed = 0usize;
    let mut max_d = 0u8;
    for (pa, pb) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        let m = pa[0]
            .abs_diff(pb[0])
            .max(pa[1].abs_diff(pb[1]))
            .max(pa[2].abs_diff(pb[2]));
        if m > 4 {
            changed += 1;
        }
        max_d = max_d.max(m);
    }
    (changed, max_d)
}

fn channel_means(png: &[u8]) -> (f32, f32, f32) {
    let rgba = decode_rgba(png);
    let mut r = 0f64;
    let mut g = 0f64;
    let mut b = 0f64;
    let count = (rgba.len() / 4).max(1) as f64;
    for p in rgba.chunks_exact(4) {
        r += p[0] as f64;
        g += p[1] as f64;
        b += p[2] as f64;
    }
    ((r / count) as f32, (g / count) as f32, (b / count) as f32)
}

#[test]
fn v_w32_compute_particles_131k_render_and_motion() {
    let gpu = GpuDevice::new().expect("headless gpu");
    let mut runtime = SurfaceRuntime::new(gpu).expect("runtime");
    let width = 320u32;
    let height = 240u32;
    let vp = perspective_vp(Vec3::new(0.0, 7.0, 18.0), Vec3::ZERO, width as f32 / height as f32);

    let mut mesh = MeshPipeline::new_scene(runtime.gpu(), OffscreenTarget::FORMAT).unwrap();
    let store = MeshStore::default();
    let spec = ComputeParticlesSpec {
        id: "vortex".into(),
        count: 131_072,
        mode: ComputeParticleMode::Points,
        position: [0.0, 0.0, 0.0],
        spread: 6.5,
        particle_size: 0.09,
        speed: 1.8,
        curl_strength: 2.2,
        soft_depth_range: 0.0,
        color_a: [0.2, 0.8, 1.0],
        color_b: [1.0, 0.45, 0.15],
        alpha: 0.9,
        blending: ComputeParticleBlend::Additive,
        playing: true,
        seed: 2026,
    };

    let mut frame = LightingEnvFrame::admit(
        Vec3::new(0.0, 7.0, 18.0),
        Some(vp),
        Some(HemisphereLightDef::admit([0.5, 0.6, 0.8], [0.2, 0.2, 0.25], 0.8).unwrap()),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        Vec::new(),
    )
    .unwrap();
    frame.set_compute_and_custom(
        vec![ComputeParticlesDraw {
            spec: spec.clone(),
            time: 0.0,
            dt: 0.0,
            reset_epoch: 1,
        }],
        Vec::new(),
        0.0,
    );
    mesh.set_lighting_env_frame(runtime.gpu(), Some(frame.clone())).unwrap();

    let content = Scene3dContent {
        screen_overlay: None,
        text_overlay: None,
        hud_overlay: None,
        mesh,
        store,
        instances: Vec::new(),
        sky: CLEAR_DARK,
        view_proj: vp,
    };
    let surface = runtime
        .add_surface([width as f32, height as f32], SurfaceContent::Scene3d(Box::new(content)))
        .unwrap();
    runtime.add_view(surface, true).unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let frame_a = runtime.capture(surface, "w32-points-0").unwrap().1;

    // Step forward cleanly with dt > 0 so cs_step moves particles.
    for step in 1..=3 {
        let mut next = frame.clone();
        next.set_compute_and_custom(
            vec![ComputeParticlesDraw {
                spec: spec.clone(),
                time: step as f32 * 0.15,
                dt: 0.05,
                reset_epoch: 1,
            }],
            Vec::new(),
            step as f32 * 0.15,
        );
        runtime
            .with_scene3d_mut(surface, |scene, gpu| {
                scene.mesh.set_lighting_env_frame(gpu, Some(next)).unwrap();
            })
            .unwrap();
        runtime.frame(None, &Default::default()).unwrap();
    }
    let frame_b = runtime.capture(surface, "w32-points-1").unwrap().1;
    let (changed, max_diff) = diff_stats(&frame_a, &frame_b);
    assert!(changed > 500 && max_diff > 16, "compute step should move pixels: changed={changed}, max_diff={max_diff}");

    let mut dispatches = 0u64;
    let mut active = 0u32;
    runtime
        .with_scene3d_mut(surface, |scene, _| {
            dispatches = scene.mesh.compute_particles_dispatches("vortex");
            active = scene.mesh.last_render_stats().map_or(0, |s| s.active_particles);
        })
        .unwrap();
    assert_eq!(active, 131_072);
    assert!(dispatches >= 4, "expected cs_init + 3 cs_step dispatches, got {dispatches}");
}

#[test]
fn v_w32_soft_particles_depth_fade_contrast() {
    let gpu = GpuDevice::new().expect("headless gpu");
    let mut runtime = SurfaceRuntime::new(gpu).expect("runtime");
    let width = 256u32;
    let height = 192u32;
    let vp = perspective_vp(Vec3::new(0.0, 2.5, 9.0), Vec3::ZERO, width as f32 / height as f32);

    let mut store = MeshStore::default();
    let wall_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 1.0,
        height: 1.0,
        depth: 1.0,
    }))
    .unwrap();
    let (wall_name, _) = store.get_or_upload_scene(runtime.gpu(), &wall_model, 0).unwrap();
    let wall_key = (wall_model.source_sha256.clone(), wall_name);

    let mut mesh = MeshPipeline::new_scene(runtime.gpu(), OffscreenTarget::FORMAT).unwrap();
    let wall_batch = InstancedLitBatch::admit(
        wall_key,
        vec![InstancedLitItem {
            model: Mat4::from_scale_rotation_translation(
                Vec3::new(7.0, 3.0, 1.5),
                glam::Quat::IDENTITY,
                Vec3::new(0.0, 0.0, 0.0),
            ),
            color: [0.18, 0.22, 0.28, 1.0],
            metallic: 0.1,
            roughness: 0.7,
            normal_scale: 1.0,
            emissive: [0.0; 3],
            ..Default::default()
        }],
    )
    .unwrap();
    let make_frame = |soft_range: f32| {
        let mut frame = LightingEnvFrame::admit(
            Vec3::new(0.0, 2.5, 9.0),
            Some(vp),
            Some(HemisphereLightDef::admit([0.7, 0.75, 0.8], [0.25, 0.25, 0.28], 1.1).unwrap()),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            None,
            None,
            None,
            vec![wall_batch.clone()],
        )
        .unwrap();
        frame.set_compute_and_custom(
            vec![ComputeParticlesDraw {
                spec: ComputeParticlesSpec {
                    id: "mist".into(),
                    count: 512,
                    mode: ComputeParticleMode::SoftQuads,
                    position: [0.0, 0.2, 0.2],
                    spread: 3.5,
                    particle_size: 1.4,
                    speed: 0.5,
                    curl_strength: 0.4,
                    soft_depth_range: soft_range,
                    color_a: [0.95, 0.88, 0.72],
                    color_b: [0.75, 0.82, 0.96],
                    alpha: 0.85,
                    blending: ComputeParticleBlend::Alpha,
                    playing: false,
                    seed: 42,
                },
                time: 0.0,
                dt: 0.0,
                reset_epoch: 1,
            }],
            Vec::new(),
            0.0,
        );
        frame
    };

    mesh.set_lighting_env_frame(runtime.gpu(), Some(make_frame(0.0))).unwrap();
    let content = Scene3dContent {
        screen_overlay: None,
        text_overlay: None,
        hud_overlay: None,
        mesh,
        store,
        instances: Vec::new(),
        sky: CLEAR_DARK,
        view_proj: vp,
    };
    let surface = runtime
        .add_surface([width as f32, height as f32], SurfaceContent::Scene3d(Box::new(content)))
        .unwrap();
    runtime.add_view(surface, true).unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let hard = runtime.capture(surface, "w32-hard").unwrap().1;

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(make_frame(2.2))).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let soft = runtime.capture(surface, "w32-soft").unwrap().1;

    let (changed, max_diff) = diff_stats(&hard, &soft);
    assert!(changed > 200 && max_diff > 10, "soft depth fade should soften intersecting quads: changed={changed}, max_diff={max_diff}");
}

#[test]
fn v_w32_custom_wgsl_presets_and_retain_last_good_fallback() {
    let gpu = GpuDevice::new().expect("headless gpu");
    let mut runtime = SurfaceRuntime::new(gpu).expect("runtime");
    let width = 256u32;
    let height = 192u32;
    let vp = perspective_vp(Vec3::new(0.0, 1.5, 6.0), Vec3::ZERO, width as f32 / height as f32);

    let mut store = MeshStore::default();
    let sphere_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Sphere {
        radius: 1.0,
        width_segments: 24,
        height_segments: 16,
    }))
    .unwrap();
    let (sphere_name, _) = store.get_or_upload_scene(runtime.gpu(), &sphere_model, 0).unwrap();
    let sphere_key = (sphere_model.source_sha256.clone(), sphere_name);

    let make_frame = |preset: CustomMaterialPreset, wgsl: &str| {
        let mut frame = LightingEnvFrame::admit(
            Vec3::new(0.0, 1.5, 6.0),
            Some(vp),
            Some(HemisphereLightDef::admit([0.7, 0.75, 0.85], [0.2, 0.2, 0.25], 1.0).unwrap()),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            None,
            None,
            None,
            Vec::new(),
        )
        .unwrap();
        frame.set_compute_and_custom(
            Vec::new(),
            vec![CustomMaterialSpec {
                id: "orb".into(),
                mesh: sphere_key.clone(),
                model: Mat4::from_scale(Vec3::splat(1.6)),
                preset,
                wgsl_fragment: wgsl.to_string(),
                color: [0.3, 0.7, 0.95, 1.0],
                u0: [1.0, 0.2, 0.1, 1.0],
                u1: [0.0; 4],
                u2: [0.0; 4],
                u3: [0.0; 4],
                transparent: matches!(preset, CustomMaterialPreset::Water | CustomMaterialPreset::Hologram),
                double_sided: false,
            }],
            0.5,
        );
        frame
    };

    let mut mesh = MeshPipeline::new_scene(runtime.gpu(), OffscreenTarget::FORMAT).unwrap();
    // 1. Valid custom red WGSL
    mesh.set_lighting_env_frame(
        runtime.gpu(),
        Some(make_frame(
            CustomMaterialPreset::Custom,
            "return vec4<f32>(0.95, 0.12, 0.10, 1.0);",
        )),
    )
    .unwrap();
    let content = Scene3dContent {
        screen_overlay: None,
        text_overlay: None,
        hud_overlay: None,
        mesh,
        store,
        instances: Vec::new(),
        sky: CLEAR_DARK,
        view_proj: vp,
    };
    let surface = runtime
        .add_surface([width as f32, height as f32], SurfaceContent::Scene3d(Box::new(content)))
        .unwrap();
    runtime.add_view(surface, true).unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let red_img = runtime.capture(surface, "w32-wgsl-red").unwrap().1;
    let (mr, _, mb) = channel_means(&red_img);
    assert!(mr > mb + 20.0, "expected red dominant frame, got R={mr} B={mb}");

    // 2. Broken WGSL -> retains last valid red pipeline without crashing!
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene
                .mesh
                .set_lighting_env_frame(
                    gpu,
                    Some(make_frame(
                        CustomMaterialPreset::Custom,
                        "return vec4<f32>(nonexistent_symbol, 0.0, 1.0);",
                    )),
                )
                .unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let fallback_img = runtime.capture(surface, "w32-wgsl-fallback").unwrap().1;
    let (fr, _, fb) = channel_means(&fallback_img);
    assert!(fr > fb + 20.0, "fallback should retain red pipeline: R={fr} B={fb}");

    let mut bad_status = None;
    runtime
        .with_scene3d_mut(surface, |scene, _| {
            bad_status = scene.mesh.custom_material_status("orb", CustomMaterialPreset::Custom);
        })
        .unwrap();
    let bad_status = bad_status.expect("status recorded");
    assert!(!bad_status.compile_ok);
    assert!(bad_status.fallback_active);
    assert_eq!(bad_status.compile_errors, 1);
    assert!(bad_status.last_error.is_some());

    // 3. Recovery to valid blue WGSL + built-in presets
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene
                .mesh
                .set_lighting_env_frame(
                    gpu,
                    Some(make_frame(
                        CustomMaterialPreset::Custom,
                        "return vec4<f32>(0.08, 0.22, 0.95, 1.0);",
                    )),
                )
                .unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let blue_img = runtime.capture(surface, "w32-wgsl-blue").unwrap().1;
    let (br, _, bb) = channel_means(&blue_img);
    assert!(bb > br + 20.0, "recovery should render blue dominant frame, got R={br} B={bb}");

    let mut recovered = None;
    runtime
        .with_scene3d_mut(surface, |scene, _| {
            recovered = scene.mesh.custom_material_status("orb", CustomMaterialPreset::Custom);
        })
        .unwrap();
    let recovered = recovered.expect("status");
    assert!(recovered.compile_ok);
    assert!(!recovered.fallback_active);
    assert_eq!(recovered.compile_errors, 1);
    assert!(recovered.last_error.is_none());

    for preset in [
        CustomMaterialPreset::Toon,
        CustomMaterialPreset::Water,
        CustomMaterialPreset::Hologram,
    ] {
        runtime
            .with_scene3d_mut(surface, |scene, gpu| {
                scene.mesh.set_lighting_env_frame(gpu, Some(make_frame(preset, ""))).unwrap();
            })
            .unwrap();
        runtime.frame(None, &Default::default()).unwrap();
        let st = {
            let mut out = None;
            runtime
                .with_scene3d_mut(surface, |scene, _| {
                    out = scene.mesh.custom_material_status("orb", preset);
                })
                .unwrap();
            out.unwrap()
        };
        assert!(st.compile_ok, "preset {preset:?} should compile cleanly");
    }
}
