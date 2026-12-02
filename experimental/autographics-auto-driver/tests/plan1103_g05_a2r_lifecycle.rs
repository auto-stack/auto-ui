//! PLAN-1103: G05/2d A2R Play lifecycle, cold load and damaged-source control.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use autographics_auto_driver::authoring::{host::Host, play::Action, storage::Storage};

fn settle(h: &mut Host) {
    let end = Instant::now() + Duration::from_secs(31);
    while h.play.as_ref().map(|p| p.pending()).unwrap_or(false) {
        assert!(Instant::now() < end, "settle deadline");
        h.frame(None).expect("frame");
    }
}

fn product() -> PathBuf {
    PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g05-product/segment/scene.agscene")
}

fn start(scene: &PathBuf) -> Host {
    start_with(
        scene,
        &PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g05-play"),
    )
}

fn start_with(scene: &PathBuf, modules: &PathBuf) -> Host {
    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    let (doc, assets, code, _) =
        Storage::load_project(scene, &Default::default()).unwrap_or_else(|e| panic!("load: {e}"));
    let mut h = Host::with_project(doc, assets, code).expect("host");
    h.select_ac_play_modules(modules.clone()).expect("modules");
    h.start_selected_play().expect("start");
    h.pause_play("");
    settle(&mut h);
    h
}

fn runner(h: &Host) -> [f32; 3] {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .expect("frame")
        .nodes
        .get(&2)
        .expect("runner")
        .translation
}

fn door_visible(h: &Host) -> bool {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .expect("frame")
        .nodes
        .get(&5)
        .map(|d| d.visible)
        .unwrap_or(false)
}

fn one_step(h: &mut Host, x: i32) {
    {
        let p = h.play.as_mut().unwrap();
        let _ = p.resume();
        p.dispatch(Action {
            space: 2,
            x,
            y: 0,
            toggle: false,
        })
        .expect("dispatch");
    }
    h.pause_play("");
    settle(h);
}

#[test]
fn p1103_g05_a2r_render_settle_step_pause_and_fresh_rounds() {
    let mut h = start(&product());
    // Render-only settle: the world has not advanced, so the declared marker
    // row is visible and the door is hidden.
    let rest = runner(&h);
    assert!((rest[0] + 40.0).abs() < 1e-3, "declared runner {rest:?}");
    assert!(!door_visible(&h), "door hidden before a tick");

    one_step(&mut h, 1);
    let after = runner(&h);
    assert!(
        (after[0] + 39.0).abs() < 1e-3,
        "one Step advances exactly one tick: {after:?}"
    );
    assert!(door_visible(&h), "door visible after the query");
    let first = h
        .play
        .as_ref()
        .unwrap()
        .reports
        .front()
        .map(|r| r.elapsed_us)
        .unwrap_or(0);
    let steady_max = h
        .play
        .as_ref()
        .unwrap()
        .reports
        .iter()
        .skip(1)
        .map(|r| r.elapsed_us)
        .max()
        .unwrap_or(0);
    println!("A2R host ticks: first {first}us, steady max {steady_max}us");
    assert!(
        steady_max < 8000,
        "steady host tick cap (max {steady_max}us)"
    );

    // Paused frames advance nothing.
    for _ in 0..5 {
        h.frame(None).expect("paused frame");
    }
    assert!(
        (runner(&h)[0] - after[0]).abs() < 1e-6,
        "paused frames do nothing"
    );

    // 20 fresh runs: each starts at the declared pose with the door hidden.
    for _ in 0..20 {
        h.stop_play();
        h.start_selected_play().expect("fresh start");
        h.pause_play("");
        settle(&mut h);
        assert!((runner(&h)[0] + 40.0).abs() < 1e-3, "fresh runner");
        assert!(!door_visible(&h), "fresh door hidden");
        one_step(&mut h, 1);
        assert!(door_visible(&h), "fresh first tick opens the door");
    }
}

#[test]
fn p1103_g05_a2r_damaged_script_is_rejected_and_restore_runs() {
    let dir = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g05-damaged");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let scene_src = product();
    let root = scene_src.parent().unwrap();
    std::fs::copy(&scene_src, dir.join("scene.agscene")).unwrap();
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    let scene = std::fs::read_to_string(&scene_src).unwrap();
    let sha = scene
        .split("\"sha256\": \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .unwrap()
        .to_string();
    let world = std::fs::read_to_string(root.join("world.at")).unwrap();
    std::fs::write(dir.join("scripts").join(format!("{sha}.at")), &world).unwrap();
    assert!(Storage::load_project(&dir.join("scene.agscene"), &Default::default()).is_ok());

    let damaged = world.replacen("r_reach=20.0", "r_reach=21.0", 1);
    std::fs::write(dir.join("scripts").join(format!("{sha}.at")), damaged).unwrap();
    let rejected = Storage::load_project(&dir.join("scene.agscene"), &Default::default());
    assert!(rejected.is_err(), "damaged closure is rejected");

    std::fs::write(dir.join("scripts").join(format!("{sha}.at")), &world).unwrap();
    let restored = Storage::load_project(&dir.join("scene.agscene"), &Default::default());
    assert!(restored.is_ok(), "restore runs");
}

#[test]
fn p1103_g05_a2r_cold_module_copy_runs() {
    let cold = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g05-cold");
    let _ = std::fs::remove_dir_all(&cold);
    std::fs::create_dir_all(&cold).unwrap();
    for entry in std::fs::read_dir("D:/autostack/plan-artifacts/plan-1103/g05-play").unwrap() {
        let entry = entry.unwrap();
        if entry.path().is_file() {
            std::fs::copy(entry.path(), cold.join(entry.file_name())).unwrap();
        }
    }
    let mut h = start_with(&product(), &cold);
    assert!((runner(&h)[0] + 40.0).abs() < 1e-3);
    one_step(&mut h, 1);
    assert!((runner(&h)[0] + 39.0).abs() < 1e-3);
    assert!(door_visible(&h));
}

fn product3d() -> PathBuf {
    PathBuf::from("D:/autostack/plan-artifacts/plan-1103/dyn/g05-3d-segment/scene.agscene")
}

fn group(h: &Host) -> [f32; 3] {
    h.play.as_ref().unwrap().last.as_ref().expect("frame").nodes.get(&1).expect("group").translation
}

fn door3d(h: &Host) -> bool {
    h.play.as_ref().unwrap().last.as_ref().expect("frame").nodes.get(&4).map(|d| d.visible).unwrap_or(false)
}

#[test]
fn p1103_g05_3d_a2r_settle_step_pause_and_fresh() {
    let modules = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/dyn/g05-3d-segment/modules");
    let mut h = start_with(&product3d(), &modules);
    let rest = group(&h);
    assert!((rest[0] - 1.0).abs() < 1e-3, "declared group {rest:?}");
    assert!(!door3d(&h), "door hidden before tick");
    {
        let p = h.play.as_mut().unwrap();
        let _ = p.resume();
        p.dispatch(Action { space: 3, x: 1, y: 0, toggle: false }).expect("dispatch");
    }
    h.pause_play("");
    settle(&mut h);
    assert!((group(&h)[0] - 1.05).abs() < 1e-3, "one step 1.05: {:?}", group(&h));
    assert!(door3d(&h), "door opens on the hit");
    let steady = h.play.as_ref().unwrap().reports.iter().skip(1).map(|r| r.elapsed_us).max().unwrap_or(0);
    println!("A2R 3d host steady max {steady}us");
    assert!(steady < 8000, "steady host cap");
    for _ in 0..5 { h.frame(None).expect("paused"); }
    assert!((group(&h)[0] - 1.05).abs() < 1e-6, "pause zero advance");
    for _ in 0..20 {
        h.stop_play();
        h.start_selected_play().expect("fresh");
        h.pause_play("");
        settle(&mut h);
        assert!((group(&h)[0] - 1.0).abs() < 1e-3, "fresh group 1");
        assert!(!door3d(&h), "fresh door hidden");
    }
}

#[test]
fn p1103_g05_3d_a2r_cold_and_damaged() {
    let modules = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/dyn/g05-3d-segment/modules");
    let cold = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g05-3d-cold");
    let _ = std::fs::remove_dir_all(&cold);
    std::fs::create_dir_all(&cold).unwrap();
    for entry in std::fs::read_dir(&modules).unwrap() {
        let entry = entry.unwrap();
        if entry.path().is_file() {
            std::fs::copy(entry.path(), cold.join(entry.file_name())).unwrap();
        }
    }
    let mut h = start_with(&product3d(), &cold);
    assert!((group(&h)[0] - 1.0).abs() < 1e-3);

    let dir = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g05-3d-damaged");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    let scene_src = product3d();
    let root = scene_src.parent().unwrap();
    std::fs::copy(&scene_src, dir.join("scene.agscene")).unwrap();
    std::fs::copy(
        root.join("assets/42c9da673fc67ccb0c65d4b337608834efd28a499f7e460866dcfc5ff2a0c671.glb"),
        dir.join("assets/42c9da673fc67ccb0c65d4b337608834efd28a499f7e460866dcfc5ff2a0c671.glb"),
    )
    .unwrap();
    let scene = std::fs::read_to_string(&scene_src).unwrap();
    let sha = scene.split("\"sha256\": \"").nth(1).and_then(|r| r.split('"').next()).unwrap().to_string();
    let world = std::fs::read_to_string(root.join("world.at")).unwrap();
    std::fs::write(dir.join("scripts").join(format!("{sha}.at")), &world).unwrap();
    assert!(Storage::load_project(&dir.join("scene.agscene"), &Default::default()).is_ok());
    let damaged = world.replacen("var r_reach=4.0", "var r_reach=5.0", 1);
    std::fs::write(dir.join("scripts").join(format!("{sha}.at")), damaged).unwrap();
    assert!(Storage::load_project(&dir.join("scene.agscene"), &Default::default()).is_err());
    std::fs::write(dir.join("scripts").join(format!("{sha}.at")), &world).unwrap();
    assert!(Storage::load_project(&dir.join("scene.agscene"), &Default::default()).is_ok());
}
