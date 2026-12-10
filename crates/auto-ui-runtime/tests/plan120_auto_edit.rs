//! PLAN-120（U06 041）永久回归：`actions` 注册表在受检 Iced 上的触发。
//!
//! 判据：注册表里的 `shortcut` 进入窗口级快捷键表；按键派发到对应 handler 并
//! 改变应用 Store；带载荷的 handler 不进快捷键表；`bind` 在同一键上优先。
use ace_core::source::packages::PackageModuleInput;
use auto_ui_runtime::ui::ace_node_desktop::{
    install_bridge, with_bridge, AceNodeDesktopWindow, NodeDesktopBridge, NodeDesktopMsg,
};
use auto_ui_runtime::ui::iced::ComponentIced;
use auto_ui_runtime::ui::style::Style;
use auto_ui_runtime::ui::view::PopoverAnchor;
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

/// 桥是进程级的（`install_bridge`），用例必须串行——并行时彼此读到对方的会话。
/// 每个用例开头持有它到结束。
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
    let _serial = SERIAL.lock();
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
    let _serial = SERIAL.lock();
    let (window, _session) = mount(vec![unit("app", &app("", "")), unit("tally", TALLY)]);
    assert!(window.key_bindings().is_empty(), "{:?}", window.key_bindings());
    with_bridge(|bridge| bridge.close_session()).unwrap().unwrap();
}

/// `bind` 与 `actions` 声明同一键时以 `bind` 为准。
#[test]
fn iced_bind_wins_over_an_action_on_the_same_key() {
    let _serial = SERIAL.lock();
    let bind = "    bind { \"Ctrl+n\" -> .Add }\n";
    let (mut window, session) = mount(vec![unit("app", &app(bind, ACTIONS)), unit("tally", TALLY)]);
    press(&mut window, "Ctrl+n");
    assert_eq!(count(session), 10, "the bind handler Add runs, not the action handler Inc");
    with_bridge(|bridge| bridge.close_session()).unwrap().unwrap();
}

/// 视图里的按钮与快捷键到达同一 handler。
#[test]
fn iced_view_button_and_shortcut_reach_one_handler() {
    let _serial = SERIAL.lock();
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
        View::Button { content: Some(content), .. } => has_text(content, needle),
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

        // 工具栏项引用注册表里的两个 id；未知 id 现在在**源位置**被拒（见 core 的
        // `p120_actions_reject_an_unknown_toolbar_action_at_its_source_position`）。
        toolbar {
            item (action: "tally.inc")
            sep
            item (action: "tally.add")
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
    let _serial = SERIAL.lock();
    let (mut window, session) = tooled();
    fn toolbar_style(view: &View<NodeDesktopMsg>) -> Option<&Style> {
        match view {
            View::Row { style, children, .. } if children.iter().any(|child| {
                matches!(child, View::Button { label, .. } if label == "Add")
            }) => style.as_ref(),
            View::Row { children, .. } | View::Column { children, .. } => {
                children.iter().find_map(toolbar_style)
            }
            View::Container { child, .. } | View::Scrollable { child, .. } => toolbar_style(child),
            _ => None,
        }
    }
    let view = window.view();
    assert_eq!(toolbar_style(&view).unwrap().classes, Style::parse("ml-auto").unwrap().classes);
    let add = find_button(&view, "Add").expect("the synthesized Add button");
    assert!(matches!(button_state(&window.view(), "Inc"), Some((_, true))), "Inc is disabled at count 0");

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
    let _serial = SERIAL.lock();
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

/// PLAN-120 V-11（生成层）：无路由、入口导入同包 Store 的应用由受检视图持有
/// 应用级 Store，不引入路由器；调用方传入的 prep 源即使丢了 `use` 行也一样。
#[test]
fn non_routed_app_that_imports_a_store_owns_an_application_store() {
    let _serial = SERIAL.lock();
    use auto_ui_runtime::ui::ace_package_sfc::{generate_linked_front_sfc, same_package_store_import};

    let fixture = tempfile::tempdir().unwrap();
    let front = fixture.path().join("src/front");
    std::fs::create_dir_all(&front).unwrap();
    std::fs::write(
        fixture.path().join("pac.at"),
        "name: \"probe\"\nversion: \"1.0.0\"\nscene: \"ui\"\nrender: \"vue\"\n",
    )
    .unwrap();
    let app_at = front.join("app.at");
    std::fs::write(&app_at, &app("", ACTIONS).replace(
        "            text \"count\"\n",
        "            text f\"count is ${.store.count}\"\n",
    )).unwrap();
    std::fs::write(front.join("tally.at"), TALLY).unwrap();
    let modules = vec![front.join("tally.at")];
    assert_eq!(
        same_package_store_import(&app_at).as_deref().and_then(|path| path.file_name()).and_then(|name| name.to_str()),
        Some("tally.at"),
        "the `use store: Tally` alias resolves to the sibling store unit",
    );

    // Vue 组件面 prep 会抹掉 `use` 行；装配改用原始源，所以结果相同。
    let stripped: String = std::fs::read_to_string(&app_at).unwrap().lines()
        .map(|line| if line.starts_with("use ") { " ".repeat(line.len()) } else { line.to_string() })
        .collect::<Vec<_>>().join("\n");
    let product = generate_linked_front_sfc(&app_at, &stripped, &modules).unwrap()
        .expect("a non-routed Store application is generated");
    assert!(product.app.contains("createCheckedStoreScope"));
    assert!(product.app.contains("aceUseRoutedStore"), "the shell owns the application Store");
    assert!(!product.app.contains("vue-router"), "no router is imported");
    assert!(!product.app.contains("RouterView"), "no outlet is mounted");
    assert!(product.paths.is_empty() && product.pages.is_empty());
    assert_eq!(product.embedded_store_sources.len(), 1);
    assert!(product.app.contains("tally.add"), "the actions registry reached the view");

    // 不导入 Store 的单元不进这条路径。
    let plain = front.join("plain.at");
    std::fs::write(&plain, "widget Plain { view { text \"x\" {} } }").unwrap();
    assert!(same_package_store_import(&plain).is_none());
}

fn menubar_app() -> String {
    app("", "").replace("            text \"count\"\n", r#"
            text "count"
            row {
                menubar {
                    menubar-menu (value: "file") {
                        menubar-trigger "File"
                        menubar-content {
                            menubar-item (title: "Add", icon: "plus", shortcut: "Ctrl+A") { onclick: .Add }
                            menubar-separator
                            menubar-checkbox-item (title: "Inc", checked: true) { onclick: .Inc }
                            menubar-sub {
                                menubar-sub-trigger (text: "More")
                                menubar-sub-content {
                                    menubar-item (title: "Extra") { onclick: .Inc }
                                }
                            }
                        }
                    }
                }
            }
"#)
}

/// 第一个弹层：`(面板内容, 是否打开, 触发器消息, 点外部消息)`。
fn popover(
    view: &View<NodeDesktopMsg>,
) -> Option<(&View<NodeDesktopMsg>, bool, NodeDesktopMsg, Option<NodeDesktopMsg>)> {
    match view {
        View::Popover { anchor, content, open, on_dismiss, .. } => {
            let PopoverAnchor::Widget(anchor) = anchor else { return None };
            let View::Button { onclick: trigger, .. } = anchor.as_ref() else { return None };
            Some((content.as_ref(), *open, trigger.clone(), on_dismiss.clone()))
        }
        View::Column { children, .. } | View::Row { children, .. } => {
            children.iter().find_map(|child| popover(child))
        }
        View::Container { child, .. } | View::Scrollable { child, .. } | View::FocusTarget { child, .. } => {
            popover(child)
        }
        View::MouseArea { content, .. } => popover(content),
        _ => None,
    }
}

/// 第一个弹层的开合。
fn menu_open(view: &View<NodeDesktopMsg>) -> bool {
    popover(view).map(|menu| menu.1).unwrap_or(false)
}

/// 触发器切换开合；条目、分隔线、勾选条目都在弹层里；点击条目派发并收起。
#[test]
fn iced_menubar_trigger_toggles_and_items_dispatch() {
    let _serial = SERIAL.lock();
    let (mut window, session) = mount(vec![unit("app", &menubar_app()), unit("tally", TALLY)]);
    let trigger = {
        let view = window.view();
        let (content, open, trigger, _) = popover(&view).expect("the authored menubar menu");
        assert!(!open, "a menu starts closed");
        assert!(find_button(content, "Add").is_some(), "the Add item is in the menu");
        let View::Column { style: Some(style), children, .. } = content else {
            panic!("a styled menu panel");
        };
        assert!(style.classes.contains(&Style::parse("bg-popover").unwrap().classes[0]));
        assert!(matches!(children[1], View::Container { .. }), "the separator is a rule");
        assert!(has_text(&children[0], "Add"), "the visible icon row has its title");
        assert!(has_text(&children[0], "Ctrl+A"), "the visible row has its shortcut");
        assert!(find_button(content, "✓ Inc").is_some(), "a checked item carries its tick");
        trigger
    };
    window.on(trigger.clone());
    assert!(menu_open(&window.view()), "the trigger opens its menu");
    window.on(trigger.clone());
    assert!(!menu_open(&window.view()), "the trigger closes it again");
    window.on(trigger.clone());
    assert_eq!(count(session), 0);
    let view = window.view();
    let panel = popover(&view).expect("the menu").0;
    assert!(find_button(panel, "Extra").is_none(), "submenu starts collapsed");
    window.on(find_button(panel, "More").expect("submenu trigger"));
    assert!(menu_open(&window.view()), "opening a submenu keeps its parent visible");
    assert!(find_button(popover(&window.view()).expect("the menu").0, "Extra").is_some());
    let add = find_button(popover(&window.view()).expect("the menu").0, "Add").expect("the Add item");
    window.on(add);
    window.on(NodeDesktopMsg::BridgeTick);
    assert_eq!(count(session), 10);
    assert!(!menu_open(&window.view()), "picking an item closes the menu");
    window.on(trigger);
    assert!(find_button(popover(&window.view()).expect("the menu").0, "Extra").is_none());
    let inc =
        find_button(popover(&window.view()).expect("the menu").0, "✓ Inc").expect("the checked item");
    window.on(inc);
    window.on(NodeDesktopMsg::BridgeTick);
    assert_eq!(count(session), 11);
    with_bridge(|bridge| bridge.close_session()).unwrap().unwrap();
}

/// 点外部（弹层的 on_dismiss）只收起，不派发任何 handler。
#[test]
fn iced_menubar_dismiss_only_closes() {
    let _serial = SERIAL.lock();
    let (mut window, session) = mount(vec![unit("app", &menubar_app()), unit("tally", TALLY)]);
    window.on(popover(&window.view()).expect("the menu").2);
    assert!(menu_open(&window.view()));
    let dismiss = popover(&window.view()).expect("the open menu").3.expect("the popover dismisses");
    assert!(matches!(dismiss, NodeDesktopMsg::MenubarAction { target: Some(_), .. }));
    window.on(dismiss);
    assert!(!menu_open(&window.view()), "an outside click closes the menu");
    assert_eq!(count(session), 0);
    with_bridge(|bridge| bridge.close_session()).unwrap().unwrap();
}
/// PLAN-120（T-15，复审 F1）：受检编辑器的内容变化必须真的到达 `oninput`。
/// 这里发的是 Iced 编辑器 `on_change` 发出的同一条消息
/// （`NodeDesktopMsg::PackageEditorChange`），目标取帧里 `oninput` 的受检事件
/// 编号——不是绕过控件的 `send`。
#[test]
fn iced_editor_change_reaches_the_oninput_handler() {
    let _serial = SERIAL.lock();
    let app = app("", "")
        .replace(
            "    view {\n        col {\n            text \"count\"\n        }\n    }\n",
            "    view {\n        col {\n            code_editor (key: \"t1\", lang: \"auto\") {\n                content: \"x\"\n                oninput: .Inc\n            }\n        }\n    }\n",
        );
    let (mut window, session) = mount(vec![unit("app", &app), unit("tally", TALLY)]);
    let evidence = with_bridge(|bridge| bridge.evidence()).unwrap();
    let row = evidence["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == session)
        .unwrap();
    // `package_actions` 按实例分组（数组的数组）。
    let actions: Vec<_> = row["package_actions"]
        .as_array()
        .expect("package actions")
        .iter()
        .flat_map(|instance| instance.as_array().cloned().unwrap_or_default())
        .collect();
    let target = actions
        .iter()
        .find(|action| action["key"].as_str() == Some("oninput"))
        .unwrap_or_else(|| panic!("the editor's oninput target: {actions:?}"))["target"]
        .as_u64()
        .unwrap() as usize;
    assert_eq!(count(session), 0);
    auto_ui_runtime::ui::ace_node_desktop::push_editor_change(0, target);
    window.on(NodeDesktopMsg::BridgeTick);
    assert_eq!(
        count(session),
        1,
        "the editor's on_change must dispatch the authored oninput handler"
    );
    // 反面：同一个目标的**点击**仍是 stale（新输入种类没有把点击变成编辑变更）。
    window.on(NodeDesktopMsg::PackageClick {
        session: session as i32,
        instance: 0,
        revision: 0,
        target,
    });
    window.on(NodeDesktopMsg::BridgeTick);
    assert_eq!(count(session), 1, "a click on the oninput target must stay stale");
    with_bridge(|bridge| bridge.close_session()).unwrap().unwrap();
}
