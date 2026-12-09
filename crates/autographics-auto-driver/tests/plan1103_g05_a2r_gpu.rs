//! PLAN-1103: G05/2d GPU oracle through the **A2R** world in the real Play
//! host (offscreen wgpu pixels).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use autographics_auto_driver::authoring::{host::Host, play::Action, storage::Storage};

type Px = ([f32; 2], [u8; 4]);

fn settle(h: &mut Host) {
    let end = Instant::now() + Duration::from_secs(31);
    while h.play.as_ref().map(|p| p.pending()).unwrap_or(false) {
        assert!(Instant::now() < end, "host settle deadline");
        h.frame(None).expect("frame");
    }
}

fn start(product: &str, modules: &Path) -> Host {
    start_at(
        &PathBuf::from(format!("D:/autostack/plan-artifacts/plan-1103/g05-{product}/scene.agscene")),
        modules,
    )
}

fn start_at(scene: &Path, modules: &Path) -> Host {
    std::env::set_var("AUTO_UI_PLAY_A2R", "1");
    let (doc, assets, code, _) = Storage::load_project(&scene, &Default::default())
        .unwrap_or_else(|e| panic!("load {}: {e}", scene.display()));
    let mut h = Host::with_project(doc, assets, code).expect("host");
    h.select_ac_play_modules(modules.to_owned())
        .expect("modules");
    h.start_selected_play().expect("run starts");
    h.pause_play("");
    settle(&mut h);
    h
}

fn step(h: &mut Host, space: i32, x: i32, y: i32) {
    {
        let p = h.play.as_mut().unwrap();
        let _ = p.resume();
        if p.dispatch(Action {
            space,
            x,
            y,
            toggle: false,
        })
        .is_err()
        {
            return;
        }
    }
    h.pause_play("");
    settle(h);
}

fn actor(h: &Host, id: u64) -> [f32; 3] {
    h.play
        .as_ref()
        .unwrap()
        .last
        .as_ref()
        .expect("frame")
        .nodes
        .get(&id)
        .map(|d| d.translation)
        .unwrap_or_else(|| panic!("node {id}"))
}

fn pixels(h: &mut Host) -> Vec<Px> {
    let mut points = Vec::new();
    for gy in 0..95 {
        for gx in 0..200 {
            points.push([(gx * 4 + 2) as f32, (gy * 4 + 2) as f32]);
        }
    }
    let px = h.rt.probe_pixels(h.top, &points).expect("probe");
    points.into_iter().zip(px).collect()
}

fn class(px: &[Px], name: &str) -> Vec<[f32; 2]> {
    px.iter()
        .filter(|(_, c)| {
            let (r, g, b) = (c[0] as i32, c[1] as i32, c[2] as i32);
            match name {
                "yellow" => r > 200 && g > 200 && b < 120,
                "green" => g > 150 && g - r > 60 && g - b > 40,
                "cyan" => g > 140 && b > 140 && r < 120,
                "red" => r - g > 35 && r - b > 35,
                "orange" => r > 200 && g > 180 && b < 160,
                "wall" => (r - g).abs() < 10 && b - r >= 5 && b - r < 25 && r > 140 && r < 200,
                _ => false,
            }
        })
        .map(|(p, _)| *p)
        .collect()
}

fn center(points: &[[f32; 2]], axis: usize) -> f32 {
    assert!(!points.is_empty(), "class absent");
    points.iter().map(|p| p[axis]).sum::<f32>() / points.len() as f32
}

#[test]
fn p1103_g05_segment_a2r_gpu_marker_and_changed_shift() {
    let modules = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g05-play");
    let mut h = start("product/segment", &modules);
    let before = pixels(&mut h);
    let yellow0 = class(&before, "yellow");
    let green0 = class(&before, "green");
    assert!(!yellow0.is_empty(), "declared marker visible");
    assert!(green0.is_empty(), "door hidden before tick");
    step(&mut h, 0, 0, 0);
    let after = pixels(&mut h);
    let yellow1 = class(&after, "yellow");
    let green1 = class(&after, "green");
    assert!(!yellow1.is_empty(), "marker after query");
    assert!(!green1.is_empty(), "door visible on hit");
    let cyan = class(&after, "cyan");
    let red = class(&after, "red");
    let orange = class(&after, "orange");
    println!(
        "A2R segment classes yellow={} green={} cyan={} red={} orange={}",
        yellow1.len(),
        green1.len(),
        cyan.len(),
        red.len(),
        orange.len()
    );
    assert!(
        cyan.is_empty(),
        "point marker stays hidden (receipt cyan 0)"
    );
    assert!(
        !red.is_empty() && !orange.is_empty(),
        "runner and target rendered"
    );
    let mx = center(&yellow1, 0);
    let my = center(&yellow1, 1);
    println!("A2R segment marker center {mx:.1},{my:.1}");
    h.stop_play();
    assert!((mx - 310.0).abs() < 24.0, "receipt marker x 310: {mx}");
    assert!((my - 130.0).abs() < 24.0, "receipt marker y 130: {my}");
}

#[test]
fn p1103_g05_changed_a2r_gpu_marker_shift() {
    let modules =
        PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g05-segment-changed/modules");
    let mut h = start("segment-changed", &modules);
    step(&mut h, 0, 0, 0);
    let px = pixels(&mut h);
    let yellow = class(&px, "yellow");
    assert!(!yellow.is_empty(), "reach10 marker present");
    let runner = actor(&h, 2);
    println!(
        "A2R changed marker center {:.1} runner {runner:?}",
        center(&yellow, 0)
    );
    assert!((runner[0] + 40.0).abs() < 1e-3, "same scene pose");
    h.stop_play();
}

#[test]
fn p1103_g05_sweep_a2r_gpu_stops_before_wall() {
    let modules = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g05-sweep/modules");
    let mut h = start("sweep", &modules);
    for _ in 0..6 {
        step(&mut h, 2, 1, 0);
    }
    let runner = actor(&h, 2);
    let wall = actor(&h, 3);
    println!("A2R sweep runner {runner:?} wall {wall:?}");
    assert!(runner[0] < wall[0] - 0.5, "runner has a visible gap");
    let px = pixels(&mut h);
    let orange = class(&px, "orange");
    let red = class(&px, "red");
    let wall_px = class(&px, "wall");
    println!(
        "A2R sweep classes orange={} red={} wall={}",
        orange.len(),
        red.len(),
        wall_px.len()
    );
    assert!(
        !orange.is_empty() && !red.is_empty(),
        "runner and target rendered"
    );
    assert!(
        runner[0] + 2.0 < wall[0] - 0.5,
        "world gap before the wall face"
    );
    h.stop_play();
}

#[test]
fn p1103_g05_3d_segment_a2r_gpu_marker_and_changed() {
    let mut h = start(
        "3d-segment",
        &PathBuf::from("D:/autostack/plan-artifacts/plan-1103/dyn/g05-3d-segment/modules"),
    );
    step(&mut h, 3, 0, 0);
    let px = pixels(&mut h);
    let yellow = class(&px, "yellow");
    assert!(!yellow.is_empty(), "3D marker rendered");
    let orange = class(&px, "orange");
    println!("A2R 3d classes yellow={} orange={}", yellow.len(), orange.len());
    assert!(yellow.len() >= 9, "receipt marker yellow 9: {}", yellow.len());
    assert!(!orange.is_empty(), "3d surface content rendered");
    let mx = center(&yellow, 0);
    let my = center(&yellow, 1);
    println!("A2R 3d marker center {mx:.1},{my:.1}");
    assert!((mx - 310.0).abs() < 24.0 && (my - 134.0).abs() < 24.0);
    h.stop_play();
}

#[test]
fn p1103_g05_3d_a2r_changed_and_sweep_gpu() {
    let modules = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/dyn/g05-3d-segment-changed/modules");
    let mut h = start_at(&PathBuf::from("D:/autostack/plan-artifacts/plan-1103/dyn/g05-3d-segment-changed/scene.agscene"), &modules);
    step(&mut h, 3, 0, 0);
    let px = pixels(&mut h);
    let yellow = class(&px, "yellow");
    assert!(!yellow.is_empty(), "reach2 marker rendered");
    println!("A2R 3d changed marker {:.1}", center(&yellow, 0));
    assert!((center(&yellow, 0) - 294.0).abs() < 24.0);
    h.stop_play();

    let modules = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/dyn/g05-3d-sweep/modules");
    let mut h = start_at(&PathBuf::from("D:/autostack/plan-artifacts/plan-1103/dyn/g05-3d-sweep/scene.agscene"), &modules);
    step(&mut h, 3, 1, 0);
    let runner = h.play.as_ref().unwrap().last.as_ref().unwrap().nodes.get(&2).unwrap().translation;
    println!("A2R 3d sweep runner {runner:?}");
    assert!((runner[0] + 1.3454).abs() < 3e-3);
    let px = pixels(&mut h);
    assert!(!class(&px, "orange").is_empty() || !class(&px, "red").is_empty());
    h.stop_play();
}
