#[path = "fixtures/plan177_glb.rs"]
mod fixture;

use agp::{
    asset3d::{
        import,
        motion_budget::{inspect, optimize, optimize_clip},
    },
    assets::node_animation::deformation::DeformPhase,
};
use fixture::{pack_glb, two_joint_fixture};
use glam::Quat;
use serde_json::{json, Value};
use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};

fn load(glb: &[u8]) -> Result<import::ImportedModel, String> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "age-motion-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("motion.glb"), glb).unwrap();
    let result = import::load(&dir, "motion.glb");
    fs::remove_file(dir.join("motion.glb")).unwrap();
    fs::remove_dir(dir).unwrap();
    result
}

fn append(
    doc: &mut Value,
    bin: &mut Vec<u8>,
    ty: &str,
    count: usize,
    values: impl Iterator<Item = f32>,
) -> usize {
    let start = bin.len();
    bin.extend(values.flat_map(f32::to_le_bytes));
    let views = doc["bufferViews"].as_array_mut().unwrap();
    let view = views.len();
    views.push(json!({"byteOffset":start,"byteLength":bin.len()-start,"buffer":0}));
    doc["buffers"][0]["byteLength"] = json!(bin.len());
    let access = doc["accessors"].as_array_mut().unwrap();
    access.push(json!({"bufferView":view,"type":ty,"componentType":5126,"count":count}));
    access.len() - 1
}

// Each sampler reuses the same input. The budget charges once per channel.
fn baked(n: usize) -> (Value, Vec<u8>) {
    let (mut doc, mut bin, _) = two_joint_fixture();
    let times = || (0..n).map(|i| i as f32 / (n - 1) as f32);
    let input = append(&mut doc, &mut bin, "SCALAR", n, times());
    doc["accessors"][input]["min"] = json!([0.]);
    doc["accessors"][input]["max"] = json!([1.]);
    let pos = append(
        &mut doc,
        &mut bin,
        "VEC3",
        n,
        times().flat_map(|t| [t, 0.25, 0.]),
    );
    let morph = append(
        &mut doc,
        &mut bin,
        "SCALAR",
        n,
        times().map(|t| 0.1 + 0.9 * t),
    );
    let scale = append(
        &mut doc,
        &mut bin,
        "VEC3",
        n,
        times().flat_map(|_| [1., 1.25, 1.]),
    );
    doc["animations"] = json!([{"name":"Take",
        "samplers":[{"input":input,"output":pos},{"input":input,"output":morph},{"input":input,"output":scale}],
        "channels":[{"target":{"node":2,"path":"translation"},"sampler":0},
                    {"target":{"node":0,"path":"weights"},"sampler":1},
                    {"target":{"node":1,"path":"scale"},"sampler":2}]}]);
    (doc, bin)
}

fn phase(seconds: f32) -> DeformPhase {
    DeformPhase {
        clip: Some(0),
        seconds,
        looping: false,
    }
}

#[test]
fn oversized_9060_keys_become_six_and_match_the_original_motion() {
    let (doc, bin) = baked(3020);
    let bytes = pack_glb(&doc, &bin);
    let report = inspect(&bytes).unwrap();
    assert_eq!(report["samples"], 9060);
    assert_eq!(report["fits"], false);
    assert_eq!(report["clips"][0]["tracks"][2]["constant"], true);
    assert_eq!(report["retained_samples"], 6);
    assert!(load(&bytes).unwrap_err().contains("8192"));
    let output = optimize(&bytes).unwrap();
    assert!(output.len() < bytes.len() / 5);
    assert_eq!(inspect(&output).unwrap()["samples"], 6);
    let asset = load(&output).unwrap();
    let (ref_doc, ref_bin) = baked(2);
    let reference = load(&pack_glb(&ref_doc, &ref_bin)).unwrap();
    assert_eq!(asset.animation.clips[0].duration, 1.);
    assert_eq!(
        asset.geometry.skins[0].inverse_bind,
        reference.geometry.skins[0].inverse_bind
    );
    assert_eq!(
        asset.model.meshes[0].positions,
        reference.model.meshes[0].positions
    );
    // The source itself exceeds the AGE runtime budget. Evaluate the original
    // authored curves at every baked knot and half-knot using their endpoints.
    for i in 0..=6038 {
        let p = phase(i as f32 / 6038.);
        let a = asset.animation.sample(p, None, 0.).unwrap();
        let b = reference.animation.sample(p, None, 0.).unwrap();
        assert!(a
            .worlds
            .iter()
            .zip(&b.worlds)
            .all(|(x, y)| x.abs_diff_eq(*y, 1e-5)));
        assert!((a.morph_weights[0][0] - b.morph_weights[0][0]).abs() < 1e-5);
    }
}

#[test]
fn one_curved_9060_frame_track_preserves_endpoints_and_authored_keys() {
    let (mut doc, mut bin) = baked(9060);
    let times = (0..9060).map(|i| i as f32 / 9059.);
    let path = append(
        &mut doc,
        &mut bin,
        "VEC3",
        9060,
        times.clone().flat_map(|t| [t, 0.25 + t * (1. - t), 0.]),
    );
    let clip = &mut doc["animations"][0];
    clip["samplers"].as_array_mut().unwrap().truncate(1);
    clip["channels"].as_array_mut().unwrap().truncate(1);
    clip["samplers"][0]["output"] = json!(path);
    let bytes = pack_glb(&doc, &bin);
    assert_eq!(inspect(&bytes).unwrap()["samples"], 9060);
    let output = optimize(&bytes).unwrap();
    let report = inspect(&output).unwrap();
    let track = &report["clips"][0]["tracks"][0];
    assert_eq!(track["start"], 0.);
    assert_eq!(track["end"], 1.);
    assert!((3..8192).contains(&track["samples"].as_u64().unwrap()));
    let animation = load(&output).unwrap().animation;
    for t in times {
        let p = animation.sample(phase(t), None, 0.).unwrap().worlds[2].w_axis;
        assert!((p.x - t).abs() <= 1e-5 && (p.y - (0.25 + t * (1. - t))).abs() <= 1e-5);
    }
}

#[test]
fn geometry_referencing_an_animation_accessor_survives_remapping() {
    let (mut doc, mut bin) = baked(3);
    // Put an animation clock before the static data. Repacking moves the
    // original POSITION accessor, which is used both by the mesh and a track.
    let clock = append(
        &mut doc,
        &mut bin,
        "SCALAR",
        3,
        [99., 0., 99., 0.5, 99., 1.].into_iter(),
    );
    doc["bufferViews"][clock]["byteStride"] = json!(8);
    doc["accessors"][clock]["byteOffset"] = json!(4);
    doc["accessors"].as_array_mut().unwrap().swap(0, clock);
    doc["meshes"][0]["primitives"][0]["attributes"]["POSITION"] = json!(clock);
    for sampler in doc["animations"][0]["samplers"].as_array_mut().unwrap() {
        sampler["input"] = json!(0);
    }
    doc["animations"][0]["samplers"][0]["output"] = json!(clock);
    let bytes = pack_glb(&doc, &bin);
    let asset = load(&optimize(&bytes).unwrap()).unwrap();
    assert_eq!(asset.model.meshes[0].positions[1], [0.5, 0., 0.]);
    assert_eq!(asset.geometry.skins[0].inverse_bind[1].w_axis.y, -0.25);
    let p = asset.animation.sample(phase(0.5), None, 0.).unwrap();
    assert_eq!(p.worlds[2].w_axis.x, 0.5);
    assert!((p.morph_weights[0][0] - 0.55).abs() < 1e-5);
}

#[test]
fn shared_clock_splits_for_steps_and_quaternion_turns() {
    let (mut doc, mut bin) = baked(9);
    let rot = append(
        &mut doc,
        &mut bin,
        "VEC4",
        9,
        (0..9).flat_map(|i| {
            let q = Quat::from_rotation_y(std::f32::consts::TAU * i as f32 / 8.);
            if i % 2 == 0 {
                q.to_array()
            } else {
                (-q).to_array()
            }
        }),
    );
    let steps = append(
        &mut doc,
        &mut bin,
        "SCALAR",
        9,
        [0., 0., 0.25, 0.25, 0.25, 1., 1., 1., 1.].into_iter(),
    );
    let input = doc["animations"][0]["samplers"][0]["input"].clone();
    let clip = &mut doc["animations"][0];
    clip["samplers"][1] = json!({"input":input,"output":steps,"interpolation":"STEP"});
    clip["samplers"]
        .as_array_mut()
        .unwrap()
        .push(json!({"input":input,"output":rot}));
    clip["channels"]
        .as_array_mut()
        .unwrap()
        .push(json!({"sampler":3,"target":{"node":2,"path":"rotation"}}));
    let bytes = pack_glb(&doc, &bin);
    let source = load(&bytes).unwrap();
    let optimized = optimize(&bytes).unwrap();
    let reduced = load(&optimized).unwrap();
    assert_eq!(
        inspect(&optimized).unwrap()["clips"][0]["tracks"][1]["samples"],
        4
    );
    for i in 0..=128 {
        let p = phase(i as f32 / 128.);
        let a = source.animation.sample(p, None, 0.).unwrap();
        let b = reduced.animation.sample(p, None, 0.).unwrap();
        assert!(a.worlds[2].abs_diff_eq(b.worlds[2], 1e-4));
        assert_eq!(a.morph_weights, b.morph_weights);
    }
}

#[test]
fn clip_selection_drops_rest_tracks_and_preserves_all_rest_duration() {
    let (mut doc, mut bin) = baked(3);
    let scales = append(&mut doc, &mut bin, "VEC3", 3, [1.; 9].into_iter());
    let input = doc["animations"][0]["samplers"][0]["input"].clone();
    let channels = (3..138)
        .map(|i| json!({"sampler":0,"target":{"node":i,"path":"scale"}}))
        .collect::<Vec<_>>();
    doc["nodes"]
        .as_array_mut()
        .unwrap()
        .extend((3..138).map(|_| json!({})));
    doc["animations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"Still","channels":channels,
        "samplers":[{"input":input,"output":scales}]}));
    let bytes = pack_glb(&doc, &bin);
    assert_eq!(inspect(&bytes).unwrap()["channels"], 138);
    let take = optimize_clip(&bytes, "Take").unwrap();
    assert_eq!(load(&take).unwrap().animation.clips.len(), 1);
    let still = optimize_clip(&bytes, "Still").unwrap();
    assert_eq!(inspect(&still).unwrap()["channels"], 1);
    assert_eq!(inspect(&still).unwrap()["samples"], 2);
    assert_eq!(load(&still).unwrap().animation.clips[0].duration, 1.);
    assert!(optimize_clip(&bytes, "missing").is_err());
    assert_eq!(
        load(&optimize(&bytes).unwrap())
            .unwrap()
            .animation
            .clips
            .len(),
        2
    );
}

#[test]
fn unsupported_curves_and_invalid_spans_are_never_silently_converted() {
    let (mut doc, bin) = baked(9);
    doc["animations"][0]["samplers"][0]["interpolation"] = json!("CUBICSPLINE");
    let bytes = pack_glb(&doc, &bin);
    let report = inspect(&bytes).unwrap();
    assert_eq!(report["fits"], false);
    assert!(report["issues"].to_string().contains("CUBICSPLINE"));
    assert!(optimize(&bytes).is_err());
    assert!(inspect(&bytes[..bytes.len() - 4]).is_err());
    let (mut doc, bin) = baked(9);
    let input = doc["animations"][0]["samplers"][0]["input"]
        .as_u64()
        .unwrap() as usize;
    doc["accessors"][input]["byteOffset"] = json!(u64::MAX);
    assert!(optimize(&pack_glb(&doc, &bin)).is_err());
}

/// Optional validation against a local, self-contained Blender character.
#[test]
#[ignore = "set AGE_MOTION_GLB to a local animated GLB"]
fn supplied_character_actions_import_individually() {
    let bytes = fs::read(std::env::var_os("AGE_MOTION_GLB").unwrap()).unwrap();
    let report = inspect(&bytes).unwrap();
    assert!(report["clip_count"].as_u64().unwrap() > 0);
    for clip in report["clips"].as_array().unwrap() {
        let name = clip["name"].as_str().unwrap();
        let output = optimize_clip(&bytes, name).unwrap();
        let asset = load(&output).unwrap();
        assert_eq!(asset.animation.clips.len(), 1);
        let action = &asset.animation.clips[0];
        assert_eq!(&action.name, name);
        assert_eq!(action.duration, clip["duration"].as_f64().unwrap() as f32);
        for i in 0..=32 {
            asset
                .animation
                .sample(phase(action.duration * i as f32 / 32.), None, 0.)
                .unwrap();
        }
        eprintln!(
            "{name}: {} channels, {} samples, {} bytes",
            clip["retained_channels"],
            clip["retained_samples"],
            output.len()
        );
    }
}
