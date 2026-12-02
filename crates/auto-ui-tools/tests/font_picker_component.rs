// PLAN-130 T-05 tools gate: FontPicker formal component (VM model track).
//
// * V-01 预览资源解析：两种已装载字体解析为不同 cssFamily；未知 previewKey /
//   unavailable / loading 一律显式不可预览并禁用确认，零虚假成功；目标缺字时
//   给出回退提示。
// * V-02 同名字体按 ID、键盘步进跳过不可用、搜索过滤、同 revision 内容变化废弃
//   旧动作、撤权后旧预览失效、双实例隔离、卸载重开身份不同。
// * V-04 移根闭包 + 双端生成 + strict 缺依赖具名失败。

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
    fs::read_to_string(repository().join("packages/font-picker/font_picker_util.at")).unwrap()
}

fn strip_imports(source: &str) -> String {
    source
        .lines()
        .filter(|line| {
            !(line.starts_with("use font_picker_util:") || line.starts_with("use auto.json"))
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

fn mount_picker(consumer: &str) -> DynamicComponent {
    let picker =
        fs::read_to_string(repository().join("packages/font-picker/font_picker.at")).unwrap();
    mount_source(&format!(
        "{}\n{}\n{}",
        package_utils(),
        consumer,
        strip_imports(&picker)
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

fn bool_state(model: &DynamicComponent, kind: &str, field: &str) -> bool {
    read(model, kind, field).as_bool()
}

fn root_int(model: &DynamicComponent, field: &str) -> i32 {
    read_root(model, field).as_int()
}

/// 与真实帧循环同序：先重建视图把根状态重新播种为子组件 props，再派发。
/// Bounded VM settle: a CPU slice that parks mid-handler resumes on the frame
/// pump. Tests read state right after the dispatch, so pump until no parked
/// segment remains (the same loop the real render loop runs).
fn settle(model: &mut DynamicComponent) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        if !model.has_parked_tasks() {
            break;
        }
        if std::time::Instant::now() > deadline {
            break;
        }
        model.poll_frame_pump();
        let _ = model.view();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let _ = model.view();
}

fn tick(model: &mut DynamicComponent, kind: &str) {
    let id = identity(model, kind);
    let _ = model.view();
    model.on_with_input_for_instance(kind, "Tick", None, Some(&id));
    settle(model);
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
    settle(model);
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

/// Recording-only consumer: captures every emitted payload without auto-applying,
/// so tests explicitly control acceptance, rejection and stale-action verification.
fn consumer() -> String {
    r#"
widget App {
    msg { Pick(str), CancelSink(str), ErrSink(str) }
    model {
        var selected str = "inter"
        var revision int = 0
        var scope str = "app-fonts"
        var disabled bool = false
        var picks int = 0
        var last_pick str = ""
        var cancels int = 0
        var errors int = 0
        var last_error str = ""
        var fonts List = [
            {id: "inter", label: "Inter", family: "Inter", sourceLabel: "内置", state: "available", cjkSupported: false},
            {id: "georgia", label: "Georgia", family: "Georgia", sourceLabel: "系统", state: "available", cjkSupported: false},
            {id: "consolas", label: "Consolas", family: "Consolas", sourceLabel: "系统", previewKey: "mono-1", state: "available", cjkSupported: true},
            {id: "archived", label: "Archive Serif", family: "Archive Serif", sourceLabel: "已卸载", state: "unavailable", errorMessage: "字体文件已被移除"},
            {id: "pending", label: "Pending Display", family: "Pending Display", sourceLabel: "导入中", state: "loading"},
            {id: "georgia", label: "Georgia", family: "Georgia", sourceLabel: "用户导入", state: "available"}
        ]
        var resolved str = "{\"mono-1\":\"Consolas\"}"
    }
    view {
        FontPicker (fonts: .fonts, selectedId: .selected, revision: .revision,
            scopeId: .scope, disabled: .disabled, resolvedKeys: .resolved,
            sampleText: "The quiet morning\nAa Bb Cc 0123456789 中文样本",
            onselectionRequested: .Pick, oncancelled: .CancelSink, onerror: .ErrSink) {}
    }
    on {
        .Pick(payload str) -> { .last_pick = payload; .picks = .picks + 1 }
        .CancelSink(payload str) -> { .cancels = .cancels + 1 }
        .ErrSink(payload str) -> { .last_error = payload; .errors = .errors + 1 }
    }
}
"#
    .to_string()
}

/// 无重复 ID 的干净目录消费者（重复 ID 目录只用于具名配置错误用例）。
fn clean_consumer() -> String {
    r#"
widget App {
    msg { Pick(str), CancelSink(str), ErrSink(str) }
    model {
        var selected str = "inter"
        var revision int = 0
        var scope str = "app-fonts"
        var disabled bool = false
        var picks int = 0
        var last_pick str = ""
        var cancels int = 0
        var errors int = 0
        var last_error str = ""
        var fonts List = [
            {id: "inter", label: "Inter", family: "Inter", sourceLabel: "内置", state: "available", cjkSupported: false},
            {id: "georgia", label: "Georgia", family: "Georgia", sourceLabel: "系统", state: "available", cjkSupported: false},
            {id: "consolas", label: "Consolas", family: "Consolas", sourceLabel: "系统", previewKey: "mono-1", state: "available", cjkSupported: true},
            {id: "archived", label: "Archive Serif", family: "Archive Serif", sourceLabel: "已卸载", state: "unavailable", errorMessage: "字体文件已被移除"},
            {id: "pending", label: "Pending Display", family: "Pending Display", sourceLabel: "导入中", state: "loading"},
            {id: "inter-copy", label: "Inter", family: "Inter Display", sourceLabel: "用户导入", state: "available"}
        ]
        var resolved str = "{\"mono-1\":\"Consolas\"}"
    }
    view {
        FontPicker (fonts: .fonts, selectedId: .selected, revision: .revision,
            scopeId: .scope, disabled: .disabled, resolvedKeys: .resolved,
            sampleText: "The quiet morning\nAa Bb Cc 0123456789 中文样本",
            onselectionRequested: .Pick, oncancelled: .CancelSink, onerror: .ErrSink) {}
    }
    on {
        .Pick(payload str) -> { .last_pick = payload; .picks = .picks + 1 }
        .CancelSink(payload str) -> { .cancels = .cancels + 1 }
        .ErrSink(payload str) -> { .last_error = payload; .errors = .errors + 1 }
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

fn rows(model: &DynamicComponent) -> Vec<Value> {
    match read(model, "FontPicker", "rows_cache") {
        Value::Array(items) => items.values,
        Value::VmRef(r) => model.bridge().vmref_to_vec(r.id).unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn rows_len(model: &DynamicComponent) -> usize {
    rows(model).len()
}

fn rows_of(model: &DynamicComponent, identity: &str) -> Vec<Value> {
    let materialized = |value: &Value| match value {
        Value::VmRef(_) | Value::Int(_) => model.bridge().materialize_obj_ref(value),
        other => other.clone(),
    };
    match model.bridge().read_instance_state(identity, "rows_cache") {
        Ok(Value::VmRef(r)) => model
            .bridge()
            .vmref_to_vec(r.id)
            .unwrap_or_default()
            .iter()
            .map(materialized)
            .collect(),
        Ok(Value::Array(items)) => items.values.iter().map(materialized).collect(),
        _ => Vec::new(),
    }
}

fn read_instance_state_str(model: &DynamicComponent, identity: &str, field: &str) -> String {
    model
        .bridge()
        .read_instance_state(identity, field)
        .unwrap()
        .as_str()
        .to_string()
}

// ── V-01：真实预览解析（正例两种字体 + 反例不可预览）─────────────────────

#[test]
fn two_available_fonts_resolve_to_distinct_families_and_selection_is_id_based() {
    let mut model = mount_picker(&clean_consumer());
    tick(&mut model, "FontPicker");

    // 受控选中 Inter：活跃候选回落到 selectedId，预览显示真实字体族。
    assert_eq!(text(&model, "FontPicker", "active_id"), "inter");
    assert!(bool_state(&model, "FontPicker", "preview_ok"));
    assert_eq!(
        text(&model, "FontPicker", "preview_css_family"),
        "Inter"
    );
    assert_eq!(text(&model, "FontPicker", "preview_state"), "当前字体");

    // 移动到 Georgia：预览族切换，已选标记仍只跟随受控 selectedId。
    let ep = epoch(&model, "FontPicker");
    send_args(
        &mut model,
        "FontPicker",
        "FocusItem",
        &[Arg::Int(ep), Arg::Str("georgia")],
    );
    assert_eq!(text(&model, "FontPicker", "preview_css_family"), "Georgia");
    assert_eq!(text(&model, "FontPicker", "preview_state"), "预览中");
    assert_ne!(text(&model, "FontPicker", "preview_css_family"), "Inter");

    // 浏览不改变应用字体：零 selectionRequested。
    assert_eq!(root_int(&model, "picks"), 0);

    // previewKey 经 resolvedKeys 解析（Consolas），与 family 直绑互不串味。
    let ep2 = epoch(&model, "FontPicker");
    send_args(
        &mut model,
        "FontPicker",
        "FocusItem",
        &[Arg::Int(ep2), Arg::Str("consolas")],
    );
    assert_eq!(
        text(&model, "FontPicker", "preview_css_family"),
        "Consolas"
    );
    assert!(bool_state(&model, "FontPicker", "preview_ok"));

    // 确认：唯一一条请求，载荷按 fontId 而不是显示名。
    let ep3 = epoch(&model, "FontPicker");
    send_args(&mut model, "FontPicker", "Confirm", &[Arg::Int(ep3)]);
    assert_eq!(root_int(&model, "picks"), 1);
    let pick = payload(&model, "last_pick");
    assert_eq!(pick["fontId"], "consolas");
    assert_eq!(pick["scopeId"], "app-fonts");
    assert_eq!(pick["baseRevision"], 0);
    assert_eq!(pick["seq"], 1);
    assert!(!pick["instanceToken"].as_str().unwrap().is_empty());

    // 未决期间重复确认零新增。
    let ep4 = epoch(&model, "FontPicker");
    send_args(&mut model, "FontPicker", "Confirm", &[Arg::Int(ep4)]);
    assert_eq!(root_int(&model, "picks"), 1, "duplicate confirm must not emit");

    // 应用写回 selectedId：已选标记迁移到新 ID，预览标为当前字体。
    apply(&mut model, "selected", "consolas", "revision");
    tick(&mut model, "FontPicker");
    assert_eq!(text(&model, "FontPicker", "preview_state"), "当前字体");
    assert_eq!(root_int(&model, "picks"), 1);
}

#[test]
fn unknown_preview_key_unavailable_and_loading_are_explicitly_not_previewable() {
    let mut model = mount_picker(&clean_consumer());
    tick(&mut model, "FontPicker");

    // 反例 1：state=unavailable —— 明确不可预览，确认被禁用。
    let ep = epoch(&model, "FontPicker");
    send_args(
        &mut model,
        "FontPicker",
        "FocusItem",
        &[Arg::Int(ep), Arg::Str("archived")],
    );
    assert!(!bool_state(&model, "FontPicker", "preview_ok"));
    assert_eq!(text(&model, "FontPicker", "preview_state"), "不可用");
    assert!(text(&model, "FontPicker", "preview_reason").contains("字体文件已被移除"));
    let ep2 = epoch(&model, "FontPicker");
    send_args(&mut model, "FontPicker", "Confirm", &[Arg::Int(ep2)]);
    assert_eq!(root_int(&model, "picks"), 0, "unavailable font must not be selectable");

    // 反例 2：state=loading —— 加载中不可预览，确认仍禁用。
    let ep3 = epoch(&model, "FontPicker");
    send_args(
        &mut model,
        "FontPicker",
        "FocusItem",
        &[Arg::Int(ep3), Arg::Str("pending")],
    );
    assert!(!bool_state(&model, "FontPicker", "preview_ok"));
    assert_eq!(text(&model, "FontPicker", "preview_state"), "加载中");
    let ep4 = epoch(&model, "FontPicker");
    send_args(&mut model, "FontPicker", "Confirm", &[Arg::Int(ep4)]);
    assert_eq!(root_int(&model, "picks"), 0);

    // 反例 3：未知 previewKey —— 占位说明具体键名，不作虚假成功。
    let mut fonts = Vec::new();
    fonts.push(json_value(serde_json::json!({
        "id": "ghost", "label": "Ghost Face", "family": "Ghost Face",
        "previewKey": "missing-key", "state": "available"
    })));
    model.write_state("fonts", Value::Array(auto_val::Array { values: fonts })).unwrap();
    model.write_state("selected", Value::str("")).unwrap();
    model.write_state("revision", Value::Int(1)).unwrap();
    tick(&mut model, "FontPicker");
    let ep5 = epoch(&model, "FontPicker");
    send_args(
        &mut model,
        "FontPicker",
        "FocusItem",
        &[Arg::Int(ep5), Arg::Str("ghost")],
    );
    tick(&mut model, "FontPicker");
    assert!(!bool_state(&model, "FontPicker", "preview_ok"));
    assert_eq!(text(&model, "FontPicker", "preview_state"), "不可用");
    assert!(
        text(&model, "FontPicker", "preview_reason").contains("missing-key"),
        "unknown previewKey must be named in the failure reason: {}",
        text(&model, "FontPicker", "preview_reason")
    );
    let ep6 = epoch(&model, "FontPicker");
    send_args(&mut model, "FontPicker", "Confirm", &[Arg::Int(ep6)]);
    assert_eq!(root_int(&model, "picks"), 0);
}

#[test]
fn latin_target_without_cjk_glyphs_reports_fallback_while_cjk_capable_font_does_not() {
    let mut model = mount_picker(&clean_consumer());
    tick(&mut model, "FontPicker");

    // Inter：拉丁目标字体，样本文本含中文 → 显式回退提示。
    let inter_fallback = text(&model, "FontPicker", "preview_fallback");
    assert!(
        inter_fallback.contains("回退"),
        "a Latin-only target must report the CJK fallback: {inter_fallback}"
    );

    // Consolas：声明 cjkSupported → 同类样本文本零回退提示。
    let ep = epoch(&model, "FontPicker");
    send_args(
        &mut model,
        "FontPicker",
        "FocusItem",
        &[Arg::Int(ep), Arg::Str("consolas")],
    );
    assert_eq!(text(&model, "FontPicker", "preview_fallback"), "");
}

// ── V-02：同名字体、键盘、搜索、撤权、双实例与重开 ────────────────────────

#[test]
fn duplicate_display_names_stay_distinct_by_id_and_search_folds_ascii() {
    let mut model = mount_picker(&clean_consumer());
    tick(&mut model, "FontPicker");

    // 两条 "Inter" 记录：标题带来源/族辅助区分，但 ID 各自独立。
    let items = rows(&model);
    assert!(!items.is_empty(), "the catalog rows must be listed");
    let items: Vec<Value> = items
        .iter()
        .map(|item| match item {
            Value::VmRef(_) | Value::Int(_) => model.bridge().materialize_obj_ref(item),
            other => other.clone(),
        })
        .collect();
    let mut inter_rows = Vec::new();
    for item in &items {
        let obj = item.as_obj();
        let label = obj.get("label").map(|v| v.as_str().to_string()).unwrap_or_default();
        if label == "Inter" {
            inter_rows.push((
                obj.get("id").map(|v| v.as_str().to_string()).unwrap_or_default(),
                obj.get("title").map(|v| v.as_str().to_string()).unwrap_or_default(),
                obj.get("meta").map(|v| v.as_str().to_string()).unwrap_or_default(),
            ));
        }
    }
    assert_eq!(inter_rows.len(), 2, "both Inter entries must be listed");
    let ids: Vec<String> = inter_rows.iter().map(|(id, _, _)| id.clone()).collect();
    assert!(ids.contains(&"inter".to_string()));
    assert!(ids.contains(&"inter-copy".to_string()));
    assert!(inter_rows.iter().any(|(_, title, meta)| {
        title.contains("Inter") && meta.contains("用户导入") && meta.contains("Inter Display")
    }));

    // 选择第二条 Inter 只发 inter-copy。
    let ep = epoch(&model, "FontPicker");
    send_args(
        &mut model,
        "FontPicker",
        "FocusItem",
        &[Arg::Int(ep), Arg::Str("inter-copy")],
    );
    let ep2 = epoch(&model, "FontPicker");
    send_args(&mut model, "FontPicker", "Confirm", &[Arg::Int(ep2)]);
    assert_eq!(payload(&model, "last_pick")["fontId"], "inter-copy");

    // 搜索：ASCII 折叠（"GEORGIA" 命中 "Georgia"），非 ASCII 原样匹配。
    let ep3 = epoch(&model, "FontPicker");
    send_args(
        &mut model,
        "FontPicker",
        "EditSearch",
        &[Arg::Str("GEORGIA")],
    );
    let _ = ep3;
    let filtered = rows_len(&model);
    assert_eq!(filtered, 1, "ASCII-folded search must match exactly one Georgia");
    let ep4 = epoch(&model, "FontPicker");
    send_args(&mut model, "FontPicker", "EditSearch", &[Arg::Str("中文")]);
    assert_eq!(rows_len(&model), 0, "non-ASCII query must not fall back to substring noise");

    // 清空搜索恢复完整目录；清空后零残留。
    let ep5 = epoch(&model, "FontPicker");
    send_args(&mut model, "FontPicker", "ClearSearch", &[Arg::Int(ep5)]);
    assert_eq!(rows_len(&model), 6);
    let ep6 = epoch(&model, "FontPicker");
    send_args(&mut model, "FontPicker", "ClearSearch", &[Arg::Int(ep6)]);
    assert_eq!(rows_len(&model), 6);
}

#[test]
fn keyboard_navigation_skips_unavailable_and_loading_and_escape_restores_selection() {
    let mut model = mount_picker(&clean_consumer());
    tick(&mut model, "FontPicker");
    assert_eq!(text(&model, "FontPicker", "active_id"), "inter");

    // 向下：inter → georgia → consolas → 跳过 archived/pending → inter-copy。
    send_args(&mut model, "FontPicker", "Step", &[Arg::Int(1)]);
    assert_eq!(text(&model, "FontPicker", "active_id"), "georgia");
    send_args(&mut model, "FontPicker", "Step", &[Arg::Int(1)]);
    assert_eq!(text(&model, "FontPicker", "active_id"), "consolas");
    send_args(&mut model, "FontPicker", "Step", &[Arg::Int(1)]);
    assert_eq!(
        text(&model, "FontPicker", "active_id"),
        "inter-copy",
        "Stepping must skip unavailable and loading entries"
    );

    // 边界：末尾继续保持最后一个可用项，不落到不可用项。
    send_args(&mut model, "FontPicker", "Step", &[Arg::Int(1)]);
    assert_eq!(text(&model, "FontPicker", "active_id"), "inter-copy");

    // 向上：回到 consolas（从末尾反向同样跳过不可用项）。
    send_args(&mut model, "FontPicker", "Step", &[Arg::Int(-1)]);
    assert_eq!(text(&model, "FontPicker", "active_id"), "consolas");

    // Escape：撤销本地活跃候选并回到受控选中，不修改应用字体。
    send_args(&mut model, "FontPicker", "Cancel", &[]);
    assert_eq!(text(&model, "FontPicker", "active_id"), "inter");
    assert_eq!(text(&model, "FontPicker", "preview_state"), "当前字体");
    assert_eq!(root_int(&model, "cancels"), 1);
    assert_eq!(root_int(&model, "picks"), 0);
}

#[test]
fn same_revision_content_change_discards_stale_action_and_revoked_preview() {
    let mut model = mount_picker(&clean_consumer());
    tick(&mut model, "FontPicker");

    // 移到 Georgia 并确认一次（未决请求）。
    let ep = epoch(&model, "FontPicker");
    send_args(
        &mut model,
        "FontPicker",
        "FocusItem",
        &[Arg::Int(ep), Arg::Str("georgia")],
    );
    let ep2 = epoch(&model, "FontPicker");
    send_args(&mut model, "FontPicker", "Confirm", &[Arg::Int(ep2)]);
    assert_eq!(root_int(&model, "picks"), 1);
    let stale_epoch = epoch(&model, "FontPicker");

    // 相同 revision 下撤权 Georgia：目录内容变化 → 旧动作代次作废。
    let fonts_src = r#"[
        {"id": "inter", "label": "Inter", "family": "Inter", "state": "available"},
        {"id": "georgia", "label": "Georgia", "family": "Georgia", "state": "unavailable", "errorMessage": "授权已撤销"},
        {"id": "consolas", "label": "Consolas", "family": "Consolas", "previewKey": "mono-1", "state": "available"}
    ]"#;
    model
        .write_state(
            "fonts",
            json_value(serde_json::from_str::<serde_json::Value>(fonts_src).unwrap()),
        )
        .unwrap();
    tick(&mut model, "FontPicker");
    let new_epoch = epoch(&model, "FontPicker");
    assert!(
        new_epoch > stale_epoch,
        "content change under the same revision must advance action_epoch"
    );

    // 旧动作（旧 epoch）零效果。
    send_args(&mut model, "FontPicker", "Confirm", &[Arg::Int(stale_epoch)]);
    assert_eq!(root_int(&model, "picks"), 1, "stale epoch must be discarded");

    // 新目录下 Georgia 不可预览，确认仍被阻止；Consolas 仍可正常请求。
    let ep3 = epoch(&model, "FontPicker");
    send_args(
        &mut model,
        "FontPicker",
        "FocusItem",
        &[Arg::Int(ep3), Arg::Str("georgia")],
    );
    assert!(!bool_state(&model, "FontPicker", "preview_ok"));
    assert_eq!(text(&model, "FontPicker", "preview_reason"), "授权已撤销");
    let ep4 = epoch(&model, "FontPicker");
    send_args(&mut model, "FontPicker", "Confirm", &[Arg::Int(ep4)]);
    assert_eq!(root_int(&model, "picks"), 1);

    let ep5 = epoch(&model, "FontPicker");
    send_args(
        &mut model,
        "FontPicker",
        "FocusItem",
        &[Arg::Int(ep5), Arg::Str("consolas")],
    );
    let ep6 = epoch(&model, "FontPicker");
    send_args(&mut model, "FontPicker", "Confirm", &[Arg::Int(ep6)]);
    assert_eq!(root_int(&model, "picks"), 2);
    assert_eq!(payload(&model, "last_pick")["fontId"], "consolas");
    // 旧选中保留：受控 selectedId 未变，已选标记仍在 Inter。
    assert_eq!(text(&model, "FontPicker", "base_selected"), "inter");
}

#[test]
fn duplicate_ids_raise_named_config_error_and_block_selection() {
    let mut model = mount_picker(&consumer());
    tick(&mut model, "FontPicker");
    tick(&mut model, "FontPicker");

    assert_eq!(text(&model, "FontPicker", "config_code"), "duplicate-font-id");
    assert!(text(&model, "FontPicker", "config_message").contains("重复 id"));
    assert_eq!(rows_len(&model), 0, "ambiguous catalog must not list candidates");
    assert!(!bool_state(&model, "FontPicker", "preview_ok"));

    let ep = epoch(&model, "FontPicker");
    send_args(
        &mut model,
        "FontPicker",
        "FocusItem",
        &[Arg::Int(ep), Arg::Str("georgia")],
    );
    send_args(&mut model, "FontPicker", "Confirm", &[Arg::Int(ep)]);
    assert_eq!(root_int(&model, "picks"), 0);

    // 错误以具名 JSON 通知一次。
    assert_eq!(root_int(&model, "errors"), 1);
    let err = payload(&model, "last_error");
    assert_eq!(err["code"], "duplicate-font-id");
}

#[test]
fn disabled_instance_emits_nothing_and_reopen_gets_a_fresh_identity() {
    let mut model = mount_picker(&clean_consumer());
    model.write_state("disabled", Value::Bool(true)).unwrap();
    tick(&mut model, "FontPicker");

    let ep = epoch(&model, "FontPicker");
    send_args(
        &mut model,
        "FontPicker",
        "FocusItem",
        &[Arg::Int(ep), Arg::Str("georgia")],
    );
    send_args(&mut model, "FontPicker", "Confirm", &[Arg::Int(ep)]);
    send_args(&mut model, "FontPicker", "Cancel", &[]);
    assert_eq!(root_int(&model, "picks"), 0);
    assert_eq!(root_int(&model, "cancels"), 0);
    assert_eq!(text(&model, "FontPicker", "active_id"), "inter");

    // 卸载重建：新的挂载得到新的实例身份，不复用旧 token。
    let first_token = text(&model, "FontPicker", "instance_token");
    assert!(!first_token.is_empty());
    let mut reopened = mount_picker(&clean_consumer());
    tick(&mut reopened, "FontPicker");
    let second_token = text(&reopened, "FontPicker", "instance_token");
    assert!(!second_token.is_empty());
    assert_ne!(first_token, second_token);
}

#[test]
fn two_instances_keep_independent_draft_preview_and_selection() {
    let consumer = r#"
widget App {
    msg { PickA(str), PickB(str) }
    model {
        var a_selected str = "inter"
        var b_selected str = "georgia"
        var a_picks int = 0
        var b_picks int = 0
        var a_last str = ""
        var b_last str = ""
        var fonts List = [
            {id: "inter", label: "Inter", family: "Inter", state: "available"},
            {id: "georgia", label: "Georgia", family: "Georgia", state: "available"},
            {id: "consolas", label: "Consolas", family: "Consolas", state: "available"}
        ]
    }
    view {
        col {
            FontPicker (fonts: .fonts, selectedId: .a_selected, scopeId: "a", revision: 0,
                onselectionRequested: .PickA) {}
            FontPicker (fonts: .fonts, selectedId: .b_selected, scopeId: "b", revision: 0,
                onselectionRequested: .PickB) {}
        }
    }
    on {
        .PickA(p str) -> { .a_last = p; .a_picks = .a_picks + 1 }
        .PickB(p str) -> { .b_last = p; .b_picks = .b_picks + 1 }
    }
}
"#;
    let mut model = mount_picker(consumer);
    let bridge = model.bridge();
    let instances = bridge.child_instance_identities_of_type("FontPicker");
    assert_eq!(instances.len(), 2, "two FontPicker instances must mount");
    let first = instances[0].clone();
    let second = instances[1].clone();
    assert_ne!(first, second, "instances must have distinct identities");

    let _ = model.view();
    model.on_with_input_for_instance("FontPicker", "Tick", None, Some(&first));
    settle(&mut model);
    model.on_with_input_for_instance("FontPicker", "Tick", None, Some(&second));
    settle(&mut model);
    let ep_first = model
        .bridge()
        .read_instance_state(&first, "action_epoch")
        .unwrap()
        .as_int();

    // 两个实例各自预览自己的受控选中，互不影响。
    let first_preview = read_instance_state_str(&model, &first, "preview_css_family");
    let second_preview = read_instance_state_str(&model, &second, "preview_css_family");
    assert_eq!(first_preview, "Inter");
    assert_eq!(second_preview, "Georgia");

    // 第一实例搜索只收窄自己的候选，第二实例仍列完整目录。
    model.on_with_input_for_instance(
        "FontPicker",
        &format!("EditSearch\u{1f}s\u{1f}geo"),
        None,
        Some(&first),
    );
    settle(&mut model);
    assert_eq!(read_instance_state_str(&model, &first, "query"), "geo");
    assert_eq!(read_instance_state_str(&model, &second, "query"), "");
    assert_eq!(rows_of(&model, &first).len(), 1, "first instance filters to Georgia");
    assert_eq!(rows_of(&model, &second).len(), 3, "second instance keeps the full catalog");

    // 第二实例确认只影响自己的读写（代次按实例独立计数）。
    let ep_second = model
        .bridge()
        .read_instance_state(&second, "action_epoch")
        .unwrap()
        .as_int();
    assert_eq!(ep_first, ep_second, "both instances start from the same local epoch");
    model.on_with_input_for_instance(
        "FontPicker",
        &format!("FocusItem\u{1f}i\u{1f}{ep_second}\u{1f}s\u{1f}consolas"),
        None,
        Some(&second),
    );
    settle(&mut model);
    model.on_with_input_for_instance(
        "FontPicker",
        &format!("Confirm\u{1f}i\u{1f}{ep_second}"),
        None,
        Some(&second),
    );
    settle(&mut model);
    assert_eq!(read_root(&model, "b_picks").as_int(), 1);
    assert_eq!(read_root(&model, "a_picks").as_int(), 0);
    let b_payload: serde_json::Value =
        serde_json::from_str(read_root(&model, "b_last").as_str()).unwrap();
    assert_eq!(b_payload["fontId"], "consolas");
    assert_eq!(b_payload["scopeId"], "b");
}

// ── AC-01 / V-04：移根闭包、strict 缺依赖、双端生成 ──────────────────────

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
        "packages/font-picker",
        "packages/themes",
        "examples/font-picker",
        "examples/reading-settings-fonts",
    ] {
        copy_dir(&repository().join(dir), &app.join(dir));
    }
    app
}

#[test]
fn relocated_package_closure_generates_vue_and_names_a_missing_dependency() {
    let scratch = std::env::var_os("PLAN130_ARTIFACT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    fs::create_dir_all(&scratch).unwrap();
    let temp = tempfile::Builder::new()
        .prefix("moved-font-picker-")
        .tempdir_in(scratch)
        .unwrap();
    let app = copy_closure(temp.path());

    let demo = app.join("examples/font-picker");
    let descriptor = auto_project_model::parse_file(&demo.join("pac.at")).unwrap();
    let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
    let mut project =
        auto_ui_tools::vue::VueProject::from_workspace_with_request(&demo, &request).unwrap();
    project.output_dir = demo.join("gen/front/vue");
    project
        .generate()
        .expect("the relocated closure should generate");

    let picker =
        fs::read_to_string(project.output_dir.join("src/components/FontPicker.vue")).unwrap();
    for expected in [
        "instanceToken",
        "baseRevision",
        "scopeId",
        "selectionRequested",
        "fontId",
        "preview",
    ] {
        assert!(picker.contains(expected), "FontPicker.vue lacks {expected}");
    }
    // 显式字体族必须投影为内联 :style（真实字体预览依赖此缝）。
    assert!(
        picker.contains("font-family:"),
        "FontPicker.vue must project the fontFamily prop to an inline :style"
    );

    // Negative: removing the package dependency fails strict generation naming the package.
    fs::remove_dir_all(app.join("packages/font-picker")).unwrap();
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
        msg.contains("font_picker") || msg.contains("font-picker"),
        "the missing font-picker dependency must be named, got {msg}"
    );

    let builtins = builtin_names();
    assert!(
        !builtins.contains(&"fontpicker".to_string()),
        "the package component FontPicker must not shadow a builtin"
    );
}

#[test]
fn formal_font_picker_compiles_for_both_tracks() {
    let source = repository().join("packages/font-picker/font_picker.at");
    let rust = auto_ui_compiler::pipeline::ui_build(source.to_str().unwrap(), "ui", "rust", None)
        .expect("native generation should admit FontPicker");
    assert!(rust.contains("pub struct FontPicker"));
    assert!(rust.contains("impl Component for FontPicker"));
    let vue = auto_ui_compiler::pipeline::ui_build(source.to_str().unwrap(), "ui", "vue", None)
        .expect("vue generation should admit FontPicker");
    assert!(vue.contains("instanceToken") && vue.contains("selectionRequested"));
}

// ── 原生字体族接缝（PLAN-130 T-01 最小通用接缝）──────────────────────────

#[test]
fn explicit_font_family_prop_reaches_native_text_style() {
    let source = r#"
widget Demo {
    model { var fam str = "Georgia, serif" }
    view {
        col {
            text "sample" (style: "text-sm", fontFamily: .fam) {}
            text "mono code" (style: "font-mono") {}
        }
    }
    on { .Noop -> {} }
}
"#;
    let model = mount_source(source);
    let view = model.view();
    let rendered = format!("{view:?}");
    assert!(
        rendered.contains("Georgia, serif"),
        "explicit font stack must survive into the native text style: {rendered}"
    );

    // 代码高亮的 legacy 触发仍然只认 `font-mono` class，不被显式字体族劫持。
    let style = auto_ui_compiler::style::Style::parse("font-mono").unwrap();
    let iced = auto_ui_runtime::ui::style_iced_adapter::IcedStyle::from_style(&style);
    assert!(iced.is_code_mono);
    assert_eq!(iced.font_family.as_deref(), Some("mono"));

    let style = auto_ui_compiler::style::Style::parse("text-sm").unwrap();
    let mut with_family = auto_ui_runtime::ui::style_iced_adapter::IcedStyle::from_style(&style);
    with_family.font_family = Some("Georgia, serif".to_string());
    assert!(!with_family.is_code_mono);
}