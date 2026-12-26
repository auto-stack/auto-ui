//! PLAN-296 (M6 B6): Session-bound component checked-event generation,
//! isolated candidate staging, PLAN-1478 verification execution authority,
//! atomic publication, and last-good preservation.
//!
//! Explicit opt-in on Spark: `M6_AACE_UI=1` plus `M5PS_TOOL`,
//! `M5PS_COMPONENT_FRONTEND` (`rules-age-component-v1`), `M4CE_TOOL`,
//! `M4CE_GEN1`, `M4CE_IDENTITY`, and `M4_EVENTS_HARNESS`.
//! Without `M6_AACE_UI=1`, live-service cases report skip while the default
//! RACE compatibility & fail-closed configuration test still runs. With
//! `M6_AACE_UI=1`, any missing or corrupt tool/frontend/identity/harness fails
//! closed with zero fallback.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use auto_host_runtime::service_authority::{
    HostAuthorityRegistry, PermitGrantRequest, PermitOperation, PermitVerifyTarget,
};
use auto_host_runtime::service_diagnostic::ServiceTerminalKind;
use auto_host_runtime::service_session::{
    PreparedM5psFrontend, ReleaseOutcome, SessionSourceFile, CONFIG_COMPONENT, CONFIG_ORDINARY,
};
use auto_ui_compiler::aura::extract::extract_widget_from_decl;
use auto_ui_compiler::parse_ui;
use auto_ui_compiler::ui_gen::checked_events::{CheckedReport, ExpectedRequest};
use auto_ui_compiler::ui_gen::rust::RustGenerator;
use auto_ui_tools::m6_component_session::{
    generate_default_race_rust, snapshot_published_dir, ComponentGenRequest, InjectedFailure,
    M6ComponentEnv, M6ComponentHost, PrepareOutcome, ProjectCheckStep, PublishedArtifact,
    ENV_OPT_IN,
};

const WIDGET: &str = "Calendar";
const ENTRY_FILE: &str = "main.at";

/// Real dual-protocol `widget Calendar` accepted identically by BOTH `M5PS/1`
/// (`rules-age-component-v1`) AND `M4CE/1` AND `RustGenerator`.
///
/// Covers 5 argument-carrying sends across view bindings/calls and handler
/// direct messages with runtime `if .flag` branching:
/// 1. `.SetFlag(true)`
/// 2. `.SelectDay(.selected, .idx)`
/// 3. `.Choose(true)`
/// 4. `.SelectDay("yes-g1", .idx)` (then branch)
/// 5. `.SelectDay("no-g1", .idx)` (else branch)
const WIDGET_G1_GOOD: &str = r#"widget Calendar {
    msg {
        SetFlag(bool)
        Choose(bool)
        SelectDay(str, int)
    }
    model {
        var selected str = "mon-g1"
        var idx int = 7
        var flag bool = false
        var hits int = 0
    }
    view {
        col {
            button (onclick: .SetFlag(true)) { text "flag" }
            button (onclick: .SelectDay(.selected, .idx)) { text "direct" }
            button (onclick: .Choose(true)) { text "branch" }
        }
    }
    on {
        .SetFlag(v) -> {
            .flag = v
        }
        .Choose(v) -> {
            if .flag {
                .SelectDay("yes-g1", .idx)
            } else {
                .SelectDay("no-g1", .idx)
            }
        }
        .SelectDay(date, ymd) -> {
            .selected = date
            .idx = ymd
            .hits = .hits + 1
        }
    }
}
"#;

/// Gen 2 bad widget: swaps ONLY the two arguments of `.SelectDay(.selected, .idx)`
/// -> `.SelectDay(.idx, .selected)`. Both arguments must be independently located
/// by `M5PS/1` (`source.type-mismatch`).
const WIDGET_G2_BAD: &str = r#"widget Calendar {
    msg {
        SetFlag(bool)
        Choose(bool)
        SelectDay(str, int)
    }
    model {
        var selected str = "mon-g1"
        var idx int = 7
        var flag bool = false
        var hits int = 0
    }
    view {
        col {
            button (onclick: .SetFlag(true)) { text "flag" }
            button (onclick: .SelectDay(.idx, .selected)) { text "direct" }
            button (onclick: .Choose(true)) { text "branch" }
        }
    }
    on {
        .SetFlag(v) -> {
            .flag = v
        }
        .Choose(v) -> {
            if .flag {
                .SelectDay("yes-g1", .idx)
            } else {
                .SelectDay("no-g1", .idx)
            }
        }
        .SelectDay(date, ymd) -> {
            .selected = date
            .idx = ymd
            .hits = .hits + 1
        }
    }
}
"#;

/// Gen 3 repaired widget: restores `.SelectDay(.selected, .idx)` AND changes
/// visible parameter values (`fri-g3`, `23`, `yes-g3`, `no-g3`) so the compiled
/// headless run produces a distinct independent output and candidate digest.
const WIDGET_G3_REPAIRED: &str = r#"widget Calendar {
    msg {
        SetFlag(bool)
        Choose(bool)
        SelectDay(str, int)
    }
    model {
        var selected str = "fri-g3"
        var idx int = 23
        var flag bool = false
        var hits int = 0
    }
    view {
        col {
            button (onclick: .SetFlag(true)) { text "flag" }
            button (onclick: .SelectDay(.selected, .idx)) { text "direct" }
            button (onclick: .Choose(true)) { text "branch" }
        }
    }
    on {
        .SetFlag(v) -> {
            .flag = v
        }
        .Choose(v) -> {
            if .flag {
                .SelectDay("yes-g3", .idx)
            } else {
                .SelectDay("no-g3", .idx)
            }
        }
        .SelectDay(date, ymd) -> {
            .selected = date
            .idx = ymd
            .hits = .hits + 1
        }
    }
}
"#;

/// Original UI-291 7-send `widget Calendar` (retained in
/// `m4_aace_component_event_arguments` and explicitly documented for its
/// locked 1429 `age-component` grammar refusal in `M5PS/1`).
const UI291_FULL_CALENDAR_SRC: &str = r#"widget Calendar {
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

/// Headless driver steps for Gen 1: checks order, values, both `if .flag`
/// branches, and single evaluation via `__m4_eval_probe`.
const DRIVER_STEPS_G1: &str = r#"
    probes("render-init");
    app.click("direct");
    probes("click-direct");
    assert_eq!(app.state(), vec![
        ("flag".to_string(), "false".to_string()),
        ("hits".to_string(), "1".to_string()),
        ("idx".to_string(), "7".to_string()),
        ("selected".to_string(), "mon-g1".to_string()),
    ]);
    app.click("branch");
    probes("click-branch-false");
    assert_eq!(app.state(), vec![
        ("flag".to_string(), "false".to_string()),
        ("hits".to_string(), "2".to_string()),
        ("idx".to_string(), "7".to_string()),
        ("selected".to_string(), "no-g1".to_string()),
    ]);
    app.click("flag");
    app.click("branch");
    probes("click-branch-true");
    assert_eq!(app.state(), vec![
        ("flag".to_string(), "true".to_string()),
        ("hits".to_string(), "3".to_string()),
        ("idx".to_string(), "7".to_string()),
        ("selected".to_string(), "yes-g1".to_string()),
    ]);
"#;

/// Headless driver steps for Gen 3: independent expected values (`fri-g3`,
/// `23`, `no-g3`, `yes-g3`).
const DRIVER_STEPS_G3: &str = r#"
    probes("render-init");
    app.click("direct");
    probes("click-direct");
    assert_eq!(app.state(), vec![
        ("flag".to_string(), "false".to_string()),
        ("hits".to_string(), "1".to_string()),
        ("idx".to_string(), "23".to_string()),
        ("selected".to_string(), "fri-g3".to_string()),
    ]);
    app.click("branch");
    probes("click-branch-false");
    assert_eq!(app.state(), vec![
        ("flag".to_string(), "false".to_string()),
        ("hits".to_string(), "2".to_string()),
        ("idx".to_string(), "23".to_string()),
        ("selected".to_string(), "no-g3".to_string()),
    ]);
    app.click("flag");
    app.click("branch");
    probes("click-branch-true");
    assert_eq!(app.state(), vec![
        ("flag".to_string(), "true".to_string()),
        ("hits".to_string(), "3".to_string()),
        ("idx".to_string(), "23".to_string()),
        ("selected".to_string(), "yes-g3".to_string()),
    ]);
"#;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("auto-ui-m6-session-{}-{name}", std::process::id()));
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

fn setup(test: &str) -> Option<(M6ComponentEnv, Scratch)> {
    if std::env::var(ENV_OPT_IN).ok().as_deref() != Some("1") {
        eprintln!("SKIP {test}: set {ENV_OPT_IN}=1 with prepared M5PS/M4CE tools to run");
        return None;
    }
    let env = M6ComponentEnv::from_env().unwrap_or_else(|e| panic!("fail-closed config: {e}"));
    Some((env, Scratch::new(test)))
}

fn at(source: &str, needle: &str) -> (usize, usize) {
    let start = source
        .find(needle)
        .unwrap_or_else(|| panic!("`{needle}` not found in source"));
    (start, start + needle.len())
}

fn line<'a>(out: &'a str, key: &str) -> &'a str {
    out.lines()
        .find(|l| l.starts_with(key))
        .unwrap_or_else(|| panic!("missing `{key}` line in output:\n{out}"))
}

fn make_req(
    request_id: &str,
    package: &str,
    version: i64,
    gen: i64,
    source: &str,
    driver_steps: &str,
    eval_probe: bool,
) -> ComponentGenRequest {
    ComponentGenRequest {
        request_id: request_id.to_string(),
        package: package.to_string(),
        entry: ENTRY_FILE.to_string(),
        component: WIDGET.to_string(),
        instance_id: format!("{WIDGET}-inst-1"),
        module_generation: gen,
        open_gen: 1,
        files: vec![SessionSourceFile::new(ENTRY_FILE, version, gen, source)],
        driver_steps: driver_steps.to_string(),
        eval_probe,
        expected_config_override: None,
        expected_frontend_override: None,
        expected_m4ce_identity_override: None,
        expected_request_id_override: None,
        inject_failure: None,
        override_checked_report: None,
    }
}

fn assert_clean_teardown(
    mut host: M6ComponentHost,
    mut session: auto_host_runtime::service_session::SessionHandle,
) {
    host.close_session(&mut session).expect("close session");
    let stats = host.session_stats().expect("final stats");
    assert!(
        stats.is_zero_resources(),
        "expected zero server resources after teardown, got {stats:?}"
    );
    assert_eq!(
        host.active_staging_dirs(),
        0,
        "owned staging dirs must be 0"
    );
    assert_eq!(
        host.disk_staging_entries(),
        0,
        "staging root on disk must be empty"
    );
    let report = host.shutdown();
    assert_eq!(
        report.exit_code,
        Some(0),
        "M5PS/1 service must exit cleanly with code 0: {report:?}"
    );
}

#[test]
fn v01_dual_protocol_widget_compile_run_and_original_calendar_boundary() {
    let Some((env, scratch)) =
        setup("v01_dual_protocol_widget_compile_run_and_original_calendar_boundary")
    else {
        return;
    };
    let started = Instant::now();
    let authority = Arc::new(HostAuthorityRegistry::new());
    let mut host = M6ComponentHost::spawn(&env, Arc::clone(&authority), scratch.path()).unwrap();
    let mut session = host.open_session("ui296-v01").unwrap();

    // 1) Dual-protocol real `widget Calendar` (Gen 1).
    let req = make_req("v01-g1", "app", 1, 1, WIDGET_G1_GOOD, DRIVER_STEPS_G1, true);
    let candidate = match host.prepare_candidate(&mut session, &req).unwrap() {
        PrepareOutcome::Candidate(c) => c,
        PrepareOutcome::DiagnosticsOnly { per_file_diags, .. } => {
            panic!("expected clean dual-protocol widget, got diagnostics: {per_file_diags:?}")
        }
    };
    // Pure generation & staging must NEVER execute the compiled component!
    assert_eq!(host.metrics().verifications_executed, 0);
    assert_eq!(host.metrics().m5ps_checks, 1);
    assert_eq!(host.metrics().m4ce_calls, 1);
    assert_eq!(host.active_staging_dirs(), 1);

    // Every argument-carrying send bound uniquely by half-open author byte span.
    let mut actual_sends: Vec<(String, String, (usize, usize), Vec<String>)> = candidate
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
    actual_sends.sort_by_key(|s| s.2);
    let expected_sends = vec![
        (
            "event-binding".to_string(),
            "SetFlag".to_string(),
            at(WIDGET_G1_GOOD, ".SetFlag(true)"),
            vec!["bool".to_string()],
        ),
        (
            "event-call".to_string(),
            "SelectDay".to_string(),
            at(WIDGET_G1_GOOD, ".SelectDay(.selected, .idx)"),
            vec!["str".to_string(), "int".to_string()],
        ),
        (
            "event-binding".to_string(),
            "Choose".to_string(),
            at(WIDGET_G1_GOOD, ".Choose(true)"),
            vec!["bool".to_string()],
        ),
        (
            "direct-message".to_string(),
            "SelectDay".to_string(),
            at(WIDGET_G1_GOOD, ".SelectDay(\"yes-g1\", .idx)"),
            vec!["str".to_string(), "int".to_string()],
        ),
        (
            "direct-message".to_string(),
            "SelectDay".to_string(),
            at(WIDGET_G1_GOOD, ".SelectDay(\"no-g1\", .idx)"),
            vec!["str".to_string(), "int".to_string()],
        ),
    ];
    assert_eq!(actual_sends, expected_sends);
    assert!(
        !candidate.generated_rust.contains("__at_idx(")
            && !candidate.generated_rust.contains("__m4_unchecked_send"),
        "checked output must not use legacy string rewrites"
    );

    // Grant PLAN-1478 ComponentVerifyProduct permit bound to exact candidate_artifact_digest.
    let sess_id = session.identity();
    let grant_req = candidate.permit_grant_request(&sess_id);
    let target = candidate.verify_target(&sess_id);
    let permit = authority.grant(grant_req).unwrap();

    let verified = host
        .verify_and_publish_candidate(candidate, &session, &permit, &target)
        .unwrap();
    assert_eq!(host.metrics().verifications_executed, 1);
    assert_eq!(host.metrics().atomic_publications, 1);
    assert_eq!(host.active_staging_dirs(), 0);
    assert_eq!(host.disk_staging_entries(), 0);

    // Verify order, values, branches, and single evaluation from real headless stdout!
    let out = &verified.run_output.stdout;
    assert_eq!(
        line(out, "probes render-init"),
        "probes render-init 1=3,2=1"
    );
    assert_eq!(line(out, "probes click-direct"), "probes click-direct");
    assert_eq!(
        line(out, "probes click-branch-false"),
        "probes click-branch-false 1=1,2=1"
    );
    assert_eq!(
        line(out, "probes click-branch-true"),
        "probes click-branch-true 1=1,2=1"
    );
    assert_eq!(
        line(out, "state"),
        "state [(\"flag\", \"true\"), (\"hits\", \"3\"), (\"idx\", \"7\"), (\"selected\", \"yes-g1\")]"
    );
    assert_eq!(line(out, "dispatched"), "dispatched 4");

    // 2) Honestly document original UI-291 full 7-send CALENDAR_SRC boundary on M5PS/1.
    let full_cal_req = make_req(
        "v01-ui291-full-cal",
        "app",
        2,
        2,
        UI291_FULL_CALENDAR_SRC,
        "",
        false,
    );
    let full_err = host.check_project(&mut session, &full_cal_req).expect_err(
        "locked 1429 age-component grammar refuses inline if / $event / for..in in M5PS/1",
    );
    assert!(
        full_err.to_string().contains("rc=16"),
        "expected M5PS/1 locked grammar rc=16 refusal, got: {full_err}"
    );

    eprintln!(
        "v01 PASS ({:.3}s): dual-protocol widget bytes={} sends=5 candidate_digest={} stdout_state={}",
        started.elapsed().as_secs_f64(),
        WIDGET_G1_GOOD.len(),
        verified.artifact.candidate_artifact_digest(),
        line(out, "state")
    );
    assert_clean_teardown(host, session);
    assert!(
        started.elapsed().as_secs_f64() <= 10.0,
        "v01 exceeded 10s: {:.3?}",
        started.elapsed()
    );
}

#[test]
fn v02_three_generations_bad_preserves_reopen_rerun_and_repair() {
    let Some((env, scratch)) = setup("v02_three_generations_bad_preserves_reopen_rerun_and_repair")
    else {
        return;
    };
    let started = Instant::now();
    let authority = Arc::new(HostAuthorityRegistry::new());
    let mut host = M6ComponentHost::spawn(&env, Arc::clone(&authority), scratch.path()).unwrap();
    let mut session = host.open_session("ui296-v02-3gen").unwrap();
    let sess_id = session.identity();

    // --- Generation 1 (good) ---
    let req_g1 = make_req("v02-g1", "app", 1, 1, WIDGET_G1_GOOD, DRIVER_STEPS_G1, true);
    let ProjectCheckStep::Clean {
        published: pub_g1_check,
        hold: hold_g1,
    } = host.check_project(&mut session, &req_g1).unwrap()
    else {
        panic!("Gen 1 must be clean");
    };
    let cand_g1 = host
        .generate_candidate_from_checked(&session, &pub_g1_check, hold_g1.clone(), &req_g1)
        .unwrap();
    let g1_digest = cand_g1.candidate_artifact_digest().to_string();
    let g1_target = cand_g1.verify_target(&sess_id);
    let g1_permit = authority
        .grant(cand_g1.permit_grant_request(&sess_id))
        .unwrap();
    let g1_rev_permit = authority
        .grant(cand_g1.permit_grant_request(&sess_id))
        .unwrap();
    let pub_g1 = host
        .verify_and_publish_candidate(cand_g1, &session, &g1_permit, &g1_target)
        .unwrap();
    let g1_snap = snapshot_published_dir(host.published_dir()).unwrap();
    assert_eq!(
        line(&pub_g1.run_output.stdout, "state"),
        "state [(\"flag\", \"true\"), (\"hits\", \"3\"), (\"idx\", \"7\"), (\"selected\", \"yes-g1\")]"
    );

    // --- Generation 2 (bad: swap ONLY `.selected` and `.idx`) ---
    let req_g2 = make_req(
        "v02-g2-bad",
        "app",
        2,
        2,
        WIDGET_G2_BAD,
        DRIVER_STEPS_G1,
        true,
    );
    let (g2_diags, g2_outcome) = match host.prepare_candidate(&mut session, &req_g2).unwrap() {
        PrepareOutcome::DiagnosticsOnly {
            published,
            per_file_diags,
            ..
        } => (
            per_file_diags.get(ENTRY_FILE).cloned().unwrap_or_default(),
            published
                .reply
                .check
                .as_ref()
                .map(|c| c.outcome.clone())
                .unwrap_or_default(),
        ),
        PrepareOutcome::Candidate(_) => panic!("Gen 2 bad source must NEVER become a candidate"),
    };
    // Independently locate BOTH swapped arguments in WIDGET_G2_BAD!
    let swapped_call = at(WIDGET_G2_BAD, ".SelectDay(.idx, .selected)");
    let expected_arg0_start = swapped_call.0 + ".SelectDay(".len();
    let expected_arg0 = (expected_arg0_start, expected_arg0_start + ".idx".len());
    let expected_arg1_start = expected_arg0.1 + ", ".len();
    let expected_arg1 = (expected_arg1_start, expected_arg1_start + ".selected".len());

    assert_eq!(g2_outcome, "CHECK event 2");
    assert_eq!(g2_diags.len(), 2, "must locate both swapped arguments");
    assert_eq!(g2_diags[0].code, "source.type-mismatch");
    assert_eq!(g2_diags[0].slice, ".idx");
    assert_eq!(
        (
            g2_diags[0].span.start as usize,
            g2_diags[0].span.end as usize
        ),
        expected_arg0
    );
    assert_eq!(g2_diags[1].code, "source.type-mismatch");
    assert_eq!(g2_diags[1].slice, ".selected");
    assert_eq!(
        (
            g2_diags[1].span.start as usize,
            g2_diags[1].span.end as usize
        ),
        expected_arg1
    );

    // Old published manifest & per-file SHA-256 digests MUST be byte-for-byte unchanged!
    let after_g2_snap = snapshot_published_dir(host.published_dir()).unwrap();
    assert_eq!(
        after_g2_snap, g1_snap,
        "Gen 2 must preserve Gen 1 byte-for-byte"
    );
    assert_eq!(host.metrics().verifications_executed, 1);

    // Independently reopen old published good artifact and re-run it while its
    // original permit remains valid!
    let reopened = PublishedArtifact::reopen(host.published_dir()).unwrap();
    assert_eq!(reopened.candidate_artifact_digest(), g1_digest);
    let (rerun_out, rerun_receipt) = reopened
        .run_authorized(&authority, &g1_permit, &g1_target)
        .unwrap();
    assert_eq!(rerun_receipt.permit_id, g1_permit.permit_id());
    assert_eq!(rerun_out.stdout, pub_g1.run_output.stdout);

    // Revoking a Gen 1 permit immediately blocks re-running the reopened artifact.
    assert!(authority.revoke(g1_rev_permit.permit_id(), "explicitly revoked"));
    let rev_err = reopened
        .run_authorized(&authority, &g1_rev_permit, &g1_target)
        .expect_err("revoked permit must block reopened run");
    assert_eq!(rev_err.code(), "authority.revoked");

    // --- Generation 3 (repaired with changed visible parameters) ---
    let req_g3 = make_req(
        "v02-g3-repaired",
        "app",
        3,
        3,
        WIDGET_G3_REPAIRED,
        DRIVER_STEPS_G3,
        true,
    );
    let cand_g3 = match host.prepare_candidate(&mut session, &req_g3).unwrap() {
        PrepareOutcome::Candidate(c) => c,
        PrepareOutcome::DiagnosticsOnly { per_file_diags, .. } => {
            panic!("Gen 3 repaired must be clean, got: {per_file_diags:?}")
        }
    };
    let g3_digest = cand_g3.candidate_artifact_digest().to_string();
    assert_ne!(
        g3_digest, g1_digest,
        "Gen 3 must produce a distinct candidate digest"
    );
    let g3_target = cand_g3.verify_target(&sess_id);

    // Old Gen 1 permit MUST NOT authorize Gen 3!
    let old_permit_err = authority
        .verify(&g1_permit, &g3_target)
        .expect_err("Gen 1 permit must be rejected for Gen 3");
    assert_eq!(old_permit_err.code(), "authority.snapshot-mismatch");

    // Grant fresh Gen 3 permit bound to Gen 3 candidate_artifact_digest.
    let g3_permit = authority
        .grant(cand_g3.permit_grant_request(&sess_id))
        .unwrap();
    let pub_g3 = host
        .verify_and_publish_candidate(cand_g3, &session, &g3_permit, &g3_target)
        .unwrap();
    assert_eq!(
        line(&pub_g3.run_output.stdout, "state"),
        "state [(\"flag\", \"true\"), (\"hits\", \"3\"), (\"idx\", \"23\"), (\"selected\", \"yes-g3\")]"
    );
    assert_ne!(pub_g3.run_output.stdout, pub_g1.run_output.stdout);
    let g3_snap = snapshot_published_dir(host.published_dir()).unwrap();
    assert_ne!(g3_snap.manifest_sha256, g1_snap.manifest_sha256);

    // Stale Gen 1 candidate (rebuilt from held Gen 1 check) cannot publish over Gen 3!
    let stale_cand = host
        .generate_candidate_from_checked(&session, &pub_g1_check, hold_g1.clone(), &req_g1)
        .unwrap();
    assert!(stale_cand.cache_hit);
    let stale_target = stale_cand.verify_target(&sess_id);
    let stale_permit = authority
        .grant(stale_cand.permit_grant_request(&sess_id))
        .unwrap();
    let stale_err = host
        .verify_and_publish_candidate(stale_cand, &session, &stale_permit, &stale_target)
        .expect_err("stale generation candidate must be rejected after Gen 3");
    assert_eq!(stale_err.code(), "m6.stale-candidate");
    assert_eq!(
        snapshot_published_dir(host.published_dir()).unwrap(),
        g3_snap,
        "stale candidate rejection must preserve Gen 3"
    );

    // After Gen 3 replaced published_dir on disk, the old reopened Gen 1 handle
    // cannot run Gen 3 under Gen 1's permit (`m6.artifact-changed`).
    let changed_err = reopened
        .run_authorized(&authority, &g1_permit, &g1_target)
        .expect_err("old Gen 1 handle must not run Gen 3 artifact on disk");
    assert_eq!(changed_err.code(), "m6.artifact-changed");

    // Release our retained local hold_g1 clone cleanly before teardown.
    assert!(matches!(
        hold_g1.release().unwrap(),
        ReleaseOutcome::RemoteReleased { .. }
    ));

    eprintln!(
        "v02-3gen PASS ({:.3}s): g1_digest={} g2_diags=2({}..{},{}..{}) g3_digest={}",
        started.elapsed().as_secs_f64(),
        g1_digest,
        expected_arg0.0,
        expected_arg0.1,
        expected_arg1.0,
        expected_arg1.1,
        g3_digest
    );
    assert_clean_teardown(host, session);
    assert!(
        started.elapsed().as_secs_f64() <= 10.0,
        "v02-3gen exceeded 10s: {:.3?}",
        started.elapsed()
    );
}

#[test]
fn v02_injected_generation_compile_and_run_failures_preserve_last_good() {
    let Some((env, scratch)) =
        setup("v02_injected_generation_compile_and_run_failures_preserve_last_good")
    else {
        return;
    };
    let started = Instant::now();
    let authority = Arc::new(HostAuthorityRegistry::new());
    let mut host = M6ComponentHost::spawn(&env, Arc::clone(&authority), scratch.path()).unwrap();
    let mut session = host.open_session("ui296-v02-fail").unwrap();
    let sess_id = session.identity();

    // Publish Gen 1 good artifact and retain a cloned read-only hold to drive
    // injected generation / compile / run failures swiftly on the same verified check.
    let base_req = make_req(
        "v02f-g1",
        "app",
        1,
        1,
        WIDGET_G1_GOOD,
        DRIVER_STEPS_G1,
        true,
    );
    let ProjectCheckStep::Clean {
        published: pub_check,
        hold,
    } = host.check_project(&mut session, &base_req).unwrap()
    else {
        panic!("Gen 1 check must be clean");
    };
    let cand_g1 = host
        .generate_candidate_from_checked(&session, &pub_check, hold.clone(), &base_req)
        .unwrap();
    let g1_target = cand_g1.verify_target(&sess_id);
    let g1_permit = authority
        .grant(cand_g1.permit_grant_request(&sess_id))
        .unwrap();
    host.verify_and_publish_candidate(cand_g1, &session, &g1_permit, &g1_target)
        .unwrap();
    let g1_snap = snapshot_published_dir(host.published_dir()).unwrap();

    // 1) Injected generation failure -> preserves Gen 1 byte-for-byte.
    let mut gen_fail_req = base_req.clone();
    gen_fail_req.inject_failure = Some(InjectedFailure::Generation);
    let err = host
        .generate_candidate_from_checked(&session, &pub_check, hold.clone(), &gen_fail_req)
        .err()
        .expect("injected generation failure must err");
    assert_eq!(err.code(), "m6.injected-generation-failure");
    assert_eq!(
        snapshot_published_dir(host.published_dir()).unwrap(),
        g1_snap
    );
    assert_eq!(host.active_staging_dirs(), 0);

    // 2) Injected compile failure -> preserves Gen 1 byte-for-byte.
    let mut compile_fail_req = base_req.clone();
    compile_fail_req.inject_failure = Some(InjectedFailure::Compile);
    let err = host
        .generate_candidate_from_checked(&session, &pub_check, hold.clone(), &compile_fail_req)
        .err()
        .expect("injected compile failure must err");
    assert_eq!(err.code(), "m6.compile-failed");
    assert_eq!(
        snapshot_published_dir(host.published_dir()).unwrap(),
        g1_snap
    );
    assert_eq!(host.active_staging_dirs(), 0);

    // 3) Injected run failure -> compiles, runs, panics, preserves Gen 1 byte-for-byte!
    let mut run_fail_req = base_req.clone();
    run_fail_req.inject_failure = Some(InjectedFailure::Run);
    let run_fail_cand = host
        .generate_candidate_from_checked(&session, &pub_check, hold.clone(), &run_fail_req)
        .unwrap();
    let rf_target = run_fail_cand.verify_target(&sess_id);
    let rf_permit = authority
        .grant(run_fail_cand.permit_grant_request(&sess_id))
        .unwrap();
    let err = host
        .verify_and_publish_candidate(run_fail_cand, &session, &rf_permit, &rf_target)
        .expect_err("injected run failure must err");
    assert_eq!(err.code(), "m6.run-failed");
    assert_eq!(
        snapshot_published_dir(host.published_dir()).unwrap(),
        g1_snap
    );
    assert_eq!(host.active_staging_dirs(), 0);
    assert_eq!(host.disk_staging_entries(), 0);

    // Release the retained local clone of hold -> last owner releases remote hold!
    assert!(matches!(
        hold.release().unwrap(),
        ReleaseOutcome::RemoteReleased { .. }
    ));

    eprintln!(
        "v02-injected-failures PASS ({:.3}s): gen/compile/run failures all preserved {}",
        started.elapsed().as_secs_f64(),
        g1_snap.manifest_sha256
    );
    assert_clean_teardown(host, session);
    assert!(
        started.elapsed().as_secs_f64() <= 10.0,
        "v02-injected-failures exceeded 10s: {:.3?}",
        started.elapsed()
    );
}

#[test]
fn v03_cache_identity_package_generation_request_and_cross_file_span_controls() {
    let Some((env, scratch)) =
        setup("v03_cache_identity_package_generation_request_and_cross_file_span_controls")
    else {
        return;
    };
    let started = Instant::now();
    let authority = Arc::new(HostAuthorityRegistry::new());
    let mut host = M6ComponentHost::spawn(&env, Arc::clone(&authority), scratch.path()).unwrap();
    let mut session = host.open_session("ui296-v03-cache").unwrap();
    let sess_id = session.identity();

    // Warm the cache on Gen 1 (package = "app") and publish Gen 1 good output.
    let req_g1 = make_req(
        "v03-g1",
        "app",
        1,
        1,
        WIDGET_G1_GOOD,
        DRIVER_STEPS_G1,
        false,
    );
    let ProjectCheckStep::Clean {
        published: pub_g1,
        hold: hold_g1,
    } = host.check_project(&mut session, &req_g1).unwrap()
    else {
        panic!("Gen 1 check must be clean");
    };
    let cand_g1 = host
        .generate_candidate_from_checked(&session, &pub_g1, hold_g1.clone(), &req_g1)
        .unwrap();
    assert!(!cand_g1.cache_hit);
    assert_eq!(host.metrics().m4ce_calls, 1);
    let g1_target = cand_g1.verify_target(&sess_id);
    let g1_permit = authority
        .grant(cand_g1.permit_grant_request(&sess_id))
        .unwrap();
    host.verify_and_publish_candidate(cand_g1, &session, &g1_permit, &g1_target)
        .unwrap();
    let g1_snap = snapshot_published_dir(host.published_dir()).unwrap();

    // Control 1: Pre-warmed cache HIT THEN permit revoked -> cache hit MUST NOT bypass permit!
    let cached_cand = host
        .generate_candidate_from_checked(&session, &pub_g1, hold_g1.clone(), &req_g1)
        .unwrap();
    assert!(
        cached_cand.cache_hit,
        "identical bound input should hit validated cache"
    );
    assert_eq!(host.metrics().cache_hits, 1);
    assert_eq!(host.metrics().m4ce_calls, 1);
    let cached_target = cached_cand.verify_target(&sess_id);
    let cached_permit = authority
        .grant(cached_cand.permit_grant_request(&sess_id))
        .unwrap();
    assert!(authority.revoke(cached_permit.permit_id(), "revoked after cache hit"));
    let runs_before = host.metrics().verifications_executed;
    let rev_err = host
        .verify_and_publish_candidate(cached_cand, &session, &cached_permit, &cached_target)
        .expect_err("revoked permit must block execution even after cache hit");
    assert_eq!(rev_err.code(), "authority.revoked");
    assert_eq!(
        host.metrics().verifications_executed,
        runs_before,
        "revoked permit must execute ZERO processes"
    );

    // Control 2: Swapped frontend identity -> rejected BEFORE cache hit!
    let mut bad_fe = req_g1.clone();
    bad_fe.expected_frontend_override = Some("0".repeat(64));
    let err = host
        .generate_candidate_from_checked(&session, &pub_g1, hold_g1.clone(), &bad_fe)
        .err()
        .expect("swapped frontend identity must fail before cache hit");
    assert_eq!(err.code(), "m6.frontend-mismatch");

    // Control 3: Swapped M4CE identity -> rejected BEFORE cache hit!
    let mut bad_m4ce = req_g1.clone();
    bad_m4ce.expected_m4ce_identity_override = Some((
        "f".repeat(64),
        env.m4ce_identity.1.clone(),
        "m4ce-event/1".to_string(),
    ));
    let err = host
        .generate_candidate_from_checked(&session, &pub_g1, hold_g1.clone(), &bad_m4ce)
        .err()
        .expect("swapped M4CE identity must fail before cache hit");
    assert_eq!(err.code(), "m6.m4ce-identity-mismatch");

    // Control 4: Wrong request_id -> rejected BEFORE cache hit!
    let mut bad_req_id = req_g1.clone();
    bad_req_id.expected_request_id_override = Some("v03-WRONG-REQ".to_string());
    let err = host
        .generate_candidate_from_checked(&session, &pub_g1, hold_g1.clone(), &bad_req_id)
        .err()
        .expect("wrong request_id must fail before cache hit");
    assert_eq!(err.code(), "m6.request-id-mismatch");

    // Control 5: Same filename (`main.at`) with different package (`other_pkg`) ->
    // rejected against `"app"` bound check BEFORE cache hit, AND gets its own
    // isolated snapshot/cache key on a fresh check!
    let mut wrong_pkg = req_g1.clone();
    wrong_pkg.package = "other_pkg".to_string();
    let err = host
        .generate_candidate_from_checked(&session, &pub_g1, hold_g1.clone(), &wrong_pkg)
        .err()
        .expect("same filename with different package must fail before cache hit");
    assert_eq!(err.code(), "m6.package-mismatch");

    // Control 6: Same bytes with different generation (`stale-gen`: gen 2 same bytes) ->
    // MUST NOT reuse gen=1 cache!
    let req_same_bytes_g2 = make_req(
        "v03-same-bytes-g2",
        "app",
        1,
        2,
        WIDGET_G1_GOOD,
        DRIVER_STEPS_G1,
        false,
    );
    let cand_g2 = match host
        .prepare_candidate(&mut session, &req_same_bytes_g2)
        .unwrap()
    {
        PrepareOutcome::Candidate(c) => c,
        PrepareOutcome::DiagnosticsOnly { .. } => panic!("same bytes gen 2 must be clean"),
    };
    assert!(
        !cand_g2.cache_hit,
        "same bytes at generation 2 must NOT hit generation 1 cache"
    );
    assert_eq!(host.metrics().m4ce_calls, 2);
    // Publish gen 2, then prove a stale gen 1 candidate cannot publish over gen 2!
    let g2_target = cand_g2.verify_target(&sess_id);
    let g2_permit = authority
        .grant(cand_g2.permit_grant_request(&sess_id))
        .unwrap();
    host.verify_and_publish_candidate(cand_g2, &session, &g2_permit, &g2_target)
        .unwrap();
    let g2_snap = snapshot_published_dir(host.published_dir()).unwrap();
    let stale_g1_cand = host
        .generate_candidate_from_checked(&session, &pub_g1, hold_g1.clone(), &req_g1)
        .unwrap();
    let stale_err = host
        .verify_and_publish_candidate(stale_g1_cand, &session, &g1_permit, &g1_target)
        .expect_err("stale gen 1 candidate must be rejected after gen 2 published");
    assert_eq!(stale_err.code(), "m6.stale-candidate");
    assert_eq!(
        snapshot_published_dir(host.published_dir()).unwrap(),
        g2_snap
    );

    // Control 7: Cross-file span rejection (send attributed to `app.other` instead of `app.main`).
    let send_span = at(WIDGET_G1_GOOD, ".SelectDay(.selected, .idx)");
    let arg0 = at(WIDGET_G1_GOOD, ".selected, .idx");
    let a0 = (arg0.0, arg0.0 + ".selected".len());
    let a1 = (a0.1 + ", ".len(), a0.1 + ", ".len() + ".idx".len());
    let cross_file_json = serde_json::json!({
        "status": "ok", "code": "ok", "stage": "check", "message": "ok",
        "request_id": "v03-g1", "package": "app", "entry": "main",
        "component": WIDGET, "module_generation": 1,
        "files": [{"name": ENTRY_FILE, "version": 1, "epoch": 1, "bytes": WIDGET_G1_GOOD.len()}],
        "identity": {
            "compiler": env.m4ce_identity.0,
            "package": env.m4ce_identity.1,
            "checker": env.m4ce_identity.2,
        },
        "result": {
            "component": WIDGET,
            "sends": [{
                "kind": "event-call", "msg": "SelectDay", "module": "app.other",
                "range": [send_span.0, send_span.1],
                "slice": &WIDGET_G1_GOOD[send_span.0..send_span.1],
                "args": [
                    {
                        "kind": "expression", "module": "app.other",
                        "range": [a0.0, a0.1], "type": "str", "slice": ".selected",
                        "bindings": [], "fields": [], "indices": [], "branches": [], "placeholder": null
                    },
                    {
                        "kind": "expression", "module": "app.other",
                        "range": [a1.0, a1.1], "type": "int", "slice": ".idx",
                        "bindings": [], "fields": [], "indices": [], "branches": [], "placeholder": null
                    }
                ]
            }]
        }
    });
    let cross_expected = ExpectedRequest {
        request_id: "v03-g1".into(),
        component: WIDGET.into(),
        module_generation: 1,
        files: vec![(ENTRY_FILE.into(), 1, 1, WIDGET_G1_GOOD.len())],
        identity: env.m4ce_identity.clone(),
    };
    let cross_err = CheckedReport::from_response_for_package(
        &cross_file_json,
        &cross_expected,
        Some("app"),
        Some("main"),
    )
    .expect_err("cross-file send module must be rejected at report validation");
    assert_eq!(cross_err.code, "m4.event/cross-file-span");

    // Also test cross-file rejection directly inside RustGenerator::bind via override report!
    let mut cross_req = req_g1.clone();
    cross_req.override_checked_report = Some(CheckedReport {
        component: WIDGET.into(),
        module_generation: 1,
        package: Some("app".into()),
        entry: Some("main".into()),
        expected_module: Some("app.main".into()),
        sends: vec![auto_ui_compiler::ui_gen::checked_events::CheckedSend {
            kind: "event-call".into(),
            msg: "SelectDay".into(),
            module: Some("app.other".into()),
            range: send_span,
            slice: WIDGET_G1_GOOD[send_span.0..send_span.1].to_string(),
            args: Vec::new(),
        }],
    });
    let gen_cross_err = host
        .generate_candidate_from_checked(&session, &pub_g1, hold_g1.clone(), &cross_req)
        .err()
        .expect("cross-file span must be rejected during RustGenerator bind");
    assert!(
        gen_cross_err
            .to_string()
            .contains("m4.event/cross-file-span"),
        "expected cross-file-span in: {gen_cross_err}"
    );
    assert_eq!(
        snapshot_published_dir(host.published_dir()).unwrap(),
        g2_snap
    );
    assert_ne!(
        g1_snap.manifest.module_generation,
        g2_snap.manifest.module_generation
    );

    // Release retained hold_g1 clone and assert zero server/local resources.
    assert!(matches!(
        hold_g1.release().unwrap(),
        ReleaseOutcome::RemoteReleased { .. }
    ));
    eprintln!(
        "v03-cache-controls PASS ({:.3}s): cache_hits={} m4ce_calls={} all 7 negative controls rejected",
        started.elapsed().as_secs_f64(),
        host.metrics().cache_hits,
        host.metrics().m4ce_calls
    );
    assert_clean_teardown(host, session);
    assert!(
        started.elapsed().as_secs_f64() <= 10.0,
        "v03-cache-controls exceeded 10s: {:.3?}",
        started.elapsed()
    );
}

#[test]
fn v03_authority_hold_separation_digest_swap_disconnect_cancel_late_and_recovery() {
    let Some((env, scratch)) =
        setup("v03_authority_hold_separation_digest_swap_disconnect_cancel_late_and_recovery")
    else {
        return;
    };
    let started = Instant::now();
    let authority = Arc::new(HostAuthorityRegistry::new());
    let mut host = M6ComponentHost::spawn(&env, Arc::clone(&authority), scratch.path()).unwrap();
    let mut session = host.open_session("ui296-v03-auth").unwrap();
    let sess_id = session.identity();
    let conn_gen_1 = host.connection_identity().connection_gen;

    // Publish Gen 1 baseline.
    let req_g1 = make_req(
        "v03a-g1",
        "app",
        1,
        1,
        WIDGET_G1_GOOD,
        DRIVER_STEPS_G1,
        false,
    );
    let ProjectCheckStep::Clean {
        published: pub_g1,
        hold: hold_g1,
    } = host.check_project(&mut session, &req_g1).unwrap()
    else {
        panic!("Gen 1 check must be clean");
    };
    // Read-only ResultHold reads diagnostics cleanly, NEVER grants execution!
    let held_env = host.read_hold(&hold_g1).unwrap();
    assert_eq!(held_env.terminal, ServiceTerminalKind::Success);
    assert_eq!(
        authority.refuse_self_issuance("result-hold").code(),
        "authority.self-issuance-forbidden"
    );

    let cand_g1 = host
        .generate_candidate_from_checked(&session, &pub_g1, hold_g1.clone(), &req_g1)
        .unwrap();
    let g1_target = cand_g1.verify_target(&sess_id);
    let g1_permit = authority
        .grant(cand_g1.permit_grant_request(&sess_id))
        .unwrap();
    host.verify_and_publish_candidate(cand_g1, &session, &g1_permit, &g1_target)
        .unwrap();
    let g1_snap = snapshot_published_dir(host.published_dir()).unwrap();

    // Control 1: Wrong operation permit (`ComponentExecute` cannot authorize `ComponentVerifyProduct`)!
    let wrong_op_req = PermitGrantRequest::for_session(
        &sess_id,
        PermitOperation::ComponentExecute,
        1,
        format!("{WIDGET}-inst-1"),
        g1_target.source_snapshot_hash.clone(),
        g1_target.published_result_gen,
    );
    let wrong_op_permit = authority.grant(wrong_op_req).unwrap();
    let cand_op = host
        .generate_candidate_from_checked(&session, &pub_g1, hold_g1.clone(), &req_g1)
        .unwrap();
    let cand_op_target = cand_op.verify_target(&sess_id);
    let runs_before = host.metrics().verifications_executed;
    let err = host
        .verify_and_publish_candidate(cand_op, &session, &wrong_op_permit, &cand_op_target)
        .expect_err("ComponentExecute permit must not authorize ComponentVerifyProduct");
    assert_eq!(err.code(), "authority.operation-mismatch");
    assert_eq!(host.metrics().verifications_executed, runs_before);

    // Control 2: Swapping `candidate_artifact_digest` invalidates `ComponentVerifyProduct` permit!
    let cand_swap = host
        .generate_candidate_from_checked(&session, &pub_g1, hold_g1.clone(), &req_g1)
        .unwrap();
    let cand_swap_target = cand_swap.verify_target(&sess_id);
    let swapped_digest = "e".repeat(64);
    let swapped_permit = authority
        .grant(
            cand_swap
                .permit_grant_request(&sess_id)
                .with_candidate_artifact_digest(swapped_digest.clone()),
        )
        .unwrap();
    let err = host
        .verify_and_publish_candidate(cand_swap, &session, &swapped_permit, &cand_swap_target)
        .expect_err("permit bound to swapped candidate_artifact_digest must fail");
    assert_eq!(err.code(), "authority.candidate-artifact-mismatch");
    assert_eq!(host.metrics().verifications_executed, runs_before);

    // Control 3: Mid-flight revocation AFTER execution finishes and BEFORE publish!
    let cand_mid = host
        .generate_candidate_from_checked(&session, &pub_g1, hold_g1.clone(), &req_g1)
        .unwrap();
    let cand_mid_target = cand_mid.verify_target(&sess_id);
    let mid_permit = authority
        .grant(cand_mid.permit_grant_request(&sess_id))
        .unwrap();
    let mid_permit_id = mid_permit.permit_id();
    let auth_clone = Arc::clone(&authority);
    let mid_err = host
        .verify_and_publish_candidate_with_hook(
            cand_mid,
            &session,
            &mid_permit,
            &cand_mid_target,
            Some(Box::new(move |_| {
                auth_clone.revoke(mid_permit_id, "revoked before atomic publish");
            })),
        )
        .expect_err("mid-flight revocation must block atomic publication");
    assert_eq!(mid_err.code(), "authority.revoked");
    assert_eq!(
        snapshot_published_dir(host.published_dir()).unwrap(),
        g1_snap
    );
    assert_eq!(host.active_staging_dirs(), 0);

    // Control 4: Cancellation + late arrival via real M5PS/1 submit -> cancel -> complete!
    let late_req = make_req(
        "v03a-cancelled-late",
        "app",
        2,
        2,
        WIDGET_G3_REPAIRED,
        DRIVER_STEPS_G3,
        false,
    );
    let mut pending = host.submit_project_check(&mut session, &late_req).unwrap();
    host.cancel_project_check(&mut session, &mut pending)
        .unwrap();
    let late_err = host
        .complete_to_candidate(&mut session, pending, &late_req, false)
        .err()
        .expect("late completion after cancel must never generate or publish");
    assert_eq!(late_err.code(), "m5ps.locally-revoked");
    assert!(
        late_err.to_string().contains("rc=5") && late_err.to_string().contains("Cancelled"),
        "expected cancelled refusal with rc=5, got: {late_err}"
    );
    assert_eq!(
        snapshot_published_dir(host.published_dir()).unwrap(),
        g1_snap
    );

    // Control 5: M5PS/1 disconnect + reconnect invalidates old handles & permits,
    // and auth recovery on fresh connection succeeds cleanly!
    let old_conn_inv = host.invalidation();
    assert!(old_conn_inv.is_valid());
    let new_conn = host.reconnect().unwrap();
    assert!(new_conn.connection_gen > conn_gen_1);
    assert!(!old_conn_inv.is_valid());

    // Old permit is IMMEDIATELY invalidated by PLAN-1475 ConnectionInvalidation!
    let conn_inv_err = authority
        .consume(&g1_permit, &g1_target)
        .expect_err("old permit must be invalidated on M5PS disconnect/reconnect");
    assert_eq!(conn_inv_err.code(), "authority.connection-invalidated");
    // Old hold from previous connection is rejected locally with zero remote ops!
    let old_hold_err = host
        .read_hold(&hold_g1)
        .expect_err("hold from disconnected connection must fail");
    assert_eq!(old_hold_err.code(), "session.cross-connection");
    assert!(matches!(
        hold_g1.release().unwrap(),
        ReleaseOutcome::ConnectionUnreachable { .. }
    ));
    drop(session);

    // Auth recovery on fresh connection: open new session, generate Gen 3, grant
    // fresh permit on new connection_gen, verify & publish cleanly!
    let mut session2 = host.open_session("ui296-v03-recovered").unwrap();
    let sess2_id = session2.identity();
    let rec_req = make_req(
        "v03a-recovered-g3",
        "app",
        3,
        3,
        WIDGET_G3_REPAIRED,
        DRIVER_STEPS_G3,
        false,
    );
    let rec_cand = match host.prepare_candidate(&mut session2, &rec_req).unwrap() {
        PrepareOutcome::Candidate(c) => c,
        PrepareOutcome::DiagnosticsOnly { .. } => panic!("recovered Gen 3 must be clean"),
    };
    let rec_target = rec_cand.verify_target(&sess2_id);
    let rec_permit = authority
        .grant(rec_cand.permit_grant_request(&sess2_id))
        .unwrap();
    let rec_pub = host
        .verify_and_publish_candidate(rec_cand, &session2, &rec_permit, &rec_target)
        .unwrap();
    assert_eq!(
        line(&rec_pub.run_output.stdout, "state"),
        "state [(\"flag\", \"true\"), (\"hits\", \"3\"), (\"idx\", \"23\"), (\"selected\", \"yes-g3\")]"
    );

    eprintln!(
        "v03-authority-lifecycle PASS ({:.3}s): conn_gen {} -> {} recovered cleanly",
        started.elapsed().as_secs_f64(),
        conn_gen_1,
        new_conn.connection_gen
    );
    assert_clean_teardown(host, session2);
    assert!(
        started.elapsed().as_secs_f64() <= 10.0,
        "v03-authority-lifecycle exceeded 10s: {:.3?}",
        started.elapsed()
    );
}

#[test]
fn v04_default_race_byte_identical_zero_tools_and_fail_closed_config() {
    let started = Instant::now();
    // Direct baseline RustGenerator::new() vs generate_default_race_rust() on
    // BOTH the new dual-protocol widget AND the original UI-291 7-send Calendar.
    // Neither path touches M5PS_TOOL, M4CE_TOOL, or any session/event client.
    for (label, src) in [
        ("dual-protocol-g1", WIDGET_G1_GOOD),
        ("ui291-7send-calendar", UI291_FULL_CALENDAR_SRC),
    ] {
        RustGenerator::clear_project_caches();
        let ast = parse_ui(src).unwrap();
        let decl = ast
            .domain_stmts()
            .find_map(|s| match s {
                auto_ui_dialect::UiStmt::WidgetDecl(d) if d.name.as_str() == WIDGET => Some(d),
                _ => None,
            })
            .unwrap();
        let extracted = extract_widget_from_decl(decl).unwrap();
        let mut baseline_gen = RustGenerator::new();
        let baseline = baseline_gen.generate_rust(&extracted).unwrap();
        assert!(baseline_gen.checked_event_receipts().is_empty());

        let default_run_1 = generate_default_race_rust(src, WIDGET).unwrap();
        let default_run_2 = generate_default_race_rust(src, WIDGET).unwrap();
        assert_eq!(
            default_run_1.as_bytes(),
            baseline.as_bytes(),
            "{label}: default RACE output must be byte-for-byte identical to baseline"
        );
        assert_eq!(
            default_run_2.as_bytes(),
            baseline.as_bytes(),
            "{label}: repeat default RACE output must be byte-for-byte identical"
        );
    }

    // Verify fail-closed rejection when M5PS frontend dir is missing or has wrong config.
    let tmp = Scratch::new("v04-fail-closed");
    let missing_err = PreparedM5psFrontend::load(&tmp.path().join("no-such-fe"), CONFIG_COMPONENT)
        .expect_err("missing M5PS frontend must fail closed");
    assert_eq!(missing_err.code(), "PREPARATION MISSING");

    // Wrong config (rules-v1 instead of rules-age-component-v1) must fail closed!
    let wrong_dir = tmp.path().join("wrong-config-fe");
    std::fs::create_dir_all(&wrong_dir).unwrap();
    let exe = b"#!/bin/sh\nexit 0\n";
    std::fs::write(wrong_dir.join("session-driver"), exe).unwrap();
    let sources = blake3::hash(b"v04-sources").to_hex().to_string();
    let manifest = format!(
        "m5ps-frontend/1\nsources\t{sources}\nconfig\t{CONFIG_ORDINARY}\nentry\tmain\nexe\t{}\t{}\n",
        exe.len(),
        blake3::hash(exe).to_hex()
    );
    let identity = blake3::hash(format!("m5ps/native-frontend/1|{manifest}").as_bytes())
        .to_hex()
        .to_string();
    std::fs::write(wrong_dir.join("MANIFEST"), &manifest).unwrap();
    std::fs::write(wrong_dir.join("IDENTITY"), format!("{identity}\n")).unwrap();
    let stale_err = PreparedM5psFrontend::load(&wrong_dir, CONFIG_COMPONENT)
        .expect_err("rules-v1 frontend must be rejected when rules-age-component-v1 is required");
    assert_eq!(stale_err.code(), "PREPARATION STALE");

    // Verify zero artifacts left in a fresh map check.
    let empty_files: BTreeMap<String, auto_ui_tools::m6_component_session::PublishedFileDigest> =
        BTreeMap::new();
    assert_eq!(
        auto_ui_tools::m6_component_session::compute_candidate_artifact_digest(&empty_files).len(),
        64
    );
    eprintln!(
        "v04-default-and-fail-closed PASS ({:.3}s): default RACE byte-identical, 0 tools invoked",
        started.elapsed().as_secs_f64()
    );
}

#[test]
fn v03_f01_target_binding_blocks_foreign_session_and_mismatched_snapshot() {
    let Some((env, scratch)) =
        setup("v03_f01_target_binding_blocks_foreign_session_and_mismatched_snapshot")
    else {
        return;
    };
    let started = Instant::now();
    let authority = Arc::new(HostAuthorityRegistry::new());
    let mut host = M6ComponentHost::spawn(&env, Arc::clone(&authority), scratch.path()).unwrap();
    let mut session_a = host.open_session("ui296-f01-a").unwrap();
    let mut session_b = host.open_session("ui296-f01-b").unwrap();
    let sess_a_id = session_a.identity();
    let sess_b_id = session_b.identity();

    // Publish Gen 1 baseline under session_a.
    let req_g1 = make_req(
        "f01-g1",
        "app",
        1,
        1,
        WIDGET_G1_GOOD,
        DRIVER_STEPS_G1,
        false,
    );
    let ProjectCheckStep::Clean {
        published: pub_g1,
        hold: hold_g1,
    } = host.check_project(&mut session_a, &req_g1).unwrap()
    else {
        panic!("Gen 1 check must be clean");
    };
    let cand_g1 = host
        .generate_candidate_from_checked(&session_a, &pub_g1, hold_g1.clone(), &req_g1)
        .unwrap();
    let g1_target = cand_g1.verify_target(&sess_a_id);
    let g1_permit = authority
        .grant(cand_g1.permit_grant_request(&sess_a_id))
        .unwrap();
    host.verify_and_publish_candidate(cand_g1, &session_a, &g1_permit, &g1_target)
        .unwrap();
    let g1_snap = snapshot_published_dir(host.published_dir()).unwrap();
    let base_runs = host.metrics().verifications_executed;
    let base_pubs = host.metrics().atomic_publications;

    // F-01 Case 1: Cross-session candidate handoff (staged under session_a, submitted with session_b).
    let cand_cross = host
        .generate_candidate_from_checked(&session_a, &pub_g1, hold_g1.clone(), &req_g1)
        .unwrap();
    let cross_target = cand_cross.verify_target(&sess_a_id);
    let cross_permit = authority
        .grant(cand_cross.permit_grant_request(&sess_a_id))
        .unwrap();
    let err = host
        .verify_and_publish_candidate(cand_cross, &session_b, &cross_permit, &cross_target)
        .expect_err("candidate from session_a must be rejected when submitted with session_b");
    assert_eq!(err.code(), "session.cross-owner");
    assert_eq!(host.metrics().verifications_executed, base_runs);
    assert_eq!(host.metrics().atomic_publications, base_pubs);
    assert_eq!(host.active_staging_dirs(), 0);

    // F-01 Case 2: Foreign-session (permit, target) matching candidate_artifact_digest.
    let cand_foreign = host
        .generate_candidate_from_checked(&session_a, &pub_g1, hold_g1.clone(), &req_g1)
        .unwrap();
    let foreign_req = PermitGrantRequest::for_session(
        &sess_b_id,
        PermitOperation::ComponentVerifyProduct,
        cand_foreign.manifest.open_gen,
        cand_foreign.manifest.instance_id.clone(),
        cand_foreign.source_snapshot_hash().to_string(),
        cand_foreign.result_gen(),
    )
    .with_candidate_artifact_digest(cand_foreign.candidate_artifact_digest().to_string());
    let foreign_target = PermitVerifyTarget::from_scope(&foreign_req.scope);
    let foreign_permit = authority.grant(foreign_req).unwrap();
    let err = host
        .verify_and_publish_candidate(cand_foreign, &session_a, &foreign_permit, &foreign_target)
        .expect_err("foreign-session (permit, target) must be rejected despite matching digest");
    assert_eq!(err.code(), "authority.holder-mismatch");
    assert_eq!(host.metrics().verifications_executed, base_runs);
    assert_eq!(host.metrics().atomic_publications, base_pubs);
    assert_eq!(host.active_staging_dirs(), 0);

    // F-01 Case 3: Mismatched-snapshot (permit, target) matching candidate_artifact_digest.
    let cand_snap = host
        .generate_candidate_from_checked(&session_a, &pub_g1, hold_g1.clone(), &req_g1)
        .unwrap();
    let bad_snap_req = PermitGrantRequest::for_session(
        &sess_a_id,
        PermitOperation::ComponentVerifyProduct,
        cand_snap.manifest.open_gen,
        cand_snap.manifest.instance_id.clone(),
        "9".repeat(64),
        cand_snap.result_gen(),
    )
    .with_candidate_artifact_digest(cand_snap.candidate_artifact_digest().to_string());
    let bad_snap_target = PermitVerifyTarget::from_scope(&bad_snap_req.scope);
    let bad_snap_permit = authority.grant(bad_snap_req).unwrap();
    let err = host
        .verify_and_publish_candidate(cand_snap, &session_a, &bad_snap_permit, &bad_snap_target)
        .expect_err(
            "mismatched-snapshot (permit, target) must be rejected despite matching digest",
        );
    assert_eq!(err.code(), "authority.snapshot-mismatch");
    assert_eq!(host.metrics().verifications_executed, base_runs);
    assert_eq!(host.metrics().atomic_publications, base_pubs);
    assert_eq!(host.active_staging_dirs(), 0);

    // F-01 Case 4: PublishedArtifact::run_authorized rejects foreign-session & mismatched-snapshot.
    let reopened = PublishedArtifact::reopen(host.published_dir()).unwrap();
    let reopened_foreign_req = PermitGrantRequest::for_session(
        &sess_b_id,
        PermitOperation::ComponentVerifyProduct,
        reopened.manifest.open_gen,
        reopened.manifest.instance_id.clone(),
        reopened.manifest.source_snapshot_hash.clone(),
        reopened.manifest.result_gen,
    )
    .with_candidate_artifact_digest(reopened.candidate_artifact_digest().to_string());
    let reopened_foreign_target = PermitVerifyTarget::from_scope(&reopened_foreign_req.scope);
    let reopened_foreign_permit = authority.grant(reopened_foreign_req).unwrap();
    let err = reopened
        .run_authorized(
            &authority,
            &reopened_foreign_permit,
            &reopened_foreign_target,
        )
        .expect_err("reopened run_authorized must reject foreign-session (permit, target)");
    assert_eq!(err.code(), "authority.holder-mismatch");

    let reopened_snap_req = PermitGrantRequest::for_session(
        &sess_a_id,
        PermitOperation::ComponentVerifyProduct,
        reopened.manifest.open_gen,
        reopened.manifest.instance_id.clone(),
        "8".repeat(64),
        reopened.manifest.result_gen,
    )
    .with_candidate_artifact_digest(reopened.candidate_artifact_digest().to_string());
    let reopened_snap_target = PermitVerifyTarget::from_scope(&reopened_snap_req.scope);
    let reopened_snap_permit = authority.grant(reopened_snap_req).unwrap();
    let err = reopened
        .run_authorized(&authority, &reopened_snap_permit, &reopened_snap_target)
        .expect_err("reopened run_authorized must reject mismatched-snapshot (permit, target)");
    assert_eq!(err.code(), "authority.snapshot-mismatch");
    assert_eq!(
        snapshot_published_dir(host.published_dir()).unwrap(),
        g1_snap
    );

    assert!(matches!(
        hold_g1.release().unwrap(),
        ReleaseOutcome::RemoteReleased { .. }
    ));
    host.close_session(&mut session_b).unwrap();
    eprintln!(
        "v03-f01 PASS ({:.3}s): full PermitVerifyTarget binding verified on publish and reopen",
        started.elapsed().as_secs_f64()
    );
    assert_clean_teardown(host, session_a);
    assert!(
        started.elapsed().as_secs_f64() <= 10.0,
        "v03-f01 exceeded 10s: {:.3?}",
        started.elapsed()
    );
}

#[test]
fn v03_f02_closed_session_revokes_pre_exec_and_mid_flight_publish() {
    let Some((env, scratch)) =
        setup("v03_f02_closed_session_revokes_pre_exec_and_mid_flight_publish")
    else {
        return;
    };
    let started = Instant::now();
    let authority = Arc::new(HostAuthorityRegistry::new());
    let mut host = M6ComponentHost::spawn(&env, Arc::clone(&authority), scratch.path()).unwrap();
    let mut session_a = host.open_session("ui296-f02-a").unwrap();
    let sess_a_id = session_a.identity();

    // Publish Gen 1 baseline under session_a.
    let req_g1 = make_req(
        "f02-g1",
        "app",
        1,
        1,
        WIDGET_G1_GOOD,
        DRIVER_STEPS_G1,
        false,
    );
    let cand_g1 = match host.prepare_candidate(&mut session_a, &req_g1).unwrap() {
        PrepareOutcome::Candidate(c) => c,
        PrepareOutcome::DiagnosticsOnly { .. } => panic!("Gen 1 check must be clean"),
    };
    let g1_target = cand_g1.verify_target(&sess_a_id);
    let g1_permit = authority
        .grant(cand_g1.permit_grant_request(&sess_a_id))
        .unwrap();
    host.verify_and_publish_candidate(cand_g1, &session_a, &g1_permit, &g1_target)
        .unwrap();
    let g1_snap = snapshot_published_dir(host.published_dir()).unwrap();
    let base_runs = host.metrics().verifications_executed;
    let base_pubs = host.metrics().atomic_publications;

    // F-02 Case 1: Closing session AFTER prepare_candidate / BEFORE verify_and_publish.
    let mut session_c = host.open_session("ui296-f02-c").unwrap();
    let sess_c_id = session_c.identity();
    let req_c = make_req(
        "f02-pre-close",
        "app",
        2,
        2,
        WIDGET_G3_REPAIRED,
        DRIVER_STEPS_G3,
        false,
    );
    let cand_c = match host.prepare_candidate(&mut session_c, &req_c).unwrap() {
        PrepareOutcome::Candidate(c) => c,
        PrepareOutcome::DiagnosticsOnly { .. } => panic!("Gen 2 repaired must be clean"),
    };
    let target_c = cand_c.verify_target(&sess_c_id);
    let permit_c = authority
        .grant(cand_c.permit_grant_request(&sess_c_id))
        .unwrap();
    // Close session_c while its permit is still unrevoked and connection is still live.
    host.close_session(&mut session_c).unwrap();
    let err = host
        .verify_and_publish_candidate(cand_c, &session_c, &permit_c, &target_c)
        .expect_err("closed session must not execute or publish staged candidate");
    assert_eq!(err.code(), "m6.session-closed");
    assert_eq!(host.metrics().verifications_executed, base_runs);
    assert_eq!(host.metrics().atomic_publications, base_pubs);
    assert_eq!(host.active_staging_dirs(), 0);
    assert_eq!(host.disk_staging_entries(), 0);
    assert_eq!(
        snapshot_published_dir(host.published_dir()).unwrap(),
        g1_snap
    );

    // F-02 Case 2: Closing session mid-flight inside before_publish_hook.
    let mut session_d = host.open_session("ui296-f02-d").unwrap();
    let sess_d_id = session_d.identity();
    let req_d = make_req(
        "f02-mid-close",
        "app",
        3,
        3,
        WIDGET_G3_REPAIRED,
        DRIVER_STEPS_G3,
        false,
    );
    let cand_d = match host.prepare_candidate(&mut session_d, &req_d).unwrap() {
        PrepareOutcome::Candidate(c) => c,
        PrepareOutcome::DiagnosticsOnly { .. } => panic!("Gen 3 repaired must be clean"),
    };
    let target_d = cand_d.verify_target(&sess_d_id);
    let permit_d = authority
        .grant(cand_d.permit_grant_request(&sess_d_id))
        .unwrap();
    let sess_d_for_hook = sess_d_id.clone();
    let err = host
        .verify_and_publish_candidate_with_hook(
            cand_d,
            &session_d,
            &permit_d,
            &target_d,
            Some(Box::new(move |h| {
                h.close_session_by_identity(&sess_d_for_hook);
            })),
        )
        .expect_err("mid-flight session close must block atomic publication");
    assert_eq!(err.code(), "m6.session-closed-before-publish");
    assert_eq!(host.metrics().atomic_publications, base_pubs);
    assert_eq!(
        snapshot_published_dir(host.published_dir()).unwrap(),
        g1_snap,
        "mid-flight session close must preserve Gen 1 byte-for-byte"
    );
    assert_eq!(host.active_staging_dirs(), 0);
    assert_eq!(host.disk_staging_entries(), 0);

    host.close_session(&mut session_d).unwrap();
    eprintln!(
        "v03-f02 PASS ({:.3}s): pre-exec and mid-flight closed-session revocation verified",
        started.elapsed().as_secs_f64()
    );
    assert_clean_teardown(host, session_a);
    assert!(
        started.elapsed().as_secs_f64() <= 10.0,
        "v03-f02 exceeded 10s: {:.3?}",
        started.elapsed()
    );
}
