//! PLAN-1103: G06 layout-a character/1 full interaction through the A2R world.
//!
//! Replays the original `B06-*` receipt oracles on the real Play host: fall,
//! 30-tick walk, jump edge on tick 31, right-held flight, release/stop.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use autographics_auto_driver::authoring::{
    document::Document, host::Host, play::Action, storage::Storage,
};

const DT: f32 = 1.0 / 60.0;
const SUPPORT: f32 = 0.502;

fn settle(h: &mut Host) {
    let end = Instant::now() + Duration::from_secs(31);
    while h.play.as_ref().map(|p| p.pending()).unwrap_or(false) {
        assert!(Instant::now() < end, "settle deadline");
        h.frame(None).expect("frame");
    }
}

fn start(scene: &str, modules: &str) -> Host {
    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    let scene = PathBuf::from(scene);
    let modules = PathBuf::from(modules);
    let (doc, assets, code, _) =
        Storage::load_project(&scene, &Default::default()).unwrap_or_else(|e| panic!("load: {e}"));
    let mut h = Host::with_project(doc, assets, code).expect("host");
    h.select_ac_play_modules(modules).expect("A2R modules");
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

/// Resume, feed, dispatch, Pause: one logical tick on a fresh sampler.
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

/// Independent discrete f32 oracle from the frozen receipt: fall from y=1,
/// right walk at speed 4, jump edge on tick 31, right held through the flight.
fn oracle() -> Vec<[f32; 3]> {
    let mut out = Vec::new();
    let (mut x, mut y, mut vy) = (0.0f32, 1.0f32, 0.0f32);
    for _ in 1..=30 {
        vy -= 20.0 * DT;
        y += vy * DT;
        if y <= SUPPORT {
            y = SUPPORT;
            vy = 0.0;
        }
        x += 4.0 * DT;
        out.push([x, y, 0.0]);
    }
    vy = 8.0 - 20.0 * DT;
    y += vy * DT;
    x += 4.0 * DT;
    out.push([x, y, 0.0]);
    while vy != 0.0 || y > SUPPORT {
        vy -= 20.0 * DT;
        let ny = y + vy * DT;
        if ny <= SUPPORT {
            y = SUPPORT;
            vy = 0.0;
        } else {
            y = ny;
        }
        x += 4.0 * DT;
        out.push([x, y, 0.0]);
    }
    for _ in 0..10 {
        out.push([x, y, 0.0]);
    }
    for _ in 0..3 {
        out.push([x, y, 0.0]);
    }
    out
}

#[test]
fn p1103_g06_layout_a_full_interaction_a2r() {
    let mut h = start(
        "D:/autostack/plan-artifacts/plan-1103/dyn/g06-layout-a-main/scene.agscene",
        "D:/autostack/plan-artifacts/plan-1103/dyn/g06-layout-a-main/modules",
    );
    let spawn = actor(&h);
    assert_eq!(spawn, [0.0, 1.0, 0.0], "declared spawn");
    let sim = oracle();

    let flight_end = 31 + (sim.len() as i32 - 31 - 13);
    let mut max_err = 0.0f32;
    let mut best = SUPPORT;
    for (i, want) in sim.iter().enumerate() {
        let step = i as i32 + 1;
        let (held, pressed) = if step <= 30 {
            (2, 0)
        } else if step == 31 {
            (2, 4)
        } else if step <= flight_end {
            (2, 0)
        } else if step <= sim.len() as i32 - 3 {
            (0, 0)
        } else {
            (4, 0)
        };
        tick(&mut h, step, held, pressed);
        let got = actor(&h);
        max_err = max_err.max((got[0] - want[0]).abs().max((got[1] - want[1]).abs()));
        best = best.max(got[1]);
    }
    assert!(max_err < 1e-3, "full-interaction max err {max_err}");
    let moved = sim[29][0];
    assert!(
        moved > 0.5 && moved < 4.0 && (moved - 30.0 * 4.0 * DT).abs() < 1e-3,
        "held-move displacement {moved}"
    );
    let rise = best - SUPPORT;
    assert!(
        rise <= 1.6 + 1e-3 && rise >= 1.6 - 8.0 * DT - 1e-3,
        "apex rise {rise}"
    );
    let dy = sim[30][1] - sim[29][1];
    assert!((dy - 7.6667 * DT).abs() < 1e-3, "vy(31) * dt advance {dy}");
    let rest = actor(&h);
    assert!(
        (rest[0] - sim.last().unwrap()[0]).abs() < 1e-3,
        "released frozen x"
    );
    assert!((rest[1] - SUPPORT).abs() < 1e-3, "released frozen y");
    let doc_before = format!("{:?}", h.editor.document.document_id);
    h.stop_play();
    h.frame(None).expect("stop frame");
    assert_eq!(
        format!("{:?}", h.editor.document.document_id),
        doc_before,
        "stop restore"
    );

    // Lifecycle: 20 more fresh runs (21 total) start at the declared spawn.
    for cycle in 0..20 {
        h.start_selected_play().expect("fresh");
        h.pause_play("");
        settle(&mut h);
        assert_eq!(actor(&h), spawn, "fresh spawn cycle {cycle}");
        h.stop_play();
        h.frame(None).expect("stop frame");
    }
}

#[test]
fn p1103_g06_layout_a_fast_and_geometry_a2r() {
    // B06-09/B06-10: the speed-5 twin displaces 2.5 after 30 ticks and then
    // completes the jump flight without error.
    let mut h = start(
        "D:/autostack/plan-artifacts/plan-1103/dyn/g06-layout-a-fast/scene.agscene",
        "D:/autostack/plan-artifacts/plan-1103/dyn/g06-layout-a-fast/modules",
    );
    for step in 1..=30 {
        tick(&mut h, step, 2, 0);
        let x = actor(&h)[0];
        assert!(
            (x - step as f32 * 5.0 * DT).abs() < 1e-3,
            "fast tick {step}: {x}"
        );
    }
    let d_fast = actor(&h)[0];
    assert!((d_fast - 2.5).abs() < 1e-3, "fast displacement {d_fast}");
    let d4 = 30.0 * 4.0 * DT;
    assert!((d_fast - d4 - 30.0 * DT).abs() < 1e-4, "speed diff");
    assert!(d_fast - d4 > 0.05, "speed diff is observable");
    tick(&mut h, 31, 2, 4);
    for step in 32..=51 {
        tick(&mut h, step, 2, 0);
        assert!(h.play.as_ref().unwrap().error.is_none(), "fast tick {step}");
    }
    h.stop_play();

    // B06-07: the layouts are genuinely different geometry.
    let a = std::fs::read_to_string(
        "D:/autostack/plan-artifacts/plan-1103/dyn/g06-layout-a-main/scene.agscene",
    )
    .unwrap();
    let b = std::fs::read_to_string(
        "D:/autostack/plan-artifacts/plan-1103/dyn/g06-layout-b-main/scene.agscene",
    )
    .unwrap();
    let da = Document::decode(a.as_bytes()).expect("layout-a");
    let db = Document::decode(b.as_bytes()).expect("layout-b");
    assert_ne!(
        format!("{:?}", da.document_id),
        format!("{:?}", db.document_id)
    );
    let ground = |d: &Document| {
        d.objects
            .iter()
            .find(|o| o.name == "ground")
            .map(|o| (o.translation, o.scale))
            .expect("ground")
    };
    assert_ne!(ground(&da), ground(&db), "grounds differ");
    assert_eq!(da.objects.len(), 5, "layout-a has 5 objects");

    // Negative control: a tampered world source is refused at load.
    let dir = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g06-tampered");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    let src = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/dyn/g06-layout-a-main");
    std::fs::copy(src.join("scene.agscene"), dir.join("scene.agscene")).unwrap();
    let scene = std::fs::read_to_string(dir.join("scene.agscene")).unwrap();
    let sha = scene
        .split("\"sha256\": \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .unwrap()
        .to_string();
    let world = std::fs::read_to_string(src.join("world.at")).unwrap();
    let dep = dir.join("scripts").join(format!("{sha}.at"));
    std::fs::write(&dep, &world).unwrap();
    assert!(Storage::load_project(&dir.join("scene.agscene"), &Default::default()).is_ok());
    std::fs::write(
        &dep,
        world.replacen("var r_speed=4.0", "var r_speed=5.0", 1),
    )
    .unwrap();
    assert!(Storage::load_project(&dir.join("scene.agscene"), &Default::default()).is_err());
}
