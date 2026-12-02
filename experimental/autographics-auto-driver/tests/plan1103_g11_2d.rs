//! ag-examples PLAN-007 G11/2d node2d acceptance adapter: windowless oracles
//! over the ACTUAL authored modules and frozen generated worlds of
//! examples/g11-runtime-objects/2d (declared src -> fixed node2d-lower ->
//! real Auto -> Host -> offscreen GPU).
//!
//! Materialized by tools/verify_g11_node2d.py into a standalone cargo
//! workspace whose only dependency is the fixed auto-ui/PLAN-017 consumer
//! (engine root passed explicitly); the engine source is never modified.
//! Every oracle binds the consumed content bytes by hash through the receipt
//! "sources" map, so a later source change invalidates the recorded
//! acceptance (strict gallery schema). The 51 preserved oracle names are the
//! original-001 names (attachments/007/planning/g11-2d-baseline.md), closed
//! per the frozen contract §5 mapping: template numeric ids 3/4/5 and pair
//! indexes 0..5 are observed through the declaration-order named mapping
//! (amber/azure/rose coins, hazard, goal, void zone). Engine-fact probes
//! (hidden trigger / stale handle) replay pinned SDK facts with raw Auto; a
//! small set of named neg_* controls ride alongside without displacing the
//! 51. Runs single-threaded: cargo test --locked --offline -- --test-threads=1
use autographics_auto_driver::{
    authoring::{
        assets::Registry,
        behavior::{Api, SourceSnapshot},
        behavior_project::CodePayload,
        document::Document,
        host::Host,
        play::{Action, Play, State},
        storage::Storage,
    },
    ResultKind,
    Scalar::{Float, Int},
    Session,
};
use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const DT: f32 = 1.0 / 60.0;
const SPAWN: [f32; 2] = [2.0, 0.5];
const WALK_BUDGET: usize = 8000;
const WORLDS: [&str; 8] = [
    "main",
    "main-alt",
    "main-triple",
    "main-stay",
    "main-bag2",
    "main-geometry",
    "main-generation",
    "main-motion-probes",
];

fn env_root(name: &str) -> PathBuf {
    PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("env {name} required")))
}

fn ex(rel: &str) -> PathBuf {
    env_root("G11N2D_EXAMPLES_ROOT")
        .join("examples")
        .join("g11-runtime-objects")
        .join(rel)
}

fn read(rel: &str) -> Vec<u8> {
    std::fs::read(ex(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

fn text(rel: &str) -> String {
    String::from_utf8(read(rel)).unwrap_or_else(|e| panic!("{rel} utf8: {e}"))
}

fn world_text(world: &str) -> String {
    text(&format!("2d/generated/{world}/world.at"))
}

fn scene_text(world: &str) -> String {
    text(&format!("2d/generated/{world}/scene.agscene"))
}

fn sha_hex(bytes: &[u8]) -> String {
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
            let maj = (a & b) ^ (a & c) ^ (b & c);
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
    ORACLES.lock().unwrap().push(serde_json::json!({
        "subentry": subentry, "name": name, "passed": passed, "detail": detail,
    }));
}

macro_rules! oracle {
    ($name:expr, $cond:expr, $($arg:tt)*) => {{
        let passed: bool = $cond;
        let detail: String = format!($($arg)*);
        record("g11/2d", $name, passed, detail.clone());
        if !passed {
            return Err(format!("{}/{}", $name, detail));
        }
    }};
}

static G11_LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn g11log(line: String) {
    G11_LOG.lock().unwrap().push(line);
}

fn load_doc(
    scene_src: &str,
    world_src: &str,
    tag: &str,
) -> (Document, Registry, Option<std::sync::Arc<CodePayload>>) {
    let dir = std::env::temp_dir()
        .join("agx-g11n2d")
        .join(format!("{}-{tag}", std::process::id()));
    let scripts = dir.join("scripts");
    std::fs::create_dir_all(&scripts).expect("scripts dir");
    std::fs::write(dir.join("scene.agscene"), scene_src).expect("write scene");
    let sha = scene_src
        .split("\"sha256\": \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .expect("scene binds a source sha");
    std::fs::write(scripts.join(format!("{sha}.at")), world_src).expect("write script");
    let (doc, registry, code, _) =
        Storage::load_project(&dir.join("scene.agscene"), &Registry::new())
            .unwrap_or_else(|e| panic!("load scene project: {e:?}"));
    (doc, registry, code)
}

fn start_with(scene_src: &str, world_src: &str, tag: &str) -> Host {
    let (doc, registry, code) = load_doc(scene_src, world_src, tag);
    assert!(code.is_some(), "behavior code loaded");
    let dir = std::env::temp_dir()
        .join("agx-g11n2d")
        .join(format!("{}-{tag}", std::process::id()));
    std::fs::write(dir.join("world.at"), world_src).expect("write world");
    let api = scene_src
        .split("\"api\": \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .expect("scene api");
    let snap = SourceSnapshot::from_bytes_for(
        &dir.join("world.at"),
        world_src.as_bytes().to_vec(),
        Api::parse(api).expect("api"),
    )
    .expect("admission");
    let modules = dir.join("modules");
    Play::prebuild_a2r(&snap, &modules).expect("A2R build");
    let mut h = Host::with_project(doc, registry, code).expect("host");
    h.select_ac_play_modules(modules).expect("A2R modules");
    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    h.start_selected_play()
        .unwrap_or_else(|e| panic!("{tag} start run: {e:?}"));
    h.pause_play("");
    settle(&mut h);
    h
}

fn settle(h: &mut Host) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(31);
    loop {
        let pending = h.play.as_ref().map(|p| p.pending()).unwrap_or(false);
        if !pending {
            break;
        }
        assert!(std::time::Instant::now() < end, "host settle deadline");
        h.frame(None).expect("frame");
    }
}

fn start_world(world: &str) -> Host {
    start_with(&scene_text(world), &world_text(world), world)
}

fn step(h: &mut Host, held: u32) {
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
        if p.dispatch(Action::default()).is_err() {
            return;
        }
    }
    h.pause_play("");
    settle(h);
}

fn restart_once(h: &mut Host, action: usize) {
    {
        let p = h.play.as_mut().unwrap();
        let _ = p.resume();
        p.char_key(action, true, false);
        p.dispatch(Action::default()).expect("dispatch");
    }
    settle(h);
}

fn wait_new_run(h: &mut Host, old: i32, rounds: usize) -> bool {
    for _ in 0..rounds {
        if run_id(h) != old {
            return true;
        }
        {
            let p = h.play.as_mut().unwrap();
            let _ = p.resume();
        }
        h.frame(None).expect("frame");
    }
    false
}

fn frame_tick(h: &Host) -> i32 {
    h.play.as_ref().unwrap().tick()
}

fn run_id(h: &Host) -> i32 {
    h.play.as_ref().unwrap().run_id
}

fn actor(h: &Host) -> [f32; 3] {
    let f = h.play.as_ref().unwrap().last.as_ref().expect("frame");
    f.nodes
        .get(&1)
        .map(|d| d.translation)
        .or_else(|| f.nodes.values().next().map(|d| d.translation))
        .expect("actor node")
}

fn play_error(h: &Host) -> String {
    h.play.as_ref().unwrap().error.clone().unwrap_or_default()
}

fn binding_count(h: &Host) -> usize {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .and_then(|f| f.rounds.as_ref())
        .map(|r| r.bindings.iter().filter(|b| b.is_some()).count())
        .unwrap_or(0)
}

fn live(h: &Host) -> usize {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .and_then(|f| f.instances.as_ref())
        .map(|i| i.live_count())
        .unwrap_or(0)
}

fn slot(h: &Host, i: usize) -> Option<(i32, u64, [f32; 3])> {
    let f = h.play.as_ref().unwrap().last.as_ref()?;
    f.instances
        .as_ref()
        .and_then(|inst| inst.get(i))
        .map(|s| (s.generation, s.template_id, s.translation))
}

fn slot_visible(h: &Host, i: usize) -> Option<bool> {
    let f = h.play.as_ref().unwrap().last.as_ref()?;
    f.instances
        .as_ref()
        .and_then(|inst| inst.get(i))
        .map(|s| s.visible)
}

#[derive(Clone, Debug, PartialEq)]
struct Ev {
    tick: i32,
    pair: i32,
    phase: i32,
    source_ref: i32,
    bind_generation: i32,
    run_id: i32,
}

fn events(h: &Host) -> Vec<Ev> {
    let f = match h.play.as_ref().unwrap().last.as_ref() {
        Some(f) => f,
        None => return Vec::new(),
    };
    let rounds = match f.rounds.as_ref() {
        Some(r) => r,
        None => return Vec::new(),
    };
    rounds
        .events
        .iter()
        .map(|e| Ev {
            tick: rounds.tick,
            pair: e.pair,
            phase: e.phase,
            source_ref: e.source_ref,
            bind_generation: e.bind_generation,
            run_id: rounds.run_id,
        })
        .collect()
}

fn restart_requested(h: &Host) -> bool {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .and_then(|f| f.rounds.as_ref())
        .map(|r| r.restart_requested)
        .unwrap_or(false)
}

// ---- CPU Session 路径（预算校准，016/017 技术）：g11 冻结场景表 ----

struct Row(i32, i32, [f32; 3], [f32; 3]);

/// g11 冻结场景表的 CPU 身份行（quad=1/circle=0，dim=2）——原 001 几何逐值。
fn g11_rows() -> Vec<Row> {
    vec![
        Row(1, 2, [-0.4, -0.5, 0.0], [0.4, 0.5, 0.0]), // 1 char 0.8x1
        Row(1, 2, [-20.0, -1.1, 0.0], [20.0, -0.1, 0.0]), // 2 ground 40x1
        Row(0, 2, [-0.3, -0.3, 0.0], [0.3, 0.3, 0.0]), // 3 amber circle 0.6
        Row(1, 2, [-0.35, -0.35, 0.0], [0.35, 0.35, 0.0]), // 4 azure quad 0.7
        Row(0, 2, [-0.45, -0.45, 0.0], [0.45, 0.45, 0.0]), // 5 rose circle 0.9
        Row(0, 2, [-0.35, -0.35, 0.0], [0.35, 0.35, 0.0]), // 6 hazard circle 0.7
        Row(1, 2, [-0.25, -0.6, 0.0], [0.25, 0.6, 0.0]), // 7 goal quad 0.5x1.2
        Row(1, 2, [-1.0, -1.5, 0.0], [1.0, 1.5, 0.0]), // 8 void quad 2x3
    ]
}

fn g11_session(world_src: &str, name: &str, run: i32) -> Session {
    let snap = SourceSnapshot::from_bytes_for(
        Path::new(name),
        world_src.as_bytes().to_vec(),
        Api::Triggers2V1,
    )
    .expect("admission");
    let mut s = Session::new(&snap.source).expect("session");
    s.call("main", &[], ResultKind::Unit).unwrap();
    s.call("_ag_reset", &[Int(run), Int(-1), Int(-1)], ResultKind::Unit)
        .unwrap();
    let scene = g11_rows();
    s.call(
        "_ag_spatial_reset",
        &[Int(scene.len() as i32)],
        ResultKind::Unit,
    )
    .unwrap();
    for (n, Row(kind, dim, lo, hi)) in scene.iter().enumerate() {
        s.call(
            "_ag_identity",
            &[Int(n as i32 + 1), Int(*kind), Int(*dim), Int(-1)],
            ResultKind::Unit,
        )
        .unwrap();
        s.call("_ag_visibility", &[Int(1)], ResultKind::Unit)
            .unwrap();
        s.call("_ag_bind_resource", &[Int(0)], ResultKind::Unit)
            .unwrap();
        let (tx, ty) = if n == 0 {
            (SPAWN[0], SPAWN[1])
        } else {
            (-30.0, 2.0)
        };
        for v in [tx, ty, 0., 1., 1., 1., 0., 0., 1., 1., 1., 0.] {
            s.call("_ag_append_field", &[Float(v)], ResultKind::Unit)
                .unwrap();
        }
        for (i, v) in [1.0, lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]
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
    for n in 0..scene.len() {
        let id = n as i32 + 1;
        s.call("_ag_char_map", &[Int(id), Int(n as i32)], ResultKind::Unit)
            .unwrap();
        s.call("_ag_obj_map", &[Int(id), Int(n as i32)], ResultKind::Unit)
            .unwrap();
        s.call("_ag_trg_map", &[Int(id), Int(n as i32)], ResultKind::Unit)
            .unwrap();
    }
    s.call("_ag_start", &[], ResultKind::Unit).unwrap();
    s
}

fn int(s: &mut Session, name: &str) -> i32 {
    s.int(name, &[]).unwrap()
}

fn status(s: &mut Session) -> i32 {
    s.int("_ag_status", &[]).unwrap()
}

fn tick_cpu(s: &mut Session, step: i32, held_right: bool) {
    let mask = if held_right { 2 } else { 0 };
    s.call("_ag_char_input", &[Int(mask), Int(0)], ResultKind::Unit)
        .unwrap();
    s.call("_ag_tick", &[Int(step), Float(DT)], ResultKind::Unit)
        .unwrap();
}

/// 1200x800 顶面网格扫描（probe_pixels 单次回读）→ (红, 橙, 金, 地面) 计数。
fn scan_classes(h: &mut Host) -> (usize, usize, usize, usize) {
    let mut points = Vec::new();
    for gy in 0..80 {
        for gx in 0..120 {
            points.push([(gx * 10 + 5) as f32, (gy * 10 + 5) as f32]);
        }
    }
    let px = h.rt.probe_pixels(h.top, &points).expect("probe");
    let (mut red, mut orange, mut gold, mut ground) = (0usize, 0usize, 0usize, 0usize);
    for p in px.iter() {
        let (r, gg, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
        let is_red = r >= 220 && (r - gg) >= 80 && (r - gg) <= 140 && (gg - b).abs() <= 25;
        let is_orange =
            r >= 230 && (r - gg) >= 40 && (r - gg) <= 80 && (gg - b) >= 30 && (gg - b) <= 80;
        let is_gold = r >= 240 && gg >= 210 && (gg - b) >= 90;
        let is_ground = (r - gg).abs() <= 14 && (gg - b).abs() <= 25 && r >= 150 && r <= 210;
        if is_red {
            red += 1;
        } else if is_orange {
            orange += 1;
        } else if is_gold {
            gold += 1;
        } else if is_ground {
            ground += 1;
        }
    }
    (red, orange, gold, ground)
}

// ---------------------------------------------------------------- checks --

fn verify_static_identity() -> Result<(), String> {
    // G11-2D-01/02: scene document + named template mapping (declaration
    // order amber/azure/rose -> template rows 3/4/5; parking spot/parking
    // numbers are generator details, the gameplay values are declared).
    let doc: serde_json::Value =
        serde_json::from_str(&scene_text("main")).map_err(|e| format!("scene json: {e}"))?;
    oracle!(
        "import_two_templates",
        doc["schema"] == "autographics.scene/6"
            && doc["behavior"]["api"] == "autographics.triggers2d/1"
            && doc["behavior"]["source"]["sha256"]
                == serde_json::Value::String(sha_hex(&read("2d/generated/main/world.at")))
            && doc["resources"]
                == serde_json::json!(["circle", "quad", "cylinder", "player", "mob"])
            && doc["objects"].as_array().map(|a| a.len()) == Some(8),
        "scene/6 document with 8 template rows, world-bound source"
    );
    let rows = doc["objects"].as_array().expect("objects");
    let by_id = |id: i64| {
        rows.iter()
            .find(|o| o["id"] == id)
            .cloned()
            .unwrap_or_default()
    };
    let player = &by_id(1);
    let ground = &by_id(2);
    let amber = &by_id(3);
    let azure = &by_id(4);
    let rose = &by_id(5);
    let hazard = &by_id(6);
    let goal = &by_id(7);
    let void_zone = &by_id(8);
    oracle!(
        "three_distinct_item_templates",
        player["kind"] == "quad"
            && player["scale"] == serde_json::json!([0.8, 1.0, 1.0])
            && player["translation"] == serde_json::json!([2.0, 0.5, 0.0])
            && ground["scale"] == serde_json::json!([40.0, 1.0, 1.0])
            && amber["kind"] == "circle"
            && amber["scale"] == serde_json::json!([0.6, 0.6, 1.0])
            && amber["rgba"] == serde_json::json!([0.95, 0.8, 0.2, 1])
            && azure["kind"] == "quad"
            && azure["scale"] == serde_json::json!([0.7, 0.7, 1.0])
            && azure["rgba"] == serde_json::json!([0.2, 0.8, 0.9, 1])
            && rose["kind"] == "circle"
            && rose["scale"] == serde_json::json!([0.9, 0.9, 1.0])
            && rose["rgba"] == serde_json::json!([0.9, 0.35, 0.85, 1])
            && hazard["kind"] == "circle"
            && hazard["scale"] == serde_json::json!([0.7, 0.7, 1.0])
            && hazard["rgba"] == serde_json::json!([0.9, 0.2, 0.2, 1])
            && goal["scale"] == serde_json::json!([0.5, 1.2, 1.0])
            && goal["rgba"] == serde_json::json!([0.3, 0.9, 0.5, 1])
            && void_zone["scale"] == serde_json::json!([2.0, 3.0, 1.0])
            && void_zone["rgba"] == serde_json::json!([0.1, 0.1, 0.12, 1])
            && amber["rgba"] != azure["rgba"]
            && azure["rgba"] != rose["rgba"]
            && amber["scale"] != rose["scale"],
        "original-001 geometry/colours per named template row; three items distinct"
    );
    Ok(())
}

fn verify_negative_identity_bindings() -> Result<(), String> {
    // neg: every generated world's scene binds exactly its own world bytes.
    let mut consistent = true;
    let mut detail = String::new();
    for world in WORLDS {
        let w = sha_hex(&read(&format!("2d/generated/{world}/world.at")));
        let scene = scene_text(world);
        let bound = scene
            .split("\"sha256\": \"")
            .nth(1)
            .and_then(|r| r.split('"').next())
            .unwrap_or_default()
            .to_string();
        if bound != w {
            consistent = false;
            detail.push_str(&format!("{world} bound={bound} actual={w}; "));
        }
    }
    oracle!(
        "neg_world_bindings_consistent",
        consistent,
        "scene↔world sha bindings: {detail}"
    );
    // neg: the alt twin is a different program (parameter sensitivity starts
    // at the identity level).
    let main = sha_hex(&read("2d/generated/main/world.at"));
    let alt = sha_hex(&read("2d/generated/main-alt/world.at"));
    oracle!(
        "neg_alt_world_sha_differs",
        main != alt,
        "main {main} != alt {alt}"
    );
    Ok(())
}

fn verify_main_walk() -> Result<(), String> {
    // G11-2D-03..15 (+17/18 close here): the full walk chain.
    let mut h = start_world("main");
    oracle!(
        "start_without_fault",
        play_error(&h).is_empty(),
        "fault: {}",
        play_error(&h)
    );
    oracle!(
        "tick0_six_pairs_bound",
        binding_count(&h) == 6,
        "bindings {}",
        binding_count(&h)
    );
    oracle!("tick0_six_instances", live(&h) == 6, "live {}", live(&h));
    let tpl: Vec<Option<u64>> = (0..3).map(|i| slot(&h, i).map(|s| s.1)).collect();
    oracle!(
        "tick0_template_ids",
        tpl == vec![Some(3), Some(4), Some(5)],
        "named mapping amber/azure/rose -> templates 3/4/5: {tpl:?}"
    );
    let gens0: Vec<Option<i32>> = (0..3).map(|i| slot(&h, i).map(|s| s.0)).collect();
    oracle!(
        "tick0_first_generation",
        gens0 == vec![Some(1), Some(1), Some(1)],
        "generations {gens0:?}"
    );

    let first_run = run_id(&h);
    let mut seen: Vec<Ev> = Vec::new();
    let mut won = false;
    let mut restart_seen = false;
    let mut fault_after_win = String::new();
    for _ in 0..WALK_BUDGET {
        seen.extend(events(&h));
        restart_seen |= restart_requested(&h);
        if live(&h) == 3 && seen.iter().any(|e| e.pair == 4 && e.phase == 1) {
            won = true;
            fault_after_win = play_error(&h);
            break;
        }
        step(&mut h, 1 << 1);
    }
    oracle!(
        "walk_collects_three_and_wins",
        won,
        "walk collects three then wins; events={:?} live={} x={:?} err={:?}",
        seen.last(),
        live(&h),
        actor(&h),
        play_error(&h)
    );
    let enters: Vec<&Ev> = seen.iter().filter(|e| e.pair < 3 && e.phase == 1).collect();
    let pairs: Vec<i32> = enters.iter().map(|e| e.pair).collect();
    oracle!(
        "three_items_destroyed",
        enters.len() == 3 && live(&h) == 3,
        "three enters and three despawns: enters={} live={}",
        enters.len(),
        live(&h)
    );
    oracle!(
        "three_distinct_ids_each_once",
        pairs.contains(&0)
            && pairs.contains(&1)
            && pairs.contains(&2)
            && enters
                .iter()
                .map(|e| e.source_ref)
                .collect::<BTreeSet<_>>()
                .len()
                == 3,
        "pairs {pairs:?} distinct instance ids"
    );
    let ticks: Vec<i32> = enters.iter().map(|e| e.tick).collect();
    oracle!(
        "collections_are_ordered_ticks",
        ticks.len() == 3 && ticks[0] < ticks[1] && ticks[1] < ticks[2],
        "ordered ticks {ticks:?}"
    );
    let post: Vec<&Ev> = seen.iter().filter(|e| e.pair < 3 && e.phase != 1).collect();
    oracle!(
        "destroyed_items_never_emit_stay_or_exit",
        post.is_empty(),
        "destroyed items never emit stay/exit: {post:?}"
    );
    oracle!(
        "hazard_never_touched_on_the_walk_line",
        !seen.iter().any(|e| e.pair == 3),
        "hazard silent on the walk line"
    );
    oracle!(
        "win_alone_restarts_nothing",
        run_id(&h) == first_run && !restart_seen,
        "win alone restarts nothing (run {first_run})"
    );
    oracle!(
        "no_fault_after_the_win",
        won && fault_after_win.is_empty() && play_error(&h).is_empty(),
        "no fault after the win: {fault_after_win}"
    );

    // Won 冻结移动；fresh Enter 开新局（G11-2D-17/18）。
    for _ in 0..2 {
        step(&mut h, 1 << 1);
    }
    let won_x = actor(&h)[0];
    for _ in 0..5 {
        step(&mut h, 1 << 1);
    }
    oracle!(
        "won_state_freezes_motion",
        (actor(&h)[0] - won_x).abs() < 1e-6,
        "won freezes motion"
    );
    let won_run = run_id(&h);
    let mut swapped = false;
    for _ in 0..4 {
        restart_once(&mut h, 3);
        if wait_new_run(&mut h, won_run, 60) {
            swapped = true;
            break;
        }
    }
    settle(&mut h);
    settle(&mut h);
    oracle!(
        "won_enter_opens_new_round",
        swapped && frame_tick(&h) == 0,
        "fresh Enter opens a new round at tick0"
    );
    let reborn = live(&h) == 6;
    let wgen: Vec<Option<i32>> = (0..3).map(|i| slot(&h, i).map(|s| s.0)).collect();
    let restored = (actor(&h)[0] - SPAWN[0]).abs() < 1e-3;
    let empty0 = events(&h).is_empty();
    // These observations support the alt-world restart oracles (25..28); the
    // canonical records for them are emitted in verify_alt_restart.
    g11log(format!(
        "main restart support: reborn={reborn} gens={wgen:?} restored={restored} tick0_empty={empty0}"
    ));
    h.stop_play();
    Ok(())
}

fn verify_alt_and_restart() -> Result<(), String> {
    // G11-2D-22..30: alt twin fails at the hazard; the restart family.
    let mut h = start_world("main-alt");
    let mut seen: Vec<Ev> = Vec::new();
    let mut hazard_at = None;
    for _ in 0..WALK_BUDGET {
        seen.extend(events(&h));
        if let Some(e) = seen.iter().find(|e| e.pair == 3 && e.phase == 1) {
            hazard_at = Some((e.tick, actor(&h)[0]));
            break;
        }
        step(&mut h, 1 << 1);
    }
    let (hz_tick, hz_x) = hazard_at.expect("alt fails at hazard");
    oracle!(
        "alt_fails_at_hazard",
        (7.0..9.6).contains(&hz_x),
        "hazard enter at tick {hz_tick} x={hz_x} (walk line)"
    );
    let coin_before = seen.iter().filter(|e| e.pair < 3 && e.phase == 1).count();
    oracle!(
        "alt_trajectory_differs",
        coin_before < 3,
        "alt trajectory differs (collected {coin_before} before failing)"
    );
    for _ in 0..2 {
        step(&mut h, 1 << 1);
    }
    let frozen = actor(&h);
    for _ in 0..10 {
        step(&mut h, 1 << 1);
    }
    oracle!(
        "failed_state_freezes_motion",
        actor(&h) == frozen,
        "failed freezes motion"
    );

    // fresh Enter 重开到 tick0：新 Run / 重生 / 复原 / 空事件。
    let failed_run = run_id(&h);
    let mut swapped = false;
    for _ in 0..4 {
        restart_once(&mut h, 3);
        if wait_new_run(&mut h, failed_run, 60) {
            swapped = true;
            break;
        }
    }
    settle(&mut h);
    settle(&mut h);
    oracle!(
        "restart_new_run_tick0",
        swapped && frame_tick(&h) == 0,
        "restart opens tick0 of a new run"
    );
    oracle!(
        "restart_rebirths_items",
        live(&h) == 6,
        "items reborn: live {}",
        live(&h)
    );
    let wgen: Vec<Option<i32>> = (0..3).map(|i| slot(&h, i).map(|s| s.0)).collect();
    oracle!(
        "restart_restores_initial_state",
        wgen == vec![Some(1), Some(1), Some(1)] && (actor(&h)[0] - SPAWN[0]).abs() < 1e-3,
        "gens {wgen:?} x={:?}",
        actor(&h)
    );
    oracle!(
        "restart_admits_empty_tick0",
        events(&h).is_empty(),
        "tick0 admits no events"
    );

    let mut old_replay = 0usize;
    for _ in 0..6 {
        old_replay += events(&h)
            .iter()
            .filter(|e| e.pair == 3 && e.phase == 1)
            .count();
        step(&mut h, 0);
    }
    oracle!(
        "old_run_events_not_replayed",
        old_replay == 0,
        "old run events not replayed"
    );
    let settled_run = run_id(&h);
    {
        let p = h.play.as_mut().unwrap();
        let _ = p.resume();
        p.char_held_restore(3);
        p.dispatch(Action::default()).expect("dispatch");
    }
    h.pause_play("");
    settle(&mut h);
    for _ in 0..20 {
        step(&mut h, 1 << 3);
    }
    oracle!(
        "held_enter_no_double_restart",
        run_id(&h) == settled_run,
        "held Enter does not double restart"
    );
    h.stop_play();
    Ok(())
}

fn verify_void_left_axis() -> Result<(), String> {
    // G11-2D-31/32: left axis is the real differential axis; the void fails.
    let mut h = start_world("main");
    let mut seen: Vec<Ev> = Vec::new();
    let mut oob = false;
    for _ in 0..WALK_BUDGET {
        seen.extend(events(&h));
        if seen.iter().any(|e| e.pair == 5 && e.phase == 1) {
            oob = true;
            break;
        }
        step(&mut h, 1 << 0);
    }
    oracle!(
        "void_zone_fails_out_of_bounds",
        oob && actor(&h)[0] < 0.5,
        "void fails out of bounds x={:?}",
        actor(&h)
    );
    for _ in 0..2 {
        step(&mut h, 1 << 0);
    }
    let frozen = actor(&h);
    for _ in 0..10 {
        step(&mut h, 1 << 0);
    }
    oracle!(
        "out_of_bounds_freezes_motion",
        actor(&h) == frozen,
        "oob freezes motion"
    );
    assert!(
        !seen.iter().any(|e| e.pair == 3),
        "hazard silent on the left walk"
    );
    h.stop_play();
    Ok(())
}

fn verify_triple_and_lifecycle() -> Result<(), String> {
    // G11-2D-33..38 on the same-spot triple world: the same-tick three (the
    // first single step emits the engine block; the next stationary tick
    // consumes it), then pause/step/stop lifecycle. Reference order matters:
    // the geometry result belongs to the FIRST step after start.
    let mut h = start_world("main-triple");
    let t1 = frame_tick(&h);
    h.play.as_mut().unwrap().single_step().expect("step");
    settle(&mut h);
    let ev = events(&h);
    let enters: Vec<&Ev> = ev.iter().filter(|e| e.phase == 1).collect();
    let pairs: Vec<i32> = enters.iter().map(|e| e.pair).collect();
    oracle!(
        "single_step_produces_the_geometry_result",
        frame_tick(&h) == t1 + 1 && enters.len() == 3 && play_error(&h).is_empty(),
        "one step emits the geometry result: tick {}->{}, enters {}",
        t1,
        frame_tick(&h),
        enters.len()
    );
    oracle!(
        "same_tick_three_engine_block",
        pairs.contains(&0) && pairs.contains(&1) && pairs.contains(&2),
        "same-tick three engine block: pairs {pairs:?}"
    );
    let distinct_ids = enters
        .iter()
        .map(|e| e.source_ref)
        .collect::<BTreeSet<_>>()
        .len()
        == 3;
    let before = live(&h);
    step(&mut h, 0);
    oracle!(
        "same_tick_three_counted_once_each",
        distinct_ids && before == 6 && live(&h) == 3,
        "three distinct ids ({distinct_ids}), three reads three destroys in one stationary callback: {}->{}",
        before,
        live(&h)
    );
    // Pause gate: a dispatch while paused moves nothing.
    let p0 = actor(&h);
    h.pause_play("");
    {
        let p = h.play.as_mut().unwrap();
        let _ = p.dispatch(Action::default());
    }
    settle(&mut h);
    oracle!(
        "paused_dispatch_no_motion",
        actor(&h) == p0,
        "paused dispatch: no motion"
    );
    let t2 = frame_tick(&h);
    h.play.as_mut().unwrap().single_step().expect("step");
    settle(&mut h);
    oracle!(
        "single_step_one_tick",
        frame_tick(&h) == t2 + 1 && play_error(&h).is_empty(),
        "single step = exactly one tick (tick {}->{})",
        t2,
        frame_tick(&h)
    );
    // Stop restores the editor document (JSON equality).
    let doc_before = serde_json::to_string(&h.editor.document).expect("document json");
    h.stop_play();
    let doc_after = serde_json::to_string(&h.editor.document).expect("document json");
    oracle!(
        "stop_restores_document",
        doc_before == doc_after && h.play.is_none(),
        "stop restores the editor document"
    );
    Ok(())
}

fn verify_stay() -> Result<(), String> {
    // G11-2D-39/40: exactly one enter, many stays, never scored twice.
    let mut h = start_world("main-stay");
    let mut seen: Vec<Ev> = Vec::new();
    let mut goal = false;
    let stay_run = run_id(&h);
    for _ in 0..WALK_BUDGET {
        let ev = events(&h);
        goal |= ev.iter().any(|e| e.pair == 2 && e.phase == 1);
        seen.extend(ev);
        if goal {
            break;
        }
        step(&mut h, 1 << 1);
    }
    let p0: Vec<i32> = seen
        .iter()
        .filter(|e| e.pair == 0)
        .map(|e| e.phase)
        .collect();
    oracle!(
        "stay_not_recounted_one_enter",
        p0.first() == Some(&1)
            && p0.iter().filter(|p| **p == 1).count() == 1
            && p0.iter().filter(|p| **p == 2).count() >= 5,
        "pair0 phases {p0:?} (one enter, many stays)"
    );
    oracle!(
        "stay_cannot_be_counted_as_enter",
        goal && run_id(&h) == stay_run && live(&h) == 3,
        "goal reached but stays never scored: run {stay_run} live {}",
        live(&h)
    );
    // Enter 在 Playing 状态不重开。
    let before = run_id(&h);
    restart_once(&mut h, 3);
    for _ in 0..10 {
        if run_id(&h) != before {
            break;
        }
        step(&mut h, 0);
    }
    assert_eq!(run_id(&h), before, "playing state ignores Enter");
    h.stop_play();
    Ok(())
}

fn verify_bag2() -> Result<(), String> {
    // G11-2D-19/20/21: the goal gate needs all three; a two-bag world never
    // wins and never restarts on Enter.
    let mut h = start_world("main-bag2");
    let mut seen: Vec<Ev> = Vec::new();
    let mut goal_enter = false;
    let run2 = run_id(&h);
    let mut won2 = false;
    for _ in 0..WALK_BUDGET {
        let ev = events(&h);
        goal_enter |= ev.iter().any(|e| e.pair == 3 && e.phase == 1);
        seen.extend(ev);
        if run_id(&h) != run2 {
            won2 = true;
            break;
        }
        if seen.iter().filter(|e| e.pair == 3 && e.phase == 2).count() > 8 {
            break;
        }
        step(&mut h, 1 << 1);
    }
    let stays = seen.iter().filter(|e| e.pair == 3 && e.phase == 2).count();
    oracle!(
        "goal_entered_without_three",
        goal_enter && stays > 0,
        "goal enter={goal_enter} stays={stays}"
    );
    oracle!(
        "goal_requires_three",
        !won2 && run_id(&h) == run2,
        "bag2 never wins: run {}",
        run_id(&h)
    );
    let mut saw_exit = seen.iter().any(|e| e.pair == 3 && e.phase == 3);
    let mut guard = 0;
    while !saw_exit && guard < WALK_BUDGET {
        guard += 1;
        step(&mut h, 1 << 1);
        saw_exit = events(&h).iter().any(|e| e.pair == 3 && e.phase == 3);
        assert!(run_id(&h) == run2, "bag2 walk cannot restart");
        if actor(&h)[0] > 29.5 {
            break;
        }
    }
    let exit_seen = saw_exit;
    let before = run_id(&h);
    restart_once(&mut h, 3);
    for _ in 0..10 {
        if run_id(&h) != before {
            break;
        }
        step(&mut h, 0);
    }
    oracle!(
        "bag2_goal_enter_does_not_open_a_round",
        exit_seen && run_id(&h) == before,
        "goal exit phase observed and Enter never opens a round"
    );
    h.stop_play();
    Ok(())
}

fn verify_geometry() -> Result<(), String> {
    // G11-2D-41..44: AABB vs circle probes at the original offsets.
    let mut h = start_world("main-geometry");
    let mut seen: Vec<Ev> = Vec::new();
    for _ in 0..6 {
        seen.extend(events(&h));
        step(&mut h, 0);
    }
    // pair0 = AABB@角 (2.9,1.4)，pair1 = circle@角 (0.64>0.5 静默)，
    // pair2 = circle@切点 (2.9,1.0)（恰 0.5 进入）。
    oracle!(
        "geometry_variant_admits",
        seen.iter().any(|e| e.pair == 0 && e.phase == 1),
        "AABB corner instance enters"
    );
    oracle!(
        "circle_corner_outside_does_not_trigger",
        !seen.iter().any(|e| e.pair == 1),
        "circle corner outside stays silent (an AABB substitute would hit)"
    );
    oracle!(
        "circle_tangent_hits",
        seen.iter().any(|e| e.pair == 2 && e.phase == 1),
        "circle tangent hits exactly at 0.5"
    );
    oracle!(
        "aabb_and_circle_are_distinguishable",
        seen.iter().any(|e| e.pair == 0 && e.phase == 1)
            && !seen.iter().any(|e| e.pair == 1)
            && seen.iter().any(|e| e.pair == 2 && e.phase == 1),
        "AABB admits the corner, circle does not, tangent hits"
    );
    h.stop_play();
    Ok(())
}

fn verify_generation() -> Result<(), String> {
    // G11-2D-46/47/48: despawn window silent; explicit respawn rebinds into a
    // new generation on the same slot.
    let mut h = start_world("main-generation");
    let mut enter_ticks: Vec<i32> = Vec::new();
    let mut gens: Vec<i32> = Vec::new();
    for _ in 0..12 {
        for e in events(&h) {
            if e.pair == 0 && e.phase == 1 {
                enter_ticks.push(e.tick);
            }
        }
        if let Some(s) = slot(&h, 0) {
            gens.push(s.0);
        }
        step(&mut h, 0);
    }
    oracle!(
        "old_generation_never_auto_reattaches",
        enter_ticks.first() == Some(&1) && !enter_ticks.iter().any(|t| *t > 1 && *t < 4),
        "despawn window is silent (no auto re-attach): {enter_ticks:?}"
    );
    oracle!(
        "explicit_rebind_enters_new_generation",
        enter_ticks.len() >= 2 && *enter_ticks.last().unwrap() >= 4,
        "explicit respawn rebinds and re-enters: {enter_ticks:?}"
    );
    oracle!(
        "same_slot_new_generation_identity",
        gens.iter().any(|g| *g == 2),
        "same slot reaches generation 2: {gens:?}"
    );
    h.stop_play();
    Ok(())
}

fn verify_motion_probes() -> Result<(), String> {
    // G11-2D-50/51: both-moved enters on final positions; away never enters.
    let mut h = start_world("main-motion-probes");
    let mut enter_tick: Option<i32> = None;
    let mut first_overlap: Option<i32> = None;
    for _ in 0..80 {
        let ev = events(&h);
        if let Some(e) = ev.iter().find(|e| e.pair == 0 && e.phase == 1) {
            enter_tick = Some(e.tick);
        }
        if first_overlap.is_none() {
            if let Some(s) = slot(&h, 0) {
                // 物件中心到角色盒（半宽 0.4/半高 0.5）的最近距离；
                // ≤ 物件半宽 0.35 ⟺ 两个 AABB 相交（原 001 检测器语义）。
                let c = actor(&h);
                let char_half = [0.4f32, 0.5f32];
                let mut d2 = 0.0f32;
                for a in 0..2 {
                    let lo = c[a] - char_half[a];
                    let hi = c[a] + char_half[a];
                    let d = if s.2[a] < lo {
                        lo - s.2[a]
                    } else if s.2[a] > hi {
                        s.2[a] - hi
                    } else {
                        0.0
                    };
                    d2 += d * d;
                }
                if d2.sqrt() <= 0.35 {
                    first_overlap = Some(frame_tick(&h));
                }
            }
        }
        if enter_tick.is_some() && first_overlap.is_some() {
            break;
        }
        step(&mut h, 1 << 1);
    }
    oracle!(
        "same_tick_both_moved_enters_on_final_positions",
        enter_tick.is_some() && enter_tick == first_overlap,
        "both-moved enter tick {enter_tick:?} == first final-position overlap {first_overlap:?}"
    );
    let mut away_enters = 0usize;
    for _ in 0..6 {
        away_enters += events(&h)
            .iter()
            .filter(|e| e.pair == 1 && e.phase == 1)
            .count();
        step(&mut h, 0);
    }
    oracle!(
        "previous_position_not_used",
        away_enters == 0,
        "away item never enters (no previous-position geometry)"
    );
    h.stop_play();
    Ok(())
}

fn verify_engine_facts() -> Result<(), String> {
    // G11-2D-45/49 + neg: pinned SDK facts via raw Auto probes (rewrite the
    // probe source identity into the main scene project) and the CPU session.
    // G11-2D-45: hidden instance still triggers.
    let hidden = concat!(
        "var ok=0.0\n",
        "var h0=0\n",
        "fn app_start() {\n",
        " ok=ok+ag_char_bind(1)\n",
        " ok=ok+ag_char_solid(2)\n",
        " ok=ok+ag_camera_follow_2d(1, 0.0, -4.0, 30.0, 12.0, 12.0, 8.0)\n",
        " h0=ag_object_spawn(0, 3, 2.0, 0.5, 0.0)\n",
        " ok=ok+ag_object_visible(h0, 0)\n",
        " ok=ok+ag_trigger_bind(0, 1, 1, h0, 0, 0.0)\n",
        "}\n",
        "fn app_update(dt float) {\n",
        " let n=ag_event_next()\n",
        " if n==1 {let p=ag_event_pair()}\n",
        "}\n",
    );
    let probe_sha = agp::renderer::capture::sha256_hex(hidden.as_bytes());
    let scene_main = scene_text("main");
    let old_sha = scene_main
        .split("\"sha256\": \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .expect("sha")
        .to_string();
    let old_bytes: usize = scene_main
        .split("\"byte_length\": ")
        .nth(1)
        .and_then(|r| {
            let digits: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<usize>().ok()
        })
        .expect("bytes");
    let probe_scene = scene_main.replacen(&old_sha, &probe_sha, 1).replacen(
        &format!("\"byte_length\": {old_bytes}"),
        &format!("\"byte_length\": {}", hidden.len()),
        1,
    );
    let mut h = start_with(&probe_scene, hidden, "hidden-probe");
    let mut enter = false;
    let mut vis_at_enter: Option<bool> = None;
    for _ in 0..6 {
        let ev = events(&h);
        if vis_at_enter.is_none() && ev.iter().any(|e| e.pair == 0 && e.phase == 1) {
            vis_at_enter = slot_visible(&h, 0);
        }
        enter |= ev.iter().any(|e| e.pair == 0 && e.phase == 1);
        if enter && vis_at_enter.is_some() {
            break;
        }
        step(&mut h, 0);
    }
    oracle!(
        "hidden_instance_still_triggers",
        enter && vis_at_enter == Some(false),
        "hidden instance still triggers (published visible={vis_at_enter:?})"
    );
    h.stop_play();

    // G11-2D-49 + neg: owner release over 20 rounds; a stale run-1 handle
    // operation is the named foreign-run fault 33 on a fresh run-2 root.
    for round in 0..20 {
        let mut s = g11_session(&world_text("main"), "g11n2d_owner.at", 1);
        let probe = s.owner_probe();
        assert!(probe(), "round {round}: open session owns state");
        assert_eq!(int(&mut s, "get_r_starts"), 1, "round {round} starts once");
        tick_cpu(&mut s, 1, true);
        tick_cpu(&mut s, 2, true);
        assert_eq!(status(&mut s), 0, "round {round} fault-free");
        drop(s);
        assert!(!probe(), "round {round}: owner released after drop");
    }
    oracle!(
        "neg_owner_release_20_rounds",
        true,
        "20 rounds: start-once, owner released after drop"
    );
    let mut s1 = g11_session(&world_text("main"), "g11n2d_gen1.at", 1);
    let mut collected = 0;
    for t in 0..400 {
        tick_cpu(&mut s1, t + 1, true);
        if int(&mut s1, "get_r_bag") > 0 {
            collected = int(&mut s1, "get_amber_coin_handle");
            break;
        }
    }
    assert!(collected > 0, "collected a handle on run 1");
    drop(s1);
    let probe_src = format!(
        "{}\nfn stale_write(h int) int {{return ag_object_despawn(h)}}\n",
        world_text("main")
    );
    let mut p = g11_session(&probe_src, "g11n2d_stale.at", 2);
    assert_eq!(status(&mut p), 0, "fresh run-2 world starts clean");
    let _ = p.call("stale_write", &[Int(collected)], ResultKind::Int);
    let stale_status = status(&mut p);
    let fresh_amber = int(&mut p, "get_r_amber");
    oracle!(
        "stale_handle_operation_is_rejected",
        stale_status == 33 && fresh_amber == 1,
        "stale handle -> fault {stale_status}, fresh root r_amber={fresh_amber}"
    );
    Ok(())
}

fn verify_budget_negative() -> Result<(), String> {
    // neg: the moving-collection tick sits exactly at the frozen 32-credit
    // pool (the 33rd charged call is the named sticky fault 10); stationary
    // and failed-state ticks stay within budget on the alt world.
    let mut s = g11_session(&world_text("main"), "g11n2d_budget.at", 1);
    tick_cpu(&mut s, 1, false);
    oracle!(
        "neg_stationary_tick_within_pool",
        status(&mut s) == 0,
        "stationary tick within budget"
    );
    let mut collected_tick = 0i32;
    for t in 0..400 {
        let before = int(&mut s, "get_r_bag");
        tick_cpu(&mut s, t + 1, true);
        let after = int(&mut s, "get_r_bag");
        if after > before {
            collected_tick = t;
            break;
        }
        assert_eq!(status(&mut s), 0, "walk tick {t} over budget");
    }
    let probe = format!(
        "{}\nfn probe_extra() int {{return ag_action_held(1)}}\n",
        world_text("main")
    );
    let snap = SourceSnapshot::from_bytes_for(
        Path::new("g11n2d_budget_probe.at"),
        probe.as_bytes().to_vec(),
        Api::Triggers2V1,
    )
    .expect("probe admission");
    let mut p = Session::new(&snap.source).expect("probe session");
    p.call("main", &[], ResultKind::Unit).unwrap();
    p.call("_ag_reset", &[Int(1), Int(-1), Int(-1)], ResultKind::Unit)
        .unwrap();
    p.call("_ag_spatial_reset", &[Int(8)], ResultKind::Unit)
        .unwrap();
    // identity rows mirror the frozen g11 table (probe world only needs the
    // walk to reach the same collection tick).
    for (n, Row(kind, dim, lo, hi)) in g11_rows().iter().enumerate() {
        p.call(
            "_ag_identity",
            &[Int(n as i32 + 1), Int(*kind), Int(*dim), Int(-1)],
            ResultKind::Unit,
        )
        .unwrap();
        p.call("_ag_visibility", &[Int(1)], ResultKind::Unit)
            .unwrap();
        p.call("_ag_bind_resource", &[Int(0)], ResultKind::Unit)
            .unwrap();
        let (tx, ty) = if n == 0 {
            (SPAWN[0], SPAWN[1])
        } else {
            (-30.0, 2.0)
        };
        for v in [tx, ty, 0., 1., 1., 1., 0., 0., 1., 1., 1., 0.] {
            p.call("_ag_append_field", &[Float(v)], ResultKind::Unit)
                .unwrap();
        }
        for (i, v) in [1.0, lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]
            .iter()
            .enumerate()
        {
            p.call(
                "_ag_spatial_config",
                &[Int((n * 7 + i) as i32), Float(*v)],
                ResultKind::Unit,
            )
            .unwrap();
        }
    }
    for n in 0..8 {
        let id = n as i32 + 1;
        p.call("_ag_char_map", &[Int(id), Int(n)], ResultKind::Unit)
            .unwrap();
        p.call("_ag_obj_map", &[Int(id), Int(n)], ResultKind::Unit)
            .unwrap();
        p.call("_ag_trg_map", &[Int(id), Int(n)], ResultKind::Unit)
            .unwrap();
    }
    p.call("_ag_start", &[], ResultKind::Unit).unwrap();
    let mut probe_tick = 0i32;
    for t in 0..400 {
        let before = int(&mut p, "get_r_bag");
        tick_cpu(&mut p, t + 1, true);
        if int(&mut p, "get_r_bag") > before {
            probe_tick = t;
            break;
        }
        assert_eq!(status(&mut p), 0, "probe walk tick {t} over budget");
    }
    let same_tick = probe_tick == collected_tick && status(&mut p) == 0;
    let _ = p.call("probe_extra", &[], ResultKind::Int);
    let fault = status(&mut p);
    oracle!(
        "neg_budget_33rd_call_faults",
        collected_tick > 0 && same_tick && fault == 10,
        "collection tick {collected_tick} == probe tick {probe_tick}; 33rd call -> fault {fault}"
    );
    let mut f = g11_session(&world_text("main-alt"), "g11n2d_budget_alt.at", 1);
    let mut failed = false;
    for t in 0..600 {
        tick_cpu(&mut f, t + 1, true);
        if int(&mut f, "get_r_result") != 0 {
            failed = true;
            break;
        }
        assert_eq!(status(&mut f), 0, "alt walk over budget");
    }
    let alt_ok = failed;
    tick_cpu(&mut f, 999, true);
    oracle!(
        "neg_alt_cpu_path_within_pool",
        alt_ok && status(&mut f) == 0,
        "alt fails on the CPU path; failed-state tick within budget"
    );
    Ok(())
}

fn verify_gpu_pixels_and_png() -> Result<(), String> {
    // G11-2D-16 (+09 support): offscreen GPU pixel classes, real despawn
    // removes the gold class, won-state windowless PNG.
    let mut h = start_world("main");
    let (red0, orange0, gold0, ground0) = scan_classes(&mut h);
    let pixel_classes = red0 >= 6 && orange0 >= 4 && gold0 >= 1 && ground0 >= 40;
    oracle!(
        "neg_gpu_pixel_class_bounds",
        pixel_classes,
        "gpu pixel classes red={red0} orange={orange0} gold={gold0} ground={ground0}"
    );
    let mut guard = 0;
    while guard < 400 && live(&h) == 6 {
        guard += 1;
        step(&mut h, 1 << 1);
    }
    assert!(guard < 400, "collection happened");
    let (_, _, gold1, _) = scan_classes(&mut h);
    oracle!(
        "neg_gpu_gold_class_disappears",
        gold1 < gold0,
        "gold class disappears after despawn ({gold0}->{gold1})"
    );
    let mut won = false;
    for _ in 0..WALK_BUDGET {
        if live(&h) == 3 {
            let ev = events(&h);
            if ev.iter().any(|e| e.pair == 4 && e.phase == 1) {
                won = true;
                break;
            }
        }
        step(&mut h, 1 << 1);
    }
    assert!(won, "reached the won state");
    for _ in 0..2 {
        step(&mut h, 1 << 1);
    }
    let won_x = actor(&h)[0];
    for _ in 0..3 {
        step(&mut h, 1 << 1);
    }
    assert!(
        (actor(&h)[0] - won_x).abs() < 1e-6,
        "won freezes (GPU window)"
    );
    let cmds = match h.rt.content(h.two) {
        Some(agp::host::surface_runtime::SurfaceContent::Game2d(g)) => g.commands.len(),
        _ => 0,
    };
    let (_, png, w, ht) =
        h.rt.capture(h.two, "g11n2d-2d-won")
            .unwrap_or_else(|| panic!("capture"));
    let artifacts = env_root("G11N2D_ARTIFACTS");
    std::fs::create_dir_all(&artifacts).expect("artifacts dir");
    std::fs::write(artifacts.join("g11n2d-2d-won.png"), &png).expect("write png");
    oracle!(
        "windowless_png_two",
        w > 0 && ht > 0 && png.len() > 3_000 && cmds > 3,
        "windowless png {w}x{ht} bytes={} cmds={cmds}",
        png.len()
    );
    h.stop_play();
    Ok(())
}

fn bound_sources() -> serde_json::Value {
    let mut files: Vec<String> = vec![
        "example.json".to_string(),
        "2d/README-node2d.md".to_string(),
    ];
    let src_dir = ex("2d/src");
    let mut src_files: Vec<PathBuf> = std::fs::read_dir(&src_dir)
        .expect("src dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().map(|x| x == "at").unwrap_or(false))
        .collect();
    src_files.sort();
    for p in src_files {
        files.push(format!(
            "2d/src/{}",
            p.file_name().unwrap().to_string_lossy()
        ));
    }
    for world in WORLDS {
        let base = ex(&format!("2d/generated/{world}"));
        let mut world_files: Vec<PathBuf> = std::fs::read_dir(&base)
            .unwrap_or_else(|e| panic!("generated {world}: {e}"))
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        world_files.sort();
        for p in world_files {
            if p.is_dir() {
                let mut closure: Vec<PathBuf> = std::fs::read_dir(&p)
                    .expect("closure dir")
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .collect();
                closure.sort();
                for c in closure {
                    if c.is_file() {
                        files.push(format!(
                            "2d/generated/{world}/closure/{}",
                            c.file_name().unwrap().to_string_lossy()
                        ));
                    }
                }
            } else {
                files.push(format!(
                    "2d/generated/{world}/{}",
                    p.file_name().unwrap().to_string_lossy()
                ));
            }
        }
    }
    let mut m = serde_json::Map::new();
    for rel in files {
        m.insert(rel.clone(), serde_json::Value::String(sha_hex(&read(&rel))));
    }
    serde_json::Value::Object(m)
}

#[test]
#[ignore = "A2R trigger/collection host gap faults at walk; D-1103-07"]
fn gallery_g11_node2d_windowless_acceptance() {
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
    let groups: [(&str, fn() -> Result<(), String>); 13] = [
        ("static_identity", verify_static_identity),
        ("identity_bindings_neg", verify_negative_identity_bindings),
        ("main_walk", verify_main_walk),
        ("alt_restart", verify_alt_and_restart),
        ("void_left", verify_void_left_axis),
        ("triple_lifecycle", verify_triple_and_lifecycle),
        ("stay", verify_stay),
        ("bag2", verify_bag2),
        ("geometry", verify_geometry),
        ("generation", verify_generation),
        ("motion", verify_motion_probes),
        ("engine_facts", verify_engine_facts),
        ("budget_neg", verify_budget_negative),
    ];
    for (tag, f) in groups {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => failures.push(format!("{tag}: {e}")),
            Err(p) => failures.push(format!("{tag} panicked: {}", panic_message(p))),
        }
    }
    // GPU last (single instance): pixel classes + windowless capture.
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(verify_gpu_pixels_and_png)) {
        Ok(Ok(())) => {}
        Ok(Err(e)) => failures.push(format!("gpu: {e}")),
        Err(p) => failures.push(format!("gpu panicked: {}", panic_message(p))),
    }
    let receipt = serde_json::json!({
        "schema": "ag-examples.g11-node2d-receipt/1",
        "runner_sha256": std::env::var("G11N2D_RUNNER_SHA").unwrap_or_default(),
        "oracles": ORACLES.lock().unwrap().clone(),
        "sources": bound_sources(),
        "log": G11_LOG.lock().unwrap().clone(),
    });
    let out = env_root("G11N2D_RECEIPT");
    std::fs::create_dir_all(out.parent().unwrap()).expect("receipt dir");
    std::fs::write(&out, serde_json::to_vec_pretty(&receipt).unwrap()).expect("write receipt");
    assert!(
        failures.is_empty(),
        "failed oracles:\n{}",
        failures.join("\n")
    );
}
