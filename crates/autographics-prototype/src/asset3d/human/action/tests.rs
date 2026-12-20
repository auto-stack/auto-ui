use super::super::{
    head, motion,
    portrait::{oral_part, OralPart, Portrait},
    Face, Hair, Mesh, Profile,
};
use super::*;
use serde_json::{json, Value};

#[test]
fn action_units_and_emotions_mix_without_double_blinks() {
    let act = Action {
        au: Units {
            au1_left: 1.,
            au2_right: 0.5,
            au12_right: 0.8,
            au46_left: 1.,
            au45: 0.7,
            au7: 1.,
            ..Default::default()
        },
        emotion: Emotion {
            joy: 0.7,
            sadness: 0.6,
            ..Default::default()
        },
        ..Default::default()
    };
    act.validate().unwrap();
    let v = act.sample(0.);
    assert!(v.iter().all(|&x| valid(x)));
    assert!((v[0] + v[9] - 1.).abs() < 1e-5);
    assert!(v[6] < 1e-5);
    assert!(v[12] > v[13] && v[15] > v[14] && v[17] > v[16]);
    assert!(v[1] > 0. && v[5] > 0. && v[1] + v[5] <= 1.);
    let zero = Action { gain: 0., ..act }.sample(0.);
    assert_eq!(zero, [0.; 24]);
    let invalid = Action {
        au: Units {
            au16: f32::NAN,
            ..Default::default()
        },
        ..act
    };
    assert!(invalid.validate().is_err());
    assert!(serde_json::from_value::<Action>(json!({"au":{"au111":1.}})).is_err());
    let value = serde_json::to_value(act).unwrap();
    assert!(value["au"].get("au26").is_none());
    assert_eq!(serde_json::from_value::<Action>(value).unwrap(), act);
}

#[test]
fn embedded_cues_preserve_plateaus_and_external_track_takes_priority() {
    let act: Action = serde_json::from_value(json!({"looping":true,"visemes":[
         {"time":0.,"viseme":"sil"},{"time":0.2,"viseme":"aa"},{"time":0.55,"viseme":"pp"},
         {"time":0.8,"viseme":"th"},{"time":1.,"viseme":"sil"}
    ]}))
    .unwrap();
    act.validate().unwrap();
    assert_eq!(act.sample(0.2), act.sample(0.4));
    assert_eq!(act.sample(0.), act.sample(1.));
    assert!(act.sample(0.2)[3] > 0.8);
    assert_eq!(act.sample(0.55)[3], 0.);
    assert_eq!(act.sample(0.55)[19], 1.);
    assert!(act.sample(0.8)[22] > 0.9);
    let mid = act.sample(0.51);
    assert!(mid[3] > 0. && mid[3] < 0.9 && mid[19] > 0. && mid[19] < 1.);
    let extra = act.weights(
        0.2,
        Default::default(),
        Default::default(),
        Some(Speech::single(Viseme::Ff, 1.)),
    );
    assert!(extra[23] > 0.9 && extra[3] < 0.2);
    assert_eq!(act.keys().len(), 5);
    assert_eq!(
        serde_json::to_value(act).unwrap()["visemes"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert!(Timeline::new(&[Cue::default(); 33]).is_err());
    assert!(Timeline::new(&[Cue::default(); 2]).is_err());
    assert!(
        serde_json::from_value::<Track>(json!({"duration":1.,"keys":[
         {"time":1.2,"viseme":"th"}]}))
        .is_err()
    );
    assert!(serde_json::from_value::<Action>(
        json!({"visemes":vec![Value::from(json!({"time":0.,"viseme":"sil"}));33]})
    )
    .is_err());
}

#[test]
fn portrait_correctives_do_not_move_eyes_teeth_or_opposite_brow() {
    let face = Face {
        hair: Hair::Shaved,
        ..Default::default()
    };
    let profile = Profile {
        face,
        portrait: Some(Portrait::default()),
        ..Default::default()
    };
    let mut mesh = Mesh::new(&motion::joints(face));
    mesh.zone(1);
    head::build_profile(&mut mesh, profile, FacialPose::default()).unwrap();
    let p = mesh.p.clone();
    let n = mesh.n.clone();
    let uv = mesh.uv.clone();
    let eyes = mesh.regions[1].first;
    for (index, name) in CHANNELS.iter().enumerate() {
        mesh.p.clone_from(&p);
        mesh.n.clone_from(&n);
        deform(&mut mesh, profile, index).unwrap();
        assert!(
            mesh.p.iter().zip(&p).any(|(a, b)| a.distance(*b) > 0.0005),
            "{name}"
        );
        assert_eq!(mesh.uv, uv);
        assert_eq!(mesh.p[eyes..], p[eyes..]);
        for i in 0..eyes {
            assert!(mesh.n[i].is_normalized() && mesh.p[i].is_finite());
            if index < 6
                && (if index % 2 == 0 {
                    p[i].x < 0.
                } else {
                    p[i].x > 0.
                })
            {
                assert_eq!(mesh.p[i], p[i], "opposite side moved in {name}");
            }
            if matches!(oral_part(i), OralPart::Fixed) && (1.57..1.611).contains(&p[i].y) {
                assert_eq!(mesh.p[i], p[i], "dental part moved in {name}");
            }
        }
    }
    assert!(deform(&mut mesh, profile, 12).is_err());
}

// 400 ms of data with a central non-tonal noise burst. The stereo pair has
// opposite polarity to exercise the stronger-channel feature extraction.
fn fixture(bits: u16, channels: u16, format: u16) -> Vec<u8> {
    let size = (bits / 8) as usize;
    let rate = 16000u32;
    let frames = 6400usize;
    let stride = channels * (bits / 8);
    let mut out = b"RIFF".to_vec();
    let data = frames as u32 * u32::from(stride);
    out.extend((36 + data).to_le_bytes());
    out.extend(*b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(format.to_le_bytes());
    out.extend(channels.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * u32::from(stride)).to_le_bytes());
    out.extend(stride.to_le_bytes());
    out.extend(bits.to_le_bytes());
    out.extend(*b"data");
    out.extend(data.to_le_bytes());
    let mut rng = 7843u32;
    for frame in 0..frames {
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        let sample = if (1600..4800).contains(&frame) {
            (rng as i32) / 2
        } else {
            0
        };
        for ch in 0..channels {
            let s = if ch == 0 { sample } else { -sample };
            if format == 3 {
                out.extend((s as f32 / 2147483648.).to_le_bytes());
            } else {
                out.extend_from_slice(&s.to_le_bytes()[4 - size..]);
            }
        }
    }
    out
}

#[test]
fn speech_analysis_preserves_silence_and_rejects_bad_files() {
    for (format, bits) in [(1, 16), (1, 24), (1, 32), (3, 32)] {
        let mut wav = fixture(bits, 2, format);
        let track = Track::from_wav(&wav).unwrap();
        assert_eq!(track.duration, 0.4);
        for time in [-1., 0., 0.04, 0.34, 0.4, 1.] {
            assert_eq!(track.sample(time), Speech::default());
        }
        let mid = track.sample(0.17);
        mid.validate().unwrap();
        assert!(mid.weights.iter().sum::<f32>() > 0.1);
        assert_eq!(
            serde_json::from_slice::<Track>(&serde_json::to_vec(&track).unwrap()).unwrap(),
            track
        );
        assert!(Track::from_wav(&wav[..wav.len() - 1]).is_err());
        wav[44..].fill(0);
        let silent = Track::from_wav(&wav).unwrap();
        assert!(silent.keys.iter().all(|k| k.viseme == Viseme::Sil));
        assert!(silent.keys.len() <= 3);
    }
    let mut invalid = fixture(32, 1, 3);
    invalid[44..48].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(Track::from_wav(&invalid).is_err());
    invalid[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(Track::from_wav(&invalid).is_err());
    assert!(Track::from_wav(&[]).is_err());
    assert!(Track::from_wav(&fixture(16, 1, 6)).is_err());
}
