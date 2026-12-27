use super::*;
use WorldPointer::*;

const BUDGET: &str = r#"
fn command(ctx str) str {
    let id = node2d.self_id()
    let balance = state.get_i32(id, "funds", 0)
    if balance == 0 {
        let a = state.set_i32(id, "result", 6)
        return ""
    }
    let b = state.set_i32(id, "funds", balance - 1)
    let c = state.set_i32(id, "result", 0)
    return ""
}
fn tick(ctx str) str {
    return ""
}
"#;

fn project(p: &mut Value) {
    p["viewport"] = json!([1024, 704]);
    p["simulation"]["initial"] = json!({
        "funds":2,"alloy":0,"count":0,"result":0,
        "size/1":2,"size/2":1,"size/3":2,
        "cost/1":1,"cost/2":1,"cost/3":1,
        "alloy_cost/1":0,"alloy_cost/2":0,"alloy_cost/3":0
    });
    p["simulation"]["world_input"] = json!({
        "bounds":[-8,-8,24,24],"footprint":[2,2],"command":"add2",
        "min_zoom":0.5,"max_zoom":4,
        "display":{"owner_prefix":"owner/","atlas":"a",
            "built_rect":[0,0,16,16],"preview_rect":[0,0,16,16]},
        "builder":{"remove_command":"delta","tools":[
            {"command":"add2","label":"A","rect":[0,0,16,16]},
            {"command":"triple","label":"B","rect":[0,0,16,16]},
            {"command":"sub4","label":"C","rect":[0,0,16,16]}
        ]}
    });
}

#[test]
fn builder_projects_pending_commands_without_consuming_or_recording_them() {
    let mut s = load(project, BUDGET).unwrap();
    s.set_fixed_diagnostics(false, true);
    s.fixed_key("key_2").unwrap();
    point(
        &mut s,
        &[
            cursor(60., 130.),
            LeftDown,
            LeftUp,
            cursor(170., 130.),
            LeftDown,
            cursor(560., 130.),
        ],
    );
    for _ in 0..2 {
        let h = s.builder_view().unwrap().unwrap();
        assert_eq!((h.selected, h.funds, h.valid, h.reason), (1, 2, 1, Some(6)));
        assert!(h.total >= 3);
        assert_eq!(h.previews[0].reason, 0);
        assert!(h.previews[1..].iter().all(|p| p.reason == 6));
    }
    point(
        &mut s,
        &[Cancel, LeftUp, cursor(290., 170.), LeftDown, LeftUp],
    );
    s.run_fixed_action(&A::AdvanceTicks { steps: 1 }).unwrap();
    let r = s.fixed_report().unwrap();
    assert_eq!(r.state["funds"], 0);
    assert_eq!(
        r.trace[0]
            .commands
            .iter()
            .map(|c| c.seq)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
}

#[test]
fn builder_selection_cancels_stroke_and_reset_restores_first_tool() {
    let mut s = load(project, BUDGET).unwrap();
    point(
        &mut s,
        &[cursor(200., 130.), LeftDown, cursor(884., 335.), LeftUp],
    );
    let h = s.builder_view().unwrap().unwrap();
    assert_eq!((h.hovered, h.selected, h.total), (Some(1), 0, 0));
    point(
        &mut s,
        &[LeftDown, LeftUp, cursor(240., 110.), Wheel { lines: 1. }],
    );
    let h = s.builder_view().unwrap().unwrap();
    assert_eq!((h.selected, h.total, h.previews[0].size), (1, 1, 1));
    s.fixed_key("key_3").unwrap();
    assert_eq!(s.builder_view().unwrap().unwrap().previews[0].size, 2);
    point(&mut s, &[LeftDown]);
    s.fixed_key("key_4").unwrap();
    point(&mut s, &[LeftUp]);
    s.run_fixed_action(&A::AdvanceTicks { steps: 1 }).unwrap();
    assert!(s.fixed_report().unwrap().trace[0].commands.is_empty());
    s.run_fixed_action(&A::ResetSession).unwrap();
    let h = s.builder_view().unwrap().unwrap();
    assert_eq!((h.selected, h.total, h.reason), (0, 0, None));
    assert!(camera_probe().builder_view().unwrap().is_none());
}

#[test]
fn builder_rejects_ambiguous_commands_missing_costs_and_invalid_icons() {
    for i in 0..3 {
        let err = load(
            |p| {
                project(p);
                let s = &mut p["simulation"];
                match i {
                    0 => s["world_input"]["builder"]["tools"][1]["command"] = json!("delta"),
                    1 => {
                        s["initial"].as_object_mut().unwrap().remove("alloy_cost/3");
                    }
                    _ => s["world_input"]["builder"]["tools"][2]["rect"] = json!([0, 0, 0, 16]),
                }
            },
            BUDGET,
        )
        .err()
        .unwrap();
        assert!(
            err.contains(["builder tool", "alloy_cost/3", "world display"][i]),
            "{err}"
        );
    }
}
