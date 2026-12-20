use agp::{
    asset3d::{
        human::{
            detail::SkinDetail,
            expression::{ExpressionPose, Expressions},
        },
        lod::Lod,
        world::World,
        CompiledScene,
    },
    render3d::MeshStore,
    renderer::device::GpuDevice,
};
use serde_json::{json, Value};
use std::{collections::BTreeSet, sync::Arc};

const SAMPLE: &str = "examples/asset3d/human_p2.age3d.at";

#[test]
fn atlas_is_seeded_and_leaves_non_skin_charts_neutral() {
    let spec = SkinDetail {
        size: 512,
        ..Default::default()
    };
    let a = spec.bake().unwrap();
    assert_eq!(a, spec.bake().unwrap());
    let b = SkinDetail {
        seed: spec.seed + 1,
        ..spec
    }
    .bake()
    .unwrap();
    let albedo = a.albedo.unwrap();
    assert!(albedo.srgb);
    assert_ne!(albedo.sha256, b.albedo.unwrap().sha256);
    let norm = a.normal.unwrap();
    let orm = a.roughness.unwrap();
    assert!(!norm.srgb && !orm.srgb && a.ao_in_roughness_r);
    let mut active = 0;
    for (i, pix) in orm.rgba.chunks_exact(4).enumerate() {
        if i % 512 < 256 || i / 512 >= 154 {
            assert_eq!(pix, [255, 255, 0, 0]);
            assert_eq!(norm.rgba[4 * i..4 * i + 4], [128, 128, 255, 255]);
            assert_eq!(albedo.rgba[4 * i..4 * i + 4], [255; 4]);
        } else if pix[3] > 0 {
            active += 1;
        }
    }
    assert!(active > 10000);
    assert!(SkinDetail { size: 8192, ..spec }.bake().is_err());
    assert!(SkinDetail {
        pores: f32::NAN,
        ..spec
    }
    .validate()
    .is_err());
}
#[test]
fn boundaries_have_hysteresis_and_clock_is_deterministic() {
    let l = Lod {
        distances: [4., 8.],
        hysteresis: 0.1,
        ..Default::default()
    };
    assert_eq!(l.select(4.1, None), 1);
    assert_eq!(l.select(4.1, Some(0)), 0);
    assert_eq!(l.select(3.9, Some(1)), 1);
    assert_eq!(l.select(9., Some(0)), 2);
    assert_eq!(l.select(2., Some(2)), 0);
    assert!(Lod {
        ratios: [0.3, 0.5],
        ..l
    }
    .validate()
    .is_err());
    let e = Expressions {
        blink_period: 2.,
        ..Default::default()
    };
    assert_eq!(e.sample(0.), ExpressionPose::default());
    assert_eq!(e.sample(1.).blink, 1.);
    assert_eq!(e.sample(1.25).blink, 0.);
    assert_eq!(e.sample(1.), e.sample(5.));
}
#[test]
fn atom_roundtrip_preserves_attributes_and_avoids_embedded_pixels() {
    let scene = CompiledScene::load(SAMPLE).unwrap();
    let packed = scene.packed();
    assert!(packed.len() < 4096);
    let copy = CompiledScene::from_slice(packed).unwrap();
    assert_eq!(packed, copy.packed());
    assert_eq!(scene.stats().pbr_sets, 1);
    assert_eq!(scene.stats().estimated_pbr_bytes, 67108860);
    assert!(scene.stats().lod_vertices > 0 && scene.stats().lod_triangles > 0);
    let geometry = &scene.skin_binding(0).unwrap().geometry;
    assert_eq!(geometry.targets.len(), 3);
    assert_eq!(geometry, &copy.skin_binding(0).unwrap().geometry);
    for t in &geometry.targets {
        let d = t.positions.as_ref().unwrap();
        assert!(d.iter().any(|v| v.iter().any(|x| x.abs() > 0.001)));
        assert_eq!(d[0], [0.; 3]);
        assert_eq!(d.last().unwrap(), &[0.; 3]);
    }
    let original: Value = serde_json::from_slice(packed).unwrap();
    for (key, invalid) in [
        ("expressions", json!({"period":0})),
        ("skin_detail", json!({"size":1234})),
        ("lod", json!({"distances":[4,3]})),
        ("wardrobe", json!({"shoes":"unknown"})),
    ] {
        let mut value = original.clone();
        value["meshes"]["guide"][key] = invalid;
        assert!(CompiledScene::from_slice(&serde_json::to_vec(&value).unwrap()).is_err());
    }
    let mut conflict = original;
    conflict["materials"]["fabric"]["uv"] = json!([2, 2]);
    assert!(CompiledScene::from_slice(&serde_json::to_vec(&conflict).unwrap()).is_err());
}
#[test]
fn retained_world_changes_level_with_camera_and_keeps_expression_override() {
    let world = World::load(SAMPLE).unwrap();
    let gpu = GpuDevice::new().unwrap();
    let mut store = MeshStore::default();
    let mut w = world.instantiate(&gpu, &mut store).unwrap();
    let resident = w
        .resident_model_ids()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    assert_eq!(resident.len(), 3);
    assert_eq!(store.uploaded_count(), 3);
    let pose = ExpressionPose {
        smile: 0.63,
        brow: 0.27,
        blink: 0.6,
    };
    assert!(w
        .set_expression("scene", Some(ExpressionPose { blink: 2., ..pose }))
        .is_err());
    w.set_expression("scene", Some(pose)).unwrap();
    let first = w.batches()[0].maps.albedo.as_ref().unwrap().rgba.clone();
    let mut prev = usize::MAX;
    for (d, level) in [(2., 0), (5., 1), (10., 2)] {
        w.set_camera_eye([0., 1., d]).unwrap();
        w.animate(1.).unwrap();
        let lod = &w.lod_selections()["scene"][0];
        let b = &w.batches()[lod.batch];
        assert!(resident.contains(&b.mesh.0));
        assert_eq!(lod.level, level);
        assert!(lod.triangles < prev);
        prev = lod.triangles;
        assert!(Arc::ptr_eq(&first, &b.maps.albedo.as_ref().unwrap().rgba));
        let draw = b.deformation().unwrap();
        assert_eq!(draw.morph_weights(), pose.weights());
        let g = draw.geometry();
        assert_eq!(g.vertex_count, lod.vertices);
        let weights = g.influences.as_ref().unwrap();
        assert_eq!(weights.len(), lod.vertices);
        assert!(weights
            .iter()
            .all(|r| (r.weights.iter().sum::<f32>() - 1.).abs() < 1e-5));
        assert_eq!(g.targets.len(), 3);
        for t in &g.targets {
            assert_eq!(t.positions.as_ref().unwrap().len(), lod.vertices);
            assert_eq!(t.normals.as_ref().unwrap().len(), lod.vertices);
        }
    }
    w.reset().unwrap();
    w.animate(1.).unwrap();
    assert_eq!(w.batches()[0].deformation().unwrap().morph_weights()[0], 1.);
    assert_eq!(store.uploaded_count(), 3);
}
