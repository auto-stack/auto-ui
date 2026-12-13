use agp::core::composition::SurfaceId;
use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::lighting_env::{
    DirLightDef, EnvLightDef, HemisphereLightDef, InstancedLitBatch, InstancedLitItem,
    LightingEnvFrame, SkyDef,
};
use agp::render3d::postfx::PostFxDef;
use agp::render3d::{
    generate_primitive, Camera3d, MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec, Projection,
};
use agp::renderer::device::GpuDevice;
use agp::renderer::target::OffscreenTarget;
use glam::{Mat4, Quat, Vec3};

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

fn luma(px: [u8; 4]) -> f32 {
    0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2])
}

#[test]
fn pmrem_ibl_renders_metallic_reflections_and_preserves_legacy_off() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();

    let sphere = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Sphere {
        radius: 0.9,
        width_segments: 32,
        height_segments: 20,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_name = store.get_or_upload_scene(runtime.gpu(), &sphere, 0).unwrap().0;
    let key = (sphere.source_sha256, mesh_name);

    let eye = Vec3::new(0.0, 0.35, 3.0);
    let vp = perspective_vp(eye, Vec3::ZERO, 45.0, 1.0);
    let env = EnvLightDef::admit(
        "sky",
        1.15,
        [0.42, 0.62, 0.90],
        [0.80, 0.70, 0.56],
        [0.28, 0.22, 0.16],
    )
    .unwrap();
    let sky = SkyDef::admit([0.2, 0.45, 0.85], 4.0, 2.0, 0.005, 0.8, 0.6).unwrap();

    let make_frame = |roughness: f32, pmrem: bool| {
        let metal_ball = InstancedLitItem::admit(
            Mat4::IDENTITY,
            [0.92, 0.94, 0.98, 1.0],
            1.0,
            roughness,
            [0.0; 3],
        )
        .unwrap();
        LightingEnvFrame::admit(
            eye,
            Some(vp),
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Some(sky),
            Some(env),
            None,
            vec![InstancedLitBatch::admit(key.clone(), vec![metal_ball]).unwrap()],
        )
        .unwrap()
        .with_pmrem_ibl(pmrem)
    };

    let mut probes = Vec::new();
    for y in 40..88 {
        for x in 40..88 {
            if (x + y) % 4 == 0 {
                probes.push([x as f32 + 0.5, y as f32 + 0.5]);
            }
        }
    }

    let surface = mount_frame(
        &mut runtime,
        store,
        make_frame(0.08, false),
        [128.0, 128.0],
        vp,
    );
    runtime.frame(None, &Default::default()).unwrap();
    let legacy_smooth = runtime.probe_pixels(surface, &probes).unwrap();

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene
                .mesh
                .set_lighting_env_frame(gpu, Some(make_frame(0.08, true)))
                .unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let pmrem_smooth = runtime.probe_pixels(surface, &probes).unwrap();

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene
                .mesh
                .set_lighting_env_frame(gpu, Some(make_frame(0.85, true)))
                .unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let pmrem_rough = runtime.probe_pixels(surface, &probes).unwrap();

    let delta_legacy_vs_pmrem: i32 = legacy_smooth
        .iter()
        .zip(&pmrem_smooth)
        .map(|(a, b)| {
            (i32::from(a[0]) - i32::from(b[0])).abs()
                + (i32::from(a[1]) - i32::from(b[1])).abs()
                + (i32::from(a[2]) - i32::from(b[2])).abs()
        })
        .sum();
    assert!(
        delta_legacy_vs_pmrem > 500,
        "PMREM Split-Sum IBL must meaningfully alter metallic shading vs legacy analytical IBL, delta={delta_legacy_vs_pmrem}"
    );

    let lum_span = |samples: &[[u8; 4]]| -> f32 {
        let min_l = samples.iter().map(|p| luma(*p)).fold(f32::MAX, f32::min);
        let max_l = samples.iter().map(|p| luma(*p)).fold(0.0f32, f32::max);
        max_l - min_l
    };
    let smooth_span = lum_span(&pmrem_smooth);
    let rough_span = lum_span(&pmrem_rough);
    assert!(
        smooth_span > rough_span + 15.0,
        "low-roughness PMREM sphere should show sharper specular contrast than high-roughness sphere: smooth_span={smooth_span:.2}, rough_span={rough_span:.2}"
    );
}

#[test]
fn viewmodel_compressed_depth_never_clips_and_preserves_ssao() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();

    let cube = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 1.0,
        height: 1.0,
        depth: 1.0,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_name = store.get_or_upload_scene(runtime.gpu(), &cube, 0).unwrap().0;
    let key = (cube.source_sha256, mesh_name);

    let eye = Vec3::new(0.0, 1.8, 3.6);
    let target = Vec3::new(0.0, 0.15, -1.0);
    let vp = perspective_vp(eye, target, 45.0, 1.0);

    // Concave world corner (floor + back wall) + near blocking wall right in front of the weapon world Z.
    let floor_item = InstancedLitItem::admit(
        Mat4::from_scale_rotation_translation(
            Vec3::new(10.0, 0.4, 10.0),
            Quat::IDENTITY,
            Vec3::new(0.0, -0.2, -1.0),
        ),
        [0.82, 0.80, 0.76, 1.0],
        0.0,
        0.85,
        [0.0; 3],
    )
    .unwrap();
    let back_wall_item = InstancedLitItem::admit(
        Mat4::from_scale_rotation_translation(
            Vec3::new(6.0, 3.0, 0.8),
            Quat::IDENTITY,
            Vec3::new(0.0, 1.5, -1.4),
        ),
        [0.82, 0.80, 0.76, 1.0],
        0.0,
        0.85,
        [0.0; 3],
    )
    .unwrap();
    let near_wall_item = InstancedLitItem::admit(
        Mat4::from_scale_rotation_translation(
            Vec3::new(1.4, 1.4, 0.2),
            Quat::IDENTITY,
            Vec3::new(0.65, 1.45, 2.5),
        ),
        [0.20, 0.78, 0.28, 1.0],
        0.0,
        0.85,
        [0.0; 3],
    )
    .unwrap();
    // Place view_space box intentionally BEHIND near_wall_item in world Z (z=1.5 vs near_wall z=2.5).
    // With compressed [0.0, 0.02] depth range, view_space must win depth test cleanly.
    let vm_item = InstancedLitItem::admit(
        Mat4::from_scale_rotation_translation(
            Vec3::new(0.9, 0.9, 0.4),
            Quat::IDENTITY,
            Vec3::new(0.65, 1.45, 1.5),
        ),
        [0.92, 0.14, 0.14, 1.0],
        0.0,
        0.55,
        [0.0; 3],
    )
    .unwrap();

    let sun = DirLightDef::admit([0.25, 0.9, 0.45], [1.0, 0.98, 0.95], 1.8).unwrap();
    let hemi = HemisphereLightDef::admit([0.7, 0.75, 0.82], [0.42, 0.40, 0.38], 1.0).unwrap();

    let base_frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(hemi),
        vec![sun],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![
            InstancedLitBatch::admit(key.clone(), vec![floor_item, back_wall_item, near_wall_item])
                .unwrap(),
            InstancedLitBatch::admit(key, vec![vm_item])
                .unwrap()
                .with_view_space(true),
        ],
    )
    .unwrap();

    let post_no_ao = PostFxDef::admit("aces", 1.0, false, 1.0, 0.0, 0.5).unwrap();
    let post_ssao = post_no_ao
        .with_ssao_dof(true, 1.4, 2.4, false, 10.0, 6.0, 2.5)
        .unwrap();

    let surface = mount_frame(
        &mut runtime,
        store,
        base_frame.clone().with_postfx(Some(post_no_ao)),
        [128.0, 128.0],
        vp,
    );
    runtime.frame(None, &Default::default()).unwrap();

    let mut corner_probes = Vec::new();
    for y in 40..115 {
        corner_probes.push([28.0, y as f32]);
    }
    let no_ao_corner = runtime.probe_pixels(surface, &corner_probes).unwrap();

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene
                .mesh
                .set_lighting_env_frame(gpu, Some(base_frame.with_postfx(Some(post_ssao))))
                .unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();

    let ssao_corner = runtime.probe_pixels(surface, &corner_probes).unwrap();
    let max_darkening = no_ao_corner
        .iter()
        .zip(&ssao_corner)
        .map(|(a, b)| i32::from(a[0]) - i32::from(b[0]))
        .max()
        .unwrap_or(0);
    assert!(
        max_darkening >= 10,
        "LoadOp::Load on view_space pass must preserve world depth for SSAO corner darkening, max_darkening={max_darkening}"
    );

    // Search upper-right quadrant where both near_wall_item and vm_item project.
    let mut vm_probes = Vec::new();
    for y in 8..60 {
        for x in 76..120 {
            if (x + y) % 3 == 0 {
                vm_probes.push([x as f32 + 0.5, y as f32 + 0.5]);
            }
        }
    }
    let vm_pixels = runtime.probe_pixels(surface, &vm_probes).unwrap();
    let red_vm_count = vm_pixels
        .iter()
        .filter(|p| p[0] > 120 && p[0] > p[1].saturating_add(45) && p[0] > p[2].saturating_add(45))
        .count();
    assert!(
        red_vm_count >= 12,
        "view_space mesh behind near wall in world Z must win compressed [0, 0.02] depth test without clipping, red_vm_count={red_vm_count}"
    );
}

#[test]
fn world_weathering_adds_spatial_variation_and_ground_grime_without_viewmodel_leak() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();

    let cube = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 1.0,
        height: 1.0,
        depth: 1.0,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_name = store.get_or_upload_scene(runtime.gpu(), &cube, 0).unwrap().0;
    let key = (cube.source_sha256, mesh_name);

    let eye = Vec3::new(0.0, 1.5, 4.2);
    let vp = perspective_vp(eye, Vec3::new(0.0, 1.4, 0.0), 45.0, 1.0);

    let world_wall = InstancedLitItem::admit(
        Mat4::from_scale_rotation_translation(
            Vec3::new(5.0, 3.2, 0.4),
            Quat::IDENTITY,
            Vec3::new(0.0, 1.6, 0.0),
        ),
        [0.78, 0.72, 0.62, 1.0],
        0.0,
        0.75,
        [0.0; 3],
    )
    .unwrap();
    let vm_block = InstancedLitItem::admit(
        Mat4::from_scale_rotation_translation(
            Vec3::new(0.7, 0.7, 0.3),
            Quat::IDENTITY,
            Vec3::new(1.15, 2.25, 0.2),
        ),
        [0.65, 0.68, 0.72, 1.0],
        0.0,
        0.55,
        [0.0; 3],
    )
    .unwrap();

    let sun = DirLightDef::admit([0.0, 0.2, 1.0], [1.0, 0.98, 0.95], 1.6).unwrap();
    let hemi = HemisphereLightDef::admit([0.65, 0.65, 0.65], [0.65, 0.65, 0.65], 0.9).unwrap();
    let post = PostFxDef::admit("none", 1.0, false, 1.0, 0.0, 0.5).unwrap();

    let base_frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(hemi),
        vec![sun],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![
            InstancedLitBatch::admit(key.clone(), vec![world_wall]).unwrap(),
            InstancedLitBatch::admit(key, vec![vm_block])
                .unwrap()
                .with_view_space(true),
        ],
    )
    .unwrap()
    .with_postfx(Some(post));

    // Mid-wall horizontal strip, bottom ground-contact strip, and top-right view_space region.
    let mid_probes: Vec<[f32; 2]> = (16..96).map(|x| [x as f32 + 0.5, 48.5]).collect();
    let low_probes: Vec<[f32; 2]> = (16..96).map(|x| [x as f32 + 0.5, 108.5]).collect();
    let vm_probes: Vec<[f32; 2]> = (101..109)
        .flat_map(|x| (26..34).map(move |y| [x as f32 + 0.5, y as f32 + 0.5]))
        .collect();

    let surface = mount_frame(
        &mut runtime,
        store,
        base_frame.clone().with_world_weathering(0.0),
        [128.0, 128.0],
        vp,
    );
    runtime.frame(None, &Default::default()).unwrap();
    let mid_clean = runtime.probe_pixels(surface, &mid_probes).unwrap();
    let low_clean = runtime.probe_pixels(surface, &low_probes).unwrap();
    let vm_clean = runtime.probe_pixels(surface, &vm_probes).unwrap();

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene
                .mesh
                .set_lighting_env_frame(gpu, Some(base_frame.with_world_weathering(0.65)))
                .unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let mid_weathered = runtime.probe_pixels(surface, &mid_probes).unwrap();
    let low_weathered = runtime.probe_pixels(surface, &low_probes).unwrap();
    let vm_weathered = runtime.probe_pixels(surface, &vm_probes).unwrap();

    let avg_luma = |samples: &[[u8; 4]]| -> f32 {
        samples.iter().map(|p| luma(*p)).sum::<f32>() / samples.len() as f32
    };
    let span_luma = |samples: &[[u8; 4]]| -> f32 {
        let min_l = samples.iter().map(|p| luma(*p)).fold(f32::MAX, f32::min);
        let max_l = samples.iter().map(|p| luma(*p)).fold(0.0f32, f32::max);
        max_l - min_l
    };

    assert!(
        span_luma(&mid_weathered) > span_luma(&mid_clean) + 2.0,
        "world weathering should add spatial mottling/grain variance across world wall: clean={:.2}, weathered={:.2}",
        span_luma(&mid_clean),
        span_luma(&mid_weathered)
    );
    let clean_drop = avg_luma(&mid_clean) - avg_luma(&low_clean);
    let weathered_drop = avg_luma(&mid_weathered) - avg_luma(&low_weathered);
    assert!(
        weathered_drop > clean_drop + 10.0,
        "ground-contact grime should darken y~0 row more than unweathered wall: clean_drop={clean_drop:.2}, weathered_drop={weathered_drop:.2}"
    );
    let vm_max_diff = vm_clean
        .iter()
        .zip(&vm_weathered)
        .map(|(a, b)| {
            (i32::from(a[0]) - i32::from(b[0]))
                .abs()
                .max((i32::from(a[1]) - i32::from(b[1])).abs())
                .max((i32::from(a[2]) - i32::from(b[2])).abs())
        })
        .max()
        .unwrap_or(0);
    assert_eq!(
        vm_max_diff, 0,
        "view_space viewmodel geometry must not receive world-space weathering/grime"
    );
}
