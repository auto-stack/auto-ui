use agp::core::composition::{SurfaceId, ViewId};
use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::instancing::{
    InstancedBatch, InstancedFrame, InstancedItem, InstancingError, MAX_INSTANCED_BATCH,
    MAX_SURFACE_INSTANCES,
};
use agp::render3d::{
    generate_primitive, Camera3d, MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec,
    ProceduralError, Projection, MAX_PRIMITIVE_SEGMENTS,
};
use agp::renderer::device::GpuDevice;
use agp::renderer::target::OffscreenTarget;
use glam::{Mat4, Vec3};

const SKY: [f32; 4] = [0.02, 0.03, 0.05, 1.0];
const AMBIENT: [f32; 3] = [0.25, 0.25, 0.25];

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

fn ortho_vp(size: f32, aspect: f32) -> Mat4 {
    Camera3d {
        eye: Vec3::new(0.0, 0.0, 10.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Orthographic {
            size,
            aspect,
            near: 0.1,
            far: 40.0,
        },
    }
    .view_proj()
}

fn mount_instanced_surface(
    runtime: &mut SurfaceRuntime,
    store: MeshStore,
    frame: InstancedFrame,
    size: [f32; 2],
    view_proj: Mat4,
) -> (SurfaceId, ViewId) {
    let gpu = runtime.gpu();
    let mut mesh = MeshPipeline::new_scene(gpu, OffscreenTarget::FORMAT).unwrap();
    mesh.set_instanced_frame(gpu, Some((frame, AMBIENT))).unwrap();
    let content = Scene3dContent {
        screen_overlay: None,
        text_overlay: None,
        hud_overlay: None,
        mesh,
        store,
        instances: Vec::new(),
        sky: SKY,
        view_proj,
    };
    let surface = runtime
        .add_surface(size, SurfaceContent::Scene3d(Box::new(content)))
        .unwrap();
    let view = runtime.add_view(surface, true).unwrap();
    (surface, view)
}

fn is_sky(px: [u8; 4]) -> bool {
    // SKY linear [0.02, 0.03, 0.05] -> sRGB around [39, 48, 63]
    px[0] < 75 && px[1] < 75 && px[2] < 85
}

#[test]
fn v_prim_geom_all_seven_primitives_topology_uv_and_gpu_render() {
    let kinds = [
        PrimitiveKind::Box {
            width: 1.0,
            height: 1.0,
            depth: 1.0,
        },
        PrimitiveKind::Sphere {
            radius: 0.5,
            width_segments: 24,
            height_segments: 16,
        },
        PrimitiveKind::Cylinder {
            radius_top: 0.45,
            radius_bottom: 0.45,
            height: 1.0,
            radial_segments: 24,
        },
        PrimitiveKind::Cone {
            radius: 0.5,
            height: 1.0,
            radial_segments: 24,
        },
        PrimitiveKind::Capsule {
            radius: 0.3,
            length: 0.5,
            cap_segments: 8,
            radial_segments: 20,
        },
        PrimitiveKind::Plane {
            width: 1.0,
            height: 1.0,
            width_segments: 2,
            height_segments: 2,
        },
        PrimitiveKind::Torus {
            radius: 0.45,
            tube: 0.16,
            radial_segments: 16,
            tubular_segments: 24,
        },
    ];

    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let mut store = MeshStore::default();
    let mut batches = Vec::with_capacity(kinds.len());

    // Place 7 primitives evenly across x = [-6, -4, -2, 0, 2, 4, 6]
    let xs = [-6.0_f32, -4.0, -2.0, 0.0, 2.0, 4.0, 6.0];
    let colors = [
        [0.95, 0.3, 0.3, 1.0],
        [0.3, 0.95, 0.3, 1.0],
        [0.3, 0.5, 0.95, 1.0],
        [0.95, 0.85, 0.25, 1.0],
        [0.9, 0.35, 0.9, 1.0],
        [0.25, 0.9, 0.9, 1.0],
        [0.95, 0.6, 0.25, 1.0],
    ];

    for (idx, kind) in kinds.into_iter().enumerate() {
        let mut spec = PrimitiveSpec::new(kind);
        if matches!(kind, PrimitiveKind::Plane { .. }) {
            spec.double_sided = true;
        }
        let model = generate_primitive(&spec).expect("valid primitive generates cleanly");
        let mesh = &model.meshes[0];
        assert!(!mesh.positions.is_empty());
        assert_eq!(mesh.positions.len(), mesh.normals.len());
        assert_eq!(mesh.indices.len() % 3, 0);
        assert!(mesh.indices.iter().all(|&i| (i as usize) < mesh.positions.len()));
        for n in &mesh.normals {
            let len = Vec3::from_array(*n).length();
            assert!((len - 1.0).abs() < 1e-4, "unit normal check failed for {kind:?}");
        }
        let visual = mesh.visual.as_ref().expect("UV0 present on procedural primitive");
        assert_eq!(visual.uv.len(), mesh.positions.len());
        assert!(visual
            .uv
            .iter()
            .all(|[u, v]| (0.0..=1.0).contains(u) && (0.0..=1.0).contains(v)));

        // Deterministic content key check
        let model2 = generate_primitive(&spec).unwrap();
        assert_eq!(model.source_sha256, model2.source_sha256);

        let name = store.get_or_upload_scene(runtime.gpu(), &model, 0).unwrap().0;
        let rot = if matches!(kind, PrimitiveKind::Plane { .. }) {
            Mat4::from_rotation_x(0.75)
        } else if matches!(kind, PrimitiveKind::Torus { .. }) {
            Mat4::from_rotation_x(0.45)
        } else {
            Mat4::IDENTITY
        };
        let matrix = Mat4::from_translation(Vec3::new(xs[idx], 0.0, 0.0)) * rot;
        batches.push(
            InstancedBatch::admit(
                (model.source_sha256.clone(), name),
                vec![InstancedItem::admit(matrix, colors[idx]).unwrap()],
            )
            .unwrap(),
        );
    }

    let frame = InstancedFrame::admit(batches).unwrap();
    let vp = ortho_vp(4.0, 560.0 / 160.0); // x range [-7, 7], y range [-2, 2]
    let (surface, _) = mount_instanced_surface(&mut runtime, store, frame, [560.0, 160.0], vp);

    runtime.frame(None, &Default::default()).unwrap();
    let stats = runtime.last_scene_stats(surface).unwrap();
    assert_eq!(stats.draw_calls, 7);
    assert_eq!(stats.instances, 7);

    // Probe each of the 7 horizontal slots (width 560 -> 80px per primitive);
    // for Torus (index 6), offset onto the ring (radius ~0.45 * 40px = 18px) rather than its center hole.
    let rois: Vec<[f32; 2]> = (0..7)
        .map(|i| {
            let cx = 40.0 + (i as f32) * 80.0;
            if i == 6 {
                [cx + 18.0, 80.0]
            } else {
                [cx, 80.0]
            }
        })
        .collect();
    let pixels = runtime.probe_pixels(surface, &rois).unwrap();
    for (i, px) in pixels.iter().enumerate() {
        assert!(
            !is_sky(*px),
            "primitive {i} rendered as sky background: {px:?}"
        );
    }
}

#[test]
fn v_inst_draw_1024_and_4096_single_draw_call_and_quadrant_colors() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_box())).unwrap();
    let mut store = MeshStore::default();
    let name = store.get_or_upload_scene(runtime.gpu(), &model, 0).unwrap().0;
    let key = (model.source_sha256.clone(), name);

    // 1) 1,024 instances in 1 batch -> draw_calls == 1
    let mut items_1024 = Vec::with_capacity(1024);
    for i in 0..1024 {
        let row = (i / 32) as f32 - 15.5;
        let col = (i % 32) as f32 - 15.5;
        let m = Mat4::from_translation(Vec3::new(col * 0.45, row * 0.45, 0.0))
            * Mat4::from_scale(Vec3::splat(0.32));
        items_1024.push(InstancedItem::admit(m, [0.8, 0.4, 0.2, 1.0]).unwrap());
    }
    let frame_1024 =
        InstancedFrame::admit(vec![InstancedBatch::admit(key.clone(), items_1024).unwrap()])
            .unwrap();
    let (surface, _) = mount_instanced_surface(
        &mut runtime,
        store,
        frame_1024,
        [256.0, 256.0],
        ortho_vp(16.0, 1.0),
    );
    runtime.frame(None, &Default::default()).unwrap();
    let stats_1024 = runtime.last_scene_stats(surface).unwrap();
    assert_eq!(stats_1024.draw_calls, 1);
    assert_eq!(stats_1024.instances, 1024);

    // 2) Update to 4,096 instances on same surface -> draw_calls == 1, instances == 4096
    // Plus color quadrants: (-x,+y)=Red, (+x,+y)=Green, (-x,-y)=Blue, (+x,-y)=Yellow
    let mut items_4096 = Vec::with_capacity(4096);
    for i in 0..4096 {
        let iy = i / 64;
        let ix = i % 64;
        let x = (ix as f32 - 31.5) * 0.25;
        let y = (iy as f32 - 31.5) * 0.25;
        let color = match (x >= 0.0, y >= 0.0) {
            (false, true) => [1.0, 0.05, 0.05, 1.0],
            (true, true) => [0.05, 1.0, 0.05, 1.0],
            (false, false) => [0.05, 0.05, 1.0, 1.0],
            (true, false) => [1.0, 1.0, 0.05, 1.0],
        };
        let m = Mat4::from_translation(Vec3::new(x, y, 0.0)) * Mat4::from_scale(Vec3::splat(0.24));
        items_4096.push(InstancedItem::admit(m, color).unwrap());
    }
    let frame_4096 =
        InstancedFrame::admit(vec![InstancedBatch::admit(key, items_4096).unwrap()]).unwrap();
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene
                .mesh
                .set_instanced_frame(gpu, Some((frame_4096, AMBIENT)))
                .unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let stats_4096 = runtime.last_scene_stats(surface).unwrap();
    assert_eq!(stats_4096.draw_calls, 1);
    assert_eq!(stats_4096.instances, 4096);

    // Probe quadrant centers (top-left=64,64; top-right=192,64; bottom-left=64,192; bottom-right=192,192)
    let px = runtime
        .probe_pixels(
            surface,
            &[[64.0, 64.0], [192.0, 64.0], [64.0, 192.0], [192.0, 192.0]],
        )
        .unwrap();
    assert!(px[0][0] > px[0][1] + 80 && px[0][0] > px[0][2] + 80, "top-left red: {:?}", px[0]);
    assert!(px[1][1] > px[1][0] + 80 && px[1][1] > px[1][2] + 80, "top-right green: {:?}", px[1]);
    assert!(px[2][2] > px[2][0] + 80 && px[2][2] > px[2][1] + 80, "bottom-left blue: {:?}", px[2]);
    assert!(px[3][0] > px[3][2] + 80 && px[3][1] > px[3][2] + 80, "bottom-right yellow: {:?}", px[3]);
}

#[test]
fn v_inst_dyn_60_frames_constant_mesh_uploads() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_sphere())).unwrap();
    let mut store = MeshStore::default();
    let name = store.get_or_upload_scene(runtime.gpu(), &model, 0).unwrap().0;
    let key = (model.source_sha256.clone(), name);
    let baseline_uploads = store.uploads.snapshot().buffer_rewrites;

    let build_frame = |tick: usize| -> InstancedFrame {
        let phase = (tick as f32) * 0.1;
        let items = (0..128)
            .map(|i| {
                let x = ((i as f32) / 127.0) * 8.0 - 4.0;
                let y = (phase + (i as f32) * 0.25).sin() * 1.8;
                let mat =
                    Mat4::from_translation(Vec3::new(x, y, 0.0)) * Mat4::from_scale(Vec3::splat(0.45));
                let r = 0.3 + 0.7 * (0.5 + 0.5 * (phase + (i as f32) * 0.1).cos());
                InstancedItem::admit(mat, [r, 0.6, 0.9, 1.0]).unwrap()
            })
            .collect();
        InstancedFrame::admit(vec![InstancedBatch::admit(key.clone(), items).unwrap()]).unwrap()
    };

    let (surface, _) = mount_instanced_surface(
        &mut runtime,
        store,
        build_frame(0),
        [160.0, 120.0],
        ortho_vp(6.0, 160.0 / 120.0),
    );
    runtime.frame(None, &Default::default()).unwrap();
    let (digest0, _, _, _) = runtime.capture(surface, "dyn0").unwrap();

    for tick in 1..60 {
        let next = build_frame(tick);
        runtime
            .with_scene3d_mut(surface, |scene, gpu| {
                scene
                    .mesh
                    .set_instanced_frame(gpu, Some((next, AMBIENT)))
                    .unwrap();
                assert_eq!(
                    scene.store.uploads.snapshot().buffer_rewrites,
                    baseline_uploads,
                    "dynamic frame {tick} must not re-upload mesh geometry"
                );
            })
            .unwrap();
        runtime.frame(None, &Default::default()).unwrap();
        let stats = runtime.last_scene_stats(surface).unwrap();
        assert_eq!(stats.draw_calls, 1);
        assert_eq!(stats.instances, 128);
    }

    let (digest59, _, _, _) = runtime.capture(surface, "dyn59").unwrap();
    assert_ne!(digest0, digest59, "dynamic instancing must change rendered pixels");
}

#[test]
fn v_admit_life_rejections_preserve_last_good_and_20_lifecycle_rounds() {
    // 1. CPU primitive and instancing admission rejections
    assert!(matches!(
        generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
            width: 0.0,
            height: 1.0,
            depth: 1.0,
        }))
        .unwrap_err(),
        ProceduralError::Invalid(_)
    ));
    assert!(matches!(
        generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Sphere {
            radius: 1.0,
            width_segments: 0,
            height_segments: 16,
        }))
        .unwrap_err(),
        ProceduralError::Invalid(_)
    ));
    assert!(matches!(
        generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Sphere {
            radius: 1.0,
            width_segments: MAX_PRIMITIVE_SEGMENTS + 1,
            height_segments: 16,
        }))
        .unwrap_err(),
        ProceduralError::Budget(_)
    ));
    assert_eq!(
        InstancedItem::admit(
            Mat4::from_translation(Vec3::new(f32::NAN, 0.0, 0.0)),
            [1.0, 1.0, 1.0, 1.0],
        )
        .unwrap_err(),
        InstancingError::Invalid("instance model matrix must be finite")
    );
    assert_eq!(
        InstancedItem::admit(Mat4::IDENTITY, [1.0, f32::INFINITY, 0.0, 1.0]).unwrap_err(),
        InstancingError::Invalid("instance color must be finite")
    );
    assert_eq!(
        InstancedBatch::admit(("a".into(), "b".into()), Vec::new()).unwrap_err(),
        InstancingError::Invalid("instanced batch cannot be empty")
    );
    let too_many_batch = vec![InstancedItem::admit(Mat4::IDENTITY, [1.0; 4]).unwrap(); MAX_INSTANCED_BATCH + 1];
    assert_eq!(
        InstancedBatch::admit(("a".into(), "b".into()), too_many_batch).unwrap_err(),
        InstancingError::Budget("instanced batch exceeds 16384 instances")
    );
    let mut batches = Vec::new();
    for _ in 0..5 {
        batches.push(
            InstancedBatch::admit(
                ("a".into(), "b".into()),
                vec![InstancedItem::admit(Mat4::IDENTITY, [1.0; 4]).unwrap(); 14_000],
            )
            .unwrap(),
        );
    }
    assert!(MAX_SURFACE_INSTANCES < 5 * 14_000);
    assert_eq!(
        InstancedFrame::admit(batches).unwrap_err(),
        InstancingError::Budget("surface instances exceed 65536")
    );

    // 2. Rejected GPU ambient keeps last-good frame intact; foreign device epoch rejected
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_box())).unwrap();
    let mut store = MeshStore::default();
    let name = store.get_or_upload_scene(runtime.gpu(), &model, 0).unwrap().0;
    let key = (model.source_sha256.clone(), name);
    let valid_frame = InstancedFrame::admit(vec![InstancedBatch::admit(
        key.clone(),
        vec![InstancedItem::admit(Mat4::IDENTITY, [0.9, 0.3, 0.3, 1.0]).unwrap()],
    )
    .unwrap()])
    .unwrap();
    let vp = perspective_vp(Vec3::new(0.0, 1.5, 3.5), Vec3::ZERO, 1.0);
    let (surface, view) =
        mount_instanced_surface(&mut runtime, store, valid_frame.clone(), [128.0, 128.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    let (baseline_digest, _, _, _) = runtime.capture(surface, "baseline").unwrap();

    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            let err = scene
                .mesh
                .set_instanced_frame(gpu, Some((valid_frame.clone(), [f32::NAN, 0.0, 0.0])));
            assert!(err.is_err(), "non-finite ambient must be rejected");
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let (after_bad_digest, _, _, _) = runtime.capture(surface, "after_bad").unwrap();
    assert_eq!(baseline_digest, after_bad_digest);

    // Device-epoch mismatch + clear_instancing check (must bump instanced_revision so SurfaceRuntime redraws)
    let foreign_gpu = GpuDevice::new().unwrap();
    runtime
        .with_scene3d_mut(surface, |scene, _gpu| {
            let err = scene
                .mesh
                .set_instanced_frame(&foreign_gpu, Some((valid_frame.clone(), AMBIENT)));
            assert!(err.is_err(), "foreign device epoch must be rejected");
            scene.mesh.clear_instancing();
            assert_eq!(scene.mesh.instanced_buffer_bytes(), 0);
            assert!(scene.mesh.last_render_stats().is_none());
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let cleared_stats = runtime.last_scene_stats(surface).unwrap();
    assert_eq!(cleared_stats.draw_calls, 0);
    assert_eq!(cleared_stats.instances, 0);
    let (cleared_digest, _, _, _) = runtime.capture(surface, "cleared").unwrap();
    assert_ne!(
        cleared_digest, baseline_digest,
        "clear_instancing() must bump revision so SurfaceRuntime re-renders empty sky"
    );
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene
                .mesh
                .set_instanced_frame(gpu, Some((valid_frame.clone(), AMBIENT)))
                .unwrap();
        })
        .unwrap();
    runtime.drop_viewed_surface(view).unwrap();

    // 3. 20-round mount/render/resize/drop lifecycle stability
    for round in 0..20 {
        let mut s = MeshStore::default();
        let n = s.get_or_upload_scene(runtime.gpu(), &model, 0).unwrap().0;
        let k = (model.source_sha256.clone(), n);
        let f = InstancedFrame::admit(vec![InstancedBatch::admit(
            k,
            vec![InstancedItem::admit(Mat4::IDENTITY, [0.4, 0.8, 0.5, 1.0]).unwrap()],
        )
        .unwrap()])
        .unwrap();
        let (id, round_view) = mount_instanced_surface(&mut runtime, s, f, [96.0, 96.0], vp);
        runtime.frame(None, &Default::default()).unwrap();
        runtime
            .resize_surface(id, [128.0 + (round % 3) as f32 * 8.0, 96.0])
            .unwrap();
        runtime.frame(None, &Default::default()).unwrap();
        runtime.drop_viewed_surface(round_view).unwrap();
    }
}
