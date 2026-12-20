use agp::{
    asset3d::{
        human::{
            expression::{self, ExpressionPose, FacialPose, Performance},
            Profile,
        },
        world::World,
        CompiledScene,
    },
    render3d::MeshStore,
    renderer::device::GpuDevice,
};
use serde_json::json;
const P3: &str = "examples/asset3d/human_p3.age3d.at";

#[test]
fn channel_order_and_facial_limits_are_stable() {
    let p = Profile {
        portrait: Some(Default::default()),
        anatomy: Some(Default::default()),
        ..Default::default()
    };
    assert_eq!(
        expression::channels(p),
        [
            "blink",
            "smile",
            "brow",
            "jaw_open",
            "pucker",
            "frown",
            "squint",
            "sneer",
            "cheek_puff",
            "blink_left",
            "blink_right",
            "brow_down",
            "left_elbow",
            "right_elbow",
            "left_knee",
            "right_knee"
        ]
    );
    assert!(expression::channels(Profile::default()).is_empty());
    let peak = FacialPose {
        jaw_open: 1.,
        blink_left: 1.,
        ..Default::default()
    };
    let perf = Performance {
        peak,
        ..Default::default()
    };
    assert_eq!(perf.sample(0.), FacialPose::default());
    assert_eq!(perf.sample(1.), peak);
    assert!(FacialPose {
        pucker: -0.01,
        ..peak
    }
    .validate()
    .is_err());
    assert!(FacialPose {
        brow_down: f32::NAN,
        ..peak
    }
    .validate()
    .is_err());
}

#[test]
fn rejects_unusable_surface_or_animation_before_mesh_upload() {
    for invalid in [
        json!({"performance":{}}),
        json!({"portrait":{"chin":-1}}),
        json!({"groom":{"density":2}}),
        json!({"complexion":{"moisture":1.1}}),
        json!({"anatomy":{"chest":4}}),
        json!({"portrait":{},"performance":{"period":0}}),
        json!({"portrait":{},"performance":{"rest":{"sneer":1.2}}}),
    ] {
        let mut mesh = invalid;
        mesh["kind"] = json!("human");
        let doc = json!({"version":1,"meshes":{"person":mesh},"materials":{"fabric":{}},
        "root":[{"mesh":"person","material":"fabric"}],"shots":[{"name":"test","eye":[0,1,3],"target":[0,1,0]}]});
        let result = CompiledScene::from_slice(&serde_json::to_vec(&doc).unwrap());
        assert!(result.is_err(), "{doc}");
    }
}

#[test]
fn world_drives_sixteen_targets_and_preserves_manual_controls_across_lods() {
    let world = World::load(P3).unwrap();
    let gpu = GpuDevice::new().unwrap();
    let mut store = MeshStore::default();
    let mut w = world.instantiate(&gpu, &mut store).unwrap();
    let get = |w: &agp::asset3d::world::WorldInstance| {
        w.batches()[0]
            .deformation()
            .unwrap()
            .morph_weights()
            .to_vec()
    };
    assert_eq!(get(&w).len(), 16);
    let g = w.batches()[0].deformation().unwrap().geometry();
    for (i, t) in g.targets.iter().enumerate() {
        for d in [&t.positions, &t.normals] {
            let rows = d.as_ref().unwrap();
            assert_eq!(rows.len(), g.vertex_count);
            assert!(rows.iter().flatten().all(|v| v.is_finite()));
            assert!(
                rows.iter().flatten().any(|v| v.abs() > 1e-6),
                "inactive channel {i}"
            );
        }
    }
    let m = &w.batches()[0].maps;
    let a = &m.albedo.as_ref().unwrap();
    let orm = &m.roughness.as_ref().unwrap();
    assert!(a.rgba.chunks_exact(4).any(|p| p[3] < 128));
    assert!(orm.rgba.chunks_exact(4).any(|p| p[2] > 10 && p[3] > 50));
    assert!(w.batches()[0].double_sided && w.batches()[0].alpha_mask);
    w.animate(1.).unwrap();
    assert!((get(&w)[3] - 0.97).abs() < 1e-4);
    w.set_expression(
        "scene",
        Some(ExpressionPose {
            blink: 0.75,
            smile: 1.,
            brow: 1.,
        }),
    )
    .unwrap();
    w.set_facial_pose(
        "scene",
        Some(FacialPose {
            blink_left: 1.,
            squint: 1.,
            jaw_open: 0.28,
            frown: 1.,
            brow_down: 1.,
            ..Default::default()
        }),
    )
    .unwrap();
    for (i, d) in [2., 5., 10.].iter().enumerate() {
        w.set_camera_eye([0., 1., *d]).unwrap();
        w.animate(0.5).unwrap();
        let weights = get(&w);
        assert_eq!(weights.len(), 16);
        assert_eq!(&weights[..4], &[0.75, 0., 0., 0.28]);
        assert_eq!(weights[9], 0.25);
        assert_eq!(weights[6], 0.);
        assert_eq!(w.lod_selections()["scene"][0].level, i);
    }
    w.reset().unwrap();
    assert_eq!(get(&w)[3], 0.);
    w.play("scene", "squat", 0., 0.).unwrap();
    w.animate(1.).unwrap();
    let weights = get(&w);
    assert!(weights[14] > 0.1 && weights[15] > 0.1, "{weights:?}");
    assert_eq!(store.uploaded_count(), 3);
}
