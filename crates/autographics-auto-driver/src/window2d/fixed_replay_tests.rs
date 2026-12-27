// PLAN-001: exercise the real project loader, AutoVM and scheduling entry points.

use super::*;
use serde_json::{json, Value};
use std::time::Duration;
use Game2dAction as A;

const NS: u64 = 16_666_667;
const SCRIPT: &str = r#"
fn command(ctx str) str {
    let id = node2d.self_id()
    let q = state.get_i32(id, "q", 0)
    if ctx.contains("event=fixed_command:add2;") {
        let a = state.set_i32(id, "q", q + 2)
        return ""
    }
    if ctx.contains("event=fixed_command:triple;") {
        let b = state.set_i32(id, "q", q * 3)
        return ""
    }
    if ctx.contains("event=fixed_command:sub4;") {
        let c = state.set_i32(id, "q", q - 4)
        return ""
    }
    if ctx.contains("arg=-7;") {
        let e = state.set_i32(id, "q", q - 7)
        return ""
    }
    return "unexpected command"
}
fn tick(ctx str) str {
    let id = node2d.self_id()
    let q = state.get_i32(id, "q", 0)
    let d = state.set_i32(id, "q", q + 1)
    return ""
}
"#;

fn load(change: impl FnOnce(&mut Value), src: &str) -> Result<Window2dSession, String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("fixed_{}_{stamp}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    write_p10_meadow(&dir);
    let mut project = json!({
        "schema":"age.game2d/2","title":"probe","tilemap":"map.json","viewport":[320,240],
        "camera":{"left":0,"top":0,"width":8,"height":6},
        "player":{"spawn":[4,3],"atlas":"a","rect":[0,0,16,16],
                  "size":[1,1],"radius":0.25,"speed":1,"jump_impulse":1},
        "simulation":{"mode":"fixed_v1","commands":["add2","triple","sub4","delta"]},
        "auto_scripts":{"node_scripts":[{"node_name":"Probe","script":"p.at","typed_ffi":true,
            "on_fixed_command":"command","on_fixed_tick":"tick"}]}
    });
    change(&mut project);
    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&project).unwrap(),
    )
    .unwrap();
    fs::write(dir.join("p.at"), src).unwrap();
    let result = Window2dSession::load(&dir);
    fs::remove_dir_all(dir).unwrap();
    result
}

fn probe() -> Window2dSession {
    load(|_| {}, SCRIPT).unwrap()
}

fn cmd(seq: u64, target_tick: u64, action: &str) -> A {
    A::QueueCommand(FixedCommand {
        session: 1,
        seq,
        target_tick,
        action: action.into(),
        arg: None,
    })
}
fn start() -> Window2dSession {
    let mut s = probe();
    for action in [cmd(1, 3, "sub4"), cmd(2, 1, "add2"), cmd(3, 1, "triple")] {
        s.run_fixed_action(&action).unwrap();
    }
    s
}

#[test]
fn fixed_replay_schema() {
    let bad = |change: fn(&mut Value), why: &str| {
        let err = load(change, SCRIPT)
            .err()
            .expect("invalid project accepted");
        assert!(err.contains(why), "{err}");
    };
    bad(
        |p| {
            p["auto_scripts"]["node_scripts"][0]["on_fixed_tick"] = Value::Null;
        },
        "on_fixed_tick",
    );
    bad(
        |p| {
            let b = p["auto_scripts"]["node_scripts"][0].clone();
            p["auto_scripts"]["node_scripts"]
                .as_array_mut()
                .unwrap()
                .push(b);
        },
        "exactly one",
    );
    bad(
        |p| {
            p.as_object_mut().unwrap().remove("simulation");
        },
        "simulation.mode",
    );
    bad(
        |p| p["simulation"]["mode"] = json!("fixed_v2"),
        "simulation.mode",
    );
    bad(
        |p| p["auto_scripts"]["node_scripts"][0]["on_fixed_tick"] = json!("missing_tick"),
        "missing_tick",
    );
    bad(
        |p| p["simulation"]["commands"][0] = json!("a;seq=2"),
        "simulation.commands",
    );
    let mut s = probe();
    assert!(s
        .run_fixed_action(&A::Jump { impulse: None })
        .unwrap_err()
        .contains("legacy"));
    assert_eq!(s.fixed_ticks, 0);
}

#[test]
fn fixed_replay_frame_pacing() {
    let mut reference = start();
    reference
        .run_fixed_action(&A::AdvanceTicks { steps: 0 })
        .unwrap();
    assert!(reference.fixed_report().unwrap().trace.is_empty());
    reference
        .run_fixed_action(&A::AdvanceTicks { steps: 600 })
        .unwrap();
    let expected = reference.fixed_report().unwrap();
    assert_eq!(expected.trace.len(), 600);
    for (i, row) in expected.trace.iter().enumerate() {
        assert_eq!(row.tick, i as u64 + 1);
        assert_eq!(row.tick_calls, 1);
        assert_eq!(
            row.state["q"],
            if i < 2 { i as i32 + 7 } else { i as i32 + 3 }
        );
    }
    for frames in [300, 600, 1440] {
        let mut s = start();
        let mut prev = 0;
        for k in 1..=frames {
            let now = k * 600 * NS / frames;
            s.feed_fixed(Duration::from_nanos(now - prev)).unwrap();
            prev = now;
        }
        let got = s.fixed_report().unwrap();
        assert_eq!((got.tick, got.dropped_ns, got.remainder_ns), (600, 0, 0));
        assert_eq!(got.recording, expected.recording);
        assert_eq!(got.trace, expected.trace);
    }
}

#[test]
fn fixed_replay_overload() {
    let mut s = probe();
    for (elapsed, tick, dropped, remainder) in [
        (4 * NS, 4, 0, 0),
        (8_333_333, 4, 0, 8_333_333),
        (10 * NS, 8, 108_333_335, 0),
        (NS, 9, 108_333_335, 0),
        (4 * NS + 1, 13, 108_333_335, 1),
    ] {
        s.feed_fixed(Duration::from_nanos(elapsed)).unwrap();
        let r = s.fixed_report().unwrap();
        assert_eq!(
            (r.tick, r.dropped_ns, r.remainder_ns),
            (tick, dropped, remainder)
        );
        assert_eq!(r.state["q"], tick as i32);
    }
}

#[test]
fn fixed_replay_controls() {
    let mut s = start();
    s.feed_fixed(Duration::from_nanos(NS)).unwrap();
    s.run_fixed_action(&A::Pause).unwrap();
    s.feed_fixed(Duration::from_secs(2)).unwrap();
    let r = s.fixed_report().unwrap();
    assert_eq!((r.tick, r.state["q"], r.dropped_ns), (1, 7, 0));
    s.run_fixed_action(&A::SingleStep).unwrap();
    let r = s.fixed_report().unwrap();
    assert!(r.paused);
    assert_eq!((r.tick, r.state["q"]), (2, 8));
    s.run_fixed_action(&A::Resume).unwrap();
    s.feed_fixed(Duration::from_nanos(NS)).unwrap();
    assert_eq!(s.fixed_report().unwrap().state["q"], 5);
    s.run_fixed_action(&A::Pause).unwrap();
    s.run_fixed_action(&A::QueueCommand(FixedCommand {
        session: 1,
        seq: 4,
        target_tick: 4,
        action: "delta".into(),
        arg: Some(-7),
    }))
    .unwrap();
    s.run_fixed_action(&A::SingleStep).unwrap();
    assert_eq!(s.fixed_report().unwrap().state["q"], -1);
    s.run_fixed_action(&cmd(5, 5, "triple")).unwrap();
    s.run_fixed_action(&A::ResetSession).unwrap();
    let reset = s.fixed_report().unwrap();
    assert!(reset.state.is_empty() && !reset.paused);
    assert_eq!((reset.session, reset.tick), (2, 0));
    s.run_fixed_action(&A::AdvanceTicks { steps: 5 }).unwrap();
    let r = s.fixed_report().unwrap();
    assert_eq!(r.state["q"], 5);
    let mut fresh = probe();
    let bytes = serde_json::to_vec(&r.recording).unwrap();
    fresh
        .replay_fixed(serde_json::from_slice(&bytes).unwrap())
        .unwrap();
    let replay = fresh.fixed_report().unwrap();
    assert_eq!(replay.trace, r.trace);
    assert_eq!(replay.recording, r.recording);
    assert!(s
        .run_fixed_action(&cmd(1, 6, "add2"))
        .unwrap_err()
        .contains("stale"));
    assert!(fresh
        .run_fixed_action(&A::SingleStep)
        .unwrap_err()
        .contains("pause"));
}

#[test]
fn fixed_replay_fault_is_atomic() {
    let src = SCRIPT.replace(
        "let d =",
        r#"
            if ctx.contains("fixed_tick=3;") {
                let bad = state.set_i32(id, "q", 999)
                return "forbidden"
            }
            let d ="#,
    );
    let mut s = load(|_| {}, &src).unwrap();
    for action in [cmd(1, 3, "sub4"), cmd(2, 1, "add2"), cmd(3, 1, "triple")] {
        s.run_fixed_action(&action).unwrap();
    }
    assert!(s.feed_fixed(Duration::from_nanos(4 * NS)).is_err());
    assert!(s.feed_fixed(Duration::from_secs(1)).is_err());
    let r = s.fixed_report().unwrap();
    assert_eq!((r.tick, r.state["q"], r.trace.len()), (2, 8, 2));
    let mut playback = load(|_| {}, &src).unwrap();
    assert!(playback.replay_fixed(r.recording).is_err());
    assert_eq!(playback.fixed_report().unwrap().trace, r.trace);
    let err = r.error.unwrap();
    assert_eq!(
        (err.tick, err.command_calls, err.tick_calls, err.staged["q"]),
        (3, 1, 1, 4)
    );
    s.run_fixed_action(&A::ResetSession).unwrap();
    s.feed_fixed(Duration::from_nanos(NS)).unwrap();
    assert_eq!(s.fixed_report().unwrap().state["q"], 1);
    s.run_fixed_action(&A::Pause).unwrap();
    s.run_fixed_action(&A::SingleStep).unwrap();
    assert!(s.run_fixed_action(&A::SingleStep).is_err());
    let mut again = load(|_| {}, &src).unwrap();
    assert!(again
        .replay_fixed(s.fixed_report().unwrap().recording)
        .is_err());
    let r = again.fixed_report().unwrap();
    assert_eq!(
        (r.session, r.tick, r.paused, r.error.unwrap().tick),
        (2, 2, true, 3)
    );
}
