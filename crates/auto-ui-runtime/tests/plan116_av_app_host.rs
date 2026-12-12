//! PLAN-116 T-03：多单元应用经**产品单元构建**进 AGE 包面的宿主接线。
//!
//! 020/030 的入口 `app.at` 经 `use <unit>: <Widget>` 组合兄弟单元并共享一个 store，
//! 没有 `route` 成员——此前桌面桥只有带 `route` 的应用才走多单元（入口 + `src/front`
//! 兄弟单元 + 包面 prep），这类应用落到单源组件面而装载失败。
//!
//! 本文件钉住三件事：
//! * [`NodeDesktopBridge::load_app`]：入口与兄弟单元一并进包，每个单元的原始源先经
//!   调用方的 `rewrite`（内存态，磁盘语料不动）再过包面 prep；
//! * 包面会话上的**脚本点击**进带修订号的包事件队列——此前只进旧车道的队列，带受检
//!   视图的会话从不消费它（点击丢失，脚本永不结算）；
//! * 证据里的 `package_actions`：当前帧提供的受检事件按 target 列出；
//! * 包面会话上的**脚本 typed 事件**（`ScriptStep::Send`）走同一条带修订号的队列：与脚本的
//!   点击同序取用，模型随之更新；未声明的消息具名拒。证据 `package_states` 给出每个实例
//!   当前帧的模型（类型保留）。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/ui980.rs"]
mod ui980;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use auto_ui_runtime::ui::ace_node_desktop::{
    NodeDesktopBridge, ScriptStep, SendValue, StepOutcome,
};
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;

const APP: &str = "use counter_store: CounterStore\n\
use panel: Panel\n\
widget App {\n\
    \x20   msg { Init, Nudge(int), SetRate(float) }\n\
    \x20   model { var hits int = 0 }\n\
    \x20   view {\n\
    \x20       col {\n\
    \x20           Panel()\n\
    \x20       }\n\
    \x20   }\n\
    \x20   on {\n\
    \x20       .Init -> { store.Reset() }\n\
    \x20       .Nudge(by int) -> { store.Add(by) }\n\
    \x20       .SetRate(rate float) -> { store.SetRate(rate) }\n\
    \x20   }\n\
}\n";

const PANEL: &str = "use counter_store: CounterStore\n\
widget Panel {\n\
    \x20   msg { Bump }\n\
    \x20   model { var draft int = 0 }\n\
    \x20   view {\n\
    \x20       col {\n\
    \x20           text .store.count { }\n\
    \x20           button \"bump\" { onclick: .Bump }\n\
    \x20       }\n\
    \x20   }\n\
    \x20   on { .Bump -> { CounterStore.Bump() } }\n\
}\n";

const STORE: &str = "store CounterStore {\n\
    \x20   model { var count int = 0 }\n\
    \x20   model { var rate float = 0.0 }\n\
    \x20   on {\n\
    \x20       .Reset -> { .count = 0 }\n\
    \x20       .Bump -> { .count = .count + 1 }\n\
    \x20       .Add(by int) -> { .count = .count + by }\n\
    \x20       .SetRate(rate float) -> { .rate = rate }\n\
    \x20   }\n\
}\n";

fn project(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "p116-app-host-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let front = root.join("src/front");
    std::fs::create_dir_all(&front).unwrap();
    std::fs::write(root.join("pac.at"), "name: \"app\"\nversion: \"1.0.0\"\n").unwrap();
    std::fs::write(front.join("app.at"), APP).unwrap();
    std::fs::write(front.join("panel.at"), PANEL).unwrap();
    std::fs::write(front.join("counter_store.at"), STORE).unwrap();
    root
}

fn load(
    root: &Path,
    seen: Option<&Mutex<Vec<String>>>,
    rewrite_hits: bool,
) -> NodeDesktopBridge {
    let app_at = root.join("src/front/app.at");
    NodeDesktopBridge::load_app(&app_at, 1, &|source| {
        seen.map(|seen| seen.lock().unwrap().push(source.to_string()));
        // 只有入口单元有 `hits`：改写必须落到被编译的文本上。
        if rewrite_hits {
            source.replace("var hits int = 0", "var hits int = 5")
        } else {
            source.to_string()
        }
    })
    .unwrap_or_else(|error| panic!("the multi-unit app must load: {error}"))
}

fn int_state(bridge: &NodeDesktopBridge, field: &str) -> i64 {
    use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;
    bridge
        .states(0)
        .unwrap_or_else(|| panic!("instance 0 live"))
        .into_iter()
        .find(|(name, _)| name == field)
        .map(|(_, value)| match value {
            AceStateValue::Int(i) => i as i64,
            other => panic!("{field} is not int: {other:?}"),
        })
        .unwrap_or_else(|| panic!("field {field} present"))
}

/// 本次 bridge 的会话证据（串行套件下 sessions 累积，取末位）。
fn own_session(bridge: &NodeDesktopBridge) -> serde_json::Value {
    let evidence = bridge.evidence();
    evidence["sessions"]
        .as_array()
        .unwrap()
        .last()
        .expect("own session recorded")
        .clone()
}

#[test]
fn load_app_builds_the_entry_with_its_sibling_units_through_the_rewrite() {
    ui980::require_prepared();
    let root = project("load");
    let seen = Mutex::new(Vec::new());
    let mut bridge = load(&root, Some(&seen), true);
    // 三个单元的原始源都先经过 rewrite：入口、兄弟 widget、store 单元。
    let seen = seen.into_inner().unwrap();
    let probe = "Http.get_json(\"/api/__ace_cache_probe__\")\nHttp.get_json(\"auto:back:/api/__ace_cache_probe__\")";
    assert_eq!(seen.iter().filter(|s| s.as_str() == probe).count(), 1);
    let seen: Vec<_> = seen.into_iter().filter(|s| s != probe).collect();
    assert_eq!(seen.len(), 3, "one raw source per unit: {seen:?}");
    assert!(seen.iter().any(|s| s.contains("widget App")));
    assert!(seen.iter().any(|s| s.contains("widget Panel")));
    assert!(seen.iter().any(|s| s.contains("store CounterStore")));
    // 磁盘语料没动，被编译的是改写后的文本。
    assert_eq!(
        std::fs::read_to_string(root.join("src/front/app.at")).unwrap(),
        APP,
        "the corpus on disk is never changed"
    );
    bridge.open().expect("open");
    assert_eq!(int_state(&bridge, "hits"), 5, "the rewritten source is what was compiled");
    // 兄弟单元与共享 store 都进了同一个包：store 字段内联在根上。
    assert_eq!(int_state(&bridge, "st_count"), 0);
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_scripted_click_reaches_the_checked_package_lane() {
    ui980::require_prepared();
    let root = project("click");
    let mut bridge = load(&root, None, false);
    bridge.open().expect("open");
    // 证据：当前帧的受检事件按 target 列出——子组件的按钮是其中一项。
    let actions = own_session(&bridge)["package_actions"][0]
        .as_array()
        .expect("the published frame lists its actions")
        .clone();
    let bump = actions
        .iter()
        .find(|action| action["message"] == "Bump")
        .unwrap_or_else(|| panic!("the child's button is a reachable action: {actions:?}"));
    assert_eq!(bump["key"], "onclick");
    assert_eq!(bump["disabled"], false);
    let target = bump["target"].as_u64().unwrap() as usize;

    bridge.install_script(vec![(1, ScriptStep::Click { instance: 0, target })]);
    let mut dispatched = Vec::new();
    for _ in 0..6 {
        if let StepOutcome::Dispatched { msg, .. } = bridge.step() {
            dispatched.push(msg);
        }
    }
    // 此前脚本点击只进旧车道队列，带受检视图的会话从不消费：这里会是空且永不结算。
    assert!(
        dispatched.iter().any(|msg| msg == "Bump"),
        "the scripted click is dispatched through the package lane: {dispatched:?}"
    );
    assert!(bridge.script_settled(), "the scripted click was consumed");
    // 子组件的 handler 调 store，共享的 store 字段回到根模型上。
    assert_eq!(int_state(&bridge, "st_count"), 1);
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_scripted_click_on_an_unknown_target_is_refused_and_not_counted() {
    ui980::require_prepared();
    let root = project("stale");
    let mut bridge = load(&root, None, false);
    bridge.open().expect("open");
    // 越界 target：带修订号的队列按帧校验后拒收，脚本不会把未知点击当成已交付。
    let actions = own_session(&bridge)["package_actions"][0].as_array().unwrap().len();
    bridge.install_script(vec![(1, ScriptStep::Click { instance: 0, target: actions + 40 })]);
    for _ in 0..4 {
        let _ = bridge.step();
    }
    assert!(
        bridge.dispatch_log.is_empty(),
        "an unknown target dispatches nothing: {:?}",
        bridge.dispatch_log
    );
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_scripted_typed_event_reaches_the_checked_package_lane_in_order() {
    ui980::require_prepared();
    let root = project("send");
    let mut bridge = load(&root, None, false);
    bridge.open().expect("open");
    let actions = own_session(&bridge)["package_actions"][0]
        .as_array()
        .expect("the published frame lists its actions")
        .clone();
    let bump = actions
        .iter()
        .find(|action| action["message"] == "Bump")
        .unwrap_or_else(|| panic!("the child's button is a reachable action: {actions:?}"));
    let target = bump["target"].as_u64().unwrap() as usize;
    bridge.install_script(vec![
        (1, ScriptStep::Click { instance: 0, target }),
        (1, ScriptStep::Send { instance: 0, message: "Nudge".into(), value: SendValue::Int(7) }),
        (2, ScriptStep::Send { instance: 0, message: "SetRate".into(), value: SendValue::Float(1.5) }),
    ]);
    let mut dispatched = Vec::new();
    for _ in 0..8 {
        if let StepOutcome::Dispatched { msg, .. } = bridge.step() {
            dispatched.push(msg);
        }
    }
    assert!(bridge.script_settled(), "the scripted events were consumed: {dispatched:?}");
    assert!(
        dispatched.iter().any(|msg| msg == "Nudge"),
        "the typed event is dispatched through the package lane: {dispatched:?}"
    );
    assert!(dispatched.iter().any(|msg| msg == "SetRate"), "{dispatched:?}");
    assert!(bridge.errors.is_empty(), "{:?}", bridge.errors);
    // int 载荷与 float 载荷各按自己的类型到达模型；与同一拍的点击同序，
    // 点击先入队。
    assert_eq!(int_state(&bridge, "st_count"), 1 + 7);
    let rate = bridge.states(0).unwrap().into_iter().find(|(name, _)| name == "st_rate");
    assert!(
        matches!(rate, Some((_, AceStateValue::F32(rate))) if rate == 1.5),
        "the float payload keeps its type: {rate:?}"
    );
    // 证据：dispatch_log 是包面每次派发的历史（同一拍先入队的点击在前），
    // package_states 是每个实例当前帧的模型（类型保留）。
    let messages: Vec<&str> = bridge.dispatch_log.iter().map(|(_, msg, _)| msg.as_str()).collect();
    assert_eq!(messages, ["Bump", "Nudge", "SetRate"], "the script's order is kept");
    let model = &own_session(&bridge)["package_states"][0];
    let count = model.as_array().unwrap().iter().find_map(|pair| {
        let pair = pair.as_array()?;
        (pair.first()?.as_str()? == "st_count").then(|| pair.get(1)?.as_i64())
    });
    assert_eq!(count.flatten(), Some(8), "the current model: {model}");
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_scripted_typed_event_to_an_undeclared_message_is_refused_by_name() {
    ui980::require_prepared();
    let root = project("send-refused");
    let mut bridge = load(&root, None, false);
    bridge.open().expect("open");
    bridge.install_script(vec![(
        1,
        ScriptStep::Send { instance: 0, message: "NoSuchMessage".into(), value: SendValue::Int(1) },
    )]);
    for _ in 0..4 {
        let _ = bridge.step();
    }
    assert!(
        bridge.errors.iter().any(|error| error.contains("NoSuchMessage")),
        "the refusal names the message: {:?}",
        bridge.errors
    );
    // 被拒的事件也算被宿主取走：脚本结算，模型不变。
    assert!(bridge.script_settled(), "a refused event still settles");
    assert_eq!(int_state(&bridge, "st_count"), 0);
    bridge.close_session().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
