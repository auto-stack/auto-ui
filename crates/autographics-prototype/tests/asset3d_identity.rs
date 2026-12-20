use agp::{
    asset3d::{
        geometry::Geometry,
        human::{
            base::{shapes::Shapes, BaseMesh},
            expression::{ExpressionPose, FacialPose},
            identity::{self, Features, Identity},
            Profile,
        },
        world::World,
        CompiledScene,
    },
    render3d::MeshStore,
    renderer::device::GpuDevice,
};
use serde_json::json;
use std::path::Path;

const DEMO: &str = "examples/asset3d/human_identity.age3d.at";

fn seeded(seed: u32) -> Profile {
    Profile {
        identity: Some(Identity::new(seed)),
        base_mesh: Some(BaseMesh::default()),
        ..Default::default()
    }
}

#[test]
fn reproducible_identity_is_independent_of_costume_and_resolution() {
    for seed in [0, 1, 628, 3322419, u32::MAX] {
        let profile = seeded(seed);
        let resolved = profile.resolve_identity().unwrap();
        assert!(resolved.identity.is_none());
        assert_eq!(json!(resolved), json!(resolved.resolve_identity().unwrap()));
        let clothed = Profile {
            garment: Some(Default::default()),
            base_mesh: Some(BaseMesh {
                subdivide: true,
                ..Default::default()
            }),
            native_face: true,
            ..profile
        }
        .resolve_identity()
        .unwrap();
        assert_eq!(json!(resolved.body), json!(clothed.body));
        assert_eq!(json!(resolved.face), json!(clothed.face));
        assert_eq!(resolved.shapes, clothed.shapes);
        assert_eq!(resolved.features, clothed.features);
        let locked = Profile {
            identity: Some(Identity {
                body: 0.,
                pigment: 0.,
                ..Identity::new(seed)
            }),
            features: Some(Features {
                chin: Some(-0.4),
                ..Default::default()
            }),
            shapes: Some(Shapes::default()),
            ..profile
        }
        .resolve_identity()
        .unwrap();
        assert_eq!(locked.face.skin, profile.face.skin);
        assert_eq!(locked.features.unwrap().chin, Some(-0.4));
        assert_eq!(locked.shapes, Some(Shapes::default()));
        assert_eq!(json!(locked.body), json!(profile.body));
    }
    let a = seeded(628);
    let b = a.resolve_identity().unwrap();
    let x = Geometry::Avatar(a).build().unwrap();
    let y = Geometry::Avatar(b).build().unwrap();
    let z = Geometry::Avatar(seeded(101)).build().unwrap();
    assert_eq!(x.source_sha256, y.source_sha256);
    assert_ne!(x.source_sha256, z.source_sha256);
    let (m, n, r) = (&x.meshes[0], &y.meshes[0], &z.meshes[0]);
    assert_eq!(m.positions, n.positions);
    assert_eq!(m.normals, n.normals);
    assert_ne!(m.positions, r.positions);
    assert_eq!(m.indices, r.indices);
    assert_eq!(m.visual.as_ref().unwrap().uv, r.visual.as_ref().unwrap().uv);
}

#[test]
fn invalid_combinations_fail_before_build() {
    let base = json!({"kind":"hm08"});
    for spec in [
        json!({"identity":{"seed":4}}),
        json!({"native_face":true}),
        json!({"garment":{}}),
        json!({"base_mesh":base,"identity":{"seed":1,"body":1.01}}),
        json!({"base_mesh":base,"identity":{"seed":1,"face":-0.05}}),
        json!({"base_mesh":base,"native_face":true,"portrait":{}}),
        json!({"base_mesh":base,"features":{"chin":1.2}}),
        json!({"base_mesh":base,"expressions":{},"features":{}}),
        json!({"base_mesh":base,"shapes":{"curvy":-1.}}),
        json!({"base_mesh":base,"garment":{"ease":0.2}}),
    ] {
        let profile = serde_json::from_value::<Profile>(spec.clone()).unwrap();
        assert!(profile.resolve_identity().is_err(), "{spec}");
    }
    for spec in [
        json!({"identity":{}}),
        json!({"identity":{"seed":-1}}),
        json!({"shapes":{"slim":1}}),
        json!({"features":{"chin2":0}}),
    ] {
        assert!(serde_json::from_value::<Profile>(spec).is_err());
    }
}

#[test]
fn seeded_recipe_roundtrip_and_fit_measurements() {
    let resolved = identity::resolve_recipe(Path::new(DEMO), "guide").unwrap();
    let avatar = &resolved["meshes"]["guide"];
    assert!(avatar.get("identity").is_none());
    assert_eq!(avatar["native_face"], true);
    assert_eq!(avatar["shapes"]["athletic"], 0.54);
    assert_eq!(avatar["features"]["chin"], -0.24);
    let scene = CompiledScene::from_slice(&serde_json::to_vec(&resolved).unwrap()).unwrap();
    let report = scene.stats().garment_fits.get("guide").unwrap();
    assert!(report.samples > 1000 && report.min_gap_mm > 0.);
    assert!(report.max_gap_mm > report.mean_gap_mm && report.mean_gap_mm > report.min_gap_mm);
    assert!(report.vertices > 1000 && report.triangles > 500 && report.seam_vertices > 0);
    let binding = scene.skin_binding(0).unwrap();
    assert_eq!(binding.geometry.targets.len(), 28);
    let n = binding.geometry.vertex_count;
    for t in &binding.geometry.targets[..24] {
        let deltas = t.positions.as_ref().unwrap();
        assert_eq!(deltas.len(), n);
        assert!(deltas[n - report.vertices..].iter().all(|d| *d == [0.; 3]));
    }
    for t in &binding.geometry.targets[24..26] {
        assert!(t.positions.as_ref().unwrap()[n - report.vertices..]
            .iter()
            .any(|d| d[1].abs() > 0.0001));
    }
}
#[test]
fn native_head_accepts_runtime_pose_overrides_and_reset() {
    let world = World::load(DEMO).unwrap();
    let gpu = GpuDevice::new().unwrap();
    let mut store = MeshStore::default();
    let mut instance = world.instantiate(&gpu, &mut store).unwrap();
    instance.reset().unwrap();
    let read = |i: &agp::asset3d::world::WorldInstance| {
        i.batches()[0]
            .deformation()
            .unwrap()
            .morph_weights()
            .to_vec()
    };
    let rest = read(&instance);
    instance
        .set_expression(
            "scene",
            Some(ExpressionPose {
                brow: 0.7,
                ..Default::default()
            }),
        )
        .unwrap();
    instance
        .set_facial_pose(
            "scene",
            Some(FacialPose {
                blink_left: 0.85,
                ..Default::default()
            }),
        )
        .unwrap();
    instance.animate(0.0).unwrap();
    let wink = read(&instance);
    assert_eq!(wink.len(), 28);
    assert!(wink[2] > 0.6 && wink[9] > 0.8 && wink[10] < 0.01);
    instance.animate(0.5).unwrap();
    assert!(read(&instance)[3] > 0.5);
    instance.reset().unwrap();
    assert_eq!(rest, read(&instance));
}
