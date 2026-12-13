use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::lighting_env::{
    HemisphereLightDef, InstancedLitBatch, InstancedLitItem, LightingEnvFrame,
};
use agp::render3d::splat_loader::{
    generate_procedural_cloud, parse_ply_bytes, parse_splat_bytes, parse_spz_bytes,
};
use agp::render3d::{
    generate_primitive, Camera3d, MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec,
    Projection, SplatPreset, SplatSortMode, SplatSpec, MAX_SPLATS,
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

fn decode_rgba(png: &[u8]) -> (u32, u32, Vec<u8>) {
    let img = image::load_from_memory(png).expect("valid png capture").to_rgba8();
    let (w, h) = img.dimensions();
    (w, h, img.into_raw())
}

fn diff_stats(a_png: &[u8], b_png: &[u8]) -> (usize, u8) {
    let (_, _, a) = decode_rgba(a_png);
    let (_, _, b) = decode_rgba(b_png);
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

#[test]
fn plan189_parses_splat_ply_spz_and_rejects_invalid() {
    // 1. `.splat` 32-byte record
    let mut splat_buf = Vec::new();
    for i in 0..2u8 {
        splat_buf.extend_from_slice(&(i as f32).to_le_bytes());
        splat_buf.extend_from_slice(&0.5f32.to_le_bytes());
        splat_buf.extend_from_slice(&(-0.25f32).to_le_bytes());
        splat_buf.extend_from_slice(&0.05f32.to_le_bytes());
        splat_buf.extend_from_slice(&0.04f32.to_le_bytes());
        splat_buf.extend_from_slice(&0.03f32.to_le_bytes());
        splat_buf.extend_from_slice(&[220, 120, 60, 200]);
        splat_buf.extend_from_slice(&[255, 128, 128, 128]);
    }
    let parsed_splat = parse_splat_bytes(&splat_buf).expect("valid .splat");
    assert_eq!(parsed_splat.len(), 2);
    assert!((parsed_splat[1].pos_opacity[0] - 1.0).abs() < 1e-5);
    assert!(parse_splat_bytes(&splat_buf[..17]).is_err());

    // 2. `.ply` ASCII & binary_little_endian
    let ply_ascii = "\
ply
format ascii 1.0
element vertex 2
property float x
property float y
property float z
property float f_dc_0
property float f_dc_1
property float f_dc_2
property float opacity
property float scale_0
property float scale_1
property float scale_2
property float rot_0
property float rot_1
property float rot_2
property float rot_3
end_header
0.0 1.0 -0.5 1.2 -0.4 0.2 2.0 -2.5 -3.0 -3.2 1.0 0.0 0.0 0.0
1.5 2.0 0.5 -0.2 0.8 1.1 1.5 -2.0 -2.5 -2.5 0.707 0.0 0.707 0.0
";
    let parsed_ascii = parse_ply_bytes(ply_ascii.as_bytes()).expect("valid ASCII .ply");
    assert_eq!(parsed_ascii.len(), 2);
    assert!(parsed_ascii[0].pos_opacity[3] > 0.85);

    let mut ply_bin = b"\
ply
format binary_little_endian 1.0
element vertex 1
property float x
property float y
property float z
property float f_dc_0
property float f_dc_1
property float f_dc_2
property float opacity
end_header
"
    .to_vec();
    for val in [0.25f32, 0.5, 0.75, 0.9, 0.1, -0.3, 1.8] {
        ply_bin.extend_from_slice(&val.to_le_bytes());
    }
    let parsed_bin = parse_ply_bytes(&ply_bin).expect("valid binary .ply");
    assert_eq!(parsed_bin.len(), 1);
    assert!((parsed_bin[0].pos_opacity[1] - 0.5).abs() < 1e-5);
    assert!(parse_ply_bytes(&ply_bin[..ply_bin.len() - 4]).is_err());

    // 3. `.spz` raw NGSP
    let mut spz = Vec::new();
    spz.extend_from_slice(&0x5053_474eu32.to_le_bytes()); // NGSP
    spz.extend_from_slice(&2u32.to_le_bytes()); // version 2
    spz.extend_from_slice(&1u32.to_le_bytes()); // num_points = 1
    spz.push(0); // sh_degree
    spz.push(12); // fractional_bits
    spz.push(0); // flags
    spz.push(0); // reserved
    // pos i24 x 3 = (4096, 0, -4096) => (1.0, 0.0, -1.0)
    spz.extend_from_slice(&[0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF0, 0xFF]);
    spz.push(204); // alpha
    spz.extend_from_slice(&[180, 140, 100]); // color
    spz.extend_from_slice(&[120, 110, 100]); // scale
    spz.extend_from_slice(&[128, 128, 128]); // rot
    let parsed_spz = parse_spz_bytes(&spz).expect("valid NGSP .spz");
    assert_eq!(parsed_spz.len(), 1);
    assert!((parsed_spz[0].pos_opacity[0] - 1.0).abs() < 1e-3);
    assert!((parsed_spz[0].pos_opacity[2] + 1.0).abs() < 1e-3);
    assert!(parse_spz_bytes(b"BAD!000000000000").is_err());

    // Budget cap rejection
    assert!(generate_procedural_cloud(SplatPreset::Sculpture, (MAX_SPLATS + 1) as u32, 7).is_err());
}

#[test]
fn plan189_renders_32k_splats_with_radix_sort_and_parallax() {
    let gpu = GpuDevice::new().expect("headless gpu");
    let mut runtime = SurfaceRuntime::new(gpu).expect("runtime");
    let width = 320u32;
    let height = 240u32;
    let eye_a = Vec3::new(0.0, 1.8, 5.2);
    let eye_b = Vec3::new(3.8, 2.3, 3.6);
    let target = Vec3::new(0.0, 1.4, 0.0);
    let vp_a = perspective_vp(eye_a, target, width as f32 / height as f32);
    let vp_b = perspective_vp(eye_b, target, width as f32 / height as f32);

    let mesh = MeshPipeline::new_scene(runtime.gpu(), OffscreenTarget::FORMAT).unwrap();
    let store = MeshStore::default();
    let mut spec = SplatSpec {
        id: "hero_splat".into(),
        preset: SplatPreset::Sculpture,
        count: 32_768,
        splat_scale: 1.15,
        opacity_scale: 1.0,
        sort_mode: SplatSortMode::GpuRadix,
        depth_test: true,
        seed: 42,
        ..Default::default()
    };

    let mut frame_sorted = LightingEnvFrame::admit(
        eye_a,
        Some(vp_a),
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
    frame_sorted.set_splat_batches(vec![spec.clone()]);

    let mut mesh_mut = mesh;
    mesh_mut
        .set_lighting_env_frame(runtime.gpu(), Some(frame_sorted.clone()))
        .unwrap();

    let surface = runtime
        .add_surface(
            [width as f32, height as f32],
            SurfaceContent::Scene3d(Box::new(Scene3dContent {
                screen_overlay: None,
                text_overlay: None,
                hud_overlay: None,
                mesh: mesh_mut,
                store,
                instances: Vec::new(),
                sky: CLEAR_DARK,
                view_proj: vp_a,
            })),
        )
        .unwrap();
    runtime.add_view(surface, true).unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let png_sorted = runtime.capture(surface, "w34-sorted-a").unwrap().1;

    // Verify cloud uploaded and GPU Radix Sort ran
    runtime
        .with_scene3d_mut(surface, |scene, _| {
            assert_eq!(scene.mesh.splat_count("hero_splat"), 32_768);
            assert!(scene.mesh.splat_radix_dispatches("hero_splat") >= 1);
        })
        .unwrap();

    // Non-blank assertion against clear color
    let (_, _, rgba_sorted) = decode_rgba(&png_sorted);
    let lit_pixels = rgba_sorted
        .chunks_exact(4)
        .filter(|p| p[0] > 28 || p[1] > 28 || p[2] > 28)
        .count();
    assert!(
        lit_pixels > 2_500,
        "expected >=2500 splat-covered pixels, got {lit_pixels}"
    );

    // Toggle sort_mode = None and verify sort order visibly affects pixel composition
    spec.sort_mode = SplatSortMode::None;
    let mut frame_unsorted = frame_sorted.clone();
    frame_unsorted.set_splat_batches(vec![spec.clone()]);
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(frame_unsorted)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let png_unsorted = runtime.capture(surface, "w34-unsorted").unwrap().1;
    let (sort_diff, sort_max) = diff_stats(&png_sorted, &png_unsorted);
    assert!(
        sort_diff > 150 && sort_max > 15,
        "expected visible difference between gpu_radix and none sorting, got ({sort_diff}, {sort_max})"
    );

    // Camera orbit parallax
    spec.sort_mode = SplatSortMode::GpuRadix;
    let mut frame_b = LightingEnvFrame::admit(
        eye_b,
        Some(vp_b),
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
    frame_b.set_splat_batches(vec![spec]);
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.view_proj = vp_b;
            scene.mesh.set_lighting_env_frame(gpu, Some(frame_b)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let png_orbit = runtime.capture(surface, "w34-orbit-b").unwrap().1;
    let (cam_diff, _) = diff_stats(&png_sorted, &png_orbit);
    assert!(cam_diff > 2_000, "expected large parallax diff, got {cam_diff}");
}

#[test]
fn plan189_splats_share_depth_with_opaque_mesh_and_respect_depth_test() {
    let gpu = GpuDevice::new().expect("headless gpu");
    let mut runtime = SurfaceRuntime::new(gpu).expect("runtime");
    let width = 320u32;
    let height = 240u32;
    let eye = Vec3::new(0.0, 1.4, 5.0);
    let target = Vec3::new(0.0, 1.4, 0.0);
    let vp = perspective_vp(eye, target, width as f32 / height as f32);

    let mut mesh = MeshPipeline::new_scene(runtime.gpu(), OffscreenTarget::FORMAT).unwrap();
    let mut store = MeshStore::default();
    let box_mesh = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 1.6,
        height: 2.2,
        depth: 0.4,
    }))
    .unwrap();
    let (pillar_name, _) = store.get_or_upload_scene(runtime.gpu(), &box_mesh, 0).unwrap();

    // Bright red opaque pillar placed in FRONT (z = +2.2) of the splat cloud centered around z = 0.0
    let opaque_batch = InstancedLitBatch::admit(
        (box_mesh.source_sha256.clone(), pillar_name),
        vec![InstancedLitItem {
            model: Mat4::from_translation(Vec3::new(0.0, 1.4, 2.2)),
            color: [0.95, 0.08, 0.08, 1.0],
            metallic: 0.0,
            roughness: 0.5,
            normal_scale: 1.0,
            emissive: [0.35, 0.02, 0.02],
            ..Default::default()
        }],
    )
    .unwrap();

    let mut splat_spec = SplatSpec {
        id: "cloud".into(),
        preset: SplatPreset::Sculpture,
        count: 8_192,
        position: [0.0, 0.0, -0.5],
        splat_scale: 1.4,
        opacity_scale: 1.0,
        sort_mode: SplatSortMode::GpuRadix,
        depth_test: true,
        seed: 9,
        ..Default::default()
    };

    let build_frame = |s: SplatSpec| {
        let mut f = LightingEnvFrame::admit(
            eye,
            Some(vp),
            Some(HemisphereLightDef::admit([0.9, 0.9, 0.9], [0.4, 0.4, 0.4], 1.1).unwrap()),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            None,
            None,
            None,
            vec![opaque_batch.clone()],
        )
        .unwrap();
        f.set_splat_batches(vec![s]);
        f
    };

    mesh.set_lighting_env_frame(runtime.gpu(), Some(build_frame(splat_spec.clone())))
        .unwrap();
    let surface = runtime
        .add_surface(
            [width as f32, height as f32],
            SurfaceContent::Scene3d(Box::new(Scene3dContent {
                screen_overlay: None,
                text_overlay: None,
                hud_overlay: None,
                mesh,
                store,
                instances: Vec::new(),
                sky: CLEAR_DARK,
                view_proj: vp,
            })),
        )
        .unwrap();
    runtime.add_view(surface, true).unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let png_depth_on = runtime.capture(surface, "w34-depth-on").unwrap().1;

    // Sample center pixel (directly on opaque red pillar in front of splat cloud)
    let (w, h, rgba_on) = decode_rgba(&png_depth_on);
    let idx = ((h / 2) * w + (w / 2)) as usize * 4;
    let center_on = &rgba_on[idx..idx + 4];
    assert!(
        center_on[0] > 140 && center_on[1] < 80 && center_on[2] < 80,
        "expected opaque red pillar at center with depth_test=true, got {center_on:?}"
    );

    // Now disable depth_test: splats behind z=+2.2 draw right on top of the red pillar!
    splat_spec.depth_test = false;
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene
                .mesh
                .set_lighting_env_frame(gpu, Some(build_frame(splat_spec)))
                .unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let png_depth_off = runtime.capture(surface, "w34-depth-off").unwrap().1;
    let (depth_diff, _) = diff_stats(&png_depth_on, &png_depth_off);
    assert!(
        depth_diff > 1_000,
        "expected splats to bleed over pillar when depth_test=false, got {depth_diff}"
    );
}
