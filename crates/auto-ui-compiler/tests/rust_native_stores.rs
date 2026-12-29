use auto_host_runtime::session::CompilerSession;
use auto_ui_compiler::aura::extract_widget_from_decl;
use auto_ui_compiler::ui_gen::rust::{native_stores::NativeStores, register_store_msg_payloads};
use auto_ui_compiler::ui_gen::RustGenerator;
use auto_ui_dialect::{UiCode, UiDialect, UiParser, UiStmt};

const AUTH: &str = r#"store AuthStore {
    model { var me str = "" }
    msg { Init, Login(str) }
    on {
        .Init -> { .me = "" }
        .Login(name str) -> { .me = name }
    }
}"#;

const FEED: &str = r#"use auth_store: AuthStore
store FeedStore {
    model { var owner str = "" }
    msg { Init }
    on { .Init -> { .owner = AuthStore.me } }
}"#;

const ROOT: &str = r#"use auth_store: AuthStore
use feed_store: FeedStore
widget App {
    msg { Start }
    on { .Start -> { AuthStore.Init() } }
    view { col { text .store.owner {} Tools {} } }
}"#;

const CHILD: &str = r#"use feed_store: FeedStore
use auth_store: AuthStore
widget Tools {
    msg { Click }
    on {
        .Init -> { AuthStore.Login("first") }
        .Click -> { FeedStore.Init() }
    }
    view { text "tools" }
}"#;

fn parse(source: &str) -> UiCode {
    let session = CompilerSession::ui().with_backend("rust");
    let mut parser = UiParser::from(source).with_session(session);
    UiCode(parser.parse_domain(&UiDialect).expect("UI parse"))
}

fn front(sources: &[&str]) -> Result<Vec<(String, String)>, String> {
    RustGenerator::clear_project_caches();
    let units: Vec<_> = sources.iter().map(|s| parse(s)).collect();
    let mut stores = vec![];
    let mut widgets = vec![];
    let mut gen = RustGenerator::new();
    for unit in &units {
        for stmt in unit.domain_stmts() {
            match stmt {
                UiStmt::StoreDecl(decl) => {
                    gen.prime_store_field_types(decl);
                    stores.push(decl.clone());
                }
                UiStmt::WidgetDecl(decl) => {
                    gen.register_ac_child(decl);
                    widgets.push(extract_widget_from_decl(decl).unwrap());
                }
                _ => {}
            }
        }
    }
    register_store_msg_payloads(&stores);
    let owners = NativeStores::resolve(units.iter(), &stores, "App")?;
    let mut code = Vec::new();
    for widget in &widgets {
        owners.bind(&mut gen, widget)?;
        let source = if widget.name == "App" {
            gen.ac_linked_root(widget)?["rust"]
                .as_str()
                .unwrap()
                .to_string()
        } else {
            gen.generate_rust(widget).map_err(|e| e.to_string())?
        };
        code.push((widget.name.clone(), source));
    }
    code.sort();
    Ok(code)
}

#[test]
fn partitions_match_child_imports_by_type_before_init() {
    let output = front(&[AUTH, FEED, ROOT, CHILD]).unwrap();
    assert_eq!(output, front(&[CHILD, ROOT, FEED, AUTH]).unwrap());
    let root = &output[0].1;
    let child = &output[1].1;
    assert!(root.contains("self.feed_store.owner"));
    assert!(root.contains("tools: Tools::__native_placeholder()"));
    let attach = root
        .find("self.tools.auth_store = self.store.clone();")
        .unwrap();
    let init = root.find("self.tools.__init_after_sync()").unwrap();
    assert!(attach < init);
    assert!(root.contains("self.tools.store = self.feed_store.clone();"));
    assert!(child.contains("self.auth_store.on(AuthStoreMsg::Login("));
    assert!(child.contains("self.store.on(FeedStoreMsg::Init)"));
}

#[test]
fn transitively_imported_store_keeps_its_own_state_and_type() {
    let root = ROOT.replace("use auth_store: AuthStore\n", "");
    let code = front(&[FEED, CHILD, AUTH, &root]).unwrap();
    assert!(code[0].1.contains("pub auth_store: AuthStore"));
    assert!(code[0].1.contains("pub store: FeedStore"));
}

#[test]
fn reject_ambiguous_fields_messages_and_missing_owners() {
    let conflict = FEED.replace("owner", "me");
    assert!(front(&[&conflict, AUTH, ROOT, CHILD])
        .unwrap_err()
        .contains("unknown Store field store.owner"));
    for invalid in [
        ROOT.replace("AuthStore.Init()", "store.Init()"),
        ROOT.replace("AuthStore.Init()", "FeedStore.Login(\"wrong\")"),
    ] {
        assert!(front(&[FEED, AUTH, &invalid, CHILD])
            .unwrap_err()
            .contains("ambiguous Store call"));
    }
    let repeated = ROOT.replace("use feed_store: FeedStore", "use auth_store: AuthStore");
    assert!(front(&[AUTH, FEED, &repeated, CHILD])
        .unwrap_err()
        .contains("more than once"));
    let missing = ROOT.replace("use feed_store: FeedStore\n", "");
    assert!(front(&[AUTH, FEED, &missing, CHILD])
        .unwrap_err()
        .contains("must bind"));
}

#[test]
fn overlapping_fields_bind_to_the_declared_store() {
    let both = FEED.replace("var owner", "var me str = \"\"\n        var owner");
    let root = ROOT.replace("text .store.owner", "text .store.owner {} text .FeedStore.me");
    let code = front(&[AUTH, &both, &root, CHILD]).unwrap();
    assert!(code[0].1.contains("self.feed_store.me"));
    assert!(code[0].1.contains("self.feed_store.owner"));
    assert_eq!(code, front(&[CHILD, &root, &both, AUTH]).unwrap());
}
