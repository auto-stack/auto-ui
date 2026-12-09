//! PLAN-1103: G07 character3d layout-a/layout-b receipt oracles on the A2R world.
//!
//! Replays the node3d_motion receipt: platform forward/support, frozen input,
//! speed 4->5 sensitivity, diagonal normalization, wall contact, edge-triggered
//! jump, pit divergence, and 20 fresh lifecycle cycles.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use autographics_auto_driver::authoring::{
    document::{Document, Kind},
    host::Host,
    play::Action,
    storage::Storage,
};

const STEPS: usize = 60;
const DT: f32 = 1.0 / 60.0;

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
    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    let base = dir(tag);
    let (doc, assets, code, _) =
        Storage::load_project(&base.join("scene.agscene"), &Default::default())
            .unwrap_or_else(|e| panic!("load {tag}: {e}"));
    let mut h = Host::with_project(doc, assets, code).expect("host");
    h.select_ac_play_modules(base.join("modules"))
        .expect("A2R modules");
    h.start_selected_play().expect("start");
    h.pause_play("");
    settle(&mut h);
    h
}

fn actor(h: &Host, id: u64) -> [f32; 3] {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .expect("frame")
        .objects
        .iter()
        .find(|o| o.id == id)
        .expect("actor")
        .translation
}

fn feed(h: &mut Host, held: i32, pressed: i32) {
    for (action, bit) in [(0usize, 1), (1, 2), (2, 4), (3, 8), (4, 16)] {
        if held & bit != 0 {
            h.play.as_mut().unwrap().char_held_restore(action);
        } else if action < 4 {
            // Keep the jump key held across the flight, as the receipt does.
            h.play.as_mut().unwrap().char_key(action, false, false);
        }
        if pressed & bit != 0 {
            h.play.as_mut().unwrap().char_key(action, true, false);
        }
    }
}

fn tick(h: &mut Host, step: i32, held: i32, pressed: i32) {
    h.play.as_mut().unwrap().resume().expect("resume");
    feed(h, held, pressed);
    h.play
        .as_mut()
        .unwrap()
        .dispatch(Action::default())
        .expect("dispatch");
    h.pause_play("");
    settle(h);
    let p = h.play.as_ref().unwrap();
    assert!(p.error.is_none(), "tick {step}: {:?}", p.error);
    assert_eq!(p.last.as_ref().expect("frame").tick, step, "tick identity");
}

fn run_forward(tag: &str, id: u64, steps: usize) -> [f32; 3] {
    let mut h = start(tag);
    for step in 1..=steps {
        tick(&mut h, step as i32, 4, 0); // forward (action 2)
    }
    let p = actor(&h, id);
    h.stop_play();
    p
}

fn fresh_cycles(tag: &str, id: u64, spawn: [f32; 3], cycles: usize) {
    let mut h = start(tag);
    h.stop_play();
    h.frame(None).expect("stop frame");
    for cycle in 0..cycles {
        h.start_selected_play().expect("fresh");
        h.pause_play("");
        settle(&mut h);
        assert_eq!(actor(&h, id), spawn, "cycle {cycle} fresh spawn");
        h.stop_play();
        h.frame(None).expect("stop frame");
    }
}

#[test]
fn p1103_g07_a_forward_frozen_speed_a2r() {
    let scene = std::fs::read_to_string(dir("g07-layout-a-main").join("scene.agscene")).unwrap();
    let doc = Document::decode(scene.as_bytes()).expect("layout-a scene");
    assert_eq!(doc.objects.len(), 3, "layout-a objects");
    assert!(
        doc.objects.iter().all(|o| o.kind == Kind::Cylinder),
        "all cylinders"
    );

    let slow = run_forward("g07-layout-a-main", 3, STEPS);
    assert!(slow[2].abs() > 3.5, "forward moves on z: {slow:?}");
    assert!(
        (slow[1] - 0.5).abs() < 1e-3,
        "supported on ground: {slow:?}"
    );

    // windowless 3D capture of the 60-tick forward result.
    let mut h = start("g07-layout-a-main");
    for step in 1..=STEPS {
        tick(&mut h, step as i32, 4, 0);
    }
    let (_, png, w, ht) =
        h.rt.capture(h.three, "plan1103-g07-layout-a")
            .unwrap_or_else(|| panic!("capture"));
    assert_eq!((w, ht), (800, 400), "windowless capture size");
    assert!(png.len() > 10_000, "windowless png bytes {}", png.len());
    h.stop_play();

    // Frozen input: 60 neutral ticks do not move the character at all.
    let mut h = start("g07-layout-a-main");
    let p0 = actor(&h, 3);
    for step in 1..=STEPS {
        tick(&mut h, step as i32, 0, 0);
    }
    assert_eq!(actor(&h, 3), p0, "frozen input still");
    h.stop_play();

    let fast = run_forward("g07-layout-a-main-fast", 3, STEPS);
    assert!(
        fast[2].abs() > slow[2].abs() * 1.2,
        "speed 4->5 sensitive: slow_z={} fast_z={}",
        slow[2],
        fast[2]
    );
}

#[test]
fn p1103_g07_a_diagonal_wall_a2r() {
    let mut h = start("g07-layout-a-main");
    let p0 = actor(&h, 3);
    tick(&mut h, 1, 4, 0); // forward only
    let axis = actor(&h, 3);
    let axis_len = (axis[2] - p0[2]).abs();
    tick(&mut h, 2, 0, 0);
    let d0 = actor(&h, 3);
    tick(&mut h, 3, 6, 0); // right + forward
    let d = actor(&h, 3);
    let diag_len = ((d[0] - d0[0]).powi(2) + (d[2] - d0[2]).powi(2)).sqrt();
    assert!(
        (diag_len - axis_len).abs() < 1e-3 && diag_len > 0.0,
        "diagonal normalized: axis {axis_len}, diag {diag_len}"
    );
    // Negative: simultaneous right+forward stays normalized on a fresh sample.
    tick(&mut h, 4, 0, 0);
    let n0 = actor(&h, 3);
    tick(&mut h, 5, 6, 0);
    let n = actor(&h, 3);
    let two_len = ((n[0] - n0[0]).powi(2) + (n[2] - n0[2]).powi(2)).sqrt();
    assert!(
        (two_len - axis_len).abs() < 1e-3,
        "simultaneous keys normalized: {two_len} vs axis {axis_len}"
    );
    h.stop_play();

    // +x wall contact envelope: inner face 5.9 - half width 0.4 - clearance.
    let mut h = start("g07-layout-a-main");
    for step in 1..=200 {
        tick(&mut h, step, 2, 0); // right (action 1)
    }
    let x = actor(&h, 3)[0];
    assert!((x - 5.498).abs() < 0.02, "x after wall push {x}");
    h.stop_play();
}

#[test]
fn p1103_g07_a_jump_lifecycle_a2r() {
    let mut h = start("g07-layout-a-main");
    // One neutral tick establishes support, then a fresh jump edge.
    tick(&mut h, 1, 0, 0);
    h.play.as_mut().unwrap().resume().expect("resume");
    h.play.as_mut().unwrap().char_key(4, true, false);
    h.play
        .as_mut()
        .unwrap()
        .dispatch(Action::default())
        .expect("dispatch");
    h.pause_play("");
    settle(&mut h);
    let mut apex = 0.0f32;
    for step in 3..=62 {
        tick(&mut h, step, 0, 0);
        apex = apex.max(actor(&h, 3)[1]);
    }
    let landed = actor(&h, 3);
    assert!(apex > 1.5, "jump apex {apex}");
    assert!((landed[1] - 0.5).abs() < 0.01, "landed y {}", landed[1]);
    h.stop_play();
}

#[test]
fn p1103_g07_a_lifecycle_a2r() {
    // 20 fresh Run/Stop cycles (no lifecycle drift).
    fresh_cycles("g07-layout-a-main", 3, [0.0, 0.5, 0.0], 20);
}

#[test]
fn p1103_g07_b_pit_a2r() {
    let scene = std::fs::read_to_string(dir("g07-layout-b-main").join("scene.agscene")).unwrap();
    let doc = Document::decode(scene.as_bytes()).expect("layout-b scene");
    assert_eq!(doc.objects.len(), 4, "layout-b pit has one extra solid");

    let slow = run_forward("g07-layout-b-main", 4, STEPS);
    assert!(slow[1] < -3.0, "slow falls into pit: {slow:?}");
    let fast = run_forward("g07-layout-b-main-fast", 4, STEPS);
    assert!(fast[1] < -3.0, "fast falls into pit: {fast:?}");
    assert!(
        fast[2].abs() > slow[2].abs(),
        "fast twin travels farther: slow_z={} fast_z={}",
        slow[2],
        fast[2]
    );

    // The same source on layout-a kept y=0.5 (divergence is geometry-driven).
    let a = run_forward("g07-layout-a-main", 3, STEPS);
    assert!((a[1] - 0.5).abs() < 1e-3, "layout-a stays supported: {a:?}");
    let _ = DT;
}

#[test]
fn p1103_g07_b_lifecycle_a2r() {
    fresh_cycles("g07-layout-b-main", 4, [0.0, 0.5, 0.0], 20);
}
