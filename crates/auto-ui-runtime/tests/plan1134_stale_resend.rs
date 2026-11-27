//! PLAN-1134（T-02，§5）：`stale` 的**可合并读**由框架按最新意图重发一次——
//! 旧结果零发布，重发是一次新事件（新序号、新台账行），且只重发一次。
use auto_ui_runtime::ui::ace_state_bridge::{
    AceAlias, AceStateEngine, DispatchOutcome, EventTerminal,
};

/// `Load` 读 `seed`（不写它），`BumpRead` 改写 `seed`。
const SRC: &str = "node Probe {\n    msg Msg { Load, BumpRead }\n    model {\n        seed int = 7\n        value int = 0\n    }\n    on {\n        .Load -> {\n            var r = Http.post_json(\"http://127.0.0.1:7095/a\", \"q=1\")\n            .value = .seed\n        }\n        .BumpRead -> {\n            .seed = .seed + 100\n        }\n    }\n    view {\n        text \"x\" {}\n    }\n}\n";

/// 手动放行的 provider：先挂起，测试再决定何时完成。
struct Manual {
    ready: std::sync::Arc<std::sync::Mutex<bool>>,
    next: u64,
}
impl ace_av::component_event_sessions::HttpProvider for Manual {
    fn http_start(&mut self, _v: &str, _u: &str, _b: Option<&str>) -> u64 {
        self.next += 1;
        self.next
    }
    fn http_poll(
        &mut self,
        _j: u64,
    ) -> Option<Result<String, ace_av::component_event_sessions::HttpFailure>> {
        if *self.ready.lock().unwrap() {
            Some(Ok("{}".into()))
        } else {
            None
        }
    }
}

#[test]
fn a_stale_read_is_resent_once_with_the_latest_intent() {
    let ready = std::sync::Arc::new(std::sync::Mutex::new(false));
    let mut e = AceStateEngine::new(SRC, "plan1134.resend", AceAlias::Accept).expect("compile");
    e.set_http_provider(std::sync::Arc::new(std::sync::Mutex::new(Manual {
        ready: ready.clone(),
        next: 0,
    })));
    e.mount("a", Vec::new()).expect("mount");
    assert_eq!(e.dispatch("a", "Load").unwrap(), DispatchOutcome::InFlight);
    let stale_seq = e.event_log().back().unwrap().seq;
    // 挂起期改写被读字段 → 续跑必然 stale。
    e.dispatch("a", "BumpRead").expect("concurrent read-dependency write");
    *ready.lock().unwrap() = true;
    let completions = e.poll_http_completions();
    assert_eq!(completions.len(), 1, "the stale resume settles once");
    assert!(
        matches!(completions[0].terminal, EventTerminal::Stale(_)),
        "the resume terminal is `stale`: {:?}",
        completions[0].terminal
    );
    // 框架按最新意图重发了一次：多出一行新事件，且它没有 stale。
    let log = e.event_log();
    assert!(log.len() >= 3, "stale + one resent event: {log:?}");
    let resent = log.back().unwrap();
    assert_ne!(resent.seq, stale_seq);
    assert_eq!(resent.msg, "Load");
    assert!(
        !matches!(resent.terminal, EventTerminal::Stale(_)),
        "the resend itself must not be stale once more: {:?}",
        resent.terminal
    );
}
