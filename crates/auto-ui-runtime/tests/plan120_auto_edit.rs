//! PLAN-120（U06 041）永久回归：`actions` 注册表在受检 Iced 上的触发。
//!
//! 判据：注册表里的 `shortcut` 进入窗口级快捷键表；按键派发到对应 handler 并
//! 改变应用 Store；带载荷的 handler 不进快捷键表；`bind` 在同一键上优先。
use ace_core::source::packages::PackageModuleInput;
use auto_ui_runtime::ui::ace_node_desktop::{
    install_bridge, with_bridge, AceNodeDesktopWindow, NodeDesktopBridge, NodeDesktopMsg,
};
use auto_ui_runtime::ui::iced::ComponentIced;
use auto_ui_runtime::ui::{Component, View};

fn unit(id: &str, source: &str) -> PackageModuleInput {
    PackageModuleInput {
        package: "fixture".into(),
        version: "1.0.0".into(),
        id: id.into(),
        source: source.into(),
        provider: None,
    }
}

const TALLY: &str = r#"store Tally {
    model { var count int = 0 }
    msg { Inc, Add }
    on {
        .Inc -> { .count = .count + 1 }
        .Add -> { .count = .count + 10 }
    }
}
"#;

fn app(extra_members: &str, actions: &str) -> String {
    format!(
        "use store: Tally\n\nwidget App {{\n{actions}\n    model {{ var local int = 0 }}\n    msg {{ Inc, Add }}\n{extra_members}\n    view {{\n        col {{\n            text \"count\"\n        }}\n    }}\n    on {{\n        .Inc -> {{ store.Inc() }}\n        .Add -> {{ store.Add() }}\n    }}\n}}\n"
    )
}

const ACTIONS: &str = r#"    actions {
        action (id: "tally.inc", handler: .Inc, title: "Inc", shortcut: "Ctrl+n")
        action (id: "tally.add", handler: .Add, title: "Add", shortcut: "Ctrl+Shift+a")
    }
"#;

fn mount(units: Vec<PackageModuleInput>) -> (AceNodeDesktopWindow, i64) {
    assert!(std::env::var_os("ACE_NODE_DESKTOP_PREPARED_RUSTC").is_some());
    let mut bridge = NodeDesktopBridge::load_package(units, "fixture::app", 1).expect("actions package");
    let session = bridge.open().expect("mount application");
    install_bridge(bridge);
    (AceNodeDesktopWindow::default(), session.into())
}

fn count(session: i64) -> i64 {
    let evidence = with_bridge(|bridge| bridge.evidence()).unwrap();
    let evidence = evidence["sessions"].as_array().unwrap().iter().find(|row| row["id"] == session).unwrap();
    evidence["package_states"][0].as_array().unwrap().iter()
        .find(|field| field[0] == "st_count").unwrap()[1].as_i64().unwrap()
}

fn press(window: &mut AceNodeDesktopWindow, key: &str) {
    assert!(window.key_bindings().contains_key(key), "missing shortcut {key}");
    let message = window.key_message(key).unwrap_or_else(|| panic!("Iced did not dispatch {key}"));
    window.on(message);
    window.on(NodeDesktopMsg::BridgeTick);
}

#[test]
fn iced_action_shortcuts_dispatch_to_the_same_handler_as_clicks() {
    let (mut window, session) = mount(vec![unit("app", &app("", ACTIONS)), unit("tally", TALLY)]);
    assert_eq!(count(session), 0);
    press(&mut window, "Ctrl+n");
    assert_eq!(count(session), 1);
    press(&mut window, "Ctrl+a");
    assert_eq!(count(session), 11);
    with_bridge(|bridge| bridge.close_session()).unwrap().unwrap();
}

/// 没有注册表时快捷键表为空——未声明 `actions` 的应用行为不变。
#[test]
fn iced_app_without_actions_has_no_shortcuts() {
    let (window, _session) = mount(vec![unit("app", &app("", "")), unit("tally", TALLY)]);
    assert!(window.key_bindings().is_empty(), "{:?}", window.key_bindings());
    with_bridge(|bridge| bridge.close_session()).unwrap().unwrap();
}

/// `bind` 与 `actions` 声明同一键时以 `bind` 为准。
#[test]
fn iced_bind_wins_over_an_action_on_the_same_key() {
    let bind = "    bind { \"Ctrl+n\" -> .Add }\n";
    let (mut window, session) = mount(vec![unit("app", &app(bind, ACTIONS)), unit("tally", TALLY)]);
    press(&mut window, "Ctrl+n");
    assert_eq!(count(session), 10, "the bind handler Add runs, not the action handler Inc");
    with_bridge(|bridge| bridge.close_session()).unwrap().unwrap();
}

/// 视图里的按钮与快捷键到达同一 handler。
#[test]
fn iced_view_button_and_shortcut_reach_one_handler() {
    let app = app("", ACTIONS).replace(
        "            text \"count\"\n",
        "            button (text: \"Add\") { onclick: .Add }\n",
    );
    let (mut window, session) = mount(vec![unit("app", &app), unit("tally", TALLY)]);
    let click = find_button(&window.view(), "Add").expect("the authored button");
    window.on(click);
    window.on(NodeDesktopMsg::BridgeTick);
    assert_eq!(count(session), 10);
    press(&mut window, "Ctrl+n");
    assert_eq!(count(session), 11);
    with_bridge(|bridge| bridge.close_session()).unwrap().unwrap();
}

fn find_button(view: &View<NodeDesktopMsg>, label: &str) -> Option<NodeDesktopMsg> {
    button_state(view, label).map(|(onclick, _)| onclick)
}

fn has_text(view: &View<NodeDesktopMsg>, needle: &str) -> bool {
    match view {
        View::Text { content, .. } => content.contains(needle),
        View::Column { children, .. } | View::Row { children, .. } => children.iter().any(|child| has_text(child, needle)),
        View::Container { child, .. } | View::Scrollable { child, .. } | View::FocusTarget { child, .. } => {
            has_text(child, needle)
        }
        View::MouseArea { content, .. } => has_text(content, needle),
        _ => false,
    }
}

/// `(onclick, disabled)`。
fn button_state(view: &View<NodeDesktopMsg>, label: &str) -> Option<(NodeDesktopMsg, bool)> {
    match view {
        View::Button { label: name, onclick, disabled, .. } if name == label => Some((onclick.clone(), *disabled)),
        View::Column { children, .. } | View::Row { children, .. } => {
            children.iter().find_map(|child| button_state(child, label))
        }
        View::Container { child, .. } | View::Scrollable { child, .. } | View::FocusTarget { child, .. } => {
            button_state(child, label)
        }
        View::MouseArea { content, .. } => button_state(content, label),
        _ => None,
    }
}

const TOOLED: &str = r#"    actions {
        action (id: "tally.inc", handler: .Inc, title: "Inc", icon: "plus", shortcut: "Ctrl+n",
                enabled_if: ".count > 0")
        action (id: "tally.add", handler: .Add, title: "Add", shortcut: "Ctrl+a")

        toolbar {
            item (action: "tally.inc")
            sep
            item (action: "tally.add")
            item (action: "tally.missing")
        }
    }
"#;

fn tooled_app() -> String {
    app("", TOOLED).replace(
        "            text \"count\"\n",
        "            row {\n                toolbar (style: \"ml-auto\") {}\n            }\n",
    )
}

fn tooled() -> (AceNodeDesktopWindow, i64) {
    mount(vec![unit("app", &tooled_app()), unit("tally", TALLY)])
}

/// 空的 `toolbar {}` 按注册表合成按钮，点击派发到该动作的 handler。
#[test]
fn iced_empty_toolbar_synthesizes_the_registered_buttons() {
    let (mut window, session) = tooled();
    let add = find_button(&window.view(), "Add").expect("the synthesized Add button");
    assert!(matches!(button_state(&window.view(), "Inc"), Some((_, true))), "Inc is disabled at count 0");
    assert!(has_text(&window.view(), "unknown action `tally.missing`"), "an unknown toolbar action is named on screen");
    window.on(add);
    window.on(NodeDesktopMsg::BridgeTick);
    assert_eq!(count(session), 10);
    assert!(matches!(button_state(&window.view(), "Inc"), Some((_, false))), "Inc enables once count > 0");
    let inc = find_button(&window.view(), "Inc").expect("Inc stays on screen");
    window.on(inc);
    window.on(NodeDesktopMsg::BridgeTick);
    assert_eq!(count(session), 11);
    with_bridge(|bridge| bridge.close_session()).unwrap().unwrap();
}

/// `enabled_if` 为假时快捷键与按钮都不派发，为真后恢复。
#[test]
fn iced_disabled_action_dispatches_neither_by_key_nor_by_button() {
    let (mut window, session) = tooled();
    assert!(window.key_bindings().contains_key("Ctrl+n"), "the disabled action keeps its binding");
    assert!(window.key_message("Ctrl+n").is_none(), "Ctrl+n does not dispatch at count 0");
    press(&mut window, "Ctrl+a");
    assert_eq!(count(session), 10);
    press(&mut window, "Ctrl+n");
    assert_eq!(count(session), 11);
    assert!(matches!(button_state(&window.view(), "Add"), Some((_, false))));
    with_bridge(|bridge| bridge.close_session()).unwrap().unwrap();
}
