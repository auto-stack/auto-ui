//! PLAN-1297 Phase 2 (Batch B): High-value UI state, multi-instance,
//! multi-component, view-exit, and resource regressions migrated from legacy
//! `auto-ui-runtime/src/ui_tests/` & `tests/` into pure AGE (`age-ace-session`),
//! with zero legacy `auto_ui_runtime` / `auto_lang_core::vm` dependencies.

use ace_core::source::age_package::{AgeViewExit, AgeViewRequest};
use age_ace_session::AgeSession;

fn field(s: &AgeSession, inst: usize, idx: usize) -> i32 {
    s.observe().unwrap().components[0].instance_states[inst][idx]
}

#[test]
fn p1297_ui_multi_field_model_initial_values() {
    let src = r#"
node Panel {
    model {
        width int = 320
        height int = 240
        selected int = 2
    }
    view { text "panel" {} }
}
"#;
    let s = AgeSession::open(src, 1).expect("open");
    assert_eq!(s.observe().unwrap().components[0].instance_states[0], vec![320, 240, 2]);
}

#[test]
fn p1297_ui_negative_and_zero_model_defaults() {
    let src = r#"
node Offset {
    model {
        dx int = -12
        dy int = 0
        dz int = 99
    }
    view { text "off" {} }
}
"#;
    let s = AgeSession::open(src, 1).expect("open");
    assert_eq!(s.observe().unwrap().components[0].instance_states[0], vec![-12, 0, 99]);
}

#[test]
fn p1297_ui_multi_instance_isolation_on_tick() {
    let src = r#"
node Counter {
    model { count int = 10 }
    on Tick { count = count + 1 }
    view { text "c" {} }
}
"#;
    let mut s = AgeSession::open(src, 3).expect("open 3 instances");
    s.tick_instance(1, 5).expect("tick inst 1");
    s.tick_instance(2, 2).expect("tick inst 2");
    assert_eq!(field(&s, 0, 0), 10);
    assert_eq!(field(&s, 1, 0), 15);
    assert_eq!(field(&s, 2, 0), 12);
}

#[test]
fn p1297_ui_multi_instance_isolation_on_send_to() {
    let src = r#"
node Toggle {
    model { active int = 0 }
    on Flip { active = 1 - active }
    view { text "t" {} }
}
"#;
    let mut s = AgeSession::open(src, 2).expect("open");
    s.send_to(0, "Flip").expect("flip 0");
    assert_eq!(field(&s, 0, 0), 1);
    assert_eq!(field(&s, 1, 0), 0);
    s.send_to(0, "Flip").expect("flip 0 back");
    assert_eq!(field(&s, 0, 0), 0);
}

#[test]
fn p1297_ui_multi_component_observation_and_targeted_send() {
    let src = r#"
node Header {
    model { clicks int = 0 }
    on Tap { clicks = clicks + 1 }
    view { text "hdr" {} }
}
node Footer {
    model { year int = 2026 }
    on Bump { year = year + 1 }
    view { text "ftr" {} }
}
"#;
    let mut s = AgeSession::open(src, 1).expect("open 2 components");
    assert_eq!(s.component_count(), 2);
    assert_eq!(s.component_names(), vec!["Header".to_string(), "Footer".to_string()]);
    s.send_to_component(0, 0, "Tap").expect("tap header");
    s.send_to_component(1, 0, "Bump").expect("bump footer");
    assert_eq!(s.observe_component(0).unwrap().instance_states[0], vec![1]);
    assert_eq!(s.observe_component(1).unwrap().instance_states[0], vec![2027]);
}

#[test]
fn p1297_ui_handler_arithmetic_and_conditional_clamp() {
    let src = r#"
node Slider {
    model { value int = 50 }
    on Step {
        if value < 60 {
            value = value + 15
        } else {
            value = 60
        }
    }
    view { text "s" {} }
}
"#;
    let mut s = AgeSession::open(src, 1).expect("open");
    s.send("Step").expect("step 1");
    assert_eq!(field(&s, 0, 0), 65);
    s.send("Step").expect("step 2 clamps");
    assert_eq!(field(&s, 0, 0), 60);
}

#[test]
fn p1297_ui_handler_loop_accumulation() {
    let src = r#"
node Batch {
    model { sum int = 0 }
    on Sum5 {
        for i in 1..6 {
            sum = sum + i
        }
    }
    view { text "b" {} }
}
"#;
    let mut s = AgeSession::open(src, 1).expect("open");
    s.send("Sum5").expect("sum5");
    assert_eq!(field(&s, 0, 0), 15);
}

#[test]
fn p1297_ui_exit_view_only_matches_ui_request() {
    let src = "node V { view { text \"v\" {} } }\n";
    let s = AgeSession::open(src, 0).expect("open");
    assert_eq!(s.exit(), AgeViewExit::View);
    assert_eq!(s.exits(), vec![AgeViewExit::View]);
    assert_eq!(
        s.request_layout(AgeViewRequest::Ui { width: 1024, height: 768, widget_host: false }).unwrap(),
        AgeViewExit::View
    );
}

#[test]
fn p1297_ui_exit_view_portrait_and_landscape_exits() {
    let src = r#"
node Responsive {
    view { text "default" {} }
    view-portrait { text "portrait" {} }
}
"#;
    let s = AgeSession::open(src, 0).expect("open");
    assert_eq!(s.exits(), vec![AgeViewExit::View, AgeViewExit::ViewPortrait]);
    assert_eq!(
        s.request_layout(AgeViewRequest::Ui { width: 400, height: 800, widget_host: false }).unwrap(),
        AgeViewExit::ViewPortrait
    );
    assert_eq!(
        s.request_layout(AgeViewRequest::Ui { width: 1200, height: 800, widget_host: false }).unwrap(),
        AgeViewExit::View
    );
}

#[test]
fn p1297_ui_exit_2d_scene_rejects_ui_request_cleanly() {
    let src = "node Canvas {\n    view-2d {\n        shape2d r { kind: quad }\n    }\n}\n";
    let s = AgeSession::open(src, 0).expect("open 2d");
    assert_eq!(s.exits(), vec![AgeViewExit::View2d]);
    let err = s.request_layout(AgeViewRequest::Ui { width: 800, height: 600, widget_host: false }).unwrap_err();
    assert_eq!(err.code, "source.age.exit-unavailable");
}

#[test]
fn p1297_ui_exit_3d_scene_accepts_3d_request() {
    let src = "node Stage {\n    view-3d {\n        group3d m {}\n    }\n}\n";
    let s = AgeSession::open(src, 0).expect("open 3d");
    assert_eq!(s.exits(), vec![AgeViewExit::View3d]);
    assert_eq!(
        s.request_layout(AgeViewRequest::Scene3d).unwrap(),
        AgeViewExit::View3d
    );
}

#[test]
fn p1297_ui_resources_material2d_exposed() {
    let src = r#"
let accent = material2d.color(0.2, 0.4, 0.8, 1.0)
let bg = material2d.color(0.1, 0.1, 0.1, 1.0)
node Styled {
    view { text "styled" {} }
}
"#;
    let s = AgeSession::open(src, 0).expect("open");
    let res = s.resources();
    assert_eq!(res.len(), 2);
    assert_eq!(res[0].0, "accent");
    assert_eq!(res[0].1, "Material2D");
    assert_eq!(res[1].0, "bg");
}

#[test]
fn p1297_ui_nested_view_tree_and_exits_of_component() {
    let src = r#"
node Nested {
    view {
        col {
            row {
                text "left" {}
                text "right" {}
            }
        }
    }
}
"#;
    let s = AgeSession::open(src, 1).expect("open nested view");
    assert_eq!(s.exits_of(0).unwrap(), vec![AgeViewExit::View]);
}

#[test]
fn p1297_ui_lifecycle_budget_invariant_across_scales() {
    let src = "node N {\n    view { text \"x\" {} }\n    view-portrait { text \"p\" {} }\n}\n";
    let s = AgeSession::open(src, 1).expect("open");
    let b1 = s.lifecycle(1, 1).unwrap();
    let b2 = s.lifecycle(60, 60).unwrap();
    assert_eq!((b1.starts, b1.ticks, b1.frames), (1, 1, 1));
    assert_eq!((b2.starts, b2.ticks, b2.frames), (1, 60, 60));
}

#[test]
fn p1297_ui_request_layout_for_specific_component() {
    let src = r#"
node UiOnly { view { text "u" {} } }
node SceneOnly { view-2d { shape2d q { kind: quad } } }
"#;
    let s = AgeSession::open(src, 1).expect("open");
    let ui = AgeViewRequest::Ui { width: 800, height: 600, widget_host: false };
    assert_eq!(s.request_layout_for(0, ui).unwrap(), AgeViewExit::View);
    assert!(s.request_layout_for(1, ui).is_err());
}
