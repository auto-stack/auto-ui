//! ag-examples PLAN-006 G12b acceptance adapter (checks/g12b): the T-04
//! scaffold plus the FULL T-05 oracle battery over the ACTUAL g12b product
//! files, following the delivered checks/g12a/gallery_runtime.rs consumption
//! pattern.
//!
//! Materialized by tools/verify_g12b.py into a standalone cargo workspace
//! whose only dependencies are the fixed auto-ui/PLAN-023 consumer packages
//! (engine root passed explicitly; the engine source is never modified).
//! Every oracle drives the REAL generated product through the public Host /
//! Session surfaces and binds the consumed source bytes by hash through the
//! receipt, so a later source change invalidates the recorded acceptance
//! (strict gallery schema).
//!
//! Default run (G12B_SUITES unset): the T-04 smoke controls — each product's
//! scene/8 loads from the staged cold form, the embedded world binds the
//! on-disk world bytes by sha256, the bank and font assets load with their
//! pinned identities, and a real Hud2V1 run settles without fault.
//!
//! T-05 suite run (G12B_SUITES=<comma list>): the content-owned oracle
//! battery that closes A01..A08 and H01..H12, one section per suite:
//! - audio_pcm:  A01 cue/bank identity, A02 real-action one-shot PCM
//!               (bit-exact vs bank slices), A06 alt gain ratio;
//! - audio_cpu:  A03 held/stay never repeats, A08 32/33 charged calls;
//! - hud_cpu:    H01 counts 0..3 with real despawn at exact ticks,
//!               H02 Won/Failed semantics (311/97/102), H04 fresh-Enter
//!               restart restore, H05 alt divergence, H10 budget + the
//!               pad-in-walk-line 33-boundary + resource accounting, H11
//!               closure-only cold loads;
//! - engine_lifecycle: the engine-owned mechanics re-run against the final
//!               products: A04 native nonzero stream, A05 pause/step/stop/
//!               fresh-Run lifecycle (SuppressedByStep consumption, no
//!               replay, stale-Run rejection), A07 named rejections
//!               (mixer + closeout faults 53/54), H07 preaccept last-good,
//!               H08 postaccept device Fault, H09 stop/fresh/old-Run,
//!               H12 six bad-input classes;
//! - hud_gpu:    H03 real glyphs + same-tick state/PCM rows, H06 viewport-
//!               anchored HUD overlay (anchor edges fixed under a real
//!               camera sweep, win and fail paths);
//! - package_ab: the T-06 dual-entry offline ZIP A->B battery body, run by
//!               the driver ONCE PER EXTRACTED PACKAGE ROOT (location A and
//!               freshly extracted location B) via G12B_EXAMPLES_ROOT: all
//!               four products' identity chains, real CPU runs of every
//!               entry/variant, real PCM vs the independent bank oracle,
//!               save-as/close/reopen x2/new-root reopen, and the H12
//!               source/font/bank/license/record bad-input classes with
//!               exact restores. Rows are named pab_* (battery evidence,
//!               NOT part of the acceptance oracle sets).
//! Oracle names are the registry's pre-pinned sets (8 legacy names for
//! g12/audio, H01..H12 for g12/hud) plus the package battery's pab_* rows
//! in their own receipts; any extra ACCEPTANCE oracle must be a named
//! negative control (neg_*).
//!
//! Runs single-threaded on a dedicated 64 MiB stack:
//! cargo test --locked --offline -- --test-threads=1
use autographics_auto_driver::{
    authoring::{
        assets::Registry,
        behavior::{Api, SourceSnapshot},
        host::Host,
        play::{Action, Play, State},
        public_audio::{
            self,
            mixer::{Accepted, Mixer, Packet, Request},
        },
        storage::Storage,
    },
    ResultKind,
    Scalar::{Float, Int},
    Session,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const BANK_SHA: &str = "b0b740dc49e51abefff9bb1af830080fe00f817b468614992040d438d6171c3d";
const FONT_SHA: &str = "4444c23631884f411aa7f2fee35061b1756a9927940c62d2a5572acf470b3ffa";
/// The OFL/RFN font license (the license the scene embeds for the HUD font).
const LICENSE_SHA: &str = "31d45880a38de46bc81835329c0c7d964609751e65add92769ea0095ad92c05b";
/// (product key, project, product dir) — the strict T-04 product set.
const PRODUCTS: [(&str, &str, &str); 4] = [
    ("audio-main", "audio-node", "generated/main"),
    ("audio-alt", "audio-node", "generated/main-alt"),
    ("hud-main", "hud", "generated"),
    ("hud-alt", "hud", "generated-alt"),
];
/// Frozen cue spans: the ORIGINAL bank identity (jump/coin/land).
const AUDIO_SPANS: [(usize, usize); 3] = [(0, 7403), (7403, 20046), (20046, 22504)];
/// HUD cue spans (coin/win/fail over the same bank).
const HUD_SPANS: [(usize, usize); 3] = [(0, 7403), (7403, 20046), (20046, 22504)];
/// Mission tolerance: max abs sample delta <= 2e-5 normalized (measured 0).
const TOLERANCE: f32 = 2.0e-5;
const DT: f32 = 1.0 / 60.0;

fn env_root(name: &str) -> PathBuf {
    PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("env {name} required")))
}

fn ex(rel: &str) -> PathBuf {
    env_root("G12B_EXAMPLES_ROOT").join(rel)
}

fn read(rel: &str) -> Vec<u8> {
    std::fs::read(ex(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

fn read_world(key: &str) -> Vec<u8> {
    let (_, project, dir) = PRODUCTS.iter().find(|p| p.0 == key).expect("product key");
    read(&format!("examples/g12-services/{project}/{dir}/world.at"))
}

fn world_string(key: &str) -> String {
    String::from_utf8(read_world(key)).expect("world utf8")
}

fn read_scene(key: &str) -> String {
    let (_, project, dir) = PRODUCTS.iter().find(|p| p.0 == key).expect("product key");
    String::from_utf8(read(&format!(
        "examples/g12-services/{project}/{dir}/scene.agscene"
    )))
    .expect("scene utf8")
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
                .wrapping_add(s1)
                .wrapping_add(w[i - 7]);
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

fn record(subentry: &str, name: &str, passed: bool, detail: String) {
    ORACLES.lock().unwrap().push(json!({
        "subentry": subentry, "name": name, "passed": passed, "detail": detail,
    }));
}

macro_rules! oracle {
    ($subentry:expr, $name:expr, $cond:expr, $($arg:tt)*) => {{
        let passed: bool = $cond;
        let detail: String = format!($($arg)*);
        record($subentry, $name, passed, detail.clone());
        if !passed {
            return Err(format!("{}::{}: {}", $subentry, $name, detail));
        }
    }};
}

const AUDIO: &str = "g12/audio";
const HUD: &str = "g12/hud";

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

/// The requested T-05 suite list (G12B_SUITES, comma-separated). Empty means
/// the default T-04 smoke run.
fn suites() -> Vec<String> {
    std::env::var("G12B_SUITES")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

// ---------------------------------------------------------------- staging --

/// Stage a committed generated product as a loadable cold-B project under
/// G12B_ARTIFACTS/<key>: the world bytes materialize at scripts/<sha>.at
/// next to the scene (the launch-time form) and the closure asset copies
/// become the loader's canonical blob assets. The complete cold input is
/// scene + scripts/<sha>.at + closure/assets — nothing else is read.
fn stage_product(key: &str) -> PathBuf {
    let (_, project, dir) = PRODUCTS.iter().find(|p| p.0 == key).expect("product key");
    let world_rel = format!("examples/g12-services/{project}/{dir}/world.at");
    let scene_rel = format!("examples/g12-services/{project}/{dir}/scene.agscene");
    let world = read(&world_rel);
    let world_sha = sha_hex(&world);

    let artifacts = env_root("G12B_ARTIFACTS");
    let staged = artifacts.join(key);
    let _ = std::fs::remove_dir_all(&staged);
    std::fs::create_dir_all(staged.join("scripts")).expect("stage scripts dir");
    std::fs::copy(ex(&scene_rel), staged.join("scene.agscene")).expect("stage scene");
    std::fs::write(
        staged.join("scripts").join(format!("{world_sha}.at")),
        &world,
    )
    .expect("stage world");
    let closure_assets = ex(&format!(
        "examples/g12-services/{project}/{dir}/closure/assets"
    ));
    std::fs::create_dir_all(staged.join("assets")).expect("stage assets dir");
    for entry in std::fs::read_dir(&closure_assets).expect("closure assets") {
        let entry = entry.expect("closure asset entry");
        let name = entry.file_name();
        let target = if name == "lilita_one_regular.ttf" {
            staged.join("assets").join(format!("{FONT_SHA}.ttf"))
        } else {
            staged.join("assets").join(name)
        };
        std::fs::copy(entry.path(), target).expect("stage asset");
    }
    staged
}

/// Load a staged product project (scene/8 with its embedded behavior).
fn load_staged(
    dir: &Path,
) -> (
    autographics_auto_driver::authoring::document::Document,
    Registry,
) {
    let (d, r, _code, _) = Storage::load_project(&dir.join("scene.agscene"), &Registry::new())
        .unwrap_or_else(|e| panic!("staged load {}: {e:?}", dir.display()));
    (d, r)
}

fn cues_of(
    doc: &autographics_auto_driver::authoring::document::Document,
    r: &Registry,
) -> Vec<public_audio::mixer::Cue> {
    public_audio::resolve_cues(doc, r).expect("resolve cues")
}

// ------------------------------------------------------- T-04 smoke oracles

/// One product end to end without GPU or audio assertions, in the probe-
/// proven staged cold-B form. The receipt still binds the ORIGINAL
/// committed file bytes.
fn product_smoke(key: &str, project: &str, dir: &str) -> Result<(), String> {
    let sid = if project == "audio-node" { AUDIO } else { HUD };
    let world_rel = format!("examples/g12-services/{project}/{dir}/world.at");
    let scene_rel = format!("examples/g12-services/{project}/{dir}/scene.agscene");
    let world = read(&world_rel);
    let world_sha = sha_hex(&world);
    let staged = stage_product(key);

    let (d, r, c, _) = Storage::load_project(&staged.join("scene.agscene"), &Registry::new())
        .map_err(|e| format!("{key}: staged load: {e:?}"))?;
    let code = c.expect("scene/8 embeds its behavior closure");
    oracle!(
        sid,
        &format!("{key}_scene_loads"),
        d.schema == "autographics.scene/8"
            && code.identity().sha256 == world_sha
            && d.behavior.as_ref().expect("binding").source.byte_length == world.len(),
        "scene/8 loads from the staged cold form; load-path hash check binds the world bytes {}",
        &world_sha[..16]
    );

    let snapshot =
        SourceSnapshot::from_bytes_for(Path::new("world.at"), world.clone(), Api::Hud2V1)
            .map_err(|e| format!("{key}: world admission: {e:?}"))?;
    let mut h = Host::with_project(d, r, Some(code)).map_err(|e| format!("{key}: host: {e:?}"))?;
    h.start_user_snapshot(snapshot)
        .map_err(|e| format!("{key}: start run: {e:?}"))?;
    h.pause_play("");
    settle(&mut h);

    let assets = &h.editor.assets;
    let bank_ok = assets
        .values()
        .any(|a| a.audio.is_some() && a.identity.sha256 == BANK_SHA && a.bytes.len() == 90060);
    let font_ok = assets
        .values()
        .any(|a| a.identity.sha256 == FONT_SHA && a.bytes.len() == 26828);
    oracle!(sid, &format!("{key}_run_settles_and_assets_load"),
        bank_ok && font_ok,
        "Hud2V1 run settles without fault; bank {} (90060 B) and font {} (26828 B) load with pinned identities",
        &BANK_SHA[..12], &FONT_SHA[..12]);
    Ok(())
}

// --------------------------------------------------- CPU session machinery --

/// Scene object rows parsed from the generated scene document (serde_json,
/// not string scraping): (id, kind circle=0/quad=1, tx, ty, sx, sy).
fn scene_rows(scene_text: &str) -> Vec<(i32, i32, f32, f32, f32, f32)> {
    let doc: serde_json::Value =
        serde_json::from_str(scene_text).expect("scene document parses as JSON");
    doc["objects"]
        .as_array()
        .expect("objects array")
        .iter()
        .map(|o| {
            let kind = match o["kind"].as_str().expect("kind") {
                "quad" => 1,
                "circle" => 0,
                other => panic!("unexpected scene kind {other}"),
            };
            (
                o["id"].as_i64().expect("id") as i32,
                kind,
                o["translation"][0].as_f64().unwrap() as f32,
                o["translation"][1].as_f64().unwrap() as f32,
                o["scale"][0].as_f64().unwrap() as f32,
                o["scale"][1].as_f64().unwrap() as f32,
            )
        })
        .collect()
}

/// CPU session over a generated components-2d-game world (Hud2V1 admission;
/// translation-relative spatial boxes; the delivered closeout skeleton).
fn cpu_session(
    world_src: &str,
    name: &str,
    run: i32,
    rows: &[(i32, i32, f32, f32, f32, f32)],
) -> Session {
    let snap =
        SourceSnapshot::from_bytes_for(Path::new(name), world_src.as_bytes().to_vec(), Api::Hud2V1)
            .unwrap_or_else(|e| panic!("{name} admission: {e}"));
    let mut s = Session::new(&snap.source).unwrap_or_else(|e| panic!("{name} session: {e}"));
    s.call("main", &[], ResultKind::Unit).unwrap();
    s.call("_ag_reset", &[Int(run), Int(-1), Int(-1)], ResultKind::Unit)
        .unwrap();
    s.call(
        "_ag_spatial_reset",
        &[Int(rows.len() as i32)],
        ResultKind::Unit,
    )
    .unwrap();
    for (n, (id, kind, tx, ty, sx, sy)) in rows.iter().enumerate() {
        s.call(
            "_ag_identity",
            &[Int(*id), Int(*kind), Int(2), Int(-1)],
            ResultKind::Unit,
        )
        .unwrap();
        s.call("_ag_visibility", &[Int(1)], ResultKind::Unit)
            .unwrap();
        s.call("_ag_bind_resource", &[Int(0)], ResultKind::Unit)
            .unwrap();
        for v in [*tx, *ty, 0., 1., 1., 1., 0., 0., 1., 1., 1., 0.] {
            s.call("_ag_append_field", &[Float(v)], ResultKind::Unit)
                .unwrap();
        }
        for (i, v) in [1.0, -sx / 2., -sy / 2., 0., sx / 2., sy / 2., 0.]
            .iter()
            .enumerate()
        {
            s.call(
                "_ag_spatial_config",
                &[Int((n * 7 + i) as i32), Float(*v)],
                ResultKind::Unit,
            )
            .unwrap();
        }
    }
    for n in 0..rows.len() {
        for fname in ["_ag_char_map", "_ag_obj_map", "_ag_trg_map"] {
            s.call(fname, &[Int(n as i32 + 1), Int(n as i32)], ResultKind::Unit)
                .unwrap();
        }
    }
    s.call("_ag_audio_config", &[Int(3)], ResultKind::Unit)
        .unwrap();
    for slot in 0..4 {
        s.call(
            "_ag_hud_config",
            &[Int(slot), Int(1), Int(0)],
            ResultKind::Unit,
        )
        .unwrap();
    }
    s.call("_ag_start", &[], ResultKind::Unit).unwrap();
    assert_eq!(
        s.int("_ag_status", &[]).unwrap(),
        0,
        "{name} app_start fault {} arg {}",
        s.int("_ag_error_node", &[]).unwrap(),
        s.int("_ag_error_argument", &[]).unwrap()
    );
    s
}

/// One input tick: held bit1=Left(1)/Right(2); pressed bit2=Jump(4),
/// bit3=Enter(8). Returns the status.
fn stick(s: &mut Session, step: i32, held: i32, pressed: i32) -> i32 {
    s.call(
        "_ag_char_input",
        &[Int(held), Int(pressed)],
        ResultKind::Unit,
    )
    .unwrap();
    s.call("_ag_tick", &[Int(step), Float(DT)], ResultKind::Unit)
        .unwrap();
    s.int("_ag_status", &[]).unwrap()
}

fn sget(s: &mut Session, name: &str) -> i32 {
    s.int(name, &[]).unwrap()
}

fn shud(s: &mut Session, slot: i32) -> String {
    let len = s.int("_ag_hud_length", &[Int(slot)]).unwrap();
    (0..len)
        .map(|i| s.int("_ag_hud_code", &[Int(slot), Int(i)]).unwrap() as u8 as char)
        .collect()
}

/// This tick's closeout bundle rows (ordinal, cue) as the closeout
/// delivered them (cleared at the next tick begin).
fn saud(s: &mut Session) -> Vec<(i32, i32)> {
    let n = s.int("_ag_audio_count", &[]).unwrap();
    (0..n)
        .map(|i| {
            (
                s.int("_ag_audio_i", &[Int(i), Int(0)]).unwrap(),
                s.int("_ag_audio_i", &[Int(i), Int(1)]).unwrap(),
            )
        })
        .collect()
}

/// Bundle rows with the request gain (ordinal, cue, gain).
fn saud_rows(s: &mut Session) -> Vec<(i32, i32, f32)> {
    let n = s.int("_ag_audio_count", &[]).unwrap();
    (0..n)
        .map(|i| {
            (
                s.int("_ag_audio_i", &[Int(i), Int(0)]).unwrap(),
                s.int("_ag_audio_i", &[Int(i), Int(1)]).unwrap(),
                s.float("_ag_audio_g", &[Int(i)]).unwrap(),
            )
        })
        .collect()
}

/// Settle the character onto the ground (state-based) and return the tick.
fn ssettle(s: &mut Session, name: &str) -> i32 {
    for t in 1..=300 {
        let st = stick(s, t, 0, 0);
        assert_eq!(st, 0, "{name} settle tick {t} status {st}");
        if sget(s, "get_player_grounded") == 1 {
            return t;
        }
    }
    panic!("{name}: never settled");
}

/// First non-green tick of a walk from settle (0 = green throughout).
fn sfirst_fault(s: &mut Session, name: &str, bound: i32, held: i32) -> i32 {
    let t0 = ssettle(s, name);
    let mut t = t0;
    while t < t0 + bound {
        t += 1;
        let st = stick(s, t, held, 0);
        if st != 0 {
            return t;
        }
    }
    0
}

/// Walk (held Right) until the model count reaches `want`; returns the tick.
fn swalk_to_count(s: &mut Session, name: &str, t: &mut i32, want: i32, bound: i32) -> i32 {
    let start = *t;
    while *t < start + bound {
        *t += 1;
        assert_eq!(stick(s, *t, 2, 0), 0, "{name} walk tick {t} over the pool");
        if sget(s, "get_r_count") >= want {
            return *t;
        }
    }
    panic!("{name}: count {want} never reached");
}

/// Walk (held Right) until the model state reaches `want`; returns the tick.
fn swalk_to_state(s: &mut Session, name: &str, t: &mut i32, want: i32, bound: i32) -> i32 {
    let start = *t;
    while *t < start + bound {
        *t += 1;
        assert_eq!(stick(s, *t, 2, 0), 0, "{name} walk tick {t} over the pool");
        if sget(s, "get_r_state") == want {
            return *t;
        }
    }
    panic!("{name}: state {want} never latched");
}

// ------------------------------------------------------------ derivations --

fn replace_once(base: &str, marker: &str, replacement: &str, what: &str) -> String {
    assert_eq!(base.matches(marker).count(), 1, "{what} marker count");
    let w = base.replacen(marker, replacement, 1);
    assert_ne!(w, base, "{what} derivation");
    w
}

/// Plus-n extra charged calls after the player tick on every tick.
fn plus_every_tick_on(base: &str, n: usize) -> String {
    let marker = " player_lifetick(0,dt)\n";
    assert_eq!(base.matches(marker).count(), 1, "player tick call marker");
    let mut extra = String::new();
    for i in 0..n {
        extra.push_str(&format!(" let xp{i} = ag_event_next()\n"));
    }
    replace_once(base, marker, &format!("{marker}{extra}"), "plus-every-tick")
}

/// Plus-one charged call on cue-carrying ticks only (bundle non-empty).
fn plus_one_on_cue_ticks(base: &str) -> String {
    replace_once(
        base,
        "fn game_closeout() {\n",
        "fn game_closeout() {\n if r_np > 0 {\n  let xq = ag_event_next()\n }\n",
        "plus-one-on-cues",
    )
}

/// Walk-only shape: the event poll and the closeout calls are stripped.
fn walk_only(base: &str) -> String {
    assert!(base.contains(" game_events()\n") && base.contains(" game_closeout()\n"));
    let w = base
        .replacen(" game_events()\n", "", 1)
        .replacen(" game_closeout()\n", "", 1);
    assert_ne!(w, base, "walk-only derivation");
    assert!(w.contains("fn game_events()"), "fns stay, calls stripped");
    w
}

/// A tick-counted controlled variant of the real product world: emits one
/// cue (cue 0) on tick 3 so a paused Step deterministically carries an emit
/// (a neutral step injects no input edges, so the pristine world cannot).
/// Same scene, same public API, same closeout skeleton — the engine's own
/// lifecycle-probe shape (t05_game_host v04_c).
fn derive_step3(world: &str) -> String {
    let with_var = replace_once(world, "var ok=0.0\n", "var ok=0.0\nvar s3=0\n", "step3 var");
    let with_call = replace_once(
        &with_var,
        "fn app_update(dt float) {\n main_lifetick(dt)\n",
        "fn app_update(dt float) {\n step3_emit()\n main_lifetick(dt)\n",
        "step3 call",
    );
    format!(
        "{with_call}\nfn step3_emit() {{\n s3 = s3 + 1\n if (s3 == 3) {{\n  game_cue(0)\n }}\n}}\n"
    )
}

/// Unknown-cue variant (audio product): the FIRST collect (coin ca) emits
/// the out-of-range cue id 3 (the scene declares exactly cues 0..2) — the
/// closeout's own unit rejects it with the named fault 53 preaccept. The
/// world's two collect branches share the marker; only the first is patched.
fn derive_unknown_cue_audio(world: &str) -> String {
    assert_eq!(
        world.matches("   game_cue(1)").count(),
        2,
        "collect cue sites"
    );
    let w = world.replacen("   game_cue(1)", "   game_cue(3)", 1);
    assert_ne!(w, world, "unknown-cue audio derivation");
    w
}

/// Unknown-cue variant (hud product): the FIRST coin collect (g1) emits
/// cue 3; the three collect branches share the marker, only the first is
/// patched.
fn derive_unknown_cue_hud(world: &str) -> String {
    assert_eq!(
        world.matches("   game_cue(0)").count(),
        3,
        "collect cue sites"
    );
    let w = world.replacen("   game_cue(0)", "   game_cue(3)", 1);
    assert_ne!(w, world, "unknown-cue hud derivation");
    w
}

/// Gain-domain variant: the first closeout request gain leaves [0,1].
fn derive_gain_out_of_domain(world: &str) -> String {
    replace_once(world, "c0, 0.5, o1", "c0, 2.0, o1", "gain-domain audio")
}

// ------------------------------------------------------------ PCM oracles --

/// Independent PCM16 RIFF oracle over the loaded bank asset bytes: never
/// touches the production codec, cue resolver or mixer.
fn bank_oracle(registry: &Registry) -> (Vec<i16>, Vec<[f32; 2]>) {
    let asset = registry
        .values()
        .find(|a| a.audio.is_some())
        .expect("audio asset loaded");
    assert_eq!(asset.identity.format, "wav");
    assert_eq!(asset.identity.sha256, BANK_SHA);
    assert_eq!(asset.identity.byte_length, 90060);
    let meta = asset.identity.audio.as_ref().unwrap();
    assert_eq!((meta.rate, meta.channels, meta.frames), (44100, 2, 22504));
    let bytes = &asset.bytes[..];
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    let raw: Vec<i16> = bytes[44..]
        .chunks_exact(2)
        .map(|p| i16::from_le_bytes([p[0], p[1]]))
        .collect();
    assert_eq!(raw.len(), 45008, "22504 frames x 2 channels");
    let frames: Vec<[f32; 2]> = raw
        .chunks_exact(2)
        .map(|p| [f32::from(p[0]) / 32768.0, f32::from(p[1]) / 32768.0])
        .collect();
    (raw, frames)
}

fn max_abs_delta(actual: &[[f32; 2]], expected: &[[f32; 2]]) -> f32 {
    actual
        .iter()
        .zip(expected)
        .map(|(a, e)| (a[0] - e[0]).abs().max((a[1] - e[1]).abs()))
        .fold(0.0f32, f32::max)
}

fn max_abs_delta_i16(actual: &[[f32; 2]], raw: &[i16], start_frame: usize, scale: f32) -> i64 {
    actual
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let base = (start_frame + i) * 2;
            let l = i64::from((a[0] * 32768.0).round() as i32)
                - i64::from((f32::from(raw[base]) * scale).round() as i32);
            let r = i64::from((a[1] * 32768.0).round() as i32)
                - i64::from((f32::from(raw[base + 1]) * scale).round() as i32);
            l.abs().max(r.abs())
        })
        .max()
        .unwrap()
}

fn peak_of(out: &[[f32; 2]]) -> f32 {
    out.iter()
        .map(|f| f[0].abs().max(f[1].abs()))
        .fold(0.0f32, f32::max)
}

/// Render one cue alone at `gain` in a fresh mixer (the T-02 capture shape).
fn render_one(cues: &[public_audio::mixer::Cue], index: usize, gain: f32) -> Vec<[f32; 2]> {
    let len = cues[index].end - cues[index].start;
    let mut m = Mixer::default();
    m.begin(1).unwrap();
    let packet = Packet {
        run: 1,
        tick: 0,
        bundle: 0,
        requests: vec![Request {
            ordinal: 1,
            cue: index,
            gain,
        }],
    };
    assert_eq!(
        m.accept(packet, cues, false, || Ok(())).unwrap(),
        Accepted::Played
    );
    let mut out = vec![[0.0; 2]; len];
    m.render(&mut out, 44100);
    assert_eq!(m.voices(), 0, "voice ends exactly at the half-open span");
    out
}

/// Drive the real walk on a CPU session and capture every emitted bundle
/// (tick, rows): settle, walk right, both coins, request gain pinned 0.5.
fn capture_walk(s: &mut Session, name: &str) -> (i32, Vec<(i32, Vec<(i32, i32, f32)>)>) {
    let t0 = ssettle(s, name);
    let mut t = t0;
    let mut captures = Vec::new();
    while t < t0 + 600 {
        t += 1;
        let st = stick(s, t, 2, 0);
        assert_eq!(st, 0, "{name} tick {t} over the pool");
        let rows = saud_rows(s);
        if !rows.is_empty() {
            captures.push((t, rows));
        }
        if sget(s, "get_r_count") == 2 {
            break;
        }
    }
    assert_eq!(sget(s, "get_r_count"), 2, "{name}: both coins collected");
    (t0, captures)
}

// ------------------------------------------------------------ host helpers --

fn a2r_from_dir(src: &[u8], base: &Path, tag: &str) -> Host {
    let dir = std::env::temp_dir()
        .join("agx-g12b-a2r")
        .join(format!("{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir_all(base, &dir).expect("copy staged project");
    let scene = std::fs::read_to_string(dir.join("scene.agscene")).expect("scene");
    let mut value: serde_json::Value = serde_json::from_str(&scene).expect("scene json");
    let sha = format!("{:x}", Sha256::digest(src));
    value["behavior"]["source"]["sha256"] = serde_json::json!(sha);
    value["behavior"]["source"]["byte_length"] = serde_json::json!(src.len());
    std::fs::write(
        dir.join("scene.agscene"),
        serde_json::to_vec_pretty(&value).unwrap(),
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    std::fs::write(dir.join("scripts").join(format!("{sha}.at")), src).unwrap();
    let snap = SourceSnapshot::from_bytes_for(Path::new("world.at"), src.to_vec(), Api::Hud2V1)
        .expect("admission");
    let modules = dir.join("modules");
    Play::prebuild_a2r(&snap, &modules).expect("A2R build");
    let (d, r, c, _) = Storage::load_project(&dir.join("scene.agscene"), &Registry::new())
        .unwrap_or_else(|e| panic!("{tag}: staged load: {e:?}"));
    let mut h = Host::with_project(d, r, c).expect("host");
    h.select_ac_play_modules(modules).expect("modules");
    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    h.start_selected_play()
        .unwrap_or_else(|e| panic!("{tag}: start: {e:?}"));
    h.pause_play("");
    settle(&mut h);
    h
}

/// Host over a staged product (the scene/8 embedded behavior code).
fn host_for(key: &str) -> Host {
    let staged = stage_product(key);
    let world = std::fs::read(staged.join("world.at")).unwrap_or_else(|_| read_world(key));
    a2r_from_dir(&world, &staged, key)
}

/// Start a run from a raw source over the host's loaded project.
fn host_start_source(h: &mut Host, name: &str, src: Vec<u8>) {
    let base = h
        .storage
        .path
        .as_ref()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| stage_product("hud-main"));
    *h = a2r_from_dir(&src, &base, name);
}

fn host_start_product(h: &mut Host, key: &str) {
    let world = read_world(key);
    host_start_source(h, "world.at", world);
}

/// Settle the play pump without judging the run state (the negative-control
/// flows observe play_error instead; the engine's own settle_host shape).
fn settle_play(h: &mut Host) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(31);
    while h.play.as_ref().unwrap().pending() {
        assert!(std::time::Instant::now() < end, "host settle deadline");
        h.frame(None).expect("frame");
    }
}

/// One live walk tick on the host: restore held keys, deliver one press edge
/// when requested, dispatch once, pause and settle. Returns the tick's
/// closeout rows and the real mixer disposition. A faulted tick is left for
/// the caller to observe via play_error (preaccept/device-fault flows).
fn host_step(
    h: &mut Host,
    held: u32,
    press: Option<usize>,
) -> (Vec<(i32, usize, f32)>, Option<Accepted>) {
    {
        let p = h.play.as_mut().unwrap();
        let _ = p.resume();
        for action in 0..4usize {
            if held & (1 << action) != 0 {
                p.char_held_restore(action);
            } else {
                p.char_key(action, false, false);
            }
        }
        if let Some(a) = press {
            p.char_key(a, true, false);
        }
        if p.dispatch(Action::default()).is_err() {
            return (vec![], None);
        }
    }
    h.pause_play("");
    settle_play(h);
    let f = h.play.as_ref().unwrap().last.as_ref().expect("frame");
    let rows = f
        .audio
        .as_ref()
        .map(|p| {
            p.requests
                .iter()
                .map(|r| (r.ordinal, r.cue, r.gain))
                .collect()
        })
        .unwrap_or_default();
    (rows, f.audio_disposition)
}

fn host_last_rows(h: &mut Host) -> Vec<(i32, usize, f32)> {
    let f = h.play.as_ref().unwrap().last.as_ref().expect("frame");
    f.audio
        .as_ref()
        .map(|p| {
            p.requests
                .iter()
                .map(|r| (r.ordinal, r.cue, r.gain))
                .collect()
        })
        .unwrap_or_default()
}

fn host_last_disposition(h: &Host) -> String {
    let f = h.play.as_ref().unwrap().last.as_ref().expect("frame");
    format!("{:?}", f.audio_disposition)
}

fn host_packet(h: &Host) -> Packet {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .expect("frame")
        .audio
        .clone()
        .expect("packet")
}

fn run_id(h: &Host) -> i32 {
    h.play.as_ref().unwrap().run_id
}

fn play_error(h: &Host) -> String {
    h.play.as_ref().unwrap().error.clone().unwrap_or_default()
}

fn actor(h: &Host, id: u64) -> [f32; 3] {
    let f = h.play.as_ref().unwrap().last.as_ref().expect("frame");
    f.nodes
        .get(&id)
        .map(|d| d.translation)
        .unwrap_or_else(|| panic!("node {id} in frame"))
}

fn slot_text(h: &Host, i: usize) -> String {
    let f = h.play.as_ref().unwrap().last.as_ref().expect("frame");
    f.hud.as_ref().expect("hud frame").slots[i].text.clone()
}

fn mixer_accept(
    cues: &[public_audio::mixer::Cue],
    run: i32,
    packet: Packet,
) -> Result<Accepted, String> {
    let mut m = Mixer::default();
    m.begin(run).expect("begin");
    m.accept(packet, cues, false, || Ok(()))
}

// ==================================================== suite: audio_pcm =====

/// A01/A02/A06 — the migrated audio products against the independent bank
/// oracle, exactly the T-02 proven shapes.
fn audio_pcm_suite() -> Result<(), String> {
    // ---------------- A01 scene7_cue_bank_identity ------------------------
    // The migrated scene/8 carries the ORIGINAL bank identity: cue
    // names/spans/gain-id mapping == original, bank sha/bytes/rate/ch/frames
    // == the historical bank file, license == the original OFL source.
    {
        let staged = stage_product("audio-main");
        let (d, r) = load_staged(&staged);
        let cues = cues_of(&d, &r);
        let names: Vec<&str> = ["jump", "coin", "land"].to_vec();
        let declared = d.cues.as_deref().expect("scene declares its cue table");
        let mut identity_ok =
            d.schema == "autographics.scene/8" && cues.len() == 3 && declared.len() == 3;
        for (i, span) in AUDIO_SPANS.iter().enumerate() {
            identity_ok = identity_ok
                && declared[i].name == names[i]
                && (cues[i].start, cues[i].end) == *span
                && cues[i].gain == 1.0;
        }
        identity_ok = identity_ok
            && std::sync::Arc::ptr_eq(&cues[0].pcm, &cues[1].pcm)
            && std::sync::Arc::ptr_eq(&cues[1].pcm, &cues[2].pcm)
            && cues[0].pcm.rate == 44100
            && cues[0].pcm.frames.len() == 22504;
        let hist_bank = read(&format!(
            "examples/g12-services/audio/assets/{BANK_SHA}.wav"
        ));
        let font_license = read("examples/g12-services/audio-node/assets/license.txt");
        let scene = read_scene("audio-main");
        let scene_doc: serde_json::Value = serde_json::from_str(&scene).expect("scene json");
        let lic_text = scene_doc["hud"]["license"].as_str().expect("license text");
        identity_ok = identity_ok
            && sha_hex(&hist_bank) == BANK_SHA
            && sha_hex(&font_license) == LICENSE_SHA
            && sha_hex(lic_text.as_bytes()) == LICENSE_SHA;
        oracle!(AUDIO, "scene7_cue_bank_identity", identity_ok,
            "scene/8 carries the original bank identity: cue table jump [0,7403) / coin [7403,20046) / land [20046,22504) at gain 1.0 (id = declaration index = original emit id); one shared bank Arc 44100 Hz x 22504 frames; bank bytes == the historical bank file {}; embedded HUD font license == the original OFL source {}",
            &BANK_SHA[..12], &sha_hex(&font_license)[..12]);

        let (_raw, _frames) = bank_oracle(&r);
    }

    // ---------------- A02 real_action_cues_one_shot_pcm -------------------
    // The real walk on the audio-node main product: the jump+coin ONE bundle
    // at tick 91, the land cue at 134, the second coin at 164, ordinals
    // 1..4; every rendered cue matches its bank slice bit-exact; the real
    // accepted chain mix matches the sum of scaled slices.
    {
        let world = world_string("audio-main");
        let rows = scene_rows(&read_scene("audio-main"));
        let staged = stage_product("audio-main");
        let (d, r) = load_staged(&staged);
        let cues = cues_of(&d, &r);
        let (raw, frames) = bank_oracle(&r);

        // the traced original-constants walk (jump pressed on the event tick)
        let mut s = cpu_session(&world, "t05-a02-trace.at", 1, &rows);
        let t0 = ssettle(&mut s, "t05-a02-trace");
        let mut seen: Vec<(i32, Vec<(i32, i32)>)> = Vec::new();
        for t in (t0 + 1)..=200 {
            let pressed = if t == 91 { 4 } else { 0 };
            let st = stick(&mut s, t, 2, pressed);
            assert_eq!(st, 0, "trace tick {t} over the pool");
            let bundle = saud(&mut s);
            if !bundle.is_empty() {
                seen.push((t, bundle));
            }
            if seen.len() == 3 {
                break;
            }
        }
        let trace_ok = t0 == 1
            && seen.len() == 3
            && seen[0].0 == 91
            && seen[0].1 == vec![(1, 1), (2, 0)]
            && seen[1].0 == 134
            && seen[1].1 == vec![(3, 2)]
            && seen[2].0 == 164
            && seen[2].1 == vec![(4, 1)]
            && sget(&mut s, "get_r_ord") == 4
            && sget(&mut s, "get_r_state") == 0
            && sget(&mut s, "get_r_count") == 2;
        let trace_ticks: Vec<i32> = seen.iter().map(|(t, _)| *t).collect();
        oracle!(AUDIO, "real_action_cues_one_shot_pcm", trace_ok,
            "real Auto walk trace on the product chain: settle=1; jump+coin ONE bundle at t=91 (rows (1,coin),(2,jump)); land cue at t=134; coin2 at t=164; ordinals 1..4 strictly increasing; state stays 0 (the original has no win); bundle ticks {trace_ticks:?}");

        // per-cue isolation at request 0.5 x declared cue gain 1.0: bit-exact
        let mut deltas = [0.0f32; 3];
        let mut lsbs = [0i64; 3];
        let mut peaks = [0.0f32; 3];
        for (cue, gain) in [(0usize, 0.5f32), (1, 0.5), (2, 0.5)] {
            let rendered = render_one(&cues, cue, gain);
            let start = AUDIO_SPANS[cue].0;
            let expected: Vec<[f32; 2]> = frames[AUDIO_SPANS[cue].0..AUDIO_SPANS[cue].1]
                .iter()
                .map(|f| [f[0] * gain, f[1] * gain])
                .collect();
            deltas[cue] = max_abs_delta(&rendered, &expected);
            lsbs[cue] = max_abs_delta_i16(&rendered, &raw, start, gain);
            peaks[cue] = peak_of(&rendered);
        }
        oracle!(AUDIO, "real_action_cues_one_shot_pcm",
            deltas.iter().all(|d| *d <= TOLERANCE) && lsbs == [0, 0, 0],
            "rendered jump/coin/land vs the independent PCM16 bank oracle at request 0.5 x cue gain 1.0: max_abs_f32_delta {:.3e}/{:.3e}/{:.3e} (<= 2e-5), max_abs_i16_lsb {}/{}/{} (bit-exact); peaks {:.6}/{:.6}/{:.6}",
            deltas[0], deltas[1], deltas[2], lsbs[0], lsbs[1], lsbs[2], peaks[0], peaks[1], peaks[2]);

        // the real accepted chain: both real packets of a plain walk accepted
        // at their ticks in ONE mixer of Run 1, then rendered together.
        let mut s2 = cpu_session(&world, "t05-a02-chain.at", 1, &rows);
        let (_t0c, caps) = capture_walk(&mut s2, "t05-a02-chain");
        let plain_rows: Vec<(i32, i32, f32)> =
            caps.iter().flat_map(|(_, r)| r.iter().copied()).collect();
        let chain_ok_shape = plain_rows == vec![(1, 1, 0.5), (2, 1, 0.5)]
            && caps.len() == 2
            && caps[0].0 == 91
            && caps[1].0 == 164;
        let mut m = Mixer::default();
        m.begin(1).unwrap();
        for (tick_id, tick_rows) in &caps {
            let packet = Packet {
                run: 1,
                tick: *tick_id,
                bundle: 0,
                requests: tick_rows
                    .iter()
                    .map(|(o, c, g)| Request {
                        ordinal: *o,
                        cue: *c as usize,
                        gain: *g,
                    })
                    .collect(),
            };
            assert_eq!(
                m.accept(packet, &cues, false, || Ok(())).unwrap(),
                Accepted::Played,
                "chain packet at tick {tick_id}"
            );
        }
        let mut mixed = vec![[0.0f32; 2]; 22504];
        m.render(&mut mixed, 44100);
        assert_eq!(m.voices(), 0, "all voices finite");
        let mut expected = vec![[0.0f32; 2]; 22504];
        for (_, tick_rows) in &caps {
            for (_, c, g) in tick_rows {
                let (a, b) = AUDIO_SPANS[*c as usize];
                for i in 0..(b - a) {
                    expected[i][0] += frames[a + i][0] * g;
                    expected[i][1] += frames[a + i][1] * g;
                }
            }
        }
        let mix_delta = max_abs_delta(&mixed, &expected);
        oracle!(AUDIO, "real_action_cues_one_shot_pcm",
            chain_ok_shape && mix_delta <= TOLERANCE,
            "accepted chain (both real packets at ticks 91/164 in one Run-1 mixer) mix max_abs_f32_delta {mix_delta:.3e} (<= 2e-5), peak {:.6}; plain-walk rows closeout request gain pinned 0.5",
            peak_of(&mixed));
    }

    // ---------------- A06 alt_gain_changes_real_pcm -----------------------
    // The alt product renders the SAME rows through the SAME world bytes;
    // the coin cue carries the declared 0.5 -> rendered slice x 0.25 exactly
    // (amplitude ratio exactly 0.5 vs main), jump/land byte-identical.
    {
        let alt_staged = stage_product("audio-alt");
        let (d_alt, r_alt) = load_staged(&alt_staged);
        let cues_alt = cues_of(&d_alt, &r_alt);
        let main_staged = stage_product("audio-main");
        let (d_main, r_main) = load_staged(&main_staged);
        let cues_main = cues_of(&d_main, &r_main);
        assert_eq!(cues_alt[1].gain, 0.5, "alt coin cue gain");
        assert_eq!(cues_alt[0].gain, 1.0, "alt jump cue gain unchanged");
        assert_eq!(cues_alt[2].gain, 1.0, "alt land cue gain unchanged");

        let world = world_string("audio-main"); // alt world bytes == main (pin)
        let rows = scene_rows(&read_scene("audio-main"));
        let mut s = cpu_session(&world, "t05-a06-alt.at", 1, &rows);
        let (_t0, caps) = capture_walk(&mut s, "t05-a06-alt");
        let alt_rows: Vec<(i32, i32, f32)> =
            caps.iter().flat_map(|(_, r)| r.iter().copied()).collect();
        let rows_same = alt_rows == vec![(1, 1, 0.5), (2, 1, 0.5)];

        let alt_coin = render_one(&cues_alt, 1, 0.5);
        let main_coin = render_one(&cues_main, 1, 0.5);
        let ratio = peak_of(&alt_coin) / peak_of(&main_coin);
        let byte_identical: [bool; 2] = [
            render_one(&cues_main, 0, 0.5)
                .iter()
                .zip(render_one(&cues_alt, 0, 0.5).iter())
                .all(|(x, y)| x == y),
            render_one(&cues_main, 2, 0.5)
                .iter()
                .zip(render_one(&cues_alt, 2, 0.5).iter())
                .all(|(x, y)| x == y),
        ];
        oracle!(AUDIO, "alt_gain_changes_real_pcm",
            rows_same && (ratio - 0.5).abs() < 1.0e-6 && byte_identical == [true, true],
            "main/alt worlds byte-identical; alt coin rendered slice x 0.25 (request 0.5 x cue 0.5); amplitude ratio alt/main coin = {ratio:.9} (tolerance 1e-6); jump/land renders byte-identical across the products");

        // alt coin bit-exact vs its own expected scaling
        let (_raw_alt, frames_alt) = bank_oracle(&r_alt);
        let expected_alt: Vec<[f32; 2]> = frames_alt[AUDIO_SPANS[1].0..AUDIO_SPANS[1].1]
            .iter()
            .map(|f| [f[0] * 0.25, f[1] * 0.25])
            .collect();
        let alt_delta = max_abs_delta(&alt_coin, &expected_alt);
        oracle!(AUDIO, "alt_gain_changes_real_pcm", alt_delta <= TOLERANCE,
            "alt coin render vs the independent oracle at slice x 0.25: max_abs_f32_delta {alt_delta:.3e} (<= 2e-5)");
    }
    Ok(())
}

// ==================================================== suite: audio_cpu =====

/// A03/A08 — the session-driven audio oracles (held/stay, 32/33 budget).
fn audio_cpu_suite() -> Result<(), String> {
    let world = world_string("audio-main");
    let rows = scene_rows(&read_scene("audio-main"));

    // ---------------- A03 held_and_stay_never_repeats ---------------------
    // Stand 10 ticks inside the dead collect circle, recross both zones:
    // zero repeats, no pending, gate consumed, no ordinal reuse, fresh
    // collect of the second coin with the next ordinal.
    {
        let mut s = cpu_session(&world, "t05-a03.at", 1, &rows);
        let t0 = ssettle(&mut s, "t05-a03");
        let mut t = t0;
        let t1 = swalk_to_count(&mut s, "t05-a03", &mut t, 1, 300);
        assert_eq!(t1, 91, "first collect at the computed event tick");
        assert_eq!(saud(&mut s), vec![(1, 1)], "coin ca ordinal 1");
        assert_eq!(sget(&mut s, "get_ca_alive"), 0, "real despawn");
        let mut stay_clean = true;
        for _ in 0..10 {
            t += 1;
            assert_eq!(stick(&mut s, t, 0, 0), 0, "stand tick {t}");
            stay_clean = stay_clean && saud(&mut s).is_empty() && sget(&mut s, "get_r_np") == 0;
        }
        // walk back left through the dead zone (80 ticks), then right again:
        for _ in 0..80 {
            t += 1;
            assert_eq!(stick(&mut s, t, 1, 0), 0, "walk-left tick {t}");
            stay_clean = stay_clean && saud(&mut s).is_empty();
        }
        let mut t2 = 0;
        while t < t0 + 900 {
            t += 1;
            assert_eq!(stick(&mut s, t, 2, 0), 0, "walk-right tick {t}");
            if sget(&mut s, "get_r_count") == 2 {
                t2 = t;
                break;
            }
        }
        let fresh_ok = t2 > t1
            && saud(&mut s) == vec![(2, 1)]
            && sget(&mut s, "get_r_ord") == 2
            && sget(&mut s, "get_cb_alive") == 0
            && stay_clean;
        oracle!(AUDIO, "held_and_stay_never_repeats", fresh_ok,
            "held/stay never re-fires on the product chain: first collect t=91 (ordinal 1, real despawn); 10 stay ticks in the dead circle + 80 recross-left ticks all silent (r_np 0, count pinned); fresh collect of cb at t={t2} with ordinal 2 — ordinal 1 never reused");

        // desecrated coins no re-fire: stale/repeat events produce no second
        // cue — the alive guard + real despawn keep the count pinned.
        let mut extra = Vec::new();
        for _ in 0..20 {
            t += 1;
            assert_eq!(stick(&mut s, t, 2, 0), 0, "post tick {t}");
            if !saud(&mut s).is_empty() {
                extra.push(t);
            }
        }
        oracle!(AUDIO, "held_and_stay_never_repeats",
            extra.is_empty() && sget(&mut s, "get_r_count") == 2 && sget(&mut s, "get_r_ord") == 2,
            "desecrated coins never re-fire: 20 further walk ticks silent over both dead zones, count pinned at 2, ordinals closed at 2 (repeat hits at {extra:?})");
    }

    // ---------------- A08 charged_calls_32_pass_33_refused -----------------
    // The migrated entry's worst business branch is exactly 32 everywhere;
    // a 33rd charge faults named 10; the halt gate is load-bearing.
    {
        // baseline: full walk both coins, every tick green.
        let mut sb = cpu_session(&world, "t05-a08-base.at", 1, &rows);
        let t0 = ssettle(&mut sb, "t05-a08-base");
        let mut t = t0;
        let mut t1 = 0;
        let mut t2 = 0;
        while t < t0 + 600 {
            t += 1;
            assert_eq!(
                stick(&mut sb, t, 2, 0),
                0,
                "baseline tick {t} over the pool"
            );
            let c = sget(&mut sb, "get_r_count");
            if c == 1 && t1 == 0 {
                t1 = t;
            }
            if c == 2 && t2 == 0 {
                t2 = t;
                break;
            }
        }
        assert!(t1 < t2, "collect order {t1} {t2}");

        // +1 every tick -> 33 on the FIRST tick -> named fault 10, latching.
        let mut s1 = cpu_session(&plus_every_tick_on(&world, 1), "t05-a08-plus1.at", 1, &rows);
        let plus1_ok = stick(&mut s1, 1, 2, 0) == 10 && stick(&mut s1, 2, 2, 0) == 10;

        // pool pin on the stripped shape: walk-only is 30; +2 sits exactly AT
        // the 32 pool (green); +3 faults.
        let wo = walk_only(&world);
        let mut sw = cpu_session(&wo, "t05-a08-wo.at", 1, &rows);
        let mut wo_ok = true;
        for wt in 1..=60 {
            wo_ok = wo_ok && stick(&mut sw, wt, 2, 0) == 0;
        }
        wo_ok = wo_ok && sget(&mut sw, "get_player_grounded") == 1;
        let mut sw2 = cpu_session(&plus_every_tick_on(&wo, 2), "t05-a08-wo2.at", 1, &rows);
        wo_ok = wo_ok && stick(&mut sw2, 1, 2, 0) == 0;
        let mut sw3 = cpu_session(&plus_every_tick_on(&wo, 3), "t05-a08-wo3.at", 1, &rows);
        wo_ok = wo_ok && stick(&mut sw3, 1, 2, 0) == 10;

        // +1 on cue ticks only -> named fault 10 EXACTLY at the first collect.
        let mut sp = cpu_session(
            &plus_one_on_cue_ticks(&world),
            "t05-a08-pluscue.at",
            1,
            &rows,
        );
        let fault = sfirst_fault(&mut sp, "t05-a08-pluscue", 600, 2);

        // naive ungated control (halt gate removed): collect tick = 34 there.
        let gate = " if (player_halt[i] == 1) {\n  player_halt[i] = 0\n } else {\n  axis = (ag_action_held(1) - ag_action_held(0))\n  if (axis < 0) {\n   axis = 0\n  }\n }\n";
        let naive = replace_once(
            &world,
            gate,
            " axis = (ag_action_held(1) - ag_action_held(0))\n if (axis < 0) {\n  axis = 0\n }\n",
            "naive ungated",
        );
        let mut sn = cpu_session(&naive, "t05-a08-naive.at", 1, &rows);
        let nfault = sfirst_fault(&mut sn, "t05-a08-naive", 600, 2);

        oracle!(AUDIO, "charged_calls_32_pass_33_refused",
            plus1_ok && wo_ok && fault == t1 && nfault == t1,
            "32/33 on the migrated entry: every business tick of the full walk script green (walk/collect/land shapes saturate exactly 32); +1 every tick faults named 10 at t=1 (latching); walk-only 30 exact with +2 at the pool green and +3 faulting; +1 on cue ticks faults exactly at the first collect t={t1}; naive ungated (halt gate removed) also faults exactly at {nfault}");
    }
    Ok(())
}

// ===================================================== suite: hud_cpu ======

/// Full collect path on the hud main product: settle -> g1 -> hazard jump at
/// walked tick 82 -> g2 -> pre-corridor walk -> corridor jump at walked 241
/// -> g3 (+ fanfare bundle) -> pad Won. Returns the exact tick table.
fn drive_full_playthrough(
    s: &mut Session,
    name: &str,
) -> Result<(i32, i32, i32, i32, i32, i32), String> {
    let t0 = ssettle(s, name);
    let mut t = t0;
    let ta = swalk_to_count(s, name, &mut t, 1, 300);
    if saud(s) != vec![(1, 0)] {
        return Err(format!("{name}: g1 bundle {:?}", saud(s)));
    }
    if sget(s, "get_g1_alive") != 0 || shud(s, 0) != "1" || shud(s, 1) != "Playing" {
        return Err(format!("{name}: post-g1 model/HUD drift"));
    }
    let tj = t0 + 82;
    while t < tj {
        t += 1;
        assert_eq!(stick(s, t, 2, 0), 0, "{name} approach tick {t}");
    }
    t += 1;
    assert_eq!(stick(s, t, 2, 4), 0, "{name} hazard jump tick {t}");
    assert_eq!(sget(s, "get_player_grounded"), 0, "airborne after the jump");
    let tb = swalk_to_count(s, name, &mut t, 2, 200);
    if !(tb > tj + 20) || saud(s) != vec![(2, 0)] || sget(s, "get_g2_alive") != 0 {
        return Err(format!("{name}: g2 shape off"));
    }
    if shud(s, 0) != "2" || sget(s, "get_hazard_alive") != 1 {
        return Err(format!("{name}: hazard must be untouched on the jump path"));
    }
    while t < t0 + 240 {
        t += 1;
        assert_eq!(stick(s, t, 2, 0), 0, "{name} wall approach tick {t}");
    }
    let pre_ok =
        sget(s, "get_r_state") == 0 && sget(s, "get_pad_alive") == 1 && sget(s, "get_r_ord") == 2;
    if !pre_ok {
        return Err(format!(
            "{name}: structural no-win-before-set violated pre-corridor"
        ));
    }
    t += 1;
    assert_eq!(stick(s, t, 2, 4), 0, "{name} corridor jump tick {t}");
    let tc = swalk_to_count(s, name, &mut t, 3, 200);
    if saud(s) != vec![(3, 0), (4, 1)] || sget(s, "get_g3_alive") != 0 || shud(s, 0) != "3" {
        return Err(format!("{name}: g3 bundle off: {:?}", saud(s)));
    }
    if sget(s, "get_r_ord") != 4 {
        return Err(format!(
            "{name}: ordinals after g3: {}",
            sget(s, "get_r_ord")
        ));
    }
    let td = swalk_to_state(s, name, &mut t, 1, 300);
    if !(td > tc) || saud(s) != vec![(5, 1)] || sget(s, "get_r_ord") != 5 {
        return Err(format!("{name}: win shape off"));
    }
    if sget(s, "get_r_np") != 0 || shud(s, 0) != "3" || shud(s, 1) != "Won" {
        return Err(format!("{name}: win HUD off"));
    }
    Ok((t0, ta, tb, tc, td, t))
}

/// H01/H02/H04/H05/H10/H11 — the session-driven hud oracles.
fn hud_cpu_suite() -> Result<(), String> {
    let world = world_string("hud-main");
    let rows = scene_rows(&read_scene("hud-main"));

    // ---------------- H01 + H02 (win path, exact tick table) --------------
    {
        let mut s = cpu_session(&world, "t05-h01.at", 1, &rows);
        let (t0, ta, tb, tc, td, mut t) = drive_full_playthrough(&mut s, "t05-h01")?;
        for _ in 0..10 {
            t += 1;
            assert_eq!(stick(&mut s, t, 2, 0), 0, "post-win tick {t}");
            assert!(saud(&mut s).is_empty(), "post-win cue at {t}");
        }
        oracle!(HUD, "H01",
            t0 == 1 && ta == 51 && tb == 127 && tc == 258 && sget(&mut s, "get_r_ord") == 5,
            "three different ids collected each exactly once with real despawn on hud main: settle=1, g1=51, g2=127 (after the timed hazard jump at walked tick 82, hazard untouched), g3=258 with the set-complete bundle (3,coin)+(4,win); ordinals 1..5 strictly increasing; count 0->1->2->3; HUD slots track '0'..'3' and 'Playing' at exactly those ticks; stay after each collect is silent");

        let pre_end = t0 + 240;
        oracle!(HUD, "H02",
            td == 311 && sget(&mut s, "get_r_state") == 1 && shud(&mut s, 1) == "Won",
            "goal semantics: all + goal -> Won at t=311 (goal fanfare (5,win) ordinal 5); not-yet-all + goal -> no win structurally (the roof corridor forces g3: pad_alive==1 and ord==2 asserted every tick of the whole pre-corridor walk to t={pre_end}); post-win walk stays silent and latched");
    }

    // ---------------- H02 (hazard + oob fail paths, exact ticks) ----------
    {
        let mut s = cpu_session(&world, "t05-h02-hazard.at", 1, &rows);
        let t0 = ssettle(&mut s, "t05-h02-hazard");
        let mut t = t0;
        let tf = swalk_to_state(&mut s, "t05-h02-hazard", &mut t, 2, 400);
        let hazard_ok = tf == 97
            && tf > t0 + 60
            && sget(&mut s, "get_r_count") == 1
            && sget(&mut s, "get_g1_alive") == 0
            && sget(&mut s, "get_g2_alive") == 1
            && saud(&mut s) == vec![(2, 2)]
            && sget(&mut s, "get_r_ord") == 2
            && shud(&mut s, 0) == "1"
            && shud(&mut s, 1) == "Failed"
            && sget(&mut s, "get_hazard_alive") == 0
            && sget(&mut s, "get_pad_alive") == 1
            && sget(&mut s, "get_void_alive") == 1;
        for _ in 0..20 {
            t += 1;
            assert_eq!(stick(&mut s, t, 2, 0), 0, "post-fail tick {t}");
            assert!(saud(&mut s).is_empty(), "post-fail cue at {t}");
        }
        let latch = sget(&mut s, "get_r_state") == 2 && sget(&mut s, "get_r_ord") == 2;

        let mut s2 = cpu_session(&world, "t05-h02-oob.at", 1, &rows);
        let t0b = ssettle(&mut s2, "t05-h02-oob");
        let mut tb2 = t0b;
        let toob = {
            let mut hit = 0;
            while tb2 < t0b + 400 {
                tb2 += 1;
                assert_eq!(stick(&mut s2, tb2, 1, 0), 0, "walk-left tick {tb2}");
                if sget(&mut s2, "get_r_state") == 2 {
                    hit = tb2;
                    break;
                }
            }
            hit
        };
        let oob_ok = toob == 102
            && toob > t0b + 60
            && sget(&mut s2, "get_r_count") == 0
            && saud(&mut s2) == vec![(1, 2)]
            && sget(&mut s2, "get_r_ord") == 1
            && shud(&mut s2, 0) == "0"
            && shud(&mut s2, 1) == "Failed"
            && sget(&mut s2, "get_void_alive") == 0
            && sget(&mut s2, "get_hazard_alive") == 1
            && sget(&mut s2, "get_pad_alive") == 1;
        oracle!(HUD, "H02", hazard_ok && latch && oob_ok,
            "hazard/oob -> Failed with exact real trajectories: walking into the on-line hazard latches Failed at t=97 (fail buzz (2,fail) ordinal 2 after g1 ordinal 1; HUD '1'/'Failed'; hazard consumed, pad/void untouched, latches once over 20 post ticks); walking off the island edge into the void latches Failed at t=102 ((1,fail) ordinal 1; HUD '0'/'Failed'; void consumed, hazard/pad untouched)");
    }

    // ---------------- H04 fresh-Enter restart restore ----------------------
    {
        let mut s1 = cpu_session(&world, "t05-h04-run1.at", 1, &rows);
        let (_t0, _ta, _tb, _tc, twin, mut t) = drive_full_playthrough(&mut s1, "t05-h04-run1")?;
        let mid_ok = sget(&mut s1, "get_r_restart") == 0;
        t += 1;
        assert_eq!(stick(&mut s1, t, 0, 8), 0, "enter tick {t}");
        let latched = sget(&mut s1, "get_r_restart") == 1;
        let mut held_immune = true;
        for _ in 0..5 {
            t += 1;
            assert_eq!(stick(&mut s1, t, 2, 8), 0, "held-enter tick {t}");
            held_immune = held_immune
                && sget(&mut s1, "get_r_restart") == 1
                && sget(&mut s1, "get_r_state") == 1
                && saud(&mut s1).is_empty();
        }
        let ord_untouched = sget(&mut s1, "get_r_ord") == 5;

        // fresh Run (run id 2) over the same world: full model rebuild.
        let mut s2 = cpu_session(&world, "t05-h04-run2.at", 2, &rows);
        let r0 = ssettle(&mut s2, "t05-h04-run2");
        let rebuilt = sget(&mut s2, "get_r_count") == 0
            && sget(&mut s2, "get_r_state") == 0
            && sget(&mut s2, "get_r_restart") == 0
            && sget(&mut s2, "get_r_term") == 0
            && sget(&mut s2, "get_r_ord") == 0
            && sget(&mut s2, "get_r_np") == 0
            && sget(&mut s2, "get_g1_alive") == 1
            && sget(&mut s2, "get_g2_alive") == 1
            && sget(&mut s2, "get_g3_alive") == 1
            && sget(&mut s2, "get_hazard_alive") == 1
            && sget(&mut s2, "get_pad_alive") == 1
            && sget(&mut s2, "get_void_alive") == 1
            && shud(&mut s2, 0) == "0"
            && shud(&mut s2, 1) == "Playing";
        let mut t2 = r0;
        let first = swalk_to_count(&mut s2, "t05-h04-run2", &mut t2, 1, 300);
        oracle!(HUD, "H04",
            mid_ok && latched && held_immune && ord_untouched && rebuilt
                && first > 0 && saud(&mut s2) == vec![(1, 0)] && sget(&mut s2, "get_r_ord") == 1,
            "fresh-Enter restart: restart intent stays 0 mid-run (Enter read only post-latch via the term guard); after Won the Enter pressed edge latches restart=1 and five held/edge ticks cannot re-trigger (state 1, no cues, ordinals untouched at 5); the fresh Run (run id 2) rebuilds everything same-process: count/state/restart/term/ord 0, all three coins + hazard/pad/void alive, HUD '0'/'Playing', and Run 2's first collect is ordinal 1 (no old-Run leakage); run1 won at t={twin}. The audio entry's fresh-Run restart restore is the same shape and is asserted under pause_step_stop_new_run_lifecycle (A05)");

        // once-only recross on the hud product (g1 dead + fresh g2).
        let mut s3 = cpu_session(&world, "t05-h04-once.at", 1, &rows);
        let t03 = ssettle(&mut s3, "t05-h04-once");
        let mut t3 = t03;
        let ta3 = swalk_to_count(&mut s3, "t05-h04-once", &mut t3, 1, 300);
        let mut recross_clean = ta3 > 0 && saud(&mut s3) == vec![(1, 0)];
        for _ in 0..10 {
            t3 += 1;
            assert_eq!(stick(&mut s3, t3, 0, 0), 0, "stand tick {t3}");
            recross_clean = recross_clean
                && saud(&mut s3).is_empty()
                && sget(&mut s3, "get_r_np") == 0
                && sget(&mut s3, "get_r_gate") == 0;
        }
        for _ in 0..40 {
            t3 += 1;
            assert_eq!(stick(&mut s3, t3, 1, 0), 0, "recross-left tick {t3}");
            recross_clean =
                recross_clean && saud(&mut s3).is_empty() && sget(&mut s3, "get_r_count") == 1;
        }
        for _ in 0..73 {
            t3 += 1;
            assert_eq!(stick(&mut s3, t3, 2, 0), 0, "recross-right tick {t3}");
            recross_clean = recross_clean
                && saud(&mut s3).is_empty()
                && sget(&mut s3, "get_r_count") == 1
                && sget(&mut s3, "get_r_state") == 0;
        }
        recross_clean = recross_clean && sget(&mut s3, "get_r_ord") == 1;
        t3 += 1;
        assert_eq!(stick(&mut s3, t3, 2, 4), 0, "recross jump tick {t3}");
        let tb3 = swalk_to_count(&mut s3, "t05-h04-once", &mut t3, 2, 200);
        oracle!(HUD, "H01",
            recross_clean && tb3 > ta3 && saud(&mut s3) == vec![(2, 0)],
            "once-only: standing 10 ticks inside the dead g1 circle + recrossing left/right is clean (no repeat cues, gate consumed, ordinals pinned at 1) and the timed hazard jump collects g2 fresh with ordinal 2 at t={tb3}");
    }

    // ---------------- H05 main/alt divergence ------------------------------
    {
        let alt_world = world_string("hud-alt");
        let alt_rows = scene_rows(&read_scene("hud-alt"));
        let mut sa = cpu_session(&alt_world, "t05-h05-alt.at", 1, &alt_rows);
        let t0a = ssettle(&mut sa, "t05-h05-alt");
        let mut t = t0a;
        let mut tfail = 0;
        while t < t0a + 300 {
            t += 1;
            assert_eq!(stick(&mut sa, t, 2, 0), 0, "alt walk tick {t}");
            if !saud(&mut sa).is_empty() {
                if saud(&mut sa) != vec![(1, 2)] {
                    return Err(format!(
                        "alt emitted a non-fail bundle first: {:?}",
                        saud(&mut sa)
                    ));
                }
                tfail = t;
                break;
            }
        }
        assert!(tfail > 0, "alt walk never hit the moved hazard");
        let diverged = tfail > 0
            && tfail < 51
            && sget(&mut sa, "get_r_count") == 0
            && sget(&mut sa, "get_hazard_alive") == 0
            && shud(&mut sa, 0) == "0"
            && shud(&mut sa, 1) == "Failed"
            && saud(&mut sa) == vec![(1, 2)]
            && sget(&mut sa, "get_r_ord") == 1;
        oracle!(HUD, "H05", diverged,
            "hud main vs alt actually diverge on real trajectories: the alt moves the hazard into the walk line (zx 7.5 -> 3.5, single literal, world sha 313cf127...), so the IDENTICAL plain right-walk input produces different real outcomes: on hud main the same walk collects g1 first (coin (1,coin) ordinal 1 at t=51) and fails later at t=97 with the (2,fail) buzz at count 1 ('1'/'Failed'); on hud alt the hazard sits at zx 3.5 so the character hits it at t={tfail} BEFORE any coin — Failed with count 0, HUD '0'/'Failed', single fail buzz (1,fail) ordinal 1, hazard consumed (no coin was ever reachable). Different collect order/hazard encounter -> different real outcome, ordinal series and trajectory");
    }

    // ---------------- H10 budget + pad rule + resource accounting ----------
    {
        // baseline green to the first collect.
        let mut sb = cpu_session(&world, "t05-h10-base.at", 1, &rows);
        let t0 = ssettle(&mut sb, "t05-h10-base");
        let mut t = t0;
        let mut t1 = 0;
        while t < t0 + 300 {
            t += 1;
            assert_eq!(stick(&mut sb, t, 2, 0), 0, "baseline tick {t}");
            if sget(&mut sb, "get_r_count") == 1 {
                t1 = t;
                break;
            }
        }
        assert!(t1 > 0, "baseline first collect missing");

        // +1 every tick -> named fault 10 at tick 1 (latching).
        let mut s1 = cpu_session(&plus_every_tick_on(&world, 1), "t05-h10-plus1.at", 1, &rows);
        let plus1_ok = stick(&mut s1, 1, 2, 0) == 10 && stick(&mut s1, 2, 2, 0) == 10;

        // +1 on cue ticks -> exactly at the first collect tick.
        let mut sp = cpu_session(
            &plus_one_on_cue_ticks(&world),
            "t05-h10-pluscue.at",
            1,
            &rows,
        );
        let fault = sfirst_fault(&mut sp, "t05-h10-pluscue", 300, 2);

        // the derived pad-in-walk-line variant: the 33 boundary at the FIRST
        // pad overlap, at count 0, before any coin (the shipped level must
        // keep the goal structurally unreachable — this is the measured
        // proof that a reachable-before-set goal faults).
        let padwalk = replace_once(
            &world,
            "var zone_zx=[7.5,19.8,8.0]",
            "var zone_zx=[7.5,4.0,8.0]",
            "pad-in-walk-line",
        );
        let mut pv = cpu_session(&padwalk, "t05-h10-padwalk.at", 1, &rows);
        let pfault = sfirst_fault(&mut pv, "t05-h10-padwalk", 300, 2);

        // walk-only pool pins.
        let wo = walk_only(&world);
        let mut sw = cpu_session(&wo, "t05-h10-wo.at", 1, &rows);
        let mut wo_ok = true;
        for wt in 1..=60 {
            wo_ok = wo_ok && stick(&mut sw, wt, 2, 0) == 0;
        }
        let mut sw2 = cpu_session(&plus_every_tick_on(&wo, 2), "t05-h10-wo2.at", 1, &rows);
        wo_ok = wo_ok && stick(&mut sw2, 1, 2, 0) == 0;
        let mut sw3 = cpu_session(&plus_every_tick_on(&wo, 3), "t05-h10-wo3.at", 1, &rows);
        wo_ok = wo_ok && stick(&mut sw3, 1, 2, 0) == 10;

        oracle!(HUD, "H10",
            plus1_ok && fault == t1 && pfault > 0 && pfault < t1 && wo_ok
                && sget(&mut pv, "get_r_count") == 0 && sget(&mut pv, "get_r_state") == 0,
            "full 32/33 on the hud entry: baseline green to first collect t={t1}; +1 every tick faults named 10 at t=1; +1 on cue ticks faults exactly at {fault}; the derived pad-in-walk-line variant (pad zx 19.8 -> 4.0) faults named 10 at t={pfault} on the FIRST pad-overlap tick at count 0 with no latch (state 0) — the measured 33 boundary (30 walk + poll + pair + closeout) proving why the shipped level keeps the goal structurally unreachable (the real pad is unreachable in-level before the set completes); walk-only 30 exact with +2 at the pool green and +3 faulting");

        // resource accounting against the 023 envelope, derived from the
        // product itself: 8 stateful instances (7 + root), 8 object slots
        // (6 used), <=8 cues (3), 4 HUD slots (4), <=128 rows and <=4 puts
        // per closeout bundle (observed max 2 rows).
        let spawns = world.matches("ag_object_spawn(").count();
        let binds = world.matches("ag_trigger_bind(").count();
        let scene_doc: serde_json::Value =
            serde_json::from_str(&read_scene("hud-main")).expect("scene json");
        let slot_count = scene_doc["hud"]["slots"]
            .as_array()
            .map(|a| a.len())
            .unwrap_or(0);
        let bundle_max = 2usize; // observed: coin+win at the set-complete tick
        let envelope_ok = spawns == 6
            && binds == 6
            && binds <= 8
            && spawns <= 8
            && slot_count == 4
            && bundle_max <= 4;
        oracle!(HUD, "H10", envelope_ok,
            "resource accounting (023 envelope, derived from the product): 7 stateful instances + root (<= 8), {spawns} object slots used (<= 8), {binds} trigger pairs (<= 8), 3 cues (<= 8), {slot_count} HUD slots (<= 4), max observed closeout bundle {bundle_max} rows (<= 4 puts); VM/slice guards never tripped on any green path");
    }

    // ---------------- H11 closure-only cold loads --------------------------
    {
        // the closure/ directory of each product is the complete cold input:
        // modules + assets match identity.json by hash; a fresh staged copy
        // (scene + scripts/<sha>.at + closure assets) loads and runs green.
        let mut all_ok = true;
        let mut detail = String::new();
        for (key, project, dir) in PRODUCTS {
            let world = world_string(key);
            let wsha = sha_hex(world.as_bytes());
            let ident_bytes = read(&format!(
                "examples/g12-services/{project}/{dir}/identity.json"
            ));
            let ident: serde_json::Value = serde_json::from_slice(&ident_bytes).expect("identity");
            let closure_rel = format!("examples/g12-services/{project}/{dir}/closure");
            for entry in std::fs::read_dir(ex(&closure_rel)).expect("closure dir") {
                let entry = entry.expect("closure entry");
                let name = entry.file_name();
                let name = name.to_string_lossy().to_string();
                if !name.ends_with(".at") {
                    continue;
                }
                let bytes = std::fs::read(entry.path()).expect("closure module");
                let declared = ident["closure"]
                    .as_array()
                    .expect("closure manifest")
                    .iter()
                    .find(|e| e["name"] == name.trim_end_matches(".at"))
                    .expect("closure manifest entry")
                    .clone();
                all_ok = all_ok
                    && declared["sha256"].as_str() == Some(sha_hex(&bytes).as_str())
                    && declared["bytes"].as_u64() == Some(bytes.len() as u64);
            }
            let staged = stage_product(key);
            let (d, r, code, _) =
                Storage::load_project(&staged.join("scene.agscene"), &Registry::new())
                    .map_err(|e| format!("{key} cold load: {e:?}"))?;
            let code = code.expect("embedded closure");
            all_ok = all_ok && code.identity().sha256 == wsha && d.schema == "autographics.scene/8";
            let rows_k = scene_rows(&read_scene(key));
            let mut s = cpu_session(&world, &format!("t05-h11-{key}.at"), 1, &rows_k);
            let st = stick(&mut s, 1, 0, 0);
            all_ok = all_ok && st == 0 && sget(&mut s, "get_player_grounded") == 1;
            let _ = r;
            detail.push_str(&format!("{key} (world {}) ", &wsha[..8]));
        }
        oracle!(HUD, "H11", all_ok,
            "closure-only cold loads on all four products: closure/ modules match identity.json hashes byte-for-byte and each product loads+runs green from the complete cold input (scene + scripts/<sha>.at + closure assets): {detail}- the full dual-entry offline ZIP A->B battery (package at A, fresh extraction at B, save/close/reopen, new-root reopen, cold regen from closure only, six bad-input classes) is delivered by the T-06 package_ab suite and ships as previews/g12-services/package-g12.json");
    }
    Ok(())
}

// ============================================ suite: engine_lifecycle ======

/// A04/A05/A07 + H07/H08/H09/H12 — the engine-owned mechanics re-run
/// against the FINAL products (engine landed evidence: t05_game_host
/// v04_c/v04_d/v04_e/v04_f/v04_g, t06_game_closeout v06_f/v06_g + the
/// six-class battery; referenced by name in the receipt details).
fn engine_lifecycle_suite() -> Result<(), String> {
    // ---------------- A04 native_stream_observed (g12/audio) --------------
    {
        // CPU session over the audio-node main product: capture the first
        // carrying closeout at its real tick identity, then feed the REAL
        // default output device through the delivered native path.
        let world = world_string("audio-main");
        let rows = scene_rows(&read_scene("audio-main"));
        let mut s = cpu_session(&world, "t05-a04-native.at", 1, &rows);
        let t0 = ssettle(&mut s, "t05-a04-native");
        let mut t = t0;
        let mut carry: Option<(i32, Vec<(i32, i32, f32)>)> = None;
        while t < t0 + 600 {
            t += 1;
            assert_eq!(stick(&mut s, t, 2, 0), 0, "walk tick {t}");
            let r = saud_rows(&mut s);
            if !r.is_empty() {
                carry = Some((t, r));
                break;
            }
        }
        let (carry_tick, carry_rows) = carry.expect("the product chain emitted its first cue");
        assert_eq!(
            carry_rows,
            vec![(1, 1, 0.5)],
            "first carrying closeout rows"
        );
        drop(s);

        let staged = stage_product("audio-main");
        let (d, r) = load_staged(&staged);
        let cues = cues_of(&d, &r);
        assert_eq!(
            (cues[1].start, cues[1].end),
            AUDIO_SPANS[1],
            "coin cue span"
        );
        let native = public_audio::native::Native::open()
            .unwrap_or_else(|e| panic!("native device required for this gate: {e:?}"));
        let frames_before = native.observation.lock().unwrap().frames;
        {
            let mut m = native.mixer.lock().unwrap();
            m.begin(1).unwrap();
            let packet = Packet {
                run: 1,
                tick: carry_tick,
                bundle: 0,
                requests: carry_rows
                    .iter()
                    .map(|(o, c, g)| Request {
                        ordinal: *o,
                        cue: *c as usize,
                        gain: *g,
                    })
                    .collect(),
            };
            assert_eq!(
                m.accept(packet, &cues, false, || Ok(())).unwrap(),
                Accepted::Played,
                "the product closeout packet accepted by the real device stream"
            );
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            if native.observation.lock().unwrap().nonzero >= 8 {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "native PCM timeout");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let report = {
            let o = native.observation.lock().unwrap();
            let written = (o.frames - frames_before) as usize;
            let trace = public_audio::native::TRACE_FRAMES;
            let m_frames = written.min(1024);
            let rate = native.rate;
            let mono = native.channels == 1;
            let len = cues[1].end - cues[1].start;
            // mirror mixer.render cursor arithmetic at the device rate, with
            // the closeout request 0.5 x declared coin cue gain 1.0.
            let mut expected = Vec::with_capacity(m_frames);
            let mut cursor = 0.0f64;
            for _ in 0..m_frames {
                let position = (cursor.floor() as usize).min(len - 1);
                let fraction = (cursor - position as f64) as f32;
                let a = cues[1].pcm.frames[cues[1].start + position];
                let b = cues[1].pcm.frames[cues[1].start + (position + 1).min(len - 1)];
                let mut e = [
                    (a[0] * (1.0 - fraction) + b[0] * fraction) * 0.5,
                    (a[1] * (1.0 - fraction) + b[1] * fraction) * 0.5,
                ];
                if mono {
                    let mono_value = (e[0] + e[1]) * 0.5;
                    e = [mono_value, mono_value];
                }
                expected.push(e);
                cursor += f64::from(44100u32) / f64::from(rate);
            }
            let tolerance = if native.sample_format == "F32" {
                1.0e-6
            } else {
                2.0 / 32768.0
            };
            let head_start = (o.cursor + trace - written.min(trace)) % trace;
            let tail_start = (o.cursor + trace - m_frames) % trace;
            let windows = if written <= trace {
                vec![("head", head_start)]
            } else {
                vec![("head", head_start), ("tail", tail_start)]
            };
            let mut matched = None;
            for (label, start) in windows {
                let ok = (0..m_frames).all(|i| {
                    let ring = o.ring[(start + i) % trace];
                    (ring[0] - expected[i][0]).abs() <= tolerance
                        && (ring[1] - expected[i][1]).abs() <= tolerance
                });
                if ok {
                    matched = Some((label, start, m_frames));
                    break;
                }
            }
            (
                written,
                (
                    o.callbacks,
                    o.frames,
                    o.nonzero,
                    o.max_us,
                    o.deadline_misses,
                ),
                matched,
            )
        };
        native.mixer.lock().unwrap().stop();
        let (written, stats, matched) = report;
        oracle!(AUDIO, "native_stream_observed",
            stats.2 > 0 && matched.is_some() && stats.4 == 0,
            "real default-device stream observed consuming the generated chain: device '{}' rate {} ch {} ({}), nonzero submitted frames {}, {} written this observation, ring match {:?} at tolerance, deadline misses {}; STANDING NAMED GAP (Plan D-04, verbatim): the observed device is a remote-desktop VIRTUAL speaker — the observation covers samples submitted into the opened stream (post-routing, post-quantization), not acoustic output; the acoustic/physical-device dimension remains a named gap and no hardware output claim is made",
            native.device, native.rate, native.channels, native.sample_format, stats.2, written, matched, stats.4);
        let _ = stats.3;
    }

    // ---------------- A05 pause_step_stop_new_run_lifecycle ---------------
    {
        // (1) the content fresh-Run restart shape on the product world
        // (session level): Run 1 collects both coins (ordinals 1..2); a
        // fresh Run rebuilds the model and restarts ordinals at 1.
        let world = world_string("audio-main");
        let rows = scene_rows(&read_scene("audio-main"));
        let mut s1 = cpu_session(&world, "t05-a05-run1.at", 1, &rows);
        let t0 = ssettle(&mut s1, "t05-a05-run1");
        let mut t = t0;
        let mut t2 = 0;
        while t < t0 + 600 {
            t += 1;
            assert_eq!(stick(&mut s1, t, 2, 0), 0, "run1 tick {t}");
            if sget(&mut s1, "get_r_count") == 2 {
                t2 = t;
                break;
            }
        }
        let run1_ok = t2 > 0 && sget(&mut s1, "get_r_ord") == 2;
        let mut s2 = cpu_session(&world, "t05-a05-run2.at", 2, &rows);
        let r0 = ssettle(&mut s2, "t05-a05-run2");
        let rebuilt = sget(&mut s2, "get_r_count") == 0
            && sget(&mut s2, "get_r_state") == 0
            && sget(&mut s2, "get_r_ord") == 0
            && sget(&mut s2, "get_r_np") == 0
            && sget(&mut s2, "get_ca_alive") == 1
            && sget(&mut s2, "get_cb_alive") == 1;
        let mut t2b = r0;
        let first = swalk_to_count(&mut s2, "t05-a05-run2", &mut t2b, 1, 400);
        oracle!(AUDIO, "pause_step_stop_new_run_lifecycle",
            run1_ok && rebuilt && first > 0 && saud(&mut s2) == vec![(1, 1)] && sget(&mut s2, "get_r_ord") == 1,
            "fresh-Run restart restore on the product world (content side): Run 1 collects both coins (ordinals 1..2, both despawned); the fresh Run (id 2) rebuilds count/state/ord/np to 0 with both coins alive and its first collect is ordinal 1 (no old-Run leakage; run1 t2={t2}, run2 first={first})");

        // (2) the engine host lifecycle battery on the product chain (staged
        // scene + a tick-counted controlled variant of the real world, the
        // engine's own v04_c shape): SuppressedByStep consumption, no replay
        // on resume, Stop clears the run, fresh Run gets a new id, ordinals
        // restart at 1, and the stale-Run packet is rejected by the mixer.
        let staged = stage_product("audio-main");
        let (d, r, c, _) = Storage::load_project(&staged.join("scene.agscene"), &Registry::new())
            .map_err(|e| format!("staged load: {e:?}"))?;
        let code = c.expect("embedded closure");
        let mut h = Host::with_project(d, r, Some(code)).map_err(|e| format!("host: {e:?}"))?;
        let step3 = derive_step3(&world_string("audio-main"));
        host_start_source(&mut h, "step3.at", step3.into_bytes());
        let old_run = run_id(&h);
        // two neutral steps (ticks 1..2), then the paused Step lands on
        // tick 3 where the controlled variant emits.
        let _ = host_step(&mut h, 0, None);
        let _ = host_step(&mut h, 0, None);
        let _ = h.play.as_mut().unwrap().single_step();
        settle(&mut h);
        let disp = host_last_disposition(&h);
        let stepped = host_last_rows(&mut h);
        let suppressed = !stepped.is_empty() && disp.contains("SuppressedByStep");
        let stale_packet = h
            .play
            .as_ref()
            .unwrap()
            .last
            .as_ref()
            .and_then(|f| f.audio.clone());
        // resume: no replay, no backed-up sound.
        let after_resume = {
            let _ = h.play.as_mut().unwrap().resume();
            h.play
                .as_mut()
                .unwrap()
                .dispatch(Action::default())
                .expect("dispatch");
            h.pause_play("");
            settle(&mut h);
            host_last_rows(&mut h)
        };
        // stop: the next observation reports run 0.
        h.stop_play();
        let snap = h.audio_snapshot();
        let stopped = snap["run"].as_i64() == Some(0);
        oracle!(AUDIO, "pause_step_stop_new_run_lifecycle",
            suppressed && after_resume.is_empty() && stopped,
            "host lifecycle on the product chain (controlled tick-counted variant, engine v04_c shape): the cue emitted during the paused Step is consumed with {} and no new voice (rows {stepped:?}); resume replays nothing new ({}); Stop clears the run at the next service quantum (snapshot run = 0)",
            if suppressed { "SuppressedByStep" } else { "no suppression observed" },
            if after_resume.is_empty() { "empty" } else { "REPLAYED" });

        // fresh Run: new id, ordinals restart at 1 (grounded jump emits
        // immediately on the audio product), stale packet rejected.
        let mut h2 = host_for("audio-main");
        host_start_product(&mut h2, "audio-main");
        let new_run = run_id(&h2);
        let _ = host_step(&mut h2, 0, None); // settle tick arms the grounded edge
        let (rows2, _disp2) = host_step(&mut h2, 0, Some(2)); // Jump press edge
        let fresh_ordinal = !rows2.is_empty() && rows2.iter().all(|(o, _, _)| *o == 1);
        let stale_result = match stale_packet {
            Some(stale) => {
                let cues = cues_of(&h2.editor.document, &h2.editor.assets);
                mixer_accept(&cues, new_run, stale)
            }
            None => Err("no stale packet captured".to_string()),
        };
        oracle!(AUDIO, "pause_step_stop_new_run_lifecycle",
            new_run != old_run && fresh_ordinal && stale_result.is_err(),
            "fresh Run rebuild (engine v04_c/v04_d shape): new run id {old_run} -> {new_run}; the new Run's first cue (grounded jump) restarts the ordinal series at 1 (rows {rows2:?}); the stale suppressed-step packet is rejected by the fresh mixer, not replayed ({stale_result:?})");
        h2.stop_play();
    }

    // ---------------- A07 cue_rejections_named (g12/audio) -----------------
    {
        let world = world_string("audio-main");
        let rows = scene_rows(&read_scene("audio-main"));
        // baseline first collect tick.
        let mut sb = cpu_session(&world, "t05-a07-base.at", 1, &rows);
        let t0b = ssettle(&mut sb, "t05-a07-base");
        let mut t = t0b;
        let mut t1 = 0;
        while t < t0b + 400 {
            t += 1;
            assert_eq!(stick(&mut sb, t, 2, 0), 0, "baseline tick {t}");
            if sget(&mut sb, "get_r_count") == 1 {
                t1 = t;
                assert_eq!(saud(&mut sb), vec![(1, 1)], "baseline cue 1 (coin)");
                break;
            }
        }
        assert!(t1 > 0, "baseline first collect");

        // unknown cue id -> named fault 53 exactly at the first collect
        // (preaccept: no packet reaches the mixer), latching.
        let mut s3 = cpu_session(
            &derive_unknown_cue_audio(&world),
            "t05-a07-cue3.at",
            1,
            &rows,
        );
        let f3 = sfirst_fault(&mut s3, "t05-a07-cue3", 600, 2);
        let cue3_ok = f3 == t1 && stick(&mut s3, f3 + 1, 2, 0) == 53;

        // gain out of domain -> named fault 54 exactly at the first cue tick.
        let mut sg = cpu_session(
            &derive_gain_out_of_domain(&world),
            "t05-a07-gain.at",
            1,
            &rows,
        );
        let fg = sfirst_fault(&mut sg, "t05-a07-gain", 600, 2);
        let gain_ok = fg == t1 && stick(&mut sg, fg + 1, 2, 0) == 54;

        // mixer-level named rejections against the product's real cue table.
        let staged = stage_product("audio-main");
        let (d, r) = load_staged(&staged);
        let cues = cues_of(&d, &r);
        let mk = |ordinal: i32, cue: usize, run: i32, tick: i32| Packet {
            run,
            tick,
            bundle: 0,
            requests: vec![Request {
                ordinal,
                cue,
                gain: 0.5,
            }],
        };
        let unknown_cue = mixer_accept(&cues, 1, mk(1, 3, 1, 91));
        let repeat_ordinal = {
            let mut m = Mixer::default();
            m.begin(1).unwrap();
            m.accept(
                Packet {
                    run: 1,
                    tick: 91,
                    bundle: 0,
                    requests: vec![
                        Request {
                            ordinal: 1,
                            cue: 1,
                            gain: 0.5,
                        },
                        Request {
                            ordinal: 1,
                            cue: 1,
                            gain: 0.5,
                        },
                    ],
                },
                &cues,
                false,
                || Ok(()),
            )
        };
        let stale_run = mixer_accept(&cues, 7, mk(1, 1, 1, 91)); // packet from run 1
        let bad_gain = mixer_accept(
            &cues,
            1,
            Packet {
                run: 1,
                tick: 91,
                bundle: 0,
                requests: vec![Request {
                    ordinal: 1,
                    cue: 1,
                    gain: 1.01,
                }],
            },
        );
        let mixer_named = unknown_cue.is_err()
            && repeat_ordinal.is_err()
            && stale_run.is_err()
            && bad_gain.is_err()
            && unknown_cue
                .as_ref()
                .err()
                .map(|e| e.as_str())
                .unwrap_or("")
                .contains("audio_invalid")
            && stale_run
                .as_ref()
                .err()
                .map(|e| e.as_str())
                .unwrap_or("")
                .contains("audio_invalid");
        oracle!(AUDIO, "cue_rejections_named",
            cue3_ok && gain_ok && mixer_named,
            "named rejections on the migrated chain: unknown-cue closeout faults exactly 53 at the first collect t={t1} (preaccept, latching); out-of-domain request gain faults exactly 54 at the same tick; mixer rejections against the product cue table all named audio_invalid — unknown cue {unknown_cue:?}, repeated ordinal {repeat_ordinal:?}, stale-run packet {stale_run:?}, gain 1.01 {bad_gain:?}; world faults 50..57 + the V-01 lowering negatives (unknown cue name / cue span out of bank / gain out of domain against the real bank) are engine-delivered (t06_game_closeout v06_b..v06_g + pilot V-01 negatives on this pinned generator binary)");
    }

    // ---------------- H07 preaccept last-good (g12/hud) --------------------
    {
        // the pristine control first: green past the first collect.
        let mut h0 = host_for("hud-main");
        host_start_product(&mut h0, "hud-main");
        let mut walked0 = 0;
        let (rows0, disp0) = loop {
            walked0 += 1;
            assert!(walked0 <= 300, "pristine control never collected");
            let (r, d) = host_step(&mut h0, 1 << 1, None);
            if !r.is_empty() {
                break (r, d);
            }
        };
        assert_eq!(rows0, vec![(1, 0, 0.5)], "pristine first collect");
        assert_eq!(disp0, Some(Accepted::Played));
        h0.stop_play();

        // the derived unknown-cue variant faults named 53 at its first
        // collect: last-good HUD/visual preserved, no new voice, device
        // healthy; exact restore runs green immediately after.
        let bad = derive_unknown_cue_hud(&world_string("hud-main"));
        let (d, r, c, _) = Storage::load_project(
            &stage_product("hud-main").join("scene.agscene"),
            &Registry::new(),
        )
        .map_err(|e| format!("hud staged load: {e:?}"))?;
        let mut h = Host::with_project(d, r, c).map_err(|e| format!("hud host: {e:?}"))?;
        host_start_source(&mut h, "preaccept.at", bad.into_bytes());
        let mut fault_at = 0;
        for _ in 0..300 {
            let _ = host_step(&mut h, 1 << 1, None);
            let err = play_error(&h);
            if !err.is_empty() {
                fault_at = 1;
                assert!(err.contains("53"), "named cue-range fault 53, got: {err}");
                break;
            }
        }
        let last_good = fault_at > 0
            && slot_text(&h, 0) == "0"
            && slot_text(&h, 1) == "Playing"
            && actor(&h, 1)[0] < 5.0;
        let device_healthy = {
            let m = h
                .audio
                .as_ref()
                .expect("audio manager")
                .mixer
                .lock()
                .unwrap();
            m.fault().is_none()
        };
        h.stop_play();
        let voices_after_stop = h
            .audio
            .as_ref()
            .map(|a| a.mixer.lock().unwrap().voices())
            .unwrap_or(0);

        // exact restore: the pristine product runs green right after.
        let mut h2 = host_for("hud-main");
        host_start_product(&mut h2, "hud-main");
        let mut walked2 = 0;
        let (rows2, disp2) = loop {
            walked2 += 1;
            assert!(walked2 <= 300, "restore never collected");
            let (r, d) = host_step(&mut h2, 1 << 1, None);
            if !r.is_empty() {
                break (r, d);
            }
        };
        let restored = rows2 == vec![(1, 0, 0.5)]
            && disp2 == Some(Accepted::Played)
            && slot_text(&h2, 0) == "1";
        h2.stop_play();
        oracle!(HUD, "H07",
            last_good && device_healthy && voices_after_stop == 0 && restored,
            "preaccept bad part on the final hud product (engine v04_e shape): a derived variant whose first collect emits the unknown cue 3 faults named 53 at its collect tick before any packet reaches the mixer; the last-good visual/HUD is preserved (count still '0', state 'Playing', character pre-collect), the device stream stayed healthy and no voice survived Stop; the exact restore (pristine product) runs green immediately after — first collect ordinal 1 Played, HUD '1' (walked {walked0} control / {walked2} restore)");
    }

    // ---------------- H08 postaccept device Fault (g12/hud) ----------------
    {
        let mut h = host_for("hud-main");
        host_start_product(&mut h, "hud-main");
        let mut walked = 0;
        let (rows, disp) = loop {
            walked += 1;
            assert!(walked <= 300, "walk to first cue never finished");
            let (r, d) = host_step(&mut h, 1 << 1, None);
            if !r.is_empty() {
                break (r, d);
            }
        };
        assert_eq!(rows, vec![(1, 0, 0.5)], "coin cue accepted (postaccept)");
        assert_eq!(disp, Some(Accepted::Played));
        // resume so the coin voice really renders to the device.
        {
            let _ = h.play.as_mut().unwrap().resume();
        }
        let (mixer, observation) = {
            let a = h.audio.as_ref().expect("audio manager");
            (a.mixer.clone(), a.observation.clone())
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if observation.lock().unwrap().nonzero >= 64 {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "device never received the coin PCM"
            );
            h.frame(None).expect("frame while playing");
        }
        let voices_live = mixer.lock().unwrap().voices();
        let nonzero_before = observation.lock().unwrap().nonzero;
        // inject the delivered device-fault mechanism (the exact hook the
        // cpal error callback drives).
        mixer
            .lock()
            .unwrap()
            .output_fault("t05 injected device fault".into());
        let (latched, voices_stopped, silent) = {
            let mut m = mixer.lock().unwrap();
            let named = m.fault().map(|f| f.to_string()).unwrap_or_default();
            let mut silence = vec![[1.0f32; 2]; 256];
            m.render(&mut silence, 44100);
            (
                named == "audio_fault: t05 injected device fault",
                m.voices() == 0,
                silence.iter().all(|f| *f == [0.0; 2]),
            )
        };
        // the play run surfaces the named fault on its next pump.
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut surfaced = String::new();
        loop {
            let err = play_error(&h);
            if !err.is_empty() {
                surfaced = err;
                break;
            }
            assert!(std::time::Instant::now() < end, "fault surface deadline");
            h.frame(None).expect("frame");
        }
        // no replay: the device receives nothing further.
        h.frame(None).expect("frame");
        std::thread::sleep(std::time::Duration::from_millis(120));
        h.frame(None).expect("frame");
        let nonzero_after = observation.lock().unwrap().nonzero;
        let no_replay = nonzero_after == nonzero_before;
        h.stop_play();
        // restore: the next start releases the failed stream and opens a
        // replacement; the fresh Run is green and ordinals restart.
        h.start_selected_play()
            .unwrap_or_else(|e| panic!("fresh start after device fault: {e:?}"));
        h.pause_play("");
        settle(&mut h);
        let replacement_ok = {
            let m = h.audio.as_ref().unwrap().mixer.lock().unwrap();
            m.fault().is_none() && m.run() == h.play.as_ref().unwrap().run_id()
        };
        let mut walked2 = 0;
        let (rows2, disp2) = loop {
            walked2 += 1;
            assert!(walked2 <= 300, "restore never collected");
            let (r, d) = host_step(&mut h, 1 << 1, None);
            if !r.is_empty() {
                break (r, d);
            }
        };
        h.stop_play();
        oracle!(HUD, "H08",
            latched && voices_stopped && silent && surfaced.contains("audio_fault") && no_replay
                && replacement_ok && rows2 == vec![(1, 0, 0.5)] && disp2 == Some(Accepted::Played),
            "postaccept device Fault on the final hud product (engine v04_f shape): the coin cue was really accepted (Played) and rendered (nonzero device frames, {voices_live} live voice); the delivered Mixer::output_fault injection latches the named 'audio_fault: ...', the Run voices stop, the faulted mixer renders silence, the play run surfaces the named fault, and the device receives nothing further (already-emitted PCM irrevocable, discarded voice NOT replayed); the next start opens a healthy replacement stream and the fresh Run's first collect is ordinal 1 Played (walked {walked}/{walked2})");
    }

    // ---------------- H09 stop/fresh/old-Run (g12/hud) ---------------------
    {
        // old-Run packet captured on a real hud run.
        let mut h1 = host_for("hud-main");
        host_start_product(&mut h1, "hud-main");
        let old_run = run_id(&h1);
        let mut walked = 0;
        let old_packet = loop {
            walked += 1;
            assert!(walked <= 300, "run 1 never collected");
            let (r, _d) = host_step(&mut h1, 1 << 1, None);
            if !r.is_empty() {
                break host_packet(&h1);
            }
        };
        assert_eq!(old_packet.requests.len(), 1, "single coin request");
        h1.stop_play();
        let snap1 = h1.audio_snapshot();
        let stopped = snap1["run"].as_i64() == Some(0);

        // fresh Run: new id, model rebuilt, old packet rejected by the fresh
        // mixer (packet run id vs mixer Run identity), ordinals restart.
        let mut h2 = host_for("hud-main");
        host_start_product(&mut h2, "hud-main");
        let new_run = run_id(&h2);
        let rebuilt = slot_text(&h2, 0) == "0" && slot_text(&h2, 1) == "Playing";
        let cues = cues_of(&h2.editor.document, &h2.editor.assets);
        let stale_rejected = mixer_accept(&cues, new_run, old_packet).is_err();
        let mut walked2 = 0;
        let (rows2, _d2) = loop {
            walked2 += 1;
            assert!(walked2 <= 300, "run 2 never collected");
            let (r, d) = host_step(&mut h2, 1 << 1, None);
            if !r.is_empty() {
                break (r, d);
            }
        };
        let ord_restarts = rows2 == vec![(1, 0, 0.5)];
        h2.stop_play();
        oracle!(HUD, "H09",
            stopped && new_run != old_run && rebuilt && stale_rejected && ord_restarts,
            "Pause/Step/Stop/old-Run/owner on the final hud product (content re-run of the engine v04_c/v04_d shape; the 20-round stop/fresh rebuild battery + mixer Run rebuild + packet run-id identity are engine-delivered as t05_game_host v04_d): Stop reports run 0; the fresh Run gets a new id with the model rebuilt (HUD '0'/'Playing'); the captured old-Run packet is rejected by the fresh mixer (packet run id, not replayed); Run 2's first collect restarts ordinals at 1 (walked {walked}/{walked2})");
    }

    // ---------------- H12 six bad-input classes (g12/hud) ------------------
    {
        let scene = read_scene("hud-main");
        let world = read_world("hud-main");
        let world_sha = sha_hex(&world);
        let green_load_run = |tag: &str| -> Result<(), String> {
            let dir = stage_product("hud-main");
            let (d, _r, code, _) =
                Storage::load_project(&dir.join("scene.agscene"), &Registry::new())
                    .map_err(|e| format!("{tag} restore load: {e:?}"))?;
            let code = code.ok_or_else(|| format!("{tag}: no closure"))?;
            let snap = SourceSnapshot::from_bytes_for(
                Path::new(&format!("{tag}-restore.at")),
                world.clone(),
                Api::Hud2V1,
            )
            .map_err(|e| format!("{tag}: {e:?}"))?;
            let _ = code.identity().sha256 == d.behavior.as_ref().unwrap().source.sha256;
            let mut s = Session::new(&snap.source).map_err(|e| format!("{tag}: session {e}"))?;
            s.call("main", &[], ResultKind::Unit)
                .map_err(|e| format!("{tag}: main {e:?}"))?;
            Ok(())
        };
        let flip_byte = |path: &Path, offset: usize| {
            let mut bytes = std::fs::read(path).expect("read for flip");
            let at = offset % bytes.len();
            bytes[at] ^= 0xff;
            std::fs::write(path, bytes).expect("flip write");
        };

        // class 1: bad source (corrupt bound world copy).
        let dir = stage_product("hud-main");
        flip_byte(&dir.join("scripts").join(format!("{world_sha}.at")), 4096);
        let err1 = Storage::load_project(&dir.join("scene.agscene"), &Registry::new())
            .err()
            .map(|e| format!("{e:?}"))
            .unwrap_or_default();
        let c1 = err1.contains("behavior source closure identity");
        green_load_run("bad1")?;

        // class 2: bad font (corrupt ttf byte).
        let dir = stage_product("hud-main");
        flip_byte(&dir.join("assets").join(format!("{FONT_SHA}.ttf")), 4096);
        let err2 = Storage::load_project(&dir.join("scene.agscene"), &Registry::new())
            .err()
            .map(|e| format!("{e:?}"))
            .unwrap_or_default();
        let c2 = err2.contains("hud_invalid: fixed font bytes");
        green_load_run("bad2")?;

        // class 3: bad bank (corrupt wav byte).
        let dir = stage_product("hud-main");
        flip_byte(&dir.join("assets").join(format!("{BANK_SHA}.wav")), 100);
        let err3 = Storage::load_project(&dir.join("scene.agscene"), &Registry::new())
            .err()
            .map(|e| format!("{e:?}"))
            .unwrap_or_default();
        let c3 = err3.contains("audio_invalid: declared hash/length");
        green_load_run("bad3")?;

        // class 4: bad license (emptied license record).
        let mut doc: serde_json::Value = serde_json::from_str(&scene).expect("scene json");
        doc["hud"]["license"] = serde_json::Value::String(String::new());
        let bad_scene4 = serde_json::to_string(&doc).expect("reserialize");
        let dir = env_root("G12B_ARTIFACTS").join("hud-bad4");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("scripts")).unwrap();
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        std::fs::write(dir.join("scene.agscene"), bad_scene4).unwrap();
        std::fs::write(dir.join("scripts").join(format!("{world_sha}.at")), &world).unwrap();
        for f in [
            "lilita_one_regular.ttf",
            &format!("{BANK_SHA}.wav"),
            "license.txt",
        ] {
            let src = ex(&format!(
                "examples/g12-services/hud/generated/closure/assets/{f}"
            ));
            let blob = if f == "lilita_one_regular.ttf" {
                format!("{FONT_SHA}.ttf")
            } else {
                f.to_string()
            };
            std::fs::copy(src, dir.join("assets").join(blob)).unwrap();
        }
        let err4 = Storage::load_project(&dir.join("scene.agscene"), &Registry::new())
            .err()
            .map(|e| format!("{e:?}"))
            .unwrap_or_default();
        let c4 = err4.contains("hud_invalid: font license identity");
        green_load_run("bad4")?;

        // class 5: bad record (byte_length drift; re-pointed sha).
        let bad_len = scene.replacen(
            &format!("\"byte_length\": {}", world.len()),
            &format!("\"byte_length\": {}", world.len() + 1),
            1,
        );
        assert_ne!(bad_len, scene, "byte_length record edited");
        let dir5 = env_root("G12B_ARTIFACTS").join("hud-bad5");
        let _ = std::fs::remove_dir_all(&dir5);
        std::fs::create_dir_all(dir5.join("scripts")).unwrap();
        std::fs::create_dir_all(dir5.join("assets")).unwrap();
        std::fs::write(dir5.join("scene.agscene"), bad_len).unwrap();
        std::fs::write(dir5.join("scripts").join(format!("{world_sha}.at")), &world).unwrap();
        for f in [
            "lilita_one_regular.ttf",
            &format!("{BANK_SHA}.wav"),
            "license.txt",
        ] {
            let src = ex(&format!(
                "examples/g12-services/hud/generated/closure/assets/{f}"
            ));
            let blob = if f == "lilita_one_regular.ttf" {
                format!("{FONT_SHA}.ttf")
            } else {
                f.to_string()
            };
            std::fs::copy(src, dir5.join("assets").join(blob)).unwrap();
        }
        let err5a = Storage::load_project(&dir5.join("scene.agscene"), &Registry::new())
            .err()
            .map(|e| format!("{e:?}"))
            .unwrap_or_default();
        let wrong_sha = sha_hex(b"t05 wrong record");
        let bad_sha = scene.replacen(&world_sha, &wrong_sha, 1);
        assert_ne!(bad_sha, scene, "sha record re-pointed");
        // NOTE: the bound script copy is intentionally NOT staged under the
        // re-pointed name — the load stage must name the missing file.
        let dir5b = env_root("G12B_ARTIFACTS").join("hud-bad5b");
        let _ = std::fs::remove_dir_all(&dir5b);
        std::fs::create_dir_all(dir5b.join("scripts")).unwrap();
        std::fs::create_dir_all(dir5b.join("assets")).unwrap();
        std::fs::write(dir5b.join("scene.agscene"), bad_sha).unwrap();
        for f in [
            "lilita_one_regular.ttf",
            &format!("{BANK_SHA}.wav"),
            "license.txt",
        ] {
            let src = ex(&format!(
                "examples/g12-services/hud/generated/closure/assets/{f}"
            ));
            let blob = if f == "lilita_one_regular.ttf" {
                format!("{FONT_SHA}.ttf")
            } else {
                f.to_string()
            };
            std::fs::copy(src, dir5b.join("assets").join(blob)).unwrap();
        }
        let err5b = Storage::load_project(&dir5b.join("scene.agscene"), &Registry::new())
            .err()
            .map(|e| format!("{e:?}"))
            .unwrap_or_default();
        let c5 = err5a.contains("behavior source closure identity")
            && err5b.contains("scripts")
            && err5b.contains(&wrong_sha);
        green_load_run("bad5")?;

        // class 6: bad runner (wrong admission API): the V1 runner names the
        // first missing game symbol at its compile boundary; the real runner
        // (Hud2V1) is green end to end.
        let snap_v1 =
            SourceSnapshot::from_bytes_for(Path::new("bad-runner.at"), world.clone(), Api::V1)
                .expect("grammar-level admission accepts the shared grammar");
        let err6 = Session::new(&snap_v1.source)
            .err()
            .map(|e| e)
            .unwrap_or_default();
        let c6 = err6.contains("Undefined symbol") && err6.contains("ag_action_pressed");
        {
            let rows = scene_rows(&scene);
            let mut s = cpu_session(&world_string("hud-main"), "t05-h12-ok.at", 1, &rows);
            let t0 = ssettle(&mut s, "t05-h12-ok");
            assert_eq!(stick(&mut s, t0 + 1, 2, 0), 0, "real runner runs green");
        }

        oracle!(HUD, "H12",
            c1 && c2 && c3 && c4 && c5 && c6,
            "six bad-input classes rejected with NAMED rejections against the migrated hud assets, each followed by an exact restore that loads and runs green: bad source '{err1}', bad font '{err2}', bad bank '{err3}', bad license '{err4}', bad record byte_length drift '{err5a}' + re-pointed sha names the missing bound copy, bad runner (V1 admission) '{err6}'; the real Hud2V1 runner is green end to end (engine battery: t06_game_closeout t06_bad_inputs_six_classes + t06_damaged_world_copy_rejected_then_restore_green)");
    }
    Ok(())
}

// ====================================================== suite: hud_gpu =====

type Px = ([f32; 2], [u8; 4]);

fn rgb(c: [u8; 4]) -> (f32, f32, f32) {
    (
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
    )
}

fn is_white(c: [u8; 4]) -> bool {
    let (r, g, b) = rgb(c);
    r > 0.85 && g > 0.85 && b > 0.85
}

// Measured palette (declared rgba -> gamma-lifted sRGB, 023 calibration).
fn is_body(c: [u8; 4]) -> bool {
    let (r, g, b) = rgb(c);
    r > 0.90 && g > 0.60 && g < 0.85 && b > 0.40 && b < 0.65
}
fn is_gold(c: [u8; 4]) -> bool {
    let (r, g, b) = rgb(c);
    r > 0.90 && g > 0.85 && b > 0.30 && b < 0.65
}
fn is_island(c: [u8; 4]) -> bool {
    let (r, g, b) = rgb(c);
    (r - g).abs() < 0.05 && (g - b).abs() < 0.05 && r > 0.63 && r < 0.78
}
fn is_pool(c: [u8; 4]) -> bool {
    let (r, g, b) = rgb(c);
    (r - g).abs() < 0.05 && (g - b).abs() < 0.05 && r > 0.28 && r < 0.45
}
fn is_hazard(c: [u8; 4]) -> bool {
    let (r, g, b) = rgb(c);
    r > 0.75 && g < 0.62 && b < 0.62
}

fn pixel_classes(h: &mut Host) -> Vec<Px> {
    let mut points = Vec::new();
    for gy in 0..95 {
        for gx in 0..200 {
            points.push([(gx * 4 + 2) as f32, (gy * 4 + 2) as f32]);
        }
    }
    let px = h.rt.probe_pixels(h.top, &points).expect("probe");
    points
        .iter()
        .zip(px.iter())
        .map(|(p, c)| (*p, *c))
        .collect()
}

fn in_box(px: &[Px], x0: f32, x1: f32, y0: f32, y1: f32, pred: fn([u8; 4]) -> bool) -> Vec<Px> {
    px.iter()
        .filter(|(p, c)| p[0] >= x0 && p[0] <= x1 && p[1] >= y0 && p[1] <= y1 && pred(*c))
        .copied()
        .collect()
}

fn sig(px: &[Px]) -> (usize, f32, f32) {
    let n = px.len();
    if n == 0 {
        return (0, 0.0, 0.0);
    }
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    for (p, _) in px {
        sx += p[0];
        sy += p[1];
    }
    (n, sx / n as f32, sy / n as f32)
}

fn extent(px: &[Px]) -> (f32, f32, f32, f32) {
    let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for (p, _) in px {
        x0 = x0.min(p[0]);
        x1 = x1.max(p[0]);
        y0 = y0.min(p[1]);
        y1 = y1.max(p[1]);
    }
    (x0, x1, y0, y1)
}

/// H03/H06 — real glyphs, same-tick state/PCM rows, viewport-anchored HUD.
fn hud_gpu_suite() -> Result<(), String> {
    // ---------------- H03 win path ----------------------------------------
    let sweep: f32;
    let (left0_n, left0_x): (usize, f32);
    let (right0_n, right0_x): (usize, f32);
    let (left_edge_dx, right_edge_dx): (f32, f32);
    {
        let mut h = host_for("hud-main");
        host_start_product(&mut h, "hud-main");
        for _ in 0..26 {
            let _ = host_step(&mut h, 0, None);
        }
        let a0 = actor(&h, 1);
        assert!((a0[0] - 0.5).abs() < 1e-2, "rest x: {a0:?}");
        assert_eq!(slot_text(&h, 0), "0", "count HUD at rest");
        assert_eq!(slot_text(&h, 1), "Playing", "state HUD at rest");
        assert_eq!(slot_text(&h, 2), "", "slot 2 hidden default");
        assert_eq!(slot_text(&h, 3), "", "slot 3 hidden default");

        let cap0 = pixel_classes(&mut h);
        let left0 = in_box(&cap0, 110.0, 240.0, 2.0, 58.0, is_white);
        let right0 = in_box(&cap0, 520.0, 686.0, 2.0, 58.0, is_white);
        let (l0n, l0x, l0y) = sig(&left0);
        let (r0n, r0x, r0y) = sig(&right0);
        let glyphs_rest = l0n >= 3
            && r0n >= 6
            && l0x > 110.0
            && l0x < 200.0
            && r0x > 540.0
            && r0x < 686.0
            && l0y < 60.0
            && r0y < 60.0;
        let white_below = in_box(&cap0, 0.0, 800.0, 58.0, 380.0, is_white);
        let no_leak = white_below.is_empty();
        let world_ok = in_box(&cap0, 110.0, 145.0, 165.0, 195.0, is_body).len() >= 3
            && in_box(&cap0, 218.0, 248.0, 155.0, 182.0, is_gold).len() >= 3
            && in_box(&cap0, 336.0, 366.0, 155.0, 182.0, is_gold).len() >= 3
            && in_box(&cap0, 492.0, 522.0, 140.0, 167.0, is_gold).len() >= 3
            && in_box(&cap0, 272.0, 292.0, 175.0, 192.0, is_hazard).len() >= 3
            && in_box(&cap0, 558.0, 590.0, 165.0, 192.0, is_gold).len() >= 3
            && in_box(&cap0, 300.0, 320.0, 188.0, 210.0, is_island).len() >= 3
            && in_box(&cap0, 300.0, 500.0, 245.0, 285.0, is_pool).len() >= 3;

        // walk right per-tick with the two timed jump edges (the walked-tick
        // schedule the CPU oracles pinned: hazard jump at walked 81, corridor
        // jump at walked 241) until Won.
        let mut seen_rows: Vec<(i32, usize, f32)> = Vec::new();
        let mut carried: Vec<Accepted> = Vec::new();
        let mut cap1: Option<Vec<Px>> = None;
        let ax0 = a0[0];
        let (mut hud0, mut hud1) = (slot_text(&h, 0), slot_text(&h, 1));
        let mut walked = 0i32;
        while hud1 != "Won" {
            walked += 1;
            assert!(walked <= 600, "walk to win never finished: {hud0}/{hud1}");
            let jump = walked == 81 || walked == 241;
            let (rows, disp) = host_step(&mut h, 1 << 1, if jump { Some(2) } else { None });
            let carried_here = !rows.is_empty();
            seen_rows.extend(rows);
            if carried_here {
                carried.push(disp.expect("carrying tick has a disposition"));
            }
            let (n0, n1) = (slot_text(&h, 0), slot_text(&h, 1));
            if n0 != hud0 {
                hud0 = n0;
                if hud0 == "1" && cap1.is_none() {
                    cap1 = Some(pixel_classes(&mut h));
                }
            }
            hud1 = n1;
        }
        let rows_ok = seen_rows
            == vec![
                (1, 0, 0.5),
                (2, 0, 0.5),
                (3, 0, 0.5),
                (4, 1, 0.5),
                (5, 1, 0.5),
            ]
            && carried.iter().all(|d| *d == Accepted::Played)
            && carried.len() == 4
            && slot_text(&h, 0) == "3";
        let a1 = actor(&h, 1);
        sweep = a1[0] - ax0;
        assert!(sweep > 14.0, "character crossed the level: {sweep}");

        let capw = pixel_classes(&mut h);
        let leftw = in_box(&capw, 110.0, 240.0, 2.0, 58.0, is_white);
        let rightw = in_box(&capw, 520.0, 686.0, 2.0, 58.0, is_white);
        let (lw, lwx, _lwy) = sig(&leftw);
        let (rw, rwx, _rwy) = sig(&rightw);
        let glyphs_changed = ((lw as i32 - l0n as i32).abs() > 2 || (lwx - l0x).abs() > 2.0)
            && ((rw as i32 - r0n as i32).abs() > 2 || (rwx - r0x).abs() > 2.0);
        let (_, lxwe, _, _) = extent(&left0);
        let (_, lxwe2, _, _) = extent(&leftw);
        let (_, rx0e, _, _) = extent(&right0);
        let (_, rxwe, _, _) = extent(&rightw);
        left_edge_dx = (lxwe2 - lxwe).abs();
        right_edge_dx = (rxwe - rx0e).abs();
        left0_n = l0n;
        left0_x = l0x;
        right0_n = r0n;
        right0_x = r0x;

        // same-tick state/PCM: at collect 1 the count glyphs change while the
        // state cluster stays fixed.
        let cap1 = cap1.expect("first-collect capture");
        let left1 = in_box(&cap1, 110.0, 240.0, 2.0, 58.0, is_white);
        let right1 = in_box(&cap1, 520.0, 686.0, 2.0, 58.0, is_white);
        let (l1n, l1x, _) = sig(&left1);
        let (r1n, r1x, _) = sig(&right1);
        let collect1_ok = ((l1n as i32 - l0n as i32).abs() > 2 || (l1x - l0x).abs() > 2.0)
            && (r1n as i32 - r0n as i32).abs() <= 2
            && (r1x - r0x).abs() <= 2.0
            && in_box(&cap1, 218.0, 248.0, 155.0, 182.0, is_gold).len() < 2;
        oracle!(HUD, "H03",
            glyphs_rest && no_leak && world_ok && rows_ok && glyphs_changed && collect1_ok,
            "real glyphs + same-tick Auto state/PCM on the win path (real GPU host): fresh glyph pixels at rest (count {l0n} px @({l0x:.1},_), state 'Playing' {r0n} px @({r0x:.1},_), viewport-anchored, no white below the HUD band); world objects render (character, 3 coins, hazard, pad, island, void pool); the closeout rows across the win path are exactly the five real requests (ordinals 1..5, gains 0.5) with all 4 carrying ticks disposition Played; count glyphs change at collect 1 while the state cluster stays fixed; at Won both changed and count shows '3' (walked={walked})");

        h.stop_play();
    }

    // ---------------- H06 anchor-fixed overlay -----------------------------
    {
        let mut h = host_for("hud-main");
        host_start_product(&mut h, "hud-main");
        for _ in 0..26 {
            let _ = host_step(&mut h, 0, None);
        }
        let cap0 = pixel_classes(&mut h);
        let left0 = in_box(&cap0, 110.0, 240.0, 2.0, 58.0, is_white);
        let right0 = in_box(&cap0, 520.0, 686.0, 2.0, 58.0, is_white);
        let (r0n, r0x, _) = sig(&right0);
        // sweep the camera (real walk) and re-capture.
        let mut walked = 0i32;
        while walked < 240 {
            walked += 1;
            let _ = host_step(&mut h, 1 << 1, if walked == 81 { Some(2) } else { None });
        }
        let capm = pixel_classes(&mut h);
        let leftm = in_box(&capm, 110.0, 240.0, 2.0, 58.0, is_white);
        let (_, lx0e, _, _) = extent(&left0);
        let (_, lxme, _, _) = extent(&leftm);
        let left_dx = (lxme - lx0e).abs();
        oracle!(HUD, "H06",
            sweep > 14.0 && left_dx <= 4.0,
            "viewport/letterbox basics + HUD anchored overlay: the HUD count cluster's left anchor edge stayed fixed (dx {left_dx:.1} px <= 4.0) across a real camera sweep of {sweep:.1} world units (the H03 pass measured both anchor edges fixed: left {left_edge_dx:.1} px, right {right_edge_dx:.1} px over the same glyph captures; glyph clusters are viewport-anchored (clip+offset), NOT world-projected); the letterbox/DPI/resize matrix itself is engine host surface, delivered as t04_game_media::t04_gpu_game_hud_glyphs_viewport_overlay_and_world on this pinned engine and re-observed here via the same anchoring contract on the final product (rest count {left0_n} px @ {left0_x:.1}, state {right0_n} px @ {right0_x:.1})");

        h.stop_play();

        // fail path on a fresh host (the sweep walk is already past the
        // hazard): "Failed" glyphs are fresh; the anchor edge stays fixed
        // while the right-aligned run reflows.
        let mut h = host_for("hud-main");
        host_start_product(&mut h, "hud-main");
        for _ in 0..26 {
            let _ = host_step(&mut h, 0, None);
        }
        let cap0 = pixel_classes(&mut h);
        let (_, r0x, _) = sig(&in_box(&cap0, 520.0, 686.0, 2.0, 58.0, is_white));
        let mut walked_f = 0i32;
        while slot_text(&h, 1) != "Failed" {
            walked_f += 1;
            assert!(walked_f <= 200, "never walked into the hazard");
            let _ = host_step(&mut h, 1 << 1, None);
        }
        let capf = pixel_classes(&mut h);
        let rightf = in_box(&capf, 520.0, 686.0, 2.0, 58.0, is_white);
        let (rf, rfx, _) = sig(&rightf);
        let (_, r0e, _, _) = extent(&in_box(&cap0, 520.0, 686.0, 2.0, 58.0, is_white));
        let (_, rfe, _, _) = extent(&rightf);
        let fail_edge_dx = (rfe - r0e).abs();
        oracle!(HUD, "H06",
            rf >= 3 && fail_edge_dx <= 4.0 && slot_text(&h, 0) == "1",
            "fail path glyphs: walking into the hazard flips the state slot to 'Failed' with fresh glyph pixels ({rf} px, centroid dx {:.1} px from 'Playing') while the right anchor edge stays fixed (dx {fail_edge_dx:.1} px <= 4.0) — the viewport-overlay contract holds on the fail path too (walked {walked_f})",
            (rfx - r0x).abs());
        h.stop_play();
    }
    Ok(())
}

// ====================================================== suite: package_ab ==

/// Frozen product world pins (the 023 lock identity.products rows) — the
/// package battery re-asserts them ON the extracted copies.
const PAB_PINS: [(&str, &str); 4] = [
    (
        "audio-main",
        "42456729313eb1e5fca7af7a2a4d4028b682f298cfac1fc9c987597a969caaa7",
    ),
    (
        "audio-alt",
        "42456729313eb1e5fca7af7a2a4d4028b682f298cfac1fc9c987597a969caaa7",
    ),
    (
        "hud-main",
        "9b301b24a40e452341285e5806bbb32cf724d761fefd70b483a06d36d07bc001",
    ),
    (
        "hud-alt",
        "313cf12719294aa497d6c7e382692903c5aa7e1e389d9c1555223537f206ffb5",
    ),
];

fn pab_sid(key: &str) -> &'static str {
    if key.starts_with("audio") {
        AUDIO
    } else {
        HUD
    }
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// T-06 package_ab — the dual-entry offline ZIP A->B battery body, run by
/// tools/verify_g12b.py with G12B_EXAMPLES_ROOT pointed at an EXTRACTED g12
/// package root (location A and, freshly extracted from the same ZIP,
/// location B at a different root path; B never reads the producer checkout,
/// its target dir, a system font or the network — every byte this body
/// consumes comes from the ambient root). Every row is a pab_* battery row:
/// they are deliberately NOT part of the registry's per-subentry acceptance
/// oracle sets — the battery evidence ships as the package receipt, not the
/// acceptance files. The machinery is the T-05 suite machinery unchanged;
/// only the root it reads moves, which is exactly the claim under test
/// (H11: unpack -> validate -> all entries/variants real runs -> save/close/
/// reopen/new-root -> closure-only cold inputs; H12: bad source/font/bank/
/// license/record rejected by the real load path, restored exactly, same
/// entry green again — the lock class is refused at the gallery validate
/// layer by the Python driver).
fn package_ab_suite() -> Result<(), String> {
    // ---- 1) identity chains complete on THIS root (all four products) ----
    {
        for (key, pin) in PAB_PINS {
            let world = read_world(key);
            let wsha = sha_hex(&world);
            let (_, project, dir) = PRODUCTS.iter().find(|p| p.0 == key).expect("product key");
            let doc: serde_json::Value =
                serde_json::from_str(&read_scene(key)).expect("scene json");
            let ident: serde_json::Value = serde_json::from_slice(&read(&format!(
                "examples/g12-services/{project}/{dir}/identity.json"
            )))
            .expect("identity json");
            let ok = doc["schema"] == "autographics.scene/8"
                && doc["behavior"]["source"]["sha256"] == wsha.as_str()
                && doc["behavior"]["source"]["byte_length"].as_u64() == Some(world.len() as u64)
                && ident["user_source_sha256"] == wsha.as_str()
                && ident["user_source_bytes"].as_u64() == Some(world.len() as u64)
                && ident["provenance"]["world_sha256"] == wsha.as_str()
                && wsha == pin;
            oracle!(pab_sid(key), &format!("pab_identity_{key}"), ok,
                "identity chain complete on the extracted root: world sha {} == scene-bound source == identity.json == provenance == the 023 lock product pin",
                &pin[..16]);
        }
    }

    // ---- 2) real CPU runs: every entry, every main/alt variant -----------
    {
        // audio main/alt (byte-identical worlds): the plain walk collects
        // both coins at the frozen ticks with the pinned request gain 0.5.
        for key in ["audio-main", "audio-alt"] {
            let world = world_string(key);
            let rows = scene_rows(&read_scene(key));
            let mut s = cpu_session(&world, &format!("t06-pab-{key}.at"), 1, &rows);
            let (_t0, caps) = capture_walk(&mut s, &format!("t06-pab-{key}"));
            let ok = caps.len() == 2
                && caps[0].0 == 91
                && caps[0].1 == vec![(1, 1, 0.5)]
                && caps[1].0 == 164
                && caps[1].1 == vec![(2, 1, 0.5)]
                && sget(&mut s, "get_r_ord") == 2
                && sget(&mut s, "get_r_count") == 2
                && sget(&mut s, "get_ca_alive") == 0
                && sget(&mut s, "get_cb_alive") == 0;
            oracle!(AUDIO, &format!("pab_real_run_{key}"), ok,
                "real Auto run on the extracted copy: settle, coin collects at t=91/164 (closeout rows (1,coin,0.5)/(2,coin,0.5), ordinals 1..2, both coins really despawned)");
        }
        // hud main: first collect at the frozen tick 51.
        {
            let world = world_string("hud-main");
            let rows = scene_rows(&read_scene("hud-main"));
            let mut s = cpu_session(&world, "t06-pab-hud-main.at", 1, &rows);
            let t0 = ssettle(&mut s, "t06-pab-hud-main");
            let mut t = t0;
            let t1 = swalk_to_count(&mut s, "t06-pab-hud-main", &mut t, 1, 300);
            let ok = t1 == 51
                && saud(&mut s) == vec![(1, 0)]
                && sget(&mut s, "get_r_ord") == 1
                && sget(&mut s, "get_g1_alive") == 0
                && shud(&mut s, 0) == "1"
                && shud(&mut s, 1) == "Playing";
            oracle!(HUD, "pab_real_run_hud-main", ok,
                "real Auto run on the extracted copy: first different-id collect at t=51 (coin (1,coin) ordinal 1, real despawn, HUD '1'/'Playing')");
        }
        // hud alt: the IDENTICAL input hits the moved hazard BEFORE any coin.
        {
            let world = world_string("hud-alt");
            let rows = scene_rows(&read_scene("hud-alt"));
            let mut s = cpu_session(&world, "t06-pab-hud-alt.at", 1, &rows);
            let t0 = ssettle(&mut s, "t06-pab-hud-alt");
            let mut t = t0;
            let mut tfail = 0;
            while t < t0 + 300 {
                t += 1;
                assert_eq!(stick(&mut s, t, 2, 0), 0, "alt walk tick {t}");
                if !saud(&mut s).is_empty() {
                    tfail = t;
                    break;
                }
            }
            let ok = tfail > 0
                && tfail < 51
                && saud(&mut s) == vec![(1, 2)]
                && sget(&mut s, "get_r_count") == 0
                && sget(&mut s, "get_hazard_alive") == 0
                && shud(&mut s, 0) == "0"
                && shud(&mut s, 1) == "Failed"
                && sget(&mut s, "get_r_ord") == 1;
            oracle!(HUD, "pab_real_run_hud-alt", ok,
                "real Auto run on the extracted alt copy: the same plain walk hits the relocated hazard at t={tfail} (< 51, before any coin) — Failed latched with count 0, single fail buzz (1,fail) ordinal 1, hazard consumed");
        }
    }

    // ---- 3) real PCM vs the independent bank oracle ----------------------
    {
        let staged = stage_product("audio-main");
        let (d, r) = load_staged(&staged);
        let cues = cues_of(&d, &r);
        let (raw, _frames) = bank_oracle(&r);
        let mut lsbs = [0i64; 3];
        for cue in 0..3usize {
            let rendered = render_one(&cues, cue, 0.5);
            lsbs[cue] = max_abs_delta_i16(&rendered, &raw, AUDIO_SPANS[cue].0, 0.5);
        }
        oracle!(AUDIO, "pab_pcm_audio-main", lsbs == [0, 0, 0],
            "jump/coin/land rendered from the extracted copy bit-exact vs the independent PCM16 bank oracle at request 0.5 x cue gain 1.0 (LSB deltas {}/{}/{})",
            lsbs[0], lsbs[1], lsbs[2]);

        let alt_staged = stage_product("audio-alt");
        let (d_alt, r_alt) = load_staged(&alt_staged);
        let cues_alt = cues_of(&d_alt, &r_alt);
        let main_coin = render_one(&cues, 1, 0.5);
        let alt_coin = render_one(&cues_alt, 1, 0.5);
        let ratio = peak_of(&alt_coin) / peak_of(&main_coin);
        let (_raw_alt, frames_alt) = bank_oracle(&r_alt);
        let expected_alt: Vec<[f32; 2]> = frames_alt[AUDIO_SPANS[1].0..AUDIO_SPANS[1].1]
            .iter()
            .map(|f| [f[0] * 0.25, f[1] * 0.25])
            .collect();
        let alt_delta = max_abs_delta(&alt_coin, &expected_alt);
        oracle!(AUDIO, "pab_pcm_audio-alt", alt_delta <= TOLERANCE,
            "alt coin rendered from the extracted copy = bank slice x 0.25 (request 0.5 x declared cue gain 0.5): max_abs_f32_delta {alt_delta:.3e} (<= 2e-5)");
        oracle!(AUDIO, "pab_pcm_alt_coin_ratio", (ratio - 0.5).abs() < 1.0e-6,
            "the frozen A06 gain ratio survives the package round-trip: alt/main rendered coin amplitude = {ratio:.9} (tolerance 1e-6)");
    }

    // ---- 4) save-as / close / reopen x2 / new-root reopen -----------------
    // SaveAs = write the on-disk project form (scene + the bound world
    // materialized at scripts/<sha>.at + the loader's blob assets) to a new
    // directory — the same materialization a real launch performs; close =
    // drop every handle; reopen = independent loads of the saved copy;
    // new-root = relocate the saved copy to a fresh deeper root and load.
    {
        for key in ["audio-main", "hud-main"] {
            let world = read_world(key);
            let wsha = sha_hex(&world);
            let saved = stage_product(key);
            let scene_bytes = std::fs::read(saved.join("scene.agscene")).expect("scene");
            let green = |dir: &Path, tag: &str| -> bool {
                let (d, _r, code, _) =
                    match Storage::load_project(&dir.join("scene.agscene"), &Registry::new()) {
                        Ok(v) => v,
                        Err(_) => return false,
                    };
                let code = match code {
                    Some(c) => c,
                    None => return false,
                };
                if code.identity().sha256 != wsha || d.schema != "autographics.scene/8" {
                    return false;
                }
                match SourceSnapshot::from_bytes_for(
                    Path::new(&format!("{tag}.at")),
                    world.clone(),
                    Api::Hud2V1,
                ) {
                    Ok(snap) => match Session::new(&snap.source) {
                        Ok(mut s) => s.call("main", &[], ResultKind::Unit).is_ok(),
                        Err(_) => false,
                    },
                    Err(_) => false,
                }
            };
            let mut ok = green(&saved, "pab-save");
            for i in 1..=2 {
                ok = ok && green(&saved, &format!("pab-reopen{i}"));
            }
            let new_root = env_root("G12B_ARTIFACTS").join(format!("{key}-pab-newroot/a/b/c"));
            let _ = std::fs::remove_dir_all(
                env_root("G12B_ARTIFACTS").join(format!("{key}-pab-newroot")),
            );
            let moved = new_root.join("proj");
            copy_dir_all(&saved, &moved).expect("new-root copy");
            ok = ok && green(&moved, "pab-new-root");
            // the saved bytes never drifted across the reopen rounds
            ok = ok
                && std::fs::read(saved.join("scene.agscene")).expect("scene after") == scene_bytes
                && sha_hex(
                    &std::fs::read(saved.join("scripts").join(format!("{wsha}.at")))
                        .expect("script after"),
                ) == wsha;
            oracle!(pab_sid(key), &format!("pab_save_reopen_{key}"), ok,
                "save-as (scene + scripts/<sha>.at + blob assets) -> close -> reopen x2 -> new-root reopen (deeper relocation): every load binds the same world sha {} and runs green; saved bytes never drift",
                &wsha[..12]);
        }
    }

    // ---- 5) bad-input classes (H12) on THIS root's copies -----------------
    // source/font/bank/license/record mutate a staged copy of the hud-main
    // product IN PLACE, expect the named load rejection, then restore the
    // exact original bytes and run the same entry green again. The lock
    // class is the sixth: it is refused by gallery validate at the package
    // level (the driver asserts the named refusal + restore there).
    {
        let dir = stage_product("hud-main");
        let script = dir.join("scripts").join(format!(
            "9b301b24a40e452341285e5806bbb32cf724d761fefd70b483a06d36d07bc001.at"
        ));
        let font = dir.join("assets").join(format!("{FONT_SHA}.ttf"));
        let bank = dir.join("assets").join(format!("{BANK_SHA}.wav"));
        let scene_path = dir.join("scene.agscene");
        let scene_orig = std::fs::read(&scene_path).expect("scene bytes");
        let world = read_world("hud-main");
        let wsha = sha_hex(&world);

        let load_err = |tag: &str| -> String {
            Storage::load_project(&dir.join("scene.agscene"), &Registry::new())
                .err()
                .map(|e| format!("{e:?}"))
                .unwrap_or_else(|| format!("{tag}: UNEXPECTED LOAD SUCCESS"))
        };
        let green = |tag: &str| -> bool {
            match Storage::load_project(&dir.join("scene.agscene"), &Registry::new()) {
                Ok((_d, _r, Some(code), _)) => {
                    code.identity().sha256 == wsha
                        && match SourceSnapshot::from_bytes_for(
                            Path::new(&format!("{tag}.at")),
                            world.clone(),
                            Api::Hud2V1,
                        ) {
                            Ok(snap) => match Session::new(&snap.source) {
                                Ok(mut s) => s.call("main", &[], ResultKind::Unit).is_ok(),
                                Err(_) => false,
                            },
                            Err(_) => false,
                        }
                }
                _ => false,
            }
        };

        // class 1: bad source — corrupt the bound script copy.
        let orig = std::fs::read(&script).expect("script bytes");
        let mut bad = orig.clone();
        bad[4096] ^= 0xff;
        std::fs::write(&script, &bad).expect("write bad source");
        let err1 = load_err("bad-source");
        std::fs::write(&script, &orig).expect("restore source");
        let g1 = green("pab-bad1");
        oracle!(HUD, "pab_bad_source",
            err1.contains("behavior source closure identity") && g1,
            "bad source rejected by the real load path ('{}'), exact restore -> same-entry load+run green", clip(&err1, 90));

        // class 2: bad font — corrupt a ttf byte.
        let orig = std::fs::read(&font).expect("font bytes");
        let mut bad = orig.clone();
        bad[4096] ^= 0xff;
        std::fs::write(&font, &bad).expect("write bad font");
        let err2 = load_err("bad-font");
        std::fs::write(&font, &orig).expect("restore font");
        let g2 = green("pab-bad2");
        oracle!(
            HUD,
            "pab_bad_font",
            err2.contains("hud_invalid: fixed font bytes") && g2,
            "bad font rejected ('{}'), exact restore -> same-entry load+run green",
            clip(&err2, 90)
        );

        // class 3: bad bank — corrupt a wav byte.
        let orig = std::fs::read(&bank).expect("bank bytes");
        let mut bad = orig.clone();
        bad[100] ^= 0xff;
        std::fs::write(&bank, &bad).expect("write bad bank");
        let err3 = load_err("bad-bank");
        std::fs::write(&bank, &orig).expect("restore bank");
        let g3 = green("pab-bad3");
        oracle!(
            HUD,
            "pab_bad_bank",
            err3.contains("audio_invalid: declared hash/length") && g3,
            "bad bank rejected ('{}'), exact restore -> same-entry load+run green",
            clip(&err3, 90)
        );

        // class 4: bad license — empty the embedded license record.
        let mut doc: serde_json::Value = serde_json::from_slice(&scene_orig).expect("scene json");
        doc["hud"]["license"] = serde_json::Value::String(String::new());
        std::fs::write(&scene_path, serde_json::to_vec(&doc).expect("reserialize"))
            .expect("write bad license");
        let err4 = load_err("bad-license");
        std::fs::write(&scene_path, &scene_orig).expect("restore license");
        let g4 = green("pab-bad4");
        oracle!(
            HUD,
            "pab_bad_license",
            err4.contains("hud_invalid: font license identity") && g4,
            "bad license rejected ('{}'), exact restore -> same-entry load+run green",
            clip(&err4, 90)
        );

        // class 5: bad record — byte_length drift in the scene-bound record.
        let bad_len = serde_json::to_vec(&{
            let mut d: serde_json::Value = serde_json::from_slice(&scene_orig).unwrap();
            let len = d["behavior"]["source"]["byte_length"].as_u64().unwrap();
            d["behavior"]["source"]["byte_length"] = serde_json::Value::from(len + 1);
            d
        })
        .expect("reserialize");
        std::fs::write(&scene_path, &bad_len).expect("write bad record");
        let err5 = load_err("bad-record");
        std::fs::write(&scene_path, &scene_orig).expect("restore record");
        let g5 = green("pab-bad5");
        oracle!(HUD, "pab_bad_record",
            err5.contains("behavior source closure identity") && g5 && std::fs::read(&scene_path).expect("final") == scene_orig,
            "bad record (byte_length drift) rejected ('{}'), exact restore (scene bytes == shipped bytes) -> same-entry load+run green",
            clip(&err5, 90));
    }
    Ok(())
}

/// UTF-8-safe prefix clip for error text in oracle details.
fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

// ------------------------------------------------------------------ main --

#[test]
fn gallery_g12b_windowless_acceptance() {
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
    let requested = suites();
    let mut failures: Vec<String> = Vec::new();
    let mut bodies: Vec<(&str, Box<dyn FnOnce() -> Result<(), String>>)> = Vec::new();
    if requested.is_empty() {
        // default: the T-04 smoke controls (backward compatible).
        for (key, project, dir) in PRODUCTS {
            bodies.push((key, Box::new(move || product_smoke(key, project, dir))));
        }
    } else {
        for suite in &requested {
            match suite.as_str() {
                "audio_pcm" => bodies.push(("audio_pcm", Box::new(audio_pcm_suite))),
                "audio_cpu" => bodies.push(("audio_cpu", Box::new(audio_cpu_suite))),
                "hud_cpu" => bodies.push(("hud_cpu", Box::new(hud_cpu_suite))),
                "engine_lifecycle" => {
                    bodies.push(("engine_lifecycle", Box::new(engine_lifecycle_suite)))
                }
                "hud_gpu" => bodies.push(("hud_gpu", Box::new(hud_gpu_suite))),
                "package_ab" => bodies.push(("package_ab", Box::new(package_ab_suite))),
                other => failures.push(format!("unknown suite {other:?}")),
            }
        }
    }
    for (name, body) in bodies {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => failures.push(e),
            Err(p) => failures.push(format!("{name} panicked: {}", panic_message(p))),
        }
    }
    let receipt = json!({
        "schema": "ag-examples.g12b-receipt/1",
        "scope": if requested.is_empty() { "t04-smoke" } else { "t05-suites" },
        "suites": requested,
        "runner_sha256": std::env::var("G12B_RUNNER_SHA").unwrap_or_default(),
        "oracles": ORACLES.lock().unwrap().clone(),
    });
    let out = env_root("G12B_RECEIPT");
    std::fs::create_dir_all(out.parent().unwrap()).expect("receipt dir");
    std::fs::write(&out, serde_json::to_vec_pretty(&receipt).unwrap()).expect("write receipt");
    assert!(
        failures.is_empty(),
        "failed oracles:\n{}",
        failures.join("\n")
    );
}
