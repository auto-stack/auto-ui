use agp::asset3d::{
    geometry::Geometry,
    human::{Body, Face, Hair, Outfit},
    mesh_audit, motion_budget, rig_glb,
    templates::BodyPlan,
    CompiledScene,
};
use glam::{Mat4, Vec3};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const LAB: &str = "examples/asset3d/human_lab.age3d.at";
fn scene(body: Body, face: Face, outfit: Outfit) -> Result<CompiledScene, String> {
    let doc = json!({"version":1,"meshes":{"person":Geometry::Human{body,face,outfit}},
      "rigs":{"pilot":{"template":"human","fit":"person"}},
      "materials":{"suit":{"roughness":0.72}},
      "modules":{"actor":{"rig":"pilot","clip":"walk","parts":[{"mesh":"person","material":"suit","skin":"auto"}]}},
      "root":[{"module":"actor"}],"shots":[{"name":"front","eye":[0,1,3],"target":[0,1,0]}]});
    CompiledScene::from_slice(&serde_json::to_vec(&doc).unwrap())
}

#[test]
fn one_topology_per_design_across_profiles_and_valid_template_weights() {
    let small = Body {
        height: 1.52,
        waist: 0.84,
        shoulders: 0.86,
        arm_length: 0.87,
        leg_fraction: 0.47,
        depth: 0.85,
    };
    let tall = Body {
        height: 2.08,
        waist: 1.2,
        shoulders: 1.16,
        arm_length: 1.14,
        leg_fraction: 0.56,
        depth: 1.18,
    };
    let mut shared = None;
    for outfit in [Outfit::Field, Outfit::Transit] {
        let mut topology = None;
        for body in [small, Body::default(), tall] {
            let face = Face::default();
            let m = Geometry::Human { body, face, outfit }
                .build()
                .unwrap()
                .meshes
                .remove(0);
            let scene = scene(body, face, outfit).unwrap();
            let r = &scene.rigs()["pilot"];
            let skin = scene.skin_binding(0).unwrap();
            let rows = skin.geometry.influences.as_ref().unwrap();
            assert_eq!(r.bone_count(), 70);
            assert_eq!(m.positions.len(), rows.len());
            assert!(m
                .normals
                .iter()
                .all(|n| Vec3::from_array(*n).is_normalized()));
            assert!(rows.iter().all(|w| w.joints.iter().all(|&j| j < 70)
                && (w.weights.iter().sum::<f32>() - 1.).abs() < 1e-5));
            let uv = m.visual.unwrap().uv;
            assert!(uv.iter().flatten().all(|&x| x > 0. && x < 1.));
            if let Some((idx, v, weights)) = &topology {
                assert!(&m.indices == idx && &uv == v && weights == rows);
            } else {
                topology = Some((m.indices, uv, rows.clone()));
            }
            let rest = r.sample("", 0.).unwrap();
            let hip = rest[0].w_axis.y;
            assert!((hip - body.height * body.leg_fraction).abs() < 1e-5);
            assert!(skin
                .palette(&rest)
                .unwrap()
                .iter()
                .all(|p| p.abs_diff_eq(Mat4::IDENTITY, 1e-5)));
            for clip in r.clip_names() {
                for t in [0., 0.125, 0.72, 1., 1.62, 2.] {
                    let pose = r.sample(clip, t).unwrap();
                    for (i, j) in pose.iter().enumerate().skip(1) {
                        let parent = r.parent_index(i).unwrap();
                        let length = |v: Mat4, b: Mat4| (v.w_axis - b.w_axis).length();
                        assert!(
                            (length(*j, pose[parent]) - length(rest[i], rest[parent])).abs() < 1e-5,
                            "{clip} {:?}",
                            r.bone_name(i)
                        );
                    }
                }
            }
            if body.height == 1.8 {
                if let Some(ref poses) = shared {
                    assert_eq!(&rest, poses);
                } else {
                    shared = Some(rest);
                }
            }
        }
    }
}

#[test]
fn sole_contact_on_steps_and_in_place_walk_compensated_by_travel() {
    let c = CompiledScene::load(LAB).unwrap();
    assert_eq!(c.stats().skinned_draws, 6);
    let mut max_error = 0f32;
    for r in c.rigs().values() {
        let rest = r.sample("", 0.).unwrap();
        let stride = 0.55 * rest[0].w_axis.y / 0.936;
        for side in [0, 1] {
            let foot = r.bone_index(["left_foot", "right_foot"][side]).unwrap();
            let p = rest[foot].w_axis.truncate();
            for k in 0..=60 {
                let u = (k as f32 / 60. + side as f32) * 0.5;
                let w = r.sample("walk", 1.2 * u).unwrap();
                let expected = p + Vec3::Z * stride * (0.25 - (k as f32 / 120.));
                max_error = max_error.max(expected.distance(w[foot].w_axis.truncate()));
                for (clip, g) in [
                    ("squat", [0., 0.]),
                    ("idle", [0.145, -0.02]),
                    ("grip", [-0.12, 0.09]),
                ] {
                    let pose = r.sample_on_ground(clip, 2. * u, g).unwrap();
                    let target = Mat4::from_translation(p + Vec3::Y * g[side]);
                    assert!(pose[foot].abs_diff_eq(target, 0.0001));
                }
            }
        }
        assert!(r.sample_on_ground("idle", 0., [f32::NAN, 0.]).is_err());
    }
    assert!(max_error < 0.0001, "sole deviation {max_error} m");
    eprintln!("Maximum stance error {} mm", 1000. * max_error);
    let rebuilt = CompiledScene::from_slice(c.packed()).unwrap();
    assert_eq!(c.packed(), rebuilt.packed());
}

#[test]
fn human_glb_and_atom_weights_match_and_stale_vertices_are_rejected() {
    let src = rig_glb::figure_glb(BodyPlan::Human).unwrap();
    let bytes = rig_glb::bind_glb(&src, BodyPlan::Human, &BTreeMap::new()).unwrap();
    let report = mesh_audit::inspect(&bytes).unwrap();
    let p = &report["primitives"][0];
    assert_eq!(p["unused_vertices"], 0);
    assert_eq!(p["degenerate_triangles"], 0);
    assert_eq!(p["by_position"]["non_manifold_edges"], 0);
    assert_eq!(p["weights"]["abnormal_vertices"], 0);
    assert_eq!(p["uv"]["zero_area_triangles"], 0);
    assert_eq!(p["uv"]["reuse_hint"], false);
    let motion = motion_budget::inspect(&bytes).unwrap();
    assert_eq!(motion["fits"], true);
    assert_eq!(motion["clip_count"], 5);
    let asset = gltf::Gltf::from_slice(&bytes).unwrap();
    let prim = asset.meshes().next().unwrap().primitives().next().unwrap();
    let reader = prim.reader(|_| asset.blob.as_deref());
    let c = scene(Default::default(), Default::default(), Default::default()).unwrap();
    let skin = c.skin_binding(0).unwrap();
    let rows = skin.geometry.influences.as_ref().unwrap();
    assert!(reader
        .read_weights(0)
        .unwrap()
        .into_f32()
        .eq(rows.iter().map(|w| w.weights)));
    assert!(reader
        .read_joints(0)
        .unwrap()
        .into_u16()
        .eq(rows.iter().map(|w| w.joints)));
    let mut raw = gltf::Glb::from_slice(&src).unwrap();
    raw.bin.as_mut().unwrap().to_mut()[0..4].copy_from_slice(&0.02f32.to_le_bytes());
    assert!(
        rig_glb::bind_glb(&raw.to_vec().unwrap(), BodyPlan::Human, &BTreeMap::new())
            .unwrap_err()
            .contains("geometry")
    );
}

#[test]
fn world_ground_override_is_per_actor_and_resettable() {
    use agp::{asset3d::world::World, render3d::MeshStore, renderer::device::GpuDevice};
    let gpu = GpuDevice::new().unwrap();
    let scene = World::load(LAB).unwrap();
    let mut world = scene.instantiate(&gpu, &mut MeshStore::default()).unwrap();
    let left = world.joint("scene", "left_foot").unwrap();
    let right = world.joint("scene", "right_foot").unwrap();
    let left_tip = world.joint("scene", "left_index_tip").unwrap();
    let right_tip = world.joint("scene", "right_index_tip").unwrap();
    world
        .set_joint_rotation("scene", "left_index_proximal", Some([0., 0., -60.]))
        .unwrap();
    world.animate(0.).unwrap();
    let bent = world.joint("scene", "left_index_tip").unwrap();
    assert!((bent.w_axis - left_tip.w_axis).length() > 0.04);
    assert_eq!(right_tip, world.joint("scene", "right_index_tip").unwrap());
    assert!(world
        .set_joint_rotation("scene", "left_eye", Some([361., 0., 0.]))
        .is_err());
    assert!(world
        .set_joint_rotation("scene", "unknown", Some([0.; 3]))
        .is_err());
    world.animate(0.).unwrap();
    assert_eq!(world.joint("scene", "left_index_tip").unwrap(), bent);
    world
        .set_joint_rotation("scene", "left_index_proximal", None)
        .unwrap();
    world.animate(0.).unwrap();
    assert_eq!(world.joint("scene", "left_index_tip").unwrap(), left_tip);
    world.set_foot_ground("scene", Some([0.12, 0.])).unwrap();
    world.animate(0.).unwrap();
    let adjusted = world.joint("scene", "left_foot").unwrap();
    assert!((adjusted.w_axis.y - left.w_axis.y - 0.12).abs() < 1e-5);
    assert!(world
        .joint("scene", "right_foot")
        .unwrap()
        .abs_diff_eq(right, 1e-5));
    assert!(world.set_foot_ground("scene", Some([1., 0.])).is_err());
    world.animate(0.).unwrap();
    assert!(world
        .joint("scene", "left_foot")
        .unwrap()
        .abs_diff_eq(adjusted, 1e-5));
    world.reset().unwrap();
    assert!(world
        .joint("scene", "left_foot")
        .unwrap()
        .abs_diff_eq(left, 1e-5));
}

#[test]
fn invalid_profile_and_unrelated_mesh_fail_before_render() {
    assert!(scene(
        Body {
            waist: 2.,
            ..Default::default()
        },
        Default::default(),
        Outfit::Field
    )
    .err()
    .unwrap()
    .contains("body.waist"));
    assert!(scene(
        Default::default(),
        Face {
            blink: 2.,
            hair: Hair::Shaved,
            ..Default::default()
        },
        Outfit::Transit
    )
    .err()
    .unwrap()
    .contains("face.blink"));
    let doc: Value = serde_json::from_slice(CompiledScene::load(LAB).unwrap().packed()).unwrap();
    let mut copy = doc.clone();
    copy["rigs"]["kai_field"]["fit"] = json!("block");
    assert!(CompiledScene::from_slice(&serde_json::to_vec(&copy).unwrap()).is_err());
    let mut copy = doc;
    copy["rigs"]["kai_field"]["clips"] =
        json!({"bad":{"duration":1,"tracks":[],"foot_ik":{"ground":[0.8,0]}}});
    assert!(CompiledScene::from_slice(&serde_json::to_vec(&copy).unwrap()).is_err());
}
