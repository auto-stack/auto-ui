use agp::core::composition::{SurfaceId, ViewId};
use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::lighting_env::{
    BlendMode, DirLightDef, DirectionalShadowDef, HemisphereLightDef, InstancedLitBatch,
    InstancedLitItem, LightingEnvError, LightingEnvFrame, MaterialImage, MaterialMaps,
};
use agp::render3d::postfx::{PostFxDef, ToneMapping};
use agp::render3d::{
    generate_primitive, Camera3d, MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec, Projection,
};
use agp::renderer::device::GpuDevice;
use agp::renderer::target::OffscreenTarget;
use glam::{Mat4, Vec3};

const CLEAR_BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn ortho_vp(eye: Vec3, target: Vec3, size: f32, aspect: f32) -> Mat4 {
    Camera3d {
        eye,
        target,
        up: Vec3::Y,
        projection: Projection::Orthographic {
            size,
            aspect,
            near: 0.1,
            far: 100.0,
        },
    }
    .view_proj()
}

fn perspective_vp(eye: Vec3, target: Vec3, fov_y_deg: f32, aspect: f32) -> Mat4 {
    Camera3d {
        eye,
        target,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg,
            aspect,
            near: 0.1,
            far: 200.0,
        },
    }
    .view_proj()
}

fn solid_image(rgba: [u8; 4], srgb: bool) -> MaterialImage {
    MaterialImage::admit(2, 2, rgba.repeat(4), srgb).unwrap()
}

fn mount_frame(
    runtime: &mut SurfaceRuntime,
    store: MeshStore,
    frame: LightingEnvFrame,
    size: [f32; 2],
    view_proj: Mat4,
) -> (SurfaceId, ViewId) {
    let gpu = runtime.gpu();
    let mut mesh = MeshPipeline::new_scene(gpu, OffscreenTarget::FORMAT).unwrap();
    mesh.set_lighting_env_frame(gpu, Some(frame)).unwrap();
    let content = Scene3dContent {
        screen_overlay: None,
        text_overlay: None,
        hud_overlay: None,
        mesh,
        store,
        instances: Vec::new(),
        sky: CLEAR_BLACK,
        view_proj,
    };
    let surface = runtime
        .add_surface(size, SurfaceContent::Scene3d(Box::new(content)))
        .unwrap();
    let view = runtime.add_view(surface, true).unwrap();
    (surface, view)
}

#[test]
fn v_normal_map_and_pbr_maps() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let plane = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Plane {
        width: 2.0,
        height: 2.0,
        width_segments: 1,
        height_segments: 1,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let uv_name = store.get_or_upload_scene_with_uv(runtime.gpu(), &plane, 0).unwrap().0;
    let key = (plane.source_sha256.clone(), uv_name);

    let eye = Vec3::new(0.0, 0.0, 4.0);
    let vp = ortho_vp(eye, Vec3::ZERO, 2.2, 1.0);
    // Light tilted strongly toward +X so a +X tangent tilt increases brightness and -X tilt dims it.
    let dir = DirLightDef::admit([0.9, 0.0, 0.435], [1.0, 1.0, 1.0], 1.5).unwrap();

    let item_flat = InstancedLitItem::admit(Mat4::IDENTITY, [0.8, 0.8, 0.8, 1.0], 0.0, 0.6, [0.0; 3])
        .unwrap()
        .with_normal_scale(0.0)
        .unwrap();
    let item_tilted = InstancedLitItem::admit(Mat4::IDENTITY, [0.8, 0.8, 0.8, 1.0], 0.0, 0.6, [0.0; 3])
        .unwrap()
        .with_normal_scale(2.0)
        .unwrap();

    let maps_pos_x = MaterialMaps {
        normal: Some(solid_image([255, 128, 128, 255], false)),
        ..Default::default()
    };
    let maps_neg_x = MaterialMaps {
        normal: Some(solid_image([0, 128, 128, 255], false)),
        ..Default::default()
    };

    let f_flat = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        vec![dir.clone()],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key.clone(), vec![item_flat])
            .unwrap()
            .with_material(false, BlendMode::Opaque, maps_pos_x.clone())],
    )
    .unwrap();
    let (surface, _) = mount_frame(&mut runtime, store, f_flat, [96.0, 96.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    let px_flat = runtime.probe_pixels(surface, &[[48.0, 48.0]]).unwrap()[0];

    let f_pos_x = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        vec![dir.clone()],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key.clone(), vec![item_tilted.clone()])
            .unwrap()
            .with_material(false, BlendMode::Opaque, maps_pos_x)],
    )
    .unwrap();
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(f_pos_x)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let px_pos_x = runtime.probe_pixels(surface, &[[48.0, 48.0]]).unwrap()[0];

    let f_neg_x = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        vec![dir.clone()],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key.clone(), vec![item_tilted])
            .unwrap()
            .with_material(false, BlendMode::Opaque, maps_neg_x)],
    )
    .unwrap();
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(f_neg_x)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let px_neg_x = runtime.probe_pixels(surface, &[[48.0, 48.0]]).unwrap()[0];

    assert!(
        px_pos_x[0] > px_flat[0] && px_flat[0] > px_neg_x[0],
        "normal map tangent perturbation must brighten +X ({px_pos_x:?}) > flat ({px_flat:?}) > -X ({px_neg_x:?})"
    );

    // Check albedo, roughness, metallic, emissive maps multiply/contribute
    let green_maps = MaterialMaps {
        albedo: Some(solid_image([40, 220, 40, 255], true)),
        roughness: Some(solid_image([255, 255, 255, 255], false)),
        metallic: Some(solid_image([0, 0, 0, 255], false)),
        emissive: Some(solid_image([0, 0, 200, 255], true)),
        normal: None,
        ..Default::default()
    };
    let white_item = InstancedLitItem::admit(Mat4::IDENTITY, [1.0, 1.0, 1.0, 1.0], 1.0, 1.0, [0.5, 0.5, 1.0]).unwrap();
    let f_maps = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(HemisphereLightDef::admit([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], 0.8).unwrap()),
        vec![dir],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key, vec![white_item])
            .unwrap()
            .with_material(false, BlendMode::Opaque, green_maps)],
    )
    .unwrap();
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(f_maps)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let px_maps = runtime.probe_pixels(surface, &[[48.0, 48.0]]).unwrap()[0];
    assert!(
        px_maps[2] > px_maps[0] + 60 && px_maps[1] > px_maps[0] + 20,
        "emissive blue map + green albedo map expected in {px_maps:?}"
    );
}

#[test]
fn v_transparency_blending_and_depth_sort() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let plane = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Plane {
        width: 2.0,
        height: 2.0,
        width_segments: 1,
        height_segments: 1,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let uv_name = store.get_or_upload_scene_with_uv(runtime.gpu(), &plane, 0).unwrap().0;
    let key = (plane.source_sha256, uv_name);

    let eye = Vec3::new(0.0, 0.0, 4.0);
    let vp = ortho_vp(eye, Vec3::ZERO, 2.2, 1.0);
    let dir = DirLightDef::admit([0.0, 0.0, 1.0], [1.0, 1.0, 1.0], 2.0).unwrap();

    let far_red = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(0.0, 0.0, -1.0)),
        [1.0, 0.0, 0.0, 0.8],
        0.0,
        1.0,
        [0.0; 3],
    )
    .unwrap();
    let near_blue = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(0.0, 0.0, 0.5)),
        [0.0, 0.0, 1.0, 0.5],
        0.0,
        1.0,
        [0.0; 3],
    )
    .unwrap();

    // Order A: [far_red, near_blue]
    let f_order_a = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        vec![dir.clone()],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![
            InstancedLitBatch::admit(key.clone(), vec![far_red.clone()])
                .unwrap()
                .with_material(true, BlendMode::Normal, MaterialMaps::default()),
            InstancedLitBatch::admit(key.clone(), vec![near_blue.clone()])
                .unwrap()
                .with_material(true, BlendMode::Normal, MaterialMaps::default()),
        ],
    )
    .unwrap();
    let (surface, _) = mount_frame(&mut runtime, store, f_order_a, [96.0, 96.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    let (digest_a, _, _, _) = runtime.capture(surface, "w13_sort_a").unwrap();
    let px_a = runtime.probe_pixels(surface, &[[48.0, 48.0]]).unwrap()[0];

    // Order B: [near_blue, far_red] inside single batch (back-to-front sort must match Order A!)
    let f_order_b = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        vec![dir.clone()],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![
            InstancedLitBatch::admit(key.clone(), vec![near_blue, far_red])
                .unwrap()
                .with_material(true, BlendMode::Normal, MaterialMaps::default()),
        ],
    )
    .unwrap();
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(f_order_b)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let (digest_b, _, _, _) = runtime.capture(surface, "w13_sort_b").unwrap();
    let px_b = runtime.probe_pixels(surface, &[[48.0, 48.0]]).unwrap()[0];

    assert_eq!(digest_a, digest_b, "transparent back-to-front sort must be order-independent: {px_a:?} vs {px_b:?}");
    assert!(
        px_a[2] > 100 && px_a[0] > 70,
        "alpha blend of near blue over far red must mix both channels: {px_a:?}"
    );

    // Additive & Multiply blend modes
    let opaque_bg = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(0.0, 0.0, -1.0)),
        [0.4, 0.2, 0.0, 1.0],
        0.0,
        1.0,
        [0.4, 0.2, 0.0],
    )
    .unwrap();
    let add_fg = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(0.0, 0.0, 0.5)),
        [0.0, 0.4, 0.5, 1.0],
        0.0,
        1.0,
        [0.0, 0.4, 0.5],
    )
    .unwrap();
    let f_add = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![
            InstancedLitBatch::admit(key.clone(), vec![opaque_bg.clone()]).unwrap(),
            InstancedLitBatch::admit(key.clone(), vec![add_fg])
                .unwrap()
                .with_material(true, BlendMode::Additive, MaterialMaps::default()),
        ],
    )
    .unwrap();
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(f_add)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let px_add = runtime.probe_pixels(surface, &[[48.0, 48.0]]).unwrap()[0];
    assert!(
        px_add[0] > 120 && px_add[1] > 150 && px_add[2] > 120,
        "additive blend should combine bg + fg channels: {px_add:?}"
    );

    let mult_fg = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(0.0, 0.0, 0.5)),
        [0.5, 0.0, 0.0, 1.0],
        0.0,
        1.0,
        [0.5, 0.0, 0.0],
    )
    .unwrap();
    let f_mult = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![
            InstancedLitBatch::admit(key.clone(), vec![opaque_bg]).unwrap(),
            InstancedLitBatch::admit(key, vec![mult_fg])
                .unwrap()
                .with_material(true, BlendMode::Multiply, MaterialMaps::default()),
        ],
    )
    .unwrap();
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(f_mult)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let px_mult = runtime.probe_pixels(surface, &[[48.0, 48.0]]).unwrap()[0];
    assert!(
        px_mult[0] > 40 && px_mult[1] < 5 && px_mult[2] < 5,
        "multiply blend should attenuate green/blue to zero: {px_mult:?}"
    );
}

#[test]
fn v_tonemapping_modes_and_exposure() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let box_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_box())).unwrap();
    let mut store = MeshStore::default();
    let name = store.get_or_upload_scene(runtime.gpu(), &box_model, 0).unwrap().0;
    let key = (box_model.source_sha256, name);

    let eye = Vec3::new(0.0, 0.0, 4.0);
    let vp = ortho_vp(eye, Vec3::ZERO, 2.2, 1.0);
    let hdr_item = InstancedLitItem::admit(
        Mat4::IDENTITY,
        [0.0, 0.0, 0.0, 1.0],
        0.0,
        0.5,
        [5.0, 2.0, 0.8],
    )
    .unwrap();

    let base_frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key, vec![hdr_item]).unwrap()],
    )
    .unwrap();

    let (surface, _) = mount_frame(
        &mut runtime,
        store,
        base_frame
            .clone()
            .with_postfx(Some(PostFxDef::admit("none", 1.0, false, 1.0, 0.0, 0.5).unwrap())),
        [96.0, 96.0],
        vp,
    );

    let mut samples = Vec::new();
    for mode in ["none", "linear", "reinhard", "aces", "agx"] {
        let f = base_frame
            .clone()
            .with_postfx(Some(PostFxDef::admit(mode, 1.0, false, 1.0, 0.0, 0.5).unwrap()));
        runtime
            .with_scene3d_mut(surface, |scene, gpu| {
                scene.mesh.set_lighting_env_frame(gpu, Some(f)).unwrap();
            })
            .unwrap();
        runtime.frame(None, &Default::default()).unwrap();
        let px = runtime.probe_pixels(surface, &[[48.0, 48.0]]).unwrap()[0];
        samples.push((mode, px));
    }
    // High-energy green/red should clip in linear/none and shoulder differently in reinhard/aces/agx
    assert_eq!(samples[0].1[0], 255, "none mode should saturate 5.0 -> 255: {:?}", samples[0]);
    assert_ne!(samples[2].1, samples[3].1, "reinhard vs aces must differ: {samples:?}");
    assert_ne!(samples[3].1, samples[4].1, "aces vs agx must differ: {samples:?}");

    // Exposure scaling check under aces
    let f_low = base_frame
        .clone()
        .with_postfx(Some(PostFxDef::admit("aces", 0.25, false, 1.0, 0.0, 0.5).unwrap()));
    let f_high = base_frame
        .with_postfx(Some(PostFxDef::admit("aces", 2.0, false, 1.0, 0.0, 0.5).unwrap()));
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(f_low)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let px_low = runtime.probe_pixels(surface, &[[48.0, 48.0]]).unwrap()[0];

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(f_high)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let px_high = runtime.probe_pixels(surface, &[[48.0, 48.0]]).unwrap()[0];
    assert!(
        px_high[1] > px_low[1] + 20 && px_high[2] > px_low[2] + 20,
        "higher exposure must brighten tonemapped output: low={px_low:?}, high={px_high:?}"
    );
}

#[test]
fn v_bloom_halo_around_emissive_cube() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let small_cube = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 0.7,
        height: 0.7,
        depth: 0.7,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let name = store.get_or_upload_scene(runtime.gpu(), &small_cube, 0).unwrap().0;
    let key = (small_cube.source_sha256, name);

    let eye = Vec3::new(0.0, 0.0, 4.0);
    let vp = perspective_vp(eye, Vec3::ZERO, 45.0, 1.0);
    let cube_item = InstancedLitItem::admit(
        Mat4::IDENTITY,
        [0.0, 0.0, 0.0, 1.0],
        0.0,
        0.5,
        [8.0, 2.5, 0.5],
    )
    .unwrap();

    let base_frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key, vec![cube_item]).unwrap()],
    )
    .unwrap();

    // Outside the central cube silhouette (e.g. [40, 64] on 128x128 viewport where cube is ~[52..76])
    let halo_pts = &[[64.0, 64.0], [44.0, 64.0], [84.0, 64.0]];

    let f_no_bloom = base_frame
        .clone()
        .with_postfx(Some(PostFxDef::admit("aces", 1.0, false, 1.0, 1.2, 0.85).unwrap()));
    let (surface, _) = mount_frame(&mut runtime, store, f_no_bloom, [128.0, 128.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    let no_bloom = runtime.probe_pixels(surface, halo_pts).unwrap();
    assert_eq!(no_bloom[1], [0, 0, 0, 255], "without bloom, outside cube must be pure black");

    let f_bloom = base_frame
        .with_postfx(Some(PostFxDef::admit("aces", 1.0, true, 1.0, 1.2, 0.85).unwrap()));
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(f_bloom)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let with_bloom = runtime.probe_pixels(surface, halo_pts).unwrap();
    assert!(
        with_bloom[1][0] > 15 && with_bloom[2][0] > 15,
        "bloom enabled must produce visible halo outside cube silhouette: {with_bloom:?}"
    );
}

#[test]
fn v_admit_negative_controls_and_lifecycle() {
    // 1. Domain rejections
    assert!(matches!(
        MaterialImage::admit(0, 2, vec![0; 8], true),
        Err(LightingEnvError::Invalid(_))
    ));
    assert!(matches!(
        MaterialImage::admit(2, 2, vec![0; 12], true),
        Err(LightingEnvError::Invalid(_))
    ));
    assert!(matches!(BlendMode::parse("screen"), Err(LightingEnvError::Invalid(_))));
    assert!(matches!(ToneMapping::parse("filmic"), Err(LightingEnvError::Invalid(_))));
    assert!(matches!(
        PostFxDef::admit("aces", 10.0, true, 1.0, 0.5, 0.5),
        Err(LightingEnvError::Invalid(_))
    ));
    assert!(matches!(
        PostFxDef::admit("aces", 1.0, true, -0.1, 0.5, 0.5),
        Err(LightingEnvError::Invalid(_))
    ));
    let base_item = InstancedLitItem::admit(Mat4::IDENTITY, [1.0; 4], 0.0, 0.5, [0.0; 3]).unwrap();
    assert!(matches!(
        base_item.with_normal_scale(4.5),
        Err(LightingEnvError::Invalid(_))
    ));

    // 2. Lifecycle: UV upload + MaterialMaps + PostFx + clear + 20-round resize
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let box_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_box())).unwrap();
    let mut store = MeshStore::default();
    let uv_name = store.get_or_upload_scene_with_uv(runtime.gpu(), &box_model, 0).unwrap().0;
    let key = (box_model.source_sha256, uv_name);

    let eye = Vec3::new(0.0, 1.0, 4.0);
    let vp = perspective_vp(eye, Vec3::ZERO, 45.0, 1.0);
    let maps = MaterialMaps {
        albedo: Some(solid_image([200, 180, 160, 255], true)),
        ..Default::default()
    };
    let item = InstancedLitItem::admit(Mat4::IDENTITY, [1.0; 4], 0.0, 0.5, [1.5, 1.0, 0.5]).unwrap();
    let frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(HemisphereLightDef::admit([0.6, 0.7, 0.9], [0.2, 0.15, 0.1], 1.0).unwrap()),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key, vec![item])
            .unwrap()
            .with_material(false, BlendMode::Opaque, maps)],
    )
    .unwrap()
    .with_postfx(Some(PostFxDef::admit("agx", 1.1, true, 1.0, 0.6, 0.5).unwrap()));

    let (surface, _) = mount_frame(&mut runtime, store, frame.clone(), [128.0, 128.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    runtime
        .with_scene3d_mut(surface, |scene, _gpu| {
            assert!(scene.mesh.lighting_env_buffer_bytes() > 0);
            scene.mesh.clear_lighting_env();
            assert_eq!(scene.mesh.lighting_env_buffer_bytes(), 0);
        })
        .unwrap();

    for round in 0..20 {
        let size = if round % 2 == 0 {
            [128.0, 128.0]
        } else {
            [160.0, 96.0]
        };
        runtime.resize_surface(surface, size).unwrap();
        let active = if round % 4 == 0 { None } else { Some(frame.clone()) };
        runtime
            .with_scene3d_mut(surface, |scene, gpu| {
                scene.mesh.set_lighting_env_frame(gpu, active).unwrap();
            })
            .unwrap();
        runtime.frame(None, &Default::default()).unwrap();
    }
}

#[test]
fn v_directional_shadow_and_stylized_cel_rim() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let cube = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 1.4,
        height: 1.4,
        depth: 1.4,
    }))
    .unwrap();
    let ground = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Plane {
        width: 12.0,
        height: 12.0,
        width_segments: 1,
        height_segments: 1,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let cube_name = store.get_or_upload_scene(runtime.gpu(), &cube, 0).unwrap().0;
    let ground_name = store.get_or_upload_scene(runtime.gpu(), &ground, 0).unwrap().0;
    let cube_key = (cube.source_sha256.clone(), cube_name);
    let ground_key = (ground.source_sha256.clone(), ground_name);

    let eye = Vec3::new(0.0, 5.5, 7.5);
    let vp = perspective_vp(eye, Vec3::ZERO, 50.0, 1.0);
    let sun = DirLightDef::admit([0.5, 0.85, 0.25], [1.0, 0.98, 0.92], 1.8).unwrap();
    let blocker = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(1.5, 1.2, 0.75)),
        [0.85, 0.25, 0.25, 1.0],
        0.1,
        0.4,
        [0.0; 3],
    )
    .unwrap();
    let floor_item = InstancedLitItem::admit(
        Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2),
        [0.85, 0.85, 0.85, 1.0],
        0.0,
        0.8,
        [0.0; 3],
    )
    .unwrap();

    let make_frame = |shadow: Option<DirectionalShadowDef>, cel: f32| {
        LightingEnvFrame::admit(
            eye,
            Some(vp),
            None,
            vec![sun],
            Vec::new(),
            Vec::new(),
            None,
            None,
            None,
            vec![
                InstancedLitBatch::admit(ground_key.clone(), vec![floor_item]).unwrap(),
                InstancedLitBatch::admit(cube_key.clone(), vec![blocker]).unwrap(),
            ],
        )
        .unwrap()
        .with_directional_shadow(shadow)
        .with_stylized_cel_rim(cel)
    };

    let (surface, _view) = mount_frame(&mut runtime, store, make_frame(None, 0.0), [128.0, 128.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    let center_lit = runtime.probe_pixels(surface, &[[64.0, 64.0]]).unwrap()[0];

    let sh_def = DirectionalShadowDef::admit(Vec3::ZERO, 12.0, 0.0015, 0.85).unwrap();
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(make_frame(Some(sh_def), 0.6))).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let center_dark = runtime.probe_pixels(surface, &[[64.0, 64.0]]).unwrap()[0];
    let stats = runtime
        .with_scene3d_mut(surface, |scene, _| scene.mesh.last_render_stats())
        .unwrap()
        .unwrap();
    assert!(stats.shadow_enabled, "expected directional shadow pass to be active");
    assert!(
        center_dark[0] < center_lit[0] - 15 && center_dark[1] < center_lit[1] - 15,
        "expected blocker cube to cast a shadow onto floor center: lit={center_lit:?}, dark={center_dark:?}"
    );
}
