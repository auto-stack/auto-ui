use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::clustered_lights::{ClusteredLightGrid, ClusteredLightsSpec};
use agp::render3d::culling::{BatchedLodSpec, BatchedLodState};
use agp::render3d::lighting_env::{
    HemisphereLightDef, InstancedLitBatch, InstancedLitItem, LightingEnvError, LightingEnvFrame,
};
use agp::render3d::raycast::{ScreenRay, Viewport3d};
use agp::render3d::terrain::{sample_height, sample_normal, TerrainMesh, TerrainSpec};
use agp::render3d::voxel::{VoxelChunk, VoxelChunkSpec, VoxelPreset};
use agp::render3d::{
    generate_primitive, Camera3d, MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec, Projection,
};
use agp::renderer::device::GpuDevice;
use agp::renderer::target::OffscreenTarget;
use glam::{Mat4, Vec2, Vec3};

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

fn render_frame_rgba(
    mut runtime: SurfaceRuntime,
    store: MeshStore,
    frame: LightingEnvFrame,
    width: u32,
    height: u32,
    view_proj: Mat4,
) -> Vec<u8> {
    let mut mesh = MeshPipeline::new_scene(runtime.gpu(), OffscreenTarget::FORMAT).unwrap();
    mesh.set_lighting_env_frame(runtime.gpu(), Some(frame)).unwrap();
    let content = Scene3dContent {
        screen_overlay: None,
        text_overlay: None,
        hud_overlay: None,
        mesh,
        store,
        instances: Vec::new(),
        sky: CLEAR_DARK,
        view_proj,
    };
    let size = [width as f32, height as f32];
    let surface = runtime
        .add_surface(size, SurfaceContent::Scene3d(Box::new(content)))
        .unwrap();
    runtime.add_view(surface, true).unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    runtime.capture(surface, "w31").unwrap().1
}

#[test]
fn v_w31_frustum_culling_and_lod_and_bvh_raycast() {
    let mut state = BatchedLodState::build(
        "knots",
        BatchedLodSpec {
            kind: "torus".into(),
            count: 2000,
            spread: 80.0,
            scale: 0.75,
            lod_distances: [18.0, 42.0],
            frustum_culling: true,
            use_lod: true,
            use_bvh: true,
            pickable: true,
            seed: 187,
            color: [0.3, 0.7, 0.9],
            metallic: 0.3,
            roughness: 0.4,
            position: [0.0; 3],
        },
    )
    .unwrap();

    let eye = Vec3::new(0.0, 8.0, 28.0);
    let vp = perspective_vp(eye, Vec3::ZERO, 16.0 / 9.0);
    let (batches, stats) = state.evaluate_batches(eye, vp, None).unwrap();
    assert_eq!(stats.total_instances, 2000);
    assert!(
        stats.visible_instances > 0 && stats.visible_instances < stats.total_instances,
        "frustum culling should drop out-of-frustum instances: {stats:?}"
    );
    assert!(stats.lod0_count > 0 && stats.lod1_count > 0 && stats.lod2_count > 0);
    assert!(stats.draw_calls <= 3);

    let viewport = Viewport3d {
        physical_size: [320, 180],
        scale_factor: 1.0,
    };
    // Probe screen points across a grid and also project the center of instance 0 (or first in-view)
    let mut probe_points = vec![[120.0f32, 90.0], [160.0, 90.0], [200.0, 90.0]];
    for item in &batches[0].items {
        let p = item.model.w_axis.truncate();
        let clip = vp * p.extend(1.0);
        if clip.w > 1.0 {
            let ndc = clip.truncate() / clip.w;
            if ndc.x.abs() < 0.85 && ndc.y.abs() < 0.85 && (0.0..=1.0).contains(&ndc.z) {
                let px = (ndc.x * 0.5 + 0.5) * 320.0;
                let py = (-ndc.y * 0.5 + 0.5) * 180.0;
                probe_points.push([px, py]);
                if probe_points.len() >= 12 {
                    break;
                }
            }
        }
    }
    let mut hit_count = 0usize;
    for [px, py] in probe_points {
        let ray = ScreenRay::from_render_projection(vp, viewport, Vec2::new(px, py))
            .unwrap()
            .unwrap();
        state.spec.use_bvh = true;
        let (bvh_hit, visited) = state.raycast(ray, "knots").unwrap();
        state.spec.use_bvh = false;
        let (brute_hit, brute_checks) = state.raycast(ray, "knots").unwrap();
        assert_eq!(
            bvh_hit.as_ref().map(|h| h.instance_id),
            brute_hit.as_ref().map(|h| h.instance_id)
        );
        assert!(visited < brute_checks, "BVH visited {visited} vs brute {brute_checks}");
        if bvh_hit.is_some() {
            hit_count += 1;
        }
    }
    assert!(hit_count > 0, "expected at least one raycast hit across probes");

    let runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut store = MeshStore::default();
    for model in &state.models {
        store.get_or_upload_scene(runtime.gpu(), model, 0).unwrap();
    }
    let frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(HemisphereLightDef::admit([0.7, 0.8, 1.0], [0.2, 0.2, 0.2], 0.8).unwrap()),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        batches,
    )
    .unwrap();
    let rgba = render_frame_rgba(runtime, store, frame, 160, 90, vp);
    assert!(rgba.chunks_exact(4).any(|px| px[0] > 20 || px[1] > 20 || px[2] > 20));
}

#[test]
fn v_w31_terrain_height_and_raycast() {
    let spec = TerrainSpec {
        width: 64.0,
        depth: 64.0,
        segments_x: 64,
        segments_z: 64,
        height_scale: 8.0,
        noise_freq: 0.06,
        octaves: 4,
        seed: 42,
        position: [0.0; 3],
        color_low: [0.18, 0.44, 0.24],
        color_high: [0.76, 0.72, 0.66],
        roughness: 0.85,
        metallic: 0.05,
        pickable: true,
    };
    let terrain = TerrainMesh::build("hills", spec.clone()).unwrap();
    assert_eq!(terrain.stats.vertices, 65 * 65);
    assert_eq!(terrain.stats.triangles, 64 * 64 * 2);

    let hit = terrain
        .raycast(Vec3::new(7.25, 50.0, -5.6), Vec3::NEG_Y, 0.1, 200.0)
        .expect("terrain downward ray should hit");
    let expected_h = sample_height(&spec, 7.25, -5.6);
    assert!(
        (hit.point[1] - expected_h).abs() < 0.08,
        "hit height {} vs analytic {}",
        hit.point[1],
        expected_h
    );
    let expected_n = sample_normal(&spec, 7.25, -5.6);
    assert!(
        Vec3::from_array(hit.normal).dot(expected_n) > 0.90,
        "hit normal {:?} should align with {:?}",
        hit.normal,
        expected_n
    );

    let runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut store = MeshStore::default();
    store.get_or_upload_scene(runtime.gpu(), &terrain.model, 0).unwrap();
    let eye = Vec3::new(0.0, 26.0, 42.0);
    let vp = perspective_vp(eye, Vec3::new(0.0, 2.0, 0.0), 16.0 / 9.0);
    let frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(HemisphereLightDef::admit([0.85, 0.9, 1.0], [0.25, 0.2, 0.15], 1.1).unwrap()),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![terrain.batch().unwrap()],
    )
    .unwrap();
    let rgba = render_frame_rgba(runtime, store, frame, 160, 90, vp);
    assert!(rgba.chunks_exact(4).any(|px| px[1] > 30));
}

#[test]
fn v_w31_voxel_greedy_meshing_ao_and_dda() {
    let base_spec = VoxelChunkSpec {
        dim_x: 12,
        dim_y: 8,
        dim_z: 12,
        voxel_size: 1.0,
        position: [0.0; 3],
        preset: VoxelPreset::Flat,
        greedy: false,
        ao_strength: 0.5,
        seed: 7,
        pickable: true,
    };
    let naive = VoxelChunk::build("flat_naive", base_spec.clone()).unwrap();
    let mut greedy_spec = base_spec;
    greedy_spec.greedy = true;
    let mut greedy = VoxelChunk::build("flat_greedy", greedy_spec).unwrap();

    assert_eq!(naive.stats.naive_quads, greedy.stats.naive_quads);
    assert!(
        greedy.stats.emitted_quads < naive.stats.emitted_quads
            && greedy.stats.reduction_ratio >= 0.4,
        "expected greedy reduction >= 0.4, got {:?}",
        greedy.stats
    );

    greedy.set_voxel(6, 3, 6, 3).unwrap();
    let hit = greedy
        .raycast(Vec3::new(6.5, 10.0, 6.5), Vec3::NEG_Y, 0.1, 50.0)
        .expect("DDA should hit raised voxel");
    assert_eq!(hit.voxel, [6, 3, 6]);
    assert_eq!(hit.normal, [0, 1, 0]);
    let vcols = greedy.model.meshes[0]
        .visual
        .as_ref()
        .and_then(|v| v.vertex_colors.as_ref())
        .unwrap();
    let min_rgb = vcols.iter().map(|c| c[0]).fold(f32::INFINITY, f32::min);
    let max_rgb = vcols.iter().map(|c| c[0]).fold(f32::NEG_INFINITY, f32::max);
    assert!(max_rgb > min_rgb + 0.05, "Voxel AO should darken concave corners");
}

#[test]
fn v_w31_clustered_lights_128_and_budget() {
    let spec = ClusteredLightsSpec {
        count: 128,
        radius: 9.0,
        energy: 6.5,
        decay: 2.0,
        spread_x: 40.0,
        spread_y: 1.0,
        spread_z: 40.0,
        height_min: 1.5,
        height_max: 4.5,
        orbit_speed: 0.5,
        seed: 187,
    };
    let lights = spec.generate_lights(0.0).unwrap();
    assert_eq!(lights.len(), 128);

    let eye = Vec3::new(0.0, 22.0, 34.0);
    let vp = perspective_vp(eye, Vec3::ZERO, 16.0 / 9.0);
    let grid = ClusteredLightGrid::build(&lights, vp, eye, 160, 90, 200.0).unwrap();
    assert_eq!(grid.stats.total_lights, 128);
    assert!(grid.stats.active_clusters > 0);

    let plane = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Plane {
        width: 50.0,
        height: 50.0,
        width_segments: 4,
        height_segments: 4,
    }))
    .unwrap();
    let runtime = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut store = MeshStore::default();
    let key = (plane.source_sha256.clone(), plane.meshes[0].name.clone());
    store.get_or_upload_scene(runtime.gpu(), &plane, 0).unwrap();

    let batch = InstancedLitBatch::admit(
        key,
        vec![InstancedLitItem::admit(Mat4::IDENTITY, [0.9, 0.9, 0.9, 1.0], 0.1, 0.6, [0.0; 3]).unwrap()],
    )
    .unwrap();

    let lit_frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![batch.clone()],
    )
    .unwrap()
    .with_clustered_lights(lights.clone(), 200.0)
    .unwrap();
    let lit_rgba = render_frame_rgba(runtime, store, lit_frame, 160, 90, vp);

    let runtime2 = SurfaceRuntime::new(GpuDevice::new().unwrap()).unwrap();
    let mut store2 = MeshStore::default();
    store2.get_or_upload_scene(runtime2.gpu(), &plane, 0).unwrap();
    let unlit_frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![batch],
    )
    .unwrap();
    let unlit_rgba = render_frame_rgba(runtime2, store2, unlit_frame.clone(), 160, 90, vp);
    let diff: u64 = lit_rgba
        .iter()
        .zip(&unlit_rgba)
        .map(|(&a, &b)| a.abs_diff(b) as u64)
        .sum();
    assert!(diff > 50_000, "128 clustered lights should illuminate floor strongly (diff={diff})");

    let sample = lights[0];
    let mut too_many = lights;
    too_many.extend(std::iter::repeat_n(sample, 129));
    let err = unlit_frame.with_clustered_lights(too_many, 200.0).unwrap_err();
    assert!(matches!(err, LightingEnvError::Budget(_)));
}
