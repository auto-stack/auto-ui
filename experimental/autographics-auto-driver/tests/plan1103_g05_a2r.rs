//! PLAN-1103: the G05/2d `segment` product runs through the **A2R**
//! generated world in the real Play host (GPU offscreen frames), with the
//! original query/display semantics.
//!
//! The world cdylib is prepared by the explicit build lane:
//! `AUTO_UI_PLAY_A2R=1 autographics-authoring --ac-play-build ...`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use autographics_auto_driver::authoring::{
    host::Host,
    play::Action,
    storage::Storage,
};

fn paths() -> (PathBuf, PathBuf) {
    let root = std::env::var_os("AGE_EXAMPLES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/age-examples"));
    (
        PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g05-product/segment/scene.agscene"),
        std::env::var_os("PLAN1103_G05_MODULES")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g05-play")),
    )
}

fn settle(h: &mut Host) -> Result<(), String> {
    let end = Instant::now() + Duration::from_secs(30);
    while h.play.as_ref().ok_or("missing Play")?.pending() {
        if Instant::now() >= end {
            return Err("play initialization deadline".into());
        }
        h.frame(None)?;
    }
    Ok(())
}

fn object(h: &Host, id: u64) -> [f32; 3] {
    h.play
        .as_ref()
        .and_then(|p| p.last.as_ref())
        .expect("published frame")
        .objects
        .iter()
        .find(|o| o.id == id)
        .expect("object")
        .translation
}

#[test]
fn g05_segment_runs_through_a2r_world_with_original_display_semantics() {
    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    let (scene, modules) = paths();
    let (doc, assets, code, _) = Storage::load_project(&scene, &Default::default())
        .unwrap_or_else(|e| panic!("project loads: {e}"));
    let mut host = Host::with_project(doc, assets, code).expect("host");
    host.select_ac_play_modules(modules).expect("A2R modules");
    host.start_selected_play().expect("A2R run starts");
    settle(&mut host).expect("settle");

    // One neutral tick establishes the first display rows.
    host.play
        .as_mut()
        .expect("play")
        .dispatch(Action {
            space: 2,
            x: 0,
            y: 0,
            toggle: false,
        })
        .expect("start tick");
    settle(&mut host).expect("settle");

    // Start pose from the G05/2d acceptance receipt: runner -40, target left
    // face -20, reach 20 -> entry t=1.0; marker (-90, 60), point (-170, 95).
    let marker = object(&host, 4);
    assert!((marker[0] + 90.0).abs() < 1e-3, "marker x {marker:?}");
    assert!((marker[1] - 60.0).abs() < 1e-3, "marker y {marker:?}");
    let point = object(&host, 6);
    assert!((point[0] + 170.0).abs() < 1e-3, "point x {point:?}");
    assert!((point[1] - 95.0).abs() < 1e-3, "point y {point:?}");

    // 120 right-walk ticks through the real Play queue.
    for _ in 0..120 {
        host.play
            .as_mut()
            .expect("play")
            .dispatch(Action {
                space: 2,
                x: 1,
                y: 0,
                toggle: false,
            })
            .expect("dispatch");
        settle(&mut host).expect("settle");
    }
    let runner = object(&host, 2);
    assert!(runner[0] > 20.0, "runner walked right: {runner:?}");
    let marker = object(&host, 4);
    let point = object(&host, 6);
    println!("final runner {runner:?} marker {marker:?} point {point:?}");
    assert!(
        marker[0] < 20.0 && point[0] < 20.0,
        "display rows follow the moving query: marker {marker:?} point {point:?}"
    );
}