//! External speech-curve integration. All feature data stays in memory.
use agp::{
    asset3d::{
        human::action::{Action, Speech, Track},
        world::{World, WorldInstance},
    },
    render3d::MeshStore,
    renderer::device::GpuDevice,
};
use std::{
    fs,
    io::Write,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

fn world() -> World {
    // Use the actual single-recipe loader, including its "scene" entity.
    let recipe = r#"recipe {
        version: 1
        mesh(guide) {
            kind: human
            face: {hair: "shaved"}
            portrait: {}
            action: {visemes: [{time: 0, viseme: "ou"}, {time: 1, viseme: "sil"}]}
        }
        material(fabric) {
            roughness: 0.68
        }
        rig(actor) {
            template: human
            fit: guide
        }
        module(guide) {
            rig: actor
            clip: idle
            part {
                mesh: guide
                material: fabric
                skin: auto
            }
        }
        root {
            module: guide
        }
        shot(face) {
            eye: [0, 1.68, 0.48]
            target: [0, 1.65, 0.01]
        }
    }"#;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "age-action-{}-{nonce}.age3d.at",
        std::process::id()
    ));
    let mut file = fs::File::create_new(&path).unwrap();
    file.write_all(recipe.as_bytes()).unwrap();
    drop(file);
    let asset = World::load(&path);
    fs::remove_file(path).unwrap();
    asset.unwrap()
}

// Half a second of silence around short filtered and unfiltered noise bursts.
// This exercises spectral changes and pause handling without a voice asset.
fn features() -> Vec<u8> {
    let mut v = b"RIFF".to_vec();
    let data = 16000u32;
    v.extend((data + 36).to_le_bytes());
    v.extend(*b"WAVEfmt ");
    v.extend(16u32.to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend(16000u32.to_le_bytes());
    v.extend(32000u32.to_le_bytes());
    v.extend(2u16.to_le_bytes());
    v.extend(16u16.to_le_bytes());
    v.extend(*b"data");
    v.extend(data.to_le_bytes());
    let mut seed = 6437u32;
    let mut smooth = 0i32;
    for i in 0..8000 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = ((seed >> 16) as i16) as i32;
        smooth += (noise - smooth) / 18;
        let value = match i {
            1600..3840 => smooth,
            3840..5440 => noise / 3,
            _ => 0,
        };
        v.extend((value as i16).to_le_bytes());
    }
    v
}

fn weights(w: &WorldInstance) -> Vec<f32> {
    w.batches()[0]
        .deformation()
        .unwrap()
        .morph_weights()
        .to_vec()
}

#[test]
fn external_speech_replaces_inline_cues_at_actor_time_and_resets() {
    let track = Track::from_wav(&features()).unwrap();
    let bytes = serde_json::to_vec(&track).unwrap();
    let track: Track = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(track.duration, 0.5);
    assert_eq!(track.sample(0.04), Speech::default());
    assert_eq!(track.sample(0.46), Speech::default());
    assert_ne!(track.sample(0.16), Speech::default());
    assert_ne!(track.sample(0.16), track.sample(0.29));
    let gpu = GpuDevice::new().unwrap();
    let mut store = MeshStore::default();
    let mut instance = world().instantiate(&gpu, &mut store).unwrap();
    instance.animate(0.16).unwrap();
    let authored = weights(&instance);
    assert_eq!(authored.len(), 24);
    assert!(authored[4] > 0.9);
    let track = Arc::new(track);
    instance
        .set_speech_track("scene", Some(track.clone()))
        .unwrap();
    let invalid = Track {
        duration: 0.5,
        keys: vec![],
    };
    assert!(instance
        .set_speech_track("scene", Some(Arc::new(invalid)))
        .is_err());
    for t in [0.04, 0.16, 0.29, 0.46, 0.16] {
        instance.animate(t).unwrap();
        let reference = Action::default().weights(
            t,
            Default::default(),
            Default::default(),
            Some(track.sample(t)),
        );
        assert_eq!(weights(&instance), reference);
        assert_ne!(weights(&instance), authored);
    }
    instance.set_speech_track("scene", None).unwrap();
    instance.animate(0.16).unwrap();
    assert_eq!(weights(&instance), authored);
    instance.set_speech_track("scene", Some(track)).unwrap();
    instance.reset().unwrap();
    instance.animate(0.16).unwrap();
    assert_eq!(weights(&instance), authored);
}
