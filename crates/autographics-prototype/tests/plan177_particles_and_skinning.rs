use agp::assets::glb::DeformAsset;
use agp::assets::node_animation::deformation::{DeformAnimation, DeformPhase};
use agp::render3d::lighting_env::{
    InstancedLitBatch, InstancedLitItem, LightingEnvFrame, MaterialImage, MaterialMaps,
};
use agp::render3d::particles::{EmitShape, EmitterSpec, ParticleBlend, ParticleEmitter};
use agp::render3d::skinning::DeformDraw;
use agp::render3d::{
    generate_primitive, Camera3d, MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec, Projection,
};
use agp::renderer::capture::capture_png;
use agp::renderer::device::GpuDevice;
use agp::renderer::target::OffscreenTarget;
use glam::{Mat4, Vec3, Vec4};
use serde_json::{json, Value};

#[test]
fn plan177_particle_clock_replays_bursts_motion_fade_and_capacity() {
    let spec = EmitterSpec {
        rate: 10.0,
        burst_count: 3,
        max_particles: 16,
        lifetime: [1.0; 2],
        shape: EmitShape::Sphere { radius: 0.5 },
        velocity_min: Vec3::Y * 2.0,
        velocity_max: Vec3::Y * 2.0,
        gravity: Vec3::NEG_Y * 2.0,
        size: [1.0, 0.0],
        color: [Vec4::ONE, Vec4::ZERO],
        seed: 0x123456,
        ..EmitterSpec::default()
    };
    let mut emitter = ParticleEmitter::new(spec.clone()).unwrap();
    let first = emitter.samples().next().unwrap();
    assert!(first.position.length() < 0.5);
    emitter.advance(0.5).unwrap();
    let reached = emitter.samples().next().unwrap();
    assert_eq!(emitter.active_count(), 8);
    assert_eq!(reached.age, 0.5);
    assert!((reached.position.y - first.position.y - 0.75).abs() < 1e-6);
    assert_eq!(reached.size, 0.5);
    assert_eq!(reached.color, Vec4::splat(0.5));

    let mut replay = ParticleEmitter::new(spec.clone()).unwrap();
    replay.advance(0.25).unwrap();
    replay.advance(0.25).unwrap();
    let expected: Vec<_> = emitter.samples().collect();
    assert_eq!(replay.samples().collect::<Vec<_>>(), expected);
    assert!(emitter
        .burst(17)
        .unwrap_err()
        .to_string()
        .contains("particles.burst"));
    assert!(emitter
        .advance(f32::NAN)
        .unwrap_err()
        .to_string()
        .contains("particles.step"));
    assert_eq!(emitter.samples().collect::<Vec<_>>(), expected);
    emitter.set_playing(false);
    emitter.advance(1.0).unwrap();
    assert_eq!(emitter.active_count(), 0);
    emitter.burst(2).unwrap();
    assert_eq!(
        emitter
            .samples()
            .map(|particle| particle.id)
            .collect::<Vec<_>>(),
        [8, 9]
    );

    let mut capped = ParticleEmitter::new(EmitterSpec {
        rate: 500.0,
        max_particles: 4,
        burst_count: 0,
        ..spec
    })
    .unwrap();
    capped.advance(0.5).unwrap();
    assert_eq!(
        capped
            .samples()
            .map(|particle| particle.id)
            .collect::<Vec<_>>(),
        [246, 247, 248, 249]
    );
}

#[test]
fn plan177_billboard_gpu_keeps_one_draw_and_tests_alpha_additive_depth() {
    let gpu = GpuDevice::new().unwrap();
    let target = OffscreenTarget::new(&gpu, 128, 128).unwrap();
    let mut renderer = MeshPipeline::new_scene(&gpu, target.format).unwrap();
    let plane = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_plane())).unwrap();
    let mut store = MeshStore::default();
    let mesh = (
        plane.source_sha256.clone(),
        store
            .get_or_upload_scene_with_uv(&gpu, &plane, 0)
            .unwrap()
            .0,
    );
    let draw = |renderer: &mut MeshPipeline, eye: Vec3, blend, occluded, mapped| {
        let spec = EmitterSpec {
            burst_count: 2,
            size: [0.8; 2],
            color: [Vec4::new(0.20, 0.05, 0.02, 0.5); 2],
            blend,
            ..EmitterSpec::default()
        };
        let emitter = ParticleEmitter::new(spec).unwrap();
        let mut batches = Vec::new();
        if occluded {
            let model = Mat4::from_translation(Vec3::Z);
            let blocker =
                InstancedLitItem::admit(model, [0.0, 0.0, 0.0, 1.0], 0.0, 1.0, [0.0; 3]).unwrap();
            batches.push(InstancedLitBatch::admit(mesh.clone(), vec![blocker]).unwrap());
        }
        let maps = if mapped {
            MaterialMaps {
                albedo: Some(
                    MaterialImage::admit(2, 2, [255, 255, 255, 96].repeat(4), true).unwrap(),
                ),
                ..MaterialMaps::default()
            }
        } else {
            MaterialMaps::default()
        };
        batches.push(emitter.render_batch(mesh.clone(), maps).unwrap().unwrap());
        let camera = Camera3d {
            eye,
            target: Vec3::ZERO,
            up: Vec3::Y,
            projection: Projection::Orthographic {
                size: 2.5,
                aspect: 1.0,
                near: 0.1,
                far: 100.0,
            },
        };
        let vp = camera.view_proj();
        let frame = LightingEnvFrame::admit(
            eye,
            Some(vp),
            None,
            vec![],
            vec![],
            vec![],
            None,
            None,
            None,
            batches,
        )
        .unwrap();
        let stats = renderer
            .render_lighting_env(
                &gpu,
                target.view(),
                128,
                128,
                [0.0, 0.0, 0.0, 1.0],
                &vp,
                &store,
                &frame,
            )
            .unwrap();
        let occluders = u32::from(occluded);
        assert_eq!(
            (stats.draw_calls, stats.instances, stats.active_particles),
            (1 + occluders, 2 + occluders, 2)
        );
        capture_png(&gpu, &target).unwrap()
    };
    let front = Vec3::Z * 4.0;
    let side = Vec3::X * 4.0;
    let (png, alpha) = draw(&mut renderer, front, ParticleBlend::Alpha, false, false);
    assert_eq!(
        png,
        draw(&mut renderer, side, ParticleBlend::Alpha, false, false).0
    );
    assert_eq!(
        png,
        draw(&mut renderer, front, ParticleBlend::Alpha, false, false).0
    );
    let red = |image: &image::RgbaImage| image.get_pixel(64, 64).0[0];
    let expected_coverage = alpha.pixels().filter(|pixel| pixel.0[0] > 0).count();
    assert!(
        (1_500..1_750).contains(&expected_coverage),
        "{expected_coverage}"
    );
    assert!(red(&alpha) > 90);
    let (_, additive) = draw(&mut renderer, front, ParticleBlend::Additive, false, false);
    assert!(red(&additive) > red(&alpha) + 10);
    let (_, occluded) = draw(&mut renderer, front, ParticleBlend::Additive, true, false);
    assert_eq!(red(&occluded), 0);
    let (_, sprite) = draw(&mut renderer, front, ParticleBlend::Alpha, false, true);
    assert!(red(&sprite) > 0 && red(&sprite) + 15 < red(&alpha));
}

#[test]
fn plan177_gltf_skin_morph_payload_is_checked_and_normalized() {
    let (document, bin, joints_offset) = two_joint_fixture();
    let bytes = pack_glb(&document, &bin);
    let asset = DeformAsset::from_glb(&bytes).unwrap();
    assert_eq!(asset.skins[0].joints, [1, 2]);
    assert_eq!(asset.skins[0].inverse_bind[0], Mat4::IDENTITY);
    assert_eq!(asset.skins[0].inverse_bind[1].w_axis.y, -0.25);
    assert_eq!(asset.nodes[0].skin, Some(0));
    assert_eq!(asset.nodes[0].weights.as_deref(), Some([0.1].as_slice()));
    let primitive = asset.meshes[0].primitives[0].as_ref().unwrap();
    let influences = primitive.influences.as_ref().unwrap();
    assert_eq!(influences[0].joints, [0, 0, 0, 0]);
    assert_eq!(influences[0].weights, [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(influences[1].weights, [0.0, 1.0, 0.0, 0.0]);
    assert_eq!(influences[2].weights, [0.75, 0.25, 0.0, 0.0]);
    assert_eq!(
        primitive.targets[0].positions.as_ref().unwrap()[2],
        [0.0, 0.6, 0.0]
    );
    assert_eq!(
        primitive.targets[0].normals.as_ref().unwrap()[2],
        [0.0, 0.25, 0.0]
    );

    let mut corrupted = bin.clone();
    corrupted[joints_offset] = 8;
    let error = DeformAsset::from_glb(&pack_glb(&document, &corrupted))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("JOINTS_0 references a missing skin joint"),
        "{error}"
    );
    let mut over_budget = document.clone();
    over_budget["skins"][0]["joints"] = json!(vec![1; 129]);
    let error = DeformAsset::from_glb(&pack_glb(&over_budget, &bin))
        .unwrap_err()
        .to_string();
    assert!(error.contains("skin joints must be in [1, 128]"), "{error}");
    let mut over_morphs = document.clone();
    let target = document["meshes"][0]["primitives"][0]["targets"][0].clone();
    over_morphs["meshes"][0]["primitives"][0]["targets"] = json!(vec![target; 9]);
    let error = DeformAsset::from_glb(&pack_glb(&over_morphs, &bin))
        .unwrap_err()
        .to_string();
    assert!(error.contains("Morph Target count at most 8"), "{error}");
}

#[test]
fn plan177_skin_gpu_matches_joint_blend_and_morph_target_geometry() {
    let (document, bin, _) = two_joint_fixture();
    let bytes = pack_glb(&document, &bin);
    let asset = DeformAsset::from_glb(&bytes).unwrap();
    let animation = DeformAnimation::from_parts(&document, &bin, &asset).unwrap();
    let phase = |clip, seconds| DeformPhase {
        clip: Some(clip),
        seconds,
        looping: false,
    };
    let idle = phase(0, 0.5);
    let reach = phase(1, 0.5);
    let palette_and_weights = |weight| {
        let pose = animation.sample(idle, Some(reach), weight).unwrap();
        let palette = pose.joint_palette(&asset, 0).unwrap();
        (palette, pose.morph_weights[0].clone())
    };
    let (base, initial_weights) = palette_and_weights(0.0);
    let (mixed, mixed_weights) = palette_and_weights(0.5);
    let (full, full_weights) = palette_and_weights(1.0);
    assert_eq!(base, [Mat4::IDENTITY; 2]);
    assert!((mixed[1].w_axis.x - 0.25).abs() < 1e-6);
    assert!((full[1].w_axis.x - 0.50).abs() < 1e-6);
    assert!((initial_weights[0] - 0.10).abs() < 1e-6);
    assert!((mixed_weights[0] - 0.325).abs() < 1e-6);
    assert!((full_weights[0] - 0.55).abs() < 1e-6);
    assert!(animation.sample(idle, Some(reach), f32::NAN).is_err());

    let gpu = GpuDevice::new().unwrap();
    let target = OffscreenTarget::new(&gpu, 128, 128).unwrap();
    let mut renderer = MeshPipeline::new_scene(&gpu, target.format).unwrap();
    let model = agp::assets::load_glb_bytes(&bytes).unwrap();
    let mut store = MeshStore::default();
    let mesh = (
        model.source_sha256.clone(),
        store.get_or_upload_scene(&gpu, &model, 0).unwrap().0,
    );
    let geometry = asset.meshes[0].primitives[0].as_ref().unwrap();
    let camera = Camera3d {
        eye: Vec3::Z * 6.0,
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Orthographic {
            size: 3.2,
            aspect: 1.0,
            near: 0.1,
            far: 100.0,
        },
    };
    let vp = camera.view_proj();
    let draw = |renderer: &mut MeshPipeline, palette, weights| {
        let item = InstancedLitItem::admit(
            Mat4::IDENTITY,
            [0.0, 0.0, 0.0, 1.0],
            0.0,
            1.0,
            [0.0, 0.6, 0.0],
        )
        .unwrap();
        let deformation = DeformDraw::admit(geometry.clone(), palette, weights).unwrap();
        let batch = InstancedLitBatch::admit(mesh.clone(), vec![item])
            .unwrap()
            .with_deformation(deformation);
        let frame = LightingEnvFrame::admit(
            camera.eye,
            Some(vp),
            None,
            vec![],
            vec![],
            vec![],
            None,
            None,
            None,
            vec![batch],
        )
        .unwrap();
        let stats = renderer
            .render_lighting_env(
                &gpu,
                target.view(),
                128,
                128,
                [0.0, 0.0, 0.0, 1.0],
                &vp,
                &store,
                &frame,
            )
            .unwrap();
        assert_eq!(
            (stats.draw_calls, stats.instances, stats.active_particles),
            (1, 1, 0)
        );
        let (png, pixels) = capture_png(&gpu, &target).unwrap();
        let covered = pixels
            .enumerate_pixels()
            .filter(|(_, _, pixel)| pixel.0[1] > 80);
        let (mut min_y, mut max_x) = (128, 0);
        for (x, y, _) in covered {
            min_y = min_y.min(y);
            max_x = max_x.max(x);
        }
        (png, min_y, max_x)
    };
    let original = draw(&mut renderer, base.clone(), vec![0.0]);
    let buffer_size = renderer.lighting_env_buffer_bytes();
    let half_skin = draw(&mut renderer, mixed, vec![0.0]);
    let full_skin = draw(&mut renderer, full, vec![0.0]);
    assert!(half_skin.2 >= original.2 + 9 && full_skin.2 >= half_skin.2 + 9);
    let morph = draw(&mut renderer, base.clone(), vec![1.0]);
    assert!(morph.1 + 21 < original.1 && morph.2 == original.2);
    assert_eq!(original, draw(&mut renderer, base, vec![0.0]));
    assert_eq!(renderer.lighting_env_buffer_bytes(), buffer_size);
    assert_eq!(store.uploaded_count(), 1);
}

fn pack_glb(document: &Value, bin: &[u8]) -> Vec<u8> {
    let mut json = serde_json::to_vec(document).unwrap();
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    let mut bin = bin.to_vec();
    bin.resize(bin.len().next_multiple_of(4), 0);
    let mut result = Vec::new();
    result.extend_from_slice(b"glTF");
    result.extend_from_slice(&2u32.to_le_bytes());
    result.extend_from_slice(&((28 + json.len() + bin.len()) as u32).to_le_bytes());
    result.extend_from_slice(&(json.len() as u32).to_le_bytes());
    result.extend_from_slice(b"JSON");
    result.extend_from_slice(&json);
    result.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    result.extend_from_slice(b"BIN\0");
    result.extend_from_slice(&bin);
    result
}

fn two_joint_fixture() -> (Value, Vec<u8>, usize) {
    let mut bin = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut store = |bytes: Vec<u8>, shape: &str, component: u32, count: usize| {
        bin.resize(bin.len().next_multiple_of(4), 0);
        let offset = bin.len();
        views.push(json!({ "buffer": 0, "byteOffset": offset, "byteLength": bytes.len() }));
        bin.extend(bytes);
        let index = accessors.len();
        accessors.push(json!({ "bufferView": index, "type": shape, "componentType": component, "count": count }));
        (index, offset)
    };
    let floats = |values: &[f32]| {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<_>>()
    };
    let (positions, _) = store(
        floats(&[-0.5, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.8, 0.0]),
        "VEC3",
        5126,
        3,
    );
    let (normals, _) = store(floats(&[0.0, 0.0, 1.0].repeat(3)), "VEC3", 5126, 3);
    let (joints, joints_offset) = store([0, 1, 0, 0].repeat(3), "VEC4", 5121, 3);
    let (weights, _) = store(
        floats(&[0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 3.0, 1.0, 0.0, 0.0]),
        "VEC4",
        5126,
        3,
    );
    let (indices, _) = store(
        [0u16, 1, 2]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect(),
        "SCALAR",
        5123,
        3,
    );
    let (morph_positions, _) = store(
        floats(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.6, 0.0]),
        "VEC3",
        5126,
        3,
    );
    let (morph_normals, _) = store(floats(&[0.0, 0.25, 0.0].repeat(3)), "VEC3", 5126, 3);
    let inverse = [
        Mat4::IDENTITY.to_cols_array(),
        Mat4::from_translation(Vec3::NEG_Y * 0.25).to_cols_array(),
    ]
    .concat();
    let (bind, _) = store(floats(&inverse), "MAT4", 5126, 2);
    let (times, _) = store(floats(&[0.0, 1.0]), "SCALAR", 5126, 2);
    let (idle, _) = store(floats(&[0.0, 0.25, 0.0, 0.0, 0.25, 0.0]), "VEC3", 5126, 2);
    let (reach, _) = store(floats(&[0.0, 0.25, 0.0, 1.0, 0.25, 0.0]), "VEC3", 5126, 2);
    let (morph_curve, _) = store(floats(&[0.1, 1.0]), "SCALAR", 5126, 2);
    accessors[positions]["min"] = json!([-0.5, 0.0, 0.0]);
    accessors[positions]["max"] = json!([0.5, 0.8, 0.0]);
    accessors[morph_positions]["min"] = json!([0.0, 0.0, 0.0]);
    accessors[morph_positions]["max"] = json!([0.0, 0.6, 0.0]);
    accessors[times]["min"] = json!([0.0]);
    accessors[times]["max"] = json!([1.0]);
    let document = json!({
        "asset": { "version": "2.0", "generator": "AGE PLAN-177 test fixture" },
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": views,
        "accessors": accessors,
        "scene": 0,
        "scenes": [{ "nodes": [0, 1] }],
        "nodes": [
            { "name": "Surface", "mesh": 0, "skin": 0, "weights": [0.1] },
            { "name": "Root joint", "children": [2] },
            { "name": "Tip joint", "translation": [0.0, 0.25, 0.0] }
        ],
        "meshes": [{
            "weights": [0.0],
            "primitives": [{
                "attributes": { "POSITION": positions, "NORMAL": normals, "JOINTS_0": joints, "WEIGHTS_0": weights },
                "indices": indices,
                "targets": [{ "POSITION": morph_positions, "NORMAL": morph_normals }]
            }]
        }],
        "skins": [{ "joints": [1, 2], "skeleton": 1, "inverseBindMatrices": bind }],
        "animations": [
            {
                "name": "Idle",
                "samplers": [{ "input": times, "output": idle }],
                "channels": [{ "sampler": 0, "target": { "node": 2, "path": "translation" } }]
            },
            {
                "name": "Reach",
                "samplers": [{ "input": times, "output": reach }, { "input": times, "output": morph_curve }],
                "channels": [
                    { "sampler": 0, "target": { "node": 2, "path": "translation" } },
                    { "sampler": 1, "target": { "node": 0, "path": "weights" } }
                ]
            }
        ]
    });
    (document, bin, joints_offset)
}
