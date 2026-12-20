use agp::{
    asset3d::{
        human::{
            detail::SkinDetail,
            expression::{Expressions, CHANNELS},
            Profile,
        },
        import,
        rig_glb::{bind_glb, human_glb},
        templates::BodyPlan,
    },
    assets::node_animation::deformation::DeformPhase,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("actor.glb"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn human_round_trip_preserves_skin_maps_and_synchronized_facial_channels() {
    let detail = SkinDetail {
        size: 512,
        ..Default::default()
    };
    // The close point falls between ordinary 30 Hz samples.
    let expressions = Expressions {
        blink_period: 0.91,
        blink_duration: 0.06,
        phase: 0.074,
        ..Default::default()
    };
    let profile = Profile {
        skin_detail: Some(detail),
        expressions: Some(expressions),
        ..Default::default()
    };
    let plain = human_glb(profile).unwrap();
    let source = gltf::Gltf::from_slice(&plain).unwrap();
    assert_eq!(source.images().len(), 3);
    assert_eq!(source.animations().len(), 0);
    assert_eq!(source.skins().len(), 0);
    let base = source.meshes().next().unwrap().primitives().next().unwrap();
    assert_eq!(base.morph_targets().len(), 0);
    let bytes = bind_glb(&plain, BodyPlan::Human, &Default::default()).unwrap();
    let glb = gltf::Glb::from_slice(&bytes).unwrap();
    let raw: Value = serde_json::from_slice(&glb.json).unwrap();
    assert_eq!(raw["meshes"][0]["extras"]["targetNames"], json!(CHANNELS));
    let weights = raw["meshes"][0]["weights"].as_array().unwrap();
    assert_eq!(weights.len(), CHANNELS.len());
    for (w, expected) in weights.iter().zip(expressions.sample(0.).weights()) {
        assert!((w.as_f64().unwrap() - f64::from(expected)).abs() < 1e-6);
    }
    assert_eq!(
        raw["meshes"][0]["primitives"][0]["targets"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    for image in raw["images"].as_array().unwrap() {
        let i = image["bufferView"].as_u64().unwrap() as usize;
        assert_eq!(raw["bufferViews"][i]["byteOffset"].as_u64().unwrap() % 4, 0);
        assert_eq!(image["mimeType"], "image/png");
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let temp = Temp(std::env::temp_dir().join(format!("age_p2_{}_{}", std::process::id(), stamp)));
    fs::create_dir(&temp.0).unwrap();
    fs::write(temp.0.join("actor.glb"), &bytes).unwrap();
    let actor = import::load(&temp.0, "actor.glb").unwrap();
    assert_eq!(actor.dependencies, ["actor.glb"]);
    let m = &actor.maps[0];
    let originals = detail.bake().unwrap();
    for (decoded, expected) in [
        (&m.albedo, &originals.albedo),
        (&m.normal, &originals.normal),
        (&m.roughness, &originals.roughness),
    ] {
        let image = decoded.as_ref().unwrap();
        let reference = expected.as_ref().unwrap();
        assert_eq!(
            (image.width, image.height, image.srgb),
            (512, 512, reference.srgb)
        );
        assert!(image.rgba == reference.rgba);
    }
    assert!(m.ao_in_roughness_r);
    assert_eq!(actor.texture_bytes, (4 * 512 * 512 - 1) * 4);
    let geometry = actor.geometry.meshes[0].primitives[0].as_ref().unwrap();
    assert_eq!(geometry.targets.len(), CHANNELS.len());
    assert_eq!(
        geometry.influences.as_ref().unwrap().len(),
        geometry.vertex_count
    );
    for t in &geometry.targets {
        let deltas = t.positions.as_ref().unwrap();
        assert_eq!(deltas.len(), geometry.vertex_count);
        assert!(deltas.iter().flatten().any(|v| v.abs() > 1e-6));
        assert_eq!(t.normals.as_ref().unwrap().len(), geometry.vertex_count);
    }
    let peak = (0.5 - expressions.phase) * expressions.blink_period;
    assert!(actor.clip_names().any(|c| c == "grip"));
    for (i, clip) in actor.animation.clips.iter().enumerate() {
        assert!(clip.duration > peak);
        for seconds in [0., peak, peak + 0.5 * expressions.blink_duration] {
            let pose = actor
                .sample_phase(DeformPhase {
                    clip: Some(i),
                    seconds,
                    looping: false,
                })
                .unwrap();
            let expected = expressions.sample(seconds).weights();
            assert_eq!(pose.morph_weights[0].len(), CHANNELS.len());
            for (&w, value) in pose.morph_weights[0].iter().zip(expected) {
                assert!((w - value).abs() < 1e-4, "{} at {seconds} s", clip.name);
            }
            assert!(!pose.joint_palette(&actor.geometry, 0).unwrap().is_empty());
        }
    }
}
