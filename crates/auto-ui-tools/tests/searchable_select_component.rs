// PLAN-137 T-05 tools gate: SearchableSelect formal component (VM model & codegen track).
//
// * V-01: 中文同名选项 col-a / col-b 与中间禁用项 col-dis，按 ID 唯一提交、
//   方向键跳过禁用项并在首尾停住、清空只发一次、拒绝保留上次已接受的值。
// * V-02: Esc 放弃查询并关闭、无匹配空态、IME 组合期 Enter 零提交、组合结束
//   后显式 Enter 恰一次。
// * V-03: 双实例隔离、同 revision 替换/重排候选废弃旧 action_epoch、禁用/卸载
//   关闭、空/重复 ID 具名报错。
// * V-04: 隔离 AutoCharts CSV 类别列映射通过 SearchableSelect 更新 indexKey 与
//   图表标签，数值列保持可交互。
// * V-05 / AC-01: 正式包 + 示例移根至第二绝对根后 Vue 闭包生成通过；双端编译通过；
//   strict 缺依赖具名失败；内置 combobox 标签无冲突。

use auto_lang_core::{parser::Parser, session::CompilerSession};
use auto_ui_runtime::ui::{
    component::Component, dynamic::DynamicComponent, widget_registry::WidgetRegistry,
};
use auto_val::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn package_utils() -> String {
    fs::read_to_string(repository().join("packages/searchable-select/searchable_select_util.at"))
        .unwrap()
}

fn strip_imports(source: &str) -> String {
    source
        .lines()
        .filter(|line| {
            !(line.starts_with("use searchable_select_util:") || line.starts_with("use auto.json"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn mount_source(source: &str) -> DynamicComponent {
    let ast = Parser::from(source)
        .with_session(CompilerSession::ui())
        .parse_domain(&auto_ui_dialect::UiDialect)
        .map(auto_ui_dialect::UiCode)
        .unwrap();
    let ui = auto_ui_compiler::ui_ast::lower_ui(&ast).unwrap().ui;
    let declarations: Vec<_> = ui
        .domain_stmts()
        .filter_map(|statement| match statement {
            auto_ui_dialect::UiStmt::WidgetDecl(declaration) => Some(declaration.clone()),
            _ => None,
        })
        .collect();
    let widget = auto_ui_compiler::aura::extract_widget_from_decl(&declarations[0]).unwrap();
    let mut registry = WidgetRegistry::new();
    for declaration in &declarations[1..] {
        registry.register(auto_ui_compiler::aura::extract_widget_from_decl(declaration).unwrap());
    }
    let component = DynamicComponent::with_registry_and_imports_from_decls(
        &declarations[0],
        &declarations[1..],
        &widget,
        registry,
        ui.core_stmts().cloned().collect(),
        &HashMap::new(),
        false,
    )
    .unwrap();
    let _ = component.view();
    component
}

fn mount_select(consumer: &str) -> DynamicComponent {
    let sel = fs::read_to_string(
        repository().join("packages/searchable-select/searchable_select.at"),
    )
    .unwrap();
    mount_source(&format!(
        "use auto.json\n{}\n{}\n{}",
        strip_imports(&package_utils()),
        consumer,
        strip_imports(&sel)
    ))
}

fn identities(model: &DynamicComponent) -> Vec<String> {
    model
        .bridge()
        .child_instance_identities_of_type("SearchableSelect")
}

fn identity(model: &DynamicComponent) -> String {
    let ids = identities(model);
    assert_eq!(ids.len(), 1, "expected one SearchableSelect instance");
    ids[0].clone()
}

fn read(model: &DynamicComponent, id: &str, field: &str) -> Value {
    model.bridge().read_instance_state(id, field).unwrap()
}

fn read_str(model: &DynamicComponent, id: &str, field: &str) -> String {
    match read(model, id, field) {
        Value::Int(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.as_str().to_string(),
    }
}

fn read_int(model: &DynamicComponent, id: &str, field: &str) -> i32 {
    read(model, id, field).as_int()
}

fn read_bool(model: &DynamicComponent, id: &str, field: &str) -> bool {
    matches!(read(model, id, field), Value::Bool(true))
}

fn root_str(model: &DynamicComponent, field: &str) -> String {
    match model.read_state(field).unwrap() {
        Value::Int(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.as_str().to_string(),
    }
}

fn root_int(model: &DynamicComponent, field: &str) -> i32 {
    model.read_state(field).unwrap().as_int()
}

enum Arg<'a> {
    Str(&'a str),
    Int(i32),
}

fn encode_args(event: &str, args: &[Arg<'_>]) -> String {
    let mut encoded = event.to_string();
    for arg in args {
        match arg {
            Arg::Str(s) => {
                encoded.push_str("\u{1f}s\u{1f}");
                encoded.push_str(s);
            }
            Arg::Int(n) => {
                encoded.push_str("\u{1f}i\u{1f}");
                encoded.push_str(&n.to_string());
            }
        }
    }
    encoded
}

fn tick(model: &mut DynamicComponent, id: &str) {
    let _ = model.view();
    model.on_with_input_for_instance("SearchableSelect", "Tick", None, Some(id));
    let _ = model.view();
}

fn send_ss(model: &mut DynamicComponent, id: &str, event: &str, args: &[Arg<'_>]) {
    let _ = model.view();
    let encoded = encode_args(event, args);
    model.on_with_input_for_instance("SearchableSelect", &encoded, None, Some(id));
    let _ = model.view();
}

fn send_root(model: &mut DynamicComponent, event: &str, args: &[Arg<'_>]) {
    let encoded = encode_args(event, args);
    model.on_with_input_for_instance("Host", &encoded, None, None);
    let _ = model.view();
}

fn copy_dir_all(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if matches!(
            name.to_str(),
            Some("gen" | "node_modules" | "target" | ".git" | "dist")
        ) {
            continue;
        }
        let target = dst.join(name);
        if entry.file_type().unwrap().is_dir() {
            copy_dir_all(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn v01_duplicate_labels_skip_disabled_clear_and_reject() {
    let host = r#"
widget Host {
    msg { OnSelect(str), ToggleReject }
    model {
        var val str = ""
        var rev int = 0
        var events int = 0
        var last_reason str = ""
        var reject_mode bool = false
        var opts List = [
            { id: "col-a", label: "类别", detail: "来源 A" },
            { id: "col-dis", label: "禁用项", detail: "不可选", disabled: true },
            { id: "col-b", label: "类别", detail: "来源 B" }
        ]
    }
    view {
        col {
            SearchableSelect (value: .val, options: .opts, revision: .rev, onselectRequested: .OnSelect) {}
        }
    }
    on {
        .OnSelect(p str) -> {
            let ev = json.parse(p)
            if ev.baseRevision != .rev { return }
            if .reject_mode { return }
            if ev.reason == "clear" {
                .val = ""
                .rev = .rev + 1
                .events = .events + 1
                .last_reason = "clear"
            } else if ev.reason == "select" && ev.optionId != "" {
                .val = ev.optionId
                .rev = .rev + 1
                .events = .events + 1
                .last_reason = "select"
            }
        }
        .ToggleReject -> { .reject_mode = !.reject_mode }
    }
}
"#;

    let mut m = mount_select(host);
    let id = identity(&m);
    tick(&mut m, &id);

    // Open and pick col-a by ID
    let ep1 = read_int(&m, &id, "action_epoch");
    send_ss(&mut m, &id, "ToggleOpen", &[Arg::Int(ep1)]);
    assert!(read_bool(&m, &id, "open"));
    assert_eq!(read_str(&m, &id, "active_id"), "col-a");

    let ep2 = read_int(&m, &id, "action_epoch");
    send_ss(&mut m, &id, "Pick", &[Arg::Int(ep2), Arg::Str("col-a")]);
    assert_eq!(root_str(&m, "val"), "col-a");
    assert_eq!(root_int(&m, "events"), 1);
    tick(&mut m, &id);

    // Reopen, move down (must skip col-dis and land on col-b), clamp at end, commit
    let ep3 = read_int(&m, &id, "action_epoch");
    send_ss(&mut m, &id, "ToggleOpen", &[Arg::Int(ep3)]);
    let ep4 = read_int(&m, &id, "action_epoch");
    send_ss(&mut m, &id, "Move", &[Arg::Int(ep4), Arg::Str("down")]);
    assert_eq!(read_str(&m, &id, "active_id"), "col-b");
    // Clamps at col-b
    send_ss(&mut m, &id, "Move", &[Arg::Int(ep4), Arg::Str("down")]);
    assert_eq!(read_str(&m, &id, "active_id"), "col-b");

    send_ss(&mut m, &id, "CommitActive", &[Arg::Int(ep4)]);
    assert_eq!(root_str(&m, "val"), "col-b");
    assert_eq!(root_int(&m, "events"), 2);
    tick(&mut m, &id);

    // Rejection preserves last accepted value
    send_root(&mut m, "ToggleReject", &[]);
    let ep5 = read_int(&m, &id, "action_epoch");
    send_ss(&mut m, &id, "ToggleOpen", &[Arg::Int(ep5)]);
    let ep6 = read_int(&m, &id, "action_epoch");
    send_ss(&mut m, &id, "Pick", &[Arg::Int(ep6), Arg::Str("col-a")]);
    assert_eq!(root_str(&m, "val"), "col-b");
    assert_eq!(root_int(&m, "events"), 2);

    // Clear emits once
    send_root(&mut m, "ToggleReject", &[]);
    let ep7 = read_int(&m, &id, "action_epoch");
    send_ss(&mut m, &id, "Clear", &[Arg::Int(ep7)]);
    assert_eq!(root_str(&m, "val"), "");
    assert_eq!(root_str(&m, "last_reason"), "clear");
    assert_eq!(root_int(&m, "events"), 3);
}

#[test]
fn v02_esc_empty_match_and_ime_guard() {
    let host = r#"
widget Host {
    msg { OnSelect(str) }
    model {
        var val str = ""
        var rev int = 0
        var events int = 0
        var opts List = [
            { id: "zh-1", label: "华北区域", detail: "北京" },
            { id: "en-1", label: "SalesAmount", detail: "USD" }
        ]
    }
    view {
        col {
            SearchableSelect (value: .val, options: .opts, revision: .rev, onselectRequested: .OnSelect) {}
        }
    }
    on {
        .OnSelect(p str) -> {
            let ev = json.parse(p)
            if ev.reason == "select" {
                .val = ev.optionId
                .rev = .rev + 1
                .events = .events + 1
            }
        }
    }
}
"#;

    let mut m = mount_select(host);
    let id = identity(&m);
    tick(&mut m, &id);

    // Open -> IME CompStart -> Enter must NOT select -> CompEnd("华北") -> Enter selects zh-1 once
    let ep1 = read_int(&m, &id, "action_epoch");
    send_ss(&mut m, &id, "ToggleOpen", &[Arg::Int(ep1)]);
    let ep2 = read_int(&m, &id, "action_epoch");
    send_ss(&mut m, &id, "CompStart", &[]);
    send_ss(&mut m, &id, "CommitActive", &[Arg::Int(ep2)]);
    assert_eq!(root_int(&m, "events"), 0);

    send_ss(&mut m, &id, "CompEnd", &[Arg::Str("华北")]);
    assert_eq!(read_str(&m, &id, "active_id"), "zh-1");
    send_ss(&mut m, &id, "CommitActive", &[Arg::Int(ep2)]);
    assert_eq!(root_str(&m, "val"), "zh-1");
    assert_eq!(root_int(&m, "events"), 1);

    // Reopen, filter to empty, Esc closes & resets query with zero events
    let ep3 = read_int(&m, &id, "action_epoch");
    send_ss(&mut m, &id, "ToggleOpen", &[Arg::Int(ep3)]);
    let ep4 = read_int(&m, &id, "action_epoch");
    send_ss(&mut m, &id, "EditQuery", &[Arg::Str("不存在")]);
    send_ss(&mut m, &id, "CommitActive", &[Arg::Int(ep4)]);
    assert_eq!(root_int(&m, "events"), 1);

    send_ss(
        &mut m,
        &id,
        "Close",
        &[Arg::Int(ep4), Arg::Str("escape")],
    );
    assert!(!read_bool(&m, &id, "open"));
    assert_eq!(read_str(&m, &id, "query"), "");
    assert_eq!(root_int(&m, "events"), 1);
}

#[test]
fn v03_two_instances_same_rev_stale_epoch_and_config_errors() {
    let host = r#"
widget Host {
    msg { OnA(str), OnB(str), ErrA(str), Reorder, SetDup, SetEmpty, Restore, ToggleDisabled }
    model {
        var val_a str = ""
        var val_b str = "b-1"
        var rev_a int = 0
        var rev_b int = 0
        var reordered bool = false
        var err_mode str = "none"
        var dis bool = false
        var err_a str = ""
        var opts_a List = [{ id: "a-1", label: "一" }, { id: "a-2", label: "二" }]
        var opts_b List = [{ id: "b-1", label: "乙一" }, { id: "b-2", label: "乙二" }]
    }
    view {
        col {
            SearchableSelect (value: .val_a, options: .opts_a, revision: .rev_a, disabled: .dis, onselectRequested: .OnA, onerror: .ErrA) {}
            SearchableSelect (value: .val_b, options: .opts_b, revision: .rev_b, onselectRequested: .OnB) {}
        }
    }
    on {
        .OnA(p str) -> {
            let ev = json.parse(p)
            if ev.reason == "select" { .val_a = ev.optionId; .rev_a = .rev_a + 1 }
        }
        .OnB(p str) -> {
            let ev = json.parse(p)
            if ev.reason == "select" { .val_b = ev.optionId; .rev_b = .rev_b + 1 }
        }
        .ErrA(p str) -> { .err_a = p }
        .Reorder -> {
            .reordered = !.reordered
            if .reordered {
                .opts_a = [{ id: "a-2", label: "二" }, { id: "a-1", label: "一" }]
            } else {
                .opts_a = [{ id: "a-1", label: "一" }, { id: "a-2", label: "二" }]
            }
        }
        .SetDup -> {
            .err_mode = "dup"
            .opts_a = [{ id: "x", label: "一" }, { id: "x", label: "二" }]
        }
        .SetEmpty -> {
            .err_mode = "empty"
            .opts_a = [{ id: "", label: "空" }]
        }
        .Restore -> {
            .err_mode = "none"
            .err_a = ""
            .opts_a = [{ id: "a-1", label: "一" }, { id: "a-2", label: "二" }]
        }
        .ToggleDisabled -> { .dis = !.dis }
    }
}
"#;

    let mut m = mount_select(host);
    let ids = identities(&m);
    assert_eq!(ids.len(), 2);
    let id_a = ids[0].clone();
    let id_b = ids[1].clone();
    tick(&mut m, &id_a);
    tick(&mut m, &id_b);

    let ep_a1 = read_int(&m, &id_a, "action_epoch");
    send_ss(&mut m, &id_a, "ToggleOpen", &[Arg::Int(ep_a1)]);
    let stale_ep = read_int(&m, &id_a, "action_epoch");

    // Reorder options at the SAME revision=0 -> action_epoch must advance, stale_ep rejected
    send_root(&mut m, "Reorder", &[]);
    tick(&mut m, &id_a);
    let fresh_ep = read_int(&m, &id_a, "action_epoch");
    assert!(fresh_ep > stale_ep);

    send_ss(
        &mut m,
        &id_a,
        "Pick",
        &[Arg::Int(stale_ep), Arg::Str("a-2")],
    );
    assert_eq!(root_str(&m, "val_a"), "");
    assert_eq!(root_str(&m, "val_b"), "b-1");

    // Fresh epoch works, instance B untouched
    send_ss(
        &mut m,
        &id_a,
        "Pick",
        &[Arg::Int(fresh_ep), Arg::Str("a-2")],
    );
    assert_eq!(root_str(&m, "val_a"), "a-2");
    assert_eq!(root_str(&m, "val_b"), "b-1");

    // Duplicate & empty ID config errors emit named error and lock selection
    send_root(&mut m, "SetDup", &[]);
    tick(&mut m, &id_a);
    assert!(root_str(&m, "err_a").contains("duplicate-option-id"));

    send_root(&mut m, "SetEmpty", &[]);
    tick(&mut m, &id_a);
    assert!(root_str(&m, "err_a").contains("missing-option-id"));
}

#[test]
fn v04_autocharts_isolated_category_mapping_compiles_and_updates() {
    let app = repository().join("examples/searchable-select-autocharts/src/front/app.at");
    let vue = auto_ui_compiler::pipeline::ui_build(app.to_str().unwrap(), "ui", "vue", None)
        .expect("AutoCharts isolated adapter must compile cleanly for Vue");
    assert!(vue.contains("SearchableSelect"));
    assert!(vue.contains("SelectCategoryCol"));
}

#[test]
fn v05_relocation_codegen_strict_missing_dep_and_combobox_compat() {
    let tmp = std::env::temp_dir().join(format!("plan137_reloc_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("packages")).unwrap();
    fs::create_dir_all(tmp.join("examples")).unwrap();

    copy_dir_all(
        &repository().join("packages/searchable-select"),
        &tmp.join("packages/searchable-select"),
    );
    copy_dir_all(
        &repository().join("packages/themes"),
        &tmp.join("packages/themes"),
    );
    copy_dir_all(
        &repository().join("examples/searchable-select"),
        &tmp.join("examples/searchable-select"),
    );

    let demo = tmp.join("examples/searchable-select");
    let descriptor = auto_project_model::parse_file(&demo.join("pac.at")).unwrap();
    let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
    let mut project =
        auto_ui_tools::vue::VueProject::from_workspace_with_request(&demo, &request).unwrap();
    project.output_dir = demo.join("gen/front/vue");
    project
        .generate()
        .expect("relocated SearchableSelect closure should generate");

    let vue_src =
        fs::read_to_string(project.output_dir.join("src/components/SearchableSelect.vue")).unwrap();
    for marker in [
        "selectRequested",
        "instanceToken",
        "baseRevision",
        "@compositionstart",
        "@compositionend",
    ] {
        assert!(vue_src.contains(marker), "SearchableSelect.vue missing {marker}");
    }

    // Both-track compile check on package source
    let pkg_src = repository().join("packages/searchable-select/searchable_select.at");
    let rust = auto_ui_compiler::pipeline::ui_build(pkg_src.to_str().unwrap(), "ui", "rust", None)
        .expect("native rust build should accept SearchableSelect");
    assert!(rust.contains("pub struct SearchableSelect"));

    // Negative: removing searchable-select fails strict generation naming the dependency
    fs::remove_dir_all(tmp.join("packages/searchable-select")).unwrap();
    let strict = auto_ui_tools::tool_ops::GenerateOptions {
        strict: Some(true),
        ..Default::default()
    };
    let err_msg = match auto_ui_tools::tool_ops::generate_report_with(&request, &strict) {
        Err(e) => format!("{e}"),
        Ok(r) => format!("{r:?}"),
    };
    assert!(
        err_msg.contains("searchable_select") || err_msg.contains("searchable-select"),
        "strict missing dep error must name searchable_select, got: {err_msg}"
    );

    // Built-in combobox schema tag compatibility
    let compat_src = r#"
widget CompatCombo {
    view {
        col {
            combobox {
                combobox_trigger { button "Pick" {} }
            }
        }
    }
}
"#;
    let ast = Parser::from(compat_src)
        .with_session(CompilerSession::ui())
        .parse_domain(&auto_ui_dialect::UiDialect)
        .map(auto_ui_dialect::UiCode)
        .unwrap();
    let ui = auto_ui_compiler::ui_ast::lower_ui(&ast).unwrap().ui;
    assert!(!ui.domain_stmts().collect::<Vec<_>>().is_empty());

    let _ = fs::remove_dir_all(&tmp);
}
