use agp::{
    asset3d::{
        binding::{BindingHints, Region, SkinBinding, SkinMode},
        figures::{Body, Outfit},
        geometry::Geometry,
        rig_glb,
        templates::BodyPlan,
        CompiledScene,
    },
    assets::glb::DeformAsset,
};
use glam::Vec3;
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};

fn lab() -> &'static Path {
    Path::new("examples/asset3d/character_lab.age3d.at")
}

fn hints(glb: &[u8]) -> BindingHints {
    let bytes = gltf::Glb::from_slice(glb).unwrap();
    let doc: Value = serde_json::from_slice(&bytes.json).unwrap();
    serde_json::from_value(doc["meshes"][0]["extras"]["age_binding_v1"].clone()).unwrap()
}

// The glTF loader normalizes all external rows in f64 before converting to f32.
// The exported rows themselves must still equal the original recipe weights.
fn compare_rows(skin: &SkinBinding, bytes: &[u8]) {
    let file = DeformAsset::from_glb(bytes).unwrap();
    let rows = skin.geometry.influences.as_ref().unwrap();
    let imported = file.meshes[0].primitives[0]
        .as_ref()
        .unwrap()
        .influences
        .as_ref()
        .unwrap();
    let raw = gltf::Gltf::from_slice(bytes).unwrap();
    let primitive = raw.meshes().next().unwrap().primitives().next().unwrap();
    let reader = primitive.reader(|_| raw.blob.as_deref());
    let weights = reader.read_weights(0).unwrap().into_f32();
    assert_eq!(rows.len(), imported.len());
    assert_eq!(rows.len(), weights.len());
    for (i, ((a, b), w)) in rows.iter().zip(imported).zip(weights).enumerate() {
        assert_eq!(a.joints, b.joints, "joints at vertex {i}");
        assert_eq!(a.weights, w, "raw weights at vertex {i}");
        let total = w.iter().map(|&x| x as f64).sum::<f64>();
        assert_eq!(
            b.weights,
            w.map(|x| (x as f64 / total) as f32),
            "normalized vertex {i}"
        );
    }
}

#[test]
fn equipped_technician_preserves_rigid_parts_in_both_binding_paths() {
    let bytes = rig_glb::figure_glb(BodyPlan::Humanoid).unwrap();
    let parts = hints(&bytes);
    let animated = rig_glb::bind_glb(&bytes, BodyPlan::Humanoid, &BTreeMap::new()).unwrap();
    let scene = CompiledScene::load("examples/asset3d/humanoid.age3d.json").unwrap();
    let mesh = &agp::asset3d::figures::build(BodyPlan::Humanoid)
        .unwrap()
        .meshes[0];
    let rig = &scene.rigs()["actor"];
    let skin = scene.skin_binding(0).unwrap();
    let rows = skin.geometry.influences.as_ref().unwrap();
    compare_rows(skin, &animated);
    assert_eq!(
        parts.regions.iter().map(|r| r.count).sum::<usize>(),
        rows.len()
    );
    let mut checks = 0;
    for part in &parts.regions {
        let joints = part
            .bones
            .iter()
            .map(|s| rig.bone_index(s).unwrap() as u16)
            .collect::<Vec<_>>();
        let range = part.first..part.first + part.count;
        for row in &rows[range.clone()] {
            for (w, j) in row.weights.iter().zip(row.joints) {
                assert!(
                    *w == 0. || joints.contains(&j),
                    "unexpected bone in {}",
                    part.name
                );
            }
            if joints.len() == 1 {
                assert_eq!(row.weights, [1., 0., 0., 0.]);
            }
        }
        if joints.len() != 1 {
            continue;
        }
        checks += 1;
        for clip in ["walk", "wave"] {
            for t in [0.0, 0.22, 0.48, 0.75, 1.04] {
                let m = skin.palette(&rig.sample(clip, t).unwrap()).unwrap()[joints[0] as usize];
                for pair in mesh.positions[range.clone()].windows(2) {
                    let a = Vec3::from_array(pair[0]);
                    let b = Vec3::from_array(pair[1]);
                    let delta =
                        m.transform_point3(a).distance(m.transform_point3(b)) - a.distance(b);
                    assert!(delta.abs() < 0.0001, "{} deformed {delta} m", part.name);
                }
            }
        }
    }
    assert!(checks >= 28 && skin.mixed_vertices > 300);
}

#[test]
fn profiles_reuse_topology_and_atlas_and_fit_bones_on_both_paths() {
    let scene = CompiledScene::load(lab()).unwrap();
    assert_eq!(scene.stats().skinned_draws, 6);
    let packed = CompiledScene::from_slice(scene.packed()).unwrap();
    assert_eq!(packed.packed(), scene.packed());
    for (start, group, outfit) in [(0, "survey", Outfit::Survey), (3, "rescue", Outfit::Rescue)] {
        let mut layout = None;
        for (i, (name, height, fraction)) in [
            ("swift", 1.58, 0.48),
            ("core", 1.8, 0.51),
            ("summit", 2.02, 0.535),
        ]
        .into_iter()
        .enumerate()
        {
            let key = format!("{group}_{name}");
            let input = rig_glb::recipe_figure_glb(lab(), &key).unwrap();
            let extras = hints(&input);
            assert_eq!(extras.landmarks.len(), 22);
            let rig = &scene.rigs()[&key];
            assert!((extras.landmarks["pelvis"][1] - height * fraction).abs() < 1e-5);
            for (bone, xyz) in &extras.landmarks {
                let at = rig.sample("", 0.).unwrap()[rig.bone_index(bone).unwrap()]
                    .w_axis
                    .truncate();
                assert!(at.abs_diff_eq(Vec3::from_array(*xyz), 1e-5));
            }
            let raw = gltf::Gltf::from_slice(&input).unwrap();
            let prim = raw.meshes().next().unwrap().primitives().next().unwrap();
            let reader = prim.reader(|_| raw.blob.as_deref());
            let uv = reader
                .read_tex_coords(0)
                .unwrap()
                .into_f32()
                .collect::<Vec<_>>();
            let pos = reader.read_positions().unwrap().collect::<Vec<_>>();
            assert!(uv.iter().flatten().all(|&v| v > 0. && v < 1.));
            assert!((pos.iter().map(|p| p[1]).fold(0., f32::max) - height).abs() < 1e-5);
            let index = reader
                .read_indices()
                .unwrap()
                .into_u32()
                .collect::<Vec<_>>();
            let atlas = (index, uv);
            if let Some(old) = &layout {
                assert_eq!(&atlas, old);
            } else {
                layout = Some(atlas);
            }
            let out = rig_glb::bind_glb(&input, BodyPlan::Humanoid, &Default::default()).unwrap();
            let a = scene.skin_binding(start + i).unwrap();
            let b = packed.skin_binding(start + i).unwrap();
            assert_eq!(a.geometry, b.geometry);
            compare_rows(a, &out);
            let rest = a.palette(&rig.sample("", 0.).unwrap()).unwrap();
            assert!(rest
                .iter()
                .all(|m| m.abs_diff_eq(glam::Mat4::IDENTITY, 1e-5)));
        }
        for height in [1.5, 2.1] {
            let model = Geometry::Technician {
                body: Body {
                    height,
                    leg_fraction: 0.55,
                    depth: 1.2,
                    shoulders: 0.85,
                    arm_length: 1.15,
                },
                outfit,
            }
            .build()
            .unwrap();
            assert!(model.meshes[0]
                .normals
                .iter()
                .all(|n| (Vec3::from_array(*n).length() - 1.).abs() < 1e-5));
        }
    }
}

#[test]
fn external_region_sidecar_round_trips_and_rejects_split_triangles() {
    let base = rig_glb::figure_glb(BodyPlan::Humanoid).unwrap();
    let info = hints(&base);
    let mut replacement = BindingHints {
        plan: BodyPlan::Humanoid,
        regions: vec![info
            .regions
            .iter()
            .find(|p| p.name == "belt_buckle")
            .unwrap()
            .clone()],
        landmarks: BTreeMap::new(),
    };
    replacement.regions[0].bones = vec!["spine".to_owned()];
    let edited = rig_glb::bind_glb_with_hints(&base, &replacement).unwrap();
    assert_eq!(hints(&edited).regions, replacement.regions);
    let report = agp::asset3d::mesh_audit::inspect(&edited).unwrap();
    assert_eq!(report["bindings"][0]["hints"], json!(replacement));
    let model = DeformAsset::from_glb(&edited).unwrap();
    let rows = model.meshes[0].primitives[0]
        .as_ref()
        .unwrap()
        .influences
        .as_ref()
        .unwrap();
    let p = &replacement.regions[0];
    for v in &rows[p.first..p.first + p.count] {
        assert_eq!(v.joints[0], 1);
        assert_eq!(v.weights[0], 1.);
    }
    replacement.regions[0].count -= 1;
    assert!(rig_glb::bind_glb_with_hints(&base, &replacement)
        .unwrap_err()
        .contains("splits a triangle"));
}

#[test]
fn region_checks_reject_incomplete_or_ambiguous_assignments() {
    let scene = CompiledScene::load("examples/asset3d/humanoid.age3d.json").unwrap();
    let rig = &scene.rigs()["actor"];
    let points = [[0., 0., 0.], [0.1, 0., 0.], [0., 0.1, 0.]];
    let bind = |regions: &[Region]| {
        SkinBinding::bind_regions(rig, &points, &[0, 1, 2], SkinMode::Auto, regions)
    };
    let part = Region {
        name: "case".into(),
        first: 0,
        count: 3,
        bones: vec!["head".into()],
    };
    assert!(bind(std::slice::from_ref(&part)).is_ok());
    for bad in [
        Region {
            count: 2,
            ..part.clone()
        },
        Region {
            first: usize::MAX,
            ..part.clone()
        },
        Region {
            bones: vec!["missing".into()],
            ..part.clone()
        },
        Region {
            bones: vec!["head".into(), "head".into()],
            ..part.clone()
        },
        Region {
            bones: vec!["head_tip".into(), "left_toe_tip".into()],
            ..part.clone()
        },
    ] {
        assert!(bind(&[bad]).is_err());
    }
    assert!(bind(&[
        part.clone(),
        Region {
            name: "other".into(),
            ..part
        }
    ])
    .is_err());
    let bytes = rig_glb::figure_glb(BodyPlan::Humanoid).unwrap();
    assert!(rig_glb::bind_glb(&bytes, BodyPlan::Quadruped, &BTreeMap::new()).is_err());
}

#[test]
fn profile_errors_locate_the_bad_dimension_and_user_landmarks_take_priority() {
    let scene = CompiledScene::load(lab()).unwrap();
    let mut value: Value = serde_json::from_slice(scene.packed()).unwrap();
    value["rigs"]["survey_core"]["landmarks"] = json!({"left_forearm":[0.48,1.34,0.03]});
    let rig = CompiledScene::from_slice(&serde_json::to_vec(&value).unwrap()).unwrap();
    let rig = &rig.rigs()["survey_core"];
    let joint = rig.sample("", 0.).unwrap()[rig.bone_index("left_forearm").unwrap()];
    assert!(joint
        .w_axis
        .truncate()
        .abs_diff_eq(Vec3::new(0.48, 1.34, 0.03), 1e-6));
    value["meshes"]["survey_core"]["body"]["height"] = json!(2.7);
    let err = CompiledScene::from_slice(&serde_json::to_vec(&value).unwrap())
        .err()
        .unwrap();
    assert!(
        err.contains("survey_core") && err.contains("body.height"),
        "{err}"
    );
}
