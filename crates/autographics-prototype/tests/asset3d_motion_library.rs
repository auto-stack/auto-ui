#[path = "fixtures/plan177_glb.rs"]
mod fixture;

use agp::{
    asset3d::{
        import,
        motion_budget::{extract_library, optimize_clip},
        world::World,
    },
    assets::node_animation::deformation::DeformPhase,
    render3d::MeshStore,
    renderer::device::GpuDevice,
};
use fixture::{pack_glb, two_joint_fixture};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

struct Project(PathBuf);
impl Project {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("age-motion-library-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn library(&self) -> PathBuf {
        self.0.join("characters/model.agemotion")
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        if self.0.canonicalize().ok().as_ref() == Some(&self.0)
            && self.0.parent() == std::env::temp_dir().canonicalize().ok().as_deref()
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn actions(count: usize, tracks: usize) -> Vec<u8> {
    let (mut doc, bin, _) = two_joint_fixture();
    let mut clip = doc["animations"][1].clone();
    for i in 2..tracks {
        doc["nodes"].as_array_mut().unwrap().push(json!({}));
        clip["channels"]
            .as_array_mut()
            .unwrap()
            .push(json!({"target":{"node":i+1,"path":"translation"},"sampler":0}));
    }
    doc["animations"] = json!((0..count)
        .map(|i| {
            let mut c = clip.clone();
            c["name"] = json!(format!("Take {i}"));
            c
        })
        .collect::<Vec<_>>());
    pack_glb(&doc, &bin)
}

#[test]
fn ten_actions_share_one_skin_keep_morphs_and_do_not_raise_glb_limits() {
    let p = Project::new();
    let input = actions(10, 13);
    fs::write(p.0.join("source.glb"), &input).unwrap();
    assert!(import::load(&p.0, "source.glb")
        .unwrap_err()
        .contains("128"));
    let report = extract_library(&input, &p.0.join("characters")).unwrap();
    assert_eq!(report["clip_count"], 10);
    assert_eq!(report["channels"], 130);
    assert_eq!(fs::read_dir(p.0.join("characters")).unwrap().count(), 2);
    let base = import::load(&p.0, "characters/model.glb").unwrap();
    assert!(base.animation.clips.is_empty());
    let pair = import::load(&p.0, "characters/model.agemotion").unwrap();
    assert_eq!(pair.geometry, base.geometry);
    assert_eq!(pair.geometry.skins.len(), 1);
    assert_eq!(pair.dependencies.len(), 2);
    assert_eq!(pair.clip_names().count(), 10);
    for i in 0..10 {
        let at = DeformPhase {
            clip: Some(i),
            seconds: 0.5,
            looping: false,
        };
        let pose = pair.sample_phase(at).unwrap();
        assert!((pose.worlds[2].w_axis.x - 0.5).abs() < 1e-6);
        assert!((pose.morph_weights[0][0] - 0.55).abs() < 1e-6);
    }
    let direct = World::load(p.library()).unwrap();
    assert_eq!(direct.stats().motion_clips, 10);
    assert_eq!(direct.stats().clips["model"][9], "Take 9");
    assert!(extract_library(&input, &p.0.join("characters")).is_err());
}

#[test]
fn shared_atom_entities_switch_independently_and_bundle_both_dependencies() {
    let p = Project::new();
    let report = extract_library(
        include_bytes!("../examples/relay/assets/charger.glb"),
        &p.0.join("characters"),
    )
    .unwrap();
    let path = p.0.join("entities.age3d.at");
    fs::write(&path,r#"world {
        version: 1
        entity(lead) { asset: "characters/model.agemotion" }
        entity(peer) { asset: {source: "characters/model.agemotion", type: "model"} clip: "idle" speed: 0 }
    }"#).unwrap();
    let world = World::load(&path).unwrap();
    let s = world.stats();
    assert_eq!((s.entities, s.cache_hits, s.unique_assets), (2, 1, 1));
    assert_eq!((s.motion_libraries, s.motion_clips), (1, 2));
    assert_eq!(
        s.motion_bytes as u64,
        report["library_bytes"].as_u64().unwrap()
    );
    assert_eq!(s.scene.unique_skins, 1);
    let entry = world.bundle(p.0.join("packed")).unwrap();
    let packed = World::load(entry).unwrap();
    assert_eq!(packed.stats().scene.sha256, s.scene.sha256);
    let entry = packed.export_atom(p.0.join("editable")).unwrap();
    let editable = World::load(entry).unwrap();
    assert_eq!(editable.stats().clips, s.clips);
    for name in ["model.glb", "model.agemotion"] {
        let file = PathBuf::from("characters").join(name);
        assert_eq!(
            fs::read(p.0.join("editable").join(&file)).unwrap(),
            fs::read(p.0.join(file)).unwrap()
        );
    }
    let gpu = GpuDevice::new().unwrap();
    let mut store = MeshStore::default();
    let mut state = editable.instantiate(&gpu, &mut store).unwrap();
    assert_eq!(state.clip("lead").unwrap(), "idle");
    let uploads = store.uploaded_count();
    assert_eq!(uploads, 1);
    let lead = state.joint("lead", "hand").unwrap();
    let peer = state.joint("peer", "hand").unwrap();
    state.play("lead", "wave", 0., 0.3).unwrap();
    state.animate(0.).unwrap();
    assert!(state.joint("lead", "hand").unwrap().abs_diff_eq(lead, 1e-4));
    state.animate(0.6).unwrap();
    assert!(!state.joint("lead", "hand").unwrap().abs_diff_eq(lead, 0.01));
    assert!(state.joint("peer", "hand").unwrap().abs_diff_eq(peer, 1e-5));
    assert_eq!(state.clip("peer").unwrap(), "idle");
    assert!(state.play("lead", "unknown", 1., 0.).is_err());
    assert_eq!(state.clip("lead").unwrap(), "wave");
    state.reset().unwrap();
    assert_eq!(state.clip("lead").unwrap(), "idle");
    assert_eq!(store.uploaded_count(), uploads);
    fs::write(p.library(), b"modified").unwrap();
    assert!(world.bundle(p.0.join("stale")).is_err());
}

#[test]
fn pair_hashes_segment_limits_and_untrusted_lengths_are_checked() {
    let p = Project::new();
    extract_library(&actions(2, 2), &p.0.join("characters")).unwrap();
    let path = p.library();
    let valid = fs::read(&path).unwrap();
    let mut damaged = valid.clone();
    *damaged.last_mut().unwrap() ^= 1;
    fs::write(&path, damaged).unwrap();
    assert!(import::load(&p.0, "characters/model.agemotion")
        .unwrap_err()
        .contains("payload SHA-256"));
    // Repair the checksum after deliberately corrupting each record field.
    // The decoder must reject bad lengths and indices independently of hashes.
    let name_len = u32::from_le_bytes(valid[80..84].try_into().unwrap()) as usize;
    let channels = 84 + name_len.next_multiple_of(4);
    for (offset, n) in [
        (72, 65),
        (76, u32::MAX),
        (80, 257),
        (channels, 129),
        (channels + 4, 65535),
        (channels + 8, 8193),
        (channels + 12, 8),
        (channels + 16, f32::NAN.to_bits()),
    ] {
        let mut invalid = valid.clone();
        invalid[offset..offset + 4].copy_from_slice(&n.to_le_bytes());
        let digest = Sha256::digest(&invalid[72..]);
        invalid[40..72].copy_from_slice(&digest);
        fs::write(&path, invalid).unwrap();
        assert!(
            import::load(&p.0, "characters/model.agemotion").is_err(),
            "{offset}"
        );
    }
    fs::write(&path, valid).unwrap();
    let mut model = fs::read(path.with_extension("glb")).unwrap();
    let pos = model.windows(9).position(|s| s == b"Tip joint").unwrap();
    model[pos] = b'Z';
    fs::write(path.with_extension("glb"), model).unwrap();
    assert!(import::load(&p.0, "characters/model.agemotion")
        .unwrap_err()
        .contains("model/skeleton SHA-256"));
}

#[test]
fn reject_a_single_oversized_action_and_aggregate_excess_before_writing() {
    let p = Project::new();
    for (clips, channels) in [(1, 129), (65, 2), (64, 65)] {
        assert!(extract_library(&actions(clips, channels), &p.0.join("characters")).is_err());
        assert!(!p.0.join("characters").exists());
    }
}

#[test]
#[ignore = "set AGE_MOTION_GLB to an animated, self-contained GLB"]
fn supplied_character_matches_every_individually_optimized_action() {
    let p = Project::new();
    let bytes = fs::read(std::env::var_os("AGE_MOTION_GLB").unwrap()).unwrap();
    let report = extract_library(&bytes, &p.0.join("characters")).unwrap();
    let pair = import::load(&p.0, "characters/model.agemotion").unwrap();
    let world = World::load(p.library()).unwrap();
    let gpu = GpuDevice::new().unwrap();
    let mut store = MeshStore::default();
    let mut state = world.instantiate(&gpu, &mut store).unwrap();
    let uploads = store.uploaded_count();
    let mut separate_bytes = 0usize;
    let mut clock = 0.;
    for (i, name) in pair.clip_names().enumerate() {
        let standalone = optimize_clip(&bytes, name).unwrap();
        separate_bytes += standalone.len();
        fs::write(p.0.join("single.glb"), standalone).unwrap();
        let single = import::load(&p.0, "single.glb").unwrap();
        let duration = single.animation.clips[0].duration;
        assert_eq!(pair.geometry, single.geometry);
        state.play("model", name, clock, 0.12).unwrap();
        assert_eq!(state.clip("model").unwrap(), name);
        for frame in 0..=32 {
            let seconds = duration * frame as f32 / 32.;
            let at = DeformPhase {
                clip: Some(i),
                seconds,
                looping: false,
            };
            let a = pair.sample_phase(at).unwrap();
            let b = single
                .sample_phase(DeformPhase {
                    clip: Some(0),
                    ..at
                })
                .unwrap();
            assert_eq!(a.worlds, b.worlds);
            assert_eq!(a.morph_weights, b.morph_weights);
            state.animate(clock + seconds).unwrap();
        }
        clock += duration;
    }
    assert_eq!(store.uploaded_count(), uploads);
    eprintln!("{report}, separate_bytes={separate_bytes}, mesh_uploads={uploads}");
}
