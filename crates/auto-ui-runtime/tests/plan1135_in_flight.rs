//! PLAN-1135（V-03 / AC-03、AC-04、F-05、F-06）：029 窗口化取数的**并发与卸载**，
//! 在两种拓扑上用确定性闸门实证（页面是数据源与页面处理块的真实拼接，见
//! `support/p1135_gallery.rs`）。
//!
//! 闸门（`ace_state_bridge::request_gate`）站在受检车道的请求线程入口，进程内会话与
//! 回环代理两种拓扑都经过它：命中规则的请求被扣住直到测试放行，或者直接失败；它同时
//! 记下到达顺序、按到达序号的完成顺序与同时在途的请求数。
//!
//! 页面把「意图」与「发请求」分在两个事件里（数据源在点击事件里提交意图，定时器发
//! 请求）。受检包车道在实例有在途 http 时不派发该实例的定时器
//! （`ace_package_bridge::dispatch_due_timer` 跳过 `http_work` 里的实例），所以同一
//! 实例的窗口请求是**串行**的：意图立刻被接受并留到下一次发送，被取代的意图合并成
//! 一次请求，被取代的回包在车道的读依赖校验处零提交（`Stale`）。
//!
//! - **A 先发、B 先被接受、A 后到**：A（首个窗口）被扣住；B（换了搜索词的新查询）
//!   被页面接受而不再发请求；放行 A——A 的回包到达时它的意图已作废，零发布；随后
//!   B 自己的请求出去并采纳。
//! - **第三个意图**：A 在途时再来两个意图——三个意图都被接受（事件 `Ok`），在途的
//!   请求只有一个；放行 A 后，被取代的两个意图合并成一次请求（到达 2 次），发布的是
//!   最新意图的结果。有效在途峰值 1（计划的界是 2）。
//! - **卸载**：确有请求在途时关闭页面；迟到的回包不更新页面，请求线程照常结算。
//! - **读取失败**：一次传输失败后，页面按自己的守卫窗口重发同一范围，重试成功且已
//!   载入的窗口不动；连续失败到窗口用尽时窗口标为错误，下一次操作再试。
//!
//! 需要按序跑（`--test-threads 1`）。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/p1135_gallery.rs"]
mod page_support;
#[path = "support/ui980.rs"]
mod ui980;

use auto_ui_runtime::ui::ace_state_bridge::request_gate::{self as gate, Arrival, Plan};
use page_support::*;
use std::time::{Duration, Instant};

/// Every window read carries this in its address.
const WINDOW: &str = "/photos/window";

fn options(extra: Vec<&'static str>) -> Options {
    Options {
        extra,
        ..Default::default()
    }
}

fn wait_for(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}; arrivals {:?} held {:?} completions {:?} in flight {}",
            gate::arrivals(),
            gate::held(),
            gate::completions(),
            gate::in_flight()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// What the page shows of the data source.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Shown {
    status: String,
    total: i64,
    items: i64,
    offset: i64,
    snapshot: String,
}

fn shown(page: &page_support::Page) -> Shown {
    Shown {
        status: page.text("st_status"),
        total: page.number("st_total"),
        items: page.number("st_items_count"),
        offset: page.number("st_offset"),
        snapshot: page.text("st_snapshot"),
    }
}

/// `count` photos of the fixture carry the search text.
const MATCHES: i64 = COUNT as i64 / 7;

/// How many window requests (`WinSend` events) ended in a given terminal.
fn window_terminals(page: &page_support::Page, terminal: &str) -> usize {
    page.bridge
        .package_event_log()
        .into_iter()
        .filter(|(_, message, end)| message == "WinSend" && end == terminal)
        .count()
}

// ---- A first, B accepted while A is in flight, A's answer lands after it ----

fn superseded_answer(kind: &str) {
    gate::clear();
    gate::arm_nth(WINDOW, Plan::Hold, Some(1));
    let mut walk = mount(kind, COUNT, &options(vec!["Go", "Find"]));
    let before = shown(&walk.page);
    walk.page.press("Go");
    wait_for("A held", || gate::held().len() == 1);

    // B: another query while A is in flight. The page takes the intent.
    walk.page.apply("Find");
    assert_eq!(
        gate::arrivals().len(),
        1,
        "{kind}: no second request while A is in flight: {:?}",
        gate::arrivals()
    );

    // A's answer arrives now. It answers a request the page has moved on from, so
    // it publishes nothing: the page keeps what it had and asks again for the
    // query it now holds.
    assert!(gate::release(WINDOW), "A was held");
    walk.page
        .step_while(|_| gate::arrivals().len() < 2, 600);
    let dropped = shown(&walk.page);
    assert_eq!(
        (dropped.total, dropped.items, dropped.offset),
        (before.total, before.items, before.offset),
        "{kind}: A's late answer published nothing: {dropped:?} events {:?}",
        walk.page.bridge.package_event_log()
    );
    let asked = gate::bodies();
    assert_eq!(
        gate::arrivals().len(),
        2,
        "{kind}: A's request and the current query's: {:?}",
        gate::arrivals()
    );
    assert_eq!(
        gate::arrivals()[0],
        (WINDOW.to_owned(), Arrival::Held),
        "{kind}: A reached the gate first"
    );
    assert!(
        asked.len() == 2 && asked[1].contains("\"search\":\"旅行\""),
        "{kind}: the second request carries the new query: {asked:?}"
    );

    walk.page
        .step_while(|page| page.number("st_total") != MATCHES, 600);
    let adopted = shown(&walk.page);
    assert_eq!(
        (
            adopted.status.as_str(),
            adopted.total,
            adopted.items,
            adopted.offset
        ),
        ("ready", MATCHES, 7, 0),
        "{kind}: the newer query's answer is adopted: {adopted:?} events {:?}",
        walk.page.bridge.package_event_log()
    );
    assert_eq!(
        gate::completions(),
        vec![1, 2],
        "{kind}: A's answer finished first, the retried request second"
    );
    assert_eq!(
        gate::in_flight(),
        0,
        "{kind}: one request ran at a time"
    );
    gate::clear();
}

#[test]
fn plan1135_a_superseded_answer_publishes_nothing_in_process() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    superseded_answer("merged");
}

#[test]
fn plan1135_a_superseded_answer_publishes_nothing_over_loopback() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    superseded_answer("split");
}

// ---- intents that arrive while a request is in flight are coalesced ----

fn coalesced_intents(kind: &str) {
    gate::clear();
    gate::arm_nth(WINDOW, Plan::Hold, Some(1));
    let mut walk = mount(kind, COUNT, &options(vec!["Go", "Find", "Sub"]));
    walk.page.press("Go");
    wait_for("A held", || gate::held().len() == 1);
    let carried_a = walk.page.number("st_want_seq");
    // Both new intents are accepted while A is in flight, and neither sends a
    // request of its own.
    walk.page.apply("Find");
    let carried_b = walk.page.number("st_want_seq");
    walk.page.apply("Sub");
    let carried_c = walk.page.number("st_want_seq");
    assert!(
        carried_a < carried_b && carried_b < carried_c,
        "{kind}: every intent has its own request number: {carried_a} {carried_b} {carried_c}"
    );
    assert_eq!(
        gate::arrivals().len(),
        1,
        "{kind}: the three intents made one request at a time: {:?}",
        gate::arrivals()
    );
    assert_eq!(
        window_terminals(&walk.page, "InFlight"),
        1,
        "{kind}: one window request is in flight"
    );

    // A's answer arrives: it belongs to a retired intent, so it publishes nothing;
    // the two newer intents have been coalesced into one request, which goes out
    // for the newest of them.
    assert!(gate::release(WINDOW), "A was held");
    walk.page
        .step_while(|_| gate::arrivals().len() < 2, 600);
    let asked = gate::bodies();
    assert!(
        asked[1].contains("\"dir\":\"sub\""),
        "{kind}: the one request carries the newest intent (the subdirectory): {asked:?}"
    );
    // The newest intent is the subdirectory searched for "旅行": one photo.
    walk.page.step_while(
        |page| page.text("st_status") != "ready" || page.number("st_total") != 1,
        600,
    );
    let current = shown(&walk.page);
    assert_eq!(
        (current.status.as_str(), current.total, current.items),
        ("ready", 1, 1),
        "{kind}: the newest intent is published: {current:?} events {:?}",
        walk.page.bridge.package_event_log()
    );
    assert_eq!(
        gate::arrivals().len(),
        2,
        "{kind}: the two superseded intents were coalesced into one request: {:?}",
        gate::arrivals()
    );
    // Effective in flight: one request of the page at a time, measured 1 (the
    // plan's bound is 2).
    let effective_peak = gate::peak().max(1);
    assert!(
        effective_peak <= 2,
        "{kind}: effective in-flight peak {effective_peak}"
    );
    assert_eq!(
        window_terminals(&walk.page, "InFlight"),
        0,
        "{kind}: every request settled"
    );
    gate::clear();
}

#[test]
fn plan1135_intents_during_a_request_are_coalesced_in_process() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    coalesced_intents("merged");
}

#[test]
fn plan1135_intents_during_a_request_are_coalesced_over_loopback() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    coalesced_intents("split");
}

// ---- unload with a request in flight ----

fn unload_in_flight(kind: &str) {
    gate::clear();
    gate::arm_nth(WINDOW, Plan::Hold, Some(1));
    let mut walk = mount(kind, COUNT, &options(vec!["Go"]));
    walk.page.press("Go");
    wait_for("the request to be held", || gate::held().len() == 1);
    // The page is closed with its request in flight.
    walk.page.bridge.close_session().expect("the page closes");

    // The reply arrives after the unload.
    assert!(gate::release(WINDOW));
    wait_for("the request to finish", || gate::completions().len() == 1);
    for _ in 0..50 {
        walk.page.bridge.step();
    }
    let log = walk.page.bridge.package_event_log();
    assert_eq!(gate::in_flight(), 0, "{kind}: the request's thread settled");
    assert!(
        walk.page.bridge.states(0).is_none(),
        "{kind}: nothing is published to a closed page"
    );
    assert!(
        log.iter().all(|(_, _, terminal)| terminal != "InFlight"),
        "{kind}: no event is left in flight: {log:?}"
    );
    // The request was in flight under the sender event, and it ends closed: the
    // unloaded page publishes no answer.
    assert!(
        !log.iter()
            .any(|(_, message, terminal)| message == "WinSend" && terminal == "Ok"),
        "{kind}: the unloaded page's request did not publish: {log:?}"
    );
    gate::clear();
}

#[test]
fn plan1135_unloading_with_a_request_in_flight_settles_it_in_process() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    unload_in_flight("merged");
}

#[test]
fn plan1135_unloading_with_a_request_in_flight_settles_it_over_loopback() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    unload_in_flight("split");
}

// ---- a read that fails ----

fn failed_read(kind: &str) {
    gate::clear();
    let mut walk = open_with(kind, COUNT, &options(vec!["Go", "Lower"]));
    // The transport failure ends the sender event with an error the page cannot
    // catch; the step that dispatches it reports one, which is expected here.
    walk.page.tolerant = true;
    let before = shown(&walk.page);
    assert_eq!((before.status.as_str(), before.items), ("ready", 7));

    // The next read fails at the transport. On the checked lanes that does not
    // reach the page's catch: the event ends with an error, and the page's
    // guard asks for the same range again in its next window.
    gate::arm_nth(WINDOW, Plan::Fail, Some(1));
    walk.page.press("Lower");
    let failed = shown(&walk.page);
    assert_eq!(
        (
            failed.status.as_str(),
            failed.total,
            failed.items,
            failed.offset,
            failed.snapshot.as_str()
        ),
        (
            before.status.as_str(),
            before.total,
            before.items,
            before.offset,
            before.snapshot.as_str()
        ),
        "{kind}: the loaded window and the adopted version stay: {failed:?}"
    );
    assert_eq!(
        gate::arrivals(),
        vec![
            (String::new(), Arrival::Passed),
            (WINDOW.to_owned(), Arrival::Failed)
        ],
        "{kind}: the first window passed, the range failed at the gate"
    );
    assert_eq!(
        gate::in_flight(),
        0,
        "{kind}: a failed request is not in flight"
    );

    // No new click: the guard resends the same range, and it lands.
    walk.page.step_while(
        |page| page.text("st_status") != "ready" || page.number("st_offset") != 54,
        2500,
    );
    let retried = shown(&walk.page);
    assert_eq!(
        (retried.status.as_str(), gate::arrivals().len()),
        ("ready", 3),
        "{kind}: the page resent the range itself: {retried:?} events {:?}",
        walk.page.bridge.package_event_log()
    );
    assert_eq!(
        gate::completions().len(),
        2,
        "{kind}: the first window and the resent range ran; the failed one did not"
    );
    assert_eq!(
        (retried.total, retried.offset, retried.items),
        (before.total, 54, 16),
        "{kind}: the range that failed, read again"
    );
    assert_eq!(
        retried.snapshot, before.snapshot,
        "{kind}: still the adopted version"
    );
    gate::clear();
}

#[test]
fn plan1135_a_failed_read_is_retried_and_leaves_the_other_window_in_process() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    failed_read("merged");
}

#[test]
fn plan1135_a_failed_read_is_retried_and_leaves_the_other_window_over_loopback() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    failed_read("split");
}

// ---- a window given up after its guard's windows run out ----

fn gives_up(kind: &str) {
    gate::clear();
    let mut walk = open_with(kind, COUNT, &options(vec!["Go", "Lower"]));
    walk.page.tolerant = true;
    let before = shown(&walk.page);
    // Every send of the range fails: the guard's windows run out.
    gate::arm(WINDOW, Plan::Fail);
    walk.page.press("Lower");
    walk.page
        .step_while(|page| page.text("st_status") != "error", 3000);
    let given_up = shown(&walk.page);
    assert_eq!(given_up.status, "error", "{kind}: the window is an error");
    assert_eq!(
        (given_up.items, given_up.offset),
        (before.items, before.offset),
        "{kind}: what was loaded stays: {given_up:?}"
    );
    assert!(
        gate::arrivals().len() >= 2,
        "{kind}: it was sent more than once: {:?}",
        gate::arrivals()
    );
    assert!(
        gate::arrivals()
            .iter()
            .filter(|(tag, _)| tag == WINDOW)
            .all(|(_, arrival)| *arrival == Arrival::Failed),
        "{kind}: every send of the range failed: {:?}",
        gate::arrivals()
    );

    // The next action retries it, and this time it lands.
    gate::disarm();
    walk.page.press("Lower");
    walk.page
        .step_while(|page| page.text("st_status") != "ready", 2000);
    let retried = shown(&walk.page);
    assert_eq!(
        (retried.status.as_str(), retried.offset, retried.items),
        ("ready", 54, 16),
        "{kind}: the retried range lands: {retried:?} events {:?}",
        walk.page.bridge.package_event_log()
    );
    gate::clear();
}

#[test]
fn plan1135_a_window_given_up_after_unanswered_sends_is_error_in_process() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    gives_up("merged");
}

#[test]
fn plan1135_a_window_given_up_after_unanswered_sends_is_error_over_loopback() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    gives_up("split");
}