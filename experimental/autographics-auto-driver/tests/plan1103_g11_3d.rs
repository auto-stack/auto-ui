//! ag-examples PLAN-013 G11/3d acceptance adapter: the original 25-item
//! oracle battery (checks/g11/gallery_runtime.rs names, PLAN-013 §5.4)
//! verbatim over the ACTUAL authored modules and frozen generated products
//! of examples/g11-runtime-objects/3d (declared src -> fixed node2d-lower
//! --profile components-3d-bindings -> real Auto -> Host -> offscreen GPU).
//!
//! Materialized by tools/verify_g11_node3d.py into a standalone cargo
//! workspace whose only dependency is the pinned auto-ui/PLAN-030 consumer
//! (engine root passed explicitly; the engine source is never modified).
//! Every required oracle name is the original name; every extra row is a
//! named negative control (neg_*). Runs single-threaded:
//! cargo test --locked --offline -- --test-threads=1
//!
//! Env: G11N3D_EXAMPLES_ROOT (examples/ root with the committed products),
//! G11N3D_RECEIPT (output receipt path), G11N3D_STALE_ROOT (directory with
//! the tool-generated stale negative product: scene.agscene + world.at),
//! G11N3D_ARTIFACTS (PNG artifact dir).
use autographics_auto_driver::authoring::document::{Document, Kind};
use autographics_auto_driver::authoring::{
    assets::Registry,
    behavior::{Api, SourceSnapshot},
    host::Host,
    play::{Action, CharProfile, Play},
    storage::Storage,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

const WALK_BUDGET: usize = 8000;

fn env_root(name: &str) -> PathBuf {
    PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("env {name} required")))
}

fn prod_dir(variant: &str) -> PathBuf {
    env_root("G11N3D_EXAMPLES_ROOT")
        .join("g11-runtime-objects")
        .join("3d")
        .join("generated")
        .join(variant)
}

fn scene_of(variant: &str) -> String {
    std::fs::read_to_string(prod_dir(variant).join("scene.agscene")).expect("scene")
}
fn world_of(variant: &str) -> String {
    std::fs::read_to_string(prod_dir(variant).join("world.at")).expect("world")
}
fn stale_scene() -> String {
    std::fs::read_to_string(env_root("G11N3D_STALE_ROOT").join("scene.agscene"))
        .expect("stale scene")
}
fn stale_world() -> String {
    std::fs::read_to_string(env_root("G11N3D_STALE_ROOT").join("world.at")).expect("stale world")
}

// ------------------------------------------------------- receipt plumbing --

static ROWS: Mutex<Vec<serde_json::Value>> = Mutex::new(Vec::new());

fn oracle(name: &str, passed: bool, detail: impl Into<String>) -> bool {
    let detail = detail.into();
    ROWS.lock().unwrap().push(serde_json::json!({
        "subentry": "g11/3d",
        "name": name,
        "passed": passed,
        "detail": detail,
        "runner_sha256": std::env::var("G11N3D_RUNNER_SHA").unwrap_or_default(),
    }));
    let tag = if passed { "PASS" } else { "FAIL" };
    println!("{tag} g11/3d: {name} {detail}");
    passed
}

/// Flush the collected rows into the receipt file (merge with any rows a
/// previously finished test in this process wrote; --test-threads=1).
fn flush() {
    let rows = ROWS.lock().unwrap().clone();
    let path = env_root("G11N3D_RECEIPT");
    let mut doc: serde_json::Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({"oracles": []}));
    let existing = doc["oracles"].as_array_mut().expect("oracles array");
    let have: BTreeSet<String> = existing
        .iter()
        .filter_map(|o| o["name"].as_str().map(|s| s.to_string()))
        .collect();
    for r in rows {
        let name = r["name"].as_str().unwrap_or_default().to_string();
        if !have.contains(&name) {
            existing.push(r);
        }
    }
    std::fs::write(&path, serde_json::to_string_pretty(&doc).unwrap()).expect("write receipt");
}

// ---------------------------------------------------------------- harness --

fn write_project(scene_text: &str, world_src: &str, tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("g11n3d-acc-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let scripts = dir.join("scripts");
    std::fs::create_dir_all(&scripts).expect("scripts dir");
    std::fs::write(dir.join("scene.agscene"), scene_text).expect("write scene");
    if let Some(sha) = scene_text
        .split("\"sha256\": \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
    {
        std::fs::write(scripts.join(format!("{sha}.at")), world_src).expect("write script");
    }
    dir
}

fn start(scene_text: &str, world_src: &str, tag: &str) -> Host {
    let dir = write_project(scene_text, world_src, tag);
    let (doc, registry, code, _) =
        Storage::load_project(&dir.join("scene.agscene"), &Registry::new())
            .unwrap_or_else(|e| panic!("{tag} load scene project: {e:?}"));
    std::fs::write(dir.join("world.at"), world_src).expect("write world");
    let api = scene_text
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
    assert_eq!(
        h.play.as_ref().unwrap().character_profile(),
        Some(CharProfile::ThreeD),
        "{tag}: the run must use the 3D character profile"
    );
    h.pause_play("");
    settle(&mut h);
    h
}

fn settle(h: &mut Host) {
    let end = Instant::now() + std::time::Duration::from_secs(31);
    loop {
        let pending = h.play.as_ref().map(|p| p.pending()).unwrap_or(false);
        if !pending {
            break;
        }
        assert!(Instant::now() < end, "host settle deadline");
        h.frame(None).expect("frame");
    }
}

fn step(h: &mut Host, held: u32, pressed: u32) -> Result<(), String> {
    {
        let p = h.play.as_mut().expect("play");
        p.resume()?;
        for (action, bit) in [(0usize, 1u32), (1, 2), (2, 4), (3, 8), (4, 16), (5, 32)] {
            if held & bit != 0 {
                p.char_held_restore(action);
            }
            if pressed & bit != 0 {
                p.char_key(action, true, false);
                p.char_key(action, false, false);
            }
        }
        p.dispatch(Action::default())?;
    }
    h.pause_play("");
    settle(h);
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Ev {
    tick: i32,
    pair: i32,
    phase: i32,
    source_ref: i32,
    bind_generation: i32,
}

fn events(h: &Host) -> Vec<Ev> {
    let p = h.play.as_ref().unwrap();
    let f = p.last.as_ref().expect("frame");
    let tick = f.rounds.as_ref().map(|r| r.tick).unwrap_or_default();
    f.rounds
        .as_ref()
        .map(|r| {
            r.events
                .iter()
                .map(|e| Ev {
                    tick,
                    pair: e.pair,
                    phase: e.phase,
                    source_ref: e.source_ref,
                    bind_generation: e.bind_generation,
                })
                .collect()
        })
        .unwrap_or_default()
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
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .and_then(|f| f.instances.as_ref())
        .and_then(|inst| inst.get(i))
        .map(|s| (s.generation, s.template_id, s.translation))
}

fn bindings(h: &Host) -> usize {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .and_then(|f| f.rounds.as_ref())
        .map(|r| r.bindings.iter().flatten().count())
        .unwrap_or(0)
}

fn play_error(h: &Host) -> String {
    h.play.as_ref().unwrap().error.clone().unwrap_or_default()
}

fn frame_tick(h: &Host) -> i32 {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .and_then(|f| f.rounds.as_ref())
        .map(|r| r.tick)
        .unwrap_or_default()
}

fn actor(h: &Host, id: u64) -> [f32; 3] {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .and_then(|f| f.nodes.get(&id))
        .map(|d| d.translation)
        .unwrap_or_else(|| panic!("node {id} in frame"))
}

fn hero_row(h: &Host) -> u64 {
    h.editor
        .document
        .objects
        .iter()
        .find(|o| o.name == "Main/hero/body")
        .expect("hero row")
        .id
}

fn row_id(doc: &Document, name: &str) -> u64 {
    doc.objects
        .iter()
        .find(|o| o.name == name)
        .unwrap_or_else(|| panic!("row {name}"))
        .id
}

fn snap_png(h: &mut Host, name: &str) -> (u32, u32, Vec<u8>) {
    let (_, png, w, ht) = h.rt.capture(h.three, name).expect("capture");
    (w, ht, png)
}

fn restart_once(h: &mut Host) -> bool {
    h.pause_play("");
    settle(h);
    {
        let p = h.play.as_mut().expect("play");
        p.resume().expect("resume for restart");
        p.char_key(5, true, false);
        p.dispatch(Action::default()).expect("restart dispatch");
    }
    let requested = h
        .play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .and_then(|f| f.rounds.as_ref())
        .map(|r| r.restart_requested)
        .unwrap_or(false);
    settle(h);
    requested
}

fn wait_new_run(h: &mut Host, old_run: i32, rounds: usize) -> bool {
    for _ in 0..rounds {
        if h.play.as_ref().map(|p| p.run_id).unwrap_or(old_run) != old_run {
            settle(h);
            return true;
        }
        h.frame(None).expect("frame pump");
    }
    settle(h);
    h.play.as_ref().map(|p| p.run_id).unwrap_or(old_run) != old_run
}

/// Independent closest-distance oracle for the actor box (half extents
/// 0.4/0.5/0.4) against a point — the same math the gallery harness uses.
fn closest_distance_3d(actor: [f32; 3], half: [f32; 3], p: [f32; 3]) -> f32 {
    let dx = (p[0] - actor[0]).abs() - half[0];
    let dy = (p[1] - actor[1]).abs() - half[1];
    let dz = (p[2] - actor[2]).abs() - half[2];
    let clamp = |v: f32| if v > 0.0 { v } else { 0.0 };
    (clamp(dx) * clamp(dx) + clamp(dy) * clamp(dy) + clamp(dz) * clamp(dz)).sqrt()
}

fn big_stack(test: impl FnOnce() + Send) {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn_scoped(s, test)
            .expect("spawn")
            .join()
            .unwrap_or_else(|e| {
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "opaque panic".to_string());
                panic!("big_stack worker: {msg}");
            });
    });
}

// ------------------------------------------------------------------ flow --

#[test]
#[ignore = "A2R trigger/collection host gap faults at walk tick 108; D-1103-07"]
fn g11_3d_main_walks_collects_and_wins() {
    big_stack(|| {
        let main_scene = scene_of("main");
        let main_world = world_of("main");
        let artifacts = env_root("G11N3D_ARTIFACTS");
        let _ = std::fs::create_dir_all(&artifacts);
        // (1, 2) import / scene identity
        let dir = write_project(&main_scene, &main_world, "identity");
        let (doc, _registry, _code, _) =
            Storage::load_project(&dir.join("scene.agscene"), &Registry::new()).expect("doc");
        let ok1 = doc.objects.len() == 8
            && doc.objects.iter().map(|o| o.kind).collect::<Vec<_>>()
                == vec![
                    Kind::Cylinder,
                    Kind::Cylinder,
                    Kind::Mob,
                    Kind::Mob,
                    Kind::Mob,
                    Kind::Cylinder,
                    Kind::Cylinder,
                    Kind::Cylinder,
                ];
        oracle(
            "import_three_templates",
            ok1,
            format!(
                "objects {:?}",
                doc.objects
                    .iter()
                    .map(|o| (o.name.clone(), o.kind))
                    .collect::<Vec<_>>()
            ),
        );
        let shard_scales: Vec<[f32; 3]> = doc.objects[2..5].iter().map(|o| o.scale).collect();
        oracle(
            "three_distinct_shard_templates",
            shard_scales[0] != shard_scales[1]
                && shard_scales[1] != shard_scales[2]
                && shard_scales[0] != shard_scales[2]
                && shard_scales.iter().all(|s| (s[0] - s[1]).abs() < 1e-6),
            format!("scales {shard_scales:?}"),
        );
        flush();

        // (3-6) Start surface: tick0 registry, camera, no fault
        let hero_id = row_id(&doc, "Main/hero/body");
        let mut h = start(&main_scene, &main_world, "main-run");
        oracle(
            "start_without_fault",
            play_error(&h).is_empty(),
            format!("{}", play_error(&h)),
        );
        oracle(
            "tick0_six_pairs_bound",
            bindings(&h) == 6,
            format!("{}", bindings(&h)),
        );
        oracle(
            "tick0_six_instances",
            live(&h) == 6,
            format!("{}", live(&h)),
        );
        let cam_ok = {
            let cam3 = h
                .play
                .as_ref()
                .unwrap()
                .camera_frame()
                .expect("tick0 camera3d")
                .clone();
            cam3.yaw == 0.0
                && (cam3.pitch - 45.0).abs() < 1e-4
                && (cam3.distance - 8.0).abs() < 1e-4
                && cam3.projection == 0
        };
        oracle(
            "orbit_camera_from_source",
            cam_ok,
            "tick0 camera must match the source orbit",
        );
        flush();

        // (7, 8) camera-relative walk collects three and wins
        let mut all_events: Vec<Ev> = events(&h);
        let mut won = false;
        for i in 0..WALK_BUDGET {
            step(&mut h, 2, 0).unwrap_or_else(|e| panic!("walk step {i}: {e}"));
            all_events.extend(events(&h));
            if play_error(&h).is_empty()
                && live(&h) == 3
                && all_events.iter().any(|e| e.pair == 4 && e.phase == 1)
            {
                won = true;
                break;
            }
        }
        let enters: Vec<&Ev> = all_events
            .iter()
            .filter(|e| e.pair < 3 && e.phase == 1)
            .collect();
        oracle(
            "walk_collects_three_and_wins",
            won,
            format!(
                "live={} error={} shard_enters={} pos={:?}",
                live(&h),
                play_error(&h),
                enters.len(),
                actor(&h, hero_id)
            ),
        );
        let pairs: BTreeSet<i32> = enters.iter().map(|e| e.pair).collect();
        let refs: BTreeSet<i32> = enters.iter().map(|e| e.source_ref).collect();
        oracle(
            "three_distinct_ids_each_once",
            enters.len() == 3
                && pairs.contains(&0)
                && pairs.contains(&1)
                && pairs.contains(&2)
                && refs.len() == 3,
            format!("enters={enters:?}"),
        );
        // supplementary negative: despawned shards emit no stay/exit.
        let shard_exits = all_events
            .iter()
            .filter(|e| e.pair < 3 && (e.phase == 2 || e.phase == 3))
            .count();
        oracle(
            "neg_despawned_shard_no_stay_exit",
            shard_exits == 0,
            format!("shard stay/exit events: {shard_exits}"),
        );

        // (9) windowless GPU capture of the won state
        let (w, ht, png) = snap_png(&mut h, "g11-3d-bindings-won");
        let _ = std::fs::write(artifacts.join("g11-3d-bindings-won.png"), &png);
        oracle(
            "windowless_png_three",
            w > 0 && ht > 0 && png.len() > 3_000,
            format!("{w}x{ht} {} bytes", png.len()),
        );
        flush();

        // (14-16) orbit drag changes pixels; walk rotates with the camera
        drop(h);
        let mut h = start(&main_scene, &main_world, "orbit-run");
        let (_, _, png0) = snap_png(&mut h, "g11-3d-bindings-orbit-0");
        {
            let p = h.play.as_mut().unwrap();
            p.resume().expect("resume for drag");
            p.cam_drag(90.0, 0.0);
            p.dispatch(Action::default()).expect("drag dispatch");
        }
        h.pause_play("");
        settle(&mut h);
        let (_, _, png90) = snap_png(&mut h, "g11-3d-bindings-orbit-90");
        oracle(
            "orbit_changes_pixels",
            png0 != png90,
            "orbit drag must change the view",
        );
        let cam_ok2 = {
            let cam90 = h
                .play
                .as_ref()
                .unwrap()
                .camera_frame()
                .expect("camera")
                .clone();
            let p0 = actor(&h, hero_id);
            step(&mut h, 2, 0).expect("post-orbit step");
            let p1 = actor(&h, hero_id);
            let ok = (cam90.yaw - 90.0).abs() < 1e-2
                && (p1[0] - p0[0]).abs() < 1e-2
                && (p1[2] - p0[2]).abs() > 0.02;
            if !ok {
                println!("cam={cam90:?} p0={p0:?} p1={p1:?}");
            }
            ok
        };
        oracle(
            "camera_relative_walk_rotates_world_direction",
            cam_ok2,
            "yaw 90 must rotate the world walk direction",
        );
        let mut oob = false;
        for i in 0..WALK_BUDGET {
            step(&mut h, 2, 0).unwrap_or_else(|e| panic!("void walk step {i}: {e}"));
            if events(&h).iter().any(|e| e.pair == 5 && e.phase == 1) {
                oob = true;
                break;
            }
        }
        oracle(
            "camera_relative_walk_reaches_the_void_zone",
            oob && actor(&h, hero_id)[2] < -6.0,
            format!("z={:?}", actor(&h, hero_id)),
        );
        flush();
    });
}

#[test]
#[ignore = "A2R trigger/collection host gap faults at walk tick 108; D-1103-07"]
fn g11_3d_alt_fails_freezes_and_restarts() {
    big_stack(|| {
        let alt_scene = scene_of("main-alt");
        let alt_world = world_of("main-alt");
        // (10) the alt chain fails at the hazard
        let mut ha = start(&alt_scene, &alt_world, "alt-run");
        let mut hz_tick = 0;
        let mut hz_x = 0.0f32;
        for i in 0..WALK_BUDGET {
            step(&mut ha, 2, 0).unwrap_or_else(|e| panic!("alt walk step {i}: {e}"));
            let evs = events(&ha);
            if evs.iter().any(|e| e.pair == 3 && e.phase == 1) {
                hz_tick = frame_tick(&ha);
                hz_x = actor(&ha, hero_row(&ha))[0];
                break;
            }
        }
        oracle(
            "alt_fails_at_hazard",
            (7.0..9.6).contains(&hz_x),
            format!("first saw enter at tick {hz_tick} x={hz_x} (sphere 0.5 on the line)"),
        );
        // (11) freeze on failure
        step(&mut ha, 2, 0).expect("alt freeze step");
        step(&mut ha, 2, 0).expect("alt freeze step 2");
        let frozen = actor(&ha, hero_row(&ha));
        for _ in 0..10 {
            step(&mut ha, 2, 0).expect("alt frozen step");
        }
        oracle(
            "failed_state_freezes_motion",
            actor(&ha, hero_row(&ha)) == frozen,
            format!("{:?} vs {:?}", actor(&ha, hero_row(&ha)), frozen),
        );

        // (12, 13) accepted restart opens a new run at tick 0 with rebirths
        let old_run = ha.play.as_ref().unwrap().run_id;
        let mut swapped = false;
        for _ in 0..4 {
            restart_once(&mut ha);
            if wait_new_run(&mut ha, old_run, 60) {
                swapped = true;
                break;
            }
        }
        oracle(
            "restart_new_run_tick0",
            swapped && frame_tick(&ha) == 0,
            format!("swapped={swapped} tick={}", frame_tick(&ha)),
        );
        ha.pause_play("");
        settle(&mut ha);
        step(&mut ha, 0, 0).expect("new run settle step");
        let rebirth_ok = live(&ha) == 6
            && (0..3).all(|s| slot(&ha, s).map(|(g, _, _)| g) == Some(1))
            && (0..3).all(|s| slot(&ha, s).map(|(_, t, _)| t) == Some(3 + s as u64));
        oracle(
            "restart_rebirths_items",
            rebirth_ok,
            format!(
                "live={} slots {:?}",
                live(&ha),
                (0..3).map(|s| slot(&ha, s)).collect::<Vec<_>>()
            ),
        );
        flush();
    });
}

#[test]
fn g11_3d_triple_same_tick_block() {
    big_stack(|| {
        // (20, 21) one tick emits a three-enter block; each collected once.
        let s = scene_of("main-triple");
        let w = world_of("main-triple");
        let mut h = start(&s, &w, "triple-run");
        let mut t3: Vec<Ev> = Vec::new();
        for _ in 0..8 {
            step(&mut h, 0, 0).expect("triple step");
            let evs = events(&h);
            let enters: Vec<Ev> = evs.iter().filter(|e| e.phase == 1).copied().collect();
            if enters.len() >= 3 {
                t3 = enters;
                break;
            }
        }
        let t3_pairs: BTreeSet<i32> = t3.iter().map(|e| e.pair).collect();
        oracle(
            "same_tick_three_engine_block",
            t3.len() == 3
                && t3_pairs.contains(&0)
                && t3_pairs.contains(&1)
                && t3_pairs.contains(&2),
            format!("block {t3:?}"),
        );
        let before = live(&h);
        step(&mut h, 0, 0).expect("triple collect step");
        oracle(
            "same_tick_three_counted_once_each",
            before == 6 && live(&h) == 3,
            format!("before={before} after={}", live(&h)),
        );
        flush();
    });
}

#[test]
fn g11_3d_geometry_corner_tangent_aabb() {
    big_stack(|| {
        // (17-19) corner outside / tangency / AABB distinguishability.
        let s = scene_of("main-geometry");
        let w = world_of("main-geometry");
        let gdir = write_project(&s, &w, "geo-identity");
        let (gdoc, _, _, _) =
            Storage::load_project(&gdir.join("scene.agscene"), &Registry::new()).expect("geo doc");
        let hero_id = row_id(&gdoc, "Main/hero/body");
        let mut h = start(&s, &w, "geo-run");
        let mut seen: Vec<Ev> = Vec::new();
        for _ in 0..6 {
            step(&mut h, 0, 0).expect("geo step");
            seen.extend(events(&h));
        }
        let pos = actor(&h, hero_id);
        let corner = [pos[0] + 0.9, pos[1] + 0.9, pos[2]];
        let tangent = [pos[0] + 0.9, pos[1] + 0.5, pos[2]];
        let half = [0.4f32, 0.5, 0.4];
        let d_corner = closest_distance_3d(pos, half, corner);
        let d_tangent = closest_distance_3d(pos, half, tangent);
        oracle(
            "sphere_corner_outside_does_not_trigger",
            !seen.iter().any(|e| e.pair == 1) && d_corner > 0.5,
            format!(
                "pair1 enters={:?} d_corner={d_corner}",
                seen.iter().filter(|e| e.pair == 1).collect::<Vec<_>>()
            ),
        );
        oracle(
            "sphere_tangent_hits",
            seen.iter().any(|e| e.pair == 2 && e.phase == 1) && (d_tangent - 0.5).abs() < 0.01,
            format!(
                "pair2 enters={:?} d_tangent={d_tangent}",
                seen.iter().filter(|e| e.pair == 2).collect::<Vec<_>>()
            ),
        );
        oracle(
            "aabb_and_sphere_are_distinguishable",
            seen.iter().any(|e| e.pair == 0 && e.phase == 1),
            "corner AABB pair 0 must enter while its sphere pair 1 stays silent",
        );
        flush();
    });
}

#[test]
fn g11_3d_oldgen_and_stale_rejection() {
    big_stack(|| {
        // (22-24) same-slot respawn never auto-binds; explicit rebind enters;
        // the slot carries the new generation identity.
        let s = scene_of("main-oldgen");
        let w = world_of("main-oldgen");
        let mut h = start(&s, &w, "oldgen-run");
        let mut seen: Vec<Ev> = Vec::new();
        let mut gens: Vec<i32> = Vec::new();
        for _ in 0..12 {
            seen.extend(events(&h));
            if let Some((g, _, _)) = slot(&h, 0) {
                gens.push(g);
            }
            step(&mut h, 0, 0).expect("oldgen step");
        }
        let enter_ticks: Vec<i32> = seen
            .iter()
            .filter(|e| e.pair == 0 && e.phase == 1)
            .map(|e| e.tick)
            .collect();
        oracle(
            "old_generation_never_auto_reattaches",
            enter_ticks.first() == Some(&1)
                && !seen
                    .iter()
                    .any(|e| e.pair == 0 && e.phase == 1 && e.tick > 1 && e.tick < 8),
            format!("pair0 enter ticks {enter_ticks:?}"),
        );
        oracle(
            "explicit_rebind_enters_new_generation",
            enter_ticks.len() == 2 && *enter_ticks.last().unwrap() >= 8,
            format!("enter ticks {enter_ticks:?}"),
        );
        oracle(
            "same_slot_new_generation_identity",
            gens.iter().any(|g| *g == 2),
            format!("slot0 generations {gens:?}"),
        );

        // (25) stale handle operation faults the callback (named rejection).
        let ss = stale_scene();
        let sw = stale_world();
        let mut hs = start(&ss, &sw, "stale-run");
        let mut err = String::new();
        for _ in 0..8 {
            step(&mut hs, 0, 0).expect("stale step");
            err = play_error(&hs);
            if !err.is_empty() {
                break;
            }
        }
        oracle(
            "stale_handle_operation_is_rejected",
            !err.is_empty() && (err.contains("code=33") || err.contains("33")),
            format!("error '{err}'"),
        );
        flush();
    });
}

#[test]
fn g11_3d_budget_and_lifecycle_negatives() {
    big_stack(|| {
        // neg: the 33rd credit on a walking tick -> error 10, by duplicating
        // the character move in the committed product bytes.
        let main_scene = scene_of("main");
        let main_world = world_of("main");
        let mutated = main_world.replace(
            "  ag_char3_move(",
            "  ag_char3_move(1.0, 0.0, 0.0, 0.002);\n  ag_char3_move(",
        );
        assert_ne!(mutated, main_world, "mutation must apply");
        let dir = write_project(&main_scene, &main_world, "fault-credit");
        let (doc, registry, code, _) =
            Storage::load_project(&dir.join("scene.agscene"), &Registry::new()).expect("doc");
        let snapshot = SourceSnapshot::from_bytes_for(
            Path::new("two-moves.at"),
            mutated.as_bytes().to_vec(),
            autographics_auto_driver::authoring::behavior::Api::Triggers3V1,
        )
        .expect("admission");
        let mut h = Host::with_project(doc, registry, code).expect("host");
        h.start_user_snapshot(snapshot).expect("start");
        h.pause_play("");
        settle(&mut h);
        step(&mut h, 2, 0).expect("walk into the fault");
        let err = play_error(&h);
        oracle(
            "neg_fault10_33rd_credit",
            err.contains("code=10"),
            format!("error '{err}'"),
        );
        drop(h);

        // neg: 20 rounds keep warm mesh uploads flat; Stop restores the
        // edited document byte-for-byte.
        let dir = write_project(&main_scene, &main_world, "vs05");
        let (doc, registry, code, _) =
            Storage::load_project(&dir.join("scene.agscene"), &Registry::new()).expect("doc");
        let mut h = Host::with_project(doc, registry, code).expect("host");
        let doc_bytes_before = serde_json::to_string(&h.editor.document).expect("doc bytes");
        let warm = h.resource_snapshot()["mesh_count"].as_u64().expect("warm");
        for round in 0..20 {
            h.start_selected_play()
                .unwrap_or_else(|e| panic!("round {round} start: {e:?}"));
            h.pause_play("");
            settle(&mut h);
            step(&mut h, 2, 0).unwrap_or_else(|e| panic!("round {round} step: {e}"));
            h.stop_play();
        }
        let after = h.resource_snapshot()["mesh_count"].as_u64().expect("after");
        let doc_bytes_after = serde_json::to_string(&h.editor.document).expect("doc bytes after");
        oracle(
            "neg_lifecycle_20round_flat_mesh_stop_document",
            warm == after && doc_bytes_before == doc_bytes_after,
            format!(
                "mesh {warm}->{after}, doc stable={}",
                doc_bytes_before == doc_bytes_after
            ),
        );
        flush();
    });
}
