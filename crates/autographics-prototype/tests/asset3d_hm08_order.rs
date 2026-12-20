//! HMQ1 has numeric joint slots and no name table. These names are pinned
//! independently of the generator so an accidental insertion fails by index.
use agp::asset3d::CompiledScene;
use serde_json::json;
use sha2::{Digest, Sha256};

const ORDER: [&str; 70] = [
    "pelvis",
    "spine",
    "chest",
    "neck",
    "head",
    "left_clavicle",
    "left_upper_arm",
    "left_forearm",
    "left_elbow_support",
    "left_forearm_twist",
    "left_hand",
    "left_thigh",
    "left_shin",
    "left_knee_support",
    "left_foot",
    "left_toe",
    "right_clavicle",
    "right_upper_arm",
    "right_forearm",
    "right_elbow_support",
    "right_forearm_twist",
    "right_hand",
    "right_thigh",
    "right_shin",
    "right_knee_support",
    "right_foot",
    "right_toe",
    "jaw",
    "left_eye",
    "right_eye",
    "left_index_proximal",
    "left_index_intermediate",
    "left_index_distal",
    "left_index_tip",
    "left_middle_proximal",
    "left_middle_intermediate",
    "left_middle_distal",
    "left_middle_tip",
    "left_ring_proximal",
    "left_ring_intermediate",
    "left_ring_distal",
    "left_ring_tip",
    "left_little_proximal",
    "left_little_intermediate",
    "left_little_distal",
    "left_little_tip",
    "left_thumb_metacarpal",
    "left_thumb_proximal",
    "left_thumb_distal",
    "left_thumb_tip",
    "right_index_proximal",
    "right_index_intermediate",
    "right_index_distal",
    "right_index_tip",
    "right_middle_proximal",
    "right_middle_intermediate",
    "right_middle_distal",
    "right_middle_tip",
    "right_ring_proximal",
    "right_ring_intermediate",
    "right_ring_distal",
    "right_ring_tip",
    "right_little_proximal",
    "right_little_intermediate",
    "right_little_distal",
    "right_little_tip",
    "right_thumb_metacarpal",
    "right_thumb_proximal",
    "right_thumb_distal",
    "right_thumb_tip",
];

#[test]
fn hmq1_order_matches_the_fitted_runtime_rig_in_both_directions() {
    // Same newline-delimited sequence as docs/research/age-hm08-bake.py.
    assert_eq!(
        format!("{:x}", Sha256::digest(ORDER.join("\n").as_bytes())),
        "7d389db9d6b53337d5b6b13d22b6dc460f98c8b6e33b015f1127697144959f71"
    );
    let recipe = json!({
        "version":1,
        "meshes":{"unit":{"kind":"human","base_mesh":{"kind":"hm08"}}},
        "materials":{"fabric":{"roughness":0.7}},
        "rigs":{"player":{"template":"human","fit":"unit"}},
        "modules":{"person":{"rig":"player","clip":"grip",
            "parts":[{"mesh":"unit","material":"fabric","skin":"auto"}]}},
        "root":[{"module":"person"}],
        "shots":[{"name":"test","eye":[0,1,3],"target":[0,1,0]}]
    });
    let scene = CompiledScene::from_slice(&serde_json::to_vec(&recipe).unwrap()).unwrap();
    let rig = &scene.rigs()["player"];
    assert_eq!(rig.bone_count(), ORDER.len());
    for (i, name) in ORDER.into_iter().enumerate() {
        assert_eq!(rig.bone_name(i), Some(name), "HMQ1 joint {i}");
        assert_eq!(rig.bone_index(name), Some(i), "HMQ1 joint {name}");
    }
}

#[test]
fn baked_rows_use_only_body_joints_and_sum_to_full_weight() {
    let bytes = include_bytes!("../src/asset3d/human/hm08.hmq");
    assert_eq!(&bytes[..4], b"HMQ1");
    let n = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    // Header, 20 digit anchors and n positions precede u8x4 joint IDs.
    let ids = 16 + 20 * 12 + n * 12;
    let weights = ids + 4 * n;
    let mut active = [false; ORDER.len()];
    for row in 0..n {
        let mut total = 0u32;
        for k in 4 * row..4 * row + 4 {
            let slot = bytes[ids + k] as usize;
            assert!(slot < ORDER.len(), "row {row} references joint {slot}");
            let offset = weights + 2 * k;
            let weight = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
            active[slot] |= weight != 0;
            total += u32::from(weight);
        }
        assert_eq!(total, 65535, "HMQ1 weight row {row}");
    }
    for (name, used) in ORDER.into_iter().zip(active) {
        // Support links and eyeballs are assigned by the runtime. Fingertip
        // markers terminate the chains and never receive surface weights.
        let runtime_only =
            name.ends_with("_support") || name.ends_with("_eye") || name.ends_with("_tip");
        assert_eq!(used, !runtime_only, "HMQ1 vertex assignment for {name}");
    }
}
