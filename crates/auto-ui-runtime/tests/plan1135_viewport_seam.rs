//! PLAN-1135（T-03 S2 前置实测）：受检 Iced 车道里，组合帧保留元素的 `id:` 与
//! `style:` 属性。
//!
//! 固定两个读码定不了的事实：作者写的 `id:`（含表达式）原样进入
//! `WidgetElement.properties`；子件的挂载 token 需要根组件也声明
//! `widget:context` 才有值（根不声明时为空），所以宿主协议不依赖 token，
//! 改按 `ChildInstance::position` 直接走到子件的宿主元素。
#[path = "support/ui980.rs"]
mod ui980;

use ace_av::age_package::WidgetViewItem;
use ace_core::source::packages::PackageModuleInput;
use auto_ui_runtime::ui::ace_node_desktop::{
    current_session, AceNodeDesktopWindow, NodeDesktopBridge,
};

fn unit(package: &str, id: &str, source: &str) -> PackageModuleInput {
    PackageModuleInput {
        package: package.into(),
        version: "1.0.0".into(),
        id: id.into(),
        source: source.into(),
        provider: None,
    }
}

const PAGE: &str = r#"widget App {
    use { package: widgets from "./widgets" }
    msg { HostContext(str, int) }
    bind { "widget:context" -> .HostContext }
    model {
        var token str = ""
        var width int = 0
    }
    on {
        .HostContext(token str, width int) -> {
            .token = token
            .width = width
        }
    }
    view {
        pane-grid {}
    }
}
"#;

const PANE: &str = r#"widget PaneGrid {
    msg { HostContext(str, int), Viewport(str), Ping }
    bind {
        "widget:context" -> .HostContext
        "widget:viewport" -> .Viewport
    }
    model {
        var token str = ""
        var width int = 0
        var vp str = ""
    }
    on {
        .HostContext(token str, width int) -> {
            .token = token
            .width = width
        }
        .Viewport(payload str) -> { .vp = payload }
        .Ping -> { .width = .width }
    }
    view {
        text f"tok:${.token}" {}
        text f"vp:${.vp}" {}
        button (text: "Ping", onclick: .Ping) {}
        col (id: .token + "-viewport", style: "overflow-auto h-40", row-height: "100", viewport-cols: "3") {
            grid (style: "grid grid-cols-3 gap-1") {
                col (style: "h-24") { text "a" {} }
                col (style: "h-24") { text "b" {} }
                col (style: "h-24") { text "c" {} }
                col (style: "h-24") { text "d" {} }
                col (style: "h-24") { text "e" {} }
                col (style: "h-24") { text "f" {} }
            }
        }
    }
}
"#;

fn units() -> Vec<PackageModuleInput> {
    vec![unit("app", "app", PAGE), unit("widgets", "pane_grid", PANE)]
}

/// `(tag, properties)` of every element in the composed frame, document order.
fn elements(items: &[WidgetViewItem], out: &mut Vec<(String, Vec<(String, String)>)>) {
    for item in items {
        if let WidgetViewItem::Element(element) = item {
            out.push((element.tag.clone(), element.properties.clone()));
            elements(&element.children, out);
        }
    }
}

#[test]
fn plan1135_authored_element_properties_reach_the_composed_frame() {
    let mut bridge = NodeDesktopBridge::load_package(units(), "app::app", 1).unwrap();
    ui980::require_prepared();
    bridge.open().unwrap();
    let _window = AceNodeDesktopWindow::default();
    let found = current_session(|session| {
        let mut out = Vec::new();
        elements(&session.package_frame(0).unwrap().view, &mut out);
        out
    })
    .unwrap();
    // An authored `id:` travels verbatim, expression evaluated, like `style:`.
    let scroll = found
        .iter()
        .find(|(tag, _)| tag == "col")
        .and_then(|(_, properties)| properties.iter().find(|(key, _)| key == "id"));
    let id = scroll
        .expect("the scroll container carries an id property")
        .1
        .clone();
    assert!(id.starts_with("av-") && id.ends_with("-viewport"), "{id}");
    assert!(
        found.iter().any(|(_, properties)| properties
            .iter()
            .any(|(key, value)| key == "style" && value.contains("overflow-auto"))),
        "the style property travels with it: {found:?}"
    );

    // The frame names the mounted child that waits for its visible range.
    let viewports =
        current_session(|session| session.package_frame(0).unwrap().viewports.clone()).unwrap();
    assert_eq!(viewports.len(), 1, "{viewports:?}");
    assert_eq!(
        viewports[0].position,
        vec![0],
        "the child is the root's first element"
    );
    assert_eq!(viewports[0].handler, "Viewport");
    let scroll = found
        .iter()
        .find(|(tag, _)| tag == "col")
        .expect("the scroll container")
        .1
        .clone();
    assert!(
        scroll.contains(&("row-height".to_string(), "100".to_string())),
        "{scroll:?}"
    );
}

fn texts(items: &[WidgetViewItem], out: &mut Vec<String>) {
    for item in items {
        match item {
            WidgetViewItem::Text(text) => out.push(text.clone()),
            WidgetViewItem::Element(element) => texts(&element.children, out),
            WidgetViewItem::Timer(_) => {}
        }
    }
}

/// The host delivers a range to the child's handler through the child event
/// path, and the child's view shows what it received.
#[test]
fn plan1135_host_delivers_the_visible_range_to_the_child() {
    let mut bridge = NodeDesktopBridge::load_package(units(), "app::app", 1).unwrap();
    ui980::require_prepared();
    bridge.open().unwrap();
    let _window = AceNodeDesktopWindow::default();
    let read = || {
        current_session(|session| {
            let frame = session.package_frame(0).unwrap();
            let mut out = Vec::new();
            texts(&frame.view, &mut out);
            (frame.revision, out)
        })
        .unwrap()
    };
    let (before, texts) = read();
    assert!(
        texts.contains(&"vp:".to_string()),
        "nothing delivered yet: {texts:?}"
    );

    let (node, position) = {
        let viewports =
            current_session(|session| session.package_frame(0).unwrap().viewports.clone()).unwrap();
        (viewports[0].node, viewports[0].position.clone())
    };
    bridge
        .dispatch_child_viewport(0, node, &position, "Viewport", r#"{"start":3,"end":9}"#)
        .expect("the child accepts the range");
    // The delivery is synchronous; a step only drains queued work.
    bridge.step();

    let (after, texts) = read();
    assert!(
        after > before,
        "the delivery published a new frame: {before} -> {after}"
    );
    assert!(
        texts.contains(&"vp:{\"start\":3,\"end\":9}".to_string()),
        "the child's view shows the delivered range: {texts:?}"
    );

    // An unknown position or handler is refused, not dropped silently.
    assert!(bridge
        .dispatch_child_viewport(0, node, &[7], "Viewport", "{}")
        .is_err());
    assert!(bridge
        .dispatch_child_viewport(0, node, &position, "NoSuchHandler", "{}")
        .is_err());
}

/// The renderer's read-back reaches the child, and only a changed range or a
/// changed frame makes the host deliver again.
#[test]
fn plan1135_geometry_readback_reaches_the_child_and_repeats_only_on_change() {
    use auto_ui_runtime::ui::ace_node_desktop::{
        install_bridge, with_bridge, NodeDesktopBridge, NodeDesktopMsg,
    };
    use auto_ui_runtime::ui::Component;

    let mut bridge = NodeDesktopBridge::load_package(units(), "app::app", 1).unwrap();
    ui980::require_prepared();
    bridge.open().unwrap();
    // The host reaches the bridge through the process cell, as a real window does.
    install_bridge(bridge);
    let _window = AceNodeDesktopWindow::default();
    let viewports =
        current_session(|session| session.package_frame(0).unwrap().viewports.clone()).unwrap();
    let position = viewports[0].position.clone();
    // The projector names the child's scroll container after its position.
    assert_eq!(viewports[0].handler, "Viewport");

    let geometry = |offset: f32| {
        format!(
            r#"{{"scroll_ctl_p1135v-{}":{{"viewport":[0.0,0.0,600.0,300.0],"offset":[0.0,{offset}],"content":[600.0,3000.0]}}}}"#,
            position
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join("-")
        )
    };
    let read = || {
        current_session(|session| {
            let frame = session.package_frame(0).unwrap();
            let mut out = Vec::new();
            texts(&frame.view, &mut out);
            (frame.revision, out)
        })
        .unwrap()
    };
    let vp = |texts: &[String]| {
        texts
            .iter()
            .find(|text| text.starts_with("vp:"))
            .cloned()
            .unwrap_or_default()
    };
    let viewport_events = || {
        with_bridge(|bridge| {
            bridge.evidence()["package_events"]
                .as_array()
                .map(|events| {
                    events
                        .iter()
                        .filter(|event| event["msg"] == "Viewport")
                        .count()
                })
                .unwrap_or(0)
        })
        .unwrap_or(0)
    };

    // No projector runs headless, so the frame's viewport target is registered here.
    NodeDesktopBridge::publish_viewport_targets(0);

    // First read-back: three rows of 100 px are visible at offset 0.
    NodeDesktopBridge::deliver_viewport_geometry(&geometry(0.0));
    let (first, texts) = read();
    assert!(
        vp(&texts).contains("\"start\":0,\"end\":9"),
        "{}",
        vp(&texts)
    );

    // The same geometry on an unchanged frame is not delivered again.
    NodeDesktopBridge::deliver_viewport_geometry(&geometry(0.0));
    assert_eq!(read().0, first, "no self-feeding delivery");
    assert_eq!(viewport_events(), 1);

    // Another event changes the child's frame: the range is delivered again.
    let target = current_session(|session| {
        let frame = session.package_frame(0).unwrap();
        frame
            .actions()
            .iter()
            .enumerate()
            .find(|(_, action)| action.source.message == "Ping")
            .unwrap()
            .0
    })
    .unwrap();
    let mut window = AceNodeDesktopWindow::default();
    window.on(current_session(|session| NodeDesktopMsg::PackageClick {
        session: session.id,
        instance: 0,
        revision: read().0,
        target,
    })
    .unwrap());
    with_bridge(|bridge| bridge.step());
    let after_ping = read().0;
    assert!(after_ping > first);
    NodeDesktopBridge::deliver_viewport_geometry(&geometry(0.0));
    assert!(
        read().0 > after_ping,
        "a changed frame hears the range again"
    );
    assert_eq!(viewport_events(), 2);

    // A scrolled range is delivered at once.
    with_bridge(|bridge| bridge.step());
    NodeDesktopBridge::deliver_viewport_geometry(&geometry(500.0));
    let (_, texts) = read();
    assert!(vp(&texts).contains("\"start\":15"), "{}", vp(&texts));
    assert_eq!(viewport_events(), 3);
}
