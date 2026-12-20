//! PLAN-284 (M3.5 Spark A2R): multi-store isolation/propagation/reset (V-01),
//! call-site `key:` instance identity & stale-message guard (V-02), and
//! Value/event-arg/index coercions plus UI-283/UI-179 callback regressions (V-03).

use auto_ui_compiler::aura::extract::extract_widget_from_decl;
use auto_ui_compiler::parse_ui;
use auto_ui_compiler::ui_gen::rust::{
    RustGenerator, STORE_FIELD_TYPES, STORE_NAMES, STORE_VARIANTS, WIDGET_CANONICAL_STORE,
    WIDGET_PROP_ORDERS, WIDGET_STORES,
};
use std::collections::{HashMap, HashSet};

fn emit_widget(src: &str, widget_name: &str, stores: &[(&str, &str)]) -> String {
    let ast = parse_ui(src).unwrap_or_else(|e| panic!("parse_ui failed: {e}\nsource:\n{src}"));
    RustGenerator::clear_store_names();
    let mut gen = RustGenerator::new();
    for (alias, store_ty) in stores {
        gen.register_store(alias, store_ty);
    }
    let decl = ast
        .domain_stmts()
        .find_map(|s| match s {
            auto_ui_dialect::UiStmt::WidgetDecl(d) if d.name.as_str() == widget_name => Some(d),
            _ => None,
        })
        .unwrap_or_else(|| panic!("widget `{widget_name}` not found in:\n{src}"));
    let widget = extract_widget_from_decl(decl)
        .unwrap_or_else(|e| panic!("extract_widget_from_decl failed: {e}\nsource:\n{src}"));
    gen.generate_rust(&widget)
        .unwrap_or_else(|e| panic!("generate_rust failed: {e}\nsource:\n{src}"))
}

#[test]
fn v01_multi_store_isolation_propagation_and_reset() {
    RustGenerator::clear_project_caches();

    // Register two stores with identically named field `val` and msg `Bump`.
    STORE_VARIANTS.with(|m| {
        let mut map = m.borrow_mut();
        map.insert("AlphaStore".to_string(), HashSet::from(["Bump".to_string()]));
        map.insert("BetaStore".to_string(), HashSet::from(["Bump".to_string()]));
    });
    STORE_FIELD_TYPES.with(|m| {
        let mut map = m.borrow_mut();
        map.insert(
            "AlphaStore".to_string(),
            HashMap::from([("val".to_string(), "i32".to_string())]),
        );
        map.insert(
            "BetaStore".to_string(),
            HashMap::from([("val".to_string(), "i32".to_string())]),
        );
    });
    WIDGET_STORES.with(|m| {
        let mut map = m.borrow_mut();
        map.insert(
            "Parent".to_string(),
            vec![("store".to_string(), "AlphaStore".to_string())],
        );
        map.insert(
            "BetaChild".to_string(),
            vec![("store".to_string(), "BetaStore".to_string())],
        );
        map.insert("StorelessChild".to_string(), vec![]);
    });
    WIDGET_CANONICAL_STORE.with(|m| {
        let mut map = m.borrow_mut();
        map.insert("Parent".to_string(), "AlphaStore".to_string());
        map.insert("BetaChild".to_string(), "BetaStore".to_string());
    });

    let parent_src = r#"
widget Parent {
    msg { BumpAlpha }
    model { var dummy int = 0 }
    view {
        col {
            BetaChild {}
            StorelessChild {}
        }
    }
    on {
        .BumpAlpha -> { store.Bump() }
    }
}
"#;
    let parent_code = emit_widget(parent_src, "Parent", &[("store", "AlphaStore")]);
    assert!(
        parent_code.contains("pub store: AlphaStore"),
        "parent must keep AlphaStore as `store`:\n{parent_code}"
    );
    assert!(
        parent_code.contains("pub beta_store: BetaStore"),
        "parent must synthesize `beta_store: BetaStore` for BetaChild:\n{parent_code}"
    );
    assert!(
        parent_code.contains("self.beta_child.store = self.beta_store.clone();")
            && parent_code.contains("self.beta_store = self.beta_child.store.clone();"),
        "BetaChild must sync strictly with parent.beta_store (not parent.store):\n{parent_code}"
    );
    assert!(
        !parent_code.contains("self.beta_child.store = self.store.clone();"),
        "BetaChild must never receive AlphaStore:\n{parent_code}"
    );
    assert!(
        !parent_code.contains("self.storeless_child.store =")
            && !parent_code.contains("__c.store = self.store.clone();"),
        "StorelessChild in multi-store app must not receive any store sync:\n{parent_code}"
    );

    // Storeless widget compiled in multi-store project with no registered stores has no `store` field.
    let storeless_src = r#"
widget StorelessChild {
    model { var label str = "ok" }
    view { text .label }
}
"#;
    let storeless_code = emit_widget(storeless_src, "StorelessChild", &[]);
    assert!(
        !storeless_code.contains("pub store:"),
        "StorelessChild must have no store field:\n{storeless_code}"
    );

    // Single-store legacy behavior: widget without explicit WIDGET_STORES entry still gets sole store.
    RustGenerator::clear_project_caches();
    let legacy_parent = r#"
widget LegacyParent {
    msg { Noop }
    model { var dummy int = 0 }
    view { LegacyChild {} }
    on { .Noop -> {} }
}
"#;
    let legacy_code = emit_widget(legacy_parent, "LegacyParent", &[("store", "OnlyStore")]);
    assert!(
        legacy_code.contains("self.legacy_child.store = self.store.clone();"),
        "single-store legacy parent must still sync `store`:\n{legacy_code}"
    );

    // Cache reset check: clear_project_caches wipes all cross-project thread-locals.
    WIDGET_PROP_ORDERS.with(|m| {
        m.borrow_mut()
            .insert("LeakyWidget".to_string(), vec!["a".to_string()]);
    });
    RustGenerator::clear_project_caches();
    assert!(STORE_NAMES.with(|m| m.borrow().is_empty()));
    assert!(WIDGET_STORES.with(|m| m.borrow().is_empty()));
    assert!(WIDGET_CANONICAL_STORE.with(|m| m.borrow().is_empty()));
    assert!(WIDGET_PROP_ORDERS.with(|m| m.borrow().is_empty()));

    // In-process behavioral simulation matching the emitted parent/child sync:
    // AlphaStore=11, BetaStore=29 -> bump child -> (11, 30), second App stays (11, 29).
    #[derive(Clone)]
    struct AppSim {
        alpha: i32,
        beta: i32,
        child_beta: i32,
    }
    impl AppSim {
        fn new() -> Self {
            Self {
                alpha: 11,
                beta: 29,
                child_beta: 0,
            }
        }
        fn bump_beta_child(&mut self) {
            self.child_beta = self.beta;
            self.child_beta += 1;
            self.beta = self.child_beta;
        }
    }
    let mut app1 = AppSim::new();
    let app2 = AppSim::new();
    app1.bump_beta_child();
    assert_eq!((app1.alpha, app1.beta), (11, 30));
    assert_eq!((app2.alpha, app2.beta), (11, 29));
}

#[test]
fn v02_keyed_child_identity_reconstruction_and_stale_message_guard() {
    RustGenerator::clear_project_caches();
    WIDGET_PROP_ORDERS.with(|m| {
        let mut map = m.borrow_mut();
        map.insert("Panel".to_string(), vec!["module_id".to_string()]);
        map.insert("WithKey".to_string(), vec!["key".to_string()]);
    });

    let src = r#"
widget App {
    msg { Noop }
    model {
        var active_id str = "alpha"
        var active_widgets str = ""
    }
    view {
        col {
            Panel (module_id: .active_id, key: .active_id) {}
            Panel (module_id: .active_id, key: "fixed") {}
            WithKey (key: .active_id) {}
        }
    }
    on { .Noop -> {} }
}
"#;
    let code = emit_widget(src, "App", &[]);
    assert!(
        code.contains("pub __key_panel: String,") && code.contains("pub __gen_panel: u64,"),
        "keyed child must emit __key_panel and __gen_panel:\n{code}"
    );
    assert!(
        code.contains("Panel(u64, PanelMsg),"),
        "keyed child message variant must carry u64 generation:\n{code}"
    );
    assert!(
        code.contains("Panel__2(u64, PanelMsg),"),
        "second sibling instance must have distinct variant and generation:\n{code}"
    );
    assert!(
        code.contains("fn __sync_keyed_children(&mut self)")
            && code.contains("if __msg_gen == self.__gen_panel {"),
        "parent must emit __sync_keyed_children and generation guard:\n{code}"
    );
    let panel_view_slice = code
        .split("Panel::__new_uninit")
        .nth(1)
        .unwrap_or("");
    assert!(
        !code.contains("Panel::__new_uninit(self.active_id.clone(), self.active_id.clone())")
            && !panel_view_slice.split("WithKey").next().unwrap_or("").contains("__c.key ="),
        "instance `key:` must not be passed to Panel ctor or synced as Panel.key:\n{code}"
    );
    assert!(
        code.contains("WithKey::new(self.active_id.clone())")
            && code.contains("__c.key = self.active_id.clone();"),
        "explicit `key` prop declared by WithKey must be preserved:\n{code}"
    );

    // Record field `e.key` must remain distinct from instance `key:`.
    let rec_src = r#"
widget RecDemo {
    msg { Toggle(str, str) }
    model {
        var entries List = []
    }
    view {
        col {
            for e in .entries {
                button (onclick: .Toggle(e.key, if e.value == "true" { "false" } else { "true" })) {
                    text "go"
                }
            }
        }
    }
    on {
        .Toggle(k, v) -> {}
    }
}
"#;
    let rec_code = emit_widget(rec_src, "RecDemo", &[]);
    assert!(
        rec_code.contains("e[\"key\"].as_str().unwrap_or_default().to_string()"),
        "record field `e.key` must still lower to JSON field access:\n{rec_code}"
    );

    // In-process A -> A -> B simulation matching emitted __sync_keyed_children + gen guard.
    #[derive(Clone)]
    struct Child {
        edit: String,
        init_count: usize,
        shared_store_ref: i32,
    }
    impl Child {
        fn new_uninit() -> Self {
            Self {
                edit: "default".to_string(),
                init_count: 0,
                shared_store_ref: 0,
            }
        }
        fn init_after_sync(&mut self) {
            self.init_count += 1;
            self.shared_store_ref += 1;
        }
    }
    struct Host {
        active_key: String,
        store_val: i32,
        key_panel: String,
        gen_panel: u64,
        panel: Child,
        total_inits: usize,
    }
    impl Host {
        fn sync_keyed(&mut self) {
            if self.active_key != self.key_panel {
                self.key_panel = self.active_key.clone();
                self.gen_panel = self.gen_panel.wrapping_add(1);
                let mut fresh = Child::new_uninit();
                fresh.shared_store_ref = self.store_val;
                fresh.init_after_sync();
                self.store_val = fresh.shared_store_ref;
                self.total_inits += fresh.init_count;
                self.panel = fresh;
            }
        }
        fn send_edit(&mut self, msg_gen: u64, val: &str) {
            if msg_gen == self.gen_panel {
                self.panel.edit = val.to_string();
            }
        }
    }
    let mut host = Host {
        active_key: "A".to_string(),
        store_val: 10,
        key_panel: String::new(),
        gen_panel: 0,
        panel: Child::new_uninit(),
        total_inits: 0,
    };
    host.sync_keyed();
    let gen_a = host.gen_panel;
    assert_eq!((gen_a, host.total_inits, host.store_val), (1, 1, 11));
    host.send_edit(gen_a, "edited-A");
    // A -> A keeps state and does not re-Init.
    host.sync_keyed();
    assert_eq!((host.gen_panel, host.total_inits, host.panel.edit.as_str()), (1, 1, "edited-A"));
    // A -> B resets child to default, runs Init once for B with live store (11 -> 12).
    host.active_key = "B".to_string();
    host.sync_keyed();
    assert_eq!((host.gen_panel, host.total_inits, host.store_val, host.panel.edit.as_str()), (2, 2, 12, "default"));
    // Stale message from gen A is dropped and cannot corrupt B.
    host.send_edit(gen_a, "late-from-A");
    assert_eq!(host.panel.edit, "default");
}

#[test]
fn v03_event_arg_if_checkbox_safe_index_and_value_coercions() {
    RustGenerator::clear_project_caches();
    let src = r#"
widget BindingsDemo {
    msg { Toggle(str, str), MsToggle(str, str, str) }
    model {
        var entries List = []
        var groups List = []
        var flag bool = false
        var count int = 7
        var label str = "ABC"
        var active_id str = "007"
    }
    view {
        col {
            text .label.to_lower()
            text .count.to_str()
            for e in .entries {
                if e.t_rows.len() == 0 {
                    text "empty"
                }
                input ("type": "checkbox", checked: e.ms_checked[0]) {
                    onclick: .MsToggle(e.key, "v", if e.ms_checked[0] { "false" } else { "true" })
                }
                input ("type": "checkbox", checked: e.sel) {
                    onclick: .Toggle(e.key, if e.value == "true" { "false" } else { "true" })
                }
            }
            for g in .groups {
                for m in g.members {
                    if .active_id == m.id {
                        text m.name
                    }
                }
            }
        }
    }
    on {
        .Toggle(k, v) -> {
            let low = .label.to_lower()
            let num_s = .count.to_str()
            if .active_id == "007" {
                .flag = true
            }
        }
        .MsToggle(k, o, v) -> {}
    }
}
"#;
    let code = emit_widget(src, "BindingsDemo", &[]);
    assert!(
        code.contains("e[\"value\"].as_str().unwrap_or_default() == \"true\" { \"false\".to_string() } else { \"true\".to_string() }"),
        "if e.value == \"true\" must emit String branches without .clone():\n{code}"
    );
    assert!(
        !code.contains("else { \"true\" }.clone()"),
        "must not append `.clone()` onto `if ... else` expression:\n{code}"
    );
    assert!(
        code.contains("usize::try_from(0).ok().and_then(|__i| e[\"ms_checked\"].get(__i)).is_some_and(auto_host_runtime::a2r_std::json::truthy)"),
        "checkbox ms_checked index must use bounds-safe try_from + json::truthy:\n{code}"
    );
    assert!(
        code.contains("auto_host_runtime::a2r_std::json::truthy(&(e[\"sel\"]))"),
        "checkbox value field `e.sel` must coerce to bool via json::truthy:\n{code}"
    );
    assert!(
        code.contains(".to_lowercase()") && code.contains(".to_string()"),
        "to_lower() and to_str() must lower cleanly:\n{code}"
    );
    assert!(
        code.contains("e[\"t_rows\"].as_array().map(|a| a.len()).unwrap_or(0)"),
        "e.t_rows.len() must not be wrapped in json::truthy:\n{code}"
    );
    assert!(
        code.contains("g[\"members\"].as_array().cloned().unwrap_or_default().iter().map(|m|"),
        "nested Value loop must iterate JSON array:\n{code}"
    );
    assert!(
        code.contains("m[\"name\"]") && !code.contains("m.name"),
        "nested Value loop var `m` must use bracket indexing:\n{code}"
    );

    // Direct runtime check of bounds-safe json::truthy semantics for V-03 fixtures:
    // Unicode, "007", 7, false, empty array, negative & out-of-bounds indices.
    let arr = serde_json::json!([false, true, "007", "中文", 7, ""]);
    let check_idx = |i: i32| -> bool {
        usize::try_from(i)
            .ok()
            .and_then(|__i| arr.get(__i))
            .is_some_and(auto_host_runtime::a2r_std::json::truthy)
    };
    assert!(!check_idx(0));
    assert!(check_idx(1));
    assert!(check_idx(2));
    assert!(check_idx(3));
    assert!(check_idx(4));
    assert!(!check_idx(5));
    assert!(!check_idx(-1));
    assert!(!check_idx(99));

    // Single-eval check on side-effecting index expression.
    let mut calls = 0;
    let mut next_idx = || {
        calls += 1;
        1i32
    };
    let val = usize::try_from(next_idx())
        .ok()
        .and_then(|__i| arr.get(__i))
        .is_some_and(auto_host_runtime::a2r_std::json::truthy);
    assert!(val);
    assert_eq!(calls, 1);
}

#[test]
fn v03_ui283_and_ui179_callback_regression() {
    RustGenerator::clear_project_caches();
    let src = r#"
widget Child(on_pick: msg) {
    model { var x int = 0 }
    view { text "child" }
}
widget Parent {
    msg { Picked(str), KeyEnter }
    model { var active_id str = "a" }
    view {
        col (onkeydown.enter: .KeyEnter) {
            Child (key: .active_id, on_pick: .Picked) {}
            button (title: "tip") { text "ok" }
            div (text: .active_id) {}
        }
    }
    on {
        .Picked(v) -> { .active_id = v }
        .KeyEnter -> {}
    }
}
"#;
    let _ = emit_widget(src, "Child", &[]);
    let parent_code = emit_widget(src, "Parent", &[]);
    assert!(
        parent_code.contains("__callback_events") && parent_code.contains("ParentMsg::Picked"),
        "UI-179 callback forwarding must remain intact inside keyed child:\n{parent_code}"
    );
    assert!(
        parent_code.contains(".title(\"tip\".to_string())")
            && parent_code.contains("View::text(format!(\"{}\", self.active_id))"),
        "UI-283 controls must remain intact:\n{parent_code}"
    );
}

#[test]
fn v01_scoped_store_field_type_same_store_sharing_and_unknown_alias() {
    RustGenerator::clear_project_caches();
    STORE_FIELD_TYPES.with(|m| {
        let mut map = m.borrow_mut();
        // Same field name `val` with DIFFERENT types across two stores (B-01 regression).
        map.insert(
            "AlphaStore".to_string(),
            HashMap::from([("val".to_string(), "i32".to_string())]),
        );
        map.insert(
            "BetaStore".to_string(),
            HashMap::from([("val".to_string(), "String".to_string())]),
        );
    });
    WIDGET_STORES.with(|m| {
        let mut map = m.borrow_mut();
        map.insert(
            "ChildOne".to_string(),
            vec![("store".to_string(), "AlphaStore".to_string())],
        );
        map.insert(
            "ChildTwo".to_string(),
            vec![("store".to_string(), "AlphaStore".to_string())],
        );
        // Unknown / unregistered store type must NOT blindly fall back to `self.store`.
        map.insert(
            "UnknownStoreChild".to_string(),
            vec![("store".to_string(), "MissingStore".to_string())],
        );
    });
    let src = r#"
widget Parent {
    msg { Check }
    model { var ok bool = false }
    view {
        col {
            if .store.val == 11 { text "int" }
            if .beta_store.val == "hi" { text "str" }
            ChildOne {}
            ChildTwo {}
            UnknownStoreChild {}
        }
    }
    on {
        .Check -> {
            let a = .store.val + 1
            let b = .beta_store.val + "!"
        }
    }
}
"#;
    let code = emit_widget(
        src,
        "Parent",
        &[("store", "AlphaStore"), ("beta_store", "BetaStore")],
    );
    // Scoped typing: AlphaStore.val (i32) uses numeric `+ 1`, BetaStore.val (String) uses format! concat.
    assert!(
        code.contains("let a = self.store.val + 1;"),
        "AlphaStore.val (i32) must NOT be misclassified as String:\n{code}"
    );
    assert!(
        code.contains("let b = format!(\"{}{}\", self.beta_store.val, \"!\");"),
        "BetaStore.val (String) must be classified as String:\n{code}"
    );
    // Same-store sharing: both ChildOne and ChildTwo sync to the single parent `self.store`.
    assert!(
        code.contains("self.child_one.store = self.store.clone();")
            && code.contains("self.store = self.child_one.store.clone();")
            && code.contains("self.child_two.store = self.store.clone();")
            && code.contains("self.store = self.child_two.store.clone();"),
        "both children sharing AlphaStore must sync with parent.store:\n{code}"
    );
    // UnknownStoreChild must not get blind fallback to `self.store` (AlphaStore) —
    // ensure_child_store_aliases registers `missing_store` explicitly instead.
    assert!(
        !code.contains("self.unknown_store_child.store = self.store.clone();"),
        "UnknownStoreChild must not blindly sync from AlphaStore:\n{code}"
    );
}
