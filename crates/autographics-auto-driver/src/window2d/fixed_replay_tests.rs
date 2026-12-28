// PLAN-001: exercise the real project loader, AutoVM and scheduling entry points.

use super::*;
use serde_json::{json, Value};
use std::time::Duration;
use Game2dAction as A;

#[path = "builder_tests.rs"]
mod builder_tests;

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

fn camera_probe() -> Window2dSession {
    load(
        |p| {
            p["simulation"]["world_input"] = json!({
                "bounds":[-8,-8,24,24],"footprint":[2,2],"command":"add2",
                "min_zoom":0.5,"max_zoom":4
            });
            p["base_viewport"] = json!([320, 240]);
            p["stretch_mode"] = json!("canvas_items");
            p["stretch_aspect"] = json!("keep");
            p["ui_tree"] = json!({"skin":{"modals":["dialog"]},"root":{
                "id":"root","anchor":"full_rect","kind":{"type":"panel"},
                "children":[
                    {"id":"button","anchor":"center","min_size":[50,30],"focus_mode":"all",
                     "kind":{"type":"button","label":"Hold","action_id":"pause"}},
                    {"id":"dialog","visible":false,"kind":{"type":"panel"}}
                ]
            }});
        },
        SCRIPT,
    )
    .unwrap()
}

fn cursor(x: f32, y: f32) -> WorldPointer {
    WorldPointer::Move { position: [x, y] }
}

fn point(s: &mut Window2dSession, inputs: &[WorldPointer]) {
    for &event in inputs {
        s.run_fixed_action(&A::WorldPointer { event }).unwrap();
    }
}

#[test]
fn world_camera_zoom_and_pick_after_resize() {
    use WorldPointer::*;
    for [width, height] in [[320, 240], [640, 480], [960, 480]] {
        let mut s = camera_probe();
        s.world_resize([width, height]);
        let (w, h) = (width as f32, height as f32);
        let (x, y) = (w * 0.32, h * 0.27);
        let anchor = [
            s.cam.left + x / w * s.cam.width,
            s.cam.top + y / h * s.cam.height,
        ];
        point(&mut s, &[cursor(x, y), Wheel { lines: 1.0 }]);
        assert!(((anchor[0] - s.cam.left) / s.cam.width * w - x).abs() <= 1.0);
        assert!(((anchor[1] - s.cam.top) / s.cam.height * h - y).abs() <= 1.0);
        point(&mut s, &[LeftDown, LeftUp]);
        s.run_fixed_action(&A::AdvanceTicks { steps: 1 }).unwrap();
        let r = s.fixed_report().unwrap();
        let arg = (anchor[1].floor() as i32 + 128) * 256 + anchor[0].floor() as i32 + 128;
        assert_eq!(r.trace[0].commands.len(), 1);
        assert_eq!(r.trace[0].commands[0].arg, Some(arg));
        point(&mut s, &[Wheel { lines: 100.0 }]);
        assert!((s.cam.height - 1.5).abs() < 0.001);
        point(&mut s, &[Wheel { lines: -100.0 }]);
        assert!((s.cam.height - 12.0).abs() < 0.001);
    }
}

#[test]
fn world_camera_pan_clamps_and_cancels() {
    use WorldPointer::*;
    let mut s = camera_probe();
    point(
        &mut s,
        &[cursor(20., 20.), MiddleDown, cursor(60., 60.), MiddleUp],
    );
    assert_eq!([s.cam.left, s.cam.top], [-1., -1.]);
    // A diagonal straight across the button cancels the pan, even if
    // coalesced to one move. Go around it to test the same corner limit.
    point(
        &mut s,
        &[cursor(10., 10.), MiddleDown, cursor(310., 220.), MiddleUp],
    );
    assert_eq!([s.cam.left, s.cam.top], [-1., -1.]);
    for _ in 0..3 {
        point(
            &mut s,
            &[
                cursor(10., 10.),
                MiddleDown,
                cursor(310., 10.),
                cursor(310., 220.),
                MiddleUp,
            ],
        );
    }
    assert_eq!([s.cam.left, s.cam.top], [-8., -8.]);
    point(
        &mut s,
        &[
            cursor(10., 10.),
            MiddleDown,
            Leave,
            cursor(310., 220.),
            MiddleUp,
        ],
    );
    assert_eq!([s.cam.left, s.cam.top], [-8., -8.]);
    let r = s.fixed_report().unwrap();
    assert_eq!(
        serde_json::to_value(r.recording).unwrap()["events"],
        json!([])
    );
}

#[test]
fn world_drag_deduplicates_stages_and_replays() {
    use WorldPointer::*;
    let mut s = camera_probe();
    point(
        &mut s,
        &[
            cursor(300., 40.),
            LeftDown,
            cursor(50., 40.),
            cursor(300., 40.),
        ],
    );
    s.run_fixed_action(&A::AdvanceTicks { steps: 1 }).unwrap();
    assert!(s.fixed_report().unwrap().trace[0].commands.is_empty());
    point(&mut s, &[LeftUp, LeftUp]);
    s.run_fixed_action(&A::AdvanceTicks { steps: 1 }).unwrap();
    let r = s.fixed_report().unwrap();
    assert_eq!(r.trace[1].commands.len(), 4);
    for (i, x) in [7, 5, 3, 1].into_iter().enumerate() {
        assert_eq!(
            r.trace[1].commands[i],
            FixedCommand {
                action: "add2".into(),
                arg: Some(129 * 256 + 128 + x),
                session: 1,
                target_tick: 2,
                seq: i as u64 + 1
            }
        );
    }
    assert_eq!(r.state["q"], 10);
    let mut replay = camera_probe();
    replay.replay_fixed(r.recording).unwrap();
    assert_eq!(r.trace, replay.fixed_report().unwrap().trace);
}

#[test]
fn world_drag_ui_cancel_and_legacy_isolation() {
    use WorldPointer::*;
    let mut s = camera_probe();
    point(&mut s, &[LeftDown, cursor(30., 40.), LeftUp]);
    for cancel in [Cancel, Leave, cursor(160., 120.)] {
        point(
            &mut s,
            &[
                cursor(30., 40.),
                LeftDown,
                cancel,
                cursor(150., 40.),
                LeftUp,
            ],
        );
    }
    point(&mut s, &[cursor(30., 40.), LeftDown]);
    s.world_resize([640, 240]);
    point(
        &mut s,
        &[
            cursor(200., 40.),
            LeftUp,
            cursor(20., 40.),
            LeftDown,
            cursor(200., 40.),
            LeftUp,
        ],
    );
    s.ui_tree.as_mut().unwrap().set_visible("dialog", true);
    point(
        &mut s,
        &[cursor(240., 40.), Wheel { lines: 1. }, LeftDown, LeftUp],
    );
    s.ui_tree.as_mut().unwrap().set_visible("dialog", false);
    point(
        &mut s,
        &[
            cursor(320., 120.),
            Wheel { lines: 1. },
            LeftDown,
            cursor(240., 40.),
            LeftUp,
        ],
    );
    assert_eq!(s.cam.height, 6.0);
    assert!(s.fixed_report().unwrap().paused);
    s.run_fixed_action(&A::SingleStep).unwrap();
    assert!(s.fixed_report().unwrap().trace[0].commands.is_empty());
    point(&mut s, &[cursor(250., 40.), LeftDown]);
    s.run_fixed_action(&A::ResetSession).unwrap();
    point(&mut s, &[cursor(280., 40.), LeftUp]);
    s.run_fixed_action(&A::AdvanceTicks { steps: 1 }).unwrap();
    assert!(s.fixed_report().unwrap().trace[1].commands.is_empty());
    let mut old = probe();
    assert!(!old.has_world_input());
    assert!(old.world_pointer(LeftDown).is_err());
    assert!(load(
        |p| p["simulation"]["world_input"] = json!({
            "bounds":[0,0,129,8],"footprint":[2,2],"command":"add2","min_zoom":0.5,"max_zoom":4
        }),
        SCRIPT
    )
    .err()
    .unwrap()
    .contains("world_input"));
}

#[test]
fn world_camera_letterbox_preserves_access_to_edges() {
    use WorldPointer::*;
    let mut s = camera_probe();
    s.world_resize([960, 480]);
    for _ in 0..3 {
        point(
            &mut s,
            &[cursor(165., 25.), MiddleDown, cursor(790., 25.), MiddleUp],
        );
    }
    point(
        &mut s,
        &[
            cursor(159., 25.),
            LeftDown,
            LeftUp,
            cursor(161., 25.),
            LeftDown,
            LeftUp,
        ],
    );
    for _ in 0..5 {
        point(
            &mut s,
            &[cursor(790., 25.), MiddleDown, cursor(165., 25.), MiddleUp],
        );
    }
    point(
        &mut s,
        &[
            cursor(799., 25.),
            LeftDown,
            LeftUp,
            cursor(800., 25.),
            LeftDown,
            LeftUp,
        ],
    );
    s.run_fixed_action(&A::AdvanceTicks { steps: 1 }).unwrap();
    let r = s.fixed_report().unwrap();
    let xs = r.trace[0]
        .commands
        .iter()
        .map(|c| c.arg.unwrap() % 256 - 128)
        .collect::<Vec<_>>();
    assert_eq!(xs, [-8, 23]);
}

#[test]
fn world_drag_disabled_button_blocks_world_until_hidden() {
    use WorldPointer::*;
    let mut s = camera_probe();
    s.ui_tree = Some(
        serde_json::from_value(json!({"root":{
            "id":"disabled","anchor":"center","min_size":[80,40],"focus_mode":"all",
            "kind":{"type":"button","label":"Hold","disabled":true,"action_id":"pause"}
        }}))
        .unwrap(),
    );
    point(
        &mut s,
        &[cursor(160., 120.), Wheel { lines: 1.0 }, LeftDown, LeftUp],
    );
    assert_eq!(s.cam.height, 6.0);
    s.run_fixed_action(&A::AdvanceTicks { steps: 1 }).unwrap();
    assert!(s.fixed_report().unwrap().trace[0].commands.is_empty());
    s.ui_tree.as_mut().unwrap().set_visible("disabled", false);
    point(&mut s, &[LeftDown, LeftUp]);
    s.run_fixed_action(&A::AdvanceTicks { steps: 1 }).unwrap();
    assert_eq!(s.fixed_report().unwrap().trace[1].commands.len(), 1);
}

#[test]
fn world_camera_startup_matches_window_and_validates_atlas() {
    use WorldPointer::*;
    let project = |p: &mut Value| {
        p["simulation"]["world_input"] = json!({
            "bounds":[-8,-8,24,24],"footprint":[2,2],"command":"add2",
            "min_zoom":0.5,"max_zoom":4
        });
        p["viewport"] = json!([640, 240]);
        p["base_viewport"] = json!([320, 240]);
        p["stretch_mode"] = json!("canvas_items");
        p["stretch_aspect"] = json!("keep");
    };
    let mut s = load(project, SCRIPT).unwrap();
    for i in 0..2 {
        assert_eq!([s.cam.left, s.cam.width], [-4., 16.]);
        point(&mut s, &[cursor(200., 40.), LeftDown, LeftUp]);
        s.run_fixed_action(&A::AdvanceTicks { steps: 1 }).unwrap();
        let r = s.fixed_report().unwrap();
        assert_eq!(r.trace[i].commands[0].arg, Some(129 * 256 + 129));
        s.world_resize([640, 240]);
    }
    for atlas in ["missing", "a"] {
        let err = load(
            |p| {
                project(p);
                p["simulation"]["world_input"]["display"] = json!({
                    "owner_prefix":"owner/","atlas":atlas,
                    "built_rect":[0,0,16,16],"preview_rect":[9999,0,16,16]
                });
            },
            SCRIPT,
        )
        .err()
        .unwrap();
        assert!(err.contains("world display"), "{err}");
    }
}

#[test]
fn world_drag_sparse_pointer_does_not_cross_ui() {
    use WorldPointer::*;
    let mut s = camera_probe();
    for (a, b) in [(80., 240.), (240., 80.)] {
        point(
            &mut s,
            &[cursor(a, 120.), LeftDown, cursor(b, 120.), LeftUp],
        );
    }
    point(
        &mut s,
        &[cursor(80., 40.), LeftDown, cursor(240., 40.), LeftUp],
    );
    s.run_fixed_action(&A::AdvanceTicks { steps: 1 }).unwrap();
    let r = s.fixed_report().unwrap();
    assert!(!r.paused);
    assert_eq!(
        r.trace[0]
            .commands
            .iter()
            .map(|c| c.arg)
            .collect::<Vec<_>>(),
        [2, 4, 6].map(|x| Some(129 * 256 + 128 + x))
    );
}

#[test]
fn world_drag_text_focus_blocks_until_cancel() {
    use WorldPointer::*;
    let mut s = load(
        |p| {
            p["simulation"]["world_input"] = json!({
                "bounds":[-8,-8,24,24],"footprint":[2,2],"command":"add2",
                "min_zoom":0.5,"max_zoom":4
            });
            p["ui_tree"] = json!({"root":{"id":"text","anchor":"center","focus_mode":"all",
            "kind":{"type":"line_edit"}}});
        },
        SCRIPT,
    )
    .unwrap();
    assert!(s.has_focused_line_edit());
    point(
        &mut s,
        &[
            cursor(160., 120.),
            LeftDown,
            LeftUp,
            cursor(20., 40.),
            Wheel { lines: 1. },
            LeftDown,
            LeftUp,
        ],
    );
    assert_eq!(s.cam.height, 6.);
    point(&mut s, &[Cancel, LeftDown, LeftUp]);
    assert!(!s.has_focused_line_edit());
    s.run_fixed_action(&A::AdvanceTicks { steps: 1 }).unwrap();
    assert_eq!(s.fixed_report().unwrap().trace[0].commands.len(), 1);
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
fn fixed_labels_keep_kv_and_legacy_text_independent() {
    let fixed = load(
        |p| {
            p["simulation"]["initial"] = json!({"q": -3, "ore.铁": 0});
            p["initial_kv"] = json!({"q": "7", "literal": "{fixed.q}"});
        },
        SCRIPT,
    )
    .unwrap();
    assert_eq!(
        fixed.expand_ui_template("数 {fixed.q}/{kv.q} {fixed.ore.铁}[{fixed.missing}]{kv.literal}"),
        "数 -3/7 0[]{fixed.q}"
    );
    assert_eq!(
        fixed.expand_ui_template("{fixed.}{fixed.bad{fixed.q}{fixed.q}{fixed.incomplete"),
        "{fixed.}{fixed.bad-3-3{fixed.incomplete"
    );
    let legacy = load(
        |p| {
            let object = p.as_object_mut().unwrap();
            object.remove("simulation");
            object.remove("auto_scripts");
            object.insert("initial_kv".into(), json!({"q": "regular"}));
        },
        SCRIPT,
    )
    .unwrap();
    assert_eq!(
        legacy.expand_ui_template("{fixed.q}/{kv.q}"),
        "{fixed.q}/regular"
    );
}

#[test]
fn fixed_labels_read_commits_across_pause_replay_and_reset() {
    let new_session = || {
        load(|p| p["simulation"]["initial"] = json!({"q": 4}), SCRIPT).unwrap()
    };
    let mut s = new_session();
    s.run_fixed_action(&A::Pause).unwrap();
    s.run_fixed_action(&cmd(1, 1, "add2")).unwrap();
    s.feed_fixed(Duration::from_secs(1)).unwrap();
    assert_eq!(s.expand_ui_template("{fixed.q}"), "4");
    s.run_fixed_action(&A::SingleStep).unwrap();
    let before = s.fixed_report().unwrap();
    assert_eq!(s.expand_ui_template("{fixed.q}"), "7");
    let after = s.fixed_report().unwrap();
    assert_eq!(before.recording, after.recording);
    assert_eq!(before.trace, after.trace);
    assert_eq!((after.tick, after.paused, after.state["q"]), (1, true, 7));
    let mut playback = new_session();
    playback.replay_fixed(after.recording).unwrap();
    assert_eq!(playback.expand_ui_template("{fixed.q}"), "7");
    s.run_fixed_action(&A::ResetSession).unwrap();
    assert_eq!(s.expand_ui_template("{fixed.q}"), "4");
}

#[test]
fn fixed_labels_exclude_failed_batch_writes() {
    let mut s = probe();
    s.run_fixed_action(&A::AdvanceTicks { steps: 1 }).unwrap();
    s.run_fixed_action(&cmd(1, 2, "add2")).unwrap();
    // The next command lacks the argument required by the Auto hook.
    s.run_fixed_action(&cmd(2, 2, "delta")).unwrap();
    assert!(s.feed_fixed(Duration::from_nanos(NS)).is_err());
    let report = s.fixed_report().unwrap();
    assert_eq!(report.error.unwrap().staged["q"], 3);
    assert_eq!((report.tick, report.state["q"]), (1, 1));
    assert_eq!(s.expand_ui_template("{fixed.q}"), "1");
    s.run_fixed_action(&A::ResetSession).unwrap();
    assert_eq!(s.expand_ui_template("[{fixed.q}]"), "[]");
}

fn compare_fixed_frame(steps: u64, expected_tick: u64, dropped: u64) {
    let mut regular = probe();
    let mut batched = probe();
    for _ in 0..steps {
        regular.feed_fixed(Duration::from_nanos(NS)).unwrap();
    }
    batched.feed_fixed(Duration::from_nanos(steps * NS)).unwrap();
    let a = regular.fixed_report().unwrap();
    let b = batched.fixed_report().unwrap();
    assert_eq!((a.tick, a.dropped_ns, a.remainder_ns), (steps, 0, 0));
    assert_eq!(
        (b.tick, b.dropped_ns, b.remainder_ns),
        (expected_tick, u128::from(dropped), 0)
    );
    assert_eq!(regular.expand_ui_template("{fixed.q}"), steps.to_string());
    assert_eq!(batched.expand_ui_template("{fixed.q}"), expected_tick.to_string());
}

#[test]
fn fixed_labels_at_the_frame_limit() {
    compare_fixed_frame(4, 4, 0);
}

#[test]
fn fixed_labels_past_the_frame_limit() {
    compare_fixed_frame(5, 4, NS);
}

#[test]
fn fixed_labels_capped_frame_matches_single_steps_without_trace() {
    let mut live = probe();
    live.set_fixed_diagnostics(false, false);
    live.feed_fixed(Duration::from_nanos(10 * NS)).unwrap();
    let report = live.fixed_report().unwrap();
    assert_eq!((report.tick, report.dropped_ns), (4, u128::from(6 * NS)));
    assert!(report.trace.is_empty());
    let mut reference = probe();
    reference.run_fixed_action(&A::Pause).unwrap();
    for expected in 1..=4 {
        reference.run_fixed_action(&A::SingleStep).unwrap();
        assert_eq!(
            reference.expand_ui_template("{fixed.q}"),
            expected.to_string()
        );
    }
    assert_eq!(
        live.expand_ui_template("{fixed.q}"),
        reference.expand_ui_template("{fixed.q}")
    );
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
