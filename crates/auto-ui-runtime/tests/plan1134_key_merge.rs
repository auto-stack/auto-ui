//! PLAN-1134（T-02，§5 按键）：**读按请求键合并**——同键在途时新读取代旧者，
//! 旧者以 `superseded` 结束且零发布；**写按键串行**——同键写在途时后到者被
//! `HttpBusy` 拒绝，绝不叠写。
use auto_ui_runtime::ui::ace_state_bridge::{
    AceAlias, AceStateEngine, DispatchOutcome, DropReason, EventTerminal,
};

/// `Read` 不写模型字段；`Write` 写。两者都用 Http，好让同键在途成立。
const SRC: &str = "node Probe {\n    msg Msg { Read, Write }\n    model {\n        value int = 0\n        shown int = 0\n    }\n    on {\n        .Read -> {\n            var r = Http.post_json(\"http://127.0.0.1:7094/a\", \"q=read\")\n        }\n        .Write -> {\n            var r = Http.post_json(\"http://127.0.0.1:7094/a\", \"q=write\")\n            .value = .value + 1\n        }\n    }\n    view {\n        text \"x\" {}\n    }\n}\n";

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

fn engine() -> AceStateEngine {
    let mut e = AceStateEngine::new(SRC, "plan1134.key", AceAlias::Accept).expect("compile");
    e.set_http_provider(std::sync::Arc::new(std::sync::Mutex::new(Parked)));
    e.mount("a", Vec::new()).expect("mount");
    e
}

#[test]
fn a_second_read_with_the_same_key_supersedes_the_first() {
    let mut e = engine();
    assert_eq!(e.dispatch("a", "Read").unwrap(), DispatchOutcome::InFlight);
    let first = e.event_log().back().unwrap().seq;
    // 同键新读：旧者被取代（零发布），新读在途。
    assert_eq!(e.dispatch("a", "Read").unwrap(), DispatchOutcome::InFlight);
    let second = e.event_log().back().unwrap().seq;
    assert_ne!(first, second, "each accepted event keeps its own seq");
    assert_eq!(
        e.event_record(first).unwrap().terminal,
        EventTerminal::Dropped(DropReason::Superseded),
        "the older same-key read is superseded, not published"
    );
    assert_eq!(
        e.event_record(second).unwrap().terminal,
        EventTerminal::InFlight,
        "the newest same-key read owns the slot"
    );
}

#[test]
fn a_second_write_with_the_same_key_is_busy_not_overlaid() {
    let mut e = engine();
    assert_eq!(e.dispatch("a", "Write").unwrap(), DispatchOutcome::InFlight);
    let first = e.event_log().back().unwrap().seq;
    assert_eq!(
        e.dispatch("a", "Write").unwrap(),
        DispatchOutcome::Dropped(DropReason::HttpBusy),
        "writes are serialized per key: the second one is refused, never overlaid"
    );
    assert_eq!(
        e.event_record(first).unwrap().terminal,
        EventTerminal::InFlight,
        "the in-flight write keeps its slot"
    );
}

/// PLAN-1134（T-02/AC-02）：**同一调用只执行一次**——一次被接纳的写事件在
/// 服务端只产生一次真实 handler 入口（执行层计数，不是台账行数）。
#[test]
fn one_accepted_write_runs_the_service_handler_exactly_once() {
    // 立刻完成的 provider：让写事件走完整 park→resume。
    struct Immediate;
    impl ace_av::component_event_sessions::HttpProvider for Immediate {
        fn http_start(&mut self, _v: &str, _u: &str, _b: Option<&str>) -> u64 {
            1
        }
        fn http_poll(
            &mut self,
            _j: u64,
        ) -> Option<Result<String, ace_av::component_event_sessions::HttpFailure>> {
            Some(Ok("{}".into()))
        }
    }
    let mut e = AceStateEngine::new(SRC, "plan1134.once", AceAlias::Accept).expect("compile");
    e.set_http_provider(std::sync::Arc::new(std::sync::Mutex::new(Immediate)));
    e.mount("a", Vec::new()).expect("mount");
    // provider 立即就绪：同一派发内 park→resume 落定（一次调用一次提交）。
    let outcome = e.dispatch("a", "Write").unwrap();
    assert!(
        matches!(outcome, DispatchOutcome::Delivered(_)),
        "an immediately-ready provider settles inside the dispatch: {outcome:?}"
    );
    assert_eq!(
        e.event_log().back().unwrap().terminal,
        EventTerminal::Ok,
        "the ledger records one `ok` terminal"
    );
    assert!(
        e.poll_http_completions().is_empty(),
        "nothing left to settle: the call already ran exactly once"
    );
    let audit = e.execution_audit();
    assert_eq!(
        audit.handler_entries, 1,
        "the service handler ran exactly once (execution count, not ledger rows): {audit:?}"
    );
    assert_eq!(e.event_record(0).unwrap().terminal, EventTerminal::Ok);
}
