//! Checked Vue routes share the application Store without imposing it on siblings.
#![cfg(feature = "ace-vue")]

use auto_project_model::{descriptor::SourceInfo, generation_request::GenerationRequest};
use auto_ui_tools::vue::{incremental_compile_changed, VueProject};
use std::fs;

const SHELL: &str = r#"widget App {
    routes {
        "/" -> use first
        "/other" -> use other
        "/settings" -> use settings
    }
    view {
        col {
            text "App"
            outlet
        }
    }
}
"#;
const CONSUMER: &str = r#"widget Counter {
    msg { Bump }
    view {
        col {
            text .store.total
            button (onclick: .Bump) { text "Change" }
        }
    }
    on { .Bump -> { store.Bump() } }
}
"#;

fn fixture() -> (tempfile::TempDir, GenerationRequest) {
    std::env::set_var("AUTO_UI_ACE_VUE", "1");
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let manifest = root.join("pac.at");
    fs::write(
        &manifest,
        "name: \"portal\"\nrender: \"vue\"\nshadcn: off\n",
    )
    .unwrap();
    let mut request = GenerationRequest::dynamic(SourceInfo::from_path(manifest));
    request.identity.name = Some("portal".into());
    let front = root.join("src/front");
    let pages = front.join("pages");
    fs::create_dir_all(&pages).unwrap();
    fs::write(
        front.join("shared_store.at"),
        include_str!(
            "../../auto-ui-runtime/tests/fixtures/plan068_routes/src/front/shared_store.at"
        ),
    )
    .unwrap();
    fs::write(
        front.join("app.at"),
        format!("use shared_store: SharedStore\n{SHELL}"),
    )
    .unwrap();
    for (name, module) in [("first", "store"), ("other", "shared_store")] {
        fs::write(
            pages.join(format!("{name}.at")),
            format!("use {module}: SharedStore\n{CONSUMER}"),
        )
        .unwrap();
    }
    fs::write(
        pages.join("settings.at"),
        "widget Settings { view { text \"Settings\" } }\n",
    )
    .unwrap();
    (workspace, request)
}

#[test]
fn checked_store_is_shared_by_consumers_and_absent_from_independent_page() {
    let (workspace, request) = fixture();
    let root = workspace.path();
    let project = VueProject::from_workspace_with_request(root, &request).unwrap();
    project.generate().unwrap();
    let src = project.output_dir.join("src");
    let read = |path: &str| fs::read_to_string(src.join(path)).unwrap();
    let router = read("router/index.ts");
    assert!(router.contains("@/pages/settings.vue"), "{router}");
    assert!(!router.contains("ace-route-error"));
    assert!(read("App.vue").contains("provideRoutedStore("));
    for page in ["first", "other"] {
        let component = read(&format!("pages/{page}.vue"));
        assert!(component.contains("\"app::shared_store\",\"SharedStore\""));
        assert!(component.contains("inject(Symbol.for('auto.checked-routed-stores')"));
    }
    assert!(read("pages/settings.vue").contains("Settings"));
    assert!(!read("pages/settings.vue").contains("app::shared_store"));

    let settings = root.join("src/front/pages/settings.at");
    let good = fs::read_to_string(&settings).unwrap();
    fs::write(&settings, format!("use store: UnknownStore\n{CONSUMER}")).unwrap();
    assert!(incremental_compile_changed(root, None).unwrap() > 0);
    assert!(read("pages/ace-route-error-2.vue").contains("UnknownStore"));
    assert!(read("router/index.ts").contains("@/pages/first.vue"));
    fs::write(&settings, good).unwrap();
    assert!(incremental_compile_changed(root, None).unwrap() > 0);
    assert_eq!(read("router/index.ts"), router);
}

#[test]
fn orphan_store_still_fails_package_admission() {
    let (workspace, request) = fixture();
    let front = workspace.path().join("src/front");
    fs::write(front.join("app.at"), SHELL).unwrap();
    for page in ["first", "other"] {
        fs::write(
            front.join(format!("pages/{page}.at")),
            "widget Page { view { text \"Hello\" } }\n",
        )
        .unwrap();
    }
    let error = VueProject::from_workspace_with_request(workspace.path(), &request)
        .err()
        .expect("unowned Store must be rejected")
        .to_string();
    assert!(
        error.contains("SharedStore") && error.contains("no checked widget consumer"),
        "{error}"
    );
}

#[test]
fn independent_route_dispatches_checked_text_payloads() {
    let (workspace, request) = fixture();
    let root = workspace.path();
    fs::write(
        root.join("src/front/pages/settings.at"),
        r#"widget Settings {
    msg { Init, SetFont(str) }
    model { var font_size str = "medium" }
    view {
        col {
            text .font_size
            button (onclick: .SetFont("large")) { text "Large" }
        }
    }
    on {
        .Init -> {
            let saved = storage.get("font-size")
            if saved != nil {
                if saved != "" { .font_size = saved }
            }
        }
        .SetFont(s str) -> {
            .font_size = s
            storage.set("font-size", s)
        }
    }
}
"#,
    )
    .unwrap();
    let project = VueProject::from_workspace_with_request(root, &request).unwrap();
    project.generate().unwrap();
    let host = fs::read_to_string(project.output_dir.join("src/lib/widgetHost.ts")).unwrap();
    assert!(host.contains("storage_get:") && host.contains("storage_set:"));
    let router = project.generate_router_file();
    assert!(router.contains("@/pages/settings.vue"), "{router}");
    assert!(project.components.iter().any(|(dir, name, code, _)| {
        dir == "pages"
            && name == "settings"
            && code.contains("SetFont")
            && code.contains("AcePackageView")
            && !code.contains("app::shared_store")
    }));
}

#[test]
fn routed_text_reads_keep_the_checked_http_descriptors() {
    let (workspace, request) = fixture();
    let root = workspace.path();
    fs::write(
        root.join("src/front/pages/settings.at"),
        r#"use shared_store: SharedStore
widget Report {
    msg { Init, Save }
    model { var report_text str = "waiting" }
    view {
        col {
            text .report_text
            button (onclick: .Save) { text "Save" }
        }
    }
    on {
        .Init -> { .report_text = Http.get("/api/report") }
        .Save -> { .report_text = Http.patch("/api/report", "patch-body") }
    }
}
"#,
    )
    .unwrap();
    let project = VueProject::from_workspace_with_request(root, &request).unwrap();
    let (_, _, code, _) = project
        .components
        .iter()
        .find(|(dir, name, _, _)| dir == "pages" && name == "settings")
        .unwrap_or_else(|| panic!("{}", project.generate_router_file()));
    assert!(code.contains("method: 'GET'"));
    assert!(code.contains("method: 'PATCH'"));
}
