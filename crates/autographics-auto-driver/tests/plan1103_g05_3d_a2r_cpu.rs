//! PLAN-1103: G05/3d `segment` CPU oracle replay through the A2R world.

use std::path::PathBuf;

use ace_native::acmod::generated_world::{Frame, ScalarKind};
use agp::assets::load_glb_bytes;
use autographics_auto_driver::authoring::{
    behavior::{Api, SourceSnapshot},
    document::{Dimension, Document},
    hierarchy,
    play::{a2r_world::Arg, Play},
    spatial::Descriptor,
};

const DT: f32 = 1.0 / 60.0;
const GLB: &[u8] =
    include_bytes!("../../autographics-node2d-pilot/generated-queries3d/q3-seg/assets/42c9da673fc67ccb0c65d4b337608834efd28a499f7e460866dcfc5ff2a0c671.glb");

fn extra_frames() -> Vec<(&'static str, Frame)> {
    let f = |args: &'static [ScalarKind], result: Option<ScalarKind>| Frame::Scalar { args, result };
    vec![
        ("probe_credit", Frame::Read(0)),
        ("probe_fault", Frame::Read(0)),
        ("ag_local", f(&[ScalarKind::Int, ScalarKind::Int], Some(ScalarKind::Float))),
        ("ag_world", f(&[ScalarKind::Int, ScalarKind::Int], Some(ScalarKind::Float))),
        ("ag_visible", f(&[ScalarKind::Int], Some(ScalarKind::Int))),
    ]
}

fn descriptor_for(scene_text: &str) -> Descriptor {
    let doc = Document::decode(scene_text.as_bytes()).expect("decode");
    let model = load_glb_bytes(GLB).expect("glb");
    Descriptor::build(&doc, |_| Some(&model)).expect("descriptor")
}

fn open_world(product: &str, tag: &str) -> (autographics_auto_driver::authoring::play::a2r_world::A2rWorld, String) {
    open_world_api(product, tag, Api::SegmentV3)
}

fn open_world_api(product: &str, tag: &str, api: Api) -> (autographics_auto_driver::authoring::play::a2r_world::A2rWorld, String) {
    let root = std::env::var_os("AGE_EXAMPLES").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/age-examples"));
    let base = root.join(format!("examples/g05-queries/g05-3d/generated/{product}"));
    let scene = std::fs::read_to_string(base.join("scene.agscene")).expect("scene");
    let world = std::fs::read_to_string(base.join("world.at")).expect("world");
    let mut snap = SourceSnapshot::from_bytes_for(&base.join("world.at"), world.into_bytes(), api)
        .expect("admission");
    snap.source.push_str("\nfn probe_credit() int {return _ag_spatial_calls}\n");
    snap.source.push_str("
fn probe_fault() int {return _ag_error}
");
    let out = PathBuf::from(format!("D:/autostack/plan-artifacts/plan-1103/g05-3d-{tag}"));
    let _ = std::fs::remove_dir_all(&out);
    Play::prebuild_a2r_with(&snap, &out, &extra_frames()).expect("build");
    let w = Play::open_a2r_with(&snap, &out, &extra_frames()).expect("open");
    (w, scene)
}

fn call(w: &mut autographics_auto_driver::authoring::play::a2r_world::A2rWorld, name: &str, args: &[Arg]) {
    w.invoke(name, args).expect("invoke");
}
fn int(w: &mut autographics_auto_driver::authoring::play::a2r_world::A2rWorld, name: &str, args: &[Arg]) -> i32 {
    w.invoke(name, args).expect("invoke").and_then(|v| match v { Arg::Int(v) => Some(v), _ => None }).expect("int")
}
fn float(w: &mut autographics_auto_driver::authoring::play::a2r_world::A2rWorld, name: &str, args: &[Arg]) -> f32 {
    w.invoke(name, args).expect("invoke").and_then(|v| match v { Arg::Float(v) => Some(v), _ => None }).expect("float")
}

fn open_source(world: &str, scene: &str, tag: &str) -> autographics_auto_driver::authoring::play::a2r_world::A2rWorld {
    open_source_api(world, scene, tag, Api::SegmentV3)
}

fn open_source_api(world: &str, scene: &str, tag: &str, api: Api) -> autographics_auto_driver::authoring::play::a2r_world::A2rWorld {
    let dir = PathBuf::from(format!("D:/autostack/plan-artifacts/plan-1103/g05-3d-src-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    let sha = scene.split("\"sha256\": \"").nth(1).and_then(|r| r.split('"').next()).unwrap().to_string();
    std::fs::write(dir.join("scene.agscene"), scene).unwrap();
    std::fs::write(dir.join("scripts").join(format!("{sha}.at")), world).unwrap();
    let mut snap = SourceSnapshot::from_bytes_for(&dir.join("world.at"), world.as_bytes().to_vec(), api).expect("admission");
    snap.source.push_str("\nfn probe_credit() int {return _ag_spatial_calls}\n");
    snap.source.push_str("
fn probe_fault() int {return _ag_error}
");
    let out = PathBuf::from(format!("D:/autostack/plan-artifacts/plan-1103/g05-3d-src-mod-{tag}"));
    let _ = std::fs::remove_dir_all(&out);
    Play::prebuild_a2r_with(&snap, &out, &extra_frames()).expect("build");
    Play::open_a2r_with(&snap, &out, &extra_frames()).expect("open")
}


fn open_scene(scene: &str, world: &str, tag: &str) -> autographics_auto_driver::authoring::play::a2r_world::A2rWorld {
    let dir = PathBuf::from(format!("D:/autostack/plan-artifacts/plan-1103/g05-3d-scene-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    let sha = scene.split("\"sha256\": \"").nth(1).and_then(|r| r.split('"').next()).unwrap().to_string();
    std::fs::write(dir.join("scene.agscene"), scene).unwrap();
    std::fs::write(dir.join("scripts").join(format!("{sha}.at")), world).unwrap();
    let mut snap = SourceSnapshot::from_bytes_for(&dir.join("world.at"), world.as_bytes().to_vec(), Api::SweepV4).expect("admission");
    snap.source.push_str("\nfn probe_credit() int {return _ag_spatial_calls}\n");
    snap.source.push_str("\nfn probe_fault() int {return _ag_error}\n");
    let out = PathBuf::from(format!("D:/autostack/plan-artifacts/plan-1103/g05-3d-scene-mod-{tag}"));
    let _ = std::fs::remove_dir_all(&out);
    Play::prebuild_a2r_with(&snap, &out, &extra_frames()).expect("build");
    Play::open_a2r_with(&snap, &out, &extra_frames()).expect("open")
}

fn seed(w: &mut autographics_auto_driver::authoring::play::a2r_world::A2rWorld, scene: &str, run: i32) {
    let doc = Document::decode(scene.as_bytes()).expect("decode");
    let order = hierarchy::ordered(&doc).expect("ordered");
    let desc = descriptor_for(scene);
    let boxes = desc.rows();
    call(w, "main", &[]);
    call(w, "_ag_reset", &[Arg::Int(run), Arg::Int(-1), Arg::Int(-1)]);
    call(w, "_ag_spatial_reset", &[Arg::Int(order.len() as i32)]);
    let by_id: std::collections::BTreeMap<u64, _> = order.iter().map(|n| (n.id, n)).collect();
    for (pos, node) in order.iter().enumerate() {
        let parent = node.parent.and_then(|p| by_id.get(&p).copied())
            .and_then(|p| order.iter().position(|n| n.id == p.id)).map(|i| i as i32).unwrap_or(-1);
        call(w, "_ag_identity", &[Arg::Int(pos as i32 + 1), Arg::Int(node.kind), Arg::Int(node.dimension.code()), Arg::Int(parent)]);
        call(w, "_ag_visibility", &[Arg::Int(node.visible as i32)]);
        call(w, "_ag_bind_resource", &[Arg::Int(0)]);
        for v in [node.local[0], node.local[1], node.local[2], 1., 1., 1., 0., 0., 1., 1., 1., 0.] {
            call(w, "_ag_append_field", &[Arg::Float(v)]);
        }
        for (i, v) in boxes[pos].iter().enumerate() {
            call(w, "_ag_spatial_config", &[Arg::Int((pos * 7 + i) as i32), Arg::Float(*v)]);
        }
    }
    call(w, "_ag_start", &[]);
}

fn tick(w: &mut autographics_auto_driver::authoring::play::a2r_world::A2rWorld, step: i32) {
    if let Err(e) = w.invoke("_ag_tick", &[Arg::Int(step), Arg::Float(DT)]) {
        let fault = w.invoke("probe_fault", &[]).ok().flatten();
        panic!("tick {step}: {e} fault {fault:?}");
    }
}

fn action(w: &mut autographics_auto_driver::authoring::play::a2r_world::A2rWorld, space: i32, x: i32, y: i32) {
    call(w, "_ag_action", &[Arg::Int(space), Arg::Int(x), Arg::Int(y), Arg::Int(0)]);
}
#[derive(Clone, PartialEq, Debug)]
struct Row {
    ord: usize,
    dim: i32,
    kind: i32,
    visible: bool,
    world: [f32; 3],
    lo: [f32; 3],
    hi: [f32; 3],
}

fn oracle_cast3(
    rows: &[Row],
    ignore: i32,
    visible_only: bool,
    a: [f32; 3],
    b: [f32; 3],
) -> (i32, i32, f32, [f32; 3], [f32; 3]) {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let mut target: i32 = -1;
    let mut fraction: f32 = 2.0;
    for r in rows {
        if r.ord as i32 == ignore {
            continue;
        }
        if r.kind == 5 {
            continue;
        }
        if r.dim != 3 {
            continue;
        }
        if visible_only && !r.visible {
            continue;
        }
        let mut enter: f32 = 0.0;
        let mut leave: f32 = 1.0;
        let mut hit = true;
        for axis in 0..3 {
            if d[axis] == 0.0 {
                if a[axis] < r.lo[axis] || a[axis] > r.hi[axis] {
                    hit = false;
                    break;
                }
                continue;
            }
            let near = (r.lo[axis] - a[axis]) / d[axis];
            let far = (r.hi[axis] - a[axis]) / d[axis];
            if near > enter {
                enter = near;
            }
            if far < leave {
                leave = far;
            }
            if enter > leave {
                hit = false;
                break;
            }
        }
        if !hit || enter >= fraction {
            continue;
        }
        target = r.ord as i32;
        fraction = enter;
    }
    if target < 0 {
        return (0, -1, 1.0, b, [0.0; 3]);
    }
    let p = [
        a[0] + fraction * d[0],
        a[1] + fraction * d[1],
        a[2] + fraction * d[2],
    ];
    let r = &rows[target as usize];
    let sign = [if d[0] < 0.0 { 1.0 } else { -1.0 }; 3];
    let mut n = [0.0f32; 3];
    for axis in 0..3 {
        if a[axis] < r.lo[axis] || a[axis] > r.hi[axis] {
            n[axis] = sign[axis];
            break;
        }
    }
    (1, target, fraction, p, n)
}

/// The production rows for a product scene, world-derived (parent sum) with
/// the descriptor's local boxes added to the world translation (the VM adds
/// `world + box` at query time; the oracle precomputes the same sum).
fn rows_for(scene_text: &str) -> Vec<Row> {
    let doc = Document::decode(scene_text.as_bytes()).expect("decode");
    let order = hierarchy::ordered(&doc).expect("ordered");
    let desc = descriptor_for(scene_text);
    let boxes = desc.rows();
    let mut worlds: std::collections::BTreeMap<u64, [f32; 3]> = Default::default();
    let mut vis: std::collections::BTreeMap<u64, bool> = Default::default();
    let by_id: std::collections::BTreeMap<u64, &autographics_auto_driver::authoring::hierarchy::Node> =
        order.iter().map(|n| (n.id, n)).collect();
    for node in &order {
        let mut w = node.local;
        let mut v = node.visible;
        if let Some(p) = node.parent.and_then(|p| by_id.get(&p)) {
            let pw = worlds[&p.id];
            for i in 0..3 {
                w[i] += pw[i];
            }
            v &= vis[&p.id];
        }
        worlds.insert(node.id, w);
        vis.insert(node.id, v);
    }
    order
        .iter()
        .enumerate()
        .map(|(pos, node)| {
            let w = worlds[&node.id];
            let b = boxes[pos];
            Row {
                ord: pos,
                dim: if node.dimension == Dimension::Two {
                    2
                } else {
                    3
                },
                kind: node.kind,
                visible: vis[&node.id],
                world: w,
                lo: [w[0] + b[1], w[1] + b[2], w[2] + b[3]],
                hi: [w[0] + b[4], w[1] + b[5], w[2] + b[6]],
            }
        })
        .collect()
}

// ------------------------------------------------- real host/GPU leg ----

#[test]
fn p1103_g05_3d_segment_a2r_cpu_oracle() {
    let (mut w, scene) = open_world("segment", "cpu");
    let root = std::env::var_os("AGE_EXAMPLES").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/age-examples"))
        .join("examples/g05-queries/g05-3d/generated");
    let world_bytes = std::fs::read(root.join("segment/world.at")).unwrap();
    let bound = scene.split("\"sha256\": \"").nth(1).and_then(|r| r.split('"').next()).unwrap();
    assert_eq!(bound, agp::renderer::capture::sha256_hex(&world_bytes));
    assert_eq!(
        std::fs::read_dir(root.join("segment/closure")).unwrap()
            .filter(|e| e.as_ref().unwrap().path().extension().and_then(|s| s.to_str()) == Some("at"))
            .count(),
        2,
        "original closure has two modules"
    );
    let seg_src = std::fs::read_to_string(root.join("segment/world.at")).unwrap();
    let chg_src = std::fs::read_to_string(root.join("segment-changed/world.at")).unwrap();
    let swp_src = std::fs::read_to_string(root.join("sweep/world.at")).unwrap();
    assert!(seg_src.contains("var r_reach=4.0") && chg_src.contains("var r_reach=2.0"));
    assert!(swp_src.contains("var r_speed=10.0") && swp_src.contains("r_clearance=0.002"));
    let rows = rows_for(&scene);
    seed(&mut w, &scene, 1);
    tick(&mut w, 1);
    assert_eq!(int(&mut w, "_ag_status", &[]), 0, "start green");
    assert_eq!(int(&mut w, "probe_credit", &[]), 23, "23 credits/tick");
    assert!((float(&mut w, "ag_world", &[Arg::Int(1), Arg::Int(0)]) - (-2.0)).abs() < 1e-5);
    // Receipt start display: marker (-90,55.1256), point (-149.9498,95),
    // door/marker visible; post-write oracle hit 1 node 2 t .5126 px .05 nx -1.
    assert!((float(&mut w, "ag_local", &[Arg::Int(5), Arg::Int(0)]) + 90.0).abs() < 1e-3);
    assert!((float(&mut w, "ag_local", &[Arg::Int(5), Arg::Int(1)]) - 55.125595).abs() < 1e-4);
    assert!((float(&mut w, "ag_local", &[Arg::Int(6), Arg::Int(0)]) + 149.94977).abs() < 1e-2);
    assert!((float(&mut w, "ag_local", &[Arg::Int(6), Arg::Int(1)]) - 95.0).abs() < 1e-3);
    assert_eq!(int(&mut w, "ag_visible", &[Arg::Int(3)]), 1);
    assert_eq!(int(&mut w, "ag_visible", &[Arg::Int(6)]), 1);

    // 12 walked ticks: the chain re-runs on the moved origin and the
    // post-write target (+0.5 x/z) is the independent oracle.
    action(&mut w, 3, 1, 0);
    for step in 2..=13 {
        tick(&mut w, step);
        assert_eq!(int(&mut w, "_ag_status", &[]), 0, "walk tick {step}");
        assert_eq!(int(&mut w, "probe_credit", &[]), 23, "walk credits {step}");
    }
    let ax = float(&mut w, "ag_world", &[Arg::Int(1), Arg::Int(0)]);
    let mut moved = rows.clone();
    for r in moved.iter_mut() {
        if r.ord == 2 {
            r.world[0] += 0.5; r.lo[0] += 0.5; r.hi[0] += 0.5;
        }
    }
    let (hit2, node2, t2, _, _) = oracle_cast3(&moved, 1, true, [ax, 0.0, 0.0], [ax + 4.0, 0.0, 0.0]);
    assert!((float(&mut w, "ag_local", &[Arg::Int(5), Arg::Int(0)]) - (-100.0 + node2 as f32 * 5.0)).abs() < 1e-3);
    assert!((float(&mut w, "ag_local", &[Arg::Int(5), Arg::Int(1)]) - (50.0 + t2 * 10.0)).abs() < 1e-3);
    assert_eq!(int(&mut w, "ag_visible", &[Arg::Int(3)]), hit2, "door=post-write hit");

    for step in 14..=133 {
        tick(&mut w, step);
        assert_eq!(int(&mut w, "_ag_status", &[]), 0, "tick {step}");
        assert_eq!(int(&mut w, "probe_credit", &[]), 23, "credits tick {step}");
    }

    // Q01-vertical-input: walk z to -1.25, then the cast misses and the
    // marker y stays at the miss row.
    action(&mut w, 3, 0, 1);
    for step in 121..=145 {
        tick(&mut w, step);
        assert_eq!(int(&mut w, "_ag_status", &[]), 0, "vertical tick {step}");
    }
    let az = float(&mut w, "ag_world", &[Arg::Int(1), Arg::Int(2)]);
    assert!((az + 1.25).abs() < 1e-2, "vertical z {az}");
    assert!((float(&mut w, "ag_local", &[Arg::Int(5), Arg::Int(1)]) - 60.0).abs() < 1e-3);
}

#[test]
fn p1103_g05_3d_changed_a2r_cpu_oracle() {
    let (mut w, scene) = open_world("segment-changed", "changed");
    let root = std::env::var_os("AGE_EXAMPLES").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/age-examples"))
        .join("examples/g05-queries/g05-3d/generated");
    let seg = std::fs::read(root.join("segment/world.at")).unwrap();
    let chg = std::fs::read(root.join("segment-changed/world.at")).unwrap();
    assert_ne!(agp::renderer::capture::sha256_hex(&seg), agp::renderer::capture::sha256_hex(&chg));
    let seg_scene = std::fs::read_to_string(root.join("segment/scene.agscene")).unwrap();
    assert_eq!(rows_for(&seg_scene), rows_for(&scene), "same scene geometry");
    seed(&mut w, &scene, 2);
    tick(&mut w, 1);
    assert_eq!(int(&mut w, "_ag_status", &[]), 0, "changed green");
    assert_eq!(int(&mut w, "probe_credit", &[]), 23, "changed credits 23");
    assert!((float(&mut w, "ag_local", &[Arg::Int(5), Arg::Int(0)]) + 105.0).abs() < 1e-3);
    assert_eq!(int(&mut w, "ag_visible", &[Arg::Int(3)]), 0, "reach2 q2 misses");
    assert!((float(&mut w, "ag_local", &[Arg::Int(6), Arg::Int(0)]) + 150.0).abs() < 1e-2,
        "reach2 stale point -150");
    assert!((float(&mut w, "ag_local", &[Arg::Int(6), Arg::Int(1)]) - 100.0).abs() < 1e-3);
}

#[test]
fn p1103_g05_3d_sweep_a2r_cpu_oracle() {
    let (mut w, scene) = open_world_api("sweep", "sweep", Api::SweepV4);
    seed(&mut w, &scene, 1);
    tick(&mut w, 1);
    assert_eq!(int(&mut w, "_ag_status", &[]), 0, "sweep zero request");
    assert_eq!(int(&mut w, "probe_credit", &[]), 23, "sweep credits 23");
    assert!((float(&mut w, "ag_local", &[Arg::Int(5), Arg::Int(0)]) + 100.0).abs() < 1e-3,
        "zero-request marker stays declared");
    assert!((float(&mut w, "ag_local", &[Arg::Int(5), Arg::Int(1)]) - 50.0).abs() < 1e-3);
    println!("A2R sweep zero door {}", int(&mut w, "ag_visible", &[Arg::Int(3)]));
    action(&mut w, 3, 1, 0);
    tick(&mut w, 2);
    assert_eq!(int(&mut w, "_ag_status", &[]), 0, "sweep approach");
    let x = float(&mut w, "ag_world", &[Arg::Int(1), Arg::Int(0)]);
    assert!((x + 1.3454).abs() < 2e-3, "stop -1.3454: {x}");
    assert_eq!(int(&mut w, "ag_visible", &[Arg::Int(3)]), 1, "door opens on contact");
    for step in 3..=8 {
        tick(&mut w, step);
        let x2 = float(&mut w, "ag_world", &[Arg::Int(1), Arg::Int(0)]);
        assert!((x2 - x).abs() < 1e-6, "no penetration at tick {step}: {x2}");
    }
    let (mut away, scene) = open_world_api("sweep", "sweep-away", Api::SweepV4);
    seed(&mut away, &scene, 2);
    action(&mut away, 3, -1, 0);
    tick(&mut away, 1);
    let x = float(&mut away, "ag_world", &[Arg::Int(1), Arg::Int(0)]);
    assert!((x + 12.0).abs() < 1e-3, "away -12: {x}");
}

#[test]
fn p1103_g05_3d_stale_wrong_and_33rd_a2r() {
    const STALE: &str = r#"var ok=0.0
var r_reach=4.0
fn main_lifetick(dt float) {
 let ax=ag_world(1,0); let ay=ag_world(1,1); let az=ag_world(1,2)
 let q=ag_cast_segment(3,1,1,ax,ay,az,ax+r_reach,ay,az)
 let hit=ag_cast_hit(q)
 let q2=ag_cast_segment(3,1,1,ax,ay,az,ax+1.0,ay,az)
 let stale=ag_cast_hit(q)
}
fn app_start() {}
fn app_update(dt float) {main_lifetick(dt)}
"#;
    let (_, scene) = open_world("segment", "token-scene");
    let mut stale = open_source(STALE, &scene, "stale");
    seed(&mut stale, &scene, 1);
    tick(&mut stale, 1);
    assert_eq!(int(&mut stale, "_ag_status", &[]), 13, "stale 13");

    const BUDGET: &str = r#"var ok=0.0
var r_reach=4.0
fn main_lifetick(dt float) {
 let ax=ag_world(1,0); let ay=ag_world(1,1); let az=ag_world(1,2)
 let q1=ag_cast_segment(3,1,1,ax,ay,az,ax+r_reach,ay,az)
 let q2=ag_cast_segment(3,1,1,ax,ay,az,ax+r_reach,ay,az)
 let q3=ag_cast_segment(3,1,1,ax,ay,az,ax+r_reach,ay,az)
 let q4=ag_cast_segment(3,1,1,ax,ay,az,ax+r_reach,ay,az)
 let q5=ag_cast_segment(3,1,1,ax,ay,az,ax+r_reach,ay,az)
}
fn app_start() {}
fn app_update(dt float) {main_lifetick(dt)}
"#;
    let mut budget = open_source(BUDGET, &scene, "budget3d");
    seed(&mut budget, &scene, 1);
    tick(&mut budget, 1);
    assert_eq!(int(&mut budget, "_ag_status", &[]), 10, "33rd -> 10");
    tick(&mut budget, 2);
    assert_eq!(int(&mut budget, "_ag_status", &[]), 10, "sticky 10");
}

#[test]
fn p1103_g05_3d_walk_120_a2r() {
    let (mut w, scene) = open_world("segment", "walk120");
    seed(&mut w, &scene, 1);
    tick(&mut w, 1);
    let rows = rows_for(&scene);
    action(&mut w, 3, 1, 0);
    for step in 2..=121 {
        tick(&mut w, step);
        assert_eq!(int(&mut w, "_ag_status", &[]), 0, "walk {step}");
        assert_eq!(int(&mut w, "probe_credit", &[]), 23, "walk credits {step}");
    }
    let ax = float(&mut w, "ag_world", &[Arg::Int(1), Arg::Int(0)]);
    assert!(ax > 3.0, "walked 120 ticks: {ax}");
}

#[test]
fn p1103_g05_3d_sweep_overlap_blocks_a2r() {
    let root = std::env::var_os("AGE_EXAMPLES").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/age-examples"))
        .join("examples/g05-queries/g05-3d/generated");
    let scene = std::fs::read_to_string(root.join("sweep/scene.agscene")).unwrap()
        .replacen("-3.0", "0.0", 1);
    let world = std::fs::read_to_string(root.join("sweep/world.at")).unwrap();
    let mut w = open_scene(&scene, &world, "ov");
    seed(&mut w, &scene, 1);
    tick(&mut w, 1);
    assert_eq!(int(&mut w, "_ag_status", &[]), 0);
    let start = float(&mut w, "ag_world", &[Arg::Int(1), Arg::Int(0)]);
    action(&mut w, 3, 1, 0);
    tick(&mut w, 2);
    assert_eq!(int(&mut w, "_ag_status", &[]), 0);
    let x = float(&mut w, "ag_world", &[Arg::Int(1), Arg::Int(0)]);
    assert!((x - start).abs() < 1e-6, "overlap blocks travel: {start} -> {x}");
}

#[test]
fn p1103_g05_3d_overlap_token_fields_a2r() {
    const WORLD: &str = r#"var ok=0.0
var r_speed=10.0
var r_clearance=0.002
fn main_lifetick(dt float) {
 let q=ag_sweep_aabb(1,1,0.0,0.0,0.0)
 let hit=ag_sweep_hit(q)
 let t=ag_sweep_t(q)
 let nx=ag_sweep_normal(q,0)
 let ov=ag_sweep_start_overlap(q)
 ag_set_local(5,0,((-100.0)+(hit*5.0)))
 ag_set_local(5,1,(50.0+(t*10.0)))
 ag_set_local(6,0,((-150.0)+(nx*5.0)))
 ag_set_local(6,1,100.0)
 ag_set_visible(3,ov)
}
fn app_start() {}
fn app_update(dt float) {main_lifetick(dt)}
"#;
    let root = std::env::var_os("AGE_EXAMPLES").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/age-examples"))
        .join("examples/g05-queries/g05-3d/generated");
    let scene = std::fs::read_to_string(root.join("sweep/scene.agscene")).unwrap().replacen("-3.0", "0.0", 1);
    let mut w = open_scene(&scene, WORLD, "ov-token");
    seed(&mut w, &scene, 1);
    tick(&mut w, 1);
    assert_eq!(int(&mut w, "_ag_status", &[]), 0);
    assert!((float(&mut w, "ag_local", &[Arg::Int(5), Arg::Int(0)]) + 95.0).abs() < 1e-3, "hit 1");
    assert!((float(&mut w, "ag_local", &[Arg::Int(5), Arg::Int(1)]) - 50.0).abs() < 1e-3, "t 0");
    assert!((float(&mut w, "ag_local", &[Arg::Int(6), Arg::Int(0)]) + 150.0).abs() < 1e-3, "normal 0");
    assert_eq!(int(&mut w, "ag_visible", &[Arg::Int(3)]), 1, "start_overlap 1");
}
