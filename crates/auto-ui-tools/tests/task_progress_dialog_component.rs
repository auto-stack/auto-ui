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

fn package_sources() -> (String, String) {
    let package = repository().join("packages/task-progress");
    (
        fs::read_to_string(package.join("task_progress.at")).unwrap(),
        fs::read_to_string(package.join("task_progress_model.at")).unwrap(),
    )
}

const MODEL_IMPORT: &str = "use task_progress_model: tp_state_terminal, tp_config_code, tp_config_message, tp_results_code\n";

fn mount(consumer: &str) -> DynamicComponent {
    let (model, helpers) = package_sources();
    let source = format!(
        "{helpers}\n{consumer}\n{}",
        model.replace(MODEL_IMPORT, "")
    );
    mount_source(&source)
}

/// `declarations[0]` is the App widget that consumes the component under test.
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
    let mut component = DynamicComponent::with_registry_and_imports_from_decls(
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

fn instances(model: &DynamicComponent) -> Vec<String> {
    model.bridge().child_instance_identities_of_type("TaskProgressDialog")
}

/// Publish the App's props, then run the component's periodic handler once on
/// every mounted instance (the native/Vue event loop delivers it on a timer).
fn tick(model: &mut DynamicComponent) {
    let _ = model.view();
    for id in instances(model) {
        act_at(model, &id, "Tick", &[]);
    }
}

fn field_at(model: &DynamicComponent, id: &str, name: &str) -> Value {
    model.bridge().read_instance_state(id, name).unwrap()
}

fn field(model: &DynamicComponent, name: &str) -> Value {
    let ids = instances(model);
    assert_eq!(ids.len(), 1, "expected exactly one mounted instance");
    field_at(model, &ids[0], name)
}

fn set(model: &mut DynamicComponent, name: &str, value: Value) {
    model.write_state(name, value).unwrap();
    let _ = model.view();
}

/// Dispatch a component handler exactly as a queued user action would be
/// consumed, carrying the binding value that was current when it was queued.
/// The public dispatch path, with arguments encoded exactly as the rendered
/// `onclick: .Cancel(action_binding)` closure encodes them. It routes the
/// component's emitted messages to the consumer's handlers.
fn act_at(model: &mut DynamicComponent, id: &str, event: &str, args: &[Value]) {
    let dispatched = match args {
        [Value::Str(value)] => format!("{event}\u{1f}s\u{1f}{value}"),
        [] => event.to_string(),
        other => panic!("unsupported action arguments {other:?}"),
    };
    model.on_with_input_for_instance("TaskProgressDialog", &dispatched, None, Some(id));
    let _ = model.view();
}

fn act(model: &mut DynamicComponent, event: &str, args: &[Value]) {
    let ids = instances(model);
    assert_eq!(ids.len(), 1);
    act_at(model, &ids[0], event, args);
}

fn text(value: &Value) -> String {
    match value {
        Value::Str(text) => text.to_string(),
        other => panic!("expected a string, got {other:?}"),
    }
}

fn state_text(model: &DynamicComponent, name: &str) -> String {
    text(&model.read_state(name).unwrap())
}

fn int(model: &DynamicComponent, name: &str) -> i64 {
    match model.read_state(name).unwrap() {
        Value::Int(value) => value as i64,
        other => panic!("expected an int, got {other:?}"),
    }
}

fn json_state(model: &DynamicComponent, name: &str) -> serde_json::Value {
    serde_json::from_str(&state_text(model, name)).unwrap()
}

#[derive(Default, Clone, Copy)]
struct Props {
    task: Option<&'static str>,
    run: Option<&'static str>,
    revision: Option<i32>,
    state: Option<&'static str>,
    mode: Option<&'static str>,
    completed: Option<i32>,
    total: Option<i32>,
    succeeded: Option<i32>,
    failed: Option<i32>,
    skipped: Option<i32>,
    can_cancel: Option<bool>,
}

/// One consumer that owns the task snapshot and records every component
/// message. Application state stays on the App; the component only receives
/// the controlled props.
fn app_with(props: &Props, results: &str) -> String {
    let flag = |value: Option<bool>| value.unwrap_or(true).to_string();
    format!(
        r#"
widget App {{
    msg {{ Requested(str), Closed(str), Error(str) }}
    model {{
        var mounted bool = true
        var open bool = true
        var task str = "{}"
        var run str = "{}"
        var revision int = {}
        var state str = "{}"
        var mode str = "{}"
        var completed int = {}
        var total int = {}
        var succeeded int = {}
        var failed int = {}
        var skipped int = {}
        var results List = {results}
        // The owner's corrected detail window, published through the normal prop path.
        var results_ok List = [
            {{id: "R01", label: "校验 R01", state: "succeeded", message: "输出 2"}},
            {{id: "R06", label: "校验 R06", state: "failed", message: "R06 的值不是非空正整数"}}
        ]
        var use_ok bool = false
        var can_cancel bool = {}
        var cancel_pending bool = false
        var response str = ""
        var requests int = 0
        var last_request str = ""
        var closes int = 0
        var last_close str = ""
        var errors int = 0
        var last_error str = ""
    }}
    view {{
        col {{
            if .mounted {{
                TaskProgressDialog (open: .open, taskId: .task, runId: .run, snapshotRevision: .revision,
                    state: .state, mode: .mode, completed: .completed, total: .total,
                    succeeded: .succeeded, failed: .failed, skipped: .skipped, results: if .use_ok {{ .results_ok }} else {{ .results }},
                    canCancel: .can_cancel, cancelPending: .cancel_pending, response: .response,
                    oncancelRequested: .Requested, oncloseRequested: .Closed, onerror: .Error) {{}}
            }}
        }}
    }}
    on {{
        .Requested(payload) -> {{ .requests = .requests + 1; .last_request = payload }}
        .Closed(payload) -> {{ .closes = .closes + 1; .last_close = payload }}
        .Error(payload) -> {{ .errors = .errors + 1; .last_error = payload }}
    }}
}}
"#,
        props.task.unwrap_or("validation"),
        props.run.unwrap_or("run-8"),
        props.revision.unwrap_or(6),
        props.state.unwrap_or("running"),
        props.mode.unwrap_or("determinate"),
        props.completed.unwrap_or(6),
        props.total.unwrap_or(10),
        props.succeeded.unwrap_or(5),
        props.failed.unwrap_or(1),
        props.skipped.unwrap_or(0),
        flag(props.can_cancel),
    )
}

/// The §5 fixture snapshot: 6/10 with five successes and the R06 failure.
const FIXTURE_RESULTS: &str = r#"[
    {id: "R01", label: "校验 R01", state: "succeeded", message: "输出 2"},
    {id: "R06", label: "校验 R06", state: "failed", message: "R06 的值不是非空正整数"}
]"#;

fn mounted(props: &Props, results: &str) -> DynamicComponent {
    let mut model = mount(&app_with(props, results));
    tick(&mut model);
    model
}

fn running() -> DynamicComponent {
    mounted(&Props::default(), FIXTURE_RESULTS)
}

fn binding(model: &DynamicComponent) -> Value {
    field(model, "binding")
}

fn cancel(model: &mut DynamicComponent, queued: &Value) {
    act(model, "Cancel", std::slice::from_ref(queued));
}

fn close(model: &mut DynamicComponent, queued: &Value) {
    act(model, "Close", std::slice::from_ref(queued));
}

/// Cancel through the instance's current binding (a fresh user gesture).
fn cancel_now(model: &mut DynamicComponent) {
    let queued = binding(model);
    cancel(model, &queued);
}

/// Close through the instance's current binding (a fresh user gesture).
fn close_now(model: &mut DynamicComponent) {
    let queued = binding(model);
    close(model, &queued);
}

fn assert_valid_snapshot(model: &mut DynamicComponent, label: &str) {
    // Accepted control: the same instance acts once the configuration is legal.
    // A handler may observe a changed List prop one delivery late (documented
    // runtime behaviour), so the event loop gets a bounded number of ticks.
    for _ in 0..5 {
        if text(&field(model, "config_code")) == "" {
            break;
        }
        tick(model);
    }
    assert_eq!(text(&field(model, "config_code")), "", "{label}: correction must recover");
    cancel(model, &binding(model));
    assert_eq!(int(model, "requests"), 1);
}

/// J-05 / X-04: every illegal configuration is named, reported exactly once
/// and blocks the action until the owner corrects it.
#[test]
fn invalid_configurations_are_named_once_and_block_actions() {
    let duplicate = r#"[
        {id: "R01", label: "校验 R01", state: "succeeded", message: ""},
        {id: "R01", label: "校验 R01", state: "failed", message: ""}
    ]"#;
    let unknown_state = r#"[{id: "R01", label: "校验 R01", state: "done", message: ""}]"#;
    // (expected code, initial props, results, owner correction)
    let cases: Vec<(&str, Props, &str, Vec<(&str, Value)>)> = vec![
        ("completed-exceeds-total", Props { completed: Some(11), succeeded: Some(10), total: Some(10), ..Default::default() }, FIXTURE_RESULTS, vec![("completed", Value::Int(10)), ("failed", Value::Int(0))]),
        ("count-mismatch", Props { succeeded: Some(4), ..Default::default() }, FIXTURE_RESULTS, vec![("succeeded", Value::Int(5))]),
        ("duplicate-result-ids", Props::default(), duplicate, vec![("use_ok", Value::Bool(true)), ("revision", Value::Int(7))]),
        ("invalid-results", Props::default(), unknown_state, vec![("use_ok", Value::Bool(true)), ("revision", Value::Int(7))]),
        ("invalid-mode", Props { mode: Some("percent"), ..Default::default() }, FIXTURE_RESULTS, vec![("mode", Value::str("determinate"))]),
        ("invalid-state", Props { state: Some("paused"), ..Default::default() }, FIXTURE_RESULTS, vec![("state", Value::str("running"))]),
        ("invalid-total", Props { mode: Some("determinate"), completed: Some(0), total: Some(-1), succeeded: Some(0), failed: Some(0), ..Default::default() }, "[]", vec![("total", Value::Int(0))]),
        ("negative-count", Props { skipped: Some(-1), succeeded: Some(6), ..Default::default() }, FIXTURE_RESULTS, vec![("skipped", Value::Int(0)), ("succeeded", Value::Int(5))]),
        ("succeeded-with-failures", Props { state: Some("succeeded"), ..Default::default() }, FIXTURE_RESULTS, vec![("state", Value::str("running"))]),
        ("succeeded-incomplete", Props { state: Some("succeeded"), completed: Some(9), succeeded: Some(9), failed: Some(0), ..Default::default() }, FIXTURE_RESULTS, vec![("state", Value::str("running"))]),
    ];
    for (code, props, results, repair) in cases {
        let mut model = mounted(&props, results);
        let label = format!("case {code}");
        assert_eq!(text(&field(&model, "config_code")), code, "{label}");
        for _ in 0..3 {
            tick(&mut model);
        }
        assert_eq!(int(&model, "errors"), 1, "{label}: error must be reported once");
        let error = json_state(&model, "last_error");
        assert_eq!(error["code"], code, "{label}");
        assert_ne!(error["message"], "", "{label}: message is required");
        let stale = binding(&model);
        cancel(&mut model, &stale);
        close(&mut model, &stale);
        assert_eq!(int(&model, "requests"), 0, "{label}: cancel must be blocked");
        // A repeated illegal tick of the same configuration stays silent.
        for (name, value) in &repair {
            set(&mut model, name, value.clone());
        }
        assert_valid_snapshot(&mut model, &label);
        assert_eq!(int(&model, "errors"), 1, "{label}: recovery must not report again");
    }
}

/// J-01: the legal shapes carry no configuration error.
#[test]
fn legal_snapshots_stay_actionable() {
    let legal: Vec<(&str, Props, &str)> = vec![
        ("fixture 6/10", Props::default(), FIXTURE_RESULTS),
        ("indeterminate unknown total", Props { mode: Some("indeterminate"), total: Some(-1), completed: Some(3), succeeded: Some(3), failed: Some(0), ..Default::default() }, "[]"),
        ("empty running task", Props { completed: Some(0), total: Some(0), succeeded: Some(0), failed: Some(0), ..Default::default() }, "[]"),
        ("cancelling with skipped", Props { state: Some("cancelling"), skipped: Some(2), succeeded: Some(3), ..Default::default() }, "[]"),
    ];
    for (label, props, results) in legal {
        let mut model = mounted(&props, results);
        assert_eq!(text(&field(&model, "config_code")), "", "{label}");
        assert_eq!(int(&model, "errors"), 0, "{label}");
        cancel_now(&mut model);
        assert_eq!(int(&model, "requests"), 1, "{label}");
    }
    // A succeeded empty task is the one completed empty shape.
    let mut empty = mounted(
        &Props { state: Some("succeeded"), completed: Some(0), total: Some(0), succeeded: Some(0), failed: Some(0), ..Default::default() },
        "[]",
    );
    assert_eq!(text(&field(&empty, "config_code")), "");
    close_now(&mut empty);
    assert_eq!(int(&empty, "closes"), 1);
    assert_eq!(int(&empty, "requests"), 0, "a terminal task has no cancel action");
}

/// J-02 / J-03: one gesture is one request. The lock survives ordinary
/// progress and is released only by the owner's new snapshot or feedback.
#[test]
fn cancel_lock_holds_until_the_owner_responds() {
    let mut model = running();
    let token = text(&field(&model, "instance_token"));
    let queued = binding(&model);
    cancel(&mut model, &queued);
    let request = json_state(&model, "last_request");
    assert_eq!(int(&model, "requests"), 1);
    assert_eq!(request["instanceToken"], token);
    assert_eq!(request["seq"], 1i64);
    assert_eq!(request["taskId"], "validation");
    assert_eq!(request["runId"], "run-8");
    assert_eq!(request["baseRevision"], 6);

    // A repeated gesture before any response changes nothing.
    cancel(&mut model, &queued);
    assert_eq!(int(&model, "requests"), 1);

    // Ordinary progress neither retires the binding nor releases the lock.
    set(&mut model, "revision", Value::Int(7));
    set(&mut model, "completed", Value::Int(7));
    set(&mut model, "succeeded", Value::Int(6));
    tick(&mut model);
    assert_eq!(binding(&model), queued, "progress must keep the action binding");
    assert_eq!(field(&model, "cancel_locked"), Value::Bool(true));
    cancel(&mut model, &queued);
    assert_eq!(int(&model, "requests"), 1, "progress must not unlock a second request");

    // The owner acknowledges through its snapshot, not through a callback.
    set(&mut model, "cancel_pending", Value::Bool(true));
    set(&mut model, "state", Value::str("cancelling"));
    tick(&mut model);
    cancel_now(&mut model);
    assert_eq!(int(&model, "requests"), 1);

    set(&mut model, "state", Value::str("cancelled"));
    set(&mut model, "cancel_pending", Value::Bool(false));
    tick(&mut model);
    cancel_now(&mut model);
    assert_eq!(int(&model, "requests"), 1, "a cancelled task cannot be cancelled again");
    close_now(&mut model);
    assert_eq!(int(&model, "closes"), 1);
    let closed = json_state(&model, "last_close");
    assert_eq!(closed["taskId"], "validation");
    assert_eq!(closed["runId"], "run-8");
    close_now(&mut model);
    assert_eq!(int(&model, "closes"), 1, "a repeated close gesture is locked");
}

/// J-02 / J-06: a matched rejection restores Cancel; a rejection that arrives
/// after the task left running cannot revive it; natural completion wins.
#[test]
fn rejection_unlocks_cancel_and_late_rejection_stays_ignored() {
    let mut model = running();
    let token = text(&field(&model, "instance_token"));
    let queued = binding(&model);
    cancel(&mut model, &queued);
    assert_eq!(int(&model, "requests"), 1);
    let rejection = serde_json::json!({
        "instanceToken": token, "seq": 1, "taskId": "validation", "runId": "run-8",
        "status": "rejected", "message": "当前步骤不允许中断，请稍后重试"
    });
    set(&mut model, "response", Value::str(&rejection.to_string()));
    tick(&mut model);
    assert_eq!(field(&model, "cancel_locked"), Value::Bool(false));
    assert_eq!(text(&field(&model, "rejection")), "当前步骤不允许中断，请稍后重试");
    cancel(&mut model, &queued);
    assert_eq!(int(&model, "requests"), 2, "a rejected cancel can be retried");
    assert_eq!(json_state(&model, "last_request")["seq"], 2i64);
    assert_eq!(text(&field(&model, "rejection")), "", "a new request clears the old rejection");

    // The task finishes while the second request is still open.
    set(&mut model, "revision", Value::Int(8));
    set(&mut model, "completed", Value::Int(10));
    set(&mut model, "succeeded", Value::Int(9));
    set(&mut model, "state", Value::str("failed"));
    tick(&mut model);
    assert_eq!(field(&model, "cancel_locked"), Value::Bool(false));
    let late = serde_json::json!({
        "instanceToken": token, "seq": 2, "taskId": "validation", "runId": "run-8",
        "status": "rejected", "message": "迟到的拒绝"
    });
    set(&mut model, "response", Value::str(&late.to_string()));
    tick(&mut model);
    assert_eq!(text(&field(&model, "rejection")), "", "a late rejection is not shown");
    cancel_now(&mut model);
    assert_eq!(int(&model, "requests"), 2, "a late rejection must not revive Cancel");
    close_now(&mut model);
    assert_eq!(int(&model, "closes"), 1, "the real terminal state closes the dialog");
}

/// X-04 / J-06: a stale snapshot and a terminal→running regression are named
/// and block actions; the next valid snapshot and a new run recover.
#[test]
fn stale_snapshot_and_terminal_regression_are_named() {
    let mut model = running();
    let queued = binding(&model);
    set(&mut model, "revision", Value::Int(5));
    tick(&mut model);
    assert_eq!(text(&field(&model, "config_code")), "stale-snapshot");
    assert_eq!(int(&model, "errors"), 1);
    cancel(&mut model, &queued);
    assert_eq!(int(&model, "requests"), 0, "a stale snapshot blocks actions");
    set(&mut model, "revision", Value::Int(7));
    assert_valid_snapshot(&mut model, "stale snapshot recovery");
    let first_run_requests = int(&model, "requests");

    set(&mut model, "completed", Value::Int(10));
    set(&mut model, "succeeded", Value::Int(10));
    set(&mut model, "failed", Value::Int(0));
    set(&mut model, "state", Value::str("succeeded"));
    tick(&mut model);
    set(&mut model, "state", Value::str("running"));
    tick(&mut model);
    assert_eq!(text(&field(&model, "config_code")), "state-regression");
    assert_eq!(int(&model, "errors"), 2, "each configuration change reports once");
    let regressed = binding(&model);
    cancel(&mut model, &regressed);
    close(&mut model, &regressed);
    assert_eq!(int(&model, "requests"), first_run_requests);
    assert_eq!(int(&model, "closes"), 0, "a regressed run has no valid action");

    // A new run is a new task identity and recovers every action.
    set(&mut model, "run", Value::str("run-9"));
    set(&mut model, "revision", Value::Int(1));
    set(&mut model, "completed", Value::Int(0));
    set(&mut model, "succeeded", Value::Int(0));
    set(&mut model, "failed", Value::Int(0));
    set(&mut model, "total", Value::Int(4));
    tick(&mut model);
    assert_eq!(text(&field(&model, "config_code")), "");
    cancel_now(&mut model);
    assert_eq!(int(&model, "requests"), first_run_requests + 1);
    let request = json_state(&model, "last_request");
    assert_eq!(request["runId"], "run-9");
    // The instance counter stays monotonic; the run identity is what retires
    // old feedback, so a repeated seq never settles a retired request.
    assert_eq!(request["seq"], 2);
}

/// X-04 / J-03 / J-06: remounting, same-revision data changes and
/// hide/reopen retire queued actions; feedback bound to a retired identity
/// or an old run never settles the current request.
#[test]
fn retired_bindings_and_foreign_feedback_never_write() {
    // Remount: a new instance token; the owner's cancelPending keeps the lock
    // and the old feedback cannot unlock the remounted instance.
    let mut model = running();
    let first_token = text(&field(&model, "instance_token"));
    cancel_now(&mut model);
    assert_eq!(int(&model, "requests"), 1);
    // The application records the request on its own task state at once.
    set(&mut model, "cancel_pending", Value::Bool(true));
    set(&mut model, "mounted", Value::Bool(false));
    let _ = model.view();
    set(&mut model, "mounted", Value::Bool(true));
    tick(&mut model);
    let second_token = text(&field(&model, "instance_token"));
    assert_ne!(first_token, second_token, "a remount is a new instance");
    assert_eq!(field(&model, "cancel_locked"), Value::Bool(false), "the local lock belongs to the retired instance");
    let retired = serde_json::json!({
        "instanceToken": first_token, "seq": 1, "taskId": "validation", "runId": "run-8",
        "status": "rejected", "message": "旧实例的反馈"
    });
    set(&mut model, "response", Value::str(&retired.to_string()));
    tick(&mut model);
    assert_eq!(text(&field(&model, "rejection")), "", "a retired instance's feedback is not shown");
    cancel_now(&mut model);
    assert_eq!(int(&model, "requests"), 1, "the remounted instance must not repeat the request");

    // Same revision, action-meaning data change: the queued gesture is retired.
    let mut model = running();
    let before = binding(&model);
    set(&mut model, "can_cancel", Value::Bool(false));
    tick(&mut model);
    let after = binding(&model);
    assert_ne!(before, after, "a same-revision meaning change retires the binding");
    cancel(&mut model, &before);
    assert_eq!(int(&model, "requests"), 0, "a queued gesture must not cancel a non-cancellable task");
    cancel(&mut model, &after);
    assert_eq!(int(&model, "requests"), 0);
    set(&mut model, "can_cancel", Value::Bool(true));
    tick(&mut model);
    cancel(&mut model, &before);
    assert_eq!(int(&model, "requests"), 0, "the oldest binding stays retired");
    cancel_now(&mut model);
    assert_eq!(int(&model, "requests"), 1, "the current binding remains usable");

    // Hide and reopen: the previous open period's gesture is retired.
    let mut model = running();
    let before = binding(&model);
    set(&mut model, "open", Value::Bool(false));
    tick(&mut model);
    assert_eq!(text(&field(&model, "binding")), "");
    cancel(&mut model, &before);
    assert_eq!(int(&model, "requests"), 0, "a hidden dialog has no action");
    set(&mut model, "open", Value::Bool(true));
    tick(&mut model);
    assert_ne!(binding(&model), before, "reopening issues a new binding");
    cancel(&mut model, &before);
    assert_eq!(int(&model, "requests"), 0);
    cancel_now(&mut model);
    assert_eq!(int(&model, "requests"), 1);

    // Feedback for the previous run cannot settle the new run's request.
    let mut model = running();
    let token = text(&field(&model, "instance_token"));
    cancel_now(&mut model);
    set(&mut model, "run", Value::str("run-9"));
    set(&mut model, "revision", Value::Int(1));
    tick(&mut model);
    cancel_now(&mut model);
    assert_eq!(int(&model, "requests"), 2);
    let old_run = serde_json::json!({
        "instanceToken": token, "seq": 2, "taskId": "validation", "runId": "run-8",
        "status": "rejected", "message": "旧任务的反馈"
    });
    set(&mut model, "response", Value::str(&old_run.to_string()));
    tick(&mut model);
    assert_eq!(field(&model, "cancel_locked"), Value::Bool(true), "an old run's feedback leaves the current request open");
    assert_eq!(text(&field(&model, "rejection")), "");
    assert_eq!(json_state(&model, "last_request")["runId"], "run-9");
}

/// X-05: two instances of the same component keep separate identities,
/// counters, locks and feedback.
#[test]
fn two_instances_isolate_requests_and_feedback() {
    let consumer = app_with(&Props::default(), FIXTURE_RESULTS)
        .replace("var task str = \"validation\"
", "var task str = \"validation\"
        var task_b str = \"beta\"
")
        .replace(
            "            if .mounted {
                TaskProgressDialog (",
            "            if .mounted {
                TaskProgressDialog (open: .open, taskId: .task_b, runId: .run, snapshotRevision: .revision, state: .state, completed: .completed, total: .total, succeeded: .succeeded, failed: .failed, results: .results, oncancelRequested: .Requested, onerror: .Error) {}
                TaskProgressDialog (",
        );
    assert!(consumer.contains("task_b str"), "the second call site was not inserted");
    let mut model = mount(&consumer);
    tick(&mut model);
    let ids = instances(&model);
    assert_eq!(ids.len(), 2);
    let first = ids
        .iter()
        .find(|id| field_at(&model, id, "target_task") == Value::str("validation"))
        .cloned()
        .expect("validation instance");
    let second = ids
        .iter()
        .find(|id| field_at(&model, id, "target_task") == Value::str("beta"))
        .cloned()
        .expect("beta instance");
    assert_ne!(
        field_at(&model, &first, "instance_token"),
        field_at(&model, &second, "instance_token"),
        "instances never share an identity"
    );
    let queued_first = field_at(&model, &first, "binding");
    act_at(&mut model, &first, "Cancel", std::slice::from_ref(&queued_first));
    assert_eq!(int(&model, "requests"), 1);
    assert_eq!(field_at(&model, &second, "cancel_seq"), Value::Int(0), "the sibling instance is untouched");
    let queued_second = field_at(&model, &second, "binding");
    act_at(&mut model, &second, "Cancel", std::slice::from_ref(&queued_second));
    assert_eq!(int(&model, "requests"), 2);
    assert_eq!(field_at(&model, &first, "cancel_seq"), Value::Int(1));

    // A rejection addressed to the first instance only releases that lock.
    let rejection = serde_json::json!({
        "instanceToken": text(&field_at(&model, &first, "instance_token")), "seq": 1,
        "taskId": "validation", "runId": "run-8",
        "status": "rejected", "message": "仅第一个实例被拒绝"
    });
    set(&mut model, "response", Value::str(&rejection.to_string()));
    tick(&mut model);
    assert_eq!(field_at(&model, &first, "cancel_locked"), Value::Bool(false));
    assert_eq!(field_at(&model, &second, "cancel_locked"), Value::Bool(true));
    assert_eq!(text(&field_at(&model, &second, "rejection")), "");
}

/// X-01: the package closes over its own files and generates the consumer
/// from a second absolute root without any development-machine path.
#[test]
fn relocated_package_generates_the_consumer_and_shared_validation() {
    let root = std::env::var_os("PLAN095_ARTIFACT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/autostack/plan-artifacts/plan-095"));
    fs::create_dir_all(&root).unwrap();
    let scratch = tempfile::Builder::new()
        .prefix("moved-package-")
        .tempdir_in(root)
        .unwrap();
    let moved = scratch.path();
    let source = repository();
    let app = moved.join("examples/task-progress");
    let package = moved.join("packages/task-progress");
    let themes = moved.join("packages/themes");
    fs::create_dir_all(app.join("src/front")).unwrap();
    fs::create_dir_all(&package).unwrap();
    fs::create_dir_all(&themes).unwrap();
    for file in ["pac.at", "src/front/app.at"] {
        fs::copy(source.join("examples/task-progress").join(file), app.join(file)).unwrap();
    }
    for file in ["package.at", "pac.at", "task_progress.at", "task_progress_model.at"] {
        fs::copy(source.join("packages/task-progress").join(file), package.join(file)).unwrap();
    }
    for file in ["pac.at", "theme-package.json", "themes.at"] {
        fs::copy(source.join("packages/themes").join(file), themes.join(file)).unwrap();
    }
    let descriptor = auto_project_model::parse_file(&app.join("pac.at")).unwrap();
    let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
    let mut project =
        auto_ui_tools::vue::VueProject::from_workspace_with_request(&app, &request).unwrap();
    project.output_dir = moved.join("vue");
    project.generate().unwrap();

    let app_source = fs::read_to_string(project.output_dir.join("src/App.vue")).unwrap();
    assert_eq!(app_source.matches("<TaskProgressDialog ").count(), 2);
    for wiring in [
        "@cancelRequested=\"CancelTask\"",
        "@closeRequested=\"CloseTask\"",
        "@error=\"ConfigError\"",
    ] {
        assert!(app_source.contains(wiring), "{wiring} missing from the generated consumer");
    }
    let component =
        fs::read_to_string(project.output_dir.join("src/components/TaskProgressDialog.vue")).unwrap();
    for generated in [
        "function tp_config_code(",
        "function tp_results_code(",
        "function tp_config_message(",
        "cancelRequested",
        "closeRequested",
        ":close-on-outside=\"false\"",
    ] {
        assert!(component.contains(generated), "{generated} missing from the generated component");
    }
    for emitted in [&app_source, &component] {
        assert!(!emitted.contains("D:/") && !emitted.contains("D:\\\\"), "a development path leaked into the generated output");
    }

    // X-01 negative: without the declared dependency, strict generation must
    // fail by naming it instead of picking up another checkout's package.
    fs::remove_dir_all(&package).unwrap();
    let strict = auto_ui_tools::tool_ops::GenerateOptions { strict: Some(true), ..Default::default() };
    let result = auto_ui_tools::tool_ops::generate_report_with(&request, &strict);
    let named = match &result {
        Err(error) => format!("{error}").contains("task_progress"),
        Ok(report) => format!("{report:?}").contains("package load failed") && format!("{report:?}").contains("task-progress"),
    };
    let text = match &result {
        Err(error) => format!("{error}"),
        Ok(report) => format!("{report:?}"),
    };
    assert!(text.contains("package load failed") && text.contains("packages/task-progress"),
        "the missing task_progress dependency must be named, got {text}");
}

/// X-01: the package name collides with no builtin element, the official
/// component compiles through both generators, and a same-named widget in
/// the consumer is rejected by name: a package never silently takes over a
/// registered widget.
#[test]
fn official_component_compiles_and_a_same_name_widget_is_rejected() {
    let schema = fs::read_to_string(repository().join("crates/auto-ui-compiler/schema/aura.at")).unwrap();
    let folded: String = schema.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    assert!(!folded.contains("taskprogressdialog"), "a builtin already owns the component name");
    let source = repository().join("packages/task-progress/task_progress.at");
    let path = source.to_str().unwrap();
    let rust = auto_ui_compiler::pipeline::ui_build(path, "ui", "rust", None).expect("official Rust generation");
    assert!(rust.contains("TaskProgressDialog") && rust.contains("cancelRequested"));
    let vue = auto_ui_compiler::pipeline::ui_build(path, "ui", "vue", None).expect("official Vue generation");
    assert!(vue.contains("<template>") && vue.contains("closeRequested"));

    let (model, helpers) = package_sources();
    let consumer = r#"
widget App {
    model { var open bool = true }
    view {
        col {
            TaskProgressDialog (open: .open) {}
        }
    }
}
widget TaskProgressDialog (open: bool = false) {
    view {
        text "local-widget"
    }
}
"#;
    let ast = Parser::from(&format!("{consumer}
{helpers}
{}", model.replace(MODEL_IMPORT, "")))
        .with_session(CompilerSession::ui())
        .parse_domain(&auto_ui_dialect::UiDialect);
    let rejected = format!(
        "{}",
        auto_ui_compiler::ui_ast::lower_ui(&auto_ui_dialect::UiCode(ast.unwrap())).unwrap_err()
    );
    assert!(rejected.contains("duplicate widget declaration") && rejected.contains("TaskProgressDialog"),
        "a same-named widget must be rejected by name, got {rejected}");
}



/// Escape and outside clicks share the dialog's close request: nothing but a
/// legal terminal snapshot may close the dialog.
#[test]
fn close_is_refused_until_a_legal_terminal_state() {
    let mut model = running();
    let queued = binding(&model);
    close(&mut model, &queued);
    assert_eq!(int(&model, "closes"), 0, "Escape must not close a running task");

    set(&mut model, "state", Value::str("cancelling"));
    tick(&mut model);
    close_now(&mut model);
    assert_eq!(int(&model, "closes"), 0, "a cancelling task is not terminal");

    // Still six of ten: the claimed success is an illegal snapshot.
    set(&mut model, "state", Value::str("succeeded"));
    tick(&mut model);
    assert_ne!(text(&field(&model, "config_code")), "", "an incomplete success is illegal");
    close_now(&mut model);
    assert_eq!(int(&model, "closes"), 0, "an illegal terminal snapshot keeps Close blocked");

    set(&mut model, "state", Value::str("failed"));
    tick(&mut model);
    assert_eq!(text(&field(&model, "config_code")), "");
    close_now(&mut model);
    assert_eq!(int(&model, "closes"), 1, "the real terminal state closes");
    assert_eq!(int(&model, "requests"), 0, "closing never cancels");
}



/// The single footer button acts as Cancel while running and as Close at a
/// terminal state, with the same locks as the Escape paths.
#[test]
fn footer_button_is_cancel_then_close_with_the_same_locks() {
    let mut model = running();
    let queued = binding(&model);
    act(&mut model, "Action", std::slice::from_ref(&queued));
    assert_eq!(int(&model, "requests"), 1);
    assert_eq!(int(&model, "closes"), 0);
    let queued = binding(&model);
    act(&mut model, "Action", std::slice::from_ref(&queued));
    assert_eq!(int(&model, "requests"), 1, "the footer button stays locked while running");
    set(&mut model, "state", Value::str("failed"));
    tick(&mut model);
    let footer = binding(&model);
    act(&mut model, "Action", std::slice::from_ref(&footer));
    assert_eq!(int(&model, "closes"), 1);
    assert_eq!(int(&model, "requests"), 1, "Close never cancels");
    act(&mut model, "Action", std::slice::from_ref(&footer));
    assert_eq!(int(&model, "closes"), 1, "a repeated Close gesture is locked");
}
