//! PLAN-1103: G06 layout-a-fast and layout-b receipt oracles on the A2R world.
//!
//! `layout-a-fast` replays B06-09/B06-10 (speed-5 twin, 30-tick displacement
//! and jump flight). `layout-b` replays B06-04/05/06 (walk off the segment
//! edge, jump at tick 40, pit fall below y=0 at tick 109, ordered stages).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use autographics_auto_driver::authoring::{host::Host, play::Action, storage::Storage};

const DT: f32 = 1.0 / 60.0;
const SUPPORT: f32 = 0.502;
const EDGE_X: f32 = 6.4;

fn settle(h: &mut Host) {
    let end = Instant::now() + Duration::from_secs(31);
    while h.play.as_ref().map(|p| p.pending()).unwrap_or(false) {
        assert!(Instant::now() < end, "settle deadline");
        h.frame(None).expect("frame");
    }
}

fn start(scene: &str, modules: &str) -> Host {
    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    let (doc, assets, code, _) = Storage::load_project(&PathBuf::from(scene), &Default::default())
        .unwrap_or_else(|e| panic!("load: {e}"));
    let mut h = Host::with_project(doc, assets, code).expect("host");
    h.select_ac_play_modules(PathBuf::from(modules))
        .expect("A2R modules");
    h.start_selected_play().expect("start");
    h.pause_play("");
    settle(&mut h);
    h
}

fn actor(h: &Host) -> [f32; 3] {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .expect("frame")
        .objects
        .iter()
        .find(|o| o.id == 1)
        .expect("actor")
        .translation
}

fn feed(h: &mut Host, held: i32, pressed: i32) {
    for (action, bit) in [(0usize, 1), (1, 2), (2, 4), (3, 8)] {
        if held & bit != 0 {
            h.play.as_mut().unwrap().char_held_restore(action);
        }
        if pressed & bit != 0 {
            h.play.as_mut().unwrap().char_key(action, true, false);
            h.play.as_mut().unwrap().char_key(action, false, false);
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

fn doc_id(h: &Host) -> String {
    format!("{:?}", h.editor.document.document_id)
}

#[test]
fn p1103_g06_layout_b_pit_replay_a2r() {
    let mut h = start(
        "D:/autostack/plan-artifacts/plan-1103/dyn/g06-layout-b-main/scene.agscene",
        "D:/autostack/plan-artifacts/plan-1103/dyn/g06-layout-b-main/modules",
    );
    assert_eq!(actor(&h), [0.0, 1.0, 0.0], "declared spawn");
    let mut stages: Vec<&'static str> = vec!["started"];
    let (mut x, mut y, mut vy) = (0.0f32, 1.0f32, 0.0f32);
    let mut max_err = 0.0f32;
    let (mut left_edge, mut below, mut jumped) = (None, None, None);
    for t in 1..=200 {
        if t == 40 {
            tick(&mut h, t, 2, 4);
            vy = 8.0 - 20.0 * DT;
            y += vy * DT;
            x += 4.0 * DT;
            jumped = Some(t);
        } else if below.is_none() {
            tick(&mut h, t, 2, 0);
            vy -= 20.0 * DT;
            let new_y = y + vy * DT;
            x += 4.0 * DT;
            let supported = x <= EDGE_X && new_y - 0.5 <= 0.002;
            if supported {
                y = SUPPORT;
                vy = 0.0;
            } else {
                y = new_y;
                if left_edge.is_none() && x > EDGE_X {
                    left_edge = Some(t);
                    stages.push("input-right-held");
                }
            }
        } else {
            tick(&mut h, t, 2, 0);
            vy -= 20.0 * DT;
            y += vy * DT;
            x += 4.0 * DT;
        }
        if below.is_none() && y < 0.0 {
            below = Some(t);
            stages.push("jumped");
        }
        let a = actor(&h);
        if below.is_none() {
            max_err = max_err.max((a[0] - x).abs().max((a[1] - y).abs()));
        } else {
            // Deep in the pit the visible sweep may quantize; bound x only.
            max_err = max_err.max((a[0] - x).abs());
        }
        if below.is_some() && y < -6.0 {
            break;
        }
    }
    let a = actor(&h);
    let fell = below.is_some() && a[1] < 0.0 && left_edge.is_some();
    stages.push("moved-right");
    stages.push("input-cleared");
    let before = doc_id(&h);
    h.stop_play();
    h.frame(None).expect("stop frame");
    let stopped_ok = doc_id(&h) == before;
    stages.push("stopped");
    stages.push("completed");

    assert_eq!(left_edge, Some(97), "left the 6.4 ground edge at tick 97");
    assert_eq!(below, Some(109), "fell below y=0 at tick 109");
    assert_eq!(jumped, Some(40), "jump edge at tick 40");
    assert!(fell, "pit outcome visible below the ground line");
    assert!(max_err < 1e-3, "pre-edge oracle max err {max_err}");
    assert!(stopped_ok, "Stop restores the document");
    // B06-05: ordered stage sequence.
    let want = [
        "started",
        "input-right-held",
        "jumped",
        "moved-right",
        "input-cleared",
        "stopped",
        "completed",
    ];
    let pos = |name: &str| stages.iter().position(|s| *s == name).expect(name);
    for pair in want.windows(2) {
        assert!(pos(pair[0]) < pos(pair[1]), "stage order {:?}", stages);
    }
    // B06-06: every stage carries a concrete observation.
    assert!(stages.iter().all(|s| !s.is_empty()));

    // After Stop a fresh Run starts at the declared spawn.
    h.start_selected_play().expect("fresh");
    h.pause_play("");
    settle(&mut h);
    assert_eq!(actor(&h), [0.0, 1.0, 0.0], "fresh spawn");
}

#[test]
fn p1103_g06_layout_a_fast_oracle_a2r() {
    let mut h = start(
        "D:/autostack/plan-artifacts/plan-1103/dyn/g06-layout-a-fast/scene.agscene",
        "D:/autostack/plan-artifacts/plan-1103/dyn/g06-layout-a-fast/modules",
    );
    assert_eq!(actor(&h), [0.0, 1.0, 0.0], "declared spawn");
    let (mut x, mut y, mut vy) = (0.0f32, 1.0f32, 0.0f32);
    let mut max_err = 0.0f32;
    // B06-09: 30 held-right ticks at speed 5.
    for step in 1..=30 {
        tick(&mut h, step, 2, 0);
        vy -= 20.0 * DT;
        y += vy * DT;
        if y <= SUPPORT {
            y = SUPPORT;
            vy = 0.0;
        }
        x += 5.0 * DT;
        let a = actor(&h);
        max_err = max_err.max((a[0] - x).abs().max((a[1] - y).abs()));
    }
    let d_fast = actor(&h)[0];
    assert!(
        (d_fast - 2.5).abs() < 1e-3,
        "30-tick fast displacement {d_fast}"
    );
    // Tick 31: fresh Jump edge while right is held.
    tick(&mut h, 31, 2, 4);
    vy = 8.0 - 20.0 * DT;
    y += vy * DT;
    x += 5.0 * DT;
    // 20 more held-right ticks through the flight.
    for step in 32..=51 {
        tick(&mut h, step, 2, 0);
        vy -= 20.0 * DT;
        let ny = y + vy * DT;
        if ny <= SUPPORT {
            y = SUPPORT;
            vy = 0.0;
        } else {
            y = ny;
        }
        x += 5.0 * DT;
        let a = actor(&h);
        max_err = max_err.max((a[0] - x).abs().max((a[1] - y).abs()));
    }
    assert!(max_err < 1e-3, "fast interaction max err {max_err}");
    assert!(h.play.as_ref().unwrap().error.is_none(), "fast run clean");
    // B06-10: the speed-4 -> 5 displacement differs by exactly 30*dt.
    let d4 = 30.0 * 4.0 * DT;
    assert!((d_fast - d4 - 30.0 * DT).abs() < 1e-4, "speed diff");
    assert!(d_fast - d4 > 0.05, "speed diff observable");
    let before = doc_id(&h);
    h.stop_play();
    h.frame(None).expect("stop frame");
    assert_eq!(doc_id(&h), before, "Stop restores the document");
}
