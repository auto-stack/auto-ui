use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::lighting_env::{
    DirLightDef, HemisphereLightDef, InstancedLitBatch, InstancedLitItem, LightingEnvFrame,
};
use agp::render3d::postfx::PostFxDef;
use agp::render3d::procedural_pbr::{
    ProceduralMaterialPreset, ProceduralPbrBaker, ProceduralPbrSpec,
};
use agp::render3d::{
    generate_primitive, Camera3d, MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec, Projection,
};
use agp::renderer::device::GpuDevice;
use agp::renderer::target::OffscreenTarget;
use glam::{Mat4, Vec3};

fn mean_and_std(bytes: &[u8], channel: usize) -> (f32, f32) {
    let n = (bytes.len() / 4).max(1) as f32;
    let sum: f32 = bytes.chunks_exact(4).map(|p| f32::from(p[channel])).sum();
    let mean = sum / n;
    let var: f32 = bytes
        .chunks_exact(4)
        .map(|p| {
            let d = f32::from(p[channel]) - mean;
            d * d
        })
        .sum::<f32>()
        / n;
    (mean, var.sqrt())
}

#[test]
fn v_all_presets_bake_valid_pbr_maps_and_seam_continuity() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let baker = ProceduralPbrBaker::new(gpu.device()).unwrap();

    for &preset in ProceduralMaterialPreset::all() {
        let mut spec = ProceduralPbrSpec::preset(preset);
        spec.size = 128;
        let (maps, ao) = baker.bake_with_ao(&gpu, &spec).unwrap();
        let alb = maps.albedo.as_ref().unwrap();
        let nrm = maps.normal.as_ref().unwrap();
        let rgh = maps.roughness.as_ref().unwrap();
        let met = maps.metallic.as_ref().unwrap();

        assert!(alb.srgb && !nrm.srgb && !rgh.srgb && !met.srgb && !ao.srgb);
        assert_eq!((alb.width, alb.height), (128, 128));
        assert!(maps.ao_in_roughness_r);
        assert!(std::sync::Arc::ptr_eq(&rgh.rgba, &met.rgba));
        assert_eq!(ao.rgba.len(), rgh.rgba.len());
        for (gray, orm) in ao.rgba.chunks_exact(4).zip(rgh.rgba.chunks_exact(4)) {
            assert_eq!(gray, [orm[0], orm[0], orm[0], 255]);
        }

        // Ensure non-flat detail across albedo and normal XY perturbations
        let (_, alb_std) = mean_and_std(&alb.rgba, 0);
        let (nrm_z_mean, _) = mean_and_std(&nrm.rgba, 2);
        let (_, nrm_x_std) = mean_and_std(&nrm.rgba, 0);
        assert!(
            alb_std > 1.0,
            "{} baked albedo unexpectedly flat (std={alb_std})",
            preset.name()
        );
        assert!(
            nrm_z_mean > 150.0 && nrm_x_std > 0.5,
            "{} baked normal invalid: z_mean={nrm_z_mean}, x_std={nrm_x_std}",
            preset.name()
        );

        // Edge-to-edge tiling continuity check (left col vs right col, top row vs bottom row)
        let size = 128usize;
        let mut h_diff = 0.0f32;
        let mut v_diff = 0.0f32;
        for i in 0..size {
            let p_l = (i * size) * 4;
            let p_r = (i * size + (size - 1)) * 4;
            h_diff += (f32::from(alb.rgba[p_l]) - f32::from(alb.rgba[p_r])).abs();
            let p_t = i * 4;
            let p_b = ((size - 1) * size + i) * 4;
            v_diff += (f32::from(alb.rgba[p_t]) - f32::from(alb.rgba[p_b])).abs();
        }
        h_diff /= size as f32;
        v_diff /= size as f32;
        assert!(
            h_diff < 18.0 && v_diff < 18.0,
            "{} edge seam too large: h_diff={h_diff:.2}, v_diff={v_diff:.2}",
            preset.name()
        );

        // Metallic separation: GunmetalPhosphate vs SandstoneBrick
        let (met_mean, _) = mean_and_std(&met.rgba, 2);
        if preset == ProceduralMaterialPreset::GunmetalPhosphate {
            assert!(
                met_mean > 180.0,
                "gunmetal should be metallic, mean={met_mean}"
            );
        } else if preset == ProceduralMaterialPreset::SandstoneBrick {
            assert!(
                met_mean < 5.0,
                "sandstone must be dielectric, mean={met_mean}"
            );
        }
    }
}

#[test]
fn v_baker_supports_2048_and_checks_edited_specs_before_allocation() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let baker = ProceduralPbrBaker::new(gpu.device()).unwrap();
    let mut spec = ProceduralPbrSpec::admit(
        ProceduralMaterialPreset::AsphaltWet,
        2048,
        12.0,
        1.0,
        0.5,
        [1.0; 3],
    )
    .unwrap();
    let maps = baker.bake(&gpu, &spec).unwrap();
    let orm = maps.roughness.as_ref().unwrap();
    for image in [
        maps.albedo.as_ref().unwrap(),
        maps.normal.as_ref().unwrap(),
        orm,
    ] {
        assert_eq!((image.width, image.height), (2048, 2048));
        assert_eq!(image.rgba.len(), 2048 * 2048 * 4);
    }
    assert!(std::sync::Arc::ptr_eq(
        &orm.rgba,
        &maps.metallic.unwrap().rgba
    ));
    assert!(orm.rgba.chunks_exact(4).any(|px| px[1] != orm.rgba[1]));

    for size in [0, 32, 1536, 8192] {
        spec.size = size;
        assert!(baker.bake(&gpu, &spec).is_err());
    }
}

#[test]
#[ignore = "4K GPU readback retains 192 MiB of CPU image data"]
fn v_baker_4096_tiled_readback() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let baker = ProceduralPbrBaker::new(gpu.device()).unwrap();
    let spec = ProceduralPbrSpec::admit(
        ProceduralMaterialPreset::AsphaltWet,
        4096,
        12.0,
        1.4,
        0.5,
        [1.0; 3],
    )
    .unwrap();
    let maps = baker.bake(&gpu, &spec).expect("4K bake and readback");
    let orm = maps.roughness.as_ref().unwrap();
    let albedo = maps.albedo.as_ref().unwrap();
    let normal = maps.normal.as_ref().unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &orm.rgba,
        &maps.metallic.as_ref().unwrap().rgba
    ));
    assert!(maps.ao_in_roughness_r && albedo.srgb && !orm.srgb && !normal.srgb);
    for image in [albedo, normal, orm] {
        assert_eq!((image.width, image.height), (4096, 4096));
        assert_eq!(image.rgba.len(), 4096 * 4096 * 4);
        // All four corners of every tile, including the global wrap boundaries.
        let edges = [0usize, 1023, 1024, 2047, 2048, 3071, 3072, 4095];
        for y in edges {
            for x in edges {
                assert_eq!(image.rgba[4 * (y * 4096 + x) + 3], 255);
            }
        }
    }
    // A tiled copy of one 1024px image would repeat the first row/column blocks.
    assert_ne!(&albedo.rgba[..4096], &albedo.rgba[4096..8192]);
    let next = 4 * 4096 * 1024;
    assert_ne!(&albedo.rgba[..4096], &albedo.rgba[next..next + 4096]);
    assert!(normal.rgba.chunks_exact(4).any(|p| p[0].abs_diff(128) > 2));
}

#[test]
fn v_baker_is_deterministic_and_renders_with_lighting_env() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let baker = ProceduralPbrBaker::new(gpu.device()).unwrap();

    let s1 = ProceduralPbrSpec::admit(
        ProceduralMaterialPreset::SandstoneBrick,
        128,
        42.0,
        1.4,
        0.5,
        [1.0, 1.0, 1.0],
    )
    .unwrap();
    let s2 = ProceduralPbrSpec::admit(
        ProceduralMaterialPreset::SandstoneBrick,
        128,
        99.0,
        1.4,
        0.5,
        [1.0, 1.0, 1.0],
    )
    .unwrap();

    let m1a = baker.bake(&gpu, &s1).unwrap();
    let m1b = baker.bake(&gpu, &s1).unwrap();
    let m2 = baker.bake(&gpu, &s2).unwrap();
    assert_eq!(
        m1a.albedo.as_ref().unwrap().sha256,
        m1b.albedo.as_ref().unwrap().sha256
    );
    assert_eq!(
        m1a.normal.as_ref().unwrap().sha256,
        m1b.normal.as_ref().unwrap().sha256
    );
    assert_ne!(
        m1a.albedo.as_ref().unwrap().sha256,
        m2.albedo.as_ref().unwrap().sha256
    );

    // Render onto a cube with LightingEnvFrame
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let cube = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 2.0,
        height: 2.0,
        depth: 2.0,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let name = store
        .get_or_upload_scene_with_uv(runtime.gpu(), &cube, 0)
        .unwrap()
        .0;
    let key = (cube.source_sha256, name);

    let eye = Vec3::new(0.0, 0.4, 3.2);
    let vp = Camera3d {
        eye,
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect: 1.0,
            near: 0.1,
            far: 100.0,
        },
    }
    .view_proj();

    let item = InstancedLitItem::admit(Mat4::IDENTITY, [1.0, 1.0, 1.0, 1.0], 1.0, 1.0, [0.0; 3])
        .unwrap()
        .with_normal_scale(1.0)
        .unwrap();
    let batch = InstancedLitBatch::admit(key, vec![item])
        .unwrap()
        .with_material(false, agp::render3d::BlendMode::Opaque, m1a);
    let sun = DirLightDef::admit([0.4, 0.8, 0.4], [1.0, 0.95, 0.88], 2.2).unwrap();
    let hemi = HemisphereLightDef::admit([0.65, 0.78, 0.92], [0.35, 0.28, 0.20], 0.9).unwrap();
    let frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(hemi),
        vec![sun],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![batch],
    )
    .unwrap()
    .with_postfx(Some(
        PostFxDef::admit("aces", 1.0, false, 1.0, 0.0, 0.5).unwrap(),
    ));

    let mut mesh = MeshPipeline::new_scene(runtime.gpu(), OffscreenTarget::FORMAT).unwrap();
    mesh.set_lighting_env_frame(runtime.gpu(), Some(frame))
        .unwrap();
    let surface = runtime
        .add_surface(
            [128.0, 128.0],
            SurfaceContent::Scene3d(Box::new(Scene3dContent {
                screen_overlay: None,
                text_overlay: None,
                hud_overlay: None,
                mesh,
                store,
                instances: Vec::new(),
                sky: [0.0, 0.0, 0.0, 1.0],
                view_proj: vp,
            })),
        )
        .unwrap();
    runtime.add_view(surface, true).unwrap();
    runtime.frame(None, &Default::default()).unwrap();

    let px = runtime
        .probe_pixels(surface, &[[40.0, 64.0], [64.0, 64.0], [88.0, 48.0]])
        .unwrap();
    assert!(
        px.iter().all(|p| p[0] > 20 && p[0] > p[2]),
        "warm sandstone brick lit render should produce warm sunlit pixels: {px:?}"
    );
}

#[test]
fn v_spec_validation_rejects_invalid_sizes_and_nonfinite() {
    assert!(ProceduralPbrSpec::admit(
        ProceduralMaterialPreset::SandstoneBrick,
        4096,
        1.0,
        1.0,
        0.5,
        [1.0; 3],
    )
    .is_ok());
    assert!(ProceduralPbrSpec::admit(
        ProceduralMaterialPreset::SandstoneBrick,
        100,
        1.0,
        1.0,
        0.5,
        [1.0; 3],
    )
    .is_err());
    assert!(ProceduralPbrSpec::admit(
        ProceduralMaterialPreset::SandstoneBrick,
        8192,
        1.0,
        1.0,
        0.5,
        [1.0; 3],
    )
    .is_err());
    assert!(ProceduralPbrSpec::admit(
        ProceduralMaterialPreset::SandstoneBrick,
        128,
        f32::NAN,
        1.0,
        0.5,
        [1.0; 3],
    )
    .is_err());
    assert!(ProceduralPbrSpec::admit(
        ProceduralMaterialPreset::SandstoneBrick,
        128,
        1.0,
        1.0,
        1.5,
        [1.0; 3],
    )
    .is_err());
}
