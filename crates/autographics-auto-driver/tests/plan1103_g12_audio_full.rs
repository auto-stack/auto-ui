//! ag-examples PLAN-005 G12a acceptance adapter: windowless audio oracles over
//! the ACTUAL g12/audio project files.
//!
//! Materialized by tools/verify_g12a.py into a standalone cargo workspace whose
//! only dependency is the fixed auto-ui/PLAN-012 consumer package (engine root
//! passed explicitly); the engine source is never modified. Every oracle drives
//! the REAL product Auto (audio2d) through the public Host — the adapter only
//! feeds input and observes; it never bypasses Auto to call play as a control.
//! Mixer PCM is compared against an independent PCM16 read of the shipped bank
//! (no production codec/cue resolver), and the real native output stream is
//! observed via Host::audio_snapshot. Every oracle binds the consumed source
//! bytes by hash through the receipt "sources" map, so a later source change
//! invalidates the recorded acceptance (strict gallery schema).
//!
//! Runs single-threaded on a dedicated 64 MiB stack:
//! cargo test --locked --offline -- --test-threads=1
use autographics_auto_driver::authoring::{
    assets::Registry,
    behavior::{Api, SourceSnapshot},
    host::Host,
    play::{Action, Play, State},
    public_audio::{self, mixer::Mixer},
    storage::Storage,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const BANK_SHA: &str = "b0b740dc49e51abefff9bb1af830080fe00f817b468614992040d438d6171c3d";
const SPANS: [(usize, usize); 3] = [(0, 7403), (7403, 20046), (20046, 22504)];
const CUE_PCM_LEN: [usize; 3] = [7403, 12643, 2458];

fn env_root(name: &str) -> PathBuf {
    PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("env {name} required")))
}

fn ex(rel: &str) -> PathBuf {
    env_root("G12_EXAMPLES_ROOT").join(rel)
}

fn read(rel: &str) -> Vec<u8> {
    std::fs::read(ex(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

fn sha_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in sha2(bytes) {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Minimal SHA-256 (FIPS 180-4) so the adapter needs no external crates.
fn sha2(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bitlen = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, chunk) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ ((a & c) ^ (b & c));
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

// ---------------------------------------------------------------- harness --

static ORACLES: Mutex<Vec<serde_json::Value>> = Mutex::new(Vec::new());

fn record(name: &str, passed: bool, detail: String) {
    ORACLES.lock().unwrap().push(json!({
        "subentry": "g12/audio", "name": name, "passed": passed, "detail": detail,
    }));
}

macro_rules! oracle {
    ($name:expr, $cond:expr, $($arg:tt)*) => {{
        let passed: bool = $cond;
        let detail: String = format!($($arg)*);
        record($name, passed, detail.clone());
        if !passed {
            return Err(format!("{}/{}: {}", "g12/audio", $name, detail));
        }
    }};
}

fn open_project() -> Host {
    let (d, r, c, _) = Storage::load_project(
        &ex("examples/g12-services/audio/scene.agscene"),
        &Registry::new(),
    )
    .expect("load g12 project");
    assert!(
        c.is_none(),
        "gallery scenes carry behavior via the CLI, not embedded"
    );
    Host::with_project(d, r, None).expect("host")
}

fn settle(h: &mut Host) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(31);
    while h.play.as_ref().unwrap().pending() {
        assert!(std::time::Instant::now() < end, "host settle deadline");
        h.frame(None).expect("frame");
    }
    assert_ne!(
        h.play.as_ref().unwrap().state,
        State::Faulted,
        "{:?}",
        h.play.as_ref().unwrap().error
    );
}

fn start_src_raw(src: &[u8], tag: &str) -> Host {
    let root = ex("examples/g12-services/audio");
    let scene = std::fs::read_to_string(root.join("scene.agscene")).expect("scene");
    let mut value: serde_json::Value = serde_json::from_str(&scene).expect("scene json");
    let sha = format!("{:x}", Sha256::digest(src));
    value["behavior"] = json!({
        "api": "autographics.audio2d/1",
        "source": {"format": "auto-source", "sha256": sha, "byte_length": src.len()},
        "actors": {"two_d": 1, "three_d": null},
    });
    let dir = std::env::temp_dir()
        .join("agx-g12a-a2r")
        .join(format!("{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(
        dir.join("scene.agscene"),
        serde_json::to_vec_pretty(&value).unwrap(),
    )
    .unwrap();
    std::fs::write(dir.join("scripts").join(format!("{sha}.at")), src).unwrap();
    for entry in std::fs::read_dir(root.join("assets")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.join("assets").join(entry.file_name())).unwrap();
    }
    let snap = SourceSnapshot::from_bytes_for(Path::new("audio.at"), src.to_vec(), Api::Audio2V1)
        .expect("admission");
    Play::prebuild_a2r(&snap, &dir.join("modules")).expect("A2R build");
    let (d, r, c, _) = Storage::load_project(&dir.join("scene.agscene"), &Registry::new())
        .unwrap_or_else(|e| panic!("load {tag}: {e:?}"));
    let mut h = Host::with_project(d, r, c).expect("host");
    h.select_ac_play_modules(dir.join("modules"))
        .expect("modules");
    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    h.start_selected_play()
        .unwrap_or_else(|e| panic!("{tag} start: {e:?}"));
    h.pause_play("");
    settle(&mut h);
    h
}

fn start_with(_scene_rel: &str, name: &str, src: Vec<u8>, _api: Api) -> Host {
    start_src_raw(&src, name)
}

/// One logical tick: restore held keys, deliver one press edge when requested,
/// dispatch once, pause and settle.
fn step(h: &mut Host, held: u32, press: Option<usize>) {
    let _ = h.play.as_mut().unwrap().resume();
    for action in 0..4usize {
        if held & (1 << action) != 0 {
            h.play.as_mut().unwrap().char_held_restore(action);
        } else {
            h.play.as_mut().unwrap().char_key(action, false, false);
        }
    }
    if let Some(a) = press {
        h.play.as_mut().unwrap().char_key(a, true, false);
    }
    h.play
        .as_mut()
        .unwrap()
        .dispatch(Action::default())
        .expect("dispatch");
    h.pause_play("");
    settle(h);
}

fn last_audio(h: &Host) -> Option<Vec<(i32, usize, f32)>> {
    let f = h.play.as_ref().unwrap().last.as_ref().expect("frame");
    f.audio.as_ref().map(|p| {
        p.requests
            .iter()
            .map(|r| (r.ordinal, r.cue, r.gain))
            .collect()
    })
}

fn last_disposition(h: &Host) -> String {
    let f = h.play.as_ref().unwrap().last.as_ref().expect("frame");
    format!("{:?}", f.audio_disposition)
}

fn run_id(h: &Host) -> i32 {
    h.play.as_ref().unwrap().run_id
}

fn char_x(h: &Host) -> f32 {
    let f = h.play.as_ref().unwrap().last.as_ref().expect("frame");
    f.nodes
        .get(&1)
        .map(|d| d.translation[0])
        .expect("character node")
}

fn play_error(h: &Host) -> String {
    h.play.as_ref().unwrap().error.clone().unwrap_or_default()
}

/// Independent PCM16 RIFF oracle: reads the shipped bank bytes directly and
/// sums the requested cue spans at the requested gains. Never touches the
/// production codec, cue resolver or mixer.
fn pcm_expect(h: &Host, requests: &[(usize, f32)], frames: usize) -> Vec<[f32; 2]> {
    let bank = h
        .editor
        .assets
        .values()
        .find(|a| a.audio.is_some())
        .expect("audio asset loaded")
        .bytes
        .clone();
    assert_eq!(&bank[..4], b"RIFF");
    assert_eq!(&bank[36..40], b"data");
    let source: Vec<[f32; 2]> = bank[44..]
        .chunks_exact(4)
        .map(|f| {
            [
                f32::from(i16::from_le_bytes([f[0], f[1]])) / 32768.0,
                f32::from(i16::from_le_bytes([f[2], f[3]])) / 32768.0,
            ]
        })
        .collect();
    let mut expected = vec![[0.0f32; 2]; frames];
    for (cue, g) in requests {
        let (a, b) = SPANS[*cue];
        for (dst, s) in expected.iter_mut().zip(&source[a..b]) {
            for ch in 0..2 {
                dst[ch] += s[ch] * g;
            }
        }
    }
    expected
}

/// Render the accepted packet through THIS service's mixer and compare to the
/// independent oracle.
fn render_and_check(h: &Host, requests: &[(usize, f32)]) {
    let packet = h
        .play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .expect("frame")
        .audio
        .clone()
        .expect("packet");
    let cues =
        public_audio::resolve_cues(&h.editor.document, &h.editor.assets).expect("resolve cues");
    let mut mixer = Mixer::default();
    mixer.begin(packet.run).expect("begin");
    mixer
        .accept(packet, &cues, false, || Ok(()))
        .expect("accept");
    let mut actual = vec![[0.0f32; 2]; CUE_PCM_LEN.iter().sum::<usize>()];
    mixer.render(&mut actual, 44100);
    let expected = pcm_expect(h, requests, actual.len());
    let mut max_diff = 0.0f32;
    for (a, e) in actual.iter().zip(&expected) {
        for ch in 0..2 {
            max_diff = max_diff.max((a[ch] - e[ch]).abs());
        }
    }
    assert!(
        max_diff <= 2.0e-5,
        "mixer PCM vs independent oracle drift {max_diff}"
    );
    assert_eq!(mixer.voices(), 0, "one-shot voices end with the span");
    assert!(
        actual.iter().any(|s| s[0] != 0.0 || s[1] != 0.0),
        "silent PCM"
    );
}

/// Render the LAST frame's real accepted packet through this service's mixer.
fn render_frame_packet(h: &Host) -> Vec<[f32; 2]> {
    let packet = h
        .play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .expect("frame")
        .audio
        .clone()
        .expect("packet");
    let cues =
        public_audio::resolve_cues(&h.editor.document, &h.editor.assets).expect("resolve cues");
    let mut mixer = Mixer::default();
    mixer.begin(packet.run).expect("begin");
    mixer
        .accept(packet, &cues, false, || Ok(()))
        .expect("accept");
    let mut out = vec![[0.0f32; 2]; SPANS[2].1];
    mixer.render(&mut out, 44100);
    out
}

/// The first coin-cue packet of a real walk, rendered to PCM.
fn real_coin_pcm(start: fn(&mut Host)) -> Vec<[f32; 2]> {
    let mut h = open_project();
    start(&mut h);
    for _ in 0..400 {
        step(&mut h, 1 << 1, None);
        let reqs = last_audio(&h).unwrap_or_default();
        if reqs.iter().any(|(_, c, _)| *c == 1) {
            let pcm = render_frame_packet(&h);
            h.stop_play();
            return pcm;
        }
    }
    panic!("walk produced no coin packet");
}

// ----------------------------------------------------------------- oracles --

fn oracle_scene_cue_bank(h: &Host) -> Result<(), String> {
    let doc = &h.editor.document;
    let cues = public_audio::resolve_cues(doc, &h.editor.assets).expect("resolve cues");
    oracle!(
        "scene7_cue_bank_identity",
        doc.schema == "autographics.scene/7"
            && doc.cues.as_ref().map_or(0, |c| c.len()) == 3
            && cues.len() == 3
            && std::sync::Arc::ptr_eq(&cues[0].pcm, &cues[1].pcm)
            && std::sync::Arc::ptr_eq(&cues[1].pcm, &cues[2].pcm)
            && h.editor
                .assets
                .values()
                .find(|a| a.audio.is_some())
                .map(|a| a.identity.sha256.clone())
                .as_deref()
                == Some(BANK_SHA),
        "scene/7 with three cues on one shared bank Arc, bank sha {BANK_SHA}"
    );
    Ok(())
}

fn oracle_chain(h: &mut Host) -> Result<(), String> {
    step(h, 0, None);
    oracle!(
        "real_action_cues_one_shot_pcm",
        last_audio(h).unwrap_or_default().is_empty(),
        "settling tick stays silent, got {:?}",
        last_audio(h)
    );

    // position-marked walk: hold Right; jump exactly once when the character
    // passes x=3.5; collect the four expected one-shot packets, rendering each
    // accepted packet through this service's mixer against the independent
    // PCM16 oracle while its frame is still the last accepted one.
    let mut packets: Vec<Vec<(i32, usize, f32)>> = Vec::new();
    let mut pressed_jump = false;
    for _ in 0..400 {
        let press = if !pressed_jump && char_x(h) >= 3.5 {
            pressed_jump = true;
            Some(2usize)
        } else {
            None
        };
        step(h, 1 << 1, press);
        let reqs = last_audio(h).unwrap_or_default();
        if !reqs.is_empty() {
            let seq: Vec<(usize, f32)> = reqs.iter().map(|(_, c, g)| (*c, *g)).collect();
            render_and_check(h, &seq);
            packets.push(reqs);
        }
        if packets.len() == 4 {
            break;
        }
    }
    oracle!(
        "real_action_cues_one_shot_pcm",
        packets.len() == 4,
        "expected exactly four one-shot packets: {packets:?}"
    );
    oracle!(
        "real_action_cues_one_shot_pcm",
        packets[0] == vec![(1, 0usize, 1.0f32)],
        "first packet is the grounded jump cue: {:?}",
        packets[0]
    );
    let mut cues: Vec<usize> = Vec::new();
    let mut ordinals: Vec<i32> = Vec::new();
    for p in &packets {
        for (o, c, g) in p {
            cues.push(*c);
            ordinals.push(*o);
            if *g != 1.0 {
                return Err(format!("main gains are 1.0, got {g}"));
            }
        }
    }
    let mut sorted_cues = cues.clone();
    sorted_cues.sort();
    oracle!(
        "real_action_cues_one_shot_pcm",
        sorted_cues == vec![0usize, 1, 1, 2],
        "one jump, two coins, one land: {cues:?}"
    );
    oracle!(
        "real_action_cues_one_shot_pcm",
        ordinals == vec![1, 2, 3, 4],
        "ordinal series strictly increases across the Run: {ordinals:?}"
    );

    // held/stay never repeats: keep Right and Jump held over the collected
    // spots for 60 ticks — nothing new may fire.
    let mut extra = Vec::new();
    for _ in 0..60 {
        step(h, (1 << 1) | (1 << 2), None);
        let reqs = last_audio(h).unwrap_or_default();
        if !reqs.is_empty() {
            extra.push(reqs);
        }
    }
    oracle!(
        "held_and_stay_never_repeats",
        extra.is_empty(),
        "held jump/right over collected coins stays silent: {extra:?}"
    );
    Ok(())
}

fn oracle_native(h: &mut Host) -> Result<(), String> {
    // a real running window: resume and pump without pausing so voices reach
    // the actual output stream.
    let before = h.audio_snapshot();
    oracle!(
        "native_stream_observed",
        before["manager"] == true,
        "native manager present for the audio profile: {before}"
    );
    let run = run_id(h);
    let _ = h.play.as_mut().unwrap().resume();
    let end = std::time::Instant::now() + std::time::Duration::from_millis(700);
    while std::time::Instant::now() < end {
        if h.play.as_ref().unwrap().state == State::Faulted {
            break;
        }
        let _ = h.frame(None);
    }
    let snap = h.audio_snapshot();
    oracle!(
        "native_stream_observed",
        snap["manager"] == true
            && snap["run"].as_i64() == Some(run as i64)
            && snap["nonzero"].as_u64().unwrap_or(0) > 0,
        "real default-output stream observed nonzero PCM for the running world: {snap}"
    );
    h.pause_play("");
    settle(h);
    Ok(())
}

fn oracle_lifecycle() -> Result<(), String> {
    // Neutral step: a cue emitted DURING a paused Step is consumed with
    // SuppressedByStep and no new voice; resume replays nothing new. A
    // tick-counted controlled variant (same scene, same public API) emits on
    // tick 3 so the step tick deterministically carries an emit; the real
    // main.at cannot, because a neutral step injects no new input edges.
    let step_src = "var ok=0\nvar ord=0\nvar step=0\nfn app_start(){ok=ag_char_bind(1);ok=ok+ag_camera_follow_2d(1,-10.0,-10.0,10.0,10.0,4.0,4.0)}\nfn app_update(dt float){\n step=step+1\n if step==3 {ord=ord+1;ok=ag_audio_emit(ord,0,1.0)}\n}\n";
    let mut h = start_with(
        "examples/g12-services/audio/scene.agscene",
        "step3.at",
        step_src.as_bytes().to_vec(),
        Api::Audio2V1,
    );
    let old_run = run_id(&h);
    step(&mut h, 0, None);
    step(&mut h, 0, None);
    let _ = h.play.as_mut().unwrap().single_step();
    settle(&mut h);
    let disp = last_disposition(&h);
    let stepped = last_audio(&h).unwrap_or_default();
    oracle!(
        "pause_step_stop_new_run_lifecycle",
        !stepped.is_empty() && disp.contains("SuppressedByStep"),
        "neutral step consumes ordinals with SuppressedByStep: {stepped:?} {disp}"
    );
    let stale_packet = h
        .play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .and_then(|f| f.audio.clone());
    let after_resume = {
        let _ = h.play.as_mut().unwrap().resume();
        h.play
            .as_mut()
            .unwrap()
            .dispatch(Action::default())
            .expect("dispatch");
        h.pause_play("");
        settle(&mut h);
        last_audio(&h).unwrap_or_default()
    };
    oracle!(
        "pause_step_stop_new_run_lifecycle",
        after_resume.is_empty(),
        "resume does not replay or back up suppressed sound: {after_resume:?}"
    );

    // stop: the next observation reports run 0 and no voices.
    h.stop_play();
    let snap = h.audio_snapshot();
    oracle!(
        "pause_step_stop_new_run_lifecycle",
        snap["run"].as_i64() == Some(0),
        "Stop clears the run at the next service quantum: {snap}"
    );

    // a fresh run restarts the Auto (ordinals from 1) and rejects the stale
    // run's packet (the real suppressed-step packet captured above, not a
    // synthetic one).
    let mut h2 = open_project();
    start_real(&mut h2);
    let new_run = run_id(&h2);
    oracle!(
        "pause_step_stop_new_run_lifecycle",
        new_run != old_run,
        "new run gets a fresh id ({old_run} -> {new_run})"
    );
    step(&mut h2, 0, None); // settle tick arms the grounded jump edge
    step(&mut h2, 1 << 1, Some(2)); // hold Right, deliver the Jump press edge
    let reqs = last_audio(&h2).unwrap_or_default();
    oracle!(
        "pause_step_stop_new_run_lifecycle",
        !reqs.is_empty() && reqs.iter().all(|(o, _, _)| *o == 1),
        "new run restarts the Auto ordinal series at 1: {reqs:?}"
    );
    let stale_result = match stale_packet {
        Some(stale) => {
            let cues = public_audio::resolve_cues(&h2.editor.document, &h2.editor.assets)
                .expect("resolve cues");
            let mut mixer = Mixer::default();
            mixer.begin(new_run).expect("begin");
            mixer.accept(stale, &cues, false, || Ok(()))
        }
        None => Err("no stale packet captured".to_string()),
    };
    oracle!(
        "pause_step_stop_new_run_lifecycle",
        stale_result.is_err(),
        "stale-run packet is rejected, not replayed: {stale_result:?}"
    );
    h2.stop_play();
    Ok(())
}

fn start_real(h: &mut Host) {
    let src = read("examples/g12-services/audio/main.at");
    *h = start_src_raw(&src, "real");
}

fn start_alt(h: &mut Host) {
    let src = read("examples/g12-services/audio/main-alt.at");
    *h = start_src_raw(&src, "alt");
}

fn oracle_alt_and_rejections() -> Result<(), String> {
    // the SAME coin cue rendered from the two real runs must differ because
    // the alt Auto requests gain 0.5.
    let main_coin = real_coin_pcm(start_real);
    let alt_coin = real_coin_pcm(start_alt);
    let mut differ = false;
    for (a, b) in main_coin.iter().zip(&alt_coin) {
        if (a[0] - b[0]).abs() > 1.0e-6 || (a[1] - b[1]).abs() > 1.0e-6 {
            differ = true;
            break;
        }
    }
    oracle!(
        "alt_gain_changes_real_pcm",
        differ,
        "coin span at gain 1.0 vs 0.5 produces different real PCM"
    );

    // named rejections: repeated ordinal, unknown cue, out-of-range gain.
    for (label, script) in [
        ("repeat", "var r=0\nfn app_start(){r=ag_char_bind(1);r=r+ag_camera_follow_2d(1,-10.0,-10.0,10.0,10.0,4.0,4.0)}\nfn app_update(dt float){r=ag_audio_emit(1,0,1.0);r=ag_audio_emit(1,0,1.0)}\n"),
        ("cue", "var r=0\nfn app_start(){r=ag_char_bind(1);r=r+ag_camera_follow_2d(1,-10.0,-10.0,10.0,10.0,4.0,4.0)}\nfn app_update(dt float){r=ag_audio_emit(1,3,1.0)}\n"),
        ("gain", "var r=0\nfn app_start(){r=ag_char_bind(1);r=r+ag_camera_follow_2d(1,-10.0,-10.0,10.0,10.0,4.0,4.0)}\nfn app_update(dt float){r=ag_audio_emit(1,0,1.01)}\n"),
    ] {
        let mut hv = start_with(
            "examples/g12-services/audio/scene.agscene",
            &format!("{label}.at"),
            script.as_bytes().to_vec(),
            Api::Audio2V1,
        );
        let _ = hv.play.as_mut().unwrap().resume();
        let _ = hv.play.as_mut().unwrap().dispatch(Action::default());
        let end = std::time::Instant::now() + std::time::Duration::from_secs(31);
        while hv.play.as_ref().unwrap().pending() {
            assert!(std::time::Instant::now() < end, "pump deadline");
            hv.frame(None).expect("frame");
        }
        let err = play_error(&hv);
        oracle!("cue_rejections_named", !err.is_empty(),
            "{label} violation faults by name: {err:?}");
        hv.stop_play();
    }
    Ok(())
}

fn oracle_budget() -> Result<(), String> {
    for (label, script, expect_ok) in [
        ("32 charged calls", "var r=0\nfn app_start(){r=ag_char_bind(1);r=r+ag_camera_follow_2d(1,-10.0,-10.0,10.0,10.0,4.0,4.0)}\nfn app_update(dt float){for i in 0..32 {r=ag_char_grounded(0)}}\n", true),
        ("33 charged calls", "var r=0\nfn app_start(){r=ag_char_bind(1);r=r+ag_camera_follow_2d(1,-10.0,-10.0,10.0,10.0,4.0,4.0)}\nfn app_update(dt float){for i in 0..33 {r=ag_char_grounded(0)}}\n", false),
    ] {
        let mut h = start_with(
            "examples/g12-services/audio/scene.agscene",
            &format!("{label}.at"),
            script.as_bytes().to_vec(),
            Api::Audio2V1,
        );
        let _ = h.play.as_mut().unwrap().resume();
        let _ = h.play.as_mut().unwrap().dispatch(Action::default());
        let end = std::time::Instant::now() + std::time::Duration::from_secs(31);
        while h.play.as_ref().unwrap().pending() {
            assert!(std::time::Instant::now() < end, "pump deadline");
            h.frame(None).expect("frame");
        }
        let err = play_error(&h);
        oracle!("charged_calls_32_pass_33_refused", (err.is_empty()) == expect_ok,
            "{label}: {}", if err.is_empty() { "accepted".to_string() } else { format!("fault {err:?}") });
        h.stop_play();
    }
    Ok(())
}

fn oracle_two_commands() -> Result<(), String> {
    let two = b"var ok=0\nvar ord=0\nvar step=0\nfn app_start(){ok=ag_char_bind(1);ok=ok+ag_camera_follow_2d(1,-10.0,-10.0,10.0,10.0,4.0,4.0)}\nfn app_update(dt float){\n step=step+1\n if step==3 {\n  ord=ord+1;ok=ag_audio_emit(ord,0,1.0)\n  ord=ord+1;ok=ag_audio_emit(ord,1,0.5)\n }\n}\n";
    let mut h2 = start_with(
        "examples/g12-services/audio/scene.agscene",
        "two.at",
        two.to_vec(),
        Api::Audio2V1,
    );
    step(&mut h2, 0, None);
    step(&mut h2, 0, None);
    step(&mut h2, 0, None);
    let reqs = last_audio(&h2)
        .filter(|r| !r.is_empty())
        .unwrap_or_default();
    oracle!(
        "real_action_cues_one_shot_pcm",
        reqs == vec![(1, 0usize, 1.0f32), (2, 1usize, 0.5f32)],
        "two audio commands share one callback with ordered ordinals: {reqs:?}"
    );
    h2.stop_play();
    Ok(())
}

// ------------------------------------------------------------------ main --

fn bound_sources() -> serde_json::Value {
    let files: [(&str, &str); 12] = [
        ("example.json", "examples/g12-services/example.json"),
        (
            "audio/scene.agscene",
            "examples/g12-services/audio/scene.agscene",
        ),
        ("audio/main.at", "examples/g12-services/audio/main.at"),
        (
            "audio/main-alt.at",
            "examples/g12-services/audio/main-alt.at",
        ),
        (
            "audio/bank-audit.json",
            "examples/g12-services/audio/bank-audit.json",
        ),
        ("audio/README.md", "examples/g12-services/audio/README.md"),
        (
            "audio/SOURCE-README.md",
            "examples/g12-services/audio/SOURCE-README.md",
        ),
        (
            "audio/SOURCE-LICENSE.md",
            "examples/g12-services/audio/SOURCE-LICENSE.md",
        ),
        (
            &format!("audio/assets/{BANK_SHA}.wav"),
            &format!("examples/g12-services/audio/assets/{BANK_SHA}.wav"),
        ),
        (
            "audio/sources/jump.ogg",
            "examples/g12-services/audio/sources/jump.ogg",
        ),
        (
            "audio/sources/coin.ogg",
            "examples/g12-services/audio/sources/coin.ogg",
        ),
        (
            "audio/sources/land.ogg",
            "examples/g12-services/audio/sources/land.ogg",
        ),
    ];
    let mut m = serde_json::Map::new();
    for (store, actual) in files {
        m.insert(
            store.to_string(),
            serde_json::Value::String(sha_hex(&read(actual))),
        );
    }
    json!({"g12/audio": m})
}

fn bound_licenses() -> serde_json::Value {
    let rel = format!("licenses/{BANK_SHA}.LICENSE");
    json!({ rel: sha_hex(&read(&format!("licenses/{BANK_SHA}.LICENSE"))) })
}

#[test]
fn gallery_g12a_windowless_acceptance() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(run_all)
        .expect("big-stack thread")
        .join()
        .expect("acceptance body panicked");
}

fn panic_message(p: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic".to_string()
    }
}

fn run_all() {
    let mut failures: Vec<String> = Vec::new();
    {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let src = read("examples/g12-services/audio/main.at");
            let mut h = start_src_raw(&src, "entry");
            oracle_scene_cue_bank(&h)?;
            oracle_chain(&mut h)?;
            oracle_native(&mut h)?;
            oracle_lifecycle()?;
            oracle_two_commands()?;
            h.stop_play();
            Ok(())
        }));
        match result {
            Ok(Ok(())) => {}
            Ok(Err(e)) => failures.push(e),
            Err(p) => failures.push(format!("chain panicked: {}", panic_message(p))),
        }
    }
    for (name, body) in [
        (
            "alt_rejections",
            oracle_alt_and_rejections as fn() -> Result<(), String>,
        ),
        ("budget", oracle_budget),
    ] {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => failures.push(e),
            Err(p) => failures.push(format!("{name} panicked: {}", panic_message(p))),
        }
    }
    let receipt = json!({
        "schema": "ag-examples.g12-receipt/1",
        "runner_sha256": std::env::var("G12_RUNNER_SHA").unwrap_or_default(),
        "oracles": ORACLES.lock().unwrap().clone(),
        "sources": bound_sources(),
        "license_sources": bound_licenses(),
    });
    let out = env_root("G12_RECEIPT");
    std::fs::create_dir_all(out.parent().unwrap()).expect("receipt dir");
    std::fs::write(&out, serde_json::to_vec_pretty(&receipt).unwrap()).expect("write receipt");
    assert!(
        failures.is_empty(),
        "failed oracles:\n{}",
        failures.join("\n")
    );
}
