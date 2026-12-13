use agp::core::composition::SurfaceId;
use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::lighting_env::{
    BlendMode, DirLightDef, DirectionalShadowDef, EnvLightDef, HemisphereLightDef,
    InstancedLitBatch, InstancedLitItem, LightingEnvFrame, MaterialImage, MaterialMaps,
};
use agp::render3d::postfx::PostFxDef;
use agp::render3d::{
    generate_primitive, Camera3d, MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec,
    Projection,
};
use agp::renderer::device::GpuDevice;
use agp::renderer::target::OffscreenTarget;
use glam::{Mat4, Vec3};

const CLEAR_BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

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

fn mount_frame(
    runtime: &mut SurfaceRuntime,
    store: MeshStore,
    frame: LightingEnvFrame,
    size: [f32; 2],
    view_proj: Mat4,
) -> SurfaceId {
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
    let _view = runtime.add_view(surface, true).unwrap();
    surface
}

fn avg_luma(pixels: &[[u8; 4]]) -> f32 {
    let sum: f32 = pixels
        .iter()
        .map(|px| 0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2]))
        .sum();
    sum / pixels.len().max(1) as f32
}

#[test]
fn plan230_aomap_in_orm_r_darkens_ambient_cavities() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();

    let plane = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Plane {
        width: 4.0,
        height: 4.0,
        width_segments: 1,
        height_segments: 1,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_name = store
        .get_or_upload_scene_with_uv(runtime.gpu(), &plane, 0)
        .unwrap()
        .0;
    let key = (plane.source_sha256, mesh_name);

    let size = 32u32;
    let alb = vec![220u8; (size * size * 4) as usize];
    let mut orm = Vec::with_capacity((size * size * 4) as usize);
    for _ in 0..(size * size) {
        orm.extend_from_slice(&[28u8, 200u8, 0u8, 255u8]);
    }
    let albedo = MaterialImage::admit(size, size, alb, true).unwrap();
    let mr_img = MaterialImage::admit(size, size, orm, false).unwrap();

    let maps_no_ao = MaterialMaps {
        albedo: Some(albedo.clone()),
        roughness: Some(mr_img.clone()),
        metallic: Some(mr_img.clone()),
        ao_in_roughness_r: false,
        ..Default::default()
    };
    let maps_with_ao = MaterialMaps {
        albedo: Some(albedo),
        roughness: Some(mr_img.clone()),
        metallic: Some(mr_img),
        ao_in_roughness_r: true,
        ..Default::default()
    };

    let eye = Vec3::new(0.0, 2.2, 0.01);
    let vp = perspective_vp(eye, Vec3::ZERO, 45.0, 1.0);
    let model = Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let item = InstancedLitItem::admit(model, [1.0; 4], 0.0, 0.85, [0.0; 3]).unwrap();
    let hemi = HemisphereLightDef::admit([0.85, 0.88, 0.92], [0.4, 0.4, 0.4], 1.2).unwrap();
    let env = EnvLightDef::admit("sky", 0.65, [0.7, 0.8, 0.9], [0.6, 0.6, 0.6], [0.2, 0.2, 0.2]).unwrap();
    let pf = PostFxDef::admit("aces", 1.0, false, 1.5, 0.0, 0.5).unwrap();

    let frame_no_ao = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(hemi),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        Some(env),
        None,
        vec![InstancedLitBatch::admit(key.clone(), vec![item])
            .unwrap()
            .with_material(false, BlendMode::Opaque, maps_no_ao)],
    )
    .unwrap()
    .with_postfx(Some(pf));

    let frame_with_ao = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(hemi),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        Some(env),
        None,
        vec![InstancedLitBatch::admit(key, vec![item])
            .unwrap()
            .with_material(false, BlendMode::Opaque, maps_with_ao)],
    )
    .unwrap()
    .with_postfx(Some(pf));

    let surface = mount_frame(&mut runtime, store, frame_no_ao, [64.0, 64.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    let probes = vec![[32.5, 32.5], [24.5, 32.5], [40.5, 32.5]];
    let luma_no_ao = avg_luma(&runtime.probe_pixels(surface, &probes).unwrap());

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(frame_with_ao)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let luma_with_ao = avg_luma(&runtime.probe_pixels(surface, &probes).unwrap());

    assert!(
        luma_with_ao < luma_no_ao * 0.45,
        "expected aoMap ORM.r=28/255 to strongly darken ambient cavities: no_ao={luma_no_ao:.1}, with_ao={luma_with_ao:.1}"
    );
}

#[test]
fn plan230_triplanar_and_uv_scale_tile_cleanly_on_gpu() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();

    let cube = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 8.0,
        height: 1.0,
        depth: 8.0,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_name = store
        .get_or_upload_scene_with_uv(runtime.gpu(), &cube, 0)
        .unwrap()
        .0;
    let key = (cube.source_sha256, mesh_name);

    let size = 64u32;
    let mut alb = Vec::with_capacity((size * size * 4) as usize);
    let mut nrm = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let half_stripe = (x < size / 2) ^ (y < size / 2);
            let c = if half_stripe { 235u8 } else { 30u8 };
            alb.extend_from_slice(&[c, c, c, 255]);
            nrm.extend_from_slice(&[if x < size / 2 { 158 } else { 98 }, 128, 240, 255]);
        }
    }
    let maps = MaterialMaps {
        albedo: Some(MaterialImage::admit(size, size, alb, true).unwrap()),
        normal: Some(MaterialImage::admit(size, size, nrm, false).unwrap()),
        ..Default::default()
    };

    let eye = Vec3::new(0.0, 6.0, 0.1);
    let vp = perspective_vp(eye, Vec3::ZERO, 50.0, 1.0);
    let sun = DirLightDef::admit([0.3, 0.9, 0.2], [1.0, 0.98, 0.95], 1.6).unwrap();
    let item_std = InstancedLitItem::admit(Mat4::IDENTITY, [1.0; 4], 0.0, 0.7, [0.0; 3]).unwrap();
    let item_tri = item_std.with_triplanar_scale(0.5).unwrap();
    let item_uv4 = item_std.with_uv_scale([4.0, 4.0]).unwrap();
    let pf = PostFxDef::admit("aces", 1.0, false, 1.5, 0.0, 0.5).unwrap();

    let make_frame = |item: InstancedLitItem| {
        LightingEnvFrame::admit(
            eye,
            Some(vp),
            Some(HemisphereLightDef::admit([0.7, 0.75, 0.85], [0.3, 0.3, 0.3], 0.8).unwrap()),
            vec![sun],
            Vec::new(),
            Vec::new(),
            None,
            None,
            None,
            vec![InstancedLitBatch::admit(key.clone(), vec![item])
                .unwrap()
                .with_material(false, BlendMode::Opaque, maps.clone())],
        )
        .unwrap()
        .with_postfx(Some(pf))
    };

    let surface = mount_frame(&mut runtime, store, make_frame(item_std), [96.0, 96.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    let d_std = runtime.capture(surface, "p230_std").unwrap().0;

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(make_frame(item_tri))).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let d_tri = runtime.capture(surface, "p230_tri").unwrap().0;

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(make_frame(item_uv4))).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let d_uv4 = runtime.capture(surface, "p230_uv4").unwrap().0;

    assert_ne!(d_std, d_tri, "triplanar mapping must produce distinct tiled output");
    assert_ne!(d_std, d_uv4, "uv_scale [4,4] must differ from [1,1]");
}

#[test]
fn plan230_view_vp_projects_view_space_independently() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();

    let bx = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 0.4,
        height: 0.4,
        depth: 0.4,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_name = store.get_or_upload_scene(runtime.gpu(), &bx, 0).unwrap().0;
    let key = (bx.source_sha256, mesh_name);

    let eye = Vec3::new(0.0, 0.0, 2.0);
    let target = Vec3::ZERO;
    let vp_world = perspective_vp(eye, target, 90.0, 1.0);
    let vp_view_narrow = perspective_vp(eye, target, 35.0, 1.0);
    // Offset box horizontally so narrower FOV expands its screen footprint toward center-left
    let item = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(0.55, 0.0, 0.5)),
        [0.9, 0.7, 0.3, 1.0],
        0.1,
        0.5,
        [0.1; 3],
    )
    .unwrap();
    let hemi = HemisphereLightDef::admit([0.9, 0.9, 0.95], [0.4, 0.4, 0.4], 1.2).unwrap();

    let batch = InstancedLitBatch::admit(key, vec![item])
        .unwrap()
        .with_view_space(true);

    let frame_a = LightingEnvFrame::admit(
        eye,
        Some(vp_world),
        Some(hemi),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![batch.clone()],
    )
    .unwrap();

    let frame_b = LightingEnvFrame::admit(
        eye,
        Some(vp_world),
        Some(hemi),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![batch],
    )
    .unwrap()
    .with_view_vp(Some(vp_view_narrow));

    let surface = mount_frame(&mut runtime, store, frame_a, [96.0, 96.0], vp_world);
    runtime.frame(None, &Default::default()).unwrap();
    let d_a = runtime.capture(surface, "p230_view_a").unwrap().0;

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(frame_b)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let d_b = runtime.capture(surface, "p230_view_b").unwrap().0;

    assert_ne!(d_a, d_b, "view_vp override must re-project view_space items at dedicated FOV");
}

#[test]
fn plan230_vogel_directional_shadow_casts_with_positive_y_sun() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();

    let ground_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 14.0,
        height: 0.4,
        depth: 14.0,
    }))
    .unwrap();
    let blocker_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 2.0,
        height: 3.0,
        depth: 2.0,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let g_name = store.get_or_upload_scene(runtime.gpu(), &ground_model, 0).unwrap().0;
    let b_name = store.get_or_upload_scene(runtime.gpu(), &blocker_model, 0).unwrap().0;
    let g_key = (ground_model.source_sha256, g_name);
    let b_key = (blocker_model.source_sha256, b_name);

    let eye = Vec3::new(0.0, 8.5, 9.5);
    let vp = perspective_vp(eye, Vec3::ZERO, 45.0, 1.0);
    // Positive-Y sun from sky (+X, +Y, +Z) casts shadow toward (-X, 0, -Z)
    let sun = DirLightDef::admit([0.45, 0.78, 0.32], [1.0, 0.94, 0.84], 3.2).unwrap();
    let hemi = HemisphereLightDef::admit([0.4, 0.55, 0.8], [0.2, 0.15, 0.1], 0.25).unwrap();
    let ground_item = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(0.0, -0.2, 0.0)),
        [0.85, 0.80, 0.70, 1.0],
        0.0,
        0.8,
        [0.0; 3],
    )
    .unwrap();
    let blocker_item = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(1.2, 1.5, 0.8)),
        [0.5, 0.5, 0.5, 1.0],
        0.0,
        0.7,
        [0.0; 3],
    )
    .unwrap();

    let batches = vec![
        InstancedLitBatch::admit(g_key, vec![ground_item]).unwrap(),
        InstancedLitBatch::admit(b_key, vec![blocker_item]).unwrap(),
    ];
    let frame_lit = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(hemi),
        vec![sun],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        batches,
    )
    .unwrap()
    .with_directional_shadow(Some(
        DirectionalShadowDef::admit(Vec3::ZERO, 16.0, 0.0009, 0.92).unwrap(),
    ));

    let surface = mount_frame(&mut runtime, store, frame_lit, [128.0, 128.0], vp);
    runtime.frame(None, &Default::default()).unwrap();

    // Sample sunlit floor vs shadowed floor behind blocker
    let sunlit = avg_luma(&runtime.probe_pixels(surface, &[[96.5, 86.5], [100.5, 86.5]]).unwrap());
    let shadowed = avg_luma(&runtime.probe_pixels(surface, &[[54.5, 62.5], [58.5, 62.5]]).unwrap());
    assert!(
        sunlit > shadowed * 1.4,
        "expected strong positive-Y sun vs Vogel shadow contrast: sunlit={sunlit:.1}, shadowed={shadowed:.1}"
    );
}
