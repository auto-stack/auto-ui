//! Checked Vue routes share the application Store without imposing it on siblings.
#![cfg(feature = "ace-vue")]

use auto_project_model::{descriptor::SourceInfo, generation_request::GenerationRequest};
use auto_ui_tools::vue::{incremental_compile_changed, VueProject};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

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

const FIRST: &str = r#"use.web greet, stamp, mark from "src/front/ports/greet.at"
widget First {
    msg { Greet, Stamp, Mark }
    model { var value str = "start" }
    view {
        col {
            text .value
            button (onclick: .Greet) { text "Change" }
            button (onclick: .Stamp) { text "Stamp" }
            button (onclick: .Mark) { text "Mark" }
        }
    }
    on {
        .Greet -> { .value = greet(.value) }
        .Stamp -> { .value = stamp().wait }
        .Mark -> { .value = mark(.value) }
    }
}
"#;
/// The stable port name carries a local function and forwards two others.
const GREET_WEB: &str = "use.web stamp, mark from \"src/front/stamp.ts\"\n\
    fn greet(name str) str { return \"web \" + name }\n";
/// The desktop adapter: the Web page must never read it.
const GREET_VM: &str = "fn greet(name str) str { return \"vm \" + name }\n";
const STAMP_TS: &str = "let stamps = 0;\n\
    // `export function decoy()` inside a string is not an export.\n\
    export const note = 'export function decoy(): string';\n\
    export async function stamp(): Promise<string> { return 'ts ' + ++stamps; }\n\
    export function mark(name: string): string { return 'ts ' + name; }\n";

/// A routed app with one page that calls Web ports through `X.at`.
fn portal() -> (tempfile::TempDir, GenerationRequest) {
    let (workspace, request) = fixture();
    let front = workspace.path().join("src/front");
    fs::remove_file(front.join("shared_store.at")).unwrap();
    fs::create_dir_all(front.join("ports")).unwrap();
    fs::write(
        front.join("app.at"),
        r#"widget App {
    routes {
        "/" -> use first
        "/other" -> use other
    }
    view {
        col {
            text "App"
            outlet
        }
    }
}
"#,
    )
    .unwrap();
    fs::write(front.join("ports/greet.web.at"), GREET_WEB).unwrap();
    fs::write(front.join("ports/greet.vm.at"), GREET_VM).unwrap();
    fs::write(front.join("stamp.ts"), STAMP_TS).unwrap();
    fs::write(front.join("pages/first.at"), FIRST).unwrap();
    fs::write(
        front.join("pages/other.at"),
        "widget Other { view { text \"other\" } }\n",
    )
    .unwrap();
    fs::remove_file(front.join("pages/settings.at")).unwrap();
    (workspace, request)
}

/// The pages the router names (so a stale file left by an earlier run does
/// not count) and the ext copies.
fn generated(root: &Path) -> BTreeMap<String, String> {
    let src = root.join("gen/front/vue/src");
    let mut files = BTreeMap::new();
    let router = fs::read_to_string(src.join("router/index.ts")).unwrap();
    for module in router.split("@/pages/").skip(1) {
        let name = module.split(".vue").next().unwrap();
        files.insert(
            format!("pages/{name}.vue"),
            fs::read_to_string(src.join("pages").join(format!("{name}.vue"))).unwrap(),
        );
    }
    if let Ok(entries) = fs::read_dir(src.join("ext/src/front")) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            files.insert(
                format!("ext/src/front/{name}"),
                fs::read_to_string(&path).unwrap(),
            );
        }
    }
    files
}

/// The diagnostic line of every routed error page.
fn page_diagnostic(files: &BTreeMap<String, String>) -> String {
    files
        .iter()
        .filter(|(name, _)| name.contains("ace-route-error"))
        .map(|(_, code)| {
            code.lines()
                .find(|line| line.contains("data-ace-route-error"))
                .unwrap_or_default()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn checked_web_ports_bind_local_and_forwarded_functions() {
    let (workspace, request) = portal();
    let root = workspace.path();
    let first_at = root.join("src/front/pages/first.at");
    VueProject::from_workspace_with_request(root, &request)
        .unwrap()
        .generate()
        .unwrap();
    let clean = generated(root);
    let first = &clean["pages/first.vue"];
    assert!(
        !first.contains("ace-route-error"),
        "{}",
        page_diagnostic(&clean)
    );
    assert!(
        page_diagnostic(&clean).is_empty(),
        "{}",
        page_diagnostic(&clean)
    );
    // The forwarded exports are imported from the ext copy and bound under
    // their call symbols; the awaited one suspends its handler.
    let imports: Vec<&str> = first
        .lines()
        .filter(|line| line.contains("ace_web_"))
        .collect();
    assert!(
        imports
            .iter()
            .any(|line| line.contains("{ stamp as ace_web_")
                && line.contains("'@/ext/src/front/stamp.ts'")),
        "{imports:#?}"
    );
    assert!(
        imports
            .iter()
            .any(|line| line.contains("{ mark as ace_web_")),
        "{imports:#?}"
    );
    assert!(first.contains("globalThis.__a2xWebImports") && first.contains("onBeforeUnmount("));
    assert!(first.contains("[\"Stamp\"]: { run: ") && first.contains("suspends: true"));
    assert!(
        !first.contains("vm "),
        "the desktop adapter reached the Web page"
    );
    assert_eq!(clean["ext/src/front/stamp.ts"], STAMP_TS);
    assert!(clean.contains_key("pages/other.vue"));

    // A wrong argument count is a named rejection, for this page only: the
    // binder's for a Web export, the ordinary one for a local port function.
    for (source, expected) in [
        (
            FIRST.replace("mark(.value)", "mark(.value, .value)"),
            "source.use-web.argument: app::first",
        ),
        (
            FIRST.replace("greet(.value)", "greet(.value, .value)"),
            "source.argument: app::first",
        ),
        // One name from two written paths, both resolvable.
        (
            format!("use.web mark from \"src/front/stamp.ts\"\n{FIRST}"),
            "source.use-web.conflict",
        ),
        (
            format!("use.web missing from \"src/front/ports/greet.at\"\n{FIRST}"),
            "source.use-web.signature",
        ),
        // A port that declares no function and forwards no export for the name.
        (
            FIRST.replace("greet, stamp, mark", "greet, stamp, mark, absent"),
            "declares no function `absent`",
        ),
        // Outside the project root.
        (
            FIRST.replace("src/front/ports/greet.at", "../outside/greet.ts"),
            "ace.web-port",
        ),
        // An export deleted from its Web module.
        (
            FIRST.to_string(),
            "`mark` forwarded to `src/front/stamp.ts`: `mark` is not exported by this module",
        ),
    ] {
        if source == FIRST {
            let renamed = STAMP_TS.replace("function mark(", "function marks(");
            fs::write(root.join("src/front/stamp.ts"), renamed).unwrap();
        }
        fs::write(&first_at, &source).unwrap();
        assert!(
            incremental_compile_changed(root, None).unwrap() > 0,
            "{expected}"
        );
        let files = generated(root);
        let diagnostic = page_diagnostic(&files);
        assert!(
            diagnostic.contains(expected),
            "want {expected}: {diagnostic}"
        );
        assert!(files.contains_key("pages/other.vue"));
        if source == FIRST {
            fs::write(root.join("src/front/stamp.ts"), STAMP_TS).unwrap();
        }
    }
    // Restored: the page is the original again.
    fs::write(&first_at, FIRST).unwrap();
    assert!(incremental_compile_changed(root, None).unwrap() > 0);
    assert_eq!(generated(root), clean);

    // A changed port moves `greet` from a local function to a forwarded
    // export; the export modules are re-copied and the page follows.
    let greet_ts = "export function greet(name: string): string { return 'ts ' + name; }\n";
    let stamp_ts = STAMP_TS.replace("'ts ' + ++stamps", "'ts2 ' + ++stamps");
    fs::write(root.join("src/front/greet.ts"), greet_ts).unwrap();
    fs::write(
        root.join("src/front/ports/greet.web.at"),
        "use.web greet from \"src/front/greet.ts\"\n\
         use.web stamp, mark from \"src/front/stamp.ts\"\n",
    )
    .unwrap();
    fs::write(root.join("src/front/stamp.ts"), &stamp_ts).unwrap();
    assert!(incremental_compile_changed(root, None).unwrap() > 0);
    let changed = generated(root);
    let first = changed
        .get("pages/first.vue")
        .unwrap_or_else(|| panic!("{}", page_diagnostic(&changed)));
    assert!(
        first
            .lines()
            .any(|line| line.contains("{ greet as ace_web_")
                && line.contains("'@/ext/src/front/greet.ts'")),
        "{}",
        page_diagnostic(&changed)
    );
    assert!(!first.contains("vm "));
    assert_eq!(changed["ext/src/front/greet.ts"], greet_ts);
    assert_eq!(changed["ext/src/front/stamp.ts"], stamp_ts);
    // A clean build of the same sources is byte-identical to the incremental one.
    let fresh = tempfile::tempdir().unwrap();
    fs::copy(root.join("pac.at"), fresh.path().join("pac.at")).unwrap();
    copy_tree(&root.join("src"), &fresh.path().join("src"));
    VueProject::from_workspace_with_request(fresh.path(), &request)
        .unwrap()
        .generate()
        .unwrap();
    assert_eq!(generated(fresh.path()), changed);
}

/// Compare the actual routed files after each edit with an independent
/// clean generation. Only files still referenced by the router count.
fn check_port_edits(edits: &[(&str, Option<String>, Option<&str>)]) {
    let (workspace, request) = portal();
    let root = workspace.path();
    // Keep stamp.ts live even when first is rejected. This also checks
    // that an unrelated default declaration cannot mask its named sibling
    // and that the ext copy follows edits on the failing incremental build.
    fs::write(
        root.join("src/front/pages/other.at"),
        r#"use.web stamp from "src/front/stamp.ts"
widget Other {
    msg { Stamp }
    model { var value str = "other" }
    view { col { text .value button (onclick: .Stamp) { text "Stamp" } } }
    on { .Stamp -> { .value = stamp().wait } }
}
"#,
    )
    .unwrap();
    VueProject::from_workspace_with_request(root, &request)
        .unwrap()
        .generate()
        .unwrap();
    let baseline = generated(root);
    assert!(baseline["pages/other.vue"].contains("{ stamp as ace_web_"));
    for (path, replacement, error) in edits {
        let file = root.join("src/front").join(path);
        let saved = fs::read(&file).unwrap();
        match replacement {
            Some(source) => fs::write(&file, source).unwrap(),
            None => fs::remove_file(&file).unwrap(),
        }
        // The count covers SFC writes only. A valid edit to a TS body
        // updates its ext copy even when the SFC is byte-identical.
        let updated = incremental_compile_changed(root, None).unwrap();
        let actual = generated(root);
        assert_eq!(
            actual.get("pages/other.vue"),
            baseline.get("pages/other.vue")
        );
        if *path == "stamp.ts" {
            assert_eq!(
                actual["ext/src/front/stamp.ts"],
                replacement.as_deref().unwrap()
            );
        }
        let diagnostic = page_diagnostic(&actual);
        if let Some(reason) = error {
            assert!(updated > 0, "the router must switch to the diagnostic page");
            assert!(
                diagnostic.contains(reason),
                "{path} expected {reason}: {diagnostic}"
            );
            assert!(!actual.contains_key("pages/first.vue"));
            assert!(!diagnostic.contains("as ace_web_"));
        } else {
            assert!(diagnostic.is_empty(), "{diagnostic}");
            let page = &actual["pages/first.vue"];
            assert!(page.contains("{ stamp as ace_web_") && page.contains("{ mark as ace_web_"));
            assert!(!page.contains("vm "));
        }
        let clean = tempfile::tempdir().unwrap();
        fs::copy(root.join("pac.at"), clean.path().join("pac.at")).unwrap();
        copy_tree(&root.join("src"), &clean.path().join("src"));
        VueProject::from_workspace_with_request(clean.path(), &request)
            .unwrap()
            .generate()
            .unwrap();
        assert_eq!(
            actual,
            generated(clean.path()),
            "{path}: clean and incremental differ"
        );
        fs::write(&file, saved).unwrap();
        let restored = incremental_compile_changed(root, None).unwrap();
        if error.is_some() {
            assert!(restored > 0, "the original route must become live again");
        }
        assert_eq!(
            generated(root),
            baseline,
            "{path}: failed to recover after restoration"
        );
    }
}

#[test]
fn checked_web_ports_refuse_desktop_adapters_on_direct_and_forwarded_imports() {
    let direct = |adapter: &str| {
        let (_, widget) = FIRST.split_once('\n').unwrap();
        format!(
            "use.web greet from \"src/front/ports/{adapter}\"\n\
                 use.web stamp, mark from \"src/front/stamp.ts\"\n{widget}"
        )
    };
    let refusal = Some("desktop-only .vm.at");
    check_port_edits(&[
        ("pages/first.at", Some(direct("greet.vm.at")), refusal),
        ("pages/first.at", Some(direct("greet.Vm.AT")), refusal),
        (
            "ports/greet.web.at",
            Some(GREET_WEB.replace("src/front/stamp.ts", "src/front/ports/greet.VM.at")),
            refusal,
        ),
        ("ports/greet.web.at", None, Some("no Web source")),
        ("pages/first.at", Some(direct("greet.web.at")), None),
    ]);
}

#[test]
fn checked_web_ports_require_named_exports_and_accept_semicolon_free_modules() {
    let default_only = STAMP_TS.replace("export function mark", "export default function mark");
    let sibling =
        format!("export default function other(): string {{ return 'ignored' }}\n{STAMP_TS}");
    let asi = STAMP_TS.replace("string';\n", "string'\n");
    assert_ne!(asi, STAMP_TS);
    check_port_edits(&[
        (
            "stamp.ts",
            Some(default_only),
            Some("source.use-web.signature"),
        ),
        ("stamp.ts", Some(sibling), None),
        ("stamp.ts", Some(asi), None),
        (
            "pages/first.at",
            Some(format!(
                "use.web decoy from \"src/front/stamp.ts\"\n{FIRST}"
            )),
            Some("`decoy` is not exported"),
        ),
    ]);
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if source.is_dir() {
            copy_tree(&source, &target);
        } else {
            fs::copy(&source, target).unwrap();
        }
    }
}
