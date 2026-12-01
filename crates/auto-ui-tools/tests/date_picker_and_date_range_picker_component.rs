// PLAN-128 T-05 tools gate: DatePicker / DateRangePicker formal component.
//
// * V-01 同源日期运算（VM 轨）：闰日、相邻日、加减天数、星期、周起始月格。
// * V-02 组件模型：单日期/范围的正反例——无效/越界/半空/反序零事件，
//   相同值不重复通知，清空经 allowClear，键盘逐日/逐周，外部变化废弃草稿，
//   配置错误具名且只通知一次，多实例身份独立。
// * AC-01 移根导入：示例 + 包复制到第二绝对根后 Vue 闭包可生成，native
//   轨两组件可编译；缺依赖在 strict 下具名失败。

use auto_lang_core::{parser::Parser, session::CompilerSession};
use auto_ui_runtime::ui::{
    component::Component, dynamic::DynamicComponent, widget_registry::WidgetRegistry,
};
use auto_val::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const DEMO: &str = "examples/date-picker";
const PACKAGE_FILES: [&str; 5] = [
    "package.at",
    "pac.at",
    "date_util.at",
    "date_picker.at",
    "date_range_picker.at",
];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn package_utils() -> String {
    fs::read_to_string(repository().join("packages/date-picker/date_util.at")).unwrap()
}

fn strip_imports(source: &str) -> String {
    source
        .lines()
        .filter(|line| !(line.starts_with("use date_util:") || line.starts_with("use auto.json")))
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
    let single = fs::read_to_string(repository().join("packages/date-picker/date_picker.at")).unwrap();
    let range =
        fs::read_to_string(repository().join("packages/date-picker/date_range_picker.at")).unwrap();
    mount_source(&format!(
        "{}\n{}\n{}\n{}",
        package_utils(),
        consumer,
        strip_imports(&single),
        strip_imports(&range)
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
    let value = read(model, kind, field);
    match value {
        Value::Int(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        other => other.as_str().to_string(),
    }
}

/// 与真实帧循环同序：先重建视图把根状态重新播种为子组件 props，再派发。
fn tick(model: &mut DynamicComponent, kind: &str) {
    let id = identity(model, kind);
    let _ = model.view();
    model.on_with_input_for_instance(kind, "Tick", None, Some(&id));
}

fn send(model: &mut DynamicComponent, kind: &str, event: &str, args: &[&str]) {
    let id = identity(model, kind);
    let _ = model.view();
    let mut encoded = event.to_string();
    for arg in args {
        encoded.push_str("\u{1f}s\u{1f}");
        encoded.push_str(arg);
    }
    model.on_with_input_for_instance(kind, &encoded, None, Some(&id));
}

fn payload(model: &DynamicComponent, field: &str) -> serde_json::Value {
    let raw = read_root(model, field);
    assert_ne!(raw.as_str(), "", "no {field} payload was emitted");
    serde_json::from_str(raw.as_str()).unwrap()
}

fn consumer(props: &str, extra: &str) -> String {
    format!(
        r#"
widget App {{
    msg {{ Changed(str), Range(str), ErrSink(str), Count }}
    model {{
        var date_value str = "2024-02-29"
        var rev_date int = 0
        var start_value str = ""
        var end_value str = ""
        var rev_range int = 0
        var min_date str = ""
        var max_date str = ""
        var today str = "2024-02-14"
        var allow_clear bool = true
        var week_start str = "sun"
        var disabled_all bool = false
        var read_only_all bool = false
        var last_changed str = ""
        var last_range str = ""
        var last_error str = ""
        var errors int = 0
    }}
    view {{
        col {{
            DatePicker (value: .date_value, minDate: .min_date, maxDate: .max_date, today: .today,
                revision: .rev_date, allowClear: .allow_clear, weekStart: .week_start,
                disabled: .disabled_all, readOnly: .read_only_all, {props}
                onchanged: .Changed, onerror: .ErrSink) {{}}
            DateRangePicker (startDate: .start_value, endDate: .end_value, minDate: .min_date,
                maxDate: .max_date, today: .today, revision: .rev_range, allowClear: .allow_clear,
                weekStart: .week_start, disabled: .disabled_all, readOnly: .read_only_all,
                onchanged: .Range, onerror: .ErrSink) {{}}
        }}
    }}
    on {{
        .Changed(payload) -> {{ .last_changed = payload }}
        .Range(payload) -> {{ .last_range = payload }}
        .ErrSink(payload) -> {{ .last_error = payload; .errors = .errors + 1 }}
        {extra}
    }}
}}
"#
    )
}

fn base_consumer() -> String {
    consumer("", "")
}

/// 应用侧应用 payload：写回值并递增修订（与示例同一受控回路）。
fn apply(model: &mut DynamicComponent, field: &str, value: &str, revision: &str) {
    model.write_state(field, Value::str(value)).unwrap();
    let current = read_root(model, revision).as_int();
    model
        .write_state(revision, Value::Int(current + 1))
        .unwrap();
}

// ── V-01：同源日期运算（VM 轨） ─────────────────────────────────────────

#[test]
fn date_math_is_gregorian_leap_aware_and_week_start_aware() {
    let consumer = r#"
widget Probe {
    msg { Run }
    model {
        var leap2000 str = ""
        var leap1900 str = ""
        var leap2023 str = ""
        var bad_text str = ""
        var adjacent str = ""
        var plus_two str = ""
        var weekday str = ""
        var roundtrip str = ""
        var year_one str = ""
        var clamped str = ""
        var first_sun str = ""
        var first_mon str = ""
        var first_sun_dec str = ""
        var grid_len str = ""
        var last_cell str = ""
        var in_range str = ""
        var out_range str = ""
    }
    view { col { text .leap2000 { } } }
    on {
        .Run -> {
            .leap2000 = date_valid("2000-02-29").to_string()
            .leap1900 = date_valid("1900-02-29").to_string()
            .leap2023 = date_valid("2023-02-29").to_string()
            .bad_text = date_valid("2024-2-9").to_string()
            .adjacent = (to_serial("2025-01-01") - to_serial("2024-12-31")).to_string()
            .plus_two = add_days("2024-02-28", 2)
            .weekday = weekday_of(2024, 2, 29).to_string()
            .roundtrip = from_serial(to_serial("2024-03-01"))
            .year_one = format_date(1, 1, 1)
            .clamped = add_days("9999-12-31", 5)
            var grid_sun = build_grid(2024, 2, "sun", "", "", "", "", "", "")
            var grid_mon = build_grid(2024, 2, "mon", "", "", "", "", "", "")
            var grid_dec = build_grid(2024, 12, "sun", "", "", "", "", "", "")
            .first_sun = grid_sun[0].date
            .first_mon = grid_mon[0].date
            .first_sun_dec = grid_dec[0].date
            .grid_len = grid_sun.len().to_string()
            .last_cell = grid_sun[41].date
            .in_range = in_bounds("2024-02-28", "2024-02-28", "2024-03-01").to_string()
            .out_range = in_bounds("2024-03-02", "2024-02-28", "2024-03-01").to_string()
        }
    }
}
"#;
    let mut model = mount_source(&format!("{}\n{}", package_utils(), consumer));
    // Probe is the root widget here: dispatch its handler directly.
    model.on_with_input_for_instance("Probe", "Run", None, None);
    let _ = model.view();
    let root = |field: &str| read_root(&model, field).as_str().to_string();
    assert_eq!(root("leap2000"), "true");
    assert_eq!(root("leap1900"), "false");
    assert_eq!(root("leap2023"), "false");
    assert_eq!(root("bad_text"), "false", "only canonical YYYY-MM-DD parses");
    assert_eq!(root("adjacent"), "1", "2024-12-31 -> 2025-01-01 are adjacent days");
    assert_eq!(root("plus_two"), "2024-03-01", "crosses the leap day");
    assert_eq!(root("weekday"), "4", "2024-02-29 is a Thursday");
    assert_eq!(root("roundtrip"), "2024-03-01");
    assert_eq!(root("year_one"), "0001-01-01");
    assert_eq!(root("clamped"), "9999-12-31", "navigation stops at the gregorian edge");
    assert_eq!(root("first_sun"), "2024-01-28");
    assert_eq!(root("first_mon"), "2024-01-29");
    assert_eq!(root("first_sun_dec"), "2024-12-01", "December 2024 starts on a Sunday");
    assert_eq!(root("grid_len"), "42");
    assert_eq!(root("last_cell"), "2024-03-09");
    assert_eq!(root("in_range"), "true", "bounds are inclusive");
    assert_eq!(root("out_range"), "false");
}

// ── V-02：单日期 ─────────────────────────────────────────────────────────

#[test]
fn single_date_commits_once_and_rejects_invalid_or_out_of_range_text() {
    let mut model = mount_picker(&base_consumer());
    tick(&mut model, "DatePicker");
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-02-29", "seeded from value");
    assert_eq!(text(&model, "DatePicker", "view_year"), "2024");

    // 1900-02-29 / 2023-02-29 do not exist: input error, zero events.
    for bad in ["2023-02-29", "1900-02-29", "2024-2-9", "not-a-date"] {
        send(&mut model, "DatePicker", "Edit", &[bad]);
        send(&mut model, "DatePicker", "Apply", &[]);
        assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(0), "{bad} must not emit");
        assert_ne!(text(&model, "DatePicker", "input_err"), "", "{bad} needs an error");
    }
    assert_eq!(read_root(&model, "last_changed"), Value::str(""));

    // Empty draft: named error, zero events.
    send(&mut model, "DatePicker", "Edit", &[""]);
    send(&mut model, "DatePicker", "Apply", &[]);
    assert_eq!(text(&model, "DatePicker", "input_err"), "请输入日期");

    // 2000-02-29 commits exactly once with identity and base revision.
    send(&mut model, "DatePicker", "Edit", &["2000-02-29"]);
    send(&mut model, "DatePicker", "Apply", &[]);
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(1));
    assert_eq!(read(&model, "DatePicker", "pending"), Value::Bool(true));
    let first = payload(&model, "last_changed");
    assert_eq!(first["value"], "2000-02-29");
    assert_eq!(first["action"], "set");
    assert_eq!(first["baseRevision"], 0);
    assert_eq!(first["seq"], 1);
    let token = first["instanceToken"].as_str().unwrap().to_string();
    assert!(!token.is_empty());

    // The pending lock blocks a second commit of the same draft.
    send(&mut model, "DatePicker", "Apply", &[]);
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(1));

    // The app applies and bumps the revision. The user types a new draft in the
    // same window, before the component has re-baselined: the fresh draft must
    // survive (the applied value is recognised as the confirmation, not as an
    // external replacement).
    apply(&mut model, "date_value", "2000-02-29", "rev_date");
    send(&mut model, "DatePicker", "Edit", &["2024-03-01"]);
    tick(&mut model, "DatePicker");
    assert_eq!(read(&model, "DatePicker", "pending"), Value::Bool(false));
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-03-01");
    assert_eq!(text(&model, "DatePicker", "base_value"), "2000-02-29");
    assert_eq!(text(&model, "DatePicker", "base_revision"), "1");

    // Confirming the already-held value is silent.
    send(&mut model, "DatePicker", "Edit", &["2000-02-29"]);
    send(&mut model, "DatePicker", "Apply", &[]);
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(1));

    // Clear goes through allowClear and sends the empty value.
    send(&mut model, "DatePicker", "Clear", &[]);
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(2));
    let cleared = payload(&model, "last_changed");
    assert_eq!(cleared["action"], "clear");
    assert_eq!(cleared["value"], "");
    assert_eq!(cleared["instanceToken"], token, "identity is stable across redraws");
    apply(&mut model, "date_value", "", "rev_date");
    // A fast follow-up (type + confirm before the next Tick) must not be
    // swallowed by the request lock of the already-applied clear.
    send(&mut model, "DatePicker", "Edit", &["2024-03-05"]);
    send(&mut model, "DatePicker", "Apply", &[]);
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(3), "the in-handler unlock must admit the next confirm");
    assert_eq!(payload(&model, "last_changed")["value"], "2024-03-05");
    apply(&mut model, "date_value", "2024-03-05", "rev_date");
    tick(&mut model, "DatePicker");
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-03-05");

    // allowClear=false removes the clear path entirely.
    model.write_state("allow_clear", Value::Bool(false)).unwrap();
    model.write_state("date_value", Value::str("2024-01-05")).unwrap();
    model.write_state("rev_date", Value::Int(5)).unwrap();
    tick(&mut model, "DatePicker");
    send(&mut model, "DatePicker", "Clear", &[]);
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(3));
}

#[test]
fn single_date_bounds_cancel_and_external_update_discard_stale_drafts() {
    let mut model = mount_picker(&base_consumer());
    tick(&mut model, "DatePicker");
    model
        .write_state("min_date", Value::str("2024-02-10"))
        .unwrap();
    model
        .write_state("max_date", Value::str("2024-03-15"))
        .unwrap();
    tick(&mut model, "DatePicker");

    // Out of range is a named input error with zero events.
    send(&mut model, "DatePicker", "Edit", &["2024-03-16"]);
    send(&mut model, "DatePicker", "Apply", &[]);
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(0));
    assert_eq!(text(&model, "DatePicker", "input_err"), "日期超出允许范围");

    // Picking an out-of-range day does not touch the draft.
    send(&mut model, "DatePicker", "PickDay", &["2024-02-01"]);
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-03-16");

    // Cancel restores the held value and closes.
    send(&mut model, "DatePicker", "Toggle", &[]);
    assert_eq!(read(&model, "DatePicker", "open"), Value::Bool(true));
    send(&mut model, "DatePicker", "Cancel", &[]);
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-02-29");
    assert_eq!(read(&model, "DatePicker", "open"), Value::Bool(false));

    // Drop the bounds, then an external revision + value change discards the typed draft.
    model.write_state("min_date", Value::str("")).unwrap();
    model.write_state("max_date", Value::str("")).unwrap();
    tick(&mut model, "DatePicker");
    send(&mut model, "DatePicker", "Edit", &["2024-02-20"]);
    model.write_state("date_value", Value::str("2025-01-01")).unwrap();
    model.write_state("rev_date", Value::Int(9)).unwrap();
    tick(&mut model, "DatePicker");
    assert_eq!(text(&model, "DatePicker", "draft"), "2025-01-01");
    assert_eq!(text(&model, "DatePicker", "view_year"), "2025");

    // A pending request is abandoned when the app replaces the value instead.
    send(&mut model, "DatePicker", "Edit", &["2025-01-02"]);
    send(&mut model, "DatePicker", "Apply", &[]);
    assert_eq!(read(&model, "DatePicker", "pending"), Value::Bool(true));
    model.write_state("date_value", Value::str("2025-06-01")).unwrap();
    model.write_state("rev_date", Value::Int(10)).unwrap();
    tick(&mut model, "DatePicker");
    assert_eq!(read(&model, "DatePicker", "pending"), Value::Bool(false));
    assert_eq!(text(&model, "DatePicker", "draft"), "2025-06-01");
    send(&mut model, "DatePicker", "Apply", &[]);
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(1), "stale action is not replayed");

    // Same revision, but the held value really changed: still a discard.
    model.write_state("date_value", Value::str("2025-06-02")).unwrap();
    tick(&mut model, "DatePicker");
    assert_eq!(text(&model, "DatePicker", "draft"), "2025-06-02");
    assert_eq!(text(&model, "DatePicker", "base_revision"), "10");
}

#[test]
fn keyboard_moves_one_day_one_week_and_commits_only_valid_drafts() {
    let mut model = mount_picker(&base_consumer());
    tick(&mut model, "DatePicker");

    // Left/Right move one day, Up/Down one week; the focused anchor keeps
    // moving along the cursor.
    send(&mut model, "DatePicker", "Key", &["2024-02-28", "right"]);
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-02-29");
    send(&mut model, "DatePicker", "Key", &["2024-02-28", "right"]);
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-03-01");
    assert_eq!(text(&model, "DatePicker", "view_month"), "2", "adjacent-month filler stays in view");
    send(&mut model, "DatePicker", "Key", &["2024-02-28", "down"]);
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-03-08");
    assert_eq!(text(&model, "DatePicker", "view_month"), "2", "the 42-cell window still shows 03-08");
    send(&mut model, "DatePicker", "Key", &["2024-02-28", "down"]);
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-03-15");
    assert_eq!(text(&model, "DatePicker", "view_month"), "3", "leaving the 42 cells shifts the month");
    send(&mut model, "DatePicker", "Key", &["2024-02-28", "down"]);
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-03-22");
    send(&mut model, "DatePicker", "Key", &["2024-02-28", "up"]);
    send(&mut model, "DatePicker", "Key", &["2024-02-28", "up"]);
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-03-08");
    send(&mut model, "DatePicker", "Key", &["2024-02-28", "up"]);
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-03-01");
    send(&mut model, "DatePicker", "Key", &["2024-02-28", "left"]);
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-02-29");
    send(&mut model, "DatePicker", "Key", &["2024-02-28", "left"]);
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-02-28");
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(0), "arrows never commit");

    // Enter commits the moved draft exactly once.
    send(&mut model, "DatePicker", "Key", &["2024-02-28", "enter"]);
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(1));
    assert_eq!(payload(&model, "last_changed")["value"], "2024-02-28");

    // Bounds stop the cursor at the edges (inclusive) with zero events.
    model.write_state("date_value", Value::str("2024-03-01")).unwrap();
    model.write_state("rev_date", Value::Int(3)).unwrap();
    model
        .write_state("min_date", Value::str("2024-03-01"))
        .unwrap();
    model
        .write_state("max_date", Value::str("2024-03-10"))
        .unwrap();
    tick(&mut model, "DatePicker");
    send(&mut model, "DatePicker", "Key", &["2024-03-01", "left"]);
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-03-01");
    send(&mut model, "DatePicker", "Key", &["2024-03-10", "down"]);
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-03-01");
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(1));

    // Month navigation stops at the configured bounds.
    send(&mut model, "DatePicker", "PrevMonth", &[]);
    assert_eq!(text(&model, "DatePicker", "view_month"), "3");
    model
        .write_state("max_date", Value::str("2024-03-31"))
        .unwrap();
    tick(&mut model, "DatePicker");
    send(&mut model, "DatePicker", "NextMonth", &[]);
    assert_eq!(text(&model, "DatePicker", "view_month"), "3");
}

// ── V-02：日期范围 ───────────────────────────────────────────────────────

#[test]
fn range_picks_in_order_and_blocks_half_reverse_or_out_of_range() {
    let mut model = mount_picker(&base_consumer());
    tick(&mut model, "DateRangePicker");

    // The first pick only sets the start: no business write.
    send(&mut model, "DateRangePicker", "PickDay", &["2024-02-28"]);
    assert_eq!(read(&model, "DateRangePicker", "seq"), Value::Int(0));
    assert_eq!(text(&model, "DateRangePicker", "draft_start"), "2024-02-28");
    assert_eq!(text(&model, "DateRangePicker", "draft_end"), "");
    send(&mut model, "DateRangePicker", "Apply", &[]);
    assert_eq!(read(&model, "DateRangePicker", "seq"), Value::Int(0), "half range never commits");
    assert_eq!(text(&model, "DateRangePicker", "input_err"), "请填写开始和结束日期");

    // Picking an earlier date as the second click orders the two ends.
    send(&mut model, "DateRangePicker", "PickDay", &["2024-02-20"]);
    assert_eq!(text(&model, "DateRangePicker", "draft_start"), "2024-02-20");
    assert_eq!(text(&model, "DateRangePicker", "draft_end"), "2024-02-28");
    send(&mut model, "DateRangePicker", "Apply", &[]);
    assert_eq!(read(&model, "DateRangePicker", "seq"), Value::Int(1));
    let first = payload(&model, "last_range");
    assert_eq!(first["startDate"], "2024-02-20");
    assert_eq!(first["endDate"], "2024-02-28");
    assert_eq!(first["action"], "set");
    apply(&mut model, "start_value", "2024-02-20", "rev_range");
    model
        .write_state("end_value", Value::str("2024-02-28"))
        .unwrap();
    tick(&mut model, "DateRangePicker");
    assert_eq!(read(&model, "DateRangePicker", "pending"), Value::Bool(false));

    // Typed reverse order keeps the draft and names the error.
    send(&mut model, "DateRangePicker", "EditStart", &["2024-05-01"]);
    send(&mut model, "DateRangePicker", "EditEnd", &["2024-01-01"]);
    send(&mut model, "DateRangePicker", "Apply", &[]);
    assert_eq!(read(&model, "DateRangePicker", "seq"), Value::Int(1));
    assert_eq!(text(&model, "DateRangePicker", "input_err"), "开始日期不能晚于结束日期");
    assert_eq!(text(&model, "DateRangePicker", "draft_start"), "2024-05-01");

    // Out of range end: zero events.
    model
        .write_state("max_date", Value::str("2024-03-15"))
        .unwrap();
    tick(&mut model, "DateRangePicker");
    send(&mut model, "DateRangePicker", "EditStart", &["2024-03-01"]);
    send(&mut model, "DateRangePicker", "EditEnd", &["2024-03-16"]);
    send(&mut model, "DateRangePicker", "Apply", &[]);
    assert_eq!(read(&model, "DateRangePicker", "seq"), Value::Int(1));
    assert_eq!(text(&model, "DateRangePicker", "input_err"), "日期超出允许范围");

    // Keyboard: arrows move the cursor, Enter picks like a click; the
    // cursor stops at maxDate (2024-03-15) instead of stepping past it.
    send(&mut model, "DateRangePicker", "Cancel", &[]);
    send(&mut model, "DateRangePicker", "Key", &["2024-03-01", "down"]);
    send(&mut model, "DateRangePicker", "Key", &["2024-03-01", "enter"]);
    assert_eq!(text(&model, "DateRangePicker", "draft_start"), "2024-03-08");
    send(&mut model, "DateRangePicker", "Key", &["2024-03-01", "down"]);
    assert_eq!(text(&model, "DateRangePicker", "cursor"), "2024-03-15");
    send(&mut model, "DateRangePicker", "Key", &["2024-03-01", "down"]);
    assert_eq!(text(&model, "DateRangePicker", "cursor"), "2024-03-15", "bounded");
    send(&mut model, "DateRangePicker", "Key", &["2024-03-01", "enter"]);
    assert_eq!(text(&model, "DateRangePicker", "draft_end"), "2024-03-15");

    // Clear sends both ends empty through allowClear.
    send(&mut model, "DateRangePicker", "Clear", &[]);
    assert_eq!(read(&model, "DateRangePicker", "seq"), Value::Int(2));
    let cleared = payload(&model, "last_range");
    assert_eq!(cleared["action"], "clear");
    assert_eq!(cleared["startDate"], "");
    assert_eq!(cleared["endDate"], "");
}

// ── 配置、身份与锁定 ─────────────────────────────────────────────────────

#[test]
fn config_errors_are_named_lock_editing_and_notify_once() {
    let mut model = mount_picker(&base_consumer());
    tick(&mut model, "DatePicker");
    tick(&mut model, "DateRangePicker");
    assert_eq!(read_root(&model, "errors"), Value::Int(0));

    // min > max is a configuration error for both pickers.
    model
        .write_state("min_date", Value::str("2024-03-15"))
        .unwrap();
    model
        .write_state("max_date", Value::str("2024-02-10"))
        .unwrap();
    for _ in 0..5 {
        tick(&mut model, "DatePicker");
        tick(&mut model, "DateRangePicker");
    }
    assert_eq!(text(&model, "DatePicker", "config_code"), "min-after-max");
    assert_eq!(
        text(&model, "DatePicker", "config_message"),
        "date-picker: minDate 不能晚于 maxDate"
    );
    assert_eq!(read_root(&model, "errors"), Value::Int(2), "each instance notifies exactly once");
    let error = payload(&model, "last_error");
    assert_eq!(error["code"], "min-after-max");

    // Locked pickers drop edits and never emit.
    send(&mut model, "DatePicker", "Edit", &["2024-02-20"]);
    send(&mut model, "DatePicker", "Apply", &[]);
    send(&mut model, "DateRangePicker", "PickDay", &["2024-02-20"]);
    send(&mut model, "DateRangePicker", "Apply", &[]);
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(0));
    assert_eq!(read(&model, "DateRangePicker", "seq"), Value::Int(0));

    // Repairing the configuration clears the error without another notice.
    model.write_state("max_date", Value::str("2024-04-10")).unwrap();
    tick(&mut model, "DatePicker");
    tick(&mut model, "DateRangePicker");
    assert_eq!(text(&model, "DatePicker", "config_code"), "");
    assert_eq!(read_root(&model, "errors"), Value::Int(2));

    // An invalid controlled value is a configuration error too.
    model
        .write_state("date_value", Value::str("2023-02-29"))
        .unwrap();
    tick(&mut model, "DatePicker");
    assert_eq!(text(&model, "DatePicker", "config_code"), "invalid-value");
    model.write_state("date_value", Value::str("2024-02-29")).unwrap();
    tick(&mut model, "DatePicker");

    // disabled / readOnly block every mutating path.
    model.write_state("disabled_all", Value::Bool(true)).unwrap();
    tick(&mut model, "DatePicker");
    send(&mut model, "DatePicker", "Edit", &["2024-02-20"]);
    send(&mut model, "DatePicker", "Clear", &[]);
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(0));
    model.write_state("disabled_all", Value::Bool(false)).unwrap();
    model.write_state("read_only_all", Value::Bool(true)).unwrap();
    tick(&mut model, "DatePicker");
    send(&mut model, "DatePicker", "Edit", &["2024-02-20"]);
    send(&mut model, "DatePicker", "Apply", &[]);
    assert_eq!(read(&model, "DatePicker", "seq"), Value::Int(0));
    assert_eq!(text(&model, "DatePicker", "draft"), "2024-02-29");

    // The two instances carry distinct identities.
    let single = identity(&model, "DatePicker");
    let range = identity(&model, "DateRangePicker");
    assert_ne!(single, range);
    assert_ne!(text(&model, "DatePicker", "instance_token"), "");
    assert_ne!(
        text(&model, "DatePicker", "instance_token"),
        text(&model, "DateRangePicker", "instance_token")
    );
}

// ── AC-01：移根导入、双生成器与缺依赖负例 ──────────────────────────────

fn copy_closure(root: &Path) -> PathBuf {
    let app = root.join(DEMO);
    fs::create_dir_all(app.join("src/front")).unwrap();
    for file in ["pac.at", "src/front/app.at"] {
        fs::copy(repository().join(DEMO).join(file), app.join(file)).unwrap();
    }
    let package = root.join("packages/date-picker");
    fs::create_dir_all(&package).unwrap();
    for file in PACKAGE_FILES {
        fs::copy(
            repository().join("packages/date-picker").join(file),
            package.join(file),
        )
        .unwrap();
    }
    let themes = root.join("packages/themes");
    fs::create_dir_all(&themes).unwrap();
    for file in fs::read_dir(repository().join("packages/themes")).unwrap() {
        let file = file.unwrap().path();
        if file.is_file() {
            fs::copy(&file, themes.join(file.file_name().unwrap())).unwrap();
        }
    }
    app
}

/// 内置名取 element 名、tag 与 aliases 的折叠形（去非字母数字、小写），只按
/// 整名比较——`date-picker-trigger` 与 `DatePicker` 不是同名。
fn builtin_names() -> Vec<String> {
    let aura = fs::read_to_string(repository().join("crates/auto-ui-compiler/schema/aura.at")).unwrap();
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
    assert!(builtins.contains(&"datepickertrigger".to_string()), "builtin scan must see date-picker-trigger");
    for name in ["DatePicker", "DateRangePicker"] {
        let folded = name.to_lowercase();
        assert!(
            !builtins.contains(&folded),
            "the package component {name} must not shadow a builtin"
        );
    }
}

#[test]
fn relocated_package_closure_generates_vue_and_names_a_missing_dependency() {
    let scratch = std::env::var_os("PLAN128_ARTIFACT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    fs::create_dir_all(&scratch).unwrap();
    let temp = tempfile::Builder::new()
        .prefix("moved-date-picker-")
        .tempdir_in(scratch)
        .unwrap();
    let app = copy_closure(temp.path());

    let descriptor = auto_project_model::parse_file(&app.join("pac.at")).unwrap();
    let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
    let mut project =
        auto_ui_tools::vue::VueProject::from_workspace_with_request(&app, &request).unwrap();
    project.output_dir = app.join("gen/front/vue");
    project.generate().expect("the relocated closure should generate");
    let single = fs::read_to_string(project.output_dir.join("src/components/DatePicker.vue")).unwrap();
    let range = fs::read_to_string(
        project
            .output_dir
            .join("src/components/DateRangePicker.vue"),
    )
    .unwrap();
    for expected in [
        "isComposing",
        "@keydown.left.self.prevent",
        "@keydown.down.self.prevent",
        ":class=\"c.style\"",
        "instanceToken",
        "baseRevision",
    ] {
        assert!(single.contains(expected), "DatePicker.vue lacks {expected}");
        assert!(range.contains(expected), "DateRangePicker.vue lacks {expected}");
    }
    assert!(single.contains("'set'") && single.contains("'clear'"));
    assert!(range.contains("startDate") && range.contains("endDate"));
    let manifest = fs::read_to_string(project.output_dir.join("package.json")).unwrap();
    assert!(manifest.contains("lucide-vue-next"));

    // X-01 negative: without the declared dependency, strict generation fails
    // by naming the package instead of picking up another checkout's copy.
    fs::remove_dir_all(temp.path().join("packages/date-picker")).unwrap();
    let strict = auto_ui_tools::tool_ops::GenerateOptions {
        strict: Some(true),
        ..Default::default()
    };
    let result = auto_ui_tools::tool_ops::generate_report_with(&request, &strict);
    let text = match &result {
        Err(error) => format!("{error}"),
        Ok(report) => format!("{report:?}"),
    };
    assert!(
        text.contains("date_picker") || text.contains("date-picker"),
        "the missing date picker dependency must be named, got {text}"
    );
    check_compatibility_names();
}

#[test]
fn formal_components_compile_for_the_native_track() {
    for (file, component) in [
        ("date_picker.at", "DatePicker"),
        ("date_range_picker.at", "DateRangePicker"),
    ] {
        let source = repository().join("packages/date-picker").join(file);
        let rust = auto_ui_compiler::pipeline::ui_build(
            source.to_str().unwrap(),
            "ui",
            "rust",
            None,
        )
        .unwrap_or_else(|error| panic!("native generation should admit {component}: {error}"));
        assert!(rust.contains(&format!("pub struct {component}")));
        assert!(rust.contains(&format!("impl Component for {component}")));
        let vue = auto_ui_compiler::pipeline::ui_build(source.to_str().unwrap(), "ui", "vue", None)
            .unwrap_or_else(|error| panic!("vue generation should admit {component}: {error}"));
        assert!(vue.contains("instanceToken"));
    }
}
