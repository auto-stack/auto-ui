use agp::core::composition::SurfaceId;
use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::lighting_env::{
    BlendMode, DirLightDef, HemisphereLightDef, InstancedLitBatch, InstancedLitItem,
    LightingEnvFrame, MaterialImage, MaterialMaps,
};
use agp::render3d::postfx::PostFxDef;
use agp::render3d::{
    generate_primitive, Camera3d, MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec, Projection,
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

fn luma(px: [u8; 4]) -> f32 {
    0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2])
}

#[test]
fn pbr_texture_mipmaps_reduce_high_frequency_aliasing_at_distance() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();

    let plane = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Plane {
        width: 8.0,
        height: 8.0,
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

    // 256x256 high-contrast 1px checkerboard albedo + normal map.
    // At 12m distance across an 8m quad on a 128px surface (~0.08m/px vs 0.031m/texel),
    // GPU texture sampling triggers Mip 1..2 + anisotropic filtering.
    let size = 256u32;
    let mut checker = Vec::with_capacity((size * size * 4) as usize);
    let mut ripple_nrm = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let v = if ((x + y) & 1) == 0 { 235u8 } else { 35u8 };
            checker.extend_from_slice(&[v, v, v, 255]);
            let nx = if (x & 1) == 0 { 168u8 } else { 88u8 };
            ripple_nrm.extend_from_slice(&[nx, 128, 232, 255]);
        }
    }
    let albedo = MaterialImage::admit(size, size, checker, true).unwrap();
    let normal = MaterialImage::admit(size, size, ripple_nrm, false).unwrap();
    let maps = MaterialMaps {
        albedo: Some(albedo),
        normal: Some(normal),
        ..MaterialMaps::default()
    };

    // Lay plane flat on XZ (rotate Plane's +Z normal to +Y) facing camera squarely inside center ROI.
    let model = Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let item = InstancedLitItem::admit(model, [1.0, 1.0, 1.0, 1.0], 0.0, 0.65, [0.0; 3]).unwrap();

    let eye_a = Vec3::new(0.0, 3.0, 11.5);
    let target_a = Vec3::new(0.0, 0.0, 0.0);
    let vp_a = perspective_vp(eye_a, target_a, 45.0, 1.0);

    let eye_b = Vec3::new(0.04, 3.0, 11.54);
    let target_b = Vec3::new(0.04, 0.0, 0.0);
    let vp_b = perspective_vp(eye_b, target_b, 45.0, 1.0);

    let sun = DirLightDef::admit([0.3, 0.9, 0.4], [1.0, 0.98, 0.95], 1.8).unwrap();
    let hemi = HemisphereLightDef::admit([0.7, 0.75, 0.85], [0.3, 0.3, 0.3], 0.9).unwrap();

    let frame_a = LightingEnvFrame::admit(
        eye_a,
        Some(vp_a),
        Some(hemi),
        vec![sun],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key.clone(), vec![item.clone()])
            .unwrap()
            .with_material(false, BlendMode::Opaque, maps.clone())],
    )
    .unwrap();

    let frame_b = LightingEnvFrame::admit(
        eye_b,
        Some(vp_b),
        Some(hemi),
        vec![sun],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key, vec![item])
            .unwrap()
            .with_material(false, BlendMode::Opaque, maps)],
    )
    .unwrap();

    let surface = mount_frame(&mut runtime, store, frame_a, [128.0, 128.0], vp_a);
    runtime.frame(None, &Default::default()).unwrap();

    let mut distant_probes = Vec::new();
    for y in 56..72 {
        for x in 52..76 {
            if (x + y) % 2 == 0 {
                distant_probes.push([x as f32 + 0.5, y as f32 + 0.5]);
            }
        }
    }
    let px_a = runtime.probe_pixels(surface, &distant_probes).unwrap();

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(frame_b)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let px_b = runtime.probe_pixels(surface, &distant_probes).unwrap();

    // With full mipmaps + 8x anisotropy, a grazing checkerboard integrates toward mid-grey smoothly
    // rather than sparkling black/white on sub-pixel camera jitter.
    let avg_a = px_a.iter().map(|p| luma(*p)).sum::<f32>() / px_a.len() as f32;
    let avg_b = px_b.iter().map(|p| luma(*p)).sum::<f32>() / px_b.len() as f32;
    assert!(
        avg_a > 60.0,
        "center probes should hit lit plane, got avg_a={avg_a:.2}"
    );
    assert!(
        (avg_a - avg_b).abs() < 4.5,
        "mipmapped + anisotropic distant checkerboard should remain temporally stable across sub-pixel jitter: avg_a={avg_a:.2}, avg_b={avg_b:.2}"
    );
    let min_l = px_a.iter().map(|p| luma(*p)).fold(f32::MAX, f32::min);
    let max_l = px_a.iter().map(|p| luma(*p)).fold(0.0f32, f32::max);
    let max_span_a = max_l - min_l;
    assert!(
        max_span_a < 70.0,
        "distant checkerboard should filter cleanly into midtones without harsh binary aliasing: min={min_l:.2}, max={max_l:.2}, span={max_span_a:.2}"
    );
}

#[test]
fn normal_map_mip_chain_and_npot_textures_render_cleanly() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();

    let box_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 2.0,
        height: 2.0,
        depth: 0.4,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_name = store
        .get_or_upload_scene_with_uv(runtime.gpu(), &box_model, 0)
        .unwrap()
        .0;
    let key = (box_model.source_sha256, mesh_name);

    // Deliberately use a non-power-of-two size (96x96) to verify mip chain handles odd transitions (96->48->24->12->6->3->1).
    let size = 96u32;
    let mut alb = Vec::with_capacity((size * size * 4) as usize);
    let mut nrm = Vec::with_capacity((size * size * 4) as usize);
    let mut mr = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            alb.extend_from_slice(&[200, 175, 140, 255]);
            let tilt = ((x as f32 * 0.25).sin() * 28.0) as i32;
            nrm.extend_from_slice(&[
                (128 + tilt).clamp(0, 255) as u8,
                (128 - tilt / 2).clamp(0, 255) as u8,
                245,
                255,
            ]);
            let rgh = if (x + y) % 2 == 0 { 160 } else { 90 };
            mr.extend_from_slice(&[0, rgh, 25, 255]);
        }
    }
    let maps = MaterialMaps {
        albedo: Some(MaterialImage::admit(size, size, alb, true).unwrap()),
        normal: Some(MaterialImage::admit(size, size, nrm, false).unwrap()),
        roughness: Some(MaterialImage::admit(size, size, mr.clone(), false).unwrap()),
        metallic: Some(MaterialImage::admit(size, size, mr, false).unwrap()),
        emissive: None,
        ..Default::default()
    };

    let eye = Vec3::new(0.0, 0.2, 4.0);
    let vp = perspective_vp(eye, Vec3::ZERO, 45.0, 1.0);
    let sun = DirLightDef::admit([0.35, 0.85, 0.45], [1.0, 0.96, 0.90], 1.7).unwrap();
    let pf = PostFxDef::admit("aces", 1.0, false, 1.5, 0.0, 0.5).unwrap();

    let frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        vec![sun],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(
            key,
            vec![InstancedLitItem::admit(Mat4::IDENTITY, [1.0; 4], 1.0, 1.0, [0.0; 3]).unwrap()],
        )
        .unwrap()
        .with_material(false, BlendMode::Opaque, maps)],
    )
    .unwrap()
    .with_postfx(Some(pf));

    let surface = mount_frame(&mut runtime, store, frame, [128.0, 128.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    let center = runtime.probe_pixels(surface, &[[64.5, 64.5], [48.5, 64.5], [80.5, 64.5]]).unwrap();
    for p in center {
        assert!(p[0] > 40 && p[1] > 30, "NPOT mipmapped PBR cube must render lit surface cleanly: {p:?}");
    }
}

#[test]
fn plan227_material_image_clone_is_zero_copy_arc() {
    let img = MaterialImage::admit(4, 4, vec![128; 4 * 4 * 4], true).unwrap();
    let cloned = img.clone();
    assert!(std::sync::Arc::ptr_eq(&img.rgba, &cloned.rgba));
}
