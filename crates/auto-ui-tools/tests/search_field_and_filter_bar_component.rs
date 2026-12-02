// PLAN-129 T-05 tools gate: SearchField / FilterBar formal component (VM model track).
//
// * V-01 live/submit 对照、两输入同名、组合输入桥、清空/重置：live 每次有效 UI 变更
//   至多一条、同值/重复 input 零新增；submit 仅 Enter/按钮提交；清空立即提交空文本
//   且 FilterBar 保留其他筛选；reset 清空全部；相同 revision 内容变化废弃旧动作。
// * V-02 显式模式先打草稿再切筛选：FilterBar 筛选请求携带已确认文本并保留未提交草稿，
//   调用方普通筛选/结果回传不冲掉草稿；换 scope/外部替换 value 重基线；具名配置错误。
// * V-03 原生输入法适配桥：验证 Preedit 与 Commit 在既有输入桥映射为不同事件，组合
//   未完成零提前提交，Commit 结束后 live 恰一条、submit 仅更新草稿。
// * AC-01 / V-04 移根导入：示例 + 包复制到第二绝对根后 Vue 闭包可生成；双端生成均通过
//   （含迁移后的 027-file-manager 与 asset-browser）；缺依赖在 strict 下具名失败。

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
    fs::read_to_string(repository().join("packages/search-filter/search_filter_util.at")).unwrap()
}

fn strip_imports(source: &str) -> String {
    source
        .lines()
        .filter(|line| {
            !(line.starts_with("use search_filter_util:") || line.starts_with("use auto.json"))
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

fn mount_bar(consumer: &str) -> DynamicComponent {
    let field =
        fs::read_to_string(repository().join("packages/search-filter/search_field.at")).unwrap();
    let bar =
        fs::read_to_string(repository().join("packages/search-filter/filter_bar.at")).unwrap();
    mount_source(&format!(
        "{}\n{}\n{}\n{}",
        package_utils(),
        consumer,
        strip_imports(&field),
        strip_imports(&bar)
    ))
}

fn identity(model: &DynamicComponent, kind: &str) -> String {
    let bridge = model.bridge();
    let instances = bridge.child_instance_identities_of_type(kind);
    assert_eq!(instances.len(), 1, "expected one {kind} instance");
    instances[0].clone()
}

fn read(model: &DynamicComponent, kind: &str, field: &str) -> Value {
    model
        .bridge()
        .read_instance_state(&identity(model, kind), field)
        .unwrap()
}

fn read_root(model: &DynamicComponent, field: &str) -> Value {
    model.read_state(field).unwrap()
}

fn text(model: &DynamicComponent, kind: &str, field: &str) -> String {
    match read(model, kind, field) {
        Value::Int(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        other => other.as_str().to_string(),
    }
}

fn root_int(model: &DynamicComponent, field: &str) -> i32 {
    read_root(model, field).as_int()
}

/// 与真实帧循环同序：先重建视图把根状态重新播种为子组件 props，再派发。
fn tick(model: &mut DynamicComponent, kind: &str) {
    let id = identity(model, kind);
    let _ = model.view();
    model.on_with_input_for_instance(kind, "Tick", None, Some(&id));
}

enum Arg<'a> {
    Str(&'a str),
    Int(i32),
}

fn send_args(model: &mut DynamicComponent, kind: &str, event: &str, args: &[Arg<'_>]) {
    let id = identity(model, kind);
    let _ = model.view();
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
    model.on_with_input_for_instance(kind, &encoded, None, Some(&id));
}

fn epoch(model: &DynamicComponent, kind: &str) -> i32 {
    read(model, kind, "action_epoch").as_int()
}

fn payload(model: &DynamicComponent, field: &str) -> serde_json::Value {
    let raw = read_root(model, field);
    assert_ne!(raw.as_str(), "", "no {field} payload was emitted");
    serde_json::from_str(raw.as_str()).unwrap()
}

fn json_value(json: serde_json::Value) -> Value {
    match json {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Bool(b),
        serde_json::Value::Number(n) if n.is_i64() => Value::Int(n.as_i64().unwrap() as i32),
        serde_json::Value::Number(n) => Value::Float(n.as_f64().unwrap()),
        serde_json::Value::String(s) => Value::str(s),
        serde_json::Value::Array(items) => Value::Array(auto_val::Array {
            values: items.into_iter().map(json_value).collect(),
        }),
        serde_json::Value::Object(map) => {
            let mut obj = auto_val::Obj::new();
            for (key, value) in map {
                obj.set(key, json_value(value));
            }
            Value::obj(obj)
        }
    }
}

/// Recording-only consumer (mirrors DatePicker tools gate): captures every emitted
/// payload and count without auto-applying, so tests explicitly control acceptance,
/// rejection, async writeback timing and stale-action verification.
fn consumer() -> String {
    r#"
widget App {
    msg { Query(str), Criteria(str), ErrSink(str) }
    model {
        var live_text str = ""
        var live_mode str = "live"
        var live_rev int = 0
        var live_scope str = "dir-a"
        var live_disabled bool = false
        var live_events int = 0
        var live_last str = ""
        var bar_text str = ""
        var bar_mode str = "submit"
        var bar_filters str = "{}"
        var bar_rev int = 0
        var bar_scope str = "bar-a"
        var bar_status str = "ready"
        var bar_disabled bool = false
        var bar_events int = 0
        var bar_last str = ""
        var errors int = 0
        var last_error str = ""
        var groups List = [
            {id: "kind", label: "类型", options: [
                {id: "image", label: "图片", disabled: false},
                {id: "file", label: "文件", disabled: false},
                {id: "video", label: "视频", disabled: true}
            ]},
            {id: "source", label: "来源", options: [
                {id: "local", label: "本地", disabled: false},
                {id: "remote", label: "远端", disabled: false}
            ]}
        ]
    }
    view {
        col {
            SearchField (value: .live_text, mode: .live_mode, scopeId: .live_scope,
                revision: .live_rev, disabled: .live_disabled,
                onqueryRequested: .Query, onerror: .ErrSink) {}
            FilterBar (value: .bar_text, mode: .bar_mode, scopeId: .bar_scope,
                revision: .bar_rev, disabled: .bar_disabled, status: .bar_status,
                groups: .groups, filters: .bar_filters,
                oncriteriaRequested: .Criteria, onerror: .ErrSink) {}
        }
    }
    on {
        .Query(payload) -> { .live_last = payload; .live_events = .live_events + 1 }
        .Criteria(payload) -> { .bar_last = payload; .bar_events = .bar_events + 1 }
        .ErrSink(payload) -> { .last_error = payload; .errors = .errors + 1 }
    }
}
"#
    .to_string()
}

fn apply(model: &mut DynamicComponent, field: &str, value: &str, revision: &str) {
    model.write_state(field, Value::str(value)).unwrap();
    let current = read_root(model, revision).as_int();
    model
        .write_state(revision, Value::Int(current + 1))
        .unwrap();
}

// ── V-01：SearchField live ─────────────────────────────────────────────────

#[test]
fn live_search_requests_once_per_effective_change_and_dedups_same_text() {
    let mut model = mount_bar(&consumer());
    tick(&mut model, "SearchField");
    assert_eq!(text(&model, "SearchField", "draft"), "");

    // One effective UI change -> exactly one request.
    send_args(&mut model, "SearchField", "Edit", &[Arg::Str("rep")]);
    assert_eq!(root_int(&model, "live_events"), 1);
    let first = payload(&model, "live_last");
    assert_eq!(first["text"], "rep");
    assert_eq!(first["reason"], "input");
    assert_eq!(first["scopeId"], "dir-a");
    assert_eq!(first["baseRevision"], 0);
    assert_eq!(first["seq"], 1);
    let token = first["instanceToken"].as_str().unwrap().to_string();
    assert!(!token.is_empty());

    // Repeated input/change with the same text -> zero new requests.
    send_args(&mut model, "SearchField", "Edit", &[Arg::Str("rep")]);
    tick(&mut model, "SearchField");
    assert_eq!(root_int(&model, "live_events"), 1, "duplicate input must not emit");

    // While query #1 is in-flight, user keeps typing -> app accepts #1 and bumps rev;
    // the fresh draft survives and triggers query #2 with stable instanceToken.
    apply(&mut model, "live_text", "rep", "live_rev");
    send_args(&mut model, "SearchField", "Edit", &[Arg::Str("repo")]);
    assert_eq!(root_int(&model, "live_events"), 2);
    let second = payload(&model, "live_last");
    assert_eq!(second["text"], "repo");
    assert_eq!(second["baseRevision"], 1);
    assert_eq!(second["instanceToken"], token);
    assert_eq!(text(&model, "SearchField", "draft"), "repo");

    // App applies #2.
    apply(&mut model, "live_text", "repo", "live_rev");
    tick(&mut model, "SearchField");
    assert_eq!(root_int(&model, "live_events"), 2);

    // Clear: immediately one request with empty text, reason=clear.
    let ep = epoch(&model, "SearchField");
    send_args(&mut model, "SearchField", "Clear", &[Arg::Int(ep)]);
    assert_eq!(text(&model, "SearchField", "draft"), "");
    assert_eq!(root_int(&model, "live_events"), 3);
    let cleared = payload(&model, "live_last");
    assert_eq!(cleared["text"], "");
    assert_eq!(cleared["reason"], "clear");
    assert_eq!(cleared["seq"], 3);
    assert_eq!(cleared["instanceToken"], token);

    // App applies empty text; clearing again when already empty -> zero new requests.
    apply(&mut model, "live_text", "", "live_rev");
    tick(&mut model, "SearchField");
    let ep2 = epoch(&model, "SearchField");
    send_args(&mut model, "SearchField", "Clear", &[Arg::Int(ep2)]);
    assert_eq!(root_int(&model, "live_events"), 3, "clear on empty value must stay silent");
}

// ── V-01：SearchField submit / disabled / stale action ─────────────────────

#[test]
fn submit_search_waits_for_submit_blocks_disabled_and_discards_stale_action() {
    let mut model = mount_bar(&consumer());
    model
        .write_state("live_mode", Value::str("submit"))
        .unwrap();
    tick(&mut model, "SearchField");

    // Typing only drafts in submit mode.
    send_args(&mut model, "SearchField", "Edit", &[Arg::Str("lake")]);
    tick(&mut model, "SearchField");
    assert_eq!(root_int(&model, "live_events"), 0, "submit mode must not emit on input");
    assert_eq!(text(&model, "SearchField", "draft"), "lake");

    // Enter & button share Submit(epoch); submits once.
    let ep = epoch(&model, "SearchField");
    send_args(&mut model, "SearchField", "Submit", &[Arg::Int(ep)]);
    assert_eq!(root_int(&model, "live_events"), 1);
    let first = payload(&model, "live_last");
    assert_eq!(first["text"], "lake");
    assert_eq!(first["reason"], "submit");

    // Repeated submit of the same held value stays silent.
    apply(&mut model, "live_text", "lake", "live_rev");
    tick(&mut model, "SearchField");
    let ep_after = epoch(&model, "SearchField");
    send_args(&mut model, "SearchField", "Submit", &[Arg::Int(ep_after)]);
    assert_eq!(root_int(&model, "live_events"), 1, "same-value submit must stay silent");

    // Same-revision content change invalidates a stale action epoch.
    send_args(&mut model, "SearchField", "Edit", &[Arg::Str("river")]);
    let stale_ep = epoch(&model, "SearchField");
    // Caller changes value WITHOUT incrementing revision!
    model.write_state("live_text", Value::str("other")).unwrap();
    tick(&mut model, "SearchField");
    assert_ne!(epoch(&model, "SearchField"), stale_ep, "same-revision content change must bump epoch");
    send_args(&mut model, "SearchField", "Edit", &[Arg::Str("fresh")]);
    send_args(&mut model, "SearchField", "Submit", &[Arg::Int(stale_ep)]);
    assert_eq!(root_int(&model, "live_events"), 1, "stale action epoch must be discarded");

    // Disabled blocks input, submit and clear.
    model.write_state("live_disabled", Value::Bool(true)).unwrap();
    tick(&mut model, "SearchField");
    let dis_ep = epoch(&model, "SearchField");
    send_args(&mut model, "SearchField", "Edit", &[Arg::Str("blocked")]);
    send_args(&mut model, "SearchField", "Submit", &[Arg::Int(dis_ep)]);
    send_args(&mut model, "SearchField", "Clear", &[Arg::Int(dis_ep)]);
    assert_eq!(root_int(&model, "live_events"), 1, "disabled field must stay silent");
    assert_eq!(text(&model, "SearchField", "draft"), "fresh", "disabled field must ignore edits");
}

// ── V-01：External replacement & scope change ──────────────────────────────

#[test]
fn external_update_and_scope_change_rebaseline_without_replaying_pending() {
    let mut model = mount_bar(&consumer());
    tick(&mut model, "SearchField");

    // Emit pending request #1 ("pending"), app does NOT accept it.
    send_args(&mut model, "SearchField", "Edit", &[Arg::Str("pending")]);
    assert_eq!(root_int(&model, "live_events"), 1);
    assert_eq!(text(&model, "SearchField", "awaiting"), "true");

    // App rejects by replacing value externally and bumping revision.
    apply(&mut model, "live_text", "other", "live_rev");
    tick(&mut model, "SearchField");
    assert_eq!(text(&model, "SearchField", "draft"), "other", "external value replaces pending draft");
    assert_eq!(root_int(&model, "live_events"), 1, "rejected pending request must not replay");

    // Scope change rebaselines and carries the new scopeId on the next request.
    model.write_state("live_scope", Value::str("dir-b")).unwrap();
    model.write_state("live_text", Value::str("")).unwrap();
    let rev = root_int(&model, "live_rev");
    model.write_state("live_rev", Value::Int(rev + 1)).unwrap();
    tick(&mut model, "SearchField");
    assert_eq!(text(&model, "SearchField", "draft"), "", "scope change rebaselines draft");
    send_args(&mut model, "SearchField", "Edit", &[Arg::Str("in-b")]);
    assert_eq!(root_int(&model, "live_events"), 2);
    let scoped = payload(&model, "live_last");
    assert_eq!(scoped["scopeId"], "dir-b");
    assert_eq!(scoped["baseRevision"], rev + 1);
}

// ── V-01 / V-02：FilterBar draft preservation, full filters map, clear/reset ─

#[test]
fn filter_bar_preserves_uncommitted_draft_on_filter_and_writeback_and_emits_full_map() {
    let mut model = mount_bar(&consumer());
    tick(&mut model, "FilterBar");
    assert_eq!(text(&model, "FilterBar", "draft"), "");
    assert_eq!(text(&model, "FilterBar", "config_code"), "");

    // Typing only drafts in submit mode.
    send_args(&mut model, "FilterBar", "Edit", &[Arg::Str("lake")]);
    tick(&mut model, "FilterBar");
    assert_eq!(root_int(&model, "bar_events"), 0);
    assert_eq!(text(&model, "FilterBar", "draft"), "lake");

    // Submit commits "lake" with empty filters map {}.
    let ep = epoch(&model, "FilterBar");
    send_args(&mut model, "FilterBar", "Submit", &[Arg::Int(ep)]);
    assert_eq!(root_int(&model, "bar_events"), 1);
    let first = payload(&model, "bar_last");
    assert_eq!(first["text"], "lake");
    assert_eq!(first["reason"], "submit");
    assert_eq!(first["filters"], serde_json::json!({}));
    apply(&mut model, "bar_text", "lake", "bar_rev");
    tick(&mut model, "FilterBar");

    // User drafts "moun" WITHOUT submitting, then picks kind=image:
    // request carries CONFIRMED text "lake", and uncommitted draft "moun" survives!
    send_args(&mut model, "FilterBar", "Edit", &[Arg::Str("moun")]);
    let ep2 = epoch(&model, "FilterBar");
    send_args(
        &mut model,
        "FilterBar",
        "Pick",
        &[Arg::Int(ep2), Arg::Str("kind"), Arg::Str("image")],
    );
    assert_eq!(root_int(&model, "bar_events"), 2);
    let second = payload(&model, "bar_last");
    assert_eq!(second["text"], "lake", "filter change must use confirmed text");
    assert_eq!(second["reason"], "filter");
    assert_eq!(second["filters"], serde_json::json!({"kind": "image"}));
    assert_eq!(text(&model, "FilterBar", "draft"), "moun", "uncommitted draft must survive filter click");

    // Caller ordinary filter & revision writeback MUST NOT clobber draft "moun"!
    apply(&mut model, "bar_filters", r#"{"kind":"image"}"#, "bar_rev");
    tick(&mut model, "FilterBar");
    assert_eq!(text(&model, "FilterBar", "draft"), "moun", "ordinary filter writeback must preserve draft");

    // Even a subsequent ordinary result-revision bump while idle MUST NOT clobber draft "moun"!
    let rev_now = root_int(&model, "bar_rev");
    model.write_state("bar_rev", Value::Int(rev_now + 1)).unwrap();
    tick(&mut model, "FilterBar");
    assert_eq!(text(&model, "FilterBar", "draft"), "moun", "ordinary result writeback must preserve draft");

    // Picking disabled option ("video") or already-selected option ("image") emits zero requests.
    let ep3 = epoch(&model, "FilterBar");
    send_args(
        &mut model,
        "FilterBar",
        "Pick",
        &[Arg::Int(ep3), Arg::Str("kind"), Arg::Str("video")],
    );
    send_args(
        &mut model,
        "FilterBar",
        "Pick",
        &[Arg::Int(ep3), Arg::Str("kind"), Arg::Str("image")],
    );
    assert_eq!(root_int(&model, "bar_events"), 2, "disabled or same option must stay silent");

    // Second filter group emits the FULL filters map.
    send_args(
        &mut model,
        "FilterBar",
        "Pick",
        &[Arg::Int(ep3), Arg::Str("source"), Arg::Str("remote")],
    );
    assert_eq!(root_int(&model, "bar_events"), 3);
    let third = payload(&model, "bar_last");
    assert_eq!(
        third["filters"],
        serde_json::json!({"kind": "image", "source": "remote"})
    );
    apply(
        &mut model,
        "bar_filters",
        r#"{"kind":"image","source":"remote"}"#,
        "bar_rev",
    );
    tick(&mut model, "FilterBar");

    // Same-revision filter change invalidates stale Pick epoch.
    let stale_pick_ep = epoch(&model, "FilterBar");
    model
        .write_state("bar_filters", Value::str(r#"{"source":"remote"}"#))
        .unwrap();
    tick(&mut model, "FilterBar");
    send_args(
        &mut model,
        "FilterBar",
        "Pick",
        &[Arg::Int(stale_pick_ep), Arg::Str("kind"), Arg::Str("file")],
    );
    assert_eq!(root_int(&model, "bar_events"), 3, "stale filter epoch must be discarded");

    // "All" ("") removes only that group, keeping other groups.
    let ep4 = epoch(&model, "FilterBar");
    send_args(
        &mut model,
        "FilterBar",
        "Pick",
        &[Arg::Int(ep4), Arg::Str("kind"), Arg::Str("file")],
    );
    apply(
        &mut model,
        "bar_filters",
        r#"{"kind":"file","source":"remote"}"#,
        "bar_rev",
    );
    tick(&mut model, "FilterBar");
    let ep5 = epoch(&model, "FilterBar");
    send_args(
        &mut model,
        "FilterBar",
        "Pick",
        &[Arg::Int(ep5), Arg::Str("kind"), Arg::Str("")],
    );
    let cleared_group = payload(&model, "bar_last");
    assert_eq!(cleared_group["filters"], serde_json::json!({"source": "remote"}));
    apply(&mut model, "bar_filters", r#"{"source":"remote"}"#, "bar_rev");
    tick(&mut model, "FilterBar");

    // Clear: empties text immediately, KEEPS other filters, reason=clear.
    let ep6 = epoch(&model, "FilterBar");
    send_args(&mut model, "FilterBar", "Clear", &[Arg::Int(ep6)]);
    let cleared_text = payload(&model, "bar_last");
    assert_eq!(cleared_text["text"], "");
    assert_eq!(cleared_text["reason"], "clear");
    assert_eq!(cleared_text["filters"], serde_json::json!({"source": "remote"}));
    assert_eq!(text(&model, "FilterBar", "draft"), "");

    // Reset: clears both text and all filters in one request, reason=reset.
    apply(&mut model, "bar_text", "", "bar_rev");
    tick(&mut model, "FilterBar");
    let ep7 = epoch(&model, "FilterBar");
    send_args(&mut model, "FilterBar", "Reset", &[Arg::Int(ep7)]);
    let reset = payload(&model, "bar_last");
    assert_eq!(reset["text"], "");
    assert_eq!(reset["reason"], "reset");
    assert_eq!(reset["filters"], serde_json::json!({}));
}

// ── R-1：未决期间连续动作携带完整筛选映射 ───────────────────────────────────

#[test]
fn pending_picks_accumulate_into_the_complete_filter_map_before_writeback() {
    let mut model = mount_bar(&consumer());
    tick(&mut model, "FilterBar");
    let ep = epoch(&model, "FilterBar");

    // Two group picks before the app writes anything back: the second request
    // carries both selections, and the same option is not re-requested.
    send_args(&mut model, "FilterBar", "Pick", &[Arg::Int(ep), Arg::Str("kind"), Arg::Str("image")]);
    send_args(&mut model, "FilterBar", "Pick", &[Arg::Int(ep), Arg::Str("source"), Arg::Str("remote")]);
    let second = payload(&model, "bar_last");
    assert_eq!(
        second["filters"],
        serde_json::json!({"kind": "image", "source": "remote"}),
        "a pick issued before the first writeback must keep the pending selection"
    );
    assert_eq!(second["reason"], "filter");
    send_args(&mut model, "FilterBar", "Pick", &[Arg::Int(ep), Arg::Str("kind"), Arg::Str("image")]);
    assert_eq!(root_int(&model, "bar_events"), 2, "re-picking the pending option must stay silent");

    // A clear and a typed submit issued while still pending also carry both selections.
    send_args(&mut model, "FilterBar", "Edit", &[Arg::Str("lake")]);
    send_args(&mut model, "FilterBar", "Submit", &[Arg::Int(ep)]);
    let submit = payload(&model, "bar_last");
    assert_eq!(submit["text"], "lake");
    assert_eq!(submit["filters"], serde_json::json!({"kind": "image", "source": "remote"}));
    send_args(&mut model, "FilterBar", "Clear", &[Arg::Int(ep)]);
    let clear = payload(&model, "bar_last");
    assert_eq!(clear["text"], "");
    assert_eq!(clear["filters"], serde_json::json!({"kind": "image", "source": "remote"}));

    // The app writes the complete map back once: the component rebases on it.
    model
        .write_state("bar_filters", Value::str(r#"{"kind":"image","source":"remote"}"#))
        .unwrap();
    let rev = root_int(&model, "bar_rev");
    model.write_state("bar_rev", Value::Int(rev + 1)).unwrap();
    tick(&mut model, "FilterBar");
    assert_eq!(text(&model, "FilterBar", "awaiting"), "false");
    let ep2 = epoch(&model, "FilterBar");
    send_args(&mut model, "FilterBar", "Pick", &[Arg::Int(ep2), Arg::Str("source"), Arg::Str("local")]);
    let after = payload(&model, "bar_last");
    assert_eq!(after["filters"], serde_json::json!({"kind": "image", "source": "local"}));
}

// ── V-01：FilterBar named config errors ────────────────────────────────────

#[test]
fn filter_bar_config_errors_are_named_lock_edits_and_notify_once() {
    let mut model = mount_bar(&consumer());
    tick(&mut model, "FilterBar");
    assert_eq!(root_int(&model, "errors"), 0);

    // 1. Duplicate group id
    model
        .write_state(
            "groups",
            json_value(serde_json::json!([
                {"id": "kind", "label": "类型", "options": [{"id": "image", "label": "图片"}]},
                {"id": "kind", "label": "重复", "options": [{"id": "file", "label": "文件"}]}
            ])),
        )
        .unwrap();
    tick(&mut model, "FilterBar");
    assert_eq!(text(&model, "FilterBar", "config_code"), "duplicate-group-id");
    assert_eq!(text(&model, "FilterBar", "config_message"), "search-filter: 筛选组 ID 重复");
    tick(&mut model, "FilterBar");
    assert_eq!(root_int(&model, "errors"), 1, "duplicate-group-id notifies once");
    let ep = epoch(&model, "FilterBar");
    send_args(&mut model, "FilterBar", "Edit", &[Arg::Str("x")]);
    send_args(&mut model, "FilterBar", "Submit", &[Arg::Int(ep)]);
    send_args(
        &mut model,
        "FilterBar",
        "Pick",
        &[Arg::Int(ep), Arg::Str("kind"), Arg::Str("image")],
    );
    send_args(&mut model, "FilterBar", "Reset", &[Arg::Int(ep)]);
    assert_eq!(root_int(&model, "bar_events"), 0, "config error blocks all requests");
    assert_eq!(text(&model, "FilterBar", "draft"), "", "config error blocks edits");

    // 2. Duplicate option id inside a group
    model
        .write_state(
            "groups",
            json_value(serde_json::json!([
                {"id": "kind", "label": "类型", "options": [
                    {"id": "image", "label": "图片"},
                    {"id": "image", "label": "重复图片"}
                ]}
            ])),
        )
        .unwrap();
    tick(&mut model, "FilterBar");
    assert_eq!(text(&model, "FilterBar", "config_code"), "duplicate-option-id");

    // 3. Unknown filter group
    model
        .write_state(
            "groups",
            json_value(serde_json::json!([
                {"id": "kind", "label": "类型", "options": [{"id": "image", "label": "图片"}]}
            ])),
        )
        .unwrap();
    model
        .write_state("bar_filters", Value::str(r#"{"bogus":"image"}"#))
        .unwrap();
    tick(&mut model, "FilterBar");
    assert_eq!(text(&model, "FilterBar", "config_code"), "unknown-filter-group");

    // 4. Unknown filter option
    model
        .write_state("bar_filters", Value::str(r#"{"kind":"nope"}"#))
        .unwrap();
    tick(&mut model, "FilterBar");
    assert_eq!(text(&model, "FilterBar", "config_code"), "unknown-filter-option");

    // 5. Invalid mode & invalid status
    model.write_state("bar_filters", Value::str("{}")).unwrap();
    model.write_state("bar_mode", Value::str("auto")).unwrap();
    tick(&mut model, "FilterBar");
    assert_eq!(text(&model, "FilterBar", "config_code"), "invalid-mode");
    model.write_state("bar_mode", Value::str("submit")).unwrap();
    model.write_state("bar_status", Value::str("weird")).unwrap();
    tick(&mut model, "FilterBar");
    assert_eq!(text(&model, "FilterBar", "config_code"), "invalid-status");

    // 6. Repair clears error and unlocks edits
    model.write_state("bar_status", Value::str("ready")).unwrap();
    tick(&mut model, "FilterBar");
    assert_eq!(text(&model, "FilterBar", "config_code"), "");
    send_args(&mut model, "FilterBar", "Edit", &[Arg::Str("ok")]);
    assert_eq!(text(&model, "FilterBar", "draft"), "ok", "repair unlocks edits");
}

// ── V-01：Two same-named instances ─────────────────────────────────────────

#[test]
fn two_instances_of_the_same_name_keep_independent_identity_and_drafts() {
    let two = r#"
widget App {
    msg { QueryA(str), QueryB(str) }
    model {
        var a_text str = ""
        var b_text str = ""
        var a_last str = ""
        var b_last str = ""
    }
    view {
        col {
            SearchField (value: .a_text, placeholder: "搜索", onqueryRequested: .QueryA) {}
            SearchField (value: .b_text, placeholder: "搜索", onqueryRequested: .QueryB) {}
        }
    }
    on {
        .QueryA(payload) -> { .a_last = payload }
        .QueryB(payload) -> { .b_last = payload }
    }
}
"#;
    let field =
        fs::read_to_string(repository().join("packages/search-filter/search_field.at")).unwrap();
    let mut model = mount_source(&format!("{}\n{}\n{}", package_utils(), two, strip_imports(&field)));

    let instances = model.bridge().child_instance_identities_of_type("SearchField");
    assert_eq!(instances.len(), 2);
    let (a, b) = (instances[0].clone(), instances[1].clone());
    let _ = model.view();
    model.on_with_input_for_instance("SearchField", "Tick", None, Some(&a));
    model.on_with_input_for_instance("SearchField", "Tick", None, Some(&b));
    let read_inst = |m: &DynamicComponent, id: &str, f: &str| {
        m.bridge().read_instance_state(id, f).unwrap().as_str().to_string()
    };
    let token_a = read_inst(&model, &a, "instance_token");
    let token_b = read_inst(&model, &b, "instance_token");
    assert_ne!(token_a, token_b, "same-named instances must have distinct instanceTokens");
    assert!(!token_a.is_empty());

    let _ = model.view();
    model.on_with_input_for_instance("SearchField", "Edit\u{1f}s\u{1f}one", None, Some(&a));
    assert_eq!(read_inst(&model, &a, "draft"), "one");
    assert_eq!(read_inst(&model, &b, "draft"), "", "sibling draft must remain untouched");
    let a_payload: serde_json::Value =
        serde_json::from_str(read_root(&model, "a_last").as_str()).unwrap();
    assert_eq!(a_payload["text"], "one");
    assert_eq!(a_payload["instanceToken"], token_a);
    assert_eq!(read_root(&model, "b_last"), Value::str(""), "sibling must emit nothing");
}

// ── V-01 / V-03：Native IME adapter bridge (Preedit vs Commit) ─────────────

#[test]
fn native_ime_bridge_keeps_preedit_silent_and_commits_according_to_mode() {
    use auto_ui_runtime::ui::session::LiveInput;

    // 1. Native input bridge separates ImePreedit / ImeCancelled from ImeCommit:
    //    iced_widget::TextInput stores Preedit locally without calling on_input,
    //    and publishes on_input once on Commit.
    let sequence = [
        LiveInput::ImePreedit {
            text: "zhong".into(),
            selection: Some((0, 5)),
        },
        LiveInput::ImePreedit {
            text: "zhongw".into(),
            selection: Some((0, 6)),
        },
        LiveInput::ImeCancelled,
        LiveInput::ImePreedit {
            text: "zhongwen".into(),
            selection: Some((0, 8)),
        },
        LiveInput::ImeCommit {
            text: "中文".into(),
        },
    ];

    // 2. Feed bridge output into live SearchField and submit FilterBar:
    //    Preedit/Cancelled emit nothing; Commit triggers 1 request in live mode and 0 in submit mode.
    let mut model = mount_bar(&consumer());
    tick(&mut model, "SearchField");
    tick(&mut model, "FilterBar");
    for event in sequence {
        match event {
            LiveInput::ImePreedit { .. } | LiveInput::ImeCancelled => {
                assert_eq!(root_int(&model, "live_events"), 0);
                assert_eq!(root_int(&model, "bar_events"), 0);
            }
            LiveInput::ImeCommit { text } => {
                send_args(&mut model, "SearchField", "Edit", &[Arg::Str(&text)]);
                send_args(&mut model, "FilterBar", "Edit", &[Arg::Str(&text)]);
            }
            other => panic!("unexpected live input: {other:?}"),
        }
    }
    assert_eq!(root_int(&model, "live_events"), 1, "live emits once on IME commit");
    assert_eq!(payload(&model, "live_last")["text"], "中文");
    assert_eq!(root_int(&model, "bar_events"), 0, "submit waits after IME commit");
    assert_eq!(text(&model, "FilterBar", "draft"), "中文");
    let ep = epoch(&model, "FilterBar");
    send_args(&mut model, "FilterBar", "Submit", &[Arg::Int(ep)]);
    assert_eq!(root_int(&model, "bar_events"), 1);
    assert_eq!(payload(&model, "bar_last")["text"], "中文");
}

// ── AC-01 / V-04：Relocated closure, strict missing dep, dual generators ───

fn builtin_names() -> Vec<String> {
    let aura =
        fs::read_to_string(repository().join("crates/auto-ui-compiler/schema/aura.at")).unwrap();
    let mut names = Vec::new();
    for line in aura.lines() {
        let line = line.trim();
        let value = if let Some(rest) = line.strip_prefix("element ") {
            rest.split_whitespace().next()
        } else if let Some(rest) = line.strip_prefix("tag:") {
            rest.trim().trim_matches('"').split_whitespace().next()
        } else if let Some(rest) = line.strip_prefix("aliases:") {
            rest.split('"').skip(1).step_by(2).next()
        } else {
            None
        };
        if let Some(value) = value {
            names.push(
                value
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .collect::<String>()
                    .to_lowercase(),
            );
        }
    }
    names
}

fn check_compatibility_names() {
    let builtins = builtin_names();
    for name in ["SearchField", "FilterBar"] {
        let folded = name.to_lowercase();
        assert!(
            !builtins.contains(&folded),
            "the package component {name} must not shadow a builtin"
        );
    }
}

fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            copy_dir(&path, &dst.join(entry.file_name()));
        } else {
            fs::copy(&path, dst.join(entry.file_name())).unwrap();
        }
    }
}

fn copy_closure(root: &Path) -> PathBuf {
    let app = root.join("app");
    for dir in [
        "packages/search-filter",
        "packages/themes",
        "examples/search-filter",
    ] {
        copy_dir(&repository().join(dir), &app.join(dir));
    }
    app
}

#[test]
fn relocated_package_closure_generates_vue_and_names_a_missing_dependency() {
    let scratch = std::env::var_os("PLAN129_ARTIFACT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    fs::create_dir_all(&scratch).unwrap();
    let temp = tempfile::Builder::new()
        .prefix("moved-search-filter-")
        .tempdir_in(scratch)
        .unwrap();
    let app = copy_closure(temp.path());

    let demo = app.join("examples/search-filter");
    let descriptor = auto_project_model::parse_file(&demo.join("pac.at")).unwrap();
    let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
    let mut project =
        auto_ui_tools::vue::VueProject::from_workspace_with_request(&demo, &request).unwrap();
    project.output_dir = demo.join("gen/front/vue");
    project
        .generate()
        .expect("the relocated closure should generate");

    let field = fs::read_to_string(project.output_dir.join("src/components/SearchField.vue")).unwrap();
    let bar = fs::read_to_string(project.output_dir.join("src/components/FilterBar.vue")).unwrap();
    let input_vue = fs::read_to_string(
        repository().join("crates/auto-ui-tools/assets/shadcn-ui/input/Input.vue"),
    )
    .unwrap();
    for expected in [
        "instanceToken",
        "baseRevision",
        "scopeId",
        "queryRequested",
        "isComposing",
        "@compositionstart",
        "@compositionend",
    ] {
        assert!(field.contains(expected), "SearchField.vue lacks {expected}");
    }
    for expected in [
        "instanceToken",
        "baseRevision",
        "scopeId",
        "criteriaRequested",
        "isComposing",
        "@compositionstart",
        "@compositionend",
    ] {
        assert!(bar.contains(expected), "FilterBar.vue lacks {expected}");
    }
    assert!(field.contains("'clear'") && field.contains("'submit'") && field.contains("'input'"));
    assert!(bar.contains("'filter'") && bar.contains("'reset'"));
    assert!(
        input_vue.contains("v-model=\"modelValue\""),
        "Bundled Vue Input.vue must keep v-model IME composition handling"
    );
    let manifest = fs::read_to_string(project.output_dir.join("package.json")).unwrap();
    assert!(manifest.contains("lucide-vue-next"));

    // Negative: removing the package dependency fails strict generation naming the package.
    fs::remove_dir_all(app.join("packages/search-filter")).unwrap();
    let strict = auto_ui_tools::tool_ops::GenerateOptions {
        strict: Some(true),
        ..Default::default()
    };
    let result = auto_ui_tools::tool_ops::generate_report_with(&request, &strict);
    let msg = match &result {
        Err(error) => format!("{error}"),
        Ok(report) => format!("{report:?}"),
    };
    assert!(
        msg.contains("search_filter") || msg.contains("search-filter"),
        "the missing search-filter dependency must be named, got {msg}"
    );
    check_compatibility_names();
}

#[test]
fn formal_search_field_compiles_for_both_tracks() {
    let source = repository().join("packages/search-filter/search_field.at");
    let rust = auto_ui_compiler::pipeline::ui_build(source.to_str().unwrap(), "ui", "rust", None)
        .expect("native generation should admit SearchField");
    assert!(rust.contains("pub struct SearchField"));
    assert!(rust.contains("impl Component for SearchField"));
    let vue = auto_ui_compiler::pipeline::ui_build(source.to_str().unwrap(), "ui", "vue", None)
        .expect("vue generation should admit SearchField");
    assert!(vue.contains("instanceToken") && vue.contains("queryRequested"));
}

#[test]
fn formal_filter_bar_compiles_for_both_tracks() {
    let source = repository().join("packages/search-filter/filter_bar.at");
    let rust = auto_ui_compiler::pipeline::ui_build(source.to_str().unwrap(), "ui", "rust", None)
        .expect("native generation should admit FilterBar");
    assert!(rust.contains("pub struct FilterBar"));
    assert!(rust.contains("impl Component for FilterBar"));
    let vue = auto_ui_compiler::pipeline::ui_build(source.to_str().unwrap(), "ui", "vue", None)
        .expect("vue generation should admit FilterBar");
    assert!(vue.contains("instanceToken") && vue.contains("criteriaRequested"));
}

#[test]
fn migrated_consumers_adapt_search_filter_contracts() {
    // 1. AssetBrowser compiles cleanly with FilterBar and preserves 091 queryRequested surface.
    let ab_source = repository().join("packages/asset-browser/asset_browser.at");
    let ab_vue =
        auto_ui_compiler::pipeline::ui_build(ab_source.to_str().unwrap(), "ui", "vue", None)
            .expect("migrated AssetBrowser must compile cleanly");
    assert!(ab_vue.contains("FilterBar"), "AssetBrowser Vue output must mount FilterBar");
    assert!(ab_vue.contains("Criteria"), "AssetBrowser Vue output must wire Criteria");
    assert!(ab_vue.contains("queryRequested"), "AssetBrowser must preserve 091 queryRequested");

    // 2. 027-file-manager pac.at & app.at wire SearchField -> SearchQuery -> SetSearch
    //    and preserve PLAN-114 handler slice anchors.
    let fm_pac =
        fs::read_to_string(repository().join("examples/ui/027-file-manager/pac.at")).unwrap();
    assert!(fm_pac.contains("dep search_filter"), "027 pac.at must declare search_filter dep");
    let fm_app =
        fs::read_to_string(repository().join("examples/ui/027-file-manager/src/front/app.at"))
            .unwrap();
    assert!(fm_app.contains("use { package: search_filter"), "027 app.at must import search_filter");
    assert!(fm_app.contains("SearchField ("), "027 app.at must mount SearchField");
    assert!(fm_app.contains(".SearchQuery(payload str)"), "027 app.at must define SearchQuery");
    assert!(fm_app.contains(".SetSearch(query.to(str))"), "027 SearchQuery must delegate to SetSearch");
    for marker in [
        "        .CollectionMode(payload str)",
        "        .PublishCollection ->",
        "        .CommitNavigation(path str",
        "        .GoUp -> {",
        "        .SelectItem(id) -> {",
    ] {
        assert!(fm_app.contains(marker), "027 app.at must keep PLAN-114 anchor {marker}");
    }
}
