//! PLAN-1297 Phase 2 (Batch B): Event dispatch, parameterized messages,
//! stop/restart identity, run/stop net-zero balance, and async ticket
//! regressions migrated from legacy `auto-ui-runtime` into pure AGE
//! (`age-ace-session`).

use ace_core::source::age_component::{InitialValue, ScenarioOp};
use age_ace_session::{AgeAsyncOutcome, AgeSession};

const COUNTER: &str = r#"
node Counter {
    msg Msg {
        Add(int)
        Reset
    }
    model {
        count int = 0
        last int = 0
    }
    on Tick { count = count + 1 }
    on {
        .Add(delta) -> {
            .count += delta
            .last = delta
        }
        .Reset -> {
            .count = 0
            .last = 0
        }
    }
    view { text "c" {} }
}
"#;

fn val(s: &AgeSession, idx: usize) -> i32 {
    s.observe().unwrap().components[0].instance_states[0][idx]
}

#[test]
fn p1297_ev_send_args_updates_multiple_fields() {
    let mut s = AgeSession::open(COUNTER, 1).expect("open");
    s.send_args("Add", &[InitialValue::Int(7)]).expect("Add(7)");
    assert_eq!((val(&s, 0), val(&s, 1)), (7, 7));
    s.send_args("Add", &[InitialValue::Int(5)]).expect("Add(5)");
    assert_eq!((val(&s, 0), val(&s, 1)), (12, 5));
}

#[test]
fn p1297_ev_interleaved_tick_send_and_reset() {
    let mut s = AgeSession::open(COUNTER, 1).expect("open");
    s.tick(3).expect("tick 3");
    s.send_args("Add", &[InitialValue::Int(10)]).expect("add 10");
    assert_eq!(val(&s, 0), 13);
    s.send("Reset").expect("reset");
    assert_eq!((val(&s, 0), val(&s, 1)), (0, 0));
}

#[test]
fn p1297_ev_generation_increments_per_dispatch() {
    let mut s = AgeSession::open(COUNTER, 1).expect("open");
    assert_eq!(s.generation(), 0);
    assert_eq!(s.tick(1).unwrap(), 1);
    assert_eq!(s.send("Reset").unwrap(), 2);
    assert_eq!(s.send_args("Add", &[InitialValue::Int(4)]).unwrap(), 3);
    assert_eq!(s.generation(), 3);
}

#[test]
fn p1297_ev_unknown_message_rejected_without_poisoning_state() {
    let mut s = AgeSession::open(COUNTER, 1).expect("open");
    s.tick(5).expect("tick 5");
    let before_gen = s.generation();
    assert!(s.send("NoSuchHandler").is_err());
    assert_eq!(s.generation(), before_gen);
    assert_eq!(val(&s, 0), 5);
    s.tick(2).expect("subsequent tick works");
    assert_eq!(val(&s, 0), 7);
}

#[test]
fn p1297_ev_wrong_arity_send_args_rejected_atomically() {
    let mut s = AgeSession::open(COUNTER, 1).expect("open");
    s.send_args("Add", &[InitialValue::Int(9)]).expect("Add(9)");
    assert!(s.send_args("Add", &[InitialValue::Int(1), InitialValue::Int(2)]).is_err());
    assert_eq!(val(&s, 0), 9);
}

#[test]
fn p1297_ev_stop_freezes_and_rejects_dispatch() {
    let mut s = AgeSession::open(COUNTER, 1).expect("open");
    s.tick(4).expect("tick 4");
    s.stop().expect("stop");
    assert!(s.is_stopped());
    assert!(s.tick(1).is_err());
    assert!(s.send("Reset").is_err());
    assert!(s.send_args("Add", &[InitialValue::Int(1)]).is_err());
    assert_eq!(val(&s, 0), 4);
}

#[test]
fn p1297_ev_restart_preserves_pid_and_resets_state() {
    let mut s = AgeSession::open(COUNTER, 1).expect("open");
    let pid = s.pid();
    s.tick(8).expect("tick 8");
    s.stop().expect("stop");
    let body_gen = s.restart().expect("restart");
    assert_eq!(s.pid(), pid);
    assert_eq!(body_gen, 1);
    assert!(!s.is_stopped());
    assert_eq!(val(&s, 0), 0);
}

#[test]
fn p1297_ev_multi_round_run_stop_balance_net_zero() {
    let mut s = AgeSession::open(COUNTER, 1).expect("open");
    for _ in 0..4 {
        s.stop().expect("stop");
        s.run().expect("run");
    }
    s.stop().expect("final stop");
    let (runs, stops, active) = s.run_stop_balance();
    assert_eq!(runs, stops);
    assert!(!active);
}

#[test]
fn p1297_ev_double_stop_is_idempotent() {
    let mut s = AgeSession::open(COUNTER, 1).expect("open");
    s.stop().expect("first stop");
    s.stop().expect("second stop is idempotent");
    let (runs, stops, active) = s.run_stop_balance();
    assert_eq!((runs, stops, active), (1, 1, false));
}

#[test]
fn p1297_ev_open_with_scenario_ops_and_later_send_compose() {
    let ops = vec![
        ScenarioOp::Tick { instance: 0 },
        ScenarioOp::Tick { instance: 0 },
        ScenarioOp::Tick { instance: 0 },
    ];
    let mut s = AgeSession::open_with(COUNTER, 1, ops).expect("open_with");
    assert_eq!(val(&s, 0), 3);
    s.send_args("Add", &[InitialValue::Int(39)]).expect("Add(39)");
    assert_eq!(val(&s, 0), 42);
}

#[test]
fn p1297_ev_async_ticket_completes_and_balances() {
    let mut s = AgeSession::open(COUNTER, 1).expect("open");
    let ticket = s.spawn_async("Reset", "fn main() int { return 7 }").expect("spawn");
    let outcome = s.await_async(ticket).expect("await");
    assert!(matches!(outcome, AgeAsyncOutcome::Completed(_)));
    let (spawned, settled, pending) = s.async_balance();
    assert_eq!((spawned, settled, pending), (1, 1, 0));
}

#[test]
fn p1297_ev_async_ticket_dropped_after_stop_and_restart() {
    let mut s = AgeSession::open(COUNTER, 1).expect("open");
    let ticket = s.spawn_async("Reset", "fn main() int { return 1 }").expect("spawn");
    s.stop().expect("stop");
    s.restart().expect("restart bumps generation");
    let outcome = s.await_async(ticket).expect("await returns Dropped");
    assert!(matches!(outcome, AgeAsyncOutcome::Dropped(_)));
    let (spawned, settled, pending) = s.async_balance();
    assert_eq!((spawned, settled, pending), (1, 1, 0));
}

#[test]
fn p1297_ev_send_args_to_component_isolates_siblings() {
    let src = r#"
node A {
    msg Msg { Set(int) }
    model { v int = 1 }
    on { .Set(x) -> { .v = x } }
    view { text "a" {} }
}
node B {
    msg Msg { Set(int) }
    model { v int = 2 }
    on { .Set(x) -> { .v = x } }
    view { text "b" {} }
}
"#;
    let mut s = AgeSession::open(src, 1).expect("open");
    s.send_args_to_component(1, 0, "Set", &[InitialValue::Int(42)]).expect("set B");
    assert_eq!(s.observe_component(0).unwrap().instance_states[0], vec![1]);
    assert_eq!(s.observe_component(1).unwrap().instance_states[0], vec![42]);
}

#[test]
fn p1297_ev_handler_msgs_recorded_in_observation() {
    let mut s = AgeSession::open(COUNTER, 1).expect("open");
    s.send("Reset").expect("reset");
    s.send_args("Add", &[InitialValue::Int(3)]).expect("add");
    let obs = s.observe().unwrap();
    assert_eq!(obs.components[0].handler_msgs, vec!["Tick".to_string(), "Add".to_string(), "Reset".to_string()]);
}

#[test]
fn p1297_ev_zero_tick_is_noop() {
    let mut s = AgeSession::open(COUNTER, 1).expect("open");
    s.tick(0).expect("tick 0");
    assert_eq!(val(&s, 0), 0);
}
