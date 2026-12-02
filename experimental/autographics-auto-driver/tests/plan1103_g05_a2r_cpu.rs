//! PLAN-1103: G05/2d `segment` CPU oracle replay through the **A2R** world.
//! The same seed/tick/query sequence as the original receipt oracle runs on
//! the generated Rust cdylib; the query/display values are checked against
//! the independent f32 oracle.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ace_native::acmod::generated_world::{Frame, ScalarKind};
use autographics_auto_driver::authoring::{
    behavior::{Api, SourceSnapshot},
    play::{a2r_world::Arg, Play},
};

const DT: f32 = 1.0 / 60.0;

fn paths() -> (PathBuf, PathBuf) {
    let root = std::env::var_os("AGE_EXAMPLES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/age-examples"));
    (
        root.join("examples/g05-queries/g05-2d/generated/segment/scene.agscene"),
        root.join("examples/g05-queries/g05-2d/generated/segment/world.at"),
    )
}

fn extra_frames() -> Vec<(&'static str, Frame)> {
    vec![
        ("probe_credit", Frame::Read(0)),
        (
            "ag_local",
            Frame::Scalar {
                args: &[ScalarKind::Int, ScalarKind::Int],
                result: Some(ScalarKind::Float),
            },
        ),
        (
            "ag_visible",
            Frame::Scalar {
                args: &[ScalarKind::Int],
                result: Some(ScalarKind::Int),
            },
        ),
        (
            "ag_world",
            Frame::Scalar {
                args: &[ScalarKind::Int, ScalarKind::Int],
                result: Some(ScalarKind::Float),
            },
        ),
    ]
}

fn int(
    w: &mut autographics_auto_driver::authoring::play::a2r_world::A2rWorld,
    name: &str,
    args: &[Arg],
) -> i32 {
    w.invoke(name, args)
        .expect("invoke")
        .map(|v| match v {
            Arg::Int(v) => v,
            other => panic!("expected int from {name}, got {other:?}"),
        })
        .expect("int result")
}
fn float(
    w: &mut autographics_auto_driver::authoring::play::a2r_world::A2rWorld,
    name: &str,
    args: &[Arg],
) -> f32 {
    w.invoke(name, args)
        .expect("invoke")
        .map(|v| match v {
            Arg::Float(v) => v,
            other => panic!("expected float from {name}, got {other:?}"),
        })
        .expect("float result")
}
fn call(
    w: &mut autographics_auto_driver::authoring::play::a2r_world::A2rWorld,
    name: &str,
    args: &[Arg],
) {
    w.invoke(name, args).expect("invoke");
}

#[test]
fn p1103_g05_segment_a2r_cpu_oracle() {
    let (scene_path, world_path) = paths();
    let scene = std::fs::read_to_string(&scene_path).expect("scene");
    let world = std::fs::read_to_string(&world_path).expect("world");
    // Identity: the scene's behavior source sha is the world source bytes.
    let scene_sha = scene
        .split("\"sha256\": \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .expect("scene source sha");
    assert_eq!(
        scene_sha,
        agp::renderer::capture::sha256_hex(world.as_bytes())
    );
    assert_eq!(
        scene_rows(&scene).len(),
        7,
        "prepended character + six original rows"
    );
    assert!(scene.contains("\"runner.body\"") && scene.contains("\"actors\""));
    assert!(scene.contains("\"autographics.objects2d/1\""));
    let closure = world_path.parent().unwrap().join("closure");
    assert_eq!(
        std::fs::read_dir(&closure)
            .unwrap()
            .filter(|e| e
                .as_ref()
                .unwrap()
                .path()
                .extension()
                .and_then(|s| s.to_str())
                == Some("at"))
            .count(),
        9,
        "original closure has nine modules"
    );
    let snap =
        SourceSnapshot::from_bytes_for(&world_path, world.clone().into_bytes(), Api::Objects2V1)
            .expect("admission");
    let mut snap = snap;
    snap.source
        .push_str("\nfn probe_credit() int {return _ag_spatial_calls}\n");
    let out = PathBuf::from("D:/autostack/plan-artifacts/plan-1103/g05-cpu-a2r");
    let _ = std::fs::remove_dir_all(&out);
    Play::prebuild_a2r_with(&snap, &out, &extra_frames()).expect("A2R world build");
    let mut w = Play::open_a2r_with(&snap, &out, &extra_frames()).expect("A2R world open");
    call(&mut w, "main", &[]);
    call(
        &mut w,
        "_ag_reset",
        &[Arg::Int(1), Arg::Int(-1), Arg::Int(-1)],
    );
    let rows = scene_rows(&scene);
    call(&mut w, "_ag_spatial_reset", &[Arg::Int(rows.len() as i32)]);
    for (n, (kind, _, _, pos, visible, hx, hy)) in rows.iter().enumerate() {
        call(
            &mut w,
            "_ag_identity",
            &[
                Arg::Int(n as i32 + 1),
                Arg::Int(*kind),
                Arg::Int(2),
                Arg::Int(-1),
            ],
        );
        call(&mut w, "_ag_visibility", &[Arg::Int(*visible as i32)]);
        call(&mut w, "_ag_bind_resource", &[Arg::Int(0)]);
        for v in [pos[0], pos[1], 0., 1., 1., 1., 0., 0., 1., 1., 1., 0.] {
            call(&mut w, "_ag_append_field", &[Arg::Float(v)]);
        }
        for (i, v) in [1.0, -*hx, -*hy, 0.0, *hx, *hy, 0.0].iter().enumerate() {
            call(
                &mut w,
                "_ag_spatial_config",
                &[Arg::Int((n * 7 + i) as i32), Arg::Float(*v)],
            );
        }
    }
    for n in 0..rows.len() {
        let id = n as i32 + 1;
        call(&mut w, "_ag_char_map", &[Arg::Int(id), Arg::Int(n as i32)]);
        call(&mut w, "_ag_obj_map", &[Arg::Int(id), Arg::Int(n as i32)]);
    }
    call(&mut w, "_ag_start", &[]);
    assert_eq!(int(&mut w, "_ag_status", &[]), 0, "start green");

    let boxes = seg_boxes(&scene);
    for tick in 1..=120i32 {
        call(&mut w, "_ag_char_input", &[Arg::Int(0), Arg::Int(0)]);
        call(&mut w, "_ag_tick", &[Arg::Int(tick), Arg::Float(DT)]);
        assert_eq!(int(&mut w, "_ag_status", &[]), 0, "tick {tick} green");
        assert_eq!(
            int(&mut w, "probe_credit", &[]),
            13,
            "13 credits at tick {tick}"
        );
    }
    // Start pose (runner -40, target face -20, reach 20): t=1, node=2, px=-20.
    let (hit, node, t, px, nx) = oracle_cast(&boxes, 1, -40.0, 0.0, -20.0, 0.0);
    assert_eq!(hit, 1);
    assert_eq!(node, 2);
    assert!(approx(t, 1.0, 1e-6), "t {t}");
    assert!(approx(px, -20.0, 1e-3), "px {px}");
    assert!(approx(nx, -1.0, 0.0), "nx {nx}");
    assert!(approx(
        float(&mut w, "ag_local", &[Arg::Int(3), Arg::Int(0)]),
        -90.0,
        1e-3
    ));
    assert!(approx(
        float(&mut w, "ag_local", &[Arg::Int(3), Arg::Int(1)]),
        60.0,
        1e-3
    ));
    assert!(approx(
        float(&mut w, "ag_local", &[Arg::Int(5), Arg::Int(0)]),
        -170.0,
        1e-3
    ));
    assert!(approx(
        float(&mut w, "ag_local", &[Arg::Int(5), Arg::Int(1)]),
        95.0,
        1e-3
    ));
    assert_eq!(int(&mut w, "ag_visible", &[Arg::Int(4)]), 1, "door visible");
    assert_eq!(
        int(&mut w, "ag_visible", &[Arg::Int(3)]),
        1,
        "marker visible"
    );

    // Walk right and check the oracle at the receipt checkpoints.
    call(
        &mut w,
        "_ag_action",
        &[Arg::Int(2), Arg::Int(1), Arg::Int(0), Arg::Int(0)],
    );
    for tick in 1..=120i32 {
        call(&mut w, "_ag_char_input", &[Arg::Int(0), Arg::Int(0)]);
        call(&mut w, "_ag_tick", &[Arg::Int(tick), Arg::Float(DT)]);
        assert_eq!(int(&mut w, "_ag_status", &[]), 0, "walk tick {tick}");
        {
            let ax = float(&mut w, "ag_world", &[Arg::Int(1), Arg::Int(0)]);
            let (hit, node, t, px, _) = oracle_cast(&boxes, 1, ax, 0.0, ax + 20.0, 0.0);
            assert!(
                approx(
                    float(&mut w, "ag_local", &[Arg::Int(3), Arg::Int(0)]),
                    -100.0 + node as f32 * 5.0,
                    1e-3
                ),
                "marker x tick {tick} ax {ax}"
            );
            assert!(
                approx(
                    float(&mut w, "ag_local", &[Arg::Int(3), Arg::Int(1)]),
                    50.0 + t * 10.0,
                    1e-3
                ),
                "marker y tick {tick}"
            );
            assert_eq!(
                int(&mut w, "ag_visible", &[Arg::Int(4)]),
                hit,
                "door==hit tick {tick}"
            );
            assert!(
                approx(
                    float(&mut w, "ag_local", &[Arg::Int(5), Arg::Int(0)]),
                    -150.0 + px,
                    1e-3
                ),
                "point tick {tick}"
            );
        }
    }
}

fn scene_rows(scene_text: &str) -> Vec<(i32, [f32; 3], [f32; 3], [f32; 2], i32, f32, f32)> {
    let objects = scene_text
        .split("\"objects\": [")
        .nth(1)
        .expect("objects list");
    let objects = &objects[..objects.find("\n ]").expect("objects end")];
    let mut rows = Vec::new();
    for chunk in objects.split("\"id\": ").skip(1) {
        let num = |key: &str| -> f64 {
            let ki = chunk.find(key).expect(key);
            let rest = &chunk[ki + key.len()..];
            let rest = rest.trim_start_matches(|c: char| c == '[' || c == ' ');
            let end = rest
                .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
                .unwrap_or(rest.len());
            rest[..end].parse().expect("number")
        };
        let kind = if chunk.contains("\"kind\": \"quad\"") {
            1
        } else if chunk.contains("\"kind\": \"circle\"") {
            0
        } else {
            panic!("unexpected scene kind: {}", &chunk[..60.min(chunk.len())]);
        };
        let tx = num("\"translation\": [");
        let rest = &chunk[chunk.find("\"translation\": [").expect("t")..];
        let comma = rest.find(',').expect("comma");
        let rest2 = rest[comma + 1..].trim_start();
        let end = rest2
            .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
            .unwrap_or(rest2.len());
        let ty: f64 = rest2[..end].parse().expect("ty");
        let sx = num("\"scale\": [");
        let rests = &chunk[chunk.find("\"scale\": [").expect("s")..];
        let commas = rests.find(',').expect("comma");
        let rests2 = rests[commas + 1..].trim_start();
        let ends = rests2
            .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
            .unwrap_or(rests2.len());
        let sy: f64 = rests2[..ends].parse().expect("sy");
        let visible = if chunk.contains("\"visible\": true") {
            1
        } else {
            0
        };
        rows.push((
            kind,
            [(tx - sx / 2.0) as f32, (ty - sy / 2.0) as f32, 0.0],
            [(tx + sx / 2.0) as f32, (ty + sy / 2.0) as f32, 0.0],
            [tx as f32, ty as f32],
            visible,
            (sx / 2.0) as f32,
            (sy / 2.0) as f32,
        ));
    }
    rows
}

fn oracle_cast(
    boxes: &[(usize, [f32; 2], [f32; 2])],
    ignore: i32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
) -> (i32, i32, f32, f32, f32) {
    let dx = bx - ax;
    let dy = by - ay;
    let mut target: i32 = -1;
    let mut fraction: f32 = 2.0;
    for &(ord, lo, hi) in boxes {
        if ord as i32 == ignore {
            continue;
        }
        let mut enter: f32 = 0.0;
        let mut leave: f32 = 1.0;
        if dx == 0.0 {
            if ax < lo[0] || ax > hi[0] {
                continue;
            }
        } else {
            let near = (lo[0] - ax) / dx;
            let far = (hi[0] - ax) / dx;
            if near > enter {
                enter = near;
            }
            if far < leave {
                leave = far;
            }
            if enter > leave {
                continue;
            }
        }
        if enter >= fraction {
            continue;
        }
        if dy == 0.0 {
            if ay < lo[1] || ay > hi[1] {
                continue;
            }
        } else {
            let near = (lo[1] - ay) / dy;
            let far = (hi[1] - ay) / dy;
            if near > enter {
                enter = near;
            }
            if far < leave {
                leave = far;
            }
            if enter > leave {
                continue;
            }
        }
        if enter >= fraction {
            continue;
        }
        target = ord as i32;
        fraction = enter;
    }
    let mut found = 0;
    let mut px = bx;
    let mut nx = 0.0f32;
    if target >= 0 {
        found = 1;
        px = ax + fraction * dx;
        let (_, lo, hi) = boxes.iter().find(|b| b.0 as i32 == target).unwrap();
        if ax < lo[0] || ax > hi[0] {
            if dx >= 0.0 {
                if (lo[0] - ax) / dx == fraction {
                    nx = -1.0;
                }
            } else if (hi[0] - ax) / dx == fraction {
                nx = 1.0;
            }
        }
    } else {
        fraction = 1.0;
    }
    (found, target, fraction, px, nx)
}

fn oracle_sweep_x(
    mover_half_x: f32,
    mover_cy: f32,
    mover_half_y: f32,
    boxes: &[(usize, [f32; 2], [f32; 2])],
    self_ord: i32,
    ax: f32,
    dx: f32,
) -> (i32, i32, f32, f32, f32, i32) {
    let mut target: i32 = -1;
    let mut fraction: f32 = 2.0;
    for &(ord, lo, hi) in boxes {
        if ord as i32 == self_ord {
            continue;
        }
        let ylo = lo[1] - mover_half_y;
        let yhi = hi[1] + mover_half_y;
        if mover_cy < ylo || mover_cy > yhi {
            continue;
        }
        let l = lo[0] - mover_half_x;
        let h = hi[0] + mover_half_x;
        let mut enter: f32 = 0.0;
        let mut leave: f32 = 1.0;
        if dx == 0.0 {
            if ax < l || ax > h {
                continue;
            }
        } else {
            let near = (l - ax) / dx;
            let far = (h - ax) / dx;
            if near > enter {
                enter = near;
            }
            if far < leave {
                leave = far;
            }
            if enter > leave {
                continue;
            }
        }
        if enter >= fraction {
            continue;
        }
        target = ord as i32;
        fraction = enter;
    }
    let mut found = 0;
    let mut px = ax + dx;
    let mut nx = 0.0f32;
    let mut overlap = 0;
    if target >= 0 {
        found = 1;
        px = ax + fraction * dx;
        let (_, lo, hi) = boxes.iter().find(|b| b.0 as i32 == target).unwrap();
        let l = lo[0] - mover_half_x;
        let h = hi[0] + mover_half_x;
        if ax < l || ax > h {
            if dx >= 0.0 {
                if (l - ax) / dx == fraction {
                    nx = -1.0;
                }
            } else if (h - ax) / dx == fraction {
                nx = 1.0;
            }
        }
        if nx == 0.0 {
            overlap = 1;
        }
    } else {
        fraction = 1.0;
    }
    (found, target, fraction, px, nx, overlap)
}

fn seg_rows_boxes(
    rows: &[(i32, [f32; 3], [f32; 3], [f32; 2], i32, f32, f32)],
) -> Vec<(usize, [f32; 2], [f32; 2])> {
    rows.iter()
        .enumerate()
        .map(|(n, (_, lo, hi, ..))| (n, [lo[0], lo[1]], [hi[0], hi[1]]))
        .collect()
}

fn seg_boxes(scene_text: &str) -> Vec<(usize, [f32; 2], [f32; 2])> {
    scene_rows(scene_text)
        .iter()
        .enumerate()
        .map(|(n, (_, lo, hi, ..))| (n, [lo[0], lo[1]], [hi[0], hi[1]]))
        .collect()
}

fn approx(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

fn open_world(
    product: &str,
    tag: &str,
) -> (
    autographics_auto_driver::authoring::play::a2r_world::A2rWorld,
    String,
) {
    let root = std::env::var_os("AGE_EXAMPLES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/age-examples"));
    let base = root.join(format!("examples/g05-queries/g05-2d/generated/{product}"));
    let scene = std::fs::read_to_string(base.join("scene.agscene")).expect("scene");
    let world = std::fs::read_to_string(base.join("world.at")).expect("world");
    let mut snap =
        SourceSnapshot::from_bytes_for(&base.join("world.at"), world.into_bytes(), Api::Objects2V1)
            .expect("admission");
    snap.source
        .push_str("\nfn probe_credit() int {return _ag_spatial_calls}\n");
    let out = PathBuf::from(format!(
        "D:/autostack/plan-artifacts/plan-1103/g05-cpu-{tag}"
    ));
    let _ = std::fs::remove_dir_all(&out);
    Play::prebuild_a2r_with(&snap, &out, &extra_frames()).expect("A2R world build");
    let w = Play::open_a2r_with(&snap, &out, &extra_frames()).expect("A2R world open");
    (w, scene)
}

fn seed(
    w: &mut autographics_auto_driver::authoring::play::a2r_world::A2rWorld,
    rows: &[(i32, [f32; 3], [f32; 3], [f32; 2], i32, f32, f32)],
    run: i32,
) {
    call(w, "main", &[]);
    call(w, "_ag_reset", &[Arg::Int(run), Arg::Int(-1), Arg::Int(-1)]);
    call(w, "_ag_spatial_reset", &[Arg::Int(rows.len() as i32)]);
    for (n, (kind, _, _, pos, visible, hx, hy)) in rows.iter().enumerate() {
        call(
            w,
            "_ag_identity",
            &[
                Arg::Int(n as i32 + 1),
                Arg::Int(*kind),
                Arg::Int(2),
                Arg::Int(-1),
            ],
        );
        call(w, "_ag_visibility", &[Arg::Int(*visible as i32)]);
        call(w, "_ag_bind_resource", &[Arg::Int(0)]);
        for v in [pos[0], pos[1], 0., 1., 1., 1., 0., 0., 1., 1., 1., 0.] {
            call(w, "_ag_append_field", &[Arg::Float(v)]);
        }
        for (i, v) in [1.0, -*hx, -*hy, 0.0, *hx, *hy, 0.0].iter().enumerate() {
            call(
                w,
                "_ag_spatial_config",
                &[Arg::Int((n * 7 + i) as i32), Arg::Float(*v)],
            );
        }
    }
    for n in 0..rows.len() {
        let id = n as i32 + 1;
        call(w, "_ag_char_map", &[Arg::Int(id), Arg::Int(n as i32)]);
        call(w, "_ag_obj_map", &[Arg::Int(id), Arg::Int(n as i32)]);
    }
    call(w, "_ag_start", &[]);
}

fn tick(w: &mut autographics_auto_driver::authoring::play::a2r_world::A2rWorld, step: i32) {
    call(w, "_ag_char_input", &[Arg::Int(0), Arg::Int(0)]);
    call(w, "_ag_tick", &[Arg::Int(step), Arg::Float(DT)]);
}

fn set_action(
    w: &mut autographics_auto_driver::authoring::play::a2r_world::A2rWorld,
    space: i32,
    x: i32,
    y: i32,
) {
    call(
        w,
        "_ag_action",
        &[Arg::Int(space), Arg::Int(x), Arg::Int(y), Arg::Int(0)],
    );
}

#[test]
fn p1103_g05_sweep_a2r_cpu_oracle() {
    let (mut w, scene) = open_world("sweep", "sweep");
    let rows = scene_rows(&scene);
    seed(&mut w, &rows, 1);
    let boxes = seg_boxes(&scene);
    tick(&mut w, 1);
    assert_eq!(int(&mut w, "_ag_status", &[]), 0);
    assert_eq!(int(&mut w, "probe_credit", &[]), 23, "sweep credits 23");
    let start = float(&mut w, "ag_world", &[Arg::Int(1), Arg::Int(0)]);
    assert!((start + 40.0).abs() < 1e-3, "runner start {start}");
    assert_eq!(
        int(&mut w, "ag_visible", &[Arg::Int(4)]),
        0,
        "door hidden on zero request"
    );
    assert!((float(&mut w, "ag_local", &[Arg::Int(3), Arg::Int(0)]) + 100.0).abs() < 1e-3);
    assert!((float(&mut w, "ag_local", &[Arg::Int(3), Arg::Int(1)]) - 50.0).abs() < 1e-3);

    set_action(&mut w, 2, 1, 0);
    let mut last = start;
    for step in 2..=8 {
        tick(&mut w, step);
        assert_eq!(int(&mut w, "_ag_status", &[]), 0, "sweep tick {step}");
        assert_eq!(int(&mut w, "probe_credit", &[]), 23, "credits tick {step}");
        let x = float(&mut w, "ag_world", &[Arg::Int(1), Arg::Int(0)]);
        assert!(x >= last - 1e-3, "advances toward the wall: {x} >= {last}");
        last = x;
        assert_eq!(
            int(&mut w, "ag_visible", &[Arg::Int(4)]),
            1,
            "door visible tick {step}"
        );
        assert_eq!(
            int(&mut w, "ag_visible", &[Arg::Int(3)]),
            1,
            "origin snapshot invariant tick {step}"
        );
    }
    let stopped = float(&mut w, "ag_world", &[Arg::Int(1), Arg::Int(0)]);
    assert!(
        (stopped + 25.02).abs() < 2e-3,
        "receipt stop -25.02: {stopped}"
    );
    for step in 9..=12 {
        tick(&mut w, step);
        let x = float(&mut w, "ag_world", &[Arg::Int(1), Arg::Int(0)]);
        assert!(approx(x, stopped, 1e-3), "no penetration: {x}");
    }
}

#[test]
fn p1103_g05_changed_and_vertical_a2r_cpu() {
    let (mut w20, scene20) = open_world("segment", "segment-changed-a");
    let rows = scene_rows(&scene20);
    seed(&mut w20, &rows, 1);
    tick(&mut w20, 1);
    assert_eq!(int(&mut w20, "_ag_status", &[]), 0);
    assert!((float(&mut w20, "ag_local", &[Arg::Int(3), Arg::Int(0)]) + 90.0).abs() < 1e-3);
    assert_eq!(int(&mut w20, "ag_visible", &[Arg::Int(4)]), 1);

    let (mut w10, scene10) = open_world("segment-changed", "segment-changed-b");
    assert_eq!(rows, scene_rows(&scene10), "same scene geometry");
    let world_dir = std::env::var_os("AGE_EXAMPLES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/age-examples"))
        .join("examples/g05-queries/g05-2d/generated");
    let seg_src = std::fs::read_to_string(world_dir.join("segment/world.at")).unwrap();
    let chg_src = std::fs::read_to_string(world_dir.join("segment-changed/world.at")).unwrap();
    let swp_src = std::fs::read_to_string(world_dir.join("sweep/world.at")).unwrap();
    assert!(seg_src.contains("var r_reach=20.0") && chg_src.contains("var r_reach=10.0"));
    assert!(swp_src.contains("var r_speed=100.0"));
    assert_ne!(
        agp::renderer::capture::sha256_hex(seg_src.as_bytes()),
        agp::renderer::capture::sha256_hex(chg_src.as_bytes())
    );
    seed(&mut w10, &rows, 2);
    tick(&mut w10, 1);
    assert_eq!(int(&mut w10, "_ag_status", &[]), 0);
    assert!((float(&mut w10, "ag_local", &[Arg::Int(3), Arg::Int(0)]) + 105.0).abs() < 1e-3);
    assert_eq!(
        int(&mut w10, "ag_visible", &[Arg::Int(4)]),
        0,
        "reach10 misses"
    );

    let (mut v, scene) = open_world("segment", "vertical");
    seed(&mut v, &scene_rows(&scene), 3);
    set_action(&mut v, 2, 0, 1);
    for step in 1..=25 {
        tick(&mut v, step);
        assert_eq!(int(&mut v, "_ag_status", &[]), 0, "vertical tick {step}");
    }
    assert!((float(&mut v, "ag_world", &[Arg::Int(1), Arg::Int(1)]) - 25.0).abs() < 1e-2);
    assert!((float(&mut v, "ag_local", &[Arg::Int(3), Arg::Int(1)]) - 60.0).abs() < 1e-3);
}

fn open_source(
    world: &str,
    scene: &str,
    tag: &str,
) -> autographics_auto_driver::authoring::play::a2r_world::A2rWorld {
    let dir = PathBuf::from(format!(
        "D:/autostack/plan-artifacts/plan-1103/g05-src-{tag}"
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    let sha = scene
        .split("\"sha256\": \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .unwrap()
        .to_string();
    std::fs::write(dir.join("scene.agscene"), scene).unwrap();
    std::fs::write(dir.join("scripts").join(format!("{sha}.at")), world).unwrap();
    let mut snap = SourceSnapshot::from_bytes_for(
        &dir.join("world.at"),
        world.as_bytes().to_vec(),
        Api::Objects2V1,
    )
    .expect("admission");
    snap.source
        .push_str("\nfn probe_credit() int {return _ag_spatial_calls}\n");
    let out = PathBuf::from(format!(
        "D:/autostack/plan-artifacts/plan-1103/g05-src-mod-{tag}"
    ));
    let _ = std::fs::remove_dir_all(&out);
    Play::prebuild_a2r_with(&snap, &out, &extra_frames()).expect("build");
    Play::open_a2r_with(&snap, &out, &extra_frames()).expect("open")
}

#[test]
fn p1103_g05_stale_and_wrong_kind_tokens_a2r() {
    const STALE: &str = r#"var ok=0.0
var r_reach=20.0
fn main_lifetick(dt float) {
 let ax=ag_world(1,0); let ay=ag_world(1,1)
 let q=ag_cast_segment(2,1,1,ax,ay,0.0,ax+r_reach,ay,0.0)
 let hit=ag_cast_hit(q)
 let q2=ag_cast_segment(2,1,1,ax,ay,0.0,ax+5.0,ay,0.0)
 let stale=ag_cast_hit(q)
}
fn app_start() {ag_char_bind(1)*1.0; ag_camera_follow_2d(1,0.0,-4.0,40.0,12.0,40.0,12.0)*1.0}
fn app_update(dt float) {main_lifetick(dt)}
"#;
    const WRONG: &str = r#"var ok=0.0
var r_reach=20.0
fn main_lifetick(dt float) {
 let ax=ag_world(1,0); let ay=ag_world(1,1)
 let q=ag_cast_segment(2,1,1,ax,ay,0.0,ax+r_reach,ay,0.0)
 let bad=ag_sweep_origin(q,0)
}
fn app_start() {ag_char_bind(1)*1.0; ag_camera_follow_2d(1,0.0,-4.0,40.0,12.0,40.0,12.0)*1.0}
fn app_update(dt float) {main_lifetick(dt)}
"#;
    let (_, scene) = open_world("segment", "token-scene");
    let rows = scene_rows(&scene);
    let mut stale = open_source(STALE, &scene, "stale");
    seed(&mut stale, &rows, 1);
    tick(&mut stale, 1);
    assert_eq!(int(&mut stale, "_ag_status", &[]), 13, "stale token 13");
    let mut wrong = open_source(WRONG, &scene, "wrong");
    seed(&mut wrong, &rows, 1);
    tick(&mut wrong, 1);
    assert_eq!(
        int(&mut wrong, "_ag_status", &[]),
        13,
        "wrong-kind token 13"
    );
}

#[test]
fn p1103_g05_33rd_credit_budget_is_sticky_a2r() {
    const BUDGET: &str = r#"var ok=0.0
var r_reach=20.0
fn main_lifetick(dt float) {
 let ax=ag_world(1,0); let ay=ag_world(1,1)
 let q1=ag_cast_segment(2,1,1,ax,ay,0.0,ax+r_reach,ay,0.0)
 let q2=ag_cast_segment(2,1,1,ax,ay,0.0,ax+r_reach,ay,0.0)
 let q3=ag_cast_segment(2,1,1,ax,ay,0.0,ax+r_reach,ay,0.0)
 let q4=ag_cast_segment(2,1,1,ax,ay,0.0,ax+r_reach,ay,0.0)
 let q5=ag_cast_segment(2,1,1,ax,ay,0.0,ax+r_reach,ay,0.0)
}
fn app_start() {ag_char_bind(1)*1.0; ag_camera_follow_2d(1,0.0,-4.0,40.0,12.0,40.0,12.0)*1.0}
fn app_update(dt float) {main_lifetick(dt)}
"#;
    let (_, scene) = open_world("segment", "budget-scene");
    let rows = scene_rows(&scene);
    let mut w = open_source(BUDGET, &scene, "budget");
    seed(&mut w, &rows, 1);
    tick(&mut w, 1);
    assert_eq!(int(&mut w, "_ag_status", &[]), 10, "33rd charge -> 10");
    tick(&mut w, 2);
    assert_eq!(int(&mut w, "_ag_status", &[]), 10, "sticky");
}
#[test]
fn p1103_g05_sweep_away_full_travel_a2r() {
    let (mut away, scene) = open_world("sweep", "sweep-away");
    seed(&mut away, &scene_rows(&scene), 2);
    set_action(&mut away, 2, -1, 0);
    tick(&mut away, 1);
    let x = float(&mut away, "ag_world", &[Arg::Int(1), Arg::Int(0)]);
    assert!(approx(x, -140.0, 1e-3), "away full move: {x}");
}
#[test]
fn p1103_g05_sweep_overlap_blocks_a2r() {
    let (mut base, scene) = open_world("sweep", "sweep-ov-shape");
    let mut rows = scene_rows(&scene);
    rows[1].3[0] = 19.5;
    seed(&mut base, &rows, 3);
    tick(&mut base, 1);
    assert_eq!(int(&mut base, "_ag_status", &[]), 0);
    assert!(approx(
        float(&mut base, "ag_world", &[Arg::Int(1), Arg::Int(0)]),
        19.5,
        1e-3
    ));
    assert_eq!(
        int(&mut base, "ag_visible", &[Arg::Int(3)]),
        1,
        "overlap snapshot ok"
    );
    assert!(float(&mut base, "ag_local", &[Arg::Int(5), Arg::Int(0)]).is_finite());
    set_action(&mut base, 2, 1, 0);
    tick(&mut base, 2);
    assert!(approx(
        float(&mut base, "ag_world", &[Arg::Int(1), Arg::Int(0)]),
        19.5,
        1e-3
    ));
}
