//! PLAN-116 T-03 / R-29：包面（checked package lane）的受控媒体投影与上行。
//!
//! 020/030 的原样多单元包跑在包面车道，`<video>` 与可拖 `<progress onseek>` 属于子组件
//! （`viewport.at` / `controls.at`）。此前只有组件面的受控 widget 渲染器投影它们；包面视图
//! 投影把 `<video>` 当普通容器，播放引擎从不启动，五个上行与 seek 也没有任何派发路径
//! （真窗实测：原样 020 打开后 `duration`/`current_time` 恒 0）。
//!
//! 本文件钉住：
//! * 包面帧把 `<video>` 的五个上行和 `<progress onseek>` 登记为受检事件（按元素路径 + 键）；
//! * 投影出 `View::Video`（下行属性取自已求值属性）与 `View::ProgressBar { on_seek }`；
//! * 上行报告经带修订号的队列派发到**元素所属的子组件**的 handler，载荷类型保留；
//! * 帧已前进时报告按元素与键重新解析，仍然送达；元素已不在帧里则拒收并计数；
//! * handler 的载荷声明与上行不符时，装载具名拒。
//!
//! 需要按序跑（`--test-threads=1`）：用例共用进程级的桥与 ui980 宿主。
#![cfg(all(windows, feature = "ace-bridge"))]

#[path = "support/ui980.rs"]
mod ui980;

use std::path::{Path, PathBuf};

use auto_ui_runtime::ui::ace_node_desktop::{
    install_bridge, with_bridge, AceNodeDesktopWindow, NodeDesktopBridge, NodeDesktopMsg, ScriptStep,
    SendValue,
};
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;
use auto_ui_runtime::ui::component::Component;
use auto_ui_runtime::ui::style::StyleClass;
use auto_ui_runtime::ui::view::{MediaEventPayload, View};

const APP: &str = "use media_store: MediaStore\n\
use deck: Deck\n\
widget App {\n\
    \x20   view {\n\
    \x20       col {\n\
    \x20           Deck()\n\
    \x20           text \"host\"\n\
    \x20       }\n\
    \x20   }\n\
}\n";

/// 020 `viewport.at` 的形：受控 `<video>` 属于子组件，状态在共享的 store 里；
/// 子组件的根是视觉隐藏的 1×1 absolute 媒体宿主。
const DECK: &str = "use media_store: MediaStore\n\
widget Deck {\n\
    \x20   msg {\n\
    \x20       OnTime(float),\n\
    \x20       OnDuration(float),\n\
    \x20       OnPlayState(bool),\n\
    \x20       OnEnded,\n\
    \x20       OnMediaError(str),\n\
    \x20       SeekFraction(float),\n\
    \x20       Toggle,\n\
    \x20       SwapSource\n\
    \x20   }\n\
    \x20   model { var src str = \"sample.mp3\" }\n\
    \x20   view {\n\
    \x20       col {\n\
    \x20           style: \"w-[1px] h-[1px] overflow-hidden absolute pointer-events-none opacity-0\"\n\
    \x20           if .store.shown {\n\
    \x20               video {\n\
    \x20                   src: .src\n\
    \x20                   paused: .store.playing == false\n\
    \x20                   position: 0.0\n\
    \x20                   volume: 85\n\
    \x20                   muted: false\n\
    \x20                   rate: 1.0\n\
    \x20                   key: \"deck-0\"\n\
    \x20                   ontimeupdate: .OnTime()\n\
    \x20                   onloadedmetadata: .OnDuration()\n\
    \x20                   onplaystatechange: .OnPlayState()\n\
    \x20                   onended: .OnEnded\n\
    \x20                   onmediaerror: .OnMediaError()\n\
    \x20               }\n\
    \x20               progress (value: .store.progress, max: 100.0, onseek: .SeekFraction())\n\
    \x20           } else {\n\
    \x20               text \"no deck\"\n\
    \x20           }\n\
    \x20           button \"toggle\" { onclick: .Toggle }\n\
    \x20           button \"swap\" { onclick: .SwapSource }\n\
    \x20       }\n\
    \x20   }\n\
    \x20   on {\n\
    \x20       .OnTime(sec float) -> { store.OnTime(sec) }\n\
    \x20       .OnDuration(sec float) -> { store.OnDuration(sec) }\n\
    \x20       .OnPlayState(is_playing bool) -> { store.OnPlayState(is_playing) }\n\
    \x20       .OnEnded -> { store.OnEnded() }\n\
    \x20       .OnMediaError(err str) -> { store.OnMediaError(err) }\n\
    \x20       .SeekFraction(fraction float) -> { store.SeekFraction(fraction) }\n\
    \x20       .Toggle -> { store.Toggle() }\n\
    \x20       .SwapSource -> {\n\
    \x20           if .src == \"sample.mp3\" {\n\
    \x20               .src = \"replacement.mp3\"\n\
    \x20           } else {\n\
    \x20               .src = \"sample.mp3\"\n\
    \x20           }\n\
    \x20       }\n\
    \x20   }\n\
}\n";

const STORE: &str = "store MediaStore {\n\
    \x20   model {\n\
    \x20       var playing bool = false\n\
    \x20       var seconds float = 0.0\n\
    \x20       var duration float = 0.0\n\
    \x20       var ended int = 0\n\
    \x20       var last_error str = \"\"\n\
    \x20       var seek_to float = 0.0\n\
    \x20       var progress float = 25.0\n\
    \x20       var shown bool = true\n\
    \x20   }\n\
    \x20   on {\n\
    \x20       .OnTime(sec float) -> { .seconds = sec }\n\
    \x20       .OnDuration(sec float) -> { .duration = sec }\n\
    \x20       .OnPlayState(is_playing bool) -> { .playing = is_playing }\n\
    \x20       .OnEnded -> { .ended = .ended + 1 }\n\
    \x20       .OnMediaError(err str) -> { .last_error = err }\n\
    \x20       .SeekFraction(fraction float) -> { .seek_to = fraction }\n\
    \x20       .Toggle -> { .shown = !.shown }\n\
    \x20   }\n\
}\n";

/// `ontimeupdate` 绑到了一个 int 载荷的 handler：播放引擎报的是秒数。
const BAD_DECK: &str = "widget Deck {\n\
    \x20   msg { OnTime(int) }\n\
    \x20   model { var seconds int = 0 }\n\
    \x20   view {\n\
    \x20       video {\n\
    \x20           src: \"sample.mp4\"\n\
    \x20           ontimeupdate: .OnTime()\n\
    \x20       }\n\
    \x20   }\n\
    \x20   on { .OnTime(sec int) -> { .seconds = sec } }\n\
}\n";

fn project(tag: &str, deck: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "p116-package-media-{tag}-{}-{}",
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
    std::fs::write(front.join("deck.at"), deck).unwrap();
    std::fs::write(front.join("media_store.at"), STORE).unwrap();
    root
}

fn load(root: &Path) -> Result<NodeDesktopBridge, String> {
    let app_at = root.join("src/front/app.at");
    NodeDesktopBridge::load_app(&app_at, 1, &|source| source.to_string())
}

/// 视图里的 `View::Video` 与 `View::ProgressBar`：各自绑定的上行 handler 一次调用的消息。
struct Reports {
    video: Option<(String, bool, i32, bool, f64, Option<String>)>,
    bar: Option<f32>,
    time: Option<NodeDesktopMsg>,
    duration: Option<NodeDesktopMsg>,
    play_state: Option<NodeDesktopMsg>,
    ended: Option<NodeDesktopMsg>,
    error: Option<NodeDesktopMsg>,
    seek: Option<NodeDesktopMsg>,
    /// The click of the deck's toggle button, as the current view offers it.
    toggle: Option<NodeDesktopMsg>,
    swap: Option<NodeDesktopMsg>,
}

fn reports(view: &View<NodeDesktopMsg>) -> Reports {
    let mut found = Reports {
        video: None,
        bar: None,
        time: None,
        duration: None,
        play_state: None,
        ended: None,
        error: None,
        seek: None,
        toggle: None,
        swap: None,
    };
    fn walk(view: &View<NodeDesktopMsg>, found: &mut Reports) {
        match view {
            View::Video {
                src, paused, volume, muted, rate, media_key, on_time_update, on_loaded_metadata,
                on_play_state, on_media_error, on_ended, ..
            } => {
                found.video = Some((src.clone(), *paused, *volume, *muted, *rate, media_key.clone()));
                found.time = on_time_update.as_ref().map(|h| h.call(MediaEventPayload::Time(12.5)));
                found.duration = on_loaded_metadata.as_ref().map(|h| h.call(MediaEventPayload::Duration(49.4)));
                found.play_state = on_play_state.as_ref().map(|h| h.call(MediaEventPayload::Playing(true)));
                found.error = on_media_error.as_ref().map(|h| h.call(MediaEventPayload::Error("bad codec".into())));
                found.ended = on_ended.clone();
            }
            View::ProgressBar { progress, on_seek, .. } => {
                found.bar = Some(*progress);
                found.seek = on_seek.as_ref().map(|h| h.call(0.5, 0.0));
            }
            View::Button { label, onclick, .. } if label == "toggle" => {
                found.toggle = Some(onclick.clone());
            }
            View::Button { label, onclick, .. } if label == "swap" => {
                found.swap = Some(onclick.clone());
            }
            View::Column { children, .. } | View::Row { children, .. } => {
                for child in children {
                    walk(child, found);
                }
            }
            View::Container { child, .. } | View::Scrollable { child, .. } => walk(child, found),
            View::FocusTarget { child, .. } | View::MouseArea { content: child, .. } => walk(child, found),
            _ => {}
        }
    }
    walk(view, &mut found);
    found
}

/// 共享 store 的字段（内联在根上，带 `st_` 前缀；这里按后缀取）。
fn state(suffix: &str) -> Option<AceStateValue> {
    with_bridge(|bridge| {
        bridge.states(0)?.into_iter().find(|(name, _)| name.ends_with(suffix)).map(|(_, value)| value)
    })
    .flatten()
}

fn is_absolute(view: &View<NodeDesktopMsg>) -> bool {
    matches!(view, View::Column { style: Some(style), .. }
        if style.classes.iter().any(|class| matches!(class, StyleClass::Absolute)))
}

/// 是否有一层无样式的列把子组件的 absolute 根单独包着（包面此前的站点包装）。
fn wrapped_absolute_root(view: &View<NodeDesktopMsg>) -> bool {
    match view {
        View::Column { style: None, children, .. } if children.len() == 1 => {
            is_absolute(&children[0]) || children.iter().any(wrapped_absolute_root)
        }
        View::Column { children, .. } | View::Row { children, .. } => children.iter().any(wrapped_absolute_root),
        View::Container { child, .. } | View::Scrollable { child, .. } => wrapped_absolute_root(child),
        View::FocusTarget { child, .. } | View::MouseArea { content: child, .. } => wrapped_absolute_root(child),
        _ => false,
    }
}

/// 子组件的 absolute 根是否与 `neighbour` 文本同为一个布局容器的直接子节点。
fn absolute_root_is_direct_child_of(view: &View<NodeDesktopMsg>, neighbour: &str) -> bool {
    let children: Vec<&View<NodeDesktopMsg>> = match view {
        View::Column { children, .. } | View::Row { children, .. } => children.iter().collect(),
        View::Container { child, .. } | View::Scrollable { child, .. } => vec![child.as_ref()],
        View::FocusTarget { child, .. } | View::MouseArea { content: child, .. } => vec![child.as_ref()],
        _ => Vec::new(),
    };
    children.iter().any(|child| is_absolute(child))
        && children.iter().any(|child| matches!(child, View::Text { content, .. } if content == neighbour))
        || children.iter().any(|child| absolute_root_is_direct_child_of(child, neighbour))
}

fn step(times: usize) {
    with_bridge(|bridge| {
        for _ in 0..times {
            let _ = bridge.step();
        }
    });
}

#[test]
fn package_lane_projects_media_and_routes_each_report_to_its_element_owner() {
    ui980::require_prepared();
    let root = project("reports", DECK);
    let mut bridge = load(&root).expect("the package with a media child loads");
    bridge.open().expect("open");
    install_bridge(bridge);
    let mut window = AceNodeDesktopWindow::default();
    let view = window.view();
    // 子组件的 absolute 根直接交给父布局，不隔一层列包装：包装会让它留在父列的
    // 流里（流内无内容），被 iced 的列布局压成 0×0，播放引擎随之不启动。
    assert!(!wrapped_absolute_root(&view), "an unstyled column wraps the deck's absolute root");
    assert!(absolute_root_is_direct_child_of(&view, "host"), "the deck's absolute root sits next to the host text");
    let found = reports(&view);

    // 下行：已求值属性原样进 View::Video；进度条按 value/max 归一。
    let (src, paused, volume, muted, rate, media_key) = found.video.expect("the package lane projects View::Video");
    assert_eq!(src, "sample.mp3");
    assert!(paused, "not playing yet");
    assert_eq!(volume, 85);
    assert!(!muted);
    assert_eq!(rate, 1.0);
    assert_eq!(media_key.as_deref(), Some("deck-0"));
    assert!((found.bar.unwrap_or(f32::NAN) - 0.25).abs() < 1e-6, "the seek bar is a progress bar");

    // 上行：六个 handler 都在第一版视图上取，之后帧每派发一次就前进一版。
    let messages = [
        found.duration.expect("onloadedmetadata"),
        found.time.expect("ontimeupdate"),
        found.play_state.expect("onplaystatechange"),
        found.ended.expect("onended"),
        found.error.expect("onmediaerror"),
        found.seek.expect("onseek"),
    ];
    assert!(matches!(messages[5], NodeDesktopMsg::PackageMedia { .. }), "{:?}", messages[5]);
    for message in &messages {
        window.on(message.clone());
        step(3);
    }
    assert_eq!(state("duration"), Some(AceStateValue::F32(49.4)));
    assert_eq!(state("seconds"), Some(AceStateValue::F32(12.5)));
    assert_eq!(state("playing"), Some(AceStateValue::Bool(true)));
    assert_eq!(state("ended"), Some(AceStateValue::Int(1)));
    assert_eq!(state("last_error"), Some(AceStateValue::Str("bad codec".into())));
    assert_eq!(state("seek_to"), Some(AceStateValue::F32(0.5)));
    with_bridge(|bridge| {
        assert!(bridge.errors.is_empty(), "{:?}", bridge.errors);
        assert_eq!(
            bridge.dispatch_log.iter().map(|(_, message, _)| message.as_str()).collect::<Vec<_>>(),
            ["OnDuration", "OnTime", "OnPlayState", "OnEnded", "OnMediaError", "SeekFraction"]
        );
    });

    // 元素离开帧之后：旧视图的 handler 再报，按元素与键找不到绑定，拒收并计数，不派发。
    window.on(reports(&window.view()).toggle.expect("the deck's toggle button"));
    step(6);
    assert_eq!(state("shown"), Some(AceStateValue::Bool(false)));
    assert!(reports(&window.view()).video.is_none(), "the video left the frame");
    let count = || {
        with_bridge(|bridge| {
            let session = bridge.evidence()["sessions"].as_array().unwrap().last().unwrap().clone();
            (bridge.dispatch_log.len(), session["stale_rejected"].as_u64().unwrap())
        })
        .unwrap()
    };
    let (before, rejected) = count();
    window.on(messages[1].clone());
    step(3);
    let (after, rejected_after) = count();
    assert_eq!(after, before, "nothing of it is dispatched");
    assert!(rejected_after > rejected, "the stale report is counted: {rejected} -> {rejected_after}");
    with_bridge(|bridge| bridge.close_session().unwrap());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn old_video_reports_cannot_cross_a_source_change_or_return_to_the_same_url() {
    ui980::require_prepared();
    let root = project("source-generation", DECK);
    let mut bridge = load(&root).expect("load");
    bridge.open().expect("open");
    install_bridge(bridge);
    let mut window = AceNodeDesktopWindow::default();
    let first = reports(&window.view());
    let old_duration = first.duration.expect("first duration callback");
    let old_ended = first.ended.expect("first ended callback");

    window.on(first.swap.expect("swap to the second source"));
    window.on(old_ended.clone());
    window.on(old_duration.clone());
    step(6);
    let second = reports(&window.view());
    assert_eq!(second.video.unwrap().0, "replacement.mp3");
    assert_eq!(state("ended"), Some(AceStateValue::Int(0)));
    assert_eq!(state("duration"), Some(AceStateValue::F32(0.0)));
    window.on(old_duration.clone());
    step(4);
    assert_eq!(state("duration"), Some(AceStateValue::F32(0.0)));

    window.on(second.duration.expect("second duration callback"));
    window.on(second.ended.expect("second ended callback"));
    step(6);
    assert_eq!(state("duration"), Some(AceStateValue::F32(49.4)));
    assert_eq!(state("ended"), Some(AceStateValue::Int(1)));

    window.on(reports(&window.view()).swap.expect("return to the first URL"));
    step(4);
    assert_eq!(reports(&window.view()).video.unwrap().0, "sample.mp3");
    window.on(old_ended.clone());
    step(4);
    assert_eq!(state("ended"), Some(AceStateValue::Int(1)));
    with_bridge(|bridge| {
        assert_eq!(stale_rejected(bridge), 4);
        bridge.close_session().unwrap();
    });
    window.on(old_ended);
    with_bridge(|bridge| {
        assert_eq!(bridge.evidence()["sessions"][0]["late_dropped"].as_u64(), Some(1));
    });
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_ordinary_pointer_click_does_not_settle_a_refused_scripted_click() {
    ui980::require_prepared();
    let root = project("pointer-settlement", DECK);
    let mut bridge = load(&root).expect("load");
    bridge.open().expect("open");
    bridge.install_script(vec![(1, ScriptStep::Click { instance: 0, target: usize::MAX })]);
    install_bridge(bridge);
    let mut window = AceNodeDesktopWindow::default();
    window.on(reports(&window.view()).toggle.expect("ordinary pointer button"));
    step(4);
    assert_eq!(state("shown"), Some(AceStateValue::Bool(false)));
    with_bridge(|bridge| {
        assert_eq!(stale_rejected(bridge), 1);
        assert!(!bridge.script_settled());
        bridge.close_session().unwrap();
    });
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_scripted_send_to_a_media_binding_is_delivered_as_that_elements_report() {
    ui980::require_prepared();
    let root = project("scripted-seek", DECK);
    let mut bridge = load(&root).expect("the package with a media child loads");
    bridge.open().expect("open");
    // `SeekFraction` 是子组件的消息，按名字发不到入口；它被进度条绑定，
    // 于是作为进度条的上行报告送达（与指针拖动同一条路）。
    bridge.install_script(vec![(
        1,
        ScriptStep::Send { instance: 0, message: "SeekFraction".into(), value: SendValue::Float(0.25) },
    )]);
    install_bridge(bridge);
    step(6);
    assert!(with_bridge(|bridge| bridge.script_settled()).unwrap(), "the scripted report was consumed");
    assert_eq!(state("seek_to"), Some(AceStateValue::F32(0.25)));
    with_bridge(|bridge| {
        assert!(bridge.errors.is_empty(), "{:?}", bridge.errors);
        assert_eq!(bridge.dispatch_log.iter().map(|(_, message, _)| message.as_str()).collect::<Vec<_>>(), ["SeekFraction"]);
    });
    with_bridge(|bridge| bridge.close_session().unwrap());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_scripted_click_survives_a_frame_that_only_moved_the_model_on() {
    ui980::require_prepared();
    let root = project("scripted-click", DECK);
    let mut bridge = load(&root).expect("the package with a media child loads");
    bridge.open().expect("open");
    let toggle = toggle_target(&bridge);
    bridge.install_script(vec![(1, ScriptStep::Click { instance: 0, target: toggle })]);
    install_bridge(bridge);
    let mut window = AceNodeDesktopWindow::default();
    let found = reports(&window.view());
    // 播放中每次上行报告都发布新帧。报告先入队，脚本点击排在它后面：取到点击时
    // 帧已经前进了一版，但这一帧只动了模型值，事件没变——脚本点击照常送达。
    // （原样 020 真窗实测：放宽之前，脚本里的暂停/恢复/换曲三次点击全被判过期。）
    window.on(found.time.expect("ontimeupdate"));
    step(6);
    assert!(with_bridge(|bridge| bridge.script_settled()).unwrap(), "the scripted click was consumed");
    assert_eq!(state("seconds"), Some(AceStateValue::F32(12.5)));
    assert_eq!(state("shown"), Some(AceStateValue::Bool(false)), "the scripted click is taken after the report");
    with_bridge(|bridge| {
        assert_eq!(
            bridge.dispatch_log.iter().map(|(_, message, _)| message.as_str()).collect::<Vec<_>>(),
            ["OnTime", "Toggle"]
        );
        assert_eq!(stale_rejected(bridge), 0);
    });
    // 指针点击的纪律不变：仍绑定它准备时的那一版修订号，重放的旧消息拒收并计数。
    let pointer = reports(&window.view()).toggle.expect("the deck's toggle button");
    window.on(pointer.clone());
    step(4);
    assert_eq!(state("shown"), Some(AceStateValue::Bool(true)));
    window.on(pointer);
    step(4);
    assert_eq!(state("shown"), Some(AceStateValue::Bool(true)), "a replayed pointer click is not delivered");
    with_bridge(|bridge| {
        assert_eq!(stale_rejected(bridge), 1);
        bridge.close_session().unwrap();
    });
    let _ = std::fs::remove_dir_all(&root);
}

fn toggle_target(bridge: &NodeDesktopBridge) -> usize {
    bridge.evidence()["sessions"].as_array().unwrap().last().unwrap()["package_actions"][0]
        .as_array().unwrap().iter()
        .find(|action| action["message"] == "Toggle")
        .expect("the toggle button is a reachable action")["target"]
        .as_u64().unwrap() as usize
}

fn stale_rejected(bridge: &NodeDesktopBridge) -> u64 {
    bridge.evidence()["sessions"].as_array().unwrap().last().unwrap()["stale_rejected"].as_u64().unwrap()
}

#[test]
fn a_media_binding_whose_handler_takes_another_payload_is_refused_by_name() {
    ui980::require_prepared();
    let root = project("bad-payload", BAD_DECK);
    let outcome = match load(&root) {
        Err(error) => Err(error),
        Ok(mut bridge) => bridge.open(),
    };
    let error = outcome.expect_err("a mismatched media binding does not mount");
    assert!(
        error.contains("ace.desktop.media") && error.contains("OnTime") && error.contains("float"),
        "{error}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
