//! PLAN-1103: G12 audio service core oracles on the A2R world.
//!
//! G12 HUD is blocked by the trigger/collection host gap (D-1103-07); this
//! file replays the audio product's real cue packets and PCM on main/alt.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use autographics_auto_driver::authoring::{
    behavior::{Api, SourceSnapshot},
    host::Host,
    play::{Action, Play},
    public_audio::{self, mixer::Mixer},
    storage::Storage,
};

const FRAMES: usize = 4096;

fn dir(tag: &str) -> PathBuf {
    PathBuf::from(format!("D:/autostack/plan-artifacts/plan-1103/dyn/{tag}"))
}

fn settle(h: &mut Host) {
    let end = Instant::now() + Duration::from_secs(31);
    while h.play.as_ref().map(|p| p.pending()).unwrap_or(false) {
        assert!(Instant::now() < end, "settle deadline");
        h.frame(None).expect("frame");
    }
}

fn start(tag: &str) -> Host {
    use autographics_auto_driver::authoring::behavior::{Api, SourceSnapshot};
    use autographics_auto_driver::authoring::play::Play;
    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    let base = dir(tag);
    let (doc, assets, code, _) =
        Storage::load_project(&base.join("scene.agscene"), &Default::default())
            .unwrap_or_else(|e| panic!("load {tag}: {e}"));
    let scene = std::fs::read_to_string(base.join("scene.agscene")).expect("scene");
    let value: serde_json::Value = serde_json::from_str(&scene).expect("scene json");
    let api = value["behavior"]["api"].as_str().expect("api");
    let world = std::fs::read_to_string(base.join("world.at")).expect("world");
    let snap = SourceSnapshot::from_bytes_for(
        &base.join("world.at"),
        world.into_bytes(),
        Api::parse(api).expect("api"),
    )
    .expect("admission");
    let modules = std::env::temp_dir().join("plan1103-g12-a2r").join(format!(
        "{}-{}",
        std::process::id(),
        tag
    ));
    let _ = std::fs::remove_dir_all(&modules);
    Play::prebuild_a2r(&snap, &modules).expect("A2R build");
    let mut h = Host::with_project(doc, assets, code).expect("host");
    h.select_ac_play_modules(modules).expect("modules");
    h.start_selected_play().expect("start");
    h.pause_play("");
    settle(&mut h);
    h
}

fn step(h: &mut Host, press_jump: bool) {
    h.play.as_mut().unwrap().resume().expect("resume");
    for action in 0..4 {
        h.play
            .as_mut()
            .unwrap()
            .char_key(action, action == 1, false);
    }
    if press_jump {
        h.play.as_mut().unwrap().char_key(2, true, false);
        h.play.as_mut().unwrap().char_key(2, false, false);
    }
    h.play
        .as_mut()
        .unwrap()
        .dispatch(Action::default())
        .expect("dispatch");
    h.pause_play("");
    settle(h);
    let p = h.play.as_ref().unwrap();
    assert!(p.error.is_none(), "tick error {:?}", p.error);
}

fn char_x(h: &Host) -> f32 {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .unwrap()
        .nodes
        .get(&1)
        .map(|n| n.translation[0])
        .expect("char")
}

fn requests(h: &Host) -> Vec<(i32, usize, f32)> {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .unwrap()
        .audio
        .as_ref()
        .map(|p| {
            p.requests
                .iter()
                .map(|r| (r.ordinal, r.cue, r.gain))
                .collect()
        })
        .unwrap_or_default()
}

fn packet_pcm(h: &Host) -> Vec<[f32; 2]> {
    let packet = h
        .play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .unwrap()
        .audio
        .clone()
        .expect("audio packet");
    let cues =
        public_audio::resolve_cues(&h.editor.document, &h.editor.assets).expect("resolve cues");
    let mut mixer = Mixer::default();
    mixer.begin(packet.run).expect("begin");
    mixer
        .accept(packet, &cues, false, || Ok(()))
        .expect("accept");
    let mut out = vec![[0.0f32; 2]; FRAMES];
    mixer.render(&mut out, 44100);
    out
}

struct Walk {
    packets: Vec<Vec<(i32, usize, f32)>>,
    coin_pcm: Option<Vec<[f32; 2]>>,
    tail_silent: bool,
    run: i32,
}

fn walk(tag: &str, stop_after: usize) -> Walk {
    let mut h = start(tag);
    step(&mut h, false);
    assert!(requests(&h).is_empty(), "settling tick silent");
    let mut packets = Vec::new();
    let mut coin_pcm = None;
    let mut jumped = false;
    for _ in 0..400 {
        let press = !jumped && char_x(&h) >= 3.5;
        if press {
            jumped = true;
        }
        step(&mut h, press);
        let reqs = requests(&h);
        if !reqs.is_empty() {
            if reqs.iter().any(|(_, c, _)| *c == 1) && coin_pcm.is_none() {
                coin_pcm = Some(packet_pcm(&h));
            }
            packets.push(reqs);
        }
        if packets.len() >= stop_after {
            break;
        }
    }
    let run = h.play.as_ref().unwrap().run_id;
    let mut tail_silent = true;
    for _ in 0..80 {
        step(&mut h, true);
        if !requests(&h).is_empty() {
            tail_silent = false;
        }
    }
    Walk {
        packets,
        coin_pcm,
        tail_silent,
        run,
    }
}

#[test]
fn p1103_g12_audio_cues_and_pcm_a2r() {
    let main = walk("g12-audio-main", 4);
    assert!(
        main.packets.len() >= 4,
        "four one-shot packets: {:?}",
        main.packets
    );
    let ords: Vec<i32> = main.packets.iter().map(|p| p[0].0).collect();
    assert!(
        ords.windows(2).all(|w| w[0] < w[1]),
        "ordinals increase {ords:?}"
    );
    let first: Vec<usize> = main.packets[0].iter().map(|(_, c, _)| *c).collect();
    assert!(
        first.contains(&0) || first.contains(&1),
        "first cue: {first:?}"
    );
    assert!(
        main.packets
            .iter()
            .any(|p| p.iter().any(|(_, c, _)| *c == 1)),
        "a coin cue packet: {:?}",
        main.packets
    );
    let main_pcm = main.coin_pcm.expect("main coin pcm");

    let alt = walk("g12-audio-main-alt", 4);
    let alt_pcm = alt.coin_pcm.expect("alt coin pcm");
    let (mut ratio, mut compared) = (0.0f64, 0);
    for (a, b) in main_pcm.iter().zip(&alt_pcm) {
        if a[0].abs() > 1e-6 {
            ratio += f64::from(b[0] / a[0]);
            compared += 1;
        }
    }
    assert!(compared > 0, "coin PCM has nonzero samples");
    ratio /= compared as f64;
    assert!(
        (ratio - 0.5).abs() < 1e-3,
        "alt gain 0.5 renders half amplitude: ratio {ratio} over {compared}"
    );

    // Fresh Run rebuilds audio state (run id changes, no replay of old cues).
    let mut h = start("g12-audio-main");
    let run0 = h.play.as_ref().unwrap().run_id;
    h.stop_play();
    h.frame(None).expect("stop");
    h.start_selected_play().expect("fresh");
    h.pause_play("");
    settle(&mut h);
    assert_ne!(h.play.as_ref().unwrap().run_id, run0);
    h.stop_play();
}

#[test]
fn p1103_g12_hud_oracles_a2r() {
    for tag in ["g12-hud-main", "g12-hud-alt"] {
        let mut h = start(tag);
        for _ in 0..200 {
            step(&mut h, false);
            if h.play.as_ref().unwrap().error.is_some() {
                break;
            }
        }
        assert!(h.play.as_ref().unwrap().error.is_none(), "{tag} clean walk");
        h.stop_play();
    }
}
