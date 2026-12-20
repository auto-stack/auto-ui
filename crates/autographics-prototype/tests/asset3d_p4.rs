use agp::{
    asset3d::{
        geometry::Geometry,
        human::{
            base::{self, BaseMesh},
            Profile,
        },
        world::World,
        CompiledScene,
    },
    render3d::MeshStore,
    renderer::device::GpuDevice,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

fn profile(s: BaseMesh) -> Value {
    json!({"version":1,"meshes":{"unit":{"kind":"human","base_mesh":s}},
        "materials":{"fabric":{"roughness":0.7}},
        "rigs":{"player":{"template":"human","fit":"unit"}},
        "modules":{"person":{"rig":"player","clip":"walk","parts":[{"mesh":"unit","material":"fabric","skin":"auto"}]}},
        "root":[{"module":"person"}],
        "shots":[{"name":"test","eye":[0,1,3],"target":[0,1,0],"time":0.3}]})
}
#[test]
fn pinned_hm08_quad_topology_and_subdivision() {
    let data = include_bytes!("../src/asset3d/human/hm08.hmq");
    assert_eq!(format!("{:x}", Sha256::digest(data)), base::SHA256);
    assert_eq!(&data[..4], b"HMQ1");
    let number = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
    let (n, f, t) = (number(4), number(8), number(12));
    assert_eq!((n, f, t), (13380, 13378, 14517));
    let start = 256 + 24 * n + 4 * t;
    let mut edges = BTreeMap::<(u16, u16), usize>::new();
    for face in data[start..start + 8 * f].chunks_exact(8) {
        let q: Vec<_> = face
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        for i in 0..4 {
            let a = q[i];
            let b = q[(i + 1) % 4];
            assert!(a != b && (a as usize) < n);
            *edges.entry((a, b)).or_default() += 1;
        }
    }
    assert_eq!(edges.len(), 2 * 26756);
    for (&(a, b), &count) in &edges {
        assert_eq!(count, 1);
        assert_eq!(edges.get(&(b, a)), Some(&1));
    }
    let (bytes, report) =
        base::export(Path::new("examples/asset3d/human_p4.age3d.at"), "river").unwrap();
    assert_eq!(report["vertices"], 53514);
    assert_eq!(report["quads"], 53512);
    for k in [
        "boundary_edges",
        "orientation_conflicts",
        "non_manifold_edges",
        "degenerate_quads",
    ] {
        assert_eq!(report[k], 0, "{k}");
    }
    assert_eq!(report["landmarks"].as_object().unwrap().len(), 70);
    let s = std::str::from_utf8(&bytes).unwrap();
    let mut count = 0;
    for line in s.lines().filter(|l| l.starts_with("f ")) {
        assert_eq!(line.split_whitespace().count(), 5);
        count += 1;
    }
    assert_eq!(count, 53512);
}
#[test]
fn builds_distinct_sizes_and_poseable_hands() {
    let mut heights = vec![];
    for (stature, shoulders, pelvis, mass, tone, subdivide) in [
        (0.9, 0.85, 1.12, -0.35, -0.42, false),
        (1., 1., 1., 0., 0., false),
        (1.1, 1.14, 0.9, 0.41, 0.79, true),
    ] {
        let s = BaseMesh {
            stature,
            shoulders,
            pelvis,
            mass,
            tone,
            subdivide,
            ..Default::default()
        };
        let scene = CompiledScene::from_slice(&serde_json::to_vec(&profile(s)).unwrap()).unwrap();
        let rig = &scene.rigs()["player"];
        let bind = scene.skin_binding(0).unwrap();
        let geo = &bind.geometry;
        let mut active = [false; 70];
        for r in geo.influences.as_ref().unwrap() {
            assert!((r.weights.iter().sum::<f32>() - 1.).abs() < 1e-5);
            for (&i, &w) in r.joints.iter().zip(&r.weights) {
                assert!(i < 70 && (0.0..=1.).contains(&w));
                if w > 0. {
                    active[i as usize] = true;
                }
            }
        }
        for digit in 0..10 {
            for bone in 0..3 {
                assert!(active[30 + digit * 4 + bone]);
            }
        }
        for name in ["walk", "squat", "wave", "grip", "idle"] {
            let pose = rig.sample(name, 0.63).unwrap();
            assert!(bind.palette(&pose).unwrap().iter().all(|m| m.is_finite()));
        }
        let model = Geometry::Avatar(Profile {
            base_mesh: Some(s),
            ..Default::default()
        })
        .build()
        .unwrap();
        let m = &model.meshes[0];
        let uv = &m.visual.as_ref().unwrap().uv;
        assert_eq!(uv.len(), geo.vertex_count);
        assert!(uv.iter().flatten().all(|v| (0.0..=1.).contains(v)));
        let lo = m
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min);
        assert!(lo.abs() < 0.002, "ground {lo}");
        heights.push(
            m.positions
                .iter()
                .map(|p| p[1])
                .fold(f32::NEG_INFINITY, f32::max),
        );
    }
    assert!(heights[0] + 0.12 < heights[1] && heights[1] + 0.12 < heights[2]);
}
#[test]
fn extreme_shapes_reuse_render_topology_and_sample_facial_skin() {
    let mut reference = None;
    for (mass, tone, pelvis, shoulders, face_width) in [
        (-1., -1., 0.82, 1.18, 0.88),
        (0., 0., 1., 1., 1.),
        (1., 1., 1.18, 0.82, 1.12),
    ] {
        let s = BaseMesh {
            mass,
            tone,
            pelvis,
            shoulders,
            face_width,
            ..Default::default()
        };
        let mut recipe = profile(s);
        recipe["meshes"]["unit"]["skin_detail"] = json!({"size":512});
        CompiledScene::from_slice(&serde_json::to_vec(&recipe).unwrap()).unwrap();
        let model = Geometry::Avatar(Profile {
            base_mesh: Some(s),
            skin_detail: Some(Default::default()),
            ..Default::default()
        })
        .build()
        .unwrap();
        let m = &model.meshes[0];
        let uv = &m.visual.as_ref().unwrap().uv;
        let samples = uv
            .iter()
            .zip(&m.positions)
            .filter(|(t, v)| t[0] > 0.5 && t[1] < 0.30 && v[1] > 1.59 && v[2] > 0.05)
            .count();
        assert!(samples > 250, "native face samples {samples}");
        let topology = (m.indices.clone(), uv.clone());
        assert_eq!(reference.get_or_insert_with(|| topology.clone()), &topology);
    }
}
#[test]
fn rejects_invalid_shape_and_dynamics_before_upload() {
    for (k, v) in [
        ("pelvis", 1.2),
        ("shoulders", 0.2),
        ("stature", 1.4),
        ("tone", -2.0),
    ] {
        let mut recipe = profile(Default::default());
        recipe["meshes"]["unit"]["base_mesh"][k] = json!(v);
        assert!(CompiledScene::from_slice(&serde_json::to_vec(&recipe).unwrap()).is_err());
    }
    let mut recipe = profile(Default::default());
    recipe["meshes"]["unit"]["dynamics"] = json!({});
    assert!(CompiledScene::from_slice(&serde_json::to_vec(&recipe).unwrap()).is_err());
}
#[test]
fn secondary_motion_is_per_instance_survives_lod_and_rewinds() {
    let world = World::load("examples/asset3d/human_p4.age3d.at").unwrap();
    let gpu = GpuDevice::new().unwrap();
    let mut store = MeshStore::default();
    let mut w = world.instantiate(&gpu, &mut store).unwrap();
    let patches = |w: &agp::asset3d::world::WorldInstance| {
        let d = w.batches()[0].deformation().unwrap();
        assert_eq!(d.morph_weights().len(), 28);
        [0, 1].map(|slot| {
            let (start, rows) = d.patch(slot).unwrap();
            assert!(!rows.is_empty() && start + rows.len() <= d.geometry().vertex_count);
            assert!(rows.iter().flatten().flatten().all(|v| v.is_finite()));
            rows.to_vec()
        })
    };
    w.reset().unwrap();
    let initial = patches(&w);
    w.animate(0.13).unwrap();
    let second = patches(&w);
    for i in [0, 1] {
        assert_ne!(initial[i], second[i]);
    }
    w.animate(0.13).unwrap();
    assert_eq!(second, patches(&w));
    w.set_camera_eye([0., 1., 11.]).unwrap();
    w.animate(0.15).unwrap();
    assert_eq!(w.lod_selections()["scene"][0].level, 2);
    patches(&w);
    w.set_camera_eye([0., 1., 2.]).unwrap();
    w.reset().unwrap();
    assert_eq!(initial, patches(&w));
    assert_eq!(store.uploaded_count(), 3);
}
