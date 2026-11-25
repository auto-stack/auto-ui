use ace_core::source::packages::PackageModuleInput;
use auto_ui_runtime::ui::ace_node_desktop::{push_session_event, NodeDesktopBridge};
use auto_ui_runtime::ui::ace_package_sfc::generate_routed_package_sfcs;

fn unit(id: &str, source: &str) -> PackageModuleInput {
    PackageModuleInput {
        package: "fixture".into(),
        version: "1.0.0".into(),
        id: id.into(),
        source: source.into(),
        provider: None,
    }
}

fn reader() -> Vec<PackageModuleInput> {
    vec![
        unit("app", include_str!("fixtures/plan124/app.at")),
        unit("bookshelf", include_str!("fixtures/plan124/bookshelf.at")),
        unit(
            "book_detail",
            include_str!("fixtures/plan124/book_detail.at"),
        ),
        unit("settings", include_str!("fixtures/plan124/settings.at")),
        unit("broken", include_str!("fixtures/plan124/broken.at")),
        unit("reading", include_str!("fixtures/plan124/reading.at")),
        unit(
            "chapter_math",
            include_str!("fixtures/plan124/chapter_math.at"),
        ),
    ]
}

#[test]
fn iced_checked_textarea_sends_multiline_values_from_keyboard_edits() {
    use iced::keyboard::key::Named;
    use iced_test::simulator;

    let edit = |first: &str, second: &str| {
        let editor: iced::Element<'_, String> = iced_widget::TextEditor::with_value("")
            .id(iced::widget::Id::from("checked-editor"))
            .height(iced::Length::Fixed(100.0))
            .on_value(|text| text)
            .into();
        let mut viewport = simulator(editor);
        viewport.point_at(iced::Point::new(10.0, 12.0));
        viewport.simulate(simulator::click());
        viewport.typewrite(first);
        viewport.tap_key(Named::Enter);
        viewport.typewrite(second);
        viewport.into_messages().collect::<Vec<_>>()
    };
    assert_eq!(edit("甲", "乙"), ["甲", "甲\n", "甲\n乙"]);
    assert_eq!(edit("新", "页"), ["新", "新\n", "新\n页"]);
}

#[test]
fn route_sfc_keeps_hyphenated_and_underscored_page_files_distinct() {
    let app = r#"widget App {
    routes {
        "/code-editor" -> use code-editor
        "/code_editor" -> use code_editor
    }
    view {
        col { outlet }
    }
}
"#;
    let page = |label: &str| format!(r#"fn seed() int {{ return 1 }}
widget Page {{
    model {{ count int = seed() }}
    view {{ text "{label}" {{}} }}
}}
"#);
    let units = [
        unit("app", app),
        unit("code-editor", &page("Dash page")),
        unit("code_editor", &page("Underscore page")),
    ];
    let product = generate_routed_package_sfcs(&units, "fixture::app").unwrap().unwrap();
    assert_eq!(product.paths, [
        ("/code-editor".into(), "code-editor".into()),
        ("/code_editor".into(), "code_editor".into()),
    ]);
    assert!(product.pages["code-editor"].contains("Dash page"));
    assert!(product.pages["code_editor"].contains("Underscore page"));
    let compiled = ace_core::source::age_package::compile_age_package(
        &units, "fixture::app", ace_av::age_component::LegacyWidgetAlias::Accept,
        &[ace_core::source::packages::PACKAGES_CAPABILITY.into()],
    ).unwrap();
    assert_ne!(
        compiled.symbol_of_in("fixture::code-editor", "seed").unwrap(),
        compiled.symbol_of_in("fixture::code_editor", "seed").unwrap(),
    );
}

#[test]
fn route_sfc_publishes_pages_and_local_diagnostics() {
    let product = generate_routed_package_sfcs(&reader(), "fixture::app")
        .expect("routed product")
        .expect("routes were projected");
    assert!(product.app.contains("<RouterView"), "{}", product.app);
    assert!(product.app.contains(r#"<RouterLink to="/book/17">"#), "{}", product.app);
    assert!(product.app.contains(r#"<RouterLink to="/settings">"#), "{}", product.app);
    let path = |name: &str| {
        product
            .paths
            .iter()
            .find(|(p, _)| p == name)
            .unwrap()
            .1
            .as_str()
    };
    assert_eq!(path("/"), "bookshelf");
    assert_eq!(
        path("/book/:id"),
        "book_detail",
        "{}",
        product.pages[path("/book/:id")]
    );
    let detail = &product.pages[path("/book/:id")];
    assert!(detail.contains("aceParam(\"id\", \"int\")"), "{detail}");
    assert!(
        detail.contains("onMounted(onInit)") && detail.contains("aceRouter.back()"),
        "{detail}"
    );
    assert!(detail.contains("Book detail page"), "{detail}");
    assert!(product.pages[path("/missing")].contains("module is missing"));
    assert!(product.pages[path("/broken")].contains("module has no page widget"));
    assert!(product.pages[path("/settings")].contains("Settings page"));
    let chapter = &product.pages[path("/book/:id/chapter/:ch")];
    assert!(
        chapter.contains("Chapter page") && chapter.contains("a2x_fn_"),
        "{chapter}"
    );
    assert!(
        chapter.contains("aceParam(\"id\"") && chapter.contains("aceParam(\"ch\""),
        "{chapter}"
    );
}

#[test]
fn p123_literal_route_uses_registered_vue_widgets() {
    let units = [
        unit("app", r#"widget App {
    routes {
        "/" -> use gallery
        "/live" -> use live
    }
    view { col { outlet } }
}"#),
        unit("gallery", r#"widget Gallery {
    model { unused int = 0 }
    view {
        col {
            hover_card {
                hover-card-trigger { button "Hover" {} }
                hover_card_content { text "Details" {} }
            }
            alert_dialog {
                alert_dialog_trigger { button "Open" {} }
                alert_dialog_content { alert_dialog_action "Continue" }
            }
            link (text: "Next", href: "/live") {}
            sidebar { text "Local sidebar" {} }
            imagesurface (fit: "contain") {}
            select (disabled: "false") {}
        }
    }
}"#),
        unit("live", r#"widget Live {
    msg { Increment }
    model { count int = 0 }
    on { .Increment -> { .count = .count + 1 } }
    view {
        col {
            button "Add" { onclick: .Increment }
            text .count {}
        }
    }
}"#),
    ];
    let product = generate_routed_package_sfcs(&units, "fixture::app").unwrap().unwrap();
    let gallery = &product.pages["gallery"];
    for expected in [
        "from '@/components/ui/hover-card'",
        "from '@/components/ui/alert-dialog'",
        "<HoverCardTrigger",
        "<HoverCardContent",
        "<AlertDialogAction",
        r#"<router-link to="/live""#,
        "[contain:layout_paint]",
        "String('contain') === 'cover'",
        r#":disabled="false""#,
    ] {
        assert!(gallery.contains(expected), "missing {expected}: {gallery}");
    }
    assert!(!gallery.contains("<hover_card"), "{gallery}");
    let live = &product.pages["live"];
    assert!(live.contains("onIncrement") && live.contains("count.value"), "{live}");
}

#[test]
fn checked_navigation_menu_route_uses_vue_controls_and_keeps_link_destinations() {
    let units = [
        unit("app", r#"widget App {
    routes { "/navigationmenu" -> use menu }
    view { col { outlet } }
}"#),
        unit("menu", r##"widget Menu {
    model { activeTab str = "preview" }
    view {
        navigation-menu {
            navigation-menu-list {
                navigation-menu-item {
                    navigation-menu-link (href: "#overview") { text "Overview" {} }
                }
                navigation-menu-item {
                    navigation-menu-trigger { text "Components" }
                    navigation-menu-content {
                        navigation-menu-link (href: "#buttons") { text "Buttons and forms" {} }
                    }
                }
            }
        }
    }
}"##),
    ];
    let product = generate_routed_package_sfcs(&units, "fixture::app").unwrap().unwrap();
    assert_eq!(product.paths, [("/navigationmenu".into(), "menu".into())]);
    let page = &product.pages["menu"];
    for expected in [
        "from '@/components/ui/navigation-menu'",
        "<NavigationMenuTrigger",
        "<NavigationMenuContent",
        r##"<NavigationMenuLink :href="'#overview'""##,
        r##"<NavigationMenuLink :href="'#buttons'""##,
    ] {
        assert!(page.contains(expected), "missing {expected}: {page}");
    }
}

#[cfg(windows)]
#[test]
fn iced_navigation_menu_restores_focus_and_releases_the_routed_session() {
    use auto_ui_runtime::ui::{
        ace_node_desktop::{install_bridge, with_bridge, AceNodeDesktopWindow, NodeDesktopMsg},
        ace_source_prep::prepare_component_source,
        iced::ComponentIced,
        Component, View,
    };

    fn button(view: &View<NodeDesktopMsg>, name: &str) -> Option<NodeDesktopMsg> {
        match view {
            View::Button { label, onclick, .. } if label == name => Some(onclick.clone()),
            View::Column { children, .. } | View::Row { children, .. } => {
                children.iter().find_map(|child| button(child, name))
            }
            View::Container { child, .. } | View::Scrollable { child, .. }
                | View::FocusTarget { child, .. } => button(child, name),
            View::MouseArea { content, .. } => button(content, name),
            _ => None,
        }
    }

    assert!(std::env::var_os("ACE_NODE_DESKTOP_PREPARED_RUSTC").is_some());
    let fixture = tempfile::tempdir().unwrap();
    let app_path = if let Some(gallery) = std::env::var_os("PLAN121_ORIGINAL_GALLERY") {
        std::path::PathBuf::from(gallery).join("src/front/app.at")
    } else {
        let front = fixture.path().join("src/front");
        std::fs::create_dir_all(front.join("pages")).unwrap();
        let app = front.join("app.at");
        std::fs::write(&app, r#"widget App {
    routes {
        "/" -> use row
        "/navigationmenu" -> use menu
        "/row" -> use row
    }
    view {
        col {
            link (to: "/navigationmenu") { text "NavigationMenu" {} }
            link (to: "/row") { text "Row" {} }
            outlet
        }
    }
}"#).unwrap();
        std::fs::write(front.join("pages/row.at"), "widget RowPage { view { text \"Row page\" {} } }").unwrap();
        std::fs::write(front.join("pages/menu.at"), r##"widget Menu {
    view {
        navigation-menu {
            navigation-menu-list {
                navigation-menu-item {
                    navigation-menu-link (href: "#overview") { text "Overview" {} }
                }
                navigation-menu-item {
                    navigation-menu-trigger { text "Components" }
                    navigation-menu-content {
                        navigation-menu-link (href: "#buttons") { text "Buttons and forms" {} }
                    }
                }
            }
        }
    }
}"##).unwrap();
        app
    };
    let source = std::fs::read_to_string(&app_path).unwrap();
    let source = app_path.ancestors().find(|path| path.join("pac.at").is_file())
        .map_or(source.clone(), |root| prepare_component_source(root, &source).unwrap().source);
    let mut bridge = NodeDesktopBridge::load(&source, app_path.to_str().unwrap(), 1).unwrap();
    bridge.open().unwrap();
    install_bridge(bridge);
    let mut window = AceNodeDesktopWindow::default();
    assert!(AceNodeDesktopWindow::native_accessibility_enabled(), "routed window must initialize accessibility before a menu mounts");
    let navigate = |window: &mut AceNodeDesktopWindow, name: &str, destination: &str| {
        let event = button(&window.view(), name).unwrap_or_else(|| panic!("missing route control {name}"));
        println!("Iced route control {destination}: {event:?}");
        window.on(event);
        window.on(NodeDesktopMsg::BridgeTick);
        let observed = with_bridge(|bridge| bridge.evidence()).unwrap();
        assert_eq!(observed["routes"]["current_path"], destination);
        assert!(observed["routes"]["error"].is_null(), "{}", observed["routes"]["error"]);
        observed["routes"]["page"]["session"].as_i64().unwrap()
    };
    let accessibility = |window: &AceNodeDesktopWindow, name: &str| {
        let tree = window.native_accessibility_tree().expect("Iced page accessibility tree");
        tree.nodes.into_iter().find(|(_, node)| node.label() == Some(name))
    };
    let focus = |window: &AceNodeDesktopWindow, name: &str| {
        let expected = accessibility(window, name).unwrap_or_else(|| panic!("missing focus target {name}"));
        assert_eq!(window.native_accessibility_tree().unwrap().focus, expected.0, "expected {name}");
    };
    let press = |window: &mut AceNodeDesktopWindow, key: &str| {
        assert!(window.key_bindings().contains_key(key), "missing Iced key binding {key}");
        window.on(window.key_message(key).unwrap_or_else(|| panic!("Iced did not dispatch {key}")));
    };

    let first = navigate(&mut window, "NavigationMenu", "/navigationmenu");
    let mut iced_view = iced_test::simulator(window.view_iced());
    assert!(iced_view.find("Components").unwrap().visible_bounds().is_some());
    assert!(accessibility(&window, "Buttons and forms").is_none());
    assert_eq!(accessibility(&window, "Overview").unwrap().1.url(), Some("#overview"));
    press(&mut window, "Tab");
    focus(&window, "Overview");
    press(&mut window, "ArrowRight");
    focus(&window, "Components");
    press(&mut window, "Enter");
    assert_eq!(accessibility(&window, "Components").unwrap().1.is_expanded(), Some(true));
    press(&mut window, "ArrowDown");
    focus(&window, "Buttons and forms");
    assert_eq!(accessibility(&window, "Buttons and forms").unwrap().1.url(), Some("#buttons"));
    press(&mut window, "Escape");
    focus(&window, "Components");
    assert!(accessibility(&window, "Buttons and forms").is_none());
    press(&mut window, "ArrowDown");
    focus(&window, "Buttons and forms");
    press(&mut window, "Enter");
    focus(&window, "Components");
    assert!(accessibility(&window, "Buttons and forms").is_none());
    let followed = with_bridge(|bridge| bridge.evidence()).unwrap();
    let session = followed["sessions"].as_array().unwrap().iter().find(|session| session["id"] == first).unwrap();
    let menu = &session["widget_state"][0]["navigation_menu"];
    assert_eq!(menu["fragments"].as_object().unwrap().values().collect::<Vec<_>>(), [&serde_json::json!("#buttons")]);
    assert_eq!(followed["routes"]["current_path"], "/navigationmenu");
    press(&mut window, "ArrowDown");
    let stale = window.key_message("Escape").unwrap();
    navigate(&mut window, "Row", "/row");
    window.on(stale);
    let after = with_bridge(|bridge| bridge.evidence()).unwrap();
    let removed = after["sessions"].as_array().unwrap().iter().find(|session| session["id"] == first).unwrap();
    assert_eq!(removed["closed"], true);
    assert_eq!(removed["stale_rejected"], 1);
    assert!(removed["widget_state"][0]["focus"].is_null());
    assert_eq!(removed["widget_state"][0]["navigation_menu"]["open"], serde_json::json!({}));
    let second = navigate(&mut window, "NavigationMenu", "/navigationmenu");
    assert_ne!(first, second);
    assert_eq!(accessibility(&window, "Components").unwrap().1.is_expanded(), Some(false));
    assert!(accessibility(&window, "Buttons and forms").is_none());
    assert_eq!(window.native_accessibility_tree().unwrap().focus, accesskit::NodeId(1));
    with_bridge(|bridge| bridge.close_session()).unwrap().unwrap();
}

#[test]
fn native_front_routes_mount_the_checked_page_in_the_authored_outlet() {
    use auto_ui_runtime::ui::{
        ace_node_desktop::{host_session_stats, install_bridge, with_bridge, AceNodeDesktopWindow, NodeDesktopMsg},
        iced::ComponentIced,
        Component, View,
    };

    fn button(view: &View<NodeDesktopMsg>, name: &str) -> Option<NodeDesktopMsg> {
        match view {
            View::Button { label, onclick, .. } if label == name => Some(onclick.clone()),
            View::Column { children, .. } | View::Row { children, .. } => {
                children.iter().find_map(|child| button(child, name))
            }
            View::Scrollable { child, .. } | View::FocusTarget { child, .. } => button(child, name),
            _ => None,
        }
    }

    assert!(std::env::var_os("ACE_NODE_DESKTOP_PREPARED_RUSTC").is_some());
    let dir = tempfile::tempdir().unwrap();
    let front = dir.path();
    let pages = front.join("pages/nested");
    let components = front.join("components");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::create_dir_all(&components).unwrap();
    let app = r#"widget Gallery {
    use { package: official from "./components" }
    routes {
        "/" -> use intro
        "/tree-page" -> use tree-page
    }
    model { showNavigation bool = true }
    view {
        col (style: "h-screen overflow-hidden") {
            TopBanner {}
            col (style: "md:hidden") {
                text "Mobile only"
            }
            row (style: "flex-1 overflow-hidden") {
                aside (style: "hidden md:flex w-64 flex-col shrink-0") {
                    if .showNavigation {
                        sidebar_menu_button (to: "/tree-page") { text "Open tree" }
                    }
                }
                main (style: "flex-1 overflow-hidden flex flex-col") {
                    sidebar_provider (class: "w-full min-h-0 flex-1 flex-col") {
                        sidebar_content (style: "h-full") {
                            col {
                                text "Before outlet"
                                outlet (memo: true)
                                text "After outlet"
                            }
                        }
                    }
                }
            }
        }
    }
}
"#;
    let app_path = front.join("app.at");
    std::fs::write(&app_path, app).unwrap();
    std::fs::write(
        components.join("package.at"), "name: \"official\"\nversion: \"0.1.0\"\n",
    ).unwrap();
    std::fs::write(
        components.join("banner.at"), "widget TopBanner { view { text \"Gallery banner\" {} } }\n",
    ).unwrap();
    std::fs::write(
        components.join("leaf.at"), "widget TreeLeaf { view { text \"Authored tree leaf\" {} } }\n",
    ).unwrap();
    std::fs::write(pages.join("intro.at"), "widget Intro { view { text \"Original intro\" {} } }\n").unwrap();
    std::fs::write(pages.join("tree-page.at"), r#"widget TreePage {
    use { package: official from "../../components" }
    msg { Init, Back }
    model { count int = 0 }
    on {
        .Init -> { .count = .count + 1 }
        .Back -> { router.back() }
    }
    view {
        TreeLeaf {}
        text f"Mounts: ${.count}" {}
        button "Go back" { onClick: .Back }
    }
}
"#).unwrap();

    let mut bridge = NodeDesktopBridge::load(app, app_path.to_str().unwrap(), 1).unwrap();
    let shell = bridge.open().unwrap();
    install_bridge(bridge);
    let mut window = AceNodeDesktopWindow::default();
    let render = |window: &AceNodeDesktopWindow| format!("{:?}", window.view());
    let click = |window: &mut AceNodeDesktopWindow, name| {
        window.on(button(&window.view(), name).unwrap());
        with_bridge(|bridge| bridge.step()).unwrap()
    };
    assert!(render(&window).contains("Original intro"));
    let mut layout = iced_test::simulator(window.view_iced());
    assert!(layout.find("Mobile only").is_err());
    assert!(layout.find("Before outlet").unwrap().visible_bounds().is_some());
    layout.click("Open tree").expect("authored desktop sidebar link is visible");
    for message in layout.into_messages() {
        window.on(message);
    }
    with_bridge(|bridge| bridge.step()).unwrap();
    let rendered = render(&window);
    assert!(rendered.contains("Gallery banner"));
    assert!(rendered.contains("Mounts: 1"));
    let before = rendered.find("Before outlet").unwrap();
    let leaf = rendered.find("Authored tree leaf").unwrap();
    let after = rendered.find("After outlet").unwrap();
    assert!(before < leaf && leaf < after);
    let mut layout = iced_test::simulator(window.view_iced());
    let target = layout.find("Authored tree leaf").expect("routed leaf in Iced layout");
    let bounds = target.visible_bounds().expect("routed leaf inside the viewport");
    assert!(bounds.width > 0.0 && bounds.height > 0.0);
    assert!(layout.find("Go back").unwrap().visible_bounds().is_some());
    let back = button(&window.view(), "Go back").unwrap();
    let NodeDesktopMsg::PackageClick { session: page, .. } = back else {
        panic!("expected a checked page click");
    };
    assert_ne!(page, shell);
    click(&mut window, "Go back");
    assert!(render(&window).contains("Original intro"));
    window.on(back);
    assert_eq!(host_session_stats(page).unwrap().late_dropped, 1);
    click(&mut window, "Open tree");
    assert!(render(&window).contains("Mounts: 1"));
    with_bridge(|bridge| bridge.close_session()).unwrap().unwrap();
}

#[test]
fn routed_blog_contract_uses_the_checked_app_backend() {
    use auto_ui_runtime::ui::ace_package_sfc::generate_routed_front_sfc;

    assert!(std::env::var_os("ACE_NODE_DESKTOP_PREPARED_RUSTC").is_some());
    let fixture = tempfile::tempdir().unwrap();
    let src = fixture.path().join("src");
    let front = src.join("front");
    let back = src.join("back");
    std::fs::create_dir_all(front.join("pages")).unwrap();
    std::fs::create_dir_all(&back).unwrap();
    let original = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/ui/021-blog-viewer/src/back");
    for file in ["api.at", "db.at"] {
        std::fs::copy(original.join(file), back.join(file)).unwrap();
    }
    let app = front.join("app.at");
    let page = front.join("pages/articles.at");
    let shell = r#"widget App {
    routes { "/" -> use articles }
    view { col { outlet } }
}"#;
    std::fs::write(&app, shell).unwrap();
    std::fs::write(&page, r#"
use back.api: Article, list_posts, get_post, create_post, clap_post, delete_post
widget Articles {
    msg { Init, Poll }
    timer { Poll (every_ms: 250, when: false) }
    model {
        var count int = 0
        var article ?Article = None
        var updated int = 0
        var removed bool = false
        var absent bool = false
        var created int = 0
    }
    on {
        .Init -> {
            let rows = list_posts("Rust")
            .count = rows.len()
            .article = get_post(6)
            .updated = clap_post(6)
            .removed = delete_post(6)
            let deleted = get_post(6)
            .absent = deleted == None
            let new_post = create_post("Test article", "Plan author", "Rust", "Summary", "Body")
            .created = new_post.id
        }
        .Poll -> { .count = .count }
    }
    view {
        if .article == None { text "empty" {} }
        else { text .article.title {} }
    }
}
"#).unwrap();
    let product = generate_routed_front_sfc(&app, shell, &[page]).expect("generate routed app")
        .expect("checked product");
    let generated = &product.pages["articles"];
    assert!(generated.contains("auto:app:/api/posts"), "{generated}");
    assert!(generated.contains("method: 'DELETE'"));
    assert!(!generated.contains("import { fetchFileBackend }"));

    let mut bridge = NodeDesktopBridge::load_app(&app, 1, &str::to_owned).expect("load original API");
    for _ in 0..2 {
        bridge.open().expect("mount a fresh app backend");
        let evidence = bridge.evidence();
        let route = &evidence["routes"];
        assert!(route["error"].is_null(), "{route}");
        let page = &route["page"];
        let session = page["sessions"].as_array().unwrap().iter()
            .find(|session| session["id"] == page["session"]).unwrap();
        assert_eq!(session["package_states"][0], serde_json::json!([
            ["count", 2], ["updated", 13], ["removed", true], ["absent", true], ["created", 7]
        ]), "{route}");
        bridge.close_session().expect("release the app backend");
    }
}

#[test]
fn iced_routed_store_lives_with_the_application() {
    use auto_ui_runtime::ui::ace_node_desktop::ScriptStep;

    assert!(std::env::var_os("ACE_NODE_DESKTOP_PREPARED_RUSTC").is_some());
    let shell = r#"use store: Tally
widget App {
    routes {
        "/" -> use first
        "/second" -> use second
        "/broken" -> use broken
    }
    view {
        col {
            text f"shell ${.store.count}" {}
            link (to: "/second") { text "Second" }
            outlet
        }
    }
}
"#;
    let first = r#"use tally: Tally
widget First {
    msg { Init, Increment }
    model {
        var page_count int = 0
        var seen_at_mount int = 0
    }
    view {
        col {
            text f"first ${.store.count}" {}
            button "Increment" { onclick: .Increment }
        }
    }
    on {
        .Init -> { .seen_at_mount = .store.count }
        .Increment -> {
            .page_count += 1
            store.Bump()
        }
    }
}
"#;
    let second = r#"use tally: Tally
widget Second {
    msg { Init, Back }
    model { var seen_at_mount int = 0 }
    view {
        col {
            text f"second ${.store.count}" {}
            button "Back" { onclick: .Back }
        }
    }
    on {
        .Init -> { .seen_at_mount = .store.count }
        .Back -> { router.back() }
    }
}
"#;
    let tally = r#"store Tally {
    model { var count int = 0 }
    msg { Bump }
    on {
        .Bump -> { .count = .count + 1 }
    }
}
"#;
    let units = || vec![
        unit("app", shell),
        unit("first", first),
        unit("second", second),
        unit("tally", tally),
        unit("broken", "widget Broken {"),
    ];
    let vue = generate_routed_package_sfcs(&units(), "fixture::app").unwrap().unwrap();
    assert!(vue.app.contains("createCheckedStoreScope"));
    assert!(vue.pages["first"].contains("aceRoutedStoreScope = inject"));
    assert!(vue.pages["second"].contains("aceRouting.router.back()"));
    let (_, broken) = vue.paths.iter().find(|(path, _)| path == "/broken").unwrap();
    assert!(vue.pages[broken].contains("ace.route.page"));
    let mut a = NodeDesktopBridge::load_package(units(), "fixture::app", 1).expect("routed package");
    let mut b = NodeDesktopBridge::load_package(units(), "fixture::app", 1).expect("same routed package");
    let first_shell = a.open().expect("mount application A");
    let second_shell = b.open().expect("mount application B");
    let check = |app: &NodeDesktopBridge, path: &str, shared: i32, page_count: Option<i32>, seen: i32| {
        let evidence = app.evidence();
        let route = &evidence["routes"];
        assert!(route["error"].is_null(), "{route}");
        assert_eq!(route["current_path"], path);
        let session = |id: &serde_json::Value| evidence["sessions"].as_array().unwrap().iter()
            .find(|session| session["id"] == *id).unwrap();
        let shell = session(&evidence["session"]);
        assert_eq!(shell["package_states"][0], serde_json::json!([["st_count", shared]]));
        let page = session(&route["page"]["session"]);
        let mut fields = Vec::new();
        if let Some(count) = page_count {
            fields.push(serde_json::json!(["page_count", count]));
        }
        fields.extend([serde_json::json!(["seen_at_mount", seen]), serde_json::json!(["st_count", shared])]);
        assert_eq!(page["package_states"][0], serde_json::json!(fields));
        page["id"].as_i64().unwrap() as i32
    };
    let first_page = check(&a, "/", 0, Some(0), 0);
    let second_page = check(&b, "/", 0, Some(0), 0);
    a.install_script(vec![
        (1, ScriptStep::ClickPage { instance: 0, target: 0 }),
        (2, ScriptStep::Click { instance: 0, target: 0 }),
        (4, ScriptStep::ClickPage { instance: 0, target: 0 }),
    ]);
    a.step();
    check(&a, "/", 1, Some(1), 0);
    check(&b, "/", 0, Some(0), 0);
    let repeated = a.reopen().expect_err("an active application rejects reopen");
    assert!(repeated.starts_with("ace.desktop.session-already-open:"), "{repeated}");
    assert_eq!(a.session, Some(first_shell));
    assert_eq!(check(&a, "/", 1, Some(1), 0), first_page);
    assert_eq!(check(&b, "/", 0, Some(0), 0), second_page);
    a.step();
    check(&a, "/second", 1, None, 1);
    push_session_event(first_page, 0, 0);
    a.step();
    check(&a, "/second", 1, None, 1);
    a.step();
    let returned_page = check(&a, "/", 1, Some(0), 1);
    assert_ne!(returned_page, first_page);
    let evidence = a.evidence();
    let old_page = evidence["sessions"].as_array().unwrap().iter()
        .find(|session| session["id"] == first_page).unwrap();
    assert_eq!(old_page["closed"], true);
    assert_eq!(old_page["late_dropped"], 1);

    a.close_session().expect("unmount application A");
    let closed = a.evidence();
    assert!(closed["routes"]["page"].is_null());
    for id in [first_shell, returned_page] {
        let session = closed["sessions"].as_array().unwrap().iter()
            .find(|session| session["id"] == id).unwrap();
        assert_eq!(session["closed"], true, "session {id} must be retired");
    }
    assert_eq!(b.session, Some(second_shell));
    assert_ne!(a.reopen().expect("fresh mount"), first_shell);
    push_session_event(returned_page, 0, 0);
    a.step();
    check(&a, "/", 0, Some(0), 0);
    b.install_script(vec![(1, ScriptStep::ClickPage { instance: 0, target: 0 })]);
    b.step();
    check(&b, "/", 1, Some(1), 0);
    check(&a, "/", 0, Some(0), 0);
    a.close_session().unwrap();
    b.close_session().unwrap();
}

#[test]
fn av_package_routes_preserve_owner_across_navigation_and_reopen() {
    assert!(
        std::env::var_os("ACE_NODE_DESKTOP_PREPARED_RUSTC").is_some(),
        "prepare ui980 and set ACE_NODE_DESKTOP_PREPARED_RUSTC before running the AV route test"
    );
    let mut app =
        NodeDesktopBridge::load_package(reader(), "fixture::app", 1).expect("routed bridge");
    let shell = app.open().expect("shell open");
    let page_id = |app: &NodeDesktopBridge| {
        let observed = app.evidence();
        let route = &observed["routes"];
        assert!(route["error"].is_null(), "{route}");
        route["page"]["session"].as_i64().unwrap() as i32
    };
    use auto_ui_runtime::ui::ace_node_desktop::ScriptStep;
    let mut tick = 0;
    let mut click = |app: &mut NodeDesktopBridge, session, target| {
        tick += 1;
        if app.session == Some(session) {
            app.install_script(vec![(tick, ScriptStep::Click { instance: 0, target })]);
        } else if page_id(app) == session {
            app.install_script(vec![(tick, ScriptStep::ClickPage { instance: 0, target })]);
        } else {
            push_session_event(session, 0, target);
        }
        app.step();
    };
    assert_eq!(app.evidence()["routes"]["current_path"], "/");
    assert!(app.evidence()["routes"]["page"]["frames"][0]["texts"]
        .as_array().unwrap().iter().any(|text| text == "Bookshelf page"));
    let bookshelf = page_id(&app);
    click(&mut app, bookshelf, 0);
    assert_eq!(app.evidence()["routes"]["current_path"], "/book/17");
    assert!(app.evidence()["routes"]["page"]["frames"][0]["texts"]
        .as_array().unwrap().iter().any(|text| text == "Book detail page"));
    let detail = page_id(&app);
    click(&mut app, bookshelf, 0);
    click(&mut app, detail, 0);
    let observed = app.evidence();
    let state = observed["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == detail)
        .unwrap();
    assert_eq!(
        state["package_states"][0],
        serde_json::json!([["book_id", 17], ["total", 17]])
    );
    let stale = observed["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == bookshelf)
        .unwrap();
    assert_eq!(stale["late_dropped"], 1);

    click(&mut app, detail, 1);
    let returned = app.evidence();
    assert_eq!(returned["routes"]["current_path"], "/");
    assert_eq!(returned["routes"]["transitions"].as_array().unwrap().last().unwrap()["restored_focus"], true);
    let bookshelf = page_id(&app);
    click(&mut app, bookshelf, 0);
    let detail = page_id(&app);
    click(&mut app, shell, 1);
    assert_eq!(app.evidence()["routes"]["current_path"], "/book/42");
    click(&mut app, detail, 0);
    let next = page_id(&app);
    click(&mut app, next, 1);
    assert_eq!(app.evidence()["routes"]["current_path"], "/book/17");
    assert_ne!(page_id(&app), detail);

    click(&mut app, shell, 3);
    assert!(app.evidence()["routes"]["error"]
        .as_str()
        .unwrap()
        .contains("ace.route.no-match"));
    click(&mut app, shell, 2);
    assert_eq!(app.evidence()["routes"]["current_path"], "/settings");
    click(&mut app, shell, 6);
    let chapter = page_id(&app);
    click(&mut app, chapter, 0);
    let observed = app.evidence();
    let chapter_state = observed["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|session| session["id"] == chapter)
        .unwrap();
    assert_eq!(
        chapter_state["package_states"][0],
        serde_json::json!([["score", 77]])
    );
    let old_page = page_id(&app);
    app.close_session().unwrap();
    assert!(app.evidence()["routes"]["current_path"].is_null());
    assert_eq!(app.evidence()["frames"], serde_json::json!([]));
    app.reopen().unwrap();
    assert_eq!(app.evidence()["routes"]["current_path"], "/");
    assert_ne!(page_id(&app), old_page);
    #[cfg(windows)]
    {
        use auto_ui_runtime::ui::{
            ace_node_desktop::{install_bridge, with_bridge, AceNodeDesktopWindow, NodeDesktopMsg},
            iced::ComponentIced,
            Component,
        };
        use iced::advanced::renderer::Headless;
        use iced_runtime::user_interface::UserInterface;

        let reopened = page_id(&app);
        click(&mut app, reopened, 0);
        let detail = page_id(&app);
        click(&mut app, detail, 1);
        let restored = page_id(&app);
        install_bridge(app);
        let mut window = AceNodeDesktopWindow::default();
        let request = window.take_focus_request().expect("the returned bookshelf requests the original action's focus");
        let mut renderer = iced_test::futures::futures::executor::block_on(iced::Renderer::new(
            iced::Font::DEFAULT, 12.0_f32.into(), Some("tiny-skia"),
        )).unwrap();
        let mut ui = UserInterface::build(window.view_iced(), iced::Size::new(800.0, 700.0), Default::default(), &mut renderer);
        ui.operate(&mut renderer, &mut request.operation::<()>());
        let keys = iced_test::simulator::tap_key(iced::keyboard::key::Named::Enter, None).collect::<Vec<_>>();
        let mut messages = Vec::new();
        ui.update(&keys, iced::mouse::Cursor::Unavailable, &mut renderer, &mut iced::advanced::clipboard::Null, &mut messages);
        assert!(matches!(messages.as_slice(), [NodeDesktopMsg::PackageClick { session, target: 0, .. }] if *session == restored));
        for message in messages { window.on(message); }
        assert_eq!(with_bridge(|app| {
            app.step();
            app.evidence()["routes"]["current_path"].clone()
        }).unwrap(), "/book/17");
        with_bridge(NodeDesktopBridge::close_session).unwrap().unwrap();
    }
    #[cfg(not(windows))]
    app.close_session().unwrap();
}
