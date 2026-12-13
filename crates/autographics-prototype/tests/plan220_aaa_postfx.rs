use agp::core::composition::SurfaceId;
use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::lighting_env::{
    DirLightDef, HemisphereLightDef, InstancedLitBatch, InstancedLitItem, LightingEnvFrame,
};
use agp::render3d::postfx::{PostFxCinematicDef, PostFxDef};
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

#[test]
fn v_bilateral_ssao_darkens_concave_corner_cleanly() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();

    let box_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 1.0,
        height: 1.0,
        depth: 1.0,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_name = store.get_or_upload_scene(runtime.gpu(), &box_model, 0).unwrap().0;
    let key = (box_model.source_sha256, mesh_name);

    let eye = Vec3::new(0.0, 1.8, 3.6);
    let target = Vec3::new(0.0, 0.15, -1.0);
    let vp = perspective_vp(eye, target, 45.0, 1.0);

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
    let wall_item = InstancedLitItem::admit(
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
        vec![InstancedLitBatch::admit(key, vec![floor_item, wall_item]).unwrap()],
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
    let mut probe_pts = Vec::new();
    for y in 40..120 {
        probe_pts.push([64.0, y as f32]);
    }
    let no_ao_col = runtime.probe_pixels(surface, &probe_pts).unwrap();

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene
                .mesh
                .set_lighting_env_frame(gpu, Some(base_frame.with_postfx(Some(post_ssao))))
                .unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let ssao_col = runtime.probe_pixels(surface, &probe_pts).unwrap();

    let mut max_darkening = 0i32;
    for (a, b) in no_ao_col.iter().zip(&ssao_col) {
        let diff = i32::from(a[0]) - i32::from(b[0]);
        if diff > max_darkening {
            max_darkening = diff;
        }
    }
    assert!(
        max_darkening >= 12,
        "half-res bilateral SSAO should darken wall-floor corner by >=12 levels, max_darkening={max_darkening}"
    );
}

#[test]
fn v_fxaa_smooths_diagonal_edge_without_washing_flat_fill() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();

    let cube = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 1.4,
        height: 1.4,
        depth: 0.4,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_name = store.get_or_upload_scene(runtime.gpu(), &cube, 0).unwrap().0;
    let key = (cube.source_sha256, mesh_name);

    let eye = Vec3::new(0.0, 0.0, 3.8);
    let vp = perspective_vp(eye, Vec3::ZERO, 45.0, 1.0);
    let item = InstancedLitItem::admit(
        Mat4::from_rotation_z(0.55),
        [0.0, 0.0, 0.0, 1.0],
        0.0,
        0.8,
        [2.5, 2.5, 2.5],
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
        vec![InstancedLitBatch::admit(key, vec![item]).unwrap()],
    )
    .unwrap();

    let post_raw = PostFxDef::admit("none", 1.0, false, 1.0, 0.0, 0.5).unwrap();
    let post_fxaa = post_raw
        .with_cinematic(PostFxCinematicDef {
            fxaa_enabled: true,
            ..Default::default()
        })
        .unwrap();

    let surface = mount_frame(
        &mut runtime,
        store,
        base_frame.clone().with_postfx(Some(post_raw)),
        [128.0, 128.0],
        vp,
    );
    runtime.frame(None, &Default::default()).unwrap();

    let mut scan = Vec::new();
    for y in [42.0f32, 54.0, 74.0, 86.0] {
        for x in 18..110 {
            scan.push([x as f32, y]);
        }
    }
    scan.push([64.0, 64.0]); // interior
    scan.push([6.0, 6.0]);   // outer corner
    let raw_px = runtime.probe_pixels(surface, &scan).unwrap();

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene
                .mesh
                .set_lighting_env_frame(gpu, Some(base_frame.with_postfx(Some(post_fxaa))))
                .unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let fxaa_px = runtime.probe_pixels(surface, &scan).unwrap();

    let edge_len = scan.len() - 2;
    let count_mid = |pts: &[[u8; 4]]| {
        pts[..edge_len]
            .iter()
            .filter(|p| p[0] > 15 && p[0] < 240)
            .count()
    };
    let raw_mids = count_mid(&raw_px);
    let fxaa_mids = count_mid(&fxaa_px);
    assert!(
        fxaa_mids > raw_mids,
        "FXAA must generate intermediate anti-aliased edge transitions: raw={raw_mids}, fxaa={fxaa_mids}"
    );
    assert!(fxaa_px[edge_len][0] > 245, "interior fill must stay crisp: {:?}", fxaa_px[edge_len]);
    assert!(fxaa_px[edge_len + 1][0] < 5, "outer background must stay pure black: {:?}", fxaa_px[edge_len + 1]);
}

#[test]
fn v_cinematic_split_tone_vignette_and_dither_work() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();

    let wall = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 12.0,
        height: 12.0,
        depth: 0.4,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_name = store.get_or_upload_scene(runtime.gpu(), &wall, 0).unwrap().0;
    let key = (wall.source_sha256, mesh_name);

    let eye = Vec3::new(0.0, 0.0, 3.0);
    let vp = perspective_vp(eye, Vec3::ZERO, 45.0, 1.0);
    let dark_wall = InstancedLitItem::admit(
        Mat4::IDENTITY,
        [0.0, 0.0, 0.0, 1.0],
        0.0,
        0.9,
        [0.05, 0.05, 0.05],
    )
    .unwrap();
    let bright_panel = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(0.0, 0.0, 0.2)),
        [0.0, 0.0, 0.0, 1.0],
        0.0,
        0.9,
        [1.5, 1.5, 1.5],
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
        vec![InstancedLitBatch::admit(key.clone(), vec![dark_wall]).unwrap()],
    )
    .unwrap();

    let mut cin = PostFxCinematicDef::fps_tactical();
    cin.film_grain = 0.0; // keep probe deterministic while exercising split-tone, vignette, FXAA, sharpen, dither
    cin.ads_blur = 0.75; // exercise standalone ADS downsample path with bloom disabled
    let post = PostFxDef::admit("aces", 1.0, false, 1.0, 0.0, 0.5)
        .unwrap()
        .with_cinematic(cin)
        .unwrap();

    let surface = mount_frame(
        &mut runtime,
        store,
        base_frame.clone().with_postfx(Some(post)),
        [128.0, 128.0],
        vp,
    );
    runtime.frame(None, &Default::default()).unwrap();
    let pts = runtime
        .probe_pixels(surface, &[[64.0, 64.0], [4.0, 4.0]])
        .unwrap();
    let center = pts[0];
    let corner = pts[1];
    assert!(
        center[2] > center[0] + 6,
        "cool shadow tint on dark wall must favor blue over red: center={center:?}"
    );
    assert!(
        center[1] > corner[1] + 10,
        "vignette + ADS blur must visibly darken viewport corner vs center: center={center:?}, corner={corner:?}"
    );

    // Highlight check: bright neutral surface warms toward orange (red > blue)
    let bright_frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key, vec![bright_panel]).unwrap()],
    )
    .unwrap()
    .with_postfx(Some(post));
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(bright_frame)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let hi_center = runtime.probe_pixels(surface, &[[64.0, 64.0]]).unwrap()[0];
    assert!(
        hi_center[0] > hi_center[2] + 6,
        "warm highlight tint on bright wall must favor red over blue: hi_center={hi_center:?}"
    );
}

#[test]
fn v_passthrough_and_default_cinematic_preserve_legacy_output() {
    assert!(PostFxCinematicDef {
        contrast: f32::NAN,
        ..Default::default()
    }
    .admit()
    .is_err());
    assert!(PostFxCinematicDef {
        shadow_tint: [f32::INFINITY, 1.0, 1.0],
        ..Default::default()
    }
    .admit()
    .is_err());
    let clamped = PostFxCinematicDef {
        saturation: 9.0,
        vignette: -1.0,
        ..Default::default()
    }
    .admit()
    .unwrap();
    assert_eq!(clamped.saturation, 2.0);
    assert_eq!(clamped.vignette, 0.0);

    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let cube = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 1.5,
        height: 1.5,
        depth: 1.5,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_name = store.get_or_upload_scene(runtime.gpu(), &cube, 0).unwrap().0;
    let key = (cube.source_sha256, mesh_name);

    let eye = Vec3::new(0.0, 0.0, 4.0);
    let vp = perspective_vp(eye, Vec3::ZERO, 45.0, 1.0);
    let item = InstancedLitItem::admit(
        Mat4::IDENTITY,
        [0.0, 0.0, 0.0, 1.0],
        0.0,
        0.5,
        [1.2, 0.8, 0.4],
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
        vec![InstancedLitBatch::admit(key, vec![item]).unwrap()],
    )
    .unwrap();

    let p_legacy = PostFxDef::admit("aces", 1.1, true, 0.9, 0.6, 0.5).unwrap();
    let p_cin_default = p_legacy.with_cinematic(PostFxCinematicDef::default()).unwrap();
    assert_eq!(p_legacy, p_cin_default);

    let surface = mount_frame(
        &mut runtime,
        store,
        base_frame.with_postfx(Some(p_legacy)),
        [96.0, 96.0],
        vp,
    );
    runtime.frame(None, &Default::default()).unwrap();
    let px = runtime.probe_pixels(surface, &[[48.0, 48.0]]).unwrap()[0];
    assert!(px[0] > 180 && px[1] > 120 && px[2] > 60, "legacy output intact: {px:?}");
}
