//! PLAN-291 (M4): AutoUI component event arguments come from the AACE
//! checked result. Real `m4-checked-events` producer, real generated Rust
//! compiled and run against a headless runtime stand-in.
//!
//! Explicit opt-in on Spark: `M4_AACE_EVENTS=1` plus `M4CE_TOOL`, `M4CE_GEN1`,
//! `M4CE_IDENTITY` (see `m4_checked_events`) and `M4_EVENTS_HARNESS` (the
//! directory prepared by `scripts/m4_prepare_event_harness.sh`). Without the
//! opt-in every case reports itself as skipped; with the opt-in, a missing or
//! broken producer fails the case — there is no fallback.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use auto_ui_compiler::aura::extract::extract_widget_from_decl;
use auto_ui_compiler::parse_ui;
use auto_ui_compiler::ui_gen::checked_events::{
    CheckedEventError, CheckedEventSource, CheckedReport, ExpectedRequest,
};
use auto_ui_compiler::ui_gen::rust::{CheckedEventInput, CheckedSendReceipt, RustGenerator};
use auto_ui_tools::m4_checked_events::M4CheckedEvents;
use auto_ui_tools::m4_checked_events::{ENV_IDENTITY, FILE_NAME};

const OPT_IN: &str = "M4_AACE_EVENTS";
const ENV_HARNESS: &str = "M4_EVENTS_HARNESS";
const WIDGET: &str = "Calendar";

/// Every send shape the plan names: a conditional in a view closure, a named
/// input `$event`, model-field arguments, a handler-body send with a
/// shadowing local, an index and a loop variable.
const CALENDAR_SRC: &str = r#"widget Calendar {
    msg {
        SetFlag(bool)
        Direct(str, int)
        SelectDay(str, int)
        Touch(str)
    }
    model {
        var selected str = ""
        var idx int = 7
        var flag bool = false
        var hits int = 0
    }
    view {
        col {
            button (onclick: .SetFlag(true)) { text "flag" }
            button (onclick: .SelectDay(if .flag { "yes" } else { "no" }, .idx)) { text "run" }
            input (onchange: .Touch($event)) { }
            button (onclick: .SelectDay(.selected, .idx)) { text "direct" }
            button (onclick: .Direct("x", 1)) { text "lambda" }
        }
    }
    on {
        .SetFlag(v) -> {
            .flag = v
        }
        .Direct(date, ymd) -> {
            let selected = "local"
            let nums = [3, 5]
            .SelectDay(selected, nums[0])
            for cell in [3, 5] {
                .SelectDay(selected, cell)
            }
        }
        .SelectDay(date, ymd) -> {
            .selected = date
            .idx = ymd
            .hits = .hits + 1
        }
        .Touch(value) -> {
            .selected = value
        }
    }
}
"#;

struct Env {
    client: Rc<M4CheckedEvents>,
    identity: (String, String, String),
    harness: PathBuf,
}

/// Per-test scratch, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("auto-ui-m4-events-{}-{test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `None` when the real producer is not opted in (the case reports a skip).
fn setup(test: &str) -> Option<(Env, Scratch)> {
    if std::env::var(OPT_IN).ok().as_deref() != Some("1") {
        eprintln!("SKIP {test}: set {OPT_IN}=1 with the prepared M4CE_* producer to run");
        return None;
    }
    let env = configured().unwrap_or_else(|e| panic!("{e}"));
    Some((env, Scratch::new(test)))
}

fn configured() -> Result<Env, String> {
    let client = M4CheckedEvents::from_env()?;
    let identity_text =
        std::fs::read_to_string(std::env::var(ENV_IDENTITY).map_err(|_| "identity path missing")?)
            .map_err(|e| format!("cannot read identity: {e}"))?;
    let identity: serde_json::Value =
        serde_json::from_str(&identity_text).map_err(|e| format!("identity is not JSON: {e}"))?;
    let field = |k: &str| -> Result<String, String> {
        identity["identity"][k]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| format!("identity lacks `{k}`"))
    };
    let identity = (field("compiler")?, field("package")?, field("checker")?);
    let harness = PathBuf::from(
        std::env::var(ENV_HARNESS).map_err(|_| format!("`{ENV_HARNESS}` is not set"))?,
    );
    let rlib = harness.join("libauto_ui_runtime.rlib");
    if !rlib.is_file() {
        return Err(format!(
            "harness rlib `{}` is missing; run scripts/m4_prepare_event_harness.sh",
            rlib.display()
        ));
    }
    Ok(Env {
        client: Rc::new(client),
        identity,
        harness,
    })
}

/// A source that answers with a fixed report, for identity counterexamples.
struct Fixed(Result<CheckedReport, String>);

impl CheckedEventSource for Fixed {
    fn check(
        &self,
        _component: &str,
        _source: &str,
        expected: &ExpectedRequest,
    ) -> Result<CheckedReport, CheckedEventError> {
        match &self.0 {
            Ok(report) => Ok(report.clone()),
            Err(message) => Err(CheckedEventError {
                code: "test/refused".into(),
                stage: "test".into(),
                message: message.clone(),
                range: None,
            }),
        }
        .map(|r| {
            let _ = expected;
            r
        })
    }
}

struct Emitted {
    code: String,
    receipts: Vec<CheckedSendReceipt>,
}

/// Parse `parsed`, then generate with every event bound to the checked result
/// of `source`. `parsed` differs from `source` only in the identity
/// counterexample.
fn generate_with(
    identity: (String, String, String),
    provider: Rc<dyn CheckedEventSource>,
    source: &str,
    parsed: &str,
    widget: &str,
    probe: bool,
) -> Result<Emitted, String> {
    RustGenerator::clear_project_caches();
    let ast = parse_ui(parsed).map_err(|e| format!("parse_ui failed: {e}"))?;
    let decl = ast
        .domain_stmts()
        .find_map(|s| match s {
            auto_ui_dialect::UiStmt::WidgetDecl(d) if d.name.as_str() == widget => Some(d),
            _ => None,
        })
        .ok_or_else(|| format!("widget `{widget}` not found"))?;
    let extracted = extract_widget_from_decl(decl).map_err(|e| format!("extract failed: {e}"))?;
    let mut gen = RustGenerator::new();
    gen.enable_checked_events(CheckedEventInput {
        source: Rc::from(source),
        file_name: FILE_NAME.into(),
        file_version: 1,
        module_generation: 1,
        identity,
        provider,
        eval_probe: if probe {
            Some("__m4_eval_probe".into())
        } else {
            None
        },
    });
    match gen.generate_rust(&extracted) {
        Ok(code) => Ok(Emitted {
            code,
            receipts: gen.checked_event_receipts(),
        }),
        Err(e) => Err(e.to_string()),
    }
}

fn generate(env: &Env, source: &str, widget: &str, probe: bool) -> Result<Emitted, String> {
    generate_with(
        env.identity.clone(),
        env.client.clone(),
        source,
        source,
        widget,
        probe,
    )
}

/// Publish like a build step: only a successful generation replaces the file.
fn publish(out: &Path, result: &Result<Emitted, String>) -> bool {
    match result {
        Ok(emitted) => {
            std::fs::write(out, &emitted.code).unwrap();
            true
        }
        Err(_) => false,
    }
}

struct Run {
    rustc_exit: i32,
    run_exit: i32,
    stdout: String,
    stderr: String,
    compile: std::time::Duration,
}

/// Compile the generated component against the prepared harness rlib and
/// run it. Records the `rustc` command and both exit codes.
fn compile_and_run(env: &Env, dir: &Path, code: &str, steps: &str) -> Run {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("widget.rs"), code).unwrap();
    let main = format!(
        r#"extern crate auto_ui_runtime;
#[path = "widget.rs"]
mod widget;
use auto_ui_runtime::App;

static PROBES: std::sync::Mutex<std::collections::BTreeMap<i64, u64>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn __m4_eval_probe(tag: i64) {{
    *PROBES.lock().unwrap().entry(tag).or_insert(0) += 1;
}}

/// Print the probe counts since the last call, in tag order, then reset.
fn probes(label: &str) {{
    let mut probes = PROBES.lock().unwrap();
    let counts: Vec<String> = probes
        .iter()
        .map(|(tag, count)| format!("{{tag}}={{count}}"))
        .collect();
    let joined = if counts.is_empty() {{
        String::new()
    }} else {{
        format!(" {{}}", counts.join(","))
    }};
    println!("probes {{label}}{{joined}}");
    probes.clear();
}}

fn main() {{
    let app = auto_ui_runtime::app(auto_ui_runtime::mount(widget::{WIDGET}::new()));
    app.render();
{steps}
    println!("state {{:?}}", app.state());
    println!("dispatched {{}}", app.dispatched());
}}
"#
    );
    std::fs::write(dir.join("main.rs"), main).unwrap();
    let rlib = env.harness.join("libauto_ui_runtime.rlib");
    let out = dir.join("component");
    let started = Instant::now();
    let rustc = std::process::Command::new("rustc")
        .args([
            "--edition",
            "2021",
            "--crate-name",
            "m4_component",
            "--crate-type",
            "bin",
            "-L",
        ])
        .arg(&env.harness)
        .arg("--extern")
        .arg(format!("auto_ui_runtime={}", rlib.display()))
        .arg("-A")
        .arg("warnings")
        .arg(dir.join("main.rs"))
        .arg("-o")
        .arg(&out)
        .output()
        .expect("rustc");
    let compile = started.elapsed();
    if !rustc.status.success() {
        let _ = std::fs::write(dir.join("widget.rs"), code);
        return Run {
            rustc_exit: rustc.status.code().unwrap_or(-1),
            run_exit: -1,
            stdout: String::new(),
            stderr: String::from_utf8_lossy(&rustc.stderr).into_owned(),
            compile,
        };
    }
    let run = std::process::Command::new(&out)
        .output()
        .expect("run component");
    Run {
        rustc_exit: 0,
        run_exit: run.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&run.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&run.stderr).into_owned(),
        compile,
    }
}

fn line<'a>(out: &'a str, key: &str) -> &'a str {
    out.lines()
        .find(|l| l.starts_with(key))
        .unwrap_or_else(|| panic!("no `{key}` line in output:\n{out}"))
}

#[test]
fn v02_checked_arguments_compile_and_run() {
    let Some((env, scratch)) = setup("v02_checked_arguments_compile_and_run") else {
        return;
    };
    let started = Instant::now();
    let emitted = generate(&env, CALENDAR_SRC, WIDGET, true).unwrap_or_else(|e| panic!("{e}"));
    // The same checked result (cached by the client) without the probe, so
    // the emitted text can be asserted verbatim.
    let plain = generate(&env, CALENDAR_SRC, WIDGET, false).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(plain.receipts, emitted.receipts);
    let code = &plain.code;

    // The string rewrites the plan retires are absent on the checked path.
    for legacy in [
        "__at_idx(",
        "__at_str(",
        "[\"date\"]",
        "CalendarMsg::Touch(\"\".to_string())",
        "__m4_unchecked_send",
        "cell.clone()",
        ".unwrap_or(0)",
    ] {
        assert!(
            !code.contains(legacy),
            "checked output must not contain legacy rewrite `{legacy}`:\n{code}"
        );
    }
    // Direct messages and closures share the checked facts.
    assert!(code.contains("CalendarMsg::SelectDay(if self.flag { \"yes\".to_string() } else { \"no\".to_string() }"), "{code}");
    // The shadowing local wins over the model field; the index is a plain subscript.
    assert!(
        code.contains("self.on(CalendarMsg::SelectDay(selected.clone(), nums[0]))"),
        "{code}"
    );
    // The loop variable is a scalar bound by reference.
    assert!(
        code.contains("self.on(CalendarMsg::SelectDay(selected.clone(), *cell))"),
        "{code}"
    );

    // Every argument-carrying send in the source reached the output from the
    // checked result. Handlers are emitted before the view, so compare in
    // author order. Ranges are the author offsets of each send's own text.
    let sends: Vec<(String, String, (usize, usize), Vec<String>)> = emitted
        .receipts
        .iter()
        .map(|r| {
            (
                r.kind.clone(),
                r.msg.clone(),
                r.range,
                r.args.iter().map(|(ty, _)| ty.clone()).collect(),
            )
        })
        .collect();
    let expected: Vec<(String, String, (usize, usize), Vec<String>)> = [
        ("event-binding", ".SetFlag(true)", vec!["bool"]),
        (
            "event-call",
            ".SelectDay(if .flag { \"yes\" } else { \"no\" }, .idx)",
            vec!["str", "int"],
        ),
        ("child-event", ".Touch($event)", vec!["str"]),
        (
            "event-call",
            ".SelectDay(.selected, .idx)",
            vec!["str", "int"],
        ),
        ("event-call", ".Direct(\"x\", 1)", vec!["str", "int"]),
        (
            "direct-message",
            ".SelectDay(selected, nums[0])",
            vec!["str", "int"],
        ),
        (
            "direct-message",
            ".SelectDay(selected, cell)",
            vec!["str", "int"],
        ),
    ]
    .into_iter()
    .map(|(kind, text, types)| {
        (
            kind.to_string(),
            text.split('(')
                .next()
                .unwrap()
                .trim_start_matches('.')
                .to_string(),
            at(CALENDAR_SRC, text),
            types.into_iter().map(str::to_string).collect(),
        )
    })
    .collect();
    let mut sends = sends;
    sends.sort_by_key(|s| s.2);
    assert_eq!(sends, expected);
    // The plain and the probed generation both bind every send to the same facts.
    assert_eq!(
        env.client.commands().len(),
        1,
        "one producer check serves every send"
    );

    // Like the runtime: a view is built after the mount and after every
    // update; a click dispatches the message the last view holds.
    let steps = r#"
    probes("render-flag-false");
    app.click("run");
    probes("click-run");
    assert_eq!(app.state(), vec![("flag".to_string(), "false".to_string()), ("hits".to_string(), "1".to_string()), ("idx".to_string(), "7".to_string()), ("selected".to_string(), "no".to_string())]);
    app.render();
    probes("render-after-run");
    app.click("flag");
    app.render();
    probes("render-flag-true");
    app.click("run");
    app.render();
    probes("render-after-second-run");
    assert_eq!(app.state(), vec![("flag".to_string(), "true".to_string()), ("hits".to_string(), "2".to_string()), ("idx".to_string(), "7".to_string()), ("selected".to_string(), "yes".to_string())]);
    app.change("", "2024-02-02");
    probes("change-input");
    app.render();
    probes("render-after-input");
    assert_eq!(app.state(), vec![("flag".to_string(), "true".to_string()), ("hits".to_string(), "2".to_string()), ("idx".to_string(), "7".to_string()), ("selected".to_string(), "2024-02-02".to_string())]);
    app.click("direct");
    app.render();
    probes("render-after-direct");
    app.click("lambda");
    probes("click-lambda");
"#;
    let run = compile_and_run(&env, &scratch.path().join("v02"), &emitted.code, steps);
    assert_eq!(
        run.rustc_exit, 0,
        "rustc failed:\n{}\n--- generated ---\n{}",
        run.stderr, emitted.code
    );
    assert_eq!(
        run.run_exit, 0,
        "component failed:\n{}\n{}",
        run.stdout, run.stderr
    );
    let out = &run.stdout;
    // One view build evaluates every view-closure argument exactly once:
    // position 1 is read by SetFlag, Touch, "direct" and Direct (4); position
    // 2 by the conditional, "direct" and Direct (3). A conditional reports its
    // selected branch only.
    let view_build_false = "1=4,2=3,1002=1";
    let view_build_true = "1=4,2=3,1001=1";
    assert_eq!(
        line(out, "probes render-flag-false"),
        format!("probes render-flag-false {view_build_false}")
    );
    // A click or a change dispatches a held message and evaluates nothing.
    assert_eq!(line(out, "probes click-run"), "probes click-run");
    assert_eq!(
        line(out, "probes render-after-run"),
        format!("probes render-after-run {view_build_false}")
    );
    assert_eq!(
        line(out, "probes render-flag-true"),
        format!("probes render-flag-true {view_build_true}")
    );
    assert_eq!(
        line(out, "probes render-after-second-run"),
        format!("probes render-after-second-run {view_build_true}")
    );
    // The named input carries the typed value (not an empty string).
    assert_eq!(line(out, "probes change-input"), "probes change-input");
    assert_eq!(
        line(out, "probes render-after-input"),
        format!("probes render-after-input {view_build_true}")
    );
    assert_eq!(
        line(out, "probes render-after-direct"),
        format!("probes render-after-direct {view_build_true}")
    );
    // Handler-body sends: one index send and two loop iterations evaluate
    // each argument exactly once (1 + 2 per position).
    assert_eq!(
        line(out, "probes click-lambda"),
        "probes click-lambda 1=3,2=3"
    );
    // Three `SelectDay` clicks plus three handler sends; the last loop
    // iteration's `cell` is the final `ymd`, and the shadowing local won.
    assert_eq!(
        line(out, "state"),
        "state [(\"flag\", \"true\"), (\"hits\", \"6\"), (\"idx\", \"5\"), (\"selected\", \"local\")]"
    );
    assert_eq!(line(out, "dispatched"), "dispatched 6");
    eprintln!(
        "v02: producer {} ms, rustc {} ms, total {} ms",
        env.client.commands()[0].elapsed_ms,
        run.compile.as_millis(),
        started.elapsed().as_millis()
    );
    assert!(
        started.elapsed().as_secs_f64() <= 10.0,
        "case exceeded 10 s: {:.3?}",
        started.elapsed()
    );
}

#[test]
fn v01_source_identity_binds_every_send() {
    let Some((env, scratch)) = setup("v01_source_identity_binds_every_send") else {
        return;
    };
    let started = Instant::now();
    let emitted = generate(&env, CALENDAR_SRC, WIDGET, false).unwrap_or_else(|e| panic!("{e}"));
    let (_, response) = env.client.responses().pop().expect("a producer response");
    assert_eq!(response["status"], "ok", "{response}");
    let report = CheckedReport::from_response(
        &response,
        &ExpectedRequest {
            request_id: response["request_id"].as_str().unwrap().to_string(),
            component: WIDGET.into(),
            module_generation: 1,
            files: vec![(FILE_NAME.into(), 1, 1, CALENDAR_SRC.len())],
            identity: env.identity.clone(),
        },
    )
    .unwrap();

    // Control: the producer's own result, replayed without the process, emits identically.
    let replay = generate_with(
        env.identity.clone(),
        Rc::new(Fixed(Ok(report.clone()))),
        CALENDAR_SRC,
        CALENDAR_SRC,
        WIDGET,
        false,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(replay.code, emitted.code);
    assert_eq!(replay.receipts, emitted.receipts);

    // Each receipt is the producer's send at the same author range.
    let sends = response["result"]["sends"].as_array().unwrap();
    for receipt in &emitted.receipts {
        let send = sends
            .iter()
            .find(|s| s["range"][0].as_u64() == Some(receipt.range.0 as u64))
            .unwrap_or_else(|| panic!("no producer send at {:?}", receipt.range));
        assert_eq!(send["kind"], receipt.kind.as_str());
        assert_eq!(send["msg"], receipt.msg.as_str());
        let types: Vec<&str> = send["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["type"].as_str().unwrap())
            .collect();
        assert_eq!(
            types,
            receipt
                .args
                .iter()
                .map(|(ty, _)| ty.as_str())
                .collect::<Vec<_>>()
        );
    }

    // Wrong source: the parsed text is not the text the producer checked, so
    // no send binds. Nothing is rewritten from the argument strings.
    let other = CALENDAR_SRC.replacen("text \"direct\"", "text \"direct!\"", 1);
    let published = scratch.path().join("calendar.rs");
    std::fs::write(&published, "PREVIOUS GOOD OUTPUT\n").unwrap();
    let before = std::fs::read(&published).unwrap();
    let wrong = generate_with(
        env.identity.clone(),
        Rc::new(Fixed(Ok(report.clone()))),
        CALENDAR_SRC,
        &other,
        WIDGET,
        false,
    )
    .err()
    .expect("a send from another source must be refused");
    assert!(
        wrong.contains("m4.event/") && wrong.contains("checked events"),
        "{wrong}"
    );
    assert!(
        !publish(&published, &Err(wrong.clone())),
        "a refused generation publishes nothing"
    );
    assert_eq!(
        std::fs::read(&published).unwrap(),
        before,
        "the previous output is untouched"
    );

    // Removed binding: the local that shadows the model field loses its
    // binding; the argument can no longer be rendered.
    let mut removed = response.clone();
    let direct = removed["result"]["sends"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .filter(|s| s["kind"] == "direct-message")
        .next()
        .unwrap();
    direct["args"][0]["bindings"] = serde_json::json!([]);
    let removed_report =
        CheckedReport::from_response(&removed, &expected_from(&response, env.identity.clone()))
            .unwrap();
    let err = generate_with(
        env.identity.clone(),
        Rc::new(Fixed(Ok(removed_report))),
        CALENDAR_SRC,
        CALENDAR_SRC,
        WIDGET,
        false,
    )
    .err()
    .expect("an argument without its binding must be refused");
    assert!(err.contains("m4.event/unrepresentable"), "{err}");

    // Swapped argument text: producer facts no longer describe the author range.
    let mut swapped = response.clone();
    let first = swapped["result"]["sends"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s["msg"] == "SelectDay")
        .unwrap();
    let a0 = first["args"][0]["slice"].as_str().unwrap().to_string();
    first["args"][0]["slice"] = serde_json::json!(first["args"][1]["slice"].as_str().unwrap());
    first["args"][1]["slice"] = serde_json::json!(a0);
    let swapped_report =
        CheckedReport::from_response(&swapped, &expected_from(&response, env.identity.clone()))
            .unwrap();
    let err = generate_with(
        env.identity.clone(),
        Rc::new(Fixed(Ok(swapped_report))),
        CALENDAR_SRC,
        CALENDAR_SRC,
        WIDGET,
        false,
    )
    .err()
    .expect("swapped argument text must be refused");
    assert!(err.contains("m4.event/source-identity"), "{err}");

    eprintln!("v01: total {} ms", started.elapsed().as_millis());
    assert!(
        started.elapsed().as_secs_f64() <= 10.0,
        "case exceeded 10 s: {:.3?}",
        started.elapsed()
    );
}

fn expected_from(
    response: &serde_json::Value,
    identity: (String, String, String),
) -> ExpectedRequest {
    ExpectedRequest {
        request_id: response["request_id"].as_str().unwrap().to_string(),
        component: WIDGET.into(),
        module_generation: 1,
        files: vec![(FILE_NAME.into(), 1, 1, CALENDAR_SRC.len())],
        identity,
    }
}

/// A producer rejection must end the generation with the producer's code,
/// stage and author range, and publish nothing.
fn assert_producer_refusal(
    env: &Env,
    scratch: &Scratch,
    source: &str,
    code: &str,
    stage: &str,
    range: Option<(usize, usize)>,
) {
    let started = Instant::now();
    let published = scratch.path().join(format!("out-{code}.rs"));
    std::fs::write(&published, "PREVIOUS GOOD OUTPUT\n").unwrap();
    let result = generate(env, source, WIDGET, false);
    let err = result
        .as_ref()
        .err()
        .unwrap_or_else(|| panic!("`{code}` must be refused"));
    assert!(err.contains(code), "expected `{code}` in:\n{err}");
    assert!(err.contains(stage), "expected stage `{stage}` in:\n{err}");
    if let Some((s, e)) = range {
        assert!(
            err.contains(&format!("at bytes {s}..{e}")),
            "expected range {s}..{e} in:\n{err}"
        );
    }
    assert!(
        !publish(&published, &result),
        "a refused generation publishes nothing"
    );
    assert_eq!(
        std::fs::read_to_string(&published).unwrap(),
        "PREVIOUS GOOD OUTPUT\n"
    );
    assert_eq!(env.client.commands().len(), 1);
    assert_eq!(
        env.client.commands()[0].exit_code,
        2,
        "the producer rejects with exit 2"
    );
    eprintln!(
        "{code}: producer {} ms, total {} ms",
        env.client.commands()[0].elapsed_ms,
        started.elapsed().as_millis()
    );
    assert!(
        started.elapsed().as_secs_f64() <= 10.0,
        "case exceeded 10 s: {:.3?}",
        started.elapsed()
    );
}

/// Offset of the first occurrence of `needle` in `source`.
fn at(source: &str, needle: &str) -> (usize, usize) {
    let start = source
        .find(needle)
        .unwrap_or_else(|| panic!("`{needle}` not in source"));
    (start, start + needle.len())
}

#[test]
fn v03_reject_swapped_argument_types() {
    let Some((env, scratch)) = setup("v03_reject_swapped_argument_types") else {
        return;
    };
    let source = CALENDAR_SRC.replace(".SelectDay(.selected, .idx)", ".SelectDay(.idx, .selected)");
    // The producer points at the first argument (`.idx`, an `int` in a `str` slot).
    let first = at(&source, ".idx, .selected");
    assert_producer_refusal(
        &env,
        &scratch,
        &source,
        "source.type-mismatch",
        "typecheck",
        Some((first.0, first.0 + ".idx".len())),
    );
}

#[test]
fn v03_reject_wrong_argument_count() {
    let Some((env, scratch)) = setup("v03_reject_wrong_argument_count") else {
        return;
    };
    let source = CALENDAR_SRC.replace(".SelectDay(.selected, .idx)", ".SelectDay(.selected)");
    // The producer points at the one argument that cannot fill two slots.
    let send = at(&source, ".SelectDay(.selected)").0;
    let arg = send + ".SelectDay(".len();
    assert_producer_refusal(
        &env,
        &scratch,
        &source,
        "source.age.component-event",
        "domain",
        Some((arg, arg + ".selected".len())),
    );
}

#[test]
fn v03_reject_unknown_name() {
    let Some((env, scratch)) = setup("v03_reject_unknown_name") else {
        return;
    };
    let source = CALENDAR_SRC.replace(".SelectDay(.selected, .idx)", ".SelectDay(.nosuch, .idx)");
    // A dotted unknown name is a model member the producer cannot resolve.
    assert_producer_refusal(
        &env,
        &scratch,
        &source,
        "type.member",
        "typecheck",
        Some(at(&source, ".nosuch")),
    );
}

#[test]
fn v03_reject_unknown_message() {
    let Some((env, scratch)) = setup("v03_reject_unknown_message") else {
        return;
    };
    let source = CALENDAR_SRC.replace(".Direct(\"x\", 1)", ".NoSuch(\"x\", 1)");
    // The producer cannot resolve `.NoSuch` as a message member.
    assert_producer_refusal(
        &env,
        &scratch,
        &source,
        "type.member",
        "typecheck",
        Some(at(&source, ".NoSuch")),
    );
}

#[test]
fn v03_reject_compound_string_argument() {
    let Some((env, scratch)) = setup("v03_reject_compound_string_argument") else {
        return;
    };
    // Review F-01: the producer accepts a compound `str` expression. The UI
    // can only emit a single literal, so the send must be refused at its
    // author range instead of emitting text that fails to compile later.
    let started = Instant::now();
    let source = CALENDAR_SRC.replace(".Direct(\"x\", 1)", ".Direct(\"a\" + \"b\", 1)");
    let published = scratch.path().join("out.rs");
    std::fs::write(&published, "PREVIOUS GOOD OUTPUT\n").unwrap();
    let result = generate(&env, &source, WIDGET, false);
    let err = result
        .as_ref()
        .err()
        .expect("a compound string argument must be refused");
    let arg = at(&source, "\"a\" + \"b\"");
    assert!(err.contains("m4.event/unrepresentable"), "{err}");
    assert!(
        err.contains(&format!("at bytes {}..{}", arg.0, arg.1)),
        "{err}"
    );
    assert!(!publish(&published, &result));
    assert_eq!(
        std::fs::read_to_string(&published).unwrap(),
        "PREVIOUS GOOD OUTPUT\n"
    );
    // The producer itself accepted the source: the refusal is the UI's.
    assert_eq!(env.client.commands().len(), 1);
    assert_eq!(
        env.client.commands()[0].exit_code,
        0,
        "{:?}",
        env.client.commands()
    );
    eprintln!(
        "compound-str: producer {} ms, total {} ms",
        env.client.commands()[0].elapsed_ms,
        started.elapsed().as_millis()
    );
    assert!(
        started.elapsed().as_secs_f64() <= 10.0,
        "case exceeded 10 s: {:.3?}",
        started.elapsed()
    );
}

#[test]
fn v03_reject_view_loop_variable_with_author_range() {
    let Some((env, scratch)) = setup("v03_reject_view_loop_variable_with_author_range") else {
        return;
    };
    // Known producer boundary: a loop variable of a view-level `for` is not
    // bound. The generation fails with the producer's diagnostic instead of
    // falling back to the string path.
    let source = r#"widget Calendar {
    msg {
        SelectDay(str, int)
    }
    model {
        var selected str = ""
        var cells = [3, 5]
    }
    view {
        col {
            for cell in .cells {
                button (onclick: .SelectDay("d", cell)) { text "x" }
            }
        }
    }
    on {
        .SelectDay(date, ymd) -> {
            .selected = date
        }
    }
}
"#;
    let cell = at(source, "cell))");
    assert_producer_refusal(
        &env,
        &scratch,
        source,
        "bind.unresolved",
        "bind",
        Some((cell.0, cell.0 + "cell".len())),
    );
}

#[test]
fn v03_missing_or_refusing_producer_fails_without_fallback() {
    let Some((env, scratch)) = setup("v03_missing_or_refusing_producer_fails_without_fallback")
    else {
        return;
    };
    // No prepared tool: the client refuses to be built.
    let dir = scratch.path().join("no-tool");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("compile.manifest"), "x").unwrap();
    std::fs::write(
        dir.join("identity.json"),
        format!(
        "{{\"identity\":{{\"compiler\":\"{}\",\"package\":\"{}\",\"checker\":\"m4ce-event/1\"}}}}",
        env.identity.0, env.identity.1
    ),
    )
    .unwrap();
    let err = M4CheckedEvents::new(
        &dir.join("missing-tool"),
        &dir,
        &dir.join("identity.json"),
        &dir.join("state"),
    )
    .err()
    .expect("a missing producer is a configuration error");
    assert!(err.contains("is missing"), "{err}");

    // A producer that refuses: the generation fails and publishes nothing.
    let published = scratch.path().join("out.rs");
    std::fs::write(&published, "PREVIOUS GOOD OUTPUT\n").unwrap();
    let result = generate_with(
        env.identity.clone(),
        Rc::new(Fixed(Err("producer disabled".into()))),
        CALENDAR_SRC,
        CALENDAR_SRC,
        WIDGET,
        false,
    );
    let err = result
        .as_ref()
        .err()
        .expect("a refusing producer fails the generation");
    assert!(
        err.contains("test/refused") && err.contains("producer disabled"),
        "{err}"
    );
    assert!(!publish(&published, &result));
    assert_eq!(
        std::fs::read_to_string(&published).unwrap(),
        "PREVIOUS GOOD OUTPUT\n"
    );
    assert_eq!(
        env.client.commands().len(),
        0,
        "no producer process was needed"
    );
}

#[test]
fn default_path_without_opt_in_keeps_the_legacy_emission() {
    // No producer here: the default product path must be untouched and must
    // not require any development tool.
    RustGenerator::clear_project_caches();
    let ast = parse_ui(CALENDAR_SRC).unwrap();
    let decl = ast
        .domain_stmts()
        .find_map(|s| match s {
            auto_ui_dialect::UiStmt::WidgetDecl(d) if d.name.as_str() == WIDGET => Some(d),
            _ => None,
        })
        .unwrap();
    let extracted = extract_widget_from_decl(decl).unwrap();
    let mut gen = RustGenerator::new();
    let code = gen.generate_rust(&extracted).unwrap();
    assert!(gen.checked_event_receipts().is_empty());
    // The legacy rewrites are exactly what the checked path removes.
    assert!(
        code.contains("CalendarMsg::Touch(\"\".to_string())"),
        "{code}"
    );
    assert!(
        code.contains("__at_idx(&(nums), (0) as i64).clone()"),
        "{code}"
    );
    assert!(code.contains("for cell in vec![3, 5].iter() { self.on(CalendarMsg::SelectDay(self.selected.clone(), cell.clone())); };"), "{code}");
}
