//! PLAN-1134（T-02）：事件台账——每个派发调用一个序号、终态恰一次、可由桥查询。
//!
//! 覆盖面：投递成功、未知身份丢弃、未声明消息具名错误、卸载后丢弃，以及
//! 序号单调与按序号查询。
use auto_ui_runtime::ui::ace_state_bridge::{
    AceAlias, AceStateEngine, DispatchOutcome, DropReason, EventTerminal,
};

const COUNTER_SRC: &str = "node Counter {\n    model {\n        count int = 0\n    }\n    on Inc {\n        count = count + 1\n    }\n    view {\n        text \"x\" {}\n    }\n}\n";

fn engine() -> AceStateEngine {
    AceStateEngine::new(COUNTER_SRC, "counter.1134", AceAlias::Accept).expect("compile")
}

#[test]
fn delivered_event_records_ok_terminal_with_monotonic_seq() {
    let mut e = engine();
    e.mount("a", Vec::new()).unwrap();
    for _ in 0..3 {
        assert!(matches!(
            e.dispatch("a", "Inc").unwrap(),
            DispatchOutcome::Delivered(_)
        ));
    }
    let log = e.event_log();
    assert_eq!(log.len(), 3);
    let seqs: Vec<u64> = log.iter().map(|record| record.seq).collect();
    assert_eq!(seqs, vec![0, 1, 2], "sequence numbers are monotonic");
    for record in log {
        assert_eq!(record.identity, "a");
        assert_eq!(record.msg, "Inc");
        assert!(record.generation > 0, "records carry the mount generation");
        assert_eq!(record.terminal, EventTerminal::Ok);
    }
}

#[test]
fn unknown_identity_and_unknown_message_get_distinct_terminals() {
    let mut e = engine();
    e.mount("a", Vec::new()).unwrap();
    assert_eq!(
        e.dispatch("ghost", "Inc").unwrap(),
        DispatchOutcome::Dropped(DropReason::UnknownIdentity)
    );
    let error = e.dispatch("a", "Nope").expect_err("undeclared message");
    assert!(!error.is_empty());

    let log = e.event_log();
    assert_eq!(log.len(), 2);
    assert_eq!(
        log[0].terminal,
        EventTerminal::Dropped(DropReason::UnknownIdentity)
    );
    assert!(matches!(log[1].terminal, EventTerminal::Error(_)));
    assert_eq!(e.event_record(0).unwrap().msg, "Inc");
    assert!(e.event_record(9).is_none(), "unknown seq has no record");
}

#[test]
fn unmounted_instance_events_are_dropped_and_still_recorded() {
    let mut e = engine();
    e.mount("a", Vec::new()).unwrap();
    e.unmount("a");
    assert_eq!(
        e.dispatch("a", "Inc").unwrap(),
        DispatchOutcome::Dropped(DropReason::InstanceReleased)
    );
    let last = e.event_log().back().expect("recorded");
    assert_eq!(last.terminal, EventTerminal::Dropped(DropReason::InstanceReleased));
}

#[test]
fn event_log_is_bounded() {
    let mut e = engine();
    e.mount("a", Vec::new()).unwrap();
    for _ in 0..300 {
        e.dispatch("a", "Inc").unwrap();
    }
    let log = e.event_log();
    assert_eq!(log.len(), 256, "ledger keeps the newest records only");
    assert_eq!(log.back().unwrap().seq, 299);
    assert_eq!(log.front().unwrap().seq, 44, "oldest records are evicted");
}

/// PLAN-1134（T-02，§5 回收/终态）：卸载把该实例的**在途**事件结算为
/// `closed`（不是通用丢弃），且晚回包随后零发布。
#[test]
fn unmount_settles_in_flight_events_as_closed() {
    use auto_ui_runtime::ui::ace_state_bridge::EventTerminal;

    // 永不完成的 provider：事件保持 InFlight，好让卸载结算它。
    struct Parked;
    impl ace_av::component_event_sessions::HttpProvider for Parked {
        fn http_start(&mut self, _v: &str, _u: &str, _b: Option<&str>) -> u64 {
            1
        }
        fn http_poll(
            &mut self,
            _j: u64,
        ) -> Option<Result<String, ace_av::component_event_sessions::HttpFailure>> {
            None
        }
    }
    const SRC: &str = "node Probe {\n    model {\n        value int = 0\n    }\n    msg Msg { Load }\n    on {\n        .Load -> {\n            var r = Http.post_json(\"http://127.0.0.1:7092/a\", \"q=1\")\n            .value = 1\n        }\n    }\n    view {\n        text \"x\" {}\n    }\n}\n";
    let mut e = AceStateEngine::new(SRC, "plan1134.closed", AceAlias::Accept).expect("compile");
    e.set_http_provider(std::sync::Arc::new(std::sync::Mutex::new(Parked)));
    e.mount("a", Vec::new()).unwrap();
    assert_eq!(e.dispatch("a", "Load").unwrap(), DispatchOutcome::InFlight);
    let seq = e.event_log().back().unwrap().seq;
    assert_eq!(e.event_log().back().unwrap().terminal, EventTerminal::InFlight);
    e.unmount("a");
    assert_eq!(
        e.event_record(seq).unwrap().terminal,
        EventTerminal::Closed,
        "unmount must settle the in-flight event as `closed`"
    );
    assert!(
        e.poll_http_completions().is_empty(),
        "a closed instance publishes nothing afterwards"
    );
}

/// PLAN-1134（T-02，§5 终态）：调用方放弃等待 → 该事件以 `cancelled` 结束、
/// 零发布（服务端实际终态不回滚）。
#[test]
fn cancelling_a_pending_event_records_the_cancelled_terminal() {
    use auto_ui_runtime::ui::ace_state_bridge::EventTerminal;

    struct Parked;
    impl ace_av::component_event_sessions::HttpProvider for Parked {
        fn http_start(&mut self, _v: &str, _u: &str, _b: Option<&str>) -> u64 {
            1
        }
        fn http_poll(
            &mut self,
            _j: u64,
        ) -> Option<Result<String, ace_av::component_event_sessions::HttpFailure>> {
            None
        }
    }
    const SRC: &str = "node Probe {\n    model {\n        value int = 0\n    }\n    msg Msg { Load }\n    on {\n        .Load -> {\n            var r = Http.post_json(\"http://127.0.0.1:7093/a\", \"q=1\")\n            .value = 1\n        }\n    }\n    view {\n        text \"x\" {}\n    }\n}\n";
    let mut e = AceStateEngine::new(SRC, "plan1134.cancelled", AceAlias::Accept).expect("compile");
    e.set_http_provider(std::sync::Arc::new(std::sync::Mutex::new(Parked)));
    e.mount("a", Vec::new()).unwrap();
    assert_eq!(e.dispatch("a", "Load").unwrap(), DispatchOutcome::InFlight);
    let cancelled = e.cancel_events("a");
    assert_eq!(cancelled.len(), 1, "the pending event is cancelled");
    assert_eq!(
        e.event_record(cancelled[0]).unwrap().terminal,
        EventTerminal::Cancelled
    );
    assert!(e.poll_http_completions().is_empty(), "cancelled publishes nothing");
}
