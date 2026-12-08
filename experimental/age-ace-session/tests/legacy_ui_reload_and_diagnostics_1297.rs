//! PLAN-1297 Phase 2 (Batch B): Hot-reload, multi-module closure updates,
//! atomic rollback on broken edits, and named diagnostic error contracts
//! migrated from legacy `auto-ui-runtime` into pure AGE (`age-ace-session`).

use ace_core::source::age_component::ScenarioOp;
use age_ace_session::AgeSession;

const V1: &str = r#"
node App {
    model { count int = 10 }
    on Tick { count = count + 1 }
    view { text "v1" {} }
}
"#;

const V2: &str = r#"
node App {
    model { count int = 42 }
    on Tick { count = count + 2 }
    view { text "v2" {} }
}
"#;

#[test]
fn p1297_reload_update_body_preserves_pid_and_updates_model() {
    let mut s = AgeSession::open(V1, 1).expect("open");
    let pid = s.pid();
    assert_eq!(s.observe().unwrap().components[0].instance_states[0], vec![10]);
    let bg = s.update_body(V2).expect("update_body");
    assert_eq!(bg, 1);
    assert_eq!(s.pid(), pid);
    assert_eq!(s.observe().unwrap().components[0].instance_states[0], vec![42]);
}

#[test]
fn p1297_reload_preserves_open_time_scenario_ops() {
    let ops = vec![ScenarioOp::Tick { instance: 0 }; 3];
    let mut s = AgeSession::open_with(V1, 1, ops).expect("open_with");
    assert_eq!(s.observe().unwrap().components[0].instance_states[0], vec![13]);
    s.update_body(V2).expect("reload preserves 3 ticks");
    assert_eq!(s.observe().unwrap().components[0].instance_states[0], vec![48]);
}

#[test]
fn p1297_reload_syntax_error_rolls_back_atomically() {
    let mut s = AgeSession::open(V1, 1).expect("open");
    let err = s.update_body("node Broken { view { text } }").unwrap_err();
    assert!(err.iter().any(|d| d.starts_with("source.")), "{err:?}");
    assert_eq!(s.body_generation(), 0);
    assert_eq!(s.observe().unwrap().components[0].instance_states[0], vec![10]);
}

#[test]
fn p1297_reload_type_error_rolls_back_then_recovers() {
    let mut s = AgeSession::open(V1, 1).expect("open");
    let bad = r#"
node App {
    model { count int = "not_an_int" }
    view { text "bad" {} }
}
"#;
    assert!(s.update_body(bad).is_err());
    assert_eq!(s.body_generation(), 0);
    assert_eq!(s.observe().unwrap().components[0].instance_states[0], vec![10]);
    assert_eq!(s.update_body(V2).expect("recover"), 1);
    assert_eq!(s.observe().unwrap().components[0].instance_states[0], vec![42]);
}

#[test]
fn p1297_reload_multi_module_open_and_update_module() {
    let mods_v1 = vec![
        ("helper".to_string(), "pub fn base() int { return 20 }\n".to_string()),
        ("main".to_string(), "use helper: base\nnode App {\n    model { v int = 20 }\n    view { text \"m\" {} }\n}\n".to_string()),
    ];
    let mut s = AgeSession::open_modules(&mods_v1, "main", 1, vec![]).expect("open_modules");
    assert_eq!(s.module_ids(), vec!["helper".to_string(), "main".to_string()]);
    let bg = s.update_module("main", "node App {\n    model { v int = 42 }\n    view { text \"m2\" {} }\n}\n").expect("update_module");
    assert_eq!(bg, 1);
    assert_eq!(s.observe().unwrap().components[0].instance_states[0], vec![42]);
}

#[test]
fn p1297_reload_unknown_module_id_rejected() {
    let mut s = AgeSession::open(V1, 1).expect("open");
    let err = s.update_module("nonexistent", V2).unwrap_err();
    assert!(!err.is_empty());
    assert_eq!(s.body_generation(), 0);
}

#[test]
fn p1297_reload_missing_entry_in_modules_rejected() {
    let mods = vec![("only".to_string(), V1.to_string())];
    assert!(AgeSession::open_modules(&mods, "missing_entry", 1, vec![]).is_err());
}

#[test]
fn p1297_reload_duplicate_module_id_rejected() {
    let mods = vec![
        ("main".to_string(), V1.to_string()),
        ("main".to_string(), V2.to_string()),
    ];
    assert!(AgeSession::open_modules(&mods, "main", 1, vec![]).is_err());
}

#[test]
fn p1297_diag_empty_source_has_zero_components() {
    let s = AgeSession::open("", 1).expect("empty package opens with 0 components");
    assert_eq!(s.component_count(), 0);
}

#[test]
fn p1297_diag_unclosed_brace_rejected_with_source_code() {
    let err = AgeSession::open("node Unclosed {\n    model { x int = 1\n", 1).err().expect("err");
    assert!(err.iter().any(|d| d.starts_with("source.")), "{err:?}");
}

#[test]
fn p1297_diag_out_of_bounds_component_index_fails_cleanly() {
    let s = AgeSession::open(V1, 1).expect("open");
    assert!(s.observe_component(99).is_err());
    assert!(s.exits_of(99).is_err());
}

#[test]
fn p1297_diag_out_of_bounds_instance_does_not_mutate_instance_zero() {
    let mut s = AgeSession::open(V1, 1).expect("open");
    let _ = s.tick_instance(5, 1);
    assert_eq!(s.observe().unwrap().components[0].instance_states[0], vec![10]);
}

#[test]
fn p1297_diag_update_body_while_stopped_or_resumed() {
    let mut s = AgeSession::open(V1, 1).expect("open");
    s.stop().expect("stop");
    assert!(s.update_body(V2).is_err());
    s.restart().expect("restart");
    assert!(s.update_body(V2).is_ok());
}

#[test]
fn p1297_diag_no_node_source_has_zero_components() {
    let s = AgeSession::open("fn helper() int { return 1 }\n", 1).expect("fn-only package opens");
    assert_eq!(s.component_count(), 0);
}
