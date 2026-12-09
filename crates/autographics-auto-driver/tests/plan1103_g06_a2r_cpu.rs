//! PLAN-1103: G06 layout-a CPU oracle replay through the A2R world.
//!
//! Reproduces the receipt's independent f32 interaction oracle and the V05
//! budget/33rd-call negative control on the A2R generated world (not the AC
//! interpreter lane).

use std::path::PathBuf;

use ace_native::acmod::generated_world::{Frame, ScalarKind};
use autographics_auto_driver::authoring::{
    behavior::{Api, SourceSnapshot},
    play::{
        a2r_world::{A2rWorld, Arg},
        Play,
    },
};

const DT: f32 = 1.0 / 60.0;
const SUPPORT: f32 = 0.502;

fn extra_frames() -> Vec<(&'static str, Frame)> {
    let f =
        |args: &'static [ScalarKind], result: Option<ScalarKind>| Frame::Scalar { args, result };
    vec![
        ("probe_extra", f(&[], Some(ScalarKind::Int))),
        ("probe_fault", f(&[], Some(ScalarKind::Int))),
        (
            "ag_world",
            f(&[ScalarKind::Int, ScalarKind::Int], Some(ScalarKind::Float)),
        ),
        (
            "ag_local",
            f(&[ScalarKind::Int, ScalarKind::Int], Some(ScalarKind::Float)),
        ),
    ]
}

fn open(tag: &str) -> A2rWorld {
    let root = std::env::var_os("AGE_EXAMPLES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/age-examples"));
    let base = root.join("examples/g06-character2d/2d/generated/layout-a");
    let world = std::fs::read(base.join("world.at")).expect("world");
    let mut snap = SourceSnapshot::from_bytes_for(&base.join("world.at"), world, Api::CharacterV1)
        .expect("admission");
    snap.source.push_str(
        "\nfn probe_extra() int {return ag_action_held(1)}\n\
         fn probe_fault() int {return _ag_error}\n",
    );
    let out = PathBuf::from(format!("D:/autostack/plan-artifacts/plan-1103/{tag}"));
    let _ = std::fs::remove_dir_all(&out);
    Play::prebuild_a2r_with(&snap, &out, &extra_frames()).expect("build");
    Play::open_a2r_with(&snap, &out, &extra_frames()).expect("open")
}

fn call(w: &mut A2rWorld, name: &str, args: &[Arg]) {
    w.invoke(name, args).expect("invoke");
}

fn int(w: &mut A2rWorld, name: &str, args: &[Arg]) -> i32 {
    w.invoke(name, args)
        .expect("invoke")
        .and_then(|v| match v {
            Arg::Int(v) => Some(v),
            _ => None,
        })
        .expect("int")
}

fn float(w: &mut A2rWorld, name: &str, args: &[Arg]) -> f32 {
    w.invoke(name, args)
        .expect("invoke")
        .and_then(|v| match v {
            Arg::Float(v) => Some(v),
            _ => None,
        })
        .expect("float")
}

fn seed(w: &mut A2rWorld) {
    call(w, "main", &[]);
    call(w, "_ag_reset", &[Arg::Int(1), Arg::Int(-1), Arg::Int(-1)]);
    call(w, "_ag_spatial_reset", &[Arg::Int(5)]);
    let rows: [(i32, i32, [f32; 3], [f32; 3]); 5] = [
        (1, 2, [-0.4, 0.5, 0.0], [0.4, 1.5, 0.0]),
        (1, 2, [-4.0, -1.0, 0.0], [16.0, 0.0, 0.0]),
        (1, 2, [14.0, 0.0, 0.0], [15.0, 3.0, 0.0]),
        (1, 2, [7.0, 0.0, 0.0], [9.0, 0.75, 0.0]),
        (1, 2, [-4.5, 0.0, 0.0], [-3.5, 1.0, 0.0]),
    ];
    for (n, (kind, dim, lo, hi)) in rows.iter().enumerate() {
        call(
            w,
            "_ag_identity",
            &[
                Arg::Int(n as i32 + 1),
                Arg::Int(*kind),
                Arg::Int(*dim),
                Arg::Int(-1),
            ],
        );
        call(w, "_ag_visibility", &[Arg::Int(1)]);
        call(w, "_ag_bind_resource", &[Arg::Int(0)]);
        for v in [0., 0., 0., 1., 1., 1., 0., 0., 1., 1., 1., 0.] {
            call(w, "_ag_append_field", &[Arg::Float(v)]);
        }
        for (i, v) in [1.0, lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]
            .iter()
            .enumerate()
        {
            call(
                w,
                "_ag_spatial_config",
                &[Arg::Int((n * 7 + i) as i32), Arg::Float(*v)],
            );
        }
    }
    for n in 0..5 {
        call(
            w,
            "_ag_char_map",
            &[Arg::Int(n as i32 + 1), Arg::Int(n as i32)],
        );
    }
    call(w, "_ag_start", &[]);
}

fn oracle() -> Vec<[f32; 2]> {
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
        out.push([x, y]);
    }
    vy = 8.0 - 20.0 * DT;
    y += vy * DT;
    x += 4.0 * DT;
    out.push([x, y]);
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
        out.push([x, y]);
    }
    for _ in 0..10 {
        out.push([x, y]);
    }
    for _ in 0..3 {
        out.push([x, y]);
    }
    out
}

#[test]
fn p1103_g06_layout_a_cpu_oracle_and_budget_a2r() {
    let mut w = open("g06-cpu-world");
    seed(&mut w);
    assert_eq!(int(&mut w, "probe_fault", &[]), 0, "freeze clean");
    let sim = oracle();
    let flight_end = 31 + (sim.len() as i32 - 31 - 13);
    let mut max_err = 0.0f32;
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
        call(
            &mut w,
            "_ag_char_input",
            &[Arg::Int(held), Arg::Int(pressed)],
        );
        if let Err(e) = w.invoke("_ag_tick", &[Arg::Int(step), Arg::Float(DT)]) {
            panic!("tick {step}: {e}");
        }
        let got = [
            float(&mut w, "ag_world", &[Arg::Int(0), Arg::Int(0)]),
            float(&mut w, "ag_world", &[Arg::Int(0), Arg::Int(1)]),
        ];
        // `ag_world` reports the node-local offset; the scene node keeps its
        // declared translation [0,1,0], so world y = local y + 1.
        let e = (got[0] - want[0]).abs().max((got[1] + 1.0 - want[1]).abs());
        max_err = max_err.max(e);
    }
    assert!(max_err < 1e-3, "full-interaction max err {max_err}");
    assert_eq!(int(&mut w, "probe_fault", &[]), 0, "full interaction clean");

    // V05: the walk tick charges exactly 30 of the original 32 budget; the
    // 33rd charged call faults 10 with no budget raise.
    call(&mut w, "_ag_char_input", &[Arg::Int(2), Arg::Int(0)]);
    call(
        &mut w,
        "_ag_tick",
        &[Arg::Int(sim.len() as i32 + 1), Arg::Float(DT)],
    );
    assert_eq!(
        int(&mut w, "probe_fault", &[]),
        0,
        "walk tick within budget"
    );
    for _ in 0..2 {
        let _ = w.invoke("probe_extra", &[]);
    }
    assert_eq!(
        int(&mut w, "probe_fault", &[]),
        0,
        "32nd charged call accepted"
    );
    let _ = w.invoke("probe_extra", &[]);
    assert_eq!(
        int(&mut w, "probe_fault", &[]),
        10,
        "33rd charged call faults 10"
    );
}
