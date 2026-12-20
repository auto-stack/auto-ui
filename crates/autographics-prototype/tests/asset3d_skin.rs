use agp::asset3d::{
    binding::{auto_bind, SkinBinding, SkinMode},
    figures,
    rig::Rig,
    templates::BodyPlan,
    CompiledScene,
};
use glam::{Mat4, Vec3};
use serde_json::{json, Value};
use std::sync::Arc;

fn human() -> Value {
    serde_json::from_str(include_str!("../examples/asset3d/humanoid.age3d.json")).unwrap()
}
fn compile(doc: &Value) -> Result<CompiledScene, String> {
    CompiledScene::from_slice(&serde_json::to_vec(doc).unwrap())
}

#[test]
fn four_influence_bind_is_normalized_and_undeformed_at_rest() {
    for (plan, count) in [
        (BodyPlan::Humanoid, 22),
        (BodyPlan::Quadruped, 24),
        (BodyPlan::Vehicle, 11),
    ] {
        let model = figures::build(plan).unwrap();
        let m = &model.meshes[0];
        let (rig, skin) = auto_bind(plan, &m.positions, &m.indices, &Default::default()).unwrap();
        assert_eq!(rig.bone_count(), count);
        assert!(skin.palette(&[]).is_err());
        let rest = skin.palette(&rig.sample("", 0.).unwrap()).unwrap();
        assert!(rest.iter().all(|m| m.abs_diff_eq(Mat4::IDENTITY, 1e-5)));
        let weights = skin.geometry.influences.as_ref().unwrap();
        assert_eq!(weights.len(), m.positions.len());
        for v in weights {
            assert!(v.joints.iter().all(|&j| (j as usize) < count));
            assert!(v.weights.iter().all(|&w| (0.0..=1.0).contains(&w)));
            assert!((v.weights.iter().sum::<f32>() - 1.).abs() < 1e-5);
        }
        if plan == BodyPlan::Vehicle {
            assert_eq!(skin.mixed_vertices, 0);
            let moving = skin.palette(&rig.sample("drive", 0.23).unwrap()).unwrap();
            let body = rig.bone_index("body").unwrap();
            assert!(moving[body].abs_diff_eq(Mat4::IDENTITY, 1e-5));
            for tri in m.indices.chunks_exact(3) {
                let j = weights[tri[0] as usize].joints[0];
                assert!(tri.iter().all(|&i| weights[i as usize].joints[0] == j));
            }
            for wheel in [
                "front_left_wheel",
                "front_right_wheel",
                "rear_left_wheel",
                "rear_right_wheel",
            ] {
                let joint = rig.bone_index(wheel).unwrap();
                assert!(weights.iter().any(|w| w.joints[0] as usize == joint));
                assert!(!moving[joint].abs_diff_eq(Mat4::IDENTITY, 1e-5));
            }
        } else {
            assert!(skin.mixed_vertices > weights.len() / 10);
        }
    }
}

#[test]
fn elbow_surface_actually_follows_both_links() {
    let rig: Rig = serde_json::from_value(json!({"bones":[
        {"name":"upper"},{"name":"lower","parent":"upper","offset":[1,0,0]},
        {"name":"tip","parent":"lower","offset":[1,0,0]}],
        "clips":{"bend":{"duration":1,"tracks":[{"kind":"spin","bone":"lower","axis":[0,0,1]}]}}
    }))
    .unwrap();
    let points = [[0., 0., 0.], [1., 0.1, 0.], [2., 0., 0.]];
    let skin = SkinBinding::bind(&rig, &points, &[0, 1, 2], SkinMode::Smooth).unwrap();
    let v = &skin.geometry.influences.as_ref().unwrap()[1];
    let pose = skin.palette(&rig.sample("bend", 0.25).unwrap()).unwrap();
    let transformed = v
        .joints
        .into_iter()
        .zip(v.weights)
        .map(|(j, w)| pose[j as usize].transform_point3(points[1].into()) * w)
        .sum::<Vec3>();
    assert!(transformed.abs_diff_eq(Vec3::new(0.95, 0.05, 0.), 1e-5));
    let rigid = SkinBinding::bind(&rig, &points, &[0, 1, 2], SkinMode::Rigid).unwrap();
    assert_eq!(rigid.mixed_vertices, 0);
    assert!(SkinBinding::bind(&rig, &points, &[0, 1, 3], SkinMode::Smooth).is_err());
}

#[test]
fn repeated_actors_share_weights_and_pack_without_dense_data() {
    let mut doc = human();
    doc["root"][0]["repeat"] = json!({"count":3,"step":[2,0,0],"phase":0.19});
    doc["rigs"]["actor"]["landmarks"] = json!({"left_forearm":[0.5,1.34,0.]});
    doc["rigs"]["actor"]["clips"] =
        json!({"nod":{"duration":1,"tracks":[{"bone":"head","axis":[1,0,0],"amplitude":15}]}});
    let scene = compile(&doc).unwrap();
    assert_eq!(scene.stats().unique_skins, 1);
    assert_eq!(scene.stats().skinned_draws, 3);
    assert!(Arc::ptr_eq(
        &scene.skin_binding(0).unwrap().geometry,
        &scene.skin_binding(2).unwrap().geometry
    ));
    let rig = &scene.rigs()["actor"];
    assert!(rig.check_clip("nod").is_ok() && rig.check_clip("walk").is_ok());
    let i = rig.bone_index("left_forearm").unwrap();
    assert!(rig.sample("", 0.).unwrap()[i]
        .w_axis
        .truncate()
        .abs_diff_eq(Vec3::new(0.5, 1.34, 0.), 1e-5));
    assert!(scene.packed().len() < 4096);
    let rebuilt = CompiledScene::from_slice(scene.packed()).unwrap();
    assert_eq!(scene.packed(), rebuilt.packed());
    assert_eq!(
        scene.skin_binding(0).unwrap().geometry,
        rebuilt.skin_binding(0).unwrap().geometry
    );
}

#[test]
fn reject_bad_fits_and_conflicting_attachments() {
    let mut doc = human();
    doc["modules"]["player"]["parts"][0]["bone"] = json!("head");
    assert!(compile(&doc).err().unwrap().contains("without bone"));
    let mut doc = human();
    doc["rigs"]["actor"]["fit"] = json!("missing");
    assert!(compile(&doc).err().unwrap().contains("missing mesh"));
    let mut doc = human();
    doc["rigs"]["actor"]["landmarks"] = json!({"left_forearm":[99,9,9]});
    assert!(compile(&doc).err().unwrap().contains("landmark"));
    let mut doc = human();
    doc["root"][1]["skin"] = json!("auto");
    assert!(compile(&doc).err().unwrap().contains("skin"));
    let mut doc = human();
    doc["rigs"]["actor"] = json!({"template":"vehicle","fit":"model"});
    doc["meshes"]["model"] = json!({"kind":"box"});
    doc["modules"]["player"]["clip"] = json!("drive");
    assert!(compile(&doc)
        .err()
        .unwrap()
        .contains("separate indexed components"));
}

#[test]
fn quadruped_flank_stays_on_the_torso_during_a_stride() {
    let model = figures::build(BodyPlan::Quadruped).unwrap();
    let m = &model.meshes[0];
    let (rig, skin) = auto_bind(
        BodyPlan::Quadruped,
        &m.positions,
        &m.indices,
        &Default::default(),
    )
    .unwrap();
    let pose = skin.palette(&rig.sample("walk", 0.).unwrap()).unwrap();
    let spine = rig.bone_index("spine").unwrap();
    let mut checked = 0;
    for (&raw, v) in m
        .positions
        .iter()
        .zip(skin.geometry.influences.as_ref().unwrap())
    {
        let p = Vec3::from_array(raw);
        if p.x.abs() > 0.21 && (0.55..0.68).contains(&p.y) && (-0.08..0.16).contains(&p.z) {
            let transformed = v
                .joints
                .into_iter()
                .zip(v.weights)
                .map(|(j, w)| pose[j as usize].transform_point3(p) * w)
                .sum::<Vec3>();
            assert!(
                transformed.distance(pose[spine].transform_point3(p)) < 0.002,
                "flank drift at {p}"
            );
            checked += 1;
        }
    }
    assert!(checked > 100);
}

#[test]
fn single_4k_set_fits_budget() {
    let mut doc = human();
    doc["materials"]["studio"]["size"] = json!(4096);
    assert_eq!(
        compile(&doc).unwrap().stats().estimated_pbr_bytes,
        268435452
    );
    doc["materials"]["finish"]["preset"] = json!("painted_plaster");
    assert!(compile(&doc).err().unwrap().contains("budget"));
}
