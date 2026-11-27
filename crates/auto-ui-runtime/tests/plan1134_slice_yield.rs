//! PLAN-1134（T-02/V-03）：长解释器计算的**切片让出**——单拍只跑一个预算段，
//! 让出期间零提交且 UI 拍可交回；多拍后同一事件完成并提交，台账恰一次 `Ok`。
use auto_ui_runtime::ui::ace_state_bridge::{
    AceAlias, AceStateEngine, DispatchOutcome, EventTerminal,
};

const SRC: &str = "node Probe {\n    model {\n        value int = 0\n        other int = 0\n    }\n    on Work {\n        value = 0\n        for value < 400 {\n            other = other + 1\n            value = value + 1\n        }\n    }\n    view {\n        text \"x\" {}\n    }\n}\n";

fn engine() -> AceStateEngine {
    let mut engine =
        AceStateEngine::new(SRC, "plan1134.slice.yield", AceAlias::Accept).expect("compile");
    engine.set_slice_steps(Some(40));
    engine.mount("a", Vec::new()).expect("mount");
    engine
}

fn field(engine: &AceStateEngine, name: &str) -> String {
    engine
        .read_state("a", name)
        .map(|value| format!("{value:?}"))
        .unwrap_or_default()
}

#[test]
fn one_frame_runs_one_budget_segment_and_the_event_finishes_across_frames() {
    let mut engine = engine();
    let outcome = engine.dispatch("a", "Work").expect("dispatch");
    assert_eq!(
        outcome,
        DispatchOutcome::InFlight,
        "a long computation yields after its budget instead of blocking the frame"
    );
    assert_eq!(
        field(&engine, "other"),
        "Int(0)",
        "a yield commits nothing"
    );
    let mut frames = 1;
    while engine.has_pending_slices() {
        let completions = engine.pump_slice_completions();
        frames += 1;
        assert!(frames < 1000, "the sliced lane must make progress");
        if !completions.is_empty() {
            assert_eq!(completions[0].terminal, EventTerminal::Ok);
        }
    }
    assert!(frames > 1, "the UI needed {frames} frames for one long event");
    assert_eq!(field(&engine, "value"), "Int(400)");
    assert_eq!(field(&engine, "other"), "Int(400)");
    let oks = engine
        .event_log()
        .iter()
        .filter(|record| record.terminal == EventTerminal::Ok)
        .count();
    assert_eq!(oks, 1, "exactly one terminal per event");
    assert_eq!(engine.execution_audit().events_delivered, 1);
}
