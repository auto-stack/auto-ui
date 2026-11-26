//! PLAN-1134（T-02）：有界在途队列——每实例在途 Http 事件达到上限后，新事件
//! 立即以 `overloaded` 结算（不阻塞 UI、不排队）；上限之下照常接纳。
use auto_ui_runtime::ui::ace_state_bridge::{
    AceAlias, AceStateEngine, DispatchOutcome, EventTerminal, EVENT_INFLIGHT_CAP,
};

/// 每次 `Refresh(n)` 都发一次 Http 挂起（不同消息名，避免同消息重入门）。
const SRC: &str = "node Probe {\n    model {\n        value int = 0\n    }\n    msg Msg { R0, R1, R2, R3, R4, R5, R6, R7, R8, R9 }\n    on {\n        .R0 -> {\n            var r = Http.post_json(\"http://127.0.0.1:7091/a\", \"q=0\")\n            .value = 0\n        }\n        .R1 -> {\n            var r = Http.post_json(\"http://127.0.0.1:7091/a\", \"q=1\")\n            .value = 1\n        }\n        .R2 -> {\n            var r = Http.post_json(\"http://127.0.0.1:7091/a\", \"q=2\")\n            .value = 2\n        }\n        .R3 -> {\n            var r = Http.post_json(\"http://127.0.0.1:7091/a\", \"q=3\")\n            .value = 3\n        }\n        .R4 -> {\n            var r = Http.post_json(\"http://127.0.0.1:7091/a\", \"q=4\")\n            .value = 4\n        }\n        .R5 -> {\n            var r = Http.post_json(\"http://127.0.0.1:7091/a\", \"q=5\")\n            .value = 5\n        }\n        .R6 -> {\n            var r = Http.post_json(\"http://127.0.0.1:7091/a\", \"q=6\")\n            .value = 6\n        }\n        .R7 -> {\n            var r = Http.post_json(\"http://127.0.0.1:7091/a\", \"q=7\")\n            .value = 7\n        }\n        .R8 -> {\n            var r = Http.post_json(\"http://127.0.0.1:7091/a\", \"q=8\")\n            .value = 8\n        }\n        .R9 -> {\n            var r = Http.post_json(\"http://127.0.0.1:7091/a\", \"q=9\")\n            .value = 9\n        }\n    }\n    view {\n        text \"x\" {}\n    }\n}\n";

/// 永不完成的 provider（在途槽保持占用；用来量过载门）。
struct ParkedHttp;

impl ace_av::component_event_sessions::HttpProvider for ParkedHttp {
    fn http_start(&mut self, _verb: &str, _url: &str, _body: Option<&str>) -> u64 {
        1
    }
    fn http_poll(
        &mut self,
        _job: u64,
    ) -> Option<Result<String, ace_av::component_event_sessions::HttpFailure>> {
        None
    }
}

fn engine_with_parked_http() -> AceStateEngine {
    let mut engine =
        AceStateEngine::new(SRC, "plan1134.overload", AceAlias::Accept).expect("compile");
    engine.set_http_provider(std::sync::Arc::new(std::sync::Mutex::new(ParkedHttp)));
    engine.mount("a", Vec::new()).expect("mount");
    engine
}

#[test]
fn in_flight_queue_is_bounded_and_reports_overloaded() {
    let mut engine = engine_with_parked_http();
    for i in 0..EVENT_INFLIGHT_CAP {
        assert_eq!(
            engine.dispatch("a", &format!("R{i}")).unwrap(),
            DispatchOutcome::InFlight,
            "event {i} must be admitted"
        );
    }
    assert_eq!(
        engine.dispatch("a", &format!("R{EVENT_INFLIGHT_CAP}")).unwrap(),
        DispatchOutcome::Dropped(auto_ui_runtime::ui::ace_state_bridge::DropReason::Overloaded),
        "the next event must report overload instead of queueing"
    );
    let last = engine.event_log().back().expect("recorded");
    assert_eq!(
        last.terminal,
        EventTerminal::Overloaded,
        "the ledger records the overload terminal"
    );
    // 上限之内的在途事件仍是 InFlight（未被过载误伤）。
    let in_flight = engine
        .event_log()
        .iter()
        .filter(|record| record.terminal == EventTerminal::InFlight)
        .count();
    assert_eq!(in_flight, EVENT_INFLIGHT_CAP);
}
